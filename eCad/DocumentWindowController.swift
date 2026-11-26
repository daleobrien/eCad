//
//  DocumentWindowController.swift
//  eCad
//
//  The window: library sidebar (the old drawer), page tabs along the bottom,
//  and the customisable toolbar from OSController.
//

import AppKit
import UniformTypeIdentifiers

final class DocumentWindowController: NSWindowController, NSToolbarDelegate, NSTabViewDelegate, NSMenuItemValidation,
                                      NSToolbarItemValidation {
    private weak var ecadDocument: Document?
    private let splitViewController = NSSplitViewController()
    private let libraryController = LibraryViewController()
    private var sidebarItem: NSSplitViewItem?
    private let inspectorController = PartInspectorViewController()
    private var inspectorItem: NSSplitViewItem?
    private let tabView = NSTabView(frame: NSRect(x: 0, y: 0, width: 900, height: 640))
    private var sheets: [SheetView] = []
    private var isReloading = false
    private var observers: [NSObjectProtocol] = []

    private let widthField = NSTextField()
    private let colorWell = NSColorWell(style: .minimal)
    private var inkWidth: CGFloat = 0.5
    private var inkColor = RGBA.defaultInk

    private var currentSheet: SheetView? {
        guard let item = tabView.selectedTabViewItem else { return nil }
        let i = tabView.indexOfTabViewItem(item)
        return sheets.indices.contains(i) ? sheets[i] : nil
    }

    /// The PCB on this page, when it is the one being worked in.
    private var currentBoard: BoardView? {
        guard let board = currentSheet?.boardView, window?.firstResponder === board else { return nil }
        return board
    }

    init(document: Document) {
        ecadDocument = document
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1200, height: 800),
                              styleMask: [.titled, .closable, .miniaturizable, .resizable],
                              backing: .buffered, defer: false)
        window.minSize = NSSize(width: 640, height: 420)
        super.init(window: window)

        setUpContent()
        setUpToolbar()
        window.setContentSize(NSSize(width: 1200, height: 800))
        window.center()
        _ = window.setFrameAutosaveName("eCadDocumentWindow")

        document.onChange = { [weak self] in self?.reloadPages() }
        reloadPages()
    }

    required init?(coder: NSCoder) {
        fatalError("DocumentWindowController is created in code")
    }

    // MARK: - Layout

    private func setUpContent() {
        let sidebar = NSSplitViewItem(sidebarWithViewController: libraryController)
        sidebar.minimumThickness = 180
        sidebar.maximumThickness = 400
        sidebar.canCollapse = true
        sidebar.isCollapsed = true
        sidebarItem = sidebar

        tabView.tabViewType = .bottomTabsBezelBorder
        tabView.delegate = self
        let main = NSViewController()
        main.view = tabView

        inspectorController.onEdit = { [weak self] actionName, change in
            self?.currentSheet?.updateSelectedPart(actionName, change)
        }
        inspectorController.onBoardEdit = { [weak self] actionName, change in
            self?.ecadDocument?.perform(actionName) { change(&$0) }
        }
        let inspector = NSSplitViewItem(inspectorWithViewController: inspectorController)
        inspector.minimumThickness = 280
        inspector.maximumThickness = 420
        inspector.canCollapse = true
        inspector.isCollapsed = true
        inspectorItem = inspector

        splitViewController.addSplitViewItem(sidebar)
        splitViewController.addSplitViewItem(NSSplitViewItem(viewController: main))
        splitViewController.addSplitViewItem(inspector)
        window?.contentViewController = splitViewController
    }

    private func makeScrollView(for sheet: SheetView) -> NSScrollView {
        let scrollView = NSScrollView(frame: tabView.contentRect)
        scrollView.contentView = CenteringClipView()
        scrollView.hasHorizontalScroller = true
        scrollView.hasVerticalScroller = true
        scrollView.autohidesScrollers = true
        scrollView.allowsMagnification = true
        scrollView.minMagnification = 0.05
        scrollView.maxMagnification = 64
        scrollView.backgroundColor = NSColor(white: 0.78, alpha: 1)
        scrollView.drawsBackground = true
        scrollView.documentView = sheet

        let center = NotificationCenter.default
        scrollView.contentView.postsFrameChangedNotifications = true
        observers.append(center.addObserver(forName: NSView.frameDidChangeNotification, object: scrollView.contentView,
                                            queue: .main) { [weak sheet] _ in
            MainActor.assumeIsolated {
                if let sheet, sheet.fitsToWindow { sheet.zoomToFit() }
            }
        })
        observers.append(center.addObserver(forName: NSScrollView.didEndLiveMagnifyNotification, object: scrollView,
                                            queue: .main) { [weak sheet] _ in
            MainActor.assumeIsolated { sheet?.fitsToWindow = false }
        })
        return scrollView
    }

    /// Rebuild the page tabs when pages are added or removed, otherwise just
    /// refresh names and redraw.
    private func reloadPages() {
        guard let doc = ecadDocument else { return }
        let pages = doc.drawing.pages
        if sheets.count != pages.count {
            isReloading = true
            let selected = min(max(doc.currentPageIndex, 0), pages.count - 1)
            while tabView.numberOfTabViewItems > 0 {
                tabView.removeTabViewItem(tabView.tabViewItem(at: 0))
            }
            sheets = []
            for observer in observers { NotificationCenter.default.removeObserver(observer) }
            observers = []
            for (i, page) in pages.enumerated() {
                let sheet = SheetView(document: doc, pageIndex: i)
                sheet.inkColor = inkColor
                sheet.inkWidth = inkWidth
                sheet.onSelectionChange = { [weak self, weak sheet] in
                    if let sheet { self?.selectionChanged(in: sheet) }
                }
                sheet.onRequestPartInfo = { [weak self] in
                    self?.inspectorItem?.animator().isCollapsed = false
                }
                sheet.onRequestTitleBlock = { [weak self] in self?.editTitleBlock(nil) }
                sheet.onBoardLayerChange = { [weak self] layer in self?.showLayer(layer) }
                let item = NSTabViewItem(identifier: "page\(i)")
                item.label = page.name
                item.view = makeScrollView(for: sheet)
                tabView.addTabViewItem(item)
                sheets.append(sheet)
            }
            tabView.selectTabViewItem(at: selected)
            doc.currentPageIndex = selected
            isReloading = false
            window?.makeFirstResponder(currentSheet)
            DispatchQueue.main.async { [weak self] in self?.currentSheet?.zoomToFit() }
        } else {
            for (i, page) in pages.enumerated() where tabView.tabViewItem(at: i).label != page.name {
                tabView.tabViewItem(at: i).label = page.name
            }
        }
        for sheet in sheets { sheet.documentDidChange() }
        if checkPanel?.isShowing == true { runCheck() }
        refreshInspector()
    }

    // MARK: - Check Design

    private var checkPanel: CheckPanelController?

    @objc func checkDesign(_ sender: Any?) {
        if checkPanel == nil {
            let panel = CheckPanelController()
            panel.onSelect = { [weak self] issue in self?.reveal(issue) }
            panel.onClose = { [weak self] in self?.sheets.forEach { $0.issues = [] } }
            if let frame = window?.frame, let panelWindow = panel.window {
                panelWindow.setFrameTopLeftPoint(NSPoint(x: frame.maxX - panelWindow.frame.width - 20, y: frame.maxY - 80))
            }
            checkPanel = panel
        }
        runCheck()
        checkPanel?.showWindow(nil)
    }

    /// Check again; while the panel is open this follows every edit.
    private func runCheck() {
        guard let doc = ecadDocument else { return }
        let issues = DesignCheck.run(doc.drawing)
        checkPanel?.show(issues)
        for (i, sheet) in sheets.enumerated() { sheet.issues = issues.filter { $0.page == i } }
    }

    private func reveal(_ issue: DesignIssue) {
        guard sheets.indices.contains(issue.page) else { return }
        let sheet = sheets[issue.page]
        tabView.selectTabViewItem(at: issue.page)
        window?.makeKeyAndOrderFront(nil)
        sheet.reveal(issue)
    }

    @objc func toggleNoConnect(_ sender: Any?) { currentSheet?.toggleNoConnect() }

    private func refreshInspector() {
        updateToolbar()
        if let board = currentSheet?.boardView, board.hasSelection, let doc = ecadDocument {
            inspectorController.showBoard(placements: board.selectedPlacements, tracks: board.selectedTracks,
                                          vias: board.selectedVias, drawing: doc.drawing)
            return
        }
        if let board = currentSheet?.boardView, board.isBoardSelected, let doc = ecadDocument,
           let index = doc.drawing.boardPageIndex, let settings = doc.drawing.pages[index].board {
            inspectorController.showBoardSettings(settings)
            return
        }
        if let board = currentSheet?.boardView, board.isAreaSelected, let doc = ecadDocument,
           let index = doc.drawing.boardPageIndex, let settings = doc.drawing.pages[index].board {
            inspectorController.showBoardArea(settings)
            return
        }
        let sheet = currentSheet
        let part = sheet?.singleSelectedPart
        var netSummary: String?
        if let part, part.isWiring, let doc = ecadDocument {
            let netlist = Netlist(drawing: doc.drawing)
            if let net = part.items.indices.compactMap({ netlist.netOf[ItemRef(part: part.id, item: $0)] }).first {
                netSummary = netlist.summary(ofNet: net, in: doc.drawing)
            } else {
                netSummary = "Not connected"
            }
        }
        var libraryNote: String?
        if let sheet, sheet.selectionIsOneExplosion, let origin = sheet.selectedParts.first?.explodedFrom {
            let name = origin.link?.name ?? origin.info?.name ?? "a part"
            libraryNote = "Exploded from \(name.isEmpty ? "a part" : name). Group (⌘G) to put it back together, "
                + "or Save as Library Part… to update the library."
        } else if let link = part?.link {
            libraryNote = "Library part: \(link.path)"
            if LibraryViewController.isOutdated(link) {
                libraryNote! += " — changed in the library since it was placed; Design ▸ Update from Library redraws it."
            }
        }
        inspectorController.show(part: part, selectedCount: sheet?.selection.count ?? 0,
                                 netSummary: netSummary, libraryNote: libraryNote)
    }

    func tabView(_ tabView: NSTabView, didSelect tabViewItem: NSTabViewItem?) {
        guard !isReloading, let item = tabViewItem else { return }
        ecadDocument?.currentPageIndex = tabView.indexOfTabViewItem(item)
        window?.makeFirstResponder(currentSheet)
        if let sheet = currentSheet { selectionChanged(in: sheet) }
    }

    private func selectionChanged(in sheet: SheetView) {
        guard sheet === currentSheet else { return }
        refreshInspector()
        // Clicking the PCB opens its details (size, layers, make-up and rules);
        // clicking the board area opens its size and drawn-at scale.
        if sheet.boardView?.isBoardSelected == true || sheet.boardView?.isAreaSelected == true {
            inspectorItem?.animator().isCollapsed = false
        }
        guard let style = sheet.selectedStyle else { return }
        widthField.doubleValue = Double(style.width)
        colorWell.color = style.color.nsColor
    }

    // MARK: - Toolbar

    private enum ToolbarID {
        static let rotate = NSToolbarItem.Identifier("rotate")
        static let flip = NSToolbarItem.Identifier("flip")
        static let fill = NSToolbarItem.Identifier("outlineToSolid")
        static let group = NSToolbarItem.Identifier("group")
        static let ungroup = NSToolbarItem.Identifier("ungroup")
        static let layer = NSToolbarItem.Identifier("pcbLayer")
        static let route = NSToolbarItem.Identifier("pcbRoute")
        static let via = NSToolbarItem.Identifier("pcbVia")
        static let flipSide = NSToolbarItem.Identifier("pcbFlipSide")
        static let deletePCB = NSToolbarItem.Identifier("pcbDelete")
        static let addFill = NSToolbarItem.Identifier("pcbAddFill")
        static let updatePCB = NSToolbarItem.Identifier("pcbUpdate")
        static let pcbSettings = NSToolbarItem.Identifier("pcbSettings")
        static let width = NSToolbarItem.Identifier("lineWidth")
        static let colour = NSToolbarItem.Identifier("colour")
        static let zoomIn = NSToolbarItem.Identifier("zoomIn")
        static let zoomOut = NSToolbarItem.Identifier("zoomOut")

        static func place(_ kind: PrimitiveKind) -> NSToolbarItem.Identifier {
            NSToolbarItem.Identifier("place." + kind.rawValue)
        }

        static func kind(for id: NSToolbarItem.Identifier) -> PrimitiveKind? {
            guard id.rawValue.hasPrefix("place.") else { return nil }
            return PrimitiveKind(rawValue: String(id.rawValue.dropFirst("place.".count)))
        }
    }

    private func setUpToolbar() {
        let formatter = NumberFormatter()
        formatter.numberStyle = .decimal
        formatter.minimum = 0.05
        formatter.maximum = 20
        formatter.maximumFractionDigits = 2
        widthField.formatter = formatter
        widthField.doubleValue = Double(inkWidth)
        widthField.alignment = .right
        widthField.toolTip = "Line width in millimetres"
        widthField.target = self
        widthField.action = #selector(widthChanged(_:))
        widthField.translatesAutoresizingMaskIntoConstraints = false
        widthField.widthAnchor.constraint(equalToConstant: 56).isActive = true

        colorWell.color = inkColor.nsColor
        colorWell.toolTip = "Colour for new and selected parts"
        colorWell.target = self
        colorWell.action = #selector(colourChanged(_:))

        window?.toolbar = schematicToolbar
        window?.toolbarStyle = .unified
    }

    /// Two toolbars, swapped as you move between the schematic and the PCB.
    /// Each can be customised (right-click it) and keeps its own layout.
    private lazy var schematicToolbar = makeToolbar("eCadSchematicToolbar")
    private lazy var pcbToolbar = makeToolbar("eCadPCBToolbar")

    private func makeToolbar(_ identifier: String) -> NSToolbar {
        let toolbar = NSToolbar(identifier: identifier)
        toolbar.delegate = self
        toolbar.allowsUserCustomization = true
        toolbar.autosavesConfiguration = true
        toolbar.displayMode = .iconOnly
        return toolbar
    }

    private static let leadingItems: [NSToolbarItem.Identifier] = [.toggleSidebar, .sidebarTrackingSeparator]
    private static let trailingItems: [NSToolbarItem.Identifier] = [.flexibleSpace, ToolbarID.zoomOut, ToolbarID.zoomIn,
                                                                    .inspectorTrackingSeparator, .toggleInspector]
    private static let schematicItems: [NSToolbarItem.Identifier] = PrimitiveKind.allCases.map(ToolbarID.place)
        + [.space, ToolbarID.rotate, ToolbarID.flip, ToolbarID.fill, ToolbarID.group, ToolbarID.ungroup,
           .space, ToolbarID.width, ToolbarID.colour]
    private static let pcbItems: [NSToolbarItem.Identifier] = [
        ToolbarID.route, ToolbarID.via, ToolbarID.layer, .space,
        ToolbarID.rotate, ToolbarID.flipSide, ToolbarID.deletePCB, .space,
        ToolbarID.addFill, ToolbarID.updatePCB, ToolbarID.pcbSettings,
    ]

    /// True while working in the PCB: clicked into it, or it or something on it selected.
    private var inPCB: Bool {
        guard let board = currentSheet?.boardView else { return false }
        return window?.firstResponder === board || board.isBoardSelected || board.hasSelection
    }

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        Self.leadingItems + (toolbar === pcbToolbar ? Self.pcbItems : Self.schematicItems) + Self.trailingItems
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        let shared: [NSToolbarItem.Identifier] = [.space, .flexibleSpace, .print, ToolbarID.zoomOut,
                                                  ToolbarID.zoomIn, .toggleSidebar, .sidebarTrackingSeparator,
                                                  .inspectorTrackingSeparator, .toggleInspector]
        return (toolbar === pcbToolbar ? Self.pcbItems : Self.schematicItems) + shared
    }

    /// Show the schematic or the PCB toolbar.
    private func updateToolbar() {
        updateLayerControl()
        let wanted = inPCB ? pcbToolbar : schematicToolbar
        if window?.toolbar !== wanted { window?.toolbar = wanted }
        window?.toolbar?.validateVisibleItems()
    }

    /// Toolbar buttons are enabled by the same rules as their menu items.
    func validateToolbarItem(_ item: NSToolbarItem) -> Bool {
        guard let action = item.action else { return true }
        switch action {
        case #selector(flipBoardSide(_:)):
            return !(currentSheet?.boardView?.selectedPlacements.isEmpty ?? true)
        case #selector(deleteBoardItems(_:)):
            guard let board = currentSheet?.boardView else { return false }
            return !board.selectedTracks.isEmpty || !board.selectedVias.isEmpty
        case #selector(rotateSelection(_:)) where inPCB:
            return currentSheet?.boardView?.hasSelection ?? false
        default:
            return validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: ""))
        }
    }

    func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier,
                 willBeInsertedIntoToolbar flag: Bool) -> NSToolbarItem? {
        if let kind = ToolbarID.kind(for: id) {
            return button(id, label: kind.title, image: ToolbarIcons.image(for: kind),
                          action: #selector(placePrimitive(_:)), tag: kind.tag)
        }
        switch id {
        case ToolbarID.rotate:
            return button(id, label: "Rotate", image: ToolbarIcons.symbol("rotate.left"), action: #selector(rotateSelection(_:)))
        case ToolbarID.flip:
            return button(id, label: "Flip", image: ToolbarIcons.symbol("arrow.left.and.right.righttriangle.left.righttriangle.right"), action: #selector(flipSelection(_:)))
        case ToolbarID.fill:
            return button(id, label: "Outline / Solid", image: ToolbarIcons.symbol("square.lefthalf.filled"), action: #selector(toggleFill(_:)))
        case ToolbarID.group:
            return button(id, label: "Group", image: ToolbarIcons.symbol("square.on.square"), action: #selector(groupSelection(_:)))
        case ToolbarID.ungroup:
            return button(id, label: "Explode", image: ToolbarIcons.symbol("square.on.square.dashed"), action: #selector(explodeSelection(_:)))
        case ToolbarID.layer:
            let item = NSToolbarItem(itemIdentifier: id)
            item.label = "PCB Layer"
            item.paletteLabel = "PCB Layer"
            item.toolTip = "The PCB layer new tracks go on (L switches)"
            item.view = layerControl
            return item
        case ToolbarID.route:
            return button(id, label: "Route", image: ToolbarIcons.symbol("point.topleft.down.to.point.bottomright.curvepath"),
                          action: #selector(toggleRouting(_:)))
        case ToolbarID.via:
            return button(id, label: "Via", image: ToolbarIcons.symbol("smallcircle.filled.circle"), action: #selector(placeVias(_:)))
        case ToolbarID.flipSide:
            return button(id, label: "Other Side", image: ToolbarIcons.symbol("square.2.layers.3d"), action: #selector(flipBoardSide(_:)))
        case ToolbarID.deletePCB:
            return button(id, label: "Delete", image: ToolbarIcons.symbol("trash"), action: #selector(deleteBoardItems(_:)))
        case ToolbarID.addFill:
            return button(id, label: "Ground Fill", image: ToolbarIcons.symbol("square.fill.on.square.fill"), action: #selector(addGroundFill(_:)))
        case ToolbarID.updatePCB:
            return button(id, label: "Update PCB", image: ToolbarIcons.symbol("arrow.triangle.2.circlepath"), action: #selector(updateBoard(_:)))
        case ToolbarID.pcbSettings:
            return button(id, label: "PCB Settings", image: ToolbarIcons.symbol("slider.horizontal.3"), action: #selector(boardSize(_:)))
        case ToolbarID.zoomIn:
            return button(id, label: "Zoom In", image: ToolbarIcons.symbol("plus.magnifyingglass"), action: #selector(zoomInSheet(_:)))
        case ToolbarID.zoomOut:
            return button(id, label: "Zoom Out", image: ToolbarIcons.symbol("minus.magnifyingglass"), action: #selector(zoomOutSheet(_:)))
        case ToolbarID.width:
            let item = NSToolbarItem(itemIdentifier: id)
            item.label = "Line Width"
            item.paletteLabel = "Line Width"
            item.toolTip = widthField.toolTip
            item.view = widthField
            return item
        case ToolbarID.colour:
            let item = NSToolbarItem(itemIdentifier: id)
            item.label = "Colour"
            item.paletteLabel = "Colour"
            item.toolTip = colorWell.toolTip
            item.view = colorWell
            return item
        default:
            return nil
        }
    }

    private func button(_ id: NSToolbarItem.Identifier, label: String, image: NSImage?, action: Selector, tag: Int = 0) -> NSToolbarItem {
        let item = NSToolbarItem(itemIdentifier: id)
        item.label = label
        item.paletteLabel = label
        item.toolTip = label
        item.image = image
        item.target = self
        item.action = action
        item.tag = tag
        item.isBordered = true
        return item
    }

    // MARK: - Actions

    @objc func placePrimitive(_ sender: Any?) {
        let tag = (sender as? NSToolbarItem)?.tag ?? (sender as? NSMenuItem)?.tag ?? 0
        guard let kind = PrimitiveKind.from(tag: tag) else { return }
        currentSheet?.place(kind)
    }

    @objc func rotateSelection(_ sender: Any?) {
        if let board = currentBoard { board.rotateSelection() } else { currentSheet?.rotateSelection() }
    }
    @objc func rotateSelection45(_ sender: Any?) { currentSheet?.rotateSelection(by: .pi / 4) }
    @objc func flipSelection(_ sender: Any?) { currentSheet?.flipSelection() }
    @objc func toggleFill(_ sender: Any?) { currentSheet?.toggleFill() }
    @objc func groupSelection(_ sender: Any?) { currentSheet?.groupSelection() }
    @objc func explodeSelection(_ sender: Any?) { currentSheet?.explodeSelection() }
    @objc func zoomInSheet(_ sender: Any?) { currentSheet?.zoom(by: 1.5) }
    @objc func zoomOutSheet(_ sender: Any?) { currentSheet?.zoom(by: 1 / 1.5) }
    @objc func zoomToFitSheet(_ sender: Any?) { currentSheet?.zoomToFit() }

    @objc func widthChanged(_ sender: Any?) {
        let value = CGFloat(widthField.doubleValue)
        guard value > 0 else { return }
        inkWidth = value
        for sheet in sheets { sheet.inkWidth = value }
        currentSheet?.applyLineWidth(value)
    }

    @objc func colourChanged(_ sender: Any?) {
        inkColor = RGBA(colorWell.color)
        for sheet in sheets { sheet.inkColor = inkColor }
        currentSheet?.applyColor(inkColor)
    }

    @objc func addPage(_ sender: Any?) {
        guard let doc = ecadDocument else { return }
        let name = "Page \(doc.drawing.pages.count + 1)"
        doc.currentPageIndex = doc.drawing.pages.count
        doc.perform("New Page") { $0.pages.append(Page(name: name)) }
    }

    @objc func deletePage(_ sender: Any?) {
        guard let doc = ecadDocument, doc.drawing.pages.count > 1 else { return }
        let index = doc.currentPageIndex
        doc.currentPageIndex = max(0, index - 1)
        doc.perform("Delete Page") { drawing in
            if drawing.pages.indices.contains(index) { drawing.pages.remove(at: index) }
        }
    }

    @objc func renamePage(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let index = doc.currentPageIndex
        guard doc.drawing.pages.indices.contains(index) else { return }
        let alert = NSAlert()
        alert.messageText = "Rename Page"
        alert.addButton(withTitle: "Rename")
        alert.addButton(withTitle: "Cancel")
        let field = NSTextField(string: doc.drawing.pages[index].name)
        field.frame = NSRect(x: 0, y: 0, width: 240, height: 22)
        alert.accessoryView = field
        alert.window.initialFirstResponder = field
        alert.beginSheetModal(for: window) { response in
            let name = field.stringValue.trimmingCharacters(in: .whitespaces)
            guard response == .alertFirstButtonReturn, !name.isEmpty else { return }
            doc.perform("Rename Page") { drawing in
                if drawing.pages.indices.contains(index) { drawing.pages[index].name = name }
            }
        }
    }

    @objc func nextPage(_ sender: Any?) {
        let i = tabView.indexOfTabViewItem(tabView.selectedTabViewItem ?? NSTabViewItem())
        if i + 1 < tabView.numberOfTabViewItems { tabView.selectTabViewItem(at: i + 1) }
    }

    @objc func previousPage(_ sender: Any?) {
        let i = tabView.indexOfTabViewItem(tabView.selectedTabViewItem ?? NSTabViewItem())
        if i > 0 { tabView.selectTabViewItem(at: i - 1) }
    }

    @objc func annotateParts(_ sender: Any?) {
        ecadDocument?.annotate()
    }

    @objc func exportBillOfMaterials(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.commaSeparatedText]
        let base = ((doc.displayName ?? "eCad") as NSString).deletingPathExtension
        panel.nameFieldStringValue = "\(base) BOM.csv"
        panel.message = "Parts without details (no reference) are left out."
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            do {
                try doc.billOfMaterialsCSV().write(to: url, atomically: true, encoding: .utf8)
            } catch {
                NSAlert(error: error).beginSheetModal(for: window)
            }
        }
    }

    // MARK: - PCB

    private lazy var layerControl: NSSegmentedControl = {
        let control = NSSegmentedControl(labels: ["Top", "Bottom"], trackingMode: .selectOne,
                                         target: self, action: #selector(layerChosen(_:)))
        control.selectedSegment = 0
        control.controlSize = .small
        return control
    }()

    @objc func layerChosen(_ sender: NSSegmentedControl) {
        let layers = boardLayers
        guard layers.indices.contains(sender.selectedSegment) else { return }
        setRouteLayer(layers[sender.selectedSegment])
    }

    private var boardLayers: [CopperLayer] {
        guard let doc = ecadDocument, let i = doc.drawing.boardPageIndex else { return [.top, .bottom] }
        return doc.drawing.pages[i].board?.layers ?? [.top, .bottom]
    }

    /// One segment per copper layer of the board.
    private func updateLayerControl() {
        let layers = boardLayers
        if layerControl.segmentCount != layers.count {
            layerControl.segmentCount = layers.count
            for (i, layer) in layers.enumerated() { layerControl.setLabel(layer.title, forSegment: i) }
        }
        let current = currentSheet?.boardView?.routeLayer ?? .top
        layerControl.selectedSegment = layers.firstIndex(of: current) ?? 0
    }

    @objc func placeVias(_ sender: Any?) {
        guard let board = currentSheet?.boardView ?? pcbBoardView else { return NSSound.beep() }
        window?.makeFirstResponder(board)
        board.togglePlacingVias()
    }

    /// The PCB's view, on whichever page it is.
    private var pcbBoardView: BoardView? {
        guard let i = ecadDocument?.drawing.boardPageIndex, sheets.indices.contains(i) else { return nil }
        return sheets[i].boardView
    }

    @objc func toggleRouting(_ sender: Any?) {
        guard let board = currentSheet?.boardView else { return NSSound.beep() }
        window?.makeFirstResponder(board)
        board.toggleRouting()
    }

    /// Move the selected footprints to the other side of the board.
    @objc func flipBoardSide(_ sender: Any?) {
        guard let ids = currentSheet?.boardView.map({ Set($0.selectedPlacements.map(\.id)) }), !ids.isEmpty else { return NSSound.beep() }
        ecadDocument?.perform("Other Side") { drawing in
            guard let b = drawing.boardPageIndex, var board = drawing.pages[b].board else { return }
            for i in board.placements.indices where ids.contains(board.placements[i].id) {
                board.placements[i].side = board.placements[i].isBottom ? nil : .bottom
            }
            drawing.pages[b].board = board
        }
    }

    @objc func deleteBoardItems(_ sender: Any?) { currentSheet?.boardView?.deleteSelectedCopper() }

    @objc func routeOnTopLayer(_ sender: Any?) { setRouteLayer(.top) }
    @objc func routeOnBottomLayer(_ sender: Any?) { setRouteLayer(.bottom) }

    /// Sets the layer new tracks go on, and puts the keyboard in the PCB.
    private func setRouteLayer(_ layer: CopperLayer) {
        guard let doc = ecadDocument, let index = doc.drawing.boardPageIndex, sheets.indices.contains(index) else {
            NSSound.beep()
            return
        }
        if tabView.indexOfTabViewItem(tabView.selectedTabViewItem ?? NSTabViewItem()) != index { tabView.selectTabViewItem(at: index) }
        guard let board = sheets[index].boardView else { return }
        board.routeLayer = layer
        window?.makeFirstResponder(board)
        showLayer(layer)
    }

    private func showLayer(_ layer: CopperLayer) {
        updateLayerControl()
        layerControl.selectedSegment = boardLayers.firstIndex(of: layer) ?? 0
    }

    /// Puts the PCB on this page (one per drawing; if it is on another page,
    /// goes there), with every part's footprint lined up beside the board.
    @objc func insertPCB(_ sender: Any?) {
        guard let doc = ecadDocument, let sheet = currentSheet else { return }
        if let index = doc.drawing.boardPageIndex {
            tabView.selectTabViewItem(at: index)
            return
        }
        let index = sheet.pageIndex
        var result: (added: Int, removed: Int, missing: [String]) = (0, 0, [])
        doc.perform("Insert PCB") { drawing in
            guard drawing.pages.indices.contains(index) else { return }
            drawing.pages[index].board = Board()
            result = drawing.updateBoard()
            guard var board = drawing.pages[index].board else { return }
            // Put the box in clear space to the right of the schematic, near the
            // top, and widen the sheet if it doesn't fit.
            let parts = drawing.pages[index].parts.reduce(CGRect.null) { $0.unionOrSelf($1.bounds) }
            let frame = board.frame
            let left = parts.isNull ? 20 : parts.maxX + 20
            let top = drawing.sheetSize.height - 20
            let at = CGPoint(x: left, y: max(top - frame.height - 7, 40)).snapped(to: gridPitch)
            board.origin = board.origin + (at - frame.origin)
            drawing.pages[index].board = board
            let needed = board.frame.maxX + 20
            if needed > drawing.sheetSize.width {
                drawing.sheetSize.width = (needed / gridPitch).rounded(.up) * gridPitch
            }
            let tall = board.frame.maxY + 7 + 10
            if tall > drawing.sheetSize.height {
                drawing.sheetSize.height = (tall / gridPitch).rounded(.up) * gridPitch
            }
        }
        sheet.zoomToFit()
        reportBoardUpdate(result)
    }

    /// Adds footprints for new parts, removes those of deleted parts.
    @objc func updateBoard(_ sender: Any?) {
        guard let doc = ecadDocument else { return }
        var result: (added: Int, removed: Int, missing: [String]) = (0, 0, [])
        doc.perform("Update PCB") { result = $0.updateBoard() }
        if let index = doc.drawing.boardPageIndex { tabView.selectTabViewItem(at: index) }
        reportBoardUpdate(result, always: true)
    }

    /// A copper fill over the board on one or both layers, joined to a net.
    @objc func addGroundFill(_ sender: Any?) {
        guard let doc = ecadDocument, let window, let index = doc.drawing.boardPageIndex else { return }
        let names = Netlist(drawing: doc.drawing).nets.filter(\.isNamed).map(\.name).sorted {
            if ($0 == "GND") != ($1 == "GND") { return $0 == "GND" }
            return $0.localizedStandardCompare($1) == .orderedAscending
        }
        guard !names.isEmpty else {
            let alert = NSAlert()
            alert.messageText = "No named nets yet."
            alert.informativeText = "A fill joins a net by name: add a Ground symbol or a net label (GND) to the schematic first."
            alert.beginSheetModal(for: window)
            return
        }
        let net = NSPopUpButton()
        net.addItems(withTitles: names)
        let stack = doc.drawing.pages[index].board?.layers ?? [.top, .bottom]
        let layer = NSPopUpButton()
        layer.addItems(withTitles: stack.reversed().map(\.title) + ["All layers"])
        let grid = NSGridView(views: [
            [NSTextField(labelWithString: "Net"), net],
            [NSTextField(labelWithString: "Layer"), layer],
        ])
        grid.column(at: 0).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        grid.frame.size = grid.fittingSize
        let alert = NSAlert()
        alert.messageText = "Add Ground Fill"
        alert.informativeText = "Fills the whole board with copper on that net, kept the clearance away from everything else. It replaces any fill already on that layer. On a 4-layer board, an inner layer filled with GND makes a ground plane."
        alert.accessoryView = grid
        alert.addButton(withTitle: "Add")
        alert.addButton(withTitle: "Cancel")
        alert.beginSheetModal(for: window) { response in
            guard response == .alertFirstButtonReturn, let name = net.titleOfSelectedItem else { return }
            let choice = max(0, layer.indexOfSelectedItem)
            let layers: [CopperLayer] = choice < stack.count ? [Array(stack.reversed())[choice]] : stack
            doc.perform("Add Ground Fill") { drawing in
                guard drawing.pages.indices.contains(index) else { return }
                drawing.pages[index].board?.zones.removeAll { layers.contains($0.layer) }
                for l in layers { drawing.pages[index].board?.zones.append(Zone(net: name, layer: l)) }
            }
        }
    }

    @objc func removeGroundFills(_ sender: Any?) {
        guard let doc = ecadDocument, let index = doc.drawing.boardPageIndex else { return }
        doc.perform("Remove Ground Fill") { $0.pages[index].board?.zones = [] }
    }

    @objc func removePCB(_ sender: Any?) {
        guard let doc = ecadDocument, let index = doc.drawing.boardPageIndex else { return }
        doc.perform("Remove PCB") { $0.pages[index].board = nil }
    }

    private func reportBoardUpdate(_ result: (added: Int, removed: Int, missing: [String]), always: Bool = false) {
        guard let window, always || !result.missing.isEmpty else { return }
        let alert = NSAlert()
        alert.messageText = "Added \(result.added) footprint\(result.added == 1 ? "" : "s"), removed \(result.removed)."
        alert.informativeText = result.missing.isEmpty ? "New footprints are lined up to the right of the board."
            : "No footprint found for: " + result.missing.joined(separator: ", ")
            + ". Set the part's Footprint to a name in the library's Footprints folder, then Update PCB again."
        alert.beginSheetModal(for: window)
    }

    /// The PCB's settings (size, scale, track width, clearance) in the
    /// details panel: selects the PCB and opens the panel.
    @objc func boardSize(_ sender: Any?) {
        guard let doc = ecadDocument, let index = doc.drawing.boardPageIndex, sheets.indices.contains(index) else { return }
        if tabView.indexOfTabViewItem(tabView.selectedTabViewItem ?? NSTabViewItem()) != index { tabView.selectTabViewItem(at: index) }
        sheets[index].boardView?.selectBoard()
        inspectorItem?.animator().isCollapsed = false
        refreshInspector()
    }

    // MARK: - Sheet size

    @objc func setSheetSize(_ sender: NSMenuItem) {
        guard SheetSize.standard.indices.contains(sender.tag) else { return }
        resizeSheet(to: SheetSize.standard[sender.tag].size)
    }

    @objc func customSheetSize(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let current = doc.drawing.sheetSize
        func field(_ value: CGFloat) -> NSTextField {
            let f = NSTextField(string: "\(Int(value))")
            f.widthAnchor.constraint(equalToConstant: 80).isActive = true
            return f
        }
        let width = field(current.width), height = field(current.height)
        let grid = NSGridView(views: [
            [NSTextField(labelWithString: "Width (mm)"), width],
            [NSTextField(labelWithString: "Height (mm)"), height],
        ])
        grid.column(at: 0).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        grid.frame.size = grid.fittingSize
        let alert = NSAlert()
        alert.messageText = "Sheet Size"
        alert.informativeText = "For every page of this drawing, from 100 to 2000 mm a side."
        alert.accessoryView = grid
        alert.addButton(withTitle: "OK")
        alert.addButton(withTitle: "Cancel")
        alert.window.initialFirstResponder = width
        alert.beginSheetModal(for: window) { [weak self] response in
            guard response == .alertFirstButtonReturn else { return }
            func mm(_ f: NSTextField) -> CGFloat { min(max(CGFloat(f.doubleValue).rounded(), 100), 2000) }
            self?.resizeSheet(to: CGSize(width: mm(width), height: mm(height)))
        }
    }

    /// Every page shares the size. Parts keep their positions, so growing
    /// adds room on the right and at the top.
    private func resizeSheet(to size: CGSize) {
        guard let doc = ecadDocument, doc.drawing.sheetSize != size else { return }
        doc.perform("Sheet Size \(SheetSize.name(of: size))") { $0.sheetSize = size }
        for sheet in sheets { sheet.zoomToFit() }
    }

    // MARK: - New IC from a pin table

    @objc func newICFromPinTable(_ sender: Any?) {
        guard let window, currentSheet != nil else { return }
        func field(_ placeholder: String, width: CGFloat) -> NSTextField {
            let f = NSTextField()
            f.placeholderString = placeholder
            f.widthAnchor.constraint(equalToConstant: width).isActive = true
            return f
        }
        let name = field("e.g. nRF54L15", width: 220)
        let prefix = field("U", width: 60)
        let footprint = field("e.g. QFN-48", width: 220)
        let layout = NSPopUpButton()
        for option in PinTable.Layout.allCases { layout.addItem(withTitle: option.title) }

        let table = NSTextView(frame: NSRect(x: 0, y: 0, width: 460, height: 220))
        table.font = .monospacedSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
        table.isRichText = false
        table.isAutomaticQuoteSubstitutionEnabled = false
        table.isAutomaticDashSubstitutionEnabled = false
        table.autoresizingMask = [.width]
        table.string = "1\tVDD\tpower\n2\tP0.00\tio\n3\tP0.01\tio\n4\tnRESET\tin\n5\tGND\tpower\n"
        table.selectAll(nil)
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 460, height: 220))
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.widthAnchor.constraint(equalToConstant: 460).isActive = true
        scroll.heightAnchor.constraint(equalToConstant: 220).isActive = true

        func label(_ s: String) -> NSTextField { NSTextField(labelWithString: s) }
        let grid = NSGridView(views: [
            [label("Name"), name], [label("Prefix"), prefix], [label("Footprint"), footprint],
            [label("Layout"), layout], [label("Pins"), scroll],
        ])
        grid.column(at: 0).xPlacement = .trailing
        grid.row(at: 4).yPlacement = .top
        grid.rowSpacing = 6
        grid.columnSpacing = 8
        grid.frame.size = grid.fittingSize

        let alert = NSAlert()
        alert.messageText = "New IC from Pin Table"
        alert.informativeText = "Paste one pin per line: number and name, then optionally a type "
            + "(in, out, io, power, passive, nc, oc) and a side (L, R, T, B), separated by tabs, commas or spaces. "
            + "Rows copied from a datasheet table usually paste as tabs."
        alert.accessoryView = grid
        alert.addButton(withTitle: "Make Part")
        alert.addButton(withTitle: "Cancel")
        alert.buttons[0].keyEquivalent = ""     // Return types a new line in the table
        alert.window.initialFirstResponder = table
        alert.beginSheetModal(for: window) { [weak self] response in
            guard response == .alertFirstButtonReturn else { return }
            let rows = PinTable.parse(table.string)
            guard !rows.isEmpty else {
                let none = NSAlert()
                none.messageText = "No pins found."
                none.informativeText = "Each line needs a pin number and a name."
                none.beginSheetModal(for: window)
                return
            }
            let part = PinTable.makePart(rows, name: name.stringValue.trimmingCharacters(in: .whitespaces),
                                         prefix: prefix.stringValue.trimmingCharacters(in: .whitespaces),
                                         footprint: footprint.stringValue.trimmingCharacters(in: .whitespaces),
                                         layout: PinTable.Layout(rawValue: layout.indexOfSelectedItem) ?? .powerLeft)
            self?.currentSheet?.placeLibraryPart(part, path: nil)
            let duplicates = Dictionary(grouping: rows, by: \.number).filter { $0.value.count > 1 }.keys.sorted()
            if !duplicates.isEmpty {
                let warn = NSAlert()
                warn.messageText = "Some pin numbers appear more than once: " + duplicates.map(String.init).joined(separator: ", ")
                warn.beginSheetModal(for: window)
            }
        }
    }

    // MARK: - Find

    private var lastFind = ""

    /// Finds a part by reference (U1), a net by name (SDA: its wires and
    /// labels), or parts by value or name (100nF), and shows them.
    @objc func findInDrawing(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let field = NSTextField(string: lastFind)
        field.placeholderString = "U1, SDA, 100nF…"
        field.frame = NSRect(x: 0, y: 0, width: 240, height: 22)
        let alert = NSAlert()
        alert.messageText = "Find"
        alert.informativeText = "A reference, a net name, or a part's value or name."
        alert.accessoryView = field
        alert.addButton(withTitle: "Find")
        alert.addButton(withTitle: "Cancel")
        alert.window.initialFirstResponder = field
        alert.beginSheetModal(for: window) { [weak self] response in
            guard let self, response == .alertFirstButtonReturn else { return }
            let term = field.stringValue.trimmingCharacters(in: .whitespaces)
            guard !term.isEmpty else { return }
            self.lastFind = term
            let drawing = doc.drawing
            func show(_ page: Int, _ ids: Set<UUID>) {
                guard self.sheets.indices.contains(page) else { return }
                self.tabView.selectTabViewItem(at: page)
                self.sheets[page].reveal(parts: ids)
            }
            // A reference.
            for (p, page) in drawing.pages.enumerated() {
                let hits = page.parts.filter { $0.info?.reference.caseInsensitiveCompare(term) == .orderedSame }
                if !hits.isEmpty { show(p, Set(hits.map(\.id))); return }
            }
            // A net: its wires and labels on the first page it's on.
            let netlist = Netlist(drawing: drawing)
            if let n = netlist.nets.firstIndex(where: { $0.name.caseInsensitiveCompare(term) == .orderedSame }) {
                let refs = netlist.nets[n].wires + netlist.nets[n].labels
                for (p, page) in drawing.pages.enumerated() {
                    let ids = Set(page.parts.map(\.id)).intersection(refs.map(\.part))
                    if !ids.isEmpty { show(p, ids); return }
                }
            }
            // Parts by value or name.
            for (p, page) in drawing.pages.enumerated() {
                let hits = page.parts.filter { part in
                    guard let info = part.info else { return false }
                    return info.value.localizedCaseInsensitiveContains(term) || info.name.localizedCaseInsensitiveContains(term)
                }
                if !hits.isEmpty { show(p, Set(hits.map(\.id))); return }
            }
            let none = NSAlert()
            none.messageText = "Nothing called \"\(term)\" was found."
            none.beginSheetModal(for: window)
        }
    }

    /// Gerbers, drill, positions and BOM in a folder, plus a zip of the
    /// Gerbers and drill file ready to upload to a board maker.
    @objc func exportManufacturingFiles(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let base = ((doc.displayName ?? "eCad") as NSString).deletingPathExtension
        let safe = base.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: " ", with: "_")
        guard let output = ManufacturingExport.make(doc.drawing, name: safe) else {
            let alert = NSAlert()
            alert.messageText = "There's no PCB yet."
            alert.informativeText = "Use Page ▸ Insert PCB, place the footprints and route the board first."
            alert.beginSheetModal(for: window)
            return
        }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "\(base) manufacturing"
        panel.message = "Makes a folder of Gerber, drill, position and BOM files, and a zip of the Gerbers and drill file."
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let folder = panel.url else { return }
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                for (file, text) in output.files {
                    try text.write(to: folder.appendingPathComponent(file), atomically: true, encoding: .utf8)
                }
                let zip = folder.appendingPathComponent("\(safe)-gerbers.zip")
                try? FileManager.default.removeItem(at: zip)
                let process = Process()
                process.executableURL = URL(fileURLWithPath: "/usr/bin/zip")
                process.currentDirectoryURL = folder
                process.arguments = ["-q", zip.lastPathComponent] + output.fabrication
                try process.run()
                process.waitUntilExit()
                NSWorkspace.shared.activateFileViewerSelecting([folder])
                if !output.notes.isEmpty {
                    let alert = NSAlert()
                    alert.messageText = "Exported \(output.files.count) files and \(zip.lastPathComponent)."
                    alert.informativeText = output.notes.joined(separator: "\n")
                    alert.beginSheetModal(for: window)
                }
            } catch {
                NSAlert(error: error).beginSheetModal(for: window)
            }
        }
    }

    @objc func exportPDF(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let base = ((doc.displayName ?? "eCad") as NSString).deletingPathExtension
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.pdf]
        panel.nameFieldStringValue = "\(base).pdf"
        panel.message = "Every page, at full size."
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            do {
                guard let data = doc.pdfData() else { throw CocoaError(.fileWriteUnknown) }
                try data.write(to: url, options: .atomic)
            } catch {
                NSAlert(error: error).beginSheetModal(for: window)
            }
        }
    }

    @objc func exportPNG(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let index = min(max(doc.currentPageIndex, 0), doc.drawing.pages.count - 1)
        let base = ((doc.displayName ?? "eCad") as NSString).deletingPathExtension
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.png]
        panel.nameFieldStringValue = "\(base) – \(doc.drawing.pages[index].name).png"
        panel.message = "This page, 10 pixels per millimetre."
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            do {
                guard let data = doc.pngData(page: index) else { throw CocoaError(.fileWriteUnknown) }
                try data.write(to: url, options: .atomic)
            } catch {
                NSAlert(error: error).beginSheetModal(for: window)
            }
        }
    }

    /// Title, revision, date and names for the title block on every page.
    @objc func editTitleBlock(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let block = doc.drawing.titleBlock ?? TitleBlock()
        let name = ((doc.displayName ?? "Untitled") as NSString).deletingPathExtension
        func field(_ value: String, _ placeholder: String) -> NSTextField {
            let f = NSTextField(string: value)
            f.placeholderString = placeholder
            f.widthAnchor.constraint(equalToConstant: 240).isActive = true
            return f
        }
        let title = field(block.title, name)
        let revision = field(block.revision, "A")
        let date = field(block.date, "Today's date")
        let author = field(block.author, "Your name")
        let company = field(block.company, "")
        func label(_ s: String) -> NSTextField { NSTextField(labelWithString: s) }
        let grid = NSGridView(views: [
            [label("Title"), title], [label("Revision"), revision], [label("Date"), date],
            [label("Drawn by"), author], [label("Company"), company],
        ])
        grid.column(at: 0).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        grid.columnSpacing = 8
        grid.rowSpacing = 6
        grid.frame.size = grid.fittingSize

        let alert = NSAlert()
        alert.messageText = "Title Block"
        alert.informativeText = "Shown in the corner of every page. Leave Title or Date empty to use the file name and today's date."
        alert.accessoryView = grid
        alert.addButton(withTitle: "OK")
        alert.addButton(withTitle: "Cancel")
        alert.window.initialFirstResponder = title
        alert.beginSheetModal(for: window) { response in
            guard response == .alertFirstButtonReturn else { return }
            func clean(_ f: NSTextField) -> String { f.stringValue.trimmingCharacters(in: .whitespaces) }
            let edited = TitleBlock(title: clean(title), revision: clean(revision), date: clean(date),
                                    author: clean(author), company: clean(company))
            guard edited != block else { return }
            doc.perform("Edit Title Block") { $0.titleBlock = edited }
        }
    }

    /// A KiCad netlist (.net) for laying out the board in KiCad. Parts still
    /// "R?" are numbered first, if you agree, since KiCad needs references.
    @objc func exportKiCadNetlist(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let unnumbered = doc.drawing.pages.flatMap(\.parts).contains { $0.info != nil && $0.info?.index == nil }
        guard unnumbered else {
            saveKiCadNetlist(doc, window)
            return
        }
        let alert = NSAlert()
        alert.messageText = "Some parts aren't numbered yet."
        alert.informativeText = "KiCad matches parts by reference, so \"R?\" won't do. Number them now (Annotate Parts)?"
        alert.addButton(withTitle: "Annotate and Export")
        alert.addButton(withTitle: "Cancel")
        alert.beginSheetModal(for: window) { [weak self] response in
            guard response == .alertFirstButtonReturn else { return }
            doc.annotate()
            self?.saveKiCadNetlist(doc, window)
        }
    }

    private func saveKiCadNetlist(_ doc: Document, _ window: NSWindow) {
        let base = ((doc.displayName ?? "eCad") as NSString).deletingPathExtension
        let panel = NSSavePanel()
        panel.allowedContentTypes = [UTType(filenameExtension: "net") ?? .plainText]
        panel.nameFieldStringValue = "\(base).net"
        panel.message = "Open it in KiCad's PCB editor with File ▸ Import ▸ Netlist."
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            let text = Netlist(drawing: doc.drawing).kicadText(for: doc.drawing, title: base)
            do {
                try text.write(to: url, atomically: true, encoding: .utf8)
            } catch {
                NSAlert(error: error).beginSheetModal(for: window)
            }
        }
    }

    @objc func exportNetlist(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let base = ((doc.displayName ?? "eCad") as NSString).deletingPathExtension
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.plainText]
        panel.nameFieldStringValue = "\(base) netlist.txt"
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            let text = Netlist(drawing: doc.drawing).text(for: doc.drawing, title: base)
            do {
                try text.write(to: url, atomically: true, encoding: .utf8)
            } catch {
                NSAlert(error: error).beginSheetModal(for: window)
            }
        }
    }

    /// Save the selection (or an exploded part) to the library, and make
    /// the drawing use that library part in its place.
    @objc func saveSelectionAsLibraryPart(_ sender: Any?) {
        guard let sheet = currentSheet, let window, let draft = sheet.partFromSelection() else {
            NSSound.beep()
            return
        }
        let library = LibraryViewController.libraryURL
        try? FileManager.default.createDirectory(at: library, withIntermediateDirectories: true)
        let panel = NSSavePanel()
        panel.allowedContentTypes = [LibraryViewController.partType]
        panel.canCreateDirectories = true
        panel.message = "Save as a library part. The drawing will use the library part in place of the selection."
        if !draft.link.path.isEmpty {
            let existing = LibraryViewController.url(forPath: draft.link.path)
            panel.directoryURL = existing.deletingLastPathComponent()
            panel.nameFieldStringValue = existing.lastPathComponent
        } else {
            panel.directoryURL = library
            let info = draft.definition.info
            panel.nameFieldStringValue = [info?.name, info?.value].compactMap { $0 }.first { !$0.isEmpty } ?? "New Part"
        }
        panel.beginSheetModal(for: window) { [weak self] response in
            guard let self, response == .OK, let url = panel.url else { return }
            guard let path = LibraryViewController.relativePath(of: url) else {
                let alert = NSAlert()
                alert.messageText = "Library parts must be saved in one of the library folders."
                alert.informativeText = LibraryViewController.libraryURLs.map(\.path).joined(separator: "\n")
                    + "\n\nAdd a folder to the library sidebar with its + button."
                alert.beginSheetModal(for: window)
                return
            }
            let overwriting = FileManager.default.fileExists(atPath: url.path)
            do {
                try LibraryViewController.saveDefinition(draft.definition, to: url)
            } catch {
                NSAlert(error: error).beginSheetModal(for: window)
                return
            }
            var link = draft.link
            link.path = path
            link.revision = LibraryViewController.revision(of: url)
            sheet.replaceSelection(with: draft, link: link, actionName: "Save as Library Part")
            self.libraryController.reload()
            self.sidebarItem?.animator().isCollapsed = false
            self.offerToUpdateOtherCopies(of: path, overwriting: overwriting, in: window)
        }
    }

    private func offerToUpdateOtherCopies(of path: String, overwriting: Bool, in window: NSWindow) {
        guard overwriting, let doc = ecadDocument else { return }
        let keep = Set(currentSheet?.selection ?? [])
        let others = doc.drawing.pages.flatMap(\.parts).filter { $0.link?.path == path && !keep.contains($0.id) }
        guard !others.isEmpty else { return }
        let alert = NSAlert()
        alert.messageText = "Update the other \(others.count) cop\(others.count == 1 ? "y" : "ies") of this part?"
        alert.informativeText = "They will be redrawn from the library part, keeping their place, reference and value."
        alert.addButton(withTitle: "Update")
        alert.addButton(withTitle: "Not Now")
        alert.beginSheetModal(for: window) { response in
            guard response == .alertFirstButtonReturn else { return }
            doc.updateLinkedParts(only: Set(others.map(\.id)))
        }
    }

    /// Redraw the selected library parts (or all of them) from the library.
    @objc func updateFromLibrary(_ sender: Any?) {
        guard let doc = ecadDocument, let window else { return }
        let linked = (currentSheet?.selectedParts ?? []).filter { $0.link != nil }
        let result = doc.updateLinkedParts(only: linked.isEmpty ? nil : Set(linked.map(\.id)))
        let alert = NSAlert()
        if !result.missing.isEmpty {
            alert.messageText = "Some library parts couldn’t be found."
            alert.informativeText = result.missing.joined(separator: "\n")
        } else if result.updated == 0 {
            alert.messageText = "Everything is up to date."
        } else {
            return
        }
        alert.beginSheetModal(for: window)
    }

    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        let selected = currentSheet?.selectedParts ?? []
        switch menuItem.action {
        case #selector(setSheetSize(_:)):
            let current = ecadDocument?.drawing.sheetSize
            menuItem.state = SheetSize.standard.indices.contains(menuItem.tag)
                && SheetSize.standard[menuItem.tag].size == current ? .on : .off
            return true
        case #selector(customSheetSize(_:)):
            let current = ecadDocument?.drawing.sheetSize ?? .zero
            menuItem.state = SheetSize.standard.contains { $0.size == current } ? .off : .on
            return true
        case #selector(rotateSelection(_:)):
            return !selected.isEmpty || (currentBoard?.hasSelection ?? false)
        case #selector(rotateSelection45(_:)), #selector(flipSelection(_:)), #selector(saveSelectionAsLibraryPart(_:)):
            return !selected.isEmpty
        case #selector(routeOnTopLayer(_:)), #selector(routeOnBottomLayer(_:)):
            guard let i = ecadDocument?.drawing.boardPageIndex, sheets.indices.contains(i) else { return false }
            let layer = sheets[i].boardView?.routeLayer ?? .top
            menuItem.state = (menuItem.action == #selector(routeOnTopLayer(_:))) == (layer == .top) ? .on : .off
            return true
        case #selector(removeGroundFills(_:)):
            guard let i = ecadDocument?.drawing.boardPageIndex else { return false }
            return !(ecadDocument?.drawing.pages[i].board?.zones.isEmpty ?? true)
        case #selector(updateBoard(_:)), #selector(boardSize(_:)), #selector(removePCB(_:)), #selector(addGroundFill(_:)):
            return ecadDocument?.drawing.boardPageIndex != nil
        case #selector(toggleFill(_:)):
            return selected.flatMap(\.items).contains { $0.canFill }
        case #selector(groupSelection(_:)):
            return selected.count > 1 || (currentSheet?.selectionIsOneExplosion ?? false)
        case #selector(explodeSelection(_:)):
            return selected.contains { !$0.isPrimitive || $0.link != nil }
        case #selector(updateFromLibrary(_:)):
            return ecadDocument?.drawing.pages.contains { $0.parts.contains { $0.link != nil } } ?? false
        case #selector(deletePage(_:)):
            return (ecadDocument?.drawing.pages.count ?? 0) > 1
        case #selector(nextPage(_:)):
            let i = tabView.selectedTabViewItem.map { tabView.indexOfTabViewItem($0) } ?? 0
            return i + 1 < tabView.numberOfTabViewItems
        case #selector(previousPage(_:)):
            let i = tabView.selectedTabViewItem.map { tabView.indexOfTabViewItem($0) } ?? 0
            return i > 0
        default:
            return true
        }
    }
}

/// Keeps the sheet centred when it is smaller than the window.
final class CenteringClipView: NSClipView {
    override func constrainBoundsRect(_ proposedBounds: NSRect) -> NSRect {
        var rect = super.constrainBoundsRect(proposedBounds)
        guard let doc = documentView else { return rect }
        let frame = doc.frame
        if rect.width > frame.width { rect.origin.x = frame.minX - (rect.width - frame.width) / 2 }
        if rect.height > frame.height { rect.origin.y = frame.minY - (rect.height - frame.height) / 2 }
        return rect
    }
}
