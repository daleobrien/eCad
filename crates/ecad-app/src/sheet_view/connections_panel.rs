//! Two of the Route activity's cards. Options: every choice, as rows of
//! icons: what the Route button routes, how far, what may change and whether
//! it's laid when done ([`super::route_button`]); track angles, the engine,
//! pushing copper aside, vias in pads ([`super::engine_row`]); and what's
//! shown (the ratsnest bundled, crowded areas shaded, the new router's
//! ghost). The buttons are in the Actions card between the two
//! ([`super::route_actions`]). Connections: how routable the placement is
//! at the right of its heading (how many connections cross, their length,
//! and how that changed with the last move), then a tab each ([`Tab`]) for
//! the bundles and connections still to route, lengths, swaps and nudges. A
//! list too long scrolls in the card ([`super::scroll_box`]). Click one to pick it (light its net and look at it), Shift- or
//! Cmd-click to pick more, double-click to start routing from it by hand.
//! See [`ecad_core::connections`].

use super::cards::{card, fold_heading, option_row, summary};
use super::rules_panel::quiet;
use super::scroll_box::{scroll_box, BAR_ROOM};
use super::segmented::{choice_icon, toggles, Choice, SEGMENT_PAD};
use super::*;
use std::ops::Range;

use ecad_core::connections::{Connection, Connections, End, Routability};

/// A connection picked in the list, by its two pads (footprint placement
/// and pad index each), so it stays picked while the list changes.
pub(crate) type Picked = (Uuid, usize, Uuid, usize);

/// `c` as a [`Picked`].
pub(crate) fn picked(c: &Connection) -> Picked {
    (c.from.placement, c.from.pad, c.to.placement, c.to.pad)
}

/// How high a row of the list is, and how many show before it scrolls.
const ROW_H: f32 = 22.0;
const ROWS_SHOWN: usize = 12;
/// How many nudges, two lines each, fit in the same room.
const NUDGES_FIT: usize = 6;
/// Net names shown on a bundle's row before "…".
const NETS_SHOWN: usize = 2;

/// What the Options card's Show toggles switch.
#[derive(Copy, Clone)]
enum Show {
    Bundles,
    Congestion,
    Topo,
}

/// What the Connections card lists.
#[derive(Copy, Clone, Default, Debug, PartialEq)]
pub(crate) enum Tab {
    #[default]
    Open,
    Lengths,
    Swaps,
    Nudges,
}

/// A row of the list, by index: a bundle, a connection of the open bundle
/// above it, or one in no bundle.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Row {
    Bundle(usize),
    Member(usize),
    Loose(usize),
}

impl SheetView {
    /// How routable the board is now.
    pub(crate) fn routability(&self) -> Routability {
        self.derived().connections.routability()
    }

