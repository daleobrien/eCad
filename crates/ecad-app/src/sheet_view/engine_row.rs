//! The routing engine (R5): the **Engine** row in the Connections card's
//! Advanced fold picks one of [`ecad_core::engine::engines`], and the
//! board-routing tools that route one way (Tab, Fix faulty, Suggest,
//! Sketch, Re-route, Nudge, Paint, pairs, the mini-toolbar) route with it.
//! Route tries every engine, the chosen one first. Tools that steer their routes (Sketch, Paint, Nudge and
//! a pair's partner) use the default engine when the chosen one can't be
//! steered, and say so. The choice is remembered for next time
//! ([`crate::route_engine`]), never saved in the drawing.

use super::rules_panel::quiet;
use super::segmented::{choice_icon, chooser, Choice};
use super::*;
use ecad_core::band::Style;
use ecad_core::engine::{self, RouteEngine};

impl SheetView {
    /// The engine chosen to route with.
    pub(crate) fn route_engine(&self) -> &'static dyn RouteEngine {
        engine::by_id(self.route_engine)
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
        if id == self.route_engine {
            return;
        }
        self.route_engine = id;
        crate::route_engine::remember(id);
        self.dismiss_suggestions();
        if self.candidates.is_some() {
            self.stop_routing();
            self.candidates = None;
        }
        if let Some(session) = self.route_session.as_ref() {
            *session.topo.borrow_mut() = None;
        }
        self.lay_note = None;
        cx.notify();
    }

    /// The engines Route tries: every engine, the chosen one first (so it
    /// wins a tie).
    pub(crate) fn compare_engines(&self) -> Vec<&'static dyn RouteEngine> {
        let chosen = self.route_engine();
        let mut all = vec![chosen];
        all.extend(
            engine::engines()
                .iter()
                .copied()
                .filter(|e| e.id() != chosen.id()),
        );
        all
    }

    /// The Connections card's Push copper aside switch, under the Engine
    /// row: whether a blocked Route tool step pushes laid copper aside.
    pub(crate) fn push_aside_row(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        super::cards::check_box(
            "push-aside",
            "Push copper aside",
            self.push_aside,
            "When a Route tool step is blocked by tracks or vias the router or the Route tool laid, push them aside instead of refusing it",
            cx,
            |this, cx| this.toggle_push_aside(cx),
        )
    }

    /// The Connections card's Track angles row: every net class's tracks
    /// drawn at 0, 45 and 90° only, or at any angle (a choice the drawing
    /// keeps, in its classes' rules). Neither is lit when the classes
    /// differ (set one by one in the Rules card).
    pub(crate) fn angles_row(&self, cx: &mut Context<Self>) -> Div {
        let current = ecad_core::rules::board_style(&self.drawing);
        let choices = vec![
            Choice::shown(choice_icon(Icon::Angles45), Some(Style::Diagonal))
                .tip("0/45/90°: route every net in level, upright and 45° pieces"),
            Choice::shown(choice_icon(Icon::AnyAngle), Some(Style::AnyAngle))
                .tip("Any angle: route every net along the shortest path"),
        ];
        let pick = chooser(cx, "track-angles", choices, current, |this, style, cx| {
            if let Some(style) = style {
                this.choose_board_style(style, cx);
            }
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .child(quiet("Track angles".into()))
            .child(pick)
    }

    /// Draw every class's new tracks in `style` from now on (undoable).
    /// Suggestions worked out in the old style are put away.
    fn choose_board_style(&mut self, style: Style, cx: &mut Context<Self>) {
        let mut next = (*self.drawing).clone();
        if !ecad_core::rules::set_board_style(&mut next, style) {
            return;
        }
        self.push_undo();
        self.drawing = Arc::new(next);
        self.dirty = true;
        self.dismiss_suggestions();
        if self.candidates.is_some() {
            self.stop_routing();
            self.candidates = None;
        }
        if let Some(session) = self.route_session.as_ref() {
            *session.topo.borrow_mut() = None;
        }
        cx.notify();
    }

    /// The Connections card's Engine row: one choice per engine, its
    /// `about` as the tooltip.
    pub(crate) fn engine_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = engine::engines()
            .iter()
            .map(|e| Choice::text(e.name(), e.id()).tip(e.about()))
            .collect();
        let pick = chooser(
            cx,
            "route-engine",
            choices,
            self.route_engine,
            |this, id, cx| this.choose_route_engine(id, cx),
        );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .child(quiet("Engine".into()))
            .child(pick)
    }
}
