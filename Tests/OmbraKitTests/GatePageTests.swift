import Foundation
import Testing
@testable import OmbraKit

/// The pages without the tabs (UI 2.4): the line above them, and the ways out of a fault.
@Suite nonisolated struct GatePageTests {
    /// The accounts and the answers that give a gate page.
    static let pages: [(page: Page, loginAsked: Bool, change: @Sendable (inout DaemonState) -> Void)] = [
        (.askLogin, false, { _ in }), (.askLogin, false, { $0.account?.loggedIn = false }),
        (.login, true, { $0.account?.loggedIn = false }), (.newAccount, true, { $0.account?.newAccount = true }),
        (.main, true, { _ in }), (.service, true, { ($0.problem, $0.account) = (.serviceFault, nil) }),
        (.service, false, { $0.problem = .serviceFault }),
    ]

    static func moment(_ phase: DaemonState.Phase, _ page: (page: Page, loginAsked: Bool, change: @Sendable (inout DaemonState) -> Void),
                       _ change: (inout DaemonState) -> Void = { _ in }) -> Moment {
        var moment = Moment(phase) {
            change(&$0)
            page.change(&$0)
        }
        moment.loginAsked = page.loginAsked
        return moment
    }

    /// AP-14. While the VPN is wanted, each page has Disconnect: in the bar, on the page G2, or in the toolbar and on Connection.
    @Test func whileTheVPNIsWantedEachPageHasDisconnect() {
        for page in Self.pages {
            for phase in [DaemonState.Phase.connecting, .connected] {
                for problem in Moment.problems {
                    for (lock, isOnline) in [(DaemonState.Lock.ok, true), (.off, false), (.broken, true)] {
                        let moment = Self.moment(phase, page) { ($0.problem, $0.lock, $0.online) = (problem, lock, isOnline) }
                        // `serviceFault` wins over all other pages.
                        let isGate = page.page != .main && page.page != .service && problem != .serviceFault
                        #expect(moment.wording.page == (problem == .serviceFault ? .service : page.page))
                        let button = isGate ? moment.gateBar?.button : moment.wording.button
                        #expect(button?.kind == .disconnect || button?.kind == .cancel, "\(page.page): \(moment)")
                        #expect(button?.isEnabled == true && (moment.gateBar != nil) == isGate)
                        // The words of the bar obey the same rules as the page: the headline and one checked text.
                        if let bar = moment.gateBar {
                            #expect(bar.text.hasPrefix(moment.wording.headline + ". "), "\(bar.text)")
                            // Only a command has no full stop (AP-7).
                            #expect(bar.text.hasSuffix(".") || bar.text.hasSuffix(": brew upgrade ombra"), "\(bar.text)")
                        }
                    }
                }
            }
        }
    }

    @Test func theLineSaysWhatTheVPNDoes() {
        func text(_ page: Int, _ phase: DaemonState.Phase, _ change: (inout DaemonState) -> Void = { _ in }) -> String? {
            Self.moment(phase, Self.pages[page], change).gateBar?.text
        }
        #expect(text(0, .connected) == "Connected to Gothenburg. Traffic is protected.")
        #expect(text(3, .connecting) == "Connecting to Gothenburg. Internet traffic waits until the VPN is up.")
        #expect(text(3, .connecting) { $0.lock = .broken }
            == "Connecting to Gothenburg. Until the VPN is up, this Mac can use the internet without it.")
        #expect(text(3, .connecting) { $0.problem = .accountExpired } == "Cannot connect. Your account has no time left.")
        #expect(text(2, .connecting) == "The VPN is on, but there is no login. Log in, or disconnect.")
        #expect(text(1, .connected) == "The VPN is on, but there is no login. Log in, or disconnect.")
        #expect([0, 2, 3].allSatisfy { text($0, .off) == nil })
        // The VPN is off, but the rules of the lock are still there (AP-16).
        let locked = Self.moment(.off, Self.pages[2]) { $0.problem = .unlockFailed }.gateBar
        #expect(locked?.text == "The lock did not open. Press Disconnect again, or restart this Mac.")
        #expect(locked?.button?.kind == .disconnect && locked?.button?.isEnabled == true)
    }

    /// The result of a command has no other place on a gate page (AP-16).
    @Test func anErrorOfTheLastCommandShowsAlsoWhenTheVPNIsOff() {
        var moment = Self.moment(.off, Self.pages[2])
        moment.error = .saveFailed
        #expect(moment.gateBar?.text == "Ombra could not write to the disk. Free some space, then try again.")
        #expect(moment.gateBar?.button == nil && moment.gateBar?.hasWaysOut == false)
        // A donation is no result.
        moment.error = nil
        moment.isDonating = true
        #expect(moment.gateBar == nil)
    }

    /// The section Help is behind the page, so the line has the ways out (AP-16).
    @Test func aDisconnectWithoutAnAnswerShowsTheWaysOut() {
        var moment = Self.moment(.connected, Self.pages[2])
        (moment.pending, moment.isStuck) = (.disconnect, true)
        #expect(moment.gateBar?.text
            == "Disconnecting. The service does not answer. Help has the ways out if this Mac has no internet.")
        #expect(moment.gateBar?.hasWaysOut == true && moment.gateBar?.button?.isEnabled == false)
        #expect(Fix.help.label == "Open Help")
    }

    /// EX-38, for each value of the lock.
    @Test func theLabelOfTheIconIsTheShortFormAndTheBrokenLock() {
        func label(_ phase: DaemonState.Phase, _ lock: DaemonState.Lock) -> String {
            let moment = Moment(phase) { $0.lock = lock }
            return moment.wording.iconLabel(LockText(moment.state))
        }
        #expect(label(.connected, .ok) == "Connected to Gothenburg" && label(.connected, .off) == "Connected to Gothenburg")
        #expect(label(.connected, .broken) == "Connected to Gothenburg. Routing only")
        #expect(label(.connecting, .broken) == "Connecting... Leak lock does not work")
        #expect(label(.off, .off) == "Not Connected" && label(.off, .broken) == "Not Connected")
        #expect(Moment(.silent, lastWanted: true).wording.iconLabel(nil) == "No answer from the Ombra service")
    }
}

