//! The account data of the API as the fields of DESIGN §7.4.6. The rules are those of `accountPaymentState.ts` of the official
//! client (BH-38), so that both apps show the same state for one account. Only `engine.rs` calls it. No field of the result can
//! hold the account number (DESIGN §5.10).

use crate::protocol::{Account, Funding, Plan, Store};
use obscuravpn_api::types::{AccountInfo, FundingMethod};

/// What the status of a subscription means for the account. The other states (paused, pending, expired, unknown) change nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Subscription {
    Renewing,
    Cancelled,
    Failed,
    Other,
}

/// `checked`: the time of this answer in Unix seconds. It is also "now" for `has_credit`. `Account::mine`, `logged_in` and
/// `new_account` are not known here: `engine::view` sets them.
pub fn account(info: &AccountInfo, checked: u64) -> Account {
    let credit = info.top_up.as_ref().map(|credit| credit.credit_expires_at);
    let failed = failed_payment(info).filter(|_| !info.active && info.has_paid);
    let (plan, until) = if info.active {
        active(info, credit)
    } else if !info.has_paid {
        (Plan::NotStarted, None)
    } else if failed.is_some() {
        (Plan::PaymentFailed, None)
    } else {
        (Plan::Expired, None)
    };
    Account {
        checked: Some(checked),
        active: info.active,
        plan: Some(plan),
        store: failed,
        until,
        renews: info.auto_renews.is_some(),
        funding: info.primary_funding.as_ref().and_then(funding),
        // The official client looks at the credit only if the subscription itself renews.
        credit_until: credit.filter(|end| plan == Plan::Renewing && funding_state(info) == Subscription::Renewing && Some(*end) > until),
        free_month: info.free_month_on_next_payment,
        has_credit: credit.is_some_and(|end| u64::try_from(end).is_ok_and(|end| end > checked)),
        apple_active: info.apple_subscription.as_ref().is_some_and(|subscription| subscription.active),
        ..Account::default()
    }
}

/// The state of an active account, and its time: the next payment, the end of the credit or the end of the account.
fn active(info: &AccountInfo, credit: Option<i64>) -> (Plan, Option<i64>) {
    let (renews, ends) = (info.auto_renews, info.current_expiry);
    let has_stripe = info.stripe_subscription.as_ref().is_some_and(|subscription| subscription.active);
    match (info.primary_funding.as_ref(), funding_state(info)) {
        (_, Subscription::Renewing) if renews.is_some() => (Plan::Renewing, renews),
        (_, Subscription::Cancelled) if ends.is_some() => (Plan::Cancelled, ends),
        (Some(FundingMethod::FreeTrial), _) if ends.is_some() => (Plan::FreeTrial, ends),
        // The subscription starts when the credit ends.
        (Some(FundingMethod::TopUp), _) if has_stripe && renews.is_some() => (Plan::SubscriptionAfterTopUp, credit.or(renews)),
        (Some(FundingMethod::TopUp), _) if ends.is_some() => (Plan::Expires, ends),
        // All other cases, also a funding method that is newer than this client: only the two summary fields.
        _ if renews.is_some() => (Plan::Renewing, renews),
        _ if ends.is_some() => (Plan::Expires, ends),
        _ => (Plan::Active, None),
    }
}

/// The subscription whose payment failed, for an account that is not active. Its `primary_funding` is the one that ended last.
/// This can be a top-up that ended after a failed subscription, so only then all three count. An old subscription that never
/// paid for the account is no failed payment.
fn failed_payment(info: &AccountInfo) -> Option<Store> {
    let candidates = match info.primary_funding {
        Some(FundingMethod::TopUp) => vec![Store::Apple, Store::Google, Store::Stripe],
        _ => store(info).into_iter().collect(),
    };
    candidates.into_iter().find(|store| subscription(info, *store) == Subscription::Failed)
}

/// The state of the subscription that pays for the account. `Other` if it is none.
fn funding_state(info: &AccountInfo) -> Subscription {
    store(info).map_or(Subscription::Other, |store| subscription(info, store))
}

fn store(info: &AccountInfo) -> Option<Store> {
    match info.primary_funding.as_ref()? {
        FundingMethod::AppleSubscription => Some(Store::Apple),
        FundingMethod::GoogleSubscription => Some(Store::Google),
        FundingMethod::StripeSubscription => Some(Store::Stripe),
        FundingMethod::FreeTrial | FundingMethod::TopUp | FundingMethod::Unknown => None,
    }
}

