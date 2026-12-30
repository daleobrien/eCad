//! A small piece of schematic for showing what a colour theme looks like,
//! painted just as a real sheet is: a regulator with its capacitor, power and
//! ground symbols, net labels, a bus, a junction and a note.

use std::f64::consts::PI;
use std::sync::OnceLock;

use super::*;
use crate::sheet_theme::SheetColours;
use ecad_core::{LabelField, NetStyle, Part};

/// The sample's size, sheet millimetres: the same shape as the board's.
const WIDTH: f64 = 130.0;
const HEIGHT: f64 = WIDTH * SAMPLE_SHAPE as f64;

/// Everything of the sample that doesn't depend on the theme.
struct Sample {
    page: Page,
    junctions: Vec<Pt>,
    overlay: Overlay,
    no_nets: HashSet<String>,
    no_hops: HashMap<ItemRef, Vec<Pt>>,
    no_tints: HashMap<ItemRef, Rgba>,
    no_parts: HashSet<Uuid>,
    no_values: HashMap<Uuid, String>,
    no_swaps: HashMap<Uuid, HashMap<i32, usize>>,
    no_changes: ChangeMarks,
}

fn sample() -> &'static Sample {
    static SAMPLE: OnceLock<Sample> = OnceLock::new();
    SAMPLE.get_or_init(make)
}

fn shape(kind: PrimitiveKind, corners: &[(f64, f64)]) -> Primitive {
    let points = corners.iter().map(|&(x, y)| Pt::new(x, y)).collect();
    Primitive::new(kind, points)
}

fn named(kind: PrimitiveKind, at: (f64, f64), text: &str) -> Primitive {
    Primitive {
        text: text.to_string(),
        ..shape(kind, &[at])
    }
}

fn make() -> Sample {
    use PrimitiveKind::{Bus, Line, NetLabel, Pin, Rectangle, Text, Wire};
    let pin = |number, name, at, angle| Primitive {
        number,
        angle,
        radius: 10.0,
        ..named(Pin, at, name)
    };
    let field = |field, at, text| Primitive {
        field: Some(field),
        ..named(Text, at, text)
    };
    let symbol = |style, at, angle, name| Primitive {
        net_style: Some(style),
        angle,
        ..named(NetLabel, at, name)
    };
    let chip = vec![
        shape(
            Rectangle,
            &[(55.0, 32.0), (95.0, 32.0), (95.0, 64.0), (55.0, 64.0)],
        ),
        pin(1, "VIN", (45.0, 56.0), 0.0),
        pin(2, "GND", (45.0, 40.0), 0.0),
        pin(3, "VOUT", (105.0, 56.0), PI),
        pin(4, "SDA", (105.0, 40.0), PI),
        field(LabelField::Reference, (60.0, 69.0), "U1"),
        field(LabelField::Value, (75.0, 27.0), "Regulator"),
    ];
    let capacitor = vec![
        shape(Line, &[(21.0, 46.0), (31.0, 46.0)]),
        shape(Line, &[(21.0, 43.0), (31.0, 43.0)]),
        field(LabelField::Reference, (14.0, 48.0), "C1"),
        field(LabelField::Value, (13.0, 41.0), "10u"),
    ];
    let mut bus = named(Bus, (62.0, 10.0), "D[0..3]");
    bus.points.push(Pt::new(118.0, 10.0));
    bus.line_width = ecad_core::bus::WIDTH;
    let loose = [
        shape(Wire, &[(26.0, 66.0), (26.0, 46.0)]),
        shape(Wire, &[(26.0, 56.0), (45.0, 56.0)]),
        shape(Wire, &[(26.0, 43.0), (26.0, 22.0)]),
        shape(
            Wire,
            &[(45.0, 40.0), (40.0, 40.0), (40.0, 28.0), (26.0, 28.0)],
        ),
        shape(Wire, &[(105.0, 56.0), (112.0, 56.0)]),
        shape(Wire, &[(105.0, 40.0), (112.0, 40.0)]),
        symbol(NetStyle::PowerBar, (26.0, 66.0), PI, "5V"),
        symbol(NetStyle::Ground, (26.0, 22.0), 0.0, "GND"),
        named(NetLabel, (112.0, 56.0), "3V3"),
        named(NetLabel, (112.0, 40.0), "SDA"),
        bus,
        named(Text, (102.0, 76.0), "Power supply"),
    ];
    let mut page = Page::new("Sample");
    page.parts = vec![Part::new(chip, None), Part::new(capacitor, None)];
    page.parts
        .extend(loose.into_iter().map(|item| Part::new(vec![item], None)));
    Sample {
        page,
        junctions: vec![Pt::new(26.0, 56.0), Pt::new(26.0, 28.0)],
        overlay: Overlay::default(),
        no_nets: HashSet::new(),
        no_hops: HashMap::new(),
        no_tints: HashMap::new(),
        no_parts: HashSet::new(),
        no_values: HashMap::new(),
        no_swaps: HashMap::new(),
        no_changes: ChangeMarks::default(),
    }
}

/// The sample sheet filling `bounds`, in `colours`.
pub(crate) fn paint_sheet_sample(
    colours: &SheetColours,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let sample = sample();
    let (w, h): (f32, f32) = (bounds.size.width.into(), bounds.size.height.into());
    let view = View {
        zoom: (w / WIDTH as f32).max(h / HEIGHT as f32),
        ox: bounds.origin.x.into(),
        oy: bounds.origin.y.into(),
        sheet_h: HEIGHT as f32,
    };
    let context = PageContext {
        sheet: Size::new(WIDTH, HEIGHT),
        page: &sample.page,
        page_index: 0,
        page_count: 1,
        title: None,
        off_page: &sample.no_nets,
        hops: &sample.no_hops,
        tints: &sample.no_tints,
        chrome: false,
        folded: &[],
        unfitted: &sample.no_parts,
        values: &sample.no_values,
        swappable: &sample.no_swaps,
        changes: &sample.no_changes,
        colours,
    };
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        window.paint_quad(fill(bounds, colours.paper));
        paint_page(
            &view,
            &context,
            &sample.junctions,
            &sample.overlay,
            window,
            cx,
        );
    });
}
