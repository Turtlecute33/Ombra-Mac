import OmbraKit
import SwiftUI

@main enum Start {
    /// `BundleCheck` comes before SwiftUI and before the XPC session (DESIGN §8.2).
    static func main() {
        // Before the first menu: another program of the user could give "Quit and Disconnect" the key Command-Q (SE-13).
        NSMenuItem.usesUserKeyEquivalents = false
        guard let alert = BundleCheck.alert() else { return OmbraApp.main() }
        NSApplication.shared.setActivationPolicy(.accessory)
        NSApp.activate()
        let window = NSAlert()
        window.messageText = alert.title
        window.informativeText = alert.text
        window.addButton(withTitle: Texts.quit)
        window.runModal()
    }
}

struct OmbraApp: App {
    @NSApplicationDelegateAdaptor private var delegate: AppDelegate
    @Environment(\.openWindow) private var openWindow

    var body: some Scene {
        // The status menu needs it while no window is open.
        let _ = delegate.openScene = { [openWindow] in openWindow(id: "main") }
        Window(Texts.appName, id: "main") {
            RootView()
                // The two columns of Connection need this width (UI 0.3).
                .frame(minWidth: 860, minHeight: 600)
                .background(WindowReader(onWindow: delegate.windowMade))
                .environment(delegate.app).environment(delegate.navigator).environment(delegate.preferences)
        }
        .defaultSize(width: 920, height: 700)
        .windowResizability(.contentMinSize)
        .windowToolbarStyle(.unified)
        // The delegate opens it: not at a login, and always at a start by hand (UI 2.2).
        .defaultLaunchBehavior(.suppressed)
        .restorationBehavior(.disabled)
        .commands { MainCommands(delegate: delegate) }
    }
}

/// Gives the window that SwiftUI makes for the view.
private struct WindowReader: NSViewRepresentable {
    let onWindow: (NSWindow) -> Void

    func makeNSView(context: Context) -> Reader { Reader(onWindow: onWindow) }
    func updateNSView(_ view: Reader, context: Context) {}

    final class Reader: NSView {
        private let onWindow: (NSWindow) -> Void

        init(onWindow: @escaping (NSWindow) -> Void) {
            self.onWindow = onWindow
            super.init(frame: .zero)
        }

        @available(*, unavailable) required init?(coder: NSCoder) { fatalError("no archive has this view") }

        override func viewDidMoveToWindow() { if let window { onWindow(window) } }
    }
}
