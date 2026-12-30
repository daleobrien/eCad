//! The README's cover: a corner of a real schematic, drawn from the starter
//! library's own parts the way the app draws them (black on white, a dot
//! every 10 mm, a blue glow round what's selected). It's an SVG on the way to
//! being a PNG, in the sheet's millimetres with y turned over (a sheet's runs
//! up, SVG's down).

use std::f64::consts::FRAC_PI_2;
use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

use anyhow::{ensure, Context, Result};
use ecad_core::document::load_part;
use ecad_core::geometry::{Geometry, Pt};
use ecad_core::gerber::styled_polylines;
use ecad_core::model::{LabelField, Primitive, PrimitiveKind};
use resvg::{tiny_skia, usvg};

/// The sheet's millimetres shown, and the picture's pixels to each.
const WIDE: f64 = 320.0;
const TALL: f64 = 160.0;
const SCALE: f64 = 4.0;
const BLACK: &str = "#000000";
const BLUE: &str = "#0073ff";
/// A wire's width, and a part's lines'.
const LINE: f64 = 0.5;
/// How much wider the glow is than the line it's round.
const GLOW: f64 = 2.0;
/// The first of these there is, or else the app's own.
const FONTS: [&str; 3] = [
    "/System/Library/Fonts/Helvetica.ttc",
    "/Library/Fonts/Arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];
const OWN_FONT: &[u8] = include_bytes!("../../ecad-app/assets/fonts/Inter-Regular.ttf");

/// Draw the cover from the parts in the folder `library`, as a PNG.
pub fn draw(library: &Path) -> Result<Vec<u8>> {
    let mut fonts = usvg::fontdb::Database::new();
    let font = FONTS.iter().find_map(|path| std::fs::read(path).ok());
    fonts.load_font_data(font.unwrap_or_else(|| OWN_FONT.to_vec()));
    let face = fonts.faces().next().context("no font")?;
    let family = face.families.first().context("a font with no name")?;
    let options = usvg::Options {
        font_family: family.0.clone(),
        fontdb: Arc::new(fonts),
        ..Default::default()
    };
    let picture = usvg::Tree::from_str(&svg(library)?, &options)?;
    let mut pixels = tiny_skia::Pixmap::new((WIDE * SCALE) as u32, (TALL * SCALE) as u32)
        .context("no room for the picture")?;
    resvg::render(
        &picture,
        tiny_skia::Transform::identity(),
        &mut pixels.as_mut(),
    );
    Ok(pixels.encode_png()?)
}

fn svg(library: &Path) -> Result<String> {
    let part = |path: &str, reference: &str| Placed::new(library, path, reference);
    let controller = part("Boards/Seeed XIAO/XIAO-nRF54LM20A-SMD", "U1")?.at(-100.0, 150.0);
    let resistor = part("Resistors/0402/100kΩ.0402", "R1")?
        .value("330Ω")
        .at(90.0, 90.0);
    let led = part("Diodes/LED/LED Green.0603", "D1")?.at(150.0, 90.0);
    let button = part("Switches/Push Button 6x6", "SW1")?.at(90.0, 50.0);
    // Upright, with its labels beside it.
    let capacitor = part("Capacitors/0402/100nF.0402", "C1")?
        .turned(FRAC_PI_2)
        .at(210.0, 60.0)
        .label(LabelField::Reference, Pt::new(216.0, 64.0))
        .label(LabelField::Value, Pt::new(216.0, 56.0));
    let header = part("Connectors/Pin Header 2.54mm/1x03", "J1")?
        .value("UART")
        .at(290.0, 130.0);

    let mut sheet = Sheet::new();
    sheet.dots();
    sheet.glow(&button);

    sheet.wire(&[(50.0, 130.0), (270.0, 130.0)]);
    sheet.wire(&[(50.0, 120.0), (270.0, 120.0)]);
    sheet.wire(&[(270.0, 110.0), (255.0, 110.0), (255.0, 105.0)]);
    sheet.ground(255.0, 105.0);
    sheet.wire(&[(50.0, 90.0), (70.0, 90.0)]);
    sheet.wire(&[(110.0, 90.0), (130.0, 90.0)]);
    sheet.wire(&[(170.0, 90.0), (185.0, 90.0), (185.0, 85.0)]);
    sheet.ground(185.0, 85.0);
    sheet.wire(&[(50.0, 50.0), (70.0, 50.0)]);
    sheet.wire(&[(110.0, 50.0), (125.0, 50.0), (125.0, 45.0)]);
    sheet.ground(125.0, 45.0);
    sheet.power(210.0, 80.0, "VDD");
    sheet.ground(210.0, 40.0);
    sheet.wire(&[(50.0, 20.0), (75.0, 20.0)]);
    sheet.net_label(75.0, 20.0, "SWDIO");
    sheet.wire(&[(50.0, 10.0), (75.0, 10.0)]);
    sheet.net_label(75.0, 10.0, "SWCLK");

    for part in [controller, resistor, led, button, capacitor, header] {
        for item in &part.items {
            sheet.item(item, part.beside);
        }
    }
    sheet.svg.push_str("</svg>\n");
    Ok(sheet.svg)
}

/// A part's drawing, where it is on the sheet.
struct Placed {
    items: Vec<Primitive>,
    /// Whether its labels start where they're placed, not centred there.
    beside: bool,
}

impl Placed {
    fn new(library: &Path, path: &str, reference: &str) -> Result<Self> {
        let part = load_part(library.join(format!("{path}.ecadpart")))
            .with_context(|| path.to_string())?;
        ensure!(!part.items.is_empty(), "{path} has no drawing");
        let placed = Self {
            items: part.items,
            beside: false,
        };
        Ok(placed.text(LabelField::Reference, reference))
    }

    fn value(self, value: &str) -> Self {
        self.text(LabelField::Value, value)
    }

    fn text(mut self, field: LabelField, text: &str) -> Self {
        for item in self.shown(field) {
            item.text = text.to_string();
        }
        self
    }

    fn turned(mut self, angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        for item in &mut self.items {
            item.angle += angle;
            for p in &mut item.points {
                *p = Pt::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
            }
        }
        self
    }

    fn at(mut self, x: f64, y: f64) -> Self {
        for p in self.items.iter_mut().flat_map(|item| &mut item.points) {
            *p += Pt::new(x, y);
        }
        self
    }

    /// Put the label of `field` to the right of `at`.
    fn label(mut self, field: LabelField, at: Pt) -> Self {
        for item in self.shown(field) {
            item.points[0] = at;
        }
        self.beside = true;
        self
    }

    fn shown(&mut self, field: LabelField) -> impl Iterator<Item = &mut Primitive> {
        self.items
            .iter_mut()
            .filter(move |item| item.field == Some(field))
    }
}

/// The SVG so far.
struct Sheet {
    svg: String,
}

impl Sheet {
    fn new() -> Self {
        let (width, height) = (WIDE * SCALE, TALL * SCALE);
        Self {
            svg: format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {WIDE} {TALL}">
<rect width="{WIDE}" height="{TALL}" fill="#ffffff"/>
"##
            ),
        }
    }

    /// One every 10 mm, to line things up by.
    fn dots(&mut self) {
        const SIZE: f64 = 1.5 / SCALE;
        for x in (0..=WIDE as u32).step_by(10) {
            for y in (0..=TALL as u32).step_by(10) {
                let (x, y) = (f64::from(x) - SIZE / 2.0, f64::from(y) - SIZE / 2.0);
                let _ = writeln!(
                    self.svg,
                    r##"<rect x="{x}" y="{y}" width="{SIZE}" height="{SIZE}" fill="#a0a0a0"/>"##
                );
            }
        }
    }

    /// The glow round a selected part, as on the sheet: drawn solid, then
    /// laid down at a third of its strength.
    fn glow(&mut self, part: &Placed) {
        self.svg.push_str("<g opacity=\"0.35\">\n");
        for item in &part.items {
            let width = item.line_width + GLOW;
            if item.kind == PrimitiveKind::Pin {
                self.line(&[item.points[0], item.pin_end()], width, BLUE);
            } else {
                for run in styled_polylines(item, 24) {
                    self.line(&run, width, BLUE);
                }
            }
        }
        self.svg.push_str("</g>\n");
    }

    fn item(&mut self, item: &Primitive, beside: bool) {
        if item.is_hidden() {
            return;
        }
        match item.kind {
            PrimitiveKind::Pin => self.pin(item),
            PrimitiveKind::Text => {
                let anchor = if beside { "start" } else { "middle" };
                self.text(item.points[0], &item.text, 5.0, 0.0, anchor);
            }
            _ => {
                for run in styled_polylines(item, 24) {
                    self.line(&run, item.line_width, BLACK);
                }
            }
        }
    }

    /// A pin, broken in the middle for its number, with its name past its end.
    fn pin(&mut self, pin: &Primitive) {
        let (start, end) = (pin.points[0], pin.pin_end());
        let along = Pt::new(pin.angle.cos(), pin.angle.sin());
        let middle = (start + end) * 0.5;
        let number = pin.number.to_string();
        let gap = (number.len() as f64 * 2.1 + 1.0).min(pin.radius * 0.8) / 2.0;
        self.line(&[start, middle - along * gap], pin.line_width, BLACK);
        self.line(&[middle + along * gap, end], pin.line_width, BLACK);
        let angle = Geometry::readable(pin.angle);
        self.text(middle, &number, 3.5, angle, "middle");
        if pin.shows_pin_name() {
            // Turned over to be read, it runs back towards the pin.
            let anchor = if (angle - pin.angle).cos() > 0.0 {
                "start"
            } else {
                "end"
            };
            self.text(end + along * 1.5, &pin.text, 3.5, angle, anchor);
        }
    }

    fn wire(&mut self, points: &[(f64, f64)]) {
        let points: Vec<Pt> = points.iter().map(|&(x, y)| Pt::new(x, y)).collect();
        self.line(&points, LINE, BLACK);
    }

    fn ground(&mut self, x: f64, y: f64) {
        self.wire(&[(x, y), (x, y - 4.0)]);
        for (y, half) in [(y - 4.0, 3.0), (y - 5.2, 2.0), (y - 6.4, 1.0)] {
            self.wire(&[(x - half, y), (x + half, y)]);
        }
    }

    fn power(&mut self, x: f64, y: f64, name: &str) {
        self.wire(&[(x, y), (x, y + 4.0)]);
        self.wire(&[(x - 3.0, y + 4.0), (x + 3.0, y + 4.0)]);
        self.text(Pt::new(x, y + 7.5), name, 4.0, 0.0, "middle");
    }

    fn net_label(&mut self, x: f64, y: f64, name: &str) {
        let at = Pt::new(x + 1.0, y + 2.5);
        self.text(at, name, 4.0, 0.0, "start");
        self.wire(&[(x, y), (x + name.len() as f64 * 2.6 + 2.0, y)]);
    }

    fn line(&mut self, points: &[Pt], width: f64, colour: &str) {
        let points: Vec<String> = points
            .iter()
            .map(|p| format!("{:.3} {:.3}", p.x, TALL - p.y))
            .collect();
        let _ = writeln!(
            self.svg,
            r#"<path d="M{}" fill="none" stroke="{colour}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>"#,
            points.join("L")
        );
    }

    /// `text` turned by `angle`, half its height each side of `at` and `at`
    /// its `anchor`: SVG's `start`, `middle` or `end`.
    fn text(&mut self, at: Pt, text: &str, size: f64, angle: f64, anchor: &str) {
        let text = text.replace('&', "&amp;").replace('<', "&lt;");
        let _ = writeln!(
            self.svg,
            r#"<text transform="translate({:.3} {:.3}) rotate({:.3})" font-size="{size}" text-anchor="{anchor}" dominant-baseline="central">{text}</text>"#,
            at.x,
            TALL - at.y,
            -angle.to_degrees()
        );
    }
}

#[cfg(test)]
mod tests {
    use ecad_library::library_folder;

    use super::*;

    #[test]
    fn the_cover_is_drawn_from_the_library_with_no_hidden_labels() {
        let svg = svg(&library_folder()).unwrap();
        for shown in ["U1", "330Ω", "SW1", "100nF", "UART", "SWDIO"] {
            assert!(svg.contains(&format!(">{shown}</text>")), "{shown}");
        }
        assert!(!svg.contains(">XIAO-nRF54LM20A</text>"));
        let png = draw(&library_folder()).unwrap();
        let picture = tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert_eq!((picture.width(), picture.height()), (1280, 640));
    }
}
