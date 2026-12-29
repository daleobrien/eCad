//! Works out which pins are wired together.
//!
//! Wires connect where a wire's corner or end lands on a pin, on another wire,
//! or on a net label; wires that merely cross do not connect. Net labels with
//! the same name join their nets, across pages too.

use std::collections::HashMap;

use crate::fast_hash::FastMap;

use uuid::Uuid;

use crate::geometry::{Geometry, Pt, Rect};
use crate::model::{Drawing, PrimitiveKind};

/// How close two points must be to count as the same point, in millimetres.
pub const TOLERANCE: f64 = 0.01;

/// One item inside a part.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemRef {
    pub part: Uuid,
    pub item: usize,
}

/// A net: everything joined together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub name: String,
    /// True when the name comes from a net label rather than being made up.
    pub is_named: bool,
    pub wires: Vec<ItemRef>,
    pub labels: Vec<ItemRef>,
    pub pins: Vec<ItemRef>,
}

/// The nets of a drawing, and the junction dots to draw for it.
#[derive(Clone, Debug, Default)]
pub struct Netlist {
    pub nets: Vec<Net>,
    /// Net index for every wire, label and connected pin.
    pub net_of: HashMap<ItemRef, usize>,
    /// Junction dots for each page.
    pub junctions: HashMap<usize, Vec<Pt>>,
}

impl Netlist {
    pub fn new(drawing: &Drawing) -> Netlist {
        let mut parent: FastMap<ItemRef, ItemRef> = FastMap::default();
        let mut labels_by_name: HashMap<String, Vec<ItemRef>> = HashMap::new();
        let mut kinds: FastMap<ItemRef, PrimitiveKind> = FastMap::default();
        let mut order: Vec<ItemRef> = Vec::new();
        let mut junctions: HashMap<usize, Vec<Pt>> = HashMap::new();

        for (page_index, page) in drawing.pages.iter().enumerate() {
            let mut wires: Vec<(ItemRef, Vec<Pt>)> = Vec::new();
            let mut points: Vec<(ItemRef, Pt)> = Vec::new(); // pins and labels

            for part in &page.parts {
                for (i, item) in part.items.iter().enumerate() {
                    let r = ItemRef {
                        part: part.id,
                        item: i,
                    };
                    match item.kind {
                        PrimitiveKind::Wire if item.points.len() >= 2 => {
                            wires.push((r, item.points.clone()));
                        }
                        PrimitiveKind::Pin => {
                            if let Some(p) = item.points.first() {
                                points.push((r, *p));
                            }
                        }
                        PrimitiveKind::NetLabel => {
                            if let Some(p) = item.points.first() {
                                points.push((r, *p));
                            }
                            let name = item.text.trim().to_string();
                            if !name.is_empty() {
                                labels_by_name.entry(name).or_default().push(r);
                            }
                        }
                        _ => continue,
                    }
                    parent.insert(r, r);
                    kinds.insert(r, item.kind);
                    order.push(r);
                }
            }

            // The box round each wire says no to most of what follows.
            let boxes: Vec<Rect> = wires.iter().map(|(_, path)| box_round(path)).collect();
            // Wire to wire: a corner or end of one on the other.
            for a in 0..wires.len() {
                for b in (a + 1)..wires.len() {
                    let (ra, pa) = &wires[a];
                    let (rb, pb) = &wires[b];
                    if !boxes[a].intersects(&boxes[b]) {
                        continue;
                    }
                    if pa.iter().any(|p| Self::is_on(*p, pb))
                        || pb.iter().any(|p| Self::is_on(*p, pa))
                    {
                        union(&mut parent, *ra, *rb);
                    }
                }
            }
            // Pins and labels: on a wire, or on each other.
            for (r, p) in &points {
                for ((wire, path), near) in wires.iter().zip(&boxes) {
                    if near.contains(*p) && Self::is_on(*p, path) {
                        union(&mut parent, *r, *wire);
                    }
                }
            }
            for a in 0..points.len() {
                for b in (a + 1)..points.len() {
                    let (p, q) = (points[a].1, points[b].1);
                    if same_point(p, q) {
                        union(&mut parent, points[a].0, points[b].0);
                    }
                }
            }

            let pin_points: Vec<Pt> = points
                .iter()
                .filter(|(r, _)| kinds.get(r) == Some(&PrimitiveKind::Pin))
                .map(|(_, p)| *p)
                .collect();
            let wire_paths: Vec<Vec<Pt>> = wires.iter().map(|(_, p)| p.clone()).collect();
            junctions.insert(
                page_index,
                junction_points(&wire_paths, &boxes, &pin_points),
            );
        }

        // Same-named labels join, on any page.
        for refs in labels_by_name.values() {
            for r in refs.iter().skip(1) {
                union(&mut parent, refs[0], *r);
            }
        }

        // Collect nets: anything with a wire or label, or two pins touching.
        let mut groups: FastMap<ItemRef, Net> = FastMap::default();
        let mut group_order: Vec<ItemRef> = Vec::new();
        for r in &order {
            let root = find(&mut parent, *r);
            let net = groups.entry(root).or_insert_with(|| {
                group_order.push(root);
                Net::default()
            });
            match kinds.get(r).copied().unwrap_or(PrimitiveKind::Pin) {
                PrimitiveKind::Wire => net.wires.push(*r),
                PrimitiveKind::NetLabel => net.labels.push(*r),
                _ => net.pins.push(*r),
            }
        }

        let mut label_text: FastMap<ItemRef, String> = FastMap::default();
        for (name, refs) in &labels_by_name {
            for r in refs {
                label_text.insert(*r, name.clone());
            }
        }

        let mut nets: Vec<Net> = Vec::new();
        let mut net_of: HashMap<ItemRef, usize> = HashMap::new();
        let mut unnamed = 0;
        for root in group_order {
            let Some(mut net) = groups.remove(&root) else {
                continue;
            };
            if net.wires.is_empty() && net.labels.is_empty() && net.pins.len() <= 1 {
                continue;
            }
            let mut names: Vec<&String> = net
                .labels
                .iter()
                .filter_map(|r| label_text.get(r))
                .collect();
            names.sort();
            if let Some(name) = names.first() {
                net.name = (*name).clone();
                net.is_named = true;
            } else {
                unnamed += 1;
                net.name = format!("N{}", unnamed);
            }
            let index = nets.len();
            for r in net.wires.iter().chain(&net.labels).chain(&net.pins) {
                net_of.insert(*r, index);
            }
            nets.push(net);
        }

        Netlist {
            nets,
            net_of,
            junctions,
        }
    }

