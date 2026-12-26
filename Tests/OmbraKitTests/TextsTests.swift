import Testing
@testable import OmbraKit

@Suite nonisolated struct TextsTests {
    /// UI 11.8: "1 city", "1 server" and "1 relay".
    @Test func aTextWithANumberHasAFormForOne() {
        #expect(Texts.cities(1) == "1 city" && Texts.cities(3) == "3 cities" && Texts.servers(1) == "1 server")
        #expect(Texts.servers(7) == "7 servers" && Texts.servers(0) == "0 servers")
        #expect(Texts.relays(1) == "1 relay" && Texts.relays(2) == "2 relays")
        #expect(Texts.relayAddress("198.51.100.7", ports: [443]) == "198.51.100.7, port 443")
        #expect(Texts.relayAddress("198.51.100.7", ports: [443, 50000]) == "198.51.100.7, ports 443, 50000")
    }

    @Test func theProtocolsAndTheDialogsHaveTheirWords() {
        #expect([Transport.stealth, .speed, .tcpTls].map(\.name) == ["Stealth", "Speed", "TCP/TLS"])
        #expect(Navigator.Section.allCases.map(\.title) == ["Connection", "Location", "Account", "Settings", "Help", "About"])
        let explain = Navigator.Dialog.explainServer
        #expect(explain.title == "Change the exit server" && explain.button == "Change Server")
        #expect(explain.text == """
            This button connects you to another server in the same city. Websites and services then see a different IP address. \
            Use it when a service blocks the address of your exit. The new server becomes your last used choice.
            """)
        let open = Navigator.Dialog.disconnectToOpen(.check)
        #expect(open.title == "Ombra must disconnect to open this page" && open.button == "Disconnect and Open" && open.text == nil)
    }

    /// The dialogs of one page: UI 7.4, G5 and 2.3.
    @Test func theQuestionsOfThePagesHaveTheirWords() throws {
        func words(_ question: Question) -> [String?] { [question.title, question.text, question.button] }
        let saved = " Make sure you saved your account number: you need it to log in again."
        for phase in DaemonState.Phase.allCases {
            let question = Question.logOut(try #require(Moment(phase).state))
            #expect(words(question) == ["Log out", (phase == .off ? "Logging out will reset preferences."
                : "You are currently connected to Obscura VPN. Logging out will disconnect you and reset preferences.") + saved,
                "Log out"] && question.isDestructive)
        }
        var account = try #require(Moment(.off).state?.account)
        let end = "If you log in again, a new account will be created with the same ID."
        for (hasCredit, appleActive, text) in [
            (false, false, "Account deletion is permanent. "),
            (true, false, "Account deletion is permanent. You will lose your existing credit. "),
            (true, true, """
                Account deletion is permanent. You will lose your existing credit. You must manually cancel your Apple \
                subscription.\(" ")
                """),
        ] {
            (account.hasCredit, account.appleActive) = (hasCredit, appleActive)
            let question = Question.deleteAccount(account)
            #expect(words(question) == ["Delete Account", text + end, "Delete Account"] && question.isDestructive)
        }
        #expect(words(.payment) == ["Please confirm that you have stored your account number somewhere secure", nil,
                                    "Continue to payment"] && !Question.payment.isDestructive)
        #expect(words(.leaveAccount) == ["Leave this account?", """
            Ombra logs out of the new account. Without its number, nobody can use it again.
            """, "Leave"] && Question.leaveAccount.isDestructive)
        #expect(words(.useNumber) == ["Use your account number now?", nil, "Continue"])
        #expect(words(.quit) == ["The Ombra service does not answer, so Ombra cannot disconnect.", nil, "Quit"])
    }

    /// The ways out are the last help on a Mac without internet, so a wrong letter has no second chance (DESIGN §5.13).
    @Test func theWaysOutHaveTheirCommands() {
        #expect(WaysOut.command == "sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup")
        #expect(WaysOut.flush == "sudo pfctl -a com.apple/000.ombra -F all")
        #expect([WaysOut.title, WaysOut.menu, WaysOut.terminal, WaysOut.gone, WaysOut.settings] == [
            "If this Mac has no internet", "Disconnect in the menu of Ombra.", "In Terminal:", "If this file is gone:",
            "Turn off Ombra in System Settings > General > Login Items, then restart this Mac.",
        ])
    }
}
