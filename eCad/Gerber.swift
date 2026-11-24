//
//  Gerber.swift
//  eCad
//
//  File ▸ Export Manufacturing Files…: Gerber X2 for each layer (copper,
//  solder mask, paste, silkscreen, board outline), an Excellon drill file,
//  and the assembly files (pick-and-place positions and a bill of materials
//  in the JLCPCB layout), plus a zip of the Gerbers and drill file to upload.
//

import AppKit
import CoreText

/// Writes one Gerber layer: apertures are collected as they are used.
final class GerberWriter {
    private var apertures: [String: Int] = [:]
    private var definitions: [String] = []
    private var body: [String] = []
    private var current: Int?
    private let function: String
    private let polarity: String

    init(function: String, negative: Bool = false) {
        self.function = function
        self.polarity = negative ? "Negative" : "Positive"
    }

    private static func n(_ v: CGFloat) -> String { String(format: "%.6f", Double(max(v, 0.001))) }

    private func select(_ template: String) {
        let d: Int
        if let existing = apertures[template] {
            d = existing
        } else {
            d = 10 + apertures.count
            apertures[template] = d
            definitions.append("%ADD\(d)\(template)*%")
        }
        if current != d {
            body.append("D\(d)*")
            current = d
        }
    }

    private func xy(_ p: CGPoint) -> String {
        "X\(Int((p.x * 1_000_000).rounded()))Y\(Int((p.y * 1_000_000).rounded()))"
    }

    func circle(at p: CGPoint, diameter: CGFloat) {
        select("C,\(Self.n(diameter))")
        body.append(xy(p) + "D03*")
    }

    func line(_ points: [CGPoint], width: CGFloat) {
        guard points.count >= 2 else { return }
        select("C,\(Self.n(width))")
        body.append(xy(points[0]) + "D02*")
        for p in points.dropFirst() { body.append(xy(p) + "D01*") }
    }

    func region(_ polygon: [CGPoint]) {
        guard polygon.count >= 3 else { return }
        body.append("G36*")
        body.append(xy(polygon[0]) + "D02*")
        for p in polygon.dropFirst() { body.append(xy(p) + "D01*") }
        body.append(xy(polygon[0]) + "D01*")
        body.append("G37*")
    }

    /// Clear (true) or dark (false) drawing from here on.
    func clear(_ on: Bool) { body.append(on ? "%LPC*%" : "%LPD*%") }

    /// A pad, grown by `grow` on every side (for mask openings and fill gaps).
    func pad(_ site: BoardCopper.PadSite, rotation: CGFloat, grow: CGFloat = 0) {
        let pad = site.pad
        var w = pad.size.width + 2 * grow, h = pad.size.height + 2 * grow
        let turns = rotation / (.pi / 2)
        let square = abs(turns - turns.rounded()) < 0.001
        if pad.shape == .circle || (pad.shape == .oval && abs(w - h) < 0.001) {
            circle(at: site.center, diameter: min(w, h))
        } else if pad.shape == .roundRect || (pad.shape == .oval && !square) {
            // Rounded corners as an outline, at any angle.
            let radius = pad.shape == .oval ? min(w, h) / 2 : min(pad.size.width, pad.size.height) * 0.25 + grow
            region(Self.roundedRectangle(center: site.center, width: w, height: h, radius: radius, rotation: rotation))
        } else if square {
            if Int(turns.rounded()) % 2 != 0 { swap(&w, &h) }
            select((pad.shape == .oval ? "O," : "R,") + "\(Self.n(w))X\(Self.n(h))")
            body.append(xy(site.center) + "D03*")
        } else if let corners = site.corners {
            // Turned to an odd angle: drawn as its outline.
            let c = site.center
            region(corners.map { CGPoint(x: c.x + ($0.x - c.x) * w / pad.size.width, y: c.y + ($0.y - c.y) * h / pad.size.height) })
        }
    }

    static func roundedRectangle(center: CGPoint, width: CGFloat, height: CGFloat, radius: CGFloat, rotation: CGFloat) -> [CGPoint] {
        let r = min(radius, width / 2, height / 2)
        let hx = width / 2 - r, hy = height / 2 - r
        var points: [CGPoint] = []
        for (i, corner) in [CGPoint(x: hx, y: hy), CGPoint(x: -hx, y: hy), CGPoint(x: -hx, y: -hy), CGPoint(x: hx, y: -hy)].enumerated() {
            for step in 0...6 {
                let a = CGFloat(i) * .pi / 2 + CGFloat(step) * .pi / 12
                points.append(CGPoint(x: corner.x + r * cos(a), y: corner.y + r * sin(a)))
            }
        }
        return points.map { p in
            CGPoint(x: center.x + p.x * cos(rotation) - p.y * sin(rotation), y: center.y + p.x * sin(rotation) + p.y * cos(rotation))
        }
    }

