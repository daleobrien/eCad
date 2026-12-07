//! The Connections card's **Lengths**: each net with a length limit as a
//! bar filling towards it (red past it), and each differential pair's two
//! lengths with how far apart they are (`ecad_core::lengths`).

use super::rules_panel::quiet;
use super::*;
use ecad_core::lengths::{self, NetLength, SKEW};

/// The bar's width at its limit, pixels.
const BAR: f32 = 120.0;

impl SheetView {
    /// The Lengths section, when any net has a limit or a partner.
    pub(crate) fn lengths_section(&self) -> Option<Div> {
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
        for net in found.iter().filter(|n| n.limit.is_some()) {
            section = section.child(limit_row(net));
        }
        for net in &found {
            let Some(other) = net.pair.and_then(|p| found.iter().find(|n| n.net == p)) else {
                continue;
            };
            if net.net < other.net {
                section = section.child(pair_row(net, other));
            }
        }
        Some(section)
    }
}

/// A net's name, its bar and "38.2 / 50 mm".
fn limit_row(net: &NetLength) -> Div {
    let limit = net.limit.unwrap_or_default();
    let progress = net.progress().unwrap_or_default();
    let colour = if net.too_long() {
        palette::ERROR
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
                .child(
                    div()
                        .w(px(BAR * progress.min(1.0) as f32))
                        .h_full()
                        .rounded(px(3.0))
                        .bg(rgb(colour)),
                ),
        )
        .child(quiet(format!("{:.1} / {:.0} mm", net.routed, limit)))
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
