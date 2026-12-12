//! The Connections card in the board's details: how routable the placement
//! is (connections still to route, how many cross, their length, and how
//! that changed with the last move), then the bundles and the connections
//! still to route. Click one to light its net and look at it; double-click
//! to start routing from it. Below, whether the ratsnest is drawn bundled,
//! whether crowded areas are shaded, and whether routing shows the new
//! router's ghost. See [`ecad_core::connections`].

use super::cards::{card, fold_heading, icon_button, summary};
use super::rules_panel::quiet;
use super::segmented::{action_button, toggles, Choice};
use super::*;
use ecad_core::connections::{Connections, End, Routability};

/// Rows listed before "Show all".
const ROWS_AT_FIRST: usize = 12;
/// Net names shown on a bundle's row before "…".
const NETS_SHOWN: usize = 2;

/// What the toggles under the list switch.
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
            self.connections_open,
            "Connections",
            Some(summary(headline)),
            None,
            cx,
            |this| this.connections_open = !this.connections_open,
        ));
        if !self.connections_open {
            return card;
        }
        let shown = toggles(
            cx,
            "connections-show",
            vec![
                (
                    Choice::text("Bundle", Show::Bundles)
                        .tip("Draw connections between the same two parts as one line"),
                    self.bundle_ratsnest,
                ),
                (
                    Choice::text("Congestion", Show::Congestion)
                        .tip("Shade where many connections pass"),
                    self.show_congestion,
                ),
                (
                    Choice::text("New router", Show::Topo).tip(
                        "While routing, ghost the new router's way to the next pad, and the free space it searched",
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
        let faulty = self.faulty_routes();
        let widen = self.faulty_widenings(&faulty).len();
        let faulty = faulty.len();
        let route_all = (!connections.list.is_empty() || faulty > 0 || widen > 0).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(action_button(
                    cx,
                    "route-all",
                    "Route all",
                    false,
                    move |this, cx| this.route_all(cx),
                ))
                .child(quiet({
                    let plural = |n: usize| if n == 1 { "" } else { "s" };
                    let mut also = Vec::new();
                    if faulty > 0 {
                        also.push(format!(
                            "laying {faulty} faulty route{} again",
                            plural(faulty)
                        ));
                    }
                    if widen > 0 {
                        also.push(format!("widening {widen} narrow track{}", plural(widen)));
                    }
                    let engine = format!("with the {} engine", self.route_engine().name());
                    match also.is_empty() {
                        true => engine,
                        false => format!("{engine}, {}", also.join(" and ")),
                    }
                }))
        });
        card.child(self.routability_strip(routability))
            .children(self.cost_line())
            .child(self.connection_rows(connections, cx))
            .child(self.engine_row(cx))
            .child(self.compare_engines_row(cx))
            .children(route_all)
            .children(self.lengths_section(cx))
            .children(self.swaps_section(cx))
            .children(self.nudges_section(cx))
            .child(self.suggest_section(cx))
            .children(self.candidates_section(cx))
            .children(self.lay_note.clone().map(quiet))
            .child(shown)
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

    /// Bundles first, then the connections in none.
    fn connection_rows(&self, connections: &Connections, cx: &mut Context<Self>) -> Div {
        let mut rows = div().flex().flex_col().gap(px(1.0));
        if connections.list.is_empty() {
            return rows.child(quiet("Nothing left to route.".into()));
        }
        let derived = self.derived();
        let nets = &derived.netlist.nets;
        let name = |net: usize| nets.get(net).map_or_else(|| "?".into(), |n| n.name.clone());
        let all: Vec<Row> = (0..connections.bundles.len())
            .map(Row::Bundle)
            .chain(connections.loose().into_iter().map(Row::Loose))
            .collect();
        let shown = if self.connections_all {
            all.len()
        } else {
            all.len().min(ROWS_AT_FIRST)
        };
        for (index, row) in all.iter().take(shown).enumerate() {
            let members: Vec<usize> = match *row {
                Row::Bundle(b) => connections.bundles[b].members.clone(),
                Row::Loose(c) => vec![c],
            };
            let (left, right, first, middle) = match *row {
                Row::Bundle(b) => {
                    let bundle = &connections.bundles[b];
                    let nets = bundle.nets(&connections.list);
                    let mut named: Vec<String> =
                        nets.iter().take(NETS_SHOWN).map(|&n| name(n)).collect();
                    if nets.len() > NETS_SHOWN {
                        named.push("…".into());
                    }
                    let left = div()
                        .flex()
                        .gap(px(4.0))
                        .child(format!(
                            "{} ⇄ {}",
                            bundle.references[0], bundle.references[1]
                        ))
                        .child(quiet("bundle".into()));
                    let right = format!("{} · {}", bundle.count(), named.join(", "));
                    let first = connections.list[bundle.members[0]].from.clone();
                    (left, right, first, bundle.middle())
                }
                Row::Loose(c) => {
                    let connection = &connections.list[c];
                    let left = div()
                        .flex()
                        .min_w(px(0.0))
                        .gap(px(4.0))
                        .child(div().truncate().child(name(connection.net)))
                        .child(quiet(format!(
                            "{} → {}",
                            connection.from.label(),
                            connection.to.label()
                        )));
                    let right = format!("{:.1} mm", connection.length());
                    (left, right, connection.from.clone(), connection.midpoint())
                }
            };
            rows = rows.child(
                div()
                    .id(("connection", index))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(3.0))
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
                    .child(icon_button(
                        ("route-connection", index),
                        Icon::Route,
                        false,
                        "Route it with the new router",
                        cx,
                        move |this, cx| this.route_connections(members.clone(), cx),
                    ))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                            this.show_connection(&first, middle, ev.click_count >= 2, cx);
                        }),
                    ),
            );
        }
        let hidden = all.len() - shown;
        let toggle = if self.connections_all && all.len() > ROWS_AT_FIRST {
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
                        this.connections_all = !this.connections_all;
                        cx.notify();
                    }),
                )
        }))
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
        if !self.routing {
            self.toggle_routing(cx);
        }
        self.ensure_board_footprints();
        self.begin_route(at);
        self.route_pending = vec![at];
        self.route_cursor = Some(at);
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
            self.ox = screen_x - point.x as f32 * self.zoom;
            self.oy = screen_y - (self.sheet_h - point.y as f32) * self.zoom;
            self.fits = false;
        }
        cx.notify();
    }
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
