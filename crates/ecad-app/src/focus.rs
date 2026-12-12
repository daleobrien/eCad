//! Focus: whether the editor is working on the schematic or on the board.
//! The toolbar's layout and the focus chip follow it. Pure, so it is tested
//! without a window.

use ecad_core::{BoardLayer, CopperLayer};

/// What the editor is working on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Focus {
    Schematic,
    Board,
}

/// The flags that decide the focus.
#[derive(Copy, Clone, Debug, Default)]
pub(crate) struct FocusInputs {
    /// The drawing has a board.
    pub(crate) has_board: bool,
    pub(crate) routing: bool,
    pub(crate) drawing_pour: bool,
    pub(crate) placing_via: bool,
    pub(crate) draft_tool: bool,
    pub(crate) board_selected: bool,
    /// The last click was in the board.
    pub(crate) in_pcb: bool,
}

/// Board when any board flag is set and there is a board; otherwise
/// Schematic.
pub(crate) fn focus_from(inputs: FocusInputs) -> Focus {
    let on_board = inputs.routing
        || inputs.drawing_pour
        || inputs.placing_via
        || inputs.draft_tool
        || inputs.board_selected
        || inputs.in_pcb;
    if on_board && inputs.has_board {
        Focus::Board
    } else {
        Focus::Schematic
    }
}

/// The chip's text: `(Board: Top)` with the active layer, or `(Schematic)`.
pub(crate) fn chip_text(focus: Focus, layer: BoardLayer) -> String {
    match focus {
        Focus::Schematic => "(Schematic)".to_string(),
        Focus::Board => format!("(Board: {})", layer_name(layer)),
    }
}

/// A layer's short name for the chip.
fn layer_name(layer: BoardLayer) -> String {
    match layer {
        BoardLayer::Copper(CopperLayer::Top) => "Top".to_string(),
        BoardLayer::Copper(CopperLayer::Bottom) => "Bottom".to_string(),
        other => other.title(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> FocusInputs {
        FocusInputs {
            has_board: true,
            ..FocusInputs::default()
        }
    }

    #[test]
    fn each_flag_alone_is_board() {
        let flags: [fn(&mut FocusInputs); 6] = [
            |i| i.routing = true,
            |i| i.drawing_pour = true,
            |i| i.placing_via = true,
            |i| i.draft_tool = true,
            |i| i.board_selected = true,
            |i| i.in_pcb = true,
        ];
        for set in flags {
            let mut inputs = board();
            set(&mut inputs);
            assert_eq!(focus_from(inputs), Focus::Board);
        }
    }

    #[test]
    fn no_flags_is_schematic() {
        assert_eq!(focus_from(board()), Focus::Schematic);
    }

    #[test]
    fn no_board_is_always_schematic() {
        let all = FocusInputs {
            has_board: false,
            routing: true,
            drawing_pour: true,
            placing_via: true,
            draft_tool: true,
            board_selected: true,
            in_pcb: true,
        };
        assert_eq!(focus_from(all), Focus::Schematic);
    }

    #[test]
    fn chip_names_the_layer() {
        let top = BoardLayer::Copper(CopperLayer::Top);
        assert_eq!(chip_text(Focus::Board, top), "(Board: Top)");
        assert_eq!(chip_text(Focus::Schematic, top), "(Schematic)");
    }
}
