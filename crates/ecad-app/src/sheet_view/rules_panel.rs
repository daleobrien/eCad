//! The Rules card in the board's details: who makes the board (JLCPCB,
//! PCBWay or the board's own minimums) and their minimums for its layers and
//! copper, the net classes (`rules_classes`), and a table of the named nets
//! with the track width and gap worked out for each (see
//! [`ecad_core::rules`]). Worked-out values from a net's current or voltage
//! are blue, the fab's minimums amber, values set by hand bold; hover one
//! for why, click it to set it by hand (empty puts it back). The changes it
//! makes are in `rules_edit`.

use super::cards::{card, fold_heading, icon_button, summary};
use super::net_edit::number;
use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::rules::{net_rules, Fab, Ruled, Source};
use ecad_core::Board;

/// Values worked out from a net's current or voltage.
const DERIVED: u32 = palette::ACCENT;
/// Values held up by the fab's minimum.
const FAB_MIN: u32 = palette::WARNING;

impl SheetView {
    /// The Rules card, for `board`.
    pub(crate) fn rules_card(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let limits = board.limits();
        let mut card = card().child(fold_heading(
            "rules-heading",
            self.open.rules,
            "Rules",
            Some(summary(board.fab.name())),
            None,
            cx,
            |this| this.open.rules = !this.open.rules,
        ));
        if !self.open.rules {
            return card;
        }
        let fabs = chooser(
            cx,
            "rules-fab",
            Fab::ALL
                .into_iter()
                .map(|fab| Choice::text(fab.name(), fab))
                .collect(),
            board.fab,
            |this, fab, _cx| this.set_fab(fab),
        );
        card = card.child(fabs);
        card = if board.fab == Fab::Custom {
            card.child(self.fab_limits_grid(cx))
        } else {
            card.child(quiet(format!(
                "min track {} · gap {} · drill {} · ring {} · edge {}",
                number(limits.track),
                number(limits.gap),
                number(limits.drill),
                number(limits.ring),
                number(limits.edge),
            )))
        };
        let classes = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child("Classes")
            .child(icon_button(
                "rules-add-class",
                Icon::Plus,
                false,
                "Add a class of your own",
                cx,
                |this, _cx| this.add_net_class(),
            ));
        card = card.child(section(classes, "Track", "Gap"));
        card = card.child(self.class_rows(board, cx));
        card = card.child(section("Nets with their own rules", "Track", "Gap"));
        card = card.child(self.net_rows(board, cx));
        card.child(quiet(
            "Blue: from current or voltage; amber: the fab's minimum; bold: set by hand. \
             Hover for why; click to set by hand."
                .to_string(),
        ))
    }

    /// A row per named net: its worked-out track width and gap.
    /// A row per net whose track width or gap isn't just its class's (from
    /// its current or voltage, the fab's minimum, or set by hand); every
    /// named net once the list is opened out.
    fn net_rows(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let mut rows = div().flex().flex_col().gap(px(2.0));
        let nets: Vec<_> = self
            .rule_nets()
            .into_iter()
            .enumerate()
            .map(|(row, (name, guess))| {
                let rules = net_rules(&self.drawing, board, &name, guess);
                (row, name, rules)
            })
            .collect();
        if nets.is_empty() {
            return rows.child(quiet("No named nets yet.".into()));
        }
        let own = |rules: &ecad_core::rules::NetRules| {
            rules.track_width.from != Source::Class || rules.clearance.from != Source::Class
        };
        let with_own = nets.iter().filter(|(_, _, rules)| own(rules)).count();
        let all = self.open.rules_all_nets;
        if with_own == 0 && !all {
            rows = rows.child(quiet("Every net follows its class.".into()));
        }
        for (row, name, rules) in nets.iter().filter(|(_, _, rules)| all || own(rules)) {
            let row = *row;
            let props = self.drawing.net_props(name);
            let cell = |gap: bool, ruled: Ruled, cx: &mut Context<Self>| -> AnyElement {
                let target = EditTarget::RuleNet { row, gap };
                let why: SharedString = ruled.reason(&props, &rules.class).into();
                let mut value = self
                    .edit_box(
                        if gap { "gap" } else { "track" },
                        target,
                        number(ruled.value),
                        cx,
                        move |this, cx| this.start_rule_edit(target, cx),
                    )
                    .tooltip(move |_window, cx| {
                        cx.new(|_cx| TextTooltip { text: why.clone() }).into()
                    });
                value = match ruled.from {
                    Source::Current | Source::Voltage => value.text_color(rgb(DERIVED)),
                    Source::Fab => value.text_color(rgb(FAB_MIN)),
                    Source::Override => value.font_weight(FontWeight::BOLD),
                    Source::Class => value,
                };
                value.into_any_element()
            };
            let track = cell(false, rules.track_width, cx);
            let gap = cell(true, rules.clearance, cx);
            rows = rows.child(table_row(
                ("rules-net", row),
                div().truncate().child(name.clone()),
                track,
                gap,
            ));
        }
        // Open the list out to every net, or back to just these.
        let others = nets.len() - with_own;
        let toggle = if all {
            Some("Show only nets with their own rules".to_string())
        } else {
            (others > 0).then(|| match others {
                1 => "Show the 1 net that follows its class".to_string(),
                n => format!("Show the {n} nets that follow their class"),
            })
        };
        rows.children(toggle.map(|label| {
            div()
                .id("rules-all-nets")
                .text_xs()
                .text_color(rgb(palette::ACCENT))
                .cursor_pointer()
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                        this.open.rules_all_nets = !this.open.rules_all_nets;
                        cx.notify();
                    }),
                )
        }))
    }
}

/// A row of the Rules tables: a name, then the track and gap columns.
pub(super) fn table_row(
    id: (&'static str, usize),
    name: impl IntoElement,
    track: impl IntoElement,
    gap: impl IntoElement,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_sm()
        .child(div().flex_1().min_w(px(0.0)).child(name))
        .child(div().w(px(56.0)).flex().justify_end().child(track))
        .child(div().w(px(56.0)).flex().justify_end().child(gap))
}

/// A table's headings.
pub(super) fn section(name: impl IntoElement, track: &'static str, gap: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .mt(px(6.0))
        .text_xs()
        .text_color(rgb(palette::TEXT_QUIET))
        .child(div().flex_1().child(name))
        .child(div().w(px(56.0)).flex().justify_end().child(track))
        .child(div().w(px(56.0)).flex().justify_end().child(gap))
}

pub(super) fn quiet(text: String) -> Div {
    div()
        .text_xs()
        .text_color(rgb(palette::TEXT_QUIET))
        .child(text)
}
