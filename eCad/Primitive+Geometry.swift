//
//  Primitive+Geometry.swift
//  eCad
//
//  Templates, control points, transforms, hit testing and paths for each
//  kind of primitive (the job of OSGraphicLine / Rectangle / Circle / Bezier,
//  OSText and OSPin in the original).
//

import AppKit

extension Primitive {
    static let textFontSize: CGFloat = 5
    static let pinFontSize: CGFloat = 3.5

    // MARK: - New parts

    /// A new primitive centred on the origin, sized to the 10 mm grid like the
    /// originals in OSPart initWithPrimative.
    static func template(_ kind: PrimitiveKind) -> Primitive {
        let m = gridPitch
        switch kind {
        case .text:
            var p = Primitive(kind: .text, points: [.zero])
            p.text = "BC108.3"
            p.radius = 2 * m
            return p
        case .line:
            return Primitive(kind: .line, points: [CGPoint(x: -m, y: 0), CGPoint(x: m, y: 0)])
        case .rectangle:
            let r = CGRect(x: -2 * m, y: -3 * m, width: 2 * m, height: 3 * m)
            return Primitive(kind: .rectangle, points: [
                CGPoint(x: r.minX, y: r.minY), CGPoint(x: r.minX, y: r.maxY),
                CGPoint(x: r.maxX, y: r.maxY), CGPoint(x: r.maxX, y: r.minY),
            ])
        case .circle3pt:
            return Primitive(kind: .circle3pt, points: [CGPoint(x: -m, y: 0), CGPoint(x: 0, y: m), CGPoint(x: 0, y: -m)])
        case .circle2pt:
            return Primitive(kind: .circle2pt, points: [.zero, CGPoint(x: 2 * m, y: m)])
        case .arc3pt:
            return Primitive(kind: .arc3pt, points: [CGPoint(x: -m, y: 0), CGPoint(x: 0, y: m), CGPoint(x: m, y: 0)])
        case .arc2pt:
            return Primitive(kind: .arc2pt, points: [.zero, CGPoint(x: 2 * m, y: 0), CGPoint(x: 0, y: 2 * m)])
        case .bezier:
            return Primitive(kind: .bezier, points: [
                CGPoint(x: -2 * m, y: 0), CGPoint(x: -m, y: 2 * m),
                CGPoint(x: m, y: -2 * m), CGPoint(x: 2 * m, y: 0),
            ])
        case .pin:
            var p = Primitive(kind: .pin, points: [.zero])
            p.text = "Name"
            p.number = 1
            p.radius = 2 * m
            return p
        case .wire:
            return Primitive(kind: .wire, points: [CGPoint(x: -m, y: 0), CGPoint(x: m, y: 0)])
        case .netLabel:
            var p = Primitive(kind: .netLabel, points: [.zero])
            p.text = "NET"
            return p
        }
    }

    // MARK: - Control points

    var controlPoints: [CGPoint] {
        switch kind {
        case .text: return [points[0], textAnchor]
        case .pin: return [points[0], pinEnd]
        default: return points
        }
    }

    /// Point on the text's arc at the middle of the text.
    var textAnchor: CGPoint {
        points[0] + CGPoint(x: radius * sin(angle), y: radius * cos(angle))
    }

    var pinEnd: CGPoint {
        points[0] + CGPoint(polarRadius: radius, angle: angle)
    }

    /// Whether a control point should snap to the grid when released.
    func snapsControlPoint(_ index: Int) -> Bool {
        !(kind == .text && index == 1)
    }

    mutating func move(by d: CGPoint) {
        for i in points.indices { points[i] += d }
    }

    mutating func moveControlPoint(_ i: Int, to q: CGPoint) {
        switch kind {
        case .text:
            if i == 0 {
                move(by: q - points[0])
            } else {
                let v = q - points[0]
                radius = max(v.length, 1)
                angle = atan2(v.x, v.y)
            }
        case .pin:
            if i == 0 {
                move(by: q - points[0])
            } else {
                let v = q - points[0]
                radius = max(v.length, 2)
                angle = atan2(v.y, v.x)
            }
        case .rectangle:
            moveRectangleCorner(i, to: q)
        case .circle2pt:
            if i == 0 { move(by: q - points[0]) } else { points[1] = q }
        case .arc2pt:
            let c = points[0]
            if i == 0 {
                move(by: q - c)
            } else {
                // Dragging either end changes the radius; the other end follows.
                points[i] = q
                let r = (q - c).length
                let other = i == 1 ? 2 : 1
                if let u = (points[other] - c).unit {
                    points[other] = c + u * r
                }
            }
        default:
            if points.indices.contains(i) { points[i] = q }
        }
    }

