import OmbraKit
import SwiftUI

/// The section Location with its two sides (UI part 6, 0.4), after Ombra Android: the two sides and the search field above the
/// list, and the places as rows of cards. A click on an exit connects. A click on an entry relay only stores the choice.
struct LocationView: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    @FocusState private var focus: Focus?
    @ViewState private var search = ""
    @ViewState private var selection: LocationRow.ID?
    /// The countries that show their cities, and the cities that show their servers. The app does not store them.
    @ViewState private var open: Set<LocationRow.ID> = []
    @ViewState private var isLoading = true
    @ViewState private var loadError: Code?
    /// Of the last `set` or `pin`.
    @ViewState private var error: Code?

    private enum Focus { case search, list }

    var body: some View {
        let parts = parts
        list(parts)
            .safeAreaBar(edge: .top) { bar(parts) }
            .onChange(of: navigator.isSearching, initial: true) { if navigator.isSearching { focus = .search } }
            .onChange(of: focus) { navigator.isSearching = focus == .search }
            .onChange(of: selection) { navigator.selection = selection?.place }
            .onChange(of: query) { selection = nil }
            .onChange(of: navigator.side) { (selection, open, error) = (nil, [], nil) }
            // The daemon asks the API only if its list is older than a minute.
            .task { await load() }
    }

    // MARK: The list

    private var query: String { search.trimmingCharacters(in: .whitespaces) }

    private var parts: [LocationPart] {
        guard let state = app.state else { return [] }
        if navigator.side == .exit {
            let running = app.wording.moon == .waxing ? app.target : nil
            // While the VPN is off, the mark is at the place that "Connect" uses.
            let rows = LocationRows(hosts: app.exits, pins: app.pins, inUse: app.tunnel?.exit, running: running,
                                    chosen: chosen(isRunning: running != nil), isCurrent: app.currentTest,
                                    permits: app.permits(on: .exit), search: query, open: open)
            // The first row is Quick Connect. The last choice has its check mark in the list, so it has no part of its own.
            return (query.isEmpty ? [rows.part("", [.any]), rows.part(Texts.pinned, app.pins)] : []) + rows.continents
        }
        let rows = LocationRows(hosts: app.relays, pins: state.settings.pinnedRelays.map(Place.one), inUse: app.tunnel?.relay,
                                chosen: state.settings.entry, permits: app.permits(on: .entry), search: query, open: open)
        return (query.isEmpty ? [rows.part("", [.any]), rows.part(Texts.pinned, rows.pins)] : []) + rows.continents
    }

    /// The exit with the check mark: the place that "Connect" uses while the VPN is off, and "Fastest" while a Quick Connect is
    /// in use. A city in use has its word, so it has no mark.
    private func chosen(isRunning: Bool) -> Place? {
        isRunning || (app.tunnel != nil && app.last != .any) ? nil : app.last
    }

    private func list(_ parts: [LocationPart]) -> some View {
        let isExit = navigator.side == .exit
        return List(selection: $selection) {
            let inUse = app.inUse
            ForEach(parts.filter { !$0.rows.isEmpty }, id: \.title) { part in
                Section {
                    // A row, not the header of the section: a plain list keeps its headers at the top while the rows move, and
                    // draws a band with a line behind such a header.
                    if !part.title.isEmpty {
                        GroupTitle(text: part.title)
                            .padding(.bottom, 4)
                            .padding(.leading, -LocationRowView.inset)
                            .listRowSeparator(.hidden)
                            .listRowInsets(EdgeInsets())
                            .listRowBackground(Color.ombraWindow)
                            .selectionDisabled()
                    }
                    ForEach(Array(part.rows.enumerated()), id: \.element.id) { index, row in
                        LocationRowView(row: row, side: navigator.side, inUse: inUse, isSelected: row.id == selection,
                                        isEnabled: isEnabled, choose: { choose(row) }, toggle: { toggle(row) }, pin: { pin(row) })
                            .listRowSeparator(.hidden)
                            .listRowInsets(EdgeInsets())
                            // The rows of a part make one card.
                            .listRowBackground(CardSlice(isFirst: index == 0, isLast: index == part.rows.count - 1))
                    }
                }
            }
            if !isExit && app.relays.isEmpty && query.isEmpty { noRelays.listRowBackground(Color.clear) }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        // One column in the middle of the window, as on the other pages.
        .frame(maxWidth: Card.column)
        .padding(.horizontal, 24)
        .frame(maxWidth: .infinity)
        // A new list for each side, with its own place.
        .id(navigator.side)
        .focused($focus, equals: .list)
        .environment(\.defaultMinListRowHeight, 36)
        .overlay {
            if isExit && app.exits.isEmpty {
                noExits
            } else if !query.isEmpty && parts.allSatisfy(\.rows.isEmpty) {
                ContentUnavailableView(Texts.noMatch, systemImage: "magnifyingglass")
            }
        }
        .onKeyPress(keys: [.return, .leftArrow, .rightArrow, .escape]) { press in
            if press.key == .escape {
                defer { search = "" }
                return search.isEmpty ? .ignored : .handled
            }
            let rows = parts.flatMap(\.rows)
            guard let index = rows.firstIndex(where: { $0.id == selection }) else { return .ignored }
            if press.key == .return {
                // A key that the user holds is one command.
                if press.phase == .down { choose(rows[index]) }
            } else if press.key == .rightArrow {
                if rows[index].isOpen == false { toggle(rows[index]) }
            } else if let above = rows[index].isOpen == true ? rows[index] : rows[..<index].last(where: { $0.indent < rows[index].indent }),
                      above.isOpen == true {
                // Left closes an open row, or the row above that shows this one.
                toggle(above)
                selection = above.id
            }
            return .handled
        }
    }

    // MARK: Above and in place of the list

    /// The two sides, then the search field, each as wide as the column of cards.
    private func bar(_ parts: [LocationPart]) -> some View {
        @Bindable var navigator = navigator
        return VStack(spacing: 10) {
            SideTabs(side: $navigator.side)
            searchField(parts)
            if navigator.side == .entry {
                Note(text: Texts.entryNote).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 4)
            } else if !app.canConnect && app.pending != .disconnect {
                reason
            }
            if let error = error ?? navigator.moveError {
                Text(verbatim: error.text(update: app.update)).foregroundStyle(Color.ombraRed)
            }
        }
        .frame(maxWidth: Card.column)
        .padding(.horizontal, 24)
        .padding(.top, 8)
        .padding(.bottom, 10)
        .frame(maxWidth: .infinity)
        // The rows of the list must not show behind the bar (UO-9).
        .background(Color.ombraWindow)
    }

    /// Return chooses the first result. Escape clears the field.
    private func searchField(_ parts: [LocationPart]) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(Color.ombraQuiet).accessibilityHidden(true)
            TextField(Texts.search, text: $search, prompt: Text(Texts.search))
                .textFieldStyle(.plain)
                .font(.title3)
                .autocorrectionDisabled()
                .focused($focus, equals: .search)
                .onSubmit {
                    let first = parts.flatMap(\.rows).first { $0.isResult && !$0.isExcluded }
                    if !query.isEmpty, let first { choose(first) }
                }
                .onExitCommand { search = "" }
                .help(Texts.Help.key(Texts.menuFind, "Command-F"))
            if !search.isEmpty {
                Button(Texts.clearSearch, systemImage: "xmark.circle.fill") { search = "" }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.plain)
                    .foregroundStyle(Color.ombraQuiet)
                    .help(Texts.clearSearch)
            }
        }
        .padding(.horizontal, 14)
        .frame(height: 40)
        .background(Color.ombraPanel, in: .capsule)
        .contrastEdge(.capsule)
    }

    /// Why the exits are off (EX-88).
    @ViewBuilder private var reason: some View {
        if app.state?.online == false {
            Text(verbatim: Texts.offlineReason)
        } else {
            HStack {
                Text(verbatim: app.account.heading)
                Button(Texts.manageAccount) { navigator.show(.account) }.glassButton().help(Texts.manageAccount)
            }
        }
    }

    @ViewBuilder private var noExits: some View {
        if isLoading {
            ProgressView { Text(verbatim: Texts.loadingLocations).foregroundStyle(Color.ombraQuiet) }
        } else {
            ContentUnavailableView {
                Label(Texts.noServers, systemImage: "mappin.slash")
            } description: {
                loadErrorText
            } actions: {
                loadButton(Texts.fetchList)
            }
        }
    }

    private var noRelays: some View {
        VStack(alignment: .leading, spacing: 8) {
            if isLoading {
                HStack {
                    ProgressView().controlSize(.small)
                    Text(verbatim: Texts.loadingRelays)
                }
            } else {
                Text(verbatim: Texts.noRelays)
                loadErrorText
                loadButton(Texts.loadList)
            }
        }
        .padding(16)
    }

    @ViewBuilder private var loadErrorText: some View {
        if let loadError {
            Text(verbatim: loadError.requestText(update: app.update)).foregroundStyle(Color.ombraQuiet)
        }
    }

    private func loadButton(_ label: String) -> some View {
        Button(label) { Task { await load() } }.glassButton().help(label)
    }

    // MARK: Actions

    /// An entry relay is a setting, so its rows are always on.
    private var isEnabled: Bool { navigator.side == .entry || app.canConnect }

    private func load() async {
        isLoading = true
        loadError = await app.refresh(.lists)
        isLoading = false
    }

    private func choose(_ row: LocationRow) {
        guard isEnabled && !row.isExcluded else { return }
        // Then the arrow keys start here.
        (selection, focus) = (row.id, .list)
        if navigator.side == .entry {
            send { await navigator.useEntry(row.id.place) }
        } else {
            navigator.connect(row.id.place)
        }
    }

    private func toggle(_ row: LocationRow) {
        if open.remove(row.id) == nil { open.insert(row.id) }
    }

    /// It never connects.
    private func pin(_ row: LocationRow) {
        send { await app.pin(row.id.place, side: navigator.side, on: !row.isPinned) }
    }

    private func send(_ command: @escaping () async -> Code?) {
        Task { error = await command() }
    }
}

