import Foundation
import Testing
@testable import Ombra
@testable import OmbraKit

/// What Connection and Location show of the lists, and what a click does (UI 4.1, 6.2).
@Suite(.timeLimit(.minutes(1))) struct LocationsTests {
    let client = FakeClient()
    let clock = FakeClock()
    let app: AppModel
    let navigator: Navigator
    let gothenburg = Place.city(City(country: "se", city: "got"))
    let berlin = Place.city(City(country: "de", city: "ber"))

    init() {
        let preferences = Preferences(defaults: MemoryDefaults())
        preferences.loginAsked = true
        app = AppModel(client: client, preferences: preferences, hasHomebrew: true, sleep: clock.sleep)
        navigator = Navigator(app: app, preferences: preferences, actions: Navigator.Actions(
            openWindow: {}, openURL: { _ in }, openVPNSettings: {}, copy: { _ in }, saveDiagnostics: {}))
    }

    /// A state of `Moment`, whose list has two servers in Gothenburg and one in Berlin.
    func start(_ phase: DaemonState.Phase, exits: [OmbraKit.Server] = Moment.exits,
               _ change: (inout DaemonState) -> Void = { _ in }) async {
        app.sessionChanged(isActive: false)
        app.sessionChanged(isActive: true)
        await settle()
        client.answer(DaemonMessage(ok: true, state: Moment(phase, change).state, exits: exits, relays: []))
        await settle()
    }

    /// The `connect` that a click on the row sends, or nil.
    func click(_ place: Place) async -> Request? {
        let count = client.sent.count
        navigator.connect(place)
        await settle()
        let sent = client.sent.count > count ? client.sent.last : nil
        if sent != nil {
            client.answer(DaemonMessage(error: .other), to: .connect)
            await settle()
        }
        return sent
    }

    /// EX-84, EX-78 and XP-8.
    @Test func aClickOnARowConnectsExceptOnTheOneInUse() async {
        let (first, second) = (Place.one("exit-1"), Place.one("exit-2"))
        let all = [gothenburg, berlin, first, second, .country("se"), .any]
        // The choice of a city: the city and its server in use do nothing.
        await start(.connected)
        for place in all {
            let isInUse = place == gothenburg || place == first
            #expect(app.isCurrent(place) == isInUse)
            #expect(await click(place) == (isInUse ? nil : .connect(place)), "\(place)")
        }
        // The choice of one server: its city is a new choice, back to all servers of it.
        await start(.connected) { $0.target = first }
        for place in all {
            #expect(app.isCurrent(place) == (place == first))
            #expect(await click(place) == (place == first ? nil : .connect(place)), "\(place)")
        }
        // A Quick Connect shows the city that it found.
        await start(.connected) { $0.target = .any }
        #expect(app.isCurrent(gothenburg) && app.isCurrent(first) && !app.isCurrent(.any))
        // The running target is a new try at once.
        await start(.connecting)
        #expect(!app.isCurrent(gothenburg))
        #expect(await click(gothenburg) == .connect(gothenburg))
        await start(.off)
        #expect(await click(gothenburg) == .connect(gothenburg))
    }

    /// AP-15. The row, its tooltip and VoiceOver.
    @Test func theRowInUseHasItsWordOnlyWhileOmbraHasTheTraffic() async {
        func row() -> LocationRowView? {
            let rows = LocationRows(hosts: app.exits, pins: [], inUse: app.tunnel?.exit, isCurrent: app.isCurrent,
                                    permits: { _ in true }, search: "", open: [])
            return rows.part("", [gothenburg]).rows.first.map {
                LocationRowView(row: $0, side: .exit, inUse: app.inUse, isSelected: false, isEnabled: true, choose: {}, toggle: {},
                                pin: {})
            }
        }
        await start(.connected)
        #expect(row()?.word == "Connected" && row()?.label == "Gothenburg, Sweden, 2 servers, Connected"
            && row()?.help == "Connected")
        await start(.connected) { $0.problem = .otherVpn }
        #expect(row()?.word == nil && row()?.label == "Gothenburg, Sweden, 2 servers" && row()?.help == "Another VPN is on")
        app.disconnect()
        #expect(row()?.word == nil && app.inUse == nil && row()?.help == "Click to connect")
    }

    /// UI 0.4. The servers are those of `PlacesTests`: Vienna, Berlin, Frankfurt, Gothenburg, two in Stockholm, and Zürich.
    @Test func theListHasOneRowForEachCountryAndItsCitiesBelowIt() {
        let (sweden, stockholm) = (Place.country("se"), Place.city(City(country: "se", city: "sto")))
        let (gothenburg, server) = (Place.city(City(country: "se", city: "got")), Place.one("se-sto-002"))
        func rows(_ search: String = "", open: [Place] = [], chosen: Place? = nil, running: Place? = nil) -> [LocationRow] {
            LocationRows(hosts: PlacesTests.servers, pins: [stockholm], inUse: PlacesTests.servers[4], running: running,
                         chosen: chosen, isCurrent: { $0 == gothenburg }, permits: { _ in true }, search: search,
                         open: Set(open.map { LocationRow.ID(part: "Europe", place: $0) })).continents.flatMap(\.rows)
        }
        func row(_ title: String, in rows: [LocationRow]) -> LocationRow? { rows.first { $0.title == title } }

        // Each country is closed at first. Only a city has a pin.
        let closed = rows()
        #expect(closed.map(\.title) == ["Austria", "Germany", "Sweden", "Switzerland"])
        #expect(closed.map(\.detail) == ["1 city · 1 server", "2 cities · 2 servers", "2 cities · 3 servers", "1 city · 1 server"])
        #expect(closed.allSatisfy { $0.isOpen == false && !$0.canPin && $0.indent == 0 && $0.country != nil })
        #expect(closed.map(\.id.place)[2] == sweden)
        // The server in use is in Gothenburg. A click on its country is a new choice.
        #expect(closed.map(\.isInUse) == [false, false, true, false] && closed.allSatisfy { !$0.isCurrent })

        // An open country: its cities have no flag and no country in their line, and they have the pin.
        let open = rows(open: [sweden])
        #expect(open.map(\.title) == ["Austria", "Germany", "Sweden", "Gothenburg", "Stockholm", "Switzerland"])
        let city = try? #require(row("Stockholm", in: open))
        #expect(city?.indent == 1 && city?.country == nil && city?.detail == "" && city?.count == "2 servers")
        #expect(city?.canPin == true && city?.isPinned == true && city?.isOpen == false)
        // One server: no arrow.
        #expect(row("Gothenburg", in: open)?.isOpen == nil && row("Gothenburg", in: open)?.count == "1 server")
        #expect(row("Gothenburg", in: open)?.isPinned == false && row("Gothenburg", in: open)?.isCurrent == true)
        let view = city.map {
            LocationRowView(row: $0, side: .exit, inUse: nil, isSelected: false, isEnabled: true, choose: {}, toggle: {}, pin: {})
        }
        // VoiceOver hears what the eye gets from the row and from the row of the country above it.
        #expect(view?.label == "Stockholm, Sweden, 2 servers, Pinned")
        let running = row("Gothenburg", in: rows(open: [sweden], running: gothenburg)).map {
            LocationRowView(row: $0, side: .exit, inUse: nil, isSelected: false, isEnabled: true, choose: {}, toggle: {}, pin: {})
        }
        #expect(running?.label == "Gothenburg, Sweden, 1 server, Connecting")

        // An open city: its servers are one step further in.
        let servers = rows(open: [sweden, stockholm]).filter(\.isSmall)
        #expect(servers.map(\.title) == ["se-sto-wg-001", "se-sto-wg-002"] && servers.allSatisfy { $0.indent == 2 && !$0.canPin })

        // A closed row has the marks of the place below it (UO-10). An open one leaves them to that place.
        for (place, isRunning) in [(server, false), (stockholm, false), (stockholm, true)] {
            let (chosen, running) = isRunning ? (nil, place) : (place, nil)
            func marks(_ open: [Place]) -> [String] {
                rows(open: open, chosen: chosen, running: running).filter { isRunning ? $0.isRunning : $0.isChosen }.map(\.title)
            }
            #expect(marks([]) == ["Sweden"], "\(place)")
            #expect(marks([sweden]) == ["Stockholm"], "\(place)")
            #expect(marks([sweden, stockholm]) == (place == server ? isRunning ? [] : ["se-sto-wg-002"] : ["Stockholm"]), "\(place)")
        }
        // The choice of a country marks only the country.
        #expect(rows(open: [sweden], chosen: sweden).filter(\.isChosen).map(\.title) == ["Sweden"])

        // A search shows the cities of a country that it finds, without an arrow for the country.
        let found = rows("swed")
        #expect(found.map(\.title) == ["Sweden", "Gothenburg", "Stockholm"] && found[0].isOpen == nil && found[0].isResult)
        #expect(found.map(\.indent) == [0, 1, 1])
        // A city alone has its flag and its country: the row of the country would mean all its cities.
        let alone = rows("stock")
        #expect(alone.map(\.title) == ["Stockholm"] && alone[0].indent == 0 && alone[0].country == "se")
        #expect(alone[0].detail == "Sweden" && alone[0].count == "2 servers" && alone[0].isResult)
        let one = rows("se-sto-wg-002")
        #expect(one.map(\.title) == ["Stockholm", "se-sto-wg-002"] && !one[0].isResult && one[1].isSmall && one[1].indent == 1)
        // The city has two servers, and the list has only one of them.
        #expect(one[0].count == nil)
    }
}
