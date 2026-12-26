/// The colours of UI 12.1 as sRGB numbers. They are in the kit, so that a test can calculate each contrast (UX-11).
public nonisolated struct Palette: Sendable {
    /// The fill of the app icon.
    public static let brand: UInt32 = 0xFF6025
    /// The dark part of the moon, and text on an orange fill.
    public static let ink: UInt32 = 0x1B1D20

    public static let dark = Palette(tint: 0xFF7A49, onTint: ink, check: 0xC9502A, green: 0x4CC35A, red: 0xFF7D75,
                                     yellow: 0xF2B84B, quiet: 0xAEB4BA, window: 0x1B1D20, panel: 0x222528, raised: 0x34383D,
                                     line: 0x3A3F45, greenFill: 0x173D1D, redFill: 0x4F1715)
    public static let light = Palette(tint: 0xB33A12, onTint: 0xFFFFFF, check: 0xB33A12, green: 0x1A7228, red: 0xC02A24,
                                      yellow: 0x7A5200, quiet: 0x4F555B, window: 0xF6F8F7, panel: 0xEEF1F0, raised: 0xE1E5E4,
                                      line: 0xD3D8D9, greenFill: 0xDCF9DF, redFill: 0xFDE3E2)

    /// The fill of a prominent button, text, and the moon while connecting.
    public let tint: UInt32
    /// The label of a prominent button.
    public let onTint: UInt32
    /// The fill of a check box and of a radio button. The system draws their mark in white (AP-22).
    public let check: UInt32
    /// Connected with a lock that works, "In use", and good account states.
    public let green: UInt32
    /// A problem, delete, and less than 5 days.
    public let red: UInt32
    /// 5 to 9 days, and a cancelled subscription.
    public let yellow: UInt32
    /// Text of less weight. The grey of the system has only 3.9:1 in light mode.
    public let quiet: UInt32
    /// The fill of the window, and of a card on it. The numbers are those of Ombra Android (E11).
    public let window: UInt32
    public let panel: UInt32
    /// The disc of a flag on a card, and the connect control while it has no colour.
    public let raised: UInt32
    /// The line of the route without the VPN, and a line between two parts of a card.
    public let line: UInt32
    /// The fill of the connect control: protected, and a problem.
    public let greenFill: UInt32
    public let redFill: UInt32
}
