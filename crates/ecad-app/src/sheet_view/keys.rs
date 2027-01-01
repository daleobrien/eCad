//! Keys on the canvas. [`SheetView::on_key`] asks each thing that may want a
//! key in turn, and the first to take it has it: what's open over the drawing
//! first, then the typing, the tool in hand, routing's cards and what's
//! selected on the board, and the sheet last.

use super::*;

/// A key pressed, as each part of `on_key` looks at it.
pub(super) struct KeyPress<'a> {
    ev: &'a KeyDownEvent,
    /// Its name, in small letters.
    key: String,
    /// Whether ⌘ (or Ctrl) is held.
    command: bool,
}

impl KeyPress<'_> {
    /// The key's name, in small letters.
    pub(super) fn key(&self) -> &str {
        &self.key
    }

    fn modifiers(&self) -> &Modifiers {
        &self.ev.keystroke.modifiers
    }
}

/// The parts below say whether they took the key. One that did has asked for
/// the window to be drawn again, if it needs to be.
impl SheetView {
    pub(crate) fn on_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let press = &KeyPress {
            ev,
            key: ev.keystroke.key.to_lowercase(),
            command: ev.keystroke.modifiers.secondary(cx),
        };

        #[cfg(target_family = "wasm")]
        if self.browser_brings(ev, cx) {
            return;
        }
        // The order is what each key does: see `input_tests.rs`.
        let taken = self.overlay_key(press, window, cx)
            || self.library_key(press, window, cx)
            || self.placing_key(press, cx)
            || self.typing_key(press, cx)
            || self.fix_key(press, cx)
            || self.drawing_tool_key(press, cx)
            || self.sketch_key(press, cx)
            || self.candidates_key(press, cx)
            || self.improve_key(press, cx)
            || self.suggestions_key(press, cx)
            || self.connections_key(press, cx)
            || self.layer_key(press, cx)
            || self.route_key(press, cx)
            || self.via_key(press, cx)
            || self.board_selection_key(press, cx)
            || self.edge_key(press, cx);
        if !taken {
            self.sheet_key(press, cx);
        }
    }

    /// What is open over the drawing: a menu, the command palette, the
    /// examples. The last two take every key.
    fn overlay_key(
        &mut self,
        press: &KeyPress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if press.key == "escape" && self.menus.close_button() {
            cx.notify();
            return true;
        }

        // While the command palette is open, keys go to it.
        if self.command_palette.is_some() {
            self.command_palette_key(press.ev, window, cx);
            return true;
        }

        if self.examples.is_some() {
            self.examples_key(press.ev, window, cx);
            return true;
        }
        false
    }

    /// The library's choices and its search box.
    fn library_key(
        &mut self,
        press: &KeyPress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // While a footprint or part is being chosen, Esc, Enter and ↑ ↓ go to it.
        if !self.library_search_focused()
            && (self.footprint_choice_key(&press.key, cx) || self.part_choice_key(&press.key, cx))
        {
            return true;
        }

        // ⌥⌘F opens (or closes) the library's search box.
        if press.command && press.modifiers().alt && press.key == "f" {
            self.toggle_library_search(window, cx);
            return true;
        }
        // While the library's search box has the typing, keys go to it.
        if self.library_search_focused() {
            self.library_search_key(press.ev, cx);
            return true;
        }
        false
    }

    /// Esc puts away the shape being placed.
    fn placing_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if press.key == "escape" && self.hand.stop_placing() {
            cx.notify();
            return true;
        }
        false
    }

    /// While editing a label, keys type into it: every one is taken.
    fn typing_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.typing.is_on() {
            match press.key.as_str() {
                "escape" => self.typing.drop_edit(),
                "enter" | "return" => {
                    self.commit_edit(cx);
                    return true;
                }
                "tab" if !press.command && self.tab_to_field(press.modifiers().shift, cx) => {
                    return true
                }
                _ => {
                    let typed = press.ev.keystroke.key_char.as_deref();
                    if let Some(text) = self.typing.text_mut() {
                        if !clipboard_key(&press.key, press.command, text, cx) {
                            text.key(&press.key, typed, key_mods(press.modifiers(), cx));
                        }
                    }
                    self.find_as_typed();
                }
            }
            self.typing.show_caret();
            cx.notify();
            return true;
        }
        false
    }

    /// A fix shown as a ghost: Return adds it, Esc leaves it.
    fn fix_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.design_check.offers_fix() && !press.command {
            match press.key.as_str() {
                "enter" | "return" => {
                    self.accept_offered_fix(cx);
                    return true;
                }
                "escape" => {
                    self.design_check.withdraw_fix();
                    cx.notify();
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// The tools that draw on the board: a text, a footprint's shape, an
    /// outline. Other keys go on.
    fn drawing_tool_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.hand.tool().is_board_text() && press.key == "escape" {
            self.toggle_board_text_tool(cx);
            return true;
        }
        if self.hand.tool().draft().is_some() && press.key == "escape" {
            self.draft_escape(cx);
            return true;
        }
        if self.hand.tool().is_outline() {
            match press.key.as_str() {
                "escape" => {
                    self.pour_escape(cx);
                    return true;
                }
                "backspace" | "delete" => {
                    self.pour_back(cx);
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Esc puts away a stroke armed or being drawn.
    fn sketch_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.routing.sketch().is_some() && press.key == "escape" {
            self.routing.put_away_sketch();
            cx.notify();
            return true;
        }
        false
    }

    /// Route's candidates: ↑ ↓ show the one before or after; Esc puts them
    /// away. Return goes on, and lays the one shown as a suggestion
    /// ([`suggestions_key`](Self::suggestions_key)).
    fn candidates_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.candidates_listed() && !self.hand.tool().is_route() && !press.command {
            match press.key.as_str() {
                "up" if self.step_candidate(-1, cx) => return true,
                "down" if self.step_candidate(1, cx) => return true,
                "escape" => {
                    self.routing.dismiss_candidates();
                    cx.notify();
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Improve: Return keeps the better board, Esc puts it away.
    fn improve_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.routing.improving().is_some() && !self.hand.tool().is_route() && !press.command {
            match press.key.as_str() {
                "enter" | "return" if self.improve_ready() => {
                    self.keep_improved(cx);
                    return true;
                }
                "escape" => {
                    self.routing.dismiss_improve();
                    cx.notify();
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Suggested routes: Return lays them all, Esc dismisses them (with ⌘ too).
    fn suggestions_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.routing.suggesting().is_some() && !self.hand.tool().is_route() {
            match press.key.as_str() {
                "enter" | "return" => {
                    self.accept_all_suggestions(cx);
                    return true;
                }
                "escape" => {
                    self.routing.dismiss_suggestions();
                    cx.notify();
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Esc lets go of the connections picked in the Connections card.
    fn connections_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if press.key == "escape" && !self.routing.picked_connections().is_empty() {
            self.routing.unpick_connections();
            // The pad the row lit, whose net Route would take instead.
            self.pcb.unpick_pad();
            cx.notify();
            return true;
        }
        false
    }

    /// Page Up works on the top copper, Page Down on the bottom.
    fn layer_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        let outer = match press.key.as_str() {
            "pageup" => Some(CopperLayer::Top),
            "pagedown" => Some(CopperLayer::Bottom),
            _ => None,
        };
        if let Some(layer) = outer.filter(|_| !press.command) {
            let there = self
                .board_ref()
                .is_some_and(|board| board.layers().contains(&layer));
            if there && self.toolbar_context() == crate::toolbar::ToolbarContext::Pcb {
                self.pick_layer(ecad_core::BoardLayer::Copper(layer), cx);
                return true;
            }
        }
        false
    }

    /// The Route tool.
    fn route_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.hand.tool().is_route() {
            match press.key.as_str() {
                "escape" => {
                    self.hand.step_back();
                    cx.notify();
                    return true;
                }
                "enter" | "return" => {
                    self.finish_route(cx);
                    return true;
                }
                "l" if !press.command => {
                    self.cycle_route_layer(cx);
                    return true;
                }
                "v" if !press.command => {
                    self.add_via(cx);
                    return true;
                }
                "tab" => {
                    self.accept_topo(cx);
                    return true;
                }
                "w" if !press.command => {
                    self.hand.put_down();
                    cx.notify();
                    return true;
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
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// The Via tool: Esc puts it away; V turns it on, on the board.
    fn via_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if self.hand.tool().is_via() && press.key == "escape" {
            self.toggle_via_tool(cx);
            return true;
        }
        if press.key == "v"
            && !press.command
            && !self.hand.tool().is_route()
            && self.toolbar_context() == crate::toolbar::ToolbarContext::Pcb
        {
            self.via_command(cx);
            return true;
        }
        false
    }

    /// What's selected on the board.
    fn board_selection_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) -> bool {
        if !self.pcb.selection().is_empty() {
            let step = if press.modifiers().alt { 0.1 } else { 0.5 };
            match press.key.as_str() {
                "escape" => {
                    self.pcb.put_down();
                    self.schematic.unpick_net();
                    cx.notify();
                    return true;
                }
                "r" if !press.command => {
                    self.rotate_board_selection(cx);
                    return true;
                }
                "left" | "right" | "up" | "down" if !press.command => {
                    let d = match press.key.as_str() {
                        "left" => Pt::new(-step, 0.0),
                        "right" => Pt::new(step, 0.0),
                        "up" => Pt::new(0.0, step),
                        _ => Pt::new(0.0, -step),
                    };
                    self.nudge_board_selection(d, cx);
                    return true;
                }
                "f" if !press.command => {
                    self.flip_board_selection(cx);
                    return true;
                }
                "delete" | "backspace" => {
                    self.delete_board_selection(cx);
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// What no other part took: the sheet, its tools and its selection.
    fn sheet_key(&mut self, press: &KeyPress, cx: &mut Context<Self>) {
        match press.key.as_str() {
            "a" if press.command => {
                if let Some(page) = self.drawing.pages.get(self.page_index) {
                    self.schematic
                        .select(page.parts.iter().map(|p| p.id).collect());
                }
            }
            "c" if press.command => {
                self.copy(cx);
            }
            "x" if press.command => {
                if self.copy(cx) {
                    self.delete_selection();
                }
            }
            "v" if press.command => self.paste(cx),
            "escape" => match self.hand.tool() {
                Tool::Wire { .. } | Tool::NoConnect => self.hand.step_back(),
                _ => {
                    self.schematic.deselect();
                    self.pcb.unpick_pad();
                    self.schematic.unpick_net();
                    self.pcb.deselect_edge();
                    self.schematic.end_drag();
                    self.viewport.fits = true;
                }
            },
            "w" if !press.command => {
                let on = !self.hand.tool().lays(PrimitiveKind::Wire);
                self.set_wire_mode(on, cx);
            }
            "b" if !press.command => {
                let on = !self.hand.tool().lays(PrimitiveKind::Bus);
                self.set_bus_mode(on, cx);
            }
            "return" | "enter" if !press.command => {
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
            "0" if !press.command => self.zoom_to_fit(),
            "r" if !press.command => self.rotate_selection(std::f64::consts::FRAC_PI_2),
            "f" if !press.command => self.flip_selection(),
            "l" if !press.command => self.toggle_fill(),
            "left" | "right" | "up" | "down" if !press.command => {
                // A drag going on has hold of the wiring.
                if self.schematic.selection().is_empty() || self.schematic.is_dragging() {
                    return;
                }
                let step = if press.modifiers().alt {
                    1.0
                } else {
                    GRID_PITCH
                };
                let d = match press.key.as_str() {
                    "left" => Pt::new(-step, 0.0),
                    "right" => Pt::new(step, 0.0),
                    "up" => Pt::new(0.0, step),
                    _ => Pt::new(0.0, -step),
                };
                self.nudge_selection(d);
            }
            "=" if !press.command => self.zoom_by(1.2),
            "-" if !press.command => self.zoom_by(1.0 / 1.2),
            _ => return,
        }
        cx.notify();
    }
}
