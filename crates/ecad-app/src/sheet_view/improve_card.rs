//! Route's run on a copy of the whole board, in the Actions card: every
//! way, then Improve, then Combine, as far as chosen
//! ([`super::route_button`]), on a background thread
//! ([`ecad_core::suggest::job::improve`]), keeping what makes the board
//! score better ([`ecad_core::suggest::thorough()`]). The card sets the best
//! board so far beside the one on the screen: connections open, rules broken,
//! millimetres, vias and score, and the swaps it made. The canvas shows that
//! board as it gets better ([`better`]). Nothing changes until **Keep** (or
//! Return), which takes it as one undo; with Lay when done it's kept by
//! itself at the end. A run that ends with nothing better offers the board
//! with its tracks laid more neatly, if they can be, and says that only the
//! looks changed. Asked for a neater board ([`Asked::neater`]), it ends by laying
//! routes again in bundles, a stage of its own.
//!
//! **Shorten Tracks**, an icon there, runs in the same card: only laying
//! routes again, the selected tracks' or all of them, to save length, vias
//! and bends ([`ecad_core::suggest::Shorten`]).
//!
//! How it's going stands where the button did ([`super::run_progress`]), with
//! its buttons: running, **Stop**; stopped, **Resume** carries on from the best board; stopped
//! or done with a better board, **Keep**; and × (or Esc) puts it away.
//! Changing the drawing drops it, and a note says so, but for what saving
//! changes ([`Asked::still`]), since a run can outlast an autosave. So the
//! card's own buttons that change the board (Swaps, Nudges, Fix faulty,
//! Sketch, Paint layer, Trim Dead Copper), and the ticks in Swaps to review, are hidden until
//! it's kept or put away.

pub(crate) mod better;
#[cfg(test)]
mod tests;

use super::cards::card;
use super::rules_panel::quiet;
use super::run_progress::{run_progress, Going, Stage};
use super::segmented::action_button_at;
use super::*;
use ecad_core::suggest::job::engine_order;
use ecad_core::suggest::job::improve::{Asked, ImproveJob};
use ecad_core::suggest::{
    scope_steps, shorten_steps, BoardScore, Doing, Effort, Improved, Scope, Shorten,
};
use ecad_core::swaps;

/// Swaps listed before "and 3 more".
const SWAPS_LISTED: usize = 6;

/// What's said of a board that's no better, only neater: with nothing else
/// about it changed, and with some.
const ONLY_NEATER: &str = "No better board found, but a neater one: only the tracks' looks change.";
const NEATER: &str = "No better board found, but a neater one.";

/// Widths of the figures' columns: the board now, and improved.
const COLUMN: f32 = 62.0;

/// A board being improved, or improved and not yet kept.
pub(crate) struct Improving {
    pub(super) job: ImproveJob,
    /// The drawing as last seen to be the one it's for (see
    /// [`SheetView::check_improving`]).
    fits: Arc<Drawing>,
    /// As the card shows it, changed on the window's tick.
    running: bool,
    /// Whether it got to its end (else, not running, it can carry on).
    complete: bool,
    /// Its best board, as the canvas shows it.
    showing: better::Showing,
}

impl Improving {
    /// Whether it's Shorten Tracks.
    fn shortens(&self) -> bool {
        self.job.asked().shorten.is_some()
    }

