//! How a run of Route, Improve or Shorten Tracks is going, in the
//! Connections card: what it's at, with its buttons beside that; a bar for
//! each stage, ticked once over; a line stepping down each time it gets
//! better; and what's left to route, with how long since it last got better.
//! Once all is routed the line and the figure are the score.
//!
//! No percent: only Route knows how much it has to do. Improve's steps are
//! the most it may take, and it often ends long before.

use std::time::Duration;

use ecad_core::suggest::job::Course;

use super::cards::{card, small_icon};
use super::rules_panel::quiet;
use super::*;

/// How high the line's picture is.
const PLOT_HEIGHT: f32 = 56.0;

/// How far down the line goes for the least score, of its picture's height.
const LOWEST: f32 = 0.8;

/// The narrowest a stage's bar gets, with room for its name and tick; with more
/// than [`ROOMY`] of them that's too wide for the card, and each is as wide as
/// its own name needs.
const STAGE_MIN: f32 = 62.0;
const ROOMY: usize = 3;

/// One stage of a run.
pub(super) struct Stage {
    /// Said under its bar, when there's more than one.
    pub name: &'static str,
    /// How wide its bar is beside the others'.
    pub share: f32,
    /// How much of it is done, 0 to 1.
    pub part: f32,
    /// Over, whether or not it used all its steps.
    pub over: bool,
}

/// A run to show.
pub(super) struct Going {
    pub title: &'static str,
    pub stages: Vec<Stage>,
    pub course: Course,
    /// Connections open before it began.
    pub open: usize,
    /// The score it began with, if nothing was open and it's known.
    pub score: Option<f64>,
    pub running: bool,
}

/// What the line shows: seconds into the run, and connections left to route
/// or, once there are none, the score.
#[derive(Debug, PartialEq)]
enum Line {
    Open(Vec<(f32, f32)>),
    Score(Vec<(f32, f32)>),
}

/// The line for `course`, which began with `open` connections to route, or
/// none and a `score`.
fn line(open: usize, score: Option<f64>, course: &Course) -> Line {
    let left = |b: &ecad_core::suggest::job::Better| b.cost.unrouted;
    if course.betters.last().map_or(open, left) > 0 {
        let then = course.betters.iter();
        let then = then.map(|b| (b.at.as_secs_f32(), left(b) as f32));
        return Line::Open(std::iter::once((0.0, open as f32)).chain(then).collect());
    }
    // The bests since all was routed, which may be from the start.
    let routed = course.betters.iter().rposition(|b| left(b) > 0);
    let first = score.filter(|_| open == 0 && routed.is_none());
    let first = first.map(|score| (0.0, score as f32));
    let routed = course.betters[routed.map_or(0, |i| i + 1)..].iter();
    let routed = routed.map(|b| (b.at.as_secs_f32(), b.cost.quality as f32));
    Line::Score(first.into_iter().chain(routed).collect())
}

/// How long since `course` last got better, in words.
fn since_better(course: &Course) -> String {
    let Some(last) = course.betters.last() else {
        return "Nothing better yet".into();
    };
    match course.ran.saturating_sub(last.at).as_secs() {
        0..=2 => "Just got better".into(),
        s @ 3..=59 => format!("Last better {s} s ago"),
        s => format!("Last better {} min ago", s / 60),
    }
}

/// `going` as a card, `buttons` at the right of its title, the main one
/// (the first) at the end.
pub(super) fn run_progress(going: Going, buttons: Vec<AnyElement>) -> Div {
    let line = line(going.open, going.score, &going.course);
    let (figure, what) = match &line {
        Line::Open(points) => {
            let left = points.last().map_or(0.0, |p| p.1);
            (Some(format!("{left:.0}")), "left to route")
        }
        Line::Score(points) => {
            let score = points.last().map(|p| format!("{:.3}", p.1));
            let what = if score.is_some() {
                "score"
            } else {
                "All routed"
            };
            (score, what)
        }
    };
    let title = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(going.title),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                // Last first, so × is never where Stop was: a second click
                // there would lose what was found.
                .children(buttons.into_iter().rev()),
        );
    let figures = div()
        .flex()
        .items_end()
        .justify_between()
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(5.0))
                .children(figure.map(|figure| {
                    div()
                        .text_xl()
                        .line_height(px(22.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(figure)
                }))
                .child(quiet(what.into())),
        )
        .children(going.running.then(|| quiet(since_better(&going.course))));
    card()
        .child(title)
        .child(stage_bars(&going.stages))
        .child(plot(line, going.course.ran))
        .child(figures)
}

/// A bar for each stage, filled as far as it has got.
fn stage_bars(stages: &[Stage]) -> Div {
    let named = stages.len() > 1;
    let roomy = stages.len() <= ROOMY;
    let bars = stages.iter().map(|stage| {
        let part = if stage.over { 1.0 } else { stage.part };
        let bar = div()
            .h(px(6.0))
            .rounded(px(3.0))
            .bg(rgb(palette::TRACK_BG))
            .child(
                div()
                    .h_full()
                    .w(relative(part.clamp(0.0, 1.0)))
                    .rounded(px(3.0))
                    .bg(rgb(palette::ACCENT)),
            );
        let tick = || small_icon(Icon::Check, 11.0, rgb(palette::ACCENT));
        let name = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(quiet(stage.name.into()))
            .children(stage.over.then(tick));
        let mut out = div().flex().flex_col().gap(px(2.0));
        if roomy {
            out = out.min_w(px(STAGE_MIN));
        }
        out.style().flex_grow = Some(stage.share);
        out.style().flex_basis = Some(px(0.0).into());
        out.child(bar).children(named.then_some(name))
    });
    div().flex().gap(px(4.0)).children(bars)
}

