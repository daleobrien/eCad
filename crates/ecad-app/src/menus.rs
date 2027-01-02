//! The menus: one list, which macOS shows in its menu bar, and elsewhere
//! the toolbar's menu button drops down (`sheet_view/menu_button.rs`).

use std::path::PathBuf;

use gpui::{Action, Menu, MenuItem};

use crate::*;

/// The menus as they're shown here.
pub(crate) fn menus() -> Vec<Menu> {
    if cfg!(target_family = "wasm") {
        in_a_page(all())
    } else {
        all()
    }
}

/// What a browser's page can do of `menus`: it has one window that it can't
/// close, and no folders to show.
pub(crate) fn in_a_page(menus: Vec<Menu>) -> Vec<Menu> {
    let cannot: [&dyn Action; 4] = [&NewWindow, &Quit, &ChooseLibraryFolder, &ShowLibraryFolder];
    let mut menus: Vec<Menu> = menus
        .into_iter()
        .map(|menu| {
            let mut items: Vec<MenuItem> = Vec::new();
            for item in menu.items {
                let keep = match &item {
                    MenuItem::Action { action, .. } => {
                        !cannot.iter().any(|no| action.partial_eq(*no))
                    }
                    // Not first, nor after another.
                    MenuItem::Separator => {
                        !matches!(items.last(), None | Some(MenuItem::Separator))
                    }
                    _ => true,
                };
                if keep {
                    items.push(item);
                }
            }
            if matches!(items.last(), Some(MenuItem::Separator)) {
                items.pop();
            }
            Menu { items, ..menu }
        })
        .filter(|menu| !menu.items.is_empty())
        .collect();
    if let Some(file) = menus.iter_mut().find(|menu| menu.name == "File") {
        file.items
            .insert(0, MenuItem::action("New Drawing", NewDrawing));
    }
    menus
}

/// Every menu.
fn all() -> Vec<Menu> {
    vec![
        Menu {
            disabled: false,
            name: "eCad".into(),
            items: vec![
                MenuItem::action("New Window", NewWindow),
                MenuItem::separator(),
                MenuItem::action("Quit eCad", Quit),
            ],
        },
        Menu {
            disabled: false,
            name: "File".into(),
            items: vec![
                MenuItem::action("New Window", NewWindow),
                MenuItem::separator(),
                MenuItem::action("Open…", Open),
                open_recent_menu(),
                MenuItem::action("Examples…", Examples),
                MenuItem::action("Save", Save),
                MenuItem::action("Save As…", SaveAs),
                MenuItem::action("Save as Text (for Version Control)", SaveAsText),
                MenuItem::action("Save Compressed", SaveCompressed),
                MenuItem::action("Compare With…", CompareVersions),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    disabled: false,
                    name: "Export".into(),
                    items: vec![
                        MenuItem::action("BOM (CSV)", ExportBom),
                        MenuItem::action("KiCad Netlist", ExportNetlist),
                        MenuItem::action("SVG", ExportSvg),
                        MenuItem::action("PDF", ExportPdf),
                        MenuItem::action("Manufacturing Files…", ExportManufacturing),
                        MenuItem::action("Board (STEP)…", ExportStep),
                        MenuItem::action("KiCad Board…", ExportKicadBoard),
                    ],
                }),
                MenuItem::submenu(Menu {
                    disabled: false,
                    name: "Import".into(),
                    items: vec![
                        MenuItem::action("KiCad Footprint…", ImportKicadFootprint),
                        MenuItem::action("KiCad Symbols…", ImportKicadSymbols),
                        MenuItem::action("KiCad Schematic…", ImportKicadSchematic),
                        MenuItem::action("KiCad Board…", ImportKicadBoard),
                        MenuItem::action("Board Outline (DXF)…", ImportBoardOutline),
                    ],
                }),
                MenuItem::action("Print…", Print),
                MenuItem::separator(),
                MenuItem::action("New Part from Pin Table…", PartFromPinTable),
                MenuItem::action("Library Folder…", ChooseLibraryFolder),
                MenuItem::action("Show Library Folder", ShowLibraryFolder),
                MenuItem::action("Upgrade Files…", Upgrade),
                MenuItem::separator(),
                MenuItem::action("Quit eCad", Quit),
            ],
        },
        Menu {
            disabled: false,
            name: "Edit".into(),
            items: vec![
                MenuItem::action("Undo", Undo),
                MenuItem::action("Redo", Redo),
                MenuItem::action("History…", ShowHistory),
                MenuItem::separator(),
                MenuItem::action("Find…", Find),
                MenuItem::action("Find and Replace…", FindReplace),
                MenuItem::separator(),
                MenuItem::action("Annotate Parts…", Annotate),
                MenuItem::action("Tidy Sheet…", TidySheet),
                MenuItem::separator(),
                MenuItem::action("Route Tracks", Route),
                MenuItem::action("Add Copper Pour", AddPour),
                MenuItem::action("Draw Keep-out Area", DrawKeepout),
                MenuItem::action("Draw Cut-out", DrawCutout),
                MenuItem::action("Delete All Tracks and Vias…", DeleteAllTracks),
            ],
        },
        Menu {
            disabled: false,
            name: "View".into(),
            items: vec![
                MenuItem::action("Command Palette…", CommandPalette),
                MenuItem::separator(),
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::action("Zoom to Fit", ZoomToFit),
                MenuItem::separator(),
                MenuItem::action("Show or Hide Left Panel", ToggleLeftPanel),
                MenuItem::action("Show or Hide Properties", ToggleProperties),
                MenuItem::action("Show or Hide Mini-toolbar", ToggleMiniToolbar),
            ],
        },
    ]
}

/// File ▸ Open Recent, built from the stored list; greyed out (GPUI's
/// `Menu::disabled`) while there are none.
fn open_recent_menu() -> MenuItem {
    let files: Vec<PathBuf> = recent::files()
        .into_iter()
        .filter(|path| ecad_core::disk::is_file(path))
        .collect();
    if files.is_empty() {
        return MenuItem::submenu(Menu {
            disabled: true,
            name: "Open Recent".into(),
            items: Vec::new(),
        });
    }

    let mut items: Vec<MenuItem> = recent::labels(&files)
        .into_iter()
        .zip(files)
        .map(|(label, path)| MenuItem::action(label, OpenRecentFile { path }))
        .collect();
    items.push(MenuItem::separator());
    items.push(MenuItem::action("Clear Menu", ClearRecent));
    MenuItem::submenu(Menu {
        disabled: false,
        name: "Open Recent".into(),
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::{all, in_a_page};
    use gpui::MenuItem;

    fn names(items: &[MenuItem]) -> Vec<String> {
        let name = |item: &MenuItem| match item {
            MenuItem::Action { name, .. } => name.to_string(),
            MenuItem::Submenu(menu) => menu.name.to_string(),
            _ => "-".to_string(),
        };
        items.iter().map(name).collect()
    }

    #[test]
    fn a_page_is_offered_only_what_it_can_do() {
        let menus = in_a_page(all());
        let tops: Vec<_> = menus.iter().map(|menu| menu.name.to_string()).collect();
        assert_eq!(tops, ["File", "Edit", "View"]);
        let file = names(&menus[0].items);
        assert_eq!(file[..3], ["New Drawing", "Open…", "Open Recent"]);
        for gone in ["New Window", "Quit eCad", "Show Library Folder"] {
            assert!(!file.iter().any(|name| name == gone), "{gone}");
        }
        assert_ne!(file.last().unwrap(), "-");
        assert!(!file.windows(2).any(|pair| pair == ["-", "-"]));
    }
}
