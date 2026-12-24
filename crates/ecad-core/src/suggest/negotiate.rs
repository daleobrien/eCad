//! PathFinder's run (R13): the connections asked for routed together on
//! Maze's grid with negotiated congestion ([`crate::engine::negotiate`]),
//! then laid one by one, each round the ones before, with one router
//! grown as each is laid (R12). Ways of one net share room in the rounds,
//! so two may have a via in one place: the later is laid to the via that's
//! there ([`lay_sharing`]).

use std::collections::HashMap;

use super::pour_link::{plan_connection_with, pour_way};
use super::{
    end_pads, grow, joined, lay_found, plan_connection_in, setup, style_of, Pours, Request, Setup,
    Suggestion, Why,
};
use uuid::Uuid;

use crate::board::{Track, Via};
use crate::connections::End;
use crate::copper_index::Item;
use crate::engine::neck::may_narrow;
use crate::engine::{self, board_pitch, share_vias, Ask, Going, Job, Run, Settled, MAZE};
use crate::footprint::Footprint;
use crate::geometry::Pt;
use crate::laid::Laying;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::request::pad_via;
use crate::route::{Router, Start};
use crate::shove::Pushable;
use crate::topo::Steer;

/// What PathFinder made of the connections asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Negotiated {
    /// One for each connection the board didn't already join, in
    /// `wanted`'s order.
    pub suggestions: Vec<Suggestion>,
    /// How many rounds it took (1 when nothing fought).
    pub rounds: usize,
    /// How many still fought in the round kept.
    pub fighting: usize,
}

/// `wanted` routed together by PathFinder on Maze's grid
/// ([`crate::engine::negotiate`]), then laid one by one: those joined
/// through a pour first, then the ways that didn't fight, then the rest,
/// each threaded onto the map round what's laid, and failing that routed
/// by Maze round it. With `push`, that Maze routing (and a connection
/// with no way at all) may push aside the copper in it (R16b); the rounds
/// and their ways never push. `go_on` is called after each search and
/// each laying; `None` when it stopped the work.
pub fn suggest_negotiated(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    push: Option<&Pushable>,
    go_on: &mut dyn FnMut() -> bool,
) -> Option<Negotiated> {
    let mut steps = |going| going != Going::Step || go_on();
    negotiated_while(drawing, footprints, wanted, push, &|| true, &mut steps)
}

