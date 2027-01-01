//! What a track is electrically: its resistance, the current it carries,
//! and against the pours round it its impedance, inductance, capacitance
//! and delay. Estimates, worked out from the copper as it lies.
//!
//! The track is followed in small steps. At each, the plane is the nearest
//! pour of another net above it and below it, and a pour beside it on its
//! own layer counts too, as on a board with ground poured round its tracks:
//!
//! - **An outer layer over a plane:** Hammerstad and Jensen's microstrip.
//! - **An inner layer between two planes:** Wheeler's stripline, each side
//!   by its own distance, or the nearer plane alone where that's more.
//! - **An inner layer by one plane:** a microstrip buried in the board.
//! - **Pours beside it:** the coplanar waveguide's sums (conformal mapping),
//!   where they hold the track closer than the plane does.
//!
//! A drawing doesn't say how its layers are spaced, so [`spacing`] takes a
//! usual stack: FR-4 of [`FR4`], [`PREPREG`] under the outer layers of a
//! board with four or more, and the rest shared out. Solder mask, and other
//! tracks nearby, aren't counted.
//!
//! The app shows it in `sheet_view/electrical_card.rs`.

use std::f64::consts::{E, PI};

use crate::board::{Board, CopperLayer, Track};
use crate::geometry::Pt;
use crate::pour::Fill;
use crate::rules::ipc::current_for_width;

/// FR-4's dielectric constant, between a few hundred MHz and a GHz.
pub const FR4: f64 = 4.4;
/// The usual gap under an outer layer with inner ones, millimetres.
pub const PREPREG: f64 = 0.2;
/// Copper's resistivity at 20 °C, ohm millimetres.
const RESISTIVITY: f64 = 1.724e-5;
/// How thick an ounce of copper is, millimetres.
const OUNCE: f64 = crate::rules::OUNCE_MICRONS / 1000.0;
/// The speed of light, millimetres a second, and the electric constant,
/// farads a millimetre.
const LIGHT: f64 = 2.997_924_58e11;
const VACUUM: f64 = 8.854_187_8e-15;
/// How far apart the points followed along a track are, millimetres.
const STEP: f64 = 0.5;
/// A pour further than this beside a track isn't counted, millimetres.
const BESIDE: f64 = 3.0;
/// With less of the track than this by a plane, it has no set impedance.
const ENOUGH: f64 = 0.5;

/// What a track is electrically.
#[derive(Clone, Debug, PartialEq)]
pub struct Electrical {
    /// End to end at 20 °C, for a steady current, ohms.
    pub resistance: f64,
    /// The current that warms it 10 °C (IPC-2221), amps.
    pub amps: f64,
    /// Henries: of the loop with its plane, or of the track alone when it
    /// has none.
    pub inductance: f64,
    /// Against the pours round it, when most of it has some.
    pub line: Option<Line>,
}

/// A track as a transmission line, averaged along it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Ohms.
    pub impedance: f64,
    /// Farads, over its whole length.
    pub capacitance: f64,
    /// Seconds, end to end.
    pub delay: f64,
    /// How much of the track has a plane by it, 0 to 1. The rest is taken
    /// to be like it.
    pub covered: f64,
    /// The layers its plane is on, from the top.
    pub planes: Vec<CopperLayer>,
    /// Whether a pour beside it on its own layer counts.
    pub beside: bool,
}

/// Capacitance for each millimetre, in farads: as built, and as if the
/// board were air (which gives the inductance).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct PerMm {
    built: f64,
    air: f64,
}

impl PerMm {
    /// Of a line of `impedance` whose dielectric acts as `effective`.
    fn of(impedance: f64, effective: f64) -> Self {
        let air = 1.0 / (LIGHT * impedance * effective.sqrt());
        Self {
            built: air * effective,
            air,
        }
    }

    fn mean(a: Self, b: Self) -> Self {
        Self {
            built: (a.built + b.built) / 2.0,
            air: (a.air + b.air) / 2.0,
        }
    }

    fn larger(self, other: Self) -> Self {
        if other.built > self.built {
            other
        } else {
            self
        }
    }
}

