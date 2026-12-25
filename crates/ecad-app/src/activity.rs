//! Activities: the named panels for "what am I doing" (routing, pours,
//! checking, tidying ...), as against Properties' "what is this". Each has
//! an id kept in saved layouts, a name, a two-letter label for the
//! activity bar, and the focus it suits. Pure, so it is tested without a
//! window. How it looks to a person: docs/using.md, Panels and activities.

use crate::focus::Focus;
use ecad_core::InspectorTab;

/// One activity.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Activity {
    Library,
    Layers,
    Route,
    Check,
    Pours,
    Tidy,
    Variants,
    Cost,
    Changes,
    Calculators,
    History,
}

/// Every activity, in the activity bar's order.
pub(crate) const ALL: &[Activity] = &[
    Activity::Library,
    Activity::Layers,
    Activity::Route,
    Activity::Check,
    Activity::Pours,
    Activity::Tidy,
    Activity::Variants,
    Activity::Cost,
    Activity::Changes,
    Activity::Calculators,
    Activity::History,
];

impl Activity {
    /// The id kept in saved layouts.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Activity::Library => "library",
            Activity::Layers => "layers",
            Activity::Route => "route",
            Activity::Check => "check",
            Activity::Pours => "pours",
            Activity::Tidy => "tidy",
            Activity::Variants => "variants",
            Activity::Cost => "cost",
            Activity::Changes => "changes",
            Activity::Calculators => "calculators",
            Activity::History => "history",
        }
    }

    /// The name in its title row.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Activity::Library => "Library",
            Activity::Layers => "Layers",
            Activity::Route => "Route",
            Activity::Check => "Check",
            Activity::Pours => "Pours",
            Activity::Tidy => "Tidy",
            Activity::Variants => "Variants",
            Activity::Cost => "Cost",
            Activity::Changes => "Changes",
            Activity::Calculators => "Calculators",
            Activity::History => "History",
        }
    }

    /// Its label in the activity bar.
    pub(crate) fn short(self) -> &'static str {
        match self {
            Activity::Library => "Li",
            Activity::Layers => "La",
            Activity::Route => "Ro",
            Activity::Check => "Ck",
            Activity::Pours => "Po",
            Activity::Tidy => "Ti",
            Activity::Variants => "Va",
            Activity::Cost => "Co",
            Activity::Changes => "Ch",
            Activity::Calculators => "Ca",
            Activity::History => "Hi",
        }
    }

    /// The activity a drawing's saved view opens on: the one with the id
    /// saved, else the one for the panel tab.
    pub(crate) fn opened(id: Option<&str>, tab: InspectorTab) -> Activity {
        ALL.iter()
            .copied()
            .find(|a| Some(a.id()) == id)
            .unwrap_or_else(|| Self::from_saved(tab))
    }

    /// The activity a drawing's saved panel tab opens on, in a file with
    /// no activity saved. Details and the
    /// title block (and anything unknown) open on the Library.
    pub(crate) fn from_saved(tab: InspectorTab) -> Activity {
        match tab {
            InspectorTab::Check => Activity::Check,
            InspectorTab::Board | InspectorTab::Layers => Activity::Layers,
            InspectorTab::Details | InspectorTab::Title => Activity::Library,
        }
    }

    /// The panel tab to save for this activity, beside its id, for an app
    /// that knows only the old tab names: the nearest.
    pub(crate) fn saved_tab(self) -> InspectorTab {
        match self {
            Activity::Check => InspectorTab::Check,
            Activity::Layers | Activity::Route | Activity::Pours | Activity::Cost => {
                InspectorTab::Board
            }
            _ => InspectorTab::Details,
        }
    }

    /// Whether it suits `focus`; choosing one that doesn't switches sides.
    pub(crate) fn suits(self, focus: Focus) -> bool {
        match self {
            Activity::Layers | Activity::Route | Activity::Pours | Activity::Cost => {
                focus == Focus::Board
            }
            Activity::Tidy => focus == Focus::Schematic,
            Activity::Library
            | Activity::Check
            | Activity::Variants
            | Activity::Changes
            | Activity::Calculators
            | Activity::History => true,
        }
    }
}

/// What clicking an activity's button in the bar does.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum BarClick {
    /// The chosen one again: hide or show the left panel.
    TogglePanel,
    /// Show it, keeping the focus.
    Open,
    /// Show it, handing the focus to this side first.
    OpenOn(Focus),
}

/// The side to hand the focus to before opening `a`, if it doesn't suit
/// `focus`. Without a board its activities just open, to say there is no
/// PCB, so there's no switch.
pub(crate) fn switch_for(a: Activity, focus: Focus, has_board: bool) -> Option<Focus> {
    if a.suits(focus) || (a.suits(Focus::Board) && !has_board) {
        None
    } else if a.suits(Focus::Board) {
        Some(Focus::Board)
    } else {
        Some(Focus::Schematic)
    }
}

