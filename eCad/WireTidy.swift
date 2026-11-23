//
//  WireTidy.swift
//  eCad
//
//  Keeps wiring clean after edits: wires that meet end to end (with nothing
//  else connected there) become one wire, overlapping straight pieces and
//  duplicates join, and corners in the middle of straight runs go.
//

import CoreGraphics
import Foundation

extension Page {
    private func isWire(_ i: Int) -> Bool {
        parts[i].isPrimitive && parts[i].items[0].kind == .wire && parts[i].items[0].points.count >= 2
    }

    /// True if anything other than wires `a` and `b` connects at `p`.
    private func hasOtherConnection(at p: CGPoint, excluding a: UUID, _ b: UUID) -> Bool {
        for part in parts where part.id != a && part.id != b {
            for item in part.items {
                switch item.kind {
                case .wire:
                    if Netlist.isOn(p, item.points) { return true }
                case .pin, .netLabel:
                    if item.points[0].distance(to: p) < Netlist.tolerance { return true }
                default:
                    break
                }
            }
        }
        return false
    }

    /// True if a pin, net label or wire other than `id` connects at `p`.
    func isConnected(at p: CGPoint, excluding id: UUID) -> Bool {
        hasOtherConnection(at: p, excluding: id, id)
    }

    /// Slide segment `i` of a wire by `offset`: straight across for
    /// horizontal and vertical segments, freely for slanted ones. The
    /// neighbouring segments stretch to follow. An end segment whose end is
    /// connected keeps that end where it is and grows a short leg to it.
    static func draggingSegment(_ points: [CGPoint], index i: Int, by offset: CGPoint,
                                keepStart: Bool, keepEnd: Bool) -> [CGPoint] {
        guard points.indices.contains(i + 1) else { return points }
        let a = points[i], b = points[i + 1]
        let d = segmentOffset(a, b, offset)
        var moved = points
        moved[i] += d
        moved[i + 1] += d
        if i + 1 == points.count - 1 && keepEnd { moved.append(b) }
        if i == 0 && keepStart { moved.insert(a, at: 0) }
        return moved
    }

    /// The part of `offset` a segment from `a` to `b` moves by: across only,
    /// for horizontal and vertical segments.
    static func segmentOffset(_ a: CGPoint, _ b: CGPoint, _ offset: CGPoint) -> CGPoint {
        let horizontal = abs(a.y - b.y) < Netlist.tolerance
        let vertical = abs(a.x - b.x) < Netlist.tolerance
        if horizontal && !vertical { return CGPoint(x: 0, y: offset.y) }
        if vertical && !horizontal { return CGPoint(x: offset.x, y: 0) }
        return offset
    }

    /// Move one end of a wire by `d`, keeping its last leg horizontal or
    /// vertical. A straight two-point wire gets a bend in the middle.
    static func movingEnd(_ points: [CGPoint], atStart: Bool, by d: CGPoint) -> [CGPoint] {
        var p = points
        if p.count == 2 {
            let mid = CGPoint(x: (p[0].x + p[1].x) / 2, y: (p[0].y + p[1].y) / 2)
            p = [p[0], mid, mid, p[1]]
        }
        let v = atStart ? 0 : p.count - 1
        let n = atStart ? 1 : p.count - 2
        let horizontal = abs(p[v].y - p[n].y) < Netlist.tolerance
        let vertical = abs(p[v].x - p[n].x) < Netlist.tolerance
        p[v] += d
        if horizontal && !vertical {
            p[n].y += d.y
        } else if vertical && !horizontal {
            p[n].x += d.x
        }
        return p
    }

