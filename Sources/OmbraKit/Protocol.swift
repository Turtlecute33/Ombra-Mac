import Foundation

// The IPC contract with the daemon (DESIGN §7.4 to §7.6). The types mirror `daemon/src/protocol.rs`, and `fixtures/ipc.json`
// has an example of each message. They are `nonisolated`, because the queue of the client decodes them.

public nonisolated enum Command: String, Codable, CaseIterable, Sendable {
    case hello, connect, disconnect, login, logout, createAccount, endNewAccount, accountNumber, deleteAccount
    case set, pin, refresh, rotateKey, traffic, trial, log
}

/// A choice in one of the two lists (DESIGN §7.4.1). As an exit, `any` is Quick Connect and `one` is a server. As an entry relay,
/// `any` is Fastest and `one` is a relay.
public nonisolated enum Place: Codable, Hashable, Sendable {
    case any, country(String), city(City), one(String)

    private enum CodingKeys: CodingKey { case country, city, id }

    public init(from decoder: any Decoder) throws {
        let fields = try decoder.container(keyedBy: CodingKeys.self)
        func text(_ key: CodingKeys) throws -> String? { try fields.decodeIfPresent(String.self, forKey: key) }
        self = switch try (text(.id), text(.country), text(.city)) {
        case (nil, nil, nil): .any
        case (nil, let country?, nil): .country(country)
        case (nil, let country?, let city?): .city(City(country: country, city: city))
        case (let id?, nil, nil): .one(id)
        default: throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "not a place"))
        }
    }

    public func encode(to encoder: any Encoder) throws {
        // `any` is an object without a field.
        var fields = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .any: break
        case .country(let country): try fields.encode(country, forKey: .country)
        case .city(let city): try city.encode(to: encoder)
        case .one(let id): try fields.encode(id, forKey: .id)
        }
    }
}

/// The codes are opaque. Only a text shows them in upper case (DESIGN §7.4.1).
public nonisolated struct City: Codable, Hashable, Sendable {
    public var country, city: String

    public init(country: String, city: String) { (self.country, self.city) = (country, city) }
}

/// The number in a message. No text of it shows the digits: not a log line, not `dump`, and not a crash report (AN-9).
public nonisolated struct AccountNumber: Codable, Equatable, Sendable, CustomStringConvertible, CustomDebugStringConvertible,
                                         CustomReflectable {
    let digits: String

    init(_ digits: String) { self.digits = digits }
    public init(from decoder: any Decoder) throws { digits = try decoder.singleValueContainer().decode(String.self) }

    public func encode(to encoder: any Encoder) throws {
        var value = encoder.singleValueContainer()
        try value.encode(digits)
    }

    public var description: String { "AccountNumber" }
    public var debugDescription: String { description }
    public var customMirror: Mirror { Mirror(self, children: [:]) }
}

/// The list that a `Place` belongs to.
public nonisolated enum Side: String, Codable, Sendable { case exit, entry }

public nonisolated enum Refresh: String, Codable, Sendable { case account, lists }

/// An entry of one of the two lists. `name` is the name of its city.
public nonisolated protocol Host: Identifiable, Hashable, Sendable where ID == String {
    var country: String { get }
    var city: String { get }
    var name: String { get }
    /// The hosting company. Nil: not known.
    var hosting: String? { get }
}

/// An exit server. `server` is its name at the provider, and `site` is the data centre.
public nonisolated struct Server: Codable, Host {
    public var id, country, city, name, server, provider, page, home: String
    public var site, tier: Int
    public var hosting: String?
}

/// An entry relay. It has no name of its own: `id` is the name.
public nonisolated struct Relay: Codable, Host {
    public var id, country, city, name, address: String
    public var ports: [Int]
    public var hosting: String?
}

public nonisolated enum Transport: String, Codable, Sendable { case stealth, speed, tcpTls }

/// The settings that one `set` changes. Nil is absent in the JSON: no change (DESIGN §7.4.4).
public nonisolated struct Change: Codable, Equatable, Sendable {
    public var entry: Place?
    public var transport: Transport?
    public var padding, smallMtu: Bool?
    public var speedMtu: Int?
    /// Always the full value.
    public var hosting: DaemonState.Hosting?
    public var lan, strict, killSwitch, connectAtLaunch: Bool?
    /// Always the full value.
    public var dns: DaemonState.DNS?
    public var detailedLog: Bool?
    /// The empty text is the default of the core.
    public var sniHost: String?
    public var keyAge: Int?

    public init(entry: Place? = nil, transport: Transport? = nil, padding: Bool? = nil, smallMtu: Bool? = nil,
                speedMtu: Int? = nil, hosting: DaemonState.Hosting? = nil, lan: Bool? = nil, strict: Bool? = nil,
                killSwitch: Bool? = nil, connectAtLaunch: Bool? = nil, dns: DaemonState.DNS? = nil, detailedLog: Bool? = nil,
                sniHost: String? = nil, keyAge: Int? = nil) {
        (self.entry, self.transport, self.padding, self.smallMtu) = (entry, transport, padding, smallMtu)
        (self.speedMtu, self.hosting, self.lan, self.strict) = (speedMtu, hosting, lan, strict)
        (self.killSwitch, self.connectAtLaunch) = (killSwitch, connectAtLaunch)
        (self.dns, self.detailedLog, self.sniHost, self.keyAge) = (dns, detailedLog, sniHost, keyAge)
    }
}

