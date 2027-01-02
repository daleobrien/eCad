//! Design Check's rule for parts weakly joined to a pour: one thermal spoke is
//! all that joins a part to a supply net, with no track or via to help. It
//! carries all the part's current there, and if it's etched away the part has
//! no supply or no ground. A warning. A chip with several pins on the net may
//! have one spoke each: between them they're enough.
//!
//! Spokes are counted in the pour as it's filled, where they cross the gap
//! round the pad, so those another net's copper cut off aren't.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::board::Board;
use crate::board_copper::{BoardCopper, PadSite, Problem};
use crate::checks::Rule;
use crate::fast_hash::FastMap;
use crate::geometry::Pt;
use crate::pour::Fill;
use crate::rules::NetLimits;

/// How finely the gap round a pad is looked along, millimetres: under half
/// the narrowest neck a fab can make.
const STEP: f64 = 0.03;

/// How tall the bands of a [`Rows`] are, millimetres.
const BAND: f64 = 0.25;

/// A fill's edges by the bands of the board they cross, to tell quickly what's
/// in it: a big pour has thousands, and few are level with any one point.
struct Rows<'a> {
    fill: &'a Fill,
    from: f64,
    bands: Vec<Vec<(Pt, Pt)>>,
}

impl<'a> Rows<'a> {
    fn new(fill: &'a Fill) -> Self {
        let points = || fill.shapes.iter().flatten().flatten().map(|p| p.y);
        let from = points().fold(f64::MAX, f64::min);
        let to = points().fold(f64::MIN, f64::max);
        let count = if to >= from {
            ((to - from) / BAND) as usize + 1
        } else {
            0
        };
        let mut bands = vec![Vec::new(); count];
        for contour in fill.shapes.iter().flatten() {
            for i in 0..contour.len() {
                let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
                let band = |y: f64| ((y - from) / BAND) as usize;
                for edges in &mut bands[band(a.y.min(b.y))..=band(a.y.max(b.y))] {
                    edges.push((a, b));
                }
            }
        }
        Self { fill, from, bands }
    }

    /// Whether the fill covers `p`: in one of its pieces and none of its holes,
    /// as its pieces are apart.
    fn covers(&self, p: Pt) -> bool {
        if p.y < self.from {
            return false;
        }
        let Some(edges) = self.bands.get(((p.y - self.from) / BAND) as usize) else {
            return false;
        };
        let crossed = edges.iter().filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
        });
        crossed.count() % 2 == 1
    }
}

/// The parts that hang on one spoke of `fills` from a net `supply` names.
pub(crate) fn problems(
    board: &Board,
    copper: &BoardCopper,
    limits: &NetLimits,
    fills: &[Fill],
    supply: impl Fn(usize) -> Option<String>,
) -> Vec<Problem> {
    let mut parts: BTreeMap<(Uuid, usize), Vec<&PadSite>> = BTreeMap::new();
    for pad in copper.pads.iter().filter(|pad| !pad.unplated) {
        if let Some(net) = pad.net {
            parts.entry((pad.placement, net)).or_default().push(pad);
        }
    }
    let nets = copper.net_of_group();
    let mut rows: BTreeMap<usize, Vec<Rows>> = BTreeMap::new();
    for fill in fills {
        if let Some(net) = fill.net.filter(|net| supply(*net).is_some()) {
            rows.entry(net).or_default().push(Rows::new(fill));
        }
    }
    let mut out = Vec::new();
    for ((placement, net), pads) in parts {
        let (Some(rows), Some(name)) = (rows.get(&net), supply(net)) else {
            continue;
        };
        let mut only: Option<(&PadSite, f64)> = None;
        let mut enough = false;
        for pad in &pads {
            for fill in rows.iter().filter(|r| pad.has_layer(r.fill.layer)) {
                let zone = board.zones.iter().find(|z| z.id == fill.fill.zone);
                let own = zone.and_then(|z| z.gap).unwrap_or(0.0);
                match spokes(pad, fill, limits.gap(Some(net)).max(own) / 2.0) {
                    Some(widths) => {
                        for width in widths {
                            enough |= only.replace((pad, width)).is_some();
                        }
                    }
                    None => enough = true,
                }
                if enough {
                    break;
                }
            }
            if enough {
                break;
            }
        }
        let Some((pad, width)) = only.filter(|_| !enough) else {
            continue;
        };
        if pads.iter().any(|pad| joined_otherwise(copper, &nets, pad)) {
            continue;
        }
        out.push(Problem {
            tracks: Vec::new(),
            error: false,
            message: format!(
                "One {width:.2} mm spoke, at pad {}, is all that joins {} to the {name} pour",
                pad.number, pad.reference
            ),
            at: pad.center,
            rule: Rule::WeakJoin,
            fix: None,
            key: Rule::WeakJoin.key(format!("{placement}:{}", pad.index)),
        });
    }
    out
}

