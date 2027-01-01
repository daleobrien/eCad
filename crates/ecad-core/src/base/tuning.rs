//! The prices and limits routing chooses, in one struct (`Tuning`), so the
//! routing eval can try other values (E3 of `docs/evals.md`).
//! Code reads them through [`current`]; only `ecad-eval` sets them, once,
//! at start, from a settings file. The app never does, so it routes with
//! `Tuning::default()`, the values these were as constants.
//!
//! **What stayed a constant, and why.** Of the `const`s in `engine/`,
//! `suggest/`, `topo/`, `route/`, `laid/`, `shove/` and `band/`:
//!
//! - Facts and words: the maze's eight `STEPS` and its state codes (`VIA`,
//!   `START`), `NO_WAY`; the bus's `END_STEPS`; the band's `Style::ALL`;
//!   the tests' `TOP`, `BOTTOM` and `HALF`.
//! - Tolerances, distances small enough to mean "the same point" or "just
//!   clear" (`ON`, `MEET`, `NEAR`, `CLEAR`, `ROOM`, `KEEPOUT_ROOM`,
//!   `ON_ROOM`, `LEAST_STEP`): changing one fixes
//!   or breaks geometry, it doesn't price a choice.
//! - Memo and table sizes (`SPACE_CORNERS_KEPT`, `MARK_KEYS`, `CORNERS_KEPT`), and
//!   how many tries Improve makes at once (`AHEAD`): they change speed, not
//!   the copper. So does `TILE`, free space's and pours', but for a corner a
//!   step of the grid away.
//! - Shares of the progress bar (`BUS_SHARE`, `MCTS_SHARE`, `MEND_SHARE`,
//!   `PATHFINDER_SHARE`, `RE_LAY_SHARE`) and limits of
//!   ways the eval's routers don't run alone: the bus (`BUS_SPARE`,
//!   `MIDDLE_LEAST`, `SIDE_CLEAR`, `BUS_LEAST`, `BUS_TRUNK_LEAST`), Sketch
//!   (`SLACK`, `SPREAD`), Paint's guide (`PULL`, `MOST`, `OFF_PAINT`),
//!   pairs (`SLACK`, `SPARE`), nudges (`ON_CORNER`), shove (`SHOVE_MOVES`,
//!   `SHOVE_DEPTH`, `SHOVE_MOST`), Thread's `THREAD_SLACK`,
//!   the rubber band (`REACH`), `why`'s `LOOK`, Tree search's `MCTS_KNOT`,
//!   reroute's `MOST`.
//! - Not yet, though routing chooses them: the pour joins of
//!   `suggest::pour_link` (`REACH`, `RING`, `ANGLES`, `TRIES`, `IN_PAD`),
//!   the topological map's `OUTER` and a route's default via size (`VIA`
//!   in `suggest` and `laid::board`). They move here when a knob is wanted.
//!
//! A settings file is JSON naming only what it changes, by group and
//! field (`{"negotiate": {"present_first": 0.8}}`); a name it doesn't
//! know is an error. Never saved in a drawing.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Every price and limit routing chooses, by where it is used.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tuning {
    pub maze: Maze,
    pub negotiate: Negotiate,
    pub topo: Topo,
    pub rip_up: RipUp,
    pub cost: Cost,
    pub best: Best,
    pub push: Push,
    pub improve: Improve,
    pub demand: Demand,
    pub breed: Breed,
    pub narrow: Narrow,
    pub small_via: SmallVia,
    pub neat: Neat,
    pub bundle: Bundle,
    pub memory: Memory,
}

