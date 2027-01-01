//! The board's edge as it's saved: its outline and the holes cut in it
//! ([`Cutout`]), each kept twice, as straight sides and, where it has curves,
//! as [`Corner`]s whose sides may be arcs.
//!
//! The straight sides are what counts. The curves are believed only while they
//! flatten to those ([`corners_of`]): an eCad from before there were any can
//! change an outline and keep curves that are no longer its.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::arc_path::{ArcPath, Piece};
use crate::board::Board;
use crate::board_shape::BoardShape;
use crate::geometry::Pt;

/// The most a curve's straight sides stray from it, millimetres.
pub const WITHIN: f64 = 0.01;

/// How near the saved sides must be to the curves' own, millimetres.
const SAME: f64 = 1e-6;

/// A bend this slight is straight.
const STRAIGHT: f64 = 1e-9;

/// A corner, and how the side on to the next one bends. Saved as `[x, y]`, or
/// `[x, y, bend]`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Corner {
    pub at: Pt,
    /// The tangent of a quarter of the angle the side turns through: 0 is
    /// straight, 1 half a circle, more than 0 anticlockwise. It's the bulge
    /// of a DXF polyline.
    pub bend: f64,
}

impl Corner {
    /// A corner with a straight side on from it.
    pub fn sharp(at: Pt) -> Self {
        Self { at, bend: 0.0 }
    }

    fn bends(&self) -> bool {
        self.bend.abs() > STRAIGHT
    }
}

impl Serialize for Corner {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.bends() {
            [self.at.x, self.at.y, self.bend].serialize(serializer)
        } else {
            [self.at.x, self.at.y].serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for Corner {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Vec::<f64>::deserialize(deserializer)?[..] {
            [x, y] => Ok(Self::sharp(Pt::new(x, y))),
            [x, y, bend] => Ok(Self {
                at: Pt::new(x, y),
                bend,
            }),
            _ => Err(D::Error::custom("a corner is [x, y] or [x, y, bend]")),
        }
    }
}

/// A hole cut in the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cutout {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    /// What it's for ("Display"); may be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Its straight sides' corners, board millimetres.
    pub outline: Vec<Pt>,
    /// Its corners with their curves; empty when it has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape: Vec<Corner>,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

impl Cutout {
    /// A hole with straight sides through `outline`.
    pub fn new(outline: Vec<Pt>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: String::new(),
            outline,
            shape: Vec::new(),
            extra: Default::default(),
        }
    }

    /// Whether it has an inside.
    pub fn is_area(&self) -> bool {
        self.outline.len() >= 3
    }

    /// "the cut-out “Display”", or "a cut-out".
    pub fn title(&self) -> String {
        if self.name.trim().is_empty() {
            "a cut-out".into()
        } else {
            format!("the cut-out “{}”", self.name.trim())
        }
    }

    /// Its corners, with its curves.
    pub fn corners(&self) -> Vec<Corner> {
        corners_of(&self.outline, &self.shape)
    }

    /// Change its corners, curves and straight sides together.
    pub fn set_corners(&mut self, corners: Vec<Corner>) {
        (self.outline, self.shape) = saved(corners);
    }
}

impl Board {
    /// The area it covers, in straight sides: what routing and checks go by.
    pub fn area(&self) -> BoardShape {
        BoardShape {
            outline: self.outline.clone(),
            holes: self
                .cutouts
                .iter()
                .filter(|c| c.is_area())
                .map(|c| c.outline.clone())
                .collect(),
        }
    }

    /// The outline's corners, with its curves.
    pub fn corners(&self) -> Vec<Corner> {
        corners_of(&self.outline, &self.shape)
    }

    /// Change the outline's corners, curves and straight sides together.
    pub fn set_corners(&mut self, corners: Vec<Corner>) {
        (self.outline, self.shape) = saved(corners);
    }

    /// Its edges as they're cut, arcs as arcs: the outline, then each hole.
    /// Each ends where it starts.
    pub fn edge_paths(&self) -> Vec<ArcPath> {
        let holes = self.cutouts.iter().filter(|c| c.is_area());
        std::iter::once(self.corners())
            .chain(holes.map(Cutout::corners))
            .filter_map(|corners| path(&corners))
            .collect()
    }
}

/// `corners` as they're saved: their straight sides, and themselves if any bends.
fn saved(corners: Vec<Corner>) -> (Vec<Pt>, Vec<Corner>) {
    let outline = flat(&corners);
    let curved = corners.iter().any(Corner::bends);
    (outline, if curved { corners } else { Vec::new() })
}

/// The corners of an edge saved as `outline` and `shape`: `shape` while it's
/// still `outline`'s, else `outline`'s own.
fn corners_of(outline: &[Pt], shape: &[Corner]) -> Vec<Corner> {
    if !shape.is_empty() {
        let sides = flat(shape);
        let same = sides.len() == outline.len()
            && sides
                .iter()
                .zip(outline)
                .all(|(a, b)| a.distance(*b) < SAME);
        if same {
            return shape.to_vec();
        }
    }
    outline.iter().map(|p| Corner::sharp(*p)).collect()
}

