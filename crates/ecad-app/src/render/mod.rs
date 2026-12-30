//! Drawing a page of a schematic with GPUI.
//!
//! The model is in millimetres with y increasing *up* (the Swift view was not
//! flipped), so [`View`] flips y when it maps to the screen. Primitives are
//! stroked/filled with `PathBuilder`; text is shaped with the GPUI text system.
//! Text is placed and turned as the Swift app did it (`text_layout`): level
//! runs are drawn as shaped lines, turned runs as rotated SVG text
//! (`text_svg`, served by [`TextAssets`]).

mod arrange;
mod board;
mod board_grid;
mod draft;
mod footprint;
mod icons;
mod icons_actions;
mod icons_net;
mod icons_pin;
mod icons_pour;
mod keepout;
mod labels;
mod pour;
mod primitives;
mod ratsnest;
mod route;
mod text_svg;
mod theme_sample;
mod thumbnail;
mod title;
mod topo;
pub(crate) use self::arrange::*;
pub(crate) use self::board::*;
pub(crate) use self::board_grid::*;
pub(crate) use self::draft::*;
pub(crate) use self::footprint::*;
pub(crate) use self::icons::*;
pub(crate) use self::icons_net::*;
pub(crate) use self::keepout::*;
pub(crate) use self::labels::*;
pub(crate) use self::pour::*;
pub(crate) use self::primitives::*;
pub(crate) use self::ratsnest::*;
pub(crate) use self::route::*;
pub(crate) use self::text_svg::Face;
pub(crate) use self::theme_sample::*;
pub(crate) use self::thumbnail::*;
pub(crate) use self::title::*;
pub(crate) use self::topo::*;
use ecad_core::Extent;

use crate::board_theme::{BoardColours, BoardTheme};
use crate::fonts;
use crate::settings::{board as board_colors, canvas, palette, ui};
use ecad_core::line_style::{bezier_points, dash};
use ecad_core::primitive::{Arc, NET_LABEL_FONT_SIZE, PIN_FONT_SIZE, TEXT_FONT_SIZE};
use ecad_core::LineStyle;
use ecad_core::{
    Board, BoardPlacement, CopperLayer, Footprint, FootprintLayer, ItemRef, Pad, PadShape, Page,
    Primitive, PrimitiveKind, Pt, Rect, Size, TitleBlock, RGBA,
};
use ecad_core::{BoardLayer, LayerMode, LayerView};
use gpui::*;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Sheet millimetres <-> screen pixels.
#[derive(Copy, Clone, Debug)]
pub struct View {
    /// Pixels per millimetre.
    pub zoom: f32,
    /// Screen position of the sheet's (0, 0) corner.
    pub ox: f32,
    pub oy: f32,
    /// Sheet height in millimetres (for the y flip).
    pub sheet_h: f32,
}

impl View {
    /// A model point in screen pixels (y flipped).
    pub fn sp(&self, p: Pt) -> Point<Pixels> {
        point(
            px(self.ox + p.x as f32 * self.zoom),
            px(self.oy + (self.sheet_h - p.y as f32) * self.zoom),
        )
    }

    pub fn len(&self, mm: f64) -> f32 {
        mm as f32 * self.zoom
    }

    /// The model point under a screen point: the inverse of [`View::sp`].
    pub fn model_at(&self, screen: Point<Pixels>) -> Pt {
        let sx: f32 = screen.x.into();
        let sy: f32 = screen.y.into();
        let zoom = self.zoom.max(0.0001);
        Pt::new(
            ((sx - self.ox) / zoom) as f64,
            (self.sheet_h - (sy - self.oy) / zoom) as f64,
        )
    }
}

/// What the canvas highlights on top of the drawing.
#[derive(Default)]
/// The in-place text editor overlaid on a label.
pub struct EditOverlay {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub size_px: f32,
    /// Where the caret is, as a byte offset into `text`, and whether it is
    /// showing (it blinks).
    pub caret: usize,
    pub caret_on: bool,
    /// The selected byte range, if any, drawn highlighted.
    pub selection: Option<(usize, usize)>,
    /// Drawn as a rounded edit box like the panels' (for Find), rather than
    /// a plain outline hugging a label on the sheet.
    pub boxed: bool,
}

impl EditOverlay {
    /// Where the text starts across the screen.
    pub fn text_left(&self) -> f32 {
        self.x + if self.boxed { ui::FIELD_INSET } else { 3.0 }
    }
}

/// What a hovered bus carries, written under its name.
pub struct BusTip {
    /// The model point the tip hangs below (the name's bottom-left).
    pub at: Pt,
    pub lines: Vec<String>,
}

