import Foundation

// The hosting rules (EX-203, UI 8.8), after `ui/settings/Hosting.kt` of Ombra Android. The core enforces them, and the daemon
// refuses a rule that leaves no route. This code prevents a choice that they can only refuse. A route is an entry relay and
// an exit that fit the chosen places and the rules.

public nonisolated extension DaemonState.Hosting {
    /// No rule. Not `none`: in the optional field of `Change`, `.none` is "no change".
    static let allowAll = Self(different: false, excludedEntry: [], excludedExit: [])

    var isActive: Bool { self != .allowAll }

    /// The excluded companies of a hop.
    subscript(side: Side) -> [String] {
        get { side == .exit ? excludedExit : excludedEntry }
        set { if side == .exit { excludedExit = newValue } else { excludedEntry = newValue } }
    }

    /// The line below the route (UI 4.2, 0.3). It counts each company one time. Nil: no rule.
    var mark: String? {
        let count = Set(excludedEntry + excludedExit).count
        return switch (different, count) {
        case (false, 0): nil
        case (true, 0): "Different hosting providers"
        case (true, _): "Different providers, \(count) excluded"
        case (false, _): "\(Texts.count(count, "hosting provider")) excluded"
        }
    }

    /// The predicate of the core, with the table in `fixtures/ipc.json`. Nil is a company that nobody knows: each rule that
    /// touches its hop refuses it.
    internal func allows(entry: String?, exit: String?) -> Bool {
        isGood(entry, on: .entry) && isGood(exit, on: .exit) && (!different || (entry != nil && exit != nil && entry != exit))
    }

    /// The overview has no switches and needs only this answer, for all places.
    internal func blocksAll(in lists: HostLists) -> Bool {
        RouteChoice(exit: .any, entry: .any, rules: self).isBlocked(in: lists)
    }

    fileprivate func hasPair(entries: Set<String?>, exits: Set<String?>) -> Bool {
        entries.contains { entry in exits.contains { allows(entry: entry, exit: $0) } }
    }

    /// A server of this company can be a part of a route with some server of the other list. `others`: the companies of that
    /// list. Without them, only the rule of this hop counts, and `different` needs a known company.
    internal func canUse(_ company: String?, on side: Side, with others: Set<String?>) -> Bool {
        if others.isEmpty { return isGood(company, on: side) && (!different || company != nil) }
        return others.contains { side == .exit ? allows(entry: $0, exit: company) : allows(entry: company, exit: $0) }
    }

    /// These rules refuse no route that `old` permits.
    internal func isWithin(_ old: Self) -> Bool {
        (!different || old.different) && Set(excludedEntry).isSubset(of: old.excludedEntry)
            && Set(excludedExit).isSubset(of: old.excludedExit)
    }

    private func isGood(_ company: String?, on side: Side) -> Bool {
        self[side].isEmpty || company.map { !self[side].contains($0) } == true
    }
}

/// Both lists of the daemon.
nonisolated struct HostLists: Equatable, Sendable {
    var exits: [Server]
    var relays: [Relay]
}

/// What the user asks for: a place of one of the lists, or other rules.
public nonisolated enum RouteRequest: Equatable, Sendable { case place(Place, Side), rules(DaemonState.Hosting) }

public nonisolated enum RouteEffect: Equatable, Sendable {
    /// It works with the other choices of the user.
    case free
    /// It works only with another place too. A dialog asks first.
    case moves(RouteMove)
    /// It would leave no route, or a list is not there.
    case locked
}

