//
//  AppDelegate.swift
//  eCad
//
//  Octopus eCad, rewritten in Swift for current macOS.
//  The 2002–2006 Objective-C original is in ../eCad (svn rev 258).
//

import AppKit
import UniformTypeIdentifiers

@main
final class AppDelegate: NSObject, NSApplicationDelegate {
    static func main() {
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.delegate = delegate
        app.mainMenu = MainMenu.make()
        // Create our controller before any document opens so it becomes the
        // shared document controller, letting an open file reuse an empty
        // untitled window. (Created after the menu so AppKit can add "Open
        // Recent" to the File menu.)
        _ = DocumentController()
        app.run()
    }

    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    @objc func showAbout(_ sender: Any?) {
        let credits = NSAttributedString(
            string: "Schematic and PCB drawing. Originally Octopus eCad (Objective-C, 2002–2006), rewritten in Swift in 2026.",
            attributes: [.font: NSFont.systemFont(ofSize: NSFont.smallSystemFontSize),
                         .foregroundColor: NSColor.secondaryLabelColor])
        NSApp.orderFrontStandardAboutPanel(options: [.credits: credits])
    }

    // MARK: - KiCad import

    /// Opens a KiCad schematic as a new, untitled drawing.
    @objc func importKiCadSchematic(_ sender: Any?) {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [UTType(filenameExtension: "kicad_sch") ?? .data]
        panel.message = "Choose a KiCad 6 or later schematic. It opens as a new eCad drawing."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            let result = try KiCadImport.schematic(at: url)
            let controller = NSDocumentController.shared
            guard let doc = try controller.makeUntitledDocument(ofType: controller.defaultType ?? "com.daleobrien.ecad.drawing") as? Document else { return }
            doc.drawing = result.drawing
            controller.addDocument(doc)
            doc.makeWindowControllers()
            doc.showWindows()
            doc.updateChangeCount(.changeDone)
            if !result.notes.isEmpty, let window = doc.windowControllers.first?.window {
                let alert = NSAlert()
                alert.messageText = "Imported \(url.lastPathComponent)"
                alert.informativeText = result.notes.joined(separator: "\n")
                alert.beginSheetModal(for: window)
            }
        } catch {
            NSAlert(error: error).runModal()
        }
    }

    /// Adds KiCad footprints (.kicad_mod files or .pretty folders) to the library's Footprints folder.
    @objc func importKiCadFootprints(_ sender: Any?) {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [UTType(filenameExtension: "kicad_mod") ?? .data, .folder]
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        panel.message = "Choose KiCad footprints (.kicad_mod) or footprint libraries (.pretty folders)."
        guard panel.runModal() == .OK else { return }
        let result = KiCadImport.importFootprints(from: panel.urls)
        let alert = NSAlert()
        alert.messageText = "Added \(result.written) footprint\(result.written == 1 ? "" : "s") to the library."
        alert.informativeText = result.failed.isEmpty
            ? "Set a part's Footprint to a footprint's name to use it on the PCB."
            : "Couldn't read: " + result.failed.prefix(10).joined(separator: "\n")
        alert.runModal()
    }

    /// Adds the symbols of KiCad .kicad_sym files to the library, under KiCad/<file name>.
    @objc func importKiCadSymbols(_ sender: Any?) {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [UTType(filenameExtension: "kicad_sym") ?? .data]
        panel.allowsMultipleSelection = true
        panel.message = "Choose KiCad symbol libraries. Their symbols are added to your parts library."
        guard panel.runModal() == .OK else { return }
        var written = 0
        var failures: [String] = []
        for url in panel.urls {
            let folder = LibraryViewController.libraryURL.appendingPathComponent("KiCad", isDirectory: true)
                .appendingPathComponent(url.deletingPathExtension().lastPathComponent, isDirectory: true)
            do {
                written += try KiCadImport.importSymbols(at: url, into: folder)
            } catch {
                failures.append("\(url.lastPathComponent): \(error.localizedDescription)")
            }
        }
        NotificationCenter.default.post(name: LibraryViewController.libraryChanged, object: nil)
        let alert = NSAlert()
        alert.messageText = "Added \(written) part\(written == 1 ? "" : "s") to the library."
        alert.informativeText = failures.isEmpty ? "They're in the KiCad folder of the library sidebar." : failures.joined(separator: "\n")
        alert.runModal()
    }
}

