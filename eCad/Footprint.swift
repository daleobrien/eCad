//
//  Footprint.swift
//  eCad
//
//  PCB footprints and the board page. Footprints are drawn 1:1 in
//  millimetres and live in the library's Footprints folder as .ecadfoot
//  files (made by Tools/make_footprints.py); a part finds its footprint by
//  its Footprint field. The PCB sits on a schematic sheet in its own box,
//  drawn at its own scale (2:1 to start), with one footprint per schematic
//  part, linked by the part's id, and ratsnest lines for the nets to route.
//

import AppKit

struct Pad: Codable, Equatable {
    enum Shape: String, Codable { case rect, roundRect, circle, oval }

    /// Matches the symbol's pin number; 0 for a mechanical pad.
    var number: Int
    var shape: Shape
    var center: CGPoint
    var size: CGSize
    var rotation: CGFloat = 0
    /// Hole diameter for a through-hole pad.
    var drill: CGFloat?

    /// The pad's outline in footprint coordinates.
    var path: NSBezierPath {
        let r = CGRect(x: -size.width / 2, y: -size.height / 2, width: size.width, height: size.height)
        let p: NSBezierPath
        switch shape {
        case .rect: p = NSBezierPath(rect: r)
        case .roundRect:
            let radius = min(size.width, size.height) * 0.25
            p = NSBezierPath(roundedRect: r, xRadius: radius, yRadius: radius)
        case .circle: p = NSBezierPath(ovalIn: r)
        case .oval:
            let radius = min(size.width, size.height) / 2
            p = NSBezierPath(roundedRect: r, xRadius: radius, yRadius: radius)
        }
        let t = AffineTransform(rotationByRadians: rotation)
        p.transform(using: t)
        p.transform(using: AffineTransform(translationByX: center.x, byY: center.y))
        return p
    }
}

struct Footprint: Codable, Equatable {
    var name: String
    var pads: [Pad]
    /// Silkscreen lines and circles.
    var silk: [Primitive]
    var description = ""

    var bounds: CGRect {
        var r = CGRect.null
        for pad in pads { r = r.union(pad.path.bounds) }
        for item in silk { r = r.union(item.bounds) }
        return r.isNull ? CGRect(x: -1, y: -1, width: 2, height: 2) : r
    }
}

/// Footprints from the library's Footprints folder, cached until the file changes.
enum FootprintLibrary {
    static let fileExtension = "ecadfoot"

    /// Where new footprints go: the main library's Footprints folder.
    static var folder: URL {
        LibraryViewController.libraryURL.appendingPathComponent("Footprints", isDirectory: true)
    }

    /// Footprints folders of every library, main library first.
    static var folders: [URL] {
        LibraryViewController.libraryURLs.map { $0.appendingPathComponent("Footprints", isDirectory: true) }
    }

    private static var cache: [String: (date: Date, footprint: Footprint)] = [:]

