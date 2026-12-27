import OmbraKit
import ServiceManagement
import SwiftUI

/// One picture: a page in one state.
struct Scene {
    enum Act {
        case connect(Place?), choose(Place), disconnect, disconnectToSignIn, logOut, open(WebPage), show(Navigator.SettingsPart)
        case showEntry
    }

    let name: String
    /// A state of the fixture. Nil: the service does not answer.
    var state: String?
    var section = Navigator.Section.connection
    /// The first size of the window (UI 2.1).
    var width: CGFloat = 920, height: CGFloat = 700
    /// "Advanced" and "Speed test tips".
    var isOpen = false
    /// The time in the state is longer than each wait of the app.
    var isLate = false
    /// The session ends after the first answer.
    var isLost = false
    var hasLists = true
    var isLoginAsked = true
    var donateAfter = Date.distantFuture
    /// Of the page G2: the version on the disk (the running one is "1"), and what macOS says about the service.
    var installed = "1"
    var status = SMAppService.Status.enabled
    var hasHomebrew = true
    /// In place of the root view.
    var page: AnyView?
    /// An error for a command, or nil for no answer. `refresh` and `rotateKey` work without it, and all others wait for ever.
    var errors: [Command: Code?] = [:]
    /// These errors start after the page opened.
    var lateErrors: [Command: Code?] = [:]
    /// What the user did: a command, a text in the first field of the window, and then the labels of the buttons to press.
    var act: Act?
    var text: String?
    var press: [String] = []
    /// The labels in `press` are those of buttons in the toolbar.
    var pressesToolbar = false
    var change: (inout DaemonState) -> Void = { _ in }

    static let root = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../..").standardizedFileURL

    private static let zurich = Place.city(City(country: "CH", city: "zrh"))
    private static let server = Place.one("exit-1")

    /// The number at the start of a name is the row of UI 3.1.
    static let all = states + notices + location + pages

    static let banner = (front: Scene(name: "front", state: "connected"),
                         back: Scene(name: "back", state: "connected", section: .location))