/// The line's points across a picture 1 wide and 1 high, y down: it steps,
/// and goes on level to `ran` seconds. Its foot is nought, or else the least
/// of them, a little way up.
fn across(points: &[(f32, f32)], from_nought: bool, ran: f32) -> Vec<(f32, f32)> {
    let Some(&(start, first)) = points.first() else {
        return Vec::new();
    };
    let most = points.iter().map(|p| p.1).fold(first, f32::max);
    let least = points.iter().map(|p| p.1).fold(first, f32::min);
    let least = if from_nought { 0.0 } else { least };
    let time = (ran - start).max(1e-3);
    let x = |t: f32| ((t - start) / time).clamp(0.0, 1.0);
    let y = |v: f32| {
        if most > least {
            (most - v) / (most - least) * if from_nought { 1.0 } else { LOWEST }
        } else {
            0.5
        }
    };
    let mut out = vec![(0.0, y(first))];
    for pair in points.windows(2) {
        out.push((x(pair[1].0), y(pair[0].1)));
        out.push((x(pair[1].0), y(pair[1].1)));
    }
    out.push((1.0, out[out.len() - 1].1));
    out
}

/// `line` drawn over a base line, with a dot where it is now.
fn plot(line: Line, ran: Duration) -> impl IntoElement {
    let way = match &line {
        Line::Open(points) => across(points, true, ran.as_secs_f32()),
        Line::Score(points) => across(points, false, ran.as_secs_f32()),
    };
    canvas(
        |_bounds, _window, _cx| (),
        move |bounds, _state, window, _cx| {
            // Room for the dot at the edges.
            let inset = px(4.0);
            let size = size(
                bounds.size.width - inset * 2.0,
                bounds.size.height - inset * 2.0,
            );
            let at = |(x, y): (f32, f32)| {
                point(
                    bounds.origin.x + inset + size.width * x,
                    bounds.origin.y + inset + size.height * y,
                )
            };
            let mut base = PathBuilder::stroke(px(1.0));
            base.move_to(at((0.0, 1.0)));
            base.line_to(at((1.0, 1.0)));
            if let Ok(base) = base.build() {
                window.paint_path(base, rgb(palette::BORDER_LIGHT));
            }
            let (Some(&first), Some(&last)) = (way.first(), way.last()) else {
                return;
            };
            let mut path = PathBuilder::stroke(px(1.6));
            path.move_to(at(first));
            for &p in &way[1..] {
                path.line_to(at(p));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(palette::ACCENT));
            }
            let mut dot = PathBuilder::fill();
            crate::render::icon_dot(&mut dot, at(last), 3.0);
            if let Ok(dot) = dot.build() {
                window.paint_path(dot, rgb(palette::ACCENT));
            }
        },
    )
    .w_full()
    .h(px(PLOT_HEIGHT))
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use ecad_core::suggest::cost::Cost;
    use ecad_core::suggest::job::Better;

    use super::*;

    /// A run of 100 s, better at each `(seconds, left open, score)`.
    fn course(betters: &[(u64, usize, f64)]) -> Course {
        let better = |&(at, unrouted, quality): &(u64, usize, f64)| Better {
            at: Duration::from_secs(at),
            cost: Cost {
                clashes: 0,
                unrouted,
                quality,
            },
        };
        Course {
            ran: Duration::from_secs(100),
            betters: betters.iter().map(better).collect(),
        }
    }

    #[test]
    fn the_line_is_whats_left_then_the_score_once_all_is_routed() {
        assert_eq!(line(9, None, &course(&[])), Line::Open(vec![(0.0, 9.0)]));
        let some = course(&[(10, 4, 1.5), (20, 1, 1.75)]);
        let left = vec![(0.0, 9.0), (10.0, 4.0), (20.0, 1.0)];
        assert_eq!(line(9, None, &some), Line::Open(left));
        let all = course(&[(10, 4, 1.5), (20, 0, 1.75), (30, 0, 1.25)]);
        assert_eq!(
            line(9, None, &all),
            Line::Score(vec![(20.0, 1.75), (30.0, 1.25)])
        );
        assert_eq!(line(0, None, &course(&[])), Line::Score(Vec::new()));
        // Nothing open to begin with: from the score it had.
        let better = course(&[(10, 0, 1.25)]);
        let from = vec![(0.0, 1.5), (10.0, 1.25)];
        assert_eq!(line(0, Some(1.5), &better), Line::Score(from));
    }

    #[test]
    fn the_line_steps_down_and_goes_on_to_now() {
        let way = across(&[(0.0, 8.0), (50.0, 2.0)], true, 100.0);
        assert_eq!(way, [(0.0, 0.0), (0.5, 0.0), (0.5, 0.75), (1.0, 0.75)]);
        // One value has no top or bottom to be at; none has no line.
        assert_eq!(
            across(&[(9.0, 1.2)], false, 100.0),
            [(0.0, 0.5), (1.0, 0.5)]
        );
        assert!(across(&[], false, 100.0).is_empty());
    }

    #[test]
    fn how_long_since_it_got_better_is_said() {
        let said = |at| since_better(&course(&[(at, 1, 1.0)]));
        assert_eq!(said(99), "Just got better");
        assert_eq!(said(60), "Last better 40 s ago");
        assert_eq!(said(30), "Last better 1 min ago");
        assert_eq!(since_better(&course(&[])), "Nothing better yet");
    }
}
