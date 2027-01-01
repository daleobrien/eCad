//! How a physical part meets a rail: whether it's the rail's source or one
//! of its loads, and what it draws there or can give.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::geometry::Pt;
use crate::model::{Drawing, PartInfo, PinType, Primitive, PrimitiveKind};
use crate::net_props::parse_amount;
use crate::netlist::{ItemRef, Netlist};
use crate::units::{group_id, members};

/// The field a part says what it draws in.
pub const DRAW_FIELD: &str = "Current";
/// The field a part says what it can supply in.
pub const SUPPLY_FIELD: &str = "Output current";

/// Other names for [`DRAW_FIELD`], lower case (as KiCad libraries write
/// them).
const DRAW_FIELDS: [&str; 6] = [
    "current",
    "supply current",
    "quiescent current",
    "icc",
    "idd",
    "iq",
];
/// Other names for [`SUPPLY_FIELD`], lower case.
const SUPPLY_FIELDS: [&str; 4] = [
    "output current",
    "max current",
    "max output current",
    "current limit",
];
/// Reference prefixes of parts that bring power in.
const SUPPLY_PREFIXES: [&str; 4] = ["J", "P", "CN", "BT"];

/// One physical part (every unit of it) and the net each of its pins is on.
pub(super) struct Physical<'a> {
    pub part: Uuid,
    pub page: usize,
    pub at: Pt,
    pub info: &'a PartInfo,
    pub pins: Vec<(Option<usize>, &'a Primitive)>,
}

impl<'a> Physical<'a> {
    /// The physical part that the pin `pin` is on.
    pub fn of(drawing: &'a Drawing, netlist: &Netlist, pin: ItemRef) -> Option<Physical<'a>> {
        let (page, part) = drawing.pages.iter().enumerate().find_map(|(page, sheet)| {
            Some((page, sheet.parts.iter().find(|p| p.id == pin.part)?))
        })?;
        let info = part.info.as_ref()?;
        let mut pins = Vec::new();
        for unit in members(drawing, group_id(part)) {
            for (item, primitive) in unit.items.iter().enumerate() {
                if primitive.kind == PrimitiveKind::Pin {
                    let at = ItemRef {
                        part: unit.id,
                        item,
                    };
                    pins.push((netlist.net_of.get(&at).copied(), primitive));
                }
            }
        }
        Some(Physical {
            part: part.id,
            page,
            at: part.reference_point(),
            info,
            pins,
        })
    }

    /// The pins that give power out: outputs, or named OUT, VOUT or VO.
    fn gives(pin: &Primitive) -> bool {
        let name = pin.text.trim().to_uppercase();
        pin.pin_type == Some(PinType::Output) || matches!(name.as_str(), "OUT" | "VOUT" | "VO")
    }

    /// The pins that take power in: power pins that don't give it out.
    fn takes(pin: &Primitive) -> bool {
        pin.pin_type == Some(PinType::Power) && !Physical::gives(pin)
    }

    /// Whether it gives power out onto `net`.
    pub fn gives_on(&self, net: usize) -> bool {
        self.pins
            .iter()
            .any(|(on, pin)| *on == Some(net) && Physical::gives(pin))
    }

    /// Whether it takes power from `net`.
    pub fn takes_on(&self, net: usize) -> bool {
        self.pins
            .iter()
            .any(|(on, pin)| *on == Some(net) && Physical::takes(pin))
    }

    /// Whether it's `net`'s source: it gives power onto it, or, taking none
    /// from it, it says what it can supply or brings power in.
    pub fn is_source(&self, net: usize) -> bool {
        let supply = SUPPLY_PREFIXES
            .iter()
            .any(|prefix| self.info.prefix.eq_ignore_ascii_case(prefix));
        self.gives_on(net) || (!self.takes_on(net) && (self.limit().is_some() || supply))
    }

    /// What it can supply, in amps, if it says.
    pub fn limit(&self) -> Option<f64> {
        field_amps(self.info, &SUPPLY_FIELDS)
    }

    /// The other nets it gives power onto (a regulator's output, seen from
    /// its input).
    pub fn outputs_besides(&self, net: usize) -> BTreeSet<usize> {
        self.pins
            .iter()
            .filter(|(on, pin)| on.is_some_and(|on| on != net) && Physical::gives(pin))
            .filter_map(|(on, _)| *on)
            .collect()
    }

    /// What it draws from `net` itself, in amps, and whether that's an
    /// estimate: what its pins on the net say, if any pin says; otherwise
    /// its Current field, shared evenly between the rails it takes power
    /// from. `None` if it doesn't say.
    pub fn own_draw(&self, net: usize) -> Option<(f64, bool)> {
        if self.pins.iter().any(|(_, pin)| pin.current.is_some()) {
            let amps = self
                .pins
                .iter()
                .filter(|(on, pin)| *on == Some(net) && Physical::takes(pin))
                .filter_map(|(_, pin)| pin.current)
                .sum();
            return Some((amps, false));
        }
        let draw = field_amps(self.info, &DRAW_FIELDS)?;
        let rails: BTreeSet<usize> = self
            .pins
            .iter()
            .filter(|(_, pin)| Physical::takes(pin))
            .filter_map(|(on, _)| *on)
            .collect();
        let shared = rails.len().max(1);
        Some((draw / shared as f64, shared > 1))
    }
}

/// The amps in the first of `info`'s fields named one of `names` (case
/// ignored) that reads as an amount.
fn field_amps(info: &PartInfo, names: &[&str]) -> Option<f64> {
    info.fields
        .iter()
        .filter(|field| names.contains(&field.name.trim().to_lowercase().as_str()))
        .find_map(|field| parse_amount(&field.value, "a").flatten())
}

/// A voltage written in a net's name: +3V3 is 3.3, 5V is 5, VCC_1V8 is
/// 1.8, +12V is 12. `None` if there isn't one.
pub fn voltage_in_name(name: &str) -> Option<f64> {
    let upper = name.to_uppercase();
    let chars: Vec<char> = upper.chars().collect();
    for (at, &c) in chars.iter().enumerate() {
        // A V with digits before it: the volts, and any after it, the
        // decimals ("3V3").
        if c != 'V' || at == 0 || !chars[at - 1].is_ascii_digit() {
            continue;
        }
        let start = (0..at)
            .rev()
            .take_while(|&i| chars[i].is_ascii_digit() || chars[i] == '.')
            .last()?;
        let whole: String = chars[start..at].iter().collect();
        let decimals: String = chars[at + 1..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let text = if decimals.is_empty() || whole.contains('.') {
            whole
        } else {
            format!("{whole}.{decimals}")
        };
        if let Ok(volts) = text.parse::<f64>() {
            return Some(volts);
        }
    }
    None
}
