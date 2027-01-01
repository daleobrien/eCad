//! Fixes for problems that have an obvious one. Most change the drawing
//! here ([`Fix::apply`]); a few are things for the app to do, such as
//! annotating or routing.

use uuid::Uuid;

use crate::fnv::Fnv;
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
    /// Cut a hole in the board where this keep-out is, in its place.
    CutKeepout(Uuid),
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
            Self::CutKeepout(_) => "Make it a cut-out".into(),
            Self::AddParts { label, .. } => label.clone(),
        }
    }

    /// A number standing for what it would do: the same each time the check
    /// finds it, another once it would do something else. Parts it adds are
    /// made afresh by every check, so they count by what's drawn, not by id.
    pub fn hash(&self) -> u64 {
        let mut hash = Fnv::new();
        match self {
            Self::MarkNotConnected(pin) | Self::ClearNoConnect(pin) => {
                hash.eat(u64::from(matches!(self, Self::ClearNoConnect(_))));
                hash.eat_id(pin.part);
                hash.eat(pin.item as u64);
            }
            Self::AddGroundSymbol { page, at, net } => {
                hash.eat(2);
                hash.eat(*page as u64);
                hash.eat_mm(at.x);
                hash.eat_mm(at.y);
                hash.eat_text(net);
            }
            Self::Annotate => hash.eat(3),
            Self::WidenTrack { track, width } => {
                hash.eat(4);
                hash.eat_id(*track);
                hash.eat_mm(*width);
            }
            Self::Route { placement, pad, .. } => {
                hash.eat(5);
                hash.eat_id(*placement);
                hash.eat(*pad as u64);
            }
            Self::CutKeepout(keepout) => {
                hash.eat(7);
                hash.eat_id(*keepout);
            }
            Self::AddParts { page, parts, label } => {
                hash.eat(6);
                hash.eat(*page as u64);
                hash.eat_text(label);
                for item in parts.iter().flat_map(|part| part.items.iter()) {
                    hash.eat_text(&item.text);
                    for p in &item.points {
                        hash.eat_mm(p.x);
                        hash.eat_mm(p.y);
                    }
                }
            }
        }
        hash.finish()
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
            Self::CutKeepout(keepout) => drawing
                .pages
                .iter_mut()
                .filter_map(|page| page.board.as_mut())
                .any(|board| board.cut_keepout(*keepout)),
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
