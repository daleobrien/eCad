use super::*;
use ecad_core::PinType;

/// A toolbar icon, drawn in code on a 24×24 grid (y up, like the Swift icons).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Icon {
    Select,
    Wire,
    /// A bus: a thick line with entries.
    Bus,
    ZoomIn,
    ZoomOut,
    Fit,
    Pan,
    Check,
    Text,
    Line,
    Rectangle,
    Circle2,
    Circle3,
    Arc2,
    Arc3,
    Bezier,
    Pin,
    NetLabel,
    Sidebar,
    Inspector,
    Rotate,
    /// A circling arrow, anticlockwise or clockwise: turn a quarter.
    TurnLeft,
    TurnRight,
    Flip,
    Fill,
    Group,
    Explode,
    Route,
    /// A hatched outline: draw a copper pour.
    Pour,
    Via,
    OtherSide,
    Trash,
    FromBelow,
    NoConnect,
    PadSmd,
    PadThrough,
    Hole,
    PadGrid,
    SaveFootprint,
    Pencil,
    Search,
    Eye,
    EyeOff,
    /// A plus: add one.
    Plus,
    /// A track bending in an arc: rounded corners.
    CornersRound,
    /// A track bending at a point: sharp corners.
    CornersSharp,
    /// Two thin tracks: as drawn.
    ExpandOff,
    /// The same two, thick: tracks made wide.
    ExpandWide,
    /// The same two, filling the square but a gap between: tracks expanded
    /// into all the free space.
    ExpandFill,
    /// A track widening into a via: teardrops on.
    TeardropOn,
    /// A track meeting a via squarely: teardrops off.
    TeardropOff,
    /// A part with a spark: footprints placed automatically.
    PlaceAuto,
    /// A part with a pointer: footprints placed by hand.
    PlaceByHand,
    /// A track in level, 45° and upright pieces.
    Angles45,
    /// A track in level and upright pieces.
    Angles90,
    /// A track at any angle.
    AnyAngle,
    /// A track at any angle, its bend an arc.
    AngleArcs,
    /// A track pushing another into a bend round it: push copper aside.
    PushAside,
    /// A track stopped by another: leave copper where it is.
    PushNot,
    /// A via in the middle of a pad: vias may go in pads.
    ViaInPad,
    /// A via beside a pad, a track between: vias stay out of pads.
    ViaBesidePad,
    /// A triangle cut into triangles: the Topological engine.
    EngineTopo,
    /// A stepped path over a grid of dots: the Maze engine.
    EngineMaze,
    /// A star: Best of all, every engine tried.
    EngineBest,
    /// A winding track, and fainter a longer way over the top: the Route
    /// button, which tries every way and keeps the best.
    RouteWays,
    /// A dashed line between two dots: the connections still open.
    RouteOpen,
    /// A short track in the corners of a frame: what's selected.
    RouteSelected,
    /// A track inside a board's outline: the whole board.
    RouteBoard,
    /// A track between two dots: stop after Route.
    StopRoute,
    /// A dashed detour over a straight track: stop after Improve.
    StopImprove,
    /// Two ways joining in one arrow: stop after Combine.
    StopCombine,
    /// An upright track with an arrow each side: laid routes may move.
    LaidRoutes,
    /// Three tracks that turn at places of their own, one twice: as routed.
    AsRouted,
    /// Three tracks that turn together: laid neater.
    Neater,
    /// One big via: all the usual size.
    UsualVias,
    /// A big via and a small one: smaller where it must be.
    SmallerVias,
    /// An arrow down onto a track: lay it when done.
    LayDown,
    /// Three lines joined into one and parted again: bundled connections.
    ShowBundle,
    /// Lines crossing over a solid spot: congestion.
    ShowCongestion,
    /// A dashed route between two ends: the new router's ghost.
    ShowRouter,
    /// An arrow leaving a box: open it outside eCad.
    OpenOutside,
    /// Two arrows, one each way: make a pin swap.
    SwapPins,
    /// Two arrows chasing round a track's via: lay again to match.
    Rematch,
    /// A track with an arrow curling over it: lay it again.
    Reroute,
    /// A track cut across: split it.
    SplitTrack,
    /// A paint roller: paint a layer.
    Paint,
    /// A spanner: fix what's faulty.
    Fix,
    /// Open scissors: trim dead copper.
    Trim,
    /// Two arrows closing in on each other: shorten tracks.
    Shorten,
    /// A frame's corners round a cross: select none.
    SelectNone,
    /// A solid square: pours shown solid.
    ShadeSolid,
    /// Two squares seen through each other: pours shown see-through.
    ShadeSeeThrough,
    /// A dotted square: pours shown faint.
    ShadeFaint,
    /// A square lined across: pours shown hatched.
    ShadeHatched,
    /// A slanted outline with a handle on each corner: shape a pour.
    PourShape,
    /// A board filled to its edge: a pour over all of it.
    PourWhole,
    /// Five vias spread out: stitch a pour.
    PourStitch,
    /// A cut-off piece crossed out: a pour's islands removed.
    IslandsRemove,
    /// A cut-off piece kept: a pour's islands kept.
    IslandsKeep,
    /// A pin's electrical type, as shown in the pin list.
    PinType(PinType),
}

