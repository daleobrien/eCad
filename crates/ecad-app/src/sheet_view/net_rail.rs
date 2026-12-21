//! The Rail section of a power net's card: where the rail comes from (a
//! regulator's output, a connector) and what it can give, each part powered
//! from it and what it draws, from the parts' own fields (see
//! [`ecad_core::rails`]), and the total against the limit, red when it's
//! over. Click a part to show it. When the total is known, one click makes
//! it the net's current, so the track is wide enough for it.

use super::cards::{fold_heading, summary};
use super::net_edit::NetView;
use super::*;
use ecad_core::rails::{rail, Rail, RailPart};
use ecad_core::rules::amps_text;

impl SheetView {
    /// The Rail section for the net through `part`, if it's a supply.
    pub(super) fn rail_section(
        &self,
        part: Uuid,
        net: &NetView,
        current: Option<f64>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let derived = self.derived();
        let rail = rail(&self.drawing, &derived.netlist, net.index)?;
        if rail.sources.is_empty() && rail.loads.is_empty() {
            return None;
        }
        let open = self.net_rail_open;
        let total = rail.total();
        let mut section = div().flex().flex_col().gap(px(2.0)).child(fold_heading(
            "net-rail-heading",
            open,
            "Rail",
            Some(summary(load_summary(&rail))),
            None,
            cx,
            |this| this.net_rail_open = !this.net_rail_open,
        ));
        if !open {
            return Some(section);
        }
        if let Some(volts) = rail.voltage.filter(|_| rail.voltage_from_name) {
            section = section.child(note(format!("{volts} V, from the net's name")));
        }
        section = section.child(note("From".into()));
        if rail.sources.is_empty() {
            section = section.child(note(
                "No source found: a regulator's output, or a part that says what it \
                 can supply in its Parameters."
                    .into(),
            ));
        }
        for (i, source) in rail.sources.iter().enumerate() {
            let amps = source.amps.map_or("limit not given".into(), |a| {
                format!("up to {}", amps_text(a))
            });
            section = section.child(self.rail_row(("rail-source", i), source, amps, cx));
        }
        section = section.child(note("Powering".into()));
        for (i, load) in rail.loads.iter().enumerate() {
            // "≈" for a part-wide figure shared between rails; a regulator
            // names the rails its draw includes.
            let mut amps = load.amps.map_or("—".into(), amps_text);
            if load.estimate {
                amps = format!("≈ {amps}");
            }
            if !load.feeds.is_empty() {
                amps = format!("{amps} (with {})", load.feeds.join(", "));
            }
            section = section.child(self.rail_row(("rail-load", i), load, amps, cx));
        }
        let unknown = rail.unknown();
        let mut line = format!("Total {}", amps_text(total));
        if let Some(limit) = rail.limit() {
            line.push_str(&format!(" of {}", amps_text(limit)));
        }
        if unknown > 0 {
            line.push_str(&match unknown {
                1 => ", 1 part not saying".to_string(),
                n => format!(", {n} parts not saying"),
            });
        }
        let colour = if rail.overloaded() {
            palette::ERROR
        } else {
            palette::INK
        };
        section = section.child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(colour))
                .child(line),
        );
        if unknown > 0 {
            section = section.child(note(
                "A part says what it draws in its Parameters, under Supply.".into(),
            ));
        }
        // The total as the net's current, for its track width.
        if total > 0.0 && current.is_none_or(|amps| (amps - total).abs() > 1e-9) {
            section = section.child(
                div()
                    .id("rail-use-total")
                    .text_xs()
                    .text_color(rgb(palette::ACCENT))
                    .cursor_pointer()
                    .child(format!("Use {} as the net's current", amps_text(total)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            this.push_undo();
                            if !this.change_net(part, |props| props.current = Some(total)) {
                                this.history.undo.pop();
                            }
                            cx.notify();
                        }),
                    ),
            );
        }
        Some(section)
    }

    /// A part on the rail and its current; click to show it.
    fn rail_row(
        &self,
        id: (&'static str, usize),
        found: &RailPart,
        amps: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (page, at, part) = (found.page, found.at, found.part);
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(4.0))
            .rounded(px(4.0))
            .text_sm()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(palette::HOVER_BG)))
            .child(div().flex_1().child(found.reference.clone()))
            .child(div().text_color(rgb(palette::TEXT_QUIET)).child(amps))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    this.reveal(page, at, Some(part), cx)
                }),
            )
    }
}

/// The rail's load at a glance: "115 of 300 mA", "115 mA".
fn load_summary(rail: &Rail) -> String {
    match rail.limit() {
        Some(limit) => format!("{} of {}", amps_text(rail.total()), amps_text(limit)),
        None => amps_text(rail.total()),
    }
}

fn note(text: String) -> Div {
    div()
        .text_xs()
        .text_color(rgb(palette::TEXT_QUIET))
        .child(text)
}
