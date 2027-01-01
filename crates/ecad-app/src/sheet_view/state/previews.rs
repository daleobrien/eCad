//! An edit to the whole drawing being set up in a card, shown there before
//! it's made: numbering the parts, finding and replacing text, and a new part
//! from a pin table. Opening one puts the others away.

use ecad_core::annotate::AnnotateMode;
use ecad_core::pin_table::PinTable;

use crate::sheet_view::replace_panel::ReplaceSettings;

/// The edit being set up, if one is.
#[derive(Default)]
pub(crate) struct Previews {
    /// Edit ▸ Annotate Parts…: its preview, open in the Tidy activity.
    annotating: Option<AnnotateMode>,
    /// Edit ▸ Find and Replace…: what it's set to, while its card is open.
    replacing: Option<ReplaceSettings>,
    /// Tools ▸ New Part from Pin Table: the table read, while its card is
    /// open.
    pin_table: Option<PinTable>,
}

impl Previews {
    /// How the parts are to be numbered, while that's previewed.
    pub(crate) fn annotating(&self) -> Option<AnnotateMode> {
        self.annotating
    }

    pub(crate) fn open_annotate(&mut self) {
        *self = Self::default();
        self.annotate_by(AnnotateMode::FillGaps);
    }

    /// Number them by `mode`.
    pub(crate) fn annotate_by(&mut self, mode: AnnotateMode) {
        self.annotating = Some(mode);
    }

    /// Put the numbering away. How it was to be done.
    pub(crate) fn close_annotate(&mut self) -> Option<AnnotateMode> {
        self.annotating.take()
    }

    /// What's to be replaced, while Find and Replace is open.
    pub(crate) fn replacing(&self) -> Option<&ReplaceSettings> {
        self.replacing.as_ref()
    }

    /// The same, to change.
    pub(crate) fn replacing_mut(&mut self) -> Option<&mut ReplaceSettings> {
        self.replacing.as_mut()
    }

    pub(crate) fn open_replace(&mut self) {
        *self = Self {
            replacing: Some(ReplaceSettings::default()),
            ..Self::default()
        };
    }

    /// Put Find and Replace away. What it was set to.
    pub(crate) fn close_replace(&mut self) -> Option<ReplaceSettings> {
        self.replacing.take()
    }

    /// The pin table a part is to be made from.
    pub(crate) fn pin_table(&self) -> Option<&PinTable> {
        self.pin_table.as_ref()
    }

    /// A part from a pin table was asked for: put the others away, though
    /// there may be no table to open.
    pub(crate) fn clear_for_pin_table(&mut self) {
        self.annotating = None;
        self.replacing = None;
    }

    /// Show what would be made from `table`.
    pub(crate) fn open_pin_table(&mut self, table: PinTable) {
        self.pin_table = Some(table);
    }

    /// Put the pin table away, to make the part or not.
    pub(crate) fn close_pin_table(&mut self) -> Option<PinTable> {
        self.pin_table.take()
    }
}
