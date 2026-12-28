//! File format loaders. Each loader turns a [`Source`] (a file, or the bytes of a file picked in
//! the browser) into [`Layer`]s in Z-up coordinates; [`load`] picks the loader by extension and
//! wraps the result in a [`Model`].
//!
//! Here are the readers of the suite's own files, IFCX and IFC, which its writers are tested
//! with. Those of all other formats live in the crate `suite-read`, which adds them with [`add`]
//! before the app starts: a change in a reader does not compile the interface again.

pub mod ifc;
pub use ifc::{unzip_ifc, TRUE_NORTH_KEY};
pub mod ifc_facts;
mod ifc_frames;
pub mod pointcloud;
pub mod pcd;
mod ifcx;
pub use ifcx::{dutch as ifcx_note_in_dutch, CONTENTS as IFCX_CONTENTS, ROW as IFCX_NOTE};
pub mod rings;

use crate::model::{Layer, Model, Origin, ProjectData, SavedView};
use crate::structural::StructuralPart;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use web_time::Instant;

/// A file that the model `model` refers to (a glTF buffer or image, an OBJ material library). Where
/// the AI connection is held to the work folder (`managed::confined`), a model in the work folder
/// may only refer to files in it, so opening it reads nothing outside. A model the user opened
/// elsewhere is the user's own choice and is not limited.
#[cfg(not(target_arch = "wasm32"))]
pub fn check_reference(model: &Path, file: &Path) -> Result<(), String> {
    if crate::managed::confined() && crate::managed::confine(model).is_ok() {
        crate::managed::confine(file).map_err(|e| format!("refers to a file outside the work folder: {e}"))?;
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn check_reference(_: &Path, _: &Path) -> Result<(), String> {
    Ok(())
}


/// Where a model comes from: a file on disk (desktop, command line, remote control) or the bytes
/// of a file the browser handed over (web).
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    Bytes { name: String, data: Arc<Vec<u8>> },
}

impl Source {
    /// The file name, e.g. `house.skp`.
    pub fn name(&self) -> String {
        match self {
            Source::File(path) => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            Source::Bytes { name, .. } => name.clone(),
        }
    }

    /// The file name without its extension.
    pub fn stem(&self) -> String {
        let name = self.name();
        Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(name)
    }

    /// The lower-case extension without the dot.
    pub fn extension(&self) -> String {
        extension(self.name())
    }

    /// The file on disk, when there is one (needed for side files, such as the buffers of a
    /// `.gltf` or the `.mtl` of an `.obj`, and by readers that open the file themselves).
    pub fn path(&self) -> Option<&Path> {
        match self {
            Source::File(path) => Some(path),
            Source::Bytes { .. } => None,
        }
    }

    /// The whole file.
    pub fn read(&self) -> Result<Cow<'_, [u8]>, String> {
        match self {
            Source::File(path) => std::fs::read(path).map(Cow::Owned).map_err(|e| format!("Cannot read {}: {e}", self.name())),
            Source::Bytes { data, .. } => Ok(Cow::Borrowed(data.as_slice())),
        }
    }

    /// The size of the file in bytes.
    pub fn len(&self) -> u64 {
        match self {
            Source::File(path) => std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            Source::Bytes { data, .. } => data.len() as u64,
        }
    }

    /// The path the model keeps: the file, or just its name for bytes.
    pub fn model_path(&self) -> PathBuf {
        match self {
            Source::File(path) => path.clone(),
            Source::Bytes { name, .. } => PathBuf::from(name),
        }
    }
}

impl From<PathBuf> for Source {
    fn from(path: PathBuf) -> Self {
        Source::File(path)
    }
}

impl From<&Path> for Source {
    fn from(path: &Path) -> Self {
        Source::File(path.to_path_buf())
    }
}

impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Source::File(path) => write!(f, "File({})", path.display()),
            Source::Bytes { name, data } => write!(f, "Bytes({name}, {} bytes)", data.len()),
        }
    }
}

/// The steps of a load, shown on the loading card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Read = 0,
    Convert = 1,
    Scene = 2,
}

/// The answer of a load that was cancelled.
pub const CANCELLED: &str = "the load was cancelled";

/// Progress of one load, shared by the loader thread and the UI. A clone is the same load.
#[derive(Debug, Clone)]
pub struct Progress {
    /// The step, since when, and how much of it is done when the reader counts that.
    state: Arc<Mutex<(Phase, Instant, Option<f32>)>>,
    stop: Arc<AtomicBool>,
    answered: Arc<AtomicBool>,
    /// Where a reader leaves a part of the model to look at, when somebody looks.
    preview: Option<Arc<Mutex<Option<Arc<Model>>>>>,
}

