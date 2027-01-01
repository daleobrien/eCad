//! Which of the PCB's layers are shown, which one is being worked on, and how
//! the others look: the view behind the Layers panel.
//!
//! Layers come in groups: the board's **front** (its top copper and the
//! footprints' drawing layers on that face), its **inner** copper, its
//! **back**, and the **board** itself (its edge, the drilled holes and the
//! ratsnest). Each layer can be hidden. The active layer is where new tracks
//! or footprint drawing go and is drawn at full strength; the others are
//! drawn as they are, dimmed, in grey, or not at all, as [`LayerMode`] says.
//! The board group is never changed that way, only by its own eyes.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::board::CopperLayer;
use crate::footprint::FootprintLayer;

/// The footprints' drawing layers, in the order the panel lists them.
pub const DRAWING_LAYERS: [FootprintLayer; 4] = [
    FootprintLayer::Silk,
    FootprintLayer::Courtyard,
    FootprintLayer::Fab,
    FootprintLayer::User,
];

/// How strongly a dimmed layer is drawn.
pub const DIMMED: f32 = 0.3;

/// A layer of the board as the view knows it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BoardLayer {
    /// A copper layer.
    Copper(CopperLayer),
    /// A footprint drawing layer on the board's front (top) face.
    Front(FootprintLayer),
    /// A footprint drawing layer on the board's back (bottom) face.
    Back(FootprintLayer),
    /// The board's outline.
    Edge,
    /// Drilled holes: through-hole pads', mounting holes' and vias'.
    Holes,
    /// The connections still to route.
    Ratsnest,
}

/// A group of layers in the Layers panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerGroup {
    Front,
    Inner,
    Back,
    Board,
}

impl LayerGroup {
    pub fn title(self) -> &'static str {
        match self {
            LayerGroup::Front => "Front",
            LayerGroup::Inner => "Inner",
            LayerGroup::Back => "Back",
            LayerGroup::Board => "Board",
        }
    }
}

/// A drawing layer's name in the panel.
fn drawing_title(layer: FootprintLayer) -> &'static str {
    match layer {
        FootprintLayer::Silk => "Silkscreen",
        FootprintLayer::Fab => "Fab",
        FootprintLayer::Courtyard => "Courtyard",
        FootprintLayer::User => "Notes",
    }
}

impl BoardLayer {
    /// Its name in the Layers panel, within its group.
    pub fn title(self) -> String {
        match self {
            BoardLayer::Copper(CopperLayer::Inner(n)) => format!("Inner {n}"),
            BoardLayer::Copper(_) => "Copper".to_string(),
            BoardLayer::Front(layer) | BoardLayer::Back(layer) => drawing_title(layer).to_string(),
            BoardLayer::Edge => "Edge".to_string(),
            BoardLayer::Holes => "Holes".to_string(),
            BoardLayer::Ratsnest => "Ratsnest".to_string(),
        }
    }

    /// The group it is listed in.
    pub fn group(self) -> LayerGroup {
        match self {
            BoardLayer::Copper(CopperLayer::Top) | BoardLayer::Front(_) => LayerGroup::Front,
            BoardLayer::Copper(CopperLayer::Inner(_)) => LayerGroup::Inner,
            BoardLayer::Copper(CopperLayer::Bottom) | BoardLayer::Back(_) => LayerGroup::Back,
            BoardLayer::Edge | BoardLayer::Holes | BoardLayer::Ratsnest => LayerGroup::Board,
        }
    }

    /// The footprint drawing layer, and whether it's on the back face.
    pub fn drawing(self) -> Option<(FootprintLayer, bool)> {
        match self {
            BoardLayer::Front(layer) => Some((layer, false)),
            BoardLayer::Back(layer) => Some((layer, true)),
            _ => None,
        }
    }

    /// The drawing layer `layer` on the board's back face, or its front.
    pub fn of_drawing(layer: FootprintLayer, back: bool) -> BoardLayer {
        if back {
            BoardLayer::Back(layer)
        } else {
            BoardLayer::Front(layer)
        }
    }

