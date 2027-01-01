import Foundation
import Observation

/// The one model of the app (DESIGN §8.2). It shows what the daemon says, and sends the commands. Only `Navigator` and the views
/// use it.
@Observable
public final class AppModel {
    public nonisolated enum Service: CaseIterable, Sendable {
        /// No session, or no answer to `hello` yet.
        case checking
        case running
        /// No answer for 15 s.
        case silent
    }

    // MARK: What the daemon said. All of it is nil or empty without a session, except `lastWanted`

    public private(set) var service = Service.checking
    /// Nil without a live session, so that the app never shows an old "protected".
    public private(set) var state: DaemonState?
    /// Empty: the list loads, or the daemon could not load it.
    public private(set) var exits: [Server] = []
    public private(set) var relays: [Relay] = []
    /// The version of the daemon in this session. `Texts.version` is the one of the app.
    public private(set) var version: String?
    /// The wish in the last state. It stays when the session is lost.
    public private(set) var lastWanted = false

    // MARK: What the app knows by itself

    /// Rates, latency and session time (DESIGN §7.4.5). Nil: not connected, or no open window.
    public private(set) var traffic: Traffic?
    /// The error of the last `connect` or `disconnect`. `notice` shows it. It ends at the next `connect`, `disconnect` or `set`
    /// that the daemon accepts, when `phase` changes to another one than `off`, when `online` or the login changes, or with
    /// `dismiss` (UI 4.3).
    public private(set) var connectError: Code?
    /// The last log out could not write to the disk, so the number can still be there. The page Log In says it and logs out again
    /// (AN-3). It ends with a log out that works, and with an account.
    public private(set) var hasFailedLogout = false

    /// The requests without an answer. A login can take a minute, and other commands work in that time.
    private var waiting: [UUID: Request] = [:]
    /// The place of an own `connect` while connected, until it works.
    private var change: Place?
    /// Another place that the user chose while an own `connect` or `disconnect` waited. It goes out after that command: the
    /// last choice counts, and it is not a double click.
    private var next: Place?
    /// The waits that ended, while their condition is still true.
    private var over: Set<Wait> = []
    /// `connect` or `disconnect` has no answer for 15 s.
    private var isStuck = false
    /// After `disconnectToSignIn`, until the next connect.
    private var isSigningIn = false
    /// The user closed this notice, until the next connect or until the lock works again.
    private var dismissed: Notice.Kind?
    /// The donation notice shows until the window closes.
    private var isDonating = false
    /// The page of a new account opened the payment page.
    private var hasOpenedPayment = false

    @ObservationIgnored private let client: any DaemonClient
    @ObservationIgnored private let preferences: Preferences
    @ObservationIgnored private let hasHomebrew: Bool
    @ObservationIgnored private let sleep: (Duration) async throws -> Void
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private lazy var link = DaemonLink(client: client, sleep: sleep) { [weak self] in self?.handle($0) }
    @ObservationIgnored private var isOnScreen = true
    @ObservationIgnored private var isAwake = true
    @ObservationIgnored private var isWindowOpen = false
    @ObservationIgnored private var timers: [Wait: Task<Void, Never>] = [:]
    @ObservationIgnored private var trafficLoop: Task<Void, Never>?
    /// Reads the account again after a visit of the payment page.
    @ObservationIgnored private var paymentLoop: Task<Void, Never>?

    /// Only the tests and the picture tool use other values. The clock of `sleep` stops while the Mac sleeps. `Navigator` needs
    /// the same `preferences`.
    public init(client: any DaemonClient = XPCClient(), preferences: Preferences = Preferences(),
                hasHomebrew: Bool = ServiceText.hasHomebrew(),
                sleep: @escaping (Duration) async throws -> Void = { try await Task.sleep(for: $0, clock: .suspending) },
                now: @escaping () -> Date = { .now }) {
        (self.client, self.preferences, self.hasHomebrew) = (client, preferences, hasHomebrew)
        (self.sleep, self.now) = (sleep, now)
    }

    /// The most important command without an answer. After the answer, `connect` and `disconnect` stay until the state agrees.
    /// The poll of `traffic` is not a command of the user.
    public var pending: Command? {
        guard !waiting.isEmpty else { return nil }
        let commands = Set(waiting.values.map(\.cmd))
        return [.disconnect, .connect, .login, .createAccount, .logout, .deleteAccount, .endNewAccount, .set, .pin, .rotateKey,
                .refresh, .trial, .accountNumber, .log].first(where: commands.contains)
    }

