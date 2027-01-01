//! Improve as a [`Job`]: [`suggest::improve`](crate::suggest::improve())
//! with every try counted and the best board so far to hand. Carried on
//! after a stop, it starts again from that best board; one that begins with
//! Route ([`Effort::Routed`], [`Effort::Thorough`]) from where it had got to ([`Progress`]). Shorten
//! runs as one too ([`Asked::shorten`]). A run that ends with nothing better
//! still offers the board it was given laid more neatly, but for Shorten.
//! Asked for [`Asked::neater`], it ends by laying the best board's routes again
//! in bundles ([`Improved::in_bundles`]); stopped in that, it carries on from
//! its start. Each new best board is tidied while the run goes on ([`tidier`]).

#[cfg(test)]
mod tests;
mod tidier;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use self::tidier::{with_tidier, Give};
use super::{Job, Run, Work};
use crate::board::set_small_vias;
use crate::engine::RouteEngine;
use crate::footprint::Footprint;
use crate::model::Drawing;
use crate::suggest::{
    improve, thorough, Doing, Effort, Improve, Improved, Progress, Scope, Shorten, Thorough,
};

/// What to improve.
pub struct Asked {
    pub drawing: Arc<Drawing>,
    pub footprints: HashMap<String, Footprint>,
    /// Each move is tried with the first; the others when none helps.
    pub engines: Vec<&'static dyn RouteEngine>,
    pub effort: Effort,
    /// About the most connections routed (see
    /// [`improve_steps`](crate::suggest::improve_steps) and
    /// [`Effort::steps`], and for Shorten
    /// [`shorten_steps`](crate::suggest::shorten_steps)).
    pub steps: usize,
    /// Only shorten routes, these ones; `effort` isn't looked at.
    pub shorten: Option<Shorten>,
    /// What it may do; `None` for the whole board.
    pub scope: Option<Scope>,
    /// Lay the board's routes again in bundles at the end, for a little more
    /// length. Shorten doesn't.
    pub neater: bool,
}

/// An Improve job. What it finds is the best board, once there's a better
/// one than it was given. At its end it may be one that's only neater, which
/// [`Improved::better`] says no to.
pub type ImproveJob = Job<Asked>;

impl Asked {
    /// Whether what's found still fits `now`: the drawing given, but for
    /// what saving it changes (where it's looked at, and the footprints
    /// kept in it) and what the run was allowed.
    pub fn still(&self, now: &Drawing) -> bool {
        let same = |(name, footprint)| {
            let used = self.footprints.get(name);
            used.is_none_or(|used| used == footprint)
        };
        let plain = |drawing: &Drawing| {
            let mut plain = Drawing {
                view: None,
                footprints: BTreeMap::new(),
                ..drawing.clone()
            };
            set_small_vias(&mut plain, false);
            plain
        };
        now.footprints.iter().all(same) && plain(now) == plain(&self.drawing)
    }
}

impl Improved {
    /// The better board as a change to `now` (see [`Asked::still`]), which
    /// keeps its own view and footprints. Whether the run could use smaller
    /// vias isn't the drawing's to keep.
    pub fn onto(&self, now: &Drawing) -> Drawing {
        let mut onto = Drawing {
            view: now.view.clone(),
            footprints: now.footprints.clone(),
            ..self.drawing.clone()
        };
        set_small_vias(&mut onto, false);
        onto
    }
}

impl ImproveJob {
    /// What a thorough run is at, once it has begun.
    pub fn doing(&self) -> Option<Doing> {
        self.now().kept.progress.as_ref().map(Progress::doing)
    }

    /// How much of its steps the stage a thorough run is at has had, 0 to
    /// 1. A stage often ends with some left, once nothing helps.
    pub fn stage_part(&self) -> f32 {
        let now = self.now();
        let of = |kept: &Progress| kept.stage_part(now.done, self.asked.steps);
        now.kept.progress.as_ref().map_or(0.0, of)
    }

    /// How much of laying routes again in bundles is done, 0 to 1, once it's at
    /// that ([`Asked::neater`]).
    pub fn bundling(&self) -> Option<f32> {
        self.now().kept.bundling
    }
}

/// What an Improve job carries on from.
#[derive(Default)]
pub struct Kept {
    /// Where a run that begins with Route had got to.
    progress: Option<Progress>,
    /// The best board of any other, its turns as they were routed.
    best: Option<Arc<Improved>>,
    /// The board to lay in bundles, once the rest is over.
    ended: Option<Arc<Improved>>,
    bundling: Option<f32>,
}

impl Asked {
    /// `better` to show and keep: its spare copper and needless turns gone, and
    /// its tracks laid neatly.
    fn tidied(&self, better: &Improved) -> Improved {
        let (scope, shorten) = (self.scope.as_ref(), self.shorten.as_ref());
        better.tidy(&self.drawing, &self.footprints, scope, shorten)
    }

