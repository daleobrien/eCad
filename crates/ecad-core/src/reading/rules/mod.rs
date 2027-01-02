//! Board rules worked out from the schematic: each net's track width and
//! clearance, from its class, the current it carries, the voltage on it and
//! the fab's minimums, each with where it came from so the reason can be
//! shown, and either can be set by hand.
//!
//! - **Width from current:** IPC-2221's chart for outer layers, for a 10 °C
//!   rise, in the board's copper weight.
//! - **Clearance from voltage:** IPC-2221's table for uncoated outer layers.
//! - **The fab:** a manufacturer's minimums for the board's layers and
//!   copper (or the board's own), which nothing worked out goes below.

pub(crate) mod ipc;
mod limits;

pub use self::ipc::{clearance_for_voltage, width_for_current, TEMPERATURE_RISE};
pub use self::limits::NetLimits;
pub use crate::fab::{copper_microns, Fab, FabLimits, COPPER_WEIGHTS};
pub(crate) use crate::fab::{new_via, smallest_via, via_drill, OUNCE_MICRONS};

use crate::board::Board;
use crate::model::{Drawing, NetStyle, PinType, PrimitiveKind};
use crate::net_props::{BaseClass, NetProps};
use crate::netlist::Net;
use crate::track_style::Style;

/// Supply nets' tracks are at least this wide, in millimetres.
const SUPPLY_WIDTH: f64 = 0.5;

/// Where a worked-out value came from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The net's class (or the board's own setting, for Signal).
    Class,
    /// The current the net carries.
    Current,
    /// The voltage on the net.
    Voltage,
    /// The fab's minimum.
    Fab,
    /// Set by hand on the net.
    Override,
}

/// A worked-out value and where it came from.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Ruled {
    pub value: f64,
    pub from: Source,
}

impl Ruled {
    /// A short reason: "from 500 mA", "fab minimum"…
    pub fn reason(&self, props: &NetProps, class: &str) -> String {
        match self.from {
            Source::Class => format!("{class} class"),
            Source::Current => props
                .current
                .map(|a| format!("from {}", amps_text(a)))
                .unwrap_or_default(),
            Source::Voltage => props
                .voltage
                .map(|v| format!("from {} V", trim_number(v)))
                .unwrap_or_default(),
            Source::Fab => "fab minimum".to_string(),
            Source::Override => "set by hand".to_string(),
        }
    }
}

/// "500 mA" or "2 A".
pub fn amps_text(amps: f64) -> String {
    if amps < 1.0 {
        format!("{} mA", trim_number(amps * 1000.0))
    } else {
        format!("{} A", trim_number(amps))
    }
}

fn trim_number(x: f64) -> String {
    let text = format!("{x:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A net's rules on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct NetRules {
    /// The class it's under, by name, and what that class is based on.
    pub class: String,
    pub base: BaseClass,
    pub track_width: Ruled,
    pub clearance: Ruled,
    /// How narrow its tracks may be at a tight pad; `None` never narrower.
    pub narrow_ends: Option<NarrowEnds>,
}

/// How narrow a net's tracks may be at a pad too tight for their width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NarrowEnds {
    /// The narrowest, millimetres.
    pub width: f64,
    /// Whether that's enough for what it carries as far as is known: not
    /// for a supply whose current isn't set.
    pub sure: bool,
}

/// The narrowest a track is made at a tight pad, millimetres, where the
/// board's minimum is less (or isn't given).
const NARROWEST: f64 = 0.1;

/// Whether net `name` is called what a supply is ("+5V", "/Power/VBUS"),
/// whatever its class: a KiCad board's classes are all based on Signal.
pub(crate) fn named_as_supply(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    let plain = last.trim_start_matches(['+', '-']);
    matches!(
        crate::pin_table::guess_type(plain),
        PinType::Ground | PinType::Power
    )
}

/// Whether class `name`'s tracks may be narrow at tight pads: as the class
/// says, or its base class, or yes.
pub fn class_narrow_ends(drawing: &Drawing, name: &str) -> bool {
    let base_narrow = |base: BaseClass| {
        let rules = drawing.class_rules.get(&base);
        rules.and_then(|rules| rules.narrow_ends).unwrap_or(true)
    };
    match drawing.net_class(name) {
        Some(own) => own.narrow_ends.unwrap_or_else(|| base_narrow(own.base)),
        None => base_narrow(BaseClass::named(name).unwrap_or_default()),
    }
}

