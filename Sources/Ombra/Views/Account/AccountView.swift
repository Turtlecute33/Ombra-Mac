import OmbraKit
import SwiftUI

/// The section Account (UI part 7). `AccountAccess` is the only way to the number.
struct AccountView: View {
    /// The place of the error of the last action.
    private enum Part { case status, number, configurations, logout, delete }

    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    /// Only the picture tool gives another one.
    @ViewState var access = AccountAccess()
    @ViewState private var failure: (part: Part, text: String)?
    @ViewState private var refreshError: String?
    @ViewState private var isRefreshing = false
    @ViewState private var isLoggingOut = false
    @ViewState private var isDeleting = false

    var body: some View {
        // A gate page is in front without an account.
        if let state = app.state, let account = state.account {
            CardPage {
                status
                if account.mine {
                    GroupTitle(text: Texts.onObscura)
                    payment
                    RowGroup {
                        ButtonRow(title: Texts.wgConfigs, detail: Texts.Help.configurations,
                                  action: { use(.open(.configurations)) }) { RowArrow(symbol: "arrow.up.right") }
                            .disabled(access.isBusy)
                        error(.configurations)
                    }
                    GroupNote(text: Texts.linkNote)
                } else {
                    GroupNote(text: Texts.accountNotMine)
                }
                if account.mine { number }
                GroupTitle(text: Texts.onThisMac)
                RowGroup {
                    ButtonRow(title: Texts.logOut, detail: Texts.Help.logOut, action: { isLoggingOut = true }) { EmptyView() }
                        .disabled(app.pending == .logout)
                    error(.logout)
                }
                if account.mine {
                    RowGroup {
                        ButtonRow(title: Texts.deleteAccount, detail: Texts.Help.delete, titleColor: .ombraRed,
                                  action: { isDeleting = true }) { EmptyView() }
                            .disabled(access.isBusy || app.pending == .deleteAccount)
                        error(.delete)
                    }
                    .padding(.top, 10)
                }
            }
            .task { await refresh() }
            .onChange(of: navigator.accountAction, initial: true) { _, action in
                guard let action else { return }
                navigator.accountAction = nil
                if account.mine { use(.open(action)) }
            }
            .question(.logOut(state), isPresented: $isLoggingOut) { run(.logout, logOut) }
            .question(.deleteAccount(account), isPresented: $isDeleting) { run(.delete) { await access.delete(app: app) } }
            // SwiftUI can close the dialog before the action, so the use is an argument.
            .confirmationDialog(Question.useNumber.title, isPresented: Binding { access.question != nil }
                set: { if !$0 { access.question = nil } }, presenting: access.question) { use in
                Button(Question.useNumber.button) {
                    run(part(of: use)) { await access.proceed(use, app: app, navigator: navigator) }
                }
                Button(Texts.cancel, role: .cancel) {}
            }
            // A visit also ends here (SE-9). The view disappears when the window closes too. `AccountAccess` has the other ends.
            .onDisappear { access.end() }
        }
    }

    // MARK: Parts

