//! Windows and what opens in them: each file in a window of its own, unless
//! one shows it already or the one it's opened from is still empty. A new
//! window is set off from the ones there, so it doesn't hide them. A
//! browser's page is its one window, and shows each drawing in the last
//! one's place.

use std::path::{Path, PathBuf};

use ecad_core::{Drawing, Part};
use gpui::*;

use crate::sheet_view::{library_edit::is_part_file, SheetView};
use crate::{paths, problems, recent, refresh_menus};

/// How far a new window is set off from one it would cover.
const STEP: f32 = 25.0;
/// The smallest a window gets.
const MIN_SIZE: Size<Pixels> = size(px(640.0), px(420.0));

/// The sheet's window in front, or any if none is.
pub(crate) fn front(cx: &App) -> Option<WindowHandle<SheetView>> {
    cx.active_window()
        .and_then(|window| window.downcast::<SheetView>())
        .or_else(|| sheets(cx).next())
}

/// Every window with a sheet in it.
fn sheets(cx: &App) -> impl Iterator<Item = WindowHandle<SheetView>> {
    cx.windows()
        .into_iter()
        .filter_map(|window| window.downcast::<SheetView>())
}

/// Open `path`: in the window showing it already, else in `from` if that has
/// nothing in it yet, else in a new one. Not to be called while a window is
/// being updated, as that one can't be looked at.
pub(crate) fn open_path(
    path: &Path,
    from: Option<WindowHandle<SheetView>>,
    cx: &mut App,
) -> Task<()> {
    let shows =
        |window: &WindowHandle<SheetView>| window.read(cx).is_ok_and(|view| view.shows_file(path));
    if let Some(window) = sheets(cx).find(shows) {
        window
            .update(cx, |_, window, _| window.activate_window())
            .ok();
        if !is_part_file(path) {
            recent::add(path);
            refresh_menus(cx);
        }
        return Task::ready(());
    }
    let empty = from.filter(|window| window.read(cx).is_ok_and(|view| view.is_untouched()));
    if let Some(window) = empty {
        window
            .update(cx, |view, window, cx| {
                view.load_path(path, cx);
                window.activate_window();
            })
            .ok();
        return Task::ready(());
    }
    match load_file(path) {
        Ok(opened) => {
            refresh_menus(cx);
            show(cx, opened)
        }
        Err(error) => {
            problems::tell(format!("Could not open {}: {error:#}", path.display()));
            cx.refresh_windows();
            Task::ready(())
        }
    }
}

/// A file read, for a window to show.
pub(crate) enum Opened {
    /// A drawing, its name, and its file if it has one.
    Drawing(Box<Drawing>, String, Option<PathBuf>),
    /// A library part, edited over a new drawing (`library_edit.rs`).
    Part(Box<Part>, PathBuf),
}

impl Opened {
    fn new_drawing() -> Self {
        let drawing = Box::new(Drawing::new_drawing());
        Self::Drawing(drawing, "Untitled".to_string(), None)
    }
}

/// Show what was opened in a window of its own.
pub(crate) fn show(cx: &mut App, opened: Opened) -> Task<()> {
    match opened {
        Opened::Drawing(drawing, name, path) => open_window(cx, *drawing, name, path),
        Opened::Part(part, file) => {
            let untitled = "Untitled".to_string();
            open_window_with(
                cx,
                Drawing::new_drawing(),
                untitled,
                None,
                move |view, cx| view.edit_part_file(&part, file, cx),
            )
        }
    }
}

/// The drawing (or part) to show at launch: the file the system asked to open, else
/// the one named on the command line, else the most recently used drawing
/// that still opens, else a new one.
pub(crate) fn load_initial(opened: Option<PathBuf>) -> Opened {
    #[cfg(target_family = "wasm")]
    if crate::web_page::wants_new() {
        return Opened::new_drawing();
    }
    let candidates = opened
        .or_else(|| std::env::args().nth(1).map(PathBuf::from))
        .into_iter()
        .chain(
            recent::files()
                .into_iter()
                .filter(|path| ecad_core::disk::is_file(path)),
        );
    for path in candidates {
        match load_file(&path) {
            Ok(opened) => return opened,
            Err(error) => problems::tell(format!("Could not open {}: {error:#}", path.display())),
        }
    }
    #[cfg(target_family = "wasm")]
    match ecad_core::document::read_drawing(include_bytes!("../assets/sample.ecad")) {
        Ok(drawing) => return Opened::Drawing(Box::new(drawing), "Sample".to_string(), None),
        Err(error) => eprintln!("could not open the sample: {error:#}"),
    }
    Opened::new_drawing()
}

/// Load a file for a window. A drawing goes at the head of the recent list.
fn load_file(path: &Path) -> anyhow::Result<Opened> {
    if is_part_file(path) {
        let part = ecad_core::document::load_part(path)?;
        return Ok(Opened::Part(Box::new(part), path.to_path_buf()));
    }
    let (drawing, note) = ecad_core::document::load_drawing_noted(path)?;
    if let Some(note) = note {
        problems::tell(format!("{}: {note}", path.display()));
    }
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();
    recent::add(path);
    Ok(Opened::Drawing(
        Box::new(drawing),
        name,
        Some(path.to_path_buf()),
    ))
}