    /// What it's at, in words.
    fn doing(&self) -> &'static str {
        match self.job.doing() {
            _ if self.job.bundling().is_some() => "Making it neater",
            _ if self.shortens() => "Shortening",
            _ if self.only_improves() => "Improving",
            None | Some(Doing::Routing) => "Trying every way",
            Some(Doing::Improving) => "Improving",
            Some(Doing::Breeding) => "Combining the best",
        }
    }

    /// Whether it's Improve by itself, with no Route before it.
    pub(super) fn only_improves(&self) -> bool {
        self.job.asked().effort == Effort::Quick && !self.shortens()
    }

    /// What it was started as.
    fn name(&self) -> &'static str {
        if self.shortens() {
            "Shorten Tracks"
        } else if self.only_improves() {
            "Improve"
        } else {
            "Route"
        }
    }

    /// Its stages, as far as it goes.
    fn stages(&self) -> Vec<Stage> {
        let bundling = self.job.bundling();
        let mut stages = self.routing_stages(self.complete || bundling.is_some());
        if self.job.asked().neater {
            stages.push(Stage {
                name: "Neater",
                share: 0.5,
                part: bundling.unwrap_or(0.0),
                over: self.complete,
            });
        }
        stages
    }

    /// Those before laying it neater, all `over` or not.
    fn routing_stages(&self, over: bool) -> Vec<Stage> {
        let asked = self.job.asked();
        if self.shortens() || self.only_improves() {
            let status = self.job.status();
            return vec![Stage {
                name: self.name(),
                share: 1.0,
                part: status.done as f32 / status.total.max(1) as f32,
                over,
            }];
        }
        let order = [
            ("Route", Doing::Routing, 1.0),
            ("Improve", Doing::Improving, 1.0),
            ("Combine", Doing::Breeding, 3.0),
        ];
        let stages = match asked.effort {
            Effort::Route => 1,
            // Quick is one stage, above.
            Effort::Quick | Effort::Routed => 2,
            Effort::Thorough => 3,
        };
        let now = self.job.doing().unwrap_or(Doing::Routing);
        let at = order.iter().position(|s| s.1 == now).unwrap_or(0);
        let stage = |(i, (name, _, share)): (usize, (&'static str, Doing, f32))| Stage {
            name,
            share,
            part: if i == at { self.job.stage_part() } else { 0.0 },
            over: over || i < at,
        };
        let order = order.into_iter().take(stages);
        order.enumerate().map(stage).collect()
    }
}

impl Drop for Improving {
    /// Put away, however that came about: nothing is left running for it.
    fn drop(&mut self) {
        self.job.stop();
    }
}

impl SheetView {
    /// Whether there's a board with something on it to improve.
    pub(crate) fn can_improve(&self) -> bool {
        let routed = self.board_ref().is_some_and(|b| !b.routes.is_empty());
        routed || !self.derived().connections.list.is_empty()
    }

    /// Whether the Actions card has Improve and Shorten Tracks: with routes to lay again
    /// and no run listed.
    pub(super) fn can_better(&self) -> bool {
        self.routing.improving.is_none() && self.board_ref().is_some_and(|b| !b.routes.is_empty())
    }

    /// **Shorten Tracks**: lay the selected tracks' routes again (with no
    /// track or via selected, every route) where that's shorter, away from
    /// the screen, in the Actions card.
    pub(crate) fn start_shorten(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board_ref() else {
            return;
        };
        let tracks = board.tracks.iter().map(|t| t.id);
        let picked: HashSet<Uuid> = tracks
            .chain(board.vias.iter().map(|v| v.id))
            .filter(|id| self.pcb.selection.contains(id))
            .collect();
        let only = (!picked.is_empty()).then_some(picked);
        self.show_activity(Activity::Route, cx);
        self.start_job(Effort::Quick, None, Some(Shorten { only }), cx);
    }

    /// Route, and as far on as `effort` says, on a copy of the board held to
    /// `scope` ([`super::route_button`]).
    pub(crate) fn start_improving(&mut self, effort: Effort, scope: Scope, cx: &mut Context<Self>) {
        self.start_job(effort, Some(scope), None, cx);
    }

    fn start_job(
        &mut self,
        effort: Effort,
        scope: Option<Scope>,
        shorten: Option<Shorten>,
        cx: &mut Context<Self>,
    ) {
        self.commit_edit(cx);
        self.settle_now();
        self.ensure_board_footprints();
        self.stop_routing();
        self.routing.improving = None;
        let footprints = self.derived().footprints.clone();
        let engines = engine_order(self.route_engine());
        let neater = self.routing.choice.neater && shorten.is_none();
        let usual = scope.clone().unwrap_or_default();
        let (steps, none) = match &shorten {
            None => (
                effort.steps(scope_steps(&self.drawing, &footprints, &engines, &usual)),
                "Nothing to route or improve.",
            ),
            Some(shorten) => (
                shorten_steps(&self.drawing, shorten, &engines),
                "Nothing to shorten: it lays again only what the router laid from pad to pad, not tracks drawn or changed by hand.",
            ),
        };
        if steps == 0 {
            self.routing.lay_note = Some(none.into());
            cx.notify();
            return;
        }
        self.dismiss_candidates();
        self.routing.lay_note = None;
        // Shorten is asked for less track, not to finish connections.
        let drawing = match shorten {
            None => self.drawing_to_route(),
            Some(_) => self.drawing.clone(),
        };
        self.routing.improving = Some(Improving {
            job: ImproveJob::new(Asked {
                drawing,
                footprints,
                engines,
                effort,
                steps,
                shorten,
                scope,
                neater,
            }),
            fits: self.drawing.clone(),
            running: false,
            complete: false,
            showing: Default::default(),
        });
        self.run_improve(cx);
    }

