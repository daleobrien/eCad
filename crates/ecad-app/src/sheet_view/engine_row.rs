//! The rows of icon choices in the Route activity's Options: track
//! angles, the engine, whether copper is pushed aside and whether vias go
//! in pads ([`option_row`] lines their icons up).
//!
//! The routing engine (R5): the **Engine** row picks one of [`ecad_core::engine::engines`], and the
//! board-routing tools that route one way (Tab, Fix faulty, Suggest,
//! Sketch, Re-route, Nudge, Paint, pairs, the mini-toolbar) route with it.
//! Best of all routes each connection with every engine and keeps the
//! cheapest. Route tries every engine, the chosen one first. Tools that steer their routes (Sketch, Paint, Nudge and
//! a pair's partner) use the default engine when the chosen one can't be
//! steered, and say so. The choice is remembered for next time
//! ([`crate::route_engine`]), never saved in the drawing.

use super::cards::option_row;
use super::segmented::{choice_icon, chooser, Choice};
use super::*;
use ecad_core::band::Style;
use ecad_core::engine::{self, RouteEngine};

impl SheetView {
    /// The engine chosen to route with.
    pub(crate) fn route_engine(&self) -> &'static dyn RouteEngine {
        engine::by_id(self.routing.engine)
    }

    /// The engine `tool` (one that steers its routes) routes with, and
    /// what it says when that isn't the one chosen.
    pub(crate) fn steering_engine(&self, tool: &str) -> (&'static dyn RouteEngine, Option<String>) {
        let chosen = self.route_engine();
        (
            engine::steerable(chosen),
            crate::route_engine::steer_note(tool, chosen),
        )
    }

    /// Route with engine `id` from now on. Suggestions and candidates
    /// worked out with the old one are put away, and the routing ghost is
    /// worked out again.
    fn choose_route_engine(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if id == self.routing.engine {
            return;
        }
        self.routing.engine = id;
        crate::route_engine::remember(id);
        self.forget_routing_found();
        self.routing.lay_note = None;
        cx.notify();
    }

    /// The Options card's Push aside row: whether a blocked Route tool
    /// step pushes laid copper aside.
    pub(crate) fn push_aside_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::shown(choice_icon(Icon::PushAside), true).tip(
                "Push copper aside: when tracks or vias block a Route tool step, move them out of the way",
            ),
            Choice::shown(choice_icon(Icon::PushNot), false)
                .tip("Leave copper where it is: a blocked Route tool step is refused"),
        ];
        let pick = chooser(
            cx,
            "push-aside",
            choices,
            self.routing.push_aside,
            |this, on, cx| {
                if on != this.routing.push_aside {
                    this.toggle_push_aside(cx);
                }
            },
        );
        option_row("Push aside", pick)
    }

    /// The Options card's Vias in pads row: whether the router may put
    /// a via in a pad (a choice the board keeps).
    pub(crate) fn vias_in_pads_row(&self, cx: &mut Context<Self>) -> Div {
        let beside = if self.rematch_held() {
            "Keep vias out of pads: the router puts them beside the pad, on a short track. Some here stay in pads: joined by hand-drawn tracks, or on a net with a pair or length to keep"
        } else {
            "Keep vias out of pads: the router puts them beside the pad, on a short track"
        };
        let choices = vec![
            Choice::shown(choice_icon(Icon::ViaInPad), true)
                .tip("Allow vias in pads: shortest, but the fab should fill and cap them"),
            Choice::shown(choice_icon(Icon::ViaBesidePad), false).tip(beside),
        ];
        let current = self.board_ref().is_none_or(|board| board.vias_in_pads);
        let pick = chooser(cx, "vias-in-pads", choices, current, |this, on, cx| {
            this.set_vias_in_pads(on, cx);
        });
        option_row("Vias in pads", pick)
    }

    /// Let the router put vias in pads, or not, from now on (undoable).
    /// Those already there stay until routed again (`rematch_row`). Suggestions worked out before are put away.
    pub(crate) fn set_vias_in_pads(&mut self, on: bool, cx: &mut Context<Self>) {
        if self
            .board_ref()
            .is_none_or(|board| board.vias_in_pads == on)
        {
            return;
        }
        self.push_undo();
        if let Some(board) = self.board_mut() {
            board.vias_in_pads = on;
        }
        self.routing.loosened.vias = on;
        self.forget_routing_found();
        cx.notify();
    }

    /// Turn vias in pads on or off (Cmd-K).
    pub(crate) fn toggle_vias_in_pads(&mut self, cx: &mut Context<Self>) {
        if let Some(on) = self.board_ref().map(|board| board.vias_in_pads) {
            self.set_vias_in_pads(!on, cx);
        }
    }

    /// Put away what was worked out with the old choices: suggestions,
    /// candidates and the routing ghost.
    fn forget_routing_found(&mut self) {
        self.dismiss_suggestions();
        if self.routing.candidates.is_some() {
            self.stop_routing();
            self.routing.candidates = None;
        }
        if let Some(session) = self.routing.session.as_ref() {
            *session.topo.borrow_mut() = None;
        }
    }

    /// The Options card's Track angles row: every net class's tracks
    /// drawn at 0 and 90° only, at 45° too, at any angle, or that with arcs (a choice the
    /// drawing keeps, in its classes' rules). Neither is lit when the classes
    /// differ (set one by one in the Rules card).
    pub(crate) fn angles_row(&self, cx: &mut Context<Self>) -> Div {
        let current = ecad_core::rules::board_style(&self.drawing);
        let choices = vec![
            Choice::shown(choice_icon(Icon::Angles90), Some(Style::Square)).tip(
                "0/90°: route every net in level and upright pieces only; one with no way like that is left open",
            ),
            Choice::shown(choice_icon(Icon::Angles45), Some(Style::Diagonal))
                .tip("0/45/90°: route every net in level, upright and 45° pieces"),
            Choice::shown(choice_icon(Icon::AnyAngle), Some(Style::AnyAngle))
                .tip("Any angle: route every net along the shortest path"),
            Choice::shown(choice_icon(Icon::AngleArcs), Some(Style::Arcs)).tip(
                "Any angle with arcs: route every net along the shortest path, each bend an arc as wide as there's room for",
            ),
        ];
        let pick = chooser(cx, "track-angles", choices, current, |this, style, cx| {
            if let Some(style) = style {
                this.choose_board_style(style, cx);
            }
        });
        option_row("Track angles", pick)
    }

    /// Draw every class's new tracks in `style` from now on (undoable).
    /// Suggestions worked out in the old style are put away.
    pub(crate) fn choose_board_style(&mut self, style: Style, cx: &mut Context<Self>) {
        let was = ecad_core::rules::board_style(&self.drawing);
        let mut next = (*self.drawing).clone();
        if !ecad_core::rules::set_board_style(&mut next, style) {
            return;
        }
        self.push_undo();
        self.drawing = Arc::new(next);
        self.file.dirty = true;
        self.routing.loosened.angles = match style {
            Style::AnyAngle | Style::Arcs => true,
            Style::Diagonal => was == Some(Style::Square),
            Style::Square => false,
        };
        self.forget_routing_found();
        cx.notify();
    }

    /// The Options card's Engine row: one icon for Best of all, then
    /// one per engine, each named in its tooltip. Route tries them all.
    pub(crate) fn engine_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = engine::choices()
            .iter()
            .map(|e| {
                let (icon, tip) = engine_look(e.id());
                Choice::shown(choice_icon(icon), e.id()).tip(tip)
            })
            .collect();
        let pick = chooser(
            cx,
            "route-engine",
            choices,
            self.routing.engine,
            |this, id, cx| this.choose_route_engine(id, cx),
        );
        option_row("Engine", pick)
    }
}

/// The icon and tooltip for the Engine row's choice `id`.
fn engine_look(id: &str) -> (Icon, &'static str) {
    match id {
        "maze" => (
            Icon::EngineMaze,
            "Maze: searches a fine grid on every layer, vias included",
        ),
        "best" => (
            Icon::EngineBest,
            "Best of all: routes each connection with every engine and keeps the cheapest (slower)",
        ),
        _ => (
            Icon::EngineTopo,
            "Topological: finds a way through the free space between copper, then pulls it tight",
        ),
    }
}
