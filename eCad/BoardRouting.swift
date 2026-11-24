//
//  BoardRouting.swift
//  eCad
//
//  Copper on the PCB: tracks on the top or bottom layer, vias between them,
//  and what is connected to what. The connectivity drives the ratsnest (only
//  connections still to route are drawn) and the board checks in Check
//  Design: copper of different nets too close, connections not yet routed,
//  and parts or tracks off the board.
//

import AppKit

enum CopperLayer: String, Codable, CaseIterable {
    case top, inner1, inner2, bottom

    /// The copper layers of a board with `count` of them (2 or 4), top first.
    static func stack(_ count: Int) -> [CopperLayer] { count >= 4 ? [.top, .inner1, .inner2, .bottom] : [.top, .bottom] }

    /// Where a via takes a track: top and bottom swap, the inner two swap.
    var other: CopperLayer {
        switch self {
        case .top: return .bottom
        case .bottom: return .top
        case .inner1: return .inner2
        case .inner2: return .inner1
        }
    }

    var title: String {
        switch self {
        case .top: return "Top"
        case .inner1: return "Inner 1"
        case .inner2: return "Inner 2"
        case .bottom: return "Bottom"
        }
    }

    /// Gerber file suffix and function, as KiCad names them.
    func gerber(of count: Int) -> (file: String, function: String) {
        switch self {
        case .top: return ("F_Cu", "Copper,L1,Top")
        case .inner1: return ("In1_Cu", "Copper,L2,Inr")
        case .inner2: return ("In2_Cu", "Copper,L3,Inr")
        case .bottom: return ("B_Cu", "Copper,L\(count),Bot")
        }
    }

    var color: NSColor {
        switch self {
        case .top: return NSColor(srgbRed: 0.85, green: 0.20, blue: 0.20, alpha: 0.85)
        case .inner1: return NSColor(srgbRed: 0.20, green: 0.60, blue: 0.30, alpha: 0.75)
        case .inner2: return NSColor(srgbRed: 0.65, green: 0.35, blue: 0.75, alpha: 0.75)
        case .bottom: return NSColor(srgbRed: 0.20, green: 0.40, blue: 0.85, alpha: 0.75)
        }
    }
}

struct Track: Codable, Equatable {
    var id = UUID()
    var layer: CopperLayer
    var width: CGFloat
    var points: [CGPoint]

    var path: NSBezierPath {
        let p = NSBezierPath()
        guard let first = points.first else { return p }
        p.move(to: first)
        for q in points.dropFirst() { p.line(to: q) }
        p.lineWidth = width
        p.lineCapStyle = .round
        p.lineJoinStyle = .round
        return p
    }

    var segments: [(CGPoint, CGPoint)] { Array(zip(points, points.dropFirst())) }
}

/// A copper fill over the whole board on one layer, joined to one net
/// (usually GND) and kept `clearance` away from copper of other nets.
struct Zone: Codable, Equatable {
    var id = UUID()
    var net: String
    var layer: CopperLayer
}

struct Via: Codable, Equatable {
    var id = UUID()
    var at: CGPoint
    var diameter: CGFloat = 0.6
    var drill: CGFloat = 0.3
}

/// The board's copper, worked out from placements, tracks and vias.
struct BoardCopper {
    struct PadSite {
        var placement: UUID
        var bottom = false
        var part: UUID
        var reference: String
        var pad: Pad
        var center: CGPoint
        /// Corners of a rectangular pad, or nil for a round one.
        var corners: [CGPoint]?
        var radius: CGFloat
        var layers: Set<CopperLayer>
        var net: Int?

        func contains(_ p: CGPoint) -> Bool {
            if let corners { return BoardCopper.polygon(corners, contains: p) }
            return p.distance(to: center) <= radius
        }

        /// Distance from the pad's edge to a segment (0 if they touch).
        func distance(to a: CGPoint, _ b: CGPoint) -> CGFloat {
            if let corners {
                if contains(a) || contains(b) { return 0 }
                let edges = zip(corners, corners.dropFirst() + corners.prefix(1))
                return edges.map { BoardCopper.segmentDistance(a, b, $0, $1) }.min() ?? .greatestFiniteMagnitude
            }
            return max(0, Geometry.distance(from: center, toSegment: a, b) - radius)
        }
    }

    var pads: [PadSite] = []
    var tracks: [Track] = []
    var vias: [Via] = []
    /// The net index of each zone of the board (nil if its net isn't in the schematic).
    var zoneNets: [Int?] = []
    /// Connected group of each pad, track and via (pads first, then tracks, then vias).
    var group: [Int] = []

    var trackBase: Int { pads.count }
    var viaBase: Int { pads.count + tracks.count }

