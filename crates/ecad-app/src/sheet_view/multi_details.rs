//! The details of several selected parts at once: the fields of one part's
//! details, each showing the parts' value when they share it and *Mixed*
//! when they don't. Typing into a field and pressing Enter sets it for all of
//! them (one undo); a field left alone stays as it was for each. The labels
//! shown work the same way, and the footprint is chosen for all of them in
//! the library sidebar. Arrange, folded away below, lays them out.

use super::caret::{edit_text, FieldSpot, FIELD_FONT};
use super::help::{field_label_help, part_field_help};
use super::segmented::{toggles, Choice};
use super::*;
use ecad_core::arrange::reference_cmp;

/// The fields that can be set for several parts at once. The index isn't:
/// it would give them all the same reference.
const SHARED_FIELDS: [(&str, InspectorField); 7] = [
    ("Prefix", InspectorField::Prefix),
    ("Name", InspectorField::Name),
    ("Value", InspectorField::Value),
    ("Footprint", InspectorField::Footprint),
    ("Manufacturer", InspectorField::Manufacturer),
    ("Description", InspectorField::Description),
    ("Datasheet", InspectorField::Datasheet),
];

const QUIET: u32 = palette::TEXT_SUBTLE;
const EDGE: u32 = palette::BORDER;

/// `field` of a part's details.
pub(crate) fn info_field(info: &PartInfo, field: InspectorField) -> String {
    match field {
        InspectorField::Reference => info.reference(),
        InspectorField::Prefix => info.prefix.clone(),
        InspectorField::Name => info.name.clone(),
        InspectorField::Value => info.value.clone(),
        InspectorField::Footprint => info.footprint.clone(),
        InspectorField::Manufacturer => info.manufacturer.clone(),
        InspectorField::Description => info.description.clone(),
        InspectorField::Datasheet => info.datasheet.clone(),
    }
}

/// Set `field` of a part's details to `value`; whether it changed.
pub(crate) fn set_info_field(info: &mut PartInfo, field: InspectorField, value: &str) -> bool {
    let slot = match field {
        InspectorField::Prefix => &mut info.prefix,
        InspectorField::Name => &mut info.name,
        InspectorField::Value => &mut info.value,
        InspectorField::Footprint => &mut info.footprint,
        InspectorField::Manufacturer => &mut info.manufacturer,
        InspectorField::Description => &mut info.description,
        InspectorField::Datasheet => &mut info.datasheet,
        InspectorField::Reference => {
            let Some((prefix, index)) = PartInfo::parse_reference(value) else {
                return false;
            };
            let changed = info.prefix != prefix || info.index != index;
            info.prefix = prefix;
            info.index = index;
            return changed;
        }
    };
    let changed = *slot != value;
    *slot = value.to_string();
    changed
}

