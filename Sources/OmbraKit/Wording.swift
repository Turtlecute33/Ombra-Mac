import Foundation

/// The words, the moon and the main button of one moment (UI 3.1). The page, the toolbar, both menus, the icon and VoiceOver use
/// the same value.
public nonisolated struct Wording: Equatable, Sendable {
    /// On the pages `loading` and `service`, their title.
    public var headline: String
    public var second: String?
    /// For all places other than the page Connection.
    public var short: String
    public var moon: Moon
    /// The dot next to the moon: a problem.
    public var hasMark = false
    /// The colour of the moon. The headline has it too, but not orange (UI 3.3).
    public var tone = Tone.normal
    /// Nil: no main action.
    public var button: MainButton?
    public var page = Page.main

    private init(_ headline: String, _ second: String?, short: String? = nil, _ moon: Moon, hasMark: Bool = false,
                 _ tone: Tone = .normal, _ button: MainButton.Kind? = nil, isEnabled: Bool = true) {
        (self.headline, self.second, self.short, self.moon) = (headline, second, short ?? headline, moon)
        (self.hasMark, self.tone, self.button) = (hasMark, tone, button.map { MainButton($0, isEnabled: isEnabled) })
    }

    /// `target` and `isChanging`: those of `AppModel`. `isValidating`: the app waits for the first answer about the account.
    /// `account`: the texts of UI 3.4. `error`: of the last `connect` or `disconnect`. `isMarked`: a notice that marks the icon
    /// shows.
    init(service: AppModel.Service, state: DaemonState?, pending: Command?, target: Place?, isChanging: Bool, isValidating: Bool,
         exits: [Server], account: @autoclosure () -> AccountText, error: Code?, isMarked: Bool, lastWanted: Bool, loginAsked: Bool) {
        guard let state else {
            let moon = lastWanted ? Moon.crescent : .ring
            self = service == .silent ? Wording("No answer from the Ombra service", nil, moon, hasMark: true)
                : Wording("Loading initial app status", lastWanted ? "The VPN can be down until the service answers." : nil,
                          short: "Checking...", moon)
            page = service == .silent ? .service : .loading
            return
        }
        self = Self.row(state, pending: pending, target: target, isChanging: isChanging, isValidating: isValidating, exits: exits,
                        account: account, error: error)
        hasMark = hasMark || isMarked
        if state.problem == .serviceFault {
            page = .service
        } else if !loginAsked {
            page = .askLogin
        } else if state.account?.loggedIn == false {
            page = .login
        } else if let account = state.account, account.newAccount && account.mine {
            page = .newAccount
        }
    }

    /// The first row that is true.
    private static func row(_ state: DaemonState, pending: Command?, target: Place?, isChanging: Bool, isValidating: Bool,
                            exits: [Server], account: () -> AccountText, error: Code?) -> Wording {
        let isWanted = state.phase != .off
        // A double click must not connect and disconnect (AP-2).
        let isFree = pending != .connect && pending != .disconnect
        let isConnecting = state.phase == .connecting || (pending == .connect && (isChanging || !isWanted))
        if state.problem == .serviceFault {
            // It hides the problem `unlockFailed`. The user must be able to press Disconnect again (AP-16).
            let canDisconnect = isWanted || error == .unlockFailed
            return Wording("The Ombra service has a fault", nil, short: "Service fault", isWanted ? .crescent : .ring,
                           hasMark: true, .normal, canDisconnect ? .disconnect : nil, isEnabled: isFree)
        }
        // Only until the state says that the VPN is off. The command stays some time after that, against a double click, and
        // the words must not wait for it.
        if pending == .disconnect && (isWanted || state.problem == .unlockFailed) {
            return Wording("Disconnecting", "Ombra removes the routes and opens the lock.", short: "Disconnecting...", .waning,
                           .normal, .disconnecting, isEnabled: false)
        }
        if state.problem == .unlockFailed {
            return Wording("The lock did not open", "Press Disconnect again, or restart this Mac.", .crescent, hasMark: true,
                           .red, .disconnect, isEnabled: isFree)
        }
        if state.account?.loggedIn == false {
            return isWanted
                ? Wording("The VPN is on, but there is no login", "Log in, or disconnect.", short: "Log in, or disconnect", .ring,
                          hasMark: true, .normal, .disconnect, isEnabled: isFree)
                : Wording("Not connected", nil, short: "Not Connected", .ring)
        }
        if isConnecting {
            return connecting(state, isOwn: pending == .connect, target: target, isChanging: isChanging, isFree: isFree,
                              exits: exits)
        }
        if !isWanted {
            if state.account?.active == false {
                let account = account()
                // The section Account also has the reason of a failed payment.
                let text = state.account?.plan == .paymentFailed ? AccountText.pay : account.text
                return Wording(account.heading, text, short: "Not Connected", .ring, hasMark: true, .normal, .manageAccount)
            }
            if !state.online {
                return Wording("Offline", "Ombra needs a network with IPv4 to connect.", .ring, .normal, .quickConnect,
                               isEnabled: false)
            }
            return Wording("Not connected", isValidating ? "Validating Account..." : "This Mac uses the internet without the VPN.",
                           short: "Not Connected", .ring, .normal, .quickConnect)
        }
        if state.problem == .otherVpn { return otherVPN(.disconnect, isEnabled: isFree) }
        let place = state.tunnel?.exit.name ?? Places.name(target ?? .any, in: exits)
        let isGood = state.lock == .ok && state.problem == nil
        return Wording("Connected to \(place)", second(state), .full, isGood ? .green : .normal, .disconnect, isEnabled: isFree)
    }

    /// The rows 11 to 15. `isOwn`: a `connect` waits for its answer, so the state is from before it.
    private static func connecting(_ state: DaemonState, isOwn: Bool, target: Place?, isChanging: Bool, isFree: Bool,
                                   exits: [Server]) -> Wording {
        let place = Places.name(target ?? .any, in: exits)
        let isOpen = state.lock == .broken || (state.problem == .setupFailed && state.lock != .ok)
        let open = isOpen ? "Until the VPN is up, this Mac can use the internet without it." : nil
        // A fact of this Mac, also for a new `connect`: its traffic does not wait.
        if state.problem == .otherVpn { return otherVPN(.cancel, isEnabled: isFree) }
        if !isOwn, state.problem?.isFinal == true {
            return Wording("Cannot connect", open ?? "Internet traffic waits. Do the step below, or cancel.", .crescent,
                           hasMark: true, .red, .cancel, isEnabled: isFree)
        }
        // Without the wish, the daemon refuses the `connect`, and nothing connects later (XP-4).
        if state.phase != .off && (!state.online || (!isOwn && state.problem == .noInternet)) {
            return Wording("Offline", "Ombra connects when the network is back.", .crescent, .normal, .cancel, isEnabled: isFree)
        }
        if isChanging {
            return Wording("Changing location to \(place)", open ?? "Internet traffic waits until the new exit works.",
                           short: "Connecting...", .waxing, .orange, .cancel, isEnabled: isFree)
        }
        if state.reconnecting {
            return Wording("Reconnecting to \(place)", open ?? "Internet traffic waits until the VPN is back.",
                           short: "Reconnecting...", .waxing, .orange, .cancel, isEnabled: isFree)
        }
        return Wording("Connecting to \(place)", open ?? "Internet traffic waits until the VPN is up.", short: "Connecting...",
                       .waxing, .orange, .cancel, isEnabled: isFree)
    }

    private static func otherVPN(_ button: MainButton.Kind, isEnabled: Bool) -> Wording {
        Wording("Another VPN is on", "The traffic of this Mac does not use Ombra now.", .crescent, hasMark: true, .red, button,
                isEnabled: isEnabled)
    }

    /// The second line of the rows 17 to 20 (UI 3.2).
    private static func second(_ state: DaemonState) -> String {
        if state.lock == .broken { return "The VPN is on, but nothing stops leaks." }
        if state.lock == .off && (state.problem == .dnsFailed || state.settings.dns.mode == .system) {
            return "The VPN is on, but names can go outside it."
        }
        return state.lock == .ok && !state.oldFlows && state.problem == nil ? "Traffic is protected." : "Traffic uses the VPN."
    }

    /// Of the icon, for VoiceOver and its tooltip (UI 5.1).
    public func iconLabel(_ lock: LockText?) -> String {
        if let lock, lock.isBroken { "\(short)\(short.hasSuffix(".") ? "" : ".") \(lock.text)" } else { short }
    }
}

