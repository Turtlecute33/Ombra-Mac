import Foundation
import Testing
@testable import OmbraKit

/// The state table of UI 3.1 to 3.5, and the words of the lock (UI 4.2).
@Suite nonisolated struct WordingTests {
    /// A row of UI 3.1. `~` in a text is the place: the samples have Gothenburg. The first row that is true wins.
    struct Row: Sendable {
        let number: Int
        let isTrue: @Sendable (Moment, DaemonState) -> Bool
        let headline: String
        /// Nil: `second` of this test.
        let second: String?
        let short: String
        let moon: Moon
        let hasMark: Bool
        let tone: Tone
        let button: (kind: MainButton.Kind, label: String, isOn: Bool)?

        init(_ number: Int, _ headline: String, _ second: String?, _ short: String, _ moon: Moon, mark: Bool = false,
             _ tone: Tone = .normal, _ button: (MainButton.Kind, String, Bool)? = nil,
             if isTrue: @escaping @Sendable (Moment, DaemonState) -> Bool) {
            (self.number, self.headline, self.second, self.short, self.moon) = (number, headline, second, short, moon)
            (hasMark, self.tone, self.button, self.isTrue) = (mark, tone, button, isTrue)
        }
    }

    static let quick = (MainButton.Kind.quickConnect, "Quick Connect", true)
    static let cancel = (MainButton.Kind.cancel, "Cancel Connecting", true)
    static let disconnect = (MainButton.Kind.disconnect, "Disconnect", true)
    static let otherVPN = "The traffic of this Mac does not use Ombra now."

    /// "A `connect` that waits for its answer counts as connecting with its new target at once."
    @Sendable static func isConnecting(_ moment: Moment, _ state: DaemonState) -> Bool {
        state.phase == .connecting || (moment.pending == .connect && (state.phase == .off || moment.isChanging))
    }

    /// Rows 1 and 2 have no state. "Page" stands for a headline that only a gate page shows.
    static let rows: [Row] = [
        Row(3, "The Ombra service has a fault", "", "Service fault", .crescent, mark: true, .normal, disconnect) {
            $1.problem == .serviceFault && $1.phase != .off
        },
        Row(3, "The Ombra service has a fault", "", "Service fault", .ring, mark: true) { $1.problem == .serviceFault },
        Row(4, "Disconnecting", "Ombra removes the routes and opens the lock.", "Disconnecting...", .waning, .normal,
            (.disconnecting, "Disconnecting", false)) {
            // "No result yet": the state that says "off" is the result.
            $0.pending == .disconnect && ($1.phase != .off || $1.problem == .unlockFailed)
        },
        Row(5, "The lock did not open", "Press Disconnect again, or restart this Mac.", "The lock did not open", .crescent,
            mark: true, .red, disconnect) { $1.problem == .unlockFailed },
        Row(6, "Page", nil, "Log in, or disconnect", .ring, mark: true, .normal, disconnect) {
            $1.account?.loggedIn == false && $1.phase != .off
        },
        Row(7, "Page", nil, "Not Connected", .ring) { $1.account?.loggedIn == false },
        Row(11, "Another VPN is on", otherVPN, "Another VPN is on", .crescent, mark: true, .red, cancel) {
            isConnecting($0, $1) && $1.problem == .otherVpn
        },
        Row(11, "Cannot connect", "Internet traffic waits. Do the step below, or cancel.", "Cannot connect", .crescent, mark: true,
            .red, cancel) { isConnecting($0, $1) && $0.pending != .connect && atOnce.contains($1.problem) },
        Row(12, "Offline", "Ombra connects when the network is back.", "Offline", .crescent, .normal, cancel) {
            $1.phase != .off && isConnecting($0, $1) && (!$1.online || ($1.problem == .noInternet && $0.pending != .connect))
        },
        Row(13, "Changing location to ~", "Internet traffic waits until the new exit works.", "Connecting...", .waxing, .orange,
            cancel) { isConnecting($0, $1) && $0.isChanging },
        Row(14, "Reconnecting to ~", "Internet traffic waits until the VPN is back.", "Reconnecting...", .waxing, .orange, cancel) {
            isConnecting($0, $1) && $1.reconnecting
        },
        Row(15, "Connecting to ~", "Internet traffic waits until the VPN is up.", "Connecting...", .waxing, .orange, cancel) {
            isConnecting($0, $1)
        },
        Row(8, "Your account has expired", "Top-up or subscribe to continue using Obscura.", "Not Connected", .ring, mark: true,
            .normal, (.manageAccount, "Manage Account", true)) { $1.phase == .off && $1.account?.active == false },
        Row(9, "Offline", "Ombra needs a network with IPv4 to connect.", "Offline", .ring, .normal,
            (.quickConnect, "Quick Connect", false)) { $1.phase == .off && !$1.online },
        Row(10, "Not connected", "This Mac uses the internet without the VPN.", "Not Connected", .ring, .normal, quick) {
            $1.phase == .off
        },
        Row(16, "Another VPN is on", otherVPN, "Another VPN is on", .crescent, mark: true, .red, disconnect) {
            $1.problem == .otherVpn
        },
        Row(17, "Connected to ~", "Traffic is protected.", "Connected to ~", .full, .green, disconnect) {
            $1.lock == .ok && !$1.oldFlows && $1.problem == nil
        },
        Row(18, "Connected to ~", "Traffic uses the VPN.", "Connected to ~", .full, .green, disconnect) {
            $1.lock == .ok && $1.problem == nil
        },
        Row(19, "Connected to ~", nil, "Connected to ~", .full, .normal, disconnect) { $1.lock == .off && $1.problem == nil },
        Row(20, "Connected to ~", nil, "Connected to ~", .full, .normal, disconnect) { _, _ in true },
    ]

    /// "At once" in UI 4.4. The other codes wait for 5 s, or have a page.
    static let atOnce: [Code?] = [.accountExpired, .invalidAccount, .notLoggedIn, .noSlotsLeft, .tooOld, .unknownExit,
                                  .noAllowedServer, .udpBlocked, .otherVpn, .lockFailed, .saveFailed]

    /// The rules of UI 3.2 for the second line.
    static func second(_ row: Row, _ state: DaemonState) -> String {
        if row.second?.hasPrefix("Internet traffic waits") == true,
           state.lock == .broken || (state.problem == .setupFailed && state.lock != .ok) {
            return "Until the VPN is up, this Mac can use the internet without it."
        }
        if let second = row.second { return second }
        if state.lock == .broken { return "The VPN is on, but nothing stops leaks." }
        if state.lock == .off && (state.problem == .dnsFailed || state.settings.dns.mode == .system) {
            return "The VPN is on, but names can go outside it."
        }
        return "Traffic uses the VPN."
    }

    static func isRight(_ row: Row, _ moment: Moment, _ state: DaemonState) -> Bool {
        let wording = moment.wording
        let words = wording.short == row.short.replacing("~", with: "Gothenburg") && wording.moon == row.moon
            && wording.tone == row.tone && (wording.hasMark == (row.hasMark || moment.notice?.marksIcon == true))
        let page = row.headline == "Page" || (wording.headline == row.headline.replacing("~", with: "Gothenburg")
            && (wording.second ?? "") == second(row, state))
        // A double click must not connect and disconnect (UI 3.5). After the VPN is off, the button of the next connect keeps
        // its look while the `disconnect` still waits: `AppModel.connect` sends nothing in that time.
        let isOff = state.phase == .off && state.problem != .unlockFailed
        let isFree = moment.pending != .connect && (moment.pending != .disconnect || isOff)
        return words && page && wording.button == row.button.map { button in
            var expected = MainButton(button.kind)
            (expected.label, expected.isEnabled) = (button.label, button.isOn && isFree)
            return expected
        }
    }

    @Test func eachMomentHasTheWordsOfTheFirstRowThatIsTrue() {
        #expect(Moment.all { moment, state in
            guard let row = Self.rows.first(where: { $0.isTrue(moment, state) }) else { return true }
            return !Self.isRight(row, moment, state)
        } == [])
    }

    /// The combinations have no account without a login or without time. And each row must have a moment.
    @Test func eachRowOfTheTableHasASample() {
        let samples: [(Int, Moment)] = [
            (3, Moment(.connecting) { $0.problem = .serviceFault }), (3, Moment(.off) { $0.problem = .serviceFault }),
            (4, with(.connected) { $0.pending = .disconnect }), (5, Moment(.off) { $0.problem = .unlockFailed }),
            (6, Moment(.connecting) { $0.account?.loggedIn = false }), (6, Moment(.connected) { $0.account?.loggedIn = false }),
            (7, Moment(.off) { $0.account?.loggedIn = false }),
            (8, Moment(.off) {
                $0.account?.active = false
                $0.account?.plan = .expired
                $0.online = false
            }),
            (9, Moment(.off) { $0.online = false }), (10, Moment(.off)),
            (11, Moment(.connecting) { $0.problem = .accountExpired }), (11, Moment(.connecting) { $0.problem = .otherVpn }),
            (12, Moment(.connecting) { $0.online = false }), (12, Moment(.connecting) { $0.problem = .noInternet }),
            (13, with(.connecting) { $0.isChanging = true }),
            (13, with(.connected) { ($0.isChanging, $0.pending) = (true, .connect) }),
            (14, Moment(.connecting) { $0.reconnecting = true }), (15, Moment(.connecting)),
            (15, with(.off) { ($0.pending, $0.target) = (.connect, Moment.gothenburg) }),
            (16, Moment(.connected) { $0.problem = .otherVpn }), (17, Moment(.connected)),
            (18, Moment(.connected) { $0.oldFlows = true }),
            (19, Moment(.connected) { $0.lock = .off }), (20, Moment(.connected) { $0.lock = .broken }),
            (20, Moment(.connected) { $0.problem = .setupFailed }),
        ]
        #expect(Set(samples.map(\.0)) == Set(3...20))
        for (number, moment) in samples {
            guard let state = moment.state, let row = Self.rows.first(where: { $0.isTrue(moment, state) }) else { continue }
            #expect(row.number == number && Self.isRight(row, moment, state), "\(number): \(moment)")
        }
    }

    func with(_ phase: DaemonState.Phase, _ change: (inout Moment) -> Void) -> Moment {
        var moment = Moment(phase)
        change(&moment)
        return moment
    }

    /// Rows 1 and 2.
    @Test(arguments: [false, true]) func withoutAStateTheAppSaysOnlyWhatItKnows(lastWanted: Bool) {
        let moon = lastWanted ? Moon.crescent : .ring
        let loading = Moment(.checking, lastWanted: lastWanted).wording
        #expect(loading.page == .loading && loading.headline == "Loading initial app status" && loading.short == "Checking...")
        #expect(loading.second == (lastWanted ? "The VPN can be down until the service answers." : nil))
        #expect(loading.moon == moon && !loading.hasMark && loading.tone == .normal && loading.button == nil)
        let silent = Moment(.silent, lastWanted: lastWanted).wording
        #expect(silent.page == .service && silent.headline == "No answer from the Ombra service" && silent.short == silent.headline)
        #expect(silent.moon == moon && silent.hasMark && silent.second == nil && silent.button == nil)
    }

    /// UI 2.4. The first condition that is true wins.
    @Test func theWindowShowsTheFirstPageThatIsNecessary() {
        func page(asked: Bool = true, _ change: (inout DaemonState) -> Void) -> Page {
            var moment = Moment(.off, change)
            moment.loginAsked = asked
            return moment.wording.page
        }
        #expect(page(asked: false) { ($0.problem, $0.account) = (.serviceFault, nil) } == .service)
        #expect(page(asked: false) { $0.account?.loggedIn = false } == .askLogin)
        #expect(page { $0.account?.loggedIn = false } == .login)
        #expect(page { $0.account?.newAccount = true } == .newAccount)
        // Another user of this Mac made the account (SE-2).
        #expect(page {
            $0.account?.newAccount = true
            $0.account?.mine = false
        } == .main)
        #expect(page { _ in } == .main)
    }

    @Test(arguments: [
        (Place.any, "Obscura"), (Moment.gothenburg, "Gothenburg"), (.country("de"), "Germany"), (.one("exit-2"), "Gothenburg"),
        (.one("gone"), "gone"),
    ])
    func theTargetGivesThePlace(target: Place, name: String) {
        #expect(with(.connecting) { $0.target = target }.wording.headline == "Connecting to \(name)")
        #expect(with(.connecting) { ($0.target, $0.isChanging) = (target, true) }.wording.headline
            == "Changing location to \(name)")
        #expect(Moment(.connecting) { ($0.target, $0.reconnecting) = (target, true) }.wording.headline == "Reconnecting to \(name)")
        // The server in use, also for a Quick Connect.
        #expect(with(.connected) { $0.target = target }.wording.headline == "Connected to Gothenburg")
    }

    /// UI 3.4.
    @Test func anAccountWithoutTimeSaysWhatToDo() {
        func wording(_ plan: DaemonState.Plan, _ change: (inout DaemonState) -> Void = { _ in }) -> Wording {
            Moment(.off) {
                $0.account?.active = false
                $0.account?.plan = plan
                change(&$0)
            }.wording
        }
        let pay = "Top-up or subscribe to continue using Obscura."
        #expect(wording(.notStarted).headline == "Top-up or subscribe to start using Obscura" && wording(.notStarted).second == nil)
        #expect(wording(.notStarted) { $0.account?.freeMonth = true }.second
            == "You have a referral. Top-up or subscribe and get a second month for free.")
        #expect(wording(.expired).headline == "Your account has expired" && wording(.expired).second == pay)
        // The reason and the store are only in the section Account.
        let failed = wording(.paymentFailed) { $0.account?.store = .apple }
        #expect(failed.headline == "Account expired due to failed payment" && failed.second == pay)
    }

    @Test func whileTheAccountIsNotKnownTheSecondLineSaysSo() {
        let wording = with(.off) { $0.isValidating = true }.wording
        #expect(wording.second == "Validating Account..." && wording.headline == "Not connected")
        #expect(wording.button?.isEnabled == true)
        #expect(with(.connected) { $0.isValidating = true }.wording.second == "Traffic is protected.")
    }

    // MARK: The lock

    @Test(arguments: [
        (DaemonState.Lock.ok, DaemonState.Phase.connected, "lock.fill", "Leak lock on", "Leak lock on", "The last test passed."),
        (.off, .connected, "lock.badge.clock", "Leak lock not tested yet", "Leak lock not tested yet",
         "There is no test result yet."),
        (.broken, .connected, "lock.open.trianglebadge.exclamationmark", "Routing only",
         "Routing only: the leak lock does not work", LockText.failed),
        (.broken, .connecting, "lock.open.trianglebadge.exclamationmark", "Leak lock does not work", "Leak lock does not work",
         LockText.failed),
    ])
    func eachResultOfTheLockHasItsWords(lock: DaemonState.Lock, phase: DaemonState.Phase, symbol: String, text: String,
                                        menu: String, detail: String) throws {
        let words = try #require(LockText(Moment(phase) { $0.lock = lock }.state))
        #expect(words.symbol == symbol && words.text == text && words.menuText == menu && words.detail == detail)
        #expect(words.isBroken == (lock == .broken))
        #expect(LockText(Moment(phase) { ($0.lock, $0.oldFlows) = (lock, true) }.state)?.detail
            == detail + " Connections from before the connect can still be outside the VPN until they end.")
        #expect(LockText(Moment(.off) { $0.lock = lock }.state) == nil && LockText(nil) == nil)
        #expect(LockText.failed == """
            The leak lock does not work. This network, or a program that binds to Wi-Fi, can take traffic out of the VPN. Ombra \
            tries again.
            """)
    }

    /// UI 4.2 and 8.5: "strict or `lan` off", never `lan` alone (SE-7).
    @Test func onlyALockThatWorksBlocksTheLocalNetwork() {
        for (strict, lan) in [(false, true), (false, false), (true, true), (true, false)] {
            func state(_ lock: DaemonState.Lock) -> DaemonState? {
                Moment(.connected) { ($0.settings.strict, $0.settings.lan, $0.lock) = (strict, lan, lock) }.state
            }
            let isClosed = strict || !lan
            #expect(state(.ok)?.macNote == (isClosed ? "Local network blocked" : nil))
            #expect(state(.off)?.macNote == nil && state(.broken)?.macNote == nil)
            #expect(state(.broken)?.lanNote
                == (isClosed ? "The leak lock does not work, so the local network is not blocked." : nil))
            #expect(state(.ok)?.lanNote == (strict ? "Strict Leak Prevention turns this off." : nil))
        }
        #expect(Moment(.connecting) { ($0.online, $0.settings.lan) = (false, false) }.state?.macNote == "No internet connection")
    }
}
