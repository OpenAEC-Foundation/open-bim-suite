//! A command of a plug-in while it runs: a process of its own, with the user's rights, that is
//! told where the suite takes commands. It has a token of its own, which ends with it.

use crate::remote::pass::Pass;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// What is kept of what a plug-in prints: the end.
const KEPT: usize = 8 << 10;

/// What to start.
pub(super) struct Start<'a> {
    pub program: PathBuf,
    pub args: &'a [String],
    pub folder: &'a Path,
    /// The id of its command.
    pub command: &'a str,
    pub language: &'static str,
    pub port: u16,
    pub pass: Pass,
}

/// A command that runs; it is stopped when this goes.
pub(super) struct Run {
    pub number: u64,
    pub plugin: &'static str,
    pub command: &'static str,
    child: Arc<Mutex<Child>>,
    stopped: Arc<AtomicBool>,
}

/// How a run ended: the last line it printed, or what went wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
    pub(super) number: u64,
    pub(super) stopped: bool,
    pub(super) said: Result<String, String>,
}

impl Run {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        // (gone before this goes on: its folder may be taken away next)
        if child.kill().is_ok() {
            let _ = child.wait();
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts it; `tell` hears when it ended.
pub(super) fn start(what: Start, plugin: &'static str, command: &'static str, tell: impl FnOnce(Ended) + Send + 'static) -> Result<Run, String> {
    static NUMBER: AtomicU64 = AtomicU64::new(1);
    let mut process = Command::new(&what.program);
    process
        .args(what.args)
        .arg(what.command)
        .current_dir(what.folder)
        .env("OPEN_BIM_SUITE_PORT", what.port.to_string())
        .env("OPEN_BIM_SUITE_TOKEN", what.pass.token())
        .env("OPEN_BIM_SUITE_COMMAND", what.command)
        .env("OPEN_BIM_SUITE_LANGUAGE", what.language)
        .env("OPEN_BIM_SUITE_API", super::manifest::API.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no console window beside the app
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = process.spawn().map_err(|e| format!("{}: {e}", what.program.display()))?;
    let (out, wrong) = (child.stdout.take().map(end_of), child.stderr.take().map(end_of));
    let run = Run { number: NUMBER.fetch_add(1, Ordering::Relaxed), plugin, command, child: Arc::new(Mutex::new(child)), stopped: Arc::default() };
    let (number, child, stopped, pass) = (run.number, run.child.clone(), run.stopped.clone(), what.pass);
    std::thread::spawn(move || {
        let status = loop {
            // (the lock is let go between, for `stop`)
            let now = child.lock().unwrap_or_else(PoisonError::into_inner).try_wait();
            match now {
                Ok(None) => std::thread::sleep(Duration::from_millis(40)),
                Ok(Some(status)) => break Ok(status),
                Err(e) => break Err(e.to_string()),
            }
        };
        drop(pass);
        // what it printed is read by then; a program it left running does not keep this waiting
        let until = Instant::now() + Duration::from_secs(1);
        let last = |stream: &Option<Tail>| stream.as_ref().and_then(|s| s.last_line(until));
        let said = match status {
            Ok(status) if status.success() => Ok(last(&out).unwrap_or_default()),
            Ok(status) => Err(last(&wrong).or_else(|| last(&out)).unwrap_or_else(|| status.to_string())),
            Err(why) => Err(why),
        };
        tell(Ended { number, stopped: stopped.load(Ordering::Acquire), said });
    });
    Ok(run)
}

/// The end of what a stream gives.
struct Tail {
    kept: Arc<Mutex<Vec<u8>>>,
    reader: std::thread::JoinHandle<()>,
}

fn end_of(mut stream: impl Read + Send + 'static) -> Tail {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let into = kept.clone();
    let reader = std::thread::spawn(move || {
        let mut piece = [0; 4096];
        while let Ok(n) = stream.read(&mut piece) {
            if n == 0 {
                break;
            }
            let mut kept = into.lock().unwrap_or_else(PoisonError::into_inner);
            kept.extend_from_slice(&piece[..n]);
            let over = kept.len().saturating_sub(KEPT);
            kept.drain(..over);
        }
    });
    Tail { kept, reader }
}

impl Tail {
    /// The last line with something on it, once all is read or at `until`.
    fn last_line(&self, until: Instant) -> Option<String> {
        while !self.reader.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let text = String::from_utf8_lossy(&kept);
        let last = text.lines().rev().map(|line| line.trim().chars().filter(|c| !c.is_control()).take(300).collect::<String>()).find(|line| !line.is_empty());
        last
    }
}
