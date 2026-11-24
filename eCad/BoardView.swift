//
//  BoardView.swift
//  eCad
//
//  The PCB box on a schematic sheet: a subview whose bounds are in board
//  millimetres, so it is drawn at the board's own scale. Footprints sit on a
//  fine grid with ratsnest lines joining the pads of each net. Drag
//  footprints to place them (0.5 mm steps, ⌥ for 0.1 mm), R or ⌘R turns them.
//

import AppKit


final class BoardView: NSView {
    weak var document: Document?
    let pageIndex: Int
    var isPrinting = false {
        didSet { needsDisplay = true }
    }
    var onSelectionChange: (() -> Void)?
    /// Clicking in the PCB asks the sheet to drop its own selection.
    var onActivate: (() -> Void)?

    private(set) var selection = Set<UUID>() {
        didSet { if selection != oldValue { onSelectionChange?(); needsDisplay = true } }
    }
    private var hover: UUID?

    private var hoverCorner: Int?

    private enum Drag {
        case idle
        /// Dragging a corner of the board outline.
        case corner(Int)
        case moving(origin: CGPoint, reference: CGPoint, applied: CGPoint)
        case band(origin: CGPoint, current: CGPoint)
    }
    private var drag = Drag.idle
    private var snapshot: Drawing?

    static let copper = NSColor(srgbRed: 0.80, green: 0.45, blue: 0.20, alpha: 1)
    static let ratsnest = NSColor(srgbRed: 0.0, green: 0.45, blue: 1.0, alpha: 0.8)

    init(document: Document, pageIndex: Int) {
        self.document = document
        self.pageIndex = pageIndex
        super.init(frame: .zero)
        // Since macOS 14 a view isn't clipped by default and can be asked to
        // draw outside its bounds; without this the white fill below would
        // paint over the schematic around the box.
        clipsToBounds = true
        layoutInSheet()
    }

    required init?(coder: NSCoder) {
        fatalError("BoardView is created in code")
    }

    override var acceptsFirstResponder: Bool { true }

    private var board: Board? {
        guard let doc = document, doc.drawing.pages.indices.contains(pageIndex) else { return nil }
        return doc.drawing.pages[pageIndex].board
    }

    /// One screen point, in board millimetres (allowing for zoom and scale).
    private var onePixel: CGFloat {
        if isPrinting { return 0.05 }
        let scale = bounds.width > 0 ? frame.width / bounds.width : 1
        return 1 / ((enclosingScrollView?.magnification ?? 1) * scale)
    }

    var hasSelection: Bool { !selection.isEmpty }

    func clearSelection() { selection = [] }

    /// Size and place the box on the sheet; inside it, units are board mm.
    func layoutInSheet() {
        guard let board else { return }
        let content = board.content
        if frame != board.frame || bounds != content {
            frame = board.frame
            bounds = content
        }
        selection.formIntersection(Set(board.placements.map(\.id)))
        needsDisplay = true
    }

    // MARK: - Geometry

    /// The schematic part behind each placement, by part id.
    private var partsByID: [UUID: Part] {
        var map: [UUID: Part] = [:]
        for part in document?.drawing.boardParts ?? [] { map[part.id] = part }
        return map
    }

    private func bounds(of placement: BoardPlacement) -> CGRect {
        guard let footprint = FootprintLibrary.footprint(named: placement.footprint) else {
            return CGRect(x: placement.offset.x - 1, y: placement.offset.y - 1, width: 2, height: 2)
        }
        let b = footprint.bounds
        let corners = [CGPoint(x: b.minX, y: b.minY), CGPoint(x: b.minX, y: b.maxY),
                       CGPoint(x: b.maxX, y: b.maxY), CGPoint(x: b.maxX, y: b.minY)].map(placement.world)
        return corners.dropFirst().reduce(CGRect(origin: corners[0], size: .zero)) { $0.union(CGRect(origin: $1, size: .zero)) }
    }

    private func placement(at p: CGPoint) -> BoardPlacement? {
        let tolerance = 4 * onePixel
        return board?.placements.reversed().first { bounds(of: $0).insetBy(dx: -tolerance, dy: -tolerance).contains(p) }
    }

