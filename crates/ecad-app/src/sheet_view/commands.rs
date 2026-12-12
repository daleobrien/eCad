//! Carrying out toolbar commands, and whether each one is available now.

use super::draft::DraftTool;
use super::*;
use crate::focus::{focus_from, Focus, FocusInputs};
use crate::toolbar::{ToolbarContext, ToolbarItem};

/// How a toolbar item should look right now.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct ItemState {
    pub(crate) enabled: bool,
    /// Shown highlighted (a mode that is on, or a panel that is open).
    pub(crate) active: bool,
}

impl ItemState {
    const ENABLED: ItemState = ItemState {
        enabled: true,
        active: false,
    };

    fn enabled_if(enabled: bool) -> ItemState {
        ItemState {
            enabled,
            active: false,
        }
    }

    fn active_if(active: bool) -> ItemState {
        ItemState {
            enabled: true,
            active,
        }
    }
}

impl SheetView {
    /// What the editor is working on: the board while routing, while
    /// something on the board is selected or after clicking into the board;
    /// the schematic otherwise, and always when there is no board.
    pub(crate) fn focus(&self) -> Focus {
        focus_from(FocusInputs {
            has_board: self.board_ref().is_some(),
            routing: self.routing,
            drawing_pour: self.pour_drawing.is_some(),
            placing_via: self.placing_via,
            draft_tool: self.draft_tool.is_some(),
            board_selected: !self.board_selection.is_empty(),
            in_pcb: self.in_pcb,
        })
    }

    /// The PCB layout when the focus is the board; the schematic layout
    /// otherwise.
    pub(crate) fn toolbar_context(&self) -> ToolbarContext {
        match self.focus() {
            Focus::Board => ToolbarContext::Pcb,
            Focus::Schematic => ToolbarContext::Schematic,
        }
    }

    /// The focus chip's click: hand the focus to the other side. To the
    /// board it sets `in_pcb`. To the schematic it puts away whatever holds
    /// the board (routing, pour, via and footprint tools, the selection).
    pub(crate) fn toggle_focus(&mut self, cx: &mut Context<Self>) {
        match self.focus() {
            Focus::Schematic => self.in_pcb = true,
            Focus::Board => {
                self.routing = false;
                self.route_pending.clear();
                self.route_cursor = None;
                self.placing_via = false;
                self.via_cursor = None;
                self.pour_drawing = None;
                self.pour_cursor = None;
                self.keepout_drawing = false;
                self.draft_tool = None;
                self.draft_points.clear();
                self.board_selection.clear();
                self.board_pad = None;
                self.net_pick = None;
                self.board_drag = BoardDrag::Idle;
                self.in_pcb = false;
            }
        }
        cx.notify();
    }

    /// Whether `item` shows in the toolbar. While a library part or
    /// footprint is edited, its Save button saves the edit, and shows only
    /// once there is something to save.
    pub(crate) fn item_shown(&self, item: ToolbarItem) -> bool {
        match item {
            ToolbarItem::SaveFootprint | ToolbarItem::SavePart => {
                self.library_edit.is_none() || self.dirty
            }
            _ => true,
        }
    }

