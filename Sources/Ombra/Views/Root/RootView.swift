import OmbraKit
import SwiftUI

/// The content of the window (UI 2.4): a gate page, or a section with the tabs in the toolbar.
struct RootView: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    @Environment(Preferences.self) private var preferences
    @Environment(\.appearsActive) private var isActive

    var body: some View {
        page
            // Also below the toolbar.
            .background(Color.ombraWindow.ignoresSafeArea())
            .tint(.ombraTint)
            .preferredColorScheme(preferences.theme.map { $0 == .dark ? .dark : .light })
            .alert(navigator.dialog?.title ?? "", isPresented: hasDialog, presenting: navigator.dialog) { dialog in
                Button(dialog.button) { navigator.confirm(dialog) }.keyboardShortcut(.defaultAction)
                Button(Texts.cancel, role: .cancel) {}
            } message: { dialog in
                if let text = dialog.text { Text(verbatim: text) }
            }
            .onAppear { app.windowChanged(isOpen: true) }
            .onDisappear { app.windowChanged(isOpen: false) }
            .onChange(of: app.wording.short) { _, state in
                if isActive { AccessibilityNotification.Announcement(state).post() }
            }
    }

    private var hasDialog: Binding<Bool> {
        Binding { navigator.dialog != nil } set: { if !$0 { navigator.dialog = nil } }
    }

    @ViewBuilder private var page: some View {
        switch app.wording.page {
        case .main:
            // The toolbar and the search field of Location need it. It has only one page.
            NavigationStack {
                section
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    // For the menu Window and for Mission Control. The tabs have its place in the toolbar.
                    .navigationTitle(navigator.section.title)
                    .toolbar(removing: .title)
                    .toolbar {
                        ToolbarItem(placement: .principal) { SectionTabs() }
                        toolbar
                    }
            }
        case .loading: gate { LoadingPage() }
        case .service: gate { ServiceView() }
        case .askLogin: gate { LoginItemPage() }
        case .login: gate { LoginView() }
        case .newAccount: gate { NewAccountView() }
        }
    }

    private func gate(@ViewBuilder _ page: () -> some View) -> some View {
        VStack(spacing: 0) {
            StateBar()
            page()
        }
        .navigationTitle(Texts.appName)
    }

    @ViewBuilder private var section: some View {
        switch navigator.section {
        case .connection: ConnectionView()
        case .location: LocationView()
        case .account: AccountView()
        case .settings: SettingsView()
        case .help: HelpView().safeAreaBar(edge: .top) { back }
        case .about: AboutView().safeAreaBar(edge: .top) { back }
        }
    }

    /// Help and About have no tab, so each one has the way back to Settings (UI 0.2).
    private var back: some View {
        BackBar(title: Navigator.Section.settings.title) { navigator.section = .settings }
    }

    /// Connection has the main button on the page. Each other section has it at the same place of the toolbar, and nothing
    /// else is there, so the tabs never move.
    @ToolbarContentBuilder private var toolbar: some ToolbarContent {
        if navigator.section != .connection { MainActionItem() }
    }
}

/// The main action is one click away in each section (UI 2.5): one round button, because the tabs have the space of the toolbar.
/// Its symbol is full while the VPN is wanted and a line while it is off, so the colour of the state is not the only sign (UQ-2).
/// It does what the large control of Connection does, with the same name (UO-1). Its tooltip has the state and the action.
struct MainActionItem: ToolbarContent {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator

    var body: some ToolbarContent {
        let wording = app.wording
        if let button = wording.button, button.kind != .manageAccount {
            // As the large control: a button that works keeps its colour while it is off for a moment after a click (UO-4).
            // `Navigator.toggle` sends nothing in that moment.
            let isOff = ConnectControl.look(wording) == .off
            ToolbarItem(placement: .primaryAction) {
                Button(app.controlLabel, systemImage: button.kind == .quickConnect ? "power" : "power.circle.fill",
                       action: navigator.toggle)
                    .fontWeight(.semibold)
                    .foregroundStyle(isOff ? Color.ombraQuiet : wording.tone.color)
                    .disabled(isOff)
                    .help(Texts.Help.main(wording.headline, app.controlHelp))
                    .accessibilityLabel(app.controlLabel)
                    .accessibilityValue(wording.short)
            }
        }
    }
}
