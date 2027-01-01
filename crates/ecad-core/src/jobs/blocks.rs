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
//! A block's settings (`Block.settings`) each offer choices that give
//! some of its parts their values: each copy chooses its own
//! ([`choose`]), a new copy takes the first. Choices are made from a copy:
//! change its values and [`save_choice`] remembers them under a name.
//!
//! A copy can be shown folded ([`set_folded`]): one box with the block's
//! name and its ports (its net labels' names), drawn instead of its parts
//! ([`folded`]). Folding changes only how it's shown: its parts are still
//! there, joined as before.
//!
//! Net labels in a block connect by name like any other, so a label in two
//! copies is one net: leave a block's own nets unnamed, and name the ones
//! it shares (supplies, its inputs and outputs).

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::board::{Board, BoardPlacement};
use crate::geometry::{Pt, Rect};
use crate::model::{
    Block, BlockChoice, BlockLayout, BlockMember, BlockSetting, Drawing, Part, Primitive,
    PrimitiveKind,
};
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
        settings: Vec::new(),
        chosen: Default::default(),
        folded: Default::default(),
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
    // A new copy takes each setting's first choice.
    let values = chosen_values(&source, copy);
    let mut used = drawing.used_indices();
    let mut units: HashMap<Uuid, (Uuid, Option<i32>)> = HashMap::new();
    let mut made: HashMap<Uuid, Uuid> = HashMap::new();
    let mut ids = Vec::new();
    for own in &source.parts {
        let mut part = fresh(own, &mut used, &mut units);
        if let (Some(value), Some(info)) = (values.get(&own.id), part.info.as_mut()) {
            info.value = value.clone();
            part.sync_labels();
        }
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
    part.sync_labels();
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
    // A value a setting gives stays the setting's: the block keeps its own.
    let set = set_parts(source);
    for part in &mut parts {
        let base = source
            .parts
            .iter()
            .find(|p| p.id == part.id)
            .and_then(|p| p.info.as_ref())
            .map(|i| i.value.clone());
        if let (true, Some(base), Some(info)) = (set.contains(&part.id), base, part.info.as_mut()) {
            info.value = base;
            part.sync_labels();
        }
    }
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
        let values = chosen_values(&source, copy);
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
            if let (Some(value), Some(info)) = (values.get(&own.id), part.info.as_mut()) {
                info.value = value.clone();
            }
            part.sync_labels();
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

/// The values copy `copy`'s settings give its parts, by the block's part:
/// each setting's chosen choice, or its first.
pub fn chosen_values(block: &Block, copy: Uuid) -> HashMap<Uuid, String> {
    let chosen = block.chosen.get(&copy);
    let mut out = HashMap::new();
    for setting in &block.settings {
        let choice = chosen
            .and_then(|c| c.get(&setting.name))
            .and_then(|name| setting.choices.iter().find(|c| &c.name == name))
            .or(setting.choices.first());
        if let Some(choice) = choice {
            out.extend(choice.values.iter().map(|(k, v)| (*k, v.clone())));
        }
    }
    out
}

/// The block parts some setting gives a value.
fn set_parts(block: &Block) -> HashSet<Uuid> {
    block
        .settings
        .iter()
        .flat_map(|s| s.choices.iter())
        .flat_map(|c| c.values.keys().copied())
        .collect()
}

/// The choice copy `copy` has made for setting `setting` of `block`: its
/// index (the first when it hasn't chosen).
pub fn chosen_index(block: &Block, copy: Uuid, setting: usize) -> usize {
    let Some(s) = block.settings.get(setting) else {
        return 0;
    };
    block
        .chosen
        .get(&copy)
        .and_then(|c| c.get(&s.name))
        .and_then(|name| s.choices.iter().position(|c| &c.name == name))
        .unwrap_or(0)
}

/// Give block `block` a new setting, named "Setting n", with one choice,
/// "Default", that sets nothing yet. Returns its index.
pub fn add_setting(drawing: &mut Drawing, block: Uuid) -> Option<usize> {
    let source = drawing.blocks.iter_mut().find(|b| b.id == block)?;
    let n = (1..)
        .find(|n| {
            let name = format!("Setting {n}");
            !source.settings.iter().any(|s| s.name == name)
        })
        .unwrap_or(1);
    source.settings.push(BlockSetting {
        name: format!("Setting {n}"),
        choices: vec![BlockChoice {
            name: "Default".into(),
            values: Default::default(),
        }],
    });
    Some(source.settings.len() - 1)
}

/// Rename setting `setting` of block `block` to `name` (trimmed; not empty
/// nor another setting's name), keeping what copies chose.
pub fn rename_setting(drawing: &mut Drawing, block: Uuid, setting: usize, name: &str) -> bool {
    let name = name.trim();
    let Some(source) = drawing.blocks.iter_mut().find(|b| b.id == block) else {
        return false;
    };
    if name.is_empty() || source.settings.iter().any(|s| s.name == name) {
        return false;
    }
    let Some(s) = source.settings.get_mut(setting) else {
        return false;
    };
    let old = std::mem::replace(&mut s.name, name.to_string());
    for chosen in source.chosen.values_mut() {
        if let Some(choice) = chosen.remove(&old) {
            chosen.insert(name.to_string(), choice);
        }
    }
    true
}

/// Take setting `setting` off block `block`; its parts keep the block's own
/// values in every copy.
pub fn remove_setting(drawing: &mut Drawing, block: Uuid, setting: usize) -> bool {
    let Some(source) = drawing.blocks.iter_mut().find(|b| b.id == block) else {
        return false;
    };
    if setting >= source.settings.len() {
        return false;
    }
    let gone = source.settings.remove(setting);
    for chosen in source.chosen.values_mut() {
        chosen.remove(&gone.name);
    }
    update(drawing, block);
    true
}

/// Remember copy `copy`'s values as choice `name` of setting `setting`,
/// and choose it for that copy. The setting comes to set every part whose
/// value in the copy differs from the block's own (and those it set
/// already); its other choices give those parts the block's own values
/// until saved again. A choice of that name already is replaced.
pub fn save_choice(
    drawing: &mut Drawing,
    block: Uuid,
    copy: Uuid,
    setting: usize,
    name: &str,
) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    // The copy's values, by the block's part.
    let values: HashMap<Uuid, String> = drawing
        .pages
        .iter()
        .flat_map(|p| p.parts.iter())
        .filter_map(|p| {
            let m = p.block.filter(|m| m.block == block && m.copy == copy)?;
            Some((m.from, p.info.as_ref()?.value.clone()))
        })
        .collect();
    let Some(source) = drawing.blocks.iter_mut().find(|b| b.id == block) else {
        return false;
    };
    if setting >= source.settings.len() || values.is_empty() {
        return false;
    }
    let base: HashMap<Uuid, String> = source
        .parts
        .iter()
        .filter_map(|p| Some((p.id, p.info.as_ref()?.value.clone())))
        .collect();
    // Parts other settings set are theirs.
    let others: HashSet<Uuid> = source
        .settings
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != setting)
        .flat_map(|(_, s)| s.choices.iter())
        .flat_map(|c| c.values.keys().copied())
        .collect();
    let s = &mut source.settings[setting];
    let mut parts: HashSet<Uuid> = s
        .choices
        .iter()
        .flat_map(|c| c.values.keys().copied())
        .collect();
    parts.extend(
        values
            .iter()
            .filter(|(id, v)| base.get(id).is_some_and(|b| b != *v) && !others.contains(id))
            .map(|(id, _)| *id),
    );
    // Every choice gives a value to each of those parts.
    for choice in &mut s.choices {
        for id in &parts {
            if let Some(b) = base.get(id) {
                choice.values.entry(*id).or_insert_with(|| b.clone());
            }
        }
    }
    let new = BlockChoice {
        name: name.to_string(),
        values: parts
            .iter()
            .filter_map(|id| Some((*id, values.get(id).or(base.get(id))?.clone())))
            .collect(),
    };
    match s.choices.iter_mut().find(|c| c.name == name) {
        Some(c) => *c = new,
        None => s.choices.push(new),
    }
    let setting_name = s.name.clone();
    source
        .chosen
        .entry(copy)
        .or_default()
        .insert(setting_name, name.to_string());
    update(drawing, block);
    true
}

