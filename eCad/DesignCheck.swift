//
//  DesignCheck.swift
//  eCad
//
//  Design ▸ Check Design: an electrical rules check. It lists pins left
//  unconnected, nets with one pin, outputs fighting, power pins with no
//  supply, duplicate or missing reference numbers, and loose wire ends and
//  net labels. Pins marked Not Connected (✕) are left alone.
//

import AppKit

struct DesignIssue {
    enum Severity { case error, warning }

    var severity: Severity
    var message: String
    var page: Int
    /// Where to look on that page.
    var point: CGPoint
    var part: UUID?
}

enum DesignCheck {
    static func run(_ drawing: Drawing) -> [DesignIssue] {
        let netlist = Netlist(drawing: drawing)
        var issues: [DesignIssue] = []

        struct PinSite {
            var page: Int
            var item: Primitive
            var part: Part
        }
        var pins: [ItemRef: PinSite] = [:]
        var labelStyle: [ItemRef: NetStyle] = [:]
        for (p, page) in drawing.pages.enumerated() {
            for part in page.parts {
                for (i, item) in part.items.enumerated() {
                    let ref = ItemRef(part: part.id, item: i)
                    if item.kind == .pin { pins[ref] = PinSite(page: p, item: item, part: part) }
                    if item.kind == .netLabel { labelStyle[ref] = item.netStyle ?? .label }
                }
            }
        }
        func name(_ ref: ItemRef) -> String { Netlist.pinName(ref, in: drawing) }

        // Pins: unconnected, alone on their net, or wired despite ✕.
        for (ref, site) in pins {
            let pin = site.item
            let markedOpen = pin.noConnect == true
            let exempt = markedOpen || pin.pinType == .noConnect
            func add(_ severity: DesignIssue.Severity, _ message: String) {
                issues.append(DesignIssue(severity: severity, message: message, page: site.page,
                                          point: pin.points[0], part: site.part.id))
            }
            if let n = netlist.netOf[ref] {
                let net = netlist.nets[n]
                if markedOpen {
                    add(.warning, "\(name(ref)) is marked not connected but is wired to \(net.name)")
                } else if net.pins.count == 1 && !exempt {
                    add(.warning, "\(name(ref)) is the only pin on net \(net.name)")
                }
            } else if !exempt {
                add(.warning, "\(name(ref)) is not connected")
            }
        }

        // Nets: outputs fighting, power pins with nothing supplying them.
        let supplyStyles: Set<NetStyle> = [.powerBar, .powerArrow, .ground, .signalGround, .chassis]
        for net in netlist.nets {
            let types = net.pins.map { (ref: $0, type: pins[$0]?.item.pinType ?? .passive) }
            guard let first = net.pins.first, let site = pins[first] else { continue }
            let outputs = types.filter { $0.type == .output }
            if outputs.count > 1 {
                let names = outputs.map { name($0.ref) }.sorted().joined(separator: ", ")
                issues.append(DesignIssue(severity: .error, message: "Net \(net.name) is driven by \(outputs.count) outputs: \(names)",
                                          page: site.page, point: site.item.points[0], part: site.part.id))
            }
            let power = types.filter { $0.type == .power }
            let supplied = !outputs.isEmpty || net.labels.contains { supplyStyles.contains(labelStyle[$0] ?? .label) }
            if let p = power.first, !supplied, let at = pins[p.ref] {
                issues.append(DesignIssue(severity: .warning,
                                          message: "Net \(net.name) has power pins but no power or ground symbol (\(name(p.ref)))",
                                          page: at.page, point: at.item.points[0], part: at.part.id))
            }
        }

        // References: missing or used twice.
        var byReference: [String: [(page: Int, part: Part)]] = [:]
        for (p, page) in drawing.pages.enumerated() {
            for part in page.parts {
                guard let info = part.info else { continue }
                if info.index == nil {
                    issues.append(DesignIssue(severity: .warning,
                                              message: "\(info.reference) has no number: use Design ▸ Annotate Parts",
                                              page: p, point: part.referencePoint, part: part.id))
                } else {
                    byReference[info.reference.uppercased(), default: []].append((p, part))
                }
            }
        }
        for (reference, uses) in byReference where uses.count > 1 {
            for use in uses {
                issues.append(DesignIssue(severity: .error, message: "\(reference) is used \(uses.count) times",
                                          page: use.page, point: use.part.referencePoint, part: use.part.id))
            }
        }

        // Loose ends: wire ends and net labels touching nothing.
        for (p, page) in drawing.pages.enumerated() {
            var points: [CGPoint] = []
            var wires: [(id: UUID, path: [CGPoint])] = []
            for part in page.parts {
                for item in part.items {
                    switch item.kind {
                    case .pin, .netLabel: points.append(item.points[0])
                    case .wire where item.points.count >= 2: wires.append((part.id, item.points))
                    default: break
                    }
                }
            }
            func touches(_ q: CGPoint, besides wire: UUID?) -> Bool {
                points.contains { $0.distance(to: q) < Netlist.tolerance }
                    || wires.contains { $0.id != wire && Netlist.isOn(q, $0.path) }
            }
            for wire in wires {
                for end in [wire.path[0], wire.path[wire.path.count - 1]] where !touches(end, besides: wire.id) {
                    issues.append(DesignIssue(severity: .warning, message: "A wire end is not connected to anything",
                                              page: p, point: end, part: wire.id))
                }
            }
            for part in page.parts {
                for item in part.items where item.kind == .netLabel {
                    let q = item.points[0]
                    let onSomething = wires.contains { Netlist.isOn(q, $0.path) }
                        || points.filter { $0.distance(to: q) < Netlist.tolerance }.count > 1
                    if !onSomething {
                        issues.append(DesignIssue(severity: .warning, message: "Net label \(item.text) is not attached to a wire or pin",
                                                  page: p, point: q, part: part.id))
                    }
                }
            }
        }

        // The PCB: spacing, unrouted connections, parts and tracks off the board.
        if let b = drawing.boardPageIndex, let board = drawing.pages[b].board {
            let copper = BoardCopper(drawing: drawing)
            for problem in copper.problems(board: board, netName: { netlist.nets.indices.contains($0) ? netlist.nets[$0].name : "?" }) {
                let onSheet = board.origin + CGPoint(x: problem.at.x * board.scale, y: problem.at.y * board.scale)
                issues.append(DesignIssue(severity: problem.error ? .error : .warning, message: "PCB: " + problem.message,
                                          page: b, point: onSheet, part: nil))
            }
        }

        return issues.sorted {
            if $0.severity != $1.severity { return $0.severity == .error }
            if $0.page != $1.page { return $0.page < $1.page }
            return $0.message.localizedStandardCompare($1.message) == .orderedAscending
        }
    }
}

