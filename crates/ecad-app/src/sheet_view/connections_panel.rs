//! The Route activity's two cards. Options: rows of icon choices (track
//! angles, the engine, pushing copper aside, vias in pads
//! ([`super::engine_row`]), a button to lay again the routes that don't match
//! them ([`super::rematch_row`]), and what's shown: the ratsnest bundled, crowded
//! areas shaded, the new router's ghost). Connections, below it: how routable
//! the placement is (connections still to route, how many cross, their
//! length, and how that changed with the last move), then the bundles and the
//! connections still to route. Click one to pick it (light its net and look at it),
//! Shift- or Cmd-click to pick more, double-click to start routing from it
//! by hand. **Route** routes the picked connections (else the board's
//! selection, else all) with every engine every way and shows the best
//! ([`super::candidates_card`]); **Improve** makes the whole board better
//! ([`super::improve_card`]); **Fix faulty** lays again the tracks
//! Design Check finds fault with. Below, Sketch and Paint layer. See [`ecad_core::connections`].

use super::cards::{card, fold_heading, summary};
use super::engine_row::option_row;
use super::rules_panel::quiet;
use super::segmented::{
    action_button, action_button_at, choice_icon, toggles, Choice, SEGMENT_PAD,
};
use super::*;
use ecad_core::connections::{Connection, Connections, End, Routability};

/// A connection picked in the list, by its two pads (footprint placement
/// and pad index each), so it stays picked while the list changes.
pub(crate) type Picked = (Uuid, usize, Uuid, usize);

/// `c` as a [`Picked`].
pub(crate) fn picked(c: &Connection) -> Picked {
    (c.from.placement, c.from.pad, c.to.placement, c.to.pad)
}

/// Rows listed before "Show all".
const ROWS_AT_FIRST: usize = 12;
/// Net names shown on a bundle's row before "…".
const NETS_SHOWN: usize = 2;

/// What the Options card's Show toggles switch.
#[derive(Copy, Clone)]
enum Show {
    Bundles,
    Congestion,
    Topo,
}

/// A row of the list: a bundle (by index) or a loose connection.
#[derive(Copy, Clone)]
enum Row {
    Bundle(usize),
    Loose(usize),
}

impl SheetView {
    /// How routable the board is now.
    pub(crate) fn routability(&self) -> Routability {
        self.derived().connections.routability()
    }

    /// The Options card: how routes are laid and what's shown. A card of its
    /// own, so folding Connections leaves it be.
    pub(crate) fn routing_options_card(&self, cx: &mut Context<Self>) -> Div {
        let open = self.open.routing_options;
        let card = card().child(fold_heading(
            "routing-options",
            open,
            "Options",
            None,
            None,
            cx,
            |this| this.open.routing_options = !this.open.routing_options,
        ));
        if !open {
            return card;
        }
        let shown = toggles(
            cx,
            "connections-show",
            SEGMENT_PAD,
            vec![
                (
                    Choice::shown(choice_icon(Icon::ShowBundle), Show::Bundles)
                        .tip("Bundle: draw connections between the same two parts as one line"),
                    self.bundle_ratsnest,
                ),
                (
                    Choice::shown(choice_icon(Icon::ShowCongestion), Show::Congestion)
                        .tip("Congestion: shade where many connections pass"),
                    self.show_congestion,
                ),
                (
                    Choice::shown(choice_icon(Icon::ShowRouter), Show::Topo).tip(
                        "New router: while routing, ghost its way to the next pad, and the free space it searched",
                    ),
                    self.show_topo,
                ),
            ],
            |this, which, cx| {
                match which {
                    Show::Bundles => this.bundle_ratsnest = !this.bundle_ratsnest,
                    Show::Congestion => this.show_congestion = !this.show_congestion,
                    Show::Topo => this.show_topo = !this.show_topo,
                }
                cx.notify();
            },
        );
        card.child(self.angles_row(cx))
            .child(self.engine_row(cx))
            .child(self.push_aside_row(cx))
            .child(self.vias_in_pads_row(cx))
            .children(self.rematch_row(cx))
            .child(option_row("Show", shown))
    }

