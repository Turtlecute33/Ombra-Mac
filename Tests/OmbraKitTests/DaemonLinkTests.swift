import Testing
@testable import OmbraKit

@Suite(.timeLimit(.minutes(1))) struct DaemonLinkTests {
    let client = FakeClient()
    let clock = FakeClock()
    let events = Events()
    let link: DaemonLink
    let hello: DaemonMessage

    final class Events { var all: [DaemonLink.Event] = [] }

    init() throws {
        hello = try Fixture.decode("replies", "hello")
        link = DaemonLink(client: client, sleep: clock.sleep) { [events] in events.all.append($0) }
    }

    @Test func theAnswerAndThePushesComeInOrder() async throws {
        link.open()
        await clock.advance(by: .seconds(14))
        #expect(client.tries == 1 && events.all.isEmpty)
        client.answer(hello)
        await settle()
        let push: DaemonMessage = try Fixture.decode("pushes", "state")
        client.push(push)
        await settle()
        #expect(events.all == [.message(hello), .message(push)])
        await clock.advance(by: .seconds(1000))
        #expect(client.tries == 1 && client.sent == [.hello] && events.all.count == 2)
    }

    @Test func aPushBeforeTheAnswerWaitsForIt() async throws {
        link.open()
        await settle()
        let push: DaemonMessage = try Fixture.decode("pushes", "state")
        client.push(push)
        await settle()
        #expect(events.all.isEmpty)
        client.answer(hello)
        await settle()
        #expect(events.all == [.message(hello), .message(push)])
    }

    @Test func withoutAServiceThereAreFiveTriesAndThenNone() async {
        client.isAbsent = true
        link.open()
        var tries: [Int] = []
        for second in 0...1000 {
            let before = client.tries
            await clock.advance(by: second == 0 ? .zero : .seconds(1))
            if client.tries > before { tries.append(second) }
        }
        #expect(tries == [0, 1, 3, 7, 17] && client.tries == 5)
        #expect(events.all == [.silent])
    }

    @Test func afterTheEndOfThePlanEachOpenIsOneTry() async {
        client.isAbsent = true
        link.open()
        await clock.advance(by: .seconds(1000))
        for tries in 6...7 {
            link.open()
            await clock.advance(by: .seconds(1000))
            #expect(client.tries == tries)
        }
        client.isAbsent = false
        link.open()
        await settle()
        client.answer(hello)
        await settle()
        #expect(events.all == [.silent, .message(hello)])
    }

    @Test func aLostSessionIsReportedAtOnceAndThePlanStartsAgain() async {
        link.open()
        await settle()
        client.answer(hello)
        await settle()
        client.isAbsent = true
        client.close()
        await settle()
        #expect(events.all == [.message(hello), .lost])
        #expect(client.tries == 2)
        await clock.advance(by: .seconds(15))
        #expect(events.all.last == .silent && client.tries == 5)
        await clock.advance(by: .seconds(1000))
        #expect(client.tries == 6)
    }

    @Test func aDaemonThatAnswersLateEndsTheSilence() async {
        link.open()
        await clock.advance(by: .seconds(14))
        #expect(events.all.isEmpty)
        await clock.advance(by: .seconds(1))
        #expect(events.all == [.silent])
        // launchd keeps `hello` until the daemon is back, so the session stays open.
        #expect(client.tries == 1 && client.sessions == 1)
        client.answer(hello)
        await settle()
        #expect(events.all == [.silent, .message(hello)])
    }

    @Test func openDuringAWaitTriesAtOnceAndUsesOneWait() async {
        client.isAbsent = true
        link.open()
        await clock.advance(by: .seconds(8))
        #expect(client.tries == 4)
        link.open()
        link.open()
        await settle()
        #expect(client.tries == 5)
        await clock.advance(by: .seconds(1000))
        #expect(client.tries == 5)
    }

    @Test func openKeepsASession() async {
        link.open()
        await clock.advance(by: .seconds(20))
        link.open()
        await settle()
        #expect(client.tries == 1 && client.sessions == 1)
        client.answer(hello)
        await settle()
        link.open()
        await settle()
        #expect(client.tries == 1 && client.sessions == 1)
        #expect(events.all == [.silent, .message(hello)])
    }

    @Test func aRefusedHelloIsAFailedTry() async {
        link.open()
        await settle()
        client.answer(DaemonMessage(error: .other))
        await settle()
        #expect(events.all.isEmpty && client.tries == 1 && client.sessions == 0)
        await clock.advance(by: .seconds(1))
        #expect(client.tries == 2)
    }

    @Test func aClosedLinkDoesNothingUntilTheNextOpen() async {
        link.open()
        await settle()
        client.answer(hello)
        await settle()
        link.close()
        #expect(events.all == [.message(hello), .lost] && client.sessions == 0)
        await clock.advance(by: .seconds(1000))
        #expect(events.all.count == 2 && client.tries == 1)
        client.isAbsent = true
        link.open()
        await clock.advance(by: .seconds(1000))
        #expect(events.all == [.message(hello), .lost, .silent] && client.tries == 6)
    }

    @Test func nothingComesAfterClose() async {
        link.open()
        await settle()
        client.answer(hello)
        link.close()
        await settle()
        #expect(events.all == [.lost])
        link.open()
        await settle()
        client.answer(hello)
        await settle()
        client.push(DaemonMessage(state: hello.state))
        link.close()
        await settle()
        #expect(events.all == [.lost, .message(hello), .lost] && client.sessions == 0)
    }

    @Test func closeEndsAWaitingCommand() async {
        link.open()
        await settle()
        client.answer(hello)
        await settle()
        async let login = client.send(.login(account: testAccount))
        await settle()
        link.close()
        #expect(await login == nil)
    }

    @Test func aDisconnectGetsItsAnswerWhileALoginWaits() async {
        link.open()
        await settle()
        client.answer(hello)
        await settle()
        async let login = client.send(.login(account: testAccount))
        await settle()
        async let disconnect = client.send(.disconnect)
        await settle()
        client.answer(DaemonMessage(ok: true), to: .disconnect)
        #expect(await disconnect == DaemonMessage(ok: true))
        client.answer(DaemonMessage(error: .invalidAccount), to: .login)
        #expect(await login == DaemonMessage(error: .invalidAccount))
    }

    @Test func closeStopsAWaitAndTheSilenceTimer() async {
        client.isAbsent = true
        link.open()
        await clock.advance(by: .seconds(8))
        link.close()
        await clock.advance(by: .seconds(1000))
        #expect(events.all == [.lost] && client.tries == 4)
    }
}
