//! Blocks (S6): make a block from parts on a sheet, place copies of it,
//! and edit it once to update every copy.
//!
//! A block keeps its parts where they were drawn; each placed copy's parts
//! remember how far the copy sits from there (`BlockMember.offset`, kept up
//! as the part moves). Updating a copy rebuilds its parts from the block's,
//! moved by that offset, keeping each part's id (so its board placement
//! stays) and reference. A block made from parts on the board keeps their
//! layout: the placements and the tracks and vias among them, laid again
//! beside the board for each new copy.
//!
//! Net labels in a block connect by name like any other, so a label in two
//! copies is one net: leave a block's own nets unnamed, and name the ones
//! it shares (supplies, its inputs and outputs).

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board::{Board, BoardPlacement};
use crate::geometry::{Pt, Rect};
use crate::model::{Block, BlockLayout, BlockMember, Drawing, Part};
use crate::primitive::{Extent, Transform};

/// How far past a placement's centre a track or via may reach and still be
/// part of its block's layout, millimetres.
const REACH: f64 = 3.0;
/// The gap between the board and a new copy's layout, millimetres.
const BESIDE: f64 = 10.0;

/// Make a block called `name` from the parts `ids` on page `page`, with
/// their board layout; they become its first copy. Returns its id, or
/// `None` with no parts.
pub fn make(drawing: &mut Drawing, page: usize, ids: &HashSet<Uuid>, name: &str) -> Option<Uuid> {
    let block_id = Uuid::new_v4();
    let copy = Uuid::new_v4();
    // The block's own parts, each with an id of its own.
    let mut from: HashMap<Uuid, Uuid> = HashMap::new();
    let mut parts = Vec::new();
    for part in drawing.pages.get_mut(page)?.parts.iter_mut() {
        if !ids.contains(&part.id) {
            continue;
        }
        let mut own = part.clone();
        own.id = Uuid::new_v4();
        own.block = None;
        from.insert(part.id, own.id);
        part.block = Some(BlockMember {
            block: block_id,
            copy,
            from: own.id,
            offset: Pt::ORIGIN,
        });
        parts.push(own);
    }
    if parts.is_empty() {
        return None;
    }
    let layout = drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_ref())
        .and_then(|board| layout_of(board, &from));
    drawing.blocks.push(Block {
        id: block_id,
        name: name.to_string(),
        parts,
        layout,
        extra: Default::default(),
    });
    Some(block_id)
}

/// The layout of the parts in `from` (the drawing's part to the block's):
/// their placements, and the tracks and vias near them.
fn layout_of(board: &Board, from: &HashMap<Uuid, Uuid>) -> Option<BlockLayout> {
    let placements: Vec<BoardPlacement> = board
        .placements
        .iter()
        .filter_map(|p| {
            let part = *from.get(&p.part)?;
            Some(BoardPlacement {
                id: Uuid::new_v4(),
                part,
                ..p.clone()
            })
        })
        .collect();
    let first = placements.first()?.offset;
    let area = placements
        .iter()
        .fold(Rect::from_corners(first, first), |r, p| {
            r.union(Rect::from_corners(p.offset, p.offset))
        })
        .inset(REACH);
    let tracks = board
        .tracks
        .iter()
        .filter(|t| t.points.iter().all(|p| area.contains(*p)))
        .cloned()
        .collect();
    let vias = board
        .vias
        .iter()
        .filter(|v| area.contains(v.at))
        .cloned()
        .collect();
    Some(BlockLayout {
        placements,
        tracks,
        vias,
    })
}

/// Where a block's parts are drawn: the top-left of their bounds.
fn corner(parts: &[Part]) -> Option<Pt> {
    let bounds = parts.iter().map(|p| p.bounds()).reduce(|a, b| a.union(b))?;
    Some(Pt::new(bounds.min_x(), bounds.min_y()))
}

/// Place a copy of block `block` on page `page` with its top-left at `at`,
/// its parts given the next free references; with its layout beside the
/// board. Returns the copy's id and its parts' ids.
pub fn place(drawing: &mut Drawing, page: usize, block: Uuid, at: Pt) -> Option<(Uuid, Vec<Uuid>)> {
    let source = drawing.blocks.iter().find(|b| b.id == block)?.clone();
    if page >= drawing.pages.len() {
        return None;
    }
    let offset = at - corner(&source.parts)?;
    let copy = Uuid::new_v4();
    let mut used = drawing.used_indices();
    let mut units: HashMap<Uuid, (Uuid, Option<i32>)> = HashMap::new();
    let mut made: HashMap<Uuid, Uuid> = HashMap::new();
    let mut ids = Vec::new();
    for own in &source.parts {
        let mut part = fresh(own, &mut used, &mut units);
        part.move_by(offset);
        part.block = Some(BlockMember {
            block,
            copy,
            from: own.id,
            offset,
        });
        made.insert(own.id, part.id);
        ids.push(part.id);
        drawing.pages[page].parts.push(part);
    }
    if let Some(layout) = &source.layout {
        lay(drawing, layout, &made);
    }
    Some((copy, ids))
}

