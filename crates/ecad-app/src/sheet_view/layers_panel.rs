//! The Layers activity's Layers card (the toolbar's Layers button opens it),
//! between View ([`super::view_card`]) and Board ([`super::board_card`]).
//! Folded, it names the layer being worked on and shows a dot for each layer
//! that shows; a click on a dot works on that layer. Open, the board's layers
//! in groups — its front, inner copper, back, and the board itself — each
//! group folding away and with one eye for all of it. Clicking a layer makes
//! it the one worked on (new tracks go on a copper layer, new footprint
//! drawing on a drawing layer); its eye hides or shows it, and ⌥-clicking an
//! eye shows that layer alone until ⌥-clicked again. Also how copper is
//! coloured now ([`SheetView::copper_look`]).

use super::cards::card;
use super::draft::DraftTool;
use super::help::help_tip;
use super::*;
use crate::layer_look::{self, LayerLook};
use crate::render::{paint_icon, CopperLook};
use ecad_core::layer_view::layer_groups;
use ecad_core::{BoardLayer, CopperLayer, FootprintLayer, LayerGroup, LayerView};

/// The most dots the folded card has beside its title, enough for a board of
/// two layers; more go under it, in as many rows as they need.
const DOTS_BESIDE: usize = 9;

/// The groups folded away at first.
pub(crate) const FOLDED_AT_FIRST: [LayerGroup; 1] = [LayerGroup::Board];

/// How high a row is, as the Connections card's.
const ROW_H: f32 = 22.0;

const QUIET: u32 = palette::TEXT_MUTED;
const ACTIVE_BG: u32 = palette::ACTIVE_BG_ALT;
const HOVER_BG: u32 = palette::HOVER_BG;
const EYE: u32 = palette::EYE;
const EYE_OFF: u32 = palette::EYE_OFF;

/// The colour of `layer`'s swatch: what it's drawn in on a board of
/// `layer_count` copper layers, coloured as `look` says.
fn swatch_color(layer: BoardLayer, look: CopperLook, layer_count: u32) -> Rgba {
    match layer {
        BoardLayer::Copper(copper) => Rgba {
            a: 1.0,
            ..look.layer_color(copper, layer_count)
        },
        BoardLayer::Front(drawing) => look.drawing_color(drawing, false),
        BoardLayer::Back(drawing) => look.drawing_color(drawing, true),
        BoardLayer::Edge => rgb(palette::BOARD_EDGE_SWATCH),
        BoardLayer::Holes => rgb(palette::BOARD_HOLES_SWATCH),
        BoardLayer::Ratsnest => rgb(palette::BOARD_RATSNEST_SWATCH),
    }
}

/// A layer's full name, for its tooltip: "Top copper", "Back silkscreen".
fn layer_name(layer: BoardLayer) -> String {
    match layer {
        BoardLayer::Copper(copper) => format!("{} copper", copper.title()),
        BoardLayer::Front(_) => format!("Front {}", layer.title().to_lowercase()),
        BoardLayer::Back(_) => format!("Back {}", layer.title().to_lowercase()),
        BoardLayer::Edge => "Board edge".to_string(),
        other => other.title(),
    }
}

/// What `layer` is, for its tooltip.
fn layer_help(layer: BoardLayer) -> &'static str {
    match layer {
        BoardLayer::Copper(CopperLayer::Top) => {
            "The copper on the board's top face: tracks, pads and copper fills. Most parts \
             sit on this side."
        }
        BoardLayer::Copper(CopperLayer::Bottom) => {
            "The copper on the board's bottom face. Through-hole pads reach it too."
        }
        BoardLayer::Copper(_) => {
            "Copper sealed inside the board, between the top and bottom, often a ground or \
             power plane. Vias reach it."
        }
        BoardLayer::Front(drawing) | BoardLayer::Back(drawing) => match drawing {
            FootprintLayer::Silk => {
                "Ink printed on this face: references, part outlines and markings."
            }
            FootprintLayer::Courtyard => {
                "The area each part keeps clear of others, for placing and soldering. \
                 Overlaps show in Check. Not made."
            }
            FootprintLayer::Fab => {
                "Each part's outline and value, for assembly drawings. Not etched or printed."
            }
            FootprintLayer::User => {
                "Notes and drawings from the footprints (KiCad's user layers). Not made."
            }
        },
        BoardLayer::Edge => "The board's outline, where it's cut out.",
        BoardLayer::Holes => {
            "Drilled holes: through-hole pads, mounting holes and vias. They go in the \
             drill files."
        }
        BoardLayer::Ratsnest => "Thin lines for connections still to route, pad to pad.",
    }
}