    /// Filled text: letters as dark regions, the holes in them (the middle of
    /// an O) cleared.
    func drawText(_ string: String, size: CGFloat, center: CGPoint, mirrored: Bool = false) {
        let font = CTFontCreateWithName("Helvetica-Bold" as CFString, size, nil)
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: string, attributes: [.font: font]))
        let path = CGMutablePath()
        for run in (CTLineGetGlyphRuns(line) as? [CTRun]) ?? [] {
            let count = CTRunGetGlyphCount(run)
            var glyphs = [CGGlyph](repeating: 0, count: count)
            var positions = [CGPoint](repeating: .zero, count: count)
            CTRunGetGlyphs(run, CFRange(location: 0, length: count), &glyphs)
            CTRunGetPositions(run, CFRange(location: 0, length: count), &positions)
            for i in 0..<count {
                if let glyph = CTFontCreatePathForGlyph(font, glyphs[i], nil) {
                    path.addPath(glyph, transform: CGAffineTransform(translationX: positions[i].x, y: positions[i].y))
                }
            }
        }
        let box = path.boundingBoxOfPath
        guard !box.isNull else { return }
        let shift = CGPoint(x: center.x - box.midX, y: center.y - box.midY)
        // Bottom-side text reads correctly from underneath, so it is mirrored here.
        let contours = ManufacturingExport.polylines(NSBezierPath(cgPath: path)).map { run in
            run.map { p -> CGPoint in
                let q = p + shift
                return mirrored ? CGPoint(x: 2 * center.x - q.x, y: q.y) : q
            }
        }
        // A contour inside an odd number of others is a hole.
        func depth(_ c: [CGPoint]) -> Int {
            contours.filter { $0 != c && BoardCopper.polygon($0, contains: c[0]) }.count
        }
        let holes = contours.filter { depth($0) % 2 == 1 }
        for c in contours where depth(c) % 2 == 0 { region(c) }
        if !holes.isEmpty {
            clear(true)
            for c in holes { region(c) }
            clear(false)
        }
    }

    var text: String {
        var lines = ["%TF.GenerationSoftware,eCad,,1*%", "%TF.FileFunction,\(function)*%",
                     "%TF.FilePolarity,\(polarity)*%", "%FSLAX46Y46*%", "%MOMM*%", "%LPD*%"]
        lines += definitions
        lines.append("G01*")
        lines += body
        lines.append("M02*")
        return lines.joined(separator: "\n") + "\n"
    }
}

enum ManufacturingExport {
    struct Output {
        var files: [String: String]
        /// The files that go in the zip for the board maker.
        var fabrication: [String]
        var notes: [String]
    }

