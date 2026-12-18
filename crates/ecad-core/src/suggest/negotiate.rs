//! PathFinder's run (R13): the connections asked for routed together on
//! Maze's grid with negotiated congestion ([`crate::engine::negotiate`]),
//! then laid one by one, each round the ones before, with one router
//! grown as each is laid (R12).

use std::collections::HashMap;

use super::pour_link::{plan_connection_with, pour_way};
use super::{
    end_pads, grow, joined, lay_found, plan_connection_in, setup, style_of, Pours, Request, Setup,
    Suggestion, Why,
};
use uuid::Uuid;

use crate::board::{Track, Via};
use crate::connections::End;
use crate::engine::{self, board_pitch, Ask, Job, Run, Settled, MAZE};
use crate::footprint::Footprint;
use crate::laid::Laying;
use crate::model::Drawing;
use crate::netlist::Netlist;
use crate::route::Router;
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
        engine::negotiate(&job, &asks, go_on)?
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
    // With pushing, last, those the rounds found no way for at all.
    let stuck = (0..n).filter(|&k| push.is_some() && matches!(settled[k], Settled::None(_)));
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
                let direct = lay_found(laid, &drawing, &netlist, request, runs);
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
        if !go_on() {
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
            working.add(tracks, vias, *pad);
        }
        working.refile();
    }
    working
}
