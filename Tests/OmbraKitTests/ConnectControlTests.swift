import Testing
@testable import Ombra
@testable import OmbraKit

/// The looks of the large connect control (UI 0.3) over all states. A green shield says "protected" louder than a word, so it
/// obeys the same rule as the green headline (DESIGN §8.4, UO-5).
@Suite nonisolated struct ConnectControlTests {
    @Test func theGreenShieldIsOnlyForAGoodLockWithoutAProblem() {
        #expect(Moment.all { moment, state in
            let isGood = state.phase == .connected && state.lock == .ok && state.problem == nil
            return ConnectControl.look(moment.wording) == .protected && !(isGood && moment.wording.tone == .green)
        } == [])
        #expect(ConnectControl.look(Moment(.connected).wording) == .protected)
        // A lock that is not proven has the outline, never the green fill.
        for lock in [DaemonState.Lock.off, .broken] {
            #expect(ConnectControl.look(Moment(.connected) { $0.lock = lock }.wording) == .connected)
        }
    }

    @Test func aRedHeadlineNeverHasAShield() {
        #expect(Moment.all { moment, _ in
            moment.wording.tone == .red && [.protected, .connected, .ready].contains(ConnectControl.look(moment.wording))
        } == [])
        #expect(ConnectControl.look(Moment(.connected) { $0.problem = .otherVpn }.wording) == .problem)
    }

    /// Ready is the colour of "connect now": only while the VPN is off and the button works.
    @Test func theBrandColourIsOnlyForAConnectThatCanStart() {
        #expect(Moment.all { moment, state in
            ConnectControl.look(moment.wording) == .ready
                && !(state.phase == .off && moment.wording.button?.kind == .quickConnect && moment.wording.button?.isEnabled == true)
        } == [])
        #expect(ConnectControl.look(Moment(.off).wording) == .ready)
        #expect(ConnectControl.look(Moment(.off) { $0.online = false }.wording) == .off)
    }

    /// While something connects or disconnects, the control works, also in the moment in which its button is off (UO-4). Without
    /// a network nothing connects, so there is no ring and no shield.
    @Test func theRingTurnsWhileTheMoonMoves() {
        #expect(Moment.all { moment, _ in
            let isMoving = moment.wording.moon == .waxing || moment.wording.button?.kind == .disconnecting
            return (ConnectControl.look(moment.wording) == .working) != (isMoving && moment.wording.button != nil)
        } == [])
        #expect(ConnectControl.look(Moment(.connecting).wording) == .working)
        #expect(ConnectControl.look(Moment(.connecting) { $0.online = false }.wording) == .waiting)
    }
}
