//! eCad — a schematic and PCB editor, built with GPUI.
//!
//! Pass an `.ecad` file as the first argument to open it (Finder and
//! `open -a` send theirs as open-URL events, [`open_files`]):
//!
//! ```sh
//! cargo run -p ecad-app -- drawing.ecad
//! ```
//!
//! It runs in a browser too (`make serve-web`), where its files are kept
//! by the browser (`web_page.rs`) and the first visit opens a sample drawing.
//!
//! The app's actions and the keys bound to them are declared here. Choices
//! about the window are kept in the state folder (`*.txt` files), each by a
//! small file beside this one.

mod activity;
#[cfg(any(target_family = "wasm", test))]
mod allocator;
mod board_theme;
mod commands_index;
mod datasheet_link;
mod examples;
mod file_dialogs;
mod focus;
mod fonts;
#[cfg(any(target_family = "wasm", test))]
mod hypot;
mod lay_when_done;
mod layer_look;
mod library_location;
mod library_update;
mod menus;
mod mini_toolbar;
mod open_files;
mod palettes;
mod paths;
mod problems;
mod prompt;
mod push_aside;
mod recent;
mod render;
mod route_choice;
mod route_engine;
mod settings;
mod sheet_theme;
mod sheet_view;
mod text_edit;
mod text_shape;
mod toolbar;
#[cfg(target_family = "wasm")]
mod web_page;
mod windows;
#[cfg(target_family = "wasm")]
mod workers;
mod workspace;

use std::path::PathBuf;

use ecad_core::Drawing;
use gpui::prelude::*;
use gpui::*;
use sheet_view::SheetView;

gpui::actions!(
    ecad,
    [
        Quit,
        NewWindow,
        NewDrawing,
        Open,
        Examples,
        Save,
        SaveAs,
        SaveAsText,
        SaveCompressed,
        CompareVersions,
        ShowHistory,
        ExportBom,
        ExportNetlist,
        ExportSvg,
        ExportPdf,
        Print,
        ExportManufacturing,
        ExportStep,
        ExportKicadBoard,
        Annotate,
        TidySheet,
        PartFromPinTable,
        Route,
        AddPour,
        DrawKeepout,
        DrawCutout,
        TrimDeadCopper,
        ShortenTracks,
        DeleteAllTracks,
        Upgrade,
        Undo,
        Redo,
        Find,
        FindReplace,
        ImportKicadFootprint,
        ImportKicadSymbols,
        ImportKicadSchematic,
        ImportKicadBoard,
        ImportBoardOutline,
        ClearRecent,
        ChooseLibraryFolder,
        ShowLibraryFolder,
        CommandPalette,
        ZoomIn,
        ZoomOut,
        ZoomToFit,
        ToggleLeftPanel,
        ToggleProperties,
        ToggleMiniToolbar,
    ]
);

/// One entry of File ▸ Open Recent; the path makes each entry its own action.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = ecad, no_json, no_register)]
pub(crate) struct OpenRecentFile {
    pub(crate) path: PathBuf,
}

#[cfg(target_family = "wasm")]
#[global_allocator]
static ALLOCATOR: allocator::Stocked = allocator::Stocked;

