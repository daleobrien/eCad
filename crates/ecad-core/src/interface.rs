//! Interfaces: typed sets of pins that work together (I2C, SPI, UART, USB,
//! CAN, JTAG, SWD, or any other kind named on a part), matched by role.
//!
//! A part declares its interfaces as [`Port`]s in its details: a name
//! ("I2C1"), a kind ("I2C") and which pin plays which role (SDA on pin 5).
//! An MCU can declare several ports over the same pins for their alternate
//! functions; ports can also be found from pin names ([`suggest`]).
//!
//! Connecting two ports of one kind ([`connect`]) joins their pins role by
//! role: SDA to SDA, but TX to RX, as a UART needs. Each pair is joined by
//! name, with a stub and label at each pin ([`crate::pin_net`]), on the net
//! either pin is on already or a new one named for the port and role.
//! Pins on one net whose roles can't meet (SDA on SCL, TX on TX) are a
//! mistake Design Check points out ([`clashes`]).

use std::collections::HashMap;

use uuid::Uuid;

use crate::geometry::Pt;
use crate::model::{Drawing, Port, PortPin, PrimitiveKind};
use crate::netlist::{ItemRef, Netlist};
use crate::units::group_id;

/// One role in a kind of interface.
#[derive(Debug)]
pub struct Role {
    pub name: &'static str,
    /// The role it meets on the other side, if not its own (UART TX meets
    /// RX).
    pub partner: Option<&'static str>,
    /// Whether a port of this kind needs it.
    pub required: bool,
    /// Pin names that play it.
    pub aliases: &'static [&'static str],
}

/// A kind of interface and its roles.
#[derive(Debug)]
pub struct Kind {
    pub name: &'static str,
    /// Names a numbered instance of it starts with on a pin ("USART2").
    pub prefixes: &'static [&'static str],
    pub roles: &'static [Role],
}

const fn role(name: &'static str, required: bool, aliases: &'static [&'static str]) -> Role {
    Role {
        name,
        partner: None,
        required,
        aliases,
    }
}

const fn crossed(
    name: &'static str,
    partner: &'static str,
    required: bool,
    aliases: &'static [&'static str],
) -> Role {
    Role {
        name,
        partner: Some(partner),
        required,
        aliases,
    }
}

/// The kinds eCad knows.
pub const KINDS: &[Kind] = &[
    Kind {
        name: "I2C",
        prefixes: &["I2C", "TWI"],
        roles: &[
            role("SDA", true, &["SDA", "SDAT", "TWD"]),
            role("SCL", true, &["SCL", "TWCK"]),
        ],
    },
    Kind {
        name: "SPI",
        prefixes: &["SPI"],
        roles: &[
            role("SCK", true, &["SCK", "SCLK", "SPC"]),
            role("MOSI", false, &["MOSI", "SDI", "DIN", "COPI", "SIMO", "SI"]),
            role(
                "MISO",
                false,
                &["MISO", "SDO", "DOUT", "CIPO", "SOMI", "SO"],
            ),
            role("CS", false, &["CS", "SS", "NSS", "CSN", "NCS", "CSB"]),
        ],
    },
    Kind {
        name: "UART",
        prefixes: &["UART", "USART", "LPUART"],
        roles: &[
            crossed("TX", "RX", true, &["TX", "TXD", "TXO"]),
            crossed("RX", "TX", true, &["RX", "RXD", "RXI"]),
            crossed("RTS", "CTS", false, &["RTS"]),
            crossed("CTS", "RTS", false, &["CTS"]),
        ],
    },
    Kind {
        name: "USB",
        prefixes: &["USB", "OTG"],
        roles: &[
            role("D+", true, &["D+", "DP", "USBDP", "UDP"]),
            role("D-", true, &["D-", "DM", "DN", "USBDM", "UDM"]),
        ],
    },
    Kind {
        name: "CAN",
        prefixes: &["CAN", "FDCAN"],
        roles: &[role("CANH", true, &["CANH"]), role("CANL", true, &["CANL"])],
    },
    Kind {
        name: "JTAG",
        prefixes: &["JTAG"],
        roles: &[
            role("TCK", true, &["TCK", "JTCK"]),
            role("TMS", true, &["TMS", "JTMS"]),
            role("TDI", true, &["TDI", "JTDI"]),
            role("TDO", true, &["TDO", "JTDO"]),
            role("TRST", false, &["TRST", "NTRST", "JTRST"]),
        ],
    },
    Kind {
        name: "SWD",
        prefixes: &["SWD"],
        roles: &[
            role("SWDIO", true, &["SWDIO", "SWD"]),
            role("SWCLK", true, &["SWCLK", "SWCK"]),
        ],
    },
];

