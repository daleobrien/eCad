//! Parts that know things: what a part's datasheet says matters to the
//! circuit around it, kept in the part as [`Fact`]s, each naming the pins
//! it's about and the datasheet line it comes from.
//!
//! - **Needs:** a decoupling capacitor on a supply pin ("100 nF on VDD,
//!   within 2 mm"), a pull-up or pull-down on a pin.
//! - **Ratings:** the most (and least) voltage a pin takes, and the range a
//!   supply pin works over.
//!
//! Facts are written as one line each, the same whether typed or pasted
//! from a datasheet ([`parse`]): `100nF on VDD within 2mm | Table 8.1`,
//! `pull-up 10k on RESET`, `pull-down on BOOT0`, `max 3.6V on PA0`,
//! `supply 1.8..3.6V on VDD`. Pins are numbers or names; everything after
//! `|` is the source.
//!
//! [`problems`] checks the schematic against them: a need not met (no
//! capacitor from the pin's net to ground, no resistor to a supply or to
//! ground), a pin on a net above its rating, a supply pin on a rail outside
//! its range. Each says which datasheet line it comes from.

use uuid::Uuid;

use crate::geometry::{Pt, Rect};
use crate::model::{Drawing, NetStyle, Part, PartInfo, PrimitiveKind};
use crate::netlist::{ItemRef, Net, Netlist};
use crate::units::group_id;

use crate::findings::Fix;
use wanted::Wanted;

mod wanted;

pub use crate::model::fact::{Fact, What};

/// A value with its SI prefix: "100n", "0.1u", "4k7", "10 kΩ", "3.3".
/// `unit` (`"f"`, `"ohm"`, `"v"`, `"mm"`) is taken off the end if there.
pub fn parse_value(text: &str, unit: &str) -> Option<f64> {
    let mut t: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        // The Greek letters, and the signs that look the same.
        .replace(['Ω', '\u{2126}'], "")
        .replace(['µ', '\u{3bc}'], "u");
    let lower = t.to_lowercase();
    for suffix in [unit, "ohms", "ohm", "r"] {
        if suffix == "r" && unit != "ohm" {
            continue;
        }
        if lower.ends_with(suffix) && lower.len() > suffix.len() {
            // "1R5" is 1.5 Ω: an R between digits is the point, not a unit.
            t.truncate(t.len() - suffix.len());
            break;
        }
    }
    if unit == "mm" {
        return t.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    }
    let scale = |c: char| match c {
        'p' => Some(1e-12),
        'n' => Some(1e-9),
        'u' => Some(1e-6),
        'm' => Some(1e-3),
        'k' | 'K' => Some(1e3),
        'M' => Some(1e6),
        'R' | 'r' if unit == "ohm" => Some(1.0),
        _ => None,
    };
    // A prefix at the end ("100n") or in place of the point ("4k7").
    let at = t.char_indices().find(|(_, c)| scale(*c).is_some());
    let value = match at {
        Some((i, c)) => {
            let (whole, rest) = (&t[..i], &t[i + c.len_utf8()..]);
            let number = if rest.is_empty() {
                whole.to_string()
            } else if rest.chars().all(|c| c.is_ascii_digit()) && !whole.contains('.') {
                format!("{whole}.{rest}")
            } else {
                return None;
            };
            number.parse::<f64>().ok()? * scale(c)?
        }
        None => t.parse::<f64>().ok()?,
    };
    (value.is_finite() && value >= 0.0).then_some(value)
}

/// `value` with an SI prefix and `unit`: "100 nF", "4.7 kΩ", "3.6 V".
pub fn show_value(value: f64, unit: &str) -> String {
    let (scaled, prefix) = [
        (1e6, "M"),
        (1e3, "k"),
        (1.0, ""),
        (1e-3, "m"),
        (1e-6, "µ"),
        (1e-9, "n"),
        (1e-12, "p"),
    ]
    .into_iter()
    .find(|(s, _)| value.abs() >= *s * 0.999)
    .map(|(s, p)| (value / s, p))
    .unwrap_or((value / 1e-12, "p"));
    let number = format!("{scaled:.3}");
    let number = number.trim_end_matches('0').trim_end_matches('.');
    format!("{number} {prefix}{unit}")
}

