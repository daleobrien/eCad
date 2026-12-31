//! The board's colour themes: eCad's own, and ones that look as other PCB
//! programs do. A theme is colours only: what's see-through, how strong the
//! pours are and whether colours turn over with the board are choices of
//! their own. The one in use is kept with those (`layer_look`).

use ecad_core::FootprintLayer;
use gpui::Rgba;

/// A theme that can be chosen, in the order they're offered.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum BoardTheme {
    #[default]
    Ecad,
    Kicad,
    Altium,
    EasyEda,
    LibrePcb,
    Nord,
}

/// What a theme draws the board in.
#[derive(Debug, PartialEq)]
pub(crate) struct BoardColours {
    /// The board itself.
    pub board: Rgba,
    /// The front's copper, and the back's.
    pub faces: [Rgba; 2],
    /// The inner copper, used in turn from the layer next to the front.
    pub inner: [Rgba; 6],
    /// Vias and through-hole pads; `None` for the copper of the face looked
    /// at.
    pub plated: Option<Rgba>,
    /// Surface pads the solder mask leaves open, on the face in front; `None`
    /// for their layer's copper.
    pub exposed: Option<Rgba>,
    /// A via's hole, and the wall round it if it's drawn.
    pub via_hole: Rgba,
    pub via_wall: Option<Rgba>,
    /// A through-hole pad's hole, or `None` for what's behind the board, and
    /// the wall round it if it's drawn.
    pub pad_hole: Option<Rgba>,
    pub pad_wall: Option<Rgba>,
    /// The front's silkscreen, and the back's.
    pub silk: [Rgba; 2],
    pub fab: Rgba,
    pub courtyard: Rgba,
    pub user: Rgba,
    /// How far a pour's fill is from the board's colour to its layer's.
    pub pour_shade: f32,
}

