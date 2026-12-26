import OmbraKit
import ServiceManagement
import SwiftUI

/// The section Settings (UI 0.6), after Ombra Android: an overview with one row for each part and what it is now, and a page
/// behind each row with its controls and their explanations. The daemon has the settings, macOS has the login item, and
/// `Preferences` has the theme.
struct SettingsView: View {
    /// A page behind a row of the overview.
    enum Page { case `protocol`, dns, hosting, leak, advanced }

    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    @Environment(\.appearsActive) private var isActive
    @ViewState private var page: Page?
    @ViewState private var loginItem = SMAppService.Status.notRegistered

    var body: some View {
        // A gate page is in front without a state.
        if let state = app.state, let hosting = app.hosting {
            Group {
                switch page {
                case nil: Overview(state: state, isBlocked: hosting.isBlocked, loginItem: $loginItem) { page = $0 }
                case .protocol: sub(Texts.protocolName) { ProtocolPage(settings: state.settings) }
                case .dns: sub(Texts.dns) { DnsPage(state: state) }
                case .hosting: sub(Texts.hosting) { HostingRules(page: hosting, rules: state.settings.hosting) }
                case .leak: sub(Texts.leakPrevention) { LeakPage(state: state, opensAtLogin: loginItem == .enabled) }
                case .advanced: sub(Texts.advanced) { AdvancedPage(settings: state.settings) }
                }
            }
            // A fix or a menu item names a part. Its page opens.
            .onChange(of: navigator.settingsPart, initial: true) { _, part in
                guard let part else { return }
                navigator.settingsPart = nil
                page = switch part {
                case .protocol: .protocol
                case .dns: .dns
                case .hosting: .hosting
                case .leakPrevention: .leak
                case .advanced: .advanced
                case .general, .network, .appearance: nil
                }
            }
            // The user can change it in System Settings and come back.
            .onChange(of: isActive, initial: true) { loginItem = SMAppService.mainApp.status }
        }
    }

    /// A page with its title and the way back to the overview. Escape goes back too.
    private func sub(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        CardPage {
            Text(verbatim: title)
                .font(.title.weight(.semibold))
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.leading, 16)
                .accessibilityAddTraits(.isHeader)
            content()
        }
        .safeAreaBar(edge: .top) { BackBar(title: Navigator.Section.settings.title) { page = nil } }
    }
}

/// One row for each part, with what it is now, and the switches that need no page.
private struct Overview: View {
    @Environment(Navigator.self) private var navigator
    @Environment(Preferences.self) private var preferences
    let state: DaemonState
    /// No server fits the hosting rules. The row says so in red (UO-11).
    let isBlocked: Bool
    @Binding var loginItem: SMAppService.Status
    let open: (SettingsView.Page) -> Void
    @ViewState private var hasFailed = false

    var body: some View {
        @Bindable var preferences = preferences
        let (settings, isStrict) = (state.settings, state.settings.strict)
        CardPage {
            GroupTitle(text: Texts.vpn)
            RowGroup {
                ButtonRow(title: Texts.protocolName, detail: state.protocolSummary) { open(.protocol) }
                ButtonRow(title: Texts.dns, detail: state.dnsSummary) { open(.dns) }
                ButtonRow(title: Texts.hosting, detail: isBlocked ? Texts.hostingBlocked : state.hostingSummary,
                          isProblem: isBlocked) { open(.hosting) }
                ButtonRow(title: Texts.leakPrevention, detail: state.leakSummary, isProblem: LockText(state)?.isBroken == true) {
                    open(.leak)
                }
                SwitchRow(title: Texts.lan, detail: Texts.lanDetail, note: state.lanNote, value: settings.lan && !isStrict,
                          isOff: isStrict, help: Texts.Help.lan) { Change(lan: $0) }
            }
            GroupTitle(text: Texts.app)
            RowGroup {
                loginRow
                SwitchRow(title: Texts.autoConnect, detail: Texts.autoConnectShort, value: settings.connectAtLaunch,
                          help: Texts.Help.autoConnect) { Change(connectAtLaunch: $0) }
                Row(title: Texts.appearance) {
                    Picker(Texts.appearance, selection: $preferences.theme) {
                        Text(Texts.light).tag(Theme.light as Theme?)
                        Text(Texts.dark).tag(Theme.dark as Theme?)
                        Text(Texts.system).tag(nil as Theme?)
                    }
                    .pickerStyle(.segmented)
                    .tint(.ombraSegment)
                    .labelsHidden()
                    .fixedSize()
                    .help(Texts.Help.theme)
                }
                ButtonRow(title: Texts.advanced, detail: Texts.advancedSummary) { open(.advanced) }
                ButtonRow(title: Navigator.Section.help.title, detail: Texts.helpSummary) { navigator.show(.help) }
                ButtonRow(title: Texts.menuAbout, detail: Texts.aboutSummary) { navigator.show(.about) }
            }
        }
    }

