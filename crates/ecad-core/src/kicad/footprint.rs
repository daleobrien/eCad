use super::footprint_graphics::{graphic, layer_of, text};
use super::*;
use crate::board::FootprintAttributes;

/// Convert a `.kicad_mod` footprint (KiCad 5's `module` or 6+'s `footprint`)
/// to an eCad [`Footprint`]: its pads, the drawing on its silkscreen, fab,
/// courtyard and user layers, its text and its attributes.
pub fn import_footprint(text_in: &str) -> Result<Footprint> {
    let root = parse(text_in)?;
    let head = root.head();
    if head != Some("footprint") && head != Some("module") {
        bail!("this file isn't a KiCad footprint (.kicad_mod)");
    }

    let mut footprint = Footprint {
        name: root
            .atom(1)
            .map(|s| s.rsplit(':').next().unwrap_or(s).to_string())
            .unwrap_or_default(),
        description: root
            .child("descr")
            .and_then(|d| d.atom(1))
            .unwrap_or("")
            .to_string(),
        attributes: attributes(&root),
        ..Footprint::default()
    };
    let own = OwnClearance::of(&root, version_of(&root));
    for item in root.items() {
        match item.head() {
            Some("pad") => footprint.pads.extend(own.on(item, placed_pads(item, 0.0))),
            Some("fp_text") | Some("property") => footprint.texts.extend(text(item)),
            Some(_) => {
                if let Some(layer) = item
                    .child("layer")
                    .and_then(|l| l.atom(1))
                    .and_then(layer_of)
                {
                    footprint.graphics.extend(graphic(item, layer));
                }
            }
            None => {}
        }
    }
    Ok(footprint)
}

/// The `(version …)` of a file, a date; 0 for one from before they were.
pub(crate) fn version_of(root: &SExpr) -> f64 {
    let version = root.child("version").and_then(|v| v.number(1));
    version.unwrap_or(0.0)
}

/// The clearances a footprint's pads have of their own.
pub(crate) struct OwnClearance<'a> {
    /// The footprint's, for its pads with none.
    all: Option<f64>,
    /// The names of the pads its copper joins on purpose (a net tie, a
    /// bridged jumper). KiCad lets those be as near each other as they are,
    /// so they're left to their nets' gaps.
    tied: Vec<&'a str>,
    /// Whether a clearance of 0 is one, not a way to say there's none: so
    /// since KiCad 9.
    zero: bool,
}

impl<'a> OwnClearance<'a> {
    /// Those of `footprint`, in a file of `version`.
    pub(crate) fn of(footprint: &'a SExpr, version: f64) -> Self {
        let zero = version > 20240201.0;
        Self {
            all: own_clearance(footprint, zero),
            tied: footprint
                .child("net_tie_pad_groups")
                .map(atoms)
                .unwrap_or_default()
                .into_iter()
                .flat_map(|group| group.split(','))
                .map(str::trim)
                .collect(),
            zero,
        }
    }

    /// `pads`, which `item` came in as, with the clearance it has.
    pub(crate) fn on(&self, item: &SExpr, mut pads: Vec<Pad>) -> Vec<Pad> {
        let name = item.atom(1).unwrap_or("").trim();
        if name.is_empty() || !self.tied.contains(&name) {
            let clearance = own_clearance(item, self.zero).or(self.all);
            pads.iter_mut().for_each(|pad| pad.clearance = clearance);
        }
        pads
    }
}

/// The `(clearance …)` of a pad or a footprint; one under 0 is 0.
fn own_clearance(item: &SExpr, zero: bool) -> Option<f64> {
    let own = item.child("clearance").and_then(|c| c.number(1))?;
    (zero || own != 0.0).then_some(own.max(0.0))
}

/// KiCad y runs down; flip it.
pub(crate) fn xy(e: Option<&SExpr>) -> Option<Pt> {
    let e = e?;
    Some(Pt::new(e.number(1)?, -e.number(2)?))
}

/// The atoms after a list's head, as strings.
pub(crate) fn atoms(e: &SExpr) -> Vec<&str> {
    e.items()
        .iter()
        .skip(1)
        .filter_map(|e| match e {
            SExpr::Atom(a) => Some(a.as_str()),
            _ => None,
        })
        .collect()
}

/// `(attr smd exclude_from_bom …)`, or KiCad 5's `(attr virtual)`.
pub(crate) fn attributes(root: &SExpr) -> FootprintAttributes {
    let words = root.child("attr").map(atoms).unwrap_or_default();
    let has = |w: &str| words.contains(&w);
    FootprintAttributes {
        through_hole: has("through_hole"),
        board_only: has("board_only") || has("virtual"),
        exclude_from_bom: has("exclude_from_bom") || has("virtual"),
        exclude_from_positions: has("exclude_from_pos_files") || has("virtual"),
        not_fitted: has("dnp"),
    }
}