enum MainMenu {
    static func make() -> NSMenu {
        let bar = NSMenu()

        func submenu(_ title: String, _ build: (NSMenu) -> Void) -> NSMenu {
            let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            let menu = NSMenu(title: title)
            build(menu)
            item.submenu = menu
            bar.addItem(item)
            return menu
        }

        @discardableResult
        func add(_ menu: NSMenu, _ title: String, _ action: Selector?, _ key: String = "",
                 _ modifiers: NSEvent.ModifierFlags = .command, tag: Int = 0) -> NSMenuItem {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
            item.keyEquivalentModifierMask = modifiers
            item.tag = tag
            menu.addItem(item)
            return item
        }

        _ = submenu("eCad") { m in
            add(m, "About eCad", #selector(AppDelegate.showAbout(_:)))
            m.addItem(.separator())
            let services = NSMenu(title: "Services")
            add(m, "Services", nil).submenu = services
            NSApp.servicesMenu = services
            m.addItem(.separator())
            add(m, "Hide eCad", #selector(NSApplication.hide(_:)), "h")
            add(m, "Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option])
            add(m, "Show All", #selector(NSApplication.unhideAllApplications(_:)))
            m.addItem(.separator())
            add(m, "Quit eCad", #selector(NSApplication.terminate(_:)), "q")
        }

        _ = submenu("File") { m in
            add(m, "New", #selector(NSDocumentController.newDocument(_:)), "n")
            add(m, "Open…", #selector(NSDocumentController.openDocument(_:)), "o")
            // AppKit inserts and manages the "Open Recent" menu right after
            // "Open…" for document-based apps, so adding our own duplicates it.
            m.addItem(.separator())
            add(m, "Close", #selector(NSWindow.performClose(_:)), "w")
            add(m, "Save…", #selector(NSDocument.save(_:)), "s")
            add(m, "Duplicate", #selector(NSDocument.duplicate(_:)), "s", [.command, .shift])
            add(m, "Rename…", #selector(NSDocument.rename(_:)))
            add(m, "Move To…", #selector(NSDocument.move(_:)))
            add(m, "Revert to Saved", #selector(NSDocument.revertToSaved(_:)))
            add(m, "Export Bill of Materials…", #selector(DocumentWindowController.exportBillOfMaterials(_:)))
            add(m, "Export Netlist…", #selector(DocumentWindowController.exportNetlist(_:)))
            add(m, "Export KiCad Netlist…", #selector(DocumentWindowController.exportKiCadNetlist(_:)))
            add(m, "Export Manufacturing Files…", #selector(DocumentWindowController.exportManufacturingFiles(_:)))
            m.addItem(.separator())
            add(m, "Import KiCad Schematic…", #selector(AppDelegate.importKiCadSchematic(_:)))
            add(m, "Import KiCad Symbols…", #selector(AppDelegate.importKiCadSymbols(_:)))
            add(m, "Import KiCad Footprints…", #selector(AppDelegate.importKiCadFootprints(_:)))
            add(m, "Export PDF…", #selector(DocumentWindowController.exportPDF(_:)), "e", [.command, .option])
            add(m, "Export PNG…", #selector(DocumentWindowController.exportPNG(_:)))
            m.addItem(.separator())
            add(m, "Title Block…", #selector(DocumentWindowController.editTitleBlock(_:)), "t", [.command, .option])
            m.addItem(.separator())
            add(m, "Page Setup…", #selector(NSDocument.runPageLayout(_:)), "p", [.command, .shift])
            add(m, "Print…", #selector(NSDocument.printDocument(_:)), "p")
        }

        _ = submenu("Edit") { m in
            add(m, "Undo", Selector(("undo:")), "z")
            add(m, "Redo", Selector(("redo:")), "z", [.command, .shift])
            m.addItem(.separator())
            add(m, "Cut", #selector(SheetView.cut(_:)), "x")
            add(m, "Copy", #selector(SheetView.copy(_:)), "c")
            add(m, "Paste", #selector(SheetView.paste(_:)), "v")
            add(m, "Delete", #selector(SheetView.delete(_:)))
            add(m, "Select All", #selector(SheetView.selectAll(_:)), "a")
            m.addItem(.separator())
            add(m, "Find…", #selector(DocumentWindowController.findInDrawing(_:)), "f")
        }

        _ = submenu("Design") { m in
            for kind in PrimitiveKind.allCases {
                add(m, "Place \(kind.title)", #selector(DocumentWindowController.placePrimitive(_:)), tag: kind.tag)
            }
            m.addItem(.separator())
            add(m, "Rotate 90°", #selector(DocumentWindowController.rotateSelection(_:)), "r")
            add(m, "Rotate 45°", #selector(DocumentWindowController.rotateSelection45(_:)), "r", [.command, .option])
            add(m, "Flip Horizontally", #selector(DocumentWindowController.flipSelection(_:)), "f", [.command, .option])
            add(m, "Outline / Solid", #selector(DocumentWindowController.toggleFill(_:)), "l", [.command, .option])
            m.addItem(.separator())
            add(m, "Group", #selector(DocumentWindowController.groupSelection(_:)), "g")
            add(m, "Explode Part", #selector(DocumentWindowController.explodeSelection(_:)), "g", [.command, .shift])
            m.addItem(.separator())
            add(m, "Part Details", #selector(NSSplitViewController.toggleInspector(_:)), "i", [.command, .option])
            add(m, "New IC from Pin Table…", #selector(DocumentWindowController.newICFromPinTable(_:)), "i", [.command, .shift])
            add(m, "Annotate Parts", #selector(DocumentWindowController.annotateParts(_:)))
            add(m, "Check Design", #selector(DocumentWindowController.checkDesign(_:)), "e", [.command, .shift])
            add(m, "Mark Pin Not Connected (Q)", #selector(DocumentWindowController.toggleNoConnect(_:)))
            m.addItem(.separator())
            add(m, "Save as Library Part…", #selector(DocumentWindowController.saveSelectionAsLibraryPart(_:)), "s", [.command, .option])
            add(m, "Update from Library", #selector(DocumentWindowController.updateFromLibrary(_:)))
        }

        _ = submenu("Page") { m in
            add(m, "New Page", #selector(DocumentWindowController.addPage(_:)), "n", [.command, .option])
            add(m, "Rename Page…", #selector(DocumentWindowController.renamePage(_:)))
            add(m, "Delete Page", #selector(DocumentWindowController.deletePage(_:)))
            m.addItem(.separator())
            add(m, "Insert PCB", #selector(DocumentWindowController.insertPCB(_:)), "b", [.command, .option])
            add(m, "Update PCB from Schematic", #selector(DocumentWindowController.updateBoard(_:)), "u", [.command, .option])
            add(m, "PCB Settings…", #selector(DocumentWindowController.boardSize(_:)))
            add(m, "Place Vias", #selector(DocumentWindowController.placeVias(_:)))
            add(m, "Route on Top Layer", #selector(DocumentWindowController.routeOnTopLayer(_:)), "1", [.command, .option])
            add(m, "Route on Bottom Layer", #selector(DocumentWindowController.routeOnBottomLayer(_:)), "2", [.command, .option])
            add(m, "Add Ground Fill…", #selector(DocumentWindowController.addGroundFill(_:)))
            add(m, "Remove Ground Fill", #selector(DocumentWindowController.removeGroundFills(_:)))
            add(m, "Remove PCB", #selector(DocumentWindowController.removePCB(_:)))
            m.addItem(.separator())
            let sizes = NSMenu(title: "Sheet Size")
            for (i, sheet) in SheetSize.standard.enumerated() {
                add(sizes, "\(sheet.name)  (\(Int(sheet.size.width)) × \(Int(sheet.size.height)) mm)",
                    #selector(DocumentWindowController.setSheetSize(_:)), tag: i)
            }
            sizes.addItem(.separator())
            add(sizes, "Custom…", #selector(DocumentWindowController.customSheetSize(_:)))
            let sizeItem = NSMenuItem(title: "Sheet Size", action: nil, keyEquivalent: "")
            sizeItem.submenu = sizes
            m.addItem(sizeItem)
            m.addItem(.separator())
            add(m, "Next Page", #selector(DocumentWindowController.nextPage(_:)), "}")
            add(m, "Previous Page", #selector(DocumentWindowController.previousPage(_:)), "{")
        }

        _ = submenu("View") { m in
            add(m, "Zoom In", #selector(DocumentWindowController.zoomInSheet(_:)), "=")
            add(m, "Zoom Out", #selector(DocumentWindowController.zoomOutSheet(_:)), "-")
            add(m, "Zoom to Fit", #selector(DocumentWindowController.zoomToFitSheet(_:)), "0")
            m.addItem(.separator())
            add(m, "Show Library", #selector(NSSplitViewController.toggleSidebar(_:)), "s", [.command, .control])
            add(m, "Show Toolbar", #selector(NSWindow.toggleToolbarShown(_:)), "t", [.command, .option])
            add(m, "Customize Toolbar…", #selector(NSWindow.runToolbarCustomizationPalette(_:)))
        }

        let window = submenu("Window") { m in
            add(m, "Minimize", #selector(NSWindow.performMiniaturize(_:)), "m")
            add(m, "Zoom", #selector(NSWindow.performZoom(_:)))
            m.addItem(.separator())
            add(m, "Bring All to Front", #selector(NSApplication.arrangeInFront(_:)))
        }
        NSApp.windowsMenu = window

        let help = submenu("Help") { _ in }
        NSApp.helpMenu = help

        return bar
    }
}
