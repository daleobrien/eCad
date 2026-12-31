//! Turning a footprint by hand to any angle: one selected on its own has a
//! handle below it on the board. Dragging the handle round turns the
//! footprint about its origin, as **R** does, in steps of [`STEP`] degrees
//! or, with Alt, [`FINE_STEP`]. One undo step, and the routes it carries
//! follow as they do when it's moved.

use super::board_multi::degrees;
use super::*;
use std::f64::consts::TAU;

/// The angles a drag stops at, in degrees, and with Alt held.
const STEP: f64 = 15.0;
const FINE_STEP: f64 = 1.0;
/// How far below the footprint's box the handle's middle is, in pixels.
const BELOW: f64 = 20.0;
/// How near the handle's middle a press takes it, in pixels.
const REACH: f64 = 10.0;

/// The rotation (radians) of a footprint at `from` when its handle was
/// pressed at `grab` and is dragged to `at`, both from the point it turns
/// about, stopping every `step` degrees. `None` if either is on that point.
fn turned(from: f64, grab: Pt, at: Pt, step: f64) -> Option<f64> {
    let (grab, at) = (grab.unit()?, at.unit()?);
    let to = from + at.y.atan2(at.x) - grab.y.atan2(grab.x);
    let stopped = (to.to_degrees() / step).round() * step;
    Some(stopped.rem_euclid(360.0).to_radians())
}

impl SheetView {
    /// The footprint the handle would turn: selected on its own, not
    /// locked, with no tool in the way.
    fn turnable(&self) -> Option<&ecad_core::BoardPlacement> {
        let busy = self.tool != Tool::Select
            || self.pan_mode
            || self.routing.sketch.is_some()
            || self.library_edit.is_some();
        let id = self.lone_placement().filter(|_| !busy)?;
        let board = self.board_ref()?;
        board.placements.iter().find(|p| p.id == id && !p.locked)
    }

    /// Where the handle rests: below the middle of the footprint's box.
    fn turn_handle_at_rest(&self) -> Option<Pt> {
        let placement = self.turnable()?;
        let area = match self.footprint_cache.get(&placement.footprint) {
            Some(Some(footprint)) => footprint.placed_bounds(placement),
            _ => placement.world_rect(Footprint::MISSING),
        };
        Some(Pt::new(area.center().x, area.y - self.board_reach(BELOW)))
    }

    /// Whether sheet point `sheet` is on the handle.
    pub(crate) fn on_turn_handle(&self, sheet: Pt) -> bool {
        let at = self.board_point(sheet).zip(self.turn_handle_at_rest());
        at.is_some_and(|(bp, handle)| handle.distance(bp) <= self.board_reach(REACH))
    }

    /// The handle as it's drawn: at rest, or being dragged.
    pub(super) fn turn_handle(&self) -> Option<crate::render::TurnHandle> {
        if let BoardDrag::Turn { id, at, .. } = self.pcb.drag {
            let placements = &self.board_ref()?.placements;
            let placement = placements.iter().find(|p| p.id == id)?;
            return Some(crate::render::TurnHandle {
                at,
                turning: Some((
                    placement.offset,
                    format!("{}°", degrees(placement.rotation)),
                )),
            });
        }
        if !matches!(self.pcb.drag, BoardDrag::Idle) {
            return None;
        }
        let at = self.turn_handle_at_rest()?;
        Some(crate::render::TurnHandle { at, turning: None })
    }

    /// A press at `bp`: on the handle, get ready to turn. Whether it was.
    pub(crate) fn press_turn_handle(&mut self, bp: Pt) -> bool {
        let reach = self.board_reach(REACH);
        let handle = self.turn_handle_at_rest();
        if handle.is_none_or(|handle| handle.distance(bp) > reach) {
            return false;
        }
        let Some(placement) = self.turnable() else {
            return false;
        };
        self.pcb.drag = BoardDrag::Turn {
            id: placement.id,
            grab: bp,
            from: placement.rotation,
            at: bp,
            recorded: false,
        };
        true
    }

    /// Carry a turn on to `bp`, in fine steps or not. Whether one is going.
    pub(crate) fn drag_turn(&mut self, bp: Pt, fine: bool) -> bool {
        let BoardDrag::Turn {
            id,
            grab,
            from,
            mut recorded,
            ..
        } = self.pcb.drag
        else {
            return false;
        };
        let placements = self.board_ref().map(|board| &board.placements);
        let Some((about, now)) = placements
            .and_then(|all| all.iter().find(|p| p.id == id))
            .map(|p| (p.offset, p.rotation))
        else {
            return false;
        };
        let step = if fine { FINE_STEP } else { STEP };
        // Not off its mark until the pointer has really moved, so a click
        // doesn't straighten a footprint between two stops.
        let moved = recorded || grab.distance(bp) >= self.board_reach(4.0);
        let to = turned(from, grab - about, bp - about, step).filter(|_| moved);
        if let Some(to) = to.filter(|to| {
            let apart = (to - now).rem_euclid(TAU);
            apart.min(TAU - apart) > 1e-9
        }) {
            if !recorded {
                // What the turn changes shows against how it was.
                let before = self.routability();
                self.push_undo();
                self.routing.routability_before = Some(before);
                recorded = true;
            }
            let placements = self.board_mut().map(|board| &mut board.placements);
            if let Some(p) = placements.and_then(|all| all.iter_mut().find(|p| p.id == id)) {
                p.rotation = to;
            }
        }
        self.pcb.drag = BoardDrag::Turn {
            id,
            grab,
            from,
            at: bp,
            recorded,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{turned, Pt, FINE_STEP, STEP};

    /// The point `degrees` round from the right.
    fn round(degrees: f64) -> Pt {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Pt::new(7.0 * cos, 7.0 * sin)
    }

    fn turn(from: f64, grab: f64, at: f64, step: f64) -> f64 {
        let to = turned(from.to_radians(), round(grab), round(at), step);
        (to.unwrap().to_degrees() * 1e6).round() / 1e6
    }

    #[test]
    fn a_turn_goes_by_the_pointers_and_stops_at_steps() {
        assert_eq!(turn(0.0, -90.0, -52.0, STEP), 45.0);
        assert_eq!(turn(0.0, -90.0, -52.0, FINE_STEP), 38.0);
        // Clockwise, and across where the angle wraps.
        assert_eq!(turn(0.0, -90.0, -120.0, STEP), 330.0);
        assert_eq!(turn(90.0, 170.0, -160.0, STEP), 120.0);
        // From between two stops, onto one.
        assert_eq!(turn(22.0, -90.0, -80.0, STEP), 30.0);
    }

    #[test]
    fn on_the_middle_theres_no_angle() {
        assert_eq!(turned(0.0, round(0.0), Pt::ORIGIN, STEP), None);
        assert_eq!(turned(0.0, Pt::ORIGIN, round(0.0), STEP), None);
    }
}