    /// Every footprint in the library, by name.
    static func names() -> [String] {
        let files = folders.flatMap { (try? FileManager.default.contentsOfDirectory(at: $0, includingPropertiesForKeys: nil)) ?? [] }
        return Array(Set(files.filter { $0.pathExtension == fileExtension }.map { $0.deletingPathExtension().lastPathComponent }))
            .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    static func footprint(named name: String) -> Footprint? {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty else { return nil }
        // "Library:Name" (KiCad style) looks up Name.
        let base = String(trimmed.split(separator: ":").last ?? Substring(trimmed))
        let exact = folders.map { $0.appendingPathComponent(base).appendingPathExtension(fileExtension) }
        var url: URL
        if let found = exact.first(where: { FileManager.default.fileExists(atPath: $0.path) }) {
            url = found
        } else {
            let files = folders.flatMap { (try? FileManager.default.contentsOfDirectory(at: $0, includingPropertiesForKeys: nil)) ?? [] }
            guard let match = files.first(where: {
                $0.pathExtension == fileExtension && $0.deletingPathExtension().lastPathComponent.caseInsensitiveCompare(base) == .orderedSame
            }) else { return nil }
            url = match
        }
        let date = (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate ?? .distantPast
        if let cached = cache[url.path], cached.date == date { return cached.footprint }
        guard let data = try? Data(contentsOf: url),
              let footprint = try? JSONDecoder().decode(Footprint.self, from: Gzip.unwrap(data)) else { return nil }
        cache[url.path] = (date, footprint)
        return footprint
    }
}

/// One schematic part's footprint on the board.
struct BoardPlacement: Codable, Equatable {
    var id = UUID()
    /// The schematic part it belongs to.
    var part: UUID
    /// Footprint name, from the part's Footprint field.
    var footprint: String
    var offset: CGPoint
    /// Anticlockwise, radians.
    var rotation: CGFloat = 0
    /// Which side of the board it sits on; nil is the top.
    var side: CopperLayer?

    var isBottom: Bool { side == .bottom }

    /// A footprint point on the board. On the bottom the footprint is seen
    /// from above, so it is mirrored left to right before it is turned.
    func world(_ p: CGPoint) -> CGPoint {
        let q = isBottom ? CGPoint(x: -p.x, y: p.y) : p
        return CGPoint(x: q.x * cos(rotation) - q.y * sin(rotation) + offset.x,
                       y: q.x * sin(rotation) + q.y * cos(rotation) + offset.y)
    }
}

/// The PCB, placed on a schematic sheet. Inside it everything is in board
/// millimetres; on the sheet it is drawn `scale` times larger, with board
/// point (0, 0) at `origin` (sheet millimetres).
struct Board: Codable, Equatable {
    /// The board's shape: corners of a polygon, in order, any shape.
    var outline: [CGPoint] = Board.rectangle(CGSize(width: 80, height: 50))
    var placements: [BoardPlacement] = []
    var origin: CGPoint = .zero
    /// Sheet millimetres per board millimetre.
    var scale: CGFloat = 2
    var tracks: [Track] = []
    var vias: [Via] = []
    /// Width of new tracks, and the least copper-to-copper spacing allowed.
    var trackWidth: CGFloat = 0.25
    var clearance: CGFloat = 0.2
    /// Copper fills, at most one per layer.
    var zones: [Zone] = []
    /// Copper layers: 2 (top and bottom) or 4 (with two inner layers).
    var layerCount = 2
    /// For the board maker.
    var thickness: CGFloat = 1.6
    var copperWeight = "1 oz"
    var maskColour = "Green"
    var finish = "HASL (lead free)"

    var layers: [CopperLayer] { CopperLayer.stack(layerCount) }

    static let margin: CGFloat = 5
    /// Room to the right of the board for parts not yet placed on it.
    static let staging: CGFloat = 40

    static func rectangle(_ size: CGSize, at corner: CGPoint = .zero) -> [CGPoint] {
        [corner, CGPoint(x: corner.x + size.width, y: corner.y),
         CGPoint(x: corner.x + size.width, y: corner.y + size.height), CGPoint(x: corner.x, y: corner.y + size.height)]
    }

    init() {}

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        outline = try c.decodeIfPresent([CGPoint].self, forKey: .outline) ?? Board.rectangle(CGSize(width: 80, height: 50))
        placements = try c.decodeIfPresent([BoardPlacement].self, forKey: .placements) ?? []
        origin = try c.decodeIfPresent(CGPoint.self, forKey: .origin) ?? .zero
        scale = try c.decodeIfPresent(CGFloat.self, forKey: .scale) ?? 2
        tracks = try c.decodeIfPresent([Track].self, forKey: .tracks) ?? []
        vias = try c.decodeIfPresent([Via].self, forKey: .vias) ?? []
        trackWidth = try c.decodeIfPresent(CGFloat.self, forKey: .trackWidth) ?? 0.25
        clearance = try c.decodeIfPresent(CGFloat.self, forKey: .clearance) ?? 0.2
        zones = try c.decodeIfPresent([Zone].self, forKey: .zones) ?? []
        layerCount = try c.decodeIfPresent(Int.self, forKey: .layerCount) ?? 2
        thickness = try c.decodeIfPresent(CGFloat.self, forKey: .thickness) ?? 1.6
        copperWeight = try c.decodeIfPresent(String.self, forKey: .copperWeight) ?? "1 oz"
        maskColour = try c.decodeIfPresent(String.self, forKey: .maskColour) ?? "Green"
        finish = try c.decodeIfPresent(String.self, forKey: .finish) ?? "HASL (lead free)"
    }

    var outlineBounds: CGRect {
        outline.dropFirst().reduce(CGRect(origin: outline.first ?? .zero, size: .zero)) {
            $0.union(CGRect(origin: $1, size: .zero))
        }
    }

    var outlinePath: NSBezierPath {
        let path = NSBezierPath()
        guard let first = outline.first else { return path }
        path.move(to: first)
        for p in outline.dropFirst() { path.line(to: p) }
        path.close()
        return path
    }

    /// A plain rectangle, corners in the usual order.
    var isRectangle: Bool { outline == Board.rectangle(outlineBounds.size, at: outlineBounds.origin) }

    /// What the box shows, in board millimetres: the board, footprints off
    /// it, and room on the right for new ones.
    var content: CGRect {
        var r = outlineBounds
        for p in placements { r = r.union(CGRect(x: p.offset.x - 5, y: p.offset.y - 5, width: 10, height: 10)) }
        for t in tracks { for q in t.points { r = r.union(CGRect(x: q.x - 1, y: q.y - 1, width: 2, height: 2)) } }
        r.size.width = max(r.width, outlineBounds.maxX + Board.staging - r.minX)
        return r.insetBy(dx: -Board.margin, dy: -Board.margin)
    }

    /// The box on the sheet.
    var frame: CGRect {
        let c = content
        return CGRect(x: origin.x + c.minX * scale, y: origin.y + c.minY * scale,
                      width: c.width * scale, height: c.height * scale)
    }
}

extension Drawing {
    var boardPageIndex: Int? { pages.firstIndex { $0.board != nil } }

