//! Activities: the named panels for "what am I doing" (routing, pours,
//! checking, tidying ...), as against Properties' "what is this". Each has
//! an id kept in saved layouts, a name, a two-letter label for the
//! activity bar, and the focus it suits. Pure, so it is tested without a
//! window. See docs/ui_plan.md.

use crate::focus::Focus;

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
#[allow(dead_code)] // the activity bar (U3) lists them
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

#[allow(dead_code)] // the activity bar and saved layouts (U3, U5) use these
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

    /// Whether it's live for `focus`; the rest are greyed out.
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
}
