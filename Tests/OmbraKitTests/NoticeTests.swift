import Foundation
import Testing
@testable import OmbraKit

/// UI 4.3 and 4.4: which notice shows, its text and its buttons.
@Suite nonisolated struct NoticeTests {
    /// A row of UI 4.4.
    struct Row: Sendable, CustomTestStringConvertible {
        let name: String
        let moment: Moment
        let text: String
        let fixes: [Fix]
        var testDescription: String { name }

        init(_ name: String, _ moment: Moment, _ text: String, _ fixes: [Fix]) {
            (self.name, self.moment, self.text, self.fixes) = (name, moment, text, fixes)
        }
    }

    /// A problem while the VPN connects. The errors last for 5 s.
    static func connecting(_ problem: Code, isSlow: Bool = false, _ change: (inout DaemonState) -> Void = { _ in }) -> Moment {
        var moment = Moment(.connecting) {
            $0.problem = problem
            change(&$0)
        }
        (moment.isOldProblem, moment.isSlow) = (true, isSlow)
        return moment
    }

    /// `connect` gave this error, and the VPN stays off.
    static func refused(_ code: Code) -> Moment {
        var moment = Moment(.off)
        moment.error = code
        return moment
    }

    static func changed(_ moment: Moment, _ change: (inout Moment) -> Void) -> Moment {
        var moment = moment
        change(&moment)
        return moment
    }

    static let noSlots = """
        You cannot have more than five active devices. Disconnect a device, or delete a WireGuard configuration.
        """
    static let tooOld = "This version of Ombra is too old for the Obscura servers. "
    static let noNames = """
        Ombra could not set the DNS of this Mac, and no working leak lock is proven. Your network can see the names that you look \
        up. Ombra tries again.
        """
    static let relay = "Cannot reach any relay. This network may block QUIC (UDP), or it may have a sign-in page."
    static let limitedRelay = """
        Ombra cannot reach an entry relay that your hosting provider rules allow. This network may block the connection, or it \
        may have a sign-in page.
        """
    static let setup = "Ombra could not set up the tunnel on this Mac. It tries again."
    static let dns = "The tunnel works, but Ombra could not set the DNS of this Mac. It tries again."

    static let rows: [Row] = [
        Row("accountExpired", connecting(.accountExpired), "Your account has no time left.", [.account(.payments)]),
        Row("accountExpired of another user", connecting(.accountExpired) { $0.account?.mine = false },
            "Your account has no time left.", [.account(nil)]),
        Row("invalidAccount", connecting(.invalidAccount),
            "Obscura does not accept this account number. Log out and enter it again.", [.account(nil)]),
        Row("noSlotsLeft", connecting(.noSlotsLeft), noSlots, [.account(.configurations)]),
        Row("noSlotsLeft of another user", connecting(.noSlotsLeft) { $0.account?.mine = false }, noSlots, [.account(nil)]),
        // Internet traffic waits, so the text names the disconnect (XP-2).
        Row("tooOld", connecting(.tooOld),
            tooOld + "Copy the command, disconnect, then run it in Terminal: brew upgrade ombra", [.copy("brew upgrade ombra")]),
        Row("tooOld from a package", changed(connecting(.tooOld)) { $0.hasHomebrew = false },
            tooOld + "Disconnect, then install the newest package in the same way as the first time.", [.open(.releases)]),
        Row("unknownExit", connecting(.unknownExit), "The location that you chose is not in the server list now.",
            [.connect(.any)]),
        Row("unknownExit, off", refused(.unknownExit), "The location that you chose is not in the server list now.",
            [.connect(.any), .dismiss]),
        Row("noAllowedServer, another place fits", changed(connecting(.noAllowedServer)) { $0.hasAllowedRoute = true },
            "No server at the location that you chose fits your hosting provider rules.", [.allowedLocation]),
        Row("noAllowedServer", connecting(.noAllowedServer), "Ombra got no server that your hosting provider rules allow.",
            [.settings(.hosting)]),
        Row("udpBlocked", connecting(.udpBlocked), "UDP seems blocked on this network.", [.set(Change(transport: .stealth))]),
        Row("otherVpn, off", refused(.otherVpn), "Another VPN is on. Turn it off first, also its connect on demand switch.",
            [.vpnSettings, .dismiss]),
        Row("otherVpn, wanted", connecting(.otherVpn), """
            Another VPN took over the connection. Turn it off, also its connect on demand switch. Ombra then continues by itself.
            """, [.vpnSettings]),
        Row("otherVpn, connected", Moment(.connected) { $0.problem = .otherVpn }, """
            Another VPN took over the connection. Turn it off, also its connect on demand switch. Ombra then continues by itself.
            """, [.vpnSettings]),
        Row("lockFailed, off", refused(.lockFailed),
            "Strict mode is on, and the leak lock does not work. So Ombra did not connect.",
            [.settings(.leakPrevention), .dismiss]),
        Row("lockFailed, wanted", connecting(.lockFailed),
            "The leak lock blocks the VPN itself. Turn strict mode off, or save diagnostics.",
            [.settings(.leakPrevention), .saveDiagnostics]),
        Row("noRelay, a relay was chosen", connecting(.noRelay) { $0.settings.entry = .one("relay-1") },
            "Cannot reach the entry relay that you chose.", [.set(Change(entry: .any))]),
        Row("noRelay, TCP/TLS", connecting(.noRelay) { $0.settings.transport = .tcpTls },
            "Cannot reach any relay over TCP/TLS. This network may block VPN traffic, or it may have a sign-in page.",
            [.disconnectToSignIn]),
        Row("noRelay, a relay was chosen, with a hosting rule",
            changed(connecting(.noRelay) { $0.settings.entry = .one("relay-1") }) { $0.isEntryLimited = true },
            "Cannot reach the entry relay that you chose.", [.set(Change(entry: .any))]),
        Row("noRelay with a hosting rule", changed(connecting(.noRelay)) { $0.isEntryLimited = true }, limitedRelay,
            [.set(Change(transport: .tcpTls)), .disconnectToSignIn]),
        Row("noRelay with a hosting rule, TCP/TLS",
            changed(connecting(.noRelay) { $0.settings.transport = .tcpTls }) { $0.isEntryLimited = true }, limitedRelay,
            [.settings(.hosting), .disconnectToSignIn]),
        Row("noRelay", connecting(.noRelay), relay, [.set(Change(transport: .tcpTls)), .disconnectToSignIn]),
        Row("noRelay, Speed", connecting(.noRelay) { $0.settings.transport = .speed }, relay,
            [.set(Change(transport: .tcpTls)), .disconnectToSignIn]),
        Row("noInternet, off", refused(.noInternet),
            "This Mac has no internet connection. Connect again when the network is back.", [.dismiss]),
        Row("apiUnreachable", connecting(.apiUnreachable),
            "Cannot reach the Obscura API. You may be offline, or this network blocks it.", []),
        Row("apiUnreachable after 10 s", connecting(.apiUnreachable, isSlow: true),
            "Cannot reach the Obscura API. You may be offline, or this network blocks it.", [.disconnectToSignIn]),
        Row("apiError", connecting(.apiError), "The Obscura API answered with an error. Ombra tries again.", []),
        Row("rateLimited", connecting(.rateLimited), "Too many requests to the Obscura API. Ombra tries again in a moment.", []),
        Row("setupFailed", connecting(.setupFailed), setup, [.tryAgain, .saveDiagnostics]),
        Row("dnsFailed", changed(Moment(.connected) { $0.problem = .dnsFailed }) { $0.isOldProblem = true }, dns,
            [.tryAgain, .saveDiagnostics]),
        Row("dnsFailed without a result", Moment(.connected) { ($0.problem, $0.lock) = (.dnsFailed, .off) }, noNames,
            [.tryAgain, .saveDiagnostics]),
        Row("dnsFailed with a broken lock", Moment(.connected) { ($0.problem, $0.lock) = (.dnsFailed, .broken) }, noNames,
            [.tryAgain, .saveDiagnostics]),
        Row("saveFailed", refused(.saveFailed), "Ombra could not write to the disk. Free some space, then try again.", [.dismiss]),
        Row("other, one server", connecting(.other) { $0.target = .one("exit-1") },
            "The connection failed. The exit server that you chose may be down. Ombra tries again.",
            [.anotherServer, .connect(.any)]),
        Row("other, the only server of its city", connecting(.other) { $0.target = .one("exit-3") },
            "The connection failed. The exit server that you chose may be down. Ombra tries again.", [.connect(.any)]),
        Row("other, a city", connecting(.other),
            "The connection failed. Ombra tries again. If this goes on, choose a different location.", [.connect(.any)]),
        Row("other, a country", connecting(.other) { $0.target = .country("se") },
            "The connection failed. Ombra tries again. If this goes on, choose a different location.", [.connect(.any)]),
        Row("other, Quick Connect", connecting(.other) { $0.target = .any },
            "The connection failed. Ombra tries again. If this goes on, save diagnostics in Help.", [.saveDiagnostics]),
        // Nothing tries again.
        Row("other, off", refused(.other), "Something went wrong. Try again.", [.saveDiagnostics, .dismiss]),
    ]

    @Test(arguments: rows) func eachCodeHasItsTextAndItsButtons(row: Row) throws {
        let notice = try #require(row.moment.notice)
        #expect(notice.text == row.text && notice.fixes == row.fixes && notice.isProblem && notice.marksIcon && notice.isInMenu)
    }

    /// The column "Shows", for the codes that a state can have.
    @Test(arguments: Code.allCases) func aProblemThatARetryCanFixWaitsForFiveSeconds(code: Code) {
        let isLate = Self.connecting(code).notice?.kind == .problem(code)
        let isAtOnce = Self.changed(Self.connecting(code)) { $0.isOldProblem = false }.notice?.kind == .problem(code)
        switch code {
        case .serviceFault, .unlockFailed, .notLoggedIn, .noInternet: #expect(!isLate && !isAtOnce, "It has a page or a headline.")
        case .accountExpired, .invalidAccount, .noSlotsLeft, .tooOld, .unknownExit, .noAllowedServer, .udpBlocked, .otherVpn,
             .lockFailed, .saveFailed: #expect(isLate && isAtOnce)
        default: #expect(isLate && !isAtOnce)
        }
    }

    @Test func theFirstNoticeThatIsTrueWins() {
        // Each step takes the first condition away.
        var moment = Moment(.connecting) {
            ($0.problem, $0.lock, $0.oldFlows, $0.settings.strict) = (.udpBlocked, .broken, true, true)
        }
        (moment.isStuck, moment.isSlow, moment.isSigningIn, moment.isDonating) = (true, true, true, true)
        #expect(moment.notice?.kind == .stuck)
        #expect(moment.notice?.text == "The service does not answer. Help has the ways out if this Mac has no internet.")
        #expect(moment.notice?.fixes == [.help] && moment.notice?.marksIcon == true)
        moment.isStuck = false
        #expect(moment.notice?.kind == .problem(.udpBlocked))
        moment.error = .otherVpn
        #expect(moment.notice?.kind == .problem(.otherVpn))
        moment.error = nil
        moment.state?.problem = nil
        #expect(moment.notice?.kind == .signIn && moment.notice?.isProblem == false && moment.notice?.marksIcon == true)
        #expect(moment.notice?.text
            == "No answer yet. If this network has a sign-in page, disconnect, sign in, then connect again.")
        #expect(moment.notice?.fixes == [.disconnectToSignIn])
        moment.isSlow = false
        #expect(moment.notice?.kind == .lock && moment.notice?.marksIcon == true && moment.notice?.isInMenu == false)
        moment.state?.phase = .connected
        moment.state?.lock = .ok
        #expect(moment.notice?.kind == .oldFlows && moment.notice?.marksIcon == false && moment.notice?.isInMenu == false)
        #expect(moment.notice?.text == "Apps that were open can still use your real address. Restart these apps.")
        #expect(moment.notice?.fixes == [.dismiss] && moment.notice?.isProblem == false)
        moment.state?.settings.strict = false
        #expect(moment.notice?.kind == .donate && moment.notice?.marksIcon == false && moment.notice?.isInMenu == false)
        #expect(moment.notice?.text == """
            Enjoying Ombra? Buy the dev a beer or send a few sats. Sats buy AI tokens for security reviews. Beer buys a happy dev.
            """)
        #expect(moment.notice?.fixes == [.donate, .donateLater] && moment.notice?.isProblem == false)
        moment.isDonating = false
        #expect(moment.notice == nil)
        moment.state = nil
        #expect(moment.notice == nil)
    }

    /// The lock must be open before the user can sign in.
    @Test func theNextStepOfASignInComesOnlyWhenTheVPNIsOff() {
        func notice(_ phase: DaemonState.Phase, _ problem: Code? = nil) -> Notice? {
            Self.changed(Moment(phase) { $0.problem = problem }) { $0.isSigningIn = true }.notice
        }
        #expect(notice(.off)?.kind == .signInNow && notice(.off)?.isProblem == false && notice(.off)?.fixes == [])
        #expect(notice(.off)?.isInMenu == true && notice(.off)?.marksIcon == false)
        #expect(notice(.off)?.text == """
            Sign in to the network now, then connect again. If no sign-in window opens, open captive.apple.com in your browser.
            """)
        #expect(notice(.connecting) == nil && notice(.off, .unlockFailed) == nil)
    }

    /// Notice 5. The local network is open with strict mode or `lan` off, and only then the text says so (SE-7).
    @Test func theNoticeOfABrokenLockSaysAllThatIsOpen() {
        let failed = """
            The leak lock does not work. This network, or a program that binds to Wi-Fi, can take traffic out of the VPN. Ombra \
            tries again.
            """
        let (strictText, lanText) = ("Strict mode does not hold now. ", " The local network is not blocked.")
        let names = " Your network can see the names that you look up."
        for (strict, lan, mode, text) in [
            (false, true, DaemonState.DNS.Mode.obscura, failed), (false, false, .obscura, failed + lanText),
            (true, true, .obscura, strictText + failed + lanText), (true, false, .custom, strictText + failed + lanText),
            (false, true, .system, failed + names), (true, true, .system, strictText + failed + lanText + names),
        ] {
            for phase in [DaemonState.Phase.connecting, .connected] {
                let notice = Moment(phase) {
                    ($0.lock, $0.settings.strict, $0.settings.lan, $0.settings.dns.mode) = (.broken, strict, lan, mode)
                }.notice
                #expect(notice?.kind == .lock && notice?.text == text && notice?.isProblem == true)
                // In strict mode the user asked for the block (XP-14).
                #expect(notice?.fixes == (strict ? [.lockSettings] : [.lockSettings, .dismiss]))
            }
        }
    }

    @Test func noNoticeHasMoreThanTwoButtonsOrAnEmptyText() {
        #expect(Moment.all { moment, _ in moment.notice.map { $0.fixes.count > 2 || $0.text.isEmpty } == true } == [])
    }

    @Test(arguments: [
        (Fix.connect(.any), "Quick Connect"), (.set(Change(transport: .stealth)), "Switch to Stealth"),
        (.set(Change(transport: .tcpTls)), "Use TCP/TLS"), (.set(Change(entry: .any)), "Use Fastest Relay"),
        (.anotherServer, "Another Server"), (.tryAgain, "Try Again"), (.disconnectToSignIn, "Disconnect to Sign In"),
        (.account(.payments), "Manage Payments"), (.account(.configurations), "Manage Configurations"),
        (.account(nil), "Open Account"), (.settings(.leakPrevention), "Open Settings"),
        (.settings(.hosting), "Hosting Providers…"), (.allowedLocation, "Use an Allowed Location"),
        (.lockSettings, "Leak Prevention Settings…"), (.help, "Open Help"), (.vpnSettings, "Open VPN Settings"),
        (.saveDiagnostics, "Save Diagnostics…"), (.copy("brew upgrade ombra"), "Copy"), (.open(.releases), "Open Releases"),
        (.dismiss, "Dismiss"), (.donate, "Donate"), (.donateLater, "Remind Me in 3 Months"),
    ])
    func eachButtonHasItsLabel(fix: Fix, label: String) {
        #expect(fix.label == label && fix.menuLabel == (label == "Copy" ? "Copy Command" : label))
    }

    /// UI 11.6, "req…".
    @Test func eachErrorOfARequestHasAText() {
        let texts: [Code: String] = [
            .apiUnreachable: "Cannot reach the Obscura API. Check your connection and try again.",
            .rateLimited: "Too many attempts. Wait a moment and try again.",
            .signupLimit: "Sign up limit exceeded. Please try again in a few hours.",
            .apiError: "The Obscura API answered with an error. Try again.",
            .invalidAccount: "Obscura does not accept this account number.", .tooOld: "This version of Ombra is too old. {update}",
            .saveFailed: "Ombra could not save the account on this Mac.", .timeout: "The request took too long. Try again.",
        ]
        for code in Code.allCases {
            #expect(code.requestText(update: "{update}") == texts[code] ?? "Something went wrong. Try again.", "\(code)")
        }
        #expect(Code.invalidValue.text(update: "") == "This value is not permitted.")
    }
}
