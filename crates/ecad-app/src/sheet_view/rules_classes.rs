//! The Rules card's classes (the built-in ones, then the drawing's own,
//! each based on one), each with its track width and gap and how the new
//! router draws it (90°, 45°, any angle or that with arcs, narrow at tight pads or not), and, for
//! a board made to its own minimums, those minimums typed in.

use super::cards::icon_button;
use super::help::help_tip;
use super::net_edit::number;
use super::rules_panel::{quiet, table_row};
use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::net_props::BaseClass;
use ecad_core::rules::{class_narrow_ends, class_style, class_values};
use ecad_core::Board;

const GRID_GAP: Pixels = px(2.0);
const FAB_GAP: Pixels = px(6.0);

impl SheetView {
    /// The fab's minimums, typed in, for a board made to its own.
    pub(super) fn fab_limits_grid(&self, cx: &mut Context<Self>) -> Div {
        let limits = self.board_ref().map(Board::limits).unwrap_or_default();
        let mut grid = div().flex().flex_col().gap(GRID_GAP);
        for (i, field) in FabField::ALL.into_iter().enumerate() {
            let target = EditTarget::FabLimit(field);
            grid = grid.child(
                div()
                    .id(("rules-fab-limit", i))
                    .flex()
                    .items_center()
                    .gap(FAB_GAP)
                    .child(div().flex_1().text_sm().child(field.label()))
                    .child(self.edit_box(
                        "value",
                        target,
                        format!("{} mm", number(field.get(&limits))),
                        cx,
                        move |this, cx| this.start_rule_edit(target, cx),
                    )),
            );
        }
        grid
    }

    /// The name of class `row`: the built-in ones, then the drawing's own.
    pub(super) fn class_name(&self, row: usize) -> Option<String> {
        match BaseClass::ALL.get(row) {
            Some(base) => Some(base.name().to_string()),
            None => {
                let own = self.drawing.net_classes.get(row - BaseClass::ALL.len());
                own.map(|class| class.name.clone())
            }
        }
    }

    /// How class `row` has the new router draw (90°, 45°, any angle or that with arcs), in
    /// bold when `set` on the class itself; click for the next.
    fn style_chip(&self, row: usize, set: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let name = self.class_name(row).unwrap_or_default();
        let shown = class_style(&self.drawing, &name).label();
        let help = "How the new router draws this class's tracks: at 90° only, at 45° too, at any angle, or at any angle with arcs for bends; click for the next";
        self.chip(
            ("rules-class-style", row),
            shown,
            help,
            set,
            cx,
            move |this| this.toggle_class_style(row),
        )
    }

    /// Whether class `row`'s tracks may be narrow at a pad too tight for
    /// them, in bold when `set` on the class itself; click to switch.
    fn narrow_chip(&self, row: usize, set: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let name = self.class_name(row).unwrap_or_default();
        let (shown, help) = if class_narrow_ends(&self.drawing, &name) {
            (
                "narrows",
                "This class's tracks may be narrow at a pad too tight for them; click for full width everywhere",
            )
        } else {
            (
                "full width",
                "This class's tracks are full width everywhere; click to let them be narrow at a pad too tight for them",
            )
        };
        self.chip(
            ("rules-class-narrow", row),
            shown,
            help,
            set,
            cx,
            move |this| this.toggle_class_narrow_ends(row),
        )
    }

    /// A choice in a class's row, `shown` as it is now; a click makes the
    /// change.
    fn chip(
        &self,
        id: (&'static str, usize),
        shown: &'static str,
        help: &'static str,
        set: bool,
        cx: &mut Context<Self>,
        change: impl Fn(&mut Self) + 'static,
    ) -> Stateful<Div> {
        let chip = div()
            .id(id)
            .flex_none()
            .px(px(4.0))
            .rounded(px(4.0))
            .text_xs()
            .text_color(rgb(palette::TEXT_QUIET))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(palette::HOVER_BG_PALE)))
            .tooltip(help_tip(help, ""))
            .child(shown)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    change(this);
                    cx.notify();
                }),
            );
        if set {
            chip.font_weight(FontWeight::BOLD)
        } else {
            chip
        }
    }

    /// A row per class: the built-in ones (their track and gap follow the
    /// board's, or are set here, in bold), then the drawing's own (named,
    /// based on a built-in one, and removable).
    pub(super) fn class_rows(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let mut rows = div().flex().flex_col().gap(GRID_GAP);
        for (row, base) in BaseClass::ALL.into_iter().enumerate() {
            let (width, gap) = class_values(&self.drawing, board, base.name());
            let own = self
                .drawing
                .class_rules
                .get(&base)
                .copied()
                .unwrap_or_default();
            let cell = |gap_field: bool, value: f64, set: bool, cx: &mut Context<Self>| {
                let field = if gap_field {
                    ClassField::Gap
                } else {
                    ClassField::Track
                };
                let target = EditTarget::RuleClass { row, field };
                let value = self.edit_box(
                    if gap_field { "gap" } else { "track" },
                    target,
                    number(value),
                    cx,
                    move |this, cx| this.start_rule_edit(target, cx),
                );
                if set {
                    value.font_weight(FontWeight::BOLD)
                } else {
                    value
                }
            };
            let track = cell(false, width, own.track_width.is_some(), cx);
            let gap = cell(true, gap, own.clearance.is_some(), cx);
            let name = div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(base.name())
                .child(self.style_chip(row, own.style.is_some(), cx))
                .child(self.narrow_chip(row, own.narrow_ends.is_some(), cx));
            rows = rows.child(table_row(("rules-class", row), name, track, gap));
        }
        for (own, class) in self.drawing.net_classes.iter().enumerate() {
            let row = BaseClass::ALL.len() + own;
            let (width, gap) = class_values(&self.drawing, board, &class.name);
            let edit =
                |field: ClassField, id: &'static str, shown: String, cx: &mut Context<Self>| {
                    let target = EditTarget::RuleClass { row, field };
                    let value = self.edit_box(id, target, shown, cx, move |this, cx| {
                        this.start_rule_edit(target, cx)
                    });
                    let set = match field {
                        ClassField::Track => class.track_width.is_some(),
                        ClassField::Gap => class.clearance.is_some(),
                        ClassField::Name => false,
                    };
                    if set {
                        value.font_weight(FontWeight::BOLD)
                    } else {
                        value
                    }
                };
            let name = div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(edit(ClassField::Name, "name", class.name.clone(), cx))
                .child(icon_button(
                    "remove",
                    Icon::Trash,
                    false,
                    "Remove this class",
                    cx,
                    move |this, _cx| this.remove_net_class(own),
                ));
            let track = edit(ClassField::Track, "track", number(width), cx);
            let gap = edit(ClassField::Gap, "gap", number(gap), cx);
            let based = chooser(
                cx,
                "base",
                BaseClass::ALL
                    .into_iter()
                    .map(|base| Choice::text(base.abbreviation(), base).tip(base.name()))
                    .collect(),
                class.base,
                move |this, base, _cx| this.set_class_base(own, base),
            );
            rows = rows.child(
                div()
                    .id(("rules-own-class", own))
                    .flex()
                    .flex_col()
                    .gap(GRID_GAP)
                    .child(table_row(("rules-own-row", own), name, track, gap))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(FAB_GAP)
                            .child(quiet("based on".into()))
                            .child(based)
                            .child(self.style_chip(row, class.style.is_some(), cx))
                            .child(self.narrow_chip(row, class.narrow_ends.is_some(), cx)),
                    ),
            );
        }
        rows
    }
}