    /// Keep a rectangle rectangular (in its own rotation) while a corner is dragged.
    private mutating func moveRectangleCorner(_ i: Int, to q: CGPoint) {
        let opposite = points[(i + 2) % 4]
        let axisX = (points[3] - points[0]).unit ?? (points[2] - points[1]).unit ?? CGPoint(x: 1, y: 0)
        let axisY = CGPoint(x: -axisX.y, y: axisX.x)
        let diag = q - opposite
        let alongX = opposite + axisX * diag.dot(axisX)
        let alongY = opposite + axisY * diag.dot(axisY)
        points[i] = opposite + axisX * diag.dot(axisX) + axisY * diag.dot(axisY)
        // For even corners the next corner shares the X edge with the opposite
        // corner; for odd corners it shares the Y edge.
        if i % 2 == 0 {
            points[(i + 1) % 4] = alongX
            points[(i + 3) % 4] = alongY
        } else {
            points[(i + 1) % 4] = alongY
            points[(i + 3) % 4] = alongX
        }
    }

    // MARK: - Transforms

    mutating func rotate(by a: CGFloat, about c: CGPoint) {
        for i in points.indices { points[i] = points[i].rotated(by: a, about: c) }
        switch kind {
        case .text, .netLabel: angle -= a
        case .pin: angle += a
        default: break
        }
    }

    mutating func mirror(aboutX cx: CGFloat) {
        for i in points.indices { points[i] = points[i].mirrored(aboutX: cx) }
        switch kind {
        case .arc2pt: points.swapAt(1, 2)
        case .text, .netLabel: angle = -angle
        case .pin: angle = .pi - angle
        default: break
        }
    }

    // MARK: - Arcs and circles

    struct Arc {
        var center: CGPoint
        var radius: CGFloat
        /// Start angle, radians anticlockwise from +x.
        var start: CGFloat
        /// Anticlockwise sweep in radians; 2π for a full circle.
        var sweep: CGFloat

        var isFullCircle: Bool { sweep >= Geometry.twoPi - 1e-6 }
    }

    var arc: Arc? {
        switch kind {
        case .circle2pt:
            let r = points[0].distance(to: points[1])
            return r > 1e-6 ? Arc(center: points[0], radius: r, start: 0, sweep: Geometry.twoPi) : nil
        case .circle3pt:
            guard let c = Geometry.circleCenter(points[0], points[1], points[2]) else { return nil }
            return Arc(center: c, radius: points[0].distance(to: c), start: 0, sweep: Geometry.twoPi)
        case .arc2pt:
            let c = points[0]
            let r = points[1].distance(to: c)
            guard r > 1e-6 else { return nil }
            let a0 = (points[1] - c).angle, a1 = (points[2] - c).angle
            var sweep = Geometry.normalize(a1 - a0)
            if sweep < 1e-6 { sweep = Geometry.twoPi }
            return Arc(center: c, radius: r, start: a0, sweep: sweep)
        case .arc3pt:
            guard let c = Geometry.circleCenter(points[0], points[1], points[2]) else { return nil }
            let r = points[0].distance(to: c)
            let a0 = (points[0] - c).angle, am = (points[1] - c).angle, a1 = (points[2] - c).angle
            let sweep = Geometry.normalize(a1 - a0)
            if Geometry.normalize(am - a0) <= sweep {
                return Arc(center: c, radius: r, start: a0, sweep: sweep)
            }
            return Arc(center: c, radius: r, start: a1, sweep: Geometry.normalize(a0 - a1))
        default:
            return nil
        }
    }

    // MARK: - Paths