/// What a click on `a` in the bar does, given the activity chosen, the
/// focus and whether the drawing has a board.
pub(crate) fn bar_click(a: Activity, chosen: Activity, focus: Focus, has_board: bool) -> BarClick {
    if a == chosen {
        return BarClick::TogglePanel;
    }
    match switch_for(a, focus, has_board) {
        None => BarClick::Open,
        Some(side) => BarClick::OpenOn(side),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_and_shorts_are_unique() {
        let ids: HashSet<_> = ALL.iter().map(|a| a.id()).collect();
        let shorts: HashSet<_> = ALL.iter().map(|a| a.short()).collect();
        assert_eq!(ids.len(), ALL.len());
        assert_eq!(shorts.len(), ALL.len());
    }

    #[test]
    fn every_activity_is_listed_once() {
        // A new variant must be added here and to ALL.
        let every = |a: Activity| match a {
            Activity::Library
            | Activity::Layers
            | Activity::Route
            | Activity::Check
            | Activity::Pours
            | Activity::Tidy
            | Activity::Variants
            | Activity::Cost
            | Activity::Changes
            | Activity::Calculators
            | Activity::History => (),
        };
        ALL.iter().for_each(|a| every(*a));
        let listed: HashSet<_> = ALL.iter().collect();
        assert_eq!(listed.len(), 11);
        assert_eq!(ALL.len(), 11);
    }

    #[test]
    fn suits_follows_the_table() {
        use Activity::*;
        let board_only = [Layers, Route, Pours, Cost];
        let schematic_only = [Tidy];
        for a in ALL.iter().copied() {
            let on_board = a.suits(Focus::Board);
            let on_schematic = a.suits(Focus::Schematic);
            if board_only.contains(&a) {
                assert!(on_board && !on_schematic, "{a:?}");
            } else if schematic_only.contains(&a) {
                assert!(!on_board && on_schematic, "{a:?}");
            } else {
                assert!(on_board && on_schematic, "{a:?}");
            }
        }
    }

    #[test]
    fn names_match_ids() {
        for a in ALL {
            assert_eq!(a.name().to_lowercase(), a.id());
        }
    }

    #[test]
    fn saved_tabs_map_to_activities_and_back() {
        assert_eq!(
            Activity::from_saved(InspectorTab::Details),
            Activity::Library
        );
        assert_eq!(Activity::from_saved(InspectorTab::Title), Activity::Library);
        assert_eq!(Activity::from_saved(InspectorTab::Check), Activity::Check);
        assert_eq!(Activity::from_saved(InspectorTab::Board), Activity::Layers);
        assert_eq!(Activity::from_saved(InspectorTab::Layers), Activity::Layers);
        assert_eq!(Activity::Check.saved_tab(), InspectorTab::Check);
        assert_eq!(Activity::Route.saved_tab(), InspectorTab::Board);
        assert_eq!(Activity::Tidy.saved_tab(), InspectorTab::Details);
        for a in ALL {
            // Whatever is saved opens on something that suits the same tab.
            assert_eq!(
                Activity::from_saved(a.saved_tab()).saved_tab(),
                a.saved_tab()
            );
        }
    }

    #[test]
    fn a_saved_activity_opens_again() {
        for a in ALL {
            assert_eq!(Activity::opened(Some(a.id()), a.saved_tab()), *a);
        }
        // None saved, or one from a newer eCad: the tab says.
        for id in [None, Some("unknown")] {
            let opened = Activity::opened(id, InspectorTab::Board);
            assert_eq!(opened, Activity::Layers);
        }
    }

    #[test]
    fn bar_clicks_follow_focus_and_board() {
        use BarClick::*;
        let click = |a, chosen, focus, board| bar_click(a, chosen, focus, board);
        assert_eq!(
            click(Activity::Library, Activity::Library, Focus::Board, true),
            TogglePanel
        );
        assert_eq!(
            click(Activity::Check, Activity::Library, Focus::Board, true),
            Open
        );
        assert_eq!(
            click(Activity::Route, Activity::Library, Focus::Schematic, true),
            OpenOn(Focus::Board)
        );
        assert_eq!(
            click(Activity::Tidy, Activity::Route, Focus::Board, true),
            OpenOn(Focus::Schematic)
        );
        // No board: its activities open to say so, without a switch.
        assert_eq!(
            click(Activity::Route, Activity::Library, Focus::Schematic, false),
            Open
        );
    }
}
