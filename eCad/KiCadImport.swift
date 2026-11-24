//
//  KiCadImport.swift
//  eCad
//
//  Reads KiCad 6 and later files: File ▸ Import KiCad Schematic… (.kicad_sch)
//  makes a new drawing, File ▸ Import KiCad Symbols… (.kicad_sym) adds the
//  symbols to the library, and File ▸ Import KiCad Footprints… (.kicad_mod
//  files or .pretty folders) adds footprints. Footprints are real size, so
//  they come in 1:1; only symbols and schematics are scaled.
//
//  KiCad draws on a 2.54 mm (100 mil) grid and eCad on a 10 mm grid, so
//  everything is scaled by 10 / 2.54: pins land on eCad's grid, a 2.54 mm pin
//  becomes 10 mm long, and an A4 KiCad page becomes about 1169 × 827 mm.
//

import AppKit

// MARK: - S-expressions

indirect enum SExpr {
    case atom(String)
    case list([SExpr])

    var items: [SExpr] {
        if case .list(let items) = self { return items }
        return []
    }

    /// The first word of a list: "symbol" in (symbol "R" …).
    var head: String? {
        if case .atom(let s)? = items.first { return s }
        return nil
    }

    func atom(_ i: Int) -> String? {
        guard items.indices.contains(i), case .atom(let s) = items[i] else { return nil }
        return s
    }

    func number(_ i: Int) -> CGFloat? { atom(i).flatMap { Double($0) }.map { CGFloat($0) } }

    func child(_ name: String) -> SExpr? { items.first { $0.head == name } }

    func children(_ name: String) -> [SExpr] { items.filter { $0.head == name } }

    /// (hide yes), a bare hide, or either inside (effects …).
    var isHidden: Bool {
        func hides(_ e: SExpr) -> Bool {
            e.items.contains { if case .atom("hide") = $0 { return true }; return false }
                || e.child("hide")?.atom(1) == "yes"
        }
        return hides(self) || child("effects").map(hides) == true
    }

    static func parse(_ text: String) throws -> SExpr {
        let bytes = Array(text.utf8)
        var i = 0
        func isSpace(_ c: UInt8) -> Bool { c == 32 || c == 9 || c == 10 || c == 13 }
        func skip() { while i < bytes.count, isSpace(bytes[i]) { i += 1 } }
        func value() throws -> SExpr {
            skip()
            guard i < bytes.count else { throw KiCadImport.ImportError.malformed }
            switch bytes[i] {
            case 40: // (
                i += 1
                var list: [SExpr] = []
                while true {
                    skip()
                    guard i < bytes.count else { throw KiCadImport.ImportError.malformed }
                    if bytes[i] == 41 { i += 1; return .list(list) }
                    list.append(try value())
                }
            case 34: // "
                i += 1
                var buffer: [UInt8] = []
                while i < bytes.count, bytes[i] != 34 {
                    if bytes[i] == 92, i + 1 < bytes.count {
                        i += 1
                        buffer.append(bytes[i] == 110 ? 10 : bytes[i])
                    } else {
                        buffer.append(bytes[i])
                    }
                    i += 1
                }
                i += 1
                return .atom(String(decoding: buffer, as: UTF8.self))
            default:
                let start = i
                while i < bytes.count, !isSpace(bytes[i]), bytes[i] != 40, bytes[i] != 41 { i += 1 }
                return .atom(String(decoding: bytes[start..<i], as: UTF8.self))
            }
        }
        return try value()
    }
}

// MARK: - Import

enum KiCadImport {
    enum ImportError: LocalizedError {
        case malformed, notSchematic, notSymbolLibrary, notFootprint

        var errorDescription: String? {
            switch self {
            case .malformed: return "The file isn't a readable KiCad file."
            case .notSchematic: return "The file isn't a KiCad 6 or later schematic (.kicad_sch)."
            case .notSymbolLibrary: return "The file isn't a KiCad 6 or later symbol library (.kicad_sym)."
            case .notFootprint: return "The file isn't a KiCad footprint (.kicad_mod)."
            }
        }
    }

    static let scale: CGFloat = 10 / 2.54

    /// A, B, C… for units 1, 2, 3…
    static func unitLetter(_ unit: Int) -> String {
        String(Character(Unicode.Scalar(UInt8(64 + min(max(unit, 1), 26)))))
    }

