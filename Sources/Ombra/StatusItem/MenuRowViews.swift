import OmbraKit
import SwiftUI

/// What the hosted row shows. The menu keeps the view and changes only these values.
@Observable
final class RowValues {
    var line = ""
    var hint: String?
    var isOn = false
    var isEnabled = false
    /// The pointer or an arrow key is on the row.
    var isHighlighted = false
    /// The lock line, for VoiceOver.
    var lock: String?
}

/// The switch row (UI 5.3). The full row is one control.
struct ToggleRow: View {
    static let width: CGFloat = 280

    let values: RowValues
    let act: () -> Void

    var body: some View {
        let hint = values.isHighlighted && values.isEnabled ? values.hint : nil
        HStack {
            VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: Texts.appName)
                Text(verbatim: hint ?? values.line)
                    .font(.subheadline)
                    .italic(hint != nil)
                    .foregroundStyle(Color.ombraQuiet)
            }
            .lineLimit(1)
            Spacer()
            Toggle(Texts.appName, isOn: .constant(values.isOn))
                .toggleStyle(.switch)
                .labelsHidden()
                .tint(.ombraTint)
                // The row gets the click.
                .allowsHitTesting(false)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 5)
        .frame(minWidth: Self.width)
        .background {
            if values.isHighlighted && values.isEnabled {
                RoundedRectangle(cornerRadius: 8).fill(.primary.opacity(0.1)).padding(.horizontal, 5)
            }
        }
        .contentShape(.rect)
        .onTapGesture(perform: act)
        .disabled(!values.isEnabled)
        .help(Text(verbatim: values.hint ?? values.line))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: Texts.appName))
        .accessibilityValue(Text(verbatim: values.line))
        .accessibilityHint(Text(verbatim: values.lock ?? ""))
        .accessibilityAddTraits(.isToggle)
        .accessibilityAction(.default, act)
    }
}

/// The menu gives the keys to the view of the row that an arrow key chose.
final class ToggleRowView: NSHostingView<ToggleRow> {
    override var acceptsFirstResponder: Bool { true }

    /// The window of a menu is never the key window, and then a switch has no colour. The official app does this too.
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        window?.becomeKey()
    }

    /// Return, Enter and Space. AppKit does not run the action of an item with a view.
    override func keyDown(with event: NSEvent) {
        guard ["\r", "\u{3}", " "].contains(event.characters) else { return super.keyDown(with: event) }
        if !event.isARepeat { rootView.act() }
    }
}
