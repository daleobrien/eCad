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

    init(url: URL, isFolder: Bool) {
        self.url = url
        self.isFolder = isFolder
    }

    var name: String {
        isFolder ? url.lastPathComponent : url.deletingPathExtension().lastPathComponent
    }

    var children: [LibraryNode] {
        if let cachedChildren { return cachedChildren }
        let keys: [URLResourceKey] = [.isDirectoryKey]
        let urls = (try? FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: keys,
                                                                   options: [.skipsHiddenFiles])) ?? []
        let nodes = urls.compactMap { child -> LibraryNode? in
            let folder = (try? child.resourceValues(forKeys: Set(keys)).isDirectory) ?? false
            guard folder || child.pathExtension == LibraryViewController.partExtension else { return nil }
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

    /// The Library folder of the source tree this copy was built from.
    private static let repositoryLibrary = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent()
        .appendingPathComponent("Library", isDirectory: true)

    /// The folder chosen with Folder… if it still exists, else the repo's
    /// Library folder, else Application Support.
    static var libraryURL: URL {
        get {
            func isFolder(_ url: URL) -> Bool {
                var folder: ObjCBool = false
                return FileManager.default.fileExists(atPath: url.path, isDirectory: &folder) && folder.boolValue
            }
            if let path = UserDefaults.standard.string(forKey: "LibraryPath") {
                let chosen = URL(fileURLWithPath: path, isDirectory: true)
                if isFolder(chosen) { return chosen }
            }
            if isFolder(repositoryLibrary) { return repositoryLibrary }
            let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
                ?? URL(fileURLWithPath: NSHomeDirectory())
            return support.appendingPathComponent("eCad/Library", isDirectory: true)
        }
        set {
            UserDefaults.standard.set(newValue.path, forKey: "LibraryPath")
        }
    }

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

    /// Path of a file inside the library folder, relative to it.
    static func relativePath(of url: URL) -> String? {
        let root = libraryURL.standardizedFileURL.resolvingSymlinksInPath().path
        let file = url.standardizedFileURL.resolvingSymlinksInPath().path
        let prefix = root.hasSuffix("/") ? root : root + "/"
        return file.hasPrefix(prefix) ? String(file.dropFirst(prefix.count)) : nil
    }

    static func url(forPath path: String) -> URL {
        libraryURL.appendingPathComponent(path)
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

        let scroll = NSScrollView()
        scroll.documentView = outline
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.translatesAutoresizingMaskIntoConstraints = false

        let hint = NSTextField(wrappingLabelWithString: "Drag a part onto the sheet to place it. Use Design ▸ Save as Library Part… to save parts here.")
        hint.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        hint.textColor = .secondaryLabelColor
        hint.translatesAutoresizingMaskIntoConstraints = false

        let choose = NSButton(title: "Folder…", target: self, action: #selector(chooseFolder(_:)))
        let reveal = NSButton(title: "Show in Finder", target: self, action: #selector(revealFolder(_:)))
        let refresh = NSButton(image: NSImage(systemSymbolName: "arrow.clockwise", accessibilityDescription: "Refresh") ?? NSImage(),
                               target: self, action: #selector(refreshClicked(_:)))
        for button in [choose, reveal, refresh] {
            button.bezelStyle = .accessoryBarAction
            button.controlSize = .small
        }
        let buttons = NSStackView(views: [choose, reveal, refresh])
        buttons.spacing = 4
        buttons.translatesAutoresizingMaskIntoConstraints = false

        container.addSubview(scroll)
        container.addSubview(hint)
        container.addSubview(buttons)
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: container.safeAreaLayoutGuide.topAnchor),
            scroll.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            hint.topAnchor.constraint(equalTo: scroll.bottomAnchor, constant: 6),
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
        root = LibraryNode(url: Self.libraryURL, isFolder: true)
        outline.reloadData()
    }

    @objc private func refreshClicked(_ sender: Any?) { reload() }

    @objc private func revealFolder(_ sender: Any?) {
        NSWorkspace.shared.activateFileViewerSelecting([Self.libraryURL])
    }

    @objc private func chooseFolder(_ sender: Any?) {
        guard let window = view.window else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.directoryURL = Self.libraryURL
        panel.message = "Choose the folder that holds your eCad parts library."
        panel.beginSheetModal(for: window) { [weak self] response in
            guard response == .OK, let url = panel.url else { return }
            Self.libraryURL = url
            self?.reload()
        }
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
        cell.imageView?.image = NSImage(systemSymbolName: node.isFolder ? "folder" : "cpu",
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
