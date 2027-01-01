//! Design ▸ Check Design: an electrical rules check (the schematic rules).
//!
//! It lists pins left unconnected, nets with only one pin, outputs fighting,
//! power pins with no supply, ground pins with no ground symbol or on a power
//! net, duplicate or missing reference numbers, and loose wire ends and net
//! labels. Pins marked Not Connected (✕) are left alone.
//!
//! The PCB rules (copper spacing, unrouted nets, parts off the board) arrive
//! with the board phases.

use std::collections::HashMap;

use uuid::Uuid;

use crate::checks::{Fix, Rule};
use crate::geometry::Pt;
use crate::model::{Drawing, NetStyle, Part, PinType, Primitive, PrimitiveKind};
use crate::netlist::{ItemRef, Netlist, TOLERANCE};
use crate::units::groups_paged;

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug)]
pub struct DesignIssue {
    pub severity: Severity,
    pub message: String,
    pub page: usize,
    /// Where to look on that page.
    pub point: Pt,
    pub part: Option<Uuid>,
    /// The rule it breaks.
    pub rule: Rule,
    /// An obvious fix, if there is one.
    pub fix: Option<Fix>,
    /// Names the problem for waiving it (see [`crate::checks`]).
    pub key: String,
}

pub struct DesignCheck;

impl DesignCheck {
    pub fn run(drawing: &Drawing) -> Vec<DesignIssue> {
        let netlist = Netlist::new(drawing);
        let sheets = Sheets::new(drawing, &netlist);
        let mut issues: Vec<DesignIssue> = Vec::new();
        sheets.pins(&mut issues);
        sheets.nets(&mut issues);
        sheets.references(&mut issues);
        sheets.loose_ends(&mut issues);
        sheets.interfaces(&mut issues);
        sheets.knowledge(&mut issues);
        sheets.buses(&mut issues);
        issues.sort_by(|a, b| {
            a.severity
                .cmp(&b.severity)
                .then(a.page.cmp(&b.page))
                .then(a.message.cmp(&b.message))
        });
        issues
    }
}

/// A pin on a sheet: its page, itself and its part.
struct PinSite<'a> {
    page: usize,
    item: &'a Primitive,
    part: &'a Part,
}

/// The drawing being checked, its nets, and its pins and net labels by
/// where they are. Each method is one kind of check.
struct Sheets<'a> {
    drawing: &'a Drawing,
    netlist: &'a Netlist,
    pins: HashMap<ItemRef, PinSite<'a>>,
    label_style: HashMap<ItemRef, NetStyle>,
}

impl<'a> Sheets<'a> {
    fn new(drawing: &'a Drawing, netlist: &'a Netlist) -> Self {
        let mut pins: HashMap<ItemRef, PinSite> = HashMap::new();
        let mut label_style: HashMap<ItemRef, NetStyle> = HashMap::new();
        for (p, page) in drawing.pages.iter().enumerate() {
            for part in &page.parts {
                for (i, item) in part.items.iter().enumerate() {
                    let r = ItemRef {
                        part: part.id,
                        item: i,
                    };
                    match item.kind {
                        PrimitiveKind::Pin => {
                            pins.insert(
                                r,
                                PinSite {
                                    page: p,
                                    item,
                                    part,
                                },
                            );
                        }
                        PrimitiveKind::NetLabel => {
                            label_style.insert(r, item.net_style.unwrap_or(NetStyle::Label));
                        }
                        _ => {}
                    }
                }
            }
        }
        Self {
            drawing,
            netlist,
            pins,
            label_style,
        }
    }

    fn name(&self, r: &ItemRef) -> String {
        Netlist::pin_name(*r, self.drawing)
    }

