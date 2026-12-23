//! A track drawn corner by corner. The pieces the Route tool finishes a
//! route with (its corners made distinct, its width, putting it on the
//! board as a laid route and tidying round it), and [`draw_track`], which
//! does all of it for the server: refused, as a step of the Route tool is,
//! where it would come too close to another net's copper.

use std::collections::{HashMap, HashSet};
use std::fmt;

use uuid::Uuid;

use crate::board::{Board, CopperLayer, Track};
use crate::board_copper::BoardCopper;
use crate::footprint::Footprint;
use crate::geometry::polygon_contains;
use crate::geometry::{Geometry, Pt};
use crate::laid::{lay_drawn, Laying};
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::path_tidy::Anchor;
use crate::route::{Router, Start};
use crate::rules::{guessed_base, net_style, NetLimits};
use crate::shove::Shoved;

/// Corners nearer the last than this say nothing, millimetres.
const DISTINCT: f64 = 0.001;

/// `points` without those on top of the one before.
pub fn distinct_points(points: impl IntoIterator<Item = Pt>) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    for p in points {
        if out.last().is_none_or(|last| last.distance(p) > DISTINCT) {
            out.push(p);
        }
    }
    out
}

impl BoardCopper {
    /// The net of the pad or track at `at`, on whichever layer.
    pub fn net_at(&self, at: Pt) -> Option<usize> {
        let pad = self.pads.iter().position(|pad| pad.contains(at));
        let track = || {
            self.tracks.iter().position(|track| {
                track
                    .segments()
                    .into_iter()
                    .any(|(a, b)| Geometry::distance_to_segment(at, a, b) < 1e-3)
            })
        };
        let item = pad.or_else(|| track().map(|t| self.track_base() + t))?;
        self.net_of_group().get(&self.group[item]).copied()
    }

    /// Where its pads hold track ends, for tidying round
    /// ([`Board::tidy_tracks`]).
    pub fn pad_anchors(&self) -> Vec<Anchor> {
        let anchor = |pad: &crate::board_copper::PadSite| {
            // A rectangular pad reaches out to its corners.
            let reach = pad.corners.map_or(pad.radius, |corners| {
                corners
                    .iter()
                    .map(|c| c.distance(pad.center))
                    .fold(pad.radius, f64::max)
            });
            Anchor::disc(pad.center, reach)
        };
        self.pads.iter().map(anchor).collect()
    }
}

impl NetLimits {
    /// The width of a track drawn on net `net`: the net's, worked out from
    /// its class, current and the fab (see [`crate::rules`]); `board`'s own
    /// for a track on none.
    pub fn drawn_width(&self, net: Option<usize>, board: &Board) -> f64 {
        self.width(net)
            .unwrap_or_else(|| board.track_width.max(board.limits().track))
    }
}

impl Board {
    /// Put `laying` on the board: the copper it pushes aside moved first,
    /// then its own copper and records.
    pub fn put(&mut self, laying: &Laying) {
        self.apply_shove(&laying.shoved);
        self.tracks.extend(laying.tracks.iter().cloned());
        self.vias.extend(laying.vias.iter().cloned());
        self.routes.extend(laying.records().cloned());
        self.forget_pinned_routes();
    }

    /// Put a track drawn through `points` on the board: in place of the
    /// stretch between its ends, if both are on one track; with the copper
    /// it `shoved` aside; as the route `laying` laid it, or a plain track.
    /// The track's id.
    pub fn put_drawn(
        &mut self,
        (layer, width): (CopperLayer, f64),
        points: Vec<Pt>,
        laying: Option<&Laying>,
        shoved: Option<&Shoved>,
    ) -> Option<Uuid> {
        if let (Some(&from), Some(&to)) = (points.first(), points.last()) {
            self.replace_stretch(layer, from, to);
        }
        if let Some(shoved) = shoved {
            self.apply_shove(shoved);
        }
        match laying {
            Some(laying) => {
                self.put(laying);
                laying.route.tracks.first().copied()
            }
            None => {
                let track = Track::new(layer, width, points);
                let id = track.id;
                self.tracks.push(track);
                Some(id)
            }
        }
    }
}

/// A track [`draw_track`] put on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub track: Uuid,
    /// The net it joined, by name; `None` drawn in the open.
    pub net: Option<String>,
    pub width: f64,
}

/// Why a track wasn't drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawRefused {
    NoBoard,
    /// Fewer than two corners apart from each other.
    Short,
    /// The board has no such layer.
    NoLayer(CopperLayer),
    /// A corner off the board.
    OffBoard(Pt),
    /// Narrower than the fab makes.
    Narrow {
        least: f64,
    },
    /// Copper of another net, or a keep-out, in the way.
    Blocked {
        at: Pt,
        reason: String,
    },
}

impl fmt::Display for DrawRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = |p: &Pt| format!("({:.2}, {:.2})", p.x, p.y);
        match self {
            DrawRefused::NoBoard => write!(f, "There's no board"),
            DrawRefused::Short => write!(f, "A track needs two or more different points"),
            DrawRefused::NoLayer(layer) => {
                write!(f, "The board has no layer {}", String::from(*layer))
            }
            DrawRefused::OffBoard(p) => write!(f, "{} is off the board", place(p)),
            DrawRefused::Narrow { least } => {
                write!(f, "The board's maker needs tracks {least:.3} mm or wider")
            }
            DrawRefused::Blocked { at, reason } => write!(f, "{reason}, at {}", place(at)),
        }
    }
}