    static func make(_ drawing: Drawing, name: String) -> Output? {
        guard let index = drawing.boardPageIndex, let board = drawing.pages[index].board else { return nil }
        let copper = BoardCopper(drawing: drawing)
        var rotationOf: [UUID: CGFloat] = [:]
        for p in board.placements { rotationOf[p.id] = p.rotation }
        func rotation(_ site: BoardCopper.PadSite) -> CGFloat { (rotationOf[site.placement] ?? 0) + site.pad.rotation }
        var files: [String: String] = [:]
        var notes: [String] = []
        var parts: [UUID: Part] = [:]
        for part in drawing.boardParts { parts[part.id] = part }

        // Copper, with any fill.
        for layer in board.layers {
            let (file, function) = layer.gerber(of: board.layerCount)
            let g = GerberWriter(function: function)
            for (z, zone) in board.zones.enumerated() where zone.layer == layer {
                let net = copper.zoneNets[z]
                g.region(board.outline)
                g.clear(true)
                for site in copper.pads where site.layers.contains(layer) && (site.net == nil || site.net != net) {
                    g.pad(site, rotation: rotation(site), grow: board.clearance)
                }
                for (t, track) in copper.tracks.enumerated() where track.layer == layer && (net == nil || copper.net(ofTrack: t) != net) {
                    g.line(track.points, width: track.width + 2 * board.clearance)
                }
                for (v, via) in copper.vias.enumerated() where net == nil || copper.net(ofVia: v) != net {
                    g.circle(at: via.at, diameter: via.diameter + 2 * board.clearance)
                }
                g.clear(false)
            }
            for site in copper.pads where site.layers.contains(layer) { g.pad(site, rotation: rotation(site)) }
            for track in copper.tracks where track.layer == layer { g.line(track.points, width: track.width) }
            for via in copper.vias { g.circle(at: via.at, diameter: via.diameter) }
            files["\(name)-\(file).gbr"] = g.text
        }

        // Solder mask openings (pads only; vias are covered) and paste for SMD pads.
        for (layer, file, function) in [(CopperLayer.top, "F_Mask", "Soldermask,Top"), (CopperLayer.bottom, "B_Mask", "Soldermask,Bot")] {
            let g = GerberWriter(function: function, negative: true)
            for site in copper.pads where site.layers.contains(layer) { g.pad(site, rotation: rotation(site), grow: 0.05) }
            files["\(name)-\(file).gbr"] = g.text
        }
        for (bottom, file, function) in [(false, "F_Paste", "Paste,Top"), (true, "B_Paste", "Paste,Bot")] {
            let paste = GerberWriter(function: function)
            for site in copper.pads where site.pad.drill == nil && site.bottom == bottom { paste.pad(site, rotation: rotation(site)) }
            if bottom && !copper.pads.contains(where: { $0.bottom }) { continue }
            files["\(name)-\(file).gbr"] = paste.text
        }

        // Silkscreen: the footprints' outlines, and each reference in the
        // middle of its footprint, as on screen.
        let topSilk = GerberWriter(function: "Legend,Top")
        let bottomSilk = GerberWriter(function: "Legend,Bot")
        for placement in board.placements {
            guard let footprint = FootprintLibrary.footprint(named: placement.footprint) else { continue }
            let silk = placement.isBottom ? bottomSilk : topSilk
            for item in footprint.silk {
                for run in polylines(item.path) { silk.line(run.map(placement.world), width: item.lineWidth) }
            }
        }
        for placement in board.placements {
            let silk = placement.isBottom ? bottomSilk : topSilk
            guard let footprint = FootprintLibrary.footprint(named: placement.footprint),
                  let reference = parts[placement.part]?.info?.reference else { continue }
            let fb = footprint.bounds
            let corners = [CGPoint(x: fb.minX, y: fb.minY), CGPoint(x: fb.maxX, y: fb.maxY),
                           CGPoint(x: fb.minX, y: fb.maxY), CGPoint(x: fb.maxX, y: fb.minY)].map(placement.world)
            let xs = corners.map(\.x), ys = corners.map(\.y)
            let width = (xs.max() ?? 0) - (xs.min() ?? 0), height = (ys.max() ?? 0) - (ys.min() ?? 0)
            let size = max(0.8, min(1.5, min(width, height) * 0.45))
            silk.drawText(reference, size: size,
                          center: CGPoint(x: ((xs.max() ?? 0) + (xs.min() ?? 0)) / 2, y: ((ys.max() ?? 0) + (ys.min() ?? 0)) / 2),
                          mirrored: placement.isBottom)
        }
        files["\(name)-F_SilkS.gbr"] = topSilk.text
        if board.placements.contains(where: \.isBottom) { files["\(name)-B_SilkS.gbr"] = bottomSilk.text }

        let edge = GerberWriter(function: "Profile,NP")
        edge.line(board.outline + board.outline.prefix(1), width: 0.1)
        files["\(name)-Edge_Cuts.gbr"] = edge.text

        // Drill: plated holes in through-hole pads and vias.
        var holes: [CGFloat: [CGPoint]] = [:]
        for site in copper.pads { if let d = site.pad.drill { holes[(d * 1000).rounded() / 1000, default: []].append(site.center) } }
        for via in copper.vias { holes[(via.drill * 1000).rounded() / 1000, default: []].append(via.at) }
        var drill = ["M48", "; eCad drill file, plated holes", "FMAT,2", "METRIC,TZ"]
        let sizes = holes.keys.sorted()
        for (i, d) in sizes.enumerated() { drill.append(String(format: "T%dC%.3f", i + 1, Double(d))) }
        drill += ["%", "G90", "G05"]
        for (i, d) in sizes.enumerated() {
            drill.append("T\(i + 1)")
            for p in holes[d] ?? [] { drill.append(String(format: "X%.3fY%.3f", Double(p.x), Double(p.y))) }
        }
        drill += ["T0", "M30"]
        files["\(name).drl"] = drill.joined(separator: "\n") + "\n"

        // Assembly: positions and a bill of materials, as JLCPCB lays them out.
        func csv(_ s: String) -> String {
            s.contains(where: { $0 == "," || $0 == "\"" }) ? "\"" + s.replacingOccurrences(of: "\"", with: "\"\"") + "\"" : s
        }
        var positions = ["Designator,Mid X,Mid Y,Layer,Rotation"]
        var bom: [String: (comment: String, footprint: String, lcsc: String, refs: [String])] = [:]
        for placement in board.placements.sorted(by: {
            (parts[$0.part]?.info?.reference ?? "").localizedStandardCompare(parts[$1.part]?.info?.reference ?? "") == .orderedAscending
        }) {
            guard let info = parts[placement.part]?.info else { continue }
            var degrees = (placement.rotation * 180 / .pi).truncatingRemainder(dividingBy: 360)
            if degrees < 0 { degrees += 360 }
            positions.append([info.reference, String(format: "%.3fmm", Double(placement.offset.x)),
                              String(format: "%.3fmm", Double(placement.offset.y)), placement.isBottom ? "Bottom" : "Top",
                              String(format: "%.0f", Double(degrees))].map(csv).joined(separator: ","))
            let comment = info.value.isEmpty ? info.name : info.value
            let lcsc = info.fields.first { ["lcsc", "lcsc part #", "lcsc part"].contains($0.name.lowercased()) }?.value ?? ""
            let key = comment + "|" + info.footprint + "|" + lcsc
            var line = bom[key] ?? (comment, info.footprint, lcsc, [])
            line.refs.append(info.reference)
            bom[key] = line
        }
        files["\(name)-positions.csv"] = positions.joined(separator: "\n") + "\n"
        var bomLines = ["Comment,Designator,Footprint,LCSC Part #"]
        for line in bom.values.sorted(by: { ($0.refs.first ?? "").localizedStandardCompare($1.refs.first ?? "") == .orderedAscending }) {
            let refs = line.refs.sorted { $0.localizedStandardCompare($1) == .orderedAscending }.joined(separator: ",")
            bomLines.append([line.comment, refs, line.footprint, line.lcsc].map(csv).joined(separator: ","))
        }
        files["\(name)-bom.csv"] = bomLines.joined(separator: "\n") + "\n"

        let missing = drawing.boardParts.count - board.placements.count
        if missing > 0 { notes.append("\(missing) part\(missing == 1 ? " has" : "s have") no footprint on the PCB and aren't in these files.") }
        // A note for the board maker with the stack-up and finish.
        files["\(name)-fabrication.txt"] = [
            "Board: \(name)",
            "Size: \(String(format: "%.1f × %.1f mm", Double(board.outlineBounds.width), Double(board.outlineBounds.height)))",
            "Copper layers: \(board.layerCount) (\(board.layers.map(\.title).joined(separator: ", ")))",
            "Thickness: \(String(format: "%g", Double(board.thickness))) mm",
            "Copper weight: \(board.copperWeight)",
            "Solder mask: \(board.maskColour)",
            "Surface finish: \(board.finish)",
            "Smallest track: \(String(format: "%g", Double(([board.trackWidth] + board.tracks.map(\.width)).min() ?? board.trackWidth))) mm",
            "Clearance: \(String(format: "%g", Double(board.clearance))) mm",
        ].joined(separator: "\n") + "\n"
        if !copper.unrouted.isEmpty { notes.append("\(copper.unrouted.count) connection\(copper.unrouted.count == 1 ? " is" : "s are") not routed yet.") }
        let fabrication = files.keys.filter { $0.hasSuffix(".gbr") || $0.hasSuffix(".drl") }.sorted()
        return Output(files: files, fabrication: fabrication, notes: notes)
    }

    /// A path as runs of straight lines (curves flattened).
    static func polylines(_ path: NSBezierPath) -> [[CGPoint]] {
        let flat = path.flattened
        var runs: [[CGPoint]] = []
        var run: [CGPoint] = []
        var start = CGPoint.zero
        var points = [NSPoint](repeating: .zero, count: 3)
        for i in 0..<flat.elementCount {
            switch flat.element(at: i, associatedPoints: &points) {
            case .moveTo:
                if run.count > 1 { runs.append(run) }
                run = [points[0]]
                start = points[0]
            case .lineTo:
                run.append(points[0])
            case .closePath:
                run.append(start)
            default:
                break
            }
        }
        if run.count > 1 { runs.append(run) }
        return runs
    }
}