/// The chosen places and the rules.
nonisolated struct RouteChoice: Equatable, Sendable {
    /// `any` while the VPN is off: the next connect brings its exit.
    var exit, entry: Place
    var rules: DaemonState.Hosting

    /// Without both lists nobody knows it, so the answer is false.
    func isBlocked(in lists: HostLists) -> Bool {
        rules.isActive && !lists.exits.isEmpty && !lists.relays.isEmpty && !hasRoute(in: lists)
    }

    func hasRoute(in lists: HostLists) -> Bool {
        rules.hasPair(entries: entry.companies(in: lists.relays), exits: exit.companies(in: lists.exits))
    }

    /// This choice with the smallest change of the places that gives a route. Nil: no change helps. The rules stay, and so
    /// does the side `keep`. The steps of a side are: as chosen, the city of a chosen server, any place. The smallest sum of
    /// the steps comes first, and for the same sum the exit changes before the entry relay.
    func routed(in lists: HostLists, keep: Side? = nil) -> RouteChoice? {
        let exits = keep == .exit ? [exit] : exit.steps(in: lists.exits)
        let entries = keep == .entry ? [entry] : entry.steps(in: lists.relays)
        for sum in 0..<(exits.count + entries.count - 1) {
            for step in (0...sum).reversed() where step < exits.count && sum - step < entries.count {
                guard let exit = exits[step], let entry = entries[sum - step] else { continue }
                let new = RouteChoice(exit: exit, entry: entry, rules: rules)
                if new.hasRoute(in: lists) { return new }
            }
        }
        return nil
    }

    func effect(of request: RouteRequest, in lists: HostLists) -> RouteEffect {
        var (new, side) = (self, nil as Side?)
        switch request {
        case .rules(let rules):
            // A looser rule is the way out when new lists leave no route.
            if rules.isWithin(self.rules) { return .free }
            new.rules = rules
        case .place(let place, .exit): (new.exit, side) = (place, .exit)
        case .place(let place, .entry): (new.entry, side) = (place, .entry)
        }
        if side != nil && !new.isBlocked(in: lists) { return .free }
        guard let to = new.routed(in: lists, keep: side) else {
            // Without any route, Quick Connect and Fastest can still replace a choice.
            return request == .place(.any, .exit) || request == .place(.any, .entry) ? .free : .locked
        }
        return to == new ? .free : .moves(RouteMove(request, from: new, to: to, in: lists))
    }

    /// The rules refuse some relays of the chosen entry. Then `noRelay` means that Ombra tried only the others.
    func limitsEntry(in lists: HostLists) -> Bool {
        guard rules.different || !rules.excludedEntry.isEmpty else { return false }
        let exits = exit.companies(in: lists.exits)
        return entry.companies(in: lists.relays).contains { !rules.canUse($0, on: .entry, with: exits) }
    }
}

nonisolated extension Place {
    /// Of the hosts of this place. A place that left the list counts as `any`: it has the problem `unknownExit`, and it must
    /// not look like a clash of the rules.
    func companies(in hosts: [some Host]) -> Set<String?> {
        if self != .any {
            let found = Set(hosts.lazy.filter(contains).map(\.hosting))
            if !found.isEmpty { return found }
        }
        return Set(hosts.lazy.map(\.hosting))
    }

    fileprivate func steps(in hosts: [some Host]) -> [Place?] {
        let host = if case .one = self { hosts.first(where: contains) } else { nil as (any Host)? }
        return [self, host.map { .city(City(country: $0.country, city: $0.city)) }, .any]
    }
}

/// A request that needs another place too, and the question for the dialog. The dialog compares it with a new one, because
/// new lists can change the answer while it is open.
public nonisolated struct RouteMove: Equatable, Sendable {
    let request: RouteRequest
    let to: RouteChoice
    let title, text: String
    var isExit: Bool { if case .place(_, .exit) = request { true } else { false } }

    init(_ request: RouteRequest, from old: RouteChoice, to new: RouteChoice, in lists: HostLists) {
        (self.request, to) = (request, new)
        let exit: String? = old.exit == new.exit ? nil : new.exit == .any ? "Ombra then uses Quick Connect."
            : "Ombra then uses another exit server in \(Places.name(new.exit, in: lists.exits))."
        let entry: String? = old.entry == new.entry ? nil : new.entry == .any ? "Ombra then uses the fastest entry relay."
            : "Ombra then uses another entry relay in \(Places.name(new.entry, in: lists.relays))."
        let (reasons, results): ([String], [String?])
        switch request {
        case .rules:
            title = "Change your location too?"
            (reasons, results) = (["Your chosen exit does not fit this rule.", "Your chosen entry relay does not fit this rule."],
                                  [exit, entry])
        case .place(_, .exit):
            title = "Change the entry relay too?"
            (reasons, results) = (["Your hosting provider rules do not allow this exit with your entry relay."], [entry])
        case .place(_, .entry):
            title = "Change the exit too?"
            (reasons, results) = (["Your hosting provider rules do not allow this entry relay with your exit."], [exit])
        }
        text = zip(reasons, results).compactMap { reason, result in result.map { "\(reason) \($0)" } }.joined(separator: "\n\n")
    }
}

