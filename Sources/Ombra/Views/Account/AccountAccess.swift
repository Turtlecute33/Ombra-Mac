import AppKit
import LocalAuthentication
import OmbraKit

/// In front of `LAContext`, so that the tests have another one.
protocol OwnerCheck {
    var readiness: OwnerReadiness { get }
    /// Shows the prompt of macOS for Touch ID or the password. An error, also a cancel, is no proof.
    func ask(_ reason: String) async throws
}

/// If macOS can ask for a proof now.
enum OwnerReadiness {
    case ready
    /// The user of this Mac has no password, so a normal dialog must be sufficient.
    case noPassword
    /// Nothing opens. Another program can cause such an error, for example with a sandbox around Ombra (AN-1).
    case error(any Error)
}

/// Each prompt has its own context: a used one can answer again without a prompt.
struct MacOwner: OwnerCheck {
    /// Only the tests use another one.
    var context: () -> LAContext = { LAContext() }

    var readiness: OwnerReadiness {
        var error: NSError?
        if context().canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) { return .ready }
        let cause = error ?? LAError(.notInteractive) as NSError
        return cause.domain == LAError.errorDomain && cause.code == LAError.passcodeNotSet.rawValue ? .noPassword : .error(cause)
    }

    func ask(_ reason: String) async throws {
        try await context().evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
    }
}

/// The only way to the account number in the section Account (DESIGN §8.9, UI 7.4). One prompt opens it for one visit. The page
/// has this object in one `@ViewState` value, and no other object keeps the number.
@Observable final class AccountAccess {
    enum Use: Equatable { case show, copy, open(Navigator.AccountAction) }

    private enum Step { case idle, asking, reading }

    /// Why nothing opened. Nil: the user cancelled, or the visit ended.
    private struct Refusal: Error { var text: String? }

    /// Not nil only while the page shows it.
    private(set) var number: String?
    /// The page must ask with a normal dialog, because this Mac has no password. SwiftUI sets it to nil when the dialog closes.
    var question: Use?
    private var step = Step.idle

    @ObservationIgnored let owner: any OwnerCheck
    @ObservationIgnored let clipboard: NumberClipboard
    @ObservationIgnored private let centers: Centers
    @ObservationIgnored private let isActive: () -> Bool
    @ObservationIgnored private let sleep: (Duration) async throws -> Void
    /// The end of the visit after 2 minutes. Nil: no visit, so the next use asks.
    @ObservationIgnored private var visit: Task<Void, Never>?
    /// Goes up at each end of a visit. An answer from before it is too late.
    @ObservationIgnored private var ends = 0
    /// Each one stops the watch of an event.
    @ObservationIgnored private var watches: [() -> Void] = []

    /// Where the events come from that end a visit.
    struct Centers {
        var app = NotificationCenter.default
        var workspace = NSWorkspace.shared.notificationCenter
        var system: NotificationCenter = DistributedNotificationCenter.default()
    }

    /// Only the tests use other values.
    init(owner: any OwnerCheck = MacOwner(), clipboard: NumberClipboard = .shared, centers: Centers = Centers(),
         isActive: @escaping () -> Bool = { NSApp.isActive },
         sleep: @escaping (Duration) async throws -> Void = { try await Task.sleep(for: $0) }) {
        (self.owner, self.clipboard, self.centers) = (owner, clipboard, centers)
        (self.isActive, self.sleep) = (isActive, sleep)
    }

    isolated deinit { watches.forEach { $0() } }

    /// A prompt or a request runs, so a second click does nothing.
    var isBusy: Bool { step != .idle }

    /// Asks one time for each visit. The result is the text for the place below the control, or nil.
    func use(_ use: Use, app: AppModel, navigator: Navigator) async -> String? {
        guard !isBusy else { return nil }
        watch()
        if visit == nil {
            if case .noPassword = owner.readiness {
                question = use
                return nil
            }
            do { try await ask(Texts.authReason) } catch { return error.text }
        }
        return await proceed(use, app: app, navigator: navigator)
    }

    /// The user is allowed: after the prompt, or after "Continue" of the normal dialog.
    func proceed(_ use: Use, app: AppModel, navigator: Navigator) async -> String? {
        if visit == nil {
            visit = Task {
                try? await sleep(.seconds(120))
                if !Task.isCancelled { end() }
            }
        }
        let start = ends
        step = .reading
        let answer = await app.accountNumber()
        step = .idle
        guard start == ends else { return nil }
        // A copy and a page need it only now.
        number = use == .show ? answer : nil
        guard let answer else { return Code.other.requestText(update: app.update) }
        switch use {
        case .show: break
        case .copy: clipboard.copy(answer)
        case .open(let action): navigator.openAccountPage(action, number: answer)
        }
        return nil
    }

