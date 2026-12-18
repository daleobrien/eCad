//! The stand-in schematic for an imported board: a box per placed footprint,
//! a pin per numbered pad, and a stub and net label on each pin that shares a
//! net with another, so `Netlist::new` finds the board's nets. Parts go about
//! fifty to a page, in reference order, kept apart so no pin or label lands
//! on another's point. The board itself is on the first page.

use std::collections::HashMap;

use super::placed::{natural, PlacedPart};
use crate::board::Board;
use crate::geometry::{Pt, Rect};
use crate::kicad::SExpr;
use crate::model::{
    Drawing, LabelField, NetStyle, Page, Part, PartField, PrimitiveKind, Size, TitleBlock,
};
use crate::primitive::{Extent, Transform};
use crate::{pin_net, pin_table, GRID_PITCH};

/// Parts on each page.
const PER_PAGE: usize = 50;
/// Space round each part and the sheet's edge, sheet units.
const GAP: f64 = 2.0 * GRID_PITCH;

pub(crate) fn build(
    name: &str,
    mut parts: Vec<PlacedPart>,
    mut board: Board,
    title: Option<&SExpr>,
) -> Drawing {
    // A net gets labels only where it joins two pins or more.
    let mut pins_on: HashMap<String, usize> = HashMap::new();
    for part in &parts {
        for (_, net) in &part.nets {
            *pins_on.entry(net.clone()).or_default() += 1;
        }
    }
    let labelled =
        |net: &str| pins_on.get(net).is_some_and(|n| *n > 1) && !net.starts_with("unconnected-");
    parts.sort_by_key(|part| natural(&part.reference));

    // Each part with its stubs and labels, at the origin, and what it covers.
    let mut groups: Vec<(Vec<Part>, Rect)> = Vec::new();
    for placed in &mut parts {
        let part = stand_in_part(placed);
        let id = part.id;
        let mut scratch = Page::new(String::new());
        let pins: Vec<(usize, i32)> = part
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.kind == PrimitiveKind::Pin)
            .map(|(i, item)| (i, item.number))
            .collect();
        scratch.parts.push(part);
        for (index, number) in pins {
            if let Some((_, net)) = placed.nets.iter().find(|(n, _)| *n == number) {
                if labelled(net) {
                    pin_net::connect_pin(&mut scratch, id, index, net, NetStyle::Label);
                }
            }
        }
        let bounds = scratch
            .parts
            .iter()
            .map(|p| p.bounds())
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
        placed.placement.part = id;
        placed.placement.group = Some(id);
        groups.push((scratch.parts, bounds));
    }

    // Rows on each page, top down from y = 0, wrapped to a width that keeps
    // the page about half as tall again as it is wide.
    let mut pages: Vec<(Page, Size)> = Vec::new();
    for (k, chunk) in groups.chunks_mut(PER_PAGE).enumerate() {
        let area: f64 = chunk.iter().map(|(_, r)| (r.w + GAP) * (r.h + GAP)).sum();
        let widest = chunk.iter().map(|(_, r)| r.w + GAP).fold(0.0, f64::max);
        let wrap = (area.sqrt() * 1.5).max(widest).max(400.0);
        let mut page = Page::new(format!("Parts {}", k + 1));
        let (mut x, mut y, mut row) = (GAP, -GAP, 0.0_f64);
        let mut width = 0.0_f64;
        for (group, r) in chunk.iter_mut() {
            if x > GAP && x + r.w > wrap {
                x = GAP;
                y -= row + GAP;
                row = 0.0;
            }
            let d = Pt::new(x - r.x, y - r.max_y()).snapped(GRID_PITCH);
            for part in group.iter_mut() {
                part.move_by(d);
            }
            page.parts.append(group);
            x += r.w + GAP;
            width = width.max(x);
            row = row.max(r.h);
        }
        let height = -y + row + GAP;
        pages.push((page, Size::new(width + GAP, height)));
    }

    let default = Drawing::default().sheet_size;
    let mut sheet = default;
    for (_, size) in &pages {
        sheet = Size::new(sheet.0.max(size.0), sheet.1.max(size.1));
    }
    let sheet = Size::new(
        (sheet.0 / GRID_PITCH).ceil() * GRID_PITCH,
        (sheet.1 / GRID_PITCH).ceil() * GRID_PITCH,
    );
    let mut out: Vec<Page> = Vec::new();
    board.placements = parts.into_iter().map(|p| p.placement).collect();
    fit(&mut board, sheet);
    out.push(Page {
        board: Some(board),
        ..Page::new(if name.trim().is_empty() {
            "Board"
        } else {
            name.trim()
        })
    });
    for (mut page, _) in pages {
        for part in &mut page.parts {
            part.move_by(Pt::new(0.0, sheet.1));
        }
        out.push(page);
    }

    let mut drawing = Drawing {
        sheet_size: sheet,
        pages: out,
        ..Drawing::default()
    };
    if let Some(title) = title {
        let field = |key: &str| {
            title
                .child(key)
                .and_then(|t| t.atom(1))
                .unwrap_or("")
                .to_string()
        };
        drawing.title_block = Some(TitleBlock {
            title: field("title"),
            revision: field("rev"),
            date: field("date"),
            company: field("company"),
            ..TitleBlock::default()
        });
    }
    drawing
}

