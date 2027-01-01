//! Stitching and fencing vias for a picked pour, as suggestions
//! ([`ecad_core::pour::stitch`]): pick a spacing on the pour's card,
//! the Actions card's Suggest shows where vias would go as faint rings on
//! the board, and Add them puts them all in as one undo.

use super::cards::option_row;
use super::rules_panel::quiet;
use super::segmented::{action_button, chooser, Choice};
use super::*;
use ecad_core::pour::stitch::{self, suggest};
use ecad_core::Board;

/// The spacings offered, millimetres.
const PITCHES: [f64; 3] = [2.5, 5.0, 10.0];

/// Stitching vias suggested for a pour.
struct Suggested {
    zone: Uuid,
    points: Vec<Pt>,
    /// The fills they were worked out from ([`SheetView::fills_made`]): once
    /// the pours have refilled, the suggestion no longer holds.
    fills: usize,
}

/// The spacing stitching vias are suggested at, and the suggestion.
pub(crate) struct Stitching {
    /// Millimetres.
    pitch: f64,
    /// Not yet added.
    suggested: Option<Suggested>,
}

impl Stitching {
    pub(crate) fn new() -> Self {
        Self {
            pitch: 5.0,
            suggested: None,
        }
    }

    pub(super) fn pitch(&self) -> f64 {
        self.pitch
    }

    /// The spacing a drawing was saved with, if it says.
    pub(super) fn pitch_as_saved(&mut self, pitch: f64) {
        if pitch > 0.0 {
            self.pitch = pitch;
        }
    }
}

impl SheetView {
    /// The suggestion for pour `zone`, while it holds.
    fn suggested(&self, zone: Uuid) -> Option<&Suggested> {
        let fills = self.fills_made();
        let holds = |s: &&Suggested| s.zone == zone && s.fills == fills && !self.pours_updating();
        self.stitching.suggested.as_ref().filter(holds)
    }

    /// How far apart stitching vias are suggested, for the picked pour's
    /// card.
    pub(super) fn stitch_row(&self, cx: &mut Context<Self>) -> Div {
        let pitch = chooser(
            cx,
            "stitch-pitch",
            PITCHES
                .into_iter()
                .map(|p| {
                    Choice::text(p.to_string(), (p * 10.0) as i64)
                        .tip("How far apart stitching vias are suggested")
                })
                .collect(),
            (self.stitching.pitch * 10.0) as i64,
            |this, tenths, cx| {
                this.stitching.pitch = tenths as f64 / 10.0;
                this.stitching.suggested = None;
                cx.notify();
            },
        );
        option_row("Stitch every", pitch).child(quiet("mm".into()))
    }

    /// What was suggested for pour `zone`, if it's been asked: how many
    /// vias, with buttons to add them or not, or that there's no room.
    pub(super) fn stitch_suggested(&self, zone: Uuid, cx: &mut Context<Self>) -> Option<Div> {
        let points = &self.suggested(zone)?.points;
        if points.is_empty() {
            return Some(quiet(
                "Nowhere to put a via: stitching needs a pour of the same net on another \
                 layer, with room for one in both."
                    .into(),
            ));
        }
        let vias = match points.len() {
            1 => "1 via".to_string(),
            n => format!("{n} vias"),
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(quiet(vias).flex_1())
                .child(action_button(
                    cx,
                    "stitch-add",
                    "Add them",
                    true,
                    |this, cx| this.add_stitching(cx),
                ))
                .child(action_button(
                    cx,
                    "stitch-clear",
                    "Clear",
                    false,
                    |this, cx| {
                        this.stitching.suggested = None;
                        cx.notify();
                    },
                )),
        )
    }

    /// The via size suggestions and the Via tool use ([`Board::new_via`]).
    pub(crate) fn stitch_via(&self) -> (f64, f64) {
        self.board_ref()
            .map_or_else(|| Board::default().new_via(), Board::new_via)
    }

    /// Work out where vias would stitch pour `zone`.
    pub(super) fn suggest_stitching(&mut self, zone: Uuid, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        let Some(board) = self.board_ref() else {
            return;
        };
        let (diameter, _) = self.stitch_via();
        let edge = board.limits().edge;
        let outline = board.outline.clone();
        let derived = self.derived();
        let taken: Vec<Pt> = derived
            .copper
            .iter()
            .flat_map(|copper| {
                let pads = copper.pads.iter().map(|pad| pad.center);
                pads.chain(copper.vias.iter().map(|via| via.at))
            })
            .collect();
        let plan = stitch::Stitching {
            pitch: self.stitching.pitch,
            diameter,
            inset: edge + diameter / 2.0 + 0.2,
        };
        let fills = self.pour_fills_shown();
        let mut points = suggest(&fills, zone, &outline, &taken, plan);
        if let Some(copper) = derived.copper.as_ref() {
            let zones = self.board_ref().map(|board| &board.zones);
            let net = zones
                .and_then(|zones| zones.iter().position(|z| z.id == zone))
                .and_then(|z| copper.zone_nets.get(z).copied().flatten());
            points.retain(|&at| !copper.bars_via(net, at, diameter / 2.0));
        }
        self.stitching.suggested = Some(Suggested {
            zone,
            points,
            fills: self.fills_made(),
        });
        // What came of it is on the pour's card.
        self.open.pour = true;
        cx.notify();
    }

    /// Put in the suggested vias, as one undo.
    fn add_stitching(&mut self, cx: &mut Context<Self>) {
        let Some(Suggested { zone, points, .. }) = self.stitching.suggested.take() else {
            return;
        };
        if points.is_empty() {
            return;
        }
        let (diameter, drill) = self.stitch_via();
        self.push_undo();
        if let Some(board) = self.board_mut() {
            // On the pour's net: no pad reaches them, only the pour.
            let net = board
                .zones
                .iter()
                .find(|z| z.id == zone)
                .map(|z| z.net.clone());
            board
                .vias
                .extend(points.into_iter().map(|at| ecad_core::Via {
                    id: Uuid::new_v4(),
                    at,
                    diameter,
                    drill,
                    span: None,
                    net: net.clone(),
                }));
        }
        cx.notify();
    }

    /// The suggested vias to show, with their size, when the pour they're
    /// for is picked.
    pub(crate) fn stitch_shown(&self) -> Option<(Vec<Pt>, f64)> {
        let suggested = self.suggested(self.pcb.picked_pour()?)?;
        Some((suggested.points.clone(), self.stitch_via().0))
    }
}
