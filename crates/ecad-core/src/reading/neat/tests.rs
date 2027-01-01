use super::{neatness, Neatness};
use crate::board::{CopperLayer, Track};
use crate::board_copper::BoardCopper;
use crate::geometry::Pt;

/// Copper of nothing but `tracks`, each its own net.
fn copper(tracks: Vec<Vec<Pt>>) -> BoardCopper {
    let tracks: Vec<Track> = tracks
        .into_iter()
        .map(|points| Track::new(CopperLayer::Top, 0.2, points))
        .collect();
    BoardCopper {
        pads: Vec::new(),
        group: (0..tracks.len()).collect(),
        tracks,
        vias: Vec::new(),
        via_nets: Vec::new(),
        zone_nets: Vec::new(),
        keepouts: Vec::new(),
        vias_in_pads: true,
    }
}

fn neat(tracks: &[Vec<Pt>]) -> Neatness {
    neatness(&copper(tracks.to_vec()))
}

/// The terms that aren't about what's beside a track, for one on its own.
fn on_its_own(neat: Neatness) -> f64 {
    neat.sum() - neat.alone
}

/// Four tracks 0.5 apart going level then up at 45°, each corner as far along
/// as `corner` says.
fn bus(corner: impl Fn(usize) -> f64) -> Vec<Vec<Pt>> {
    (0..4)
        .map(|i| {
            let (x, y) = (corner(i), i as f64 * 0.5);
            vec![
                Pt::new(0.0, y),
                Pt::new(10.0 + x, y),
                Pt::new(20.0 + x, y + 10.0),
            ]
        })
        .collect()
}

/// Corners on the line that halves the turn: back by p·tan 22.5° for each.
fn in_line(i: usize) -> f64 {
    -(i as f64) * 0.5 * 22.5_f64.to_radians().tan()
}

#[test]
fn a_bus_is_neatest_with_its_corners_in_line() {
    let lined = neat(&bus(in_line));
    let above = neat(&bus(|_| 0.0));
    let scattered = neat(&bus(|i| [0.0, 1.9, -1.2, 1.0][i]));
    assert!(on_its_own(lined) < 0.01, "{lined:?}");
    assert!(lined.alone < 0.05, "{lined:?}");
    assert!(lined.sum() < above.sum(), "{above:?}");
    assert!(above.sum() < scattered.sum(), "{scattered:?}");
}

#[test]
fn a_track_that_turns_off_alone_isnt_together() {
    let mut tracks = bus(in_line);
    tracks[3] = vec![Pt::new(0.0, 1.5), Pt::new(20.0, 1.5)];
    tracks[2] = vec![Pt::new(0.0, 1.0), Pt::new(9.0, 1.0), Pt::new(9.0, -9.0)];
    tracks.truncate(4);
    let tracks = [tracks[2].clone(), tracks[3].clone()];
    assert!(neat(&tracks).together > 0.0);
}

#[test]
fn a_track_in_the_middle_is_neater_than_one_to_the_side() {
    let level = |y: f64| vec![Pt::new(0.0, y), Pt::new(10.0, y)];
    let middle = neat(&[level(0.0), level(0.7), level(1.4)]);
    let side = neat(&[level(0.0), level(0.5), level(1.4)]);
    assert!(middle.sum() < 1e-9, "{middle:?}");
    assert!(side.even > 0.0, "{side:?}");
}

#[test]
fn a_staircase_is_less_calm_than_one_slope() {
    let slope = vec![
        Pt::new(0.0, 0.0),
        Pt::new(4.0, 0.0),
        Pt::new(8.0, 4.0),
        Pt::new(12.0, 4.0),
    ];
    let mut stairs = vec![Pt::new(0.0, 0.0)];
    for i in 0..4 {
        let (x, y) = (i as f64 * 3.0, i as f64);
        stairs.push(Pt::new(x + 2.0, y));
        stairs.push(Pt::new(x + 3.0, y + 1.0));
    }
    assert!(neat(&[slope]).calm < neat(&[stairs]).calm);
}

