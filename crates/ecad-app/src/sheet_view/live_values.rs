//! Live values (S9) on the sheet: hovering a wire or net label shows its
//! net's DC voltage, and hovering a part its current and its pins'
//! voltages ([`ecad_core::dc`]), in the same tip as a bus's. Calculators
//! ([`ecad_core::calc`]): a part in a divider, RC filter or with an LED
//! shows the circuit's figures in its tip and in a **Calculator** card in
//! its details.

use std::rc::Rc;

use super::cards::card;
use super::*;
use crate::render::BusTip;
use ecad_core::calc::Calc;
use ecad_core::dc::Values;
use ecad_core::knowledge::show_value;
use ecad_core::netlist::ItemRef;
use ecad_core::Extent;

/// Volts to two places: "3.30 V", "-0.65 V", "0 V".
fn volts(v: f64) -> String {
    if v.abs() < 5e-4 {
        "0 V".into()
    } else {
        format!("{v:.2} V")
    }
}

/// Amps with an SI prefix: "4.8 mA", "0 A".
fn amps(a: f64) -> String {
    if a.abs() < 1e-9 {
        "0 A".into()
    } else if a < 0.0 {
        format!("-{}", show_value(-a, "A"))
    } else {
        show_value(a, "A")
    }
}

impl SheetView {
    /// The drawing's DC operating point.
    fn dc_values(&self) -> Rc<Values> {
        let derived = self.derived();
        let mut cached = derived.dc.borrow_mut();
        cached
            .get_or_insert_with(|| Rc::new(ecad_core::dc::solve(&self.drawing, &derived.netlist)))
            .clone()
    }

    /// The calculators for the circuits the part with unit `id` is in.
    pub(crate) fn calcs_for(&self, id: Uuid) -> Vec<Calc> {
        let values = self.dc_values();
        let derived = self.derived();
        let mut cached = derived.calcs.borrow_mut();
        let all = cached
            .get_or_insert_with(|| {
                Rc::new(ecad_core::calc::calculators(
                    &self.drawing,
                    &derived.netlist,
                    &values,
                ))
            })
            .clone();
        all.iter()
            .filter(|c| c.parts.contains(&id))
            .cloned()
            .collect()
    }

    /// A selected part's Calculator card, when it's in a circuit known.
    pub(crate) fn calculator_card(&self, id: Uuid) -> Option<Div> {
        let calcs = self.calcs_for(id);
        if calcs.is_empty() {
            return None;
        }
        let mut out = card().child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Calculator"),
        );
        for calc in calcs {
            out = out.child(div().pt(px(2.0)).text_sm().child(calc.title));
            for line in calc.lines {
                out = out.child(
                    div()
                        .text_sm()
                        .text_color(rgb(palette::TEXT_QUIET))
                        .child(line),
                );
            }
        }
        Some(out)
    }

    /// The tip for hovered `id`: its net's voltage, or the part's current
    /// and pin voltages. `None` when there's nothing to say.
    pub(crate) fn value_tip(&self, id: Uuid) -> Option<BusTip> {
        let page = self.drawing.pages.get(self.page_index)?;
        let part = page.parts.iter().find(|part| part.id == id)?;
        let values = self.dc_values();
        let derived = self.derived();
        let netlist = &derived.netlist;
        let bounds = part.bounds();
        let mut lines = Vec::new();
        match part.info.as_ref() {
            None => {
                let item = part.items.first()?;
                if !matches!(item.kind, PrimitiveKind::Wire | PrimitiveKind::NetLabel) {
                    return None;
                }
                let net = *netlist.net_of.get(&ItemRef { part: id, item: 0 })?;
                let v = values.volts.get(&net)?;
                let name = &netlist.nets[net].name;
                lines.push(if values.held.contains(&net) {
                    format!("{name} · {}", volts(*v))
                } else {
                    format!("{name} · {} (worked out)", volts(*v))
                });
            }
            Some(info) => {
                let pins: Vec<(String, f64)> = part
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.kind == PrimitiveKind::Pin)
                    .filter_map(|(index, item)| {
                        let net = netlist.net_of.get(&ItemRef {
                            part: id,
                            item: index,
                        })?;
                        let v = *values.volts.get(net)?;
                        let name = item.text.trim();
                        let pin = if name.is_empty() || name.parse::<i32>().is_ok() {
                            format!("pin {}", item.number)
                        } else {
                            name.to_string()
                        };
                        Some((pin, v))
                    })
                    .collect();
                let current = values.amps.get(&id).copied();
                let calcs = self.calcs_for(id);
                if pins.is_empty() && current.is_none() && calcs.is_empty() {
                    return None;
                }
                let mut head = info.reference();
                if let Some(a) = current {
                    head.push_str(&format!(" · {}", amps(a)));
                }
                if pins.len() == 2 {
                    head.push_str(&format!(
                        ", {} across",
                        volts((pins[0].1 - pins[1].1).abs())
                    ));
                }
                lines.push(head);
                let shown: Vec<String> = pins
                    .iter()
                    .map(|(pin, v)| format!("{pin} {}", volts(*v)))
                    .collect();
                for chunk in shown.chunks(3) {
                    lines.push(chunk.join(" · "));
                }
                for calc in calcs {
                    lines.push(format!("{}:", calc.title));
                    lines.extend(calc.lines.into_iter().map(|l| format!("  {l}")));
                }
            }
        }
        if values.unsettled {
            lines.push("(diodes or transistors didn't settle: may be off)".into());
        }
        Some(BusTip {
            at: Pt::new(bounds.x, bounds.y - 1.0),
            lines,
        })
    }
}

#[cfg(test)]
mod tests {
    // Not a glob: gpui's own `test` attribute would stand in for std's.
    use super::{amps, volts};

    #[test]
    fn values_read_plainly() {
        assert_eq!(volts(2.5), "2.50 V");
        assert_eq!(volts(-0.65), "-0.65 V");
        assert_eq!(volts(1e-5), "0 V");
        assert_eq!(amps(0.0048), "4.8 mA");
        assert_eq!(amps(-2.5e-4), "-250 µA");
        assert_eq!(amps(1e-12), "0 A");
    }
}
