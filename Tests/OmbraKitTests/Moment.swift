import Foundation
import Synchronization
@testable import OmbraKit

/// The inputs of the kit at one time, and what the user sees then. It has no model and no clock, so a test can make all
/// combinations. A sample has the user at the screen, a login and an account with time for months.
nonisolated struct Moment: Sendable {
    var state: DaemonState?
    var service = AppModel.Service.running
    var pending: Command?
    var target: Place?
    var isChanging = false
    var isValidating = false
    var error: Code?
    /// The three times of the texts are over: 5 s of errors, 10 s of `connecting`, 15 s without an answer.
    var isOldProblem = false, isSlow = false, isStuck = false
    var isSigningIn = false, isDonating = false
    /// Of the hosting rules.
    var hasAllowedRoute = false, isEntryLimited = false
    var excluded: [Place] = []
    var lastWanted = true, loginAsked = true, hasHomebrew = true
    var exits = Moment.exits
    var now = Date(timeIntervalSince1970: 1_790_000_000)

    /// Three servers in two cities.
    static let exits: [OmbraKit.Server] = ["se-got-wg-001", "se-got-wg-002", "de-ber-wg-001"].enumerated().map { index, name in
        let isSwedish = name.hasPrefix("se")
        return OmbraKit.Server(id: "exit-\(index + 1)", country: isSwedish ? "se" : "de", city: isSwedish ? "got" : "ber",
                      name: isSwedish ? "Gothenburg" : "Berlin", server: name, provider: "Example VPN", page: "", home: "",
                      site: 1, tier: 1)
    }
    static let gothenburg = Place.city(City(country: "se", city: "got"))
    /// The problems of a state, and none.
    static let problems: [Code?] = [nil] + Code.allCases

    init(_ phase: DaemonState.Phase, _ change: (inout DaemonState) -> Void = { _ in }) {
        var state = Self.connected
        state.phase = phase
        if phase != .connected { state.tunnel = nil }
        if phase == .off { (state.target, state.lock) = (nil, .off) }
        change(&state)
        (self.state, target) = (state, state.target)
    }

    /// No state of the service.
    init(_ service: AppModel.Service, lastWanted: Bool) { (self.service, self.lastWanted) = (service, lastWanted) }

    private static let connected: DaemonState = {
        let settings = DaemonState.Settings(
            entry: .any, transport: .stealth, padding: true, smallMtu: false, speedMtu: 1280, hosting: .allowAll, lan: true,
            strict: false, killSwitch: false, connectAtLaunch: false, detailedLog: false,
            dns: .init(mode: .obscura, servers: [], block: .init(ads: false, trackers: false, malware: false, adult: false,
                                                                 gambling: false, social: false)),
            sniHost: "", keyAge: 30, pinnedRelays: [])
        let account = DaemonState.Account(
            loggedIn: true, mine: true, newAccount: false, checked: 1_789_999_760, active: true, plan: .expires, store: nil,
            until: 1_800_000_000, renews: false, funding: .topUp, creditUntil: nil, freeMonth: false, hasCredit: true,
            appleActive: false)
        let relay = Relay(id: "relay-1", country: "de", city: "fra", name: "Frankfurt", address: "198.51.100.7", ports: [443])
        return DaemonState(
            phase: .connected, reconnecting: false, online: true, lock: .ok, oldFlows: false, problem: nil, target: gothenburg,
            tunnel: .init(exit: exits[0], relay: relay, transport: .stealth, exitKey: "", ownKey: ""), last: gothenburg,
            lastChosen: gothenburg, pins: [], settings: settings, account: account)
    }()

    // MARK: Results

    var account: AccountText {
        AccountText(state?.account, isOnline: state?.online == true, isLoading: false, now: now)
    }
    var update: String { ServiceText.update(hasHomebrew: hasHomebrew, isWaiting: state?.phase == .connecting) }
    var nextServer: OmbraKit.Server? {
        if case .one(let id) = target { Places.next(after: id, in: exits) } else { nil }
    }
    var notice: Notice? {
        Notice(state: state, error: error, isOldProblem: isOldProblem, isStuck: isStuck, isSlow: isSlow, isSigningIn: isSigningIn,
               isDonating: isDonating, nextServer: nextServer, hasAllowedRoute: hasAllowedRoute, isEntryLimited: isEntryLimited,
               update: update, hasHomebrew: hasHomebrew)
    }
    var wording: Wording {
        Wording(service: service, state: state, pending: pending, target: target, isChanging: isChanging,
                isValidating: isValidating, exits: exits, account: account, error: error,
                isMarked: notice?.marksIcon == true, lastWanted: lastWanted, loginAsked: loginAsked)
    }
    var gateBar: GateBar? { GateBar(wording, notice: notice) }
    /// The words of Location.
    var inUse: InUseText? { InUseText(wording, state) }
    var menu: [MenuRow] {
        MenuRow.list(state: state, isChecking: service == .checking, wording: wording, notice: notice, account: account,
                     exits: exits, isLoading: false, last: state?.last, isExcluded: excluded.contains,
                     hasNextServer: nextServer != nil, canConnect: true)
    }

    /// All that is on the screen. The status menu has no other words: `MenuTests` compares its rows.
    var texts: String {
        let (wording, lock, inUse) = (wording, LockText(state), inUse)
        return [wording.headline, wording.second, wording.short, wording.button?.label, wording.iconLabel(lock), notice?.text,
                lock?.menuText, lock?.detail, state?.macNote, state?.lanNote, state?.strictNote, inUse?.header, inUse?.exit,
                inUse?.entry].compactMap(\.self).joined(separator: "\n")
    }

    // MARK: All of them

    /// Three of the moments that `isWrong` finds: one is sufficient to find a fault. It looks at each combination of the values of
    /// a state that change a text (DESIGN §14.3), also those that the daemon never sends, with each command and time.
    static func all(where isWrong: @Sendable (Moment, DaemonState) -> Bool) -> [String] {
        let phases = DaemonState.Phase.allCases.flatMap { phase in DaemonState.Lock.allCases.map { (phase, $0) } }
        let found = Mutex<[String]>([])
        DispatchQueue.concurrentPerform(iterations: phases.count) { index in
            let (phase, lock) = phases[index]
            for problem in problems {
                for mode in DaemonState.DNS.Mode.allCases {
                    for bits in 0..<32 {
                        let state = Moment(phase) {
                            ($0.lock, $0.problem, $0.settings.dns.mode) = (lock, problem, mode)
                            ($0.oldFlows, $0.online, $0.reconnecting) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0)
                            ($0.settings.strict, $0.settings.lan) = (bits & 8 != 0, bits & 16 != 0)
                        }
                        for (pending, isChanging, isLate) in moments {
                            var moment = state
                            // `AppModel` always knows the place of an own `connect`.
                            (moment.pending, moment.isChanging, moment.target) = (pending, isChanging, gothenburg)
                            (moment.isOldProblem, moment.isSlow) = (isLate, isLate && phase == .connecting)
                            guard let state = moment.state, isWrong(moment, state) else { continue }
                            found.withLock { if $0.count < 3 { $0.append("\(moment)") } }
                        }
                    }
                }
            }
        }
        return found.withLock { $0 }
    }

    /// A command that waits, an own change of the place, and the end of the times.
    private static let moments: [(Command?, Bool, Bool)] = [
        (nil, false, false), (nil, false, true), (nil, true, false), (nil, true, true), (.connect, false, false),
        (.connect, true, false), (.disconnect, false, true),
    ]
}

extension Moment: CustomStringConvertible {
    nonisolated var description: String {
        guard let state else { return "no state, \(service)" }
        return """
            \(state.phase), lock \(state.lock), problem \(state.problem?.rawValue ?? "none"), old flows \(state.oldFlows), \
            online \(state.online), reconnecting \(state.reconnecting), strict \(state.settings.strict), \
            lan \(state.settings.lan), dns \(state.settings.dns.mode), pending \(pending?.rawValue ?? "none"), changing \(isChanging), late \(isOldProblem): \
            \(texts.split(separator: "\n").joined(separator: " | "))
            """
    }
}
