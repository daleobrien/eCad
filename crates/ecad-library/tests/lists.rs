//! The lists and the library agree, and a list with a slip in it is refused
//! rather than made into a wrong part.

use ecad_core::model::{Part, Primitive, PrimitiveKind};
use ecad_library::{library_folder, make, make_from, Content, Made, State};

const PACKAGES: &str = "package P\n  description d\n  from f\n  pins 2\n  pitch 1\n  rows 6\n  pad 1 0.5\n  body 4 5\n";
const PART: &str = "part A/B\n  description d\n  maker m\n  datasheet l\n  checked c\n  in P\n  pin 1 VCC power\n  pin 2 GND ground\n";

fn one(packages: &str, parts: &str) -> Result<Vec<Made>, String> {
    make_from(packages, parts, &library_folder()).map_err(|e| format!("{e:#}"))
}

fn part<'a>(made: &'a [Made], path: &str) -> &'a Part {
    let file = made.iter().find(|m| m.path.to_str() == Some(path));
    match &file.unwrap().content {
        Content::Part(part) => part,
        Content::Footprint(_) => panic!("{path} is a footprint"),
    }
}

#[test]
fn the_library_is_as_listed() {
    let library = library_folder();
    let made = make(&library).unwrap();
    let wrong: Vec<_> = made
        .iter()
        .map(|file| (file.state(&library), file.path.display().to_string()))
        .filter(|(state, _)| *state != State::Same)
        .collect();
    assert!(
        wrong.is_empty(),
        "run `cargo run -p ecad-library -- build`: {wrong:?}"
    );
}

#[test]
fn making_it_again_changes_nothing() {
    let (a, b) = (one(PACKAGES, PART).unwrap(), one(PACKAGES, PART).unwrap());
    let contents = |made: Vec<Made>| made.into_iter().map(|m| m.content).collect::<Vec<_>>();
    assert_eq!(contents(a), contents(b));
}

#[test]
fn slips_in_a_part_are_refused() {
    let swap = |from: &str, to: &str| one(PACKAGES, &PART.replace(from, to)).unwrap_err();
    assert!(swap("in P", "in Q").contains("no footprint Q"));
    assert!(swap("pin 2 GND", "pin 3 GND").contains("aren't the pads"));
    assert!(swap("pin 2 GND", "pin 1 GND").contains("a number twice"));
    assert!(swap("GND ground", "GND grond").contains("no type grond"));
    assert!(swap("checked c", "cheked c").contains("isn't known"));
    assert!(swap("checked c", "prefix U").contains("no checked"));
    let fact = format!("{PART}  fact 100nF on VDD\n");
    assert!(one(PACKAGES, &fact).unwrap_err().contains("VDD"));
    let twice = format!("{PART}{PART}");
    assert!(one(PACKAGES, &twice).unwrap_err().contains("made twice"));
}

/// Drawn as another part, each pin keeps its place and takes its own
/// package's number.
#[test]
fn a_part_drawn_as_another_has_its_own_numbers() {
    let made = make(&library_folder()).unwrap();
    let fet = part(&made, "FET/N Channel/BSS138.SOT-23.ecadpart");
    let pins = fet.items.iter().filter(|i| i.kind == PrimitiveKind::Pin);
    let pins: Vec<_> = pins
        .map(|p| (p.text.as_str(), p.number, p.points[0].y))
        .collect();
    assert_eq!(pins, [("G", 1, 0.0), ("D", 3, 20.0), ("S", 2, -20.0)]);
}

/// A label shows its own part's name, not that of the part it's drawn as, and
/// is above or below the pins, where no wire runs.
#[test]
fn labels_are_the_parts_own_and_clear_of_its_wires() {
    for file in make(&library_folder()).unwrap() {
        let Content::Part(part) = &file.content else {
            continue;
        };
        let info = part.info.as_ref().unwrap();
        let pins = part.items.iter().filter(|i| i.kind == PrimitiveKind::Pin);
        let ys: Vec<f64> = pins.map(|p| p.points[0].y).collect();
        // A box of pins has its name below it, but others may have it beside.
        let drawn_as_another = item_count(part) > 1;
        for item in &part.items {
            let Some(field) = item.field else { continue };
            assert_eq!(item.text, info.text_for(field), "{}", file.path.display());
            let y = item.points[0].y;
            let clear = ys.iter().all(|p| y > *p) || ys.iter().all(|p| y < *p);
            assert!(clear || drawn_as_another, "{}", file.path.display());
        }
    }
}