/// A voltage range "1.8..3.6V", "1.8-3.6 V", "1.8 to 3.6V"; one value gives
/// itself twice.
fn parse_range(text: &str) -> Option<(f64, f64)> {
    let t = text
        .trim()
        .to_lowercase()
        .replace(" to ", "..")
        .replace('–', "..");
    let (a, b) = match t.split_once("..") {
        Some(pair) => pair,
        // A dash between two numbers, not a minus sign at the start.
        None => match t[1.min(t.len())..].find('-') {
            Some(i) => (&t[..i + 1], &t[i + 2..]),
            None => (t.as_str(), t.as_str()),
        },
    };
    let (a, b) = (parse_signed(a)?, parse_signed(b)?);
    Some((a.min(b), a.max(b)))
}

/// A voltage that may be negative ("-0.3V").
fn parse_signed(text: &str) -> Option<f64> {
    let t = text.trim();
    match t.strip_prefix('-') {
        Some(rest) => parse_value(rest, "v").map(|v| -v),
        None => parse_value(t, "v"),
    }
}

/// The first word of `words` that reads as a value in `unit`.
fn first_value(words: &[&str], unit: &str) -> Option<f64> {
    words.iter().find_map(|w| {
        let has_digit = w
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.');
        has_digit.then(|| parse_value(w, unit)).flatten()
    })
}

/// Fact `text` (see the module), its pins named among `pins` (each pin's
/// number and name); why not, if it can't be read.
pub fn parse(text: &str, pins: &[(i32, String)]) -> Result<Fact, String> {
    let (body, source) = match text.split_once('|') {
        Some((b, s)) => (b, s.trim().to_string()),
        None => (text, String::new()),
    };
    // Lowered for finding words; the pins keep their case for messages.
    let lower = body.to_ascii_lowercase();
    let Some(at) = lower.find(" on ") else {
        return Err("Say which pins it's about: \"… on VDD\" or \"… on 7\"".into());
    };
    let (what, on) = (&lower[..at], &body[at + 4..]);
    let (on, within) = match on.to_ascii_lowercase().find(" within ") {
        Some(i) => (&on[..i], parse_value(on[i + 8..].trim(), "mm")),
        None => (on, None),
    };
    let numbers = pin_numbers(on, pins)?;
    let words: Vec<&str> = what.split_whitespace().collect();
    let has = |w: &str| what.contains(w);
    let what = if has("pull-up") || has("pullup") || has("pull up") {
        What::PullUp {
            ohms: first_value(&words, "ohm"),
        }
    } else if has("pull-down") || has("pulldown") || has("pull down") {
        What::PullDown {
            ohms: first_value(&words, "ohm"),
        }
    } else if has("supply") || has("works") || has("operat") {
        let range = words.iter().skip(1).copied().collect::<Vec<_>>().join(" ");
        let (min, max) =
            parse_range(&range).ok_or("Give the supply range: \"supply 1.8..3.6V on VDD\"")?;
        What::Supply { min, max }
    } else if has("max") || has("rated") || has("abs") {
        let range = words.iter().skip(1).copied().collect::<Vec<_>>().join(" ");
        let (min, max) = parse_range(&range)
            .ok_or("Give the rating: \"max 3.6V on PA0\" or \"rated -0.3..3.6V on PA0\"")?;
        What::Rated {
            min: (min < max).then_some(min),
            max,
        }
    } else if has("load") || has("crystal") {
        let farads = first_value(&words, "f")
            .ok_or("Give the load capacitance: \"load 12pF on XIN, XOUT\"")?;
        What::Load { farads }
    } else if let Some(farads) = first_value(&words, "f") {
        What::Decoupling { farads, within }
    } else {
        return Err(
            "Start with what it needs: \"100nF on VDD\", \"pull-up 10k on RESET\", \"max 3.6V on PA0\" or \"supply 1.8..3.6V on VDD\""
                .into(),
        );
    };
    Ok(Fact {
        what,
        pins: numbers,
        source,
    })
}

