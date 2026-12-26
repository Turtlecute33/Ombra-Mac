/// The own items of the main menu, from top to bottom (UI 12.3). `Commands.swift` draws them, and macOS adds its standard items.
/// An item does the same as its button in the window, and it is off when the button is off or absent. On a gate page only the
/// main action can be on.
public nonisolated struct MainMenu: Equatable, Sendable {
    public nonisolated struct Item: Equatable, Sendable {
        public let title: String
        public let key: Key?
        public let action: Action
        public let isEnabled: Bool
    }

    /// Command is a part of each one.
    public nonisolated struct Key: Equatable, Sendable {
        public let character: Character
        public let hasShift, hasOption: Bool

        init(_ character: Character, shift: Bool = false, option: Bool = false) {
            (self.character, hasShift, hasOption) = (character, shift, option)
        }
    }

    /// `Navigator.perform(menu:)` does all except the first two, which only the app can do.
    public nonisolated enum Action: Equatable, Sendable {
        case quitAndDisconnect, closeWindow
        case show(Navigator.Section), findLocation, theme(Theme), main, connectLast, fix(Fix), anotherServer, entryRelay
        case pin(Place, side: Side, on: Bool), checkConnection, saveDiagnostics
    }

    public let about, settings: Item
    /// In place of "Quit Ombra".
    public let end: [Item]
    public let file, edit: Item
    public let sections: [Item]
    public let theme: Item
    /// Groups with a line between them.
    public let vpn: [[Item]]
    public let help: [Item]
}

public extension Navigator {
    /// `isSystemDark`: the appearance of macOS, for a user who did not choose one.
    func mainMenu(isSystemDark: Bool) -> MainMenu {
        typealias Item = MainMenu.Item
        typealias Key = MainMenu.Key
        let (wording, hasSections) = (app.wording, app.wording.page == .main)
        func item(_ title: String, _ key: Key?, _ action: MainMenu.Action, isOn: Bool = true) -> Item {
            Item(title: title, key: key, action: action, isEnabled: isOn && hasSections)
        }
        func section(_ section: Section, _ key: Key?, title: String? = nil) -> Item {
            item(title ?? section.title, key, .show(section))
        }

        let button = wording.button
        let isVPN = button?.kind == .disconnect || button?.kind == .cancel
        var first = [Item(title: button?.label ?? Texts.quickConnect, key: Key("\r"), action: .main,
                          isEnabled: button?.isEnabled == true && (hasSections || isVPN))]
        // Only while off, and only if it is not Quick Connect.
        if app.state?.phase == .off, let last = app.last, last != .any {
            first.append(item(Texts.connectTo(Places.choice(last, in: app.exits)), Key("\r", option: true), .connectLast,
                              isOn: app.canConnect))
        }
        if let fix = app.notice?.fixes.first { first.append(item(fix.menuLabel, Key("\r", shift: true), .fix(fix))) }

        let pin = selectedPin
        let isDark = preferences.theme.map { $0 == .dark } ?? isSystemDark
        return MainMenu(
            about: section(.about, nil, title: Texts.menuAbout), settings: section(.settings, Key(","), title: Texts.menuSettings),
            end: [Item(title: Texts.quitAndDisconnect, key: nil, action: .quitAndDisconnect, isEnabled: true),
                  Item(title: Texts.menuClose, key: Key("q"), action: .closeWindow, isEnabled: true)],
            file: Item(title: Texts.close, key: Key("w"), action: .closeWindow, isEnabled: true),
            edit: item(Texts.menuFind, Key("f"), .findLocation),
            sections: Section.allCases.enumerated().map { section($1, Key(Character("\($0 + 1)"))) },
            theme: item(isDark ? Texts.menuLight : Texts.menuDark, Key("j"), .theme(isDark ? .light : .dark)),
            vpn: [first, [
                item(Texts.anotherServerInCity, Key("r", shift: true), .anotherServer, isOn: app.nextServer != nil),
                item(Texts.menuEntry, Key("e"), .entryRelay),
                item(pin?.isOn == true ? Texts.unpinLocation : Texts.pinLocation, Key("d"),
                     .pin(pin?.place ?? .any, side: side, on: pin?.isOn != true), isOn: pin != nil),
            ], [item(Texts.checkConnection, nil, .checkConnection, isOn: app.tunnel != nil)]],
            help: [section(.help, Key("?"), title: Texts.menuHelp),
                   Item(title: Texts.saveDiagnostics, key: nil, action: .saveDiagnostics, isEnabled: app.state != nil)])
    }

    func perform(menu action: MainMenu.Action) {
        switch action {
        case .quitAndDisconnect, .closeWindow: break
        case .show(let section): show(section)
        case .findLocation:
            show(.location)
            isSearching = true
        case .theme(let theme): preferences.theme = theme
        case .main: main()
        case .connectLast: app.connect()
        case .fix(let fix): perform(fix)
        case .anotherServer: anotherServer()
        case .entryRelay:
            show(.location)
            side = .entry
        case .pin(let place, let side, let isOn): Task.immediate { _ = await app.pin(place, side: side, on: isOn) }
        case .checkConnection: open(.check)
        case .saveDiagnostics: actions.saveDiagnostics()
        }
    }

    /// The selected row of Location, if it can have a pin: a city on "Exit", a relay on "Entry relay".
    private var selectedPin: (place: Place, isOn: Bool)? {
        guard section == .location, let place = selection, let state = app.state else { return nil }
        return switch (side, place) {
        case (.exit, .city(let city)): (place, state.pins.contains(city))
        case (.entry, .one(let relay)): (place, state.settings.pinnedRelays.contains(relay))
        default: nil
        }
    }
}
