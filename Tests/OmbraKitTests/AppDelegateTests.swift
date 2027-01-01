import AppKit
import Testing
@testable import Ombra
@testable import OmbraKit

@Suite(.timeLimit(.minutes(1))) struct AppDelegateTests {
    let client = FakeClient()
    let clock = FakeClock()
    let app: AppModel
    let delegate: AppDelegate

    /// What the delegate did, in the order of time.
    final class Log { var events: [String] = [] }
    let log = Log()

    init() {
        let preferences = Preferences(defaults: MemoryDefaults())
        preferences.loginAsked = true
        app = AppModel(client: client, preferences: preferences, sleep: clock.sleep)
        delegate = AppDelegate(app: app, preferences: preferences)
        delegate.navigator.actions.openWindow = { [log] in log.events.append("window") }
        delegate.notify = { [log] title, text in log.events.append("\(title): \(text)") }
        delegate.askToQuit = { [log] in
            log.events.append("ask")
            return false
        }
        delegate.end = { [log] in log.events.append("end") }
        delegate.sleep = clock.sleep
    }

    /// Starts the app, and gives the first state of the daemon.
    func start(_ state: DaemonState) async {
        delegate.begin(isLogin: false)
        await settle()
        client.answer(DaemonMessage(ok: true, state: state))
        await settle()
        log.events = []
    }

    func push(_ state: DaemonState) async {
        client.push(DaemonMessage(state: state))
        await settle()
    }

    func answer(_ command: Command, _ error: Code? = nil) async {
        client.answer(error.map { DaemonMessage(error: $0) } ?? DaemonMessage(ok: true), to: command)
        await settle()
    }

    var connects: Int { client.sent.count { $0.cmd == .connect } }

    // MARK: Start

    /// With an open window, no view appears again. So the way back to the app must start the next try (DESIGN §8.2).
    @Test func theWayBackToTheAppIsOneMoreTry() async {
        client.isAbsent = true
        delegate.app.open()
        await clock.advance(by: .seconds(1000))
        #expect(client.tries == 5 && delegate.app.service == .silent)
        client.isAbsent = false
        delegate.applicationDidBecomeActive(Notification(name: NSApplication.didBecomeActiveNotification))
        await settle()
        client.answer(DaemonMessage(ok: true, state: .sample("connected")))
        await settle()
        #expect(client.tries == 6 && delegate.app.service == .running)
        // A live session stays.
        delegate.applicationDidBecomeActive(Notification(name: NSApplication.didBecomeActiveNotification))
        await settle()
        #expect(client.tries == 6 && client.sessions == 1)
    }

    @Test func onlyAStartByHandOpensTheWindow() async {
        let login = NSAppleEventDescriptor(eventClass: AEEventClass(kCoreEventClass), eventID: AEEventID(kAEOpenApplication),
                                           targetDescriptor: nil, returnID: AEReturnID(kAutoGenerateReturnID),
                                           transactionID: AETransactionID(kAnyTransactionID))
        login.setParam(NSAppleEventDescriptor(enumCode: keyAELaunchedAsLogInItem), forKeyword: keyAEPropData)
        #expect(AppDelegate.isLogin(login) && !AppDelegate.isLogin(nil))
        delegate.begin(isLogin: true)
        await settle()
        #expect(log.events == [] && client.tries == 1)
        #expect(!delegate.applicationShouldHandleReopen(NSApplication.shared, hasVisibleWindows: false))
        #expect(log.events == ["window"] && delegate.navigator.section == .connection)
        #expect(!delegate.applicationShouldTerminateAfterLastWindowClosed(NSApplication.shared))
    }

    @Test func aStartByHandOpensConnection() async {
        delegate.begin(isLogin: false)
        #expect(log.events == ["window"] && delegate.navigator.section == .connection)
    }

    /// EX-19.
    @Test func aSecondStartOpensTheFirstAppAndEnds() async {
        let first = OtherApp()
        delegate.others = { [first] }
        delegate.openApp = { [log] in log.events.append("open \($0.lastPathComponent)") }
        delegate.applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
        await clock.advance(by: .milliseconds(1900))
        // The first one can be at its end, after "Open Again".
        #expect(log.events == [])
        await clock.advance(by: .milliseconds(100))
        #expect(log.events == ["open Ombra.app", "end"] && client.tries == 0)
    }

    @Test func anAppThatEndsInTheseTwoSecondsIsNoFirstOne() async {
        let old = OtherApp()
        delegate.others = { [old] }
        async let first = delegate.firstProcess()
        await clock.advance(by: .seconds(1))
        old.hasEnded = true
        await clock.advance(by: .seconds(1))
        #expect(await first == nil)
        delegate.others = { [] }
        #expect(await delegate.firstProcess() == nil)
    }

    nonisolated final class OtherApp: NSRunningApplication, @unchecked Sendable {
        nonisolated(unsafe) var hasEnded = false
        override var isTerminated: Bool { hasEnded }
        override var bundleURL: URL? { URL(filePath: "/Applications/Ombra.app") }
    }

    // MARK: End of the app

    /// EX-169. Only "Quit and Disconnect" ends the VPN.
    @Test func aNormalEndSendsNoDisconnect() async {
        await start(.sample("connected"))
        // As NSApplication does it: it asks the delegate, if this has an answer.
        #expect(!delegate.responds(to: #selector(NSApplicationDelegate.applicationShouldTerminate)))
        #expect(!delegate.responds(to: #selector(NSApplicationDelegate.applicationWillTerminate)))
        NotificationCenter.default.post(name: NSApplication.willTerminateNotification, object: nil)
        await settle()
        #expect(client.sent == [.hello] && app.state?.phase == .connected)
    }

    // MARK: Connect at launch

    @Test func theConnectAtLaunchWaitsForTheNetworkAndGoesOutOneTime() async {
        let offline = DaemonState.sample("off") { ($0.settings.connectAtLaunch, $0.online) = (true, false) }
        await start(offline)
        #expect(connects == 0)
        await push(.sample("off") { $0.settings.connectAtLaunch = true })
        #expect(connects == 1 && client.sent.last == .connect(nil))
        await answer(.connect)
        await push(.sample("connected") { $0.settings.connectAtLaunch = true })
        await clock.advance(by: .seconds(5))
        await push(.sample("off") { $0.settings.connectAtLaunch = true })
        await clock.advance(by: .seconds(5))
        #expect(connects == 1 && log.events == [])
    }

    @Test(arguments: [false, true]) func theConnectAtLaunchNeedsTheSettingAndAVPNThatIsOff(isOn: Bool) async {
        await start(isOn ? .sample("connected") { $0.settings.connectAtLaunch = true } : .sample("off"))
        // A switch of the setting is not a start of the app.
        await push(.sample("off") { $0.settings.connectAtLaunch = true })
        #expect(connects == 0)
    }

    @Test func anErrorOfTheConnectAtLaunchGivesANotification() async {
        await start(.sample("off") { $0.settings.connectAtLaunch = true })
        await answer(.connect, .otherVpn)
        // It names no place and no reason (EX-156, EX-184).
        let note = "Automatic connect failed: Could not connect automatically at launch."
        #expect(log.events == [note] && app.connectError == .otherVpn)
        // An error of a later connect is only in the window and in the menu.
        app.connect()
        await answer(.connect, .otherVpn)
        #expect(connects == 2 && log.events == [note])
    }

    // MARK: Problems

    @Test func anotherVPNGivesOneNotificationOnlyIfItComesWhileTheAppRuns() async {
        let other = DaemonState.sample("connected") { $0.problem = .otherVpn }
        await start(other)
        #expect(log.events == [])
        await push(.sample("connected"))
        await push(other)
        await push(.sample("connected") { ($0.problem, $0.oldFlows) = (.otherVpn, true) })
        // EX-185.
        #expect(log.events == ["Ombra tunnel stopped: Another VPN app took over the connection."])
    }

    @Test func anExpiredAccountOpensAccountOneTimeForEachConnect() async {
        let expired = DaemonState.sample("connecting") { $0.problem = .accountExpired }
        await start(.sample("off"))
        await push(expired)
        #expect(log.events == ["window"] && delegate.navigator.section == .account)
        await push(.sample("connecting"))
        await push(expired)
        #expect(log.events == ["window"])
        await push(.sample("off"))
        await push(expired)
        #expect(log.events == ["window", "window"])
    }

    // MARK: Quit and Disconnect

    @Test func quitAndDisconnectEndsAfterTheAnswer() async {
        await start(.sample("connected"))
        let quit = Task { await delegate.quitAndDisconnect() }
        await settle()
        #expect(client.sent.last == .disconnect && log.events == [])
        await answer(.disconnect)
        await push(.sample("off"))
        await clock.advance(by: .seconds(1))
        await quit.value
        #expect(log.events == ["end"])
    }

    @Test func quitAndDisconnectWaitsForARunningConnectFirst() async {
        await start(.sample("off"))
        app.connect()
        let quit = Task { await delegate.quitAndDisconnect() }
        await settle()
        #expect(client.sent.last == .connect(nil))
        await answer(.connect)
        await push(.sample("connecting"))
        await clock.advance(by: .seconds(1))
        #expect(client.sent.last == .disconnect && log.events == [])
        await answer(.disconnect)
        await push(.sample("off"))
        await clock.advance(by: .seconds(1))
        await quit.value
        #expect(log.events == ["end"])
    }

    @Test func aServiceThatHangsDoesNotStopTheEnd() async {
        await start(.sample("connected"))
        let quit = Task { await delegate.quitAndDisconnect() }
        await clock.advance(by: .milliseconds(4900))
        #expect(log.events == [])
        await clock.advance(by: .milliseconds(200))
        await quit.value
        #expect(log.events == ["end"])
    }

    /// The app could not send `disconnect`, so the VPN can stay on.
    @Test func aServiceThatHangsInAConnectGivesTheQuestion() async {
        await start(.sample("off"))
        app.connect()
        let quit = Task { await delegate.quitAndDisconnect() }
        await clock.advance(by: .milliseconds(5100))
        await quit.value
        #expect(client.sent.last == .connect(nil) && log.events == ["ask"])
    }

    @Test func aLockThatDoesNotOpenKeepsTheAppAndOpensConnection() async {
        await start(.sample("connected"))
        delegate.navigator.section = .help
        let quit = Task { await delegate.quitAndDisconnect() }
        await settle()
        await answer(.disconnect, .unlockFailed)
        await push(.sample("off") { $0.problem = .unlockFailed })
        await clock.advance(by: .seconds(1))
        await quit.value
        #expect(log.events == ["window"] && delegate.navigator.section == .connection)
    }

    @Test func withoutASessionTheAppAsksBeforeItEnds() async {
        await delegate.quitAndDisconnect()
        #expect(log.events == ["ask"])
        delegate.askToQuit = { true }
        await delegate.quitAndDisconnect()
        #expect(log.events == ["ask", "end"])
    }

    // MARK: Icon and status menu

    /// Nil: the moon moves.
    @Test func theIconHasTheShapeOfTheState() async {
        await start(.sample("off"))
        #expect(app.wording.stillShape == .ring && !app.wording.hasMark)
        app.connect()
        #expect(app.wording.stillShape == nil)
        await answer(.connect)
        await push(.sample("connected"))
        await clock.advance(by: .seconds(1))
        #expect(app.wording.stillShape == .full)
        app.disconnect()
        #expect(app.wording.stillShape == nil)
        await answer(.disconnect)
        // A moon with a dot stands still, also while the VPN connects.
        await push(.sample("connecting") { $0.problem = .udpBlocked })
        await clock.advance(by: .seconds(6))
        #expect(app.wording.stillShape == .crescent && app.wording.hasMark)
    }

    /// The words and the order of the rows are tests of the kit. This one is for the items.
    @Test func theStatusMenuHasOneItemForEachRowAndChangesOnlyTheOthers() throws {
        let menu = StatusMenu(app: app, navigator: delegate.navigator, open: { [log] in log.events.append("open") }, quit: {})
        let first: [MenuRow] = [.toggle(line: "Not Connected", hint: nil, isOn: false, isEnabled: true), .open, .quit]
        menu.show(first)
        let row = try #require(menu.menu.items[0].view)
        let long = String(repeating: "A long problem text. ", count: 40)
        let via: [ViaRow] = [.place(.any, title: "Quick Connect", isUsed: true), .separator, .more]
        menu.show([.toggle(line: "Connecting...", hint: "Click to Cancel", isOn: false, isEnabled: true),
                   .lock("Leak lock on", isBroken: false), .problem(long), .fix(.set(Change(transport: .tcpTls))),
                   .fix(.disconnectToSignIn), .connectVia(via, isEnabled: false), .separator, .open, .version("v0.1.0"), .quit])
        let items = menu.menu.items
        #expect(items.map(\.title) == ["Ombra", "Leak lock on", StatusMenu.wrap(long), "Use TCP/TLS", "Disconnect to Sign In",
                                       "Connect via...", "", "Open Ombra", "v0.1.0", "Quit and Disconnect", "Ombra"])
        #expect(items[0].view === row)
        #expect(items[2].title.split(separator: "\n").count == 4)
        #expect(items.map(\.isEnabled) == [true, true, true, true, true, false, false, true, false, true, true])
        // The keys of UI 5.2. The last item has the key of the switch row.
        #expect(items.map(\.keyEquivalent) == ["", "", "", "\r", "", "", "", "o", "", "q", "\r"])
        #expect(items[3].keyEquivalentModifierMask == [.shift, .command] && items[10].isHidden)
        #expect(items[5].submenu?.items.map(\.state) == [.on, .off, .off])
        menu.menu.performActionForItem(at: 7)
        #expect(log.events == ["open"])
        menu.show(first)
        #expect(menu.menu.items.count == 4 && menu.menu.items[0].view === row)
    }
}

