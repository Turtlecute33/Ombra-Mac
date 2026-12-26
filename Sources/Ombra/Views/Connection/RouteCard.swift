import OmbraKit
import SwiftUI

/// The way of the traffic as four rows on one card, after Ombra Android (UI 0.3): this Mac, the entry relay, the exit and the
/// internet. The two rows in the middle open Location. The line through the rows says if the traffic uses the VPN: green for a good
/// state, orange while it connects, grey and dashed without the VPN.
struct RouteCard: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator

    var body: some View {
        if let state = app.state {
            let tunnel = app.tunnel
            VStack(spacing: 0) {
                EndStop(symbol: "laptopcomputer", title: Texts.routeMac, detail: state.macNote, isProblem: !state.online,
                        isFirst: true) { LockButton() }
                entry(state, tunnel?.relay)
                exit(state, tunnel?.exit)
                EndStop(symbol: "globe", title: Texts.routeInternet, isFirst: false) { EmptyView() }
                if let mark = state.settings.hosting.mark {
                    Rectangle().fill(Color.ombraLine).frame(height: 1).padding(.top, 4)
                    hosting(mark)
                }
            }
            .padding(.vertical, 6)
            .card()
        }
    }

    private func entry(_ state: DaemonState, _ relay: Relay?) -> some View {
        let choice = state.settings.entry
        let place = if case .country(let code) = choice { Places.country(code) } else { Places.choice(choice, in: app.relays) }
        let detail = relay.map { [Places.country($0.country), state.note($0)].compactMap(\.self).joined(separator: " · ") }
        return HopStop(country: relay?.country ?? choice.country(in: app.relays), label: Texts.routeEntry,
                       title: relay?.name ?? place, detail: detail ?? below(choice, in: app.relays),
                       help: Texts.chooseEntryHelp) {
            navigator.show(.location)
            navigator.side = .entry
        } rotate: { EmptyView() }
    }

    private func exit(_ state: DaemonState, _ server: Server?) -> some View {
        let choice = app.target ?? app.last ?? .any
        let isFastest = server == nil && choice == .any
        // One chosen server always has its name (XP-8).
        let chosen: String? = if case .one = app.target { app.target.map { Places.choice($0, in: app.exits) } } else { nil }
        let detail = server.map { [Places.country($0.country), state.note($0)].compactMap(\.self).joined(separator: " · ") }
        return HopStop(country: server?.country ?? choice.country(in: app.exits), symbol: "bolt.fill", label: Texts.routeExit,
                       title: server.map { chosen ?? $0.name } ?? (isFastest ? Texts.fastest : Places.choice(choice, in: app.exits)),
                       detail: detail ?? below(choice, in: app.exits), help: Texts.chooseExitHelp) {
            navigator.show(.location)
        } rotate: {
            // Only for a server that has another one in its city (UI 4.2).
            if app.nextServer != nil {
                Button(Texts.anotherServer, systemImage: "arrow.triangle.2.circlepath") { navigator.anotherServer() }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.plain)
                    .font(.title3)
                    .foregroundStyle(Color.ombraQuiet)
                    .frame(width: 32, height: 32)
                    .contentShape(.rect)
                    .help(Texts.anotherServerHelp)
            }
        }
    }

    /// The line below a choice that is not in use: its country, "Any city" for a country, or when Ombra chooses.
    private func below(_ choice: Place, in hosts: [some Host]) -> String? {
        switch choice {
        case .any: Texts.chosenLater
        case .country: Texts.anyCity
        case .city, .one: choice.country(in: hosts).map(Places.country)
        }
    }

    /// Only with a hosting rule. It opens the rules. With a tunnel, the companies of the entry relay and of the exit come first:
    /// they show that the rule holds.
    private func hosting(_ mark: String) -> some View {
        Button { navigator.perform(.settings(.hosting)) } label: {
            HStack(spacing: 0) {
                Image(systemName: "server.rack").foregroundStyle(Color.ombraTint).frame(width: Stop.rail).accessibilityHidden(true)
                Text(verbatim: mark).foregroundStyle(Color.ombraQuiet).lineLimit(1)
                Spacer()
                RowArrow().padding(.trailing, 16)
            }
            .frame(minHeight: 40)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .help(Texts.openHosting)
    }
}