/// Quicker than the system's at what routing asks of it.
#[cfg(not(target_family = "wasm"))]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    #[cfg(target_family = "wasm")]
    {
        gpui_platform::web_init();
        workers::start();
        web_page::tell_of_crashes();
        web_page::start();
    }
    // Turned text is drawn as SVG served by `TextAssets` (GPUI can't rotate
    // shaped text).
    let app = gpui_platform::application().with_assets(render::TextAssets);
    // Files from Finder or `open -a`. At launch macOS sends them before
    // `run` starts, so they wait in the channel until the first window.
    let (opened_tx, opened_rx) = async_channel::unbounded::<PathBuf>();
    app.on_open_urls(move |urls| {
        for path in open_files::paths(urls) {
            let _ = opened_tx.try_send(path);
        }
    });
    app.run(move |cx: &mut App| {
        fonts::load(cx);
        prompt::set_up(cx);
        // Found, and brought up to date, before a window draws from it.
        library_location::library_root();
        cx.on_action(|_: &Quit, cx| sheet_view::quit(cx));
        // The system can end eCad without asking (logging out, the Dock).
        #[cfg(not(target_family = "wasm"))]
        cx.on_app_quit(|cx| {
            autosave_all(cx);
            async {}
        })
        .detach();
        cx.on_action(|_: &NewWindow, cx| {
            let name = "Untitled".to_string();
            windows::open_window(cx, Drawing::new_drawing(), name, None).detach();
        });

        // Menu actions act on the active window's sheet. What shows another
        // drawing there sees this one saved first.
        cx.on_action(|_: &NewDrawing, cx| {
            with_sheet(cx, |view, window, cx| {
                view.once_saved(window, cx, |view, cx| view.new_drawing(cx))
            });
        });
        cx.on_action(|_: &Open, cx| {
            with_sheet(cx, |view, window, cx| view.open(window, cx));
        });
        cx.on_action(|_: &Examples, cx| {
            with_sheet(cx, |view, window, cx| view.open_examples(window, cx));
        });
        cx.on_action(|_: &Save, cx| {
            with_sheet(cx, |view, window, cx| view.save(window, cx));
        });
        cx.on_action(|_: &SaveAs, cx| {
            with_sheet(cx, |view, _window, cx| view.save_as(cx));
        });
        cx.on_action(|_: &SaveAsText, cx| {
            with_sheet(cx, |view, _window, cx| view.save_in_form(true, cx));
        });
        cx.on_action(|_: &ShowHistory, cx| {
            with_sheet(cx, |view, _window, cx| view.open_history(cx));
        });
        cx.on_action(|_: &CompareVersions, cx| {
            with_sheet(cx, |view, _window, cx| view.open_compare(cx));
        });
        cx.on_action(|_: &SaveCompressed, cx| {
            with_sheet(cx, |view, _window, cx| view.save_in_form(false, cx));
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
        cx.on_action(|_: &ExportPdf, cx| {
            with_sheet(cx, |view, _window, cx| view.export_pdf(cx));
        });
        cx.on_action(|_: &Print, cx| {
            with_sheet(cx, |view, _window, cx| view.print(cx));
        });
        cx.on_action(|_: &ExportManufacturing, cx| {
            with_sheet(cx, |view, _window, cx| view.export_manufacturing(cx));
        });
        cx.on_action(|_: &ExportStep, cx| {
            with_sheet(cx, |view, _window, cx| view.export_step(cx));
        });
        cx.on_action(|_: &ExportKicadBoard, cx| {
            with_sheet(cx, |view, _window, cx| view.export_kicad_board(cx));
        });
        cx.on_action(|_: &PartFromPinTable, cx| {
            with_sheet(cx, |view, _window, cx| view.start_pin_table(cx));
        });
        cx.on_action(|_: &Annotate, cx| {
            with_sheet(cx, |view, _window, cx| view.start_annotate(cx));
        });
        cx.on_action(|_: &TidySheet, cx| {
            with_sheet(cx, |view, _window, cx| view.start_tidy(cx));
        });
        cx.on_action(|_: &Route, cx| {
            with_sheet(cx, |view, _window, cx| view.toggle_routing(cx));
        });
        cx.on_action(|_: &AddPour, cx| {
            with_sheet(cx, |view, _window, cx| view.add_pour(cx));
        });
        cx.on_action(|_: &DrawKeepout, cx| {
            with_sheet(cx, |view, _window, cx| view.toggle_keepout_tool(cx));
        });
        cx.on_action(|_: &DrawCutout, cx| {
            with_sheet(cx, |view, _window, cx| view.toggle_cutout_tool(cx));
        });
        cx.on_action(|_: &TrimDeadCopper, cx| {
            with_sheet(cx, |view, _window, cx| view.trim_dead_copper(cx));
        });
        cx.on_action(|_: &ShortenTracks, cx| {
            with_sheet(cx, |view, _window, cx| view.start_shorten(cx));
        });
        cx.on_action(|_: &DeleteAllTracks, cx| {
            with_sheet(cx, |view, window, cx| {
                view.confirm_delete_all_copper(window, cx)
            });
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
            with_sheet(cx, |view, window, cx| view.start_find(window, cx));
        });
        cx.on_action(|_: &FindReplace, cx| {
            with_sheet(cx, |view, window, cx| view.start_replace(window, cx));
        });
        cx.on_action(|_: &ImportKicadFootprint, cx| {
            with_sheet(cx, |view, window, cx| {
                view.import_kicad_footprint(window, cx)
            });
        });
        cx.on_action(|_: &ImportKicadSymbols, cx| {
            with_sheet(cx, |view, window, cx| view.import_kicad_symbols(window, cx));
        });
        cx.on_action(|_: &ImportKicadSchematic, cx| {
            with_sheet(cx, |view, window, cx| {
                view.once_saved(window, cx, SheetView::import_kicad_schematic)
            });
        });
        cx.on_action(|_: &ImportKicadBoard, cx| {
            with_sheet(cx, |view, window, cx| {
                view.once_saved(window, cx, SheetView::import_kicad_board)
            });
        });
        cx.on_action(|_: &ImportBoardOutline, cx| {
            with_sheet(cx, |view, window, cx| view.import_board_outline(window, cx));
        });
        cx.on_action(|action: &OpenRecentFile, cx| {
            let path = action.path.clone();
            if cfg!(target_family = "wasm") {
                with_sheet(cx, move |view, window, cx| {
                    view.once_saved(window, cx, move |view, cx| view.load_path(&path, cx))
                });
            } else {
                // Once the window in front is done being updated.
                cx.defer(move |cx| {
                    let from = windows::front(cx);
                    windows::open_path(&path, from, cx).detach();
                });
            }
        });
        cx.on_action(|_: &ChooseLibraryFolder, cx| {
            with_sheet(cx, |view, _window, cx| view.choose_library_folder(cx));
        });
        cx.on_action(|_: &ShowLibraryFolder, cx| {
            with_sheet(cx, |view, _window, cx| view.show_library_folder(cx));
        });
        cx.on_action(|_: &CommandPalette, cx| {
            with_sheet(cx, |view, window, cx| {
                view.toggle_command_palette(window, cx)
            });
        });
        cx.on_action(|_: &ZoomIn, cx| {
            with_sheet(cx, |view, _window, cx| {
                view.perform(toolbar::ToolbarItem::ZoomIn, cx)
            });
        });
        cx.on_action(|_: &ZoomOut, cx| {
            with_sheet(cx, |view, _window, cx| {
                view.perform(toolbar::ToolbarItem::ZoomOut, cx)
            });
        });
        cx.on_action(|_: &ZoomToFit, cx| {
            with_sheet(cx, |view, _window, cx| {
                view.perform(toolbar::ToolbarItem::ZoomToFit, cx)
            });
        });
        cx.on_action(|_: &ToggleLeftPanel, cx| {
            with_sheet(cx, |view, _window, cx| {
                view.perform(toolbar::ToolbarItem::ToggleLibrary, cx)
            });
        });
        cx.on_action(|_: &ToggleProperties, cx| {
            with_sheet(cx, |view, _window, cx| {
                view.perform(toolbar::ToolbarItem::ToggleInspector, cx)
            });
        });
        cx.on_action(|_: &ToggleMiniToolbar, cx| {
            with_sheet(cx, |view, _window, cx| view.toggle_mini_toolbar(cx));
        });
        cx.on_action(|_: &ClearRecent, cx| {
            recent::clear();
            refresh_menus(cx);
        });

        cx.bind_keys(key_bindings(cx));

        let mut opened: Vec<PathBuf> = std::iter::from_fn(|| opened_rx.try_recv().ok()).collect();
        let first = (!opened.is_empty()).then(|| opened.remove(0));
        let first = windows::show(cx, windows::load_initial(first));
        // The rest, and files sent while eCad runs, one at a time: each is
        // set off from the window before.
        cx.spawn(async move |cx| {
            first.await;
            #[cfg(target_family = "wasm")]
            if let Some(link) = web_page::linked() {
                cx.update(|cx| {
                    with_sheet(cx, move |view, window, cx| {
                        view.open_link(&link, window, cx)
                    })
                });
            }
            for path in opened {
                cx.update(|cx| windows::open_path(&path, windows::front(cx), cx))
                    .await;
            }
            while let Ok(path) = opened_rx.recv().await {
                cx.update(|cx| windows::open_path(&path, windows::front(cx), cx))
                    .await;
            }
        })
        .detach();

        // After the initial drawing is loaded, so it heads the recent list.
        cx.set_menus(menus::menus());
        sheet_view::on_job_notice_clicked(cx);
        #[cfg(target_family = "wasm")]
        web_page::keep_files(cx);

        cx.activate(true);
    });
}

/// The app's key equivalents, shown beside the menu items on macOS.
/// `secondary` is ⌘ on macOS and Ctrl on Linux and Windows.
fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    let mut keys = vec![
        bind("secondary-o", Open, cx),
        bind("secondary-s", Save, cx),
        bind("secondary-shift-s", SaveAs, cx),
        bind("secondary-p", Print, cx),
        bind("secondary-z", Undo, cx),
        bind("secondary-shift-z", Redo, cx),
        bind("secondary-f", Find, cx),
        bind("secondary-shift-f", FindReplace, cx),
        bind("secondary-k", CommandPalette, cx),
    ];
    // A browser keeps these for itself.
    if !cfg!(target_family = "wasm") {
        keys.push(bind("secondary-q", Quit, cx));
        keys.push(bind("secondary-n", NewWindow, cx));
    }
    keys
}

