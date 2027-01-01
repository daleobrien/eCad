//! The edits of the board: moving, turning and flipping parts (the laid
//! routes they carry following), drawing a track, and deleting copper.

use std::collections::HashSet;

use ecad_core::draw_track::{draw_track, DrawRefused};
use ecad_core::geometry::Pt;
use ecad_core::laid::settle;
use ecad_core::suggest::Worthy;
use ecad_core::trim::{remove_net_copper, trim_dead_copper};
use ecad_core::{BoardPlacement, CopperLayer, Drawing};
use uuid::Uuid;

use super::names::{board_mut, board_of, parts_named, placement_of, reference};
use super::{length, Done, On};
use crate::copper::{nets_named, suggestion, worthy};
use crate::edit_args::*;
use crate::error::{ApiError, ApiResult};
use crate::reply::{AddedTrack, DeletedItems, Edited, RemovedCopper, SwapMade};
use crate::Api;

/// Moves and turns smaller than this aren't made.
const TINY: f64 = 1e-9;

impl Api {
    pub(crate) fn move_part(&mut self, args: &MovePartArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        self.edit_placements(on, |drawing| {
            let groups = parts_named(drawing, args.parts.iter().map(|p| &p.part))?;
            let mut moved = Vec::new();
            for (wanted, &group) in args.parts.iter().zip(&groups) {
                let placement = free_placement(drawing, group, "move")?;
                let (id, from) = (placement.id, placement.offset);
                let to = place(wanted, from)?;
                if to.distance(from) > TINY {
                    moved.push((id, to));
                }
            }
            let board = board_mut(drawing)?;
            for &(id, to) in &moved {
                if let Some(placement) = board.placements.iter_mut().find(|p| p.id == id) {
                    placement.offset = to;
                }
            }
            Ok(moved.into_iter().map(|(id, _)| id).collect())
        })
    }

    pub(crate) fn rotate_part(&mut self, args: &RotatePartArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let angle = args.to_degrees.or(args.degrees).unwrap_or(90.0);
        if args.degrees.is_some() && args.to_degrees.is_some() {
            return Err(ApiError::bad_argument(
                "give one of `degrees` and `to_degrees`",
            ));
        }
        if !angle.is_finite() {
            return Err(ApiError::bad_argument("the angle must be a number"));
        }
        let turn = angle.to_radians();
        self.edit_placements(on, |drawing| {
            let mut turned = HashSet::new();
            for group in parts_named(drawing, &args.parts)? {
                let placement = free_placement(drawing, group, "turn")?;
                let ids = HashSet::from([placement.id]);
                let by = match args.to_degrees {
                    Some(_) => turn - placement.rotation,
                    None => turn,
                };
                if board_mut(drawing)?.turn_items(&ids, by) {
                    turned.extend(ids);
                }
            }
            Ok(turned)
        })
    }

    pub(crate) fn flip_part(&mut self, args: &FlipPartArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        self.edit_placements(on, |drawing| {
            let mut flipped = HashSet::new();
            for group in parts_named(drawing, &args.parts)? {
                let ids = HashSet::from([placement_of(drawing, group)?.id]);
                let board = board_mut(drawing)?;
                let changed = match args.side {
                    Some(side) => board.set_side(&ids, side == Side::Bottom),
                    None => board.flip_items(&ids),
                };
                if changed {
                    flipped.extend(ids);
                }
            }
            Ok(flipped)
        })
    }

    /// Change placements with `edit`, which gives those it changed; then lay
    /// the routes they carry again.
    fn edit_placements(
        &mut self,
        on: On,
        edit: impl FnOnce(&mut Drawing) -> ApiResult<HashSet<Uuid>>,
    ) -> ApiResult<Edited> {
        let (edited, _) = self.edit_board(on, |before, drawing| {
            let changed = edit(drawing)?;
            if changed.is_empty() {
                return Ok(None);
            }
            let mut done = Done::new(());
            done.reflow = settle(drawing, &before.footprints, &changed);
            done.notes = off_board(drawing, &changed)?;
            Ok(Some(done))
        })?;
        Ok(edited)
    }

