//! Changing a part's Supply, its own fields and its power pins' currents
//! (see `part_fields`). The units of a multi-unit part share their fields,
//! so they all take a change; a pin's current is that pin's own.

use super::*;
use ecad_core::net_props::parse_amount;
use ecad_core::rails::{DRAW_FIELD, SUPPLY_FIELD};
use ecad_core::rules::amps_text;
use ecad_core::units::{group_id, group_of};
use ecad_core::PartField;

impl SheetView {
    /// Start typing one of the values of `part_fields`.
    pub(super) fn start_part_extra_edit(&mut self, target: EditTarget, cx: &mut Context<Self>) {
        let Some(text) = self.part_extra_text(target) else {
            return;
        };
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target,
            buffer: TextEdit::new(text),
        });
        cx.notify();
    }

    /// The text a value is typed over.
    fn part_extra_text(&self, target: EditTarget) -> Option<String> {
        let part_of = |id: Uuid| {
            self.drawing
                .pages
                .iter()
                .flat_map(|page| page.parts.iter())
                .find(|p| p.id == id)
        };
        match target {
            EditTarget::Supply { part, gives } => {
                let info = part_of(part)?.info.as_ref()?;
                let field = if gives { SUPPLY_FIELD } else { DRAW_FIELD };
                Some(info.field(field).unwrap_or_default().to_string())
            }
            EditTarget::PartField { part, index, value } => {
                let field = part_of(part)?.info.as_ref()?.fields.get(index)?;
                Some(if value {
                    field.value.clone()
                } else {
                    field.name.clone()
                })
            }
            EditTarget::PinCurrent { part, item } => {
                let pin = part_of(part)?.items.get(item)?;
                Some(pin.current.map(amps_text).unwrap_or_default())
            }
            _ => None,
        }
    }

    /// Write a typed value back. Returns whether anything changed.
    pub(crate) fn commit_part_extra(&mut self, target: EditTarget, text: &str) -> bool {
        match target {
            EditTarget::Supply { part, gives } => {
                // Typed as an amount, kept tidy ("0.3" becomes "300 mA").
                let Some(amps) = parse_amount(text, "a") else {
                    return false;
                };
                let value = amps.map(amps_text).unwrap_or_default();
                let field = if gives { SUPPLY_FIELD } else { DRAW_FIELD };
                self.change_part_info(part, |info| info.set_field(field, &value))
            }
            EditTarget::PartField { part, index, value } => {
                self.change_part_info(part, |info| {
                    let Some(field) = info.fields.get_mut(index) else {
                        return false;
                    };
                    let slot = if value {
                        &mut field.value
                    } else {
                        &mut field.name
                    };
                    if slot.as_str() == text {
                        return false;
                    }
                    *slot = text.to_string();
                    // A field with no name is gone.
                    if !value && text.is_empty() {
                        info.fields.remove(index);
                    }
                    true
                })
            }
            EditTarget::PinCurrent { part, item } => {
                let Some(amps) = parse_amount(text, "a") else {
                    return false;
                };
                let Some(pin) = self
                    .page_mut()
                    .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
                    .and_then(|p| p.items.get_mut(item))
                else {
                    return false;
                };
                let changed = pin.current != amps;
                pin.current = amps;
                changed
            }
            _ => false,
        }
    }

    /// Add a field to part `part` (and its other units), and start typing
    /// its name (one undo).
    pub(super) fn add_part_field(&mut self, part: Uuid, cx: &mut Context<Self>) {
        let Some(index) = self.part_info(part).map(|info| info.fields.len()) else {
            return;
        };
        let name = (1..)
            .map(|n| format!("Field {n}"))
            .find(|name| {
                self.part_info(part)
                    .is_some_and(|info| info.field(name).is_none())
            })
            .unwrap_or_default();
        self.push_undo();
        self.change_part_info(part, |info| {
            info.fields.push(PartField {
                name: name.clone(),
                value: String::new(),
            });
            true
        });
        self.details_open = true;
        self.start_part_extra_edit(
            EditTarget::PartField {
                part,
                index,
                value: false,
            },
            cx,
        );
    }

    /// Remove field `index` from part `part` (and its other units; one
    /// undo).
    pub(super) fn remove_part_field(&mut self, part: Uuid, index: usize) {
        self.push_undo();
        let removed = self.change_part_info(part, |info| {
            if index < info.fields.len() {
                info.fields.remove(index);
                true
            } else {
                false
            }
        });
        if !removed {
            self.history.undo.pop();
        }
    }

    fn part_info(&self, part: Uuid) -> Option<&PartInfo> {
        self.drawing
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .find(|p| p.id == part)?
            .info
            .as_ref()
    }

    /// Change the details of part `part` and its other units with `change`,
    /// which says whether it changed anything.
    pub(super) fn change_part_info(
        &mut self,
        part: Uuid,
        change: impl Fn(&mut PartInfo) -> bool,
    ) -> bool {
        let Some(group) = group_of(&self.drawing, part) else {
            return false;
        };
        let mut changed = false;
        let drawing = Arc::make_mut(&mut self.drawing);
        for found in drawing
            .pages
            .iter_mut()
            .flat_map(|page| page.parts.iter_mut())
            .filter(|found| group_id(found) == group)
        {
            if let Some(info) = found.info.as_mut() {
                changed |= change(info);
            }
        }
        if changed {
            self.dirty = true;
        }
        changed
    }
}
