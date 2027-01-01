import Foundation

/// The one box below the header of Connection (UI 4.3). The status menu shows the same text and the same buttons.
public nonisolated struct Notice: Equatable, Sendable {
    public nonisolated enum Kind: Equatable, Sendable {
        /// `connect` or `disconnect` has no answer for 15 s.
        case stuck
        /// A problem, or the error of the last `connect`.
        case problem(Code)
        /// The network can have a sign-in page.
        case signIn
        /// After `disconnectToSignIn`.
        case signInNow
        case lock, oldFlows, donate
    }

    public var kind: Kind
    public var text: String
    /// Red and a triangle. Else it is a hint.
    public var isProblem: Bool
    /// At most two. The first one has Shift-Command-Return.
    public var fixes: [Fix]

    private init(_ kind: Kind, _ text: String, isProblem: Bool = true, _ fixes: [Fix] = []) {
        (self.kind, self.text, self.isProblem, self.fixes) = (kind, text, isProblem, fixes)
    }

    /// The first one that is true, or nil. `error`: of the last `connect`. `isOldProblem`: errors for 5 s. `isStuck`: no
    /// answer for 15 s. `isSlow`: in `connecting` for 10 s. `isSigningIn`: after `disconnectToSignIn`. `hasAllowedRoute`:
    /// other places fit the hosting rules. `isEntryLimited`: the rules refuse some relays of the chosen entry. `update`:
    /// `ServiceText.update`.
    init?(state: DaemonState?, error: Code?, isOldProblem: Bool, isStuck: Bool, isSlow: Bool, isSigningIn: Bool, isDonating: Bool,
          nextServer: @autoclosure () -> Server?, hasAllowedRoute: @autoclosure () -> Bool,
          isEntryLimited: @autoclosure () -> Bool, update: String, hasHomebrew: Bool) {
        guard let state else { return nil }
        let isOff = state.phase == .off
        // These have a page, the headline or the main button.
        let hidden: [Code] = [.serviceFault, .unlockFailed, .notLoggedIn] + (isOff ? [] : [.noInternet])
        // The network can read the names now, so this one does not wait (SE-3).
        let areNamesOpen = state.problem == .dnsFailed && state.lock != .ok
        let code = error ?? state.problem.flatMap { $0.isFinal || areNamesOpen || isOldProblem ? $0 : nil }
        if isStuck {
            self.init(.stuck, "The service does not answer. Help has the ways out if this Mac has no internet.", [.help])
        } else if let code, !hidden.contains(code) {
            // Only these errors need a search of the lists. The text and its fix use the same result.
            let hasAllowedRoute = code == .noAllowedServer && hasAllowedRoute()
            let isEntryLimited = code == .noRelay && state.settings.entry == .any && isEntryLimited()
            let fixes = code.fixes(state, isSlow: isSlow, nextServer: nextServer, hasAllowedRoute: hasAllowedRoute,
                                   isEntryLimited: isEntryLimited, hasHomebrew: hasHomebrew)
            let text = code.text(state, hasAllowedRoute: hasAllowedRoute, isEntryLimited: isEntryLimited, update: update)
            // The error of a refused change of the place stays while the old tunnel works, so the user can close it too.
            let canDismiss = isOff || (error != nil && state.phase == .connected)
            self.init(.problem(code), text, fixes + (canDismiss && fixes.count < 2 ? [.dismiss] : []))
        } else if isSlow {
            self.init(.signIn, "No answer yet. If this network has a sign-in page, disconnect, sign in, then connect again.",
                      isProblem: false, [.disconnectToSignIn])
        } else if isSigningIn && isOff && state.problem == nil {
            self.init(.signInNow, """
                Sign in to the network now, then connect again. If no sign-in window opens, open captive.apple.com in your \
                browser.
                """, isProblem: false)
        } else if state.lock == .broken && !isOff {
            let parts = [state.settings.strict ? LockText.strictFailed : nil, LockText.failed,
                         state.isLanClosed ? "The local network is not blocked." : nil,
                         state.settings.dns.mode == .system ? "Your network can see the names that you look up." : nil]
            self.init(.lock, parts.compactMap(\.self).joined(separator: " "),
                      [.lockSettings] + (state.settings.strict ? [] : [.dismiss]))
        } else if state.settings.strict && state.phase == .connected && state.oldFlows {
            self.init(.oldFlows, "Apps that were open can still use your real address. Restart these apps.", isProblem: false,
                      [.dismiss])
        } else if isDonating {
            self.init(.donate, """
                Enjoying Ombra? Buy the dev a beer or send a few sats. Sats buy AI tokens for security reviews. Beer buys a happy \
                dev.
                """, isProblem: false, [.donate, .donateLater])
        } else {
            return nil
        }
    }

    /// The icon gets its dot (UI 5.1).
    var marksIcon: Bool {
        switch kind {
        case .stuck, .problem, .signIn, .lock: true
        case .signInNow, .oldFlows, .donate: false
        }
    }

    /// The status menu shows it too. For the others it has the lock line, or it says nothing (UI 5.2).
    var isInMenu: Bool {
        switch kind {
        case .stuck, .problem, .signIn, .signInNow: true
        case .lock, .oldFlows, .donate: false
        }
    }
}