/// A key binding whose `secondary-` means Cmd on macOS and Ctrl elsewhere.
///
/// Since GPUI 0.3 only [`KeyBinding::load`] resolves `secondary-` (it asks the
/// app which OS it runs on); [`KeyBinding::new`] panics on it.
fn bind<A: Action>(keys: &str, action: A, cx: &App) -> KeyBinding {
    KeyBinding::load(keys, Box::new(action), None, false, None, cx)
        .unwrap_or_else(|error| panic!("bad key binding {keys:?}: {error:?}"))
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
    let handle = windows::front(cx);
    match handle {
        Some(handle) => cx.defer(move |cx| {
            if let Err(error) = handle.update(cx, |view, window, cx| f(view, window, cx)) {
                eprintln!("menu action failed: {error:#}");
            }
        }),
        None => eprintln!("no eCad window to act on"),
    }
}

/// Save every drawing that has changed and has a file (in a browser, every
/// one): the app or the page is being left.
pub(crate) fn autosave_all(cx: &mut App) {
    for window in cx.windows() {
        if let Some(window) = window.downcast::<SheetView>() {
            let saved = window.update(cx, |view, _, cx| view.autosave_changes(cx));
            if let Err(error) = saved {
                eprintln!("could not save before leaving: {error:#}");
            }
        }
    }
}

