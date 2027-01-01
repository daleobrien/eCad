//! The edits of the board's edge: its outline, the holes cut in it, and both
//! taken from a DXF. Each goes through core's one check that no loop crosses
//! itself.

use ecad_core::board_edge::flat;
use ecad_core::dxf::{self, Dxf, Unit};
use ecad_core::edge_curve::{bounds, with_all_rounded};
use ecad_core::edge_edit::{check, circle, off_board, slot, EdgeId, EdgeRefused};
use ecad_core::geometry::Pt;
use ecad_core::{Corner, Cutout, Drawing};
use uuid::Uuid;

use super::names::board_mut;
use super::{length, Done, On};
use crate::edit_args::*;
use crate::error::{ApiError, ApiResult};
use crate::reply::{AddedCutout, Edited};
use crate::Api;

/// More corners than this, or sides once its arcs are in straight lines, is no
/// board's edge, and would take long to check.
const MOST_CORNERS: usize = 1_000;
const MOST_SIDES: usize = 20_000;
/// An arc's bend is at most this: nearly a whole turn.
const MOST_BEND: f64 = 100.0;

impl Api {
    pub(crate) fn set_outline(&mut self, args: &SetOutlineArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let corners = corners(&args.corners, args.round)?;
        checked(&corners)?;
        self.edit_edge(on, |drawing| {
            let board = board_mut(drawing)?;
            board.set_edge(EdgeId::Outline, corners).map_err(refused)?;
            Ok(())
        })
    }

    pub(crate) fn add_cutout(&mut self, args: &AddCutoutArgs) -> ApiResult<AddedCutout> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let corners = shape(&args.shape)?;
        checked(&corners)?;
        let mut cutout = Cutout::of(corners);
        cutout.name = args.name.as_deref().unwrap_or_default().trim().to_string();
        let id = cutout.id;
        let edit = self.edit_edge(on, |drawing| {
            board_mut(drawing)?.cutouts.push(cutout);
            Ok(())
        })?;
        Ok(AddedCutout {
            edit,
            cutout: id.to_string(),
        })
    }

    pub(crate) fn set_cutout(&mut self, args: &SetCutoutArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        if args.shape.is_none() && args.name.is_none() {
            return Err(ApiError::bad_argument("give a `shape`, a `name`, or both"));
        }
        let id = Uuid::parse_str(&args.id)
            .map_err(|_| ApiError::bad_argument(format!("{} isn't an id", args.id)))?;
        let corners = args.shape.as_ref().map(shape).transpose()?;
        corners.as_deref().map(checked).transpose()?;
        self.edit_edge(on, |drawing| {
            let board = board_mut(drawing)?;
            let mut all = board.cutouts.iter_mut();
            let cutout = all
                .find(|c| c.id == id)
                .ok_or_else(|| ApiError::not_found(format!("no cut-out {id}")))?;
            if let Some(name) = &args.name {
                cutout.name = name.trim().to_string();
            }
            if let Some(corners) = corners {
                let edge = EdgeId::Cutout(id);
                board.set_edge(edge, corners).map_err(refused)?;
            }
            Ok(())
        })
    }

    pub(crate) fn import_outline(&mut self, args: &ImportOutlineArgs) -> ApiResult<Edited> {
        let on = On {
            session: &args.session,
            base_revision: args.base_revision,
        };
        let full = self.roots.resolve(&args.path, true)?;
        let failed =
            |e: anyhow::Error| ApiError::failed(format!("could not import {}: {e:#}", args.path));
        let bytes = std::fs::read(&full).map_err(|e| failed(e.into()))?;
        let file = Dxf::read(&bytes).map_err(failed)?;
        let layer = layer_of(&file, args.layer.as_deref())?;
        let unit = match args.units {
            Some(DxfUnits::Millimetres) => Unit::Millimetres,
            Some(DxfUnits::Inches) => Unit::Inches,
            None => file.unit.ok_or_else(|| no_units(&file, layer.as_deref()))?,
        };
        let (edge, mut notes) = file.edge(layer.as_deref(), unit).map_err(failed)?;
        let (edited, _) = self.edit_board(on, |_, drawing| {
            notes.extend(dxf::place(board_mut(drawing)?, &edge));
            let mut done = Done::new(());
            done.notes = notes;
            Ok(Some(done))
        })?;
        Ok(edited)
    }

    /// Change the board's edge with `edit`, noting what that leaves off it.
    fn edit_edge(
        &mut self,
        on: On,
        edit: impl FnOnce(&mut Drawing) -> ApiResult<()>,
    ) -> ApiResult<Edited> {
        let (edited, _) = self.edit_board(on, |_, drawing| {
            let was = board_mut(drawing)?.area();
            edit(drawing)?;
            let mut done = Done::new(());
            done.notes.extend(off_board(&was, board_mut(drawing)?));
            Ok(Some(done))
        })?;
        Ok(edited)
    }
}