    /// Pads of every placement with the net each one is on.
    private func padNets() -> [(net: Int, point: CGPoint)] {
        guard let doc = document, let board else { return [] }
        let netlist = Netlist(drawing: doc.drawing)
        var netOfPin: [UUID: [Int: Int]] = [:]
        for part in doc.drawing.boardParts {
            for (i, item) in part.items.enumerated() where item.kind == .pin {
                if let net = netlist.netOf[ItemRef(part: part.id, item: i)] { netOfPin[part.id, default: [:]][item.number] = net }
            }
        }
        var result: [(Int, CGPoint)] = []
        for placement in board.placements {
            guard let footprint = FootprintLibrary.footprint(named: placement.footprint),
                  let nets = netOfPin[placement.part] else { continue }
            for pad in footprint.pads {
                if let net = nets[pad.number] { result.append((net, placement.world(pad.center))) }
            }
        }
        return result
    }

    // MARK: - Drawing

    override func draw(_ dirtyRect: NSRect) {
        NSColor.white.setFill()
        bounds.intersection(dirtyRect).fill()
        guard let board else { return }
        let px = onePixel
        if !isPrinting { drawGrid(in: dirtyRect) }

        // The PCB's box on the sheet, and the board in it.
        let box = NSBezierPath(rect: bounds.insetBy(dx: px / 2, dy: px / 2))
        box.lineWidth = px
        NSColor(white: 0.7, alpha: 1).setStroke()
        box.stroke()
        let outline = board.outlinePath
        NSColor(white: 0.96, alpha: 1).setFill()
        outline.fill()
        outline.lineWidth = max(0.2, px)
        outline.lineJoinStyle = .round
        NSColor.black.setStroke()
        outline.stroke()
        if !isPrinting {
            // Corner handles: drag to reshape, double-click to remove.
            let r = 3 * px
            for (i, p) in board.outline.enumerated() {
                let handle = NSBezierPath(rect: CGRect(x: p.x - r, y: p.y - r, width: 2 * r, height: 2 * r))
                (hoverCorner == i ? SheetView.selectionColor : NSColor.white).setFill()
                handle.fill()
                handle.lineWidth = px
                SheetView.selectionColor.setStroke()
                handle.stroke()
            }
        }

        let parts = partsByID
        for placement in board.placements {
            guard let footprint = FootprintLibrary.footprint(named: placement.footprint) else { continue }
            let selected = selection.contains(placement.id)
            if !isPrinting, selected || hover == placement.id {
                let halo = NSBezierPath(rect: bounds(of: placement).insetBy(dx: -0.5, dy: -0.5))
                SheetView.selectionColor.withAlphaComponent(selected ? 0.25 : 0.12).setFill()
                halo.fill()
            }
            NSGraphicsContext.saveGraphicsState()
            let t = NSAffineTransform()
            t.translateX(by: placement.offset.x, yBy: placement.offset.y)
            t.rotate(byRadians: placement.rotation)
            t.concat()
            for item in footprint.silk { item.draw(color: .black) }
            for pad in footprint.pads {
                Self.copper.setFill()
                pad.path.fill()
                if let drill = pad.drill {
                    NSColor.white.setFill()
                    NSBezierPath(ovalIn: CGRect(x: pad.center.x - drill / 2, y: pad.center.y - drill / 2,
                                                width: drill, height: drill)).fill()
                }
            }
            NSGraphicsContext.restoreGraphicsState()

            // Reference in the middle, always upright.
            let reference = parts[placement.part]?.info?.reference ?? "?"
            let b = bounds(of: placement)
            let size = max(0.8, min(1.5, min(b.width, b.height) * 0.45))
            let attrs: [NSAttributedString.Key: Any] = [.font: NSFont.boldSystemFont(ofSize: size), .foregroundColor: NSColor.black]
            let s = (reference as NSString).size(withAttributes: attrs)
            (reference as NSString).draw(at: CGPoint(x: b.midX - s.width / 2, y: b.midY - s.height / 2), withAttributes: attrs)
        }

        drawRatsnest(px: px)

        if case let .band(origin, current) = drag {
            let band = NSBezierPath(rect: CGRect(corner: origin, corner: current))
            SheetView.selectionColor.withAlphaComponent(0.08).setFill()
            band.fill()
            band.lineWidth = px
            band.setLineDash([4 * px, 4 * px], count: 2, phase: 0)
            SheetView.selectionColor.withAlphaComponent(0.7).setStroke()
            band.stroke()
        }
    }