/// A small floating panel listing the check's findings; click one to go to it.
final class CheckPanelController: NSWindowController, NSWindowDelegate, NSTableViewDataSource, NSTableViewDelegate {
    var onSelect: ((DesignIssue) -> Void)?
    var onClose: (() -> Void)?

    private var issues: [DesignIssue] = []
    private let table = NSTableView()
    private let summary = NSTextField(labelWithString: "")

    init() {
        let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 440, height: 300),
                            styleMask: [.titled, .closable, .resizable, .utilityWindow],
                            backing: .buffered, defer: true)
        panel.title = "Check Design"
        panel.isFloatingPanel = true
        panel.becomesKeyOnlyIfNeeded = true
        panel.minSize = NSSize(width: 300, height: 160)
        super.init(window: panel)
        panel.delegate = self

        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("issue"))
        column.resizingMask = .autoresizingMask
        table.addTableColumn(column)
        table.headerView = nil
        table.rowHeight = 22
        table.style = .inset
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.action = #selector(rowClicked(_:))

        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.translatesAutoresizingMaskIntoConstraints = false
        summary.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        summary.translatesAutoresizingMaskIntoConstraints = false

        let content = NSView()
        content.addSubview(summary)
        content.addSubview(scroll)
        NSLayoutConstraint.activate([
            summary.topAnchor.constraint(equalTo: content.topAnchor, constant: 10),
            summary.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 12),
            summary.trailingAnchor.constraint(lessThanOrEqualTo: content.trailingAnchor, constant: -12),
            scroll.topAnchor.constraint(equalTo: summary.bottomAnchor, constant: 8),
            scroll.leadingAnchor.constraint(equalTo: content.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: content.bottomAnchor),
        ])
        panel.contentView = content
    }

    required init?(coder: NSCoder) {
        fatalError("CheckPanelController is created in code")
    }

    var isShowing: Bool { window?.isVisible ?? false }

    func show(_ issues: [DesignIssue]) {
        self.issues = issues
        let errors = issues.filter { $0.severity == .error }.count
        let warnings = issues.count - errors
        func count(_ n: Int, _ word: String) -> String { "\(n) \(word)\(n == 1 ? "" : "s")" }
        summary.stringValue = issues.isEmpty ? "No problems found"
            : [errors > 0 ? count(errors, "error") : nil, warnings > 0 ? count(warnings, "warning") : nil]
                .compactMap { $0 }.joined(separator: ", ") + " — click one to show it"
        table.reloadData()
    }

    func windowWillClose(_ notification: Notification) { onClose?() }

    @objc private func rowClicked(_ sender: Any?) {
        guard issues.indices.contains(table.clickedRow) else { return }
        onSelect?(issues[table.clickedRow])
    }

    func numberOfRows(in tableView: NSTableView) -> Int { issues.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let id = NSUserInterfaceItemIdentifier("issueCell")
        let cell = (tableView.makeView(withIdentifier: id, owner: self) as? NSTableCellView) ?? {
            let cell = NSTableCellView()
            cell.identifier = id
            let image = NSImageView()
            let text = NSTextField(labelWithString: "")
            text.lineBreakMode = .byTruncatingTail
            for view in [image, text] as [NSView] {
                view.translatesAutoresizingMaskIntoConstraints = false
                cell.addSubview(view)
            }
            NSLayoutConstraint.activate([
                image.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: 2),
                image.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
                image.widthAnchor.constraint(equalToConstant: 16),
                text.leadingAnchor.constraint(equalTo: image.trailingAnchor, constant: 6),
                text.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: -2),
                text.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
            ])
            cell.imageView = image
            cell.textField = text
            return cell
        }()
        let issue = issues[row]
        let isError = issue.severity == .error
        cell.imageView?.image = NSImage(systemSymbolName: isError ? "xmark.octagon.fill" : "exclamationmark.triangle.fill",
                                        accessibilityDescription: isError ? "Error" : "Warning")
        cell.imageView?.contentTintColor = isError ? .systemRed : .systemOrange
        cell.textField?.stringValue = issue.message
        cell.textField?.toolTip = issue.message
        return cell
    }
}
