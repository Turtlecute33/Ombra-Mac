import Foundation
import Testing
@testable import OmbraKit

@Suite(.timeLimit(.minutes(1))) struct NavigatorTests {
    let client = FakeClient()
    let clock = FakeClock()
    let defaults = MemoryDefaults()
    let preferences: Preferences
    let app: AppModel
    let navigator: Navigator
    let recorder = Recorder()

    /// What the app did for the navigator, in order.
    final class Recorder { var calls: [String] = [] }

    init() {
        preferences = Preferences(defaults: defaults, now: { Date(timeIntervalSince1970: 1_798_000_000) })
        preferences.loginAsked = true
        app = AppModel(client: client, preferences: preferences, hasHomebrew: true, sleep: clock.sleep)
        navigator = Navigator(app: app, preferences: preferences, actions: Navigator.Actions(
            openWindow: { [recorder] in recorder.calls.append("window") },
            openURL: { [recorder] in recorder.calls.append($0.absoluteString) },
            openVPNSettings: { [recorder] in recorder.calls.append("vpn") },
            copy: { [recorder] in recorder.calls.append("copy \($0)") },
            saveDiagnostics: { [recorder] in recorder.calls.append("diagnostics") }))
    }

    func start(_ state: DaemonState) async throws {
        app.open()
        await settle()
        var hello: DaemonMessage = try Fixture.decode("replies", "hello")
        hello.state = state
        client.answer(hello)
        await settle()
    }

    /// The commands after `hello`. The recorder and the list start again.
    func commands() async -> [Request] {
        await settle()
        return Array(client.sent.dropFirst())
    }

    @Test(arguments: [
        (Fix.connect(.any), Request.connect(.any)), (.set(Change(transport: .stealth)), .set(Change(transport: .stealth))),
        (.tryAgain, .connect(nil)), (.disconnectToSignIn, .disconnect),
    ])
    func aFixWithACommandSendsOnlyThisCommand(fix: Fix, request: Request) async throws {
        try await start(.sample("connecting"))
        navigator.perform(fix)
        #expect(await commands() == [request])
        #expect(recorder.calls.isEmpty && navigator.section == .connection && !fix.needsWindow)
    }

    @Test(arguments: [
        (Fix.vpnSettings, "vpn"), (.copy("brew upgrade ombra"), "copy brew upgrade ombra"), (.saveDiagnostics, "diagnostics"),
        (.open(.releases), "https://github.com/Turtlecute33/Ombra-Mac/releases"),
    ])
    func aFixOutsideTheWindowCallsTheApp(fix: Fix, call: String) async throws {
        try await start(.sample("off"))
        navigator.perform(fix)
        #expect(recorder.calls == [call] && !fix.needsWindow)
        #expect(await commands().isEmpty)
    }

    @Test(arguments: [
        (Fix.account(nil), Navigator.Section.account, nil, nil),
        (.account(.payments), .account, nil, Navigator.AccountAction.payments),
        (.account(.configurations), .account, nil, .configurations), (.help, .help, nil, nil),
        (.settings(.dns), .settings, Navigator.SettingsPart.dns, nil), (.lockSettings, .settings, .leakPrevention, nil),
    ])
    func aFixWithAPlaceOpensTheWindowThere(fix: Fix, section: Navigator.Section, part: Navigator.SettingsPart?,
                                           action: Navigator.AccountAction?) async throws {
        try await start(.sample("off"))
        navigator.perform(fix)
        #expect(navigator.section == section && navigator.settingsPart == part && navigator.accountAction == action)
        #expect(recorder.calls == ["window"] && navigator.dialog == nil && fix.needsWindow)
        #expect(await commands().isEmpty)
    }

    @Test func dismissAndTheTwoDonationFixes() async throws {
        try await start(.sample("off"))
        app.connect()
        await settle()
        client.answer(DaemonMessage(error: .otherVpn), to: .connect)
        await settle()
        #expect(app.notice?.fixes == [.vpnSettings, .dismiss])
        navigator.perform(.dismiss)
        #expect(app.notice == nil)
        let first = Date(timeIntervalSince1970: 1_798_000_000 + 7 * 86400)
        #expect(preferences.donateAfter == first && Preferences(defaults: defaults).donateAfter == first)
        navigator.perform(.donateLater)
        #expect(preferences.donateAfter == first && recorder.calls.isEmpty)
        navigator.perform(.donate)
        #expect(Preferences(defaults: defaults).donateAfter == Date(timeIntervalSince1970: 1_798_000_000 + 365 * 86400))
        #expect(recorder.calls == [try #require(WebPage.donate.url).absoluteString])
    }

    @Test func anotherServerExplainsItselfOneTime() async throws {
        try await start(.sample("connected"))
        #expect(app.nextServer?.id == "exit-2")
        navigator.perform(.anotherServer)
        #expect(navigator.dialog == .explainServer && recorder.calls == ["window"])
        #expect(await commands().isEmpty)
        navigator.confirm(.explainServer)
        #expect(navigator.dialog == nil && Preferences(defaults: defaults).exitChangeExplained)
        #expect(await commands() == [.connect(.one("exit-2"))])
        client.answer(DaemonMessage(ok: true), to: .connect)
        client.push(DaemonMessage(state: .sample("connectedWithOldFlows") { $0.target = .one("exit-2") }))
        await clock.advance(by: .seconds(1))
        navigator.anotherServer()
        #expect(await commands().count == 2)
        #expect(navigator.dialog == nil)
    }

    // MARK: Web pages

    @Test func whileConnectingEachWebPageAsksToDisconnectFirst() async throws {
        let link = try #require(URL(string: "https://example.com/servers/se-got-wg-001"))
        let pages: [WebPage] = [.check, .dnsHelp, .releases, .issues, .terms, .obscura, .source, .core, .donate, .x, .nostr,
                                .link(link)]
        try await start(.sample("connecting"))
        for page in pages + [.account(.payments), .account(.configurations)] {
            navigator.open(page)
            #expect(navigator.dialog == .disconnectToOpen(page) && navigator.accountAction == nil)
        }
        navigator.openAccountPage(.payments, number: testAccount)
        #expect(navigator.dialog == .disconnectToOpen(.account(.payments)))
        #expect(Set(recorder.calls) == ["window"])
        client.push(DaemonMessage(state: .sample("connected")))
        await settle()
        recorder.calls = []
        for page in pages { navigator.open(page) }
        #expect(recorder.calls == pages.compactMap { $0.url?.absoluteString } && recorder.calls.count == pages.count)
        #expect(await commands().isEmpty)
    }

    /// Internet traffic waits then, so the page cannot load, and one click must not open the lock and a browser (XP-2).
    @Test(arguments: [true, false]) func whileConnectingNoFixOpensAWebPage(hasHomebrew: Bool) async throws {
        try await start(.sample("connecting"))
        var fixes: [Fix] = [.donate, .donateLater, .dismiss, .help]
        for row in NoticeTests.rows where row.moment.state?.phase == .connecting {
            var moment = row.moment
            moment.hasHomebrew = hasHomebrew
            let notice = try #require(moment.notice)
            fixes += notice.fixes
            // A fix that needs the internet says "disconnect" in its text, or it asks before it opens.
            let isOpen = notice.fixes.contains { if case .copy = $0 { true } else { false } }
            #expect(!isOpen || notice.text.contains("disconnect"), "\(row.name)")
        }
        #expect(fixes.contains(hasHomebrew ? .copy("brew upgrade ombra") : .open(.releases)) && fixes.contains(.account(.payments)))
        for fix in fixes {
            navigator.dialog = nil
            navigator.perform(fix)
            #expect(!recorder.calls.contains { $0.hasPrefix("http") }, "\(fix)")
            let page: WebPage? = switch fix {
            case .open(let page): page
            case .account(let action?): .account(action)
            case .donate: .donate
            default: nil
            }
            if let page { #expect(navigator.dialog == .disconnectToOpen(page), "\(fix)") }
        }
    }

    /// No view opens a page without `Navigator.open`, because only this function asks first (DESIGN §14.3).
    @Test func noViewOpensALinkByItself() throws {
        let views = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../Sources/Ombra/Views")
        let files = try #require(FileManager.default.enumerator(at: views, includingPropertiesForKeys: nil))
            .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" }
        #expect(files.count > 10)
        for file in files {
            let code = try String(contentsOf: file, encoding: .utf8)
            // A link in a text is good if the view gives it an `OpenURLAction`.
            for word in [" Link(", "@Environment(\\.openURL)", "NSWorkspace.shared.open("] {
                #expect(!code.contains(word), "\(file.lastPathComponent) has \(word)")
            }
        }
    }

    @Test func disconnectAndOpenWaitsForTheOpenLock() async throws {
        try await start(.sample("connecting"))
        navigator.open(.check)
        navigator.confirm(.disconnectToOpen(.check))
        #expect(await commands() == [.disconnect])
        client.answer(DaemonMessage(ok: true), to: .disconnect)
        await clock.advance(by: .seconds(1))
        #expect(navigator.dialog == nil && recorder.calls == ["window"])
        client.push(DaemonMessage(state: .sample("off")))
        await clock.advance(by: .seconds(1))
        #expect(recorder.calls == ["window", "https://obscura.com/check"])
    }

    /// The answer comes first, and then the state that the daemon really sends: off, with the lock that did not open, or in recovery
    /// mode with its fault in front of it (AP-17).
    @Test(arguments: [Code.unlockFailed, .serviceFault]) func ifTheLockDoesNotOpenNoPageOpens(problem: Code) async throws {
        try await start(.sample("connecting"))
        navigator.confirm(.disconnectToOpen(.check))
        await settle()
        client.answer(DaemonMessage(error: .unlockFailed), to: .disconnect)
        await clock.advance(by: .seconds(1))
        client.push(DaemonMessage(state: .sample("off") { $0.problem = problem }))
        await clock.advance(by: .seconds(1000))
        #expect(recorder.calls.isEmpty && navigator.dialog == nil && app.state?.phase == .off)
    }

    /// Without the state, the app does not know if the lock is open.
    @Test func withoutTheNewStateNoPageOpens() async throws {
        try await start(.sample("connecting"))
        navigator.confirm(.disconnectToOpen(.check))
        await settle()
        client.answer(DaemonMessage(ok: true), to: .disconnect)
        await clock.advance(by: .seconds(1000))
        #expect(recorder.calls.isEmpty)
    }

    /// The app sends no `disconnect` while a `connect` waits for its answer (AP-2), so the button waits for it (AP-18).
    @Test func disconnectAndOpenWaitsForARunningConnect() async throws {
        try await start(.sample("off"))
        app.connect(.any)
        navigator.open(.check)
        #expect(navigator.dialog == .disconnectToOpen(.check))
        navigator.confirm(.disconnectToOpen(.check))
        // In strict mode, the answer waits for the test of the lock.
        await clock.advance(by: .seconds(8))
        #expect(await commands() == [.connect(.any)])
        client.answer(DaemonMessage(ok: true), to: .connect)
        client.push(DaemonMessage(state: .sample("connecting") { $0.target = .any }))
        await clock.advance(by: .seconds(1))
        #expect(await commands() == [.connect(.any), .disconnect])
        client.answer(DaemonMessage(ok: true), to: .disconnect)
        client.push(DaemonMessage(state: .sample("off")))
        await clock.advance(by: .seconds(1000))
        #expect(recorder.calls == ["window", "https://obscura.com/check"])
    }

    @Test func theAccountPagesHaveTheNumberOnlyInTheFragment() async throws {
        try await start(.sample("connected"))
        navigator.openAccountPage(.payments, number: testAccount)
        navigator.openAccountPage(.configurations, number: testAccount)
        #expect(recorder.calls == ["https://obscura.com/pay#account_id=\(testAccount)",
                                   "https://obscura.com/account/tunnels#account_id=\(testAccount)"])
        #expect(WebPage.account(.payments).url == nil)
    }

    @Test(arguments: ["http://example.com", "file:///etc/hosts", "ombra:", "example.com"])
    func onlyALinkWithHttpsOpens(text: String) async throws {
        try await start(.sample("connecting"))
        navigator.open(.link(try #require(URL(string: text))))
        #expect(navigator.dialog == nil && recorder.calls.isEmpty)
    }

    @Test func aNewAccountStartsItsPaymentOnItsOwnPage() async throws {
        try await start(.sample("newAccount"))
        navigator.open(.account(.payments))
        #expect(navigator.accountAction == .payments && navigator.section == .connection && recorder.calls == ["window"])
    }

    // MARK: The main button and the switch

    @Test(arguments: [
        ("off", Request.connect(.any), Request.connect(nil)), ("connecting", .disconnect, .disconnect),
        ("connected", .disconnect, .disconnect),
    ])
    func theMainButtonAndTheSwitchDifferOnlyInTheChoice(name: String, main: Request, toggle: Request) async throws {
        try await start(.sample(name))
        navigator.main()
        #expect(await commands() == [main])
        app.sessionChanged(isActive: false)
        app.sessionChanged(isActive: true)
        try await start(.sample(name))
        navigator.toggle()
        #expect(client.sent.last == toggle && recorder.calls.isEmpty)
    }

    @Test func withoutAButtonForTheVPNTheSwitchOpensThePageThatHelps() async throws {
        navigator.main()
        navigator.toggle()
        #expect(recorder.calls == ["window"])
        try await start(.sample("off") { $0.account?.active = false })
        navigator.toggle()
        #expect(recorder.calls == ["window", "window"] && navigator.section == .account)
        client.push(DaemonMessage(state: .sample("off") { $0.online = false }))
        await settle()
        navigator.toggle()
        #expect(recorder.calls.count == 2)
        #expect(await commands().isEmpty)
    }

    @Test func locationAlwaysOpensOnTheExitsWithoutASelection() {
        navigator.show(.location)
        (navigator.side, navigator.selection, navigator.isSearching) = (.entry, .one("relay-1"), true)
        navigator.show(.location)
        #expect(navigator.side == .entry)
        navigator.section = .help
        #expect(navigator.side == .exit && navigator.selection == nil && !navigator.isSearching)
    }
}
