//
//  PartInspectorViewController.swift
//  eCad
//
//  The part details panel on the right of the window: reference, name,
//  value, footprint and so on, the pin table, extra fields, and which fields
//  show as labels on the sheet. The 2002 version was the PartInfo panel
//  (prefix, index, value, part, with show/hide for schematic and board).
//

import AppKit

final class PartInspectorViewController: NSViewController, NSTableViewDataSource, NSTableViewDelegate {
    /// Apply a change to the inspected part. The window controller routes it
    /// to the sheet as an undoable edit.
    var onEdit: ((String, (inout Part) -> Void) -> Void)?
    /// Changes made in the PCB section.
    var onBoardEdit: ((String, (inout Drawing) -> Void) -> Void)? {
        get { boardInspector.onEdit }
        set { boardInspector.onEdit = newValue }
    }
    private let boardInspector = BoardInspectorView()

    private var part: Part?
    private var selectedCount = 0
    private var netSummary: String?
    /// The selected wire or net label, when the inspector shows a net.
    private var netPart: Part?

    private enum Tag: Int {
        case prefix = 1, index, name, value, footprint, manufacturer, description, datasheet
    }

    private static let footprints = [
        "0201", "0402", "0603", "0805", "1206", "1210", "2512",
        "SOD-123", "SOD-323", "SOT-23", "SOT-23-5", "SOT-23-6", "SOT-223", "SOT-89",
        "SO-8", "SO-14", "SO-16", "TSSOP-14", "TSSOP-20", "QFN-16", "QFN-32", "QFN-40", "QFN-48",
        "DIP-8", "DIP-14", "DIP-16", "TO-92", "TO-220", "TO-247", "DPAK", "D2PAK",
    ]

    private let titleLabel = NSTextField(wrappingLabelWithString: "No part selected")
    private let libraryLabel = NSTextField(wrappingLabelWithString: "")
    /// Part details; hidden for wires and net labels, which only have a net name.
    private let partStack = NSStackView()
    private let netGrid = NSGridView()
    private let netNameField = NSTextField()
    private let netStylePopUp = NSPopUpButton()
    private let prefixField = NSTextField()
    private let indexField = NSTextField()
    private let nameField = NSTextField()
    private let valueField = NSTextField()
    private let footprintField = NSComboBox()
    private let manufacturerField = NSTextField()
    private let descriptionField = NSTextField()
    private let datasheetField = NSTextField()
    private var labelChecks: [LabelField: NSButton] = [:]
    private let pinNamesCheck = NSButton(checkboxWithTitle: "Pin Names", target: nil, action: nil)
    private let pinsTable = NSTableView()
    private let fieldsTable = NSTableView()
    private let addFieldButton = NSButton()
    private let removeFieldButton = NSButton()
    private var allControls: [NSControl] = []

    private var pinRows: [Int] = []

    // MARK: - Layout

