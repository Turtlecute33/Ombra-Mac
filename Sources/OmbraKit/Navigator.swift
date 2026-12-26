import Foundation
import Observation

/// The place in the window (DESIGN §8.2, §8.3). The pages, the status menu and the main menu use the same object: each fix, each
/// web page and each dialog goes through it.
@Observable
public final class Navigator {
    /// The sections in their order (UI 2.5). The first four have a tab, Help and About have none (UI 0.2).
    public nonisolated enum Section: CaseIterable, Sendable {
        case connection, location, account, settings, help, about

        /// The tab, the title of the window and the main menu.
        public var title: String {
            switch self {
            case .connection: "Connection"
            case .location: "Location"
            case .account: "Account"
            case .settings: "Settings"
            case .help: "Help"
            case .about: "About"
            }
        }
    }

    /// The two web pages that need the account number (UI 7.4).
    public nonisolated enum AccountAction: Equatable, Sendable { case payments, configurations }

    public nonisolated enum SettingsPart: Equatable, Sendable {
        case general, dns, `protocol`, hosting, leakPrevention, network, appearance, advanced
    }

    /// The dialogs that do not belong to one page. `RootView` shows them, also above a gate page.
    public nonisolated enum Dialog: Equatable, Sendable {
        /// The first use of "Another Server" (UI 4.2).
        case explainServer
        /// Internet traffic waits while the VPN connects, so a browser can open nothing (UI 7.4).
        case disconnectToOpen(WebPage)
        /// The hosting rules allow a choice only together with another one (UI 6.2, 8.8).
        case move(RouteMove)

        public var title: String {
            switch self {
            case .explainServer: "Change the exit server"
            case .disconnectToOpen: "Ombra must disconnect to open this page"
            case .move(let move): move.title
            }
        }

        public var text: String? {
            switch self {
            case .explainServer: """
                This button connects you to another server in the same city. Websites and services then see a different IP \
                address. Use it when a service blocks the address of your exit. The new server becomes your last used choice.
                """
            case .disconnectToOpen: nil
            case .move(let move): move.text
            }
        }

        /// The button that calls `confirm`. The other one is "Cancel".
        public var button: String {
            switch self {
            case .explainServer: "Change Server"
            case .disconnectToOpen: "Disconnect and Open"
            case .move: "Change Both"
            }
        }
    }

    /// What only the app can do. `AppDelegate` sets the closures, and the tests set recorders.
    public struct Actions {
        /// Makes the window or brings it to the front.
        public var openWindow: () -> Void
        /// Opens the default browser.
        public var openURL: (URL) -> Void
        public var openVPNSettings: () -> Void
        /// For a command, never for the account number: that needs the rules of UI 7.4.
        public var copy: (String) -> Void
        public var saveDiagnostics: () -> Void

        public init(openWindow: @escaping () -> Void, openURL: @escaping (URL) -> Void, openVPNSettings: @escaping () -> Void,
                    copy: @escaping (String) -> Void, saveDiagnostics: @escaping () -> Void) {
            (self.openWindow, self.openURL, self.openVPNSettings) = (openWindow, openURL, openVPNSettings)
            (self.copy, self.saveDiagnostics) = (copy, saveDiagnostics)
        }
    }

    /// Location always opens on "Exit", without a selection. So set `side` or `isSearching` after the section.
    public var section = Section.connection {
        didSet { if section != oldValue { (side, selection, isSearching, moveError) = (.exit, nil, false, nil) } }
    }
    /// The tab of Location.
    public var side = Side.exit
    /// The selected row of Location, for the keys and the main menu. For a pin it is a city or a relay.
    public var selection: Place?
    /// The search field of Location has the cursor.
    public var isSearching = false
    /// The part that Settings must show. The page sets it to nil when it did this.
    public var settingsPart: SettingsPart?
    /// The action that Account, or the page of a new account, must start. The page sets it to nil when it starts.
    public var accountAction: AccountAction?
    /// SwiftUI sets it to nil when the dialog closes.
    public var dialog: Dialog?
    /// The error after the button of `Dialog.move`. Location and Settings show it.
    public private(set) var moveError: Code?
    @ObservationIgnored public var actions: Actions

