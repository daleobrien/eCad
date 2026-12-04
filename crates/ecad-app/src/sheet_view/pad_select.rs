//! Picking a net. Clicking a pad on the PCB selects its footprint, as any
//! click on the footprint does, and also the pad; clicking a wire, net label
//! or pin on the schematic selects it and picks its net. Either way the net
//! lights up on the board (its pads and the copper joining them) and on the
//! schematic (its wires, labels and pins). The PCB's details show a picked
//! pad.

use super::*;
use ecad_core::net_highlight::{NetHighlight, PadRef};
use ecad_core::ItemRef;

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
        let reach = f64::from(PICK_PIXELS / self.zoom.max(0.0001));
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
        let footprints: HashMap<String, Footprint> = self
            .footprint_cache
            .iter()
            .filter_map(|(name, f)| Some((name.clone(), f.clone()?)))
            .collect();
        match (self.board_pad, self.net_pick) {
            (Some(pad), _) => NetHighlight::of_pad(self.drawing.as_ref(), &footprints, pad),
            (None, Some(item)) => NetHighlight::of_item(self.drawing.as_ref(), &footprints, item),
            (None, None) => None,
        }
    }

    /// The selected pad's details: its number, its pin's name and its net.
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