/// What a button of a notice does. It is a value, so that the page, the status menu and the main menu use the same code. Only
/// `Navigator.perform` does it (BP-11).
public nonisolated enum Fix: Equatable, Sendable {
    case connect(Place), set(Change), anotherServer, tryAgain, disconnectToSignIn
    /// The nearest places that fit the hosting rules.
    case allowedLocation
    /// Nil opens the section only.
    case account(Navigator.AccountAction?)
    case settings(Navigator.SettingsPart)
    /// `settings(.leakPrevention)` with the label of the lock.
    case lockSettings
    case help, vpnSettings, saveDiagnostics
    /// A command for Terminal.
    case copy(String)
    case open(WebPage)
    case dismiss, donate, donateLater

    public var label: String {
        switch self {
        case .connect(.any): Texts.quickConnect
        case .connect: Texts.connect
        case .set(let change):
            switch change.transport {
            case .stealth: "Switch to Stealth"
            case .speed, .tcpTls: "Use \(change.transport?.name ?? "")"
            case nil: "Use Fastest Relay"
            }
        case .anotherServer: Texts.anotherServer
        case .allowedLocation: "Use an Allowed Location"
        case .tryAgain: Texts.tryAgain
        case .disconnectToSignIn: "Disconnect to Sign In"
        case .account(.payments): Texts.managePayments
        case .account(.configurations): Texts.manageConfigurations
        case .account(nil): "Open Account"
        case .settings(.hosting): "\(Texts.hosting)…"
        case .settings: "Open Settings"
        case .lockSettings: Texts.leakPreventionSettings
        case .help: "Open Help"
        case .vpnSettings: "Open VPN Settings"
        case .saveDiagnostics: Texts.saveDiagnostics
        case .copy: Texts.copy
        case .open(.releases): "Open Releases"
        case .open: "Open"
        case .dismiss: "Dismiss"
        case .donate: "Donate"
        case .donateLater: "Remind Me in 3 Months"
        }
    }

    /// In the status menu and the main menu, a label is not next to its text.
    public var menuLabel: String {
        if case .copy = self { "Copy Command" } else { label }
    }

    /// It ends in the window. `Navigator.perform` opens the window by itself.
    public var needsWindow: Bool {
        switch self {
        case .account, .settings, .lockSettings, .help: true
        default: false
        }
    }
}

public nonisolated extension Code {
    /// The text below a control of Settings. A notice has more words for some codes. `update`: `AppModel.update`.
    func text(update: String) -> String {
        switch self {
        case .serviceFault: "The Ombra service has a fault."
        case .unlockFailed: "The lock did not open. Press Disconnect again, or restart this Mac."
        case .lockFailed: "Strict mode is on, and the leak lock does not work. So Ombra did not connect."
        case .otherVpn: "Another VPN is on. Turn it off first, also its connect on demand switch."
        case .setupFailed: "Ombra could not set up the tunnel on this Mac. It tries again."
        case .notLoggedIn: "Log in, or disconnect"
        case .invalidAccount: "Obscura does not accept this account number. Log out and enter it again."
        case .accountExpired: "Your account has no time left."
        case .noSlotsLeft: """
            You cannot have more than five active devices. Disconnect a device, or delete a WireGuard configuration.
            """
        case .tooOld: "This version of Ombra is too old for the Obscura servers. \(update)"
        case .unknownExit: "The location that you chose is not in the server list now."
        case .noAllowedServer: "Ombra got no server that your hosting provider rules allow."
        case .udpBlocked: "UDP seems blocked on this network."
        case .noInternet: "This Mac has no internet connection. Connect again when the network is back."
        case .noRelay: "Cannot reach any relay. This network may block QUIC (UDP), or it may have a sign-in page."
        case .apiUnreachable: "Cannot reach the Obscura API. You may be offline, or this network blocks it."
        case .apiError: "The Obscura API answered with an error. Ombra tries again."
        case .rateLimited: "Too many requests to the Obscura API. Ombra tries again in a moment."
        case .dnsFailed: "The tunnel works, but Ombra could not set the DNS of this Mac. It tries again."
        case .invalidValue: "This value is not permitted."
        case .saveFailed: "Ombra could not write to the disk. Free some space, then try again."
        case .signupLimit, .timeout, .other: requestText(update: update)
        }
    }

    /// The text for `login`, `createAccount`, `refresh`, `logout` and `deleteAccount` (UI 11.6, "req…").
    func requestText(update: String) -> String {
        switch self {
        case .apiUnreachable: "Cannot reach the Obscura API. Check your connection and try again."
        case .rateLimited: "Too many attempts. Wait a moment and try again."
        case .signupLimit: "Sign up limit exceeded. Please try again in a few hours."
        case .apiError: "The Obscura API answered with an error. Try again."
        case .invalidAccount: "Obscura does not accept this account number."
        case .tooOld: "This version of Ombra is too old. \(update)"
        case .saveFailed: "Ombra could not save the account on this Mac."
        case .timeout: "The request took too long. Try again."
        default: "Something went wrong. Try again."
        }
    }
}

