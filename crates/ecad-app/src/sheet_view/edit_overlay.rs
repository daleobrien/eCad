//! Where the in-place editor sits: over an on-sheet label or pin, over a
//! title-block cell, or the find box under the toolbar.

use super::*;

impl SheetView {
    /// The in-place editor box for what is being edited, in window pixels,
    /// or `None` when that is edited in the details panel instead.
    pub(crate) fn edit_overlay(&self) -> Option<EditOverlay> {
        let view = self.view();
        let sheet = self.drawing.sheet_size;
        self.editing.as_ref().and_then(|state| match &state.target {
            EditTarget::Item { part, item } | EditTarget::PinNumber { part, item } => {
                let page = self.drawing.pages.get(self.page_index)?;
                let part = page.parts.iter().find(|p| p.id == *part)?;
                let item = part.items.get(*item)?;
                // A pin's box goes over the name or the number being edited.
                let number = matches!(state.target, EditTarget::PinNumber { .. });
                let b = match item.pin_label_boxes() {
                    Some((number_box, _)) if number => number_box,
                    Some((_, name_box)) => name_box,
                    // A bus's name, where it's written.
                    None if item.kind == PrimitiveKind::Bus && item.points.len() >= 2 => {
                        ecad_core::bus::name_box(&item.points, item.text.trim())
                    }
                    None => item.bounds(),
                };
                let top_left = view.sp(Pt::new(b.x, b.max_y()));
                let x: f32 = top_left.x.into();
                let y: f32 = top_left.y.into();
                let w = view.len(b.w).max(60.0) + 10.0;
                let h = view.len(b.h).max(16.0) + 6.0;
                Some(EditOverlay {
                    x,
                    y,
                    w,
                    h,
                    text: state.buffer.text().to_string(),
                    caret: state.buffer.caret(),
                    selection: state.buffer.selection(),
                    caret_on: self.caret_on,
                    size_px: (5.0 * view.zoom).max(10.0),
                    boxed: false,
                })
            }
            EditTarget::Field { .. } | EditTarget::PartsField(_) | EditTarget::Shape { .. } => None,
            // Typed into its tab at the bottom.
            EditTarget::PageName(_) => None,
            // Typed into Find and Replace's card.
            EditTarget::Replace(_) => None,
            // Typed into the net card.
            EditTarget::NetName { .. } | EditTarget::NetValue { .. } => None,
            // Typed into the Rules card.
            EditTarget::RuleNet { .. } | EditTarget::RuleClass { .. } | EditTarget::FabLimit(_) => {
                None
            }
            // Typed into a part's Parameters or Pins.
            EditTarget::Supply { .. }
            | EditTarget::PartField { .. }
            | EditTarget::PinCurrent { .. } => None,
            // Typed into the Check tab, and the picked pour's card.
            EditTarget::Waiver | EditTarget::Pour { .. } | EditTarget::KeepoutName(_) => None,
            // Typed into the Block card.
            EditTarget::BlockSetting { .. } | EditTarget::BlockChoice { .. } => None,
            // Typed into the Variants cards.
            EditTarget::VariantName | EditTarget::VariantValue { .. } => None,
            // Typed into a part's Pin swaps card.
            EditTarget::PinSwaps { .. } => None,
            // Typed into a part's Datasheet card.
            EditTarget::Facts { .. } => None,
            // Typed at a pin's end, or in its Pins card.
            EditTarget::PinNet {
                part,
                item,
                on_sheet: true,
            } => self.pin_net_overlay(*part, *item),
            EditTarget::PinNet { .. } => None,
            EditTarget::BoardField(_)
            | EditTarget::PlacementField { .. }
            | EditTarget::PlacementsField(_)
            | EditTarget::Arrange { .. }
            | EditTarget::PartLocation { .. }
            | EditTarget::CopperField { .. }
            | EditTarget::DraftField { .. } => None,
            EditTarget::TitleField(field) => {
                let r = title_cell(sheet, (*field).cell());
                let top_left = view.sp(Pt::new(r.x, r.max_y()));
                let x: f32 = top_left.x.into();
                let y: f32 = top_left.y.into();
                let w = view.len(r.w).max(60.0);
                let h = view.len(r.h).max(16.0);
                Some(EditOverlay {
                    x,
                    y,
                    w,
                    h,
                    text: state.buffer.text().to_string(),
                    caret: state.buffer.caret(),
                    selection: state.buffer.selection(),
                    caret_on: self.caret_on,
                    size_px: (6.0 * view.zoom).max(11.0),
                    boxed: false,
                })
            }
            EditTarget::Find => {
                let w = 320.0f32;
                Some(EditOverlay {
                    x: (self.viewport.width - w) / 2.0,
                    y: TOOLBAR_HEIGHT + 12.0,
                    w,
                    h: 26.0,
                    text: state.buffer.text().to_string(),
                    caret: state.buffer.caret(),
                    selection: state.buffer.selection(),
                    caret_on: self.caret_on,
                    size_px: 14.0,
                    boxed: true,
                })
            }
        })
    }
}
