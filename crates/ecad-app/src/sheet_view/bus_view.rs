//! Buses on the sheet: what hovering one shows. The Bus tool itself is
//! the wire tool laying a bus (`wire_kind`); see `edit.rs`.

use super::*;
use crate::render::BusTip;

/// How many characters a line of the tip runs to before wrapping.
const LINE: usize = 44;

impl SheetView {
    /// What the bus `id` on the shown sheet carries, to show while it's
    /// hovered: its name, the members leaving it here and those that don't,
    /// and any entry that's wrong.
    pub(crate) fn bus_tip(&self, id: Uuid) -> Option<BusTip> {
        let page = self.drawing.pages.get(self.page_index)?;
        let part = page.parts.iter().find(|part| part.id == id)?;
        let item = part.items.first()?;
        if item.kind != PrimitiveKind::Bus || item.points.len() < 2 {
            return None;
        }
        let derived = self.derived();
        let bus = ecad_core::bus::buses(&self.drawing, &derived.netlist)
            .into_iter()
            .find(|bus| bus.part == id)?;
        let mut lines = vec![if bus.name.is_empty() {
            "A bus with no name: double-click to name it".to_string()
        } else {
            format!("Bus {} · {} nets", bus.name, bus.members.len())
        }];
        let used = bus.used();
        let unused: Vec<&str> = bus
            .members
            .iter()
            .map(String::as_str)
            .filter(|m| !used.contains(m))
            .collect();
        wrap(&mut lines, "Leave here: ", &used);
        wrap(&mut lines, "Not here: ", &unused);
        let strangers: Vec<&str> = bus
            .entries
            .iter()
            .filter_map(|e| e.net.as_deref())
            .filter(|net| !bus.members.is_empty() && !bus.carries(net))
            .collect();
        wrap(&mut lines, "Not on it: ", &strangers);
        let unnamed = bus.entries.iter().filter(|e| e.net.is_none()).count();
        match unnamed {
            0 => {}
            1 => lines.push("1 wire leaves it without a net name".into()),
            n => lines.push(format!("{n} wires leave it without a net name")),
        }
        let name_box = ecad_core::bus::name_box(&bus.points, &bus.name);
        // Below the name and the bus's start, clear of both.
        let below = name_box.y.min(bus.points[0].y) - ecad_core::bus::WIDTH;
        Some(BusTip {
            at: Pt::new(name_box.x, below),
            lines,
        })
    }
}

/// `names` after `head`, wrapped onto lines of their own; nothing if none.
fn wrap(lines: &mut Vec<String>, head: &str, names: &[&str]) {
    if names.is_empty() {
        return;
    }
    let mut line = head.to_string();
    for (i, name) in names.iter().enumerate() {
        let piece = if i + 1 < names.len() {
            format!("{name}, ")
        } else {
            name.to_string()
        };
        if line.len() + piece.len() > LINE && line.len() > head.len() {
            lines.push(std::mem::take(&mut line).trim_end().to_string());
            line = "  ".to_string();
        }
        line.push_str(&piece);
    }
    lines.push(line);
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn long_lists_wrap_and_empty_ones_are_left_out() {
        let mut lines = Vec::new();
        wrap(&mut lines, "Not here: ", &[]);
        assert!(lines.is_empty());
        let names: Vec<String> = (0..16).map(|i| format!("DATA{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        wrap(&mut lines, "Leave here: ", &names);
        assert!(lines.len() > 1);
        assert!(lines[0].starts_with("Leave here: DATA0, "));
        assert!(lines.iter().all(|l| l.len() <= 44), "{lines:?}");
        assert!(lines.last().unwrap().ends_with("DATA15"));
        assert_eq!(lines.join(" ").matches("DATA").count(), 16);
    }
}
