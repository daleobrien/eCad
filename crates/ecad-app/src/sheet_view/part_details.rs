//! One part's details in the inspector, as a stack of cards. The first has
//! its reference and value, each in a rounded box edited in place, and the
//! library part it's a copy of (read-only, with "2 of 5" when the drawing has
//! several). Then its footprint, and three cards that start folded, each with
//! a summary on its heading: **Placement** (where it is, typed, which way it
//! faces and buttons to turn or flip it), **Parameters** (manufacturer,
//! description, datasheet) and **Pins**. An eye at the right shows or hides
//! each label on the sheet, and the one on Pins the pin names.
//!
//! The boxes are only as wide as their text, up to the room there is; text
//! longer than that ends in … until it's being edited.

use super::caret::{edit_text, FieldSpot, FIELD_FONT};
use super::help::{help_tip, part_field_help};
use super::*;
use crate::render::paint_icon;
use crate::toolbar::format_width;
use ecad_core::follow::Follow;
use std::f64::consts::FRAC_PI_2;

const QUIET: u32 = palette::TEXT_QUIET;
/// The boxes' edge, and the cards'.
const BOX_EDGE: u32 = palette::BORDER_LIGHT;
const CARD_EDGE: u32 = palette::BORDER_CARD;
const ACCENT: u32 = palette::ACCENT;
const EYE_OFF: u32 = palette::EYE_OFF_LIGHT;
const EDITING_BG: u32 = palette::EDITING_BG;
const HOVER_BG: u32 = palette::HOVER_BG_LIGHT;
/// The eye's width, at the right of a card.
const EYE_W: f32 = 18.0;
/// The reference's size in its box.
const TITLE_FONT: f32 = 16.0;
/// From a box's left edge to its text: border and padding.
const BOX_INSET: f32 = 7.0;
/// The width of the labels before the Parameters boxes.
const PARAM_LABEL_W: f32 = 80.0;

/// Where a part is: where its library drawing's origin sits, or for a part
/// not from the library, the middle of its drawing.
pub(crate) fn part_location(part: &Part) -> Pt {
    part.link
        .as_ref()
        .map(|link| link.offset)
        .unwrap_or_else(|| part.bounds().center())
}

/// Which way a part from the library faces, in degrees anticlockwise
/// (0 to 360, to a tenth), and whether it's flipped.
fn facing(part: &Part) -> Option<(f64, bool)> {
    part.link.as_ref().map(|link| {
        let degrees = (link.rotation.to_degrees() * 10.0).round() / 10.0;
        (degrees.rem_euclid(360.0), link.mirrored)
    })
}

/// Where `part` comes among the drawing's copies of the same library part,
/// in reference order (1 for the first), and how many there are; `None`
/// unless there are several.
fn among_copies(drawing: &Drawing, part: &Part) -> Option<(usize, usize)> {
    let path = &part.link.as_ref()?.path;
    let mut copies: Vec<&Part> = drawing
        .pages
        .iter()
        .flat_map(|page| page.parts.iter())
        .filter(|p| p.link.as_ref().is_some_and(|link| &link.path == path))
        .collect();
    if copies.len() < 2 {
        return None;
    }
    copies.sort_by_key(|p| {
        let info = p.info.as_ref();
        (
            info.map(|i| i.prefix.clone()).unwrap_or_default(),
            info.and_then(|i| i.index).unwrap_or(i32::MAX),
        )
    });
    let at = copies.iter().position(|p| p.id == part.id)?;
    Some((at + 1, copies.len()))
}

/// A white rounded card holding one group of a part's details.
pub(crate) fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .p(px(8.0))
        .bg(rgb(palette::WHITE))
        .border_1()
        .border_color(rgb(CARD_EDGE))
        .rounded(px(10.0))
}

