//! Changing a net from its card (see `net_card`): its name, its class and
//! priority, and the values typed in. Properties are kept by net name (see
//! [`ecad_core::net_props`]): giving an unnamed net a property names it
//! first, with a net label NET1, NET2… on the wire's end, and renaming a net
//! renames its labels and keeps its properties.

use super::*;
use ecad_core::net_props::{BaseClass, NetProps, Priority};
use ecad_core::rules::{amps_text, guessed_base};
use ecad_core::Board;

/// The class picked in the net card: a built-in one, or the drawing's own
/// by index.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum ClassPick {
    Base(BaseClass),
    Own(usize),
}

/// What the card shows about one net.
pub(super) struct NetView {
    pub(super) name: String,
    pub(super) named: bool,
    pub(super) pins: Vec<String>,
    pub(super) guess: BaseClass,
}

impl SheetView {
    /// The net through wire or label `part` (a single-item part).
    pub(super) fn net_view(&self, part: Uuid) -> Option<NetView> {
        let netlist = Netlist::new(&self.drawing);
        let index = *netlist.net_of.get(&ItemRef { part, item: 0 })?;
        let net = netlist.nets.get(index)?;
        Some(NetView {
            name: net.name.clone(),
            named: net.is_named,
            pins: net
                .pins
                .iter()
                .map(|r| Netlist::pin_name(*r, &self.drawing))
                .collect(),
            guess: guessed_base(&self.drawing, net),
        })
    }

    /// The properties of the net through `part` (none, for an unnamed net).
    pub(super) fn net_props_of(&self, net: &NetView) -> NetProps {
        if net.named {
            self.drawing.net_props(&net.name)
        } else {
            NetProps::default()
        }
    }

    /// The board the worked-out values are for: the drawing's, or a new one.
    pub(super) fn rules_board(&self) -> Board {
        self.drawing
            .pages
            .iter()
            .find_map(|page| page.board.clone())
            .unwrap_or_default()
    }

    /// Change the properties of the net through `part`, naming it first if
    /// it has no name. Returns whether anything changed.
    pub(super) fn change_net(&mut self, part: Uuid, change: impl FnOnce(&mut NetProps)) -> bool {
        let Some(net) = self.net_view(part) else {
            return false;
        };
        let old = self.net_props_of(&net);
        let mut props = old.clone();
        change(&mut props);
        if props == old {
            return false;
        }
        let name = if net.named {
            net.name
        } else {
            let name = self.drawing.free_net_name();
            if !self.label_net(part, &name) {
                return false;
            }
            name
        };
        self.dirty = true;
        Arc::make_mut(&mut self.drawing).set_net_props(&name, props);
        true
    }

    /// Name the net through `part` `name` with a net label on the wire's
    /// first end (or the label itself, for a label).
    pub(super) fn label_net(&mut self, part: Uuid, name: &str) -> bool {
        let found = self
            .drawing
            .pages
            .get(self.page_index)
            .and_then(|page| page.parts.iter().find(|p| p.id == part))
            .and_then(|p| p.items.first())
            .and_then(|item| Some((item.kind, *item.points.first()?)));
        let Some((kind, at)) = found else {
            return false;
        };
        let Some(page) = self.page_mut() else {
            return false;
        };
        if kind == PrimitiveKind::NetLabel {
            if let Some(label) = page
                .parts
                .iter_mut()
                .find(|p| p.id == part)
                .and_then(|p| p.items.first_mut())
            {
                label.text = name.to_string();
            }
            return true;
        }
        let mut label = Primitive::template(PrimitiveKind::NetLabel);
        label.move_by(at);
        label.text = name.to_string();
        page.parts.push(Part::new(vec![label], None));
        true
    }

    /// Rename the net through `part` `to`: every label on it, its properties
    /// with them. An unnamed net gets a label.
    pub(crate) fn commit_net_name(&mut self, part: Uuid, to: &str) -> bool {
        let Some(net) = self.net_view(part) else {
            return false;
        };
        if to.is_empty() || (net.named && net.name == to) {
            return false;
        }
        if !net.named {
            return self.label_net(part, to);
        }
        self.dirty = true;
        let drawing = Arc::make_mut(&mut self.drawing);
        for item in drawing
            .pages
            .iter_mut()
            .flat_map(|page| page.parts.iter_mut())
            .flat_map(|p| p.items.iter_mut())
        {
            if item.kind == PrimitiveKind::NetLabel && item.text.trim() == net.name {
                item.text = to.to_string();
            }
        }
        drawing.rename_net_props(&net.name, to);
        true
    }