/// The built-in kind called `name` (any case).
pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS
        .iter()
        .find(|k| k.name.eq_ignore_ascii_case(name.trim()))
}

/// Whether a pin playing `a` may share a net with one playing `b`, in an
/// interface of kind `kind`: the same role, or for a crossed role (UART TX)
/// its partner.
pub fn meets(kind_name: &str, a: &str, b: &str) -> bool {
    match kind(kind_name).and_then(|k| k.roles.iter().find(|r| r.name.eq_ignore_ascii_case(a))) {
        Some(Role {
            partner: Some(p), ..
        }) => p.eq_ignore_ascii_case(b),
        _ => a.eq_ignore_ascii_case(b),
    }
}

/// The role on the other side that meets `role`.
pub fn partner(kind_name: &str, role: &str) -> String {
    kind(kind_name)
        .and_then(|k| k.roles.iter().find(|r| r.name.eq_ignore_ascii_case(role)))
        .and_then(|r| r.partner)
        .map_or_else(|| role.to_string(), str::to_string)
}

/// The words of pin name `name`, upper case, with marks for "active low"
/// taken off (`~CS`, `CS#`).
fn tokens(name: &str) -> Vec<String> {
    name.split(['/', '_', ' ', ',', '(', ')', '.', '|', ':'])
        .map(|t| {
            t.trim()
                .trim_start_matches(['~', '!'])
                .trim_end_matches('#')
                .to_uppercase()
        })
        .filter(|t| !t.is_empty())
        .collect()
}

/// The roles found for one instance of a kind, each with its pin.
type Found = Vec<(&'static str, i32)>;

/// The ports pins `pins` (number and name) look like they form: for each
/// kind, each numbered instance with every role it needs and at least two
/// roles found. Named for the instance ("I2C1"), or the kind.
pub fn suggest(pins: &[(i32, String)]) -> Vec<Port> {
    let mut out = Vec::new();
    for kind in KINDS {
        // Instance (the part of the name saying which one) to role to pin.
        let mut found: Vec<(Option<String>, Found)> = Vec::new();
        for (number, name) in pins {
            let words = tokens(name);
            let instance = words.iter().find_map(|w| {
                kind.prefixes.iter().find_map(|p| {
                    let rest = w.strip_prefix(p)?;
                    (!rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
                        .then(|| format!("{}{rest}", kind.name))
                })
            });
            let joined: String = words.concat();
            for role in kind.roles {
                // The role's name as a word ("SDA"), numbered ("SDA1"), or
                // the whole name run together ("CAN_H" as "CANH").
                let hit = words.iter().find_map(|w| {
                    let bare = w.trim_end_matches(|c: char| c.is_ascii_digit());
                    role.aliases.contains(&bare).then(|| {
                        (bare.len() < w.len()).then(|| format!("{}{}", kind.name, &w[bare.len()..]))
                    })
                });
                let hit = hit.or_else(|| role.aliases.contains(&joined.as_str()).then_some(None));
                let Some(numbered) = hit else { continue };
                let which = instance.clone().or(numbered);
                let slot = match found.iter().position(|(i, _)| *i == which) {
                    Some(i) => i,
                    None => {
                        found.push((which, Vec::new()));
                        found.len() - 1
                    }
                };
                if !found[slot].1.iter().any(|(r, _)| *r == role.name) {
                    found[slot].1.push((role.name, *number));
                }
            }
        }
        for (instance, roles) in found {
            let has = |name: &str| roles.iter().any(|(r, _)| *r == name);
            let complete = kind
                .roles
                .iter()
                .filter(|r| r.required)
                .all(|r| has(r.name));
            if !complete || roles.len() < 2 {
                continue;
            }
            // In the kind's order.
            let pins = kind
                .roles
                .iter()
                .filter_map(|r| roles.iter().find(|(name, _)| *name == r.name))
                .map(|(role, pin)| PortPin {
                    role: role.to_string(),
                    pin: *pin,
                })
                .collect();
            out.push(Port {
                name: instance.unwrap_or_else(|| kind.name.to_string()),
                kind: kind.name.to_string(),
                pins,
            });
        }
    }
    out
}

/// One pair of pins two ports join.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub role: String,
    pub pin: i32,
    pub other_role: String,
    pub other_pin: i32,
}

/// How two ports' pins meet: the pairs, and roles one has that the other
/// doesn't.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Matching {
    pub pairs: Vec<Pair>,
    /// Roles of the first with nothing to meet, then of the second.
    pub alone: Vec<String>,
    pub other_alone: Vec<String>,
}