    @ObservationIgnored let app: AppModel
    @ObservationIgnored let preferences: Preferences

    public init(app: AppModel, preferences: Preferences, actions: Actions) {
        (self.app, self.preferences, self.actions) = (app, preferences, actions)
    }

    /// Opens the window too. A gate page stays in front of the section.
    public func show(_ section: Section) {
        self.section = section
        actions.openWindow()
    }

    /// The only way of a fix, for the page, the status menu and the main menu.
    public func perform(_ fix: Fix) {
        switch fix {
        case .connect(let place): app.connect(place)
        // After an error the cause stays, and so does its notice.
        case .set(let change): Task.immediate { _ = await app.set(change) }
        case .allowedLocation:
            if let route = app.allowedRoute { Task.immediate { _ = await app.move(to: route, connects: false) } }
        case .anotherServer: anotherServer()
        case .tryAgain: app.tryAgain()
        case .disconnectToSignIn: app.disconnectToSignIn()
        case .account(let action?): open(.account(action))
        case .account(nil): show(.account)
        case .settings(let part):
            show(.settings)
            settingsPart = part
        case .lockSettings: perform(.settings(.leakPrevention))
        case .help: show(.help)
        case .vpnSettings: actions.openVPNSettings()
        case .saveDiagnostics: actions.saveDiagnostics()
        case .copy(let text): actions.copy(text)
        case .open(let page): open(page)
        case .dismiss: app.dismiss()
        case .donate:
            preferences.delayDonation(days: 365)
            app.dismiss()
            open(.donate)
        // The model stored the next date when the notice came.
        case .donateLater: app.dismiss()
        }
    }

    /// An exit that the user chose in a list or a menu. It connects at once, except if the hosting rules need another entry
    /// relay for it: then a dialog asks first. The place in use and an excluded place do nothing.
    public func connect(_ exit: Place) { if !app.isCurrent(exit), isFree(.place(exit, .exit)) { app.connect(exit) } }

    /// The same for an entry relay, which is a setting. Nil: no error.
    public func useEntry(_ entry: Place) async -> Code? {
        isFree(.place(entry, .entry)) ? await app.set(Change(entry: entry)) : nil
    }

    /// The choice can go out as it is. If it needs another one too, a dialog asks first. The error of the last question ends.
    public func isFree(_ request: RouteRequest) -> Bool {
        moveError = nil
        let effect = app.effect(of: request)
        if case .moves(let move) = effect { ask(.move(move)) }
        return effect == .free
    }

    /// Each web page of the app opens here (UI 7.4). For `account`, the page asks for the number and then calls
    /// `openAccountPage`.
    public func open(_ page: WebPage) {
        if case .account(let action) = page {
            // The page of a new account shows the number already, and it is not in a section.
            if app.wording.page == .newAccount { actions.openWindow() } else { show(.account) }
            if isWaiting { ask(.disconnectToOpen(page)) } else { accountAction = action }
        } else if let url = page.url {
            if isWaiting { ask(.disconnectToOpen(page)) } else { actions.openURL(url) }
        }
    }

    /// The button of a dialog. SwiftUI can close the dialog before this call, so the dialog is an argument.
    public func confirm(_ dialog: Dialog) {
        self.dialog = nil
        switch dialog {
        case .explainServer:
            preferences.exitChangeExplained = true
            anotherServer()
        case .disconnectToOpen(let page):
            // If the lock did not open, a page cannot load. After 15 s without an answer, the notice says it.
            Task.immediate { if await app.disconnect(within: .seconds(20)) == .off { open(page) } }
        case .move(let move): confirm(move)
        }
    }

