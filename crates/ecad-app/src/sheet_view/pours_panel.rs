//! The Pours card in the board's details: each copper pour with its net,
//! layer (with its colour), priority, gap, spoke width and whether it keeps
//! islands, each shown by an icon, and how it filled (or that it's being
//! refilled). The + adds a pour over the
//! whole board on the active layer; the bin takes one away. The changes are
//! in `pours_edit`.

use super::cards::{card, fold_heading, icon_button, small_icon, summary};
use super::help::help_tip;
use super::net_edit::number;
use super::pours::PourShade;
use super::rules_panel::quiet;
use super::segmented::{action_button, choice_icon, chooser, layer_choices, Choice};
use super::*;
use crate::render::layer_color;
use ecad_core::pour::kind_priority;
use ecad_core::{Board, Zone};

impl SheetView {
    /// The Pours card, for `board`.
    pub(crate) fn pours_card(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let count = board.zones.len();
        let headline = match (count, self.pours_updating()) {
            (0, _) => "None".to_string(),
            (n, true) => format!("{n} · updating…"),
            (n, false) => n.to_string(),
        };
        let add = icon_button(
            "pours-add",
            Icon::Plus,
            false,
            "Add a pour over the whole board on the active layer",
            cx,
            |this, cx| this.add_pour(cx),
        )
        .into_any_element();
        let mut card = card().child(fold_heading(
            "pours-heading",
            self.pours_open,
            "Pours",
            Some(summary(headline)),
            Some(add),
            cx,
            |this| this.pours_open = !this.pours_open,
        ));
        if !self.pours_open {
            return card;
        }
        if count == 0 {
            return card.child(quiet(
                "No pours yet. + fills the board on the active layer.".into(),
            ));
        }
        let shade = chooser(
            cx,
            "pours-shade",
            PourShade::ALL
                .into_iter()
                .map(|shade| Choice::shown(choice_icon(shade.icon()), shade).tip(shade.tip()))
                .collect(),
            self.pour_shade,
            |this, shade, cx| {
                this.pour_shade = shade;
                cx.notify();
            },
        );
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child("Show"),
                )
                .child(shade),
        );
        for zone in &board.zones {
            card = card.child(self.pour_rows(board, zone, cx));
        }
        card
    }

    /// The picked pour's settings, with a button to shape it by its own
    /// outline or fill the whole board again.
    pub(crate) fn picked_pour_details(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let id = self.picked_pour?;
        let zone = board.zones.iter().find(|z| z.id == id)?;
        let shape = if zone.outline.len() >= 3 {
            action_button(
                cx,
                "pour-whole",
                "Fill the whole board",
                false,
                move |this, cx| this.set_pour_outline(id, true, cx),
            )
        } else {
            action_button(cx, "pour-shape", "Shape it", false, move |this, cx| {
                this.set_pour_outline(id, false, cx)
            })
        };
        Some(
            card()
                .child(div().font_weight(FontWeight::BOLD).child("Pour"))
                .child(self.pour_rows(board, zone, cx))
                .child(shape)
                .child(self.stitch_section(id, cx)),
        )
    }

    /// One pour's settings and how it filled: the net and bin, the layer,
    /// the numbers each behind its icon, and islands with the fill's area.
    fn pour_rows(&self, board: &Board, zone: &Zone, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = zone.id;
        let field = |icon: Icon, tip: &'static str, field: PourField, cx: &mut Context<Self>| {
            let target = EditTarget::Pour { zone: id, field };
            div()
                .flex()
                .items_center()
                .gap(px(3.0))
                .child(field_icon(field.id(), icon, tip))
                .child(self.edit_box(
                    field.id(),
                    target,
                    self.pour_value_text(zone, field),
                    cx,
                    move |this, cx| this.start_pour_edit(target, cx),
                ))
        };
        let layer_count = board.layer_count;
        let from_below = self.board_from_below;
        let layers = chooser(
            cx,
            "pour-layer",
            layer_choices(&board.layers())
                .into_iter()
                .zip(board.layers())
                .map(|(choice, layer)| {
                    let dot = div()
                        .flex_none()
                        .w(px(8.0))
                        .h(px(8.0))
                        .rounded(px(4.0))
                        .bg(layer_color(layer, from_below, layer_count))
                        .border_1()
                        .border_color(rgba(palette::BLACK_ALPHA_25));
                    Choice::shown(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(dot)
                            .child(choice.into_content()),
                        layer,
                    )
                })
                .collect(),
            zone.layer,
            move |this, layer, cx| this.set_pour_layer(id, layer, cx),
        );
        let islands = chooser(
            cx,
            "pour-islands",
            vec![
                Choice::shown(choice_icon(Icon::IslandsRemove), false)
                    .tip("Remove islands: take out fill that reaches none of its net"),
                Choice::shown(choice_icon(Icon::IslandsKeep), true)
                    .tip("Keep islands: keep every piece of fill"),
            ],
            zone.keep_islands,
            move |this, keep, cx| this.set_pour_islands(id, keep, cx),
        );
        let remove = icon_button(
            "pour-remove",
            Icon::Trash,
            false,
            "Take this pour away",
            cx,
            move |this, cx| this.remove_pour(id, cx),
        );
        let first = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(field_icon(
                "pour-net-icon",
                Icon::NetLabel,
                "Net: the net this pour joins",
            ))
            .child(div().flex_1().min_w(px(0.0)).flex().child(self.edit_box(
                PourField::Net.id(),
                EditTarget::Pour {
                    zone: id,
                    field: PourField::Net,
                },
                self.pour_value_text(zone, PourField::Net),
                cx,
                move |this, cx| {
                    this.start_pour_edit(
                        EditTarget::Pour {
                            zone: id,
                            field: PourField::Net,
                        },
                        cx,
                    )
                },
            )))
            .child(remove);
        let numbers = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .child(field(
                Icon::PourPriority,
                "Priority: where pours overlap, the higher fills first (auto goes by the net's kind)",
                PourField::Priority,
                cx,
            ))
            .child(field(
                Icon::PourGap,
                "Gap: room kept to other copper, in mm (rules: the net's class)",
                PourField::Gap,
                cx,
            ))
            .child(field(
                Icon::PourSpokes,
                "Spokes: width of the thermal spokes to its pads, in mm",
                PourField::Spoke,
                cx,
            ));
        let last = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(islands)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child(self.pour_status(zone)),
            );
        div()
            .id(("pour", self.pour_index(board, id)))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .pt(px(8.0))
            .border_t_1()
            .border_color(rgb(palette::BORDER_CARD))
            .child(first)
            .child(layers)
            .child(numbers)
            .child(last)
    }

    /// Where pour `id` is in the board's list.
    fn pour_index(&self, board: &Board, id: Uuid) -> usize {
        board.zones.iter().position(|z| z.id == id).unwrap_or(0)
    }

    /// How pour `zone` filled, in a line.
    fn pour_status(&self, zone: &Zone) -> String {
        let shape = if zone.outline.len() >= 3 {
            "Own outline"
        } else {
            "Whole board"
        };
        if self.pours_updating() {
            return format!("{shape} · updating…");
        }
        match self.pour_fill(zone.id) {
            Some(fill) if fill.shapes.is_empty() => format!("{shape} · nothing to fill"),
            Some(fill) => {
                let islands = match fill.islands {
                    0 => String::new(),
                    1 => " · 1 island removed".into(),
                    n => format!(" · {n} islands removed"),
                };
                format!("{shape} · {:.1} cm²{islands}", fill.area / 100.0)
            }
            None => shape.to_string(),
        }
    }

    /// What a pour's box shows: its value, or empty when it follows the
    /// rules (the box's label says what that is).
    pub(super) fn pour_value_text(&self, zone: &Zone, field: PourField) -> String {
        match field {
            PourField::Net => zone.net.clone(),
            PourField::Priority => zone
                .priority
                .map(|p| p.to_string())
                .unwrap_or_else(|| format!("auto {}", self.pour_kind_priority(zone))),
            PourField::Gap => zone.gap.map(number).unwrap_or_else(|| "rules".into()),
            PourField::Spoke => number(zone.spoke.unwrap_or(ecad_core::pour::SPOKE)),
        }
    }

    /// The priority pour `zone` takes from its net's kind.
    fn pour_kind_priority(&self, zone: &Zone) -> i32 {
        let derived = self.derived();
        let base = derived
            .netlist
            .nets
            .iter()
            .find(|net| net.name == zone.net)
            .map(|net| {
                ecad_core::rules::class_of(
                    &self.drawing,
                    &net.name,
                    ecad_core::rules::guessed_base(&self.drawing, net),
                )
                .1
            })
            .unwrap_or_default();
        kind_priority(base)
    }
}

/// A quiet icon standing for a field's label, naming it in a tooltip.
fn field_icon(id: &'static str, icon: Icon, tip: &'static str) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("{id}-icon")))
        .flex_none()
        .child(small_icon(icon, 16.0, rgb(palette::INK_SOFT)))
        .tooltip(help_tip(tip, ""))
        .aria_label(tip)
}
