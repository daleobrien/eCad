//! The mini-toolbar (see [`crate::mini_toolbar`]): a row of buttons just
//! above the selection. Each button does what an existing button, key or
//! menu item does. The row hides while anything is being dragged or a tool
//! is active, and it counts as chrome, so the canvas never sees its clicks.

use super::*;
use crate::focus::Focus;
use crate::mini_toolbar::{self as mini, MiniAction, SelectionKind};
use ecad_core::copper_edit::CopperField;

/// What is selected, as ids: who made the selection a click's.
pub(crate) type MiniKey = Vec<Uuid>;

/// Where the click that made the selection landed (sheet mm), and the
/// selection it made.
type Click = (Pt, MiniKey);

/// Whether the row shows, and what it goes by.
pub(crate) struct MiniToolbar {
    /// Whether it shows over the selection, in every drawing.
    on: bool,
    /// It sits by this click while the selection is still the one that
    /// made. Selections made other ways have none.
    click: Option<Click>,
}

impl MiniToolbar {
    pub(crate) fn new() -> Self {
        Self {
            on: mini::chosen(),
            click: None,
        }
    }

    /// Show or hide it, and keep the choice.
    fn toggle(&mut self) {
        self.on = !self.on;
        mini::remember(self.on);
    }

    /// Go by `click` from now on, or by none.
    pub(super) fn by_click(&mut self, click: Option<Click>) {
        self.click = click;
    }

    /// A press that may change the selection: the click gone by until now.
    pub(super) fn take_click(&mut self) -> Option<Click> {
        self.click.take()
    }

    /// Keep it out of a test's way.
    #[cfg(test)]
    pub(super) fn hide(&mut self) {
        self.on = false;
    }
}

impl SheetView {
    /// The selected ids, in order.
    fn mini_key(&self) -> MiniKey {
        let mut ids: Vec<Uuid> = self
            .pcb
            .selection()
            .iter()
            .chain(self.schematic.selection().iter())
            .copied()
            .collect();
        ids.sort();
        ids
    }

    /// A left click at `at` (sheet mm) has been handled: if it left
    /// something selected, remember where, so the row goes by the click.
    pub(crate) fn note_mini_click(&mut self, at: Pt) {
        let key = self.mini_key();
        let click = (!key.is_empty()).then_some((at, key));
        self.mini_toolbar.by_click(click);
    }

    /// The click that made the selection, in window pixels, while the
    /// selection is still the one it made.
    fn mini_click_px(&self) -> Option<(f32, f32)> {
        let (at, key) = self.mini_toolbar.click.as_ref()?;
        if *key != self.mini_key() {
            return None;
        }
        let p = self.view().sp(*at);
        Some((p.x.into(), p.y.into()))
    }

    /// Show or hide the mini-toolbar, and keep the choice.
    pub(crate) fn toggle_mini_toolbar(&mut self, cx: &mut Context<Self>) {
        self.mini_toolbar.toggle();
        cx.notify();
    }

    /// Whether something is going on that the row would be in the way of:
    /// a drag, a tool, the command palette or a part being edited.
    fn mini_busy(&self) -> bool {
        self.schematic.is_dragging()
            || self.pcb.is_dragging()
            || self.panels.drag().is_some()
            || self.typing.is_selecting()
            || *self.hand.tool() != Tool::Select
            || self.routing.sketch().is_some()
            || self.hand.pans()
            || self.command_palette.is_some()
            || self.examples.is_some()
            || self.library_edit.is_some()
            || self.routing.job().is_some()
    }

    /// The track selected on its own, if one is.
    fn mini_track(&self) -> Option<Uuid> {
        let id = self.pcb.lone_selected()?;
        let board = self.board_ref()?;
        board.tracks.iter().any(|t| t.id == id).then_some(id)
    }

    /// The footprint selected on its own, if one is.
    pub(super) fn lone_placement(&self) -> Option<Uuid> {
        let id = self.pcb.lone_selected()?;
        let board = self.board_ref()?;
        board.placements.iter().any(|p| p.id == id).then_some(id)
    }

    /// The part on the sheet selected on its own, if one is.
    fn lone_sheet_part(&self) -> Option<&Part> {
        let id = self.schematic.lone_selected()?;
        self.drawing
            .pages
            .get(self.page_index)?
            .parts
            .iter()
            .find(|part| part.id == id)
    }

    /// What is selected, for the buttons.
    fn selection_kind(&self) -> SelectionKind {
        match self.focus() {
            Focus::Board => {
                if self.picked_pad_site().is_some() {
                    SelectionKind::PadOrRatsnest
                } else if self.mini_track().is_some() {
                    SelectionKind::Track
                } else if self.lone_placement().is_some() {
                    SelectionKind::BoardPart
                } else {
                    SelectionKind::None
                }
            }
            Focus::Schematic => match self.lone_sheet_part() {
                Some(part) if part.info.is_some() => SelectionKind::SchematicPart,
                Some(part)
                    if part.items.len() == 1 && part.items[0].kind == PrimitiveKind::Wire =>
                {
                    SelectionKind::Wire
                }
                _ => SelectionKind::None,
            },
        }
    }

