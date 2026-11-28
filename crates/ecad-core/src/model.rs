//! The drawing model.
//!
//! The Swift app kept `NSBezierPath` subclasses inside part objects; here
//! everything is plain data so that saving, undo and copy/paste come for free.
//!
//! This is the new file format: struct field names are snake_case and enum
//! values keep their original CamelCase spellings, which is what
//! `Tools/ecad_convert.py` writes.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::board::Board;
use crate::geometry::Pt;
use crate::line_style::LineStyle;

/// A colour stored with its components (0…1), as saved in the file.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RGBA {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Default for RGBA {
    fn default() -> Self {
        Self::INK
    }
}

impl RGBA {
    /// Default ink: black on the white sheet.
    pub const INK: RGBA = RGBA {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_rgb8(r: u8, g: u8, b: u8) -> Self {
        Self::new(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, 1.0)
    }

    pub fn luminance(&self) -> f64 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }
}

/// One drawable element.
///
/// `points` holds the control points:
/// - line: [start, end]
/// - rectangle: four corners, in order
/// - circle2pt: [centre, point on rim]
/// - circle3pt / arc3pt: three points on the circle (arc runs first → last
///   through the middle one)
/// - arc2pt: [centre, start, end] (anticlockwise from start to end)
/// - bezier: [p0, control1, control2, p3]
/// - text / pin: [origin]
/// - wire: the corners of the wire, end to end
/// - netLabel: [the point where it attaches to a wire]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Primitive {
    pub kind: PrimitiveKind,
    pub points: Vec<Pt>,
    #[serde(default = "half_width")]
    pub line_width: f64,
    #[serde(default)]
    pub color: RGBA,
    #[serde(default)]
    pub filled: bool,
    /// Text string, a pin's name, or a net label's net name.
    #[serde(default)]
    pub text: String,
    /// Pin number.
    #[serde(default = "default_number")]
    pub number: i32,
    /// Text: angle of the text's middle, clockwise from straight up.
    /// Pin: direction of the pin, anticlockwise from +x.
    #[serde(default)]
    pub angle: f64,
    /// Text: radius of the arc the text sits on (0 for straight text). Pin: length.
    #[serde(default)]
    pub radius: f64,
    /// Text that shows one of the part's fields (its reference, value…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<LabelField>,
    /// Electrical type of a pin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_type: Option<PinType>,
    /// Pin name hidden on the sheet (it still appears in the pin table).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_hidden: Option<bool>,
    /// How a net label is drawn; nil is a plain label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_style: Option<NetStyle>,
    /// A pin left open on purpose (drawn with ✕; Check Design skips it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_connect: Option<bool>,
    /// Solid, dashed, dotted or dash-dotted (lines and shapes only).
    #[serde(default, skip_serializing_if = "LineStyle::is_solid")]
    pub line_style: LineStyle,
    /// A part's field label that has been turned off. It stays in the part,
    /// with its place, angle and colour, for when it is turned back on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
}

fn half_width() -> f64 {
    0.5
}
fn default_number() -> i32 {
    1
}

impl Primitive {
    pub fn new(kind: PrimitiveKind, points: Vec<Pt>) -> Self {
        Self {
            kind,
            points,
            line_width: 0.5,
            color: RGBA::INK,
            filled: false,
            text: String::new(),
            number: 1,
            angle: 0.0,
            radius: 0.0,
            field: None,
            pin_type: None,
            name_hidden: None,
            net_style: None,
            no_connect: None,
            line_style: LineStyle::Solid,
            hidden: None,
        }
    }
}

/// The kinds of drawable element.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrimitiveKind {
    Text,
    Line,
    Rectangle,
    Circle3pt,
    Circle2pt,
    Arc3pt,
    Arc2pt,
    Bezier,
    Pin,
    Wire,
    NetLabel,
}

impl PrimitiveKind {
    pub const ALL: [PrimitiveKind; 11] = [
        PrimitiveKind::Text,
        PrimitiveKind::Line,
        PrimitiveKind::Rectangle,
        PrimitiveKind::Circle3pt,
        PrimitiveKind::Circle2pt,
        PrimitiveKind::Arc3pt,
        PrimitiveKind::Arc2pt,
        PrimitiveKind::Bezier,
        PrimitiveKind::Pin,
        PrimitiveKind::Wire,
        PrimitiveKind::NetLabel,
    ];

