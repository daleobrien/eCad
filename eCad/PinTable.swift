//
//  PinTable.swift
//  eCad
//
//  Design ▸ New IC from Pin Table…: paste a datasheet's pin table and get
//  a symbol: a box with every pin on the 10 mm grid, names inside, numbers on
//  the pins, and the pin types set. Save it with Save as Library Part.
//

import AppKit

struct PinRow: Equatable {
    enum Side: Int { case left, right, top, bottom }

    var number: Int
    var name: String
    var type: PinType
    /// From the table, if it said; otherwise the layout decides.
    var side: Side?
}

enum PinTable {
    enum Layout: Int, CaseIterable {
        case powerLeft, split, package

        var title: String {
            switch self {
            case .powerLeft: return "Power and ground on the left, the rest on the right"
            case .split: return "Half on the left, half on the right, in table order"
            case .package: return "Around four sides, like the package (pin 1 top left)"
            }
        }
    }

    /// One pin per line: number and name, then optionally a type (in, out,
    /// io, power, passive, nc, oc) and a side (L, R, T, B), separated by
    /// tabs, commas or spaces. Lines without a pin number (headers) are skipped.
    static func parse(_ text: String) -> [PinRow] {
        var rows: [PinRow] = []
        for raw in text.components(separatedBy: .newlines) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard !line.isEmpty, !line.hasPrefix("#") else { continue }
            var fields: [String]
            if line.contains("\t") {
                fields = line.components(separatedBy: "\t")
            } else if line.contains(",") {
                fields = line.components(separatedBy: ",")
            } else {
                fields = line.split(whereSeparator: { $0 == " " }).map(String.init)
            }
            fields = fields.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            guard fields.count >= 2 else { continue }
            // Number then name, or name then number.
            if Int(fields[0]) == nil, Int(fields[1]) != nil { fields.swapAt(0, 1) }
            guard let number = Int(fields[0]) else { continue }
            let name = fields[1]
            var type: PinType?
            var side: PinRow.Side?
            for word in fields.dropFirst(2) {
                if let t = pinType(word) { type = t } else if let s = self.side(word) { side = s }
            }
            rows.append(PinRow(number: number, name: name, type: type ?? guessType(name), side: side))
        }
        return rows
    }

    private static func pinType(_ word: String) -> PinType? {
        switch word.lowercased().replacingOccurrences(of: " ", with: "") {
        case "in", "input", "i": return .input
        case "out", "output", "o": return .output
        case "io", "i/o", "bidir", "bidirectional", "inout": return .bidirectional
        case "pwr", "power", "p", "supply", "ground", "gnd": return .power
        case "passive", "pas", "analog", "a": return .passive
        case "nc", "noconnect", "notconnected": return .noConnect
        case "oc", "od", "opencollector", "opendrain": return .openCollector
        default: return nil
        }
    }

    private static func side(_ word: String) -> PinRow.Side? {
        switch word.lowercased() {
        case "l", "left": return .left
        case "r", "right": return .right
        case "t", "top": return .top
        case "b", "bottom": return .bottom
        default: return nil
        }
    }

    /// Supplies, grounds and NC by name; everything else passive.
    static func guessType(_ name: String) -> PinType {
        let n = name.uppercased()
        if n == "NC" || n == "N/C" || n == "DNC" { return .noConnect }
        let supplies = ["VDD", "VCC", "VSS", "GND", "VBAT", "VIN", "VBUS", "AVDD", "DVDD", "AGND", "DGND", "PGND", "VEE", "V+", "V-"]
        if supplies.contains(where: { n == $0 || n.hasPrefix($0 + "_") || n.hasPrefix($0 + "/") }) { return .power }
        return .passive
    }

    /// The symbol, centred near the origin with every pin end on the grid.
    static func makePart(_ rows: [PinRow], name: String, prefix: String, footprint: String, layout: Layout) -> Part {
        // Which side each pin goes on, in the order it is drawn
        // (left and right top to bottom, top and bottom left to right).
        var sides: [PinRow.Side: [PinRow]] = [.left: [], .right: [], .top: [], .bottom: []]
        let free = rows.filter { $0.side == nil }
        for row in rows where row.side != nil { sides[row.side!, default: []].append(row) }
        switch layout {
        case .powerLeft:
            let power = free.filter { $0.type == .power }
            sides[.left, default: []] += power.isEmpty ? Array(free.prefix((free.count + 1) / 2)) : power
            sides[.right, default: []] += power.isEmpty ? Array(free.dropFirst((free.count + 1) / 2)) : free.filter { $0.type != .power }
        case .split:
            sides[.left, default: []] += free.prefix((free.count + 1) / 2)
            sides[.right, default: []] += free.dropFirst((free.count + 1) / 2)
        case .package:
            // Anticlockwise from pin 1 at the top of the left side.
            let sorted = free.sorted { $0.number < $1.number }
            let quarter = Int((Double(sorted.count) / 4).rounded(.up))
            let chunks = stride(from: 0, to: sorted.count, by: max(quarter, 1)).map { Array(sorted[$0..<min($0 + quarter, sorted.count)]) }
            if chunks.count > 0 { sides[.left, default: []] += chunks[0] }
            if chunks.count > 1 { sides[.bottom, default: []] += chunks[1] }
            if chunks.count > 2 { sides[.right, default: []] += chunks[2].reversed() }
            if chunks.count > 3 { sides[.top, default: []] += chunks[3].reversed() }
        }
        let left = sides[.left] ?? [], right = sides[.right] ?? []
        let top = sides[.top] ?? [], bottom = sides[.bottom] ?? []

        // Size the box from the names it has to hold.
        let attrs = Primitive.textAttributes(size: Primitive.pinFontSize)
        func width(_ rows: [PinRow]) -> CGFloat {
            rows.map { ($0.name as NSString).size(withAttributes: attrs).width + 1.5 }.max() ?? 0
        }
        func up(_ x: CGFloat) -> CGFloat { (x / gridPitch).rounded(.up) * gridPitch }
        let halfWidth = max(up((width(left) + width(right) + 6) / 2),
                            up(CGFloat(max(top.count, bottom.count) + 1) * gridPitch / 2), gridPitch)
        let topRoom = top.isEmpty ? 0 : up(width(top) + 2)
        let bottomRoom = bottom.isEmpty ? 0 : up(width(bottom) + 2)
        let rowsHigh = max(left.count, right.count, 1)
        let firstRow = CGFloat((rowsHigh - 1) / 2) * gridPitch        // y of the first side pin
        let bodyTop = firstRow + gridPitch + topRoom
        let bodyBottom = firstRow - CGFloat(rowsHigh) * gridPitch - bottomRoom

        func pin(_ row: PinRow, at origin: CGPoint, angle: CGFloat) -> Primitive {
            var p = Primitive(kind: .pin, points: [origin])
            p.number = row.number
            p.text = row.name
            p.angle = angle
            p.radius = gridPitch
            p.pinType = row.type
            return p
        }
        var items = [Primitive(kind: .rectangle, points: [
            CGPoint(x: -halfWidth, y: bodyBottom), CGPoint(x: -halfWidth, y: bodyTop),
            CGPoint(x: halfWidth, y: bodyTop), CGPoint(x: halfWidth, y: bodyBottom),
        ])]
        for (i, row) in left.enumerated() {
            items.append(pin(row, at: CGPoint(x: -halfWidth - gridPitch, y: firstRow - CGFloat(i) * gridPitch), angle: 0))
        }
        for (i, row) in right.enumerated() {
            items.append(pin(row, at: CGPoint(x: halfWidth + gridPitch, y: firstRow - CGFloat(i) * gridPitch), angle: .pi))
        }
        func across(_ count: Int) -> CGFloat { -CGFloat((count - 1) / 2) * gridPitch }
        for (i, row) in top.enumerated() {
            items.append(pin(row, at: CGPoint(x: across(top.count) + CGFloat(i) * gridPitch, y: bodyTop + gridPitch), angle: -.pi / 2))
        }
        for (i, row) in bottom.enumerated() {
            items.append(pin(row, at: CGPoint(x: across(bottom.count) + CGFloat(i) * gridPitch, y: bodyBottom - gridPitch), angle: .pi / 2))
        }
        func label(_ field: LabelField, at y: CGFloat) -> Primitive {
            var t = Primitive(kind: .text, points: [CGPoint(x: 0, y: y)])
            t.field = field
            return t
        }
        items.append(label(.reference, at: bodyTop + (top.isEmpty ? 5 : gridPitch + 5)))
        items.append(label(.name, at: bodyBottom - (bottom.isEmpty ? 5 : gridPitch + 5)))

        var info = PartInfo()
        info.prefix = prefix.isEmpty ? "U" : prefix
        info.name = name
        info.footprint = footprint
        var part = Part(items: items, info: info)
        part.syncLabels()
        return part
    }
}
