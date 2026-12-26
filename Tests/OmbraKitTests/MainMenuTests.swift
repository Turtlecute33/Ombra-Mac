import Foundation
import Testing
@testable import OmbraKit

/// The table of UI 12.3 in the states of the app.
@Suite(.timeLimit(.minutes(1))) struct MainMenuTests {
    typealias Item = MainMenu.Item
    typealias Key = MainMenu.Key

    let client = FakeClient()
    let clock = FakeClock()
    let preferences = Preferences(defaults: MemoryDefaults())
    let app: AppModel
    let navigator: Navigator
    let recorder = NavigatorTests.Recorder()

    init() {
        preferences.loginAsked = true
        app = AppModel(client: client, preferences: preferences, hasHomebrew: true, sleep: clock.sleep)
        navigator = Navigator(app: app, preferences: preferences, actions: Navigator.Actions(
            openWindow: { [recorder] in recorder.calls.append("window") },
            openURL: { [recorder] in recorder.calls.append($0.absoluteString) }, openVPNSettings: {}, copy: { _ in },
            saveDiagnostics: { [recorder] in recorder.calls.append("diagnostics") }))
    }

    var menu: MainMenu { navigator.mainMenu(isSystemDark: false) }

    func start(_ state: DaemonState) async throws {
        app.open()
        await settle()
        var hello: DaemonMessage = try Fixture.decode("replies", "hello")
        hello.state = state
        client.answer(hello)
        await settle()
    }

    func push(_ state: DaemonState) async {
        client.push(DaemonMessage(state: state))
        await settle()
    }

    /// "Quick Connect ⌘↩", with "(off)" for an item that is off.
    static func text(_ item: Item) -> String {
        let key = item.key.map { key in
            let sign = key.character == "\r" ? "↩" : String(key.character)
            return " \(key.hasOption ? "⌥" : "")\(key.hasShift ? "⇧" : "")⌘\(sign)"
        }
        return "\(item.title)\(key ?? "")\(item.isEnabled ? "" : " (off)")"
    }

    static func texts(_ menu: MainMenu) -> [[String]] {
        [[menu.about, menu.settings] + menu.end, [menu.file], [menu.edit], menu.sections + [menu.theme]].map { $0.map(text) }
            + menu.vpn.map { $0.map(text) } + [menu.help.map(text)]
    }

    static let quit = ["Quit and Disconnect", "Close Window ⌘q"]
    /// The menus around "VPN", on a page with the tabs.
    static let top = [["About Ombra", "Settings… ⌘,"] + quit, ["Close ⌘w"], ["Find Location ⌘f"],
                      ["Connection ⌘1", "Location ⌘2", "Account ⌘3", "Settings ⌘4", "Help ⌘5", "About ⌘6",
                       "Use Dark Appearance ⌘j"]]
    static let help = ["Ombra Help ⌘?", "Save Diagnostics…"]

    /// EX-18, EX-33 and EX-54.
    @Test func theMainMenuHasTheItemsAndTheKeysOfTheTable() async throws {
        try await start(.sample("off") { $0.last = .one("exit-2") })
        // One server never looks like its city (AP-28).
        #expect(Self.texts(menu) == Self.top + [
            ["Quick Connect ⌘↩", "Connect to Gothenburg, se-got-wg-002 ⌥⌘↩"],
            ["Use Another Server in This City ⇧⌘r (off)", "Choose Entry Relay… ⌘e", "Pin Location ⌘d (off)"],
            ["Check my Connection (off)"], Self.help,
        ])
        await push(.sample("off") { $0.last = .any })
        #expect(menu.vpn[0].map(Self.text) == ["Quick Connect ⌘↩"])
        await push(.sample("off") { ($0.last, $0.online) = (.country("DE"), false) })
        #expect(menu.vpn[0].map(Self.text) == ["Quick Connect ⌘↩ (off)", "Connect to Germany ⌥⌘↩ (off)"])

        await push(.sample("connecting") { $0.problem = .udpBlocked })
        #expect(Self.texts(menu) == Self.top + [
            ["Cancel Connecting ⌘↩", "Switch to Stealth ⇧⌘↩"],
            ["Use Another Server in This City ⇧⌘r (off)", "Choose Entry Relay… ⌘e", "Pin Location ⌘d (off)"],
            ["Check my Connection (off)"], Self.help,
        ])

        await push(.sample("connected"))
        #expect(Self.texts(menu) == Self.top + [
            ["Disconnect ⌘↩"], ["Use Another Server in This City ⇧⌘r", "Choose Entry Relay… ⌘e", "Pin Location ⌘d (off)"],
            ["Check my Connection"], Self.help,
        ])
        // An item is off when its button is off or absent (AP-27).
        app.disconnect()
        #expect(menu.vpn.map { $0.map(Self.text) } == [
            ["Disconnecting ⌘↩ (off)"],
            ["Use Another Server in This City ⇧⌘r (off)", "Choose Entry Relay… ⌘e", "Pin Location ⌘d (off)"],
            ["Check my Connection (off)"],
        ])
    }

    /// On a gate page only the main action is on, and only to end a wish (AP-14).
    @Test(arguments: ["checking", "login", "login while wanted", "ask", "ask while connected", "new account while connecting", "fault"])
    func onAGatePageOnlyDisconnectWorks(name: String) async throws {
        let (state, page, main): (DaemonState?, Page, String) = switch name {
        case "login": (.sample("loggedOut"), .login, "Quick Connect ⌘↩ (off)")
        case "login while wanted": (.sample("loggedOut") { $0.phase = .connecting }, .login, "Disconnect ⌘↩")
        case "ask": (.sample("off"), .askLogin, "Quick Connect ⌘↩ (off)")
        case "ask while connected": (.sample("connected"), .askLogin, "Disconnect ⌘↩")
        case "new account while connecting": (.sample("newAccount") { $0.phase = .connecting }, .newAccount,
                                              "Cancel Connecting ⌘↩")
        case "fault": (.sample("recovery") { $0.phase = .connecting }, .service, "Disconnect ⌘↩")
        default: (nil, .loading, "Quick Connect ⌘↩ (off)")
        }
        preferences.loginAsked = !name.hasPrefix("ask")
        if let state { try await start(state) }
        #expect(app.wording.page == page)
        let all = Self.texts(menu)
        #expect(all[0] == ["About Ombra (off)", "Settings… ⌘, (off)"] + Self.quit && all[1] == ["Close ⌘w"])
        #expect(all[4].first == main)
        let rest = all[2] + all[3] + all[4].dropFirst() + all[5] + all[6]
        #expect(rest.allSatisfy { $0.hasSuffix("(off)") }, "\(rest)")
        #expect(all[7] == ["Ombra Help ⌘? (off)", state == nil ? "Save Diagnostics… (off)" : "Save Diagnostics…"])
    }

    /// EX-17. "Quit and Disconnect" has no key, so that nobody ends the VPN with an old habit.
    @Test func commandQAndCommandWCloseTheWindow() throws {
        let menu = menu
        let all = [menu.about, menu.settings, menu.file, menu.edit, menu.theme] + menu.end + menu.sections + menu.vpn.joined()
            + menu.help
        for character in ["q", "w"] as [Character] {
            #expect(all.filter { $0.key == Key(character) }.map(\.action) == [.closeWindow])
        }
        #expect(menu.end.first == Item(title: "Quit and Disconnect", key: nil, action: .quitAndDisconnect, isEnabled: true))
        let keys = all.compactMap(\.key)
        #expect(keys.indices.allSatisfy { !keys[..<$0].contains(keys[$0]) }, "Each key has one item.")
    }

    /// EX-24.
    @Test func commandJChangesTheAppearance() async throws {
        try await start(.sample("off"))
        for (theme, isSystemDark, title, new) in [
            (nil, false, "Use Dark Appearance", Theme.dark), (nil, true, "Use Light Appearance", .light),
            (.dark, false, "Use Light Appearance", .light), (.light, true, "Use Dark Appearance", .dark),
        ] as [(Theme?, Bool, String, Theme)] {
            preferences.theme = theme
            let item = navigator.mainMenu(isSystemDark: isSystemDark).theme
            #expect(item == Item(title: title, key: Key("j"), action: .theme(new), isEnabled: true))
            navigator.perform(menu: item.action)
            #expect(preferences.theme == new)
        }
    }

    @Test func eachItemDoesItsWork() async throws {
        try await start(.sample("connected"))
        for (item, section) in zip(menu.sections, Navigator.Section.allCases) {
            navigator.perform(menu: item.action)
            #expect(navigator.section == section)
        }
        navigator.perform(menu: menu.settings.action)
        #expect(navigator.section == .settings)
        navigator.perform(menu: menu.edit.action)
        #expect(navigator.section == .location && navigator.isSearching)
        navigator.perform(menu: menu.vpn[1][1].action)
        #expect(navigator.side == .entry)
        recorder.calls = []
        navigator.perform(menu: menu.vpn[2][0].action)
        navigator.perform(menu: menu.help[1].action)
        #expect(recorder.calls == ["https://obscura.com/check", "diagnostics"])

        // A city on "Exit", and a relay on "Entry relay".
        for (side, place, isOn) in [(Side.exit, Place.city(City(country: "SE", city: "got")), false), (.entry, .one("relay-1"), true)] {
            (navigator.side, navigator.selection) = (side, place)
            let isPinned = side == .exit ? app.state?.pins.isEmpty == false : app.state?.settings.pinnedRelays.contains("relay-1") == true
            let item = menu.vpn[1][2]
            #expect(Self.text(item) == (isPinned ? "Unpin Location ⌘d" : "Pin Location ⌘d"), "\(place) \(isOn)")
            navigator.perform(menu: item.action)
            await settle()
            #expect(client.sent.last == .pin(place, side: side, on: !isPinned))
        }
        navigator.selection = .country("SE")
        #expect(!menu.vpn[1][2].isEnabled)

        navigator.perform(menu: menu.vpn[0][0].action)
        #expect(client.sent.last == .disconnect)
    }

    @Test func theItemOfTheLastChoiceConnectsToIt() async throws {
        try await start(.sample("off"))
        navigator.perform(menu: menu.vpn[0][1].action)
        await settle()
        #expect(client.sent.last == .connect(nil))
    }
}