/// What Linux knows eCad's windows by: the name of its `.desktop` file
/// (`Resources/linux/`), which gives them their icon. macOS has the bundle's.
const APP_ID: &str = "com.daleobrien.eCad";

pub(crate) fn open_window(
    cx: &mut App,
    drawing: Drawing,
    name: String,
    path: Option<PathBuf>,
) -> Task<()> {
    open_window_with(cx, drawing, name, path, |_, _| {})
}

/// Open a window on `drawing`, and do `first` to it before it's shown. Done
/// once the window's open, so that the next can be set off from it.
pub(crate) fn open_window_with(
    cx: &mut App,
    drawing: Drawing,
    name: String,
    path: Option<PathBuf>,
    first: impl FnOnce(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Task<()> {
    // Later, as the window this is asked for from is being updated, and its
    // place can't be read till then.
    cx.spawn(async move |cx| {
        let opening = cx.update(|cx| {
            let (bounds, display_id) = place(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                display_id,
                window_min_size: Some(MIN_SIZE),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("eCad — {name}").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                app_id: Some(APP_ID.to_string()),
                ..Default::default()
            };
            cx.open_window(options, move |window, cx| {
                let view = cx.new(move |cx| {
                    let mut view = SheetView::new(drawing, name, path, cx);
                    view.watch_file(cx);
                    first(&mut view, cx);
                    view
                });
                let closing = view.downgrade();
                window.on_window_should_close(cx, move |window, cx| {
                    closing
                        .update(cx, |view, cx| view.may_close(window, cx))
                        .unwrap_or(true)
                });
                view
            })
        });
        if let Err(error) = opening.await {
            eprintln!("could not open the eCad window: {error:#}");
        }
    })
}

/// How much of `window`'s height is its title bar, where its bounds have that
/// in them. A window is opened at a size without it, so one opened as big as
/// another would be that much taller.
pub(crate) fn title_bar(window: &Window) -> Pixels {
    if cfg!(target_os = "macos") {
        (window.bounds().size.height - window.viewport_size().height).max(px(0.0))
    } else {
        px(0.0)
    }
}

/// Where a new window goes, and on which screen: set off from the window in
/// front, or where the last one was if there's none.
fn place(cx: &mut App) -> (Bounds<Pixels>, Option<DisplayId>) {
    let ahead = front(cx).and_then(|front| {
        front
            .update(cx, |_, window, cx| {
                let bounds = window.window_bounds().get_bounds();
                (bounds, title_bar(window), window.display(cx))
            })
            .ok()
    });
    let Some((ahead, title_bar, Some(display))) = ahead else {
        return (load_window_bounds(cx), None);
    };
    let windows: Vec<_> = sheets(cx).collect();
    let taken: Vec<Point<Pixels>> = windows
        .into_iter()
        .filter_map(|window| {
            window
                .update(cx, |_, window, cx| {
                    let here = window.display(cx).is_some_and(|d| d.id() == display.id());
                    here.then(|| window.window_bounds().get_bounds().origin)
                })
                .ok()?
        })
        .collect();
    let mut bounds = set_off(ahead, &taken, display.visible_bounds());
    bounds.size.height -= title_bar;
    (bounds, Some(display.id()))
}

/// `ahead` moved down and right until it covers no window at `taken`. Past
/// the edge of `screen` it starts again from the top left, and one too big
/// to move at all is made a little smaller.
fn set_off(
    ahead: Bounds<Pixels>,
    taken: &[Point<Pixels>],
    screen: Bounds<Pixels>,
) -> Bounds<Pixels> {
    let step = |by: usize| point(px(STEP * by as f32), px(STEP * by as f32));
    let free = |at: Point<Pixels>| {
        taken.iter().all(|other| {
            (other.x - at.x).abs() >= px(STEP / 2.0) || (other.y - at.y).abs() >= px(STEP / 2.0)
        })
    };
    let end = screen.bottom_right();
    let fits =
        |at: Point<Pixels>| at.x + ahead.size.width <= end.x && at.y + ahead.size.height <= end.y;
    // One more place than there are windows to be in the way.
    let tries = 0..=taken.len();
    let moved = tries
        .clone()
        .map(|by| ahead.origin + step(by + 1))
        .chain(tries.clone().map(|by| screen.origin + step(by)))
        .find(|at| free(*at) && fits(*at));
    if let Some(at) = moved {
        return Bounds::new(at, ahead.size);
    }
    let at = tries
        .map(|by| screen.origin + step(by))
        .find(|at| free(*at))
        .unwrap_or(ahead.origin);
    let room = size(
        ahead.size.width.min(end.x - at.x).max(MIN_SIZE.width),
        ahead.size.height.min(end.y - at.y).max(MIN_SIZE.height),
    );
    Bounds::new(at, room)
}

/// The window's saved size and position, or a sensible default.
fn load_window_bounds(cx: &App) -> Bounds<Pixels> {
    if let Some(dir) = paths::state_dir() {
        if let Ok(text) = ecad_core::disk::read_to_string(dir.join("window_state.txt")) {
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

#[cfg(test)]
mod tests;
