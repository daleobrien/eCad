//! What a board is drawn from: a text file in `recipes/`, a line for each
//! part. Once drawn and routed an example's file is what counts, and it can
//! be changed by hand in eCad.
//!
//! ```text
//! title Four-Relay Board
//! board 90 60                 its size, millimetres
//! round 4                     its corners rounded by this radius
//! slot 3 4 8 4 26             a slot cut in it: how wide, and its ends' middles
//! holes M3 4                  one in each corner, that far in
//! power 5V 3V3                nets drawn as supplies
//! width 5V=1.5 VIN=2          tracks wider than usual
//! current VIN=3               the most amps a net carries
//! pour 5V top                 in place of ground there, all over; or
//! pour VBUS top 0 5 12 9      only here: left, bottom, across, up
//! gap 0.8                     least room between parts (0.5 unless given)
//! seed 2                      another try at placing them
//! keepout Antenna 0 40 20 10  no copper there: left, bottom, across, up
//! keepout-top Stick 5 5 4 12  none on the top, though parts can be there
//! via VBUS 5 9 7 9            vias laid before it's routed: x y, x y…
//! track CLK top 5 9 5 20      a track laid before it's routed, corner by corner
//! ground 40 0 20 30           the ground pours only here, not all over
//! voltage L=250               the most volts on a net
//! clear L=3                   the least gap from a net to any other
//! apart 8 L N                 all that's joined to these nets this far from
//!                             the rest, whatever the layer: mains. A part
//!                             with no `@` stays where the ground is
//! gnd-gap 0.4                 a wider gap round the ground pours
//!
//! sheet Channels              what follows, on another sheet of this name
//! group Power                 what follows, together on the sheet
//! note In words under the group's name.
//! C1 c0805 = 10µF near U1.VCC : 5V GND
//! J1 Connectors/Barrel Jack @ L 20 r1 : VIN GND -
//! U1 ICs/Timers/NE555.SOIC-8 : VCC=5V GND=GND #3=OUT
//! ```
//!
//! After ` : ` come the part's nets: in the order of its pins' numbers, or
//! by a pin's name or `#number`; every pin of a name takes the net, `-` is
//! none, and pins not given are left unconnected. An indented line carries
//! on. `@` puts a part's middle there, from the board's bottom left corner,
//! with quarter turns; `L`, `R`, `T` or `B` puts it at that edge, and a
//! number after sticks it out so far (`L1.5`); `open` last lets others
//! inside its outline, as in a shield, and `back` puts it on the back. A part with no `@` is placed
//! by what it connects to ([`crate::place`]), close to `near`'s pin.

use std::path::PathBuf;

use anyhow::{bail, ensure, Context, Result};
use ecad_core::geometry::Pt;
use ecad_core::model::Size;
use ecad_core::CopperLayer;

/// A board to draw.
#[derive(Debug, Default)]
pub struct Recipe {
    pub id: String,
    pub title: String,
    pub board: Size,
    /// The radius its corners are rounded by.
    pub round: f64,
    /// Slots cut in it: how wide, and the middles of their ends.
    pub slots: Vec<(f64, Pt, Pt)>,
    /// The mounting holes' name (`M3`) and how far in they are.
    pub holes: Option<(String, f64)>,
    pub power: Vec<String>,
    pub widths: Vec<(String, f64)>,
    pub currents: Vec<(String, f64)>,
    pub voltages: Vec<(String, f64)>,
    pub clearances: Vec<(String, f64)>,
    pub pours: Vec<Pour>,
    /// Vias and tracks laid before the routing, with their nets.
    pub vias: Vec<(String, Pt)>,
    pub tracks: Vec<(String, CopperLayer, Vec<Pt>)>,
    /// Where the ground pours are, if not all over: left, bottom, across, up.
    pub ground: Option<[f64; 4]>,
    /// The nets kept well away from the others.
    pub apart: Option<Apart>,
    pub gap: f64,
    pub gnd_gap: Option<f64>,
    pub seed: u64,
    pub keepouts: Vec<Keepout>,
    pub groups: Vec<Group>,
    /// The names of the sheets after the first.
    pub sheets: Vec<String>,
}

