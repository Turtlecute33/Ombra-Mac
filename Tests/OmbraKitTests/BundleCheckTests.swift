import Foundation
import Testing
@testable import OmbraKit

@Suite struct BundleCheckTests {
    nonisolated static let plist = URL(filePath: #filePath).deletingLastPathComponent()
        .appending(path: "../../Resources/Info.plist")

    func info(_ keys: Set<String>) -> [String: Any] { Dictionary(uniqueKeysWithValues: keys.map { ($0, "" as Any) }) }

    var known: Set<String> { BundleCheck.plistKeys.union(BundleCheck.systemKeys) }

    @Test func theKnownKeysStartTheApp() {
        #expect(BundleCheck.alert(info: info(known), localized: nil) == nil)
        #expect(BundleCheck.alert(info: info(BundleCheck.plistKeys), localized: info(["CFBundleName"])) == nil)
        #expect(BundleCheck.alert(info: nil, localized: nil) == nil)
    }

    @Test(arguments: ["OSAScriptingDefinition", "NSAppleScriptEnabled", "NSPrincipalClass", "NSMainNibFile",
                      "NSMainStoryboardFile", "NSServices", "CFBundleURLTypes", "lsuielement", ""])
    func oneMoreKeyStopsTheApp(key: String) throws {
        #expect(!known.contains(key))
        let changed = try #require(BundleCheck.alert(info: info(known.union([key])), localized: nil))
        #expect(changed.text.contains("does not know: \(key). "))
        // `InfoPlist.strings` adds a key that `infoDictionary` does not show.
        #expect(BundleCheck.alert(info: info(known), localized: info([key])) == changed)
    }

    @Test func theAlertHasTheWaysOutAlsoForAVeryLongKey() throws {
        let alert = try #require(BundleCheck.alert(info: info([String(repeating: "x\n", count: 9999)]), localized: nil))
        #expect(alert.text.contains("""
            \(WaysOut.title):
            In Terminal: \(WaysOut.command)
            If this file is gone: \(WaysOut.flush)
            \(WaysOut.settings)

            """))
        #expect(alert.text.count < 1000 && alert.text.split(separator: "\n").count == 6)
    }

    @Test(.enabled("Resources/Info.plist does not exist yet") { FileManager.default.fileExists(atPath: plist.path) })
    func theListIsTheOneOfTheInfoPlist() throws {
        let object = try PropertyListSerialization.propertyList(from: Data(contentsOf: Self.plist), format: nil)
        #expect(try Set(#require(object as? [String: Any]).keys) == BundleCheck.plistKeys)
    }
}
