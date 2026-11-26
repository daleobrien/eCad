//
//  BoardInspector.swift
//  eCad
//
//  The details panel for things on the PCB: a footprint's footprint name,
//  side (top or bottom), rotation and position; a track's layer and width;
//  a via's size. Several selected at once can be changed together.
//

import AppKit

final class BoardInspectorView: NSView {
    /// Apply a change to the drawing as one undoable step.
    var onEdit: ((String, (inout Drawing) -> Void) -> Void)?

    private var placementIDs: Set<UUID> = []
    private var partIDs: Set<UUID> = []
    private var trackIDs: Set<UUID> = []
    private var viaIDs: Set<UUID> = []

    private let footprint = NSComboBox()
    private let side = NSPopUpButton()
    private let rotation = NSComboBox()
    private let xField = NSTextField()
    private let yField = NSTextField()
    private let layerPopUp = NSPopUpButton()
    private let width = NSTextField()
    private let viaSize = NSTextField()
    private let viaDrill = NSTextField()
    private let areaWidth = NSTextField()
    private let areaHeight = NSTextField()
    private let boardWidth = NSTextField()
    private let boardHeight = NSTextField()
    private let scalePopUp = NSPopUpButton()
    private let trackWidth = NSTextField()
    private let clearance = NSTextField()
    private let layerCount = NSPopUpButton()
    private let thickness = NSPopUpButton()
    private let copperWeight = NSPopUpButton()
    private let maskColour = NSPopUpButton()
    private let finish = NSPopUpButton()
    /// The board's copper layers, top first, as listed in the layer pop-up.
    private var stack: [CopperLayer] = [.top, .bottom]
    private var grid = NSGridView()

    private static let thicknesses: [CGFloat] = [0.6, 0.8, 1.0, 1.2, 1.6, 2.0]
    private static let weights = ["1 oz", "2 oz"]
    private static let colours = ["Green", "Black", "White", "Blue", "Red", "Yellow", "Purple"]
    private static let finishes = ["HASL (lead free)", "HASL", "ENIG"]

    private static let scales: [CGFloat] = [1, 2, 3, 4, 5, 10]

    private enum Row: Int {
        case footprint, side, rotation, x, y, layer, width, viaSize, viaDrill
        case areaWidth, areaHeight, scale
        case boardWidth, boardHeight, trackWidth, clearance
        case layerCount, thickness, copperWeight, maskColour, finish

        /// The board area's own panel: its size and the scale it is drawn at.
        static let areaRows: [Row] = [.areaWidth, .areaHeight, .scale]
        /// The PCB's panel: the board's size and make-up, and routing rules.
        static let pcbRows: [Row] = [.boardWidth, .boardHeight, .trackWidth, .clearance,
                                     .layerCount, .thickness, .copperWeight, .maskColour, .finish]
        static let allBoardRows: [Row] = areaRows + pcbRows
    }

