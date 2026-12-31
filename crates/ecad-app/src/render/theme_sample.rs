//! A small four-layer board for showing what a colour theme looks like,
//! painted just as a real one is: pads, tracks and silkscreen on both faces,
//! inner tracks, vias (one blind), through-hole pads, and a pour on each
//! face, the front's over only part of it so the back's shows beside it.

use std::sync::OnceLock;

use super::*;
use ecad_core::board::{Track, Via, Zone};
use ecad_core::connections::Connections;
use ecad_core::footprint::{FootprintGraphic, FootprintText, FootprintTextKind};
use ecad_core::pour::{fill_board, Fill};
use ecad_core::Drawing;

/// The sample's size, board millimetres.
const WIDTH: f64 = 20.0;
const HEIGHT: f64 = 13.0;

/// How high the sample is for its width.
pub(crate) const SAMPLE_SHAPE: f32 = (HEIGHT / WIDTH) as f32;

/// Everything of the sample that doesn't depend on the theme.
struct Sample {
    board: Board,
    footprints: HashMap<String, Footprint>,
    labels: PartLabels,
    fills: Vec<Fill>,
    shown: LayerView,
    connections: Connections,
    no_items: HashSet<Uuid>,
    no_tracks: HashMap<Uuid, Vec<Pt>>,
    no_pads: HashSet<(Uuid, usize)>,
}

fn sample() -> &'static Sample {
    static SAMPLE: OnceLock<Sample> = OnceLock::new();
    SAMPLE.get_or_init(make)
}

fn points(corners: &[(f64, f64)]) -> Vec<Pt> {
    corners.iter().map(|&(x, y)| Pt::new(x, y)).collect()
}

/// A chip's pads down (or along) one side, in a silkscreen box with its
/// reference: `pads` are their centres, `size` theirs, `frame` the box's
/// opposite corners and `name` where the reference goes.
fn chip(
    pads: &[(f64, f64)],
    size: Size,
    frame: ((f64, f64), (f64, f64)),
    name: (f64, f64),
) -> Footprint {
    let mut outline = Primitive::new(PrimitiveKind::Rectangle, {
        let ((left, low), (right, high)) = frame;
        points(&[(left, low), (right, low), (right, high), (left, high)])
    });
    outline.line_width = 0.15;
    Footprint {
        pads: (1..)
            .zip(points(pads))
            .map(|(number, center)| Pad {
                number,
                center,
                size,
                ..Pad::default()
            })
            .collect(),
        graphics: vec![FootprintGraphic {
            layer: FootprintLayer::Silk,
            back: false,
            item: outline,
        }],
        texts: vec![FootprintText {
            kind: FootprintTextKind::Reference,
            text: String::new(),
            at: Pt::new(name.0, name.1),
            rotation: 0.0,
            size: 1.0,
            layer: FootprintLayer::Silk,
            back: false,
            hidden: false,
        }],
        ..Footprint::default()
    }
}

/// Two through-hole pads, one above the other.
fn header() -> Footprint {
    let pad = |number, y| Pad {
        number,
        shape: PadShape::Circle,
        center: Pt::new(0.0, y),
        size: Size::new(1.8, 1.8),
        drill: Some(0.9),
        ..Pad::default()
    };
    Footprint {
        pads: vec![pad(1, 0.0), pad(2, -6.0)],
        ..Footprint::default()
    }
}

