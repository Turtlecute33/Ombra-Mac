import Foundation
import Observation
import Synchronization
import Testing
@testable import OmbraKit

@Suite(.timeLimit(.minutes(1))) struct AppModelTests {
    let client = FakeClient()
    let clock = FakeClock()
    let preferences = Preferences(defaults: MemoryDefaults())
    let app: AppModel
    let gothenburg = Place.city(City(country: "SE", city: "got"))
    let berlin = Place.city(City(country: "DE", city: "ber"))

    init() {
        preferences.loginAsked = true
        app = AppModel(client: client, preferences: preferences, hasHomebrew: true, sleep: clock.sleep)
    }

    /// Opens a session whose first state is `state`, with the lists of the fixture.
    func start(_ state: DaemonState) async {
        app.open()
        await settle()
        let hello: DaemonMessage = try! Fixture.decode("replies", "hello")
        client.answer(DaemonMessage(ok: true, version: "0.1.0", state: state, exits: hello.exits, relays: hello.relays))
        await settle()
    }

    func push(_ state: DaemonState) async {
        client.push(DaemonMessage(state: state))
        await settle()
    }

    func answer(_ command: Command, _ error: Code? = nil) async {
        client.answer(error.map { DaemonMessage(error: $0) } ?? DaemonMessage(ok: true), to: command)
        await settle()
    }

    /// The time after the answer to `connect` or `disconnect` in which the command stays.
    func wait() async { await clock.advance(by: .milliseconds(500)) }

    /// The daemon ends, and does not come back.
    func lose() async {
        client.isAbsent = true
        client.close()
        await settle()
    }

    // MARK: Session

    @Test func theAnswerToHelloAndThePushesAreShown() async throws {
        #expect(app.service == .checking && app.state == nil && app.wording.page == .loading)
        app.open()
        await settle()
        #expect(app.service == .checking && client.sent == [.hello])
        let hello: DaemonMessage = try Fixture.decode("replies", "hello")
        client.answer(hello)
        await settle()
        #expect(app.service == .running && app.state == hello.state && app.version == "0.1.3" && app.lastWanted)
        #expect(app.exits == hello.exits && app.relays == hello.relays)
        #expect(app.wording.second == "Traffic is protected." && app.wording.page == .main)
        await push(.sample("off"))
        #expect(app.wording.headline == "Not connected" && !app.lastWanted && app.version == "0.1.3" && app.exits == hello.exits)
        client.push(try Fixture.decode("pushes", "noExits"))
        await settle()
        #expect(app.exits.isEmpty && app.relays == hello.relays && app.state == .sample("off"))
    }

    @Test func aLostSessionTakesTheStateTheListsAndThePendingCommandAtOnce() async {
        await start(.sample("connected"))
        app.connect(berlin)
        #expect(app.pending == .connect && app.isChanging)
        await lose()
        #expect(app.state == nil && app.pending == nil && !app.isChanging && app.service == .checking && app.lastWanted)
        #expect(app.version == nil && app.exits.isEmpty && app.relays.isEmpty)
        #expect(app.wording.short == "Checking..." && app.wording.moon == .crescent && app.wording.button == nil)
        await clock.advance(by: .seconds(15))
        #expect(app.service == .silent && app.wording.page == .service && app.wording.hasMark)
    }

    @Test func withoutAServiceThereAreFiveTriesAndOneMoreForEachWayBack() async {
        client.isAbsent = true
        app.open()
        await clock.advance(by: .seconds(1000))
        #expect(client.tries == 5 && app.service == .silent && app.wording.moon == .ring)
        for (tries, wayBack) in zip(6..., [app.open, app.becameActive, app.locationsShown, { app.windowChanged(isOpen: true) },
                                           { app.displayChanged(isAwake: true) }]) {
            wayBack()
            await clock.advance(by: .seconds(1000))
            #expect(client.tries == tries && app.service == .silent)
        }
        client.isAbsent = false
        await start(.sample("off"))
        #expect(app.service == .running)
    }

    @Test func aUserWhoLeavesTheScreenHasNoSessionUntilTheReturn() async {
        await start(.sample("connected"))
        app.sessionChanged(isActive: false)
        #expect(app.state == nil && app.wording.page == .loading && client.sessions == 0)
        // The Mac wakes while another user is at the screen.
        app.open()
        await clock.advance(by: .seconds(1000))
        #expect(client.tries == 1 && app.service == .checking)
        app.sessionChanged(isActive: true)
        await settle()
        #expect(client.tries == 2 && client.sessions == 1)
        client.answer(DaemonMessage(ok: true, state: .sample("connected")))
        await settle()
        #expect(app.state?.phase == .connected)
    }

    @Test func aChangeUpdatesTheViews() async {
        await start(.sample("connecting"))
        let changes = Mutex(0)
        withObservationTracking { _ = app.wording } onChange: { changes.withLock { $0 += 1 } }
        await push(.sample("connected"))
        #expect(changes.withLock { $0 } == 1)
        withObservationTracking { _ = app.wording } onChange: { changes.withLock { $0 += 1 } }
        app.disconnect()
        #expect(changes.withLock { $0 } == 2)
    }

    // MARK: Commands

    @Test func eachFunctionSendsItsCommandAndGivesItsAnswer() async throws {
        await start(.sample("off"))
        let block = DaemonState.sample("off").settings.dns.block
        let change = Change(dns: .init(mode: .system, servers: [], block: block))
        let commands: [(Request, () async -> Code?)] = [
            (.set(change), { await app.set(change) }),
            (.pin(gothenburg, side: .exit, on: true), { await app.pin(gothenburg, side: .exit, on: true) }),
            (.login(account: testAccount), { await app.login("1234 - 5678 - 9012 - 3456 - 7895\n") }),
            (.createAccount(referral: false), { await app.createAccount(referral: false) }), (.endNewAccount, app.endNewAccount),
            (.logout, app.logout), (.deleteAccount, app.deleteAccount), (.refresh(.lists), { await app.refresh(.lists) }),
            (.rotateKey, app.rotateKey),
        ]
        for (request, function) in commands {
            for error in [nil, Code.saveFailed] {
                async let result = function()
                await settle()
                #expect(app.pending == request.cmd && client.sent.last == request)
                await answer(request.cmd, error)
                #expect(await result == error && app.pending == nil && app.connectError == nil, "\(request)")
            }
        }
        async let number = app.accountNumber()
        async let trial = app.isTrialAvailable()
        async let log = app.diagnostics(detailed: true)
        await settle()
        client.answer(try Fixture.decode("replies", "number"), to: .accountNumber)
        client.answer(try Fixture.decode("replies", "trial"), to: .trial)
        client.answer(try Fixture.decode("replies", "log"), to: .log)
        #expect(await number == testAccount)
        #expect(await trial && client.sent.contains(.log(detailed: true)))
        #expect(await log == "ombrad 0.1.3\nphase off\n")
    }

    @Test func withoutASessionNothingIsSentAndNothingIsASuccess() async {
        app.connect()
        #expect(await app.login(testAccount) == .other)
        #expect(await app.accountNumber() == nil)
        app.open()
        await settle()
        app.disconnect()
        app.disconnectToSignIn()
        await settle()
        #expect(client.sent == [.hello] && app.pending == nil)
    }

    /// A click on another place while the first `connect` waits is not a double click. Before, the VPN went to the first place,
    /// and the row of the second one had the mark of the choice.
    @Test func theLastPlaceThatTheUserChoosesIsTheOneThatCounts() async {
        await start(.sample("off"))
        app.connect(gothenburg)
        app.connect(berlin)
        app.connect(berlin)
        await settle()
        #expect(client.sent == [.hello, .connect(gothenburg)] && app.target == berlin)
        #expect(app.wording.headline == "Connecting to Berlin")
        await answer(.connect)
        await push(.sample("connecting") { ($0.problem, $0.target) = (nil, gothenburg) })
        await wait()
        #expect(client.sent == [.hello, .connect(gothenburg), .connect(berlin)] && app.pending == .connect)
        await answer(.connect)
        await push(.sample("connecting") { ($0.problem, $0.target) = (nil, berlin) })
        await wait()
        #expect(app.pending == nil && client.sent.count == 3)

        // "Cancel Connecting" also ends a choice that waits.
        app.connect(gothenburg)
        app.connect(berlin)
        app.disconnect()
        await answer(.connect)
        await push(.sample("connecting") { ($0.problem, $0.target) = (nil, gothenburg) })
        await wait()
        #expect(client.sent.count == 4 && app.pending == nil && app.target == gothenburg)
    }

    /// The daemon answers these commands at once. If it hangs, the control must show an error and work again: a switch must not
    /// stay at a value that the daemon never took. A command that asks the service waits as long as the daemon does.
    @Test func aCommandThatTheDaemonAnswersAtOnceEndsAfter15SecondsWithoutAnAnswer() async {
        await start(.sample("off"))
        async let set = app.set(Change(lan: false))
        async let log = app.diagnostics(detailed: false)
        async let login = app.login(testAccount)
        await clock.advance(by: .seconds(14))
        #expect(app.pending == .login && client.sent.count == 4)
        await clock.advance(by: .seconds(1))
        #expect(await set == .other)
        #expect(await log == nil)
        #expect(app.pending == .login)
        // A late answer of the daemon is not the answer to the next command.
        await answer(.set)
        async let again = app.set(Change(lan: false))
        await settle()
        await answer(.set, .saveFailed)
        #expect(await again == .saveFailed)
        await clock.advance(by: .seconds(60))
        #expect(app.pending == .login)
        await answer(.login, .invalidAccount)
        #expect(await login == .invalidAccount)
    }

    /// Also when the daemon answers between the two clicks: the second one then finds the other main button.
    @Test func aDoubleClickIsOneCommand() async {
        await start(.sample("off"))
        app.connect(.any)
        #expect(app.pending == .connect && app.wording.button?.kind == .cancel && app.wording.button?.isEnabled == false)
        app.connect()
        app.disconnect()
        await settle()
        #expect(client.sent == [.hello, .connect(.any)])
        await answer(.connect)
        let connecting = DaemonState.sample("connecting") { ($0.problem, $0.target) = (nil, .any) }
        await push(connecting)
        await clock.advance(by: .milliseconds(499))
        #expect(app.wording.button?.isEnabled == false)
        app.disconnect()
        await clock.advance(by: .milliseconds(1))
        #expect(app.pending == nil && app.wording.button?.isEnabled == true)
        app.disconnect()
        #expect(app.wording.headline == "Disconnecting")
        app.connect()
        await answer(.disconnect)
        await push(.sample("off"))
        await clock.advance(by: .milliseconds(499))
        app.connect()
        #expect(client.sent == [.hello, .connect(.any), .disconnect] && app.pending == .disconnect)
        await clock.advance(by: .milliseconds(1))
        #expect(app.pending == nil && app.wording.button?.kind == .quickConnect && app.wording.button?.isEnabled == true)
    }

    @Test func aPlaceCanBeChosenOnlyWithANetworkAndAnAccountWithTime() async {
        #expect(!app.canConnect)
        await start(.sample("connected"))
        #expect(app.canConnect)
        app.disconnect()
        #expect(!app.canConnect)
        await answer(.disconnect)
        for state in [DaemonState.sample("loggedOut"), .sample("recovery"), .sample("off") { $0.online = false },
                      .sample("off") { $0.account?.active = false }] {
            await push(state)
            await wait()
            #expect(app.pending == nil && !app.canConnect)
        }
    }

    /// The daemon answers first and pushes the state after it (DESIGN §6.7). The old state must not come back in this time.
    @Test(arguments: [nil, Code.unlockFailed, .saveFailed]) func afterDisconnectTheOldStateNeverComesBack(error: Code?) async {
        await start(.sample("connected"))
        app.disconnect()
        await answer(.disconnect, error)
        await clock.advance(by: .milliseconds(2200))
        #expect(app.wording.headline == "Disconnecting" && app.wording.moon == .waning && app.connectError == error)
        await push(.sample("off"))
        await wait()
        #expect(app.wording.headline == "Not connected" && app.wording.button?.isEnabled == true)
        // The disk did not take the end of the wish. The user must see it, although the VPN is off.
        #expect(app.notice?.kind == (error == .saveFailed ? .problem(.saveFailed) : nil))
    }

    /// The user must be able to press Disconnect again.
    @Test func withoutANewStateTheCommandEndsAfterFiveSeconds() async {
        await start(.sample("connecting"))
        app.disconnect()
        await answer(.disconnect)
        await clock.advance(by: .milliseconds(4999))
        #expect(app.pending == .disconnect)
        await clock.advance(by: .milliseconds(1))
        #expect(app.pending == nil && app.wording.button?.isEnabled == true)
    }

    /// A daemon that hangs does not end the session.
    @Test func withoutAnAnswerForFifteenSecondsTheNoticeNamesTheWaysOut() async {
        for (name, command) in [("connected", Command.disconnect), ("off", .connect)] {
            await start(.sample(name))
            if command == .connect { app.connect() } else { app.disconnect() }
            await clock.advance(by: .milliseconds(14999))
            #expect(app.notice?.kind != .stuck)
            await clock.advance(by: .milliseconds(1))
            #expect(app.notice?.kind == .stuck && app.pending == command)
            await answer(command)
            #expect(app.notice?.kind != .stuck)
            app.sessionChanged(isActive: false)
            app.sessionChanged(isActive: true)
        }
        await start(.sample("off"))
        async let refresh = app.refresh(.account)
        await clock.advance(by: .seconds(1000))
        #expect(app.notice == nil)
        client.close()
        #expect(await refresh == .other)
    }

    @Test func anOwnConnectWhileConnectedIsAChangeUntilTheNewPlaceWorks() async {
        await start(.sample("connected"))
        app.connect(gothenburg)
        #expect(!app.isChanging && app.wording.headline == "Connected to Gothenburg")
        await answer(.connect)
        await wait()
        app.connect(berlin)
        #expect(app.isChanging && app.target == berlin && app.wording.headline == "Changing location to Berlin")
        await answer(.connect)
        // The old state is no reason to show the old place again.
        await clock.advance(by: .seconds(2))
        #expect(app.wording.headline == "Changing location to Berlin")
        await push(.sample("connecting") { ($0.problem, $0.target) = (nil, berlin) })
        await wait()
        #expect(app.pending == nil && app.isChanging && app.wording.headline == "Changing location to Berlin")
        await push(.sample("connected") { $0.target = berlin })
        #expect(!app.isChanging)
        app.connect(gothenburg)
        await answer(.connect, .unknownExit)
        #expect(!app.isChanging && app.target == berlin && app.notice?.kind == .problem(.unknownExit))
    }

    /// The button, the item of the main menu and the row of the status menu use this value (AP-27).
    @Test func whileACommandReplacesTheServerThereIsNoOtherServer() async {
        await start(.sample("connected"))
        #expect(app.nextServer?.id == "exit-2")
        app.connect(berlin)
        #expect(app.isChanging && app.nextServer == nil)
        await answer(.connect)
        await wait()
        // The old server is at the new place in the card.
        #expect(app.isChanging && app.nextServer == nil && !app.menu.contains(.anotherServer))
        await push(.sample("connected") { $0.target = berlin })
        await wait()
        #expect(app.nextServer?.id == "exit-2")
        app.disconnect()
        #expect(app.pending == .disconnect && app.nextServer == nil && !app.menu.contains(.anotherServer))
        await answer(.disconnect)
        await push(.sample("off"))
        await wait()
        app.connect(.one("exit-1"))
        #expect(app.pending == .connect && app.nextServer == nil)
        await answer(.connect)
        await push(.sample("off") { ($0.phase, $0.target) = (.connecting, .one("exit-1")) })
        await wait()
        #expect(app.pending == nil && app.nextServer?.id == "exit-2" && app.menu.contains(.anotherServer))
    }

    @Test func theErrorOfAConnectEndsAtItsEvents() async {
        let events: [() async -> Void] = [
            { app.dismiss() },
            { await push(.sample("off") { $0.online = false }) },
            { await push(.sample("loggedOut")) },
            { await push(.sample("connecting")) },
            { async let set = app.set(Change(lan: false)); await settle(); await answer(.set); _ = await set },
            { app.connect(); await answer(.connect); await wait() },
            { app.disconnect(); await answer(.disconnect); await wait() },
        ]
        for (index, event) in events.enumerated() {
            await start(.sample("off"))
            app.connect()
            await answer(.connect, .otherVpn)
            // Another change of the state, a refused `set` and a refresh keep it.
            await push(.sample("off") { $0.pins = [] })
            async let refused = app.set(Change(speedMtu: 1))
            async let refresh = app.refresh(.lists)
            await settle()
            await answer(.set, .invalidValue)
            await answer(.refresh)
            _ = await (refused, refresh)
            #expect(app.connectError == .otherVpn && app.notice?.kind == .problem(.otherVpn), "\(index)")
            await event()
            #expect(app.connectError == nil, "\(index)")
            app.sessionChanged(isActive: false)
            app.sessionChanged(isActive: true)
        }
    }

    @Test func anAnswerFromBeforeALossDoesNotTouchTheNewSession() async {
        await start(.sample("off"))
        app.connect()
        client.answer(DaemonMessage(error: .lockFailed), to: .connect)
        app.sessionChanged(isActive: false)
        app.sessionChanged(isActive: true)
        await start(.sample("off"))
        #expect(app.state != nil && app.connectError == nil && app.pending == nil)
    }

    @Test func disconnectWorksWhileALoginWaits() async {
        await start(.sample("connecting") { $0.account?.loggedIn = false })
        async let login = app.login(testAccount)
        await settle()
        #expect(app.pending == .login && app.wording.button?.kind == .disconnect && app.wording.button?.isEnabled == true)
        // A second login does not go out.
        #expect(await app.login("1") == .other)
        app.disconnect()
        #expect(app.pending == .disconnect && app.wording.headline == "Disconnecting")
        await answer(.disconnect)
        await push(.sample("loggedOut"))
        await wait()
        #expect(app.pending == .login)
        await answer(.login)
        #expect(await login == nil)
        #expect(app.pending == nil && client.sent == [.hello, .login(account: testAccount), .disconnect])
    }

    @Test func aPaymentThatActivatesTheNewAccountEndsItsPageOneTime() async {
        let paid = DaemonState.sample("newAccount") { $0.account?.active = true }
        await start(.sample("newAccount"))
        #expect(app.wording.page == .newAccount)
        app.paymentOpened()
        await push(.sample("newAccount"))
        #expect(client.sent == [.hello])
        await push(paid)
        await push(paid)
        #expect(client.sent == [.hello, .endNewAccount])
    }

    /// Without the payment page of this app, the user maybe did not save the number.
    @Test func anotherWayToAnActiveAccountKeepsThePage() async {
        await start(.sample("off"))
        app.paymentOpened()
        await push(.sample("newAccount"))
        await push(.sample("newAccount") { $0.account?.active = true })
        #expect(client.sent == [.hello] && app.wording.page == .newAccount)
    }

    @Test func theHintOfASignInPageComesAfterTenSecondsInConnecting() async {
        let connecting = DaemonState.sample("connecting") { $0.problem = nil }
        await start(connecting)
        await clock.advance(by: .milliseconds(9999))
        #expect(app.notice == nil)
        await clock.advance(by: .milliseconds(1))
        #expect(app.notice?.kind == .signIn && app.wording.hasMark)
        app.disconnectToSignIn()
        await answer(.disconnect)
        await push(.sample("off"))
        await wait()
        #expect(app.notice?.kind == .signInNow)
        // The time starts again.
        app.connect()
        await answer(.connect)
        await push(connecting)
        await clock.advance(by: .milliseconds(9999))
        #expect(app.notice == nil)
    }

    // MARK: Times

    @Test func aProblemThatARetryCanFixShowsAfterFiveSecondsOfErrors() async {
        let failing = DaemonState.sample("connecting") { $0.settings.entry = .any }
        await start(failing)
        await clock.advance(by: .milliseconds(4999))
        #expect(app.notice == nil && !app.wording.hasMark)
        // Another error is no end of the errors.
        await push(.sample("connecting") { $0.problem = .other })
        await clock.advance(by: .milliseconds(1))
        #expect(app.notice?.kind == .problem(.other) && app.wording.hasMark && app.wording.short == "Connecting...")
        await push(.sample("connecting") { $0.problem = nil })
        #expect(app.notice == nil)
        await push(failing)
        await clock.advance(by: .milliseconds(4999))
        #expect(app.notice?.kind != .problem(.noRelay))
        await push(.sample("connecting") { $0.problem = .accountExpired })
        #expect(app.notice?.kind == .problem(.accountExpired) && app.wording.short == "Cannot connect")
    }

    /// After a night without a network, the hint about a sign-in page must not come with the first second of the network.
    @Test func theTimeWithoutANetworkIsNoTimeOfConnecting() async {
        await start(.sample("reconnectingOffline"))
        await clock.advance(by: .seconds(1000))
        #expect(app.notice == nil && app.wording.second == "Ombra connects when the network is back.")
        await push(.sample("reconnectingOffline") { ($0.online, $0.problem) = (true, nil) })
        await clock.advance(by: .milliseconds(9999))
        #expect(app.notice == nil)
        await clock.advance(by: .milliseconds(1))
        #expect(app.notice?.kind == .signIn)
    }

    @Test func theAccountIsValidatedForTenSecondsAtMost() async {
        let unknown = DaemonState.sample("off") { $0.account?.checked = nil }
        await start(unknown)
        #expect(app.wording.second == "Validating Account..." && app.wording.button?.isEnabled == true)
        await push(.sample("off"))
        #expect(app.wording.second == "This Mac uses the internet without the VPN.")
        await push(.sample("loggedOut"))
        await push(unknown)
        await clock.advance(by: .milliseconds(9999))
        #expect(app.wording.second == "Validating Account...")
        await clock.advance(by: .milliseconds(1))
        #expect(app.wording.second == "This Mac uses the internet without the VPN.")
        await push(.sample("off") {
            $0.account?.checked = nil
            $0.online = false
        })
        #expect(app.wording.second == "Ombra needs a network with IPv4 to connect.")
    }

    // MARK: Notices

    @Test func theNoticeOfTheLockStaysClosedUntilTheLockWorksAgainOrTheNextConnect() async {
        let broken = DaemonState.sample("connected") { $0.lock = .broken }
        await start(broken)
        #expect(app.notice?.kind == .lock && app.wording.hasMark)
        app.dismiss()
        await push(.sample("connected") { ($0.lock, $0.pins) = (.broken, []) })
        // The red words stay (XP-14).
        #expect(app.notice == nil && !app.wording.hasMark && app.wording.second == "The VPN is on, but nothing stops leaks.")
        #expect(app.menu.contains(.lock("Routing only: the leak lock does not work", isBroken: true)))
        await push(.sample("connected"))
        await push(broken)
        #expect(app.notice?.kind == .lock)
        app.dismiss()
        app.connect(berlin)
        #expect(app.notice?.kind == .lock)
        await push(.sample("connected") { ($0.lock, $0.settings.strict) = (.broken, true) })
        #expect(app.notice?.fixes == [.lockSettings])
    }

    /// The state comes after the answer. Without this rule the VPN goes off without a word.
    @Test func theReasonOfStrictModeStaysWhenTheVPNGoesOff() async {
        await start(.sample("connected") { $0.settings.strict = true })
        app.connect(berlin)
        await answer(.connect, .lockFailed)
        await push(.sample("off") { $0.settings.strict = true })
        #expect(app.notice?.kind == .problem(.lockFailed) && app.notice?.fixes == [.settings(.leakPrevention), .dismiss])
        #expect(app.wording.headline == "Not connected")
        await push(.sample("connecting"))
        #expect(app.connectError == nil)
    }

    @Test func theDonationComesWithAnOpenWindowAndMovesItsDate() async {
        let start = Date(timeIntervalSince1970: 1_798_000_000)
        var date = start
        let preferences = Preferences(defaults: MemoryDefaults(), now: { date })
        preferences.loginAsked = true
        let app = AppModel(client: client, preferences: preferences, sleep: clock.sleep, now: { date })
        func open(_ state: DaemonState) async {
            app.windowChanged(isOpen: true)
            await settle()
            client.answer(DaemonMessage(ok: true, state: state, exits: [], relays: []))
            await settle()
        }
        await open(.sample("off"))
        #expect(app.notice == nil)
        app.windowChanged(isOpen: false)
        date = start.addingTimeInterval(7 * 86400)
        app.locationsShown()
        #expect(app.notice == nil && preferences.donateAfter == date)
        // Another notice comes first, and the date does not move.
        client.push(DaemonMessage(state: .sample("connected") { $0.lock = .broken }))
        await settle()
        app.windowChanged(isOpen: true)
        #expect(app.notice?.kind == .lock && preferences.donateAfter == date)
        client.push(DaemonMessage(state: .sample("off")))
        await settle()
        app.windowChanged(isOpen: true)
        #expect(app.notice?.kind == .donate && !app.wording.hasMark)
        #expect(preferences.donateAfter == date.addingTimeInterval(90 * 86400))
        // It stays until the window closes, and does not come back before the next date (XP-18).
        client.push(DaemonMessage(state: .sample("off") { $0.pins = [] }))
        await settle()
        #expect(app.notice?.kind == .donate)
        app.windowChanged(isOpen: false)
        app.windowChanged(isOpen: true)
        #expect(app.notice == nil)
        date = preferences.donateAfter
        app.windowChanged(isOpen: true)
        #expect(app.notice?.kind == .donate)
        app.dismiss()
        #expect(app.notice == nil)
        // On a gate page nobody sees it.
        date = preferences.donateAfter
        client.push(DaemonMessage(state: .sample("loggedOut")))
        await settle()
        app.windowChanged(isOpen: true)
        #expect(app.notice == nil && preferences.donateAfter == date)
    }

    // MARK: Requests by itself

    @Test func theTrafficIsReadOnlyWhileConnectedWithAnOpenWindowADisplayAndAUser() async {
        func isReading() async -> Bool {
            let polls = client.polls
            let answer = DaemonMessage(connection: "a", ms: polls * 1000, up: polls * 84_000, down: 0, latencyMs: 28)
            client.answer(answer, to: .traffic)
            await clock.advance(by: .seconds(1))
            return client.polls > polls
        }
        await start(.sample("off"))
        #expect(await !isReading())
        // The icon in the menu bar shows no traffic, so a closed window costs nothing.
        await push(.sample("connected"))
        #expect(await !isReading())
        app.windowChanged(isOpen: true)
        await settle()
        #expect(client.polls == 1 && app.traffic == nil && app.pending == nil)
        #expect(await isReading())
        #expect(app.traffic?.session == "00:00:01" && app.traffic?.latency == "28 ms" && app.traffic?.up == nil)
        #expect(await isReading())
        #expect(app.traffic?.up == "84.0 KB/s")
        #expect(client.polls == 3)
        // One answer for each question, also when it takes long.
        await clock.advance(by: .seconds(1000))
        #expect(client.polls == 3)
        app.windowChanged(isOpen: false)
        #expect(app.traffic == nil)
        #expect(await !isReading())
        app.windowChanged(isOpen: true)
        await settle()
        #expect(await isReading())
        app.displayChanged(isAwake: false)
        #expect(app.traffic == nil)
        #expect(await !isReading())
        app.displayChanged(isAwake: true)
        await settle()
        #expect(await isReading())
        await push(.sample("connecting"))
        #expect(app.traffic == nil)
        #expect(await !isReading())
        await push(.sample("connected"))
        app.sessionChanged(isActive: false)
        #expect(app.traffic == nil)
        #expect(await !isReading())
        #expect(!client.sent.contains(.traffic))
    }

    @Test func anEmptyListIsAskedOneTimeForEachOpenWindowOrMenu() async {
        app.windowChanged(isOpen: true)
        await settle()
        client.answer(DaemonMessage(ok: true, state: .sample("off"), exits: [], relays: []))
        await settle()
        #expect(client.sent == [.hello, .refresh(.lists)])
        app.locationsShown()
        #expect(client.sent.count == 2)
        await answer(.refresh, .apiUnreachable)
        app.locationsShown()
        #expect(client.sent == [.hello, .refresh(.lists), .refresh(.lists)])
        await answer(.refresh)
        client.push(try! Fixture.decode("pushes", "exits"))
        client.push(try! Fixture.decode("pushes", "relays"))
        await settle()
        app.locationsShown()
        app.windowChanged(isOpen: true)
        #expect(client.sent.count == 3)
        // Without a login the daemon has no list.
        client.push(DaemonMessage(state: .sample("loggedOut"), exits: []))
        await settle()
        app.locationsShown()
        #expect(client.sent.count == 3)
    }

    /// AP-24. The menu "Connect via...": after an error nothing loads. A second visit of Connection asks one time more.
    @Test func anEmptyListSaysLoadingOnlyWhileARequestRuns() async {
        func note() -> [String] {
            app.menu.flatMap { row in if case .connectVia(let rows, _) = row { rows } else { [ViaRow]() } }
                .compactMap { if case .note(let text) = $0 { text } else { nil } }
        }
        app.open()
        await settle()
        client.answer(DaemonMessage(ok: true, state: .sample("off"), exits: [], relays: []))
        await settle()
        for visit in 1...2 {
            app.locationsShown()
            #expect(client.sent.count == 1 + visit && app.isLoadingLists)
            #expect(note() == ["Loading Locations..."])
            await answer(.refresh, .apiUnreachable)
            #expect(note() == ["No exit servers found"])
        }
    }

    // MARK: A log out that fails

    /// AN-3. The daemon has no account in memory then, but the number is still in its file.
    @Test(arguments: [Command.logout, .deleteAccount]) func aLogOutThatCannotDeleteTheNumberStaysUntilOneWorks(command: Command) async {
        await start(.sample("off"))
        async let first = command == .logout ? app.logout() : app.deleteAccount()
        await settle()
        // The reply can come before the state.
        await answer(command, .saveFailed)
        #expect(await first == .saveFailed)
        await push(.sample("off") { $0.pins = [] })
        #expect(app.hasFailedLogout)
        await push(.sample("loggedOut"))
        #expect(app.wording.page == .login && app.hasFailedLogout)
        // The same service, after a change of the user at the screen.
        app.sessionChanged(isActive: false)
        app.sessionChanged(isActive: true)
        await start(.sample("loggedOut"))
        #expect(app.hasFailedLogout)
        for error in [Code.saveFailed, .other, nil] {
            async let again = app.logout()
            await settle()
            #expect(client.sent.last == .logout)
            await answer(.logout, error)
            #expect(await again == error && app.hasFailedLogout == (error != nil))
        }
        #expect(Texts.logOutAgain == "The account number can still be on this Mac. Free some space, then log out again.")
    }

    /// A new login writes the file again. After a new start of the service, the old account is back in Account.
    @Test func anAccountEndsTheTextOfTheFailedLogOut() async {
        await start(.sample("off"))
        async let logout = app.logout()
        await settle()
        await answer(.logout, .saveFailed)
        _ = await logout
        await push(.sample("loggedOut"))
        #expect(app.hasFailedLogout)
        await push(.sample("off"))
        #expect(!app.hasFailedLogout)
    }

    /// EX-119.
    @Test func afterThePaymentPageTheAccountIsReadEachMinuteForTenMinutes() async {
        await start(.sample("off"))
        app.becameActive()
        await clock.advance(by: .seconds(1000))
        #expect(client.sent == [.hello])
        app.paymentOpened()
        app.becameActive()
        await answer(.refresh)
        #expect(client.sent == [.hello, .refresh(.account)])
        for minute in 1...12 {
            await clock.advance(by: .seconds(60))
            await answer(.refresh)
            #expect(client.sent.count == 2 + min(minute, 10))
        }
        app.becameActive()
        #expect(client.sent.count == 12)
        // The daemon does it for a new account. The app only looks when the user comes back.
        await push(.sample("newAccount"))
        app.paymentOpened()
        await clock.advance(by: .seconds(120))
        #expect(client.sent.count == 12)
        app.becameActive()
        #expect(client.sent.count == 13 && client.sent.last == .refresh(.account))
    }

    /// DESIGN §8.9.
    @Test func theModelDoesNotKeepTheAccountNumber() async throws {
        await start(.sample("connected"))
        async let number = app.accountNumber()
        await settle()
        client.answer(try Fixture.decode("replies", "number"), to: .accountNumber)
        #expect(await number == testAccount)
        await settle()
        var text = ""
        dump(app, to: &text)
        #expect(text.contains("Gothenburg") && !text.contains(testAccount))
    }
}
