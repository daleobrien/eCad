//! Route's candidates in the Connections card. **Route** routes the
//! connections picked in the list (else the board's selection, else all)
//! with every engine every way on a background thread
//! ([`ecad_core::suggest::candidates_every`]), and ranks the ways by cost
//! ([`ecad_core::suggest::cost`]: clashes, then unrouted, then length,
//! vias, bends and detours). When the run ends the best is shown as ghosts
//! and the top few are listed in a table, best first: connections routed,
//! millimetres, vias and a score bar, each cell shaded green to red within
//! its column. Click a heading to sort by it (best first). Click a row,
//! or press ↑ ↓, to see it instead; **Lay** (or Return) lays every
//! connection the one shown routed, as one undo, and **Lay best so far**
//! does the same mid-run. Those buttons stand where **Route** was
//! ([`SheetView::candidate_buttons`]), with **Route again** and × (or
//! Esc) to put them away. Changing the board drops them.

use std::sync::{Mutex, Weak};

use super::cards::card;
use super::rules_panel::quiet;
use super::segmented::{action_button, action_button_at};
use super::suggesting::Suggesting;
use super::*;
use ecad_core::suggest::{best_first, candidates_every, ways_tried, Candidate};

/// Candidates listed before "Show all".
const LISTED: usize = 5;

/// The candidate table's column it's sorted by, each best first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SortBy {
    /// Rank: clashes, then unrouted, then quality.
    #[default]
    Score,
    /// Fewest left unrouted first, then most routed.
    Done,
    /// Shortest first.
    Length,
    /// Fewest first.
    Vias,
}

/// How a cell is shaded, by where it falls between its column's best and
/// worst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shade {
    Good,
    Middling,
    Poor,
    /// Every row the same, or nothing to judge.
    Plain,
}

impl Shade {
    fn bg(self) -> Option<u32> {
        match self {
            Shade::Good => Some(palette::SUCCESS_BG),
            Shade::Middling => Some(palette::WARNING_BG),
            Shade::Poor => Some(palette::ERROR_BG),
            Shade::Plain => None,
        }
    }
}

/// Where `value` falls from `best` to `worst`: the nearest third good,
/// the farthest poor. Works whichever way is better.
fn shade(value: f64, best: f64, worst: f64) -> Shade {
    if (worst - best).abs() < 1e-9 {
        return Shade::Plain;
    }
    let t = (value - best) / (worst - best);
    if t <= 1.0 / 3.0 {
        Shade::Good
    } else if t >= 2.0 / 3.0 {
        Shade::Poor
    } else {
        Shade::Middling
    }
}

/// Indices into `list` in the table's order: rank, then stably by `by`.
/// Ways that routed nothing go last by length and vias, having none.
fn ordered(list: &[Candidate], by: SortBy) -> Vec<usize> {
    let mut order = best_first(list);
    match by {
        SortBy::Score => {}
        SortBy::Done => {
            order.sort_by_key(|&i| (unrouted(&list[i]), std::cmp::Reverse(list[i].routed)))
        }
        SortBy::Length => order.sort_by(|&a, &b| {
            let (a, b) = (&list[a], &list[b]);
            (a.routed == 0)
                .cmp(&(b.routed == 0))
                .then(a.length.total_cmp(&b.length))
        }),
        SortBy::Vias => order.sort_by_key(|&i| (list[i].routed == 0, list[i].vias)),
    }
    order
}

/// A candidate's name made short for the table: "Topological · Shortest
/// first" is "Topo · Short". The full name is in its tooltip.
fn short_name(name: &str) -> String {
    name.replace("Topological", "Topo")
        .replace("PathFinder", "Path")
        .replace("Shortest first", "Short")
        .replace("Longest first", "Long")
        .replace(" first", "")
}

