//! The plug-ins on this computer: a folder for each beside the preferences, and which of them the
//! user switched on. What is switched on is the manifest the user saw: another one is off again.

use super::manifest::{Manifest, FILE};
use openaec_ui::Language;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// What was switched on: the id of each plug-in with the SHA-256 of its manifest.
const STATE: &str = "enabled.json";
/// What a plug-in may bring at most.
const MOST_FILES: usize = 20_000;
const MOST_BYTES: u64 = 1 << 30;

/// A plug-in that is installed.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Installed {
    pub folder: PathBuf,
    pub manifest: Manifest,
    /// The SHA-256 of its manifest as it was read.
    pub print: String,
    pub on: bool,
}

fn print_of(bytes: &[u8]) -> String {
    crate::export::source::sha256_hex(bytes)
}

/// (A file that is not there or does not read switches nothing on.)
fn state(dir: &Path) -> Map<String, Value> {
    std::fs::read(dir.join(STATE)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["enabled"].as_object().cloned()).unwrap_or_default()
}

fn keep(dir: &Path, enabled: Map<String, Value>) -> Result<(), String> {
    let text = json!({ "enabled": enabled }).to_string();
    std::fs::create_dir_all(dir).and_then(|()| crate::export::write_file(&dir.join(STATE), true, |out| std::io::Write::write_all(out, text.as_bytes()))).map_err(|e| format!("{STATE}: {e}"))
}

/// The plug-ins in `dir` by name, and the folders that hold none, with why.
pub(super) fn list(dir: &Path, l: Language) -> (Vec<Installed>, Vec<(String, String)>) {
    let on = state(dir);
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (folder, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        // (a name with a dot first is an installation that was cut short)
        if name.starts_with('.') || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        match Manifest::read(&folder, l) {
            Ok((manifest, _)) if manifest.id != name => bad.push((name, l.text("De map heet anders dan de plug-in.", "The folder has another name than the plug-in.").to_string())),
            Ok((manifest, bytes)) => {
                let print = print_of(&bytes);
                let on = on.get(&manifest.id).and_then(Value::as_str) == Some(print.as_str());
                good.push(Installed { folder, manifest, print, on });
            }
            Err(why) => bad.push((name, why)),
        }
    }
    good.sort_by_key(|p| (p.manifest.name.to_lowercase(), p.manifest.id.clone()));
    bad.sort();
    (good, bad)
}

/// Whether plug-in `one` is still the one that was switched on.
pub(super) fn same(one: &Installed) -> bool {
    std::fs::read(one.folder.join(FILE)).is_ok_and(|bytes| print_of(&bytes) == one.print)
}

/// Switches a plug-in on or off.
pub(super) fn turn(dir: &Path, one: &Installed, on: bool) -> Result<(), String> {
    let mut enabled = state(dir);
    enabled.remove(&one.manifest.id);
    if on {
        enabled.insert(one.manifest.id.clone(), json!(one.print));
    }
    keep(dir, enabled)
}

/// Copies the plug-in in the folder `from` to `dir`, in place of the one with its id that is
/// there. It is off, whatever the one before was. Gives its id.
pub(super) fn install(dir: &Path, from: &Path, l: Language) -> Result<String, String> {
    let (manifest, _) = Manifest::read(from, l)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if let (Ok(a), Ok(b)) = (from.canonicalize(), dir.canonicalize()) {
        if a.starts_with(&b) || b.starts_with(&a) {
            return Err(l.text("Kies de map van de plug-in zelf, buiten de map waarin de suite plug-ins bewaart.", "Choose the folder of the plug-in itself, outside the one the suite keeps plug-ins in.").into());
        }
    }
    let id = manifest.id;
    let (new, old, place) = (dir.join(format!(".new-{id}")), dir.join(format!(".old-{id}")), dir.join(&id));
    let failed = |e: std::io::Error| format!("{id}: {e}");
    for left in [&new, &old] {
        if left.exists() {
            std::fs::remove_dir_all(left).map_err(failed)?;
        }
    }
    let mut room = (MOST_FILES, MOST_BYTES);
    if let Err(why) = copy(from, &new, &mut room, l) {
        let _ = std::fs::remove_dir_all(&new);
        return Err(why);
    }
    let mut enabled = state(dir);
    if enabled.remove(&id).is_some() {
        keep(dir, enabled)?;
    }
    if place.exists() {
        std::fs::rename(&place, &old).map_err(failed)?;
    }
    if let Err(e) = std::fs::rename(&new, &place) {
        // the one before stays
        let _ = std::fs::rename(&old, &place);
        return Err(failed(e));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(id)
}

/// Takes a plug-in off this computer.
pub(super) fn remove(dir: &Path, one: &Installed) -> Result<(), String> {
    turn(dir, one, false)?;
    std::fs::remove_dir_all(&one.folder).map_err(|e| format!("{}: {e}", one.manifest.name))
}

fn copy(from: &Path, to: &Path, room: &mut (usize, u64), l: Language) -> Result<(), String> {
    let failed = |at: &Path, e: std::io::Error| format!("{}: {e}", at.display());
    std::fs::create_dir_all(to).map_err(|e| failed(to, e))?;
    for entry in std::fs::read_dir(from).map_err(|e| failed(from, e))? {
        let entry = entry.map_err(|e| failed(from, e))?;
        let (path, place) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().map_err(|e| failed(&path, e))?;
        if kind.is_symlink() {
            return Err(format!("{}: {}", path.display(), l.text("een plug-in heeft geen koppelingen naar andere mappen of bestanden", "a plug-in has no links to other folders or files")));
        }
        if kind.is_dir() {
            copy(&path, &place, room, l)?;
            continue;
        }
        let size = entry.metadata().map_err(|e| failed(&path, e))?.len();
        if room.0 == 0 || size > room.1 {
            return Err(l.text("Deze map is te groot voor een plug-in: hooguit 20.000 bestanden en 1 GB.", "This folder is too large for a plug-in: at most 20,000 files and 1 GB.").into());
        }
        *room = (room.0 - 1, room.1 - size);
        std::fs::copy(&path, &place).map_err(|e| failed(&path, e))?;
    }
    Ok(())
}