    /// Places library-space points (KiCad symbol coordinates, y up) in the drawing.
    struct Placement {
        var origin: CGPoint = .zero
        var rotation: CGFloat = 0      // anticlockwise, radians
        var mirrorX = false            // flip top to bottom
        var mirrorY = false            // flip left to right

        func point(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            var v = CGPoint(x: x * scale, y: y * scale)
            v = CGPoint(x: v.x * cos(rotation) - v.y * sin(rotation), y: v.x * sin(rotation) + v.y * cos(rotation))
            if mirrorX { v.y = -v.y }
            if mirrorY { v.x = -v.x }
            return round(origin + v)
        }

        /// An anticlockwise direction, turned the same way.
        func angle(_ a: CGFloat) -> CGFloat {
            var b = a + rotation
            if mirrorX { b = -b }
            if mirrorY { b = .pi - b }
            return b
        }
    }

    static func round(_ p: CGPoint) -> CGPoint {
        CGPoint(x: (p.x * 1e6).rounded() / 1e6, y: (p.y * 1e6).rounded() / 1e6)
    }

    static func point(_ e: SExpr?, _ placement: Placement) -> CGPoint? {
        guard let e, let x = e.number(1), let y = e.number(2) else { return nil }
        return placement.point(x, y)
    }

    // MARK: Symbols

    static func pinType(_ word: String) -> PinType {
        switch word {
        case "input": return .input
        case "output", "power_out": return .output
        case "bidirectional", "tri_state": return .bidirectional
        case "power_in": return .power
        case "open_collector", "open_emitter": return .openCollector
        case "no_connect": return .noConnect
        default: return .passive
        }
    }

    /// The symbol's units: (unit, body style, shapes), from (symbol "Name_1_1" …).
    static func units(of symbol: SExpr) -> [(unit: Int, style: Int, body: SExpr)] {
        symbol.children("symbol").compactMap { sub in
            guard let name = sub.atom(1) else { return nil }
            let parts = name.split(separator: "_")
            guard parts.count >= 3, let unit = Int(parts[parts.count - 2]), let style = Int(parts[parts.count - 1]) else { return nil }
            return (unit, style, sub)
        }
    }

    static func unitCount(of symbol: SExpr) -> Int {
        max(units(of: symbol).map(\.unit).max() ?? 1, 1)
    }

    /// The drawing of one unit of a symbol, placed.
    static func primitives(of symbol: SExpr, unit: Int, placement: Placement) -> [Primitive] {
        let namesHidden = symbol.child("pin_names")?.isHidden ?? false
        var items: [Primitive] = []
        for part in units(of: symbol) where (part.unit == 0 || part.unit == unit) && part.style <= 1 {
            for shape in part.body.items {
                items += primitives(from: shape, placement: placement, namesHidden: namesHidden)
            }
        }
        return items
    }

    private static func strokeWidth(_ shape: SExpr) -> CGFloat {
        let w = shape.child("stroke")?.child("width")?.number(1) ?? 0
        return w > 0 ? max(w * scale, 0.3) : 0.5
    }

    private static func filled(_ shape: SExpr) -> Bool {
        shape.child("fill")?.child("type")?.atom(1) == "outline"
    }

    private static func primitives(from shape: SExpr, placement: Placement, namesHidden: Bool) -> [Primitive] {
        let width = strokeWidth(shape)
        func make(_ kind: PrimitiveKind, _ points: [CGPoint]) -> Primitive {
            var p = Primitive(kind: kind, points: points)
            p.lineWidth = width
            p.filled = filled(shape) && p.canFill
            return p
        }
        let pts = (shape.child("pts")?.children("xy") ?? []).compactMap { point($0, placement) }
        switch shape.head {
        case "rectangle":
            guard let a = shape.child("start"), let b = shape.child("end"),
                  let x0 = a.number(1), let y0 = a.number(2), let x1 = b.number(1), let y1 = b.number(2) else { return [] }
            return [make(.rectangle, [placement.point(x0, y0), placement.point(x0, y1),
                                      placement.point(x1, y1), placement.point(x1, y0)])]
        case "polyline":
            return zip(pts, pts.dropFirst()).map { make(.line, [$0, $1]) }
        case "circle":
            guard let c = shape.child("center"), let cx = c.number(1), let cy = c.number(2),
                  let r = shape.child("radius")?.number(1) else { return [] }
            return [make(.circle2pt, [placement.point(cx, cy), placement.point(cx + r, cy)])]
        case "arc":
            guard let a = point(shape.child("start"), placement), let m = point(shape.child("mid"), placement),
                  let b = point(shape.child("end"), placement) else { return [] }
            return [make(.arc3pt, [a, m, b])]
        case "bezier":
            return pts.count == 4 ? [make(.bezier, pts)] : []
        case "text":
            guard let text = shape.atom(1), !shape.isHidden, let at = shape.child("at"),
                  let p = point(at, placement) else { return [] }
            var t = Primitive(kind: .text, points: [p])
            t.text = text
            t.angle = -placement.angle((at.number(3) ?? 0) * .pi / 180)
            return [t]
        case "pin":
            guard let at = shape.child("at"), let p = point(at, placement) else { return [] }
            var pin = Primitive(kind: .pin, points: [p])
            pin.angle = placement.angle((at.number(3) ?? 0) * .pi / 180)
            pin.radius = max((shape.child("length")?.number(1) ?? 2.54) * scale, 1)
            let name = shape.child("name")?.atom(1) ?? ""
            pin.text = name == "~" ? "" : name
            pin.number = Int(shape.child("number")?.atom(1) ?? "") ?? 0
            pin.pinType = pinType(shape.atom(1) ?? "passive")
            if namesHidden || pin.text.isEmpty { pin.nameHidden = true }
            return [pin]
        default:
            return []
        }
    }

