//! The project file: the set-up of a session, so it opens again as it was left.
//!
//! A project is the files that are open together (models of several parties, analysis models,
//! point clouds), where each was moved to, which are shown, and how the 3D view looks at them.
//! The file names its sources and copies none: each stays where it is, and a newer one put in
//! its place is what opens next time. A source is named by its path from the project file where
//! it lies on the same drive, so a project folder can be moved or shared as a whole.
//!
//! It is an IFCX file with one node that holds the project (`o3v::project`), written first
//! so the start of the file says what it is.

use crate::app::{App, Message, Status};
#[cfg(not(target_arch = "wasm32"))]
use crate::loaders;
use glam::{DVec3, Vec3};
use iced::Task;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// The attribute of the node that holds the project.
pub(crate) const MARK: &str = "o3v::project";
/// The name [`MARK`] replaces, which IFCX Explorer has for something else: still read, never
/// written.
const LEGACY_MARK: &str = "openaec::project";
/// How much of a file is read to see whether it is a project.
pub(crate) const HEAD: usize = 4096;
/// The end of the name a project file is offered with.
pub const SUFFIX: &str = ".project.ifcx";

/// A project as its file holds it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    /// The active checks, classifications, selection sets, takeoffs and rule-based views.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<crate::app::kinds::validator::rules::RuleSet>,
    /// The other rule sets of the project (one's own checks, IDS files loaded, rule sets opened
    /// or changed), and which are ticked.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more_rules: Option<MoreRules>,
    /// A BCF archive, including the viewpoints and pictures that belong to its topics.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bcf: String,
    #[serde(default, skip_serializing_if = "crate::app::kinds::validator::work_packages::Register::is_empty")]
    pub work_packages: crate::app::kinds::validator::work_packages::Register,
    /// The sensors of facility management and their readings.
    #[serde(default, skip_serializing_if = "crate::app::kinds::fm::Register::is_empty")]
    pub fm: crate::app::kinds::fm::Register,
    /// The classifications of the elements, by rules, and the matrix of classes: the project's
    /// own, whatever the models are called inside.
    #[serde(default, skip_serializing_if = "Classes::is_empty")]
    pub classes: Classes,
    /// The files, in the order they were opened.
    pub models: Vec<Source>,
    /// The coordinate base every file is placed by, also one that is added later; none: as they
    /// were loaded or moved.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base: String,
    /// How the 3D view looks at them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<View>,
    /// The section plane: its normal and its place along it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<([f32; 3], f32)>,
    /// The cards of the IFC tab's Cards view and where they lie.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<crate::app::common::ifc_cards::Saved>,
}

/// The rule sets of a project beside the one in use. They are numbered from 1; 0 is the one in
/// use.
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MoreRules {
    pub sets: Vec<crate::app::kinds::validator::rules::RuleSet>,
    /// One's own (Custom), and those that are an IDS file loaded.
    pub own: Option<usize>,
    pub loaded_ids: Vec<usize>,
    /// The ones ticked to check and to clash; none: not ticked by hand, so the one in use.
    pub checks: Option<Vec<usize>>,
    pub clashes: Option<Vec<usize>>,
}

/// What a project keeps of the rule set in use: the classifications of its elements and the
/// matrix of classes, the selection sets, the takeoffs and the views made of rules. Each is a
/// JSON object of the Validator's own, so a project file carries them without knowing their
/// shape.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Classes {
    #[serde(default)]
    pub classifications: Vec<serde_json::Value>,
    #[serde(default)]
    pub matrix: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selection_sets: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takeoffs: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<serde_json::Value>,
}

impl Classes {
    pub fn is_empty(&self) -> bool {
        self.classifications.is_empty() && self.matrix.is_empty() && self.selection_sets.is_empty() && self.takeoffs.is_empty() && self.views.is_empty()
    }
}

/// One file of a project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    /// Its path, from the project file's folder where it can be, with `/` between the folders.
    pub path: String,
    #[serde(default = "shown")]
    pub visible: bool,
    /// Where it was moved to (metres).
    #[serde(default)]
    pub moved: [f64; 3],
    /// Where its zero point lies in it (metres).
    #[serde(default)]
    pub zero: [f64; 3],
    /// How far it is turned about its zero point (degrees, anticlockwise seen from above).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turned: f64,
    /// The discipline and the party that made it, as typed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub discipline: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub party: String,
    /// A pattern of file names (`*` and `?`, in the file's folder) that a newer revision of the
    /// file fits: when the file itself is gone, the newest one that fits is opened in its place
    /// and takes its move, turn and visibility.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pattern: String,
    /// The coordinate base the model was placed by (loaded, internal, site, map); its move is
    /// kept in `moved`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base: String,
    /// What the project says of the file's objects, each by what it is known by in every
    /// revision of the file (see [`super::linked_metadata`]).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub metadata: super::linked_metadata::Records,
}

