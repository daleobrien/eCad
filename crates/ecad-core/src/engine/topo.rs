//! The topological engine: today's router. It finds a way through the free
//! space between copper, then pulls it tight.

use super::{Can, Job, RouteEngine};
use crate::board::CopperLayer;
use crate::board_copper::layer_bit;
use crate::laid::{lay, Ends, Laying};
use crate::suggest::{diagnose, layers_at, pad_ref, Request, Why};
use crate::topo::{Map, Steer};

/// Routes through the triangulated free space, then pulls the way tight.
#[derive(Debug)]
pub struct Topological;

impl RouteEngine for Topological {
    fn id(&self) -> &'static str {
        "topo"
    }

    fn name(&self) -> &'static str {
        "Topological"
    }

    fn about(&self) -> &'static str {
        "Finds a way through the free space between copper, then pulls it tight"
    }

    fn can(&self) -> Can {
        Can {
            steer: true,
            vias: true,
        }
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
        let plan = map
            .search_along(router, from, to, steer)
            .map_err(|no| diagnose(router, start, half, no))?;
        let ends = Ends {
            from: request.from,
            from_pad: pad_ref(copper, request.from),
            to: request.to,
            to_pad: pad_ref(copper, request.to),
        };
        Ok(lay(
            router,
            &map,
            &plan,
            (style_of(net), width),
            ends,
            setup.via,
        ))
    }
}
