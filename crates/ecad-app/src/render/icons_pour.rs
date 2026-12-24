//! Icons for the Pours activity: how pours are shaded (solid, see-through,
//! faint, hatched), shaping and stitching a pour, and whether it keeps
//! islands. Same 24×24 grid, y up, as `icons.rs`.

use super::icons_actions::{rect, sp_scale};
use super::*;

/// Add the outline (`stroke`) and solid parts (`fill`) of a pour icon.
/// Other icons add nothing.
pub(crate) fn pour_shape(
    icon: Icon,
    stroke: &mut PathBuilder,
    fill: &mut PathBuilder,
    sp: &IconSpace,
) {
    let s = sp_scale(sp);
    match icon {
        Icon::ShadeSolid => {
            icon_poly(fill, sp, &rect(4.0, 4.0, 20.0, 20.0), true);
        }
        Icon::ShadeSeeThrough => {
            // Two squares overlapping, each seen through the other.
            icon_poly(stroke, sp, &rect(3.5, 3.5, 15.0, 15.0), true);
            icon_poly(stroke, sp, &rect(9.0, 9.0, 20.5, 20.5), true);
            icon_poly(fill, sp, &rect(9.0, 9.0, 15.0, 15.0), true);
        }
        Icon::ShadeFaint => {
            // A square lightly dotted.
            icon_poly(stroke, sp, &rect(4.0, 4.0, 20.0, 20.0), true);
            for x in [8.0, 12.0, 16.0] {
                for y in [8.0, 12.0, 16.0] {
                    icon_dot(fill, sp.pt(x, y), 0.9 * s);
                }
            }
        }
        Icon::ShadeHatched => {
            // A square lined across at 45°.
            icon_poly(stroke, sp, &rect(4.0, 4.0, 20.0, 20.0), true);
            icon_line(stroke, sp, (4.0, 12.0), (12.0, 20.0));
            icon_line(stroke, sp, (4.0, 4.0), (20.0, 20.0));
            icon_line(stroke, sp, (12.0, 4.0), (20.0, 12.0));
        }
        Icon::PourShape => {
            // A slanted outline, a handle on each corner.
            let corners = [(5.0, 5.0), (8.0, 18.0), (19.0, 16.0), (17.0, 5.0)];
            icon_poly(stroke, sp, &corners, true);
            for (x, y) in corners {
                icon_dot(fill, sp.pt(x, y), 2.4 * s);
            }
        }
        Icon::PourWhole => {
            // The board's edge, and the fill inside it.
            icon_poly(stroke, sp, &rect(3.0, 4.0, 21.0, 20.0), true);
            icon_poly(fill, sp, &rect(6.0, 7.0, 18.0, 17.0), true);
        }
        Icon::PourStitch => {
            // Vias at the corners and in the middle.
            let pi = std::f32::consts::PI;
            for (x, y) in [
                (6.0, 6.0),
                (18.0, 6.0),
                (6.0, 18.0),
                (18.0, 18.0),
                (12.0, 12.0),
            ] {
                icon_arc(stroke, sp, x, y, 2.5, 0.0, pi);
                icon_arc(stroke, sp, x, y, 2.5, pi, 2.0 * pi);
            }
        }
        Icon::IslandsRemove | Icon::IslandsKeep => {
            // The pour, and a piece cut off from it: crossed out, or kept.
            icon_poly(fill, sp, &rect(3.0, 4.0, 10.0, 20.0), true);
            if icon == Icon::IslandsKeep {
                icon_poly(fill, sp, &rect(14.0, 9.0, 20.0, 15.0), true);
            } else {
                // The piece outlined, a cross over it.
                icon_poly(stroke, sp, &rect(14.0, 9.0, 20.0, 15.0), true);
                icon_line(stroke, sp, (13.0, 19.0), (21.0, 5.0));
            }
        }
        _ => {}
    }
}
