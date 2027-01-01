//! Cost and lead-time hints (P9).

use ecad_core::cost::{estimate, Features, Hints};
use ecad_core::{Board, CopperLayer, Pt, Track, Via};
use uuid::Uuid;

fn basic() -> Features {
    Features {
        layers: 2,
        width: 80.0,
        height: 50.0,
        smallest_drill: Some(0.3),
        finest_track: Some(0.2),
        blind: false,
        ounces: 1.0,
    }
}

#[test]
fn a_basic_board_is_the_baseline() {
    let e = estimate(&basic());
    assert_eq!(e.summary(), "×1.0 · 2–3 days");
    assert!(e.reasons.is_empty());
}

#[test]
fn layers_size_and_fine_features_add_up() {
    let f = Features {
        layers: 4,
        width: 200.0,
        height: 100.0,
        smallest_drill: Some(0.2),
        finest_track: Some(0.1),
        ..basic()
    };
    let e = estimate(&f);
    // 2.5 × 2.0 (twice the basic area) × 1.2 × 1.15.
    assert!((e.cost - 2.5 * 2.0 * 1.2 * 1.15).abs() < 1e-9, "{}", e.cost);
    assert_eq!(
        e.reasons,
        [
            "4 layers ×2.5",
            "200 × 100 mm ×2.0",
            "0.20 mm drills ×1.2",
            "0.10 mm tracks ×1.15",
        ]
    );
    assert_eq!(e.days, (3, 4));
}

#[test]
fn blind_vias_and_thick_copper_take_longer() {
    let f = Features {
        blind: true,
        ounces: 2.0,
        ..basic()
    };
    let e = estimate(&f);
    assert!((e.cost - 2.0 * 1.4).abs() < 1e-9);
    assert_eq!(e.days, (5, 7));
    assert_eq!(
        e.reasons,
        ["blind or buried vias ×2.0", "70 µm copper ×1.4"]
    );
}

#[test]
fn hints_say_what_more_or_fewer_layers_mean() {
    let two = Hints::new(&basic());
    assert_eq!(two.more.0, 4);
    assert_eq!(two.more_text(), "4 layers: ×2.5 · 3–4 days (2.5 times now)");
    assert!(two.fewer.is_none());
    let four = Hints::new(&basic().with_layers(4));
    assert_eq!(
        four.fewer_text().unwrap(),
        "2 layers, if it still routes: ×1.0 · 2–3 days"
    );
    // One layer goes up to two.
    assert_eq!(Hints::new(&basic().with_layers(1)).more.0, 2);
}

#[test]
fn a_boards_features_are_read_from_it() {
    let board = Board {
        tracks: vec![Track::new(
            CopperLayer::Top,
            0.15,
            vec![Pt::ORIGIN, Pt::new(5.0, 0.0)],
        )],
        vias: vec![Via {
            id: Uuid::new_v4(),
            at: Pt::new(10.0, 10.0),
            diameter: 0.45,
            drill: 0.25,
            span: Some([CopperLayer::Top, CopperLayer::Inner(1)]),
            net: None,
        }],
        ..Board::default()
    };
    let f = Features::of(&board, [0.8, 1.0]);
    assert_eq!(f.smallest_drill, Some(0.25));
    assert_eq!(f.finest_track, Some(0.15));
    assert!(f.blind);
    assert_eq!(f.layers, board.layer_count);
}