/// Port `a`'s pins matched with `b`'s by role; why not, if they're of
/// different kinds.
pub fn match_ports(a: &Port, b: &Port) -> Result<Matching, String> {
    if !a.kind.eq_ignore_ascii_case(&b.kind) {
        return Err(format!(
            "{} is {} and {} is {}: only ports of one kind connect",
            a.name, a.kind, b.name, b.kind
        ));
    }
    let mut matching = Matching::default();
    let mut used = vec![false; b.pins.len()];
    for pin in &a.pins {
        let wanted = partner(&a.kind, &pin.role);
        match b
            .pins
            .iter()
            .enumerate()
            .find(|(i, q)| !used[*i] && q.role.eq_ignore_ascii_case(&wanted))
        {
            Some((i, q)) => {
                used[i] = true;
                matching.pairs.push(Pair {
                    role: pin.role.clone(),
                    pin: pin.pin,
                    other_role: q.role.clone(),
                    other_pin: q.pin,
                });
            }
            None => matching.alone.push(pin.role.clone()),
        }
    }
    matching.other_alone = b
        .pins
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|(q, _)| q.role.clone())
        .collect();
    Ok(matching)
}

/// A port on a placed part.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// The physical part (its unit group, or its id).
    pub group: Uuid,
    /// One of its placed units, and the page that's on.
    pub part: Uuid,
    pub page: usize,
    pub reference: String,
    /// Which of its ports.
    pub index: usize,
    pub port: Port,
}

impl Placed {
    /// "U1 I2C1".
    pub fn label(&self) -> String {
        format!("{} {}", self.reference, self.port.name)
    }
}

/// Every port on the parts in `drawing`, each physical part once.
pub fn ports(drawing: &Drawing) -> Vec<Placed> {
    let mut out = Vec::new();
    for group in crate::units::groups_paged(drawing) {
        let Some(&(page, part)) = group.first() else {
            continue;
        };
        let Some(info) = &part.info else { continue };
        for (index, port) in info.ports.iter().enumerate() {
            out.push(Placed {
                group: group_id(part),
                part: part.id,
                page,
                reference: info.reference(),
                index,
                port: port.clone(),
            });
        }
    }
    out
}

/// Pin `number` of physical part `group`: its page, its unit and which item.
fn find_pin(drawing: &Drawing, group: Uuid, number: i32) -> Option<(usize, Uuid, usize)> {
    drawing.pages.iter().enumerate().find_map(|(p, page)| {
        page.parts
            .iter()
            .filter(|part| group_id(part) == group)
            .find_map(|part| {
                part.items
                    .iter()
                    .position(|item| item.kind == PrimitiveKind::Pin && item.number == number)
                    .map(|i| (p, part.id, i))
            })
    })
}

/// What connecting two ports did.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Connected {
    /// Pins joined, and pairs already on one net.
    pub joined: usize,
    pub already: usize,
    /// What couldn't be done, in plain words.
    pub problems: Vec<String>,
}

/// Join port `a`'s pins to port `b`'s, role by role, by name: each pair on
/// the net either is on already, else a new one named for `a` and the role.
/// A pair already on two different nets is left, and said.
pub fn connect(drawing: &mut Drawing, a: &Placed, b: &Placed) -> Result<Connected, String> {
    if a.group == b.group {
        return Err("A port can't connect to its own part".into());
    }
    let matching = match_ports(&a.port, &b.port)?;
    let mut done = Connected::default();
    for role in &matching.alone {
        done.problems.push(format!(
            "{} {role} has nothing to meet on {}",
            a.label(),
            b.label()
        ));
    }
    for role in &matching.other_alone {
        done.problems.push(format!(
            "{} {role} has nothing to meet on {}",
            b.label(),
            a.label()
        ));
    }
    for pair in &matching.pairs {
        let netlist = Netlist::new(drawing);
        let (Some(pa), Some(pb)) = (
            find_pin(drawing, a.group, pair.pin),
            find_pin(drawing, b.group, pair.other_pin),
        ) else {
            done.problems.push(format!(
                "{} {} or {} {} isn't a pin on its part",
                a.label(),
                pair.role,
                b.label(),
                pair.other_role
            ));
            continue;
        };
        let net_of = |(_, part, item): (usize, Uuid, usize)| {
            netlist
                .net_of
                .get(&ItemRef { part, item })
                .map(|&n| &netlist.nets[n])
                .filter(|net| net.is_named)
                .map(|net| net.name.clone())
        };
        let name = match (net_of(pa), net_of(pb)) {
            (Some(x), Some(y)) if x == y => {
                done.already += 1;
                continue;
            }
            (Some(x), Some(y)) => {
                done.problems.push(format!(
                    "{} {} is on {x} and {} {} on {y}: left as they are",
                    a.reference, pair.role, b.reference, pair.other_role
                ));
                continue;
            }
            (Some(x), None) | (None, Some(x)) => x,
            (None, None) => fresh_name(&netlist, a, &pair.role),
        };
        let style = crate::pin_net::label_style(drawing, &name);
        for (page, part, item) in [pa, pb] {
            if net_of((page, part, item)).as_deref() == Some(name.as_str()) {
                continue;
            }
            if crate::pin_net::connect_pin(&mut drawing.pages[page], part, item, &name, style) {
                done.joined += 1;
            }
        }
    }
    Ok(done)
}

