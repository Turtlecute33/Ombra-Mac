import OmbraKit
import SwiftUI

/// Pictures of the real pages in each state for docs/screenshots, and docs/banner.png. All data is made up.
/// Use: swift run ombra-shots docs/screenshots
/// Names after the folder make only the pictures that start with them, without the banner.
///
/// Only the window server draws glass and the toolbar. So each window is on the desktop beside all screens, and the window server
/// gives its pixels. For a window of this process this needs no permission, but a user must be logged in at the screen. The status
/// menu, a tooltip and a notification are not in a picture (BP-8).
@main enum Shots {
    static func main() async throws {
        guard CommandLine.arguments.count > 1 else {
            print("Use: ombra-shots <folder> [<name> ...]")
            exit(2)
        }
        setlinebuf(stdout)
        let folder = URL(filePath: CommandLine.arguments[1])
        let names = CommandLine.arguments.dropFirst(2)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // The language and the formats of this Mac must not be in a picture.
        UserDefaults.standard.setVolatileDomain(["AppleLocale": "en_GB", "AppleLanguages": ["en"]],
                                                forName: UserDefaults.argumentDomain)
        // The tool has no bundle, and the page About shows the version of the app.
        let info = NSDictionary(contentsOf: Scene.root.appending(path: "Resources/Info.plist"))
        let version = "CFBundleShortVersionString"
        (CFBundleGetInfoDictionary(CFBundleGetMainBundle()) as NSDictionary? as? NSMutableDictionary)?[version] = info?[version]
        NSApplication.shared.setActivationPolicy(.accessory)
        NSApp.applicationIconImage = NSImage(contentsOf: Scene.root.appending(path: "Resources/AppIcon.icns"))
        // SwiftUI makes the elements for `press` only for a client of accessibility. The normal call is deprecated.
        NSApp.perform(NSSelectorFromString("accessibilitySetValue:forAttribute:"), with: true, with: "AXEnhancedUserInterface")

        for scene in Scene.all where names.isEmpty || names.contains(where: scene.name.hasPrefix) {
            for (name, appearance) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)] {
                let file = folder.appending(path: "\(scene.name)-\(name).jpg")
                // A PNG of the same picture has three times the size.
                try data(await scene.picture(appearance), .jpeg, [.compressionFactor: 0.5]).write(to: file)
                print(file.lastPathComponent)
            }
        }
        guard names.isEmpty else { return }
        let banner = try await Banner(front: Scene.banner.front.picture(.aqua), back: Scene.banner.back.picture(.darkAqua))
        guard let image = ImageRenderer(content: banner).cgImage else { throw CocoaError(.fileWriteUnknown) }
        try data(image, .png).write(to: folder.deletingLastPathComponent().appending(path: "banner.png"))
        print("banner.png")
    }

    /// The profile of the screen of this Mac must not be in the file.
    private static func data(_ image: CGImage, _ type: NSBitmapImageRep.FileType,
                             _ properties: [NSBitmapImageRep.PropertyKey: Any] = [:]) throws -> Data {
        guard let data = NSBitmapImageRep(cgImage: image).converting(to: .sRGB, renderingIntent: .default)?
            .representation(using: type, properties: properties) else { throw CocoaError(.fileWriteUnknown) }
        return data
    }
}

/// Two windows on the brand colour, 1600 x 800, for the README.
private struct Banner: View {
    let front, back: CGImage

    var body: some View {
        ZStack {
            Color { _ in Palette.brand }
            // The windows are 710 pt wide here, so they do not cover each other.
            window(back).offset(x: 365, y: 20)
            window(front).offset(x: -365, y: -20)
        }
        .frame(width: 1600, height: 800)
    }

    private func window(_ image: CGImage) -> some View {
        Image(decorative: image, scale: 1).resizable().interpolation(.high).scaledToFit().frame(height: 540)
            .shadow(color: .black.opacity(0.35), radius: 30, y: 16)
    }
}

extension Scene {
    /// Four minutes after the last answer of the API in the fixture.
    private static let now = Date(timeIntervalSince1970: 1_798_000_240)