    // MARK: - Geometry

    /// True if `p` lies on the polyline `path`.
    pub fn is_on(p: Pt, path: &[Pt]) -> bool {
        path.windows(2)
            .any(|w| Geometry::distance_to_segment(p, w[0], w[1]) < TOLERANCE)
    }

    /// "R1-2" or "Q1-3 (C)" for a pin.
    pub fn pin_name(r: ItemRef, drawing: &Drawing) -> String {
        for page in &drawing.pages {
            if let Some(part) = page.parts.iter().find(|p| p.id == r.part) {
                if let Some(pin) = part.items.get(r.item) {
                    let reference = part.reference_text();
                    return if pin.text.is_empty() {
                        format!("{}-{}", reference, pin.number)
                    } else {
                        format!("{}-{} ({})", reference, pin.number, pin.text)
                    };
                }
            }
        }
        "?".to_string()
    }

    pub fn summary(&self, net_index: usize, drawing: &Drawing) -> String {
        let Some(net) = self.nets.get(net_index) else {
            return String::new();
        };
        let mut pins: Vec<String> = net
            .pins
            .iter()
            .map(|r| Netlist::pin_name(*r, drawing))
            .collect();
        pins.sort();
        if pins.is_empty() {
            format!("Net {}: not connected to any pins", net.name)
        } else {
            format!("Net {}: {}", net.name, pins.join(", "))
        }
    }