/// Whether `text` fits `pattern`, where `*` stands for any run of characters and `?` for one;
/// capitals count as small letters.
pub fn wildcard(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.to_lowercase().chars().collect(), text.to_lowercase().chars().collect());
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// The newest file in `folder` whose name fits `pattern` (the later name where two are as new).
pub fn newest_match(folder: &Path, pattern: &str) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, String, PathBuf)> = None;
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() || !wildcard(pattern, &name) {
            continue;
        }
        let key = (meta.modified().unwrap_or(std::time::UNIX_EPOCH), name);
        if best.as_ref().is_none_or(|b| (b.0, &b.1) < (key.0, &key.1)) {
            best = Some((key.0, key.1, entry.path()));
        }
    }
    best.map(|b| b.2)
}

pub(crate) fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

pub fn shown() -> bool {
    true
}

/// The camera of the 3D view.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub target: [f32; 3],
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y: f32,
    pub ortho: bool,
}

impl Project {
    /// The project as the text of its file.
    pub fn write(&self) -> String {
        let project = serde_json::to_value(self).unwrap_or_default();
        let file = serde_json::json!({
            "data": [{ "path": crate::document::uuid("openaec/project"), "attributes": { MARK: project } }],
            "header": { "id": "", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "openaecSchema": bim_library::schema::RELEASE, "author": "Open BIM Suite", "timestamp": "" },
            "imports": [bim_library::schema::import()],
            "schemas": {},
        });
        // its nodes start within the part [`Self::peek`] reads
        serde_json::to_string_pretty(&bim_library::schema::Ordered(&file)).unwrap_or_default()
    }

    /// The project a file's text holds; none for a file that is not a project.
    pub fn read(text: &str) -> Option<Self> {
        let file: serde_json::Value = serde_json::from_str(text).ok()?;
        let node = file.get("data")?.as_array()?.iter().find_map(|node| node.get("attributes").and_then(|a| a.get(MARK).or_else(|| a.get(LEGACY_MARK))))?;
        serde_json::from_value(node.clone()).ok()
    }

    /// The project in the file at `path`, when it is one: only the start of the file is read to
    /// tell, so a large model is not read twice.
    pub fn peek(path: &Path) -> Option<Self> {
        use std::io::Read;
        if !crate::loaders::has_extension(&path, &["ifcx"]) {
            return None;
        }
        let mut head = vec![0u8; HEAD];
        let n = std::fs::File::open(path).ok()?.read(&mut head).ok()?;
        let start = String::from_utf8_lossy(&head[..n]);
        if !start.contains(MARK) && !start.contains(LEGACY_MARK) {
            return None;
        }
        Self::read(&std::fs::read_to_string(path).ok()?)
    }
}

/// `path` as a project file in `folder` names it: from that folder where both lie on one drive,
/// else in full; with `/` between the folders.
pub fn named(folder: &Path, path: &Path) -> String {
    let parts = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let (from, to) = (parts(folder), parts(path));
    let same_root = path.is_absolute() && folder.is_absolute() && from.first().map(|s| s.to_lowercase()) == to.first().map(|s| s.to_lowercase());
    if !same_root {
        return path.to_string_lossy().replace('\\', "/");
    }
    let common = from.iter().zip(&to).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count();
    let up = std::iter::repeat("..".to_string()).take(from.len() - common);
    up.chain(to[common..].iter().cloned()).collect::<Vec<_>>().join("/")
}

/// The file a project in `folder` names as `name`.
pub fn resolved(folder: &Path, name: &str) -> PathBuf {
    let named = PathBuf::from(name);
    if named.is_absolute() {
        return named;
    }
    let mut out = folder.to_path_buf();
    for part in named.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(p) => out.push(p),
            _ => {}
        }
    }
    out
}

/// What is left of a project that is being opened: applied when its last file is in.
#[derive(Debug, Clone)]
pub struct Opening {
    pub project: Project,
    pub folder: PathBuf,
    /// The files it names that are not there.
    pub missing: Vec<String>,
}

