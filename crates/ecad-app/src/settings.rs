//! Project-wide appearance and interaction settings.
//!
//! The app's UI, schematic canvas and PCB colours live here so the whole
//! palette can be reviewed and changed in one place. Colours that belong to a
//! drawing or library file are document data, not settings, and stay in
//! `ecad-core`.

/// Colours for GPUI widgets, as `0xRRGGBB` values for [`gpui::rgb`].
pub(crate) mod palette {
    pub(crate) const WHITE: u32 = 0xffffff;
    pub(crate) const CLEAR: u32 = 0x00000000;
    pub(crate) const BLACK_ALPHA_15: u32 = 0x00000026;
    pub(crate) const BLACK_ALPHA_25: u32 = 0x00000040;
    pub(crate) const WHITE_ALPHA_69: u32 = 0xffffffb0;

    pub(crate) const ACCENT: u32 = 0x0a64e6;
    pub(crate) const INK: u32 = 0x1d1d1f;
    pub(crate) const INK_SOFT: u32 = 0x333333;

    pub(crate) const TEXT_QUIET: u32 = 0x6e6e73;
    pub(crate) const TEXT_MUTED: u32 = 0x707070;
    pub(crate) const TEXT_SUBTLE: u32 = 0x8a8a8e;
    pub(crate) const TAB_INK: u32 = 0x5f6368;
    pub(crate) const DISABLED: u32 = 0xb4b4b4;

    pub(crate) const BORDER: u32 = 0xcccccc;
    pub(crate) const BORDER_SWATCH: u32 = 0xc8c8c8;
    pub(crate) const BORDER_LIGHT: u32 = 0xd4d4d4;
    pub(crate) const BORDER_SOFT: u32 = 0xd6d6d6;
    pub(crate) const BORDER_PALE: u32 = 0xdddddd;
    pub(crate) const BORDER_CARD: u32 = 0xe0e0e0;
    pub(crate) const BORDER_PANEL: u32 = 0xe2e2e2;
    pub(crate) const BORDER_TOOLBAR: u32 = 0xdedede;

    pub(crate) const PANEL_BG: u32 = 0xfafafa;
    pub(crate) const TOOLBAR_BG: u32 = 0xf6f6f6;
    pub(crate) const TAB_BAR_BG: u32 = 0xf2f2f2;
    pub(crate) const TRACK_BG: u32 = 0xe6e6e6;
    pub(crate) const THUMB_BG: u32 = 0xf0f0f0;

    pub(crate) const HOVER_BG: u32 = 0xebebeb;
    pub(crate) const HOVER_BG_LIGHT: u32 = 0xe6e6e6;
    pub(crate) const HOVER_BG_PALE: u32 = 0xeeeeee;
    pub(crate) const HOVER_BG_STRONG: u32 = 0xd8d8d8;
    pub(crate) const HOVER_BG_SEARCH: u32 = 0xe4e4e4;
    pub(crate) const THUMB_HOVER: u32 = 0xdcdcdc;

    pub(crate) const ACTIVE_BG: u32 = 0xe3ecff;
    pub(crate) const ACTIVE_BG_ALT: u32 = 0xdbe7ff;
    pub(crate) const EDITING_BG: u32 = 0xd6e4ff;
    pub(crate) const SELECTION_BG: u32 = 0xb4d5fe;
    pub(crate) const SEARCH_ACTIVE_BG: u32 = 0xdde6f5;
    pub(crate) const SEARCH_HIGHLIGHT: u32 = 0xfde68a;
    pub(crate) const BANNER_BG: u32 = 0xe8f0ff;

    pub(crate) const TOOLTIP_BG: u32 = 0x303030;
    pub(crate) const HELP_TEXT: u32 = BORDER_SOFT;
    pub(crate) const EYE: u32 = 0x5f5e5a;
    pub(crate) const EYE_OFF: u32 = 0xb4b2a9;
    pub(crate) const EYE_OFF_LIGHT: u32 = 0xb0b0b0;

