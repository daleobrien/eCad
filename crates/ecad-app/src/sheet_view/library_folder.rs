//! Which folder is the library: named quietly at the foot of the library
//! sidebar (hover for its full path), with a pencil to pick another, and in
//! the File menu (Library Folder…, Show Library Folder). The choice is
//! remembered between launches (see [`crate::library_location`]).

use super::library_rows::edit_pencil;
use super::*;

const QUIET: u32 = palette::TEXT_SUBTLE;

impl SheetView {
    /// The foot of the library sidebar: the library folder's name, and a
    /// pencil to change it.
    pub(crate) fn library_folder_footer(&self, cx: &Context<Self>) -> Div {
        let root = crate::library_location::library_root();
        let name = root
            .as_deref()
            .and_then(|root| root.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "No library folder".to_string());
        let path: SharedString = root
            .as_deref()
            .map(|root| root.display().to_string())
            .unwrap_or_else(|| "Choose a folder for your parts".to_string())
            .into();
        let label = div()
            .id("library-folder-name")
            .flex_1()
            .min_w(px(0.0))
            .truncate()
            .child(name)
            .tooltip(move |_window, cx| cx.new(|_cx| TextTooltip { text: path.clone() }).into());
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(3.0))
            .border_t_1()
            .border_color(rgb(palette::BORDER_PANEL))
            .text_xs()
            .text_color(rgb(QUIET))
            .child(label)
            // In a browser there's no other folder to have.
            .children((!cfg!(target_family = "wasm")).then(|| {
                edit_pencil(
                    "library-folder",
                    "Change Library Folder…",
                    cx,
                    |this, cx| this.choose_library_folder(cx),
                )
            }))
    }

    /// Ask for a folder to use as the library, then show what's in it.
    pub(crate) fn choose_library_folder(&mut self, cx: &mut Context<Self>) {
        let picked = crate::file_dialogs::pick_folder("Use as Library", cx);
        cx.spawn(async move |this, cx| {
            let Some(dir) = picked.await else {
                return;
            };
            if let Err(error) = crate::library_location::choose_library(&dir) {
                crate::problems::tell(format!(
                    "Could not remember the library {}: {error}",
                    dir.display()
                ));
            }
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // Everything read from the old library is read afresh.
                    view.library.entries = None;
                    view.footprint_cache.clear();
                    view.library.collapsed.clear();
                    view.library.fold_footprints = true;
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// Show the library folder in the system's file browser.
    pub(crate) fn show_library_folder(&self, cx: &mut Context<Self>) {
        if let Some(root) = crate::library_location::library_root() {
            cx.reveal_path(&root);
        }
    }
}
