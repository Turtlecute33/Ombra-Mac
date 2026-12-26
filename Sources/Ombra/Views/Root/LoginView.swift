import OmbraKit
import SwiftUI

/// Log in, or make an account (UI G4): one column in the middle of the window.
struct LoginView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        VStack(spacing: 0) {
            // The section Account and its error are gone after the log out (AN-3).
            if app.hasFailedLogout {
                PageBar(text: Texts.logOutAgain) {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(Color.ombraRed).accessibilityHidden(true)
                } buttons: {
                    ActionButton(title: Texts.logOut, help: Texts.Help.logOut) { Task { _ = await app.logout() } }
                        .disabled(app.pending == .logout)
                }
            }
            ScrollView {
                VStack(spacing: 24) {
                    VStack(spacing: 6) {
                        Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 84, height: 84)
                            .accessibilityHidden(true)
                        Text(verbatim: Texts.appName).font(.largeTitle.weight(.semibold)).accessibilityAddTraits(.isHeader)
                        Text(Texts.tagline).font(.title3).foregroundStyle(Color.ombraQuiet)
                    }
                    LoginForm()
                    Note(text: Texts.independent).font(.caption)
                }
                .multilineTextAlignment(.center)
                .frame(width: 400)
                .padding(.vertical, 28)
                .frame(maxWidth: .infinity)
            }
            .defaultScrollAnchor(.center, for: .alignment)
            .scrollBounceBehavior(.basedOnSize)
        }
    }
}

private struct LoginForm: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    @ViewState private var number = ""
    @ViewState private var hasReferral = true
    @ViewState private var isTrial = false
    /// `login` or `createAccount`. Both take up to 65 s, and only one can run.
    @ViewState private var running: Command?
    @ViewState private var failure: (command: Command, text: String)?
    @FocusState private var hasFocus: Bool

    var body: some View {
        let problem = Checks.number(number)
        VStack(spacing: 20) {
            VStack(spacing: 8) {
                NumberField(number: $number)
                    .focused($hasFocus)
                    .onSubmit(logIn)
                    .help(Texts.Help.number)
                if let problem, !number.isEmpty {
                    // The user still types a short one.
                    Text(verbatim: problem.text)
                        .font(.callout)
                        .foregroundStyle(problem == .tooShort ? Color.ombraQuiet : .ombraRed)
                }
                action(.login, label: Texts.logIn, help: Texts.Help.logIn, logIn)
                    .disabled(problem != nil || running != nil)
            }
            HStack(spacing: 10) {
                VStack { Divider() }
                Text(Texts.newHere).font(.callout).foregroundStyle(Color.ombraQuiet).fixedSize()
                VStack { Divider() }
            }
            VStack(spacing: 8) {
                action(.createAccount, label: isTrial ? Texts.startTrial : Texts.create, help: Texts.Help.create) {
                    start(.createAccount) { await app.createAccount(referral: hasReferral) }
                }
                .disabled(running != nil)
                Toggle(Texts.referral, isOn: $hasReferral)
                    .toggleStyle(.checkbox)
                    .tint(.ombraCheck)
                    .help(Texts.Help.referral)
                Note(text: Texts.referralDetail).font(.caption)
                Text(Self.legal)
                    .font(.caption)
                    .foregroundStyle(Color.ombraQuiet)
                    .environment(\.openURL, OpenURLAction { _ in
                        navigator.open(.terms)
                        return .handled
                    })
            }
            DiagnosticsButton(title: Texts.loginTrouble)
                .buttonStyle(.link)
                .foregroundStyle(Color.ombraQuiet)
                .font(.callout)
        }
        .onAppear { hasFocus = true }
        .task { isTrial = await app.isTrialAvailable() }
        // The window closed or the login worked. The number must not stay in the memory of the app.
        .onDisappear { number = "" }
    }

    /// `Navigator` opens the link.
    private static var legal: AttributedString {
        var text = AttributedString(Texts.legal)
        if let range = text.range(of: Texts.terms) { text[range].link = WebPage.terms.url }
        return text
    }

    /// The button has the width of the field. Its spinner is on it, so that nothing moves.
    private func action(_ command: Command, label: String, help: String, _ action: @escaping () -> Void) -> some View {
        VStack(spacing: 6) {
            ActionButton(title: label, isProminent: command == .login, help: help, action: action)
                .buttonSizing(.flexible)
                .controlSize(.extraLarge)
                .keyboardShortcut(command == .login ? .defaultAction : nil)
                .overlay(alignment: .trailing) {
                    if running == command {
                        ProgressView().controlSize(.small).padding(.trailing, 10).accessibilityLabel(Texts.Help.waiting)
                    }
                }
            if let failure, failure.command == command { ErrorNote(text: failure.text) }
        }
    }

    private func logIn() {
        guard Checks.number(number) == nil else { return }
        start(.login) {
            let error = await app.login(number)
            // After all other errors the user can try again.
            if error == nil || error == .invalidAccount { number = "" }
            return error
        }
    }

    private func start(_ command: Command, _ request: @escaping () async -> Code?) {
        guard running == nil else { return }
        (running, failure) = (command, nil)
        Task {
            if let error = await request() { failure = (command, error.requestText(update: app.update)) }
            running = nil
        }
    }
}

/// It shows the digits in groups of four, and drops all else.
private struct NumberField: View {
    @Binding var number: String
    @ViewState private var selection: TextSelection?

    var body: some View {
        TextField(Texts.loginField, text: $number, selection: $selection, prompt: Text(Texts.numberForm))
            .labelsHidden()
            .textFieldStyle(.roundedBorder)
            .controlSize(.extraLarge)
            .font(.title3)
            .multilineTextAlignment(.center)
            .monospaced()
            .autocorrectionDisabled()
            .onChange(of: number) { _, new in
                let grouped = Checks.grouped(new)
                guard grouped != new else { return }
                // The cursor stays behind its digit. Without this it goes to the end, and nobody can correct a digit.
                if case .selection(let range) = selection?.indices, range.upperBound <= new.endIndex {
                    let digits = Checks.grouped(String(new[..<range.upperBound]))
                    selection = TextSelection(insertionPoint: grouped.index(grouped.startIndex, offsetBy: digits.count))
                }
                number = grouped
            }
    }
}
