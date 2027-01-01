use std::collections::HashMap;

use super::*;
use crate::model::{NetStyle, Page, Part, PartInfo, PinType, Primitive, PrimitiveKind};

fn pin(x: f64, y: f64, number: i32) -> Primitive {
    let mut p = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, y)]);
    p.number = number;
    p.radius = 10.0;
    p
}

fn part(prefix: &str, index: i32) -> Part {
    let info = PartInfo {
        prefix: prefix.to_string(),
        index: Some(index),
        ..PartInfo::default()
    };
    Part::new(vec![pin(0.0, 0.0, 1)], Some(info))
}

fn drawing(parts: Vec<Part>) -> Drawing {
    Drawing {
        pages: vec![Page {
            name: "1".into(),
            parts,
            ..Page::default()
        }],
        ..Drawing::default()
    }
}

fn check(d: &Drawing) -> Report {
    run(d, &HashMap::new(), None)
}

#[test]
fn an_unconnected_pin_has_a_reason_a_key_and_a_fix() {
    let mut d = drawing(vec![part("R", 1)]);
    let report = check(&d);
    let issue = report
        .open
        .iter()
        .find(|i| i.rule == Rule::UnconnectedPin)
        .expect("unconnected pin");
    assert!(issue.key.starts_with("unconnected:R1-1"), "{}", issue.key);
    assert!(!issue.rule.why().is_empty());
    let fix = issue.fix.clone().expect("a fix");
    assert_eq!(fix.label(), "Mark not connected");
    assert!(fix.apply(&mut d));
    assert!(!check(&d)
        .open
        .iter()
        .any(|i| i.rule == Rule::UnconnectedPin));
}

#[test]
fn a_waived_problem_moves_to_waived_with_its_reason() {
    let mut d = drawing(vec![part("R", 1)]);
    let key = check(&d).open[0].key.clone();
    d.waive(&key, "test point, left open");
    let report = check(&d);
    assert!(report.open.iter().all(|i| i.key != key));
    let (issue, reason) = &report.waived[0];
    assert_eq!(issue.key, key);
    assert_eq!(reason, "test point, left open");
    assert_eq!(report.status(), "All good");
}

#[test]
fn the_ground_symbol_fix_puts_one_on_the_pin() {
    let mut chip = part("U", 1);
    chip.items[0].pin_type = Some(PinType::Ground);
    let mut label = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::ORIGIN]);
    label.text = "GND".into();
    label.net_style = Some(NetStyle::Label);
    let mut d = drawing(vec![chip, Part::new(vec![label], None)]);
    let issue = check(&d)
        .open
        .into_iter()
        .find(|i| i.rule == Rule::NoGroundSymbol)
        .expect("no ground symbol");
    let fix = issue.fix.expect("a fix");
    assert!(matches!(&fix, Fix::AddGroundSymbol { net, .. } if net == "GND"));
    assert!(fix.apply(&mut d));
    assert!(!check(&d)
        .open
        .iter()
        .any(|i| i.rule == Rule::NoGroundSymbol));
}

#[test]
fn an_unnumbered_part_offers_annotate_which_the_app_does() {
    let mut d = drawing(vec![Part::new(
        vec![pin(0.0, 0.0, 1)],
        Some(PartInfo {
            prefix: "C".into(),
            ..PartInfo::default()
        }),
    )]);
    let issue = check(&d)
        .open
        .into_iter()
        .find(|i| i.rule == Rule::Unnumbered)
        .expect("unnumbered");
    assert_eq!(issue.fix, Some(Fix::Annotate));
    assert!(!Fix::Annotate.apply(&mut d));
}

#[test]
fn status_says_what_is_left() {
    let warning = |key: &str| Issue {
        severity: Severity::Warning,
        rule: Rule::LooseLabel,
        message: String::new(),
        place: Place::Sheet {
            page: 0,
            point: Pt::ORIGIN,
            part: None,
        },
        fix: None,
        key: key.into(),
        tracks: Vec::new(),
    };
    let mut error = warning("e");
    error.severity = Severity::Error;
    let report = Report {
        open: vec![error, warning("a"), warning("b")],
        waived: Vec::new(),
        unrouted: 7,
    };
    assert_eq!(report.status(), "7 to route · 1 error · 2 warnings");
    assert_eq!(Report::default().status(), "All good");
}

#[test]
fn a_problem_found_twice_is_listed_once() {
    // Two parts both numbered R1: each is reported, by its own key.
    let d = drawing(vec![part("R", 1), part("R", 1)]);
    let report = check(&d);
    let duplicates = report
        .open
        .iter()
        .filter(|i| i.rule == Rule::DuplicateReference)
        .count();
    assert_eq!(duplicates, 2);
    let keys: HashSet<&String> = report.open.iter().map(|i| &i.key).collect();
    assert_eq!(keys.len(), report.open.len());
}

#[test]
fn a_fix_key_names_the_fix_and_not_just_the_problem() {
    let fix_key = |d: &Drawing| {
        let open = check(d).open.into_iter();
        let mut unconnected = open.filter(|i| i.rule == Rule::UnconnectedPin);
        let issue = unconnected.next().expect("unconnected pin");
        (issue.key.clone(), issue.fix_key().expect("a fix"))
    };
    let (r1, r2) = (part("R", 1), part("R", 2));
    let (key, first) = fix_key(&drawing(vec![r1.clone()]));
    assert!(first.starts_with(&format!("{key}#")), "{first}");
    // The same each time it's checked.
    assert_eq!(fix_key(&drawing(vec![r1.clone()])).1, first);
    // R2 renumbered R1: the same problem by name, another pin's fix.
    let mut renamed = r2;
    renamed.info = r1.info;
    let (same, other) = fix_key(&drawing(vec![renamed]));
    assert_eq!(same, key);
    assert_ne!(other, first);
}
