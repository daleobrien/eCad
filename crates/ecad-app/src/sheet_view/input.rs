//! Mouse and keys on the canvas: press, drag, release, scroll and key
//! presses, and telling the canvas from the panels over it.

use super::*;

impl SheetView {
    pub(crate) fn in_chrome(&self, position: Point<Pixels>) -> bool {
        let x: f32 = position.x.into();
        let y: f32 = position.y.into();
        if y < TOP_CHROME || y > self.viewport.height - BOTTOM_CHROME {
            return true;
        }
        if x < ACTIVITY_BAR_WIDTH
            || (self.panels.left_shown() && x < ACTIVITY_BAR_WIDTH + LEFT_PANEL_WIDTH)
        {
            return true;
        }
        if self.panels.over_palette(x, y) || self.over_mini_toolbar(x, y) {
            return true;
        }
        if self.panels.properties_shown() && x > self.viewport.width - INSPECTOR_WIDTH {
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
        let clicked = self.mini_toolbar.take_click();
        self.press(ev, window, cx);
        // Turning a part leaves the row where it was.
        if matches!(self.pcb.drag(), BoardDrag::Turn { .. }) {
            self.mini_toolbar.by_click(clicked);
            return;
        }
        // A left click that selected something: the mini-toolbar goes by it.
        self.mini_toolbar.by_click(None);
        if ev.button == MouseButton::Left && !self.in_chrome(ev.position) {
            self.note_mini_click(self.model_at(ev.position));
        }
    }

    fn press(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.menus.pressed_elsewhere() {
            cx.notify();
        }
        // A click elsewhere takes the typing from the library's search box.
        if let Some(search) = self.library.search.as_mut().filter(|s| s.focused) {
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

        if self.typing.is_on() {
            self.commit_edit(cx);
        }

        if ev.button == MouseButton::Left && self.placing_click(ev.position, cx) {
            return;
        }

        let p = self.model_at(ev.position);

        if ev.button == MouseButton::Left && self.hand.pans() {
            let sx: f32 = ev.position.x.into();
            let sy: f32 = ev.position.y.into();
            self.schematic.begin_drag(Drag::Pan {
                start: (sx, sy),
                ox: self.viewport.ox,
                oy: self.viewport.oy,
            });
            cx.notify();
            return;
        }

        if ev.button == MouseButton::Left {
            // A turning handle may hang off the board's area.
            self.in_pcb = self.board_contains(p) || self.on_turn_handle(p);
            // Properties follow the click: the board's for the board, the
            // selection's (or the sheet's) for the rest.
            if self.in_pcb {
                match self.hand.tool() {
                    Tool::Route(_) => self.route_click(p, ev, cx),
                    Tool::Outline { .. } => self.pour_click(p, ev, cx),
                    Tool::Via { .. } => self.via_click(p, ev, cx),
                    Tool::BoardText { .. } => self.board_text_click(p, ev, cx),
                    Tool::Draft { .. } => self.draft_click(p, ev, cx),
                    _ => self.board_mouse_down(p, ev, cx),
                }
                return;
            }
            self.pcb.pressed_elsewhere();
        }

        if ev.button == MouseButton::Left && self.hand.tool().is_wire() {
            self.wire_click(p, ev.click_count, cx);
            return;
        }
        if ev.button == MouseButton::Left && *self.hand.tool() == Tool::NoConnect {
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
                        Some(id) => self.schematic.select_only(id),
                        None => self.schematic.deselect(),
                    }
                    self.panels.show_properties();
                    // A free pin end: type the net to join it to.
                    if let Some((part, item)) = self.free_pin_at(p) {
                        self.start_pin_net(part, item, cx);
                        return;
                    }
                    if let Some((part, item)) = self.hit_editable(p) {
                        self.start_edit_at(part, item, p, cx);
                        return;
                    }
                }
                if !toggling {
                    if let Some((part, index)) = self.hit_control(p) {
                        self.schematic.begin_drag(Drag::Control {
                            part,
                            index,
                            recorded: false,
                        });
                        cx.notify();
                        return;
                    }
                    // Dragging out of a pin's end lays a wire to another pin.
                    if let Some(from) = self.pin_end_at(p) {
                        self.schematic.deselect();
                        self.schematic.begin_drag(Drag::PinWire {
                            from,
                            way: vec![from],
                        });
                        cx.notify();
                        return;
                    }
                    // A part's name, value or other label drags on its own.
                    if let Some((part, item, origin)) = self.hit_label(p) {
                        self.schematic.select_only(part);
                        self.panels.show_properties();
                        self.schematic.begin_drag(Drag::Label {
                            part,
                            item,
                            start: p,
                            origin,
                            recorded: false,
                        });
                        cx.notify();
                        return;
                    }
                }
                // A wire, net label or pin clicked on its own picks its net.
                self.schematic.unpick_net();
                if let Some(id) = self.hit_test(p) {
                    if !toggling {
                        let item = self.net_item_at(id, p);
                        if self.schematic.pick_net(item) {
                            self.pcb.unpick_pad();
                        }
                    }
                    if toggling {
                        self.schematic.toggle_selected(id);
                        self.schematic.end_drag();
                    } else {
                        self.schematic.select_held(id);
                        // Clicking a part shows its details, even over a
                        // design check or with the panel put away.
                        self.panels.show_properties();
                        let reference = self.selection_reference(self.schematic.selection());
                        self.schematic.begin_drag(Drag::Move {
                            start: p,
                            reference,
                            applied: Pt::ORIGIN,
                            recorded: false,
                        });
                        // A lone wire drags the segment under the pointer.
                        if self.schematic.selection().len() == 1 {
                            if let Some(segment) = self.segment_drag_at(id, p) {
                                self.schematic.begin_drag(Drag::Segment {
                                    segment: Box::new(segment),
                                    origin: p,
                                    recorded: false,
                                });
                            }
                        }
                    }
                } else if let Some(field) = self.title_block_hit(p) {
                    // Edited in place, and alongside the sheet's details.
                    self.schematic.deselect();
                    self.start_title_edit(field, cx);
                    return;
                } else {
                    if !toggling {
                        self.schematic.deselect();
                    }
                    let base = self.schematic.selection().clone();
                    self.schematic.begin_drag(Drag::Band {
                        origin: p,
                        current: p,
                        base,
                    });
                }
            }
            MouseButton::Middle => {
                let sx: f32 = ev.position.x.into();
                let sy: f32 = ev.position.y.into();
                self.schematic.begin_drag(Drag::Pan {
                    start: (sx, sy),
                    ox: self.viewport.ox,
                    oy: self.viewport.oy,
                });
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
        if !self.schematic.is_dragging() && self.in_chrome(ev.position) {
            if self.schematic.point_at(None) {
                cx.notify();
            }
            return;
        }
        {
            let sheet = self.model_at(ev.position);
            let alt = ev.modifiers.alt;
            match self.hand.tool() {
                Tool::Route(_) => return self.route_move(sheet, alt, cx),
                Tool::Outline { .. } => return self.pour_move(sheet, alt, cx),
                Tool::Via { .. } => return self.via_move(sheet, alt, cx),
                Tool::BoardText { .. } => return self.board_text_move(sheet, alt, cx),
                Tool::Draft { .. } => return self.draft_move(sheet, alt, cx),
                _ => {}
            }
            if self.pcb.is_dragging() || self.board_contains(sheet) {
                self.board_mouse_move(ev, cx);
                return;
            }
            if self.pcb.point_away() {
                cx.notify();
            }
        }
        if self.hand.tool().is_wire() && !self.schematic.is_dragging() {
            let cursor = self.snap_for_wire(self.model_at(ev.position));
            if let Some(line) = self.hand.wire_mut() {
                line.cursor = Some(cursor);
            }
            cx.notify();
            return;
        }

        match self.schematic.take_drag() {
            Drag::PinWire { from, .. } => {
                let way = self.pin_wire_to(from, self.model_at(ev.position));
                self.schematic.drag_on(Drag::PinWire { from, way });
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
                self.schematic.drag_on(Drag::Move {
                    start,
                    reference,
                    applied: intended,
                    recorded,
                });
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
                self.schematic.drag_on(Drag::Control {
                    part,
                    index,
                    recorded: true,
                });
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
                self.schematic.drag_on(Drag::Label {
                    part,
                    item,
                    start,
                    origin,
                    recorded: true,
                });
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
                self.schematic.select(selection);
                self.schematic.drag_on(Drag::Band {
                    origin,
                    current: p,
                    base,
                });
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
                    let (width, color) = self.ink.wire();
                    if let Some(page) = self.page_mut() {
                        segment.apply(page, offset, width, color);
                    }
                }
                self.schematic.drag_on(Drag::Segment {
                    segment,
                    origin,
                    recorded,
                });
                cx.notify();
            }
            Drag::Pan { start, ox, oy } => {
                let sx: f32 = ev.position.x.into();
                let sy: f32 = ev.position.y.into();
                self.viewport.ox = ox + (sx - start.0);
                self.viewport.oy = oy + (sy - start.1);
                self.viewport.fits = false;
                self.schematic.drag_on(Drag::Pan { start, ox, oy });
                cx.notify();
            }
            Drag::Idle => {
                let p = self.model_at(ev.position);
                let hover = self.hit_test(p);
                if self.schematic.point_at(hover) {
                    cx.notify();
                }
                let lit = self.swappable_pin_at(p);
                if self.schematic.light_pins(lit) {
                    cx.notify();
                }
            }
        }
    }