    /// Outline of the geometric kinds. Text and pins are drawn separately.
    var path: NSBezierPath {
        let p = NSBezierPath()
        p.lineWidth = lineWidth
        p.lineCapStyle = .round
        p.lineJoinStyle = .round
        switch kind {
        case .line:
            p.move(to: points[0])
            p.line(to: points[1])
        case .rectangle:
            p.move(to: points[0])
            for pt in points.dropFirst() { p.line(to: pt) }
            p.close()
        case .circle2pt, .circle3pt, .arc2pt, .arc3pt:
            if let a = arc {
                if a.isFullCircle {
                    p.appendOval(in: CGRect(x: a.center.x - a.radius, y: a.center.y - a.radius,
                                            width: 2 * a.radius, height: 2 * a.radius))
                } else {
                    p.appendArc(withCenter: a.center, radius: a.radius,
                                startAngle: a.start * 180 / .pi,
                                endAngle: (a.start + a.sweep) * 180 / .pi,
                                clockwise: false)
                }
            } else {
                // Degenerate (collinear or zero radius): show the control polygon.
                p.move(to: points[0])
                for pt in points.dropFirst() { p.line(to: pt) }
            }
        case .bezier:
            p.move(to: points[0])
            p.curve(to: points[3], controlPoint1: points[1], controlPoint2: points[2])
        case .wire:
            p.move(to: points[0])
            for pt in points.dropFirst() { p.line(to: pt) }
        case .text, .pin, .netLabel:
            break
        }
        return p
    }

    var canFill: Bool { ![.line, .text, .pin, .wire, .netLabel].contains(kind) }

    // MARK: - Text and pin layout

    struct Glyph {
        var string: String
        var center: CGPoint
        /// Anticlockwise rotation in radians.
        var rotation: CGFloat
        var size: CGSize

        var radius: CGFloat { max(size.width, size.height) / 2 }

        var outline: NSBezierPath {
            let p = NSBezierPath(rect: CGRect(x: -size.width / 2, y: -size.height / 2, width: size.width, height: size.height))
            let t = AffineTransform(rotationByRadians: rotation)
            p.transform(using: t)
            p.transform(using: AffineTransform(translationByX: center.x, byY: center.y))
            return p
        }
    }

    static func textAttributes(size: CGFloat) -> [NSAttributedString.Key: Any] {
        [.font: NSFont.systemFont(ofSize: size)]
    }

    /// Lays the text out along its arc, character by character. Text in the
    /// lower half of the circle is turned over so it still reads left to right,
    /// as OSText's "inversion" did.
    var textGlyphs: [Glyph] {
        let attrs = Primitive.textAttributes(size: Primitive.textFontSize)
        let chars = text.map { String($0) }
        let sizes = chars.map { ($0 as NSString).size(withAttributes: attrs) }
        let total = sizes.reduce(0) { $0 + $1.width }
        if radius < 0.5 {
            // Radius 0: straight text centred on the origin, turned clockwise
            // by `angle` but never upside down.
            let rotation = Geometry.readable(-angle)
            let dir = CGPoint(x: cos(rotation), y: sin(rotation))
            var s = -total / 2
            var glyphs: [Glyph] = []
            for (ch, size) in zip(chars, sizes) {
                glyphs.append(Glyph(string: ch, center: points[0] + dir * (s + size.width / 2), rotation: rotation, size: size))
                s += size.width
            }
            return glyphs
        }
        let r = max(radius, 1)
        let theta = Geometry.normalize(angle)
        let lower = theta > .pi / 2 && theta < 3 * .pi / 2
        var s = -total / 2
        var glyphs: [Glyph] = []
        for (ch, size) in zip(chars, sizes) {
            let mid = s + size.width / 2
            s += size.width
            let phi = lower ? angle - mid / r : angle + mid / r
            let center = points[0] + CGPoint(x: r * sin(phi), y: r * cos(phi))
            glyphs.append(Glyph(string: ch, center: center, rotation: lower ? .pi - phi : -phi, size: size))
        }
        return glyphs
    }

    static let netLabelFontSize: CGFloat = 4

