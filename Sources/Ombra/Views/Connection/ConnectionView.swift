import OmbraKit
import SwiftUI

/// The section Connection (UI 0.3), after the Connect screen of Ombra Android, in the wide window of a Mac: the state in words
/// and the large round control at the left, the route card and the card of the live numbers at the right. The smallest window
/// has the space for the two columns (`OmbraApp`), so the page shows all of them. It is in the middle of the window, and it
/// scrolls only when a long notice makes it higher than a small window.
struct ConnectionView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        ScrollView {
            HStack(spacing: 24) {
                hero.frame(maxWidth: .infinity)
                cards.frame(width: 440)
            }
            .padding(.horizontal, 32)
            .padding(.vertical, 24)
            .frame(maxWidth: 940)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .defaultScrollAnchor(.center, for: .alignment)
        // The card of the numbers comes and goes with the tunnel.
        .animation(isStill ? nil : .spring(duration: 0.35), value: app.tunnel != nil)
        // Also when the user comes back from another section (AP-24).
        .onAppear { app.locationsShown() }
    }

    /// The state, the control, and below them the notice of 4.3: its text says "the step below".
    private var hero: some View {
        VStack(spacing: 20) {
            Hero()
            if let notice = app.notice { NoticeView(notice: notice).frame(maxWidth: 400) }
        }
    }

    /// The route and the live numbers.
    private var cards: some View {
        VStack(spacing: 12) {
            RouteCard()
            if let tunnel = app.tunnel { StatsCard(tunnel: tunnel).transition(.opacity) }
        }
    }
}

/// The state in words, the control, and the name of its action (UI 0.3). The words keep their height in each state, so the
/// control never moves.
private struct Hero: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator

    var body: some View {
        let wording = app.wording
        VStack(spacing: 18) {
            VStack(spacing: 6) {
                Text(verbatim: wording.headline)
                    .font(.largeTitle.weight(.semibold))
                    .foregroundStyle(wording.tone.textColor)
                    .lineLimit(2)
                    .minimumScaleFactor(0.7)
                // It can be a warning, so it is never cut: the headline gets smaller first (UO-3).
                Text(verbatim: wording.second ?? " ")
                    .font(.title3)
                    .foregroundStyle(Color.ombraQuiet)
                    .fixedSize(horizontal: false, vertical: true)
                    .layoutPriority(1)
            }
            .multilineTextAlignment(.center)
            .frame(maxWidth: 360)
            .frame(height: 112, alignment: .bottom)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            // The switch of the status menu does the same: it connects to the last choice, which the route shows.
            ConnectControl(wording: wording) { if !isRepeatedKey { navigator.toggle() } }
                .help(app.controlHelp)
                .accessibilityLabel(app.controlLabel)
            // The control itself says the action to VoiceOver.
            Text(verbatim: app.controlLabel)
                .font(.title3.weight(.medium))
                .foregroundStyle(Color.ombraQuiet)
                .frame(height: 22)
                .accessibilityHidden(true)
            // Below all, so that it moves nothing. Without time, the headline and the control say it.
            if wording.button?.kind != .manageAccount { AccountBadge() }
        }
    }
}