    /// The Connections card.
    pub(crate) fn connections_card(&self, cx: &mut Context<Self>) -> Div {
        let derived = self.derived();
        let connections = &derived.connections;
        let routability = connections.routability();
        let headline = match routability.unrouted {
            0 => "All routed".to_string(),
            n => format!("{n} to route"),
        };
        let card = card().child(fold_heading(
            "connections-heading",
            self.open.connections,
            "Connections",
            Some(summary(headline)),
            None,
            cx,
            |this| this.open.connections = !this.open.connections,
        ));
        if !self.open.connections {
            return card;
        }
        let faulty = self.faulty_routes();
        let widen = self.faulty_widenings(&faulty).len();
        let faulty = faulty.len() + widen;
        let wanted = self.wanted_connections().len();
        let comparing = self.candidates_listed();
        // While candidates are listed, or the board improved, their own
        // buttons stand here.
        let own_buttons = self
            .candidate_buttons(cx)
            .or_else(|| self.improve_buttons(cx));
        let improve = own_buttons.is_none() && self.can_improve();
        let improving = self.improving.is_some();
        let shown_at_all = wanted > 0 || faulty > 0 || own_buttons.is_some();
        let route = shown_at_all.then(|| {
            // Short enough for the button, whose width is fixed.
            let (label, tip) = if wanted == connections.list.len() {
                (
                    format!("Route all {wanted}"),
                    "Route the connections with every engine every way, and list the ways found.",
                )
            } else {
                (
                    format!("Route {wanted}"),
                    "Route the connections selected with every engine every way, and list the ways found.",
                )
            };
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .children(own_buttons.unwrap_or_else(|| {
                    (wanted > 0)
                        .then(|| {
                            super::candidates_card::route_button(
                                cx,
                                "route",
                                Icon::Play,
                                label,
                                None,
                                ("Route", tip),
                                |this, cx| this.start_candidates(cx),
                            )
                            .into_any_element()
                        })
                        .into_iter()
                        .collect()
                }))
                .children((!self.picked_connections.is_empty()).then(|| {
                    action_button(cx, "route-pick-none", "Select none", false, |this, cx| {
                        this.picked_connections.clear();
                        this.board_pad = None;
                        cx.notify();
                    })
                }))
                .children((faulty > 0 && !improving).then(|| {
                    action_button_at(
                        cx,
                        "fix-faulty",
                        0,
                        format!("Fix {faulty} faulty"),
                        false,
                        |this, cx| this.fix_faulty(cx),
                    )
                    .tooltip(super::help::help_tip(
                        "Fix faulty",
                        "Lay again the tracks Design Check finds fault with, and widen narrow ones.",
                    ))
                }))
        });
        let lay_when_done =
            (!improving && (comparing || wanted > 0)).then(|| self.lay_when_done_row(cx));
        let improve = improve.then(|| self.improve_row(cx));
        let hint = (!comparing && !improving && wanted > 0).then(|| {
            let then = if self.lay_when_done { "lays" } else { "shows" };
            quiet(format!(
                "Click nets to pick them (Shift or Cmd for more). Route tries every engine every way and {then} the best."
            ))
        });
        // What would change the board, and so drop what Improve has found, is
        // put away until that's kept or put away; but not the Stop of a job
        // going, or a Sketch or suggestions already there.
        let swaps = !improving || self.job_going(super::swap_card::SWAPPING);
        let suggest = !improving || self.sketch.is_some() || self.suggesting.is_some();
        // Three noughts say no more than "Nothing left to route."
        let strip = (routability.unrouted > 0).then(|| self.routability_strip(routability));
        card.children(strip)
            .child(self.connection_rows(connections, cx))
            .children(route)
            .children(improve)
            .children(lay_when_done)
            .children(hint)
            .children(self.candidates_section(cx))
            .children(self.improve_section())
            .children(
                self.lay_note
                    .clone()
                    .filter(|_| !self.swap_noted())
                    .map(quiet),
            )
            .children(self.lengths_section(cx))
            .children(swaps.then(|| self.swaps_section(cx)).flatten())
            .children((!improving).then(|| self.nudges_section(cx)).flatten())
            .children(suggest.then(|| self.suggest_section(cx)))
    }

