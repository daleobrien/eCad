use super::*;
use crate::model::{Page, Part, PartInfo, Primitive};
use crate::pin_net::{connect_pin, label_style};

fn pins() -> Vec<(i32, String)> {
    vec![
        (1, "VDD".into()),
        (2, "GND".into()),
        (3, "PB7/SDA".into()),
        (4, "NRST".into()),
        (5, "VDD".into()),
    ]
}

#[test]
fn values_read_with_their_prefixes() {
    let close = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < b * 1e-9);
    assert!(close(parse_value("100n", "f"), 100e-9));
    assert!(close(parse_value("100nF", "f"), 100e-9));
    assert!(close(parse_value("0.1 µF", "f"), 100e-9));
    assert!(close(parse_value("4k7", "ohm"), 4700.0));
    assert!(close(parse_value("10 kΩ", "ohm"), 10e3));
    assert!(close(parse_value("1R5", "ohm"), 1.5));
    assert!(close(parse_value("470R", "ohm"), 470.0));
    assert!(close(parse_value("3.6V", "v"), 3.6));
    assert!(close(parse_value("2mm", "mm"), 2.0));
    assert_eq!(parse_value("abc", "f"), None);
    assert_eq!(parse_value("", "f"), None);
}

#[test]
fn values_show_with_a_prefix() {
    assert_eq!(show_value(100e-9, "F"), "100 nF");
    assert_eq!(show_value(4700.0, "Ω"), "4.7 kΩ");
    assert_eq!(show_value(3.6, "V"), "3.6 V");
}

#[test]
fn a_decoupling_line_names_every_pin_of_that_name() {
    let fact = parse("100nF on VDD within 2mm | Datasheet 8.1", &pins()).unwrap();
    assert_eq!(fact.pins, [1, 5]);
    assert_eq!(fact.source, "Datasheet 8.1");
    match fact.what {
        What::Decoupling { farads, within } => {
            assert!((farads - 100e-9).abs() < 1e-15);
            assert_eq!(within, Some(2.0));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn pulls_ratings_and_supplies_read() {
    let p = pins();
    assert_eq!(
        parse("pull-up 10k on NRST", &p).unwrap().what,
        What::PullUp { ohms: Some(10e3) }
    );
    assert_eq!(
        parse("Pull-down on 4", &p).unwrap().what,
        What::PullDown { ohms: None }
    );
    // A name with a slash answers to each part.
    assert_eq!(parse("max 3.6V on SDA", &p).unwrap().pins, [3]);
    assert_eq!(
        parse("max 3.6V on SDA", &p).unwrap().what,
        What::Rated {
            min: None,
            max: 3.6
        }
    );
    assert_eq!(
        parse("rated -0.3..3.6V on 3", &p).unwrap().what,
        What::Rated {
            min: Some(-0.3),
            max: 3.6
        }
    );
    assert_eq!(
        parse("supply 1.8..3.6V on VDD", &p).unwrap().what,
        What::Supply { min: 1.8, max: 3.6 }
    );
    assert_eq!(
        parse("supply 1.8-3.6 V on VDD", &p).unwrap().what,
        What::Supply { min: 1.8, max: 3.6 }
    );
}

#[test]
fn lines_that_cant_be_read_say_why() {
    let p = pins();
    assert!(parse("100nF", &p).unwrap_err().contains("which pins"));
    assert!(parse("100nF on VBAT", &p).unwrap_err().contains("VBAT"));
    assert!(parse("something on VDD", &p).is_err());
}

#[test]
fn facts_survive_saving() {
    let fact = parse("100nF on VDD within 2mm | Table 5", &pins()).unwrap();
    let json = serde_json::to_string(&fact).unwrap();
    assert!(json.contains("\"kind\":\"decoupling\""), "{json}");
    let back: Fact = serde_json::from_str(&json).unwrap();
    assert_eq!(back, fact);
}

#[test]
fn a_fact_describes_itself_with_its_source() {
    let fact = parse("100nF on VDD within 2mm | Table 5", &pins()).unwrap();
    assert_eq!(
        fact.describe(&pins()),
        "100 nF from VDD (1), VDD (5) to ground, within 2 mm — Table 5"
    );
}

/// A part `prefix` with pins numbered from 1, each `name`, spread down at
/// `x`, and `facts`.
fn part(prefix: &str, index: i32, x: f64, value: &str, names: &[&str], facts: Vec<Fact>) -> Part {
    let items = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut p = Primitive::new(PrimitiveKind::Pin, vec![Pt::new(x, -20.0 * i as f64)]);
            p.number = i as i32 + 1;
            p.text = name.to_string();
            p.radius = 5.0;
            p
        })
        .collect();
    Part::new(
        items,
        Some(PartInfo {
            prefix: prefix.into(),
            index: Some(index),
            value: value.into(),
            facts,
            ..PartInfo::default()
        }),
    )
}

/// A drawing of `parts`, each pin joined by name to the net in `nets`
/// (part index, pin index, net).
fn wired(parts: Vec<Part>, nets: &[(usize, usize, &str)]) -> Drawing {
    let ids: Vec<Uuid> = parts.iter().map(|p| p.id).collect();
    let mut drawing = Drawing {
        pages: vec![Page {
            name: "1".into(),
            parts,
            ..Page::default()
        }],
        ..Drawing::default()
    };
    for &(part, pin, net) in nets {
        let style = label_style(&drawing, net);
        connect_pin(&mut drawing.pages[0], ids[part], pin, net, style);
    }
    drawing
}

fn mcu(facts: &[&str]) -> Part {
    let names = ["VDD", "GND", "SDA", "NRST", "VDD"];
    let pins: Vec<(i32, String)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (i as i32 + 1, n.to_string()))
        .collect();
    let facts = facts.iter().map(|f| parse(f, &pins).unwrap()).collect();
    part("U", 1, 0.0, "", &names, facts)
}