    /// An own `connect` to another place while connected, until this place works (UI 3.1 row 13).
    public var isChanging: Bool { change != nil }

    /// The place of the running connect or tunnel. An own `connect` counts at once, before the state has it.
    public var target: Place? {
        guard let connect = waiting.values.first(where: { $0.cmd == .connect }) else { return state?.target }
        return next ?? connect.fields.exit ?? state?.target ?? state?.last
    }

    // MARK: Results of the kit

    public var wording: Wording {
        Wording(service: service, state: state, pending: pending, target: target, isChanging: isChanging,
                isValidating: state?.isValidating == true && !over.contains(.account), exits: exits, account: account,
                error: connectError, isMarked: notice?.marksIcon == true, lastWanted: lastWanted,
                loginAsked: preferences.loginAsked)
    }

    /// The line above the gate pages. Nil: no line.
    public var gateBar: GateBar? { GateBar(wording, notice: notice) }

    /// Why the last button of the page G2 did not work. This page has no notice, and it shows the ways out itself.
    public var serviceError: String? {
        isStuck ? Texts.noAnswer : connectError?.text(update: update)
    }

    /// Nil: no box on the page, no problem in the menu.
    public var notice: Notice? {
        let notice = Notice(state: state, error: connectError, isOldProblem: over.contains(.problem), isStuck: isStuck,
                            isSlow: over.contains(.connecting), isSigningIn: isSigningIn, isDonating: isDonating,
                            nextServer: nextServer, hasAllowedRoute: allowedRoute != nil,
                            isEntryLimited: route?.limitsEntry(in: lists) == true, update: update, hasHomebrew: hasHomebrew)
        return notice?.kind == dismissed ? nil : notice
    }

    public var menu: [MenuRow] {
        MenuRow.list(state: state, isChecking: service == .checking, wording: wording, notice: notice, account: account,
                     exits: exits, isLoading: isLoadingLists, last: last, isExcluded: isExcluded,
                     hasNextServer: nextServer != nil, canConnect: canConnect)
    }

    /// A request for the lists runs. Without it, an empty list stays empty (AP-24).
    public var isLoadingLists: Bool { waiting.values.contains(.refresh(.lists)) }

    /// It has times that change without a new state, so read it again each minute.
    public var account: AccountText {
        AccountText(state?.account, isOnline: state?.online == true, isLoading: waiting.values.contains(.refresh(.account)),
                    now: now())
    }

    /// For "Another Server" (UI 4.2). Nil: no button. Only the server in use or a chosen server has a next one: a city names no
    /// server to leave. While an own command replaces the server, there is none to leave too (AP-27). With hosting rules, the next
    /// one fits the entry relay in use, or the chosen one.
    public var nextServer: Server? {
        guard let state, !isChanging, pending != .connect, pending != .disconnect else { return nil }
        let (id, entries): (String, Set<String?>)
        if let tunnel = state.tunnel {
            (id, entries) = (tunnel.exit.id, [tunnel.relay.hosting])
        } else if case .one(let chosen) = target {
            (id, entries) = (chosen, state.settings.entry.companies(in: relays))
        } else {
            return nil
        }
        let rules = state.settings.hosting
        return Places.next(after: id, in: exits) { rules.canUse($0.hosting, on: .exit, with: entries) }
    }

    /// The last used choice. If the hosting rules do not allow it with the chosen entry relay: the nearest place that they
    /// allow. No question is necessary, because the switch of the menu names the place before the click. Nil: no state.
    public var last: Place? {
        guard let state else { return nil }
        let route = RouteChoice(exit: state.last, entry: state.settings.entry, rules: state.settings.hosting)
        return route.isBlocked(in: lists) ? route.routed(in: lists, keep: .entry)?.exit ?? state.last : state.last
    }

    // MARK: The hosting rules (EX-203)

    /// The warning in the overview of Settings, independent of the two chosen places.
    public var isHostingBlocked: Bool { state?.settings.hosting.blocksAll(in: lists) == true }

    /// The part of Settings. Nil: no state.
    public var hosting: HostingPage? { route.map { HostingPage($0, in: lists) } }

