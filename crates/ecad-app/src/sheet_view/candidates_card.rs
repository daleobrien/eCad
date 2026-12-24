//! Route's candidates in the Actions card. The Route button, stopping
//! after Route ([`super::route_button`]), routes the
//! connections picked in the list (else the board's selection, else all)
//! with every engine every way on a background thread
//! ([`ecad_core::suggest::job`]), and ranks the ways by cost
//! ([`ecad_core::suggest::cost`]: rules broken, then left open, then length,
//! vias, bends and detours). When the run ends the best is shown as ghosts
//! and under **Other ways** the top few are listed in a table, best first: connections routed,
//! millimetres, vias and a score bar, each cell shaded green to red within
//! its column. Click a heading to sort by it (best first). Click a row,
//! or press ↑ ↓, to see it instead; **Lay** (or Return) lays every
//! connection the one shown routed, as one undo.
//!
//! The Route button ([`route_button`], [`SheetView::candidate_buttons`])
//! goes through four states, and while it runs the board shows the routing
//! as it goes ([`SheetView::routes_shown`]): the first way growing, then the
//! best way found so far. Idle: **Route 21**. After that how the run is
//! going stands in its place ([`super::run_progress`]), with the buttons.
//! Running: **Stop**, keeping the ways found (the toolbar shows nothing for
//! this run). Stopped: **Resume** carries on from the stages finished, with
//! ×. Done: **Lay**, with ×. × or Esc puts them away;
//! changing the board drops them.
//!
//! With **Lay when done** on ([`crate::lay_when_done`]) a run that gets
//! to its end lays the best way itself, unless that breaks a rule.

#[cfg(test)]
mod tests;

use super::cards::{card, fold_heading, small_icon, summary};
use super::engine_row::option_row;
use super::route_actions::ACTION_HEIGHT;
use super::rules_panel::quiet;
use super::run_progress::{run_progress, Going, Stage};
use super::segmented::{action_button_at, choice_icon, chooser, Choice};
use super::suggesting::Suggesting;
use super::*;
use ecad_core::connections::End;
use ecad_core::suggest::job::{engine_order, Asked, Job};
use ecad_core::suggest::{best_first, Candidate, Suggestion};

/// Candidates listed before "Show all".
const LISTED: usize = 5;

/// The candidate table's column it's sorted by, each best first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SortBy {
    /// Rank: rules broken, then left open, then quality.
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
    /// Finds them; it holds the drawing they were worked out on.
    job: Job,
    /// Whether more are still being worked out, as the card shows it: this
    /// and `complete` change on the window's tick, with the best shown.
    running: bool,
    /// Whether the run got to its end (else, not running, it was stopped
    /// and can carry on).
    complete: bool,
    /// The one shown as ghosts (an index into `found`).
    shown: Option<usize>,
    /// Whether every candidate is listed, not only the top few.
    all: bool,
    /// The table's order.
    sort: SortBy,
    /// What the board shows of the run going.
    live: Live,
}

/// What a run has to show, copied from its job only when there's more:
/// the first way as it grows, then the best way so far.
#[derive(Default)]
struct Live {
    /// The ways found when it was copied, and the steps done if none were.
    at: Option<(usize, usize)>,
    routes: Arc<Vec<Suggestion>>,
}

impl Live {
    fn catch_up(&mut self, job: &Job) {
        let status = job.status();
        let done = if status.ways == 0 { status.done } else { 0 };
        let at = Some((status.ways, done));
        if self.at == at {
            return;
        }
        self.at = at;
        let mut routes = if status.ways == 0 {
            job.laying()
        } else {
            let mut found = job.found();
            match best_first(&found).first() {
                Some(&best) => found.swap_remove(best).suggestions,
                None => Vec::new(),
            }
        };
        // One with no way yet may still get one.
        routes.retain(|s| s.result.is_ok());
        self.routes = Arc::new(routes);
    }
}

impl Drop for Candidates {
    /// Put away, however that came about: nothing is left routing for them.
    fn drop(&mut self) {
        self.job.stop();
    }
}

impl SheetView {
    /// Route `wanted` with every engine every way, rank the ways, and show
    /// the best when done.
    pub(crate) fn start_candidates_of(&mut self, wanted: Vec<(End, End)>, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        self.dismiss_improve();
        if wanted.is_empty() {
            self.lay_note = Some("Nothing to route.".into());
            self.candidates = None;
            cx.notify();
            return;
        }
        self.dismiss_suggestions();
        self.lay_note = None;
        // The run going, if any, while its candidates are still here to
        // stop it by.
        self.stop_routing();
        // As the first save would, which would drop the run.
        self.keep_footprints();
        let job = Job::new(Asked {
            drawing: self.drawing.clone(),
            footprints: self.derived().footprints.clone(),
            wanted,
            engines: engine_order(self.route_engine()),
            push: self.pushable(),
        });
        self.candidates = Some(Candidates {
            job,
            running: false,
            complete: false,
            shown: None,
            all: false,
            sort: SortBy::Score,
            live: Live::default(),
        });
        self.run_candidates(cx);
    }