/// The dielectric between each layer of `board` and the next, millimetres.
/// A one-layer board has one: what's under its copper.
pub fn spacing(board: &Board) -> Vec<f64> {
    let layers = board.layers().len();
    let gaps = layers.saturating_sub(1).max(1);
    let copper = OUNCE * board.copper_ounces() * layers as f64;
    let even = ((board.thickness - copper) / gaps as f64).max(0.05);
    if gaps < 3 {
        return vec![even; gaps];
    }
    let outer = even.min(PREPREG);
    let inner = (even * gaps as f64 - 2.0 * outer) / (gaps - 2) as f64;
    let mut out = vec![inner; gaps];
    out[0] = outer;
    out[gaps - 1] = outer;
    out
}

/// What `track`, on net `net`, is among the pours' `fills`. `None` for a
/// track with no length or width.
pub fn of_track(
    board: &Board,
    track: &Track,
    net: Option<usize>,
    fills: &[Fill],
) -> Option<Electrical> {
    let length: f64 = track.segments().iter().map(|(a, b)| a.distance(*b)).sum();
    let width = track.width;
    let stack = board.layers();
    let at = stack.iter().position(|l| *l == track.layer)?;
    if length <= 0.0 || width <= 0.0 {
        return None;
    }
    let ounces = board.copper_ounces();
    let thick = OUNCE * ounces;
    let outer = at == 0 || at + 1 == stack.len();

    let place = Place {
        width,
        thick,
        above: (at > 0).then(|| spaces(board, thick, 0, at)),
        below: (at + 1 < stack.len() || stack.len() == 1)
            .then(|| spaces(board, thick, at, stack.len().max(2) - 1)),
    };
    let others: Vec<&Fill> = fills
        .iter()
        .filter(|f| net.is_none() || f.net != net)
        .collect();
    let on = |i: usize| -> Vec<&Fill> {
        let layer = stack[i];
        others
            .iter()
            .copied()
            .filter(|f| f.layer == layer)
            .collect()
    };
    // The layers above and below, the nearest first, with their fills.
    let away = |i: usize| (i, spaces(board, thick, at.min(i), at.max(i)), on(i));
    let above: Vec<_> = (0..at).rev().map(away).collect();
    let below: Vec<_> = (at + 1..stack.len()).map(away).collect();
    let same = on(at);

    let mut sum = PerMm::default();
    let (mut air_inverse, mut covered) = (0.0, 0.0);
    let mut planes: Vec<usize> = Vec::new();
    let mut beside = false;
    for (a, b) in track.segments() {
        let long = a.distance(b);
        if long <= 0.0 {
            continue;
        }
        let along = (b - a) * (1.0 / long);
        let normal = Pt::new(-along.y, along.x);
        let edges = edges_near(&same, a, b, BESIDE + width);
        let steps = (long / STEP).ceil().max(1.0) as usize;
        let step = long / steps as f64;
        for i in 0..steps {
            let p = a + along * ((i as f64 + 0.5) * step);
            let plane = |layers: &[(usize, f64, Vec<&Fill>)]| {
                layers
                    .iter()
                    .find(|(_, _, fills)| fills.iter().any(|f| f.contains(p)))
                    .map(|(i, far, _)| (*i, *far))
            };
            let (up, down) = (plane(&above), plane(&below));
            let gap = |side: Pt| {
                edges
                    .iter()
                    .filter_map(|&(c, d)| ray_meets(p, side, c, d))
                    .map(|far| (far - width / 2.0).max(0.01))
                    .filter(|gap| *gap <= BESIDE)
                    .min_by(f64::total_cmp)
            };
            let sides = [gap(normal), gap(-normal)];
            let Some(each) = place.per_mm(up.map(|u| u.1), down.map(|d| d.1), sides) else {
                continue;
            };
            covered += step;
            sum.built += each.built * step;
            sum.air += each.air * step;
            air_inverse += step / each.air;
            beside |= sides.iter().any(Option::is_some);
            for (i, _) in [up, down].into_iter().flatten() {
                if !planes.contains(&i) {
                    planes.push(i);
                }
            }
        }
    }
    planes.sort_unstable();

    // What's covered, as if it went the whole way.
    let whole = length / covered.max(f64::MIN_POSITIVE);
    let looped = air_inverse / (LIGHT * LIGHT) * whole;
    let line = (covered / length >= ENOUGH).then(|| {
        let capacitance = sum.built * whole;
        Line {
            impedance: (looped / capacitance).sqrt(),
            capacitance,
            delay: (looped * capacitance).sqrt(),
            covered: (covered / length).min(1.0),
            planes: planes.into_iter().map(|i| stack[i]).collect(),
            beside,
        }
    });
    Some(Electrical {
        resistance: RESISTIVITY * length / (width * thick),
        amps: current_for_width(width, ounces, outer),
        inductance: if line.is_some() {
            looped
        } else {
            alone(length, width, thick)
        },
        line,
    })
}