    static func property(_ symbol: SExpr, _ name: String) -> SExpr? {
        symbol.children("property").first { $0.atom(1) == name }
    }

    static func propertyValue(_ symbol: SExpr, _ name: String) -> String {
        let v = property(symbol, name)?.atom(2) ?? ""
        return v == "~" ? "" : v
    }

    /// Reference, value, footprint and so on from the symbol's properties
    /// (an instance first, then its library symbol).
    static func info(instance: SExpr?, library: SExpr, symbolName: String) -> PartInfo {
        func value(_ name: String) -> String {
            let v = instance.map { propertyValue($0, name) } ?? ""
            return v.isEmpty ? propertyValue(library, name) : v
        }
        var info = PartInfo()
        let reference = value("Reference")
        if let parsed = PartInfo.parseReference(reference) {
            info.prefix = parsed.prefix
            info.index = instance == nil ? nil : parsed.index
        }
        info.name = symbolName
        info.value = value("Value")
        info.footprint = value("Footprint")
        info.datasheet = value("Datasheet")
        info.description = value("Description").isEmpty ? value("ki_description") : value("Description")
        let known: Set<String> = ["Reference", "Value", "Footprint", "Datasheet", "Description",
                                  "ki_description", "ki_keywords", "ki_fp_filters", "ki_locked"]
        for prop in (instance ?? library).children("property") {
            guard let name = prop.atom(1), !known.contains(name), let v = prop.atom(2), !v.isEmpty, v != "~" else { continue }
            if name.lowercased() == "manufacturer" { info.manufacturer = v } else { info.fields.append(PartField(name: name, value: v)) }
        }
        return info
    }

    /// Reference and value labels where the properties are shown.
    static func labels(_ owner: SExpr, placement: Placement) -> [Primitive] {
        [("Reference", LabelField.reference), ("Value", LabelField.value)].compactMap { name, field in
            guard let prop = property(owner, name), !prop.isHidden, let at = prop.child("at"),
                  let p = point(at, placement) else { return nil }
            var t = Primitive(kind: .text, points: [p])
            t.field = field
            t.angle = -((at.number(3) ?? 0) * .pi / 180)
            return t
        }
    }

    // MARK: Schematic

    struct Result {
        var drawing: Drawing
        var notes: [String]
    }

    static func paperSize(_ root: SExpr) -> CGSize {
        let paper = root.child("paper")
        let sizes: [String: CGSize] = [
            "A5": CGSize(width: 210, height: 148), "A4": CGSize(width: 297, height: 210),
            "A3": CGSize(width: 420, height: 297), "A2": CGSize(width: 594, height: 420),
            "A1": CGSize(width: 841, height: 594), "A0": CGSize(width: 1189, height: 841),
            "A": CGSize(width: 279.4, height: 215.9), "USLetter": CGSize(width: 279.4, height: 215.9),
            "B": CGSize(width: 431.8, height: 279.4), "USLegal": CGSize(width: 355.6, height: 215.9),
            "C": CGSize(width: 558.8, height: 431.8), "D": CGSize(width: 863.6, height: 558.8),
            "E": CGSize(width: 1117.6, height: 863.6),
        ]
        var size: CGSize
        if paper?.atom(1) == "User", let w = paper?.number(2), let h = paper?.number(3) {
            size = CGSize(width: w, height: h)
        } else {
            size = sizes[paper?.atom(1) ?? "A4"] ?? sizes["A4"]!
        }
        if paper?.items.contains(where: { if case .atom("portrait") = $0 { return true }; return false }) == true {
            size = CGSize(width: size.height, height: size.width)
        }
        return size
    }

