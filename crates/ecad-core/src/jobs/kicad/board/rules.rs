//! A KiCad board's rules, from its project file (`.kicad_pro`, JSON): the
//! board-wide minimums as the board's own fab limits, the `Default` net
//! class as the board's track width and clearance, every other class as a
//! class of the drawing's own, and each net given its class (K3 of
//! `docs/evals.md`).
//!
//! What has no place in eCad (via sizes per class, `.kicad_dru` custom
//! rules, patterns eCad can't read) is noted, not guessed at. KiCad checks
//! the project sets to warning or ignore are kept as the rules eCad's
//! check needn't hold the designer's routing to (`relaxed`).

use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use serde_json::Value;

use super::BoardImport;
use crate::checks::Rule;
use crate::kicad::SExpr;
use crate::model::Drawing;
use crate::net_props::{BaseClass, NetClass};
use crate::netlist::Netlist;
use crate::rules::{Fab, FabLimits};

impl BoardImport {
    /// Bring in the board's rules from its project file's text (`project`,
    /// a `.kicad_pro`) and, if it has one, its custom rules file's
    /// (`custom`, a `.kicad_dru`), which eCad skips with a note. What
    /// doesn't come in exactly goes in [`BoardImport::notes`].
    pub fn add_rules(&mut self, project: &str, custom: Option<&str>) -> Result<()> {
        let json: Value =
            serde_json::from_str(project).context("the project file isn't KiCad's JSON")?;
        if !json.is_object() {
            bail!("the project file isn't a KiCad project (.kicad_pro)");
        }
        apply(
            &mut self.drawing,
            &json,
            "The project file",
            &mut self.notes,
        );
        self.relaxed = relaxed(&json["board"]["design_settings"]["rule_severities"]);
        if !self.relaxed.is_empty() {
            let names: Vec<&str> = self.relaxed.iter().map(|r| r.slug()).collect();
            self.notes.push(format!(
                "KiCad's DRC doesn't count {} on this board (set to warning or ignore).",
                names.join(", ")
            ));
        }
        if let Some(custom) = custom {
            let rules = custom
                .lines()
                .filter(|line| line.trim_start().starts_with("(rule "))
                .count();
            if rules > 0 {
                self.notes.push(format!(
                    "{rules} custom rules (.kicad_dru) were skipped: eCad has no custom rules."
                ));
            }
        }
        Ok(())
    }
}

/// KiCad's DRC checks, by their name in `rule_severities`, and the eCad
/// rule each is.
const SEVERITIES: [(&str, Rule); 3] = [
    ("clearance", Rule::TooClose),
    ("copper_edge_clearance", Rule::NearEdge),
    ("track_width", Rule::NarrowForFab),
];

/// Whether `severities` sets KiCad's check `name` below an error.
fn below_error(severities: &Value, name: &str) -> bool {
    let severity = severities.get(name).and_then(Value::as_str);
    severity.is_some_and(|s| s != "error")
}

/// The eCad rules whose KiCad checks `severities` sets below an error.
fn relaxed(severities: &Value) -> Vec<Rule> {
    SEVERITIES
        .iter()
        .filter(|(name, _)| below_error(severities, name))
        .map(|(_, rule)| *rule)
        .collect()
}

/// A millimetre value from the file, to a tenth of a micrometre (KiCad
/// writes 0.2 as 0.19999999999999998).
fn mm(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| (v * 1e4).round() / 1e4)
}