nonisolated extension Code {
    /// "At once" in UI 4.4: a retry cannot fix it.
    var isFinal: Bool {
        switch self {
        case .accountExpired, .invalidAccount, .notLoggedIn, .noSlotsLeft, .tooOld, .unknownExit, .noAllowedServer, .udpBlocked,
             .otherVpn, .lockFailed, .saveFailed: true
        default: false
        }
    }

    /// The column "Text" of UI 4.4.
    func text(_ state: DaemonState, hasAllowedRoute: Bool, isEntryLimited: Bool, update: String) -> String {
        let isOff = state.phase == .off
        return switch self {
        case .otherVpn where !isOff: """
            Another VPN took over the connection. Turn it off, also its connect on demand switch. Ombra then continues by itself.
            """
        case .lockFailed where !isOff:
            "The leak lock blocks the VPN itself. Turn strict mode off, or save diagnostics."
        case .noAllowedServer where hasAllowedRoute:
            "No server at the location that you chose fits your hosting provider rules."
        case .noRelay where state.settings.entry != .any:
            "Cannot reach the entry relay that you chose."
        case .noRelay where isEntryLimited: """
            Ombra cannot reach an entry relay that your hosting provider rules allow. This network may block the connection, or \
            it may have a sign-in page.
            """
        case .noRelay where state.settings.transport == .tcpTls: """
            Cannot reach any relay over TCP/TLS. This network may block VPN traffic, or it may have a sign-in page.
            """
        case .dnsFailed where state.lock != .ok: """
            Ombra could not set the DNS of this Mac, and no working leak lock is proven. Your network can see the names that you \
            look up. Ombra tries again.
            """
        // Without the wish, Ombra does not try again.
        case .other where isOff: requestText(update: update)
        case .other: switch state.target {
            case .one: "The connection failed. The exit server that you chose may be down. Ombra tries again."
            case .city, .country: "The connection failed. Ombra tries again. If this goes on, choose a different location."
            case .any, nil: "The connection failed. Ombra tries again. If this goes on, save diagnostics in Help."
            }
        default: text(update: update)
        }
    }

    /// The column "Button" of UI 4.4. `isSlow`: in `connecting` for 10 s.
    func fixes(_ state: DaemonState, isSlow: Bool, nextServer: () -> Server?, hasAllowedRoute: Bool, isEntryLimited: Bool,
               hasHomebrew: Bool) -> [Fix] {
        let isMine = state.account?.mine == true
        switch self {
        case .accountExpired: return [.account(isMine ? .payments : nil)]
        case .noSlotsLeft: return [.account(isMine ? .configurations : nil)]
        case .invalidAccount: return [.account(nil)]
        case .tooOld: return [hasHomebrew ? .copy(ServiceText.updateCommand) : .open(.releases)]
        case .unknownExit: return [.connect(.any)]
        case .noAllowedServer: return [hasAllowedRoute ? .allowedLocation : .settings(.hosting)]
        case .udpBlocked: return [.set(Change(transport: .stealth))]
        case .otherVpn: return [.vpnSettings]
        case .lockFailed: return [.settings(.leakPrevention)] + (state.phase == .off ? [] : [.saveDiagnostics])
        case .noRelay:
            if state.settings.entry != .any { return [.set(Change(entry: .any))] }
            return (state.settings.transport != .tcpTls ? [.set(Change(transport: .tcpTls))]
                : isEntryLimited ? [.settings(.hosting)] : []) + [.disconnectToSignIn]
        case .apiUnreachable: return isSlow ? [.disconnectToSignIn] : []
        case .setupFailed, .dnsFailed: return [.tryAgain, .saveDiagnostics]
        case .other:
            switch state.target {
            case .one: return (nextServer() == nil ? [] : [.anotherServer]) + [.connect(.any)]
            case .city, .country: return [.connect(.any)]
            case .any, nil: return [.saveDiagnostics]
            }
        default: return []
        }
    }
}
