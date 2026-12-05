//! Suggested routes (P5): **Suggest** in the Connections card works out the
//! new router's way for the selected footprints' connections (or all of
//! them) on a background thread ([`ecad_core::suggest`]) and shows them as
//! ghosts. **Return** accepts them all, clicking one accepts it, **Esc**
//! dismisses them. One it can't route shows a red ring where it got stuck,
//! and the card says why, with a fix to try (moving a footprint), which
//! moves it and suggests again.

use std::sync::Weak;

use super::cards::card;
use super::rules_panel::quiet;
use super::segmented::action_button;
use super::*;
use ecad_core::suggest::{suggest, MoveFix, Suggestion};

/// Suggestions shown, and what they were worked out from.
pub(crate) struct Suggesting {
    list: Arc<Vec<Suggestion>>,
    made_from: Weak<Drawing>,
    /// Whether they're still being worked out.
    running: bool,
}

impl SheetView {
    /// Work out suggestions for the selected footprints' connections, or
    /// every connection if none are selected.
    pub(crate) fn start_suggest(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let derived = self.derived();
        let picked = &self.board_selection;
        let wanted: Vec<_> = derived
            .connections
            .list
            .iter()
            .filter(|c| {
                picked.is_empty()
                    || picked.contains(&c.from.placement)
                    || picked.contains(&c.to.placement)
            })
            .map(|c| (c.from.clone(), c.to.clone()))
            .collect();
        if wanted.is_empty() {
            self.lay_note = Some("Nothing to route.".into());
            self.suggesting = None;
            cx.notify();
            return;
        }
        self.lay_note = None;
        let drawing = self.drawing.clone();
        let loaded = derived.footprints.clone();
        let made_from = Arc::downgrade(&self.drawing);
        self.suggesting = Some(Suggesting {
            list: Arc::default(),
            made_from: made_from.clone(),
            running: true,
        });
        let task = cx
            .background_executor()
            .spawn(async move { suggest(&drawing, &loaded, &wanted) });
        cx.spawn(async move |this, cx| {
            let list = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    // Dismissed meanwhile: leave it so.
                    if view.suggesting.is_some() {
                        view.suggesting = Some(Suggesting {
                            list: Arc::new(list),
                            made_from,
                            running: false,
                        });
                    }
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    /// The suggestions to show: none once the board has changed under
    /// them (they're dropped then).
    pub(crate) fn suggestions_shown(&mut self) -> Arc<Vec<Suggestion>> {
        let Some(s) = self.suggesting.as_ref() else {
            return Arc::default();
        };
        let current = s
            .made_from
            .upgrade()
            .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
        if current || s.running {
            s.list.clone()
        } else {
            self.suggesting = None;
            Arc::default()
        }
    }

    /// The suggestion whose ghost is under `bp` (board millimetres).
    pub(crate) fn suggestion_at(&self, bp: Pt) -> Option<usize> {
        let s = self.suggesting.as_ref()?;
        let board = self.board_ref()?;
        let reach = 4.0 / (self.zoom.max(0.0001) as f64 * board.scale);
        s.list.iter().position(|suggestion| {
            suggestion.result.as_ref().is_ok_and(|laying| {
                laying.tracks.iter().any(|track| {
                    track.points.windows(2).any(|w| {
                        Geometry::distance_to_segment(bp, w[0], w[1]) <= track.width / 2.0 + reach
                    })
                })
            })
        })
    }

    /// Lay suggestion `index`, and keep showing the rest.
    pub(crate) fn accept_suggestion(&mut self, index: usize) {
        let Some(s) = self.suggesting.as_ref() else {
            return;
        };
        let Some(Ok(laying)) = s.list.get(index).map(|x| x.result.clone()) else {
            return;
        };
        let rest: Vec<Suggestion> = s
            .list
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, x)| x.clone())
            .collect();
        self.push_undo();
        self.put_laying(&laying);
        self.suggesting = Some(Suggesting {
            list: Arc::new(rest),
            made_from: Arc::downgrade(&self.drawing),
            running: false,
        });
    }

    /// Lay every suggestion that found a way, as one undo.
    pub(crate) fn accept_all_suggestions(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.suggesting.take() else {
            return;
        };
        let layings: Vec<_> = s
            .list
            .iter()
            .filter_map(|x| x.result.as_ref().ok().cloned())
            .collect();
        if !layings.is_empty() {
            self.push_undo();
            for laying in &layings {
                self.put_laying(laying);
            }
        }
        let missed = s.list.len() - layings.len();
        self.lay_note = Some(match missed {
            0 => format!("Routed {}.", layings.len()),
            n => format!("Routed {}; {n} couldn't be.", layings.len()),
        });
        cx.notify();
    }

    /// Try `fix`: move its footprint (its routes following) and suggest
    /// again.
    fn try_fix(&mut self, fix: &MoveFix, cx: &mut Context<Self>) {
        self.push_undo();
        if let Some(page) = self.drawing.board_page_index() {
            let drawing = Arc::make_mut(&mut self.drawing);
            if let Some(board) = drawing.pages[page].board.as_mut() {
                if let Some(p) = board.placements.iter_mut().find(|p| p.id == fix.placement) {
                    p.offset += fix.by;
                }
            }
            self.dirty = true;
        }
        let moved: HashSet<Uuid> = [fix.placement].into();
        self.reflow_moved(&moved);
        self.start_suggest(cx);
    }

    /// The Connections card's part for suggestions: Suggest, or, while
    /// they show, how many, Accept all and Dismiss, and why any couldn't be
    /// routed, with fixes to try.
    pub(crate) fn suggest_section(&self, cx: &mut Context<Self>) -> Div {
        let Some(s) = self.suggesting.as_ref() else {
            return div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(action_button(
                    cx,
                    "suggest",
                    "Suggest",
                    false,
                    |this, cx| this.start_suggest(cx),
                ));
        };
        if s.running {
            return card().child(quiet("Working out suggestions…".into()));
        }
        let found = s.list.iter().filter(|x| x.result.is_ok()).count();
        let missed = s.list.len() - found;
        let mut section = card()
            .child(quiet(match missed {
                0 => format!("{found} suggested: Return lays them, or click one."),
                n => format!("{found} suggested, {n} can't be routed."),
            }))
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(action_button(
                        cx,
                        "suggest-accept",
                        "Accept all",
                        true,
                        |this, cx| this.accept_all_suggestions(cx),
                    ))
                    .child(action_button(
                        cx,
                        "suggest-dismiss",
                        "Dismiss",
                        false,
                        |this, cx| {
                            this.suggesting = None;
                            cx.notify();
                        },
                    )),
            );
        for (i, suggestion) in s.list.iter().enumerate() {
            let Err(why) = &suggestion.result else {
                continue;
            };
            let mut row = div().flex().flex_col().gap(px(2.0)).child(quiet(format!(
                "{} → {}: {}",
                suggestion.from.label(),
                suggestion.to.label(),
                why.reason
            )));
            if let Some(fix) = why.fix.clone() {
                row = row.child(
                    div()
                        .id(("suggest-fix", i))
                        .text_xs()
                        .text_color(rgb(palette::ACCENT))
                        .cursor_pointer()
                        .child(fix.label.clone())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                                this.try_fix(&fix, cx);
                                cx.notify();
                            }),
                        ),
                );
            }
            section = section.child(row);
        }
        section
    }
}
