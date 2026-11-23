//
//  ToolbarIcons.swift
//  eCad
//
//  Template icons for the drawing tools, drawn in code so they follow the
//  system appearance. (The 2003 .icns toolbar images are still in the
//  original eCad/Images folder.)
//

import AppKit

enum ToolbarIcons {
    static func symbol(_ name: String) -> NSImage? {
        NSImage(systemSymbolName: name, accessibilityDescription: nil)
            ?? NSImage(systemSymbolName: "questionmark.square", accessibilityDescription: nil)
    }

    static func image(for kind: PrimitiveKind) -> NSImage {
        let image = NSImage(size: NSSize(width: 24, height: 24), flipped: false) { _ in
            NSColor.black.set()
            let p = NSBezierPath()
            p.lineWidth = 1.6
            p.lineCapStyle = .round
            p.lineJoinStyle = .round

            func dot(_ x: CGFloat, _ y: CGFloat) {
                NSBezierPath(ovalIn: CGRect(x: x - 1.9, y: y - 1.9, width: 3.8, height: 3.8)).fill()
            }

            switch kind {
            case .text:
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.systemFont(ofSize: 14, weight: .semibold),
                    .foregroundColor: NSColor.black,
                ]
                let s = "Aa" as NSString
                let size = s.size(withAttributes: attrs)
                s.draw(at: NSPoint(x: 12 - size.width / 2, y: 12 - size.height / 2), withAttributes: attrs)
            case .line:
                p.move(to: NSPoint(x: 4, y: 5))
                p.line(to: NSPoint(x: 20, y: 19))
                p.stroke()
                dot(4, 5)
                dot(20, 19)
            case .rectangle:
                p.appendRect(NSRect(x: 4.5, y: 6.5, width: 15, height: 11))
                p.stroke()
            case .circle2pt:
                p.appendOval(in: NSRect(x: 4, y: 4, width: 16, height: 16))
                p.stroke()
                dot(12, 12)
                dot(12 + 8 * cos(.pi / 4), 12 + 8 * sin(.pi / 4))
            case .circle3pt:
                p.appendOval(in: NSRect(x: 4, y: 4, width: 16, height: 16))
                p.stroke()
                for a in [CGFloat.pi * 5 / 6, .pi / 6, .pi * 3 / 2] {
                    dot(12 + 8 * cos(a), 12 + 8 * sin(a))
                }
            case .arc2pt:
                p.appendArc(withCenter: NSPoint(x: 6, y: 6), radius: 13, startAngle: 0, endAngle: 90)
                p.stroke()
                dot(6, 6)
                dot(19, 6)
                dot(6, 19)
            case .arc3pt:
                p.appendArc(withCenter: NSPoint(x: 12, y: 7), radius: 9, startAngle: 0, endAngle: 180)
                p.stroke()
                dot(3, 7)
                dot(12, 16)
                dot(21, 7)
            case .bezier:
                p.move(to: NSPoint(x: 3, y: 8))
                p.curve(to: NSPoint(x: 21, y: 16), controlPoint1: NSPoint(x: 9, y: 23), controlPoint2: NSPoint(x: 15, y: 1))
                p.stroke()
                dot(3, 8)
                dot(21, 16)
            case .pin:
                p.move(to: NSPoint(x: 4, y: 12))
                p.line(to: NSPoint(x: 9, y: 12))
                p.move(to: NSPoint(x: 15, y: 12))
                p.line(to: NSPoint(x: 21, y: 12))
                p.stroke()
                dot(4, 12)
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.systemFont(ofSize: 8, weight: .bold),
                    .foregroundColor: NSColor.black,
                ]
                ("1" as NSString).draw(at: NSPoint(x: 10.3, y: 7.5), withAttributes: attrs)
            case .wire:
                p.move(to: NSPoint(x: 3, y: 6))
                p.line(to: NSPoint(x: 13, y: 6))
                p.line(to: NSPoint(x: 13, y: 18))
                p.line(to: NSPoint(x: 21, y: 18))
                p.stroke()
                dot(13, 6)
                dot(3, 6)
                dot(21, 18)
            case .netLabel:
                p.move(to: NSPoint(x: 3, y: 7))
                p.line(to: NSPoint(x: 21, y: 7))
                p.stroke()
                dot(3, 7)
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.systemFont(ofSize: 8, weight: .bold),
                    .foregroundColor: NSColor.black,
                ]
                ("NET" as NSString).draw(at: NSPoint(x: 5, y: 8.5), withAttributes: attrs)
            }
            return true
        }
        image.isTemplate = true
        return image
    }
}