    init() {
        super.init(frame: .zero)
        side.addItems(withTitles: ["Top", "Bottom"])
        layerPopUp.addItems(withTitles: ["Top", "Bottom"])
        rotation.addItems(withObjectValues: ["0", "90", "180", "270"])
        footprint.numberOfVisibleItems = 14
        footprint.completes = true
        for (control, action) in [(footprint, #selector(footprintChanged(_:))), (rotation, #selector(rotationChanged(_:))),
                                  (xField, #selector(positionChanged(_:))), (yField, #selector(positionChanged(_:))),
                                  (width, #selector(widthChanged(_:))), (viaSize, #selector(viaChanged(_:))),
                                  (viaDrill, #selector(viaChanged(_:)))] as [(NSTextField, Selector)] {
            control.target = self
            control.action = action
        }
        side.target = self
        side.action = #selector(sideChanged(_:))
        for s in Self.scales { scalePopUp.addItem(withTitle: String(format: "%g:1", Double(s))) }
        layerCount.addItems(withTitles: ["2 layers", "4 layers"])
        thickness.addItems(withTitles: Self.thicknesses.map { String(format: "%g mm", Double($0)) })
        copperWeight.addItems(withTitles: Self.weights)
        maskColour.addItems(withTitles: Self.colours)
        finish.addItems(withTitles: Self.finishes)
        for popUp in [layerCount, thickness, copperWeight, maskColour, finish] {
            popUp.target = self
            popUp.action = #selector(makeUpChanged(_:))
        }
        scalePopUp.target = self
        scalePopUp.action = #selector(scaleChanged(_:))
        for field in [areaWidth, areaHeight] as [NSTextField] {
            field.isEditable = false
            field.isSelectable = false
            field.widthAnchor.constraint(equalToConstant: 80).isActive = true
        }
        for (field, action) in [(boardWidth, #selector(boardSizeChanged(_:))), (boardHeight, #selector(boardSizeChanged(_:))),
                                (trackWidth, #selector(rulesChanged(_:))), (clearance, #selector(rulesChanged(_:)))] {
            field.target = self
            field.action = action
            field.widthAnchor.constraint(equalToConstant: 80).isActive = true
        }
        layerPopUp.target = self
        layerPopUp.action = #selector(layerChanged(_:))
        for field in [xField, yField, width, viaSize, viaDrill, rotation] as [NSTextField] {
            field.widthAnchor.constraint(equalToConstant: 80).isActive = true
        }
        func label(_ s: String) -> NSTextField { NSTextField(labelWithString: s) }
        grid = NSGridView(views: [
            [label("Footprint"), footprint],
            [label("Side"), side],
            [label("Rotation (°)"), rotation],
            [label("X (mm)"), xField],
            [label("Y (mm)"), yField],
            [label("Layer"), layerPopUp],
            [label("Width (mm)"), width],
            [label("Via size (mm)"), viaSize],
            [label("Drill (mm)"), viaDrill],
            [label("Board width (mm)"), areaWidth],
            [label("Board height (mm)"), areaHeight],
            [label("Drawn at"), scalePopUp],
            [label("PCB width (mm)"), boardWidth],
            [label("PCB height (mm)"), boardHeight],
            [label("Track width (mm)"), trackWidth],
            [label("Clearance (mm)"), clearance],
            [label("Copper layers"), layerCount],
            [label("Thickness"), thickness],
            [label("Copper weight"), copperWeight],
            [label("Solder mask"), maskColour],
            [label("Surface finish"), finish],
        ])
        grid.column(at: 0).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        grid.rowSpacing = 6
        grid.columnSpacing = 8
        grid.translatesAutoresizingMaskIntoConstraints = false
        addSubview(grid)
        NSLayoutConstraint.activate([
            grid.topAnchor.constraint(equalTo: topAnchor),
            grid.leadingAnchor.constraint(equalTo: leadingAnchor),
            grid.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            grid.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("BoardInspectorView is created in code")
    }

    private func showRow(_ row: Row, _ shown: Bool) { grid.row(at: row.rawValue).isHidden = !shown }

    private static func mm(_ v: CGFloat) -> String { String(format: "%g", (Double(v) * 1000).rounded() / 1000) }

    /// The PCB itself: its size and make-up, and the routing rules.
    func showBoard(_ board: Board) -> String {
        placementIDs = []
        trackIDs = []
        viaIDs = []
        for row in [Row.footprint, .side, .rotation, .x, .y, .layer, .width, .viaSize, .viaDrill] + Row.areaRows {
            showRow(row, false)
        }
        for row in Row.pcbRows { showRow(row, true) }
        layerCount.selectItem(at: board.layerCount >= 4 ? 1 : 0)
        thickness.selectItem(at: Self.thicknesses.firstIndex(where: { abs($0 - board.thickness) < 0.01 }) ?? 4)
        copperWeight.selectItem(withTitle: board.copperWeight)
        maskColour.selectItem(withTitle: board.maskColour)
        finish.selectItem(withTitle: board.finish)
        func set(_ field: NSTextField, _ value: CGFloat) {
            if field.currentEditor() == nil { field.stringValue = Self.mm(value) }
        }
        let size = board.outlineBounds.size
        set(boardWidth, size.width)
        set(boardHeight, size.height)
        set(trackWidth, board.trackWidth)
        set(clearance, board.clearance)
        return "PCB"
    }

    /// The board area on the sheet: its size and the scale the PCB is drawn at.
    func showArea(_ board: Board) -> String {
        placementIDs = []
        trackIDs = []
        viaIDs = []
        for row in [Row.footprint, .side, .rotation, .x, .y, .layer, .width, .viaSize, .viaDrill] + Row.pcbRows {
            showRow(row, false)
        }
        for row in Row.areaRows { showRow(row, true) }
        let size = board.content.size
        if areaWidth.currentEditor() == nil { areaWidth.stringValue = Self.mm(size.width) }
        if areaHeight.currentEditor() == nil { areaHeight.stringValue = Self.mm(size.height) }
        scalePopUp.selectItem(at: Self.scales.firstIndex(of: board.scale) ?? 1)
        return "Board area"
    }

    /// Fill in the panel; returns a title for it.
    func show(placements: [BoardPlacement], tracks: [Track], vias: [Via], drawing: Drawing) -> String {
        for row in Row.allBoardRows { showRow(row, false) }
        stack = drawing.boardPageIndex.flatMap { drawing.pages[$0].board?.layers } ?? [.top, .bottom]
        if layerPopUp.numberOfItems != stack.count {
            layerPopUp.removeAllItems()
            layerPopUp.addItems(withTitles: stack.map(\.title))
        }
        placementIDs = Set(placements.map(\.id))
        partIDs = Set(placements.map(\.part))
        trackIDs = Set(tracks.map(\.id))
        viaIDs = Set(vias.map(\.id))
        var references: [UUID: String] = [:]
        for part in drawing.boardParts { references[part.id] = part.info?.reference }

        let names = FootprintLibrary.names()
        if footprint.numberOfItems != names.count {
            footprint.removeAllItems()
            footprint.addItems(withObjectValues: names)
        }
        func same<T: Equatable>(_ values: [T]) -> T? { values.allSatisfy { $0 == values.first } ? values.first : nil }
        func set(_ field: NSTextField, _ value: String?) {
            if field.currentEditor() == nil { field.stringValue = value ?? "" }
        }

        let hasPlacements = !placements.isEmpty
        for row in [Row.footprint, .side, .rotation] { showRow(row, hasPlacements) }
        showRow(.x, placements.count == 1)
        showRow(.y, placements.count == 1)
        set(footprint, same(placements.map(\.footprint)))
        if let s = same(placements.map(\.isBottom)) { side.selectItem(at: s ? 1 : 0) } else { side.select(nil) }
        func degrees(_ p: BoardPlacement) -> Int {
            let d = Double(p.rotation) * 180 / .pi
            return Int(((d.truncatingRemainder(dividingBy: 360) + 360).truncatingRemainder(dividingBy: 360)).rounded()) % 360
        }
        set(rotation, same(placements.map(degrees)).map { String($0) })
        set(xField, placements.first.map { Self.mm($0.offset.x) })
        set(yField, placements.first.map { Self.mm($0.offset.y) })

        showRow(.layer, !tracks.isEmpty)
        showRow(.width, !tracks.isEmpty)
        if let l = same(tracks.map(\.layer)), let i = stack.firstIndex(of: l) { layerPopUp.selectItem(at: i) } else { layerPopUp.select(nil) }
        set(width, same(tracks.map(\.width)).map(Self.mm))

        showRow(.viaSize, !vias.isEmpty)
        showRow(.viaDrill, !vias.isEmpty)
        set(viaSize, same(vias.map(\.diameter)).map(Self.mm))
        set(viaDrill, same(vias.map(\.drill)).map(Self.mm))

        let count = placements.count + tracks.count + vias.count
        if count > 1 { return "\(count) PCB items selected" }
        if let p = placements.first { return "\(references[p.part] ?? "?") on the PCB" }
        if let t = tracks.first { return "Track on the \(t.layer.title.lowercased()) layer" }
        return "Via"
    }

    // MARK: - Edits

    private func editBoard(_ name: String, _ body: (inout Board) -> Void) {
        onEdit?(name, { drawing in
            guard let b = drawing.boardPageIndex, var board = drawing.pages[b].board else { return }
            body(&board)
            drawing.pages[b].board = board
        })
    }

    @objc private func footprintChanged(_ sender: NSComboBox) {
        let name = sender.stringValue.trimmingCharacters(in: .whitespaces)
        guard !name.isEmpty else { return }
        let placements = placementIDs, parts = partIDs
        // The part's Footprint field changes too, so Update PCB keeps it.
        onEdit?("Change Footprint", { drawing in
            for p in drawing.pages.indices {
                for i in drawing.pages[p].parts.indices where parts.contains(drawing.pages[p].parts[i].id) {
                    drawing.pages[p].parts[i].info?.footprint = name
                }
                guard var board = drawing.pages[p].board else { continue }
                for i in board.placements.indices where placements.contains(board.placements[i].id) {
                    board.placements[i].footprint = name
                }
                drawing.pages[p].board = board
            }
        })
    }

    @objc private func sideChanged(_ sender: NSPopUpButton) {
        let bottom = sender.indexOfSelectedItem == 1
        let ids = placementIDs
        editBoard(bottom ? "Move to Bottom" : "Move to Top") { board in
            for i in board.placements.indices where ids.contains(board.placements[i].id) {
                board.placements[i].side = bottom ? .bottom : nil
            }
        }
    }

    @objc private func rotationChanged(_ sender: NSTextField) {
        guard let degrees = Double(sender.stringValue.trimmingCharacters(in: .whitespaces)) else { return }
        let ids = placementIDs
        editBoard("Rotate") { board in
            for i in board.placements.indices where ids.contains(board.placements[i].id) {
                board.placements[i].rotation = CGFloat(degrees) * .pi / 180
            }
        }
    }

    @objc private func positionChanged(_ sender: NSTextField) {
        guard let x = Double(xField.stringValue), let y = Double(yField.stringValue) else { return }
        let ids = placementIDs
        editBoard("Move Footprint") { board in
            for i in board.placements.indices where ids.contains(board.placements[i].id) {
                board.placements[i].offset = CGPoint(x: x, y: y)
            }
        }
    }

    @objc private func layerChanged(_ sender: NSPopUpButton) {
        guard stack.indices.contains(sender.indexOfSelectedItem) else { return }
        let layer = stack[sender.indexOfSelectedItem]
        let ids = trackIDs
        editBoard("Change Layer") { board in
            for i in board.tracks.indices where ids.contains(board.tracks[i].id) { board.tracks[i].layer = layer }
        }
    }

    @objc private func widthChanged(_ sender: NSTextField) {
        guard let w = Double(sender.stringValue), w > 0 else { return }
        let ids = trackIDs
        editBoard("Track Width") { board in
            for i in board.tracks.indices where ids.contains(board.tracks[i].id) { board.tracks[i].width = CGFloat(w) }
        }
    }

    /// A new width or height stretches the board's shape to fit.
    @objc private func boardSizeChanged(_ sender: NSTextField) {
        guard let w = Double(boardWidth.stringValue), let h = Double(boardHeight.stringValue) else { return }
        let size = CGSize(width: min(max(w, 5), 500), height: min(max(h, 5), 500))
        editBoard("PCB Size") { board in
            let b = board.outlineBounds
            guard b.width > 0, b.height > 0, size != b.size else { return }
            board.outline = board.outline.map {
                CGPoint(x: b.minX + ($0.x - b.minX) * size.width / b.width, y: b.minY + ($0.y - b.minY) * size.height / b.height)
            }
        }
    }

    @objc private func scaleChanged(_ sender: NSPopUpButton) {
        let scale = Self.scales[max(0, sender.indexOfSelectedItem)]
        editBoard("PCB Scale") { $0.scale = scale }
    }

    @objc private func rulesChanged(_ sender: NSTextField) {
        let w = Double(trackWidth.stringValue), c = Double(clearance.stringValue)
        editBoard("PCB Rules") { board in
            if let w, w > 0 { board.trackWidth = min(CGFloat(w), 5) }
            if let c, c > 0 { board.clearance = min(CGFloat(c), 5) }
        }
    }

    /// Layers, thickness, copper, mask and finish. Going from 4 layers to 2
    /// removes the tracks and fills on the inner layers (Undo brings them back).
    @objc private func makeUpChanged(_ sender: NSPopUpButton) {
        let count = layerCount.indexOfSelectedItem == 1 ? 4 : 2
        let thick = Self.thicknesses[max(0, thickness.indexOfSelectedItem)]
        let weight = copperWeight.titleOfSelectedItem ?? "1 oz"
        let colour = maskColour.titleOfSelectedItem ?? "Green"
        let surface = finish.titleOfSelectedItem ?? Self.finishes[0]
        editBoard(sender === layerCount ? "Copper Layers" : "PCB Make-up") { board in
            board.layerCount = count
            let kept = Set(board.layers)
            board.tracks.removeAll { !kept.contains($0.layer) }
            board.zones.removeAll { !kept.contains($0.layer) }
            board.thickness = thick
            board.copperWeight = weight
            board.maskColour = colour
            board.finish = surface
        }
    }

    @objc private func viaChanged(_ sender: NSTextField) {
        let size = Double(viaSize.stringValue), drill = Double(viaDrill.stringValue)
        let ids = viaIDs
        editBoard("Via Size") { board in
            for i in board.vias.indices where ids.contains(board.vias[i].id) {
                if let size, size > 0 { board.vias[i].diameter = CGFloat(size) }
                if let drill, drill > 0 { board.vias[i].drill = CGFloat(drill) }
            }
        }
    }
}
