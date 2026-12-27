import OmbraKit
import SwiftUI

/// The large round button of Connection, after Ombra Android (UI 0.3). Its fill and its sign say the state, and a click does the
/// action whose name is below it. The words above it say the same, so VoiceOver hears the action and the state.
struct ConnectControl: View {
    static let diameter: CGFloat = 168

    /// How the control looks. The kit gives the state, and each look has its own fill and sign, so the colour is never the only
    /// sign. A test goes through all states, so it is `nonisolated`.
    nonisolated enum Look: Sendable {
        /// Ready to connect: the brand colour.
        case ready
        /// Connecting or disconnecting: a ring turns.
        case working
        /// The VPN is wanted, but nothing connects now, for example without a network.
        case waiting
        /// The headline is green: a lock that passed its test, and no problem.
        case protected
        /// The VPN is on, but the green of `protected` is not proven. Its shield is only an outline (UO-5).
        case connected
        case problem
        /// No action now.
        case off
    }

    let wording: Wording
    let action: () -> Void
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        let look = Self.look(wording)
        Button(action: action) {
            ZStack {
                Circle().fill(halo(look).opacity(0.12)).frame(width: Self.diameter * 1.16, height: Self.diameter * 1.16)
                Circle().fill(fill(look)).contrastEdge(.circle)
                if look == .working { WhileShown { Turn(color: .ombraTint, isStill: isStill) } }
                Image(systemName: symbol(look))
                    .font(.system(size: Self.diameter * 0.3, weight: .medium))
                    .foregroundStyle(sign(look))
            }
            .frame(width: Self.diameter, height: Self.diameter)
            .padding(Self.diameter * 0.08)
            .contentShape(.circle)
        }
        // A control that works keeps its colours while its button is off for a moment (UO-4).
        .buttonStyle(Press(isDim: look == .off))
        .disabled(wording.button?.isEnabled != true)
        .accessibilityValue(wording.headline)
    }

    /// The first row that is true. While an own command waits, the button is off, but the moon moves: then the control works.
    nonisolated static func look(_ wording: Wording) -> Look {
        guard let button = wording.button else { return .off }
        if wording.moon == .waxing || button.kind == .disconnecting { return .working }
        guard button.isEnabled else { return .off }
        if wording.tone == .red { return .problem }
        switch button.kind {
        case .quickConnect: return .ready
        case .manageAccount: return .problem
        case .disconnecting: return .working
        case .cancel: return .waiting
        case .disconnect: return wording.tone == .green ? .protected : .connected
        }
    }

    private func fill(_ look: Look) -> AnyShapeStyle {
        switch look {
        case .ready: AnyShapeStyle(Color { _ in Palette.brand }.gradient)
        case .protected: AnyShapeStyle(Color.ombraGreenFill)
        case .problem: AnyShapeStyle(Color.ombraRedFill)
        case .working, .waiting, .connected, .off: AnyShapeStyle(Color.ombraRaised)
        }
    }

    private func sign(_ look: Look) -> Color {
        switch look {
        case .ready: Color { _ in Palette.ink }
        case .protected: .ombraGreen
        case .problem: .ombraRed
        case .working, .waiting: .ombraTint
        case .connected: .primary
        case .off: .ombraQuiet
        }
    }

    private func halo(_ look: Look) -> Color {
        switch look {
        case .ready: Color { _ in Palette.brand }
        case .protected: .ombraGreen
        case .problem: .ombraRed
        case .working, .waiting: .ombraTint
        case .connected, .off: .ombraQuiet
        }
    }

    private func symbol(_ look: Look) -> String {
        switch look {
        case .protected: "checkmark.shield.fill"
        case .connected: wording.hasMark ? "exclamationmark.shield" : "shield"
        case .problem: "exclamationmark.triangle.fill"
        case .ready, .working, .waiting, .off: "power"
        }
    }
}

/// A part of a ring around the control while the VPN connects. It turns for 60 s, as the moon of the icon moves: a long wait
/// costs nothing then (UO-12). With Reduce Motion it stands still. It is absent while the window is closed.
private struct Turn: View {
    let color: Color
    let isStill: Bool
    @ViewState private var isTurning = false

    var body: some View {
        Circle()
            .trim(from: 0, to: 0.28)
            .stroke(color, style: StrokeStyle(lineWidth: 4, lineCap: .round))
            .padding(2)
            // One full turn, so that the end of a turn is the start of the next one.
            .rotationEffect(.degrees(isTurning ? 270 : -90))
            .animation(isTurning ? .linear(duration: 1.28).repeatForever(autoreverses: false) : nil, value: isTurning)
            .task {
                guard !isStill else { return }
                isTurning = true
                try? await Task.sleep(for: .seconds(60))
                isTurning = false
            }
            .accessibilityHidden(true)
    }
}

/// The control gets a little smaller while the pointer presses it.
private struct Press: ButtonStyle {
    let isDim: Bool

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.95 : 1)
            .opacity(isDim ? 0.55 : 1)
            .animation(.spring(duration: 0.2), value: configuration.isPressed)
    }
}
