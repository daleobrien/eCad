//! Which folder is the library: shown at the top of the library sidebar, with
//! **Change…** to pick another. The choice is remembered between launches
//! (see [`crate::library_location`]).

use super::segmented::action_button;
use super::*;

const QUIET: u32 = 0x6e6e73;

impl SheetView {
    /// The library's folder name, its full path beneath, and Change….
    pub(crate) fn library_folder_row(&self, cx: &Context<Self>) -> Div {
        let root = crate::library_location::library_root();
        let name = root
            .as_deref()
            .and_then(|root| root.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "No library".to_string());
        let path = root
            .as_deref()
            .map(|root| root.display().to_string())
            .unwrap_or_else(|| "Choose a folder for your parts".to_string());
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(QUIET))
                            .truncate()
                            .child(path),
                    ),
            )
            .child(action_button(
                cx,
                "library-folder",
                "Change…",
                false,
                |this, cx| this.choose_library_folder(cx),
            ))
    }

    /// Ask for a folder to use as the library, then show what's in it.
    fn choose_library_folder(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Use as Library".into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            if let Err(error) = crate::library_location::choose_library(&dir) {
                eprintln!("could not remember the library {}: {error}", dir.display());
            }
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // Everything read from the old library is read afresh.
                    view.library = None;
                    view.footprint_cache.clear();
                    view.library_collapsed.clear();
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }
}