    init(drawing: Drawing) {
        guard let index = drawing.boardPageIndex, let board = drawing.pages[index].board else { return }
        let netlist = Netlist(drawing: drawing)
        var parts: [UUID: Part] = [:]
        var netOfPin: [UUID: [Int: Int]] = [:]
        for part in drawing.boardParts {
            parts[part.id] = part
            for (i, item) in part.items.enumerated() where item.kind == .pin {
                if let net = netlist.netOf[ItemRef(part: part.id, item: i)] { netOfPin[part.id, default: [:]][item.number] = net }
            }
        }
        for placement in board.placements {
            guard let footprint = FootprintLibrary.footprint(named: placement.footprint) else { continue }
            for pad in footprint.pads {
                let center = placement.world(pad.center)
                let round = pad.shape == .circle
                var corners: [CGPoint]?
                if !round {
                    let w = pad.size.width / 2, h = pad.size.height / 2
                    corners = [CGPoint(x: -w, y: -h), CGPoint(x: w, y: -h), CGPoint(x: w, y: h), CGPoint(x: -w, y: h)].map { c in
                        let r = CGPoint(x: c.x * cos(pad.rotation) - c.y * sin(pad.rotation),
                                        y: c.x * sin(pad.rotation) + c.y * cos(pad.rotation))
                        return placement.world(pad.center + r)
                    }
                }
                pads.append(PadSite(placement: placement.id, bottom: placement.isBottom, part: placement.part,
                                    reference: parts[placement.part]?.info?.reference ?? "?", pad: pad,
                                    center: center, corners: corners, radius: min(pad.size.width, pad.size.height) / 2,
                                    layers: pad.drill == nil ? [placement.side ?? .top] : Set(CopperLayer.stack(board.layerCount)),
                                    net: pad.number == 0 ? nil : netOfPin[placement.part]?[pad.number]))
            }
        }
        tracks = board.tracks
        vias = board.vias

        // Join what touches.
        var parent = Array(0..<(pads.count + tracks.count + vias.count))
        func find(_ x: Int) -> Int {
            var r = x
            while parent[r] != r { r = parent[r] }
            var n = x
            while parent[n] != r { let next = parent[n]; parent[n] = r; n = next }
            return r
        }
        func join(_ a: Int, _ b: Int) { let ra = find(a), rb = find(b); if ra != rb { parent[ra] = rb } }

        for (t, track) in tracks.enumerated() {
            for (p, pad) in pads.enumerated() where pad.layers.contains(track.layer) {
                if track.points.contains(where: pad.contains) { join(trackBase + t, p) }
            }
            for (u, other) in tracks.enumerated() where u > t && other.layer == track.layer {
                if track.points.contains(where: { Netlist.isOn($0, other.points) })
                    || other.points.contains(where: { Netlist.isOn($0, track.points) }) {
                    join(trackBase + t, trackBase + u)
                }
            }
            for (v, via) in vias.enumerated() where track.points.contains(where: { $0.distance(to: via.at) <= via.diameter / 2 }) {
                join(trackBase + t, viaBase + v)
            }
        }
        for (v, via) in vias.enumerated() {
            for (p, pad) in pads.enumerated() where pad.contains(via.at) { join(viaBase + v, p) }
        }
        // Pads of one footprint with the same number are joined inside it.
        for a in pads.indices {
            for b in pads.indices where b > a && pads[a].placement == pads[b].placement
                && pads[a].pad.number == pads[b].pad.number && pads[a].pad.number != 0 {
                join(a, b)
            }
        }
        // A fill joins the pads of its net that sit on the board on its layer.
        for zone in board.zones {
            let net = netlist.nets.firstIndex { $0.name == zone.net }
            zoneNets.append(net)
            guard let net else { continue }
            let members = pads.indices.filter {
                pads[$0].net == net && pads[$0].layers.contains(zone.layer) && BoardCopper.polygon(board.outline, contains: pads[$0].center)
            }
            for m in members.dropFirst() { join(members[0], m) }
        }
        group = parent.indices.map(find)
    }

    func net(ofTrack t: Int) -> Int? { netOfGroup[group[trackBase + t]] }
    func net(ofVia v: Int) -> Int? { netOfGroup[group[viaBase + v]] }

    /// The net of each group, from the pads in it.
    var netOfGroup: [Int: Int] {
        var map: [Int: Int] = [:]
        for (i, pad) in pads.enumerated() { if let net = pad.net { map[group[i]] = net } }
        return map
    }

    /// Pairs of pads on the same net that still need joining, shortest first,
    /// as few as will connect each net (a spanning tree over the groups).
    var unrouted: [(CGPoint, CGPoint, net: Int)] {
        var parent: [Int: Int] = [:]
        func find(_ x: Int) -> Int {
            var r = x
            while let p = parent[r], p != r { r = p }
            return r
        }
        var result: [(CGPoint, CGPoint, net: Int)] = []
        let byNet = Dictionary(grouping: pads.indices.filter { pads[$0].net != nil }, by: { pads[$0].net! })
        for (net, members) in byNet where members.count > 1 {
            var edges: [(CGFloat, Int, Int)] = []
            for (x, a) in members.enumerated() {
                for b in members[(x + 1)...] where group[a] != group[b] {
                    edges.append((pads[a].center.distance(to: pads[b].center), a, b))
                }
            }
            for (_, a, b) in edges.sorted(by: { $0.0 < $1.0 }) {
                let ra = find(group[a]), rb = find(group[b])
                guard ra != rb else { continue }
                parent[ra] = rb
                result.append((pads[a].center, pads[b].center, net))
            }
        }
        return result
    }