    pub(crate) const WARNING_BG: u32 = 0xfff6dc;
    pub(crate) const WARNING_BORDER: u32 = 0xd9c27a;
    pub(crate) const ERROR: u32 = 0xcc3333;
    pub(crate) const WARNING: u32 = 0xe08a1a;
    pub(crate) const SUCCESS: u32 = 0x2e8b57;
    pub(crate) const SUCCESS_BG: u32 = 0xe6f4ea;
    pub(crate) const ERROR_BG: u32 = 0xfdeaea;
    /// A count on a button's corner, and one of what's wrong.
    pub(crate) const COUNT_BG: u32 = 0xd8d8d8;
    pub(crate) const COUNT_WRONG_BG: u32 = 0xf9d6d6;
    pub(crate) const COUNT_WRONG: u32 = 0xa82424;

    pub(crate) const BOARD_EDGE_SWATCH: u32 = 0x29384a;
    pub(crate) const BOARD_HOLES_SWATCH: u32 = 0xefece6;
    pub(crate) const BOARD_RATSNEST_SWATCH: u32 = 0xcceaff;
}

/// Colours and drawing settings for the schematic canvas.
pub(crate) mod canvas {
    use gpui::Rgba;

    /// An opaque colour from `0xRRGGBB`.
    const fn hex(rgb: u32) -> Rgba {
        Rgba {
            r: ((rgb >> 16) & 0xff) as f32 / 255.0,
            g: ((rgb >> 8) & 0xff) as f32 / 255.0,
            b: (rgb & 0xff) as f32 / 255.0,
            a: 1.0,
        }
    }

    /// Net colours by class (signals stay in ink).
    pub(crate) const NET_POWER: Rgba = hex(0xc62828);
    pub(crate) const NET_GROUND: Rgba = hex(0x2e7d32);
    pub(crate) const NET_CLOCK: Rgba = hex(0x7b1fa2);
    pub(crate) const NET_FAST: Rgba = hex(0x00838f);
    /// Net colours by rail, in turn (round again after the last).
    pub(crate) const RAILS: [Rgba; 8] = [
        hex(0xc62828),
        hex(0xef6c00),
        hex(0x6a1b9a),
        hex(0x00838f),
        hex(0x1565c0),
        hex(0xad1457),
        hex(0x6d4c41),
        hex(0x558b2f),
    ];

    pub(crate) const SELECT: Rgba = Rgba {
        r: 0.0,
        g: 0.45,
        b: 1.0,
        a: 1.0,
    };
    pub(crate) const NET_LIT: Rgba = Rgba {
        r: 0.95,
        g: 0.45,
        b: 0.0,
        a: 1.0,
    };
    pub(crate) const HOVER: Rgba = Rgba {
        r: 0.35,
        g: 0.65,
        b: 1.0,
        a: 1.0,
    };
    pub(crate) const INK: Rgba = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    pub(crate) const WHITE: Rgba = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    /// Ink for pale shapes on white, used by Arrange and library previews.
    pub(crate) const PALE_INK: Rgba = Rgba {
        r: 0.13,
        g: 0.13,
        b: 0.15,
        a: 1.0,
    };
    pub(crate) const GHOST_LINE: Rgba = Rgba {
        r: 0.04,
        g: 0.39,
        b: 0.90,
        a: 0.75,
    };
    pub(crate) const MISSING: Rgba = Rgba {
        r: 0.95,
        g: 0.62,
        b: 0.10,
        a: 1.0,
    };