pub struct Overlay {
    pub selection: HashSet<Uuid>,
    pub hover: Option<Uuid>,
    pub band: Option<(Pt, Pt)>,
    pub handles: Vec<Pt>,
    pub wire: Option<Vec<Pt>>,
    pub wire_cursor: Option<Pt>,
    /// Whether the wire being drawn is a bus, drawn as thick as it will be.
    pub wire_bus: bool,
    /// The hovered bus's members.
    pub bus_tip: Option<BusTip>,
    pub edit: Option<EditOverlay>,
    pub issues: Vec<(Pt, bool)>,
    /// A picked pad's net: its wires, labels and pins, drawn lit.
    pub net: HashSet<ItemRef>,
    /// Parts whose footprint is selected on the PCB, drawn as selected.
    pub linked: HashSet<Uuid>,
    /// A swappable pin under the pointer and its twin's pin, lit: each
    /// placed part and pin number.
    pub pins_lit: Vec<(Uuid, i32)>,
}

pub(crate) use crate::settings::canvas::{HOVER, INK, NET_LIT, SELECT};

/// Draw a whole page: paper, grid, border, title block, parts, junctions.
/// The page being painted and what the title block needs to know about it.
#[derive(Copy, Clone)]
pub struct PageContext<'a> {
    pub sheet: Size,
    pub page: &'a Page,
    pub page_index: usize,
    pub page_count: usize,
    pub title: Option<&'a TitleBlock>,
    /// Shown as the title when the title block has none.
    /// Nets labelled on other pages too; their labels are drawn as flags.
    pub off_page: &'a HashSet<String>,
    /// Wires drawn hopping over the ones they cross, along these paths
    /// (see [`ecad_core::hops`]); empty when the drawing has no hop-overs.
    pub hops: &'a HashMap<ItemRef, Vec<Pt>>,
    /// Wires and labels drawn in their net's colour (see
    /// [`ecad_core::net_tints`]); empty when nets aren't coloured.
    pub tints: &'a HashMap<ItemRef, Rgba>,
    /// Draw the sheet's border and title block (not while editing a
    /// library part or footprint, which has neither).
    pub chrome: bool,
    /// Copies of blocks shown folded: their boxes are drawn instead of
    /// their parts.
    pub folded: &'a [ecad_core::blocks::Folded],
    /// Parts not fitted in the variant chosen, drawn faded.
    pub unfitted: &'a HashSet<Uuid>,
    /// Values the variant chosen gives parts, shown in their value labels.
    pub values: &'a HashMap<Uuid, String>,
    /// Pins swapped and not yet reviewed, by part: their numbers, or
    /// `None` for all its pins (see [`ecad_core::swaps::shown`]).
    pub swapped: &'a HashMap<Uuid, Option<HashSet<i32>>>,
    /// Pins that can swap, by part, each with its set (see
    /// [`ecad_core::swaps::swappable`]).
    pub swappable: &'a HashMap<Uuid, HashMap<i32, usize>>,
    /// Changes marked while comparing with another version.
    pub changes: &'a ChangeMarks,
}

/// Parts marked by a visual diff: boxed in a colour, or (removed) drawn
/// faintly where they were.
#[derive(Default)]
pub struct ChangeMarks {
    pub parts: HashMap<Uuid, Rgba>,
    pub removed: Vec<ecad_core::Part>,
}

