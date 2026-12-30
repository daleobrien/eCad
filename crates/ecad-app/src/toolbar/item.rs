//! Every command the toolbar can show.

use ecad_core::draft::PadKind;
use ecad_core::PrimitiveKind;

use crate::render::Icon;

/// Where the user is working, which decides the toolbar layout shown.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToolbarContext {
    Schematic,
    Pcb,
}

impl ToolbarContext {
    /// A short name, used in file names.
    pub(crate) fn name(self) -> &'static str {
        match self {
            ToolbarContext::Schematic => "schematic",
            ToolbarContext::Pcb => "pcb",
        }
    }
}

/// One toolbar command.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToolbarItem {
    /// Show or hide the parts library on the left.
    ToggleLibrary,
    /// Show or hide the inspector on the right.
    ToggleInspector,
    /// The plain pointer: leave wire, pan and routing modes.
    Select,
    /// Drag anywhere to move the sheet.
    Pan,
    /// Place a primitive (the wire starts wire mode).
    Place(PrimitiveKind),
    /// Click pin ends to mark them not connected (✕), or clear the mark.
    NoConnect,
    Rotate,
    Flip,
    /// Toggle outline and solid fill.
    Fill,
    Group,
    Explode,
    /// The line width for new and selected items.
    LineWidth,
    /// The line style (solid, dashed, dotted, dash-dot) for new and selected
    /// lines and shapes.
    LineStyle,
    /// The colour for new and selected items.
    Colour,
    ZoomOut,
    ZoomIn,
    ZoomToFit,
    /// Draw copper tracks.
    Route,
    /// Drop a via and change layer while routing.
    Via,
    /// Draw a copper pour's outline.
    Pour,
    /// The copper layer new tracks go on.
    Layer,
    /// Move the selected footprints to the other side of the board.
    OtherSide,
    /// Delete the selected tracks and vias.
    DeleteCopper,
    /// Show the board's settings in the inspector.
    BoardSettings,
    /// Show the Layers panel: which layers show, and which is worked on.
    Layers,
    /// Look at the board from below (mirrored, bottom copper nearest).
    ViewFromBelow,
    /// Check the design's connections; the problems show in the inspector.
    Check,
    /// Put text of the user's own on the board, to be made with it.
    BoardText,
    /// Drop pads of a kind on the board, for a new footprint.
    DraftPad(PadKind),
    /// Drop a grid of pads (a header, a row of an IC's pins).
    DraftGrid,
    /// Draw a line, rectangle, circle or arc on a footprint layer.
    DraftShape(PrimitiveKind),
    /// Save the selected pads and drawing as a library footprint.
    SaveFootprint,
    /// Save the selected schematic drawing as a library part, grouping it
    /// and giving it a part's details first if need be.
    SavePart,
}

/// The shapes the PCB's drawing tools draw on a footprint layer.
pub(crate) const DRAFT_SHAPES: [PrimitiveKind; 4] = [
    PrimitiveKind::Line,
    PrimitiveKind::Rectangle,
    PrimitiveKind::Circle2pt,
    PrimitiveKind::Arc3pt,
];

