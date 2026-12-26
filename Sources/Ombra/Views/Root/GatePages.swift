import OmbraKit
import ServiceManagement
import SwiftUI

/// A line above a gate page: a symbol, a text and its buttons.
struct PageBar<Symbol: View, Buttons: View>: View {
    let text: String
    @ViewBuilder let symbol: Symbol
    @ViewBuilder let buttons: Buttons

    var body: some View {
        HStack(spacing: 10) {
            symbol
            Text(verbatim: text).fixedSize(horizontal: false, vertical: true)
            Spacer()
            buttons
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 10)
        Divider()
    }
}

/// What the VPN does, with the main button (UI 2.4). The key is in the main menu.
struct StateBar: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    @ViewState private var showsWaysOut = false

    var body: some View {
        if let bar = app.gateBar {
            PageBar(text: bar.text) { MoonView(wording: app.wording, size: 20) } buttons: {
                if bar.hasWaysOut {
                    ActionButton(title: Fix.help.label, help: WaysOut.title) { showsWaysOut = true }
                        .popover(isPresented: $showsWaysOut, arrowEdge: .bottom) {
                            VStack(alignment: .leading, spacing: 12) {
                                Text(verbatim: WaysOut.title).font(.headline).accessibilityAddTraits(.isHeader)
                                WaysOutView(hasMenu: false)
                            }
                            .padding(16)
                            .frame(width: 360, alignment: .leading)
                        }
                }
                if let button = bar.button {
                    ActionButton(title: button.label, help: Texts.Help.key(button.label, Texts.Help.mainKey)) {
                        if !isRepeatedKey { navigator.main() }
                    }
                    .disabled(!button.isEnabled)
                }
            }
        }
    }
}

/// No state of the service for less than 15 s (UI G1).
struct LoadingPage: View {
    @Environment(AppModel.self) private var app
    @ViewState private var isLate = false

    var body: some View {
        VStack(spacing: 10) {
            // The service usually answers before. Then nothing flashes.
            if isLate {
                ProgressView().accessibilityHidden(true)
                Text(verbatim: app.wording.headline)
                if let second = app.wording.second { Note(text: second) }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .task {
            try? await Task.sleep(for: .milliseconds(400))
            isLate = true
        }
    }
}

/// The question "Open at Login", one time (UI G3).
struct LoginItemPage: View {
    @Environment(Preferences.self) private var preferences

    var body: some View {
        VStack(spacing: 16) {
            Image(systemName: "desktopcomputer.and.arrow.down")
                .font(.system(size: 72))
                .foregroundStyle(Color.ombraTint)
                .accessibilityHidden(true)
            Text(Texts.askLoginTitle).font(.largeTitle.weight(.semibold)).accessibilityAddTraits(.isHeader)
            Text(Texts.askLogin).font(.title3).multilineTextAlignment(.center)
            HStack(spacing: 12) {
                ActionButton(title: Texts.no, help: Texts.Help.askNo) { preferences.loginAsked = true }
                    .keyboardShortcut(.cancelAction)
                ActionButton(title: Texts.yes, isProminent: true, help: Texts.Help.askYes) {
                    // After a failure, the switch in Settings shows the real state.
                    try? SMAppService.mainApp.register()
                    preferences.loginAsked = true
                }
                .keyboardShortcut(.defaultAction)
            }
            .controlSize(.extraLarge)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
