//! Improve in the Connections card. **Improve** swaps pins and lays routes
//! again on a copy of the whole board, on a background thread
//! ([`ecad_core::suggest::job::improve`]), keeping what makes it score
//! better ([`ecad_core::suggest::improve()`]). The card sets the best board
//! so far beside the one on the screen: connections open, rules broken,
//! millimetres, vias and score, and the swaps it made. The canvas shows that
//! board as it gets better ([`better`]). Nothing changes until **Keep** (or
//! Return), which takes it as one undo.
//!
//! **Quick** or **Thorough** ([`Effort`], kept by [`crate::improve_effort`])
//! says how hard it tries: Thorough routes the board afresh too and breeds
//! the boards it has, and the card says which it's at.
//!
//! **Shorten Tracks** (the Edit menu) runs in the same card: only laying
//! routes again, the selected tracks' or all of them, to save length, vias
//! and bends ([`ecad_core::suggest::Shorten`]).
//!
//! Its buttons stand where Route's do: running, the button fills up and ■
//! stops it; stopped, ▶ **Resume** carries on from the best board; stopped
//! or done with a better board, **Keep**; and × (or Esc) puts it away.
//! Changing the drawing drops it, and a note says so, but for what saving
//! changes ([`Asked::still`]), since a run can outlast an autosave. So the
//! card's own buttons that change the board (Swaps, Nudges, Fix faulty,
//! Sketch, Paint layer), and the ticks in Swaps to review, are hidden until
//! it's kept or put away.

pub(crate) mod better;
#[cfg(test)]
mod tests;

use super::candidates_card::route_button;
use super::cards::card;
use super::engine_row::NAME_W;
use super::rules_panel::quiet;
use super::segmented::{action_button_at, choice_icon, chooser, Choice};
use super::*;
use ecad_core::suggest::job::improve::{Asked, ImproveJob};
use ecad_core::suggest::job::{engine_order, percent};
use ecad_core::suggest::{
    improve_steps, shorten_steps, BoardScore, Doing, Effort, Improved, Shorten,
};
use ecad_core::swaps;

/// Swaps listed before "and 3 more".
const SWAPS_LISTED: usize = 6;

/// Widths of the figures' columns: the board now, and improved.
const COLUMN: f32 = 62.0;

/// A board being improved, or improved and not yet kept.
pub(crate) struct Improving {
    job: ImproveJob,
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

