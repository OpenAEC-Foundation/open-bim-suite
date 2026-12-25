//! The way of a command from outside to the suite: to the open app through its control port
//! (`link.rs`), or, while it is closed, as the user chose (`choice.rs`): the app is started, the
//! work is done without a window, or the caller is told to have it opened. Shared by the MCP
//! program and the command line.

use super::choice::{Choice, WhenClosed};
use super::link;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// The suite without a window, as a program that takes a command per line.
struct Pipe {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
pub struct Viewer {
    conn: Option<(BufReader<TcpStream>, TcpStream, String)>,
    pipe: Option<Pipe>,
    /// What to do while the app is closed, when not what the user chose in the app.
    when_closed: Option<WhenClosed>,
    /// Work without a window, also while the app is open.
    headless: bool,
}

impl Viewer {
    /// `when_closed` goes before what the user chose for a closed app; `headless` leaves the open
    /// app alone.
    #[allow(dead_code)] // the MCP program takes the default
    pub fn new(when_closed: Option<WhenClosed>, headless: bool) -> Self {
        Self { when_closed, headless, ..Self::default() }
    }

    /// Connects to the announced viewer.
    fn connect_announced() -> Option<(BufReader<TcpStream>, TcpStream, String)> {
        let a = link::read_announcement()?;
        let stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, a.port)), Duration::from_secs(2)).ok()?;
        let _ = stream.set_nodelay(true);
        Some((BufReader::new(stream.try_clone().ok()?), stream, a.token))
    }

    /// Makes sure there is something to send a command to.
    fn connect(&mut self, chosen: WhenClosed) -> Result<(), String> {
        // (what was begun without a window goes on so: the model is there)
        if self.conn.is_some() || self.pipe.is_some() {
            return Ok(());
        }
        if !self.headless {
            self.conn = Self::connect_announced();
            if self.conn.is_some() {
                return Ok(());
            }
        }
        match if self.headless { WhenClosed::Headless } else { self.when_closed.unwrap_or(chosen) } {
            WhenClosed::Launch => self.launch(),
            WhenClosed::Headless => self.open_pipe(),
            WhenClosed::Error => Err("Open BIM Suite is not open. Ask the user to open it.".into()),
        }
    }

    fn launch(&mut self) -> Result<(), String> {
        let exe = viewer_exe().ok_or("Open BIM Suite is not running and was not found next to this program. Start the viewer, or set O3V_VIEWER to its .exe.")?;
        let mut cmd = Command::new(&exe);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // its own process group, so it stays open when the MCP client stops this server
            cmd.creation_flags(0x0000_0200 | 0x0000_0008); // CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS
        }
        cmd.spawn().map_err(|e| format!("could not start {}: {e}", exe.display()))?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(300));
            self.conn = Self::connect_announced();
            if self.conn.is_some() {
                return Ok(());
            }
        }
        Err(format!("started {} but it did not answer within 30 s", exe.display()))
    }

    fn open_pipe(&mut self) -> Result<(), String> {
        // the command line's program, else the app, which can do the same
        let (exe, args): (_, &[&str]) = match (beside("suite-cli"), viewer_exe()) {
            (Some(exe), _) => (exe, &["pipe"]),
            (None, Some(exe)) => (exe, &["--cli", "pipe"]),
            (None, None) => return Err("neither suite-cli nor Open BIM Suite was found next to this program".into()),
        };
        let mut child = Command::new(&exe).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("could not start {}: {e}", exe.display()))?;
        let (input, output) = child.stdin.take().zip(child.stdout.take()).ok_or("the suite without a window has no input or output")?;
        self.pipe = Some(Pipe { child, input, output: BufReader::new(output) });
        Ok(())
    }

    /// Sends a command and waits for its answer; connects again once when the viewer was
    /// restarted. What the user chose about agents holds for every one.
    pub fn call(&mut self, cmd: &str, args: &Value, timeout: Duration) -> Result<Value, String> {
        let choice = Choice::now();
        let mut args = args.clone();
        choice.admit(cmd, &mut args)?;
        #[cfg(feature = "validator")]
        if matches!(cmd, "validate_ifc" | "optimize_ifc") {
            return on_its_own(cmd, &args);
        }
        for attempt in 0..2 {
            self.connect(choice.agents.when_app_closed)?;
            if let Some(pipe) = &mut self.pipe {
                let mut line = String::new();
                let sent = pipe.input.write_all(format!("{}\n", json!({ "cmd": cmd, "args": args, "seconds": timeout.as_secs() })).as_bytes()).and_then(|_| pipe.input.flush());
                return match sent.and_then(|_| pipe.output.read_line(&mut line)) {
                    Ok(n) if n > 0 => answered(&line),
                    _ => {
                        self.pipe = None;
                        Err("the suite without a window stopped; what was made since the last save is gone".into())
                    }
                };
            }
            let (reader, writer, token) = self.conn.as_mut().expect("connected");
            let request = json!({ "token": token, "cmd": cmd, "args": args });
            let _ = writer.set_read_timeout(Some(timeout));
            let mut line = String::new();
            // (in one piece: written value by value, every value would be a packet of its own)
            let sent = writer.write_all(format!("{request}\n").as_bytes());
            let read = sent.and_then(|_| reader.read_line(&mut line));
            match read {
                Ok(n) if n > 0 => match answered(&line) {
                    // another viewer took over the announcement
                    Err(why) if why == "wrong token" && attempt == 0 => self.conn = None,
                    answer => return answer,
                },
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                    self.conn = None;
                    return Err(format!("the viewer did not answer within {} s", timeout.as_secs()));
                }
                _ => self.conn = None, // closed: the viewer was restarted
            }
        }
        Err("lost the connection to the viewer".into())
    }
}

/// What a line of the viewer says.
fn answered(line: &str) -> Result<Value, String> {
    let mut answer: Value = serde_json::from_str(line).map_err(|e| format!("bad answer from the viewer: {e}"))?;
    if answer["ok"] == true {
        return Ok(answer["result"].take());
    }
    Err(answer["error"].as_str().unwrap_or("unknown error").to_string())
}

/// The commands that need no project: each in a process of its own.
#[cfg(feature = "validator")]
fn on_its_own(cmd: &str, args: &Value) -> Result<Value, String> {
    let mut child = Command::new(viewer_exe().ok_or("Set O3V_VIEWER to the Suite executable")?)
        .arg(format!("--headless-json={cmd}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let sent = serde_json::to_writer(child.stdin.take().ok_or("the process has no input")?, args);
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    sent.map_err(|e| e.to_string())?;
    let reply: Value = serde_json::from_slice(&result.stdout).map_err(|_| format!("headless process returned no JSON ({})", result.status))?;
    match reply["error"].as_str() {
        Some(error) => Err(error.into()),
        None => Ok(reply),
    }
}

/// The program `name` next to this one, or this one when it is that.
fn beside(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))).filter(|p| p.is_file())
}

/// The viewer program: `O3V_VIEWER`, else `open-3d-viewer` or the newest
/// `open-3d-viewer-*` build next to this program.
fn viewer_exe() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("O3V_VIEWER").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    if let Some(plain) = beside("open-3d-viewer") {
        return Some(plain);
    }
    std::fs::read_dir(std::env::current_exe().ok()?.parent()?)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            name.starts_with("open-3d-viewer-") && name.ends_with(std::env::consts::EXE_SUFFIX) && !name.contains("mcp")
        })
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}