    private func confirm(_ move: RouteMove) {
        let effect = app.effect(of: move.request)
        if case .moves(let new) = effect, new != move {
            // New lists changed the answer. The new question comes after SwiftUI closed this one.
            Task { ask(.move(new)) }
        } else if let effect, effect != .locked {
            Task.immediate {
                let error = effect == .free ? await app.send(move.request) : await app.move(to: move.to, connects: move.isExit)
                guard let error else { return }
                // The question can come from a menu. Location has a place for its error, and in Settings the page of the
                // hosting rules has one (UO-7).
                if section == .settings { settingsPart = .hosting } else { section = .location }
                moveError = error
            }
        }
    }

    /// After Touch ID, or from the page of a new account. Nothing keeps the number: if the VPN connects now, the page must ask
    /// again.
    public func openAccountPage(_ action: AccountAction, number: String) {
        if isWaiting { return ask(.disconnectToOpen(.account(action))) }
        let path = action == .payments ? "pay" : "account/tunnels"
        // The browser does not send a fragment to the server.
        guard let url = URL(string: "https://obscura.com/\(path)#account_id=\(number)") else { return }
        if action == .payments { app.paymentOpened() }
        actions.openURL(url)
    }

    /// The main button of UI 3.5.
    public func main() {
        guard let button = app.wording.button, button.isEnabled else { return }
        switch button.kind {
        case .quickConnect: connect(.any)
        case .cancel, .disconnect: app.disconnect()
        case .disconnecting: break
        case .manageAccount: show(.account)
        }
    }

    /// The switch row of the status menu (UI 5.3). It is the main button, but it connects to the last used choice. Without a
    /// button, the window has the page that helps.
    public func toggle() {
        guard let button = app.wording.button else { return actions.openWindow() }
        if button.kind != .quickConnect { main() } else if button.isEnabled { app.connect() }
    }

    /// The first use explains it.
    public func anotherServer() {
        guard let server = app.nextServer else { return }
        if preferences.exitChangeExplained { app.connect(.one(server.id)) } else { ask(.explainServer) }
    }

    /// An own `connect` counts at once: the answer can come before the page is there.
    private var isWaiting: Bool { app.state?.phase == .connecting || app.pending == .connect }

    private func ask(_ dialog: Dialog) {
        (self.dialog, moveError) = (dialog, nil)
        actions.openWindow()
    }
}

/// The app makes no network connection: each page opens in the browser.
public nonisolated enum WebPage: Equatable, Sendable {
    case check, dnsHelp, releases, issues, terms, obscura
    /// The code of Ombra, and of the client whose core it uses.
    case source, core
    case donate, x, nostr
    /// A page or the home of an exit server.
    case link(URL)
    case account(Navigator.AccountAction)

    /// Nil for a link without https://, and for `account`: its link has the number, so only `openAccountPage` makes it.
    public var url: URL? {
        switch self {
        case .check: URL(string: "https://obscura.com/check")
        case .dnsHelp: URL(string: "https://obscura.com/knowledge/dns-options")
        case .releases: URL(string: "https://github.com/Turtlecute33/Ombra-Mac/releases")
        case .issues: URL(string: "https://github.com/Turtlecute33/Ombra-Mac/issues")
        case .terms: URL(string: "https://obscura.com/legal/")
        case .obscura: URL(string: "https://obscura.com")
        case .source: URL(string: "https://github.com/Turtlecute33/Ombra-Mac")
        case .core: URL(string: "https://github.com/Sovereign-Engineering/obscuravpn-client")
        case .donate: URL(string: """
            https://btcpay.priorato.org/api/v1/invoices?storeId=31ntjiLSTmSSuTC6FrR81z6AAku46bLF2FKAL3MFHtV5&orderId=Donation\
            &checkoutDesc=Donation&currency=USD
            """)
        case .x: URL(string: "https://x.com/turtlecute33")
        case .nostr: URL(string: "https://primal.net/turtlecute")
        case .link(let url): url.scheme?.lowercased() == "https" ? url : nil
        case .account: nil
        }
    }
}
