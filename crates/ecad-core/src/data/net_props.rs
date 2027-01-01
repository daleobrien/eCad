//! Net properties: what the schematic says about a net — its class, the
//! current it carries and the voltage on it, how soon to route it, which net
//! it pairs with (and how far from it) and how long it may (and must) be — stored with the drawing by net
//! name. The board's rules for each net are worked out from them (see
//! [`crate::rules`]).
//!
//! Every net has a class. The built-in ones (Signal, Power, Ground, Clock,
//! High-speed) say what the net is; a drawing can add its own, each based
//! on a built-in one and changing some of its rules ("Motor", based on
//! Power, with wider tracks). A net with no class set takes one from what's
//! on it: a ground symbol makes it Ground, a power symbol Power.
//!
//! The app and the server both change them through here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::Drawing;

/// The built-in classes: what a net is.
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum BaseClass {
    #[default]
    Signal,
    Power,
    Ground,
    Clock,
    HighSpeed,
}

impl BaseClass {
    pub const ALL: [BaseClass; 5] = [
        BaseClass::Signal,
        BaseClass::Power,
        BaseClass::Ground,
        BaseClass::Clock,
        BaseClass::HighSpeed,
    ];

    /// The class's name, as a net's class is stored and shown.
    pub fn name(self) -> &'static str {
        match self {
            BaseClass::Signal => "Signal",
            BaseClass::Power => "Power",
            BaseClass::Ground => "Ground",
            BaseClass::Clock => "Clock",
            BaseClass::HighSpeed => "High-speed",
        }
    }

    /// A short name, for where there is little room.
    pub fn short(self) -> &'static str {
        match self {
            BaseClass::HighSpeed => "HS",
            other => other.name(),
        }
    }

    /// Three letters or fewer, for a row of choices: Sig, Pwr, Gnd, Clk, HS.
    pub fn abbreviation(self) -> &'static str {
        match self {
            BaseClass::Signal => "Sig",
            BaseClass::Power => "Pwr",
            BaseClass::Ground => "Gnd",
            BaseClass::Clock => "Clk",
            BaseClass::HighSpeed => "HS",
        }
    }

    /// The built-in class called `name` (case ignored).
    pub fn named(name: &str) -> Option<BaseClass> {
        let name = name.trim();
        BaseClass::ALL
            .into_iter()
            .find(|class| class.name().eq_ignore_ascii_case(name))
    }

    /// Whether nets of this class carry supply current, so want wide tracks
    /// and go first.
    pub fn is_supply(self) -> bool {
        matches!(self, BaseClass::Power | BaseClass::Ground)
    }
}

/// A built-in class's own track width and gap, replacing what it takes from
/// the board, and how its tracks are laid.
#[derive(Copy, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    /// How the new router draws its tracks (45°, 90° or any angle); `None` is 45°.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::track_style::Style>,
    /// Whether its tracks may be narrow at a pad too tight for them
    /// (`engine::neck`); `None` is yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub narrow_ends: Option<bool>,
}

impl ClassRules {
    pub fn is_empty(&self) -> bool {
        *self == ClassRules::default()
    }
}

/// A class of the drawing's own: a built-in class with some of its rules
/// changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetClass {
    pub name: String,
    pub base: BaseClass,
    /// Track width in board millimetres; `None` keeps the base class's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_width: Option<f64>,
    /// Least gap to other nets' copper; `None` keeps the base class's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    /// How the new router draws its tracks; `None` keeps the base class's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::track_style::Style>,
    /// Whether its tracks may be narrow at a pad too tight for them
    /// (`engine::neck`); `None` keeps the base class's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub narrow_ends: Option<bool>,
}

/// A net class: a built-in one, or the drawing's own by index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassPick {
    Base(BaseClass),
    Own(usize),
}

/// A number a class sets for its nets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassValue {
    TrackWidth,
    Clearance,
}

/// How soon a net is routed.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    First,
}

impl Priority {
    pub const ALL: [Priority; 3] = [Priority::Low, Priority::Normal, Priority::First];

    pub fn name(self) -> &'static str {
        match self {
            Priority::Low => "Low",
            Priority::Normal => "Normal",
            Priority::First => "First",
        }
    }

    fn is_normal(&self) -> bool {
        *self == Priority::Normal
    }
}

