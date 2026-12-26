//! The folder of projects: what is in it, the files that are saved in it, the versions kept of
//! them and the list of what changed.
//!
//! The page sees the projects as they are in the folder. What the platform keeps of its own is in
//! the folder `.platform` beside them, which no request reaches:
//!
//! ```text
//! .platform/lock                        held while something is saved
//! .platform/<project>/changes.jsonl     what changed, a line each
//! .platform/<project>/project/          the versions of the project file
//! .platform/<project>/files/<name>/     the versions of a file: <n>, <n>.json (when, who), now.json
//! ```

use crate::http::{extension, names_tag, stamp, Refused, Request};
use crate::project::{self, PROJECT_FILE};
use crate::sha256;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

pub type Done<T> = Result<T, Refused>;

/// What the platform keeps of its own in the folder of projects.
pub const OWN: &str = ".platform";
/// The largest file that may be saved over the page.
const LARGEST_PUT: u64 = 1_500_000_000;
/// The largest project file.
const LARGEST_PROJECT: u64 = 64 * 1024 * 1024;
/// What is saved in a project beside models: documents, reports and data.
const DOCUMENTS: [&str; 10] = ["ifccad", "pdf", "dxf", "dwg", "html", "geojson", "samjson", "json", "csv", "bcfzip"];
/// The page saves the project file at every click: the state before a series of saves of one
/// person is kept, and one state every so often in it.
const SERIES: Duration = Duration::from_secs(5 * 60);
/// How many versions of a project file and of another file are kept, and how much together.
const MOST_VERSIONS: [usize; 2] = [100, 20];
const MOST_BYTES: u64 = 5_000_000_000;
/// The longest list of changes, in bytes; the oldest half goes when it is reached.
const LONGEST_LIST: u64 = 4 * 1024 * 1024;

pub struct Store {
    pub projects: PathBuf,
    turn: Mutex<()>,
}

/// Holds the folder: nobody else saves in it meanwhile, in this program or in another that serves
/// the same folder.
pub struct Held<'a> {
    _turn: MutexGuard<'a, ()>,
    _lock: Option<fs::File>,
}

/// A file somebody asks for by its project and its name, or the project file itself.
pub struct Target {
    pub project: String,
    /// None for the project file.
    pub name: Option<String>,
    file: PathBuf,
}

impl Target {
    /// Its path as the project file names it.
    pub fn path(&self) -> String {
        match &self.name {
            Some(name) => format!("{}/{name}", self.project),
            None => format!("{}{PROJECT_FILE}", self.project),
        }
    }
}

/// On which state of a file a save counts.
#[derive(Default)]
pub struct Condition {
    fits: Option<String>,
    none: Option<String>,
}

impl Condition {
    pub fn of(request: &Request) -> Self {
        Self { fits: request.if_match.clone(), none: request.if_none_match.clone() }
    }

    fn check(&self, now: Option<&str>) -> Done<()> {
        let fits = self.fits.as_deref().is_none_or(|list| now.is_some_and(|tag| names_tag(list, tag)));
        let none = self.none.as_deref().is_none_or(|list| !now.is_some_and(|tag| names_tag(list, tag)));
        if fits && none { Ok(()) } else { Err(Refused::new(412, if now.is_some() { "the file was changed after it was read" } else { "the file is no longer there" })) }
    }
}

/// A file that came in and is not in its place yet; gone when it does not get there.
pub struct Draft {
    at: PathBuf,
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.at);
    }
}

impl Draft {
    /// Writes `length` bytes beside where they are to go, whole and on the disk.
    fn write(folder: &Path, from: &mut impl Read, length: u64) -> io::Result<Self> {
        let draft = Self { at: folder.join(format!(".{}.part", uuid::Uuid::new_v4())) };
        let mut to = fs::File::create_new(&draft.at)?;
        if io::copy(from, &mut to)? != length {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        to.sync_all()?;
        Ok(draft)
    }
}

/// Writes a file whole or not at all: what is there stays until the new one is complete.
pub fn replace(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let draft = Draft::write(file.parent().unwrap_or(Path::new(".")), &mut &*bytes, bytes.len() as u64)?;
    fs::rename(&draft.at, file)
}

/// The same file under a second name, or a copy where the disk has no such links.
pub fn twin(file: &Path, other: &Path) -> io::Result<()> {
    let _ = fs::remove_file(other);
    fs::hard_link(file, other).or_else(|_| fs::copy(file, other).map(drop))
}

/// The file at `path` under `root` with every link followed; none when that leads out of `root`
/// or to what the platform keeps of its own.
pub fn real(root: &Path, path: &Path) -> Option<PathBuf> {
    let (root, file) = (root.canonicalize().ok()?, path.canonicalize().ok()?);
    let below = file.strip_prefix(&root).ok()?;
    let hidden = below.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
    (!hidden).then_some(file)
}

/// A moment as `2026-12-23T10:15:00Z`.
pub fn moment(at: SystemTime) -> String {
    let s = at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()) % 86_400;
    format!("{}T{:02}:{:02}:{:02}Z", project::day(at), s / 3600, s / 60 % 60, s % 60)
}