    /// The area the selection covers, in sheet millimetres.
    fn mini_anchor(&self, kind: SelectionKind) -> Option<Rect> {
        match kind {
            SelectionKind::None => None,
            SelectionKind::Track | SelectionKind::BoardPart => self.board_selection_bounds(),
            SelectionKind::PadOrRatsnest => {
                let board = self.board_ref()?;
                let at = self.picked_pad_site()?.center;
                let at = crate::render::board_to_sheet(board, self.pcb.seen_from_below(), at);
                Some(Rect::new(at.x - 0.5, at.y - 0.5, 1.0, 1.0))
            }
            SelectionKind::SchematicPart | SelectionKind::Wire => self.selection_bounds(),
        }
    }

    /// Whether `action` has something to do with what is selected now.
    fn mini_available(&self, action: MiniAction) -> bool {
        match action {
            MiniAction::Reroute => match (self.mini_track(), self.board_ref()) {
                (Some(id), Some(board)) => self.reroutable(board, id).is_some(),
                _ => false,
            },
            MiniAction::ShowInSchematic => self.counterpart_part().is_some(),
            MiniAction::ShowOnBoard => self.counterpart_placement().is_some(),
            _ => true,
        }
    }

    /// The sheet and the part the footprint selected stands for.
    fn counterpart_part(&self) -> Option<(usize, Uuid, Pt)> {
        let id = self.lone_placement()?;
        let placement = self.board_ref()?.placements.iter().find(|p| p.id == id)?;
        let part = self.drawing.placement_part(placement)?;
        let page = self
            .drawing
            .pages
            .iter()
            .position(|page| page.parts.iter().any(|p| p.id == part.id))?;
        Some((page, part.id, part.bounds().center()))
    }

    /// The board's sheet and the footprint of the part selected.
    fn counterpart_placement(&self) -> Option<(usize, Uuid)> {
        let part = self.lone_sheet_part()?;
        let group = ecad_core::units::group_id(part);
        let page = self.drawing.board_page_index()?;
        let board = self.drawing.pages[page].board.as_ref()?;
        let placement = board
            .placements
            .iter()
            .find(|p| p.part == part.id || p.group == Some(group))?;
        Some((page, placement.id))
    }

    /// Where the row goes (window pixels) and its buttons, if it shows.
    fn mini_layout(&self) -> Option<(f32, f32, Vec<MiniAction>)> {
        if !self.mini_toolbar.on || self.mini_busy() {
            return None;
        }
        let kind = self.selection_kind();
        let mut actions = mini::mini_actions(kind);
        actions.retain(|a| self.mini_available(*a));
        if actions.is_empty() {
            return None;
        }
        let rect = self.mini_anchor(kind)?;
        let view = self.view();
        let top_left = view.sp(Pt::new(rect.x, rect.max_y()));
        let bottom_right = view.sp(Pt::new(rect.max_x(), rect.y));
        let selection = (
            top_left.x.into(),
            top_left.y.into(),
            bottom_right.x.into(),
            bottom_right.y.into(),
        );
        let (left, top, right, bottom) = self.panels.insets();
        let area = (
            left,
            top,
            self.viewport.width - right,
            self.viewport.height - bottom,
        );
        // A selection scrolled right out of the canvas has no row.
        if selection.2 < area.0
            || selection.0 > area.2
            || selection.3 < area.1
            || selection.1 > area.3
        {
            return None;
        }
        let size = (mini::row_width(&actions), mini::HEIGHT);
        let (x, y) = mini::place(selection, size, area, self.mini_click_px());
        Some((x, y, actions))
    }

    /// Whether a window point is over the row.
    pub(crate) fn over_mini_toolbar(&self, x: f32, y: f32) -> bool {
        self.mini_layout().is_some_and(|(left, top, actions)| {
            x >= left
                && x <= left + mini::row_width(&actions)
                && y >= top
                && y <= top + mini::HEIGHT
        })
    }

