//! What's worked out from a drawing once per change: its netlist, its
//! board's copper (counting the pours' fills, when given), the connections
//! still to route, and the teardrops. The app and the server both make it
//! here and keep it until the drawing changes; each caches it its own way.

use std::collections::HashMap;

use crate::board::Footprint;
use crate::connections::Connections;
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
}

impl Derived {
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
        let teardrops = match (board, copper.as_ref()) {
            (Some(board), Some(copper)) if board.teardrops => {
                let limits = crate::rules::NetLimits::new(drawing, &netlist, board);
                crate::teardrop::for_board(board, copper, &limits)
            }
            _ => Vec::new(),
        };
        Derived {
            footprints,
            netlist,
            copper,
            connections,
            teardrops,
        }
    }
}
