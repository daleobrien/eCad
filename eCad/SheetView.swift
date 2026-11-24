//
//  SheetView.swift
//  eCad
//
//  One page of the drawing (the original OSSheetView). Draws the navy sheet
//  with its alignment dots, the parts, selection and control points, and
//  handles picking, dragging, rubber-band selection and snapping to the grid.
//

import AppKit

final class SheetView: NSView, NSMenuItemValidation {
    weak var document: Document?
    let pageIndex: Int

    /// When printing: white paper, no grid, light ink printed black.
    var isPrinting = false {
        didSet { boardView?.isPrinting = isPrinting }
    }
    /// The PCB box, when the PCB is on this page.
    private(set) var boardView: BoardView?
    /// Double-click on the PCB's title bar asks the window for its size and scale.
    var onRequestBoardSettings: (() -> Void)?
    /// The PCB's routing layer changed.
    var onBoardLayerChange: ((CopperLayer) -> Void)?

    /// Style used for new parts (set from the toolbar).
    var inkColor = RGBA.defaultInk
    var inkWidth: CGFloat = 0.5

    var onSelectionChange: (() -> Void)?
    /// Double-click on a part asks the window to show its details panel.
    var onRequestPartInfo: (() -> Void)?
    /// Double-click on the title block asks the window to edit it.
    var onRequestTitleBlock: (() -> Void)?

    /// The sheet keeps fitting the window as it resizes until the user zooms.
    var fitsToWindow = true

    private(set) var selection = Set<UUID>() {
        didSet {
            if let f = focusedSegment, selection != [f.part] { focusedSegment = nil }
            if selection != oldValue { onSelectionChange?() }
        }
    }

    /// The wire segment last clicked: Delete removes just that segment.
    private var focusedSegment: (part: UUID, index: Int)?

    private struct Hover: Equatable {
        var part: UUID
        var control: Int?
    }

    private var hover: Hover?

    private enum DragState {
        case idle
        /// Moving the selection: where the mouse went down, the selection's
        /// reference point then, and how far it has been moved (on the grid).
        case moving(origin: CGPoint, reference: CGPoint, applied: CGPoint)
        case control(part: UUID, index: Int)
        case rubberBand(origin: CGPoint, current: CGPoint, base: Set<UUID>)
        /// Moving the PCB box by its title bar.
        case boardMove(origin: CGPoint, start: CGPoint)
        case segment(part: UUID, index: Int, origin: CGPoint, original: [CGPoint], keepStart: Bool, keepEnd: Bool)
    }

    private var dragState = DragState.idle
    private var dragSnapshot: Drawing?
    /// Wire ends that follow the parts being dragged (wire part, corner index).
    private var attachedEnds: [(part: UUID, vertex: Int)] = []
    /// Pins and net labels of the selection that touch an unselected pin or
    /// net label directly. Pulling them apart lays a wire between the two.
    private var contacts: [Contact] = []

    private struct Contact {
        var fixed: CGPoint
        var part: UUID
        var item: Int
        var horizontalFirst: Bool
        var wire: UUID?
    }
    /// Other wires branching off a dragged segment, with their points when
    /// the drag began and which end touches the segment.
    private var segmentFollowers: [(part: UUID, original: [CGPoint], atStart: Bool)] = []

    /// Wire drawing: click from point to point, finishing on a pin or wire,
    /// with a double-click, or with Return. Esc cancels, Esc again (or W) stops.
    private(set) var isWireMode = false {
        didSet {
            pendingWire = nil
            window?.invalidateCursorRects(for: self)
            needsDisplay = true
        }
    }
    private var pendingWire: [CGPoint]?
    /// Where the pointer last was over the sheet, for keyboard commands.
    private var lastMouse: CGPoint?
    private var wireCursor: CGPoint?
    /// Black on white, like paper. Selection and hover keep their colours.
    static let wireColor = NSColor(white: 0, alpha: 0.6)

    static let sheetColor = NSColor.white
    static let borderColor = NSColor(white: 0.55, alpha: 1)
    static let majorDotColor = NSColor(white: 0.6, alpha: 1)
    static let minorDotColor = NSColor(white: 0.82, alpha: 1)
    static let selectionColor = NSColor(srgbRed: 0.0, green: 0.45, blue: 1.0, alpha: 1)
    static let highlightColor = NSColor(srgbRed: 0.35, green: 0.65, blue: 1.0, alpha: 1)
    static let preselectColor = NSColor(srgbRed: 0.0, green: 0.3, blue: 0.85, alpha: 1)

    static let partsPasteboardType = NSPasteboard.PasteboardType("com.daleobrien.ecad.parts")

    init(document: Document, pageIndex: Int) {
        self.document = document
        self.pageIndex = pageIndex
        super.init(frame: NSRect(origin: .zero, size: document.drawing.sheetSize))
        registerForDraggedTypes([.fileURL])
        clipsToBounds = true
        layoutBoard()
    }

    // MARK: - PCB

    /// Add, place or remove the PCB box to match the page.
    private func layoutBoard() {
        guard page?.board != nil, let doc = document else {
            boardView?.removeFromSuperview()
            boardView = nil
            return
        }
        if boardView == nil {
            let board = BoardView(document: doc, pageIndex: pageIndex)
            board.isPrinting = isPrinting
            board.onActivate = { [weak self] in self?.selection = [] }
            board.onSelectionChange = { [weak self] in self?.onSelectionChange?() }
            board.onRequestInfo = { [weak self] in self?.onRequestPartInfo?() }
            board.onLayerChange = { [weak self] layer in self?.onBoardLayerChange?(layer) }
            addSubview(board)
            boardView = board
        }
        boardView?.layoutInSheet()
    }

    /// The bar above the PCB box: drag it to move the PCB on the sheet.
    private func boardHeaderRect(_ board: Board) -> CGRect {
        CGRect(x: board.frame.minX, y: board.frame.maxY, width: board.frame.width, height: 7)
    }