/// The widths of `fill`'s copper that crosses the line `off` out from `pad`'s
/// edge; `None` where it covers all of it.
fn spokes(pad: &PadSite, fill: &Rows, off: f64) -> Option<Vec<f64>> {
    let round = line_round(pad, off);
    let filled: Vec<bool> = round.iter().map(|p| fill.covers(*p)).collect();
    let start = filled.iter().position(|f| !f)?;
    let n = round.len();
    let mut out: Vec<f64> = Vec::new();
    let mut run = 0.0;
    for i in 1..=n {
        let at = (start + i) % n;
        if filled[at] {
            run += round[at].distance(round[(at + n - 1) % n]);
        } else if run > 0.0 {
            out.push(run);
            run = 0.0;
        }
    }
    Some(out)
}

/// Points along the line `off` out from `pad`'s edge, all the way round.
fn line_round(pad: &PadSite, off: f64) -> Vec<Pt> {
    let (mut core, radius) = pad.core();
    let radius = radius + off;
    // Anticlockwise, so out is to the right of each side.
    let n = core.len();
    let twice: f64 = (0..n)
        .map(|i| core[i].x * core[(i + 1) % n].y - core[(i + 1) % n].x * core[i].y)
        .sum();
    if twice < 0.0 {
        core.reverse();
    }
    let mut out = Vec::new();
    let arc = |out: &mut Vec<Pt>, middle: Pt, from: f64, by: f64| {
        let steps = (by * radius / STEP).ceil().max(1.0) as usize;
        out.extend((0..steps).map(|k| {
            let angle = from + by * k as f64 / steps as f64;
            middle + Pt::new(angle.cos(), angle.sin()) * radius
        }));
    };
    if n < 3 {
        arc(&mut out, core[0], 0.0, std::f64::consts::TAU);
        return out;
    }
    // Each side's way out, as an angle; a side of no length has none.
    let sides: Vec<(Pt, Pt, f64)> = (0..n)
        .map(|i| (core[i], core[(i + 1) % n]))
        .filter(|(a, b)| a.distance(*b) > 1e-6)
        .map(|(a, b)| (a, b, (a.x - b.x).atan2(b.y - a.y)))
        .collect();
    if sides.is_empty() {
        arc(&mut out, core[0], 0.0, std::f64::consts::TAU);
        return out;
    }
    for (i, &(a, b, angle)) in sides.iter().enumerate() {
        let way = Pt::new(angle.cos(), angle.sin()) * radius;
        let steps = (a.distance(b) / STEP).ceil().max(1.0);
        out.extend((0..steps as usize).map(|k| a + (b - a) * (k as f64 / steps) + way));
        let turn = (sides[(i + 1) % sides.len()].2 - angle).rem_euclid(std::f64::consts::TAU);
        // The other way is a notch, whose corner needs no arc.
        if turn <= std::f64::consts::PI + 1e-6 {
            arc(&mut out, b, angle, turn);
        }
    }
    out
}

/// Whether a track or a via of its net, by `nets`, joins `pad` too.
fn joined_otherwise(copper: &BoardCopper, nets: &FastMap<usize, usize>, pad: &PadSite) -> bool {
    let base = copper.track_base();
    let ours = |item: usize| nets.get(&copper.group[item]).copied() == pad.net;
    let track = copper.tracks.iter().enumerate().any(|(t, track)| {
        ours(base + t)
            && pad.has_layer(track.layer)
            && track
                .segments()
                .into_iter()
                .any(|(a, b)| pad.exact_distance_to_segment(a, b) <= track.width / 2.0)
    });
    let base = base + copper.tracks.len();
    track
        || copper.vias.iter().enumerate().any(|(v, via)| {
            ours(base + v)
                && via.layers() & pad.layers != 0
                && pad.exact_distance_to_segment(via.at, via.at) <= via.diameter / 2.0
        })
}
