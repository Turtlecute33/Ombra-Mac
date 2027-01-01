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
        // A country and a city can have many hosts. Look up the country once and test each shared word once per query.
        var matches: [String: Bool] = [:]
        func match(_ word: String) -> Bool {
            if let result = matches[word] { return result }
            let result = fold(word).contains(search)
            matches[word] = result
            return result
        }
        let groups = Dictionary(grouping: hosts) { $0.country.uppercased() }
        let countries = groups.compactMap { code, hosts -> Country<H>? in
            let name = country(code)
            let found = search.isEmpty || match(name) ? hosts : hosts.filter { host in
                match(host.country) || match(host.name) || match(host.city) || fold(title(host)).contains(search)
            }
            guard !found.isEmpty else { return nil }
            let cities = Dictionary(grouping: found) { $0.place }.map { city, hosts in
                CityHosts(city: city, name: hosts[0].name, hosts: hosts.sorted { $0.id < $1.id })
            }
            return Country(code: code, name: name, cities: sorted(cities) { (fold($0.name), $0.city.city) })
        }
        let continents = Dictionary(grouping: countries) { continent($0.code) }
        return order.compactMap { name in
            continents[name].map { countries in
                Continent(name: name, countries: sorted(countries) { (fold($0.name), $0.code) })
            }
        }
    }

    /// Fold each name once, also when the sort compares it many times.
    private static func sorted<T>(_ items: [T], by key: (T) -> (String, String)) -> [T] {
        guard items.count > 1 else { return items }
        return items.map { (key($0), $0) }.sorted { $0.0 < $1.0 }.map { $0.1 }
    }

    /// The next server of the same city by ID, and the first one after the last (UI 4.2). Nil: the city has no other server.
    public static func next(after id: String, in servers: [Server]) -> Server? {
        next(after: id, in: servers) { _ in true }
    }

    /// The server in use gives the city even if a new rule now excludes it.
    static func next(after id: String, in servers: [Server], permits: (Server) -> Bool) -> Server? {
        guard let start = servers.first(where: { $0.id == id }) else { return nil }
        var first, next: Server?
        for server in servers where server.country == start.country && server.city == start.city && server.id != id && permits(server) {
            if server.id > id {
                if next.map({ server.id < $0.id }) ?? true { next = server }
            } else if first.map({ server.id < $0.id }) ?? true {
                first = server
            }
        }
        return next ?? first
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
