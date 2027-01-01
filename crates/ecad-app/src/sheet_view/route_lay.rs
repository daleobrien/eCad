//! Laying routes with the new router (P4): **Tab** while routing lays its
//! way from the last corner to the pad the guide points at, and the
//! Connections card's Route buttons lay a connection, a bundle or all of
//! them. Each route goes on the board as plain tracks and vias, drawn in
//! its net class's style, with a record of the obstacles it wraps so it
//! can re-flow when its parts move (see [`ecad_core::laid`]).

use super::routing_job::Progress;
use super::*;
use ecad_core::checks::Fix;
use ecad_core::connections::End;
use ecad_core::engine::RouteEngine;
use ecad_core::laid::Laying;
use ecad_core::route::Router;
use ecad_core::shove::Pushable;
use ecad_core::suggest::{
    for_issues, joined, plan_connection_along, plan_pushing, plan_route_with, put, reroute_each,
    widen_where_clear, widenings, Pours, Request, Reroute, Why,
};
use ecad_core::topo::Steer;
use ecad_core::{BoardCopper, Netlist};

/// The copper layers (a bitmask) of the pad centred at `at`, or `layer`.
fn layers_at(copper: &BoardCopper, at: Pt, layer: CopperLayer) -> u32 {
    copper
        .pads
        .iter()
        .find(|pad| pad.center.distance(at) < 1e-6)
        .map_or(1 << layer.depth(), |pad| pad.layers)
}

impl SheetView {
    /// Put `laying` on the board (with no undo of its own).
    pub(super) fn put_laying(&mut self, laying: &Laying) {
        self.file.mark_dirty();
        put(Arc::make_mut(&mut self.drawing), laying);
    }