pub fn paint_page(
    view: &View,
    context: &PageContext,
    junctions: &[Pt],
    overlay: &Overlay,
    window: &mut Window,
    cx: &mut App,
) {
    let PageContext { sheet, page, .. } = *context;
    draw_grid(view, sheet, window);
    if context.chrome {
        draw_border(view, sheet, window);
        draw_title_block(view, context, window, cx);
    }

    let hidden: HashSet<Uuid> = context
        .folded
        .iter()
        .flat_map(|f| f.parts.iter().copied())
        .collect();
    for folded in context.folded {
        let picked = |id: &Uuid| overlay.selection.contains(id) || overlay.linked.contains(id);
        let (color, extra) = if folded.parts.iter().any(picked) {
            (SELECT, 1.5)
        } else if overlay.hover.is_some_and(|h| folded.parts.contains(&h)) {
            (HOVER, 0.75)
        } else {
            (INK, 0.0)
        };
        for item in &folded.drawing {
            draw_primitive_bolder(item, color, extra, false, view, window, cx);
        }
    }
    // Removed parts, faintly where they were.
    for part in &context.changes.removed {
        let faint = Rgba {
            a: 0.35,
            ..crate::settings::canvas::DIFF_REMOVED
        };
        for item in part.items.iter().filter(|i| !i.is_hidden()) {
            draw_primitive(item, faint, view, window, cx);
        }
        let r = part.bounds().inset(-3.0);
        stroke_rect_model(view, r, 1.5, crate::settings::canvas::DIFF_REMOVED, window);
    }
    for part in &page.parts {
        if hidden.contains(&part.id) {
            continue;
        }
        if let Some(&colour) = context.changes.parts.get(&part.id) {
            stroke_rect_model(view, part.bounds().inset(-3.0), 1.5, colour, window);
        }
        // Selected parts are drawn blue and bolder, hovered ones a lighter
        // blue and a little bolder, instead of being boxed.
        let emphasis = if overlay.selection.contains(&part.id) || overlay.linked.contains(&part.id)
        {
            Some((SELECT, 1.5))
        } else if overlay.hover == Some(part.id) {
            Some((HOVER, 0.75))
        } else {
            None
        };
        let unfitted = context.unfitted.contains(&part.id);
        let variant_value = context.values.get(&part.id);
        let swappable = context.swappable.get(&part.id);
        // A hovered swappable pin and its twin's: a bold ring.
        for &(lit_part, number) in &overlay.pins_lit {
            if lit_part != part.id {
                continue;
            }
            let at = part
                .items
                .iter()
                .find(|i| i.kind == PrimitiveKind::Pin && i.number == number)
                .and_then(|i| i.points.first());
            if let Some(&at) = at {
                primitives::stroke_circle(view.sp(at), view.len(6.0), 2.5, NET_LIT, window);
            }
        }
        // Swapped pins, marked until reviewed.
        if let Some(pins) = context.swapped.get(&part.id) {
            for item in &part.items {
                let marked = item.kind == PrimitiveKind::Pin
                    && pins.as_ref().is_none_or(|p| p.contains(&item.number));
                if let (true, Some(&at)) = (marked, item.points.first()) {
                    fill_circle(
                        view.sp(at),
                        view.len(4.0),
                        crate::settings::canvas::SWAPPED,
                        window,
                    );
                }
            }
        }
        for (index, item) in part.items.iter().enumerate() {
            if item.is_hidden() {
                continue;
            }
            // The variant's value in the value label.
            let shown;
            let item = match variant_value {
                Some(value) if item.field == Some(ecad_core::LabelField::Value) => {
                    shown = Primitive {
                        text: value.clone(),
                        ..item.clone()
                    };
                    &shown
                }
                _ => item,
            };
            let here = ItemRef {
                part: part.id,
                item: index,
            };
            let lit = overlay.net.contains(&here);
            // Selection wins; a lit net shows over hovering.
            let emphasis = if lit && !overlay.selection.contains(&part.id) {
                Some((NET_LIT, 1.5))
            } else {
                emphasis
            };
            // Light ink from the old navy sheet would vanish on white; a
            // coloured net takes its colour.
            let ink = if let Some(tint) = context.tints.get(&here) {
                *tint
            } else if item.color.luminance() > 0.7 {
                INK
            } else {
                to_gpui(item.color)
            };
            let (color, extra) = emphasis.unwrap_or((ink, 0.0));
            // A pin that can swap is its set's colour, a little bolder, also
            // while its part is picked; only its net lit shows over it.
            let set = swappable
                .filter(|_| item.kind == PrimitiveKind::Pin && !lit)
                .and_then(|pins| pins.get(&item.number));
            let (color, extra) = match set {
                Some(&set) => (
                    crate::settings::canvas::swap_set(set),
                    f32::max(extra, 0.75),
                ),
                None => (color, extra),
            };
            // Not fitted in the variant chosen: faded.
            let color = if unfitted {
                crate::render::footprint::faded(color, 0.3)
            } else {
                color
            };
            let off_page =
                item.kind == PrimitiveKind::NetLabel && context.off_page.contains(item.text.trim());
            if let Some(path) = context.hops.get(&here) {
                let hopping = Primitive {
                    points: path.clone(),
                    ..item.clone()
                };
                draw_primitive_bolder(&hopping, color, extra, off_page, view, window, cx);
            } else {
                draw_primitive_bolder(item, color, extra, off_page, view, window, cx);
            }
        }
    }

    for p in junctions {
        // Not a folded copy's own.
        let on = |hide: bool| {
            page.parts
                .iter()
                .filter(|part| hidden.contains(&part.id) == hide)
                .any(|part| ecad_core::Extent::distance_to(part, *p) < 0.01)
        };
        if !hidden.is_empty() && on(true) && !on(false) {
            continue;
        }
        fill_circle(view.sp(*p), view.len(1.0), INK, window);
    }

    draw_overlay(view, overlay, window, cx);
}

