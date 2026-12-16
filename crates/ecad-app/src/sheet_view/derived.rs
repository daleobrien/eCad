//! What's worked out from the drawing, once per change: the loaded
//! footprints, the netlist, the board's copper and its connections still
//! to route. The board view, the panels, routing and Design Check all read
//! it rather than each working it out again, several times a frame.
//!
//! Like Design Check's report (`live_check`), it remembers the drawing it
//! was made from by a weak pointer, which an edit (`Arc::make_mut`) or an
//! undo leaves behind, and the footprints by how many are loaded. Unlike
//! the report it's worked out again during a drag, so the ratsnest follows
//! the part. Once the pours' fills are up to date, the copper counts them:
//! pads joined only through a pour aren't left to route.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Weak;

use super::*;
use ecad_core::connections::Connections;
use ecad_core::pour::Fill;
use ecad_core::BoardCopper;

/// The drawing's netlist, and its board's copper and connections.
pub(crate) struct Derived {
    /// The footprints loaded so far, by name.
    pub(crate) footprints: HashMap<String, Footprint>,
    pub(crate) netlist: Netlist,
    /// The board's copper, when the drawing has a board.
    pub(crate) copper: Option<BoardCopper>,
    /// The board's connections still to route (none without a board).
    pub(crate) connections: Connections,
    /// Its teardrops, when the board has them on.
    pub(crate) teardrops: Vec<ecad_core::teardrop::Teardrop>,
    /// The pin and gate swaps the board suggests, worked out when first
    /// asked for (see `swap_card`).
    pub(crate) swaps: RefCell<Option<Rc<Vec<ecad_core::swaps::Suggestion>>>>,
    /// Parts back to back on the board (see `ecad_core::swaps::twins`),
    /// worked out when first asked for.
    pub(crate) twins: RefCell<Option<Rc<ecad_core::swaps::Twins>>>,
    /// The placement nudges the board suggests, worked out when first
    /// asked for (see `nudge_card`).
    pub(crate) nudges: RefCell<Option<Rc<Vec<ecad_core::nudges::Nudge>>>>,
    /// The schematic's DC operating point, worked out when first asked for
    /// (see `live_values`).
    pub(crate) dc: RefCell<Option<Rc<ecad_core::dc::Values>>>,
    /// The calculators the schematic's circuits make (see `live_values`).
    pub(crate) calcs: RefCell<Option<Rc<Vec<ecad_core::calc::Calc>>>>,
}

/// The last [`Derived`], and what it was made from.
#[derive(Default)]
pub(crate) struct DerivedCache(RefCell<Option<Cached>>);

struct Cached {
    drawing: Weak<Drawing>,
    footprints: (usize, usize),
    /// The pours' fills it counted, if they were up to date.
    filled: Option<usize>,
    derived: Rc<Derived>,
}

impl SheetView {
    /// Work everything out afresh next time: a footprint changed under the
    /// same name.
    pub(crate) fn forget_derived(&self) {
        *self.derived_cache.0.borrow_mut() = None;
    }

    /// What's worked out from the drawing as it is now.
    pub(crate) fn derived(&self) -> Rc<Derived> {
        let footprints = self.footprints_loaded();
        let fills = self.current_fills();
        let filled = fills.as_ref().map(|f| Arc::as_ptr(f) as usize);
        if let Some(cached) = self.derived_cache.0.borrow().as_ref() {
            let same = cached
                .drawing
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
            if same && cached.footprints == footprints && cached.filled == filled {
                return cached.derived.clone();
            }
        }
        let fills = fills.as_deref().map(Vec::as_slice);
        let derived = Rc::new(work_out(&self.drawing, &self.footprint_cache, fills));
        *self.derived_cache.0.borrow_mut() = Some(Cached {
            drawing: Arc::downgrade(&self.drawing),
            footprints,
            filled,
            derived: derived.clone(),
        });
        derived
    }

    /// How many footprints have been looked for, and how many were found:
    /// either changes when the footprints do.
    pub(crate) fn footprints_loaded(&self) -> (usize, usize) {
        let found = self
            .footprint_cache
            .values()
            .filter(|f| f.is_some())
            .count();
        (self.footprint_cache.len(), found)
    }
}

fn work_out(
    drawing: &Drawing,
    cache: &HashMap<String, Option<Footprint>>,
    fills: Option<&[Fill]>,
) -> Derived {
    let footprints: HashMap<String, Footprint> = cache
        .iter()
        .filter_map(|(name, f)| Some((name.clone(), f.clone()?)))
        .collect();
    let copper = drawing
        .board_page_index()
        .map(|_| BoardCopper::with_fills(drawing, &footprints, fills));
    let connections = copper.as_ref().map(Connections::new).unwrap_or_default();
    let netlist = Netlist::new(drawing);
    let board = drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref());
    let teardrops = match (board, copper.as_ref()) {
        (Some(board), Some(copper)) if board.teardrops => {
            let limits = ecad_core::rules::NetLimits::new(drawing, &netlist, board);
            ecad_core::teardrop::for_board(board, copper, &limits)
        }
        _ => Vec::new(),
    };
    Derived {
        netlist,
        footprints,
        copper,
        connections,
        teardrops,
        swaps: RefCell::new(None),
        twins: RefCell::new(None),
        nudges: RefCell::new(None),
        dc: RefCell::new(None),
        calcs: RefCell::new(None),
    }
}
