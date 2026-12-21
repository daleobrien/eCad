//! Finding the parts a call names, by reference or id. A part with several
//! units is one part, whichever of them is named.

use std::collections::HashSet;

use ecad_core::model::Part;
use ecad_core::units::group_id;
use ecad_core::{Board, BoardPlacement, Drawing};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

fn parts(drawing: &Drawing) -> impl Iterator<Item = &Part> {
    drawing.pages.iter().flat_map(|page| page.parts.iter())
}

/// The physical part called `name`: a reference ("R1", "U2"), a unit's
/// ("U2B"), or a part's id.
pub(super) fn part_named(drawing: &Drawing, name: &str) -> ApiResult<Uuid> {
    let unknown = || ApiError::not_found(format!("no part {name}"));
    if let Ok(id) = Uuid::parse_str(name) {
        return parts(drawing)
            .filter(|part| part.info.is_some())
            .find(|part| part.id == id || group_id(part) == id)
            .map(group_id)
            .ok_or_else(unknown);
    }
    let called = |part: &&Part| {
        let info = part.info.as_ref();
        info.is_some_and(|info| info.reference() == name || part.reference_text() == name)
    };
    let found: HashSet<Uuid> = parts(drawing).filter(called).map(group_id).collect();
    match found.len() {
        0 => Err(unknown()),
        1 => found.into_iter().next().ok_or_else(unknown),
        n => Err(ApiError::bad_argument(format!(
            "{n} parts are called {name}: use the id `parts` gives"
        ))),
    }
}

/// The physical parts called `names`, in that order: one or more, each
/// once.
pub(super) fn parts_named<'a>(
    drawing: &Drawing,
    names: impl IntoIterator<Item = &'a String>,
) -> ApiResult<Vec<Uuid>> {
    let mut found = Vec::new();
    for name in names {
        let group = part_named(drawing, name)?;
        if found.contains(&group) {
            return Err(ApiError::bad_argument(format!(
                "{name} is there twice (the units of a part are one part)"
            )));
        }
        found.push(group);
    }
    if found.is_empty() {
        return Err(ApiError::bad_argument("`parts` is empty: name one or more"));
    }
    Ok(found)
}

/// Physical part `group`'s reference.
pub(super) fn reference(drawing: &Drawing, group: Uuid) -> String {
    parts(drawing)
        .filter(|part| group_id(part) == group)
        .find_map(|part| Some(part.info.as_ref()?.reference()))
        .unwrap_or_else(|| "?".into())
}

/// Where physical part `group` is on the board.
pub(super) fn placement_of(drawing: &Drawing, group: Uuid) -> ApiResult<&BoardPlacement> {
    let board = board_of(drawing)?;
    board
        .placements
        .iter()
        .find(|p| drawing.placement_group(p) == Some(group))
        .ok_or_else(|| {
            let reference = reference(drawing, group);
            ApiError::not_found(format!("{reference} isn't on the board"))
        })
}

pub(super) fn board_of(drawing: &Drawing) -> ApiResult<&Board> {
    drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_ref())
        .ok_or_else(|| ApiError::not_found("the drawing has no board"))
}

pub(super) fn board_mut(drawing: &mut Drawing) -> ApiResult<&mut Board> {
    drawing
        .board_page_index()
        .and_then(|page| drawing.pages[page].board.as_mut())
        .ok_or_else(|| ApiError::not_found("the drawing has no board"))
}
