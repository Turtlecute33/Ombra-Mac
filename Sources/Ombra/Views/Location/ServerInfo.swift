import OmbraKit
import SwiftUI

/// What the daemon knows of the two servers in use (UI 6.2, part 1). It is the popover of the button "Connection details" on the
/// card of the live numbers. The user can copy each value.
struct ServerInfo: View {
    @Environment(Navigator.self) private var navigator
    let tunnel: DaemonState.Tunnel

    var body: some View {
        let (exit, relay) = (tunnel.exit, tunnel.relay)
        Grid(alignment: .topLeading, horizontalSpacing: 12, verticalSpacing: 6) {
            row(Texts.securedBy) { link(exit.provider, exit.home) }
            row(Texts.node) { Text(verbatim: "\(exit.server) (\(exit.cityAndCountry))") }
            row(Texts.publicKey) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: tunnel.exitKey).monospaced()
                    link(Texts.compareKey(exit.provider), exit.page)
                }
            }
            row(Texts.tabEntry) { Text(verbatim: "\(relay.id) (\(relay.cityAndCountry))") }
            row(Texts.relayAddress) { Text(verbatim: Texts.relayAddress(relay.address, ports: relay.ports)) }
            row(Texts.transport) { Text(verbatim: transport) }
            row(Texts.ownKey) { Text(verbatim: tunnel.ownKey).monospaced() }
        }
        .fixedSize()
    }

    private func row(_ title: String, @ViewBuilder _ value: () -> some View) -> some View {
        GridRow {
            Text(verbatim: title).foregroundStyle(Color.ombraQuiet)
            value().textSelection(.enabled)
        }
    }

    /// Only text for an address without https:// (EX-71).
    @ViewBuilder private func link(_ label: String, _ address: String) -> some View {
        if let page = URL(string: address).map(WebPage.link), page.url != nil {
            Button(label) { navigator.open(page) }.buttonStyle(.plain).foregroundStyle(Color.ombraTint).help(address)
        } else {
            Text(verbatim: label)
        }
    }

    private var transport: String {
        switch tunnel.transport {
        case .stealth: Texts.transportQuic
        case .speed: Texts.transportUdp
        case .tcpTls: Texts.transportTcp
        }
    }
}
