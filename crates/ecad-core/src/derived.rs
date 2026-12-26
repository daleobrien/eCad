//! What's worked out from a drawing once per change: its netlist, its
//! board's copper (counting the pours' fills, when given), the connections
//! still to route, and the finish (teardrops
//! and rounded corners). The app and the server both make it
//! here and keep it until the drawing changes; each caches it its own way.

use std::collections::HashMap;

use crate::board::Footprint;
use crate::connections::Connections;
use crate::corners::Finished;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::pour::Fill;
use crate::teardrop::Teardrop;
use crate::BoardCopper;

/// The drawing's netlist, and its board's copper and connections.
pub struct Derived {
    /// The footprints it was worked out with, by name.
    pub footprints: HashMap<String, Footprint>,
    pub netlist: Netlist,
    /// The board's copper, when the drawing has a board.
    pub copper: Option<BoardCopper>,
    /// The board's connections still to route (none without a board).
    pub connections: Connections,
    /// Its teardrops, when the board has them on.
    pub teardrops: Vec<Teardrop>,
    /// Its copper as it's made, when the board has rounded corners.
    pub finished: Option<Finished>,
}

impl Derived {
    /// The board's copper as it's made: its corners rounded, if they are.
    /// For lengths and showing; [`Derived::copper`] is what's edited.
    pub fn made(&self) -> Option<&BoardCopper> {
        let finished = self.finished.as_ref().map(|f| &f.copper);
        finished.or(self.copper.as_ref())
    }

    /// Work it all out for `drawing`, with the board's `footprints` and its
    /// pours as filled (`fills`; without them, a pour joins its net's pads
    /// inside its outline).
    pub fn work_out(
        drawing: &Drawing,
        footprints: HashMap<String, Footprint>,
        fills: Option<&[Fill]>,
    ) -> Derived {
        let netlist = Netlist::new(drawing);
        let copper = drawing
            .board_page_index()
            .map(|_| BoardCopper::with_netlist(drawing, &footprints, fills, &netlist));
        let connections = copper.as_ref().map(Connections::new).unwrap_or_default();
        let board = drawing
            .board_page_index()
            .and_then(|page| drawing.pages[page].board.as_ref());
        let (finished, teardrops) = match (board, copper.as_ref()) {
            (Some(board), Some(copper)) if board.teardrops || board.round_corners => {
                let limits = crate::rules::NetLimits::new(drawing, &netlist, board);
                let finished = crate::corners::for_board(board, copper, &limits);
                let made = finished.as_ref().map_or(copper, |f| &f.copper);
                let drops = crate::teardrop::for_board(board, made, &limits);
                (finished, drops)
            }
            _ => (None, Vec::new()),
        };
        Derived {
            footprints,
            netlist,
            copper,
            connections,
            teardrops,
            finished,
        }
    }
}