fn found(drawing: &Drawing) -> Vec<Problem> {
    problems(drawing, &Netlist::new(drawing))
}

#[test]
fn each_supply_pin_wants_its_own_capacitor() {
    let u = mcu(&["100nF on VDD | 8.1"]);
    let c1 = part("C", 1, 100.0, "100n", &["1", "2"], Vec::new());
    let mut nets = vec![
        (0, 0, "+3V3"),
        (0, 1, "GND"),
        (0, 4, "+3V3"),
        (1, 0, "+3V3"),
        (1, 1, "GND"),
    ];
    let one = wired(vec![u.clone(), c1.clone()], &nets);
    let p = found(&one);
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].kind, Kind::Unmet);
    assert!(
        p[0].message.contains("U1 VDD needs 100 nF to ground (8.1)"),
        "{}",
        p[0].message
    );

    let c2 = part("C", 2, 200.0, "0.1u", &["1", "2"], Vec::new());
    nets.extend([(2, 0, "+3V3"), (2, 1, "GND")]);
    assert!(found(&wired(vec![u, c1, c2], &nets)).is_empty());
}

#[test]
fn a_capacitor_far_off_the_value_doesnt_count() {
    let u = mcu(&["100nF on 1"]);
    let c = part("C", 1, 100.0, "10u", &["1", "2"], Vec::new());
    let d = wired(vec![u, c], &[(0, 0, "+3V3"), (1, 0, "+3V3"), (1, 1, "GND")]);
    assert_eq!(found(&d).len(), 1);
}

