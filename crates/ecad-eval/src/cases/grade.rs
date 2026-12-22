//! A router's line on a case graded against the case's answer (E4), and
//! the tables of a run: each router's cases right per drawn family, the
//! planted boards by size and room, then every case not right.

use std::fmt::Write;

use super::Case;
use crate::result::ResultLine;
use crate::score::{quality, Verdict};

/// How a router did on a case.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grade {
    /// It panicked.
    Failed,
    /// It laid copper that breaks a rule.
    Broke,
    /// It left this many more connections open than it had to.
    Missed(usize),
    /// Everything that can route does. When that's everything, how its
    /// quality compares with the witness's: 1 is the same, less is better.
    Right(Option<f64>),
    /// Fewer open, or fewer vias, than the case says there can be: the
    /// case is wrong (or the judge is).
    Beyond,
}

impl Grade {
    /// `line`'s grade on `case`, whose witness is `witness`.
    pub fn of(case: &Case, witness: &ResultLine, line: &ResultLine) -> Self {
        match Verdict::of(line) {
            Verdict::Failed => Self::Failed,
            Verdict::BreaksRules => Self::Broke,
            _ if line.open < case.open => Self::Beyond,
            _ if line.open > case.open => Self::Missed(line.open - case.open),
            Verdict::Clean if case.vias.is_some_and(|least| line.vias < least) => Self::Beyond,
            _ => Self::Right(
                quality(line)
                    .zip(quality(witness))
                    .map(|(ours, theirs)| ours / theirs),
            ),
        }
    }

    pub fn is_right(self) -> bool {
        matches!(self, Self::Right(_))
    }

    /// One word, as `cases/known.txt` has it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Failed => "failed",
            Self::Broke => "broke",
            Self::Missed(_) => "missed",
            Self::Right(_) => "right",
            Self::Beyond => "beyond",
        }
    }
}

/// A case run: the case, its witness's line, and each router's line.
pub struct Row<'a> {
    pub case: &'a Case,
    pub witness: ResultLine,
    pub lines: Vec<ResultLine>,
}

impl Row<'_> {
    fn grade(&self, router: usize) -> Grade {
        Grade::of(self.case, &self.witness, &self.lines[router])
    }
}

/// The tables of `rows`, each with a line per router of `routers`, as
/// Markdown.
pub fn tables(rows: &[Row], routers: &[&str]) -> String {
    let mut out = String::new();
    let is_planted = |family: &str| family.starts_with("planted");
    let mut families: Vec<&str> = Vec::new();
    for row in rows {
        if !families.contains(&row.case.family()) {
            families.push(row.case.family());
        }
    }
    let drawn: Vec<&str> = families
        .iter()
        .copied()
        .filter(|f| !is_planted(f))
        .collect();
    if !drawn.is_empty() {
        out.push_str("Cases right, and the median length (with vias) against the witness's:\n\n");
        heading(&mut out, "router", &drawn);
        for (r, router) in routers.iter().enumerate() {
            let cells = drawn.iter().map(|family| {
                let own: Vec<&Row> = of_family(rows, family);
                let right = own.iter().filter(|row| row.grade(r).is_right()).count();
                format!("{right}/{}{}", own.len(), against(&own, r))
            });
            line(&mut out, router, cells);
        }
        out.push('\n');
    }
    // Planted: a column for each size and room.
    let mut groups: Vec<(String, Vec<&Row>)> = Vec::new();
    for row in rows.iter().filter(|r| is_planted(r.case.family())) {
        let name = row
            .case
            .id
            .trim_start_matches("planted")
            .replace('.', " ")
            .split('-')
            .next()
            .unwrap_or_default()
            .to_string();
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, own)) => own.push(row),
            None => groups.push((name, vec![row])),
        }
    }
    if !groups.is_empty() {
        out.push_str(
            "Planted boards: connections routed, boards right, their median length (with vias) \
             against the witness's, and the median time:\n\n",
        );
        let names: Vec<&str> = groups.iter().map(|(n, _)| n.as_str()).collect();
        heading(&mut out, "router", &names);
        for (r, router) in routers.iter().enumerate() {
            let cells = groups.iter().map(|(_, own)| {
                let wanted: usize = own.iter().map(|row| row.lines[r].wanted).sum();
                let open: usize = own
                    .iter()
                    .map(|row| match row.lines[r].status.as_str() {
                        "ok" => row.lines[r].open,
                        _ => row.lines[r].wanted,
                    })
                    .sum();
                let right = own.iter().filter(|row| row.grade(r).is_right()).count();
                let share = 100.0 * (wanted - open) as f64 / wanted.max(1) as f64;
                let time = median(own.iter().map(|row| row.lines[r].route_s).collect());
                format!(
                    "{share:.0}% {right}/{}{} {:.2} s",
                    own.len(),
                    against(own, r),
                    time.unwrap_or(0.0)
                )
            });
            line(&mut out, router, cells);
        }
        out.push('\n');
    }
    let mut wrong = String::new();
    for row in rows {
        for (r, router) in routers.iter().enumerate() {
            let grade = row.grade(r);
            let l = &row.lines[r];
            let what = match grade {
                Grade::Right(_) => continue,
                Grade::Failed => l.error.clone().unwrap_or_default(),
                Grade::Broke => format!("{:?}, {} of {} open", l.gate_by_rule, l.open, l.wanted),
                Grade::Missed(_) => format!("{} of {} open", l.open, l.wanted),
                Grade::Beyond => format!(
                    "{} open and {} vias: the case says {} and {:?}, so it's wrong",
                    l.open, l.vias, row.case.open, row.case.vias
                ),
            };
            let _ = writeln!(
                wrong,
                "- {} {router}: {}, {what}",
                row.case.id,
                grade.word()
            );
        }
    }
    if !wrong.is_empty() {
        let _ = write!(out, "Not right:\n\n{wrong}");
    }
    out
}

fn of_family<'a, 'b>(rows: &'a [Row<'b>], family: &str) -> Vec<&'a Row<'b>> {
    rows.iter()
        .filter(|row| row.case.family() == family)
        .collect()
}

/// The median of router `r`'s qualities against the witness's, of `rows`
/// it routed whole: ` ×1.02`, or nothing.
fn against(rows: &[&Row], r: usize) -> String {
    let ratios = rows.iter().filter_map(|row| match row.grade(r) {
        Grade::Right(ratio) => ratio,
        _ => None,
    });
    median(ratios.collect()).map_or(String::new(), |m| format!(" ×{m:.2}"))
}

fn median(mut xs: Vec<f64>) -> Option<f64> {
    xs.sort_by(f64::total_cmp);
    let n = xs.len();
    (n > 0).then(|| (xs[(n - 1) / 2] + xs[n / 2]) / 2.0)
}

fn heading(out: &mut String, first: &str, names: &[&str]) {
    line(out, first, names.iter().map(|n| n.to_string()));
    line(out, "---", names.iter().map(|_| "---".to_string()));
}

fn line(out: &mut String, first: &str, cells: impl Iterator<Item = String>) {
    let _ = write!(out, "| {first} |");
    for cell in cells {
        let _ = write!(out, " {cell} |");
    }
    out.push('\n');
}