    private static let states = [
        Scene(name: "01-loading"),
        Scene(name: "01-loading-vpn-was-on", state: "connected", isLost: true),
        Scene(name: "02-no-answer", isLate: true),
        Scene(name: "02-no-answer-vpn-was-on", state: "connected", isLate: true, isLost: true),
        Scene(name: "02-no-answer-updated", isLate: true, installed: "2"),
        Scene(name: "02-no-answer-off", isLate: true, status: .requiresApproval),
        Scene(name: "02-no-answer-missing", isLate: true, status: .notFound, hasHomebrew: false),
        Scene(name: "03-service-fault", state: "recovery"),
        Scene(name: "03-service-fault-lock-did-not-open", state: "recovery", errors: [.disconnect: .unlockFailed],
              act: .disconnect) { $0.phase = .off },
        Scene(name: "04-disconnecting", state: "connected", act: .disconnect),
        Scene(name: "05-lock-did-not-open", state: "off") { $0.problem = .unlockFailed },
        Scene(name: "06-login-vpn-on", state: "loggedOut") { $0.phase = .connecting },
        // The popover must not go over the edge: behind its glass there is nothing then.
        Scene(name: "06-login-no-answer", state: "loggedOut", width: 1000, isLate: true, act: .disconnect,
              press: [Fix.help.label]) {
            $0.phase = .connecting
        },
        Scene(name: "06-login-lock-did-not-open", state: "loggedOut") { $0.problem = .unlockFailed },
        Scene(name: "07-login", state: "loggedOut", errors: [.trial: .other]),
        Scene(name: "07-login-wrong-number", state: "loggedOut", text: "12345678901234567890"),
        Scene(name: "07-login-after-failed-log-out", state: "loggedOut", errors: [.logout: .saveFailed], act: .logOut),
        Scene(name: "07-login-refused", state: "loggedOut", errors: [.createAccount: .signupLimit], press: [Texts.startTrial]),
        Scene(name: "08-no-time-expired", state: "off") { $0.endAccount(.expired) },
        Scene(name: "08-no-time-not-started", state: "off") { $0.endAccount(.notStarted) },
        Scene(name: "08-no-time-payment-failed", state: "off") { $0.endAccount(.paymentFailed) },
        Scene(name: "09-offline", state: "off") { $0.online = false },
        Scene(name: "10-off", state: "off"),
        Scene(name: "10-off-validating", state: "off") { $0.account?.checked = nil },
        // The badge of UI 2.6 in words, below the buttons.
        Scene(name: "10-off-account-ends-soon", state: "off") { $0.account?.until = 1_798_761_600 },
        Scene(name: "10-off-no-lists", state: "off", hasLists: false, errors: [.refresh: nil]) {
            ($0.last, $0.lastChosen, $0.pins) = (.any, nil, [])
        },
        Scene(name: "11-cannot-connect", state: "connected") { $0.wait(.lockFailed); $0.settings.strict = true },
        Scene(name: "11-cannot-connect-too-old", state: "connected") { $0.wait(.tooOld) },
        Scene(name: "11-cannot-connect-hosting", state: "connected") {
            $0.wait(.noAllowedServer)
            ($0.target, $0.settings.hosting.excludedExit) = (server, ["Example Hosting"])
        },
        Scene(name: "12-offline-vpn-on", state: "reconnectingOffline"),
        Scene(name: "13-changing", state: "connected", act: .connect(zurich)),
        Scene(name: "14-reconnecting", state: "connected") { $0.wait(); $0.reconnecting = true },
        Scene(name: "15-connecting", state: "connected") { $0.wait(); $0.target = server },
        Scene(name: "15-connecting-quick", state: "connected") { $0.wait(); $0.target = .any },
        Scene(name: "15-connecting-no-answer", state: "connected", isLate: true) { $0.wait() },
        Scene(name: "15-connecting-no-relay", state: "connected", isLate: true) { $0.wait(.noRelay) },
        Scene(name: "15-connecting-server-down", state: "connected", isLate: true) { $0.wait(.other); $0.target = server },
        Scene(name: "15-connecting-no-lock", state: "connected") { $0.wait(); $0.lock = .broken; $0.settings.strict = true },
        Scene(name: "16-other-vpn", state: "otherVpn"),
        Scene(name: "17-protected", state: "connected"),
        Scene(name: "17-protected-hosting", state: "connected") { $0.exclude() },
        Scene(name: "18-old-flows", state: "connectedWithOldFlows"),
        Scene(name: "19-lock-not-tested", state: "connected") { $0.lock = .off },
        Scene(name: "20-lock-broken", state: "connected") { $0.lock = .broken },
        // The smallest window with the longest notice: the route is next to the notice, not below it (UQ-1).
        Scene(name: "20-lock-broken-smallest", state: "connected", width: 860, height: 652) {
            ($0.lock, $0.settings.strict, $0.settings.dns.mode) = (.broken, true, .system)
        },
        // A Mac without internet can have a lock that works: its sign is not red (UQ-3).
        Scene(name: "12-offline-vpn-on-lock", state: "reconnectingOffline") { $0.lock = .ok },
        Scene(name: "20-dns-failed", state: "connected") { $0.lock = .off; $0.problem = .dnsFailed },
    ]

    private static let notices = [
        Scene(name: "notice-stuck", state: "connected", isLate: true, act: .disconnect),
        Scene(name: "notice-sign-in-now", state: "off", act: .disconnectToSignIn),
        Scene(name: "notice-connect-refused", state: "off", errors: [.connect: .lockFailed], act: .connect(nil)) {
            $0.settings.strict = true
        },
        Scene(name: "notice-old-flows", state: "connectedWithOldFlows") { $0.settings.strict = true },
        Scene(name: "notice-donation", state: "connected", donateAfter: .distantPast),
        Scene(name: "popover-lock", state: "connectedWithOldFlows", width: 1000, press: ["Leak lock on"]),
        Scene(name: "dialog-another-server", state: "connected", press: [Texts.anotherServer]),
        // The last relay has no known company.
        Scene(name: "dialog-hosting", state: "off", section: .location, act: .choose(zurich)) {
            ($0.settings.entry, $0.settings.hosting.different) = (.one("relay-6"), true)
        },
        Scene(name: "dialog-web-page", state: "connected", act: .open(.releases)) { $0.wait() },
    ]