/// A new part made from block part `own`: a fresh id, its unit group made
/// fresh once per physical part, and the next free reference for its
/// prefix (shared by a physical part's units).
fn fresh(
    own: &Part,
    used: &mut HashMap<String, HashSet<i32>>,
    units: &mut HashMap<Uuid, (Uuid, Option<i32>)>,
) -> Part {
    let mut part = own.clone();
    part.id = Uuid::new_v4();
    let shared = part.unit.as_ref().map(|u| u.group);
    let known = shared.and_then(|g| units.get(&g).copied());
    if let Some(info) = part.info.as_mut() {
        info.index = match known {
            Some((_, index)) => index,
            None if info.index.is_some() || !info.prefix.is_empty() => {
                Some(next_free(used, &info.prefix))
            }
            None => None,
        };
    }
    if let (Some(group), Some(unit)) = (shared, part.unit.as_mut()) {
        let index = part.info.as_ref().and_then(|i| i.index);
        let (new, _) = *units.entry(group).or_insert((Uuid::new_v4(), index));
        unit.group = new;
    }
    part
}

/// The lowest reference number free for `prefix`, taken.
fn next_free(used: &mut HashMap<String, HashSet<i32>>, prefix: &str) -> i32 {
    let taken = used.entry(prefix.to_uppercase()).or_default();
    let n = (1..).find(|n| !taken.contains(n)).unwrap_or(1);
    taken.insert(n);
    n
}

/// Lay `layout` again for a new copy whose parts are `made` (the block's
/// part to the copy's), to the right of the board.
fn lay(drawing: &mut Drawing, layout: &BlockLayout, made: &HashMap<Uuid, Uuid>) {
    let Some(board) = drawing
        .board_page_index()
        .and_then(|i| drawing.pages[i].board.as_mut())
    else {
        return;
    };
    let Some(first) = layout.placements.first() else {
        return;
    };
    let left = layout
        .placements
        .iter()
        .map(|p| p.offset.x)
        .chain(
            layout
                .tracks
                .iter()
                .flat_map(|t| t.points.iter().map(|p| p.x)),
        )
        .fold(first.offset.x, f64::min);
    let right = board
        .outline_bounds()
        .max_x()
        .max(
            board
                .placements
                .iter()
                .map(|p| p.offset.x)
                .fold(f64::MIN, f64::max),
        )
        .max(
            board
                .tracks
                .iter()
                .flat_map(|t| t.points.iter().map(|p| p.x))
                .fold(f64::MIN, f64::max),
        );
    let d = Pt::new(right + BESIDE - left, 0.0);
    for p in &layout.placements {
        let Some(&part) = made.get(&p.part) else {
            continue;
        };
        board.placements.push(BoardPlacement {
            id: Uuid::new_v4(),
            part,
            offset: p.offset + d,
            ..p.clone()
        });
    }
    for t in &layout.tracks {
        let mut track = t.clone();
        track.id = Uuid::new_v4();
        for p in &mut track.points {
            *p += d;
        }
        board.tracks.push(track);
    }
    for v in &layout.vias {
        let mut via = v.clone();
        via.id = Uuid::new_v4();
        via.at += d;
        board.vias.push(via);
    }
}

/// Make block `block`'s parts those of the copy `copy`, as they are now
/// (moved back to where the block is drawn), and update every other copy
/// to match. Returns how many copies changed.
pub fn edit_from_copy(drawing: &mut Drawing, block: Uuid, copy: Uuid) -> usize {
    let members: Vec<&Part> = drawing
        .pages
        .iter()
        .flat_map(|p| p.parts.iter())
        .filter(|p| p.block.is_some_and(|m| m.block == block && m.copy == copy))
        .collect();
    let Some(offset) = members.first().and_then(|p| p.block).map(|m| m.offset) else {
        return 0;
    };
    let mut parts: Vec<Part> = members
        .into_iter()
        .map(|p| {
            let mut own = p.clone();
            own.move_by(-offset);
            own.id = p.block.map_or(own.id, |m| m.from);
            own.block = None;
            own
        })
        .collect();
    // Two parts made from the same block part (one pasted, say): the
    // second becomes a new part of the block.
    let mut seen = HashSet::new();
    for part in &mut parts {
        if !seen.insert(part.id) {
            part.id = Uuid::new_v4();
        }
    }
    let Some(source) = drawing.blocks.iter_mut().find(|b| b.id == block) else {
        return 0;
    };
    source.parts = parts;
    update(drawing, block)
}

