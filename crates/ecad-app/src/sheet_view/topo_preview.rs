//! The new router's ghost while routing (the P4 spike). With Connections ▸
//! New router on, a route in progress also shows what the chosen routing
//! engine ([`ecad_core::engine`]) would do from its last corner to the pad
//! it's heading for: the free space on the route's layer, its any-angle
//! path, its 45° path (90° for a net drawn so) and any vias. Nothing is added to the board; it's
//! there to compare with the route you draw.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use ecad_core::band::{band, Banded, Style};
use ecad_core::engine::{Job, RouteEngine, TOPOLOGICAL};
use ecad_core::route::Router;
use ecad_core::suggest::Setup;
use ecad_core::topo::{Map, Steer};

/// The size of vias the ghost uses, millimetres (as the Route tool's).
const VIA: f64 = 0.6;

/// What the new router found from one corner to one pad.
pub(crate) struct TopoGhost {
    /// The route's layer's free space: each triangle, and whether free.
    pub(crate) triangles: Vec<([Pt; 3], bool)>,
    /// Its any-angle copper and that at 45° (or 90°, for a net drawn so), or why there's no way.
    pub(crate) found: Result<(Banded, Banded), String>,
    /// The pad it's heading for.
    pub(crate) to: Pt,
    /// The name of the engine that found it: "Topological".
    pub(crate) engine: &'static str,
}

impl TopoGhost {
    /// A few words on what it found: its length and vias, or why not.
    pub(crate) fn note(&self) -> String {
        match &self.found {
            Ok((_, diagonal)) => {
                let vias = match diagonal.vias.len() {
                    0 => String::new(),
                    1 => " · 1 via".to_string(),
                    n => format!(" · {n} vias"),
                };
                let warning = diagonal
                    .problems
                    .first()
                    .map(|p| format!(" · {p}"))
                    .unwrap_or_default();
                format!("{}: {:.1} mm{vias}{warning}", self.engine, diagonal.length)
            }
            Err(why) => format!("{}: {why}", self.engine),
        }
    }
}

/// A route's map, built away from the screen when the ghost is first
/// wanted (none until it's ready), and the last ghost with what it was
/// for.
pub(crate) struct TopoCache {
    map: Option<Arc<Map>>,
    key: Option<(Pt, Pt, CopperLayer, &'static str, Style)>,
    ghost: Option<Rc<TopoGhost>>,
}

/// The cache a route session keeps.
pub(crate) type TopoCell = RefCell<Option<TopoCache>>;

impl SheetView {
    /// The new router's ghost for the route going, when it's switched on
    /// and the route is heading for a pad of its net.
    pub(crate) fn topo_ghost(&self, cx: &mut Context<Self>) -> Option<Rc<TopoGhost>> {
        if !self.routing.show_topo || !self.tool.is_route() {
            return None;
        }
        let from = *self.tool.route_points().last()?;
        let cursor = self.tool.route_cursor()?;
        let session = self.routing.session.as_ref()?;
        let router = &session.router;
        let to = router.guide(session.start, cursor)?;
        let layer = self.routing.layer;
        let mut cell = session.topo.borrow_mut();
        if cell.is_none() {
            *cell = Some(TopoCache {
                map: None,
                key: None,
                ghost: None,
            });
            self.build_topo_map(cx);
        }
        let cache = cell.as_mut()?;
        let map = cache.map.clone()?;
        let engine = self.route_engine();
        // Any angle is drawn as well as this one.
        let style = match session.style {
            Style::Square => Style::Square,
            _ => Style::Diagonal,
        };
        let key = (from, to, layer, engine.id(), style);
        if cache.key != Some(key) {
            let setup = ecad_core::suggest::setup(&self.drawing)?;
            cache.key = Some(key);
            cache.ghost = Some(Rc::new(ghost(
                (&map, router, &setup),
                (engine, style),
                layer,
                from,
                to,
            )));
        }
        cache.ghost.clone()
    }

    /// Build the route going's map away from the screen, and keep it with
    /// the route when done (if the route is still going).
    fn build_topo_map(&self, cx: &mut Context<Self>) {
        let (Some(session), Some(board)) = (self.routing.session.as_ref(), self.board_ref()) else {
            return;
        };
        let router = session.router.clone();
        let start = session.start;
        let half = session.width / 2.0;
        let via = VIA.max(board.limits().via_diameter);
        let outline = board.outline.clone();
        let stack = CopperLayer::stack(board.layer_count);
        let for_router = Arc::downgrade(&router);
        let task = cx
            .background_executor()
            .spawn(async move { Map::new(&router, start, half, via, &outline, &stack) });
        cx.spawn(async move |this, cx| {
            let map = task.await;
            cx.update(|app| {
                this.update(app, |view, cx| {
                    let same = view.routing.session.as_ref().filter(|s| {
                        for_router
                            .upgrade()
                            .is_some_and(|r| Arc::ptr_eq(&r, &s.router))
                    });
                    if let Some(session) = same {
                        if let Some(cache) = session.topo.borrow_mut().as_mut() {
                            cache.map = Some(Arc::new(map));
                        }
                        cx.notify();
                    }
                })
                .ok();
            });
        })
        .detach();
    }
}

/// `engine`'s way from `from` on `layer` to the pad at `to`, found by its
/// finder (the topological one's, for an engine without stages), at any
/// angle and in `style`.
fn ghost(
    (map, router, setup): (&Map, &Router, &Setup),
    (engine, style): (&'static dyn RouteEngine, Style),
    layer: CopperLayer,
    from: Pt,
    to: Pt,
) -> TopoGhost {
    let triangles = map.layer(layer).map(|s| s.triangles()).unwrap_or_default();
    let on = 1u32 << layer.depth();
    let to_layers = router
        .copper()
        .pads
        .iter()
        .find(|pad| pad.center.distance(to) < 1e-6)
        .map_or(on, |pad| pad.layers);
    let (finder, name) = match engine.finder() {
        Some(finder) => (finder, engine.name()),
        None => (TOPOLOGICAL.finder, TOPOLOGICAL.name),
    };
    let job = Job {
        router,
        setup,
        style_of: &|_| style,
    };
    let found = finder
        .find(&job, map, (from, on), (to, to_layers), Steer::default())
        .map_err(String::from)
        .map(|plan| {
            let start = map.start();
            let half = map.half();
            (
                band(router, start, half, &plan, Style::AnyAngle),
                band(router, start, half, &plan, style),
            )
        });
    TopoGhost {
        triangles,
        found,
        to,
        engine: name,
    }
}
