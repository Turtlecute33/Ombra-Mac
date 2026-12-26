import Foundation

/// The two lists as names and as a tree (UI 5.4, 6.2). The codes can be in both cases.
public nonisolated enum Places {
    /// The flag as an emoji. Hide it for VoiceOver. Empty for a code that has not two letters.
    public static func flag(_ country: String) -> String {
        let code = country.uppercased().unicodeScalars
        guard code.count == 2, code.allSatisfy({ "A"..."Z" ~= $0 }) else { return "" }
        // The flag letters start at U+1F1E6.
        return String(String.UnicodeScalarView(code.compactMap { UnicodeScalar(0x1F1E6 + $0.value - 65) }))
    }

    /// The English name. The upper case code, if the country is not known.
    public static func country(_ code: String) -> String {
        english.localizedString(forRegionCode: code.uppercased()) ?? code.uppercased()
    }

    /// The language of the app, with British spelling.
    static let english = Locale(identifier: "en_GB")

    /// Continents, countries, cities and hosts, each in the order of UI 6.2. `search` compares without case and accents. A match
    /// on a server gives only this server.
    public static func tree<H: Host>(_ hosts: [H], search: String = "") -> [Continent<H>] {
        let search = fold(search.trimmingCharacters(in: .whitespaces))
        let found = search.isEmpty ? hosts : hosts.filter { host in
            [host.name, host.city, country(host.country), host.country, title(host)].contains { fold($0).contains(search) }
        }
        let countries = Dictionary(grouping: found) { $0.country.uppercased() }.map { code, hosts in
            let cities = Dictionary(grouping: hosts) { City(country: $0.country, city: $0.city) }.map { city, hosts in
                CityHosts(city: city, name: hosts[0].name, hosts: hosts.sorted { $0.id < $1.id })
            }
            .sorted { (fold($0.name), $0.city.city) < (fold($1.name), $1.city.city) }
            return Country(code: code, name: country(code), cities: cities)
        }
        let continents = Dictionary(grouping: countries) { continent($0.code) }
        return order.compactMap { name in
            continents[name].map { countries in
                Continent(name: name, countries: countries.sorted { (fold($0.name), $0.code) < (fold($1.name), $1.code) })
            }
        }
    }

    /// The next server of the same city by ID, and the first one after the last (UI 4.2). Nil: the city has no other server.
    public static func next(after id: String, in servers: [Server]) -> Server? {
        guard let start = servers.first(where: { $0.id == id }) else { return nil }
        let others = servers.filter { $0.country == start.country && $0.city == start.city && $0.id != id }
        return others.filter { $0.id > id }.min { $0.id < $1.id } ?? others.min { $0.id < $1.id }
    }

    /// {place} of UI part 3: the city or the country. Quick Connect is "Obscura".
    public static func name<H: Host>(_ place: Place, in hosts: [H]) -> String {
        switch place {
        case .any: "Obscura"
        case .country(let code): country(code)
        case .city(let city):
            hosts.first { $0.country == city.country && $0.city == city.city }?.name ?? city.city.uppercased()
        case .one(let id): hosts.first { $0.id == id }?.name ?? id
        }
    }

    /// {choice} of UI part 3: as `name`, but one server or relay always has its own name too (XP-8). For a control that shows a
    /// choice.
    public static func choice<H: Host>(_ place: Place, in hosts: [H]) -> String {
        switch place {
        case .any: H.self == Relay.self ? Texts.fastest : Texts.quickConnect
        case .one(let id): hosts.first { $0.id == id }.map { "\($0.name), \(title($0))" } ?? id
        default: name(place, in: hosts)
        }
    }

    private static func title(_ host: some Host) -> String { (host as? Server)?.server ?? host.id }

    private static func fold(_ text: String) -> String {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: english)
    }

    private static let order = ["North America", "Europe", "Latin America", "Asia", "Africa", "Oceania", "Other"]

    /// As in the official app, whose list has Mexico below Latin America. The regions of macOS are those of the UN: they have
    /// Cyprus in Asia, and South America is "005".
    private static func continent(_ code: String) -> String {
        let region = Locale.Region(code)
        return switch (code, region.continent?.identifier) {
        case ("MX", _): "Latin America"
        case ("CY", _), (_, "150"): "Europe"
        case (_, "019"): region.containingRegion?.identifier == "005" ? "Latin America" : "North America"
        case (_, "142"): "Asia"
        case (_, "002"): "Africa"
        case (_, "009"): "Oceania"
        default: "Other"
        }
    }
}

public nonisolated extension Host {
    var place: City { City(country: country, city: city) }
}

public nonisolated extension Place {
    /// The host itself or its city.
    func names(_ host: some Host) -> Bool {
        switch self {
        case .any, .country: false
        case .city, .one: contains(host)
        }
    }

    /// The host is one of this place.
    func contains(_ host: some Host) -> Bool {
        switch self {
        case .any: true
        case .country(let country): host.country == country
        case .city(let city): host.country == city.country && host.city == city.city
        case .one(let id): host.id == id
        }
    }
}

public nonisolated struct Continent<H: Host>: Equatable, Sendable {
    public var name: String
    public var countries: [Country<H>]
}

/// `code` is in upper case.
public nonisolated struct Country<H: Host>: Equatable, Sendable {
    public var code, name: String
    public var cities: [CityHosts<H>]
}

/// The servers or relays of one city, by ID. `city` has the codes of the daemon.
public nonisolated struct CityHosts<H: Host>: Equatable, Sendable {
    public var city: City
    public var name: String
    public var hosts: [H]
}
