import Foundation
import Testing
@testable import OmbraKit

/// Not a real number: the digits in order, and their check digit.
nonisolated let testAccount = "12345678901234567895"

/// `fixtures/ipc.json`. The Rust tests read the same file.
enum Fixture {
    static func part<T>(_ name: String, as type: T.Type = [String: Any].self) throws -> T {
        let url = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../fixtures/ipc.json")
        let all = try #require(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
        return try #require(all[name] as? T)
    }

    static func decode<T: Decodable>(_ part: String, _ name: String) throws -> T {
        try JSONDecoder().decode(T.self, from: data(#require(self.part(part)[name])))
    }

    static func data(_ json: Any) throws -> Data {
        try JSONSerialization.data(withJSONObject: json, options: .sortedKeys)
    }

    /// One text for equal JSON. The daemon writes `null` for nothing and Swift writes no field, so `null` fields go away.
    static func text(_ json: Any) throws -> String {
        func withoutNulls(_ value: Any) -> Any {
            if let object = value as? [String: Any] { return object.filter { !($0.value is NSNull) }.mapValues(withoutNulls) }
            return (value as? [Any])?.map(withoutNulls) ?? value
        }
        return try String(decoding: data(withoutNulls(json)), as: UTF8.self)
    }

    /// Reads each example of a part as `T` and writes it again. No field may change or go away.
    static func roundTrip<T: Codable>(_ part: String, count: Int, as type: T.Type) throws {
        let examples: [String: Any] = try self.part(part)
        #expect(examples.count == count)
        for (name, example) in examples {
            let value: T = try decode(part, name)
            let written = try JSONSerialization.jsonObject(with: JSONEncoder().encode(value))
            #expect(try text(written) == text(example), "\(part).\(name)")
        }
    }
}

@Suite struct ProtocolTests {
    @Test func eachExampleOfTheFixtureHasTheSameFieldsInSwift() throws {
        try Fixture.roundTrip("requests", count: 29, as: Request.self)
        try Fixture.roundTrip("states", count: 10, as: DaemonState.self)
        try Fixture.roundTrip("replies", count: 10, as: DaemonMessage.self)
        try Fixture.roundTrip("pushes", count: 4, as: DaemonMessage.self)
    }

    @Test func eachRequestOfTheAppIsTheOneOfTheFixture() throws {
        let off = DaemonState.Block(ads: false, trackers: false, malware: false, adult: false, gambling: false, social: false)
        var block = off
        (block.ads, block.trackers) = (true, true)
        let gothenburg = Place.city(City(country: "SE", city: "got"))
        let requests: [String: Request] = [
            "hello": .hello, "disconnect": .disconnect, "logout": .logout, "endNewAccount": .endNewAccount,
            "accountNumber": .accountNumber, "deleteAccount": .deleteAccount, "rotateKey": .rotateKey, "traffic": .traffic,
            "trial": .trial, "connect": .connect(nil), "connectQuick": .connect(.any), "connectCountry": .connect(.country("SE")),
            "connectCity": .connect(gothenburg), "connectServer": .connect(.one("exit-1")), "login": .login(account: testAccount),
            "createAccount": .createAccount(referral: true),
            "setAll": .set(Change(
                entry: .one("relay-1"), transport: .speed, padding: false, smallMtu: true, speedMtu: 1400,
                hosting: .init(different: true, excludedEntry: ["Sample Hosting"],
                               excludedExit: ["Other Hosting", "Test Hosting"]),
                lan: false, strict: true, killSwitch: true, connectAtLaunch: true,
                dns: .init(mode: .custom, servers: ["192.0.2.53", "2001:db8::53"], block: block), detailedLog: true,
                sniHost: "cdn.example.org", keyAge: 0)),
            "setFastest": .set(Change(entry: .any)), "setStealth": .set(Change(transport: .stealth)),
            "setLan": .set(Change(lan: false)),
            "setDefaultSni": .set(Change(sniHost: "")), "setAllProviders": .set(Change(hosting: .allowAll)),
            "setSystemDns": .set(Change(dns: .init(mode: .system, servers: [], block: off))),
            "pinCity": .pin(gothenburg, side: .exit, on: true), "unpinRelay": .pin(.one("relay-1"), side: .entry, on: false),
            "refreshAccount": .refresh(.account), "refreshLists": .refresh(.lists), "log": .log(detailed: false),
            "detailedLog": .log(detailed: true),
        ]
        let examples: [String: Any] = try Fixture.part("requests")
        #expect(Set(examples.keys) == Set(requests.keys))
        #expect(Set(requests.values.map(\.cmd)) == Set(Command.allCases))
        for (name, request) in requests {
            let written = try JSONSerialization.jsonObject(with: Data(#require(request.json()).utf8))
            // No field of a command is null (N17), so this does not use `text`.
            #expect(try Fixture.data(written) == Fixture.data(#require(examples[name])), "\(name)")
            #expect(try Fixture.decode("requests", name) == request, "\(name)")
        }
    }

    @Test func aConnectedStateHasItsValues() throws {
        let state = DaemonState.sample("connected")
        let gothenburg = Place.city(City(country: "SE", city: "got"))
        #expect(state.phase == .connected && state.lock == .ok && state.online && !state.reconnecting && !state.oldFlows)
        #expect(state.problem == nil && state.target == gothenburg && state.last == gothenburg && state.lastChosen == gothenburg)
        let hello: DaemonMessage = try Fixture.decode("replies", "hello")
        #expect(state.tunnel?.exit == hello.exits?.first && state.tunnel?.relay == hello.relays?.first)
        #expect(state.tunnel?.transport == .stealth && state.tunnel?.exit.site == 3 && state.tunnel?.relay.ports == [443, 50000])
        #expect(state.tunnel?.exit.hosting == "Example Hosting" && hello.exits?.last?.hosting == nil)
        #expect(state.settings.hosting == .allowAll)
        #expect(state.settings.entry == .any && state.settings.dns.mode == .obscura && state.settings.keyAge == 30)
        #expect(state.account == .init(
            loggedIn: true, mine: true, newAccount: false, checked: 1_798_000_000, active: true, plan: .expires, store: nil,
            until: 1_798_761_600, renews: false, funding: .topUp, creditUntil: nil, freeMonth: false, hasCredit: true,
            appleActive: false))
    }

    /// AN-9. A log line or a crash report with one of these values must not have the number.
    @Test func theAccountNumberIsNotInTheTextOfAMessage() throws {
        let answer: DaemonMessage = try Fixture.decode("replies", "number")
        #expect(answer.number?.digits == testAccount)
        for value in [Request.login(account: testAccount), answer, AccountNumber(testAccount)] as [Any] {
            var text = "\(value) \(String(reflecting: value))"
            dump(value, to: &text)
            #expect(text.contains("AccountNumber") && !text.contains(testAccount.prefix(4)), "\(type(of: value))")
        }
    }

    @Test func recoveryModeHasNoAccount() {
        let state = DaemonState.sample("recovery")
        #expect(state.account == nil && state.problem == .serviceFault)
    }

    @Test(arguments: [#"{"city":"got"}"#, #"{"country":"SE","id":"exit-1"}"#, #"{"country":1}"#, "[]"])
    func otherFieldsAreNoPlace(text: String) {
        #expect(throws: DecodingError.self) { try JSONDecoder().decode(Place.self, from: Data(text.utf8)) }
    }

    @Test func theCodesHaveTheNamesAndTheOrderOfTheTable() throws {
        #expect(try Fixture.part("codes", as: [String].self) == Code.allCases.map(\.rawValue))
        #expect(Code.allCases.count == 24)
    }

    @Test func anUnknownCodeIsOther() throws {
        let reply = try JSONDecoder().decode(DaemonMessage.self, from: Data(#"{"error":"codeOfTomorrow"}"#.utf8))
        #expect(reply == DaemonMessage(error: .other))
        var state = try #require(Fixture.part("states")["connected"] as? [String: Any])
        state["problem"] = "codeOfTomorrow"
        #expect(try JSONDecoder().decode(DaemonState.self, from: Fixture.data(state)).problem == .other)
    }

    @Test func anUnknownFieldIsIgnoredAndAWrongValueIsAnError() throws {
        var state = try #require(Fixture.part("states")["off"] as? [String: Any])
        state["fieldOfTomorrow"] = 1
        #expect(try JSONDecoder().decode(DaemonState.self, from: Fixture.data(state)) == Fixture.decode("states", "off"))
        state["phase"] = "phaseOfTomorrow"
        #expect(throws: DecodingError.self) { try JSONDecoder().decode(DaemonState.self, from: Fixture.data(state)) }
    }

    /// The same values as in the tests of `protocol.rs`: else the field accepts a server, and the daemon answers `invalidValue`.
    @Test func theCheckOfADNSServerAgreesWithTheDaemon() {
        for good in ["9.9.9.9", "2620:fe::fe", "::ffff:9.9.9.9", "64:ff9b::1.1.1.1", "1::", "223.255.255.255", "172.32.0.1", "fec0::1"] {
            #expect(Checks.dns(good, in: ["1.1.1.1"]) == nil, "\(good)")
        }
        for bad in ["127.0.0.53", "::1", "::ffff:127.0.0.1", "0.0.0.0", "::", "::ffff:0.0.0.0", "224.0.0.251", "239.255.255.250",
                    "ff02::fb", "10.0.0.1", "::ffff:192.168.1.1", "::ffff:169.254.1.1", "fdff::1", "febf::1", "255.255.255.255"] {
            #expect(Checks.dns(bad, in: []) != nil, "\(bad)")
        }
        #expect(Checks.dns("2001:DB8:0:0::1", in: ["2001:db8::1"]) == .duplicate)
        #expect(Checks.dns("::ffff:9.9.9.9", in: ["9.9.9.9"]) == .duplicate)
        #expect(Checks.dns("9.9.9.9", in: ["::ffff:9.9.9.9"]) == .duplicate)
    }

    @Test func aRequestHasAtMost4096Bytes() throws {
        let rest = try #require(Request.login(account: "").json()).utf8.count
        #expect(Request.login(account: String(repeating: "1", count: 4096 - rest)).json()?.utf8.count == 4096)
        #expect(Request.login(account: String(repeating: "1", count: 4097 - rest)).json() == nil)
        // The limit is in bytes, not in characters.
        #expect(Request.login(account: String(repeating: "é", count: 2100)).json() == nil)
    }
}