/// Bring every copy of block `block` in step with it: each copy's parts
/// rebuilt from the block's, moved by the copy's offset, keeping their ids
/// and references; parts the block no longer has removed (with their
/// placements), new ones added with the next free references. Returns how
/// many copies changed.
pub fn update(drawing: &mut Drawing, block: Uuid) -> usize {
    let Some(source) = drawing.blocks.iter().find(|b| b.id == block).cloned() else {
        return 0;
    };
    // Each copy: its page and offset.
    let mut copies: Vec<(Uuid, usize, Pt)> = Vec::new();
    for (page, p) in drawing.pages.iter().enumerate() {
        for part in &p.parts {
            if let Some(m) = part.block.filter(|m| m.block == block) {
                if !copies.iter().any(|c| c.0 == m.copy) {
                    copies.push((m.copy, page, m.offset));
                }
            }
        }
    }
    let mut changed = 0;
    let mut removed: HashSet<Uuid> = HashSet::new();
    for (copy, page, offset) in copies {
        let mut used = drawing.used_indices();
        let old: Vec<Part> = drawing.pages[page]
            .parts
            .iter()
            .filter(|p| p.block.is_some_and(|m| m.copy == copy))
            .cloned()
            .collect();
        let mut by_from: HashMap<Uuid, &Part> = HashMap::new();
        for part in &old {
            if let Some(m) = part.block {
                by_from.entry(m.from).or_insert(part);
            }
        }
        let mut units: HashMap<Uuid, (Uuid, Option<i32>)> = HashMap::new();
        // Keep each physical part's unit group and reference as they were.
        for own in &source.parts {
            if let (Some(unit), Some(was)) = (&own.unit, by_from.get(&own.id)) {
                if let Some(group) = was.unit.as_ref().map(|u| u.group) {
                    let index = was.info.as_ref().and_then(|i| i.index);
                    units.entry(unit.group).or_insert((group, index));
                }
            }
        }
        let mut new_parts = Vec::new();
        for own in &source.parts {
            let mut part = match by_from.get(&own.id) {
                Some(was) => {
                    let mut part = own.clone();
                    part.id = was.id;
                    if let (Some(info), Some(was)) = (part.info.as_mut(), was.info.as_ref()) {
                        info.index = was.index;
                    }
                    if let (Some(unit), Some(was)) = (part.unit.as_mut(), was.unit.as_ref()) {
                        unit.group = was.group;
                    }
                    part
                }
                None => fresh(own, &mut used, &mut units),
            };
            part.move_by(offset);
            part.block = Some(BlockMember {
                block,
                copy,
                from: own.id,
                offset,
            });
            new_parts.push(part);
        }
        let kept: HashSet<Uuid> = new_parts.iter().map(|p| p.id).collect();
        // A second part made from the same block part (pasted, say) stays,
        // as a part of its own.
        let extra: HashSet<Uuid> = old
            .iter()
            .filter(|p| {
                p.block
                    .is_some_and(|m| by_from.get(&m.from).map(|q| q.id) != Some(p.id))
            })
            .map(|p| p.id)
            .collect();
        removed.extend(
            old.iter()
                .map(|p| p.id)
                .filter(|id| !kept.contains(id) && !extra.contains(id)),
        );
        if old
            .iter()
            .filter(|p| !extra.contains(&p.id))
            .cloned()
            .collect::<Vec<_>>()
            == new_parts
        {
            continue;
        }
        changed += 1;
        let parts = &mut drawing.pages[page].parts;
        // Where the copy's first part was, the copy goes.
        let at = parts
            .iter()
            .position(|p| p.block.is_some_and(|m| m.copy == copy) && !extra.contains(&p.id))
            .unwrap_or(parts.len());
        parts.retain(|p| !(p.block.is_some_and(|m| m.copy == copy) && !extra.contains(&p.id)));
        for part in parts.iter_mut().filter(|p| extra.contains(&p.id)) {
            part.block = None;
        }
        let at = at.min(parts.len());
        parts.splice(at..at, new_parts);
    }
    if !removed.is_empty() {
        if let Some(board) = drawing
            .board_page_index()
            .and_then(|i| drawing.pages[i].board.as_mut())
        {
            board.placements.retain(|p| !removed.contains(&p.part));
        }
    }
    changed
}

/// Unlink copy `copy`: its parts become ordinary parts, changed on their
/// own from now on. Returns how many parts it had.
pub fn unlink(drawing: &mut Drawing, copy: Uuid) -> usize {
    let mut count = 0;
    for part in drawing.pages.iter_mut().flat_map(|p| p.parts.iter_mut()) {
        if part.block.is_some_and(|m| m.copy == copy) {
            part.block = None;
            count += 1;
        }
    }
    count
}

/// The copies of block `block`: each copy's id and its parts' ids.
pub fn copies(drawing: &Drawing, block: Uuid) -> Vec<(Uuid, Vec<Uuid>)> {
    let mut out: Vec<(Uuid, Vec<Uuid>)> = Vec::new();
    for part in drawing.pages.iter().flat_map(|p| p.parts.iter()) {
        let Some(m) = part.block.filter(|m| m.block == block) else {
            continue;
        };
        match out.iter_mut().find(|c| c.0 == m.copy) {
            Some(c) => c.1.push(part.id),
            None => out.push((m.copy, vec![part.id])),
        }
    }
    out
}
