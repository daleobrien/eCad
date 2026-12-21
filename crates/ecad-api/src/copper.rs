//! Two more reading commands, for the edits: `copper`, the board's tracks,
//! vias and drafts with the ids `delete` takes, and `swaps`, the pin and
//! gate swaps the board suggests with the keys `swap_pins` takes.

use std::collections::{HashMap, HashSet};

use ecad_core::connections::Routability;
use ecad_core::derived::Derived;
use ecad_core::draft::{BoardDraft, DraftItem};
use ecad_core::{swaps, Board, CopperLayer};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::paths::Roots;
use crate::reply::*;
use crate::session::Session;
use crate::xy;

/// The nets called `names`, as indices into the netlist.
pub(crate) fn nets_named(derived: &Derived, names: &[String]) -> ApiResult<HashSet<usize>> {
    let nets = &derived.netlist.nets;
    let index = |name: &String| {
        nets.iter()
            .position(|net| net.name == *name)
            .ok_or_else(|| ApiError::not_found(format!("no net {name}")))
    };
    names.iter().map(index).collect()
}

/// The net each track and via is on, by the copper's id.
pub(crate) fn copper_nets(derived: &Derived) -> HashMap<Uuid, usize> {
    let Some(copper) = derived.copper.as_ref() else {
        return HashMap::new();
    };
    let of_group = copper.net_of_group();
    let ids = copper.tracks.iter().map(|t| t.id);
    ids.chain(copper.vias.iter().map(|v| v.id))
        .zip(copper.group.iter().skip(copper.track_base()))
        .filter_map(|(id, group)| Some((id, *of_group.get(group)?)))
        .collect()
}

pub(crate) fn copper(
    session: &mut Session,
    _: &Roots,
    only: Option<&[String]>,
) -> ApiResult<CopperList> {
    let derived = session.derived();
    let drawing = &session.drawing;
    let board = drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_ref())
        .ok_or_else(|| ApiError::not_found("the drawing has no board"))?;
    let only = only.map(|names| nets_named(&derived, names)).transpose()?;
    let nets = copper_nets(&derived);
    let wanted = |id: &Uuid| {
        let on = |only: &HashSet<usize>| nets.get(id).is_some_and(|net| only.contains(net));
        only.as_ref().is_none_or(on)
    };
    let net = |id: &Uuid| {
        let net = nets.get(id).and_then(|&n| derived.netlist.nets.get(n));
        net.map(|net| net.name.clone())
    };
    let tracks = board.tracks.iter().filter(|t| wanted(&t.id));
    let vias = board.vias.iter().filter(|v| wanted(&v.id));
    let drafts = board.drafts.iter().filter(|_| only.is_none());
    Ok(CopperList {
        revision: session.revision,
        tracks: tracks
            .map(|track| TrackRow {
                id: track.id.to_string(),
                net: net(&track.id),
                layer: String::from(track.layer),
                width: track.width,
                points: track.points.iter().map(|p| xy(*p)).collect(),
                route: route_of(board, track.id),
            })
            .collect(),
        vias: vias
            .map(|via| ViaRow {
                id: via.id.to_string(),
                net: net(&via.id),
                at: xy(via.at),
                diameter: via.diameter,
                drill: via.drill,
                layers: layer_names(&board.layers(), via.layers()),
            })
            .collect(),
        drafts: drafts.map(draft_row).collect(),
    })
}

/// The laid route that track `id` is part of.
fn route_of(board: &Board, id: Uuid) -> Option<String> {
    let route = board.routes.iter().find(|r| r.tracks.contains(&id))?;
    Some(route.id.to_string())
}

/// The layers of `stack` in the bitmask `layers`.
fn layer_names(stack: &[CopperLayer], layers: u32) -> Vec<String> {
    stack
        .iter()
        .filter(|layer| layers & (1 << layer.depth()) != 0)
        .map(|layer| String::from(*layer))
        .collect()
}

fn draft_row(draft: &BoardDraft) -> DraftRow {
    let bounds = draft.bounds();
    DraftRow {
        id: draft.id.to_string(),
        number: match &draft.item {
            DraftItem::Pad(pad) => Some(pad.number),
            DraftItem::Graphic(_) => None,
        },
        bounds: [bounds.x, bounds.y, bounds.max_x(), bounds.max_y()],
    }
}

/// The swaps the board suggests, best first, as the app's Swaps card has
/// them.
pub(crate) fn suggested(session: &mut Session) -> Vec<swaps::Suggestion> {
    let derived = session.derived();
    let copper = derived.copper.as_ref();
    copper
        .map(|copper| swaps::suggest(&session.drawing, copper))
        .unwrap_or_default()
}

pub(crate) fn swap_list(session: &mut Session, _: &Roots) -> ApiResult<SwapList> {
    let found = suggested(session);
    let figures = |r: &Routability| SwapFigures {
        unrouted: r.unrouted,
        crossings: r.crossings,
        length: r.length,
    };
    let row = |swap: &swaps::Suggestion| SwapRow {
        key: swap.key(),
        text: swap.text.clone(),
        short: swaps::short(&session.drawing, &swap.swap),
        gain: swap.gain(),
        before: figures(&swap.before),
        after: figures(&swap.after),
        deletes_tracks: swap.rip_tracks.len(),
        deletes_vias: swap.rip_vias.len(),
        pads: swap.pads.iter().map(|p| xy(*p)).collect(),
    };
    Ok(SwapList {
        revision: session.revision,
        swaps: found.iter().map(row).collect(),
    })
}