/// What the schematic says about one net. Everything is optional.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetProps {
    /// A built-in class's name or one of the drawing's own; `None` to take
    /// one from what's on the net.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The most current the net carries, in amps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    /// The most voltage on the net, in volts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voltage: Option<f64>,
    #[serde(skip_serializing_if = "Priority::is_normal")]
    pub priority: Priority,
    /// The other net of a differential pair.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair_with: Option<String>,
    /// The gap between this net's copper and its partner's, in board
    /// millimetres, over the nets' clearance (either side's will do; with
    /// both, the wider).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair_gap: Option<f64>,
    /// The longest the net's routing may be, in board millimetres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// The shortest it should be, in board millimetres (meanders make up
    /// the rest).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_length: Option<f64>,
    /// A track width set by hand, over what's worked out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_width: Option<f64>,
    /// A clearance set by hand, over what's worked out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    /// Whether its tracks may be narrow at a pad too tight for them
    /// (`engine::neck`); `None` follows its class.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub narrow_ends: Option<bool>,
}

impl NetProps {
    pub fn is_empty(&self) -> bool {
        *self == NetProps::default()
    }
}

/// The drawing's net properties, by net name.
pub type NetPropsTable = BTreeMap<String, NetProps>;

impl Drawing {
    /// The properties set on net `name` (none set reads as the defaults).
    pub fn net_props(&self, name: &str) -> NetProps {
        self.nets.get(name).cloned().unwrap_or_default()
    }

    /// Set net `name`'s properties, forgetting them when they're all
    /// defaults. Returns whether anything changed.
    pub fn set_net_props(&mut self, name: &str, props: NetProps) -> bool {
        if self.net_props(name) == props {
            return false;
        }
        if props.is_empty() {
            self.nets.remove(name);
        } else {
            self.nets.insert(name.to_string(), props);
        }
        true
    }

    /// Net `from` was renamed `to` (every label on it): its properties go
    /// with it, unless `to` already has some. Nets that pair with it follow.
    pub fn rename_net_props(&mut self, from: &str, to: &str) {
        if from == to || self.nets.contains_key(to) {
            return;
        }
        if let Some(props) = self.nets.remove(from) {
            self.nets.insert(to.to_string(), props);
        }
        for props in self.nets.values_mut() {
            if props.pair_with.as_deref() == Some(from) {
                props.pair_with = Some(to.to_string());
            }
        }
    }

    /// Set built-in class `base`'s own track width and gap, forgetting them
    /// when neither is set. Returns whether anything changed.
    pub fn set_class_rules(&mut self, base: BaseClass, rules: ClassRules) -> bool {
        if self.class_rules.get(&base).copied().unwrap_or_default() == rules {
            return false;
        }
        if rules.is_empty() {
            self.class_rules.remove(&base);
        } else {
            self.class_rules.insert(base, rules);
        }
        true
    }

    /// Set whether class `pick`'s tracks may be narrow at tight pads, or
    /// with `None` go back to yes (a built-in class) or its base's (the
    /// drawing's own). Returns whether anything changed.
    pub fn set_class_narrow_ends(&mut self, pick: ClassPick, to: Option<bool>) -> bool {
        match pick {
            ClassPick::Base(base) => {
                let mut rules = self.class_rules.get(&base).copied().unwrap_or_default();
                rules.narrow_ends = to;
                self.set_class_rules(base, rules)
            }
            ClassPick::Own(index) => self
                .net_classes
                .get_mut(index)
                .is_some_and(|class| std::mem::replace(&mut class.narrow_ends, to) != to),
        }
    }

    /// Add a class of the drawing's own, based on `base`, named Class 1,
    /// Class 2…; returns its name.
    pub fn add_net_class(&mut self, base: BaseClass) -> String {
        let name = (1..)
            .map(|n| format!("Class {n}"))
            .find(|name| self.net_class(name).is_none())
            .unwrap_or_default();
        self.net_classes.push(NetClass {
            name: name.clone(),
            base,
            ..NetClass::default()
        });
        name
    }

    /// The drawing's own class called `name` (case ignored).
    pub fn net_class(&self, name: &str) -> Option<&NetClass> {
        let name = name.trim();
        self.net_classes
            .iter()
            .find(|class| class.name.eq_ignore_ascii_case(name))
    }

