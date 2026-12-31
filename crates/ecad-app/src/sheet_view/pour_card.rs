//! The picked pour's card in the Pours activity: its net, layer, priority,
//! gap, spoke width, least neck, islands and stitching spacing, a row each, then any
//! stitching vias suggested ([`super::pour_stitch`]), and at the foot how it
//! filled.

use super::cards::{card, fold_heading, option_row, summary};
use super::help::help_tip;
use super::net_edit::number;
use super::rules_panel::quiet;
use super::segmented::{choice_icon, chooser, layer_choices, stepped, Choice};
use super::*;
use ecad_core::pour::kind_priority;
use ecad_core::{Board, Zone};

/// The room for a number.
const NUMBER_W: f32 = 70.0;

/// The most layers there's room for side by side after a row's name.
const MOST_LAYERS: usize = 4;

impl SheetView {
    /// The picked pour's card, if one is picked.
    pub(super) fn picked_pour_card(&self, board: &Board, cx: &mut Context<Self>) -> Option<Div> {
        let zone = self.picked_zone(board)?;
        let id = zone.id;
        let open = self.open.pour;
        let status = self.pour_status(zone);
        let card = card().gap(px(6.0)).child(fold_heading(
            "pour-settings",
            open,
            format!("{} on {}", zone.net, zone.layer.title()),
            Some(summary(status.clone())),
            None,
            cx,
            |this| this.open.pour = !this.open.pour,
        ));
        if !open {
            return Some(card);
        }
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
        // Empty, it goes by the net's kind.
        let by_kind = zone
            .priority
            .is_none()
            .then(|| quiet("by the net's kind".into()));
        let net = div()
            .flex_1()
            .min_w(px(0.0))
            .child(self.pour_box(zone, PourField::Net, cx));
        Some(
            card.child(option_row("Net", net))
                .child(option_row("Layer", self.pour_layers(board, zone, cx)))
                .child(
                    option_row("Priority", self.pour_number(zone, PourField::Priority, cx))
                        .children(by_kind),
                )
                .child(
                    option_row("Gap", self.pour_number(zone, PourField::Gap, cx))
                        .child(quiet("mm".into())),
                )
                .child(
                    option_row("Spokes", self.pour_number(zone, PourField::Spoke, cx))
                        .child(quiet("mm".into())),
                )
                .child(
                    option_row("Min neck", self.pour_number(zone, PourField::Neck, cx))
                        .child(quiet("mm".into())),
                )
                .child(option_row("Islands", islands))
                .child(self.stitch_row(cx))
                .children(self.stitch_suggested(id, cx))
                .child(quiet(status)),
        )
    }

    /// The layer pour `zone` is on: side by side, or a stepper with more
    /// than there's room for.
    fn pour_layers(&self, board: &Board, zone: &Zone, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = zone.id;
        let layers = board.layers();
        let set = move |this: &mut Self, layer, cx: &mut Context<Self>| {
            this.set_pour_layer(id, layer, cx);
        };
        if layers.len() <= MOST_LAYERS {
            return chooser(cx, "pour-layer", layer_choices(&layers), zone.layer, set);
        }
        let choices = layers
            .iter()
            .map(|&layer| Choice::text(layer.title(), layer))
            .collect();
        stepped(cx, "pour-layer", choices, zone.layer, set)
    }

    /// The box pour `zone`'s `field` is typed in.
    fn pour_box(&self, zone: &Zone, field: PourField, cx: &mut Context<Self>) -> Stateful<Div> {
        let target = EditTarget::Pour {
            zone: zone.id,
            field,
        };
        let (name, help) = field.help();
        self.edit_box(
            field.id(),
            target,
            self.pour_value_text(zone, field),
            cx,
            move |this, cx| this.start_pour_edit(target, cx),
        )
        .tooltip(help_tip(name, help))
    }

    /// [`Self::pour_box`], as wide as a number needs.
    fn pour_number(&self, zone: &Zone, field: PourField, cx: &mut Context<Self>) -> Stateful<Div> {
        self.pour_box(zone, field, cx).flex_none().w(px(NUMBER_W))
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
            PourField::Neck => zone.neck.map(number).unwrap_or_else(|| "fab's".into()),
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
