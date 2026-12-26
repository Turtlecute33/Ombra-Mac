import Foundation

/// A row of the status menu, from top to bottom (UI 5.2). The menu only draws the list. The labels of the fixed rows are in
/// `Texts`.
public nonisolated enum MenuRow: Equatable, Sendable {
    /// `line`: the short form of the state. `hint`: in its place with the pointer on the row (UI 5.3). `Navigator.toggle` does
    /// its work.
    case toggle(line: String, hint: String?, isOn: Bool, isEnabled: Bool)
    /// It opens Connection.
    case lock(String, isBroken: Bool)
    /// Text with a triangle, four lines at most.
    case problem(String)
    /// `Navigator.perform` does its work.
    case fix(Fix)
    case connectVia([ViaRow], isEnabled: Bool)
    case anotherServer
    case separator
    case open
    /// It opens Account.
    case account(title: String, subtitle: String, badge: String?, isExpired: Bool)
    case saveDiagnostics(isEnabled: Bool)
    case version(String)
    case quit
}

/// A row of the submenu "Connect via..." (UI 5.4).
public nonisolated enum ViaRow: Equatable, Sendable {
    /// A click connects. `isUsed`: the last used choice has a check mark. `isExcluded`: the hosting rules refuse it.
    case place(Place, title: String, isUsed: Bool, isExcluded: Bool = false)
    case header(String)
    /// Small and off.
    case note(String)
    case separator
    /// "More Locations…", which opens Location.
    case more
}

nonisolated extension MenuRow {
    /// UI 5.2 and 5.3. A row without a cause is absent. `isChecking`: no answer of the service yet, for less than 15 s. `isLoading`:
    /// a request for the lists runs. All other values are those of `AppModel`.
    static func list(state: DaemonState?, isChecking: Bool, wording: Wording, notice: Notice?, account: AccountText,
                     exits: [Server], isLoading: Bool, last: Place?, isExcluded: (Place) -> Bool, hasNextServer: Bool,
                     canConnect: Bool) -> [MenuRow] {
        let button = wording.button
        let hint: String? = switch button?.kind {
        case .cancel: "Click to Cancel"
        case .quickConnect where button?.isEnabled == true:
            last == .any ? "Connect via Quick Connect" : last.map { Texts.connectTo(ViaRow.title($0, in: exits)) }
        default: nil
        }
        // A disconnect that runs has another button.
        let isOn = state?.phase == .connected && button?.kind == .disconnect
        var rows = [MenuRow.toggle(line: wording.short, hint: hint, isOn: isOn,
                                   isEnabled: !isChecking && button?.isEnabled != false)]
        if let lock = LockText(state) { rows.append(.lock(lock.menuText, isBroken: lock.isBroken)) }
        if let notice, notice.isInMenu {
            // Row 11 of UI 3.1, the only red one in this phase. Its short form does not say what happens to the traffic (XP-3).
            let first = state?.phase == .connecting && wording.tone == .red ? wording.second : nil
            rows.append(.problem([first, notice.text].compactMap(\.self).joined(separator: " ")))
            rows += notice.fixes.filter { $0 != .dismiss }.map(MenuRow.fix)
        }
        rows.append(.connectVia(ViaRow.list(state: state, exits: exits, isLoading: isLoading, isExcluded: isExcluded),
                                isEnabled: canConnect))
        if hasNextServer { rows.append(.anotherServer) }
        rows += [.separator, .open]
        // The badge has the same condition.
        if let state = state?.account, state.loggedIn && !state.newAccount, account.badge != nil {
            rows += [.separator, .account(title: "Fund your account...",
                                          subtitle: state.active ? "Account expires soon" : "Account is expired",
                                          badge: state.active ? account.timeLeft : nil, isExpired: !state.active)]
        }
        // The menu has no live numbers: the owner wants only the essential rows here (E11). Connection has them.
        return rows + [.separator, .saveDiagnostics(isEnabled: state != nil), .version("v\(Texts.version)"), .quit]
    }
}

private nonisolated extension ViaRow {
    /// UI 5.4. A pin without a server in the list is absent.
    static func list(state: DaemonState?, exits: [Server], isLoading: Bool, isExcluded: (Place) -> Bool) -> [ViaRow] {
        let quick = ViaRow.place(.any, title: Texts.quickConnect, isUsed: state?.last == .any)
        guard let state, !exits.isEmpty else {
            return [quick, .note(state == nil || isLoading ? Texts.loadingLocations : Texts.noServers), .separator, .more]
        }
        let pins = state.pins.filter { pin in exits.contains { $0.country == pin.country && $0.city == pin.city } }.map(Place.city)
        var rows = [quick, .header("Pinned Locations")]
        rows += pins.isEmpty ? [.note("Pinned locations will appear here")]
            : pins.map { .place($0, title: title($0, in: exits), isUsed: $0 == state.last, isExcluded: isExcluded($0)) }
        if state.last != .any && !pins.contains(state.last) {
            rows += [.header("Current Selection"), .place(state.last, title: Places.choice(state.last, in: exits), isUsed: true,
                                                          isExcluded: isExcluded(state.last))]
        }
        return rows + [.separator, .more]
    }

    /// As `Places.choice`, and a city has the two letters of its country.
    static func title(_ place: Place, in exits: [Server]) -> String {
        let name = Places.choice(place, in: exits)
        return if case .city(let city) = place { "\(name), \(city.country.uppercased())" } else { name }
    }
}
