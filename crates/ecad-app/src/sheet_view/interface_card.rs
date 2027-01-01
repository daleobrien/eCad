//! A part's **Interfaces** card: the ports it declares (I2C1 on pins 3 and
//! 2, say), each with buttons to connect it to a port of the same kind on
//! another part, matched by role (`ecad_core::interface`), and to remove
//! it; and ports its pin names suggest, to add with a click. What a
//! connection did, or couldn't, is said under it.

use super::cards::{card, fold_heading, summary};
use super::segmented::action_button_at;
use super::*;
use ecad_core::interface::{self, Placed};
use ecad_core::model::Port;

const QUIET: u32 = palette::TEXT_QUIET;

/// What connecting two interfaces last did.
#[derive(Default)]
pub(crate) struct InterfaceNote(Option<String>);

impl SheetView {
    /// The Interfaces card for `part` (any of its units).
    pub(crate) fn interfaces_card(
        &self,
        part: &Part,
        info: &PartInfo,
        cx: &mut Context<Self>,
    ) -> Div {
        let group = ecad_core::units::group_id(part);
        let names: Vec<&str> = info.ports.iter().map(|p| p.name.as_str()).collect();
        let headline = if names.is_empty() {
            "None".to_string()
        } else {
            names.join(", ")
        };
        let mut card = card().child(fold_heading(
            "interfaces-heading",
            self.open.interfaces,
            "Interfaces",
            Some(summary(headline)),
            None,
            cx,
            |this| this.open.interfaces = !this.open.interfaces,
        ));
        if !self.open.interfaces {
            return card;
        }
        let quiet = |text: String| div().text_sm().text_color(rgb(QUIET)).child(text);
        let everywhere = interface::ports(&self.drawing);
        for (index, port) in info.ports.iter().enumerate() {
            let pins: Vec<String> = port
                .pins
                .iter()
                .map(|p| format!("{} {}", p.role, p.pin))
                .collect();
            let row = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{} · {}", port.name, port.kind)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_sm()
                        .text_color(rgb(QUIET))
                        .child(pins.join(" · ")),
                )
                .child(action_button_at(
                    cx,
                    "port-remove",
                    index,
                    "Remove",
                    false,
                    move |this, cx| this.remove_port(group, index, cx),
                ));
            card = card.child(row);
            // The same kind of port on other parts, to connect to.
            let me = everywhere
                .iter()
                .find(|p| p.group == group && p.index == index)
                .cloned();
            let others: Vec<&Placed> = everywhere
                .iter()
                .filter(|p| p.group != group && p.port.kind.eq_ignore_ascii_case(&port.kind))
                .collect();
            match (me, others.is_empty()) {
                (Some(me), false) => {
                    let mut buttons = div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(4.0))
                        .child(quiet("Connect to".into()));
                    for (k, other) in others.into_iter().enumerate() {
                        let (a, b) = (me.clone(), other.clone());
                        buttons = buttons.child(action_button_at(
                            cx,
                            "port-connect",
                            index * 64 + k,
                            other.label(),
                            true,
                            move |this, cx| this.connect_ports(&a, &b, cx),
                        ));
                    }
                    card = card.child(buttons);
                }
                (Some(_), true) => {
                    card = card.child(quiet(format!(
                        "No other part has a {} port to connect to.",
                        port.kind
                    )));
                }
                (None, _) => {}
            }
        }
        // Ports the pin names suggest, not declared yet.
        let suggested: Vec<Port> = interface::suggest(&self.pin_names(group, part))
            .into_iter()
            .filter(|s| {
                !info
                    .ports
                    .iter()
                    .any(|p| p.kind == s.kind && p.pins == s.pins)
            })
            .collect();
        if !suggested.is_empty() {
            card = card.child(quiet("Found in the pin names:".into()));
            let mut buttons = div().flex().flex_wrap().gap(px(4.0));
            for (k, port) in suggested.into_iter().enumerate() {
                let roles: Vec<&str> = port.pins.iter().map(|p| p.role.as_str()).collect();
                let label = format!("Add {} ({})", port.name, roles.join(", "));
                buttons = buttons.child(action_button_at(
                    cx,
                    "port-add",
                    k,
                    label,
                    false,
                    move |this, cx| this.add_port(group, port.clone(), cx),
                ));
            }
            card = card.child(buttons);
        } else if info.ports.is_empty() {
            card = card.child(quiet(
                "No interface found in the pin names. Name pins for their roles (SDA, SCL; TX, RX; MOSI…) to add one."
                    .into(),
            ));
        }
        if let Some(note) = &self.interface_note.0 {
            card = card.child(quiet(note.clone()));
        }
        card
    }

    /// The numbers and names of physical part `group`'s pins, over all its
    /// units (or just `part`, being edited from the library).
    pub(super) fn pin_names(&self, group: Uuid, part: &Part) -> Vec<(i32, String)> {
        let mut units = ecad_core::units::members(&self.drawing, group);
        if units.is_empty() {
            units.push(part);
        }
        let mut pins: Vec<(i32, String)> = units
            .iter()
            .flat_map(|unit| unit.items.iter())
            .filter(|item| item.kind == PrimitiveKind::Pin)
            .map(|item| (item.number, item.text.clone()))
            .collect();
        pins.sort_by_key(|(n, _)| *n);
        pins.dedup_by_key(|(n, _)| *n);
        pins
    }

    /// Change the ports of every unit of physical part `group` (one undo).
    fn edit_ports(&mut self, group: Uuid, change: impl Fn(&mut Vec<Port>)) {
        self.push_undo();
        let drawing = Arc::make_mut(&mut self.drawing);
        for page in &mut drawing.pages {
            for part in &mut page.parts {
                if ecad_core::units::group_id(part) == group {
                    if let Some(info) = part.info.as_mut() {
                        change(&mut info.ports);
                    }
                }
            }
        }
        self.interface_note.0 = None;
    }

    fn add_port(&mut self, group: Uuid, port: Port, cx: &mut Context<Self>) {
        self.edit_ports(group, |ports| ports.push(port.clone()));
        cx.notify();
    }

    fn remove_port(&mut self, group: Uuid, index: usize, cx: &mut Context<Self>) {
        self.edit_ports(group, |ports| {
            if index < ports.len() {
                ports.remove(index);
            }
        });
        cx.notify();
    }

    /// Join port `a`'s pins to `b`'s by role (one undo), and say how it went.
    fn connect_ports(&mut self, a: &Placed, b: &Placed, cx: &mut Context<Self>) {
        let mut drawing = (*self.drawing).clone();
        let note = match interface::connect(&mut drawing, a, b) {
            Err(why) => why,
            Ok(done) => {
                if done.joined > 0 {
                    self.push_undo();
                    self.drawing = Arc::new(drawing);
                }
                let mut said = match (done.joined, done.already) {
                    (0, 0) => format!("Nothing joined between {} and {}.", a.label(), b.label()),
                    (0, _) => format!("{} and {} are already connected.", a.label(), b.label()),
                    (n, _) => format!(
                        "Joined {} to {}: {n} pin{} labelled.",
                        a.label(),
                        b.label(),
                        if n == 1 { "" } else { "s" }
                    ),
                };
                for problem in done.problems {
                    said.push(' ');
                    said.push_str(&problem);
                    said.push('.');
                }
                said
            }
        };
        self.interface_note.0 = Some(note);
        cx.notify();
    }
}
