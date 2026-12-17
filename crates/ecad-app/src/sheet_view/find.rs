//! Moving between sheets and Find: typing a search, showing each hit and
//! selecting it.

use super::*;

impl SheetView {
    /// Show sheet `index`, keeping the zoom and pan of the one being left.
    pub(crate) fn set_page(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.drawing.pages.len() {
            return;
        }
        self.remember_page_view();
        self.open_page(index, cx);
    }

    /// Show sheet `index` at its own zoom and pan, without saving the view
    /// of the sheet shown before (because the sheets have just changed).
    pub(crate) fn open_page(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.drawing.pages.len() {
            return;
        }
        self.page_index = index;
        self.recall_page_view();
        self.selection.clear();
        self.hover = None;
        self.editing = None;
        self.drag = Drag::Idle;
        self.pending.clear();
        self.wire_cursor = None;
        self.board_selection.clear();
        self.board_hover = None;
        self.outline_selected = false;
        self.board_drag = BoardDrag::Idle;
        self.routing = false;
        self.route_pending.clear();
        self.route_cursor = None;
        cx.notify();
    }

    pub(crate) fn reveal(
        &mut self,
        page: usize,
        point: Pt,
        part: Option<Uuid>,
        cx: &mut Context<Self>,
    ) {
        if page < self.drawing.pages.len() && page != self.page_index {
            self.remember_page_view();
            self.page_index = page;
        }
        self.selection.clear();
        if let Some(id) = part {
            self.selection.insert(id);
        }
        self.hover = None;
        self.editing = None;
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        let (screen_x, screen_y) = self.sheet_area_centre();
        self.ox = screen_x - point.x as f32 * self.zoom;
        self.oy = screen_y - (self.sheet_h - point.y as f32) * self.zoom;
        self.fits = false;
        self.board_selection.clear();
        self.board_hover = None;
        self.outline_selected = false;
        self.board_drag = BoardDrag::Idle;
        self.routing = false;
        self.route_pending.clear();
        self.route_cursor = None;
        cx.notify();
    }

    /// Open the find box, with the typing in it.
    pub(crate) fn start_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_typing(window, cx);
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target: EditTarget::Find,
            buffer: TextEdit::default(),
        });
        self.caret_on = true;
        self.update_caret_blink(cx);
        cx.notify();
    }

    /// Give the sheet the keyboard, from the library's search box or
    /// anything else, so a box opened from a menu or shortcut can be typed
    /// into straight away.
    pub(crate) fn take_typing(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(search) = self.library_search.as_mut() {
            search.focused = false;
        }
        window.focus(&self.focus, cx);
    }

    /// While the find box is being typed into: show what it matches as soon
    /// as it matches, keeping the box open.
    pub(crate) fn find_as_typed(&mut self) {
        let Some(query) = self
            .editing
            .as_ref()
            .filter(|edit| edit.target == EditTarget::Find)
            .map(|edit| edit.buffer.text().to_string())
        else {
            return;
        };
        if let Some((page, ids, point)) = self.find_hit(&query) {
            self.show_found(page, ids, point);
        }
    }

    pub(crate) fn select_and_reveal(
        &mut self,
        page: usize,
        ids: Vec<Uuid>,
        point: Pt,
        cx: &mut Context<Self>,
    ) {
        self.editing = None;
        self.show_found(page, ids, point);
        cx.notify();
    }

    /// Select `ids` on sheet `page` and centre `point`, leaving any typing
    /// going on.
    fn show_found(&mut self, page: usize, ids: Vec<Uuid>, point: Pt) {
        if page < self.drawing.pages.len() && page != self.page_index {
            self.remember_page_view();
            self.page_index = page;
        }
        self.selection = ids.into_iter().collect();
        self.hover = None;
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        let (screen_x, screen_y) = self.sheet_area_centre();
        self.ox = screen_x - point.x as f32 * self.zoom;
        self.oy = screen_y - (self.sheet_h - point.y as f32) * self.zoom;
        self.fits = false;
    }

    pub(crate) fn run_find(&mut self, query: &str, cx: &mut Context<Self>) {
        match self.find_hit(query) {
            Some((page, ids, point)) => self.select_and_reveal(page, ids, point, cx),
            None => {
                self.editing = None;
                cx.notify();
            }
        }
    }

    /// What `query` finds, first of: a part by reference, a net by name,
    /// then parts by value or name. The sheet, the parts to select and where
    /// to look.
    fn find_hit(&self, query: &str) -> Option<(usize, Vec<Uuid>, Pt)> {
        let query = query.trim();
        if query.is_empty() {
            return None;
        }
        let upper = query.to_uppercase();

        // 1. A part by reference.
        let reference_hit: Option<(usize, Vec<Uuid>, Pt)> = {
            let mut hit = None;
            'parts: for (p, page) in self.drawing.pages.iter().enumerate() {
                for part in &page.parts {
                    let unit_match =
                        part.info.is_some() && part.reference_text().to_uppercase() == upper;
                    let reference_match = part
                        .info
                        .as_ref()
                        .map(|info| info.reference().to_uppercase() == upper)
                        .unwrap_or(false);
                    if unit_match {
                        hit = Some((p, vec![part.id], part.reference_point()));
                        break 'parts;
                    }
                    if reference_match && hit.is_none() {
                        hit = Some((p, vec![part.id], part.reference_point()));
                    }
                }
            }
            hit
        };
        if reference_hit.is_some() {
            return reference_hit;
        }

        // 2. A net by name.
        let netlist = Netlist::new(self.drawing.as_ref());
        if let Some(net) = netlist
            .nets
            .iter()
            .find(|n| n.name.eq_ignore_ascii_case(query))
        {
            let refs: Vec<ItemRef> = net
                .wires
                .iter()
                .chain(&net.labels)
                .chain(&net.pins)
                .copied()
                .collect();
            let mut found: Option<(usize, Vec<Uuid>, Pt)> = None;
            'pages: for (p, page) in self.drawing.pages.iter().enumerate() {
                let mut ids: Vec<Uuid> = Vec::new();
                let mut point: Option<Pt> = None;
                for r in &refs {
                    if let Some(part) = page.parts.iter().find(|part| part.id == r.part) {
                        if !ids.contains(&part.id) {
                            ids.push(part.id);
                        }
                        if point.is_none() {
                            if let Some(item) = part.items.get(r.item) {
                                point = item.points.first().copied();
                            }
                        }
                    }
                }
                if !ids.is_empty() {
                    found = Some((p, ids, point.unwrap_or(Pt::ORIGIN)));
                    break 'pages;
                }
            }
            if found.is_some() {
                return found;
            }
        }

        // 3. Parts by value or name.
        let value_hit: Option<(usize, Vec<Uuid>, Pt)> = {
            let mut hit = None;
            'vals: for (p, page) in self.drawing.pages.iter().enumerate() {
                let mut ids: Vec<Uuid> = Vec::new();
                let mut point: Option<Pt> = None;
                for part in &page.parts {
                    if let Some(info) = &part.info {
                        if info.value.eq_ignore_ascii_case(query)
                            || info.name.eq_ignore_ascii_case(query)
                        {
                            ids.push(part.id);
                            if point.is_none() {
                                point = Some(part.reference_point());
                            }
                        }
                    }
                }
                if !ids.is_empty() {
                    hit = Some((p, ids, point.unwrap_or(Pt::ORIGIN)));
                    break 'vals;
                }
            }
            hit
        };
        value_hit
    }
}
