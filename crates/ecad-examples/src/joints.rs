//! The last touch to a routed board: a track that joins another at less than
//! a right angle, which Check calls an acid trap, is squared off to meet it
//! straight on. The new piece stays inside the corner the two made.

use ecad_core::board::Track;
use ecad_core::geometry::Pt;

/// How far back along the track it turns off, millimetres.
const BACK: f64 = 0.6;

/// Square off the joints that are too sharp.
pub fn square(tracks: &mut [Track]) {
    // Each change moves one end, and never makes a new sharp joint there.
    for _ in 0..tracks.len() {
        let Some((track, end, points)) = first_sharp(tracks) else {
            return;
        };
        let was = &mut tracks[track].points;
        if end {
            was.pop();
            was.extend(points);
        } else {
            was.remove(0);
            for point in points {
                was.insert(0, point);
            }
        }
    }
}

/// A track ending sharply on another: which, whether it's its last point,
/// and the points to put in place of that end, the end itself last.
fn first_sharp(tracks: &[Track]) -> Option<(usize, bool, [Pt; 2])> {
    for (n, track) in tracks.iter().enumerate() {
        let count = track.points.len();
        if count < 2 {
            continue;
        }
        for (end, at, from) in [
            (true, track.points[count - 1], track.points[count - 2]),
            (false, track.points[0], track.points[1]),
        ] {
            let others = tracks.iter().enumerate();
            for (_, other) in others.filter(|(m, o)| *m != n && o.layer == track.layer) {
                for pair in other.points.windows(2) {
                    let [a, b] = [pair[0], pair[1]];
                    // At one of its corners, or part way along.
                    if a.distance(at) + at.distance(b) > a.distance(b) + 0.001 {
                        continue;
                    }
                    for there in [a, b] {
                        if there.distance(at) < 0.001 {
                            continue;
                        }
                        if let Some(points) = squared(at, from, there) {
                            return Some((n, end, points));
                        }
                    }
                }
            }
        }
    }
    None
}

/// Where a track coming from `from` to `at` should turn off, and land, on the
/// one from `at` to `along`, if they're too sharp and long enough.
fn squared(at: Pt, from: Pt, along: Pt) -> Option<[Pt; 2]> {
    let (long, other) = (at.distance(from), at.distance(along));
    let toward = (from - at) * (1.0 / long);
    let on = (along - at) * (1.0 / other);
    let cos = toward.x * on.x + toward.y * on.y;
    // A right angle is fine, and so is lying along it.
    if !(0.02..0.999).contains(&cos) {
        return None;
    }
    let back = BACK.min(long * 0.8).min(other / cos * 0.8);
    Some([at + toward * back, at + on * (back * cos)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sharp_joint_is_squared_off() {
        let at = Pt::new(0.0, 0.0);
        let [turn, land] = squared(at, Pt::new(5.0, 5.0), Pt::new(9.0, 0.0)).unwrap();
        // It lands on the other track, straight under where it turned off.
        assert!(land.y.abs() < 1e-9 && (land.x - turn.x).abs() < 1e-9);
        assert!(turn.y > 0.3);
    }

    #[test]
    fn a_track_that_joins_part_way_along_is_squared_off() {
        use ecad_core::CopperLayer::Top;
        let across = [Pt::new(-9.0, 0.0), Pt::new(9.0, 0.0)];
        let joins = [Pt::new(5.0, 5.0), Pt::new(0.0, 0.0)];
        let track = |points: [Pt; 2]| Track::new(Top, 0.25, points.to_vec());
        let mut tracks = [track(across), track(joins)];
        square(&mut tracks);
        assert_eq!(tracks[0].points, across);
        let [_, turn, land] = tracks[1].points[..] else {
            panic!()
        };
        assert!(land.y.abs() < 1e-9 && (land.x - turn.x).abs() < 1e-9);
    }

    #[test]
    fn a_square_joint_is_left() {
        let at = Pt::new(0.0, 0.0);
        assert_eq!(squared(at, Pt::new(0.0, 5.0), Pt::new(9.0, 0.0)), None);
        assert_eq!(squared(at, Pt::new(-5.0, 5.0), Pt::new(9.0, 0.0)), None);
    }
}
