import ServiceManagement
import Testing
@testable import OmbraKit

/// The page G2 (UI part 10).
@Suite nonisolated struct ServiceTextTests {
    static func text(_ state: DaemonState? = nil, lastWanted: Bool = false, installed: String? = "1", running: String? = "1",
                     status: SMAppService.Status = .enabled, filter: String? = "", hasHomebrew: Bool = true) -> ServiceText {
        ServiceText(state: state, lastWanted: lastWanted, installed: installed, running: running, status: status,
                    filterState: filter, hasHomebrew: hasHomebrew)
    }

    static let locked = "This Mac can be without internet, because the leak lock can still be on."
    static let maybeOpen = "The VPN can be down. This Mac can use the internet without it."

    /// "It never says more than the app knows" (SE-10).
    @Test(arguments: DaemonState.Lock.allCases, [true, false])
    func theLineAboutTheInternetComesFromTheLock(lock: DaemonState.Lock, isWanted: Bool) {
        let state = Moment(isWanted ? .connecting : .off) { ($0.problem, $0.lock) = (.serviceFault, lock) }.state
        let isOpen = isWanted && lock != .ok
        for filter in ["pf", "necp pf", "necp", nil] {
            let line = filter?.contains("pf") == true ? Self.locked : isWanted ? Self.maybeOpen : nil
            #expect(Self.text(state, lastWanted: isWanted, filter: filter).lock
                == (isOpen ? "The VPN is not up. This Mac uses the internet without it." : line))
            #expect(Self.text(lastWanted: isWanted, filter: filter).lock == line)
        }
        // A word that only contains the letters.
        #expect(Self.text(filter: "pfx").lock == nil)
    }

    @Test func theFirstCauseThatIsTrueHasItsSentenceAndItsButton() {
        let fault = Moment(.off) { $0.problem = .serviceFault }.state
        let all = Self.text(fault, installed: "2", status: .requiresApproval)
        #expect(all.sentence == "Try again. If this does not help, disconnect and install Ombra again." && all.button == .tryAgain)
        let updated = Self.text(installed: "2", status: .requiresApproval)
        #expect(updated.sentence == "Ombra was updated." && updated.button == .openAgain)
        let off = Self.text(status: .requiresApproval)
        #expect(off.sentence == "The Ombra service is off in System Settings." && off.button == .openLoginItems)
        for status in [SMAppService.Status.notFound, .notRegistered] {
            #expect(Self.text(status: status).sentence == "The Ombra service is not installed.")
            #expect(Self.text(status: status).button == nil)
        }
        #expect(Self.text().sentence == "The Ombra service does not start." && Self.text().button == nil)
        // The app is deleted, not updated.
        #expect(Self.text(installed: nil).sentence == "The Ombra service does not start.")
        #expect(ServiceButton.allCases.map(\.label) == ["Try Again", "Open Again", "Open Login Items"])
    }

    /// UI 8.1, the switch "Launch Ombra at login".
    @Test(arguments: [
        (SMAppService.Status.enabled, true, nil), (.requiresApproval, true, "macOS needs your approval."),
        (.notRegistered, false, nil), (.notFound, false, nil),
    ] as [(SMAppService.Status, Bool, String?)])
    func theLoginItemShowsWhatMacOSHas(status: SMAppService.Status, isOn: Bool, error: String?) {
        let item = LoginItemText(status, hasFailed: false)
        #expect(item.isOn == isOn && item.error == error)
        let failed = LoginItemText(status, hasFailed: true)
        #expect(failed.isOn == isOn && failed.error == "macOS did not accept the change. Add or remove Ombra in Login Items.")
    }

    /// XP-13, and XP-2 for the second form.
    @Test func theCommandsKnowHowOmbraWasInstalled() {
        // No full stop after the command (AP-7).
        #expect(Self.text().reinstall == "Then install Ombra again: brew reinstall --cask ombra")
        #expect(Self.text(hasHomebrew: false).reinstall
            == "Then install the newest package again, in the same way as the first time.")
        #expect(ServiceText.update(hasHomebrew: true, isWaiting: false) == "Update it in Terminal: brew upgrade ombra")
        #expect(ServiceText.update(hasHomebrew: true, isWaiting: true)
            == "Copy the command, disconnect, then run it in Terminal: brew upgrade ombra")
        #expect(ServiceText.update(hasHomebrew: false, isWaiting: false)
            == "Install the newest package in the same way as the first time.")
        #expect(ServiceText.update(hasHomebrew: false, isWaiting: true)
            == "Disconnect, then install the newest package in the same way as the first time.")
    }
}
