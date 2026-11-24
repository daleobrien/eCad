//
//  LibraryViewController.swift
//  eCad
//
//  The parts library (the original FSNodeInfo browser in the left drawer).
//  Shows a folder of saved .ecadpart files; drag one onto the sheet to place it.
//

import AppKit
import UniformTypeIdentifiers

final class LibraryNode: NSObject {
    let url: URL
    let isFolder: Bool
    private var cachedChildren: [LibraryNode]?

    /// Shown instead of the folder's name (for a library at the top of the list).
    var title: String?
    /// A library folder at the top of the sidebar.
    var isLibrary = false

    init(url: URL, isFolder: Bool, children: [LibraryNode]? = nil) {
        self.url = url
        self.isFolder = isFolder
        self.cachedChildren = children
    }

    var name: String {
        title ?? (isFolder ? url.lastPathComponent : url.deletingPathExtension().lastPathComponent)
    }

    var children: [LibraryNode] {
        if let cachedChildren { return cachedChildren }
        let keys: [URLResourceKey] = [.isDirectoryKey]
        let urls = (try? FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: keys,
                                                                   options: [.skipsHiddenFiles])) ?? []
        let nodes = urls.compactMap { child -> LibraryNode? in
            let folder = (try? child.resourceValues(forKeys: Set(keys)).isDirectory) ?? false
            guard folder || child.pathExtension == LibraryViewController.partExtension else { return nil }
            // Footprints have their own folder; the sidebar lists parts.
            if folder, child.lastPathComponent == "Footprints",
               LibraryViewController.libraryURLs.contains(where: { $0.standardizedFileURL == url.standardizedFileURL }) {
                return nil
            }
            return LibraryNode(url: child, isFolder: folder)
        }
        .sorted { a, b in
            if a.isFolder != b.isFolder { return a.isFolder }
            return a.name.localizedStandardCompare(b.name) == .orderedAscending
        }
        cachedChildren = nodes
        return nodes
    }
}

final class LibraryViewController: NSViewController, NSOutlineViewDataSource, NSOutlineViewDelegate {
    static let partExtension = "ecadpart"
    static let partType = UTType(exportedAs: "com.daleobrien.ecad.part")
    /// Posted when parts are added to the library from elsewhere.
    static let libraryChanged = Notification.Name("eCadLibraryChanged")
    private var libraryObserver: NSObjectProtocol?

    private let outline = NSOutlineView()
    private var root = LibraryNode(url: LibraryViewController.libraryURL, isFolder: true)
    private let search = NSSearchField()
    private let preview = PartPreviewView()
    private let previewCaption = NSTextField(wrappingLabelWithString: "")

    // MARK: - Revisions

    private static var revisions: [String: (date: Date, revision: String)] = [:]

