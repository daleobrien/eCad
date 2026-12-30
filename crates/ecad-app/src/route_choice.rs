//! What the Route button does: what it routes, where it stops, what it
//! may change, whether it ends by laying tracks neater and whether vias may
//! be smaller. The user's choices, kept in `route-button.txt` in the
//! [state folder](crate::paths::state_dir) as a line of words ("open route
//! laid"), never in a drawing.

use crate::paths;
use ecad_core::disk;

/// The file in the state folder that keeps them.
const CHOSEN_FILE: &str = "route-button.txt";

/// What it routes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    /// The connections still open.
    Open,
    /// What's picked or selected.
    Selected,
    /// All of it, laid routes too.
    Board,
}

/// The stage it stops after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Until {
    Route,
    Improve,
    Combine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RouteChoice {
    pub what: What,
    pub until: Until,
    /// Whether routes the router laid may be taken up and laid again.
    pub laid: bool,
    /// Whether pins and gates may swap.
    pub pins: bool,
    /// Whether routes are laid again in bundles at the end.
    pub neater: bool,
    /// Whether vias may be smaller than usual where nothing else makes a
    /// connection, on boards not made at JLCPCB: they can cost more.
    pub small_vias: bool,
    /// The same on JLCPCB's, where they cost no more.
    pub jlcpcb_small_vias: bool,
}

impl Default for RouteChoice {
    fn default() -> Self {
        Self {
            what: What::Open,
            until: Until::Route,
            laid: true,
            pins: false,
            neater: false,
            small_vias: false,
            jlcpcb_small_vias: true,
        }
    }
}

impl RouteChoice {
    /// The choices made last time.
    pub(crate) fn chosen() -> Self {
        paths::state_dir()
            .and_then(|dir| disk::read_to_string(dir.join(CHOSEN_FILE)).ok())
            .map_or_else(Self::default, |text| Self::read(&text))
    }

    /// Remember them for next time. Not being able to is no matter: next
    /// time starts with the usual ones.
    pub(crate) fn remember(self) {
        // The tests' choices aren't the user's.
        if cfg!(test) {
            return;
        }
        if let Some(dir) = paths::state_dir() {
            if disk::create_dir_all(&dir).is_ok() {
                let _ = disk::write(dir.join(CHOSEN_FILE), self.text());
            }
        }
    }

    fn text(self) -> String {
        let what = match self.what {
            What::Open => "open",
            What::Selected => "selected",
            What::Board => "board",
        };
        let until = match self.until {
            Until::Route => "route",
            Until::Improve => "improve",
            Until::Combine => "combine",
        };
        let laid = if self.laid { "laid" } else { "not-laid" };
        let pins = if self.pins { "pins" } else { "not-pins" };
        let neater = if self.neater { "neater" } else { "not-neater" };
        let vias = if self.small_vias {
            "small-vias"
        } else {
            "usual-vias"
        };
        let jlcpcb = if self.jlcpcb_small_vias {
            "jlcpcb-small-vias"
        } else {
            "jlcpcb-usual-vias"
        };
        format!("{what} {until} {laid} {pins} {neater} {vias} {jlcpcb}\n")
    }

    /// What `text`'s first line says; a word missing or not known leaves
    /// the usual choice.
    fn read(text: &str) -> Self {
        let mut out = Self::default();
        let line = text.lines().next().unwrap_or_default();
        for word in line.split_whitespace() {
            match word {
                "open" => out.what = What::Open,
                "selected" => out.what = What::Selected,
                "board" => out.what = What::Board,
                "route" => out.until = Until::Route,
                "improve" => out.until = Until::Improve,
                "combine" => out.until = Until::Combine,
                "laid" => out.laid = true,
                "not-laid" => out.laid = false,
                "pins" => out.pins = true,
                "not-pins" => out.pins = false,
                "neater" => out.neater = true,
                "not-neater" => out.neater = false,
                "small-vias" => out.small_vias = true,
                "usual-vias" => out.small_vias = false,
                "jlcpcb-small-vias" => out.jlcpcb_small_vias = true,
                "jlcpcb-usual-vias" => out.jlcpcb_small_vias = false,
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        for what in [What::Open, What::Selected, What::Board] {
            for until in [Until::Route, Until::Improve, Until::Combine] {
                for (laid, pins, neater, small_vias) in
                    [(true, false, true, false), (false, true, false, true)]
                {
                    let choice = RouteChoice {
                        what,
                        until,
                        laid,
                        pins,
                        neater,
                        small_vias,
                        jlcpcb_small_vias: !small_vias,
                    };
                    assert_eq!(RouteChoice::read(&choice.text()), choice);
                }
            }
        }
    }

    #[test]
    fn anything_else_is_the_usual() {
        assert_eq!(RouteChoice::read(""), RouteChoice::default());
        assert_eq!(RouteChoice::read("nonsense\nboard"), RouteChoice::default());
        let pins = RouteChoice::read("pins");
        assert!(pins.pins && pins.laid && pins.what == What::Open);
        // A line from before there were Neater and smaller vias.
        let before = RouteChoice::read("board improve laid pins");
        assert!(before.what == What::Board && !before.neater && !before.small_vias);
        // And one from before JLCPCB's boards had a choice of their own.
        let before = RouteChoice::read("open route laid not-pins not-neater usual-vias");
        assert!(before.jlcpcb_small_vias && !before.small_vias);
    }
}
