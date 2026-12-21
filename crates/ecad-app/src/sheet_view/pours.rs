//! Copper pours, always right: when the drawing changes, the pours refill
//! on a background thread ([`ecad_core::pour::fill_board`]) while the last
//! fills stay on screen, faded, until the new ones land. One refill runs at
//! a time; if the drawing has moved on by the time it lands, the next look
//! starts another, so the fills catch up with the last edit.

use std::sync::Weak;

use super::*;
use ecad_core::pour::{fill_board, Fill};

/// The fills, and what they were made from.
#[derive(Default)]
pub(crate) struct PourState {
    fills: Arc<Vec<Fill>>,
    made_from: Weak<Drawing>,
    footprints: (usize, usize),
    /// Whether a refill is under way.
    running: bool,
}

impl SheetView {
    /// The pours' fills, and whether they're behind the drawing (a refill
    /// is under way, or about to start).
    pub(crate) fn pour_fills(&mut self, cx: &mut Context<Self>) -> (Arc<Vec<Fill>>, bool) {
        let footprints = self.footprints_loaded();
        let current = self
            .pours
            .made_from
            .upgrade()
            .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing))
            && self.pours.footprints == footprints;
        if current {
            return (self.pours.fills.clone(), false);
        }
        let any = self
            .drawing
            .board_page_index()
            .and_then(|page| self.drawing.pages[page].board.as_ref())
            .is_some_and(|board| !board.zones.is_empty());
        if !any {
            // Nothing to fill: up to date at once.
            self.pours = PourState {
                made_from: Arc::downgrade(&self.drawing),
                footprints,
                ..PourState::default()
            };
            return (self.pours.fills.clone(), false);
        }
        if !self.pours.running {
            self.start_refill(footprints, cx);
        }
        (self.pours.fills.clone(), true)
    }

    /// Fill the pours of the drawing as it is, away from the screen.
    fn start_refill(&mut self, footprints: (usize, usize), cx: &mut Context<Self>) {
        let drawing = self.drawing.clone();
        let loaded = self.derived().footprints.clone();
        let made_from = Arc::downgrade(&self.drawing);
        self.pours.running = true;
        let task = cx
            .background_executor()
            .spawn(async move { fill_board(&drawing, &loaded) });
        cx.spawn(async move |this, cx| {
            let fills = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.pours = PourState {
                        fills: Arc::new(fills),
                        made_from,
                        footprints,
                        running: false,
                    };
                    cx.notify();
                })
                .ok();
            });
        })
        .detach();
    }

    /// The fills, when they're up to date with the drawing.
    pub(crate) fn current_fills(&self) -> Option<Arc<Vec<Fill>>> {
        let current = self
            .pours
            .made_from
            .upgrade()
            .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing))
            && self.pours.footprints == self.footprints_loaded();
        current.then(|| self.pours.fills.clone())
    }

    /// The fills as last worked out, without starting a refill.
    pub(crate) fn pour_fills_shown(&self) -> Arc<Vec<Fill>> {
        self.pours.fills.clone()
    }

    /// The fill of pour `zone`, as last worked out.
    pub(crate) fn pour_fill(&self, zone: Uuid) -> Option<&Fill> {
        self.pours.fills.iter().find(|fill| fill.zone == zone)
    }

    /// Whether the pours are being refilled.
    pub(crate) fn pours_updating(&self) -> bool {
        self.pours.running
    }
}

/// How strongly pours are filled on screen: the Pours card's Show.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum PourShade {
    Solid,
    #[default]
    SeeThrough,
    Faint,
    /// Barely filled, lined across.
    Hatched,
}

impl PourShade {
    pub(crate) const ALL: [PourShade; 4] =
        [Self::Solid, Self::SeeThrough, Self::Faint, Self::Hatched];

    /// The shade a saved view gives: its `pour_shade`, unless
    /// `pour_hatched` says hatched.
    pub(crate) fn from_saved(saved: ecad_core::model::PourShade, hatched: bool) -> Self {
        use ecad_core::model::PourShade as Saved;
        if hatched {
            return Self::Hatched;
        }
        match saved {
            Saved::Solid => Self::Solid,
            Saved::SeeThrough => Self::SeeThrough,
            Saved::Faint => Self::Faint,
        }
    }

    /// The shade as saved: `pour_shade` and `pour_hatched`. Hatched saves
    /// as see-through too, which an app from before shows instead.
    pub(crate) fn to_saved(self) -> (ecad_core::model::PourShade, bool) {
        use ecad_core::model::PourShade as Saved;
        match self {
            Self::Solid => (Saved::Solid, false),
            Self::SeeThrough => (Saved::SeeThrough, false),
            Self::Faint => (Saved::Faint, false),
            Self::Hatched => (Saved::SeeThrough, true),
        }
    }

    /// The Show chooser's picture for the shade.
    pub(crate) fn icon(self) -> Icon {
        match self {
            Self::Solid => Icon::ShadeSolid,
            Self::SeeThrough => Icon::ShadeSeeThrough,
            Self::Faint => Icon::ShadeFaint,
            Self::Hatched => Icon::ShadeHatched,
        }
    }

    /// The shade's tooltip in the Show chooser.
    pub(crate) fn tip(self) -> &'static str {
        match self {
            Self::Solid => "Solid: pours filled strongly",
            Self::SeeThrough => "See-through: pours filled lightly, tracks show through",
            Self::Faint => "Faint: pours barely filled",
            Self::Hatched => "Hatched: pours lined across",
        }
    }

    /// How strong the fill is against its layer's colour; under half that
    /// while a refill is under way.
    pub(crate) fn strength(self, updating: bool) -> f32 {
        let strength = match self {
            Self::Solid => 0.6,
            Self::SeeThrough => 0.3,
            Self::Faint => 0.1,
            Self::Hatched => 0.08,
        };
        if updating {
            strength * 0.45
        } else {
            strength
        }
    }
}
