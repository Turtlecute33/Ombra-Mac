import Foundation
import Testing
@testable import OmbraKit

/// The status menu as a list of values (UI 5.2 to 5.4).
@Suite nonisolated struct MenuTests {
    static let version = "v\(Texts.version)"
    static let gothenburg = City(country: "se", city: "got")
    static let berlin = City(country: "de", city: "ber")
    /// "Connect via..." without a pin, with Gothenburg as the last choice.
    static let via = MenuRow.connectVia([
        .place(.any, title: "Quick Connect", isUsed: false), .header("Pinned Locations"),
        .note("Pinned locations will appear here"),
        .header("Current Selection"), .place(.city(gothenburg), title: "Gothenburg", isUsed: true), .separator, .more,
    ], isEnabled: true)
    /// The rows that are always there.
    static let end: [MenuRow] = [.separator, .saveDiagnostics(isEnabled: true), .version(version), .quit]

    static func toggle(_ line: String, hint: String? = nil, isOn: Bool = false, isEnabled: Bool = true) -> MenuRow {
        .toggle(line: line, hint: hint, isOn: isOn, isEnabled: isEnabled)
    }

    /// A state of UI 3.1, and the rows above "Connect via...".
    @Test(arguments: [
        ("3", Moment(.connecting) { $0.problem = .serviceFault },
         [toggle("Service fault"), .lock("Leak lock on", isBroken: false)]),
        ("4", changed(Moment(.connected)) { $0.pending = .disconnect },
         [toggle("Disconnecting...", isEnabled: false), .lock("Leak lock on", isBroken: false)]),
        ("5", Moment(.off) { $0.problem = .unlockFailed }, [toggle("The lock did not open")]),
        ("6", Moment(.connecting) { $0.account?.loggedIn = false },
         [toggle("Log in, or disconnect"), .lock("Leak lock on", isBroken: false)]),
        ("7", Moment(.off) { $0.account?.loggedIn = false }, [toggle("Not Connected")]),
        ("9", Moment(.off) { $0.online = false }, [toggle("Offline", isEnabled: false)]),
        ("10", Moment(.off), [toggle("Not Connected", hint: "Connect to Gothenburg, SE")]),
        ("10, a refused connect", NoticeTests.refused(.otherVpn), [
            toggle("Not Connected", hint: "Connect to Gothenburg, SE"),
            .problem("Another VPN is on. Turn it off first, also its connect on demand switch."), .fix(.vpnSettings),
        ]),
        // The sentence about the traffic comes before the reason (XP-3).
        ("11", Moment(.connecting) { $0.problem = .udpBlocked }, [
            toggle("Cannot connect", hint: "Click to Cancel"), .lock("Leak lock on", isBroken: false),
            .problem("Internet traffic waits. Do the step below, or cancel. UDP seems blocked on this network."),
            .fix(.set(Change(transport: .stealth))),
        ]),
        ("11, another VPN", Moment(.connecting) { $0.problem = .otherVpn }, [
            toggle("Another VPN is on", hint: "Click to Cancel"), .lock("Leak lock on", isBroken: false),
            .problem("""
                The traffic of this Mac does not use Ombra now. Another VPN took over the connection. Turn it off, also its \
                connect on demand switch. Ombra then continues by itself.
                """), .fix(.vpnSettings),
        ]),
        ("12", Moment(.connecting) { $0.online = false },
         [toggle("Offline", hint: "Click to Cancel"), .lock("Leak lock on", isBroken: false)]),
        ("13", changed(Moment(.connecting)) { $0.isChanging = true },
         [toggle("Connecting...", hint: "Click to Cancel"), .lock("Leak lock on", isBroken: false)]),
        ("14", Moment(.connecting) { ($0.reconnecting, $0.lock) = (true, .off) },
         [toggle("Reconnecting...", hint: "Click to Cancel"), .lock("Leak lock not tested yet", isBroken: false)]),
        ("15 with an old error", NoticeTests.connecting(.noRelay), [
            toggle("Connecting...", hint: "Click to Cancel"), .lock("Leak lock on", isBroken: false), .problem(NoticeTests.relay),
            .fix(.set(Change(transport: .tcpTls))), .fix(.disconnectToSignIn),
        ]),
        // The notice of the lock is the lock line here.
        ("15 with a broken lock", Moment(.connecting) { $0.lock = .broken },
         [toggle("Connecting...", hint: "Click to Cancel"), .lock("Leak lock does not work", isBroken: true)]),
        ("16", Moment(.connected) { $0.problem = .otherVpn }, [
            toggle("Another VPN is on", isOn: true), .lock("Leak lock on", isBroken: false),
            .problem("""
                Another VPN took over the connection. Turn it off, also its connect on demand switch. Ombra then continues by \
                itself.
                """), .fix(.vpnSettings),
        ]),
        ("17", Moment(.connected), [toggle("Connected to Gothenburg", isOn: true), .lock("Leak lock on", isBroken: false)]),
        ("20", Moment(.connected) { $0.lock = .broken },
         [toggle("Connected to Gothenburg", isOn: true), .lock("Routing only: the leak lock does not work", isBroken: true)]),
        ("sign in now", changed(Moment(.off)) { $0.isSigningIn = true }, [
            toggle("Not Connected", hint: "Connect to Gothenburg, SE"),
            .problem("""
                Sign in to the network now, then connect again. If no sign-in window opens, open captive.apple.com in your \
                browser.
                """),
        ]),
        ("old connections in strict mode", Moment(.connected) { ($0.settings.strict, $0.oldFlows) = (true, true) },
         [toggle("Connected to Gothenburg", isOn: true), .lock("Leak lock on", isBroken: false)]),
        ("the donation", changed(Moment(.off)) { $0.isDonating = true },
         [toggle("Not Connected", hint: "Connect to Gothenburg, SE")]),
    ] as [(String, Moment, [MenuRow])])
    func eachStateHasItsRowsInTheOrderOfTheTable(name: String, moment: Moment, top: [MenuRow]) {
        #expect(moment.menu == top + [Self.via, .separator, .open] + Self.end, "row \(name)")
    }

    static func changed(_ moment: Moment, _ change: (inout Moment) -> Void) -> Moment { NoticeTests.changed(moment, change) }

    /// Rows 1 and 2.
    @Test func withoutAStateTheMenuHasOnlyWhatWorks() {
        let via = MenuRow.connectVia([.place(.any, title: "Quick Connect", isUsed: false), .note("Loading Locations..."), .separator,
                                      .more], isEnabled: true)
        let rest: [MenuRow] = [via, .separator, .open, .separator, .saveDiagnostics(isEnabled: false), .version(Self.version),
                               .quit]
        #expect(Moment(.checking, lastWanted: true).menu == [Self.toggle("Checking...", isEnabled: false)] + rest)
        // A click opens the page that helps.
        #expect(Moment(.silent, lastWanted: true).menu == [Self.toggle("No answer from the Ombra service")] + rest)
    }

    /// The table of UI 5.3.
    @Test(arguments: [
        (Place.any, "Connect via Quick Connect"), (.city(gothenburg), "Connect to Gothenburg, SE"),
        (.country("se"), "Connect to Sweden"), (.one("exit-2"), "Connect to Gothenburg, se-got-wg-002"),
    ])
    func withThePointerTheSwitchSaysWhereItConnects(last: Place, hint: String) {
        #expect(Moment(.off) { $0.last = last }.menu.first == Self.toggle("Not Connected", hint: hint))
        #expect(Moment(.connected) { $0.last = last }.menu.first == Self.toggle("Connected to Gothenburg", isOn: true))
    }

    /// UI 5.4.
    @Test func theSubmenuHasThePinsAndTheLastChoice() {
        func rows(_ last: Place, _ pins: [City]) -> [ViaRow] {
            for case .connectVia(let rows, _) in Moment(.off, { ($0.last, $0.pins) = (last, pins) }).menu { return rows }
            return []
        }
        let end = [ViaRow.separator, .more]
        func quick(_ isUsed: Bool) -> [ViaRow] {
            [.place(.any, title: "Quick Connect", isUsed: isUsed), .header("Pinned Locations")]
        }
        func pin(_ city: City, _ title: String, _ isUsed: Bool) -> ViaRow { .place(.city(city), title: title, isUsed: isUsed) }
        #expect(rows(.any, []) == quick(true) + [.note("Pinned locations will appear here")] + end)
        // In the order of pinning. A pin without a server in the list is hidden.
        #expect(rows(.city(Self.gothenburg), [Self.gothenburg, City(country: "no", city: "osl"), Self.berlin])
            == quick(false) + [pin(Self.gothenburg, "Gothenburg, SE", true), pin(Self.berlin, "Berlin, DE", false)] + end)
        for (last, title) in [(Place.one("exit-1"), "Gothenburg, se-got-wg-001"), (.country("de"), "Germany"),
                              (.city(Self.gothenburg), "Gothenburg")] {
            let selection = [ViaRow.header("Current Selection"), .place(last, title: title, isUsed: true)]
            #expect(rows(last, [Self.berlin]) == quick(false) + [pin(Self.berlin, "Berlin, DE", false)] + selection + end)
        }
    }

    /// The daemon asks again hours later, so "Loading" would stay for all this time (AP-24).
    @Test func anEmptyListSaysLoadingOnlyWhileARequestRuns() {
        var moment = Moment(.off) { $0.last = .any }
        moment.exits = []
        let rows = [ViaRow.place(.any, title: "Quick Connect", isUsed: true), .note("No exit servers found"), .separator, .more]
        #expect(moment.menu.contains(.connectVia(rows, isEnabled: true)))
    }

    /// EX-203.
    @Test func aPlaceThatTheHostingRulesExcludeIsOff() {
        var moment = Moment(.off) { ($0.last, $0.pins) = (.one("exit-1"), [Self.gothenburg, Self.berlin]) }
        moment.excluded = [.city(Self.berlin), .one("exit-1")]
        let rows = moment.menu.flatMap { row in if case .connectVia(let rows, _) = row { rows } else { [ViaRow]() } }
        let places = rows.compactMap { row in
            if case .place(let place, _, _, let isExcluded) = row { (place, isExcluded) } else { nil as (Place, Bool)? }
        }
        #expect(places.map(\.0) == [.any, .city(Self.gothenburg), .city(Self.berlin), .one("exit-1")])
        #expect(places.map(\.1) == [false, false, true, true])
    }

    /// Item 8 of UI 5.2.
    @Test func theAccountRowComesTenDaysBeforeTheEnd() {
        func row(days: Double, _ change: (inout DaemonState) -> Void = { _ in }) -> MenuRow? {
            let moment = Moment(.off) {
                $0.account?.until = 1_790_000_000 + Int(days * 86400)
                change(&$0)
            }
            let menu = moment.menu
            guard let place = menu.firstIndex(where: { if case .account = $0 { true } else { false } }) else { return nil }
            #expect(Array(menu[(place - 2)...(place - 1)]) == [.open, .separator] && Array(menu[(place + 1)...]) == Self.end)
            return menu[place]
        }
        func soon(_ badge: String) -> MenuRow {
            .account(title: "Fund your account...", subtitle: "Account expires soon", badge: badge, isExpired: false)
        }
        let expired = MenuRow.account(title: "Fund your account...", subtitle: "Account is expired", badge: nil, isExpired: true)
        #expect(row(days: 11) == nil && row(days: 10.9) == soon("in 10 days") && row(days: 2) == soon("in 2 days"))
        #expect(row(days: 1.9) == soon("in 1 day") && row(days: 0.9) == soon("in < 1 day"))
        #expect(row(days: -1) == soon("in < 1 day"))
        #expect(row(days: 5) { $0.account?.renews = true } == nil && row(days: 5) { $0.account?.until = nil } == nil)
        // XP-12.
        #expect(row(days: 5) { $0.account?.active = false } == expired)
        #expect(row(days: 5) {
            $0.account?.active = false
            $0.account?.renews = true
            $0.account?.until = nil
        } == expired)
        #expect(row(days: 5) { $0.account?.newAccount = true } == nil && row(days: 5) { $0.account?.loggedIn = false } == nil)
    }

    /// The menu has no live numbers (E11).
    @Test func theOtherServerAndTheSwitchesComeFromTheModel() {
        let moment = Moment(.connected)
        let menu = MenuRow.list(state: moment.state, isChecking: false, wording: moment.wording, notice: nil, account: moment.account,
                                exits: [], isLoading: true, last: .any, isExcluded: { _ in false }, hasNextServer: true,
                                canConnect: false)
        #expect(menu[2...4] == [.connectVia([.place(.any, title: "Quick Connect", isUsed: false), .note("Loading Locations..."),
                                             .separator, .more], isEnabled: false), .anotherServer, .separator])
        #expect(menu.suffix(4) == [.separator, .saveDiagnostics(isEnabled: true), .version(Self.version), .quit])
    }

    /// Whatever the state: the same items in the same order (UI 5.2), and no "Dismiss".
    @Test func eachMomentHasTheItemsOfTheTable() {
        @Sendable func number(_ row: MenuRow) -> Int {
            switch row {
            case .toggle: 1
            case .lock: 2
            case .problem: 3
            case .fix: 4
            case .connectVia: 5
            case .anotherServer: 6
            case .open: 7
            case .account: 8
            case .saveDiagnostics: 9
            case .version: 10
            case .quit: 11
            case .separator: 0
            }
        }
        #expect(Moment.all { moment, state in
            let (menu, notice) = (moment.menu, moment.notice)
            let numbers = menu.map(number).filter { $0 > 0 }
            let isInMenu = notice?.isInMenu == true
            let fixes = isInMenu ? notice?.fixes.filter { $0 != .dismiss } ?? [] : []
            return numbers != numbers.sorted() || numbers.first != 1 || !numbers.reversed().starts(with: [11, 10, 9, 7, 5])
                || numbers.contains(2) != (state.phase != .off) || numbers.contains(3) != isInMenu
                || menu.filter { number($0) == 4 } != fixes.map(MenuRow.fix)
                || menu.count(where: { $0 == .separator }) != 2
        } == [])
    }
}