/// The grid engine (`engine::maze`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Maze {
    /// The finest pitch, millimetres.
    pub pitch: f64,
    /// About the most cells per layer; a larger area gets a coarser pitch.
    pub cells: usize,
    /// The margin round the two ends for the first try, millimetres.
    pub margin: f64,
    /// The most states looked at in one try, all layers.
    pub search_limit: usize,
    /// Millimetres added at each change of direction, any angle.
    pub bend_cost: f64,
    /// What a straight step against the layer's preferred direction costs,
    /// per millimetre; a diagonal step costs half as much more.
    pub against: f64,
    /// Near its two ends, how much too close to other copper a cell may be
    /// when there's no way otherwise, as a share of the pitch: the grid can
    /// miss a pad's only way out by half of one. 0 for never.
    pub ease: f64,
    /// How near an end that is, millimetres.
    pub ease_reach: f64,
}

impl Default for Maze {
    fn default() -> Self {
        Self {
            pitch: 0.1,
            cells: 1_000_000,
            margin: 5.0,
            search_limit: 2_000_000,
            bend_cost: 0.2,
            against: 1.2,
            ease: 0.55,
            ease_reach: 2.0,
        }
    }
}

/// PathFinder's negotiated congestion (`engine::negotiate`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Negotiate {
    /// The most rounds.
    pub rounds: usize,
    /// Rounds in a row without fewer fights, once the present factor is
    /// `stall_from`, before it stops.
    pub stall: usize,
    /// The present factor from which `stall` counts: below it, ways that
    /// share room for many rounds can still part as the price rises.
    pub stall_from: f64,
    /// Every this many rounds, a way still fighting has its window's
    /// margin doubled.
    pub widen: usize,
    /// The present factor in round 2 (round 1 is 0).
    pub present_first: f64,
    /// The present factor's growth each round after.
    pub present_growth: f64,
    /// The present factor's cap, so costs stay well inside `f32`.
    pub present_most: f64,
    /// Added to a cell's history each round it's over-used.
    pub history_step: f64,
}

impl Default for Negotiate {
    fn default() -> Self {
        Self {
            rounds: 30,
            stall: 5,
            stall_from: 25.0,
            widen: 2,
            present_first: 0.5,
            present_growth: 1.5,
            present_most: 100.0,
            history_step: 0.5,
        }
    }
}

/// The topological engine (`topo`), and a via's price wherever a route
/// is costed in millimetres of track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Topo {
    /// What a via costs, as millimetres of track: enough that a route only
    /// changes layer when it saves going a long way round.
    pub via_cost: f64,
    /// The least gap between a new via and a pad of its own net that it
    /// isn't in, millimetres: just touching the pad, it would count as joined
    /// with no track. 0 for a via anywhere on or beside a pad.
    pub pad_gap: f64,
    /// The same for a connection with no other way, which still needs a
    /// track to join them. At `pad_gap` or more, there's no such last resort.
    pub pad_gap_least: f64,
    /// The most triangles a search looks at before giving up.
    pub search_limit: usize,
    /// How far apart a step's cost is sampled when a search is steered,
    /// millimetres.
    pub steer_sample: f64,
}

impl Default for Topo {
    fn default() -> Self {
        Self {
            via_cost: 3.0,
            pad_gap: 0.2,
            pad_gap_least: 0.05,
            search_limit: 200_000,
            steer_sample: 0.5,
        }
    }
}

/// Rip-up and retry (`suggest::rip_up`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RipUp {
    /// How far from where a connection got stuck a route is taken to be in
    /// its way, millimetres (the same reach `diagnose` looks in).
    pub reach: f64,
    /// The most routes taken up for one try.
    pub at_once: usize,
    /// How many times one connection is retried.
    pub retries: usize,
    /// The most routes taken up in one run, all tries together.
    pub most: usize,
    /// In one try, how many times a route taken up that can't be laid
    /// again may take up others in its way in turn; 0 for never.
    pub chain: usize,
    /// Going over the best ways last, the shares of its gap a connection
    /// still open may leave other tracks and vias while looking for what's
    /// in its way, tried in turn: the routes it comes too near by the way it
    /// finds are taken up, and it's laid that way by the real rules. 0 is
    /// right through them. None for not looking.
    pub squeeze: Vec<f64>,
}