/// A card's heading, which folds it away or opens it: ▸ or ▾ and `title`,
/// with a `summary` at the right while folded, and `trailing` (eyes, say)
/// after it.
pub(crate) fn fold_heading(
    id: &'static str,
    open: bool,
    title: &'static str,
    summary: Option<AnyElement>,
    trailing: Option<AnyElement>,
    cx: &Context<SheetView>,
    toggle: impl Fn(&mut SheetView) + 'static,
) -> Div {
    let marker = if open { "▾" } else { "▸" };
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .id(id)
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{marker} {title}")),
                )
                .child(div().flex_1())
                .children(summary.filter(|_| !open))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                        toggle(this);
                        cx.notify();
                    }),
                ),
        )
        .children(trailing)
}

/// A small word and an eye after it, for a card's heading: which of the
/// part's pin labels show on the sheet, say.
pub(crate) fn eye_chip(word: &'static str, eye: Stateful<Div>) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.0))
        .text_xs()
        .text_color(rgb(QUIET))
        .child(word)
        .child(eye)
        .into_any_element()
}

/// A line of a card with its eye (or the room for one) at the right.
fn with_eye(content: impl IntoElement, eye: Option<Stateful<Div>>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(div().flex_1().min_w(px(0.0)).flex().child(content))
        .child(div().flex_none().w(px(EYE_W)).children(eye))
}

/// Quiet text for a folded card's heading, cut short if need be.
pub(crate) fn summary(text: impl Into<SharedString>) -> AnyElement {
    div()
        .min_w(px(0.0))
        .truncate()
        .text_xs()
        .text_color(rgb(QUIET))
        .child(text.into())
        .into_any_element()
}

/// A small square button showing `icon`, lit when `on`.
pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon: Icon,
    on: bool,
    tip: &'static str,
    cx: &Context<SheetView>,
    act: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let color = if on {
        rgb(ACCENT)
    } else {
        rgb(palette::INK_SOFT)
    };
    div()
        .id(id)
        .flex_none()
        .w(px(24.0))
        .h(px(22.0))
        .p(px(3.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(if on { rgb(ACCENT) } else { rgb(BOX_EDGE) })
        .bg(if on {
            rgb(palette::ACTIVE_BG_ALT)
        } else {
            rgb(palette::WHITE)
        })
        .hover(|style| style.bg(rgb(HOVER_BG)))
        .tooltip(help_tip(tip, ""))
        .child(small_icon(icon, 16.0, color))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.commit_edit(cx);
                act(this, cx);
                cx.notify();
            }),
        )
}

/// An icon drawn `size` pixels square in `color`.
fn small_icon(icon: Icon, size: f32, color: Rgba) -> impl IntoElement {
    canvas(
        |_bounds, _window, _cx| (),
        move |bounds, _state, window, cx| paint_icon(icon, bounds, color, window, cx),
    )
    .flex_none()
    .w(px(size))
    .h(px(size))
}

/// An eye: open and blue when what it's for is `shown`, shut and grey when
/// not. Clicking it does `act`.
pub(crate) fn eye(
    id: impl Into<ElementId>,
    shown: bool,
    what: &'static str,
    cx: &Context<SheetView>,
    act: impl Fn(&mut SheetView, &mut Context<SheetView>) + 'static,
) -> Stateful<Div> {
    let (icon, color, tip) = if shown {
        (Icon::Eye, rgb(ACCENT), "Shown on the sheet")
    } else {
        (Icon::EyeOff, rgb(EYE_OFF), "Hidden on the sheet")
    };
    div()
        .id(id)
        .flex_none()
        .w(px(EYE_W))
        .h(px(EYE_W))
        .p(px(1.0))
        .rounded(px(3.0))
        .hover(|style| style.bg(rgb(HOVER_BG)))
        .tooltip(help_tip(what, tip))
        .child(small_icon(icon, EYE_W - 2.0, color))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                act(this, cx);
            }),
        )
}