    /// Write a typed net value back. Empty clears it; something unreadable
    /// changes nothing.
    pub(crate) fn commit_net_value(&mut self, part: Uuid, field: NetField, text: &str) -> bool {
        if field == NetField::PairWith {
            let pair = (!text.is_empty()).then(|| text.to_string());
            return self.change_net(part, |props| props.pair_with = pair);
        }
        let unit = match field {
            NetField::Current => "a",
            NetField::Voltage => "v",
            _ => "mm",
        };
        let Some(value) = parse_amount(text, unit) else {
            return false;
        };
        self.change_net(part, |props| {
            let slot = match field {
                NetField::Current => &mut props.current,
                NetField::Voltage => &mut props.voltage,
                NetField::Length => &mut props.length,
                NetField::TrackWidth => &mut props.track_width,
                NetField::Clearance => &mut props.clearance,
                NetField::PairWith => return,
            };
            *slot = value;
        })
    }

    /// Start typing the net's name (`None`) or one of its values.
    pub(super) fn start_net_edit(
        &mut self,
        part: Uuid,
        field: Option<NetField>,
        cx: &mut Context<Self>,
    ) {
        let Some(net) = self.net_view(part) else {
            return;
        };
        let props = self.net_props_of(&net);
        let (target, text) = match field {
            None => (
                EditTarget::NetName { part },
                if net.named { net.name } else { String::new() },
            ),
            Some(field) => (
                EditTarget::NetValue { part, field },
                value_text(&props, field),
            ),
        };
        self.drag = Drag::Idle;
        self.wire_mode = false;
        self.pending.clear();
        self.wire_cursor = None;
        self.editing = Some(EditState {
            target,
            buffer: TextEdit::new(text),
        });
        cx.notify();
    }

    /// Set the net's class, or its priority, from the card's choosers (one
    /// undo).
    pub(super) fn set_net_class(&mut self, part: Uuid, pick: ClassPick, guess: BaseClass) {
        let class = match pick {
            // The class it would take anyway is stored as nothing.
            ClassPick::Base(base) if base == guess => None,
            ClassPick::Base(base) => Some(base.name().to_string()),
            ClassPick::Own(index) => self
                .drawing
                .net_classes
                .get(index)
                .map(|class| class.name.clone()),
        };
        self.push_undo();
        if !self.change_net(part, |props| props.class = class) {
            self.undo.pop();
        }
    }

    /// Make a class of the drawing's own, based on `base`, and put the net
    /// through `part` in it (one undo).
    pub(super) fn new_class_for_net(&mut self, part: Uuid, base: BaseClass) {
        self.push_undo();
        let name = Arc::make_mut(&mut self.drawing).add_net_class(base);
        self.dirty = true;
        self.change_net(part, |props| props.class = Some(name));
    }

    pub(super) fn set_net_priority(&mut self, part: Uuid, priority: Priority) {
        self.push_undo();
        if !self.change_net(part, |props| props.priority = priority) {
            self.undo.pop();
        }
    }
}

/// `x` with no trailing zeros: 0.3, 3.3, 12.
pub(crate) fn number(x: f64) -> String {
    let text = format!("{x:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A net value as typed into its box (empty when not set).
fn value_text(props: &NetProps, field: NetField) -> String {
    match field {
        NetField::Current => props.current.map(amps_text),
        NetField::Voltage => props.voltage.map(|v| format!("{} V", number(v))),
        NetField::PairWith => props.pair_with.clone(),
        NetField::Length => props.length.map(|l| format!("{} mm", number(l))),
        NetField::TrackWidth => props.track_width.map(number),
        NetField::Clearance => props.clearance.map(number),
    }
    .unwrap_or_default()
}

/// A typed amount in `unit` ("a", "v" or "mm"): "500 mA", "0.5", "3.3 V",
/// "12 mm". `Some(None)` for nothing typed; `None` if it can't be read.
pub(crate) fn parse_amount(text: &str, unit: &str) -> Option<Option<f64>> {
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
    // Not `super::*`: that brings in GPUI's own `test` attribute.
    use super::parse_amount;

    #[test]
    fn amounts_read_with_or_without_units() {
        assert_eq!(parse_amount("500 mA", "a"), Some(Some(0.5)));
        assert_eq!(parse_amount("2", "a"), Some(Some(2.0)));
        assert_eq!(parse_amount("3.3 V", "v"), Some(Some(3.3)));
        assert_eq!(parse_amount("12 mm", "mm"), Some(Some(12.0)));
        assert_eq!(parse_amount("", "a"), Some(None));
        assert_eq!(parse_amount("lots", "a"), None);
    }
}