    /// If the rules permit a company on this side, with some server of the other list. They refuse a place without such a
    /// server.
    public func permits(on side: Side) -> (String?) -> Bool {
        guard let rules = state?.settings.hosting, rules.isActive else { return { _ in true } }
        let others = side == .exit ? Set(relays.map(\.hosting)) : Set(exits.map(\.hosting))
        return { rules.canUse($0, on: side, with: others) }
    }

    /// The rules refuse each server of this exit. A place that is not in the list is not excluded.
    public func isExcluded(_ exit: Place) -> Bool {
        guard exit != .any, state?.settings.hosting.isActive == true else { return false }
        let (servers, permits) = (exits.filter(exit.contains), permits(on: .exit))
        return !servers.isEmpty && !servers.contains { permits($0.hosting) }
    }

    var lists: HostLists { HostLists(exits: exits, relays: relays) }

    private var route: RouteChoice? {
        state.map { RouteChoice(exit: target ?? .any, entry: $0.settings.entry, rules: $0.settings.hosting) }
    }

    /// The nearest places that fit the rules, for the fix of `noAllowedServer`. Nil: the chosen ones fit, or none does.
    var allowedRoute: RouteChoice? { route.flatMap { $0.isBlocked(in: lists) ? $0.routed(in: lists) : nil } }

    /// Nil: no state.
    func effect(of request: RouteRequest) -> RouteEffect? { route?.effect(of: request, in: lists) }

    /// The exits of Location and of both location menus are on: a network, an account with time, and no disconnect that runs (UI
    /// 5.2, 6.2).
    public var canConnect: Bool {
        guard let state, let account = state.account else { return false }
        return state.online && account.loggedIn && account.active && pending != .disconnect
    }

    /// {update} of UI 11.6 for this Mac and this moment. For About and for the texts of `tooOld`.
    public var update: String { ServiceText.update(hasHomebrew: hasHomebrew, isWaiting: state?.phase == .connecting) }

    // MARK: Life. AppDelegate calls them

    /// Looks for the daemon if there is no session. Call it at the start and when the Mac wakes.
    public func open() {
        if isOnScreen { link.open() }
    }

    /// Call it when the session of the user leaves the screen and when it comes back (OR-14). The daemon talks only to the user
    /// at the screen, so a wake in the time between must not start the tries.
    public func sessionChanged(isActive: Bool) {
        isOnScreen = isActive
        if isActive { link.open() } else { link.close() }
    }

    /// Nobody reads the traffic while the display sleeps.
    public func displayChanged(isAwake: Bool) {
        self.isAwake = isAwake
        watchTraffic()
        if isAwake { open() }
    }

    /// The user comes back to the app, for example from System Settings or from the payment page.
    public func becameActive() {
        open()
        if state?.account?.newAccount == true || paymentLoop != nil { Task.immediate { await reply(to: .refresh(.account)) } }
    }

    /// The donation notice and the live numbers are only in an open window, and go with it.
    public func windowChanged(isOpen: Bool) {
        (isWindowOpen, isDonating) = (isOpen, false)
        watchTraffic()
        guard isOpen else { return }
        open()
        refreshEmptyLists()
        askForDonation()
    }

    /// The status menu or the section Connection opened.
    public func locationsShown() {
        open()
        refreshEmptyLists()
    }

    // MARK: Commands without a result: `notice` shows it

    /// Nil: the last used choice. `pending` has its new value when this function returns, so a double click is one command.
    public func connect(_ exit: Place? = nil) {
        guard isFree(.connect) else {
            // A click on another place while the first `connect` waits. Without this, the row of the click had the mark of the
            // choice, and the VPN went to the first place.
            if pending == .connect, let exit, exit != target { next = exit }
            return
        }
        // The daemon takes the last used choice as it is, and the hosting rules can refuse it.
        let exit = exit ?? (state?.phase == .off && last != state?.last ? last : nil)
        if state?.phase == .connected || isChanging, let exit, exit != state?.target { change = exit }
        (isSigningIn, dismissed) = (false, nil)
        Task.immediate {
            let reply = await reply(to: .connect(exit))
            // The old place stays, and so do its words.
            if reply?.error != nil { change = nil }
            if let place = next {
                next = nil
                connect(place)
            }
        }
    }

