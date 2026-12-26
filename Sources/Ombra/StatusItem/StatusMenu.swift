import AppKit
import OmbraKit
import SwiftUI

/// The menu of the icon (UI 5.2). It only draws the rows of the kit, and it changes while it is open. While it is closed it does
/// nothing.
final class StatusMenu: NSObject, NSMenuDelegate {
    let menu = NSMenu()
    private let app: AppModel
    private let navigator: Navigator
    private let open: () -> Void
    private let quit: () -> Void
    private var rows: [MenuRow] = []
    private let values = RowValues()
    private var updates: Task<Void, Never>?
    /// The item with the pointer and its full title, if the title has a colour.
    private var highlighted: (item: NSMenuItem, title: NSAttributedString)?

    init(app: AppModel, navigator: Navigator, open: @escaping () -> Void, quit: @escaping () -> Void) {
        (self.app, self.navigator, self.open, self.quit) = (app, navigator, open, quit)
        super.init()
        menu.delegate = self
        menu.autoenablesItems = false
        menu.minimumWidth = ToggleRow.width
        // AppKit does not run the action of an item with a view. So the key of the switch row belongs to an item that nobody
        // sees, after all rows.
        let key = item(Texts.appName) { [weak self] in self?.toggle() }
        key.setKey("\r", .command)
        key.isHidden = true
        key.allowsKeyEquivalentWhenHidden = true
        menu.addItem(key)
    }

    func menuNeedsUpdate(_ menu: NSMenu) { show(app.menu) }

    func menuWillOpen(_ menu: NSMenu) {
        app.locationsShown()
        updates = Task { [app, weak self] in for await rows in Observations({ app.menu }) { self?.show(rows) } }
    }

    func menuDidClose(_ menu: NSMenu) {
        updates?.cancel()
        values.isHighlighted = false
    }

    /// The pointer or an arrow key is on `item`.
    func menu(_ menu: NSMenu, willHighlight item: NSMenuItem?) {
        values.isHighlighted = item?.view is ToggleRowView
        // Red on the colour of the highlight cannot be read, so the title is without its colour for this time.
        if let (item, title) = highlighted { item.attributedTitle = title }
        highlighted = item.flatMap { item in item.attributedTitle.map { (item, $0) } }
        guard let (item, title) = highlighted else { return }
        let plain = NSMutableAttributedString(attributedString: title)
        plain.removeAttribute(.foregroundColor, range: NSRange(location: 0, length: plain.length))
        item.attributedTitle = plain
    }

    /// Only the rows that changed get a new item, so that the open menu does not flicker. The two hosted views stay and read
    /// `values`.
    func show(_ new: [MenuRow]) {
        for row in new {
            switch row {
            case .toggle(let line, let hint, let isOn, let isEnabled):
                (values.line, values.hint, values.isOn, values.isEnabled) = (line, hint, isOn, isEnabled)
            default: break
            }
        }
        values.lock = new.lazy.compactMap { if case .lock(let text, _) = $0 { text } else { nil } }.first
        for change in new.difference(from: rows, by: Self.isSame) {
            switch change {
            case .remove(let place, _, _): menu.removeItem(at: place)
            case .insert(let place, let row, _): menu.insertItem(item(for: row), at: place)
            }
        }
        rows = new
        // The first button of the notice, as in the window.
        let fixes = new.indices.filter { if case .fix = new[$0] { true } else { false } }
        for place in fixes { menu.items[place].setKey(place == fixes.first ? "\r" : "", [.shift, .command]) }
    }

    private static func isSame(_ a: MenuRow, _ b: MenuRow) -> Bool {
        switch (a, b) {
        case (.toggle, .toggle): true
        default: a == b
        }
    }

    // MARK: Items