    /// Pins: unconnected, alone on their net, or wired despite ✕.
    fn pins(&self, issues: &mut Vec<DesignIssue>) {
        for (r, site) in &self.pins {
            let Some(point) = site.item.points.first().copied() else {
                continue;
            };
            let marked_open = site.item.no_connect == Some(true);
            let exempt = marked_open || site.item.pin_type == Some(PinType::NoConnect);
            if let Some(&n) = self.netlist.net_of.get(r) {
                let net = &self.netlist.nets[n];
                if marked_open {
                    issues.push(DesignIssue {
                        severity: Severity::Warning,
                        message: format!(
                            "{} is marked not connected but is wired to {}",
                            self.name(r),
                            net.name
                        ),
                        page: site.page,
                        point,
                        part: Some(site.part.id),
                        rule: Rule::WiredNoConnect,
                        fix: Some(Fix::ClearNoConnect(*r)),
                        key: Rule::WiredNoConnect.key(self.name(r)),
                    });
                } else if net.pins.len() == 1 && !exempt {
                    issues.push(DesignIssue {
                        severity: Severity::Warning,
                        message: format!("{} is the only pin on net {}", self.name(r), net.name),
                        page: site.page,
                        point,
                        part: Some(site.part.id),
                        rule: Rule::LonePin,
                        fix: None,
                        key: Rule::LonePin.key(self.name(r)),
                    });
                }
            } else if !exempt {
                issues.push(DesignIssue {
                    severity: Severity::Warning,
                    message: format!("{} is not connected", self.name(r)),
                    page: site.page,
                    point,
                    part: Some(site.part.id),
                    rule: Rule::UnconnectedPin,
                    fix: Some(Fix::MarkNotConnected(*r)),
                    key: Rule::UnconnectedPin.key(self.name(r)),
                });
            }
        }
    }

    /// Nets: outputs fighting, power pins with nothing supplying them.
    fn nets(&self, issues: &mut Vec<DesignIssue>) {
        for net in &self.netlist.nets {
            let Some(first) = net.pins.first() else {
                continue;
            };
            let Some(site) = self.pins.get(first) else {
                continue;
            };
            let types: Vec<(ItemRef, PinType)> = net
                .pins
                .iter()
                .map(|r| {
                    (
                        *r,
                        self.pins
                            .get(r)
                            .and_then(|s| s.item.pin_type)
                            .unwrap_or(PinType::Passive),
                    )
                })
                .collect();
            let outputs: Vec<ItemRef> = types
                .iter()
                .filter(|(_, t)| *t == PinType::Output)
                .map(|(r, _)| *r)
                .collect();
            if outputs.len() > 1 {
                let mut names: Vec<String> = outputs.iter().map(|r| self.name(r)).collect();
                names.sort();
                if let Some(point) = site.item.points.first().copied() {
                    issues.push(DesignIssue {
                        severity: Severity::Error,
                        message: format!(
                            "Net {} is driven by {} outputs: {}",
                            net.name,
                            outputs.len(),
                            names.join(", ")
                        ),
                        page: site.page,
                        point,
                        part: Some(site.part.id),
                        rule: Rule::FightingOutputs,
                        fix: None,
                        key: Rule::FightingOutputs.key(&net.name),
                    });
                }
            }
            let power: Option<ItemRef> = types
                .iter()
                .find(|(_, t)| *t == PinType::Power)
                .map(|(r, _)| *r);
            let supplied = !outputs.is_empty()
                || net.labels.iter().any(|r| {
                    self.label_style
                        .get(r)
                        .map(|s| is_supply(*s))
                        .unwrap_or(false)
                });
            if let Some(p) = power {
                if !supplied {
                    if let Some(at) = self.pins.get(&p) {
                        if let Some(point) = at.item.points.first().copied() {
                            issues.push(DesignIssue {
                                severity: Severity::Warning,
                                message: format!(
                                    "Net {} has power pins but no power or ground symbol ({})",
                                    net.name,
                                    self.name(&p)
                                ),
                                page: at.page,
                                point,
                                part: Some(at.part.id),
                                rule: Rule::Unsupplied,
                                fix: None,
                                key: Rule::Unsupplied.key(&net.name),
                            });
                        }
                    }
                }
            }

            // Ground pins: wanted on a net with a ground symbol, never on a
            // power net.
            let ground: Option<ItemRef> = types
                .iter()
                .find(|(_, t)| *t == PinType::Ground)
                .map(|(r, _)| *r);
            if let Some(g) = ground {
                let styles: Vec<NetStyle> = net
                    .labels
                    .iter()
                    .filter_map(|r| self.label_style.get(r).copied())
                    .collect();
                let at = self.pins.get(&g);
                let point = at.and_then(|at| at.item.points.first().copied());
                if let (Some((severity, problem)), Some(at), Some(point)) =
                    (ground_problem(&styles), at, point)
                {
                    issues.push(DesignIssue {
                        severity,
                        message: problem.message(&net.name, &self.name(&g)),
                        page: at.page,
                        point,
                        part: Some(at.part.id),
                        rule: problem.rule(),
                        fix: problem.fix(at.page, point, net),
                        key: problem.rule().key(&net.name),
                    });
                }
            }
        }
    }