    /// Pick `keys` (a row's connections): on their own, or with `adding`,
    /// added to those picked (or taken away, when all already are).
    fn pick_connections(&mut self, keys: &[Picked], adding: bool) {
        if !adding {
            self.picked_connections = keys.to_vec();
            return;
        }
        if keys.iter().all(|k| self.picked_connections.contains(k)) {
            self.picked_connections.retain(|k| !keys.contains(k));
        } else {
            for k in keys {
                if !self.picked_connections.contains(k) {
                    self.picked_connections.push(*k);
                }
            }
        }
    }

    /// The three numbers: to route, crossings and length, with how the last
    /// move changed them.
    pub(crate) fn routability_strip(&self, now: Routability) -> Div {
        let before = self.routability_before;
        let crossings = before.map(|b| now.crossings as f64 - b.crossings as f64);
        let length = before.map(|b| now.length - b.length);
        div()
            .flex()
            .gap(px(6.0))
            .child(tile("To route", now.unrouted.to_string(), None))
            .child(tile("Crossings", now.crossings.to_string(), crossings))
            .child(tile("Length", format!("{:.0}", now.length), length))
    }

    /// Bundles first, then the connections in none. A bundle's row says how
    /// many connections it holds; its arrow opens it to list each one.
    fn connection_rows(&self, connections: &Connections, cx: &mut Context<Self>) -> Div {
        let mut rows = div().flex().flex_col().gap(px(1.0));
        if connections.list.is_empty() {
            return rows.child(quiet("Nothing left to route.".into()));
        }
        let all: Vec<Row> = (0..connections.bundles.len())
            .map(Row::Bundle)
            .chain(connections.loose().into_iter().map(Row::Loose))
            .collect();
        let shown = if self.open.connections_all {
            all.len()
        } else {
            all.len().min(ROWS_AT_FIRST)
        };
        for (index, row) in all.iter().take(shown).enumerate() {
            match *row {
                Row::Bundle(b) => {
                    let bundle = &connections.bundles[b];
                    let open = self.open_bundles.contains(&bundle.ends);
                    rows = rows.child(self.bundle_row(index, connections, b, open, cx));
                    if open {
                        for &m in &bundle.members {
                            let id = ElementId::from(("bundle-member", m));
                            rows = rows.child(self.loose_row(id, connections, m, true, cx));
                        }
                    }
                }
                Row::Loose(c) => {
                    let id = ElementId::from(("connection", index));
                    rows = rows.child(self.loose_row(id, connections, c, false, cx));
                }
            }
        }
        let hidden = all.len() - shown;
        let toggle = if self.open.connections_all && all.len() > ROWS_AT_FIRST {
            Some("Show fewer".to_string())
        } else {
            (hidden > 0).then(|| format!("Show all {}", all.len()))
        };
        rows.children(toggle.map(|label| {
            div()
                .id("connections-all")
                .text_xs()
                .text_color(rgb(palette::ACCENT))
                .cursor_pointer()
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                        this.open.connections_all = !this.open.connections_all;
                        cx.notify();
                    }),
                )
        }))
    }

    /// Net `net`'s name, "?" when there's none.
    fn net_name(&self, net: usize) -> String {
        self.derived()
            .netlist
            .nets
            .get(net)
            .map_or_else(|| "?".into(), |n| n.name.clone())
    }

    /// Bundle `b`'s row: its arrow (▸ closed, ▾ open), the two parts, how
    /// many connections, and the first nets' names.
    fn bundle_row(
        &self,
        index: usize,
        connections: &Connections,
        b: usize,
        open: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let bundle = &connections.bundles[b];
        let nets = bundle.nets(&connections.list);
        let mut named: Vec<String> = nets
            .iter()
            .take(NETS_SHOWN)
            .map(|&n| self.net_name(n))
            .collect();
        if nets.len() > NETS_SHOWN {
            named.push("…".into());
        }
        let ends = bundle.ends;
        let arrow = div()
            .id(("bundle-open", index))
            .flex_none()
            .w(px(10.0))
            .text_color(rgb(palette::TEXT_QUIET))
            .child(if open { "▾" } else { "▸" })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    if let Some(i) = this.open_bundles.iter().position(|e| *e == ends) {
                        this.open_bundles.remove(i);
                    } else {
                        this.open_bundles.push(ends);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        let count = match bundle.count() {
            1 => "1 connection".to_string(),
            n => format!("{n} connections"),
        };
        let left = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(arrow)
            .child(format!(
                "{} ⇄ {}",
                bundle.references[0], bundle.references[1]
            ))
            .child(quiet(count));
        let first = connections.list[bundle.members[0]].from.clone();
        self.pick_row(
            ("connection", index).into(),
            left,
            named.join(", "),
            &bundle.members,
            connections,
            (first, bundle.middle()),
            false,
            cx,
        )
    }

    /// Connection `c`'s row: its net, its two pads and its length; set in
    /// under its bundle when `inner`.
    fn loose_row(
        &self,
        id: ElementId,
        connections: &Connections,
        c: usize,
        inner: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let connection = &connections.list[c];
        let left = div()
            .flex()
            .min_w(px(0.0))
            .gap(px(4.0))
            .child(div().truncate().child(self.net_name(connection.net)))
            .child(quiet(ends_text(
                connection,
                self.faces(connection),
                self.board_from_below,
            )));
        let right = format!("{:.1} mm", connection.length());
        self.pick_row(
            id,
            left,
            right,
            &[c],
            connections,
            (connection.from.clone(), connection.midpoint()),
            inner,
            cx,
        )
    }

    /// The faces `c`'s two pads are on (`true` for the bottom), if each is
    /// on one only.
    fn faces(&self, c: &Connection) -> Option<(bool, bool)> {
        let derived = self.derived();
        let copper = derived.copper.as_ref()?;
        let face = |end: &End| {
            let mut pads = copper.pads.iter();
            let pad = pads.find(|p| p.placement == end.placement && p.index == end.pad)?;
            pad.drill.is_none().then_some(pad.bottom)
        };
        Some((face(&c.from)?, face(&c.to)?))
    }

    /// A row that picks `members` (indices into the list) when clicked
    /// (Shift or Cmd for more) and starts routing from `look.0` when
    /// double-clicked; `look.1` is where the board looks.
    #[allow(clippy::too_many_arguments)]
    fn pick_row(
        &self,
        id: ElementId,
        left: Div,
        right: String,
        members: &[usize],
        connections: &Connections,
        look: (End, Pt),
        inner: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let keys: Vec<Picked> = members
            .iter()
            .filter_map(|&m| connections.list.get(m))
            .map(picked)
            .collect();
        let is_picked =
            !keys.is_empty() && keys.iter().all(|k| self.picked_connections.contains(k));
        let (first, middle) = look;
        let row = div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(3.0))
            .when(inner, |d| d.pl(px(17.0)))
            .rounded(px(4.0))
            .text_sm()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
            .child(div().flex_1().min_w(px(0.0)).truncate().child(left))
            .child(
                div()
                    .flex_none()
                    .max_w(px(110.0))
                    .truncate()
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child(right),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                    if ev.click_count >= 2 {
                        this.show_connection(&first, middle, true, cx);
                        return;
                    }
                    let adding = ev.modifiers.shift || ev.modifiers.secondary(cx);
                    this.pick_connections(&keys, adding);
                    this.show_connection(&first, middle, false, cx);
                }),
            );
        if is_picked {
            row.bg(rgb(palette::ACTIVE_BG))
        } else {
            row
        }
    }

    /// Start routing a track from `at` (board millimetres), going to the
    /// board's sheet first if need be.
    pub(crate) fn start_route_at(&mut self, at: Pt, cx: &mut Context<Self>) {
        if let Some(page) = self.drawing.board_page_index() {
            if page != self.page_index {
                self.remember_page_view();
                self.page_index = page;
            }
        }
        if !self.tool.is_route() {
            self.toggle_routing(cx);
        }
        self.ensure_board_footprints();
        self.begin_route(at);
        self.tool.route_from(at);
        cx.notify();
    }

    /// Light the net of the connection starting at pad `from` and look at
    /// `middle` (board millimetres); or, with `route`, start routing from
    /// the pad.
    fn show_connection(&mut self, from: &End, middle: Pt, route: bool, cx: &mut Context<Self>) {
        if route {
            self.start_route_at(from.at, cx);
            return;
        }
        self.board_pad = Some((from.placement, from.pad));
        if let Some(board) = self.board_ref() {
            let point = crate::render::board_to_sheet(board, self.board_from_below, middle);
            let (screen_x, screen_y) = self.sheet_area_centre();
            self.viewport.ox = screen_x - point.x as f32 * self.viewport.zoom;
            self.viewport.oy =
                screen_y - (self.viewport.sheet_h - point.y as f32) * self.viewport.zoom;
            self.viewport.fits = false;
        }
        cx.notify();
    }
}

