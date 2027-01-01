//! The Layers activity's View card: how the board's layers are drawn, a row
//! each. How the layers not worked on look, whether copper hides what's
//! under it, whether colours turn over with the board, and the colour theme.
//! Each is shown as a little of it, in the board's own colours. None of it
//! changes the board.

use super::cards::{card, fold_heading, option_row, summary};
use super::segmented::{choice_icon, chooser, Choice};
use super::*;
use crate::render::CopperLook;
use ecad_core::{BoardLayer, CopperLayer, LayerMode};

/// A picture's size, as a choice's icon, and the side of a square in it.
const PICTURE: f32 = 20.0;
const SQUARE: f32 = 13.0;

/// The far square of a [`pair`].
enum Far {
    Filled(Rgba),
    /// Only a dashed outline: not drawn.
    Gone,
}

/// Two layers, one over the other: `near` in full over `far`.
fn pair(near: Rgba, far: Far) -> Div {
    let square = || {
        div()
            .absolute()
            .w(px(SQUARE))
            .h(px(SQUARE))
            .rounded(px(3.0))
    };
    let behind = match far {
        Far::Filled(color) => square().bg(color),
        Far::Gone => square()
            .border_1()
            .border_dashed()
            .border_color(rgb(palette::EYE_OFF)),
    };
    div()
        .relative()
        .w(px(PICTURE))
        .h(px(PICTURE))
        .child(behind.top(px(1.0)).left(px(1.0)))
        .child(square().bg(near).bottom(px(1.0)).right(px(1.0)))
}

impl SheetView {
    /// The View card; `None` with no PCB.
    pub(crate) fn view_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.board_ref()?;
        let open = self.open.view;
        let card = card().gap(px(6.0)).child(fold_heading(
            "layers-view",
            open,
            "View",
            Some(summary(self.looks.copper().theme.name())),
            None,
            cx,
            |this| this.open.view = !this.open.view,
        ));
        if !open {
            return Some(card);
        }
        Some(
            card.child(self.others_row(cx))
                .child(self.opaque_row(cx))
                .child(self.flipped_row(cx))
                .child(self.theme_row(cx)),
        )
    }

    /// How the layers not worked on look, each choice shown as the layer
    /// worked on over another.
    fn others_row(&self, cx: &mut Context<Self>) -> Div {
        let look = self.copper_look();
        let near = self.swatch(self.active_layer());
        let top = BoardLayer::Copper(CopperLayer::Top);
        let other = if self.active_layer() == top {
            BoardLayer::Copper(CopperLayer::Bottom)
        } else {
            top
        };
        let far = self.swatch(other);
        let dimmed = Rgba {
            a: ecad_core::layer_view::DIMMED,
            ..far
        };
        let grey = look.theme.colours().quiet(far);
        let shown = |far, mode, tip| Choice::shown(pair(near, far), mode).tip(tip);
        let choices = vec![
            shown(
                Far::Filled(far),
                LayerMode::Show,
                "Show: the layers you're not working on, as they are",
            ),
            shown(
                Far::Filled(dimmed),
                LayerMode::Dim,
                "Dim: the other layers faded",
            ),
            shown(
                Far::Filled(grey),
                LayerMode::Grey,
                "Grey: the other layers in grey, only the one you're working on in colour",
            ),
            shown(
                Far::Gone,
                LayerMode::Hide,
                "Hide: only the layer you're working on",
            ),
        ];
        let pick = chooser(
            cx,
            "layer-mode",
            choices,
            self.pcb.layers().mode,
            |this, mode, _| {
                this.pcb.show_others(mode);
            },
        );
        option_row("Others", pick)
    }

    /// Whether copper lets the layers under it show.
    fn opaque_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::shown(choice_icon(Icon::ShadeSeeThrough), false)
                .tip("See-through: copper lets the layers under it show"),
            Choice::shown(choice_icon(Icon::ShadeSolid), true)
                .tip("Opaque: the nearest copper hides what's under it, as on a real board"),
        ];
        let opaque = self.looks.copper().opaque;
        let pick = chooser(cx, "layer-opaque", choices, opaque, |this, on, cx| {
            if on != this.looks.copper().opaque {
                this.toggle_opaque_layers(cx);
            }
        });
        option_row("Copper", pick)
    }

    /// Whether the colours turn over with the board, each choice shown as
    /// the board seen from below: the bottom copper over the top.
    fn flipped_row(&self, cx: &mut Context<Self>) -> Div {
        let below = |flipped| {
            let look = CopperLook {
                flipped,
                ..CopperLook::in_theme(self.looks.copper().theme)
            };
            let near = look.layer_color(CopperLayer::Bottom, 2);
            pair(near, Far::Filled(look.layer_color(CopperLayer::Top, 2)))
        };
        let choices = vec![
            Choice::shown(below(false), false)
                .tip("Keep: seen from below, each layer has the colour it has from above"),
            Choice::shown(below(true), true).tip(
                "Turn over: seen from below, the bottom copper takes the top's colour, so the face you're looking at is always the same",
            ),
        ];
        let turn = self.looks.copper().turn_colours;
        let pick = chooser(cx, "layer-turn-colours", choices, turn, |this, on, cx| {
            if on != this.looks.copper().turn_colours {
                this.toggle_keep_colours(cx);
            }
        });
        option_row("From below", pick)
    }
}
