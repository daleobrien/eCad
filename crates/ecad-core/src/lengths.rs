//! How long nets are routed on the board, against what the schematic asks:
//! a net's longest (`NetProps.length`) and shortest
//! (`NetProps.min_length`), and a differential pair's two nets
//! (`NetProps.pair_with`) matching each other.
//!
//! A net's routed length is its tracks' lengths added up (vias aren't
//! counted). [`lengths`] gives it for every net with a limit or a partner,
//! with whether the net is fully routed; [`problems`] turns those into Design
//! Check's: a net longer than its limit, a fully routed net shorter than
//! its shortest, and a fully routed pair whose lengths differ by more than
//! [`SKEW`].

use std::collections::HashMap;

use crate::board_copper::{BoardCopper, Problem};
use crate::findings::Rule;
use crate::geometry::Pt;
use crate::model::Drawing;
use crate::netlist::Netlist;

/// The most a differential pair's two lengths may differ, millimetres.
pub const SKEW: f64 = 0.5;

/// A net whose length matters, and how far it's routed.
#[derive(Clone, Debug, PartialEq)]
pub struct NetLength {
    pub net: usize,
    pub name: String,
    /// Its tracks' lengths added up, millimetres.
    pub routed: f64,
    /// The longest it may be.
    pub limit: Option<f64>,
    /// The shortest it should be.
    pub min: Option<f64>,
    /// The other net of its differential pair.
    pub pair: Option<usize>,
    /// Whether it has nothing left to route.
    pub done: bool,
    /// The start of its first track, if it has one.
    pub at: Option<Pt>,
}

impl NetLength {
    /// How far along its limit it is, 0 to 1 (and past 1 when over).
    pub fn progress(&self) -> Option<f64> {
        self.limit.filter(|l| *l > 0.0).map(|l| self.routed / l)
    }

    pub fn too_long(&self) -> bool {
        self.limit.is_some_and(|l| self.routed > l + 1e-9)
    }

    /// Fully routed, and shorter than its shortest by more than a
    /// hundredth of a millimetre.
    pub fn too_short(&self) -> bool {
        self.done && self.short_by() > 0.01
    }

    /// How much shorter than its shortest it is (0 if it isn't).
    pub fn short_by(&self) -> f64 {
        self.min.map_or(0.0, |m| (m - self.routed).max(0.0))
    }
}

/// Each net's routed length and where its first track starts.
pub fn routed(copper: &BoardCopper) -> HashMap<usize, (f64, Pt)> {
    let mut out: HashMap<usize, (f64, Pt)> = HashMap::new();
    for (t, track) in copper.tracks.iter().enumerate() {
        let Some(net) = copper.net_of_track(t) else {
            continue;
        };
        let length: f64 = track.segments().iter().map(|(a, b)| a.distance(*b)).sum();
        let start = track.points.first().copied().unwrap_or(Pt::ORIGIN);
        out.entry(net).or_insert((0.0, start)).0 += length;
    }
    out
}

/// The differential pairs the schematic names, by net index, each once,
/// lower index first. One side naming the other is enough.
pub fn pairs(drawing: &Drawing, netlist: &Netlist) -> Vec<(usize, usize)> {
    let index: HashMap<&str, usize> = netlist
        .nets
        .iter()
        .enumerate()
        .map(|(i, n)| (n.name.as_str(), i))
        .collect();
    let mut out: Vec<(usize, usize)> = netlist
        .nets
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let other = drawing.net_props(&n.name).pair_with?;
            let j = *index.get(other.as_str())?;
            (i != j).then_some((i.min(j), i.max(j)))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// What's wanted of a net's length: its longest, shortest and partner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wanted {
    pub net: usize,
    pub limit: Option<f64>,
    pub min: Option<f64>,
    pub pair: Option<usize>,
}