/// The box for one placed footprint, with its details.
fn stand_in_part(placed: &PlacedPart) -> Part {
    let mut part = pin_table::symbol(&placed.pins, "");
    for item in &mut part.items {
        if item.kind == PrimitiveKind::Pin && placed.no_connect.contains(&item.number) {
            item.no_connect = Some(true);
        }
    }
    let (prefix, index) = split_reference(&placed.reference);
    if let Some(info) = part.info.as_mut() {
        info.prefix = prefix;
        info.index = index;
        info.value = placed.value.clone();
        info.footprint = placed.footprint.clone();
        for (name, value) in &placed.fields {
            match name.as_str() {
                "Datasheet" => info.datasheet = value.clone(),
                "Description" => info.description = value.clone(),
                _ => info.fields.push(PartField {
                    name: name.clone(),
                    value: value.clone(),
                }),
            }
        }
    }
    part.set_label(LabelField::Name, false);
    part.set_label(LabelField::Value, true);
    part.sync_labels();
    part
}

/// `R12` as its prefix and number; a reference that doesn't end in digits
/// is all prefix, unnumbered.
fn split_reference(reference: &str) -> (String, Option<i32>) {
    let start = reference
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    let (prefix, digits) = reference.split_at(start);
    match digits.parse::<i32>() {
        Ok(n) if !prefix.is_empty() => (prefix.to_string(), Some(n)),
        _ => (reference.to_string(), None),
    }
}

/// Scale and place the board so it sits in the middle of the sheet: twice
/// size when that fits, else the largest of 1, ½, ¼… that does.
fn fit(board: &mut Board, sheet: Size) {
    let c = board.content();
    let fits = |s: f64| c.w * s <= sheet.0 * 0.9 && c.h * s <= sheet.1 * 0.9;
    let scale = [2.0, 1.0, 0.5, 0.25, 0.125, 0.0625]
        .into_iter()
        .find(|s| fits(*s))
        .unwrap_or(0.0625);
    board.scale = scale;
    board.origin = Pt::new(
        sheet.0 / 2.0 - (c.x + c.w / 2.0) * scale,
        sheet.1 / 2.0 - (c.y + c.h / 2.0) * scale,
    )
    .snapped(GRID_PITCH);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_split_into_prefix_and_number() {
        assert_eq!(split_reference("R12"), ("R".to_string(), Some(12)));
        assert_eq!(split_reference("TP_GND"), ("TP_GND".to_string(), None));
        assert_eq!(split_reference("REF**"), ("REF**".to_string(), None));
        assert_eq!(split_reference("42"), ("42".to_string(), None));
    }
}