/// The part of a card behind one row of the list: the first and the last row of a part have the round corners.
private struct CardSlice: View {
    let isFirst: Bool
    let isLast: Bool

    var body: some View {
        let (top, bottom) = (isFirst ? Card.radius : 0, isLast ? Card.radius : 0)
        let shape = UnevenRoundedRectangle(topLeadingRadius: top, bottomLeadingRadius: bottom, bottomTrailingRadius: bottom,
                                           topTrailingRadius: top)
        shape
            .fill(Color.ombraPanel)
            // The system draws its own fill behind a selected row. The row shows the selection itself, so the fill of the window
            // is in front of that one, also at the round corners.
            .background(Color.ombraWindow)
            .contrastEdge(shape)
    }
}

/// The two sides of Location as two halves of one control, as wide as the column (UI 0.4). A system control does not get wider
/// than its words.
private struct SideTabs: View {
    @Binding var side: Side

    var body: some View {
        HStack(spacing: 4) {
            tab(Texts.tabExit, .exit)
            tab(Texts.tabEntry, .entry)
        }
        .padding(4)
        .background(Color.ombraPanel, in: .capsule)
        .contrastEdge(.capsule)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Navigator.Section.location.title)
    }

    private func tab(_ title: String, _ value: Side) -> some View {
        Button { side = value } label: {
            Text(verbatim: title)
                .font(.title3)
                .frame(maxWidth: .infinity)
                .frame(height: 32)
                // Neutral, as the tabs of the window: it is a place, not a value.
                .background(side == value ? Color.ombraRaised : .clear, in: .capsule)
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .help(title)
        .accessibilityAddTraits(side == value ? .isSelected : [])
    }
}
