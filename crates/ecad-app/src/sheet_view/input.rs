//! Mouse and keys on the canvas: press, drag, release, scroll and key
//! presses, and telling the canvas from the panels over it.

use super::*;

impl SheetView {
    pub(crate) fn in_chrome(&self, position: Point<Pixels>) -> bool {
        let x: f32 = position.x.into();
        let y: f32 = position.y.into();
        if y < TOP_CHROME || y > self.viewport_h - BOTTOM_CHROME {
            return true;
        }
        if x < ACTIVITY_BAR_WIDTH
            || (self.left_shown() && x < ACTIVITY_BAR_WIDTH + LEFT_PANEL_WIDTH)
        {
            return true;
        }
        if self.over_palette(x, y) || self.over_mini_toolbar(x, y) {
            return true;
        }
        if self.show_right && x > self.viewport_w - INSPECTOR_WIDTH {
            return true;
        }
        false
    }

    pub(crate) fn on_mouse_down(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.press(ev, window, cx);
        // A left click that selected something: the mini-toolbar goes by it.
        self.mini_click = None;
        if ev.button == MouseButton::Left && !self.in_chrome(ev.position) {
            self.note_mini_click(self.model_at(ev.position));
        }
    }

    fn press(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.toolbar_popup.take().is_some() || self.page_menu.take().is_some() {
            cx.notify();
        }
        // A click elsewhere takes the typing from the library's search box.
        if let Some(search) = self.library_search.as_mut().filter(|s| s.focused) {
            search.focused = false;
            self.update_caret_blink(cx);
            cx.notify();
        }
        if ev.button == MouseButton::Left && self.click_in_place_editor(ev, window, cx) {
            return;
        }
        if self.in_chrome(ev.position) {
            return;
        }
        window.focus(&self.focus, cx);

        if self.editing.is_some() {
            self.commit_edit(cx);
        }

        if ev.button == MouseButton::Left && self.placing_click(ev.position, cx) {
            return;
        }

        let p = self.model_at(ev.position);

        if ev.button == MouseButton::Left && self.pan_mode {
            let sx: f32 = ev.position.x.into();
            let sy: f32 = ev.position.y.into();
            self.drag = Drag::Pan {
                start: (sx, sy),
                ox: self.ox,
                oy: self.oy,
            };
            cx.notify();
            return;
        }

        if ev.button == MouseButton::Left {
            self.in_pcb = self.board_contains(p);
            // Properties follow the click: the board's for the board, the
            // selection's (or the sheet's) for the rest.
            if self.in_pcb {
                if self.routing {
                    self.route_click(p, ev, cx);
                } else if self.pour_drawing.is_some() {
                    self.pour_click(p, ev, cx);
                } else if self.placing_via {
                    self.via_click(p, ev, cx);
                } else if self.draft_tool.is_some() {
                    self.draft_click(p, ev, cx);
                } else {
                    self.board_mouse_down(p, ev, cx);
                }
                return;
            }
            self.outline_selected = false;
            if !self.board_selection.is_empty() || !matches!(self.board_drag, BoardDrag::Idle) {
                self.board_selection.clear();
                self.board_drag = BoardDrag::Idle;
                self.board_pad = None;
            }
        }

        if ev.button == MouseButton::Left && self.wire_mode {
            self.wire_click(p, ev.click_count, cx);
            return;
        }
        if ev.button == MouseButton::Left && self.no_connect_mode {
            self.no_connect_click(p, cx);
            return;
        }

        let toggling = ev.modifiers.secondary(cx) || ev.modifiers.shift;

        // A folded block's box: picks its whole copy to move, and opens
        // on a double-click.
        if ev.button == MouseButton::Left && !toggling {
            if let Some(folded) = self.folded_at(p) {
                self.click_folded(folded, p, ev.click_count, cx);
                return;
            }
        }

        match ev.button {
            MouseButton::Left => {
                if !toggling && ev.click_count >= 2 {
                    // Double-clicking a part shows its details, as in Swift.
                    // Double-clicking the bare sheet shows the sheet's.
                    match self.hit_test(p) {
                        Some(id) => self.selection = HashSet::from([id]),
                        None => self.selection.clear(),
                    }
                    self.show_properties();
                    // A free pin end: type the net to join it to.
                    if let Some((part, item)) = self.free_pin_at(p) {
                        self.start_pin_net(part, item, true, cx);
                        return;
                    }
                    if let Some((part, item)) = self.hit_editable(p) {
                        self.start_edit_at(part, item, p, cx);
                        return;
                    }
                }
                if !toggling {
                    if let Some((part, index)) = self.hit_control(p) {
                        self.drag = Drag::Control {
                            part,
                            index,
                            recorded: false,
                        };
                        cx.notify();
                        return;
                    }
                    // Dragging out of a pin's end lays a wire to another pin.
                    if let Some(from) = self.pin_end_at(p) {
                        self.selection.clear();
                        self.drag = Drag::PinWire {
                            from,
                            way: vec![from],
                        };
                        cx.notify();
                        return;
                    }
                    // A part's name, value or other label drags on its own.
                    if let Some((part, item, origin)) = self.hit_label(p) {
                        self.selection = HashSet::from([part]);
                        self.show_properties();
                        self.drag = Drag::Label {
                            part,
                            item,
                            start: p,
                            origin,
                            recorded: false,
                        };
                        cx.notify();
                        return;
                    }
                }
                // A wire, net label or pin clicked on its own picks its net.
                self.net_pick = None;
                if let Some(id) = self.hit_test(p) {
                    if !toggling {
                        self.net_pick = self.net_item_at(id, p);
                        if self.net_pick.is_some() {
                            self.board_pad = None;
                        }
                    }
                    if toggling {
                        if !self.selection.remove(&id) {
                            self.selection.insert(id);
                        }
                        self.drag = Drag::Idle;
                    } else {
                        if !self.selection.contains(&id) {
                            self.selection.clear();
                            self.selection.insert(id);
                        }
                        // Clicking a part shows its details, even over a
                        // design check or with the panel put away.
                        self.show_properties();
                        let reference = self.selection_reference(&self.selection);
                        self.drag = Drag::Move {
                            start: p,
                            reference,
                            applied: Pt::ORIGIN,
                            recorded: false,
                        };
                        // A lone wire drags the segment under the pointer.
                        if self.selection.len() == 1 {
                            if let Some(segment) = self.segment_drag_at(id, p) {
                                self.drag = Drag::Segment {
                                    segment: Box::new(segment),
                                    origin: p,
                                    recorded: false,
                                };
                            }
                        }
                    }
                } else if let Some(field) = self.title_block_hit(p) {
                    // Edited in place, and alongside the sheet's details.
                    self.selection.clear();
                    self.start_title_edit(field, cx);
                    return;
                } else {
                    if !toggling {
                        self.selection.clear();
                    }
                    let base = self.selection.clone();
                    self.drag = Drag::Band {
                        origin: p,
                        current: p,
                        base,
                    };
                }
            }
            MouseButton::Middle => {
                let sx: f32 = ev.position.x.into();
                let sy: f32 = ev.position.y.into();
                self.drag = Drag::Pan {
                    start: (sx, sy),
                    ox: self.ox,
                    oy: self.oy,
                };
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn on_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag_in_place_editor(ev, window, cx) {
            return;
        }
        self.placing_move(ev.position, cx);
        if matches!(self.drag, Drag::Idle) && self.in_chrome(ev.position) {
            if self.hover.take().is_some() {
                cx.notify();
            }
            return;
        }
        {
            let sheet = self.model_at(ev.position);
            if self.routing {
                if let Some(bp) = self.board_point(sheet) {
                    self.route_cursor = Some(self.route_snap(bp, ev.modifiers.alt));
                    cx.notify();
                }
                return;
            }
            if self.pour_drawing.is_some() {
                self.pour_move(sheet, ev.modifiers.alt, cx);
                return;
            }
            if self.placing_via {
                self.via_move(sheet, ev.modifiers.alt, cx);
                return;
            }
            if self.draft_tool.is_some() {
                self.draft_move(sheet, ev.modifiers.alt, cx);
                return;
            }
            if !matches!(self.board_drag, BoardDrag::Idle) || self.board_contains(sheet) {
                self.board_mouse_move(ev, cx);
                return;
            }
            if self.board_hover.take().is_some() || std::mem::take(&mut self.outline_hover) {
                cx.notify();
            }
        }
        if self.wire_mode && matches!(self.drag, Drag::Idle) {
            self.wire_cursor = Some(self.snap_for_wire(self.model_at(ev.position)));
            cx.notify();
            return;
        }

        match std::mem::replace(&mut self.drag, Drag::Idle) {
            Drag::PinWire { from, .. } => {
                let way = self.pin_wire_to(from, self.model_at(ev.position));
                self.drag = Drag::PinWire { from, way };
                cx.notify();
            }
            Drag::Move {
                start,
                reference,
                applied,
                recorded,
            } => {
                let p = self.model_at(ev.position);
                let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
                let intended = (reference + (p - start)).snapped(step) - reference;
                let delta = intended - applied;
                let mut recorded = recorded;
                if delta.x.abs() > 1e-9 || delta.y.abs() > 1e-9 {
                    if !recorded {
                        self.push_undo();
                        self.begin_follow();
                        recorded = true;
                    }
                    self.drag_selection(delta);
                }
                self.drag = Drag::Move {
                    start,
                    reference,
                    applied: intended,
                    recorded,
                };
                cx.notify();
            }
            Drag::Control {
                part,
                index,
                recorded,
            } => {
                let p = self.model_at(ev.position);
                let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
                if !recorded {
                    self.push_undo();
                    // A laid wire shaped by hand stays where it's put.
                    self.unlay(part);
                }
                if let Some(page) = self.page_mut() {
                    if let Some(found) = page.parts.iter_mut().find(|x| x.id == part) {
                        if let Some(item) = found.items.first_mut() {
                            let target = if item.snaps_control_point(index) {
                                p.snapped(step)
                            } else {
                                p
                            };
                            item.move_control_point(index, target);
                        }
                    }
                }
                self.drag = Drag::Control {
                    part,
                    index,
                    recorded: true,
                };
                cx.notify();
            }
            Drag::Label {
                part,
                item,
                start,
                origin,
                recorded,
            } => {
                // Labels move in 1 mm steps (⌥ for free), not by the grid.
                let p = self.model_at(ev.position);
                let mut to = origin + (p - start);
                if !ev.modifiers.alt {
                    to = to.snapped(1.0);
                }
                if !recorded {
                    self.push_undo();
                }
                if let Some(label) = self
                    .page_mut()
                    .and_then(|page| page.parts.iter_mut().find(|x| x.id == part))
                    .and_then(|found| found.items.get_mut(item))
                {
                    let d = to - label.points.first().copied().unwrap_or(to);
                    label.move_by(d);
                }
                self.drag = Drag::Label {
                    part,
                    item,
                    start,
                    origin,
                    recorded: true,
                };
                cx.notify();
            }
            Drag::Band { origin, base, .. } => {
                let p = self.model_at(ev.position);
                let rect = Rect::from_corners(origin, p);
                let mut selection = base.clone();
                if let Some(page) = self.drawing.pages.get(self.page_index) {
                    for part in &page.parts {
                        if rect_intersects(rect, part.bounds()) {
                            selection.insert(part.id);
                        }
                    }
                }
                self.selection = selection;
                self.drag = Drag::Band {
                    origin,
                    current: p,
                    base,
                };
                cx.notify();
            }
            Drag::Segment {
                mut segment,
                origin,
                recorded,
            } => {
                let raw = self.model_at(ev.position) - origin;
                let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
                let offset = Pt::new((raw.x / step).round() * step, (raw.y / step).round() * step);
                let mut recorded = recorded;
                if !recorded && (offset.x.abs() > 1e-9 || offset.y.abs() > 1e-9) {
                    self.push_undo();
                    self.unlay(segment.wire);
                    recorded = true;
                }
                if recorded {
                    let (width, color) = (self.ink_width, self.ink_color);
                    if let Some(page) = self.page_mut() {
                        segment.apply(page, offset, width, color);
                    }
                }
                self.drag = Drag::Segment {
                    segment,
                    origin,
                    recorded,
                };
                cx.notify();
            }
            Drag::Pan { start, ox, oy } => {
                let sx: f32 = ev.position.x.into();
                let sy: f32 = ev.position.y.into();
                self.ox = ox + (sx - start.0);
                self.oy = oy + (sy - start.1);
                self.fits = false;
                self.drag = Drag::Pan { start, ox, oy };
                cx.notify();
            }
            Drag::Idle => {
                let p = self.model_at(ev.position);
                let hover = self.hit_test(p);
                if hover != self.hover {
                    self.hover = hover;
                    cx.notify();
                }
                let lit = self.swappable_pin_at(p);
                if lit != self.pin_lit {
                    self.pin_lit = lit;
                    cx.notify();
                }
            }
        }
    }

    pub(crate) fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.text_drag = false;
        self.finish_follow();
        self.finish_segment_drag();
        self.finish_pin_wire();
        self.board_mouse_up(cx);
        self.drag = Drag::Idle;
        cx.notify();
    }

    pub(crate) fn on_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        if self.in_chrome(ev.position) {
            return;
        }
        let (dx, dy) = match ev.delta {
            ScrollDelta::Lines(p) => (p.x * 20.0, p.y * 20.0),
            ScrollDelta::Pixels(p) => {
                let x: f32 = p.x.into();
                let y: f32 = p.y.into();
                (x, y)
            }
        };
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        if ev.modifiers.secondary(cx) {
            let factor = 1.1f32.powf(dy / 30.0).clamp(0.5, 2.0);
            self.zoom_around(ev.position, factor);
        } else {
            self.ox += dx;
            self.oy += dy;
            self.fits = false;
        }
        cx.notify();
    }