impl ToolbarItem {
    /// Every item, in the order a customisation palette would list them.
    pub(crate) fn all() -> Vec<ToolbarItem> {
        let mut items = vec![
            ToolbarItem::ToggleLibrary,
            ToolbarItem::ToggleInspector,
            ToolbarItem::Select,
            ToolbarItem::Pan,
        ];
        items.extend(PrimitiveKind::ALL.into_iter().map(ToolbarItem::Place));
        items.extend([
            ToolbarItem::NoConnect,
            ToolbarItem::Rotate,
            ToolbarItem::Flip,
            ToolbarItem::Fill,
            ToolbarItem::Group,
            ToolbarItem::Explode,
            ToolbarItem::LineWidth,
            ToolbarItem::LineStyle,
            ToolbarItem::Colour,
            ToolbarItem::ZoomOut,
            ToolbarItem::ZoomIn,
            ToolbarItem::ZoomToFit,
            ToolbarItem::Route,
            ToolbarItem::Via,
            ToolbarItem::Pour,
            ToolbarItem::Layer,
            ToolbarItem::OtherSide,
            ToolbarItem::DeleteCopper,
            ToolbarItem::BoardSettings,
            ToolbarItem::Layers,
            ToolbarItem::ViewFromBelow,
            ToolbarItem::Check,
            ToolbarItem::BoardText,
            ToolbarItem::DraftPad(PadKind::Smd),
            ToolbarItem::DraftPad(PadKind::ThroughHole),
            ToolbarItem::DraftPad(PadKind::Hole),
            ToolbarItem::DraftGrid,
        ]);
        items.extend(DRAFT_SHAPES.map(ToolbarItem::DraftShape));
        items.push(ToolbarItem::SaveFootprint);
        items.push(ToolbarItem::SavePart);
        items
    }