impl Default for RipUp {
    fn default() -> Self {
        Self {
            reach: 3.0,
            at_once: 3,
            retries: 2,
            most: 50,
            chain: 12,
            squeeze: vec![0.8, 0.6, 0.0],
        }
    }
}

/// How Candidates scores a way (`engine::cost`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cost {
    /// A via costs as much as this much track, millimetres.
    pub via_mm: f64,
    /// A bend (any turn) costs as much as this much track, millimetres.
    pub bend_mm: f64,
    /// A sharp bend (turning more than 90°) costs this much more.
    pub sharp_mm: f64,
    /// Weight of the worst connection's detour (its length over its
    /// straight distance) beyond straight.
    pub detour: f64,
    /// Weight of the room to spare, millimetres, up to `margin_cap`.
    pub margin: f64,
    /// Room to spare beyond this earns nothing more, millimetres.
    pub margin_cap: f64,
    /// A track or via of another net pushed aside costs as much as this
    /// much track, millimetres (R16b): of two ways that route as many, the
    /// one that moves less wins.
    pub push_mm: f64,
    /// A pad that shares another's way into their pour costs as much as this
    /// many vias (`suggest::shared_pour`), at `via_mm` on a board scored and
    /// `topo.via_cost` where a connection is routed. Under 1, or a via would
    /// be better than none; 0 for no charge.
    pub shared_pour: f64,
}

impl Default for Cost {
    fn default() -> Self {
        Self {
            via_mm: 1.5,
            bend_mm: 0.2,
            sharp_mm: 5.0,
            detour: 0.2,
            margin: 0.02,
            margin_cap: 0.5,
            push_mm: 2.0,
            shared_pour: 0.9,
        }
    }
}

/// Best of all's limits (`suggest::candidates`) and Tree search
/// (`suggest::mcts`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Best {
    /// The most connections PathFinder waits for the other ways on in Best
    /// of all; with more it runs second, after the first way.
    pub pathfinder_last: usize,
    /// The most connections Tree search is run on in Best of all.
    pub mcts_most: usize,
    /// The most routings Tree search makes in Best of all, however many
    /// connections there are.
    pub mcts_most_routings: usize,
    /// How much the tree tries less-visited steps (UCT's constant; about
    /// 1/√2, Kocsis and Szepesvári's for rewards from 0 to 1).
    pub mcts_c: f64,
    /// Of the connections laid again, the most the best way left unrouted.
    pub mcts_stuck: usize,
    /// How near where one got stuck a route is in its way, millimetres
    /// (rip-up's reach by default, but its own knob).
    pub mcts_reach: f64,
    /// The most times what a way leaves open is routed again in Best of all
    /// (`suggest::mend`); 0 for never.
    pub mend_rounds: usize,
    /// The most times one of the best ways' own routes are taken up, at
    /// the end of Best of all, to make room for what it leaves open; 0 for
    /// never.
    pub take_up_rounds: usize,
    /// How many ways, the best first, have that done: one that leaves a few
    /// more open can have more room to make.
    pub take_up_ways: usize,
}

impl Default for Best {
    fn default() -> Self {
        Self {
            pathfinder_last: 200,
            mcts_most: 200,
            mcts_most_routings: 64,
            mcts_c: 0.7,
            mcts_stuck: 3,
            mcts_reach: 3.0,
            mend_rounds: 3,
            take_up_rounds: 3,
            take_up_ways: 3,
        }
    }
}

/// Routing through another route's room, to push it (`suggest::push`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Push {
    /// A grid step (or via) in another route's room costs this many free
    /// ones.
    pub toll: f64,
}

impl Default for Push {
    fn default() -> Self {
        Self { toll: 4.0 }
    }
}