/// The class a net with nothing set takes from what's on it: Ground for a
/// ground symbol or a ground's name, Power for a power symbol or a supply's
/// name, otherwise Signal.
pub fn guessed_base(drawing: &Drawing, net: &Net) -> BaseClass {
    let styles = net.labels.iter().filter_map(|r| {
        drawing
            .pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .find(|part| part.id == r.part)
            .and_then(|part| part.items.get(r.item))
            .filter(|item| item.kind == PrimitiveKind::NetLabel)
            .and_then(|item| item.net_style)
    });
    for style in styles {
        match style {
            NetStyle::Ground | NetStyle::SignalGround | NetStyle::Chassis => {
                return BaseClass::Ground
            }
            NetStyle::PowerBar | NetStyle::PowerArrow => return BaseClass::Power,
            NetStyle::Label => {}
        }
    }
    if !net.is_named {
        return BaseClass::Signal;
    }
    match crate::pin_table::guess_type(&net.name) {
        PinType::Ground => BaseClass::Ground,
        PinType::Power => BaseClass::Power,
        _ => BaseClass::Signal,
    }
}

/// The class net `name` is under (its own, or `guess`), by name, and its
/// base.
pub fn class_of(drawing: &Drawing, name: &str, guess: BaseClass) -> (String, BaseClass) {
    let props = drawing.net_props(name);
    if let Some(class) = props.class.as_deref() {
        if let Some(own) = drawing.net_class(class) {
            return (own.name.clone(), own.base);
        }
        if let Some(base) = BaseClass::named(class) {
            return (base.name().to_string(), base);
        }
    }
    (guess.name().to_string(), guess)
}

/// Class `name`'s track width and clearance on `board`, before a net's own
/// current, voltage or overrides.
pub fn class_values(drawing: &Drawing, board: &Board, name: &str) -> (f64, f64) {
    // A built-in class follows the board's own width and gap (supply nets
    // wider), unless the drawing sets its own.
    let base_values = |base: BaseClass| {
        let width = if base.is_supply() {
            board.track_width.max(SUPPLY_WIDTH)
        } else {
            board.track_width
        };
        let own = drawing.class_rules.get(&base).copied().unwrap_or_default();
        (
            own.track_width.unwrap_or(width),
            own.clearance.unwrap_or(board.clearance),
        )
    };
    if let Some(own) = drawing.net_class(name) {
        let (width, gap) = base_values(own.base);
        return (
            own.track_width.unwrap_or(width),
            own.clearance.unwrap_or(gap),
        );
    }
    base_values(BaseClass::named(name).unwrap_or_default())
}

/// How the new router draws tracks for class `name`: the class's own
/// style, or its base class's, or 45°.
pub fn class_style(drawing: &Drawing, name: &str) -> Style {
    let base_style = |base: BaseClass| {
        drawing
            .class_rules
            .get(&base)
            .and_then(|rules| rules.style)
            .unwrap_or_default()
    };
    match drawing.net_class(name) {
        Some(own) => own.style.unwrap_or_else(|| base_style(own.base)),
        None => base_style(BaseClass::named(name).unwrap_or_default()),
    }
}

/// How the new router draws every class's tracks, when they all agree
/// (`None` when they differ): the board-wide choice.
pub fn board_style(drawing: &Drawing) -> Option<Style> {
    let mut styles = BaseClass::ALL
        .iter()
        .map(|base| class_style(drawing, base.name()))
        .chain(
            drawing
                .net_classes
                .iter()
                .map(|class| class_style(drawing, &class.name)),
        );
    let first = styles.next()?;
    styles.all(|style| style == first).then_some(first)
}

/// Draw every class's tracks in `style`: each built-in class set to it, and
/// the drawing's own classes following their base. Whether anything changed.
pub fn set_board_style(drawing: &mut Drawing, style: Style) -> bool {
    let mut changed = false;
    for base in BaseClass::ALL {
        let mut rules = drawing.class_rules.get(&base).copied().unwrap_or_default();
        rules.style = (style != Style::default()).then_some(style);
        changed |= drawing.set_class_rules(base, rules);
    }
    for class in &mut drawing.net_classes {
        changed |= class.style.take().is_some();
    }
    changed
}

/// How the new router draws tracks for net `name` (`guess` is the class it
/// takes if none is set).
pub fn net_style(drawing: &Drawing, name: &str, guess: BaseClass) -> Style {
    class_style(drawing, &class_of(drawing, name, guess).0)
}