    /// What a thorough run is at, in words.
    fn doing(&self) -> Option<String> {
        let text = match self.job.doing()? {
            Doing::Improving => "1 of 3: swapping pins and laying routes again.",
            Doing::Routing => "2 of 3: routing it all afresh, every way.",
            Doing::Breeding => "3 of 3: combining the best of the boards found.",
        };
        Some(text.into())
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

    /// **Improve**: improve the whole board, away from the screen.
    pub(crate) fn start_improve(&mut self, cx: &mut Context<Self>) {
        self.start_improving(None, cx);
    }

    /// The **Improve** button, and beside it how hard it tries. The button
    /// takes the room of an option's name, so the icons line up with those
    /// in the Options card.
    pub(crate) fn improve_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::shown(choice_icon(Icon::EffortQuick), Effort::Quick)
                .tip("Quick: change the board a move at a time, until nothing helps"),
            Choice::shown(choice_icon(Icon::EffortThorough), Effort::Thorough).tip(
                "Thorough: then route it afresh every way, and combine the best of the boards. Usually routes more, and takes several times the work",
            ),
        ];
        let current = self.improve_effort;
        let pick = chooser(
            cx,
            "improve-effort",
            choices,
            current,
            |this, effort, cx| this.choose_improve_effort(effort, cx),
        );
        let button = action_button_at(cx, "improve", 0, "Improve", false, |this, cx| {
            this.start_improve(cx)
        })
        .min_w(px(NAME_W))
        .tooltip(super::help::help_tip(
            "Improve",
            "Route what's open, then swap pins and lay routes again, over and over, keeping what makes the whole board better: Quick or Thorough, as chosen beside it. Tracks drawn by hand stay. Nothing changes until you keep it.",
        ));
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(button)
            .child(pick)
    }

    /// Improve as hard as `effort` from the next run on, and remember it.
    fn choose_improve_effort(&mut self, effort: Effort, cx: &mut Context<Self>) {
        self.improve_effort = effort;
        crate::improve_effort::remember(effort);
        cx.notify();
    }

    /// Quick to Thorough or back (Cmd-K).
    pub(crate) fn toggle_improve_effort(&mut self, cx: &mut Context<Self>) {
        let effort = match self.improve_effort {
            Effort::Quick => Effort::Thorough,
            Effort::Thorough => Effort::Quick,
        };
        self.choose_improve_effort(effort, cx);
    }

    /// **Shorten Tracks**: lay the selected tracks' routes again (with no
    /// track or via selected, every route) where that's shorter, away from
    /// the screen, in the Connections card.
    pub(crate) fn start_shorten(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board_ref() else {
            return;
        };
        let tracks = board.tracks.iter().map(|t| t.id);
        let picked: HashSet<Uuid> = tracks
            .chain(board.vias.iter().map(|v| v.id))
            .filter(|id| self.board_selection.contains(id))
            .collect();
        let only = (!picked.is_empty()).then_some(picked);
        self.show_activity(Activity::Route, cx);
        self.start_improving(Some(Shorten { only }), cx);
    }

    fn start_improving(&mut self, shorten: Option<Shorten>, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.settle_now();
        self.ensure_board_footprints();
        self.stop_routing();
        self.improving = None;
        let footprints = self.derived().footprints.clone();
        let engines = engine_order(self.route_engine());
        let (steps, none) = match &shorten {
            None => (
                self.improve_effort
                    .steps(improve_steps(&self.drawing, &footprints, &engines)),
                "Nothing to improve.",
            ),
            Some(shorten) => (
                shorten_steps(&self.drawing, shorten, &engines),
                "Nothing to shorten: it lays again only what the router laid from pad to pad, not tracks drawn or changed by hand.",
            ),
        };
        if steps == 0 {
            self.lay_note = Some(none.into());
            cx.notify();
            return;
        }
        self.dismiss_candidates();
        self.lay_note = None;
        self.improving = Some(Improving {
            job: ImproveJob::new(Asked {
                drawing: self.drawing.clone(),
                footprints,
                engines,
                effort: self.improve_effort,
                steps,
                shorten,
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
        let Some(mut improving) = self.improving.take() else {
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
                } else {
                    "Improving"
                },
                improving.job.status().total,
                true,
                move |_| run.go(),
                |view, (), _current, cx| view.improve_done(cx),
                cx,
            );
        }
        self.improving = Some(improving);
        cx.notify();
    }

    fn improve_done(&mut self, cx: &mut Context<Self>) {
        if let Some(improving) = self.improving.as_mut() {
            improving.running = false;
            improving.complete = true;
        }
        cx.notify();
    }

    /// Stop it where it is, keeping the best board so far.
    pub(crate) fn improve_stopped(&mut self) {
        if let Some(improving) = self.improving.as_mut() {
            improving.job.stop();
            improving.running = false;
        }
    }

    /// Put it away, stopping it.
    pub(crate) fn dismiss_improve(&mut self) {
        if self.improving.as_ref().is_some_and(|i| i.running) {
            self.stop_routing();
        }
        self.improving = None;
    }

    /// Put it away once the drawing isn't the one it's for, saying so after
    /// whatever the change itself said. Called as the window is drawn, and
    /// before its board is kept.
    pub(crate) fn check_improving(&mut self) {
        let Some(improving) = self.improving.as_mut() else {
            return;
        };
        if Arc::ptr_eq(&improving.fits, &self.drawing) {
            return;
        }
        if improving.job.asked().still(&self.drawing) {
            improving.fits = self.drawing.clone();
            return;
        }
        let dropped = dropped_note(improving.shortens(), improving.job.found().is_some());
        self.dismiss_improve();
        self.lay_note = Some(match self.lay_note.take() {
            Some(said) => format!("{said} {dropped}"),
            None => dropped,
        });
    }

    /// Whether Return would keep a better board.
    pub(crate) fn improve_ready(&self) -> bool {
        self.improving
            .as_ref()
            .is_some_and(|i| !i.running && i.job.found().is_some())
    }

    /// **Keep**: take the better board, as one undo.
    pub(crate) fn keep_improved(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.check_improving();
        let Some(found) = self.improving.as_ref().and_then(|i| i.job.found()) else {
            return;
        };
        let shortens = self.improving.as_ref().is_some_and(Improving::shortens);
        self.dismiss_improve();
        self.push_undo();
        self.drawing = Arc::new(found.onto(&self.drawing));
        self.after_history();
        self.lay_note = Some(match shortens {
            true => shortened_note(&found),
            false => kept_note(&found),
        });
        cx.notify();
    }

    /// Its buttons, where Route's stand; `None` when there's nothing
    /// being improved.
    pub(crate) fn improve_buttons(&self, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let improving = self.improving.as_ref()?;
        let status = improving.job.status();
        let percent = percent(status.done, status.total);
        let part = status.done as f32 / status.total.max(1) as f32;
        let mut out: Vec<AnyElement> = Vec::new();
        if improving.running {
            let stop = route_button(
                cx,
                "improve-stop",
                Icon::Stop,
                match improving.shortens() {
                    true => format!("Shortening {percent}%"),
                    false => format!("Improving {percent}%"),
                },
                Some((part, true)),
                (
                    "Stop",
                    "Stop here, keeping the best board so far to look at. It can end well before 100%, once nothing helps.",
                ),
                |this, _cx| this.stop_routing(),
            );
            return Some(vec![stop.into_any_element()]);
        }
        if self.improve_ready() {
            out.push(
                action_button_at(cx, "improve-keep", 0, "Keep", true, |this, cx| {
                    this.keep_improved(cx)
                })
                .tooltip(super::help::help_tip(
                    "Keep (Return)",
                    "Take the better board: its routes, and its swaps on the schematic, as one undo.",
                ))
                .into_any_element(),
            );
        }
        if !improving.complete {
            out.push(
                route_button(
                    cx,
                    "improve-resume",
                    Icon::Play,
                    // No percent: stopping goes back to the last board
                    // kept, which would look like work lost.
                    "Resume".into(),
                    None,
                    ("Carry on", "Carry on from the best board so far."),
                    |this, cx| this.run_improve(cx),
                )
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
        let improving = self.improving.as_ref()?;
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
            let doing = improving.running.then(|| improving.doing()).flatten();
            return Some(card().child(quiet(text.into())).children(doing.map(quiet)));
        };
        let then = if shortens { "Shorter" } else { "Improved" };
        let mut out = card().child(line("", "Now".into(), then.into(), None));
        for (name, now, then, better) in figures(&found.before, &found.after) {
            out = out.child(line(name, now, then, better));
        }
        if !found.swaps.is_empty() {
            out = out.child(quiet(swaps_text(&found)));
        }
        let hint = if improving.running {
            "The board shows this one. Still looking: ■ stops it with this one to keep."
        } else {
            "The board shows this one. Return keeps it, as one undo · Esc goes back"
        };
        let doing = improving.running.then(|| improving.doing()).flatten();
        Some(out.children(doing.map(quiet)).child(quiet(hint.into())))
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
    if parts.is_empty() {
        return "Shortened.".into();
    }
    format!("Shortened: {}.", parts.join(", "))
}

/// What's said when a change to the drawing drops a run, with a better board
/// `found` or not.
fn dropped_note(shortens: bool, found: bool) -> String {
    let name = if shortens {
        "Shorten Tracks"
    } else {
        "Improve"
    };
    if found {
        format!("The board changed, so the better one {name} found was dropped.")
    } else {
        format!("The board changed, so {name} was dropped.")
    }
}

/// What Keep says it did: "Improved: 4 fewer to route, 2 swaps to review."
fn kept_note(found: &Improved) -> String {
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
