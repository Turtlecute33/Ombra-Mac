import Foundation
import Testing
@testable import OmbraKit

/// Rules for the code that no other test can see: a view cannot run here. Each one looks for a line that must be there, or for one
/// that must not.
@Suite struct SourceTests {
    static let root = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../Sources").standardizedFileURL

    /// The lines of a file without comments and without the space at the start, by the name of the file.
    static func files(_ target: String) throws -> [String: [String]] {
        let folder = root.appending(path: target)
        let files = try #require(FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil))
            .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" }
        return try Dictionary(uniqueKeysWithValues: files.map { file in
            let lines = try String(contentsOf: file, encoding: .utf8).split(separator: "\n")
                .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.hasPrefix("//") }
            return (file.lastPathComponent, lines)
        })
    }

    static func lines(_ file: String) throws -> [String] { try #require(files("Ombra")[file]) }

    /// AN-4 and AN-8. The number leaves the memory of a view when the view goes, and only the owner of the account has its controls.
    /// SwiftUI cancels only the task of `.task`, so no other task may ask for the number.
    @Test func eachPageForgetsTheNumber() throws {
        for (file, line) in [
            ("AccountView.swift", ".onDisappear { access.end() }"),
            ("AccountView.swift", "if account.mine { number }"),
            ("NewAccountView.swift", ".onDisappear { number = nil }"),
            ("NewAccountView.swift", ".task(id: tries) { await load() }"),
            ("NewAccountView.swift", "guard !Task.isCancelled else { return }"),
            ("LoginView.swift", ".onDisappear { number = \"\" }"),
            ("LoginView.swift", "if error == nil || error == .invalidAccount { number = \"\" }"),
            // Not for the other devices of the user.
            ("AccountAccess.swift", "pasteboard.prepareForNewContents(with: .currentHostOnly)"),
        ] {
            #expect(try Self.lines(file).count { $0 == line } == 1, "\(file) needs: \(line)")
        }
        let loads = try Self.lines("NewAccountView.swift").filter { $0.contains("load()") }
        #expect(loads.count == 2, "\(loads)")
    }

    /// SE-8 and AN-6. `.textSelection` counts for all texts inside a view, so only the views without a secret have it.
    @Test func theNumberCannotBeSelectedAndTheOtherValuesCan() throws {
        let files = try Self.files("Ombra")
        let selectable = files.filter { $0.value.contains { $0.contains(".textSelection(.enabled)") } }.keys
        // EX-28: the values of the servers, the commands for Terminal and the licences.
        #expect(selectable.sorted() == ["LicencesView.swift", "ServerInfo.swift", "ServiceView.swift"])
        #expect(files.values.joined().count { $0.contains("textSelection") } == 4)
        #expect(files["AccountView.swift"]?.contains(".textSelection(.disabled)") == true)
        #expect(files["ServerInfo.swift"]?.contains("value().textSelection(.enabled)") == true)
        #expect(files["ServiceView.swift"]?.contains { $0.hasPrefix("Text(verbatim: text)") && $0.contains(".textSelection(.enabled)") }
            == true)
    }

    /// EX-103. macOS and other programs offer to store what the user types into a field for a password.
    @Test func theFieldForTheNumberIsNoPasswordField() throws {
        for (file, lines) in try Self.files("Ombra") {
            #expect(!lines.contains { $0.contains("textContentType") || $0.contains("SecureField") }, "\(file)")
        }
        #expect(try Self.lines("LoginView.swift").contains(".autocorrectionDisabled()"))
    }

    /// AN-9. The daemon has the log. The app writes nothing that macOS keeps.
    @Test func theAppWritesNoLog() throws {
        let words = /\b(print|debugPrint|NSLog|os_log|Logger|dump|fatalError|preconditionFailure)\(/
        for (file, lines) in try Self.files("Ombra").merging(Self.files("OmbraKit"), uniquingKeysWith: { $0 + $1 }) {
            // The only end of the process has a fixed text.
            let found = lines.filter { $0.contains(words) && !$0.contains("fatalError(\"no archive has this view\")") }
            #expect(found.isEmpty, "\(file): \(found)")
        }
    }

    /// Each text comes from the kit, where the tests and UI part 11 can see it. A view has names of symbols, and signs between
    /// two values.
    @Test func noViewHasATextOfItsOwn() throws {
        let text = /(Text\(|Text\(verbatim: |help\(|[ (](help|detail|value|label|text|note|lockFailed): |Button\(|Label\(|Toggle\(|Picker\(|title: |accessibility(Label|Value|Hint)\()"([^"]*)"/
        for (file, lines) in try Self.files("Ombra") {
            for line in lines {
                for match in line.matches(of: text) {
                    // Without the values, only signs are left.
                    let rest = String(match.4).replacing(/\\\([^)]*\)+/, with: "")
                    #expect(!rest.contains { $0.isLetter }, "\(file): \(line)")
                }
            }
        }
    }

    /// DESIGN §8.4.
    @Test func noViewHasAConditionOnThePhase() throws {
        for (file, lines) in try Self.files("Ombra/Views") {
            #expect(!lines.contains { $0.contains(/state\??\.phase/) }, "\(file)")
        }
    }

    /// AP-14 and AN-3: the lines above the gate pages. The kit has their texts and conditions.
    @Test func eachGatePageHasItsLines() throws {
        let root = try Self.lines("RootView.swift")
        let gate = try #require(root.firstIndex { $0.hasPrefix("private func gate(") })
        #expect(root[gate...].prefix(4).contains("StateBar()"))
        for page in ["LoadingPage()", "ServiceView()", "LoginItemPage()", "LoginView()", "NewAccountView()"] {
            #expect(root.contains { $0.hasSuffix("gate { \(page) }") }, "\(page)")
        }
        #expect(try Self.lines("LoginView.swift").contains("if app.hasFailedLogout {"))
        #expect(try Self.lines("ServiceView.swift").contains("if let error = app.serviceError { ErrorNote(text: error) }"))
    }

    /// AP-22: the check boxes, and a radio button if one comes back. A new one needs the tint too.
    @Test func eachCheckMarkHasItsOwnFill() throws {
        let lines = try Self.files("Ombra").values.joined()
        let boxes = lines.count { $0.contains("toggleStyle(.checkbox)") || $0.contains("pickerStyle(.radioGroup)") }
        #expect(boxes == 2 && lines.count { $0.contains(".tint(.ombraCheck)") } == boxes)
    }

    /// The button of Account calls the one function that shows the error, and it is next to the time that it makes new (AP-23).
    /// Connection asks for an empty list at each visit (AP-24).
    @Test func theRequestsOfThePagesHaveTheirPlace() throws {
        let refreshes = try Self.files("Ombra").filter { $0.value.contains { $0.contains("refresh(.account)") } }
        #expect(refreshes.keys.sorted() == ["AccountView.swift"])
        #expect(try Self.lines("AccountView.swift").count { $0.contains("refresh(.account)") } == 1)
        #expect(try Self.lines("AccountView.swift").contains("AccountStatus(account: app.account, error: refreshError) { refreshButton }"))
        #expect(try Self.lines("ConnectionView.swift").contains(".onAppear { app.locationsShown() }"))
    }

    /// UI 2.1: the tabs and the main button fit into the toolbar of the smallest window, and the two columns of Connection fit
    /// into the window: the hero, the cards of 440 pt, the space between them and the edges. The pictures show it at 860 pt.
    @Test func theSmallestWindowHasSpaceForTheTabsAndTheMainButton() throws {
        #expect(try Self.lines("OmbraApp.swift").contains(".frame(minWidth: 860, minHeight: 600)"))
        #expect(try Self.lines("OmbraApp.swift").contains(".defaultSize(width: 920, height: 700)"))
        #expect(try Self.lines("ConnectionView.swift").contains("cards.frame(width: 440)"))
        // A frame that macOS stored for an older layout is not used.
        #expect(try Self.lines("AppDelegate.swift").contains("static let frameName = \"main-920x700\""))
        #expect(try Self.lines("RootView.swift").contains("ToolbarItem(placement: .principal) { SectionTabs() }"))
    }

    /// UI 2.5. One more item moves the tabs, and a long one takes them out of the toolbar. So only the root has items, and the
    /// tab of Account has only a dot for its badge: each tab has the width of the longest one.
    @Test func theToolbarIsTheSameInEachSection() throws {
        let files = try Self.files("Ombra")
        #expect(files.filter { $0.value.contains { $0.contains("ToolbarItem(") || $0.contains(".searchable(") } }.keys.sorted()
            == ["RootView.swift"])
        #expect(files.values.joined().count { $0.contains("ToolbarItem(") } == 2)
        let tabs = try Self.lines("SectionTabs.swift")
        #expect(tabs.contains("static let sections: [Navigator.Section] = [.connection, .location, .account, .settings]"))
        #expect(tabs.contains { $0.hasPrefix("Text(verbatim: badge == nil ? section.title : ") && !$0.contains("badge.text") })
    }

    /// Help and About have no tab, so each one has the way back, and Settings has the way to them.
    @Test func helpAndAboutHaveTheWayBack() throws {
        let root = try Self.lines("RootView.swift")
        #expect(root.contains("case .help: HelpView().safeAreaBar(edge: .top) { back }"))
        #expect(root.contains("case .about: AboutView().safeAreaBar(edge: .top) { back }"))
        #expect(root.contains("BackBar(title: Navigator.Section.settings.title) { navigator.section = .settings }"))
        let settings = try Self.lines("SettingsView.swift")
        #expect(settings.contains {
            $0.hasPrefix("ButtonRow(title: Navigator.Section.help.title") && $0.hasSuffix("{ navigator.show(.help) }")
        })
        #expect(settings.contains { $0.hasPrefix("ButtonRow(title: Texts.menuAbout") && $0.hasSuffix("{ navigator.show(.about) }") })
        // Each page behind a row of Settings has the way back to the overview.
        #expect(settings.contains(".safeAreaBar(edge: .top) { BackBar(title: Navigator.Section.settings.title) { page = nil } }"))
    }
}
