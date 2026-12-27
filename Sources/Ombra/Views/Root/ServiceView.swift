import OmbraKit
import ServiceManagement
import SwiftUI

/// A service that does not answer or has a fault (UI G2, DESIGN §8.6). It goes away by itself.
struct ServiceView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.readService) private var read
    @Environment(\.appearsActive) private var isActive
    @ViewState private var text: ServiceText?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 12) {
                    MoonView(wording: app.wording, size: 40)
                    Text(verbatim: app.wording.headline).font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
                }
                if let text {
                    if let lock = text.lock { Text(verbatim: lock).fontWeight(.semibold) }
                    Text(verbatim: text.sentence)
                    if let button = text.button { actions(button) }
                    Divider()
                    Text(verbatim: WaysOut.title).font(.headline)
                    WaysOutView(hasMenu: false)
                    reinstall(text.reinstall)
                }
            }
            .frame(width: 420)
            .padding(.vertical, 32)
            .frame(maxWidth: .infinity)
        }
        .defaultScrollAnchor(.center, for: .alignment)
        // The user can turn the service on in System Settings and come back.
        .onChange(of: isActive, initial: true) { text = read(app) }
        .onChange(of: app.state) { text = read(app) }
    }

    private func actions(_ button: ServiceButton) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                ActionButton(title: button.label, isProminent: true, help: button.label) { perform(button) }
                    .disabled(button == .tryAgain && app.pending == .connect)
                // Only a fault has it, and only while the VPN is wanted.
                if button == .tryAgain, let main = app.wording.button {
                    ActionButton(title: main.label, help: main.label) { app.disconnect() }.disabled(!main.isEnabled)
                }
            }
            if let error = app.serviceError { ErrorNote(text: error) }
            if button == .tryAgain { DiagnosticsButton().glassButton() }
        }
    }

    @ViewBuilder private func reinstall(_ text: String) -> some View {
        // With Homebrew, a command comes after the colon. It has its own line, so that it does not break in the middle.
        let parts = text.split(separator: ": ", maxSplits: 1).map(String.init)
        if parts.count == 2 {
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: "\(parts[0]):")
                CommandText(text: parts[1])
            }
        } else {
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: text)
                WebLink(title: Texts.releases, page: .releases)
            }
        }
    }

    private func perform(_ button: ServiceButton) {
        switch button {
        case .tryAgain: app.tryAgain()
        case .openAgain: Task { await openAgain() }
        case .openLoginItems: SMAppService.openSystemSettingsLoginItems()
        }
    }

    /// The app on the disk is newer than this process. If it does not start, this one stays.
    private func openAgain() async {
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.createsNewApplicationInstance = true
        let new = try? await NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: configuration)
        if new != nil { NSApp.terminate(nil) }
    }
}

/// The ways out of a locked Mac that need no internet (DESIGN §5.13), below `WaysOut.title`. Help shows them too.
struct WaysOutView: View {
    /// Without a state of the service, the menu cannot disconnect.
    let hasMenu: Bool

    var body: some View {
        NumberedList {
            if hasMenu { Text(verbatim: WaysOut.menu) }
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: WaysOut.terminal)
                CommandText(text: WaysOut.command)
                Text(verbatim: WaysOut.gone)
                CommandText(text: WaysOut.flush)
            }
            Text(verbatim: WaysOut.settings)
        }
    }
}

/// A command for Terminal. The user can select it, and the button at its end copies it.
private struct CommandText: View {
    @Environment(Navigator.self) private var navigator
    let text: String

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Text(verbatim: text).font(.callout.monospaced()).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Button(Texts.copy, systemImage: "document.on.document") { navigator.actions.copy(text) }
                .labelStyle(.iconOnly)
                .buttonStyle(.plain)
                .foregroundStyle(Color.ombraTint)
                .help(Texts.Help.copyCommand)
                .accessibilityLabel(Texts.Help.copyCommand)
        }
    }
}

/// Steps with their numbers. VoiceOver reads a number together with its step.
struct NumberedList<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Group(subviews: content) { steps in
                ForEach(Array(steps.enumerated()), id: \.element.id) { index, step in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(verbatim: "\(index + 1).").monospacedDigit().foregroundStyle(Color.ombraQuiet)
                        step.fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
    }
}

extension EnvironmentValues {
    /// Only the screenshot tool gives another function: the values of this Mac must not be in a picture.
    var readService: (AppModel) -> ServiceText {
        get { self[ReadService.self] }
        set { self[ReadService.self] = newValue }
    }
}

private struct ReadService: EnvironmentKey {
    static let defaultValue: (AppModel) -> ServiceText = { app in
        let plist = try? Data(contentsOf: Bundle.main.bundleURL.appending(path: "Contents/Info.plist"))
        let installed = plist.flatMap { try? PropertyListSerialization.propertyList(from: $0, format: nil) } as? [String: Any]
        let daemon = URL(filePath: "/Library/LaunchDaemons/app.ombra.mac.daemon.plist")
        return ServiceText(state: app.state, lastWanted: app.lastWanted, installed: installed?["CFBundleVersion"] as? String,
                           running: Bundle.main.infoDictionary?["CFBundleVersion"] as? String,
                           status: SMAppService.statusForLegacyPlist(at: daemon), filterState: sysctl("net.filter_state"),
                           hasHomebrew: ServiceText.hasHomebrew())
    }

    private static func sysctl(_ name: String) -> String? {
        var size = 0
        guard sysctlbyname(name, nil, &size, nil, 0) == 0 else { return nil }
        var bytes = [UInt8](repeating: 0, count: size)
        guard sysctlbyname(name, &bytes, &size, nil, 0) == 0 else { return nil }
        return String(decoding: bytes.prefix(size).prefix { $0 != 0 }, as: UTF8.self)
    }
}
