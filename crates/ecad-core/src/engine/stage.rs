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
use crate::laid::{Ends, Laying};
use crate::suggest::{diagnose, layers_at, pad_ref, Request, Why};
use crate::topo::{LayerPaint, Map, NoWay, Plan, Steer};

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

    fn route(&self, job: &Job, request: Request, steer: Steer<'_>) -> Result<Laying, Why> {
        let (router, setup, style_of) = (job.router, job.setup, job.style_of);
        let copper = router.copper();
        let from_layers = request
            .from_layers
            .unwrap_or_else(|| layers_at(copper, request.from));
        let to_layers = request
            .to_layers
            .unwrap_or_else(|| layers_at(copper, request.to));
        let layer = setup
            .stack
            .iter()
            .copied()
            .find(|layer| from_layers & layer_bit(*layer) != 0)
            .unwrap_or(CopperLayer::Top);
        let start = router.start_at(request.from, layer);
        let net = start
            .net
            .ok_or_else(|| Why::plain("The route doesn't start on a net"))?;
        let width = request
            .width
            .or_else(|| router.limits().width(Some(net)))
            .unwrap_or(setup.track_width);
        let half = width / 2.0;
        let map = Map::new(
            router,
            start,
            half,
            setup.via.0,
            &setup.outline,
            &setup.stack,
        );
        let (from, to) = ((request.from, from_layers), (request.to, to_layers));
        let plan = self
            .finder
            .find(job, &map, from, to, steer)
            .map_err(|no| diagnose(router, start, half, no))?;
        let ends = Ends {
            from: request.from,
            from_pad: pad_ref(copper, request.from),
            to: request.to,
            to_pad: pad_ref(copper, request.to),
        };
        Ok(self
            .shaper
            .shape(job, &map, &plan, (style_of(net), width), ends))
    }
}
