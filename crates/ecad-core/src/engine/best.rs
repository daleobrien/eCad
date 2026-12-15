//! Best of all: an engine choice that routes each connection with every
//! engine and keeps the cheapest route, as Compare's cost reckons one
//! connection. It is a choice beside the engines, not one of them, so
//! Compare (which already runs every engine) never runs it.

use super::{engines, Can, Job, RouteEngine};
use crate::laid::Laying;
use crate::suggest::cost::{bends, Cost, Figures};
use crate::suggest::{Request, Why};
use crate::topo::Steer;

/// Every engine tried, the cheapest route kept.
#[derive(Debug)]
pub struct Best;

/// The Best of all choice.
pub static BEST: Best = Best;

impl RouteEngine for Best {
    fn id(&self) -> &'static str {
        "best"
    }

    fn name(&self) -> &'static str {
        "Best of all"
    }

    fn about(&self) -> &'static str {
        "Routes each connection with every engine and keeps the cheapest"
    }

    fn can(&self) -> Can {
        Can {
            steer: true,
            vias: true,
        }
    }

    /// The cheapest of the engines' routes. A steered route (a guide or a
    /// painted layer) is tried only by the engines that keep to it. With
    /// none found, the first engine's reason.
    fn route(&self, job: &Job, request: Request, steer: Steer<'_>) -> Result<Laying, Why> {
        let steered = steer.guide.is_some() || steer.paint.is_some();
        let mut best: Option<(Cost, Laying)> = None;
        let mut first_why = None;
        for engine in engines() {
            if steered && !engine.can().steer {
                continue;
            }
            match engine.route(job, request, steer) {
                Ok(laying) => {
                    let cost = laying_cost(&laying, request);
                    if best.as_ref().is_none_or(|(b, _)| cost.compare(b).is_lt()) {
                        best = Some((cost, laying));
                    }
                }
                Err(why) => {
                    first_why.get_or_insert(why);
                }
            }
        }
        match (best, first_why) {
            (Some((_, laying)), _) => Ok(laying),
            (None, Some(why)) => Err(why),
            (None, None) => Err(Why {
                reason: "No engine can route this".into(),
                at: None,
                fix: None,
            }),
        }
    }
}

/// What one connection's route costs: its length, vias, bends and detour,
/// and the copper it pushes aside, against the straight line it joins.
pub fn laying_cost(laying: &Laying, request: Request) -> Cost {
    let length = laying.length();
    let direct = request.from.distance(request.to);
    let (bent, sharp) = bends(&laying.tracks);
    Figures {
        length,
        direct,
        vias: laying.vias.len(),
        bends: bent,
        sharp,
        worst_detour: if direct > 1e-9 { length / direct } else { 1.0 },
        moved: laying.shoved.tracks.len() + laying.shoved.vias.len(),
        ..Figures::default()
    }
    .cost()
}