    /// Run it, from its best board so far.
    fn run_improve(&mut self, cx: &mut Context<Self>) {
        self.stop_routing();
        // Out of the view while the run is handed over, as Route's are.
        let Some(mut improving) = self.routing.improving.take() else {
            return;
        };
        let run = improving.job.start();
        improving.running = run.is_some();
        // Stopped just as it got to its end, there's nothing to carry on.
        improving.complete = run.is_none();
        if let Some(run) = run {
            self.run_routing_at(
                if improving.shortens() {
                    "Shortening"
                } else if improving.only_improves() {
                    "Improving"
                } else {
                    "Routing"
                },
                improving.job.status().total,
                true,
                move |_| run.go(),
                |view, (), _current, cx| view.improve_done(cx),
                cx,
            );
        }
        self.routing.improving = Some(improving);
        cx.notify();
    }

    /// It got to its end; with Lay when done, a better board is kept.
    fn improve_done(&mut self, cx: &mut Context<Self>) {
        if let Some(improving) = self.routing.improving.as_mut() {
            improving.running = false;
            improving.complete = true;
        }
        let shortens = self
            .routing
            .improving
            .as_ref()
            .is_some_and(Improving::shortens);
        if self.routing.lay_when_done && !shortens && self.improve_ready() {
            self.keep_improved(cx);
        }
        cx.notify();
    }

    /// Stop it where it is, keeping the best board so far.
    pub(crate) fn improve_stopped(&mut self) {
        if let Some(improving) = self.routing.improving.as_mut() {
            improving.job.stop();
            improving.running = false;
        }
    }

    /// Put it away, stopping it.
    pub(crate) fn dismiss_improve(&mut self) {
        if self.routing.improving.as_ref().is_some_and(|i| i.running) {
            self.stop_routing();
        }
        self.routing.improving = None;
    }

    /// Put it away once the drawing isn't the one it's for, saying so after
    /// whatever the change itself said. Called as the window is drawn, and
    /// before its board is kept.
    pub(crate) fn check_improving(&mut self) {
        let Some(improving) = self.routing.improving.as_mut() else {
            return;
        };
        if Arc::ptr_eq(&improving.fits, &self.drawing) {
            return;
        }
        if improving.job.asked().still(&self.drawing) {
            improving.fits = self.drawing.clone();
            return;
        }
        let found = improving.job.found();
        let dropped = dropped_note(improving.name(), found.map(|found| found.better()));
        self.dismiss_improve();
        self.routing.lay_note = Some(match self.routing.lay_note.take() {
            Some(said) => format!("{said} {dropped}"),
            None => dropped,
        });
    }

    /// Whether Return would keep a better board.
    pub(crate) fn improve_ready(&self) -> bool {
        self.routing
            .improving
            .as_ref()
            .is_some_and(|i| !i.running && i.job.found().is_some())
    }

    /// **Keep**: take the better board, as one undo.
    pub(crate) fn keep_improved(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.check_improving();
        let Some(found) = self.routing.improving.as_ref().and_then(|i| i.job.found()) else {
            return;
        };
        let shortens = self
            .routing
            .improving
            .as_ref()
            .is_some_and(Improving::shortens);
        self.dismiss_improve();
        self.push_undo();
        self.drawing = Arc::new(found.onto(&self.drawing));
        self.after_history();
        self.routing.lay_note = Some(match shortens {
            true => shortened_note(&found),
            false => kept_note(&found),
        });
        cx.notify();
    }

    /// How it's going, where Route's stands, with [`Self::improve_buttons`].
    pub(crate) fn improve_progress(&self, cx: &mut Context<Self>) -> Option<Div> {
        let buttons = self.improve_buttons(cx)?;
        let improving = self.routing.improving.as_ref()?;
        let before = improving.job.found().map(|found| found.before);
        let going = Going {
            title: match (improving.running, improving.complete) {
                (true, _) => improving.doing(),
                (_, true) => "Done",
                _ => "Stopped",
            },
            stages: improving.stages(),
            course: improving.job.course(),
            open: match before {
                Some(before) => before.open,
                None => self.derived().connections.list.len(),
            },
            score: before.map(|before| before.cost().quality),
            running: improving.running,
        };
        Some(run_progress(going, buttons))
    }