    /// A net label's name sits just above the wire, starting at its
    /// attachment point and turned clockwise by `angle`.
    var netLabelGlyphs: [Glyph] {
        let attrs = Primitive.textAttributes(size: Primitive.netLabelFontSize)
        let chars = text.map { String($0) }
        let sizes = chars.map { ($0 as NSString).size(withAttributes: attrs) }
        let total = sizes.reduce(0) { $0 + $1.width }
        // The name always runs away from the attachment point along `angle`;
        // when that would read upside down it is turned over, so it is read
        // from the far end back towards the point.
        let out = CGPoint(x: cos(-angle), y: sin(-angle))
        let rotation = Geometry.readable(-angle)
        let dir = CGPoint(x: cos(rotation), y: sin(rotation))
        if let symbol = netSymbol {
            // Power and ground symbols: the name sits centred past the symbol.
            let height = sizes.map(\.height).max() ?? 0
            let centre = points[0] + symbol.axis * (symbol.textDistance + 1 + height / 2)
            var s = -total / 2
            var glyphs: [Glyph] = []
            for (ch, size) in zip(chars, sizes) {
                glyphs.append(Glyph(string: ch, center: centre + dir * (s + size.width / 2), rotation: rotation, size: size))
                s += size.width
            }
            return glyphs
        }
        let up = CGPoint(x: -dir.y, y: dir.x)
        let turned = dir.dot(out) < 0
        let start = points[0] + out * (turned ? 1 + total : 1)
        var s: CGFloat = 0
        var glyphs: [Glyph] = []
        for (ch, size) in zip(chars, sizes) {
            let center = start + dir * (s + size.width / 2) + up * (size.height / 2 + 0.3)
            glyphs.append(Glyph(string: ch, center: center, rotation: rotation, size: size))
            s += size.width
        }
        return glyphs
    }

    /// The lines of a power or ground symbol, and how far from the wire its
    /// name starts. Nil for a plain label.
    struct NetSymbol {
        var segments: [(CGPoint, CGPoint)] = []
        /// Closed shapes drawn solid (the power arrow's head).
        var solid: [[CGPoint]] = []
        var textDistance: CGFloat = 0
        /// Unit vector from the attachment point along the symbol.
        var axis: CGPoint = .zero
    }

    var netSymbol: NetSymbol? {
        let style = netStyle ?? .label
        guard kind == .netLabel, style != .label else { return nil }
        let out = CGPoint(x: cos(-angle), y: sin(-angle))
        let axis = style.pointsUp ? CGPoint(x: -out.y, y: out.x) : CGPoint(x: out.y, y: -out.x)
        let o = points[0]
        let stem: CGFloat = 4
        func at(_ along: CGFloat, _ across: CGFloat) -> CGPoint { o + axis * along + out * across }
        func outline(_ corners: [CGPoint]) -> [(CGPoint, CGPoint)] {
            Array(zip(corners, corners.dropFirst() + corners.prefix(1)))
        }
        var symbol = NetSymbol(segments: [(o, at(stem, 0))], textDistance: stem, axis: axis)
        switch style {
        case .label:
            return nil
        case .powerBar:
            symbol.segments.append((at(stem, -3), at(stem, 3)))
        case .powerArrow:
            let head = [at(stem, -1.5), at(stem + 2.5, 0), at(stem, 1.5)]
            symbol.segments += outline(head)
            symbol.solid.append(head)
            symbol.textDistance = stem + 2.5
        case .ground:
            for (i, half) in [3.0, 2.0, 1.0].enumerated() {
                let d = stem + 1.2 * CGFloat(i)
                symbol.segments.append((at(d, -half), at(d, half)))
            }
            symbol.textDistance = stem + 2.4
        case .signalGround:
            symbol.segments += outline([at(stem, -3), at(stem, 3), at(stem + 3, 0)])
            symbol.textDistance = stem + 3
        case .chassis:
            symbol.segments.append((at(stem, -3), at(stem, 3)))
            for x: CGFloat in [-3, 0, 3] {
                symbol.segments.append((at(stem, x), at(stem + 2, x - 1.5)))
            }
            symbol.textDistance = stem + 2
        }
        return symbol
    }

    /// Length of the underline drawn beneath a net label's name.
    var netLabelLength: CGFloat {
        let attrs = Primitive.textAttributes(size: Primitive.netLabelFontSize)
        return (text as NSString).size(withAttributes: attrs).width + 2
    }

    struct PinLayout {
        var segments: [(CGPoint, CGPoint)]
        var labels: [Glyph]
    }