/// The closed ring through `corners` in straight sides, each arc's within
/// [`WITHIN`] of it.
fn flat(corners: &[Corner]) -> Vec<Pt> {
    let mut out = Vec::new();
    for (i, corner) in corners.iter().enumerate() {
        out.push(corner.at);
        let Some(arc) = Bow::of(*corner, corners[(i + 1) % corners.len()].at) else {
            continue;
        };
        let step = 2.0 * (1.0 - (WITHIN / arc.radius).min(1.0)).acos();
        // A hair less, so a count that comes out whole isn't one more or
        // less on another machine.
        let steps = ((arc.sweep.abs() / step) - 1e-6).ceil().max(1.0) as usize;
        out.extend((1..steps).map(|k| arc.at(k as f64 / steps as f64)));
    }
    out
}

/// The closed path round `corners`, no arc more than half a turn.
fn path(corners: &[Corner]) -> Option<ArcPath> {
    let start = corners.first()?.at;
    let mut pieces = Vec::new();
    for (i, corner) in corners.iter().enumerate() {
        let end = corners[(i + 1) % corners.len()].at;
        let Some(arc) = Bow::of(*corner, end) else {
            pieces.push(Piece::Line(end));
            continue;
        };
        let piece = |end| Piece::Arc {
            end,
            center: arc.centre,
            anticlockwise: arc.sweep > 0.0,
        };
        if arc.sweep.abs() > std::f64::consts::PI + 1e-9 {
            pieces.push(piece(arc.at(0.5)));
        }
        pieces.push(piece(end));
    }
    (corners.len() >= 2).then_some(ArcPath { start, pieces })
}

/// A side that's an arc.
struct Bow {
    centre: Pt,
    radius: f64,
    /// Where it starts, radians anticlockwise from +x, and how far it turns,
    /// less than 0 clockwise.
    from: f64,
    sweep: f64,
}

impl Bow {
    /// The arc from `corner` to `end`; `None` if it's straight or no length.
    fn of(corner: Corner, end: Pt) -> Option<Self> {
        let chord = end - corner.at;
        if !corner.bends() || chord.length() < STRAIGHT {
            return None;
        }
        // The centre is square off the chord's middle, to the left of an
        // anticlockwise arc of less than half a turn.
        let off = (1.0 - corner.bend * corner.bend) / (4.0 * corner.bend);
        let centre = corner.at + chord * 0.5 + Pt::new(-chord.y, chord.x) * off;
        Some(Self {
            centre,
            radius: centre.distance(corner.at),
            from: (corner.at - centre).angle(),
            sweep: 4.0 * corner.bend.atan(),
        })
    }

    /// The point `t` of the way along it.
    fn at(&self, t: f64) -> Pt {
        self.centre + Pt::polar(self.radius, self.from + self.sweep * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board_shape::ring_sides;

    fn corner(x: f64, y: f64, bend: f64) -> Corner {
        Corner {
            at: Pt::new(x, y),
            bend,
        }
    }

    #[test]
    fn an_arc_flattens_on_its_circle_and_turns_the_way_it_bends() {
        // Half a circle under the x axis, anticlockwise from left to right.
        let ring = flat(&[corner(-5.0, 0.0, 1.0), corner(5.0, 0.0, 0.0)]);
        assert!(ring.len() > 10);
        assert!(ring.iter().all(|p| (p.length() - 5.0).abs() < 1e-9));
        assert!(ring.iter().all(|p| p.y < 1e-9));
        for (a, b) in ring_sides(&ring[..ring.len() - 1]).take(ring.len() - 2) {
            assert!(5.0 - ((a + b) * 0.5).length() <= WITHIN + 1e-9);
        }
        // A quarter, the other way: over the chord.
        let quarter = (std::f64::consts::PI / 8.0).tan();
        let ring = flat(&[corner(-5.0, 0.0, -quarter), corner(5.0, 0.0, 0.0)]);
        assert!(ring.iter().all(|p| p.y > -1e-9));
    }

    #[test]
    fn a_circle_is_two_corners_and_cut_in_halves() {
        let circle = [corner(-5.0, 0.0, 1.0), corner(5.0, 0.0, 1.0)];
        let path = path(&circle).unwrap();
        assert_eq!(path.pieces.len(), 2);
        assert_eq!(path.pieces[1].end(), path.start);
        // Three quarters of a turn is cut in two.
        let most = (3.0 * std::f64::consts::PI / 8.0).tan();
        let path = super::path(&[corner(0.0, 0.0, most), corner(5.0, 0.0, 0.0)]).unwrap();
        assert_eq!(path.pieces.len(), 3);
    }

    #[test]
    fn curves_count_only_while_they_are_the_outlines() {
        let mut board = Board::default();
        let round = vec![corner(0.0, 0.0, 1.0), corner(10.0, 0.0, 1.0)];
        board.set_corners(round.clone());
        assert_eq!(board.corners(), round);
        // What an eCad that knows no curves does.
        board.outline[3] = Pt::new(40.0, 40.0);
        assert_eq!(board.corners().len(), board.outline.len());
        assert!(board.corners().iter().all(|c| c.bend == 0.0));
        // Straight sides alone save no curves.
        board.set_corners(vec![
            corner(0.0, 0.0, 0.0),
            corner(5.0, 0.0, 0.0),
            corner(5.0, 5.0, 0.0),
        ]);
        assert!(board.shape.is_empty() && board.outline.len() == 3);
    }
}
