//! Planted boards (E4): copper laid first at random, no two nets closer
//! than the rules let them, then pads put at its ends and the copper kept
//! as the witness, so a board of any size is known to route. The copper
//! comes from no router of eCad's, and off any grid, so it favours none.
//! It isn't the best there is: a router may well lay less.
//!
//! Each net grows a piece at a time round those laid before it, so the
//! copper winds and packs, on the smallest board they were found to fit,
//! going up by steps. `dense` has two layers; `flat` has one, where a net
//! can't duck under another; `packed` is `flat` with far more starts tried
//! before the board is made bigger, so it's fuller ([`KINDS`]). The same seed makes the same board on every machine: only
//! sums, products and square roots.

use ecad_core::{Board, CopperLayer, Pt};

use super::{track, via, Case, CasePad, GAP, TRACK, VIA};
use ecad_core::model::Size;

/// How many nets the boards have.
pub const SIZES: [usize; 4] = [5, 10, 20, 40];
/// The seeds run while working, and those kept for a last look.
pub const SEEDS: [u64; 3] = [1, 2, 3];
pub const HELD_OUT: [u64; 3] = [101, 102, 103];

/// Each kind of board: its name, its layers, and the starts tried for each
/// net before the board is made bigger.
const KINDS: [(&str, u32, usize); 3] = [("dense", 2, 400), ("flat", 1, 400), ("packed", 1, 20_000)];
/// The room tried for a dense board, mm² a net, each this much more than
/// the last.
const FIRST_ROOM: f64 = 4.0;
const MORE_ROOM: f64 = 1.1;
/// Pieces tried at each step of a net.
const PIECES: usize = 12;
/// How long a piece is, mm: at least, and at most.
const PIECE: (f64, f64) = (0.9, 4.0);
/// The least between a net's pads, mm, so none is a stub.
const APART: f64 = 2.5;
/// A pad's size, mm.
const PAD: f64 = 0.6;
/// Kept over the least gap, so rounding never makes a witness fail.
const SLACK: f64 = 0.01;

/// The boards of `seeds`, smallest first.
pub fn planted(seeds: &[u64]) -> Vec<Case> {
    let mut out = Vec::new();
    for nets in SIZES {
        for (name, layers, starts) in KINDS {
            for &seed in seeds {
                let mut case = plant(nets, layers, starts, seed);
                case.id = format!("planted{nets}.{name}-{seed}");
                out.push(case);
            }
        }
    }
    out
}

/// A board of `nets` nets from `seed`.
fn plant(nets: usize, layers: u32, starts: usize, seed: u64) -> Case {
    let mut area = FIRST_ROOM * nets as f64;
    loop {
        if let Some(case) = fill(nets, area, (layers, starts), seed) {
            return case;
        }
        area *= MORE_ROOM;
    }
}

/// Copper with its ends rounded: half its width, and whose it is.
struct Laid {
    a: Pt,
    b: Pt,
    half: f64,
    top: bool,
    bottom: bool,
}

impl Laid {
    /// Whether the two keep their gap.
    fn clear_of(&self, other: &Laid) -> bool {
        let meet = self.top && other.top || self.bottom && other.bottom;
        !meet || apart(self, other) >= self.half + other.half + GAP + SLACK
    }
}

/// `nets` nets laid on a board of `area` mm², or none if one won't go.
fn fill(nets: usize, area: f64, (layers, starts): (u32, usize), seed: u64) -> Option<Case> {
    // Three by two, near enough.
    let size = Size::new((area * 1.5).sqrt(), (area / 1.5).sqrt());
    let mut random = Random(seed.wrapping_mul(1_000_003) ^ (area * 1000.0) as u64);
    let mut case = Case {
        id: String::new(),
        why: "The copper it was made from routes it.".into(),
        outline: Board::rectangle(size, Pt::ORIGIN),
        layers,
        pad: PAD,
        nets: Vec::new(),
        walls: Vec::new(),
        open: 0,
        vias: None,
        tracks: Vec::new(),
        drilled: Vec::new(),
    };
    let mut laid: Vec<Laid> = Vec::new();
    for net in 0..nets {
        let way = (0..starts).find_map(|_| Way::grow(&mut random, size, layers, &laid))?;
        laid.extend(way.copper());
        case.nets.push((format!("N{}", net + 1), way.pads()));
        for (i, (layer, points)) in way.runs.iter().enumerate() {
            case.tracks.push(track(*layer, points.clone()));
            if i > 0 {
                case.drilled.push(via(points[0]));
            }
        }
    }
    Some(case)
}

/// One net's copper: a run on a layer, then another past each via.
struct Way {
    runs: Vec<(CopperLayer, Vec<Pt>)>,
    through: [bool; 2],
}

