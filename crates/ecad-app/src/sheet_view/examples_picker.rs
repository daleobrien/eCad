//! File ▸ Examples…: a panel over the window with a picture of each example
//! board, in groups, and a text box to find one by. Picking one opens a copy
//! with no file yet, so the example itself never changes. The ones built in
//! show at once, and the list on the web (`crate::examples`) takes their
//! place when it comes.

use std::collections::HashMap;

use ecad_core::examples::Example;
use gpui::{img, Image, ImageFormat, ScrollHandle};

use super::caret::{clipboard_key, key_mods};
use super::scroll_box::{scroll_box, BAR_ROOM};
use super::*;
use crate::examples;

const CARD_W: f32 = 236.0;
const PICTURE_W: f32 = 212.0;
const PICTURE_H: f32 = 159.0;
const GAP: f32 = 10.0;
/// The panel's edges, inside and out, and the box and line above the list.
const EDGE: f32 = 8.0;
const ABOVE: f32 = 66.0;
/// How many pictures are asked for at once.
const AT_ONCE: usize = 4;

/// The open picker.
pub(crate) struct ExamplesPicker {
    pub(crate) edit: TextEdit,
    /// The one picked, among those showing.
    pub(crate) selected: usize,
    list: Vec<Example>,
    /// Their pictures, by the example's id.
    pictures: HashMap<String, Arc<Image>>,
    from: Source,
    /// The one being fetched to open.
    opening: Option<String>,
    /// What went wrong opening one.
    problem: Option<String>,
    scroll: ScrollHandle,
}

/// Where the list showing is from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Source {
    /// Built in, while the web's is on its way.
    BuiltInForNow,
    /// Built in, as the web's can't be had.
    BuiltIn,
    Web,
}

impl ExamplesPicker {
    pub(super) fn new() -> Self {
        let list = examples::built_in_list();
        let picture = |example: &Example| {
            let bytes = examples::built_in(&example.picture)?;
            Some((example.id.clone(), picture(bytes.to_vec())))
        };
        Self {
            edit: TextEdit::default(),
            selected: 0,
            pictures: list.iter().filter_map(picture).collect(),
            list,
            from: Source::BuiltInForNow,
            opening: None,
            problem: None,
            scroll: ScrollHandle::new(),
        }
    }

    /// Those that match what's typed, as they're listed.
    fn shown(&self) -> Vec<Example> {
        let of = |example: &&Example| example.matches(self.edit.text());
        grouped(self.list.iter().filter(of).cloned().collect())
    }

    /// The quiet line under the text box.
    fn says(&self) -> String {
        if let Some(problem) = &self.problem {
            return problem.clone();
        }
        let opens = "One opens as a copy of your own.";
        match self.from {
            Source::BuiltInForNow => format!("{opens} Looking for more online…"),
            Source::BuiltIn => {
                format!("{opens} There are more online, but they can't be reached now.")
            }
            Source::Web => opens.to_string(),
        }
    }
}

fn picture(svg: Vec<u8>) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg))
}

/// `list` with each group together, the groups in the order they first come.
fn grouped(list: Vec<Example>) -> Vec<Example> {
    let mut groups: Vec<Vec<Example>> = Vec::new();
    for example in list {
        match groups.iter_mut().find(|g| g[0].group == example.group) {
            Some(group) => group.push(example),
            None => groups.push(vec![example]),
        }
    }
    groups.into_iter().flatten().collect()
}