    pub fn title(self) -> &'static str {
        match self {
            PrimitiveKind::Text => "Text",
            PrimitiveKind::Line => "Line",
            PrimitiveKind::Rectangle => "Rectangle",
            PrimitiveKind::Circle3pt => "3 Point Circle",
            PrimitiveKind::Circle2pt => "2 Point Circle",
            PrimitiveKind::Arc3pt => "3 Point Arc",
            PrimitiveKind::Arc2pt => "2 Point Arc",
            PrimitiveKind::Bezier => "Curve",
            PrimitiveKind::Pin => "Pin",
            PrimitiveKind::Wire => "Wire",
            PrimitiveKind::NetLabel => "Net Label",
        }
    }
}

/// Ways of drawing a net label. All of them name the net they touch.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NetStyle {
    Label,
    PowerBar,
    PowerArrow,
    Ground,
    SignalGround,
    Chassis,
}

impl NetStyle {
    pub const ALL: [NetStyle; 6] = [
        NetStyle::Label,
        NetStyle::PowerBar,
        NetStyle::PowerArrow,
        NetStyle::Ground,
        NetStyle::SignalGround,
        NetStyle::Chassis,
    ];

    pub fn title(self) -> &'static str {
        match self {
            NetStyle::Label => "Label",
            NetStyle::PowerBar => "Power Bar",
            NetStyle::PowerArrow => "Power Arrow",
            NetStyle::Ground => "Ground",
            NetStyle::SignalGround => "Signal Ground",
            NetStyle::Chassis => "Chassis Ground",
        }
    }

    /// Power symbols point up from the wire, grounds point down.
    pub fn points_up(self) -> bool {
        matches!(self, NetStyle::PowerBar | NetStyle::PowerArrow)
    }

    /// A net name to start with when switching to this style.
    pub fn default_name(self) -> &'static str {
        match self {
            NetStyle::Label => "NET",
            NetStyle::PowerBar | NetStyle::PowerArrow => "VCC",
            NetStyle::Ground | NetStyle::SignalGround => "GND",
            NetStyle::Chassis => "CHASSIS",
        }
    }
}

/// Part fields that can be shown as a label on the sheet.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LabelField {
    Reference,
    Value,
    Name,
    Footprint,
}

impl LabelField {
    pub const ALL: [LabelField; 4] = [
        LabelField::Reference,
        LabelField::Value,
        LabelField::Name,
        LabelField::Footprint,
    ];

    pub fn title(self) -> &'static str {
        match self {
            LabelField::Reference => "Reference",
            LabelField::Value => "Value",
            LabelField::Name => "Name",
            LabelField::Footprint => "Footprint",
        }
    }
}

/// The electrical type of a pin.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PinType {
    Passive,
    Input,
    Output,
    Bidirectional,
    Power,
    OpenCollector,
    NoConnect,
}

impl PinType {
    pub const ALL: [PinType; 7] = [
        PinType::Passive,
        PinType::Input,
        PinType::Output,
        PinType::Bidirectional,
        PinType::Power,
        PinType::OpenCollector,
        PinType::NoConnect,
    ];

    pub fn title(self) -> &'static str {
        match self {
            PinType::Passive => "Passive",
            PinType::Input => "Input",
            PinType::Output => "Output",
            PinType::Bidirectional => "Bidirectional",
            PinType::Power => "Power",
            PinType::OpenCollector => "Open Collector",
            PinType::NoConnect => "Not Connected",
        }
    }
}

/// A user-defined extra field, such as tolerance or voltage rating.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartField {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

/// What a part is, as opposed to what it looks like.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartInfo {
    /// Reference designator prefix: R, C, Q, U…
    pub prefix: String,
    /// Reference number; nil until annotated (shown as "?").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<i32>,
    /// Part number, e.g. BC817.
    pub name: String,
    /// Value, e.g. 100kΩ or 10µF.
    pub value: String,
    /// PCB footprint / package, e.g. SOT-23 or 0805.
    pub footprint: String,
    pub manufacturer: String,
    pub description: String,
    pub datasheet: String,
    pub fields: Vec<PartField>,
}

