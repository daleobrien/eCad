//! Stitching and fencing vias for a picked pour, as suggestions
//! ([`ecad_core::pour::stitch`]): pick a spacing, Suggest shows where vias
//! would go as faint rings on the board, and Add puts them all in as one
//! undo.

use super::rules_panel::quiet;
use super::segmented::{action_button, chooser, Choice};
use super::*;
use ecad_core::pour::stitch::{suggest, Stitching};

/// The spacings offered, millimetres.
const PITCHES: [f64; 3] = [2.5, 5.0, 10.0];
/// The least via suggested, millimetres.
const VIA: f64 = 0.6;
const DRILL: f64 = 0.3;

impl SheetView {
    /// The stitching section of the picked pour `zone`'s details.
    pub(crate) fn stitch_section(&self, zone: Uuid, cx: &mut Context<Self>) -> Div {
        let pitch = chooser(
            cx,
            "stitch-pitch",
            PITCHES
                .into_iter()
                .map(|p| Choice::text(format!("{p} mm"), (p * 10.0) as i64))
                .collect(),
            (self.stitch_pitch * 10.0) as i64,
            |this, tenths, cx| {
                this.stitch_pitch = tenths as f64 / 10.0;
                this.stitch_preview = None;
                cx.notify();
            },
        );
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .mt(px(4.0))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child("Stitching vias"),
            )
            .child(pitch);
        let suggested = self
            .stitch_preview
            .as_ref()
            .filter(|(z, _)| *z == zone)
            .map(|(_, points)| points.len());
        match suggested {
            Some(0) => {
                section = section.child(quiet(
                    "Nowhere to put one: stitching needs a pour of the same net on \
                     another layer, with room for a via in both."
                        .into(),
                ));
            }
            Some(n) => {
                section = section
                    .child(quiet(format!(
                        "{n} suggested, shown as rings on the board."
                    )))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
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
                                    this.stitch_preview = None;
                                    cx.notify();
                                },
                            )),
                    );
            }
            None => {
                section = section.child(action_button(
                    cx,
                    "stitch-suggest",
                    "Suggest",
                    false,
                    move |this, cx| this.suggest_stitching(zone, cx),
                ));
            }
        }
        section
    }

    /// The via size suggestions use: the fab's least, if bigger than ours.
    pub(crate) fn stitch_via(&self) -> (f64, f64) {
        let limits = self
            .board_ref()
            .map(|board| board.limits())
            .unwrap_or_default();
        (VIA.max(limits.via_diameter), DRILL.max(limits.drill))
    }

    /// Work out where vias would stitch pour `zone`.
    fn suggest_stitching(&mut self, zone: Uuid, cx: &mut Context<Self>) {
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
        let plan = Stitching {
            pitch: self.stitch_pitch,
            diameter,
            inset: edge + diameter / 2.0 + 0.2,
        };
        let fills = self.pour_fills_shown();
        let mut points = suggest(&fills, zone, &outline, &taken, plan);
        if let Some(copper) = derived.copper.as_ref() {
            points.retain(|&at| !copper.bars_via(at, diameter / 2.0));
        }
        self.stitch_preview = Some((zone, points));
        cx.notify();
    }

    /// Put in the suggested vias, as one undo.
    fn add_stitching(&mut self, cx: &mut Context<Self>) {
        let Some((zone, points)) = self.stitch_preview.take() else {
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
        let (zone, points) = self.stitch_preview.as_ref()?;
        (self.picked_pour == Some(*zone)).then(|| (points.clone(), self.stitch_via().0))
    }
}