impl App {
    /// The set-up of the session as a project whose file lies in `folder`. A model that came
    /// from no file (modelled here, or handed over as bytes) cannot be named and is left out.
    pub fn project_now(&self, folder: &Path) -> Project {
        let models = self
            .models
            .iter()
            .filter(|entry| entry.model.path.is_absolute())
            .map(|entry| Source { path: named(folder, &entry.model.path), visible: entry.visible, moved: entry.placed.moved.to_array(), zero: entry.placed.zero.to_array(), turned: entry.placed.turned, discipline: entry.discipline.clone(), party: entry.party.clone(), pattern: entry.placed.pattern.clone(), base: entry.placed.base.clone(), metadata: entry.metadata.records.clone() })
            .collect();
        let mut work_packages = self.work_packages.clone();
        work_packages.map_sources(|path| PathBuf::from(named(folder, path)));
        let c = &self.camera;
        Project {
            version: 1,
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            rules: self.collab.rule_sets.get(self.collab.rule_set).cloned().map(|mut rules| {
                for source in &mut rules.ids {
                    *source = PathBuf::from(named(folder, source));
                }
                rules
            }),
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            more_rules: self.more_rules_now(folder),
            bcf: String::new(),
            work_packages,
            fm: self.fm.register.clone(),
            classes: self.project_classes(),
            models,
            base: self.models_base.clone(),
            camera: Some(View { target: c.target.to_array(), distance: c.distance, yaw: c.yaw, pitch: c.pitch, fov_y: c.fov_y, ortho: c.ortho }),
            plane: self.plane.map(|p| (p.normal.to_array(), p.offset)),
            cards: self.ifc.board.saved(),
        }
    }

