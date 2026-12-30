//! The Route button in the Actions card and its choices in the Options
//! card, rows of icons (kept by [`crate::route_choice`], the last by
//! [`crate::lay_when_done`]):
//!
//! - **What** it routes: the open connections, what's selected, or the
//!   whole board. Picking connections in the list, or selecting parts or
//!   tracks with some open, moves it from Open to Selected by itself.
//! - **Stop after** Route, Improve or Combine.
//! - **May change** laid routes, and pins. One that doesn't matter for
//!   what's chosen is dimmed.
//! - **Looks**: as routed, or neater, routes laid again in bundles at the end
//!   ([`ecad_core::suggest::job::improve::Asked::neater`]).
//! - **Vias**: the usual size, or the board's smallest where nothing else
//!   makes a connection ([`ecad_core::board::allowing_small_vias`]). Smaller
//!   to begin with on JLCPCB's boards, and chosen apart from others'.
//! - **When done**, lay the best or show it first
//!   ([`super::candidates_card`]'s `lay_when_done_row`).
//!
//! Routing only what's open and stopping there is
//! [`super::candidates_card`]'s run, with every way found to choose from.
//! Anything more is [`super::improve_card`]'s, on a copy of the board, held
//! to a [`Scope`].

#[cfg(test)]
mod tests;

use super::cards::option_row;
use super::connections_panel::picked;
use super::net_edit::number;
use super::route_actions::{action_icon, Look};
use super::segmented::{choice_icon, chooser, toggles, Choice, SEGMENT_PAD};
use super::*;
use crate::route_choice::{RouteChoice, Until, What};
use ecad_core::board::{allowing_small_vias, Board};
use ecad_core::connections::{Connections, End};
use ecad_core::rules::Fab;
use ecad_core::suggest::{Effort, Scope};

/// What May change's toggles switch.
#[derive(Clone, Copy, PartialEq)]
enum May {
    Laid,
    Pins,
}

/// How faint a choice that doesn't matter is.
const DIMMED: f32 = 0.35;

/// What the neater of Looks does.
const NEATER_TIP: &str = "Neater: at the end, lay routes again to run and turn together, for up to 1% more track and a few more bends. Improve and Combine do it; Route alone doesn't for open connections";

impl SheetView {
    /// What the button routes: as chosen, but what's selected once
    /// something with open connections is.
    pub(crate) fn route_what(&self) -> What {
        let chosen = self.routing.choice.what;
        let selected = chosen == What::Open && !self.wanted_of(What::Selected).is_empty();
        if selected {
            What::Selected
        } else {
            chosen
        }
    }

    /// Whether a connection picked in the list is still open.
    fn any_picked(&self) -> bool {
        let list = &self.derived().connections.list;
        let picked = |c| self.routing.picked_connections.contains(&picked(c));
        !self.routing.picked_connections.is_empty() && list.iter().any(picked)
    }

    fn anything_selected(&self) -> bool {
        self.any_picked() || !self.pcb.selection.is_empty() || self.selected_pad_net().is_some()
    }

    /// The open connections `what` takes in.
    fn wanted_of(&self, what: What) -> Vec<(End, End)> {
        match what {
            What::Selected if self.anything_selected() => self.wanted_connections(),
            What::Selected => Vec::new(),
            What::Open | What::Board => Connections::pairs(&self.derived().connections.list),
        }
    }

    /// The copper of the routes selected: those with a track or via
    /// selected, or that end at a part that is. None while connections are
    /// picked, which come first.
    fn selected_routes(&self) -> HashSet<Uuid> {
        let selected = &self.pcb.selection;
        let Some(board) = self
            .board_ref()
            .filter(|_| self.routing.picked_connections.is_empty())
        else {
            return HashSet::new();
        };
        let at = |pad: Option<ecad_core::laid::PadRef>| {
            pad.is_some_and(|pad| selected.contains(&pad.placement))
        };
        board
            .routes
            .iter()
            .filter(|r| {
                let mut own = r.tracks.iter().chain(&r.vias);
                own.any(|id| selected.contains(id)) || at(r.from_pad) || at(r.to_pad)
            })
            .flat_map(|r| r.tracks.iter().chain(&r.vias).copied())
            .collect()
    }

    /// Whether May change's `may` matters for what's chosen.
    fn may_matters(&self, may: May) -> bool {
        let more = self.routing.choice.until != Until::Route;
        match (may, self.route_what()) {
            (May::Laid, What::Open) => more,
            (May::Laid, What::Selected) => true,
            // It's all laid again.
            (May::Laid, What::Board) => false,
            // A swap can move nets that aren't selected.
            (May::Pins, What::Selected) => false,
            // Improve swaps them, wherever Route stops.
            (May::Pins, _) => true,
        }
    }

