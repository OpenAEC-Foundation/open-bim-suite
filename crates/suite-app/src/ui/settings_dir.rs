//! Where the user's settings live. A file of its own, so the MCP binary can include it with the
//! link module without the rest of the crate.

use std::path::PathBuf;

/// The user's settings folder: `%APPDATA%\OpenAEC\Open BIM Suite`, or the same under
/// `$XDG_CONFIG_HOME` / `~/.config` elsewhere.
pub fn settings_dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let dir = base.join("OpenAEC").join("Open BIM Suite");
    // the folder of before the app was renamed is taken along once, with its preferences
    let before = base.join("OpenAEC").join("Open 3D Viewer Studio");
    if !dir.exists() && before.is_dir() && std::fs::rename(&before, &dir).is_err() {
        return Some(before);
    }
    Some(dir)
}