/// Every line of `text` read as a fact (blank lines skipped), and for the
/// lines that can't be, each line with why.
pub fn parse_lines(text: &str, pins: &[(i32, String)]) -> (Vec<Fact>, Vec<String>) {
    let mut facts = Vec::new();
    let mut wrong = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match parse(line, pins) {
            Ok(fact) => facts.push(fact),
            Err(why) => wrong.push(format!("\"{line}\": {why}")),
        }
    }
    (facts, wrong)
}

/// The pins `spec` names: numbers, or names any pin has (a name such as
/// `PB7/SDA` answers to each of its parts).
fn pin_numbers(spec: &str, pins: &[(i32, String)]) -> Result<Vec<i32>, String> {
    let mut out = Vec::new();
    for word in spec
        .split([',', ' ', ';'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
    {
        if matches!(word, "pin" | "pins" | "and" | "each" | "every") {
            continue;
        }
        if let Ok(n) = word.parse::<i32>() {
            out.push(n);
            continue;
        }
        let named: Vec<i32> = pins
            .iter()
            .filter(|(_, name)| {
                name.eq_ignore_ascii_case(word)
                    || name
                        .split('/')
                        .any(|part| part.trim().eq_ignore_ascii_case(word))
            })
            .map(|(n, _)| *n)
            .collect();
        if named.is_empty() {
            return Err(format!("No pin is called {word}"));
        }
        out.extend(named);
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        return Err("Say which pins it's about".into());
    }
    Ok(out)
}

impl Fact {
    /// In plain words, its pins named from `pins`: "100 nF from VDD (7) to
    /// ground, within 2 mm".
    pub fn describe(&self, pins: &[(i32, String)]) -> String {
        let named: Vec<String> = self
            .pins
            .iter()
            .map(|n| match pins.iter().find(|(p, _)| p == n) {
                Some((_, name)) if !name.is_empty() => format!("{name} ({n})"),
                _ => format!("pin {n}"),
            })
            .collect();
        let on = named.join(", ");
        let mut text = match &self.what {
            What::Decoupling { farads, within } => {
                let near = within
                    .map(|mm| format!(", within {mm} mm"))
                    .unwrap_or_default();
                format!("{} from {on} to ground{near}", show_value(*farads, "F"))
            }
            What::Load { farads } => {
                format!(
                    "{} load capacitor from {on} to ground",
                    show_value(*farads, "F")
                )
            }
            What::PullUp { ohms } => match ohms {
                Some(r) => format!("{} pull-up on {on}", show_value(*r, "Ω")),
                None => format!("Pull-up on {on}"),
            },
            What::PullDown { ohms } => match ohms {
                Some(r) => format!("{} pull-down on {on}", show_value(*r, "Ω")),
                None => format!("Pull-down on {on}"),
            },
            What::Rated { min: Some(lo), max } => format!("{on} rated {lo} V to {max} V"),
            What::Rated { min: None, max } => format!("{on} at most {max} V"),
            What::Supply { min, max } => format!("{on} works on {min} V to {max} V"),
        };
        if !self.source.is_empty() {
            text = format!("{text} — {}", self.source);
        }
        text
    }
}

/// Which rule a problem with part knowledge breaks.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A need not met.
    Unmet,
    /// A pin on a net beyond its rating.
    OverRating,
    /// A supply pin on a rail outside its range.
    WrongRail,
}

/// A way the schematic falls short of what a part knows.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub kind: Kind,
    pub page: usize,
    pub at: Pt,
    pub part: Uuid,
    pub message: String,
    /// Names it for waiving.
    pub key: String,
    /// The part that would meet a need, wired, if there's an obvious one.
    pub fix: Option<Fix>,
}

