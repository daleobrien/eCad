use super::hull::{room, walk_round, Walk};
use crate::geometry::{Geometry, Pt};

/// Whether `a`–`b` is level, upright or at 45°.
fn octagonal(a: Pt, b: Pt) -> bool {
    let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    dx < 1e-9 || dy < 1e-9 || (dx - dy).abs() < 1e-9
}

#[test]
fn the_room_is_octagonal_and_far_enough() {
    let r = 0.46;
    for (a, b) in [
        (Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)),
        (Pt::new(0.0, 0.0), Pt::new(0.0, -4.0)),
        (Pt::new(1.0, 1.0), Pt::new(4.0, 4.0)),
        (Pt::new(2.0, 2.0), Pt::new(2.0, 2.0)),
    ] {
        let room = room(a, b, r);
        assert!(room.len() >= 8, "{room:?}");
        for (i, &p) in room.iter().enumerate() {
            let q = room[(i + 1) % room.len()];
            assert!(octagonal(p, q), "{p:?} {q:?}");
            assert!(Geometry::distance_to_segment(p, a, b) >= r - 1e-9);
        }
        // Counter-clockwise.
        let area: f64 = (0..room.len())
            .map(|i| {
                let (p, q) = (room[i], room[(i + 1) % room.len()]);
                p.x * q.y - q.x * p.y
            })
            .sum();
        assert!(area > 0.0);
    }
}

#[test]
fn a_track_walks_round_on_its_own_side() {
    let piece = (Pt::new(20.0, 24.8), Pt::new(40.0, 24.8));
    let room = room(piece.0, piece.1, 0.46);
    for (y, side) in [(25.0, 1.0), (24.6, -1.0)] {
        let line = [Pt::new(10.0, y), Pt::new(50.0, y)];
        let Walk::Round(points) = walk_round(&line, &room, piece) else {
            panic!("no walk at {y}");
        };
        assert_eq!(points[0], line[0]);
        assert_eq!(*points.last().unwrap(), line[1]);
        for w in points.windows(2) {
            assert!(octagonal(w[0], w[1]), "{:?}", w);
            // Clear of the piece, on the side the track was on.
            let middle = w[0] + (w[1] - w[0]) * 0.5;
            assert!((middle.y - 24.8) * side > 0.0, "{points:?}");
        }
        let low = points
            .iter()
            .map(|p| (p.y - 24.8).abs())
            .fold(0.0, f64::max);
        assert!((low - 0.46).abs() < 1e-6, "{points:?}");
    }
    // Far away: clear.
    let line = [Pt::new(10.0, 30.0), Pt::new(50.0, 30.0)];
    assert_eq!(walk_round(&line, &room, piece), Walk::Clear);
}

#[test]
fn a_crossing_or_an_end_inside_is_named() {
    let piece = (Pt::new(20.0, 25.0), Pt::new(40.0, 25.0));
    let room = room(piece.0, piece.1, 0.46);
    let across = [Pt::new(30.0, 20.0), Pt::new(30.0, 30.0)];
    assert_eq!(walk_round(&across, &room, piece), Walk::Crosses);
    let inside = [Pt::new(30.0, 25.2), Pt::new(30.0, 30.0)];
    assert_eq!(walk_round(&inside, &room, piece), Walk::EndInside(0));
    let back = [Pt::new(30.0, 30.0), Pt::new(30.0, 25.2)];
    assert_eq!(walk_round(&back, &room, piece), Walk::EndInside(1));
}