    override func loadView() {
        let content = FlippedView()
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 10
        stack.edgeInsets = NSEdgeInsets(top: 12, left: 12, bottom: 12, right: 12)
        stack.translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(stack)

        titleLabel.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        stack.addArrangedSubview(titleLabel)
        libraryLabel.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        libraryLabel.textColor = .secondaryLabelColor
        libraryLabel.isHidden = true
        stack.addArrangedSubview(libraryLabel)

        // Fields
        setUp(prefixField, .prefix, placeholder: "U")
        setUp(indexField, .index, placeholder: "?")
        prefixField.widthAnchor.constraint(equalToConstant: 56).isActive = true
        let indexFormatter = NumberFormatter()
        indexFormatter.allowsFloats = false
        indexFormatter.minimum = 1
        indexField.formatter = indexFormatter
        setUp(nameField, .name, placeholder: "Part number, e.g. BC817")
        setUp(valueField, .value, placeholder: "e.g. 100kΩ")
        setUp(footprintField, .footprint, placeholder: "Package")
        footprintField.addItems(withObjectValues: Self.footprints)
        footprintField.numberOfVisibleItems = 12
        footprintField.completes = true
        setUp(manufacturerField, .manufacturer, placeholder: "")
        setUp(descriptionField, .description, placeholder: "e.g. NPN transistor")
        setUp(datasheetField, .datasheet, placeholder: "https://…")

        let reference = NSStackView(views: [prefixField, indexField])
        reference.spacing = 4
        let datasheetButton = NSButton(image: NSImage(systemSymbolName: "arrow.up.forward.square", accessibilityDescription: "Open datasheet") ?? NSImage(),
                                       target: self, action: #selector(openDatasheet(_:)))
        datasheetButton.bezelStyle = .accessoryBarAction
        datasheetButton.toolTip = "Open the datasheet"
        allControls.append(datasheetButton)
        let datasheet = NSStackView(views: [datasheetField, datasheetButton])
        datasheet.spacing = 4

        let grid = NSGridView(views: [
            [label("Reference"), reference],
            [label("Name"), nameField],
            [label("Value"), valueField],
            [label("Footprint"), footprintField],
            [label("Manufacturer"), manufacturerField],
            [label("Description"), descriptionField],
            [label("Datasheet"), datasheet],
        ])
        grid.column(at: 0).xPlacement = .trailing
        grid.rowAlignment = .firstBaseline
        grid.columnSpacing = 8
        grid.rowSpacing = 6
        stack.addArrangedSubview(grid)

        // Labels on the sheet
        var checks: [NSView] = []
        for field in LabelField.allCases {
            let check = NSButton(checkboxWithTitle: field.title, target: self, action: #selector(labelToggled(_:)))
            check.tag = LabelField.allCases.firstIndex(of: field) ?? 0
            labelChecks[field] = check
            allControls.append(check)
            checks.append(check)
        }
        pinNamesCheck.target = self
        pinNamesCheck.action = #selector(pinNamesToggled(_:))
        allControls.append(pinNamesCheck)
        let checkRow1 = NSStackView(views: Array(checks.prefix(3)))
        let checkRow2 = NSStackView(views: Array(checks.dropFirst(3)) + [pinNamesCheck])
        stack.addArrangedSubview(sectionTitle("Show on Sheet"))
        stack.addArrangedSubview(checkRow1)
        stack.addArrangedSubview(checkRow2)

        // Pins
        stack.addArrangedSubview(sectionTitle("Pins"))
        let pinsScroll = makeTable(pinsTable, columns: [("number", "#", 36), ("name", "Name", 110), ("type", "Type", 120)], height: 150)
        stack.addArrangedSubview(pinsScroll)

        // Extra fields
        stack.addArrangedSubview(sectionTitle("Other Fields"))
        let fieldsScroll = makeTable(fieldsTable, columns: [("fieldName", "Field", 110), ("fieldValue", "Value", 160)], height: 110)
        stack.addArrangedSubview(fieldsScroll)
        addFieldButton.image = NSImage(systemSymbolName: "plus", accessibilityDescription: "Add field")
        addFieldButton.bezelStyle = .accessoryBarAction
        addFieldButton.target = self
        addFieldButton.action = #selector(addField(_:))
        removeFieldButton.image = NSImage(systemSymbolName: "minus", accessibilityDescription: "Remove field")
        removeFieldButton.bezelStyle = .accessoryBarAction
        removeFieldButton.target = self
        removeFieldButton.action = #selector(removeField(_:))
        allControls += [addFieldButton, removeFieldButton]
        stack.addArrangedSubview(NSStackView(views: [addFieldButton, removeFieldButton]))

        // Everything above is part details; nets get just a name instead.
        partStack.orientation = .vertical
        partStack.alignment = .leading
        partStack.spacing = 10
        for view in stack.arrangedSubviews where view !== titleLabel && view !== libraryLabel {
            stack.removeArrangedSubview(view)
            partStack.addArrangedSubview(view)
        }
        stack.addArrangedSubview(partStack)

        netNameField.placeholderString = "e.g. VCC"
        netNameField.target = self
        netNameField.action = #selector(netNameEdited(_:))
        netGrid.addRow(with: [label("Net Name"), netNameField])
        for style in NetStyle.allCases {
            netStylePopUp.addItem(withTitle: style.title)
            netStylePopUp.lastItem?.representedObject = style.rawValue
        }
        netStylePopUp.target = self
        netStylePopUp.action = #selector(netStyleChosen(_:))
        netGrid.addRow(with: [label("Style"), netStylePopUp])
        netGrid.column(at: 0).xPlacement = .trailing
        netGrid.rowAlignment = .firstBaseline
        netGrid.columnSpacing = 8
        netGrid.isHidden = true
        stack.addArrangedSubview(netGrid)
        boardInspector.isHidden = true
        stack.addArrangedSubview(boardInspector)

        for view in [titleLabel, libraryLabel, partStack, grid, pinsScroll, fieldsScroll, netGrid] {
            view.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -24).isActive = true
        }

        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 300, height: 600))
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.documentView = content
        content.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            content.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor),
            content.trailingAnchor.constraint(equalTo: scroll.contentView.trailingAnchor),
            content.topAnchor.constraint(equalTo: scroll.contentView.topAnchor),
            stack.leadingAnchor.constraint(equalTo: content.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            stack.topAnchor.constraint(equalTo: content.topAnchor),
            stack.bottomAnchor.constraint(equalTo: content.bottomAnchor),
        ])
        view = scroll
        show(part: part, selectedCount: selectedCount, netSummary: netSummary)
    }

    private func label(_ text: String) -> NSTextField {
        let l = NSTextField(labelWithString: text)
        l.textColor = .secondaryLabelColor
        return l
    }

    private func sectionTitle(_ text: String) -> NSTextField {
        let l = NSTextField(labelWithString: text)
        l.font = .boldSystemFont(ofSize: NSFont.smallSystemFontSize)
        l.textColor = .secondaryLabelColor
        return l
    }

    private func setUp(_ field: NSTextField, _ tag: Tag, placeholder: String) {
        field.tag = tag.rawValue
        field.placeholderString = placeholder
        field.target = self
        field.action = #selector(fieldEdited(_:))
        field.cell?.sendsActionOnEndEditing = true
        field.lineBreakMode = .byTruncatingTail
        allControls.append(field)
    }

    private func makeTable(_ table: NSTableView, columns: [(String, String, CGFloat)], height: CGFloat) -> NSScrollView {
        for (id, title, width) in columns {
            let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier(id))
            column.title = title
            column.width = width
            table.addTableColumn(column)
        }
        table.dataSource = self
        table.delegate = self
        table.usesAlternatingRowBackgroundColors = true
        table.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        table.style = .plain
        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.heightAnchor.constraint(equalToConstant: height).isActive = true
        return scroll
    }

    // MARK: - Showing a part

    /// Show `part`, or an empty disabled panel when there isn't exactly one
    /// part selected. Fields being typed in are left alone.
    /// For a selected wire or net label, `netSummary` describes its net and
    /// the part fields are disabled.
    /// Show the PCB's own settings.
    func showBoardSettings(_ board: Board) {
        guard isViewLoaded else { return }
        part = nil
        netPart = nil
        libraryLabel.isHidden = true
        partStack.isHidden = true
        netGrid.isHidden = true
        boardInspector.isHidden = false
        titleLabel.stringValue = boardInspector.showBoard(board)
    }

    /// Show the board area's own size and the scale it is drawn at.
    func showBoardArea(_ board: Board) {
        guard isViewLoaded else { return }
        part = nil
        netPart = nil
        libraryLabel.isHidden = true
        partStack.isHidden = true
        netGrid.isHidden = true
        boardInspector.isHidden = false
        titleLabel.stringValue = boardInspector.showArea(board)
    }

    /// Show footprints, tracks or vias selected on the PCB.
    func showBoard(placements: [BoardPlacement], tracks: [Track], vias: [Via], drawing: Drawing) {
        guard isViewLoaded else { return }
        part = nil
        netPart = nil
        libraryLabel.isHidden = true
        partStack.isHidden = true
        netGrid.isHidden = true
        boardInspector.isHidden = false
        titleLabel.stringValue = boardInspector.show(placements: placements, tracks: tracks, vias: vias, drawing: drawing)
    }

    func show(part: Part?, selectedCount: Int, netSummary: String? = nil, libraryNote: String? = nil) {
        boardInspector.isHidden = true
        libraryLabel.stringValue = libraryNote ?? ""
        libraryLabel.isHidden = libraryNote == nil
        let isNet = netSummary != nil
        netPart = isNet ? part : nil
        let part = isNet ? nil : part
        self.part = part
        self.selectedCount = selectedCount
        self.netSummary = netSummary
        guard isViewLoaded else { return }
        partStack.isHidden = isNet
        netGrid.isHidden = !isNet
        let netLabel = netPart?.items.first { $0.kind == .netLabel }
        netNameField.isEnabled = netLabel != nil
        netStylePopUp.isEnabled = netLabel != nil
        netStylePopUp.selectItem(at: NetStyle.allCases.firstIndex(of: netLabel?.netStyle ?? .label) ?? 0)
        netNameField.placeholderString = netLabel == nil ? "Add a net label to name this net" : "e.g. VCC"
        set(netNameField, netLabel?.text ?? "")
        let enabled = part != nil
        for control in allControls { control.isEnabled = enabled }
        removeFieldButton.isEnabled = enabled && !(part?.info?.fields.isEmpty ?? true)

        switch selectedCount {
        case 0: titleLabel.stringValue = "No part selected"
        case 1:
            if let info = part?.info {
                titleLabel.stringValue = [info.reference, info.name].filter { !$0.isEmpty }.joined(separator: "  ")
            } else {
                titleLabel.stringValue = "Part (no details yet)"
            }
        default: titleLabel.stringValue = "\(selectedCount) parts selected"
        }
        if let netSummary { titleLabel.stringValue = netSummary }

        let info = part?.info
        set(prefixField, info?.prefix ?? "")
        set(indexField, info?.index.map { String($0) } ?? "")
        set(nameField, info?.name ?? "")
        set(valueField, info?.value ?? "")
        set(footprintField, info?.footprint ?? "")
        set(manufacturerField, info?.manufacturer ?? "")
        set(descriptionField, info?.description ?? "")
        set(datasheetField, info?.datasheet ?? "")
        for (field, check) in labelChecks {
            check.state = (part?.showsLabel(field) ?? false) ? .on : .off
        }
        pinNamesCheck.state = (part?.showsPinNames ?? false) ? .on : .off
        pinNamesCheck.isEnabled = part?.hasPins ?? false

        pinRows = part?.pinIndices ?? []
        if !isEditing(in: pinsTable) { pinsTable.reloadData() }
        if !isEditing(in: fieldsTable) { fieldsTable.reloadData() }
    }

    private func set(_ field: NSTextField, _ value: String) {
        if field.currentEditor() == nil && field.stringValue != value { field.stringValue = value }
    }

    private func isEditing(in table: NSTableView) -> Bool {
        guard let editor = view.window?.firstResponder as? NSTextView, editor.isFieldEditor,
              let owner = editor.delegate as? NSView else { return false }
        return owner.isDescendant(of: table)
    }

    // MARK: - Edits

    private func editInfo(_ actionName: String, _ change: (inout PartInfo) -> Void) {
        onEdit?(actionName, { part in
            var info = part.info ?? PartInfo()
            change(&info)
            part.info = info
            part.syncLabels()
        })
    }

    @objc private func fieldEdited(_ sender: NSTextField) {
        guard part != nil, let tag = Tag(rawValue: sender.tag) else { return }
        let text = sender.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        let current = part?.info ?? PartInfo()
        switch tag {
        case .prefix:
            guard text != current.prefix, !text.isEmpty else { return }
            editInfo("Change Reference") { $0.prefix = text }
        case .index:
            let index = Int(text)
            guard index != current.index else { return }
            editInfo("Change Reference") { $0.index = index }
        case .name:
            guard text != current.name else { return }
            editInfo("Change Name") { $0.name = text }
        case .value:
            guard text != current.value else { return }
            editInfo("Change Value") { $0.value = text }
        case .footprint:
            guard text != current.footprint else { return }
            editInfo("Change Footprint") { $0.footprint = text }
        case .manufacturer:
            guard text != current.manufacturer else { return }
            editInfo("Change Manufacturer") { $0.manufacturer = text }
        case .description:
            guard text != current.description else { return }
            editInfo("Change Description") { $0.description = text }
        case .datasheet:
            guard text != current.datasheet else { return }
            editInfo("Change Datasheet") { $0.datasheet = text }
        }
    }

    /// The net name is the text of the selected net label.
    @objc private func netNameEdited(_ sender: NSTextField) {
        let name = sender.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let current = netPart?.items.first(where: { $0.kind == .netLabel })?.text,
              !name.isEmpty, name != current else { return }
        onEdit?("Rename Net", { part in
            for i in part.items.indices where part.items[i].kind == .netLabel { part.items[i].text = name }
        })
    }

    @objc private func netStyleChosen(_ sender: NSPopUpButton) {
        guard let raw = sender.selectedItem?.representedObject as? String, let style = NetStyle(rawValue: raw),
              let current = netPart?.items.first(where: { $0.kind == .netLabel }),
              style != (current.netStyle ?? .label) else { return }
        // Swap a default name for the new style's default; keep real names.
        let defaults = Set(NetStyle.allCases.map(\.defaultName))
        onEdit?("Change Net Style", { part in
            for i in part.items.indices where part.items[i].kind == .netLabel {
                part.items[i].netStyle = style == .label ? nil : style
                if defaults.contains(part.items[i].text) { part.items[i].text = style.defaultName }
            }
        })
    }

    @objc private func labelToggled(_ sender: NSButton) {
        guard LabelField.allCases.indices.contains(sender.tag) else { return }
        let field = LabelField.allCases[sender.tag]
        let visible = sender.state == .on
        onEdit?(visible ? "Show \(field.title)" : "Hide \(field.title)", { part in
            part.setLabel(field, visible: visible)
        })
    }

    @objc private func pinNamesToggled(_ sender: NSButton) {
        let visible = sender.state == .on
        onEdit?(visible ? "Show Pin Names" : "Hide Pin Names", { part in
            part.setPinNames(visible: visible)
        })
    }

    @objc private func openDatasheet(_ sender: Any?) {
        let text = datasheetField.stringValue.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return }
        let url = text.contains("://") ? URL(string: text) : URL(fileURLWithPath: (text as NSString).expandingTildeInPath)
        if let url { NSWorkspace.shared.open(url) }
    }

    @objc private func addField(_ sender: Any?) {
        editInfo("Add Field") { $0.fields.append(PartField(name: "Field", value: "")) }
        DispatchQueue.main.async { [weak self] in
            guard let self, let count = self.part?.info?.fields.count, count > 0 else { return }
            self.fieldsTable.editColumn(0, row: count - 1, with: nil, select: true)
        }
    }

    @objc private func removeField(_ sender: Any?) {
        let row = fieldsTable.selectedRow >= 0 ? fieldsTable.selectedRow : (part?.info?.fields.count ?? 0) - 1
        guard row >= 0 else { return }
        editInfo("Remove Field") { info in
            if info.fields.indices.contains(row) { info.fields.remove(at: row) }
        }
    }

    // MARK: - Tables

    func numberOfRows(in tableView: NSTableView) -> Int {
        tableView === pinsTable ? pinRows.count : (part?.info?.fields.count ?? 0)
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        guard let id = tableColumn?.identifier.rawValue, let part else { return nil }
        if tableView === pinsTable {
            guard pinRows.indices.contains(row) else { return nil }
            let pin = part.items[pinRows[row]]
            switch id {
            case "number": return textCell(id, "\(pin.number)", action: #selector(pinEdited(_:)))
            case "name": return textCell(id, pin.text, action: #selector(pinEdited(_:)))
            default:
                let popup = NSPopUpButton(frame: .zero, pullsDown: false)
                popup.addItems(withTitles: PinType.allCases.map(\.title))
                popup.selectItem(at: PinType.allCases.firstIndex(of: pin.pinType ?? .passive) ?? 0)
                popup.controlSize = .small
                popup.isBordered = false
                popup.target = self
                popup.action = #selector(pinTypeChanged(_:))
                return popup
            }
        }
        guard let fields = part.info?.fields, fields.indices.contains(row) else { return nil }
        let value = id == "fieldName" ? fields[row].name : fields[row].value
        return textCell(id, value, action: #selector(extraFieldEdited(_:)))
    }

    private func textCell(_ id: String, _ value: String, action: Selector) -> NSTextField {
        let field = NSTextField(string: value)
        field.identifier = NSUserInterfaceItemIdentifier(id)
        field.isBordered = false
        field.drawsBackground = false
        field.isEditable = true
        field.lineBreakMode = .byTruncatingTail
        field.target = self
        field.action = action
        field.cell?.sendsActionOnEndEditing = true
        return field
    }

    @objc private func pinEdited(_ sender: NSTextField) {
        let row = pinsTable.row(for: sender)
        guard pinRows.indices.contains(row), let part else { return }
        let item = pinRows[row]
        let text = sender.stringValue.trimmingCharacters(in: .whitespaces)
        if sender.identifier?.rawValue == "number" {
            guard let number = Int(text), number != part.items[item].number else {
                sender.stringValue = "\(part.items[item].number)"
                return
            }
            onEdit?("Change Pin Number", { $0.items[item].number = number })
        } else {
            guard text != part.items[item].text else { return }
            onEdit?("Change Pin Name", { $0.items[item].text = text })
        }
    }

    @objc private func pinTypeChanged(_ sender: NSPopUpButton) {
        let row = pinsTable.row(for: sender)
        guard pinRows.indices.contains(row), PinType.allCases.indices.contains(sender.indexOfSelectedItem) else { return }
        let item = pinRows[row]
        let type = PinType.allCases[sender.indexOfSelectedItem]
        onEdit?("Change Pin Type", { $0.items[item].pinType = type })
    }

    @objc private func extraFieldEdited(_ sender: NSTextField) {
        let row = fieldsTable.row(for: sender)
        let isName = sender.identifier?.rawValue == "fieldName"
        let text = sender.stringValue
        guard let fields = part?.info?.fields, fields.indices.contains(row) else { return }
        guard (isName ? fields[row].name : fields[row].value) != text else { return }
        editInfo("Change Field") { info in
            guard info.fields.indices.contains(row) else { return }
            if isName { info.fields[row].name = text } else { info.fields[row].value = text }
        }
    }
}

private final class FlippedView: NSView {
    override var isFlipped: Bool { true }
}