/// What a group of layers is, for its tooltip.
fn group_help(group: LayerGroup) -> &'static str {
    match group {
        LayerGroup::Front => "The board's top face: its copper and what's printed or drawn on it.",
        LayerGroup::Inner => "The copper layers inside the board.",
        LayerGroup::Back => {
            "The board's bottom face: its copper and what's printed or drawn under it."
        }
        LayerGroup::Board => {
            "The board itself: its outline, its holes and the connections left to route."
        }
    }
}

/// An eye, open or crossed out, `size` pixels square.
fn eye(open: bool, size: f32) -> impl IntoElement {
    let (icon, color) = if open {
        (Icon::Eye, EYE)
    } else {
        (Icon::EyeOff, EYE_OFF)
    };
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _state, window, cx| paint_icon(icon, bounds, rgb(color), window, cx),
    )
    .flex_none()
    .w(px(size))
    .h(px(size))
}

impl SheetView {
    /// The layer being worked on: the copper being routed on while routing,
    /// the drawing layer while a drawing tool or the text tool is in hand, otherwise the one
    /// last picked (copper or drawing) as the toolbar and tools now have it.
    pub(crate) fn active_layer(&self) -> BoardLayer {
        let copper = BoardLayer::Copper(self.routing.layer);
        let drawing = BoardLayer::of_drawing(self.draft.layer, self.draft.back);
        if self.tool.is_route() {
            return copper;
        }
        let draws = matches!(self.tool.draft(), Some(DraftTool::Shape(_)));
        if draws || self.tool.is_board_text() {
            return drawing;
        }
        match self.pcb.layers.active {
            BoardLayer::Copper(_) => copper,
            BoardLayer::Front(_) | BoardLayer::Back(_) => drawing,
            other => other,
        }
    }

    /// The layers as the board is to be drawn with them.
    pub(crate) fn shown_layers(&self) -> LayerView {
        LayerView {
            active: self.active_layer(),
            ..self.pcb.layers.clone()
        }
    }

    /// Work on `layer`: new tracks go on it if it's copper, new footprint
    /// drawing if it's a drawing layer.
    pub(crate) fn set_active_layer(&mut self, layer: BoardLayer) {
        match layer {
            BoardLayer::Copper(copper) => self.routing.layer = copper,
            BoardLayer::Front(drawing) | BoardLayer::Back(drawing) => {
                self.draft.layer = drawing;
                self.draft.back = matches!(layer, BoardLayer::Back(_));
            }
            _ => return,
        }
        self.pcb.layers.active = layer;
    }

    /// Work on `layer`, as the user picked it: with a route going, copper is
    /// reached by a via.
    pub(crate) fn pick_layer(&mut self, layer: BoardLayer, cx: &mut Context<Self>) {
        match layer {
            BoardLayer::Copper(copper) if copper != self.routing.layer => {
                self.route_to_layer(copper, cx);
            }
            _ => self.set_active_layer(layer),
        }
        cx.notify();
    }

    /// Work on the face looked at, once the board is turned over: the top
    /// from above, the bottom from below. A layer inside the board stays, as
    /// does everything with a route, a pour or a shape half drawn.
    pub(super) fn work_on_near_face(&mut self) {
        let begun = |line: Option<&Stroke>| line.is_some_and(|line| !line.points.is_empty());
        if !self.tool.route_points().is_empty()
            || begun(self.tool.outline())
            || begun(self.tool.draft_mut().as_deref())
        {
            return;
        }
        let back = self.pcb.from_below;
        let face = if back {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        };
        let outer = |layer| matches!(layer, CopperLayer::Top | CopperLayer::Bottom);
        let there = self
            .board_ref()
            .is_some_and(|board| board.layers().contains(&face));
        if there && outer(self.routing.layer) {
            self.routing.layer = face;
        }
        self.draft.back = back;
        self.pcb.layers.active = match self.pcb.layers.active {
            BoardLayer::Copper(layer) if there && outer(layer) => BoardLayer::Copper(face),
            BoardLayer::Front(drawing) | BoardLayer::Back(drawing) => {
                BoardLayer::of_drawing(drawing, back)
            }
            other => other,
        };
    }

    /// Every layer the board has, in the panel's order.
    fn all_layers(&self) -> Vec<BoardLayer> {
        let copper = self
            .board_ref()
            .map(|board| board.layers())
            .unwrap_or_default();
        layer_groups(&copper)
            .into_iter()
            .flat_map(|(_, layers)| layers)
            .collect()
    }

