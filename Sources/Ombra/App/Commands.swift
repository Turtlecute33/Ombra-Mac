import OmbraKit
import SwiftUI

/// Draws the main menu of the kit (UI 12.3).
struct MainCommands: Commands {
    let delegate: AppDelegate

    var body: some Commands {
        // The environment of a menu does not have the appearance of the system.
        let isDark = NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        let menu = delegate.navigator.mainMenu(isSystemDark: isDark)
        CommandGroup(replacing: .appInfo) { button(menu.about) }
        CommandGroup(replacing: .appSettings) { button(menu.settings) }
        CommandGroup(replacing: .appTermination) { buttons(menu.end) }
        CommandGroup(replacing: .newItem) { button(menu.file) }
        // It has only a second "Close".
        CommandGroup(replacing: .saveItem) {}
        CommandGroup(after: .textEditing) { button(menu.edit) }
        CommandGroup(before: .toolbar) {
            buttons(menu.sections)
            Divider()
            button(menu.theme)
        }
        CommandMenu(Texts.menuVPN) {
            ForEach(Array(menu.vpn.enumerated()), id: \.offset) { index, items in
                if index > 0 { Divider() }
                buttons(items)
            }
        }
        CommandGroup(replacing: .help) { buttons(menu.help) }
    }

    /// Two items can have the same title, so the place is the identity.
    private func buttons(_ items: [MainMenu.Item]) -> some View {
        ForEach(Array(items.enumerated()), id: \.offset) { button($1) }
    }

    private func button(_ item: MainMenu.Item) -> some View {
        Button(item.title) { perform(item.action) }
            .keyboardShortcut(item.key.map(KeyboardShortcut.init))
            .disabled(!item.isEnabled)
    }

    private func perform(_ action: MainMenu.Action) {
        // A key that the user holds is one command (UI 3.5).
        if isRepeatedKey { return }
        switch action {
        case .quitAndDisconnect: Task { await delegate.quitAndDisconnect() }
        case .closeWindow: delegate.closeWindow()
        default: delegate.navigator.perform(menu: action)
        }
    }
}

private extension KeyboardShortcut {
    init(_ key: MainMenu.Key) {
        var modifiers = EventModifiers.command
        if key.hasShift { modifiers.insert(.shift) }
        if key.hasOption { modifiers.insert(.option) }
        self.init(KeyEquivalent(key.character), modifiers: modifiers)
    }
}
