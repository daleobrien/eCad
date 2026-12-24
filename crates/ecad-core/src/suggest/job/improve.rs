//! Improve as a [`Job`]: [`suggest::improve`](crate::suggest::improve())
//! with every try counted and the best board so far to hand. Carried on
//! after a stop, it starts again from that best board; one that begins with
//! Route ([`Effort::Routed`], [`Effort::Thorough`]) from where it had got to ([`Progress`]). Shorten
//! runs as one too ([`Asked::shorten`]).

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use super::{Job, Run, Work};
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
}

/// An Improve job. What it finds is the best board, once there's a better
/// one than it was given.
pub type ImproveJob = Job<Asked>;

impl Asked {
    /// Whether what's found still fits `now`: the drawing given, but for
    /// what saving it changes (where it's looked at, and the footprints
    /// kept in it).
    pub fn still(&self, now: &Drawing) -> bool {
        let same = |(name, footprint)| {
            let used = self.footprints.get(name);
            used.is_none_or(|used| used == footprint)
        };
        let plain = |drawing: &Drawing| Drawing {
            view: None,
            footprints: BTreeMap::new(),
            ..drawing.clone()
        };
        now.footprints.iter().all(same) && plain(now) == plain(&self.drawing)
    }
}

impl Improved {
    /// The better board as a change to `now` (see [`Asked::still`]), which
    /// keeps its own view and footprints.
    pub fn onto(&self, now: &Drawing) -> Drawing {
        Drawing {
            view: now.view.clone(),
            footprints: now.footprints.clone(),
            ..self.drawing.clone()
        }
    }
}

impl ImproveJob {
    /// What a thorough run is at, once it has begun.
    pub fn doing(&self) -> Option<Doing> {
        self.now().kept.as_ref().map(Progress::doing)
    }

    /// How much of its steps the stage a thorough run is at has had, 0 to
    /// 1. A stage often ends with some left, once nothing helps.
    pub fn stage_part(&self) -> f32 {
        let now = self.now();
        let of = |kept: &Progress| kept.stage_part(now.done, self.asked.steps);
        now.kept.as_ref().map_or(0.0, of)
    }
}

impl Asked {
    /// [`Work::work`], Route first.
    fn work_thoroughly(&self, run: &Run<Self>, step: &mut dyn FnMut(usize)) {
        let mut from = None;
        run.update(|now| from = now.kept.clone());
        let ask = Thorough {
            drawing: &self.drawing,
            footprints: &self.footprints,
            engines: &self.engines,
            effort: self.effort,
            budget: self.steps,
            from: from.as_ref(),
            scope: self.scope.as_ref(),
        };
        let mut steps = 0;
        let mut go_on = || {
            if !run.update(|now| now.done = (now.done + 1).min(self.steps)) {
                return false;
            }
            steps += 1;
            step(steps);
            true
        };
        let mut found = |better: &Improved| {
            let better = Arc::new(better.clone());
            run.update(|now| {
                now.clock.found(better.after.cost());
                now.found = Some(better);
            });
        };
        let mut kept = |progress: &Progress| {
            let progress = progress.clone();
            run.update(|now| {
                now.steps = progress.routings().min(self.steps);
                now.kept = Some(progress);
            });
        };
        thorough(ask, &mut go_on, &mut found, &mut kept);
    }
}

impl Work for Asked {
    type Found = Option<Arc<Improved>>;
    type Kept = Option<Progress>;

    fn total(&self) -> usize {
        self.steps
    }

    fn ways(found: &Self::Found) -> usize {
        found.iter().len()
    }

    fn work(&self, run: &Run<Self>, step: &mut dyn FnMut(usize)) {
        if self.effort != Effort::Quick && self.shorten.is_none() {
            return self.work_thoroughly(run, step);
        }
        let mut from = None;
        run.update(|now| from = now.found.clone());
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
            let found = Arc::new(better.clone());
            run.update(|now| {
                now.steps = found.routings.min(self.steps);
                now.clock.found(found.after.cost());
                now.found = Some(found);
            });
        };
        let mut steps = 0;
        let mut go_on = || {
            // The last try finishes past the budget.
            if !run.update(|now| now.done = (now.done + 1).min(self.steps)) {
                return false;
            }
            steps += 1;
            step(steps);
            true
        };
        let ended = improve(ask, &mut go_on, &mut |better| keep(better));
        // With every try in its count.
        if let Some(best) = ended.filter(Improved::better) {
            keep(&best);
        }
    }
}