/// What the netlist says about one net, for the checks.
struct NetFacts {
    ground: bool,
    volts: Option<f64>,
}

/// Whether net `net` is a ground: by a ground symbol on it, or its name.
pub(crate) fn is_ground(drawing: &Drawing, netlist: &Netlist, net: usize) -> bool {
    let n = &netlist.nets[net];
    let ground_label = n.labels.iter().any(|r| {
        drawing
            .pages
            .iter()
            .flat_map(|p| p.parts.iter())
            .find(|part| part.id == r.part)
            .and_then(|part| part.items.get(r.item))
            .and_then(|item| item.net_style)
            .is_some_and(|s| {
                matches!(
                    s,
                    NetStyle::Ground | NetStyle::SignalGround | NetStyle::Chassis
                )
            })
    });
    let upper = n.name.to_uppercase();
    ground_label || upper == "GND" || upper == "VSS" || upper.ends_with("GND")
}

fn net_facts(drawing: &Drawing, netlist: &Netlist, net: usize) -> NetFacts {
    let n = &netlist.nets[net];
    let ground = is_ground(drawing, netlist, net);
    let volts = if ground {
        Some(0.0)
    } else {
        drawing.net_props(&n.name).voltage.or_else(|| {
            n.is_named
                .then(|| crate::rails::voltage_in_name(&n.name))
                .flatten()
        })
    };
    NetFacts { ground, volts }
}

/// A two-pin part (a capacitor or resistor, by its reference's prefix):
/// its value and the nets of its two pins.
struct Passive {
    prefix: String,
    value: Option<f64>,
    nets: [usize; 2],
}

impl Passive {
    /// The net its other pin is on, if one is on `net`.
    fn other_net(&self, net: usize) -> Option<usize> {
        if self.nets[0] == net {
            Some(self.nets[1])
        } else if self.nets[1] == net {
            Some(self.nets[0])
        } else {
            None
        }
    }
}

fn passives(drawing: &Drawing, netlist: &Netlist) -> Vec<Passive> {
    let mut out = Vec::new();
    for part in drawing.pages.iter().flat_map(|p| p.parts.iter()) {
        let Some(info) = &part.info else { continue };
        let prefix = info.prefix.to_uppercase();
        let unit = match prefix.as_str() {
            "C" => "f",
            "R" => "ohm",
            _ => continue,
        };
        let nets: Vec<usize> = part
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.kind == PrimitiveKind::Pin)
            .filter_map(|(i, _)| {
                netlist
                    .net_of
                    .get(&ItemRef {
                        part: part.id,
                        item: i,
                    })
                    .copied()
            })
            .collect();
        if let [a, b] = nets[..] {
            out.push(Passive {
                prefix,
                value: parse_value(&info.value, unit),
                nets: [a, b],
            });
        }
    }
    out
}

/// Whether `got` is near enough `wanted`: within half to double, or
/// unknown (a value that can't be read isn't held against it).
fn near(got: Option<f64>, wanted: Option<f64>) -> bool {
    match (got, wanted) {
        (Some(g), Some(w)) if w > 0.0 => g >= w * 0.5 && g <= w * 2.0,
        _ => true,
    }
}

/// Whether a USB-C socket's CC pin goes to a chip's own CC pin: one that
/// asks for a voltage has the pull-downs inside.
fn has_its_own(drawing: &Drawing, net: &Net, part: Uuid, pin: &str) -> bool {
    matches!(pin, "CC" | "CC1" | "CC2")
        && net.pins.iter().filter(|on| on.part != part).any(|on| {
            let mut parts = drawing.pages.iter().flat_map(|page| &page.parts);
            parts.find(|p| p.id == on.part).is_some_and(|p| {
                let chip = p.info.as_ref().is_some_and(|info| info.prefix == "U");
                chip && p.items[on.item].text.starts_with("CC")
            })
        })
}