    /// What `item`'s tooltip says.
    pub(crate) fn item_label(&self, item: ToolbarItem) -> &'static str {
        match item {
            ToolbarItem::SaveFootprint | ToolbarItem::SavePart if self.library_edit.is_some() => {
                "Save Changes to the Library (⌘S)"
            }
            _ => item.label(),
        }
    }

    /// What `item`'s tooltip says under its name.
    pub(crate) fn item_help(&self, item: ToolbarItem) -> &'static str {
        match item {
            ToolbarItem::SaveFootprint | ToolbarItem::SavePart if self.library_edit.is_some() => {
                "Write your changes back to the library. Its copies in your drawing are \
                 redrawn from it."
            }
            _ => item.help(),
        }
    }

    pub(crate) fn item_state(&self, item: ToolbarItem) -> ItemState {
        let selected = !self.selection.is_empty();
        match item {
            ToolbarItem::ToggleLibrary => ItemState::active_if(self.show_library),
            ToolbarItem::ToggleInspector => ItemState::active_if(self.show_right),
            ToolbarItem::Select => ItemState::active_if(
                !self.wire_mode
                    && !self.no_connect_mode
                    && self.draft_tool.is_none()
                    && !self.pan_mode
                    && !self.routing
                    && self.placing.is_none(),
            ),
            ToolbarItem::Pan => ItemState::active_if(self.pan_mode),
            ToolbarItem::ZoomToFit => ItemState::active_if(self.is_fitted()),
            ToolbarItem::Place(kind @ (PrimitiveKind::Wire | PrimitiveKind::Bus)) => {
                ItemState::active_if(self.laying(kind))
            }
            ToolbarItem::Place(kind) => ItemState::active_if(self.placing == Some(kind)),
            ToolbarItem::NoConnect => ItemState::active_if(self.no_connect_mode),
            ToolbarItem::Rotate => {
                if self.toolbar_context() == ToolbarContext::Pcb {
                    ItemState::enabled_if(self.selected_placements() + self.selected_drafts() > 0)
                } else {
                    ItemState::enabled_if(selected)
                }
            }
            ToolbarItem::Flip | ToolbarItem::Fill => ItemState::enabled_if(selected),
            ToolbarItem::Group => ItemState::enabled_if(self.selection.len() > 1),
            ToolbarItem::Explode => ItemState::enabled_if(selected),
            ToolbarItem::Route => ItemState::active_if(self.routing),
            ToolbarItem::Pour => {
                ItemState::active_if(self.pour_drawing.is_some() && !self.keepout_drawing)
            }
            // While routing, drops a via at the last corner; otherwise the
            // Via tool, to drop vias by hand.
            ToolbarItem::Via if self.routing => {
                ItemState::enabled_if(!self.route_pending.is_empty())
            }
            ToolbarItem::Via => ItemState::active_if(self.placing_via),
            ToolbarItem::OtherSide => ItemState::enabled_if(self.selected_placements() > 0),
            ToolbarItem::DeleteCopper => {
                let copper = self.board_selection.len() - self.selected_placements();
                ItemState::enabled_if(copper > 0)
            }
            ToolbarItem::BoardSettings => {
                ItemState::active_if(self.show_right && self.right_tab == RightTab::Board)
            }
            ToolbarItem::Layers => ItemState::active_if(
                self.show_right && self.right_tab == RightTab::Board && self.layers_open,
            ),
            ToolbarItem::Check => {
                ItemState::active_if(self.show_right && self.right_tab == RightTab::Check)
            }
            ToolbarItem::ViewFromBelow => ItemState::active_if(self.board_from_below),
            ToolbarItem::DraftPad(kind) => {
                ItemState::active_if(self.draft_tool == Some(DraftTool::Pad(kind)))
            }
            ToolbarItem::DraftGrid => {
                ItemState::active_if(self.draft_tool == Some(DraftTool::Grid))
            }
            ToolbarItem::DraftShape(kind) => {
                ItemState::active_if(self.draft_tool == Some(DraftTool::Shape(kind)))
            }
            // Editing a library item, it saves the edit (shown once changed).
            ToolbarItem::SaveFootprint | ToolbarItem::SavePart if self.library_edit.is_some() => {
                ItemState::ENABLED
            }
            ToolbarItem::SaveFootprint => ItemState::enabled_if(self.selected_drafts() > 0),
            ToolbarItem::SavePart => ItemState::enabled_if(selected),
            _ => ItemState::ENABLED,
        }
    }

    /// How many selected board items are footprints (the rest are copper).
    fn selected_placements(&self) -> usize {
        self.board_ref().map_or(0, |board| {
            board
                .placements
                .iter()
                .filter(|p| self.board_selection.contains(&p.id))
                .count()
        })
    }

    /// Carry out `item`, if it is enabled.
    pub(crate) fn perform(&mut self, item: ToolbarItem, cx: &mut Context<Self>) {
        if !self.item_state(item).enabled {
            return;
        }
        let pcb = self.toolbar_context() == ToolbarContext::Pcb;
        if !matches!(
            item,
            ToolbarItem::LineWidth | ToolbarItem::LineStyle | ToolbarItem::Colour
        ) {
            self.toolbar_popup = None;
        }
        match item {
            ToolbarItem::ToggleLibrary => {
                self.show_library = !self.show_library;
                self.fits = true;
            }
            ToolbarItem::ToggleInspector => {
                self.show_right = !self.show_right;
                self.fits = true;
            }
            ToolbarItem::Select => {
                self.pan_mode = false;
                self.no_connect_mode = false;
                self.set_draft_tool(None, cx);
                self.cancel_placing();
                if self.routing {
                    self.toggle_routing(cx);
                }
                self.set_wire_mode(false, cx);
            }
            ToolbarItem::Pan => {
                self.cancel_placing();
                self.no_connect_mode = false;
                self.pan_mode = !self.pan_mode;
                self.set_wire_mode(false, cx);
            }
            ToolbarItem::Place(PrimitiveKind::Wire) => {
                self.pan_mode = false;
                let on = !self.laying(PrimitiveKind::Wire);
                self.set_wire_mode(on, cx);
            }
            ToolbarItem::Place(PrimitiveKind::Bus) => {
                self.pan_mode = false;
                let on = !self.laying(PrimitiveKind::Bus);
                self.set_bus_mode(on, cx);
            }
            ToolbarItem::Place(kind) => {
                self.pan_mode = false;
                self.start_placing(kind, cx);
            }
            ToolbarItem::NoConnect => {
                let on = !self.no_connect_mode;
                self.set_no_connect_mode(on, cx);
            }
            ToolbarItem::Rotate if pcb => self.rotate_board_selection(cx),
            ToolbarItem::Rotate => self.rotate_selection(std::f64::consts::FRAC_PI_2),
            ToolbarItem::Flip => self.flip_selection(),
            ToolbarItem::Fill => self.toggle_fill(),
            ToolbarItem::Group => self.group_selection(),
            ToolbarItem::Explode => self.explode_selection(),
            ToolbarItem::LineWidth => self.toggle_popup(ToolbarPopup::LineWidth),
            ToolbarItem::LineStyle => self.toggle_popup(ToolbarPopup::LineStyle),
            ToolbarItem::Colour => self.toggle_popup(ToolbarPopup::Colour),
            ToolbarItem::ZoomOut => self.zoom_by(1.0 / 1.5),
            ToolbarItem::ZoomIn => self.zoom_by(1.5),
            ToolbarItem::ZoomToFit => self.zoom_to_fit(),
            ToolbarItem::Route => self.toggle_routing(cx),
            ToolbarItem::Pour => self.toggle_pour_tool(cx),
            ToolbarItem::Via => self.via_command(cx),
            // The layer chooser handles its own clicks, one per layer.
            ToolbarItem::Layer => {}
            ToolbarItem::OtherSide => self.flip_board_selection(cx),
            ToolbarItem::DeleteCopper => self.delete_board_selection(cx),
            ToolbarItem::BoardSettings => {
                if self.show_right && self.right_tab == RightTab::Board {
                    self.show_right = false;
                } else {
                    self.show_right = true;
                    self.right_tab = RightTab::Board;
                }
                self.fits = true;
            }
            // Opening or closing the panel leaves the view's zoom and
            // position as they were.
            // The PCB panel, with its Layers card opened, or folded again.
            ToolbarItem::Layers => {
                if self.show_right && self.right_tab == RightTab::Board && self.layers_open {
                    self.layers_open = false;
                } else {
                    self.show_right = true;
                    self.right_tab = RightTab::Board;
                    self.layers_open = true;
                }
            }
            ToolbarItem::ViewFromBelow => self.toggle_view_from_below(),
            ToolbarItem::DraftPad(kind) => self.toggle_draft_tool(DraftTool::Pad(kind), cx),
            ToolbarItem::DraftGrid => self.toggle_draft_tool(DraftTool::Grid, cx),
            ToolbarItem::DraftShape(kind) => self.toggle_draft_tool(DraftTool::Shape(kind), cx),
            ToolbarItem::SaveFootprint | ToolbarItem::SavePart if self.library_edit.is_some() => {
                self.save_library_edit(cx)
            }
            ToolbarItem::SaveFootprint => self.save_footprint(cx),
            ToolbarItem::SavePart => self.save_selection_as_part(cx),
            ToolbarItem::Check => {
                if self.show_right && self.right_tab == RightTab::Check {
                    self.right_tab = self.clicked_tab();
                } else {
                    self.show_inspector_tab(RightTab::Check);
                }
                self.fits = true;
            }
        }
        cx.notify();
    }

    fn toggle_popup(&mut self, popup: ToolbarPopup) {
        self.toolbar_popup = if self.toolbar_popup == Some(popup) {
            None
        } else {
            Some(popup)
        };
    }

    /// Put the selected parts together into one part (see
    /// [`ecad_core::grouping::group`]).
    pub(crate) fn group_selection(&mut self) {
        let selection = self.selection.clone();
        let before = self.drawing.clone();
        self.push_undo();
        let page = self.page_index;
        let grouped =
            ecad_core::grouping::group(Arc::make_mut(&mut self.drawing), page, &selection);
        match grouped {
            Some(id) => self.selection = HashSet::from([id]),
            None => {
                self.undo.pop();
                self.drawing = before;
            }
        }
    }

    /// Split the selected parts into their pieces (see
    /// [`ecad_core::grouping::explode`]).
    pub(crate) fn explode_selection(&mut self) {
        let selection = self.selection.clone();
        let before = self.drawing.clone();
        self.push_undo();
        let page = self.page_index;
        let exploded =
            ecad_core::grouping::explode(Arc::make_mut(&mut self.drawing), page, &selection);
        if exploded != selection {
            self.selection = exploded;
        } else {
            self.undo.pop();
            self.drawing = before;
        }
    }
}