    /// References: missing or used twice. The units of one multi-unit part are
    /// one part here: they share a reference on purpose.
    fn references(&self, issues: &mut Vec<DesignIssue>) {
        let mut by_reference: HashMap<String, Vec<(usize, &Part)>> = HashMap::new();
        for group in groups_paged(self.drawing) {
            let Some((page, part)) = group.first().copied() else {
                continue;
            };
            let Some(info) = &part.info else { continue };
            let numbered = group
                .iter()
                .find(|(_, member)| member.info.as_ref().is_some_and(|i| i.index.is_some()));
            if let Some((_, numbered)) = numbered {
                let reference = numbered
                    .info
                    .as_ref()
                    .map(|info| info.reference())
                    .unwrap_or_default();
                by_reference
                    .entry(reference.to_uppercase())
                    .or_default()
                    .push((page, part));
            } else {
                issues.push(DesignIssue {
                    severity: Severity::Warning,
                    message: format!(
                        "{} has no number: use Design ▸ Annotate Parts",
                        info.reference()
                    ),
                    page,
                    point: part.reference_point(),
                    part: Some(part.id),
                    rule: Rule::Unnumbered,
                    fix: Some(Fix::Annotate),
                    key: Rule::Unnumbered.key(part.id),
                });
            }
        }
        for (reference, uses) in &by_reference {
            if uses.len() > 1 {
                for (p, part) in uses {
                    issues.push(DesignIssue {
                        severity: Severity::Error,
                        message: format!("{} is used {} times", reference, uses.len()),
                        page: *p,
                        point: part.reference_point(),
                        part: Some(part.id),
                        rule: Rule::DuplicateReference,
                        fix: None,
                        key: Rule::DuplicateReference.key(format!("{reference}:{}", part.id)),
                    });
                }
            }
        }
    }

    /// Loose ends: wire ends and net labels touching nothing.
    fn loose_ends(&self, issues: &mut Vec<DesignIssue>) {
        for (p, page) in self.drawing.pages.iter().enumerate() {
            let mut points: Vec<Pt> = Vec::new();
            let mut wires: Vec<(Uuid, Vec<Pt>)> = Vec::new();
            let mut buses: Vec<Vec<Pt>> = Vec::new();
            for part in &page.parts {
                for item in &part.items {
                    match item.kind {
                        PrimitiveKind::Pin | PrimitiveKind::NetLabel => {
                            if let Some(q) = item.points.first() {
                                points.push(*q);
                            }
                        }
                        PrimitiveKind::Wire if item.points.len() >= 2 => {
                            wires.push((part.id, item.points.clone()));
                        }
                        PrimitiveKind::Bus if item.points.len() >= 2 => {
                            buses.push(item.points.clone());
                        }
                        _ => {}
                    }
                }
            }
            let touches = |q: Pt, besides: Option<Uuid>| -> bool {
                points.iter().any(|x| x.distance(q) < TOLERANCE)
                    || wires
                        .iter()
                        .any(|(id, path)| Some(*id) != besides && Netlist::is_on(q, path))
                    || buses.iter().any(|path| Netlist::is_on(q, path))
            };
            for (id, path) in &wires {
                let ends = [path.first().copied(), path.last().copied()];
                for end in ends.into_iter().flatten() {
                    if !touches(end, Some(*id)) {
                        issues.push(DesignIssue {
                            severity: Severity::Warning,
                            message: "A wire end is not connected to anything".to_string(),
                            page: p,
                            point: end,
                            part: Some(*id),
                            rule: Rule::LooseWireEnd,
                            fix: None,
                            key: Rule::LooseWireEnd.key(format!("{id}:{:.2},{:.2}", end.x, end.y)),
                        });
                    }
                }
            }
            for part in &page.parts {
                for item in &part.items {
                    if item.kind != PrimitiveKind::NetLabel {
                        continue;
                    }
                    let Some(q) = item.points.first().copied() else {
                        continue;
                    };
                    let on_something = wires.iter().any(|(_, path)| Netlist::is_on(q, path))
                        || points.iter().filter(|x| x.distance(q) < TOLERANCE).count() > 1;
                    if !on_something {
                        issues.push(DesignIssue {
                            severity: Severity::Warning,
                            message: format!(
                                "Net label {} is not attached to a wire or pin",
                                item.text
                            ),
                            page: p,
                            point: q,
                            part: Some(part.id),
                            rule: Rule::LooseLabel,
                            fix: None,
                            key: Rule::LooseLabel.key(part.id),
                        });
                    }
                }
            }
        }
    }

