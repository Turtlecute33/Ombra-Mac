import OmbraKit
import SwiftUI

/// The number of a new account (UI G5). It comes back after a restart until "Done". It shows the number without a prompt,
/// because the user made the account a moment ago (EX-122).
struct NewAccountView: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    /// Only the picture tool gives another one.
    var clipboard = NumberClipboard.shared
    /// Nil when the window closes.
    @ViewState private var number: String?
    @ViewState private var saved = SavedMark()
    @ViewState private var hasOpenedPayment = false
    /// Goes up with "Try Again", and SwiftUI starts the request again. It cancels this task when the window closes (AN-8).
    @ViewState private var tries = 0
    @ViewState private var isConfirming = false
    @ViewState private var isLeaving = false
    @ViewState private var failure: String?

    var body: some View {
        let account = app.state?.account
        // `active` is also true while nobody knows.
        let isActive = account?.active == true && account?.checked != nil
        ScrollView {
            VStack(spacing: 16) {
                Text(Texts.newTitle).font(.largeTitle.weight(.semibold)).accessibilityAddTraits(.isHeader)
                NumberText(number: number).font(.title)
                Button(Texts.copyNumber, systemImage: "document.on.document", action: copy)
                    .glassButton()
                    // On this page, Command-C has the rules for a secret (SE-8).
                    .keyboardShortcut("c")
                    .disabled(number == nil)
                    .help(Texts.Help.key(Texts.copyNumber, "Command-C"))
                // It keeps its place, so that no button moves.
                Note(text: Texts.copied).opacity(clipboard.hasNumber ? 1 : 0).accessibilityHidden(!clipboard.hasNumber)
                Text(Texts.newSave)
                Toggle(Texts.newSaved, isOn: Binding { saved.isOn } set: { saved.set($0) })
                    .toggleStyle(.checkbox)
                    .tint(.ombraCheck)
                    .help(Texts.Help.saved)
                payment(isActive: isActive)
                if isActive { Text(Texts.newActive).foregroundStyle(Color.ombraGreen) }
                ActionButton(title: Texts.newDone, isProminent: isActive, help: Texts.Help.done) {
                    run(app.endNewAccount)
                }
                .disabled(!saved.isOn)
                if let failure { ErrorNote(text: failure) }
                if number == nil && failure != nil {
                    ActionButton(title: Texts.tryAgain, help: Texts.Help.numberAgain) { tries += 1 }
                }
                Button(Texts.newOther) { isLeaving = true }
                    .linkButton()
                    .help(Texts.Help.otherAccount)
            }
            .multilineTextAlignment(.center)
            .controlSize(.large)
            .frame(width: 480)
            .padding(.vertical, 32)
            .frame(maxWidth: .infinity)
        }
        .defaultScrollAnchor(.center, for: .alignment)
        .task(id: tries) { await load() }
        // After this page, Connection comes.
        .onAppear { navigator.section = .connection }
        .onDisappear { number = nil }
        .onChange(of: clipboard.hasNumber) { _, hasNumber in
            if !hasNumber && !hasOpenedPayment { saved.clipboardCleared() }
        }
        // From a notice, or after "Disconnect and Open".
        .onChange(of: navigator.accountAction, initial: true) { _, action in
            guard let action else { return }
            navigator.accountAction = nil
            if saved.isOn { open(action) } else { isConfirming = true }
        }
        .question(.payment, isPresented: $isConfirming) {
            saved.set(true)
            open(.payments)
        }
        .question(.leaveAccount, isPresented: $isLeaving) { run(app.logout) }
    }

    @ViewBuilder private func payment(isActive: Bool) -> some View {
        ActionButton(title: hasOpenedPayment ? Texts.newPayment : Texts.newProceed, isProminent: !isActive,
                     help: Texts.Help.payment) { isConfirming = true }
        .disabled(!saved.isOn || number == nil)
        if hasOpenedPayment { Text(Texts.newChecks) }
        Note(text: Texts.linkNote)
    }

    /// An answer after the window closed is dropped.
    private func load() async {
        failure = nil
        let answer = await app.accountNumber()
        guard !Task.isCancelled else { return }
        number = answer
        if answer == nil { failure = Code.other.requestText(update: app.update) }
    }

    private func copy() {
        guard let number else { return }
        clipboard.copy(number)
        saved.copied()
    }

    private func open(_ action: Navigator.AccountAction) {
        guard let number else { return }
        navigator.openAccountPage(action, number: number)
        // While the VPN connects, `Navigator` asks first and comes back here.
        if navigator.dialog == nil { hasOpenedPayment = true }
    }

    private func run(_ request: @escaping () async -> Code?) {
        failure = nil
        Task { failure = await request()?.requestText(update: app.update) }
    }
}

/// The check "I saved my account number" (UI G5 part 4).
struct SavedMark: Equatable {
    private(set) var isOn = false
    /// Then the clear of the clipboard sets it back: the number is in no safe place (XP-6).
    private var isByCopy = false

    mutating func set(_ isOn: Bool) { (self.isOn, isByCopy) = (isOn, false) }
    mutating func copied() { if !isOn { (isOn, isByCopy) = (true, true) } }
    /// Not after the payment page opened.
    mutating func clipboardCleared() { if isByCopy { set(false) } }
}