/// Connections a candidate left unrouted.
fn unrouted(c: &Candidate) -> usize {
    c.suggestions.len().saturating_sub(c.routed)
}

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
    /// The table's order.
    sort: SortBy,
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
            sort: SortBy::Score,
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

    /// Show the next candidate in the table's order (`by` 1) or the one
    /// before (`by` -1), as ghosts. Whether there were candidates to step
    /// through.
    pub(crate) fn step_candidate(&mut self, by: isize, cx: &mut Context<Self>) -> bool {
        let Some((c, list)) = self.candidates_now() else {
            return false;
        };
        if c.running || list.is_empty() {
            return false;
        }
        let ranked = ordered(&list, c.sort);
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
            return Some(out.child(quiet(format!(
                "Trying every engine every way: {} of {} done…",
                list.len(),
                c.ways
            ))));
        }
        if list.is_empty() {
            return Some(out.child(quiet("No way found.".into())));
        }
        let ranked = ordered(&list, c.sort);
        let listed = if c.all {
            ranked.len()
        } else {
            ranked.len().min(LISTED)
        };
        out = out.child(candidate_table(c, &list, &ranked[..listed], cx));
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
        out = out.child(quiet(
            "↑ ↓ switch the ghosts · Return lays · Esc dismisses".into(),
        ));
        Some(out)
    }

    /// The buttons that stand in for Route while candidates are listed:
    /// mid-run, **Lay best so far** and **Stop**; when done, **Lay** the one
    /// shown, **Route again**, and × to dismiss. `None` with no candidates.
    pub(crate) fn candidate_buttons(&self, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let (c, list) = self.candidates_now()?;
        let mut out: Vec<AnyElement> = Vec::new();
        if c.running {
            if list.iter().any(|c| c.routed > 0) {
                out.push(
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
                    .into_any_element(),
                );
            }
            out.push(
                action_button(cx, "candidates-stop", "Stop", false, |this, cx| {
                    this.dismiss_candidates();
                    cx.notify();
                })
                .into_any_element(),
            );
            return Some(out);
        }
        let lay = c
            .shown
            .and_then(|s| list.get(s))
            .filter(|s| s.routed > 0)
            .map(|s| lay_label(s.routed, s.suggestions.len()));
        if let Some(label) = lay {
            out.push(
                action_button_at(cx, "candidates-lay", 0, label, true, |this, cx| {
                    this.accept_all_suggestions(cx)
                })
                .tooltip(super::help::help_tip(
                    "Lay",
                    "Lay every connection the way shown found a way for, as one undo. The rest stay to route.",
                ))
                .into_any_element(),
            );
        }
        out.push(
            action_button(
                cx,
                "candidates-again",
                "↻ Route again",
                false,
                |this, cx| this.start_candidates(cx),
            )
            .tooltip(super::help::help_tip(
                "Route again",
                "Route the connections wanted again, every engine every way.",
            ))
            .into_any_element(),
        );
        out.push(
            action_button(cx, "candidates-dismiss", "×", false, |this, cx| {
                this.dismiss_candidates();
                cx.notify();
            })
            .tooltip(super::help::help_tip(
                "Dismiss (Esc)",
                "Put the ways found away, with their ghosts.",
            ))
            .into_any_element(),
        );
        Some(out)
    }
}

/// Widths of the table's number columns: routed, mm, vias, score.
const COLUMNS: [f32; 4] = [38.0, 30.0, 26.0, 44.0];

