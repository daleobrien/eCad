use super::*;

impl SheetView {
    pub(crate) fn set_page(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.drawing.pages.len() {
            return;
        }
        self.page_index = index;
        self.selection.clear();
        self.hover = None;
        self.editing = None;
        self.drag = Drag::Idle;
        self.pending.clear();
        self.wire_cursor = None;
        self.board_selection.clear();
        self.board_hover = None;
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
        if page < self.drawing.pages.len() {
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
        let left = if self.show_library {
            LIBRARY_WIDTH
        } else {
            24.0
        };
        let right = if self.show_right {
            INSPECTOR_WIDTH
        } else {
            24.0
        };
        let top = 92.0;
        let bottom = 44.0;
        let screen_x = left + (self.viewport_w - left - right) / 2.0;
        let screen_y = top + (self.viewport_h - top - bottom) / 2.0;
        self.ox = screen_x - point.x as f32 * self.zoom;
        self.oy = screen_y - (self.sheet_h - point.y as f32) * self.zoom;
        self.fits = false;
        self.board_selection.clear();
        self.board_hover = None;
        self.board_drag = BoardDrag::Idle;
        self.routing = false;
        self.route_pending.clear();
        self.route_cursor = None;
        cx.notify();
    }

    pub(crate) fn start_find(&mut self, cx: &mut Context<Self>) {
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target: EditTarget::Find,
            buffer: String::new(),
        });
        cx.notify();
    }

    pub(crate) fn select_and_reveal(
        &mut self,
        page: usize,
        ids: Vec<Uuid>,
        point: Pt,
        cx: &mut Context<Self>,
    ) {
        if page < self.drawing.pages.len() {
            self.page_index = page;
        }
        self.selection = ids.into_iter().collect();
        self.hover = None;
        self.editing = None;
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        let left = if self.show_library {
            LIBRARY_WIDTH
        } else {
            24.0
        };
        let right = if self.show_right {
            INSPECTOR_WIDTH
        } else {
            24.0
        };
        let top = 92.0;
        let bottom = 44.0;
        let screen_x = left + (self.viewport_w - left - right) / 2.0;
        let screen_y = top + (self.viewport_h - top - bottom) / 2.0;
        self.ox = screen_x - point.x as f32 * self.zoom;
        self.oy = screen_y - (self.sheet_h - point.y as f32) * self.zoom;
        self.fits = false;
        cx.notify();
    }

    pub(crate) fn run_find(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let upper = query.to_uppercase();

        // 1. A part by reference.
        let reference_hit: Option<(usize, Vec<Uuid>, Pt)> = {
            let mut hit = None;
            'parts: for (p, page) in self.drawing.pages.iter().enumerate() {
                for part in &page.parts {
                    let matches = part
                        .info
                        .as_ref()
                        .map(|info| info.reference().to_uppercase() == upper)
                        .unwrap_or(false);
                    if matches {
                        hit = Some((p, vec![part.id], part.reference_point()));
                        break 'parts;
                    }
                }
            }
            hit
        };
        if let Some((page, ids, point)) = reference_hit {
            self.select_and_reveal(page, ids, point, cx);
            return;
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
            if let Some((page, ids, point)) = found {
                self.select_and_reveal(page, ids, point, cx);
                return;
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
        match value_hit {
            Some((page, ids, point)) => self.select_and_reveal(page, ids, point, cx),
            None => eprintln!("find: no match for {query:?}"),
        }
    }
}