    /// A fingerprint of a library file's contents (FNV-1a), cached until the
    /// file changes.
    static func revision(of url: URL) -> String? {
        let date = (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate ?? .distantPast
        if let cached = revisions[url.path], cached.date == date { return cached.revision }
        guard let data = try? Data(contentsOf: url) else { return nil }
        var hash: UInt64 = 0xcbf29ce484222325
        for byte in data {
            hash ^= UInt64(byte)
            hash = hash &* 0x100000001b3
        }
        let revision = String(hash, radix: 16)
        revisions[url.path] = (date, revision)
        return revision
    }

    static func revision(ofPath path: String) -> String? { revision(of: url(forPath: path)) }

    /// True when a placed copy was drawn from an older version of its library part.
    static func isOutdated(_ link: LibraryLink) -> Bool {
        guard let placed = link.revision, let current = revision(ofPath: link.path) else { return false }
        return placed != current
    }

    /// The Library folder of the source tree this copy was built from.
    private static let repositoryLibrary = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent()
        .appendingPathComponent("Library", isDirectory: true)

    private static func isFolder(_ url: URL) -> Bool {
        var folder: ObjCBool = false
        return FileManager.default.fileExists(atPath: url.path, isDirectory: &folder) && folder.boolValue
    }

    /// The library folders shown in the sidebar, in order (those that still
    /// exist). With none chosen: the repo's Library folder, else Application
    /// Support. The first is the main library: new library parts, imported
    /// symbols and footprints go there.
    static var libraryURLs: [URL] {
        get {
            var paths = UserDefaults.standard.stringArray(forKey: "LibraryPaths") ?? []
            if paths.isEmpty, let old = UserDefaults.standard.string(forKey: "LibraryPath") { paths = [old] }
            let chosen = paths.map { URL(fileURLWithPath: $0, isDirectory: true) }.filter(isFolder)
            if !chosen.isEmpty { return chosen }
            if isFolder(repositoryLibrary) { return [repositoryLibrary] }
            let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
                ?? URL(fileURLWithPath: NSHomeDirectory())
            return [support.appendingPathComponent("eCad/Library", isDirectory: true)]
        }
        set {
            UserDefaults.standard.set(newValue.map(\.path), forKey: "LibraryPaths")
        }
    }

    /// The main library (the first in the sidebar).
    static var libraryURL: URL { libraryURLs[0] }

    // MARK: - Files

    /// A library part file holds one part (older files may hold several,
    /// which are combined), drawn the right way up around the origin.
    static func saveDefinition(_ part: Part, to url: URL) throws {
        var definition = part
        definition.link = nil
        definition.explodedFrom = nil
        definition.info?.index = nil
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        try Gzip.compress(encoder.encode([definition])).write(to: url, options: .atomic)
    }

    /// Reads gzip-compressed or plain JSON part files.
    static func loadDefinition(at url: URL) throws -> Part {
        let parts = try JSONDecoder().decode([Part].self, from: Gzip.unwrap(Data(contentsOf: url)))
        return Part(items: parts.flatMap(\.items), info: parts.first { $0.info != nil }?.info)
    }

    /// Path of a file inside one of the library folders, relative to it.
    static func relativePath(of url: URL) -> String? {
        let file = url.standardizedFileURL.resolvingSymlinksInPath().path
        for library in libraryURLs {
            let root = library.standardizedFileURL.resolvingSymlinksInPath().path
            let prefix = root.hasSuffix("/") ? root : root + "/"
            if file.hasPrefix(prefix) { return String(file.dropFirst(prefix.count)) }
        }
        return nil
    }

    /// The file for a library path: in the first library folder that has it.
    static func url(forPath path: String) -> URL {
        for library in libraryURLs {
            let candidate = library.appendingPathComponent(path)
            if FileManager.default.fileExists(atPath: candidate.path) { return candidate }
        }
        return libraryURL.appendingPathComponent(path)
    }

    // MARK: - View

    override func loadView() {
        let container = NSView(frame: NSRect(x: 0, y: 0, width: 220, height: 600))

        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("name"))
        outline.addTableColumn(column)
        outline.outlineTableColumn = column
        outline.headerView = nil
        outline.style = .sourceList
        libraryObserver = NotificationCenter.default.addObserver(forName: Self.libraryChanged, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.reload() }
        }
        outline.dataSource = self
        outline.delegate = self
        // Parts are placed by dragging them onto the sheet (or copied to Finder).
        outline.setDraggingSourceOperationMask(.copy, forLocal: true)
        outline.setDraggingSourceOperationMask(.copy, forLocal: false)

        search.placeholderString = "Search parts"
        search.sendsSearchStringImmediately = true
        search.target = self
        search.action = #selector(searchChanged(_:))
        search.controlSize = .small
        search.translatesAutoresizingMaskIntoConstraints = false

        preview.translatesAutoresizingMaskIntoConstraints = false
        previewCaption.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        previewCaption.textColor = .secondaryLabelColor
        previewCaption.translatesAutoresizingMaskIntoConstraints = false

        let scroll = NSScrollView()
        scroll.documentView = outline
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.translatesAutoresizingMaskIntoConstraints = false

        let hint = NSTextField(wrappingLabelWithString: "Drag a part onto the sheet to place it. Use Design ▸ Save as Library Part… to save parts here.")
        hint.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        hint.textColor = .secondaryLabelColor
        hint.translatesAutoresizingMaskIntoConstraints = false

