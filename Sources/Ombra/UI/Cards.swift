import OmbraKit
import SwiftUI

// The parts of the Ombra style, after Ombra Android (DESIGN E11): rows on rounded surfaces that use the width of the page, and the
// title of each group in the colour of the app.

enum Card {
    static let radius: CGFloat = 20
    /// The widest column of a page of cards.
    static let column: CGFloat = 640
}

extension View {
    /// One rounded surface for a group of rows or for one block.
    func card() -> some View {
        background(Color.ombraPanel, in: .rect(cornerRadius: Card.radius)).contrastEdge(.rect(cornerRadius: Card.radius))
    }

    /// With Increase Contrast, a line around a surface of the app (UI 12.4): the fill of a card and the fill of the window are
    /// almost the same colour.
    func contrastEdge(_ shape: some InsettableShape) -> some View { modifier(ContrastEdge(shape: shape)) }
}

private struct ContrastEdge<Edge: InsettableShape>: ViewModifier {
    @Environment(\.colorSchemeContrast) private var contrast
    let shape: Edge

    func body(content: Content) -> some View {
        content.overlay {
            if contrast == .increased { shape.strokeBorder(Color.ombraQuiet, lineWidth: 1).allowsHitTesting(false) }
        }
    }
}

/// A page of cards: one column in the middle of the window, which scrolls.
struct CardPage<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        ScrollView {
            VStack(spacing: 10) { content }
                .frame(maxWidth: Card.column)
                .padding(.horizontal, 24)
                .padding(.vertical, 20)
                .frame(maxWidth: .infinity)
        }
    }
}

/// The title of a page that has no tab: a page of Settings, and Help.
struct PageTitle: View {
    let text: String

    var body: some View {
        Text(verbatim: text)
            .font(.title.weight(.semibold))
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, 16)
            .accessibilityAddTraits(.isHeader)
    }
}

/// The title of a group, above its card.
struct GroupTitle: View {
    let text: String

    var body: some View {
        Text(verbatim: text)
            .font(.headline)
            .foregroundStyle(Color.ombraTint)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, 16)
            .padding(.top, 14)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A text below a card: what is true for the full group.
struct GroupNote: View {
    let text: String

    var body: some View {
        Note(text: text).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16)
    }
}

/// Rows on one card.
struct RowGroup<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) { content }.padding(.vertical, 4).card()
    }
}

/// One row of a card: something in front, a title, one text below it, and something at the right.
struct Row<Leading: View, Trailing: View>: View {
    let title: String
    var detail: String?
    var titleColor = Color.primary
    /// The text below the title is a problem.
    var isProblem = false
    @ViewBuilder var leading: Leading
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(spacing: 14) {
            leading
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: title).font(.title3).foregroundStyle(titleColor)
                if let detail {
                    Text(verbatim: detail)
                        .foregroundStyle(isProblem ? Color.ombraRed : .ombraQuiet)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            trailing
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 9)
        .frame(minHeight: 52)
        .contentShape(.rect)
    }
}

extension Row where Leading == EmptyView {
    init(title: String, detail: String? = nil, titleColor: Color = .primary, isProblem: Bool = false,
         @ViewBuilder trailing: () -> Trailing) {
        self.init(title: title, detail: detail, titleColor: titleColor, isProblem: isProblem, leading: { EmptyView() },
                  trailing: trailing)
    }
}

extension Row where Leading == EmptyView, Trailing == EmptyView {
    init(title: String, detail: String? = nil, titleColor: Color = .primary, isProblem: Bool = false) {
        self.init(title: title, detail: detail, titleColor: titleColor, isProblem: isProblem, leading: { EmptyView() },
                  trailing: { EmptyView() })
    }
}

/// The sign at the right of a row that opens something: a page of the app, or the browser.
struct RowArrow: View {
    var symbol = "chevron.right"

    var body: some View {
        Image(systemName: symbol)
            .font(.body.weight(.semibold))
            .foregroundStyle(Color.ombraQuiet)
            .accessibilityHidden(true)
    }
}

/// A row that is one button. The pointer shows it.
struct ButtonRow<Leading: View, Trailing: View>: View {
    let title: String
    var detail: String?
    var titleColor = Color.primary
    /// The text below the title is a problem.
    var isProblem = false
    var help: String?
    let action: () -> Void
    @ViewBuilder var leading: Leading
    @ViewBuilder var trailing: Trailing
    @Environment(\.isEnabled) private var isEnabled
    @ViewState private var isHovered = false

    var body: some View {
        Button(action: action) {
            Row(title: title, detail: detail, titleColor: titleColor, isProblem: isProblem, leading: { leading },
                trailing: { trailing })
                .background {
                    if isHovered && isEnabled { RoundedRectangle(cornerRadius: 12).fill(.quaternary.opacity(0.5)).padding(.horizontal, 4) }
                }
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(help ?? title)
        .accessibilityLabel(title)
        .accessibilityValue(detail ?? "")
    }
}

extension ButtonRow where Leading == EmptyView, Trailing == RowArrow {
    /// A row that opens a page of the app.
    init(title: String, detail: String? = nil, isProblem: Bool = false, help: String? = nil, action: @escaping () -> Void) {
        self.init(title: title, detail: detail, isProblem: isProblem, help: help, action: action, leading: { EmptyView() },
                  trailing: { RowArrow() })
    }
}

extension ButtonRow where Leading == EmptyView {
    init(title: String, detail: String? = nil, titleColor: Color = .primary, help: String? = nil, action: @escaping () -> Void,
         @ViewBuilder trailing: () -> Trailing) {
        self.init(title: title, detail: detail, titleColor: titleColor, help: help, action: action, leading: { EmptyView() },
                  trailing: trailing)
    }
}

/// A row with a switch that sends its value at once. `note`: what is true now, in place of `detail`.
struct SwitchRow: View {
    let title: String
    var detail: String?
    var note: String?
    var lockFailed: String?
    let value: Bool
    var isOff = false
    var help: String?
    let change: (Bool) -> Change

    var body: some View {
        Setting(value: value, change: change, lockFailed: lockFailed) { isOn in
            Row(title: title, detail: note ?? detail) {
                Toggle(title, isOn: isOn)
                    .toggleStyle(.switch)
                    .labelsHidden()
                    .disabled(isOff)
                    .help(help ?? title)
                    .accessibilityLabel(title)
            }
        }
    }
}

/// The way back from a page that has no tab to the page that opened it (UI 0.2).
struct BackBar: View {
    let title: String
    let action: () -> Void

    var body: some View {
        HStack {
            Button(action: action) {
                Label { Text(verbatim: title) } icon: { Image(systemName: "chevron.left") }.contentShape(.rect)
            }
            .buttonStyle(.plain)
            .font(.title3)
            .foregroundStyle(Color.ombraTint)
            // Not Escape: it would take the text of a field with it (UO-13).
            .keyboardShortcut("[")
            .help(Texts.Help.key(title, "Command-["))
            Spacer()
        }
        .frame(maxWidth: Card.column)
        .padding(.horizontal, 40)
        .padding(.top, 8)
        .frame(maxWidth: .infinity)
    }
}
