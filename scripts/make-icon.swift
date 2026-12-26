// Draws Resources/AppIcon.icns, and docs/screenshots/icons.png with the app icon and all shapes of the menu bar icon (DESIGN §8.3).
// The shapes come from the source of the app, so the two files compile together. From the root of the repo:
//   swiftc -parse-as-library scripts/make-icon.swift Sources/Ombra/UI/MoonIcon.swift -o .build/make-icon && .build/make-icon
import AppKit

@main enum MakeIcon {
    static func main() throws {
        try writeAppIcon(to: "Resources/AppIcon.icns")
        try write(overview(), to: "docs/screenshots/icons.png")
        print("Resources/AppIcon.icns and docs/screenshots/icons.png are new")
    }

    static func color(_ rgb: Int) -> NSColor {
        NSColor(srgbRed: CGFloat(rgb >> 16 & 0xFF) / 255, green: CGFloat(rgb >> 8 & 0xFF) / 255, blue: CGFloat(rgb & 0xFF) / 255,
                alpha: 1)
    }

    /// The colours of `Palette.brand` and `Palette.ink`.
    static let (orange, ink) = (color(0xFF6025), color(0x1B1D20))

    static func picture(width: Int, height: Int, draw: (CGContext) -> Void) throws -> NSBitmapImageRep {
        guard let picture = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height, bitsPerSample: 8,
                                             samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                                             bytesPerRow: 0, bitsPerPixel: 0)?.retagging(with: .sRGB),
              let context = NSGraphicsContext(bitmapImageRep: picture) else { throw CocoaError(.fileWriteUnknown) }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = context
        draw(context.cgContext)
        NSGraphicsContext.restoreGraphicsState()
        return picture
    }

    /// The Android icon on the icon grid of macOS: a body of 824 in 1024, with round corners of 185 and a shadow.
    static func drawAppIcon(in context: CGContext, bounds: CGRect) {
        context.saveGState()
        context.translateBy(x: bounds.minX, y: bounds.minY)
        context.scaleBy(x: bounds.width / 1024, y: bounds.height / 1024)
        context.saveGState()
        let scale = bounds.width / 1024
        context.setShadow(offset: CGSize(width: 0, height: -10 * scale), blur: 28 * scale,
                          color: NSColor.black.withAlphaComponent(0.3).cgColor)
        orange.setFill()
        NSBezierPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), xRadius: 185, yRadius: 185).fill()
        context.restoreGState()
        // Android shows the units 18 to 90 of 108. They fill the body.
        context.translateBy(x: 100, y: 100)
        context.scaleBy(x: 824 / 72, y: 824 / 72)
        context.translateBy(x: -18, y: -18)
        context.setFillColor(ink.cgColor)
        let disc = CGRect(x: 30, y: 30, width: 48, height: 48)
        context.fillEllipse(in: disc)
        context.setFillColor(.white)
        context.addPath(MoonIcon.lit(.crescent, in: disc))
        context.fillPath()
        context.restoreGState()
    }

    static func writeAppIcon(to path: String) throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: "\(UUID().uuidString).iconset")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        for base in [16, 32, 128, 256, 512] {
            for factor in [1, 2] {
                let size = base * factor
                let icon = try picture(width: size, height: size) {
                    drawAppIcon(in: $0, bounds: CGRect(x: 0, y: 0, width: size, height: size))
                }
                try write(icon, to: folder.appending(path: "icon_\(base)x\(base)\(factor == 1 ? "" : "@2x").png").path)
            }
        }
        let tool = Process()
        tool.executableURL = URL(filePath: "/usr/bin/iconutil")
        tool.arguments = ["-c", "icns", folder.path, "-o", path]
        try tool.run()
        tool.waitUntilExit()
        guard tool.terminationStatus == 0 else { throw CocoaError(.fileWriteUnknown) }
    }

    /// All shapes of UI 5.1.
    static let shapes: [(name: String, icon: MoonIcon)] = MoonIcon.Shape.allCases.map { ("\($0)", MoonIcon(shape: $0)) } + [
        ("ring, !", MoonIcon(shape: .ring, hasMark: true)), ("crescent, !", MoonIcon(shape: .crescent, hasMark: true)),
        ("full, !", MoonIcon(shape: .full, hasMark: true)), ("up", MoonIcon(shape: .full, isUp: true)),
        ("down", MoonIcon(shape: .full, isDown: true)), ("both", MoonIcon(shape: .full, isUp: true, isDown: true)),
    ]

    /// Above: the app icon in four sizes. Below: each shape large, and in the size of the menu bar with two pixels for a point.
    static func overview() throws -> NSBitmapImageRep {
        let width = shapes.count * 190 + 40
        return try picture(width: width, height: 960) { context in
            NSColor.white.setFill()
            context.fill([CGRect(x: 0, y: 0, width: width, height: 960)])
            var x: CGFloat = 40
            for size in [512, 128, 64, 32] as [CGFloat] {
                drawAppIcon(in: context, bounds: CGRect(x: x, y: 420, width: size, height: size))
                x += size + 40
            }
            for (y, ground, text) in [(CGFloat(200), CGFloat(0.93), NSColor.black), (0, 0.13, .white)] {
                NSColor(white: ground, alpha: 1).setFill()
                context.fill([CGRect(x: 0, y: y, width: CGFloat(width), height: 200)])
                for (index, shape) in shapes.enumerated() {
                    let left = 40 + CGFloat(index) * 190
                    for (offset, size) in [(CGPoint(x: 0, y: 60), CGFloat(108)), (CGPoint(x: 122, y: 96), 36)] {
                        let rect = CGRect(x: left + offset.x, y: y + offset.y, width: size, height: size)
                        // A template has only a shape. The source of the colour is the menu bar.
                        let glyph = NSImage(size: rect.size, flipped: false) { bounds in
                            shape.icon.image(label: "", size: rect.width).draw(in: bounds)
                            text.setFill()
                            bounds.fill(using: .sourceIn)
                            return true
                        }
                        glyph.draw(in: rect)
                    }
                    let font = NSFont.systemFont(ofSize: 20)
                    NSAttributedString(string: shape.name, attributes: [.font: font, .foregroundColor: text])
                        .draw(at: CGPoint(x: left, y: y + 20))
                }
            }
        }
    }

    static func write(_ picture: NSBitmapImageRep, to path: String) throws {
        guard let png = picture.representation(using: .png, properties: [:]) else { throw CocoaError(.fileWriteUnknown) }
        try png.write(to: URL(filePath: path))
    }
}