/// Choose choice `choice` of setting `setting` for copy `copy`, giving its
/// parts that choice's values. Returns whether anything changed.
pub fn choose(
    drawing: &mut Drawing,
    block: Uuid,
    copy: Uuid,
    setting: usize,
    choice: usize,
) -> bool {
    let Some(source) = drawing.blocks.iter_mut().find(|b| b.id == block) else {
        return false;
    };
    let Some(s) = source.settings.get(setting) else {
        return false;
    };
    let Some(c) = s.choices.get(choice) else {
        return false;
    };
    let (setting_name, choice_name) = (s.name.clone(), c.name.clone());
    let was = source
        .chosen
        .entry(copy)
        .or_default()
        .insert(setting_name, choice_name.clone());
    let changed = update(drawing, block) > 0;
    changed || was.as_deref() != Some(choice_name.as_str())
}

/// A copy shown folded: its block and copy, its parts (not drawn), and the
/// box drawn instead, as primitives in sheet millimetres, with its bounds.
#[derive(Clone, Debug, PartialEq)]
pub struct Folded {
    pub block: Uuid,
    pub copy: Uuid,
    pub parts: Vec<Uuid>,
    pub ports: Vec<String>,
    pub bounds: Rect,
    pub drawing: Vec<Primitive>,
}

