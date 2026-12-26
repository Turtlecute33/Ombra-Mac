import Foundation
import Testing
@testable import OmbraKit

/// The hosting rules (EX-203). The cases are those of `HostingTest.kt` and `HostingRulesTest.kt` of Ombra Android.
@Suite nonisolated struct HostingTests {
    typealias Rules = DaemonState.Hosting

    static func exit(_ id: String, _ city: String, _ hosting: String?, country: String = "se") -> OmbraKit.Server {
        OmbraKit.Server(id: id, country: country, city: city, name: city, server: id, provider: "Example VPN", page: "", home: "",
                        site: 1, tier: 1, hosting: hosting)
    }

    static func relay(_ id: String, _ city: String, _ hosting: String?) -> Relay {
        Relay(id: id, country: "nl", city: city, name: city, address: "198.51.100.7", ports: [443], hosting: hosting)
    }

    static func rules(_ different: Bool = false, entry: [String] = [], exit: [String] = []) -> Rules {
        Rules(different: different, excludedEntry: entry, excludedExit: exit)
    }

    static func route(_ exit: Place = .any, _ entry: Place = .any, _ rules: Rules = .allowAll) -> RouteChoice {
        RouteChoice(exit: exit, entry: entry, rules: rules)
    }

    static func city(_ city: String, _ country: String = "se") -> Place { .city(City(country: country, city: city)) }

    static let lists = HostLists(
        exits: [exit("ea", "sto", "A"), exit("eb", "sto", "B"), exit("ea2", "got", "A"), exit("eu", "got", nil)],
        relays: [relay("ra", "ams", "A"), relay("rb", "ams", "B"), relay("ra2", "rtm", "A"), relay("ru", "rtm", nil)])
    static let (sto, got, ams, rtm) = (city("sto"), city("got"), city("ams", "nl"), city("rtm", "nl"))
    static let onlyExits = HostLists(exits: lists.exits, relays: [])
    static let onlyRelays = HostLists(exits: [], relays: lists.relays)

    // MARK: The predicate

    /// The test of `protocol.rs` compares the same table with the core.
    @Test @MainActor func theRulesPermitThePairsOfTheTableOfTheCore() throws {
        struct Row: Decodable { let rules: Rules, pairs: [[String?]] }
        let table = try JSONDecoder().decode([Row].self, from: Fixture.data(Fixture.part("hosting", as: [Any].self)))
        #expect(table.count == 8)
        let companies: [String?] = ["A", "B", nil]
        for row in table {
            let pairs = companies.flatMap { entry in companies.map { [entry, $0] } }
            #expect(pairs.filter { row.rules.allows(entry: $0[0], exit: $0[1]) } == row.pairs, "\(row.rules)")
            #expect(row.rules.isActive == (row.pairs.count < 9))
        }
    }

    @Test func aPlaceIsGoodWhenSomeServerOfTheOtherSideFits() {
        let rules = Self.rules(true, entry: ["B"])
        let others: Set<String?> = ["A", "B", nil]
        #expect(!rules.canUse("A", on: .exit, with: others), "the only allowed entry relay is at A too")
        #expect(rules.canUse("B", on: .exit, with: others) && !rules.canUse(nil, on: .exit, with: others))
        #expect(!rules.canUse("B", on: .entry, with: others) && rules.canUse("A", on: .entry, with: others))
        #expect(Rules.allowAll.canUse(nil, on: .exit, with: others))
    }

    @Test func withoutTheOtherListOnlyTheRuleOfThisHopCounts() {
        let rules = Self.rules(entry: ["A"], exit: ["B"])
        #expect(!rules.canUse("A", on: .entry, with: []) && rules.canUse("B", on: .entry, with: []))
        #expect(!rules.canUse(nil, on: .entry, with: []) && !rules.canUse("B", on: .exit, with: []))
        #expect(rules.canUse("A", on: .exit, with: []) && Rules.allowAll.canUse(nil, on: .exit, with: []))
        #expect(Self.rules(true).canUse("A", on: .exit, with: []) && !Self.rules(true).canUse(nil, on: .exit, with: []))
    }

    // MARK: A route

    @Test(arguments: [
        (route(), true), (route(.one("ea"), .one("ra")), true), (route(.one("ea"), .one("ra"), rules(true)), false),
        (route(.one("ea"), .one("rb"), rules(true)), true), (route(.one("ea"), ams, rules(true)), true),
        // Only A, and a company that nobody knows.
        (route(.one("ea"), rtm, rules(true)), false), (route(got, .any, rules(exit: ["A"])), false),
        (route(.any, .any, rules(entry: ["A", "B"])), false),
        // A place that left the list counts as any place.
        (route(.one("gone"), .one("ra"), rules(true)), true), (route(.one("ea"), .country("xx"), rules(true)), true),
        (route(.one("gone"), .any, rules(exit: ["A", "B"])), false),
    ])
    func aRouteNeedsAPairThatFitsThePlacesAndTheRules(route: RouteChoice, hasRoute: Bool) {
        #expect(route.hasRoute(in: Self.lists) == hasRoute)
        #expect(route.isBlocked(in: Self.lists) == !hasRoute)
        #expect(!route.isBlocked(in: Self.onlyExits) && !route.isBlocked(in: Self.onlyRelays))
    }

    @Test(arguments: [
        // A route stays as it is.
        (route(), nil, route()), (route(.one("eb"), .one("ra"), rules(true)), nil, route(.one("eb"), .one("ra"), rules(true))),
        // Another server of the city comes before any place. The other server of Gothenburg has no known company.
        (route(.one("ea"), .any, rules(exit: ["A"])), nil, route(sto, .any, rules(exit: ["A"]))),
        (route(.one("ea2"), .any, rules(exit: ["A"])), nil, route(.any, .any, rules(exit: ["A"]))),
        (route(.any, .one("ra"), rules(entry: ["A"])), nil, route(.any, ams, rules(entry: ["A"]))),
        (route(.any, .one("ra2"), rules(entry: ["A"])), nil, route(.any, .any, rules(entry: ["A"]))),
        (route(got, .any, rules(exit: ["A"])), nil, route(.any, .any, rules(exit: ["A"]))),
        // For the same step, the exit changes before the entry relay.
        (route(.one("ea"), .one("ra"), rules(true)), nil, route(sto, .one("ra"), rules(true))),
        (route(.one("ea"), .one("ra"), rules(entry: ["A"], exit: ["A"])), nil, route(sto, ams, rules(entry: ["A"], exit: ["A"]))),
        // One side stays.
        (route(.one("ea"), .one("ra"), rules(true)), Side.exit, route(.one("ea"), ams, rules(true))),
        (route(.one("ea"), .one("ra"), rules(true)), .entry, route(sto, .one("ra"), rules(true))),
        (route(.one("ea"), .any, rules(exit: ["A"])), .exit, nil), (route(.one("ea"), .any, rules(exit: ["A", "B"])), nil, nil),
    ] as [(RouteChoice, Side?, RouteChoice?)])
    func theSmallestChangeOfThePlacesGivesTheRoute(route: RouteChoice, keep: Side?, expected: RouteChoice?) {
        #expect(route.routed(in: Self.lists, keep: keep) == expected)
    }

    @Test func aCityOfTheEntryRelayComesBeforeAnyExit() {
        var lists = Self.lists
        lists.exits.append(Self.exit("fa", "hel", "A", country: "fi"))
        let helsinki = Self.route(Self.city("hel", "fi"), .one("ra"), Self.rules(true))
        #expect(helsinki.routed(in: lists) == Self.route(Self.city("hel", "fi"), Self.ams, Self.rules(true)))
        #expect(Self.route(.country("fi"), .any, Self.rules(exit: ["A"])).routed(in: lists)?.exit == .any)
    }

    // MARK: Each rule, place and change of a small world

    private static let sets: [[String]] = [[], ["A"], ["B"], ["A", "B"]]
    private static let allRules = [false, true].flatMap { different in
        sets.flatMap { entry in sets.map { rules(different, entry: entry, exit: $0) } }
    }
    private static let exits = [.any, sto, got, .one("gone")] + lists.exits.map { Place.one($0.id) }
    private static let entries = [.any, ams, rtm, .one("gone")] + lists.relays.map { Place.one($0.id) }

    /// The definition of a route: a loop over all pairs.
    private static func hasPair(_ route: RouteChoice) -> Bool {
        func chosen<H: OmbraKit.Host>(_ place: Place, _ hosts: [H]) -> [H] {
            place == .one("gone") ? hosts : hosts.filter(place.contains)
        }
        return chosen(route.entry, lists.relays).contains { relay in
            chosen(route.exit, lists.exits).contains { route.rules.allows(entry: relay.hosting, exit: $0.hosting) }
        }
    }

    @Test(arguments: allRules) func noRequestTakesTheLastRouteAway(old: Rules) {
        for (exit, entry) in Self.exits.flatMap({ exit in Self.entries.map { (exit, $0) } }) {
            let start = Self.route(exit, entry, old)
            #expect(start.hasRoute(in: Self.lists) == Self.hasPair(start), "\(start)")
            let routed = start.routed(in: Self.lists)
            #expect((routed != nil) == Self.hasPair(Self.route(.any, .any, old)) && routed.map(Self.hasPair) != false, "\(start)")
            for new in Self.allRules {
                let isLooser = (old.different || !new.different) && new.excludedEntry.allSatisfy(old.excludedEntry.contains)
                    && new.excludedExit.allSatisfy(old.excludedExit.contains)
                let same = Self.route(exit, entry, new)
                switch start.effect(of: .rules(new), in: Self.lists) {
                case .free: #expect(isLooser || Self.hasPair(same), "\(start) \(new)")
                case .moves(let move):
                    #expect(!isLooser && !Self.hasPair(same) && Self.hasPair(move.to) && move.to.rules == new && !move.isExit)
                    #expect(move.text.contains("exit") == (move.to.exit != exit), "\(start) \(new): \(move.text)")
                    #expect(move.text.contains("Your chosen entry relay") == (move.to.entry != entry))
                case .locked: #expect(!isLooser && !Self.hasPair(Self.route(.any, .any, new)), "\(start) \(new)")
                }
                // Without the lists only a looser rule is possible.
                for lists in [Self.onlyExits, Self.onlyRelays] {
                    #expect(start.effect(of: .rules(new), in: lists) == (isLooser ? .free : .locked))
                }
            }
            for (place, side) in Self.exits.map({ ($0, Side.exit) }) + Self.entries.map({ ($0, .entry) }) {
                let same = side == .exit ? Self.route(place, entry, old) : Self.route(exit, place, old)
                switch start.effect(of: .place(place, side), in: Self.lists) {
                case .free: #expect(Self.hasPair(same) || place == .any, "\(start) \(place)")
                case .moves(let move):
                    #expect(Self.hasPair(move.to) && !Self.hasPair(same))
                    #expect(move.to.rules == old && move.isExit == (side == .exit))
                    #expect(side == .exit ? move.to.exit == place : move.to.entry == place)
                case .locked: #expect(place != .any && !Self.hasPair(same), "\(start) \(place)")
                }
            }
        }
    }

    // MARK: The part of Settings

    private static func page(_ route: RouteChoice, _ lists: HostLists = lists) -> HostingPage { HostingPage(route, in: lists) }

    @Test func thePageHasTheCompaniesOfEachHop() {
        var lists = Self.lists
        lists.exits += [Self.exit("ez", "sto", "alpha"), Self.exit("ea3", "sto", "A")]
        let page = Self.page(Self.route(.any, .any, Self.rules(exit: ["Gone Ltd"])), lists)
        #expect(page.hasLists && !page.isBlocked && page.hops.map(\.title) == ["Entry relay", "Exit"])
        #expect(page.hops[0].switches.map(\.title) == ["A", "B"])
        #expect(page.hops[0].switches.map(\.detail) == ["2 relays", "1 relay"])
        // Sorted without case. An excluded company without a server stays, so that the user can allow it again.
        #expect(page.hops[1].switches.map(\.title) == ["A", "alpha", "B", "Gone Ltd"])
        #expect(page.hops[1].switches.map(\.detail) == ["3 servers", "1 server", "1 server", "0 servers"])
        #expect(page.hops[1].switches.map(\.isOn) == [true, true, true, false])
        #expect(page.hops[1].switches[3].effect == .free && page.hops[1].switches[3].rules == .allowAll)
        #expect(page.hops[1].switches[2].rules == Self.rules(exit: ["B", "Gone Ltd"]))
        #expect(page.hops.map(\.summary) == ["All providers", "1 excluded"])
        #expect(page.hops[0].unknown
            == "1 relay has no known provider. Ombra does not use it while a rule applies to the entry relay.")
        lists.exits.append(Self.exit("eu2", "sto", nil))
        #expect(Self.page(Self.route(), lists).hops[1].unknown
            == "2 servers have no known provider. Ombra does not use them while a rule applies to the exit.")
    }

    @Test func aSwitchSaysWhatItDoesAndTheLastCompanyOfAHopStays() throws {
        let chosen = Self.page(Self.route(.one("ea")))
        guard case .moves(let move) = chosen.hops[1].switches[0].effect else { throw CancellationError() }
        #expect(move.to == Self.route(Self.sto, .any, Self.rules(exit: ["A"])))
        #expect(chosen.hops[1].switches[1].effect == .free && chosen.hops[0].switches.allSatisfy { $0.effect == .free })
        #expect(chosen.different.effect == .free && !chosen.different.isOn && chosen.different.rules == Self.rules(true))
        #expect(chosen.different.title == "Different providers for entry and exit" && chosen.different.detail == """
            Ombra uses an entry relay and an exit at different hosting providers. The connection can be slower.
            """)

        let last = Self.page(Self.route(.any, .any, Self.rules(exit: ["A"])))
        #expect(last.hops[1].switches.map(\.effect) == [.free, .locked] && last.different.effect == .free)
        #expect(last.hops[1].switches[1].detail == "Needed: no route is left without it")
        let onlyA = Self.page(Self.route(.any, .any, Self.rules(entry: ["B"], exit: ["B"])))
        #expect(onlyA.different.effect == .locked)
        #expect(onlyA.different.detail == "Not possible now: no entry relay and exit with different known providers")
        // It can always go off, and only A to A would stay without B.
        let on = Self.page(Self.route(.any, .any, Self.rules(true, entry: ["B"])))
        #expect(on.different.isOn && on.different.effect == .free && on.hops[1].switches[1].effect == .locked)
    }

    @Test func withoutTheListsOnlyLooserRulesArePossible() {
        let route = Self.route(.any, .any, Self.rules(entry: ["A"]))
        let none = Self.page(route, HostLists(exits: [], relays: []))
        #expect(!none.hasLists && !none.isBlocked && none.different.effect == .locked && none.hops.count == 1)
        // The number of its servers is not known, and "needed" is not the reason.
        #expect(none.hops[0].switches.map(\.detail) == [nil] && none.hops[0].switches[0].effect == .free)
        #expect(none.hops[0].unknown == nil)
        #expect(none.different.detail?.hasPrefix("Ombra uses") == true)
        let exits = Self.page(route, Self.onlyExits).hops[1].switches
        #expect(exits.map(\.effect) == [.locked, .locked] && exits.map(\.detail) == ["2 servers", "1 server"])
        #expect(Self.page(Self.route(), HostLists(exits: [], relays: [])).hops.isEmpty)
    }

    @Test func rulesThatNewListsLeaveWithoutARouteShow() {
        let page = Self.page(Self.route(.any, .any, Self.rules(exit: ["A", "B"])))
        #expect(page.isBlocked && page.hops[1].switches.allSatisfy { $0.effect == .free })
        #expect(page.hops[0].switches.map(\.effect) == [.locked, .locked] && page.hops[0].switches[0].detail == "2 relays")
        // A clash of the places alone is no lost route: another place has one.
        let clash = Self.route(.one("ea"), .one("ra"), Self.rules(true))
        #expect(clash.isBlocked(in: Self.lists) && !Self.page(clash).isBlocked)
    }

    // MARK: Texts

    @Test func theMarkCountsEachCompanyOneTime() {
        #expect(Rules.allowAll.mark == nil && Self.rules(true).mark == "Different hosting providers")
        #expect(Self.rules(entry: ["A", "B"], exit: ["B", "C"]).mark == "3 hosting providers excluded")
        #expect(Self.rules(entry: ["A"], exit: ["A"]).mark == "1 hosting provider excluded")
        #expect(Self.rules(true, exit: ["A"]).mark == "Different providers, 1 excluded")
    }

    @Test func aQuestionNamesTheSidesThatChangeAndTheNewPlace() {
        func move(_ request: RouteRequest, _ old: RouteChoice, _ new: RouteChoice) -> [String] {
            let move = RouteMove(request, from: old, to: new, in: Self.lists)
            return [move.title, move.text]
        }
        let old = Self.route(.one("ea"), .one("ra"))
        #expect(move(.rules(.allowAll), old, Self.route(Self.sto, .one("ra"))) == [
            "Change your location too?", "Your chosen exit does not fit this rule. Ombra then uses another exit server in sto.",
        ])
        #expect(move(.rules(.allowAll), old, Self.route(.any, Self.ams)) == ["Change your location too?", """
            Your chosen exit does not fit this rule. Ombra then uses Quick Connect.

            Your chosen entry relay does not fit this rule. Ombra then uses another entry relay in ams.
            """])
        #expect(move(.place(.one("ea"), .exit), old, Self.route(.one("ea"), .any)) == ["Change the entry relay too?", """
            Your hosting provider rules do not allow this exit with your entry relay. Ombra then uses the fastest entry relay.
            """])
        #expect(move(.place(.one("ra"), .entry), old, Self.route(Self.sto, .one("ra"))) == ["Change the exit too?", """
            Your hosting provider rules do not allow this entry relay with your exit. Ombra then uses another exit server in sto.
            """])
    }

    @Test func aRowShowsTheCompanyWhenItIsKnown() {
        let (known, unknown) = (Self.lists.exits[0], Self.lists.exits[3])
        #expect(known.detail(isExcluded: false) == "A · Data centre 1 · Tier 1" && known.detail(isExcluded: true) == "A")
        #expect(unknown.detail(isExcluded: false) == "Example VPN · Data centre 1 · Tier 1")
        // The operator would read as the excluded company.
        #expect(unknown.detail(isExcluded: true) == "")
        let relays = [Self.lists.relays[0], Self.lists.relays[3]]
        #expect(relays.map { $0.detail(isExcluded: false) } == ["A · 198.51.100.7", "198.51.100.7"])
        #expect(relays.map { $0.detail(isExcluded: true) } == ["A", ""])
        var state = Moment(.connected).state!
        #expect(state.note(known) == "Example VPN" && state.note(Self.lists.relays[0]) == nil)
        state.settings.hosting = Self.rules(true)
        #expect(state.note(known) == "A" && state.note(Self.lists.relays[0]) == "A" && state.note(unknown) == nil)
    }

    @Test func noRelayHasAnotherReasonOnlyIfTheRulesRefuseSomeRelays() {
        #expect(!Self.route().limitsEntry(in: Self.lists))
        #expect(!Self.route(.any, .any, Self.rules(exit: ["A"])).limitsEntry(in: Self.lists))
        #expect(Self.route(.any, .any, Self.rules(entry: ["A"])).limitsEntry(in: Self.lists))
        #expect(!Self.route(.any, .one("rb"), Self.rules(entry: ["A"])).limitsEntry(in: Self.lists))
        #expect(Self.route(.one("ea"), Self.ams, Self.rules(true)).limitsEntry(in: Self.lists))
    }
}

/// The hosting rules in the model and the navigator: which commands go out. The cases of `HostingViewModelTest.kt`,
/// `LocationsViewModelTest.kt` and `ConnectStateTest.kt` that the Mac has too.
@Suite(.timeLimit(.minutes(1))) struct HostingChoiceTests {
    let client = FakeClient()
    let clock = FakeClock()
    let app: AppModel
    let navigator: Navigator

    init() {
        let preferences = Preferences(defaults: MemoryDefaults())
        (preferences.loginAsked, preferences.exitChangeExplained) = (true, true)
        app = AppModel(client: client, preferences: preferences, hasHomebrew: true, sleep: clock.sleep)
        navigator = Navigator(app: app, preferences: preferences, actions: Navigator.Actions(
            openWindow: {}, openURL: { _ in }, openVPNSettings: {}, copy: { _ in }, saveDiagnostics: {}))
    }

    /// `target` nil: the VPN is off.
    func start(_ target: Place?, entry: Place = .any, last: Place = .any, _ rules: DaemonState.Hosting = .allowAll,
               problem: Code? = nil, lists: HostLists = HostingTests.lists) async {
        let state = DaemonState.sample(target == nil ? "off" : "connecting") {
            ($0.target, $0.last, $0.problem, $0.settings.entry, $0.settings.hosting) = (target, last, problem, entry, rules)
        }
        app.open()
        await settle()
        client.answer(DaemonMessage(ok: true, version: "0.1.0", state: state, exits: lists.exits, relays: lists.relays))
        await settle()
    }

    /// The commands after `hello`. Each one gets this answer, and the next one can follow.
    func commands(_ error: Code? = nil) async -> [Request] {
        for _ in 0..<3 {
            await settle()
            client.answer(error.map { DaemonMessage(error: $0) } ?? DaemonMessage(ok: true), to: .set)
        }
        await settle()
        return Array(client.sent.dropFirst())
    }

    var question: String? { navigator.dialog?.title }
    var different: DaemonState.Hosting { HostingTests.rules(true) }

    @Test func aChoiceThatFitsGoesOutAtOnce() async {
        await start(nil, entry: .one("ra"), different)
        navigator.connect(.one("eb"))
        #expect(client.sent.last == .connect(.one("eb")) && question == nil)
    }

    @Test func anExitThatNeedsAnotherEntryRelayAsksFirstAndThenChangesBoth() async throws {
        await start(nil, entry: .one("ra"), different)
        navigator.connect(.one("ea"))
        let dialog = try #require(navigator.dialog)
        #expect(dialog.title == "Change the entry relay too?" && dialog.button == "Change Both")
        #expect(dialog.text?.hasSuffix("another entry relay in ams.") == true)
        #expect(await commands().isEmpty)
        navigator.confirm(dialog)
        #expect(await commands() == [.set(Change(entry: HostingTests.ams)), .connect(.one("ea"))])
        #expect(navigator.dialog == nil && navigator.moveError == nil)
    }

    @Test func anEntryRelayThatNeedsAnotherExitAsksOnlyWhileAnExitIsChosen() async throws {
        await start(.one("ea"), entry: .one("rb"), different)
        #expect(await navigator.useEntry(.one("ra")) == nil)
        let dialog = try #require(navigator.dialog)
        #expect(dialog.title == "Change the exit too?")
        navigator.confirm(dialog)
        #expect(await commands() == [.set(Change(entry: .one("ra"))), .connect(HostingTests.sto)])
    }

    @Test func whileTheVPNIsOffAnEntryRelayNeedsNoQuestion() async {
        await start(nil, entry: .one("rb"), last: .one("ea"), different)
        Task.immediate { _ = await navigator.useEntry(.one("ra")) }
        #expect(await commands() == [.set(Change(entry: .one("ra")))])
        #expect(question == nil)
    }

    @Test func anExcludedPlaceDoesNothingAndQuickConnectAlwaysWorks() async {
        await start(nil, HostingTests.rules(exit: ["A"]))
        #expect(app.isExcluded(.one("ea")) && app.isExcluded(HostingTests.got) && !app.isExcluded(HostingTests.sto))
        #expect(!app.isExcluded(.any) && !app.isExcluded(.one("gone")))
        #expect(!app.permits(on: .exit)("A") && !app.permits(on: .exit)(nil) && app.permits(on: .entry)(nil))
        navigator.connect(HostingTests.got)
        #expect(await commands().isEmpty)
        #expect(question == nil)
        navigator.main()
        #expect(await commands() == [.connect(.any)])
    }

    @Test func aRuleThatNeedsAnotherPlaceChangesBothWithOneYes() async throws {
        await start(.one("ea"), entry: .one("ra"))
        let item = try #require(app.hosting?.hops[1].switches.first)
        guard case .moves(let move) = item.effect else { throw CancellationError() }
        (navigator.section, navigator.dialog) = (.settings, .move(move))
        navigator.confirm(.move(move))
        #expect(await commands() == [.set(Change(hosting: HostingTests.rules(exit: ["A"]))), .connect(HostingTests.sto)])
    }

    @Test func anErrorLeavesTheExitAndShowsOnThePageOfTheQuestion() async throws {
        await start(.one("ea"), entry: .one("ra"))
        guard case .moves(let move) = app.hosting?.different.effect else { throw CancellationError() }
        for section in [Navigator.Section.settings, .connection] {
            navigator.section = section
            navigator.confirm(.move(move))
            #expect(await commands(.saveFailed).allSatisfy { $0 == .set(Change(hosting: different)) })
            #expect(navigator.moveError == .saveFailed && navigator.section == (section == .settings ? .settings : .location))
        }
        navigator.section = .help
        #expect(navigator.moveError == nil)
        // The next choice ends it too, also one that needs no question.
        navigator.confirm(.move(move))
        #expect(await commands(.saveFailed).count == 3)
        #expect(navigator.moveError == .saveFailed)
        #expect(navigator.isFree(.rules(.allowAll)) && navigator.moveError == nil && navigator.dialog == nil)
        #expect(!navigator.isFree(.rules(different)) && navigator.dialog == .move(move))
    }

    @Test func newListsWhileTheQuestionIsOpenGiveANewQuestionOrNone() async throws {
        await start(.one("ea"), entry: .one("ra"))
        guard case .moves(let move) = app.hosting?.different.effect else { throw CancellationError() }
        // The other server of the city leaves the list.
        client.push(DaemonMessage(exits: HostingTests.lists.exits.filter { $0.id != "eb" }))
        await settle()
        navigator.confirm(.move(move))
        #expect(await commands().isEmpty)
        let new = try #require(navigator.dialog)
        #expect(new != .move(move) && new.text?.contains("another entry relay in ams") == true)
        // Now the chosen server has another company.
        client.push(DaemonMessage(exits: [HostingTests.exit("ea", "sto", "B")]))
        await settle()
        navigator.confirm(new)
        #expect(await commands() == [.set(Change(hosting: different))])
        // Without a route, nothing changes.
        client.push(DaemonMessage(exits: [HostingTests.exit("ea", "sto", nil)]))
        await settle()
        navigator.confirm(new)
        #expect(await commands().count == 1)
        #expect(navigator.dialog == nil)
    }

    @Test func anotherServerIsOneThatTheRulesAllowWithTheEntryRelay() async {
        var lists = HostingTests.lists
        lists.exits.append(HostingTests.exit("ec", "sto", "C"))
        await start(.one("ea"), entry: .one("rb"), different, lists: lists)
        #expect(app.nextServer?.id == "ec", "eb is at the company of the entry relay")
        client.push(DaemonMessage(state: .sample("connected") {
            ($0.tunnel!.exit, $0.tunnel!.relay, $0.settings.hosting) = (lists.exits[4], lists.relays[0], different)
        }))
        await settle()
        #expect(app.nextServer?.id == "eb", "the entry relay in use counts, and ea is at its company")
    }

    /// Nobody asks here: the switch names the place before the click.
    @Test func theSwitchUsesTheNearestAllowedPlaceOfTheLastChoice() async {
        await start(nil, last: .one("ea"), HostingTests.rules(exit: ["A"]))
        #expect(app.last == HostingTests.sto && app.state?.last == .one("ea"))
        guard case .toggle(_, let hint, _, _) = app.menu.first else { return }
        #expect(hint == "Connect to sto, SE")
        navigator.toggle()
        #expect(client.sent.last == .connect(HostingTests.sto))
    }

    @Test func theFixOfNoAllowedServerGoesToAnAllowedPlaceOrToTheRules() async {
        await start(.one("ea"), entry: .one("ra"), different, problem: .noAllowedServer)
        #expect(app.notice?.fixes == [.allowedLocation] && app.wording.headline == "Cannot connect")
        navigator.perform(.allowedLocation)
        #expect(await commands() == [.connect(HostingTests.sto)])
        client.push(DaemonMessage(exits: [HostingTests.exit("ea", "sto", "A")], relays: [HostingTests.relay("ra", "ams", "A")]))
        await settle()
        #expect(app.notice?.fixes == [.settings(.hosting)])
        navigator.perform(.settings(.hosting))
        #expect(navigator.section == .settings && navigator.settingsPart == .hosting)
    }
}
