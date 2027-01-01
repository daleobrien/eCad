//! A selected track's Electrical card: its resistance, impedance,
//! inductance, capacitance, delay and the current it carries, estimated in
//! [`ecad_core::track_electrical`], and at the foot what its impedance is
//! against. It's worked out once for each change, not each time it's drawn.

use super::cards::named_row;
use super::help::help_tip;
use super::rules_panel::quiet;
use super::*;
use ecad_core::track_electrical::{of_track, with_unit, Electrical, Line};
use ecad_core::{Board, Track};

/// The room for a row's name: wider than other cards', for "Capacitance".
const NAME_W: f32 = 78.0;

/// The last track worked out, and what from.
pub(crate) struct Worked {
    drawing: std::sync::Weak<Drawing>,
    fills: usize,
    track: Uuid,
    found: Option<Electrical>,
}

impl SheetView {
    /// What `track` is electrically, as the pours were last filled.
    fn electrical(&self, board: &Board, track: &Track) -> Option<Electrical> {
        let fills = self.fills_made();
        if let Some(last) = self.pcb.electrical().borrow().as_ref() {
            let same = last
                .drawing
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
            if same && last.fills == fills && last.track == track.id {
                return last.found.clone();
            }
        }
        let net = self.copper_net(track.id);
        let found = of_track(board, &self.made_track(track), net, &self.standing_fills());
        *self.pcb.electrical().borrow_mut() = Some(Worked {
            drawing: Arc::downgrade(&self.drawing),
            fills,
            track: track.id,
            found: found.clone(),
        });
        found
    }

    /// The Electrical card of `track`.
    pub(super) fn electrical_card(
        &self,
        board: &Board,
        track: &Track,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let found = self.electrical(board, track)?;
        let line = found.line.as_ref();
        let resistance = with_unit(found.resistance, "Ω");
        let folded = match line {
            Some(line) => format!("{resistance} · Z {}", with_unit(line.impedance, "Ω")),
            None => resistance.clone(),
        };
        let (card, open) =
            self.details_card("electrical-card", "Electrical", None, Some(folded), cx);
        if !open {
            return Some(card);
        }
        let inductance = match line {
            Some(_) => "Of the loop the track makes with the pours by it. An estimate.",
            None => "Of the track by itself, with no pour by it. An estimate.",
        };
        let card = card
            .child(fact(
                "Resistance",
                resistance,
                "End to end at 20 °C, for a steady current. Vias aren't counted.",
            ))
            .child(fact(
                "Carries",
                with_unit(found.amps, "A"),
                "The current that warms it by 10 °C (IPC-2221).",
            ))
            .children(line.map(|line| {
                fact(
                    "Impedance",
                    with_unit(line.impedance, "Ω"),
                    "Its characteristic impedance, averaged along it. An estimate: it takes \
                     the board to be FR-4 with the usual gaps between its layers.",
                )
            }))
            .child(fact(
                "Inductance",
                with_unit(found.inductance, "H"),
                inductance,
            ))
            .children(line.map(|line| {
                fact(
                    "Capacitance",
                    with_unit(line.capacitance, "F"),
                    "To the pours by it. An estimate.",
                )
            }))
            .children(line.map(|line| {
                fact(
                    "Delay",
                    with_unit(line.delay, "s"),
                    "How long a signal takes from one end to the other. An estimate.",
                )
            }));
        Some(card.child(quiet(line.map_or_else(
            || "No set impedance: too little pour by it.".to_string(),
            against,
        ))))
    }
}

/// A row that only says something: no box, so it isn't taken for a setting.
fn fact(name: &'static str, value: String, help: &'static str) -> Stateful<Div> {
    named_row(name, NAME_W, div().text_xs().child(value))
        .id(name)
        .tooltip(help_tip(name, help))
}

/// What `line`'s impedance is against: "Against pours on Top and Bottom".
fn against(line: &Line) -> String {
    let mut by: Vec<String> = line.planes.iter().map(|l| l.title()).collect();
    if line.beside {
        by.push("its own layer".into());
    }
    let last = by.pop().unwrap_or_default();
    let by = match by.is_empty() {
        true => last,
        false => format!("{} and {last}", by.join(", ")),
    };
    let covered = (line.covered * 100.0).round();
    match covered >= 95.0 {
        true => format!("Against pours on {by}."),
        false => format!("Against pours on {by}, by {covered}% of it."),
    }
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn the_foot_says_which_pours_count() {
        let mut line = Line {
            impedance: 50.0,
            capacitance: 1e-12,
            delay: 1e-10,
            covered: 1.0,
            planes: vec![CopperLayer::Bottom],
            beside: false,
        };
        assert_eq!(against(&line), "Against pours on Bottom.");
        line.planes = vec![CopperLayer::Top, CopperLayer::Inner(2)];
        line.beside = true;
        line.covered = 0.8;
        assert_eq!(
            against(&line),
            "Against pours on Top, Inner 2 and its own layer, by 80% of it."
        );
    }
}