/// [`suggest_negotiated`], given up too once `needed` says no, asked
/// before each of the searches made at once. `go_on` hears too how many
/// the rounds can never route ([`Going::Never`]).
pub(super) fn negotiated_while(
    drawing: &Drawing,
    footprints: &HashMap<String, Footprint>,
    wanted: &[(End, End)],
    push: Option<&Pushable>,
    needed: engine::Needed,
    go_on: &mut dyn FnMut(Going) -> bool,
) -> Option<Negotiated> {
    let netlist = Netlist::new(drawing);
    let mut drawing = drawing.clone();
    let mut router = Router::new(&drawing, footprints);
    let mut pours = Pours::default();
    let todo: Vec<usize> = (0..wanted.len())
        .filter(|&i| {
            !joined(
                &drawing,
                footprints,
                &mut pours,
                wanted[i].0.at,
                wanted[i].1.at,
            )
        })
        .collect();
    let requests: Vec<Request> = todo
        .iter()
        .map(|&i| Request {
            from: wanted[i].0.at,
            from_layers: None,
            to: wanted[i].1.at,
            to_layers: None,
            width: None,
        })
        .collect();
    let suggestion = |k: usize, result: Result<Laying, Why>| Suggestion {
        from: wanted[todo[k]].0.clone(),
        to: wanted[todo[k]].1.clone(),
        result,
    };
    let (Some(board), Some(board_setup)) = (&router, setup(&drawing)) else {
        return Some(Negotiated {
            suggestions: (0..todo.len())
                .map(|k| suggestion(k, Err(Why::plain("There's no board"))))
                .collect(),
            rounds: 0,
            fighting: 0,
        });
    };

    // The rounds, on the board as it is.
    let asks: Vec<Ask> = requests
        .iter()
        .map(|&request| Ask {
            request,
            pour: pour_way(board, &drawing, footprints, &netlist, &mut pours, request),
        })
        .collect();
    let rounds = {
        let style = style_of(&drawing, &netlist);
        let job = Job {
            router: board,
            setup: &board_setup,
            style_of: &style,
        };
        engine::negotiate(&job, &asks, needed, go_on)?
    };

    // The laying: pours first, then the clean ways, then those that fought.
    let maze = Steer {
        engine: Some(&MAZE),
        ..Steer::default()
    }
    .with_push(push);
    let settled = &rounds.settled;
    let n = settled.len();
    let pour_first = (0..n).filter(|&k| matches!(settled[k], Settled::Pour));
    let clean = (0..n).filter(|&k| matches!(&settled[k], Settled::Way { fight: None, .. }));
    let fought = (0..n).filter(|&k| matches!(&settled[k], Settled::Way { fight: Some(_), .. }));
    // Last, those the rounds found no way for at all, where pushing or
    // narrow ends may make one.
    let narrows = |k: usize| {
        let (from, _) = end_pads(board.copper(), requests[k].from, requests[k].to);
        from.and_then(|pad| board.copper().pads[pad].net)
            .is_some_and(|net| may_narrow(board.limits(), net))
    };
    let narrows: Vec<bool> = (0..n).map(narrows).collect();
    let stuck = (0..n)
        .filter(|&k| (push.is_some() || narrows[k]) && matches!(settled[k], Settled::None(_)));
    let mut results: Vec<Option<Result<Laying, Why>>> = settled
        .iter()
        .map(|s| match s {
            Settled::None(why) => Some(Err(why.clone())),
            _ => None,
        })
        .collect();
    // Each way's room held while the others are laid: its grid way as
    // copper on its net, so pulling one way tight can't take another's
    // room. Taken out as each is done; its own is its net's, so ignored
    // while it's laid.
    let mut held: Vec<Option<Held>> = (0..n)
        .map(|k| match (&settled[k], &router) {
            (Settled::Way { runs, .. }, Some(real)) => {
                holding(real, &board_setup, requests[k], runs)
            }
            _ => None,
        })
        .collect();
    let mut working = router.as_ref().map(|real| with_held(real, &held));
    for k in pour_first.chain(clean).chain(fought).chain(stuck) {
        let request = requests[k];
        let (from, to) = &wanted[todo[k]];
        // An earlier laying of its net may join it now.
        if joined(&drawing, footprints, &mut pours, from.at, to.at) {
            if held[k].take().is_some() {
                working = router.as_ref().map(|real| with_held(real, &held));
            }
            continue;
        }
        let Some(laid) = &working else {
            continue;
        };
        let result = match &settled[k] {
            Settled::Way { runs, fight } => {
                let direct = lay_sharing(
                    (laid, router.as_ref().unwrap_or(laid)),
                    (&drawing, footprints, &netlist),
                    &mut pours,
                    request,
                    runs,
                )
                .map(|laying| {
                    let style = style_of(&drawing, &netlist);
                    share_vias(laid, &board_setup, style, request, maze, laying)
                });
                let found = plan_connection_with(
                    laid, &drawing, footprints, &netlist, &mut pours, request, direct, None,
                );
                match found {
                    Ok(laying) => Ok(laying),
                    Err(_) => {
                        let again = plan_connection_in(
                            laid, &drawing, footprints, &netlist, &mut pours, request, maze,
                        );
                        match (again, fight) {
                            (Ok(laying), _) => Ok(laying),
                            (Err(_), Some(fight)) => {
                                let names: Vec<&str> = fight
                                    .nets
                                    .iter()
                                    .take(3)
                                    .map(|&net| laid.net_name(net))
                                    .collect();
                                let names = if names.is_empty() {
                                    "other routes".to_string()
                                } else {
                                    names.join(" and ")
                                };
                                Err(Why {
                                    reason: format!(
                                        "Needs the room {names} takes here (no way found in {} rounds)",
                                        rounds.rounds
                                    ),
                                    at: Some(fight.at),
                                    fix: None,
                                })
                            }
                            (Err(why), None) => Err(why),
                        }
                    }
                }
            }
            _ => plan_connection_in(
                laid, &drawing, footprints, &netlist, &mut pours, request, maze,
            ),
        };
        if let Ok(laying) = &result {
            pours.put(&mut drawing, laying);
            grow(&mut router, &drawing, footprints, laying, request);
        }
        // Its held room gives way to what was laid, if anything.
        held[k] = None;
        working = router.as_ref().map(|real| with_held(real, &held));
        results[k] = Some(result);
        if !go_on(Going::Step) {
            return None;
        }
    }

    let suggestions = results
        .into_iter()
        .enumerate()
        .filter_map(|(k, result)| Some(suggestion(k, result?)))
        .collect();
    Some(Negotiated {
        suggestions,
        rounds: rounds.rounds,
        fighting: rounds.fighting,
    })
}

