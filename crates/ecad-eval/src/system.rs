//! What the eval asks of the machine: where runs go, files written whole,
//! git, the machine's name, the process's CPU time and memory, the clock,
//! and the stages a child tells its parent.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};

use crate::result::{rounded, Machine};

/// Whether this process is a child of `run`, which reads its stages.
static CHILD: AtomicBool = AtomicBool::new(false);

/// In a child, say the stage it has got to (`pool` keeps the last, for
/// a child it kills).
pub fn stage(name: &str) {
    if CHILD.load(Ordering::Relaxed) {
        println!("stage {name}");
    }
}

/// Be a child of `run`: say the stages, and end when the parent has gone.
pub fn be_child() {
    CHILD.store(true, Ordering::Relaxed);
    // The parent holds stdin open; when it closes, the parent has gone.
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(3);
    });
}

/// Where runs go: `ECAD_EVAL_DIR`, else `evals/` at the repo's root
/// (git-ignored: the pictures are the corpus boards' own geometry, under
/// their own licences).
pub fn evals_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ECAD_EVAL_DIR") {
        return PathBuf::from(dir);
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| PathBuf::from("evals"), |root| root.join("evals"))
}

/// Write `text` to `path` whole: to a file of this process's own, then
/// renamed, so children writing the same file never mix.
pub fn write_whole(path: &Path, text: &str) -> Result<()> {
    let part = path.with_extension(format!("part{}", std::process::id()));
    std::fs::write(&part, text).with_context(|| format!("writing {}", part.display()))?;
    std::fs::rename(&part, path).with_context(|| format!("writing {}", path.display()))
}

/// A panic's message.
pub fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic with no message".to_string())
}

/// `git args` in `dir`, trimmed; empty if it fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// The machine's model and cores. `ECAD_EVAL_MACHINE` wins (scripts/aws
/// sets it to the EC2 instance type); then macOS's brand string, then
/// `lscpu`'s model name (Graviton's `/proc/cpuinfo` has none), then
/// `/proc/cpuinfo`'s.
pub fn machine() -> Machine {
    let output = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
    };
    let model = std::env::var("ECAD_EVAL_MACHINE")
        .ok()
        .filter(|m| !m.trim().is_empty())
        .or_else(|| {
            output("sysctl", &["-n", "machdep.cpu.brand_string"]).map(|s| s.trim().to_string())
        })
        .or_else(|| {
            output("lscpu", &[]).and_then(|t| {
                t.lines()
                    .find(|l| l.trim_start().starts_with("Model name"))
                    .and_then(|l| l.split(':').nth(1))
                    .map(|m| m.trim().to_string())
            })
        })
        .or_else(|| {
            std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| {
                t.lines()
                    .find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split(':').nth(1))
                    .map(|m| m.trim().to_string())
            })
        })
        .unwrap_or_else(|| "unknown".to_string());
    Machine {
        model,
        cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

/// The process's resource use so far.
fn usage() -> Option<libc::rusage> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: getrusage fills the struct it's handed when it returns 0.
    unsafe {
        if libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) != 0 {
            return None;
        }
        Some(usage.assume_init())
    }
}

/// The process's CPU time so far, user and system, every thread.
pub fn cpu_seconds() -> Option<f64> {
    let usage = usage()?;
    let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    Some(seconds(usage.ru_utime) + seconds(usage.ru_stime))
}

/// The process's peak memory so far, MiB: `ru_maxrss` is bytes on macOS,
/// KiB on Linux.
pub fn peak_mb() -> Option<f64> {
    let rss = usage()?.ru_maxrss as f64;
    let bytes = if cfg!(target_os = "macos") {
        rss
    } else {
        rss * 1024.0
    };
    Some(rounded(bytes / (1024.0 * 1024.0), 1))
}

/// Now, UTC, as `2026-12-19T10:04:05Z`.
pub fn now_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}
