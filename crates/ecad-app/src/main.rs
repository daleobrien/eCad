//! eCad — a schematic editor for macOS, built with GPUI.
//!
//! Pass a converted `.ecad` file as the first argument to open it:
//!
//! ```sh
//! make convert FILES=drawing.ecad && cargo run -p ecad-app -- drawing.ecad.new
//! ```

mod render;
mod sheet_view;

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use ecad_core::Drawing;
use gpui::prelude::*;
use gpui::*;
use sheet_view::SheetView;

gpui::actions!(
    ecad,
    [
        Quit,
        NewWindow,
        Open,
        Save,
        SaveAs,
        ExportBom,
        ExportNetlist,
        ExportSvg,
        ExportManufacturing,
        NewIc,
        Annotate,
        Route,
        Upgrade,
        Undo,
        Redo,
        Find,
        ImportKicadFootprint,
        ImportKicadSymbols,
        ImportKicadSchematic,
        OpenRecent,
    ]
);

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &NewWindow, cx| {
            let _ = open_window(cx, Drawing::new_drawing(), "Untitled".to_string(), None);
        });

        // Menu actions act on the active window's sheet.
        cx.on_action(|_: &Open, cx| {
            with_sheet(cx, |view, _window, cx| view.open(cx));
        });
        cx.on_action(|_: &Save, cx| {
            with_sheet(cx, |view, window, cx| view.save(window, cx));
        });
        cx.on_action(|_: &SaveAs, cx| {
            with_sheet(cx, |view, _window, cx| view.save_as(cx));
        });
        cx.on_action(|_: &ExportBom, cx| {
            with_sheet(cx, |view, _window, cx| view.export_bom(cx));
        });
        cx.on_action(|_: &ExportNetlist, cx| {
            with_sheet(cx, |view, _window, cx| view.export_netlist(cx));
        });
        cx.on_action(|_: &ExportSvg, cx| {
            with_sheet(cx, |view, _window, cx| view.export_svg(cx));
        });
        cx.on_action(|_: &ExportManufacturing, cx| {
            with_sheet(cx, |view, _window, cx| view.export_manufacturing(cx));
        });
        cx.on_action(|_: &NewIc, cx| {
            with_sheet(cx, |view, window, cx| view.open_pin_dialog(window, cx));
        });
        cx.on_action(|_: &Annotate, cx| {
            with_sheet(cx, |view, _window, cx| view.annotate(cx));
        });
        cx.on_action(|_: &Route, cx| {
            with_sheet(cx, |view, _window, cx| view.toggle_routing(cx));
        });
        cx.on_action(|_: &Upgrade, cx| {
            with_sheet(cx, |view, _window, cx| view.upgrade_library_files(cx));
        });
        cx.on_action(|_: &Undo, cx| {
            with_sheet(cx, |view, _window, cx| {
                view.undo();
                cx.notify();
            });
        });
        cx.on_action(|_: &Redo, cx| {
            with_sheet(cx, |view, _window, cx| {
                view.redo();
                cx.notify();
            });
        });
        cx.on_action(|_: &Find, cx| {
            with_sheet(cx, |view, _window, cx| view.start_find(cx));
        });
        cx.on_action(|_: &ImportKicadFootprint, cx| {
            with_sheet(cx, |view, _window, cx| view.import_kicad_footprint(cx));
        });
        cx.on_action(|_: &ImportKicadSymbols, cx| {
            with_sheet(cx, |view, _window, cx| view.import_kicad_symbols(cx));
        });
        cx.on_action(|_: &ImportKicadSchematic, cx| {
            with_sheet(cx, |view, _window, cx| view.import_kicad_schematic(cx));
        });
        cx.on_action(|_: &OpenRecent, cx| {
            match recent_files().into_iter().find(|path| path.is_file()) {
                Some(path) => with_sheet(cx, move |view, _window, cx| view.load_path(&path, cx)),
                None => eprintln!("no recent drawing to reopen"),
            }
        });

        // Key equivalents, shown beside the menu items on macOS.
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-n", NewWindow, None),
            KeyBinding::new("cmd-o", Open, None),
            KeyBinding::new("cmd-s", Save, None),
            KeyBinding::new("shift-cmd-s", SaveAs, None),
            KeyBinding::new("cmd-z", Undo, None),
            KeyBinding::new("shift-cmd-z", Redo, None),
            KeyBinding::new("cmd-f", Find, None),
        ]);

        cx.set_menus(menus());

        let (drawing, name, path) = load_initial();
        if let Err(error) = open_window(cx, drawing, name, path) {
            eprintln!("could not open the eCad window: {error:#}");
        }

        cx.activate(true);
    });
}

/// Run `f` on the active window's [`SheetView`], if the active window is one.
///
/// Menu and key actions are dispatched from inside the active window's update,
/// which means the window is briefly taken out of the app while our global
/// listener runs. Re-entering it right away fails with `window not found`, so
/// the work is deferred until the window is available again.
fn with_sheet(
    cx: &mut App,
    f: impl FnOnce(&mut SheetView, &mut Window, &mut Context<SheetView>) + 'static,
) {
    let handle = cx
        .active_window()
        .and_then(|w| w.downcast::<SheetView>())
        .or_else(|| {
            cx.windows()
                .into_iter()
                .find_map(|w| w.downcast::<SheetView>())
        });
    match handle {
        Some(handle) => cx.defer(move |cx| {
            if let Err(error) = handle.update(cx, |view, window, cx| f(view, window, cx)) {
                eprintln!("menu action failed: {error:#}");
            }
        }),
        None => eprintln!("no eCad window to act on"),
    }
}

