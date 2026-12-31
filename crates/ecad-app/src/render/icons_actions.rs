//! Toolbar icons for editing, panel and PCB commands, drawn like the SF
//! Symbols the Swift app used (on the same 24×24 grid, y up, as `icons.rs`).

use super::*;

/// Add the part of `icon` drawn fainter, under the rest; whether it has one.
pub(crate) fn faint_shape(icon: Icon, stroke: &mut PathBuilder, sp: &IconSpace) -> bool {
    if icon != Icon::RouteWays {
        return false;
    }
    // The longer way: off near the start, over the top and down to the end.
    // It starts and stops clear of the track, which would show through.
    let over = [
        (4.0, 11.0),
        (4.0, 16.0),
        (8.0, 20.0),
        (16.0, 20.0),
        (18.3, 17.7),
    ];
    icon_poly(stroke, sp, &over, false);
    true
}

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
            // A rounded square with a hooked arrow over it, turning left.
            icon_poly(stroke, sp, &rounded_rect(4.0, 4.0, 15.0, 14.0, 2.0), true);
            icon_line(stroke, sp, (19.0, 9.0), (19.0, 13.0));
            icon_arc(stroke, sp, 14.0, 13.0, 5.0, 0.0, pi / 2.0);
            icon_line(stroke, sp, (14.0, 18.0), (9.0, 18.0));
            icon_poly(
                stroke,
                sp,
                &[(11.5, 20.5), (9.0, 18.0), (11.5, 15.5)],
                false,
            );
        }
        Icon::TurnLeft => {
            // Three quarters of a circle, ending at the left heading down.
            icon_arc(stroke, sp, 12.0, 12.0, 7.0, -pi / 2.0, pi);
            icon_poly(stroke, sp, &[(2.5, 14.5), (5.0, 12.0), (7.5, 14.5)], false);
        }
        Icon::TurnRight => {
            // The same, mirrored: ending at the right heading down.
            icon_arc(stroke, sp, 12.0, 12.0, 7.0, 0.0, 1.5 * pi);
            icon_poly(
                stroke,
                sp,
                &[(16.5, 14.5), (19.0, 12.0), (21.5, 14.5)],
                false,
            );
        }
        Icon::Flip => {
            // A solid triangle and its outlined mirror image across the axis.
            dashed(stroke, sp, (12.0, 3.0), (12.0, 21.0), 2.0);
            let left = [(9.5, 5.0), (9.5, 16.0), (3.0, 5.0)];
            icon_poly(fill, sp, &left, true);
            icon_poly(stroke, sp, &left, true);
            icon_poly(stroke, sp, &[(14.5, 5.0), (14.5, 16.0), (21.0, 5.0)], true);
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
        Icon::Pour => {
            // A slanted outline, hatched inside.
            icon_poly(
                stroke,
                sp,
                &[
                    (3.0, 5.0),
                    (17.0, 5.0),
                    (21.0, 12.0),
                    (15.0, 19.0),
                    (3.0, 19.0),
                ],
                true,
            );
            for (a, b) in [
                ((3.0, 11.0), (9.0, 5.0)),
                ((3.0, 17.0), (15.0, 5.0)),
                ((7.0, 19.0), (19.0, 8.5)),
                ((13.0, 19.0), (20.0, 12.9)),
            ] {
                icon_line(stroke, sp, a, b);
            }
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
        Icon::FromBelow => {
            // A board edge-on, and an eye's line of sight up from beneath.
            icon_poly(
                stroke,
                sp,
                &[(4.0, 15.0), (20.0, 15.0), (20.0, 18.0), (4.0, 18.0)],
                true,
            );
            icon_line(stroke, sp, (12.0, 4.0), (12.0, 12.0));
            icon_poly(stroke, sp, &[(9.0, 9.0), (12.0, 12.0), (15.0, 9.0)], false);
        }
        Icon::NoConnect => {
            // A pin, its free end crossed out.
            icon_line(stroke, sp, (3.0, 12.0), (14.0, 12.0));
            icon_line(stroke, sp, (9.5, 7.5), (18.5, 16.5));
            icon_line(stroke, sp, (9.5, 16.5), (18.5, 7.5));
        }
        Icon::PadSmd => {
            // A solid pad.
            icon_poly(fill, sp, &rounded_rect(5.0, 8.0, 19.0, 16.0, 1.5), true);
        }
        Icon::PadThrough => {
            // A ring round a hole.
            icon_arc(stroke, sp, 12.0, 12.0, 7.5, 0.0, 2.0 * pi);
            icon_arc(stroke, sp, 12.0, 12.0, 3.0, 0.0, 2.0 * pi);
        }
        Icon::Hole => {
            // A bare hole, with its centre marked.
            icon_arc(stroke, sp, 12.0, 12.0, 7.5, 0.0, 2.0 * pi);
            icon_line(stroke, sp, (9.0, 12.0), (15.0, 12.0));
            icon_line(stroke, sp, (12.0, 9.0), (12.0, 15.0));
        }
        Icon::PadGrid => {
            // Two rows of three pads.
            for x in [4.0, 10.0, 16.0] {
                for y in [6.0, 14.0] {
                    icon_poly(fill, sp, &rect(x, y, x + 4.0, y + 4.0), true);
                }
            }
        }
        Icon::SaveFootprint => {
            // Two pads going down into a tray.
            icon_poly(fill, sp, &rect(7.0, 14.0, 10.0, 19.0), true);
            icon_poly(fill, sp, &rect(14.0, 14.0, 17.0, 19.0), true);
            icon_line(stroke, sp, (12.0, 13.0), (12.0, 6.0));
            icon_poly(stroke, sp, &[(9.0, 9.0), (12.0, 6.0), (15.0, 9.0)], false);
            icon_poly(
                stroke,
                sp,
                &[(4.0, 7.0), (4.0, 3.5), (20.0, 3.5), (20.0, 7.0)],
                false,
            );
        }
        Icon::Eye | Icon::EyeOff => {
            // An almond-shaped eye with its pupil; crossed out when hidden.
            let upper = [
                (2.5, 12.0),
                (6.0, 15.4),
                (9.0, 17.0),
                (12.0, 17.5),
                (15.0, 17.0),
                (18.0, 15.4),
                (21.5, 12.0),
            ];
            let mut outline: Vec<(f32, f32)> = upper.to_vec();
            outline.extend(upper.iter().rev().skip(1).map(|&(x, y)| (x, 24.0 - y)));
            icon_poly(stroke, sp, &outline, true);
            icon_dot(fill, sp.pt(12.0, 12.0), 2.8 * sp_scale(sp));
            if icon == Icon::EyeOff {
                icon_line(stroke, sp, (4.0, 3.5), (20.0, 20.5));
            }
        }
        Icon::CornersRound | Icon::CornersSharp => {
            // A track as wide as copper, both edges drawn, along from the
            // left and up: round the bend, or square at it.
            for (x, y, r) in [(13.0, 13.0, 8.0), (13.0, 13.0, 3.0)] {
                let (right, low) = (x + r, y - r);
                let mut edge = vec![(3.0, low)];
                if icon == Icon::CornersRound {
                    edge.extend((0..=8).map(|k| {
                        let turned = std::f32::consts::FRAC_PI_2 * k as f32 / 8.0;
                        (x + r * turned.sin(), y - r * turned.cos())
                    }));
                } else {
                    edge.push((right, low));
                }
                edge.push((right, 21.0));
                icon_poly(stroke, sp, &edge, false);
            }
        }
        Icon::ExpandOff => {
            // Two tracks, each with a step up.
            for (x, y) in [(0.0, 9.0), (2.0, 0.0)] {
                let track = [
                    (3.0, 6.0 + y),
                    (9.0 + x, 6.0 + y),
                    (14.0 + x, 10.0 + y),
                    (21.0, 10.0 + y),
                ];
                icon_poly(stroke, sp, &track, false);
            }
        }
        Icon::ExpandWide | Icon::ExpandFill => {
            let (upper, lower) = if icon == Icon::ExpandWide {
                (
                    [
                        (3.0, 17.0),
                        (3.0, 13.0),
                        (9.8, 13.0),
                        (14.8, 17.0),
                        (21.0, 17.0),
                        (21.0, 21.0),
                        (13.2, 21.0),
                        (8.2, 17.0),
                    ],
                    [
                        (3.0, 8.0),
                        (3.0, 4.0),
                        (11.8, 4.0),
                        (16.8, 8.0),
                        (21.0, 8.0),
                        (21.0, 12.0),
                        (15.2, 12.0),
                        (10.2, 8.0),
                    ],
                )
            } else {
                (
                    [
                        (3.0, 21.0),
                        (3.0, 12.0),
                        (9.8, 12.0),
                        (14.8, 16.0),
                        (21.0, 16.0),
                        (21.0, 21.0),
                        (15.0, 21.0),
                        (9.0, 21.0),
                    ],
                    [
                        (3.0, 9.0),
                        (3.0, 3.0),
                        (9.0, 3.0),
                        (15.0, 3.0),
                        (21.0, 3.0),
                        (21.0, 13.0),
                        (15.8, 13.0),
                        (10.8, 9.0),
                    ],
                )
            };
            icon_poly(fill, sp, &upper, true);
            icon_poly(fill, sp, &lower, true);
        }
        Icon::TeardropOn | Icon::TeardropOff => {
            // A via on the right (a thick ring, its drill hole open), a
            // solid track coming in from the left on its centre line:
            // flaring into the via, each edge running tangent into the
            // ring, or meeting it squarely. The ring is three strokes
            // close enough to merge: copper from 2.8 to 6.4 round
            // (16, 12).
            for r in [3.6, 4.6, 5.6] {
                icon_arc(stroke, sp, 16.0, 12.0, r, 0.0, std::f32::consts::TAU);
            }
            let track: &[(f32, f32)] = if icon == Icon::TeardropOn {
                &[
                    (1.0, 10.0),
                    (5.0, 10.0),
                    (13.33, 6.18),
                    (11.0, 12.0),
                    (13.33, 17.82),
                    (5.0, 14.0),
                    (1.0, 14.0),
                ]
            } else {
                &[(1.0, 10.0), (11.0, 10.0), (11.0, 14.0), (1.0, 14.0)]
            };
            icon_poly(fill, sp, track, true);
        }
        Icon::PlaceAuto | Icon::PlaceByHand => {
            // A part with pins either side, and a spark or a pointer.
            icon_poly(stroke, sp, &rect(4.0, 4.0, 12.0, 16.0), true);
            for y in [6.5, 10.0, 13.5] {
                icon_line(stroke, sp, (2.0, y), (4.0, y));
                icon_line(stroke, sp, (12.0, y), (14.0, y));
            }
            if icon == Icon::PlaceAuto {
                icon_poly(
                    fill,
                    sp,
                    &[
                        (19.0, 22.0),
                        (15.5, 16.0),
                        (18.5, 16.0),
                        (16.5, 11.0),
                        (21.5, 18.0),
                        (18.5, 18.0),
                    ],
                    true,
                );
            } else {
                icon_poly(
                    fill,
                    sp,
                    &[
                        (15.0, 15.0),
                        (15.0, 4.0),
                        (17.5, 6.5),
                        (19.5, 2.5),
                        (21.0, 3.3),
                        (19.0, 7.3),
                        (22.0, 7.3),
                    ],
                    true,
                );
            }
        }
        Icon::Angles45 | Icon::Angles90 | Icon::AnyAngle => {
            let way: &[(f32, f32)] = match icon {
                Icon::Angles45 => &[(3.0, 5.0), (9.0, 5.0), (16.0, 12.0), (16.0, 20.0)],
                Icon::Angles90 => &[(3.0, 5.0), (16.0, 5.0), (16.0, 20.0)],
                _ => &[(3.0, 5.0), (11.0, 9.5), (16.0, 20.0)],
            };
            icon_poly(stroke, sp, way, false);
            let (a, b) = (way[0], way[way.len() - 1]);
            icon_dot(fill, sp.pt(a.0, a.1), 2.2 * sp_scale(sp));
            icon_dot(fill, sp.pt(b.0, b.1), 2.2 * sp_scale(sp));
        }
        Icon::AngleArcs => {
            // Two straight pieces and a curve that runs from one to the
            // other, bent towards where they'd meet.
            let (from, corner, to) = ((7.1_f32, 5.8_f32), (14.0, 7.0), (15.1, 13.9));
            let mut way = vec![(3.0, 5.0)];
            way.extend((0..=8).map(|k| {
                let t = k as f32 / 8.0;
                let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                (
                    a * from.0 + b * corner.0 + c * to.0,
                    a * from.1 + b * corner.1 + c * to.1,
                )
            }));
            way.push((16.0, 20.0));
            icon_poly(stroke, sp, &way, false);
            icon_dot(fill, sp.pt(3.0, 5.0), 2.2 * sp_scale(sp));
            icon_dot(fill, sp.pt(16.0, 20.0), 2.2 * sp_scale(sp));
        }
        Icon::PushAside | Icon::PushNot => {
            // An arrow from the left at an upright track, which gives way
            // round its tip, or stays straight and stops it.
            let (tip, track): (f32, &[(f32, f32)]) = if icon == Icon::PushAside {
                let bent = &[
                    (13.0, 21.0),
                    (13.0, 18.5),
                    (19.5, 14.5),
                    (19.5, 9.5),
                    (13.0, 5.5),
                    (13.0, 3.0),
                ];
                (15.0, bent)
            } else {
                (13.0, &[(17.5, 21.0), (17.5, 3.0)])
            };
            icon_poly(stroke, sp, track, false);
            icon_line(stroke, sp, (3.0, 12.0), (tip, 12.0));
            let back = tip - 4.0;
            icon_poly(stroke, sp, &[(back, 16.0), (tip, 12.0), (back, 8.0)], false);
        }
        Icon::ViaInPad => {
            // A pad with a via (a ring) in its middle.
            icon_poly(stroke, sp, &rounded_rect(3.0, 4.5, 21.0, 19.5, 2.0), true);
            icon_arc(stroke, sp, 12.0, 12.0, 3.8, 0.0, pi * 2.0);
        }
        Icon::ViaBesidePad => {
            // A smaller pad, and the via out to its right on a short track.
            icon_poly(stroke, sp, &rounded_rect(2.5, 5.5, 10.5, 18.5, 1.5), true);
            icon_line(stroke, sp, (10.5, 12.0), (14.2, 12.0));
            icon_arc(stroke, sp, 18.0, 12.0, 3.8, 0.0, pi * 2.0);
        }
        Icon::EngineTopo => {
            // A triangle cut into four: free space triangulated.
            icon_poly(stroke, sp, &[(3.0, 4.0), (21.0, 4.0), (12.0, 20.0)], true);
            icon_poly(stroke, sp, &[(7.5, 12.0), (16.5, 12.0), (12.0, 4.0)], true);
        }
        Icon::EngineMaze => {
            // A grid of dots, a path stepping along it between two ends.
            let s = sp_scale(sp);
            for x in [5.0, 12.0, 19.0] {
                for y in [5.0, 12.0, 19.0] {
                    icon_dot(fill, sp.pt(x, y), 1.1 * s);
                }
            }
            let way = [
                (5.0, 5.0),
                (12.0, 5.0),
                (12.0, 12.0),
                (19.0, 12.0),
                (19.0, 19.0),
            ];
            icon_poly(stroke, sp, &way, false);
            icon_dot(fill, sp.pt(5.0, 5.0), 2.2 * s);
            icon_dot(fill, sp.pt(19.0, 19.0), 2.2 * s);
        }
        Icon::EngineBest => {
            // A five-pointed star.
            let star: Vec<(f32, f32)> = (0..10)
                .map(|k| {
                    let r = if k % 2 == 0 { 9.5 } else { 4.0 };
                    let a = pi / 2.0 + pi * k as f32 / 5.0;
                    (12.0 + r * a.cos(), 11.5 + r * a.sin())
                })
                .collect();
            icon_poly(stroke, sp, &star, true);
        }
        Icon::RouteWays => {
            // A winding track between two dots; `faint_shape` has the other.
            let track = [
                (4.0, 4.0),
                (4.0, 10.0),
                (11.0, 10.0),
                (15.0, 6.0),
                (20.0, 6.0),
                (20.0, 16.0),
            ];
            icon_poly(stroke, sp, &track, false);
            ends(fill, sp, track[0], track[5], 2.4);
        }
        Icon::RouteOpen => {
            // A dashed line between two dots.
            dashed(stroke, sp, (5.0, 5.0), (19.0, 19.0), 2.4);
            ends(fill, sp, (5.0, 5.0), (19.0, 19.0), 2.6);
        }
        Icon::RouteSelected => {
            // The corners of a frame round a short track.
            for (x, y) in [(3.0, 3.0), (21.0, 3.0), (21.0, 21.0), (3.0, 21.0)] {
                let inward = |v: f32| if v < 12.0 { v + 5.0 } else { v - 5.0 };
                icon_poly(stroke, sp, &[(x, inward(y)), (x, y), (inward(x), y)], false);
            }
            icon_line(stroke, sp, (8.5, 8.5), (15.5, 15.5));
            ends(fill, sp, (8.5, 8.5), (15.5, 15.5), 2.0);
        }
        Icon::RouteBoard => {
            // A board's outline with a track in it.
            let outline = [(3.0, 4.0), (21.0, 4.0), (21.0, 20.0), (3.0, 20.0)];
            icon_poly(stroke, sp, &outline, true);
            let track = [(7.5, 8.5), (11.0, 8.5), (16.5, 14.0), (16.5, 15.5)];
            icon_poly(stroke, sp, &track, false);
            ends(fill, sp, track[0], track[3], 1.9);
        }
        Icon::StopRoute => {
            // A track, level, 45° and upright, between two dots.
            let track = [(4.0, 5.0), (10.0, 5.0), (17.0, 12.0), (17.0, 20.0)];
            icon_poly(stroke, sp, &track, false);
            ends(fill, sp, track[0], track[3], 2.4);
        }
        Icon::StopImprove => {
            // The long way round, dashed, over the straight one.
            let round = [(4.0, 6.0), (4.0, 15.0), (8.0, 19.0), (16.0, 19.0)];
            for w in round.windows(2) {
                dashed(stroke, sp, w[0], w[1], 2.0);
            }
            dashed(stroke, sp, (16.0, 19.0), (20.0, 15.0), 2.0);
            dashed(stroke, sp, (20.0, 15.0), (20.0, 6.0), 2.0);
            icon_line(stroke, sp, (4.0, 6.0), (20.0, 6.0));
            ends(fill, sp, (4.0, 6.0), (20.0, 6.0), 2.4);
        }
        Icon::StopCombine => {
            // Two ways joining in one arrow.
            icon_poly(
                stroke,
                sp,
                &[(4.0, 19.0), (11.0, 12.0), (20.0, 12.0)],
                false,
            );
            icon_line(stroke, sp, (4.0, 5.0), (11.0, 12.0));
            icon_poly(
                stroke,
                sp,
                &[(16.0, 16.0), (20.0, 12.0), (16.0, 8.0)],
                false,
            );
            ends(fill, sp, (4.0, 19.0), (4.0, 5.0), 2.2);
        }
        Icon::LaidRoutes => {
            // An upright track, and an arrow away from it each side.
            icon_line(stroke, sp, (12.0, 3.0), (12.0, 21.0));
            icon_line(stroke, sp, (8.5, 12.0), (2.5, 12.0));
            icon_poly(stroke, sp, &[(5.5, 15.0), (2.5, 12.0), (5.5, 9.0)], false);
            icon_line(stroke, sp, (15.5, 12.0), (21.5, 12.0));
            icon_poly(
                stroke,
                sp,
                &[(18.5, 15.0), (21.5, 12.0), (18.5, 9.0)],
                false,
            );
        }
        Icon::AsRouted | Icon::Neater => {
            // Three tracks up a step, bottom to top: turning together, or
            // apart, the middle one in two goes.
            let neater = icon == Icon::Neater;
            let turns = if neater {
                [10.0, 8.0, 6.0]
            } else {
                [14.0, 6.0, 3.0]
            };
            for (n, x) in turns.into_iter().enumerate() {
                let y = 3.5 + 5.0 * n as f32;
                let mut way = vec![(3.0, y), (x, y)];
                let mut from = x;
                if !neater && n == 1 {
                    way.extend([(x + 2.5, y + 2.5), (x + 7.0, y + 2.5)]);
                    from += 4.5;
                }
                way.extend([(from + 7.0, y + 7.0), (21.0, y + 7.0)]);
                icon_poly(stroke, sp, &way, false);
            }
        }
        Icon::UsualVias => {
            // One via: a ring round its hole.
            icon_arc(stroke, sp, 12.0, 12.0, 7.5, 0.0, pi * 2.0);
            icon_arc(stroke, sp, 12.0, 12.0, 3.0, 0.0, pi * 2.0);
        }
        Icon::SmallerVias => {
            // The same, and a small one below it to the right.
            icon_arc(stroke, sp, 8.5, 14.5, 6.0, 0.0, pi * 2.0);
            icon_arc(stroke, sp, 8.5, 14.5, 2.2, 0.0, pi * 2.0);
            icon_arc(stroke, sp, 18.5, 6.0, 3.0, 0.0, pi * 2.0);
        }
        Icon::LayDown => {
            // An arrow down onto a level track between two dots.
            icon_line(stroke, sp, (12.0, 21.0), (12.0, 9.5));
            let head = [(7.5, 14.0), (12.0, 9.5), (16.5, 14.0)];
            icon_poly(stroke, sp, &head, false);
            icon_line(stroke, sp, (4.0, 4.5), (20.0, 4.5));
            ends(fill, sp, (4.0, 4.5), (20.0, 4.5), 2.2);
        }
        Icon::ShowBundle => {
            // Three lines gathered into one and parted again.
            let s = sp_scale(sp);
            for y in [5.0, 12.0, 19.0] {
                icon_line(stroke, sp, (3.0, y), (8.0, 12.0));
                icon_line(stroke, sp, (16.0, 12.0), (21.0, y));
                icon_dot(fill, sp.pt(3.0, y), 1.5 * s);
                icon_dot(fill, sp.pt(21.0, y), 1.5 * s);
            }
            icon_line(stroke, sp, (8.0, 12.0), (16.0, 12.0));
        }
        Icon::ShowCongestion => {
            // Lines crossing where a solid spot marks the crowding.
            icon_line(stroke, sp, (3.0, 5.0), (21.0, 19.0));
            icon_line(stroke, sp, (3.0, 19.0), (21.0, 5.0));
            icon_line(stroke, sp, (3.0, 12.0), (21.0, 12.0));
            icon_line(stroke, sp, (12.0, 3.0), (12.0, 21.0));
            icon_dot(fill, sp.pt(12.0, 12.0), 4.0 * sp_scale(sp));
        }
        Icon::ShowRouter => {
            // A dashed route, level, 45° and upright, between two ends.
            let way = [(3.0, 5.0), (10.0, 5.0), (17.0, 12.0), (17.0, 20.0)];
            for w in way.windows(2) {
                dashed(stroke, sp, w[0], w[1], 2.2);
            }
            let s = sp_scale(sp);
            icon_dot(fill, sp.pt(3.0, 5.0), 2.2 * s);
            icon_dot(fill, sp.pt(17.0, 20.0), 2.2 * s);
        }
        Icon::Rematch => {
            // Two arcs chasing each other round a dot.
            icon_arc(stroke, sp, 12.0, 12.0, 8.0, 0.1 * pi, 0.85 * pi);
            icon_arc(stroke, sp, 12.0, 12.0, 8.0, 1.1 * pi, 1.85 * pi);
            icon_poly(
                stroke,
                sp,
                &[(20.5, 19.5), (19.6, 14.5), (14.8, 15.6)],
                false,
            );
            icon_poly(stroke, sp, &[(3.5, 4.5), (4.4, 9.5), (9.2, 8.4)], false);
            icon_dot(fill, sp.pt(12.0, 12.0), 2.2 * sp_scale(sp));
        }
        Icon::Reroute => {
            // A track rising to the right, under an arrow curling to it.
            let track = [(3.5, 5.5), (9.5, 5.5), (15.5, 14.5), (20.5, 14.5)];
            icon_poly(stroke, sp, &track, false);
            icon_arc(stroke, sp, 10.0, 13.5, 6.0, 0.5 * pi, pi);
            icon_poly(stroke, sp, &[(7.5, 22.0), (10.5, 19.5), (7.5, 17.0)], false);
        }
        Icon::SplitTrack => {
            // A level track with a gap, and a cut through the gap.
            icon_line(stroke, sp, (3.0, 12.0), (8.5, 12.0));
            icon_line(stroke, sp, (15.5, 12.0), (21.0, 12.0));
            icon_line(stroke, sp, (12.0, 4.0), (12.0, 20.0));
        }
        Icon::Paint => {
            // A roller, its frame bent back to the handle.
            let roller = [(3.5, 14.5), (17.0, 14.5), (17.0, 20.5), (3.5, 20.5)];
            icon_poly(stroke, sp, &roller, true);
            let frame = [
                (17.0, 17.5),
                (20.5, 17.5),
                (20.5, 11.0),
                (11.5, 11.0),
                (11.5, 8.5),
            ];
            icon_poly(stroke, sp, &frame, false);
            icon_poly(
                fill,
                sp,
                &[(10.0, 2.5), (13.0, 2.5), (13.0, 8.5), (10.0, 8.5)],
                true,
            );
        }
        Icon::Fix => {
            // An open spanner, its jaw up and to the right.
            icon_line(stroke, sp, (4.0, 4.0), (12.6, 12.6));
            icon_arc(stroke, sp, 16.0, 16.0, 4.8, 0.5 * pi, 2.0 * pi);
        }
        Icon::Trim => {
            // Scissors, their handles at the left and points at the right.
            for (y, tip) in [(6.0, 18.5), (18.0, 5.5)] {
                icon_arc(stroke, sp, 6.0, y, 2.8, 0.0, 2.0 * pi);
                let up = if tip > y { 1.7 } else { -1.7 };
                icon_line(stroke, sp, (8.3, y + up), (20.5, tip));
            }
        }
        Icon::Shorten => {
            // An arrow in from the bottom left and one from the top right.
            for (tail, tip) in [(3.5, 10.0), (20.5, 14.0)] {
                let back = if tail < tip { -5.5 } else { 5.5 };
                icon_line(stroke, sp, (tail, tail), (tip, tip));
                let head = [(tip + back, tip), (tip, tip), (tip, tip + back)];
                icon_poly(stroke, sp, &head, false);
            }
        }
        Icon::SelectNone => {
            // The corners of a frame, with a cross in it.
            for (x, y, dx, dy) in [
                (3.5, 3.5, 4.0, 4.0),
                (20.5, 3.5, -4.0, 4.0),
                (20.5, 20.5, -4.0, -4.0),
                (3.5, 20.5, 4.0, -4.0),
            ] {
                icon_poly(stroke, sp, &[(x + dx, y), (x, y), (x, y + dy)], false);
            }
            icon_line(stroke, sp, (8.5, 8.5), (15.5, 15.5));
            icon_line(stroke, sp, (8.5, 15.5), (15.5, 8.5));
        }
        Icon::OpenOutside => {
            let open_box = [
                (11.0, 18.0),
                (4.0, 18.0),
                (4.0, 4.0),
                (18.0, 4.0),
                (18.0, 11.0),
            ];
            icon_poly(stroke, sp, &open_box, false);
            icon_line(stroke, sp, (10.0, 10.0), (20.0, 20.0));
            icon_poly(
                stroke,
                sp,
                &[(14.0, 20.0), (20.0, 20.0), (20.0, 14.0)],
                false,
            );
        }
        Icon::SwapPins => {
            // An arrow to the right above one to the left.
            icon_line(stroke, sp, (4.0, 16.0), (20.0, 16.0));
            icon_poly(
                stroke,
                sp,
                &[(16.0, 20.0), (20.0, 16.0), (16.0, 12.0)],
                false,
            );
            icon_line(stroke, sp, (20.0, 8.0), (4.0, 8.0));
            icon_poly(stroke, sp, &[(8.0, 12.0), (4.0, 8.0), (8.0, 4.0)], false);
        }
        Icon::Plus => {
            icon_line(stroke, sp, (12.0, 5.0), (12.0, 19.0));
            icon_line(stroke, sp, (5.0, 12.0), (19.0, 12.0));
        }
        Icon::Search => {
            // A magnifying glass: a lens with its handle to the bottom right.
            icon_arc(stroke, sp, 10.0, 14.0, 6.5, 0.0, std::f32::consts::TAU);
            icon_line(stroke, sp, (14.8, 9.2), (20.5, 3.5));
        }
        Icon::Pencil => {
            // A pencil lying corner to corner, its point at the bottom left.
            icon_poly(
                stroke,
                sp,
                &[
                    (4.0, 4.0),
                    (5.0, 8.5),
                    (15.5, 19.0),
                    (19.0, 15.5),
                    (8.5, 5.0),
                ],
                true,
            );
            icon_line(stroke, sp, (5.0, 8.5), (8.5, 5.0));
            icon_line(stroke, sp, (13.0, 16.5), (16.5, 13.0));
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
        _ => {}
    }
}

/// The corners of an axis-aligned rectangle, anticlockwise.
pub(super) fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> [(f32, f32); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// The outline of a rectangle with corners rounded to radius `r`,
/// anticlockwise from the bottom edge.
fn rounded_rect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 6;
    let corners = [
        (x1 - r, y0 + r, -std::f32::consts::FRAC_PI_2),
        (x1 - r, y1 - r, 0.0),
        (x0 + r, y1 - r, std::f32::consts::FRAC_PI_2),
        (x0 + r, y0 + r, std::f32::consts::PI),
    ];
    let mut points = Vec::with_capacity(4 * (STEPS + 1));
    for (cx, cy, start) in corners {
        for k in 0..=STEPS {
            let a = start + std::f32::consts::FRAC_PI_2 * k as f32 / STEPS as f32;
            points.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    points
}

/// Screen pixels per icon unit.
pub(super) fn sp_scale(sp: &IconSpace) -> f32 {
    let a: f32 = sp.pt(0.0, 0.0).x.into();
    let b: f32 = sp.pt(1.0, 0.0).x.into();
    b - a
}

/// A dot of radius `r` at each end of a track.
fn ends(fill: &mut PathBuilder, sp: &IconSpace, a: (f32, f32), b: (f32, f32), r: f32) {
    for (x, y) in [a, b] {
        icon_dot(fill, sp.pt(x, y), r * sp_scale(sp));
    }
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