/// An arrow pointing `degrees` anticlockwise from the right: which way a
/// part faces.
fn facing_arrow(degrees: f64) -> impl IntoElement {
    canvas(
        |_bounds, _window, _cx| (),
        move |bounds, _state, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            let x: f32 = bounds.origin.x.into();
            let y: f32 = bounds.origin.y.into();
            let (cx0, cy0) = (x + w / 2.0, y + h / 2.0);
            let r = w.min(h) / 2.0 - 1.0;
            let a = degrees.to_radians() as f32;
            // Screen y grows down.
            let at = |len: f32, turn: f32| {
                point(
                    px(cx0 + len * (a + turn).cos()),
                    px(cy0 - len * (a + turn).sin()),
                )
            };
            let tip = at(r, 0.0);
            let mut path = PathBuilder::stroke(px(1.5));
            path.move_to(at(r, std::f32::consts::PI));
            path.line_to(tip);
            path.move_to(at(r * 0.45, 0.7));
            path.line_to(tip);
            path.line_to(at(r * 0.45, -0.7));
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(ACCENT));
            }
        },
    )
    .flex_none()
    .w(px(16.0))
    .h(px(16.0))
}

/// The facing arrow and angle.
fn facing_badge(degrees: f64) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(3.0))
        .child(facing_arrow(degrees))
        .child(format!("{}°", format_width(degrees)))
}

impl SheetView {
    /// Part `part`'s details, from `info`, as cards.
    pub(crate) fn part_details(&self, part: &Part, info: &PartInfo, cx: &mut Context<Self>) -> Div {
        let id = part.id;
        let label_eye = |field: LabelField, cx: &Context<Self>| {
            Some(eye(
                ("label-eye", field as usize),
                part.shows_label(field),
                field.title(),
                cx,
                move |this, cx| this.toggle_label(id, field, cx),
            ))
        };

        // Reference, value and the library part.
        let reference = self
            .edit_box(
                "title-reference",
                EditTarget::Field {
                    part: id,
                    field: InspectorField::Reference,
                },
                info.reference(),
                cx,
                move |this, cx| this.start_field_edit(id, InspectorField::Reference, cx),
            )
            .text_size(px(TITLE_FONT))
            .font_weight(FontWeight::SEMIBOLD)
            .tooltip(help_tip(
                "Reference",
                part_field_help(InspectorField::Reference),
            ));
        let count = among_copies(&self.drawing, part).map(|(at, of)| {
            div()
                .id("copies")
                .flex_none()
                .text_xs()
                .text_color(rgb(QUIET))
                .tooltip(help_tip(
                    "Copies",
                    "Where this part comes among the drawing's copies of the same library part.",
                ))
                .child(format!("{at} of {of}"))
        });
        let top = div()
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .items_center()
            .gap(px(6.0))
            .child(div().flex_1().min_w(px(0.0)).flex().child(reference))
            .children(count);
        let value = self
            .edit_box(
                "title-value",
                EditTarget::Field {
                    part: id,
                    field: InspectorField::Value,
                },
                info.value.clone(),
                cx,
                move |this, cx| this.start_field_edit(id, InspectorField::Value, cx),
            )
            .text_color(rgb(QUIET))
            .tooltip(help_tip("Value", part_field_help(InspectorField::Value)));
        let library = div()
            .id("library-name")
            .flex()
            .items_center()
            .gap(px(5.0))
            .min_w(px(0.0))
            .text_sm()
            .text_color(rgb(QUIET))
            .tooltip(help_tip("Name", part_field_help(InspectorField::Name)))
            .child(small_icon(Icon::Sidebar, 14.0, rgb(QUIET)))
            .child(div().min_w(px(0.0)).truncate().child(info.name.clone()));
        let mut details = div().flex().flex_col().gap(px(8.0)).child(
            card()
                .child(with_eye(top, label_eye(LabelField::Reference, cx)))
                .child(with_eye(value, label_eye(LabelField::Value, cx)))
                .child(with_eye(library, label_eye(LabelField::Name, cx))),
        );

        let footprint_eye = label_eye(LabelField::Footprint, cx);
        details = details.child(self.footprint_row_for(
            vec![id],
            Some(info.footprint.as_str()),
            footprint_eye,
            cx,
        ));
        // A library part being edited has no place on a sheet.
        if self.selection.contains(&id) {
            details = details.child(self.placement_card(part, cx));
        }
        details = details.child(self.parameters_card(id, info, cx));
        details.children(self.pin_table(id, part, cx))
    }

