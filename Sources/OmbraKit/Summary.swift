/// One line for each row of the overview of Settings (UI part 0): what the setting is now, with the words of Ombra Android. The
/// page of the row has the explanation.
public nonisolated extension DaemonState {
    /// "Stealth, with padding", "Speed, MTU 1280", "TCP/TLS".
    var protocolSummary: String {
        switch settings.transport {
        case .stealth: settings.padding ? "\(Transport.stealth.name), with padding" : Transport.stealth.name
        case .speed: "\(Transport.speed.name), MTU \(settings.speedMtu)"
        case .tcpTls: Transport.tcpTls.name
        }
    }

    /// The block lists that are on.
    private var blockLists: Int {
        let block = settings.dns.block
        return [block.ads, block.trackers, block.malware, block.adult, block.gambling, block.social].count { $0 }
    }

    /// A block list is on, but the exit in use does not have the lists. The name is that of the core: only its servers have them.
    var areBlockListsIdle: Bool {
        settings.dns.mode == .obscura && blockLists > 0 && tunnel.map { $0.exit.provider != "Mullvad VPN" } == true
    }

    /// The choice, with the number of block lists or the first server.
    var dnsSummary: String {
        let dns = settings.dns
        switch dns.mode {
        case .obscura:
            let lists = blockLists
            if lists == 0 { return "Obscura DNS" }
            return "Obscura DNS, \(Texts.count(lists, "block list"))\(areBlockListsIdle ? ", not used now" : "")"
        case .system: return "Installed DNS profile"
        case .custom:
            guard let first = dns.servers.first else { return "Obscura DNS" }
            return dns.servers.count == 1 ? "Custom: \(first)" : "Custom: \(first) and \(dns.servers.count - 1) more"
        }
    }

    /// The line of the route, or "All providers".
    var hostingSummary: String { settings.hosting.mark ?? Texts.allProviders }

    /// The result of the lock while the VPN is wanted. Else the two switches.
    var leakSummary: String {
        if let lock = LockText(self) { return lock.text }
        switch (settings.killSwitch, settings.strict) {
        case (true, true): return "Kill switch and strict mode"
        case (true, false): return "Kill switch"
        case (false, true): return "Strict mode"
        case (false, false): return "On while connected"
        }
    }
}
