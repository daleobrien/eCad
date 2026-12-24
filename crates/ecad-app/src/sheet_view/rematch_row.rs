//! **Re-route to match**, in the Route activity's Actions: once an option
//! has changed, a button that lays again the routes laid before it that
//! don't go by it (a via in a pad with vias kept out, a piece at another
//! angle), or that it may now make shorter
//! ([`ecad_core::suggest::Rematch`]). It's there only while there are some.
//! What a loosened option might shorten is offered once each time it's
//! loosened, as most such routes are as short as they get. While Improve or
//! Route's list is up it's dimmed and does nothing, rather than gone, so what's
//! below stays where it is.

use std::rc::Rc;

use super::route_actions::{action_icon, Look};
use super::trim_copper::counted;
use super::*;
use ecad_core::suggest::{Loosened, Rematch, Rematched};

/// The routes found to lay again, for the options loosened.
pub(crate) type Found = (Loosened, Rc<Rematch>);

impl SheetView {
    /// The routes to lay again to match the options, worked out once per
    /// change to the drawing.
    pub(crate) fn rematch(&self) -> Rc<Rematch> {
        let derived = self.derived();
        if let Some((loosened, found)) = derived.rematch.borrow().as_ref() {
            if *loosened == self.loosened {
                return found.clone();
            }
        }
        let found = Rc::new(match derived.copper.as_ref() {
            Some(copper) => Rematch::of(&self.drawing, &derived.netlist, copper, self.loosened),
            None => Rematch::default(),
        });
        *derived.rematch.borrow_mut() = Some((self.loosened, found.clone()));
        found
    }

    /// The button, or nothing when every route matches.
    pub(crate) fn rematch_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let waits = self.rematch_waits();
        let found = self.rematch();
        let count = found.against() + found.shorter();
        if count == 0 {
            return None;
        }
        let help = if waits {
            "Finish with what Route or Improve found first: keep it, or put it away."
        } else {
            "Lay again the routes that don't go by the options above, or that they could now make shorter. Tracks drawn by hand stay."
        };
        let title = format!("Re-route {count} to match");
        let button = action_icon(
            "reroute-to-match",
            Icon::Rematch,
            Look::Count(count),
            (title, help),
            cx,
            move |this, cx| {
                if !waits {
                    this.reroute_to_match(cx);
                }
            },
        );
        Some(button.when(waits, |d| d.opacity(0.45)).into_any_element())
    }

    /// Improve and Route's list are about the board as it was, so
    /// re-routing waits for them.
    fn rematch_waits(&self) -> bool {
        self.improving.is_some() || self.candidates.is_some()
    }

    /// How many vias stay in pads whatever the button does, if any.
    pub(crate) fn rematch_held(&self) -> Option<String> {
        let held = self.rematch().held;
        (held > 0 && !self.rematch_waits()).then(|| {
            format!(
                "{} in pads stay: joined by hand-drawn tracks, or on a net with a pair or length to keep.",
                counted(held, "via")
            )
        })
    }

    /// Lay those routes again with the engine chosen, away from the
    /// screen, as one undo.
    pub(crate) fn reroute_to_match(&mut self, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let found = (*self.rematch()).clone();
        if found.steps() == 0 {
            self.lay_note = Some("Every route already matches the options.".into());
            cx.notify();
            return;
        }
        let drawing = (*self.drawing).clone();
        let footprints = self.derived().footprints.clone();
        let engine = self.route_engine();
        self.lay_note = None;
        self.run_routing(
            "Re-routing",
            found.steps(),
            move |progress| {
                found.run(&drawing, &footprints, Some(engine), &mut |first| {
                    if first {
                        progress.step();
                    }
                    !progress.stopped()
                })
            },
            |view, done, current, cx| {
                view.lay_note = Some(match (done, current) {
                    (_, false) => "The board changed while re-routing, so nothing changed.".into(),
                    (None, true) => "Stopped, so nothing changed.".into(),
                    (Some(done), true) => view.keep_rematched(done),
                });
                cx.notify();
            },
            cx,
        );
    }

    /// Put `done`'s board in the drawing's place, as one undo, and say what
    /// was laid again. Nothing is trimmed: whole routes were taken up, so
    /// none leaves a dead end.
    fn keep_rematched(&mut self, done: Rematched) -> String {
        self.loosened = Loosened::default();
        let mut note = Vec::new();
        if done.relaid > 0 {
            self.push_undo();
            self.replace_board_copper(done.drawing);
            note.push(format!("Re-routed {}.", counted(done.relaid, "route")));
        }
        if done.stuck > 0 {
            let why = done.why.map(|why| format!(" ({why})")).unwrap_or_default();
            note.push(format!(
                "{} had no other way and stayed{why}.",
                counted(done.stuck, "route")
            ));
        } else if done.relaid == 0 {
            note.push("No route would be shorter, so nothing changed.".into());
        }
        note.join(" ")
    }
}