    /// Interfaces: pins on one net whose roles can't meet.
    fn interfaces(&self, issues: &mut Vec<DesignIssue>) {
        for clash in crate::interface::clashes(self.drawing, self.netlist) {
            issues.push(DesignIssue {
                severity: Severity::Warning,
                message: clash.message,
                page: clash.page,
                point: clash.at,
                part: Some(clash.part),
                rule: Rule::RoleClash,
                fix: None,
                key: Rule::RoleClash.key(clash.key),
            });
        }
    }

    /// What parts know: their datasheets' needs and ratings.
    fn knowledge(&self, issues: &mut Vec<DesignIssue>) {
        for problem in crate::knowledge::problems(self.drawing, self.netlist) {
            let (rule, severity) = match problem.kind {
                crate::knowledge::Kind::Unmet => (Rule::NeedNotMet, Severity::Warning),
                crate::knowledge::Kind::OverRating => (Rule::OverRating, Severity::Error),
                crate::knowledge::Kind::WrongRail => (Rule::WrongRail, Severity::Error),
            };
            issues.push(DesignIssue {
                severity,
                message: problem.message,
                page: problem.page,
                point: problem.at,
                part: Some(problem.part),
                rule,
                fix: problem.fix,
                key: rule.key(problem.key),
            });
        }
    }

    /// Buses: what leaves one should be one of its members.
    fn buses(&self, issues: &mut Vec<DesignIssue>) {
        for bus in crate::bus::buses(self.drawing, self.netlist) {
            let name = if bus.name.is_empty() {
                "A bus".to_string()
            } else {
                format!("Bus {}", bus.name)
            };
            for entry in &bus.entries {
                let (message, rule) = match &entry.net {
                    Some(net) if bus.members.is_empty() || bus.carries(net) => continue,
                    Some(net) => (
                        format!("{net} leaves {name} but isn't on it"),
                        Rule::NotOnBus,
                    ),
                    None => (
                        format!(
                            "A wire leaves {name} without a net name to say which member it is"
                        ),
                        Rule::UnnamedBusEntry,
                    ),
                };
                issues.push(DesignIssue {
                    severity: Severity::Warning,
                    message,
                    page: bus.page,
                    point: entry.at,
                    part: Some(entry.wire),
                    rule,
                    fix: None,
                    key: rule.key(format!("{}:{}", bus.part, entry.wire)),
                });
            }
        }
    }
}

fn is_supply(style: NetStyle) -> bool {
    is_power(style) || is_ground(style)
}

/// A power symbol: a bar or an arrow.
fn is_power(style: NetStyle) -> bool {
    matches!(style, NetStyle::PowerBar | NetStyle::PowerArrow)
}

/// A ground symbol: ground, signal ground or chassis.
fn is_ground(style: NetStyle) -> bool {
    matches!(
        style,
        NetStyle::Ground | NetStyle::SignalGround | NetStyle::Chassis
    )
}

/// What is wrong with a net that has ground pins, from its labels' styles.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum GroundProblem {
    /// It has a power symbol: the supply is shorted to ground.
    OnPower,
    /// It has no ground symbol, so nothing says it is ground.
    NoGround,
}