impl Way {
    /// A way grown a piece at a time from a pad put down at random, each
    /// piece turning 90° at most from the last and clear of `laid` and of
    /// itself, now and then changing layer; none if it can't start, or
    /// comes to an end where its second pad can't be.
    fn grow(random: &mut Random, size: Size, layers: u32, laid: &[Laid]) -> Option<Self> {
        let clear = |piece: &Laid| laid.iter().all(|l| piece.clear_of(l));
        // Room for a pad, its edge the gap in from the board's.
        let edge = PAD / 2.0 + GAP + SLACK;
        let inside =
            |p: Pt| p.x >= edge && p.y >= edge && p.x <= size.0 - edge && p.y <= size.1 - edge;
        let start = Pt::new(random.unit() * size.0, random.unit() * size.1);
        let two = layers > 1;
        let through = [two && random.one_in(4), two && random.one_in(4)];
        if !inside(start) || !clear(&spot(start, PAD, through[0])) {
            return None;
        }
        let mut layer = if through[0] && random.one_in(2) {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        };
        let mut runs = vec![(layer, vec![start])];
        let mut own: Vec<Laid> = Vec::new();
        let mut at = start;
        let mut ahead = random.below(8) as i64;
        let most = 3 + random.below(6);
        for _ in 0..most {
            let grown = (0..PIECES).find_map(|_| {
                let turned = ahead + random.below(5) as i64 - 2;
                let length = PIECE.0 + random.unit() * (PIECE.1 - PIECE.0);
                let (dx, dy) = heading(turned);
                let to = Pt::new(at.x + dx * length, at.y + dy * length);
                let piece = bar(at, to, layer);
                // The last piece meets this one; any before keeps its gap.
                let before = own.len().saturating_sub(1);
                let clear =
                    inside(to) && clear(&piece) && own[..before].iter().all(|o| piece.clear_of(o));
                clear.then_some((to, turned, piece))
            });
            let Some((to, turned, piece)) = grown else {
                break;
            };
            (at, ahead) = (to, turned);
            own.push(piece);
            let last = runs.len() - 1;
            runs[last].1.push(at);
            if two && random.one_in(3) && clear(&spot(at, VIA, true)) {
                layer = layer.other(2);
                runs.push((layer, vec![at]));
            }
        }
        // A via with nothing after it goes again.
        if runs[runs.len() - 1].1.len() < 2 {
            runs.pop();
        }
        let last = runs.last()?;
        let fits = through[1] || last.0 == CopperLayer::Top;
        let ends = fits && start.distance(at) >= APART && clear(&spot(at, PAD, through[1]));
        ends.then_some(Self { runs, through })
    }

    fn ends(&self) -> [Pt; 2] {
        let (first, last) = (&self.runs[0].1, &self.runs[self.runs.len() - 1].1);
        [first[0], last[last.len() - 1]]
    }

    fn pads(&self) -> Vec<CasePad> {
        let ends = self.ends().into_iter().zip(self.through);
        ends.map(|(at, through)| CasePad { at, through }).collect()
    }

    fn copper(&self) -> Vec<Laid> {
        let mut out: Vec<Laid> = self
            .pads()
            .iter()
            .map(|p| spot(p.at, PAD, p.through))
            .collect();
        for (i, (layer, points)) in self.runs.iter().enumerate() {
            if i > 0 {
                out.push(spot(points[0], VIA, true));
            }
            out.extend(points.windows(2).map(|w| bar(w[0], w[1], *layer)));
        }
        out
    }
}

/// A round of copper, on the top or through the board.
fn spot(at: Pt, across: f64, through: bool) -> Laid {
    Laid {
        a: at,
        b: at,
        half: across / 2.0,
        top: true,
        bottom: through,
    }
}

/// A piece of track.
fn bar(a: Pt, b: Pt, layer: CopperLayer) -> Laid {
    Laid {
        a,
        b,
        half: TRACK / 2.0,
        top: layer == CopperLayer::Top,
        bottom: layer == CopperLayer::Bottom,
    }
}

/// A step 1 long, `eighths` of a turn round from along x.
fn heading(eighths: i64) -> (f64, f64) {
    let d = std::f64::consts::FRAC_1_SQRT_2;
    match eighths.rem_euclid(8) {
        0 => (1.0, 0.0),
        1 => (d, d),
        2 => (0.0, 1.0),
        3 => (-d, d),
        4 => (-1.0, 0.0),
        5 => (-d, -d),
        6 => (0.0, -1.0),
        _ => (d, -d),
    }
}

/// How far apart the middles of two pieces of copper are.
fn apart(p: &Laid, q: &Laid) -> f64 {
    let side = |a: Pt, b: Pt, c: Pt| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let split = |a: Pt, b: Pt, c: Pt, d: Pt| side(a, b, c) * side(a, b, d) < 0.0;
    if split(p.a, p.b, q.a, q.b) && split(q.a, q.b, p.a, p.b) {
        return 0.0;
    }
    [
        from_piece(p.a, q),
        from_piece(p.b, q),
        from_piece(q.a, p),
        from_piece(q.b, p),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

/// How far `at` is from the middle of `piece`.
fn from_piece(at: Pt, piece: &Laid) -> f64 {
    let (dx, dy) = (piece.b.x - piece.a.x, piece.b.y - piece.a.y);
    let long = dx * dx + dy * dy;
    let along = if long > 0.0 {
        (((at.x - piece.a.x) * dx + (at.y - piece.a.y) * dy) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (piece.a.x + along * dx - at.x, piece.a.y + along * dy - at.y);
    (x * x + y * y).sqrt()
}

/// SplitMix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// 0 up to 1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
}
