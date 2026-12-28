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

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::geometry::Pt;
use crate::model::{Drawing, NetStyle, PrimitiveKind};
use crate::netlist::{ItemRef, Net, Netlist};
use crate::units::group_id;

use crate::checks::Fix;
use wanted::Wanted;

mod wanted;

/// One thing a part's datasheet says, about some of its pins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    #[serde(flatten)]
    pub what: What,
    /// The pins it's about, by number.
    pub pins: Vec<i32>,
    /// Where it comes from: a datasheet section, table or page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

// Values are finite (the parser keeps no NaN), so equality is total.
impl Eq for Fact {}
impl Eq for What {}

/// What a [`Fact`] says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum What {
    /// A capacitor of `farads` from each pin to ground, within `within`
    /// millimetres of it on the board.
    Decoupling {
        farads: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        within: Option<f64>,
    },
    /// A crystal's load capacitor of `farads` from each pin to ground.
    Load { farads: f64 },
    /// A resistor from the pin to a supply.
    PullUp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ohms: Option<f64>,
    },
    /// A resistor from the pin to ground.
    PullDown {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ohms: Option<f64>,
    },
    /// The voltage the pin may see: at most `max`, at least `min`.
    Rated {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        max: f64,
    },
    /// The supply voltage the pin works with.
    Supply { min: f64, max: f64 },
}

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
    let passives = passives(drawing, netlist);
    // Ground for fixes to go to: the drawing's own, else GND.
    let ground_name = (0..netlist.nets.len())
        .find(|&n| netlist.nets[n].is_named && net_facts(drawing, netlist, n).ground)
        .map(|n| netlist.nets[n].name.clone())
        .unwrap_or_else(|| "GND".into());
    // What's on each sheet, for fixes to keep clear of.
    let taken: Vec<Vec<crate::geometry::Rect>> = drawing
        .pages
        .iter()
        .map(|page| {
            page.parts
                .iter()
                .map(crate::primitive::Extent::bounds)
                .collect()
        })
        .collect();
    let mut out = Vec::new();
    for group in crate::units::groups_paged(drawing) {
        let Some(info) = group.iter().find_map(|(_, part)| part.info.as_ref()) else {
            continue;
        };
        if info.facts.is_empty() {
            continue;
        }
        let reference = info.reference();
        // The supply a pull-up goes to: the rail the part's own supply
        // pins are on, else any of its pins' powered nets.
        let rail = {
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
                        let n = *netlist.net_of.get(&ItemRef {
                            part: part.id,
                            item: i,
                        })?;
                        let f = net_facts(drawing, netlist, n);
                        (!f.ground && f.volts.unwrap_or(0.0) > 0.0)
                            .then(|| netlist.nets[n].name.clone())
                    })
                })
            };
            powered(true).or_else(|| powered(false))
        };
        let gid = group.first().map(|(_, p)| group_id(p)).unwrap_or_default();
        // Each pin: where it is, its net, its name.
        let site = |number: i32| {
            group.iter().find_map(|(page, part)| {
                part.items.iter().enumerate().find_map(|(i, item)| {
                    (item.kind == PrimitiveKind::Pin && item.number == number).then(|| {
                        let net = netlist
                            .net_of
                            .get(&ItemRef {
                                part: part.id,
                                item: i,
                            })
                            .copied();
                        (*page, part.id, item, net)
                    })
                })
            })
        };
        for fact in &info.facts {
            let source = if fact.source.is_empty() {
                String::new()
            } else {
                format!(" ({})", fact.source)
            };
            // Decoupling: one capacitor to ground for each pin needing it
            // on a net.
            let mut wanted_on: Vec<(usize, usize)> = Vec::new();
            for &number in &fact.pins {
                let Some((page, part, item, net)) = site(number) else {
                    continue;
                };
                let name = item.text.clone();
                let at = item.points.first().copied().unwrap_or(Pt::ORIGIN);
                let outward = (at - item.pin_end()).unit().unwrap_or(Pt::new(-1.0, 0.0));
                let pin = if name.is_empty() {
                    format!("{reference} pin {number}")
                } else {
                    format!("{reference} {name}")
                };
                let mut push = |kind: Kind, message: String, tag: &str, fix: Option<Fix>| {
                    out.push(Problem {
                        kind,
                        page,
                        at,
                        part,
                        message,
                        key: format!("{gid}:{number}:{tag}"),
                        fix,
                    });
                };
                let Some(net) = net else {
                    continue;
                };
                let facts = net_facts(drawing, netlist, net);
                let pin_net = &netlist.nets[net];
                // The part a need wants, from this pin to net `to`.
                let wanted = |prefix: &str, value: String, to: String| {
                    let (net_name, named) = if pin_net.is_named {
                        (pin_net.name.clone(), true)
                    } else {
                        (
                            format!(
                                "{reference}_{}",
                                if name.is_empty() {
                                    number.to_string()
                                } else {
                                    name.clone()
                                }
                            ),
                            false,
                        )
                    };
                    let to_style = crate::pin_net::label_style(drawing, &to);
                    Wanted {
                        prefix,
                        value,
                        page,
                        at,
                        out: outward,
                        net_style: crate::pin_net::label_style(drawing, &net_name),
                        net: net_name,
                        named,
                        to,
                        to_style,
                        taken: &taken[page],
                    }
                    .fix()
                };
                match &fact.what {
                    What::Decoupling { farads, .. } | What::Load { farads } => {
                        let load = matches!(fact.what, What::Load { .. });
                        let slot = match wanted_on.iter().position(|(n, _)| *n == net) {
                            Some(i) => i,
                            None => {
                                wanted_on.push((net, 0));
                                wanted_on.len() - 1
                            }
                        };
                        wanted_on[slot].1 += 1;
                        let have = passives
                            .iter()
                            .filter(|p| p.prefix == "C" && near(p.value, Some(*farads)))
                            .filter(|p| {
                                let other = if p.nets[0] == net {
                                    p.nets[1]
                                } else if p.nets[1] == net {
                                    p.nets[0]
                                } else {
                                    return false;
                                };
                                net_facts(drawing, netlist, other).ground
                            })
                            .count();
                        if have < wanted_on[slot].1 {
                            push(
                                Kind::Unmet,
                                format!(
                                    "{pin} needs {}{} to ground{source}",
                                    show_value(*farads, "F"),
                                    if load { " load capacitor" } else { "" }
                                ),
                                if load { "load" } else { "decoupling" },
                                Some(wanted(
                                    "C",
                                    show_value(*farads, "F").replace(' ', ""),
                                    ground_name.clone(),
                                )),
                            );
                        }
                    }
                    What::PullUp { ohms } | What::PullDown { ohms } => {
                        let up = matches!(fact.what, What::PullUp { .. });
                        let met = passives.iter().any(|p| {
                            if p.prefix != "R" || !near(p.value, *ohms) {
                                return false;
                            }
                            let other = if p.nets[0] == net {
                                p.nets[1]
                            } else if p.nets[1] == net {
                                p.nets[0]
                            } else {
                                return false;
                            };
                            let to = net_facts(drawing, netlist, other);
                            if up {
                                !to.ground && to.volts.unwrap_or(0.0) > 0.0
                            } else {
                                to.ground
                            }
                        });
                        let met = met || (!up && has_its_own(drawing, pin_net, part, &name));
                        if !met {
                            let size = ohms
                                .map(|r| format!("{} ", show_value(r, "Ω")))
                                .unwrap_or_default();
                            let way = if up { "pull-up" } else { "pull-down" };
                            let value = show_value(ohms.unwrap_or(10e3), "Ω").replace(' ', "");
                            let to = if up {
                                rail.clone()
                            } else {
                                Some(ground_name.clone())
                            };
                            let fix = to.map(|to| wanted("R", value, to));
                            push(
                                Kind::Unmet,
                                format!("{pin} needs a {size}{way}{source}"),
                                way,
                                fix,
                            );
                        }
                    }
                    What::Rated { min, max } => {
                        if let Some(v) = facts.volts {
                            if v > *max + 1e-9 || min.is_some_and(|lo| v < lo - 1e-9) {
                                push(
                                    Kind::OverRating,
                                    format!("{pin} is on {} at {v} V, beyond its {max} V rating{source}", netlist.nets[net].name),
                                    "rated",
                                    None,
                                );
                            }
                        }
                    }
                    What::Supply { min, max } => {
                        if let Some(v) = facts.volts.filter(|_| !facts.ground) {
                            if v > *max + 1e-9 || v < *min - 1e-9 {
                                push(
                                    Kind::WrongRail,
                                    format!(
                                        "{pin} is on {} at {v} V but works on {min} V to {max} V{source}",
                                        netlist.nets[net].name
                                    ),
                                    "supply",
                                    None,
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