fn load_initial() -> (Drawing, String, Option<PathBuf>) {
    if let Some(arg) = std::env::args().nth(1) {
        let path = PathBuf::from(&arg);
        match ecad_core::document::load_drawing(&path) {
            Ok(drawing) => {
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled")
                    .to_string();
                add_recent(&path);
                return (drawing, name, Some(path));
            }
            Err(error) => eprintln!("could not open {arg}: {error:#}"),
        }
    }
    (Drawing::new_drawing(), "Untitled".to_string(), None)
}

fn open_window(
    cx: &mut App,
    drawing: Drawing,
    name: String,
    path: Option<PathBuf>,
) -> Result<WindowHandle<SheetView>> {
    let bounds = WindowBounds::Windowed(load_window_bounds(cx));
    let options = WindowOptions {
        window_bounds: Some(bounds),
        window_min_size: Some(size(px(640.0), px(420.0))),
        titlebar: Some(TitlebarOptions {
            title: Some(format!("eCad — {name}").into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        ..Default::default()
    };
    cx.open_window(options, move |_window, cx| {
        cx.new(move |cx| SheetView::new(drawing, name, path, cx))
    })
}

/// eCad's Application Support folder, if we can find the home directory.
pub(crate) fn app_support_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/eCad"))
}

fn recent_path() -> Option<PathBuf> {
    app_support_dir().map(|dir| dir.join("recent.txt"))
}

fn recent_store() -> &'static Mutex<Vec<PathBuf>> {
    static RECENT: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
    RECENT.get_or_init(|| {
        let mut list = Vec::new();
        if let Some(path) = recent_path() {
            if let Ok(text) = std::fs::read_to_string(path) {
                for line in text.lines() {
                    let line = line.trim();
                    if !line.is_empty() {
                        list.push(PathBuf::from(line));
                    }
                }
            }
        }
        Mutex::new(list)
    })
}

pub(crate) fn recent_files() -> Vec<PathBuf> {
    recent_store()
        .lock()
        .map(|list| list.clone())
        .unwrap_or_default()
}

/// Remember a drawing at the top of the recent list (used by Open and Save).
pub(crate) fn add_recent(path: &std::path::Path) {
    if let Ok(mut list) = recent_store().lock() {
        list.retain(|p| p != path);
        list.insert(0, path.to_path_buf());
        list.truncate(10);
    }
    if let Some(file) = recent_path() {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = recent_files()
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let _ = std::fs::write(file, text);
    }
}

/// The window's saved size and position, or a sensible default.
fn load_window_bounds(cx: &App) -> Bounds<Pixels> {
    if let Some(dir) = app_support_dir() {
        if let Ok(text) = std::fs::read_to_string(dir.join("window_state.txt")) {
            let nums: Vec<f32> = text
                .split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            if nums.len() == 4 && nums[2] >= 300.0 && nums[3] >= 200.0 {
                return Bounds::new(
                    point(px(nums[0]), px(nums[1])),
                    size(px(nums[2]), px(nums[3])),
                );
            }
        }
    }
    Bounds::centered(None, size(px(1200.0), px(800.0)), cx)
}

fn menus() -> Vec<Menu> {
    vec![
        Menu {
            name: "eCad".into(),
            items: vec![
                MenuItem::action("New Window", NewWindow),
                MenuItem::separator(),
                MenuItem::action("Quit eCad", Quit),
            ],
        },
        Menu {
            name: "File".into(),
            items: vec![
                MenuItem::action("New Window", NewWindow),
                MenuItem::separator(),
                MenuItem::action("Open…", Open),
                MenuItem::action("Open Recent", OpenRecent),
                MenuItem::action("Save", Save),
                MenuItem::action("Save As…", SaveAs),
                MenuItem::separator(),
                MenuItem::submenu(Menu {
                    name: "Export".into(),
                    items: vec![
                        MenuItem::action("BOM (CSV)", ExportBom),
                        MenuItem::action("KiCad Netlist", ExportNetlist),
                        MenuItem::action("SVG", ExportSvg),
                        MenuItem::action("Manufacturing Files…", ExportManufacturing),
                    ],
                }),
                MenuItem::separator(),
                MenuItem::action("Quit eCad", Quit),
            ],
        },
        Menu {
            name: "Edit".into(),
            items: vec![
                MenuItem::action("Undo", Undo),
                MenuItem::action("Redo", Redo),
                MenuItem::separator(),
                MenuItem::action("Find…", Find),
            ],
        },
        Menu {
            name: "Tools".into(),
            items: vec![
                MenuItem::action("New IC…", NewIc),
                MenuItem::action("Annotate Parts", Annotate),
                MenuItem::separator(),
                MenuItem::action("Route Tracks", Route),
                MenuItem::separator(),
                MenuItem::action("Upgrade Files…", Upgrade),
                MenuItem::separator(),
                MenuItem::action("Import KiCad Footprint…", ImportKicadFootprint),
                MenuItem::action("Import KiCad Symbols…", ImportKicadSymbols),
                MenuItem::action("Import KiCad Schematic…", ImportKicadSchematic),
            ],
        },
    ]
}
