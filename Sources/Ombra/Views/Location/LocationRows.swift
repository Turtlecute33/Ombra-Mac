import OmbraKit
import SwiftUI

/// Rows with one header. An open country has its cities as rows too, and an open city its servers, so that the arrow keys reach
/// them.
struct LocationPart {
    let title: String
    let rows: [LocationRow]
}

/// A row of one of the two sides (UI 6.2, 6.3).
struct LocationRow: Identifiable {
    /// A place can be in more than one part of the list.
    struct ID: Hashable { let part: String, place: Place }

    let id: ID
    var country: String?
    let title: String
    var detail: String
    var isInUse = false
    /// A click does nothing.
    var isCurrent = false
    /// The VPN connects to this place now.
    var isRunning = false
    /// The entry relay for the next connect.
    var isChosen = false
    /// The hosting rules refuse each server of this place. A click does nothing.
    var isExcluded = false
    var canPin = false
    var isPinned = false
    /// Nil: no arrow. Else the rows below it show or not.
    var isOpen: Bool?
    /// Of a city: the number of its servers.
    var count: String?
    /// The steps below a country: 1 for its city, and one more for a server of a city. A row without a step has the flag.
    var indent = 0
    /// A server below its city: a smaller row with one line.
    var isSmall = false
    /// False: only a place below this one matches the search.
    var isResult = true
}

/// Makes the rows of one side from the list of the daemon. The codes stay as they come, because the daemon compares them.
struct LocationRows<H: Host> {
    let hosts: [H]
    let pins: [Place]
    let inUse: H?
    var running: Place?
    var chosen: Place?
    var isCurrent: (Place) -> Bool = { _ in false }
    /// Of the hosting rules, for the company of a host.
    let permits: (String?) -> Bool
    let search: String
    let open: Set<LocationRow.ID>

    /// A place that is not in the list has no row (EX-86).
    func part(_ title: String, _ places: [Place]) -> LocationPart {
        LocationPart(title: title, rows: places.flatMap { place in
            let found = place == .any ? [] : hosts.filter(place.contains).sorted { $0.id < $1.id }
            return switch place {
            case .any: [row(.any, [], Texts.fastest, Texts.fastestDetail, in: title)]
            case .country: found.isEmpty ? [] : [country(place, found, in: title)]
            case .city: found.isEmpty ? [] : city(place, found, in: title)
            case .one: found.map { host($0, name: Places.choice(place, in: hosts), in: title) }
            }
        })
    }

    /// One row for each country, as in Ombra Android. A click on its arrow shows its cities.
    var continents: [LocationPart] {
        Places.tree(hosts, search: search).map { continent in
            LocationPart(title: continent.name, rows: continent.countries.flatMap { country in
                let cities = { (isBelow: Bool) in
                    country.cities.flatMap { city(.city($0.city), $0.hosts, in: continent.name, isBelow: isBelow) }
                }
                // The search can find some cities of a country, and the row of the country means all of them.
                guard matches(country.name, country.code) else { return cities(false) }
                let found = country.cities.flatMap(\.hosts)
                var row = self.country(.country(found[0].country), found, in: continent.name,
                                       name: country.name, cityCount: country.cities.count)
                // A search shows the cities of each country that it finds.
                guard search.isEmpty else { return [row] + cities(true) }
                row.isOpen = open.contains(row.id)
                guard row.isOpen == true else { return [marked(row, found)] }
                return [row] + cities(true)
            })
        }
    }

    private func country(_ place: Place, _ found: [H], in part: String, name: String? = nil, cityCount: Int? = nil) -> LocationRow {
        let cities = cityCount ?? Set(found.map(\.place)).count
        let title = name ?? Places.country(found[0].country)
        var row = row(place, found, title, "\(Texts.cities(cities)) · \(Self.count(found))", in: part)
        row.isInUse = inUse.map(place.contains) == true
        return row
    }

    /// `isBelow`: the row of its country is above it, so it has no flag and no country in its line.
    private func city(_ place: Place, _ found: [H], in part: String, isBelow: Bool = false) -> [LocationRow] {
        let (name, country) = (found[0].name, Places.country(found[0].country))
        var row = row(place, found, name, isBelow ? "" : country, in: part, canPin: !Self.isRelay)
        // The spinner of a server is also on its city, which can be closed.
        row.isRunning = running.map { found.contains(where: $0.names) } == true
        if row.isInUse && !row.isCurrent && !Self.isRelay { row.detail = Texts.anyServerIn(name) }
        row.isResult = matches(name, found[0].city, country, found[0].country)
        if isBelow { (row.country, row.indent) = (nil, 1) }
        // A search that finds only a server gives only this server, so the city has no count then.
        if row.isResult { row.count = Self.count(found) }
        // A relay has its address and its pin only in its own row.
        if row.isResult && (found.count > 1 || Self.isRelay) { row.isOpen = open.contains(row.id) }
        guard row.isOpen == true || !row.isResult else { return [marked(row, found)] }
        return [row] + found.map { host($0, name: nil, in: part, indent: row.indent + 1) }
    }