    /// **Tab** while routing: lay the new router's way from the last corner
    /// to the pad the guide points at. If it finds none, its ghost comes on
    /// to show why.
    pub(crate) fn accept_topo(&mut self, cx: &mut Context<Self>) {
        let (Some(&from), Some(cursor)) = (
            self.hand.tool().route_points().last(),
            self.hand.tool().route_cursor(),
        ) else {
            return;
        };
        let Some(session) = self.routing.session() else {
            return;
        };
        let Some(to) = session.router.guide(session.start, cursor) else {
            return;
        };
        let width = Some(session.width);
        let derived = self.derived();
        let Some(copper) = derived.copper.as_ref() else {
            return;
        };
        let request = Request {
            from,
            from_layers: Some(1 << self.routing.layer().depth()),
            to,
            to_layers: Some(layers_at(copper, to, self.routing.layer())),
            width,
        };
        // Worked out away from the screen; used if the route is still
        // where it was when it comes back. With copper the clicks push
        // aside, round it where it will be.
        let drawing = match self.route_pushed() {
            Some(pushed) => {
                let mut drawing = (*self.drawing).clone();
                if let Some(board) = drawing
                    .board_page_index()
                    .and_then(|page| drawing.pages[page].board.as_mut())
                {
                    board.apply_shove(&pushed.shoved);
                }
                Arc::new(drawing)
            }
            None => self.drawing.clone(),
        };
        let footprints = derived.footprints.clone();
        let steer = Steer::default().with_engine(Some(self.route_engine()));
        // With Push copper aside on, the clicked corners so far go on the
        // board the pushing way is planned on (so nothing is pushed into
        // them), and never move themselves.
        let pending = (self.routing.push_aside() && self.hand.tool().route_points().len() >= 2)
            .then(|| ecad_core::Track {
                id: session.track,
                ..ecad_core::Track::new(
                    self.routing.layer(),
                    session.width,
                    self.hand.tool().route_points().to_vec(),
                )
            });
        let push = self.routing.push_aside();
        self.run_routing(
            "Routing",
            1,
            move |_| {
                let netlist = Netlist::new(&drawing);
                match plan_route_with(&drawing, &footprints, &netlist, request, steer) {
                    Err(why) if push => {
                        push_instead(&drawing, &footprints, &netlist, request, pending, why)
                    }
                    found => found,
                }
            },
            move |view, found, current, cx| {
                if !current
                    || !view.hand.tool().is_route()
                    || view.hand.tool().route_points().last() != Some(&from)
                {
                    return;
                }
                match found {
                    Ok(laying) => {
                        // The corners clicked so far stay as a track of
                        // their own.
                        if view.hand.tool().route_points().len() >= 2 {
                            view.finish_route(cx);
                        } else {
                            if let Some(line) = view.hand.route_mut() {
                                line.clear();
                            }
                            view.push_undo();
                        }
                        view.put_laying(&laying);
                    }
                    Err(_) => view.routing.show_topo(),
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Whether Route, Suggest and Tab push copper aside where the engine
    /// finds no way: Push copper aside is on.
    pub(crate) fn pushable(&self) -> bool {
        self.routing.push_aside()
    }

    /// The Connections card's Route buttons: lay each of `connections`
    /// (indices into the connections still to route, as they are now) in
    /// turn, each round the ones before, away from the screen, then put
    /// them on the board as one undo; and say how it went.
    pub(crate) fn route_connections(&mut self, connections: Vec<usize>, cx: &mut Context<Self>) {
        self.ensure_board_footprints();
        let derived = self.derived();
        let wanted: Vec<(End, End)> = connections
            .into_iter()
            .filter_map(|c| derived.connections.list.get(c))
            .map(|c| (c.from.clone(), c.to.clone()))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let drawing = self.drawing.clone();
        let footprints = derived.footprints.clone();
        let engine = self.route_engine();
        let push = self.routing.push_aside();
        self.routing.clear_note();
        self.run_routing(
            "Routing",
            wanted.len(),
            move |progress| lay_all(&drawing, &footprints, &wanted, (engine, push), progress),
            |view, (layings, failed), current, cx| {
                if !current {
                    view.routing
                        .say("The board changed while routing, so nothing was laid.".into());
                    cx.notify();
                    return;
                }
                if !layings.is_empty() {
                    view.push_undo();
                    for laying in &layings {
                        view.put_laying(laying);
                    }
                }
                view.routing.say(routed_note(&layings, &failed));
                cx.notify();
            },
            cx,
        );
    }

    /// The routes Route all lays again: tracks Design Check finds fault
    /// with (too close, too narrow, off the board, in a keep-out), drawn by
    /// hand or laid by the router, as of the last check.
    pub(crate) fn faulty_routes(&self) -> Vec<Reroute> {
        let (Some(report), Some(board)) = (self.design_check.last_report(), self.board_ref())
        else {
            return Vec::new();
        };
        let derived = self.derived();
        let Some(copper) = derived.copper.as_ref() else {
            return Vec::new();
        };
        for_issues(board, copper, &report.open)
    }

    /// The narrow tracks Route all widens where they are: those it doesn't
    /// lay again (see [`faulty_routes`](Self::faulty_routes)). With no
    /// `routes`, every narrow track: those in a route that can't be laid
    /// again are widened instead.
    pub(crate) fn faulty_widenings(&self, routes: &[Reroute]) -> Vec<Fix> {
        self.design_check
            .last_report()
            .map(|report| widenings(&report.open, routes))
            .unwrap_or_default()
    }

    /// Fix faulty: widen the narrow tracks it can't lay again and lay again
    /// the tracks Design Check finds fault with, as one undo. A faulty
    /// track that can't be laid again is kept as it was. (Connections still
    /// to route are Route's, which tries every engine.)
    pub(crate) fn fix_faulty(&mut self, cx: &mut Context<Self>) {
        self.check_report();
        let fix = self.faulty_routes();
        let widen = self.faulty_widenings(&fix);
        let every_widen = self.faulty_widenings(&[]);
        if fix.is_empty() && widen.is_empty() {
            self.routing.say("Nothing faulty to fix.".into());
            cx.notify();
            return;
        }
        self.ensure_board_footprints();
        let derived = self.derived();
        let wanted: Vec<(End, End)> = Vec::new();
        let drawing = (*self.drawing).clone();
        let footprints = derived.footprints.clone();
        let engine = self.route_engine();
        let push = self.routing.push_aside();
        let taken: Vec<Uuid> = fix
            .iter()
            .flat_map(|re| re.tracks.iter().chain(&re.vias).copied())
            .collect();
        let count = fix.len();
        self.routing.clear_note();
        self.run_routing(
            "Routing",
            count + wanted.len(),
            move |progress| {
                // Widened first, so the routes laid after keep clear of them.
                let mut drawing = drawing;
                let (mut widened, mut crowded) =
                    widen_where_clear(&mut drawing, &footprints, &widen);
                let (mut fixed, kept) =
                    reroute_each(&drawing, &footprints, &fix, Some(engine), &mut || {
                        progress.step();
                        !progress.stopped()
                    })?;
                // A narrow track in a route that couldn't be laid again is
                // widened where it is instead.
                let instead: Vec<Fix> = every_widen
                    .into_iter()
                    .filter(|w| {
                        matches!(w, Fix::WidenTrack { track, .. }
                            if kept.iter().any(|(i, _)| fix[*i].tracks.contains(track)))
                    })
                    .collect();
                let (more, left) = widen_where_clear(&mut fixed, &footprints, &instead);
                widened += more;
                crowded += left;
                let (layings, failed) =
                    lay_all(&fixed, &footprints, &wanted, (engine, push), progress);
                Some((fixed, (widened, crowded), kept, layings, failed))
            },
            move |view, done, current, cx| {
                let said: String = match (done, current) {
                    (_, false) => "The board changed while routing, so nothing changed.".into(),
                    (None, true) => "Stopped, so nothing changed.".into(),
                    (Some((fixed, (widened, crowded), kept, layings, failed)), true) => {
                        // Nothing widened, laid again or routed: no change, no undo.
                        if widened > 0 || kept.len() < count || !layings.is_empty() {
                            view.push_undo();
                            view.drawing = Arc::new(fixed);
                            view.file.mark_dirty();
                            view.pcb.keep_selected(|id| !taken.contains(id));
                            for laying in &layings {
                                view.put_laying(laying);
                            }
                        }
                        // What the old copper leaves dead goes too.
                        let trimmed = if kept.len() < count {
                            view.trim_in_place()
                        } else {
                            Default::default()
                        };
                        let mut note = Vec::new();
                        let plural = |n: usize| if n == 1 { "" } else { "s" };
                        if widened > 0 {
                            note.push(format!("Widened {widened} narrow track{}.", plural(widened)));
                        }
                        if crowded > 0 {
                            note.push(format!(
                                "Left {crowded} narrow track{} as {}: wider would crowd other copper.",
                                plural(crowded),
                                if crowded == 1 { "it was" } else { "they were" }
                            ));
                        }
                        if count > 0 {
                            note.push(relaid_note(count, &kept));
                        }
                        if !layings.is_empty() || !failed.is_empty() {
                            note.push(routed_note(&layings, &failed));
                        }
                        if !trimmed.is_empty() {
                            note.push(trimmed.note());
                        }
                        note.join(" ")
                    }
                };
                view.routing.say(said);
                cx.notify();
            },
            cx,
        );
    }
}

/// The way Tab lays when the engine finds none and copper may be pushed
/// aside: [`plan_pushing`] on `drawing` with the clicked corners so far
/// (`pending`) on it, never moving them; or `why` with the pushing reason
/// after it.
fn push_instead(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    netlist: &Netlist,
    request: Request,
    pending: Option<ecad_core::Track>,
    why: Why,
) -> Result<Laying, Why> {
    let mut drawing = drawing.clone();
    if let Some(track) = &pending {
        if let Some(board) = drawing
            .board_page_index()
            .and_then(|page| drawing.pages[page].board.as_mut())
        {
            board.tracks.push(track.clone());
        }
    }
    let Some(router) = Router::new(&drawing, footprints) else {
        return Err(why);
    };
    let mut may = Pushable::of(&drawing, footprints);
    if let Some(track) = &pending {
        may.tracks.remove(&track.id);
    }
    plan_pushing(&router, &drawing, footprints, netlist, request, &may).map_err(|pushing| Why {
        reason: format!("{}; pushing aside: {}", why.reason, pushing.reason),
        ..why
    })
}

/// What `layings` push aside, in a few words to follow a note: " (pushed
/// 3 tracks aside)", " (pushed a track and a via aside)"; empty when they
/// push nothing.
pub(super) fn pushed_note<'a>(layings: impl IntoIterator<Item = &'a Laying>) -> String {
    let (tracks, vias) = layings.into_iter().fold((0, 0), |(t, v), l| {
        (t + l.shoved.tracks.len(), v + l.shoved.vias.len())
    });
    let count = |n: usize, one: &str| match n {
        0 => None,
        1 => Some(format!("a {one}")),
        n => Some(format!("{n} {one}s")),
    };
    let what: Vec<String> = [count(tracks, "track"), count(vias, "via")]
        .into_iter()
        .flatten()
        .collect();
    if what.is_empty() {
        String::new()
    } else {
        format!(" (pushed {} aside)", what.join(" and "))
    }
}

/// What routing `layings`, and failing on `failed`, says.
fn routed_note(layings: &[Laying], failed: &[String]) -> String {
    let laid = layings.len();
    let pushed = pushed_note(layings);
    match failed.first() {
        None => format!("Routed {laid}{pushed}."),
        Some(first) => format!(
            "Routed {laid} of {}{pushed}. {first}{}",
            laid + failed.len(),
            if failed.len() > 1 {
                format!(" (and {} more)", failed.len() - 1)
            } else {
                String::new()
            }
        ),
    }
}

/// What laying `count` faulty routes again says, `kept` being the ones
/// that couldn't be (where, and why).
fn relaid_note(count: usize, kept: &[(usize, String)]) -> String {
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    match kept.first() {
        None => format!("Laid {count} faulty route{} again.", plural(count)),
        Some((_, why)) => format!(
            "Laid {} of {count} faulty routes again; {} kept as {} ({why}).",
            count - kept.len(),
            kept.len(),
            if kept.len() == 1 {
                "it was"
            } else {
                "they were"
            },
        ),
    }
}

/// `wanted` laid in turn by `engine` on a copy of the board in `drawing`,
/// each round the ones before, skipping any an earlier one already joined;
/// with `push`, one the engine can't route pushes aside copper that was on
/// the board before. The routes, and why any couldn't be. Stops early if
/// told to.
fn lay_all(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    (engine, push): (&'static dyn RouteEngine, bool),
    progress: &Progress,
) -> (Vec<Laying>, Vec<String>) {
    let may = (push && !wanted.is_empty()).then(|| Pushable::of(drawing, footprints));
    let steer = Steer::default()
        .with_engine(Some(engine))
        .with_push(may.as_ref());
    let netlist = Netlist::new(drawing);
    let mut drawing = drawing.clone();
    let mut layings = Vec::new();
    let mut failed = Vec::new();
    let mut pours = Pours::default();
    for (from, to) in wanted {
        if progress.stopped() {
            break;
        }
        if !joined(&drawing, footprints, &mut pours, from.at, to.at) {
            let request = Request {
                from: from.at,
                from_layers: None,
                to: to.at,
                to_layers: None,
                width: None,
            };
            match plan_connection_along(&drawing, footprints, &netlist, &mut pours, request, steer)
            {
                Ok(laying) => {
                    pours.put(&mut drawing, &laying);
                    layings.push(laying);
                }
                Err(why) => {
                    failed.push(format!("{} → {}: {}", from.label(), to.label(), why.reason))
                }
            }
        }
        progress.step();
    }
    (layings, failed)
}
