//! The net card, in the details of a selected wire or net label: the net's
//! name, its class, the current and voltage on it, how soon to route it,
//! whether its tracks may be narrow at tight pads,
//! the net it pairs with and its length, with the board's track width and
//! gap worked out from them (in blue; click one to set it by hand), and its
//! pins, folded away; a power net's rail too (`net_rail`). The changes it
//! makes are in `net_edit`.

use super::cards::{card, fold_heading, summary};
use super::net_edit::{number, ClassPick};
use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::net_props::{BaseClass, Priority};
use ecad_core::rules::{amps_text, class_narrow_ends, net_rules};

/// Where values worked out for the board are shown.
const DERIVED: u32 = palette::ACCENT;
/// The labels' column: narrower than other details', so the class and
/// priority choices fit beside them.
const LABEL_WIDTH: f32 = 60.0;
/// Every typed value's box, so they line up.
const VALUE_WIDTH: f32 = 64.0;

impl SheetView {
    /// The net card for wire or label `part`, if it's on a net.
    pub(crate) fn net_card(&self, part: Uuid, cx: &mut Context<Self>) -> Option<Div> {
        let net = self.net_view(part)?;
        let props = self.net_props_of(&net);
        let board = self.rules_board();
        let rules = net_rules(&self.drawing, &board, &net.name, net.guess);
        let guess = net.guess;

        let name = self
            .edit_box(
                "net-name",
                EditTarget::NetName { part },
                if net.named {
                    net.name.clone()
                } else {
                    format!("unnamed ({})", net.name)
                },
                cx,
                move |this, cx| this.start_net_edit(part, None, cx),
            )
            .font_weight(FontWeight::BOLD);
        let heading = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().flex_1().min_w(px(0.0)).flex().child(name))
            .child(quiet(format!("Net · {} pins", net.pins.len())));

        let own = self
            .drawing
            .net_classes
            .iter()
            .position(|class| class.name == rules.class);
        let picked = own.map_or(ClassPick::Base(rules.base), ClassPick::Own);
        let classes = self.net_class_menu(part, &rules.class, picked, guess, cx);
        // A power net's supply: where it comes from and what it powers.
        let rail = (rules.base == BaseClass::Power)
            .then(|| self.rail_section(part, &net, props.current, cx))
            .flatten();

        let value_box = |this: &Self,
                         id: &'static str,
                         field: NetField,
                         shown: String,
                         cx: &mut Context<Self>| {
            this.edit_box(
                id,
                EditTarget::NetValue { part, field },
                shown,
                cx,
                move |this, cx| this.start_net_edit(part, Some(field), cx),
            )
            .w(px(VALUE_WIDTH))
        };
        // A worked-out value, its reason on hover.
        let derived = |this: &Self,
                       id: &'static str,
                       field: NetField,
                       shown: String,
                       why: String,
                       cx: &mut Context<Self>| {
            let why: SharedString = why.into();
            value_box(this, id, field, shown, cx)
                .ml_auto()
                .text_color(rgb(DERIVED))
                .tooltip(move |_window, cx| cx.new(|_cx| TextTooltip { text: why.clone() }).into())
        };
        let width = rules.track_width;
        let gap = rules.clearance;
        let current = row("Current")
            .child(value_box(
                self,
                "net-current",
                NetField::Current,
                props.current.map_or("—".into(), amps_text),
                cx,
            ))
            .child(derived(
                self,
                "net-width",
                NetField::TrackWidth,
                format!("{} mm", number(width.value)),
                format!("Track width: {}", width.reason(&props, &rules.class)),
                cx,
            ));
        let voltage = row("Voltage")
            .child(value_box(
                self,
                "net-voltage",
                NetField::Voltage,
                props
                    .voltage
                    .map_or("—".into(), |v| format!("{} V", number(v))),
                cx,
            ))
            .child(derived(
                self,
                "net-gap",
                NetField::Clearance,
                format!("{} mm", number(gap.value)),
                format!("Gap: {}", gap.reason(&props, &rules.class)),
                cx,
            ));
        let priority = row("Priority").child(chooser(
            cx,
            "net-priority",
            Priority::ALL
                .into_iter()
                .map(|p| Choice::text(p.name(), p))
                .collect(),
            props.priority,
            move |this, priority, _cx| this.set_net_priority(part, priority),
        ));
        // What its class says, for the choice that follows it.
        let class_says = match class_narrow_ends(&self.drawing, &rules.class) {
            true => "As its class says: narrow where a pad is too tight for its width",
            false => "As its class says: full width everywhere",
        };
        let at_pads = row("At pads").child(chooser(
            cx,
            "net-narrow-ends",
            vec![
                Choice::text("Class", None).tip(class_says),
                Choice::text("Narrow", Some(true))
                    .tip("May be narrow where a pad is too tight for its width"),
                Choice::text("Full", Some(false)).tip("Full width everywhere"),
            ],
            props.narrow_ends,
            move |this, to, _cx| this.set_net_narrow_ends(part, to),
        ));
        let pair = row("Pair with").child(value_box(
            self,
            "net-pair",
            NetField::PairWith,
            props.pair_with.clone().unwrap_or_else(|| "none".into()),
            cx,
        ));
        // A pair's own gap, once it pairs with another.
        let pair_gap = props.pair_with.is_some().then(|| {
            row("Pair gap").child(value_box(
                self,
                "net-pair-gap",
                NetField::PairGap,
                props
                    .pair_gap
                    .map_or("clearance".into(), |g| format!("{} mm", number(g))),
                cx,
            ))
        });
        let length = row("Length").child(value_box(
            self,
            "net-length",
            NetField::Length,
            props
                .length
                .map_or("any".into(), |l| format!("{} mm", number(l))),
            cx,
        ));
        let shortest = row("Shortest").child(value_box(
            self,
            "net-min-length",
            NetField::MinLength,
            props
                .min_length
                .map_or("any".into(), |l| format!("{} mm", number(l))),
            cx,
        ));
        let hint = "Blue: the board's track width and gap. Hover for why; click to set by hand.";

        let open = self.net_pins_open;
        let pins_summary = summary(match net.pins.len() {
            0 => "none".to_string(),
            _ => net.pins.join(", "),
        });
        let mut pins = div().flex().flex_col();
        if open {
            for pin in &net.pins {
                pins = pins.child(div().text_sm().child(pin.clone()));
            }
        }
        Some(
            card()
                .child(heading)
                .child(row("Class").child(classes))
                .child(current)
                .child(voltage)
                .child(priority)
                .child(at_pads)
                .child(pair)
                .children(pair_gap)
                .child(length)
                .child(shortest)
                .children(rail)
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(hint),
                )
                .child(fold_heading(
                    "net-pins-heading",
                    open,
                    "Pins",
                    Some(pins_summary),
                    None,
                    cx,
                    |this| this.net_pins_open = !this.net_pins_open,
                ))
                .child(pins),
        )
    }
}

/// A labelled row of the card.
fn row(label: &'static str) -> Div {
    div().flex().items_center().gap(px(6.0)).child(
        div()
            .flex_none()
            .w(px(LABEL_WIDTH))
            .text_sm()
            .truncate()
            .child(label),
    )
}

fn quiet(text: String) -> Div {
    div()
        .flex_none()
        .text_xs()
        .text_color(rgb(palette::TEXT_QUIET))
        .child(text)
}