    public func disconnect() {
        next = nil
        Task.immediate { await reply(to: .disconnect) }
    }

    /// The daemon ends its wait and repairs what it can (DESIGN §6.3). It also works while connected.
    public func tryAgain() { connect() }

    /// It opens no page: one click must not open the lock and a browser together.
    public func disconnectToSignIn() {
        guard isFree(.disconnect) else { return }
        isSigningIn = true
        disconnect()
    }

    /// Closes the notice.
    public func dismiss() {
        if notice?.kind == .donate { isDonating = false } else if connectError == nil { dismissed = notice?.kind }
        connectError = nil
    }

    /// One choice, as it is.
    func send(_ request: RouteRequest) async -> Code? {
        switch request {
        case .place(let exit, .exit):
            connect(exit)
            return nil
        case .place(let entry, .entry): return await set(Change(entry: entry))
        case .rules(let rules): return await set(Change(hosting: rules))
        }
    }

    /// All choices of a route. The entry relay and the rules go first, in one command. After its error the exit stays.
    /// `connects`: the user chose the exit.
    func move(to new: RouteChoice, connects: Bool) async -> Code? {
        guard let old = route else { return .other }
        let change = Change(entry: new.entry == old.entry ? nil : new.entry, hosting: new.rules == old.rules ? nil : new.rules)
        if change != Change(), let error = await set(change) { return error }
        if connects || new.exit != old.exit { connect(new.exit) }
        return nil
    }

    // MARK: Commands with the error for the place next to the control. Nil: success
    // `other` also means that the session ended before the answer, or that the same command waits already.

    public func set(_ change: Change) async -> Code? { await error(of: .set(change)) }
    public func pin(_ place: Place, side: Side, on: Bool) async -> Code? { await error(of: .pin(place, side: side, on: on)) }

    /// `number` can have spaces and dashes. The daemon tests it again.
    public func login(_ number: String) async -> Code? {
        await error(of: .login(account: Checks.digits(number).map(String.init).joined()))
    }

    public func createAccount(referral: Bool) async -> Code? { await error(of: .createAccount(referral: referral)) }
    public func endNewAccount() async -> Code? { await error(of: .endNewAccount) }
    public func logout() async -> Code? { await error(of: .logout) }
    public func deleteAccount() async -> Code? { await error(of: .deleteAccount) }
    public func refresh(_ what: Refresh) async -> Code? { await error(of: .refresh(what)) }
    public func rotateKey() async -> Code? { await error(of: .rotateKey) }

    /// The answer goes only to the caller: the model does not keep it (DESIGN §8.9). Nil: an error, or an account that is not
    /// `mine`.
    public func accountNumber() async -> String? { await reply(to: .accountNumber)?.number?.digits }

    /// One request to the API. False after an error too.
    public func isTrialAvailable() async -> Bool { await reply(to: .trial)?.available == true }

    /// The text of the log. Nil: no session, or an error.
    public func diagnostics(detailed: Bool) async -> String? { await reply(to: .log(detailed: detailed))?.text }

    /// `Navigator.openAccountPage` calls it. Then an account that becomes active ends the page of a new account (UI G5). For
    /// another account, the app looks for the payment each 60 s for 10 minutes (UI 7.4). The daemon does this for a new one.
    public func paymentOpened() {
        hasOpenedPayment = state?.account?.newAccount == true
        paymentLoop?.cancel()
        paymentLoop = hasOpenedPayment ? nil : Task {
            for _ in 0..<10 {
                try? await sleep(.seconds(60))
                if Task.isCancelled { return }
                await reply(to: .refresh(.account))
            }
            if !Task.isCancelled { paymentLoop = nil }
        }
    }

    public nonisolated enum DisconnectResult: Equatable, Sendable {
        /// The daemon confirmed it.
        case off
        /// The lock did not open, so this Mac can be without internet.
        case locked
        /// It went out, but there is no answer or no new state yet.
        case late
        /// It did not go out, or the session ended: the VPN can stay on.
        case unknown
    }