    static func schematic(at url: URL) throws -> Result {
        let root = try SExpr.parse(String(contentsOf: url, encoding: .utf8))
        guard root.head == "kicad_sch" else { throw ImportError.notSchematic }
        var notes: [String] = []
        let paper = paperSize(root)
        let sheet = CGSize(width: (paper.width * scale).rounded(.up), height: (paper.height * scale).rounded(.up))
        // KiCad pages run y down from the top-left corner; eCad y up from the bottom.
        func place(_ at: SExpr?) -> CGPoint? {
            guard let at, let x = at.number(1), let y = at.number(2) else { return nil }
            return round(CGPoint(x: x * scale, y: (paper.height - y) * scale))
        }
        let sheetPlacement = Placement(origin: CGPoint(x: 0, y: paper.height * scale), mirrorX: true)

        var library: [String: SExpr] = [:]
        for symbol in root.child("lib_symbols")?.children("symbol") ?? [] {
            if let id = symbol.atom(1) { library[id] = symbol }
        }

        var page = Page(name: url.deletingPathExtension().lastPathComponent, parts: [])
        var skipped: [String: Int] = [:]

        for item in root.items {
            switch item.head {
            case "symbol":
                guard let id = item.child("lib_id")?.atom(1), let def = library[id], let at = item.child("at"),
                      let origin = place(at) else { continue }
                let mirror = item.child("mirror")?.atom(1)
                let placement = Placement(origin: origin, rotation: (at.number(3) ?? 0) * .pi / 180,
                                          mirrorX: mirror == "x", mirrorY: mirror == "y")
                let unit = Int(item.child("unit")?.atom(1) ?? "1") ?? 1
                let symbolName = String(id.split(separator: ":").last ?? Substring(id))

                if def.child("power") != nil {
                    // Power and ground symbols become net label symbols.
                    let items = primitives(of: def, unit: unit, placement: placement)
                    guard let pin = items.first(where: { $0.kind == .pin }) else { continue }
                    var label = Primitive(kind: .netLabel, points: [pin.points[0]])
                    let name = propertyValue(item, "Value").isEmpty ? symbolName : propertyValue(item, "Value")
                    label.text = name
                    let upper = name.uppercased()
                    if upper.contains("EARTH") || upper.contains("CHASSIS") {
                        label.netStyle = .chassis
                    } else if upper.contains("GND") || upper.contains("VSS") || upper.contains("VEE") {
                        label.netStyle = upper == "GND" || upper == "VSS" ? .ground : .signalGround
                    } else {
                        label.netStyle = .powerBar
                    }
                    // Ground hangs down and power stands up at angle 0; follow
                    // the symbol's turn.
                    label.angle = -(placement.rotation) + (placement.mirrorX ? .pi : 0)
                    page.parts.append(Part(items: [label]))
                    continue
                }

                var items = primitives(of: def, unit: unit, placement: placement)
                items += labels(item, placement: sheetPlacement)
                var details = info(instance: item, library: def, symbolName: symbolName)
                if unitCount(of: def) > 1 {
                    details.fields.append(PartField(name: "Unit", value: unitLetter(unit)))
                    notes.append("\(details.reference) has several units; each came in as its own part, so Check Design will report the reference as used more than once.")
                }
                var part = Part(items: items, info: details)
                part.syncLabels()
                page.parts.append(part)

            case "wire":
                let pts = (item.child("pts")?.children("xy") ?? []).compactMap(place)
                guard pts.count >= 2 else { continue }
                page.parts.append(Part(items: [Primitive(kind: .wire, points: pts)]))

            case "label", "global_label", "hierarchical_label":
                guard let name = item.atom(1), let at = item.child("at"), let p = place(at) else { continue }
                var label = Primitive(kind: .netLabel, points: [p])
                label.text = name
                label.angle = -((at.number(3) ?? 0) * .pi / 180)
                page.parts.append(Part(items: [label]))
                if item.head == "hierarchical_label" { skipped["hierarchical labels (imported as net labels)", default: 0] += 1 }

            case "text":
                guard let text = item.atom(1), let at = item.child("at"), let p = place(at) else { continue }
                var t = Primitive(kind: .text, points: [p])
                t.text = text
                t.angle = -((at.number(3) ?? 0) * .pi / 180)
                page.parts.append(Part(items: [t]))

            case "polyline":
                let pts = (item.child("pts")?.children("xy") ?? []).compactMap(place)
                for (a, b) in zip(pts, pts.dropFirst()) {
                    var line = Primitive(kind: .line, points: [a, b])
                    line.lineWidth = strokeWidth(item)
                    page.parts.append(Part(items: [line]))
                }

            case "bus", "bus_entry": skipped["buses", default: 0] += 1
            case "sheet": skipped["hierarchical sheets", default: 0] += 1
            case "image": skipped["images", default: 0] += 1
            case "rectangle", "circle", "arc", "text_box", "table": skipped["drawings (\(item.head ?? ""))", default: 0] += 1
            default: break
            }
        }

        // No-connect flags mark the pin they sit on.
        for nc in root.children("no_connect") {
            guard let p = place(nc.child("at")) else { continue }
            for i in page.parts.indices {
                for j in page.parts[i].items.indices where page.parts[i].items[j].kind == .pin
                    && page.parts[i].items[j].points[0].distance(to: p) < Netlist.tolerance {
                    page.parts[i].items[j].noConnect = true
                }
            }
        }
        _ = page.tidyWires()

        for (what, count) in skipped.sorted(by: { $0.key < $1.key }) {
            notes.append("Left out \(count) \(what).")
        }
        var drawing = Drawing(pages: [page])
        drawing.sheetSize = sheet
        if let title = root.child("title_block") {
            var block = TitleBlock()
            block.title = title.child("title")?.atom(1) ?? ""
            block.revision = title.child("rev")?.atom(1) ?? ""
            block.date = title.child("date")?.atom(1) ?? ""
            block.company = title.child("company")?.atom(1) ?? ""
            drawing.titleBlock = block
        }
        return Result(drawing: drawing, notes: notes)
    }

