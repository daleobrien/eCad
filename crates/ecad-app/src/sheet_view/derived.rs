//! What's worked out from the drawing, once per change: the loaded
//! footprints, the netlist, the board's copper and its connections still
//! to route (all made by [`ecad_core::derived`]), and what the app adds.
//! The board view, the panels, routing and Design Check all read it rather
//! than each working it out again, several times a frame.
//!
//! Like Design Check's report (`live_check`), it remembers the drawing it
//! was made from by a weak pointer, which an edit (`Arc::make_mut`) or an
//! undo leaves behind, and the footprints by how many are loaded. Unlike
//! the report it's worked out again during a drag, so the ratsnest follows
//! the part. The copper counts the pours' fills, the last ones until a
//! refill lands: pads joined only through a pour aren't left to route.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Weak;

use super::*;
use ecad_core::pour::Fill;

/// What core works out ([`ecad_core::derived::Derived`], read through
/// it), and what the app works out from that when first asked for.
pub(crate) struct Derived {
    core: ecad_core::derived::Derived,
    /// The pin and gate swaps the board suggests, worked out when first
    /// asked for (see `swap_card`).
    pub(crate) swaps: RefCell<Option<Rc<Vec<ecad_core::swaps::Suggestion>>>>,
    /// Which of those leave the whole board better, checked away from the
    /// screen (see `swap_trial`).
    pub(crate) swap_trial: RefCell<Option<super::swap_trial::SwapTrial>>,
    /// Parts back to back on the board (see
    /// `ecad_core::swaps::back_to_back`), and those of them whose pins swap
    /// together, each worked out when first asked for.
    pub(crate) back_to_back: RefCell<Option<Rc<ecad_core::swaps::Twins>>>,
    pub(crate) twins: RefCell<Option<Rc<ecad_core::swaps::Twins>>>,
    /// The placement nudges the board suggests, worked out when first
    /// asked for (see `nudge_card`).
    pub(crate) nudges: RefCell<Option<Rc<Vec<ecad_core::nudges::Nudge>>>>,
    /// The routes to lay again to match the routing options, and the options
    /// loosened it was worked out for (see `rematch_row`).
    pub(crate) rematch: RefCell<Option<super::rematch_row::Found>>,
    /// The schematic's DC operating point, worked out when first asked for
    /// (see `live_values`).
    pub(crate) dc: RefCell<Option<Rc<ecad_core::dc::Values>>>,
    /// The calculators the schematic's circuits make (see `live_values`).
    pub(crate) calcs: RefCell<Option<Rc<Vec<ecad_core::calc::Calc>>>>,
}

impl std::ops::Deref for Derived {
    type Target = ecad_core::derived::Derived;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

/// The last [`Derived`], and what it was made from.
#[derive(Default)]
pub(crate) struct DerivedCache(RefCell<Option<Cached>>);

struct Cached {
    drawing: Weak<Drawing>,
    footprints: (usize, usize),
    /// The pours' fills when it was made ([`SheetView::fills_made`]).
    filled: usize,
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
        let filled = self.fills_made();
        if let Some(cached) = self.derived_cache.0.borrow().as_ref() {
            let same = cached
                .drawing
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing));
            if same && cached.footprints == footprints && cached.filled == filled {
                return cached.derived.clone();
            }
        }
        let fills = self.standing_fills();
        let derived = Rc::new(work_out(&self.drawing, &self.footprint_cache, &fills));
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

fn work_out(drawing: &Drawing, cache: &ecad_core::footprints::Cache, fills: &[Fill]) -> Derived {
    let footprints = ecad_core::footprints::found(cache);
    Derived {
        core: ecad_core::derived::Derived::work_out(drawing, footprints, Some(fills)),
        swaps: RefCell::new(None),
        swap_trial: RefCell::new(None),
        back_to_back: RefCell::new(None),
        twins: RefCell::new(None),
        nudges: RefCell::new(None),
        rematch: RefCell::new(None),
        dc: RefCell::new(None),
        calcs: RefCell::new(None),
    }
}
