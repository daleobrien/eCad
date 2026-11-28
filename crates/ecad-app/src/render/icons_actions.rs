//! Toolbar icons for editing, panel and PCB commands, drawn like the SF
//! Symbols the Swift app used (on the same 24×24 grid, y up, as `icons.rs`).

use super::*;

/// Add the outline (`stroke`) and solid parts (`fill`) of an action icon.
/// Icons that are not action icons add nothing.
pub(crate) fn action_shape(
    icon: Icon,
    stroke: &mut PathBuilder,
    fill: &mut PathBuilder,
    sp: &IconSpace,
) {
    let pi = std::f32::consts::PI;
    match icon {
        Icon::Sidebar | Icon::Inspector => {
            icon_poly(stroke, sp, &rect(3.0, 5.0, 21.0, 19.0), true);
            // The panel side: a divider and three short rows.
            let (divider, x0, x1) = if icon == Icon::Sidebar {
                (9.0, 5.0, 7.5)
            } else {
                (15.0, 16.5, 19.0)
            };
            icon_line(stroke, sp, (divider, 5.0), (divider, 19.0));
            for y in [15.5, 13.0, 10.5] {
                icon_line(stroke, sp, (x0, y), (x1, y));
            }
        }
        Icon::Rotate => {
            icon_poly(stroke, sp, &rect(4.0, 3.0, 14.0, 13.0), true);
            icon_arc(stroke, sp, 12.0, 11.0, 8.0, 0.2, pi * 0.62);
            // Arrowhead at the arc's left end, pointing left and down.
            let end = (
                12.0 + 8.0 * (pi * 0.62).cos(),
                11.0 + 8.0 * (pi * 0.62).sin(),
            );
            icon_line(stroke, sp, end, (end.0 + 3.0, end.1 + 1.2));
            icon_line(stroke, sp, end, (end.0 + 1.0, end.1 - 3.0));
        }
        Icon::Flip => {
            dashed(stroke, sp, (12.0, 2.0), (12.0, 22.0), 2.0);
            icon_poly(stroke, sp, &[(10.0, 4.0), (10.0, 15.0), (3.0, 4.0)], true);
            icon_poly(stroke, sp, &[(14.0, 4.0), (14.0, 15.0), (21.0, 4.0)], true);
            icon_line(stroke, sp, (5.0, 19.5), (19.0, 19.5));
            icon_poly(stroke, sp, &[(7.0, 21.5), (5.0, 19.5), (7.0, 17.5)], false);
            icon_poly(
                stroke,
                sp,
                &[(17.0, 21.5), (19.0, 19.5), (17.0, 17.5)],
                false,
            );
        }
        Icon::Fill => {
            icon_poly(stroke, sp, &rect(5.0, 5.0, 19.0, 19.0), true);
            icon_poly(fill, sp, &rect(5.0, 5.0, 12.0, 19.0), true);
        }
        Icon::Group | Icon::Explode => {
            icon_poly(stroke, sp, &rect(3.0, 3.0, 15.0, 15.0), true);
            if icon == Icon::Group {
                icon_poly(
                    stroke,
                    sp,
                    &[
                        (8.0, 15.0),
                        (8.0, 20.0),
                        (20.0, 20.0),
                        (20.0, 8.0),
                        (15.0, 8.0),
                    ],
                    false,
                );
            } else {
                for (a, b) in [
                    ((8.0, 15.0), (8.0, 20.0)),
                    ((8.0, 20.0), (20.0, 20.0)),
                    ((20.0, 20.0), (20.0, 8.0)),
                    ((20.0, 8.0), (15.0, 8.0)),
                ] {
                    dashed(stroke, sp, a, b, 2.0);
                }
            }
        }
        Icon::Route => {
            icon_poly(
                stroke,
                sp,
                &[
                    (3.0, 5.0),
                    (9.0, 5.0),
                    (15.0, 11.0),
                    (15.0, 14.0),
                    (21.0, 20.0),
                ],
                false,
            );
            icon_dot(fill, sp.pt(3.0, 5.0), 2.2 * sp_scale(sp));
            icon_dot(fill, sp.pt(21.0, 20.0), 2.2 * sp_scale(sp));
        }
        Icon::Via => {
            icon_arc(stroke, sp, 12.0, 12.0, 8.0, 0.0, std::f32::consts::TAU);
            icon_dot(fill, sp.pt(12.0, 12.0), 3.5 * sp_scale(sp));
        }
        Icon::OtherSide => {
            icon_poly(
                stroke,
                sp,
                &[(3.0, 15.0), (12.0, 20.0), (21.0, 15.0), (12.0, 10.0)],
                true,
            );
            icon_poly(stroke, sp, &[(3.0, 10.0), (12.0, 5.0), (21.0, 10.0)], false);
        }
        Icon::Trash => {
            icon_line(stroke, sp, (4.5, 18.0), (19.5, 18.0));
            icon_poly(
                stroke,
                sp,
                &[(9.5, 18.0), (9.5, 20.5), (14.5, 20.5), (14.5, 18.0)],
                false,
            );
            icon_poly(
                stroke,
                sp,
                &[(6.5, 18.0), (7.5, 3.5), (16.5, 3.5), (17.5, 18.0)],
                false,
            );
            for x in [10.5, 13.5] {
                icon_line(stroke, sp, (x, 6.5), (x, 15.0));
            }
        }
        Icon::Settings => {
            for (y, knob) in [(17.0, 15.0), (12.0, 8.0), (7.0, 13.0)] {
                icon_line(stroke, sp, (3.5, y), (20.5, y));
                icon_dot(fill, sp.pt(knob, y), 2.6 * sp_scale(sp));
            }
        }
        _ => {}
    }
}

/// The corners of an axis-aligned rectangle, anticlockwise.
fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> [(f32, f32); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// Screen pixels per icon unit.
fn sp_scale(sp: &IconSpace) -> f32 {
    let a: f32 = sp.pt(0.0, 0.0).x.into();
    let b: f32 = sp.pt(1.0, 0.0).x.into();
    b - a
}

/// A dashed line from `a` to `b`, with dashes and gaps `dash` units long.
fn dashed(pb: &mut PathBuilder, sp: &IconSpace, a: (f32, f32), b: (f32, f32), dash: f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = (dx * dx + dy * dy).sqrt();
    if length <= 0.0 {
        return;
    }
    let steps = (length / dash).ceil() as usize;
    for k in (0..steps).step_by(2) {
        let t0 = k as f32 * dash / length;
        let t1 = ((k + 1) as f32 * dash / length).min(1.0);
        icon_line(
            pb,
            sp,
            (a.0 + dx * t0, a.1 + dy * t0),
            (a.0 + dx * t1, a.1 + dy * t1),
        );
    }
}