/// `corners` can be an edge, and not one too big to work on.
fn checked(corners: &[Corner]) -> ApiResult<()> {
    let around = bounds(corners);
    for side in [around.x, around.y, around.max_x(), around.max_y()] {
        length("where the edge goes", side)?;
    }
    if flat(corners).len() > MOST_SIDES {
        let message = "the edge has too many curves that long";
        return Err(ApiError::bad_argument(message));
    }
    check(corners).map_err(refused)
}

fn refused(why: EdgeRefused) -> ApiError {
    ApiError::bad_argument(why.to_string())
}

fn point([x, y]: [f64; 2]) -> ApiResult<Pt> {
    Ok(Pt::new(length("a point", x)?, length("a point", y)?))
}

/// A length more than nothing.
fn across(what: &str, value: f64) -> ApiResult<f64> {
    match length(what, value)? {
        value if value > 0.0 => Ok(value),
        _ => Err(ApiError::bad_argument(format!("{what} must be over 0"))),
    }
}

/// The corners `given`, rounded by `round`.
fn corners(given: &[Vec<f64>], round: Option<f64>) -> ApiResult<Vec<Corner>> {
    if given.len() > MOST_CORNERS {
        let message = format!("an edge has at most {MOST_CORNERS} corners");
        return Err(ApiError::bad_argument(message));
    }
    let corner = |row: &Vec<f64>| {
        let (at, bend) = match row[..] {
            [x, y] => ([x, y], 0.0),
            [x, y, bend] if bend.abs() <= MOST_BEND => ([x, y], bend),
            [_, _, _] => {
                let message = format!("a bend must be a number within ±{MOST_BEND}");
                return Err(ApiError::bad_argument(message));
            }
            _ => {
                let message = "a corner is [x, y] or [x, y, bend]";
                return Err(ApiError::bad_argument(message));
            }
        };
        let at = point(at)?;
        Ok(Corner { at, bend })
    };
    let corners = given.iter().map(corner).collect::<ApiResult<Vec<_>>>()?;
    match round {
        Some(radius) if radius < 0.0 || !radius.is_finite() => {
            Err(ApiError::bad_argument("`round` must be 0 or more"))
        }
        Some(radius) => with_all_rounded(&corners, radius).map_err(refused),
        None => Ok(corners),
    }
}

fn shape(shape: &HoleShape) -> ApiResult<Vec<Corner>> {
    match shape {
        HoleShape::Circle { at, diameter } => {
            Ok(circle(point(*at)?, across("`diameter`", *diameter)? / 2.0))
        }
        HoleShape::Slot { from, to, width } => {
            let width = across("`width`", *width)?;
            Ok(slot(point(*from)?, point(*to)?, width))
        }
        HoleShape::Corners { corners: c, round } => corners(c, *round),
    }
}

/// The layer of `file` to use: the one `wanted`, or the only one it could
/// be; `None` for all of them together.
fn layer_of(file: &Dxf, wanted: Option<&str>) -> ApiResult<Option<String>> {
    let layers = file.layers();
    let list = || {
        let name = |l: &dxf::Layer| format!("{:?} ({:.2} × {:.2})", l.name, l.size.0, l.size.1);
        let names: Vec<String> = layers.iter().take(20).map(name).collect();
        names.join(", ")
    };
    match wanted {
        Some("*") => Ok(None),
        Some(wanted) if layers.iter().any(|l| l.name == wanted) => Ok(Some(wanted.to_string())),
        Some(wanted) => Err(ApiError::not_found(format!(
            "no closed loop on a layer called {wanted:?}: there's {}",
            list()
        ))),
        None => file.only_layer(&layers).ok_or_else(|| {
            ApiError::bad_argument(format!(
                "give the `layer` the edge is on, or \"*\" for all together: {}",
                list()
            ))
        }),
    }
}

/// The file doesn't say what it's in, and how big each would make it.
fn no_units(file: &Dxf, layer: Option<&str>) -> ApiError {
    let size = file.size(layer).map(|(w, h)| {
        let (inch_w, inch_h) = (w * Unit::Inches.mm(), h * Unit::Inches.mm());
        format!(": in millimetres it's {w:.2} × {h:.2} mm, in inches {inch_w:.2} × {inch_h:.2} mm")
    });
    ApiError::bad_argument(format!(
        "the file doesn't say its units, so give `units`{}",
        size.unwrap_or_default()
    ))
}
