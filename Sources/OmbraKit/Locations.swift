/// What the section Location says at the exit and the entry relay in use (UI 6.2, 6.3). It obeys the honesty rules as the
/// headline does: with another VPN, no traffic uses these two servers (AP-15).
public nonisolated struct InUseText: Equatable, Sendable {
    /// Above the tunnel and its time.
    public let header: String
    /// In the rows. Nil: no word.
    public let exit, entry: String?
    /// Green, as the headline. Else quiet: no working leak lock is proven, or there is a problem.
    public let isGreen: Bool

    /// Nil: no tunnel. Also while an own command ends or replaces it, so that all pages agree with the headline (UI 3.1).
    init?(_ wording: Wording, _ state: DaemonState?) {
        guard wording.button?.kind == .disconnect, let state, state.tunnel != nil else { return nil }
        let hasTraffic = state.problem != .otherVpn
        header = hasTraffic ? Texts.connected : wording.headline
        (exit, entry) = hasTraffic ? (Texts.connected, Texts.inUse) : (nil, nil)
        isGreen = wording.tone == .green
    }
}

/// What Connection and Location show of the lists.
public extension AppModel {
    var inUse: InUseText? { InUseText(wording, state) }

    /// Nil as `inUse`.
    var tunnel: DaemonState.Tunnel? { inUse == nil ? nil : state?.tunnel }

    /// The pins and the last chosen place, if the list has them (EX-86).
    var pins: [Place] { (state?.pins ?? []).map(Place.city).filter { exits.contains(where: $0.contains) } }
    var lastChosen: Place? { state?.lastChosen.flatMap { exits.contains(where: $0.contains) ? $0 : nil } }

    /// The server in use and its city. After the choice of one server, its city is a new choice (XP-8).
    func isCurrent(_ place: Place) -> Bool { currentTest(place) }

    /// `isCurrent` for the rows of a list. It reads the tunnel and the target one time: each read makes all the words of the
    /// state again, and a list has a row for each place.
    var currentTest: (Place) -> Bool {
        guard let exit = tunnel?.exit else { return { _ in false } }
        if case .one = target { return { $0 == .one(exit.id) } }
        return { $0.names(exit) }
    }

    /// The name of the action of the connect control and of the round button of the toolbar (UI 0.3). While the VPN is off they
    /// connect to the last choice, as the switch of the status menu does, so the name is "Connect" and not "Quick Connect".
    var controlLabel: String {
        guard let button = wording.button else { return "" }
        return button.kind == .quickConnect ? Texts.connect : button.label
    }

    /// Their tooltip: what a click does, with the key of the main menu that does the same (UO-1). Command-Return is
    /// "Quick Connect" there, so a last choice has the other key.
    var controlHelp: String {
        guard let button = wording.button else { return "" }
        guard button.kind == .quickConnect else { return Texts.Help.key(button.label, Texts.Help.mainKey) }
        if let last, last != .any { return Texts.Help.key(Texts.connectTo(Places.choice(last, in: exits)), Texts.Help.lastKey) }
        return Texts.Help.key(Texts.quickConnect, Texts.Help.mainKey)
    }
}