    // MARK: - Geometry

    static func polygon(_ corners: [CGPoint], contains p: CGPoint) -> Bool {
        var inside = false
        var j = corners.count - 1
        for i in corners.indices {
            let a = corners[i], b = corners[j]
            if (a.y > p.y) != (b.y > p.y), p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x { inside.toggle() }
            j = i
        }
        return inside
    }

    static func segmentDistance(_ a1: CGPoint, _ a2: CGPoint, _ b1: CGPoint, _ b2: CGPoint) -> CGFloat {
        func cross(_ o: CGPoint, _ a: CGPoint, _ b: CGPoint) -> CGFloat { (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x) }
        let d1 = cross(b1, b2, a1), d2 = cross(b1, b2, a2), d3 = cross(a1, a2, b1), d4 = cross(a1, a2, b2)
        if ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0)) { return 0 }
        return min(Geometry.distance(from: a1, toSegment: b1, b2), Geometry.distance(from: a2, toSegment: b1, b2),
                   Geometry.distance(from: b1, toSegment: a1, a2), Geometry.distance(from: b2, toSegment: a1, a2))
    }

    // MARK: - Checks

    struct Problem {
        var error: Bool
        var message: String
        var at: CGPoint
    }

    /// Board rules: spacing between copper of different nets, connections
    /// still to route, and parts or tracks off the board.
    func problems(board: Board, netName: (Int) -> String) -> [Problem] {
        var found: [Problem] = []
        let nets = netOfGroup
        // Copper of different nets: compare by net, or by group for copper on no net.
        func key(_ i: Int) -> Int { nets[group[i]].map { $0 } ?? (-1 - group[i]) }
        func mm(_ v: CGFloat) -> String { String(format: "%.2f", Double(v)) }
        func report(_ gap: CGFloat, _ what: String, at p: CGPoint) {
            found.append(Problem(error: true, message: "Too close: \(what) are \(mm(max(gap, 0))) mm apart (\(mm(board.clearance)) mm needed)", at: p))
        }
        func padName(_ i: Int) -> String { "\(pads[i].reference) pad \(pads[i].pad.number)" }

        for (t, track) in tracks.enumerated() {
            let tk = key(trackBase + t)
            for (a, b) in track.segments {
                for (p, pad) in pads.enumerated() where pad.layers.contains(track.layer) && key(p) != tk {
                    let gap = pad.distance(to: a, b) - track.width / 2
                    if gap < board.clearance - 0.001 { report(gap, "a \(track.layer.title.lowercased()) track and \(padName(p))", at: pad.center) }
                }
                for (u, other) in tracks.enumerated() where u > t && other.layer == track.layer && key(trackBase + u) != tk {
                    for (c, d) in other.segments {
                        let gap = BoardCopper.segmentDistance(a, b, c, d) - (track.width + other.width) / 2
                        if gap < board.clearance - 0.001 { report(gap, "two \(track.layer.title.lowercased()) tracks", at: c) }
                    }
                }
                for (v, via) in vias.enumerated() where key(viaBase + v) != tk {
                    let gap = Geometry.distance(from: via.at, toSegment: a, b) - via.diameter / 2 - track.width / 2
                    if gap < board.clearance - 0.001 { report(gap, "a track and a via", at: via.at) }
                }
            }
        }
        for a in pads.indices {
            for b in pads.indices where b > a && key(a) != key(b) && !pads[a].layers.isDisjoint(with: pads[b].layers)
                && pads[a].placement != pads[b].placement {
                let gap = pads[a].distance(to: pads[b].center, pads[b].center) - pads[b].radius
                if gap < board.clearance - 0.001 { report(gap, "\(padName(a)) and \(padName(b))", at: pads[a].center) }
            }
        }
        for line in unrouted {
            found.append(Problem(error: false, message: "Net \(netName(line.net)) still needs a connection routed",
                                 at: CGPoint(x: (line.0.x + line.1.x) / 2, y: (line.0.y + line.1.y) / 2)))
        }
        let outline = board.outline
        var offBoard = Set<UUID>()
        for pad in pads where !BoardCopper.polygon(outline, contains: pad.center) && !offBoard.contains(pad.placement) {
            offBoard.insert(pad.placement)
            found.append(Problem(error: false, message: "\(pad.reference) is not on the board", at: pad.center))
        }
        for track in tracks {
            if let p = track.points.first(where: { !BoardCopper.polygon(outline, contains: $0) }) {
                found.append(Problem(error: true, message: "A \(track.layer.title.lowercased()) track runs off the board", at: p))
            }
        }
        return found
    }
}