impl Default for Progress {
    fn default() -> Self {
        Self { state: Arc::new(Mutex::new((Phase::Read, Instant::now(), None))), stop: Arc::default(), answered: Arc::default(), preview: None }
    }
}

impl Progress {
    /// The progress of a load of which a part may show while the rest is read.
    pub fn with_preview() -> Self {
        Self { preview: Some(Arc::default()), ..Self::default() }
    }

    /// Whether a part of the model may show while the rest is read.
    pub fn wants_preview(&self) -> bool {
        self.preview.is_some()
    }

    /// Shows `part` of the model until the next, or the model itself, comes. One that was not
    /// looked at yet falls away: a slow window shows fewer.
    pub fn show(&self, part: Model) {
        if let Some(mut slot) = self.preview.as_ref().and_then(|slot| slot.lock().ok()) {
            *slot = Some(Arc::new(part));
        }
    }

    /// The part to show now, once.
    pub fn take_preview(&self) -> Option<Arc<Model>> {
        self.preview.as_ref()?.try_lock().ok()?.take()
    }

    pub fn set(&self, phase: Phase) {
        if let Ok(mut s) = self.state.lock() {
            *s = (phase, Instant::now(), None);
        }
    }

    /// The current step and how long it has been running.
    pub fn get(&self) -> (Phase, Duration) {
        self.state.lock().map(|s| (s.0, s.1.elapsed())).unwrap_or((Phase::Read, Duration::ZERO))
    }

    /// How much of the current step is done, for a reader that counts it: `done` of `all`.
    pub fn set_part(&self, done: usize, all: usize) {
        if let Ok(mut s) = self.state.lock() {
            s.2 = (all > 0).then(|| (done as f32 / all as f32).min(1.0));
        }
    }

    /// The share of the current step that is done, 0 to 1; `None` when the reader does not count.
    pub fn part(&self) -> Option<f32> {
        self.state.lock().ok().and_then(|s| s.2)
    }

    /// Takes the one answer a load gives: whether nothing answered before. The thread that read
    /// takes it to hand over the model, [`Progress::cancel`] to say that none comes.
    pub fn answer(&self) -> bool {
        !self.answered.swap(true, Ordering::AcqRel)
    }

    /// Cancels the load, unless its answer is on its way. The reader stops at its next step.
    pub fn cancel(&self) -> bool {
        let first = self.answer();
        if first {
            self.stop.store(true, Ordering::Release);
        }
        first
    }

    /// Whether to go on: an error once the load is cancelled. Readers ask between their steps.
    pub fn go_on(&self) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire) { Err(CANCELLED.into()) } else { Ok(()) }
    }

    /// The mark that is set when the load is cancelled, for a library that looks at one itself.
    pub fn stop_mark(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }
}

/// A file format reader.
pub trait Loader: Send + Sync {
    /// Human-readable format name, e.g. "glTF".
    fn name(&self) -> &'static str;
    /// Lower-case file extensions without the dot.
    fn extensions(&self) -> &'static [&'static str];
    /// Reads the file into layers (Z up).
    fn load(&self, source: &Source) -> Result<Vec<Layer>, String>;
    /// As [`Loader::load`], reporting the read and convert steps (default: one read step), plus
    /// what else the file holds.
    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        self.load(source).map(|layers| Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project: ProjectData::default() })
    }
    /// True when the format is Y up and `load` converted it to Z up.
    fn source_y_up(&self) -> bool {
        false
    }
    /// True when this loader opens a file by its whole lower-case name, whatever loader its
    /// extension names (`tileset.json` of 3D Tiles before the CityJSON `.json`).
    fn claims(&self, _name: &str) -> bool {
        false
    }
    /// Another reader for this very file, where files of one extension differ (a mesh the
    /// Pointcloud product wrote has Z up, unlike other OBJ files).
    fn reader_of(&self, _source: &Source) -> Option<&'static dyn Loader> {
        None
    }
    /// Lower-case extensions of folders this loader opens as a whole (e.g. an Allplan `.prj`
    /// project folder dropped on the window); not part of the file dialog filter.
    fn folder_extensions(&self) -> &'static [&'static str] {
        &[]
    }
    /// True when this loader opens `folder` as a model whatever its name (a Tekla model folder,
    /// which holds the model's DB1).
    fn opens_folder(&self, _folder: &Path) -> bool {
        false
    }
    /// True when files of this format layer over each other into one model (IFCX): a file added
    /// to an open model of this format composes with it, see [`Loader::load_stack`].
    fn composes(&self) -> bool {
        false
    }
    /// True when a file of this format that holds nothing to show opens as an empty project (IFCX,
    /// which may hold only what other software wrote); the reader refuses a broken one itself.
    fn opens_empty(&self) -> bool {
        false
    }
    /// Reads several files as one model, the later ones layered over the earlier ones (only
    /// when [`Loader::composes`]; by default the last file alone).
    fn load_stack(&self, sources: &[Source], progress: &Progress) -> Result<Loaded, String> {
        self.load_with(sources.last().ok_or("no file")?, progress)
    }
    /// The least memory that reading `size` bytes of files takes: they are held while they are
    /// read, and something is made of them. Zero for a reader that takes a file piece by piece.
    fn memory_for(&self, size: u64) -> u64 {
        size + size / 5
    }
    /// Where the format stands among those the start screen names (lower first); `None` for the
    /// formats only the file dialog lists. See [`featured_formats`].
    fn featured(&self) -> Option<u8> {
        None
    }
}