/// A name for a new net from port `a`'s `role`: "I2C1_SDA", or with the
/// part's reference first if that's taken ("U1_I2C1_SDA").
fn fresh_name(netlist: &Netlist, a: &Placed, role: &str) -> String {
    let taken = |name: &str| netlist.nets.iter().any(|n| n.is_named && n.name == name);
    let plain = format!("{}_{role}", a.port.name);
    if !taken(&plain) {
        return plain;
    }
    let mut name = format!("{}_{}_{role}", a.reference, a.port.name);
    let mut n = 2;
    while taken(&name) {
        name = format!("{}_{}_{role}_{n}", a.reference, a.port.name);
        n += 1;
    }
    name
}

/// Pins on one net whose roles can't meet.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    pub page: usize,
    pub at: Pt,
    pub part: Uuid,
    pub message: String,
    /// Names it for waiving.
    pub key: String,
}

/// Every pair of pins of two parts on one net whose ports give them roles
/// of one kind that can't meet (SDA on SCL, TX on TX).
pub fn clashes(drawing: &Drawing, netlist: &Netlist) -> Vec<Clash> {
    // Each pin's roles: (kind, role, port name).
    struct Site {
        page: usize,
        part: Uuid,
        group: Uuid,
        at: Pt,
        name: String,
        roles: Vec<(String, String, String)>,
    }
    let mut by_net: HashMap<usize, Vec<Site>> = HashMap::new();
    for (page, sheet) in drawing.pages.iter().enumerate() {
        for part in &sheet.parts {
            let Some(info) = &part.info else { continue };
            if info.ports.is_empty() {
                continue;
            }
            for (i, item) in part.items.iter().enumerate() {
                if item.kind != PrimitiveKind::Pin {
                    continue;
                }
                let roles: Vec<(String, String, String)> =
                    info.ports
                        .iter()
                        .flat_map(|port| {
                            port.pins.iter().filter(|p| p.pin == item.number).map(|p| {
                                (port.kind.to_uppercase(), p.role.clone(), port.name.clone())
                            })
                        })
                        .collect();
                if roles.is_empty() {
                    continue;
                }
                let Some(&net) = netlist.net_of.get(&ItemRef {
                    part: part.id,
                    item: i,
                }) else {
                    continue;
                };
                by_net.entry(net).or_default().push(Site {
                    page,
                    part: part.id,
                    group: group_id(part),
                    at: item.points.first().copied().unwrap_or(Pt::ORIGIN),
                    name: info.reference(),
                    roles,
                });
            }
        }
    }
    let mut out = Vec::new();
    let mut nets: Vec<usize> = by_net.keys().copied().collect();
    nets.sort_unstable();
    for net in nets {
        let sites = &by_net[&net];
        for (i, x) in sites.iter().enumerate() {
            for y in &sites[i + 1..] {
                if x.group == y.group {
                    continue;
                }
                let mut shared = false;
                let mut fits = false;
                let mut example = None;
                for (kx, rx, px) in &x.roles {
                    for (ky, ry, py) in &y.roles {
                        if kx != ky {
                            continue;
                        }
                        shared = true;
                        if meets(kx, rx, ry) {
                            fits = true;
                        } else if example.is_none() {
                            example = Some((rx.clone(), px.clone(), ry.clone(), py.clone()));
                        }
                    }
                }
                let (Some((rx, px, ry, py)), true, false) = (example, shared, fits) else {
                    continue;
                };
                let net_name = &netlist.nets[net].name;
                out.push(Clash {
                    page: y.page,
                    at: y.at,
                    part: y.part,
                    message: format!(
                        "{} {rx} ({px}) meets {} {ry} ({py}) on {net_name}",
                        x.name, y.name
                    ),
                    key: format!("{}:{rx}:{}:{ry}", x.name, y.name),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
