//! The command palette's list (Cmd-K): every command with a name, a group, a
//! shortcut and the focus it suits, and how a typed query finds them. Pure,
//! so it is tested without a window; `sheet_view/command_palette.rs` runs
//! them. How it looks to a person: docs/using.md.

use crate::activity::{Activity, ALL};
use crate::focus::Focus;

/// Which focus a command suits.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Suits {
    Both,
    Schematic,
    Board,
}

impl Suits {
    /// Whether it suits `focus`.
    pub(crate) fn fits(self, focus: Focus) -> bool {
        match self {
            Suits::Both => true,
            Suits::Schematic => focus == Focus::Schematic,
            Suits::Board => focus == Focus::Board,
        }
    }
}

/// One command.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Command {
    /// Kept in the recent list, so it never changes once shipped.
    pub(crate) id: &'static str,
    /// Its name, as the menu item or button says it.
    pub(crate) name: &'static str,
    /// The menu or activity it belongs to.
    pub(crate) group: &'static str,
    /// Its key, as shown, if it has one.
    pub(crate) shortcut: Option<&'static str>,
    pub(crate) suits: Suits,
}

const fn cmd(
    id: &'static str,
    name: &'static str,
    group: &'static str,
    shortcut: Option<&'static str>,
    suits: Suits,
) -> Command {
    Command {
        id,
        name,
        group,
        shortcut,
        suits,
    }
}

use Suits::{Board, Both, Schematic};

