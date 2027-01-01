import AppKit

/// One shape of the moon (UI 5.1): the moon disc of the Android app (OP-2), as in the app icon. It is a template: the system or
/// the view gives the colour. `scripts/make-icon.swift` compiles this file too, so it has only AppKit. It is `nonisolated`,
/// because AppKit can draw an image on any thread.
nonisolated struct MoonIcon: Equatable, Sendable {
    enum Shape: CaseIterable, Sendable {
        case ring, crescent, half, gibbous, full

        /// The border of the lit part on the middle line of the disc: -1 is the left edge, 1 is the right edge.
        var edge: CGFloat {
            switch self {
            case .ring: -1
            case .crescent: -10 / 24
            case .half: 0
            case .gibbous: 10 / 24
            case .full: 1
            }
        }
    }

    var shape: Shape
    /// The dot of a problem, as a small star next to the moon.
    var hasMark = false

    /// The lit part of the moon in `disc`. The disc is the same when y goes up and when it goes down.
    static func lit(_ shape: Shape, in disc: CGRect) -> CGPath {
        let path = CGMutablePath()
        let quarter = CGFloat.pi / 2
        path.addArc(center: .zero, radius: 1, startAngle: quarter, endAngle: 3 * quarter, clockwise: false)
        path.addArc(center: .zero, radius: 1, startAngle: 3 * quarter, endAngle: quarter, clockwise: true,
                    transform: CGAffineTransform(scaleX: -shape.edge, y: 1))
        path.closeSubpath()
        var place = CGAffineTransform(translationX: disc.midX, y: disc.midY).scaledBy(x: disc.width / 2, y: disc.height / 2)
        return path.copy(using: &place) ?? path
    }

    /// `label` is for VoiceOver.
    func image(label: String, size: CGFloat = 18) -> NSImage {
        let image = NSImage(size: NSSize(width: size, height: size), flipped: false) { bounds in
            guard let context = NSGraphicsContext.current?.cgContext else { return false }
            draw(in: context, bounds: bounds)
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = label
        return image
    }

    /// The sizes are for the 18 pt of the menu bar.
    private func draw(in context: CGContext, bounds: CGRect) {
        context.translateBy(x: bounds.minX, y: bounds.minY)
        context.scaleBy(x: bounds.width / 18, y: bounds.height / 18)
        let disc = CGRect(x: 1, y: 1, width: 16, height: 16)
        if hasMark {
            let dot = CGRect(x: 12.5, y: 12.5, width: 5, height: 5)
            context.fillEllipse(in: dot)
            // The gap between the dot and the moon. A clip makes it without a blend mode, which would also cut the menu bar.
            context.addRect(CGRect(x: 0, y: 0, width: 18, height: 18))
            context.addEllipse(in: dot.insetBy(dx: -1.5, dy: -1.5))
            context.clip(using: .evenOdd)
        }
        if shape == .full { return context.fillEllipse(in: disc) }
        context.setLineWidth(1.5)
        context.strokeEllipse(in: disc.insetBy(dx: 0.75, dy: 0.75))
        if shape != .ring {
            context.addPath(Self.lit(shape, in: disc))
            context.fillPath()
        }
    }
}