/// Nets with a barrier round them ([`crate::barrier`]).
#[derive(Debug)]
pub struct Apart {
    pub gap: f64,
    pub nets: Vec<String>,
}

/// Copper besides the ground pours.
#[derive(Debug)]
pub struct Pour {
    pub net: String,
    pub layer: CopperLayer,
    /// Left, bottom, across, up; `None` for the whole board.
    pub at: Option<[f64; 4]>,
}

/// Where no copper goes.
#[derive(Debug)]
pub struct Keepout {
    pub name: String,
    /// Left, bottom, across, up.
    pub at: [f64; 4],
    /// Only the top's copper is kept out.
    pub top: bool,
}

/// Parts shown together on the sheet.
#[derive(Debug, Default)]
pub struct Group {
    /// Which sheet it's on, from 0.
    pub sheet: usize,
    pub title: String,
    pub notes: Vec<String>,
    pub items: Vec<Item>,
}

/// A part of the board.
#[derive(Debug, Default)]
pub struct Item {
    pub reference: String,
    /// Its file in the library, without the ending.
    pub path: String,
    /// In place of its own, unless empty.
    pub value: String,
    pub at: Option<At>,
    /// The part and pin to be close to.
    pub near: Option<(String, String)>,
    pub nets: Vec<Joined>,
}

/// A pin, or pins, joined to a net.
#[derive(Debug)]
pub struct Joined {
    pub pin: Pin,
    pub net: String,
}

#[derive(Debug, PartialEq)]
pub enum Pin {
    Named(String),
    Number(i32),
}

/// Where a part is put.
#[derive(Copy, Clone, Debug)]
pub struct At {
    pub x: Along,
    pub y: Along,
    pub turns: u8,
    /// Other parts may go inside its outline, clear of its pads.
    pub open: bool,
    /// On the board's back.
    pub back: bool,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Along {
    /// Its middle here.
    Middle(f64),
    /// At the left or bottom edge, sticking out so far.
    Low(f64),
    /// At the right or top edge.
    High(f64),
}

/// Short names for the parts most boards have.
const SHORT: &[(&str, &str)] = &[
    ("r0603", "Resistors/0603/100kΩ.0603"),
    ("r0805", "Resistors/0805/100kΩ.0805"),
    ("r1206", "Resistors/1206/100kΩ.1206"),
    ("rth", "Resistors/Through-hole/10kΩ"),
    ("c0402", "Capacitors/0402/100nF.0402"),
    ("c0603", "Capacitors/0603/100nF.0603"),
    ("c0805", "Capacitors/0805/10µF.0805"),
    ("c1206", "Capacitors/1206/22µF.1206"),
    ("cth", "Capacitors/Through-hole/100nF.2.5mm"),
    ("cel", "Capacitors/Electrolytic/100µF"),
    ("cel8", "Capacitors/Electrolytic/470µF"),
    ("led", "Diodes/LED/LED Green.0603"),
    ("nfet", "FET/N Channel/AO3400A.SOT-23"),
    ("pfet", "FET/P Channel/AO3401A.SOT-23"),
    ("button", "Switches/Push Button 6x6"),
    ("tiny-button", "Switches/Push Button 3x4 SMD"),
    ("screw2", "Connectors/Screw Terminal/Screw Terminal 2P"),
    ("screw3", "Connectors/Screw Terminal/Screw Terminal 3P"),
    ("usbc", "Connectors/USB/USB-C"),
    ("usbc-power", "Connectors/USB/USB-C power only"),
    ("qwiic", "Connectors/JST SH/Qwiic"),
    ("key", "Switches/MX Key"),
    ("diode", "Diodes/Signal/1N4148W"),
    ("cusb", "ICs/USB/CH340C.SOIC-16"),
];

pub fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("recipes")
}

