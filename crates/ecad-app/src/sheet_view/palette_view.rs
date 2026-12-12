//! Floating palettes (see [`crate::palettes`]): activities torn off the
//! left panel, drawn over the canvas with a header (`:: NAME [–][↓][×]`),
//! their body and a resize corner. Dragging the header moves one;
//! dropping it on the left panel or activity bar docks it again. While a
//! palette is dragged a sheet over the whole window takes the pointer, so
//! the canvas never sees the drag.

use super::activity_bar::badge_dot;
use super::*;
use crate::activity::{Activity, ALL};
use crate::palettes::{self, Place};
use crate::workspace;

/// The resize corner's size.
const GRIP: f32 = 14.0;
/// A parked tab's height, and the gap around the row.
const TAB_H: f32 = 22.0;
const TAB_GAP: f32 = 6.0;

impl SheetView {
    /// Whether the left panel is showing: put out, with a docked activity.
    pub(crate) fn left_shown(&self) -> bool {
        self.show_left && self.palettes.is_docked(self.activity)
    }

    /// Whether activity `a` is open: in the left panel, or floating.
    pub(crate) fn activity_open(&self, a: Activity) -> bool {
        (self.left_shown() && self.activity == a) || self.palettes.is_floating(a)
    }

    /// Put the left panel out or away. Put out while its activity floats,
    /// it shows the first docked one instead.
    pub(crate) fn toggle_left(&mut self) {
        if self.left_shown() {
            self.show_left = false;
        } else {
            if !self.palettes.is_docked(self.activity) {
                if let Some(&a) = ALL.iter().find(|&&a| self.palettes.is_docked(a)) {
                    self.activity = a;
                }
            }
            self.show_left = true;
        }
        self.fits = true;
    }

    /// Whether a window point is over a floating palette or a parked tab.
    pub(crate) fn over_palette(&self, x: f32, y: f32) -> bool {
        self.palettes.hit(x, y).is_some()
            || self
                .parked_tab_rects()
                .iter()
                .any(|(_, r)| r.contains(x, y))
    }

    /// The layout follows the focus: when it changes, the old focus's
    /// layout is kept and the new one's read (if it has one; else the
    /// palettes that don't suit park). Docked activities don't park: the
    /// left panel's stays as it is. The first call reads the starting
    /// focus's layout.
    pub(crate) fn sync_workspace(&mut self) {
        let focus = self.focus();
        if self.workspace_focus == Some(focus) {
            return;
        }
        match self.workspace_focus {
            // A focus change: keep the side being left, then bring in what
            // belongs only to the new side from its layout last time.
            Some(old) => {
                workspace::save(old, &self.palettes);
                if let Some(layout) = workspace::load(focus) {
                    self.palettes = self.palettes.entering(&layout, old, focus);
                }
            }
            // Starting up: the starting focus's layout, as it was left.
            None => {
                if let Some(layout) = workspace::load(focus) {
                    self.palettes = layout;
                }
            }
        }
        self.palettes.apply_focus(focus);
        self.workspace_focus = Some(focus);
        self.workspace_kept = self.palettes.clone();
        workspace::save(focus, &self.palettes);
    }

    /// Keep the layout when it has changed, but not while a palette is
    /// being dragged: it is written once, when the drag ends.
    pub(crate) fn keep_workspace(&mut self) {
        let Some(focus) = self.workspace_focus else {
            return;
        };
        if self.palette_drag.is_none() && self.palettes != self.workspace_kept {
            workspace::save(focus, &self.palettes);
            self.workspace_kept = self.palettes.clone();
        }
    }