    // MARK: Symbol library

    /// Writes each symbol of a .kicad_sym file to `folder` as an .ecadpart;
    /// a symbol with several units gets one file per unit. Power symbols are
    /// left out (use net label styles). Returns how many parts were written.
    static func importSymbols(at url: URL, into folder: URL) throws -> Int {
        let root = try SExpr.parse(String(contentsOf: url, encoding: .utf8))
        guard root.head == "kicad_symbol_lib" else { throw ImportError.notSymbolLibrary }
        let symbols = root.children("symbol")
        var byName: [String: SExpr] = [:]
        for s in symbols { if let n = s.atom(1) { byName[n] = s } }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

        var written = 0
        for symbol in symbols {
            guard let name = symbol.atom(1), symbol.child("power") == nil else { continue }
            // A derived symbol (extends "Base") draws with its base's body.
            var body = symbol
            if let base = symbol.child("extends")?.atom(1), let parent = byName[base] {
                body = .list(parent.items.map { item -> SExpr in
                    guard item.head == "symbol", let sub = item.atom(1) else { return item }
                    return .list([.atom("symbol"), .atom(name + String(sub.dropFirst(base.count)))] + item.items.dropFirst(2))
                })
            }
            let count = unitCount(of: body)
            for unit in 1...count {
                var items = primitives(of: body, unit: unit, placement: Placement())
                items += labels(symbol, placement: Placement())
                guard !items.isEmpty else { continue }
                var details = info(instance: nil, library: symbol, symbolName: name)
                if count > 1 { details.fields.append(PartField(name: "Unit", value: unitLetter(unit))) }
                var part = Part(items: items, info: details)
                part.syncLabels()
                let safe = name.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
                let file = count > 1 ? "\(safe) unit \(unitLetter(unit))" : safe
                try LibraryViewController.saveDefinition(part, to: folder.appendingPathComponent(file)
                    .appendingPathExtension(LibraryViewController.partExtension))
                written += 1
            }
        }
        return written
    }

    // MARK: Footprints