/// Every recipe, by id.
pub fn all() -> Result<Vec<Recipe>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder())?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<_>>()?;
    files.retain(|file| file.extension().is_some_and(|e| e == "txt"));
    files.sort();
    let read = |file: &PathBuf| {
        let id = file.file_stem().and_then(|s| s.to_str()).context("name")?;
        let text = std::fs::read_to_string(file)?;
        parse(id, &text).with_context(|| format!("{id}.txt"))
    };
    files.iter().map(read).collect()
}

pub fn parse(id: &str, text: &str) -> Result<Recipe> {
    let mut recipe = Recipe {
        id: id.to_string(),
        gap: 0.5,
        ..Recipe::default()
    };
    // Indented lines put back on the end of the one they carry on.
    let mut lines: Vec<(usize, String)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split(" #  ").next().unwrap_or("").trim_end();
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        match lines.last_mut() {
            Some((_, last)) if line.starts_with(' ') => {
                last.push(' ');
                last.push_str(line.trim());
            }
            _ => lines.push((n + 1, line.to_string())),
        }
    }
    for (n, line) in lines {
        read_line(&mut recipe, &line).with_context(|| format!("line {n}: {line}"))?;
    }
    ensure!(!recipe.title.is_empty(), "no title");
    ensure!(recipe.board.width() > 0.0, "no board");
    Ok(recipe)
}

fn read_line(recipe: &mut Recipe, line: &str) -> Result<()> {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    let numbers = |text: &str| -> Result<Vec<f64>> {
        let read = |word: &str| word.parse().with_context(|| format!("{word}?"));
        text.split_whitespace().map(read).collect()
    };
    let points = |text: &str| -> Result<Vec<Pt>> {
        let all = numbers(text)?;
        ensure!(!all.is_empty() && all.len().is_multiple_of(2), "x y, x y…");
        Ok(all.chunks(2).map(|p| Pt::new(p[0], p[1])).collect())
    };
    match word {
        "title" => recipe.title = rest.to_string(),
        "board" => {
            let size = numbers(rest)?;
            ensure!(size.len() == 2, "a width and a height");
            recipe.board = Size::new(size[0], size[1]);
        }
        "round" => recipe.round = rest.parse()?,
        "slot" => {
            let (width, ends) = rest.split_once(' ').context("how wide, and its ends")?;
            let [a, b] = points(ends)?[..] else {
                bail!("two ends: x y x y");
            };
            recipe.slots.push((width.parse()?, a, b));
        }
        "holes" => {
            let (name, inset) = rest.split_once(' ').context("a size and how far in")?;
            recipe.holes = Some((name.to_string(), inset.parse()?));
        }
        "power" => recipe.power = rest.split_whitespace().map(str::to_string).collect(),
        "width" | "current" | "voltage" | "clear" => {
            for pair in rest.split_whitespace() {
                let (net, much) = pair.split_once('=').context("NET=number")?;
                let given = (net.to_string(), much.parse()?);
                match word {
                    "width" => recipe.widths.push(given),
                    "current" => recipe.currents.push(given),
                    "voltage" => recipe.voltages.push(given),
                    _ => recipe.clearances.push(given),
                }
            }
        }
        "pour" => {
            let mut words = rest.splitn(3, ' ');
            let net = words.next().context("a net")?.to_string();
            let layer = match words.next() {
                Some("top") => CopperLayer::Top,
                Some("bottom") => CopperLayer::Bottom,
                _ => bail!("top or bottom"),
            };
            let at = words.next().map(numbers).transpose()?;
            let at = at.map(|at| at.try_into().ok().context("left, bottom, across, up"));
            let at = at.transpose()?;
            recipe.pours.push(Pour { net, layer, at });
        }
        "via" => {
            let (net, at) = rest.split_once(' ').context("a net and where")?;
            let at = points(at)?.into_iter();
            recipe.vias.extend(at.map(|at| (net.to_string(), at)));
        }
        "track" => {
            let mut words = rest.splitn(3, ' ');
            let net = words.next().context("a net")?.to_string();
            let layer = match words.next() {
                Some("top") => CopperLayer::Top,
                Some("bottom") => CopperLayer::Bottom,
                _ => bail!("top or bottom"),
            };
            let at = points(words.next().context("its corners")?)?;
            recipe.tracks.push((net, layer, at));
        }
        "ground" => {
            let at = numbers(rest)?.try_into().ok();
            recipe.ground = Some(at.context("left, bottom, across, up")?);
        }
        "apart" => {
            let (gap, nets) = rest.split_once(' ').context("how far, and the nets")?;
            let nets = nets.split_whitespace().map(str::to_string).collect();
            let gap = gap.parse()?;
            recipe.apart = Some(Apart { gap, nets });
        }
        "gap" => recipe.gap = rest.parse()?,
        "gnd-gap" => recipe.gnd_gap = Some(rest.parse()?),
        "seed" => recipe.seed = rest.parse()?,
        "keepout" | "keepout-top" => {
            let (name, at) = rest.split_once(' ').context("a name and where")?;
            let at = numbers(at)?;
            let at = at.try_into().ok().context("left, bottom, across, up")?;
            let name = name.to_string();
            let top = word == "keepout-top";
            recipe.keepouts.push(Keepout { name, at, top });
        }
        "sheet" => {
            ensure!(!rest.is_empty(), "a name");
            ensure!(!recipe.groups.is_empty(), "the first sheet has no name");
            recipe.sheets.push(rest.to_string());
        }
        "group" => recipe.groups.push(Group {
            title: rest.to_string(),
            sheet: recipe.sheets.len(),
            ..Group::default()
        }),
        "note" => {
            let group = recipe.groups.last_mut().context("a note needs a group")?;
            group.notes.push(rest.to_string());
        }
        _ => {
            let item = read_item(word, rest)?;
            let parts = recipe.groups.iter().flat_map(|g| &g.items);
            let mut references = parts.map(|i| &i.reference);
            ensure!(references.all(|r| *r != item.reference), "given twice");
            let group = recipe.groups.last_mut().context("a part needs a group")?;
            group.items.push(item);
        }
    }
    Ok(())
}