/// Rebuild the menus so File ▸ Open Recent shows the current list.
pub(crate) fn refresh_menus(cx: &mut App) {
    cx.defer(|cx| cx.set_menus(menus::menus()));
}

/// App-level tests on GPUI's test platform: an app with no screen and no
/// windows unless a test opens one. The state folder is a temporary one
/// ([`paths::state_dir`]).
#[cfg(test)]
mod tests {
    use super::{key_bindings, menus, Quit, Save};
    use gpui::{Keystroke, TestAppContext};

    /// The key equivalents parse. A bad one panics as the app starts,
    /// which no other test sees (GPUI 0.3 stopped reading `secondary-` in
    /// `KeyBinding::new`).
    #[gpui::test]
    fn the_key_bindings_parse(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let bindings = key_bindings(cx);
            assert_eq!(bindings.len(), 11);
            cx.bind_keys(bindings);
        });
    }

    /// `secondary-` is the platform's own modifier: ⌘ on macOS, Ctrl
    /// elsewhere, as the test platform reports itself.
    #[gpui::test]
    fn secondary_is_the_platforms_command_key(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.bind_keys(key_bindings(cx));
            let save: &dyn gpui::Action = &Save;
            let quit: &dyn gpui::Action = &Quit;
            let pressed = if cx.platform_info().is_mac() {
                [("cmd-s", save), ("cmd-q", quit)]
            } else {
                [("ctrl-s", save), ("ctrl-q", quit)]
            };
            for (keys, action) in pressed {
                let stroke = Keystroke::parse(keys).unwrap();
                let bound = cx.all_bindings_for_input(&[stroke]);
                assert!(
                    bound.iter().any(|b| b.action().partial_eq(action)),
                    "{keys} should be bound to {}",
                    action.name()
                );
            }
        });
    }

    /// The menu bar builds and is accepted.
    #[gpui::test]
    fn the_menus_build(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.bind_keys(key_bindings(cx));
            cx.set_menus(menus::menus());
        });
    }
}
