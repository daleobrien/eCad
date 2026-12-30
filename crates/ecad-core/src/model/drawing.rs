//! Pages, the title block, sheet sizes, the saved view and the drawing that
//! holds them all, plus numbering parts ("R?" to "R1").

use super::*;

/// A sheet page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    #[serde(default)]
    pub parts: Vec<Part>,
    /// The PCB, if it has been inserted on this page (one per drawing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<Board>,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

impl Page {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            parts: Vec::new(),
            board: None,
            extra: Default::default(),
        }
    }
}

/// The title block's words. Empty title and date fall back to the document's
/// name and today's date.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleBlock {
    pub title: String,
    pub revision: String,
    pub date: String,
    pub author: String,
    pub company: String,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

/// A width and height in millimetres, serialised as `[w, h]`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Size(pub f64, pub f64);

impl Size {
    pub const fn new(w: f64, h: f64) -> Self {
        Self(w, h)
    }
    pub fn width(&self) -> f64 {
        self.0
    }
    pub fn height(&self) -> f64 {
        self.1
    }
}

/// Standard landscape sheet sizes, in millimetres.
pub struct SheetSize;

impl SheetSize {
    pub fn standard() -> [(&'static str, Size); 5] {
        [
            ("A4", Size::new(297.0, 210.0)),
            ("A3", Size::new(420.0, 297.0)),
            ("A2", Size::new(594.0, 420.0)),
            ("A1", Size::new(841.0, 594.0)),
            ("A0", Size::new(1189.0, 841.0)),
        ]
    }

    pub fn name_of(size: Size) -> String {
        for (name, s) in Self::standard() {
            if s == size {
                return name.to_string();
            }
        }
        format!("{} × {} mm", size.0 as i64, size.1 as i64)
    }
}

/// Which side-panel tab was open, saved so reopening restores the panel.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InspectorTab {
    #[default]
    Details,
    Check,
    Title,
    Board,
    Layers,
}

/// Which list the library sidebar showed, saved so reopening restores it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LibraryList {
    #[default]
    Parts,
    Footprints,
}

/// How one sheet was last viewed: its zoom and pan.
#[derive(Copy, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageView {
    /// The sheet millimetre at the centre of the visible area.
    pub centre: [f64; 2],
    /// Pixels per millimetre; zero means "fit the sheet to the window".
    pub zoom: f32,
}

impl PageView {
    /// Whether two views are the same, allowing for rounding.
    pub fn similar(&self, other: &Self) -> bool {
        (self.zoom - other.zoom).abs() < 1e-4
            && (self.centre[0] - other.centre[0]).abs() < 1e-3
            && (self.centre[1] - other.centre[1]).abs() < 1e-3
    }
}

/// How a drawing was last viewed: the page, zoom and pan, the open panels and
/// the selection. Saved with the drawing so reopening restores the same view,
/// but for the zoom and pan: the app opens every sheet fitted to the window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewState {
    /// The page that was shown, as an index into [`Drawing::pages`].
    pub page: usize,
    /// The sheet millimetre at the centre of the visible area.
    pub centre: [f64; 2],
    /// Pixels per millimetre; zero means "fit the sheet to the window".
    pub zoom: f32,
    /// Whether the parts library was open.
    pub show_library: bool,
    /// Whether the inspector was open.
    pub show_inspector: bool,
    /// Which inspector tab was showing.
    pub inspector_tab: InspectorTab,
    /// The panel (activity) open in the left panel, by its id: "route".
    /// `None` in files from before it, which had only
    /// [`ViewState::inspector_tab`], the nearest of fewer names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    /// Which list the library showed: its parts or its footprints.
    pub library_list: LibraryList,
    /// Library folders folded away, by path relative to the library root.
    pub library_collapsed: Vec<String>,
    /// The parts selected on the shown page.
    pub selection: Vec<Uuid>,
    /// Each sheet's own zoom and pan, in sheet order. `centre` and `zoom`
    /// above are the shown sheet's (and all there is in older files).
    pub pages: Vec<PageView>,
    /// The footprint layers shown on the PCB besides the silkscreen, as
    /// files saved before [`ViewState::hidden_layers`] had it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub board_layers: Vec<crate::footprint::FootprintLayer>,
    /// The PCB layers switched off in the Layers panel; `None` in files from
    /// before it, which had [`ViewState::board_layers`] instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_layers: Option<Vec<crate::layer_view::BoardLayer>>,
    /// How the PCB layers other than the active one are drawn.
    pub layer_mode: crate::layer_view::LayerMode,
    /// Whether they're in grey, whatever `layer_mode` says (see
    /// [`crate::layer_view::LayerMode::to_saved`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub layer_grey: bool,
    /// How connections and pours are drawn on the PCB.
    pub board: BoardShow,
    /// Which cards in the side panel were open.
    pub cards: Cards,
}

