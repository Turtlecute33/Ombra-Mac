import AppKit
import LocalAuthentication
import Testing
@testable import Ombra
@testable import OmbraKit

/// The visit of Account and the clipboard (DESIGN §8.9, UI 7.4).
@Suite(.timeLimit(.minutes(1))) final class AccountAccessTests {
    /// A Mac with a prompt that the test answers.
    final class FakeOwner: OwnerCheck {
        var readiness = OwnerReadiness.ready
        private(set) var reasons: [String] = []
        private var prompt: CheckedContinuation<Void, any Error>?

        func ask(_ reason: String) async throws {
            reasons.append(reason)
            try await withCheckedThrowingContinuation { prompt = $0 }
        }

        func answer(_ error: (any Error)? = nil) async {
            if let error { prompt?.resume(throwing: error) } else { prompt?.resume() }
            prompt = nil
            await settle()
        }
    }

    /// What the page and the app outside of it get.
    final class Result {
        var isActive = true
        var error: String?
        var pages: [String] = []
    }

    /// Made up, as in the fixture.
    static let number = "12345678901234567895"

    let client = FakeClient()
    let clock = FakeClock()
    let owner = FakeOwner()
    let result = Result()
    /// Not the clipboard of this Mac.
    let pasteboard = NSPasteboard.withUniqueName()
    let center = NotificationCenter()
    let centers = AccountAccess.Centers(app: NotificationCenter(), workspace: NotificationCenter(), system: NotificationCenter())
    let clipboard: NumberClipboard
    let access: AccountAccess
    let app: AppModel
    let navigator: Navigator

    init() {
        let preferences = Preferences(defaults: MemoryDefaults())
        preferences.loginAsked = true
        clipboard = NumberClipboard(pasteboard: pasteboard, center: center, sleep: clock.sleep)
        access = AccountAccess(owner: owner, clipboard: clipboard, centers: centers, isActive: { [result] in result.isActive },
                               sleep: clock.sleep)
        app = AppModel(client: client, preferences: preferences, hasHomebrew: true, sleep: FakeClock().sleep)
        navigator = Navigator(app: app, preferences: preferences, actions: Navigator.Actions(
            openWindow: {}, openURL: { [result] in result.pages.append($0.absoluteString) }, openVPNSettings: {}, copy: { _ in },
            saveDiagnostics: {}))
    }

    isolated deinit { pasteboard.releaseGlobally() }

    func start(_ state: DaemonState = .sample("off")) async throws {
        app.open()
        await settle()
        var hello: DaemonMessage = try Fixture.decode("replies", "hello")
        hello.state = state
        client.answer(hello)
        await settle()
    }

    /// A click. The prompt and the daemon still wait after it.
    func use(_ use: AccountAccess.Use) async {
        Task { result.error = await access.use(use, app: app, navigator: navigator) }
        await settle()
    }

    func answerNumber() async {
        client.answer(DaemonMessage(number: AccountNumber(Self.number)), to: .accountNumber)
        await settle()
    }

    func show() async {
        await use(.show)
        await owner.answer()
        await answerNumber()
    }

    var requests: Int { client.sent.count { $0 == .accountNumber } }

    @Test func onePromptOpensTheNumberForOneVisit() async throws {
        try await start()
        await use(.show)
        // Nothing asks the daemon before the user answered.
        #expect(owner.reasons == ["use your account number"] && requests == 0 && access.isBusy)
        await owner.answer()
        await answerNumber()
        #expect(access.number == Self.number && !access.isBusy)
        access.hide()
        #expect(access.number == nil)
        await use(.show)
        await answerNumber()
        #expect(access.number == Self.number && owner.reasons.count == 1 && result.error == nil)
    }

    @Test func aCopyAndAPageDoNotKeepTheNumber() async throws {
        try await start()
        await show()
        await use(.copy)
        await answerNumber()
        #expect(access.number == nil && pasteboard.string(forType: .string) == Self.number)
        await use(.show)
        await answerNumber()
        await use(.open(.payments))
        await answerNumber()
        #expect(access.number == nil && result.pages == ["https://obscura.com/pay#account_id=\(Self.number)"])
        #expect(owner.reasons.count == 1)
    }

    /// The first two are the section or window, and another app in front. The third is the clock.
    @Test(arguments: 0..<3) func afterTheEndOfAVisitTheNumberIsGoneAndTheNextUseAsks(way: Int) async throws {
        try await start()
        await show()
        switch way {
        case 0: access.end()
        case 1: access.appLeft()
        default:
            await clock.advance(by: .seconds(119))
            #expect(access.number != nil)
            await clock.advance(by: .seconds(1))
        }
        #expect(access.number == nil)
        await use(.show)
        #expect(owner.reasons.count == 2 && access.number == nil && requests == 1)
    }

    /// SE-9 and AN-4: another app in front, the sleep of the display, another user at the screen, and the lock of the screen.
    @Test(arguments: 0..<4) func eachEventOutsideOfThePageEndsTheVisit(event: Int) async throws {
        let (center, name): (NotificationCenter, Notification.Name) = [
            (centers.app, NSApplication.didResignActiveNotification), (centers.workspace, NSWorkspace.screensDidSleepNotification),
            (centers.workspace, NSWorkspace.sessionDidResignActiveNotification),
            (centers.system, .init("com.apple.screenIsLocked")),
        ][event]
        try await start()
        await show()
        #expect(access.number != nil)
        center.post(name: name, object: nil)
        await settle()
        #expect(access.number == nil)
        // During the prompt, only the prompt itself can be the reason for another app in front.
        await use(.show)
        #expect(owner.reasons.count == 2)
        center.post(name: name, object: nil)
        await settle()
        await owner.answer()
        #expect(requests == (event == 0 ? 2 : 1) && access.number == nil)
        await answerNumber()
        access.end()
        // The same for the prompt of a delete.
        Task { result.error = await access.delete(app: app) }
        await settle()
        center.post(name: name, object: nil)
        await settle()
        await owner.answer()
        #expect(client.sent.contains(.deleteAccount) == (event == 0) && result.error == nil)
    }

    /// The page uses the events of macOS, and the prompt of macOS.
    @Test func withoutOtherValuesTheVisitUsesMacOS() {
        let access = AccountAccess(clipboard: clipboard)
        #expect(access.owner is MacOwner)
        let centers = AccountAccess.Centers()
        #expect(centers.app === NotificationCenter.default && centers.workspace === NSWorkspace.shared.notificationCenter)
        #expect(centers.system === DistributedNotificationCenter.default())
    }

    @Test func theTimeOfAnEndedVisitDoesNotEndTheNextOne() async throws {
        try await start()
        await show()
        await clock.advance(by: .seconds(100))
        access.end()
        await show()
        await clock.advance(by: .seconds(60))
        #expect(access.number == Self.number)
    }

    @Test func anAnswerAfterTheEndOfTheVisitIsDropped() async throws {
        try await start()
        // The prompt.
        await use(.copy)
        access.end()
        await owner.answer()
        #expect(requests == 0 && !access.isBusy)
        // The daemon.
        for use in [AccountAccess.Use.show, .copy, .open(.configurations)] {
            await self.use(use)
            await owner.answer()
            access.end()
            await answerNumber()
        }
        #expect(requests == 3 && access.number == nil && result.pages.isEmpty && result.error == nil)
        #expect(pasteboard.string(forType: .string) == nil && !clipboard.hasNumber)
    }

    @Test func theTimeOfThePromptDoesNotEndTheVisit() async throws {
        try await start()
        await use(.show)
        result.isActive = false
        access.appLeft()
        await owner.answer()
        await clock.advance(by: .milliseconds(500))
        #expect(requests == 0)
        result.isActive = true
        await clock.advance(by: .milliseconds(100))
        await answerNumber()
        #expect(access.number == Self.number)
    }

    @Test func aSecondAfterThePromptOmbraMustBeTheActiveApp() async throws {
        try await start()
        await use(.show)
        result.isActive = false
        access.appLeft()
        await owner.answer()
        await clock.advance(by: .seconds(1))
        result.isActive = true
        await clock.advance(by: .seconds(1))
        #expect(requests == 0 && !access.isBusy && result.error == nil)
        await use(.show)
        #expect(owner.reasons.count == 2)
    }

    @Test(arguments: [
        LAError.Code.userCancel, .systemCancel, .appCancel, .authenticationFailed, .biometryLockout, .notInteractive,
    ])
    func withoutAProofNothingOpensAndOnlyAnErrorHasAText(code: LAError.Code) async throws {
        try await start()
        let isCancel = [.userCancel, .systemCancel, .appCancel].contains(code)
        await use(.show)
        await owner.answer(LAError(code))
        #expect(requests == 0 && access.number == nil && access.question == nil && !access.isBusy)
        #expect(result.error?.hasPrefix("macOS could not ask for Touch ID or your password. ") == (isCancel ? nil : true))
        await use(.copy)
        #expect(owner.reasons.count == 2)
    }

    /// The answer of macOS. It has the types of the real one.
    nonisolated final class FakeContext: LAContext {
        nonisolated(unsafe) var problem: NSError?
        nonisolated(unsafe) var calls: [String] = []

        override func canEvaluatePolicy(_ policy: LAPolicy, error: NSErrorPointer) -> Bool {
            if policy == .deviceOwnerAuthentication { calls.append("can") }
            error?.pointee = problem
            return problem == nil
        }

        override func evaluatePolicy(_ policy: LAPolicy, localizedReason: String,
                                     reply: @escaping @Sendable (Bool, (any Error)?) -> Void) {
            if policy == .deviceOwnerAuthentication { calls.append(localizedReason) }
            reply(problem == nil, problem)
        }
    }

    /// AN-1. The second one is what a program gets in a sandbox without the services of `LocalAuthentication`.
    @Test(arguments: [
        (nil, "ready"), (NSError(domain: NSCocoaErrorDomain, code: 4099), "error"),
        (NSError(domain: LAError.errorDomain, code: LAError.passcodeNotSet.rawValue), "no password"),
        (NSError(domain: NSCocoaErrorDomain, code: LAError.passcodeNotSet.rawValue), "error"),
        (NSError(domain: LAError.errorDomain, code: LAError.biometryNotAvailable.rawValue), "error"),
        (NSError(domain: LAError.errorDomain, code: LAError.notInteractive.rawValue), "error"),
        (NSError(domain: LAError.errorDomain, code: LAError.invalidContext.rawValue), "error"),
    ] as [(NSError?, String)])
    func onlyAMissingPasswordTakesThePromptAway(problem: NSError?, expected: String) {
        let context = FakeContext()
        context.problem = problem
        let readiness = switch MacOwner(context: { context }).readiness {
        case .ready: "ready"
        case .noPassword: "no password"
        case .error: "error"
        }
        #expect(readiness == expected && context.calls == ["can"])
    }

    /// AN-4: the prompt of macOS comes, and its error is an error.
    @Test func thePromptIsTheOneOfMacOS() async throws {
        var contexts: [FakeContext] = []
        let owner = MacOwner {
            contexts.append(FakeContext())
            return contexts.last ?? FakeContext()
        }
        try await owner.ask("use your account number")
        try await owner.ask("delete your account")
        // A used context can answer again without a prompt.
        #expect(contexts.map(\.calls) == [["use your account number"], ["delete your account"]])
        let refused = FakeContext()
        refused.problem = NSError(domain: LAError.errorDomain, code: LAError.userCancel.rawValue)
        await #expect(throws: (any Error).self) { try await MacOwner(context: { refused }).ask("use your account number") }
        #expect(type(of: MacOwner().context()) == LAContext.self)
    }

    /// AN-1. Nothing opens, nothing goes away, and no other dialog comes.
    @Test func withAnErrorBeforeThePromptNothingOpensAndNothingIsDeleted() async throws {
        try await start()
        owner.readiness = .error(NSError(domain: NSCocoaErrorDomain, code: 4099))
        for use in [AccountAccess.Use.show, .copy, .open(.payments)] {
            result.error = nil
            await self.use(use)
            #expect(result.error?.hasPrefix("macOS could not ask for Touch ID or your password. ") == true)
        }
        result.error = nil
        Task { result.error = await access.delete(app: app) }
        await settle()
        #expect(result.error?.hasPrefix("macOS could not ask for Touch ID or your password. ") == true)
        #expect(access.question == nil && access.number == nil && !access.isBusy && owner.reasons.isEmpty)
        #expect(client.sent == [.hello] && result.pages.isEmpty)
    }

    @Test func onlyAMacWithoutAPasswordGetsTheNormalDialog() async throws {
        try await start()
        owner.readiness = .noPassword
        await use(.open(.configurations))
        #expect(access.question == .open(.configurations) && requests == 0)
        // "Cancel", or the end of the visit.
        access.end()
        #expect(access.question == nil)
        // "Continue"
        Task { result.error = await access.proceed(.open(.configurations), app: app, navigator: navigator) }
        await settle()
        await answerNumber()
        #expect(result.pages == ["https://obscura.com/account/tunnels#account_id=\(Self.number)"] && owner.reasons.isEmpty)
        // One question for each visit.
        await use(.show)
        await answerNumber()
        #expect(access.number == Self.number && access.question == nil)
        // The dialog of the page was the question.
        Task { result.error = await access.delete(app: app) }
        await settle()
        #expect(client.sent.last == .deleteAccount && owner.reasons.isEmpty)
    }

    @Test func aRefusalOfTheDaemonHasAText() async throws {
        try await start()
        await use(.show)
        await owner.answer()
        client.answer(DaemonMessage(error: .other), to: .accountNumber)
        await settle()
        #expect(result.error == "Something went wrong. Try again." && access.number == nil && !access.isBusy)
    }

    @Test func aDeleteAsksAlsoInAVisitAndEndsIt() async throws {
        try await start()
        await show()
        Task { result.error = await access.delete(app: app) }
        await settle()
        #expect(owner.reasons == ["use your account number", "delete your account"] && access.number == nil)
        #expect(!client.sent.contains(.deleteAccount))
        await owner.answer()
        client.answer(DaemonMessage(error: .apiUnreachable), to: .deleteAccount)
        await settle()
        #expect(result.error == """
            Failed to delete account. Cannot reach the Obscura API. Check your connection and try again.
            """)
        await use(.show)
        #expect(owner.reasons.count == 3)
    }

    @Test func aCancelledDeleteSendsNothing() async throws {
        try await start()
        Task { result.error = await access.delete(app: app) }
        await settle()
        await owner.answer(LAError(.userCancel))
        #expect(!client.sent.contains(.deleteAccount) && result.error == nil)
    }

    @Test func aCopyHasTheMarksAndGoesAfterAMinute() async {
        clipboard.copy(Self.number)
        #expect(pasteboard.string(forType: .string) == Self.number && clipboard.hasNumber)
        #expect(pasteboard.pasteboardItems?.first?.types.map(\.rawValue).sorted() == [
            "org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType", "public.utf8-plain-text",
        ])
        await clock.advance(by: .seconds(59))
        #expect(clipboard.hasNumber)
        await clock.advance(by: .seconds(1))
        #expect(pasteboard.pasteboardItems?.isEmpty == true && !clipboard.hasNumber)
    }

    @Test func aSecondCopyHasItsOwnMinute() async {
        clipboard.copy(Self.number)
        await clock.advance(by: .seconds(40))
        clipboard.copy(Self.number)
        await clock.advance(by: .seconds(40))
        #expect(pasteboard.string(forType: .string) == Self.number && clipboard.hasNumber)
        await clock.advance(by: .seconds(20))
        #expect(pasteboard.string(forType: .string) == nil && !clipboard.hasNumber)
    }

    @Test func theClearDoesNotTouchANewCopyOfTheUser() async {
        clipboard.copy(Self.number)
        pasteboard.clearContents()
        pasteboard.setString("a text of the user", forType: .string)
        await clock.advance(by: .seconds(60))
        #expect(pasteboard.string(forType: .string) == "a text of the user" && !clipboard.hasNumber)
    }

    @Test func theNumberLeavesTheClipboardWithTheApp() {
        clipboard.copy(Self.number)
        center.post(name: NSApplication.willTerminateNotification, object: nil)
        #expect(pasteboard.string(forType: .string) == nil)
    }

    /// EX-109 and XP-6.
    @Test func aCopyCountsAsSavedOnlyUntilTheClear() {
        var saved = SavedMark()
        #expect(!saved.isOn)
        saved.copied()
        #expect(saved.isOn)
        // A second copy is still only a copy.
        saved.copied()
        saved.clipboardCleared()
        #expect(!saved.isOn)
        // The user says it, before or after the copy.
        saved.set(true)
        saved.copied()
        saved.clipboardCleared()
        #expect(saved.isOn)
        saved.set(false)
        saved.copied()
        saved.set(true)
        saved.clipboardCleared()
        #expect(saved.isOn)
    }
}