    private func drawBoardHeader(px: CGFloat) {
        guard let board = page?.board else { return }
        let r = boardHeaderRect(board)
        let bar = NSBezierPath(rect: r)
        NSColor(white: isPrinting ? 1 : 0.92, alpha: 1).setFill()
        bar.fill()
        bar.lineWidth = px
        NSColor(white: 0.7, alpha: 1).setStroke()
        bar.stroke()
        func mm(_ v: CGFloat) -> String { String(format: "%g", Double(v)) }
        let size = board.outlineBounds.size
        var title = "PCB  \(mm(size.width)) × \(mm(size.height)) mm  ·  scale \(mm(board.scale)):1"
        if !isPrinting { title += "  —  drag here to move, double-click for size and scale" }
        let attrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 3.5), .foregroundColor: NSColor.black]
        (title as NSString).draw(at: CGPoint(x: r.minX + 2, y: r.minY + 1.3), withAttributes: attrs)
    }

    required init?(coder: NSCoder) {
        fatalError("SheetView is created in code")
    }

    override var isOpaque: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    var page: Page? {
        guard let doc = document, doc.drawing.pages.indices.contains(pageIndex) else { return nil }
        return doc.drawing.pages[pageIndex]
    }

    private var magnification: CGFloat { enclosingScrollView?.magnification ?? 1 }

    /// One screen point, in sheet units.
    private var onePixel: CGFloat { isPrinting ? 0.2 : 1 / magnification }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        for area in trackingAreas { removeTrackingArea(area) }
        addTrackingArea(NSTrackingArea(rect: .zero,
                                       options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
                                       owner: self, userInfo: nil))
    }

    /// Called by the window after the document changed (undo, redo, edits).
    // MARK: - Title block

    /// The title block, in the bottom-right corner of the sheet.
    var titleBlockRect: CGRect {
        CGRect(x: bounds.maxX - 5 - 130, y: 5, width: 130, height: 30)
    }

    private func drawTitleBlock(px: CGFloat) {
        guard let doc = document else { return }
        let block = doc.drawing.titleBlock ?? TitleBlock()
        let name = ((doc.displayName ?? "Untitled") as NSString).deletingPathExtension
        let date: String = {
            if !block.date.isEmpty { return block.date }
            let f = DateFormatter()
            f.dateFormat = "yyyy-MM-dd"
            return f.string(from: Date())
        }()
        let r = titleBlockRect
        let ink = NSColor.black
        let lines = NSBezierPath(rect: r)
        // Rows: title (14 mm), then two rows of 8 mm.
        for y in [r.minY + 8, r.minY + 16] {
            lines.move(to: CGPoint(x: r.minX, y: y))
            lines.line(to: CGPoint(x: r.maxX, y: y))
        }
        for (x, y0) in [(r.minX + 60, r.minY + 8), (r.minX + 85, r.minY + 8), (r.minX + 90, r.minY)] {
            lines.move(to: CGPoint(x: x, y: y0))
            lines.line(to: CGPoint(x: x, y: y0 + 8))
        }
        lines.lineWidth = max(px, 0.35)
        ink.setStroke()
        lines.stroke()

        let pageName = page?.name ?? ""
        let people = [block.author, block.company].filter { !$0.isEmpty }.joined(separator: ", ")
        let cells: [(caption: String, value: String, origin: CGPoint, size: CGFloat)] = [
            ("Title", block.title.isEmpty ? name : block.title, CGPoint(x: r.minX, y: r.minY + 16), 6),
            ("Page", pageName, CGPoint(x: r.minX, y: r.minY + 8), 3.5),
            ("Rev", block.revision, CGPoint(x: r.minX + 60, y: r.minY + 8), 3.5),
            ("Date", date, CGPoint(x: r.minX + 85, y: r.minY + 8), 3.5),
            ("Drawn by", people, CGPoint(x: r.minX, y: r.minY), 3.5),
            ("Sheet", "\(pageIndex + 1) of \(doc.drawing.pages.count)", CGPoint(x: r.minX + 90, y: r.minY), 3.5),
        ]
        let captionAttrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 2.2), .foregroundColor: NSColor.gray]
        for cell in cells {
            let top = cell.origin.y + (cell.size > 4 ? 14 : 8)
            (cell.caption as NSString).draw(at: CGPoint(x: cell.origin.x + 1, y: top - 3), withAttributes: captionAttrs)
            let attrs: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: cell.size), .foregroundColor: ink]
            (cell.value as NSString).draw(at: CGPoint(x: cell.origin.x + 1.5, y: cell.origin.y + 0.8), withAttributes: attrs)
        }
    }

    // MARK: - Check Design

    /// Findings of Check Design on this page, marked on the sheet.
    var issues: [DesignIssue] = [] {
        didSet { needsDisplay = true }
    }

    /// A small orange ↻ on copies whose library part has changed since they
    /// were placed (Design ▸ Update from Library brings them up to date).
    private func drawOutdatedBadges(page: Page, px: CGFloat) {
        for part in page.parts {
            guard let link = part.link, LibraryViewController.isOutdated(link) else { continue }
            let r = max(2, 8 * px)
            let b = part.bounds
            let c = CGPoint(x: b.maxX, y: b.maxY)
            let dot = NSBezierPath(ovalIn: CGRect(x: c.x - r, y: c.y - r, width: 2 * r, height: 2 * r))
            NSColor.systemOrange.setFill()
            dot.fill()
            let attrs: [NSAttributedString.Key: Any] = [.font: NSFont.boldSystemFont(ofSize: r * 1.4), .foregroundColor: NSColor.white]
            let mark = "↻" as NSString
            let size = mark.size(withAttributes: attrs)
            mark.draw(at: CGPoint(x: c.x - size.width / 2, y: c.y - size.height / 2), withAttributes: attrs)
        }
    }

    private func drawIssues(px: CGFloat) {
        for issue in issues {
            let r = max(2.5, 7 * px)
            let ring = NSBezierPath(ovalIn: CGRect(x: issue.point.x - r, y: issue.point.y - r, width: 2 * r, height: 2 * r))
            let color: NSColor = issue.severity == .error ? .systemRed : .systemOrange
            color.withAlphaComponent(0.18).setFill()
            ring.fill()
            ring.lineWidth = 2 * px
            color.setStroke()
            ring.stroke()
        }
    }

    /// Select these parts and scroll them into view.
    func reveal(parts ids: Set<UUID>) {
        let found = (page?.parts ?? []).filter { ids.contains($0.id) }
        guard !found.isEmpty else { return }
        selection = Set(found.map(\.id))
        let area = found.reduce(CGRect.null) { $0.unionOrSelf($1.bounds) }.insetBy(dx: -20, dy: -20)
        scrollToVisible(area)
        window?.makeFirstResponder(self)
        needsDisplay = true
    }

    /// Show an issue: select its part and scroll it into view.
    func reveal(_ issue: DesignIssue) {
        if let id = issue.part, page?.parts.contains(where: { $0.id == id }) == true { selection = [id] }
        let r: CGFloat = 40
        scrollToVisible(CGRect(x: issue.point.x - r, y: issue.point.y - r, width: 2 * r, height: 2 * r))
        window?.makeFirstResponder(self)
        needsDisplay = true
    }

    /// Mark (or unmark) the pin nearest `p` as left open on purpose.
    func toggleNoConnect(at p: CGPoint? = nil) {
        guard let page, let p = p ?? lastMouse else { return }
        var best: (part: UUID, item: Int, distance: CGFloat)?
        for part in page.parts {
            for (i, item) in part.items.enumerated() where item.kind == .pin {
                let d = item.points[0].distance(to: p)
                if d <= max(3, 12 * onePixel), d < (best?.distance ?? .greatestFiniteMagnitude) { best = (part.id, i, d) }
            }
        }
        guard let hit = best else {
            NSSound.beep()
            return
        }
        mutatePage("Not Connected") { page in
            guard let i = page.parts.firstIndex(where: { $0.id == hit.part }) else { return }
            let marked = page.parts[i].items[hit.item].noConnect == true
            page.parts[i].items[hit.item].noConnect = marked ? nil : true
        }
    }

    func documentDidChange() {
        layoutBoard()
        // The sheet size can change (Page ▸ Sheet Size).
        if let size = document?.drawing.sheetSize, frame.size != size {
            setFrameSize(size)
            if fitsToWindow { zoomToFit() }
        }
        let ids = Set(page?.parts.map(\.id) ?? [])
        selection.formIntersection(ids)
        if let h = hover, !ids.contains(h.part) { hover = nil }
        if let edit = textEdit, !ids.contains(edit.part) { textEdit = nil }
        needsDisplay = true
    }

    // MARK: - Drawing

    override func draw(_ dirtyRect: NSRect) {
        (isPrinting ? NSColor.white : Self.sheetColor).setFill()
        dirtyRect.fill()
        if !isPrinting { drawGrid(in: dirtyRect) }

        let px = onePixel
        let border = NSBezierPath(rect: bounds.insetBy(dx: px / 2, dy: px / 2))
        border.lineWidth = px
        (isPrinting ? NSColor.gray : Self.borderColor).setStroke()
        border.stroke()
        drawTitleBlock(px: px)

        guard let page else { return }

        let netlist = document.map { Netlist(drawing: $0.drawing) }

        if !isPrinting, let netlist {
            // The rest of the net of a selected wire or label.
            let selectedNets = Set(page.parts.filter { selection.contains($0.id) }.flatMap { part in
                part.items.indices.compactMap { netlist.netOf[ItemRef(part: part.id, item: $0)] }
            })
            if !selectedNets.isEmpty {
                let netHalo = Self.selectionColor.withAlphaComponent(0.22)
                for part in page.parts where !selection.contains(part.id) {
                    for (i, item) in part.items.enumerated() where item.kind == .wire || item.kind == .netLabel || item.kind == .pin {
                        if let net = netlist.netOf[ItemRef(part: part.id, item: i)], selectedNets.contains(net) {
                            item.drawHalo(color: netHalo, width: 4 * px)
                        }
                    }
                }
            }
        }

        if !isPrinting {
            for part in page.parts {
                let selected = selection.contains(part.id)
                let hovered = hover?.part == part.id && hover?.control == nil && !isDragging
                guard selected || hovered else { continue }
                let halo = (selected ? Self.selectionColor : Self.highlightColor).withAlphaComponent(selected ? 0.45 : 0.35)
                for item in part.items { item.drawHalo(color: halo, width: 5 * px) }
            }
        }

        if !isPrinting, let f = focusedSegment, let wire = page.parts.first(where: { $0.id == f.part })?.items.first,
           wire.kind == .wire, wire.points.indices.contains(f.index + 1) {
            let segment = NSBezierPath()
            segment.lineWidth = wire.lineWidth + 3 * px
            segment.lineCapStyle = .round
            segment.move(to: wire.points[f.index])
            segment.line(to: wire.points[f.index + 1])
            Self.selectionColor.withAlphaComponent(0.85).setStroke()
            segment.stroke()
        }

        for part in page.parts {
            for (index, original) in part.items.enumerated() {
                let item = displayed(original, part: part.id, index: index)
                // Light ink from the old navy sheet would vanish on white.
                if item.color.luminance > 0.7 {
                    item.draw(color: .black)
                } else {
                    item.draw()
                }
            }
        }
        drawBoardHeader(px: px)
        if !isPrinting { drawTextEdit(page: page, px: px) }

        if let dots = netlist?.junctions[pageIndex], !dots.isEmpty {
            let junctions = NSBezierPath()
            for p in dots { junctions.appendOval(in: CGRect(x: p.x - 1, y: p.y - 1, width: 2, height: 2)) }
            NSColor.black.setFill()
            junctions.fill()
        }

        if !isPrinting {
            drawWirePreview(px: px)
            drawControlPoints(page: page, px: px)
            for item in dropPreview { item.draw(color: Self.selectionColor.withAlphaComponent(0.6)) }
            drawConnectionMarks(page: page, px: px)
            drawIssues(px: px)
            drawOutdatedBadges(page: page, px: px)
            if case let .rubberBand(origin, current, _) = dragState {
                let band = NSBezierPath(rect: CGRect(corner: origin, corner: current))
                Self.selectionColor.withAlphaComponent(0.08).setFill()
                band.fill()
                band.lineWidth = px
                band.setLineDash([4 * px, 4 * px], count: 2, phase: 0)
                Self.selectionColor.withAlphaComponent(0.7).setStroke()
                band.stroke()
            }
        }
    }

    private func drawWirePreview(px: CGFloat) {
        guard isWireMode, let cursor = wireCursor else { return }
        if let pending = pendingWire, let last = pending.last {
            let path = NSBezierPath()
            path.lineWidth = inkWidth
            path.lineCapStyle = .round
            path.lineJoinStyle = .round
            path.move(to: pending[0])
            for p in pending.dropFirst() + Self.route(from: last, to: cursor) { path.line(to: p) }
            Self.wireColor.setStroke()
            path.stroke()
        }
        // Crosshair at the snapped point.
        let r = 4 * px
        let cross = NSBezierPath()
        cross.lineWidth = px
        cross.move(to: CGPoint(x: cursor.x - r, y: cursor.y))
        cross.line(to: CGPoint(x: cursor.x + r, y: cursor.y))
        cross.move(to: CGPoint(x: cursor.x, y: cursor.y - r))
        cross.line(to: CGPoint(x: cursor.x, y: cursor.y + r))
        Self.wireColor.setStroke()
        cross.stroke()
    }

    private func drawControlPoints(page: Page, px: CGFloat) {
        for part in page.parts where part.isPrimitive && (selection.contains(part.id) || hover?.part == part.id) {
            let item = part.items[0]
            if item.kind == .bezier && selection.contains(part.id) {
                let handles = NSBezierPath()
                handles.move(to: item.points[0])
                handles.line(to: item.points[1])
                handles.move(to: item.points[3])
                handles.line(to: item.points[2])
                handles.lineWidth = px
                handles.setLineDash([3 * px, 3 * px], count: 2, phase: 0)
                Self.selectionColor.withAlphaComponent(0.7).setStroke()
                handles.stroke()
            }
            for (i, cp) in item.controlPoints.enumerated() {
                let r = 3 * px
                let circle = NSBezierPath(ovalIn: CGRect(x: cp.x - r, y: cp.y - r, width: 2 * r, height: 2 * r))
                circle.lineWidth = px
                let hot = hover?.part == part.id && hover?.control == i
                (hot ? Self.preselectColor : Self.sheetColor).setFill()
                circle.fill()
                Self.selectionColor.setStroke()
                circle.stroke()
            }
        }
    }

    /// Alignment dots every 10 mm, plus 1 mm dots when zoomed in far enough
    /// (the original only drew them past a magnification threshold too).
    private func drawGrid(in rect: NSRect) {
        let area = rect.intersection(bounds)
        guard !area.isEmpty else { return }
        let mag = magnification
        let dot = 1.5 / mag

        func dots(pitch: CGFloat, color: NSColor, skipEvery: Int?) {
            guard pitch * mag >= 8 else { return }
            let i0 = Int((area.minX / pitch).rounded(.up)), i1 = Int((area.maxX / pitch).rounded(.down))
            let j0 = Int((area.minY / pitch).rounded(.up)), j1 = Int((area.maxY / pitch).rounded(.down))
            guard i1 >= i0, j1 >= j0, (i1 - i0 + 1) * (j1 - j0 + 1) < 250_000 else { return }
            let path = NSBezierPath()
            for j in j0...j1 {
                for i in i0...i1 {
                    if let n = skipEvery, i % n == 0, j % n == 0 { continue }
                    path.appendRect(NSRect(x: CGFloat(i) * pitch - dot / 2, y: CGFloat(j) * pitch - dot / 2, width: dot, height: dot))
                }
            }
            color.setFill()
            path.fill()
        }

        dots(pitch: 1, color: Self.minorDotColor, skipEvery: Int(gridPitch))
        dots(pitch: gridPitch, color: Self.majorDotColor, skipEvery: nil)
    }

    // MARK: - Zoom

    func zoomToFit() {
        guard let scrollView = enclosingScrollView else { return }
        let avail = scrollView.contentSize
        guard avail.width > 10, avail.height > 10 else { return }
        let m = min(avail.width / bounds.width, avail.height / bounds.height) * 0.94
        scrollView.magnification = min(max(m, scrollView.minMagnification), scrollView.maxMagnification)
        fitsToWindow = true
        needsDisplay = true
    }

    func zoom(by factor: CGFloat) {
        guard let scrollView = enclosingScrollView else { return }
        let target = min(max(scrollView.magnification * factor, scrollView.minMagnification), scrollView.maxMagnification)
        scrollView.setMagnification(target, centeredAt: visibleRect.center)
        fitsToWindow = false
        needsDisplay = true
    }

    // MARK: - Hit testing

    private struct Hit {
        var part: UUID
        var control: Int?
        var distance: CGFloat
    }

    private func hitTest(at p: CGPoint) -> Hit? {
        guard let page else { return nil }
        let tolerance = 6 * onePixel
        var hits: [Hit] = []
        // Topmost first, so ties go to the part drawn last.
        for part in page.parts.reversed() {
            if part.isPrimitive,
               let nearest = part.items[0].controlPoints.enumerated().min(by: { $0.element.distance(to: p) < $1.element.distance(to: p) }) {
                let d = nearest.element.distance(to: p)
                if d <= tolerance {
                    hits.append(Hit(part: part.id, control: nearest.offset, distance: d))
                    continue
                }
            }
            let d = part.distance(to: p)
            if d <= tolerance { hits.append(Hit(part: part.id, control: nil, distance: d)) }
        }
        // Control points win over plain hits, then the closest.
        let controls = hits.filter { $0.control != nil }
        return (controls.isEmpty ? hits : controls).min { $0.distance < $1.distance }
    }

    // MARK: - Mouse

    override func mouseMoved(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        lastMouse = p
        if isWireMode {
            wireCursor = snapForWire(p, fine: event.modifierFlags.contains(.option))
            needsDisplay = true
            return
        }
        let newHover = hitTest(at: p).map { Hover(part: $0.part, control: $0.control) }
        if newHover != hover {
            hover = newHover
            needsDisplay = true
        }
        updateSegmentCursor(at: p)
    }

    override func mouseExited(with event: NSEvent) {
        if hover != nil {
            hover = nil
            needsDisplay = true
        }
    }

    override func mouseDown(with event: NSEvent) {
        if textEdit != nil { finishTextEdit(commit: true) }
        window?.makeFirstResponder(self)
        let p = convert(event.locationInWindow, from: nil)
        if isWireMode {
            wireMouseDown(at: snapForWire(p, fine: event.modifierFlags.contains(.option)), clickCount: event.clickCount)
            return
        }
        let extend = event.modifierFlags.contains(.shift) || event.modifierFlags.contains(.command)
        dragSnapshot = document?.drawing
        attachedEnds = []
        contacts = []
        boardView?.clearSelection()

        if let board = page?.board, boardHeaderRect(board).contains(p) {
            // The bar selects the PCB (settings in the details panel) and moves it.
            selection = []
            boardView?.selectBoard()
            if event.clickCount == 2 {
                onRequestBoardSettings?()
            } else {
                dragState = .boardMove(origin: p, start: board.origin)
            }
            return
        }

        let hit = hitTest(at: p)
        if event.clickCount == 2, hit == nil, titleBlockRect.contains(p) {
            onRequestTitleBlock?()
            return
        }
        if event.clickCount == 2, let hit {
            selection = [hit.part]
            dragState = .idle
            needsDisplay = true
            _ = beginEditing(partID: hit.part, at: p)
            onRequestPartInfo?()
            return
        }

        if let hit {
            if extend {
                if selection.contains(hit.part) {
                    selection.remove(hit.part)
                    dragState = .idle
                } else {
                    selection.insert(hit.part)
                    dragState = startMoving(at: p)
                }
            } else if let control = hit.control {
                selection = [hit.part]
                dragState = .control(part: hit.part, index: control)
            } else {
                if !selection.contains(hit.part) { selection = [hit.part] }
                dragState = startMoving(at: p)
                if selection == [hit.part] {
                    focusSegment(of: hit.part, near: p)
                    if let drag = segmentDrag(of: hit.part, from: p) { dragState = drag }
                }
            }
            if case .moving = dragState {
                attachWireEnds()
                findContacts()
            }
        } else {
            let base = extend ? selection : []
            selection = base
            dragState = .rubberBand(origin: p, current: p, base: base)
        }
        needsDisplay = true
    }

    override func mouseDragged(with event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        switch dragState {
        case .idle:
            return
        case let .boardMove(origin, start):
            let to = (start + (p - origin)).snapped(to: snapPitch(event))
            liveMutate { $0.board?.origin = to }
            layoutBoard()
            NSCursor.closedHand.set()
        case let .moving(origin, reference, applied):
            // Move in whole grid steps so pins stay on the grid as you drag.
            let target = (reference + (p - origin)).snapped(to: snapPitch(event))
            let delta = target - (reference + applied)
            if delta != .zero {
                moveSelection(by: delta)
                updateContactWires()
            }
            dragState = .moving(origin: origin, reference: reference, applied: applied + delta)
            NSCursor.closedHand.set()
        case .control(let id, let index):
            let pitch = snapPitch(event)
            liveMutate { page in
                guard let i = page.parts.firstIndex(where: { $0.id == id }) else { return }
                let item = page.parts[i].items[0]
                var q = p
                if item.snapsControlPoint(index) {
                    let target = item.kind == .wire || item.kind == .pin
                        ? connectionTarget(near: p, in: page, excluding: [id]) : nil
                    q = target ?? p.snapped(to: pitch)
                }
                page.parts[i].items[0].moveControlPoint(index, to: q)
            }
        case let .segment(id, index, origin, original, keepStart, keepEnd):
            let pitch = snapPitch(event)
            let raw = p - origin
            let offset = CGPoint(x: (raw.x / pitch).rounded() * pitch, y: (raw.y / pitch).rounded() * pitch)
            applySegmentDrag(id, index, original, offset: offset, keepStart: keepStart, keepEnd: keepEnd)
        case .rubberBand(let origin, _, let base):
            dragState = .rubberBand(origin: origin, current: p, base: base)
            let band = CGRect(corner: origin, corner: p)
            var newSelection = base
            for part in page?.parts ?? [] where band.contains(part.bounds) {
                newSelection.insert(part.id)
            }
            selection = newSelection
            needsDisplay = true
        }
        autoscroll(with: event)
    }

    /// Option snaps to the fine 1 mm grid instead of the 10 mm grid.
    private func snapPitch(_ event: NSEvent) -> CGFloat {
        event.modifierFlags.contains(.option) ? 1 : gridPitch
    }

    private func startMoving(at p: CGPoint) -> DragState {
        .moving(origin: p, reference: selectedParts.first?.referencePoint ?? p, applied: .zero)
    }

    private var isDragging: Bool {
        if case .idle = dragState { return false }
        return true
    }

    override func mouseUp(with event: NSEvent) {
        let pitch = snapPitch(event)
        switch dragState {
        case .moving:
            if let first = selectedParts.first {
                let ref = first.referencePoint
                moveSelection(by: ref.snapped(to: pitch) - ref)
            }
            connectDroppedPins()
            updateContactWires()
            finishContactWires()
            tidyAttachedWires()
            tidyAll()
            commitDrag("Move")
        case .control(let id, let index):
            liveMutate { page in
                guard let i = page.parts.firstIndex(where: { $0.id == id }) else { return }
                let item = page.parts[i].items[0]
                guard item.snapsControlPoint(index) else { return }
                let point = item.controlPoints[index]
                let target = item.kind == .wire || item.kind == .pin
                    ? connectionTarget(near: point, in: page, excluding: [id]) : nil
                page.parts[i].items[0].moveControlPoint(index, to: target ?? point.snapped(to: pitch))
            }
            tidyAll()
            commitDrag("Edit Shape")
        case let .segment(id, index, origin, original, keepStart, keepEnd):
            let raw = convert(event.locationInWindow, from: nil) - origin
            let offset = CGPoint(x: (raw.x / pitch).rounded() * pitch, y: (raw.y / pitch).rounded() * pitch)
            applySegmentDrag(id, index, original, offset: offset, keepStart: keepStart, keepEnd: keepEnd)
            let moved = Set([id] + segmentFollowers.map { $0.part })
            liveMutate { page in
                for i in page.parts.indices where moved.contains(page.parts[i].id) { page.parts[i].items[0].simplifyWire() }
            }
            segmentFollowers = []
            focusedSegment = nil
            tidyAll()
            commitDrag("Move Wire Segment")
        case .boardMove:
            commitDrag("Move PCB")
        case .rubberBand, .idle:
            break
        }
        dragState = .idle
        dragSnapshot = nil
        attachedEnds = []
        contacts = []
        needsDisplay = true
        updateSegmentCursor(at: convert(event.locationInWindow, from: nil))
    }

    // MARK: - Wires following parts

    /// Find unselected wires whose ends sit on the pins of the selected
    /// parts. Two-point wires get two extra corners so they can bend.
    private func attachWireEnds() {
        attachedEnds = []
        guard let page else { return }
        let pinPoints = page.parts.filter { selection.contains($0.id) }
            .flatMap { $0.items.filter { $0.kind == .pin || $0.kind == .netLabel }.map { $0.points[0] } }
        guard !pinPoints.isEmpty else { return }
        var ends: [(UUID, Int)] = []
        var splits: [UUID] = []
        for part in page.parts where !selection.contains(part.id) && part.isPrimitive && part.items[0].kind == .wire {
            let points = part.items[0].points
            guard points.count >= 2 else { continue }
            let first = pinPoints.contains { $0.distance(to: points[0]) < Netlist.tolerance }
            let last = pinPoints.contains { $0.distance(to: points[points.count - 1]) < Netlist.tolerance }
            guard first || last else { continue }
            let count = points.count == 2 ? 4 : points.count
            if points.count == 2 { splits.append(part.id) }
            if first { ends.append((part.id, 0)) }
            if last { ends.append((part.id, count - 1)) }
        }
        if !splits.isEmpty {
            liveMutate { page in
                for i in page.parts.indices where splits.contains(page.parts[i].id) {
                    let p = page.parts[i].items[0].points
                    let mid = CGPoint(x: (p[0].x + p[1].x) / 2, y: (p[0].y + p[1].y) / 2)
                    page.parts[i].items[0].points = [p[0], mid, mid, p[1]]
                }
            }
        }
        attachedEnds = ends.map { (part: $0.0, vertex: $0.1) }
    }

    /// Move the selection, dragging attached wire ends along and keeping the
    /// wire's last leg horizontal or vertical.
    private func moveSelection(by d: CGPoint) {
        let ids = selection
        let ends = attachedEnds
        liveMutate { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) { page.parts[i].move(by: d) }
            for end in ends {
                guard let i = page.parts.firstIndex(where: { $0.id == end.part }) else { continue }
                var points = page.parts[i].items[0].points
                guard points.indices.contains(end.vertex), points.count >= 3 else { continue }
                let v = end.vertex
                let n = v == 0 ? 1 : points.count - 2
                let horizontal = abs(points[v].y - points[n].y) < Netlist.tolerance
                let vertical = abs(points[v].x - points[n].x) < Netlist.tolerance
                points[v] += d
                if horizontal && !vertical {
                    points[n].y += d.y
                } else if vertical && !horizontal {
                    points[n].x += d.x
                }
                page.parts[i].items[0].points = points
            }
        }
    }

    // MARK: - Wires from pulled-apart connections

    private func findContacts() {
        contacts = []
        guard let page else { return }
        let fixed = page.parts.filter { !selection.contains($0.id) }
            .flatMap { $0.items.filter { $0.kind == .pin || $0.kind == .netLabel } }
        guard !fixed.isEmpty else { return }
        for part in page.parts where selection.contains(part.id) {
            for (j, item) in part.items.enumerated() where item.kind == .pin || item.kind == .netLabel {
                guard let other = fixed.first(where: { $0.points[0].distance(to: item.points[0]) < Netlist.tolerance }) else { continue }
                // Leave a pin in line with it.
                let pin = other.kind == .pin ? other : (item.kind == .pin ? item : nil)
                let horizontal = pin.map { abs(cos($0.angle)) >= abs(sin($0.angle)) } ?? true
                contacts.append(Contact(fixed: other.points[0], part: part.id, item: j, horizontalFirst: horizontal))
            }
        }
    }

    /// Lay (or re-lay) a wire from each fixed connection to the moved one.
    private func updateContactWires() {
        guard !contacts.isEmpty else { return }
        var updated = contacts
        let width = inkWidth, color = inkColor
        liveMutate { page in
            for k in updated.indices {
                let c = updated[k]
                guard let pi = page.parts.firstIndex(where: { $0.id == c.part }),
                      page.parts[pi].items.indices.contains(c.item) else { continue }
                let end = page.parts[pi].items[c.item].points[0]
                let corner = c.horizontalFirst ? CGPoint(x: end.x, y: c.fixed.y) : CGPoint(x: c.fixed.x, y: end.y)
                let points = [c.fixed, corner, end]
                if let id = c.wire, let wi = page.parts.firstIndex(where: { $0.id == id }) {
                    page.parts[wi].items[0].points = points
                } else if c.wire == nil, end.distance(to: c.fixed) > Netlist.tolerance {
                    var wire = Primitive(kind: .wire, points: points)
                    wire.lineWidth = width
                    wire.color = color
                    let part = Part(items: [wire])
                    page.parts.append(part)
                    updated[k].wire = part.id
                }
            }
        }
        contacts = updated
    }

    /// Tidy the new wires, dropping any that ended up with no length.
    private func finishContactWires() {
        let ids = Set(contacts.compactMap(\.wire))
        guard !ids.isEmpty else { return }
        liveMutate { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) { page.parts[i].items[0].simplifyWire() }
            page.parts.removeAll { ids.contains($0.id) && $0.items[0].points.count < 2 }
        }
    }

    private func tidyAttachedWires() {
        let ids = Set(attachedEnds.map { $0.part })
        guard !ids.isEmpty else { return }
        liveMutate { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) {
                page.parts[i].items[0].simplifyWire()
            }
        }
    }

    // MARK: - Snapping to connections

    private var connectionTolerance: CGFloat { 8 * onePixel }

    /// Nearest pin end, net label point or wire corner within the snapping
    /// distance of `p`, ignoring the parts in `excluding`.
    private func connectionTarget(near p: CGPoint, in page: Page, excluding: Set<UUID> = []) -> CGPoint? {
        var best: CGPoint?
        var bestDistance = connectionTolerance
        func consider(_ q: CGPoint) {
            let d = q.distance(to: p)
            if d <= bestDistance {
                best = q
                bestDistance = d
            }
        }
        for part in page.parts where !excluding.contains(part.id) {
            for item in part.items {
                switch item.kind {
                case .pin, .netLabel: consider(item.points[0])
                case .wire: item.points.forEach(consider)
                default: break
                }
            }
        }
        return best
    }

    /// Wire drawing snaps to pins and wire corners first, then the grid.
    private func snapForWire(_ p: CGPoint, fine: Bool) -> CGPoint {
        if let page, let target = connectionTarget(near: p, in: page) { return target }
        return p.snapped(to: fine ? 1 : gridPitch)
    }

    /// After a move, a pin that ended up just short of a pin end or wire
    /// corner (off-grid parts) is pulled onto it, taking the selection along.
    private func connectDroppedPins() {
        guard let page else { return }
        let moving = selection.union(attachedEnds.map { $0.part }).union(contacts.compactMap(\.wire))
        let pins = page.parts.filter { selection.contains($0.id) }
            .flatMap { $0.items.filter { $0.kind == .pin }.map { $0.points[0] } }
        for pin in pins {
            if let target = connectionTarget(near: pin, in: page, excluding: moving), target.distance(to: pin) > Netlist.tolerance {
                moveSelection(by: target - pin)
                return
            }
        }
    }

    /// Merge and tidy the page's wires, keeping the selection on merged wires.
    private func tidyAll() {
        var merged: [UUID: UUID] = [:]
        liveMutate { merged = $0.tidyWires() }
        remapSelection(merged)
    }

    private func remapSelection(_ merged: [UUID: UUID]) {
        guard !merged.isEmpty else { return }
        selection = Set(selection.map { merged[$0] ?? $0 })
    }

    /// Dragging the middle of a lone selected wire moves that segment.
    private func segmentDrag(of id: UUID, from p: CGPoint) -> DragState? {
        guard let page, let f = focusedSegment, f.part == id,
              let part = page.parts.first(where: { $0.id == id }), part.isPrimitive,
              part.items[0].kind == .wire else { return nil }
        let points = part.items[0].points
        guard points.indices.contains(f.index + 1) else { return nil }
        // Wires whose end sits on this segment (a T-junction) follow it.
        let a = points[f.index], b = points[f.index + 1]
        segmentFollowers = []
        for other in page.parts where other.id != id && other.isPrimitive && other.items[0].kind == .wire {
            let q = other.items[0].points
            guard q.count >= 2 else { continue }
            if Geometry.distance(from: q[0], toSegment: a, b) < Netlist.tolerance {
                segmentFollowers.append((other.id, q, true))
            } else if Geometry.distance(from: q[q.count - 1], toSegment: a, b) < Netlist.tolerance {
                segmentFollowers.append((other.id, q, false))
            }
        }
        return .segment(part: id, index: f.index, origin: p, original: points,
                        keepStart: page.isConnected(at: points[0], excluding: id),
                        keepEnd: page.isConnected(at: points[points.count - 1], excluding: id))
    }

    private func applySegmentDrag(_ id: UUID, _ index: Int, _ original: [CGPoint], offset: CGPoint,
                                  keepStart: Bool, keepEnd: Bool) {
        let points = Page.draggingSegment(original, index: index, by: offset, keepStart: keepStart, keepEnd: keepEnd)
        let d = Page.segmentOffset(original[index], original[index + 1], offset)
        let followers = segmentFollowers
        liveMutate { page in
            if let i = page.parts.firstIndex(where: { $0.id == id }) { page.parts[i].items[0].points = points }
            for f in followers {
                if let i = page.parts.firstIndex(where: { $0.id == f.part }) {
                    page.parts[i].items[0].points = Page.movingEnd(f.original, atStart: f.atStart, by: d)
                }
            }
        }
    }

    /// While dragging parts in or around: a ring on each pin or net label
    /// that will connect where it is dropped.
    private func drawConnectionMarks(page: Page, px: CGFloat) {
        var points: [CGPoint] = []
        var exclude = Set<UUID>()
        if case .moving = dragState {
            points = selectedParts.flatMap { $0.items.filter { $0.kind == .pin || $0.kind == .netLabel }.map { $0.points[0] } }
            exclude = selection.union(attachedEnds.map { $0.part }).union(contacts.compactMap(\.wire))
        }
        points += dropPreview.filter { $0.kind == .pin || $0.kind == .netLabel }.map { $0.points[0] }
        guard !points.isEmpty else { return }

        func touches(_ q: CGPoint) -> Bool {
            for part in page.parts where !exclude.contains(part.id) {
                for item in part.items {
                    switch item.kind {
                    case .pin, .netLabel:
                        if item.points[0].distance(to: q) < Netlist.tolerance { return true }
                    case .wire:
                        for (a, b) in zip(item.points, item.points.dropFirst())
                        where Geometry.distance(from: q, toSegment: a, b) < Netlist.tolerance { return true }
                    default:
                        break
                    }
                }
            }
            return false
        }

        let r: CGFloat = 1.5
        for q in points where touches(q) {
            let ring = NSBezierPath(ovalIn: CGRect(x: q.x - r, y: q.y - r, width: 2 * r, height: 2 * r))
            Self.selectionColor.withAlphaComponent(0.25).setFill()
            ring.fill()
            ring.lineWidth = 2 * px
            Self.selectionColor.setStroke()
            ring.stroke()
        }
    }

    /// The cursor shows what a drag will do: an open hand over a part, a
    /// crosshair over a handle, and up/down or left/right arrows over a
    /// straight wire segment.
    private func updateSegmentCursor(at p: CGPoint) {
        guard let h = hover else {
            NSCursor.arrow.set()
            return
        }
        if h.control != nil {
            NSCursor.crosshair.set()
            return
        }
        guard let part = page?.parts.first(where: { $0.id == h.part }),
              part.isPrimitive, part.items[0].kind == .wire else {
            NSCursor.openHand.set()
            return
        }
        let points = part.items[0].points
        let distances = zip(points, points.dropFirst()).map { Geometry.distance(from: p, toSegment: $0, $1) }
        guard let i = distances.indices.min(by: { distances[$0] < distances[$1] }) else { return }
        let a = points[i], b = points[i + 1]
        if abs(a.y - b.y) < Netlist.tolerance {
            NSCursor.resizeUpDown.set()
        } else if abs(a.x - b.x) < Netlist.tolerance {
            NSCursor.resizeLeftRight.set()
        } else {
            NSCursor.openHand.set()
        }
    }

    private func focusSegment(of id: UUID, near p: CGPoint) {
        guard let part = page?.parts.first(where: { $0.id == id }), part.isPrimitive,
              part.items[0].kind == .wire else { return }
        let points = part.items[0].points
        let distances = zip(points, points.dropFirst()).map { Geometry.distance(from: p, toSegment: $0, $1) }
        if let best = distances.indices.min(by: { distances[$0] < distances[$1] }) {
            focusedSegment = (id, best)
        }
    }

    // MARK: - Drawing wires

    func toggleWireMode() {
        isWireMode.toggle()
        if isWireMode { selection = [] }
    }

    /// Right-angled route from `a` to `b`: along the longer direction first.
    static func route(from a: CGPoint, to b: CGPoint) -> [CGPoint] {
        if abs(a.x - b.x) < Netlist.tolerance || abs(a.y - b.y) < Netlist.tolerance { return [b] }
        let corner = abs(b.x - a.x) >= abs(b.y - a.y) ? CGPoint(x: b.x, y: a.y) : CGPoint(x: a.x, y: b.y)
        return [corner, b]
    }

    /// True if `p` is on a pin end, a net label, or an existing wire.
    private func isConnectionPoint(_ p: CGPoint) -> Bool {
        guard let page else { return false }
        for part in page.parts {
            for item in part.items {
                switch item.kind {
                case .pin, .netLabel:
                    if item.points[0].distance(to: p) < Netlist.tolerance { return true }
                case .wire:
                    if Netlist.isOn(p, item.points) { return true }
                default:
                    break
                }
            }
        }
        return false
    }

    private func wireMouseDown(at q: CGPoint, clickCount: Int) {
        wireCursor = q
        guard var pending = pendingWire, let last = pending.last else {
            pendingWire = [q]
            needsDisplay = true
            return
        }
        if clickCount >= 2 || last.distance(to: q) < Netlist.tolerance {
            finishWire()
            return
        }
        pending += Self.route(from: last, to: q)
        pendingWire = pending
        if isConnectionPoint(q) {
            finishWire()
        } else {
            needsDisplay = true
        }
    }

    private func finishWire() {
        guard let pending = pendingWire else { return }
        pendingWire = nil
        var wire = Primitive(kind: .wire, points: pending)
        wire.lineWidth = inkWidth
        wire.color = inkColor
        wire.simplifyWire()
        guard wire.points.count >= 2 else {
            needsDisplay = true
            return
        }
        var merged: [UUID: UUID] = [:]
        mutatePage("Add Wire") { page in
            page.parts.append(Part(items: [wire]))
            merged = page.tidyWires()
        }
        remapSelection(merged)
    }

    override func resetCursorRects() {
        if isWireMode { addCursorRect(visibleRect, cursor: .crosshair) }
    }

    private func liveMutate(_ body: (inout Page) -> Void) {
        guard let doc = document, doc.drawing.pages.indices.contains(pageIndex) else { return }
        body(&doc.drawing.pages[pageIndex])
        needsDisplay = true
    }

    private func commitDrag(_ actionName: String) {
        guard let doc = document, let snapshot = dragSnapshot, doc.drawing != snapshot else { return }
        doc.registerUndo(restoring: snapshot, actionName: actionName)
        doc.onChange?()
    }

    // MARK: - Keyboard

    override func keyDown(with event: NSEvent) {
        if textEdit != nil {
            interpretKeyEvents([event])
            return
        }
        guard let scalar = event.charactersIgnoringModifiers?.unicodeScalars.first else {
            super.keyDown(with: event)
            return
        }
        let step: CGFloat = event.modifierFlags.contains(.option) ? 1 : gridPitch
        switch Int(scalar.value) {
        case 0x7f, NSDeleteFunctionKey:
            if isWireMode, var pending = pendingWire {
                // Backspace while drawing removes the last corner.
                pending.removeLast()
                pendingWire = pending.isEmpty ? nil : pending
                needsDisplay = true
            } else {
                deleteSelection()
            }
        case 0x1b:
            if isWireMode {
                if pendingWire != nil { pendingWire = nil; needsDisplay = true } else { isWireMode = false }
            } else {
                selection = []
                needsDisplay = true
            }
        case 0x0d, 0x03:
            if isWireMode { finishWire() } else { super.keyDown(with: event) }
        case 0x77 where event.modifierFlags.intersection([.command, .control, .option]).isEmpty:
            toggleWireMode()
        case 0x71 where event.modifierFlags.intersection([.command, .control, .option]).isEmpty:
            toggleNoConnect()
        case NSLeftArrowFunctionKey: nudge(CGPoint(x: -step, y: 0))
        case NSRightArrowFunctionKey: nudge(CGPoint(x: step, y: 0))
        case NSUpArrowFunctionKey: nudge(CGPoint(x: 0, y: step))
        case NSDownArrowFunctionKey: nudge(CGPoint(x: 0, y: -step))
        default:
            super.keyDown(with: event)
        }
    }

    private func nudge(_ d: CGPoint) {
        guard !selection.isEmpty else { return }
        let ids = selection
        mutatePage("Move") { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) { page.parts[i].move(by: d) }
        }
    }

    // MARK: - Editing

    func mutatePage(_ actionName: String, coalescing: Bool = false, _ body: (inout Page) -> Void) {
        guard let doc = document else { return }
        let index = pageIndex
        doc.perform(actionName, coalescing: coalescing) { drawing in
            guard drawing.pages.indices.contains(index) else { return }
            body(&drawing.pages[index])
        }
        needsDisplay = true
    }

    var selectedParts: [Part] {
        (page?.parts ?? []).filter { selection.contains($0.id) }
    }

    /// Width and colour of the first selected primitive, for the toolbar.
    var selectedStyle: (width: CGFloat, color: RGBA)? {
        guard let item = selectedParts.first?.items.first else { return nil }
        return (item.lineWidth, item.color)
    }

    var visibleCenterPoint: CGPoint { visibleCenter }

    private var visibleCenter: CGPoint {
        visibleRect.intersection(bounds).center.snapped(to: gridPitch)
    }

    func place(_ kind: PrimitiveKind) {
        if kind == .wire {
            toggleWireMode()
            return
        }
        isWireMode = false
        var item = Primitive.template(kind)
        item.lineWidth = inkWidth
        item.color = inkColor
        item.move(by: visibleCenter)
        let part = Part(items: [item])
        mutatePage("Add \(kind.title)") { $0.parts.append(part) }
        selection = [part.id]
    }

    /// Insert copies of `parts` (from the library or the clipboard) with fresh
    /// identities, moved by `offset` or, if nil, centred in the view.
    func insert(parts: [Part], offset: CGPoint? = nil, actionName: String) {
        guard !parts.isEmpty else { return }
        let bounds = parts.reduce(CGRect.null) { $0.unionOrSelf($1.bounds) }
        let shift = offset ?? (visibleCenter - bounds.center.snapped(to: gridPitch))
        // Pasted pieces of an exploded part form a new explosion of their own.
        var explosions: [UUID: UUID] = [:]
        let copies: [Part] = parts.map { part in
            var copy = part
            copy.id = UUID()
            copy.move(by: shift)
            if let group = copy.explodedFrom?.group {
                let fresh = explosions[group] ?? UUID()
                explosions[group] = fresh
                copy.explodedFrom?.group = fresh
            }
            // A copy is a new component: it needs its own reference number.
            copy.info?.index = nil
            copy.syncLabels()
            return copy
        }
        var numbered = copies
        numberNewParts(&numbered)
        mutatePage(actionName) { $0.parts.append(contentsOf: numbered) }
        selection = Set(numbered.map(\.id))
    }

    func deleteSelection() {
        guard !selection.isEmpty else { return }
        if let f = focusedSegment, selection == [f.part], deleteSegment(f.part, f.index) { return }
        let ids = selection
        mutatePage("Delete") { page in
            page.parts.removeAll { ids.contains($0.id) }
            page.tidyWires()
        }
        selection = []
    }

    /// Remove one segment of a wire, splitting it in two. Returns false for a
    /// single-segment wire, which is simply deleted.
    private func deleteSegment(_ id: UUID, _ index: Int) -> Bool {
        guard let part = page?.parts.first(where: { $0.id == id }), part.isPrimitive,
              part.items[0].kind == .wire, part.items[0].points.count > 2,
              part.items[0].points.indices.contains(index + 1) else { return false }
        let points = part.items[0].points
        let before = Array(points[0...index])
        let after = Array(points[(index + 1)...])
        mutatePage("Delete Wire Segment") { page in
            guard let i = page.parts.firstIndex(where: { $0.id == id }) else { return }
            var pieces: [Part] = []
            for run in [before, after] where run.count >= 2 {
                var piece = page.parts[i]
                if !pieces.isEmpty { piece.id = UUID() }
                piece.items[0].points = run
                pieces.append(piece)
            }
            page.parts.replaceSubrange(i...i, with: pieces)
            page.tidyWires()
        }
        selection = []
        return true
    }

    /// Centre of the selection. With pins or wires selected it is moved onto
    /// the grid, so 90° turns and flips keep pins on the grid.
    private var selectionCenter: CGPoint? {
        let parts = selectedParts
        let b = parts.reduce(CGRect.null) { $0.unionOrSelf($1.bounds) }
        guard !b.isNull else { return nil }
        // A lone net label turns about the point where it connects.
        if parts.count == 1, parts[0].items.count == 1, parts[0].items[0].kind == .netLabel {
            return parts[0].items[0].points[0]
        }
        return parts.contains { $0.hasPinsOrWires } ? b.center.snapped(to: gridPitch) : b.center
    }

    /// Rotate the selection anticlockwise about its centre (90° from the
    /// toolbar; the original Rotate button turned 45°).
    func rotateSelection(by angle: CGFloat = .pi / 2) {
        guard let c = selectionCenter else { return }
        let ids = selection
        mutatePage("Rotate") { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) { page.parts[i].rotate(by: angle, about: c) }
            page.tidyWires()
        }
    }

    /// Mirror the selection left to right about its centre.
    func flipSelection() {
        guard let c = selectionCenter else { return }
        let ids = selection
        mutatePage("Flip") { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) { page.parts[i].mirror(aboutX: c.x) }
            page.tidyWires()
        }
    }

    /// Switch selected shapes between outline and solid.
    func toggleFill() {
        let ids = selection
        let anyOutline = selectedParts.flatMap(\.items).contains { $0.canFill && !$0.filled }
        mutatePage(anyOutline ? "Fill" : "Outline") { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) {
                for j in page.parts[i].items.indices where page.parts[i].items[j].canFill {
                    page.parts[i].items[j].filled = anyOutline
                }
            }
        }
    }

    /// The selection is all the pieces of one exploded part.
    var selectionIsOneExplosion: Bool {
        let parts = selectedParts
        guard let group = parts.first?.explodedFrom?.group else { return false }
        return parts.allSatisfy { $0.explodedFrom?.group == group }
    }

    /// Group the selection. The pieces of an exploded part go back together
    /// as that part, keeping its details and library link.
    func groupSelection() {
        if selectionIsOneExplosion, let draft = partFromSelection() {
            replaceSelection(with: draft, link: draft.link, actionName: "Group")
            return
        }
        guard selection.count > 1 else { return }
        let ids = selection
        let group = Part(items: selectedParts.flatMap(\.items))
        mutatePage("Group") { page in
            page.parts.removeAll { ids.contains($0.id) }
            page.parts.append(group)
        }
        selection = [group.id]
    }

    /// Split parts into their pieces for editing. The pieces remember the
    /// part, so Group or Save as Library Part can put it back together.
    func explodeSelection() {
        let targets = selectedParts.filter { !$0.isPrimitive || $0.link != nil }
        guard !targets.isEmpty else { return }
        var newIDs = Set<UUID>()
        mutatePage("Explode") { page in
            for part in targets {
                guard let i = page.parts.firstIndex(where: { $0.id == part.id }) else { continue }
                let origin = (part.info != nil || part.link != nil)
                    ? ExplodedPart(group: UUID(), link: part.link, info: part.info) : nil
                let pieces = part.items.map { Part(items: [$0], explodedFrom: origin) }
                newIDs.formUnion(pieces.map(\.id))
                page.parts.replaceSubrange(i...i, with: pieces)
            }
        }
        selection = newIDs.union(selection.subtracting(targets.map(\.id)))
    }

    // MARK: - Library parts

    /// A part made from the selection: its drawing in library coordinates,
    /// where it sits on the sheet, and the library file it came from (if any).
    struct PartDraft {
        var definition: Part
        var link: LibraryLink
        var index: Int?
    }

    func partFromSelection() -> PartDraft? {
        let parts = selectedParts
        guard !parts.isEmpty else { return nil }
        var link: LibraryLink?
        var info: PartInfo?
        if selectionIsOneExplosion, let origin = parts.first?.explodedFrom {
            link = origin.link
            info = origin.info
        } else if parts.count == 1 {
            link = parts[0].link
            info = parts[0].info
        } else {
            info = parts.first { $0.info != nil }?.info
        }
        var placement = link ?? LibraryLink(path: "")
        var items = parts.flatMap(\.items).map { placement.unapply($0) }
        if link == nil {
            // A new part is stored centred on the origin, on the grid.
            let centre = Part(items: items).bounds.center.snapped(to: gridPitch)
            for i in items.indices { items[i].move(by: CGPoint.zero - centre) }
            placement.offset = centre
        }
        let index = info?.index
        var definition = Part(items: items, info: info)
        definition.info?.index = nil
        definition.syncLabels()
        return PartDraft(definition: definition, link: placement, index: index)
    }

    /// Swap the selection for one copy of `draft`, placed by `link`
    /// (an empty path means not linked to the library).
    func replaceSelection(with draft: PartDraft, link: LibraryLink, actionName: String) {
        var part = Part(items: draft.definition.items.map { link.apply($0) }, info: draft.definition.info,
                        link: link.path.isEmpty ? nil : link)
        part.info?.index = draft.index
        part.syncLabels()
        var numbered = [part]
        numberNewParts(&numbered)
        part = numbered[0]
        let ids = selection
        mutatePage(actionName) { page in
            let at = page.parts.firstIndex { ids.contains($0.id) } ?? page.parts.endIndex
            page.parts.removeAll { ids.contains($0.id) }
            page.parts.insert(part, at: min(at, page.parts.endIndex))
        }
        selection = [part.id]
    }

    /// Place a copy of a library part at `point` (on the grid), or in the
    /// middle of the view.
    func placeLibraryPart(_ definition: Part, path: String?, at point: CGPoint? = nil) {
        var link = LibraryLink(path: path ?? "", offset: point?.snapped(to: gridPitch) ?? visibleCenter)
        if let path { link.revision = LibraryViewController.revision(ofPath: path) }
        var part = Part(items: definition.items.map { link.apply($0) }, info: definition.info,
                        link: path == nil ? nil : link)
        part.info?.index = nil
        part.syncLabels()
        var numbered = [part]
        numberNewParts(&numbered)
        part = numbered[0]
        isWireMode = false
        mutatePage("Insert Part") { $0.parts.append(part) }
        selection = [part.id]
    }

    /// Number new parts from the next free reference: R?, R? → R1, R2.
    private func numberNewParts(_ parts: inout [Part]) {
        guard var used = document?.drawing.usedIndices else { return }
        parts.number(using: &used)
    }

    // MARK: - Dropping library parts

    /// The part being dragged in from the library, and its outline under the pointer.
    private var dropDefinition: (url: URL, part: Part)?
    private var dropPreview: [Primitive] = []

    private func partFile(in info: NSDraggingInfo) -> URL? {
        let urls = info.draggingPasteboard.readObjects(forClasses: [NSURL.self],
                                                       options: [.urlReadingFileURLsOnly: true]) as? [URL]
        return urls?.first { $0.pathExtension == LibraryViewController.partExtension }
    }

    private func loadDropDefinition(for url: URL) -> Part? {
        if let cached = dropDefinition, cached.url == url { return cached.part }
        guard let part = try? LibraryViewController.loadDefinition(at: url) else { return nil }
        dropDefinition = (url, part)
        return part
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        draggingUpdated(sender)
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard let url = partFile(in: sender), let definition = loadDropDefinition(for: url) else { return [] }
        let at = convert(sender.draggingLocation, from: nil).snapped(to: gridPitch)
        let link = LibraryLink(path: "", offset: at)
        dropPreview = definition.items.map { link.apply($0) }
        needsDisplay = true
        return .copy
    }

    override func draggingExited(_ sender: NSDraggingInfo?) { clearDropPreview() }

    override func draggingEnded(_ sender: NSDraggingInfo) { clearDropPreview() }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        guard let url = partFile(in: sender), let definition = loadDropDefinition(for: url) else { return false }
        if textEdit != nil { finishTextEdit(commit: true) }
        placeLibraryPart(definition, path: LibraryViewController.relativePath(of: url),
                         at: convert(sender.draggingLocation, from: nil))
        clearDropPreview()
        window?.makeFirstResponder(self)
        return true
    }

    private func clearDropPreview() {
        guard !dropPreview.isEmpty || dropDefinition != nil else { return }
        dropPreview = []
        dropDefinition = nil
        needsDisplay = true
    }

    func applyLineWidth(_ width: CGFloat) {
        let ids = selection
        guard !ids.isEmpty else { return }
        mutatePage("Line Width", coalescing: true) { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) {
                for j in page.parts[i].items.indices { page.parts[i].items[j].lineWidth = width }
            }
        }
    }

    func applyColor(_ color: RGBA) {
        let ids = selection
        guard !ids.isEmpty else { return }
        mutatePage("Colour", coalescing: true) { page in
            for i in page.parts.indices where ids.contains(page.parts[i].id) {
                for j in page.parts[i].items.indices { page.parts[i].items[j].color = color }
            }
        }
    }

    // MARK: - Editing text in place

    /// Double-click: edit the words under the pointer in place, whether a
    /// text, a net label, a pin's name or number, or a part's reference,
    /// value or name label. Returns false when there is nothing to edit
    /// there, so the caller can show the part's details instead.
    private func beginEditing(partID id: UUID, at p: CGPoint) -> Bool {
        guard let part = page?.parts.first(where: { $0.id == id }), !part.items.isEmpty else { return false }
        let i = part.items.indices.min { part.items[$0].distance(to: p) < part.items[$1].distance(to: p) } ?? 0
        let item = part.items[i]

        switch item.kind {
        case .text:
            if let field = item.field {
                let info = part.info ?? PartInfo()
                startTextEdit(id, i, .text, info.text(for: field)) { [weak self] value in
                    self?.setField(field, of: id, to: value)
                }
            } else {
                startTextEdit(id, i, .text, item.text) { [weak self] value in
                    self?.editItem(id, i, "Edit Text") { $0.text = value }
                }
            }
        case .netLabel:
            startTextEdit(id, i, .text, item.text) { [weak self] value in
                let name = value.trimmingCharacters(in: .whitespaces)
                guard !name.isEmpty else { return }
                self?.editItem(id, i, "Rename Net") { $0.text = name }
            }
        case .pin:
            let labels = item.pinLayout.labels
            // labels[0] is the number; labels[1], if there, the name.
            let editingName = labels.count > 1 && p.distance(to: labels[1].center) < p.distance(to: labels[0].center)
            if editingName {
                startTextEdit(id, i, .pinName, item.text) { [weak self] value in
                    self?.editItem(id, i, "Change Pin Name") { $0.text = value.trimmingCharacters(in: .whitespaces) }
                }
            } else {
                startTextEdit(id, i, .pinNumber, "\(item.number)") { [weak self] value in
                    guard let number = Int(value.trimmingCharacters(in: .whitespaces)) else { return }
                    self?.editItem(id, i, "Change Pin Number") { $0.number = number }
                }
            }
        default:
            return false
        }
        return true
    }

    private func editItem(_ id: UUID, _ index: Int, _ actionName: String, _ change: (inout Primitive) -> Void) {
        mutatePage(actionName) { page in
            guard let p = page.parts.firstIndex(where: { $0.id == id }), page.parts[p].items.indices.contains(index) else { return }
            change(&page.parts[p].items[index])
        }
    }

    /// Set a part field from its label. A reference like "R12" or "R?" sets
    /// the prefix and number.
    private func setField(_ field: LabelField, of id: UUID, to value: String) {
        let text = value.trimmingCharacters(in: .whitespaces)
        mutatePage("Change \(field.title)") { page in
            guard let p = page.parts.firstIndex(where: { $0.id == id }) else { return }
            var info = page.parts[p].info ?? PartInfo()
            switch field {
            case .reference:
                guard let reference = PartInfo.parseReference(text) else { return }
                info.prefix = reference.prefix
                info.index = reference.index
            case .value: info.value = text
            case .name: info.name = text
            case .footprint: info.footprint = text
            }
            page.parts[p].info = info
            page.parts[p].syncLabels()
        }
    }

    /// Text being edited directly on the sheet.
    private struct TextEdit {
        enum Target { case text, pinName, pinNumber }
        var part: UUID
        var item: Int
        var target: Target
        var buffer: [Character]
        var caret: Int
        /// Everything selected: the next character typed replaces it all.
        var allSelected = true
        var commit: (String) -> Void

        var string: String { String(buffer) }
    }

    private var textEdit: TextEdit?

    private func startTextEdit(_ id: UUID, _ index: Int, _ target: TextEdit.Target, _ text: String,
                               commit: @escaping (String) -> Void) {
        finishTextEdit(commit: true)
        textEdit = TextEdit(part: id, item: index, target: target, buffer: Array(text), caret: text.count, commit: commit)
        window?.makeFirstResponder(self)
        needsDisplay = true
    }

    /// Stop editing, saving the text when `commit` is true.
    func finishTextEdit(commit: Bool) {
        guard let edit = textEdit else { return }
        textEdit = nil
        needsDisplay = true
        if commit { edit.commit(edit.string) }
    }

    /// The item as it should be drawn: with the text being typed, if it is
    /// the one being edited.
    private func displayed(_ item: Primitive, part: UUID, index: Int) -> Primitive {
        guard let edit = textEdit, edit.part == part, edit.item == index else { return item }
        var shown = item
        switch edit.target {
        case .text:
            shown.text = edit.string
        case .pinName:
            shown.text = edit.string
            shown.nameHidden = nil
        case .pinNumber:
            shown.number = Int(edit.string) ?? item.number
        }
        return shown
    }

    /// Selection highlight and caret for the text being edited.
    private func drawTextEdit(page: Page, px: CGFloat) {
        guard let edit = textEdit, let part = page.parts.first(where: { $0.id == edit.part }),
              part.items.indices.contains(edit.item) else { return }
        let item = displayed(part.items[edit.item], part: edit.part, index: edit.item)

        let glyphs: [Primitive.Glyph]
        var perCharacter = true
        var fontSize = Primitive.textFontSize
        switch edit.target {
        case .text where item.kind == .netLabel:
            glyphs = item.netLabelGlyphs
            fontSize = Primitive.netLabelFontSize
        case .text:
            glyphs = item.textGlyphs
        case .pinName:
            let labels = item.pinLayout.labels
            glyphs = labels.count > 1 ? [labels[1]] : []
            perCharacter = false
            fontSize = Primitive.pinFontSize
        case .pinNumber:
            glyphs = Array(item.pinLayout.labels.prefix(1))
            perCharacter = false
            fontSize = Primitive.pinFontSize
        }

        if edit.allSelected && !edit.buffer.isEmpty {
            NSColor.selectedTextBackgroundColor.withAlphaComponent(0.6).setFill()
            for g in glyphs { g.outline.fill() }
        }

        // Caret: a line across the text at the insertion point.
        let base: CGPoint
        let rotation: CGFloat
        let height: CGFloat
        if let g = perCharacter ? (edit.caret < glyphs.count ? Optional(glyphs[edit.caret]) : glyphs.last) : glyphs.first {
            let dir = CGPoint(x: cos(g.rotation), y: sin(g.rotation))
            if perCharacter {
                base = edit.caret < glyphs.count ? g.center - dir * (g.size.width / 2) : g.center + dir * (g.size.width / 2)
            } else {
                let attrs = Primitive.textAttributes(size: fontSize)
                let before = (String(edit.buffer.prefix(edit.caret)) as NSString).size(withAttributes: attrs).width
                base = g.center - dir * (g.size.width / 2) + dir * before
            }
            rotation = g.rotation
            height = g.size.height
        } else {
            // Nothing typed yet: put the caret where the text will start.
            switch item.kind {
            case .netLabel: base = item.points[0] + CGPoint(x: 1, y: fontSize * 0.7)
            case .pin: base = item.pinEnd + CGPoint(polarRadius: 1.5, angle: item.angle)
            default: base = item.radius < 0.5 ? item.points[0] : item.textAnchor
            }
            rotation = 0
            height = fontSize * 1.2
        }
        let up = CGPoint(x: -sin(rotation), y: cos(rotation))
        let caret = NSBezierPath()
        caret.lineWidth = max(0.3, 1.5 * px)
        caret.move(to: base - up * (height / 2))
        caret.line(to: base + up * (height / 2))
        NSColor.controlAccentColor.setStroke()
        caret.stroke()
    }

    // MARK: Typing (sent by interpretKeyEvents while editing)

    private func editBuffer(_ change: (inout TextEdit) -> Void) {
        guard var edit = textEdit else { return }
        change(&edit)
        edit.caret = min(max(edit.caret, 0), edit.buffer.count)
        textEdit = edit
        needsDisplay = true
    }

    private func insert(_ text: String) {
        editBuffer { edit in
            if edit.allSelected {
                edit.buffer = []
                edit.caret = 0
                edit.allSelected = false
            }
            let characters = Array(text.filter { $0 != "\n" && $0 != "\r" })
            if edit.target == .pinNumber && !characters.allSatisfy({ $0.isNumber }) { return }
            edit.buffer.insert(contentsOf: characters, at: edit.caret)
            edit.caret += characters.count
        }
    }

    override func insertText(_ insertString: Any) {
        guard textEdit != nil else { return super.insertText(insertString) }
        if let s = insertString as? String {
            insert(s)
        } else if let s = insertString as? NSAttributedString {
            insert(s.string)
        }
    }

    override func deleteBackward(_ sender: Any?) {
        editBuffer { edit in
            if edit.allSelected {
                edit.buffer = []
                edit.allSelected = false
            } else if edit.caret > 0 {
                edit.buffer.remove(at: edit.caret - 1)
                edit.caret -= 1
            }
        }
    }

    override func deleteForward(_ sender: Any?) {
        editBuffer { edit in
            if edit.allSelected {
                edit.buffer = []
                edit.allSelected = false
            } else if edit.caret < edit.buffer.count {
                edit.buffer.remove(at: edit.caret)
            }
        }
    }

    override func moveLeft(_ sender: Any?) {
        editBuffer { edit in
            edit.caret = edit.allSelected ? 0 : edit.caret - 1
            edit.allSelected = false
        }
    }

    override func moveRight(_ sender: Any?) {
        editBuffer { edit in
            edit.caret = edit.allSelected ? edit.buffer.count : edit.caret + 1
            edit.allSelected = false
        }
    }

    override func moveToBeginningOfLine(_ sender: Any?) {
        editBuffer { edit in
            edit.caret = 0
            edit.allSelected = false
        }
    }

    override func moveToEndOfLine(_ sender: Any?) {
        editBuffer { edit in
            edit.caret = edit.buffer.count
            edit.allSelected = false
        }
    }

    override func moveUp(_ sender: Any?) { moveToBeginningOfLine(sender) }
    override func moveDown(_ sender: Any?) { moveToEndOfLine(sender) }
    override func insertNewline(_ sender: Any?) { finishTextEdit(commit: true) }
    override func insertTab(_ sender: Any?) { finishTextEdit(commit: true) }

    override func cancelOperation(_ sender: Any?) {
        if textEdit != nil {
            finishTextEdit(commit: false)
        } else {
            super.cancelOperation(sender)
        }
    }

    /// The single selected part, for the part details panel.
    var singleSelectedPart: Part? {
        let parts = selectedParts
        return parts.count == 1 ? parts[0] : nil
    }

    /// Change the single selected part (from the part details panel).
    func updateSelectedPart(_ actionName: String, _ change: (inout Part) -> Void) {
        guard selection.count == 1, let id = selection.first else { return }
        mutatePage(actionName, coalescing: true) { page in
            if let i = page.parts.firstIndex(where: { $0.id == id }) { change(&page.parts[i]) }
        }
    }

    // MARK: - Edit menu

    @objc func copy(_ sender: Any?) {
        if let edit = textEdit {
            NSPasteboard.general.clearContents()
            _ = NSPasteboard.general.setString(edit.allSelected ? edit.string : "", forType: .string)
            return
        }
        let parts = selectedParts
        guard !parts.isEmpty, let data = try? JSONEncoder().encode(parts) else { return }
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setData(data, forType: Self.partsPasteboardType)
    }

    @objc func cut(_ sender: Any?) {
        if textEdit != nil {
            copy(sender)
            if textEdit?.allSelected == true { deleteBackward(sender) }
            return
        }
        copy(sender)
        deleteSelection()
    }

    @objc func paste(_ sender: Any?) {
        if textEdit != nil {
            if let text = NSPasteboard.general.string(forType: .string) { insert(text) }
            return
        }
        guard let data = NSPasteboard.general.data(forType: Self.partsPasteboardType),
              let parts = try? JSONDecoder().decode([Part].self, from: data) else { return }
        // Beside the originals when they're in view (copying within a sheet);
        // otherwise, as when pasting from another page or document, in the
        // middle of the view.
        let original = parts.reduce(CGRect.null) { $0.unionOrSelf($1.bounds) }
        let nearby = visibleRect.intersects(original)
        insert(parts: parts, offset: nearby ? CGPoint(x: gridPitch, y: -gridPitch) : nil, actionName: "Paste")
    }

    @objc func delete(_ sender: Any?) {
        deleteSelection()
    }

    override func selectAll(_ sender: Any?) {
        if textEdit != nil {
            editBuffer { $0.allSelected = true }
            return
        }
        selection = Set(page?.parts.map(\.id) ?? [])
        needsDisplay = true
    }

    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        switch menuItem.action {
        case #selector(copy(_:)), #selector(cut(_:)):
            return textEdit.map { $0.allSelected && !$0.buffer.isEmpty } ?? !selection.isEmpty
        case #selector(delete(_:)):
            return textEdit == nil && !selection.isEmpty
        case #selector(paste(_:)):
            if textEdit != nil { return NSPasteboard.general.string(forType: .string) != nil }
            return NSPasteboard.general.availableType(from: [Self.partsPasteboardType]) != nil
        case #selector(selectAll(_:)):
            return !(page?.parts.isEmpty ?? true)
        default:
            return true
        }
    }
}
