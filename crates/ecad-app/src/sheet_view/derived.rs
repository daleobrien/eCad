//! What's worked out from the drawing, once per change: the loaded
//! footprints, the netlist, the board's copper and its connections still
//! to route. The board view, the panels, routing and Design Check all read
//! it rather than each working it out again, several times a frame.
//!
//! Like Design Check's report (`live_check`), it remembers the drawing it
//! was made from by a weak pointer, which an edit (`Arc::make_mut`) or an
//! undo leaves behind, and the footprints by how many are loaded. Unlike
//! the report it's worked out again during a drag, so the ratsnest follows
//! the part.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Weak;

use super::*;
use ecad_core::connections::Connections;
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
}

/// The last [`Derived`], and what it was made from.
#[derive(Default)]
pub(crate) struct DerivedCache(RefCell<Option<Cached>>);

struct Cached {
    drawing: Weak<Drawing>,
    footprints: (usize, usize),
    derived: Rc<Derived>,
}

impl SheetView {
    /// What's worked out from the drawing as it is now.
    pub(crate) fn derived(&self) -> Rc<Derived> {
        let footprints = self.footprints_loaded();
        if let Some(cached) = self.derived_cache.0.borrow().as_ref() {
            let same = cached
                .drawing
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
            if same && cached.footprints == footprints {
                return cached.derived.clone();
            }
        }
        let derived = Rc::new(work_out(&self.drawing, &self.footprint_cache));
        *self.derived_cache.0.borrow_mut() = Some(Cached {
            drawing: Arc::downgrade(&self.drawing),
            footprints,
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

fn work_out(drawing: &Drawing, cache: &HashMap<String, Option<Footprint>>) -> Derived {
    let footprints: HashMap<String, Footprint> = cache
        .iter()
        .filter_map(|(name, f)| Some((name.clone(), f.clone()?)))
        .collect();
    let copper = drawing
        .board_page_index()
        .map(|_| BoardCopper::new(drawing, &footprints));
    let connections = copper.as_ref().map(Connections::new).unwrap_or_default();
    Derived {
        netlist: Netlist::new(drawing),
        footprints,
        copper,
        connections,
    }
}
