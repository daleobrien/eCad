//! The Pours activity's cards. View: how strongly pours are filled on
//! screen. Actions: adding a pour over the whole board or drawing one, and,
//! for the picked pour, shaping it, stitching it and taking it away. Pours:
//! each pour on a line, with its colour, net, layer and the area it fills;
//! a click picks it, as a click on its copper does. Then the picked pour's
//! own card ([`super::pour_card`]). The changes are in `pours_edit`.

use super::cards::{card, fold_heading, option_row, summary};
use super::help::help_tip;
use super::pours::PourShade;
use super::route_actions::{action_icon, Look};
use super::rules_panel::quiet;
use super::segmented::{choice_icon, chooser, Choice};
use super::*;
use ecad_core::{Board, BoardLayer, Zone};

/// How high a row is, as the Layers card's.
const ROW_H: f32 = 22.0;

/// What the buttons for the picked pour say with none picked.
const PICK_FIRST: &str = "Pick a pour first, in the list or on the board.";

impl SheetView {
    /// The Pours activity's cards, for `board`. With no pours there's
    /// nothing to view.
    pub(crate) fn pours_cards(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let any = !board.zones.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .children(any.then(|| self.pours_view_card(cx)))
            .child(self.pour_actions_card(board, cx))
            .child(self.pours_list_card(board, cx))
            .children(self.picked_pour_card(board, cx))
    }