/// The line above the gate pages G3 to G5 with the main button (UI 2.4). These pages have no toolbar and no notice. So it says
/// what the VPN does, and Disconnect is one click away (AP-14, AP-16).
public nonisolated struct GateBar: Equatable, Sendable {
    public let text: String
    /// Nil: the VPN is off.
    public let button: MainButton?
    /// The service does not answer. The section Help is behind the page, so the bar shows the ways out.
    public let hasWaysOut: Bool

    /// Nil: another page, or the VPN is off and there is nothing to say.
    init?(_ wording: Wording, notice: Notice?) {
        guard [.askLogin, .login, .newAccount].contains(wording.page) else { return nil }
        let notice = notice?.isInMenu == true ? notice : nil
        button = switch wording.button?.kind {
        case .cancel, .disconnect, .disconnecting: wording.button
        case .quickConnect, .manageAccount, nil: nil
        }
        hasWaysOut = notice?.kind == .stuck
        if button != nil {
            text = "\(wording.headline). \(notice?.text ?? wording.second ?? "")"
        } else if let notice {
            text = notice.text
        } else {
            return nil
        }
    }
}

/// The shape of the moon (UI 5.1). `waxing` and `waning` move.
public nonisolated enum Moon: CaseIterable, Sendable { case ring, crescent, waxing, waning, full }

