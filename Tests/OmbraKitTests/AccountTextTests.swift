import Foundation
import Testing
@testable import OmbraKit

/// UI 7.1 and 2.6.
@Suite nonisolated struct AccountTextTests {
    static let now = 1_790_000_000
    static let (minute, hour, day) = (60, 3600, 86400)

    /// The account of `Moment`, with changes. `left`: seconds to the end.
    static func text(_ plan: DaemonState.Plan?, left: Int? = nil, isOnline: Bool = true, isLoading: Bool = false,
                     _ change: (inout DaemonState.Account) -> Void = { _ in }) -> AccountText {
        var account = Moment(.off).state?.account
        account?.plan = plan
        account?.until = left.map { now + $0 }
        if var changed = account {
            change(&changed)
            account = changed
        }
        return AccountText(account, isOnline: isOnline, isLoading: isLoading, now: Date(timeIntervalSince1970: Double(now)))
    }

    /// The long date of the system. It stays in one line (AP-29).
    static func date(_ left: Int) -> String {
        Date(timeIntervalSince1970: Double(now + left)).formatted(date: .long, time: .omitted)
            .replacingOccurrences(of: " ", with: "\u{A0}")
    }

    static let pay = "Top-up or subscribe to continue using Obscura."
    static let failed = "Your subscription was not charged successfully. "

    /// The rows of the table, and the forms for 1.
    @Test(arguments: [
        (text(nil, isLoading: true), "Loading account information...", nil, "", .normal),
        (text(nil), "Account Info Unavailable", "Please check again", "questionmark.circle", .red),
        (text(nil, isOnline: false), "Account Info Unavailable", "No internet connection", "wifi.slash", .red),
        (text(.notStarted), "Top-up or subscribe to start using Obscura", nil, "exclamationmark.circle", .red),
        (text(.notStarted) { $0.freeMonth = true }, "Top-up or subscribe to start using Obscura",
         "You have a referral. Top-up or subscribe and get a second month for free.", "exclamationmark.circle", .red),
        (text(.expired), "Your account has expired", pay, "exclamationmark.circle", .red),
        (text(.paymentFailed) { $0.store = .apple }, "Account expired due to failed payment",
         failed + "Please update your payment method via the App Store to continue your subscription.",
         "exclamationmark.circle", .red),
        (text(.paymentFailed) { $0.store = .google }, "Account expired due to failed payment",
         failed + "Please update your payment method via the Play Store to continue your subscription.",
         "exclamationmark.circle", .red),
        (text(.paymentFailed) { $0.store = .stripe }, "Account expired due to failed payment", failed + pay,
         "exclamationmark.circle", .red),
        (text(.freeTrial, left: 5 * day), "Free Trial",
         "You're on a free trial until \(date(5 * day)). Top-up or subscribe to keep using Obscura after it ends.", "gift",
         .normal),
        (text(.renewing, left: 17 * day), "Subscription Active",
         "Your subscription will renew automatically in 17 days on \(date(17 * day)).", "checkmark.circle.fill", .green),
        (text(.renewing, left: day), "Subscription Active",
         "Your subscription will renew automatically in 1 day on \(date(day)).", "checkmark.circle.fill", .green),
        (text(.renewing, left: day - 1), "Subscription Active",
         "Your subscription will renew automatically today, \(date(day - 1)).", "checkmark.circle.fill", .green),
        (text(.cancelled, left: 20 * day), "Subscription Cancelled", """
            You've cancelled your subscription. Your account will remain active until \(date(20 * day)). Top-up or re-activate \
            your subscription to avoid interruptions.
            """, "exclamationmark.circle", .yellow),
        (text(.subscriptionAfterTopUp, left: 20 * day), "Using top-up until \(date(20 * day))",
         "You have a pending subscription which will start automatically once your topped-up time runs out.",
         "checkmark.circle.fill", .green),
        (text(.expires, left: 10 * day), "Paid Up", "Your account will expire in 10 days on \(date(10 * day)).",
         "checkmark.circle.fill", .green),
        (text(.expires, left: 10 * day - 1), "9 days until expiry",
         "Your account expires soon on \(date(10 * day - 1)). " + pay, "clock", .yellow),
        (text(.expires, left: 5 * day), "5 days until expiry", "Your account expires soon on \(date(5 * day)). " + pay, "clock",
         .yellow),
        (text(.expires, left: 5 * day - 1), "4 days until expiry",
         "Your account expires very soon on \(date(5 * day - 1)). " + pay, "clock", .red),
        (text(.expires, left: day), "1 day until expiry", "Your account expires very soon on \(date(day)). " + pay, "clock", .red),
        (text(.expires, left: day - 1), "23 hours until expiry", "Your account expires in 23 hours on \(date(day - 1)). " + pay,
         "clock", .red),
        (text(.expires, left: hour), "1 hour until expiry", "Your account expires in 1 hour on \(date(hour)). " + pay, "clock",
         .red),
        (text(.expires, left: hour - 1), "59 minutes until expiry",
         "Your account expires in 59 minutes on \(date(hour - 1)). " + pay, "clock", .red),
        (text(.expires, left: minute), "1 minute until expiry", "Your account expires in 1 minute on \(date(minute)). " + pay,
         "clock", .red),
        (text(.expires, left: -day), "0 minutes until expiry", "Your account expires in 0 minutes on \(date(-day)). " + pay,
         "clock", .red),
        (text(.active), "Account is active", nil, "checkmark.circle.fill", .green),
    ] as [(AccountText, String, String?, String, Tone)])
    func eachStateOfTheAccountHasItsWords(account: AccountText, heading: String, text: String?, symbol: String, tone: Tone) {
        #expect(account.heading == heading && account.text == text && account.symbol == symbol && account.tone == tone)
    }

    @Test func aStateWithoutAnAccountHasNoData() {
        let text = AccountText(nil, isOnline: true, isLoading: false, now: .now)
        #expect(text.heading == "Account Info Unavailable" && text.funding == nil && text.checked == nil && text.badge == nil)
        #expect(!text.isPaymentUrgent)
    }

    /// N10: the app calculates the full months.
    @Test func theCreditAfterTheSubscriptionIsInFullMonths() {
        let until = Date(timeIntervalSince1970: Double(Self.now + 5 * Self.day))
        func credit(months: Int, days: Int) -> String? {
            let end = Calendar.current.date(byAdding: DateComponents(month: months, day: days), to: until) ?? until
            return Self.text(.renewing, left: 5 * Self.day) { $0.creditUntil = Int(end.timeIntervalSince1970) }.text
        }
        let first = "Your subscription will renew automatically in 5 days on \(Self.date(5 * Self.day))."
        #expect(credit(months: 0, days: 20) == first && credit(months: 1, days: -1) == first)
        #expect(credit(months: 1, days: 0) == first + " You have 1 month of extra credit once your subscription ends.")
        #expect(credit(months: 3, days: 2) == first + " You have 3 months of extra credit once your subscription ends.")
    }

    /// The first row of UI 2.6 that is true wins.
    @Test func theBadgeCountsTheLastTenDays() {
        func badge(_ left: Int?, _ change: (inout DaemonState.Account) -> Void = { _ in }) -> Badge? {
            let text = Self.text(.expires, left: left, change)
            #expect(text.isPaymentUrgent == (text.badge != nil))
            return text.badge
        }
        let expired = Badge(text: "expired", tone: .red)
        #expect(badge(11 * Self.day) == nil && badge(11 * Self.day - 1) == Badge(text: "expires soon", tone: .yellow))
        #expect(badge(4 * Self.day) == Badge(text: "expires soon", tone: .yellow))
        #expect(badge(4 * Self.day - 1) == Badge(text: "exp. in 3d", tone: .red))
        #expect(badge(Self.day) == Badge(text: "exp. in 1d", tone: .red))
        #expect(badge(Self.day - 1) == Badge(text: "exp. today", tone: .red) && badge(-5) == Badge(text: "exp. today", tone: .red))
        #expect(badge(nil) == nil && badge(2 * Self.day) { $0.renews = true } == nil)
        // XP-12: an account that never paid, or with a failed payment.
        #expect(badge(nil) { $0.active = false } == expired)
        #expect(badge(30 * Self.day) { ($0.active, $0.renews) = (false, true) } == expired)
    }

    @Test(arguments: [
        (DaemonState.Funding.freeTrial, "free trial"), (.topUp, "top-up"), (.stripe, "subscription on obscura.com"),
        (.google, "Google Play"), (.apple, "App Store"),
    ])
    func theFundingHasAName(funding: DaemonState.Funding, name: String) {
        #expect(Self.text(.active) { $0.funding = funding }.funding == "Paid with: \(name)")
        #expect(Self.text(.active) { $0.funding = nil }.funding == nil)
    }

    @Test(arguments: [(0, "just now"), (59, "just now"), (-30, "just now"), (60, "1 minute ago"), (240, "4 minutes ago"),
                      (7200, "2 hours ago")])
    func theTimeOfTheLastCheckIsRelative(seconds: Int, time: String) {
        #expect(Self.text(.active) { $0.checked = Self.now - seconds }.checked == "Checked \(time)")
        #expect(Self.text(.active) { $0.checked = nil }.checked == nil)
    }
}