/// One command with its fields (DESIGN §7.4.2). No field is null: nil is absent in the JSON.
public nonisolated struct Request: Codable, Equatable, Sendable {
    /// The fields of all commands without those of `set`.
    struct Fields: Codable, Equatable, Sendable {
        var account: AccountNumber?
        var exit, place: Place?
        var side: Side?
        var referral, on, detailed: Bool?
        var what: Refresh?
    }

    private enum CodingKeys: CodingKey { case cmd }

    /// The largest message to the daemon in bytes (DESIGN §7.6).
    static let maxBytes = 4096

    public let cmd: Command
    let fields: Fields
    let change: Change

    private init(_ cmd: Command, _ fields: Fields = Fields(), change: Change = Change()) {
        (self.cmd, self.fields, self.change) = (cmd, fields, change)
    }

    public static let hello = Request(.hello)
    public static let disconnect = Request(.disconnect)
    public static let logout = Request(.logout)
    public static let endNewAccount = Request(.endNewAccount)
    public static let accountNumber = Request(.accountNumber)
    public static let deleteAccount = Request(.deleteAccount)
    public static let rotateKey = Request(.rotateKey)
    public static let traffic = Request(.traffic)
    public static let trial = Request(.trial)

    /// Nil: the last used choice. While the VPN is wanted, nil means "try now" (DESIGN §6.3).
    public static func connect(_ exit: Place?) -> Request { Request(.connect, Fields(exit: exit)) }

    /// The daemon accepts only 20 digits, without spaces.
    public static func login(account: String) -> Request { Request(.login, Fields(account: AccountNumber(account))) }

    public static func createAccount(referral: Bool) -> Request { Request(.createAccount, Fields(referral: referral)) }

    public static func set(_ change: Change) -> Request { Request(.set, change: change) }

    /// An exit pin is a city, and an entry pin is one relay. It never connects.
    public static func pin(_ place: Place, side: Side, on: Bool) -> Request {
        Request(.pin, Fields(place: place, side: side, on: on))
    }

    public static func refresh(_ what: Refresh) -> Request { Request(.refresh, Fields(what: what)) }

    public static func log(detailed: Bool) -> Request { Request(.log, Fields(detailed: detailed)) }

    /// `cmd`, `fields` and `change` are one flat object.
    public init(from decoder: any Decoder) throws {
        cmd = try decoder.container(keyedBy: CodingKeys.self).decode(Command.self, forKey: .cmd)
        fields = try Fields(from: decoder)
        change = try Change(from: decoder)
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(cmd, forKey: .cmd)
        try fields.encode(to: encoder)
        try change.encode(to: encoder)
    }

    /// Nil if the text is too long for the daemon.
    func json() -> String? {
        guard let data = try? JSONEncoder().encode(self), data.count <= Self.maxBytes else { return nil }
        return String(decoding: data, as: UTF8.self)
    }
}

/// A reply or a push (DESIGN §7.4.2, §7.4.3). Each one has only some of the fields.
public nonisolated struct DaemonMessage: Codable, Equatable, Sendable {
    public var ok: Bool?
    public var error: Code?
    // hello and the pushes
    public var version: String?
    public var state: DaemonState?
    public var exits: [Server]?
    public var relays: [Relay]?
    /// The answer to `accountNumber`. It goes only to the view that asked.
    public var number: AccountNumber?
    // traffic: the session, its connected time, the bytes since its start, and the last latency
    public var connection: String?
    public var ms, up, down, latencyMs: Int?
    /// The answer to `trial`.
    public var available: Bool?
    /// The answer to `log`.
    public var text: String?
}