/// Swapping and rerouting to better the board (`suggest::improve`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Improve {
    /// The most swaps tried from each list of suggestions, a round.
    pub swaps: usize,
    /// Of those, how many of the best are also tried two at a time.
    pub paired: usize,
    /// The most poor routes given the right of way, a round.
    pub worst: usize,
    /// How far over straight a route is poor, millimetres, its vias
    /// charged at `cost.via_mm`.
    pub over: f64,
    /// How near a poor route's straight line another is across it,
    /// millimetres.
    pub near: f64,
    /// The most routes across it taken up with it.
    pub across: usize,
    /// The most connections open before a move tried again after it.
    pub others: usize,
    /// How much worse than the best a board may score and still be stepped
    /// to when no move helps (0.03: 3%).
    pub worse: f64,
    /// The most such steps in a row with no new best.
    pub sidesteps: usize,
    /// The most open connections room is cleared for, a round.
    pub clearings: usize,
    /// How near one's straight line a route is taken up, millimetres.
    pub window: f64,
    /// The most routes taken up for one.
    pub cleared: usize,
    /// The most tracks between pads that share a way into their pour taken
    /// up, a round, for each to have its own.
    pub own_ways: usize,
}

impl Default for Improve {
    fn default() -> Self {
        Self {
            swaps: 12,
            paired: 4,
            worst: 8,
            over: 3.0,
            near: 0.5,
            across: 4,
            others: 4,
            worse: 0.03,
            sidesteps: 4,
            clearings: 8,
            window: 3.0,
            cleared: 8,
            own_ways: 8,
        }
    }
}

/// Narrow ends at tight pads (`engine::neck`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Narrow {
    /// How far from its pad a track may be narrow, along it, millimetres;
    /// 0 for never.
    pub reach: f64,
}

impl Default for Narrow {
    fn default() -> Self {
        Self { reach: 3.0 }
    }
}

/// Vias smaller than usual where nothing else makes a connection
/// (`engine::small_via`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SmallVia {
    /// Whether a connection with no way may have the board's smallest via.
    pub on: bool,
}

/// Where copper will be wanted, as Maze prices it (`engine::demand`). Only
/// the routing eval gives Maze such a map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Demand {
    /// How much more a step onto a cell wholly wanted costs (1: twice).
    pub strength: f64,
    /// The map's cells, millimetres; a very large board's are coarser.
    pub cell: f64,
}

impl Default for Demand {
    fn default() -> Self {
        Self {
            strength: 1.0,
            cell: 0.5,
        }
    }
}

/// Crossing two routed boards (`suggest::improve::breed`), and a
/// population of them (`suggest::improve::population`), as Improve does
/// set to Thorough.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Breed {
    /// A net with more pads than this isn't crossed.
    pub pads: usize,
    /// How near the net crossed another's copper is for it to come too,
    /// millimetres.
    pub reach: f64,
    /// The most nets that come with it.
    pub nets: usize,
    /// How many boards are kept (`suggest::improve::population`).
    pub boards: usize,
    /// The share of children that are two boards crossed.
    pub share: f64,
    /// How often a board is changed by a swap, when it has any to try.
    pub swaps: f64,
    /// The most connections Route can leave open for the board not to be
    /// improved before it's bred.
    pub open: usize,
    /// How many children are drawn before the first of them is judged: the
    /// most threads it can use.
    pub ahead: usize,
    /// The same for a board not improved first, with at most `open` open:
    /// more than there are threads, so that one slow child judged next
    /// doesn't leave the rest with nothing to make. With many open it gets
    /// fewer in.
    pub ahead_few: usize,
    /// Children in a row that took no board's place before it ends.
    pub patience: usize,
    /// Which run of chance.
    pub seed: u64,
}

impl Default for Breed {
    fn default() -> Self {
        Self {
            pads: 100_000,
            reach: 1.0,
            nets: 0,
            boards: 8,
            share: 0.5,
            swaps: 0.25,
            ahead: 12,
            ahead_few: 24,
            open: 5,
            patience: 400,
            seed: 1,
        }
    }
}

