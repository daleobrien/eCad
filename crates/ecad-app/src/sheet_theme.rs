//! The schematic's colour themes: eCad's own black on white, a dark one, and
//! ones that look as other programs' schematics do. A theme is colours only,
//! and never changes a drawing: what's in the default ink is shown in the
//! theme's colour for its kind, and a colour the user gave stays. The one in
//! use is kept in `sheet-theme.txt` in the [state folder](crate::paths::state_dir).

use crate::board_theme::{hex, luminance};
use crate::paths;
use crate::settings::canvas;
use ecad_core::{disk, LabelField, Primitive, PrimitiveKind, RGBA};
use gpui::Rgba;

/// The file in the state folder that names the theme.
const CHOSEN_FILE: &str = "sheet-theme.txt";

/// A theme that can be chosen, in the order they're offered.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum SheetTheme {
    #[default]
    Ecad,
    Dark,
    Kicad,
    Altium,
    EasyEda,
    LibrePcb,
    Nord,
}

/// What a theme draws a sheet in.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct SheetColours {
    pub paper: Rgba,
    /// The grid's dots, before they fade as they crowd.
    pub dot: Rgba,
    /// The sheet's edge, and its title block.
    pub border: Rgba,
    pub title: Rgba,
    /// Symbols' outlines, and shapes drawn on the sheet.
    pub body: Rgba,
    /// Pins, with their names and numbers.
    pub pin: Rgba,
    pub wire: Rgba,
    pub bus: Rgba,
    pub junction: Rgba,
    /// Plain net labels, and power and ground symbols.
    pub label: Rgba,
    pub power: Rgba,
    /// A part's reference, its other labels, and text of no part's field.
    pub reference: Rgba,
    pub value: Rgba,
    pub text: Rgba,
}

const BLACK: Rgba = hex(0x000000);

/// Black on white, as it prints.
static ECAD: SheetColours = SheetColours {
    paper: hex(0xffffff),
    dot: hex(0x999999),
    border: hex(0x8c8c8c),
    title: hex(0x1a1a1a),
    body: BLACK,
    pin: BLACK,
    wire: BLACK,
    bus: BLACK,
    junction: BLACK,
    label: BLACK,
    power: BLACK,
    reference: BLACK,
    value: BLACK,
    text: BLACK,
};

/// Clear colours on the slate of eCad's own board.
static DARK: SheetColours = SheetColours {
    paper: hex(0x1c2430),
    dot: hex(0x7c8aa0),
    border: hex(0x66758c),
    title: hex(0xaebbcd),
    body: hex(0xd3dce8),
    pin: hex(0xa9b8cc),
    wire: hex(0x5fd08f),
    bus: hex(0xb79cf2),
    junction: hex(0x5fd08f),
    label: hex(0xf0c75e),
    power: hex(0xf58a7c),
    reference: hex(0xffffff),
    value: hex(0xd3dce8),
    text: hex(0xb9c6d8),
};

/// After KiCad's default theme.
static KICAD: SheetColours = SheetColours {
    paper: hex(0xf5f4ef),
    dot: hex(0x909090),
    border: hex(0x840000),
    title: hex(0x840000),
    body: hex(0x840000),
    pin: hex(0x840000),
    wire: hex(0x009600),
    bus: hex(0x000084),
    junction: hex(0x009600),
    label: hex(0x0f0f0f),
    power: hex(0x840000),
    reference: hex(0x006464),
    value: hex(0x006464),
    text: hex(0x0000c2),
};

/// After Altium Designer.
static ALTIUM: SheetColours = SheetColours {
    paper: hex(0xfffcf8),
    dot: hex(0x9a9a9a),
    border: hex(0x000000),
    title: hex(0x000000),
    body: hex(0x800000),
    pin: hex(0x000000),
    wire: hex(0x000080),
    bus: hex(0x000080),
    junction: hex(0x000080),
    label: hex(0x800000),
    power: hex(0x800000),
    reference: hex(0x000080),
    value: hex(0x000080),
    text: hex(0x000080),
};

