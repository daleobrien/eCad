//! Small boards' copper for tests: round pads and tracks, without footprints
//! or a schematic.

use uuid::Uuid;

use crate::board::{CopperLayer, PadShape, Track, Via};
use crate::board_copper::{layer_bit, BoardCopper, PadSite};
use crate::clearance::Router;
use crate::geometry::Pt;
use crate::model::Size;
use crate::rules::{FabLimits, NetLimits};

/// A round top-layer pad 1 mm across at (`x`, `y`) on net `net`, its
/// placement named by `reference`.
pub(crate) fn pad(reference: &str, x: f64, y: f64, net: usize) -> PadSite {
    PadSite {
        placement: Uuid::from_u128(reference.bytes().fold(0, |n, b| n * 256 + u128::from(b))),
        part: Uuid::nil(),
        index: 0,
        reference: reference.into(),
        number: 1,
        center: Pt::new(x, y),
        corners: None,
        polygon: Vec::new(),
        radius: 0.5,
        layers: layer_bit(CopperLayer::Top),
        net: Some(net),
        shape: PadShape::Circle,
        size: Size::new(1.0, 1.0),
        rotation: 0.0,
        drill: None,
        bottom: false,
        unplated: false,
        clearance: None,
        hole: Pt::new(x, y),
        slot: None,
        corner_radius: 0.0,
        mask_grow: None,
        paste_grow: None,
        cuts: Vec::new(),
    }
}

/// A bare hole `drill` across at (`x`, `y`) in a placement named by
/// `reference`: no copper, no net.
pub(crate) fn hole(reference: &str, x: f64, y: f64, drill: f64) -> PadSite {
    PadSite {
        number: 0,
        radius: drill / 2.0,
        layers: 0,
        net: None,
        size: Size::new(drill, drill),
        drill: Some(drill),
        unplated: true,
        ..pad(reference, x, y, 0)
    }
}

/// A 0.2 mm top-layer track through `points`.
pub(crate) fn track(points: &[(f64, f64)]) -> Track {
    Track::new(
        CopperLayer::Top,
        0.2,
        points.iter().map(|(x, y)| Pt::new(*x, *y)).collect(),
    )
}

/// Copper with `pads` (each its own group), `tracks` each joined to the
/// pad given (or a group of its own), and `vias`.
pub(crate) fn copper(
    pads: Vec<PadSite>,
    tracks: Vec<(Track, Option<usize>)>,
    vias: Vec<Via>,
) -> BoardCopper {
    let mut group: Vec<usize> = (0..pads.len()).collect();
    let base = pads.len();
    for (t, (_, joined)) in tracks.iter().enumerate() {
        group.push(joined.unwrap_or(base + t));
    }
    let base = group.len();
    for v in 0..vias.len() {
        group.push(base + v);
    }
    BoardCopper {
        pads,
        tracks: tracks.into_iter().map(|(t, _)| t).collect(),
        vias,
        via_nets: Vec::new(),
        zone_nets: Vec::new(),
        group,
        keepouts: Vec::new(),
        vias_in_pads: true,
    }
}

/// GND pads R1 (start) and R3 (far end), a +3V3 pad R2 between; a 0.2 mm
/// gap everywhere.
pub(crate) fn router(r2: (f64, f64)) -> Router {
    let c = copper(
        vec![
            pad("R1", 0.0, 0.0, 0),
            pad("R2", r2.0, r2.1, 1),
            pad("R3", 20.0, 0.0, 0),
        ],
        Vec::new(),
        Vec::new(),
    );
    let limits = NetLimits::uniform(0.2, FabLimits::default());
    Router::from_parts(c, limits, vec!["GND".into(), "+3V3".into()])
}