/// The board's minimums from `board.design_settings.rules`. KiCad has one
/// clearance for all copper, so the pad, via and plated-hole gaps are it
/// too. What the file leaves out is KiCad's default; their keys are
/// returned.
fn fab_limits(rules: &Value) -> (FabLimits, Vec<&'static str>) {
    let mut missing = Vec::new();
    let mut get = |keys: &[&'static str], default: f64| match keys
        .iter()
        .find_map(|key| rules.get(*key).and_then(mm))
    {
        Some(value) => value,
        None => {
            missing.push(keys[0]);
            default
        }
    };
    let gap = get(&["min_clearance"], 0.0);
    let limits = FabLimits {
        track: get(&["min_track_width"], 0.0),
        gap,
        drill: get(&["min_through_hole_diameter"], 0.3),
        via_diameter: get(&["min_via_diameter"], 0.5),
        ring: get(&["min_via_annular_width", "min_via_annulus"], 0.1),
        hole_gap: get(&["min_hole_to_hole"], 0.25),
        pad_gap: gap,
        via_gap: gap,
        hole_track: gap,
        // KiCad's is for every hole.
        bare_hole: rules.get("min_hole_clearance").and_then(mm),
        plated_hole: rules.get("min_hole_clearance").and_then(mm),
        edge: get(&["min_copper_edge_clearance"], 0.0),
    };
    (limits, missing)
}

/// A net class as the project file has it.
#[derive(Clone, Debug, PartialEq)]
struct KiClass {
    name: String,
    track_width: Option<f64>,
    clearance: Option<f64>,
    /// KiCad 8 and later: the lower, the more it counts when a net is in
    /// several classes. `Default` has the most.
    priority: Option<i64>,
    has_via: bool,
    /// KiCad 6: the class's nets, by name.
    nets: Vec<String>,
}

impl KiClass {
    fn of(class: &Value) -> Option<KiClass> {
        let name = class.get("name")?.as_str()?.to_string();
        Some(KiClass {
            track_width: class.get("track_width").and_then(mm).filter(|w| *w > 0.0),
            clearance: class.get("clearance").and_then(mm),
            priority: class.get("priority").and_then(Value::as_i64),
            has_via: class.get("via_diameter").is_some() || class.get("via_drill").is_some(),
            nets: class
                .get("nets")
                .and_then(Value::as_array)
                .map(|nets| {
                    nets.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            name,
        })
    }
}

/// `pattern` with KiCad's wildcards (`*` any run, `?` any one character)
/// matches all of `name`.
fn wildcard(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut i, mut j) = (0, 0);
    // The last `*` seen, and where in `name` it was tried up to.
    let mut star: Option<(usize, usize)> = None;
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// The classes net `name` is put in, in the file's order: by its own
/// assignment, then by pattern, then (KiCad 6) by a class's net list.
fn classes_of<'a>(name: &str, net_settings: &'a Value, classes: &'a [KiClass]) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    match net_settings
        .get("netclass_assignments")
        .and_then(|a| a.get(name))
    {
        Some(Value::String(class)) => out.push(class),
        Some(Value::Array(list)) => out.extend(list.iter().filter_map(Value::as_str)),
        _ => {}
    }
    for pattern in patterns(net_settings) {
        if wildcard(pattern.1, name) {
            out.push(pattern.0);
        }
    }
    for class in classes {
        if class.nets.iter().any(|net| net == name) {
            out.push(&class.name);
        }
    }
    let mut kept: Vec<&str> = Vec::new();
    for class in out {
        if class != "Default" && !kept.contains(&class) {
            kept.push(class);
        }
    }
    kept
}

/// `netclass_patterns` as (class, pattern).
fn patterns(net_settings: &Value) -> Vec<(&str, &str)> {
    net_settings
        .get("netclass_patterns")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|p| Some((p.get("netclass")?.as_str()?, p.get("pattern")?.as_str()?)))
                .collect()
        })
        .unwrap_or_default()
}

/// A KiCad 5 board's rules, from its own file: `(setup …)` for the
/// minimums and each `(net_class …)` as the project file's JSON has it, so
/// they come in as [`BoardImport::add_rules`] brings in a project's.
pub(super) fn from_file(root: &SExpr, drawing: &mut Drawing, notes: &mut Vec<String>) {
    let classes = root.children("net_class");
    if classes.is_empty() {
        return;
    }
    let number = |item: &SExpr, key: &str| item.child(key).and_then(|c| c.number(1));
    let default_via = classes
        .iter()
        .find(|c| c.atom(1) == Some("Default"))
        .map(|c| (number(c, "via_dia"), number(c, "via_drill")));
    let mut list = Vec::new();
    for class in &classes {
        let Some(name) = class.atom(1) else {
            continue;
        };
        let mut json = serde_json::json!({ "name": name });
        for (from, to) in [("trace_width", "track_width"), ("clearance", "clearance")] {
            if let Some(v) = number(class, from) {
                json[to] = v.into();
            }
        }
        // Every KiCad 5 class has a via size; only one unlike Default's
        // is the class's own.
        let via = (number(class, "via_dia"), number(class, "via_drill"));
        if name != "Default" && Some(via) != default_via {
            json["via_diameter"] = via.0.into();
            json["via_drill"] = via.1.into();
        }
        if name != "Default" {
            let nets: Vec<&str> = class
                .children("add_net")
                .into_iter()
                .filter_map(|n| n.atom(1))
                .collect();
            json["nets"] = nets.into();
        }
        list.push(json);
    }
    let mut rules = serde_json::Map::new();
    if let Some(setup) = root.child("setup") {
        for (from, to) in [
            ("trace_min", "min_track_width"),
            ("via_min_size", "min_via_diameter"),
            ("via_min_drill", "min_through_hole_diameter"),
        ] {
            if let Some(v) = number(setup, from) {
                rules.insert(to.to_string(), v.into());
            }
        }
    }
    // KiCad 5 has no board-wide clearance: the least any class asks.
    if let Some(least) = classes
        .iter()
        .filter_map(|c| number(c, "clearance"))
        .min_by(f64::total_cmp)
    {
        rules.insert("min_clearance".to_string(), least.into());
    }
    let json = serde_json::json!({
        "board": { "design_settings": { "rules": rules } },
        "net_settings": { "classes": list },
    });
    apply(drawing, &json, "The board file", notes);
}