#[test]
fn a_pull_up_goes_to_a_supply_and_a_pull_down_to_ground() {
    let u = mcu(&["pull-up 10k on NRST", "pull-down on SDA"]);
    let r1 = part("R", 1, 100.0, "10k", &["1", "2"], Vec::new());
    let r2 = part("R", 2, 200.0, "4k7", &["1", "2"], Vec::new());
    let d = wired(
        vec![u.clone(), r1.clone(), r2.clone()],
        &[
            (0, 3, "RESET"),
            (1, 0, "RESET"),
            (1, 1, "+3V3"),
            (0, 2, "SDA"),
            (2, 0, "SDA"),
            (2, 1, "GND"),
        ],
    );
    assert!(found(&d).is_empty(), "{:?}", found(&d));

    // The pull-down to a supply instead is no pull-down.
    let d = wired(
        vec![u, r1, r2],
        &[
            (0, 3, "RESET"),
            (1, 0, "RESET"),
            (1, 1, "+3V3"),
            (0, 2, "SDA"),
            (2, 0, "SDA"),
            (2, 1, "+3V3"),
        ],
    );
    let p = found(&d);
    assert_eq!(p.len(), 1);
    assert!(
        p[0].message.contains("needs a pull-down"),
        "{}",
        p[0].message
    );
}

#[test]
fn ratings_and_supply_ranges_check_the_rail() {
    let u = mcu(&["max 3.6V on SDA | Abs max", "supply 1.8..3.6V on 1"]);
    let d = wired(vec![u.clone()], &[(0, 2, "+5V"), (0, 0, "+3V3")]);
    let p = found(&d);
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].kind, Kind::OverRating);
    assert!(p[0].message.ends_with("(Abs max)"), "{}", p[0].message);

    let d = wired(vec![u], &[(0, 2, "+3V3"), (0, 0, "+5V")]);
    let p = found(&d);
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].kind, Kind::WrongRail);
}

#[test]
fn an_unwired_pin_says_nothing() {
    let d = wired(vec![mcu(&["100nF on VDD", "pull-up on NRST"])], &[]);
    assert!(found(&d).is_empty());
}

#[test]
fn pasted_lines_are_read_one_by_one() {
    let text = "100nF on VDD | 8.1\n\n  pull-up on NRST\nsomething odd on VDD\n";
    let (facts, wrong) = parse_lines(text, &pins());
    assert_eq!(facts.len(), 2);
    assert_eq!(wrong.len(), 1);
    assert!(
        wrong[0].starts_with("\"something odd on VDD\""),
        "{}",
        wrong[0]
    );
}

/// Apply every fix found in `drawing`, once.
fn apply_fixes(drawing: &mut Drawing) -> usize {
    let fixes: Vec<Fix> = found(drawing).into_iter().filter_map(|p| p.fix).collect();
    for fix in &fixes {
        assert!(fix.apply(drawing));
    }
    fixes.len()
}

#[test]
fn the_fix_for_missing_decoupling_meets_it() {
    let u = mcu(&["100nF on VDD | 8.1"]);
    let mut d = wired(vec![u], &[(0, 0, "+3V3"), (0, 1, "GND"), (0, 4, "+3V3")]);
    let p = found(&d);
    assert_eq!(p.len(), 2);
    let fix = p[0].fix.as_ref().expect("a fix");
    assert_eq!(fix.label(), "Add 100nF");
    assert_eq!(apply_fixes(&mut d), 2);
    assert!(found(&d).is_empty(), "{:?}", found(&d));
}

#[test]
fn the_fix_for_a_pull_up_goes_to_the_parts_own_rail() {
    let u = mcu(&["pull-up 4k7 on NRST", "supply 1.8..3.6V on VDD"]);
    let mut d = wired(vec![u], &[(0, 0, "+3V3"), (0, 3, "RESET")]);
    assert_eq!(apply_fixes(&mut d), 1);
    assert!(found(&d).is_empty(), "{:?}", found(&d));
    let netlist = Netlist::new(&d);
    let r = d.pages[0]
        .parts
        .iter()
        .find(|p| p.info.as_ref().is_some_and(|i| i.prefix == "R"))
        .expect("a resistor");
    assert_eq!(r.info.as_ref().unwrap().value, "4.7kΩ");
    let nets: Vec<&str> = (0..2)
        .map(|item| {
            let n = netlist.net_of[&ItemRef { part: r.id, item }];
            netlist.nets[n].name.as_str()
        })
        .collect();
    assert_eq!(nets, ["RESET", "+3V3"]);
}

