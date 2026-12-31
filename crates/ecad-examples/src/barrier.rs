//! Whether a mains board keeps its two sides apart: all the copper joined to
//! the nets a recipe names after `apart`, and all the rest. Check knows only
//! the gap that stops a spark between two nets, a millimetre or two; this is
//! the room that keeps someone touching the other side safe.
//!
//! It's measured flat, as if every layer were one, so it's never more than
//! the real gap. It knows nothing of the parts across it, or of slots.

use ecad_core::board_copper::{BoardCopper, PadSite};
use ecad_core::geometry::{polygon_contains, segment_distance, Pt};
use ecad_core::model::Drawing;
use ecad_core::netlist::Netlist;
use ecad_core::{footprints, pour};
use ecad_library::library_folder;

use crate::recipe::Apart;

/// A piece of copper: a line so thick, or what's inside a ring.
struct Piece {
    points: Vec<Pt>,
    radius: f64,
    ring: bool,
}

impl Piece {
    fn line(points: Vec<Pt>, width: f64) -> Piece {
        Piece {
            points,
            radius: width / 2.0,
            ring: false,
        }
    }

    fn ring(points: Vec<Pt>) -> Piece {
        Piece {
            points,
            radius: 0.0,
            ring: true,
        }
    }

    fn pad(pad: &PadSite) -> Piece {
        match pad.edges() {
            Some(edges) => Piece::ring(edges.to_vec()),
            None => Piece::line(vec![pad.center], 2.0 * pad.radius),
        }
    }

    fn edges(&self) -> impl Iterator<Item = (Pt, Pt)> + '_ {
        let count = self.points.len();
        let edges = if self.ring || count == 1 {
            count
        } else {
            count - 1
        };
        (0..edges).map(move |n| (self.points[n], self.points[(n + 1) % count]))
    }

    fn distance(&self, other: &Piece) -> f64 {
        let holds = |a: &Piece, b: &Piece| a.ring && polygon_contains(&a.points, b.points[0]);
        if holds(self, other) || holds(other, self) {
            return 0.0;
        }
        let mut least = f64::MAX;
        for (a, b) in self.edges() {
            for (c, d) in other.edges() {
                least = least.min(segment_distance(a, b, c, d));
            }
        }
        (least - self.radius - other.radius).max(0.0)
    }
}

/// What's wrong: where the two sides are nearer than they should be, or a
/// net that isn't there.
pub fn problems(drawing: &Drawing, apart: &Apart) -> Vec<String> {
    let prints = footprints::for_board(drawing, Some(&library_folder()));
    let netlist = Netlist::new(drawing);
    let fills = pour::fill_board(drawing, &prints);
    let copper = BoardCopper::with_fills(drawing, &prints, Some(&fills));
    let mut wrong = Vec::new();
    let mut nets = Vec::new();
    for name in &apart.nets {
        match netlist.nets.iter().position(|net| net.name == *name) {
            Some(net) => nets.push(net),
            None => wrong.push(format!("no net {name} to keep apart")),
        }
    }
    let far = |net: Option<usize>| net.is_some_and(|net| nets.contains(&net));

    // Whatever a pad of theirs is joined to is on their side.
    let pads = copper.pads.iter().enumerate();
    let theirs = pads.filter(|(_, pad)| far(pad.net));
    let groups: Vec<usize> = theirs.map(|(n, _)| copper.group[n]).collect();
    let (mut one, mut other) = (Vec::new(), Vec::new());
    let mut add = |theirs: bool, piece: Piece| {
        if theirs {
            one.push(piece);
        } else {
            other.push(piece);
        }
    };
    let joined = |n: usize| groups.contains(&copper.group[n]);
    for (n, pad) in copper.pads.iter().enumerate() {
        if !pad.unplated {
            add(joined(n), Piece::pad(pad));
        }
    }
    let first = copper.pads.len();
    for (n, track) in copper.tracks.iter().enumerate() {
        let line = Piece::line(track.points.clone(), track.width);
        add(joined(first + n), line);
    }
    let first = first + copper.tracks.len();
    for (n, via) in copper.vias.iter().enumerate() {
        add(joined(first + n), Piece::line(vec![via.at], via.diameter));
    }
    for fill in &fills {
        for outline in fill.shapes.iter().filter_map(|shape| shape.first()) {
            add(far(fill.net), Piece::ring(outline.clone()));
        }
    }

    let gaps = one.iter().flat_map(|a| {
        let near = other.iter().map(move |b| (a.distance(b), a.points[0]));
        near.min_by(|a, b| a.0.total_cmp(&b.0))
    });
    if let Some((gap, at)) = gaps.min_by(|a, b| a.0.total_cmp(&b.0)) {
        // A hair for rounding.
        if gap < apart.gap - 1e-6 {
            wrong.push(format!(
                "{} is {gap:.2} mm from the other side, not {} mm, near {:.1}, {:.1}",
                apart.nets.join(", "),
                apart.gap,
                at.x,
                at.y
            ));
        }
    }
    wrong
}

