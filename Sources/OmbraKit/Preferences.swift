import Foundation
import Observation

/// Nil in `Preferences`: the appearance of the system.
public nonisolated enum Theme: String, Sendable { case light, dark }

/// All that the app itself stores (UI part 13). Another program of the user can write these values, so none has an effect on the
/// VPN (DESIGN §8.8).
@Observable
public final class Preferences {
    public var theme: Theme? { didSet { defaults.set(theme?.rawValue, forKey: "theme") } }
    /// The user answered the page "Open at Login".
    public var loginAsked: Bool { didSet { defaults.set(loginAsked, forKey: "loginAsked") } }
    /// The user confirmed the dialog of "Another Server".
    public var exitChangeExplained: Bool { didSet { defaults.set(exitChangeExplained, forKey: "exitChangeExplained") } }
    /// The next donation notice.
    public var donateAfter: Date { didSet { defaults.set(donateAfter, forKey: "donateAfter") } }

    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let now: () -> Date

    /// The first start stores the date of the first donation notice.
    public init(defaults: UserDefaults = .standard, now: @escaping () -> Date = { .now }) {
        (self.defaults, self.now) = (defaults, now)
        theme = (defaults.object(forKey: "theme") as? String).flatMap(Theme.init)
        loginAsked = defaults.object(forKey: "loginAsked") as? Bool ?? false
        exitChangeExplained = defaults.object(forKey: "exitChangeExplained") as? Bool ?? false
        let date = defaults.object(forKey: "donateAfter") as? Date
        donateAfter = date ?? now().addingTimeInterval(7 * 86400)
        if date == nil { defaults.set(donateAfter, forKey: "donateAfter") }
    }

    /// 90 days when the notice shows, 365 days after "Donate" (UI 4.3).
    func delayDonation(days: Int) { donateAfter = now().addingTimeInterval(Double(days) * 86400) }
}