/// The colour written `0xrrggbb`.
pub(crate) const fn hex(value: u32) -> Rgba {
    Rgba {
        r: ((value >> 16) & 0xff) as f32 / 255.0,
        g: ((value >> 8) & 0xff) as f32 / 255.0,
        b: (value & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// Every colour of copper stands out on the board at 4 to 1 or better, inner
/// neighbours are told apart by lightness as well as hue, and what goes
/// through the board is gold, as is the bare copper of the pads on the face in
/// front. Pours go only halfway to their layer's colour,
/// so a big one stays dark and the tracks on and under it stand out. The
/// back's silkscreen has a tint of its copper's blue.
static ECAD: BoardColours = BoardColours {
    board: hex(0x1c2430),
    faces: [hex(0xe5534b), hex(0x3f86ea)],
    inner: [
        hex(0x4fc487),
        hex(0xd58ae6),
        hex(0xe39a3b),
        hex(0x2fb8b8),
        hex(0xf29bc4),
        hex(0xa8a832),
    ],
    plated: Some(hex(0xe9c04a)),
    exposed: Some(hex(0xe9c04a)),
    via_hole: hex(0x11161e),
    via_wall: None,
    pad_hole: None,
    pad_wall: None,
    silk: [hex(0xf2f5f7), hex(0xa9c4f0)],
    fab: hex(0xb3c7e0),
    courtyard: hex(0xf594db),
    user: hex(0xf5db73),
    pour_shade: 0.5,
};

/// KiCad 9's default theme.
static KICAD: BoardColours = BoardColours {
    board: hex(0x001023),
    faces: [hex(0xc83434), hex(0x4d7fc4)],
    inner: [
        hex(0x7fc87f),
        hex(0xce7d2c),
        hex(0x4fcbcb),
        hex(0xdb628b),
        hex(0xa7a5c6),
        hex(0x28ccd9),
    ],
    plated: None,
    exposed: None,
    via_hole: hex(0xe3b72e),
    via_wall: Some(hex(0xececec)),
    pad_hole: Some(hex(0x001023)),
    pad_wall: Some(hex(0xe3b72e)),
    silk: [hex(0xf2eda1), hex(0xe8b2a7)],
    fab: hex(0xafafaf),
    courtyard: hex(0xff26e2),
    user: hex(0xc2c2c2),
    pour_shade: 1.0,
};

/// Altium Designer's default colours; its mechanical layers have no fixed
/// use, so the fab and notes colours are a choice from them.
static ALTIUM: BoardColours = BoardColours {
    board: hex(0x000000),
    faces: [hex(0xff0000), hex(0x0000ff)],
    inner: [
        hex(0xbc8e00),
        hex(0x70dbfa),
        hex(0x00cc66),
        hex(0x9966ff),
        hex(0x00ffff),
        hex(0x800080),
    ],
    plated: Some(hex(0xc0c0c0)),
    exposed: None,
    via_hole: hex(0x816200),
    via_wall: None,
    pad_hole: Some(hex(0x009190)),
    pad_wall: None,
    silk: [hex(0xffff00), hex(0x808000)],
    fab: hex(0x008000),
    courtyard: hex(0xff00ff),
    user: hex(0x808000),
    pour_shade: 1.0,
};

/// EasyEDA's default colours; it has no courtyard or notes to match.
static EASYEDA: BoardColours = BoardColours {
    board: hex(0x000000),
    faces: [hex(0xff0000), hex(0x0000ff)],
    inner: [
        hex(0x999966),
        hex(0x008000),
        hex(0x00ff00),
        hex(0xbc8e00),
        hex(0x70dbfa),
        hex(0x00cc66),
    ],
    plated: Some(hex(0xc0c0c0)),
    exposed: None,
    via_hole: hex(0x222222),
    via_wall: None,
    pad_hole: Some(hex(0x222222)),
    pad_wall: None,
    silk: [hex(0xffcc00), hex(0x66cc33)],
    fab: hex(0xc0c0c0),
    courtyard: hex(0xff00ff),
    user: hex(0xffffff),
    pour_shade: 1.0,
};

/// LibrePCB's dark scheme.
static LIBREPCB: BoardColours = BoardColours {
    board: hex(0x000000),
    faces: [hex(0xcc0802), hex(0x4578cc)],
    inner: [
        hex(0xcc57ff),
        hex(0xe50063),
        hex(0xee5c9b),
        hex(0xe2a1ff),
        hex(0xa70049),
        hex(0x7b20a3),
    ],
    plated: Some(hex(0x6db515)),
    exposed: None,
    via_hole: hex(0xffffff),
    via_wall: None,
    pad_hole: Some(hex(0xffffff)),
    pad_wall: None,
    silk: [hex(0xffffff), hex(0xffffff)],
    fab: hex(0xfbc697),
    courtyard: hex(0xff00ff),
    user: hex(0xe59500),
    pour_shade: 0.6,
};

/// The Nord theme for KiCad (pointhi's kicad-color-schemes).
static NORD: BoardColours = BoardColours {
    board: hex(0x2e3440),
    faces: [hex(0xb3474d), hex(0x5e81ac)],
    inner: [
        hex(0xebcb8b),
        hex(0xa3be8c),
        hex(0xc20000),
        hex(0x008484),
        hex(0x008400),
        hex(0x000084),
    ],
    plated: Some(hex(0xd8dee9)),
    exposed: None,
    via_hole: hex(0x806600),
    via_wall: None,
    pad_hole: Some(hex(0x2e3440)),
    pad_wall: Some(hex(0x806600)),
    silk: [hex(0xc47b99), hex(0x918ac3)],
    fab: hex(0x798596),
    courtyard: hex(0xc2c2c2),
    user: hex(0xd8dee9),
    pour_shade: 1.0,
};

impl BoardTheme {
    pub(crate) const ALL: [Self; 6] = [
        Self::Ecad,
        Self::Kicad,
        Self::Altium,
        Self::EasyEda,
        Self::LibrePcb,
        Self::Nord,
    ];

    pub(crate) fn colours(self) -> &'static BoardColours {
        match self {
            Self::Ecad => &ECAD,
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
            Self::Ecad => {
                "Clear colours on dark slate. Vias and pads are gold, but for the far \
                 face's pads, which take its colour, and pours are kept dark so tracks stand out."
            }
            Self::Kicad => {
                "As KiCad's default: softer red and blue on navy, with gold holes in \
                 copper-coloured vias."
            }
            Self::Altium => {
                "As Altium Designer: pure red and blue on black, with silver vias. The \
                 blue is hard to see on black."
            }
            Self::EasyEda => {
                "As EasyEDA: pure red and blue on black, silver vias, and yellow and \
                 green silkscreen."
            }
            Self::LibrePcb => {
                "As LibrePCB's dark scheme: deep red and blue on black, with green pads \
                 and vias."
            }
            Self::Nord => "A soft community theme for KiCad: muted colours on blue-grey.",
        }
    }

    /// The word for it in the state folder.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Ecad => "ecad",
            Self::Kicad => "kicad",
            Self::Altium => "altium",
            Self::EasyEda => "easyeda",
            Self::LibrePcb => "librepcb",
            Self::Nord => "nord",
        }
    }

    /// The theme `word` names, if there's one.
    pub(crate) fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|theme| theme.word().eq_ignore_ascii_case(word.trim()))
    }
}

