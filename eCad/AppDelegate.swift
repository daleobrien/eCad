//
//  AppDelegate.swift
//  eCad
//
//  Octopus eCad, rewritten in Swift for current macOS.
//  The 2002–2006 Objective-C original is in ../eCad (svn rev 258).
//

import AppKit

@main
final class AppDelegate: NSObject, NSApplicationDelegate {
    static func main() {
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.delegate = delegate
        app.mainMenu = MainMenu.make()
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
            let recent = NSMenu(title: "Open Recent")
            recent.addItem(NSMenuItem(title: "Clear Menu", action: #selector(NSDocumentController.clearRecentDocuments(_:)), keyEquivalent: ""))
            add(m, "Open Recent", nil).submenu = recent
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
