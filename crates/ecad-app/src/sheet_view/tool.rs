//! The tool in hand ([`Tool`]), holding what it has drawn so far. There is
//! one at a time: taking one up puts the last away, with its corners. Pan
//! is apart (`SheetView::pan_mode`), as it moves the view while a tool
//! stays in hand.

use super::draft::DraftTool;
use super::*;

/// The corners clicked so far, and where the next would go.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Stroke {
    pub(crate) points: Vec<Pt>,
    pub(crate) cursor: Option<Pt>,
}

impl Stroke {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Tool {
    /// Picking and moving what's there.
    #[default]
    Select,
    /// Laying a wire, or a bus: `kind` says which.
    Wire { kind: PrimitiveKind, line: Stroke },
    /// Clicking a pin's end marks it not connected, or clears the mark.
    NoConnect,
    /// A shape picked from the toolbar, following the pointer until a click
    /// drops it; `shown` while the pointer is over the sheet.
    Place { kind: PrimitiveKind, shown: bool },
    /// Routing a track, in board millimetres. What it started on and the
    /// copper then are in `Routing::session`.
    Route(Stroke),
    /// Drawing the outline of a pour, or of a keep-out.
    Outline { keepout: bool, line: Stroke },
    /// Each click drops a via; the next would go at `cursor`.
    Via { cursor: Option<Pt> },
    /// A click drops a text of the user's own on the board, at `cursor`.
    BoardText { cursor: Option<Pt> },
    /// Drawing a footprint.
    Draft { tool: DraftTool, line: Stroke },
}

impl Tool {
    /// Whether the tool works on the board.
    pub(crate) fn on_board(&self) -> bool {
        matches!(
            self,
            Self::Route(_)
                | Self::Outline { .. }
                | Self::Via { .. }
                | Self::BoardText { .. }
                | Self::Draft { .. }
        )
    }

    pub(crate) fn is_wire(&self) -> bool {
        matches!(self, Self::Wire { .. })
    }

    /// The wire or bus being laid.
    pub(crate) fn wire_mut(&mut self) -> Option<&mut Stroke> {
        match self {
            Self::Wire { line, .. } => Some(line),
            _ => None,
        }
    }

    pub(crate) fn is_route(&self) -> bool {
        matches!(self, Self::Route(_))
    }

    /// The route's corners so far: none when not routing.
    pub(crate) fn route_points(&self) -> &[Pt] {
        match self {
            Self::Route(line) => &line.points,
            _ => &[],
        }
    }

    pub(crate) fn route_cursor(&self) -> Option<Pt> {
        match self {
            Self::Route(line) => line.cursor,
            _ => None,
        }
    }

    pub(crate) fn route_mut(&mut self) -> Option<&mut Stroke> {
        match self {
            Self::Route(line) => Some(line),
            _ => None,
        }
    }

    /// Start the route's corners again from `at`.
    pub(crate) fn route_from(&mut self, at: Pt) {
        if let Some(line) = self.route_mut() {
            line.points = vec![at];
            line.cursor = Some(at);
        }
    }

    pub(crate) fn is_outline(&self) -> bool {
        matches!(self, Self::Outline { .. })
    }

    /// The pour's or keep-out's outline being drawn.
    pub(crate) fn outline(&self) -> Option<&Stroke> {
        match self {
            Self::Outline { line, .. } => Some(line),
            _ => None,
        }
    }

    pub(crate) fn outline_mut(&mut self) -> Option<&mut Stroke> {
        match self {
            Self::Outline { line, .. } => Some(line),
            _ => None,
        }
    }

    pub(crate) fn is_via(&self) -> bool {
        matches!(self, Self::Via { .. })
    }

    pub(crate) fn is_board_text(&self) -> bool {
        matches!(self, Self::BoardText { .. })
    }

    /// The footprint tool in hand.
    pub(crate) fn draft(&self) -> Option<DraftTool> {
        match self {
            Self::Draft { tool, .. } => Some(*tool),
            _ => None,
        }
    }

    /// The shape a footprint tool is drawing.
    pub(crate) fn draft_mut(&mut self) -> Option<&mut Stroke> {
        match self {
            Self::Draft { line, .. } => Some(line),
            _ => None,
        }
    }
}

impl SheetView {
    /// Take up `tool`, putting away the one in hand, and Pan.
    pub(crate) fn take_up(&mut self, tool: Tool) {
        self.pan_mode = false;
        self.tool = tool;
    }

    /// Put away the wire tool, if it's the one in hand.
    pub(crate) fn put_down_wire(&mut self) {
        if self.tool.is_wire() {
            self.tool = Tool::Select;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Stroke, Tool};
    use ecad_core::Pt;

    #[test]
    fn only_a_route_has_route_corners() {
        let at = Pt::new(1.0, 2.0);
        let mut tool = Tool::Via { cursor: None };
        tool.route_from(at);
        assert_eq!(tool, Tool::Via { cursor: None });
        assert!(tool.on_board() && tool.route_points().is_empty());

        let mut tool = Tool::Route(Stroke::default());
        tool.route_from(at);
        assert_eq!(tool.route_points(), [at]);
        assert_eq!(tool.route_cursor(), Some(at));
        tool.route_mut().unwrap().clear();
        assert_eq!(tool, Tool::Route(Stroke::default()));
    }
}