/// How many lines and shapes `part` is drawn with: a box of pins is one.
fn item_count(part: &Part) -> usize {
    let drawn = |i: &&Primitive| i.kind != PrimitiveKind::Pin && i.field.is_none();
    part.items.iter().filter(drawn).count()
}

#[test]
fn a_power_pin_is_above_ground() {
    let made = make(&library_folder()).unwrap();
    let timer = part(&made, "ICs/Timers/NE555.DIP-8.ecadpart");
    let y = |name: &str| {
        let pin = timer.items.iter().find(|i| i.text == name).unwrap();
        pin.points[0].y
    };
    assert!(y("VCC") > y("TRIG") && y("TRIG") > y("GND"));
}

/// A 2 by 2 board on headers, and flat with two pads more.
const BOARD: &str = "board B-DIP\n  description d\n  from f\n  size 12 10\n  pitch 2.54\n  holes 1 2 1.6 1 down 1 2\n  holes 11 4.54 1.6 1 up 3 4\nboard B-SMD\n  description d\n  from f\n  size 12 10\n  pitch 2.54\n  pads 1 2 2 1 down 1 2\n  pads 11 4.54 2 1 up 3 4\n  dots 6 2 1 down 5\n";
const ON_BOARD: &str = "part Boards/B\n  description d\n  maker m\n  datasheet l\n  checked c\n  in B-DIP as -, B-SMD as SMD\n  layout board\n  pin 1 D4/SDA i/o\n  pin 2 D5/SCL i/o\n  pin 3 GND ground\n  pin 4 3V3 output\n  also 5 BAT power\n  ports named\n";

#[test]
fn a_board_is_drawn_as_it_is_and_has_its_pads_in_each_form() {
    let made = one(BOARD, ON_BOARD).unwrap();
    let pins = |path: &str| {
        let items = part(&made, path).items.iter();
        let pins = items.filter(|i| i.kind == PrimitiveKind::Pin);
        let pins: Vec<_> = pins
            .map(|p| (p.number, p.points[0].x, p.points[0].y))
            .collect();
        pins
    };
    // The same on headers and flat, but for the pad only the flat one has.
    let headers = pins("Boards/B.ecadpart");
    assert_eq!(headers.len(), 4);
    assert_eq!(pins("Boards/B.SMD.ecadpart").len(), 5);
    // 1 is level with 4, and 2 below it on the same side.
    let at = |n: i32| *headers.iter().find(|p| p.0 == n).unwrap();
    assert!(at(1).1 == at(2).1 && at(3).1 == at(4).1 && at(1).1 < at(4).1);
    assert!(at(1).2 == at(4).2 && at(2).2 == at(3).2 && at(1).2 > at(2).2);

    let ports = &part(&made, "Boards/B.ecadpart")
        .info
        .as_ref()
        .unwrap()
        .ports;
    assert_eq!(ports.len(), 1);
    assert_eq!((ports[0].kind.as_str(), ports[0].pins.len()), ("I2C", 2));
}

#[test]
fn slips_in_a_board_are_refused() {
    let swap = |from: &str, to: &str| one(BOARD, &ON_BOARD.replace(from, to)).unwrap_err();
    assert!(swap("also 5", "also 6").contains("aren't the pads"));
    assert!(swap("also 5 BAT power", "also 5 BAT powr").contains("no type"));
    assert!(swap("layout board", "layout bord").contains("layout is"));
    assert!(swap("ports named", "ports all").contains("ports is"));
    assert!(swap("ports named", "port A I2X SDA=1").contains("no kind"));
    assert!(swap("ports named", "port A I2C SDA=1 SCL=D9").contains("pins are D9"));
    assert!(swap("ports named", "port A I2C SDA=1").contains("missing"));
}

#[test]
fn a_part_of_any_makers_can_link_a_usual_datasheet() {
    let anyones = PART.replace("  maker m\n", "  value v\n");
    let info = |text: &str| {
        let made = one(PACKAGES, text).unwrap();
        part(&made, "A/B.P.ecadpart").info.clone().unwrap()
    };
    let linked = info(&anyones);
    assert_eq!(
        (linked.datasheet.as_str(), linked.manufacturer.as_str()),
        ("l", "")
    );
    let without = anyones.replace("  datasheet l\n  checked c\n", "");
    assert_eq!(info(&without).datasheet, "");
    let unchecked = anyones.replace("  checked c\n", "");
    assert!(one(PACKAGES, &unchecked).unwrap_err().contains("checked"));
}