fn read_item(reference: &str, rest: &str) -> Result<Item> {
    let mut item = Item {
        reference: reference.to_string(),
        ..Item::default()
    };
    let (head, nets) = rest.split_once(" : ").unwrap_or((rest, ""));
    // The path, then what each mark brings, as far as the next.
    let marks = [" = ", " @ ", " near "];
    let next = |text: &str| {
        let at = marks.iter().filter_map(|m| Some((text.find(m)?, *m)));
        at.min()
    };
    let end = next(head).map_or(head.len(), |(at, _)| at);
    let path = head[..end].trim();
    let short = SHORT.iter().find(|(short, _)| *short == path);
    item.path = short.map_or(path, |(_, long)| long).to_string();
    let mut left = &head[end..];
    while let Some((at, mark)) = next(left) {
        let after = &left[at + mark.len()..];
        let end = next(after).map_or(after.len(), |(at, _)| at);
        let given = after[..end].trim();
        match mark {
            " = " => item.value = given.to_string(),
            " @ " => item.at = Some(read_at(given)?),
            _ => {
                let (part, pin) = given.split_once('.').context("near PART.PIN")?;
                item.near = Some((part.to_string(), pin.to_string()));
            }
        }
        left = &after[end..];
    }
    let mut number = 0;
    for word in nets.split_whitespace() {
        let (pin, net) = match word.split_once('=') {
            Some((pin, net)) => match pin.strip_prefix('#') {
                Some(number) => (Pin::Number(number.parse()?), net),
                None => (Pin::Named(pin.to_string()), net),
            },
            None => {
                number += 1;
                (Pin::Number(number), word)
            }
        };
        if net != "-" {
            let net = net.to_string();
            item.nets.push(Joined { pin, net });
        }
    }
    Ok(item)
}