    /// An eye pressed: hide or show `layer`, or with ⌥ show it alone (or,
    /// pressed again, put back what showed before).
    fn press_layer_eye(&mut self, layer: BoardLayer, alone: bool) {
        if !alone {
            self.pcb.layer_solo = None;
            self.pcb.layers.toggle(layer);
            return;
        }
        match self.pcb.layer_solo.take() {
            Some((solo, before)) if solo == layer => self.pcb.layers.hidden = before,
            Some((_, before)) => {
                let all = self.all_layers();
                self.pcb.layers.solo(layer, &all);
                self.pcb.layer_solo = Some((layer, before));
            }
            None => {
                let all = self.all_layers();
                let before = self.pcb.layers.solo(layer, &all);
                self.pcb.layer_solo = Some((layer, before));
            }
        }
    }

    /// The Layers card; `None` with no PCB. Folded, its heading names the
    /// layer being worked on and has a dot for each layer that shows, a click
    /// on one working on it. Open, the layers in groups.
    pub(crate) fn layers_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let copper = self.board_ref()?.layers();
        let active = self.active_layer();
        let open = self.open.layers;
        let marker = if open { "▾" } else { "▸" };
        let title = div()
            .id("layers-heading")
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{marker} Layers")),
            )
            .children((!open).then(|| {
                div()
                    .min_w(px(0.0))
                    .truncate()
                    .text_xs()
                    .text_color(rgb(QUIET))
                    .child(layer_name(active))
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                    this.open.layers = !this.open.layers;
                    cx.notify();
                }),
            );
        let heading = div().flex().items_center().gap(px(6.0)).child(title);
        if !open {
            let shown: Vec<BoardLayer> = layer_groups(&copper)
                .into_iter()
                .flat_map(|(_, layers)| layers)
                .filter(|layer| !self.pcb.layers.hidden.contains(layer))
                .collect();
            let beside = shown.len() <= DOTS_BESIDE;
            let dots = div().flex().gap(px(3.0)).children(
                shown
                    .into_iter()
                    .map(|layer| self.layer_dot(layer, layer == active, cx)),
            );
            return Some(match beside {
                true => card().child(heading.child(dots.flex_none())),
                false => card().child(heading).child(dots.flex_wrap()),
            });
        }
        let mut content = card().gap(px(1.0)).child(heading);
        for (group, layers) in layer_groups(&copper) {
            content = content.child(self.layer_group_row(group, &layers, cx));
            if self.pcb.layer_groups_folded.contains(&group) {
                continue;
            }
            for layer in layers {
                content = content.child(self.layer_row(layer, layer == active, cx));
            }
        }
        Some(content)
    }

    /// The colour of `layer`'s swatch now.
    pub(super) fn swatch(&self, layer: BoardLayer) -> Rgba {
        let count = self.board_ref().map_or(2, |board| board.layer_count);
        swatch_color(layer, self.copper_look(), count)
    }

    /// A shown layer's dot on the folded Layers card: its colour, ringed when
    /// it's the `active` one; a click works on it.
    fn layer_dot(&self, layer: BoardLayer, active: bool, cx: &Context<Self>) -> Stateful<Div> {
        let key = layer.order();
        let mut dot = div()
            .id(ElementId::Name(
                format!("layer-dot-{}-{}", key.0, key.1).into(),
            ))
            .flex_none()
            .w(px(10.0))
            .h(px(10.0))
            .rounded(px(5.0))
            .bg(self.swatch(layer))
            .tooltip(help_tip(layer_name(layer), layer_help(layer)));
        dot = if active {
            dot.border_2().border_color(rgb(palette::ACCENT))
        } else {
            dot.border_1().border_color(rgba(palette::BLACK_ALPHA_25))
        };
        if layer.can_be_active() && !active {
            dot = dot.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.pick_layer(layer, cx);
                    cx.notify();
                }),
            );
        }
        dot
    }

    /// A group's heading: its fold marker and name, which fold it away or
    /// open it, and one eye for all its layers.
    fn layer_group_row(
        &self,
        group: LayerGroup,
        layers: &[BoardLayer],
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let folded = self.pcb.layer_groups_folded.contains(&group);
        let marker = if folded { "▸" } else { "▾" };
        let any_shown = layers
            .iter()
            .any(|layer| !self.pcb.layers.hidden.contains(layer));
        let all = layers.to_vec();
        let group_eye = div()
            .id(("layer-group-eye", group as usize))
            .flex_none()
            .p(px(2.0))
            .rounded(px(4.0))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child(eye(any_shown, 14.0))
            // The row's tooltip isn't for the eye.
            .block_mouse_except_scroll()
            .tooltip(help_tip(
                if any_shown { "Hide all" } else { "Show all" },
                "All the layers of this group at once.",
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.pcb.layer_solo = None;
                    this.pcb.layers.toggle_all(&all);
                    cx.notify();
                }),
            );
        div()
            .id(("layer-group", group as usize))
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(ROW_H))
            .px(px(4.0))
            .rounded(px(4.0))
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child(div().w(px(10.0)).text_color(rgb(QUIET)).child(marker))
            .child(div().flex_1().child(group.title()))
            .child(group_eye)
            .tooltip(help_tip(group.title(), group_help(group)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    if !this.pcb.layer_groups_folded.remove(&group) {
                        this.pcb.layer_groups_folded.insert(group);
                    }
                    cx.notify();
                }),
            )
    }

    /// One layer: its swatch and name, lit when it's the `active` one (a
    /// click makes it so), and its eye.
    fn layer_row(&self, layer: BoardLayer, active: bool, cx: &Context<Self>) -> Stateful<Div> {
        let key = layer.order();
        let id = format!("layer-{}-{}", key.0, key.1);
        let shown = !self.pcb.layers.hidden.contains(&layer);
        let solo = self
            .pcb
            .layer_solo
            .as_ref()
            .is_some_and(|(solo, _)| *solo == layer);
        let mut layer_eye = div()
            .id(ElementId::Name(format!("{id}-eye").into()))
            .flex_none()
            .p(px(2.0))
            .rounded(px(4.0))
            .hover(|style| style.bg(rgb(HOVER_BG)))
            .child(eye(shown, 14.0))
            .block_mouse_except_scroll()
            .tooltip(help_tip(
                if shown { "Hide" } else { "Show" },
                if solo {
                    "⌥-click to put back what showed before."
                } else {
                    "⌥-click to show only this layer."
                },
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.press_layer_eye(layer, ev.modifiers.alt);
                    cx.notify();
                }),
            );
        if solo {
            layer_eye = layer_eye.border_1().border_color(rgb(palette::ACCENT));
        }
        let mut row = div()
            .id(ElementId::Name(id.into()))
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(20.0))
            .pr(px(4.0))
            .h(px(ROW_H))
            .rounded(px(4.0))
            .text_xs()
            .child(
                div()
                    .flex_none()
                    .w(px(12.0))
                    .h(px(12.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(rgba(palette::BLACK_ALPHA_15))
                    .bg(self.swatch(layer)),
            )
            .child(div().flex_1().child(layer.title()))
            .child(layer_eye)
            .tooltip(help_tip(layer_name(layer), layer_help(layer)));
        if !shown {
            row = row.text_color(rgb(QUIET));
        }
        if active {
            row = row.bg(rgb(ACTIVE_BG));
        } else if layer.can_be_active() {
            row = row
                .cursor_pointer()
                .hover(|style| style.bg(rgb(HOVER_BG)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        this.pick_layer(layer, cx);
                    }),
                );
        }
        row
    }
}