    /// A pin: a line with its number sitting in a gap half way along and its
    /// name just past the inner end.
    var pinLayout: PinLayout {
        let o = points[0]
        let length = max(radius, 1)
        let dir = CGPoint(polarRadius: 1, angle: angle)
        let end = o + dir * length
        let attrs = Primitive.textAttributes(size: Primitive.pinFontSize)
        let readable = Geometry.readable(angle)

        let numberString = "\(number)"
        let numberSize = (numberString as NSString).size(withAttributes: attrs)
        let mid = o + dir * (length / 2)
        let gap = min(numberSize.width + 1, length * 0.8)
        var labels = [Glyph(string: numberString, center: mid, rotation: readable, size: numberSize)]
        if !text.isEmpty && nameHidden != true {
            let nameSize = (text as NSString).size(withAttributes: attrs)
            labels.append(Glyph(string: text, center: end + dir * (1.5 + nameSize.width / 2), rotation: readable, size: nameSize))
        }
        return PinLayout(segments: [(o, mid - dir * (gap / 2)), (mid + dir * (gap / 2), end)], labels: labels)
    }

    // MARK: - Measurement

    var bounds: CGRect {
        switch kind {
        case .text:
            let o = points[0]
            return textGlyphs.reduce(CGRect(x: o.x, y: o.y, width: 0, height: 0)) { $0.union($1.outline.bounds) }
        case .netLabel:
            let o = points[0]
            var r = CGRect(x: o.x, y: o.y, width: 0, height: 0)
            for (a, b) in netSymbol?.segments ?? [] {
                r = r.union(CGRect(corner: a, corner: b).insetBy(dx: -lineWidth / 2, dy: -lineWidth / 2))
            }
            return netLabelGlyphs.reduce(r) { $0.union($1.outline.bounds) }
        case .pin:
            let layout = pinLayout
            var r = CGRect(corner: points[0], corner: pinEnd).insetBy(dx: -lineWidth / 2, dy: -lineWidth / 2)
            for label in layout.labels { r = r.union(label.outline.bounds) }
            return r
        default:
            let p = path
            return p.isEmpty ? CGRect(origin: points[0], size: .zero) : p.bounds.insetBy(dx: -lineWidth / 2, dy: -lineWidth / 2)
        }
    }

    /// Distance from `p` to the drawn shape, zero inside filled shapes.
    func distance(to p: CGPoint) -> CGFloat {
        let raw: CGFloat
        switch kind {
        case .line:
            raw = Geometry.distance(from: p, toSegment: points[0], points[1])
        case .wire:
            raw = zip(points, points.dropFirst()).map { Geometry.distance(from: p, toSegment: $0, $1) }.min() ?? p.distance(to: points[0])
        case .netLabel:
            let glyphDistance = netLabelGlyphs.map { max(0, p.distance(to: $0.center) - $0.radius) }.min() ?? .greatestFiniteMagnitude
            let lineDistance = (netSymbol?.segments ?? []).map { Geometry.distance(from: p, toSegment: $0.0, $0.1) }.min() ?? .greatestFiniteMagnitude
            return min(glyphDistance, lineDistance, p.distance(to: points[0]))
        case .rectangle:
            if filled && path.contains(p) { return 0 }
            raw = (0..<4).map { Geometry.distance(from: p, toSegment: points[$0], points[($0 + 1) % 4]) }.min() ?? .greatestFiniteMagnitude
        case .circle2pt, .circle3pt, .arc2pt, .arc3pt:
            guard let a = arc else {
                raw = zip(points, points.dropFirst()).map { Geometry.distance(from: p, toSegment: $0, $1) }.min() ?? p.distance(to: points[0])
                break
            }
            if filled && path.contains(p) { return 0 }
            let d = p.distance(to: a.center)
            if a.isFullCircle || Geometry.normalize((p - a.center).angle - a.start) <= a.sweep {
                raw = abs(d - a.radius)
            } else {
                let s = a.center + CGPoint(polarRadius: a.radius, angle: a.start)
                let e = a.center + CGPoint(polarRadius: a.radius, angle: a.start + a.sweep)
                raw = min(p.distance(to: s), p.distance(to: e))
            }
        case .bezier:
            if filled && path.contains(p) { return 0 }
            raw = Geometry.distance(from: p, toBezier: points[0], points[1], points[2], points[3])
        case .text:
            let glyphDistance = textGlyphs.map { max(0, p.distance(to: $0.center) - $0.radius) }.min() ?? .greatestFiniteMagnitude
            return min(glyphDistance, p.distance(to: points[0]))
        case .pin:
            let layout = pinLayout
            let line = Geometry.distance(from: p, toSegment: points[0], pinEnd)
            let labels = layout.labels.map { max(0, p.distance(to: $0.center) - $0.radius) }.min() ?? .greatestFiniteMagnitude
            raw = min(line, labels)
        }
        return max(0, raw - lineWidth / 2)
    }
}