/// The window of AppKit. One after the other, because only one window can have the name of the frame.
@Suite(.serialized, .timeLimit(.minutes(1))) struct WindowTests {
    let client = FakeClient()
    let app: AppModel
    let delegate: AppDelegate
    let log = AppDelegateTests.Log()

    init() {
        let preferences = Preferences(defaults: MemoryDefaults())
        preferences.loginAsked = true
        app = AppModel(client: client, preferences: preferences, sleep: FakeClock().sleep)
        delegate = AppDelegate(app: app, preferences: preferences)
    }

    /// EX-11 and EX-16. The status item stays, and the VPN too.
    @Test func theDockIconIsThereOnlyWhileTheWindowIsOpen() async {
        delegate.showInDock = { [log] in log.events.append($0 ? "in the Dock" : "not in the Dock") }
        delegate.openScene = { [log] in log.events.append("scene") }
        app.open()
        await settle()
        client.answer(DaemonMessage(ok: true, state: .sample("connected")))
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 300, height: 200), styleMask: .titled, backing: .buffered,
                              defer: true)
        window.isReleasedWhenClosed = false
        defer { Self.forgetFrame(of: window) }
        delegate.navigator.show(.connection)
        delegate.windowMade(window)
        await settle()
        // The place in the Dock comes before the window: else the window opens behind the other apps.
        #expect(log.events == ["in the Dock", "scene"])
        NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: window)
        await settle()
        #expect(log.events == ["in the Dock", "scene", "not in the Dock"])
        #expect(client.sent == [.hello] && app.state?.phase == .connected)
        // A window that opens again at once keeps the icon.
        delegate.navigator.show(.help)
        NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: window)
        delegate.navigator.show(.help)
        await settle()
        #expect(log.events.last == "scene")
    }

    /// AP-20. SwiftUI sets the default size after it made the window. The frame of the last time must win.
    @Test func theWindowHasTheFrameOfTheLastTime() async {
        let key = "NSWindow Frame \(AppDelegate.frameName)"
        #expect(UserDefaults.standard.object(forKey: key) == nil)
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 300, height: 200), styleMask: [.titled, .resizable],
                              backing: .buffered, defer: true)
        window.isReleasedWhenClosed = false
        defer { Self.forgetFrame(of: window) }
        window.setFrame(CGRect(x: 40, y: 50, width: 420, height: 310), display: false)
        window.saveFrame(usingName: AppDelegate.frameName)
        window.setFrame(CGRect(x: 0, y: 0, width: 300, height: 200), display: false)
        delegate.windowMade(window)
        #expect(window.frameAutosaveName.isEmpty)
        window.setFrame(CGRect(x: 10, y: 10, width: 330, height: 230), display: false)
        await settle()
        #expect(window.frameAutosaveName == AppDelegate.frameName && window.frame.size == CGSize(width: 420, height: 310))
    }

    /// AppKit stores the frame in the preferences of the test program.
    static func forgetFrame(of window: NSWindow) {
        window.setFrameAutosaveName("")
        NSWindow.removeFrame(usingName: AppDelegate.frameName)
    }
}