impl SheetView {
    /// How copper is coloured now: each layer keeps its colour when the board
    /// is turned over, unless they're to turn over with it.
    pub(crate) fn copper_look(&self) -> CopperLook {
        CopperLook {
            flipped: self.pcb.from_below && self.layer_look.turn_colours,
            opaque: self.layer_look.opaque,
            theme: self.layer_look.theme,
        }
    }

    /// Have the copper look as `look` says, and remember it.
    pub(super) fn set_layer_look(&mut self, look: LayerLook, cx: &mut Context<Self>) {
        self.layer_look = look;
        layer_look::remember(look);
        cx.notify();
    }

    /// Switch the copper layers between opaque and see-through.
    pub(crate) fn toggle_opaque_layers(&mut self, cx: &mut Context<Self>) {
        let look = self.layer_look;
        let opaque = !look.opaque;
        self.set_layer_look(LayerLook { opaque, ..look }, cx);
    }

    /// Switch between each layer keeping its colour when the board is turned
    /// over and the colours turning over with it.
    pub(crate) fn toggle_keep_colours(&mut self, cx: &mut Context<Self>) {
        let look = self.layer_look;
        let turn_colours = !look.turn_colours;
        self.set_layer_look(
            LayerLook {
                turn_colours,
                ..look
            },
            cx,
        );
    }
}
