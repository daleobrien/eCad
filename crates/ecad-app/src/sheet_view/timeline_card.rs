//! History timeline (S8): **Edit ▸ History…** opens the History card at the
//! top of the Details panel. Its scrubber has a mark per step of the undo
//! history, oldest at the left; click one (or Earlier / Later, Oldest /
//! Latest) to see the design as it was then, the step's change described
//! underneath. Editing from an earlier step branches off: the later steps
//! aren't lost but kept as a **branch** to return to (the last few, see
//! [`Branches`]). Saved versions (the commits that changed the file) are
//! listed too, and **Open** brings one in as a step, to carry on from.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Weak;
use std::time::Instant;

use super::cards::card;
use super::rules_panel::quiet;
use super::segmented::action_button;
use super::*;
use ecad_core::diff::{self, Version};

/// How many branches are kept.
const BRANCHES: usize = 5;
/// How many saved versions are listed.
const VERSIONS: usize = 8;

/// Later steps left behind by editing from an earlier one.
#[derive(Clone)]
pub(crate) struct Branch {
    /// The step it left from (counting from the oldest kept, 0).
    pub(crate) from: usize,
    /// How many steps it went on.
    pub(crate) steps: usize,
    /// Its last step.
    pub(crate) tip: Arc<Drawing>,
    pub(crate) when: Instant,
}

/// The branches kept, newest first.
#[derive(Default)]
pub(crate) struct Branches(pub(crate) Vec<Branch>);

impl Branches {
    /// Keep a branch, dropping the oldest past the limit.
    pub(crate) fn keep(&mut self, branch: Branch) {
        self.0.insert(0, branch);
        self.0.truncate(BRANCHES);
    }

    pub(crate) fn take(&mut self, index: usize) -> Option<Branch> {
        (index < self.0.len()).then(|| self.0.remove(index))
    }
}

/// What a step changed, for the drawing it was told for.
type Told = Option<(Weak<Drawing>, Rc<Vec<String>>)>;

/// The History card's state.
pub(crate) struct Timeline {
    versions: Vec<Version>,
    /// What the step shown changed, for the drawing it was worked out on.
    told: RefCell<Told>,
}

/// "just now", "4 min ago", "2 h ago".
fn ago(when: Instant) -> String {
    let secs = when.elapsed().as_secs();
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        _ => format!("{} h ago", secs / 3600),
    }
}

impl SheetView {
    pub(crate) fn open_history(&mut self, cx: &mut Context<Self>) {
        let versions = self
            .path
            .as_deref()
            .map(|p| diff::versions(p, VERSIONS))
            .unwrap_or_default();
        self.timeline = Some(Timeline {
            versions,
            told: RefCell::new(None),
        });
        self.open_activity(Activity::History);
        cx.notify();
    }

    /// The step shown (0 the oldest kept) and how many there are.
    fn history_place(&self) -> (usize, usize) {
        (
            self.history.undo.len(),
            self.history.undo.len() + self.history.redo.len() + 1,
        )
    }

    /// Show step `to`, undoing or redoing the steps between.
    pub(crate) fn go_to_step(&mut self, to: usize, cx: &mut Context<Self>) {
        while self.history.undo.len() > to {
            self.undo();
        }
        while self.history.undo.len() < to && !self.history.redo.is_empty() {
            self.redo();
        }
        cx.notify();
    }

    /// Return to branch `index`: its last step becomes the next step here.
    fn return_to_branch(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(branch) = self.branches.take(index) else {
            return;
        };
        self.push_undo();
        self.drawing = branch.tip;
        self.after_history();
        cx.notify();
    }

    /// Bring saved version `index` in as a step.
    fn open_version_as_step(&mut self, index: usize, cx: &mut Context<Self>) {
        let (Some(path), Some(version)) = (
            self.path.clone(),
            self.timeline
                .as_ref()
                .and_then(|t| t.versions.get(index))
                .cloned(),
        ) else {
            return;
        };
        match diff::read_at_commit(&path, &version.rev) {
            Ok(mut drawing) => {
                // Keep looking where we are.
                drawing.view = Some(self.capture_view());
                self.push_undo();
                self.drawing = Arc::new(drawing);
                self.after_history();
                self.lay_note = None;
            }
            Err(error) => self.lay_note = Some(format!("{error:#}")),
        }
        cx.notify();
    }

    /// What the step shown changed from the one before.
    fn step_told(&self, timeline: &Timeline) -> Rc<Vec<String>> {
        let mut told = timeline.told.borrow_mut();
        if let Some((made_from, said)) = told.as_ref() {
            if made_from
                .upgrade()
                .is_some_and(|d| Arc::ptr_eq(&d, &self.drawing))
            {
                return said.clone();
            }
        }
        let said = match self.history.undo.last() {
            None => vec!["The oldest step kept.".into()],
            Some(before) => {
                let d = diff::compare(before, &self.drawing);
                let mut said: Vec<String> = d
                    .parts
                    .iter()
                    .map(|p| p.text())
                    .chain(d.nets.iter().map(|n| n.text()))
                    .take(4)
                    .collect();
                let more = d.parts.len() + d.nets.len() - said.len();
                if more > 0 {
                    said.push(format!("and {more} more"));
                }
                if said.is_empty() {
                    said.push("Wiring, drawing, the board or settings changed.".into());
                }
                said
            }
        };
        let said = Rc::new(said);
        *told = Some((Arc::downgrade(&self.drawing), said.clone()));
        said
    }

