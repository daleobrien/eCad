//! Route's candidates in the Connections card. **Route** routes the
//! connections picked in the list (else the board's selection, else all)
//! with every engine every way on a background thread
//! ([`ecad_core::suggest::candidates_every`]), and ranks the ways by cost
//! ([`ecad_core::suggest::cost`]: clashes, then unrouted, then length,
//! vias, bends and detours). When the run ends the best is shown as ghosts
//! and the top few are listed, best first, each with how it scores. Click
//! one, or press ↑ ↓, to see it instead; **Lay** (or Return) lays every
//! connection the one shown routed, as one undo, and **Lay best so far**
//! does the same mid-run; **Dismiss** (or Esc) puts them away. Changing the
//! board drops them.

use std::sync::{Mutex, Weak};

use super::cards::card;
use super::rules_panel::quiet;
use super::segmented::{action_button, action_button_at};
use super::suggesting::Suggesting;
use super::*;
use ecad_core::suggest::{best_first, candidates_every, ways_tried, Candidate};

/// Candidates listed before "Show all".
const LISTED: usize = 3;

/// The candidates worked out, and what from.
pub(crate) struct Candidates {
    /// Handed over by the routing job as each is scored.
    found: Arc<Mutex<Vec<Candidate>>>,
    made_from: Weak<Drawing>,
    /// Whether more are still being worked out.
    running: bool,
    /// How many ways the run tries.
    ways: usize,
    /// The one shown as ghosts (an index into `found`).
    shown: Option<usize>,
    /// Whether every candidate is listed, not only the top few.
    all: bool,
}

impl SheetView {
    /// Route the connections wanted with every engine every way, rank the
    /// ways, and show the best when done.
    pub(crate) fn start_candidates(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let loaded = self.derived().footprints.clone();
        let wanted = self.wanted_connections();
        if wanted.is_empty() {
            self.lay_note = Some("Nothing to route.".into());
            self.candidates = None;
            cx.notify();
            return;
        }
        self.dismiss_suggestions();
        self.lay_note = None;
        let drawing = self.drawing.clone();
        let found: Arc<Mutex<Vec<Candidate>>> = Arc::default();
        let sink = found.clone();
        let engines = self.compare_engines();
        let push = self.pushable();
        let ways = drawing
            .board_page_index()
            .and_then(|p| drawing.pages[p].board.as_ref())
            .map_or(1, |board| ways_tried(board, &engines, true))
            .max(1);
        self.run_routing(
            "Routing",
            wanted.len() * ways,
            move |progress| {
                // What may be pushed aside: the board as the run began.
                let may = push.then(|| ecad_core::shove::Pushable::of(&drawing, &loaded));
                candidates_every(
                    &drawing,
                    &loaded,
                    &wanted,
                    &engines,
                    may.as_ref(),
                    &mut || {
                        progress.step();
                        !progress.stopped()
                    },
                    &mut |c| {
                        if let Ok(mut found) = sink.lock() {
                            found.push(c.clone());
                        }
                    },
                );
            },
            |view, (), _current, cx| {
                if let Some(c) = view.candidates.as_mut() {
                    c.running = false;
                }
                view.show_best_candidate(cx);
                cx.notify();
            },
            cx,
        );
        self.candidates = Some(Candidates {
            found,
            made_from: Arc::downgrade(&self.drawing),
            running: true,
            ways,
            shown: None,
            all: false,
        });
        cx.notify();
    }

    /// No more candidates coming: keep those found, and show the best.
    pub(crate) fn candidates_stopped(&mut self) {
        if let Some(c) = self.candidates.as_mut() {
            c.running = false;
        }
    }