impl Icon {
    pub fn for_kind(kind: PrimitiveKind) -> Icon {
        match kind {
            PrimitiveKind::Text => Icon::Text,
            PrimitiveKind::Line => Icon::Line,
            PrimitiveKind::Rectangle => Icon::Rectangle,
            PrimitiveKind::Circle2pt => Icon::Circle2,
            PrimitiveKind::Circle3pt => Icon::Circle3,
            PrimitiveKind::Arc2pt => Icon::Arc2,
            PrimitiveKind::Arc3pt => Icon::Arc3,
            PrimitiveKind::Bezier => Icon::Bezier,
            PrimitiveKind::Pin => Icon::Pin,
            PrimitiveKind::Wire => Icon::Wire,
            PrimitiveKind::NetLabel => Icon::NetLabel,
            PrimitiveKind::Bus => Icon::Bus,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Icon::Select => "Select",
            Icon::Wire => "Wire",
            Icon::Bus => "Bus",
            Icon::ZoomIn => "Zoom In",
            Icon::ZoomOut => "Zoom Out",
            Icon::Fit => "Zoom to Fit (selection, or the whole sheet)",
            Icon::Pan => "Pan (drag the sheet)",
            Icon::Check => "Check Design",
            Icon::Text => "Text",
            Icon::Line => "Line",
            Icon::Rectangle => "Rectangle",
            Icon::Circle2 => "Circle (2 points)",
            Icon::Circle3 => "Circle (3 points)",
            Icon::Arc2 => "Arc (2 points)",
            Icon::Arc3 => "Arc (3 points)",
            Icon::Bezier => "Curve",
            Icon::Pin => "Pin",
            Icon::NetLabel => "Net Label",
            Icon::Sidebar => "Library",
            Icon::Inspector => "Inspector",
            Icon::Rotate => "Rotate",
            Icon::TurnLeft => "Turn Left",
            Icon::TurnRight => "Turn Right",
            Icon::Flip => "Flip",
            Icon::Fill => "Outline / Solid",
            Icon::Group => "Group",
            Icon::Explode => "Explode",
            Icon::Route => "Route Tracks",
            Icon::Via => "Via",
            Icon::Pour => "Copper Pour",
            Icon::OtherSide => "Other Side",
            Icon::Trash => "Delete",
            Icon::FromBelow => "View from Below",
            Icon::NoConnect => "Not Connected (✕ on a pin)",
            Icon::PadSmd => "Surface-mount Pad",
            Icon::PadThrough => "Through-hole Pad",
            Icon::Hole => "Mounting Hole",
            Icon::PadGrid => "Row or Grid of Pads",
            Icon::SaveFootprint => "Save Footprint…",
            Icon::Pencil => "Edit",
            Icon::Search => "Search",
            Icon::Eye => "Shown",
            Icon::EyeOff => "Hidden",
            Icon::Plus => "Add",
            Icon::CornersRound => "Rounded corners",
            Icon::CornersSharp => "Sharp corners",
            Icon::ExpandOff => "Tracks as drawn",
            Icon::ExpandWide => "Wide tracks",
            Icon::ExpandFill => "Tracks filling free space",
            Icon::TeardropOn => "Teardrops on",
            Icon::TeardropOff => "Teardrops off",
            Icon::PlaceAuto => "Placed automatically",
            Icon::PlaceByHand => "Placed by hand",
            Icon::Angles90 => "0/90° tracks",
            Icon::Angles45 => "0/45/90° tracks",
            Icon::AnyAngle => "Any-angle tracks",
            Icon::AngleArcs => "Any-angle tracks with arcs",
            Icon::PushAside => "Push copper aside",
            Icon::PushNot => "Leave copper where it is",
            Icon::ViaInPad => "Vias in pads",
            Icon::ViaBesidePad => "Vias beside pads",
            Icon::EngineTopo => "Topological engine",
            Icon::EngineMaze => "Maze engine",
            Icon::EngineBest => "Best of all engines",
            Icon::RouteWays => "Route",
            Icon::RouteOpen => "Open connections",
            Icon::RouteSelected => "Selected",
            Icon::RouteBoard => "Whole board",
            Icon::StopRoute => "Route",
            Icon::StopImprove => "Improve",
            Icon::StopCombine => "Combine",
            Icon::LaidRoutes => "Laid routes",
            Icon::AsRouted => "As routed",
            Icon::Neater => "Neater",
            Icon::UsualVias => "Usual vias",
            Icon::SmallerVias => "Smaller vias",
            Icon::LayDown => "Lay when done",
            Icon::ShowBundle => "Bundle connections",
            Icon::ShowCongestion => "Show congestion",
            Icon::ShowRouter => "Show the new router",
            Icon::OpenOutside => "Open",
            Icon::SwapPins => "Swap",
            Icon::Rematch => "Re-route to match",
            Icon::Reroute => "Re-route",
            Icon::SplitTrack => "Split the track",
            Icon::Paint => "Paint layer",
            Icon::Fix => "Fix faulty",
            Icon::Trim => "Trim dead copper",
            Icon::Shorten => "Shorten tracks",
            Icon::SelectNone => "Select none",
            Icon::ShadeSolid => "Solid",
            Icon::ShadeSeeThrough => "See-through",
            Icon::ShadeFaint => "Faint",
            Icon::ShadeHatched => "Hatched",
            Icon::PourShape => "Shape it",
            Icon::PourWhole => "Fill the whole board",
            Icon::PourStitch => "Stitching vias",
            Icon::IslandsRemove => "Remove islands",
            Icon::IslandsKeep => "Keep islands",
            Icon::PinType(ty) => ty.title(),
        }
    }
}