    /// The picked pour, while it's still on `board`.
    pub(super) fn picked_zone<'a>(&self, board: &'a Board) -> Option<&'a Zone> {
        let id = self.pcb.picked_pour()?;
        board.zones.iter().find(|z| z.id == id)
    }

    /// The View card: how strongly pours are filled on screen.
    fn pours_view_card(&self, cx: &mut Context<Self>) -> Div {
        let open = self.open.pours_view;
        let card = card().gap(px(6.0)).child(fold_heading(
            "pours-view",
            open,
            "View",
            Some(summary(self.looks.pours().name())),
            None,
            cx,
            |this| this.open.pours_view = !this.open.pours_view,
        ));
        if !open {
            return card;
        }
        let shade = chooser(
            cx,
            "pours-shade",
            PourShade::ALL
                .into_iter()
                .map(|shade| Choice::shown(choice_icon(shade.icon()), shade).tip(shade.tip()))
                .collect(),
            self.looks.pours(),
            |this, shade, cx| {
                this.looks.shade_pours(shade);
                cx.notify();
            },
        );
        card.child(option_row("Show", shade))
    }

    /// The Actions card: adding pours, and what's done to the picked one,
    /// faint with none picked and not there with no pours.
    fn pour_actions_card(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let drawing = matches!(self.hand.tool(), Tool::Outline { keepout: false, .. });
        let add = action_icon(
            "pour-add",
            Icon::Plus,
            Look::Plain,
            (
                "Add a pour".to_string(),
                "Fills the whole board on the layer you're working on.",
            ),
            cx,
            |this, cx| this.add_pour(cx),
        );
        let draw = action_icon(
            "pour-draw",
            Icon::Pour,
            if drawing { Look::Lit } else { Look::Plain },
            (
                "Draw a pour".to_string(),
                "Click its corners on the board; click the first to close it.",
            ),
            cx,
            |this, cx| {
                this.commit_edit(cx);
                this.toggle_pour_tool(cx);
            },
        );
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(3.0))
            .child(add)
            .child(draw)
            .children(
                (!board.zones.is_empty())
                    .then(|| self.picked_pour_actions(self.picked_zone(board), cx))
                    .into_iter()
                    .flatten(),
            );
        card()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Actions"),
            )
            .child(row)
    }

    /// What can be done to the picked pour, `zone`: shape it (or fill the
    /// whole board again), stitch it, take it away.
    fn picked_pour_actions(&self, zone: Option<&Zone>, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let id = zone.map(|z| z.id);
        let shaped = zone.is_some_and(|z| z.outline.len() >= 3);
        let look = || match id {
            Some(_) => Look::Plain,
            None => Look::Off,
        };
        // Vias are worked out from the fills, so they wait for them.
        let updating = self.pours_updating();
        let help = |help| if id.is_some() { help } else { PICK_FIRST };
        let (icon, title, what) = if shaped {
            (
                Icon::PourWhole,
                "Fill the whole board",
                "Drops the pour's own outline.",
            )
        } else {
            (
                Icon::PourShape,
                "Shape it",
                "Gives the pour an outline of its own, with corners to drag on the board.",
            )
        };
        let shape = action_icon(
            "pour-shape",
            icon,
            look(),
            (title.to_string(), help(what)),
            cx,
            move |this, cx| {
                if let Some(id) = id {
                    this.set_pour_outline(id, shaped, cx);
                }
            },
        );
        let stitch = action_icon(
            "pour-stitch",
            Icon::PourStitch,
            if updating { Look::Off } else { look() },
            (
                "Suggest stitching vias".to_string(),
                if updating {
                    "Wait for the pours to finish updating."
                } else {
                    help(
                        "Shows where vias would join it to its net's pours on other layers. \
                         Nothing is added until you say so.",
                    )
                },
            ),
            cx,
            move |this, cx| {
                if let Some(id) = id {
                    this.suggest_stitching(id, cx);
                }
            },
        );
        let remove = action_icon(
            "pour-remove",
            Icon::Trash,
            look(),
            ("Delete".to_string(), help("Takes the picked pour away.")),
            cx,
            move |this, cx| {
                if let Some(id) = id {
                    this.remove_pour(id, cx);
                }
            },
        );
        [
            shape.into_any_element(),
            stitch.into_any_element(),
            remove.into_any_element(),
        ]
    }

    /// The Pours card: each pour on a line.
    fn pours_list_card(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let headline = match (board.zones.len(), self.pours_updating()) {
            (0, _) => "None".to_string(),
            (n, true) => format!("{n} · updating…"),
            (n, false) => n.to_string(),
        };
        let card = card().child(fold_heading(
            "pours-heading",
            self.open.pours,
            "Pours",
            Some(summary(headline)),
            None,
            cx,
            |this| this.open.pours = !this.open.pours,
        ));
        if !self.open.pours {
            return card;
        }
        if board.zones.is_empty() {
            return card.child(quiet("No pours yet.".into()));
        }
        let rows = board
            .zones
            .iter()
            .enumerate()
            .map(|(index, zone)| self.pour_row(index, zone, cx));
        card.child(div().flex().flex_col().children(rows))
    }

    /// Pour `zone` on a line, pale blue when it's the picked one.
    fn pour_row(&self, index: usize, zone: &Zone, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = zone.id;
        let layer = zone.layer.title();
        let area = match self.pour_fill(id) {
            _ if self.pours_updating() => "updating…".to_string(),
            Some(fill) if fill.shapes.is_empty() => "empty".to_string(),
            Some(fill) => format!("{:.1} cm²", fill.area / 100.0),
            None => String::new(),
        };
        let row = div()
            .id(("pour", index))
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(ROW_H))
            .px(px(6.0))
            .rounded(px(4.0))
            .text_xs()
            .cursor_pointer()
            .child(
                div()
                    .flex_none()
                    .w(px(12.0))
                    .h(px(12.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(rgba(palette::BLACK_ALPHA_15))
                    .bg(self.swatch(BoardLayer::Copper(zone.layer))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .gap(px(4.0))
                    .child(div().min_w(px(0.0)).truncate().child(zone.net.clone()))
                    .child(quiet(layer.clone()).flex_none()),
            )
            .child(quiet(area).flex_none())
            .tooltip(help_tip(
                format!("{} on {layer}", zone.net),
                "Click to pick it: its outline shows on the board and its settings below.",
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    this.commit_edit(cx);
                    this.pcb.deselect();
                    this.pcb.deselect_outline();
                    this.pick_pour(id);
                    cx.notify();
                }),
            );
        if self.pcb.picked_pour() == Some(id) {
            row.bg(rgb(palette::ACTIVE_BG_ALT))
        } else {
            row.hover(|style| style.bg(rgb(palette::HOVER_BG)))
        }
    }
}