    /// Where it comes in a list of layers: copper from the top down, then the
    /// front's drawing, the back's, and the board's own.
    pub fn order(self) -> (u8, u32) {
        let drawing = |layer: FootprintLayer| {
            DRAWING_LAYERS.iter().position(|l| *l == layer).unwrap_or(0) as u32
        };
        match self {
            BoardLayer::Copper(layer) => (0, layer.depth()),
            BoardLayer::Front(layer) => (1, drawing(layer)),
            BoardLayer::Back(layer) => (2, drawing(layer)),
            BoardLayer::Edge => (3, 0),
            BoardLayer::Holes => (3, 1),
            BoardLayer::Ratsnest => (3, 2),
        }
    }

    /// Whether new work can go on it (so it can be the active layer).
    pub fn can_be_active(self) -> bool {
        matches!(
            self,
            BoardLayer::Copper(_) | BoardLayer::Front(_) | BoardLayer::Back(_)
        )
    }
}

/// The groups of the Layers panel for a board with copper layers `copper`
/// (top first), each with its layers in order. A group with no layers (the
/// inner one of a two-layer board) is left out.
pub fn layer_groups(copper: &[CopperLayer]) -> Vec<(LayerGroup, Vec<BoardLayer>)> {
    let has = |layer: CopperLayer| copper.contains(&layer);
    let drawing = |back: bool| DRAWING_LAYERS.map(|layer| BoardLayer::of_drawing(layer, back));
    let mut front: Vec<BoardLayer> = Vec::new();
    if has(CopperLayer::Top) {
        front.push(BoardLayer::Copper(CopperLayer::Top));
    }
    front.extend(drawing(false));
    let inner: Vec<BoardLayer> = copper
        .iter()
        .filter(|layer| matches!(layer, CopperLayer::Inner(_)))
        .map(|&layer| BoardLayer::Copper(layer))
        .collect();
    let mut back: Vec<BoardLayer> = Vec::new();
    if has(CopperLayer::Bottom) {
        back.push(BoardLayer::Copper(CopperLayer::Bottom));
    }
    back.extend(drawing(true));
    let board = vec![BoardLayer::Edge, BoardLayer::Holes, BoardLayer::Ratsnest];
    [
        (LayerGroup::Front, front),
        (LayerGroup::Inner, inner),
        (LayerGroup::Back, back),
        (LayerGroup::Board, board),
    ]
    .into_iter()
    .filter(|(_, layers)| !layers.is_empty())
    .collect()
}

/// How the layers other than the active one are drawn.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerMode {
    /// As they are.
    #[default]
    Show,
    /// Faded, so the active layer stands out.
    Dim,
    /// In grey, so the active layer is the only one in colour. Saved as
    /// [`LayerMode::to_saved`] gives it: an app from before can't open a
    /// drawing with a mode it doesn't know.
    Grey,
    /// Not at all: only the active layer (and the board's own) shows.
    Hide,
}

impl LayerMode {
    /// The mode a saved view gives: its `layer_mode`, unless its
    /// `layer_grey` says grey.
    pub fn from_saved(mode: LayerMode, grey: bool) -> LayerMode {
        if grey {
            LayerMode::Grey
        } else {
            mode
        }
    }

    /// The mode as saved: `layer_mode` and `layer_grey`. Grey saves as
    /// dimmed too, which an app from before shows instead.
    pub fn to_saved(self) -> (LayerMode, bool) {
        match self {
            LayerMode::Grey => (LayerMode::Dim, true),
            mode => (mode, false),
        }
    }
}

/// The layers hidden at first: the footprints' fab, courtyard and notes, on
/// both faces, so just the copper and silkscreen show.
pub fn default_hidden() -> HashSet<BoardLayer> {
    let off = [
        FootprintLayer::Fab,
        FootprintLayer::Courtyard,
        FootprintLayer::User,
    ];
    off.into_iter()
        .flat_map(|layer| [BoardLayer::Front(layer), BoardLayer::Back(layer)])
        .collect()
}