fn make() -> Sample {
    let placed = |footprint: &str, (x, y): (f64, f64), side| BoardPlacement {
        part: Uuid::new_v4(),
        footprint: footprint.to_string(),
        offset: Pt::new(x, y),
        side,
        ..BoardPlacement::default()
    };
    let front = placed("front", (13.2, 8.4), None);
    let back = placed("back", (11.2, 2.0), Some(CopperLayer::Bottom));
    let labels = HashMap::from([
        (front.part, ("U1".to_string(), String::new())),
        (back.part, ("U2".to_string(), String::new())),
    ]);
    let footprints = HashMap::from([
        (
            "front".to_string(),
            chip(
                &[(0.0, 1.6), (0.0, 0.0), (0.0, -1.6)],
                Size::new(1.8, 0.9),
                ((-1.3, -2.5), (3.4, 2.5)),
                (2.1, 1.5),
            ),
        ),
        (
            "back".to_string(),
            chip(
                &[(1.2, 0.0), (-1.2, 0.0)],
                Size::new(1.6, 1.0),
                ((-4.3, -0.95), (2.4, 0.95)),
                (-3.2, 0.0),
            ),
        ),
        ("header".to_string(), header()),
    ]);
    let track = |layer, corners: &[(f64, f64)]| Track::new(layer, 0.45, points(corners));
    let via = |x, y, span| Via {
        id: Uuid::new_v4(),
        at: Pt::new(x, y),
        diameter: 1.24,
        drill: 0.6,
        span,
        net: None,
    };
    let pour = |layer, corners: &[(f64, f64)]| Zone {
        outline: points(corners),
        gap: Some(0.3),
        keep_islands: true,
        ..Zone::new("", layer)
    };
    let (top, bottom) = (CopperLayer::Top, CopperLayer::Bottom);
    let (inner1, inner2) = (CopperLayer::Inner(1), CopperLayer::Inner(2));
    let board = Board {
        outline: Board::rectangle(Size::new(WIDTH, HEIGHT), Pt::ORIGIN),
        scale: 1.0,
        layer_count: 4,
        placements: vec![placed("header", (2.2, 9.8), None), front, back],
        tracks: vec![
            track(top, &[(2.2, 9.8), (5.2, 9.8), (7.0, 8.0), (7.0, 5.6)]),
            track(top, &[(13.2, 8.4), (11.0, 8.4), (8.8, 6.6), (7.0, 6.6)]),
            track(
                inner1,
                &[(0.6, 7.6), (7.0, 7.6), (10.4, 11.0), (19.4, 11.0)],
            ),
            track(inner2, &[(3.9, 12.4), (3.9, 6.0), (6.4, 3.6), (19.4, 3.6)]),
            track(bottom, &[(1.2, 1.4), (6.2, 1.4), (9.4, 4.8), (19.4, 4.8)]),
            track(
                bottom,
                &[(16.0, 11.9), (16.0, 9.0), (18.0, 6.6), (18.0, 1.0)],
            ),
        ],
        vias: vec![
            via(7.0, 5.6, None),
            via(6.2, 1.4, None),
            via(10.4, 11.0, None),
            via(18.0, 6.6, None),
            via(16.0, 3.6, None),
            via(2.2, 7.6, Some([top, inner1])),
        ],
        zones: vec![
            pour(
                top,
                &[(0.0, 0.0), (12.0, 0.0), (12.0, HEIGHT), (0.0, HEIGHT)],
            ),
            pour(bottom, &[]),
        ],
        ..Board::default()
    };
    let mut page = Page::new("Sample");
    page.board = Some(board.clone());
    let drawing = Drawing {
        pages: vec![page],
        ..Drawing::default()
    };
    Sample {
        fills: fill_board(&drawing, &footprints),
        board,
        footprints,
        labels,
        shown: LayerView::default(),
        connections: Connections::default(),
        no_items: HashSet::new(),
        no_tracks: HashMap::new(),
        no_pads: HashSet::new(),
    }
}

/// The sample board filling `bounds`, its copper as `look` says and its
/// pours filled at the strength, and hatched or not, in `pours`.
pub(crate) fn paint_theme_sample(
    look: CopperLook,
    (pour_strength, pour_hatched): (f32, bool),
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let sample = sample();
    let (w, h): (f32, f32) = (bounds.size.width.into(), bounds.size.height.into());
    let (left, top): (f32, f32) = (bounds.origin.x.into(), bounds.origin.y.into());
    let zoom = (w / WIDTH as f32).max(h / HEIGHT as f32);
    let view = View {
        zoom,
        ox: left,
        oy: top + h,
        sheet_h: 0.0,
    };
    let overlay = BoardOverlay {
        selection: &sample.no_items,
        hover: None,
        outline_selected: false,
        outline_hover: false,
        from_below: false,
        look,
        route: None,
        topo: None,
        reflowing: &[],
        suggested: &[],
        nudge: None,
        sketch: &[],
        sketch_brush: None,
        pours: &sample.fills,
        teardrops: &[],
        rounded: &sample.no_tracks,
        unfitted: &sample.no_items,
        pour_strength,
        pour_hatched,
        pour_outline: None,
        picked_keepout: None,
        stitching: None,
        ratsnest: Ratsnest {
            connections: &sample.connections,
            bundled: false,
            congestion: None,
        },
        shown: &sample.shown,
        pad: None,
        lit_pads: &sample.no_pads,
        lit_copper: &sample.no_items,
        draft_preview: None,
        draft_layer: FootprintLayer::Silk,
        text_preview: None,
        linked: &sample.no_items,
        endless: None,
        track_edit: None,
        turn: None,
    };
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        paint_board(
            &view,
            &sample.board,
            &sample.footprints,
            &sample.labels,
            &overlay,
            window,
            cx,
        );
    });
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::sample;
    use ecad_core::{CopperLayer, Pt};

    #[test]
    fn the_sample_has_a_pour_on_each_face_clear_of_its_tracks() {
        let sample = sample();
        let fill = |layer| {
            let fill = sample.fills.iter().find(|f| f.layer == layer);
            fill.expect("filled")
        };
        let (top, bottom) = (fill(CopperLayer::Top), fill(CopperLayer::Bottom));
        assert!(top.contains(Pt::new(8.0, 9.8)) && !top.contains(Pt::new(14.0, 1.0)));
        assert!(!top.contains(Pt::new(4.0, 9.8)));
        assert!(bottom.contains(Pt::new(14.0, 6.0)));
        assert!(!bottom.contains(Pt::new(14.0, 4.8)));
    }
}