/// After EasyEDA.
static EASYEDA: SheetColours = SheetColours {
    paper: hex(0xffffff),
    dot: hex(0x999999),
    border: hex(0x880000),
    title: hex(0x880000),
    body: hex(0x880000),
    pin: hex(0x880000),
    wire: hex(0x008800),
    bus: hex(0x008800),
    junction: hex(0xcc0000),
    label: hex(0x0000ff),
    power: hex(0x000000),
    reference: hex(0x000080),
    value: hex(0x000080),
    text: hex(0x0000ff),
};

/// After LibrePCB's light scheme.
static LIBREPCB: SheetColours = SheetColours {
    paper: hex(0xffffff),
    dot: hex(0x999999),
    border: hex(0x000000),
    title: hex(0x000000),
    body: hex(0x800000),
    pin: hex(0x404040),
    wire: hex(0x008000),
    bus: hex(0x007fdf),
    junction: hex(0x008000),
    label: hex(0x008000),
    power: hex(0x008000),
    reference: hex(0x202020),
    value: hex(0x404040),
    text: hex(0x000000),
};

/// Nord's own palette (nordtheme.com), as the board's Nord has.
static NORD: SheetColours = SheetColours {
    paper: hex(0x2e3440),
    dot: hex(0x8a94a6),
    border: hex(0x7b88a1),
    title: hex(0xd8dee9),
    body: hex(0x81a1c1),
    pin: hex(0xd8dee9),
    wire: hex(0xa3be8c),
    bus: hex(0xb48ead),
    junction: hex(0xa3be8c),
    label: hex(0xebcb8b),
    power: hex(0xd08770),
    reference: hex(0x8fbcbb),
    value: hex(0xd8dee9),
    text: hex(0x88c0d0),
};

impl SheetTheme {
    pub(crate) const ALL: [Self; 7] = [
        Self::Ecad,
        Self::Dark,
        Self::Kicad,
        Self::Altium,
        Self::EasyEda,
        Self::LibrePcb,
        Self::Nord,
    ];

    pub(crate) fn colours(self) -> &'static SheetColours {
        match self {
            Self::Ecad => &ECAD,
            Self::Dark => &DARK,
            Self::Kicad => &KICAD,
            Self::Altium => &ALTIUM,
            Self::EasyEda => &EASYEDA,
            Self::LibrePcb => &LIBREPCB,
            Self::Nord => &NORD,
        }
    }

    /// Its name, as offered.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ecad => "eCad",
            Self::Dark => "eCad Dark",
            Self::Kicad => "KiCad",
            Self::Altium => "Altium",
            Self::EasyEda => "EasyEDA",
            Self::LibrePcb => "LibrePCB",
            Self::Nord => "Nord",
        }
    }

    /// What it looks like, in a sentence or two.
    pub(crate) fn help(self) -> &'static str {
        match self {
            Self::Ecad => "Black on white, as it prints.",
            Self::Dark => {
                "Pale symbols on dark slate, as eCad's board, with green wires and \
                 yellow net labels."
            }
            Self::Kicad => {
                "After KiCad's default: dark red symbols, green wires and teal \
                 references on warm white."
            }
            Self::Altium => "After Altium Designer: navy wires, dark red symbols and black pins.",
            Self::EasyEda => {
                "After EasyEDA: dark red symbols, green wires, red junctions and blue \
                 net labels."
            }
            Self::LibrePcb => {
                "After LibrePCB: dark red symbols, with green wires and net labels on \
                 white."
            }
            Self::Nord => "The Nord palette: muted colours on blue-grey.",
        }
    }

    /// The word for it in the state folder.
    fn word(self) -> &'static str {
        match self {
            Self::Ecad => "ecad",
            Self::Dark => "ecad-dark",
            Self::Kicad => "kicad",
            Self::Altium => "altium",
            Self::EasyEda => "easyeda",
            Self::LibrePcb => "librepcb",
            Self::Nord => "nord",
        }
    }

    /// The theme `word` names, if there's one.
    fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|theme| theme.word().eq_ignore_ascii_case(word.trim()))
    }
}

/// The theme chosen, eCad's own unless the file names another.
pub(crate) fn chosen() -> SheetTheme {
    paths::state_dir()
        .and_then(|dir| disk::read_to_string(dir.join(CHOSEN_FILE)).ok())
        .and_then(|text| SheetTheme::from_word(&text))
        .unwrap_or_default()
}

