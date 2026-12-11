//! The Connections card's **Lengths**: each net with a length limit or a
//! shortest as a bar filling towards it (red past its longest, amber short
//! of its shortest, with **Lengthen** adding meanders), and each differential pair's two
//! lengths with how far apart they are (`ecad_core::lengths`), **Route
//! pair** to route a pair's connections as one
//! (`ecad_core::suggest::pair`), and **Match lengths** to add meanders to
//! the shorter (`ecad_core::tune`).

use super::rules_panel::quiet;
use super::segmented::action_button_at;
use super::*;
use ecad_core::lengths::{self, NetLength, SKEW};
use ecad_core::suggest::pair;

/// The bar's width at its limit, pixels.
const BAR: f32 = 120.0;

impl SheetView {
    /// The Lengths section, when any net has a limit or a partner.
    pub(crate) fn lengths_section(&self, cx: &mut Context<Self>) -> Option<Div> {
        let derived = self.derived();
        let copper = derived.copper.as_ref()?;
        let found = lengths::lengths(&self.drawing, &derived.netlist, copper);
        if found.is_empty() {
            return None;
        }
        let mut section = div().flex().flex_col().gap(px(3.0)).child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Lengths"),
        );
        for net in found
            .iter()
            .filter(|n| n.limit.is_some() || n.min.is_some())
        {
            let mut row = limit_row(net);
            if net.too_short() {
                let n = net.net;
                row = row.child(action_button_at(
                    cx,
                    "tune-net",
                    n,
                    "Lengthen",
                    false,
                    move |this, cx| this.tune_net(n, cx),
                ));
            }
            section = section.child(row);
        }
        for net in &found {
            let Some(other) = net.pair.and_then(|p| found.iter().find(|n| n.net == p)) else {
                continue;
            };
            if net.net < other.net {
                let (a, b) = (net.net, other.net);
                let to_route = derived
                    .connections
                    .list
                    .iter()
                    .any(|c| c.net == a || c.net == b);
                let mut row = pair_row(net, other);
                let apart = (net.routed - other.routed).abs();
                if !to_route && net.done && other.done && apart > SKEW / 4.0 {
                    row = row.child(action_button_at(
                        cx,
                        "tune-pair",
                        a,
                        "Match lengths",
                        false,
                        move |this, cx| this.tune_pair(a, b, cx),
                    ));
                }
                if to_route {
                    row = row.child(action_button_at(
                        cx,
                        "route-pair",
                        a,
                        "Route pair",
                        false,
                        move |this, cx| this.route_pair(a, b, cx),
                    ));
                }
                section = section.child(row);
            }
        }
        Some(section)
    }
}

impl SheetView {
    /// Meanders on net `net` to make it up to its shortest, as one undo.
    fn tune_net(&mut self, net: usize, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let footprints = self.derived().footprints.clone();
        let done = ecad_core::tune::tune_net(&self.drawing, &footprints, net);
        self.apply_tuning(done, "It's already long enough.", cx);
    }

    /// Meanders on the shorter of the pair of nets `a` and `b` to match
    /// the other, as one undo; what it did is said under the card.
    fn tune_pair(&mut self, a: usize, b: usize, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let footprints = self.derived().footprints.clone();
        let done = ecad_core::tune::tune_pair(&self.drawing, &footprints, (a, b));
        self.apply_tuning(done, "The pair already matches.", cx);
    }

    /// Lay the meanders `done` found, as one undo, saying what was added
    /// (or `already` when none were needed).
    fn apply_tuning(
        &mut self,
        done: Option<ecad_core::tune::Tuning>,
        already: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(done) = done else {
            self.lay_note = Some(already.into());
            cx.notify();
            return;
        };
        if done.tuned.is_empty() {
            self.lay_note = Some(format!(
                "No room beside {} for meanders to add {:.2} mm.",
                done.net, done.short_by
            ));
            cx.notify();
            return;
        }
        self.push_undo();
        ecad_core::tune::apply(Arc::make_mut(&mut self.drawing), &done.tuned);
        self.lay_note = Some(if done.added + 0.01 >= done.short_by {
            format!("Added {:.2} mm of meanders to {}.", done.added, done.net)
        } else {
            format!(
                "Added {:.2} of the {:.2} mm {} was short; there's no room for more.",
                done.added, done.short_by, done.net
            )
        });
        cx.notify();
    }