/// The darkest and lightest grey a colour is taken for, before it's quietened:
/// a pure blue is nearly black, and would be lost on a dark board.
const GREYS: (f32, f32) = (130.0 / 255.0, 215.0 / 255.0);

/// How far a grey layer is from the board's colour to its grey.
const GREY_STRENGTH: f32 = 0.55;

/// How much light `color` gives off, from black's 0 to white's 1.
pub(crate) fn luminance(color: Rgba) -> f32 {
    let linear = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// How light `color` looks, as the grey as light.
fn lightness(color: Rgba) -> f32 {
    let y = luminance(color);
    if y <= 0.003_130_8 {
        y * 12.92
    } else {
        1.055 * y.powf(1.0 / 2.4) - 0.055
    }
}

impl BoardColours {
    /// `color` gone `far` of the way from the board's colour.
    pub(crate) fn off_board(&self, color: Rgba, far: f32) -> Rgba {
        let mix = |board: f32, c: f32| board + (c - board) * far;
        Rgba {
            r: mix(self.board.r, color.r),
            g: mix(self.board.g, color.g),
            b: mix(self.board.b, color.b),
            a: color.a,
        }
    }

    /// `color` as a layer not worked on has it when those are in grey: a
    /// quiet grey, lighter for a lighter colour, as see-through as it was.
    pub(crate) fn quiet(&self, color: Rgba) -> Rgba {
        let v = lightness(color).clamp(GREYS.0, GREYS.1);
        let grey = Rgba {
            r: v,
            g: v,
            b: v,
            a: color.a,
        };
        self.off_board(grey, GREY_STRENGTH)
    }

    /// The colour of drawing on `layer`: the back's when `back`.
    pub(crate) fn drawing(&self, layer: FootprintLayer, back: bool) -> Rgba {
        match layer {
            FootprintLayer::Silk => self.silk[usize::from(back)],
            FootprintLayer::Fab => self.fab,
            FootprintLayer::Courtyard => self.courtyard,
            FootprintLayer::User => self.user,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_theme_is_found_by_its_word() {
        for theme in BoardTheme::ALL {
            assert_eq!(BoardTheme::from_word(theme.word()), Some(theme));
            assert!(!theme.name().is_empty() && !theme.help().is_empty());
        }
        assert_eq!(BoardTheme::from_word(" KiCad\n"), Some(BoardTheme::Kicad));
        assert_eq!(BoardTheme::from_word("neon"), None);
    }

    #[test]
    fn grey_layers_show_on_every_themes_board() {
        for theme in BoardTheme::ALL {
            let colours = theme.colours();
            let board = lightness(colours.board);
            for color in colours.faces.into_iter().chain(colours.inner) {
                let grey = colours.quiet(color);
                assert!(lightness(grey) > board + 0.15, "{theme:?} {color:?}");
                // No hue but the board's own.
                let own = colours.board.b - colours.board.r;
                assert!((grey.b - grey.r).abs() <= own.abs() * 0.5);
                assert_eq!(grey.a, color.a);
            }
        }
        // Lighter colours are lighter greys.
        let ecad = BoardTheme::Ecad.colours();
        let [front, _] = ecad.faces;
        assert!(lightness(ecad.quiet(ecad.inner[0])) > lightness(ecad.quiet(front)));
    }

    #[test]
    fn colours_read_as_written() {
        let c = hex(0xff8000);
        assert_eq!((c.r, c.b, c.a), (1.0, 0.0, 1.0));
        assert!((c.g - 128.0 / 255.0).abs() < 1e-6);
    }
}
