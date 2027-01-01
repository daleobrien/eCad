//! The tool in hand ([`Tool`]), holding what it has drawn so far. There is
//! one at a time: taking one up puts the last away, with its corners. Pan
//! is beside it in [`Hand`], as it moves the view while a tool stays in hand.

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

/// What an outline being drawn is of.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outlined {
    Pour,
    Keepout,
    /// A hole in the board: its corners, or `round` while the button's held
    /// from its first point, a circle round that.
    Cutout {
        round: bool,
    },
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
    /// Drawing the outline of a pour, a keep-out or a cut-out.
    Outline { of: Outlined, line: Stroke },
    /// Each click drops a via; the next would go at `cursor`.
    Via { cursor: Option<Pt> },
    /// A click drops a text of the user's own on the board, at `cursor`.
    BoardText { cursor: Option<Pt> },
    /// Drawing a footprint.
    Draft { tool: DraftTool, line: Stroke },
}

impl Tool {
    /// The kind of shape being placed.
    pub(crate) fn placing(&self) -> Option<PrimitiveKind> {
        match self {
            Self::Place { kind, .. } => Some(*kind),
            _ => None,
        }
    }

    /// Whether it's the wire tool, laying `kind`.
    pub(crate) fn lays(&self, kind: PrimitiveKind) -> bool {
        matches!(self, Self::Wire { kind: laid, .. } if *laid == kind)
    }

    /// What's being outlined.
    pub(crate) fn outlining(&self) -> Option<Outlined> {
        match self {
            Self::Outline { of, .. } => Some(*of),
            _ => None,
        }
    }

    /// The circle being dragged out for a cut-out: its centre and radius.
    pub(crate) fn round_cutout(&self) -> Option<(Pt, f64)> {
        let Self::Outline {
            of: Outlined::Cutout { round: true },
            line,
        } = self
        else {
            return None;
        };
        let centre = *line.points.first()?;
        Some((centre, centre.distance(line.cursor?)))
    }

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

    pub(crate) fn is_outline(&self) -> bool {
        matches!(self, Self::Outline { .. })
    }

    /// The outline being drawn.
    pub(crate) fn outline(&self) -> Option<&Stroke> {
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
}

/// What's in hand: the tool, and whether dragging moves the view instead.
/// A tool is taken up or put down whole; what it has drawn can be drawn on
/// with, but not turned into another tool.
#[derive(Default)]
pub(crate) struct Hand {
    tool: Tool,
    /// Dragging anywhere moves the view, whatever tool is in hand.
    pans: bool,
}

impl Hand {
    /// The tool in hand.
    pub(crate) fn tool(&self) -> &Tool {
        &self.tool
    }

    /// Whether dragging anywhere moves the view.
    pub(crate) fn pans(&self) -> bool {
        self.pans
    }

    /// Take up `tool`, putting away the one in hand, and Pan.
    pub(crate) fn take_up(&mut self, tool: Tool) {
        self.pans = false;
        self.tool = tool;
    }

    /// Put away the tool in hand, with what it has drawn. Pan stays as it is.
    pub(crate) fn put_down(&mut self) {
        self.tool = Tool::Select;
    }

    /// Put away the shape being placed. Returns whether there was one.
    pub(crate) fn stop_placing(&mut self) -> bool {
        let placing = self.tool.placing().is_some();
        if placing {
            self.put_down();
        }
        placing
    }

    /// Put away the wire tool, if it's the one in hand.
    pub(crate) fn put_down_wire(&mut self) {
        if self.tool.is_wire() {
            self.put_down();
        }
    }

    /// Turn Pan on or off. A tool on the board stays in hand, to go on after.
    pub(crate) fn toggle_pan(&mut self) {
        if !self.tool.on_board() {
            self.put_down();
        }
        self.pans = !self.pans;
    }

    /// Turn Pan on with the tool kept in hand, as only a board's is otherwise.
    #[cfg(test)]
    pub(crate) fn pan_with_tool(&mut self) {
        self.pans = true;
    }

    /// Esc while laying a wire or a route or drawing an outline: drop the
    /// corners so far, or with none put the tool away.
    pub(crate) fn step_back(&mut self) {
        let line = match &mut self.tool {
            Tool::Wire { line, .. } | Tool::Route(line) | Tool::Outline { line, .. } => Some(line),
            _ => None,
        };
        match line {
            Some(line) if !line.points.is_empty() => line.clear(),
            _ => self.put_down(),
        }
    }

    // MARK: - Drawing with the tool

    /// The wire or bus being laid, to add to.
    pub(crate) fn wire_mut(&mut self) -> Option<&mut Stroke> {
        match &mut self.tool {
            Tool::Wire { line, .. } => Some(line),
            _ => None,
        }
    }

    /// Finish the wire or bus: its corners, and which it is. The tool stays
    /// in hand, for the next.
    pub(crate) fn take_wire(&mut self) -> Option<(PrimitiveKind, Vec<Pt>)> {
        match &mut self.tool {
            Tool::Wire { kind, line } => Some((*kind, std::mem::take(line).points)),
            _ => None,
        }
    }

    /// The route's corners, to add to.
    pub(crate) fn route_mut(&mut self) -> Option<&mut Stroke> {
        match &mut self.tool {
            Tool::Route(line) => Some(line),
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

    /// The pour's or keep-out's outline being drawn, to add to.
    pub(crate) fn outline_mut(&mut self) -> Option<&mut Stroke> {
        match &mut self.tool {
            Tool::Outline { line, .. } => Some(line),
            _ => None,
        }
    }

    /// The cut-out being drawn is a circle while the button's held from its
    /// first point.
    pub(crate) fn hold_round(&mut self, held: bool) {
        if let Tool::Outline {
            of: Outlined::Cutout { round },
            ..
        } = &mut self.tool
        {
            *round = held;
        }
    }

    /// The shape a footprint tool is drawing, to add to.
    pub(crate) fn draft_mut(&mut self) -> Option<&mut Stroke> {
        match &mut self.tool {
            Tool::Draft { line, .. } => Some(line),
            _ => None,
        }
    }

    // MARK: - Following the pointer

    /// The pointer is over the sheet, or not (`over`): show the shape being
    /// placed there. Whether one is.
    pub(crate) fn place_over(&mut self, over: bool) -> bool {
        let Tool::Place { shown, .. } = &mut self.tool else {
            return false;
        };
        *shown = over;
        true
    }

    /// The next via would go at `at`.
    pub(crate) fn via_at(&mut self, at: Pt) {
        if let Tool::Via { cursor } = &mut self.tool {
            *cursor = Some(at);
        }
    }

    /// The board text in hand would go at `at`. Whether that's a change.
    pub(crate) fn board_text_at(&mut self, at: Option<Pt>) -> bool {
        match &mut self.tool {
            Tool::BoardText { cursor } if *cursor != at => {
                *cursor = at;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Hand, Stroke, Tool};
    use ecad_core::Pt;

    #[test]
    fn only_a_route_has_route_corners() {
        let at = Pt::new(1.0, 2.0);
        let mut hand = Hand::default();
        hand.take_up(Tool::Via { cursor: None });
        hand.route_from(at);
        assert_eq!(*hand.tool(), Tool::Via { cursor: None });
        assert!(hand.tool().on_board() && hand.tool().route_points().is_empty());

        hand.take_up(Tool::Route(Stroke::default()));
        hand.route_from(at);
        assert_eq!(hand.tool().route_points(), [at]);
        assert_eq!(hand.tool().route_cursor(), Some(at));
        hand.route_mut().unwrap().clear();
        assert_eq!(*hand.tool(), Tool::Route(Stroke::default()));
    }
}