    /// Parts that need a footprint on the board: every part with details and pins.
    var boardParts: [Part] {
        pages.flatMap(\.parts).filter { $0.info != nil && $0.hasPins }
    }

    /// Bring the board page in line with the schematic: add a placement for
    /// each new part (lined up to the right of the board), drop those whose
    /// part is gone, and follow footprint changes. Returns what changed.
    mutating func updateBoard() -> (added: Int, removed: Int, missing: [String]) {
        guard let b = boardPageIndex, var board = pages[b].board else { return (0, 0, []) }
        let parts = boardParts.sorted {
            ($0.info?.reference ?? "").localizedStandardCompare($1.info?.reference ?? "") == .orderedAscending
        }
        let ids = Set(parts.map(\.id))
        let before = board.placements.count
        board.placements.removeAll { !ids.contains($0.part) }
        let removed = before - board.placements.count

        var added = 0
        var missing: [String] = []
        let outline = board.outlineBounds
        var stagingY = outline.maxY - 5
        var stagingX = outline.maxX + 15
        var columnWidth: CGFloat = 0
        for part in parts {
            let name = part.info?.footprint ?? ""
            if let i = board.placements.firstIndex(where: { $0.part == part.id }) {
                board.placements[i].footprint = name
                continue
            }
            guard let footprint = FootprintLibrary.footprint(named: name) else {
                missing.append("\(part.info?.reference ?? "?") (\(name.isEmpty ? "no footprint" : name))")
                continue
            }
            let fb = footprint.bounds
            if stagingY - fb.height - 3 < outline.minY, columnWidth > 0 {
                // Start another column.
                stagingX += columnWidth + 4
                stagingY = outline.maxY - 5
                columnWidth = 0
            }
            columnWidth = max(columnWidth, fb.width)
            stagingY -= fb.height / 2 + 1
            let at = CGPoint(x: stagingX - fb.minX, y: stagingY - fb.midY).snapped(to: 0.5)
            stagingY -= fb.height / 2 + 2
            board.placements.append(BoardPlacement(part: part.id, footprint: name, offset: at))
            added += 1
        }
        pages[b].board = board
        return (added, removed, missing)
    }
}
