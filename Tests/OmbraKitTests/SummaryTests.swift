import Testing
@testable import OmbraKit

/// The lines of the overview of Settings (UI 0.6).
@Suite nonisolated struct SummaryTests {
    private func state(_ change: (inout DaemonState) -> Void = { _ in }) throws -> DaemonState {
        var state = try #require(Moment(.off).state)
        change(&state)
        return state
    }

    @Test func theProtocolHasItsOptionInItsLine() throws {
        #expect(try state { ($0.settings.transport, $0.settings.padding) = (.stealth, true) }.protocolSummary == "Stealth, with padding")
        #expect(try state { ($0.settings.transport, $0.settings.padding) = (.stealth, false) }.protocolSummary == "Stealth")
        #expect(try state { ($0.settings.transport, $0.settings.speedMtu) = (.speed, 1400) }.protocolSummary == "Speed, MTU 1400")
        #expect(try state { $0.settings.transport = .tcpTls }.protocolSummary == "TCP/TLS")
    }

    @Test func theDNSLineHasTheListsOrTheFirstServer() throws {
        #expect(try state().dnsSummary == "Obscura DNS")
        #expect(try state { $0.settings.dns.block.ads = true }.dnsSummary == "Obscura DNS, 1 block list")
        #expect(try state { ($0.settings.dns.block.ads, $0.settings.dns.block.social) = (true, true) }.dnsSummary
            == "Obscura DNS, 2 block lists")
        #expect(try state { $0.settings.dns.mode = .system }.dnsSummary == "Installed DNS profile")
        // The exit of the fixture is not from Mullvad, so its lists do nothing while it is in use (UO-11).
        var on = try #require(Moment(.connected).state)
        #expect(!on.areBlockListsIdle && on.dnsSummary == "Obscura DNS")
        on.settings.dns.block.ads = true
        #expect(on.areBlockListsIdle && on.dnsSummary == "Obscura DNS, 1 block list, not used now")
        on.tunnel?.exit.provider = "Mullvad VPN"
        #expect(!on.areBlockListsIdle && on.dnsSummary == "Obscura DNS, 1 block list")
        #expect(try state { ($0.settings.dns.mode, $0.settings.dns.servers) = (.custom, ["9.9.9.9"]) }.dnsSummary == "Custom: 9.9.9.9")
        #expect(try state { ($0.settings.dns.mode, $0.settings.dns.servers) = (.custom, ["9.9.9.9", "1.1.1.1", "8.8.8.8"]) }.dnsSummary
            == "Custom: 9.9.9.9 and 2 more")
    }

    @Test func theHostingLineIsTheLineOfTheRoute() throws {
        #expect(try state().hostingSummary == "All providers")
        #expect(try state { $0.settings.hosting.different = true }.hostingSummary == "Different hosting providers")
    }

    /// With the VPN wanted, the line is the result of the lock, so it obeys the honesty rules.
    @Test func theLeakLineIsTheLockWhileTheVPNIsWanted() throws {
        #expect(try state().leakSummary == "On while connected")
        #expect(try state { $0.settings.killSwitch = true }.leakSummary == "Kill switch")
        #expect(try state { ($0.settings.killSwitch, $0.settings.strict) = (true, true) }.leakSummary == "Kill switch and strict mode")
        #expect(try state { $0.settings.strict = true }.leakSummary == "Strict mode")
        let on = try #require(Moment(.connected).state)
        #expect(on.leakSummary == "Leak lock on")
        var broken = on
        broken.lock = .broken
        #expect(broken.leakSummary == "Routing only")
    }
}