    /// A closed row has the marks of the place below it: the check mark of the choice (UO-10), and the spinner of the place
    /// that the VPN connects to.
    private func marked(_ row: LocationRow, _ found: [H]) -> LocationRow {
        func isBelow(_ place: Place?) -> Bool {
            switch (row.id.place, place) {
            case (.country, .city(_)?), (.country, .one(_)?), (.city, .one(_)?): found.contains { place?.contains($0) == true }
            default: false
            }
        }
        var row = row
        (row.isChosen, row.isRunning) = (row.isChosen || isBelow(chosen), row.isRunning || isBelow(running))
        return row
    }

    /// `name` nil: below its city, `indent` steps in.
    private func host(_ host: H, name: String?, in part: String, indent: Int = 0) -> LocationRow {
        let isExcluded = !permits(host.hosting)
        let detail = (host as? Server)?.detail(isExcluded: isExcluded) ?? (host as? Relay)?.detail(isExcluded: isExcluded) ?? ""
        var row = row(.one(host.id), [host], name ?? (host as? Server)?.server ?? host.id, detail, in: part, canPin: Self.isRelay)
        if name == nil { (row.country, row.indent, row.isSmall) = (nil, indent, true) }
        return row
    }

    /// `found`: the hosts of the place, none for `any`.
    private func row(_ place: Place, _ found: [H], _ title: String, _ detail: String, in part: String,
                     canPin: Bool = false) -> LocationRow {
        LocationRow(id: LocationRow.ID(part: part, place: place), country: found.first?.country, title: title, detail: detail,
                    isInUse: inUse.map(place.names) == true, isCurrent: isCurrent(place), isRunning: running == place,
                    isChosen: chosen == place, isExcluded: !found.isEmpty && !found.contains { permits($0.hosting) },
                    canPin: canPin, isPinned: pins.contains(place))
    }

    private static var isRelay: Bool { H.self == Relay.self }
    private static func count(_ found: [H]) -> String { isRelay ? Texts.relays(found.count) : Texts.servers(found.count) }

    private func matches(_ texts: String...) -> Bool {
        search.isEmpty || texts.contains { $0.range(of: search, options: [.caseInsensitive, .diacriticInsensitive]) != nil }
    }
}

/// One row of a card, after Ombra Android (UI 0.4): a flag, the place, and one line with its country, its servers and the word
/// of the place in use. The large part of the row is the choice. A city of an open country has no flag: its name is below the
/// name of the country. A server of an open city is a smaller row with one line, one step further in.
struct LocationRowView: View {
    let row: LocationRow
    let side: Side
    let inUse: InUseText?
    let isSelected: Bool
    let isEnabled: Bool
    let choose: () -> Void
    let toggle: () -> Void
    let pin: () -> Void
    @ViewState private var isHovered = false

    /// The space that a plain list puts at each side of the content of a row. The fill of the row does not have it.
    static let inset: CGFloat = 8
    /// In a selected row that has the focus, the system makes each text without a colour white, for its own dark fill. This row
    /// shows the selection with a light fill, so its title has the colour of a label by name.
    private static let titleColor = Color(nsColor: .labelColor)