    /// Its buttons; `None` when there's nothing
    /// being improved.
    pub(crate) fn improve_buttons(&self, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let improving = self.routing.improving.as_ref()?;
        let mut out: Vec<AnyElement> = Vec::new();
        if improving.running {
            let stop = action_button_at(cx, "improve-stop", 0, "Stop", false, |this, _cx| {
                this.stop_routing()
            })
            .tooltip(super::help::help_tip(
                "Stop",
                "Stop here, keeping the best board so far to look at. It ends by itself once nothing helps, often before its bars are full.",
            ));
            return Some(vec![stop.into_any_element()]);
        }
        if self.improve_ready() {
            out.push(
                action_button_at(cx, "improve-keep", 0, "Keep", true, |this, cx| {
                    this.keep_improved(cx)
                })
                .tooltip(super::help::help_tip(
                    "Keep (Return)",
                    "Take the board shown: its routes, and its swaps on the schematic, as one undo.",
                ))
                .into_any_element(),
            );
        }
        if !improving.complete {
            out.push(
                action_button_at(cx, "improve-resume", 0, "Resume", false, |this, cx| {
                    this.run_improve(cx)
                })
                .tooltip(super::help::help_tip(
                    "Carry on",
                    "Carry on from the best board so far.",
                ))
                .into_any_element(),
            );
        }
        out.push(
            action_button_at(cx, "improve-dismiss", 0, "\u{d7}", false, |this, _cx| {
                this.dismiss_improve()
            })
            .tooltip(super::help::help_tip(
                "Dismiss (Esc)",
                "Go back to the board as it was.",
            ))
            .into_any_element(),
        );
        Some(out)
    }

    /// What it has found, beside the board as it is.
    pub(crate) fn improve_section(&self) -> Option<Div> {
        let improving = self.routing.improving.as_ref()?;
        let shortens = improving.shortens();
        let Some(found) = improving.job.found() else {
            let text = if shortens {
                if improving.running {
                    "Looking for shorter ways. The board shows them as they're found."
                } else if improving.complete {
                    "No shorter ways found."
                } else {
                    "Stopped before it found a shorter way."
                }
            } else if improving.running {
                "Looking for a better board. The board shows it as it's found."
            } else if improving.complete {
                "No better board found."
            } else {
                "Stopped before it found a better board."
            };
            return Some(card().child(quiet(text.into())));
        };
        let mut out = card();
        if !found.better() {
            let text = if same_figures(&found) {
                ONLY_NEATER
            } else {
                NEATER
            };
            out = out.child(quiet(text.into()));
        }
        if found.better() || !same_figures(&found) {
            let then = match (shortens, found.better()) {
                (true, _) => "Shorter",
                (_, true) => "Improved",
                _ => "Neater",
            };
            out = out.child(line("", "Now".into(), then.into(), None));
            for (name, now, then, better) in figures(&found.before, &found.after) {
                out = out.child(line(name, now, then, better));
            }
        }
        if !found.swaps.is_empty() {
            out = out.child(quiet(swaps_text(&found)));
        }
        let hint = if improving.running {
            "The board shows this one. Still looking: Stop ends it with this one to keep."
        } else {
            "The board shows this one. Return keeps it, as one undo · Esc goes back"
        };
        Some(out.child(quiet(hint.into())))
    }
}

/// The figures side by side: the name, the board now, improved, and whether
/// that's better (`None` for the same). With more or fewer connections
/// routed or rules broken, the rest aren't judged: more routed is more track.
fn figures(
    now: &BoardScore,
    then: &BoardScore,
) -> Vec<(&'static str, String, String, Option<bool>)> {
    let row = |name, a: f64, b: f64, places: usize| {
        let (a, b) = (format!("{a:.places$}"), format!("{b:.places$}"));
        let better = (a != b).then(|| b.parse::<f64>().ok() < a.parse::<f64>().ok());
        (name, a, b, better)
    };
    let count = |name, a: usize, b: usize| row(name, a as f64, b as f64, 0);
    let mut out = vec![count("To route", now.open, then.open)];
    if now.broken + then.broken > 0 {
        out.push(count("Rules broken", now.broken, then.broken));
    }
    let quality = |score: &BoardScore| score.cost().quality;
    let mut rest = vec![
        row("Track, mm", now.length, then.length, 0),
        count("Vias", now.vias, then.vias),
        row("Score", quality(now), quality(then), 3),
    ];
    // Why more vias can score better: more pads go straight to their pour.
    if now.shared + then.shared > 0 {
        rest.insert(2, count("Sharing a via", now.shared, then.shared));
    }
    if (now.broken, now.open) != (then.broken, then.open) {
        rest.iter_mut().for_each(|row| row.3 = None);
    }
    out.append(&mut rest);
    out
}