    /// The card of the status. The texts have times, so they change each minute.
    private var status: some View {
        WhileShown {
            TimelineView(.everyMinute) { _ in
                AccountStatus(account: app.account, error: refreshError) { refreshButton }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .card()
    }

    /// The one large button of the page, as "Add time" in Ombra Android.
    @ViewBuilder private var payment: some View {
        ActionButton(title: Texts.managePayments, isProminent: app.account.isPaymentUrgent, help: Texts.Help.payment) {
            use(.open(.payments))
        }
        .controlSize(.extraLarge)
        .buttonSizing(.flexible)
        .disabled(access.isBusy)
        error(.status)
    }

    /// Next to the time of the last check, which it makes new. Without data, the status has a spinner in place of its symbol
    /// already, so this one shows none (AP-29).
    private var refreshButton: some View {
        Button { Task { await refresh() } } label: {
            HStack(spacing: 6) {
                if isRefreshing && !app.account.symbol.isEmpty {
                    ProgressView().controlSize(.small).accessibilityLabel(Texts.Help.refreshing)
                }
                Text(Texts.refresh)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .foregroundStyle(Color.ombraTint)
        .disabled(isRefreshing)
        .keyboardShortcut("r")
        .help(Texts.Help.refresh)
    }

    @ViewBuilder private var number: some View {
        GroupTitle(text: Texts.accountNumber)
        HStack {
            NumberText(number: access.number).font(.title3)
            Spacer()
            Group {
                if access.number == nil {
                    Button(Texts.show, systemImage: "eye") { use(.show) }.help(Texts.Help.show)
                } else {
                    Button(Texts.hide, systemImage: "eye.slash") { access.hide() }.help(Texts.Help.hide)
                }
                Button(Texts.copy, systemImage: "document.on.document") { use(.copy) }
                    .help(Texts.copyNumber)
                    .accessibilityLabel(Texts.copyNumber)
            }
            .glassButton()
            .controlSize(.large)
            .disabled(access.isBusy)
        }
        .padding(16)
        .card()
        error(.number)
        // The second text is true only after a copy.
        GroupNote(text: access.clipboard.hasNumber ? Texts.copied : Texts.numberNote)
    }

    @ViewBuilder private func error(_ part: Part) -> some View {
        if let failure, failure.part == part {
            ErrorNote(text: failure.text).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16).padding(.bottom, 8)
        }
    }

    // MARK: Actions

    private func use(_ use: AccountAccess.Use) {
        run(part(of: use)) { await access.use(use, app: app, navigator: navigator) }
    }

    private func part(of use: AccountAccess.Use) -> Part {
        switch use {
        case .show, .copy: .number
        case .open(.payments): .status
        case .open(.configurations): .configurations
        }
    }

    /// The error of an action stays until the next action.
    private func run(_ part: Part, _ action: @escaping () async -> String?) {
        failure = nil
        Task { if let text = await action() { failure = (part, text) } }
    }

    private func logOut() async -> String? {
        await app.logout().map { Texts.errLogout($0.requestText(update: app.update)) }
    }

    private func refresh() async {
        guard !isRefreshing else { return }
        (isRefreshing, refreshError) = (true, nil)
        refreshError = await app.refresh(.account)?.requestText(update: app.update)
        isRefreshing = false
    }
}

/// The state of the account, with its times.
private struct AccountStatus<Refresh: View>: View {
    let account: AccountText
    /// Of "Refresh". It has the place of the time of the last answer.
    let error: String?
    /// The button "Refresh", at the right of the last line.
    @ViewBuilder let refresh: Refresh

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Group {
                    if account.symbol.isEmpty {
                        ProgressView().controlSize(.small)
                    } else {
                        Image(systemName: account.symbol).foregroundStyle(account.tone.color)
                    }
                }
                .font(.title2)
                .accessibilityHidden(true)
                Text(verbatim: account.heading).font(.title2.weight(.semibold)).foregroundStyle(account.tone.textColor)
            }
            if let text = account.text { Text(verbatim: text).font(.title3) }
            if let funding = account.funding { Note(text: funding) }
            HStack(alignment: .firstTextBaseline) {
                if let error { ErrorNote(text: error) } else if let checked = account.checked { Note(text: checked) }
                Spacer()
                refresh
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .monospacedDigit()
    }
}

/// The account number, or its form while it is hidden. Nobody can select it, also if a view around it permits this (SE-8, AN-6).
struct NumberText: View {
    let number: String?

    var body: some View {
        Text(verbatim: number.map(Checks.grouped) ?? Texts.numberForm)
            .monospaced()
            .textSelection(.disabled)
            .foregroundStyle(number == nil ? Color.ombraQuiet : .primary)
            .accessibilityLabel(number.map(Self.spoken) ?? Texts.Help.hidden)
    }

    /// Digit by digit, with a pause after each group of four.
    private static func spoken(_ number: String) -> String {
        Checks.grouped(number).split(separator: " - ").map { $0.map(String.init).joined(separator: " ") }.joined(separator: ", ")
    }
}
