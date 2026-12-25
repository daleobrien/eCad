//! Schematic editing: moving, rotating, flipping and deleting the selection,
//! copy and paste, placing library parts (and the next unit of a multi-unit
//! part), ink style, and laying wires and buses.

use super::*;

impl SheetView {
    pub(crate) fn move_selection(&mut self, d: Pt) {
        let selection = self.selection.clone();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    part.move_by(d);
                }
            }
        }
    }

    pub(crate) fn rotate_selection(&mut self, angle: f64) {
        let selection = self.selection.clone();
        let Some(center) = self.selection_center(&selection) else {
            return;
        };
        let own = self.only_net_labels(&selection);
        self.push_undo();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    let about = part.net_label_point().filter(|_| own).unwrap_or(center);
                    part.rotate(angle, about);
                }
            }
            // Labels level again, beside the turned parts.
            for id in &selection {
                ecad_core::label_place::place(page, *id);
            }
        }
    }

    pub(crate) fn flip_selection(&mut self) {
        let selection = self.selection.clone();
        let Some(center) = self.selection_center(&selection) else {
            return;
        };
        let own = self.only_net_labels(&selection);
        self.push_undo();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    let about = part.net_label_point().filter(|_| own).unwrap_or(center);
                    part.mirror(about.x);
                }
            }
            for id in &selection {
                ecad_core::label_place::place(page, *id);
            }
        }
    }

    pub(crate) fn toggle_fill(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let selection = self.selection.clone();
        self.push_undo();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    for item in &mut part.items {
                        if item.can_fill() {
                            item.filled = !item.filled;
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let selection = self.selection.clone();
        self.push_undo();
        if let Some(page) = self.page_mut() {
            page.parts.retain(|part| !selection.contains(&part.id));
        }
        self.selection.clear();
        self.editing = None;
    }

    // MARK: - Clipboard

    pub(crate) fn copy(&mut self, cx: &mut Context<Self>) {
        let selected: Vec<Part> = match self.drawing.pages.get(self.page_index) {
            Some(page) => page
                .parts
                .iter()
                .filter(|p| self.selection.contains(&p.id))
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        self.clipboard = selected;
        cx.notify();
    }

    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        if self.clipboard.is_empty() {
            return;
        }
        let clip = self.clipboard.clone();
        self.push_undo();
        let offset = Pt::new(GRID_PITCH, -GRID_PITCH);
        let mut ids = HashSet::new();
        let mut pasted = Vec::new();
        if let Some(page) = self.page_mut() {
            for mut part in clip {
                // Fresh ids for the copy, its grouped members, its units and
                // its explosion pieces, so nothing collides with the original.
                part.reassign_ids();
                part.move_by(offset);
                ids.insert(part.id);
                pasted.push(part.clone());
                page.parts.push(part);
            }
        }
        self.clipboard = pasted;
        self.selection = ids;
        self.editing = None;
        cx.notify();
    }

    /// The title-block field under `p`, if any.
    pub(crate) fn toggle_label(&mut self, part: Uuid, field: LabelField, cx: &mut Context<Self>) {
        self.edit(|this| {
            let mut changed = false;
            if let Some(page) = this.page_mut() {
                if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                    let visible = p.shows_label(field);
                    p.set_label(field, !visible);
                    if !visible {
                        p.sync_labels();
                    }
                    changed = true;
                }
            }
            changed
        });
        cx.notify();
    }

    /// Show part `part`'s pin numbers on the sheet if any are hidden, or
    /// hide them all.
    pub(crate) fn toggle_pin_numbers(&mut self, part: Uuid, cx: &mut Context<Self>) {
        self.edit(|this| {
            let mut changed = false;
            if let Some(page) = this.page_mut() {
                if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                    let visible = p.shows_pin_numbers();
                    p.set_pin_numbers(!visible);
                    changed = true;
                }
            }
            changed
        });
        cx.notify();
    }

    pub(crate) fn toggle_pin_names(&mut self, part: Uuid, cx: &mut Context<Self>) {
        self.edit(|this| {
            let mut changed = false;
            if let Some(page) = this.page_mut() {
                if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                    let visible = p.shows_pin_names();
                    p.set_pin_names(!visible);
                    changed = true;
                }
            }
            changed
        });
        cx.notify();
    }

    // MARK: - Parts library

    /// Place a part dropped from the library at the pointer.
    pub(crate) fn drop_library_part(
        &mut self,
        drag: &LibraryDrag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let definition = match ecad_core::document::load_part(&drag.path) {
            Ok(part) => part,
            Err(error) => {
                self.problem(format!("Could not open {}: {error:#}", drag.path.display()));
                cx.notify();
                return;
            }
        };
        let centre = library::landing_point(&self.view(), window.mouse_position());
        self.insert_library_part(&drag.rel, &definition, centre, cx);
    }

    fn insert_library_part(
        &mut self,
        rel: &str,
        definition: &Part,
        centre: Pt,
        cx: &mut Context<Self>,
    ) {
        let count = definition.unit_count();
        let (group, number) = self.next_unit_slot(rel, definition);
        let link = LibraryLink::new(rel.to_string(), centre);
        let source = if definition.units.is_empty() {
            &definition.items
        } else {
            definition.unit_items(number)
        };
        let items = source.iter().map(|item| link.apply(item)).collect();
        let mut placed = Part::new(items, definition.info.clone());
        placed.link = Some(link);
        match group {
            // Another unit of a part already on the sheet: it joins that
            // part, with the same reference, value and footprint.
            Some(group) => {
                if let Some(existing) = self
                    .drawing
                    .pages
                    .iter()
                    .flat_map(|page| page.parts.iter())
                    .find(|part| part.unit.as_ref().is_some_and(|unit| unit.group == group))
                {
                    placed.info = existing.info.clone();
                }
                placed.unit = Some(Unit {
                    group,
                    number: number as u8,
                    count: count as u8,
                    name: definition.unit_name(number),
                });
            }
            // A new physical part. For a multi-unit library part it starts
            // with unit A; the next drops add B, C… to it.
            None => {
                if count > 1 {
                    placed.unit = Some(Unit {
                        group: Uuid::new_v4(),
                        number: 1,
                        count: count as u8,
                        name: definition.unit_name(1),
                    });
                }
                let mut used = self.drawing.used_indices();
                let mut one = vec![placed];
                number_parts(&mut one, &mut used);
                placed = one.pop().unwrap();
            }
        }
        placed.sync_labels();
        let id = placed.id;
        self.push_undo();
        if let Some(page) = self.page_mut() {
            page.parts.push(placed);
            // Its labels where they're clear of what's round it.
            ecad_core::label_place::place(page, id);
        }
        self.selection.clear();
        self.selection.insert(id);
        self.put_down_wire();
        cx.notify();
    }

    /// The unit a drop of library part `rel` would place next (1 for an
    /// ordinary part), for the drag preview and the library row.
    pub(crate) fn next_unit_number(&self, rel: &str, definition: &Part) -> usize {
        self.next_unit_slot(rel, definition).1
    }

    /// Where a drop of library part `rel` goes: the physical part it joins
    /// and the unit number. `None` starts a new physical part. Multi-unit
    /// parts fill up in reference order — A, B, C… — before a new reference
    /// is started.
    fn next_unit_slot(&self, rel: &str, definition: &Part) -> (Option<Uuid>, usize) {
        struct Slot {
            index: i32,
            order: usize,
            group: Uuid,
            present: std::collections::BTreeSet<usize>,
        }
        let count = definition.unit_count();
        if count <= 1 {
            return (None, 1);
        }
        let mut slots: Vec<Slot> = Vec::new();
        for page in &self.drawing.pages {
            for part in &page.parts {
                let Some(unit) = part.unit.as_ref() else {
                    continue;
                };
                if part.link.as_ref().is_none_or(|link| link.path != rel) {
                    continue;
                }
                let index = part
                    .info
                    .as_ref()
                    .and_then(|info| info.index)
                    .unwrap_or(i32::MAX);
                match slots.iter().position(|slot| slot.group == unit.group) {
                    Some(at) => {
                        slots[at].present.insert(unit.number as usize);
                    }
                    None => {
                        let order = slots.len();
                        slots.push(Slot {
                            index,
                            order,
                            group: unit.group,
                            present: std::collections::BTreeSet::from([unit.number as usize]),
                        });
                    }
                }
            }
        }
        slots.sort_by_key(|slot| (slot.index, slot.order));
        for slot in slots {
            if slot
                .present
                .iter()
                .any(|number| *number == 0 || *number > count)
            {
                continue;
            }
            if let Some(missing) = (1..=count).find(|number| !slot.present.contains(number)) {
                return (Some(slot.group), missing);
            }
        }
        (None, 1)
    }

    /// Set the line style for new lines and shapes, and restyle the selected
    /// ones (wires, pins and text stay solid).
    pub(crate) fn set_ink_style(&mut self, style: LineStyle, cx: &mut Context<Self>) {
        self.ink_style = style;
        let selection = self.selection.clone();
        let styleable = self.drawing.pages.get(self.page_index).is_some_and(|page| {
            page.parts
                .iter()
                .filter(|part| selection.contains(&part.id))
                .any(|part| part.items.iter().any(Primitive::can_style))
        });
        if styleable {
            self.push_undo();
            if let Some(page) = self.page_mut() {
                for part in page.parts.iter_mut() {
                    if selection.contains(&part.id) {
                        for item in part.items.iter_mut().filter(|item| item.can_style()) {
                            item.line_style = style;
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn set_ink_width(&mut self, width: f64, cx: &mut Context<Self>) {
        self.ink_width = width;
        if !self.selection.is_empty() {
            let selection = self.selection.clone();
            self.push_undo();
            if let Some(page) = self.page_mut() {
                for part in page.parts.iter_mut() {
                    if selection.contains(&part.id) {
                        for item in &mut part.items {
                            item.line_width = width;
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn set_ink_color(&mut self, color: RGBA, cx: &mut Context<Self>) {
        self.ink_color = color;
        if !self.selection.is_empty() {
            let selection = self.selection.clone();
            self.push_undo();
            if let Some(page) = self.page_mut() {
                for part in page.parts.iter_mut() {
                    if selection.contains(&part.id) {
                        for item in &mut part.items {
                            item.color = color;
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn set_wire_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_laying(PrimitiveKind::Wire, on, cx);
    }

    /// The Bus tool: the wire tool laying a bus.
    pub(crate) fn set_bus_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_laying(PrimitiveKind::Bus, on, cx);
    }

    fn set_laying(&mut self, kind: PrimitiveKind, on: bool, cx: &mut Context<Self>) {
        if on {
            let line = Stroke::default();
            self.take_up(Tool::Wire { kind, line });
        } else {
            self.put_down_wire();
        }
        cx.notify();
    }

    /// Whether the wire tool is on laying `kind`.
    pub(crate) fn laying(&self, kind: PrimitiveKind) -> bool {
        matches!(self.tool, Tool::Wire { kind: laid, .. } if laid == kind)
    }

    /// A click in wire mode adds a corner. Clicking a pin, net label or wire
    /// (or the last corner again, or double-clicking) finishes the wire.
    pub(crate) fn wire_click(&mut self, p: Pt, click_count: usize, cx: &mut Context<Self>) {
        let p = self.snap_for_wire(p);
        let Tool::Wire { kind, line } = &mut self.tool else {
            return;
        };
        let kind = *kind;
        line.cursor = Some(p);
        let Some(last) = line.points.last().copied() else {
            line.points.push(p);
            cx.notify();
            return;
        };
        if click_count >= 2 || last.distance(p) < 1e-6 {
            self.finish_wire(cx);
            return;
        }
        append_route(&mut line.points, last, p);
        // A bus ends where it's finished, not on what it meets.
        if kind == PrimitiveKind::Wire && self.is_connection_point(p) {
            self.finish_wire(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn finish_wire(&mut self, cx: &mut Context<Self>) {
        let Tool::Wire { kind, line } = &mut self.tool else {
            return;
        };
        let (kind, points) = (*kind, std::mem::take(line).points);
        if points.len() >= 2 {
            self.push_undo();
            let bus = kind == PrimitiveKind::Bus;
            let mut item = Primitive::new(kind, points);
            item.color = self.ink_color;
            item.line_width = if bus {
                ecad_core::bus::WIDTH
            } else {
                self.ink_width
            };
            item.simplify_wire();
            let part = Part::new(vec![item], None);
            let id = part.id;
            if let Some(page) = self.page_mut() {
                page.parts.push(part);
                // Join it to wires it meets end to end.
                let _ = page.tidy_wires();
            }
            if bus {
                // Name it straight away: what it carries.
                self.start_edit(id, 0, cx);
                return;
            }
        }
        cx.notify();
    }

    // MARK: - Files
}