#[allow(clippy::too_many_arguments)]
/// A cell of the drawing's title block.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TitleCell {
    Title,
    Page,
    Revision,
    Date,
    Author,
    Company,
    SheetNumber,
}

const TITLE_BLOCK_W: f64 = canvas::TITLE_BLOCK_W;
const TITLE_BLOCK_H: f64 = canvas::TITLE_BLOCK_H;

/// A placement nudge shown as a ghost: the footprint where it would go and
/// the connections it would leave (board millimetres).
pub struct NudgeGhost<'a> {
    pub placement: &'a ecad_core::BoardPlacement,
    pub footprint: &'a ecad_core::footprint::Footprint,
    pub lines: &'a [(Pt, Pt)],
}

/// The PCB box on the sheet: area panel, board shape, footprints, tracks, vias.
/// Extra board state drawn on top: selection, hover and the routing preview.
pub struct BoardOverlay<'a> {
    pub selection: &'a HashSet<Uuid>,
    pub hover: Option<Uuid>,
    /// The outline is drawn like a selected (or hovered) schematic item, and
    /// only shows its corner handles when selected.
    pub outline_selected: bool,
    pub outline_hover: bool,
    /// Draw the board as seen from below: mirrored, bottom copper nearest.
    pub from_below: bool,
    /// How copper's coloured: turned over or not, opaque or see-through.
    pub(crate) look: CopperLook,
    /// The track being routed, with its guide and why a step is refused.
    pub route: Option<RoutePreview<'a>>,
    /// The new router's ghost for the route going, when shown.
    pub topo: Option<TopoPreview<'a>>,
    /// Routes a footprint drag carries, laid again: their old tracks fade
    /// and the new ones show as ghosts.
    pub reflowing: &'a [ecad_core::laid::Reflowed],
    /// Suggested routes: ghosts for those found, a yellow ring and the reason
    /// where one got stuck.
    pub suggested: &'a [ecad_core::suggest::Suggestion],
    /// A suggested placement nudge, as a ghost.
    pub nudge: Option<NudgeGhost<'a>>,
    /// A stroke being sketched to route along, board millimetres.
    pub sketch: &'a [Pt],
    /// When the stroke is a paint brush: the layer it paints and how far
    /// it reaches either side, board millimetres.
    pub sketch_brush: Option<(CopperLayer, f64)>,
    /// The pours as last filled, and how strongly they're filled.
    pub pours: &'a [ecad_core::pour::Fill],
    /// Teardrops where tracks meet pads and vias.
    pub teardrops: &'a [ecad_core::teardrop::Teardrop],
    /// Tracks with rounded corners, by id: their points as made.
    pub rounded: &'a HashMap<Uuid, Vec<Pt>>,
    /// Placements of parts not fitted in the variant chosen, drawn faded.
    pub unfitted: &'a HashSet<Uuid>,
    pub pour_strength: f32,
    /// Pours lined across rather than filled (the Pours activity's Hatched).
    pub pour_hatched: bool,
    /// A pour's outline being drawn, or the picked pour's.
    pub pour_outline: Option<PourOutline<'a>>,
    /// The keep-out picked, drawn bolder.
    pub picked_keepout: Option<Uuid>,
    /// Stitching vias suggested for the picked pour, and their size.
    pub stitching: Option<(&'a [Pt], f64)>,
    /// Connections still to route, drawn as the ratsnest.
    pub ratsnest: Ratsnest<'a>,
    /// Which layers show, which is active, and how the others look.
    pub shown: &'a LayerView,
    /// The picked pad, and every pad and track or via on its net.
    pub pad: Option<(Uuid, usize)>,
    pub lit_pads: &'a HashSet<(Uuid, usize)>,
    pub lit_copper: &'a HashSet<Uuid>,
    /// The footprint shape being drawn, and the layer it's on.
    pub draft_preview: Option<&'a Primitive>,
    pub draft_layer: FootprintLayer,
    /// Placements whose part is selected on the schematic, drawn as
    /// selected.
    pub linked: &'a HashSet<Uuid>,
    /// While a footprint is edited, the board has no edge: solder mask fills
    /// this area (sheet millimetres, the whole view), with no outline.
    pub endless: Option<Rect>,
    /// The track selected on its own, whose corners show handles, and the
    /// piece of it picked, if one is.
    pub track_edit: Option<(Uuid, Option<usize>)>,
}
