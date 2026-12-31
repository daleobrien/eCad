//! Improve's best board so far, shown on the canvas in place of the
//! drawing's own while there is one: its tracks and vias, and the pours,
//! teardrops and ratsnest that go with them. Each better board is made ready
//! away from the screen, one at a time, so boards found faster than that are
//! passed over for the latest. It's only to look at: the drawing doesn't
//! change, and clicks find what's in the drawing.

use ecad_core::derived::Derived;
use ecad_core::expand::{self, Expanded};
use ecad_core::pour::{fill_board, Fill};
use ecad_core::Board;

use super::*;

/// A better board, with what's drawn with it.
pub(crate) struct Better {
    found: Arc<Improved>,
    pub(crate) derived: Derived,
    pub(crate) fills: Arc<Vec<Fill>>,
    pub(crate) expanded: Arc<Vec<Expanded>>,
}

impl Better {
    fn new(found: Arc<Improved>, footprints: HashMap<String, Footprint>) -> Self {
        let fills = fill_board(&found.drawing, &footprints);
        let expanded = expand::for_drawing(&found.drawing, &footprints, &fills);
        let derived = Derived::work_out(&found.drawing, footprints, Some(&fills));
        Self {
            found,
            derived,
            fills: Arc::new(fills),
            expanded: Arc::new(expanded),
        }
    }

    pub(crate) fn drawing(&self) -> &Drawing {
        &self.found.drawing
    }

    pub(crate) fn board(&self) -> Option<&Board> {
        let page = self.drawing().board_page_index()?;
        self.drawing().pages[page].board.as_ref()
    }
}

/// The better board on the canvas, and whether a later one is being made
/// ready.
#[derive(Default)]
pub(super) struct Showing {
    better: Option<Arc<Better>>,
    working: bool,
}

#[cfg(test)]
impl Showing {
    /// `found` on the canvas already.
    pub(super) fn of(found: Arc<Improved>, footprints: HashMap<String, Footprint>) -> Self {
        Self {
            better: Some(Arc::new(Better::new(found, footprints))),
            working: false,
        }
    }
}

impl SheetView {
    /// The better board to draw instead of the drawing's, if there is one;
    /// a later one found is made ready to follow it. None while a track is
    /// being routed, which goes round the drawing's own copper.
    pub(crate) fn better_shown(&mut self, cx: &mut Context<Self>) -> Option<Arc<Better>> {
        if self.tool.is_route() || self.board_ref().is_none() {
            return None;
        }
        let improving = self.routing.improving.as_mut()?;
        let found = improving.job.found()?;
        let showing = &mut improving.showing;
        let latest = showing
            .better
            .as_ref()
            .is_some_and(|better| Arc::ptr_eq(&better.found, &found));
        if !latest && !showing.working {
            showing.working = true;
            let job = improving.job.clone();
            let footprints = job.asked().footprints.clone();
            let task = cx
                .background_executor()
                .spawn(async move { Arc::new(Better::new(found, footprints)) });
            cx.spawn(async move |this, cx| {
                let better = task.await;
                cx.update(|app| {
                    this.update(app, |view, cx| {
                        // Put away meanwhile, or another run's by now.
                        let ours = view
                            .routing
                            .improving
                            .as_mut()
                            .filter(|i| std::ptr::eq(i.job.asked(), job.asked()));
                        if let Some(improving) = ours {
                            improving.showing = Showing {
                                better: Some(better),
                                working: false,
                            };
                            cx.notify();
                        }
                    })
                    .ok();
                });
            })
            .detach();
        }
        self.routing.improving.as_ref()?.showing.better.clone()
    }
}
