import OmbraKit
import SwiftUI

/// The SDK has no macro plugin for `@State` with Command Line Tools only (MC-4).
typealias ViewState = SwiftUI.State
/// Foundation has a class with this name.
typealias Host = OmbraKit.Host

/// `nonisolated`: AppKit can ask for a colour on any thread.
nonisolated extension Color {
    /// One colour of `Palette` for light and dark.
    init(_ value: @escaping @Sendable (Palette) -> UInt32) {
        self.init(nsColor: NSColor(name: nil) { appearance in
            let rgb = value(appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? .dark : .light)
            let parts = [16, 8, 0].map { CGFloat(rgb >> $0 & 0xFF) / 255 }
            return NSColor(srgbRed: parts[0], green: parts[1], blue: parts[2], alpha: 1)
        })
    }

    static let ombraTint = Color { $0.tint }
    /// The tint of a check box and of a radio button.
    static let ombraCheck = Color { $0.check }
    /// The fill of the selected part of a segmented control in a form. The system writes its label in white, as the mark of a
    /// check box, and white on `ombraTint` has only 2.6:1 in dark mode (UX-11).
    static let ombraSegment = Color { $0.check }
    static let ombraGreen = Color { $0.green }
    static let ombraYellow = Color { $0.yellow }
    static let ombraRed = Color { $0.red }
    /// In place of `.secondary`, which has only 3.9:1 in light mode.
    static let ombraQuiet = Color { $0.quiet }
    /// The fill of the window, as in Ombra Android.
    static let ombraWindow = Color { $0.window }
    /// The fill of a card.
    static let ombraPanel = Color { $0.panel }
    /// The disc of a flag on a card, and the connect control without a colour.
    static let ombraRaised = Color { $0.raised }
    /// The line of the route without the VPN, and a line in a card.
    static let ombraLine = Color { $0.line }
    /// The fill of the connect control and of a notice.
    static let ombraGreenFill = Color { $0.greenFill }
    static let ombraRedFill = Color { $0.redFill }
}

extension Tone {
    /// Of the moon and of a symbol.
    var color: Color {
        switch self {
        case .normal: .primary
        case .orange: .ombraTint
        case .green: .ombraGreen
        case .yellow: .ombraYellow
        case .red: .ombraRed
        }
    }

    /// Of the headline: only the moon is orange (UI 3.3).
    var textColor: Color { self == .orange ? .primary : color }
}

extension BadgeTone {
    var color: Color { self == .red ? .ombraRed : .ombraYellow }
}

/// The large moon of a page, in its colour. The words next to it say the same, so VoiceOver does not see it.
struct MoonView: View {
    let wording: Wording
    var size: CGFloat = 56
    @ViewState private var moving = MoonIcon.Shape.crescent

    var body: some View {
        Image(nsImage: MoonIcon(shape: wording.stillShape ?? moving, hasMark: wording.hasMark).image(label: "", size: size))
            .foregroundStyle(wording.tone.color)
            .accessibilityHidden(true)
            // It ends when the window closes.
            .task(id: wording.stillShape == nil ? wording.moon : nil) {
                if wording.stillShape == nil { await wording.moon.move { moving = $0 } }
            }
    }
}

extension Wording {
    /// Nil: the moon moves. A moon with a dot stands still.
    var stillShape: MoonIcon.Shape? {
        switch moon {
        case .ring: .ring
        case .crescent: .crescent
        case .full: .full
        case .waxing, .waning: hasMark ? .crescent : nil
        }
    }
}

extension Moon {
    /// The movement of `waxing` and `waning` for the icon and for the large moon: one shape each 0.5 s. After 60 s, and with
    /// Reduce Motion, the crescent stands still, so that a long wait costs nothing (UI 5.1).
    func move(show: (MoonIcon.Shape) -> Void) async {
        let shapes: [MoonIcon.Shape] = self == .waxing ? [.crescent, .half, .gibbous] : [.gibbous, .half, .crescent]
        for step in 0..<120 where !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            show(shapes[step % shapes.count])
            do { try await Task.sleep(for: .milliseconds(500)) } catch { return }
        }
        show(.crescent)
    }
}

/// True for a key that the user holds: one press is one command (UI 3.5). Without this test, Command-Return connects and
/// disconnects.
var isRepeatedKey: Bool { NSApp.currentEvent.map { $0.type == .keyDown && $0.isARepeat } ?? false }

extension View {
    /// A button of glass. With Reduce Transparency it is a flat button of the system.
    func glassButton(isProminent: Bool = false) -> some View { modifier(GlassButton(isProminent: isProminent)) }

    /// For the label of a prominent button. The system makes it white, and white on the orange of the dark mode has only 2.6:1
    /// (UX-11).
    func prominentLabel() -> some View { modifier(ProminentLabel()) }
}

/// SwiftUI keeps a closed window with its views, and a `TimelineView` in it continues. So this view takes its content away while
/// the window is closed (AP-5).
struct WhileShown<Content: View>: View {
    @ViewBuilder let content: Content
    @ViewState private var isShown = false

    var body: some View {
        // Not a `Group`: it would give `onAppear` to the content.
        ZStack { if isShown { content } }
            .onAppear { isShown = true }
            .onDisappear { isShown = false }
    }
}

private struct GlassButton: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var isSolid
    let isProminent: Bool

    func body(content: Content) -> some View {
        switch (isSolid, isProminent) {
        // Glass has the tint of the window as its fill, and then each button looks prominent.
        case (false, false): content.buttonStyle(.glass).tint(nil)
        case (false, true): content.buttonStyle(.glassProminent)
        // On glass, the label has the colour of normal text.
        case (true, false): content.buttonStyle(.bordered).tint(.primary)
        case (true, true): content.buttonStyle(.borderedProminent)
        }
    }
}

private struct ProminentLabel: ViewModifier {
    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.appearsActive) private var isActive

    func body(content: Content) -> some View {
        // Without its orange fill, the button has the colours of a normal button.
        content.foregroundStyle(!isEnabled ? Color(nsColor: .disabledControlTextColor) : isActive ? Color { $0.onTint } : .primary)
    }
}
