import Foundation
import Synchronization
import Testing
import XPC
@testable import OmbraKit

/// `XPCClient` against a listener without a name in this process. Only a real install proves the Mach service (DESIGN §8.2).
@Suite(.timeLimit(.minutes(1))) struct XPCClientTests {
    let server = Server()
    let client: XPCClient

    init() {
        let listener = server.listen()
        client = XPCClient { try XPCSession(endpoint: listener.endpoint, options: .inactive) }
    }

    @Test func theAnswerAndThePushesComeOnOneSession() async throws {
        server.onHello = [try example("replies", "hello")] + Array(repeating: try example("pushes", "exits"), count: 50)
        var pushes = client.open().makeAsyncIterator()
        #expect(try await client.send(.hello) == Fixture.decode("replies", "hello"))
        for _ in 0..<50 { #expect(try await pushes.next() == Fixture.decode("pushes", "exits")) }
        #expect(server.received == [#"{"cmd":"hello"}"#])
        #expect(server.keys == ["m"])
    }

    @Test func eachCommandGetsItsOwnReply() async throws {
        let pushes = client.open()
        async let login = client.send(.login(account: testAccount))
        async let disconnect = client.send(.disconnect)
        #expect(await login == DaemonMessage(error: .invalidAccount))
        #expect(await disconnect == DaemonMessage(ok: true))
        withExtendedLifetime(pushes) {}
    }

    @Test func aTextThatIsTooLongIsNotSent() async {
        let pushes = client.open()
        #expect(await client.send(.login(account: String(repeating: "1", count: 5000))) == DaemonMessage(error: .other))
        #expect(await client.send(.connect(nil)) == DaemonMessage(ok: true))
        #expect(server.received == [#"{"cmd":"connect"}"#])
        withExtendedLifetime(pushes) {}
    }

    @Test func aStopOfTheDaemonEndsTheSessionAndEachCommand() async {
        var pushes = client.open()
        #expect(await client.send(.connect(nil)) == DaemonMessage(ok: true))
        // The server ends the session at `refresh`, and does not answer.
        #expect(await client.send(.refresh(.lists)) == nil)
        for await push in pushes { Issue.record("\(push)") }
        #expect(await client.send(.connect(nil)) == nil)
        pushes = client.open()
        #expect(await client.send(.connect(nil)) == DaemonMessage(ok: true))
        withExtendedLifetime(pushes) {}
    }

    @Test func closeEndsTheSessionAndAWaitingCommand() async {
        let pushes = client.open()
        async let logout = client.send(.logout)
        await server.wait { !$0.received.isEmpty }
        client.close()
        #expect(await logout == nil)
        for await push in pushes { Issue.record("\(push)") }
        #expect(await client.send(.connect(nil)) == nil)
    }

    @Test func aNewSessionEndsTheOneBefore() async {
        let first = client.open()
        async let logout = client.send(.logout)
        await server.wait { !$0.received.isEmpty }
        let second = client.open()
        #expect(await logout == nil)
        for await push in first { Issue.record("\(push)") }
        #expect(await client.send(.connect(nil)) == DaemonMessage(ok: true))
        withExtendedLifetime(second) {}
    }

    /// The other tests use the fake client. So it must end each command as the real one does.
    @Test func theFakeClientEndsCommandsAsTheRealOne() async {
        await expectEnds(of: client)
        await expectEnds(of: FakeClient())
    }

    private func expectEnds(of client: some DaemonClient & Sendable) async {
        #expect(await client.send(.logout) == nil)
        let first = client.open()
        async let one = client.send(.logout)
        async let two = client.send(.logout)
        await settle()
        client.close()
        #expect(await [one, two] == [nil, nil])
        #expect(await client.send(.logout) == nil)
        let second = client.open()
        async let three = client.send(.logout)
        await settle()
        let third = client.open()
        #expect(await three == nil)
        withExtendedLifetime((first, second, third)) {}
    }

    @Test func aStreamThatNobodyReadsClosesTheSession() async {
        do {
            let pushes = client.open()
            #expect(await client.send(.connect(nil)) == DaemonMessage(ok: true))
            withExtendedLifetime(pushes) {}
        }
        await server.wait { $0.closed > 0 }
    }

    @Test(arguments: ["", "[]", #"{"state":{}}"#]) func anUnreadablePushEndsTheSession(text: String) async {
        server.onHello = [#"{"ok":true}"#, text]
        let pushes = client.open()
        _ = await client.send(.hello)
        for await push in pushes { Issue.record("\(push)") }
        await server.wait { $0.closed > 0 }
    }

    @Test func aServiceThatDoesNotExistEndsTheStream() async {
        let client = XPCClient { try XPCSession(machService: "app.ombra.mac.test.absent", options: [.inactive, .privileged]) }
        for await push in client.open() { Issue.record("\(push)") }
        #expect(await client.send(.hello) == nil)
    }

    private func example(_ part: String, _ name: String) throws -> String {
        try String(decoding: Fixture.data(#require(Fixture.part(part)[name])), as: UTF8.self)
    }
}

/// The least that the client needs from a daemon. Its handlers run on the queues of XPC, so its state is in a `Mutex`.
nonisolated final class Server: Sendable {
    struct State {
        var onHello = [#"{"ok":true}"#]
        var received: [String] = []
        var keys: Set<String> = []
        var session: XPCSession?
        var closed = 0
    }

    private let state = Mutex(State())

    var onHello: [String] {
        get { state.withLock { $0.onHello } }
        set { state.withLock { $0.onHello = newValue } }
    }
    var received: [String] { state.withLock { $0.received } }
    var keys: Set<String> { state.withLock { $0.keys } }

    func listen() -> XPCListener {
        XPCListener { request in
            let (decision, session) = request.accept(
                incomingMessageHandler: { (message: XPCDictionary) -> XPCDictionary? in self.answer(message) },
                cancellationHandler: { _ in self.state.withLock { $0.closed += 1 } })
            self.state.withLock { $0.session = session }
            return decision
        }
    }

    func wait(until test: (State) -> Bool) async {
        while !state.withLock({ test($0) }) && !Task.isCancelled { try? await Task.sleep(for: .milliseconds(1)) }
    }

    private func answer(_ message: XPCDictionary) -> XPCDictionary? {
        let text = message["m", as: String.self] ?? ""
        let (session, onHello) = state.withLock {
            $0.received.append(text)
            $0.keys.formUnion(message.keys)
            return ($0.session, $0.onHello)
        }
        if text.contains("hello") {
            message.reply(["m": XPCLiteralValue(onHello[0])])
            for push in onHello.dropFirst() { try? session?.send(message: ["m": XPCLiteralValue(push)]) }
            return nil
        }
        if text.contains("refresh") {
            session?.cancel(reason: "stop")
            return nil
        }
        if text.contains("logout") {
            // As a daemon that works for minutes. Without a reference to the message, XPC ends the session.
            message.withUnsafeUnderlyingDictionary { _ = Unmanaged.passRetained($0) }
            return nil
        }
        return ["m": XPCLiteralValue(text.contains("login") ? #"{"error":"invalidAccount"}"# : #"{"ok":true}"#)]
    }
}
