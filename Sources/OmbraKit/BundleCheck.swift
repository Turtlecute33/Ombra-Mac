import Foundation

/// The first call in `main`, before SwiftUI and the XPC session (DESIGN §8.2). The code pin does not cover `Info.plist`: a copy
/// of this app with one more key passes it, and a key for scripting would let other programs send commands.
public nonisolated enum BundleCheck {
    /// The keys of `Resources/Info.plist` (DESIGN §13.4). Never add one that names a class, a nib, a storyboard or a script file.
    static let plistKeys: Set = [
        "CFBundleDevelopmentRegion", "CFBundleDisplayName", "CFBundleExecutable", "CFBundleIconFile", "CFBundleIdentifier",
        "CFBundleInfoDictionaryVersion", "CFBundleName", "CFBundlePackageType", "CFBundleShortVersionString", "CFBundleVersion",
        "LSApplicationCategoryType", "LSMinimumSystemVersion", "LSUIElement", "NSHighResolutionCapable",
        "NSHumanReadableCopyright", "NSSupportsAutomaticTermination", "NSSupportsSuddenTermination",
    ]

    /// The keys that macOS 27.3 adds at run time, from a test app with the keys above.
    static let systemKeys: Set = ["CFBundleNumericVersion"]

    /// Show it, then end. Make no session.
    public nonisolated struct Alert: Equatable, Sendable {
        public let title: String
        public let text: String
    }

    /// Nil: the app can start. `localized` has the keys of `InfoPlist.strings`. They are not in `info`, but the system reads them
    /// as if they were, and the pin does not cover that file.
    public static func alert(info: [String: Any]? = Bundle.main.infoDictionary,
                             localized: [String: Any]? = Bundle.main.localizedInfoDictionary) -> Alert? {
        let found = Set([info, localized].compactMap { $0?.keys }.joined())
        let unknown = found.subtracting(plistKeys).subtracting(systemKeys)
        guard !unknown.isEmpty else { return nil }
        // Another program can choose the names. They must not push the ways out off the screen.
        let names = unknown.sorted().joined(separator: ", ").filter { !$0.isNewline }.prefix(100)
        return Alert(title: "Ombra cannot start", text: """
            The Info.plist of this app has a key that Ombra does not know: \(names). Another program changed this copy of Ombra, \
            or a macOS update added the key.

            \(WaysOut.title):
            \(WaysOut.terminal) \(WaysOut.command)
            \(WaysOut.gone) \(WaysOut.flush)
            \(WaysOut.settings)

            \(ServiceText.reinstall(hasHomebrew: ServiceText.hasHomebrew()))
            """)
    }
}