/// A pad whose angle in the file includes `frame` (radians): a board file
/// gives pads their angle on the board, the footprint's own included. A
/// custom-shaped one has its shape as a polygon, and is more than one pad
/// only when its copper is in pieces (see [`super::custom_pad`]). None for
/// a pad with no copper (a paste or mask window), which isn't a pad to eCad.
pub(crate) fn placed_pads(item: &SExpr, frame: f64) -> Vec<Pad> {
    match bare_pad(item, frame) {
        Some(pad) if item.atom(3) == Some("custom") => super::custom_pad::shaped(pad, item),
        pad => pad.into_iter().collect(),
    }
}

/// A pad as the file gives it, a custom one as its anchor alone.
fn bare_pad(item: &SExpr, frame: f64) -> Option<Pad> {
    let center = xy(item.child("at"))?;
    let size = item.child("size");
    let w = size.and_then(|s| s.number(1))?;
    let h = size.and_then(|s| s.number(2))?;
    let kind = item.atom(2).unwrap_or("smd");
    let rotation = item
        .child("at")
        .and_then(|a| a.number(3))
        .unwrap_or(0.0)
        .to_radians()
        - frame;
    if kind != "np_thru_hole" && !has_copper(item) {
        return None;
    }

    // The hole: `(drill 1)`, `(drill oval 1 2)`, either with `(offset x y)`.
    let drill_expr = item
        .child("drill")
        .filter(|_| !matches!(kind, "smd" | "connect"));
    let sizes: Vec<f64> = drill_expr
        .map(|d| atoms(d).iter().filter_map(|a| a.parse().ok()).collect())
        .unwrap_or_default();
    let drill = sizes.iter().copied().reduce(f64::min).filter(|d| *d > 0.0);
    let oval = drill_expr.is_some_and(|d| d.atom(1) == Some("oval"));
    let slot = match sizes.as_slice() {
        [a, b] if oval && (a - b).abs() > 1e-9 => Some(Size::new(*a, *b)),
        _ => None,
    };
    let drill_offset = drill_expr
        .and_then(|d| xy(d.child("offset")))
        .filter(|p| p.x != 0.0 || p.y != 0.0);

    let layers = item.child("layers").map(atoms).unwrap_or_default();
    let on = |layer: &str| layers.contains(&layer);
    let any = |kind: &str| {
        on(&format!("F.{kind}")) || on(&format!("B.{kind}")) || on(&format!("*.{kind}"))
    };
    let back = drill.is_none() && on("B.Cu") && !on("F.Cu") && !on("*.Cu");

    let shape = match item.atom(3) {
        Some("circle") => PadShape::Circle,
        Some("oval") => PadShape::Oval,
        Some("roundrect") => PadShape::RoundRect,
        _ => PadShape::Rect,
    };
    // `(drill (offset x y))` moves the pad's copper off its anchor, which
    // is where the hole is (and turns with the pad). eCad's pad is its
    // copper, with the hole offset from it: the other way round.
    let shift = item
        .child("drill")
        .and_then(|d| xy(d.child("offset")))
        .unwrap_or(Pt::ORIGIN)
        .rotated(rotation, Pt::ORIGIN);
    let center = center + shift;
    let drill_offset = drill_offset.map(|p| Pt::ORIGIN - p);
    let pad = Pad {
        number: item
            .atom(1)
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0),
        shape,
        center,
        size: Size::new(w, h),
        rotation,
        drill,
        slot,
        drill_offset,
        back,
        unplated: kind == "np_thru_hole" && drill.is_some(),
        roundrect_ratio: item.child("roundrect_rratio").and_then(|r| r.number(1)),
        mask_margin: item.child("solder_mask_margin").and_then(|m| m.number(1)),
        paste_margin: item.child("solder_paste_margin").and_then(|m| m.number(1)),
        paste_ratio: item
            .child("solder_paste_margin_ratio")
            .and_then(|m| m.number(1)),
        no_paste: drill.is_none() && !any("Paste"),
        no_mask: !any("Mask"),
        ..Pad::default()
    };
    Some(pad)
}

/// Whether a pad is on any copper layer; one with no `layers` at all is
/// taken to be.
pub(crate) fn has_copper(item: &SExpr) -> bool {
    match item.child("layers") {
        Some(layers) => atoms(layers).iter().any(|l| l.ends_with(".Cu")),
        None => true,
    }
}