        let choose = NSButton(image: NSImage(systemSymbolName: "plus", accessibilityDescription: "Add a library folder") ?? NSImage(),
                              target: self, action: #selector(chooseFolder(_:)))
        choose.toolTip = "Add a library folder"
        let remove = NSButton(image: NSImage(systemSymbolName: "minus", accessibilityDescription: "Remove the selected library") ?? NSImage(),
                              target: self, action: #selector(removeLibrary(_:)))
        remove.toolTip = "Take the selected library folder out of the list (its files stay)"
        let reveal = NSButton(title: "Show in Finder", target: self, action: #selector(revealFolder(_:)))
        let refresh = NSButton(image: NSImage(systemSymbolName: "arrow.clockwise", accessibilityDescription: "Refresh") ?? NSImage(),
                               target: self, action: #selector(refreshClicked(_:)))
        for button in [choose, remove, reveal, refresh] {
            button.bezelStyle = .accessoryBarAction
            button.controlSize = .small
        }
        let buttons = NSStackView(views: [choose, reveal, refresh])
        buttons.spacing = 4
        buttons.translatesAutoresizingMaskIntoConstraints = false

        for view in [search, scroll, preview, previewCaption, hint, buttons] as [NSView] { container.addSubview(view) }
        NSLayoutConstraint.activate([
            search.topAnchor.constraint(equalTo: container.safeAreaLayoutGuide.topAnchor, constant: 6),
            search.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 8),
            search.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -8),
            scroll.topAnchor.constraint(equalTo: search.bottomAnchor, constant: 6),
            scroll.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            preview.topAnchor.constraint(equalTo: scroll.bottomAnchor, constant: 6),
            preview.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 8),
            preview.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -8),
            preview.heightAnchor.constraint(equalToConstant: 130),
            previewCaption.topAnchor.constraint(equalTo: preview.bottomAnchor, constant: 4),
            previewCaption.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 10),
            previewCaption.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -10),
            hint.topAnchor.constraint(equalTo: previewCaption.bottomAnchor, constant: 6),
            hint.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 10),
            hint.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -10),
            buttons.topAnchor.constraint(equalTo: hint.bottomAnchor, constant: 6),
            buttons.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 8),
            buttons.trailingAnchor.constraint(lessThanOrEqualTo: container.trailingAnchor, constant: -8),
            buttons.bottomAnchor.constraint(equalTo: container.bottomAnchor, constant: -8),
        ])
        view = container
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        try? FileManager.default.createDirectory(at: Self.libraryURL, withIntermediateDirectories: true)
        reload()
    }

    func reload() {
        let term = search.stringValue.trimmingCharacters(in: .whitespaces)
        if term.isEmpty {
            // One library: its contents at the top. Several: one folder each.
            let libraries = Self.libraryURLs
            if libraries.count == 1 {
                root = LibraryNode(url: libraries[0], isFolder: true)
            } else {
                let names = libraries.map(\.lastPathComponent)
                let nodes = libraries.map { url -> LibraryNode in
                    let node = LibraryNode(url: url, isFolder: true)
                    node.isLibrary = true
                    // Two libraries with the same name show their parent folder too.
                    if names.filter({ $0 == url.lastPathComponent }).count > 1 {
                        node.title = "\(url.lastPathComponent) (\(url.deletingLastPathComponent().lastPathComponent))"
                    }
                    return node
                }
                root = LibraryNode(url: libraries[0], isFolder: true, children: nodes)
            }
        } else {
            root = LibraryNode(url: Self.libraryURL, isFolder: true, children: Self.parts(matching: term))
        }
        outline.reloadData()
        if Self.libraryURLs.count > 1 {
            for node in root.children { outline.expandItem(node) }
        }
        showPreview(nil)
    }

    /// Every part file whose name or folder contains all the words searched for.
    private static func parts(matching term: String) -> [LibraryNode] {
        let words = term.lowercased().split(separator: " ").map(String.init)
        var found: [LibraryNode] = []
        for library in libraryURLs {
            guard let walker = FileManager.default.enumerator(at: library, includingPropertiesForKeys: nil,
                                                              options: [.skipsHiddenFiles]) else { continue }
            for case let url as URL in walker where url.pathExtension == partExtension {
                let haystack = (relativePath(of: url) ?? url.lastPathComponent).lowercased()
                if words.allSatisfy({ haystack.contains($0) }) { found.append(LibraryNode(url: url, isFolder: false)) }
            }
        }
        return found.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    @objc private func searchChanged(_ sender: Any?) { reload() }

    private func showPreview(_ node: LibraryNode?) {
        guard let node, !node.isFolder, let part = try? Self.loadDefinition(at: node.url) else {
            preview.part = nil
            previewCaption.stringValue = ""
            return
        }
        preview.part = part
        let info = part.info
        let pins = part.items.filter { $0.kind == .pin }.count
        previewCaption.stringValue = [info?.description, info?.footprint, pins > 0 ? "\(pins) pin\(pins == 1 ? "" : "s")" : nil]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    func outlineViewSelectionDidChange(_ notification: Notification) {
        showPreview(outline.item(atRow: outline.selectedRow) as? LibraryNode)
    }

    @objc private func refreshClicked(_ sender: Any?) { reload() }

    /// The selected item's folder (or file), else the main library.
    @objc private func revealFolder(_ sender: Any?) {
        let node = outline.item(atRow: outline.selectedRow) as? LibraryNode
        NSWorkspace.shared.activateFileViewerSelecting([node?.url ?? Self.libraryURL])
    }

    /// Adds library folders to the sidebar.
    @objc private func chooseFolder(_ sender: Any?) {
        guard let window = view.window else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.allowsMultipleSelection = true
        panel.directoryURL = Self.libraryURL.deletingLastPathComponent()
        panel.message = "Choose folders of eCad parts to add to the library sidebar."
        panel.beginSheetModal(for: window) { response in
            guard response == .OK else { return }
            var libraries = Self.libraryURLs
            for url in panel.urls where !libraries.contains(where: { $0.standardizedFileURL == url.standardizedFileURL }) {
                libraries.append(url)
            }
            Self.libraryURLs = libraries
            NotificationCenter.default.post(name: Self.libraryChanged, object: nil)
        }
    }

    /// Takes the selected library folder out of the sidebar; its files stay.
    @objc private func removeLibrary(_ sender: Any?) {
        var libraries = Self.libraryURLs
        guard libraries.count > 1, let node = outline.item(atRow: outline.selectedRow) as? LibraryNode,
              let i = libraries.firstIndex(where: { node.url.standardizedFileURL.path.hasPrefix($0.standardizedFileURL.path) }) else {
            NSSound.beep()
            return
        }
        libraries.remove(at: i)
        Self.libraryURLs = libraries
        NotificationCenter.default.post(name: Self.libraryChanged, object: nil)
    }

    // MARK: - Outline

    func outlineView(_ outlineView: NSOutlineView, pasteboardWriterForItem item: Any) -> NSPasteboardWriting? {
        guard let node = item as? LibraryNode, !node.isFolder else { return nil }
        return node.url as NSURL
    }

    func outlineView(_ outlineView: NSOutlineView, numberOfChildrenOfItem item: Any?) -> Int {
        ((item as? LibraryNode) ?? root).children.count
    }

    func outlineView(_ outlineView: NSOutlineView, child index: Int, ofItem item: Any?) -> Any {
        ((item as? LibraryNode) ?? root).children[index]
    }

    func outlineView(_ outlineView: NSOutlineView, isItemExpandable item: Any) -> Bool {
        (item as? LibraryNode)?.isFolder ?? false
    }

    func outlineView(_ outlineView: NSOutlineView, viewFor tableColumn: NSTableColumn?, item: Any) -> NSView? {
        guard let node = item as? LibraryNode else { return nil }
        let id = NSUserInterfaceItemIdentifier("LibraryCell")
        let cell = (outlineView.makeView(withIdentifier: id, owner: self) as? NSTableCellView) ?? makeCell(id)
        cell.textField?.stringValue = node.name
        cell.toolTip = node.isLibrary ? node.url.path : Self.relativePath(of: node.url)
        cell.imageView?.image = NSImage(systemSymbolName: node.isLibrary ? "books.vertical" : node.isFolder ? "folder" : "cpu",
                                        accessibilityDescription: nil)
        return cell
    }

    private func makeCell(_ id: NSUserInterfaceItemIdentifier) -> NSTableCellView {
        let cell = NSTableCellView()
        cell.identifier = id
        let image = NSImageView()
        let text = NSTextField(labelWithString: "")
        text.lineBreakMode = .byTruncatingTail
        image.translatesAutoresizingMaskIntoConstraints = false
        text.translatesAutoresizingMaskIntoConstraints = false
        cell.addSubview(image)
        cell.addSubview(text)
        cell.imageView = image
        cell.textField = text
        NSLayoutConstraint.activate([
            image.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: 2),
            image.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
            image.widthAnchor.constraint(equalToConstant: 16),
            image.heightAnchor.constraint(equalToConstant: 16),
            text.leadingAnchor.constraint(equalTo: image.trailingAnchor, constant: 6),
            text.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: -2),
            text.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
        ])
        return cell
    }
}

/// A part drawn to fit a small box, for the library sidebar.
final class PartPreviewView: NSView {
    var part: Part? {
        didSet { needsDisplay = true }
    }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.white.setFill()
        let frame = NSBezierPath(roundedRect: bounds, xRadius: 6, yRadius: 6)
        frame.fill()
        NSColor.separatorColor.setStroke()
        frame.stroke()
        guard let part, !part.items.isEmpty else { return }
        let b = part.bounds
        guard b.width > 0 || b.height > 0 else { return }
        let inset = bounds.insetBy(dx: 10, dy: 10)
        let scale = min(inset.width / max(b.width, 1), inset.height / max(b.height, 1), 4)
        NSGraphicsContext.saveGraphicsState()
        let t = NSAffineTransform()
        t.translateX(by: inset.midX, yBy: inset.midY)
        t.scale(by: scale)
        t.translateX(by: -b.midX, yBy: -b.midY)
        t.concat()
        for item in part.items { item.draw(color: .black) }
        NSGraphicsContext.restoreGraphicsState()
    }
}