/// The folded box's width, millimetres.
const BOX_W: f64 = 30.0;
/// The height of its name row, and of each port's row, millimetres.
const ROW: f64 = 5.0;
/// How far a port's stub reaches out of the box, millimetres.
const STUB: f64 = 5.0;

/// Fold copy `copy` of block `block` (or open it). Returns whether that
/// changed anything.
pub fn set_folded(drawing: &mut Drawing, block: Uuid, copy: Uuid, folded: bool) -> bool {
    let Some(source) = drawing.blocks.iter_mut().find(|b| b.id == block) else {
        return false;
    };
    if folded {
        source.folded.insert(copy)
    } else {
        source.folded.remove(&copy)
    }
}

/// Whether copy `copy` of `block` is shown folded.
pub fn is_folded(drawing: &Drawing, block: Uuid, copy: Uuid) -> bool {
    drawing
        .blocks
        .iter()
        .any(|b| b.id == block && b.folded.contains(&copy))
}

/// The copies on page `page` shown folded, each with the box drawn
/// instead of its parts: at the copy's top-left, the block's name and
/// references across the top, then a row per port (each name its copy's
/// net labels carry), its stub out to the left.
pub fn folded(drawing: &Drawing, page: usize) -> Vec<Folded> {
    let Some(page) = drawing.pages.get(page) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for block in &drawing.blocks {
        for &copy in &block.folded {
            let parts: Vec<&Part> = page
                .parts
                .iter()
                .filter(|p| {
                    p.block
                        .is_some_and(|m| m.block == block.id && m.copy == copy)
                })
                .collect();
            let Some(bounds) = parts.iter().map(|p| p.bounds()).reduce(|a, b| a.union(b)) else {
                continue;
            };
            let mut ports: Vec<String> = parts
                .iter()
                .flat_map(|p| p.items.iter())
                .filter(|i| i.kind == PrimitiveKind::NetLabel && !i.text.trim().is_empty())
                .map(|i| i.text.trim().to_string())
                .collect();
            ports.sort();
            ports.dedup();
            let mut references: Vec<String> = parts
                .iter()
                .filter_map(|p| p.info.as_ref().map(|i| i.reference()))
                .collect();
            references.sort();
            references.dedup();
            let at = Pt::new(bounds.min_x() + STUB, bounds.min_y());
            let drawing = box_drawing(at, &block.name, &references, &ports);
            let shown = drawing
                .iter()
                .map(|i| i.bounds())
                .reduce(|a, b| a.union(b))
                .unwrap_or(bounds);
            out.push(Folded {
                block: block.id,
                copy,
                parts: parts.iter().map(|p| p.id).collect(),
                ports,
                bounds: shown,
                drawing,
            });
        }
    }
    out
}

/// The folded box with its top-left at `at`.
fn box_drawing(at: Pt, name: &str, references: &[String], ports: &[String]) -> Vec<Primitive> {
    let h = ROW * (2.0 + ports.len().max(1) as f64);
    let mut out = vec![Primitive::new(
        PrimitiveKind::Rectangle,
        vec![
            at,
            Pt::new(at.x + BOX_W, at.y),
            Pt::new(at.x + BOX_W, at.y + h),
            Pt::new(at.x, at.y + h),
        ],
    )];
    let text = |s: String, p: Pt| {
        let mut t = Primitive::new(PrimitiveKind::Text, vec![p]);
        t.text = s;
        t
    };
    out.push(text(
        name.to_string(),
        Pt::new(at.x + 2.0, at.y + ROW * 0.8),
    ));
    out.push(text(
        references.join(" "),
        Pt::new(at.x + 2.0, at.y + ROW * 1.7),
    ));
    for (i, port) in ports.iter().enumerate() {
        let y = at.y + ROW * (2.5 + i as f64);
        out.push(Primitive::new(
            PrimitiveKind::Line,
            vec![Pt::new(at.x - STUB, y), Pt::new(at.x, y)],
        ));
        out.push(text(port.clone(), Pt::new(at.x + 1.5, y + ROW * 0.3)));
    }
    out
}
