//
//  DocumentWindowController.swift
//  eCad
//
//  The window: library sidebar (the old drawer), page tabs along the bottom,
//  and the customisable toolbar from OSController.
//

import AppKit
import UniformTypeIdentifiers

final class DocumentWindowController: NSWindowController, NSToolbarDelegate, NSTabViewDelegate, NSMenuItemValidation {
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
        libraryController.onInsert = { [weak self] parts in
            self?.currentSheet?.insert(parts: parts, actionName: "Insert Part")
        }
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
        scrollView.minMagnification = 0.2
        scrollView.maxMagnification = 64
        scrollView.backgroundColor = NSColor(white: 0.09, alpha: 1)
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
        refreshInspector()
    }

    private func refreshInspector() {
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
        inspectorController.show(part: part, selectedCount: sheet?.selection.count ?? 0, netSummary: netSummary)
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

        let toolbar = NSToolbar(identifier: "eCadToolbar")
        toolbar.delegate = self
        toolbar.allowsUserCustomization = true
        toolbar.autosavesConfiguration = true
        toolbar.displayMode = .iconOnly
        window?.toolbar = toolbar
        window?.toolbarStyle = .unified
    }

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [.toggleSidebar, .sidebarTrackingSeparator]
            + PrimitiveKind.allCases.map(ToolbarID.place)
            + [.space, ToolbarID.rotate, ToolbarID.flip, ToolbarID.fill, ToolbarID.group, ToolbarID.ungroup,
               .space, ToolbarID.width, ToolbarID.colour, .flexibleSpace, ToolbarID.zoomOut, ToolbarID.zoomIn,
               .inspectorTrackingSeparator, .toggleInspector]
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar) + [.print, .flexibleSpace, .space]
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
            return button(id, label: "Ungroup", image: ToolbarIcons.symbol("square.on.square.dashed"), action: #selector(ungroupSelection(_:)))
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

    @objc func rotateSelection(_ sender: Any?) { currentSheet?.rotateSelection() }
    @objc func rotateSelection45(_ sender: Any?) { currentSheet?.rotateSelection(by: .pi / 4) }
    @objc func flipSelection(_ sender: Any?) { currentSheet?.flipSelection() }
    @objc func toggleFill(_ sender: Any?) { currentSheet?.toggleFill() }
    @objc func groupSelection(_ sender: Any?) { currentSheet?.groupSelection() }
    @objc func ungroupSelection(_ sender: Any?) { currentSheet?.ungroupSelection() }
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

    @objc func addSelectionToLibrary(_ sender: Any?) {
        guard let sheet = currentSheet, let window else { return }
        let parts = sheet.selectedParts
        guard !parts.isEmpty else {
            NSSound.beep()
            return
        }
        let library = LibraryViewController.libraryURL
        try? FileManager.default.createDirectory(at: library, withIntermediateDirectories: true)
        let panel = NSSavePanel()
        panel.directoryURL = library
        panel.nameFieldStringValue = "New Part"
        panel.allowedContentTypes = [LibraryViewController.partType]
        panel.canCreateDirectories = true
        panel.message = "Save the selected parts to your library."
        panel.beginSheetModal(for: window) { [weak self] response in
            guard response == .OK, let url = panel.url else { return }
            do {
                try LibraryViewController.save(parts: parts, to: url)
                self?.libraryController.reload()
                self?.sidebarItem?.animator().isCollapsed = false
            } catch {
                NSAlert(error: error).beginSheetModal(for: window)
            }
        }
    }

    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        let selected = currentSheet?.selectedParts ?? []
        switch menuItem.action {
        case #selector(rotateSelection(_:)), #selector(rotateSelection45(_:)), #selector(flipSelection(_:)), #selector(addSelectionToLibrary(_:)):
            return !selected.isEmpty
        case #selector(toggleFill(_:)):
            return selected.flatMap(\.items).contains { $0.canFill }
        case #selector(groupSelection(_:)):
            return selected.count > 1
        case #selector(ungroupSelection(_:)):
            return selected.contains { !$0.isPrimitive }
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