private enum Stop {
    /// The column of the line and of the discs.
    static let rail: CGFloat = 68
}

/// The line through a stop. It stops at the first and at the last one.
private struct Rail: View {
    @Environment(AppModel.self) private var app
    var hasTop = true
    var hasBottom = true

    var body: some View {
        let tone = app.wording.tone
        let isGood = tone == .green || tone == .orange
        let isDashed = !isGood && (app.tunnel == nil || tone == .red)
        VStack(spacing: 0) {
            part.opacity(hasTop ? 1 : 0)
            part.opacity(hasBottom ? 1 : 0)
        }
        .foregroundStyle(isGood ? tone.color : .ombraLine)
        .mask { if isDashed { Dashes() } else { Rectangle() } }
        .frame(width: 2)
        .accessibilityHidden(true)
    }

    private var part: some View { Rectangle().frame(width: 2).frame(maxHeight: .infinity) }
}

private nonisolated struct Dashes: Shape {
    func path(in rect: CGRect) -> Path {
        Path { path in
            for y in stride(from: rect.minY, to: rect.maxY, by: 6) { path.addRect(CGRect(x: rect.minX, y: y, width: rect.width, height: 3)) }
        }
    }
}

/// The first and the last stop: a symbol and a name.
private struct EndStop<Trailing: View>: View {
    let symbol: String
    let title: String
    var detail: String?
    /// The detail is red: this Mac has no internet. "Local network blocked" is the choice of the user (UO-8).
    var isProblem = false
    let isFirst: Bool
    @ViewBuilder let trailing: Trailing

    var body: some View {
        HStack(spacing: 0) {
            ZStack {
                Rail(hasTop: !isFirst, hasBottom: isFirst)
                // The fill of the card behind the symbol stops the line at its edge.
                Circle().fill(Color.ombraPanel).frame(width: 30, height: 30)
                Image(systemName: symbol).foregroundStyle(Color.ombraQuiet)
            }
            .frame(width: Stop.rail)
            .accessibilityHidden(true)
            Text(verbatim: title).foregroundStyle(Color.ombraQuiet).lineLimit(1)
            if let detail { Text(verbatim: " · \(detail)").foregroundStyle(isProblem ? Color.ombraRed : .ombraQuiet).lineLimit(1) }
            Spacer(minLength: 8)
            // The result of the lock is never cut.
            trailing.fixedSize().padding(.trailing, 16)
        }
        .frame(height: 42)
    }
}

/// The entry relay or the exit: what the stop sees, the place, and one line about it. The row opens Location.
private struct HopStop<Rotate: View>: View {
    var country: String?
    var symbol = "gauge.with.needle"
    let label: String
    let title: String
    var detail: String?
    let help: String
    let action: () -> Void
    @ViewBuilder let rotate: Rotate
    @ViewState private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 0) {
                ZStack {
                    Rail()
                    Circle().fill(Color.ombraRaised).frame(width: 40, height: 40)
                    if let flag = country.map(Places.flag), !flag.isEmpty {
                        Text(verbatim: flag).font(.title2)
                    } else {
                        Image(systemName: symbol).foregroundStyle(Color.ombraTint)
                    }
                }
                .frame(width: Stop.rail)
                .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 1) {
                    Text(verbatim: label).font(.callout).foregroundStyle(Color.ombraQuiet)
                    Text(verbatim: title).font(.title3.weight(.medium))
                    if let detail { Text(verbatim: detail).font(.callout).foregroundStyle(Color.ombraQuiet) }
                }
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
                // The space of the button that is in front of the row.
                rotate.hidden()
                RowArrow().padding(.horizontal, 16)
            }
            .frame(height: 70)
            .background(isHovered ? AnyShapeStyle(.quaternary.opacity(0.5)) : AnyShapeStyle(.clear))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(help)
        .accessibilityLabel(label)
        .accessibilityValue([title, detail].compactMap(\.self).joined(separator: ", "))
        .overlay(alignment: .trailing) {
            HStack(spacing: 0) {
                rotate
                RowArrow().padding(.horizontal, 16).hidden()
            }
        }
    }
}

