//! One page of a drawing on screen.
//!
//! For now the sheet fills the window: white paper with the alignment dots at
//! every grid intersection, heavier every five (50 mm). The physical A3 sheet,
//! zoom and pan arrive with the viewport work in Phase 3.

use ecad_core::GRID_PITCH;
use gpui::prelude::*;
use gpui::*;

/// A major (heavier) dot every `MAJOR_EVERY` grid steps.
const MAJOR_EVERY: i32 = 5;

pub struct SheetView {
    /// Pixels per millimetre.
    zoom: f32,
}

impl SheetView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self { zoom: 1.6 }
    }
}

impl Render for SheetView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let pitch = GRID_PITCH as f32 * self.zoom;

        // The sheet fills the window: a full-size white div with the grid
        // canvas stretched over it.
        div().size_full().bg(rgb(0xffffff)).child(
            canvas(
                move |bounds, _window, _cx| bounds,
                move |bounds, _state, window, _cx| paint_sheet(bounds, pitch, window),
            )
            .size_full(),
        )
    }
}

/// White paper, then the grid of alignment dots.
fn paint_sheet(bounds: Bounds<Pixels>, pitch: f32, window: &mut Window) {
    window.paint_quad(fill(bounds, rgb(0xffffff)));

    let ox: f32 = bounds.origin.x.into();
    let oy: f32 = bounds.origin.y.into();
    let bw: f32 = bounds.size.width.into();
    let bh: f32 = bounds.size.height.into();
    if bw <= 0.0 || bh <= 0.0 {
        return;
    }

    let minor = (pitch * 0.10).max(1.2);
    let columns = (bw / pitch).ceil() as i32;
    let rows = (bh / pitch).ceil() as i32;

    for ix in 0..=columns {
        for iy in 0..=rows {
            let x = ox + ix as f32 * pitch;
            let y = oy + iy as f32 * pitch;
            let major = ix % MAJOR_EVERY == 0 && iy % MAJOR_EVERY == 0;
            let diameter = if major { minor * 1.7 } else { minor };
            let r = diameter * 0.5;
            let dot = Bounds::new(
                point(px(x - r), px(y - r)),
                size(px(diameter), px(diameter)),
            );
            let colour = if major { rgb(0x8a8a8a) } else { rgb(0xcfcfcf) };
            window.paint_quad(fill(dot, colour));
        }
    }
}
