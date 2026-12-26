import OmbraKit
import SwiftUI

/// The page "DNS Settings" (UI 8.2): the three choices with their explanations, and below them only the controls of the chosen
/// one. Each change sends the full `dns` value.
struct DnsPage: View {
    @Environment(Navigator.self) private var navigator
    let state: DaemonState
    /// "Use custom DNS servers" is on, but the list is empty. The daemon refuses that, so the app does not send it.
    @ViewState private var isWithoutServer = false

    var body: some View {
        Setting(value: state.settings.dns, change: { Change(dns: $0) }) { $dns in
            let mode = isWithoutServer ? .custom : dns.mode
            let choose = { (new: DaemonState.DNS.Mode) in
                isWithoutServer = new == .custom && dns.servers.isEmpty
                if !isWithoutServer { dns.mode = new }
            }
            VStack(spacing: 10) {
                RowGroup {
                    ChoiceRow(title: Texts.dnsObscura, isOn: mode == .obscura) { choose(.obscura) }
                    ChoiceRow(title: Texts.dnsSystem, detail: Texts.dnsSystemDetail, isOn: mode == .system) { choose(.system) }
                    ChoiceRow(title: Texts.dnsCustom, detail: Texts.dnsCustomDetail, isOn: mode == .custom) { choose(.custom) }
                }
                switch mode {
                case .obscura: BlockLists(block: $dns.block, isIdle: state.areBlockListsIdle)
                case .custom: ServerList(dns: $dns, isWithoutServer: $isWithoutServer)
                case .system: EmptyView()
                }
            }
        }
        .onChange(of: state.settings.dns.servers) { _, new in if !new.isEmpty { isWithoutServer = false } }
        GroupNote(text: Texts.dnsProfileNote)
        RowGroup {
            ButtonRow(title: Texts.dnsHelp, action: { navigator.open(.dnsHelp) }) { RowArrow(symbol: "arrow.up.right") }
        }
    }
}

/// The six lists of Obscura DNS.
private struct BlockLists: View {
    @Binding var block: DaemonState.Block
    /// A list is on, but the exit in use does not have the lists.
    let isIdle: Bool

    var body: some View {
        GroupTitle(text: Texts.block)
        RowGroup {
            list(Texts.blockAds, $block.ads, Texts.Help.blockAds)
            list(Texts.blockTrackers, $block.trackers, Texts.Help.blockTrackers)
            list(Texts.blockMalware, $block.malware, Texts.Help.blockMalware)
            list(Texts.blockGambling, $block.gambling, Texts.Help.blockGambling)
            list(Texts.blockAdult, $block.adult, Texts.Help.blockAdult)
            list(Texts.blockSocial, $block.social, Texts.Help.blockSocial)
        }
        if isIdle { GroupNote(text: Texts.blockNotNow) }
    }

    private func list(_ title: String, _ isOn: Binding<Bool>, _ help: String) -> some View {
        Row(title: title) {
            Toggle(title, isOn: isOn).toggleStyle(.switch).labelsHidden().help(help).accessibilityLabel(title)
        }
        .frame(height: 44)
    }
}

/// The addresses of the user, eight at most (DESIGN §7.4.4).
private struct ServerList: View {
    @Binding var dns: DaemonState.DNS
    @Binding var isWithoutServer: Bool
    @ViewState private var address = ""
    @ViewState private var problem: DNSProblem?

    var body: some View {
        RowGroup {
            ForEach(dns.servers, id: \.self) { server in
                HStack {
                    Text(verbatim: server).font(.title3).monospaced()
                    Spacer()
                    Button(Texts.removeAddress(server), systemImage: "minus.circle") { remove(server) }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                        .font(.title3)
                        .help(Texts.removeAddress(server))
                }
                .padding(.horizontal, 16)
                .frame(height: 40)
            }
            HStack {
                TextField(Texts.dnsAddress, text: $address, prompt: Text(Texts.dnsAddress))
                    .labelsHidden()
                    .textFieldStyle(.roundedBorder)
                    .monospaced()
                    .autocorrectionDisabled()
                    .onSubmit(add)
                    .onChange(of: address) { problem = nil }
                    .help(Texts.Help.dnsAddress)
                ActionButton(title: Texts.add, help: Texts.Help.dnsAdd, action: add)
                    .disabled(address.isEmpty)
            }
            .controlSize(.large)
            .disabled(dns.servers.count >= 8)
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            if let problem { ErrorNote(text: problem.text).padding(.horizontal, 16).padding(.bottom, 10) }
        }
        if dns.servers.isEmpty { GroupNote(text: dns.mode == .system ? Texts.dnsCustomEmptySystem : Texts.dnsCustomEmpty) }
    }

    private func add() {
        problem = Checks.dns(address, in: dns.servers)
        guard problem == nil else { return }
        var new = dns
        new.servers.append(address.trimmingCharacters(in: .whitespaces))
        new.mode = .custom
        (dns, address) = (new, "")
    }

    private func remove(_ server: String) {
        var new = dns
        new.servers.removeAll { $0 == server }
        // The daemon refuses `custom` without a server.
        if new.servers.isEmpty { (new.mode, isWithoutServer) = (.obscura, true) }
        dns = new
    }
}