/// The inductance of a flat wire `length` long by itself, henries
/// (Terman's sum).
fn alone(length: f64, width: f64, thick: f64) -> f64 {
    let round = width + thick;
    let turns = (2.0 * length / round).ln() + 0.5 + 0.2235 * round / length;
    2e-10 * length * turns.max(0.0)
}

/// The dielectric and copper between layers `from` and `to` of the stack.
fn spaces(board: &Board, thick: f64, from: usize, to: usize) -> f64 {
    let gaps = &spacing(board)[from..to];
    gaps.iter().sum::<f64>() + thick * gaps.len().saturating_sub(1) as f64
}

/// Where a track is in the board: millimetres.
struct Place {
    width: f64,
    thick: f64,
    /// How much board is above and below it, none where there's air.
    above: Option<f64>,
    below: Option<f64>,
}

impl Place {
    /// With planes `up` above and `down` below it, and pours beside it at
    /// the gaps in `sides`. `None` with nothing for its current to come
    /// back in: no plane, and not a pour on both sides.
    fn per_mm(&self, up: Option<f64>, down: Option<f64>, sides: [Option<f64>; 2]) -> Option<PerMm> {
        let plain = self.over_planes(up, down);
        if plain.is_none() && sides.iter().any(Option::is_none) {
            return None;
        }
        let plain = plain.unwrap_or_default();
        let side = |gap: Option<f64>| match gap {
            Some(gap) => plain.larger(self.coplanar(up, down, gap)),
            None => plain,
        };
        Some(PerMm::mean(side(sides[0]), side(sides[1])))
    }

    /// With planes only.
    fn over_planes(&self, up: Option<f64>, down: Option<f64>) -> Option<PerMm> {
        let (width, thick) = (self.width, self.thick);
        match (up, down) {
            // With one plane much the nearer, the halves miss the field that
            // goes round to it from the far side: never less than by that
            // plane alone.
            (Some(up), Some(down)) => {
                let halves =
                    PerMm::mean(stripline(width, thick, up), stripline(width, thick, down));
                let nearer = up.min(down);
                Some(halves.larger(microstrip(width, thick, nearer, Some(f64::INFINITY))))
            }
            (Some(far), None) => Some(microstrip(width, thick, far, self.below)),
            (None, Some(far)) => Some(microstrip(width, thick, far, self.above)),
            (None, None) => None,
        }
    }

    /// With a pour on both sides, `gap` away, and any planes: each half of
    /// the space round the track by itself.
    fn coplanar(&self, up: Option<f64>, down: Option<f64>, gap: f64) -> PerMm {
        let (a, b) = (self.width, self.width + 2.0 * gap);
        let open = 2.0 * VACUUM * elliptic_ratio(a / b);
        let half = |plane: Option<f64>, board: Option<f64>| match (plane, board) {
            (Some(h), _) => {
                let k = (PI * a / (4.0 * h)).tanh() / (PI * b / (4.0 * h)).tanh();
                let air = 2.0 * VACUUM * elliptic_ratio(k);
                PerMm {
                    built: FR4 * air,
                    air,
                }
            }
            (None, Some(h)) => {
                // sinh over sinh, in a form that doesn't overflow.
                let (x, y) = (PI * a / (4.0 * h), PI * b / (4.0 * h));
                let k = (x - y).exp() * (-2.0 * x).exp_m1() / (-2.0 * y).exp_m1();
                PerMm {
                    built: open + 2.0 * VACUUM * (FR4 - 1.0) * elliptic_ratio(k),
                    air: open,
                }
            }
            (None, None) => PerMm {
                built: open,
                air: open,
            },
        };
        let (over, under) = (half(up, self.above), half(down, self.below));
        PerMm {
            built: over.built + under.built,
            air: over.air + under.air,
        }
    }
}