/// Every command: the menu items, then each activity, then the activities'
/// buttons.
pub(crate) const COMMANDS: &[Command] = &[
    // File
    cmd("new-window", "New Window", "File", Some("⌘N"), Both),
    cmd("new-drawing", "New Drawing", "File", None, Both),
    cmd("open", "Open…", "File", Some("⌘O"), Both),
    cmd("examples", "Examples…", "File", None, Both),
    cmd("save", "Save", "File", Some("⌘S"), Both),
    cmd("save-as", "Save As…", "File", Some("⇧⌘S"), Both),
    cmd(
        "save-text",
        "Save as Text (for Version Control)",
        "File",
        None,
        Both,
    ),
    cmd("save-compressed", "Save Compressed", "File", None, Both),
    cmd("compare", "Compare With…", "File", None, Both),
    cmd("export-bom", "Export BOM (CSV)", "File", None, Both),
    cmd("export-netlist", "Export KiCad Netlist", "File", None, Both),
    cmd("export-svg", "Export SVG", "File", None, Both),
    cmd("export-pdf", "Export PDF", "File", None, Both),
    cmd(
        "export-manufacturing",
        "Export Manufacturing Files…",
        "File",
        None,
        Both,
    ),
    cmd("export-step", "Export Board (STEP)…", "File", None, Both),
    cmd(
        "export-kicad-board",
        "Export KiCad Board…",
        "File",
        None,
        Both,
    ),
    cmd("print", "Print…", "File", Some("⌘P"), Both),
    cmd("library-folder", "Library Folder…", "File", None, Both),
    cmd(
        "show-library-folder",
        "Show Library Folder",
        "File",
        None,
        Both,
    ),
    cmd("quit", "Quit eCad", "File", Some("⌘Q"), Both),
    // Edit
    cmd("undo", "Undo", "Edit", Some("⌘Z"), Both),
    cmd("redo", "Redo", "Edit", Some("⇧⌘Z"), Both),
    cmd("history", "History…", "Edit", None, Both),
    cmd("find", "Find…", "Edit", Some("⌘F"), Both),
    cmd("replace", "Find and Replace…", "Edit", Some("⇧⌘F"), Both),
    cmd("change-part", "Change Part…", "Edit", None, Schematic),
    // View
    cmd("zoom-in", "Zoom In", "View", Some("="), Both),
    cmd("zoom-out", "Zoom Out", "View", Some("-"), Both),
    cmd("zoom-fit", "Zoom to Fit", "View", Some("0"), Both),
    cmd("toggle-left", "Show or Hide Left Panel", "View", None, Both),
    cmd(
        "toggle-properties",
        "Show or Hide Properties",
        "View",
        None,
        Both,
    ),
    cmd(
        "toggle-mini-toolbar",
        "Show or Hide Mini-toolbar",
        "View",
        None,
        Both,
    ),
    cmd(
        "toggle-opaque-layers",
        "Copper Layers Opaque or See-through",
        "View",
        None,
        Board,
    ),
    cmd(
        "toggle-keep-colours",
        "Keep Layer Colours when Flipped",
        "View",
        None,
        Board,
    ),
    cmd(
        "switch-focus",
        "Switch Focus (Schematic or Board)",
        "View",
        None,
        Both,
    ),
    // Tools
    cmd("annotate", "Annotate Parts…", "Tools", None, Schematic),
    cmd("tidy", "Tidy Sheet…", "Tools", None, Schematic),
    cmd(
        "pin-table",
        "New Part from Pin Table",
        "Tools",
        None,
        Schematic,
    ),
    cmd("route-tracks", "Route Tracks", "Tools", None, Board),
    cmd("add-pour", "Add Copper Pour", "Tools", None, Board),
    cmd("keepout", "Draw Keep-out Area", "Tools", None, Board),
    cmd("cutout", "Draw Cut-out", "Tools", None, Board),
    cmd("trim-copper", "Trim Dead Copper", "Tools", None, Board),
    cmd("shorten-tracks", "Shorten Tracks", "Tools", None, Board),
    cmd(
        "delete-all-tracks",
        "Delete All Tracks and Vias…",
        "Tools",
        None,
        Board,
    ),
    cmd("upgrade", "Upgrade Files…", "Tools", None, Both),
    cmd(
        "import-footprint",
        "Import KiCad Footprint…",
        "Tools",
        None,
        Both,
    ),
    cmd(
        "import-symbols",
        "Import KiCad Symbols…",
        "Tools",
        None,
        Both,
    ),
    cmd(
        "import-schematic",
        "Import KiCad Schematic…",
        "Tools",
        None,
        Schematic,
    ),
    cmd("import-board", "Import KiCad Board…", "Tools", None, Both),
    cmd(
        "import-outline",
        "Import Board Outline (DXF)…",
        "Tools",
        None,
        Board,
    ),
    // Activities
    cmd("show-library", "Show Library", "Activity", None, Both),
    cmd(
        "show-layers",
        "Show Layers palette",
        "Activity",
        None,
        Board,
    ),
    cmd("show-route", "Show Route palette", "Activity", None, Board),
    cmd("show-check", "Show Check palette", "Activity", None, Both),
    cmd("show-pours", "Show Pours palette", "Activity", None, Board),
    cmd(
        "show-tidy",
        "Show Tidy palette",
        "Activity",
        None,
        Schematic,
    ),
    cmd(
        "show-variants",
        "Show Variants palette",
        "Activity",
        None,
        Both,
    ),
    cmd("show-cost", "Show Cost palette", "Activity", None, Board),
    cmd(
        "show-changes",
        "Show Changes palette",
        "Activity",
        None,
        Both,
    ),
    cmd(
        "show-calculators",
        "Show Calculators palette",
        "Activity",
        None,
        Both,
    ),
    cmd(
        "show-history",
        "Show History palette",
        "Activity",
        None,
        Both,
    ),
    // The activities' buttons
    cmd(
        "route-all",
        "Route, as chosen in the card",
        "Route",
        None,
        Board,
    ),
    cmd("improve", "Improve routing", "Route", None, Board),
    cmd(
        "route-stop-after",
        "Stop After Route, Improve or Combine",
        "Route",
        None,
        Board,
    ),
    cmd(
        "toggle-route-laid",
        "Route May Change Laid Routes On or Off",
        "Route",
        None,
        Board,
    ),
    cmd(
        "toggle-route-pins",
        "Route May Swap Pins On or Off",
        "Route",
        None,
        Board,
    ),
    cmd(
        "toggle-route-neater",
        "Route Neater On or Off",
        "Route",
        None,
        Board,
    ),
    cmd(
        "toggle-route-small-vias",
        "Route May Use Smaller Vias On or Off",
        "Route",
        None,
        Board,
    ),
    cmd("swap-all", "Swap all pins that help", "Route", None, Board),
    cmd("suggest", "Suggest routes", "Route", None, Board),
    cmd("fix-faulty", "Fix faulty routes", "Route", None, Board),
    cmd(
        "reroute-to-match",
        "Re-route to match options",
        "Route",
        None,
        Board,
    ),
    cmd("sketch", "Sketch a route", "Route", None, Board),
    cmd("paint", "Paint layer", "Route", None, Board),
    cmd(
        "toggle-lay-when-done",
        "Lay Routes When Done On or Off",
        "Route",
        None,
        Board,
    ),
    cmd(
        "toggle-push-aside",
        "Push Copper Aside On or Off",
        "Route",
        None,
        Board,
    ),
    cmd(
        "toggle-vias-in-pads",
        "Vias in Pads On or Off",
        "Route",
        None,
        Board,
    ),
    cmd("run-check", "Run Design Check", "Check", None, Both),
    cmd("draw-pour", "Draw pour outline", "Pours", None, Board),
];

/// The command with this id, if it's offered here.
pub(crate) fn find(id: &str) -> Option<&'static Command> {
    offered().find(|c| c.id == id)
}

