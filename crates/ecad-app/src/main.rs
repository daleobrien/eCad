//! eCad — a schematic editor for macOS, built on GPUI.
//!
//! Pass a converted `.ecad` file as the first argument to open it:
//!
//! ```sh
//! make convert FILES=drawing.ecad && cargo run -p ecad-app -- drawing.ecad.new
//! ```

mod render;
mod sheet_view;

use std::path::PathBuf;

use ecad_core::Drawing;
use gpui::prelude::*;
use gpui::*;
use sheet_view::SheetView;

gpui::actions!(ecad, [Quit, NewWindow]);

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &NewWindow, cx| {
            let _ = open_window(cx, Drawing::new_drawing(), "Untitled".to_string(), None);
        });

        cx.set_menus(menus());

        let (drawing, name, path) = load_initial();
        if let Err(error) = open_window(cx, drawing, name, path) {
            eprintln!("could not open the eCad window: {error:#}");
        }

        cx.activate(true);
    });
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
    let bounds = WindowBounds::Windowed(Bounds::centered(None, size(px(1200.0), px(800.0)), cx));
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
                MenuItem::action("Quit eCad", Quit),
            ],
        },
    ]
}