    pub(crate) const WIRE_PREVIEW: Rgba = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.6,
    };
    pub(crate) const EDIT_SELECTION: Rgba = Rgba {
        r: 0.71,
        g: 0.84,
        b: 1.0,
        a: 1.0,
    };
    pub(crate) const ISSUE_ERROR: Rgba = Rgba {
        r: 0.85,
        g: 0.20,
        b: 0.20,
        a: 1.0,
    };
    /// Visual diff: parts and nets added, removed, changed.
    pub(crate) const DIFF_ADDED: Rgba = Rgba {
        r: 0.15,
        g: 0.65,
        b: 0.25,
        a: 1.0,
    };
    pub(crate) const DIFF_REMOVED: Rgba = Rgba {
        r: 0.85,
        g: 0.20,
        b: 0.20,
        a: 1.0,
    };
    pub(crate) const DIFF_CHANGED: Rgba = Rgba {
        r: 0.95,
        g: 0.55,
        b: 0.10,
        a: 1.0,
    };
    /// Pins that can swap (on the sheet): a ring.
    pub(crate) const SWAPPABLE: Rgba = Rgba {
        r: 0.95,
        g: 0.55,
        b: 0.10,
        a: 0.9,
    };
    /// Pins swapped (on the sheet), until reviewed.
    pub(crate) const SWAPPED: Rgba = Rgba {
        r: 0.95,
        g: 0.55,
        b: 0.10,
        a: 0.45,
    };
    pub(crate) const ISSUE_WARNING: Rgba = Rgba {
        r: 0.95,
        g: 0.55,
        b: 0.10,
        a: 1.0,
    };
    pub(crate) const GRID_DOT: Rgba = Rgba {
        r: 0.6,
        g: 0.6,
        b: 0.6,
        a: 1.0,
    };
    pub(crate) const SHEET_BORDER: Rgba = Rgba {
        r: 0.55,
        g: 0.55,
        b: 0.55,
        a: 1.0,
    };

    pub(crate) const THUMBNAIL_INK: Rgba = PALE_INK;
    pub(crate) const PREVIEW_INK: Rgba = PALE_INK;

    pub(crate) const TITLE_BLOCK_W: f64 = 130.0;
    pub(crate) const TITLE_BLOCK_H: f64 = 30.0;
    pub(crate) const GRID_STEP: f64 = 10.0;
    pub(crate) const GRID_HIDDEN: f32 = 6.0;
    pub(crate) const GRID_CLEAR: f32 = 40.0;
    pub(crate) const NET_DOT: f64 = 0.75;
    pub(crate) const MEASURE_SCALE: f32 = 10.0;
    pub(crate) const QUIET_LABEL: f32 = 0.55;
    pub(crate) const THUMBNAIL_FILL: f32 = 0.85;
}

/// Colours and drawing settings for the PCB canvas.
pub(crate) mod board {
    use gpui::Rgba;

