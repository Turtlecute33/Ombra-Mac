import AppKit
import Observation
import OmbraKit
import UserNotifications

/// The life of the app (UI part 2). It makes the three objects that each view gets from the environment.
final class AppDelegate: NSObject, NSApplicationDelegate {
    let app: AppModel
    let preferences: Preferences
    let navigator: Navigator

    /// Opens the scene. Only SwiftUI has this action, so `OmbraApp` sets it.
    var openScene: () -> Void = {}
    private weak var window: NSWindow?
    /// Also true for a window in the Dock and for a hidden app.
    private var isWindowOpen = false
    private var statusItem: StatusItem?

    // The tests set recorders and a clock.
    lazy var notify: (_ title: String, _ text: String) -> Void = { [unowned self] in post($0, $1) }
    var askToQuit: () async -> Bool = AppDelegate.askToQuit
    var end: () -> Void = { NSApp.terminate(nil) }
    /// The Dock icon, and with it the place in front of the other apps.
    var showInDock: (Bool) -> Void = { isShown in
        NSApp.setActivationPolicy(isShown ? .regular : .accessory)
        if isShown { NSApp.activate() }
    }
    /// The other processes of Ombra.
    var others: () -> [NSRunningApplication] = {
        Bundle.main.bundleIdentifier.map(NSRunningApplication.runningApplications)?.filter { $0 != .current } ?? []
    }
    /// As a click on its icon in Finder.
    var openApp: (URL) async -> Void = {
        _ = try? await NSWorkspace.shared.openApplication(at: $0, configuration: NSWorkspace.OpenConfiguration())
    }
    var sleep: (Duration) async throws -> Void = { try await Task.sleep(for: $0) }

    override convenience init() {
        let preferences = Preferences()
        self.init(app: AppModel(preferences: preferences), preferences: preferences)
    }

    /// The tests give a model with a fake client.
    init(app: AppModel, preferences: Preferences) {
        (self.app, self.preferences) = (app, preferences)
        navigator = Navigator(app: app, preferences: preferences, actions: Navigator.Actions(
            openWindow: {}, openURL: { NSWorkspace.shared.open($0) }, openVPNSettings: Self.openVPNSettings, copy: Self.copy,
            saveDiagnostics: { Task { await Diagnostics.save(app: app, window: NSApp.mainWindow) } }))
        super.init()
        navigator.actions.openWindow = { [unowned self] in showWindow() }
    }

    // MARK: Start and end

    func applicationDidFinishLaunching(_ notification: Notification) {
        // The event is valid only while this function runs.
        let isLogin = Self.isLogin(NSAppleEventManager.shared().currentAppleEvent)
        Task {
            if let first = await firstProcess() {
                await openApp(first)
                return end()
            }
            statusItem = StatusItem(app: app, navigator: navigator, open: openOmbra) {
                Task { await self.quitAndDisconnect() }
            }
            // It stops a process without a bundle identifier, for example `swift run`.
            if Bundle.main.bundleIdentifier != nil { UNUserNotificationCenter.current().delegate = self }
            begin(isLogin: isLogin)
        }
    }

    /// macOS started the app as a login item.
    static func isLogin(_ start: NSAppleEventDescriptor?) -> Bool {
        start?.paramDescriptor(forKeyword: keyAEPropData)?.enumCodeValue == keyAELaunchedAsLogInItem
    }

    /// At a login no window comes (UI 2.2).
    func begin(isLogin: Bool) {
        app.open()
        watch(NSWorkspace.didWakeNotification) { $0.open() }
        watch(NSWorkspace.sessionDidResignActiveNotification) { $0.sessionChanged(isActive: false) }
        watch(NSWorkspace.sessionDidBecomeActiveNotification) { $0.sessionChanged(isActive: true) }
        watch(NSWorkspace.screensDidSleepNotification) { $0.displayChanged(isAwake: false) }
        watch(NSWorkspace.screensDidWakeNotification) { $0.displayChanged(isAwake: true) }
        Task { await watchProblems() }
        Task { await connectAtLaunch() }
        if !isLogin { navigator.show(.connection) }
    }

    /// The bundle of the Ombra that runs already (EX-19). "Open Again" of the page G2 starts the new app before the old one ends,
    /// so the old one has a moment for its end.
    func firstProcess() async -> URL? {
        guard let first = others().first else { return nil }
        for _ in 0..<20 where !first.isTerminated { try? await sleep(.milliseconds(100)) }
        return first.isTerminated ? nil : first.bundleURL
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    /// "Quit and Disconnect" (UI 2.3). All other ways to quit leave the VPN on.
    func quitAndDisconnect() async {
        switch await app.disconnect(within: .seconds(5)) {
        case .off, .late: end()
        case .locked: navigator.show(.connection)
        case .unknown: if await askToQuit() { end() }
        }
    }

    private static func askToQuit() async -> Bool {
        // A modal window in a job of the main queue stops all other jobs, so also the model.
        await withCheckedContinuation { answer in
            RunLoop.main.perform {
                MainActor.assumeIsolated {
                    NSApp.activate()
                    let alert = NSAlert()
                    alert.messageText = Question.quit.title
                    alert.addButton(withTitle: Question.quit.button)
                    alert.addButton(withTitle: Texts.cancel)
                    answer.resume(returning: alert.runModal() == .alertFirstButtonReturn)
                }
            }
        }
    }

    // MARK: Window

    /// The user comes back to the app, for example from System Settings after a click on "Open Login Items".
    func applicationDidBecomeActive(_ notification: Notification) { app.becameActive() }

    /// A second start is the way in when the menu bar has no place for the icon, or the user turned it off (UX-8).
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        openOmbra()
        return false
    }