    private static let location = [
        Scene(name: "location", state: "connected", section: .location) { $0.pins = [City(country: "CH", city: "zrh")] },
        // An open country and an open city.
        Scene(name: "location-open", state: "connected", section: .location, height: 1000,
              press: [Texts.showCities("Sweden"), Texts.showServers("Gothenburg")]) {
            $0.pins = [City(country: "CH", city: "zrh")]
        },
        Scene(name: "popover-details", state: "connected", width: 1100, press: [Texts.details]),
        // A click on a row: its selection, and the spinner of the connect. The second label is the one that VoiceOver gets for the
        // row of a city below its country.
        Scene(name: "location-selected", state: "off", section: .location,
              press: [Texts.showCities("Canada"), "Toronto, Canada, 2 servers"]),
        // Another VPN has the traffic, so no word here says "Connected" (AP-15).
        Scene(name: "location-other-vpn", state: "otherVpn", section: .location),
        Scene(name: "location-lock-broken", state: "connected", section: .location) { $0.lock = .broken },
        Scene(name: "location-one-server", state: "connectedWithOldFlows", section: .location),
        Scene(name: "location-hosting", state: "connected", section: .location, height: 1000,
              press: [Texts.showCities("Sweden"), Texts.showServers("Stockholm")]) { $0.exclude() },
        Scene(name: "location-changing", state: "connected", section: .location, act: .connect(zurich)),
        Scene(name: "location-search", state: "connected", section: .location, text: "se-got-wg-002"),
        Scene(name: "location-no-match", state: "connected", section: .location, text: "Atlantis"),
        Scene(name: "location-offline", state: "off", section: .location) { $0.online = false },
        Scene(name: "location-no-time", state: "off", section: .location) { $0.endAccount(.expired) },
        Scene(name: "location-loading", state: "off", section: .location, hasLists: false, errors: [.refresh: nil]),
        Scene(name: "location-no-list", state: "off", section: .location, hasLists: false, errors: [.refresh: .apiUnreachable]),
        Scene(name: "location-entry", state: "connected", section: .location, act: .showEntry,
              press: [Texts.showCities("Germany"), Texts.showRelays("Berlin")]) {
            $0.settings.entry = .one("relay-4")
            $0.settings.pinnedRelays = ["relay-4", "relay-5"]
        },
        Scene(name: "location-entry-loading", state: "off", section: .location, hasLists: false, errors: [.refresh: nil],
              act: .showEntry),
        Scene(name: "location-entry-no-list", state: "off", section: .location, hasLists: false,
              errors: [.refresh: .apiUnreachable], act: .showEntry),
    ]