/// Which cards (and parts of cards) in the side panel were open. Each
/// starts as the app first shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cards {
    /// The Layers card at the top of the PCB panel.
    pub layers: bool,
    /// The Layers card's groups folded away; `None` for the app's own
    /// choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer_groups_folded: Option<Vec<crate::layer_view::LayerGroup>>,
    /// A part's manufacturer, description and datasheet.
    pub part_details: bool,
    /// Where a part is and which way it faces.
    pub placement: bool,
    /// A part's interfaces.
    pub interfaces: bool,
    /// What a part's datasheet says (its Datasheet card).
    pub knows: bool,
    /// A part's pin table.
    pub pins: bool,
    /// A net's pins.
    pub net_pins: bool,
    /// A power net's rail.
    pub net_rail: bool,
    /// The board's Rules card, and whether it lists every named net.
    pub rules: bool,
    pub rules_all_nets: bool,
    /// The Check tab's waived problems.
    pub waived: bool,
    /// The board's Pours card.
    pub pours: bool,
    /// The board's Connections card.
    pub connections: bool,
    /// No longer used: the card's list scrolls. Always written `false`.
    pub connections_all: bool,
    /// The Route activity's Options card (track angles, engine and so on).
    pub routing_options: bool,
}

impl Default for Cards {
    fn default() -> Self {
        Self {
            layers: false,
            layer_groups_folded: None,
            part_details: false,
            placement: false,
            interfaces: false,
            knows: false,
            pins: false,
            net_pins: false,
            net_rail: true,
            rules: true,
            rules_all_nets: false,
            waived: false,
            pours: true,
            connections: true,
            connections_all: false,
            routing_options: true,
        }
    }
}

/// How connections and pours are drawn on the PCB: the Options card's
/// Show toggles and the Pours card's Show.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoardShow {
    /// Connections between the same two footprints drawn as one line.
    pub bundle: bool,
    /// Where many connections pass shaded.
    pub congestion: bool,
    /// While routing, the new router's way ghosted.
    pub router_ghost: bool,
    /// How strongly pours are filled on screen.
    pub pour_shade: PourShade,
    /// Pours lined across rather than filled, overriding `pour_shade`
    /// (which an older app shows instead).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pour_hatched: bool,
    /// The board seen from below.
    pub from_below: bool,
    /// The layer being worked on; `None` for the top copper.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_layer: Option<crate::layer_view::BoardLayer>,
    /// The spacing for stitching vias, millimetres.
    pub stitch_pitch: f64,
}

impl Default for BoardShow {
    fn default() -> Self {
        Self {
            bundle: true,
            congestion: false,
            router_ghost: false,
            pour_shade: PourShade::default(),
            pour_hatched: false,
            from_below: false,
            active_layer: None,
            stitch_pitch: 5.0,
        }
    }
}

/// How strongly pours are filled on screen.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PourShade {
    Solid,
    #[default]
    SeeThrough,
    Faint,
}

impl ViewState {
    /// Whether two states describe the same view. Floats are compared with a
    /// tolerance so that rounding does not trigger needless saves.
    pub fn similar(&self, other: &Self) -> bool {
        self.page == other.page
            && self.show_library == other.show_library
            && self.show_inspector == other.show_inspector
            && self.inspector_tab == other.inspector_tab
            && self.activity == other.activity
            && self.library_list == other.library_list
            && self.library_collapsed == other.library_collapsed
            && self.selection == other.selection
            && self.board_layers == other.board_layers
            && self.hidden_layers == other.hidden_layers
            && self.layer_mode == other.layer_mode
            && self.layer_grey == other.layer_grey
            && self.board == other.board
            && self.cards == other.cards
            && self.shown().similar(&other.shown())
            && self.pages.len() == other.pages.len()
            && self
                .pages
                .iter()
                .zip(&other.pages)
                .all(|(a, b)| a.similar(b))
    }