/// `yellow` is only for `AccountText`.
public nonisolated enum Tone: CaseIterable, Sendable { case normal, orange, green, yellow, red }

/// What the window shows (UI 2.4). `main` is the tabs with a section, the others are gate pages.
public nonisolated enum Page: CaseIterable, Sendable { case loading, service, askLogin, login, newAccount, main }

/// UI 3.5. `Navigator.main` does its work.
public nonisolated struct MainButton: Equatable, Sendable {
    public nonisolated enum Kind: CaseIterable, Sendable { case quickConnect, cancel, disconnect, disconnecting, manageAccount }

    public var kind: Kind
    public var label: String
    public var isEnabled: Bool

    init(_ kind: Kind, isEnabled: Bool = true) {
        (self.kind, self.isEnabled) = (kind, isEnabled)
        label = switch kind {
        case .quickConnect: Texts.quickConnect
        case .cancel: "Cancel Connecting"
        case .disconnect: Texts.disconnect
        case .disconnecting: "Disconnecting"
        case .manageAccount: Texts.manageAccount
        }
    }
}

/// The words of the leak lock (UI 4.2, 11.4), for the lock button, its popover, the status menu and Settings.
public nonisolated struct LockText: Equatable, Sendable {
    public static let what = "The leak lock stops traffic that tries to leave outside the VPN."
    /// In Settings, while there is no `LockText`.
    public static let whenOff = "The leak lock comes on when you connect."
    private static let routing = "Routing only"
    /// Notice 5 uses these two too.
    static let strictFailed = "Strict mode does not hold now."
    static let failed = """
        The leak lock does not work. This network, or a program that binds to Wi-Fi, can take traffic out of the VPN. Ombra \
        tries again.
        """

    public var symbol: String
    public var text: String
    /// The status menu has space for the cause.
    var menuText: String { text == Self.routing ? "\(text): the leak lock does not work" : text }
    /// Red.
    public var isBroken: Bool
    /// The result of the last test, below `what`.
    public var detail: String

    /// Nil: the VPN is off, or there is no state.
    public init?(_ state: DaemonState?) {
        guard let state, state.phase != .off else { return nil }
        isBroken = state.lock == .broken
        switch state.lock {
        case .ok: (symbol, text, detail) = ("lock.fill", "Leak lock on", "The last test passed.")
        case .off: (symbol, text, detail) = ("lock.badge.clock", "Leak lock not tested yet", "There is no test result yet.")
        case .broken:
            (symbol, detail) = ("lock.open.trianglebadge.exclamationmark", Self.failed)
            // Before the tunnel is up, there is maybe no route (SE-10).
            text = state.phase == .connected ? Self.routing : "Leak lock does not work"
        }
        if state.oldFlows { detail += " Connections from before the connect can still be outside the VPN until they end." }
    }
}

/// The local network and strict mode (UI 4.2, 8.4, 8.5). Only a lock that works blocks something (SE-7).
public nonisolated extension DaemonState {
    /// The second line of "This Mac" in the route. While the Mac is not `online`, it is red.
    var macNote: String? { online ? isLanClosed && lock == .ok ? "Local network blocked" : nil : Texts.noInternet }

    /// Below "Allow local network access", in place of its normal text.
    var lanNote: String? {
        if isLanClosed && lock == .broken { return "The leak lock does not work, so the local network is not blocked." }
        return settings.strict ? "Strict Leak Prevention turns this off." : nil
    }

    /// Below the switch of strict mode. Its first sentence is not true while the lock does not work (AP-19).
    var strictNote: String {
        settings.strict && lock == .broken ? "\(LockText.strictFailed) \(Texts.strictDetail)" : Texts.strictDetail
    }

    /// The detailed log has the places and the addresses of the user who logged in. The daemon gives it only to this user, and only
    /// this user changes its setting (DESIGN §5.11). Without a login, each user can.
    var canUseDetails: Bool { account?.loggedIn != true || account?.mine == true }

    /// The user wants the local network blocked.
    internal var isLanClosed: Bool { settings.strict || !settings.lan }
}