    private static let pages = [
        Scene(name: "open-at-login", state: "off", isLoginAsked: false),
        // The VPN of another user of this Mac.
        Scene(name: "open-at-login-vpn-on", state: "connected", isLoginAsked: false),
        Scene(name: "new-account", state: "newAccount"),
        Scene(name: "new-account-vpn-on", state: "newAccount") { $0.phase = .connecting },
        Scene(name: "dialog-payment", state: "newAccount", press: [Texts.newSaved, Texts.newProceed]),
        Scene(name: "dialog-leave-account", state: "newAccount", press: [Texts.newOther]),
        Scene(name: "new-account-active", state: "newAccount", press: [Texts.newSaved]) { $0.account?.active = true },
        Scene(name: "account", state: "connected", section: .account),
        Scene(name: "account-expires-soon", state: "off", section: .account) { $0.account?.until = 1_798_761_600 },
        // The smallest window: the badge is not cut (AP-26).
        Scene(name: "account-smallest", state: "off", section: .account, width: 860, height: 652) {
            $0.account?.until = 1_798_761_600
        },
        Scene(name: "account-refresh-failed", state: "connected", section: .account,
              lateErrors: [.refresh: .apiUnreachable], press: [Texts.refresh]),
        Scene(name: "account-renewing", state: "connected", section: .account) { $0.subscribe() },
        Scene(name: "account-payment-failed", state: "off", section: .account) { $0.endAccount(.paymentFailed) },
        Scene(name: "account-not-mine", state: "otherVpn", section: .account),
        Scene(name: "account-loading", state: "off", section: .account, errors: [.refresh: nil]) { $0.forgetAccount() },
        Scene(name: "account-unknown", state: "off", section: .account, errors: [.refresh: .apiUnreachable]) { $0.forgetAccount() },
        Scene(name: "dialog-log-out", state: "connected", section: .account, press: [Texts.logOut]),
        Scene(name: "dialog-delete-account", state: "connected", section: .account, press: [Texts.deleteAccount]),
        Scene(name: "settings", state: "connected", section: .settings) { $0.settings.dns.block.ads = true },
        Scene(name: "settings-protocol", state: "connected", section: .settings, act: .show(.protocol)),
        // The block list has a note for an exit that is not from Mullvad.
        Scene(name: "settings-dns", state: "connected", section: .settings, height: 900, act: .show(.dns)) {
            $0.settings.dns.block.ads = true
        },
        Scene(name: "settings-leak", state: "connected", section: .settings, act: .show(.leakPrevention)),
        Scene(name: "settings-advanced", state: "connected", section: .settings, act: .show(.advanced)),
        // The other choice of nearly each setting.
        Scene(name: "settings-changed", state: "connecting", section: .settings, height: 800) { $0.lock = .broken },
        Scene(name: "settings-changed-protocol", state: "connecting", section: .settings, height: 800, act: .show(.protocol)),
        Scene(name: "settings-changed-dns", state: "connecting", section: .settings, act: .show(.dns)),
        Scene(name: "settings-changed-leak", state: "connecting", section: .settings, act: .show(.leakPrevention)) {
            $0.lock = .broken
        },
        // The results of two controls: a switch that the daemon refuses, and a new key.
        Scene(name: "settings-results", state: "connected", section: .settings, errors: [.set: .lockFailed],
              act: .show(.leakPrevention), press: [Texts.strict]) { $0.lock = .off },
        Scene(name: "settings-results-key", state: "connected", section: .settings, act: .show(.advanced),
              press: [Texts.rotateKey]),
        Scene(name: "settings-hosting", state: "connected", section: .settings, height: 1000, act: .show(.hosting)) {
            $0.exclude()
        },
        Scene(name: "settings-hosting-no-server", state: "off", section: .settings, height: 900, act: .show(.hosting)) {
            $0.settings.hosting.excludedEntry = ["Example Hosting", "Sample Hosting", "Test Hosting"]
        },
        Scene(name: "help", state: "connected", section: .help, height: 1240, isOpen: true),
        Scene(name: "about", state: "connected", section: .about, height: 1160),
        Scene(name: "licences", height: 512, page: AnyView(LicencesView(folder: root.appending(path: "Resources/Licences")))),
    ]

    func act(_ app: AppModel, _ navigator: Navigator) {
        switch act {
        case .connect(let place): app.connect(place)
        case .choose(let place): navigator.connect(place)
        case .disconnect: app.disconnect()
        case .disconnectToSignIn: app.disconnectToSignIn()
        case .logOut: Task { _ = await app.logout() }
        case .open(let page): navigator.open(page)
        case .show(let part): navigator.settingsPart = part
        case .showEntry: navigator.side = .entry
        case nil: break
        }
    }

    /// The answers of the fake service. A command without one waits for ever.
    func answers() throws -> [Command: DaemonMessage] {
        let fixture = try Fixture()
        var answers: [Command: DaemonMessage] = [
            .traffic: fixture.reply("traffic"), .refresh: fixture.reply("done"), .accountNumber: fixture.reply("number"),
            .trial: fixture.reply("trial"), .rotateKey: fixture.reply("done"),
        ]
        if case .disconnectToSignIn = act { answers[.disconnect] = fixture.reply("done") }
        answers[.hello] = state.map { fixture.hello($0, hasLists: hasLists, change) }
        for (command, code) in errors { answers[command] = code.map(fixture.error) }
        return answers
    }

    func lateAnswers() throws -> [Command: DaemonMessage] {
        let fixture = try Fixture()
        return lateErrors.compactMapValues { $0.map(fixture.error) }
    }
}