    /// The shown sheet's view.
    pub fn shown(&self) -> PageView {
        PageView {
            centre: self.centre,
            zoom: self.zoom,
        }
    }

    /// Sheet `index`'s view: its own if saved, else (for an older file) the
    /// shown view for the shown sheet and "fit" for the rest.
    pub fn page_view(&self, index: usize) -> PageView {
        match self.pages.get(index) {
            Some(view) => *view,
            None if index == self.page => self.shown(),
            None => PageView::default(),
        }
    }
}

/// A whole drawing: pages of parts on a sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    /// Sheet size in millimetres (A3 landscape by default).
    #[serde(default = "default_sheet_size")]
    pub sheet_size: Size,
    pub pages: Vec<Page>,
    /// Shown in the sheet's bottom-right corner; nil until first edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_block: Option<TitleBlock>,
    /// How the drawing was last viewed, so reopening restores the view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<ViewState>,
    /// Wires that cross without joining are drawn with one hopping over the
    /// other (see [`crate::hops`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hop_overs: bool,
    /// What the schematic says about each net, by net name (see
    /// [`crate::net_props`]).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub nets: crate::net_props::NetPropsTable,
    /// The drawing's own net classes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net_classes: Vec<crate::net_props::NetClass>,
    /// The built-in classes' own track widths and gaps, where the drawing
    /// sets them.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub class_rules:
        std::collections::BTreeMap<crate::net_props::BaseClass, crate::net_props::ClassRules>,
    /// Whether nets are drawn in colours by class or rail (see
    /// [`crate::net_tints`]).
    #[serde(default, skip_serializing_if = "crate::net_tints::NetColours::is_off")]
    pub net_colours: crate::net_tints::NetColours,
    /// Design Check problems accepted on purpose, each with its reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waivers: Vec<crate::model::Waiver>,
    /// The drawing's blocks, placed as copies (see [`crate::blocks`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<crate::model::Block>,
    /// Versions of the design fitting different parts (see
    /// [`crate::variants`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<crate::variants::Variant>,
    /// The variant chosen, by name; `None` for the design as drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// Pin and gate swaps made, shown on the sheet until reviewed (see
    /// [`crate::swaps`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub swapped: Vec<crate::swaps::Swapped>,
    /// Physical parts back to back on the board whose pins swap each on
    /// their own, not together (see [`crate::swaps::twins`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpaired: Vec<[Uuid; 2]>,
    /// The footprints the board uses, by the name its placements give, so
    /// the drawing opens whole without the library (see
    /// [`crate::footprints::look_up`]).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub footprints: std::collections::BTreeMap<String, crate::board::Footprint>,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
}

fn default_sheet_size() -> Size {
    Size::new(420.0, 297.0)
}

impl Default for Drawing {
    fn default() -> Self {
        Self {
            sheet_size: default_sheet_size(),
            pages: Vec::new(),
            title_block: None,
            view: None,
            hop_overs: false,
            nets: Default::default(),
            net_classes: Vec::new(),
            class_rules: Default::default(),
            net_colours: Default::default(),
            waivers: Vec::new(),
            blocks: Vec::new(),
            variants: Vec::new(),
            variant: None,
            swapped: Vec::new(),
            unpaired: Vec::new(),
            footprints: Default::default(),
            extra: Default::default(),
        }
    }
}

impl Drawing {
    pub fn new_drawing() -> Self {
        Self {
            pages: vec![Page::new("Sheet 1")],
            ..Self::default()
        }
    }

    /// Net names with plain labels on more than one page. Their labels are
    /// drawn as off-page flags, to show the net carries on elsewhere.
    pub fn off_page_nets(&self) -> HashSet<String> {
        let mut pages: HashMap<String, HashSet<usize>> = HashMap::new();
        for (index, page) in self.pages.iter().enumerate() {
            for item in page.parts.iter().flat_map(|part| part.items.iter()) {
                let name = item.text.trim();
                if item.kind == PrimitiveKind::NetLabel
                    && item.net_symbol().is_none()
                    && !name.is_empty()
                {
                    pages.entry(name.to_string()).or_default().insert(index);
                }
            }
        }
        pages
            .into_iter()
            .filter(|(_, on)| on.len() > 1)
            .map(|(name, _)| name)
            .collect()
    }