/// Maps 24×24 icon coordinates (y up) onto the screen.
#[derive(Copy, Clone)]
pub(crate) struct IconSpace {
    left: f32,
    top: f32,
    s: f32,
}

impl IconSpace {
    pub(crate) fn pt(&self, x: f32, y: f32) -> Point<Pixels> {
        point(
            px(self.left + x * self.s),
            px(self.top + (24.0 - y) * self.s),
        )
    }
}

pub(crate) fn icon_line(pb: &mut PathBuilder, sp: &IconSpace, a: (f32, f32), b: (f32, f32)) {
    pb.move_to(sp.pt(a.0, a.1));
    pb.line_to(sp.pt(b.0, b.1));
}

pub(crate) fn icon_poly(pb: &mut PathBuilder, sp: &IconSpace, pts: &[(f32, f32)], close: bool) {
    for (i, p) in pts.iter().enumerate() {
        let q = sp.pt(p.0, p.1);
        if i == 0 {
            pb.move_to(q);
        } else {
            pb.line_to(q);
        }
    }
    if close {
        pb.close();
    }
}

pub(crate) fn icon_arc(
    pb: &mut PathBuilder,
    sp: &IconSpace,
    cx: f32,
    cy: f32,
    r: f32,
    a0: f32,
    a1: f32,
) {
    let steps = 30;
    for k in 0..=steps {
        let a = a0 + (a1 - a0) * k as f32 / steps as f32;
        let q = sp.pt(cx + r * a.cos(), cy + r * a.sin());
        if k == 0 {
            pb.move_to(q);
        } else {
            pb.line_to(q);
        }
    }
}