    /// The class called `name` (case ignored): the drawing's own, else a
    /// built-in one, as [`crate::rules::class_of`] looks.
    pub fn class_pick(&self, name: &str) -> Option<ClassPick> {
        let named = |class: &NetClass| class.name.eq_ignore_ascii_case(name.trim());
        self.net_classes
            .iter()
            .position(named)
            .map(ClassPick::Own)
            .or_else(|| BaseClass::named(name).map(ClassPick::Base))
    }

    /// Class `pick` as a net stores it. The class it would take anyway
    /// (`guess`) is stored as nothing.
    pub fn stored_class(&self, pick: ClassPick, guess: BaseClass) -> Option<String> {
        match pick {
            ClassPick::Base(base) if base == guess => None,
            ClassPick::Base(base) => Some(base.name().to_string()),
            ClassPick::Own(index) => self.net_classes.get(index).map(|class| class.name.clone()),
        }
    }

    /// Set a class's own `value` to `to`, or with `None` go back to
    /// following the board (a built-in class) or its base (the drawing's
    /// own). Returns whether anything changed.
    pub fn set_class_value(&mut self, pick: ClassPick, value: ClassValue, to: Option<f64>) -> bool {
        match pick {
            ClassPick::Base(base) => {
                let mut rules = self.class_rules.get(&base).copied().unwrap_or_default();
                match value {
                    ClassValue::TrackWidth => rules.track_width = to,
                    ClassValue::Clearance => rules.clearance = to,
                }
                self.set_class_rules(base, rules)
            }
            ClassPick::Own(index) => {
                let Some(class) = self.net_classes.get_mut(index) else {
                    return false;
                };
                let slot = match value {
                    ClassValue::TrackWidth => &mut class.track_width,
                    ClassValue::Clearance => &mut class.clearance,
                };
                let changed = *slot != to;
                *slot = to;
                changed
            }
        }
    }

    /// Whether a net label named `name` is still on any sheet.
    pub fn has_net_label(&self, name: &str) -> bool {
        self.pages
            .iter()
            .flat_map(|page| page.parts.iter())
            .flat_map(|part| part.items.iter())
            .any(|item| {
                item.kind == crate::model::PrimitiveKind::NetLabel && item.text.trim() == name
            })
    }

    /// A net name no label uses yet and no properties are stored under:
    /// NET1, NET2…
    pub fn free_net_name(&self) -> String {
        (1..)
            .map(|n| format!("NET{n}"))
            .find(|name| !self.has_net_label(name) && !self.nets.contains_key(name))
            .unwrap_or_default()
    }
}