    pub(crate) fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.typing.end_selecting();
        self.finish_follow();
        self.finish_segment_drag();
        self.finish_pin_wire();
        self.board_mouse_up(cx);
        self.schematic.end_drag();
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
            self.viewport.ox += dx;
            self.viewport.oy += dy;
            self.viewport.fits = false;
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

        #[cfg(target_family = "wasm")]
        if self.browser_brings(ev, cx) {
            return;
        }
        if key == "escape" && self.menus.close_button() {
            cx.notify();
            return;
        }

        // While the command palette is open, keys go to it.
        if self.command_palette.is_some() {
            self.command_palette_key(ev, window, cx);
            return;
        }

        if self.examples.is_some() {
            self.examples_key(ev, window, cx);
            return;
        }

        // While a footprint or part is being chosen, Esc, Enter and ↑ ↓ go to it.
        if !self.library_search_focused()
            && (self.footprint_choice_key(&key, cx) || self.part_choice_key(&key, cx))
        {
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

        if key == "escape" && self.hand.stop_placing() {
            cx.notify();
            return;
        }

        // While editing a label, keys type into it.
        if self.typing.is_on() {
            match key.as_str() {
                "escape" => self.typing.drop_edit(),
                "enter" | "return" => {
                    self.commit_edit(cx);
                    return;
                }
                "tab" if !command && self.tab_to_field(modifiers.shift, cx) => return,
                _ => {
                    let typed = ev.keystroke.key_char.as_deref();
                    if let Some(text) = self.typing.text_mut() {
                        if !clipboard_key(&key, command, text, cx) {
                            text.key(&key, typed, key_mods(modifiers, cx));
                        }
                    }
                    self.find_as_typed();
                }
            }
            self.typing.show_caret();
            cx.notify();
            return;
        }

        // A fix shown as a ghost: Return adds it, Esc leaves it.
        if self.design_check.offers_fix() && !command {
            match key.as_str() {
                "enter" | "return" => {
                    self.accept_offered_fix(cx);
                    return;
                }
                "escape" => {
                    self.design_check.withdraw_fix();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        if self.hand.tool().is_board_text() && key == "escape" {
            return self.toggle_board_text_tool(cx);
        }
        if self.hand.tool().draft().is_some() && key == "escape" {
            self.draft_escape(cx);
            return;
        }
        if self.hand.tool().is_outline() {
            match key.as_str() {
                "escape" => return self.pour_escape(cx),
                "backspace" | "delete" => return self.pour_back(cx),
                _ => {}
            }
        }
        // Esc puts away a stroke armed or being drawn.
        if self.routing.sketch().is_some() && key == "escape" {
            self.routing.put_away_sketch();
            cx.notify();
            return;
        }
        // Route's candidates: ↑ ↓ show the one before or after; Esc puts
        // them away (Return lays the one shown, as a suggestion below).
        if self.candidates_listed() && !self.hand.tool().is_route() && !command {
            match key.as_str() {
                "up" if self.step_candidate(-1, cx) => return,
                "down" if self.step_candidate(1, cx) => return,
                "escape" => {
                    self.routing.dismiss_candidates();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // Improve: Return keeps the better board, Esc puts it away.
        if self.routing.improving().is_some() && !self.hand.tool().is_route() && !command {
            match key.as_str() {
                "enter" | "return" if self.improve_ready() => {
                    self.keep_improved(cx);
                    return;
                }
                "escape" => {
                    self.routing.dismiss_improve();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // Suggested routes: Return lays them all, Esc dismisses them.
        if self.routing.suggesting().is_some() && !self.hand.tool().is_route() {
            match key.as_str() {
                "enter" | "return" => {
                    self.accept_all_suggestions(cx);
                    return;
                }
                "escape" => {
                    self.routing.dismiss_suggestions();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // Esc lets go of the connections picked in the Connections card.
        if key == "escape" && !self.routing.picked_connections().is_empty() {
            self.routing.unpick_connections();
            // The pad the row lit, whose net Route would take instead.
            self.pcb.unpick_pad();
            cx.notify();
            return;
        }
        // Page Up works on the top copper, Page Down on the bottom.
        let outer = match key.as_str() {
            "pageup" => Some(CopperLayer::Top),
            "pagedown" => Some(CopperLayer::Bottom),
            _ => None,
        };
        if let Some(layer) = outer.filter(|_| !command) {
            let there = self
                .board_ref()
                .is_some_and(|board| board.layers().contains(&layer));
            if there && self.toolbar_context() == crate::toolbar::ToolbarContext::Pcb {
                self.pick_layer(ecad_core::BoardLayer::Copper(layer), cx);
                return;
            }
        }
        if self.hand.tool().is_route() {
            match key.as_str() {
                "escape" => {
                    self.hand.step_back();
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
                    self.hand.put_down();
                    cx.notify();
                    return;
                }
                "backspace" | "delete" => {
                    if let Some(line) = self.hand.route_mut() {
                        line.points.pop();
                        if line.points.is_empty() {
                            line.cursor = None;
                        }
                    }
                    self.drop_stale_pushes();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // The Via tool: Esc puts it away; V turns it on, on the board.
        if self.hand.tool().is_via() && key == "escape" {
            self.toggle_via_tool(cx);
            return;
        }
        if key == "v"
            && !command
            && !self.hand.tool().is_route()
            && self.toolbar_context() == crate::toolbar::ToolbarContext::Pcb
        {
            self.via_command(cx);
            return;
        }
        if !self.pcb.selection().is_empty() {
            let step = if modifiers.alt { 0.1 } else { 0.5 };
            match key.as_str() {
                "escape" => {
                    self.pcb.put_down();
                    self.schematic.unpick_net();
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
                    self.schematic
                        .select(page.parts.iter().map(|p| p.id).collect());
                }
            }
            "c" if command => {
                self.copy(cx);
            }
            "x" if command => {
                if self.copy(cx) {
                    self.delete_selection();
                }
            }
            "v" if command => self.paste(cx),
            "escape" => match self.hand.tool() {
                Tool::Wire { .. } | Tool::NoConnect => self.hand.step_back(),
                _ => {
                    self.schematic.deselect();
                    self.pcb.unpick_pad();
                    self.schematic.unpick_net();
                    self.pcb.deselect_outline();
                    self.schematic.end_drag();
                    self.viewport.fits = true;
                }
            },
            "w" if !command => {
                let on = !self.hand.tool().lays(PrimitiveKind::Wire);
                self.set_wire_mode(on, cx);
            }
            "b" if !command => {
                let on = !self.hand.tool().lays(PrimitiveKind::Bus);
                self.set_bus_mode(on, cx);
            }
            "return" | "enter" if !command => {
                if self.hand.tool().is_wire() {
                    self.finish_wire(cx);
                } else {
                    return;
                }
            }
            "delete" | "backspace" => {
                if let Some(line) = self.hand.wire_mut() {
                    line.points.pop();
                    line.cursor = None;
                } else {
                    self.delete_selection();
                }
            }
            "0" if !command => self.zoom_to_fit(),
            "r" if !command => self.rotate_selection(std::f64::consts::FRAC_PI_2),
            "f" if !command => self.flip_selection(),
            "l" if !command => self.toggle_fill(),
            "left" | "right" | "up" | "down" if !command => {
                if self.schematic.selection().is_empty() {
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
