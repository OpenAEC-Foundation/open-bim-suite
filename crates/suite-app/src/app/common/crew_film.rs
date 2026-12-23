//! A film of the window, frame by frame: every frame that is captured moves the crew on by one
//! frame of the film, so the film runs evenly however long a frame takes to draw.
//!
//! The frames go to ffmpeg, a program beside this one: it is started, never linked. `O3V_FFMPEG`
//! names its executable where it is not on the path.
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};

type Outcome = Arc<Mutex<Option<Result<String, String>>>>;

pub struct Film {
    pub path: PathBuf,
    pub fps: u32,
    /// The whole window, else the view alone.
    pub window: bool,
    /// Frames of the window to let pass before the next capture (`None`: one is on its way).
    pub wait: Option<u8>,
    size: Option<(u32, u32)>,
    pub frames: u32,
    frames_to: Option<SyncSender<Vec<u8>>>,
    outcome: Outcome,
}

impl Film {
    pub fn new(path: PathBuf, fps: u32, window: bool) -> Result<Film, String> {
        ffmpeg().ok_or("ffmpeg is not found: install it, or set O3V_FFMPEG to its executable")?;
        Ok(Film { path, fps: fps.clamp(5, 60), window, wait: Some(3), size: None, frames: 0, frames_to: None, outcome: Arc::default() })
    }

    /// Adds a picture of `width` by `height` (RGBA). The first one starts ffmpeg.
    pub fn add(&mut self, width: u32, height: u32, rgba: Vec<u8>) -> Result<(), String> {
        match self.size {
            None => {
                self.size = Some((width, height));
                self.frames_to = Some(write(&self.path, self.fps, width, height, self.outcome.clone())?);
            }
            Some(size) if size != (width, height) => return Err("the window changed size while it was filmed".into()),
            Some(_) => {}
        }
        let sent = self.frames_to.as_ref().is_some_and(|to| to.send(rgba).is_ok());
        if !sent {
            return Err(match self.outcome.lock().unwrap_or_else(|e| e.into_inner()).take() {
                Some(Err(why)) => why,
                _ => "ffmpeg stopped".into(),
            });
        }
        self.frames += 1;
        Ok(())
    }

    /// No more frames: what comes of it is in the outcome once ffmpeg has written the file.
    pub fn close(self) -> Outcome {
        self.outcome
    }
}

/// Where ffmpeg is: `O3V_FFMPEG`, else on the path.
pub fn ffmpeg() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("O3V_FFMPEG").map(PathBuf::from) {
        return named.is_file().then_some(named);
    }
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join(name)).find(|p| p.is_file()))
}

/// Starts ffmpeg on pictures of one size; it writes beside `out`, which is put in its place when
/// all of it is there.
fn write(out: &Path, fps: u32, width: u32, height: u32, outcome: Outcome) -> Result<SyncSender<Vec<u8>>, String> {
    let program = ffmpeg().ok_or("ffmpeg is not found")?;
    let part = out.with_extension("part.mp4");
    let mut command = std::process::Command::new(program);
    command
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{width}x{height}"), "-r", &fps.to_string(), "-i", "-"])
        // (the usual colours of a video ask for even sides)
        .args(["-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2", "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p", "-movflags", "+faststart"])
        .arg(&part)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // no console window
    }
    let mut run = command.spawn().map_err(|e| format!("ffmpeg: {e}"))?;
    let mut to = run.stdin.take().ok_or("ffmpeg takes no pictures")?;
    let (send, frames) = sync_channel::<Vec<u8>>(3);
    let out = out.to_path_buf();
    std::thread::spawn(move || {
        use std::io::Write;
        let mut count = 0u32;
        for frame in frames {
            if to.write_all(&frame).is_err() {
                break;
            }
            count += 1;
        }
        drop(to);
        let result = match run.wait_with_output() {
            Ok(done) if done.status.success() => std::fs::rename(&part, &out).map_err(|e| format!("{}: {e}", out.display())).map(|()| format!("{count} frames, {:.1} s", count as f32 / fps as f32)),
            Ok(done) => Err(format!("ffmpeg: {}", String::from_utf8_lossy(&done.stderr).trim())),
            Err(e) => Err(format!("ffmpeg: {e}")),
        };
        *outcome.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
    });
    Ok(send)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a film of a second of plain pictures with odd sides (nothing to do without ffmpeg).
    #[test]
    fn a_film_is_written_when_ffmpeg_is_there() {
        if ffmpeg().is_none() {
            return;
        }
        let out = std::env::temp_dir().join(format!("o3v-crew-film-{}.mp4", std::process::id()));
        let mut film = Film::new(out.clone(), 10, false).unwrap();
        for k in 0..10u8 {
            film.add(101, 75, [k * 20, 90, 200, 255].repeat(101 * 75)).unwrap();
        }
        assert!(film.add(100, 75, vec![0; 100 * 75 * 4]).is_err(), "another size is refused");
        let outcome = film.close();
        let since = std::time::Instant::now();
        while outcome.lock().unwrap().is_none() && since.elapsed().as_secs() < 40 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let said = outcome.lock().unwrap().take();
        assert_eq!(said, Some(Ok("10 frames, 1.0 s".to_string())));
        assert!(std::fs::metadata(&out).unwrap().len() > 500);
        let _ = std::fs::remove_file(out);
    }
}
