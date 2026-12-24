//! Picking a net. Clicking a pad on the PCB selects its footprint, as any
//! click on the footprint does, and also the pad; clicking a wire, net label
//! or pin on the schematic selects it and picks its net. Either way the net
//! lights up on the board (its pads and the copper joining them) and on the
//! schematic (its wires, labels and pins). The PCB's details show a picked
//! pad.

use super::*;
use ecad_core::net_highlight::{NetHighlight, PadRef};
use ecad_core::{CopperLayer, ItemRef, PadSite};

impl SheetView {
    /// The pad under `bp` (board millimetres), topmost footprint first.
    /// Bare holes aren't pads to pick.
    pub(crate) fn board_pad_at(&self, bp: Pt) -> Option<PadRef> {
        let board = self.board_ref()?;
        board.placements.iter().rev().find_map(|placement| {
            let Some(Some(footprint)) = self.footprint_cache.get(&placement.footprint) else {
                return None;
            };
            let local = placement.local(bp);
            footprint
                .pads
                .iter()
                .position(|pad| !pad.unplated && pad.contains(local))
                .map(|index| (placement.id, index))
        })
    }

    /// The wire, net label or pin of part `part` nearest `p`, within picking
    /// distance, for picking its net.
    pub(crate) fn net_item_at(&self, part: Uuid, p: Pt) -> Option<ItemRef> {
        let page = self.drawing.pages.get(self.page_index)?;
        let part = page.parts.iter().find(|candidate| candidate.id == part)?;
        let reach = f64::from(PICK_PIXELS / self.viewport.zoom.max(0.0001));
        part.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                !item.is_hidden()
                    && matches!(
                        item.kind,
                        PrimitiveKind::Wire | PrimitiveKind::NetLabel | PrimitiveKind::Pin
                    )
            })
            .map(|(index, item)| (index, item.distance_to(p)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(item, _)| ItemRef {
                part: part.id,
                item,
            })
    }

    /// What the picked pad, or else the picked wire, label or pin, connects
    /// to.
    pub(crate) fn net_highlight(&self) -> Option<NetHighlight> {
        if self.board_pad.is_none() && self.net_pick.is_none() {
            return None;
        }
        self.net_highlight_in(&self.drawing, &self.derived().footprints)
    }

    /// [`Self::net_highlight`] on `drawing`, the editor's or a better one
    /// being shown.
    pub(crate) fn net_highlight_in(
        &self,
        drawing: &Drawing,
        footprints: &HashMap<String, Footprint>,
    ) -> Option<NetHighlight> {
        match (self.board_pad, self.net_pick) {
            (Some(pad), _) => NetHighlight::of_pad(drawing, footprints, pad),
            (None, Some(item)) => NetHighlight::of_item(drawing, footprints, item),
            (None, None) => None,
        }
    }

    /// The selected pad's details: its number, its pin's name, the layers
    /// it's on and its net.
    pub(crate) fn pad_details(&self, lit: Option<&NetHighlight>) -> Option<Div> {
        let (placement, index) = self.board_pad?;
        let board = self.board_ref()?;
        let placement = board.placements.iter().find(|p| p.id == placement)?;
        let Some(Some(footprint)) = self.footprint_cache.get(&placement.footprint) else {
            return None;
        };
        let pad = footprint.pads.get(index)?;
        let group = placement
            .group
            .or_else(|| ecad_core::units::group_of(&self.drawing, placement.part))
            .unwrap_or(placement.part);
        let pin_name = self
            .drawing
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .filter(|part| ecad_core::units::group_id(part) == group)
            .find_map(|part| {
                part.items
                    .iter()
                    .find(|i| i.kind == PrimitiveKind::Pin && i.number == pad.number)
            })
            .map(|pin| pin.text.clone())
            .unwrap_or_default();
        let net = match lit {
            Some(lit) if lit.net.is_some() => lit.name.clone(),
            _ => "Not connected".to_string(),
        };
        let others = lit.map_or(0, |lit| lit.pads.len().saturating_sub(1));
        let row = |label: &'static str, value: String| {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(90.0)).text_sm().child(label))
                .child(div().flex_1().text_sm().child(value))
        };
        let layers = self
            .picked_pad_site()
            .map(|site| pad_layers(&site, &board.layers()));
        let number = if pad.number == 0 {
            "Mechanical".to_string()
        } else {
            pad.number.to_string()
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .mt(px(6.0))
                .child(div().text_sm().font_weight(FontWeight::BOLD).child("Pad"))
                .child(row("Number", number))
                .child(row("Pin", pin_name))
                .when_some(layers, |card, layers| card.child(row("Layer", layers)))
                .child(row("Net", net))
                .child(row(
                    "Joined",
                    match others {
                        0 => "No other pads".to_string(),
                        1 => "1 other pad".to_string(),
                        n => format!("{n} other pads"),
                    },
                )),
        )
    }
}

/// The copper layers `pad` is on, in words: "Top", "Bottom", "All 4, Top
/// to Bottom (1.00 mm hole)", or for a bare hole, none.
fn pad_layers(pad: &PadSite, stack: &[CopperLayer]) -> String {
    if pad.unplated {
        let across = pad.drill.unwrap_or(pad.size.0.min(pad.size.1));
        return format!("None: a bare hole, {across:.2} mm");
    }
    let on: Vec<CopperLayer> = stack
        .iter()
        .copied()
        .filter(|layer| pad.has_layer(*layer))
        .collect();
    let names = if on.len() == stack.len() && on.len() > 2 {
        format!("All {}, Top to Bottom", on.len())
    } else {
        on.iter()
            .map(|layer| layer.title())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match pad.drill {
        Some(drill) => format!("{names} ({drill:.2} mm hole)"),
        None => names,
    }
}