/// The state of the leak lock at the right of "This Mac", with its explanation in a popover (UI 4.2). Absent while the VPN is off.
private struct LockButton: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    @ViewState private var isOpen = false

    var body: some View {
        let lock = LockText(app.state)
        if let lock {
            Button { isOpen = true } label: {
                HStack(spacing: 4) {
                    Image(systemName: lock.symbol)
                    Text(verbatim: lock.text)
                }
                .foregroundStyle(lock.isBroken ? Color.ombraRed : .ombraQuiet)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .help(LockText.what)
            .popover(isPresented: $isOpen, arrowEdge: .bottom) {
                VStack(alignment: .leading, spacing: 12) {
                    Text(verbatim: "\(LockText.what) \(lock.detail)").fixedSize(horizontal: false, vertical: true)
                    Button(Texts.leakPreventionSettings) { navigator.perform(.lockSettings) }
                        .glassButton()
                        .help(Texts.leakPreventionSettings)
                }
                .padding(16)
                .frame(width: 300, alignment: .leading)
            }
        }
    }
}

/// The live numbers on one card, after Ombra Android: the two rates in large digits, then latency, protocol and session. Only
/// this view changes each second. Each number has a fixed place and digits of the same width, so nothing moves.
struct StatsCard: View {
    @Environment(AppModel.self) private var app
    let tunnel: DaemonState.Tunnel
    @ViewState private var showsDetails = false

    var body: some View {
        WhileShown {
            let traffic = app.traffic
            VStack(spacing: 12) {
                HStack(alignment: .top, spacing: 0) {
                    rate("arrow.down", Texts.download, traffic?.down)
                    rate("arrow.up", Texts.upload, traffic?.up)
                    Color.clear.frame(maxWidth: .infinity, maxHeight: 1).overlay(alignment: .topTrailing) { detailsButton }
                }
                Rectangle().fill(Color.ombraLine).frame(height: 1)
                HStack(spacing: 0) {
                    small(Texts.latency, traffic?.latency)
                    small(Texts.protocolName, tunnel.transport.name)
                    small(Texts.currentSession, traffic?.session)
                }
            }
            .padding(16)
        }
        .frame(minHeight: 124)
        .card()
    }

    /// What the daemon knows of the two servers in use, one click away (UI 6.2).
    private var detailsButton: some View {
        Button(Texts.details, systemImage: "info.circle") { showsDetails = true }
            .labelStyle(.iconOnly)
            .buttonStyle(.plain)
            .font(.title3)
            .foregroundStyle(Color.ombraQuiet)
            .help(Texts.details)
            .popover(isPresented: $showsDetails, arrowEdge: .trailing) { ServerInfo(tunnel: tunnel).padding(16) }
    }

    private func rate(_ symbol: String, _ title: String, _ value: String?) -> some View {
        // "1.2 MB/s": the number is large, its unit is small.
        let parts = (value ?? "–").split(separator: " ", maxSplits: 1).map(String.init)
        return VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 4) {
                Image(systemName: symbol).imageScale(.small).foregroundStyle(Color.ombraTint)
                Text(verbatim: title).font(.callout).foregroundStyle(Color.ombraQuiet)
            }
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Text(verbatim: parts.first ?? "").font(.title.weight(.medium)).monospacedDigit()
                if parts.count > 1 { Text(verbatim: parts[1]).foregroundStyle(Color.ombraQuiet) }
            }
        }
        .lineLimit(1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(title)
        .accessibilityValue(value ?? "–")
        .accessibilityAddTraits(.updatesFrequently)
    }

    private func small(_ title: String, _ value: String?) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: title).font(.callout).foregroundStyle(Color.ombraQuiet)
            Text(verbatim: value ?? "–").font(.title3.weight(.medium)).monospacedDigit()
        }
        .lineLimit(1)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(title)
        .accessibilityValue(value ?? "–")
        .accessibilityAddTraits(.updatesFrequently)
    }
}
