//! The mouse on the canvas: press, move, release and scroll, and telling the
//! canvas from the panels over it. A press or a move is offered to each thing
//! that may want it in turn, and the first to take it has it. What it does on
//! the board is in `board_input.rs`, dragging on the sheet in `sheet_drag.rs`
//! and keys in `keys.rs`.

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

    /// The order is what a press does: see `input_tests.rs`.
    fn press(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Whatever the press lands on, these let go and it goes on.
        self.press_outside_menus(cx);
        let left = ev.button == MouseButton::Left;
        if left && self.click_in_place_editor(ev, window, cx) {
            return;
        }
        if self.in_chrome(ev.position) {
            return;
        }
        window.focus(&self.focus, cx);
        // What was being typed is kept, and the press goes on.
        if self.typing.is_on() {
            self.commit_edit(cx);
        }
        if left && self.placing_click(ev.position, cx) {
            return;
        }

        let p = self.model_at(ev.position);
        let toggling = ev.modifiers.secondary(cx) || ev.modifiers.shift;
        match ev.button {
            MouseButton::Left => {
                let taken = self.press_to_pan(ev, cx)
                    || self.press_board(p, ev, cx)
                    || self.press_sheet_tool(p, ev, cx)
                    || (!toggling
                        && (self.press_folded(p, ev, cx)
                            || self.double_press(p, ev, cx)
                            || self.press_handle(p, cx)));
                if !taken {
                    self.press_sheet(p, toggling, cx);
                }
            }
            MouseButton::Middle => {
                self.start_pan(ev);
                cx.notify();
            }
            _ => cx.notify(),
        }
    }

    /// A press anywhere puts the menus away, and takes the typing from the
    /// library's search box.
    fn press_outside_menus(&mut self, cx: &mut Context<Self>) {
        if self.menus.pressed_elsewhere() {
            cx.notify();
        }
        if let Some(search) = self.library.search.as_mut().filter(|s| s.focused) {
            search.focused = false;
            self.update_caret_blink(cx);
            cx.notify();
        }
    }

    /// Take hold of the view, to move it.
    fn start_pan(&mut self, ev: &MouseDownEvent) {
        let sx: f32 = ev.position.x.into();
        let sy: f32 = ev.position.y.into();
        self.schematic.begin_drag(Drag::Pan {
            start: (sx, sy),
            ox: self.viewport.ox,
            oy: self.viewport.oy,
        });
    }

    // Each of these says whether it took the press.

    /// With Pan on, a press anywhere moves the view.
    fn press_to_pan(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        if !self.hand.pans() {
            return false;
        }
        self.start_pan(ev);
        cx.notify();
        true
    }

    /// A press on the board goes to the tool in hand there, or the board
    /// itself. One off it puts down what's picked on the board, and goes on.
    fn press_board(&mut self, p: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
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
            return true;
        }
        self.pcb.pressed_elsewhere();
        false
    }

    /// The wire tool and the no-connect tool take a press on the sheet.
    fn press_sheet_tool(&mut self, p: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        if self.hand.tool().is_wire() {
            self.wire_click(p, ev.click_count, cx);
            return true;
        }
        if *self.hand.tool() == Tool::NoConnect {
            self.no_connect_click(p, cx);
            return true;
        }
        false
    }

    /// A folded block's box: picks its whole copy to move, and opens on a
    /// double-click.
    fn press_folded(&mut self, p: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(folded) = self.folded_at(p) else {
            return false;
        };
        self.click_folded(folded, p, ev.click_count, cx);
        true
    }

    /// Double-clicking a part shows its details, as in Swift; the bare sheet,
    /// the sheet's. Only on a text to type in is the press taken: on the rest
    /// it goes on.
    fn double_press(&mut self, p: Pt, ev: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        if ev.click_count < 2 {
            return false;
        }
        match self.hit_test(p) {
            Some(id) => self.schematic.select_only(id),
            None => self.schematic.deselect(),
        }
        self.panels.show_properties();
        // A free pin end: type the net to join it to.
        if let Some((part, item)) = self.free_pin_at(p) {
            self.start_pin_net(part, item, cx);
            return true;
        }
        if let Some((part, item)) = self.hit_editable(p) {
            self.start_edit_at(part, item, p, cx);
            return true;
        }
        false
    }

    /// What's dragged on its own: a selected shape's handle, a wire out of a
    /// pin, a label.
    fn press_handle(&mut self, p: Pt, cx: &mut Context<Self>) -> bool {
        if let Some((part, index)) = self.hit_control(p) {
            self.schematic.begin_drag(Drag::Control {
                part,
                index,
                recorded: false,
            });
            cx.notify();
            return true;
        }
        // Dragging out of a pin's end lays a wire to another pin.
        if let Some(from) = self.pin_end_at(p) {
            self.schematic.deselect();
            self.schematic.begin_drag(Drag::PinWire {
                from,
                way: vec![from],
            });
            cx.notify();
            return true;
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
            return true;
        }
        false
    }

    /// The rest of the sheet: a part or wire, the title block, or bare sheet.
    fn press_sheet(&mut self, p: Pt, toggling: bool, cx: &mut Context<Self>) {
        // A wire, net label or pin clicked on its own picks its net.
        self.schematic.unpick_net();
        if let Some(id) = self.hit_test(p) {
            self.press_part(id, p, toggling);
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
        cx.notify();
    }

    /// Pick part or wire `id`, and take hold of the selection with it.
    fn press_part(&mut self, id: Uuid, p: Pt, toggling: bool) {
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
    }

    /// The order is what a move does: see `input_tests.rs`.
    pub(crate) fn on_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag_in_place_editor(ev, window, cx) {
            return;
        }
        // The shape being placed follows, and the move goes on.
        self.placing_move(ev.position, cx);
        let p = self.model_at(ev.position);
        let taken = self.move_over_chrome(ev, cx)
            || self.move_board_tool(p, ev, cx)
            || self.move_over_board(p, ev, cx)
            || self.move_wire(p, cx);
        if !taken {
            self.drag_on_sheet(ev, cx);
        }
    }

    // Each of these says whether it took the move.

    /// Over the panels nothing is lit, but a drag from the sheet carries on.
    fn move_over_chrome(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if !self.schematic.is_dragging() && self.in_chrome(ev.position) {
            if self.schematic.point_at(None) {
                cx.notify();
            }
            return true;
        }
        false
    }

    /// A board tool in hand follows the pointer, on the board or off it.
    fn move_board_tool(&mut self, p: Pt, ev: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let alt = ev.modifiers.alt;
        match self.hand.tool() {
            Tool::Route(_) => self.route_move(p, alt, cx),
            Tool::Outline { .. } => self.pour_move(p, alt, cx),
            Tool::Via { .. } => self.via_move(p, alt, cx),
            Tool::BoardText { .. } => self.board_text_move(p, alt, cx),
            Tool::Draft { .. } => self.draft_move(p, alt, cx),
            _ => return false,
        }
        true
    }

    /// Over the board, or with a drag from it going. Elsewhere nothing on
    /// the board is lit, and the move goes on.
    fn move_over_board(&mut self, p: Pt, ev: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if self.pcb.is_dragging() || self.board_contains(p) {
            self.board_mouse_move(ev, cx);
            return true;
        }
        if self.pcb.point_away() {
            cx.notify();
        }
        false
    }

    /// The wire tool: where its next corner would go.
    fn move_wire(&mut self, p: Pt, cx: &mut Context<Self>) -> bool {
        if self.hand.tool().is_wire() && !self.schematic.is_dragging() {
            let cursor = self.snap_for_wire(p);
            if let Some(line) = self.hand.wire_mut() {
                line.cursor = Some(cursor);
            }
            cx.notify();
            return true;
        }
        false
    }

    pub(crate) fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.typing.end_selecting();
        self.finish_follow();
        self.finish_segment_drag();
        self.finish_pin_wire();
        self.finish_round_cutout(cx);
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
}
