import OmbraKit
import SwiftUI

/// The section Connection (UI 0.3), after the Connect screen of Ombra Android, in the wide window of a Mac: the state in words
/// and the large round control at the left, the route card and the card of the live numbers at the right. The smallest window
/// has the space for the two columns (`OmbraApp`), so the page shows all of them. It is in the middle of the window, and it
/// scrolls only when a long notice makes it higher than a small window.
struct ConnectionView: View {
    /// The space below the control that the notice of 4.3 has also while there is none: the height of a notice with two lines
    /// and its buttons. A notice often comes some seconds after a click, when the pointer goes to "Cancel Connecting". Without
    /// this space, the page gets higher and moves the control away below the pointer.
    static let noticeSpace: CGFloat = 96

    @Environment(AppModel.self) private var app
    @Environment(\.accessibilityReduceMotion) private var isStill

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                // Each column has its middle on one line, so a column that gets higher does not move the other one.
                HStack(spacing: 24) {
                    Hero().frame(maxWidth: .infinity)
                    cards.frame(width: 440)
                }
                HStack(spacing: 24) {
                    notice.frame(maxWidth: .infinity)
                    // As wide as the cards, so that the notice is below the control.
                    Color.clear.frame(width: 440, height: 0)
                }
            }
            .padding(.horizontal, 32)
            .padding(.vertical, 16)
            .frame(maxWidth: 940)
            .frame(maxWidth: .infinity)
        }
        .scrollBounceBehavior(.basedOnSize)
        .defaultScrollAnchor(.center, for: .alignment)
        // The card of the numbers comes and goes with the tunnel.
        .animation(isStill ? nil : .spring(duration: 0.35), value: app.tunnel != nil)
        .animation(isStill ? nil : .easeOut(duration: 0.2), value: app.notice?.kind)
        // Also when the user comes back from another section (AP-24).
        .onAppear { app.locationsShown() }
    }

    /// The notice of 4.3, below the control: its text says "the step below". Only a notice that is higher than its space makes the
    /// page higher.
    private var notice: some View {
        ZStack(alignment: .top) {
            Color.clear.frame(height: Self.noticeSpace)
            if let notice = app.notice { NoticeView(notice: notice).frame(maxWidth: 400).transition(.opacity) }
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
