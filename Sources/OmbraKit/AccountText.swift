import Foundation

/// The status of the account (UI 7.1) and its badge (UI 2.6). The page of an account without time uses `heading` and `text` too
/// (UI 3.4).
public nonisolated struct AccountText: Equatable, Sendable {
    public var heading: String
    public var text: String?
    /// An SF Symbol. Empty: a spinner.
    public var symbol: String
    public var tone: Tone
    /// The full line, for example "Paid with: top-up".
    public var funding: String?
    /// The full line, for example "Checked 4 minutes ago". It changes with the time, so read it again each minute.
    public var checked: String?
    public var badge: Badge?
    /// "Manage Payments" is prominent.
    public var isPaymentUrgent: Bool

    /// For the status menu: "in 6 days". Nil without an end.
    var timeLeft: String?

    /// `isLoading`: a request for the account runs. `account` nil: no state, or recovery mode. A day has 24 hours.
    init(_ account: DaemonState.Account?, isOnline: Bool, isLoading: Bool, now: Date) {
        let until = account?.until.map { Date(timeIntervalSince1970: Double($0)) }
        let left = until.map { max(0, Int($0.timeIntervalSince(now))) }
        let days = left.map { $0 / 86400 }
        // The spaces of a date do not break a line (AP-29).
        let date = until?.formatted(date: .long, time: .omitted).replacingOccurrences(of: " ", with: "\u{A0}") ?? ""
        let (warning, good) = ("exclamationmark.circle", "checkmark.circle.fill")
        (heading, text, symbol, tone) = switch (account?.plan, days) {
        case (nil, _) where isLoading: ("Loading account information...", nil, "", .normal)
        case (nil, _) where isOnline: ("Account Info Unavailable", "Please check again", "questionmark.circle", .red)
        case (nil, _): ("Account Info Unavailable", Texts.noInternet, "wifi.slash", .red)
        case (.notStarted, _): ("Top-up or subscribe to start using Obscura", account?.freeMonth == true
            ? "You have a referral. Top-up or subscribe and get a second month for free." : nil, warning, .red)
        case (.expired, _): ("Your account has expired", Self.pay, warning, .red)
        case (.paymentFailed, _): ("Account expired due to failed payment", Self.failure(account?.store), warning, .red)
        case (.freeTrial, _?): ("Free Trial", """
            You're on a free trial until \(date). Top-up or subscribe to keep using Obscura after it ends.
            """, "gift", .normal)
        case (.renewing, let days?): ("Subscription Active", """
            Your subscription will renew automatically \(days == 0 ? "today," : "in \(Texts.count(days, "day")) on") \(date).\
            \(Self.extraCredit(after: until, until: account?.creditUntil))
            """, good, .green)
        case (.cancelled, _?): ("Subscription Cancelled", """
            You've cancelled your subscription. Your account will remain active until \(date). Top-up or re-activate your \
            subscription to avoid interruptions.
            """, warning, .yellow)
        case (.subscriptionAfterTopUp, _?): ("Using top-up until \(date)", """
            You have a pending subscription which will start automatically once your topped-up time runs out.
            """, good, .green)
        case (.expires, let days?) where days > 9:
            ("Paid Up", "Your account will expire in \(Texts.count(days, "day")) on \(date).", good, .green)
        case (.expires, let days?): Self.end(days: days, left: left ?? 0, date: date)
        // `active`. The daemon gives all other plans with their date.
        default: ("Account is active", nil, good, .green)
        }
        funding = account?.funding.map { "Paid with: \(Self.name($0))" }
        checked = account?.checked.map { seconds in
            let (date, formatter) = (Date(timeIntervalSince1970: Double(seconds)), RelativeDateTimeFormatter())
            formatter.locale = Places.english
            let time = now.timeIntervalSince(date) < 60 ? "just now" : formatter.localizedString(for: date, relativeTo: now)
            return "Checked \(time)"
        }
        // An account without time has a badge also with a renewal date, or without an end (XP-12).
        badge = account?.active == false ? Badge(text: "expired", tone: .red)
            : account?.renews == true ? nil : days.flatMap(Badge.init(days:))
        timeLeft = days.map { $0 == 0 ? "in < 1 day" : "in \(Texts.count($0, "day"))" }
        isPaymentUrgent = badge != nil
    }

    static let pay = "Top-up or subscribe to continue using Obscura."

    /// `expires` with less than 10 days.
    private static func end(days: Int, left: Int, date: String) -> (String, String?, String, Tone) {
        let time = days > 0 ? Texts.count(days, "day") : left >= 3600 ? Texts.count(left / 3600, "hour")
            : Texts.count(left / 60, "minute")
        let when = days > 4 ? "soon" : days > 0 ? "very soon" : "in \(time)"
        return ("\(time) until expiry", "Your account expires \(when) on \(date). \(pay)", "clock", days > 4 ? .yellow : .red)
    }

    private static func failure(_ store: DaemonState.Store?) -> String {
        let correction = switch store {
        case .apple: "Please update your payment method via the App Store to continue your subscription."
        case .google: "Please update your payment method via the Play Store to continue your subscription."
        case .stripe, nil: pay
        }
        return "Your subscription was not charged successfully. \(correction)"
    }

    /// The full months of a credit that stays after the subscription. Empty without one.
    private static func extraCredit(after start: Date?, until end: Int?) -> String {
        guard let start, let end = end.map({ Date(timeIntervalSince1970: Double($0)) }),
              let months = Calendar.current.dateComponents([.month], from: start, to: end).month, months > 0 else { return "" }
        return " You have \(Texts.count(months, "month")) of extra credit once your subscription ends."
    }

    private static func name(_ funding: DaemonState.Funding) -> String {
        switch funding {
        case .freeTrial: "free trial"
        case .topUp: "top-up"
        case .stripe: "subscription on obscura.com"
        case .google: "Google Play"
        case .apple: "App Store"
        }
    }
}

/// On the tab "Account" as a dot, and in words on Connection (UI 0.2).
public nonisolated struct Badge: Equatable, Sendable {
    public var text: String
    public var tone: BadgeTone

    init(text: String, tone: BadgeTone) { (self.text, self.tone) = (text, tone) }

    /// Nil with more than 10 days.
    init?(days: Int) {
        switch days {
        case 0: self = Badge(text: "exp. today", tone: .red)
        case 1...3: self = Badge(text: "exp. in \(days)d", tone: .red)
        case 4...10: self = Badge(text: "expires soon", tone: .yellow)
        default: return nil
        }
    }
}

public nonisolated enum BadgeTone: CaseIterable, Sendable { case yellow, red }
