//! Rendering the editor: the canvas (what it draws is in `canvas_scene.rs`),
//! panels and overlays.

use super::*;

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.clear_tab_stops();
        self.save_window_state(window);
        self.update_caret_blink(cx);
        self.sync_board();
        self.time_note(cx);
        let title = format!("eCad — {}", self.display_name);
        if window.window_title() != title {
            window.set_window_title(&title);
        }
        let vp = window.viewport_size();
        let vw: f32 = vp.width.into();
        let vh: f32 = vp.height.into();
        self.viewport.width = vw;
        self.viewport.height = vh;
        self.sync_workspace();
        self.clamp_palettes();
        self.keep_workspace();

        let sheet = self.drawing.sheet_size;
        self.viewport.sheet_h = sheet.1 as f32;
        // What an edit opened with fills the view, once its size is known.
        if let Some(area) = self.viewport.target.take() {
            self.fill_view_with(area);
        }
        if self.viewport.fits || self.viewport.zoom <= 0.0 {
            self.fit_sheet(sheet, (vw, vh));
        }
        self.apply_restore_centre();
        self.note_view();
        self.check_improving();
        self.maybe_schedule_autosave(cx);
        let scene = self.canvas_scene(cx);
        let toolbar = self.toolbar(cx);
        let tab_bar = self.sheet_tabs(cx);
        let file_changed_bar = self.file_changed_bar(cx);

        let canvas_area = div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w_full()
            .h_full()
            .when(self.placing().is_some(), |area| {
                area.cursor(CursorStyle::DragCopy)
            })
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
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                this.on_mouse_move(ev, window, cx)
            }))
            .on_drop(cx.listener(|this, drag: &LibraryDrag, window, cx| {
                this.drop_library_part(drag, window, cx)
            }))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| this.on_scroll(ev, cx)))
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |bounds, _state, window, cx| scene.paint(bounds, window, cx),
                )
                .size_full(),
            );

        let activity_bar = self.activity_bar(cx);
        let left_panel = self.left_panel(cx);
        let right_panel = self.right_panel(cx);
        let pin_net_names = self.pin_net_suggestions(cx);
        // Floating palettes go over the panels; menus and popups are
        // deferred, so they still draw above.
        let palettes = self.palettes_overlay(cx);
        let mini_toolbar = self.mini_toolbar_overlay(cx);
        let command_palette = self.command_palette_overlay(cx);
        let menu = self.menu_overlay(window, cx);
        #[cfg(target_family = "wasm")]
        let text_input = self.text_input(cx);
        #[cfg(not(target_family = "wasm"))]
        let text_input = None::<Div>;

        div()
            .size_full()
            .relative()
            .bg(rgb(palette::WHITE))
            .id("ecad-sheet")
            .font_family(crate::fonts::SANS)
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, ev: &KeyDownEvent, window, cx| this.on_key(ev, window, cx)),
            )
            .child(canvas_area)
            .child(pin_net_names)
            .child(toolbar)
            .child(activity_bar)
            .child(left_panel)
            .child(right_panel)
            .child(tab_bar)
            .children(file_changed_bar)
            .child(palettes)
            .children(mini_toolbar)
            .children(command_palette)
            .children(menu)
            .children(text_input)
    }
}

impl SheetView {
    /// Zoom and pan so the whole sheet shows between the panels.
    fn fit_sheet(&mut self, sheet: ecad_core::Size, (vw, vh): (f32, f32)) {
        let (left, top, right, bottom) = self.sheet_insets();
        let sw = (sheet.0 as f32).max(1.0);
        let sh = (sheet.1 as f32).max(1.0);
        let avail_w = (vw - left - right).max(1.0);
        let avail_h = (vh - top - bottom).max(1.0);
        let zoom = (avail_w / sw).min(avail_h / sh).clamp(MIN_ZOOM, MAX_ZOOM);
        self.viewport.zoom = zoom;
        self.viewport.ox = left + (avail_w - sw * zoom) / 2.0;
        self.viewport.oy = top + (avail_h - sh * zoom) / 2.0;
    }
}