    /// macOS has this switch, not the daemon.
    private var loginRow: some View {
        let item = LoginItemText(loginItem, hasFailed: hasFailed)
        return VStack(alignment: .leading, spacing: 0) {
            Row(title: Texts.openAtLogin, detail: Texts.openAtLoginShort) {
                Toggle(Texts.openAtLogin, isOn: Binding { item.isOn } set: { change(to: $0) })
                    .toggleStyle(.switch)
                    .labelsHidden()
                    .help(Texts.Help.openAtLogin)
            }
            if let error = item.error {
                VStack(alignment: .leading, spacing: 6) {
                    ErrorNote(text: error)
                    ActionButton(title: Texts.openLoginItems, help: Texts.Help.openLoginItems) {
                        SMAppService.openSystemSettingsLoginItems()
                    }
                }
                .padding(.horizontal, 16)
                .padding(.bottom, 10)
            }
        }
    }

    private func change(to isOn: Bool) {
        do {
            if isOn { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            hasFailed = false
        } catch {
            hasFailed = true
        }
        loginItem = SMAppService.mainApp.status
    }
}

/// One choice of a group, with its explanation. The mark is in front, as in System Settings.
struct ChoiceRow: View {
    let title: String
    var detail: String?
    let isOn: Bool
    let choose: () -> Void