/// Net `name`'s rules on `board`. `guess` is the class it takes if none is
/// set (see [`guessed_base`]).
pub fn net_rules(drawing: &Drawing, board: &Board, name: &str, guess: BaseClass) -> NetRules {
    let props = drawing.net_props(name);
    let (class, base) = class_of(drawing, name, guess);
    let (class_width, class_gap) = class_values(drawing, board, &class);
    let limits = board.limits();
    let pick = |class_value: f64, worked: Option<(f64, Source)>, least: f64, set: Option<f64>| {
        if let Some(value) = set {
            return Ruled {
                value,
                from: Source::Override,
            };
        }
        let mut ruled = Ruled {
            value: class_value,
            from: Source::Class,
        };
        if let Some((value, from)) = worked.filter(|(value, _)| *value > ruled.value + 1e-9) {
            ruled = Ruled { value, from };
        }
        if ruled.value < least - 1e-9 {
            ruled = Ruled {
                value: least,
                from: Source::Fab,
            };
        }
        ruled
    };
    let from_current = props.current.map(|amps| {
        (
            width_for_current(amps, board.copper_ounces()),
            Source::Current,
        )
    });
    let from_voltage = props
        .voltage
        .map(|volts| (clearance_for_voltage(volts), Source::Voltage));
    let track_width = pick(class_width, from_current, limits.track, props.track_width);
    let may = props
        .narrow_ends
        .unwrap_or_else(|| class_narrow_ends(drawing, &class));
    let carries = from_current.map_or(0.0, |(width, _)| width);
    // A pair's width is what its impedance is worked out from.
    let narrow_ends = (may && props.pair_with.is_none())
        .then_some(NarrowEnds {
            width: limits.track.max(NARROWEST).max(carries),
            sure: props.current.is_some() || !(base.is_supply() || named_as_supply(name)),
        })
        .filter(|narrow| narrow.width < track_width.value - 1e-6);
    NetRules {
        narrow_ends,
        class,
        base,
        track_width,
        clearance: pick(class_gap, from_voltage, limits.gap, props.clearance),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_props::{ClassPick, NetClass};

    #[test]
    fn a_class_sets_how_the_new_router_draws() {
        let mut drawing = Drawing::new_drawing();
        assert_eq!(class_style(&drawing, "Signal"), Style::Diagonal);
        drawing.set_class_rules(
            BaseClass::Clock,
            crate::net_props::ClassRules {
                style: Some(Style::AnyAngle),
                ..Default::default()
            },
        );
        assert_eq!(class_style(&drawing, "Clock"), Style::AnyAngle);
        // A class of the drawing's own follows its base, unless it says.
        let name = drawing.add_net_class(BaseClass::Clock);
        assert_eq!(class_style(&drawing, &name), Style::AnyAngle);
        drawing.net_classes[0].style = Some(Style::Diagonal);
        assert_eq!(class_style(&drawing, &name), Style::Diagonal);
    }

    #[test]
    fn the_board_style_sets_every_class_at_once() {
        let mut drawing = Drawing::new_drawing();
        let own = drawing.add_net_class(BaseClass::Power);
        assert_eq!(board_style(&drawing), Some(Style::Diagonal));
        drawing.net_classes[0].style = Some(Style::AnyAngle);
        assert_eq!(board_style(&drawing), None);
        assert!(set_board_style(&mut drawing, Style::AnyAngle));
        assert_eq!(board_style(&drawing), Some(Style::AnyAngle));
        assert_eq!(class_style(&drawing, &own), Style::AnyAngle);
        assert!(set_board_style(&mut drawing, Style::Diagonal));
        assert!(!set_board_style(&mut drawing, Style::Diagonal));
        assert_eq!(board_style(&drawing), Some(Style::Diagonal));
        // Back to 45° saves nothing.
        assert!(drawing.class_rules.is_empty());
        assert!(drawing.net_classes[0].style.is_none());
    }

    #[test]
    fn a_net_takes_the_widest_reason_and_says_which() {
        let mut drawing = Drawing::new_drawing();
        let board = Board::default();
        // Nothing set: the Signal class, from the board's own settings.
        let plain = net_rules(&drawing, &board, "SDA", BaseClass::Signal);
        assert_eq!(plain.class, "Signal");
        assert_eq!(plain.track_width.value, board.track_width);
        assert_eq!(plain.track_width.from, Source::Class);
        // A supply guessed from a symbol is at least half a millimetre.
        let supply = net_rules(&drawing, &board, "+3V3", BaseClass::Power);
        assert_eq!(supply.track_width.value, SUPPLY_WIDTH);
        // 2 A outgrows the Power class; 60 V widens the gap.
        drawing.set_net_props(
            "VBUS",
            NetProps {
                current: Some(2.0),
                voltage: Some(60.0),
                ..NetProps::default()
            },
        );
        let vbus = net_rules(&drawing, &board, "VBUS", BaseClass::Power);
        assert_eq!(vbus.track_width.from, Source::Current);
        assert!(vbus.track_width.value > 0.6);
        assert_eq!(vbus.clearance.value, 0.6);
        assert_eq!(vbus.clearance.from, Source::Voltage);
        // Set by hand wins.
        let mut props = drawing.net_props("VBUS");
        props.track_width = Some(1.5);
        drawing.set_net_props("VBUS", props.clone());
        let set = net_rules(&drawing, &board, "VBUS", BaseClass::Power);
        assert_eq!(set.track_width.from, Source::Override);
        assert_eq!(set.track_width.reason(&props, &set.class), "set by hand");
    }

    #[test]
    fn a_built_in_class_can_have_its_own_width() {
        let mut drawing = Drawing::new_drawing();
        let board = Board::default();
        drawing.set_class_rules(
            BaseClass::Power,
            crate::net_props::ClassRules {
                track_width: Some(0.8),
                ..Default::default()
            },
        );
        let rules = net_rules(&drawing, &board, "+5V", BaseClass::Power);
        assert_eq!(rules.track_width.value, 0.8);
        assert_eq!(rules.clearance.value, board.clearance);
        // A class of the drawing's own based on Power follows it.
        let name = drawing.add_net_class(BaseClass::Power);
        assert_eq!(class_values(&drawing, &board, &name).0, 0.8);
    }

    #[test]
    fn a_net_or_its_class_says_whether_its_ends_may_be_narrow() {
        let mut drawing = Drawing::new_drawing();
        let board = Board::default();
        let ends = |drawing: &Drawing, name: &str, guess| {
            net_rules(drawing, &board, name, guess).narrow_ends
        };
        let least = board.limits().track.max(NARROWEST);
        let signal = ends(&drawing, "SDA", BaseClass::Signal).unwrap();
        assert_eq!((signal.width, signal.sure), (least, true));
        // A supply may too, but nothing says it's enough until its current
        // is set; then it's never narrower than that needs.
        assert!(!ends(&drawing, "+5V", BaseClass::Power).unwrap().sure);
        let props = NetProps {
            current: Some(1.0),
            track_width: Some(2.0),
            ..NetProps::default()
        };
        drawing.set_net_props("+5V", props);
        let supply = ends(&drawing, "+5V", BaseClass::Power).unwrap();
        assert!(supply.sure && supply.width > least);
        assert_eq!(supply.width, width_for_current(1.0, board.copper_ounces()));
        // A class says no for its nets, a class based on it follows, and a
        // net's own word wins.
        assert!(drawing.set_class_narrow_ends(ClassPick::Base(BaseClass::Power), Some(false)));
        assert_eq!(ends(&drawing, "+5V", BaseClass::Power), None);
        let own = drawing.add_net_class(BaseClass::Power);
        assert!(!class_narrow_ends(&drawing, &own));
        assert!(drawing.set_class_narrow_ends(ClassPick::Own(0), Some(true)));
        assert!(class_narrow_ends(&drawing, &own));
        let props = NetProps {
            narrow_ends: Some(true),
            ..NetProps::default()
        };
        drawing.set_net_props("+3V3", props);
        assert!(ends(&drawing, "+3V3", BaseClass::Power).is_some());
        // Back to the default saves nothing.
        assert!(drawing.set_class_narrow_ends(ClassPick::Base(BaseClass::Power), None));
        assert!(drawing.class_rules.is_empty());
    }

    #[test]
    fn own_classes_and_the_fab_bound_the_values() {
        let mut drawing = Drawing::new_drawing();
        drawing.net_classes.push(NetClass {
            name: "Fine".into(),
            base: BaseClass::Signal,
            track_width: Some(0.05),
            ..NetClass::default()
        });
        drawing.set_net_props(
            "CLK",
            NetProps {
                class: Some("fine".into()),
                ..NetProps::default()
            },
        );
        let board = Board::default();
        let rules = net_rules(&drawing, &board, "CLK", BaseClass::Signal);
        assert_eq!(rules.class, "Fine");
        // 0.05 mm is below JLCPCB's 0.1 (two layers, 1 oz): the fab's
        // minimum it is.
        assert_eq!(rules.track_width.value, 0.1);
        assert_eq!(rules.track_width.from, Source::Fab);
        assert_eq!(board.copper_ounces(), 1.0);
        assert_eq!(amps_text(0.5), "500 mA");
        assert_eq!(amps_text(2.0), "2 A");
    }
}