    /// A KiCad footprint (.kicad_mod), in millimetres with y turned up. Pads
    /// keep their numbers (a name that isn't a number becomes 0, no net); the
    /// silkscreen comes from the F.SilkS layer.
    static func footprint(at url: URL) throws -> Footprint {
        let root = try SExpr.parse(String(contentsOf: url, encoding: .utf8))
        guard root.head == "footprint" || root.head == "module" else { throw ImportError.notFootprint }
        func xy(_ e: SExpr?) -> CGPoint? {
            guard let e, let x = e.number(1), let y = e.number(2) else { return nil }
            return CGPoint(x: x, y: -y)
        }
        var pads: [Pad] = []
        var silk: [Primitive] = []
        for item in root.items {
            switch item.head {
            case "pad":
                guard let at = item.child("at"), let center = xy(at),
                      let w = item.child("size")?.number(1), let h = item.child("size")?.number(2) else { continue }
                let shape: Pad.Shape
                switch item.atom(3) {
                case "circle": shape = .circle
                case "oval": shape = .oval
                case "roundrect": shape = .roundRect
                default: shape = .rect
                }
                var drill: CGFloat?
                if let d = item.child("drill") {
                    // (drill 0.8) or (drill oval 1.0 1.6): the narrower size.
                    let sizes = d.items.dropFirst().compactMap { e -> CGFloat? in
                        if case .atom(let a) = e, let v = Double(a) { return CGFloat(v) }
                        return nil
                    }
                    drill = sizes.min()
                }
                let kind = item.atom(2) ?? "smd"
                if kind == "smd" || kind == "connect" { drill = nil }
                pads.append(Pad(number: Int(item.atom(1) ?? "") ?? 0, shape: shape, center: center,
                                size: CGSize(width: w, height: h), rotation: (at.number(3) ?? 0) * .pi / 180,
                                drill: kind == "np_thru_hole" ? nil : drill))
            case "fp_line", "fp_circle", "fp_arc", "fp_rect", "fp_poly":
                guard item.child("layer")?.atom(1) == "F.SilkS" else { continue }
                let width = max(item.child("stroke")?.child("width")?.number(1) ?? item.child("width")?.number(1) ?? 0.12, 0.05)
                func make(_ kind: PrimitiveKind, _ points: [CGPoint]) -> Primitive {
                    var p = Primitive(kind: kind, points: points)
                    p.lineWidth = width
                    p.color = .defaultInk
                    return p
                }
                switch item.head {
                case "fp_line":
                    if let a = xy(item.child("start")), let b = xy(item.child("end")) { silk.append(make(.line, [a, b])) }
                case "fp_circle":
                    if let c = xy(item.child("center")), let e = xy(item.child("end")) { silk.append(make(.circle2pt, [c, e])) }
                case "fp_arc":
                    if let a = xy(item.child("start")), let m = xy(item.child("mid")), let b = xy(item.child("end")) {
                        silk.append(make(.arc3pt, [a, m, b]))
                    }
                case "fp_rect":
                    if let a = xy(item.child("start")), let b = xy(item.child("end")) {
                        let corners = [a, CGPoint(x: b.x, y: a.y), b, CGPoint(x: a.x, y: b.y)]
                        for (p, q) in zip(corners, corners.dropFirst() + corners.prefix(1)) { silk.append(make(.line, [p, q])) }
                    }
                default:
                    let pts = (item.child("pts")?.children("xy") ?? []).compactMap(xy)
                    for (p, q) in zip(pts, pts.dropFirst() + pts.prefix(1)) where pts.count > 1 { silk.append(make(.line, [p, q])) }
                }
            default:
                break
            }
        }
        let name = root.atom(1).map { String($0.split(separator: ":").last ?? Substring($0)) } ?? url.deletingPathExtension().lastPathComponent
        return Footprint(name: name, pads: pads, silk: silk, description: root.child("descr")?.atom(1) ?? "")
    }

    /// Adds .kicad_mod files, and every .kicad_mod in .pretty folders, to the
    /// library's Footprints folder. Returns how many were written and the
    /// files that couldn't be read.
    static func importFootprints(from urls: [URL]) -> (written: Int, failed: [String]) {
        var files: [URL] = []
        for url in urls {
            if url.pathExtension == "kicad_mod" {
                files.append(url)
            } else if let inside = try? FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: nil) {
                files += inside.filter { $0.pathExtension == "kicad_mod" }
            }
        }
        let folder = FootprintLibrary.folder
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var written = 0
        var failed: [String] = []
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        for file in files {
            do {
                let imported = try Self.footprint(at: file)
                let safe = imported.name.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
                let out = folder.appendingPathComponent(safe).appendingPathExtension(FootprintLibrary.fileExtension)
                try Gzip.compress(encoder.encode(imported)).write(to: out, options: .atomic)
                written += 1
            } catch {
                failed.append("\(file.lastPathComponent): \(error.localizedDescription)")
            }
        }
        return (written, failed)
    }
}