    /// Whether `may` is on, for what's chosen.
    fn may(&self, may: May) -> bool {
        match may {
            May::Laid => self.routing.choice.laid || self.route_what() == What::Board,
            May::Pins => self.routing.choice.pins && self.route_what() != What::Selected,
        }
    }

    /// What a run may do to the board.
    fn route_scope(&self) -> Scope {
        let what = self.route_what();
        let laid = self.may(May::Laid);
        let routes = match what {
            What::Selected if laid => Some(self.selected_routes()),
            What::Selected | What::Open if !laid => Some(HashSet::new()),
            _ => None,
        };
        Scope {
            wanted: (what == What::Selected).then(|| self.wanted_of(what)),
            routes,
            afresh: what != What::Open,
            swaps: self.may(May::Pins),
        }
    }

    /// What the button does, as its tooltip names it; `None` when there's nothing for it to do.
    pub(crate) fn route_label(&self) -> Option<String> {
        let what = self.route_what();
        let wanted = self.wanted_of(what).len();
        let laid = self.may(May::Laid);
        match what {
            What::Board => self.can_improve().then(|| "Route board".into()),
            _ if wanted > 0 => Some(format!("Route {wanted}")),
            What::Selected => {
                (laid && !self.selected_routes().is_empty()).then(|| "Route again".into())
            }
            What::Open => {
                let better = laid && self.routing.choice.until != Until::Route;
                (better && self.can_improve()).then(|| "Improve".into())
            }
        }
    }

    /// The **Route** button: route what's chosen, as far as chosen.
    pub(crate) fn start_route(&mut self, cx: &mut Context<Self>) {
        self.start_route_until(self.routing.choice.until, cx);
    }

    /// **Improve**, the button and ⌘K: better the board as it is, a route
    /// at a time, whatever Stop after says; only the routes selected, if
    /// any are.
    pub(crate) fn start_improve(&mut self, cx: &mut Context<Self>) {
        let scope = self.improve_scope();
        self.start_improving(Effort::Quick, scope, cx);
    }

    /// What Improve may do: take up the routes selected and no others, else
    /// all of them, with pins swapped if they may be.
    fn improve_scope(&self) -> Scope {
        let selected = self.selected_routes();
        let all = selected.is_empty();
        Scope {
            wanted: (!all).then(Vec::new),
            routes: (!all).then_some(selected),
            afresh: false,
            swaps: all && self.routing.choice.pins,
        }
    }