fn funding(method: &FundingMethod) -> Option<Funding> {
    match method {
        FundingMethod::AppleSubscription => Some(Funding::Apple),
        FundingMethod::FreeTrial => Some(Funding::FreeTrial),
        FundingMethod::GoogleSubscription => Some(Funding::Google),
        FundingMethod::StripeSubscription => Some(Funding::Stripe),
        FundingMethod::TopUp => Some(Funding::TopUp),
        FundingMethod::Unknown => None,
    }
}

/// The status values of the three shops (`api.ts:145-192` of the official client). A cancelled subscription keeps the status
/// "active" until its time ends.
fn subscription(info: &AccountInfo, store: Store) -> Subscription {
    let renews = |renews| if renews { Subscription::Renewing } else { Subscription::Cancelled };
    let state = match store {
        Store::Stripe => info.stripe_subscription.as_ref().map(|subscription| match subscription.status.as_str() {
            "active" | "trialing" => renews(!subscription.cancel_at_period_end),
            "canceled" => Subscription::Cancelled,
            "past_due" | "unpaid" => Subscription::Failed,
            _ => Subscription::Other,
        }),
        // 1 active, 2 expired, 3 the shop tries the payment again, 4 the same with a grace period, 5 revoked.
        Store::Apple => info.apple_subscription.as_ref().map(|subscription| match subscription.status {
            1 => renews(subscription.auto_renew_status),
            5 => Subscription::Cancelled,
            3 | 4 => Subscription::Failed,
            _ => Subscription::Other,
        }),
        Store::Google => info.google_subscription.as_ref().map(|subscription| match subscription.status.as_str() {
            "SUBSCRIPTION_STATE_ACTIVE" => renews(subscription.auto_renew_status),
            "SUBSCRIPTION_STATE_CANCELED" | "SUBSCRIPTION_STATE_PENDING_PURCHASE_CANCELED" => Subscription::Cancelled,
            "SUBSCRIPTION_STATE_IN_GRACE_PERIOD" | "SUBSCRIPTION_STATE_ON_HOLD" => Subscription::Failed,
            _ => Subscription::Other,
        }),
    };
    state.unwrap_or(Subscription::Other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    // Unix seconds, in this order.
    const CHECKED: u64 = 1_798_000_000;
    const RENEWS: i64 = 1_798_100_000;
    const ENDS: i64 = 1_798_200_000;
    const CREDIT: i64 = 1_806_000_000;

    /// The JSON of the API for an account that never paid, with these fields in place of the empty ones.
    fn info(fields: Value) -> AccountInfo {
        let mut info = json!({
            "id": "12345678901234567895", "active": false, "has_paid": false, "auto_renews": null, "current_expiry": null, "nnn": null,
            "primary_funding": null, "top_up": null, "apple_subscription": null, "google_subscription": null,
            "stripe_subscription": null, "free_trial": null, "free_month_on_next_payment": false, "has_referrer": false,
            "received_free_months": 0, "referral_code": "abc", "monero_pending_payments": [],
        });
        info.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        serde_json::from_value(info).unwrap()
    }

    fn stripe(status: &str, cancelled: bool) -> Value {
        json!({"active": true, "status": status, "cancel_at_period_end": cancelled, "current_period_start": 0, "current_period_end": 0})
    }

    fn apple(status: u8, renews: bool) -> Value {
        json!({"active": true, "status": status, "auto_renew_status": renews, "renewal_date": 0})
    }

    fn google(status: &str, renews: bool) -> Value {
        json!({"active": true, "status": format!("SUBSCRIPTION_STATE_{status}"), "auto_renew_status": renews, "expires_at": null})
    }

    fn credit() -> Value {
        json!({"active": true, "credit_expires_at": CREDIT})
    }

    /// Each `return` of `accountPaymentState.ts`, in its order.
    #[test]
    fn each_case_of_the_official_client_gives_the_same_state() {
        let paid = |fields: Value| {
            let mut all = json!({"active": true, "has_paid": true, "auto_renews": RENEWS, "current_expiry": ENDS});
            all.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
            all
        };
        let funded = |by: &str, fields: Value| {
            let mut all = paid(json!({"primary_funding": by}));
            all.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
            all
        };
        let table = [
            // inactiveState
            (json!({}), Plan::NotStarted, None),
            (json!({"has_paid": true}), Plan::Expired, None),
            (
                funded("stripe_subscription", json!({"active": false, "stripe_subscription": stripe("past_due", false)})),
                Plan::PaymentFailed,
                None,
            ),
            (
                funded("stripe_subscription", json!({"active": false, "stripe_subscription": stripe("canceled", false)})),
                Plan::Expired,
                None,
            ),
            // subscriptionFundedState
            (funded("stripe_subscription", json!({"stripe_subscription": stripe("active", false)})), Plan::Renewing, Some(RENEWS)),
            (funded("apple_subscription", json!({"apple_subscription": apple(1, false)})), Plan::Cancelled, Some(ENDS)),
            // summaryState of a subscription: a state that is not clear, no date for it, no data for it
            (funded("google_subscription", json!({"google_subscription": google("PAUSED", true)})), Plan::Renewing, Some(RENEWS)),
            (
                funded("google_subscription", json!({"google_subscription": google("PAUSED", true), "auto_renews": null})),
                Plan::Expires,
                Some(ENDS),
            ),
            (funded("apple_subscription", json!({"apple_subscription": apple(1, true), "auto_renews": null})), Plan::Expires, Some(ENDS)),
            (
                funded("apple_subscription", json!({"apple_subscription": apple(1, false), "current_expiry": null})),
                Plan::Renewing,
                Some(RENEWS),
            ),
            (funded("stripe_subscription", json!({"auto_renews": null})), Plan::Expires, Some(ENDS)),
            // The free trial
            (funded("free_trial", json!({})), Plan::FreeTrial, Some(ENDS)),
            (funded("free_trial", json!({"current_expiry": null})), Plan::Renewing, Some(RENEWS)),
            // topUpFundedState
            (
                funded("top_up", json!({"stripe_subscription": stripe("trialing", false), "top_up": credit()})),
                Plan::SubscriptionAfterTopUp,
                Some(CREDIT),
            ),
            (funded("top_up", json!({"stripe_subscription": stripe("active", false)})), Plan::SubscriptionAfterTopUp, Some(RENEWS)),
            (funded("top_up", json!({"stripe_subscription": stripe("active", false), "auto_renews": null})), Plan::Expires, Some(ENDS)),
            (funded("top_up", json!({"apple_subscription": apple(1, true), "top_up": credit()})), Plan::Expires, Some(ENDS)),
            (funded("top_up", json!({"current_expiry": null})), Plan::Renewing, Some(RENEWS)),
            // summaryState: no funding, or a method that this client does not know
            (paid(json!({})), Plan::Renewing, Some(RENEWS)),
            (funded("snail_mail", json!({"auto_renews": null})), Plan::Expires, Some(ENDS)),
            (funded("snail_mail", json!({"auto_renews": null, "current_expiry": null})), Plan::Active, None),
        ];
        for (fields, plan, until) in table {
            let account = account(&info(fields.clone()), CHECKED);
            assert_eq!((account.plan, account.until), (Some(plan), until), "{fields}");
            assert_eq!(account.store, (plan == Plan::PaymentFailed).then_some(Store::Stripe), "{fields}");
        }
    }

    #[test]
    fn the_status_of_each_shop_has_the_meaning_of_the_official_client() {
        use Subscription::{Cancelled, Failed, Other, Renewing};
        let table = [
            ("stripe", stripe("active", false), Renewing),
            ("stripe", stripe("trialing", false), Renewing),
            ("stripe", stripe("active", true), Cancelled),
            ("stripe", stripe("trialing", true), Cancelled),
            ("stripe", stripe("canceled", false), Cancelled),
            ("stripe", stripe("past_due", false), Failed),
            ("stripe", stripe("unpaid", false), Failed),
            ("stripe", stripe("paused", false), Other),
            ("stripe", stripe("incomplete", false), Other),
            ("stripe", stripe("incomplete_expired", false), Other),
            ("stripe", stripe("new", false), Other),
            ("apple", apple(1, true), Renewing),
            ("apple", apple(1, false), Cancelled),
            ("apple", apple(2, true), Other),
            ("apple", apple(3, true), Failed),
            ("apple", apple(4, true), Failed),
            ("apple", apple(5, true), Cancelled),
            ("apple", apple(6, true), Other),
            ("google", google("ACTIVE", true), Renewing),
            ("google", google("ACTIVE", false), Cancelled),
            ("google", google("CANCELED", true), Cancelled),
            ("google", google("PENDING_PURCHASE_CANCELED", true), Cancelled),
            ("google", google("IN_GRACE_PERIOD", true), Failed),
            ("google", google("ON_HOLD", true), Failed),
            ("google", google("PENDING", true), Other),
            ("google", google("PAUSED", true), Other),
            ("google", google("EXPIRED", true), Other),
            ("google", google("UNSPECIFIED", true), Other),
        ];
        for (shop, value, state) in table {
            let field = format!("{shop}_subscription");
            let info = info(json!({"primary_funding": field, field: value}));
            assert!(funding_state(&info) == state, "{shop} {value}");
        }
    }

    #[test]
    fn a_failed_payment_names_the_shop_of_the_funding_and_all_three_only_after_a_top_up() {
        let store = |funding: Option<&str>, shops: &[&str]| {
            let failed = |shop, value| if shops.contains(&shop) { value } else { Value::Null };
            let info = info(json!({
                "has_paid": true, "primary_funding": funding, "apple_subscription": failed("apple", apple(3, true)),
                "google_subscription": failed("google", google("ON_HOLD", true)),
                "stripe_subscription": failed("stripe", stripe("unpaid", false)),
            }));
            let account = account(&info, CHECKED);
            assert_eq!(account.plan == Some(Plan::PaymentFailed), account.store.is_some());
            account.store
        };
        let all = ["apple", "google", "stripe"];
        assert_eq!(store(Some("apple_subscription"), &all), Some(Store::Apple));
        assert_eq!(store(Some("google_subscription"), &all), Some(Store::Google));
        assert_eq!(store(Some("stripe_subscription"), &all), Some(Store::Stripe));
        assert_eq!(store(Some("stripe_subscription"), &["apple"]), None);
        assert_eq!(store(Some("top_up"), &all), Some(Store::Apple));
        assert_eq!(store(Some("top_up"), &["google", "stripe"]), Some(Store::Google));
        assert_eq!(store(Some("top_up"), &["stripe"]), Some(Store::Stripe));
        assert_eq!(store(Some("top_up"), &[]), None);
        // An old subscription that did not pay for the account.
        assert_eq!((store(Some("free_trial"), &all), store(None, &all)), (None, None));
    }

    #[test]
    fn the_credit_after_the_next_payment_shows_only_for_a_subscription_that_renews() {
        let credit_until = |fields: Value, end: i64| {
            let mut all = json!({"active": true, "auto_renews": RENEWS, "top_up": {"active": false, "credit_expires_at": end}});
            all.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
            account(&info(all), CHECKED).credit_until
        };
        let renews = || json!({"primary_funding": "stripe_subscription", "stripe_subscription": stripe("active", false)});
        assert_eq!(credit_until(renews(), CREDIT), Some(CREDIT));
        assert_eq!((credit_until(renews(), RENEWS), credit_until(renews(), RENEWS - 1)), (None, None));
        // `renewing` from the summary fields has no extra credit in the official client.
        assert_eq!(credit_until(json!({}), CREDIT), None);
        assert_eq!(
            credit_until(json!({"primary_funding": "stripe_subscription", "stripe_subscription": stripe("paused", false)}), CREDIT),
            None
        );
        assert_eq!(credit_until(json!({"primary_funding": "top_up", "stripe_subscription": stripe("active", false)}), CREDIT), None);
    }

    #[test]
    fn the_other_fields_come_from_the_answer_and_the_number_is_in_none() {
        let empty = account(&info(json!({})), CHECKED);
        assert_eq!(empty, Account { checked: Some(CHECKED), active: false, plan: Some(Plan::NotStarted), ..Account::default() });

        let full = info(json!({
            "active": true, "auto_renews": RENEWS, "free_month_on_next_payment": true, "top_up": credit(),
            "apple_subscription": apple(1, true), "primary_funding": "apple_subscription",
        }));
        let expected = Account {
            checked: Some(CHECKED),
            plan: Some(Plan::Renewing),
            until: Some(RENEWS),
            renews: true,
            funding: Some(Funding::Apple),
            credit_until: Some(CREDIT),
            free_month: true,
            has_credit: true,
            apple_active: true,
            ..Account::default()
        };
        assert_eq!(account(&full, CHECKED), expected);
        assert!(!serde_json::to_string(&expected).unwrap().contains("1234567890"));

        let funding = |name: &str| account(&info(json!({"primary_funding": name})), CHECKED).funding;
        assert_eq!([funding("free_trial"), funding("top_up")], [Some(Funding::FreeTrial), Some(Funding::TopUp)]);
        assert_eq!([funding("stripe_subscription"), funding("google_subscription")], [Some(Funding::Stripe), Some(Funding::Google)]);
        assert_eq!(funding("snail_mail"), None);
        // Credit that ended before the answer is no credit.
        let old = info(json!({"top_up": {"active": false, "credit_expires_at": 1_797_999_999}}));
        assert!(!account(&old, CHECKED).has_credit);
        let gone = info(json!({"apple_subscription": {"active": false, "status": 2, "auto_renew_status": false, "renewal_date": 0}}));
        assert!(!account(&gone, CHECKED).apple_active);
    }
}