    /// For "Quit and Disconnect" and "Disconnect and Open". The app sends no `disconnect` while a `connect` waits for its answer
    /// (AP-2), so this one waits for it (AP-18). It returns after `limit` at most.
    public func disconnect(within limit: Duration) async -> DisconnectResult {
        var isSent = false
        for _ in 0..<Int(limit / .milliseconds(100)) where state != nil {
            if !isSent && pending != .connect {
                disconnect()
                isSent = true
            }
            if isSent && pending != .disconnect { break }
            try? await sleep(.milliseconds(100))
        }
        guard let state, isSent else { return .unknown }
        // In recovery mode, only the answer says it: the state has the fault of the service.
        if state.problem == .unlockFailed || connectError == .unlockFailed { return .locked }
        return state.phase == .off && pending != .disconnect ? .off : .late
    }

    // MARK: Requests

    /// Without a session nothing can be sent. A double click must not connect and disconnect, and must not log in two times
    /// (AP-2). `disconnect` works during a login. The last `set`, `pin` or `refresh` of the user counts, so they never wait.
    private func isFree(_ command: Command) -> Bool {
        guard state != nil else { return false }
        return switch command {
        case .connect, .disconnect: pending != .connect && pending != .disconnect
        case .set, .pin, .refresh: true
        default: !waiting.values.contains { $0.cmd == command }
        }
    }

    private func error(of request: Request) async -> Code? {
        guard let reply = await reply(to: request) else { return .other }
        return reply.error
    }

    /// Nil: the command was not sent, or the session ended before the answer.
    @discardableResult private func reply(to request: Request) async -> DaemonMessage? {
        guard isFree(request.cmd) else { return nil }
        let id = UUID()
        waiting[id] = request
        let isMain = request.cmd == .connect || request.cmd == .disconnect
        // The daemon can hang. The command stays: another one would wait for the same daemon (AP-11).
        let limit = isMain ? Task {
            try? await sleep(Self.answerLimit)
            if !Task.isCancelled { isStuck = true }
        } : nil
        let reply = await answer(to: request)
        limit?.cancel()
        // After a loss, an old answer says nothing about the new session.
        guard waiting[id] != nil else { return nil }
        if isMain { isStuck = false }
        if isMain || (request.cmd == .set && reply?.error == nil) { connectError = reply?.error }
        // Another error says nothing about the disk.
        if request.cmd == .logout || request.cmd == .deleteAccount, let reply, [nil, .saveFailed].contains(reply.error) {
            hasFailedLogout = reply.error != nil
        }
        // The answer comes before the state, and the old state can be "protected". So the command stays until the state agrees
        // (AP-1). It also stays for the time of a double click, because the other main button has the same place. After 5 s the
        // user can try again.
        if request.cmd == .disconnect || (request.cmd == .connect && reply?.error == nil) {
            for _ in 0..<10 where waiting[id] != nil {
                try? await sleep(.milliseconds(500))
                if agrees(with: request) { break }
            }
        }
        return waiting.removeValue(forKey: id) == nil ? nil : reply
    }

    /// The longest wait for an answer that the daemon gives at once.
    private static let answerLimit = Duration.seconds(15)

    /// The answer of the daemon. A command that the daemon answers at once has no answer after `answerLimit` if the daemon
    /// hangs: nil then, as for a lost session, so that its control shows an error and works again. Without this, a switch of
    /// Settings stayed at a value that the daemon never took, and "Save Diagnostics…" did nothing for ever. `connect` and
    /// `disconnect` wait (`isStuck`), and a command that asks the service has the limit of the daemon (65 s).
    private func answer(to request: Request) async -> DaemonMessage? {
        guard [.set, .pin, .log, .accountNumber, .rotateKey, .endNewAccount].contains(request.cmd) else {
            return await client.send(request)
        }
        let (answers, answer) = AsyncStream.makeStream(of: DaemonMessage?.self)
        let send = Task {
            answer.yield(await client.send(request))
            answer.finish()
        }
        let limit = Task {
            try? await sleep(Self.answerLimit)
            if !Task.isCancelled { answer.yield(nil) }
            answer.finish()
        }
        defer { send.cancel(); limit.cancel() }
        for await reply in answers { return reply }
        return nil
    }

    private func agrees(with request: Request) -> Bool {
        guard request.cmd == .connect else { return state?.phase == .off }
        return state?.phase != .off && (request.fields.exit == nil || request.fields.exit == state?.target)
    }

    // MARK: Session