    /// Whether Route's candidates are in the card (working or done).
    pub(crate) fn candidates_listed(&self) -> bool {
        self.candidates.as_ref().is_some_and(|c| {
            c.made_from
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing))
        })
    }

    /// Put Route's candidates away, with their ghosts.
    pub(crate) fn dismiss_candidates(&mut self) {
        if self.candidates.as_ref().is_some_and(|c| c.running) {
            self.stop_routing();
        }
        self.candidates = None;
        self.dismiss_suggestions();
    }

    /// The candidates found so far, while the board is as they were worked
    /// out on.
    fn candidates_now(&self) -> Option<(&Candidates, Vec<Candidate>)> {
        let c = self.candidates.as_ref()?;
        let current = c
            .made_from
            .upgrade()
            .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
        // Laid, or the board changed: gone.
        if !current {
            return None;
        }
        let list = c.found.lock().ok()?.clone();
        Some((c, list))
    }

    /// Show the best candidate found, as ghosts to lay.
    fn show_best_candidate(&mut self, cx: &mut Context<Self>) {
        let Some((_, list)) = self.candidates_now() else {
            return;
        };
        if let Some(&best) = best_first(&list).first() {
            self.show_candidate(best, cx);
        }
    }

    /// Stop trying more ways, keeping those found, and lay the best.
    pub(crate) fn lay_best_so_far(&mut self, cx: &mut Context<Self>) {
        self.stop_routing();
        self.show_best_candidate(cx);
        if self.suggesting.is_some() {
            self.accept_all_suggestions(cx);
        }
        cx.notify();
    }

    /// Show the next candidate in rank order (`by` 1) or the one before
    /// (`by` -1), as ghosts. Whether there were candidates to step through.
    pub(crate) fn step_candidate(&mut self, by: isize, cx: &mut Context<Self>) -> bool {
        let Some((c, list)) = self.candidates_now() else {
            return false;
        };
        if c.running || list.is_empty() {
            return false;
        }
        let ranked = best_first(&list);
        let at = c
            .shown
            .and_then(|s| ranked.iter().position(|&i| i == s))
            .unwrap_or(0) as isize;
        let next = (at + by).clamp(0, ranked.len() as isize - 1) as usize;
        let index = ranked[next];
        // Stepping past the few listed lists them all.
        if next >= LISTED {
            if let Some(c) = self.candidates.as_mut() {
                c.all = true;
            }
        }
        self.show_candidate(index, cx);
        true
    }

    /// Show candidate `index` as suggestions (ghosts to lay).
    fn show_candidate(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some((_, list)) = self.candidates_now() else {
            return;
        };
        let Some(candidate) = list.get(index) else {
            return;
        };
        let suggestions = candidate.suggestions.clone();
        if let Some(c) = self.candidates.as_mut() {
            c.shown = Some(index);
        }
        self.suggesting = Some(Suggesting::settled(
            suggestions,
            Arc::downgrade(&self.drawing),
            None,
            Vec::new(),
        ));
        cx.notify();
    }

    /// The Connections card's candidates, while there are any.
    pub(crate) fn candidates_section(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (c, list) = self.candidates_now()?;
        let mut out = card();
        if c.running {
            let any_routed = list.iter().any(|c| c.routed > 0);
            return Some(
                out.child(quiet(format!(
                    "Trying every engine every way: {} of {} done…",
                    list.len(),
                    c.ways
                )))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .children(any_routed.then(|| {
                            action_button_at(
                                cx,
                                "candidates-lay-best",
                                0,
                                "Lay best so far",
                                true,
                                |this, cx| this.lay_best_so_far(cx),
                            )
                            .tooltip(super::help::help_tip(
                                "Lay best so far",
                                "Stop trying, and lay every connection the best way found so far routed.",
                            ))
                        }))
                        .child(action_button(
                            cx,
                            "candidates-stop",
                            "Stop",
                            false,
                            |this, cx| {
                                this.dismiss_candidates();
                                cx.notify();
                            },
                        )),
                ),
            );
        }
        if list.is_empty() {
            return Some(
                out.child(quiet("No way found.".into()))
                    .child(action_button(
                        cx,
                        "candidates-dismiss",
                        "Dismiss",
                        false,
                        |this, cx| {
                            this.dismiss_candidates();
                            cx.notify();
                        },
                    )),
            );
        }
        let ranked = best_first(&list);
        let listed = if c.all {
            ranked.len()
        } else {
            ranked.len().min(LISTED)
        };
        for (rank, &i) in ranked.iter().take(listed).enumerate() {
            let candidate = &list[i];
            let shown = c.shown == Some(i);
            let best = rank == 0;
            let clashes = candidate.clashes > 0;
            let mut title = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().flex_1().min_w(px(0.0)).truncate().child(format!(
                    "{} · {}",
                    rank + 1,
                    candidate.name
                )));
            if best && ranked.len() > 1 && candidate.routed > 0 {
                title = title.child(
                    div()
                        .flex_none()
                        .px(px(5.0))
                        .rounded(px(3.0))
                        .text_xs()
                        .font_weight(FontWeight::NORMAL)
                        .bg(rgb(palette::SUCCESS_BG))
                        .text_color(rgb(palette::SUCCESS))
                        .child("Best"),
                );
            }
            let note = div()
                .text_xs()
                .text_color(rgb(if clashes {
                    palette::WARNING
                } else {
                    palette::TEXT_QUIET
                }))
                .child(if candidate.routed == 0 {
                    candidate.summary()
                } else {
                    format!("{} · {}", candidate.summary(), candidate.cost_note())
                });
            let mut row = div()
                .id(("candidate", i))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .px(px(6.0))
                .py(px(3.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(rgb(if shown {
                    palette::ACCENT
                } else {
                    palette::BORDER
                }))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
                .child(title)
                .child(note)
                .on_click(cx.listener(move |this, _, _, cx| this.show_candidate(i, cx)));
            if shown {
                row = row.bg(rgb(palette::ACTIVE_BG));
            }
            out = out.child(row);
        }
        if ranked.len() > LISTED {
            let label = if c.all {
                "Show fewer".to_string()
            } else {
                format!("Show all {}", ranked.len())
            };
            out = out.child(
                div()
                    .id("candidates-all")
                    .text_xs()
                    .text_color(rgb(palette::ACCENT))
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(c) = this.candidates.as_mut() {
                            c.all = !c.all;
                        }
                        cx.notify();
                    })),
            );
        }
        // Why the one shown left any unrouted; when none routed anything,
        // each engine's own reasons, since one may say what to move.
        if let Some(shown) = c.shown.and_then(|s| list.get(s)) {
            let none_routed = list.iter().all(|c| c.routed == 0);
            let from: Vec<&Candidate> = if none_routed {
                list.iter().collect()
            } else {
                vec![shown]
            };
            let mut missed: Vec<String> = Vec::new();
            for candidate in from {
                let engine = candidate.name.split(" \u{b7} ").next().unwrap_or_default();
                for s in &candidate.suggestions {
                    let Err(why) = s.result.as_ref() else {
                        continue;
                    };
                    let line = if none_routed && engines_named(&list) {
                        format!(
                            "{engine}: {} → {}: {}",
                            s.from.label(),
                            s.to.label(),
                            why.reason
                        )
                    } else {
                        format!("{} → {}: {}", s.from.label(), s.to.label(), why.reason)
                    };
                    if !missed.contains(&line) {
                        missed.push(line);
                    }
                }
            }
            for line in missed.iter().take(3) {
                out = out.child(quiet(line.clone()));
            }
            if missed.len() > 3 {
                out = out.child(quiet(format!("and {} more", missed.len() - 3)));
            }
            if shown.routed == 0 {
                out = out.child(quiet(
                    "No engine found a way. Sketch a path, or move a part to make room.".into(),
                ));
            }
        }
        let lay = c
            .shown
            .and_then(|s| list.get(s))
            .filter(|s| s.routed > 0)
            .map(|s| lay_label(s.routed, s.suggestions.len()));
        out = out
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .children(lay.map(|label| {
                        action_button_at(
                            cx,
                            "candidates-lay",
                            0,
                            label,
                            true,
                            |this, cx| this.accept_all_suggestions(cx),
                        )
                        .tooltip(super::help::help_tip(
                            "Lay",
                            "Lay every connection the route shown found a way for, as one undo. The rest stay to route.",
                        ))
                    }))
                    .child(action_button(
                        cx,
                        "candidates-dismiss",
                        "Dismiss",
                        false,
                        |this, cx| {
                            this.dismiss_candidates();
                            cx.notify();
                        },
                    )),
            )
            .child(quiet(
                "↑ ↓ switch the ghosts · Return lays · Esc dismisses".into(),
            ));
        Some(out)
    }
}

/// Whether the candidates are named by engine ("Grid · Shortest first"),
/// as when more than one engine ran.
/// The lay button's words: how many of the shown way's connections it
/// lays, "Lay all 12" when it routed every one, else "Lay 30 of 40 routed".
fn lay_label(routed: usize, of: usize) -> String {
    if routed >= of {
        format!("Lay all {routed}")
    } else {
        format!("Lay {routed} of {of} routed")
    }
}

fn engines_named(list: &[Candidate]) -> bool {
    list.iter().any(|c| c.name.contains(" \u{b7} "))
}

#[cfg(test)]
mod lay_label_tests {
    use super::lay_label;

    #[test]
    fn the_lay_button_says_how_many_it_lays() {
        assert_eq!(lay_label(12, 12), "Lay all 12");
        assert_eq!(lay_label(30, 40), "Lay 30 of 40 routed");
    }
}
