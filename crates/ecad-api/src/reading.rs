//! The reading commands, Design Check and the cost hints: each made from
//! core's types, as the app's panels and cards read them.

use std::collections::HashMap;

use ecad_core::checks::{Issue, Place};
use ecad_core::cost::{self, Features, Hints};
use ecad_core::net_props::Priority;
use ecad_core::units::group_id;
use ecad_core::{diff, document, rules, BoardPlacement, Corner, Cutout, Netlist};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::paths::Roots;
use crate::reply::*;
use crate::session::Session;
use crate::xy;

/// `corners` as replies give them, a straight side's with no bend.
fn corner_rows(corners: &[Corner]) -> Vec<Vec<f64>> {
    let row = |c: &Corner| match c.bend {
        0.0 => vec![c.at.x, c.at.y],
        bend => vec![c.at.x, c.at.y, bend],
    };
    corners.iter().map(row).collect()
}

fn cutout_row(cutout: &Cutout) -> CutoutRow {
    CutoutRow {
        id: cutout.id.to_string(),
        name: Some(cutout.name.clone()).filter(|name| !name.is_empty()),
        corners: corner_rows(&cutout.corners()),
    }
}

pub(crate) fn info(session: &mut Session, _: &Roots) -> ApiResult<Info> {
    let derived = session.derived();
    let drawing = &session.drawing;
    let pages = drawing
        .pages
        .iter()
        .enumerate()
        .map(|(index, page)| PageInfo {
            index,
            name: page.name.clone(),
            parts: page.parts.len(),
            board: page.board.is_some(),
        })
        .collect();
    let board = drawing.board_page_index().and_then(|page| {
        let board = drawing.pages[page].board.as_ref()?;
        let bounds = board.outline_bounds();
        let missing_footprints = board
            .placements
            .iter()
            .map(|p| p.footprint.clone())
            .filter(|name| !derived.footprints.contains_key(name))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        Some(BoardInfo {
            page,
            width: bounds.w,
            height: bounds.h,
            outline: corner_rows(&board.corners()),
            cutouts: board.cutouts.iter().map(cutout_row).collect(),
            layers: board.layer_count,
            thickness: board.thickness,
            placements: board.placements.len(),
            tracks: board.tracks.len(),
            vias: board.vias.len(),
            pours: board.zones.len(),
            pads: derived.copper.as_ref().map_or(0, |c| c.pads.len()),
            missing_footprints,
        })
    });
    Ok(Info {
        name: session.name.clone(),
        revision: session.revision,
        pages,
        parts: drawing.pages.iter().map(|p| p.parts.len()).sum(),
        board,
    })
}

pub(crate) fn parts(session: &mut Session, _: &Roots) -> ApiResult<PartList> {
    let drawing = &session.drawing;
    let board = drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_ref());
    // Every unit of a part shows the part's one placement.
    let placements: HashMap<Uuid, &BoardPlacement> = board
        .iter()
        .flat_map(|board| board.placements.iter())
        .filter_map(|p| Some((drawing.placement_group(p)?, p)))
        .collect();
    let mut parts = Vec::new();
    for (page, sheet) in drawing.pages.iter().enumerate() {
        for part in &sheet.parts {
            let Some(info) = part.info.as_ref() else {
                continue;
            };
            let placement = placements.get(&group_id(part)).copied();
            parts.push(PartRow {
                id: part.id.to_string(),
                page,
                reference: part.reference_text(),
                value: info.value.clone(),
                footprint: info.footprint.clone(),
                name: info.name.clone(),
                description: info.description.clone(),
                placement: placement.map(placement_row),
            });
        }
    }
    Ok(PartList { parts })
}

fn placement_row(placement: &BoardPlacement) -> PlacementRow {
    let side = if placement.is_bottom() {
        "bottom"
    } else {
        "top"
    };
    PlacementRow {
        id: placement.id.to_string(),
        at: xy(placement.offset),
        rotation: placement.rotation.to_degrees().rem_euclid(360.0),
        side: side.into(),
        locked: placement.locked,
    }
}

pub(crate) fn nets(session: &mut Session, _: &Roots) -> ApiResult<NetList> {
    let derived = session.derived();
    let nets = derived
        .netlist
        .nets
        .iter()
        .map(|net| NetRow {
            name: net.name.clone(),
            named: net.is_named,
            pins: net.pins.len(),
        })
        .collect();
    Ok(NetList { nets })
}

pub(crate) fn net(session: &mut Session, name: &str) -> ApiResult<NetInfo> {
    let derived = session.derived();
    let drawing = &session.drawing;
    let net = derived
        .netlist
        .nets
        .iter()
        .find(|net| net.name == name)
        .ok_or_else(|| ApiError::not_found(format!("no net {name}")))?;
    let mut pins: Vec<String> = net
        .pins
        .iter()
        .map(|r| Netlist::pin_name(*r, drawing))
        .collect();
    pins.sort();
    let props = drawing.net_props(name);
    let guess = rules::guessed_base(drawing, net);
    let board = drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_ref());
    let (class, track_width, clearance, narrow_to) = match board {
        Some(board) => {
            let ruled = rules::net_rules(drawing, board, name, guess);
            let show = |r: rules::Ruled| Ruled {
                value: r.value,
                reason: r.reason(&props, &ruled.class),
            };
            (
                ruled.class.clone(),
                Some(show(ruled.track_width)),
                Some(show(ruled.clearance)),
                ruled.narrow_ends.map(|narrow| narrow.width),
            )
        }
        None => (rules::class_of(drawing, name, guess).0, None, None, None),
    };
    Ok(NetInfo {
        name: net.name.clone(),
        named: net.is_named,
        pins,
        class,
        current: props.current,
        voltage: props.voltage,
        priority: match props.priority {
            Priority::Low => NetPriority::Low,
            Priority::Normal => NetPriority::Normal,
            Priority::First => NetPriority::First,
        },
        pair_with: props.pair_with,
        pair_gap: props.pair_gap,
        max_length: props.length,
        min_length: props.min_length,
        track_width,
        clearance,
        narrow_to,
    })
}