    /// The Improve button, with routes to improve and no run listed.
    pub(super) fn improve_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let act = |this: &mut Self, cx: &mut Context<Self>| this.start_improve(cx);
        let title = if self.selected_routes().is_empty() {
            "Improve"
        } else {
            "Improve selected"
        };
        let tip = (
            title.to_string(),
            "Better the board as it is: route what's open, then change a route at a time until nothing helps. With tracks or parts selected, only their routes. Nothing changes until you keep it.",
        );
        self.can_better().then(|| {
            action_icon("improve", Icon::StopImprove, Look::Plain, tip, cx, act).into_any_element()
        })
    }

    fn start_route_until(&mut self, until: Until, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let what = self.route_what();
        let takes_up = match what {
            What::Open => false,
            What::Selected => self.may(May::Laid) && !self.selected_routes().is_empty(),
            What::Board => true,
        };
        if until == Until::Route && !takes_up {
            let wanted = self.wanted_of(what);
            return self.start_candidates_of(wanted, cx);
        }
        let effort = match until {
            Until::Route => Effort::Route,
            Until::Improve => Effort::Routed,
            Until::Combine => Effort::Thorough,
        };
        let scope = self.route_scope();
        self.start_improving(effort, scope, cx);
    }

    /// Choose from the next run on, and remember it.
    fn choose_route(&mut self, choice: RouteChoice, cx: &mut Context<Self>) {
        self.routing.choice = choice;
        choice.remember();
        cx.notify();
    }

    /// Route `what`: Open lets go of what's selected, or it would be
    /// Selected still.
    fn choose_what(&mut self, what: What, cx: &mut Context<Self>) {
        if what == What::Open {
            self.routing.picked_connections.clear();
            self.pcb.selection.clear();
            self.pcb.pad = None;
        }
        let choice = RouteChoice {
            what,
            ..self.routing.choice
        };
        self.choose_route(choice, cx);
    }

    fn toggle_may(&mut self, may: May, cx: &mut Context<Self>) {
        let mut choice = self.routing.choice;
        match may {
            May::Laid => choice.laid = !choice.laid,
            May::Pins => choice.pins = !choice.pins,
        }
        self.choose_route(choice, cx);
    }

    /// Route may change laid routes, or not (⌘K).
    pub(crate) fn toggle_route_laid(&mut self, cx: &mut Context<Self>) {
        self.toggle_may(May::Laid, cx);
    }

    /// Route may swap pins, or not (⌘K).
    pub(crate) fn toggle_route_pins(&mut self, cx: &mut Context<Self>) {
        self.toggle_may(May::Pins, cx);
    }

    /// Lay tracks neater at the end, or leave them as routed (⌘K).
    pub(crate) fn toggle_route_neater(&mut self, cx: &mut Context<Self>) {
        let mut choice = self.routing.choice;
        choice.neater = !choice.neater;
        self.choose_route(choice, cx);
    }

    /// Let vias be smaller where nothing else fits, or never (⌘K): on boards
    /// made where this one is, JLCPCB or elsewhere. Nothing to choose where
    /// its rules allow none.
    pub(crate) fn toggle_route_small_vias(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board_ref().filter(|b| b.smaller_via().is_some()) else {
            return;
        };
        let mut choice = self.routing.choice;
        let on = match board.fab {
            Fab::Jlcpcb => &mut choice.jlcpcb_small_vias,
            Fab::Pcbway | Fab::Custom => &mut choice.small_vias,
        };
        *on = !*on;
        self.choose_route(choice, cx);
    }

    /// Whether a run may use smaller vias on this board.
    fn small_vias_on(&self) -> bool {
        let choice = self.routing.choice;
        self.board_ref()
            .filter(|board| board.smaller_via().is_some())
            .is_some_and(|board| match board.fab {
                Fab::Jlcpcb => choice.jlcpcb_small_vias,
                Fab::Pcbway | Fab::Custom => choice.small_vias,
            })
    }

    /// The drawing for a run to route: this one, its vias as small as
    /// chosen.
    pub(super) fn drawing_to_route(&self) -> Arc<Drawing> {
        allowing_small_vias(&self.drawing, self.small_vias_on())
    }

    /// What smaller vias would be on this board, and whether there are any.
    fn small_vias_tip(&self) -> (String, bool) {
        let board = self.board_ref();
        let usual = board.map_or(0.0, |board| board.new_via().1);
        match board.and_then(Board::smaller_via) {
            Some((across, hole)) => (
                format!(
                    "Smaller vias where nothing else fits: {} mm, {} mm hole{}",
                    number(across),
                    number(hole),
                    if hole < usual - 1e-6 {
                        ". Can cost more to make"
                    } else {
                        ""
                    }
                ),
                true,
            ),
            None => (
                "Smaller vias: this board's rules allow none smaller than usual".into(),
                false,
            ),
        }
    }

    /// Stop after the next stage, round to the first (⌘K).
    pub(crate) fn step_route_until(&mut self, cx: &mut Context<Self>) {
        let until = match self.routing.choice.until {
            Until::Route => Until::Improve,
            Until::Improve => Until::Combine,
            Until::Combine => Until::Route,
        };
        let choice = RouteChoice {
            until,
            ..self.routing.choice
        };
        self.choose_route(choice, cx);
    }

    /// The rows of choices, in the Options card.
    pub(crate) fn route_rows(&self, cx: &mut Context<Self>) -> Div {
        let what = chooser(
            cx,
            "route-what",
            vec![
                Choice::shown(choice_icon(Icon::RouteOpen), What::Open)
                    .tip("Open connections: route what isn't routed yet"),
                Choice::shown(choice_icon(Icon::RouteSelected), What::Selected).tip(
                    "Selected: only the connections picked in the list, or those of the parts and tracks selected",
                ),
                Choice::shown(choice_icon(Icon::RouteBoard), What::Board)
                    .tip("Whole board: lay every route again too, all but tracks drawn by hand"),
            ],
            self.route_what(),
            |this, what, cx| this.choose_what(what, cx),
        );
        let until = chooser(
            cx,
            "route-until",
            vec![
                Choice::shown(choice_icon(Icon::StopRoute), Until::Route)
                    .tip("Route: try every engine every way, and take the best"),
                Choice::shown(choice_icon(Icon::StopImprove), Until::Improve).tip(
                    "Improve: then change the best a route at a time, until nothing helps. About twice the work",
                ),
                Choice::shown(choice_icon(Icon::StopCombine), Until::Combine).tip(
                    "Combine: then change all the boards found and mix the best of them. Usually routes the most, for about five times the work",
                ),
            ],
            self.routing.choice.until,
            |this, until, cx| {
                let choice = RouteChoice {
                    until,
                    ..this.routing.choice
                };
                this.choose_route(choice, cx);
            },
        );
        let shown = |icon: Icon, may: May, tip: &'static str| {
            let faint = !self.may_matters(may);
            let icon = div()
                .when(faint, |d| d.opacity(DIMMED))
                .child(choice_icon(icon));
            (Choice::shown(icon, may).tip(tip), self.may(may))
        };
        let laid = match (self.may_matters(May::Laid), self.route_what()) {
            (true, What::Selected) => {
                "Laid routes: the selected ones may be taken up and laid again"
            }
            (true, _) => "Laid routes: may be taken up and laid again to make room. Tracks drawn by hand stay",
            (false, What::Board) => "Laid routes: always laid again with Whole board",
            (false, _) => "Laid routes: they stay when it stops after Route",
        };
        let pins = match (self.may_matters(May::Pins), self.route_what()) {
            (true, _) if self.routing.choice.until == Until::Route => "Pins: Improve may swap pins and gates that can, where that routes better; Route alone doesn't. The swaps go on the schematic, to review",
            (true, _) => "Pins: swap pins and gates that can, where that routes better. The swaps go on the schematic, to review",
            (false, _) => "Pins: they stay with Selected, as a swap can move other nets",
        };
        let may = toggles(
            cx,
            "route-may",
            SEGMENT_PAD,
            vec![
                shown(Icon::LaidRoutes, May::Laid, laid),
                shown(Icon::SwapPins, May::Pins, pins),
            ],
            |this, may, cx| {
                if this.may_matters(may) {
                    this.toggle_may(may, cx);
                }
            },
        );
        let looks = chooser(
            cx,
            "route-looks",
            vec![
                Choice::shown(choice_icon(Icon::AsRouted), false)
                    .tip("As routed: the least track and the fewest bends"),
                Choice::shown(choice_icon(Icon::Neater), true).tip(NEATER_TIP),
            ],
            self.routing.choice.neater,
            |this, neater, cx| {
                if neater != this.routing.choice.neater {
                    this.toggle_route_neater(cx);
                }
            },
        );
        let (tip, any) = self.small_vias_tip();
        let smaller = div()
            .when(!any, |d| d.opacity(DIMMED))
            .child(choice_icon(Icon::SmallerVias));
        let vias = chooser(
            cx,
            "route-vias",
            vec![
                Choice::shown(choice_icon(Icon::UsualVias), false)
                    .tip("Usual vias: every via the usual size"),
                Choice::shown(smaller, true).tip(tip),
            ],
            self.small_vias_on(),
            |this, small, cx| {
                if small != this.small_vias_on() {
                    this.toggle_route_small_vias(cx);
                }
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(option_row("What", what))
            .child(option_row("Stop after", until))
            .child(option_row("May change", may))
            .child(option_row("Looks", looks))
            .child(option_row("Vias", vias))
            .child(self.lay_when_done_row(cx))
    }

    /// Why there's nothing for the button to do, and what to do about it.
    fn route_why_not(&self) -> &'static str {
        if !self.can_improve() {
            return "Nothing to route.";
        }
        match self.route_what() {
            What::Selected => {
                "Pick connections in the list, or select parts or tracks, to route them."
            }
            _ => "To better what's laid, stop after Improve or Combine, with Laid routes on.",
        }
    }

    /// The button; dimmed, its tooltip saying why, when there's nothing for
    /// it to do.
    pub(crate) fn route_go(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(label) = self.route_label() else {
            let title = ("Nothing for Route to do".into(), self.route_why_not());
            let none = |_: &mut Self, _: &mut Context<Self>| {};
            return action_icon("route", Icon::RouteWays, Look::Plain, title, cx, none)
                .opacity(DIMMED);
        };
        let tip = match self.routing.choice.until {
            Until::Route => "Route what's chosen in Options with every engine every way.",
            Until::Improve => {
                "Route what's chosen in Options every way, then change the best a route at a time. Nothing changes until you keep it."
            }
            Until::Combine => {
                "Route what's chosen in Options every way, then change them and mix the best. Nothing changes until you keep it."
            }
        };
        // Its count is of connections; laying routes again has none.
        let look = match (self.route_what(), self.wanted_of(self.route_what()).len()) {
            (What::Board, _) | (_, 0) => Look::Plain,
            (_, n) => Look::Count(n),
        };
        let title = (label, tip);
        action_icon("route", Icon::RouteWays, look, title, cx, |this, cx| {
            this.start_route(cx)
        })
    }
}
