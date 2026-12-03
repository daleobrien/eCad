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

    // MARK: - Text editing

    /// Start editing the text under `p`: for a pin, its number or its name,
    /// whichever was clicked nearer; otherwise the item's text.
    pub(crate) fn start_edit_at(&mut self, part: Uuid, item: usize, p: Pt, cx: &mut Context<Self>) {
        let pin = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|x| x.id == part))
            .and_then(|x| x.items.get(item))
            .and_then(|it| Some((it.number, it.pin_label_boxes()?)));
        if let Some((number, (number_box, name_box))) = pin {
            if number_box.center().distance(p) < name_box.center().distance(p) {
                self.selection = HashSet::from([part]);
                self.drag = Drag::Idle;
                self.editing = Some(EditState {
                    target: EditTarget::PinNumber { part, item },
                    buffer: TextEdit::new(number.to_string()),
                });
                cx.notify();
                return;
            }
        }
        self.start_edit(part, item, cx);
    }

    pub(crate) fn start_edit(&mut self, part: Uuid, item: usize, cx: &mut Context<Self>) {
        let buffer = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.items.get(item))
            .map(|it| it.text.clone());
        if let Some(buffer) = buffer {
            self.selection.clear();
            self.selection.insert(part);
            self.drag = Drag::Idle;
            self.wire_mode = false;
            self.pending.clear();
            self.wire_cursor = None;
            self.editing = Some(EditState {
                target: EditTarget::Item { part, item },
                buffer: TextEdit::new(buffer),
            });
            cx.notify();
        }
    }

    pub(crate) fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        if matches!(&edit.target, EditTarget::Find) {
            self.run_find(edit.buffer.text(), cx);
            return;
        }
        let buffer = edit.buffer.into_text();
        self.push_undo();
        let mut changed = false;
        match edit.target {
            EditTarget::Item { part, item } => {
                if let Some(page) = self.page_mut() {
                    if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                        let field = p.items.get(item).and_then(|it| it.field);
                        match field {
                            Some(LabelField::Reference) => {
                                if let Some((prefix, index)) = PartInfo::parse_reference(&buffer) {
                                    if let Some(info) = p.info.as_mut() {
                                        changed = info.prefix != prefix || info.index != index;
                                        info.prefix = prefix;
                                        info.index = index;
                                    }
                                }
                            }
                            Some(LabelField::Value) => {
                                if let Some(info) = p.info.as_mut() {
                                    changed = info.value != buffer;
                                    info.value = buffer.clone();
                                }
                            }
                            Some(LabelField::Name) => {
                                if let Some(info) = p.info.as_mut() {
                                    changed = info.name != buffer;
                                    info.name = buffer.clone();
                                }
                            }
                            Some(LabelField::Footprint) => {
                                if let Some(info) = p.info.as_mut() {
                                    changed = info.footprint != buffer;
                                    info.footprint = buffer.clone();
                                }
                            }
                            None => {
                                if let Some(it) = p.items.get_mut(item) {
                                    changed = it.text != buffer;
                                    it.text = buffer.clone();
                                }
                            }
                        }
                        if changed {
                            p.sync_labels();
                        }
                    }
                }
            }
            EditTarget::Field { part, field } => {
                if let Some(page) = self.page_mut() {
                    if let Some(p) = page.parts.iter_mut().find(|p| p.id == part) {
                        let value = buffer.trim().to_string();
                        if let Some(info) = p.info.as_mut() {
                            match field {
                                InspectorField::Reference => {
                                    if let Some((prefix, index)) = PartInfo::parse_reference(&value)
                                    {
                                        changed = info.prefix != prefix || info.index != index;
                                        info.prefix = prefix;
                                        info.index = index;
                                    }
                                }
                                InspectorField::Prefix => {
                                    changed = info.prefix != value;
                                    info.prefix = value;
                                }
                                InspectorField::Name => {
                                    changed = info.name != value;
                                    info.name = value;
                                }
                                InspectorField::Value => {
                                    changed = info.value != value;
                                    info.value = value;
                                }
                                InspectorField::Footprint => {
                                    changed = info.footprint != value;
                                    info.footprint = value;
                                }
                                InspectorField::Manufacturer => {
                                    changed = info.manufacturer != value;
                                    info.manufacturer = value;
                                }
                                InspectorField::Description => {
                                    changed = info.description != value;
                                    info.description = value;
                                }
                                InspectorField::Datasheet => {
                                    changed = info.datasheet != value;
                                    info.datasheet = value;
                                }
                            }
                        }
                        if changed {
                            p.sync_labels();
                        }
                    }
                }
            }
            EditTarget::PartsField(field) => {
                changed = self.commit_parts_field(field, buffer.trim());
            }
            EditTarget::TitleField(field) => {
                let value = buffer.trim().to_string();
                let current = self
                    .drawing
                    .title_block
                    .as_ref()
                    .map(|block| field.value(block).to_string())
                    .unwrap_or_default();
                if current != value {
                    let block = Arc::make_mut(&mut self.drawing)
                        .title_block
                        .get_or_insert_with(TitleBlock::default);
                    field.set(block, value);
                    changed = true;
                }
            }
            EditTarget::BoardField(field) => {
                let value = buffer.trim().parse::<f64>().ok();
                if let Some(v) = value.filter(|v| v.is_finite()) {
                    changed = match field {
                        BoardField::Scale => {
                            if v > 0.0 {
                                if let Some(board) = self.board_mut() {
                                    board.scale = v;
                                }
                                true
                            } else {
                                false
                            }
                        }
                        BoardField::Width => self.resize_board(Some(v), None),
                        BoardField::Height => self.resize_board(None, Some(v)),
                    };
                }
            }
            EditTarget::CopperField { id, field } => {
                changed = self
                    .board_mut()
                    .is_some_and(|board| field.apply(board, id, &buffer));
                if changed {
                    // A piece given its own width is a track of its own now.
                    if matches!(field, ecad_core::copper_edit::CopperField::PieceWidth(_)) {
                        self.track_piece = self
                            .track_piece
                            .map(|piece| TrackPiece { index: 0, ..piece });
                    }
                    self.tidy_board_tracks(&[id]);
                }
            }
            EditTarget::DraftField { id, field } => {
                changed = self
                    .board_mut()
                    .is_some_and(|board| field.apply(board, id, &buffer));
            }
            EditTarget::PlacementField { id, field } => {
                if let Some(board) = self.board_mut() {
                    if let Some(placement) = board.placements.iter_mut().find(|p| p.id == id) {
                        match field {
                            PlacementField::Rotation => {
                                if let Ok(deg) = buffer.trim().parse::<f64>() {
                                    placement.rotation =
                                        deg.to_radians().rem_euclid(std::f64::consts::TAU);
                                    changed = true;
                                }
                            }
                            PlacementField::X => {
                                if let Ok(v) = buffer.trim().parse::<f64>() {
                                    placement.offset.x = v;
                                    changed = true;
                                }
                            }
                            PlacementField::Y => {
                                if let Ok(v) = buffer.trim().parse::<f64>() {
                                    placement.offset.y = v;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
            EditTarget::PartLocation { part, y } => {
                changed = self.commit_part_location(part, y, &buffer);
            }
            EditTarget::Arrange { board, value } => {
                self.commit_arrange_value(board, value, buffer.trim());
            }
            EditTarget::PlacementsField(field) => {
                changed = self.commit_placements_field(field, buffer.trim());
            }
            EditTarget::PinNumber { part, item } => {
                if let Ok(number) = buffer.trim().parse::<i32>() {
                    if let Some(pin) = self
                        .page_mut()
                        .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
                        .and_then(|p| p.items.get_mut(item))
                    {
                        changed = pin.number != number;
                        pin.number = number;
                    }
                }
            }
            EditTarget::Shape { part, field } => {
                if let Some(item) = self
                    .page_mut()
                    .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
                    .and_then(|p| p.items.first_mut())
                {
                    changed = field.apply(item, &buffer);
                }
            }
            EditTarget::Find => {}
            EditTarget::PageName(index) => {
                changed = Arc::make_mut(&mut self.drawing).rename_page(index, &buffer);
            }
        }
        if !changed {
            self.undo.pop();
        }
        cx.notify();
    }

    pub(crate) fn start_field_edit(
        &mut self,
        part: Uuid,
        field: InspectorField,
        cx: &mut Context<Self>,
    ) {
        let buffer = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.info.as_ref())
            .map(|info| match field {
                InspectorField::Reference => info.reference(),
                InspectorField::Prefix => info.prefix.clone(),
                InspectorField::Name => info.name.clone(),
                InspectorField::Value => info.value.clone(),
                InspectorField::Footprint => info.footprint.clone(),
                InspectorField::Manufacturer => info.manufacturer.clone(),
                InspectorField::Description => info.description.clone(),
                InspectorField::Datasheet => info.datasheet.clone(),
            });
        if let Some(buffer) = buffer {
            self.selection.clear();
            self.selection.insert(part);
            self.drag = Drag::Idle;
            self.wire_mode = false;
            self.pending.clear();
            self.wire_cursor = None;
            self.editing = Some(EditState {
                target: EditTarget::Field { part, field },
                buffer: TextEdit::new(buffer),
            });
            cx.notify();
        }
    }

    pub(crate) fn start_title_edit(&mut self, field: TitleField, cx: &mut Context<Self>) {
        let buffer = self
            .drawing
            .title_block
            .as_ref()
            .map(|block| field.value(block).to_string())
            .unwrap_or_default();
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target: EditTarget::TitleField(field),
            buffer: TextEdit::new(buffer),
        });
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
