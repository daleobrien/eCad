//! The mini-toolbar: a small row of buttons floating just above the
//! selection (see `sheet_view::mini_toolbar_view`). What it holds follows
//! what is selected. This is the pure part: the selection's kind, the
//! buttons for it, where the row goes, and whether it is on, which is the
//! user's choice, kept in `mini-toolbar.txt` in the
//! [state folder](crate::paths::state_dir), never in a drawing.

use crate::paths;
use ecad_core::disk;

/// The file in the state folder that says whether the mini-toolbar shows.
const CHOSEN_FILE: &str = "mini-toolbar.txt";

/// What is selected, as far as the mini-toolbar cares.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum SelectionKind {
    /// Nothing, or something with no buttons (several things, a via, ...).
    None,
    /// A track, alone.
    Track,
    /// A pad picked on the board, which a ratsnest line is picked by.
    PadOrRatsnest,
    /// A footprint, alone, on the board.
    BoardPart,
    /// A part, alone, in the schematic.
    SchematicPart,
    /// A wire, alone.
    Wire,
}

/// A button.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum MiniAction {
    Reroute,
    Width,
    Delete,
    Route,
    Tab,
    Rotate,
    Flip,
    ShowInSchematic,
    Replace,
    ShowOnBoard,
    NetName,
}

impl MiniAction {
    /// The button's text.
    pub(crate) fn label(self) -> &'static str {
        match self {
            MiniAction::Reroute => "Re-route",
            MiniAction::Width => "Width",
            MiniAction::Delete => "Delete",
            MiniAction::Route => "Route",
            MiniAction::Tab => "Tab",
            MiniAction::Rotate => "Rotate",
            MiniAction::Flip => "Flip",
            MiniAction::ShowInSchematic => "Show in schematic",
            MiniAction::Replace => "Replace",
            MiniAction::ShowOnBoard => "Show on board",
            MiniAction::NetName => "Net name",
        }
    }

    /// What the button does, for its tip.
    pub(crate) fn tip(self) -> &'static str {
        match self {
            MiniAction::Reroute => "Lay this track's route again with the new router",
            MiniAction::Width => "Type a new width for the track",
            MiniAction::Delete => "Delete the selection",
            MiniAction::Route => "Route the connections left from this pad",
            MiniAction::Tab => "Route from this pad to the nearest pad of its net, as Tab does",
            MiniAction::Rotate => "Turn a quarter turn (R)",
            MiniAction::Flip => "Put the footprint on the other side of the board",
            MiniAction::ShowInSchematic => "Select this part in the schematic and look at it",
            MiniAction::Replace => "Open Find and Replace",
            MiniAction::ShowOnBoard => "Select this part's footprint on the board and look at it",
            MiniAction::NetName => "Type a name for this wire's net",
        }
    }
}

/// The buttons for a selection, in order.
pub(crate) fn mini_actions(kind: SelectionKind) -> Vec<MiniAction> {
    use MiniAction::*;
    match kind {
        SelectionKind::None => Vec::new(),
        SelectionKind::Track => vec![Reroute, Width, Delete],
        SelectionKind::PadOrRatsnest => vec![Route, Tab],
        SelectionKind::BoardPart => vec![Rotate, Flip, ShowInSchematic],
        SelectionKind::SchematicPart => vec![Rotate, Replace, ShowOnBoard],
        SelectionKind::Wire => vec![NetName, Delete],
    }
}

/// The gap between the row and the selection, in pixels.
pub(crate) const GAP: f32 = 6.0;
/// The row's height.
pub(crate) const HEIGHT: f32 = 24.0;
/// The space between buttons, and round the row.
pub(crate) const SPACING: f32 = 2.0;
/// A button's width: its text's, and room either side.
pub(crate) fn button_width(action: MiniAction) -> f32 {
    action.label().chars().count() as f32 * 7.0 + 16.0
}

/// How wide the row for `actions` is.
pub(crate) fn row_width(actions: &[MiniAction]) -> f32 {
    let buttons: f32 = actions.iter().map(|a| button_width(*a)).sum();
    buttons + SPACING * (actions.len() as f32 + 1.0)
}

/// How far above a click the row sits, so it doesn't cover the cursor.
pub(crate) const CLICK_ABOVE: f32 = 14.0;
/// How far below a click the row sits, when there is no room above.
pub(crate) const CLICK_BELOW: f32 = 22.0;

/// Where the row's top left goes: centred above `selection` (left, top,
/// right, bottom, in window pixels), or below it if there isn't room above,
/// and kept inside `area` (left, top, right, bottom) either way. With a
/// `click` (window pixels), the row goes just above that point instead
/// (below it if there isn't room), centred on it.
pub(crate) fn place(
    selection: (f32, f32, f32, f32),
    size: (f32, f32),
    area: (f32, f32, f32, f32),
    click: Option<(f32, f32)>,
) -> (f32, f32) {
    let (left, top, right, bottom) = selection;
    let (w, h) = size;
    let (area_left, area_top, area_right, area_bottom) = area;
    let (x, y) = match click {
        Some((cx, cy)) => {
            let above = cy - CLICK_ABOVE - h;
            let y = if above >= area_top {
                above
            } else {
                cy + CLICK_BELOW
            };
            (cx - w / 2.0, y)
        }
        None => {
            let above = top - GAP - h;
            let y = if above >= area_top {
                above
            } else {
                bottom + GAP
            };
            ((left + right) / 2.0 - w / 2.0, y)
        }
    };
    // `max` last so a window too small for the row keeps its left edge.
    let x = x.min(area_right - w).max(area_left);
    let y = y.min(area_bottom - h).max(area_top);
    (x, y)
}

