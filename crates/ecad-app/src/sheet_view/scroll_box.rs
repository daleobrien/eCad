//! A list inside a card that scrolls by itself, with a thin bar at its
//! right showing where it is and how much there is (GPUI draws none). Over
//! it the wheel scrolls the list, and at the list's end the panel.

use gpui::{canvas, fill, point, size, ScrollHandle};

use super::*;

/// The bar's width, and the room it takes at the right of the rows.
const BAR: f32 = 5.0;
pub(super) const BAR_ROOM: f32 = 8.0;
/// The least height of the bar.
const LEAST: f32 = 20.0;

/// `list`, which scrolls with `handle`, and its bar.
pub(super) fn scroll_box(list: impl IntoElement, handle: &ScrollHandle) -> Div {
    let (wheel, bar) = (handle.clone(), handle.clone());
    div()
        .relative()
        .child(list)
        .on_scroll(move |_, _, cx| {
            // The list has moved by now: past its end, the panel goes on.
            let (at, most) = (wheel.offset().y, wheel.max_offset().y);
            if most > px(0.0) && at <= px(0.0) && at >= -most {
                cx.stop_propagation();
            }
        })
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let (at, most) = (f32::from(bar.offset().y), f32::from(bar.max_offset().y));
                    let Some((top, long)) = bar_at(f32::from(bounds.size.height), at, most) else {
                        return;
                    };
                    let from = point(bounds.right() - px(BAR), bounds.top() + px(top));
                    let shape = Bounds::new(from, size(px(BAR), px(long)));
                    window.paint_quad(
                        fill(shape, rgb(palette::DISABLED)).corner_radii(px(BAR / 2.0)),
                    );
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
}

/// Where the bar starts and how long it is, in a list `high` that's
/// scrolled to `at` (0 to -`most`); none when all of it shows.
fn bar_at(high: f32, at: f32, most: f32) -> Option<(f32, f32)> {
    if most <= 0.5 || high <= LEAST {
        return None;
    }
    let long = (high * high / (high + most)).max(LEAST);
    let along = (-at / most).clamp(0.0, 1.0);
    Some((along * (high - long), long))
}

#[cfg(test)]
mod tests {
    // `gpui::test` writes `#[test]`, which `super::*` would make itself.
    use std::prelude::v1::test;

    use super::bar_at;

    #[test]
    fn the_bar_shows_how_much_there_is_and_where_it_is() {
        assert_eq!(bar_at(100.0, 0.0, 0.0), None, "all of it shows");
        assert_eq!(bar_at(100.0, 0.0, 100.0), Some((0.0, 50.0)));
        assert_eq!(bar_at(100.0, -100.0, 100.0), Some((50.0, 50.0)));
        assert_eq!(bar_at(100.0, -130.0, 100.0), Some((50.0, 50.0)), "past it");
        assert_eq!(bar_at(100.0, -9900.0, 9900.0), Some((80.0, 20.0)));
    }
}