private extension DaemonState {
    /// Not connected yet, with a lock that works.
    mutating func wait(_ problem: Code? = nil) { (phase, tunnel, self.problem) = (.connecting, nil, problem) }

    mutating func endAccount(_ plan: Plan) {
        guard var account else { return }
        (account.active, account.plan, account.until) = (false, plan, nil)
        account.freeMonth = plan == .notStarted
        if plan == .paymentFailed { (account.store, account.funding) = (.apple, .apple) }
        self.account = account
    }

    mutating func subscribe() {
        guard var account else { return }
        (account.plan, account.renews, account.funding, account.creditUntil) = (.renewing, true, .stripe, 1_830_000_000)
        self.account = account
    }

    /// Hosting rules that the tunnel of the fixture obeys. One company is left for the exit.
    mutating func exclude() {
        (settings.hosting.different, settings.hosting.excludedExit) = (true, ["Sample Hosting", "Test Hosting"])
    }

    /// The daemon has no answer of the API yet.
    mutating func forgetAccount() {
        guard var account else { return }
        (account.plan, account.until, account.checked, account.funding) = (nil, nil, nil, nil)
        self.account = account
    }
}

/// The states and the answers of `fixtures/ipc.json`, with longer lists and an account with more time. All data is made up. The
/// tests read the same file, so each name is there.
private struct Fixture {
    private struct File: Decodable { var states: [String: DaemonState], replies: [String: DaemonMessage] }

    /// Country, code and name of a city, and the number of its servers.
    private static let cities = [
        ("SE", "got", "Gothenburg", 2), ("SE", "sto", "Stockholm", 3), ("DE", "ber", "Berlin", 1), ("DE", "fra", "Frankfurt", 2),
        ("CH", "zrh", "Zurich", 2), ("NO", "osl", "Oslo", 1), ("CA", "tor", "Toronto", 2), ("US", "nyc", "New York", 4),
        ("BR", "sao", "São Paulo", 1), ("JP", "tyo", "Tokyo", 2), ("ZA", "jnb", "Johannesburg", 1), ("AU", "syd", "Sydney", 2),
    ]

    /// The hosting companies of the servers, in turn, and of the relays. The last ones are not known.
    private static let companies: [String?] = ["Example Hosting", "Sample Hosting", "Test Hosting", "Example Hosting", nil]
    private static let relayCompanies: [String?] = ["Example Hosting", "Sample Hosting", "Example Hosting", "Test Hosting",
                                                    "Sample Hosting", nil]

    private let file: File

    init() throws {
        file = try JSONDecoder().decode(File.self, from: Data(contentsOf: Scene.root.appending(path: "fixtures/ipc.json")))
    }

    func reply(_ name: String) -> DaemonMessage { file.replies[name]! }

    func error(_ code: Code) -> DaemonMessage {
        var reply = reply("other")
        reply.error = code
        return reply
    }

    func hello(_ name: String, hasLists: Bool, _ change: (inout DaemonState) -> Void) -> DaemonMessage {
        var (hello, state) = (reply("hello"), file.states[name]!)
        if state.account?.until != nil { state.account?.until = 1_815_000_000 }
        change(&state)
        hello.state = state
        var (server, relay, servers, relays) = (hello.exits![0], hello.relays![0], [Server](), [Relay]())
        for (index, (country, city, name, count)) in Self.cities.enumerated() where hasLists {
            for number in 1...count {
                (server.id, server.server) = ("exit-\(servers.count + 1)", "\(country.lowercased())-\(city)-wg-00\(number)")
                (server.country, server.city, server.name) = (country, city, name)
                server.hosting = Self.companies[servers.count % 5]
                servers.append(server)
            }
            (relay.id, relay.address) = ("relay-\(index + 1)", "198.51.100.\(index + 7)")
            (relay.country, relay.city, relay.name) = (country, city, name)
            if index < 6 {
                relay.hosting = Self.relayCompanies[index]
                relays.append(relay)
            }
        }
        (hello.exits, hello.relays) = (servers, relays)
        // The lists and the tunnel agree: relay-4 is in Frankfurt.
        if hasLists && state.tunnel != nil { hello.state?.tunnel?.relay = relays[3] }
        return hello
    }
}
