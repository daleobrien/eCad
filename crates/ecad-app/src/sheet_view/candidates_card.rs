//! Candidates (P6) in the Connections card: **Compare** routes the
//! connections Suggest would (the selected footprints', or all) two or
//! three ways on a background thread ([`ecad_core::suggest::candidates_among`]),
//! and lists each with how it scores: how many it routed, their length,
//! vias, and room to spare at its closest to another net. Click one to see
//! it as ghosts on the board, then **Accept all** lays it as Suggest's
//! suggestions are laid; changing the board drops them.

use std::sync::{Mutex, Weak};

use super::cards::card;
use super::rules_panel::quiet;
use super::segmented::action_button;
use super::suggesting::Suggesting;
use super::*;
use ecad_core::suggest::{candidates_among, Candidate};

/// The candidates worked out, and what from.
pub(crate) struct Candidates {
    /// Handed over by the routing job as each is scored.
    found: Arc<Mutex<Vec<Candidate>>>,
    made_from: Weak<Drawing>,
    /// Whether more are still being worked out.
    running: bool,
    /// The one shown as ghosts.
    shown: Option<usize>,
}

impl SheetView {
    /// Route the connections Suggest would two or three ways, to compare.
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
        let total = wanted.len() * (3 + engines.len() - 1);
        self.run_routing(
            "Comparing",
            total,
            move |progress| {
                candidates_among(
                    &drawing,
                    &loaded,
                    &wanted,
                    &engines,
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
                cx.notify();
            },
            cx,
        );
        self.candidates = Some(Candidates {
            found,
            made_from: Arc::downgrade(&self.drawing),
            running: true,
            shown: None,
        });
        cx.notify();
    }

    /// No more candidates coming: keep those found.
    pub(crate) fn candidates_stopped(&mut self) {
        if let Some(c) = self.candidates.as_mut() {
            c.running = false;
        }
    }

    /// The candidates found so far, while the board is as they were worked
    /// out on.
    fn candidates_now(&self) -> Option<(&Candidates, Vec<Candidate>)> {
        let c = self.candidates.as_ref()?;
        let current = c
            .made_from
            .upgrade()
            .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
        // Shown as suggestions and laid, or the board changed: gone.
        if !current {
            return None;
        }
        let list = c.found.lock().ok()?.clone();
        Some((c, list))
    }

    /// Show candidate `index` as suggestions (ghosts to accept).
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
        let mut out = card().child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Candidates"),
        );
        if list.is_empty() {
            out = out.child(quiet(if c.running {
                "Routing the first way…".into()
            } else {
                "None found.".into()
            }));
        } else {
            out = out.child(quiet(
                "Click one to see it; Accept all lays the one shown.".into(),
            ));
        }
        let fewest_vias = list.iter().map(|c| c.vias).min();
        let shortest = list.iter().map(|c| c.length).min_by(|a, b| a.total_cmp(b));
        let most = list.iter().map(|c| c.routed).max();
        for (i, candidate) in list.iter().enumerate() {
            let mut best = Vec::new();
            if list.len() > 1 {
                if Some(candidate.routed) == most
                    && list.iter().any(|o| o.routed != candidate.routed)
                {
                    best.push("routes most");
                }
                if Some(candidate.length) == shortest {
                    best.push("shortest");
                }
                if Some(candidate.vias) == fewest_vias
                    && list.iter().any(|o| o.vias != candidate.vias)
                {
                    best.push("fewest vias");
                }
            }
            let shown = c.shown == Some(i);
            let mut row = div()
                .id(("candidate", i))
                .flex()
                .flex_col()
                .px(px(4.0))
                .py(px(2.0))
                .rounded(px(3.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(candidate.name.clone()),
                )
                .child(quiet(candidate.summary()))
                .children((!best.is_empty()).then(|| quiet(format!("Best: {}", best.join(", ")))))
                .on_click(cx.listener(move |this, _, _, cx| this.show_candidate(i, cx)));
            if shown {
                row = row.bg(rgb(palette::ACTIVE_BG));
            }
            out = out.child(row);
        }
        out = out.child(action_button(
            cx,
            "candidates-dismiss",
            "Dismiss",
            false,
            |this, cx| {
                if this.candidates.as_ref().is_some_and(|c| c.running) {
                    this.stop_routing();
                }
                this.candidates = None;
                this.dismiss_suggestions();
                cx.notify();
            },
        ));
        Some(out)
    }
}