/// `tracks` with `change` made to every point.
fn moved(tracks: &[Vec<Pt>], change: impl Fn(Pt) -> Pt) -> Vec<Vec<Pt>> {
    let one = |t: &Vec<Pt>| t.iter().map(|&p| change(p)).collect();
    tracks.iter().map(one).collect()
}

#[test]
fn turning_or_mirroring_the_board_changes_nothing() {
    // Odd figures, so that no gap is just at the end of its reach.
    let mut tracks = bus(|i| [0.013, 1.917, -1.231, 1.043][i]);
    tracks.push(vec![Pt::new(0.017, 2.63), Pt::new(9.071, 2.63)]);
    let as_is = neat(&tracks);
    let turned = moved(&tracks, |p| p.rotated(1.1, Pt::new(3.0, 4.0)));
    let mirrored = moved(&tracks, |p| Pt::new(-p.x, p.y));
    let backwards: Vec<Vec<Pt>> = tracks
        .iter()
        .map(|t| t.iter().rev().copied().collect())
        .collect();
    for other in [turned, mirrored, backwards] {
        let other = neat(&other);
        assert!(
            (other.sum() - as_is.sum()).abs() < 1e-6,
            "{as_is:?} {other:?}"
        );
    }
}

#[test]
fn a_track_kept_in_pieces_reads_as_one() {
    let whole = bus(|i| [0.0, 1.9, -1.2, 1.0][i]);
    let mut pieces = copper(whole.clone());
    // Each piece its own track, on its track's net, some the other way round.
    let (mut tracks, mut group) = (Vec::new(), Vec::new());
    for (g, track) in pieces.tracks.iter().enumerate() {
        for (i, (a, b)) in track.segments().into_iter().enumerate() {
            let points = if i == 1 { vec![b, a] } else { vec![a, b] };
            tracks.push(Track::new(CopperLayer::Top, 0.2, points));
            group.push(g);
        }
    }
    (pieces.tracks, pieces.group) = (tracks, group);
    let (a, b) = (neat(&whole), neatness(&pieces));
    assert!((a.sum() - b.sum()).abs() < 1e-9, "{a:?} {b:?}");
}

/// Level, then up, the corner rounded to `radius` in `pieces` straight ones.
fn rounded(radius: f64, pieces: u32) -> Vec<Pt> {
    let mut points = vec![Pt::new(0.0, 0.0)];
    for i in 0..=pieces {
        let angle = f64::from(i) * 90.0_f64.to_radians() / f64::from(pieces);
        let from = Pt::new(10.0 - radius, radius);
        points.push(from + Pt::new(angle.sin(), -angle.cos()) * radius);
    }
    points.push(Pt::new(10.0, 10.0));
    points
}

#[test]
fn a_rounded_corner_reads_as_the_corner() {
    let sharp = [Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), Pt::new(10.0, 10.0)];
    // As KiCad's come in: a wide one in fine pieces, a small one in two.
    for points in [rounded(1.0, 9), rounded(0.3, 2), rounded(0.3, 1)] {
        let read = super::without_arcs(&points);
        assert_eq!(read.len(), 3, "{read:?}");
        assert!(read[1].distance(sharp[1]) < 0.05, "{read:?}");
        assert!(on_its_own(neat(&[points])) < 1e-9);
    }
}

#[test]
fn a_jog_there_and_back_isnt_a_rounded_corner() {
    let jog = vec![
        Pt::new(0.0, 0.0),
        Pt::new(5.0, 0.0),
        Pt::new(5.3, 0.3),
        Pt::new(10.0, 0.3),
    ];
    assert!(neat(&[jog]).calm > 0.0);
}

#[test]
fn a_track_along_its_pads_axis_leaves_it_neater_than_one_at_an_angle() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/kicad/crossed.kicad_pcb"
    );
    let text = std::fs::read_to_string(path).expect("the fixture");
    let import = crate::kicad::import_board(&text, "crossed").expect("it imports");
    let exits = |way: Pt| {
        let mut drawing = import.drawing.clone();
        let page = drawing.board_page_index().unwrap();
        let pad = BoardCopper::new(&drawing, &import.footprints).pads[0].center;
        let track = Track::new(CopperLayer::Top, 0.2, vec![pad, pad + way]);
        drawing.pages[page].board.as_mut().unwrap().tracks = vec![track];
        neatness(&BoardCopper::new(&drawing, &import.footprints)).exits
    };
    assert!(exits(Pt::new(3.0, 0.0)) < 1e-9);
    assert!(exits(Pt::new(3.0, 3.0)) > exits(Pt::new(3.0, 1.0)));
}