    pub(crate) fn on_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = ev.keystroke.key.to_lowercase();
        let modifiers = &ev.keystroke.modifiers;
        let command = modifiers.secondary(cx);

        // While the command palette is open, keys go to it.
        if self.command_palette.is_some() {
            self.command_palette_key(ev, window, cx);
            return;
        }

        // While a footprint is being chosen, Esc, Enter and ↑ ↓ go to it.
        if !self.library_search_focused() && self.footprint_choice_key(&key, cx) {
            return;
        }

        // ⌥⌘F opens (or closes) the library's search box.
        if command && modifiers.alt && key == "f" {
            self.toggle_library_search(window, cx);
            return;
        }
        // While the library's search box has the typing, keys go to it.
        if self.library_search_focused() {
            self.library_search_key(ev, cx);
            return;
        }

        if key == "escape" && self.cancel_placing() {
            cx.notify();
            return;
        }

        // While editing a label, keys type into it.
        if self.editing.is_some() {
            match key.as_str() {
                "escape" => self.editing = None,
                "enter" | "return" => {
                    self.commit_edit(cx);
                    return;
                }
                "tab" if !command && self.tab_to_field(modifiers.shift, cx) => return,
                _ => {
                    let typed = ev.keystroke.key_char.as_deref();
                    if let Some(edit) = self.editing.as_mut() {
                        if !clipboard_key(&key, command, &mut edit.buffer, cx) {
                            edit.buffer.key(&key, typed, key_mods(modifiers, cx));
                        }
                    }
                    self.find_as_typed();
                }
            }
            self.caret_on = true;
            cx.notify();
            return;
        }