/// The one value every item of `values` has, or `None` if they differ.
pub(crate) fn shared<T: PartialEq>(values: impl IntoIterator<Item = T>) -> Option<T> {
    let mut values = values.into_iter();
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

/// "5 parts · R1–R5": how many parts, and the first and last reference.
fn heading(references: &[String], others: usize) -> String {
    if references.is_empty() {
        return format!("{others} selected");
    }
    let mut text = format!("{} parts", references.len());
    if let (Some(first), Some(last)) = (references.first(), references.last()) {
        text.push_str(&format!(" · {first}–{last}"));
    }
    match others {
        0 => {}
        1 => text.push_str(", and 1 other item"),
        n => text.push_str(&format!(", and {n} other items")),
    }
    text
}

impl SheetView {
    /// The selected parts with details on the shown sheet, in reference order
    /// (R2 before R10).
    pub(crate) fn selected_parts(&self) -> Vec<&Part> {
        let Some(page) = self.drawing.pages.get(self.page_index) else {
            return Vec::new();
        };
        let mut parts: Vec<&Part> = page
            .parts
            .iter()
            .filter(|part| part.info.is_some() && self.selection.contains(&part.id))
            .collect();
        parts.sort_by(|a, b| {
            let key = |p: &Part| {
                let info = p.info.as_ref();
                (
                    info.map(|i| i.prefix.clone()).unwrap_or_default(),
                    info.and_then(|i| i.index),
                )
            };
            let (ka, kb) = (key(a), key(b));
            reference_cmp((&ka.0, ka.1), (&kb.0, kb.1))
        });
        parts
    }

    /// Start typing into `field` for all the selected parts, from their
    /// shared value (or empty, when it's mixed).
    pub(crate) fn start_parts_field_edit(&mut self, field: InspectorField, cx: &mut Context<Self>) {
        let value = shared(
            self.selected_parts()
                .into_iter()
                .filter_map(|part| part.info.as_ref().map(|info| info_field(info, field))),
        )
        .unwrap_or_default();
        self.parts_field_original = Some(value.clone());
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target: EditTarget::PartsField(field),
            buffer: TextEdit::new(value),
        });
        cx.notify();
    }

    /// Set `field` to `value` on every selected part with details, unless
    /// it's what the field showed when typing began (so a mixed field left
    /// alone stays mixed). Whether anything changed.
    pub(crate) fn commit_parts_field(&mut self, field: InspectorField, value: &str) -> bool {
        if self.parts_field_original.take().as_deref() == Some(value) {
            return false;
        }
        // Selecting one unit selects its physical part: the units share their
        // details, so they all take the change.
        let groups: HashSet<Uuid> = self
            .selected_parts()
            .iter()
            .map(|part| ecad_core::units::group_id(part))
            .collect();
        let mut changed = false;
        let drawing = Arc::make_mut(&mut self.drawing);
        for page in &mut drawing.pages {
            for part in &mut page.parts {
                if !groups.contains(&ecad_core::units::group_id(part)) {
                    continue;
                }
                let set = part
                    .info
                    .as_mut()
                    .is_some_and(|info| set_info_field(info, field, value));
                if set {
                    part.sync_labels();
                    changed = true;
                }
            }
        }
        changed
    }

    /// Show `field` on all the selected parts, or hide it on all of them if
    /// every one shows it already.
    pub(crate) fn toggle_label_on_parts(&mut self, field: LabelField, cx: &mut Context<Self>) {
        let ids: Vec<Uuid> = self.selected_parts().iter().map(|p| p.id).collect();
        let all_show = self
            .selected_parts()
            .iter()
            .all(|part| part.shows_label(field));
        self.push_undo();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut().filter(|p| ids.contains(&p.id)) {
                part.set_label(field, !all_show);
                if !all_show {
                    part.sync_labels();
                }
            }
        }
        cx.notify();
    }

    /// The details of several selected parts.
    pub(crate) fn parts_details(&self, cx: &mut Context<Self>) -> Div {
        let parts = self.selected_parts();
        let references: Vec<String> = parts
            .iter()
            .filter_map(|part| part.info.as_ref().map(|_| part.reference_text()))
            .collect();
        let others = self.selection.len() - parts.len();
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(div().text_sm().child(heading(&references, others)));
        if parts.is_empty() {
            return content;
        }
        let ids: Vec<Uuid> = parts.iter().map(|p| p.id).collect();
        for (label, field) in SHARED_FIELDS {
            let value = shared(
                parts
                    .iter()
                    .filter_map(|part| part.info.as_ref().map(|info| info_field(info, field))),
            );
            if field == InspectorField::Footprint {
                content =
                    content.child(self.footprint_row_for(ids.clone(), value.as_deref(), None, cx));
                continue;
            }
            content = content.child(self.shared_field_row(label, field, value, cx));
        }

        content = content.child(
            div()
                .mt(px(4.0))
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .child("Labels"),
        );
        let labels = LabelField::ALL
            .into_iter()
            .map(|field| {
                let all = parts.iter().all(|part| part.shows_label(field));
                (Choice::text(field.title(), field), all)
            })
            .collect();
        content = content.child(toggles(cx, "parts-labels", labels, |this, field, cx| {
            this.toggle_label_on_parts(field, cx)
        }));
        content.child(self.arrange_section(false, cx))
    }

    /// One field of several parts: their shared value, or *Mixed*, typed
    /// into to set it for all.
    fn shared_field_row(
        &self,
        label: &'static str,
        field: InspectorField,
        value: Option<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let target = EditTarget::PartsField(field);
        self.tab_stop(target, move |this, cx| {
            this.start_parts_field_edit(field, cx)
        });
        let editing = self.editing.as_ref().filter(|state| state.target == target);
        let spot = FieldSpot::default();
        let mixed = value.is_none() && editing.is_none();
        let shown = if mixed {
            div()
                .italic()
                .text_color(rgb(QUIET))
                .child("Mixed")
                .into_any_element()
        } else {
            edit_text(
                editing.map(|state| &state.buffer),
                value.unwrap_or_default(),
                self.caret_on,
                &spot,
            )
        };
        let bg = if editing.is_some() {
            rgb(palette::EDITING_BG)
        } else {
            rgb(palette::WHITE)
        };
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(field_label_help(label, part_field_help(field)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .px(px(4.0))
                    .py(px(2.0))
                    .border_1()
                    .border_color(rgb(EDGE))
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
                    this.drag_field(target, &spot, ev, window, cx)
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.click_field(target, &spot, ev, window, cx, |this, cx| {
                        this.start_parts_field_edit(field, cx)
                    })
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::{heading, set_info_field, shared};
    use crate::sheet_view::InspectorField;
    use ecad_core::PartInfo;

    #[test]
    fn a_shared_value_or_none() {
        assert_eq!(shared(["10k", "10k"]), Some("10k"));
        assert_eq!(shared(["10k", "4k7"]), None);
        assert_eq!(shared(Vec::<&str>::new()), None);
    }

    #[test]
    fn the_heading_names_the_range_and_the_rest() {
        let refs = vec!["R1".to_string(), "R5".to_string()];
        assert_eq!(heading(&refs, 0), "2 parts · R1–R5");
        assert_eq!(heading(&refs, 3), "2 parts · R1–R5, and 3 other items");
        assert_eq!(heading(&[], 4), "4 selected");
    }

    #[test]
    fn setting_a_field_says_whether_it_changed() {
        let mut info = PartInfo {
            value: "10k".into(),
            ..PartInfo::default()
        };
        assert!(!set_info_field(&mut info, InspectorField::Value, "10k"));
        assert!(set_info_field(&mut info, InspectorField::Value, "4k7"));
        assert_eq!(info.value, "4k7");
        assert!(set_info_field(&mut info, InspectorField::Reference, "R3"));
        assert_eq!((info.prefix.as_str(), info.index), ("R", Some(3)));
        assert!(!set_info_field(&mut info, InspectorField::Reference, "R3"));
        assert!(!set_info_field(&mut info, InspectorField::Reference, "12"));
    }
}
