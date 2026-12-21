//! Variants (S6) in the Details panel: the sheet's **Variants** card
//! chooses the variant shown (or the design as drawn), names it, adds and
//! removes them; a part's **Variant** card, while one is chosen, fits it or
//! leaves it off and gives it a value of its own there. Each is one undo
//! (`ecad_core::variants`).

use super::cards::card;
use super::segmented::{action_button, chooser, Choice};
use super::*;
use ecad_core::variants;

const QUIET: u32 = palette::TEXT_QUIET;

impl SheetView {
    /// The sheet's Variants card.
    pub(crate) fn variants_card(&self, cx: &mut Context<Self>) -> Div {
        let quiet = |text: String| div().text_sm().text_color(rgb(QUIET)).child(text);
        let mut out = card().child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Variants"),
        );
        let chosen = self
            .drawing
            .variant
            .as_ref()
            .and_then(|name| self.drawing.variants.iter().position(|v| &v.name == name));
        if self.drawing.variants.is_empty() {
            out = out.child(quiet(
                "Versions of the design that fit different parts or values; \
                 the BOM and placement files follow the one chosen."
                    .into(),
            ));
        } else {
            let mut choices = vec![Choice::text("As drawn", None)];
            choices.extend(
                self.drawing
                    .variants
                    .iter()
                    .enumerate()
                    .map(|(i, v)| Choice::text(v.name.clone(), Some(i))),
            );
            out = out.child(chooser(
                cx,
                "variant-choose",
                choices,
                chosen,
                |this, i, cx| this.choose_variant(i, cx),
            ));
        }
        if let Some(variant) = chosen.and_then(|i| self.drawing.variants.get(i)) {
            let off = variant.parts.values().filter(|p| !p.fitted).count();
            let values = variant.parts.values().filter(|p| p.value.is_some()).count();
            out = out
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().text_xs().text_color(rgb(QUIET)).child("Name"))
                        .child(self.edit_box(
                            "variant-name",
                            EditTarget::VariantName,
                            variant.name.clone(),
                            cx,
                            |this, cx| this.start_variant_edit(EditTarget::VariantName, cx),
                        )),
                )
                .child(quiet(format!(
                    "{off} not fitted, {values} with values of their own. \
                     Pick a part to change it here."
                )));
        }
        let mut buttons = div().flex().gap(px(6.0)).child(action_button(
            cx,
            "variant-add",
            "Add Variant",
            chosen.is_none(),
            |this, cx| this.add_variant(cx),
        ));
        if chosen.is_some() {
            buttons = buttons.child(action_button(
                cx,
                "variant-remove",
                "Remove",
                false,
                |this, cx| this.remove_variant(cx),
            ));
        }
        out.child(buttons)
    }

    /// A part's Variant card, while a variant is chosen.
    pub(crate) fn part_variant_card(&self, part: &Part, cx: &mut Context<Self>) -> Option<Div> {
        let info = part.info.as_ref()?;
        let variant = variants::active(&self.drawing)?;
        let group = ecad_core::units::group_id(part);
        let fitted = variants::fitted(&self.drawing, part);
        let value = variants::value(&self.drawing, part);
        let own = value == info.value;
        let target = EditTarget::VariantValue { group };
        Some(
            card()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("In {}", variant.name)),
                )
                .child(chooser(
                    cx,
                    "variant-fitted",
                    vec![
                        Choice::text("Fitted", true),
                        Choice::text("Not fitted", false),
                    ],
                    fitted,
                    move |this, fit, cx| this.set_variant_fitted(group, fit, cx),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().text_xs().text_color(rgb(QUIET)).child("Value"))
                        .child(self.edit_box(
                            "variant-value",
                            target,
                            value,
                            cx,
                            move |this, cx| this.start_variant_edit(target, cx),
                        ))
                        .child(div().text_xs().text_color(rgb(QUIET)).child(if own {
                            "its own".to_string()
                        } else {
                            format!("drawn {}", info.value)
                        })),
                ),
        )
    }

    fn choose_variant(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let name = index
            .and_then(|i| self.drawing.variants.get(i))
            .map(|v| v.name.clone());
        self.commit_edit(cx);
        self.push_undo();
        if !variants::choose(Arc::make_mut(&mut self.drawing), name.as_deref()) {
            self.history.undo.pop();
        }
        cx.notify();
    }

    fn add_variant(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.push_undo();
        variants::add(Arc::make_mut(&mut self.drawing));
        cx.notify();
    }

    fn remove_variant(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.drawing.variant.clone() else {
            return;
        };
        self.commit_edit(cx);
        self.push_undo();
        if !variants::remove(Arc::make_mut(&mut self.drawing), &name) {
            self.history.undo.pop();
        }
        cx.notify();
    }

    fn set_variant_fitted(&mut self, group: Uuid, fitted: bool, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        self.push_undo();
        if !variants::set_fitted(Arc::make_mut(&mut self.drawing), group, fitted) {
            self.history.undo.pop();
        }
        cx.notify();
    }

    /// Start typing the chosen variant's name, or a part's value in it.
    fn start_variant_edit(&mut self, target: EditTarget, cx: &mut Context<Self>) {
        let text = match target {
            EditTarget::VariantName => self.drawing.variant.clone().unwrap_or_default(),
            EditTarget::VariantValue { group } => self
                .drawing
                .pages
                .iter()
                .flat_map(|p| p.parts.iter())
                .find(|p| ecad_core::units::group_id(p) == group)
                .map(|p| variants::value(&self.drawing, p))
                .unwrap_or_default(),
            _ => String::new(),
        };
        self.drag = Drag::Idle;
        self.editing = Some(EditState {
            target,
            buffer: TextEdit::new(text),
        });
        cx.notify();
    }

    /// Write a typed variant name or value. Returns whether anything
    /// changed.
    pub(crate) fn commit_variant_text(&mut self, target: EditTarget, text: &str) -> bool {
        let drawing = Arc::make_mut(&mut self.drawing);
        match target {
            EditTarget::VariantName => {
                let Some(old) = drawing.variant.clone() else {
                    return false;
                };
                variants::rename(drawing, &old, text)
            }
            EditTarget::VariantValue { group } => variants::set_value(drawing, group, text),
            _ => false,
        }
    }
}
