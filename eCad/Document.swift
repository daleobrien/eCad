//
//  Document.swift
//  eCad
//
//  The original saved to a fixed ~/Desktop/OctopusArchive.txt with
//  NSArchiver. This is a normal NSDocument saving gzip-compressed JSON
//  (.ecad), with autosave, versions and snapshot-based undo.
//

import AppKit

final class Document: NSDocument {
    var drawing = Drawing.newDrawing()

    /// The page shown in the window, used for printing.
    var currentPageIndex = 0

    /// Called after any undoable change so the window can refresh.
    var onChange: (() -> Void)?

    private var lastCoalesced: (name: String, time: Date)?

    override class var autosavesInPlace: Bool { true }

    override func makeWindowControllers() {
        addWindowController(DocumentWindowController(document: self))
    }

    /// Minified JSON, gzip-compressed.
    override func data(ofType typeName: String) throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        return try Gzip.compress(encoder.encode(drawing))
    }

    /// Reads gzip-compressed or plain JSON (drawings saved before compression).
    override func read(from data: Data, ofType typeName: String) throws {
        var loaded = try JSONDecoder().decode(Drawing.self, from: Gzip.unwrap(data))
        if loaded.pages.isEmpty { loaded.pages = [Page(name: "Page 1")] }
        drawing = loaded
    }

    // MARK: - Changes and undo

    /// Apply an undoable change. With `coalescing`, rapid repeats of the same
    /// action (dragging in the colour panel, say) become one undo step.
    func perform(_ actionName: String, coalescing: Bool = false, _ body: (inout Drawing) -> Void) {
        let before = drawing
        body(&drawing)
        guard drawing != before else { return }

        let now = Date()
        if coalescing, let last = lastCoalesced, last.name == actionName, now.timeIntervalSince(last.time) < 1.5 {
            lastCoalesced = (actionName, now)
            updateChangeCount(.changeDone)
        } else {
            lastCoalesced = coalescing ? (actionName, now) : nil
            registerUndo(restoring: before, actionName: actionName)
        }
        onChange?()
    }

    /// Record that `old` is what undo should go back to. Used directly after
    /// live mouse drags, which change `drawing` as they go.
    /// Redraw linked parts from their library files, as one undo step.
    /// Each copy keeps its place, reference number and value.
    @discardableResult
    func updateLinkedParts(only ids: Set<UUID>? = nil, path: String? = nil) -> (updated: Int, missing: [String]) {
        var cache: [String: Part?] = [:]
        func definition(_ path: String) -> Part? {
            if let cached = cache[path] { return cached }
            let loaded = try? LibraryViewController.loadDefinition(at: LibraryViewController.url(forPath: path))
            cache[path] = .some(loaded)
            return loaded
        }
        var updated = 0
        var missing = Set<String>()
        var result = drawing
        for p in result.pages.indices {
            for i in result.pages[p].parts.indices {
                let part = result.pages[p].parts[i]
                guard let link = part.link, ids?.contains(part.id) ?? true,
                      path == nil || link.path == path else { continue }
                guard let source = definition(link.path) else {
                    missing.insert(link.path)
                    continue
                }
                var current = link
                current.revision = LibraryViewController.revision(ofPath: link.path)
                var fresh = Part(id: part.id, items: source.items.map { link.apply($0) }, info: source.info, link: current)
                if fresh.info != nil, let old = part.info {
                    fresh.info?.index = old.index
                    if !old.value.isEmpty { fresh.info?.value = old.value }
                }
                // Pins marked not connected on this copy stay marked.
                let open = Set(part.items.filter { $0.kind == .pin && $0.noConnect == true }.map(\.number))
                for j in fresh.items.indices where fresh.items[j].kind == .pin && open.contains(fresh.items[j].number) {
                    fresh.items[j].noConnect = true
                }
                fresh.syncLabels()
                if fresh != part {
                    result.pages[p].parts[i] = fresh
                    updated += 1
                }
            }
        }
        if updated > 0 { perform("Update from Library") { $0 = result } }
        return (updated, missing.sorted())
    }

    func registerUndo(restoring old: Drawing, actionName: String) {
        guard let undoManager else { return }
        undoManager.registerUndo(withTarget: self) { doc in
            let current = doc.drawing
            doc.drawing = old
            doc.lastCoalesced = nil
            doc.registerUndo(restoring: current, actionName: actionName)
            doc.onChange?()
        }
        undoManager.setActionName(actionName)
    }

    // MARK: - Parts

    /// Number every part that has no reference yet (R?, Q? …), continuing
    /// from the highest number already used for that prefix.
    func annotate() {
        perform("Annotate Parts") { drawing in
            var used = drawing.usedIndices
            for p in drawing.pages.indices {
                drawing.pages[p].parts.number(using: &used)
            }
        }
    }

    /// Bill of materials as CSV: identical parts on one line with their references.
    func billOfMaterialsCSV() -> String {
        struct Key: Hashable {
            var name, value, footprint, manufacturer, description, datasheet: String
        }
        var groups: [Key: [String]] = [:]
        var order: [Key] = []
        for page in drawing.pages {
            for part in page.parts {
                guard let info = part.info else { continue }
                let key = Key(name: info.name, value: info.value, footprint: info.footprint,
                              manufacturer: info.manufacturer, description: info.description, datasheet: info.datasheet)
                if groups[key] == nil { order.append(key) }
                groups[key, default: []].append(info.reference)
            }
        }
        func csv(_ s: String) -> String {
            s.contains(where: { $0 == "," || $0 == "\"" || $0 == "\n" }) ? "\"" + s.replacingOccurrences(of: "\"", with: "\"\"") + "\"" : s
        }
        var lines = ["Quantity,References,Name,Value,Footprint,Manufacturer,Description,Datasheet"]
        for key in order {
            let refs = (groups[key] ?? []).sorted { $0.localizedStandardCompare($1) == .orderedAscending }
            lines.append([String(refs.count), refs.joined(separator: " "), key.name, key.value, key.footprint,
                          key.manufacturer, key.description, key.datasheet].map(csv).joined(separator: ","))
        }
        return lines.joined(separator: "\n") + "\n"
    }

    // MARK: - Printing

    override func printOperation(withSettings printSettings: [NSPrintInfo.AttributeKey: Any]) throws -> NSPrintOperation {
        let index = min(max(currentPageIndex, 0), drawing.pages.count - 1)
        let view = printingView(page: index)
        let info = (printInfo.copy() as? NSPrintInfo) ?? printInfo
        info.orientation = .landscape
        info.horizontalPagination = .fit
        info.verticalPagination = .fit
        info.isHorizontallyCentered = true
        info.isVerticallyCentered = true
        let operation = NSPrintOperation(view: view, printInfo: info)
        operation.jobTitle = "\(displayName ?? "eCad") – \(drawing.pages[index].name)"
        return operation
    }
}

