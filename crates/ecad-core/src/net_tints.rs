//! Net colours: as an option, a net's wires and labels are drawn in a
//! colour that says what it is, so power and signal read at a glance —
//! by class (power, ground, clock and high-speed nets each their own
//! colour, signals in ink), or by rail (each power net a colour of its own,
//! everything else in ink). The app picks the colours; this says which net
//! takes which.

use serde::{Deserialize, Serialize};

use crate::model::Drawing;
use crate::net_props::BaseClass;
use crate::netlist::{ItemRef, Netlist};
use crate::rules::{class_of, guessed_base};

/// How the drawing's nets are coloured.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NetColours {
    /// Every net in ink.
    #[default]
    Off,
    /// Each net by its class.
    ByClass,
    /// Each power net (rail) its own colour.
    ByRail,
}

impl NetColours {
    pub const ALL: [NetColours; 3] = [NetColours::Off, NetColours::ByClass, NetColours::ByRail];

    pub fn name(self) -> &'static str {
        match self {
            NetColours::Off => "Off",
            NetColours::ByClass => "Class",
            NetColours::ByRail => "Rail",
        }
    }

    pub fn is_off(&self) -> bool {
        *self == NetColours::Off
    }
}

/// What colour a net takes.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum NetTint {
    /// Its class's colour (never Signal, which stays in ink).
    Class(BaseClass),
    /// The `n`th rail's colour, power nets counted in name order.
    Rail(usize),
}

/// The tint of each wire and net label that has one, under `mode`.
pub fn net_tints(
    drawing: &Drawing,
    netlist: &Netlist,
    mode: NetColours,
) -> Vec<(ItemRef, NetTint)> {
    if mode.is_off() {
        return Vec::new();
    }
    let bases: Vec<BaseClass> = netlist
        .nets
        .iter()
        .map(|net| class_of(drawing, &net.name, guessed_base(drawing, net)).1)
        .collect();
    // Rails numbered by name, so each keeps its colour as others come and go.
    let mut rails: Vec<&str> = netlist
        .nets
        .iter()
        .zip(&bases)
        .filter(|(_, base)| **base == BaseClass::Power)
        .map(|(net, _)| net.name.as_str())
        .collect();
    rails.sort_unstable();
    rails.dedup();
    let mut out = Vec::new();
    for (net, base) in netlist.nets.iter().zip(&bases) {
        let tint = match mode {
            NetColours::Off => None,
            NetColours::ByClass => (*base != BaseClass::Signal).then_some(NetTint::Class(*base)),
            NetColours::ByRail => (*base == BaseClass::Power)
                .then(|| rails.iter().position(|name| *name == net.name))
                .flatten()
                .map(NetTint::Rail),
        };
        if let Some(tint) = tint {
            out.extend(net.wires.iter().chain(&net.labels).map(|r| (*r, tint)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Pt;
    use crate::model::{NetStyle, Page, Part, Primitive, PrimitiveKind};

    /// A wire along y = `y` with a label `name`, drawn as `style`.
    fn net(y: f64, name: &str, style: Option<NetStyle>) -> Vec<Part> {
        let wire = Primitive::new(PrimitiveKind::Wire, vec![Pt::new(0.0, y), Pt::new(50.0, y)]);
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(50.0, y)]);
        label.text = name.into();
        label.net_style = style;
        vec![Part::new(vec![wire], None), Part::new(vec![label], None)]
    }

    #[test]
    fn nets_are_tinted_by_class_or_rail() {
        let mut parts = net(0.0, "SDA", None);
        parts.extend(net(10.0, "GND", Some(NetStyle::Ground)));
        parts.extend(net(20.0, "+5V", Some(NetStyle::PowerBar)));
        parts.extend(net(30.0, "+3V3", Some(NetStyle::PowerBar)));
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts,
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let netlist = Netlist::new(&drawing);
        assert!(net_tints(&drawing, &netlist, NetColours::Off).is_empty());
        let by_class: Vec<NetTint> = net_tints(&drawing, &netlist, NetColours::ByClass)
            .into_iter()
            .map(|(_, tint)| tint)
            .collect();
        // Two items (a wire and a label) for each of GND, +5V and +3V3.
        assert_eq!(by_class.len(), 6);
        assert!(by_class.contains(&NetTint::Class(BaseClass::Ground)));
        assert!(by_class.contains(&NetTint::Class(BaseClass::Power)));
        let by_rail: Vec<NetTint> = net_tints(&drawing, &netlist, NetColours::ByRail)
            .into_iter()
            .map(|(_, tint)| tint)
            .collect();
        // +3V3 sorts before +5V.
        assert_eq!(by_rail.len(), 4);
        assert!(by_rail.contains(&NetTint::Rail(0)) && by_rail.contains(&NetTint::Rail(1)));
    }
}