    /// For each net, the shortest set of straight lines joining its pads.
    private func drawRatsnest(px: CGFloat) {
        let pads = padNets()
        let byNet = Dictionary(grouping: pads, by: \.net)
        let path = NSBezierPath()
        for (_, members) in byNet where members.count > 1 {
            let points = members.map(\.point)
            var inTree = [true] + Array(repeating: false, count: points.count - 1)
            var best = points.map { $0.distance(to: points[0]) }
            var from = Array(repeating: 0, count: points.count)
            for _ in 1..<points.count {
                guard let next = points.indices.filter({ !inTree[$0] }).min(by: { best[$0] < best[$1] }) else { break }
                inTree[next] = true
                if best[next] > 0.01 {
                    path.move(to: points[from[next]])
                    path.line(to: points[next])
                }
                for j in points.indices where !inTree[j] {
                    let d = points[j].distance(to: points[next])
                    if d < best[j] { best[j] = d; from[j] = next }
                }
            }
        }
        path.lineWidth = max(px, 0.05)
        Self.ratsnest.setStroke()
        path.stroke()
    }

    /// Dots every millimetre when zoomed in, and every 5 mm.
    private func drawGrid(in rect: NSRect) {
        let area = rect.intersection(bounds)
        guard !area.isEmpty else { return }
        let mag = 1 / onePixel
        let dot = 1.5 / mag
        func dots(pitch: CGFloat, color: NSColor) {
            guard pitch * mag >= 8 else { return }
            let i0 = Int((area.minX / pitch).rounded(.up)), i1 = Int((area.maxX / pitch).rounded(.down))
            let j0 = Int((area.minY / pitch).rounded(.up)), j1 = Int((area.maxY / pitch).rounded(.down))
            guard i1 >= i0, j1 >= j0, (i1 - i0 + 1) * (j1 - j0 + 1) < 250_000 else { return }
            let path = NSBezierPath()
            for j in j0...j1 {
                for i in i0...i1 {
                    path.appendRect(NSRect(x: CGFloat(i) * pitch - dot / 2, y: CGFloat(j) * pitch - dot / 2, width: dot, height: dot))
                }
            }
            color.setFill()
            path.fill()
        }
        dots(pitch: 1, color: SheetView.minorDotColor)
        dots(pitch: 5, color: SheetView.majorDotColor)
    }

    // MARK: - Editing

    private func live(_ body: (inout Board) -> Void) {
        guard let doc = document, doc.drawing.pages.indices.contains(pageIndex),
              var board = doc.drawing.pages[pageIndex].board else { return }
        body(&board)
        doc.drawing.pages[pageIndex].board = board
        needsDisplay = true
    }

    private func perform(_ name: String, _ body: (inout Board) -> Void) {
        guard let doc = document else { return }
        let index = pageIndex
        doc.perform(name) { drawing in
            guard drawing.pages.indices.contains(index), var board = drawing.pages[index].board else { return }
            body(&board)
            drawing.pages[index].board = board
        }
        needsDisplay = true
    }

    /// Turn each selected footprint 90° anticlockwise about its own origin.
    func rotateSelection(by angle: CGFloat = .pi / 2) {
        let ids = selection
        guard !ids.isEmpty else { return }
        perform("Rotate") { board in
            for i in board.placements.indices where ids.contains(board.placements[i].id) {
                board.placements[i].rotation = (board.placements[i].rotation + angle).truncatingRemainder(dividingBy: 2 * .pi)
            }
        }
    }

    func selectAllPlacements() { selection = Set(board?.placements.map(\.id) ?? []) }

    // MARK: - Mouse and keys

