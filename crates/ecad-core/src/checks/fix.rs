//! Fixes for problems that have an obvious one. Most change the drawing
//! here ([`Fix::apply`]); a few are things for the app to do, such as
//! annotating or routing.

use uuid::Uuid;

use crate::geometry::Pt;
use crate::model::{Drawing, NetStyle, Part, Primitive, PrimitiveKind};
use crate::netlist::ItemRef;
use crate::primitive::Transform;

/// A fix for a problem.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// Mark pin `0` not connected (✕).
    MarkNotConnected(ItemRef),
    /// Take the not-connected mark off pin `0`.
    ClearNoConnect(ItemRef),
    /// Put a ground symbol named `net` on sheet `page` at `at`.
    AddGroundSymbol { page: usize, at: Pt, net: String },
    /// Number the parts (the app opens Annotate).
    Annotate,
    /// Make track `track` `width` millimetres wide.
    WidenTrack { track: Uuid, width: f64 },
    /// Route from pad `pad` of placement `placement`, at `at` on the board
    /// (the app starts routing there).
    Route { placement: Uuid, pad: usize, at: Pt },
    /// Add `parts` to sheet `page`: a part a datasheet's need wants,
    /// already wired (the app shows them as a ghost first). `label` says
    /// what they are.
    AddParts {
        page: usize,
        parts: Vec<Part>,
        label: String,
    },
}

impl Fix {
    /// What the fix's button says.
    pub fn label(&self) -> String {
        match self {
            Self::MarkNotConnected(_) => "Mark not connected".into(),
            Self::ClearNoConnect(_) => "Remove ✕".into(),
            Self::AddGroundSymbol { .. } => "Add ground symbol".into(),
            Self::Annotate => "Annotate".into(),
            Self::WidenTrack { width, .. } => format!("Widen to {width:.2} mm"),
            Self::Route { .. } => "Route it".into(),
            Self::AddParts { label, .. } => label.clone(),
        }
    }

    /// Make the fix's change to `drawing`. Returns whether it changed
    /// anything; fixes for the app to carry out change nothing here.
    pub fn apply(&self, drawing: &mut Drawing) -> bool {
        match self {
            Self::MarkNotConnected(pin) => set_no_connect(drawing, *pin, Some(true)),
            Self::ClearNoConnect(pin) => set_no_connect(drawing, *pin, None),
            Self::AddGroundSymbol { page, at, net } => {
                let Some(page) = drawing.pages.get_mut(*page) else {
                    return false;
                };
                let mut label = Primitive::template(PrimitiveKind::NetLabel);
                label.move_by(*at);
                label.text = net.clone();
                label.net_style = Some(NetStyle::Ground);
                page.parts.push(Part::new(vec![label], None));
                true
            }
            Self::WidenTrack { track, width } => drawing
                .pages
                .iter_mut()
                .filter_map(|page| page.board.as_mut())
                .flat_map(|board| board.tracks.iter_mut())
                .find(|t| t.id == *track)
                .is_some_and(|t| {
                    let changed = (t.width - width).abs() > 1e-9;
                    t.width = *width;
                    changed
                }),
            Self::AddParts { page, parts, .. } => {
                let Some(page) = drawing.pages.get_mut(*page) else {
                    return false;
                };
                page.parts.extend(parts.iter().cloned());
                !parts.is_empty()
            }
            Self::Annotate | Self::Route { .. } => false,
        }
    }
}

fn set_no_connect(drawing: &mut Drawing, pin: ItemRef, to: Option<bool>) -> bool {
    drawing
        .pages
        .iter_mut()
        .flat_map(|page| page.parts.iter_mut())
        .find(|part| part.id == pin.part)
        .and_then(|part| part.items.get_mut(pin.item))
        .is_some_and(|item| {
            let changed = item.no_connect != to;
            item.no_connect = to;
            changed
        })
}