/// Where the schematic in `drawing` falls short of what its parts know.
pub fn problems(drawing: &Drawing, netlist: &Netlist) -> Vec<Problem> {
    let sheets = Sheets::new(drawing, netlist);
    let mut out = Vec::new();
    for group in crate::units::groups_paged(drawing) {
        let Some(info) = group.iter().find_map(|(_, part)| part.info.as_ref()) else {
            continue;
        };
        if info.facts.is_empty() {
            continue;
        }
        let knower = Knower::new(&sheets, &group, info);
        for fact in &info.facts {
            knower.check(fact, &mut out);
        }
    }
    out
}

/// What the checks ask of the whole schematic.
struct Sheets<'a> {
    drawing: &'a Drawing,
    netlist: &'a Netlist,
    passives: Vec<Passive>,
    /// Ground for fixes to go to: the drawing's own, else GND.
    ground_name: String,
    /// What's on each sheet, for fixes to keep clear of.
    taken: Vec<Vec<Rect>>,
}

impl<'a> Sheets<'a> {
    fn new(drawing: &'a Drawing, netlist: &'a Netlist) -> Self {
        let ground_name = (0..netlist.nets.len())
            .find(|&n| netlist.nets[n].is_named && net_facts(drawing, netlist, n).ground)
            .map(|n| netlist.nets[n].name.clone())
            .unwrap_or_else(|| "GND".into());
        let taken = drawing
            .pages
            .iter()
            .map(|page| {
                page.parts
                    .iter()
                    .map(crate::primitive::Extent::bounds)
                    .collect()
            })
            .collect();
        Self {
            drawing,
            netlist,
            passives: passives(drawing, netlist),
            ground_name,
            taken,
        }
    }

    fn net_facts(&self, net: usize) -> NetFacts {
        net_facts(self.drawing, self.netlist, net)
    }

    /// The net `part`'s item `item` is on.
    fn net_of(&self, part: &Part, item: usize) -> Option<usize> {
        let item = ItemRef {
            part: part.id,
            item,
        };
        self.netlist.net_of.get(&item).copied()
    }
}

/// A part with facts, and what's worked out once for all of them.
struct Knower<'a> {
    sheets: &'a Sheets<'a>,
    /// Its units, each with its sheet.
    group: &'a [(usize, &'a Part)],
    gid: Uuid,
    reference: String,
    /// The supply a pull-up goes to: the rail the part's own supply
    /// pins are on, else any of its pins' powered nets.
    rail: Option<String>,
}

impl<'a> Knower<'a> {
    fn new(sheets: &'a Sheets<'a>, group: &'a [(usize, &'a Part)], info: &PartInfo) -> Self {
        Self {
            sheets,
            group,
            gid: group.first().map(|(_, p)| group_id(p)).unwrap_or_default(),
            reference: info.reference(),
            rail: rail(sheets, group, info),
        }
    }

    /// Pin `number`, if it's there and on a net.
    fn pin(&'a self, number: i32) -> Option<KnownPin<'a>> {
        let (page, part, index, item) = self.group.iter().find_map(|(page, part)| {
            part.items.iter().enumerate().find_map(|(i, item)| {
                (item.kind == PrimitiveKind::Pin && item.number == number)
                    .then_some((*page, *part, i, item))
            })
        })?;
        let net = self.sheets.net_of(part, index)?;
        let at = item.points.first().copied().unwrap_or(Pt::ORIGIN);
        let (reference, name) = (&self.reference, item.text.as_str());
        Some(KnownPin {
            knower: self,
            number,
            name,
            title: if name.is_empty() {
                format!("{reference} pin {number}")
            } else {
                format!("{reference} {name}")
            },
            page,
            part: part.id,
            at,
            outward: (at - item.pin_end()).unit().unwrap_or(Pt::new(-1.0, 0.0)),
            net,
        })
    }

    /// What's wrong by `fact`, a pin at a time.
    fn check(&self, fact: &Fact, out: &mut Vec<Problem>) {
        let source = if fact.source.is_empty() {
            String::new()
        } else {
            format!(" ({})", fact.source)
        };
        // How many of the fact's pins so far are on each net: each wants a
        // capacitor of its own.
        let mut wanted_on: Vec<(usize, usize)> = Vec::new();
        for pin in fact.pins.iter().filter_map(|&number| self.pin(number)) {
            out.extend(match &fact.what {
                What::Decoupling { farads, .. } | What::Load { farads } => {
                    let load = matches!(fact.what, What::Load { .. });
                    let needed = one_more(&mut wanted_on, pin.net);
                    pin.capacitor(*farads, load, needed, &source)
                }
                What::PullUp { ohms } => pin.pull(*ohms, true, &source),
                What::PullDown { ohms } => pin.pull(*ohms, false, &source),
                What::Rated { min, max } => pin.rated(*min, *max, &source),
                What::Supply { min, max } => pin.supply(*min, *max, &source),
            });
        }
    }
}

