use super::*;
use crate::board::Track;
use crate::board_copper::{layer_bit, BoardCopper};
use crate::rules::{FabLimits, NetLimits};
use crate::test_copper::{copper, pad, track};

const TOP: CopperLayer = CopperLayer::Top;
const BOTTOM: CopperLayer = CopperLayer::Bottom;
/// Half a 0.2 mm track.
const HALF: f64 = 0.1;

/// A board 30 mm by 10 mm round GND pads R1 at (0, 0) and R3 at (20, 0).
fn outline() -> Vec<Pt> {
    vec![
        Pt::new(-5.0, -5.0),
        Pt::new(25.0, -5.0),
        Pt::new(25.0, 5.0),
        Pt::new(-5.0, 5.0),
    ]
}

/// R1 and R3 on GND, with pads of +3V3 at `others`, and `tracks` on no
/// net.
fn router(others: &[(f64, f64)], tracks: Vec<Track>) -> Router {
    let mut pads = vec![pad("R1", 0.0, 0.0, 0), pad("R3", 20.0, 0.0, 0)];
    for (i, (x, y)) in others.iter().enumerate() {
        pads.push(pad(&format!("U{i}"), *x, *y, 1));
    }
    let c: BoardCopper = copper(
        pads,
        tracks.into_iter().map(|t| (t, None)).collect(),
        Vec::new(),
    );
    Router::from_parts(
        c,
        NetLimits::uniform(0.2, FabLimits::default()),
        vec!["GND".into(), "+3V3".into()],
    )
}

fn map(r: &Router, stack: &[CopperLayer]) -> Map {
    let start = r.start_at(Pt::ORIGIN, TOP);
    Map::new(r, start, HALF, 0.6, &outline().into(), stack)
}

fn top() -> u32 {
    layer_bit(TOP)
}

#[test]
fn an_empty_board_is_one_corridor_on_one_layer() {
    let r = router(&[], Vec::new());
    let m = map(&r, &[TOP]);
    let plan = m
        .search(&r, Pt::ORIGIN, top(), Pt::new(20.0, 0.0), top())
        .unwrap();
    assert_eq!(plan.legs.len(), 1);
    assert_eq!(plan.legs[0].layer, TOP);
    assert_eq!(plan.legs[0].from, Pt::ORIGIN);
    assert_eq!(plan.legs[0].to, Pt::new(20.0, 0.0));
    assert!(plan.vias().is_empty());
}

#[test]
fn free_space_leaves_room_round_other_nets() {
    let r = router(&[(10.0, 0.0)], Vec::new());
    let m = map(&r, &[TOP]);
    let space = m.layer(TOP).unwrap();
    // Inside U0's pad and its gap: not free. Clear of it: free.
    assert!(space.faces_at(Pt::new(10.0, 0.0)).is_empty());
    assert!(space.faces_at(Pt::new(10.0, 0.75)).is_empty());
    assert!(!space.faces_at(Pt::new(10.0, 1.0)).is_empty());
    // Clear of the board edge by the fab's edge gap and half a track.
    assert!(space.faces_at(Pt::new(-4.99, 0.0)).is_empty());
    // Its own net's pads are free to land on.
    assert!(!space.faces_at(Pt::new(20.0, 0.0)).is_empty());
}

#[test]
fn a_wall_on_the_top_is_passed_underneath() {
    // A +3V3 track right across the board on the top.
    let wall = track(&[(10.0, -10.0), (10.0, 10.0)]);
    let r = router(&[], vec![wall]);
    // On the top alone there's no way.
    let m = map(&r, &[TOP]);
    assert!(m
        .search(&r, Pt::ORIGIN, top(), Pt::new(20.0, 0.0), top())
        .is_err());
    // With a bottom layer it goes under, by two vias.
    let m = map(&r, &[TOP, BOTTOM]);
    let plan = m
        .search(&r, Pt::ORIGIN, top(), Pt::new(20.0, 0.0), top())
        .unwrap();
    let layers: Vec<CopperLayer> = plan.legs.iter().map(|leg| leg.layer).collect();
    assert_eq!(layers, vec![TOP, BOTTOM, TOP]);
    let vias = plan.vias();
    assert_eq!(vias.len(), 2);
    assert!(vias[0].x < 10.0 && vias[1].x > 10.0, "{vias:?}");
    for via in vias {
        assert!(m.via_fits(&r, via));
    }
}

#[test]
fn walls_on_both_layers_leave_no_way() {
    let top_wall = track(&[(10.0, -10.0), (10.0, 10.0)]);
    let bottom_wall = Track::new(BOTTOM, 0.2, vec![Pt::new(10.0, -10.0), Pt::new(10.0, 10.0)]);
    let r = router(&[], vec![top_wall, bottom_wall]);
    let m = map(&r, &[TOP, BOTTOM]);
    let no = m
        .search(&r, Pt::ORIGIN, top(), Pt::new(20.0, 0.0), top())
        .unwrap_err();
    // Stuck at the wall, short of it.
    let (at, _) = no.near.unwrap();
    assert!(at.x < 10.0, "{at:?}");
}

#[test]
fn a_start_inside_another_nets_room_is_refused() {
    let r = router(&[(0.7, 0.0)], Vec::new());
    let m = map(&r, &[TOP]);
    let found = m.search(&r, Pt::ORIGIN, top(), Pt::new(20.0, 0.0), top());
    let no = found.unwrap_err();
    assert_eq!(no.reason, "The start is too close to another net's copper");
    assert_eq!(no.near, Some((Pt::ORIGIN, TOP)));
}

#[test]
fn a_via_needs_room_from_every_layers_copper() {
    let wall = track(&[(10.0, -10.0), (10.0, 10.0)]);
    let r = router(&[], vec![wall]);
    let m = map(&r, &[TOP, BOTTOM]);
    // Right beside the top wall: no room, even though the via is mostly
    // for the bottom.
    assert!(!m.via_fits(&r, Pt::new(10.4, 0.0)));
    assert!(m.via_fits(&r, Pt::new(12.0, 0.0)));
    // Nor at the edge of the board.
    assert!(!m.via_fits(&r, Pt::new(24.8, 0.0)));
}

#[test]
fn a_map_worked_out_when_needed_finds_the_same_and_only_works_out_what_it_uses() {
    let r = router(&[(10.0, 0.0)], Vec::new());
    let stack = [TOP, CopperLayer::Bottom];
    let whole = map(&r, &stack);
    let lazy = Map::when_needed(whole.start(), HALF, 0.6, &outline().into(), &stack);
    let (a, b) = (Pt::ORIGIN, Pt::new(20.0, 0.0));
    assert!(lazy.layer(TOP).is_none());
    assert_eq!(
        lazy.search_on(&r, a, b, TOP),
        whole.search_on(&r, a, b, TOP)
    );
    assert!(lazy.layer(TOP).is_some());
    assert!(lazy.layer(CopperLayer::Bottom).is_none());
    // Vias may go to any layer, so they're all needed.
    assert_eq!(
        lazy.search(&r, a, top(), b, layer_bit(CopperLayer::Bottom)),
        whole.search(&r, a, top(), b, layer_bit(CopperLayer::Bottom))
    );
    assert!(lazy.layer(CopperLayer::Bottom).is_some());
}
