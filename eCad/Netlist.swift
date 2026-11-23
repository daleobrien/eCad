//
//  Netlist.swift
//  eCad
//
//  Works out which pins are wired together. Wires connect where a wire's
//  corner or end lands on a pin, on another wire, or on a net label; wires
//  that merely cross do not connect. Net labels with the same name join
//  their nets, across pages too.
//

import CoreGraphics
import Foundation

/// One item inside a part.
struct ItemRef: Hashable {
    var part: UUID
    var item: Int
}

struct Net {
    var name: String
    /// True when the name comes from a net label rather than being made up.
    var isNamed: Bool
    var wires: [ItemRef] = []
    var labels: [ItemRef] = []
    var pins: [ItemRef] = []
}

struct Netlist {
    private(set) var nets: [Net] = []
    /// Net index for every wire, label and connected pin.
    private(set) var netOf: [ItemRef: Int] = [:]
    /// Junction dots for each page.
    private(set) var junctions: [Int: [CGPoint]] = [:]

    static let tolerance: CGFloat = 0.01

    init(drawing: Drawing) {
        var parent: [ItemRef: ItemRef] = [:]

        func find(_ x: ItemRef) -> ItemRef {
            var root = x
            while let p = parent[root], p != root { root = p }
            var node = x
            while let p = parent[node], p != root {
                parent[node] = root
                node = p
            }
            return root
        }

        func union(_ a: ItemRef, _ b: ItemRef) {
            let ra = find(a), rb = find(b)
            if ra != rb { parent[ra] = rb }
        }

        var labelsByName: [String: [ItemRef]] = [:]
        var kinds: [ItemRef: PrimitiveKind] = [:]
        var order: [ItemRef] = []

        for (pageIndex, page) in drawing.pages.enumerated() {
            var wires: [(ItemRef, [CGPoint])] = []
            var points: [(ItemRef, CGPoint)] = []   // pins and labels connect at a single point

            for part in page.parts {
                for (i, item) in part.items.enumerated() {
                    let ref = ItemRef(part: part.id, item: i)
                    switch item.kind {
                    case .wire where item.points.count >= 2:
                        wires.append((ref, item.points))
                    case .pin:
                        points.append((ref, item.points[0]))
                    case .netLabel:
                        points.append((ref, item.points[0]))
                        let name = item.text.trimmingCharacters(in: .whitespaces)
                        if !name.isEmpty { labelsByName[name, default: []].append(ref) }
                    default:
                        continue
                    }
                    parent[ref] = ref
                    kinds[ref] = item.kind
                    order.append(ref)
                }
            }

            // Wire to wire: a corner or end of one on the other.
            for a in wires.indices {
                for b in wires.indices where b > a {
                    let (ra, pa) = wires[a], (rb, pb) = wires[b]
                    if pa.contains(where: { Netlist.isOn($0, pb) }) || pb.contains(where: { Netlist.isOn($0, pa) }) {
                        union(ra, rb)
                    }
                }
            }
            // Pins and labels: on a wire, or on each other.
            for (ref, p) in points {
                for (wire, path) in wires where Netlist.isOn(p, path) { union(ref, wire) }
            }
            for a in points.indices {
                for b in points.indices where b > a && points[a].1.distance(to: points[b].1) < Netlist.tolerance {
                    union(points[a].0, points[b].0)
                }
            }

            junctions[pageIndex] = Netlist.junctionPoints(wires: wires.map { $0.1 }, pins: points.filter { kinds[$0.0] == .pin }.map { $0.1 })
        }

        // Same-named labels join, on any page.
        for refs in labelsByName.values {
            for ref in refs.dropFirst() { union(refs[0], ref) }
        }

        // Collect nets: anything with a wire or label, or two pins touching.
        var groups: [ItemRef: Net] = [:]
        var groupOrder: [ItemRef] = []
        for ref in order {
            let root = find(ref)
            if groups[root] == nil {
                groups[root] = Net(name: "", isNamed: false)
                groupOrder.append(root)
            }
            switch kinds[ref] ?? .pin {
            case .wire: groups[root]?.wires.append(ref)
            case .netLabel: groups[root]?.labels.append(ref)
            default: groups[root]?.pins.append(ref)
            }
        }

        var labelText: [ItemRef: String] = [:]
        for (name, refs) in labelsByName { for r in refs { labelText[r] = name } }

        var unnamed = 0
        for root in groupOrder {
            guard var net = groups[root] else { continue }
            guard !net.wires.isEmpty || !net.labels.isEmpty || net.pins.count > 1 else { continue }
            if let name = net.labels.compactMap({ labelText[$0] }).sorted().first {
                net.name = name
                net.isNamed = true
            } else {
                unnamed += 1
                net.name = "N$\(unnamed)"
            }
            let index = nets.count
            nets.append(net)
            for r in net.wires + net.labels + net.pins { netOf[r] = index }
        }
    }

    // MARK: - Geometry

    static func isOn(_ p: CGPoint, _ path: [CGPoint]) -> Bool {
        zip(path, path.dropFirst()).contains { Geometry.distance(from: p, toSegment: $0, $1) < tolerance }
    }

    /// Points where three or more wire arms (or pins) meet.
    private static func junctionPoints(wires: [[CGPoint]], pins: [CGPoint]) -> [CGPoint] {
        var candidates: [CGPoint] = pins
        for path in wires {
            for end in [path[0], path[path.count - 1]] where !candidates.contains(where: { $0.distance(to: end) < tolerance }) {
                candidates.append(end)
            }
        }
        return candidates.filter { p in
            var arms = pins.filter { $0.distance(to: p) < tolerance }.count
            for path in wires {
                if path[0].distance(to: p) < tolerance || path[path.count - 1].distance(to: p) < tolerance {
                    arms += 1
                } else if isOn(p, path) {
                    arms += 2
                }
            }
            return arms >= 3
        }
    }

    // MARK: - Descriptions

    /// "R1-2" or "Q1-3 (C)" for a pin.
    static func pinName(_ ref: ItemRef, in drawing: Drawing) -> String {
        for page in drawing.pages {
            guard let part = page.parts.first(where: { $0.id == ref.part }), part.items.indices.contains(ref.item) else { continue }
            let pin = part.items[ref.item]
            let reference = part.info?.reference ?? "?"
            return pin.text.isEmpty ? "\(reference)-\(pin.number)" : "\(reference)-\(pin.number) (\(pin.text))"
        }
        return "?"
    }

    func summary(ofNet index: Int, in drawing: Drawing) -> String {
        guard nets.indices.contains(index) else { return "" }
        let net = nets[index]
        let pins = net.pins.map { Netlist.pinName($0, in: drawing) }
            .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
        return pins.isEmpty ? "Net \(net.name): not connected to any pins" : "Net \(net.name): " + pins.joined(separator: ", ")
    }

    /// Plain-text netlist, one net per line.
    func text(for drawing: Drawing, title: String) -> String {
        var lines = ["# eCad netlist: \(title)", "# net: pins (reference-pin)"]
        for net in nets.sorted(by: { $0.name.localizedStandardCompare($1.name) == .orderedAscending }) {
            let pins = net.pins.map { Netlist.pinName($0, in: drawing) }
                .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
            lines.append("\(net.name): " + pins.joined(separator: " "))
        }
        return lines.joined(separator: "\n") + "\n"
    }
}