/// Opens a file into the window that is already showing an empty untitled
/// drawing, so picking a recent document doesn't leave a blank window behind.
final class DocumentController: NSDocumentController {
    override func openDocument(withContentsOf url: URL, display displayDocument: Bool,
                               completionHandler: @escaping (NSDocument?, Bool, Error?) -> Void) {
        let blank = displayDocument
            ? (currentDocument as? Document).flatMap { Self.isBlank($0) ? $0 : nil }
            : nil
        super.openDocument(withContentsOf: url, display: displayDocument) { document, alreadyOpen, error in
            // Close the empty untitled document only once the file has opened,
            // so a failed open never leaves the app without a window.
            if error == nil, let document, let blank, blank !== document {
                blank.close()
            }
            completionHandler(document, alreadyOpen, error)
        }
    }

    /// An untitled drawing with nothing on any page.
    private static func isBlank(_ document: Document) -> Bool {
        guard document.fileURL == nil else { return false }
        let drawing = document.drawing
        if drawing.titleBlock != nil { return false }
        return drawing.pages.allSatisfy { $0.parts.isEmpty && $0.board == nil }
    }
}

// MARK: - Reference numbers

extension Drawing {
    /// Reference numbers in use on every page, by prefix (R, C, U…).
    var usedIndices: [String: Set<Int>] {
        var used: [String: Set<Int>] = [:]
        for page in pages {
            for part in page.parts {
                if let info = part.info, let index = info.index {
                    used[info.prefix.uppercased(), default: []].insert(index)
                }
            }
        }
        return used
    }
}

extension Array where Element == Part {
    /// Give each unnumbered part ("R?") the lowest free number for its
    /// prefix, so the first U is U1 and the next U2.
    mutating func number(using used: inout [String: Set<Int>]) {
        for i in indices {
            guard var info = self[i].info, info.index == nil else { continue }
            let key = info.prefix.uppercased()
            var n = 1
            while used[key, default: []].contains(n) { n += 1 }
            used[key, default: []].insert(n)
            info.index = n
            self[i].info = info
            self[i].syncLabels()
        }
    }
}
