//! Icons for the Pours card: how pours are shaded (solid, see-through,
//! faint, hatched), a pour's priority, gap and thermal spokes, and whether
//! it keeps islands. Same 24×24 grid, y up, as `icons.rs`.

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
        Icon::PourPriority => {
            // Three layers stacked, the top one solid: which pour wins.
            icon_poly(fill, sp, &rect(4.0, 16.0, 20.0, 20.0), true);
            icon_poly(stroke, sp, &rect(4.0, 10.0, 20.0, 13.0), true);
            icon_poly(stroke, sp, &rect(4.0, 4.0, 20.0, 7.0), true);
        }
        Icon::PourGap => {
            // Two walls with an arrow each way between them: the clearance.
            icon_poly(fill, sp, &rect(3.0, 4.0, 6.0, 20.0), true);
            icon_poly(fill, sp, &rect(18.0, 4.0, 21.0, 20.0), true);
            icon_line(stroke, sp, (8.5, 12.0), (15.5, 12.0));
            icon_poly(stroke, sp, &[(11.0, 14.5), (8.5, 12.0), (11.0, 9.5)], false);
            icon_poly(
                stroke,
                sp,
                &[(13.0, 14.5), (15.5, 12.0), (13.0, 9.5)],
                false,
            );
        }
        Icon::PourSpokes => {
            // A pad held to the pour around it by four spokes.
            icon_dot(fill, sp.pt(12.0, 12.0), 3.5 * s);
            let pi = std::f32::consts::PI;
            for k in 0..4 {
                let a = k as f32 * pi / 2.0;
                let (c, d) = (a.cos(), a.sin());
                icon_line(
                    stroke,
                    sp,
                    (12.0 + 3.0 * c, 12.0 + 3.0 * d),
                    (12.0 + 9.0 * c, 12.0 + 9.0 * d),
                );
                icon_arc(stroke, sp, 12.0, 12.0, 8.0, a + 0.35, a + pi / 2.0 - 0.35);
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