    /// Tidy every wire on the page. Returns which wire each removed wire was
    /// merged into, so a selection can follow it.
    @discardableResult
    mutating func tidyWires() -> [UUID: UUID] {
        var mergedInto: [UUID: UUID] = [:]
        for i in parts.indices where isWire(i) { parts[i].items[0].simplifyWire() }

        var changed = true
        while changed {
            changed = false
            let wires = parts.indices.filter { isWire($0) }
            search: for a in wires {
                for b in wires where b != a {
                    let pa = parts[a].items[0].points, pb = parts[b].items[0].points
                    let idA = parts[a].id, idB = parts[b].id
                    var joined: [CGPoint]?

                    if Page.covers(pa, pb) {
                        joined = pa                                  // b is a duplicate or part of a
                    } else if let union = Page.collinearUnion(pa, pb) {
                        joined = union                               // overlapping straight pieces
                    } else if let chain = joinEnds(pa, pb, idA, idB) {
                        joined = chain                               // end to end
                    }
                    guard let points = joined else { continue }

                    parts[a].items[0].points = points
                    parts[a].items[0].simplifyWire()
                    mergedInto[idB] = idA
                    parts.remove(at: b)
                    changed = true
                    break search
                }
            }
        }

        // Follow chains (c merged into b, b into a) to the surviving wire.
        var result: [UUID: UUID] = [:]
        for id in mergedInto.keys {
            var target = id
            while let next = mergedInto[target] { target = next }
            result[id] = target
        }
        return result
    }

    /// Every corner and every segment midpoint of `b` lies on `a`.
    private static func covers(_ a: [CGPoint], _ b: [CGPoint]) -> Bool {
        b.allSatisfy { Netlist.isOn($0, a) }
            && zip(b, b.dropFirst()).allSatisfy { Netlist.isOn(CGPoint(x: ($0.x + $1.x) / 2, y: ($0.y + $1.y) / 2), a) }
    }

    /// Two straight wires on the same line that overlap become one.
    private static func collinearUnion(_ a: [CGPoint], _ b: [CGPoint]) -> [CGPoint]? {
        guard a.count == 2, b.count == 2, let dir = (a[1] - a[0]).unit else { return nil }
        let normal = CGPoint(x: -dir.y, y: dir.x)
        guard abs((b[0] - a[0]).dot(normal)) < Netlist.tolerance, abs((b[1] - a[0]).dot(normal)) < Netlist.tolerance else { return nil }
        let ts = [a[0], a[1], b[0], b[1]].map { ($0 - a[0]).dot(dir) }
        let (a0, a1) = (min(ts[0], ts[1]), max(ts[0], ts[1]))
        let (b0, b1) = (min(ts[2], ts[3]), max(ts[2], ts[3]))
        // A real overlap, not just touching at an end.
        guard min(a1, b1) - max(a0, b0) > Netlist.tolerance else { return nil }
        let lo = min(a0, b0), hi = max(a1, b1)
        return [a[0] + dir * lo, a[0] + dir * hi]
    }

    /// Join `a` and `b` where an end of one meets an end of the other, if
    /// nothing else connects at that point.
    private func joinEnds(_ a: [CGPoint], _ b: [CGPoint], _ idA: UUID, _ idB: UUID) -> [CGPoint]? {
        for aAtEnd in [true, false] {
            for bAtStart in [true, false] {
                let pa = aAtEnd ? a[a.count - 1] : a[0]
                let pb = bAtStart ? b[0] : b[b.count - 1]
                guard pa.distance(to: pb) < Netlist.tolerance else { continue }
                // A closed loop, or a T where a third wire or pin also connects: leave it.
                let aOther = aAtEnd ? a[0] : a[a.count - 1]
                let bOther = bAtStart ? b[b.count - 1] : b[0]
                if aOther.distance(to: bOther) < Netlist.tolerance { continue }
                if hasOtherConnection(at: pa, excluding: idA, idB) { continue }
                if Netlist.isOn(pa, Array(a.dropLast(aAtEnd ? 1 : 0).dropFirst(aAtEnd ? 0 : 1)))
                    || Netlist.isOn(pb, Array(b.dropFirst(bAtStart ? 1 : 0).dropLast(bAtStart ? 0 : 1))) {
                    continue
                }
                let first = aAtEnd ? a : Array(a.reversed())
                let second = bAtStart ? b : Array(b.reversed())
                return first + second.dropFirst()
            }
        }
        return nil
    }
}