/// What a loader read: the layers, the views saved in the file and the structural analysis
/// models.
pub struct Loaded {
    pub layers: Vec<Layer>,
    pub views: Vec<SavedView>,
    pub project: ProjectData,
    /// Structural analysis models, in f64 world metres of the file (no anchor subtracted).
    pub structural: Vec<bim_structural::AnalysisModel>,
    /// The anchor the loader subtracted from the layer positions (world metres, Z up), when the
    /// format has one; it places the model when models are combined.
    pub origin: Option<glam::DVec3>,
}

/// The readers of the other formats, see [`add`].
static EXTRA: OnceLock<Vec<&'static dyn Loader>> = OnceLock::new();

/// Adds the readers of a crate above this one: `suite-read` holds those of all other formats. The
/// first call counts; it is made before the app starts.
pub fn add(loaders: Vec<&'static dyn Loader>) {
    let _ = EXTRA.set(loaders);
}

/// All available readers: those of [`add`] with, before the last of them, those of the suite's
/// own files (IFCX and IFC, and PCD, the point clouds within an IFCX file). The last one takes the
/// texts that nothing else claims.
pub fn registry() -> Vec<&'static dyn Loader> {
    let own: [&'static dyn Loader; 3] = [&ifcx::IfcxLoader, &ifc::IfcLoader, &pcd::PcdLoader];
    let (last, extra) = EXTRA.get().and_then(|all| all.split_last()).unzip();
    extra.into_iter().flatten().copied().chain(own).chain(last.copied()).collect()
}

/// The issues of the coordination file read last, with its path, until they are taken.
#[cfg(not(target_arch = "wasm32"))]
static FILE_ISSUES: Mutex<Option<(PathBuf, bim_bcf::issues::Issues)>> = Mutex::new(None);

/// Keeps the issues a coordination file brought along, for [`take_file_issues`].
#[cfg(not(target_arch = "wasm32"))]
pub fn keep_file_issues(path: PathBuf, issues: bim_bcf::issues::Issues) {
    if let Ok(mut kept) = FILE_ISSUES.lock() {
        *kept = Some((path, issues));
    }
}

/// The issues a coordination file brought along when it was loaded, once.
#[cfg(not(target_arch = "wasm32"))]
pub fn take_file_issues() -> Option<(PathBuf, bim_bcf::issues::Issues)> {
    FILE_ISSUES.lock().ok()?.take()
}

/// All supported extensions, for the file dialog filter.
pub fn supported_extensions() -> Vec<&'static str> {
    registry().iter().flat_map(|l| l.extensions().iter().copied()).collect()
}