/// The candidates in `rows`, as a table: a heading to sort by, then a row
/// each, its cells shaded against every candidate's.
fn candidate_table(
    c: &Candidates,
    list: &[Candidate],
    rows: &[usize],
    cx: &mut Context<SheetView>,
) -> Div {
    let best_rank = best_first(list).first().copied();
    // The ranges each column's shading runs over: ways that routed
    // something, as one that routed nothing has no length or vias.
    let some: Vec<&Candidate> = list.iter().filter(|c| c.routed > 0).collect();
    let range = |f: &dyn Fn(&Candidate) -> f64| {
        some.iter()
            .map(|c| f(c))
            .fold(None, |r: Option<(f64, f64)>, v| {
                Some(r.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))))
            })
    };
    let left = range(&|c| unrouted(c) as f64);
    let length = range(&|c| c.length);
    let vias = range(&|c| c.vias as f64);
    let quality = range(&|c| c.cost().quality);
    let mut table = div().flex().flex_col();
    // The heading: each number column sorts by itself.
    let heading = |name: &'static str, by: SortBy, width: f32, tip: &'static str| {
        let on = c.sort == by;
        div()
            .id(name)
            .w(px(width))
            .flex_none()
            .text_right()
            .whitespace_nowrap()
            .cursor_pointer()
            .text_color(rgb(if on {
                palette::INK
            } else {
                palette::TEXT_QUIET
            }))
            .when(on, |d| d.font_weight(FontWeight::MEDIUM))
            .hover(|s| s.text_color(rgb(palette::INK)))
            .child(format!("{}{}", tip_label(by), if on { " ↓" } else { "" }))
            .tooltip(super::help::help_tip(tip_label(by), tip))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(c) = this.candidates.as_mut() {
                    c.sort = by;
                }
                cx.notify();
            }))
    };
    table = table.child(
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(4.0))
            .pb(px(3.0))
            .border_b_1()
            .border_color(rgb(palette::BORDER_CARD))
            .text_xs()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_color(rgb(palette::TEXT_QUIET))
                    .truncate()
                    .child("Way"),
            )
            .child(heading(
                "candidates-sort-done",
                SortBy::Done,
                COLUMNS[0],
                "Connections routed, of those it tried. Shaded by how many it left unrouted. Sorts fewest left first.",
            ))
            .child(heading(
                "candidates-sort-mm",
                SortBy::Length,
                COLUMNS[1],
                "Track length in all, millimetres. Sorts shortest first.",
            ))
            .child(heading(
                "candidates-sort-vias",
                SortBy::Vias,
                COLUMNS[2],
                "Vias. Sorts fewest first.",
            ))
            .child(heading(
                "candidates-sort-score",
                SortBy::Score,
                COLUMNS[3],
                "How good the way is: clashes, then unrouted, then length, vias, bends and detours. A longer bar is better. Sorts best first.",
            )),
    );
    let cell = |shade: Shade, width: f32| {
        div()
            .w(px(width))
            .flex_none()
            .flex()
            .justify_end()
            .px(px(3.0))
            .rounded(px(3.0))
            .when_some(shade.bg(), |d, bg| d.bg(rgb(bg)))
    };
    let judge = |v: f64, r: Option<(f64, f64)>, higher_better: bool| match r {
        Some((lo, hi)) if higher_better => shade(v, hi, lo),
        Some((lo, hi)) => shade(v, lo, hi),
        None => Shade::Plain,
    };
    for &i in rows {
        let candidate = &list[i];
        let shown = c.shown == Some(i);
        let any = candidate.routed > 0;
        let done_shade = if candidate.clashes > 0 {
            Shade::Poor
        } else if any {
            judge(unrouted(candidate) as f64, left, false)
        } else {
            Shade::Poor
        };
        let q = candidate.cost().quality;
        let (length_shade, vias_shade, score_shade) = if any {
            (
                judge(candidate.length, length, false),
                judge(candidate.vias as f64, vias, false),
                judge(q, quality, false),
            )
        } else {
            (Shade::Plain, Shade::Plain, Shade::Plain)
        };
        // The score bar: the best quality over this one's, so the best
        // fills it.
        let fill = match quality {
            Some((lo, _)) if any && q > 0.0 => (lo / q).clamp(0.08, 1.0) as f32,
            _ => 0.0,
        };
        let bar_w = COLUMNS[3] - 8.0;
        let dash = || "—".to_string();
        let mut row = div()
            .id(("candidate", i))
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(4.0))
            .py(px(3.0))
            .border_b_1()
            .border_color(rgb(palette::BORDER_CARD))
            .text_xs()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
            .child(
                div()
                    .id(("candidate-name", i))
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .when(best_rank == Some(i), |d| d.font_weight(FontWeight::MEDIUM))
                    .child(short_name(&candidate.name))
                    .tooltip(super::help::help_tip(
                        format!("{} — {}", candidate.name, candidate.summary()),
                        "",
                    )),
            )
            .child(
                cell(done_shade, COLUMNS[0])
                    .when(candidate.clashes > 0, |d| d.text_color(rgb(palette::ERROR)))
                    .child(format!(
                        "{}/{}",
                        candidate.routed,
                        candidate.suggestions.len()
                    )),
            )
            .child(cell(length_shade, COLUMNS[1]).child(if any {
                format!("{:.0}", candidate.length)
            } else {
                dash()
            }))
            .child(cell(vias_shade, COLUMNS[2]).child(if any {
                candidate.vias.to_string()
            } else {
                dash()
            }))
            .child(
                div()
                    .id(("candidate-score", i))
                    .child(
                        cell(score_shade, COLUMNS[3]).py(px(4.0)).child(
                            div()
                                .w(px(bar_w))
                                .h(px(5.0))
                                .rounded(px(3.0))
                                .bg(rgb(palette::TRACK_BG))
                                .child(
                                    div()
                                        .w(px(bar_w * fill))
                                        .h(px(5.0))
                                        .rounded(px(3.0))
                                        .bg(rgb(palette::ACCENT)),
                                ),
                        ),
                    )
                    .tooltip(super::help::help_tip(
                        if any {
                            candidate.cost_note()
                        } else {
                            "Routed nothing".to_string()
                        },
                        "",
                    )),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.show_candidate(i, cx)));
        if shown {
            row = row.bg(rgb(palette::ACTIVE_BG));
        }
        table = table.child(row);
    }
    table
}

/// A sort column's heading.
fn tip_label(by: SortBy) -> &'static str {
    match by {
        SortBy::Score => "Score",
        SortBy::Done => "Done",
        SortBy::Length => "mm",
        SortBy::Vias => "Vias",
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
mod table_tests {
    use super::{shade, short_name, Shade};

    #[test]
    fn cells_shade_by_where_they_fall_between_best_and_worst() {
        // Lower better.
        assert_eq!(shade(700.0, 700.0, 760.0), Shade::Good);
        assert_eq!(shade(730.0, 700.0, 760.0), Shade::Middling);
        assert_eq!(shade(760.0, 700.0, 760.0), Shade::Poor);
        // Higher better: best above worst.
        assert_eq!(shade(24.0, 24.0, 20.0), Shade::Good);
        assert_eq!(shade(20.0, 24.0, 20.0), Shade::Poor);
        // All alike: nothing to say.
        assert_eq!(shade(5.0, 5.0, 5.0), Shade::Plain);
    }

    #[test]
    fn table_names_drop_first() {
        assert_eq!(short_name("Maze · Shortest first"), "Maze · Short");
        assert_eq!(
            short_name("Topological · Longest first · Rip-up"),
            "Topo · Long · Rip-up"
        );
        assert_eq!(short_name("Maze · Bottom first"), "Maze · Bottom");
    }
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