/// The supply net of the part whose units are `group` (see [`Knower`]).
fn rail(sheets: &Sheets, group: &[(usize, &Part)], info: &PartInfo) -> Option<String> {
    let supply_pins: Vec<i32> = info
        .facts
        .iter()
        .filter(|f| matches!(f.what, What::Supply { .. } | What::Decoupling { .. }))
        .flat_map(|f| f.pins.iter().copied())
        .collect();
    let powered = |only_supply: bool| {
        group.iter().find_map(|(_, part)| {
            part.items.iter().enumerate().find_map(|(i, item)| {
                if item.kind != PrimitiveKind::Pin
                    || (only_supply && !supply_pins.contains(&item.number))
                {
                    return None;
                }
                let n = sheets.net_of(part, i)?;
                let f = sheets.net_facts(n);
                (!f.ground && f.volts.unwrap_or(0.0) > 0.0)
                    .then(|| sheets.netlist.nets[n].name.clone())
            })
        })
    };
    powered(true).or_else(|| powered(false))
}

/// One more pin on `net`, in `counts`: how many that makes.
fn one_more(counts: &mut Vec<(usize, usize)>, net: usize) -> usize {
    let slot = match counts.iter().position(|(n, _)| *n == net) {
        Some(i) => i,
        None => {
            counts.push((net, 0));
            counts.len() - 1
        }
    };
    counts[slot].1 += 1;
    counts[slot].1
}

/// A pin a fact is about, on a net. Each kind of fact has a method that
/// gives what's wrong there, if anything.
struct KnownPin<'a> {
    knower: &'a Knower<'a>,
    number: i32,
    name: &'a str,
    /// The part's reference and the pin, as messages say it.
    title: String,
    page: usize,
    part: Uuid,
    /// Its outer end, and the way out of the part from there.
    at: Pt,
    outward: Pt,
    net: usize,
}