pub(crate) fn icon_dot(fill: &mut PathBuilder, center: Point<Pixels>, r: f32) {
    let cx: f32 = center.x.into();
    let cy: f32 = center.y.into();
    let steps = 12;
    for k in 0..steps {
        let a = k as f32 / steps as f32 * std::f32::consts::TAU;
        let p = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
        if k == 0 {
            fill.move_to(p);
        } else {
            fill.line_to(p);
        }
    }
    fill.close();
}

/// How strong the fainter part of an icon is beside the rest.
const FAINT: f32 = 0.5;

/// Draw `icon` centred in `bounds`.
pub fn paint_icon(
    icon: Icon,
    bounds: Bounds<Pixels>,
    color: Rgba,
    window: &mut Window,
    cx: &mut App,
) {
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    let ox: f32 = bounds.origin.x.into();
    let oy: f32 = bounds.origin.y.into();
    let s = w.min(h) / 24.0;
    let sp = IconSpace {
        left: ox + (w - 24.0 * s) / 2.0,
        top: oy + (h - 24.0 * s) / 2.0,
        s,
    };
    let stroke = (1.6 * s).max(1.0);
    let dot_r = 1.9 * s;
    let pi = std::f32::consts::PI;

    let mut stroke_pb = PathBuilder::stroke(px(stroke));
    let mut fill_pb = PathBuilder::fill();

    match icon {
        Icon::Select => {
            icon_poly(
                &mut fill_pb,
                &sp,
                &[
                    (7.0, 21.0),
                    (7.0, 5.0),
                    (11.0, 9.0),
                    (14.0, 3.5),
                    (17.0, 5.0),
                    (14.0, 10.5),
                    (19.0, 10.5),
                ],
                true,
            );
        }
        Icon::Wire => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(3.0, 6.0), (13.0, 6.0), (13.0, 18.0), (21.0, 18.0)],
                false,
            );
            icon_dot(&mut fill_pb, sp.pt(3.0, 6.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(13.0, 6.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(21.0, 18.0), dot_r);
        }
        Icon::Bus => {
            // The thick bar, and two members leaving it.
            icon_poly(
                &mut fill_pb,
                &sp,
                &[(3.0, 8.5), (21.0, 8.5), (21.0, 12.0), (3.0, 12.0)],
                true,
            );
            icon_poly(&mut stroke_pb, &sp, &[(8.0, 12.0), (8.0, 19.0)], false);
            icon_poly(&mut stroke_pb, &sp, &[(16.0, 12.0), (16.0, 19.0)], false);
            icon_dot(&mut fill_pb, sp.pt(8.0, 19.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(16.0, 19.0), dot_r);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            icon_arc(
                &mut stroke_pb,
                &sp,
                10.0,
                14.0,
                6.0,
                0.0,
                std::f32::consts::TAU,
            );
            icon_line(&mut stroke_pb, &sp, (14.2, 9.8), (20.0, 4.0));
            icon_line(&mut stroke_pb, &sp, (7.0, 14.0), (13.0, 14.0));
            if icon == Icon::ZoomIn {
                icon_line(&mut stroke_pb, &sp, (10.0, 11.0), (10.0, 17.0));
            }
        }
        Icon::Fit => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(4.0, 9.0), (4.0, 5.0), (8.0, 5.0)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(16.0, 5.0), (20.0, 5.0), (20.0, 9.0)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(20.0, 15.0), (20.0, 19.0), (16.0, 19.0)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(8.0, 19.0), (4.0, 19.0), (4.0, 15.0)],
                false,
            );
        }
        Icon::Pan => {
            icon_line(&mut stroke_pb, &sp, (12.0, 5.0), (12.0, 19.0));
            icon_line(&mut stroke_pb, &sp, (5.0, 12.0), (19.0, 12.0));
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(9.5, 16.5), (12.0, 19.0), (14.5, 16.5)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(9.5, 7.5), (12.0, 5.0), (14.5, 7.5)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(16.5, 9.5), (19.0, 12.0), (16.5, 14.5)],
                false,
            );
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(7.5, 9.5), (5.0, 12.0), (7.5, 14.5)],
                false,
            );
        }
        Icon::Check => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(5.0, 12.5), (10.0, 7.0), (19.0, 18.0)],
                false,
            );
        }
        Icon::Text => {
            draw_text_centered("Aa", sp.pt(12.0, 12.0), 14.0 * s, color, window, cx);
        }
        Icon::Line => {
            icon_line(&mut stroke_pb, &sp, (4.0, 5.0), (20.0, 19.0));
            icon_dot(&mut fill_pb, sp.pt(4.0, 5.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(20.0, 19.0), dot_r);
        }
        Icon::Rectangle => {
            icon_poly(
                &mut stroke_pb,
                &sp,
                &[(4.5, 6.5), (19.5, 6.5), (19.5, 17.5), (4.5, 17.5)],
                true,
            );
        }
        Icon::Circle2 => {
            icon_arc(
                &mut stroke_pb,
                &sp,
                12.0,
                12.0,
                8.0,
                0.0,
                std::f32::consts::TAU,
            );
            icon_dot(&mut fill_pb, sp.pt(12.0, 12.0), dot_r);
            let a = std::f32::consts::FRAC_PI_4;
            icon_dot(
                &mut fill_pb,
                sp.pt(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin()),
                dot_r,
            );
        }
        Icon::Circle3 => {
            icon_arc(
                &mut stroke_pb,
                &sp,
                12.0,
                12.0,
                8.0,
                0.0,
                std::f32::consts::TAU,
            );
            for a in [pi * 5.0 / 6.0, pi / 6.0, pi * 3.0 / 2.0] {
                icon_dot(
                    &mut fill_pb,
                    sp.pt(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin()),
                    dot_r,
                );
            }
        }
        Icon::Arc2 => {
            icon_arc(&mut stroke_pb, &sp, 6.0, 6.0, 13.0, 0.0, pi / 2.0);
            icon_dot(&mut fill_pb, sp.pt(6.0, 6.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(19.0, 6.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(6.0, 19.0), dot_r);
        }
        Icon::Arc3 => {
            icon_arc(&mut stroke_pb, &sp, 12.0, 7.0, 9.0, 0.0, pi);
            icon_dot(&mut fill_pb, sp.pt(3.0, 7.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(12.0, 16.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(21.0, 7.0), dot_r);
        }
        Icon::Bezier => {
            stroke_pb.move_to(sp.pt(3.0, 8.0));
            stroke_pb.cubic_bezier_to(sp.pt(21.0, 16.0), sp.pt(9.0, 23.0), sp.pt(15.0, 1.0));
            icon_dot(&mut fill_pb, sp.pt(3.0, 8.0), dot_r);
            icon_dot(&mut fill_pb, sp.pt(21.0, 16.0), dot_r);
        }
        Icon::Pin => {
            icon_line(&mut stroke_pb, &sp, (4.0, 12.0), (9.0, 12.0));
            icon_line(&mut stroke_pb, &sp, (15.0, 12.0), (21.0, 12.0));
            icon_dot(&mut fill_pb, sp.pt(4.0, 12.0), dot_r);
            draw_text_centered("1", sp.pt(12.0, 12.0), 9.0 * s, color, window, cx);
        }
        Icon::NetLabel => {
            icon_line(&mut stroke_pb, &sp, (3.0, 7.0), (21.0, 7.0));
            icon_dot(&mut fill_pb, sp.pt(3.0, 7.0), dot_r);
            draw_text_centered("NET", sp.pt(13.0, 12.0), 7.5 * s, color, window, cx);
        }
        Icon::Sidebar
        | Icon::Inspector
        | Icon::Rotate
        | Icon::TurnLeft
        | Icon::TurnRight
        | Icon::Flip
        | Icon::Fill
        | Icon::Group
        | Icon::Explode
        | Icon::Route
        | Icon::Pour
        | Icon::Via
        | Icon::OtherSide
        | Icon::Trash
        | Icon::FromBelow
        | Icon::NoConnect
        | Icon::PadSmd
        | Icon::PadThrough
        | Icon::Hole
        | Icon::PadGrid
        | Icon::SaveFootprint
        | Icon::Pencil
        | Icon::Search
        | Icon::Eye
        | Icon::EyeOff
        | Icon::Plus
        | Icon::CornersRound
        | Icon::CornersSharp
        | Icon::ExpandOff
        | Icon::ExpandWide
        | Icon::ExpandFill
        | Icon::TeardropOn
        | Icon::TeardropOff
        | Icon::PlaceAuto
        | Icon::PlaceByHand
        | Icon::Angles45
        | Icon::Angles90
        | Icon::AnyAngle
        | Icon::AngleArcs
        | Icon::PushAside
        | Icon::PushNot
        | Icon::ViaInPad
        | Icon::ViaBesidePad
        | Icon::EngineTopo
        | Icon::EngineMaze
        | Icon::EngineBest
        | Icon::RouteWays
        | Icon::RouteOpen
        | Icon::RouteSelected
        | Icon::RouteBoard
        | Icon::StopRoute
        | Icon::StopImprove
        | Icon::StopCombine
        | Icon::LaidRoutes
        | Icon::AsRouted
        | Icon::Neater
        | Icon::UsualVias
        | Icon::SmallerVias
        | Icon::LayDown
        | Icon::ShowBundle
        | Icon::ShowCongestion
        | Icon::ShowRouter
        | Icon::OpenOutside
        | Icon::SwapPins
        | Icon::Rematch
        | Icon::Reroute
        | Icon::SplitTrack
        | Icon::Paint
        | Icon::Fix
        | Icon::Trim
        | Icon::Shorten
        | Icon::SelectNone => {
            super::icons_actions::action_shape(icon, &mut stroke_pb, &mut fill_pb, &sp);
        }
        Icon::ShadeSolid
        | Icon::ShadeSeeThrough
        | Icon::ShadeFaint
        | Icon::ShadeHatched
        | Icon::PourShape
        | Icon::PourWhole
        | Icon::PourStitch
        | Icon::IslandsRemove
        | Icon::IslandsKeep => {
            super::icons_pour::pour_shape(icon, &mut stroke_pb, &mut fill_pb, &sp);
        }
        Icon::PinType(ty) => {
            super::icons_pin::pin_type_shape(ty, &mut stroke_pb, &mut fill_pb, &sp);
        }
    }

    // What's fainter goes under the rest.
    let mut faint_pb = PathBuilder::stroke(px(stroke));
    if super::icons_actions::faint_shape(icon, &mut faint_pb, &sp) {
        if let Ok(path) = faint_pb.build() {
            let a = color.a * FAINT;
            window.paint_path(path, Rgba { a, ..color });
        }
    }
    if let Ok(path) = stroke_pb.build() {
        window.paint_path(path, color);
    }
    if let Ok(path) = fill_pb.build() {
        window.paint_path(path, color);
    }
}