impl Default for PartInfo {
    fn default() -> Self {
        Self {
            prefix: "U".to_string(),
            index: None,
            name: String::new(),
            value: String::new(),
            footprint: String::new(),
            manufacturer: String::new(),
            description: String::new(),
            datasheet: String::new(),
            fields: Vec::new(),
        }
    }
}

impl PartInfo {
    /// "R12", or "R?" until annotated.
    pub fn reference(&self) -> String {
        match self.index {
            Some(n) => format!("{}{}", self.prefix, n),
            None => format!("{}?", self.prefix),
        }
    }

    /// `"R12"` → `("R", Some(12))`; `"R?"` or `"R"` → `("R", None)`.
    /// `None` if there is no prefix.
    pub fn parse_reference(text: &str) -> Option<(String, Option<i32>)> {
        let t = text.trim();
        let split = t
            .char_indices()
            .find(|(_, c)| c.is_ascii_digit() || *c == '?')
            .map(|(i, _)| i)
            .unwrap_or(t.len());
        let prefix = &t[..split];
        if prefix.is_empty() {
            return None;
        }
        let rest = &t[split..];
        if rest.is_empty() || rest == "?" {
            return Some((prefix.to_string(), None));
        }
        rest.parse::<i32>()
            .ok()
            .map(|n| (prefix.to_string(), Some(n)))
    }

    pub fn text_for(&self, field: LabelField) -> String {
        match field {
            LabelField::Reference => self.reference(),
            LabelField::Value => self.value.clone(),
            LabelField::Name => self.name.clone(),
            LabelField::Footprint => self.footprint.clone(),
        }
    }
}

/// A part: one or more primitives drawn together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub id: Uuid,
    /// More than one item means a group (made with Group, split with Ungroup).
    pub items: Vec<Primitive>,
    /// Reference, value, footprint and so on; nil for plain drawing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<PartInfo>,
    /// For a copy of a library part: which part, and where this copy sits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<LibraryLink>,
    /// For a piece of an exploded part: what it came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exploded_from: Option<ExplodedPart>,
}

impl Default for Part {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            items: Vec::new(),
            info: None,
            link: None,
            exploded_from: None,
        }
    }
}

impl Part {
    pub fn new(items: Vec<Primitive>, info: Option<PartInfo>) -> Self {
        Self {
            items,
            info,
            ..Self::default()
        }
    }
}

/// Which library part a part is a copy of, and how the copy is placed: the
/// library drawing is flipped (if `mirrored`), turned by `rotation` about its
/// origin, then moved to `offset`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryLink {
    /// Library file, relative to the library folder.
    pub path: String,
    pub offset: Pt,
    pub rotation: f64,
    pub mirrored: bool,
    /// Fingerprint of the library file when this copy was drawn from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

impl Default for LibraryLink {
    fn default() -> Self {
        Self {
            path: String::new(),
            offset: Pt::ORIGIN,
            rotation: 0.0,
            mirrored: false,
            revision: None,
        }
    }
}

impl LibraryLink {
    pub fn new(path: impl Into<String>, offset: Pt) -> Self {
        Self {
            path: path.into(),
            offset,
            ..Self::default()
        }
    }

    /// The part's name: the file name without its extension.
    pub fn name(&self) -> String {
        let file = self.path.rsplit('/').next().unwrap_or(&self.path);
        match file.rsplit_once('.') {
            Some((stem, _)) => stem.to_string(),
            None => file.to_string(),
        }
    }

    /// A library item placed in the drawing.
    pub fn apply(&self, item: &Primitive) -> Primitive {
        let mut p = item.clone();
        if self.mirrored {
            p.mirror(0.0);
        }
        p.rotate(self.rotation, Pt::ORIGIN);
        p.move_by(self.offset);
        p
    }

    /// A drawing item taken back into library coordinates.
    pub fn unapply(&self, item: &Primitive) -> Primitive {
        let mut p = item.clone();
        p.move_by(-self.offset);
        p.rotate(-self.rotation, Pt::ORIGIN);
        if self.mirrored {
            p.mirror(0.0);
        }
        p
    }

