//! Tools ▸ Tidy Sheet…: a card in the inspector saying what tidying this
//! sheet would change (straighter wires, supply symbols the right way up,
//! parts on the grid, labels clear of wires), each to switch on or off, with the changes shown on
//! the sheet as ghosts before anything moves. **Apply** makes them as one
//! undo; **Cancel** leaves the sheet as it was. See
//! [`ecad_core::tidy_sheet`].

use super::cards::card;
use super::segmented::{action_button, toggles, Choice};
use super::*;
use crate::render::{Drawn, Ghost};
use ecad_core::tidy_sheet::{apply, plan, Plan, Which};

/// The tidyings, to switch.
#[derive(Copy, Clone)]
enum Tidying {
    Wires,
    Supplies,
    Grid,
    Labels,
}

impl SheetView {
    /// Open Tidy Sheet's card, everything switched on.
    pub(crate) fn start_tidy(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.annotating = None;
        self.replacing = None;
        self.pin_table = None;
        self.tidying = Some(Which::default());
        self.show_right = true;
        self.right_tab = RightTab::Details;
        cx.notify();
    }

    /// What tidying this sheet would change.
    fn tidy_plan(&self) -> Plan {
        self.drawing
            .pages
            .get(self.page_index)
            .map(plan)
            .unwrap_or_default()
    }

    /// Make the tidyings switched on, as one undo, and close the card.
    fn apply_tidy(&mut self, cx: &mut Context<Self>) {
        let Some(which) = self.tidying.take() else {
            return;
        };
        let tidy = self.tidy_plan();
        let (width, color) = (self.ink_width, self.ink_color);
        self.push_undo();
        let changed = self
            .page_mut()
            .is_some_and(|page| apply(page, &tidy, which, width, color));
        if !changed {
            self.undo.pop();
        }
        cx.notify();
    }

    /// The Tidy Sheet card, while it's open.
    pub(crate) fn tidy_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let which = self.tidying?;
        let tidy = self.tidy_plan();
        let count = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {many}"),
        };
        let switches = toggles(
            cx,
            "tidy-which",
            vec![
                (
                    Choice::text("Wires", Tidying::Wires)
                        .tip("Lay again, with fewer corners, wires joined only at their ends"),
                    which.wires,
                ),
                (
                    Choice::text("Symbols", Tidying::Supplies)
                        .tip("Ground symbols point down, power symbols up"),
                    which.supplies,
                ),
                (
                    Choice::text("Grid", Tidying::Grid)
                        .tip("Move parts whose pins are off the grid onto it"),
                    which.grid,
                ),
                (
                    Choice::text("Labels", Tidying::Labels)
                        .tip("Move labels that run into wires or other drawing clear"),
                    which.labels,
                ),
            ],
            |this, tidying, cx| {
                if let Some(which) = this.tidying.as_mut() {
                    match tidying {
                        Tidying::Wires => which.wires = !which.wires,
                        Tidying::Supplies => which.supplies = !which.supplies,
                        Tidying::Grid => which.grid = !which.grid,
                        Tidying::Labels => which.labels = !which.labels,
                    }
                }
                cx.notify();
            },
        );
        let line = |on: bool, text: String| {
            div()
                .text_sm()
                .text_color(rgb(if on {
                    palette::INK
                } else {
                    palette::TEXT_SUBTLE
                }))
                .child(text)
        };
        let nothing = tidy == Plan::default();
        let mut body = div().flex().flex_col().gap(px(2.0));
        if nothing {
            body = body.child(line(true, "Nothing to tidy on this sheet.".into()));
        } else {
            body = body
                .child(line(
                    which.wires,
                    format!(
                        "Straighten {} ({} fewer)",
                        count(tidy.wires.len(), "wire", "wires"),
                        count(tidy.corners_saved, "corner", "corners"),
                    ),
                ))
                .child(line(
                    which.supplies,
                    format!(
                        "Turn {} the right way up",
                        count(tidy.supplies.len(), "supply symbol", "supply symbols")
                    ),
                ))
                .child(line(
                    which.grid,
                    format!(
                        "Move {} onto the grid",
                        count(tidy.grid.len(), "part", "parts")
                    ),
                ))
                .child(line(
                    which.labels,
                    format!(
                        "Move the labels of {} clear",
                        count(tidy.labels.len(), "part", "parts")
                    ),
                ));
        }
        let buttons = div()
            .flex()
            .gap(px(6.0))
            .mt(px(4.0))
            .child(action_button(
                cx,
                "tidy-apply",
                "Apply",
                true,
                |this, cx| this.apply_tidy(cx),
            ))
            .child(action_button(
                cx,
                "tidy-cancel",
                "Cancel",
                false,
                |this, cx| {
                    this.tidying = None;
                    cx.notify();
                },
            ));
        Some(
            card()
                .child(div().font_weight(FontWeight::BOLD).child("Tidy Sheet"))
                .child(switches)
                .child(body)
                .child(buttons),
        )
    }

    /// The tidyings switched on, as ghosts on the sheet: wires and symbols
    /// as they'd be, parts where they'd go.
    pub(crate) fn tidy_ghosts(&self) -> Option<Vec<Ghost>> {
        let which = self.tidying?;
        let page = self.drawing.pages.get(self.page_index)?;
        let tidy = plan(page);
        let part = |id: Uuid| page.parts.iter().find(|p| p.id == id);
        let mut ghosts = Vec::new();
        let mut in_place = |shown: Part| {
            ghosts.push(Ghost {
                bounds: shown.bounds(),
                drawn: Drawn::Part(Box::new(shown)),
                to: Pt::ORIGIN,
                in_place: true,
            })
        };
        if which.wires {
            for (id, way) in &tidy.wires {
                if let Some(mut shown) = part(*id).cloned() {
                    shown.items[0].points = way.clone();
                    in_place(shown);
                }
            }
        }
        if which.supplies {
            for (id, item, angle) in &tidy.supplies {
                if let Some(mut shown) = part(*id).cloned() {
                    if let Some(label) = shown.items.get_mut(*item) {
                        label.angle = *angle;
                    }
                    in_place(shown);
                }
            }
        }
        if which.labels && !tidy.labels.is_empty() {
            // The labels where they'd go, worked out on a copy.
            let mut moved = page.clone();
            for id in &tidy.labels {
                ecad_core::label_place::tidy(&mut moved, *id);
            }
            for id in &tidy.labels {
                if let Some(part) = moved.parts.iter().find(|p| p.id == *id) {
                    let mut shown = part.clone();
                    shown
                        .items
                        .retain(|item| item.field.is_some() && !item.is_hidden());
                    in_place(shown);
                }
            }
        }
        if which.grid {
            for (id, off) in &tidy.grid {
                if let Some(shown) = part(*id).cloned() {
                    ghosts.push(Ghost {
                        bounds: shown.bounds(),
                        drawn: Drawn::Part(Box::new(shown)),
                        to: *off,
                        in_place: false,
                    });
                }
            }
        }
        Some(ghosts)
    }
}