    func picture(_ appearance: NSAppearance.Name) async throws -> CGImage {
        let preferences = Preferences(defaults: Defaults(["loginAsked": isLoginAsked, "donateAfter": donateAfter]),
                                      now: { Self.now })
        let client = FakeClient(answers: try answers(), isLost: isLost)
        let app = AppModel(client: client, preferences: preferences, hasHomebrew: hasHomebrew, sleep: { [isLate] time in
            if time > .seconds(1) && !isLate { try await Task.sleep(for: .seconds(3600)) }
        }, now: { Self.now })
        let navigator = Navigator(app: app, preferences: preferences, actions: Navigator.Actions(
            openWindow: {}, openURL: { _ in }, openVPNSettings: {}, copy: { _ in }, saveDiagnostics: {}))
        navigator.section = section
        app.open()

        // Of the full app: a spinner does not use the appearance of its window.
        NSApp.appearance = NSAppearance(named: appearance)
        let left = (NSScreen.screens.map(\.frame.minX).min() ?? 0) - 2000
        let frame = CGRect(x: left, y: 0, width: width, height: height)
        // Glass shows what is behind it, and this must not be the desktop of this Mac.
        let back = ShotWindow(contentRect: frame.insetBy(dx: -200, dy: -200), styleMask: .borderless, backing: .buffered,
                              defer: false)
        let window = ShotWindow(contentRect: frame, styleMask: [.titled, .closable, .miniaturizable, .resizable,
                                                                .fullSizeContentView], backing: .buffered, defer: false)
        let view = NSHostingView(rootView: (page ?? AnyView(RootView()))
            .disclosureGroupStyle(Opened(isOpen: isOpen))
            .environment(app).environment(navigator).environment(preferences)
            // Not the values of this Mac.
            .environment(\.readService) { [installed, status, hasHomebrew] app in
                ServiceText(state: app.state, lastWanted: app.lastWanted, installed: installed, running: "1", status: status,
                            filterState: app.lastWanted ? "pf" : nil, hasHomebrew: hasHomebrew)
            })
        view.sceneBridgingOptions = .all
        view.sizingOptions = []
        [back, window].forEach { $0.isReleasedWhenClosed = false }
        window.contentView = view
        window.toolbarStyle = .unified
        [back, window].forEach { $0.orderFrontRegardless() }
        defer { [window, back].forEach { $0.close() } }
        window.becomeMain()
        window.becomeKey()
        // The fake service answers, the page has its layout, and G1 waits 0.4 s.
        try await Task.sleep(for: .milliseconds(500))
        if let text {
            window.makeFirstResponder(window.views.first { ($0 as? NSTextField)?.isEditable == true })
            (window.firstResponder as? NSTextView)?.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
        }
        act(app, navigator)
        client.answers.merge(try lateAnswers()) { $1 }
        for label in press {
            try await Task.sleep(for: .milliseconds(300))
            let views = window.views.filter { !pressesToolbar || $0.isInToolbar }
            let elements = views.reduce(into: Set()) { $0.formUnion(Self.elements(label, in: $1)) }
            guard !elements.isEmpty else { throw CocoaError(.featureUnsupported, userInfo: ["label": label]) }
            elements.forEach { $0.perform(#selector(NSAccessibilityProtocol.accessibilityPerformPress)) }
        }
        try await Task.sleep(for: .milliseconds(500))
        // A popover or a dialog is in front of the window.
        return try image(of: NSApp.windows.filter { $0.isVisible && $0 != back && $0 != window } + [window])
    }

    /// `CGWindowListCreateImageFromArray` is in macOS 27, but the SDK does not declare it for Swift any more. `ScreenCaptureKit`
    /// would ask for the permission to record the screen. The first window is in front.
    private func image(of windows: [NSWindow]) throws -> CGImage {
        typealias Create = @convention(c) (CGRect, CFArray, UInt32) -> Unmanaged<CGImage>?
        var numbers = windows.map { UnsafeRawPointer(bitPattern: $0.windowNumber) }
        guard let create = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImageFromArray"),
              let list = CFArrayCreate(nil, &numbers, numbers.count, nil),
              let image = unsafeBitCast(create, to: Create.self)(.null, list, CGWindowImageOption.boundsIgnoreFraming.rawValue)
        else { throw CocoaError(.fileReadUnknown) }
        return image.takeRetainedValue()
    }

    /// The elements with this accessibility label, for a press: the views keep some states for themselves. A text can have the
    /// label too, and a press does nothing there. The label of a switch is the text next to it. The elements of SwiftUI have the functions of `NSAccessibilityProtocol` without
    /// its name.
    private static func elements(_ label: String, in element: NSObject) -> Set<NSObject> {
        func value(_ name: Selector) -> Any? {
            element.responds(to: name) ? element.perform(name)?.takeUnretainedValue() : nil
        }
        if value(#selector(NSAccessibilityProtocol.accessibilityLabel)) as? String == label { return [element] }
        if let title = (element as? NSSwitch)?.accessibilityTitleUIElement() as? NSObject,
           title.perform(#selector(NSAccessibilityProtocol.accessibilityValue))?.takeUnretainedValue() as? String == label {
            return [element]
        }
        let children = value(#selector(NSAccessibilityProtocol.accessibilityChildren)) as? [NSObject] ?? []
        // Each view of the window comes by itself.
        return children.filter { !($0 is NSView) }.reduce(into: []) { $0.formUnion(elements(label, in: $1)) }
    }
}

/// A press on a `DisclosureGroup` does nothing here, so this style opens the groups.
private struct Opened: DisclosureGroupStyle {
    let isOpen: Bool

    func makeBody(configuration: Configuration) -> some View {
        DisclosureGroup(isExpanded: .constant(isOpen)) { configuration.content } label: { configuration.label }
        .disclosureGroupStyle(.automatic)
    }
}

private extension NSView {
    var all: [NSView] { [self] + subviews.flatMap(\.all) }
    var isInToolbar: Bool { className.contains("Toolbar") || superview?.isInToolbar == true }
}

/// It has the look of the front window, also beside the screen.
private final class ShotWindow: NSWindow {
    /// With the title and the toolbar.
    var views: [NSView] { contentView?.superview?.all ?? [] }
    override var isKeyWindow: Bool { true }
    /// Not the pointer of the user: it would light the row or the tab below it.
    override var mouseLocationOutsideOfEventStream: NSPoint { NSPoint(x: -10_000, y: -10_000) }
    override var isMainWindow: Bool { true }
    override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect { frame }
}

/// `Preferences` stores nothing on this Mac with it. Only the main actor uses it.
private nonisolated final class Defaults: UserDefaults, @unchecked Sendable {
    private let values: [String: Any]

    init(_ values: [String: Any]) {
        self.values = values
        // `nil` is the normal domain, which always exists.
        super.init(suiteName: nil)!
    }

    override func object(forKey key: String) -> Any? { values[key] }
    override func set(_ value: Any?, forKey key: String) {}
    override func set(_ value: Bool, forKey key: String) {}
}

private final class FakeClient: DaemonClient {
    var answers: [Command: DaemonMessage]
    private let isLost: Bool
    private var pushes: AsyncStream<DaemonMessage>.Continuation?
    private var polls = 0

    init(answers: [Command: DaemonMessage], isLost: Bool) { (self.answers, self.isLost) = (answers, isLost) }

    func open() -> AsyncStream<DaemonMessage> {
        let (stream, continuation) = AsyncStream.makeStream(of: DaemonMessage.self)
        pushes = continuation
        return stream
    }

    /// Without an answer, the app waits as for a service that hangs.
    func send(_ request: Request) async -> DaemonMessage? {
        if var answer = answers[request.cmd], request != .traffic || polls < 2 {
            if request == .traffic {
                // Two answers with one second between them give the rates.
                answer.ms? += 1000 * polls
                answer.up? += 84_000 * polls
                answer.down? += 1_200_000 * polls
                polls += 1
            } else if request == .hello && isLost {
                answers[.hello] = nil
                pushes?.finish()
            }
            return answer
        }
        try? await Task.sleep(for: .seconds(3600))
        return nil
    }

    func close() { pushes?.finish() }
}