    /// The row over the canvas, if it shows.
    pub(crate) fn mini_toolbar_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (x, y, actions) = self.mini_layout()?;
        let mut row = div()
            .id("mini-toolbar")
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(mini::row_width(&actions)))
            .h(px(mini::HEIGHT))
            .px(px(mini::SPACING))
            .flex()
            .items_center()
            .gap(px(mini::SPACING))
            .bg(rgb(palette::PANEL_BG))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .rounded(px(6.0))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev: &MouseDownEvent, _window, cx| cx.stop_propagation()),
            );
        for (i, action) in actions.into_iter().enumerate() {
            let tip = action.tip();
            row = row.child(
                div()
                    .id(("mini-action", i))
                    .w(px(mini::button_width(action)))
                    .h(px(mini::HEIGHT - 6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .text_xs()
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                    .tooltip(move |_window, cx| {
                        cx.new(move |_cx| TextTooltip { text: tip.into() }).into()
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.run_mini(action, window, cx);
                        }),
                    )
                    .child(action.label()),
            );
        }
        Some(row.into_any_element())
    }

    /// Do what `action`'s own button, key or menu item does.
    fn run_mini(&mut self, action: MiniAction, window: &mut Window, cx: &mut Context<Self>) {
        let board = self.focus() == Focus::Board;
        match action {
            // Properties' Re-route button.
            MiniAction::Reroute => {
                if let Some(id) = self.mini_track() {
                    self.reroute_track(id, cx);
                }
            }
            // Properties' Width box, opened for typing.
            MiniAction::Width => {
                if let Some(id) = self.mini_track() {
                    self.show_properties_held();
                    self.take_typing(window, cx);
                    self.start_copper_edit(id, CopperField::Width, cx);
                }
            }
            // The Delete key.
            MiniAction::Delete if board => self.delete_board_selection(cx),
            MiniAction::Delete => self.delete_selection(),
            // The Connections card's Route button, for the connections
            // from the pad.
            MiniAction::Route => self.route_from_picked_pad(cx),
            // Tab while routing: start at the pad, then take the router's
            // way to the nearest pad of its net.
            MiniAction::Tab => {
                if let Some(pad) = self.picked_pad_site() {
                    self.start_route_at(pad.center, cx);
                    self.accept_topo(cx);
                }
            }
            // The R key and the toolbar's Rotate.
            MiniAction::Rotate if board => self.rotate_board_selection(cx),
            MiniAction::Rotate => self.rotate_selection(std::f64::consts::FRAC_PI_2),
            // The toolbar's Other Side.
            MiniAction::Flip => self.flip_board_selection(cx),
            MiniAction::ShowInSchematic => self.show_in_schematic(cx),
            // Edit ▸ Find and Replace.
            MiniAction::Replace => self.start_replace(window, cx),
            MiniAction::ShowOnBoard => self.show_on_board(cx),
            // The net card's name box, opened for typing.
            MiniAction::NetName => {
                if let Some(id) = self.lone_sheet_part().map(|part| part.id) {
                    self.show_properties_held();
                    self.take_typing(window, cx);
                    self.start_net_edit(id, None, cx);
                }
            }
        }
        cx.notify();
    }

    /// Put Properties out, if it's away, without the view refitting to the
    /// new space.
    fn show_properties_held(&mut self) {
        if !self.panels.properties_shown() && self.viewport.zoom > 0.0 {
            self.viewport.fits = false;
        }
        self.panels.show_properties();
    }

    /// Route the connections left from the pad picked, in turn.
    fn route_from_picked_pad(&mut self, cx: &mut Context<Self>) {
        let Some(pad) = self.picked_pad_site() else {
            return;
        };
        let from_pad: Vec<usize> = self
            .derived()
            .connections
            .list
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                (c.from.placement == pad.placement && c.from.pad == pad.index)
                    || (c.to.placement == pad.placement && c.to.pad == pad.index)
            })
            .map(|(i, _)| i)
            .collect();
        if from_pad.is_empty() {
            self.routing
                .say("Nothing left to route from this pad.".into());
            return;
        }
        self.route_connections(from_pad, cx);
    }

    /// Select the footprint's part in the schematic and look at it.
    fn show_in_schematic(&mut self, cx: &mut Context<Self>) {
        let Some((page, part, at)) = self.counterpart_part() else {
            return;
        };
        self.pcb.unpick_pad();
        self.in_pcb = false;
        self.reveal(page, at, Some(part), cx);
    }

    /// Select the part's footprint on the board and look at it.
    fn show_on_board(&mut self, cx: &mut Context<Self>) {
        let Some((page, placement)) = self.counterpart_placement() else {
            return;
        };
        if page != self.page_index {
            self.remember_page_view();
            self.page_index = page;
        }
        self.ensure_board_footprints();
        self.schematic.deselect();
        self.schematic.point_at(None);
        self.typing.drop_edit();
        self.pcb.unpick_pad();
        self.pcb.select_only(placement);
        self.in_pcb = true;
        if let Some(at) = self.board_selection_bounds().map(|r| r.center()) {
            let (screen_x, screen_y) = self.sheet_area_centre();
            self.viewport.ox = screen_x - at.x as f32 * self.viewport.zoom;
            self.viewport.oy =
                screen_y - (self.viewport.sheet_h - at.y as f32) * self.viewport.zoom;
            self.viewport.fits = false;
        }
        cx.notify();
    }
}