    private func item(for row: MenuRow) -> NSMenuItem {
        switch row {
        case .toggle:
            let item = item(Texts.appName)
            item.view = ToggleRowView(rootView: ToggleRow(values: values) { [weak self] in self?.toggle() })
            item.view?.fitMenu()
            return item
        case .lock(let text, let isBroken):
            let item = item(text) { [navigator] in navigator.show(.connection) }
            item.attributedTitle = small(text, isBroken ? NSColor(.ombraRed) : .secondaryLabelColor)
            return item
        case .problem(let text):
            // On, but without an action: AppKit takes the contrast from a text that is off, and the user must read this one.
            let item = item(text, symbol: "exclamationmark.triangle")
            item.attributedTitle = small(Self.wrap(text), .labelColor)
            return item
        case .fix(let fix): return item(fix.menuLabel) { [navigator] in navigator.perform(fix) }
        case .connectVia(let rows, let isEnabled):
            let item = item(Texts.connectVia, symbol: "globe", isEnabled: isEnabled)
            let submenu = NSMenu()
            submenu.autoenablesItems = false
            submenu.items = rows.map(via)
            item.submenu = submenu
            return item
        case .anotherServer:
            let item = item(Texts.anotherServerInCity) { [navigator] in navigator.anotherServer() }
            item.setKey("r", [.shift, .command])
            return item
        case .separator: return .separator()
        case .open:
            let item = item(Texts.openOmbra, act: open)
            item.setKey("o", .command)
            let icon = NSApp.applicationIconImage.copy() as? NSImage
            icon?.size = NSSize(width: 16, height: 16)
            item.image = icon
            return item
        case .account(let title, let subtitle, let badge, let isExpired):
            let item = item(title, symbol: "exclamationmark.arrow.circlepath") { [navigator] in navigator.show(.account) }
            // `subtitle` has no colour.
            if isExpired {
                let text = NSMutableAttributedString(string: "\(title)\n", attributes: [.font: NSFont.menuFont(ofSize: 0)])
                text.append(small(subtitle, NSColor(.ombraRed)))
                item.attributedTitle = text
            } else {
                item.subtitle = subtitle
            }
            item.badge = badge.map(NSMenuItemBadge.init(string:))
            return item
        case .saveDiagnostics(let isEnabled):
            return item(Texts.saveDiagnostics, isEnabled: isEnabled) { [navigator] in navigator.actions.saveDiagnostics() }
        case .version(let text): return item(text, isEnabled: false)
        case .quit:
            let item = item(Texts.quitAndDisconnect, act: quit)
            item.setKey("q", .command)
            return item
        }
    }

    private func via(_ row: ViaRow) -> NSMenuItem {
        switch row {
        case .place(let place, let title, let isUsed, let isExcluded):
            let item = item(title, isEnabled: !isExcluded) { [navigator] in navigator.connect(place) }
            item.toolTip = isExcluded ? Texts.excluded : nil
            item.state = isUsed ? .on : .off
            return item
        case .header(let text): return .sectionHeader(title: text)
        case .note(let text):
            let item = item(text, isEnabled: false)
            item.attributedTitle = small(text, .secondaryLabelColor)
            return item
        case .separator: return .separator()
        case .more: return item(Texts.moreLocations) { [navigator] in navigator.show(.location) }
        }
    }

    /// The menu stays open after a click on the row, except when the window opens.
    private func toggle() {
        guard values.isEnabled else { return }
        if ![.quickConnect, .cancel, .disconnect].contains(app.wording.button?.kind) { menu.cancelTracking() }
        navigator.toggle()
    }

    /// An item that does `act`.
    private func item(_ title: String, symbol: String? = nil, isEnabled: Bool = true,
                      act: @escaping () -> Void = {}) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: #selector(run), keyEquivalent: "")
        (item.target, item.representedObject, item.isEnabled) = (self, act, isEnabled)
        item.image = symbol.flatMap { NSImage(systemSymbolName: $0, accessibilityDescription: nil) }
        // macOS 27 hides most images in menus.
        item.preferredImageVisibility = .visible
        return item
    }

    /// A key that the user holds is one command (UI 3.5).
    @objc private func run(_ item: NSMenuItem) {
        if !isRepeatedKey, let act = item.representedObject as? () -> Void { act() }
    }

    private func small(_ text: String, _ color: NSColor) -> NSAttributedString {
        NSAttributedString(string: text, attributes: [.font: Self.smallFont, .foregroundColor: color])
    }

    private static let smallFont = NSFont.menuFont(ofSize: NSFont.smallSystemFontSize)

    /// A menu item does not break a long text by itself. Four lines at most: the window has the full text.
    static func wrap(_ text: String) -> String {
        let string = NSAttributedString(string: text, attributes: [.font: smallFont])
        let setter = CTTypesetterCreateWithAttributedString(string)
        var (lines, start) = ([String](), 0)
        while start < string.length {
            let length = CTTypesetterSuggestLineBreak(setter, start, ToggleRow.width - 60)
            lines.append(string.attributedSubstring(from: NSRange(location: start, length: length)).string)
            start += length
        }
        return lines.prefix(4).joined(separator: "\n") + (lines.count > 4 ? "…" : "")
    }
}

private extension NSMenuItem {
    func setKey(_ key: String, _ modifiers: NSEvent.ModifierFlags) {
        (keyEquivalent, keyEquivalentModifierMask) = (key, modifiers)
    }
}

private extension NSView {
    /// The menu makes the view wider if another item needs more space.
    func fitMenu() {
        frame.size = fittingSize
        autoresizingMask = .width
    }
}