    /// The rule sets to keep beside the one in use: what was changed, opened, loaded or ticked.
    /// Nothing when there is only the one in use.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    fn more_rules_now(&self, folder: &Path) -> Option<MoreRules> {
        let state = &self.collab;
        let ticked = |k: usize| (state.check_sets_ticked && state.check_sets.contains(&k)) || (state.clash_sets_ticked && state.clash_sets.contains(&k));
        // (a loaded IDS file taken out again, or own checks never made, leave an empty rule set)
        let gone = |k: usize| k >= state.built_in_sets.len() && state.rule_sets[k] == crate::app::kinds::validator::rules::RuleSet { name: state.rule_sets[k].name.clone(), description: state.rule_sets[k].description.clone(), model_checks: false, ..Default::default() };
        let kept: Vec<usize> = (0..state.rule_sets.len())
            .filter(|&k| k != state.rule_set && !gone(k) && (ticked(k) || state.built_in_sets.get(k) != Some(&state.rule_sets[k])))
            .collect();
        let place = |k: usize| if k == state.rule_set { Some(0) } else { kept.iter().position(|&x| x == k).map(|i| i + 1) };
        let places = |all: &[usize]| all.iter().filter_map(|&k| place(k)).collect::<Vec<_>>();
        let more = MoreRules {
            sets: kept
                .iter()
                .map(|&k| {
                    let mut set = state.rule_sets[k].clone();
                    for source in &mut set.ids {
                        *source = PathBuf::from(named(folder, source));
                    }
                    set
                })
                .collect(),
            own: state.custom_set.and_then(place),
            loaded_ids: places(&state.loaded_ids),
            checks: state.check_sets_ticked.then(|| places(&state.check_sets)),
            clashes: state.clash_sets_ticked.then(|| places(&state.clash_sets)),
        };
        (more != MoreRules::default()).then_some(more)
    }

    /// Takes in a rule set of a project: where it was already, in the place of the one the app
    /// comes with under that name while that is unchanged, else as a new one. Returns its place.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    fn adopt_rule_set(&mut self, folder: &Path, mut set: crate::app::kinds::validator::rules::RuleSet) -> usize {
        for source in &mut set.ids {
            *source = resolved(folder, &source.to_string_lossy());
        }
        let state = &mut self.collab;
        // one of the app's own, kept by an earlier version: Model quality was also there as Basic
        // check, and others ran the model checks along
        let basic = ["Basiscontrole", "Basic check"].contains(&set.name.as_str());
        if let Some((_, own)) = state.built_in_sets.iter().enumerate().find(|(k, own)| own.name == set.name || (basic && *k == 0)) {
            (set.name, set.description, set.model_checks) = (own.name.clone(), own.description.clone(), own.model_checks);
        }
        if let Some(k) = state.rule_sets.iter().position(|r| r == &set) {
            return k;
        }
        if let Some(k) = state.rule_sets.iter().enumerate().position(|(k, r)| r.name == set.name && state.built_in_sets.get(k) == Some(r)) {
            state.rule_sets[k] = set;
            return k;
        }
        state.rule_sets.push(set);
        state.rule_sets.len() - 1
    }

    /// The classifications and the matrix of classes of the rule set in use, to keep in the project.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn project_classes(&self) -> Classes {
        let Some(rules) = self.collab.rule_sets.get(self.collab.rule_set) else { return Classes::default() };
        let values = |items: &mut dyn Iterator<Item = serde_json::Result<serde_json::Value>>| items.filter_map(Result::ok).collect();
        Classes {
            classifications: values(&mut rules.classifications.iter().map(serde_json::to_value)),
            matrix: values(&mut rules.class_matrix.iter().map(serde_json::to_value)),
            selection_sets: values(&mut rules.selection_sets.iter().map(serde_json::to_value)),
            takeoffs: values(&mut rules.takeoffs.iter().map(serde_json::to_value)),
            views: values(&mut rules.views.iter().map(serde_json::to_value)),
        }
    }

    #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
    pub fn project_classes(&self) -> Classes {
        Classes::default()
    }

    /// Puts the classifications, selection sets, takeoffs and views of a project in the rule set
    /// in use: one of the same name is replaced, a new one added, a pair of the matrix the same. Where the rule sets are not
    /// there yet (the Validator was not shown), they wait for the first time they are.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn adopt_project_classes(&mut self, classes: &Classes) {
        if classes.is_empty() {
            return;
        }
        fn read<T: serde::de::DeserializeOwned>(values: &[serde_json::Value]) -> Vec<T> {
            values.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect()
        }
        self.collab.classify.pending = Some(crate::app::kinds::validator::classify::Adopting {
            classifications: read(&classes.classifications),
            matrix: read(&classes.matrix),
            selection_sets: read(&classes.selection_sets),
            takeoffs: read(&classes.takeoffs),
            views: read(&classes.views),
        });
        if self.collab.rule_sets.get(self.collab.rule_set).is_some() {
            self.collab.apply_pending_classes();
        }
    }

    #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
    pub fn adopt_project_classes(&mut self, _: &Classes) {}

    /// Writes the project file at `path`.
    pub fn save_project(&mut self, mut path: PathBuf) {
        if !crate::loaders::has_extension(&path, &["ifcx"]) {
            path.set_extension("ifcx");
        }
        self.status = match self.write_project(&path, true) {
            Ok(count) => {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                let message = crate::app::generated_language().text(
                    "Project {file} opgeslagen met {files} bestanden",
                    "Saved project {file} with {files} files",
                );
                Status::Loaded(message.replace("{files}", &count.to_string()).replace("{file}", &file))
            }
            Err(e) => Status::Error(e),
        };
    }

    /// Both the window and the control port save the same linked project. A partial set of
    /// sources cannot reconstruct the scene and must not replace a previously saved project.
    pub fn write_project(&mut self, path: &Path, replace: bool) -> Result<usize, String> {
        let folder = path.parent().unwrap_or_else(|| Path::new(""));
        #[allow(unused_mut)]
        let mut project = self.project_now(folder);
        if project.models.is_empty() || project.models.len() != self.models.len() {
            return Err("Save each model to its own file before saving a federated project".into());
        }
        let target = std::fs::canonicalize(path).ok();
        if self.models.iter().any(|entry| entry.model.path == path ||
            target.as_ref().is_some_and(|p| std::fs::canonicalize(&entry.model.path).as_ref().ok() == Some(p))) {
            return Err("Choose a project path separate from its source files".into());
        }
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if !self.collab.issues.topics.is_empty() {
            use base64::Engine;
            project.bcf = base64::engine::general_purpose::STANDARD.encode(self.collab.issues.write_as(self.collab.bcf3)?);
        }
        let text = project.write();
        if text.is_empty() {
            return Err("Could not encode the project".into());
        }
        crate::export::write_file(path, replace, |out| out.write_all(text.as_bytes())).map_err(|e| format!("{}: {e}", path.display()))?;
        self.save_target = Some(crate::app::SaveTarget::Project(path.to_path_buf()));
        // what the project file holds is saved now; elements changed in a model are not in it
        let now = self.modelled_step();
        if let Some(saved) = &mut self.modeller.saved {
            (saved.places, saved.fm) = (now.places, now.fm);
        }
        Ok(project.models.len())
    }

    /// Opens the files of a project one after another; the set-up is put back when the last is in.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_project(&mut self, file: &Path, project: Project) -> Task<Message> {
        let (folder, there, missing) = Self::files(file, &project);
        let mut sources = there.into_iter().map(loaders::Source::File);
        let Some(first) = sources.next() else {
            self.status = Status::Error(match missing.as_slice() {
                [] => "The project names no files".to_string(),
                missing => format!("None of the project's files is there: {}", missing.join(", ")),
            });
            return Task::none();
        };
        self.add_queue = sources.collect();
        self.project_opening = Some(Opening { project, folder, missing });
        let task = self.open(first, false);
        // Save writes the project back where it came from
        self.save_target = Some(crate::app::SaveTarget::Project(file.to_path_buf()));
        task
    }

    /// The files of a project at `file` that are there, and those that are not.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn files(file: &Path, project: &Project) -> (PathBuf, Vec<PathBuf>, Vec<String>) {
        let folder = file.parent().map(PathBuf::from).unwrap_or_default();
        let (mut there, mut missing) = (Vec::new(), Vec::new());
        for source in &project.models {
            let path = resolved(&folder, &source.path);
            // a file that is gone is stood in for by the newest of its folder that fits its pattern
            let newer = || path.parent().filter(|_| !source.pattern.is_empty()).and_then(|dir| newest_match(dir, &source.pattern));
            match path.exists().then(|| path.clone()).or_else(newer) {
                Some(found) => there.push(found),
                None => missing.push(path.to_string_lossy().into_owned()),
            }
        }
        (folder, there, missing)
    }

    /// Opens a project here and now, without messages (the command line's screenshot): its
    /// files one after another, then the set-up.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_project_now(&mut self, file: &Path, project: Project) -> Result<(), String> {
        let (folder, there, missing) = Self::files(file, &project);
        if there.is_empty() {
            return Err(format!("none of the project's files is there: {}", missing.join(", ")));
        }
        for (k, path) in there.iter().enumerate() {
            let model = std::sync::Arc::new(loaders::load(path)?);
            if k == 0 {
                self.set_model(model);
            } else {
                self.add_model(model);
            }
        }
        for name in &missing {
            eprintln!("not there: {name}");
        }
        self.project_opening = Some(Opening { project, folder, missing: Vec::new() });
        self.settle_project();
        Ok(())
    }

    /// When every file of the project that is being opened is in, or did not open: each model at
    /// the place the project has it. Before the scene is built, so it is built once.
    pub(crate) fn place_opening(&mut self) {
        let Some(opening) = self.project_opening.take() else { return };
        if self.models.len() + opening.missing.len() + self.opened_together.1.len() >= opening.project.models.len() {
            self.place_project(&opening.project, &opening.folder);
            // what was laid by its grids stands where the project has it
            self.aligned.clear();
        }
        self.project_opening = Some(opening);
    }

    /// Gives each open model what `project` says of its file: its place, its discipline and party,
    /// whether it shows. Whether the scene has to be built for it.
    fn place_project(&mut self, project: &Project, folder: &Path) -> bool {
        // the file itself, else a newer revision of it: one of its folder that fits its pattern.
        // A file can be in the project several times, each placed elsewhere: every one of them
        // takes a model of its own, and the files named as they are go before a pattern, so a
        // revision does not take the model another source names
        let mut taken = vec![false; self.models.len()];
        let mut places: Vec<Option<usize>> = vec![None; project.models.len()];
        for exact in [true, false] {
            for (source, place) in project.models.iter().zip(&mut places) {
                if place.is_some() || (!exact && source.pattern.is_empty()) {
                    continue;
                }
                let path = resolved(folder, &source.path);
                let fits = |entry: &crate::app::ModelEntry| {
                    if exact {
                        entry.model.path == path
                    } else {
                        entry.model.path.parent() == path.parent() && wildcard(&source.pattern, &entry.model.file_name())
                    }
                };
                if let Some(at) = self.models.iter().enumerate().position(|(k, entry)| !taken[k] && fits(entry)) {
                    taken[at] = true;
                    *place = Some(at);
                }
            }
        }
        let mut moved = false;
        for (source, at) in project.models.iter().zip(places) {
            let Some(at) = at else { continue };
            let entry = &mut self.models[at];
            let before = (entry.placed.moved, entry.placed.turned, entry.discipline.clone(), entry.party.clone());
            entry.placed.pattern = source.pattern.clone();
            entry.metadata.records = source.metadata.clone();
            entry.placed.base = source.base.clone();
            entry.visible = source.visible;
            entry.placed.moved = DVec3::from_array(source.moved);
            entry.placed.zero = DVec3::from_array(source.zero);
            entry.placed.turned = source.turned;
            entry.discipline = source.discipline.clone();
            entry.party = source.party.clone();
            moved |= before != (entry.placed.moved, entry.placed.turned, entry.discipline.clone(), entry.party.clone());
        }
        moved
    }

    /// Puts the set-up of the project that was being opened back, now its files are in: each
    /// model where it was moved to and shown or not, the camera and the section plane.
    pub fn settle_project(&mut self) {
        let Some(Opening { project, folder, missing }) = self.project_opening.take() else { return };
        let moved = self.place_project(&project, &folder);
        self.models_base = project.base;
        self.work_packages = project.work_packages;
        self.work_packages.map_sources(|path| resolved(&folder, &path.to_string_lossy()));
        self.settle_register(project.fm);
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        { self.refresh_package_index(); self.update_units(); }
        if moved {
            self.replace_models();
        } else {
            self.restore_model_visibility();
        }
        self.picked_model = None;
        if !project.cards.is_empty() {
            self.ifc.board.adopt(&project.cards);
            if let Some(s) = self.ifc.structure.clone() {
                self.ifc.board.bind(&s);
            }
        }
        if let Some(v) = project.camera {
            self.camera.target = Vec3::from_array(v.target);
            self.camera.distance = v.distance;
            self.camera.yaw = v.yaw;
            self.camera.pitch = v.pitch;
            self.camera.fov_y = v.fov_y;
            self.camera.ortho = v.ortho;
        }
        if let Some((normal, offset)) = project.plane {
            self.plane = Some(crate::section::SectionPlane { normal: Vec3::from_array(normal), offset });
        }
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        {
            if let Some(rules) = project.rules {
                self.refresh_project_rules();
                let index = self.adopt_rule_set(&folder, rules);
                self.collab.rule_set = index;
                // the others, and what was ticked: the project's own from here on
                let more = project.more_rules.unwrap_or_default();
                let mut places = vec![index];
                for set in more.sets {
                    let k = self.adopt_rule_set(&folder, set);
                    places.push(k);
                }
                let there = |all: &[usize]| all.iter().filter_map(|&i| places.get(i).copied()).collect::<Vec<_>>();
                let state = &mut self.collab;
                if let Some(k) = more.own.and_then(|i| places.get(i).copied()) {
                    state.custom_set = Some(k);
                }
                for k in there(&more.loaded_ids) {
                    if !state.loaded_ids.contains(&k) {
                        state.loaded_ids.push(k);
                    }
                }
                (state.check_sets_ticked, state.check_sets) = (more.checks.is_some(), there(&more.checks.unwrap_or_default()));
                (state.clash_sets_ticked, state.clash_sets) = (more.clashes.is_some(), there(&more.clashes.unwrap_or_default()));
                self.collab.classify.picked = 0;
                self.project_classes_changed();
            }
            if !project.bcf.is_empty() {
                use base64::Engine;
                let archive = base64::engine::general_purpose::STANDARD.decode(&project.bcf)
                    .map_err(|e| e.to_string()).and_then(|bytes| bim_bcf::issues::Issues::read(&bytes));
                match archive {
                    Ok(issues) => {
                        // an issue that is damaged does not keep the others out: it is named
                        if !issues.unread.is_empty() {
                            let named = issues.unread.iter().map(|u| u.to_string()).collect::<Vec<_>>().join("; ");
                            let said = crate::app::generated_language().text("Van de issues van het project zijn er beschadigd en niet gelezen: {named}", "Some issues of the project are damaged and were not read: {named}");
                            self.status = Status::Error(said.replace("{named}", &named));
                        }
                        if self.collab.issues.topics.is_empty() {
                            self.collab.issues = issues;
                            self.collab.issues_path = None;
                            self.collab.topic = None;
                        } else {
                            // (taken in with others the damaged ones do not come along: Save must
                            // not write the project without them over the one that has them)
                            if !issues.unread.is_empty() {
                                self.save_target = None;
                            }
                            let merged = self.collab.issues.merge(issues);
                            self.collab.issues_changed |= merged.added + merged.updated > 0;
                        }
                    }
                    Err(e) => {
                        self.status = Status::Error(format!("Could not restore project issues: {e}"));
                        return;
                    }
                }
            }
            self.refresh_project_rules();
        }
        // Apply project overrides to the restored rule set, after selecting it.
        self.adopt_project_classes(&project.classes);
        if !missing.is_empty() {
            // Save would write the project without them over the one that names them: it asks where
            self.save_target = None;
            self.status = Status::Error(format!("The project opened without {} of its files: {}", missing.len(), missing.join(", ")));
        }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl crate::app::kinds::validator::collab::State {
    /// Puts the classifications of an opened project in the rule set in use, when there is one;
    /// the elements are sorted again by them.
    pub fn apply_pending_classes(&mut self) {
        let Some(adopting) = self.classify.pending.take() else { return };
        match self.rule_sets.get_mut(self.rule_set) {
            Some(rules) => {
                rules.adopt_project(adopting);
                self.classify.generation += 1;
                self.inform.forget_keys();
            }
            None => self.classify.pending = Some(adopting),
        }
    }
}

/// Asks where to save the project, beside its first file.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_dialog_task(app: &App) -> Task<Message> {
    let first = app.models.iter().map(|entry| entry.model.path.clone()).find(|p| p.is_absolute());
    let name = first.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "project".into());
    let dialog = crate::app::dialog_beside("Save as federated project (every model stays a file of its own)", first.as_deref()).set_file_name(format!("{name}{SUFFIX}")).add_filter("Project (IFCX)", &["ifcx"]);
    crate::app::ask_path(dialog, crate::app::Asked::Save, Message::SaveProjectPicked)
}