extension Primitive {
    /// Tidy a wire: drop repeated corners and corners in the middle of a
    /// straight run.
    mutating func simplifyWire() {
        guard kind == .wire else { return }
        var out: [CGPoint] = []
        for p in points where out.last.map({ $0.distance(to: p) > Netlist.tolerance }) ?? true {
            out.append(p)
        }
        var i = 1
        while i + 1 < out.count {
            let a = out[i] - out[i - 1], b = out[i + 1] - out[i]
            let cross = a.x * b.y - a.y * b.x
            if abs(cross) < 1e-6 && a.dot(b) > 0 {
                out.remove(at: i)
            } else {
                i += 1
            }
        }
        points = out.count >= 2 ? out : points
    }
}

extension Part {
    var isPrimitive: Bool { items.count == 1 }

    var isWiring: Bool { items.allSatisfy { $0.kind == .wire || $0.kind == .netLabel } }

    /// Indices of the pin items, in pin-number order.
    var pinIndices: [Int] {
        items.indices.filter { items[$0].kind == .pin }.sorted { items[$0].number < items[$1].number }
    }

    /// Refresh label text from the part's fields.
    mutating func syncLabels() {
        // Pieces of an exploded part keep showing the part's details.
        let info = self.info ?? explodedFrom?.info ?? PartInfo()
        for i in items.indices {
            if let field = items[i].field { items[i].text = info.text(for: field) }
        }
    }

    var hasPins: Bool { items.contains { $0.kind == .pin } }

    var showsPinNames: Bool {
        items.contains { $0.kind == .pin && $0.nameHidden != true }
    }

    mutating func setPinNames(visible: Bool) {
        for i in items.indices where items[i].kind == .pin {
            items[i].nameHidden = visible ? nil : true
        }
    }

    func showsLabel(_ field: LabelField) -> Bool {
        items.contains { $0.field == field }
    }

    /// Add or remove the sheet label for a field. New labels stack to the
    /// right of the part.
    mutating func setLabel(_ field: LabelField, visible: Bool) {
        if !visible {
            items.removeAll { $0.field == field }
            return
        }
        guard !showsLabel(field) else { return }
        let body = items.filter { $0.field == nil }.reduce(CGRect.null) { $0.unionOrSelf($1.bounds) }
        let frame = body.isNull ? bounds : body
        let row = CGFloat(items.filter { $0.field != nil }.count)
        var label = Primitive(kind: .text, points: [CGPoint(x: frame.maxX + 12, y: frame.midY + 4 - row * 7)])
        label.field = field
        label.color = items.first?.color ?? .defaultInk
        label.text = (info ?? PartInfo()).text(for: field)
        items.append(label)
    }

    /// The point snapped to the grid when the part is moved: its first pin's
    /// connection point if it has pins (so every pin stays on the grid),
    /// otherwise its first item's first point.
    var referencePoint: CGPoint {
        if let pin = items.first(where: { $0.kind == .pin }) { return pin.points[0] }
        return items.first?.points.first ?? .zero
    }

    var hasPinsOrWires: Bool { items.contains { $0.kind == .pin || $0.kind == .wire || $0.kind == .netLabel } }

    var bounds: CGRect { items.reduce(CGRect.null) { $0.unionOrSelf($1.bounds) } }

    func distance(to p: CGPoint) -> CGFloat {
        items.map { $0.distance(to: p) }.min() ?? .greatestFiniteMagnitude
    }

    mutating func move(by d: CGPoint) {
        for i in items.indices { items[i].move(by: d) }
        link?.move(by: d)
    }

    mutating func rotate(by a: CGFloat, about c: CGPoint) {
        for i in items.indices { items[i].rotate(by: a, about: c) }
        link?.rotate(by: a, about: c)
    }

    mutating func mirror(aboutX cx: CGFloat) {
        for i in items.indices { items[i].mirror(aboutX: cx) }
        link?.mirror(aboutX: cx)
    }
}
