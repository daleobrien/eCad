//! Stages (R2): the parts a router is built from. A [`Finder`] finds a way,
//! a [`Shaper`] turns it into copper, and a [`Sequencer`] chooses the order
//! many connections are routed in. A [`Staged`] engine is one finder and
//! one shaper.

use super::{Can, Job, RouteEngine};
use crate::band::Style;
use crate::board::{Board, CopperLayer};
use crate::board_copper::layer_bit;
use crate::connections::End;
use crate::geometry::Pt;
use crate::laid::pad_ref;
use crate::laid::{Ends, Laying};
use crate::request::{diagnose, end_layers, end_pads, pad_via, Request, Why};
use crate::route::Start;
use crate::topo::{LayerPaint, Map, NoWay, Plan, Steer};

/// Why a way found isn't laid when it can't be drawn square.
const NOT_SQUARE: &str = "No way in level and upright pieces only";

/// Finds a way from one end to the other: a corridor of legs, with vias
/// between them.
pub trait Finder: Sync + Send {
    /// The way from `from` to `to` (each a point and the layers it is on, as
    /// a bitmask) across `map`, or why there's none.
    fn find(
        &self,
        job: &Job,
        map: &Map,
        from: (Pt, u32),
        to: (Pt, u32),
        steer: Steer<'_>,
    ) -> Result<Plan, NoWay>;
}

/// Turns a found way into copper on the board.
pub trait Shaper: Sync + Send {
    /// The copper for `plan`, laid in `style_width`.
    fn shape(
        &self,
        job: &Job,
        map: &Map,
        plan: &Plan,
        style_width: (Style, f64),
        ends: Ends,
    ) -> Laying;
}

/// Chooses the order many connections are routed in, and how each is steered.
pub trait Sequencer: Sync + Send {
    /// Shown for the way it routes: "Shortest first".
    fn name(&self) -> &'static str;
    /// Whether it is worth trying on a board with `layers` copper layers.
    fn applies(&self, _layers: usize) -> bool {
        true
    }
    /// `wanted` in the order to route it.
    fn order(&self, board: &Board, wanted: &[(End, End)]) -> Vec<(End, End)>;
    /// A layer to steer every track onto, if any ("Bottom first"). The
    /// caller holds it and builds the `Steer`.
    fn paint(&self, _board: &Board) -> Option<LayerPaint> {
        None
    }
}

/// An engine made of stages. The map is always a [`Map`], which is what
/// laying, diagnosing and re-flow understand.
#[derive(Debug)]
pub struct Staged {
    /// Stable id, as [`RouteEngine::id`].
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub can: Can,
    pub finder: &'static dyn Finder,
    pub shaper: &'static dyn Shaper,
}

impl std::fmt::Debug for dyn Finder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Finder")
    }
}

impl std::fmt::Debug for dyn Shaper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shaper")
    }
}

impl RouteEngine for Staged {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn about(&self) -> &'static str {
        self.about
    }

    fn can(&self) -> Can {
        self.can
    }

    fn finder(&self) -> Option<&'static dyn Finder> {
        Some(self.finder)
    }

    fn route(&self, job: &Job, request: Request, steer: Steer<'_>) -> Result<Laying, Why> {
        let ready = Ready::new(job, request)?;
        let plan = self
            .finder
            .find(job, &ready.map, ready.from, ready.to, steer)
            .map_err(|no| diagnose(job.router, ready.start, ready.half, no))?;
        ready.shape(job, &plan, self.shaper)
    }
}

/// What a request works out to before any map is made: where it starts,
/// its net and track width, and its ends.
pub(crate) struct Aim {
    pub start: Start,
    pub net: usize,
    pub width: f64,
    pub half: f64,
    /// Each end: a point and the layers it is on, as a bitmask.
    pub from: (Pt, u32),
    pub to: (Pt, u32),
}

impl Aim {
    /// Works out `request` on `job`'s board, or why it can't start.
    pub(crate) fn new(job: &Job, request: Request) -> Result<Aim, Why> {
        let (router, setup) = (job.router, job.setup);
        let copper = router.copper();
        let (pad_from, pad_to) = end_layers(copper, request.from, request.to);
        let layer = setup
            .stack
            .iter()
            .copied()
            .find(|layer| request.from_layers.unwrap_or(pad_from) & layer_bit(*layer) != 0)
            .unwrap_or(CopperLayer::Top);
        // An end pad with a via of its net in it already is reached on
        // every layer that via is on, at the via: the route reuses it
        // rather than adding a second via beside it.
        let (from_pad, to_pad) = end_pads(copper, request.from, request.to);
        let end = |at: Pt, layers: Option<u32>, pad: Option<usize>, pad_layers: u32| {
            if let Some(layers) = layers {
                return (at, layers);
            }
            match pad.and_then(|p| pad_via(router, p)) {
                Some((via, more)) => (via, pad_layers | more),
                None => (at, pad_layers),
            }
        };
        let from = end(request.from, request.from_layers, from_pad, pad_from);
        let to = end(request.to, request.to_layers, to_pad, pad_to);
        let start = router.start_at(request.from, layer);
        let net = start
            .net
            .ok_or_else(|| Why::plain("The route doesn't start on a net"))?;
        let width = request
            .width
            .or_else(|| router.limits().width(Some(net)))
            .unwrap_or(setup.track_width);
        Ok(Aim {
            start,
            net,
            width,
            half: width / 2.0,
            from,
            to,
        })
    }
}

/// What a request works out to before a finder runs: where it starts, its
/// net and track width, and the map of free space to find a way across.
pub(crate) struct Ready {
    pub start: Start,
    pub net: usize,
    pub width: f64,
    pub half: f64,
    pub map: Map,
    /// Each end: a point and the layers it is on, as a bitmask.
    pub from: (Pt, u32),
    pub to: (Pt, u32),
}

impl Ready {
    /// Works out `request` on `job`'s board, or why it can't start.
    pub(crate) fn new(job: &Job, request: Request) -> Result<Self, Why> {
        let Aim {
            start,
            net,
            width,
            half,
            from,
            to,
        } = Aim::new(job, request)?;
        let setup = job.setup;
        let map = Map::when_needed(start, half, setup.via.0, &setup.outline, &setup.stack);
        Ok(Self {
            start,
            net,
            width,
            half,
            map,
            from,
            to,
        })
    }

    /// The copper for `plan`, a way across its map between its ends,
    /// shaped by `shaper` in its net's style; or that it can't be, for a
    /// style that may not be strayed from ([`Style::allows`]).
    pub(crate) fn shape(&self, job: &Job, plan: &Plan, shaper: &dyn Shaper) -> Result<Laying, Why> {
        let copper = job.router.copper();
        // The ends as found: at an end pad's via, when it has one off its
        // middle (on no pad, then: the via doesn't move with it).
        let ends = Ends {
            from: self.from.0,
            from_pad: pad_ref(copper, self.from.0, self.from.1),
            to: self.to.0,
            to_pad: pad_ref(copper, self.to.0, self.to.1),
        };
        let style = (job.style_of)(self.net);
        let laying = shaper.shape(job, &self.map, plan, (style, self.width), ends);
        if laying.tracks.iter().all(|t| style.allows(&t.points)) {
            Ok(laying)
        } else {
            Err(Why::plain(NOT_SQUARE))
        }
    }
}