    /// A stable name, for saved layouts and element ids.
    pub(crate) fn id(self) -> &'static str {
        match self {
            ToolbarItem::ToggleLibrary => "toggle-library",
            ToolbarItem::ToggleInspector => "toggle-inspector",
            ToolbarItem::Select => "select",
            ToolbarItem::Pan => "pan",
            ToolbarItem::Place(kind) => match kind {
                PrimitiveKind::Text => "place-text",
                PrimitiveKind::Line => "place-line",
                PrimitiveKind::Rectangle => "place-rectangle",
                PrimitiveKind::Circle3pt => "place-circle-3pt",
                PrimitiveKind::Circle2pt => "place-circle-2pt",
                PrimitiveKind::Arc3pt => "place-arc-3pt",
                PrimitiveKind::Arc2pt => "place-arc-2pt",
                PrimitiveKind::Bezier => "place-curve",
                PrimitiveKind::Pin => "place-pin",
                PrimitiveKind::Wire => "place-wire",
                PrimitiveKind::NetLabel => "place-net-label",
                PrimitiveKind::Bus => "place-bus",
            },
            ToolbarItem::NoConnect => "no-connect",
            ToolbarItem::Rotate => "rotate",
            ToolbarItem::Flip => "flip",
            ToolbarItem::Fill => "fill",
            ToolbarItem::Group => "group",
            ToolbarItem::Explode => "explode",
            ToolbarItem::LineWidth => "line-width",
            ToolbarItem::LineStyle => "line-style",
            ToolbarItem::Colour => "colour",
            ToolbarItem::ZoomOut => "zoom-out",
            ToolbarItem::ZoomIn => "zoom-in",
            ToolbarItem::ZoomToFit => "zoom-to-fit",
            ToolbarItem::Route => "route",
            ToolbarItem::Via => "via",
            ToolbarItem::Pour => "pour",
            ToolbarItem::Layer => "layer",
            ToolbarItem::OtherSide => "other-side",
            ToolbarItem::DeleteCopper => "delete-copper",
            ToolbarItem::BoardSettings => "board-settings",
            ToolbarItem::Layers => "layers",
            ToolbarItem::ViewFromBelow => "view-from-below",
            ToolbarItem::Check => "check",
            ToolbarItem::BoardText => "board-text",
            ToolbarItem::DraftPad(PadKind::Smd) => "pad-smd",
            ToolbarItem::DraftPad(PadKind::ThroughHole) => "pad-through-hole",
            ToolbarItem::DraftPad(PadKind::Hole) => "pad-hole",
            ToolbarItem::DraftGrid => "pad-grid",
            ToolbarItem::DraftShape(kind) => match kind {
                PrimitiveKind::Line => "draw-line",
                PrimitiveKind::Rectangle => "draw-rectangle",
                PrimitiveKind::Circle2pt => "draw-circle",
                _ => "draw-arc",
            },
            ToolbarItem::SaveFootprint => "save-footprint",
            ToolbarItem::SavePart => "save-part",
        }
    }

    /// The item with this [`id`](Self::id), if there is one.
    pub(crate) fn from_id(id: &str) -> Option<ToolbarItem> {
        ToolbarItem::all().into_iter().find(|item| item.id() == id)
    }

    /// The tooltip and palette label.
    pub(crate) fn label(self) -> &'static str {
        match self {
            ToolbarItem::ToggleLibrary => "Left Panel",
            ToolbarItem::ToggleInspector => "Properties",
            ToolbarItem::Place(kind) => Icon::for_kind(kind).label(),
            ToolbarItem::Rotate => "Rotate",
            ToolbarItem::Flip => "Flip",
            ToolbarItem::Fill => "Outline / Solid",
            ToolbarItem::Group => "Group",
            ToolbarItem::Explode => "Explode",
            ToolbarItem::LineWidth => "Line Width",
            ToolbarItem::LineStyle => "Line Style",
            ToolbarItem::Colour => "Colour",
            ToolbarItem::Route => "Route Tracks",
            ToolbarItem::Via => "Via",
            ToolbarItem::Pour => "Draw a Copper Pour",
            ToolbarItem::Layer => "Copper Layer",
            ToolbarItem::OtherSide => "Other Side",
            ToolbarItem::DeleteCopper => "Delete Tracks and Vias",
            ToolbarItem::BoardSettings => "PCB Settings",
            ToolbarItem::Layers => "Layers",
            ToolbarItem::ViewFromBelow => "View from Below",
            ToolbarItem::Check => "Check Connections",
            ToolbarItem::SavePart => "Save Part…",
            ToolbarItem::BoardText => "Text on the Board",
            ToolbarItem::DraftShape(kind) => match kind {
                PrimitiveKind::Line => "Draw a Line (footprint layer)",
                PrimitiveKind::Rectangle => "Draw a Rectangle (footprint layer)",
                PrimitiveKind::Circle2pt => "Draw a Circle (footprint layer)",
                _ => "Draw an Arc (footprint layer)",
            },
            other => other.icon().map(Icon::label).unwrap_or("?"),
        }
    }

    /// The icon drawn for the item, or `None` for items drawn as controls
    /// (the line width, the colour well and the layer chooser).
    pub(crate) fn icon(self) -> Option<Icon> {
        Some(match self {
            ToolbarItem::ToggleLibrary => Icon::Sidebar,
            ToolbarItem::ToggleInspector => Icon::Inspector,
            ToolbarItem::Select => Icon::Select,
            ToolbarItem::Pan => Icon::Pan,
            ToolbarItem::Place(kind) => Icon::for_kind(kind),
            ToolbarItem::NoConnect => Icon::NoConnect,
            ToolbarItem::Rotate => Icon::Rotate,
            ToolbarItem::Flip => Icon::Flip,
            ToolbarItem::Fill => Icon::Fill,
            ToolbarItem::Group => Icon::Group,
            ToolbarItem::Explode => Icon::Explode,
            ToolbarItem::ZoomOut => Icon::ZoomOut,
            ToolbarItem::ZoomIn => Icon::ZoomIn,
            ToolbarItem::ZoomToFit => Icon::Fit,
            ToolbarItem::Route => Icon::Route,
            ToolbarItem::Via => Icon::Via,
            ToolbarItem::Pour => Icon::Pour,
            ToolbarItem::OtherSide => Icon::OtherSide,
            ToolbarItem::DeleteCopper => Icon::Trash,
            ToolbarItem::BoardSettings => Icon::Settings,
            ToolbarItem::Layers => Icon::Layers,
            ToolbarItem::ViewFromBelow => Icon::FromBelow,
            ToolbarItem::Check => Icon::Check,
            ToolbarItem::BoardText => Icon::Text,
            ToolbarItem::DraftPad(PadKind::Smd) => Icon::PadSmd,
            ToolbarItem::DraftPad(PadKind::ThroughHole) => Icon::PadThrough,
            ToolbarItem::DraftPad(PadKind::Hole) => Icon::Hole,
            ToolbarItem::DraftGrid => Icon::PadGrid,
            ToolbarItem::DraftShape(kind) => Icon::for_kind(kind),
            // Saving a part looks like saving a footprint.
            ToolbarItem::SaveFootprint | ToolbarItem::SavePart => Icon::SaveFootprint,
            ToolbarItem::LineWidth
            | ToolbarItem::LineStyle
            | ToolbarItem::Colour
            | ToolbarItem::Layer => return None,
        })
    }

    /// Whether the item belongs in the toolbar for `context`.
    pub(crate) fn fits(self, context: ToolbarContext) -> bool {
        let schematic_only = matches!(
            self,
            ToolbarItem::Place(_)
                | ToolbarItem::NoConnect
                | ToolbarItem::SavePart
                | ToolbarItem::Flip
                | ToolbarItem::Fill
                | ToolbarItem::Group
                | ToolbarItem::Explode
                | ToolbarItem::LineWidth
                | ToolbarItem::LineStyle
                | ToolbarItem::Colour
        );
        let pcb_only = matches!(
            self,
            ToolbarItem::Route
                | ToolbarItem::Via
                | ToolbarItem::Pour
                | ToolbarItem::Layer
                | ToolbarItem::OtherSide
                | ToolbarItem::DeleteCopper
                | ToolbarItem::BoardSettings
                | ToolbarItem::Layers
                | ToolbarItem::ViewFromBelow
                | ToolbarItem::BoardText
                | ToolbarItem::DraftPad(_)
                | ToolbarItem::DraftGrid
                | ToolbarItem::DraftShape(_)
                | ToolbarItem::SaveFootprint
        );
        match context {
            ToolbarContext::Schematic => !pcb_only,
            ToolbarContext::Pcb => !schematic_only,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_is_unique_and_round_trips() {
        let items = ToolbarItem::all();
        for item in &items {
            assert_eq!(ToolbarItem::from_id(item.id()), Some(*item));
        }
        let mut ids: Vec<&str> = items.iter().map(|item| item.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), items.len());
    }

    #[test]
    fn unknown_ids_are_rejected() {
        assert_eq!(ToolbarItem::from_id("teleport"), None);
    }

    #[test]
    fn every_item_has_a_label() {
        for item in ToolbarItem::all() {
            assert!(!item.label().is_empty());
            assert_ne!(item.label(), "?", "{item:?}");
        }
    }

    #[test]
    fn drawing_tools_stay_out_of_the_pcb_and_routing_out_of_the_schematic() {
        let place = ToolbarItem::Place(PrimitiveKind::Line);
        assert!(place.fits(ToolbarContext::Schematic));
        assert!(!place.fits(ToolbarContext::Pcb));
        assert!(ToolbarItem::Route.fits(ToolbarContext::Pcb));
        assert!(!ToolbarItem::Route.fits(ToolbarContext::Schematic));
        assert!(ToolbarItem::NoConnect.fits(ToolbarContext::Schematic));
        assert!(!ToolbarItem::NoConnect.fits(ToolbarContext::Pcb));
        // The footprint tools are the PCB's.
        assert!(ToolbarItem::DraftGrid.fits(ToolbarContext::Pcb));
        assert!(!ToolbarItem::SaveFootprint.fits(ToolbarContext::Schematic));
        assert!(ToolbarItem::SavePart.fits(ToolbarContext::Schematic));
        assert!(!ToolbarItem::SavePart.fits(ToolbarContext::Pcb));
        // Shared items fit both.
        assert!(ToolbarItem::Rotate.fits(ToolbarContext::Pcb));
        assert!(ToolbarItem::ZoomIn.fits(ToolbarContext::Schematic));
    }
}
