//! What each toolbar command does, in a sentence or two, for its tooltip.

use ecad_core::draft::PadKind;
use ecad_core::PrimitiveKind;

use super::item::ToolbarItem;

impl ToolbarItem {
    /// What the command does, shown under its name in its tooltip.
    pub(crate) fn help(self) -> &'static str {
        match self {
            ToolbarItem::ToggleLibrary => {
                "Show or hide the left panel: the activity chosen in the bar beside it (the library, \
                 Route, Check ...)."
            }
            ToolbarItem::ToggleInspector => {
                "Show or hide Properties: the details of what's selected, or of the sheet."
            }
            ToolbarItem::Select => "Pick, move and edit things. Esc gets you back here.",
            ToolbarItem::Pan => "Drag anywhere to move the view.",
            ToolbarItem::Place(kind) => place_help(kind),
            ToolbarItem::NoConnect => {
                "Click a pin's end to mark it as meant to be left open (✕), so the check \
                 doesn't report it. Click again to clear it."
            }
            ToolbarItem::Rotate => "Turn the selection a quarter turn.",
            ToolbarItem::Flip => "Mirror the selection left to right.",
            ToolbarItem::Fill => "Draw the selected shapes as outlines or filled in.",
            ToolbarItem::Group => "Join the selected items into one, to move as a whole.",
            ToolbarItem::Explode => {
                "Split a group or part into its pieces. Grouping them all again brings it back."
            }
            ToolbarItem::LineWidth => "The line width for new and selected lines.",
            ToolbarItem::LineStyle => "Solid, dashed, dotted or dash-dot lines.",
            ToolbarItem::Colour => "The colour for new and selected items.",
            ToolbarItem::ZoomOut => "See more of the sheet.",
            ToolbarItem::ZoomIn => "See the sheet larger.",
            ToolbarItem::ZoomToFit => {
                "Fit the selection, or everything drawn, to the window. Press again to go back."
            }
            ToolbarItem::Route => "Draw copper tracks: click from pad to pad. Esc stops.",
            ToolbarItem::Via => {
                "Place vias: click to drop one (V). While routing, drop a via and carry on on the other layer."
            }
            ToolbarItem::Pour => "Draw a copper pour: click its corners; click the first to close.",
            ToolbarItem::Layer => "The copper layer new tracks go on, drawn in front. Page Up is the top, Page Down the bottom, and L steps through them while routing. With a route going, a via takes it there.",
            ToolbarItem::OtherSide => {
                "Move the selected footprints and text to the other face of the board."
            }
            ToolbarItem::DeleteCopper => "Delete the selected tracks, vias and text.",
            ToolbarItem::BoardSettings => {
                "The board's settings: its size, scale, copper layers and manufacturing details."
            }
            ToolbarItem::Layers => {
                "Which layers show, which one you're working on, and how the others look."
            }
            ToolbarItem::ViewFromBelow => {
                "Look at the board from underneath, mirrored, and work on the bottom. Press again for the top. From below, in Layers, sets its colours."
            }
            ToolbarItem::Check => {
                "Check the design: open pins, clashing outputs, unpowered parts, and on the \
                 board, spacing, unrouted nets and overlapping parts."
            }
            ToolbarItem::BoardText => {
                "Click to put text on the board, printed on its silkscreen. Hold the button, or right-click it, to choose straight or curved."
            }
            ToolbarItem::DraftPad(PadKind::Smd) => {
                "Drop surface-mount pads, for a new footprint: copper on one face, no \
                 hole. Each click drops one, numbered on from the last."
            }
            ToolbarItem::DraftPad(PadKind::ThroughHole) => {
                "Drop through-hole pads, for a new footprint: plated copper round \
                 a hole. Each click drops one, numbered on from the last."
            }
            ToolbarItem::DraftPad(PadKind::Hole) => {
                "Drop bare holes, for mounting screws or pegs: drilled, with no copper."
            }
            ToolbarItem::DraftGrid => {
                "Drop a row or grid of pads at once, like a header's: click where the first goes. \
                 They're numbered along each row."
            },
            ToolbarItem::DraftShape(_) => {
                "Draw on a footprint layer (silkscreen, courtyard, fab or notes), picked in the \
                 Layers panel or the details. Click to start and to finish; an arc takes three \
                 clicks, and Esc stops."
            }
            ToolbarItem::SaveFootprint => {
                "Save the selected pads and drawing as a footprint in the library."
            }
            ToolbarItem::SavePart => {
                "Save the selection as a part in the library, grouping it and giving it a \
                 part's details first if need be."
            }
        }
    }
}

/// What placing a `kind` of item does.
fn place_help(kind: PrimitiveKind) -> &'static str {
    match kind {
        PrimitiveKind::Text => {
            "Click to place text. Hold the button, or right-click it, to choose straight or curved."
        }
        PrimitiveKind::Line => "Draw a straight line.",
        PrimitiveKind::Rectangle => "Click two opposite corners to draw a rectangle.",
        PrimitiveKind::Circle2pt => "Click the centre, then a point on the circle.",
        PrimitiveKind::Circle3pt => "Click three points the circle passes through.",
        PrimitiveKind::Arc2pt => "Draw an arc from its centre.",
        PrimitiveKind::Arc3pt => "Click the arc's start, a point on it, and its end.",
        PrimitiveKind::Bezier => "Draw a smooth curve.",
        PrimitiveKind::Pin => {
            "Place a pin: where a part connects. Its free end is where wires join it."
        }
        PrimitiveKind::Wire => {
            "Draw wires between pins: click to start and to bend; Esc ends it. Wires that \
             meet are joined."
        }
        PrimitiveKind::Bus => {
            "Draw a bus: a thick line carrying a set of nets, named by its text (D[0..7], \
             or SDA, SCL). Members leave it on wires named for them. Click to start and to \
             bend; Esc ends it."
        }
        PrimitiveKind::NetLabel => {
            "Name a net. Labels with the same name are joined, even on other sheets; power \
             and ground symbols are labels too."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ToolbarItem;

    #[test]
    fn every_command_has_help() {
        for item in ToolbarItem::all() {
            assert!(!item.help().is_empty(), "{item:?}");
        }
    }
}