#[cfg(test)]
mod tests {
    use ecad_core::board::{Track, Via};
    use ecad_core::CopperLayer;

    use super::*;
    use crate::{draw, recipe};

    /// Two terminal blocks, 20 mm between their middles, one on each side.
    fn board(more: &str) -> (Drawing, Apart) {
        let text = format!(
            "title T\nboard 60 30\n{more}\napart 8 L N\ngroup G\n\
             J1 screw2 @ 15 15 r1 : L N\nJ2 screw2 @ 45 15 r1 : 5V GND\n"
        );
        let mut recipe = recipe::parse("t", &text).unwrap();
        let drawing = draw::unrouted(&recipe, 0).unwrap();
        (drawing, recipe.apart.take().unwrap())
    }

    fn lay(drawing: &mut Drawing, track: Track) {
        let mut boards = drawing.pages.iter_mut().filter_map(|p| p.board.as_mut());
        boards.next().unwrap().tracks.push(track);
    }

    #[test]
    fn a_pour_a_track_or_a_via_over_the_barrier_is_found() {
        let (drawing, apart) = board("ground 40 0 20 30");
        assert_eq!(problems(&drawing, &apart), [""; 0]);

        // The ground all over the board comes right up to the mains.
        let (all_over, apart) = board("");
        assert_eq!(problems(&all_over, &apart).len(), 1);

        // On either layer, and joined to nothing.
        for layer in [CopperLayer::Top, CopperLayer::Bottom] {
            let mut crossed = drawing.clone();
            let points = vec![Pt::new(20.0, 15.0), Pt::new(38.0, 15.0)];
            lay(&mut crossed, Track::new(layer, 0.2, points));
            assert_eq!(problems(&crossed, &apart).len(), 1);
        }

        let mut crossed = drawing.clone();
        let mut boards = crossed.pages.iter_mut().filter_map(|p| p.board.as_mut());
        let via = serde_json::json!({ "at": Pt::new(20.0, 15.0) });
        let via: Via = serde_json::from_value(via).unwrap();
        boards.next().unwrap().vias.push(via);
        assert_eq!(problems(&crossed, &apart).len(), 1);
    }

    #[test]
    fn a_track_from_the_mains_is_on_its_side() {
        let (mut drawing, apart) = board("ground 40 0 20 30");
        let copper = BoardCopper::new(
            &drawing,
            &footprints::for_board(&drawing, Some(&library_folder())),
        );
        let netlist = Netlist::new(&drawing);
        let pad = copper.pads.iter().find(|pad| {
            let net = pad.net.map(|net| netlist.nets[net].name.as_str());
            net == Some("L")
        });
        let from = pad.unwrap().center;
        let to = |x: f64| vec![from, Pt::new(x, from.y)];
        let mut near = drawing.clone();
        lay(&mut near, Track::new(CopperLayer::Top, 1.0, to(28.0)));
        assert_eq!(problems(&near, &apart), [""; 0]);
        lay(&mut drawing, Track::new(CopperLayer::Top, 1.0, to(36.0)));
        assert_eq!(problems(&drawing, &apart).len(), 1);
    }

    #[test]
    fn a_net_that_isnt_there_is_said() {
        let (drawing, mut apart) = board("ground 40 0 20 30");
        apart.nets.push("LIVE".into());
        assert_eq!(problems(&drawing, &apart), ["no net LIVE to keep apart"]);
    }
}