/// The part "Hosting Providers" of Settings (UI 8.8).
public nonisolated struct HostingPage: Equatable, Sendable {
    public nonisolated struct Switch: Identifiable, Equatable, Sendable {
        /// A company, or "Different providers for entry and exit".
        public let title: String
        public let detail: String?
        /// `detail` says why the switch is locked. The page shows only such a text below the switch of both hops.
        public let isReason: Bool
        public let isOn: Bool
        /// The rules after a click, and what this click does.
        public let rules: DaemonState.Hosting
        public let effect: RouteEffect
        public var id: String { title }
    }

    public nonisolated struct Hop: Equatable, Sendable {
        public let title: String
        /// "All providers", or the number of the excluded ones.
        public let summary: String
        /// On: the hop can use the company.
        public let switches: [Switch]
        /// The servers without a known company.
        public let unknown: String?
    }

    /// Without both lists no rule can get stricter.
    public let hasLists: Bool
    /// The rules leave no route, whatever the places are. New lists can do this.
    public let isBlocked: Bool
    public let different: Switch
    /// The entry relay, then the exit. A hop without a server and without a rule is absent.
    public let hops: [Hop]

    init(_ route: RouteChoice, in lists: HostLists) {
        let rules = route.rules
        let hasLists = !lists.exits.isEmpty && !lists.relays.isEmpty
        let isBlocked = rules.blocksAll(in: lists)
        // Each switch starts with the same two places. Only a rule without a pair can need a move.
        let entries = route.entry.companies(in: lists.relays)
        let exits = route.exit.companies(in: lists.exits)
        /// `needed`: why it is locked. It is not the reason without the lists, or without any route.
        func item(_ title: String, isOn: Bool, _ new: DaemonState.Hosting, _ detail: String?, needed: String) -> Switch {
            let effect: RouteEffect = new.hasPair(entries: entries, exits: exits) ? .free : route.effect(of: .rules(new), in: lists)
            let isLast = effect == .locked && hasLists && !isBlocked
            return Switch(title: title, detail: isLast ? needed : detail, isReason: isLast, isOn: isOn, rules: new, effect: effect)
        }
        func hop(_ side: Side, _ companies: [String?]) -> Hop? {
            let count = side == .exit ? Texts.servers : Texts.relays
            let servers = Dictionary(grouping: companies.compactMap(\.self)) { $0 }.mapValues(\.count)
            let unknown = companies.count { $0 == nil }
            // An excluded company without a server stays, so that the user can allow it again.
            let names = Set(servers.keys).union(rules[side]).sorted { ($0.lowercased(), $0) < ($1.lowercased(), $1) }
            if names.isEmpty && unknown == 0 { return nil }
            return Hop(
                title: side == .exit ? Texts.tabExit : Texts.tabEntry,
                summary: rules[side].isEmpty ? Texts.allProviders : "\(rules[side].count) excluded",
                switches: names.map { name in
                    let isOn = !rules[side].contains(name)
                    var new = rules
                    new[side] = isOn ? (rules[side] + [name]).sorted() : rules[side].filter { $0 != name }
                    return item(name, isOn: isOn, new, servers[name].map(count) ?? (hasLists ? count(0) : nil),
                                needed: "Needed: no route is left without it")
                },
                unknown: unknown == 0 ? nil : """
                    \(count(unknown)) \(unknown == 1 ? "has" : "have") no known provider. Ombra does not use \
                    \(unknown == 1 ? "it" : "them") while a rule applies to the \(side == .exit ? "exit" : "entry relay").
                    """)
        }
        (self.hasLists, self.isBlocked) = (hasLists, isBlocked)
        var other = rules
        other.different.toggle()
        different = item(Texts.differentProviders, isOn: rules.different, other, Texts.differentDetail,
                         needed: "Not possible now: no entry relay and exit with different known providers")
        hops = [hop(.entry, lists.relays.map(\.hosting)), hop(.exit, lists.exits.map(\.hosting))].compactMap(\.self)
    }
}

/// What a row says after the place of a server (UI 4.2, 6.2, 6.3).
public nonisolated extension DaemonState {
    /// In the route, for a server in use. With a rule, only the company: the name of the operator would read as one.
    func note(_ exit: Server) -> String? { settings.hosting.isActive ? exit.hosting : exit.provider }
    func note(_ relay: Relay) -> String? { settings.hosting.isActive ? relay.hosting : nil }
}

public nonisolated extension Server {
    /// In Location. One name only: the company, else the operator. An excluded row has only the company, so that the reason fits
    /// into the line: the operator would read as the excluded company.
    func detail(isExcluded: Bool) -> String {
        isExcluded ? hosting ?? "" : [hosting ?? provider, Texts.site(site), Texts.tier(tier)].joined(separator: " · ")
    }
}

public nonisolated extension Relay {
    func detail(isExcluded: Bool) -> String {
        [hosting, isExcluded ? nil : address].compactMap(\.self).joined(separator: " · ")
    }
}
