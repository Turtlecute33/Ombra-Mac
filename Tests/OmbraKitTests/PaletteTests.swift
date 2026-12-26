import Foundation
import Testing
@testable import OmbraKit

@Suite struct PaletteTests {
    /// The formula of WCAG 2: 1 is no contrast, 21 is black on white.
    func contrast(_ first: UInt32, _ second: UInt32) -> Double {
        func light(_ color: UInt32) -> Double {
            zip([16, 8, 0], [0.2126, 0.7152, 0.0722]).reduce(0) { sum, part in
                let value = Double(color >> part.0 & 0xFF) / 255
                return sum + part.1 * (value <= 0.04045 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4))
            }
        }
        let lights = [light(first), light(second)].sorted()
        return (lights[1] + 0.05) / (lights[0] + 0.05)
    }

    @Test func theFormulaGivesTheKnownValues() {
        #expect(contrast(0x000000, 0xFFFFFF) == 21 && contrast(0x123456, 0x123456) == 1)
        // The reason for the ink on the button of the dark mode (UX-11).
        #expect(abs(contrast(0xFFFFFF, Palette.dark.tint) - 2.58) < 0.01)
    }

    @Test(arguments: [("dark", Palette.dark), ("light", .light)])
    func eachPairOfTextAndFillCanBeRead(name: String, palette: Palette) {
        // The system draws the mark of a check box and of a radio button in white (AP-22).
        var pairs = [("button", palette.onTint, palette.tint), ("ink on the brand fill", Palette.ink, Palette.brand),
                     ("check mark", 0xFFFFFF, palette.check),
                     // The sign of the connect control on its fill.
                     ("green on its fill", palette.green, palette.greenFill), ("red on its fill", palette.red, palette.redFill),
                     ("quiet on a raised part", palette.quiet, palette.raised)]
        for (ground, fill) in [("window", palette.window), ("panel", palette.panel)] {
            pairs += [("tint", palette.tint), ("green", palette.green), ("red", palette.red), ("yellow", palette.yellow),
                      ("quiet", palette.quiet)].map { ("\($0) on \(ground)", $1, fill) }
        }
        for (pair, text, fill) in pairs {
            let value = contrast(text, fill)
            #expect(value >= 4.5, "\(name): \(pair) has only \(value)")
        }
        // The box itself is a sign, not a text.
        #expect(contrast(palette.check, palette.window) >= 3 && contrast(palette.check, palette.panel) >= 3)
    }
}
