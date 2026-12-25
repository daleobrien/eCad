//! The Tidy activity's card: what tidying this sheet would change
//! (straighter wires, supply symbols the right way up, parts on the grid,
//! labels clear of wires), kept up to date as the sheet is edited, each to
//! switch on or off. While the activity is open the changes show on the
//! sheet as ghosts. **Apply** makes them as one undo; **Annotate Parts…**
//! turns to the numbering preview. Edit ▸ Tidy Sheet… opens it. See
//! [`ecad_core::tidy_sheet`].

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Weak;

use super::cards::card;
use super::segmented::{action_button, action_button_at, toggles, Choice};
use super::*;
use crate::render::{Drawn, Ghost};
use ecad_core::annotate::{self, AnnotateMode};
use ecad_core::tidy_sheet::{apply, plan, Plan, Which};

/// The Tidy card's state.
#[derive(Default)]
pub(crate) struct Tidy {
    /// Which tidyings are on.
    which: Which,
    /// What was last found to do.
    found: RefCell<Option<Found>>,
}

/// What there is to do on a sheet, and what it was worked out from.
struct Found {
    drawing: Weak<Drawing>,
    page: usize,
    plan: Rc<Plan>,
    /// How many parts have no number yet, on every sheet.
    unnumbered: usize,
}

/// `plan` with only the tidyings `which` has on.
fn chosen(plan: &Plan, which: Which) -> Plan {
    let mut plan = plan.clone();
    if !which.wires {
        plan.wires.clear();
        plan.corners_saved = 0;
    }
    if !which.supplies {
        plan.supplies.clear();
    }
    if !which.grid {
        plan.grid.clear();
    }
    if !which.labels {
        plan.labels.clear();
    }
    plan
}

/// The tidyings, to switch.
#[derive(Copy, Clone)]
enum Tidying {
    Wires,
    Supplies,
    Grid,
    Labels,
}

impl SheetView {
    /// Open the Tidy activity on Tidy Sheet's card.
    pub(crate) fn start_tidy(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.annotating = None;
        self.open_activity(Activity::Tidy);
        cx.notify();
    }

    /// What tidying this sheet would change, and how many parts have no
    /// number. Worked out once per change, and not again until a drag ends.
    fn tidy_found(&self) -> (Rc<Plan>, usize) {
        let mut found = self.tidy.found.borrow_mut();
        if let Some(found) = found.as_ref().filter(|f| f.page == self.page_index) {
            let same = found
                .drawing
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
            if same || !matches!(self.drag, Drag::Idle) {
                return (found.plan.clone(), found.unnumbered);
            }
        }
        let page = self.drawing.pages.get(self.page_index);
        let plan = Rc::new(page.map(plan).unwrap_or_default());
        let unnumbered = annotate::plan(&self.drawing, AnnotateMode::FillGaps).len();
        *found = Some(Found {
            drawing: Arc::downgrade(&self.drawing),
            page: self.page_index,
            plan: plan.clone(),
            unnumbered,
        });
        (plan, unnumbered)
    }

    /// Make the tidyings switched on, as one undo.
    pub(super) fn apply_tidy(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        let which = self.tidy.which;
        let (tidy, _) = self.tidy_found();
        let (width, color) = (self.ink_width, self.ink_color);
        self.edit(|this| {
            this.page_mut()
                .is_some_and(|page| apply(page, &tidy, which, width, color))
        });
        cx.notify();
    }

    /// The Tidy Sheet card.
    pub(crate) fn tidy_card(&self, cx: &mut Context<Self>) -> Div {
        let which = self.tidy.which;
        let (tidy, unnumbered) = self.tidy_found();
        let count = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {many}"),
        };
        let switches = toggles(
            cx,
            "tidy-which",
            7.0,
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
                let which = &mut this.tidy.which;
                match tidying {
                    Tidying::Wires => which.wires = !which.wires,
                    Tidying::Supplies => which.supplies = !which.supplies,
                    Tidying::Grid => which.grid = !which.grid,
                    Tidying::Labels => which.labels = !which.labels,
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
        let mut body = div().flex().flex_col().gap(px(2.0));
        if *tidy == Plan::default() {
            body = body.child(line(true, "Nothing to tidy on this sheet.".into()));
        }
        if !tidy.wires.is_empty() {
            body = body.child(line(
                which.wires,
                format!(
                    "Straighten {} ({} fewer)",
                    count(tidy.wires.len(), "wire", "wires"),
                    count(tidy.corners_saved, "corner", "corners"),
                ),
            ));
        }
        if !tidy.supplies.is_empty() {
            body = body.child(line(
                which.supplies,
                format!(
                    "Turn {} the right way up",
                    count(tidy.supplies.len(), "supply symbol", "supply symbols")
                ),
            ));
        }
        if !tidy.grid.is_empty() {
            body = body.child(line(
                which.grid,
                format!(
                    "Move {} onto the grid",
                    count(tidy.grid.len(), "part", "parts")
                ),
            ));
        }
        if !tidy.labels.is_empty() {
            body = body.child(line(
                which.labels,
                format!(
                    "Move the labels of {} clear",
                    count(tidy.labels.len(), "part", "parts")
                ),
            ));
        }
        let to_do = chosen(&tidy, which) != Plan::default();
        let annotate = match unnumbered {
            0 => "Annotate Parts…".to_string(),
            n => format!("Annotate {}…", count(n, "part", "parts")),
        };
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .mt(px(4.0))
            .children(to_do.then(|| {
                action_button(cx, "tidy-apply", "Apply", true, |this, cx| {
                    this.apply_tidy(cx)
                })
            }))
            .child(action_button_at(
                cx,
                "tidy-annotate",
                0,
                annotate,
                false,
                |this, cx| this.start_annotate(cx),
            ));
        card()
            .child(div().font_weight(FontWeight::BOLD).child("Tidy Sheet"))
            .child(switches)
            .child(body)
            .child(buttons)
    }

    /// The tidyings switched on, as ghosts on the sheet: wires and symbols
    /// as they'd be, parts where they'd go. Only while the card is showing,
    /// and not during a drag.
    pub(crate) fn tidy_ghosts(&self) -> Option<Vec<Ghost>> {
        let showing = self.activity_open(Activity::Tidy)
            && self.annotating.is_none()
            && matches!(self.drag, Drag::Idle);
        if !showing {
            return None;
        }
        let which = self.tidy.which;
        let page = self.drawing.pages.get(self.page_index)?;
        let (tidy, _) = self.tidy_found();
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