/// A typed amount in `unit` (`"a"`, `"v"` or `"mm"`, lower case): "500 mA",
/// "0.5", "3.3 V", "12 mm", "1.5k". `Some(None)` for nothing typed (or
/// "none", "any"); `None` if it can't be read.
pub fn parse_amount(text: &str, unit: &str) -> Option<Option<f64>> {
    let t: String = text
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if t.is_empty() || matches!(t.as_str(), "—" | "-" | "none" | "any") {
        return Some(None);
    }
    let t = t.strip_suffix(unit).unwrap_or(&t);
    let (t, scale) = if unit == "mm" {
        (t, 1.0)
    } else if let Some(rest) = t.strip_suffix('m') {
        (rest, 1e-3)
    } else if let Some(rest) = t.strip_suffix('k') {
        (rest, 1e3)
    } else if let Some(rest) = t.strip_suffix(['u', 'µ']) {
        (rest, 1e-6)
    } else {
        (t, 1.0)
    };
    let value = t
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)?;
    Some(Some(value * scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_classes_values_are_set_whichever_kind_it_is() {
        let mut drawing = Drawing::new_drawing();
        let own = drawing.add_net_class(BaseClass::Power);
        let own = drawing.class_pick(&own.to_uppercase()).unwrap();
        assert_eq!(own, ClassPick::Own(0));
        let power = drawing.class_pick("power").unwrap();
        assert_eq!(power, ClassPick::Base(BaseClass::Power));
        assert_eq!(drawing.class_pick("Motor"), None);
        for (pick, width) in [(own, 1.2), (power, 0.8)] {
            assert!(drawing.set_class_value(pick, ClassValue::TrackWidth, Some(width)));
            assert!(!drawing.set_class_value(pick, ClassValue::TrackWidth, Some(width)));
            assert!(drawing.set_class_value(pick, ClassValue::Clearance, Some(0.3)));
        }
        let rules = drawing.class_rules[&BaseClass::Power];
        assert_eq!((rules.track_width, rules.clearance), (Some(0.8), Some(0.3)));
        assert_eq!(drawing.net_classes[0].track_width, Some(1.2));
        assert!(drawing.set_class_value(power, ClassValue::TrackWidth, None));
        assert!(drawing.set_class_value(power, ClassValue::Clearance, None));
        assert!(drawing.class_rules.is_empty());
        let gone = ClassPick::Own(1);
        assert!(!drawing.set_class_value(gone, ClassValue::Clearance, Some(1.0)));
    }

    #[test]
    fn the_guessed_class_is_stored_as_nothing() {
        let mut drawing = Drawing::new_drawing();
        let own = drawing.add_net_class(BaseClass::Power);
        let ground = ClassPick::Base(BaseClass::Ground);
        assert_eq!(drawing.stored_class(ground, BaseClass::Ground), None);
        let stored = drawing.stored_class(ground, BaseClass::Signal);
        assert_eq!(stored.as_deref(), Some("Ground"));
        let stored = drawing.stored_class(ClassPick::Own(0), BaseClass::Power);
        assert_eq!(stored, Some(own));
    }

    #[test]
    fn properties_save_only_what_is_set() {
        let mut drawing = Drawing::new_drawing();
        assert!(!drawing.set_net_props("SDA", NetProps::default()));
        let props = NetProps {
            current: Some(0.5),
            class: Some("Power".into()),
            ..NetProps::default()
        };
        assert!(drawing.set_net_props("+3V3", props.clone()));
        let json = serde_json::to_string(&drawing.nets).unwrap();
        assert_eq!(json, r#"{"+3V3":{"class":"Power","current":0.5}}"#);
        let back: NetPropsTable = serde_json::from_str(&json).unwrap();
        assert_eq!(back["+3V3"], props);
        // Back to the defaults: forgotten.
        assert!(drawing.set_net_props("+3V3", NetProps::default()));
        assert!(drawing.nets.is_empty());
    }

    #[test]
    fn renaming_a_net_takes_its_properties_and_pair() {
        let mut drawing = Drawing::new_drawing();
        let pair = |other: &str| NetProps {
            pair_with: Some(other.into()),
            ..NetProps::default()
        };
        drawing.set_net_props("D+", pair("D-"));
        drawing.set_net_props("D-", pair("D+"));
        drawing.rename_net_props("D+", "USB_P");
        assert_eq!(drawing.net_props("USB_P"), pair("D-"));
        assert_eq!(drawing.net_props("D-"), pair("USB_P"));
        assert!(drawing.net_props("D+").is_empty());
        assert_eq!(BaseClass::named("high-speed"), Some(BaseClass::HighSpeed));
        assert_eq!(drawing.free_net_name(), "NET1");
    }

    #[test]
    fn amounts_read_with_or_without_units() {
        assert_eq!(parse_amount("500 mA", "a"), Some(Some(0.5)));
        assert_eq!(parse_amount("2", "a"), Some(Some(2.0)));
        assert_eq!(parse_amount("3.3 V", "v"), Some(Some(3.3)));
        assert_eq!(parse_amount("12 mm", "mm"), Some(Some(12.0)));
        assert_eq!(parse_amount("", "a"), Some(None));
        assert_eq!(parse_amount("lots", "a"), None);
    }

    #[test]
    fn built_in_classes_take_their_own_rules() {
        let mut drawing = Drawing::new_drawing();
        let wide = ClassRules {
            track_width: Some(0.8),
            ..ClassRules::default()
        };
        assert!(drawing.set_class_rules(BaseClass::Power, wide));
        let json = serde_json::to_string(&drawing.class_rules).unwrap();
        assert_eq!(json, r#"{"power":{"track_width":0.8}}"#);
        assert!(drawing.set_class_rules(BaseClass::Power, ClassRules::default()));
        assert!(drawing.class_rules.is_empty());
        assert_eq!(drawing.add_net_class(BaseClass::Power), "Class 1");
        assert_eq!(drawing.add_net_class(BaseClass::Signal), "Class 2");
        assert_eq!(drawing.net_class("class 1").unwrap().base, BaseClass::Power);
    }
}
