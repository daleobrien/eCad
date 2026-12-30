//! The topological engine: today's router. It finds a way through the free
//! space between copper, then pulls it tight.

use super::memory::{remembered, By};
use super::stage::{Finder, Shaper, Staged};
use super::{Can, Job};
use crate::band::Style;
use crate::geometry::Pt;
use crate::laid::{lay, Ends, Laying};
use crate::topo::{Map, NoWay, Plan, Steer};

/// Finds a way through the triangulated free space with A*.
pub struct TopoFinder;

impl Finder for TopoFinder {
    fn find(
        &self,
        job: &Job,
        map: &Map,
        from: (Pt, u32),
        to: (Pt, u32),
        steer: Steer<'_>,
    ) -> Result<Plan, NoWay> {
        remembered(By::Topo, (job, map), (from, to), steer, || {
            map.search_along(job.router, from, to, steer)
        })
    }
}

/// Pulls each leg of a way tight and puts its vias in.
pub struct BandShaper;

impl Shaper for BandShaper {
    fn shape(
        &self,
        job: &Job,
        map: &Map,
        plan: &Plan,
        style_width: (Style, f64),
        ends: Ends,
    ) -> Laying {
        lay(job.router, map, plan, style_width, ends, job.setup.via)
    }
}

/// Routes through the triangulated free space, then pulls the way tight.
pub static TOPOLOGICAL: Staged = Staged {
    id: "topo",
    name: "Topological",
    about: "Finds a way through the free space between copper, then pulls it tight",
    can: Can {
        steer: true,
        vias: true,
    },
    finder: &TopoFinder,
    shaper: &BandShaper,
};
