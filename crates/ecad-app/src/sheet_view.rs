//! One page of a drawing on screen, with selection, moving and zoom.
//!
//! The camera is kept in screen pixels per millimetre plus the screen position
//! of the sheet's origin. Interaction is hit-tested in model millimetres so it
//! is independent of the zoom.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_core::{Drawing, Netlist, Page, Pt, Rect, GRID_PITCH};
use gpui::prelude::*;
use gpui::*;
use uuid::Uuid;

use crate::render::{paint_page, Overlay, View};

const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 64.0;
/// How close (in screen pixels) a click must be to count as hitting a part.
const PICK_PIXELS: f32 = 6.0;

enum Drag {
    Idle,
    /// Moving the selection. `reference` is the model point that snaps to the
    /// grid; `applied` is how far it has moved so far this drag.
    Move {
        start: Pt,
        reference: Pt,
        applied: Pt,
    },
    /// Rubber-band selection from `origin` to `current`.
    Band {
        origin: Pt,
        current: Pt,
        base: HashSet<Uuid>,
    },
    /// Panning the view with the middle button.
    Pan {
        start: (f32, f32),
        ox: f32,
        oy: f32,
    },
}

pub struct SheetView {
    drawing: Arc<Drawing>,
    page_index: usize,
    display_name: String,
    focus: FocusHandle,

    selection: HashSet<Uuid>,
    hover: Option<Uuid>,
    drag: Drag,

    // Camera: screen pixels per millimetre, and the screen position of the
    // sheet's (0, 0) corner.
    zoom: f32,
    ox: f32,
    oy: f32,
    sheet_h: f32,
    /// Refit to the window on the next frame.
    fits: bool,
    viewport_w: f32,
    viewport_h: f32,
}

impl SheetView {
    pub fn new(drawing: Drawing, display_name: String, cx: &mut Context<Self>) -> Self {
        Self {
            drawing: Arc::new(drawing),
            page_index: 0,
            display_name,
            focus: cx.focus_handle(),
            selection: HashSet::new(),
            hover: None,
            drag: Drag::Idle,
            zoom: 0.0,
            ox: 0.0,
            oy: 0.0,
            sheet_h: 297.0,
            fits: true,
            viewport_w: 1200.0,
            viewport_h: 800.0,
        }
    }

    // MARK: - Geometry

    fn model_at(&self, p: Point<Pixels>) -> Pt {
        let sx: f32 = p.x.into();
        let sy: f32 = p.y.into();
        let zoom = self.zoom.max(0.0001);
        Pt::new(
            ((sx - self.ox) / zoom) as f64,
            (self.sheet_h - (sy - self.oy) / zoom) as f64,
        )
    }

    fn hit_test(&self, p: Pt) -> Option<Uuid> {
        let page = self.drawing.pages.get(self.page_index)?;
        let tolerance = (PICK_PIXELS / self.zoom.max(0.0001)) as f64;
        // Later parts are drawn on top, so test them first.
        page.parts
            .iter()
            .rev()
            .find(|part| part.distance_to(p) <= tolerance)
            .map(|part| part.id)
    }

    fn page_mut(&mut self) -> Option<&mut Page> {
        let index = self.page_index;
        Arc::make_mut(&mut self.drawing).pages.get_mut(index)
    }

    fn selection_reference(&self, selection: &HashSet<Uuid>) -> Pt {
        if let Some(page) = self.drawing.pages.get(self.page_index) {
            if let Some(part) = page.parts.iter().find(|p| selection.contains(&p.id)) {
                return part.reference_point();
            }
        }
        Pt::ORIGIN
    }

