use super::*;
use crate::board::{Board, CopperLayer, Track};
use crate::model::{Drawing, Page, Part, Primitive, PrimitiveKind};
use crate::netlist::ItemRef;

fn pin(x: f64, y: f64, number: i32) -> Primitive {
    let mut p = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, y)]);
    p.number = number;
    p.radius = 10.0;
    p
}

fn drawing(parts: Vec<Part>) -> Drawing {
    Drawing {
        pages: vec![Page {
            name: "1".into(),
            parts,
            ..Page::default()
        }],
        ..Drawing::default()
    }
}

#[test]
fn widening_a_track_changes_its_width() {
    let mut d = drawing(Vec::new());
    let track = Track::new(CopperLayer::Top, 0.1, vec![Pt::ORIGIN, Pt::new(5.0, 0.0)]);
    let id = track.id;
    d.pages[0].board = Some(Board {
        tracks: vec![track],
        ..Board::default()
    });
    let fix = Fix::WidenTrack {
        track: id,
        width: 0.25,
    };
    assert_eq!(fix.label(), "Widen to 0.25 mm");
    assert!(fix.apply(&mut d));
    assert!(!fix.apply(&mut d));
    let width = d.pages[0].board.as_ref().map(|b| b.tracks[0].width);
    assert_eq!(width, Some(0.25));
}

#[test]
fn a_fixs_hash_is_of_what_it_would_do() {
    let track = Uuid::new_v4();
    let widen = |width| Fix::WidenTrack { track, width }.hash();
    assert_eq!(widen(0.5), widen(0.5));
    assert_ne!(widen(0.5), widen(0.6));
    let part = Uuid::new_v4();
    let mark = ItemRef { part, item: 1 };
    let marked = Fix::MarkNotConnected(mark).hash();
    assert_ne!(marked, Fix::ClearNoConnect(mark).hash());
    // Parts to add have new ids each time, and count by what's drawn.
    let add = |x| {
        let parts = vec![Part::new(vec![pin(x, 0.0, 1)], None)];
        let label = "Add C1".to_string();
        let page = 0;
        Fix::AddParts { page, parts, label }.hash()
    };
    assert_eq!(add(1.0), add(1.0));
    assert_ne!(add(1.0), add(2.0));
}