    var body: some View {
        HStack(spacing: 4) {
            Button(action: choose) {
                HStack(spacing: 12) {
                    ZStack {
                        if let country = row.country { Text(verbatim: Places.flag(country)).font(.title2) }
                        else if row.id.place == .any { Image(systemName: "gauge.with.needle").font(.title3).foregroundStyle(Color.ombraTint) }
                    }
                    .frame(width: 32)
                    .padding(.leading, CGFloat(max(row.indent - 1, 0)) * 20)
                    .accessibilityHidden(true)
                    if row.isSmall {
                        Text(verbatim: row.title).fontDesign(.monospaced).foregroundStyle(Self.titleColor).layoutPriority(1)
                        Text(verbatim: second).foregroundStyle(Color.ombraQuiet).lineLimit(1)
                        if let word { Text(verbatim: word).foregroundStyle(wordColor) }
                    } else {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(verbatim: row.title).font(.title3).foregroundStyle(Self.titleColor)
                            // The word of the place in use has its colour at the end of the line.
                            HStack(spacing: 0) {
                                Text(verbatim: word == nil || second.isEmpty ? second : "\(second) · ").foregroundStyle(Color.ombraQuiet)
                                if let word { Text(verbatim: word).foregroundStyle(wordColor).layoutPriority(1) }
                            }
                            .lineLimit(1)
                        }
                    }
                    Spacer(minLength: 0)
                    // Not the spinner of the system: it is white in a selected row.
                    if row.isRunning {
                        Image(systemName: "progress.indicator")
                            .symbolEffect(.variableColor.iterative, options: .repeating)
                            .font(.title3)
                            .foregroundStyle(Color.ombraTint)
                            .accessibilityHidden(true)
                    }
                    if row.isChosen { Image(systemName: "checkmark").font(.title3.weight(.semibold)).foregroundStyle(Color.ombraTint) }
                }
                .frame(maxHeight: .infinity)
                .contentShape(.rect)
            }
            .disabled(!canChoose)
            .help(help)
            .accessibilityLabel(label)
            .accessibilityAddTraits(row.isChosen ? .isSelected : [])
            .accessibilityActions {
                actions
                if let toggleLabel { Button(toggleLabel, action: toggle) }
            }
            if let toggleLabel {
                Button(action: toggle) {
                    Image(systemName: "chevron.right")
                        .font(.body.weight(.semibold))
                        .rotationEffect(.degrees(row.isOpen == true ? 90 : 0))
                        .foregroundStyle(Color.ombraQuiet)
                        .frame(width: 32)
                        .frame(maxHeight: .infinity)
                        .contentShape(.rect)
                }
                .help(toggleLabel)
                .accessibilityLabel(toggleLabel)
            }
            ZStack {
                if row.canPin {
                    Button(action: pin) {
                        Image(systemName: row.isPinned ? "pin.fill" : "pin")
                            .font(.title3)
                            .foregroundStyle(row.isPinned ? Color.ombraTint : .ombraQuiet)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                            .contentShape(.rect)
                    }
                    .help(pinLabel)
                    .accessibilityLabel(pinLabel)
                }
            }
            .frame(width: 32)
        }
        .buttonStyle(.plain)
        // The list adds `LocationRowView.inset` at each side. With it, the row has the 16 of a row on the other pages.
        .padding(.horizontal, 16 - Self.inset)
        .frame(minHeight: row.isSmall ? 36 : 54)
        // The pointer and the selection show on the row itself: the card is its background.
        .background {
            if isSelected || isLit {
                RoundedRectangle(cornerRadius: 12)
                    .fill(isSelected ? AnyShapeStyle(Color.ombraTint.opacity(0.22)) : AnyShapeStyle(.quaternary.opacity(0.5)))
                    .padding(.horizontal, 4 - Self.inset)
            }
        }
        .onHover { isHovered = $0 }
        .contextMenu { actions }
    }

    @ViewBuilder private var actions: some View {
        if side == .exit { Button(Texts.connect, action: choose).disabled(!canChoose) }
        if row.canPin { Button(row.isPinned ? Texts.unpinLocation : Texts.pinLocation, action: pin) }
    }

    private var canChoose: Bool { isEnabled && !row.isExcluded }
    private var isCountry: Bool { if case .country = row.id.place { true } else { false } }
    /// The second text of the row: its detail, the number of its servers, and why it is off.
    private var second: String {
        [row.detail, row.isSmall ? nil : row.count, row.isExcluded ? Texts.excluded : nil]
            .compactMap(\.self).filter { !$0.isEmpty }.joined(separator: " · ")
    }
    /// Green as the headline, else quiet (AP-15).
    private var wordColor: Color { inUse?.isGreen == true ? .ombraGreen : .ombraQuiet }
    private var isLit: Bool { isHovered && canChoose && !isSelected && !row.isCurrent }
    /// Of the server in use. The kit has the rule (AP-15).
    var word: String? { row.isInUse ? side == .exit ? inUse?.exit : inUse?.entry : nil }
    var help: String {
        let text = row.isExcluded ? Texts.excluded : side == .entry ? Texts.clickEntry
            : row.isCurrent ? inUse?.header ?? "" : Texts.clickConnect
        return text
    }

    private var pinLabel: String { row.isPinned ? Texts.unpin(row.title) : Texts.pin(row.title) }
    private var toggleLabel: String? {
        let (show, hide) = isCountry ? (Texts.showCities, Texts.hideCities)
            : side == .exit ? (Texts.showServers, Texts.hideServers) : (Texts.showRelays, Texts.hideRelays)
        return row.isOpen.map { $0 ? hide(row.title) : show(row.title) }
    }

    /// For VoiceOver: all that the eye gets from the row. A city below its country has no country in its line, and the spinner
    /// has no words.
    var label: String {
        let country: String? = if row.indent == 1, case .city(let city) = row.id.place { Places.country(city.country) } else { nil }
        let parts = [row.title, country, row.detail, row.isSmall ? nil : row.count, row.isExcluded ? Texts.excluded : nil, word,
                     row.isRunning ? Texts.connecting : nil, row.isPinned ? Texts.pinned : nil]
        return parts.compactMap(\.self).filter { !$0.isEmpty }.joined(separator: ", ")
    }
}

extension Host {
    var cityAndCountry: String { "\(name), \(Places.country(country))" }
}

extension Place {
    /// For the flag.
    func country(in hosts: [some Host]) -> String? {
        switch self {
        case .any: nil
        case .country(let country): country
        case .city(let city): city.country
        case .one: hosts.first(where: contains)?.country
        }
    }
}