    fn selection_center(&self, selection: &HashSet<Uuid>) -> Option<Pt> {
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

    // MARK: - Editing

    fn move_selection(&mut self, d: Pt) {
        let selection = self.selection.clone();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    part.move_by(d);
                }
            }
        }
    }

    fn rotate_selection(&mut self, angle: f64) {
        let selection = self.selection.clone();
        let Some(center) = self.selection_center(&selection) else {
            return;
        };
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    part.rotate(angle, center);
                }
            }
        }
    }

    fn flip_selection(&mut self) {
        let selection = self.selection.clone();
        let Some(center) = self.selection_center(&selection) else {
            return;
        };
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    part.mirror(center.x);
                }
            }
        }
    }

    fn toggle_fill(&mut self) {
        let selection = self.selection.clone();
        if let Some(page) = self.page_mut() {
            for part in page.parts.iter_mut() {
                if selection.contains(&part.id) {
                    for item in &mut part.items {
                        if item.can_fill() {
                            item.filled = !item.filled;
                        }
                    }
                }
            }
        }
    }

    fn delete_selection(&mut self) {
        let selection = self.selection.clone();
        if let Some(page) = self.page_mut() {
            page.parts.retain(|part| !selection.contains(&part.id));
        }
        self.selection.clear();
    }

    fn zoom_by(&mut self, factor: f32) {
        let cx = self.viewport_w / 2.0;
        let cy = self.viewport_h / 2.0;
        self.zoom_around(point(px(cx), px(cy)), factor);
    }

    fn zoom_around(&mut self, screen: Point<Pixels>, factor: f32) {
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

    // MARK: - Event handlers

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);
        let p = self.model_at(ev.position);
        let toggling = ev.modifiers.platform || ev.modifiers.shift;

        match ev.button {
            MouseButton::Left => {
                if let Some(id) = self.hit_test(p) {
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
                        let reference = self.selection_reference(&self.selection);
                        self.drag = Drag::Move {
                            start: p,
                            reference,
                            applied: Pt::ORIGIN,
                        };
                    }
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

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.drag, Drag::Idle) {
            Drag::Move {
                start,
                reference,
                applied,
            } => {
                let p = self.model_at(ev.position);
                let step = if ev.modifiers.alt { 1.0 } else { GRID_PITCH };
                let intended = (reference + (p - start)).snapped(step) - reference;
                let delta = intended - applied;
                if delta.x.abs() > 1e-9 || delta.y.abs() > 1e-9 {
                    self.move_selection(delta);
                }
                self.drag = Drag::Move {
                    start,
                    reference,
                    applied: intended,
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
            }
        }
    }

    fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.drag = Drag::Idle;
        cx.notify();
    }

    fn on_scroll(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let dy = match ev.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => {
                let y: f32 = p.y.into();
                y / 30.0
            }
        };
        if dy == 0.0 {
            return;
        }
        let factor = 1.1f32.powf(dy).clamp(0.5, 2.0);
        self.zoom_around(ev.position, factor);
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.to_lowercase();
        let modifiers = &ev.keystroke.modifiers;
        match key.as_str() {
            "escape" => {
                self.selection.clear();
                self.drag = Drag::Idle;
                self.fits = true;
            }
            "delete" | "backspace" => self.delete_selection(),
            "0" => self.fits = true,
            "r" => self.rotate_selection(std::f64::consts::FRAC_PI_2),
            "f" => self.flip_selection(),
            "l" => self.toggle_fill(),
            "left" | "right" | "up" | "down" => {
                let step = if modifiers.alt { 1.0 } else { GRID_PITCH };
                let d = match key.as_str() {
                    "left" => Pt::new(-step, 0.0),
                    "right" => Pt::new(step, 0.0),
                    "up" => Pt::new(0.0, step),
                    _ => Pt::new(0.0, -step),
                };
                self.move_selection(d);
            }
            "=" => self.zoom_by(1.2),
            "-" => self.zoom_by(1.0 / 1.2),
            "a" if modifiers.platform => {
                if let Some(page) = self.drawing.pages.get(self.page_index) {
                    self.selection = page.parts.iter().map(|p| p.id).collect();
                }
            }
            _ => return,
        }
        cx.notify();
    }
}

fn rect_intersects(a: Rect, b: Rect) -> bool {
    !(b.max_x() < a.x || b.x > a.max_x() || b.max_y() < a.y || b.y > a.max_y())
}

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Update the camera for the current window size.
        let vp = window.viewport_size();
        let vw: f32 = vp.width.into();
        let vh: f32 = vp.height.into();
        self.viewport_w = vw;
        self.viewport_h = vh;

        let sheet = self.drawing.sheet_size;
        self.sheet_h = sheet.1 as f32;
        if self.fits || self.zoom <= 0.0 {
            let margin = 24.0;
            let sw = (sheet.0 as f32).max(1.0);
            let sh = (sheet.1 as f32).max(1.0);
            let zoom = ((vw - 2.0 * margin) / sw)
                .min((vh - 2.0 * margin) / sh)
                .clamp(MIN_ZOOM, MAX_ZOOM);
            self.zoom = zoom;
            self.ox = (vw - sw * zoom) / 2.0;
            self.oy = (vh - sh * zoom) / 2.0;
        }
        let view = View {
            zoom: self.zoom,
            ox: self.ox,
            oy: self.oy,
            sheet_h: self.sheet_h,
        };

        let drawing = self.drawing.clone();
        let page_index = self.page_index;
        let display_name = self.display_name.clone();
        let title = drawing.title_block.clone();
        let page_count = drawing.pages.len();
        let junctions = Netlist::new(drawing.as_ref())
            .junctions
            .get(&page_index)
            .cloned()
            .unwrap_or_default();
        let band = match &self.drag {
            Drag::Band {
                origin, current, ..
            } => Some((*origin, *current)),
            _ => None,
        };
        let overlay = Overlay {
            selection: self.selection.clone(),
            hover: self.hover,
            band,
        };

        div()
            .size_full()
            .bg(rgb(0xffffff))
            .id("ecad-sheet")
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(ev, window, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(ev, window, cx)
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| this.on_mouse_up(cx)),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| this.on_mouse_up(cx)),
            )
            .on_mouse_move(
                cx.listener(|this, ev: &MouseMoveEvent, _window, cx| this.on_mouse_move(ev, cx)),
            )
            .on_scroll_wheel(
                cx.listener(|this, ev: &ScrollWheelEvent, _window, cx| this.on_scroll(ev, cx)),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _window, cx| this.on_key(ev, cx)))
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |bounds, _state, window, cx| {
                        window.paint_quad(fill(bounds, rgb(0xffffff)));
                        if let Some(page) = drawing.pages.get(page_index) {
                            paint_page(
                                &view,
                                sheet,
                                page,
                                page_index,
                                page_count,
                                title.as_ref(),
                                &display_name,
                                &junctions,
                                &overlay,
                                window,
                                cx,
                            );
                        }
                    },
                )
                .size_full(),
            )
    }
}
