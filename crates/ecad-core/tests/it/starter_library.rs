//! The starter library (`Library/`) is fit to build boards from: every part
//! has a footprint with a pad for each of its pins, sits on the grid and says
//! what it is.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ecad_core::document::{inspect, load_part, FOOTPRINT_VERSION, PART_VERSION};
use ecad_core::footprint::{Footprint, Pad};
use ecad_core::footprints;
use ecad_core::model::{LabelField, Part, PrimitiveKind};
use ecad_core::part_search::{give_value, Entry, Query};

/// Sheet millimetres between the points a pin's end may be on.
const PITCH: f64 = 10.0;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Library")
}

/// Every file with `extension` in `dir` and the folders in it.
fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path, extension));
        } else if path.extension().is_some_and(|e| e == extension) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// What `wrong` finds in each library part, with the part's path.
fn faults(wrong: impl Fn(&Part) -> Vec<String>) -> Vec<String> {
    let root = root();
    let parts = files(&root, "ecadpart");
    assert!(!parts.is_empty());
    let mut faults = Vec::new();
    for path in parts {
        let part = load_part(&path).unwrap();
        let name = path.strip_prefix(&root).unwrap().display().to_string();
        faults.extend(wrong(&part).iter().map(|fault| format!("{name}: {fault}")));
    }
    faults
}

fn footprint(part: &Part) -> Option<Footprint> {
    footprints::find(&root(), &part.info.as_ref()?.footprint)
}

/// The part's pins: number and end, over all its units.
fn pins(part: &Part) -> Vec<(i32, ecad_core::Pt)> {
    let units = part.units.iter().flat_map(|unit| &unit.items);
    let items: Vec<_> = if part.units.is_empty() {
        part.items.iter().collect()
    } else {
        units.collect()
    };
    let pins = items.iter().filter(|i| i.kind == PrimitiveKind::Pin);
    pins.map(|pin| (pin.number, pin.points[0])).collect()
}

/// A pad's half width and half height as it's turned, if that's by quarters.
fn half_size(pad: &Pad) -> (f64, f64) {
    let (w, h) = (pad.size.width() / 2.0, pad.size.height() / 2.0);
    if pad.rotation.sin().abs() > 0.7 {
        (h, w)
    } else {
        (w, h)
    }
}

#[test]
fn every_part_has_a_footprint() {
    let faults = faults(|part| match footprint(part) {
        Some(_) => vec![],
        None => vec!["no footprint".into()],
    });
    assert_eq!(faults, Vec::<String>::new());
}

#[test]
fn every_pin_has_a_pad_and_every_pad_a_pin() {
    let faults = faults(|part| {
        let Some(footprint) = footprint(part) else {
            return vec![];
        };
        // Pads numbered 0 join nothing: holes, and a crystal's case.
        let pads: BTreeSet<i32> = footprint.pads.iter().map(|p| p.number).collect();
        let pads: BTreeSet<i32> = pads.into_iter().filter(|n| *n != 0).collect();
        let pins: BTreeSet<i32> = pins(part).iter().map(|p| p.0).collect();
        let bare = pins
            .difference(&pads)
            .map(|n| format!("pin {n} has no pad"));
        let spare = pads
            .difference(&pins)
            .map(|n| format!("pad {n} has no pin"));
        bare.chain(spare).collect()
    });
    assert_eq!(faults, Vec::<String>::new());
}

#[test]
fn pins_are_numbered_once_and_end_on_the_grid() {
    let faults = faults(|part| {
        let mut seen = BTreeSet::new();
        let mut faults = Vec::new();
        for (number, end) in pins(part) {
            if !seen.insert(number) {
                faults.push(format!("two pins are numbered {number}"));
            }
            if end.distance(end.snapped(PITCH)) > 1e-6 {
                faults.push(format!("pin {number} is off the grid"));
            }
        }
        faults
    });
    assert_eq!(faults, Vec::<String>::new());
}

#[test]
fn every_part_says_what_it_is() {
    let faults = faults(|part| {
        let Some(info) = &part.info else {
            return vec!["no details".into()];
        };
        let mut faults = Vec::new();
        if info.prefix.is_empty() {
            faults.push("no prefix".into());
        }
        if info.description.is_empty() {
            faults.push("no description".into());
        }
        if info.name.is_empty() && info.value.is_empty() {
            faults.push("no name or value".into());
        }
        if info.index.is_some() {
            faults.push("already numbered".into());
        }
        faults
    });
    assert_eq!(faults, Vec::<String>::new());
}

