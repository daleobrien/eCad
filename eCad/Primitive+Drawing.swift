//
//  Primitive+Drawing.swift
//  eCad
//

import AppKit

extension Primitive {
    /// Draw the primitive in its own colour, or in `override` (used for printing).
    func draw(color override: NSColor? = nil) {
        let ink = override ?? color.nsColor
        switch kind {
        case .text:
            Primitive.drawGlyphs(textGlyphs, fontSize: Primitive.textFontSize, color: ink)
        case .netLabel:
            Primitive.drawGlyphs(netLabelGlyphs, fontSize: Primitive.netLabelFontSize, color: ink)
            let dir = CGPoint(x: cos(-angle), y: sin(-angle))
            let underline = NSBezierPath()
            underline.lineWidth = 0.3
            underline.move(to: points[0])
            underline.line(to: points[0] + dir * netLabelLength)
            ink.setStroke()
            underline.stroke()
        case .pin:
            let layout = pinLayout
            let p = NSBezierPath()
            p.lineWidth = lineWidth
            p.lineCapStyle = .round
            for (a, b) in layout.segments {
                p.move(to: a)
                p.line(to: b)
            }
            ink.setStroke()
            p.stroke()
            Primitive.drawGlyphs(layout.labels, fontSize: Primitive.pinFontSize, color: ink)
        default:
            let p = path
            if filled && canFill {
                ink.setFill()
                p.fill()
            }
            ink.setStroke()
            p.stroke()
        }
    }

    /// A soft wide outline behind the primitive to show selection or hover.
    func drawHalo(color: NSColor, width: CGFloat) {
        color.setStroke()
        color.setFill()
        switch kind {
        case .netLabel:
            for g in netLabelGlyphs { g.outline.fill() }
            NSBezierPath(ovalIn: CGRect(x: points[0].x - width / 2, y: points[0].y - width / 2, width: width, height: width)).fill()
        case .text:
            for g in textGlyphs { g.outline.fill() }
            let dot = NSBezierPath(ovalIn: CGRect(x: points[0].x - width / 2, y: points[0].y - width / 2, width: width, height: width))
            dot.fill()
        case .pin:
            let layout = pinLayout
            let p = NSBezierPath()
            p.lineWidth = lineWidth + width
            p.lineCapStyle = .round
            p.move(to: points[0])
            p.line(to: pinEnd)
            p.stroke()
            for g in layout.labels { g.outline.fill() }
        default:
            let p = path
            p.lineWidth = lineWidth + width
            if filled && canFill { p.fill() }
            p.stroke()
        }
    }

    static func drawGlyphs(_ glyphs: [Glyph], fontSize: CGFloat, color: NSColor) {
        let attrs: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: fontSize),
            .foregroundColor: color,
        ]
        for g in glyphs {
            NSGraphicsContext.saveGraphicsState()
            let t = NSAffineTransform()
            t.translateX(by: g.center.x, yBy: g.center.y)
            t.rotate(byRadians: g.rotation)
            t.concat()
            (g.string as NSString).draw(at: NSPoint(x: -g.size.width / 2, y: -g.size.height / 2), withAttributes: attrs)
            NSGraphicsContext.restoreGraphicsState()
        }
    }
}
