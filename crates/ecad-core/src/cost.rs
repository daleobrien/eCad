//! Cost and lead-time hints (P9): what the board as it stands is likely to
//! cost to make, and how long, next to what adding (or dropping) layers
//! would mean, so the trade-off is in view while routing.
//!
//! These are a rough guide, not a quote: cost is relative to a basic board
//! (two layers, up to 100 × 100 mm, ordinary drills and tracks, 35 µm
//! copper), ×1.0; days are the fab's making time, not shipping. The
//! factors (the constants below) follow the shape of the usual
//! prototype-fab price lists: layers dominate, then size past the basic
//! panel, then fine features, blind or buried vias and thick copper.

use crate::board::Board;
use crate::BoardCopper;

/// The plated holes of the board's pads, millimetres: the drills
/// [`Features::of`] takes.
pub fn plated_drills(copper: &BoardCopper) -> Vec<f64> {
    copper
        .pads
        .iter()
        .filter(|p| !p.unplated)
        .filter_map(|p| p.drill)
        .collect()
}

/// Area included in the basic price, square millimetres (100 × 100).
const BASIC_AREA: f64 = 10_000.0;
/// Drills under this are fine (extra cost); under `TINY_DRILL`, very fine.
const FINE_DRILL: f64 = 0.3;
const TINY_DRILL: f64 = 0.2;
/// Tracks under this (5 mil) are fine.
const FINE_TRACK: f64 = 0.127;

/// What sets a board's price and making time.
#[derive(Clone, Debug, PartialEq)]
pub struct Features {
    pub layers: u32,
    /// Its outline's bounds, millimetres.
    pub width: f64,
    pub height: f64,
    /// The smallest plated hole (vias and through-hole pads).
    pub smallest_drill: Option<f64>,
    /// The narrowest track.
    pub finest_track: Option<f64>,
    /// Whether it has blind or buried vias.
    pub blind: bool,
    pub ounces: f64,
}

impl Features {
    /// The board's, with `drills` the plated holes its pads have.
    pub fn of(board: &Board, drills: impl IntoIterator<Item = f64>) -> Features {
        let bounds = board.outline_bounds();
        let least = |a: Option<f64>, b: f64| Some(a.map_or(b, |a| a.min(b)));
        let mut smallest_drill = None;
        for d in board.vias.iter().map(|v| v.drill).chain(drills) {
            if d > 0.0 {
                smallest_drill = least(smallest_drill, d);
            }
        }
        let mut finest_track = None;
        for t in &board.tracks {
            if t.width > 0.0 {
                finest_track = least(finest_track, t.width);
            }
        }
        Features {
            layers: board.layer_count.max(1),
            width: bounds.w,
            height: bounds.h,
            smallest_drill,
            finest_track,
            blind: board.vias.iter().any(|v| v.span.is_some()),
            ounces: board.copper_ounces(),
        }
    }

    /// The same board with `layers` layers.
    pub fn with_layers(&self, layers: u32) -> Features {
        Features {
            layers,
            ..self.clone()
        }
    }
}

/// A board's likely cost and making time.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    /// Relative to a basic board (×1.0).
    pub cost: f64,
    /// Working days to make it, least and most.
    pub days: (u32, u32),
    /// What raises it, in words ("4 layers ×2.5", "0.2 mm drills ×1.2").
    pub reasons: Vec<String>,
}

impl Estimate {
    /// "×2.5 · 3–4 days".
    pub fn summary(&self) -> String {
        format!("×{:.1} · {}", self.cost, days(self.days))
    }
}

fn days((a, b): (u32, u32)) -> String {
    if a == b {
        format!("{a} days")
    } else {
        format!("{a}–{b} days")
    }
}

/// The cost factor and days for `layers` layers.
fn by_layers(layers: u32) -> (f64, (u32, u32)) {
    match layers {
        0 | 1 => (0.9, (2, 3)),
        2 => (1.0, (2, 3)),
        3 | 4 => (2.5, (3, 4)),
        5 | 6 => (4.5, (4, 6)),
        7 | 8 => (7.0, (6, 9)),
        n => (7.0 + 1.5 * f64::from(n - 8) / 2.0, (8, 12)),
    }
}

/// What `features` likely costs and takes.
pub fn estimate(features: &Features) -> Estimate {
    let mut reasons = Vec::new();
    let (layer_cost, (mut lo, mut hi)) = by_layers(features.layers);
    let mut cost = layer_cost;
    if features.layers != 2 {
        reasons.push(format!("{} layers ×{layer_cost:.1}", features.layers));
    }
    let area = features.width * features.height;
    if area > BASIC_AREA {
        let f = area / BASIC_AREA;
        cost *= f;
        reasons.push(format!(
            "{:.0} × {:.0} mm ×{f:.1}",
            features.width, features.height
        ));
    }
    if let Some(d) = features.smallest_drill {
        let f = if d < TINY_DRILL {
            lo += 1;
            hi += 1;
            1.5
        } else if d < FINE_DRILL {
            1.2
        } else {
            1.0
        };
        if f > 1.0 {
            cost *= f;
            reasons.push(format!("{d:.2} mm drills ×{f:.1}"));
        }
    }
    if features.finest_track.is_some_and(|t| t < FINE_TRACK) {
        cost *= 1.15;
        reasons.push(format!(
            "{:.2} mm tracks ×1.15",
            features.finest_track.unwrap_or(0.0)
        ));
    }
    if features.blind {
        cost *= 2.0;
        lo += 2;
        hi += 3;
        reasons.push("blind or buried vias ×2.0".into());
    }
    if features.ounces > 1.0 {
        cost *= 1.4;
        lo += 1;
        hi += 1;
        reasons.push(format!(
            "{} µm copper ×1.4",
            crate::rules::copper_microns(features.ounces)
        ));
    }
    Estimate {
        cost,
        days: (lo, hi),
        reasons,
    }
}

/// The board's estimate, and what two layers more, or fewer, would be.
#[derive(Clone, Debug, PartialEq)]
pub struct Hints {
    pub now: Estimate,
    pub layers: u32,
    /// Two layers more (from one layer, two in all), and what that would be.
    pub more: (u32, Estimate),
    /// Two layers fewer, from four or more.
    pub fewer: Option<(u32, Estimate)>,
}

impl Hints {
    pub fn new(features: &Features) -> Hints {
        let layers = features.layers;
        let up = if layers < 2 { 2 } else { layers + 2 };
        Hints {
            now: estimate(features),
            layers,
            more: (up, estimate(&features.with_layers(up))),
            fewer: (layers >= 4).then(|| {
                let down = layers - 2;
                (down, estimate(&features.with_layers(down)))
            }),
        }
    }

    /// "Going to 4 layers: ×2.5 the cost (2.5 times now), 3–4 days".
    pub fn more_text(&self) -> String {
        let (n, e) = &self.more;
        format!(
            "{n} layers: {} ({:.1} times now)",
            e.summary(),
            e.cost / self.now.cost
        )
    }

    /// "2 layers, if it still routes: ×1.0 · 2–3 days".
    pub fn fewer_text(&self) -> Option<String> {
        let (n, e) = self.fewer.as_ref()?;
        Some(format!("{n} layers, if it still routes: {}", e.summary()))
    }
}
