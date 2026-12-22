//! `job_wait` over MCP: each wait on a thread of its own, so the reading
//! thread goes on answering (a `ping`, a `job_stop`) meanwhile. The thread
//! sends `notifications/progress` if the call asked for them, and then the
//! call's reply. `notifications/cancelled` ends a wait with no reply, as MCP
//! has it. It ends the wait, not the routing job: that's `job_stop`.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

use ecad_api::reply::JobStatus;
use ecad_api::{Cancel, Waiter};
use serde_json::{json, Value};

use super::writer::Writer;

/// The waits going: the request each will answer, and what ends it.
#[derive(Clone, Default)]
pub struct Waits {
    going: Arc<Mutex<Vec<(Value, Cancel)>>>,
}

impl Waits {
    /// Wait on a thread, and answer the request `id` with what `reply`
    /// makes of the job's status. `token` is the call's progress token.
    pub fn start(
        &self,
        id: &Value,
        waiter: Waiter,
        token: Option<Value>,
        writer: &Writer,
        reply: impl FnOnce(JobStatus) -> Value + Send + 'static,
    ) -> io::Result<()> {
        let cancel = waiter.cancel();
        self.list().push((id.clone(), cancel.clone()));
        let (waits, writer, request) = (self.clone(), writer.clone(), id.clone());
        let work = move || {
            let mut progress = Progress::new(token, &writer);
            let status = waiter.wait(&mut |status| {
                if !cancel.is_cancelled() {
                    progress.tell(status);
                }
            });
            // Under the lock, so a cancel comes wholly before the reply or
            // finds nothing left to cancel.
            let mut going = waits.list();
            going.retain(|(id, _)| *id != request);
            if !cancel.is_cancelled() {
                // A pipe that's gone ends the reading thread too.
                let _ = writer.send(&reply(status));
            }
        };
        let spawned = std::thread::Builder::new()
            .name("ecad-wait".into())
            .spawn(work);
        if spawned.is_err() {
            self.list().retain(|(going, _)| going != id);
        }
        spawned.map(|_| ())
    }

    /// End the wait that would answer the request `id`, if it's going.
    pub fn cancel(&self, id: &Value) {
        let going = self.list();
        for (_, cancel) in going.iter().filter(|(request, _)| request == id) {
            cancel.cancel();
        }
    }

    /// End them all: there's no one left to answer.
    pub fn cancel_all(&self) {
        for (_, cancel) in self.list().iter() {
            cancel.cancel();
        }
    }

    fn list(&self) -> MutexGuard<'_, Vec<(Value, Cancel)>> {
        self.going.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The token to send progress on, when the call `params` gives one that MCP
/// allows: a string or a whole number.
pub fn progress_token(params: &Value) -> Option<Value> {
    let token = params.get("_meta")?.get("progressToken")?;
    (token.is_string() || token.is_i64() || token.is_u64()).then(|| token.clone())
}

/// Tells the client how far a job has got, in percent. MCP wants each one
/// higher than the last, which steps aren't: a stop goes back to the last
/// stage finished.
struct Progress<'a> {
    token: Option<Value>,
    writer: &'a Writer,
    last: Option<usize>,
}

impl Progress<'_> {
    fn new(token: Option<Value>, writer: &Writer) -> Progress<'_> {
        Progress {
            token,
            writer,
            last: None,
        }
    }

    fn tell(&mut self, status: &JobStatus) {
        let Some(token) = &self.token else {
            return;
        };
        if self.last.is_some_and(|last| status.percent <= last) {
            return;
        }
        self.last = Some(status.percent);
        let ways = if status.ways == 1 { "way" } else { "ways" };
        let params = json!({
            "progressToken": token,
            "progress": status.percent,
            "total": 100,
            "message": format!(
                "{} of {} steps, {} {ways} found",
                status.done, status.total, status.ways
            ),
        });
        let _ = self.writer.notify("notifications/progress", params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_api::reply::JobState;
    use std::io::Write;

    /// What was written, for the test to read.
    #[derive(Clone, Default)]
    struct Out(Arc<Mutex<Vec<u8>>>);

    impl Write for Out {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn status(percent: usize) -> JobStatus {
        JobStatus {
            kind: ecad_api::reply::JobKind::Route,
            improved: None,
            job: "j".into(),
            session: "s".into(),
            state: JobState::Running,
            percent,
            done: percent,
            total: 100,
            ways: 1,
            connections: 2,
            revision: 1,
            error: None,
        }
    }

    fn told(token: Option<Value>, percents: &[usize]) -> Vec<Value> {
        let out = Out::default();
        let writer = Writer::new(out.clone());
        let mut progress = Progress::new(token, &writer);
        for percent in percents {
            progress.tell(&status(*percent));
        }
        let text = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn progress_only_rises_and_carries_the_token() {
        let sent = told(Some(json!("t")), &[0, 0, 3, 3, 1, 4]);
        let percents: Vec<&Value> = sent.iter().map(|m| &m["params"]["progress"]).collect();
        assert_eq!(percents, [0, 3, 4]);
        for message in &sent {
            assert_eq!(message["method"], "notifications/progress");
            assert_eq!(message["params"]["progressToken"], "t");
            assert_eq!(message["params"]["total"], 100);
        }
        assert_eq!(sent[1]["params"]["message"], "3 of 100 steps, 1 way found");
        assert!(told(None, &[1, 2]).is_empty());
    }

    #[test]
    fn a_token_is_a_string_or_a_whole_number() {
        let token = |t: Value| progress_token(&json!({"_meta": {"progressToken": t}}));
        assert_eq!(token(json!("a")), Some(json!("a")));
        assert_eq!(token(json!(7)), Some(json!(7)));
        for bad in [json!(null), json!(1.5), json!(true), json!({})] {
            assert_eq!(token(bad), None);
        }
        assert_eq!(progress_token(&json!({"name": "job_wait"})), None);
    }
}