/// K(k) / K(k'), the complete elliptic integrals, by the arithmetic and
/// geometric means.
fn elliptic_ratio(k: f64) -> f64 {
    let mean = |mut g: f64| {
        let mut a = 1.0;
        for _ in 0..40 {
            (a, g) = ((a + g) / 2.0, (a * g).sqrt());
        }
        a
    };
    let k = k.clamp(1e-9, 1.0 - 1e-12);
    mean(k) / mean((1.0 - k * k).sqrt())
}

/// A track `far` from its plane (Hammerstad and Jensen, 1980), with `cover`
/// of board on its other side when it's buried.
fn microstrip(width: f64, thick: f64, far: f64, cover: Option<f64>) -> PerMm {
    let (u, t) = (width / far, thick / far);
    let air = |u: f64| {
        let f = 6.0 + (2.0 * PI - 6.0) * (-(30.666 / u).powf(0.7528)).exp();
        59.96 * (f / u + (1.0 + 4.0 / (u * u)).sqrt()).ln()
    };
    // The thickness acts as some more width.
    let coth = 1.0 / (6.517 * u).sqrt().tanh();
    let wider = t / PI * (1.0 + 4.0 * E / (t * coth * coth)).ln();
    let u_air = u + wider;
    let u = u + wider * (1.0 + 1.0 / (FR4 - 1.0).sqrt().cosh()) / 2.0;

    let a = 1.0
        + ((u.powi(4) + (u / 52.0).powi(2)) / (u.powi(4) + 0.432)).ln() / 49.0
        + (1.0 + (u / 18.1).powi(3)).ln() / 18.7;
    let b = 0.564 * ((FR4 - 0.9) / (FR4 + 3.0)).powf(0.053);
    let effective = (FR4 + 1.0) / 2.0 + (FR4 - 1.0) / 2.0 * (1.0 + 10.0 / u).powf(-a * b);
    let open = effective * (air(u_air) / air(u)).powi(2);
    // Buried, more of its field is in the board (IPC-2141).
    let effective = cover.map_or(open, |cover| {
        open.max(FR4 * (1.0 - (-1.55 * (far + thick + cover) / far).exp()))
    });
    PerMm::of(air(u_air) / effective.sqrt(), effective)
}

/// A track midway between two planes, each `far` from it (Wheeler, 1978).
fn stripline(width: f64, thick: f64, far: f64) -> PerMm {
    let clear = 2.0 * far;
    let whole = clear + thick;
    let x = thick / whole;
    let m = 2.0 / (1.0 + 2.0 / 3.0 * x / (1.0 - x));
    let wider = x / (PI * (1.0 - x))
        * (1.0
            - 0.5
                * ((x / (2.0 - x)).powi(2) + (0.0796 * x / (width / whole + 1.1 * x)).powf(m))
                    .ln());
    let r = 8.0 / PI / (width / clear + wider);
    let impedance = 30.0 / FR4.sqrt() * (1.0 + r / 2.0 * (r + (r * r + 6.27).sqrt())).ln();
    PerMm::of(impedance, FR4)
}

/// The edges of `fills` with some of them within `reach` of the box round
/// `a` and `b`.
fn edges_near(fills: &[&Fill], a: Pt, b: Pt, reach: f64) -> Vec<(Pt, Pt)> {
    let lo = Pt::new(a.x.min(b.x) - reach, a.y.min(b.y) - reach);
    let hi = Pt::new(a.x.max(b.x) + reach, a.y.max(b.y) + reach);
    let mut out = Vec::new();
    for ring in fills.iter().flat_map(|f| f.shapes.iter().flatten()) {
        let Some(&last) = ring.last() else { continue };
        let mut c = last;
        for &d in ring {
            let misses = c.x.max(d.x) < lo.x
                || c.x.min(d.x) > hi.x
                || c.y.max(d.y) < lo.y
                || c.y.min(d.y) > hi.y;
            if !misses {
                out.push((c, d));
            }
            c = d;
        }
    }
    out
}

/// How far from `p` in direction `way` (a unit) the edge `c` to `d` is met.
fn ray_meets(p: Pt, way: Pt, c: Pt, d: Pt) -> Option<f64> {
    let cross = |a: Pt, b: Pt| a.x * b.y - a.y * b.x;
    let edge = d - c;
    let turn = cross(way, edge);
    if turn.abs() < 1e-12 {
        return None;
    }
    let far = cross(c - p, edge) / turn;
    let along = cross(c - p, way) / turn;
    (far >= 0.0 && (0.0..=1.0).contains(&along)).then_some(far)
}