    private func pitch(_ event: NSEvent) -> CGFloat { event.modifierFlags.contains(.option) ? 0.1 : 0.5 }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        for area in trackingAreas { removeTrackingArea(area) }
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
                                       owner: self, userInfo: nil))
    }

    override func mouseMoved(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        let hot = corner(at: p)
        let id = hot == nil ? placement(at: p)?.id : nil
        if id != hover || hot != hoverCorner {
            hover = id
            hoverCorner = hot
            needsDisplay = true
        }
        if hot != nil || (edge(at: p) != nil && id == nil) {
            NSCursor.crosshair.set()
        } else {
            (id == nil ? NSCursor.arrow : NSCursor.openHand).set()
        }
    }

    // MARK: - Outline

    private func corner(at p: CGPoint) -> Int? {
        guard let outline = board?.outline else { return nil }
        let reach = 6 * onePixel
        return outline.indices.min { outline[$0].distance(to: p) < outline[$1].distance(to: p) }
            .flatMap { outline[$0].distance(to: p) <= reach ? $0 : nil }
    }

    /// The outline edge near `p`: the index of the corner it starts at.
    private func edge(at p: CGPoint) -> Int? {
        guard let outline = board?.outline, outline.count > 1 else { return nil }
        let reach = 4 * onePixel
        return outline.indices.first {
            Geometry.distance(from: p, toSegment: outline[$0], outline[($0 + 1) % outline.count]) <= reach
        }
    }

    override func mouseExited(with event: NSEvent) {
        if hover != nil { hover = nil; needsDisplay = true }
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        onActivate?()
        let p = convert(event.locationInWindow, from: nil)
        snapshot = document?.drawing
        if let i = corner(at: p) {
            if event.clickCount == 2, (board?.outline.count ?? 0) > 3 {
                perform("Remove Board Corner") { $0.outline.remove(at: i) }
                return
            }
            selection = []
            drag = .corner(i)
            return
        }
        if placement(at: p) == nil, let e = edge(at: p) {
            // Dragging an edge adds a corner there.
            let q = p.snapped(to: pitch(event))
            live { $0.outline.insert(q, at: e + 1) }
            selection = []
            drag = .corner(e + 1)
            return
        }
        if let hit = placement(at: p) {
            if event.modifierFlags.contains(.shift) || event.modifierFlags.contains(.command) {
                if selection.contains(hit.id) { selection.remove(hit.id) } else { selection.insert(hit.id) }
            } else if !selection.contains(hit.id) {
                selection = [hit.id]
            }
            if selection.contains(hit.id) {
                drag = .moving(origin: p, reference: hit.offset, applied: .zero)
            }
        } else {
            if !(event.modifierFlags.contains(.shift) || event.modifierFlags.contains(.command)) { selection = [] }
            drag = .band(origin: p, current: p)
        }
        needsDisplay = true
    }

    override func mouseDragged(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        switch drag {
        case .idle:
            return
        case .corner(let i):
            let q = p.snapped(to: pitch(event))
            live { board in
                if board.outline.indices.contains(i) { board.outline[i] = q }
            }
            layoutInSheet()
        case let .moving(origin, reference, applied):
            let target = (reference + (p - origin)).snapped(to: pitch(event))
            let delta = target - (reference + applied)
            if delta != .zero {
                let ids = selection
                live { board in
                    for i in board.placements.indices where ids.contains(board.placements[i].id) {
                        board.placements[i].offset += delta
                    }
                }
            }
            drag = .moving(origin: origin, reference: reference, applied: applied + delta)
            layoutInSheet()
            NSCursor.closedHand.set()
        case .band(let origin, _):
            drag = .band(origin: origin, current: p)
            let band = CGRect(corner: origin, corner: p)
            selection = Set((board?.placements ?? []).filter { band.contains(bounds(of: $0)) }.map(\.id))
            needsDisplay = true
        }
        autoscroll(with: event)
    }

    override func mouseUp(with event: NSEvent) {
        if let doc = document, let old = snapshot, doc.drawing != old {
            switch drag {
            case .moving: doc.registerUndo(restoring: old, actionName: "Move Footprints")
            case .corner: doc.registerUndo(restoring: old, actionName: "Reshape Board")
            default: break
            }
            doc.onChange?()
        }
        drag = .idle
        snapshot = nil
        needsDisplay = true
    }

    override func keyDown(with event: NSEvent) {
        guard let scalar = event.charactersIgnoringModifiers?.unicodeScalars.first else {
            super.keyDown(with: event)
            return
        }
        let step: CGFloat = event.modifierFlags.contains(.option) ? 0.1 : 0.5
        func nudge(_ d: CGPoint) {
            let ids = selection
            guard !ids.isEmpty else { return }
            perform("Move Footprints") { board in
                for i in board.placements.indices where ids.contains(board.placements[i].id) { board.placements[i].offset += d }
            }
        }
        switch Int(scalar.value) {
        case 0x72 where event.modifierFlags.intersection([.command, .control, .option]).isEmpty:
            rotateSelection()
        case 0x1b:
            selection = []
        case NSLeftArrowFunctionKey: nudge(CGPoint(x: -step, y: 0))
        case NSRightArrowFunctionKey: nudge(CGPoint(x: step, y: 0))
        case NSUpArrowFunctionKey: nudge(CGPoint(x: 0, y: step))
        case NSDownArrowFunctionKey: nudge(CGPoint(x: 0, y: -step))
        default:
            super.keyDown(with: event)
        }
    }

    override func selectAll(_ sender: Any?) { selectAllPlacements() }
}