    /// Where a library point ends up in the drawing.
    pub fn transform(&self, q: Pt) -> Pt {
        let flipped = if self.mirrored { Pt::new(-q.x, q.y) } else { q };
        flipped.rotated(self.rotation, Pt::ORIGIN) + self.offset
    }

    pub fn move_by(&mut self, d: Pt) {
        self.offset += d;
    }

    pub fn rotate(&mut self, a: f64, about: Pt) {
        self.offset = self.offset.rotated(a, about);
        self.rotation += a;
    }

    pub fn mirror(&mut self, about_x: f64) {
        self.mirrored = !self.mirrored;
        self.rotation = -self.rotation;
        self.offset.x = 2.0 * about_x - self.offset.x;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExplodedPart {
    /// Shared by all the pieces of one explosion.
    pub group: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LibraryLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<PartInfo>,
}

/// A sheet page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    #[serde(default)]
    pub parts: Vec<Part>,
    /// The PCB, if it has been inserted on this page (one per drawing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<Board>,
}

impl Page {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            parts: Vec::new(),
            board: None,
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
}

/// How a drawing was last viewed: the page, zoom and pan, the open panels and
/// the selection. Saved with the drawing so reopening restores the same view.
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
    /// Library folders folded away, by path relative to the library root.
    pub library_collapsed: Vec<String>,
    /// The parts selected on the shown page.
    pub selection: Vec<Uuid>,
}

impl ViewState {
    /// Whether two states describe the same view. Floats are compared with a
    /// tolerance so that rounding does not trigger needless saves.
    pub fn similar(&self, other: &Self) -> bool {
        self.page == other.page
            && self.show_library == other.show_library
            && self.show_inspector == other.show_inspector
            && self.inspector_tab == other.inspector_tab
            && self.library_collapsed == other.library_collapsed
            && self.selection == other.selection
            && (self.zoom - other.zoom).abs() < 1e-4
            && (self.centre[0] - other.centre[0]).abs() < 1e-3
            && (self.centre[1] - other.centre[1]).abs() < 1e-3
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
        }
    }
}

impl Drawing {
    pub fn new_drawing() -> Self {
        Self {
            pages: vec![Page::new("Page 1")],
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

    #[test]
    fn parse_reference_forms() {
        assert_eq!(
            PartInfo::parse_reference("R12"),
            Some(("R".to_string(), Some(12)))
        );
        assert_eq!(
            PartInfo::parse_reference("R?"),
            Some(("R".to_string(), None))
        );
        assert_eq!(
            PartInfo::parse_reference("R"),
            Some(("R".to_string(), None))
        );
        assert_eq!(PartInfo::parse_reference("12"), None);
    }

    #[test]
    fn reference_before_and_after_annotation() {
        let mut info = PartInfo {
            prefix: "Q".to_string(),
            ..PartInfo::default()
        };
        assert_eq!(info.reference(), "Q?");
        info.index = Some(3);
        assert_eq!(info.reference(), "Q3");
    }

    #[test]
    fn enums_keep_their_camel_case_values() {
        let json = serde_json::to_string(&PrimitiveKind::NetLabel).unwrap();
        assert_eq!(json, "\"netLabel\"");
        let back: PrimitiveKind = serde_json::from_str("\"circle3pt\"").unwrap();
        assert_eq!(back, PrimitiveKind::Circle3pt);
        let pin: PinType = serde_json::from_str("\"openCollector\"").unwrap();
        assert_eq!(pin, PinType::OpenCollector);
        let tab: InspectorTab = serde_json::from_str("\"title\"").unwrap();
        assert_eq!(tab, InspectorTab::Title);
    }

    fn view_state() -> ViewState {
        ViewState {
            page: 1,
            centre: [120.5, 80.25],
            zoom: 1.75,
            show_library: true,
            show_inspector: true,
            inspector_tab: InspectorTab::Title,
            library_collapsed: vec!["Connectors".into(), "ICs".into()],
            selection: vec![Uuid::nil()],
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
    }
}