/// `value` to three figures with the prefix that suits it: "31.4 mΩ".
pub fn with_unit(value: f64, unit: &str) -> String {
    const PREFIXES: [(f64, &str); 6] = [
        (1.0, ""),
        (1e-3, "m"),
        (1e-6, "µ"),
        (1e-9, "n"),
        (1e-12, "p"),
        (1e-15, "f"),
    ];
    // Anything that rounds to 1000 goes by the next prefix up.
    let (scale, prefix) = PREFIXES
        .into_iter()
        .find(|(scale, _)| value >= scale * 0.9995)
        .unwrap_or(PREFIXES[PREFIXES.len() - 1]);
    let shown = value / scale;
    let places = match shown {
        s if s >= 99.95 => 0,
        s if s >= 9.995 => 1,
        _ => 2,
    };
    format!("{shown:.places$} {prefix}{unit}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn near(got: f64, want: f64, within: f64) {
        assert!((got - want).abs() <= want * within, "{got}, not {want}");
    }

    /// Net 1's fill of the rectangle on `layer`.
    fn fill(layer: CopperLayer, x0: f64, y0: f64, x1: f64, y1: f64) -> Fill {
        Fill {
            zone: Uuid::nil(),
            layer,
            net: Some(1),
            priority: 0,
            shapes: vec![vec![vec![
                Pt::new(x0, y0),
                Pt::new(x1, y0),
                Pt::new(x1, y1),
                Pt::new(x0, y1),
            ]]],
            islands: 0,
            area: 0.0,
        }
    }

    fn everywhere(layer: CopperLayer) -> Fill {
        fill(layer, -50.0, -50.0, 150.0, 50.0)
    }

    fn board(layers: u32) -> Board {
        Board {
            layer_count: layers,
            ..Default::default()
        }
    }

    /// 100 mm along y = 0.
    fn track(layer: CopperLayer, width: f64) -> Track {
        Track::new(layer, width, vec![Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)])
    }

    fn of(board: &Board, track: &Track, fills: &[Fill]) -> Electrical {
        of_track(board, track, Some(0), fills).unwrap()
    }

    #[test]
    fn resistance_and_current_go_by_the_copper() {
        let found = of(&board(2), &track(CopperLayer::Top, 0.25), &[]);
        // 400 squares of about half a milliohm.
        near(found.resistance, 0.197, 0.01);
        near(found.amps, 0.87, 0.03);
        let mut heavy = board(2);
        heavy.copper_weight = "2 oz".into();
        let heavy = of(&heavy, &track(CopperLayer::Top, 0.25), &[]);
        near(heavy.resistance, found.resistance / 2.0, 1e-6);
        // Inside the board it carries half as much.
        let inner = of(&board(4), &track(CopperLayer::Inner(1), 0.25), &[]);
        near(inner.amps, found.amps / 2.0, 1e-6);
    }

    #[test]
    fn a_track_with_no_pour_by_it_has_no_impedance() {
        let found = of(&board(2), &track(CopperLayer::Top, 0.25), &[]);
        assert_eq!(found.line, None);
        // Rather more than 1 nH a millimetre.
        near(found.inductance, 142e-9, 0.03);
        // Its own net's pour isn't a plane to it.
        let own = of_track(
            &board(2),
            &track(CopperLayer::Top, 0.25),
            Some(1),
            &[everywhere(CopperLayer::Bottom)],
        );
        assert_eq!(own.unwrap().line, None);
    }

    #[test]
    fn the_known_fifty_ohm_tracks_are() {
        // About 3 mm on a two-layer board, about 0.37 over 0.2 mm.
        let bottom = [everywhere(CopperLayer::Bottom)];
        let two = of(&board(2), &track(CopperLayer::Top, 2.9), &bottom);
        near(two.line.unwrap().impedance, 50.0, 0.03);
        let inner = [everywhere(CopperLayer::Inner(1))];
        let four = of(&board(4), &track(CopperLayer::Top, 0.36), &inner);
        let line = four.line.unwrap();
        near(line.impedance, 50.0, 0.04);
        assert_eq!(line.planes, [CopperLayer::Inner(1)]);
        assert!(!line.beside);
        // About 6 ps a millimetre, and L = Z²C.
        near(line.delay, 600e-12, 0.05);
        near(
            four.inductance,
            line.impedance.powi(2) * line.capacitance,
            1e-9,
        );
    }

    #[test]
    fn stripline_matches_the_exact_sum() {
        // A thin strip midway: Z = 30π/√εr · K(k')/K(k), k = tanh(πw/2b).
        for width in [0.1, 0.3, 1.0] {
            let k = (PI * width / (2.0 * 0.8)).tanh();
            let exact = 30.0 * PI / FR4.sqrt() / elliptic_ratio(k);
            let c = stripline(width, 1e-6, 0.4);
            let got = 1.0 / (LIGHT * (c.built * c.air).sqrt());
            near(got, exact, 0.01);
        }
    }

    #[test]
    fn an_inner_track_goes_by_the_planes_both_sides() {
        let b = board(4);
        let t = track(CopperLayer::Inner(1), 0.2);
        let one = of(&b, &t, &[everywhere(CopperLayer::Top)]).line.unwrap();
        let both = of(
            &b,
            &t,
            &[
                everywhere(CopperLayer::Top),
                everywhere(CopperLayer::Bottom),
            ],
        )
        .line
        .unwrap();
        assert!(both.impedance < one.impedance, "{both:?} {one:?}");
        assert_eq!(both.planes, [CopperLayer::Top, CopperLayer::Bottom]);
        // All in FR-4: 7 ps a millimetre.
        near(both.delay, 700e-12, 0.01);
    }

    #[test]
    fn pours_beside_a_track_lower_its_impedance() {
        let b = board(2);
        let t = track(CopperLayer::Top, 0.25);
        let under = everywhere(CopperLayer::Bottom);
        let left = fill(CopperLayer::Top, -50.0, 0.325, 150.0, 50.0);
        let right = fill(CopperLayer::Top, -50.0, -50.0, 150.0, -0.325);
        let z = |fills: &[Fill]| of(&b, &t, fills).line.map(|l| l.impedance);
        let plain = z(std::slice::from_ref(&under)).unwrap();
        let one = z(&[under.clone(), left.clone()]).unwrap();
        let both = z(&[under, left.clone(), right.clone()]).unwrap();
        assert!(both < one && one < plain, "{both} {one} {plain}");
        near(plain, 134.0, 0.04);
        // With no plane, a pour each side will do, but not one.
        assert!(z(&[left.clone(), right]).unwrap() > both);
        assert_eq!(z(&[left]), None);
    }

    #[test]
    fn a_track_partly_over_a_plane_says_how_much() {
        let b = board(2);
        let t = track(CopperLayer::Top, 0.25);
        let most = fill(CopperLayer::Bottom, -50.0, -50.0, 80.0, 50.0);
        let line = of(&b, &t, &[most]).line.unwrap();
        near(line.covered, 0.8, 0.01);
        let little = fill(CopperLayer::Bottom, -50.0, -50.0, 20.0, 50.0);
        assert_eq!(of(&b, &t, &[little]).line, None);
    }

    #[test]
    fn layers_fill_the_board() {
        for layers in [2, 4, 6, 8, 16] {
            let b = board(layers);
            let all: f64 = spacing(&b).iter().sum();
            near(all + OUNCE * f64::from(layers), 1.6, 1e-9);
            assert_eq!(spacing(&b).len(), layers as usize - 1);
        }
        assert_eq!(spacing(&board(4))[0], PREPREG);
        // One layer has no plane, but pours beside a track still count.
        let t = track(CopperLayer::Top, 0.25);
        let sides = [
            fill(CopperLayer::Top, -50.0, 0.325, 150.0, 50.0),
            fill(CopperLayer::Top, -50.0, -50.0, 150.0, -0.325),
        ];
        assert!(of(&board(1), &t, &sides).line.is_some());
    }

    #[test]
    fn numbers_read_with_their_prefix() {
        assert_eq!(with_unit(0.0314, "Ω"), "31.4 mΩ");
        assert_eq!(with_unit(87.24, "Ω"), "87.2 Ω");
        assert_eq!(with_unit(134.4, "Ω"), "134 Ω");
        assert_eq!(with_unit(5.678e-12, "F"), "5.68 pF");
        assert_eq!(with_unit(0.999_9e-9, "s"), "1.00 ns");
        assert_eq!(with_unit(0.0, "F"), "0.00 fF");
    }
}