/// Whether the mini-toolbar shows: on unless the file says "off".
pub(crate) fn chosen() -> bool {
    let text = paths::state_dir()
        .and_then(|dir| disk::read_to_string(dir.join(CHOSEN_FILE)).ok())
        .unwrap_or_default();
    on_in(&text)
}

/// Remember the choice for next time. Not being able to is no matter: next
/// time starts with it on.
pub(crate) fn remember(on: bool) {
    if let Some(dir) = paths::state_dir() {
        if disk::create_dir_all(&dir).is_ok() {
            let text = if on { "on\n" } else { "off\n" };
            let _ = disk::write(dir.join(CHOSEN_FILE), text);
        }
    }
}

/// What the text of `mini-toolbar.txt` (its first line) says.
fn on_in(text: &str) -> bool {
    !text
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case("off")
}

#[cfg(test)]
mod tests {
    use super::MiniAction::*;
    use super::*;

    #[test]
    fn a_track_has_reroute_width_and_delete() {
        assert_eq!(mini_actions(SelectionKind::Track), [Reroute, Width, Delete]);
    }

    #[test]
    fn a_pad_or_ratsnest_line_has_route_and_tab() {
        assert_eq!(mini_actions(SelectionKind::PadOrRatsnest), [Route, Tab]);
    }

    #[test]
    fn a_board_part_has_rotate_flip_and_show_in_schematic() {
        assert_eq!(
            mini_actions(SelectionKind::BoardPart),
            [Rotate, Flip, ShowInSchematic]
        );
    }

    #[test]
    fn a_schematic_part_has_rotate_replace_and_show_on_board() {
        assert_eq!(
            mini_actions(SelectionKind::SchematicPart),
            [Rotate, Replace, ShowOnBoard]
        );
    }

    #[test]
    fn a_wire_has_net_name_and_delete() {
        assert_eq!(mini_actions(SelectionKind::Wire), [NetName, Delete]);
    }

    #[test]
    fn nothing_has_no_buttons() {
        assert!(mini_actions(SelectionKind::None).is_empty());
    }

    #[test]
    fn every_button_has_a_label_and_a_tip() {
        for kind in [
            SelectionKind::Track,
            SelectionKind::PadOrRatsnest,
            SelectionKind::BoardPart,
            SelectionKind::SchematicPart,
            SelectionKind::Wire,
        ] {
            for action in mini_actions(kind) {
                assert!(!action.label().is_empty() && !action.tip().is_empty());
            }
        }
    }

    const AREA: (f32, f32, f32, f32) = (100.0, 50.0, 900.0, 700.0);

    #[test]
    fn the_row_sits_above_the_selection_centred() {
        let (x, y) = place((400.0, 300.0, 500.0, 340.0), (200.0, 24.0), AREA, None);
        assert_eq!((x, y), (350.0, 300.0 - GAP - 24.0));
    }

    #[test]
    fn with_no_room_above_it_goes_below() {
        let (_, y) = place((400.0, 60.0, 500.0, 100.0), (200.0, 24.0), AREA, None);
        assert_eq!(y, 100.0 + GAP);
    }

    #[test]
    fn the_row_is_kept_inside_the_area() {
        let (x, _) = place((100.0, 300.0, 120.0, 340.0), (200.0, 24.0), AREA, None);
        assert_eq!(x, 100.0);
        let (x, _) = place((880.0, 300.0, 900.0, 340.0), (200.0, 24.0), AREA, None);
        assert_eq!(x, 700.0);
        // Below, with no room under either.
        let (_, y) = place((400.0, 60.0, 500.0, 700.0), (200.0, 24.0), AREA, None);
        assert_eq!(y, 700.0 - 24.0);
    }

    #[test]
    fn a_click_puts_the_row_just_above_it_centred() {
        // A long track: the selection's top is far from the click.
        let sel = (120.0, 300.0, 880.0, 304.0);
        let (x, y) = place(sel, (200.0, 24.0), AREA, Some((600.0, 400.0)));
        assert_eq!((x, y), (500.0, 400.0 - CLICK_ABOVE - 24.0));
        // Off the cursor: the row ends above the click.
        assert!(y + 24.0 < 400.0);
    }

    #[test]
    fn a_click_near_the_top_puts_the_row_below_it() {
        let (_, y) = place(
            (0.0, 0.0, 0.0, 0.0),
            (200.0, 24.0),
            AREA,
            Some((500.0, 60.0)),
        );
        assert_eq!(y, 60.0 + CLICK_BELOW);
    }

    #[test]
    fn a_click_by_an_edge_keeps_the_row_inside_the_area() {
        let (x, _) = place(
            (0.0, 0.0, 0.0, 0.0),
            (200.0, 24.0),
            AREA,
            Some((110.0, 400.0)),
        );
        assert_eq!(x, 100.0);
        let (x, y) = place(
            (0.0, 0.0, 0.0, 0.0),
            (200.0, 24.0),
            AREA,
            Some((895.0, 699.0)),
        );
        assert_eq!(x, 700.0);
        assert!(y + 24.0 <= 700.0);
    }

    #[test]
    fn a_row_is_as_wide_as_its_buttons() {
        let actions = mini_actions(SelectionKind::Wire);
        let buttons = button_width(NetName) + button_width(Delete);
        assert_eq!(row_width(&actions), buttons + SPACING * 3.0);
    }

    #[test]
    fn the_file_says_off_or_it_is_on() {
        assert!(on_in(""));
        assert!(on_in("on\n"));
        assert!(on_in("nonsense"));
        assert!(!on_in("off\n"));
        assert!(!on_in("  OFF  \nmore"));
    }
}
