//! One drawn item ([`Primitive`]) and the small enums that describe it: its
//! kind, a net label's symbol, a field label and a pin's electrical type.

use super::*;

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
    /// Pin number hidden on the sheet (it still appears in the pin table).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_hidden: Option<bool>,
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
    /// A power pin's current: what the part draws through it, in amps, for
    /// a part on more than one rail (see [`crate::rails`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    /// A wire eCad laid from pin to pin (see [`crate::wire_route`]): laid
    /// again when its parts move. Shaping it by hand clears this, pinning
    /// it where it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub laid: bool,
    /// Fields from a newer eCad that this one doesn't know, kept so that
    /// saving doesn't lose them.
    #[serde(flatten)]
    pub extra: crate::model::Extra,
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
            number_hidden: None,
            net_style: None,
            no_connect: None,
            line_style: LineStyle::Solid,
            hidden: None,
            current: None,
            laid: false,
            extra: Default::default(),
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
    /// A bus: a thick line carrying a set of nets, named by its text
    /// (`D[0..7]`, `SDA, SCL`; see [`crate::bus`]). It joins nothing
    /// itself: its members leave it on wires named for them.
    Bus,
}

impl PrimitiveKind {
    pub const ALL: [PrimitiveKind; 12] = [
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
        PrimitiveKind::Bus,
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
            PrimitiveKind::Bus => "Bus",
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
    /// A power pin for the supply's 0 V side (GND, VSS).
    Ground,
    OpenCollector,
    NoConnect,
}

impl PinType {
    pub const ALL: [PinType; 8] = [
        PinType::Passive,
        PinType::Input,
        PinType::Output,
        PinType::Bidirectional,
        PinType::Power,
        PinType::Ground,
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
            PinType::Ground => "Ground",
            PinType::OpenCollector => "Open Collector",
            PinType::NoConnect => "Not Connected",
        }
    }

    /// A short name, for where there is little room: "I/O", "In", "Out"…
    pub fn short(self) -> &'static str {
        match self {
            PinType::Passive => "Passive",
            PinType::Input => "In",
            PinType::Output => "Out",
            PinType::Bidirectional => "I/O",
            PinType::Power => "Power",
            PinType::Ground => "GND",
            PinType::OpenCollector => "OC",
            PinType::NoConnect => "NC",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_keep_their_camel_case_values() {
        let json = serde_json::to_string(&PrimitiveKind::NetLabel).unwrap();
        assert_eq!(json, "\"netLabel\"");
        let back: PrimitiveKind = serde_json::from_str("\"circle3pt\"").unwrap();
        assert_eq!(back, PrimitiveKind::Circle3pt);
        let pin: PinType = serde_json::from_str("\"openCollector\"").unwrap();
        assert_eq!(pin, PinType::OpenCollector);
        let ground = serde_json::to_string(&PinType::Ground).unwrap();
        assert_eq!(ground, "\"ground\"");
        let tab: InspectorTab = serde_json::from_str("\"title\"").unwrap();
        assert_eq!(tab, InspectorTab::Title);
    }
}