    /// The Options card: every choice of the Route activity, and no button
    /// that does anything (those are [`super::route_actions`]'s).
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
                    self.routing.bundle_ratsnest,
                ),
                (
                    Choice::shown(choice_icon(Icon::ShowCongestion), Show::Congestion)
                        .tip("Congestion: shade where many connections pass"),
                    self.routing.show_congestion,
                ),
                (
                    Choice::shown(choice_icon(Icon::ShowRouter), Show::Topo).tip(
                        "New router: while routing, ghost its way to the next pad, and the free space it searched",
                    ),
                    self.routing.show_topo,
                ),
            ],
            |this, which, cx| {
                match which {
                    Show::Bundles => this.routing.bundle_ratsnest = !this.routing.bundle_ratsnest,
                    Show::Congestion => this.routing.show_congestion = !this.routing.show_congestion,
                    Show::Topo => this.routing.show_topo = !this.routing.show_topo,
                }
                cx.notify();
            },
        );
        card.child(self.route_rows(cx))
            .child(self.angles_row(cx))
            .child(self.engine_row(cx))
            .child(self.push_aside_row(cx))
            .child(self.vias_in_pads_row(cx))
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
            (self.open.connections && routability.unrouted > 0)
                .then(|| self.routability_line(routability).into_any_element()),
            cx,
            |this| this.open.connections = !this.open.connections,
        ));
        if !self.open.connections {
            return card;
        }
        // What would change the board, and so drop what Improve has found, is
        // put away until that's kept or put away; but not the list of a Swap
        // all going.
        let improving = self.routing.improving.is_some();
        let swaps = !improving || self.job_going(super::swap_card::SWAPPING);
        let waits = || quiet("Waits until what Route found is kept or put away.".into());
        let lengths = self.lengths_section(cx);
        let tab = match self.connections_tab {
            Tab::Lengths if lengths.is_none() => Tab::Open,
            tab => tab,
        };
        let mut tabs = vec![(
            Tab::Open,
            format!("Open {}", routability.unrouted),
            "Connections still to route. Click one to pick it, Shift- or Cmd-click for more, double-click to route from it by hand",
        )];
        if lengths.is_some() {
            let tip = "Nets with a length to keep to, and pairs to match";
            tabs.push((Tab::Lengths, "Lengths".into(), tip));
        }
        let count = |shown: bool, name: &str, count: String| match shown {
            true => format!("{name} {count}"),
            false => name.to_string(),
        };
        tabs.push((
            Tab::Swaps,
            count(swaps, "Swaps", self.swaps_count(cx)),
            "Pins and gates that could trade places and leave the whole board better",
        ));
        let nudge_count = self.nudge_suggestions().len();
        tabs.push((
            Tab::Nudges,
            count(!improving, "Nudges", nudge_count.to_string()),
            "Small moves of parts that leave the connections crossing less, or shorter. Click one to see it on the board",
        ));
        let chosen = |(t, label, tip): (Tab, String, &'static str)| {
            let label = div().text_xs().child(label);
            Choice::shown(label, t).tip(tip)
        };
        let strip = segmented::tabs(
            cx,
            "connections-tabs",
            tabs.into_iter().map(chosen).collect(),
            tab,
            |this, tab, cx| this.show_connections_tab(tab, cx),
        );
        let body = match tab {
            Tab::Open => self.connection_rows(connections, cx),
            Tab::Lengths => self.scrolled(lengths.unwrap_or_else(div), false),
            Tab::Swaps if swaps => self.scrolled(self.swaps_list(cx), false),
            Tab::Nudges if !improving => {
                self.scrolled(self.nudges_list(cx), nudge_count > NUDGES_FIT)
            }
            Tab::Swaps | Tab::Nudges => waits(),
        };
        card.child(strip).child(body)
    }

    /// Show the Connections card's list `tab`, from its top.
    pub(super) fn show_connections_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.connections_tab != tab {
            self.connections_tab = tab;
            self.connections_scroll.set_offset(gpui::Point::default());
            // Its ghost would be left on the board with no row to put it away.
            self.pcb.nudge_shown = None;
        }
        cx.notify();
    }

    /// `rows` in the room the list of connections has, scrolling past it.
    /// `over` when they're known to, before they've first been drawn.
    fn scrolled(&self, rows: Div, over: bool) -> Div {
        let handle = &self.connections_scroll;
        let over = over || handle.max_offset().y > px(0.0);
        let list = div()
            .id("connections-scroll")
            .max_h(px(ROW_H * ROWS_SHOWN as f32))
            .overflow_y_scroll()
            .track_scroll(handle)
            .child(rows.when(over, |d| d.pr(px(BAR_ROOM))));
        scroll_box(list, handle)
    }

    /// Pick `keys` (a row's connections): on their own, or with `adding`,
    /// added to those picked (or taken away, when all already are).
    fn pick_connections(&mut self, keys: &[Picked], adding: bool) {
        if !adding {
            self.routing.picked_connections = keys.to_vec();
            return;
        }
        if keys
            .iter()
            .all(|k| self.routing.picked_connections.contains(k))
        {
            self.routing
                .picked_connections
                .retain(|k| !keys.contains(k));
        } else {
            for k in keys {
                if !self.routing.picked_connections.contains(k) {
                    self.routing.picked_connections.push(*k);
                }
            }
        }
    }

    /// "0 crossed · 33 mm" for the card's heading, each with how the last
    /// move changed it.
    fn routability_line(&self, now: Routability) -> Div {
        let before = self.routing.routability_before;
        let crossings = before.map(|b| now.crossings as f64 - b.crossings as f64);
        let length = before.map(|b| now.length - b.length);
        div()
            .flex()
            .flex_none()
            .gap(px(3.0))
            .child(quiet(format!("{} crossed", now.crossings)))
            .children(change_mark(crossings))
            .child(quiet(format!("· {:.0} mm", now.length)))
            .children(change_mark(length))
    }

    /// The three numbers: to route, crossings and length, with how the last
    /// move changed them.
    pub(crate) fn routability_strip(&self, now: Routability) -> Div {
        let before = self.routing.routability_before;
        let crossings = before.map(|b| now.crossings as f64 - b.crossings as f64);
        let length = before.map(|b| now.length - b.length);
        div()
            .flex()
            .gap(px(6.0))
            .child(tile("To route", now.unrouted.to_string(), None))
            .child(tile("Crossings", now.crossings.to_string(), crossings))
            .child(tile("Length", format!("{:.0}", now.length), length))
    }

    /// The list's rows: the bundles, each open one's connections under it,
    /// then the connections in none.
    fn listed(&self, connections: &Connections) -> Vec<Row> {
        let mut rows = Vec::new();
        for (b, bundle) in connections.bundles.iter().enumerate() {
            rows.push(Row::Bundle(b));
            if self.routing.open_bundles.contains(&bundle.ends) {
                rows.extend(bundle.members.iter().map(|&m| Row::Member(m)));
            }
        }
        rows.extend(connections.loose().into_iter().map(Row::Loose));
        rows
    }

    /// The list, scrolling past [`ROWS_SHOWN`]; only the rows seen are made.
    /// A bundle's row says how many connections it holds; its arrow opens it
    /// to list each one.
    fn connection_rows(&self, connections: &Connections, cx: &mut Context<Self>) -> Div {
        let count = self.listed(connections).len();
        if count == 0 {
            return quiet("Nothing left to route.".into());
        }
        let over = count > ROWS_SHOWN;
        let rows = cx.processor(move |this: &mut Self, range: Range<usize>, _window, cx| {
            let derived = this.derived();
            let connections = &derived.connections;
            let listed = this.listed(connections);
            let row = |index: usize| {
                let row = match *listed.get(index)? {
                    Row::Bundle(b) => {
                        let open = this
                            .routing
                            .open_bundles
                            .contains(&connections.bundles[b].ends);
                        this.bundle_row(index, connections, b, open, cx)
                    }
                    Row::Member(c) => {
                        this.loose_row(("bundle-member", c).into(), connections, c, true, cx)
                    }
                    Row::Loose(c) => {
                        this.loose_row(("connection", index).into(), connections, c, false, cx)
                    }
                };
                let room = div().w_full().when(over, |d| d.pr(px(BAR_ROOM)));
                Some(room.child(row))
            };
            range.filter_map(row).collect::<Vec<_>>()
        });
        let list = gpui::uniform_list("connections-list", count, rows)
            .track_scroll(&self.connections_list)
            .h(px(ROW_H * count.min(ROWS_SHOWN) as f32));
        let handle = self.connections_list.0.borrow().base_handle.clone();
        scroll_box(list, &handle)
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
                    if let Some(i) = this.routing.open_bundles.iter().position(|e| *e == ends) {
                        this.routing.open_bundles.remove(i);
                    } else {
                        this.routing.open_bundles.push(ends);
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
                "{} ↔ {}",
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
            .items_baseline()
            .min_w(px(0.0))
            .gap(px(4.0))
            .child(div().truncate().child(self.net_name(connection.net)))
            .child(quiet(ends_text(
                connection,
                self.faces(connection),
                self.pcb.from_below,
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
        let is_picked = !keys.is_empty()
            && keys
                .iter()
                .all(|k| self.routing.picked_connections.contains(k));
        let (first, middle) = look;
        let row = div()
            .id(id)
            .flex()
            .items_center()
            .h(px(ROW_H))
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
        self.pcb.pad = Some((from.placement, from.pad));
        if let Some(board) = self.board_ref() {
            let point = crate::render::board_to_sheet(board, self.pcb.from_below, middle);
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
/// as the board is seen: "SW6.2 T → B" (top, bottom), "SW6.2 left → right".
fn ends_text(c: &Connection, faces: Option<(bool, bool)>, from_below: bool) -> String {
    let (from, to) = (c.from.label(), c.to.label());
    if from != to {
        return format!("{from} → {to}");
    }
    let face = |bottom| if bottom { "B" } else { "T" };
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

/// How a number changed: green when it went down, red when up.
fn change_mark(change: Option<f64>) -> Option<Div> {
    change.filter(|d| d.abs() >= 0.5).map(|d| {
        let (arrow, colour) = if d < 0.0 {
            ("▼", palette::SUCCESS)
        } else {
            ("▲", palette::ERROR)
        };
        div()
            .text_xs()
            .text_color(rgb(colour))
            .child(format!("{arrow}{:.0}", d.abs()))
    })
}

/// One of the routability numbers, with how it changed: green when it went
/// down, red when up.
fn tile(label: &'static str, value: String, change: Option<f64>) -> Div {
    let change = change_mark(change);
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
        assert_eq!(two_faces, "SW6.2 T → B");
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
