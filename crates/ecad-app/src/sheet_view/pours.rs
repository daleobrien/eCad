//! Copper pours, always right: when the drawing changes, the pours refill
//! on a background thread ([`ecad_core::pour::fill_board`]) while the last
//! fills stay on screen, faded, until the new ones land. One refill runs at
//! a time; if the drawing has moved on by the time it lands, the next look
//! starts another, so the fills catch up with the last edit.
//!
//! Meanwhile the last fills stand in for the new ones in what's worked out
//! too ([`SheetView::standing_fills`]): the ratsnest and Design Check. With
//! none, every pad reaching a pour through a via would show as unrouted
//! until the refill landed.
//!
//! The copper tracks are expanded by ([`ecad_core::expand`]) goes by the fills,
//! so it's worked out with them, and fades with them while it's behind.

use std::sync::Weak;

use super::*;
use crate::render::PourLook;
use ecad_core::expand::{self, Expanded};
use ecad_core::pour::{fill_board, Fill};
use ecad_core::{CopperLayer, Netlist};

/// The fills, and what they were made from.
#[derive(Default)]
pub(crate) struct PourState {
    fills: Arc<Vec<Fill>>,
    /// The copper tracks are expanded by, among those fills.
    expanded: Arc<Vec<Expanded>>,
    made_from: Weak<Drawing>,
    footprints: (usize, usize),
    /// Each pour's net and layer when it was filled.
    zones: HashMap<Uuid, (String, CopperLayer)>,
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
            .is_some_and(|board| !board.zones.is_empty() || board.expand_tracks > 0.0);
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
        let zones = self.board_ref().map_or(HashMap::new(), |board| {
            let zone = |z: &ecad_core::board::Zone| (z.id, (z.net.clone(), z.layer));
            board.zones.iter().map(zone).collect()
        });
        self.pours.running = true;
        let task = cx.background_executor().spawn(async move {
            let fills = fill_board(&drawing, &loaded);
            let expanded = expand::for_drawing(&drawing, &loaded, &fills);
            (fills, expanded)
        });
        cx.spawn(async move |this, cx| {
            let (fills, expanded) = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    view.pours = PourState {
                        fills: Arc::new(fills),
                        expanded: Arc::new(expanded),
                        made_from,
                        footprints,
                        zones,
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

    /// The fills to work with: up to date, or the last ones until the
    /// refill lands, leaving out those of pours that have since changed net
    /// or layer (or gone). A pour with none here joins its net's pads
    /// inside its outline.
    pub(crate) fn standing_fills(&self) -> Arc<Vec<Fill>> {
        if let Some(fills) = self.current_fills() {
            return fills;
        }
        let zones = self.board_ref().map_or(&[][..], |board| &board.zones);
        let stands = |fill: &&Fill| {
            let was = self.pours.zones.get(&fill.zone);
            zones.iter().any(|z| {
                z.id == fill.zone && was.is_some_and(|(net, l)| *net == z.net && *l == z.layer)
            })
        };
        if self.pours.fills.iter().all(|fill| stands(&fill)) {
            return self.pours.fills.clone();
        }
        Arc::new(self.pours.fills.iter().filter(stands).cloned().collect())
    }

    /// [`Self::standing_fills`] for Design Check, which looks at the fills
    /// themselves: their nets as `netlist` numbers them. `None` while a
    /// pour has no fill yet.
    pub(crate) fn fills_to_check(&self, netlist: &Netlist) -> Option<Arc<Vec<Fill>>> {
        if let Some(fills) = self.current_fills() {
            return Some(fills);
        }
        let mut fills = (*self.standing_fills()).clone();
        for zone in self.board_ref().map_or(&[][..], |board| &board.zones) {
            let fill = fills.iter_mut().find(|fill| fill.zone == zone.id)?;
            fill.net = netlist.nets.iter().position(|net| net.name == zone.net);
        }
        Some(Arc::new(fills))
    }

    /// Which fills were last worked out, to know when others have been.
    pub(crate) fn fills_made(&self) -> usize {
        Arc::as_ptr(&self.pours.fills) as usize
    }

    /// The fills as last worked out, without starting a refill.
    pub(crate) fn pour_fills_shown(&self) -> Arc<Vec<Fill>> {
        self.pours.fills.clone()
    }

    /// The copper tracks are expanded by, as last worked out; none once
    /// that's turned off.
    pub(crate) fn expanded_shown(&self) -> Arc<Vec<Expanded>> {
        let on = self.board_ref().is_some_and(|b| b.expand_tracks > 0.0);
        if on {
            self.pours.expanded.clone()
        } else {
            Arc::default()
        }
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

/// How strong copper that's worked out is painted: under half as strong
/// while it's behind the drawing.
fn strength(updating: bool) -> f32 {
    if updating {
        0.45
    } else {
        1.0
    }
}

/// How the copper tracks are expanded by is painted: as they are.
pub(crate) fn expanded_look(updating: bool) -> PourLook {
    PourLook::Copper(strength(updating))
}

/// How strongly pours are filled on screen: the Pours activity's Show.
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

    /// The shade's name.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::SeeThrough => "See-through",
            Self::Faint => "Faint",
            Self::Hatched => "Hatched",
        }
    }

    /// The shade's tooltip in the Show chooser.
    pub(crate) fn tip(self) -> &'static str {
        match self {
            Self::Solid => "Solid: pours look as tracks do",
            Self::SeeThrough => "See-through: pours filled lightly, tracks show through",
            Self::Faint => "Faint: pours barely filled",
            Self::Hatched => "Hatched: pours lined across",
        }
    }

    /// How pours are painted; under half as strong while a refill is under
    /// way.
    pub(crate) fn look(self, updating: bool) -> PourLook {
        let now = strength(updating);
        match self {
            Self::Solid => PourLook::Copper(now),
            Self::SeeThrough => PourLook::Tinted(0.3 * now),
            Self::Faint => PourLook::Tinted(0.1 * now),
            Self::Hatched => PourLook::Hatched(0.08 * now),
        }
    }
}