/// The page G2 with a service that has a fault.
@Suite(.timeLimit(.minutes(1))) struct RecoveryTests {
    let client = FakeClient()
    let clock = FakeClock()
    let app: AppModel

    init() {
        let preferences = Preferences(defaults: MemoryDefaults())
        preferences.loginAsked = true
        app = AppModel(client: client, preferences: preferences, hasHomebrew: true, sleep: clock.sleep)
    }

    func push(_ state: DaemonState) async {
        client.push(DaemonMessage(state: state))
        await clock.advance(by: .seconds(1))
    }

    /// `serviceFault` hides the problem `unlockFailed`, so only the answer says it (AP-16).
    @Test func afterADisconnectThatFailsTheButtonAndTheReasonStay() async {
        app.open()
        await settle()
        client.answer(DaemonMessage(ok: true, state: .sample("recovery") { $0.phase = .connecting }))
        await settle()
        #expect(app.wording.button?.kind == .disconnect && app.serviceError == nil)
        app.disconnect()
        await settle()
        client.answer(DaemonMessage(error: .unlockFailed), to: .disconnect)
        let off = DaemonState.sample("recovery") { $0.phase = .off }
        await push(off)
        #expect(app.wording.page == .service && app.wording.button == MainButton(.disconnect))
        #expect(app.serviceError == "The lock did not open. Press Disconnect again, or restart this Mac.")
        // The second one works.
        app.disconnect()
        #expect(app.wording.button?.isEnabled == false)
        await settle()
        client.answer(DaemonMessage(ok: true), to: .disconnect)
        await clock.advance(by: .seconds(1))
        #expect(app.wording.button == nil && app.serviceError == nil)
    }

    @Test func aTryThatFailsOrHasNoAnswerSaysSo() async {
        app.open()
        await settle()
        client.answer(DaemonMessage(ok: true, state: .sample("recovery")))
        await settle()
        app.tryAgain()
        await clock.advance(by: .seconds(15))
        #expect(app.serviceError == "No answer from the Ombra service.")
        client.answer(DaemonMessage(error: .serviceFault), to: .connect)
        await settle()
        #expect(app.serviceError == "The Ombra service has a fault.")
    }
}
