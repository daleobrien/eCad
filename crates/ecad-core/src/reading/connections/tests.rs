use uuid::Uuid;

use super::crossings::crossing;
use super::*;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn end(placement: u128, reference: &str, number: i32, x: f64, y: f64) -> End {
    End {
        placement: id(placement),
        pad: number as usize - 1,
        reference: reference.into(),
        number,
        at: Pt::new(x, y),
    }
}

fn connection(net: usize, from: End, to: End) -> Connection {
    Connection { net, from, to }
}

/// U1 (left, pads at x 0) and J2 (right, pads at x 20), three nets between
/// them; R3 below with a net crossing the bundle.
fn sample() -> Connections {
    Connections::from_list(vec![
        connection(0, end(1, "U1", 1, 0.0, 0.0), end(2, "J2", 1, 20.0, 0.0)),
        connection(1, end(1, "U1", 2, 0.0, 2.0), end(2, "J2", 2, 20.0, 2.0)),
        connection(2, end(2, "J2", 3, 20.0, 4.0), end(1, "U1", 3, 0.0, 4.0)),
        connection(3, end(3, "R3", 1, 10.0, -5.0), end(3, "R3", 2, 10.0, 10.0)),
    ])
}

#[test]
fn crossing_is_strictly_inside_both() {
    let p = crossing(
        Pt::new(0.0, 0.0),
        Pt::new(10.0, 10.0),
        Pt::new(0.0, 10.0),
        Pt::new(10.0, 0.0),
    );
    assert_eq!(p, Some(Pt::new(5.0, 5.0)));
    // Meeting at an end isn't a crossing.
    let touching = crossing(
        Pt::new(0.0, 0.0),
        Pt::new(10.0, 0.0),
        Pt::new(10.0, 0.0),
        Pt::new(10.0, 10.0),
    );
    assert_eq!(touching, None);
    // Nor are parallel lines.
    let parallel = crossing(
        Pt::new(0.0, 0.0),
        Pt::new(10.0, 0.0),
        Pt::new(0.0, 1.0),
        Pt::new(10.0, 1.0),
    );
    assert_eq!(parallel, None);
}

#[test]
fn counts_crossings_between_nets() {
    let connections = sample();
    // R3's line crosses each of the three U1–J2 lines.
    assert_eq!(connections.crossings.len(), 3);
    let routability = connections.routability();
    assert_eq!(routability.unrouted, 4);
    assert_eq!(routability.crossings, 3);
    assert!((routability.length - 75.0).abs() < 1e-9);
}

#[test]
fn same_net_lines_do_not_count_as_crossing() {
    let connections = Connections::from_list(vec![
        connection(0, end(1, "A", 1, 0.0, 0.0), end(2, "B", 1, 10.0, 10.0)),
        connection(0, end(3, "C", 1, 0.0, 10.0), end(4, "D", 1, 10.0, 0.0)),
    ]);
    assert!(connections.crossings.is_empty());
}

#[test]
fn bundles_connections_between_two_footprints() {
    let connections = sample();
    assert_eq!(connections.bundles.len(), 1);
    let bundle = &connections.bundles[0];
    assert_eq!(bundle.count(), 3);
    assert_eq!(bundle.nets(&connections.list), vec![0, 1, 2]);
    assert_eq!(bundle.references, ["U1".to_string(), "J2".to_string()]);
    // R3's own connection is loose.
    let loose = connections.loose();
    assert_eq!(loose.len(), 1);
    assert_eq!(connections.list[loose[0]].net, 3);
}

#[test]
fn bundle_trunk_runs_between_the_footprints() {
    let connections = sample();
    let bundle = &connections.bundles[0];
    let (a, b) = bundle.trunk;
    // Pulled out of each footprint's pads, towards the other.
    assert!(a.x > 0.0 && a.x < 10.0, "{a:?}");
    assert!(b.x > 10.0 && b.x < 20.0, "{b:?}");
    assert!((a.y - 2.0).abs() < 1e-9 && (b.y - 2.0).abs() < 1e-9);
    // A connection listed J2 first still starts at U1's end.
    let reversed = &connections.list[2];
    let path = bundle.path(reversed);
    assert_eq!(path[0], Pt::new(0.0, 4.0));
    assert_eq!(path[3], Pt::new(20.0, 4.0));
}

#[test]
fn one_connection_is_not_a_bundle() {
    let connections = Connections::from_list(vec![connection(
        0,
        end(1, "U1", 1, 0.0, 0.0),
        end(2, "J2", 1, 20.0, 0.0),
    )]);
    assert!(connections.bundles.is_empty());
    assert_eq!(connections.loose(), vec![0]);
}

#[test]
fn congestion_counts_connections_per_square() {
    let connections = sample();
    let grid = Congestion::new(&connections.list);
    assert!(grid.columns > 0 && grid.rows > 0);
    // Where R3's line crosses the bundle, two connections share a square.
    assert!(grid.most() >= 2);
    let total: u32 = grid.squares().map(|(_, n)| n).sum();
    assert!(total >= 4);
}

#[test]
fn empty_board_has_nothing_to_route() {
    let connections = Connections::from_list(Vec::new());
    assert_eq!(connections.routability(), Routability::default());
    assert_eq!(Congestion::new(&connections.list).most(), 0);
}

#[test]
fn end_label_is_reference_and_number() {
    assert_eq!(end(1, "R4", 2, 0.0, 0.0).label(), "R4.2");
}

#[test]
fn bundles_of_ends_are_the_lists_bundles() {
    let connections = sample();
    let wanted: Vec<(End, End)> = connections
        .list
        .iter()
        .map(|c| (c.from.clone(), c.to.clone()))
        .collect();
    let found = bundles_of(&wanted);
    assert_eq!(found.len(), connections.bundles.len());
    assert_eq!(found[0].members, connections.bundles[0].members);
    assert_eq!(found[0].trunk, connections.bundles[0].trunk);
    assert_eq!(found[0].ends, connections.bundles[0].ends);
}
