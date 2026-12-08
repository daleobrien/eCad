//! Canvas coordinate mapping, hit-testing and small geometry helpers.

use super::*;

impl SheetView {
    pub(super) fn model_at(&self, p: Point<Pixels>) -> Pt {
        self.view().model_at(p)
    }

    /// How the sheet maps onto the screen right now.
    pub(crate) fn view(&self) -> View {
        View {
            zoom: self.zoom,
            ox: self.ox,
            oy: self.oy,
            sheet_h: self.sheet_h,
        }
    }

    /// The part nearest `p` within picking distance; on a tie, the one drawn
    /// on top. (Nearest rather than topmost, so a net label sitting on a wire
    /// can still be picked.)
    pub(super) fn hit_test(&self, p: Pt) -> Option<Uuid> {
        if let Some(folded) = self.folded_at(p) {
            return folded.parts.first().copied();
        }
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        let hidden = self.hidden_parts();
        let mut best: Option<(Uuid, f64)> = None;
        for part in page.parts.iter().rev() {
            if hidden.contains(&part.id) {
                continue;
            }
            let d = part.distance_to(p);
            if d <= tolerance && best.is_none_or(|(_, nearest)| d < nearest) {
                best = Some((part.id, d));
            }
        }
        best.map(|(id, _)| id)
    }

    /// The field label (reference, value…) of a part near `p`, with where it
    /// sits, for dragging it on its own.
    pub(super) fn hit_label(&self, p: Pt) -> Option<(Uuid, usize, Pt)> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        let hidden = self.hidden_parts();
        page.parts.iter().rev().find_map(|part| {
            if hidden.contains(&part.id) {
                return None;
            }
            part.items.iter().enumerate().rev().find_map(|(i, item)| {
                let near = rect_contains(item.bounds(), p) || item.distance_to(p) <= tolerance;
                let at = *item.points.first()?;
                (item.field.is_some() && !item.is_hidden() && near).then_some((part.id, i, at))
            })
        })
    }

    /// The text-bearing item (label, pin or text) near `p`, for editing.
    pub(super) fn hit_editable(&self, p: Pt) -> Option<(Uuid, usize)> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        let hidden = self.hidden_parts();
        for part in page.parts.iter().rev() {
            if hidden.contains(&part.id) {
                continue;
            }
            for (i, item) in part.items.iter().enumerate().rev() {
                if item.is_hidden() {
                    continue;
                }
                if item.kind == PrimitiveKind::Bus {
                    // Its name, or the line itself.
                    let on_name = item.points.len() >= 2
                        && ecad_core::bus::name_box(&item.points, item.text.trim()).contains(p);
                    if on_name || item.distance_to(p) <= tolerance {
                        return Some((part.id, i));
                    }
                    continue;
                }
                if !matches!(
                    item.kind,
                    PrimitiveKind::Text | PrimitiveKind::NetLabel | PrimitiveKind::Pin
                ) {
                    continue;
                }
                if rect_contains(item.bounds(), p) || item.distance_to(p) <= tolerance {
                    return Some((part.id, i));
                }
            }
        }
        None
    }

    /// A control point of a selected single-primitive part near `p`.
    pub(super) fn hit_control(&self, p: Pt) -> Option<(Uuid, usize)> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        for part in page.parts.iter().rev() {
            if !self.selection.contains(&part.id) || part.items.len() != 1 {
                continue;
            }
            let item = &part.items[0];
            for (i, cp) in item.control_points().iter().enumerate() {
                if cp.distance(p) <= tolerance {
                    return Some((part.id, i));
                }
            }
        }
        None
    }

    /// The copies of blocks on this sheet shown folded (see
    /// `ecad_core::blocks::folded`).
    pub(crate) fn folded_here(&self) -> Vec<ecad_core::blocks::Folded> {
        if self.drawing.blocks.iter().all(|b| b.folded.is_empty()) {
            return Vec::new();
        }
        ecad_core::blocks::folded(&self.drawing, self.page_index)
    }

    /// The parts of folded copies, not drawn and not picked on their own.
    pub(crate) fn hidden_parts(&self) -> HashSet<Uuid> {
        self.folded_here()
            .into_iter()
            .flat_map(|f| f.parts)
            .collect()
    }

    /// The folded copy whose box is at `p`.
    pub(crate) fn folded_at(&self, p: Pt) -> Option<ecad_core::blocks::Folded> {
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        self.folded_here()
            .into_iter()
            .find(|f| rect_contains(f.bounds.inset(tolerance), p))
    }

    pub(super) fn page_mut(&mut self) -> Option<&mut Page> {
        self.dirty = true;
        let index = self.page_index;
        Arc::make_mut(&mut self.drawing).pages.get_mut(index)
    }

    pub(super) fn selection_reference(&self, selection: &HashSet<Uuid>) -> Pt {
        if let Some(page) = self.drawing.pages.get(self.page_index) {
            if let Some(part) = page.parts.iter().find(|p| selection.contains(&p.id)) {
                return part.reference_point();
            }
        }
        Pt::ORIGIN
    }

    pub(super) fn selection_center(&self, selection: &HashSet<Uuid>) -> Option<Pt> {
        let page = self.drawing.pages.get(self.page_index)?;
        let mut bounds: Option<Rect> = None;
        for part in &page.parts {
            if selection.contains(&part.id) {
                let b = part.bounds();
                bounds = Some(match bounds {
                    Some(r) => r.union(b),
                    None => b,
                });
            }
        }
        bounds.map(|r| r.center())
    }

    /// Whether everything in `selection` is a lone net label. Those turn and
    /// flip about their own attach points, so they stay on their wires.
    pub(super) fn only_net_labels(&self, selection: &HashSet<Uuid>) -> bool {
        self.drawing.pages.get(self.page_index).is_some_and(|page| {
            page.parts
                .iter()
                .filter(|part| selection.contains(&part.id))
                .all(|part| part.net_label_point().is_some())
        })
    }

    pub(super) fn title_block_hit(&self, p: Pt) -> Option<TitleField> {
        match title_cell_at(self.drawing.sheet_size, p)? {
            TitleCell::Title => Some(TitleField::Title),
            TitleCell::Revision => Some(TitleField::Revision),
            TitleCell::Date => Some(TitleField::Date),
            TitleCell::Author => Some(TitleField::Author),
            TitleCell::Company => Some(TitleField::Company),
            TitleCell::Page | TitleCell::SheetNumber => None,
        }
    }

    pub(super) fn zoom_by(&mut self, factor: f32) {
        let cx = self.viewport_w / 2.0;
        let cy = self.viewport_h / 2.0;
        self.zoom_around(point(px(cx), px(cy)), factor);
    }

    pub(super) fn zoom_around(&mut self, screen: Point<Pixels>, factor: f32) {
        let model = self.model_at(screen);
        let new_zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (new_zoom - self.zoom).abs() < 1e-6 {
            return;
        }
        let sx: f32 = screen.x.into();
        let sy: f32 = screen.y.into();
        self.zoom = new_zoom;
        self.fits = false;
        self.ox = sx - model.x as f32 * new_zoom;
        self.oy = sy - (self.sheet_h - model.y as f32) * new_zoom;
    }
}