/// The commands that can be done here: as with the menus, a browser's page
/// has one window and no folders.
fn offered() -> impl Iterator<Item = &'static Command> {
    let not_here: &[&str] = if cfg!(target_family = "wasm") {
        &[
            "new-window",
            "quit",
            "library-folder",
            "show-library-folder",
        ]
    } else {
        &["new-drawing"]
    };
    COMMANDS.iter().filter(|c| !not_here.contains(&c.id))
}

/// A shortcut as this computer's keys have it: "⇧⌘S", or "Ctrl+Shift+S"
/// where there's no ⌘.
pub(crate) fn keys_shown(shortcut: &str, mac: bool) -> String {
    if mac {
        return shortcut.to_string();
    }
    let held = [('⌘', "Ctrl+"), ('⌥', "Alt+"), ('⇧', "Shift+")];
    let mut shown: String = held
        .iter()
        .filter(|(sign, _)| shortcut.contains(*sign))
        .map(|(_, word)| *word)
        .collect();
    shown.push_str(shortcut.trim_start_matches(['⌘', '⌥', '⇧']));
    shown
}

/// The id of the command that shows `activity`.
pub(crate) fn show_id(activity: Activity) -> String {
    format!("show-{}", activity.id())
}

/// The activity a "show-…" command shows.
pub(crate) fn activity_of(id: &str) -> Option<Activity> {
    ALL.iter().copied().find(|&a| show_id(a) == id)
}

/// How well a name or group matched, best first.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    NamePrefix,
    NameWord,
    NameLetters,
    GroupLetters,
    BothLetters,
}

/// Whether the letters of `query` (spaces left out) appear in `text` in
/// order. Both are lower case.
fn subsequence(query: &str, text: &str) -> bool {
    let mut letters = text.chars();
    query
        .chars()
        .filter(|c| !c.is_whitespace())
        .all(|q| letters.any(|t| t == q))
}

/// Whether every word of `query` starts a word of `text`.
fn words_start(query: &str, text: &str) -> bool {
    query.split_whitespace().all(|word| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with(word))
    })
}

fn rank(query: &str, command: &Command) -> Option<Rank> {
    let name = command.name.to_lowercase();
    let group = command.group.to_lowercase();
    if name.starts_with(query) {
        Some(Rank::NamePrefix)
    } else if words_start(query, &name) {
        Some(Rank::NameWord)
    } else if subsequence(query, &name) {
        Some(Rank::NameLetters)
    } else if subsequence(query, &group) {
        Some(Rank::GroupLetters)
    } else if subsequence(query, &format!("{group} {name}")) {
        Some(Rank::BothLetters)
    } else {
        None
    }
}

/// The commands `query` finds, best first: a name's start, then a word's
/// start, then letters in order in the name, the group, or both. Ties go to
/// those that suit `focus`, then by name. An empty query lists the commands
/// in `recent` (ids, latest first), then the rest, those that suit `focus`
/// first.
pub(crate) fn matches(query: &str, focus: Focus, recent: &[&str]) -> Vec<&'static Command> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        let mut list: Vec<&'static Command> = Vec::new();
        for id in recent {
            if let Some(command) = find(id) {
                if !list.contains(&command) {
                    list.push(command);
                }
            }
        }
        let first = list.len();
        let mut rest: Vec<&'static Command> =
            offered().filter(|c| !list[..first].contains(c)).collect();
        // Stable: the registry's order holds within each half.
        rest.sort_by_key(|c| !c.suits.fits(focus));
        list.extend(rest);
        return list;
    }
    let mut found: Vec<(Rank, bool, &'static Command)> = offered()
        .filter_map(|c| rank(&query, c).map(|r| (r, !c.suits.fits(focus), c)))
        .collect();
    found.sort_by(|a, b| (a.0, a.1, a.2.name).cmp(&(b.0, b.1, b.2.name)));
    found.into_iter().map(|(_, _, c)| c).collect()
}

/// `id` put first in `recent`, without repeats, keeping at most `limit`.
pub(crate) fn remember(recent: &mut Vec<String>, id: &str, limit: usize) {
    recent.retain(|r| r != id);
    recent.insert(0, id.to_string());
    recent.truncate(limit);
}

/// The recent list as kept in the state folder: one id a line.
pub(crate) fn recent_to_text(recent: &[String]) -> String {
    recent.iter().map(|id| format!("{id}\n")).collect()
}