    /// Run the candidates' ways, carrying on from the stages already
    /// finished (none, for a new run).
    fn run_candidates(&mut self, cx: &mut Context<Self>) {
        self.stop_routing();
        // Out of the view while the run is handed over: that stops any job
        // going, and would stop this one just as it starts.
        let Some(mut c) = self.candidates.take() else {
            return;
        };
        let run = c.job.start();
        c.running = run.is_some();
        let Some(run) = run else {
            // Stopped just as it got to its end: there's nothing to carry on.
            self.candidates = Some(c);
            self.candidates_done(cx);
            return;
        };
        self.run_routing_at(
            "Routing",
            c.job.status().total,
            true,
            move |_| run.go(),
            |view, (), _current, cx| view.candidates_done(cx),
            cx,
        );
        self.candidates = Some(c);
        cx.notify();
    }

    /// The run got to its end: show the best way, and with Lay when done,
    /// lay it. One that breaks a rule is left for the user to choose.
    fn candidates_done(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.candidates.as_mut() {
            c.running = false;
            c.complete = true;
        }
        self.show_best_candidate(cx);
        if self.lay_when_done {
            let best = self.candidates_now().and_then(|(c, list)| {
                let best = list.get(c.shown?)?;
                Some((best.routed, best.clashes))
            });
            match best {
                Some((routed, 0)) if routed > 0 => self.accept_all_suggestions(cx),
                Some((routed, _)) if routed > 0 => {
                    self.lay_note = Some(
                        "Not laid: the best way breaks a rule. Lay it, or pick another.".into(),
                    );
                }
                _ => {}
            }
        }
        cx.notify();
    }