/// Remember the choice for next time. Not being able to is no matter: next
/// time starts as it was.
pub(crate) fn remember(theme: SheetTheme) {
    if let Some(dir) = paths::state_dir() {
        if disk::create_dir_all(&dir).is_ok() {
            let _ = disk::write(dir.join(CHOSEN_FILE), format!("{}\n", theme.word()));
        }
    }
}

/// The least contrast a colour not the theme's own has on dark paper.
const READABLE: f32 = 3.5;

/// How well `a` shows on `b`: 1 for not at all, 21 for black on white.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Whether `color` is a white or pale grey: the ink of drawings from when
/// eCad's sheet was navy.
fn pale_grey(color: RGBA) -> bool {
    let (r, g, b) = (color.r, color.g, color.b);
    color.luminance() > 0.7 && r.max(g).max(b) - r.min(g).min(b) < 0.05
}

impl SheetColours {
    pub(crate) fn is_dark(&self) -> bool {
        luminance(self.paper) < 0.18
    }

    /// What's selected, and what's under the pointer: lighter blues on dark
    /// paper, so they stand out there too.
    pub(crate) fn select(&self) -> Rgba {
        if self.is_dark() {
            hex(0x4da3ff)
        } else {
            canvas::SELECT
        }
    }

    pub(crate) fn hover(&self) -> Rgba {
        if self.is_dark() {
            hex(0xa3cfff)
        } else {
            canvas::HOVER
        }
    }

    /// These colours for a sheet whose nets are coloured by class or rail:
    /// every net starts in plain ink, so a theme's green wires aren't taken
    /// for ground.
    pub(crate) fn with_plain_nets(self) -> Self {
        // A dark theme's pins are a plain pale grey.
        let ink = if self.is_dark() { self.pin } else { BLACK };
        Self {
            wire: ink,
            junction: ink,
            label: ink,
            power: ink,
            ..self
        }
    }

    /// The colour `item` is drawn in: its own if it was given one that shows
    /// on this paper, and the theme's for its kind if it's in plain ink.
    pub(crate) fn of(&self, item: &Primitive) -> Rgba {
        let own = item.color;
        let lost = if self.is_dark() {
            pale_grey(own)
        } else {
            own.luminance() > 0.7
        };
        if own == RGBA::INK || lost {
            return self.ink(item);
        }
        self.readable(Rgba {
            r: own.r as f32,
            g: own.g as f32,
            b: own.b as f32,
            a: own.a as f32,
        })
    }

    /// The theme's colour for `item`'s kind.
    fn ink(&self, item: &Primitive) -> Rgba {
        match item.kind {
            PrimitiveKind::Wire => self.wire,
            PrimitiveKind::Bus => self.bus,
            PrimitiveKind::Pin => self.pin,
            PrimitiveKind::NetLabel if item.net_symbol().is_some() => self.power,
            PrimitiveKind::NetLabel => self.label,
            PrimitiveKind::Text => match item.field {
                Some(LabelField::Reference) => self.reference,
                Some(_) => self.value,
                None => self.text,
            },
            _ => self.body,
        }
    }

