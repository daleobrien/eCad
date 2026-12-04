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
                part.id = Uuid::new_v4();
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
        self.push_undo();
        let mut changed = false;
        if let Some(page) = self.page_mut() {
            if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                let visible = p.shows_label(field);
                p.set_label(field, !visible);
                if !visible {
                    p.sync_labels();
                }
                changed = true;
            }
        }
        if !changed {
            self.undo.pop();
        }
        cx.notify();
    }

    /// Show part `part`'s pin numbers on the sheet if any are hidden, or
    /// hide them all.
    pub(crate) fn toggle_pin_numbers(&mut self, part: Uuid, cx: &mut Context<Self>) {
        self.push_undo();
        let mut changed = false;
        if let Some(page) = self.page_mut() {
            if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                let visible = p.shows_pin_numbers();
                p.set_pin_numbers(!visible);
                changed = true;
            }
        }
        if !changed {
            self.undo.pop();
        }
        cx.notify();
    }

    pub(crate) fn toggle_pin_names(&mut self, part: Uuid, cx: &mut Context<Self>) {
        self.push_undo();
        let mut changed = false;
        if let Some(page) = self.page_mut() {
            if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                let visible = p.shows_pin_names();
                p.set_pin_names(!visible);
                changed = true;
            }
        }
        if !changed {
            self.undo.pop();
        }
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
                eprintln!("could not load {}: {error:#}", drag.path.display());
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
        let link = LibraryLink::new(rel.to_string(), centre);
        let items = definition
            .items
            .iter()
            .map(|item| link.apply(item))
            .collect();
        let mut placed = Part::new(items, definition.info.clone());
        placed.link = Some(link);
        let mut used = self.drawing.used_indices();
        let mut one = vec![placed];
        number_parts(&mut one, &mut used);
        let mut placed = one.pop().unwrap();
        placed.sync_labels();
        let id = placed.id;
        self.push_undo();
        if let Some(page) = self.page_mut() {
            page.parts.push(placed);
        }
        self.selection.clear();
        self.selection.insert(id);
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        cx.notify();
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
        if on {
            self.cancel_placing();
            self.no_connect_mode = false;
        }
        self.wire_mode = on;
        self.pending.clear();
        self.wire_cursor = None;
        cx.notify();
    }

    pub(crate) fn annotate(&mut self, cx: &mut Context<Self>) {
        let mut used = self.drawing.used_indices();
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        let mut changed = false;
        for page in &mut drawing.pages {
            let before: Vec<Option<i32>> = page
                .parts
                .iter()
                .map(|part| part.info.as_ref().and_then(|info| info.index))
                .collect();
            number_parts(&mut page.parts, &mut used);
            let after: Vec<Option<i32>> = page
                .parts
                .iter()
                .map(|part| part.info.as_ref().and_then(|info| info.index))
                .collect();
            if before != after {
                changed = true;
            }
        }
        if !changed {
            self.undo.pop();
        }
        cx.notify();
    }

    /// A click in wire mode adds a corner. Clicking a pin, net label or wire
    /// (or the last corner again, or double-clicking) finishes the wire.
    pub(crate) fn wire_click(&mut self, p: Pt, click_count: usize, cx: &mut Context<Self>) {
        let p = self.snap_for_wire(p);
        self.wire_cursor = Some(p);
        let Some(last) = self.pending.last().copied() else {
            self.pending.push(p);
            cx.notify();
            return;
        };
        if click_count >= 2 || last.distance(p) < 1e-6 {
            self.finish_wire(cx);
            return;
        }
        append_route(&mut self.pending, last, p);
        if self.is_connection_point(p) {
            self.finish_wire(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn finish_wire(&mut self, cx: &mut Context<Self>) {
        if self.pending.len() >= 2 {
            self.push_undo();
            let mut item = Primitive::new(PrimitiveKind::Wire, self.pending.clone());
            item.color = self.ink_color;
            item.line_width = self.ink_width;
            item.simplify_wire();
            let part = Part::new(vec![item], None);
            if let Some(page) = self.page_mut() {
                page.parts.push(part);
                // Join it to wires it meets end to end.
                let _ = page.tidy_wires();
            }
        }
        self.pending.clear();
        self.wire_cursor = None;
        cx.notify();
    }

    // MARK: - Files
}