    /// Plain-text netlist, one net per line.
    pub fn text(&self, drawing: &Drawing, title: &str) -> String {
        let mut lines = vec![
            format!("# eCad netlist: {}", title),
            "# net: pins (reference-pin)".to_string(),
        ];
        let mut nets: Vec<&Net> = self.nets.iter().collect();
        nets.sort_by(|a, b| a.name.cmp(&b.name));
        for net in nets {
            let mut pins: Vec<String> = net
                .pins
                .iter()
                .map(|r| Netlist::pin_name(*r, drawing))
                .collect();
            pins.sort();
            lines.push(format!("{}: {}", net.name, pins.join(" ")));
        }
        lines.join("\n") + "\n"
    }

    /// A KiCad (legacy `version D`) netlist of the components and nets.
    pub fn kicad_netlist(&self, drawing: &Drawing, title: &str) -> String {
        use std::collections::HashMap;

        let mut by_id: HashMap<Uuid, &crate::model::Part> = HashMap::new();
        for page in &drawing.pages {
            for part in &page.parts {
                by_id.insert(part.id, part);
            }
        }
        // One component per physical part: the units of a multi-unit part
        // share a reference, footprint and component.
        let mut components: Vec<&crate::model::Part> = crate::units::groups(drawing)
            .into_iter()
            .filter_map(|group| group.into_iter().find(|part| part.info.is_some()))
            .collect();
        components.sort_by(|a, b| {
            let ra = a.info.as_ref().map(|i| i.reference()).unwrap_or_default();
            let rb = b.info.as_ref().map(|i| i.reference()).unwrap_or_default();
            ra.cmp(&rb)
        });

        let mut out = String::new();
        out.push_str("(export (version D)\n");
        out.push_str("  (design\n");
        out.push_str(&format!("    (source \"{}\")\n", escape_kicad(title)));
        out.push_str(&format!("    (date \"{}\")\n", today_iso()));
        out.push_str("    (tool \"eCad\")\n");
        out.push_str("  )\n");

        out.push_str("  (components\n");
        for part in &components {
            let Some(info) = part.info.as_ref() else {
                continue;
            };
            out.push_str(&format!(
                "    (comp (ref \"{}\")\n",
                escape_kicad(&info.reference())
            ));
            out.push_str(&format!(
                "      (value \"{}\")\n",
                escape_kicad(&info.value)
            ));
            out.push_str(&format!(
                "      (footprint \"{}\")\n",
                escape_kicad(&info.footprint)
            ));
            out.push_str(&format!(
                "      (libsource (lib \"eCad\") (part \"{}\"))\n",
                escape_kicad(&info.name)
            ));
            out.push_str("      (sheetpath (names \"/\") (tstamps \"/\"))\n");
            out.push_str(&format!("      (tstamps \"{}\")\n", part.id.simple()));
            out.push_str("    )\n");
        }
        out.push_str("  )\n");

        let mut nets: Vec<&Net> = self
            .nets
            .iter()
            .filter(|net| !net.pins.is_empty())
            .collect();
        nets.sort_by(|a, b| a.name.cmp(&b.name));

        out.push_str("  (nets\n");
        for (i, net) in nets.iter().enumerate() {
            out.push_str(&format!(
                "    (net (code {}) (name \"{}\")\n",
                i + 1,
                escape_kicad(&net.name)
            ));
            let mut nodes: Vec<(String, i32)> = Vec::new();
            for r in &net.pins {
                if let Some(part) = by_id.get(&r.part) {
                    if let Some(pin) = part.items.get(r.item) {
                        let reference = part
                            .info
                            .as_ref()
                            .map(|i| i.reference())
                            .unwrap_or_default();
                        nodes.push((reference, pin.number));
                    }
                }
            }
            nodes.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
            for (reference, number) in nodes {
                out.push_str(&format!(
                    "      (node (ref \"{}\") (pin \"{}\"))\n",
                    escape_kicad(&reference),
                    number
                ));
            }
            out.push_str("    )\n");
        }
        out.push_str("  )\n");
        out.push_str(")\n");
        out
    }
}

