/// The words of a dialog that belongs to one page. `Navigator.Dialog` has those that can come from more than one place. The other
/// button is "Cancel".
public nonisolated struct Question: Equatable, Sendable {
    public let title: String
    public let text: String?
    public let button: String
    /// Red.
    public let isDestructive: Bool

    private init(_ title: String, _ text: String? = nil, button: String, isDestructive: Bool = false) {
        (self.title, self.text, self.button, self.isDestructive) = (title, text, button, isDestructive)
    }

    /// UI 7.4.
    public static func logOut(_ state: DaemonState) -> Question {
        let result = state.phase == .off ? "Logging out will reset preferences."
            : "You are currently connected to Obscura VPN. Logging out will disconnect you and reset preferences."
        return Question(Texts.logOut, "\(result) Make sure you saved your account number: you need it to log in again.",
                        button: Texts.logOut, isDestructive: true)
    }

    public static func deleteAccount(_ account: DaemonState.Account) -> Question {
        let parts = ["Account deletion is permanent.", account.hasCredit ? "You will lose your existing credit." : nil,
                     account.appleActive ? "You must manually cancel your Apple subscription." : nil,
                     "If you log in again, a new account will be created with the same ID."]
        return Question(Texts.deleteAccount, parts.compactMap(\.self).joined(separator: " "), button: Texts.deleteAccount,
                        isDestructive: true)
    }

    /// Only for a Mac without a password (UI 7.4).
    public static let useNumber = Question("Use your account number now?", button: Texts.continue)

    /// UI G5.
    public static let payment = Question("Please confirm that you have stored your account number somewhere secure",
                                         button: "Continue to payment")
    public static let leaveAccount = Question(
        "Leave this account?", "Ombra logs out of the new account. Without its number, nobody can use it again.", button: "Leave",
        isDestructive: true)

    /// "Quit and Disconnect" without a service (UI 2.3).
    public static let quit = Question("The Ombra service does not answer, so Ombra cannot disconnect.", button: Texts.quit)
}