    /// Reference numbers in use on every page, by prefix (R, C, U…).
    pub fn used_indices(&self) -> HashMap<String, HashSet<i32>> {
        let mut used: HashMap<String, HashSet<i32>> = HashMap::new();
        for page in &self.pages {
            for part in &page.parts {
                if let Some(info) = &part.info {
                    if let Some(index) = info.index {
                        used.entry(info.prefix.to_uppercase())
                            .or_default()
                            .insert(index);
                    }
                }
            }
        }
        used
    }
}

/// Give each unnumbered part ("R?") the lowest free number for its prefix, so
/// the first U is U1 and the next U2.
pub fn number_parts(parts: &mut [Part], used: &mut HashMap<String, HashSet<i32>>) {
    for part in parts.iter_mut() {
        let Some(info) = part.info.as_mut() else {
            continue;
        };
        if info.index.is_some() {
            continue;
        }
        let key = info.prefix.to_uppercase();
        let taken = used.entry(key.clone()).or_default();
        let mut n = 1;
        while taken.contains(&n) {
            n += 1;
        }
        taken.insert(n);
        info.index = Some(n);
        part.sync_labels();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nets_labelled_on_two_pages_are_off_page() {
        let label = |name: &str| {
            let mut p = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::ORIGIN]);
            p.text = name.to_string();
            Part::new(vec![p], None)
        };
        let mut one = Page::new("1");
        one.parts = vec![label("SDA"), label("LOCAL"), label("LOCAL")];
        let mut two = Page::new("2");
        two.parts = vec![label(" SDA ")];
        let drawing = Drawing {
            pages: vec![one, two],
            ..Drawing::default()
        };
        let off = drawing.off_page_nets();
        assert!(off.contains("SDA"));
        assert!(!off.contains("LOCAL"));
    }

    fn view_state() -> ViewState {
        ViewState {
            page: 1,
            centre: [120.5, 80.25],
            zoom: 1.75,
            show_library: true,
            show_inspector: true,
            inspector_tab: InspectorTab::Title,
            activity: Some("route".into()),
            library_list: LibraryList::Parts,
            library_collapsed: vec!["Connectors".into(), "ICs".into()],
            selection: vec![Uuid::nil()],
            pages: vec![
                PageView::default(),
                PageView {
                    centre: [120.5, 80.25],
                    zoom: 1.75,
                },
            ],
            board_layers: vec![crate::footprint::FootprintLayer::Fab],
            hidden_layers: None,
            layer_mode: crate::layer_view::LayerMode::Show,
            layer_grey: false,
            board: BoardShow::default(),
            cards: Cards::default(),
        }
    }

    #[test]
    fn view_states_compare_within_a_tolerance() {
        let base = view_state();
        assert!(base.similar(&base));

        // Rounding noise does not count as a change.
        let mut nudged = base.clone();
        nudged.zoom += 1e-6;
        nudged.centre[0] += 1e-6;
        nudged.centre[1] -= 1e-6;
        assert!(base.similar(&nudged));

        // A real change does.
        let mut panned = base.clone();
        panned.centre[0] += 0.5;
        assert!(!base.similar(&panned));

        let mut selected = base.clone();
        selected.selection.clear();
        assert!(!base.similar(&selected));

        let mut tab = base.clone();
        tab.inspector_tab = InspectorTab::Board;
        assert!(!base.similar(&tab));
        let mut panel = base.clone();
        panel.activity = Some("pours".into());
        assert!(!base.similar(&panel));

        let mut list = base.clone();
        list.library_list = LibraryList::Footprints;
        assert!(!base.similar(&list));

        let mut other_sheet = base.clone();
        other_sheet.pages[0].zoom = 3.0;
        assert!(!base.similar(&other_sheet));
    }

    #[test]
    fn each_sheet_keeps_its_own_view_and_older_files_still_restore() {
        let state = view_state();
        assert_eq!(state.page_view(0).zoom, 0.0);
        assert_eq!(state.page_view(1).centre, [120.5, 80.25]);
        assert_eq!(state.page_view(5), PageView::default());

        // A file from before per-sheet views has only the shown sheet's.
        let older = ViewState {
            pages: Vec::new(),
            ..view_state()
        };
        assert_eq!(older.page_view(1).zoom, 1.75);
        assert_eq!(older.page_view(0), PageView::default());
    }
}