/// The recent list from its text, leaving out ids that aren't commands now.
pub(crate) fn recent_from_text(text: &str, limit: usize) -> Vec<String> {
    let mut recent = Vec::new();
    for line in text.lines().map(str::trim) {
        if find(line).is_some() && !recent.iter().any(|r| r == line) {
            recent.push(line.to_string());
        }
    }
    recent.truncate(limit);
    recent
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&Command]) -> Vec<&'static str> {
        list.iter().map(|c| c.name).collect()
    }

    #[test]
    fn ids_are_unique_and_every_command_is_named() {
        for (i, c) in COMMANDS.iter().enumerate() {
            assert!(!c.name.is_empty() && !c.group.is_empty(), "{}", c.id);
            assert!(!c.id.is_empty() && !c.id.contains(char::is_whitespace));
            assert!(COMMANDS[..i].iter().all(|o| o.id != c.id), "{}", c.id);
        }
    }

    #[test]
    fn every_activity_has_its_show_command() {
        for a in ALL {
            let c = find(&show_id(*a)).expect("a show command");
            assert_eq!(c.group, "Activity");
            assert!(c.name.contains(a.name()));
            assert_eq!(c.suits.fits(Focus::Board), a.suits(Focus::Board));
            assert_eq!(c.suits.fits(Focus::Schematic), a.suits(Focus::Schematic));
            assert_eq!(activity_of(c.id), Some(*a));
        }
        assert_eq!(activity_of("save"), None);
    }

    #[test]
    fn a_names_start_beats_a_words_start_beats_letters() {
        let found = matches("sa", Focus::Schematic, &[]);
        assert_eq!(found[0].name, "Save");
        let found = matches("tex", Focus::Schematic, &[]);
        assert_eq!(found[0].name, "Save as Text (for Version Control)");
        let found = matches("sve", Focus::Schematic, &[]);
        assert_eq!(found[0].name, "Save");
        let ranks: Vec<_> = matches("route", Focus::Board, &[])
            .iter()
            .map(|c| rank("route", c).unwrap())
            .collect();
        assert!(ranks.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn case_is_ignored_and_the_group_counts() {
        assert_eq!(matches("UNDO", Focus::Board, &[])[0].name, "Undo");
        let found = names(&matches("export", Focus::Board, &[]));
        assert!(found.contains(&"Export PDF"));
        // Letters of the group and name together.
        assert!(matches("check run", Focus::Board, &[])
            .iter()
            .any(|c| c.id == "run-check"));
        // The group alone.
        assert!(matches("tools", Focus::Board, &[])
            .iter()
            .any(|c| c.id == "annotate"));
    }

    #[test]
    fn what_suits_the_focus_comes_first_among_equals() {
        let at = |list: &[&Command], id| list.iter().position(|c| c.id == id).unwrap();
        // Both start with "a": the one that suits goes first, not the name.
        let board = matches("a", Focus::Board, &[]);
        let schematic = matches("a", Focus::Schematic, &[]);
        assert!(at(&board, "add-pour") < at(&board, "annotate"));
        assert!(at(&schematic, "annotate") < at(&schematic, "add-pour"));
        let empty = matches("", Focus::Schematic, &[]);
        let first_board = empty.iter().position(|c| c.suits == Suits::Board).unwrap();
        assert!(empty[..first_board].iter().all(|c| c.suits != Suits::Board));
        assert!(empty[first_board..]
            .iter()
            .all(|c| c.suits != Suits::Schematic));
    }

    #[test]
    fn an_empty_query_lists_recent_ones_first() {
        let list = matches(
            "  ",
            Focus::Schematic,
            &["undo", "nonsense", "save", "undo"],
        );
        assert_eq!(list[0].id, "undo");
        assert_eq!(list[1].id, "save");
        assert_eq!(list.len(), offered().count());
        assert_eq!(list.iter().filter(|c| c.id == "undo").count(), 1);
    }

    #[test]
    fn no_match_is_empty() {
        assert!(matches("qqzz", Focus::Board, &[]).is_empty());
    }

    #[test]
    fn recent_ones_are_kept_short_and_without_repeats() {
        let mut recent = Vec::new();
        for id in ["save", "undo", "redo", "save"] {
            remember(&mut recent, id, 3);
        }
        assert_eq!(recent, ["save", "redo", "undo"]);
        remember(&mut recent, "find", 3);
        assert_eq!(recent, ["find", "save", "redo"]);
    }

    #[test]
    fn the_recent_text_round_trips_and_drops_unknown_ids() {
        let recent = vec!["save".to_string(), "undo".to_string()];
        assert_eq!(recent_from_text(&recent_to_text(&recent), 8), recent);
        assert_eq!(
            recent_from_text("save\ngone\nsave\nundo\nredo\n", 2),
            ["save", "undo"]
        );
    }

    #[test]
    fn shortcuts_are_named_by_the_computers_keys() {
        assert_eq!(keys_shown("⇧⌘S", true), "⇧⌘S");
        assert_eq!(keys_shown("⇧⌘S", false), "Ctrl+Shift+S");
        assert_eq!(keys_shown("0", false), "0");
    }
}