fn read_at(text: &str) -> Result<At> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let along = |word: &str| -> Result<Along> {
        let out = |rest: &str| match rest {
            "" => Ok(0.0),
            rest => rest.parse::<f64>(),
        };
        Ok(match word.split_at(1) {
            ("L" | "B", rest) => Along::Low(out(rest)?),
            ("R" | "T", rest) => Along::High(out(rest)?),
            _ => Along::Middle(word.parse()?),
        })
    };
    let (words, open, back) = match &words[..] {
        [first @ .., "open"] => (first, true, false),
        [first @ .., "back"] => (first, false, true),
        all => (all, false, false),
    };
    let (x, y, turns) = match *words {
        [x, y] => (x, y, 0),
        [x, y, turns] => {
            let turns = turns.strip_prefix('r').context("turns are r1, r2 or r3")?;
            (x, y, turns.parse()?)
        }
        _ => bail!("across, up and turns"),
    };
    let (x, y) = (along(x)?, along(y)?);
    Ok(At {
        x,
        y,
        turns,
        open,
        back,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_what_part_where_and_what_its_joined_to() {
        let text = "title T\nboard 40 30\ngroup Power\n\
            C1 c0805 = 1µF near U1.VCC : 5V GND\n\
            U1 ICs/Timers/NE555.SOIC-8 @ L1.5 12 r1 : VCC=5V #3=OUT\n  - GND\n";
        let recipe = parse("t", text).unwrap();
        let [c, u] = &recipe.groups[0].items[..] else {
            panic!()
        };
        assert_eq!((c.value.as_str(), c.nets.len()), ("1µF", 2));
        assert_eq!(c.near, Some(("U1".into(), "VCC".into())));
        let at = u.at.unwrap();
        assert_eq!((at.x, at.y), (Along::Low(1.5), Along::Middle(12.0)));
        assert_eq!(at.turns, 1);
        // The first in order was `-`, so GND is pin 2's.
        let last = u.nets.last().unwrap();
        assert_eq!((&last.pin, last.net.as_str()), (&Pin::Number(2), "GND"));
        assert!(parse("t", "title T\nboard 4 3\nC1 c0805 : A B").is_err());
    }
    #[test]
    fn a_boards_edge_can_be_said() {
        let text = "title T\nboard 40 30\nround 4\nslot 3 5 8 5 22\n";
        let recipe = parse("t", text).unwrap();
        assert_eq!(recipe.round, 4.0);
        let ends = (Pt::new(5.0, 8.0), Pt::new(5.0, 22.0));
        assert_eq!(recipe.slots, [(3.0, ends.0, ends.1)]);
        assert!(parse("t", "title T\nboard 40 30\nslot 3 5 8\n").is_err());
    }

    #[test]
    fn copper_and_sheets_can_be_said() {
        let text = "title T\nboard 40 30\napart 8 L N\nvia 5V 1 2 3 4\n\
            track CLK bottom 5 6 7 6\ngroup A\nR1 r0603 = 1kΩ : A B\n\
            sheet More\ngroup B\nR2 r0603 = 1kΩ : A B\n";
        let recipe = parse("t", text).unwrap();
        let at: Vec<_> = recipe
            .vias
            .iter()
            .map(|(n, p)| (&n[..], p.x, p.y))
            .collect();
        assert_eq!(at, [("5V", 1.0, 2.0), ("5V", 3.0, 4.0)]);
        let (net, layer, points) = &recipe.tracks[0];
        assert_eq!((&net[..], *layer), ("CLK", CopperLayer::Bottom));
        assert_eq!(points[..], [Pt::new(5.0, 6.0), Pt::new(7.0, 6.0)]);
        assert_ne!(recipe.groups[0].sheet, recipe.groups[1].sheet);
        assert_eq!(recipe.apart.unwrap().nets, ["L", "N"]);
        assert!(parse("t", "title T\nboard 4 3\nvia 5V 1 2 3").is_err());
    }
}
