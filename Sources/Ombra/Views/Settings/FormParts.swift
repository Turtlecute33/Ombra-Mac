import OmbraKit
import SwiftUI

// Small parts of the pages: notes, buttons, links, and the control that sends a setting.

extension View {
    /// A button that looks like a link, in the colour of the app. The system makes it blue.
    func linkButton() -> some View { buttonStyle(.link).foregroundStyle(Color.ombraTint) }

    /// A dialog with the words of the kit.
    func question(_ question: Question, isPresented: Binding<Bool>, action: @escaping () -> Void) -> some View {
        confirmationDialog(question.title, isPresented: isPresented) {
            Button(question.button, role: question.isDestructive ? .destructive : nil, action: action)
            Button(Texts.cancel, role: .cancel) {}
        } message: {
            if let text = question.text { Text(verbatim: text) }
        }
    }
}

/// A quiet text below a control or below a card.
struct Note: View {
    let text: String

    var body: some View {
        Text(verbatim: text).font(.callout).foregroundStyle(Color.ombraQuiet).fixedSize(horizontal: false, vertical: true)
    }
}

/// The error of a control, below it.
struct ErrorNote: View {
    let text: String

    var body: some View {
        Label { Text(verbatim: text) } icon: { Image(systemName: "exclamationmark.triangle.fill") }
            .font(.callout)
            .foregroundStyle(Color.ombraRed)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// A button of UI 12.2. `isProminent`: the one main action of the page.
struct ActionButton: View {
    let title: String
    var isProminent = false
    let help: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            if isProminent { Text(verbatim: title).prominentLabel() } else { Text(verbatim: title) }
        }
        .glassButton(isProminent: isProminent)
        .help(help)
    }
}

/// A page in the browser. While the VPN connects, `Navigator` asks first (UI 7.4).
struct WebLink: View {
    @Environment(Navigator.self) private var navigator
    let title: String
    let page: WebPage

    var body: some View {
        Button { navigator.open(page) } label: {
            HStack(spacing: 4) {
                Text(verbatim: title)
                Image(systemName: "arrow.up.right").imageScale(.small).accessibilityHidden(true)
            }
        }
        .linkButton()
        .help(Texts.Help.web(title))
    }
}

/// A control that sends its value at once (UI part 8). It takes no click while its command waits, and an error shows below it.
/// The value of the daemon comes back by itself then. The control keeps its look in that time: one that is off for a moment
/// makes all choices of its group dim at each click.
struct Setting<Value: Equatable, Control: View>: View {
    @Environment(AppModel.self) private var app
    /// Of the daemon.
    let value: Value
    let change: (Value) -> Change
    /// Only what the state says now, for example why the control is off.
    var note: String?
    /// In place of the general text.
    var lockFailed: String?
    @ViewBuilder let control: (Binding<Value>) -> Control
    @ViewState private var sent: Value?
    @ViewState private var error: Code?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            control(Binding { sent ?? value } set: { send($0) }).allowsHitTesting(sent == nil)
            // Below a row of a card, with the edge of its text.
            Group {
                if let note { Note(text: note) }
                if let error { ErrorNote(text: (error == .lockFailed ? lockFailed : nil) ?? error.text(update: app.update)) }
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 10)
        }
        .onChange(of: value) { sent = nil }
    }

    private func send(_ new: Value) {
        guard new != value, sent == nil else { return }
        (sent, error) = (new, nil)
        Task {
            error = await app.set(change(new))
            // The new state can come after the answer. The control must not jump back in this moment.
            if error == nil { try? await Task.sleep(for: .milliseconds(300)) }
            if sent == new { sent = nil }
        }
    }
}