/// Every net with a length limit, a shortest or a partner: how long it's
/// routed, its limits and partner, and whether it's done (`netlist` is the
/// drawing's).
pub fn lengths(drawing: &Drawing, netlist: &Netlist, copper: &BoardCopper) -> Vec<NetLength> {
    let mut wanted: Vec<Wanted> = Vec::new();
    for (i, net) in netlist.nets.iter().enumerate() {
        let props = drawing.net_props(&net.name);
        let limit = props.length.filter(|l| *l > 0.0);
        let min = props.min_length.filter(|l| *l > 0.0);
        if limit.is_some() || min.is_some() {
            wanted.push(Wanted {
                net: i,
                limit,
                min,
                pair: None,
            });
        }
    }
    for (a, b) in pairs(drawing, netlist) {
        for (me, other) in [(a, b), (b, a)] {
            match wanted.iter_mut().find(|w| w.net == me) {
                Some(w) => w.pair = Some(other),
                None => wanted.push(Wanted {
                    net: me,
                    pair: Some(other),
                    ..Wanted::default()
                }),
            }
        }
    }
    measure(copper, &wanted, |n| {
        netlist
            .nets
            .get(n)
            .map(|net| net.name.clone())
            .unwrap_or_default()
    })
}

/// [`lengths`] for the nets in `wanted`, named by `name`.
fn measure(
    copper: &BoardCopper,
    wanted: &[Wanted],
    name: impl Fn(usize) -> String,
) -> Vec<NetLength> {
    let routed = routed(copper);
    let unrouted = copper.unrouted();
    let mut out: Vec<NetLength> = wanted
        .iter()
        .map(
            |&Wanted {
                 net,
                 limit,
                 min,
                 pair,
             }| {
                let (length, at) = match routed.get(&net) {
                    Some(&(l, at)) => (l, Some(at)),
                    None => (0.0, None),
                };
                NetLength {
                    net,
                    name: name(net),
                    routed: length,
                    limit,
                    min,
                    pair,
                    done: length > 0.0 && !unrouted.iter().any(|line| line.net == net),
                    at,
                }
            },
        )
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Design Check's problems with `lengths`: nets over their limit, routed
/// nets short of their shortest, and fully routed pairs that don't match.
pub fn problems(lengths: &[NetLength]) -> Vec<Problem> {
    let mm = |v: f64| format!("{v:.2}");
    let mut out = Vec::new();
    for net in lengths {
        if let (true, Some(limit), Some(at)) = (net.too_long(), net.limit, net.at) {
            out.push(Problem {
                tracks: Vec::new(),
                error: true,
                message: format!(
                    "{} is routed {} mm long; its limit is {} mm",
                    net.name,
                    mm(net.routed),
                    mm(limit)
                ),
                at,
                rule: Rule::TooLong,
                fix: None,
                key: Rule::TooLong.key(&net.name),
            });
        }
        if let (true, Some(min), Some(at)) = (net.too_short(), net.min, net.at) {
            out.push(Problem {
                tracks: Vec::new(),
                error: false,
                message: format!(
                    "{} is routed {} mm long; it should be at least {} mm",
                    net.name,
                    mm(net.routed),
                    mm(min)
                ),
                at,
                rule: Rule::TooShort,
                fix: None,
                key: Rule::TooShort.key(&net.name),
            });
        }
        let Some(other) = net.pair.and_then(|p| lengths.iter().find(|n| n.net == p)) else {
            continue;
        };
        // Each pair once, from its lower net.
        if net.net > other.net || !net.done || !other.done {
            continue;
        }
        let skew = (net.routed - other.routed).abs();
        if skew > SKEW {
            out.push(Problem {
                tracks: Vec::new(),
                error: false,
                message: format!(
                    "{} and {} differ by {} mm ({} and {} mm); a pair should match within {} mm",
                    net.name,
                    other.name,
                    mm(skew),
                    mm(net.routed),
                    mm(other.routed),
                    mm(SKEW)
                ),
                at: net.at.or(other.at).unwrap_or(Pt::ORIGIN),
                rule: Rule::PairSkew,
                fix: None,
                key: Rule::PairSkew.key(format!("{}:{}", net.name, other.name)),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_copper::{copper, pad, track};

    /// Net 0 from (0, 0) to (10, 0), net 1 from (0, 2) to (10, 2), each
    /// routed by a track of `a` and `b` (a track ends at a pad, joined to
    /// the first, and to the second when `joined`).
    fn board(a: &[(f64, f64)], b: &[(f64, f64)], joined: bool) -> BoardCopper {
        let mut c = copper(
            vec![
                pad("A", 0.0, 0.0, 0),
                pad("B", 10.0, 0.0, 0),
                pad("C", 0.0, 2.0, 1),
                pad("D", 10.0, 2.0, 1),
            ],
            vec![(track(a), Some(0)), (track(b), Some(2))],
            Vec::new(),
        );
        if joined {
            // Both pads of each net in one group with its track.
            c.group[1] = 0;
            c.group[3] = 2;
        }
        c
    }

    fn limited(net: usize, limit: Option<f64>, min: Option<f64>) -> Wanted {
        Wanted {
            net,
            limit,
            min,
            pair: None,
        }
    }

    fn paired(net: usize, pair: usize) -> Wanted {
        Wanted {
            net,
            pair: Some(pair),
            ..Wanted::default()
        }
    }

    #[test]
    fn a_routed_net_short_of_its_shortest_is_too_short() {
        let c = board(&[(0.0, 0.0), (10.0, 0.0)], &[(0.0, 2.0), (10.0, 2.0)], true);
        let found = measure(&c, &[limited(0, None, Some(12.0))], named);
        assert!(found[0].too_short());
        assert!((found[0].short_by() - 2.0).abs() < 1e-9);
        let p = problems(&found);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].rule, Rule::TooShort);
        assert!(p[0]
            .message
            .starts_with("DP is routed 10.00 mm long; it should be at least 12.00 mm"));
        // Long enough, or not yet routed: nothing.
        assert!(problems(&measure(&c, &[limited(0, None, Some(9.0))], named)).is_empty());
        let c = board(
            &[(0.0, 0.0), (10.0, 0.0)],
            &[(0.0, 2.0), (10.0, 2.0)],
            false,
        );
        assert!(problems(&measure(&c, &[limited(0, None, Some(12.0))], named)).is_empty());
    }

    fn named(n: usize) -> String {
        ["DP", "DM"][n].to_string()
    }

    #[test]
    fn a_net_over_its_limit_is_too_long() {
        let c = board(
            &[(0.0, 0.0), (5.0, 5.0), (10.0, 0.0)],
            &[(0.0, 2.0), (10.0, 2.0)],
            true,
        );
        let found = measure(&c, &[limited(0, Some(12.0), None)], named);
        assert_eq!(found.len(), 1);
        assert!((found[0].routed - 2.0 * 50f64.sqrt()).abs() < 1e-9);
        assert!(found[0].too_long() && found[0].done);
        let p = problems(&found);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].rule, Rule::TooLong);
        assert!(p[0]
            .message
            .starts_with("DP is routed 14.14 mm long; its limit is 12.00 mm"));
        assert!(
            measure(&c, &[limited(0, Some(15.0), None)], named)[0]
                .progress()
                .unwrap()
                < 1.0
        );
    }

    #[test]
    fn a_pair_that_differs_is_flagged_once_both_are_routed() {
        let wanted = [paired(0, 1), paired(1, 0)];
        let long = [(0.0, 2.0), (5.0, 4.0), (10.0, 2.0)];
        let c = board(&[(0.0, 0.0), (10.0, 0.0)], &long, true);
        let p = problems(&measure(&c, &wanted, named));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].rule, Rule::PairSkew);
        assert!(
            p[0].message.starts_with("DP and DM differ by 0.77 mm"),
            "{}",
            p[0].message
        );

        // Not yet routed: no verdict.
        let c = board(&[(0.0, 0.0), (10.0, 0.0)], &long, false);
        assert!(problems(&measure(&c, &wanted, named)).is_empty());

        // Matched.
        let c = board(&[(0.0, 0.0), (10.0, 0.0)], &[(0.0, 2.0), (10.0, 2.0)], true);
        assert!(problems(&measure(&c, &wanted, named)).is_empty());
    }

    #[test]
    fn pairs_come_from_either_side_once() {
        use crate::model::Part;
        use crate::model::{Primitive, PrimitiveKind};
        use crate::net_props::NetProps;
        let label = |name: &str, x: f64| {
            let mut item = Primitive::new(PrimitiveKind::NetLabel, vec![Pt::new(x, 0.0)]);
            item.text = name.into();
            Part::new(vec![item], None)
        };
        let mut d = Drawing::new_drawing();
        d.pages[0].parts = vec![label("DP", 0.0), label("DM", 50.0), label("CLK", 100.0)];
        d.set_net_props(
            "DP",
            NetProps {
                pair_with: Some("DM".into()),
                ..NetProps::default()
            },
        );
        let netlist = Netlist::new(&d);
        let found = pairs(&d, &netlist);
        assert_eq!(found.len(), 1);
        let names: Vec<&str> = [found[0].0, found[0].1]
            .iter()
            .map(|&n| netlist.nets[n].name.as_str())
            .collect();
        assert!(names.contains(&"DP") && names.contains(&"DM"));
    }
}