    pub(crate) fn delete(&mut self, args: &DeleteArgs) -> ApiResult<DeletedItems> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let (edit, deleted) = self.edit_board(on, |_, drawing| {
            let ids = item_ids(drawing, &args.ids)?;
            Ok(Some(Done::new(board_mut(drawing)?.delete_items(&ids))))
        })?;
        let deleted = deleted.unwrap_or_default();
        Ok(DeletedItems {
            edit,
            tracks: deleted.tracks,
            vias: deleted.vias,
            drafts: deleted.drafts,
            texts: deleted.texts,
            cutouts: deleted.cutouts,
        })
    }

    pub(crate) fn remove_copper(&mut self, args: &RemoveCopperArgs) -> ApiResult<RemovedCopper> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        if args.nets.is_empty() && !args.trim {
            return Err(ApiError::bad_argument(
                "name some `nets`, or ask for `trim`",
            ));
        }
        let (edit, removed) = self.edit_board(on, |before, drawing| {
            let nets = nets_named(before, &args.nets)?;
            let copper = before.copper.as_ref();
            let gone = copper.map_or((0, 0), |c| remove_net_copper(drawing, c, &nets));
            let trimmed = args
                .trim
                .then(|| trim_dead_copper(drawing, &before.footprints));
            let nothing = gone == (0, 0) && trimmed.as_ref().is_none_or(|t| t.is_empty());
            Ok((!nothing).then(|| Done::new((gone, trimmed))))
        })?;
        let ((tracks, vias), trimmed) = removed.unwrap_or_default();
        Ok(RemovedCopper {
            edit,
            tracks,
            vias,
            trimmed: args.trim.then(|| trimmed.unwrap_or_default().note()),
        })
    }

    pub(crate) fn add_track(&mut self, args: &AddTrackArgs) -> ApiResult<AddedTrack> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let layer = CopperLayer::try_from(args.layer.clone()).map_err(|_| {
            ApiError::bad_argument(format!(
                "no layer {}: give \"top\", \"bottom\" or \"inner1\" and so on",
                args.layer
            ))
        })?;
        let mut points = Vec::new();
        for [x, y] in &args.points {
            points.push(Pt::new(length("a point", *x)?, length("a point", *y)?));
        }
        let width = args.width.map(|w| length("`width`", w)).transpose()?;
        let (edit, drawn) = self.edit_board(on, |before, drawing| {
            let drawn = draw_track(drawing, &before.footprints, layer, &points, width);
            Ok(Some(Done::new(drawn.map_err(refused)?)))
        })?;
        let drawn = drawn.ok_or_else(|| ApiError::failed("the track wasn't drawn"))?;
        Ok(AddedTrack {
            edit,
            track: drawn.track.to_string(),
            net: drawn.net,
            width: drawn.width,
        })
    }

    pub(crate) fn swap_pins(&mut self, args: &SwapPinsArgs) -> ApiResult<SwapMade> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        if !args.key.contains('#') {
            return Err(ApiError::bad_argument(
                "`key` isn't a swap's key: `swaps` gives them",
            ));
        }
        // Looked for among those suggested now: one made already isn't, so
        // it can't be undone by asking again.
        let session = self.editable(&on)?;
        let worthy = if args.lay {
            worthy(session, &args.key)?
        } else {
            let swap = suggestion(session, &args.key)?;
            Worthy {
                swap,
                routes: Vec::new(),
            }
        };
        let (edit, laid) = self.edit_board(on, |_, drawing| {
            Ok(worthy.make(drawing, args.lay).map(Done::new))
        })?;
        Ok(SwapMade {
            edit,
            text: worthy.swap.text,
            laid: laid.unwrap_or(0),
        })
    }
}

/// Where `wanted` puts a part that's at `from`.
fn place(wanted: &PartMove, from: Pt) -> ApiResult<Pt> {
    let (given, start) = match (wanted.to, wanted.by) {
        (Some(to), None) => (to, Pt::ORIGIN),
        (None, Some(by)) => (by, from),
        _ => {
            let part = &wanted.part;
            let message = format!("give one of `to` and `by` for {part}");
            return Err(ApiError::bad_argument(message));
        }
    };
    let what = format!("where {} goes", wanted.part);
    let to = start + Pt::new(length(&what, given[0])?, length(&what, given[1])?);
    Ok(Pt::new(length(&what, to.x)?, length(&what, to.y)?))
}

/// Where physical part `group` is, refused if it's locked there.
fn free_placement<'a>(
    drawing: &'a Drawing,
    group: Uuid,
    what: &str,
) -> ApiResult<&'a BoardPlacement> {
    let placement = placement_of(drawing, group)?;
    if placement.locked {
        let reference = reference(drawing, group);
        return Err(ApiError::conflict(format!(
            "{reference} is locked in place: unlock it in the app to {what} it"
        )));
    }
    Ok(placement)
}

/// A note for each placement of `ids` whose origin is off the board.
fn off_board(drawing: &Drawing, ids: &HashSet<Uuid>) -> ApiResult<Vec<String>> {
    let board = board_of(drawing)?;
    let area = board.area();
    let off = |p: &&BoardPlacement| !area.contains(p.offset);
    let changed = board.placements.iter().filter(|p| ids.contains(&p.id));
    let name = |p: &BoardPlacement| {
        let group = drawing.placement_group(p);
        group.map_or_else(|| "?".into(), |group| reference(drawing, group))
    };
    Ok(changed
        .filter(off)
        .map(|p| format!("{} is off the board", name(p)))
        .collect())
}

/// The tracks, vias, drafts, texts and cut-outs with `ids`, each of them on the board.
fn item_ids(drawing: &Drawing, ids: &[String]) -> ApiResult<HashSet<Uuid>> {
    if ids.is_empty() {
        return Err(ApiError::bad_argument("`ids` is empty: give one or more"));
    }
    let board = board_of(drawing)?;
    let known: HashSet<Uuid> = (board.tracks.iter().map(|t| t.id))
        .chain(board.vias.iter().map(|v| v.id))
        .chain(board.drafts.iter().map(|d| d.id))
        .chain(board.texts.iter().map(|t| t.id))
        .chain(board.cutouts.iter().map(|c| c.id))
        .collect();
    let mut found = HashSet::new();
    for text in ids {
        let id = Uuid::parse_str(text)
            .map_err(|_| ApiError::bad_argument(format!("{text} isn't an id")))?;
        if board.placements.iter().any(|p| p.id == id) {
            return Err(ApiError::bad_argument(format!(
                "{text} is a part's placement, which goes only with its part"
            )));
        }
        if !known.contains(&id) {
            let message = format!("no track, via, draft, text or cut-out {text}");
            return Err(ApiError::not_found(message));
        }
        found.insert(id);
    }
    Ok(found)
}

fn refused(why: DrawRefused) -> ApiError {
    match why {
        DrawRefused::NoBoard => ApiError::not_found("the drawing has no board"),
        why => ApiError::bad_argument(why.to_string()),
    }
}