    /// When a run `ended` with nothing found: the board given, if it's
    /// better for its spare copper and needless turns gone, or no worse and
    /// neater. Shorten is asked for less track, not looks.
    fn only_tidied(&self, run: &Run<Self>, ended: Option<&Improved>) {
        let mut none = false;
        run.update(|now| none = now.found.is_none());
        let tidy = ended.filter(|_| none).map(|board| self.tidied(board));
        let offered = |tidy: &Improved| {
            tidy.better()
                || self.shorten.is_none() && tidy.only_neater(&self.drawing, &self.footprints)
        };
        if let Some(tidy) = tidy.filter(offered) {
            run.update(|now| {
                if tidy.better() {
                    now.clock.found(tidy.after.cost());
                }
                now.found = Some(Arc::new(tidy));
            });
        }
    }

    /// The last of a run that's asked for [`Self::neater`]: what it found, or
    /// `ended` with, laid in bundles.
    fn bundle(&self, run: &Run<Self>, ended: Option<Improved>, step: &mut dyn FnMut()) {
        let mut from = None;
        run.update(|now| {
            let board = now.kept.ended.clone().or_else(|| now.found.clone());
            from = board.or_else(|| ended.map(Arc::new));
            now.kept.ended.clone_from(&from);
            // Carried on, it doesn't do the rest again.
            now.steps = now.done;
        });
        let Some(from) = from else {
            return;
        };
        let mut go_on = |part| {
            let on = run.update(|now| now.kept.bundling = Some(part));
            step();
            on
        };
        let scope = self.scope.as_ref();
        if let Some(neater) = from.in_bundles(&self.drawing, &self.footprints, scope, &mut go_on) {
            run.update(|now| now.found = Some(Arc::new(neater)));
        }
    }

    /// All of [`Work::work`] but [`Self::bundle`], Route first: the board it
    /// ended with, as it was routed.
    fn work_thoroughly(
        &self,
        run: &Run<Self>,
        step: &mut dyn FnMut(),
        give: &Give<'_>,
    ) -> Option<Improved> {
        let mut from = None;
        run.update(|now| from = now.kept.progress.clone());
        let ask = Thorough {
            drawing: &self.drawing,
            footprints: &self.footprints,
            engines: &self.engines,
            effort: self.effort,
            budget: self.steps,
            from: from.as_ref(),
            scope: self.scope.as_ref(),
        };
        let mut go_on = || {
            if !run.update(|now| now.done = (now.done + 1).min(self.steps)) {
                return false;
            }
            step();
            true
        };
        let mut found = |better: &Improved| give(Arc::new(better.clone()));
        let mut kept = |progress: &Progress| {
            let progress = progress.clone();
            run.update(|now| {
                now.steps = progress.routings().min(self.steps);
                now.kept.progress = Some(progress);
            });
        };
        thorough(ask, &mut go_on, &mut found, &mut kept)
    }

    /// [`Self::work_thoroughly`], for a run with no Route in it.
    fn work_quickly(
        &self,
        run: &Run<Self>,
        step: &mut dyn FnMut(),
        give: &Give<'_>,
    ) -> Option<Improved> {
        let mut from = None;
        run.update(|now| from = now.kept.best.clone());
        let ask = Improve {
            drawing: &self.drawing,
            footprints: &self.footprints,
            engines: &self.engines,
            budget: self.steps,
            finish: false,
            from: from.as_deref(),
            shorten: self.shorten.as_ref(),
            clear: false,
            scope: self.scope.as_ref(),
        };
        let keep = |better: &Improved| {
            let best = Arc::new(better.clone());
            give(best.clone());
            run.update(|now| {
                now.steps = best.routings.min(self.steps);
                now.kept.best = Some(best);
            });
        };
        let mut go_on = || {
            // The last try finishes past the budget.
            if !run.update(|now| now.done = (now.done + 1).min(self.steps)) {
                return false;
            }
            step();
            true
        };
        let ended = improve(ask, &mut go_on, &mut |better| keep(better));
        // With every try in its count.
        if let Some(best) = ended.as_ref().filter(|best| best.better()) {
            keep(best);
        }
        ended
    }
}

impl Work for Asked {
    type Found = Option<Arc<Improved>>;
    type Kept = Kept;

    fn total(&self) -> usize {
        self.steps
    }

    fn ways(found: &Self::Found) -> usize {
        found.iter().len()
    }

    fn work(&self, run: &Run<Self>, step: &mut dyn FnMut(usize)) {
        let mut steps = 0;
        let step = &mut || {
            steps += 1;
            step(steps);
        };
        let (mut over, mut ended) = (false, None);
        run.update(|now| over = now.kept.ended.is_some());
        if !over {
            ended = with_tidier(self, run, |give| {
                if self.effort != Effort::Quick && self.shorten.is_none() {
                    self.work_thoroughly(run, step, give)
                } else {
                    self.work_quickly(run, step, give)
                }
            });
            self.only_tidied(run, ended.as_ref());
        }
        if self.neater && self.shorten.is_none() {
            self.bundle(run, ended, step);
        }
    }
}
