import Foundation
@testable import OmbraKit

/// A daemon that the test controls. A session says nothing until the test calls `answer`, `push` or `close`.
final class FakeClient: DaemonClient {
    /// The number of tries, and of the sessions that are open now.
    private(set) var tries = 0
    private(set) var sessions = 0
    /// True: each new session is lost at once, as without a service.
    var isAbsent = false
    /// All requests without the poll of `traffic`, which has a number only.
    private(set) var sent: [Request] = []
    private(set) var polls = 0
    private var pushes: AsyncStream<DaemonMessage>.Continuation?
    /// The commands without an answer.
    private var waiting: [(command: Command, reply: AsyncStream<DaemonMessage>.Continuation)] = []

    func open() -> AsyncStream<DaemonMessage> {
        close()
        let (stream, continuation) = AsyncStream.makeStream(of: DaemonMessage.self)
        tries += 1
        sessions += 1
        continuation.onTermination = { _ in MainActor.assumeIsolated { self.sessions -= 1 } }
        pushes = continuation
        if isAbsent { close() }
        return stream
    }

    /// Waits for the test, as XPC waits for the daemon.
    func send(_ request: Request) async -> DaemonMessage? {
        if request == .traffic { polls += 1 } else { sent.append(request) }
        guard sessions > 0 else { return nil }
        let (stream, continuation) = AsyncStream.makeStream(of: DaemonMessage.self)
        waiting.append((request.cmd, continuation))
        for await message in stream { return message }
        return nil
    }

    /// Also the end of the daemon.
    func close() {
        pushes?.finish()
        waiting.forEach { $0.reply.finish() }
        waiting = []
    }

    /// The daemon can answer `disconnect` before a `login` that came first (DESIGN §7.6).
    func answer(_ message: DaemonMessage, to command: Command = .hello) {
        guard let place = waiting.firstIndex(where: { $0.command == command }) else { return }
        waiting.remove(at: place).reply.yield(message)
    }

    func push(_ message: DaemonMessage) { pushes?.yield(message) }
}

/// A clock that moves only in `advance`. No test waits.
final class FakeClock {
    private var now = Duration.zero
    private var sleepers: [(end: Duration, wake: CheckedContinuation<Void, Never>)] = []

    func sleep(_ duration: Duration) async throws {
        if duration > .zero { await withCheckedContinuation { sleepers.append((now + duration, $0)) } }
        try Task.checkCancellation()
    }

    func advance(by duration: Duration) async {
        let end = now + duration
        await settle()
        while let next = sleepers.indices.min(by: { sleepers[$0].end < sleepers[$1].end }), sleepers[next].end <= end {
            now = sleepers[next].end
            sleepers.remove(at: next).wake.resume()
            await settle()
        }
        now = end
    }
}

/// Lets each task of the main actor run until it waits.
func settle() async {
    for _ in 0..<20 { await Task.yield() }
}

extension DaemonState {
    /// A state of the fixture, with changes.
    static func sample(_ name: String, _ change: (inout DaemonState) -> Void = { _ in }) -> DaemonState {
        // Without the fixture no test has a sense.
        var state: DaemonState = try! Fixture.decode("states", name)
        change(&state)
        return state
    }
}

/// Values that go away with the object: a test must not write into the preferences of this Mac.
nonisolated final class MemoryDefaults: UserDefaults {
    /// Only the main actor uses it.
    nonisolated(unsafe) private var values: [String: Any] = [:]

    override func object(forKey name: String) -> Any? { values[name] }
    override func set(_ value: Any?, forKey name: String) { values[name] = value }
}