#[test]
fn a_pin_on_an_unnamed_net_is_named_for_the_fix() {
    let mut u = mcu(&["pull-down on SDA"]);
    u.items[2].points[0] = Pt::new(0.0, -40.0);
    let end = u.items[2].points[0];
    let stub = Part::new(
        vec![Primitive::new(
            PrimitiveKind::Wire,
            vec![end, end + Pt::new(-30.0, 0.0)],
        )],
        None,
    );
    let mut d = wired(vec![u, stub], &[]);
    assert_eq!(apply_fixes(&mut d), 1);
    assert!(found(&d).is_empty(), "{:?}", found(&d));
    assert!(d.pages[0]
        .parts
        .iter()
        .flat_map(|p| p.items.iter())
        .any(|i| i.kind == PrimitiveKind::NetLabel && i.text == "U1_SDA"));
}

#[test]
fn no_rail_no_pull_up_fix() {
    let u = mcu(&["pull-up on NRST"]);
    let d = wired(vec![u], &[(0, 3, "RESET")]);
    let p = found(&d);
    assert_eq!(p.len(), 1);
    assert!(p[0].fix.is_none());
}

#[test]
fn a_fix_stands_clear_of_whats_on_the_sheet() {
    use crate::primitive::Extent;
    let u = mcu(&["100nF on VDD"]);
    let d = wired(vec![u], &[(0, 0, "+3V3"), (0, 1, "GND"), (0, 4, "+3V3")]);
    let p = found(&d);
    let Some(Fix::AddParts { parts, .. }) = p[0].fix.as_ref() else {
        panic!("no fix");
    };
    let overlap = |a: crate::geometry::Rect, b: crate::geometry::Rect| {
        a.min_x() < b.max_x()
            && b.min_x() < a.max_x()
            && a.min_y() < b.max_y()
            && b.min_y() < a.max_y()
    };
    for added in parts {
        for there in &d.pages[0].parts {
            assert!(!overlap(added.bounds(), there.bounds()));
        }
    }
}

#[test]
fn a_crystal_wants_a_load_capacitor_on_each_side() {
    let pins = vec![(1, "XIN".to_string()), (2, "XOUT".to_string())];
    let fact = parse("load 12pF on XIN, XOUT | 6.3", &pins).unwrap();
    assert_eq!(fact.what, What::Load { farads: 12e-12 });
    assert_eq!(fact.pins, [1, 2]);
    assert_eq!(
        fact.describe(&pins),
        "12 pF load capacitor from XIN (1), XOUT (2) to ground — 6.3"
    );
    let y = part("Y", 1, 0.0, "", &["XIN", "XOUT"], vec![fact]);
    let c1 = part("C", 1, 100.0, "12p", &["1", "2"], Vec::new());
    let mut d = wired(
        vec![y, c1],
        &[
            (0, 0, "OSC_IN"),
            (0, 1, "OSC_OUT"),
            (1, 0, "OSC_IN"),
            (1, 1, "GND"),
        ],
    );
    let p = found(&d);
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(
        p[0].message.contains("Y1 XOUT needs 12 pF load capacitor"),
        "{}",
        p[0].message
    );
    assert_eq!(apply_fixes(&mut d), 1);
    assert!(found(&d).is_empty());
}

#[test]
fn a_power_delivery_chip_has_the_pull_downs_inside() {
    let pins = vec![(1, "CC1".to_string())];
    let fact = parse("pull-down 5.1k on CC1 | USB Type-C", &pins).unwrap();
    let socket = || part("J", 1, 0.0, "", &["CC1"], vec![fact.clone()]);
    let alone = wired(vec![socket()], &[(0, 0, "CC1")]);
    assert_eq!(found(&alone).len(), 1);
    // A chip with another sort of pin there hasn't.
    for (name, wrong) in [("CC1", 0), ("IO4", 1)] {
        let chip = part("U", 1, 100.0, "", &[name], Vec::new());
        let d = wired(vec![socket(), chip], &[(0, 0, "CC1"), (1, 0, "CC1")]);
        assert_eq!(found(&d).len(), wrong, "{name}");
    }
}