/// Draw a track through `points` on `layer`, on the net of the copper at
/// its first point (or its last, starting in the open), `width` wide or the
/// net's own width, and tidy round it. It goes where it's told: a piece too
/// close to other copper is refused, not bent round.
pub fn draw_track(
    drawing: &mut Drawing,
    footprints: &HashMap<String, Footprint>,
    layer: CopperLayer,
    points: &[Pt],
    width: Option<f64>,
) -> Result<Drawn, DrawRefused> {
    let page = drawing.board_page_index().ok_or(DrawRefused::NoBoard)?;
    let board = drawing.pages[page]
        .board
        .as_ref()
        .ok_or(DrawRefused::NoBoard)?;
    let points = distinct_points(points.iter().copied());
    fits(board, layer, &points, width)?;

    let router = Router::new(drawing, footprints).ok_or(DrawRefused::NoBoard)?;
    let start = start_of(&router, layer, &points);
    let width = width.unwrap_or_else(|| router.limits().drawn_width(start.net, board));
    clear(&router, start, (layer, width), &points)?;

    let netlist = Netlist::new(drawing);
    let net = start.net.and_then(|net| netlist.nets.get(net));
    let style = net.map(|net| net_style(drawing, &net.name, guessed_base(drawing, net)));
    let laying = lay_drawn(
        &router,
        start,
        (layer, style.unwrap_or_default(), width),
        Uuid::new_v4(),
        points.clone(),
    );
    let net = net.map(|net| net.name.clone());
    let anchors = router.copper().pad_anchors();
    let board = drawing.pages[page]
        .board
        .as_mut()
        .ok_or(DrawRefused::NoBoard)?;
    let track = board
        .put_drawn((layer, width), points, Some(&laying), None)
        .ok_or(DrawRefused::Short)?;
    board.tidy_tracks(&anchors, Some(&HashSet::from([track])));
    Ok(Drawn { track, net, width })
}

/// Whether `board` has room for a track through `points` at all: enough of
/// them, on a layer it has, on the board, and wide enough to make.
fn fits(
    board: &Board,
    layer: CopperLayer,
    points: &[Pt],
    width: Option<f64>,
) -> Result<(), DrawRefused> {
    if points.len() < 2 {
        return Err(DrawRefused::Short);
    }
    if !board.layers().contains(&layer) {
        return Err(DrawRefused::NoLayer(layer));
    }
    let off = |p: &&Pt| !polygon_contains(&board.outline, **p);
    if let Some(p) = points.iter().find(off) {
        return Err(DrawRefused::OffBoard(*p));
    }
    let least = board.limits().track;
    if width.is_some_and(|width| width < least - 1e-9) {
        return Err(DrawRefused::Narrow { least });
    }
    Ok(())
}

/// What the track takes its net from: its first point's copper, or its
/// last's when it starts in the open.
fn start_of(router: &Router, layer: CopperLayer, points: &[Pt]) -> Start {
    let ends = [points.first(), points.last()];
    let mut starts = ends
        .into_iter()
        .flatten()
        .map(|&p| router.start_at(p, layer));
    starts.find(|s| s.group.is_some()).unwrap_or_default()
}

/// Refuse the track if any piece is too close to other copper.
fn clear(
    router: &Router,
    start: Start,
    (layer, width): (CopperLayer, f64),
    points: &[Pt],
) -> Result<(), DrawRefused> {
    let (from, to) = (points[0], points[points.len() - 1]);
    match router.in_the_way(start, layer, width / 2.0, from, &points[1..], to) {
        None => Ok(()),
        Some(clash) => Err(DrawRefused::Blocked {
            at: router.index().shapes[clash.shape].bounds.center(),
            reason: router.reason(&clash),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_on_top_of_the_last_are_dropped() {
        let at = |x: f64| Pt::new(x, 0.0);
        let points = [at(0.0), at(0.0005), at(1.0), at(1.0), at(2.0)];
        assert_eq!(distinct_points(points), [at(0.0), at(1.0), at(2.0)]);
    }

    #[test]
    fn a_plain_track_and_the_stretch_it_replaces() {
        let points =
            |list: &[(f64, f64)]| -> Vec<Pt> { list.iter().map(|&(x, y)| Pt::new(x, y)).collect() };
        let top = (CopperLayer::Top, 0.25);
        let mut board = Board::default();
        let line = points(&[(0.0, 0.0), (10.0, 0.0)]);
        let first = board.put_drawn(top, line, None, None);
        assert_eq!(first, Some(board.tracks[0].id));
        let round = points(&[(2.0, 0.0), (2.0, 5.0), (8.0, 5.0), (8.0, 0.0)]);
        board.put_drawn(top, round.clone(), None, None);
        let drawn: Vec<_> = board.tracks.iter().map(|t| t.points.clone()).collect();
        let ends = [
            points(&[(0.0, 0.0), (2.0, 0.0)]),
            points(&[(8.0, 0.0), (10.0, 0.0)]),
        ];
        assert_eq!(drawn, [ends[0].clone(), ends[1].clone(), round]);
        assert!(board.routes.is_empty());
    }
}