        // A fix shown as a ghost: Return adds it, Esc leaves it.
        if self.offered_fix.is_some() && !command {
            match key.as_str() {
                "enter" | "return" => {
                    self.accept_offered_fix(cx);
                    return;
                }
                "escape" => {
                    self.offered_fix = None;
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        if self.draft_tool.is_some() && key == "escape" {
            self.draft_escape(cx);
            return;
        }
        if self.pour_drawing.is_some() {
            match key.as_str() {
                "escape" => return self.pour_escape(cx),
                "backspace" | "delete" => return self.pour_back(cx),
                _ => {}
            }
        }
        // Esc puts away a stroke armed or being drawn.
        if self.sketch.is_some() && key == "escape" {
            self.sketch = None;
            self.lay_note = None;
            cx.notify();
            return;
        }
        // Route's candidates: ↑ ↓ show the one before or after; Esc puts
        // them away (Return lays the one shown, as a suggestion below).
        if self.candidates_listed() && !self.routing && !command {
            match key.as_str() {
                "up" if self.step_candidate(-1, cx) => return,
                "down" if self.step_candidate(1, cx) => return,
                "escape" => {
                    self.dismiss_candidates();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // Improve: Return keeps the better board, Esc puts it away.
        if self.improving.is_some() && !self.routing && !command {
            match key.as_str() {
                "enter" | "return" if self.improve_ready() => {
                    self.keep_improved(cx);
                    return;
                }
                "escape" => {
                    self.dismiss_improve();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // Suggested routes: Return lays them all, Esc dismisses them.
        if self.suggesting.is_some() && !self.routing {
            match key.as_str() {
                "enter" | "return" => {
                    self.accept_all_suggestions(cx);
                    return;
                }
                "escape" => {
                    self.dismiss_suggestions();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // Esc lets go of the connections picked in the Connections card.
        if key == "escape" && !self.picked_connections.is_empty() {
            self.picked_connections.clear();
            // The pad the row lit, whose net Route would take instead.
            self.board_pad = None;
            cx.notify();
            return;
        }
        if self.routing {
            match key.as_str() {
                "escape" => {
                    if !self.route_pending.is_empty() {
                        self.route_pending.clear();
                        self.route_cursor = None;
                    } else {
                        self.routing = false;
                    }
                    cx.notify();
                    return;
                }
                "enter" | "return" => {
                    self.finish_route(cx);
                    return;
                }
                "l" if !command => {
                    self.cycle_route_layer(cx);
                    return;
                }
                "v" if !command => {
                    self.add_via(cx);
                    return;
                }
                "tab" => {
                    self.accept_topo(cx);
                    return;
                }
                "w" if !command => {
                    self.routing = false;
                    self.route_pending.clear();
                    self.route_cursor = None;
                    cx.notify();
                    return;
                }
                "backspace" | "delete" => {
                    self.route_pending.pop();
                    self.drop_stale_pushes();
                    if self.route_pending.is_empty() {
                        self.route_cursor = None;
                    }
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // The Via tool: Esc puts it away; V turns it on, on the board.
        if self.placing_via && key == "escape" {
            self.toggle_via_tool(cx);
            return;
        }
        if key == "v"
            && !command
            && !self.routing
            && self.toolbar_context() == crate::toolbar::ToolbarContext::Pcb
        {
            self.via_command(cx);
            return;
        }
        if !self.board_selection.is_empty() {
            let step = if modifiers.alt { 0.1 } else { 0.5 };
            match key.as_str() {
                "escape" => {
                    self.board_selection.clear();
                    self.board_pad = None;
                    self.net_pick = None;
                    self.board_drag = BoardDrag::Idle;
                    cx.notify();
                    return;
                }
                "r" if !command => {
                    self.rotate_board_selection(cx);
                    return;
                }
                "left" | "right" | "up" | "down" if !command => {
                    let d = match key.as_str() {
                        "left" => Pt::new(-step, 0.0),
                        "right" => Pt::new(step, 0.0),
                        "up" => Pt::new(0.0, step),
                        _ => Pt::new(0.0, -step),
                    };
                    self.nudge_board_selection(d, cx);
                    return;
                }
                "f" if !command => {
                    self.flip_board_selection(cx);
                    return;
                }
                "delete" | "backspace" => {
                    self.delete_board_selection(cx);
                    return;
                }
                _ => {}
            }
        }
        match key.as_str() {
            "a" if command => {
                if let Some(page) = self.drawing.pages.get(self.page_index) {
                    self.selection = page.parts.iter().map(|p| p.id).collect();
                }
            }
            "c" if command => self.copy(cx),
            "x" if command => {
                self.copy(cx);
                self.delete_selection();
            }
            "v" if command => self.paste(cx),
            "escape" => {
                if self.no_connect_mode {
                    self.no_connect_mode = false;
                } else if self.wire_mode {
                    if !self.pending.is_empty() {
                        self.pending.clear();
                        self.wire_cursor = None;
                    } else {
                        self.wire_mode = false;
                    }
                } else {
                    self.selection.clear();
                    self.board_pad = None;
                    self.net_pick = None;
                    self.outline_selected = false;
                    self.drag = Drag::Idle;
                    self.fits = true;
                }
            }
            "w" if !command => {
                self.cancel_placing();
                self.wire_mode = !self.laying(PrimitiveKind::Wire);
                self.wire_kind = PrimitiveKind::Wire;
                self.pending.clear();
                self.wire_cursor = None;
            }
            "b" if !command => {
                self.cancel_placing();
                self.wire_mode = !self.laying(PrimitiveKind::Bus);
                self.wire_kind = PrimitiveKind::Bus;
                self.pending.clear();
                self.wire_cursor = None;
            }
            "return" | "enter" if !command => {
                if self.wire_mode {
                    self.finish_wire(cx);
                } else {
                    return;
                }
            }
            "delete" | "backspace" => {
                if self.wire_mode {
                    self.pending.pop();
                    self.wire_cursor = None;
                } else {
                    self.delete_selection();
                }
            }
            "0" if !command => self.zoom_to_fit(),
            "r" if !command => self.rotate_selection(std::f64::consts::FRAC_PI_2),
            "f" if !command => self.flip_selection(),
            "l" if !command => self.toggle_fill(),
            "left" | "right" | "up" | "down" if !command => {
                if self.selection.is_empty() {
                    return;
                }
                let step = if modifiers.alt { 1.0 } else { GRID_PITCH };
                let d = match key.as_str() {
                    "left" => Pt::new(-step, 0.0),
                    "right" => Pt::new(step, 0.0),
                    "up" => Pt::new(0.0, step),
                    _ => Pt::new(0.0, -step),
                };
                self.push_undo();
                self.move_selection(d);
            }
            "=" if !command => self.zoom_by(1.2),
            "-" if !command => self.zoom_by(1.0 / 1.2),
            _ => return,
        }
        cx.notify();
    }
}