    /// Route the connections of the pair of nets `a` and `b` as one, in
    /// the background, laying what's found as one undo.
    fn route_pair(&mut self, a: usize, b: usize, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let derived = self.derived();
        let pairs = pair::matched(&derived.connections.list, a, b);
        if pairs.is_empty() {
            self.lay_note =
                Some("The pair's nets have no connections beside each other to route.".into());
            cx.notify();
            return;
        }
        let drawing = self.drawing.clone();
        let footprints = derived.footprints.clone();
        // The partner follows the first track, steered along it.
        let (engine, note) = self.steering_engine("Pair routing");
        self.lay_note = None;
        self.run_routing(
            "Routing pair",
            pairs.len() * 2,
            move |progress| {
                let mut layings = Vec::new();
                let mut failed = Vec::new();
                pair::route_pairs_using(&drawing, &footprints, &pairs, Some(engine), &mut |s| {
                    match s.result {
                        Ok(laying) => layings.push(laying),
                        Err(why) => failed.push(format!(
                            "{} → {}: {}",
                            s.from.label(),
                            s.to.label(),
                            why.reason
                        )),
                    }
                    progress.step();
                    !progress.stopped()
                });
                (layings, failed)
            },
            move |view,
                  (layings, failed): (Vec<ecad_core::laid::Laying>, Vec<String>),
                  current,
                  cx| {
                if !current {
                    view.lay_note =
                        Some("The board changed while routing, so nothing was laid.".into());
                    cx.notify();
                    return;
                }
                if !layings.is_empty() {
                    view.push_undo();
                    for laying in &layings {
                        view.put_laying(laying);
                    }
                }
                let said = match failed.first() {
                    None => format!("Routed the pair: {} tracks.", layings.len()),
                    Some(first) => format!(
                        "Routed {} of the pair's {}. {first}",
                        layings.len(),
                        layings.len() + failed.len()
                    ),
                };
                view.lay_note = Some(super::guide::with_note(said, note));
                cx.notify();
            },
            cx,
        );
    }
}

/// A net's name, its bar and "38.2 / 50 mm" (or "at least 40 mm"); the
/// bar runs to its longest, else its shortest, with a mark at its
/// shortest.
fn limit_row(net: &NetLength) -> Div {
    let full = net.limit.or(net.min).unwrap_or(1.0).max(1e-9);
    let progress = net.routed / full;
    let colour = if net.too_long() {
        palette::ERROR
    } else if net.too_short() {
        palette::WARNING
    } else if net.done {
        palette::SUCCESS
    } else {
        palette::ACCENT
    };
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .w(px(70.0))
                .truncate()
                .text_sm()
                .child(net.name.clone()),
        )
        .child(
            div()
                .w(px(BAR))
                .h(px(6.0))
                .rounded(px(3.0))
                .bg(rgb(palette::TRACK_BG))
                .relative()
                .child(
                    div()
                        .w(px(BAR * progress.min(1.0) as f32))
                        .h_full()
                        .rounded(px(3.0))
                        .bg(rgb(colour)),
                )
                .children(net.min.map(|min| {
                    div()
                        .absolute()
                        .top(px(-2.0))
                        .left(px(BAR * (min / full).min(1.0) as f32 - 1.0))
                        .w(px(2.0))
                        .h(px(10.0))
                        .bg(rgb(palette::TEXT_QUIET))
                })),
        )
        .child(quiet(match (net.limit, net.min) {
            (Some(limit), Some(min)) => {
                format!("{:.1} / {:.0}–{:.0} mm", net.routed, min, limit)
            }
            (Some(limit), None) => format!("{:.1} / {:.0} mm", net.routed, limit),
            (None, min) => format!(
                "{:.1} / at least {:.0} mm",
                net.routed,
                min.unwrap_or_default()
            ),
        }))
}

/// "DP 40.1 · DM 40.3 mm, 0.2 apart", red when more than [`SKEW`] apart
/// once both are routed.
fn pair_row(a: &NetLength, b: &NetLength) -> Div {
    let skew = (a.routed - b.routed).abs();
    let off = a.done && b.done && skew > SKEW;
    let note = if a.done && b.done {
        format!("{skew:.2} mm apart")
    } else {
        "still routing".to_string()
    };
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(div().text_sm().child(format!(
            "{} {:.1} · {} {:.1} mm",
            a.name, a.routed, b.name, b.routed
        )))
        .child(
            div()
                .text_sm()
                .text_color(rgb(if off {
                    palette::ERROR
                } else {
                    palette::TEXT_QUIET
                }))
                .child(note),
        )
}