fn read_json(file: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

impl Store {
    pub fn new(projects: PathBuf) -> Self {
        let store = Self { projects, turn: Mutex::new(()) };
        store.clear_drafts();
        store
    }

    /// Removes what a computer that stopped halfway left of files that were coming in. One of
    /// today may be another program's that is at it now.
    fn clear_drafts(&self) {
        let old = |e: &fs::DirEntry| {
            let part = e.file_name().to_str().and_then(|n| n.strip_prefix('.')?.strip_suffix(".part")).is_some_and(|id| uuid::Uuid::parse_str(id).is_ok());
            part && e.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|t| t > Duration::from_secs(86_400)))
        };
        for entry in fs::read_dir(&self.projects).into_iter().flatten().flatten() {
            let inside = entry.file_type().is_ok_and(|t| t.is_dir()).then(|| fs::read_dir(entry.path()).ok()).flatten();
            for file in inside.into_iter().flatten().flatten().chain([entry]).filter(old) {
                let _ = fs::remove_file(file.path());
            }
        }
    }

    pub fn hold(&self) -> Held<'_> {
        let turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        let own = self.projects.join(OWN);
        // (a folder that cannot be written, or a disk without locks: then only this program waits)
        let lock = fs::create_dir_all(&own).and_then(|()| fs::File::create(own.join("lock"))).ok().filter(|f| f.lock().is_ok());
        Held { _turn: turn, _lock: lock }
    }

    /// The project files, by name (see [`project::projects_in`]).
    pub fn index(&self) -> io::Result<Vec<String>> {
        let held = self.hold();
        project::projects_in(&self.projects, |title, found| {
            let target = Target { project: title.into(), name: None, file: self.projects.join(format!("{title}{PROJECT_FILE}")) };
            let text = serde_json::to_vec_pretty(&found.project)?;
            let draft = Draft::write(&self.projects, &mut text.as_slice(), text.len() as u64)?;
            self.put(&held, &target, draft, None, "found", found.names).map(drop).map_err(|Refused(_, why)| io::Error::other(why))
        })
    }

    /// The file `path` names under `/projects/`, which is one of a project that is there.
    pub fn target(&self, path: &[&str]) -> Done<Target> {
        let none = || Refused::new(404, "no such project");
        let (project, name) = match path {
            [file] => (file.strip_suffix(PROJECT_FILE).ok_or_else(none)?, None),
            [project, name] => (*project, Some(*name)),
            _ => return Err(none()),
        };
        let own = self.projects.join(format!("{project}{PROJECT_FILE}"));
        if !real(&self.projects, &own).is_some_and(|f| f.is_file()) {
            return Err(none());
        }
        let Some(name) = name else { return Ok(Target { project: project.into(), name: None, file: own }) };
        // (longer than a file name may be on most disks, with room for what a draft or a version adds)
        if name.len() > 200 {
            return Err(Refused::new(400, "the name is too long"));
        }
        let folder = self.projects.join(project);
        if folder.symlink_metadata().is_ok() && !real(&self.projects, &folder).is_some_and(|f| f.is_dir()) {
            return Err(Refused::new(403, "the folder of this project is a link to elsewhere"));
        }
        let file = folder.join(name);
        // a link, or the short name Windows gives a long one: what is saved would be another file
        let same = |f: PathBuf| f.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == name.to_lowercase());
        if file.symlink_metadata().is_ok() && !real(&self.projects, &file).is_some_and(same) {
            return Err(Refused::new(403, "this name leads to another file"));
        }
        Ok(Target { project: project.into(), name: Some(name.into()), file })
    }

    /// Where the platform keeps what it knows of a project.
    pub fn own(&self, project: &str) -> PathBuf {
        self.projects.join(OWN).join(project)
    }

    fn versions_at(&self, target: &Target) -> PathBuf {
        match &target.name {
            Some(name) => self.own(&target.project).join("files").join(name),
            None => self.own(&target.project).join("project"),
        }
    }

    /// Which state of a file is there now. That of a project file is by what it holds.
    pub fn tag(&self, target: &Target) -> Option<String> {
        let about = fs::metadata(&target.file).ok().filter(fs::Metadata::is_file)?;
        if target.name.is_none() {
            return Some(tag_of(&fs::read(&target.file).ok()?));
        }
        Some(stamp(&about))
    }

    /// Takes a file in for `target`: read in full, on the disk, and not in its place yet.
    pub fn receive(&self, target: &Target, length: u64, from: &mut impl Read) -> Done<Draft> {
        let largest = if target.name.is_some() { LARGEST_PUT } else { LARGEST_PROJECT };
        if length > largest {
            return Err(Refused::new(413, "the file is too large"));
        }
        if let Some(name) = &target.name {
            let kind = extension(Path::new(name));
            if !DOCUMENTS.contains(&kind.as_str()) && !project::MODELS.contains(&kind.as_str()) {
                return Err(Refused::new(400, "no kind of file a project keeps"));
            }
        }
        let folder = target.file.parent().unwrap_or(&self.projects);
        fs::create_dir_all(folder)?;
        let draft = Draft::write(folder, from, length)?;
        if target.name.is_none() && !read_json(&draft.at).is_some_and(|f| project::attributes(&f).is_some()) {
            return Err(Refused::new(400, "not a project file"));
        }
        Ok(draft)
    }

    /// Puts a file that came in in its place and gives its tag. `may` looks at the project file
    /// as it was and as it is to be, and refuses what its sender has no right to.
    pub fn save(&self, target: &Target, draft: Draft, on: &Condition, by: &str, may: impl Fn(&Value, &Value) -> Done<()>) -> Done<String> {
        let held = self.hold();
        on.check(self.tag(target).as_deref())?;
        let mut details = Vec::new();
        if target.name.is_none() {
            let (before, after) = (read_json(&target.file).unwrap_or_default(), read_json(&draft.at).unwrap_or_default());
            may(&before, &after)?;
            details = project::differences(&before, &after);
        }
        self.put(&held, target, draft, Some(by), "saved", details)
    }

    /// Changes the project file itself, as `change` does it; gives its new tag.
    pub fn edit(&self, project: &str, on: &Condition, by: &str, what: &str, change: impl FnOnce(&mut Value) -> Done<Vec<String>>) -> Done<String> {
        let held = self.hold();
        let target = self.target(&[format!("{project}{PROJECT_FILE}").as_str()])?;
        on.check(self.tag(&target).as_deref())?;
        let mut file = read_json(&target.file).ok_or(Refused::new(500, "the project file cannot be read"))?;
        let details = change(&mut file)?;
        let text = serde_json::to_vec_pretty(&file).map_err(io::Error::from)?;
        let draft = Draft::write(&self.projects, &mut text.as_slice(), text.len() as u64)?;
        self.put(&held, &target, draft, Some(by), what, details)
    }

    /// The file in its place, with the one that was there among its versions. At every moment the
    /// one or the other is there in full.
    fn put(&self, _held: &Held, target: &Target, draft: Draft, by: Option<&str>, what: &str, details: Vec<String>) -> Done<String> {
        let at = self.versions_at(target);
        fs::create_dir_all(&at)?;
        let now = self.about(target);
        if let Some(now) = &now {
            // (a project file saved as it is, as the page does now and then, is no change)
            if target.name.is_none() && now["tag"].as_str() == fs::read(&draft.at).ok().map(|b| tag_of(&b)).as_deref() {
                return Ok(now["tag"].as_str().unwrap_or_default().into());
            }
            if target.name.is_some() || !in_series(&at, by) {
                self.keep(target, now, by)?;
            }
        }
        let version = self.next(&at, now.as_ref());
        fs::rename(&draft.at, &target.file)?;
        let tag = self.tag(target).ok_or(Refused::new(500, "the file is gone again"))?;
        let size = fs::metadata(&target.file).map_or(0, |m| m.len());
        let about = json!({ "version": version, "at": moment(SystemTime::now()), "by": by, "size": size, "tag": tag });
        // the file is saved: what goes wrong with the notes about it is no reason to refuse it
        noted(replace(&at.join("now.json"), about.to_string().as_bytes()));
        self.thin(target);
        self.log(&target.project, by, what, &target.path(), Some(version), details);
        Ok(tag)
    }

    /// Puts the file that is there now among its versions.
    fn keep(&self, target: &Target, now: &Value, by: Option<&str>) -> io::Result<()> {
        let at = self.versions_at(target);
        let version = now["version"].as_u64().unwrap_or(1);
        twin(&target.file, &at.join(version.to_string()))?;
        let mut about = now.clone();
        about["kept"] = json!({ "for": by, "at": seconds(SystemTime::now()) });
        replace(&at.join(format!("{version}.json")), about.to_string().as_bytes())
    }

    /// The numbers of the versions kept in a folder, the newest first.
    fn numbers(at: &Path) -> Vec<u64> {
        let mut numbers: Vec<u64> = fs::read_dir(at).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
        numbers.sort_unstable_by(|a, b| b.cmp(a));
        numbers
    }

    /// The number after every one there was.
    fn next(&self, at: &Path, now: Option<&Value>) -> u64 {
        let known = now.cloned().or_else(|| read_json(&at.join("now.json"))).and_then(|n| n["version"].as_u64()).unwrap_or(0);
        known.max(Self::numbers(at).first().copied().unwrap_or(0)) + 1
    }

    /// Who saved the file that is there now, and when. One that was changed beside the platform is
    /// a version of its own, of which nobody knows who made it.
    fn about(&self, target: &Target) -> Option<Value> {
        let (tag, about) = (self.tag(target)?, fs::metadata(&target.file).ok()?);
        let at = self.versions_at(target);
        read_json(&at.join("now.json")).filter(|n| n["tag"] == *tag).or_else(|| {
            let version = self.next(&at, None);
            Some(json!({ "version": version, "at": about.modified().map(moment).ok(), "by": null, "size": about.len(), "tag": tag }))
        })
    }

    /// Lets the oldest versions go when there are too many, or too much of them.
    fn thin(&self, target: &Target) {
        let at = self.versions_at(target);
        let mut room = MOST_BYTES;
        for (k, n) in Self::numbers(&at).into_iter().enumerate() {
            let size = fs::metadata(at.join(n.to_string())).map_or(0, |m| m.len());
            // (the one before is kept however large it is)
            if k > 0 && (k >= MOST_VERSIONS[usize::from(target.name.is_some())] || size > room) {
                room = 0;
                let _ = fs::remove_file(at.join(n.to_string()));
                let _ = fs::remove_file(at.join(format!("{n}.json")));
            }
            room = room.saturating_sub(size);
        }
    }

    /// The versions of a file with who and when, the newest first: the one that is there now, and
    /// those before it.
    pub fn versions(&self, target: &Target) -> Vec<Value> {
        let line = |about: Value, current: bool| json!({ "version": about["version"], "at": about["at"], "by": about["by"], "size": about["size"], "current": current });
        let at = self.versions_at(target);
        let now = self.about(target);
        let number = now.as_ref().and_then(|n| n["version"].as_u64());
        // (after a save that broke off, the one that is there now is among the versions already)
        let kept = Self::numbers(&at).into_iter().filter(|n| Some(*n) != number).map(|n| line(read_json(&at.join(format!("{n}.json"))).unwrap_or(json!({ "version": n })), false));
        now.map(|now| line(now, true)).into_iter().chain(kept).collect()
    }

    /// The version now, as [`Self::versions`] has it.
    pub fn version(&self, target: &Target) -> Option<Value> {
        self.about(target)
    }

    /// The file a version of `target` is in.
    pub fn version_file(&self, target: &Target, version: u64) -> Option<PathBuf> {
        if self.about(target).is_some_and(|now| now["version"] == version) {
            return Some(target.file.clone());
        }
        Some(self.versions_at(target).join(version.to_string())).filter(|f| f.is_file())
    }

    /// Puts a version back, as the newest one; the one that was there is kept.
    pub fn restore(&self, target: &Target, version: u64, on: &Condition, by: &str, may: impl Fn(&Value, &Value) -> Done<()>) -> Done<String> {
        let held = self.hold();
        let now = self.tag(target);
        on.check(now.as_deref())?;
        let from = self.version_file(target, version).ok_or(Refused::new(404, "no such version"))?;
        if let (true, Some(now)) = (from == target.file, now) {
            return Ok(now);
        }
        if target.name.is_none() {
            may(&read_json(&target.file).unwrap_or_default(), &read_json(&from).unwrap_or_default())?;
        }
        let mut old = fs::File::open(&from)?;
        let length = old.metadata()?.len();
        let folder = target.file.parent().unwrap_or(&self.projects);
        fs::create_dir_all(folder)?;
        let draft = Draft::write(folder, &mut old, length)?;
        self.put(&held, target, draft, Some(by), "restored", vec![format!("version {version}")])
    }

    /// Takes a file out of a project; it stays among its versions.
    pub fn delete(&self, target: &Target, on: &Condition, by: &str) -> Done<()> {
        let _held = self.hold();
        if target.name.is_none() {
            return Err(Refused::new(405, "a project is taken away in the folder of projects"));
        }
        let now = self.about(target).ok_or(Refused::new(404, "not found"))?;
        on.check(now["tag"].as_str())?;
        fs::create_dir_all(self.versions_at(target))?;
        self.keep(target, &now, Some(by))?;
        fs::remove_file(&target.file)?;
        self.log(&target.project, Some(by), "deleted", &target.path(), now["version"].as_u64(), Vec::new());
        Ok(())
    }

    /// Adds a line to the list of what changed. (Whoever saved something hears that it is saved,
    /// also when the list cannot be written.)
    pub fn log(&self, project: &str, by: Option<&str>, what: &str, path: &str, version: Option<u64>, details: Vec<String>) {
        let file = self.own(project).join("changes.jsonl");
        let before = fs::read(&file).unwrap_or_default();
        let last = lines(&before).last().and_then(|l| l["n"].as_u64()).unwrap_or(0);
        let line = json!({ "n": last + 1, "at": moment(SystemTime::now()), "by": by, "what": what, "path": path, "version": version, "details": details });
        noted((|| {
            if before.len() as u64 > LONGEST_LIST {
                let half = before.len() / 2;
                let from = before[half..].iter().position(|b| *b == b'\n').map_or(before.len(), |k| half + k + 1);
                return replace(&file, &[&before[from..], format!("{line}\n").as_bytes()].concat());
            }
            fs::create_dir_all(self.own(project))?;
            // (a line broken off by a computer that stopped ends here, and is passed over)
            let end = if before.last().is_some_and(|b| *b != b'\n') { "\n" } else { "" };
            fs::OpenOptions::new().create(true).append(true).open(&file)?.write_all(format!("{end}{line}\n").as_bytes())
        })());
    }

    /// What changed in a project after line `after`, the newest first, `most` at the most; and
    /// the number of the last line.
    pub fn changes(&self, project: &str, after: u64, most: usize) -> (u64, Vec<Value>) {
        let text = fs::read(self.own(project).join("changes.jsonl")).unwrap_or_default();
        let mut all: Vec<Value> = lines(&text).collect();
        all.reverse();
        let last = all.first().and_then(|l| l["n"].as_u64()).unwrap_or(0);
        all.retain(|l| l["n"].as_u64().is_some_and(|n| n > after));
        all.truncate(most);
        (last, all)
    }

    /// The files a project names, each with its status and whether it is there.
    pub fn files(&self, project: &str) -> Done<Vec<Value>> {
        let own = self.target(&[format!("{project}{PROJECT_FILE}").as_str()])?;
        let file = read_json(&own.file).ok_or(Refused::new(500, "the project file cannot be read"))?;
        let mut files = project::files(&file);
        for f in &mut files {
            let parts: Vec<&str> = f["path"].as_str().unwrap_or_default().split('/').collect();
            // (only what lies in this project: the project file may name anything)
            let now = matches!(parts[..], [p, n] if p == project && !n.starts_with('.')).then(|| self.target(&parts).ok()).flatten().and_then(|t| self.about(&t));
            for key in ["size", "at", "by", "version"] {
                f[key] = now.as_ref().map_or(Value::Null, |n| n[key].clone());
            }
        }
        Ok(files)
    }
}

/// Whether a save by this person belongs to a series: the state before it was kept already.
fn in_series(at: &Path, by: Option<&str>) -> bool {
    let kept = Store::numbers(at).first().and_then(|n| read_json(&at.join(format!("{n}.json")))).map(|v| v["kept"].clone());
    kept.is_some_and(|k| k["for"].as_str() == by && k["at"].as_u64().is_some_and(|s| seconds(SystemTime::now()).saturating_sub(s) < SERIES.as_secs()))
}

fn seconds(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn lines(text: &[u8]) -> impl Iterator<Item = Value> + '_ {
    text.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok())
}

pub fn tag_of(bytes: &[u8]) -> String {
    format!("\"{}\"", &sha256::hex(bytes)[..32])
}

/// Says in the window of the platform what went wrong beside a save that went well.
fn noted(done: io::Result<()>) {
    if let Err(e) = done {
        eprintln!("the platform cannot keep its notes: {e}");
    }
}