/// A line of the figures, the improved one shaded when it differs.
fn line(name: &'static str, now: String, then: String, better: Option<bool>) -> Div {
    let cell = |text: String| div().w(px(COLUMN)).flex_none().text_right().child(text);
    let shade = better.map(|better| match better {
        true => palette::SUCCESS_BG,
        false => palette::WARNING_BG,
    });
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .text_xs()
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_color(rgb(palette::TEXT_QUIET))
                .child(name),
        )
        .child(cell(now))
        .child(
            cell(then)
                .px(px(3.0))
                .rounded(px(3.0))
                .when_some(shade, |d, bg| d.bg(rgb(bg))),
        )
}

/// Whether a board found has as much track, and as many vias and bends, as the
/// one it's from.
fn same_figures(found: &Improved) -> bool {
    let (now, then) = (&found.before, &found.after);
    (now.length - then.length).abs() < 0.05 && (now.vias, now.bends) == (then.vias, then.bends)
}

/// "Swaps: U1 6↔23, R3 1↔2".
fn swaps_text(found: &Improved) -> String {
    let short = |swap| swaps::short(&found.drawing, swap);
    let listed: Vec<String> = found.swaps.iter().take(SWAPS_LISTED).map(short).collect();
    let more = match found.swaps.len().saturating_sub(SWAPS_LISTED) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    format!("Swaps: {}{more}", listed.join(", "))
}

/// What Keep says Shorten Tracks did: "Shortened: 53.1 mm less track, 15
/// fewer vias." A line for what grew instead isn't left out.
fn shortened_note(found: &Improved) -> String {
    match changes(found) {
        Some(changes) => format!("Shortened: {changes}."),
        None => "Shortened.".into(),
    }
}

/// "53.1 mm less track, 15 fewer vias"; `None` with neither changed.
fn changes(found: &Improved) -> Option<String> {
    let (now, then) = (&found.before, &found.after);
    let mut parts = Vec::new();
    let mm = now.length - then.length;
    if mm.abs() >= 0.05 {
        let word = if mm > 0.0 { "less" } else { "more" };
        parts.push(format!("{:.1} mm {word} track", mm.abs()));
    }
    let mut count = |a: usize, b: usize, one: &str, many: &str| {
        let n = a.abs_diff(b);
        if n > 0 {
            let word = if a > b { "fewer" } else { "more" };
            parts.push(format!("{n} {word} {}", if n == 1 { one } else { many }));
        }
    };
    count(now.vias, then.vias, "via", "vias");
    count(now.bends, then.bends, "bend", "bends");
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// What's said when a change to the drawing drops a run: whether what it
/// `found` was better, or only neater, if it found any.
fn dropped_note(name: &str, found: Option<bool>) -> String {
    let which = match found {
        Some(true) => "better",
        Some(false) => "neater",
        None => return format!("The board changed, so {name} was dropped."),
    };
    format!("The board changed, so the {which} one {name} found was dropped.")
}

/// What Keep says it did: "Improved: 4 fewer to route, 2 swaps to review."
fn kept_note(found: &Improved) -> String {
    if !found.better() {
        return match changes(found) {
            Some(changes) => format!("Neater: {changes}."),
            None => "Neater: only the tracks' looks changed.".into(),
        };
    }
    let mut parts = Vec::new();
    match found.before.open.saturating_sub(found.after.open) {
        0 => {}
        n => parts.push(format!("{n} fewer to route")),
    }
    match found.swaps.len() {
        0 => {}
        1 => parts.push("1 swap to review".into()),
        n => parts.push(format!("{n} swaps to review")),
    }
    if parts.is_empty() {
        return "Improved.".into();
    }
    format!("Improved: {}.", parts.join(", "))
}
