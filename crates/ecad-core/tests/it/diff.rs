//! Visual diff (S8): parts and nets added, removed and changed.

use ecad_core::diff::{compare, Kind};
use ecad_core::{Drawing, Page, Part, PartInfo, Primitive, PrimitiveKind, Pt, Transform};

fn pt(x: f64, y: f64) -> Pt {
    Pt::new(x, y)
}

fn pin(x: f64, y: f64, number: i32) -> Primitive {
    let mut p = Primitive::new(PrimitiveKind::Pin, vec![pt(x, y)]);
    p.number = number;
    p.radius = 10.0;
    p
}

/// Pin 1 at (x-20, y), pin 2 at (x+20, y).
fn resistor(x: f64, y: f64, index: i32, value: &str) -> Part {
    let info = PartInfo {
        prefix: "R".into(),
        index: Some(index),
        value: value.into(),
        ..PartInfo::default()
    };
    Part::new(vec![pin(x - 20.0, y, 1), pin(x + 20.0, y, 2)], Some(info))
}

fn wire(points: &[Pt]) -> Part {
    Part::new(
        vec![Primitive::new(PrimitiveKind::Wire, points.to_vec())],
        None,
    )
}

fn label(name: &str, at: Pt) -> Part {
    let mut l = Primitive::new(PrimitiveKind::NetLabel, vec![at]);
    l.text = name.to_string();
    Part::new(vec![l], None)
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

/// R1 and R2 joined by a wire on net VIN; R3 off on its own.
fn before() -> Drawing {
    drawing(vec![
        resistor(0.0, 0.0, 1, "10k"),
        resistor(100.0, 0.0, 2, "10k"),
        wire(&[pt(20.0, 0.0), pt(80.0, 0.0)]),
        label("VIN", pt(50.0, 0.0)),
        resistor(0.0, 100.0, 3, "1k"),
    ])
}

#[test]
fn the_same_drawing_has_no_changes() {
    let d = before();
    let diff = compare(&d, &d);
    assert!(diff.is_empty(), "{diff:?}");
    assert_eq!(diff.summary(), "No changes");
}

#[test]
fn parts_added_removed_and_changed_are_listed() {
    let old = before();
    let mut new = old.clone();
    let parts = &mut new.pages[0].parts;
    // R1's value changes, R3 is removed, R4 is added, R2 moves.
    parts[0].info.as_mut().unwrap().value = "4k7".into();
    parts.remove(4);
    parts.push(resistor(200.0, 100.0, 4, "100"));
    parts[1].move_by(pt(0.0, 10.0));
    let diff = compare(&old, &new);
    let texts: Vec<String> = diff.parts.iter().map(|p| p.text()).collect();
    assert_eq!(
        texts,
        ["R1: value 10k → 4k7", "R2: moved", "R3 removed", "R4 added"]
    );
    assert_eq!(diff.parts[2].kind, Kind::Removed);
}

#[test]
fn pins_joining_and_leaving_a_net_are_listed() {
    let old = before();
    let mut new = old.clone();
    // R3's pin 2 wired to R1's pin 1 starts a new net; R2 leaves VIN
    // (its wire end pulled back).
    new.pages[0]
        .parts
        .push(wire(&[pt(-20.0, 0.0), pt(-20.0, 100.0)]));
    new.pages[0].parts[2] = wire(&[pt(20.0, 0.0), pt(60.0, 0.0)]);
    let diff = compare(&old, &new);
    let texts: Vec<String> = diff.nets.iter().map(|n| n.text()).collect();
    assert!(texts.iter().any(|t| t == "VIN: R2.1 left"), "{texts:?}");
    let added = diff
        .nets
        .iter()
        .find(|n| n.kind == Kind::Added)
        .expect("a new net");
    assert_eq!(added.joined, ["R1.1", "R3.1"]);
    assert_eq!(diff.parts.len(), 0);
}

#[test]
fn a_renamed_net_says_so() {
    let old = before();
    let mut new = old.clone();
    new.pages[0].parts[3] = label("VBAT", pt(50.0, 0.0));
    let diff = compare(&old, &new);
    let texts: Vec<String> = diff.nets.iter().map(|n| n.text()).collect();
    assert_eq!(texts, ["VBAT: renamed from VIN"]);
}

#[test]
fn a_drawing_is_read_back_at_a_commit() {
    use ecad_core::diff::{read_at_commit, versions};
    use ecad_core::document::save_drawing_as;
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("ecad-diff-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let git = |args: &[&str]| {
        let ok = Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    let path = dir.join("a.ecad");
    let old = before();
    save_drawing_as(&old, &path, true).unwrap();
    git(&["add", "a.ecad"]);
    git(&["commit", "-q", "-m", "First"]);
    let mut new = old.clone();
    new.pages[0].parts.remove(4);
    save_drawing_as(&new, &path, false).unwrap();
    git(&["commit", "-q", "-am", "Drop R3"]);

    let list = versions(&path, 10);
    let summaries: Vec<&str> = list.iter().map(|v| v.summary.as_str()).collect();
    assert_eq!(summaries, ["Drop R3", "First"]);
    let back = read_at_commit(&path, &list[1].rev).unwrap();
    assert_eq!(back, old);
    std::fs::remove_dir_all(&dir).ok();
}