    var body: some View {
        ButtonRow(title: title, detail: detail, action: choose) {
            Image(systemName: isOn ? "largecircle.fill.circle" : "circle")
                .font(.title2)
                .foregroundStyle(isOn ? Color.ombraTint : .ombraQuiet)
                .accessibilityHidden(true)
        } trailing: {
            EmptyView()
        }
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// The page "Protocol": the three protocols, the two options of Stealth and the packet size of Speed.
private struct ProtocolPage: View {
    let settings: DaemonState.Settings

    var body: some View {
        let transport = settings.transport
        Setting(value: transport, change: { Change(transport: $0) }) { $transport in
            RowGroup {
                ChoiceRow(title: Transport.stealth.name, detail: Texts.stealthDetail, isOn: transport == .stealth) {
                    transport = .stealth
                }
                ChoiceRow(title: Transport.speed.name, detail: Texts.speedDetail, isOn: transport == .speed) { transport = .speed }
                ChoiceRow(title: Transport.tcpTls.name, detail: Texts.tcpTlsDetail, isOn: transport == .tcpTls) {
                    transport = .tcpTls
                }
            }
        }
        GroupNote(text: Texts.protocolNote)
        GroupTitle(text: Transport.stealth.name)
        RowGroup {
            SwitchRow(title: Texts.padding, detail: Texts.paddingDetail, value: settings.padding, isOff: transport != .stealth,
                      help: Texts.Help.padding) { Change(padding: $0) }
            SwitchRow(title: Texts.smallMtu, detail: Texts.smallMtuDetail, value: settings.smallMtu, isOff: transport != .stealth,
                      help: Texts.Help.smallMtu) { Change(smallMtu: $0) }
        }
        if transport != .stealth { GroupNote(text: Texts.stealthOnly) }
        GroupTitle(text: Transport.speed.name)
        RowGroup {
            Setting(value: settings.speedMtu, change: { Change(speedMtu: $0) }) { MtuSlider(value: $0, isOn: transport == .speed) }
        }
        if transport != .speed { GroupNote(text: Texts.speedOnly) }
    }
}

/// The page "Leak Prevention": the result of the lock, the kill switch and strict mode.
private struct LeakPage: View {
    let state: DaemonState
    let opensAtLogin: Bool

    var body: some View {
        let settings = state.settings
        RowGroup {
            if let lock = LockText(state) {
                Row(title: lock.text, detail: lock.detail, titleColor: lock.isBroken ? .ombraRed : .primary) {
                    // Green only for a lock that passed its test (UO-2).
                    Image(systemName: lock.symbol).font(.title2)
                        .foregroundStyle(lock.isBroken ? Color.ombraRed : state.lock == .ok ? .ombraGreen : .ombraQuiet)
                        .accessibilityHidden(true)
                } trailing: {
                    EmptyView()
                }
            } else {
                Row(title: LockText.whenOff) {
                    Image(systemName: "lock").font(.title2).foregroundStyle(Color.ombraQuiet).accessibilityHidden(true)
                } trailing: {
                    EmptyView()
                }
            }
        }
        GroupNote(text: LockText.what)
        RowGroup {
            // The second text is true only for this Mac now.
            SwitchRow(title: Texts.killSwitch,
                      detail: opensAtLogin ? Texts.killSwitchDetail : "\(Texts.killSwitchDetail) \(Texts.killSwitchNoLogin)",
                      value: settings.killSwitch, help: Texts.Help.killSwitch) { Change(killSwitch: $0) }
            // Its text starts with the truth while strict mode does not hold (AP-19).
            SwitchRow(title: Texts.strict, detail: state.strictNote, lockFailed: Texts.strictFailed, value: settings.strict,
                      help: Texts.Help.strict) { Change(strict: $0) }
        }
    }
}

/// The page "Advanced": the WireGuard key and the name of the relay connection.
private struct AdvancedPage: View {
    @Environment(AppModel.self) private var app
    let settings: DaemonState.Settings
    @ViewState private var isRotated = false
    @ViewState private var error: Code?

    var body: some View {
        GroupTitle(text: Texts.wgKey)
        RowGroup {
            Setting(value: settings.keyAge, change: { Change(keyAge: $0) }) { keyAge in
                Row(title: Texts.keyAge, detail: Texts.keyAgeDetail) {
                    Picker(Texts.keyAge, selection: keyAge) {
                        Text(Texts.keyAge30).tag(30)
                        Text(Texts.keyAge1).tag(1)
                        Text(Texts.keyAge0).tag(0)
                    }
                    .labelsHidden()
                    .fixedSize()
                    .help(Texts.Help.keyAge)
                }
            }
            Row(title: Texts.rotateKey, detail: Texts.rotateDetail) {
                Button(action: rotate) {
                    // The result has the place of the label, so that nothing moves.
                    Text(Texts.rotate).opacity(isRotated ? 0 : 1).overlay {
                        if isRotated { Image(systemName: "checkmark").foregroundStyle(Color.ombraGreen) }
                    }
                }
                .glassButton()
                .disabled(app.pending == .rotateKey)
                .help(Texts.Help.rotateKey)
                .accessibilityLabel(Texts.rotateKey)
                .accessibilityValue(isRotated ? Texts.rotated : "")
            }
            if let error { ErrorNote(text: error.text(update: app.update)).padding(.horizontal, 16).padding(.bottom, 10) }
        }
        GroupTitle(text: Texts.sni)
        RowGroup {
            Setting(value: settings.sniHost, change: { Change(sniHost: $0) }) { SniField(value: $0) }
        }
        GroupNote(text: Texts.sniDetail)
    }

    private func rotate() {
        error = nil
        Task {
            error = await app.rotateKey()
            guard error == nil else { return }
            isRotated = true
            try? await Task.sleep(for: .seconds(2))
            isRotated = false
        }
    }
}

/// It sends its value when the user lets go. A step from the keyboard or from VoiceOver goes out at once.
private struct MtuSlider: View {
    @Binding var value: Int
    /// Only Speed uses it.
    let isOn: Bool
    @ViewState private var draft: Double?
    @ViewState private var isMoving = false

    var body: some View {
        Row(title: Texts.speedMtu, detail: Texts.speedMtuDetail) {
            HStack {
                Slider(value: Binding { draft ?? Double(value) } set: { if isMoving { draft = $0 } else { value = Int($0) } },
                       in: 1280...1420, step: 10) {
                    Text(Texts.speedMtu)
                } onEditingChanged: {
                    isMoving = $0
                    guard !isMoving, let new = draft else { return }
                    (value, draft) = (Int(new), nil)
                }
                .labelsHidden()
                .frame(width: 180)
                .disabled(!isOn)
                .help(Texts.Help.speedMtu)
                Text(verbatim: String(Int(draft ?? Double(value)))).monospacedDigit().frame(width: 40, alignment: .trailing)
                    .accessibilityHidden(true)
            }
        }
    }
}

/// It sends its text with Return.
private struct SniField: View {
    @Binding var value: String
    @ViewState private var draft = ""
    @ViewState private var isWrong = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Row(title: Texts.sni) {
                TextField(Texts.sni, text: $draft, prompt: Text(Texts.sniDefault))
                    .labelsHidden()
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 260)
                    .autocorrectionDisabled()
                    .onSubmit {
                        let name = draft.trimmingCharacters(in: .whitespaces)
                        isWrong = !name.isEmpty && !Checks.isHostName(name)
                        if !isWrong { value = name }
                    }
                    .onChange(of: value, initial: true) { draft = value }
                    .onChange(of: draft) { isWrong = false }
                    .help(Texts.Help.sni)
            }
            if isWrong { ErrorNote(text: Texts.sniInvalid).padding(.horizontal, 16).padding(.bottom, 10) }
        }
    }
}
