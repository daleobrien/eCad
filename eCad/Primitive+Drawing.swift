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
            if let symbol = netSymbol {
                let lines = NSBezierPath()
                lines.lineWidth = lineWidth
                lines.lineCapStyle = .round
                lines.lineJoinStyle = .round
                for (a, b) in symbol.segments {
                    lines.move(to: a)
                    lines.line(to: b)
                }
                ink.setStroke()
                lines.stroke()
                ink.setFill()
                for shape in symbol.solid { Primitive.polygon(shape).fill() }
                break
            }
            let dir = CGPoint(x: cos(-angle), y: sin(-angle))
            let underline = NSBezierPath()
            underline.lineWidth = lineWidth
            underline.lineCapStyle = .round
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
            if noConnect == true {
                // ✕ on the connection point: left open on purpose.
                let o = points[0], r: CGFloat = 1.5
                p.move(to: o + CGPoint(x: -r, y: -r))
                p.line(to: o + CGPoint(x: r, y: r))
                p.move(to: o + CGPoint(x: -r, y: r))
                p.line(to: o + CGPoint(x: r, y: -r))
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
            if let symbol = netSymbol {
                let lines = NSBezierPath()
                lines.lineWidth = lineWidth + width
                lines.lineCapStyle = .round
                for (a, b) in symbol.segments {
                    lines.move(to: a)
                    lines.line(to: b)
                }
                lines.stroke()
            }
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

    static func polygon(_ corners: [CGPoint]) -> NSBezierPath {
        let p = NSBezierPath()
        guard let first = corners.first else { return p }
        p.move(to: first)
        for c in corners.dropFirst() { p.line(to: c) }
        p.close()
        return p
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
