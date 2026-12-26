/// The live numbers of one session (UI 4.2, DESIGN §7.4.5). The app reads them only while connected.
public nonisolated struct Traffic: Equatable, Sendable {
    /// Rates with a unit, for example "84.0 KB/s". Nil: no value yet, so show a dash.
    public var up, down: String?
    /// For example "28 ms".
    public var latency: String?
    /// The connected time, for example "00:12:39". It continues over reconnects.
    public var session: String
    /// 10 kB/s or more: the icon has the arrow (UI 5.1).
    public var isUpActive, isDownActive: Bool

    /// `new` and `old` are two answers to `traffic`, one after the other. Nil: not connected.
    init?(_ new: DaemonMessage?, after old: DaemonMessage?) {
        guard let new, let connection = new.connection else { return nil }
        let time = connection == old?.connection ? (new.ms ?? 0) - (old?.ms ?? 0) : 0
        // The clock of the daemon stops during a reconnect.
        func bytesPerSecond(_ field: KeyPath<DaemonMessage, Int?>) -> Int {
            time > 0 ? max(0, (new[keyPath: field] ?? 0) - (old?[keyPath: field] ?? 0)) * 1000 / time : 0
        }
        let (up, down) = (bytesPerSecond(\.up), bytesPerSecond(\.down))
        (self.up, self.down) = old == nil ? (nil, nil) : (Self.rate(up), Self.rate(down))
        (isUpActive, isDownActive) = (up >= 10_000, down >= 10_000)
        latency = new.latencyMs.map { "\($0) ms" }
        let seconds = (new.ms ?? 0) / 1000
        session = [seconds / 3600, seconds / 60 % 60, seconds % 60].map { $0 < 10 ? "0\($0)" : "\($0)" }.joined(separator: ":")
    }

    /// Decimal units, as in the official app: KB from 100 bytes, one decimal below 100. It rounds down, so that no number gets one
    /// more digit.
    static func rate(_ bytes: Int) -> String {
        let (divisor, unit) = switch bytes {
        case ..<100: (1, "B/s")
        case ..<1_000_000: (1000, "KB/s")
        case ..<1_000_000_000: (1_000_000, "MB/s")
        default: (1_000_000_000, "GB/s")
        }
        let tenths = bytes * 10 / divisor
        return "\(tenths / 10)\(tenths < 1000 ? ".\(tenths % 10)" : "") \(unit)"
    }
}