impl KnownPin<'_> {
    /// Decoupling and load capacitors: `needed` of them to ground on the
    /// pin's net.
    fn capacitor(&self, farads: f64, load: bool, needed: usize, source: &str) -> Option<Problem> {
        let sheets = self.knower.sheets;
        let have = sheets
            .passives
            .iter()
            .filter(|p| p.prefix == "C" && near(p.value, Some(farads)))
            .filter(|p| {
                p.other_net(self.net)
                    .is_some_and(|other| sheets.net_facts(other).ground)
            })
            .count();
        if have >= needed {
            return None;
        }
        let message = format!(
            "{} needs {}{} to ground{source}",
            self.title,
            show_value(farads, "F"),
            if load { " load capacitor" } else { "" }
        );
        let fix = self.wanted(
            "C",
            show_value(farads, "F").replace(' ', ""),
            sheets.ground_name.clone(),
        );
        let tag = if load { "load" } else { "decoupling" };
        Some(self.problem(Kind::Unmet, message, tag, Some(fix)))
    }

    /// A pull-up to a supply (`up`), or a pull-down to ground.
    fn pull(&self, ohms: Option<f64>, up: bool, source: &str) -> Option<Problem> {
        let sheets = self.knower.sheets;
        let met = sheets.passives.iter().any(|p| {
            if p.prefix != "R" || !near(p.value, ohms) {
                return false;
            }
            let Some(other) = p.other_net(self.net) else {
                return false;
            };
            let to = sheets.net_facts(other);
            if up {
                !to.ground && to.volts.unwrap_or(0.0) > 0.0
            } else {
                to.ground
            }
        });
        let pin_net = &sheets.netlist.nets[self.net];
        if met || (!up && has_its_own(sheets.drawing, pin_net, self.part, self.name)) {
            return None;
        }
        let size = ohms
            .map(|r| format!("{} ", show_value(r, "Ω")))
            .unwrap_or_default();
        let way = if up { "pull-up" } else { "pull-down" };
        let value = show_value(ohms.unwrap_or(10e3), "Ω").replace(' ', "");
        let to = if up {
            self.knower.rail.clone()
        } else {
            Some(sheets.ground_name.clone())
        };
        let fix = to.map(|to| self.wanted("R", value, to));
        let message = format!("{} needs a {size}{way}{source}", self.title);
        Some(self.problem(Kind::Unmet, message, way, fix))
    }

    /// The voltage the pin may see.
    fn rated(&self, min: Option<f64>, max: f64, source: &str) -> Option<Problem> {
        let sheets = self.knower.sheets;
        let v = sheets.net_facts(self.net).volts?;
        (v > max + 1e-9 || min.is_some_and(|lo| v < lo - 1e-9)).then(|| {
            let message = format!(
                "{} is on {} at {v} V, beyond its {max} V rating{source}",
                self.title, sheets.netlist.nets[self.net].name
            );
            self.problem(Kind::OverRating, message, "rated", None)
        })
    }

    /// The supply voltage the pin works with.
    fn supply(&self, min: f64, max: f64, source: &str) -> Option<Problem> {
        let sheets = self.knower.sheets;
        let facts = sheets.net_facts(self.net);
        let v = facts.volts.filter(|_| !facts.ground)?;
        (v > max + 1e-9 || v < min - 1e-9).then(|| {
            let message = format!(
                "{} is on {} at {v} V but works on {min} V to {max} V{source}",
                self.title, sheets.netlist.nets[self.net].name
            );
            self.problem(Kind::WrongRail, message, "supply", None)
        })
    }

    fn problem(&self, kind: Kind, message: String, tag: &str, fix: Option<Fix>) -> Problem {
        Problem {
            kind,
            page: self.page,
            at: self.at,
            part: self.part,
            message,
            key: format!("{}:{}:{tag}", self.knower.gid, self.number),
            fix,
        }
    }

    /// The part a need wants, from this pin to net `to`.
    fn wanted(&self, prefix: &str, value: String, to: String) -> Fix {
        let Sheets {
            drawing,
            netlist,
            taken,
            ..
        } = self.knower.sheets;
        let pin_net = &netlist.nets[self.net];
        let (net_name, named) = if pin_net.is_named {
            (pin_net.name.clone(), true)
        } else {
            let pin = if self.name.is_empty() {
                self.number.to_string()
            } else {
                self.name.to_string()
            };
            (format!("{}_{pin}", self.knower.reference), false)
        };
        let to_style = crate::pin_net::label_style(drawing, &to);
        Wanted {
            prefix,
            value,
            page: self.page,
            at: self.at,
            out: self.outward,
            net_style: crate::pin_net::label_style(drawing, &net_name),
            net: net_name,
            named,
            to,
            to_style,
            taken: &taken[self.page],
        }
        .fix()
    }
}

#[cfg(test)]
mod tests;