/// The formats the start screen names, from the same registry as the file dialog (so a build
/// names only what it opens): the featured format names in order, and how many other formats
/// this build opens.
pub fn featured_formats() -> (Vec<&'static str>, usize) {
    let loaders = registry();
    let mut featured: Vec<(u8, &'static str)> = loaders.iter().filter_map(|l| l.featured().map(|rank| (rank, l.name()))).collect();
    featured.sort();
    featured.dedup_by_key(|(_, name)| *name);
    let featured: Vec<&'static str> = featured.into_iter().map(|(_, name)| name).collect();
    let mut others: Vec<&'static str> = loaders.iter().map(|l| l.name()).filter(|name| !featured.contains(name)).collect();
    others.sort_unstable();
    others.dedup();
    (featured, others.len())
}

/// Where the desktop app is downloaded.
pub const DESKTOP_DOWNLOAD: &str = "https://github.com/OpenAEC-Foundation/open-bim-suite/releases/latest";

/// Formats the desktop app opens but the browser build cannot (their readers open the file in
/// parts from disk or load a native library): the format name and its extensions.
pub const DESKTOP_ONLY: &[(&str, &[&str])] = &[("Revit", &["rvt", "rfa"]), ("Vertex BD", &["vxz", "vxm"]), ("BTL", &["btl"]), ("Coordination model (SMC)", &["smc"])];

/// The desktop-only format of files with extension `ext` (lower case) when none of `loaders`
/// (this build's registry) opens them.
pub fn desktop_only(ext: &str, loaders: &[&'static dyn Loader]) -> Option<&'static str> {
    if loaders.iter().any(|l| l.extensions().contains(&ext)) {
        return None;
    }
    DESKTOP_ONLY.iter().find(|(_, extensions)| extensions.contains(&ext)).map(|(name, _)| *name)
}

/// The message for a file of a desktop-only format, in Dutch or English: short, so it fits the
/// status bar of a phone; the shell then offers the download ([`DESKTOP_DOWNLOAD`]) as a button.
pub fn desktop_only_message(format: &str, dutch: bool) -> String {
    match dutch {
        true => format!("{format} vereist de desktop-app"),
        false => format!("{format} needs the desktop app"),
    }
}

/// The desktop-only format a load error is about, so the status bar can show the message in the
/// chosen language (load errors are English).
pub fn desktop_only_error(error: &str) -> Option<&'static str> {
    DESKTOP_ONLY.iter().map(|(name, _)| *name).find(|name| error == desktop_only_message(name, false))
}

/// The error for a file whose extension none of `loaders` claims: a pointer to the desktop app
/// for the formats only it opens, otherwise unsupported.
pub fn unsupported(ext: &str, loaders: &[&'static dyn Loader]) -> String {
    match desktop_only(ext, loaders) {
        Some(format) => desktop_only_message(format, false),
        None => format!("Unsupported file type: .{ext}"),
    }
}

/// Loads a file with the loader matching its extension.
pub fn load(path: &Path) -> Result<Model, String> {
    load_with(&Source::from(path), &Progress::default())
}

/// As [`load`], for any source, reporting the steps to `progress`.
pub fn load_with(source: &Source, progress: &Progress) -> Result<Model, String> {
    load_stack(std::slice::from_ref(source), progress)
}

/// The loader for a file (or a project folder).
pub fn loader_for(source: &Source) -> Result<&'static dyn Loader, String> {
    let ext = source.extension();
    // A folder goes to the loader that opens folders with its extension, or that knows the
    // folder as a model of its own.
    let dir = source.path().filter(|p| p.is_dir());
    let folder = dir.is_some();
    let loaders = registry();
    let name = source.name().to_lowercase();
    if let Some(l) = loaders.iter().copied().find(|l| dir.is_none() && l.claims(&name)) {
        return Ok(l);
    }
    loaders
        .iter()
        .copied()
        .find(|l| match dir {
            Some(dir) => l.folder_extensions().contains(&ext.as_str()) || l.opens_folder(dir),
            None => l.extensions().contains(&ext.as_str()),
        })
        .map(|l| l.reader_of(source).unwrap_or(l))
        .ok_or_else(|| match folder {
            true => format!("{}: folders open only as a project folder of a supported format", source.name()),
            false => unsupported(&ext, &loaders),
        })
}

/// The extension of a file name or path, in lower case and without its dot; empty without one.
pub fn extension(path: impl AsRef<Path>) -> String {
    path.as_ref().extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Whether the extension of a file name or path is one of `kinds` (`["ifc", "ifczip"]`), in
/// capitals or not.
pub fn has_extension(path: impl AsRef<Path>, kinds: &[&str]) -> bool {
    path.as_ref().extension().is_some_and(|e| kinds.iter().any(|kind| e.eq_ignore_ascii_case(kind)))
}

/// True when a loader opens `folder` as one model (an Allplan `.prj` folder, a Tekla model
/// folder), rather than it being a folder of files to open one by one.
pub fn opens_folder(folder: &Path) -> bool {
    let ext = extension(folder);
    registry().iter().any(|l| l.folder_extensions().contains(&ext.as_str()) || l.opens_folder(folder))
}

/// True when `source` is of a format whose files layer over each other (IFCX).
pub fn composes(source: &Source) -> bool {
    loader_for(source).is_ok_and(|l| l.composes())
}

/// Loads files that layer over each other as one model, the later ones stronger (see
/// [`Loader::load_stack`]); one file loads as [`load_with`]. The model is named after the first.
pub fn load_stack(sources: &[Source], progress: &Progress) -> Result<Model, String> {
    let mut model = load_first(sources, progress)?;
    let name = model.file_name();
    guarded(&name, || model.complete())?;
    Ok(model)
}

/// Runs `work` and turns a panic into an error: a damaged file can make a reader (ours or a
/// library's) stop on an index, an unwrap or an overflow, and that must cost the file, not the
/// app. The browser build aborts on a panic and cannot catch it; the readers there stay as they are.
pub fn guarded<T>(name: &str, work: impl FnOnce() -> T) -> Result<T, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).map_err(|payload| {
            let why = payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_default();
            format!("{name}: the file is damaged or not supported (the reader stopped unexpectedly{}{why})", if why.is_empty() { "" } else { ": " })
        })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = name;
        Ok(work())
    }
}