#[test]
fn a_track_is_neatest_leaving_by_the_middle_of_a_side() {
    let sides = (Pt::new(1.6, 0.0), Pt::new(0.0, 0.8));
    let right = Pt::new(1.0, 0.0);
    let off = |at: Pt, way: Pt| super::off_middle(at, way.unit().unwrap(), sides);
    assert!(off(Pt::ORIGIN, right) < 1e-9);
    assert!((off(Pt::new(0.0, 0.2), right) - 0.5).abs() < 1e-9);
    assert!((off(Pt::new(0.3, -0.2), -right) - 0.5).abs() < 1e-9);
    // From the middle at 45° it crosses the long side, half way to its end.
    assert!((off(Pt::ORIGIN, Pt::new(1.0, 1.0)) - 0.5).abs() < 1e-9);
    // The pad turned, the same.
    let turned = (Pt::new(0.0, 1.6), Pt::new(-0.8, 0.0));
    let up = Pt::new(0.0, 1.0);
    assert!((super::off_middle(Pt::new(-0.2, 0.0), up, turned) - 0.5).abs() < 1e-9);
    // A big pad's sides have room all along them.
    let big = (Pt::new(5.0, 0.0), Pt::new(0.0, 4.0));
    assert!(super::off_middle(Pt::new(0.0, 1.5), right, big) < 1e-9);
}

#[test]
fn a_track_pulled_away_from_its_neighbour_isnt_neater() {
    // Side by side on a slope, then one keeps level till it's past the other.
    let slope = |from: f64, x: f64| {
        vec![
            Pt::new(from, 0.0),
            Pt::new(from + x, 0.0),
            Pt::new(from + x + 8.0, 8.0),
            Pt::new(from + 16.0, 8.0),
        ]
    };
    let by = neat(&[slope(0.0, 4.0), slope(0.8, 4.0)]);
    let away = neat(&[slope(0.0, 1.0), slope(0.8, 7.0)]);
    assert!(by.alone < away.alone, "{by:?} {away:?}");
    assert!(by.sum() < away.sum(), "{by:?} {away:?}");
}

#[test]
fn how_near_a_neighbour_is_doesnt_matter_until_its_far() {
    let two = |apart: f64| {
        let level = |y: f64| vec![Pt::new(0.0, y), Pt::new(10.0, y)];
        neat(&[level(0.0), level(apart)]).alone
    };
    assert_eq!(two(0.4), 0.0);
    assert_eq!(two(1.1), 0.0);
    assert!(two(1.4) > 0.0 && two(1.4) < two(1.6), "{}", two(1.4));
    assert_eq!(two(3.0), 1.0);
}

#[test]
fn a_track_along_one_on_another_layer_is_stacked_but_not_one_across_it() {
    let over = |points: Vec<Pt>, own: bool| {
        let mut copper = copper(vec![vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)], points]);
        copper.tracks[1].layer = CopperLayer::Bottom;
        if own {
            copper.group[1] = copper.group[0];
        }
        neatness(&copper).stacked
    };
    let level = |y: f64| vec![Pt::new(0.0, y), Pt::new(10.0, y)];
    assert!((over(level(0.0), false) - 1.0).abs() < 1e-9);
    assert!((over(level(0.15), false) - 1.0).abs() < 1e-9);
    let nearly = over(level(0.3), false);
    assert!(nearly > 0.4 && nearly < 0.6, "{nearly}");
    assert_eq!(over(level(0.5), false), 0.0);
    assert_eq!(
        over(vec![Pt::new(5.0, -5.0), Pt::new(5.0, 5.0)], false),
        0.0
    );
    // The net's own copper isn't a neighbour on any layer.
    assert_eq!(over(level(0.0), true), 0.0);
}