    /// The History card, while open.
    pub(crate) fn timeline_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let timeline = self.timeline.as_ref()?;
        let (at, count) = self.history_place();
        let mut out = card().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("History"),
                )
                .child(action_button(
                    cx,
                    "history-done",
                    "Done",
                    false,
                    |this, cx| {
                        this.timeline = None;
                        cx.notify();
                    },
                )),
        );
        // The scrubber: a mark per step, those up to the one shown filled.
        let mut bar = div().flex().h(px(16.0)).gap(px(1.0)).w_full();
        for step in 0..count {
            let colour = if step == at {
                palette::ACCENT
            } else if step < at {
                palette::ACTIVE_BG_ALT
            } else {
                palette::BORDER_CARD
            };
            bar = bar.child(
                div()
                    .id(("history-step", step))
                    .flex_1()
                    .min_w(px(1.0))
                    .h_full()
                    .rounded(px(1.0))
                    .bg(rgb(colour))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to_step(step, cx))),
            );
        }
        out = out
            .child(bar)
            .child(div().text_sm().child(if at + 1 == count {
                format!("Step {} of {count}: the latest.", at + 1)
            } else {
                format!("Step {} of {count}.", at + 1)
            }))
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .child(action_button(
                        cx,
                        "history-oldest",
                        "Oldest",
                        false,
                        |this, cx| this.go_to_step(0, cx),
                    ))
                    .child(action_button(
                        cx,
                        "history-earlier",
                        "Earlier",
                        false,
                        |this, cx| {
                            let at = this.history.undo.len();
                            this.go_to_step(at.saturating_sub(1), cx)
                        },
                    ))
                    .child(action_button(
                        cx,
                        "history-later",
                        "Later",
                        false,
                        |this, cx| {
                            let at = this.history.undo.len();
                            this.go_to_step(at + 1, cx)
                        },
                    ))
                    .child(action_button(
                        cx,
                        "history-latest",
                        "Latest",
                        false,
                        |this, cx| {
                            let last = this.history.undo.len() + this.history.redo.len();
                            this.go_to_step(last, cx)
                        },
                    )),
            );
        for line in self.step_told(timeline).iter() {
            out = out.child(quiet(line.clone()));
        }
        if at + 1 < count {
            out = out.child(quiet(
                "Edit from here to branch off: the later steps are kept as a branch.".into(),
            ));
        }
        if !self.branches.0.is_empty() {
            out = out.child(
                div()
                    .pt(px(4.0))
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child("Branches"),
            );
            for (i, branch) in self.branches.0.iter().enumerate() {
                let steps = match branch.steps {
                    1 => "1 step".to_string(),
                    n => format!("{n} steps"),
                };
                out = out.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(quiet(format!(
                            "From step {}, {steps} on ({})",
                            branch.from + 1,
                            ago(branch.when)
                        )))
                        .child(
                            div()
                                .id(("history-branch", i))
                                .text_sm()
                                .text_color(rgb(palette::ACCENT))
                                .cursor_pointer()
                                .child("Return")
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.return_to_branch(i, cx)),
                                ),
                        ),
                );
            }
        }
        if !timeline.versions.is_empty() {
            out = out.child(
                div()
                    .pt(px(4.0))
                    .text_xs()
                    .text_color(rgb(palette::TEXT_QUIET))
                    .child("Saved versions"),
            );
            for (i, version) in timeline.versions.iter().enumerate() {
                out = out.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(div().text_sm().child(version.summary.clone()))
                                .child(quiet(format!("{} · {}", version.rev, version.when))),
                        )
                        .child(
                            div()
                                .id(("history-version", i))
                                .text_sm()
                                .text_color(rgb(palette::ACCENT))
                                .cursor_pointer()
                                .child("Open")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_version_as_step(i, cx)
                                })),
                        ),
                );
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    // Not a glob: gpui's own `test` attribute would stand in for std's.
    use super::{Branch, Branches, BRANCHES};
    use ecad_core::Drawing;
    use std::sync::Arc;
    use std::time::Instant;

    fn branch(from: usize) -> Branch {
        Branch {
            from,
            steps: 1,
            tip: Arc::new(Drawing::default()),
            when: Instant::now(),
        }
    }

    #[test]
    fn branches_keep_the_newest_few() {
        let mut b = Branches::default();
        for from in 0..BRANCHES + 2 {
            b.keep(branch(from));
        }
        let froms: Vec<usize> = b.0.iter().map(|x| x.from).collect();
        assert_eq!(froms, [6, 5, 4, 3, 2]);
        assert_eq!(b.take(1).map(|x| x.from), Some(5));
        assert!(b.take(9).is_none());
        assert_eq!(b.0.len(), BRANCHES - 1);
    }
}
