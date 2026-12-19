//! Children side by side (E1 of `docs/routing_evals_plan.md`): `run`
//! starts `ecad-eval one … --child` for each board × router, so many at
//! once, and reads each one's line. A child prints `stage <name>` as it
//! goes and its result line last. A child past its limit is killed
//! (`status: "killed"`, with the stage it had got to); one that ends with
//! no line (a stack overflow, an abort) is `"crashed"`, with the end of
//! what it wrote to stderr. A child's stdin is a pipe kept open by the
//! parent: when the parent ends, however it ends, the child sees it close
//! and exits, so a stopped run leaves nothing running.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use crate::result::ResultLine;

/// The lines of a child's stderr kept for a crash's `error`.
const TAIL: usize = 6;

/// One child to run, and the line to write if it leaves none.
pub struct Job {
    pub command: Command,
    /// The line written for it if it's killed or crashes: its board,
    /// router and pass.
    pub blank: ResultLine,
}

/// What a child's readers have seen.
#[derive(Default)]
struct Seen {
    stage: Option<String>,
    line: Option<String>,
    tail: VecDeque<String>,
}

struct Running {
    child: Child,
    /// Held so the child's stdin stays open while the parent lives.
    _stdin: Option<std::process::ChildStdin>,
    blank: ResultLine,
    started: Instant,
    seen: Arc<Mutex<Seen>>,
    readers: Vec<JoinHandle<()>>,
}

/// Run `jobs`, `at_once` at a time, killing any that runs past `limit`;
/// `done` is handed each one's line as it ends.
pub fn run(
    jobs: Vec<Job>,
    at_once: usize,
    limit: Duration,
    mut done: impl FnMut(ResultLine) -> Result<()>,
) -> Result<()> {
    let show = std::env::var_os("ECAD_EVAL_SHOW").is_some();
    let mut queue: VecDeque<Job> = jobs.into();
    let mut running: Vec<Running> = Vec::new();
    while !queue.is_empty() || !running.is_empty() {
        while running.len() < at_once.max(1) {
            let Some(job) = queue.pop_front() else { break };
            running.push(start(job, show)?);
        }
        let mut i = 0;
        while i < running.len() {
            let finished = running[i].child.try_wait().context("waiting on a child")?;
            let late = finished.is_none() && running[i].started.elapsed() > limit;
            if finished.is_none() && !late {
                i += 1;
                continue;
            }
            let mut ended = running.swap_remove(i);
            if late {
                let _ = ended.child.kill();
            }
            let status = ended.child.wait().context("waiting on a child")?;
            for reader in ended.readers.drain(..) {
                let _ = reader.join();
            }
            let seen = std::mem::take(&mut *ended.seen.lock().expect("a reader panicked"));
            let line = if late {
                ResultLine {
                    status: "killed".into(),
                    stage: seen.stage,
                    error: Some(format!("past its limit of {} s", limit.as_secs())),
                    ..ended.blank
                }
            } else {
                match seen.line.as_deref().map(serde_json::from_str::<ResultLine>) {
                    Some(Ok(line)) => line,
                    Some(Err(e)) => ResultLine {
                        status: "crashed".into(),
                        stage: seen.stage,
                        error: Some(format!("its line didn't read: {e}")),
                        ..ended.blank
                    },
                    None => ResultLine {
                        status: "crashed".into(),
                        stage: seen.stage,
                        error: Some(format!(
                            "{status}: {}",
                            seen.tail.iter().cloned().collect::<Vec<_>>().join(" / ")
                        )),
                        ..ended.blank
                    },
                }
            };
            done(line)?;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Start `job`'s child, with a reader on its stdout and its stderr.
fn start(job: Job, show: bool) -> Result<Running> {
    let Job { mut command, blank } = job;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("starting a child")?;
    let seen = Arc::new(Mutex::new(Seen::default()));
    let stdout = child.stdout.take().expect("piped");
    let stderr = child.stderr.take().expect("piped");
    let out_seen = Arc::clone(&seen);
    let out = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
            let mut seen = out_seen.lock().expect("one reader");
            if let Some(stage) = line.strip_prefix("stage ") {
                seen.stage = Some(stage.to_string());
            } else if line.starts_with('{') {
                seen.line = Some(line);
            }
        }
    });
    let err_seen = Arc::clone(&seen);
    let err = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(|l| l.ok()) {
            if show {
                eprintln!("{line}");
            }
            let mut seen = err_seen.lock().expect("one reader");
            seen.tail.push_back(line);
            if seen.tail.len() > TAIL {
                seen.tail.pop_front();
            }
        }
    });
    let stdin = child.stdin.take();
    Ok(Running {
        child,
        _stdin: stdin,
        blank,
        started: Instant::now(),
        seen,
        readers: vec![out, err],
    })
}