impl SheetView {
    /// Open the picker, and ask the web for the list.
    pub(crate) fn open_examples(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.command_palette = None;
        self.examples = Some(ExamplesPicker::new());
        window.focus(&self.focus, cx);
        self.typing.show_caret();
        self.update_caret_blink(cx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let background = cx.background_executor().clone();
            let list = examples::list(background).await;
            let wanted = this.update(cx, |view, cx| {
                cx.notify();
                let picker = view.examples.as_mut()?;
                match list {
                    Ok(list) => {
                        picker.list = list.clone();
                        picker.from = Source::Web;
                        Some(list)
                    }
                    Err(error) => {
                        eprintln!("the examples online: {error}");
                        picker.from = Source::BuiltIn;
                        None
                    }
                }
            });
            let Ok(Some(list)) = wanted else {
                return;
            };
            for few in 0..AT_ONCE {
                let mine = list.iter().skip(few).step_by(AT_ONCE);
                let mine: Vec<Example> = mine.cloned().collect();
                let this = this.clone();
                cx.spawn(async move |cx| Self::fetch_pictures(this, mine, cx).await)
                    .detach();
            }
        })
        .detach();
    }

    /// Get the pictures of `wanted`, one after another, while the picker's
    /// open. One that can't be had leaves its place empty.
    async fn fetch_pictures(this: WeakEntity<Self>, wanted: Vec<Example>, cx: &mut AsyncApp) {
        for example in wanted {
            let background = cx.background_executor().clone();
            let got = examples::file(&example.picture, background).await;
            let open = this.update(cx, |view, cx| {
                let Some(picker) = view.examples.as_mut() else {
                    return false;
                };
                if let Ok(svg) = got {
                    picker.pictures.insert(example.id, picture(svg));
                    cx.notify();
                }
                true
            });
            if !open.unwrap_or(false) {
                return;
            }
        }
    }

    /// Put the picker away.
    fn close_examples(&mut self, cx: &mut Context<Self>) {
        self.examples = None;
        self.update_caret_blink(cx);
        cx.notify();
    }

    /// A key press while the picker is open.
    pub(crate) fn examples_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = ev.keystroke.key.to_lowercase();
        let modifiers = &ev.keystroke.modifiers;
        let secondary = modifiers.secondary(cx);
        let Some(picker) = self.examples.as_mut() else {
            return;
        };
        let last = picker.shown().len().saturating_sub(1);
        match key.as_str() {
            "escape" => return self.close_examples(cx),
            "up" => picker.selected = picker.selected.saturating_sub(1),
            "down" => picker.selected = (picker.selected + 1).min(last),
            "enter" | "return" => {
                if let Some(example) = picker.shown().get(picker.selected).cloned() {
                    self.open_example(example, window, cx);
                }
                return;
            }
            _ => {
                if !clipboard_key(&key, secondary, &mut picker.edit, cx) {
                    let typed = ev.keystroke.key_char.as_deref();
                    picker.edit.key(&key, typed, key_mods(modifiers, cx));
                }
                picker.selected = 0;
            }
        }
        self.typing.show_caret();
        self.update_caret_blink(cx);
        cx.notify();
    }

    /// Fetch `example` and show it, once the drawing here is saved. If it
    /// can't be had from the web, the one built in will do.
    fn open_example(&mut self, example: Example, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.examples.as_mut() else {
            return;
        };
        if picker.opening.is_some() || !example.opens_here() {
            return;
        }
        picker.opening = Some(example.id.clone());
        picker.problem = None;
        let from_web = picker.from == Source::Web;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let here = examples::built_in(&example.file).map(<[u8]>::to_vec);
            let bytes = if from_web {
                let background = cx.background_executor().clone();
                let got = examples::file(&example.file, background).await;
                got.or_else(|error| here.ok_or(error))
            } else {
                here.ok_or_else(|| "it isn't built in".to_string())
            };
            let drawing = bytes.and_then(|bytes| {
                let read = ecad_core::document::read_drawing(&bytes);
                read.map_err(|error| format!("{error:#}"))
            });
            this.update_in(cx, |view, window, cx| {
                // Closed meanwhile: they've thought better of it.
                let Some(picker) = view.examples.as_mut() else {
                    return;
                };
                if picker.opening.take().as_ref() != Some(&example.id) {
                    return;
                }
                cx.notify();
                match drawing {
                    Ok(drawing) => {
                        view.close_examples(cx);
                        view.open_copy(drawing, example.title, window, cx);
                    }
                    Err(error) => {
                        eprintln!("the example {}: {error}", example.id);
                        picker.problem = Some(format!("{} couldn't be opened.", example.title));
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Open an example's `drawing` in a window of its own, or here if there's
    /// nothing here yet. A browser's page has only here.
    fn open_copy(
        &mut self,
        drawing: Drawing,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let show = move |view: &mut Self, cx: &mut Context<Self>| {
            view.show_example(drawing, title, cx);
        };
        if cfg!(target_family = "wasm") || self.is_untouched() {
            self.once_saved(window, cx, show);
        } else {
            let (new, name) = (Drawing::new_drawing(), "Untitled".to_string());
            crate::windows::open_window_with(cx, new, name, None, show).detach();
        }
    }

    /// The picker over the window, while it's open.
    pub(crate) fn examples_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.examples.as_ref()?;
        // As many across as there's room for, up to three.
        let room = self.viewport.width - 4.0 * EDGE - BAR_ROOM;
        let across = ((room + GAP) / (CARD_W + GAP)).floor().clamp(1.0, 3.0);
        let cards_w = across * CARD_W + (across - 1.0) * GAP;
        let high = (self.viewport.height - TOOLBAR_HEIGHT - ABOVE - 60.0).clamp(160.0, 620.0);

        let field = self.overlay_field(
            &picker.edit,
            "Find an example",
            |view| view.examples.as_mut().map(|picker| &mut picker.edit),
            cx,
        );
        let says = div()
            .flex_none()
            .px(px(2.0))
            .py(px(6.0))
            .text_size(px(12.0))
            .text_color(rgb(palette::TEXT_QUIET))
            .child(picker.says());

        let mut list = div()
            .id("examples")
            .max_h(px(high))
            .pr(px(BAR_ROOM))
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .flex()
            .flex_col()
            .gap(px(GAP));
        let shown = picker.shown();
        if shown.is_empty() {
            let none = div().px(px(2.0)).text_color(rgb(palette::TEXT_QUIET));
            list = list.child(none.child("No example matches"));
        }
        let mut n = 0;
        for group in shown.chunk_by(|a, b| a.group == b.group) {
            let mut cards = div().flex().flex_wrap().gap(px(GAP)).w(px(cards_w));
            for example in group {
                cards = cards.child(example_card(picker, n, example, cx));
                n += 1;
            }
            let heading = div()
                .px(px(2.0))
                .pb(px(4.0))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(group[0].group.clone());
            list = list.child(div().flex_none().child(heading).child(cards));
        }
        let list = scroll_box(list, &picker.scroll);
        let width = cards_w + BAR_ROOM + 2.0 * EDGE + 2.0;
        let panel = self.overlay_panel(width, Self::close_examples, cx, |panel| {
            panel.child(field).child(says).child(list)
        });
        Some(panel)
    }
}

/// The card of `example`, the `n`th showing: its picture, name, and what
/// it's for.
fn example_card(
    picker: &ExamplesPicker,
    n: usize,
    example: &Example,
    cx: &mut Context<SheetView>,
) -> impl IntoElement {
    let opens = example.opens_here();
    let state = if picker.opening.as_ref() == Some(&example.id) {
        "Opening…"
    } else if !opens {
        "Needs a newer eCad"
    } else if example.built {
        "Built and works"
    } else {
        "Not built yet"
    };
    let shown = picker.pictures.get(&example.id).cloned();
    let picture = div()
        .w(px(PICTURE_W))
        .h(px(PICTURE_H))
        .children(shown.map(|shown| img(shown).w(px(PICTURE_W)).h(px(PICTURE_H))));
    let chosen = example.clone();
    div()
        .id(("example", n))
        .flex_none()
        .w(px(CARD_W))
        .p(px((CARD_W - PICTURE_W) / 2.0 - 1.0))
        .border_1()
        .border_color(rgb(palette::BORDER_CARD))
        .rounded(px(6.0))
        .flex()
        .flex_col()
        .gap(px(3.0))
        .text_color(rgb(palette::INK))
        .role(gpui::Role::Button)
        .aria_label(example.title.clone())
        .child(picture)
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(example.title.clone()),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(palette::INK_SOFT))
                .child(example.summary.clone()),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(palette::TEXT_QUIET))
                .child(state),
        )
        .when(n == picker.selected, |card| {
            card.bg(rgb(palette::ACTIVE_BG))
        })
        .when(!opens, |card| card.opacity(0.5))
        .when(opens, |card| {
            card.hover(|style| style.border_color(rgb(palette::ACCENT)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        if let Some(picker) = this.examples.as_mut() {
                            picker.selected = n;
                        }
                        this.open_example(chosen.clone(), window, cx);
                    }),
                )
        })
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use super::{examples, grouped, ExamplesPicker, Source};

    #[test]
    fn groups_stay_together_in_the_order_they_first_come() {
        let one = examples::built_in_list().remove(0);
        let of = |id: &str, group: &str| {
            let mut example = one.clone();
            (example.id, example.group) = (id.into(), group.into());
            example
        };
        let list = vec![of("a", "First"), of("b", "Sensors"), of("c", "First")];
        let ids: Vec<String> = grouped(list).into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["a", "c", "b"]);
    }

    #[test]
    fn the_built_in_ones_show_at_once_with_their_pictures() {
        let mut picker = ExamplesPicker::new();
        let shown = picker.shown();
        assert!(!shown.is_empty());
        assert!(shown.iter().all(|e| picker.pictures.contains_key(&e.id)));
        picker.edit.insert("macro pad");
        assert_eq!(picker.shown().len(), 1);
        assert!(picker.says().contains("Looking"));
        picker.from = Source::Web;
        assert!(!picker.says().contains("online"));
    }
}
