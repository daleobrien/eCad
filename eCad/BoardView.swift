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
    /// Double-click on a footprint, track or via asks for the details panel.
    var onRequestInfo: (() -> Void)?
    /// The routing layer changed (L, the toolbar or the menu).
    var onLayerChange: ((CopperLayer) -> Void)?

    // What is selected, for the details panel.
    var selectedPlacements: [BoardPlacement] { (board?.placements ?? []).filter { selection.contains($0.id) } }
    var selectedTracks: [Track] { (board?.tracks ?? []).filter { selection.contains($0.id) } }
    var selectedVias: [Via] { (board?.vias ?? []).filter { selection.contains($0.id) } }

    /// The PCB itself is selected (its settings show in the details panel).
    private(set) var isBoardSelected = false {
        didSet {
            if isBoardSelected { isAreaSelected = false }
            if isBoardSelected != oldValue { onSelectionChange?(); needsDisplay = true }
        }
    }

    /// The board area (the panel around the PCB) is selected. Its size and the
    /// scale the PCB is drawn at show in the details panel.
    private(set) var isAreaSelected = false {
        didSet {
            if isAreaSelected { isBoardSelected = false }
            if isAreaSelected != oldValue { onSelectionChange?(); needsDisplay = true }
        }
    }

    func selectBoard() {
        selection = []
        isAreaSelected = false
        isBoardSelected = true
    }

    func selectArea() {
        selection = []
        isBoardSelected = false
        isAreaSelected = true
    }

    private(set) var selection = Set<UUID>() {
        didSet {
            if !selection.isEmpty { isBoardSelected = false; isAreaSelected = false }
            if selection != oldValue { onSelectionChange?(); needsDisplay = true }
        }
    }
    private var hover: UUID?

    private var hoverCorner: Int?

    private enum Drag {
        case idle
        /// Dragging a corner of the board outline.
        case corner(Int)
        case moving(origin: CGPoint, reference: CGPoint, applied: CGPoint)
        case band(origin: CGPoint, current: CGPoint)
        /// Dragging the board area on the sheet: the pointer when the drag
        /// began (window points) and the area's origin then (sheet mm).
        case areaMove(windowOrigin: CGPoint, start: CGPoint)
    }
    private var drag = Drag.idle
    private var snapshot: Drawing?

    static let copper = NSColor(srgbRed: 0.80, green: 0.45, blue: 0.20, alpha: 1)
    static let ratsnest = NSColor(srgbRed: 0.0, green: 0.45, blue: 1.0, alpha: 0.8)

    /// The area the board sits in on the sheet: a cool canvas, distinct from
    /// the white sheet and the board drawn on it.
    static let areaFill = NSColor(srgbRed: 0.94, green: 0.955, blue: 0.98, alpha: 1)
    static let areaBorder = NSColor(srgbRed: 0.55, green: 0.65, blue: 0.78, alpha: 1)
    /// The board itself: a pale solder-mask green.
    static let boardFill = NSColor(srgbRed: 0.90, green: 0.95, blue: 0.86, alpha: 1)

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

    // Working in the PCB changes the toolbar and the faint layers.
    override func becomeFirstResponder() -> Bool {
        focusChanged()
        return super.becomeFirstResponder()
    }

    override func resignFirstResponder() -> Bool {
        focusChanged()
        return super.resignFirstResponder()
    }

    /// After the window has settled on its new first responder.
    private func focusChanged() {
        DispatchQueue.main.async { [weak self] in
            self?.onSelectionChange?()
            self?.needsDisplay = true
        }
    }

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

    func clearSelection() {
        selection = []
        isBoardSelected = false
        isAreaSelected = false
    }

    /// Size and place the box on the sheet; inside it, units are board mm.
    func layoutInSheet() {
        guard let board else { return }
        let content = board.content
        if frame != board.frame || bounds != content {
            frame = board.frame
            bounds = content
        }
        selection.formIntersection(Set(board.placements.map(\.id) + board.tracks.map(\.id) + board.vias.map(\.id)))
        if !board.layers.contains(routeLayer) { routeLayer = .top }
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

    // MARK: - Drawing

    override func draw(_ dirtyRect: NSRect) {
        (isPrinting ? NSColor.white : Self.areaFill).setFill()
        bounds.intersection(dirtyRect).fill()
        guard let board else { return }
        let px = onePixel
        if !isPrinting { drawGrid(in: dirtyRect) }

        // The board area on the sheet, and the PCB in it: selecting the area
        // outlines the panel, selecting the PCB outlines the board.
        let pcbSelected = isBoardSelected && !isPrinting
        let areaSelected = isAreaSelected && !isPrinting
        let box = NSBezierPath(rect: bounds.insetBy(dx: px / 2, dy: px / 2))
        if areaSelected {
            box.lineWidth = max(0.4, 2 * px)
            SheetView.selectionColor.setStroke()
        } else {
            box.lineWidth = px
            if !isPrinting { box.setLineDash([4 * px, 3 * px], count: 2, phase: 0) }
            Self.areaBorder.setStroke()
        }
        box.stroke()
        let outline = board.outlinePath
        Self.boardFill.setFill()
        outline.fill()
        outline.lineWidth = pcbSelected ? max(0.4, 2 * px) : max(0.2, px)
        outline.lineJoinStyle = .round
        (pcbSelected ? SheetView.selectionColor : NSColor.black).setStroke()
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

        let copper = document.map { BoardCopper(drawing: $0.drawing) }
        // Bottom of the stack first, so the top layer is drawn on top.
        for layer in board.layers.reversed() where layer != .top {
            if let copper { for zone in board.zones where zone.layer == layer { drawZone(zone, board: board, copper: copper) } }
            drawTracks(layer, board: board, px: px)
        }
        if let copper {
            for zone in board.zones where zone.layer == .top { drawZone(zone, board: board, copper: copper) }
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
            if placement.isBottom { t.scaleX(by: -1, yBy: 1) }
            t.concat()
            // Bottom-side parts are drawn mirrored, greyed, with blue pads.
            for item in footprint.silk { item.draw(color: placement.isBottom ? NSColor(white: 0.55, alpha: 1) : .black) }
            for pad in footprint.pads {
                (placement.isBottom && pad.drill == nil ? CopperLayer.bottom.color : Self.copper).setFill()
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

        drawTracks(.top, board: board, px: px)
        drawVias(board: board, px: px)
        if let copper { drawRatsnest(copper, px: px) }
        if !isPrinting {
            drawRoutePreview(board: board, px: px)
            drawViaPreview(px: px)
        }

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

    /// Straight lines for the connections still to route, as few as join each net.
    private func drawRatsnest(_ copper: BoardCopper, px: CGFloat) {
        let path = NSBezierPath()
        for line in copper.unrouted {
            path.move(to: line.0)
            path.line(to: line.1)
        }
        path.lineWidth = max(px, 0.05)
        Self.ratsnest.setStroke()
        path.stroke()
    }

    /// The fill: the board shape in the layer's colour, cut back around
    /// copper of other nets by the clearance.
    private func drawZone(_ zone: Zone, board: Board, copper: BoardCopper) {
        let net = copper.zoneNets[board.zones.firstIndex(of: zone) ?? 0]
        NSGraphicsContext.saveGraphicsState()
        board.outlinePath.addClip()
        zone.layer.color.withAlphaComponent(0.22).setFill()
        board.outlinePath.fill()
        let gap = board.clearance
        let background = Self.boardFill
        background.setFill()
        background.setStroke()
        for pad in copper.pads where pad.layers.contains(zone.layer) && (pad.net == nil || pad.net != net) {
            let shape: NSBezierPath
            if let corners = pad.corners {
                shape = NSBezierPath()
                shape.move(to: corners[0])
                for c in corners.dropFirst() { shape.line(to: c) }
                shape.close()
            } else {
                shape = NSBezierPath(ovalIn: CGRect(x: pad.center.x - pad.radius, y: pad.center.y - pad.radius,
                                                    width: 2 * pad.radius, height: 2 * pad.radius))
            }
            shape.fill()
            shape.lineWidth = 2 * gap
            shape.lineJoinStyle = .round
            shape.stroke()
        }
        for (t, track) in copper.tracks.enumerated() where track.layer == zone.layer && (net == nil || copper.net(ofTrack: t) != net) {
            let path = track.path
            path.lineWidth = track.width + 2 * gap
            path.stroke()
        }
        for (v, via) in copper.vias.enumerated() where net == nil || copper.net(ofVia: v) != net {
            let r = via.diameter / 2 + gap
            NSBezierPath(ovalIn: CGRect(x: via.at.x - r, y: via.at.y - r, width: 2 * r, height: 2 * r)).fill()
        }
        NSGraphicsContext.restoreGraphicsState()
    }

    private func drawTracks(_ layer: CopperLayer, board: Board, px: CGFloat) {
        for track in board.tracks where track.layer == layer {
            if !isPrinting, selection.contains(track.id) {
                let halo = track.path
                halo.lineWidth = track.width + 6 * px
                SheetView.selectionColor.withAlphaComponent(0.4).setStroke()
                halo.stroke()
            }
            // While working in the PCB, the other layer is shown faintly.
            let faint = !isPrinting && window?.firstResponder === self && layer != routeLayer
            layer.color.withAlphaComponent(faint ? 0.3 : layer.color.alphaComponent).setStroke()
            track.path.stroke()
        }
    }

    private func drawVias(board: Board, px: CGFloat) {
        for via in board.vias {
            let r = via.diameter / 2
            if !isPrinting, selection.contains(via.id) {
                SheetView.selectionColor.withAlphaComponent(0.4).setFill()
                NSBezierPath(ovalIn: CGRect(x: via.at.x - r - 4 * px, y: via.at.y - r - 4 * px,
                                            width: 2 * (r + 4 * px), height: 2 * (r + 4 * px))).fill()
            }
            NSColor(white: 0.55, alpha: 1).setFill()
            NSBezierPath(ovalIn: CGRect(x: via.at.x - r, y: via.at.y - r, width: 2 * r, height: 2 * r)).fill()
            NSColor.white.setFill()
            let d = via.drill / 2
            NSBezierPath(ovalIn: CGRect(x: via.at.x - d, y: via.at.y - d, width: 2 * d, height: 2 * d)).fill()
        }
    }

    /// The track being drawn, and a note on how routing works.
    private func drawRoutePreview(board: Board, px: CGFloat) {
        guard isRouting else { return }
        if let pending = pendingRoute, let last = pending.last, let cursor = routeCursor {
            let preview = Track(layer: routeLayer, width: board.trackWidth, points: pending + Self.route45(from: last, to: cursor))
            routeLayer.color.withAlphaComponent(0.5).setStroke()
            preview.path.stroke()
        }
        if let cursor = routeCursor {
            let cross = NSBezierPath()
            let r = 8 * px
            cross.move(to: CGPoint(x: cursor.x - r, y: cursor.y))
            cross.line(to: CGPoint(x: cursor.x + r, y: cursor.y))
            cross.move(to: CGPoint(x: cursor.x, y: cursor.y - r))
            cross.line(to: CGPoint(x: cursor.x, y: cursor.y + r))
            cross.lineWidth = px
            routeLayer.color.setStroke()
            cross.stroke()
        }
        let note = "Routing on the \(routeLayer.title) layer — click to add corners, Return or a pad to finish, "
            + "L changes layer, V adds a via, Esc stops"
        let attrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 11 * px), .foregroundColor: routeLayer.color]
        (note as NSString).draw(at: CGPoint(x: bounds.minX + 6 * px, y: bounds.maxY - 18 * px), withAttributes: attrs)
    }

    // MARK: - Routing

    private(set) var isRouting = false {
        didSet {
            if !isRouting { pendingRoute = nil }
            if isRouting { isPlacingVias = false }
            needsDisplay = true
        }
    }

    /// Via tool: each click drops a via (snapped like a track corner).
    private(set) var isPlacingVias = false {
        didSet {
            if isPlacingVias { isRouting = false }
            needsDisplay = true
        }
    }

    func togglePlacingVias() { isPlacingVias.toggle() }

    private func drawViaPreview(px: CGFloat) {
        guard isPlacingVias, let at = routeCursor else { return }
        let r = 0.3, d = 0.15
        NSColor(white: 0.55, alpha: 0.5).setFill()
        NSBezierPath(ovalIn: CGRect(x: at.x - r, y: at.y - r, width: 2 * r, height: 2 * r)).fill()
        NSColor.white.setFill()
        NSBezierPath(ovalIn: CGRect(x: at.x - d, y: at.y - d, width: 2 * d, height: 2 * d)).fill()
        let note = "Placing vias — click to drop one, Esc stops"
        let attrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 11 * px), .foregroundColor: NSColor.darkGray]
        (note as NSString).draw(at: CGPoint(x: bounds.minX + 6 * px, y: bounds.maxY - 18 * px), withAttributes: attrs)
    }
    /// The layer new tracks go on.
    var routeLayer = CopperLayer.top {
        didSet {
            if routeLayer != oldValue { onLayerChange?(routeLayer) }
            needsDisplay = true
        }
    }
    private var pendingRoute: [CGPoint]?
    private var routeCursor: CGPoint?

    /// Straight, then 45°: the usual way tracks bend.
    static func route45(from a: CGPoint, to b: CGPoint) -> [CGPoint] {
        let dx = b.x - a.x, dy = b.y - a.y
        let ax = abs(dx), ay = abs(dy)
        if ax < 0.001 || ay < 0.001 || abs(ax - ay) < 0.001 { return [b] }
        let d = min(ax, ay)
        let corner = ax > ay ? CGPoint(x: a.x + (dx > 0 ? 1 : -1) * (ax - d), y: a.y)
            : CGPoint(x: a.x, y: a.y + (dy > 0 ? 1 : -1) * (ay - d))
        return [corner, b]
    }

    /// Pad centres and track corners first, then the grid.
    private func routeSnap(_ p: CGPoint, _ event: NSEvent) -> CGPoint {
        guard let doc = document, let board else { return p }
        let reach = 8 * onePixel
        var best: CGPoint?
        var bestDistance = reach
        let copper = BoardCopper(drawing: doc.drawing)
        for pad in copper.pads where pad.layers.contains(routeLayer) && pad.contains(p) {
            return pad.center
        }
        let corners = board.tracks.filter { $0.layer == routeLayer }.flatMap(\.points) + board.vias.map(\.at)
        for q in corners where q.distance(to: p) < bestDistance {
            best = q
            bestDistance = q.distance(to: p)
        }
        return best ?? p.snapped(to: pitch(event))
    }

    func toggleRouting() {
        isRouting.toggle()
        window?.invalidateCursorRects(for: self)
    }

    private func finishRoute() {
        guard let pending = pendingRoute, let board else { pendingRoute = nil; return }
        pendingRoute = nil
        var track = Track(layer: routeLayer, width: board.trackWidth, points: pending)
        var clean: [CGPoint] = []
        for p in track.points where clean.last.map({ $0.distance(to: p) > 0.001 }) ?? true { clean.append(p) }
        track.points = clean
        guard track.points.count >= 2 else { needsDisplay = true; return }
        perform("Route Track") { $0.tracks.append(track) }
    }

    /// Ends the track here with a via and carries on from it on the other layer.
    private func addVia() {
        guard let pending = pendingRoute, let at = pending.last else {
            routeLayer = routeLayer.other
            needsDisplay = true
            return
        }
        finishRoute()
        perform("Add Via") { board in
            if !board.vias.contains(where: { $0.at.distance(to: at) < 0.01 }) { board.vias.append(Via(at: at)) }
        }
        routeLayer = routeLayer.other
        pendingRoute = [at]
    }

    private func routeMouseDown(_ p: CGPoint, _ event: NSEvent) {
        guard let doc = document else { return }
        let q = routeSnap(p, event)
        guard var pending = pendingRoute, let last = pending.last else {
            pendingRoute = [q]
            needsDisplay = true
            return
        }
        pending += Self.route45(from: last, to: q)
        pendingRoute = pending
        // Ending on a pad (other than where the track began) finishes it.
        let copper = BoardCopper(drawing: doc.drawing)
        let onPad = copper.pads.contains { $0.layers.contains(routeLayer) && $0.contains(q) && !$0.contains(pending[0]) }
        if onPad || event.clickCount == 2 { finishRoute() }
        needsDisplay = true
    }

    func deleteSelectedCopper() {
        let ids = selection
        guard let board, board.tracks.contains(where: { ids.contains($0.id) }) || board.vias.contains(where: { ids.contains($0.id) }) else {
            NSSound.beep()
            return
        }
        perform("Delete Tracks") { board in
            board.tracks.removeAll { ids.contains($0.id) }
            board.vias.removeAll { ids.contains($0.id) }
        }
    }

    /// The track or via under the pointer, top layer first.
    private func copper(at p: CGPoint) -> UUID? {
        guard let board else { return nil }
        let reach = 4 * onePixel
        if let via = board.vias.first(where: { $0.at.distance(to: p) <= $0.diameter / 2 + reach }) { return via.id }
        for layer in board.layers {
            for track in board.tracks.reversed() where track.layer == layer {
                if track.segments.contains(where: { Geometry.distance(from: p, toSegment: $0.0, $0.1) <= track.width / 2 + reach }) {
                    return track.id
                }
            }
        }
        return nil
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
        if isRouting || isPlacingVias {
            routeCursor = routeSnap(p, event)
            NSCursor.crosshair.set()
            needsDisplay = true
            return
        }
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
        if isRouting {
            routeMouseDown(p, event)
            return
        }
        if isPlacingVias {
            let at = routeSnap(p, event)
            perform("Add Via") { board in
                if !board.vias.contains(where: { $0.at.distance(to: at) < 0.01 }) { board.vias.append(Via(at: at)) }
            }
            return
        }
        snapshot = document?.drawing
        if event.clickCount == 2, let id = placement(at: p)?.id ?? copper(at: p) {
            selection = [id]
            drag = .idle
            onRequestInfo?()
            return
        }
        // Tracks and vias are picked where they aren't over a footprint.
        if placement(at: p) == nil, let id = copper(at: p) {
            if event.modifierFlags.contains(.shift) || event.modifierFlags.contains(.command) {
                if selection.contains(id) { selection.remove(id) } else { selection.insert(id) }
            } else {
                selection = [id]
            }
            drag = .idle
            return
        }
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
        } else if board?.outlinePath.contains(p) == true {
            // The PCB itself: select it (its settings show) and rubber-band
            // footprints by dragging inside it.
            if !(event.modifierFlags.contains(.shift) || event.modifierFlags.contains(.command)) {
                selectBoard()
                onRequestInfo?()
            }
            drag = .band(origin: p, current: p)
        } else {
            // The board area around the PCB: select it (its size and drawn-at
            // scale show) and drag any blank part of it to move it on the sheet.
            if !(event.modifierFlags.contains(.shift) || event.modifierFlags.contains(.command)) {
                selectArea()
                onRequestInfo?()
            }
            drag = .areaMove(windowOrigin: event.locationInWindow, start: board?.origin ?? .zero)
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
        case let .areaMove(windowOrigin, start):
            // Move the area by the pointer's travel, which is in window points.
            let mag = enclosingScrollView?.magnification ?? 1
            let travel = event.locationInWindow - windowOrigin
            let pitch = event.modifierFlags.contains(.option) ? 1 : gridPitch
            let to = (start + CGPoint(x: travel.x / mag, y: travel.y / mag)).snapped(to: pitch)
            live { $0.origin = to }
            layoutInSheet()
            NSCursor.closedHand.set()
        }
        autoscroll(with: event)
    }

    override func mouseUp(with event: NSEvent) {
        if let doc = document, let old = snapshot, doc.drawing != old {
            switch drag {
            case .moving: doc.registerUndo(restoring: old, actionName: "Move Footprints")
            case .corner: doc.registerUndo(restoring: old, actionName: "Reshape Board")
            case .areaMove: doc.registerUndo(restoring: old, actionName: "Move Board Area")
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
        let plain = event.modifierFlags.intersection([.command, .control, .option]).isEmpty
        switch Int(scalar.value) {
        case 0x77 where plain:
            toggleRouting()
        case 0x6c where plain:
            // L steps through the board's layers.
            let layers = board?.layers ?? [.top, .bottom]
            let i = layers.firstIndex(of: routeLayer) ?? 0
            routeLayer = layers[(i + 1) % layers.count]
            needsDisplay = true
        case 0x76 where plain && isRouting:
            addVia()
        case 0x0d, 0x03:
            if isRouting { finishRoute() }
        case 0x7f, NSDeleteFunctionKey:
            if isRouting, var pending = pendingRoute {
                pending.removeLast()
                pendingRoute = pending.isEmpty ? nil : pending
                needsDisplay = true
            } else {
                deleteSelectedCopper()
            }
        case 0x72 where plain:
            rotateSelection()
        case 0x1b:
            if isPlacingVias {
                isPlacingVias = false
            } else if isRouting {
                if pendingRoute != nil { pendingRoute = nil; needsDisplay = true } else { isRouting = false }
            } else {
                selection = []
            }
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
