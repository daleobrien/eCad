//! What goes out to the client: one JSON message a line, flushed, from
//! whichever thread has one. The handle is cloned, so a call that runs
//! long (A5's `job.wait`) can send notifications while it works, and the
//! lock keeps two messages from mixing on a line. Only protocol messages
//! may be written here: stdout is the client's.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

/// A shared, line-at-a-time writer.
#[derive(Clone)]
pub struct Writer {
    out: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl Writer {
    pub fn new(out: impl Write + Send + 'static) -> Writer {
        Writer {
            out: Arc::new(Mutex::new(Box::new(out))),
        }
    }

    /// `message` as one line.
    pub fn send(&self, message: &Value) -> io::Result<()> {
        let mut line = serde_json::to_vec(message).map_err(io::Error::other)?;
        line.push(b'\n');
        let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
        out.write_all(&line)?;
        out.flush()
    }

    /// A notification (no `id`, so no reply): `notifications/progress`
    /// goes through here once `job.wait` exists.
    #[allow(dead_code)]
    pub fn notify(&self, method: &str, params: Value) -> io::Result<()> {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }
}