pub(super) fn append_route(points: &mut Vec<Pt>, from: Pt, to: Pt) {
    if (from.x - to.x).abs() > 1e-6 && (from.y - to.y).abs() > 1e-6 {
        points.push(Pt::new(to.x, from.y));
    }
    points.push(to);
}

/// Straight, then 45°: the usual way tracks bend.
pub(super) fn route45(from: Pt, to: Pt) -> Vec<Pt> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let ax = dx.abs();
    let ay = dy.abs();
    if ax < 0.001 || ay < 0.001 || (ax - ay).abs() < 0.001 {
        return vec![to];
    }
    let d = ax.min(ay);
    let corner = if ax > ay {
        Pt::new(from.x + dx.signum() * (ax - d), from.y)
    } else {
        Pt::new(from.x, from.y + dy.signum() * (ay - d))
    };
    vec![corner, to]
}

pub(super) fn rect_intersects(a: Rect, b: Rect) -> bool {
    !(b.max_x() < a.x || b.x > a.max_x() || b.max_y() < a.y || b.y > a.max_y())
}

pub(super) fn rect_contains(r: Rect, p: Pt) -> bool {
    p.x >= r.x && p.x <= r.max_x() && p.y >= r.y && p.y <= r.max_y()
}

/// Ray-casting point-in-polygon test.
pub(super) fn point_in_polygon(p: Pt, poly: &[Pt]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[j];
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if p.x < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}
