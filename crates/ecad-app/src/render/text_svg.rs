//! Turned text as SVG. GPUI 0.2.2 cannot rotate shaped text (`paint_glyph`
//! always draws upright), but `Window::paint_svg` takes a
//! `TransformationMatrix` and its SVG renderer draws `<text>` with the app's
//! own fonts ([`crate::fonts`]). So a run of turned text is named by an asset path that carries all
//! it needs (font size, measured box, text), and the app's asset source writes
//! the SVG from the path alone.

use std::fmt::Write;

/// Asset paths for turned text start with this.
pub const PREFIX: &str = "ecad-text/";

/// Fonts tried in order by the SVG renderer: the app's own, then what the
/// system has.
const SANS_FAMILY: &str = "Inter, 'Helvetica Neue', Helvetica, Arial, sans-serif";
const MONO_FAMILY: &str = "'JetBrains Mono', Menlo, Monaco, monospace";

/// How drawing text is set: plain, bold (a part's reference), or monospaced
/// (pin names and numbers).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Sans,
    Bold,
    Mono,
}

impl Face {
    /// The letter naming the face in an asset path.
    fn code(self) -> &'static str {
        match self {
            Face::Sans => "s",
            Face::Bold => "b",
            Face::Mono => "m",
        }
    }

    fn from_code(code: &str) -> Option<Face> {
        [Face::Sans, Face::Bold, Face::Mono]
            .into_iter()
            .find(|face| face.code() == code)
    }

    /// The SVG font family and weight.
    fn svg_font(self) -> (&'static str, u16) {
        match self {
            Face::Sans => (SANS_FAMILY, 400),
            Face::Bold => (SANS_FAMILY, 600),
            Face::Mono => (MONO_FAMILY, 400),
        }
    }
}

/// One run of text, in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgText {
    pub text: String,
    pub face: Face,
    pub font: f64,
    /// Advance width of the text.
    pub width: f64,
    /// Line height and baseline (from the top) of the font.
    pub height: f64,
    pub ascent: f64,
}

impl SvgText {
    /// The SVG's box: the text's own box with half an em spare each side, so a
    /// slightly wider fallback font is not clipped.
    pub fn box_size(&self) -> (f64, f64) {
        (self.width + self.font, self.height)
    }

    /// The asset path naming this text.
    pub fn path(&self) -> String {
        let mut path = format!(
            "{PREFIX}{}/{:.3}/{:.3}/{:.3}/{:.3}/",
            self.face.code(),
            self.font,
            self.width,
            self.height,
            self.ascent
        );
        for b in self.text.bytes() {
            let _ = write!(path, "{b:02x}");
        }
        path
    }

    /// The text named by an asset path, or `None` for any other path.
    pub fn from_path(path: &str) -> Option<SvgText> {
        let mut parts = path.strip_prefix(PREFIX)?.split('/');
        let face = Face::from_code(parts.next()?)?;
        let mut number = || parts.next()?.parse::<f64>().ok();
        let (font, width, height, ascent) = (number()?, number()?, number()?, number()?);
        let hex = parts.next()?;
        if parts.next().is_some() || hex.len() % 2 != 0 || font <= 0.0 || height <= 0.0 {
            return None;
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
            .collect::<Option<Vec<u8>>>()?;
        Some(SvgText {
            text: String::from_utf8(bytes).ok()?,
            face,
            font,
            width,
            height,
            ascent,
        })
    }

    /// The SVG document: the text centred across its box, black on clear (GPUI
    /// uses it as a mask and paints it in the ink colour).
    pub fn svg(&self) -> String {
        let (w, h) = self.box_size();
        let (family, weight) = self.face.svg_font();
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" \
             viewBox=\"0 0 {w} {h}\"><text x=\"{x}\" y=\"{y}\" font-family=\"{family}\" \
             font-weight=\"{weight}\" font-size=\"{f}\" text-anchor=\"middle\" fill=\"#000\">{t}</text></svg>",
            x = w / 2.0,
            y = self.ascent,
            f = self.font,
            t = escape(&self.text),
        )
    }
}

/// Text made safe to put inside an XML element.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(text: &str) -> SvgText {
        SvgText {
            text: text.to_string(),
            face: Face::Sans,
            font: 3.5,
            width: 12.25,
            height: 4.125,
            ascent: 3.25,
        }
    }

    #[test]
    fn path_round_trips() {
        for text in ["R1", "A<&>\"'/ b", "µΩ±", ""] {
            for face in [Face::Sans, Face::Bold, Face::Mono] {
                let t = SvgText {
                    face,
                    ..sample(text)
                };
                let path = t.path();
                assert!(path.starts_with(PREFIX));
                assert_eq!(SvgText::from_path(&path), Some(t));
            }
        }
    }

    #[test]
    fn other_paths_are_not_text() {
        assert_eq!(SvgText::from_path("icons/wire.svg"), None);
        assert_eq!(SvgText::from_path("ecad-text/s/1/2/3/4/abc"), None);
        assert_eq!(SvgText::from_path("ecad-text/s/1/2/3/4/zz"), None);
        assert_eq!(SvgText::from_path("ecad-text/s/0/2/3/4/41"), None);
        assert_eq!(SvgText::from_path("ecad-text/s/1/2/3/4/41/x"), None);
        assert_eq!(SvgText::from_path("ecad-text/s/1/2/3/41"), None);
        assert_eq!(SvgText::from_path("ecad-text/x/1/2/3/4/41"), None);
        assert_eq!(SvgText::from_path("ecad-text/1/2/3/4/41"), None);
        assert!(SvgText::from_path("ecad-text/m/1/2/3/4/41").is_some());
    }

    #[test]
    fn svg_centres_escaped_text_in_a_padded_box() {
        let t = sample("a<b");
        assert_eq!(t.box_size(), (15.75, 4.125));
        let svg = t.svg();
        assert!(svg.contains("width=\"15.75\" height=\"4.125\""));
        assert!(svg.contains("viewBox=\"0 0 15.75 4.125\""));
        assert!(svg.contains("x=\"7.875\" y=\"3.25\""));
        assert!(svg.contains("font-size=\"3.5\""));
        assert!(svg.contains(">a&lt;b</text>"));
    }

    #[test]
    fn faces_set_family_and_weight() {
        let bold = SvgText {
            face: Face::Bold,
            ..sample("R1")
        }
        .svg();
        assert!(bold.contains("font-weight=\"600\""));
        let mono = SvgText {
            face: Face::Mono,
            ..sample("VIN")
        }
        .svg();
        assert!(mono.contains("JetBrains Mono"));
        assert!(mono.contains("font-weight=\"400\""));
    }
}