    /// An open window comes to the front with its section, a new one shows Connection.
    private func openOmbra() {
        if isWindowOpen { showWindow() } else { navigator.show(.connection) }
    }

    /// The Dock icon is there only while the window is open.
    private func showWindow() {
        showInDock(true)
        openScene()
        isWindowOpen = true
    }

    /// The name of the frame that macOS stores. A layout with another first size gets a new name: a Mac can have the frame of the
    /// sidebar layout ("main") and of the small window ("window"), and a window of the second one opened too small for Connection.
    static let frameName = "main-920x700"

    /// Only at the first opening: SwiftUI keeps a closed window with its views.
    func windowMade(_ window: NSWindow) {
        self.window = window
        // SwiftUI does not keep the frame without the restoration of windows. It sets the default size after this call, so an
        // earlier name would store the wrong size (AP-20).
        Task { window.setFrameAutosaveName(Self.frameName) }
        let center = NotificationCenter.default
        center.addObserver(forName: NSWindow.willCloseNotification, object: window, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.windowClosed() }
        }
    }

    private func windowClosed() {
        isWindowOpen = false
        // After this event: the menu item "Close Window" is still highlighted now.
        Task { if !isWindowOpen { showInDock(false) } }
    }

    /// Command-W and Command-Q (EX-17).
    func closeWindow() { window?.performClose(nil) }

    // MARK: Events of the daemon

    /// "Automatically connect at launch" (UI 10.1): one time for each start of the app.
    private func connectAtLaunch() async {
        for await state in Observations({ [app] in app.state }) {
            guard let state else { continue }
            guard state.settings.connectAtLaunch && state.phase == .off && app.pending != .connect else { return }
            if state.online { break }
        }
        app.connect()
        for await (pending, error) in Observations({ [app] in (app.pending, app.connectError) }) where pending != .connect {
            if error != nil { notify(Texts.autoConnectFailedTitle, Texts.autoConnectFailed) }
            return
        }
    }

    /// An account without time opens Account, one time for each connect (EX-76). Another VPN gives a notification (UI 10.1). A
    /// problem that was there before the app is not an event.
    private func watchProblems() async {
        var old: DaemonState?
        var isExpiryShown = false
        for await state in Observations({ [app] in app.state }) {
            defer { old = state }
            guard let state else { continue }
            if state.phase != .connecting { isExpiryShown = false }
            if state.phase != .off && state.problem == .accountExpired {
                if old != nil && !isExpiryShown { navigator.show(.account) }
                isExpiryShown = true
            }
            if state.phase == .connected && state.problem == .otherVpn, let old, old.problem != .otherVpn {
                notify(Texts.otherVPNTitle, Texts.otherVPN)
            }
        }
    }

    private func watch(_ name: Notification.Name, _ action: @escaping @MainActor (AppModel) -> Void) {
        NSWorkspace.shared.notificationCenter.addObserver(forName: name, object: nil, queue: .main) { [app] _ in
            MainActor.assumeIsolated { action(app) }
        }
    }

    // MARK: Actions of `Navigator`

    private static func openVPNSettings() {
        URL(string: "x-apple.systempreferences:com.apple.NetworkExtensionSettingsUI.NESettingsUIExtension")
            .map { _ = NSWorkspace.shared.open($0) }
    }

    private static func copy(_ text: String) {
        let clipboard = NSPasteboard.general
        clipboard.prepareForNewContents(with: .currentHostOnly)
        clipboard.setString(text, forType: .string)
    }
}

extension AppDelegate: UNUserNotificationCenterDelegate {
    /// macOS asks for the permission at the first notification. Without it, the icon and the window show the event.
    private func post(_ title: String, _ text: String) {
        guard Bundle.main.bundleIdentifier != nil else { return }
        let content = UNMutableNotificationContent()
        (content.title, content.body) = (title, text)
        // A new one with the same identifier replaces the old one.
        let request = UNNotificationRequest(identifier: title, content: content, trigger: nil)
        Task {
            let center = UNUserNotificationCenter.current()
            if (try? await center.requestAuthorization(options: .alert)) == true { try? await center.add(request) }
        }
    }

    /// Also while Ombra is in front.
    func userNotificationCenter(_ center: UNUserNotificationCenter,
                                willPresent notification: UNNotification) async -> UNNotificationPresentationOptions { .banner }

    /// A click.
    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        navigator.show(.connection)
    }
}