    private func handle(_ event: DaemonLink.Event) {
        switch event {
        case .message(let message):
            service = .running
            version = message.version ?? version
            exits = message.exits ?? exits
            relays = message.relays ?? relays
            if let state = message.state { show(state) }
        case .lost:
            service = .checking
            (state, version, connectError, change, next, dismissed) = (nil, nil, nil, nil, nil, nil)
            (exits, relays, waiting, isStuck, isSigningIn) = ([], [], [:], false, false)
            Wait.allCases.forEach { measure($0, while: false) }
            watchTraffic()
        case .silent:
            service = .silent
        }
    }

    private func show(_ new: DaemonState) {
        let old = state
        state = new
        lastWanted = new.phase != .off
        if new.phase == .off || (new.phase == .connected && new.target == change) { change = nil }
        // Only a command turns the VPN off (DESIGN §4.4.2), and its state can come after its error. So this change does not end the
        // error: it can be the reason, for example `lockFailed` in strict mode.
        if (old?.phase != new.phase && new.phase != .off) || old?.online != new.online
            || old?.account?.loggedIn != new.account?.loggedIn {
            connectError = nil
        }
        if new.account?.loggedIn == true && old?.account?.loggedIn != true { hasFailedLogout = false }
        if dismissed == .lock && new.lock == .ok { dismissed = nil }
        measure(.problem, while: new.problem != nil)
        // Without a network, no answer can come.
        measure(.connecting, while: new.phase == .connecting && new.online && new.problem != .noInternet)
        measure(.account, while: new.isValidating)
        watchTraffic()
        if old == nil && isWindowOpen {
            refreshEmptyLists()
            askForDonation()
        }
        if new.account?.newAccount != true { hasOpenedPayment = false }
        if new.account?.loggedIn != true { paymentLoop?.cancel(); paymentLoop = nil }
        if hasOpenedPayment && new.account?.active == true && old?.account?.active == false {
            hasOpenedPayment = false
            Task.immediate { await reply(to: .endNewAccount) }
        }
    }

    // MARK: Times

    private enum Wait: CaseIterable {
        /// 5 s of errors, before a problem shows that a retry can fix (UI 4.4).
        case problem
        /// 10 s without an answer in `connecting` (UI 4.3).
        case connecting
        /// 10 s without data of the account (UI 3.2).
        case account
    }

    /// A wait starts when its condition becomes true, and again after each break. So the icon also changes while the menu is
    /// closed.
    private func measure(_ wait: Wait, while isTrue: Bool) {
        guard isTrue != (timers[wait] != nil) else { return }
        timers[wait]?.cancel()
        timers[wait] = nil
        over.remove(wait)
        guard isTrue else { return }
        timers[wait] = Task {
            try? await sleep(.seconds(wait == .problem ? 5 : 10))
            if !Task.isCancelled { over.insert(wait) }
        }
    }

    /// The loop for the numbers in the window (DESIGN §7.4.5). It is no command of the user, so it is not in `waiting`, which
    /// the views observe.
    private func watchTraffic() {
        let isNeeded = state?.phase == .connected && isWindowOpen && isAwake && isOnScreen
        guard isNeeded != (trafficLoop != nil) else { return }
        trafficLoop?.cancel()
        (trafficLoop, traffic) = (nil, nil)
        guard isNeeded else { return }
        trafficLoop = Task {
            var old: DaemonMessage?
            while !Task.isCancelled {
                let new = await client.send(.traffic)
                if Task.isCancelled { return }
                traffic = Traffic(new, after: old)
                old = new
                try? await sleep(.seconds(1))
            }
        }
    }

    // MARK: An open window or menu

    /// The first request of the daemon can fail, and its next one can be hours away (XP-19).
    private func refreshEmptyLists() {
        guard state?.account?.loggedIn == true, exits.isEmpty || relays.isEmpty,
              !waiting.values.contains(.refresh(.lists)) else { return }
        Task.immediate { await reply(to: .refresh(.lists)) }
    }

    /// The next date moves now, so that a user who does not answer has 90 days without this notice (XP-18).
    private func askForDonation() {
        guard now() >= preferences.donateAfter, wording.page == .main, notice == nil, dismissed == nil else { return }
        preferences.delayDonation(days: 90)
        isDonating = true
    }
}

private nonisolated extension DaemonState {
    /// The daemon has no data of the account yet.
    var isValidating: Bool { online && account?.loggedIn == true && account?.checked == nil }
}
