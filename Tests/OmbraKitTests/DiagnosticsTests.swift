import AppKit
import Testing
@testable import Ombra
@testable import OmbraKit

/// "Save Diagnostics…" (UI 9.2) with a panel that the test answers.
@Suite(.timeLimit(.minutes(1)), .serialized) struct DiagnosticsTests {
    let client = FakeClient()
    let app: AppModel
    /// Its own folder, which goes away after the test.
    let folder = FileManager.default.temporaryDirectory.appending(path: "ombra-test-\(UUID().uuidString)")

    init() async throws {
        let preferences = Preferences(defaults: MemoryDefaults())
        app = AppModel(client: client, preferences: preferences, sleep: FakeClock().sleep)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    final class Asked { var names: [String] = [], options: [String?] = [] }

    /// The error, and what the panel had. `option`: the user sets the check box.
    func save(isDetailed: Bool, isMine: Bool = true, option: Bool = false, to file: URL?) async -> (error: String?, asked: Asked) {
        app.open()
        await settle()
        client.answer(DaemonMessage(ok: true, state: .sample("off") {
            $0.settings.detailedLog = isDetailed
            $0.account?.mine = isMine
        }))
        await settle()
        let asked = Asked()
        async let error = Diagnostics.failure(app: app, window: nil) { @MainActor name, option_, _ in
            asked.names.append(name)
            asked.options.append(option_)
            return file.map { ($0, option) }
        }
        for text in ["normal log\n", "detailed log\n"] {
            await settle()
            client.answer(DaemonMessage(ok: true, text: text), to: .log)
        }
        return (await error, asked)
    }

    /// EX-192 and EX-160.
    @Test func theFileHasTheTwoVersionsAndTheLog() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appending(path: "file.txt")
        let system = "macOS \(ProcessInfo.processInfo.operatingSystemVersionString)"
        for (isDetailed, option, log) in [(false, false, "normal log\n"), (true, false, "normal log\n"), (true, true, "detailed log\n")] {
            let (error, asked) = await save(isDetailed: isDetailed, option: option, to: file)
            #expect(error == nil && asked.names == ["Ombra Diagnostics.txt"])
            #expect(asked.options == [isDetailed ? "Include the detailed log. It has addresses and places." : nil])
            #expect(try String(contentsOf: file, encoding: .utf8) == "Ombra \(Texts.version)\n\(system)\n\n\(log)")
            // The user must choose the second log each time.
            #expect(client.sent.filter { $0.cmd == .log }.last == .log(detailed: option))
            app.sessionChanged(isActive: false)
            app.sessionChanged(isActive: true)
        }
    }

    /// DESIGN §5.11: the daemon gives the detailed log only to the user who logged in. Another user of this Mac gets no check box
    /// for it, and the file has the normal log.
    @Test func aUserWhoDidNotLogInHasNoCheckBoxForTheDetailedLog() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appending(path: "file.txt")
        let (error, asked) = await save(isDetailed: true, isMine: false, to: file)
        #expect(error == nil && asked.options == [nil])
        #expect(client.sent.filter { $0.cmd == .log } == [.log(detailed: false)])
        #expect(try String(contentsOf: file, encoding: .utf8).hasSuffix("\n\nnormal log\n"))
        let state = DaemonState.sample("off") { $0.account?.mine = false }
        #expect(!state.canUseDetails && DaemonState.sample("off") { $0.account?.loggedIn = false }.canUseDetails)
    }

    /// EX-186.
    @Test func aFileThatCannotBeSavedHasAText() async throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.setAttributes([.posixPermissions: 0o500], ofItemAtPath: folder.path)
        let (error, _) = await save(isDetailed: false, to: folder.appending(path: "file.txt"))
        let text = try #require(error)
        #expect(text.hasPrefix("Ombra could not save the file. ") && text.count > 40)
        #expect(!FileManager.default.fileExists(atPath: folder.appending(path: "file.txt").path))
        // A cancel is no error.
        app.sessionChanged(isActive: false)
        app.sessionChanged(isActive: true)
        #expect(await save(isDetailed: false, to: nil).error == nil)
        // Without a session.
        app.sessionChanged(isActive: false)
        #expect(await Diagnostics.failure(app: app, window: nil) { _, _, _ in nil }
            == "Ombra could not save the file. No answer from the Ombra service.")
    }
}