/// The browser keeps no paths of the files it was given: there is no project to name them in.
#[cfg(target_arch = "wasm32")]
pub fn save_dialog_task(_app: &App) -> Task<Message> {
    Task::none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        Project {
            version: 1,
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            rules: None,
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            more_rules: None,
            bcf: String::new(),
            work_packages: Default::default(),
            fm: Default::default(),
            classes: Classes { classifications: vec![serde_json::json!({ "name": "Ours", "classes": [] })], matrix: vec![serde_json::json!({ "a": "5*", "b": "2*" })], selection_sets: vec![serde_json::json!({ "name": "Fire walls" })], takeoffs: vec![serde_json::json!({ "name": "Walls" })], views: vec![serde_json::json!({ "name": "Structure" })] },
            models: vec![
                Source { path: "models/architect.ifc".into(), visible: true, moved: [0.0; 3], zero: [0.0; 3], turned: 0.0, discipline: String::new(), party: String::new(), pattern: String::new(), base: String::new(), metadata: Default::default() },
                Source { path: "../structure/frame.rvt".into(), visible: false, moved: [12.5, -3.0, 0.25], zero: [1.0, 2.0, 3.0], turned: 12.5, discipline: "Structure".into(), party: "Engineer BV".into(), pattern: "frame*.rvt".into(), base: "site".into(), metadata: Default::default() },
            ],
            base: "map".into(),
            camera: Some(View { target: [1.0, 2.0, 3.0], distance: 40.0, yaw: 0.5, pitch: 0.3, fov_y: 0.8, ortho: true }),
            plane: Some(([0.0, 0.0, 1.0], 2.5)),
            cards: vec![crate::app::common::ifc_cards::Saved { path: "#4".into(), at: [10.0, -20.5], folded: true, pinned: false }],
        }
    }

    #[test]
    fn a_project_reads_back_as_it_was_written_and_says_at_its_start_what_it_is() {
        let text = project().write();
        assert_eq!(Project::read(&text), Some(project()));
        assert!(text[..HEAD.min(text.len())].contains(MARK), "the mark lies in the part that is read to tell");
        // an IFCX file like any other, and a model's file is no project
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(file["header"]["ifcxVersion"], "ifcx_alpha");
        assert_eq!(Project::read(r#"{"header":{},"data":[{"path":"a","attributes":{"bsi::ifc::class":{"code":"IfcWall"}}}]}"#), None);
        assert_eq!(file["imports"][0]["uri"].as_str().and_then(bim_library::schema::release_of), Some(bim_library::schema::RELEASE));
        assert!(!text.contains(LEGACY_MARK));
        // a file written before a field was there, and under the name of before, still reads
        let old = r#"{"data":[{"path":"p","attributes":{"openaec::project":{"version":1,"models":[{"path":"a.ifc"}]}}}]}"#;
        let read = Project::read(old).expect("a project");
        assert_eq!(read.models, vec![Source { path: "a.ifc".into(), visible: true, moved: [0.0; 3], zero: [0.0; 3], turned: 0.0, discipline: String::new(), party: String::new(), pattern: String::new(), base: String::new(), metadata: Default::default() }]);
        assert_eq!((read.camera, read.plane), (None, None));
        assert!(read.classes.is_empty(), "a project from before the classifications has none");
        assert!(!Project { classes: Classes::default(), ..project() }.write().contains("classes"), "nothing is written for no classes");
    }

    #[test]
    fn file_name_patterns_fit_with_stars_and_question_marks_whatever_the_capitals() {
        assert!(wildcard("structure*.ifc", "Structure_rev12.IFC"));
        assert!(wildcard("*_W_R??.ifc", "Aloysiuslocatie_W_R26.ifc"));
        assert!(wildcard("a*b*c", "aXXbYYc") && wildcard("*", "") && wildcard("", ""));
        assert!(!wildcard("structure*.ifc", "structure_rev12.rvt"));
        assert!(!wildcard("*_R??.ifc", "x_R2.ifc"));
        assert!(!wildcard("a?", "a"));
    }

    #[test]
    fn a_file_that_is_gone_is_stood_in_for_by_the_newest_one_that_fits_its_pattern() {
        let folder = std::env::temp_dir().join(format!("o3v-pattern-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, seconds: u64| {
            let file = std::fs::File::create(folder.join(name)).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + seconds)).unwrap();
        };
        write("structure_rev1.ifc", 0);
        write("structure_rev3.ifc", 200);
        write("structure_rev2.ifc", 100);
        write("architect_rev9.ifc", 900);
        assert_eq!(newest_match(&folder, "structure*.ifc"), Some(folder.join("structure_rev3.ifc")));
        assert_eq!(newest_match(&folder, "services*.ifc"), None);
        // the project names a revision that is gone: the newest that fits opens, a source without a pattern stays missing
        let named = |path: &str, pattern: &str| Source { path: path.into(), visible: true, moved: [0.0; 3], zero: [0.0; 3], turned: 0.0, discipline: String::new(), party: String::new(), pattern: pattern.into(), base: String::new(), metadata: Default::default() };
        let project = Project { version: 1, models: vec![named("structure_rev0.ifc", "structure*.ifc"), named("architect_rev0.ifc", ""), named("structure_rev1.ifc", "")], ..Project::default() };
        let (_, there, missing) = App::files(&folder.join("p.project.ifcx"), &project);
        assert_eq!(there, vec![folder.join("structure_rev3.ifc"), folder.join("structure_rev1.ifc")]);
        assert_eq!(missing, vec![folder.join("architect_rev0.ifc").to_string_lossy().into_owned()]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_source_is_named_from_the_projects_folder_where_it_can_be() {
        let folder = Path::new(if cfg!(windows) { r"C:\work\2321\project" } else { "/work/2321/project" });
        let at = |rest: &str| if cfg!(windows) { PathBuf::from(format!(r"C:\work\2321\{}", rest.replace('/', r"\"))) } else { PathBuf::from(format!("/work/2321/{rest}")) };
        assert_eq!(named(folder, &at("project/models/a.ifc")), "models/a.ifc");
        assert_eq!(named(folder, &at("structure/frame.rvt")), "../structure/frame.rvt");
        // and back
        assert_eq!(resolved(folder, "models/a.ifc"), at("project/models/a.ifc"));
        assert_eq!(resolved(folder, "../structure/frame.rvt"), at("structure/frame.rvt"));
        // another drive: in full
        #[cfg(windows)]
        {
            assert_eq!(named(folder, Path::new(r"D:\scans\site.e57")), "D:/scans/site.e57");
            assert_eq!(resolved(folder, "D:/scans/site.e57"), PathBuf::from("D:/scans/site.e57"));
        }
    }
}