/// Where a way stops: a place, the layers it's joined on there (a
/// bitmask), and the connected group of the copper there.
#[derive(Copy, Clone)]
struct Stop {
    at: Pt,
    layers: u32,
    group: usize,
}

/// The way `runs` for `request` laid round the copper `laid` knows
/// ([`lay_found`]), sharing its net's vias: where one of its vias would be
/// too close to one of its net already on the board (`real`: that board,
/// with no room held), it goes to that via instead, and what joins two
/// places the board joins already is left out. Or why it can't be, a via
/// still too close included.
fn lay_sharing(
    (laid, real): (&Router, &Router),
    (drawing, footprints, netlist): (&Drawing, &HashMap<String, Footprint>, &Netlist),
    pours: &mut Pours,
    request: Request,
    runs: &[Run],
) -> Result<Laying, Why> {
    let (Some(a), Some(b)) = end_pads(real.copper(), request.from, request.to) else {
        return lay_found(laid, drawing, netlist, request, runs);
    };
    let start = real.start_of(a);
    let radius = setup(drawing).map_or(0.0, |setup| setup.via.0 / 2.0);
    // The vias to share, each with the run it ends.
    let shared: Vec<(usize, &Via)> = runs
        .windows(2)
        .enumerate()
        .filter_map(|(i, pair)| {
            let at = *pair[1].line.first()?;
            let clash = real.own_via_in_the_way(start, at, radius)?;
            let Item::Via(v) = real.index().shapes[clash.shape].item else {
                return None;
            };
            let via = &real.copper().vias[v];
            (via.on(pair[0].layer) && via.on(pair[1].layer)).then_some((i, via))
        })
        .collect();
    if shared.is_empty() {
        let laying = lay_found(laid, drawing, netlist, request, runs)?;
        return vias_clear(real, start, laying);
    }
    let copper = if pours.reach(drawing, footprints, request.from, request.to) {
        pours.with_copper(drawing, footprints).1
    } else {
        pours.bare_copper(drawing, footprints)
    };
    let vias_from = copper.track_base() + copper.tracks.len();
    let pad = |p: usize| {
        let site = &real.copper().pads[p];
        let (at, more) = pad_via(real, p).unwrap_or((site.center, 0));
        Stop {
            at,
            layers: site.layers | more,
            group: copper.group[p],
        }
    };
    // The way's stops, each with the first run after it.
    let mut stops = vec![(pad(a), 0)];
    for (i, via) in shared {
        if let Some(v) = copper.vias.iter().position(|c| c.id == via.id) {
            let stop = Stop {
                at: via.at,
                layers: via.layers(),
                group: copper.group[vias_from + v],
            };
            stops.push((stop, i + 1));
        }
    }
    stops.push((pad(b), runs.len()));
    let mut laying: Option<Laying> = None;
    let mut k = 0;
    loop {
        // On from the last stop the board joins to this one.
        let here = stops[k].0.group;
        k = (k..stops.len())
            .rev()
            .find(|&j| stops[j].0.group == here)
            .unwrap_or(k);
        let Some(&(to, end)) = stops.get(k + 1) else {
            break;
        };
        let (from, first) = stops[k];
        let mut piece = runs[first..end].to_vec();
        if let Some(p) = piece.first_mut().and_then(|run| run.line.first_mut()) {
            *p = from.at;
        }
        if let Some(p) = piece.last_mut().and_then(|run| run.line.last_mut()) {
            *p = to.at;
        }
        let asked = Request {
            from: from.at,
            from_layers: Some(from.layers),
            to: to.at,
            to_layers: Some(to.layers),
            ..request
        };
        let part = lay_found(laid, drawing, netlist, asked, &piece)?;
        match &mut laying {
            Some(whole) => whole.join(part),
            None => laying = Some(part),
        }
        k += 1;
    }
    let laying = laying.ok_or_else(|| Why::plain("Its pads are joined already"))?;
    vias_clear(real, start, laying)
}