    /// A rounded box showing `text`, as wide as the text up to the room
    /// there is (then cut short with …), edited in place as `target` with
    /// `start`.
    fn edit_box(
        &self,
        id: &'static str,
        target: EditTarget,
        text: String,
        cx: &mut Context<Self>,
        start: impl Fn(&mut Self, &mut Context<Self>) + Copy + 'static,
    ) -> Stateful<Div> {
        let editing = self.editing.as_ref().filter(|state| state.target == target);
        let spot = FieldSpot::with_inset(BOX_INSET);
        let shown = edit_text(
            editing.map(|state| &state.buffer),
            text,
            self.caret_on,
            &spot,
        );
        let mut field = div()
            .id(id)
            .relative()
            .min_w(px(36.0))
            .max_w_full()
            .overflow_hidden()
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(rgb(BOX_EDGE))
            .text_size(px(FIELD_FONT))
            .cursor_text()
            .child(shown)
            .child(spot.tracker());
        field = if editing.is_some() {
            field.bg(rgb(EDITING_BG))
        } else {
            field
                .bg(rgb(palette::WHITE))
                .truncate()
                .hover(|style| style.border_color(rgb(palette::EYE_OFF_LIGHT)))
        };
        field
            .on_mouse_move({
                let spot = spot.clone();
                cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                    this.drag_field(target, &spot, ev, window, cx)
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.click_field(target, &spot, ev, window, cx, start)
                }),
            )
    }

    /// Placement, folded at first with where the part is and which way it
    /// faces on its heading; open, X and Y to type, the facing, and buttons
    /// to turn it a quarter either way or flip it.
    fn placement_card(&self, part: &Part, cx: &mut Context<Self>) -> Div {
        let id = part.id;
        let at = part_location(part);
        let facing = facing(part);
        let folded = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_xs()
            .text_color(rgb(QUIET))
            .child(format!("{}, {}", format_width(at.x), format_width(at.y)))
            .children(facing.map(|(degrees, _)| facing_badge(degrees).text_color(rgb(ACCENT))))
            .into_any_element();
        let mut card = card().child(fold_heading(
            "placement-heading",
            self.placement_open,
            "Placement",
            Some(folded),
            None,
            cx,
            |this| this.placement_open = !this.placement_open,
        ));
        if !self.placement_open {
            return card;
        }
        let mut axes = div().flex().gap(px(8.0));
        for y in [false, true] {
            let value = if y { at.y } else { at.x };
            let name = if y { "Y" } else { "X" };
            let field = self
                .edit_box(
                    if y { "location-y" } else { "location-x" },
                    EditTarget::PartLocation { part: id, y },
                    format_width(value),
                    cx,
                    move |this, cx| this.start_location_edit(id, y, cx),
                )
                .tooltip(help_tip(
                    name,
                    "Where the part is, in millimetres. Its wires follow.",
                ));
            axes = axes.child(
                div()
                    .flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex_none()
                            .text_sm()
                            .text_color(rgb(QUIET))
                            .child(name),
                    )
                    .child(field),
            );
        }
        card = card.child(axes);
        let flipped = facing.is_some_and(|(_, flipped)| flipped);
        card.child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(FIELD_FONT))
                .children(facing.map(|(degrees, _)| facing_badge(degrees)))
                .child(div().flex_1())
                .child(icon_button(
                    "turn-left",
                    Icon::TurnLeft,
                    false,
                    "Turn left 90°",
                    cx,
                    |this, _cx| this.rotate_selection(FRAC_PI_2),
                ))
                .child(icon_button(
                    "turn-right",
                    Icon::TurnRight,
                    false,
                    "Turn right 90°",
                    cx,
                    |this, _cx| this.rotate_selection(-FRAC_PI_2),
                ))
                .child(icon_button(
                    "flip",
                    Icon::Flip,
                    flipped,
                    "Flip left to right",
                    cx,
                    |this, _cx| this.flip_selection(),
                )),
        )
    }

    /// Parameters, folded at first with the manufacturer (or description)
    /// on its heading; open, each in a box to type into.
    fn parameters_card(&self, id: Uuid, info: &PartInfo, cx: &mut Context<Self>) -> Div {
        let rows = [
            (
                "Manufacturer",
                "param-manufacturer",
                InspectorField::Manufacturer,
                info.manufacturer.clone(),
            ),
            (
                "Description",
                "param-description",
                InspectorField::Description,
                info.description.clone(),
            ),
            (
                "Datasheet",
                "param-datasheet",
                InspectorField::Datasheet,
                info.datasheet.clone(),
            ),
        ];
        let first = rows
            .iter()
            .map(|(_, _, _, value)| value.trim())
            .find(|value| !value.is_empty())
            .map(|value| summary(value.to_string()));
        let mut card = card().child(fold_heading(
            "parameters-heading",
            self.details_open,
            "Parameters",
            first,
            None,
            cx,
            |this| this.details_open = !this.details_open,
        ));
        if !self.details_open {
            return card;
        }
        for (label, box_id, field, value) in rows {
            let field_box = self
                .edit_box(
                    box_id,
                    EditTarget::Field { part: id, field },
                    value,
                    cx,
                    move |this, cx| this.start_field_edit(id, field, cx),
                )
                .tooltip(help_tip(label, part_field_help(field)));
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(PARAM_LABEL_W))
                            .text_sm()
                            .text_color(rgb(QUIET))
                            .child(label),
                    )
                    .child(div().flex_1().min_w(px(0.0)).flex().child(field_box)),
            );
        }
        card
    }

    /// Start typing where part `part` is, across or up (`y`).
    fn start_location_edit(&mut self, part: Uuid, y: bool, cx: &mut Context<Self>) {
        let Some(at) = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .map(part_location)
        else {
            return;
        };
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target: EditTarget::PartLocation { part, y },
            buffer: TextEdit::new(format_width(if y { at.y } else { at.x })),
        });
        cx.notify();
    }

    /// Move part `part` to the typed place across or up (`y`), its wires
    /// following. Whether it moved.
    pub(crate) fn commit_part_location(&mut self, part: Uuid, y: bool, typed: &str) -> bool {
        let Some(value) = typed.trim().parse::<f64>().ok().filter(|v| v.is_finite()) else {
            return false;
        };
        let Some(at) = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .map(part_location)
        else {
            return false;
        };
        let d = if y {
            Pt::new(0.0, value - at.y)
        } else {
            Pt::new(value - at.x, 0.0)
        };
        if d.x.abs() < 1e-9 && d.y.abs() < 1e-9 {
            return false;
        }
        let (width, color) = (self.ink_width, self.ink_color);
        let Some(page) = self.page_mut() else {
            return false;
        };
        // Its wires stretch to follow, as when it's dragged.
        let one: HashSet<Uuid> = HashSet::from([part]);
        let mut follow = Follow::begin(page, &one);
        follow.move_by(page, &one, d, width, color);
        follow.finish(page, &one, 0.0, width, color);
        true
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::among_copies;
    use ecad_core::{Drawing, LibraryLink, Page, Part, PartInfo, Pt};

    fn copy(path: &str, index: i32) -> Part {
        Part {
            info: Some(PartInfo {
                prefix: "U".into(),
                index: Some(index),
                ..PartInfo::default()
            }),
            link: Some(LibraryLink::new(path, Pt::ORIGIN)),
            ..Part::default()
        }
    }

    #[test]
    fn copies_count_in_reference_order() {
        let (u3, u1, other) = (copy("a", 3), copy("a", 1), copy("b", 2));
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![u3.clone(), u1.clone(), other.clone()],
                board: None,
            }],
            ..Drawing::default()
        };
        assert_eq!(among_copies(&drawing, &u1), Some((1, 2)));
        assert_eq!(among_copies(&drawing, &u3), Some((2, 2)));
        assert_eq!(among_copies(&drawing, &other), None);
    }
}
