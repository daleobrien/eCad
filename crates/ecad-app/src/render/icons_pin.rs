//! Icons for a pin's electrical type, shown in the pin list of a part's
//! details and its drop-down (on the same 24×24 grid, y up, as `icons.rs`).
//! Arrows point the way signals flow, as seen from the part: an input's into
//! it, an output's out of it.

use super::*;
use ecad_core::PinType;

/// Add the outline (`stroke`) and solid parts (`fill`) of the icon for `ty`.
pub(crate) fn pin_type_shape(
    ty: PinType,
    stroke: &mut PathBuilder,
    fill: &mut PathBuilder,
    sp: &IconSpace,
) {
    match ty {
        PinType::Passive => icon_line(stroke, sp, (4.0, 12.0), (20.0, 12.0)),
        PinType::Input => {
            icon_line(stroke, sp, (3.0, 12.0), (19.0, 12.0));
            icon_poly(
                stroke,
                sp,
                &[(13.0, 17.5), (19.0, 12.0), (13.0, 6.5)],
                false,
            );
        }
        PinType::Output => {
            icon_line(stroke, sp, (5.0, 12.0), (21.0, 12.0));
            icon_poly(stroke, sp, &[(11.0, 17.5), (5.0, 12.0), (11.0, 6.5)], false);
        }
        PinType::Bidirectional => {
            icon_line(stroke, sp, (4.0, 12.0), (20.0, 12.0));
            icon_poly(stroke, sp, &[(9.0, 16.5), (4.0, 12.0), (9.0, 7.5)], false);
            icon_poly(
                stroke,
                sp,
                &[(15.0, 16.5), (20.0, 12.0), (15.0, 7.5)],
                false,
            );
        }
        PinType::Power => {
            // A lightning bolt.
            let bolt = [
                (14.0, 21.5),
                (6.0, 11.0),
                (11.0, 11.0),
                (10.0, 2.5),
                (18.0, 13.5),
                (13.0, 13.5),
            ];
            icon_poly(fill, sp, &bolt, true);
        }
        PinType::Ground => {
            // The ground symbol: a stem and three shrinking bars.
            icon_line(stroke, sp, (12.0, 21.0), (12.0, 13.0));
            icon_line(stroke, sp, (4.0, 13.0), (20.0, 13.0));
            icon_line(stroke, sp, (7.0, 9.0), (17.0, 9.0));
            icon_line(stroke, sp, (10.0, 5.0), (14.0, 5.0));
        }
        PinType::OpenCollector => {
            // KiCad's mark: a diamond over a bar.
            let diamond = [(12.0, 20.0), (18.0, 14.0), (12.0, 8.0), (6.0, 14.0)];
            icon_poly(stroke, sp, &diamond, true);
            icon_line(stroke, sp, (6.0, 4.5), (18.0, 4.5));
        }
        PinType::NoConnect => {
            icon_line(stroke, sp, (5.0, 5.0), (19.0, 19.0));
            icon_line(stroke, sp, (5.0, 19.0), (19.0, 5.0));
        }
    }
}