/// How neat tracks look (`crate::neat`): how far it looks, and what each
/// term weighs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Neat {
    /// The widest gap to a neighbour, millimetres.
    pub gap_reach: f64,
    /// How far from in line a neighbour's corner still turns with a track's,
    /// millimetres.
    pub turn_reach: f64,
    /// A piece between two bends shorter than this is a jog, millimetres.
    pub short: f64,
    /// A bend nearer a pad than this is right by it, millimetres.
    pub pad_room: f64,
    /// Room to another net past this isn't missed when a track is laid more
    /// neatly, millimetres.
    pub room: f64,
    /// The most times a board's tracks are gone over to lay them more neatly;
    /// 0 for never.
    pub rounds: usize,
    /// The length a bend counts as when it's there for a track to leave its pad
    /// square, millimetres.
    pub exit_bend_mm: f64,
    pub together: f64,
    pub in_line: f64,
    pub even: f64,
    pub calm: f64,
    pub exits: f64,
    pub alone: f64,
    pub stacked: f64,
}

impl Default for Neat {
    fn default() -> Self {
        Self {
            gap_reach: 1.5,
            turn_reach: 3.0,
            short: 1.0,
            pad_room: 0.5,
            room: 0.5,
            rounds: 4,
            exit_bend_mm: 4.0,
            together: 1.0,
            in_line: 1.0,
            even: 1.0,
            calm: 1.0,
            exits: 1.0,
            alone: 1.0,
            stacked: 1.0,
        }
    }
}

/// Finished routes laid again in bundles, for Neater
/// (`suggest::improve::neaten::bundle`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bundle {
    /// How much longer the board's tracks may get for it, as a share.
    pub longer: f64,
    /// The length a bend counts as, millimetres: dearer than `cost.bend_mm`,
    /// as bends make a board look busy.
    pub bend_mm: f64,
}

impl Default for Bundle {
    fn default() -> Self {
        Self {
            longer: 0.01,
            bend_mm: 4.0,
        }
    }
}

/// Searches that found no way, remembered (`engine::memory`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Memory {
    /// The most kept, the oldest let go first; 0 to remember none. It
    /// changes how long a run takes, not the copper.
    pub kept: usize,
    /// In the routing eval, whether a try that only met remembered searches
    /// counts for no step. With more than one thread a run may then not
    /// repeat.
    pub free: bool,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            kept: 1000,
            free: false,
        }
    }
}

static TUNING: OnceLock<Tuning> = OnceLock::new();

/// The tuning routing uses: what [`set`] was given, else the default.
pub fn current() -> &'static Tuning {
    TUNING.get_or_init(Tuning::default)
}

/// Routing's tuning for the rest of this process. Only once, and before
/// anything reads it: `Err` otherwise, the tuning already in use kept.
pub fn set(tuning: Tuning) -> Result<(), AlreadySet> {
    TUNING.set(tuning).map_err(|_| AlreadySet)
}

/// [`set`] came after the tuning was set or read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlreadySet;