/// Which layers show and how.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerView {
    /// The layers switched off.
    pub hidden: HashSet<BoardLayer>,
    /// The layer being worked on.
    pub active: BoardLayer,
    /// How the others are drawn.
    pub mode: LayerMode,
}

impl Default for LayerView {
    fn default() -> Self {
        Self {
            hidden: default_hidden(),
            active: BoardLayer::Copper(CopperLayer::Top),
            mode: LayerMode::Show,
        }
    }
}

impl LayerView {
    /// How strongly `layer` is drawn, from 0 to 1, or `None` if it isn't.
    pub fn alpha(&self, layer: BoardLayer) -> Option<f32> {
        if self.hidden.contains(&layer) {
            return None;
        }
        if layer == self.active || layer.group() == LayerGroup::Board {
            return Some(1.0);
        }
        match self.mode {
            LayerMode::Show | LayerMode::Grey => Some(1.0),
            LayerMode::Dim => Some(DIMMED),
            LayerMode::Hide => None,
        }
    }

    /// Whether `layer` is drawn in grey rather than its own colour.
    pub fn greys(&self, layer: BoardLayer) -> bool {
        self.mode == LayerMode::Grey && layer != self.active && layer.group() != LayerGroup::Board
    }

    /// Whether `layer` is drawn at all.
    pub fn shows(&self, layer: BoardLayer) -> bool {
        self.alpha(layer).is_some()
    }

    /// The strongest of `layers` (a through-hole pad's or a via's copper),
    /// or `None` if none of them is drawn.
    pub fn strongest(&self, layers: &[CopperLayer]) -> Option<f32> {
        layers
            .iter()
            .filter_map(|&layer| self.alpha(BoardLayer::Copper(layer)))
            .reduce(f32::max)
    }

    /// Hide `layer` if it shows, show it if it's hidden.
    pub fn toggle(&mut self, layer: BoardLayer) {
        if !self.hidden.remove(&layer) {
            self.hidden.insert(layer);
        }
    }

    /// Hide all of `layers` if any of them shows; show them all otherwise.
    pub fn toggle_all(&mut self, layers: &[BoardLayer]) {
        if layers.iter().any(|layer| !self.hidden.contains(layer)) {
            self.hidden.extend(layers.iter().copied());
        } else {
            for layer in layers {
                self.hidden.remove(layer);
            }
        }
    }