/// Escape a string for a KiCad quoted field.
fn escape_kicad(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Today's date as `YYYY-MM-DD` in UTC.
fn today_iso() -> String {
    let secs = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (year, month, day) = civil_from_days((secs / 86_400) as i64);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Days since the Unix epoch to a (year, month, day) date (Howard Hinnant's
/// algorithm, valid for any date we care about).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn find(parent: &mut FastMap<ItemRef, ItemRef>, x: ItemRef) -> ItemRef {
    let mut root = x;
    while let Some(&p) = parent.get(&root) {
        if p == root {
            break;
        }
        root = p;
    }
    // Path compression.
    let mut node = x;
    while let Some(&p) = parent.get(&node) {
        if p == root {
            break;
        }
        parent.insert(node, root);
        node = p;
    }
    root
}

fn union(parent: &mut FastMap<ItemRef, ItemRef>, a: ItemRef, b: ItemRef) {
    let ra = find(parent, a);
    let rb = find(parent, b);
    if ra != rb {
        parent.insert(ra, rb);
    }
}

/// The box round `path`, grown to hold all that [`Netlist::is_on`] says is
/// on it.
fn box_round(path: &[Pt]) -> Rect {
    let first = path.first().copied().unwrap_or(Pt::ORIGIN);
    path.iter()
        .fold(Rect::from_corners(first, first), |r, p| {
            r.union(Rect::from_corners(*p, *p))
        })
        .inset(2.0 * TOLERANCE)
}

/// Whether two points are one.
fn same_point(p: Pt, q: Pt) -> bool {
    (p.x - q.x).abs() < TOLERANCE && p.distance(q) < TOLERANCE
}

/// Points where three or more wire arms (or pins) meet; `boxes` are the
/// wires' ([`box_round`]).
fn junction_points(wires: &[Vec<Pt>], boxes: &[Rect], pins: &[Pt]) -> Vec<Pt> {
    let mut candidates: Vec<Pt> = pins.to_vec();
    for path in wires {
        for end in [path.first(), path.last()].into_iter().flatten() {
            if !candidates.iter().any(|c| same_point(*c, *end)) {
                candidates.push(*end);
            }
        }
    }
    candidates
        .into_iter()
        .filter(|p| {
            let mut arms = pins.iter().filter(|q| same_point(**q, *p)).count() as i32;
            for (path, near) in wires.iter().zip(boxes) {
                if !near.contains(*p) {
                    continue;
                }
                let (Some(first), Some(last)) = (path.first(), path.last()) else {
                    continue;
                };
                if first.distance(*p) < TOLERANCE || last.distance(*p) < TOLERANCE {
                    arms += 1;
                } else if Netlist::is_on(*p, path) {
                    arms += 2;
                }
            }
            arms >= 3
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, Part};

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    fn wire(points: Vec<Pt>) -> Part {
        Part::new(
            vec![crate::model::Primitive::new(PrimitiveKind::Wire, points)],
            None,
        )
    }

    #[test]
    fn crossing_wires_do_not_connect() {
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![
                    wire(vec![pt(0.0, 0.0), pt(100.0, 0.0)]),
                    wire(vec![pt(50.0, -50.0), pt(50.0, 50.0)]),
                ],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let netlist = Netlist::new(&drawing);
        // Each wire becomes its own net (no pins), so two nets.
        assert_eq!(netlist.nets.len(), 2);
    }

    #[test]
    fn same_labels_join_across_pages() {
        let pin_a = Part::new(
            vec![{
                let mut p = crate::model::Primitive::new(PrimitiveKind::Pin, vec![pt(0.0, 0.0)]);
                p.number = 1;
                p
            }],
            None,
        );
        let mut label_a = crate::model::Primitive::new(PrimitiveKind::NetLabel, vec![pt(0.0, 0.0)]);
        label_a.text = "SDA".into();
        let label_b = label_a.clone();
        let drawing = Drawing {
            pages: vec![
                Page {
                    name: "1".into(),
                    parts: vec![pin_a.clone(), Part::new(vec![label_a], None)],
                    board: None,
                    ..Page::default()
                },
                Page {
                    name: "2".into(),
                    parts: vec![Part::new(vec![label_b], None)],
                    board: None,
                    ..Page::default()
                },
            ],
            ..Drawing::default()
        };
        let netlist = Netlist::new(&drawing);
        let sda = netlist
            .nets
            .iter()
            .find(|n| n.name == "SDA")
            .expect("SDA net");
        assert!(sda.is_named);
        assert_eq!(sda.labels.len(), 2);
    }

    #[test]
    fn pin_names_carry_the_unit_letter() {
        use crate::model::PartInfo;

        let group = Uuid::new_v4();
        let mut pin = crate::model::Primitive::new(PrimitiveKind::Pin, vec![pt(0.0, 0.0)]);
        pin.number = 2;
        let mut part = Part::new(
            vec![pin],
            Some(PartInfo {
                prefix: "U".into(),
                index: Some(1),
                ..PartInfo::default()
            }),
        );
        part.unit = Some(crate::model::Unit {
            group,
            number: 2,
            count: 4,
            name: String::new(),
        });
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![part.clone()],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        assert_eq!(
            Netlist::pin_name(
                ItemRef {
                    part: part.id,
                    item: 0
                },
                &drawing
            ),
            "U1B-2"
        );
    }

    #[test]
    fn kicad_netlist_lists_a_multi_unit_part_once() {
        use crate::model::PartInfo;

        let group = Uuid::new_v4();
        let unit = |number: i32, pin_number: i32| {
            let mut pin = crate::model::Primitive::new(PrimitiveKind::Pin, vec![pt(0.0, 0.0)]);
            pin.number = pin_number;
            let mut part = Part::new(
                vec![pin],
                Some(PartInfo {
                    prefix: "U".into(),
                    index: Some(1),
                    value: "LM358".into(),
                    footprint: "SOIC-8".into(),
                    ..PartInfo::default()
                }),
            );
            part.unit = Some(crate::model::Unit {
                group,
                number: number as u8,
                count: 2,
                name: String::new(),
            });
            part
        };
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![unit(1, 1), unit(2, 2)],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let text = Netlist::new(&drawing).kicad_netlist(&drawing, "test");
        assert_eq!(text.matches("(comp (ref \"U1\")").count(), 1, "{text}");
        assert!(text.contains("(node (ref \"U1\") (pin \"1\"))"));
        assert!(text.contains("(node (ref \"U1\") (pin \"2\"))"));
    }

    #[test]
    fn kicad_netlist_lists_components_and_nodes() {
        use crate::model::PartInfo;

        let info = PartInfo {
            prefix: "R".into(),
            index: Some(1),
            value: "10k".into(),
            footprint: "0805".into(),
            name: "Resistor".into(),
            ..PartInfo::default()
        };

        let mut pin_a = crate::model::Primitive::new(PrimitiveKind::Pin, vec![pt(0.0, 0.0)]);
        pin_a.number = 1;
        let a = Part::new(vec![pin_a], Some(info.clone()));

        let mut info_b = info;
        info_b.index = Some(2);
        let mut pin_b = crate::model::Primitive::new(PrimitiveKind::Pin, vec![pt(20.0, 0.0)]);
        pin_b.number = 1;
        let b = Part::new(vec![pin_b], Some(info_b));

        let link = wire(vec![pt(0.0, 0.0), pt(20.0, 0.0)]);
        let drawing = Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts: vec![a, b, link],
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        };
        let netlist = Netlist::new(&drawing);
        let text = netlist.kicad_netlist(&drawing, "test");
        assert!(text.contains("(export (version D)"));
        assert!(text.contains("(comp (ref \"R1\")"));
        assert!(text.contains("(comp (ref \"R2\")"));
        assert!(text.contains("(node (ref \"R1\") (pin \"1\"))"));
        assert!(text.contains("(node (ref \"R2\") (pin \"1\"))"));
    }
}
