//
//  KiCadNetlist.swift
//  eCad
//
//  File ▸ Export KiCad Netlist…: the drawing as a KiCad netlist (.net,
//  S-expression format "E"), which KiCad's PCB editor reads with
//  File ▸ Import ▸ Netlist, so boards can be laid out in KiCad until eCad
//  has its own PCB editor.
//

import Foundation

extension Netlist {
    func kicadText(for drawing: Drawing, title: String) -> String {
        func q(_ s: String) -> String {
            "\"" + s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"") + "\""
        }
        let date = ISO8601DateFormatter().string(from: Date())
        var out = ["(export (version \"E\")",
                   "  (design (source \(q(title))) (date \(q(date))) (tool \"eCad\"))",
                   "  (components"]

        // Components: every part with details, in reference order.
        let parts = drawing.pages.flatMap(\.parts).filter { $0.info != nil && $0.hasPins }
            .sorted { ($0.info?.reference ?? "").localizedStandardCompare($1.info?.reference ?? "") == .orderedAscending }
        for part in parts {
            guard let info = part.info else { continue }
            let id = part.id.uuidString.lowercased()
            var line = "    (comp (ref \(q(info.reference))) (value \(q(info.value.isEmpty ? info.name : info.value)))"
            let footprint = Netlist.kicadFootprint(info.footprint, prefix: info.prefix)
            if !footprint.isEmpty { line += " (footprint \(q(footprint)))" }
            if !info.datasheet.isEmpty { line += " (datasheet \(q(info.datasheet)))" }
            line += " (description \(q(info.description)))"
            var fields = [("Manufacturer", info.manufacturer), ("Name", info.name)] + info.fields.map { ($0.name, $0.value) }
            fields = fields.filter { !$0.0.isEmpty && !$0.1.isEmpty }
            if !fields.isEmpty {
                line += " (fields " + fields.map { "(field (name \(q($0.0))) \(q($0.1)))" }.joined(separator: " ") + ")"
            }
            line += " (libsource (lib \"eCad\") (part \(q(part.link?.name ?? (info.name.isEmpty ? info.prefix : info.name)))) (description \(q(info.description))))"
            line += " (sheetpath (names \"/\") (tstamps \"/\")) (tstamps \(q(id))))"
            out.append(line)
        }
        out.append("  )")

        // Nets: only those reaching at least one pin of a listed part.
        let listed = Set(parts.map(\.id))
        out.append("  (nets")
        var code = 0
        for net in nets.sorted(by: { $0.name.localizedStandardCompare($1.name) == .orderedAscending }) {
            let nodes: [String] = net.pins.compactMap { ref in
                guard listed.contains(ref.part),
                      let part = parts.first(where: { $0.id == ref.part }), part.items.indices.contains(ref.item),
                      let info = part.info else { return nil }
                let pin = part.items[ref.item]
                var node = "(node (ref \(q(info.reference))) (pin \(q(String(pin.number))))"
                if !pin.text.isEmpty { node += " (pinfunction \(q(pin.text)))" }
                if let type = pin.pinType { node += " (pintype \(q(Netlist.kicadPinType(type))))" }
                return node + ")"
            }
            guard !nodes.isEmpty else { continue }
            code += 1
            out.append("    (net (code \(q(String(code)))) (name \(q(net.name)))")
            for node in nodes { out.append("      " + node) }
            out.append("    )")
        }
        out.append("  )")
        out.append(")")
        return out.joined(separator: "\n") + "\n"
    }

    static func kicadPinType(_ type: PinType) -> String {
        switch type {
        case .passive: return "passive"
        case .input: return "input"
        case .output: return "output"
        case .bidirectional: return "bidirectional"
        case .power: return "power_in"
        case .openCollector: return "open_collector"
        case .noConnect: return "no_connect"
        }
    }

    /// KiCad "Library:Footprint" for the footprint names the starter library
    /// uses. A name that already has a library ("Lib:Name") is kept, and an
    /// unknown one is passed on as it is, to be assigned in KiCad.
    static func kicadFootprint(_ footprint: String, prefix: String) -> String {
        let name = footprint.trimmingCharacters(in: .whitespaces)
        if name.isEmpty || name.contains(":") { return name }
        let metric = ["0201": "0603", "0402": "1005", "0603": "1608", "0805": "2012",
                      "1206": "3216", "1210": "3225", "2512": "6332"]
        if let m = metric[name] {
            switch prefix.uppercased() {
            case "R": return "Resistor_SMD:R_\(name)_\(m)Metric"
            case "C": return "Capacitor_SMD:C_\(name)_\(m)Metric"
            case "L", "FB": return "Inductor_SMD:L_\(name)_\(m)Metric"
            case "F": return "Fuse:Fuse_\(name)_\(m)Metric"
            case "D": return "LED_SMD:LED_\(name)_\(m)Metric"
            default: return name
            }
        }
        switch name {
        case "SOD-123", "SOD-323", "SOD-523": return "Diode_SMD:D_\(name)"
        case "SOT-23", "SOT-23-5", "SOT-23-6", "SOT-223", "SOT-89": return "Package_TO_SOT_SMD:\(name)"
        default: break
        }
        if name.hasPrefix("PinHeader_"), name.contains("_P2.54mm") {
            return "Connector_PinHeader_2.54mm:\(name)_Vertical"
        }
        if name.hasPrefix("PinHeader_"), name.contains("_P1.27mm") {
            return "Connector_PinHeader_1.27mm:\(name)_Vertical"
        }
        if name.hasPrefix("JST_PH_") { return "Connector_JST:\(name)_Vertical" }
        return name
    }
}