    /// The Options card's When done row: lay the best when a run ends, or
    /// show it and wait.
    pub(crate) fn lay_when_done_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::shown(choice_icon(Icon::LayDown), true).tip(
                "Lay when done: lay the best it found by itself, as one undo. Stopping it lays nothing, and a way that breaks a rule waits for you",
            ),
            Choice::shown(choice_icon(Icon::Eye), false)
                .tip("Look first: show the best it found, and wait for Lay or Keep"),
        ];
        let pick = chooser(
            cx,
            "lay-when-done",
            choices,
            self.lay_when_done,
            |this, on, cx| {
                if on != this.lay_when_done {
                    this.toggle_lay_when_done(cx);
                }
            },
        );
        option_row("When done", pick)
    }

    /// Lay when done or not, from now on (a run going included), and
    /// remember it.
    pub(crate) fn toggle_lay_when_done(&mut self, cx: &mut Context<Self>) {
        self.lay_when_done = !self.lay_when_done;
        crate::lay_when_done::remember(self.lay_when_done);
        cx.notify();
    }

    /// ▶ on a stopped run: carry on from where it stopped.
    fn resume_candidates(&mut self, cx: &mut Context<Self>) {
        if self.candidates_listed() {
            // The way looked at gives its place to the run's.
            self.suggesting = None;
            if let Some(c) = self.candidates.as_mut() {
                c.shown = None;
            }
            self.run_candidates(cx);
        }
    }

    /// ■ on the run: stop it, and show the best way so far.
    fn stop_candidates(&mut self, cx: &mut Context<Self>) {
        self.stop_routing();
        if self.suggesting.is_none() {
            self.show_best_candidate(cx);
        }
    }

    /// The routes to draw over the board: the suggestions, else what
    /// Route's run has so far. Those are only to look at: they can't be
    /// clicked or laid while they still change.
    pub(crate) fn routes_shown(&mut self) -> Arc<Vec<Suggestion>> {
        let suggested = self.suggestions_shown();
        if self.suggesting.is_some() || !self.candidates_listed() {
            return suggested;
        }
        match self.candidates.as_mut() {
            Some(c) if c.running => {
                c.live.catch_up(&c.job);
                c.live.routes.clone()
            }
            _ => suggested,
        }
    }

    /// No more candidates coming: stop the run, keeping those found.
    pub(crate) fn candidates_stopped(&mut self) {
        if let Some(c) = self.candidates.as_mut() {
            c.job.stop();
            c.running = false;
        }
    }

    /// Whether Route's candidates are in the card (working or done).
    pub(crate) fn candidates_listed(&self) -> bool {
        self.candidates
            .as_ref()
            .is_some_and(|c| Arc::ptr_eq(&c.job.asked().drawing, &self.drawing))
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
        // Laid, or the board changed: gone.
        if !self.candidates_listed() {
            return None;
        }
        let c = self.candidates.as_ref()?;
        Some((c, c.job.found()))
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
        // Mid-run the ways come in as they're found.
        if list.is_empty() {
            return c.complete.then(|| out.child(quiet("No way found.".into())));
        }
        let ranked = ordered(&list, c.sort);
        let count = match ranked.len() {
            1 => "1 way".to_string(),
            n => format!("{n} ways"),
        };
        out = out.child(fold_heading(
            "other-ways",
            self.open.other_ways,
            "Other ways",
            Some(summary(count)),
            None,
            cx,
            |this| this.open.other_ways = !this.open.other_ways,
        ));
        if self.open.other_ways {
            out = self.ways_listed(out, (c, &list, &ranked), cx);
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
        let hint = if c.complete {
            Some("↑ ↓ switch the ghosts · Return lays · Esc dismisses")
        } else if !c.running {
            Some("Stopped: click a way to see it · Resume carries on · Esc dismisses")
        } else {
            None
        };
        out = out.children(hint.map(|h| quiet(h.into())));
        Some(out)
    }

    /// The table of ways, the first few unless all are asked for.
    fn ways_listed(
        &self,
        mut out: Div,
        (c, list, ranked): (&Candidates, &[Candidate], &[usize]),
        cx: &mut Context<Self>,
    ) -> Div {
        let listed = if c.all {
            ranked.len()
        } else {
            ranked.len().min(LISTED)
        };
        out = out.child(candidate_table(c, list, &ranked[..listed], cx));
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
        out
    }

    /// How Route's run is going, where its button stood, with
    /// [`Self::candidate_buttons`].
    pub(crate) fn candidates_progress(&self, cx: &mut Context<Self>) -> Option<Div> {
        let buttons = self.candidate_buttons(cx)?;
        let c = self.candidates.as_ref()?;
        let status = c.job.status();
        let going = Going {
            title: match (c.running, c.complete) {
                (true, _) => "Trying every way",
                (_, true) => "Done",
                _ => "Stopped",
            },
            stages: vec![Stage {
                name: "Route",
                share: 1.0,
                part: status.done as f32 / status.total.max(1) as f32,
                over: c.complete,
            }],
            course: c.job.course(),
            open: self.derived().connections.list.len(),
            score: None,
            running: c.running,
        };
        Some(run_progress(going, buttons))
    }

    /// The buttons while candidates are listed. Running: **Stop** (the ways
    /// found are kept). Stopped: **Resume**, and ×. Done: **Lay** the one
    /// shown, and ×. `None` with no candidates.
    pub(crate) fn candidate_buttons(&self, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let (c, list) = self.candidates_now()?;
        let mut out: Vec<AnyElement> = Vec::new();
        if c.running {
            out.push(
                action_button_at(cx, "candidates-stop", 0, "Stop", false, |this, cx| {
                    this.stop_candidates(cx)
                })
                .tooltip(super::help::help_tip(
                    "Stop",
                    "Stop trying more ways, keeping those found; Resume carries on.",
                ))
                .into_any_element(),
            );
            return Some(out);
        }
        if !c.complete {
            out.push(
                action_button_at(cx, "candidates-resume", 0, "Resume", false, |this, cx| {
                    this.resume_candidates(cx)
                })
                .tooltip(super::help::help_tip(
                    "Carry on",
                    "Carry on trying ways from where it stopped. A way stopped partway is tried again from its start.",
                ))
                .into_any_element(),
            );
        } else if let Some(label) = c
            .shown
            .and_then(|s| list.get(s))
            .filter(|s| s.routed > 0)
            .map(|s| lay_label(s.routed, s.suggestions.len()))
        {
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
            action_button_at(cx, "candidates-dismiss", 0, "\u{d7}", false, |this, cx| {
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

/// The least the Route button takes; it has what the icons after it leave.
const ROUTE_WIDTH: f32 = 112.0;

/// The Route button, with nothing running.
pub(crate) fn route_button(
    cx: &Context<SheetView>,
    id: &'static str,
    icon: Icon,
    label: String,
    (title, tip): (&'static str, &'static str),
    on: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .min_w(px(ROUTE_WIDTH))
        .h(px(ACTION_HEIGHT))
        .px(px(4.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(palette::BORDER))
        .bg(rgb(palette::WHITE))
        .overflow_hidden()
        .cursor_pointer()
        .text_sm()
        .text_color(rgb(palette::INK))
        .hover(|s| s.border_color(rgb(palette::ACCENT)))
        .child(small_icon(icon, 18.0, rgb(palette::INK)))
        .child(div().truncate().child(label))
        .tooltip(super::help::help_tip(title, tip))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                on(this, cx);
                cx.notify();
            }),
        )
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
                "How good the way is: rules broken, then connections left open once the pours are filled, then length, vias, bends and detours. A longer bar is better. Sorts best first.",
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