    /// `color`, made for white paper, as this paper has it: on a dark sheet
    /// a dark colour is lightened until it can be read.
    pub(crate) fn readable(&self, color: Rgba) -> Rgba {
        if !self.is_dark() {
            return color;
        }
        const STEPS: u8 = 20;
        let lighter = |step: u8| {
            let far = f32::from(step) / f32::from(STEPS);
            Rgba {
                r: color.r + (1.0 - color.r) * far,
                g: color.g + (1.0 - color.g) * far,
                b: color.b + (1.0 - color.b) * far,
                a: color.a,
            }
        };
        (0..=STEPS)
            .map(lighter)
            .find(|c| contrast(*c, self.paper) >= READABLE)
            .unwrap_or(color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_core::{NetStyle, Pt};

    fn item(kind: PrimitiveKind) -> Primitive {
        Primitive::new(kind, vec![Pt::ORIGIN, Pt::new(10.0, 0.0)])
    }

    #[test]
    fn each_theme_is_found_by_its_word() {
        for theme in SheetTheme::ALL {
            assert_eq!(SheetTheme::from_word(theme.word()), Some(theme));
            assert!(!theme.name().is_empty() && !theme.help().is_empty());
        }
        assert_eq!(SheetTheme::from_word(" KiCad\n"), Some(SheetTheme::Kicad));
        assert_eq!(SheetTheme::from_word("neon"), None);
    }

    #[test]
    fn everything_shows_on_every_themes_paper() {
        for theme in SheetTheme::ALL {
            let c = theme.colours();
            let own = [
                c.title,
                c.body,
                c.pin,
                c.wire,
                c.bus,
                c.junction,
                c.label,
                c.power,
                c.reference,
                c.value,
                c.text,
            ];
            for color in own {
                let shows = contrast(color, c.paper);
                assert!(shows >= 3.5, "{theme:?} {color:?}: {shows}");
            }
            let swaps = (0..4).map(canvas::swap_set);
            let nets = [
                canvas::NET_POWER,
                canvas::NET_GROUND,
                canvas::NET_CLOCK,
                canvas::NET_FAST,
            ];
            for color in canvas::RAILS.into_iter().chain(nets).chain(swaps) {
                // The orange rail has 3.1 on white, less on off-white.
                let shows = contrast(c.readable(color), c.paper);
                assert!(shows >= 2.7, "{theme:?} {color:?}: {shows}");
            }
            let least = if c.is_dark() { 4.5 } else { 3.5 };
            assert!(contrast(c.select(), c.paper) >= least, "{theme:?}");
        }
    }

    #[test]
    fn plain_ink_takes_the_themes_colour_for_its_kind() {
        let kicad = SheetTheme::Kicad.colours();
        assert_eq!(kicad.of(&item(PrimitiveKind::Wire)), kicad.wire);
        assert_eq!(kicad.of(&item(PrimitiveKind::Rectangle)), kicad.body);
        let mut label = item(PrimitiveKind::NetLabel);
        assert_eq!(kicad.of(&label), kicad.label);
        label.net_style = Some(NetStyle::Ground);
        assert_eq!(kicad.of(&label), kicad.power);
        let mut text = item(PrimitiveKind::Text);
        assert_eq!(kicad.of(&text), kicad.text);
        text.field = Some(LabelField::Reference);
        assert_eq!(kicad.of(&text), kicad.reference);
        // The old navy sheet's white ink is plain ink too.
        text.color = RGBA::new(1.0, 1.0, 1.0, 1.0);
        for theme in SheetTheme::ALL {
            assert_eq!(theme.colours().of(&text), theme.colours().reference);
        }
    }

    #[test]
    fn nets_start_plain_when_they_are_coloured_by_class() {
        for theme in SheetTheme::ALL {
            let colours = theme.colours().with_plain_nets();
            let wire = colours.of(&item(PrimitiveKind::Wire));
            let [low, high] = [f32::min, f32::max].map(|f| f(wire.r, f(wire.g, wire.b)));
            assert!(high - low < 0.15, "{theme:?}: a grey");
            assert!(contrast(wire, colours.paper) >= READABLE, "{theme:?}");
            assert_eq!(colours.body, theme.colours().body);
        }
        // Black on white is as it was.
        let ecad = SheetTheme::Ecad.colours();
        assert_eq!(ecad.with_plain_nets(), *ecad);
    }

    #[test]
    fn a_colour_given_stays_and_is_lightened_only_on_dark_paper() {
        let mut wire = item(PrimitiveKind::Wire);
        wire.color = RGBA::from_rgb8(0, 0, 0x99);
        let navy = hex(0x000099);
        assert_eq!(SheetTheme::Ecad.colours().of(&wire), navy);
        assert_eq!(SheetTheme::Kicad.colours().of(&wire), navy);
        let dark = SheetTheme::Dark.colours();
        let shown = dark.of(&wire);
        assert!(shown.b > shown.r && contrast(shown, dark.paper) >= READABLE);
        // One that shows already is as it was.
        wire.color = RGBA::from_rgb8(0xff, 0xcc, 0);
        assert_eq!(dark.of(&wire), hex(0xffcc00));
    }
}