    pub(crate) const INNER_COLORS: [(f32, f32, f32); 6] = [
        (0.20, 0.60, 0.30),
        (0.65, 0.35, 0.75),
        (0.85, 0.55, 0.10),
        (0.10, 0.60, 0.65),
        (0.75, 0.30, 0.50),
        (0.50, 0.50, 0.15),
    ];
    /// Copper on the face being looked at, pads and tracks alike: gold, as
    /// a plated board looks (the top from above, the bottom from below).
    pub(crate) const NEAR_COPPER: Rgba = Rgba {
        r: 0.85,
        g: 0.68,
        b: 0.22,
        a: 0.9,
    };
    /// Copper on the face turned away, seen through the board.
    pub(crate) const FAR_COPPER: Rgba = Rgba {
        r: 0.30,
        g: 0.52,
        b: 1.0,
        a: 0.8,
    };
    pub(crate) const PAPER: Rgba = Rgba {
        r: 0.937,
        g: 0.925,
        b: 0.902,
        a: 1.0,
    };
    pub(crate) const HOLE_RIM: Rgba = Rgba {
        r: 0.16,
        g: 0.22,
        b: 0.28,
        a: 1.0,
    };
    pub(crate) const FRAME_EDGE: Rgba = Rgba {
        r: 0.71,
        g: 0.68,
        b: 0.635,
        a: 1.0,
    };
    pub(crate) const NET_LIT: Rgba = Rgba {
        r: 0.30,
        g: 0.95,
        b: 1.0,
        a: 0.9,
    };
    /// The board's colour on screen: a light grey with a touch of green
    /// (#aab0a0), so copper, pads and keep-outs stand out on it.
    pub(crate) const SOLDER_MASK: Rgba = Rgba {
        r: 0.667,
        g: 0.690,
        b: 0.627,
        a: 1.0,
    };
    pub(crate) const VIA: Rgba = Rgba {
        r: 0.55,
        g: 0.55,
        b: 0.55,
        a: 1.0,
    };
    pub(crate) const VIA_HOLE: Rgba = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    pub(crate) const RATSNEST: Rgba = Rgba {
        r: 0.80,
        g: 0.92,
        b: 1.0,
        a: 0.85,
    };
    /// Behind a bundle's count.
    pub(crate) const RATSNEST_BADGE: Rgba = Rgba {
        r: 0.10,
        g: 0.16,
        b: 0.24,
        a: 0.9,
    };
    /// Rings where connections on different nets cross.
    pub(crate) const CROSSING: Rgba = Rgba {
        r: 1.0,
        g: 0.45,
        b: 0.35,
        a: 0.9,
    };
    /// Crowded squares, shaded more the more connections pass.
    pub(crate) const CONGESTION: Rgba = Rgba {
        r: 1.0,
        g: 0.35,
        b: 0.2,
        a: 1.0,
    };
    pub(crate) const PAPER_DOT: Rgba = Rgba {
        r: 0.62,
        g: 0.59,
        b: 0.54,
        a: 1.0,
    };
    pub(crate) const MASK_DOT: Rgba = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 0.45,
    };
    pub(crate) const MISSING_AMBER: Rgba = Rgba {
        r: 0.98,
        g: 0.72,
        b: 0.2,
        a: 1.0,
    };

    pub(crate) const SILK: (f32, f32, f32) = (0.95, 0.96, 0.97);
    pub(crate) const FAB: (f32, f32, f32) = (0.70, 0.78, 0.88);
    pub(crate) const COURTYARD: (f32, f32, f32) = (0.96, 0.58, 0.86);
    pub(crate) const USER: (f32, f32, f32) = (0.96, 0.86, 0.45);

    pub(crate) const FAR_FACE_ALPHA: f32 = 0.3;
    pub(crate) const GRID_PITCH: f64 = 2.54;
    pub(crate) const GRID_CLOSEST_PX: f32 = 6.0;
    pub(crate) const GRID_MOST_DOTS: usize = 40_000;
}

/// Shared interaction and layout settings.
pub(crate) mod ui {
    use std::time::Duration;

    pub(crate) const MIN_ZOOM: f32 = 0.05;
    pub(crate) const MAX_ZOOM: f32 = 64.0;
    pub(crate) const PICK_PIXELS: f32 = 6.0;

    pub(crate) const TOOLBAR_HEIGHT: f32 = 52.0;
    pub(crate) const TOP_CHROME: f32 = TOOLBAR_HEIGHT;
    pub(crate) const INSPECTOR_TOP: f32 = TOOLBAR_HEIGHT;
    pub(crate) const BOTTOM_CHROME: f32 = 34.0;
    /// The left panel's width: wide enough for the workflow cards.
    pub(crate) const LEFT_PANEL_WIDTH: f32 = 300.0;
    /// The activity bar's width, at the window's left edge.
    pub(crate) const ACTIVITY_BAR_WIDTH: f32 = 36.0;
    pub(crate) const INSPECTOR_WIDTH: f32 = 280.0;

    pub(crate) const TOOLBAR_PILL_HEIGHT: f32 = 38.0;
    pub(crate) const TOOLBAR_BUTTON_W: f32 = 36.0;
    pub(crate) const TOOLBAR_BUTTON_H: f32 = 30.0;
    pub(crate) const TOOLBAR_ICON_SIZE: f32 = 22.0;
    pub(crate) const TOOLBAR_WIDTHS: [f64; 8] = [0.1, 0.25, 0.35, 0.5, 0.7, 1.0, 1.5, 2.0];

    pub(crate) const FIELD_FONT: f32 = 14.0;
    pub(crate) const FIELD_RADIUS: f32 = 6.0;
    pub(crate) const FIELD_INSET: f32 = 5.0;
    pub(crate) const CARET_BLINK: Duration = Duration::from_millis(530);
}
