//! The details panel when nothing is selected: the sheet itself — its page,
//! size, its colour theme (`theme_menu`), how crossing wires are drawn, whether nets are coloured (by class
//! or by rail, with a key), and its title block, each title field editable
//! in place.

use super::panels::field_label;
use super::segmented::{chooser, Choice};
use super::*;
use ecad_core::net_tints::{net_tints, NetColours, NetTint};
use ecad_core::SheetSize;

impl SheetView {
    /// The rows describing the sheet, for the details panel.
    pub(crate) fn sheet_details(&self, cx: &mut Context<Self>) -> Div {
        let page_count = self.drawing.pages.len().max(1);
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(div().text_sm().child(format!(
                "Page {} of {}, {}",
                self.page_index + 1,
                page_count,
                SheetSize::name_of(self.drawing.sheet_size)
            )))
            .child(self.sheet_theme_row(cx))
            .child(self.crossings_row(cx))
            .child(self.net_colours_row(cx))
            .children(self.net_colours_key())
            .child(
                div()
                    .mt(px(4.0))
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child("Title Block"),
            );

        let block = self.drawing.title_block.clone().unwrap_or_default();
        for field in TitleField::ALL {
            let editing = match &self.editing {
                Some(EditState {
                    target: EditTarget::TitleField(f),
                    buffer,
                }) if *f == field => Some(buffer.clone()),
                _ => None,
            };
            let bg = if editing.is_some() {
                rgb(palette::EDITING_BG)
            } else {
                rgb(palette::WHITE)
            };
            let spot = FieldSpot::default();
            let shown = edit_text(
                editing.as_ref(),
                field.value(&block).to_string(),
                self.caret_on,
                &spot,
            );
            self.tab_stop(EditTarget::TitleField(field), move |this, cx| {
                this.start_title_edit(field, cx)
            });
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(field_label(field.label()))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .px(px(4.0))
                            .py(px(2.0))
                            .border_1()
                            .border_color(rgb(palette::BORDER))
                            .rounded(px(FIELD_RADIUS))
                            .bg(bg)
                            .relative()
                            .text_size(px(FIELD_FONT))
                            .child(shown)
                            .child(spot.tracker()),
                    )
                    .on_mouse_move({
                        let spot = spot.clone();
                        cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                            this.drag_field(EditTarget::TitleField(field), &spot, ev, window, cx)
                        })
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.click_field(
                                EditTarget::TitleField(field),
                                &spot,
                                ev,
                                window,
                                cx,
                                |this, cx| this.start_title_edit(field, cx),
                            )
                        }),
                    ),
            );
        }
        content
    }

    /// How wires that cross without joining are drawn: plainly, or with one
    /// hopping over the other.
    fn crossings_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = vec![
            Choice::text("Plain", false).tip("Crossing wires drawn straight across"),
            Choice::text("Hop over", true)
                .tip("Where wires cross without joining, the level one hops over"),
        ];
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(field_label("Crossings"))
            .child(chooser(
                cx,
                "crossings",
                choices,
                self.drawing.hop_overs,
                |this, on, _cx| this.set_hop_overs(on),
            ))
    }

    /// Whether nets are drawn in colours, by class or by rail.
    fn net_colours_row(&self, cx: &mut Context<Self>) -> Div {
        let choices = NetColours::ALL
            .into_iter()
            .map(|mode| {
                Choice::text(mode.name(), mode).tip(match mode {
                    NetColours::Off => "Every net in ink",
                    NetColours::ByClass => "Power, ground, clock and high-speed nets in colours",
                    NetColours::ByRail => "Each power rail a colour of its own",
                })
            })
            .collect();
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(field_label("Net colours"))
            .child(chooser(
                cx,
                "net-colours",
                choices,
                self.drawing.net_colours,
                |this, mode, _cx| this.set_net_colours(mode),
            ))
    }

    /// What the colours mean, while nets are coloured: each class's colour,
    /// or each rail's.
    fn net_colours_key(&self) -> Option<Div> {
        use crate::settings::canvas::{NET_CLOCK, NET_FAST, NET_GROUND, NET_POWER, RAILS};
        let entries: Vec<(String, Rgba)> = match self.drawing.net_colours {
            NetColours::Off => return None,
            NetColours::ByClass => vec![
                ("Power".into(), NET_POWER),
                ("Ground".into(), NET_GROUND),
                ("Clock".into(), NET_CLOCK),
                ("High-speed".into(), NET_FAST),
            ],
            NetColours::ByRail => {
                let derived = self.derived();
                let netlist = &derived.netlist;
                let tints = net_tints(&self.drawing, netlist, NetColours::ByRail);
                let mut rails: Vec<(usize, String)> = netlist
                    .nets
                    .iter()
                    .filter_map(|net| {
                        let first = net.wires.iter().chain(&net.labels).next()?;
                        tints.iter().find_map(|(item, tint)| match tint {
                            NetTint::Rail(n) if item == first => Some((*n, net.name.clone())),
                            _ => None,
                        })
                    })
                    .collect();
                rails.sort();
                rails.dedup();
                rails
                    .into_iter()
                    .map(|(n, name)| (name, RAILS[n % RAILS.len()]))
                    .collect()
            }
        };
        let colours = self.sheet_theme.colours();
        let mut key = div().flex().flex_wrap().gap(px(8.0)).text_xs();
        for (name, colour) in entries {
            key = key.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .child(div().w(px(10.0)).h(px(3.0)).bg(colours.readable(colour)))
                    .child(name),
            );
        }
        Some(key)
    }

    fn set_net_colours(&mut self, mode: NetColours) {
        if self.drawing.net_colours != mode {
            self.push_undo();
            Arc::make_mut(&mut self.drawing).net_colours = mode;
        }
    }

    /// Draw crossings that don't join hopping over, or not (one undo).
    fn set_hop_overs(&mut self, on: bool) {
        if self.drawing.hop_overs != on {
            self.push_undo();
            Arc::make_mut(&mut self.drawing).hop_overs = on;
        }
    }
}
