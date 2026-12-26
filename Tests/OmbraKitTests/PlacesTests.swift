import Testing
@testable import OmbraKit

/// The countries, the tree, the search and the names of a choice (UI part 3, 4.2, 6.2). The servers are those of the Android tests.
@Suite nonisolated struct PlacesTests {
    static func server(_ id: String, _ name: String) -> OmbraKit.Server {
        let codes = id.split(separator: "-").map(String.init)
        return OmbraKit.Server(id: id, country: codes[0], city: codes[1], name: name, server: id.replacing("-0", with: "-wg-0"),
                               provider: "", page: "", home: "", site: 1, tier: 1)
    }

    static let servers = [
        server("se-sto-002", "Stockholm"), server("de-fra-001", "Frankfurt"), server("se-sto-001", "Stockholm"),
        server("ch-zrh-001", "Zürich"), server("se-got-001", "Gothenburg"), server("de-ber-001", "Berlin"),
        server("at-vie-001", "Vienna"),
    ]

    static func cities(_ search: String) -> [String] {
        Places.tree(servers, search: search).flatMap(\.countries).flatMap(\.cities).map(\.city.city)
    }

    @Test func theFlagAndTheNameNeedTheTwoLettersOfACountry() {
        #expect(Places.flag("se") == "🇸🇪" && Places.flag("SE") == "🇸🇪")
        #expect(Places.flag("xyz") == "" && Places.flag("1a") == "" && Places.flag("") == "")
        #expect(Places.country("se") == "Sweden" && Places.country("GB") == "United Kingdom" && Places.country("xyz") == "XYZ")
    }

    /// The continents of the official app, for each country with a server and for some where the UN has another one.
    @Test(arguments: [
        ("North America", "us ca CR pa"),
        ("Europe", "se de ch at gb fr es it pt nl be no fi dk pl cz sk hu ro bg gr hr rs si al ee lt lv ie ua cy"),
        ("Latin America", "mx br ar cl co pe"), ("Asia", "jp sg hk il tr id my th ph kr in tw ae"),
        ("Africa", "za ng eg"), ("Oceania", "au nz"), ("Other", "zz xyz"),
    ])
    func eachCountryIsInTheContinentOfTheOfficialApp(name: String, codes: String) {
        for code in codes.split(separator: " ") {
            #expect(Places.tree([Self.server("\(code)-a-1", "A")]).map(\.name) == [name], "\(code)")
        }
    }

    @Test func theTreeHasTheOfficialOrder() {
        let world = ["zz-a-1", "nz-a-1", "za-a-1", "jp-a-1", "mx-a-1", "at-a-1", "us-a-1"].map { Self.server($0, "A") }
        #expect(Places.tree(world).map(\.name)
            == ["North America", "Europe", "Latin America", "Asia", "Africa", "Oceania", "Other"])
        let europe = Places.tree(Self.servers)
        #expect(europe.map(\.name) == ["Europe"])
        #expect(europe[0].countries.map(\.name) == ["Austria", "Germany", "Sweden", "Switzerland"])
        #expect(europe[0].countries.map(\.code) == ["AT", "DE", "SE", "CH"])
        let sweden = europe[0].countries[2]
        #expect(sweden.cities.map(\.name) == ["Gothenburg", "Stockholm"])
        #expect(sweden.cities[1].hosts.map(\.id) == ["se-sto-001", "se-sto-002"])
        // The codes go back to the daemon as they came.
        #expect(sweden.cities[1].city == City(country: "se", city: "sto"))
        // An accent does not move a city to the end.
        let accents = ["at-b-1": "Öland", "at-c-1": "Pula", "at-a-1": "Oslo"].map { Self.server($0.key, $0.value) }
        #expect(Places.tree(accents)[0].countries[0].cities.map(\.name) == ["Öland", "Oslo", "Pula"])
        #expect(Places.tree([OmbraKit.Server]()).isEmpty)
    }

    /// EX-85.
    @Test func theSearchIgnoresCaseAndAccents() {
        #expect(Self.cities("zurich") == ["zrh"] && Self.cities("  ZÜRICH ") == ["zrh"])
        #expect(Self.cities("swed") == ["got", "sto"] && Self.cities("CH") == ["zrh"] && Self.cities("ber") == ["ber"])
        #expect(Self.cities("xyz") == [] && Self.cities(" ").count == 6)
        // Only the server that matches.
        let found = Places.tree(Self.servers, search: "se-sto-wg-002")
        #expect(found.flatMap(\.countries).flatMap(\.cities).flatMap(\.hosts).map(\.id) == ["se-sto-002"])
        // A relay has no other name than its ID.
        let relay = Relay(id: "relay-de-1", country: "de", city: "fra", name: "Frankfurt", address: "198.51.100.7", ports: [443])
        #expect(Places.tree([relay], search: "RELAY-de").count == 1 && Places.tree([relay], search: "198").isEmpty)
    }

    /// `rotationGoesThroughAllServersOfTheCityAndStaysInIt` of the Android tests.
    @Test func theNextServerStaysInTheCity() {
        let servers = ["se-sto-003", "se-got-001", "se-sto-002", "xx-sto-001", "se-sto-001"].map { Self.server($0, "A") }
        func next(_ id: String) -> String? { Places.next(after: id, in: servers)?.id }
        #expect(next("se-sto-001") == "se-sto-002" && next("se-sto-002") == "se-sto-003" && next("se-sto-003") == "se-sto-001")
        // The only server of its city, the same city code in another country, and a server that is gone.
        #expect(next("se-got-001") == nil && next("xx-sto-001") == nil && next("gone") == nil)
        #expect(Places.next(after: "se-sto-001", in: []) == nil)
    }

    /// XP-8.
    @Test func aChosenServerNeverLooksLikeItsCity() {
        let relay = Relay(id: "relay-1", country: "de", city: "fra", name: "Frankfurt", address: "198.51.100.7", ports: [443])
        for (place, name, exit, entry) in [
            (Place.any, "Obscura", "Quick Connect", "Fastest"), (.country("de"), "Germany", "Germany", "Germany"),
            (.city(City(country: "de", city: "fra")), "Frankfurt", "Frankfurt", "Frankfurt"),
            (.city(City(country: "de", city: "gone")), "GONE", "GONE", "GONE"), (.one("gone"), "gone", "gone", "gone"),
        ] {
            #expect(Places.name(place, in: Self.servers) == name && Places.name(place, in: [relay]) == name)
            #expect(Places.choice(place, in: Self.servers) == exit && Places.choice(place, in: [relay]) == entry)
        }
        #expect(Places.name(.one("se-sto-002"), in: Self.servers) == "Stockholm")
        #expect(Places.choice(.one("se-sto-002"), in: Self.servers) == "Stockholm, se-sto-wg-002")
        #expect(Places.name(.one("relay-1"), in: [relay]) == "Frankfurt")
        #expect(Places.choice(.one("relay-1"), in: [relay]) == "Frankfurt, relay-1")
    }
}