#[test]
fn pads_of_different_numbers_never_touch() {
    let mut faults = Vec::new();
    for path in files(&root().join("Footprints"), "ecadfoot") {
        let footprint = ecad_core::document::load_footprint(&path).unwrap();
        for (i, a) in footprint.pads.iter().enumerate() {
            for b in &footprint.pads[i + 1..] {
                let one_face = a.back == b.back || a.drill.is_some() || b.drill.is_some();
                // A hole numbered 0 may cut into a pad beside it.
                if a.number == b.number || a.number == 0 || b.number == 0 || !one_face {
                    continue;
                }
                let (a_half, b_half) = (half_size(a), half_size(b));
                let across = (a.center.x - b.center.x).abs() - a_half.0 - b_half.0;
                let along = (a.center.y - b.center.y).abs() - a_half.1 - b_half.1;
                if across.max(along) < 1e-6 {
                    let name = &footprint.name;
                    faults.push(format!("{name}: pads {} and {}", a.number, b.number));
                }
            }
        }
    }
    assert_eq!(faults, Vec::<String>::new());
}

/// The two pins on each long side of a push button are joined inside it, so
/// numbering them 1 and 2 would leave it pressed for good.
#[test]
fn a_push_buttons_joined_pins_share_a_number() {
    for name in ["Tactile 6x6 mm", "Tactile 3x4 mm SMD"] {
        let footprint = footprints::find(&root(), name).unwrap();
        assert_eq!(footprint.pads.len(), 4, "{name}");
        for pad in &footprint.pads {
            assert_eq!(pad.number, if pad.center.y > 0.0 { 1 } else { 2 }, "{name}");
        }
    }
}

/// A part gives a footprint's name alone, so its folder can't tell two apart.
#[test]
fn every_footprint_is_in_a_folder_and_has_a_name_of_its_own() {
    let listed = footprints::list(&root());
    let every = files(&root().join("Footprints"), "ecadfoot").len();
    assert_eq!(listed.len(), every, "two have the same name");
    let loose: Vec<_> = listed.iter().filter(|f| !f.rel.contains('/')).collect();
    assert!(loose.is_empty(), "{loose:?}");
}

#[test]
fn files_are_named_for_their_footprint_and_in_todays_format() {
    let root = root();
    for path in files(&root, "ecadfoot") {
        let footprint = ecad_core::document::load_footprint(&path).unwrap();
        let stem = path.file_stem().unwrap().to_string_lossy();
        assert_eq!(footprint.name, stem);
        let info = inspect(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(info.version, FOOTPRINT_VERSION, "{stem}");
    }
    for path in files(&root, "ecadpart") {
        let info = inspect(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(info.version, PART_VERSION, "{}", path.display());
    }
}

#[test]
fn a_value_and_a_description_both_find_something_to_drag_out() {
    let root = root();
    let paths = files(&root, "ecadpart");
    let parts: Vec<Part> = paths.iter().map(|p| load_part(p).unwrap()).collect();
    let names = paths.iter().map(|p| p.strip_prefix(&root).unwrap());
    let entries: Vec<Entry> = names
        .zip(&parts)
        .map(|(name, part)| Entry::new(&name.to_string_lossy(), Some(part)))
        .collect();

    let bluetooth = Query::new("bluetooth");
    assert!(entries.iter().any(|entry| bluetooth.matches(entry)));

    for (typed, prefix, size, value) in [
        ("4.7k 0603", "R", "0603", "4.7kΩ"),
        ("4k7", "R", "0805", "4.7kΩ"),
        ("100n 0402", "C", "0402", "100nF"),
        ("22uH", "L", "0805", "22µH"),
    ] {
        let offers = Query::new(typed).offers(&entries);
        let mut part = parts[offers[0].index].clone();
        give_value(&mut part, &offers[0].value);
        let info = part.info.as_ref().unwrap();
        assert_eq!(info.prefix, prefix, "{typed}");
        assert_eq!(info.footprint, size, "{typed}");
        assert_eq!(info.value, value, "{typed}");
        let shown = |i: &&ecad_core::model::Primitive| i.field == Some(LabelField::Value);
        let label = part.items.iter().find(shown).unwrap();
        assert_eq!(label.text, value, "{typed}");
    }
}
