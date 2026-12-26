import Foundation

/// The checks of the text fields. The daemon checks each value again (DESIGN §7.4.4).
public nonisolated enum Checks {
    /// Nil: 20 digits with a correct check digit. Spaces, dashes and all else in a pasted number do not count (UI G4).
    public static func number(_ text: String) -> NumberProblem? {
        let digits = digits(text)
        return digits.count < 20 ? .tooShort : digits.count > 20 ? .tooLong : isVerhoeff(digits) ? nil : .mistyped
    }

    /// The digits in groups of four, as "1234 - 5678", also while the user types.
    public static func grouped(_ digits: String) -> String {
        let digits = self.digits(digits)
        return stride(from: 0, to: digits.count, by: 4).map { digits[$0..<min($0 + 4, digits.count)].map(String.init).joined() }
            .joined(separator: " - ")
    }

    /// Nil: `text` can be added to `current`. Only public addresses can answer through the tunnel (N4).
    public static func dns(_ text: String, in current: [String]) -> DNSProblem? {
        guard let ip = address(text.trimmingCharacters(in: .whitespaces)) else { return .notAnAddress }
        let isV4 = ip.count == 4
        // The broadcast address is no server too.
        if ip.allSatisfy({ $0 == 0 }) || ip == [255, 255, 255, 255] { return .unspecified }
        if isV4 ? ip[0] == 127 : ip.dropLast().allSatisfy({ $0 == 0 }) && ip[15] == 1 { return .loopback }
        if isV4 ? ip[0] & 0xF0 == 0xE0 : ip[0] == 0xFF { return .multicast }
        let isPrivate = switch (ip[0], ip[1]) {
        case (10, _), (172, 16...31), (192, 168), (169, 254): isV4
        case (0xFC...0xFD, _), (0xFE, 0x80...0xBF): !isV4
        default: false
        }
        if isPrivate { return .private }
        return current.contains { address($0) == ip } ? .duplicate : nil
    }

    /// Two or more labels of letters, digits and hyphens, 253 characters at most, and not an address: the rules of the Android
    /// app.
    public static func isHostName(_ text: String) -> Bool {
        let name = text.hasSuffix(".") ? text.dropLast() : text[...]
        let labels = name.split(separator: ".", omittingEmptySubsequences: false)
        guard text.count <= 253, labels.count > 1, labels.last?.allSatisfy({ "0"..."9" ~= $0 }) == false else { return false }
        return labels.allSatisfy { label in
            1...63 ~= label.count && label.first != "-" && label.last != "-"
                && label.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }
        }
    }

    /// Digits of other scripts count too: a keyboard can send them.
    static func digits(_ text: String) -> [Int] {
        text.unicodeScalars.map(\.properties).filter { $0.numericType == .decimal }.compactMap(\.numericValue).map { Int($0) }
    }

    /// The 4 or 16 bytes. An IPv4-mapped address has its 4 bytes: the daemon compares it in this form too. Nil for a name, a
    /// zone, or a part with a leading zero, which some programs read as octal.
    private static func address(_ text: String) -> [UInt8]? {
        let isV6 = text.contains(":")
        var bytes = [UInt8](repeating: 0, count: isV6 ? 16 : 4)
        guard inet_pton(isV6 ? AF_INET6 : AF_INET, text, &bytes) == 1, !text.contains("%") else { return nil }
        if isV6 { return bytes.starts(with: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255]) ? Array(bytes.suffix(4)) : bytes }
        return bytes.map(String.init).joined(separator: ".") == text ? bytes : nil
    }

    /// The last digit is the Verhoeff check digit. The same code as `verhoeff` in `daemon/src/protocol.rs`.
    private static func isVerhoeff(_ digits: [Int]) -> Bool {
        let step = [1, 5, 7, 6, 2, 8, 3, 0, 9, 4]
        return digits.reversed().enumerated().reduce(0) { product, next in
            let digit = (0..<next.offset).reduce(next.element) { digit, _ in step[digit] }
            return switch (product < 5, digit < 5) {
            case (true, true): (product + digit) % 5
            case (true, false): 5 + (product + digit) % 5
            case (false, true): 5 + (product - digit) % 5
            case (false, false): (5 + product - digit) % 5
            }
        } == 0
    }
}

public nonisolated enum NumberProblem: CaseIterable, Sendable {
    /// Not red: the user still types.
    case tooShort
    case tooLong, mistyped

    public var text: String {
        switch self {
        case .tooShort: "Account Number is too short (should be 20)"
        case .tooLong: "Account Number is too long (should be 20)"
        case .mistyped: "Mistyped Account Number"
        }
    }
}

public nonisolated enum DNSProblem: CaseIterable, Sendable {
    case notAnAddress, loopback, unspecified, multicast, duplicate, `private`

    public var text: String {
        switch self {
        case .notAnAddress: "Enter an IP address, not a name"
        case .loopback: "This address is this Mac itself"
        case .unspecified: "This address points to no server"
        case .multicast: "A multicast address cannot be a DNS server"
        case .duplicate: "This server is in the list already"
        case .private: "A server on your local network cannot answer through the VPN"
        }
    }
}
