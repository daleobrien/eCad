//! eCad — a schematic editor for macOS, built on GPUI.
//!
//! This is the walking skeleton for the Rust port: it opens one window and
//! draws an empty A3 sheet with the alignment-dot grid. Everything else (the
//! document model, editing tools, library sidebar) is layered on from here.

mod sheet_view;

use gpui::prelude::*;
use gpui::*;
use sheet_view::SheetView;

gpui::actions!(ecad, [Quit, NewWindow]);

fn main() {
    Application::new().run(|cx: &mut App| {
        // Menu commands. Only the app menu is wired for now; File/Edit/Design
        // menus arrive with the document layer.
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &NewWindow, cx| {
            let _ = open_sheet_window(cx);
        });

        cx.set_menus(menus());

        if let Err(error) = open_sheet_window(cx) {
            eprintln!("could not open the eCad window: {error:#}");
        }

        // Bring the app to the front when launched from a terminal.
        cx.activate(true);
    });
}

/// Open a window showing a blank sheet. In the finished app each window owns a
/// document; for now every window shows the same empty sheet.
fn open_sheet_window(cx: &mut App) -> Result<WindowHandle<SheetView>> {
    let bounds = WindowBounds::Windowed(Bounds::centered(None, size(px(1200.0), px(800.0)), cx));
    let options = WindowOptions {
        window_bounds: Some(bounds),
        window_min_size: Some(size(px(640.0), px(420.0))),
        titlebar: Some(TitlebarOptions {
            title: Some("eCad".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        ..Default::default()
    };
    cx.open_window(options, |_window, cx| cx.new(SheetView::new))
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
        // A File menu so the menu bar looks like an editor. The commands land
        // with the document layer in the next phase.
        Menu {
            name: "File".into(),
            items: vec![
                MenuItem::action("New", NewWindow),
                MenuItem::separator(),
                MenuItem::action("Quit eCad", Quit),
            ],
        },
    ]
}
