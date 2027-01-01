//! How the drawing is coloured: the schematic's theme, the copper's, and how
//! strongly pours are filled. The themes are for every drawing, kept in the
//! state folder; the pours' shade is saved with each.

use crate::layer_look::{self, LayerLook};
use crate::sheet_theme::{self, SheetTheme};
use crate::sheet_view::pours::PourShade;

/// How the drawing is coloured.
pub(crate) struct Looks {
    /// Whether copper is drawn opaque, and keeps its colours when the board
    /// is turned over, and its theme.
    copper: LayerLook,
    sheet: SheetTheme,
    /// How strongly pours are filled on screen.
    pours: PourShade,
}

impl Looks {
    /// As last chosen.
    pub(crate) fn new() -> Self {
        Self {
            copper: layer_look::chosen(),
            sheet: sheet_theme::chosen(),
            pours: Default::default(),
        }
    }

    pub(crate) fn copper(&self) -> LayerLook {
        self.copper
    }

    /// Have the copper look as `look` says, and remember it.
    pub(crate) fn choose_copper(&mut self, look: LayerLook) {
        self.copper = look;
        layer_look::remember(look);
    }

    /// Switch the copper between opaque and see-through.
    pub(crate) fn toggle_opaque(&mut self) {
        let opaque = !self.copper.opaque;
        self.choose_copper(LayerLook {
            opaque,
            ..self.copper
        });
    }

    /// Switch between each layer keeping its colour when the board is turned
    /// over and the colours turning over with it.
    pub(crate) fn toggle_turn_colours(&mut self) {
        let turn_colours = !self.copper.turn_colours;
        self.choose_copper(LayerLook {
            turn_colours,
            ..self.copper
        });
    }

    pub(crate) fn sheet(&self) -> SheetTheme {
        self.sheet
    }

    /// Draw the schematic in `theme`, and remember it.
    pub(crate) fn choose_sheet(&mut self, theme: SheetTheme) {
        self.sheet = theme;
        sheet_theme::remember(theme);
    }

    pub(crate) fn pours(&self) -> PourShade {
        self.pours
    }

    /// Fill pours as strongly as `shade` says.
    pub(crate) fn shade_pours(&mut self, shade: PourShade) {
        self.pours = shade;
    }
}
