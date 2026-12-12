//! The routing engine (R5): the Connections card's **Engine** row picks one
//! of [`ecad_core::engine::engines`], and every board-routing tool (Tab and
//! Route all, Suggest, Sketch, Compare, Re-route, Nudge, Paint, pairs)
//! routes with it. Tools that steer their routes (Sketch, Paint, Nudge and
//! a pair's partner) use the default engine when the chosen one can't be
//! steered, and say so. The choice is remembered for next time
//! ([`crate::route_engine`]), never saved in the drawing.

use super::rules_panel::quiet;
use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::engine::{self, RouteEngine};

/// What Compare tries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompareWith {
    /// The chosen engine with each order.
    ThisEngine,
    /// The chosen engine with each order, each other with Shortest first.
    AllEngines,
    /// Every engine with every order, ranked, and the best shown.
    BestOfAll,
}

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

    /// The engines Compare tries: the one chosen only, or every engine with
    /// the chosen one first.
    pub(crate) fn compare_engines(&self) -> Vec<&'static dyn RouteEngine> {
        let chosen = self.route_engine();
        if self.compare_with == CompareWith::ThisEngine {
            return vec![chosen];
        }
        let mut all = vec![chosen];
        all.extend(
            engine::engines()
                .iter()
                .copied()
                .filter(|e| e.id() != chosen.id()),
        );
        all
    }

    /// Compare `with` from now on. Candidates worked out another way are
    /// stopped and cleared.
    fn choose_compare_engines(&mut self, with: CompareWith, cx: &mut Context<Self>) {
        if with == self.compare_with {
            return;
        }
        self.compare_with = with;
        if self.candidates.is_some() {
            self.stop_routing();
            self.candidates = None;
            self.dismiss_suggestions();
        }
        cx.notify();
    }

    /// The Connections card's Compare row: which engines Compare tries.
    pub(crate) fn compare_engines_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::text("This engine", CompareWith::ThisEngine)
                .tip("Compare the ways of routing with the engine chosen"),
            Choice::text("All engines", CompareWith::AllEngines)
                .tip("Also compare each other engine's shortest-first way, named by engine"),
            Choice::text("Best of all", CompareWith::BestOfAll).tip(
                "Route with every engine every way, rank them (clashes, then unrouted, \
                 then length, vias, bends and detours) and show the best",
            ),
        ];
        let pick = chooser(
            cx,
            "compare-engines",
            choices,
            self.compare_with,
            |this, with, cx| this.choose_compare_engines(with, cx),
        );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .child(quiet("Compare engines".into()))
            .child(pick)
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