/// All that the daemon says about the VPN and the account (DESIGN §7.4.3).
public nonisolated struct DaemonState: Codable, Equatable, Sendable {
    public nonisolated enum Phase: String, Codable, CaseIterable, Sendable { case off, connecting, connected }

    /// The last self-test. `off`: not locked, or no result yet.
    public nonisolated enum Lock: String, Codable, CaseIterable, Sendable { case off, ok, broken }

    /// Only while connected. The keys are base64.
    public nonisolated struct Tunnel: Codable, Equatable, Sendable {
        public var exit: Server
        public var relay: Relay
        public var transport: Transport
        public var exitKey, ownKey: String
    }

    /// The daemon is the only owner of these values (DESIGN §7.4.4).
    public nonisolated struct Settings: Codable, Equatable, Sendable {
        public var entry: Place
        public var transport: Transport
        public var padding, smallMtu: Bool
        public var speedMtu: Int
        public var hosting: Hosting
        public var lan, strict, killSwitch, connectAtLaunch, detailedLog: Bool
        public var dns: DNS
        /// Empty: the default of the core.
        public var sniHost: String
        /// Days. 0: a new key at each connect.
        public var keyAge: Int
        /// The IDs of the pinned relays. Only `pin` changes them.
        public var pinnedRelays: [String]
    }

    /// Which hosting companies the entry relay and the exit can be at (EX-203). `Hosting.swift` has its functions.
    public nonisolated struct Hosting: Codable, Equatable, Sendable {
        /// The two hops must be at two different companies.
        public var different: Bool
        /// In the order of the daemon: sorted.
        public var excludedEntry, excludedExit: [String]
    }

    public nonisolated struct DNS: Codable, Equatable, Sendable {
        public nonisolated enum Mode: String, Codable, CaseIterable, Sendable { case obscura, custom, system }

        public var mode: Mode
        public var servers: [String]
        /// The block lists of Obscura DNS. They keep their values with another mode.
        public var block: Block
    }

    public nonisolated struct Block: Codable, Equatable, Sendable {
        public var ads, trackers, malware, adult, gambling, social: Bool
    }

    /// DESIGN §7.4.6. Times are Unix seconds.
    public nonisolated struct Account: Codable, Equatable, Sendable {
        public var loggedIn: Bool
        /// The user of this app logged in to the account. Only then are the number and its pages there (DESIGN §7.3).
        public var mine: Bool
        /// The creation flow is open.
        public var newAccount: Bool
        /// The last answer of the API.
        public var checked: Int?
        /// True while nobody knows.
        public var active: Bool
        public var plan: Plan?
        /// Only for `paymentFailed`.
        public var store: Store?
        /// The end of the time or of the credit, or the next payment.
        public var until: Int?
        public var renews: Bool
        public var funding: Funding?
        /// Only for `renewing`: the end of the top-up credit, if it is after `until`.
        public var creditUntil: Int?
        public var freeMonth, hasCredit, appleActive: Bool
    }

    public nonisolated enum Plan: String, Codable, CaseIterable, Sendable {
        case notStarted, expired, paymentFailed, freeTrial, renewing, cancelled, subscriptionAfterTopUp, expires, active
    }

    public nonisolated enum Store: String, Codable, CaseIterable, Sendable { case apple, google, stripe }

    public nonisolated enum Funding: String, Codable, CaseIterable, Sendable { case freeTrial, topUp, stripe, apple, google }

    public var phase: Phase
    /// A working tunnel broke.
    public var reconnecting: Bool
    /// The Mac has a network.
    public var online: Bool
    public var lock: Lock
    /// Connections from before the connect can be open (DESIGN §6.11).
    public var oldFlows: Bool
    /// The most important one. In the phase `off` only `serviceFault` or `unlockFailed`.
    public var problem: Code?
    /// The choice of the running connect or tunnel. Nil while `off`.
    public var target: Place?
    public var tunnel: Tunnel?
    /// The last used choice that worked.
    public var last: Place
    /// The last choice that was not Quick Connect.
    public var lastChosen: Place?
    /// In the order of pinning.
    public var pins: [City]
    public var settings: Settings
    /// Nil in recovery mode.
    public var account: Account?
}

/// Command errors and problems, in the order of DESIGN §7.5.
public nonisolated enum Code: String, Codable, CaseIterable, Sendable {
    case serviceFault, unlockFailed, lockFailed, otherVpn, setupFailed, notLoggedIn, invalidAccount, accountExpired, noSlotsLeft
    case tooOld, unknownExit, noAllowedServer, udpBlocked, noInternet, noRelay, apiUnreachable, apiError, rateLimited, dnsFailed
    case signupLimit, timeout, invalidValue, saveFailed, other

    /// A code that this app does not know is `other`, so that a newer daemon cannot break the app.
    public init(from decoder: any Decoder) throws {
        self = try Code(rawValue: decoder.singleValueContainer().decode(String.self)) ?? .other
    }
}