    /// Show only `layer` (and the board's own layers) of `all`, giving back
    /// what was hidden before so it can be put back.
    pub fn solo(&mut self, layer: BoardLayer, all: &[BoardLayer]) -> HashSet<BoardLayer> {
        let before = self.hidden.clone();
        self.hidden = all
            .iter()
            .copied()
            .filter(|&other| other != layer && other.group() != LayerGroup::Board)
            .collect();
        before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_layer() -> Vec<(LayerGroup, Vec<BoardLayer>)> {
        layer_groups(&CopperLayer::stack(2))
    }

    #[test]
    fn a_two_layer_board_has_no_inner_group() {
        let groups: Vec<LayerGroup> = two_layer().into_iter().map(|(g, _)| g).collect();
        assert_eq!(
            groups,
            vec![LayerGroup::Front, LayerGroup::Back, LayerGroup::Board]
        );
        let front = &two_layer()[0].1;
        assert_eq!(front[0], BoardLayer::Copper(CopperLayer::Top));
        assert_eq!(front[1], BoardLayer::Front(FootprintLayer::Silk));
        assert_eq!(front.len(), 5);
    }

    #[test]
    fn inner_layers_get_a_group_of_their_own() {
        let groups = layer_groups(&CopperLayer::stack(4));
        assert_eq!(groups[1].0, LayerGroup::Inner);
        assert_eq!(
            groups[1].1,
            vec![
                BoardLayer::Copper(CopperLayer::Inner(1)),
                BoardLayer::Copper(CopperLayer::Inner(2)),
            ]
        );
        assert_eq!(groups[1].1[0].title(), "Inner 1");
        // A one-layer board has no back copper, but its back drawing.
        let single = layer_groups(&CopperLayer::stack(1));
        assert_eq!(single[1].0, LayerGroup::Back);
        assert_eq!(single[1].1[0], BoardLayer::Back(FootprintLayer::Silk));
    }

    #[test]
    fn the_mode_decides_how_other_layers_show() {
        let top = BoardLayer::Copper(CopperLayer::Top);
        let bottom = BoardLayer::Copper(CopperLayer::Bottom);
        let mut view = LayerView::default();
        assert_eq!(view.alpha(bottom), Some(1.0));
        view.mode = LayerMode::Dim;
        assert_eq!(view.alpha(top), Some(1.0));
        assert_eq!(view.alpha(bottom), Some(DIMMED));
        assert!(!view.greys(bottom));
        view.mode = LayerMode::Grey;
        assert_eq!(view.alpha(bottom), Some(1.0));
        assert!(view.greys(bottom) && !view.greys(top));
        assert!(!view.greys(BoardLayer::Edge));
        view.mode = LayerMode::Hide;
        assert_eq!(view.alpha(bottom), None);
        // The board's own layers ignore the mode.
        assert_eq!(view.alpha(BoardLayer::Edge), Some(1.0));
        // Fab starts hidden, active or not.
        view.active = BoardLayer::Front(FootprintLayer::Fab);
        assert_eq!(view.alpha(view.active), None);
    }

    #[test]
    fn group_eyes_hide_all_then_show_all() {
        let mut view = LayerView::default();
        let front = two_layer()[0].1.clone();
        view.toggle_all(&front);
        assert!(front.iter().all(|layer| !view.shows(*layer)));
        view.toggle_all(&front);
        assert!(front.iter().all(|layer| !view.hidden.contains(layer)));
    }

    #[test]
    fn solo_shows_one_layer_and_gives_back_the_old_view() {
        let mut view = LayerView::default();
        let all: Vec<BoardLayer> = two_layer().into_iter().flat_map(|(_, l)| l).collect();
        let bottom = BoardLayer::Copper(CopperLayer::Bottom);
        let before = view.hidden.clone();
        let restore = view.solo(bottom, &all);
        assert_eq!(restore, before);
        assert!(view.shows(bottom));
        assert!(!view.shows(BoardLayer::Copper(CopperLayer::Top)));
        assert!(view.shows(BoardLayer::Holes));
    }

    #[test]
    fn layers_sort_copper_first_then_front_back_and_board() {
        let mut layers = vec![
            BoardLayer::Ratsnest,
            BoardLayer::Back(FootprintLayer::Silk),
            BoardLayer::Copper(CopperLayer::Bottom),
            BoardLayer::Front(FootprintLayer::Fab),
            BoardLayer::Copper(CopperLayer::Top),
        ];
        layers.sort_by_key(|layer| layer.order());
        assert_eq!(
            layers,
            vec![
                BoardLayer::Copper(CopperLayer::Top),
                BoardLayer::Copper(CopperLayer::Bottom),
                BoardLayer::Front(FootprintLayer::Fab),
                BoardLayer::Back(FootprintLayer::Silk),
                BoardLayer::Ratsnest,
            ]
        );
    }

    #[test]
    fn layers_are_saved_by_name() {
        let saved = serde_json::to_string(&BoardLayer::Back(FootprintLayer::Silk)).unwrap();
        assert_eq!(saved, r#"{"back":"silk"}"#);
        let copper = serde_json::to_string(&BoardLayer::Copper(CopperLayer::Inner(2))).unwrap();
        assert_eq!(copper, r#"{"copper":"inner2"}"#);
        assert_eq!(
            serde_json::to_string(&BoardLayer::Edge).unwrap(),
            r#""edge""#
        );
    }
}