impl Tuning {
    /// A settings file's text: JSON naming only what it changes.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    /// What this changes from the default, as compact JSON by group and
    /// field (`{"negotiate":{"present_first":0.8}}`), in a fixed order;
    /// `None` when it is the default. Two settings files that change the
    /// same fields to the same values give the same text.
    pub fn changes(&self) -> Option<String> {
        let ours = serde_json::to_value(self).ok()?;
        let default = serde_json::to_value(Tuning::default()).ok()?;
        let mut changed = serde_json::Map::new();
        for (group, fields) in ours.as_object()? {
            let mut in_group = serde_json::Map::new();
            for (field, value) in fields.as_object()? {
                if default[group][field] != *value {
                    in_group.insert(field.clone(), value.clone());
                }
            }
            if !in_group.is_empty() {
                changed.insert(group.clone(), in_group.into());
            }
        }
        (!changed.is_empty()).then(|| serde_json::Value::from(changed).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values routing had as constants before E3a, field by field.
    #[test]
    fn the_default_is_the_old_constants() {
        let t = Tuning::default();
        assert_eq!(
            (
                t.maze.pitch,
                t.maze.cells,
                t.maze.margin,
                t.maze.search_limit
            ),
            (0.1, 1_000_000, 5.0, 2_000_000)
        );
        assert_eq!((t.maze.bend_cost, t.maze.against), (0.2, 1.2));
        let n = &t.negotiate;
        assert_eq!((n.rounds, n.stall, n.widen), (30, 5, 2));
        assert_eq!(n.stall_from, 25.0);
        assert_eq!(
            (
                n.present_first,
                n.present_growth,
                n.present_most,
                n.history_step
            ),
            (0.5, 1.5, 100.0, 0.5)
        );
        assert_eq!(
            (t.topo.via_cost, t.topo.search_limit, t.topo.steer_sample),
            (3.0, 200_000, 0.5)
        );
        let r = &t.rip_up;
        assert_eq!((r.reach, r.at_once, r.retries, r.most), (3.0, 3, 2, 50));
        let c = &t.cost;
        assert_eq!(
            (c.via_mm, c.bend_mm, c.sharp_mm, c.detour),
            (1.5, 0.2, 5.0, 0.2)
        );
        assert_eq!((c.margin, c.margin_cap, c.push_mm), (0.02, 0.5, 2.0));
        assert_eq!((c.shared_pour, t.improve.own_ways), (0.9, 8));
        let b = &t.best;
        assert_eq!(
            (b.pathfinder_last, b.mcts_most, b.mcts_most_routings),
            (200, 200, 64)
        );
        assert_eq!((b.mcts_stuck, b.mcts_c, b.mcts_reach), (3, 0.7, 3.0));
        assert_eq!((b.mend_rounds, b.take_up_rounds, b.take_up_ways), (3, 3, 3));
        assert_eq!(t.push.toll, 4.0);
        let i = &t.improve;
        assert_eq!((i.swaps, i.paired, i.worst), (12, 4, 8));
        assert_eq!((i.over, i.near, i.worse), (3.0, 0.5, 0.03));
        assert_eq!((i.across, i.others, i.sidesteps), (4, 4, 4));
        assert_eq!((i.clearings, i.window, i.cleared), (8, 3.0, 8));
        assert_eq!((t.demand.strength, t.demand.cell), (1.0, 0.5));
        let b = &t.breed;
        assert_eq!((b.pads, b.reach, b.nets), (100_000, 1.0, 0));
        assert_eq!((b.boards, b.share, b.patience, b.seed), (8, 0.5, 400, 1));
        assert_eq!((b.swaps, b.ahead, b.ahead_few, b.open), (0.25, 12, 24, 5));
        assert_eq!(t.changes(), None);
    }

    #[test]
    fn a_settings_file_changes_only_what_it_names() {
        let t = Tuning::from_json(r#"{"negotiate": {"present_first": 0.8}}"#).unwrap();
        let mut want = Tuning::default();
        want.negotiate.present_first = 0.8;
        assert_eq!(t, want);
        assert_eq!(
            t.changes().as_deref(),
            Some(r#"{"negotiate":{"present_first":0.8}}"#)
        );
        // Naming a default changes nothing.
        let same = Tuning::from_json(r#"{"push": {"toll": 4.0}}"#).unwrap();
        assert_eq!(same.changes(), None);
        // A name it doesn't know is an error, not a silent default.
        assert!(Tuning::from_json(r#"{"negotiate": {"present_frist": 0.8}}"#).is_err());
        assert!(Tuning::from_json(r#"{"negotiat": {}}"#).is_err());
    }
}