    /// It asks also in a visit, and ends it. On a Mac without a password, the dialog before this call was the question.
    func delete(app: AppModel) async -> String? {
        guard !isBusy else { return nil }
        end()
        watch()
        if case .noPassword = owner.readiness {} else {
            do { try await ask(Texts.authDelete) } catch { return error.text }
        }
        return await app.deleteAccount().map { Texts.errDelete($0.requestText(update: app.update)) }
    }

    func hide() { number = nil }

    /// The section or the window closed, the display sleeps, or the session is locked.
    func end() {
        ends += 1
        visit?.cancel()
        (visit, number, question) = (nil, nil, nil)
        watches.forEach { $0() }
        watches = []
    }

    /// Ombra is not the active app any more. The prompt itself can be the reason.
    func appLeft() {
        if step != .asking { end() }
    }

    /// The ends of a visit that do not come from the page (SE-9), from the first click to the end.
    private func watch() {
        guard watches.isEmpty else { return }
        func watch(_ center: NotificationCenter, _ name: Notification.Name, _ act: @escaping @MainActor (AccountAccess) -> Void) {
            let token = center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { if let self { act(self) } }
            }
            watches.append { center.removeObserver(token) }
        }
        watch(centers.app, NSApplication.didResignActiveNotification) { $0.appLeft() }
        watch(centers.workspace, NSWorkspace.screensDidSleepNotification) { $0.end() }
        watch(centers.workspace, NSWorkspace.sessionDidResignActiveNotification) { $0.end() }
        // The lock of the screen has no name in the SDK. Another program can post it too, and that only ends a visit.
        watch(centers.system, .init("com.apple.screenIsLocked")) { $0.end() }
    }

    private func ask(_ reason: String) async throws(Refusal) {
        if case .error(let error) = owner.readiness { throw Refusal(text: Texts.authFailed(error.localizedDescription)) }
        let start = ends
        step = .asking
        defer { step = .idle }
        do { try await owner.ask(reason) } catch {
            let isCancel = [.userCancel, .systemCancel, .appCancel].contains((error as? LAError)?.code)
            throw Refusal(text: isCancel || start != ends ? nil : Texts.authFailed(error.localizedDescription))
        }
        // Ombra needs a moment to be the active app again.
        for _ in 0..<10 where !isActive() { try? await sleep(.milliseconds(100)) }
        guard isActive(), start == ends else { throw Refusal() }
    }
}

/// The account number in the clipboard, from Account and from the page of a new account (UI 7.4). It outlives a visit, so there
/// is one object for the app. It does not keep the number.
@Observable final class NumberClipboard {
    static let shared = NumberClipboard()

    /// From a copy to the clear.
    private(set) var hasNumber = false

    @ObservationIgnored private let pasteboard: NSPasteboard
    @ObservationIgnored private let sleep: (Duration) async throws -> Void
    @ObservationIgnored private var changeCount = 0
    @ObservationIgnored private var timer: Task<Void, Never>?

    /// Only the tests use other values.
    init(pasteboard: NSPasteboard = .general, center: NotificationCenter = .default,
         sleep: @escaping (Duration) async throws -> Void = { try await Task.sleep(for: $0) }) {
        (self.pasteboard, self.sleep) = (pasteboard, sleep)
        center.addObserver(forName: NSApplication.willTerminateNotification, object: nil, queue: nil) { [weak self] _ in
            MainActor.assumeIsolated { self?.clear() }
        }
    }

    /// Not for other devices of the user. The two marks tell clipboard managers to keep no copy (nspasteboard.org).
    func copy(_ number: String) {
        let item = NSPasteboardItem()
        item.setString(number, forType: .string)
        for mark in ["ConcealedType", "TransientType"] { item.setString("", forType: .init("org.nspasteboard.\(mark)")) }
        pasteboard.prepareForNewContents(with: .currentHostOnly)
        pasteboard.writeObjects([item])
        (changeCount, hasNumber) = (pasteboard.changeCount, true)
        timer?.cancel()
        timer = Task {
            try? await sleep(.seconds(60))
            if !Task.isCancelled { clear() }
        }
    }

    /// The clipboard can have something else of the user now.
    func clear() {
        guard hasNumber else { return }
        timer?.cancel()
        hasNumber = false
        if pasteboard.changeCount == changeCount { pasteboard.clearContents() }
    }
}