impl GroundProblem {
    fn rule(self) -> Rule {
        match self {
            Self::OnPower => Rule::GroundOnPower,
            Self::NoGround => Rule::NoGroundSymbol,
        }
    }

    /// The fix: a ground symbol on the pin, for a net with none.
    fn fix(self, page: usize, at: Pt, net: &crate::netlist::Net) -> Option<Fix> {
        let name = if net.is_named {
            net.name.as_str()
        } else {
            "GND"
        };
        (self == Self::NoGround).then(|| Fix::AddGroundSymbol {
            page,
            at,
            net: name.to_string(),
        })
    }

    /// What the design check says about ground pin `pin` on net `net`.
    fn message(self, net: &str, pin: &str) -> String {
        match self {
            Self::OnPower => format!("Ground pin {pin} is on power net {net}"),
            Self::NoGround => format!("Net {net} has ground pins but no ground symbol ({pin})"),
        }
    }
}

/// The trouble with ground pins on a net whose labels have `styles`, if any.
fn ground_problem(styles: &[NetStyle]) -> Option<(Severity, GroundProblem)> {
    if styles.iter().any(|s| is_power(*s)) {
        Some((Severity::Error, GroundProblem::OnPower))
    } else if !styles.iter().any(|s| is_ground(*s)) {
        Some((Severity::Warning, GroundProblem::NoGround))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Page, PartInfo};

    fn pt(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    fn pin(x: f64, y: f64, number: i32) -> Primitive {
        let mut p = Primitive::new(PrimitiveKind::Pin, vec![pt(x, y)]);
        p.number = number;
        p.radius = 10.0;
        p
    }

    fn part(prefix: &str, index: Option<i32>) -> Part {
        let info = PartInfo {
            prefix: prefix.to_string(),
            index,
            ..PartInfo::default()
        };
        Part::new(vec![pin(0.0, 0.0, 1)], Some(info))
    }

    fn drawing(parts: Vec<Part>) -> Drawing {
        Drawing {
            pages: vec![Page {
                name: "1".into(),
                parts,
                board: None,
                ..Page::default()
            }],
            ..Drawing::default()
        }
    }

    fn bus_drawing() -> Drawing {
        let mut bus = Primitive::new(PrimitiveKind::Bus, vec![pt(0.0, 0.0), pt(50.0, 0.0)]);
        bus.text = "D[0..1]".into();
        let wire = |x: f64| {
            Part::new(
                vec![Primitive::new(
                    PrimitiveKind::Wire,
                    vec![pt(x, 0.0), pt(x, 10.0)],
                )],
                None,
            )
        };
        let label = |name: &str, x: f64| {
            let mut item = Primitive::new(PrimitiveKind::NetLabel, vec![pt(x, 10.0)]);
            item.text = name.into();
            Part::new(vec![item], None)
        };
        drawing(vec![
            Part::new(vec![bus], None),
            wire(10.0),
            label("D0", 10.0),
            wire(20.0),
            label("SDA", 20.0),
            wire(30.0),
        ])
    }

    #[test]
    fn what_leaves_a_bus_should_be_on_it_and_named() {
        let issues = DesignCheck::run(&bus_drawing());
        let rules = |rule: Rule| issues.iter().filter(|i| i.rule == rule).collect::<Vec<_>>();
        let strangers = rules(Rule::NotOnBus);
        assert_eq!(strangers.len(), 1);
        assert!(
            strangers[0].message.starts_with("SDA leaves Bus D[0..1]"),
            "{}",
            strangers[0].message
        );
        assert_eq!(rules(Rule::UnnamedBusEntry).len(), 1);
        // Ends on the bus aren't loose.
        assert!(issues
            .iter()
            .filter(|i| i.rule == Rule::LooseWireEnd)
            .all(|i| i.point.y > 5.0));
    }

    #[test]
    fn tidying_leaves_a_bus_entry_alone() {
        let mut d = bus_drawing();
        let before = d.pages[0].parts[1].items[0].points.clone();
        let _ = d.pages[0].tidy_wires();
        let after = d.pages[0]
            .parts
            .iter()
            .find(|p| {
                p.items[0].kind == PrimitiveKind::Wire && p.items[0].points.contains(&pt(10.0, 0.0))
            })
            .map(|p| p.items[0].points.clone());
        assert_eq!(after, Some(before));
    }

    #[test]
    fn flags_an_unconnected_pin() {
        let d = drawing(vec![part("R", Some(1))]);
        let issues = DesignCheck::run(&d);
        assert!(issues
            .iter()
            .any(|i| i.message.contains("is not connected")));
    }

    /// U1, whose one pin (at the origin) is a ground pin, and a net label of
    /// `style` on that pin.
    fn grounded(style: NetStyle, net: &str) -> Drawing {
        let mut chip = part("U", Some(1));
        chip.items[0].pin_type = Some(PinType::Ground);
        let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![pt(0.0, 0.0)]);
        label.text = net.to_string();
        label.net_style = Some(style);
        drawing(vec![chip, Part::new(vec![label], None)])
    }

    #[test]
    fn ground_pins_want_a_ground_symbol_and_no_power_symbol() {
        let about_ground = |i: &DesignIssue| i.message.to_lowercase().contains("ground pin");
        let fine = DesignCheck::run(&grounded(NetStyle::Ground, "GND"));
        assert!(!fine.iter().any(about_ground));

        let plain = DesignCheck::run(&grounded(NetStyle::Label, "GND"));
        assert!(plain
            .iter()
            .any(|i| i.message.contains("has ground pins but no ground symbol")));

        let shorted = DesignCheck::run(&grounded(NetStyle::PowerBar, "3V3"));
        let error = shorted.iter().find(|i| i.severity == Severity::Error);
        assert!(error.is_some_and(|i| i.message.contains("Ground pin U1-1 is on power net 3V3")));
    }

    #[test]
    fn the_ground_rule_reads_the_labels() {
        use NetStyle::*;
        assert_eq!(ground_problem(&[Ground]), None);
        assert_eq!(ground_problem(&[Chassis, Label]), None);
        assert_eq!(
            ground_problem(&[]),
            Some((Severity::Warning, GroundProblem::NoGround))
        );
        assert_eq!(
            ground_problem(&[Ground, PowerArrow]),
            Some((Severity::Error, GroundProblem::OnPower))
        );
    }

    #[test]
    fn flags_missing_and_duplicate_references() {
        let d = drawing(vec![
            part("R", Some(1)),
            part("R", Some(1)),
            part("U", None),
        ]);
        let issues = DesignCheck::run(&d);
        assert!(issues.iter().any(|i| i.message.contains("is used 2 times")));
        assert!(issues.iter().any(|i| i.message.contains("has no number")));
    }

    fn unit(group: Uuid, number: u8, index: Option<i32>, x: f64) -> Part {
        let mut part = part("U", index);
        part.items[0].points[0] = pt(x, 0.0);
        part.unit = Some(crate::model::Unit {
            group,
            number,
            count: 4,
            name: String::new(),
        });
        part
    }

    #[test]
    fn units_of_one_part_share_a_reference_without_a_duplicate() {
        let group = Uuid::new_v4();
        let d = drawing(vec![
            unit(group, 1, Some(1), 0.0),
            unit(group, 2, Some(1), 20.0),
        ]);
        let issues = DesignCheck::run(&d);
        assert!(
            !issues.iter().any(|i| i.message.contains("is used")),
            "{issues:?}"
        );
    }

    #[test]
    fn two_physical_parts_with_one_reference_are_still_duplicates() {
        let d = drawing(vec![
            unit(Uuid::new_v4(), 1, Some(1), 0.0),
            unit(Uuid::new_v4(), 1, Some(1), 20.0),
        ]);
        let issues = DesignCheck::run(&d);
        assert!(issues.iter().any(|i| i.message.contains("is used 2 times")));
    }

    #[test]
    fn an_unnumbered_multi_unit_part_warns_once() {
        let group = Uuid::new_v4();
        let d = drawing(vec![unit(group, 1, None, 0.0), unit(group, 2, None, 20.0)]);
        let issues = DesignCheck::run(&d);
        let missing = issues
            .iter()
            .filter(|i| i.message.contains("has no number"))
            .count();
        assert_eq!(missing, 1, "{issues:?}");
    }
}