/// `laying`, of a route started on `start`, if its vias are clear of the
/// copper `real` knows and of each other; or why not.
fn vias_clear(real: &Router, start: Start, laying: Laying) -> Result<Laying, Why> {
    let hole_gap = real.limits().fab.hole_gap;
    for (i, via) in laying.vias.iter().enumerate() {
        let radius = via.diameter / 2.0;
        let clash = real
            .via_in_the_way(start, via.at, radius)
            .or_else(|| real.own_via_in_the_way(start, via.at, radius));
        let reason = match clash {
            Some(clash) => real.reason(&clash),
            None if laying.vias[..i].iter().any(|other| {
                via.at.distance(other.at) - (via.drill + other.drill) / 2.0 < hole_gap - 1e-6
            }) =>
            {
                "Two of its vias are too close".into()
            }
            None => continue,
        };
        return Err(Why {
            at: Some(via.at),
            ..Why::plain(&reason)
        });
    }
    Ok(laying)
}

/// A way's room held while the others are laid: its tracks and vias, and
/// the pad they're joined to.
type Held = (Vec<Track>, Vec<Via>, usize);

/// The grid way `runs` for `request` as copper on its net: each run a
/// track of the net's width, a via where one run meets the next, each half
/// the grid's pitch wider either side (the grid judges gaps to half a
/// pitch, and the way laid may stray that far from it). `None` if it
/// doesn't start on a pad.
fn holding(router: &Router, setup: &Setup, request: Request, runs: &[Run]) -> Option<Held> {
    let first = runs.first()?;
    let pitch = board_pitch(&setup.outline);
    let pad = end_pads(router.copper(), request.from, request.to).0?;
    let start = router.start_at(request.from, first.layer);
    let width = start
        .net
        .and_then(|net| router.limits().width(Some(net)))
        .unwrap_or(setup.track_width);
    let tracks = runs
        .iter()
        .filter(|run| run.line.len() >= 2)
        .map(|run| Track::new(run.layer, width + pitch, run.line.clone()))
        .collect();
    let vias = runs[1..]
        .iter()
        .filter_map(|run| run.line.first())
        .map(|&at| Via {
            id: Uuid::new_v4(),
            at,
            diameter: setup.via.0 + pitch,
            drill: setup.via.1,
            span: None,
            net: None,
        })
        .collect();
    Some((tracks, vias, pad))
}

/// `real` with the room in `held` added: what the next way is laid round.
fn with_held(real: &Router, held: &[Option<Held>]) -> Router {
    let mut working = real.clone();
    if held.iter().any(Option::is_some) {
        for (tracks, vias, pad) in held.iter().flatten() {
            working.hold(tracks, vias, *pad);
        }
        working.refile();
    }
    working
}