    /// Where each parked palette's tab is: a row along the canvas's top
    /// edge, after the activity bar and the left panel.
    fn parked_tab_rects(&self) -> Vec<(Activity, palettes::Rect)> {
        let mut x = ACTIVITY_BAR_WIDTH
            + if self.left_shown() {
                LEFT_PANEL_WIDTH
            } else {
                0.0
            };
        x += TAB_GAP;
        self.palettes
            .parked()
            .into_iter()
            .map(|a| {
                // Room for the name and a count.
                let w = a.name().chars().count() as f32 * 7.0 + 32.0;
                let rect = palettes::Rect::new(x, TOOLBAR_HEIGHT + TAB_GAP, w, TAB_H);
                x += w + TAB_GAP;
                (a, rect)
            })
            .collect()
    }

    /// The row of parked tabs: clicking one shows its palette for now.
    fn parked_tabs(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tabs = self.parked_tab_rects();
        if tabs.is_empty() {
            return Vec::new();
        }
        let report = self.check_report();
        tabs.into_iter()
            .map(|(a, r)| {
                let badge = match a {
                    Activity::Check => report.errors(),
                    Activity::Route => report.unrouted,
                    _ => 0,
                };
                let tip = format!("Show {} (parked: it belongs to the other side)", a.name());
                let mut tab = div()
                    .id(("palette-tab", a as usize))
                    .absolute()
                    .left(px(r.x))
                    .top(px(r.y))
                    .w(px(r.w))
                    .h(px(r.h))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .bg(rgb(palette::PANEL_BG))
                    .border_1()
                    .border_dashed()
                    .border_color(rgb(palette::BORDER))
                    .rounded(px(4.0))
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(palette::HOVER_BG)))
                    .occlude()
                    .tooltip(move |_window, cx| {
                        let text = tip.clone();
                        cx.new(move |_cx| TextTooltip { text: text.into() }).into()
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.palettes.unpark(a);
                            cx.notify();
                        }),
                    )
                    .child(a.name());
                if badge > 0 {
                    tab = tab.child(badge_dot(badge, a == Activity::Check));
                }
                tab.into_any_element()
            })
            .collect()
    }

    /// The left panel's frame (whether shown or not): palettes float
    /// beside it.
    fn panel_rect(&self) -> palettes::Rect {
        palettes::Rect::new(
            ACTIVITY_BAR_WIDTH,
            TOOLBAR_HEIGHT,
            LEFT_PANEL_WIDTH,
            (self.viewport_h - TOOLBAR_HEIGHT - BOTTOM_CHROME).max(0.0),
        )
    }

    /// Where a palette dropped docks: the activity bar and left panel.
    fn dock_area(&self) -> palettes::Rect {
        let panel = self.panel_rect();
        palettes::Rect::new(0.0, panel.y, panel.right(), panel.h)
    }

    /// Keep every palette's title bar reachable in the window as it is.
    pub(crate) fn clamp_palettes(&mut self) {
        let top = TOOLBAR_HEIGHT;
        let window = palettes::Rect::new(
            0.0,
            top,
            self.viewport_w,
            (self.viewport_h - top - BOTTOM_CHROME).max(palettes::HEADER_H),
        );
        self.palettes.clamp(window);
    }

    /// `[↑]` in the left panel's title row: float its activity where the
    /// panel was (beside the activity bar), as the panel goes away, so it
    /// covers no more of the drawing than the panel did.
    fn tear_off_docked(&mut self, cx: &mut Context<Self>) {
        let bar = palettes::Rect::new(0.0, TOOLBAR_HEIGHT + 6.0, ACTIVITY_BAR_WIDTH, 0.0);
        self.hold_view();
        self.palettes.tear_off(self.activity, bar);
        self.show_left = false;
        cx.notify();
    }

    /// Keep the drawing where it is on screen while the left panel comes or
    /// goes: a view fitted to the sheet would otherwise refit to the new
    /// space, sliding the drawing under the palettes.
    fn hold_view(&mut self) {
        if self.zoom > 0.0 {
            self.fits = false;
        }
    }

    /// Back into the left panel, shown there.
    fn dock_palette(&mut self, a: Activity) {
        self.hold_view();
        self.palettes.dock(a);
        self.activity = a;
        self.show_left = true;
    }

    /// The left panel's title row: `:: NAME [–][↑]`. Dragging it out past
    /// the panel's right edge tears the activity off at the pointer.
    pub(crate) fn panel_title_row(&mut self, a: Activity, cx: &mut Context<Self>) -> Div {
        let roll = title_button("activity-roll", "–", "Hide the panel").on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.show_left = false;
                this.fits = true;
                cx.notify();
            }),
        );
        let float = title_button("activity-float", "↑", "Float over the canvas").on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.tear_off_docked(cx);
            }),
        );
        title_bar(a, false, palettes::HEADER_H)
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                    let (x, y) = window_xy(ev.position);
                    let grab = (x - ACTIVITY_BAR_WIDTH, y - TOOLBAR_HEIGHT);
                    this.palette_drag = Some(PaletteDrag::TearOff { activity: a, grab });
                    cx.notify();
                }),
            )
            .child(roll)
            .child(float)
    }

    /// Every floating palette, back first, and the sheet that takes the
    /// pointer while one is dragged.
    pub(crate) fn palettes_overlay(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut layer = div().absolute().top(px(0.0)).left(px(0.0)).size_full();
        for tab in self.parked_tabs(cx) {
            layer = layer.child(tab);
        }
        for (a, place) in self.palettes.back_to_front() {
            layer = layer.child(self.palette(a, place, cx));
        }
        if let Some(drag) = self.palette_drag {
            let cursor = match drag {
                PaletteDrag::Resize { .. } => CursorStyle::ResizeUpLeftDownRight,
                _ => CursorStyle::ClosedHand,
            };
            layer = layer.child(
                div()
                    .id("palette-drag")
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size_full()
                    .occlude()
                    .cursor(cursor)
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                        this.palette_drag_move(window_xy(ev.position), cx)
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseUpEvent, _window, cx| {
                            this.palette_drag_end(window_xy(ev.position), cx)
                        }),
                    )
                    // A release missed outside the window ends it too.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                            this.palette_drag_end(window_xy(ev.position), cx)
                        }),
                    ),
            );
        }
        layer.into_any_element()
    }

    fn palette_drag_move(&mut self, (x, y): (f32, f32), cx: &mut Context<Self>) {
        let Some(drag) = self.palette_drag else {
            return;
        };
        match drag {
            PaletteDrag::TearOff { activity, grab } => {
                if x > ACTIVITY_BAR_WIDTH + LEFT_PANEL_WIDTH {
                    self.hold_view();
                    self.palettes.float_at(activity, (x - grab.0, y - grab.1));
                    self.show_left = false;
                    self.palette_drag = Some(PaletteDrag::Move { activity, grab });
                }
            }
            PaletteDrag::Move { activity, grab } => {
                self.palettes.move_to(activity, (x - grab.0, y - grab.1));
            }
            PaletteDrag::Resize {
                activity,
                start,
                size,
            } => {
                let size = (size.0 + x - start.0, size.1 + y - start.1);
                self.palettes.resize(activity, size);
            }
        }
        cx.notify();
    }

    fn palette_drag_end(&mut self, point: (f32, f32), cx: &mut Context<Self>) {
        if let Some(PaletteDrag::Move { activity, .. }) = self.palette_drag.take() {
            let area = self.dock_area();
            if self.palettes.drop_at(activity, point, area) {
                self.dock_palette(activity);
            }
        }
        cx.notify();
    }

    /// One palette: header, and (unless rolled up) body and resize corner.
    fn palette(&mut self, a: Activity, place: Place, cx: &mut Context<Self>) -> AnyElement {
        let Some(rect) = palettes::Palettes::shown_rect(place) else {
            return div().into_any_element();
        };
        let rolled = matches!(place, Place::Rolled(_));
        let (roll_label, roll_tip) = if rolled {
            ("+", "Roll down")
        } else {
            ("–", "Roll up")
        };
        let roll = title_button(("palette-roll", a as usize), roll_label, roll_tip).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.palettes.roll(a);
                this.palettes.raise(a);
                cx.notify();
            }),
        );
        let dock = title_button(("palette-dock", a as usize), "↓", "Dock in the left panel")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.dock_palette(a);
                    cx.notify();
                }),
            );
        let close = title_button(("palette-close", a as usize), "×", "Close").on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.palettes.close(a);
                cx.notify();
            }),
        );
        // The palette's border is inside its rect: the header fills the rest.
        let header = title_bar(a, rolled, palettes::HEADER_H - 2.0)
            .id(("palette-head", a as usize))
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                    let (x, y) = window_xy(ev.position);
                    this.palettes.raise(a);
                    this.palette_drag = Some(PaletteDrag::Move {
                        activity: a,
                        grab: (x - rect.x, y - rect.y),
                    });
                    cx.notify();
                }),
            )
            .child(roll)
            .child(dock)
            .child(close);

        let mut frame = div()
            .id(("palette", a as usize))
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .bg(rgb(palette::PANEL_BG))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .rounded(px(6.0))
            .shadow_md()
            .overflow_hidden()
            .flex()
            .flex_col()
            // Palettes hide the canvas from the pointer; a canvas drag
            // that runs over one still gets its moves and its release.
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, _window, cx| {
                    // As a click on the canvas would, put popups away.
                    this.toolbar_popup = None;
                    this.page_menu = None;
                    this.palettes.raise(a);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                this.on_mouse_move(ev, window, cx)
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| {
                    if this.canvas_dragging() {
                        this.on_mouse_up(cx)
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| {
                    if this.canvas_dragging() {
                        this.on_mouse_up(cx)
                    }
                }),
            )
            .child(header);
        if !rolled {
            let body = if a == Activity::Library {
                self.library_body(cx)
            } else {
                let body = self.activity_body(a, cx);
                div()
                    .id(("palette-body", a as usize))
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p(px(8.0))
                    .child(body)
                    .into_any_element()
            };
            let size = (rect.w, rect.h);
            let grip = div()
                .id(("palette-grip", a as usize))
                .absolute()
                .right(px(0.0))
                .bottom(px(0.0))
                .w(px(GRIP))
                .h(px(GRIP))
                .flex()
                .items_end()
                .justify_end()
                .pr(px(2.0))
                .text_size(px(10.0))
                .text_color(rgb(palette::TEXT_QUIET))
                .cursor(CursorStyle::ResizeUpLeftDownRight)
                .child("◢")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.palettes.raise(a);
                        this.palette_drag = Some(PaletteDrag::Resize {
                            activity: a,
                            start: window_xy(ev.position),
                            size,
                        });
                        cx.notify();
                    }),
                );
            frame = frame.child(body).child(grip);
        }
        frame.into_any_element()
    }

    /// Whether a drag on the canvas (sheet or board) is under way.
    fn canvas_dragging(&self) -> bool {
        !matches!(self.drag, Drag::Idle) || !matches!(self.board_drag, BoardDrag::Idle)
    }
}

fn window_xy(position: Point<Pixels>) -> (f32, f32) {
    (position.x.into(), position.y.into())
}

/// A title row's `:: NAME`, `height` tall, ready for its buttons.
fn title_bar(a: Activity, rolled: bool, height: f32) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .h(px(height))
        .when(!rolled, |bar| {
            bar.border_b_1().border_color(rgb(palette::BORDER_PANEL))
        })
        .child(
            div()
                .flex_1()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(palette::TEXT_QUIET))
                .child(format!(":: {}", a.name().to_uppercase())),
        )
}

/// A small button in a title row.
fn title_button(id: impl Into<ElementId>, label: &'static str, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .w(px(20.0))
        .h(px(18.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .text_color(rgb(palette::TEXT_QUIET))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(palette::HOVER_BG)))
        .child(label)
        .tooltip(move |_window, cx| cx.new(|_cx| TextTooltip { text: tip.into() }).into())
}
