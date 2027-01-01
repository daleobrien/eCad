//! In-place text editing: starting an edit on the canvas or in the
//! inspector, and the commit that writes each kind of field back into the
//! drawing.

use super::*;

impl SheetView {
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
                self.schematic.select_only(part);
                self.schematic.end_drag();
                self.typing.begin(
                    EditTarget::PinNumber { part, item },
                    TextEdit::new(number.to_string()),
                );
                cx.notify();
                return;
            }
        }
        self.start_edit(part, item, cx);
    }

    pub(crate) fn start_edit(&mut self, part: Uuid, item: usize, cx: &mut Context<Self>) {
        // A unit's reference label reads "U3B", but what's edited is the
        // reference its units share: "U3".
        let buffer = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| {
                let it = p.items.get(item)?;
                match (it.field, p.info.as_ref()) {
                    (Some(LabelField::Reference), Some(info)) => Some(info.reference()),
                    _ => Some(it.text.clone()),
                }
            });
        if let Some(buffer) = buffer {
            self.schematic.select_only(part);
            self.schematic.end_drag();
            self.hand.put_down_wire();
            self.typing
                .begin(EditTarget::Item { part, item }, TextEdit::new(buffer));
            cx.notify();
        }
    }

    pub(crate) fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.typing.take_edit() else {
            return;
        };
        if matches!(&edit.target, EditTarget::Find) {
            self.run_find(edit.buffer.text(), cx);
            return;
        }
        if let EditTarget::Replace(which) = edit.target {
            // A setting, not a change to the drawing: no undo entry.
            self.commit_replace_text(which, edit.buffer.into_text());
            cx.notify();
            return;
        }
        let buffer = edit.buffer.into_text();
        let offered = self.design_check.offered_for();
        let changed = self.edit(|this| {
            match edit.target {
                EditTarget::Item { part, item } => this.commit_item_text(part, item, &buffer),
                EditTarget::Field { part, field } => {
                    this.commit_inspector_field(part, field, buffer.trim())
                }
                EditTarget::PartsField(field) => this.commit_parts_field(field, buffer.trim()),
                EditTarget::TitleField(field) => this.commit_title_field(field, buffer.trim()),
                EditTarget::BoardField(field) => this.commit_board_field(field, buffer.trim()),
                EditTarget::CopperField { id, field } => {
                    this.commit_copper_field(id, field, &buffer)
                }
                EditTarget::BoardText { id, field } => this
                    .board_mut()
                    .is_some_and(|board| field.apply(board, id, &buffer)),
                EditTarget::DraftField { id, field } => this.commit_draft_field(id, field, &buffer),
                EditTarget::PlacementField { id, field } => {
                    this.commit_placement_field(id, field, buffer.trim())
                }
                EditTarget::PartLocation { part, y } => this.commit_part_location(part, y, &buffer),
                EditTarget::Arrange { board, value } => {
                    // A setting, not a change to the drawing: no undo entry.
                    this.commit_arrange_value(board, value, buffer.trim());
                    false
                }
                EditTarget::PlacementsField(field) => {
                    this.commit_placements_field(field, buffer.trim())
                }
                EditTarget::PinNumber { part, item } => {
                    this.commit_pin_number(part, item, buffer.trim())
                }
                EditTarget::Shape { part, field } => this.commit_shape_field(part, field, &buffer),
                EditTarget::Find | EditTarget::Replace(_) => false,
                EditTarget::NetName { part } => this.commit_net_name(part, buffer.trim()),
                EditTarget::NetValue { part, field } => {
                    this.commit_net_value(part, field, buffer.trim())
                }
                target @ (EditTarget::RuleNet { .. }
                | EditTarget::RuleClass { .. }
                | EditTarget::FabLimit(_)) => this.commit_rule_value(target, buffer.trim()),
                target @ (EditTarget::Supply { .. }
                | EditTarget::PartField { .. }
                | EditTarget::PinCurrent { .. }) => this.commit_part_extra(target, buffer.trim()),
                EditTarget::PageName(index) => {
                    Arc::make_mut(&mut this.drawing).rename_page(index, &buffer)
                }
                EditTarget::Waiver => this.commit_waiver(&buffer),
                EditTarget::Facts { part } => this.commit_facts(part, &buffer),
                EditTarget::Pour { zone, field } => {
                    this.commit_pour_field(zone, field, buffer.trim())
                }
                EditTarget::CutoutName(id) => this.commit_cutout_name(id, buffer.trim()),
                EditTarget::Edge { edge, field } => this.commit_edge_field(edge, field, &buffer),
                EditTarget::KeepoutName(id) => this.commit_keepout_name(id, buffer.trim()),
                target @ (EditTarget::BlockSetting { .. } | EditTarget::BlockChoice { .. }) => {
                    this.commit_block_text(target, buffer.trim())
                }
                target @ (EditTarget::VariantName | EditTarget::VariantValue { .. }) => {
                    this.commit_variant_text(target, buffer.trim())
                }
                EditTarget::PinNet { part, item } => this.commit_pin_net(part, item, buffer.trim()),
            }
        });
        // The change put away a fix that was shown.
        if let Some(key) = offered.filter(|_| changed) {
            self.offer_fix_again(&key);
        }
        cx.notify();
    }

    /// Write an item's edited text back: into its label's field, or the
    /// item's own text. A label's field is the part's details, which the
    /// units of a multi-unit part share, so they all take the change.
    fn commit_item_text(&mut self, part: Uuid, item: usize, buffer: &str) -> bool {
        let Some(p) = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
        else {
            return false;
        };
        let Some(field) = p.items.get(item).and_then(|it| it.field) else {
            let Some(it) = self
                .page_mut()
                .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
                .and_then(|p| p.items.get_mut(item))
            else {
                return false;
            };
            if it.text.as_str() == buffer {
                return false;
            }
            let old = std::mem::replace(&mut it.text, buffer.to_string());
            let renamed = (it.kind == PrimitiveKind::NetLabel).then_some(old);
            // The last label of a net renamed: its properties go with it.
            if let Some(old) = renamed.filter(|old| !self.drawing.has_net_label(old.trim())) {
                Arc::make_mut(&mut self.drawing).rename_net_props(old.trim(), buffer.trim());
            }
            return true;
        };
        let field = match field {
            LabelField::Reference => InspectorField::Reference,
            LabelField::Value => InspectorField::Value,
            LabelField::Name => InspectorField::Name,
            LabelField::Footprint => InspectorField::Footprint,
        };
        // Typed with the unit's letter ("U4B")? The letter isn't part of the
        // shared reference.
        let value = match (field, p.unit.as_ref()) {
            (InspectorField::Reference, Some(unit)) => {
                let label = unit.label();
                buffer
                    .trim()
                    .strip_suffix(label.as_str())
                    .filter(|rest| PartInfo::parse_reference(buffer).is_none() && !rest.is_empty())
                    .unwrap_or(buffer.trim())
                    .to_string()
            }
            (InspectorField::Reference, None) => buffer.trim().to_string(),
            _ => buffer.to_string(),
        };
        self.commit_inspector_field(part, field, &value)
    }

    /// Write a field of one part's details back into its [`PartInfo`]. The units
    /// of a multi-unit part share their details, so they all take the change.
    fn commit_inspector_field(&mut self, part: Uuid, field: InspectorField, value: &str) -> bool {
        let Some(group) = ecad_core::units::group_of(&self.drawing, part) else {
            return false;
        };
        let groups = HashSet::from([group]);
        Arc::make_mut(&mut self.drawing).set_info_field(&groups, field, value)
    }

    /// Write a title-block field, making a title block if there is none.
    fn commit_title_field(&mut self, field: TitleField, value: &str) -> bool {
        let current = self
            .drawing
            .title_block
            .as_ref()
            .map(|block| field.value(block).to_string())
            .unwrap_or_default();
        if current.as_str() == value {
            return false;
        }
        let block = Arc::make_mut(&mut self.drawing)
            .title_block
            .get_or_insert_with(TitleBlock::default);
        field.set(block, value.to_string());
        true
    }

    /// Write the board's scale, width or height.
    fn commit_board_field(&mut self, field: BoardField, value: &str) -> bool {
        let Some(value) = value.parse::<f64>().ok().filter(|v| v.is_finite()) else {
            return false;
        };
        match field {
            BoardField::Scale => {
                if value > 0.0 {
                    if let Some(board) = self.board_mut() {
                        board.scale = value;
                    }
                    true
                } else {
                    false
                }
            }
            BoardField::Width => self.resize_board(Some(value), None),
            BoardField::Height => self.resize_board(None, Some(value)),
        }
    }

    /// Write a via's or track's number, tidying the tracks it belongs to.
    fn commit_copper_field(
        &mut self,
        id: Uuid,
        field: ecad_core::copper_edit::CopperField,
        buffer: &str,
    ) -> bool {
        let changed = self
            .board_mut()
            .is_some_and(|board| field.apply(board, id, buffer));
        if changed {
            // A piece given its own width is a track of its own now.
            if matches!(field, ecad_core::copper_edit::CopperField::PieceWidth(_)) {
                self.pcb.piece_split_off();
            }
            self.tidy_board_tracks(&[id]);
        }
        changed
    }

    /// Write a draft pad's or drawing's number.
    fn commit_draft_field(
        &mut self,
        id: Uuid,
        field: ecad_core::draft_edit::DraftField,
        buffer: &str,
    ) -> bool {
        self.board_mut()
            .is_some_and(|board| field.apply(board, id, buffer))
    }

    /// Write a footprint placement's rotation or position.
    fn commit_placement_field(&mut self, id: Uuid, field: PlacementField, value: &str) -> bool {
        let mut changed = false;
        if let Some(board) = self.board_mut() {
            if let Some(placement) = board.placements.iter_mut().find(|p| p.id == id) {
                match field {
                    PlacementField::Rotation => {
                        if let Ok(degrees) = value.parse::<f64>() {
                            placement.rotation =
                                degrees.to_radians().rem_euclid(std::f64::consts::TAU);
                            changed = true;
                        }
                    }
                    PlacementField::X => {
                        if let Ok(x) = value.parse::<f64>() {
                            placement.offset.x = x;
                            changed = true;
                        }
                    }
                    PlacementField::Y => {
                        if let Ok(y) = value.parse::<f64>() {
                            placement.offset.y = y;
                            changed = true;
                        }
                    }
                }
            }
        }
        changed
    }

    /// Write a pin's number.
    fn commit_pin_number(&mut self, part: Uuid, item: usize, value: &str) -> bool {
        let Ok(number) = value.parse::<i32>() else {
            return false;
        };
        if let Some(pin) = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
            .and_then(|p| p.items.get_mut(item))
        {
            let changed = pin.number != number;
            pin.number = number;
            return changed;
        }
        false
    }

    /// Write a drawn item's shape field.
    fn commit_shape_field(&mut self, part: Uuid, field: ShapeField, buffer: &str) -> bool {
        if let Some(item) = self
            .page_mut()
            .and_then(|page| page.parts.iter_mut().find(|p| p.id == part))
            .and_then(|p| p.items.first_mut())
        {
            return field.apply(item, buffer);
        }
        false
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
            .map(|info| field.get(info));
        if let Some(buffer) = buffer {
            self.schematic.select_only(part);
            self.schematic.end_drag();
            self.hand.put_down_wire();
            self.typing
                .begin(EditTarget::Field { part, field }, TextEdit::new(buffer));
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
        self.schematic.end_drag();
        self.hand.put_down_wire();
        self.typing
            .begin(EditTarget::TitleField(field), TextEdit::new(buffer));
        cx.notify();
    }
}
