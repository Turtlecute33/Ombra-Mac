import Foundation
import XPC

/// The way to the daemon (DESIGN §8.2). `XPCClient` is the real type, and the tests have a fake type.
@MainActor
public protocol DaemonClient: AnyObject {
    /// Makes a new session. The stream gives the pushes, and ends when the session is lost.
    func open() -> AsyncStream<DaemonMessage>

    /// Sends a request on the session. Nil: the session ended before the reply, so nobody knows the result.
    func send(_ request: Request) async -> DaemonMessage?

    /// Ends the session, the stream and each `send` at once.
    func close()
}

/// A message is one XPC dictionary with one string `m`, which holds JSON (DESIGN §7.4). The handlers run on `queue`. They only
/// decode and give the value to an `AsyncStream`.
@MainActor
public final class XPCClient: DaemonClient {
    private typealias Messages = AsyncStream<DaemonMessage>.Continuation

    private let makeSession: () throws -> XPCSession
    private let queue = DispatchQueue(label: "app.ombra.mac.client")
    private var session: XPCSession?
    private var pushes: Messages?
    private var replies: [UUID: Messages] = [:]

    /// `makeSession` gives an inactive session. Only the tests use another one. With `.privileged`, only a root plist can publish
    /// the name (DESIGN §7.1).
    public init(makeSession: @escaping () throws -> XPCSession = {
        try XPCSession(machService: "app.ombra.mac.daemon", options: [.inactive, .privileged])
    }) {
        self.makeSession = makeSession
    }

    public func open() -> AsyncStream<DaemonMessage> {
        close()
        let (stream, continuation) = AsyncStream.makeStream(of: DaemonMessage.self)
        pushes = continuation
        do {
            let session = try makeSession()
            session.setTargetQueue(queue)
            session.setIncomingMessageHandler { (push: XPCDictionary) -> XPCDictionary? in
                // After an unreadable push, the last state would stay on the screen. So the session ends.
                if let message = DaemonMessage(push) { continuation.yield(message) } else { continuation.finish() }
                return nil
            }
            session.setCancellationHandler { _ in continuation.finish() }
            // Each end goes through here: XPC stops the process if the last reference goes away before a cancel.
            continuation.onTermination = { _ in session.cancel(reason: "closed") }
            try session.activate()
            self.session = session
        } catch {
            continuation.finish()
        }
        return stream
    }

    public func send(_ request: Request) async -> DaemonMessage? {
        // The daemon gives the same answer to a text that is too long.
        guard let message = request.dictionary else { return DaemonMessage(error: .other) }
        guard let session else { return nil }
        let (stream, continuation) = AsyncStream.makeStream(of: DaemonMessage.self)
        let id = UUID()
        replies[id] = continuation
        defer { replies[id] = nil }
        session.send(message: message) { result in
            if let reply = (try? result.get()).flatMap(DaemonMessage.init) { continuation.yield(reply) }
            continuation.finish()
        }
        for await reply in stream { return reply }
        return nil
    }

    /// XPC does not end a session while the daemon owes a reply, and calls no handler in that time. So the streams end here.
    public func close() {
        session = nil
        pushes?.finish()
        replies.values.forEach { $0.finish() }
    }
}

private nonisolated extension Request {
    var dictionary: XPCDictionary? { json().map { ["m": XPCLiteralValue($0)] } }
}

private nonisolated extension DaemonMessage {
    init?(_ dictionary: XPCDictionary) {
        guard let text = dictionary["m", as: String.self],
              let message = try? JSONDecoder().decode(Self.self, from: Data(text.utf8)) else { return nil }
        self = message
    }
}

/// Keeps one session open (DESIGN §8.2). After a loss it tries at once, then after 1, 2, 4 and 10 s, then it stops. So the app
/// does nothing while no try can work.
@MainActor
public final class DaemonLink {
    public enum Event: Equatable, Sendable {
        /// The first one after `lost` is the answer to `hello`. It ends `silent`.
        case message(DaemonMessage)
        /// The last state is not valid now.
        case lost
        /// No answer to `hello` for 15 s. This is longer than the restart wait of launchd.
        case silent
    }

    private static let plan: [Duration] = [.zero, .seconds(1), .seconds(2), .seconds(4), .seconds(10)]

    private let client: any DaemonClient
    private let sleep: (Duration) async throws -> Void
    private let onEvent: (Event) -> Void
    /// The waits before the next tries.
    private var waits = plan
    private var hasSession = false
    private var reader: Task<Void, Never>?
    private var silence: Task<Void, Never>?

    /// The clock stops while the Mac sleeps, so that a wake does not give `silent`.
    public init(client: any DaemonClient,
                sleep: @escaping (Duration) async throws -> Void = { try await Task.sleep(for: $0, clock: .suspending) },
                onEvent: @escaping (Event) -> Void) {
        self.client = client
        self.sleep = sleep
        self.onEvent = onEvent
    }

    /// Tries now, if there is no session. Call it at the start, when the user opens the menu, when the Mac wakes, and when the
    /// session of the user becomes active. After the end of the plan this is one more try. A `hello` that waits for the daemon
    /// stays: launchd keeps it until the daemon is back.
    public func open() {
        guard !hasSession else { return }
        if waits.first != .zero { waits.insert(.zero, at: 0) }
        if silence == nil { waitForSilence() }
        reader?.cancel()
        reader = Task { await run() }
    }

    /// Closes the session until the next `open`, which starts the plan again. For a user who leaves the screen (OR-14).
    public func close() {
        reader?.cancel()
        client.close()
        hasSession = false
        reset()
        onEvent(.lost)
    }

    private func run() async {
        while !Task.isCancelled && !waits.isEmpty {
            try? await sleep(waits.removeFirst())
            if Task.isCancelled { return }
            hasSession = true
            await read()
            if Task.isCancelled { return }
            hasSession = false
        }
    }

    /// Returns when the session is lost. A cancelled task changes nothing, because the next one can run already.
    private func read() async {
        let pushes = client.open()
        // XPC can give a push before a reply that the daemon sent first. The pushes wait in the stream, so that an old state never
        // comes after a new one. Without a state, the daemon refused `hello`: the end of `pushes` closes the session.
        guard let hello = await client.send(.hello), hello.state != nil, !Task.isCancelled else { return }
        reset()
        onEvent(.message(hello))
        for await push in pushes {
            if Task.isCancelled { return }
            onEvent(.message(push))
        }
        if Task.isCancelled { return }
        waitForSilence()
        onEvent(.lost)
    }

    private func reset() {
        waits = Self.plan
        silence?.cancel()
        silence = nil
    }

    private func waitForSilence() {
        silence = Task {
            try? await sleep(.seconds(15))
            if !Task.isCancelled { onEvent(.silent) }
        }
    }
}
