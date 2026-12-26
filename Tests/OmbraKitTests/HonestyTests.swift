import Testing
@testable import OmbraKit

/// The five honesty rules of DESIGN §8.4, each one over all combinations of the inputs. A text that breaks one says that the user
/// has a protection that does not exist.
@Suite nonisolated struct HonestyTests {
    /// Rule 1.
    @Test func protectedIsOnlyForAGoodLockWithoutOldConnectionsAndWithoutAProblem() {
        #expect(Moment.all { moment, state in
            let isGood = state.phase == .connected && state.lock == .ok && !state.oldFlows && state.problem == nil
            return !isGood && moment.texts.lowercased().contains("protected")
        } == [])
        #expect(Moment(.connected).wording.second == "Traffic is protected.")
    }

    /// Rule 2. With another VPN it does not wait too: it uses that one.
    @Test func trafficWaitsOnlyIfSomethingHoldsIt() {
        #expect(Moment.all { moment, state in
            let isOpen = state.lock == .broken || (state.problem == .setupFailed && state.lock != .ok) || state.problem == .otherVpn
            return isOpen && moment.texts.contains("traffic waits")
        } == [])
        #expect(Moment(.connecting).wording.second == "Internet traffic waits until the VPN is up.")
    }

    /// Rule 3. Also the words of Location: "Connected" and "In use" (AP-15).
    @Test func withAnotherVPNNothingSaysThatOmbraHasTheTraffic() {
        #expect(Moment.all { moment, state in
            state.problem == .otherVpn && ["Connected", "In use", "Traffic uses the VPN."]
                .contains(where: moment.texts.replacing("Not Connected", with: "").contains)
        } == [])
    }

    /// The green of Location is the green of the headline: a lock that passed its test, and no problem (AP-15).
    @Test func thePlaceInUseIsGreenOnlyWithAGoodLockAndWithoutAProblem() {
        #expect(Moment.all { moment, state in
            guard let inUse = moment.inUse else { return false }
            let isGood = state.phase == .connected && state.lock == .ok && state.problem == nil
            return inUse.isGreen != isGood || inUse.isGreen != (moment.wording.tone == .green)
        } == [])
        let good = Moment(.connected).inUse
        #expect(good?.header == "Connected" && good?.exit == "Connected" && good?.entry == "In use" && good?.isGreen == true)
        for lock in [DaemonState.Lock.off, .broken] {
            let open = Moment(.connected) { $0.lock = lock }.inUse
            #expect(open?.header == "Connected" && open?.exit == "Connected" && open?.entry == "In use" && open?.isGreen == false)
        }
        let other = Moment(.connected) { $0.problem = .otherVpn }.inUse
        #expect(other?.header == "Another VPN is on" && other?.exit == nil && other?.entry == nil && other?.isGreen == false)
    }

    /// Rule 4.
    @Test func ifTheNetworkCanReadTheNamesNothingSaysThatTheTunnelIsGood() {
        #expect(Moment.all { moment, state in
            state.lock != .ok && (state.problem == .dnsFailed || state.settings.dns.mode == .system)
                && (moment.texts.contains("Traffic uses the VPN.") || moment.texts.contains("The tunnel works"))
        } == [])
    }

    /// Rule 5.
    @Test func withABrokenLockNothingSaysThatStrictModeHoldsOrThatTheLocalNetworkIsBlocked() {
        #expect(Moment.all { moment, state in
            state.lock == .broken && ["Local network blocked", "turns this off", "Leak lock on", "test passed"]
                .contains(where: moment.texts.contains)
        } == [])
        // The text of the switch promises a block, so the truth comes first (AP-19).
        #expect(Moment.all { moment, state in
            state.strictNote.hasPrefix("Strict mode does not hold now. Blocks new connections")
                != (state.settings.strict && state.lock == .broken)
        } == [])
        #expect(Moment(.connected) { $0.settings.strict = true }.state?.strictNote == Texts.strictDetail)
    }

    /// Before the tunnel is up there is maybe no route (SE-10).
    @Test func routingOnlyIsOnlyForAConnectedState() {
        #expect(Moment.all { moment, state in state.phase != .connected && moment.texts.contains("Routing only") } == [])
    }

    /// Without the wish nothing connects later (XP-4), and nothing tries again.
    @Test func whileTheVPNIsOffNothingPromisesALaterConnect() {
        #expect(Moment.all { moment, state in
            // The daemon sends no other problem in this phase (DESIGN §7.4.3).
            state.phase == .off && [nil, .serviceFault, .unlockFailed].contains(state.problem)
                && ["Ombra connects", "tries again", "continues by itself"].contains(where: moment.texts.contains)
        } == [])
        // The codes that `connect` and `disconnect` answer (DESIGN §7.4.2).
        for code in [Code.notLoggedIn, .noInternet, .otherVpn, .unknownExit, .saveFailed, .lockFailed, .unlockFailed, .serviceFault,
                     .other] {
            var moment = Moment(.off)
            moment.error = code
            #expect(!moment.texts.contains("Ombra connects") && !moment.texts.contains("tries again"), "\(code)")
        }
    }

    /// The words of a state that needs the user must not end without a step: a notice, the main button or a page (XP-2, XP-3).
    @Test func cannotConnectAlwaysHasANoticeWithTheReason() {
        #expect(Moment.all { moment, state in
            state.phase == .connecting && moment.wording.short == "Cannot connect" && state.problem != .notLoggedIn
                && moment.notice?.kind != state.problem.map(Notice.Kind.problem)
        } == [])
    }
}