pub(crate) fn connections(session: &mut Session, _: &Roots) -> ApiResult<ConnectionList> {
    let derived = session.derived();
    let routability = derived.connections.routability();
    let connections = derived
        .connections
        .list
        .iter()
        .map(|c| ConnectionRow {
            net: derived
                .netlist
                .nets
                .get(c.net)
                .map(|n| n.name.clone())
                .unwrap_or_default(),
            from: c.from.label(),
            to: c.to.label(),
            from_at: xy(c.from.at),
            to_at: xy(c.to.at),
        })
        .collect();
    Ok(ConnectionList {
        unrouted: routability.unrouted,
        crossings: routability.crossings,
        length: routability.length,
        connections,
    })
}

pub(crate) fn text_form(session: &mut Session, _: &Roots) -> ApiResult<TextForm> {
    let bytes = document::write_drawing_text(&session.drawing)
        .map_err(|e| ApiError::failed(format!("{e:#}")))?;
    let text = String::from_utf8(bytes).map_err(|e| ApiError::failed(e.to_string()))?;
    Ok(TextForm { text })
}

pub(crate) fn diff(session: &mut Session, roots: &Roots, against: &str) -> ApiResult<DiffReport> {
    let full = roots.resolve(against, true)?;
    let (old, _) = document::load_drawing_noted(&full)
        .map_err(|e| ApiError::failed(format!("could not open {against}: {e:#}")))?;
    let found = diff::compare(&old, &session.drawing);
    let kind = |k: diff::Kind| match k {
        diff::Kind::Added => ChangeKind::Added,
        diff::Kind::Removed => ChangeKind::Removed,
        diff::Kind::Changed => ChangeKind::Changed,
    };
    Ok(DiffReport {
        summary: found.summary(),
        parts: found
            .parts
            .iter()
            .map(|p| PartChange {
                kind: kind(p.kind),
                page: p.page,
                label: p.label.clone(),
                what: p.what.clone(),
            })
            .collect(),
        nets: found
            .nets
            .iter()
            .map(|n| NetChange {
                kind: kind(n.kind),
                name: n.name.clone(),
                was: n.was.clone(),
                joined: n.joined.clone(),
                left: n.left.clone(),
            })
            .collect(),
    })
}

fn problem(issue: &Issue) -> CheckProblem {
    let (page, on_board, at) = match issue.place {
        Place::Sheet { page, point, .. } => (page, false, point),
        Place::Board { page, at } => (page, true, at),
    };
    CheckProblem {
        severity: if issue.is_error() {
            Severity::Error
        } else {
            Severity::Warning
        },
        rule: issue.rule.slug().to_string(),
        message: issue.message.clone(),
        why: issue.rule.why().to_string(),
        key: issue.key.clone(),
        page,
        on_board,
        at: xy(at),
        fix: issue.fix.as_ref().map(|f| f.label()),
        fix_key: issue.fix_key(),
    }
}

pub(crate) fn check(session: &mut Session, _: &Roots) -> ApiResult<CheckReport> {
    let report = session.report();
    Ok(CheckReport {
        summary: report.status(),
        errors: report.errors(),
        warnings: report.warnings(),
        unrouted: report.unrouted,
        problems: report.open.iter().map(problem).collect(),
        waived: report
            .waived
            .iter()
            .map(|(issue, reason)| WaivedProblem {
                problem: problem(issue),
                reason: reason.clone(),
            })
            .collect(),
    })
}

fn estimate(e: &cost::Estimate) -> Estimate {
    Estimate {
        cost: e.cost,
        days: [e.days.0, e.days.1],
        reasons: e.reasons.clone(),
        summary: e.summary(),
    }
}

pub(crate) fn costs(session: &mut Session, _: &Roots) -> ApiResult<Costs> {
    let derived = session.derived();
    let drawing = &session.drawing;
    let board = drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_ref())
        .ok_or_else(|| ApiError::not_found("the drawing has no board"))?;
    let drills = derived
        .copper
        .as_ref()
        .map(cost::plated_drills)
        .unwrap_or_default();
    let hints = Hints::new(&Features::of(board, drills));
    Ok(Costs {
        layers: hints.layers,
        now: estimate(&hints.now),
        more: LayerEstimate {
            layers: hints.more.0,
            estimate: estimate(&hints.more.1),
        },
        fewer: hints.fewer.as_ref().map(|(layers, e)| LayerEstimate {
            layers: *layers,
            estimate: estimate(e),
        }),
    })
}