/// The board's rules from the project file `json`, onto `drawing`.
fn apply(drawing: &mut Drawing, json: &Value, source: &str, notes: &mut Vec<String>) {
    let Some(page) = drawing.board_page_index() else {
        return;
    };
    let rules = &json["board"]["design_settings"]["rules"];
    let net_settings = &json["net_settings"];
    let (mut limits, missing) = fab_limits(rules);
    if below_error(
        &json["board"]["design_settings"]["rule_severities"],
        "hole_clearance",
    ) {
        limits.plated_hole = None;
    }
    if !missing.is_empty() {
        notes.push(format!(
            "{source} has no {}; KiCad's default came in.",
            missing.join(", ")
        ));
    }
    let classes: Vec<KiClass> = net_settings["classes"]
        .as_array()
        .map(|list| list.iter().filter_map(KiClass::of).collect())
        .unwrap_or_default();
    let default = classes.iter().find(|c| c.name == "Default");

    {
        let board = drawing.pages[page].board.as_mut().expect("a board page");
        board.fab = Fab::Custom;
        board.fab_limits = limits;
        if let Some(width) = default.and_then(|d| d.track_width) {
            board.track_width = width;
        }
        if let Some(gap) = default.and_then(|d| d.clearance) {
            board.clearance = gap;
        }
    }
    let board_width = drawing.pages[page]
        .board
        .as_ref()
        .map_or(0.0, |board| board.track_width);
    // eCad guesses Power and Ground from a net's name and makes them wider;
    // KiCad puts them in Default like any other net, so they keep its width.
    for base in [BaseClass::Power, BaseClass::Ground] {
        let mut own = drawing.class_rules.get(&base).copied().unwrap_or_default();
        own.track_width = Some(board_width);
        drawing.set_class_rules(base, own);
    }

    // Each class but Default as a class of the drawing's own, on Signal.
    let own = |name: String, width: Option<f64>, gap: Option<f64>| NetClass {
        name,
        base: BaseClass::Signal,
        track_width: width,
        clearance: gap,
        style: None,
        narrow_ends: None,
    };
    for class in classes.iter().filter(|c| c.name != "Default") {
        if drawing.net_class(&class.name).is_none() {
            drawing
                .net_classes
                .push(own(class.name.clone(), class.track_width, class.clearance));
        }
    }

    // Each net its class. KiCad 8 and later make a net in several classes
    // take each rule from the one with the lowest priority that sets it
    // (a class of its own here, "A + B"); before that, the first one won.
    let by_priority = classes.iter().any(|c| c.priority.is_some());
    let class = |name: &str| classes.iter().find(|c| c.name == name);
    let netlist = Netlist::new(drawing);
    let names: Vec<String> = netlist
        .nets
        .iter()
        .filter(|net| net.is_named)
        .map(|net| net.name.clone())
        .collect();
    let mut several = 0;
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    let mut matched = vec![false; patterns(net_settings).len()];
    for name in &names {
        for (i, pattern) in patterns(net_settings).iter().enumerate() {
            matched[i] |= wildcard(pattern.1, name);
        }
        let mut found: Vec<&KiClass> = Vec::new();
        for wanted in classes_of(name, net_settings, &classes) {
            match class(wanted) {
                Some(c) => found.push(c),
                None => *unknown.entry(wanted.to_string()).or_default() += 1,
            }
        }
        let chosen = match found.len() {
            0 => continue,
            1 => found[0].name.clone(),
            _ if !by_priority => {
                several += 1;
                found[0].name.clone()
            }
            _ => {
                several += 1;
                found.sort_by_key(|c| c.priority.unwrap_or(i64::MAX));
                let combined = found
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" + ");
                if drawing.net_class(&combined).is_none() {
                    let width = found.iter().find_map(|c| c.track_width);
                    let gap = found.iter().find_map(|c| c.clearance);
                    drawing.net_classes.push(own(combined.clone(), width, gap));
                }
                combined
            }
        };
        let mut props = drawing.net_props(name);
        props.class = Some(chosen);
        drawing.set_net_props(name, props);
    }

    if several > 0 {
        notes.push(format!(
            "{several} nets are in more than one net class; {}.",
            if by_priority {
                "each takes every rule from the class that counts most for it"
            } else {
                "each took the first"
            }
        ));
    }
    for (name, nets) in unknown {
        notes.push(format!(
            "{nets} nets are put in net class {name}, which the project file doesn't have."
        ));
    }
    let unmatched = matched.iter().filter(|m| !**m).count();
    if unmatched > 0 {
        notes.push(format!(
            "{unmatched} net class patterns match no net (eCad reads * and ?, not regular expressions)."
        ));
    }
    let vias = classes.iter().filter(|c| c.has_via).count();
    if vias > 0 {
        notes.push(format!(
            "{vias} net classes set a via size, which eCad's classes don't hold yet; new vias are eCad's own size."
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards_match_the_whole_name() {
        assert!(wildcard("GND", "GND"));
        assert!(!wildcard("GND", "GNDA"));
        assert!(wildcard("VBUS*", "VBUS_IN"));
        assert!(wildcard("*USB-*", "/USB-D+"));
        assert!(wildcard("*xD", "TxD"));
        assert!(wildcard("PCIE_TX?P", "PCIE_TX0P"));
        assert!(!wildcard("*V*", "GND"));
        assert!(wildcard("Net-(D3-Pad2)", "Net-(D3-Pad2)"));
        assert!(!wildcard("PCIE_CLK(P|N)", "PCIE_CLKP"));
        assert!(wildcard("a*b*c", "aXXbYbZc"));
    }

    #[test]
    fn minimums_take_kicads_defaults_where_the_file_says_nothing() {
        let rules = serde_json::json!({
            "min_clearance": 0.127,
            "min_track_width": 0.19999999999999998,
            "min_via_annulus": 0.05,
            "min_hole_clearance": 0.25,
        });
        let (limits, missing) = fab_limits(&rules);
        assert_eq!((limits.gap, limits.track, limits.ring), (0.127, 0.2, 0.05));
        assert_eq!(
            (limits.pad_gap, limits.via_gap, limits.hole_track),
            (0.127, 0.127, 0.127)
        );
        assert_eq!((limits.drill, limits.via_diameter), (0.3, 0.5));
        assert_eq!(
            (limits.bare_hole, limits.plated_hole),
            (Some(0.25), Some(0.25))
        );
        assert!(missing.contains(&"min_through_hole_diameter"));
        assert!(!missing.contains(&"min_via_annular_width"));
    }

    #[test]
    fn a_plated_holes_gap_comes_in_only_where_kicad_calls_it_an_error() {
        let gap = |severity: &str| {
            let project = serde_json::json!({ "board": { "design_settings": {
                "rules": { "min_hole_clearance": 0.25 },
                "rule_severities": { "hole_clearance": severity },
            } } });
            let mut drawing = Drawing::new_drawing();
            drawing.pages.push(crate::model::Page {
                board: Some(crate::Board::default()),
                ..crate::model::Page::new("Board")
            });
            apply(&mut drawing, &project, "The project", &mut Vec::new());
            let limits = drawing.pages[1].board.as_ref().unwrap().fab_limits;
            (limits.plated_hole, limits.bare_hole)
        };
        assert_eq!(gap("error"), (Some(0.25), Some(0.25)));
        assert_eq!(gap("warning"), (None, Some(0.25)));
    }

    #[test]
    fn a_net_takes_its_classes_from_assignments_patterns_and_lists() {
        let settings = serde_json::json!({
            "netclass_assignments": { "+5V": ["Power"], "/SDA": "I2C" },
            "netclass_patterns": [
                { "netclass": "Power", "pattern": "+*V" },
                { "netclass": "Default", "pattern": "*" },
            ],
        });
        let classes = vec![KiClass {
            name: "Old".into(),
            track_width: None,
            clearance: None,
            priority: None,
            has_via: false,
            nets: vec!["/SDA".into()],
        }];
        assert_eq!(classes_of("+5V", &settings, &classes), vec!["Power"]);
        assert_eq!(classes_of("/SDA", &settings, &classes), vec!["I2C", "Old"]);
        assert!(classes_of("GND", &settings, &classes).is_empty());
    }
}