/// `c`'s two pads: "U1.4 → R2.1". Two with the same name, as a reversible
/// footprint's are, are told apart by their `faces`, else by where they are
/// as the board is seen: "SW6.2 top → bottom", "SW6.2 left → right".
fn ends_text(c: &Connection, faces: Option<(bool, bool)>, from_below: bool) -> String {
    let (from, to) = (c.from.label(), c.to.label());
    if from != to {
        return format!("{from} → {to}");
    }
    let face = |bottom| if bottom { "bottom" } else { "top" };
    let (x, y) = (c.to.at.x - c.from.at.x, c.to.at.y - c.from.at.y);
    let (a, b) = match faces {
        Some((a, b)) if a != b => (face(a), face(b)),
        _ if x.abs() >= y.abs() => {
            if (x > 0.0) != from_below {
                ("left", "right")
            } else {
                ("right", "left")
            }
        }
        _ if y > 0.0 => ("lower", "upper"),
        _ => ("upper", "lower"),
    };
    format!("{from} {a} → {b}")
}

/// One of the routability numbers, with how it changed: green when it went
/// down, red when up.
fn tile(label: &'static str, value: String, change: Option<f64>) -> Div {
    let change = change.filter(|d| d.abs() >= 0.5).map(|d| {
        let (arrow, colour) = if d < 0.0 {
            ("▼", palette::SUCCESS)
        } else {
            ("▲", palette::ERROR)
        };
        div()
            .text_xs()
            .text_color(rgb(colour))
            .child(format!("{arrow}{:.0}", d.abs()))
    });
    div()
        .flex_1()
        .flex()
        .flex_col()
        .px(px(6.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .bg(rgb(palette::HOVER_BG_PALE))
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette::TEXT_QUIET))
                .child(label),
        )
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(4.0))
                .font_weight(FontWeight::BOLD)
                .child(value)
                .children(change),
        )
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use super::*;

    fn connection(to: &str, x: f64, y: f64) -> Connection {
        let end = |reference: &str, at| End {
            placement: Uuid::from_u128(1),
            pad: 0,
            reference: reference.into(),
            number: 2,
            at,
        };
        Connection {
            net: 0,
            from: end("SW6", Pt::new(0.0, 0.0)),
            to: end(to, Pt::new(x, y)),
        }
    }

    #[test]
    fn pads_of_one_name_are_told_apart() {
        let other = connection("U1", 5.0, 0.0);
        assert_eq!(
            ends_text(&other, Some((false, true)), false),
            "SW6.2 → U1.2"
        );
        let across = connection("SW6", 5.0, 1.0);
        let two_faces = ends_text(&across, Some((false, true)), false);
        assert_eq!(two_faces, "SW6.2 top → bottom");
        assert_eq!(
            ends_text(&across, Some((true, true)), false),
            "SW6.2 left → right"
        );
        assert_eq!(ends_text(&across, None, true), "SW6.2 right → left");
        let up = connection("SW6", 1.0, 5.0);
        assert_eq!(ends_text(&up, None, false), "SW6.2 lower → upper");
        assert_eq!(ends_text(&up, None, true), "SW6.2 lower → upper");
    }
}
