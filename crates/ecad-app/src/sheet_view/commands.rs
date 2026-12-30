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
            board_tool: self.tool.on_board(),
            board_selected: !self.pcb.selection.is_empty(),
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
                if self.tool.on_board() {
                    self.tool = Tool::Select;
                }
                self.pcb.selection.clear();
                self.pcb.pad = None;
                self.net_pick = None;
                self.pcb.drag = BoardDrag::Idle;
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
                self.library_edit.is_none() || self.file.dirty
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
            ToolbarItem::ToggleLibrary => ItemState::active_if(self.left_shown()),
            ToolbarItem::ToggleInspector => ItemState::active_if(self.show_right),
            ToolbarItem::Select => {
                ItemState::active_if(self.tool == Tool::Select && !self.pan_mode)
            }
            ToolbarItem::Pan => ItemState::active_if(self.pan_mode),
            ToolbarItem::ZoomToFit => ItemState::active_if(self.is_fitted()),
            ToolbarItem::Place(kind @ (PrimitiveKind::Wire | PrimitiveKind::Bus)) => {
                ItemState::active_if(self.laying(kind))
            }
            ToolbarItem::Place(kind) => ItemState::active_if(self.placing() == Some(kind)),
            ToolbarItem::NoConnect => ItemState::active_if(self.tool == Tool::NoConnect),
            ToolbarItem::Rotate => {
                if self.toolbar_context() == ToolbarContext::Pcb {
                    let loose = self.selected_drafts() + self.selected_board_texts();
                    ItemState::enabled_if(self.selected_placements() + loose > 0)
                } else {
                    ItemState::enabled_if(selected)
                }
            }
            ToolbarItem::Flip | ToolbarItem::Fill => ItemState::enabled_if(selected),
            ToolbarItem::Group => ItemState::enabled_if(self.selection.len() > 1),
            ToolbarItem::Explode => ItemState::enabled_if(selected),
            ToolbarItem::Route => ItemState::active_if(self.tool.is_route()),
            ToolbarItem::Pour => {
                ItemState::active_if(matches!(self.tool, Tool::Outline { keepout: false, .. }))
            }
            // While routing, drops a via at the last corner; otherwise the
            // Via tool, to drop vias by hand.
            ToolbarItem::Via if self.tool.is_route() => {
                ItemState::enabled_if(!self.tool.route_points().is_empty())
            }
            ToolbarItem::Via => ItemState::active_if(self.tool.is_via()),
            ToolbarItem::OtherSide => {
                ItemState::enabled_if(self.selected_placements() + self.selected_board_texts() > 0)
            }
            ToolbarItem::DeleteCopper => {
                let copper = self.pcb.selection.len() - self.selected_placements();
                ItemState::enabled_if(copper > 0)
            }
            ToolbarItem::BoardSettings => {
                ItemState::active_if(self.activity_open(Activity::Layers))
            }
            ToolbarItem::Layers => {
                ItemState::active_if(self.activity_open(Activity::Layers) && self.open.layers)
            }
            ToolbarItem::Check => ItemState::active_if(self.activity_open(Activity::Check)),
            ToolbarItem::ViewFromBelow => ItemState::active_if(self.pcb.from_below),
            // A footprint being edited keeps only its pads and drawing.
            ToolbarItem::BoardText if self.library_edit.is_some() => ItemState::enabled_if(false),
            ToolbarItem::BoardText => ItemState::active_if(self.tool.is_board_text()),
            ToolbarItem::DraftPad(kind) => {
                ItemState::active_if(self.tool.draft() == Some(DraftTool::Pad(kind)))
            }
            ToolbarItem::DraftGrid => {
                ItemState::active_if(self.tool.draft() == Some(DraftTool::Grid))
            }
            ToolbarItem::DraftShape(kind) => {
                ItemState::active_if(self.tool.draft() == Some(DraftTool::Shape(kind)))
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
                .filter(|p| self.pcb.selection.contains(&p.id))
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
            ToolbarItem::ToggleLibrary => self.toggle_left(),
            // Showing or hiding a panel keeps the zoom and the view.
            ToolbarItem::ToggleInspector => self.show_right = !self.show_right,
            ToolbarItem::Select => {
                if self.tool.is_route() {
                    self.toggle_routing(cx);
                }
                self.take_up(Tool::Select);
            }
            ToolbarItem::Pan => {
                // A tool on the board stays in hand, to go on after.
                if !self.tool.on_board() {
                    self.tool = Tool::Select;
                }
                self.pan_mode = !self.pan_mode;
            }
            ToolbarItem::Place(PrimitiveKind::Wire) => {
                let on = !self.laying(PrimitiveKind::Wire);
                self.set_wire_mode(on, cx);
            }
            ToolbarItem::Place(PrimitiveKind::Bus) => {
                let on = !self.laying(PrimitiveKind::Bus);
                self.set_bus_mode(on, cx);
            }
            ToolbarItem::Place(kind) => self.start_placing(kind, cx),
            ToolbarItem::NoConnect => {
                let on = self.tool != Tool::NoConnect;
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
                if self.left_shown() && self.activity == Activity::Layers {
                    self.show_left = false;
                } else {
                    self.open_activity(Activity::Layers);
                }
                self.viewport.fits = true;
            }
            // The Layers activity, with its Layers card opened, or folded
            // again.
            ToolbarItem::Layers => {
                if self.activity_open(Activity::Layers) && self.open.layers {
                    self.open.layers = false;
                } else {
                    self.open_activity(Activity::Layers);
                    self.open.layers = true;
                }
            }
            ToolbarItem::ViewFromBelow => self.toggle_view_from_below(),
            ToolbarItem::BoardText => self.toggle_board_text_tool(cx),
            ToolbarItem::DraftPad(kind) => self.toggle_draft_tool(DraftTool::Pad(kind), cx),
            ToolbarItem::DraftGrid => self.toggle_draft_tool(DraftTool::Grid, cx),
            ToolbarItem::DraftShape(kind) => self.toggle_draft_tool(DraftTool::Shape(kind), cx),
            ToolbarItem::SaveFootprint | ToolbarItem::SavePart if self.library_edit.is_some() => {
                self.save_library_edit(cx)
            }
            ToolbarItem::SaveFootprint => self.save_footprint(cx),
            ToolbarItem::SavePart => self.save_selection_as_part(cx),
            ToolbarItem::Check => {
                if self.left_shown() && self.activity == Activity::Check {
                    self.show_left = false;
                } else {
                    self.open_activity(Activity::Check);
                }
                self.viewport.fits = true;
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
        self.edit(|this| {
            let page = this.page_index;
            let drawing = Arc::make_mut(&mut this.drawing);
            let Some(id) = ecad_core::grouping::group(drawing, page, &selection) else {
                return false;
            };
            this.selection = HashSet::from([id]);
            true
        });
    }

    /// Split the selected parts into their pieces (see
    /// [`ecad_core::grouping::explode`]).
    pub(crate) fn explode_selection(&mut self) {
        let selection = self.selection.clone();
        self.edit(|this| {
            let page = this.page_index;
            let drawing = Arc::make_mut(&mut this.drawing);
            let pieces = ecad_core::grouping::explode(drawing, page, &selection);
            let exploded = pieces != selection;
            this.selection = pieces;
            exploded
        });
    }
}
