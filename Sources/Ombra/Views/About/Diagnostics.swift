import AppKit
import OmbraKit
import SwiftUI

/// One text file at a place that the user chooses (UI 9.2). Ombra sends it nowhere.
enum Diagnostics {
    /// Asks for the place of the file. `option`: the label of the check box, which is off. Nil: no check box. The tests have
    /// another one.
    typealias Panel = (_ name: String, _ option: String?, _ window: NSWindow?) async -> (file: URL, hasOption: Bool)?

    private static var isOpen = false

    /// For the menus and a notice, which have no place for an error: it shows as an alert. `window`: the panel is a sheet of it.
    /// Nil: only the panel, without a window.
    static func save(app: AppModel, window: NSWindow?) async {
        guard let failure = await failure(app: app, window: window) else { return }
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = failure
        if let window { await alert.beginSheetModal(for: window) } else {
            // A modal window in a job of the main queue stops all other jobs, so also the model.
            await withCheckedContinuation { done in
                RunLoop.main.perform { MainActor.assumeIsolated { alert.runModal(); done.resume() } }
            }
        }
    }

    /// Nil: the file is there, or the user cancelled.
    static func failure(app: AppModel, window: NSWindow?, panel: Panel = savePanel) async -> String? {
        guard !isOpen else { return nil }
        isOpen = true
        defer { isOpen = false }
        let noAnswer = Texts.diagnosticsFailed(Texts.noAnswer)
        guard var log = await app.diagnostics(detailed: false) else { return noAnswer }
        // The daemon gives the second log only to the user who logged in.
        let hasDetails = app.state?.settings.detailedLog == true && app.state?.canUseDetails == true
        let option = hasDetails ? Texts.detailedLogInclude : nil
        guard let choice = await panel(Texts.diagnosticsFile, option, window) else { return nil }
        // Only now: the user must choose the second log each time.
        if choice.hasOption {
            guard let detailed = await app.diagnostics(detailed: true) else { return noAnswer }
            log = detailed
        }
        do {
            try Data(text(log).utf8).write(to: choice.file, options: .atomic)
            return nil
        } catch {
            return Texts.diagnosticsFailed(error.localizedDescription)
        }
    }

    /// The daemon does not know the first two lines.
    static func text(_ log: String) -> String {
        "\(Texts.appName) \(Texts.version)\nmacOS \(ProcessInfo.processInfo.operatingSystemVersionString)\n\n\(log)"
    }

    private static func savePanel(_ name: String, _ option: String?, _ window: NSWindow?) async -> (file: URL, hasOption: Bool)? {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = name
        panel.allowedContentTypes = [.plainText]
        let box = NSButton(checkboxWithTitle: option ?? "", target: nil, action: nil)
        if option != nil { panel.accessoryView = accessory(box) }
        NSApp.activate()
        let answer = if let window { await panel.beginSheetModal(for: window) } else { await panel.begin() }
        return answer == .OK ? panel.url.map { ($0, box.state == .on) } : nil
    }

    private static func accessory(_ box: NSButton) -> NSView {
        let view = NSStackView(views: [box])
        view.edgeInsets = NSEdgeInsets(top: 10, left: 20, bottom: 10, right: 20)
        view.frame.size = view.fittingSize
        return view
    }
}

/// "Save Diagnostics…" on a page, with its error below it. The page gives the style.
struct DiagnosticsButton: View {
    @Environment(AppModel.self) private var app
    var title = Texts.saveDiagnostics
    @ViewState private var failure: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button(title) {
                failure = nil
                Task { failure = await Diagnostics.failure(app: app, window: NSApp.mainWindow) }
            }
            .disabled(app.state == nil)
            .help(Texts.Help.diagnostics)
            if let failure { ErrorNote(text: failure) }
        }
    }
}