/// As [`load_stack`], without what the loader leaves for after the model shows (the drawings of
/// a Revit project, see [`Model::complete`]): the window shows the model first.
pub fn load_first(sources: &[Source], progress: &Progress) -> Result<Model, String> {
    let source = sources.first().ok_or("no file to open")?;
    let loader = loader_for(sources.last().unwrap_or(source))?;
    if let Some(short) = crate::memory::shortage(loader.memory_for(sources.iter().map(Source::len).sum())) {
        return Err(no_room(&source.name(), short));
    }
    progress.go_on()?;
    let start = Instant::now();
    let loaded = guarded(&source.name(), || match sources {
        [one] => loader.load_with(one, progress),
        _ => loader.load_stack(sources, progress),
    });
    // (a reader that was stopped may say something else went wrong)
    progress.go_on()?;
    let loaded = loaded??;
    progress.set(Phase::Scene);
    let mut model = Model::new(source.model_path(), loader.name(), loaded.layers);
    progress.go_on()?;
    model.file_size = sources.iter().map(Source::len).sum::<u64>().into();
    model.views = loaded.views;
    model.project = loaded.project;
    // one origin per analysis model (the first shared with the layers), all at the file's anchor:
    // the origin index is the `model` of a structural object's key, so two analysis models of one
    // file that number their objects alike keep apart
    let origin = Origin { anchor: loaded.origin, shift: glam::DVec3::ZERO };
    model.origins = vec![origin; loaded.structural.len().max(1)];
    // (a file that says of each where its zero lies has one more, for the layers)
    let zeros = std::mem::take(&mut model.project.structural_zeros);
    let own = zeros.len() == loaded.structural.len() && zeros.iter().any(|zero| *zero != loaded.origin.unwrap_or_default());
    if own {
        model.origins = [origin].into_iter().chain(zeros.into_iter().map(|zero| Origin { anchor: Some(zero), ..origin })).collect();
    }
    if !loaded.structural.is_empty() {
        let parts = loaded.structural.into_iter().enumerate().map(|(k, m)| StructuralPart::new(k as u32 + u32::from(own), Arc::new(m))).collect();
        model.set_structural(parts);
    }
    model.load_time = start.elapsed();
    model.source_y_up = loader.source_y_up();
    // a file of only analysis objects (nodes and members, or only sections, materials or load
    // cases, no triangles) opens too, as does one of only modelled elements (their meshes are
    // made again from their definitions), a project of levels and drawings alone, or one of sheets
    if !loader.opens_empty() && model.layers.is_empty() && model.structural_index.is_empty() && model.project.elements.is_empty() && model.project.level_paths.is_empty() && model.project.drawings.is_empty() && model.project.sheets.is_empty() && model.project.drafts.is_empty() {
        return Err(format!("{}: no geometry found", model.file_name()));
    }
    Ok(model)
}

/// What is said of a file that does not fit in the memory there is.
pub fn no_room(name: &str, short: crate::memory::Shortage) -> String {
    let (needs, free) = short.gigabytes();
    format!("{name}: not enough free memory. It needs at least {needs:.1} GB and {free:.1} GB is free. Close other programs or projects and try again.")
}

/// Default grey for meshes without a material.
pub const DEFAULT_COLOR: [f32; 3] = [0.72, 0.72, 0.74];

/// The damaged files of the robustness tests, shared with `tests/malformed_input.rs`; the reader
/// modules feed it the files their own tests write.
#[cfg(test)]
#[path = "../../../../tests/common/mod.rs"]
pub mod damage;
