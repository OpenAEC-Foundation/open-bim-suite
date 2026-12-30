//! IFC5 / IFCX (`.ifcx`), buildingSMART's JSON format in development (`ifcx_alpha`), written from
//! its public schema (`schema/ifcx.tsp`) and the composition rules of its MIT-licensed reference
//! viewer (IFC5-development). A file is a list of nodes `{path, children, inherits, attributes}`;
//! nodes with the same path are layered (later wins, `null` removes a child, inherit or
//! attribute; a child taken out is left out, not drawn as a root of its own), `children` and `inherits` pull in other nodes (an occurrence inherits the children
//! and attributes of its type and material), and a path `a/b` adds to child `b` of `a`. Several
//! files compose the same way, the later stronger: local `imports` (a relative `.ifcx` next to the
//! file, or a name the `manifest.json` of a package gives a file; desktop only) go under the file,
//! and a file added to an open IFCX model goes on top of it.
//!
//! Every node with a `bsi::ifc::class` is a pickable element with its name, class, tree path and
//! attributes (`bsi::ifc::prop::*` without their prefix, its material, other namespaces as they
//! are); one layer per class, spaces, openings and virtual elements hidden as in IFC. What holds
//! it, its type, its material, its systems and its classes in other classifications are its facts,
//! as those of an IFC-SPF file (see [`super::ifc_facts`]). Meshes (`usd::usdgeom::mesh`: `points`,
//! `faceVertexIndices`, optional `faceVertexCounts`, `holeIndices` and `normals`) are placed with
//! the `usd::xformop` transforms of their node and its parents, coloured by the nearest
//! `bsi::ifc::presentation::diffuseColor` and `opacity` (or a glTF `baseColorFactor`, or the `openaec::appearance` IFCX Explorer writes), flat
//! shaded where the file gives no normals; `invisible` nodes are left out. Curves
//! (`usd::usdgeom::basiscurves`) are lines, point clouds (`points::array`, `points::base64`,
//! `pcd::base64`) are drawn as points. Metres, Z up. What lies far from zero, in national
//! coordinates, is drawn about a point near it, which is kept as the origin of the model: so it
//! stays as fine as the file has it. Imports from the web (the schema files on ifcx.dev) are not
//! read. What the suite keeps of a project beside its elements comes back with it
//! ([`crate::export::ifcx_beside`]).
//!
//! A file with a fault opens without what is wrong, and says so in the project's information
//! ([`notes`]). One that holds nothing to draw opens as an empty project that says what it does
//! hold, so it can be looked at, added to and saved; only where a fault may have cost the shapes
//! is it refused, with that fault. Reading is in [`read`], the composition in [`compose`], what is drawn in [`scene`].

mod compose;
mod notes;
mod read;
#[cfg(test)]
mod rules;
mod scene;

pub use notes::{dutch, CONTENTS, ROW};

use super::{Loaded, Loader, Phase, Progress, Source};
use crate::export::ifcx as names;
use crate::export::ifcx_beside as beside;
use crate::export::ifcx_keep::Packed;
use crate::model::ProjectData;
use compose::{Graph, Tree, MATERIAL};
use notes::Notes;
use read::{Attribute, File};
use scene::{Drawn, Scene};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

pub struct IfcxLoader;

impl Loader for IfcxLoader {
    fn name(&self) -> &'static str {
        "IFCX"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["ifcx"]
    }

    fn load(&self, source: &Source) -> Result<Vec<crate::model::Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }

    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        self.load_stack(std::slice::from_ref(source), progress)
    }

    fn composes(&self) -> bool {
        true
    }

    fn opens_empty(&self) -> bool {
        true
    }

    fn load_stack(&self, sources: &[Source], progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let mut stack = Stack { named: sources.iter().map(|source| source.name().to_lowercase()).collect(), ..Stack::default() };
        let mut text = None;
        for source in sources {
            // the text of the one file, to save into; several laid over each other are saved as one
            text = stack.read(source, sources.len() == 1)?;
        }
        progress.set(Phase::Convert);
        let mut loaded = convert(stack.files, stack.notes)?;
        loaded.project.source_text = text;
        Ok(loaded)
    }
}

/// Display metadata only where a source supplies non-empty text.
fn given(text: &Value) -> Option<String> {
    let text = text.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The files to lay over each other, each after the local files it imports.
#[derive(Default)]
struct Stack {
    files: Vec<(String, File)>,
    notes: Notes,
    /// The names of the files that were asked for: one that imports another finds it here.
    named: HashSet<String>,
    seen: HashSet<PathBuf>,
    /// The files whose imports are being read.
    open: Vec<PathBuf>,
    /// The files of the package in a folder, by the names it gives them.
    packages: HashMap<PathBuf, HashMap<String, PathBuf>>,
}

/// What an import names.
enum Import {
    /// The shared schema, which is known.
    Known,
    Web,
    File(PathBuf),
    Missing,
}

impl Stack {
    /// Reads a file after the local files it imports (they are layered under it); its text when
    /// it is to be kept.
    fn read(&mut self, source: &Source, keep: bool) -> Result<Option<Arc<Packed>>, String> {
        let key = source.path().map_or_else(|| source.name().into(), |path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf()));
        if self.open.contains(&key) {
            self.notes.say(&notes::IMPORT_CIRCLE, &source.name());
            return Ok(None);
        }
        if !self.seen.insert(key.clone()) {
            return Ok(None);
        }
        let data = source.read()?;
        let file = read::file(&data, &mut self.notes).map_err(|e| format!("IFCX: {} is {e}", source.name()))?;
        let text = if keep { Packed::of(&data) } else { None };
        drop(data);
        self.open.push(key);
        for uri in &file.imports {
            match self.import(source, uri) {
                Import::Known | Import::Web => {}
                Import::File(path) => {
                    if let Err(why) = self.read(&Source::File(path), false) {
                        self.notes.say(&notes::IMPORT_UNREAD, &why);
                    }
                }
                Import::Missing => self.notes.say(&notes::IMPORT_MISSING, uri),
            }
        }
        self.open.pop();
        self.files.push((source.name(), file));
        Ok(text)
    }

    /// What `uri` names in a file at `source`.
    fn import(&mut self, source: &Source, uri: &str) -> Import {
        if bim_library::schema::release_of(uri).is_some() {
            return Import::Known;
        }
        // (`file:///C:/x`, and `file:///home/x` where paths begin with a slash)
        let local = uri.strip_prefix("file://").map(|path| path.strip_prefix('/').filter(|path| path.get(1..2) == Some(":")).unwrap_or(path));
        if local.is_none() && uri.contains("://") {
            return Import::Web;
        }
        let named = uri.rsplit(['/', '\\']).next().unwrap_or(uri).to_lowercase();
        let Some(dir) = source.path().and_then(Path::parent) else {
            // (without a folder there is only what was opened together)
            return if self.named.contains(&named) { Import::Known } else { Import::Missing };
        };
        let written = local.unwrap_or(uri);
        for name in [written.to_string(), unescaped(written)] {
            if !name.to_ascii_lowercase().ends_with(".ifcx") || elsewhere(&name) {
                continue;
            }
            let path = dir.join(name);
            if path.is_file() {
                return Import::File(path);
            }
        }
        for dir in dir.ancestors().take(4) {
            if let Some(path) = self.package(dir).get(uri) {
                return Import::File(path.clone());
            }
        }
        if self.named.contains(&named) { Import::Known } else { Import::Missing }
    }

    /// The files of the package whose `manifest.json` stands in `dir`, by the names it gives them
    /// (as the packages of IFCX Explorer have it).
    fn package(&mut self, dir: &Path) -> &HashMap<String, PathBuf> {
        self.packages.entry(dir.to_path_buf()).or_insert_with(|| {
            let manifest = dir.join("manifest.json");
            // (a list of names: another file of this name may be of any size)
            let small = std::fs::metadata(&manifest).is_ok_and(|m| m.is_file() && m.len() < 16 << 20);
            let read = small.then(|| std::fs::read(&manifest).ok()).flatten().and_then(|text| serde_json::from_slice::<Value>(&text).ok());
            let files = read.as_ref().and_then(|manifest| manifest.get("files")?.as_array()).map(Vec::as_slice).unwrap_or_default();
            files
                .iter()
                .filter_map(|file| {
                    let path = Path::new(file.get("path")?.as_str()?);
                    // (what a package holds lies in it)
                    let inside = path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
                    let path = dir.join(path);
                    (inside && path.is_file()).then(|| Some((file.get("id")?.as_str()?.to_string(), path))).flatten()
                })
                .collect()
        })
    }
}

/// Whether a path is one on another computer, or no file at all (`\\server\share`, in any mix of
/// slashes): it is not asked for, as opening a file calls nobody.
fn elsewhere(path: &str) -> bool {
    path.chars().take(2).filter(|c| matches!(c, '/' | '\\')).count() == 2
}

/// An address with its `%20` as the characters they stand for.
fn unescaped(uri: &str) -> String {
    let mut bytes = Vec::with_capacity(uri.len());
    let mut rest = uri.as_bytes();
    while let [first, after @ ..] = rest {
        let code = after.first_chunk::<2>().filter(|_| *first == b'%').and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8(bytes).unwrap_or_else(|_| uri.to_string())
}

/// Whether a node with this attribute may hold a part of the project beside its elements: its
/// library, its drawing standard, the names of its spaces.
fn of_project(name: &str) -> bool {
    let heavy = [names::MODEL_ELEMENT, names::LEGACY_ELEMENT, names::SOURCE_WALL, crate::scene::members::SWEEP, crate::scene::members::SOURCE_TYPE];
    name == MATERIAL || bim_library::ifcx::owns(name) || (name.starts_with("openaec::") && !heavy.contains(&name) && !crate::export::ifcx_surface::owns(name))
}

/// Composes the files (the later stronger) and draws the tree.
fn convert(files: Vec<(String, File)>, mut notes: Notes) -> Result<Loaded, String> {
    let mut info = about(&files, &mut notes);
    let mut graph = Graph::default();
    // the drawings this viewer wrote (`o3v::` attributes), in file order, the later file winning
    let mut drawings: Vec<(Rc<str>, Vec<(Rc<str>, Rc<Value>)>)> = Vec::new();
    let mut drawing_of: HashMap<Rc<str>, usize> = HashMap::new();
    // the nodes that may hold a part of the project beside its elements, in the order the files
    // give them: a library lists its things in it, and tells types of one name apart by it
    // ("wall (2)"), which its elements are found by
    let mut kept: Vec<Rc<str>> = Vec::new();
    let mut held: HashSet<Rc<str>> = HashSet::new();
    // the highest number of a modelled element
    let mut highest = 0u64;
    let mut count = 0;
    for node in files.into_iter().flat_map(|(_, file)| file.nodes) {
        count += 1;
        let own: Vec<_> = node.attributes.iter().filter(|(key, _)| key.starts_with("o3v::") && !bim_library::ifcx::owns(key)).filter_map(|(key, value)| match value {
            Attribute::Value(value) => Some((key.clone(), value.clone())),
            Attribute::Shape(_) => None,
        }).collect();
        if !own.is_empty() {
            let at = *drawing_of.entry(node.path.clone()).or_insert_with(|| {
                drawings.push((node.path.clone(), Vec::new()));
                drawings.len() - 1
            });
            drawings[at].1.extend(own);
        }
        if node.attributes.iter().any(|(key, _)| of_project(key)) && held.insert(node.path.clone()) {
            kept.push(node.path.clone());
        }
        for (_, value) in node.attributes.iter().filter(|(key, _)| [names::MODEL_ELEMENT, names::LEGACY_ELEMENT].contains(&&**key)) {
            let said = value.value().map(|said| said.as_array().map_or(std::slice::from_ref(said), Vec::as_slice)).unwrap_or(&[]);
            highest = said.iter().filter_map(|element| element["id"].as_u64()).fold(highest, u64::max);
        }
        graph.lay(node, &mut notes);
    }
    drop(drawing_of);
    let tree = Tree::of(&graph, &mut notes);
    let roots = graph.roots();
    if roots.is_empty() && count > 0 {
        return Err(if graph.only_adds() {
            "IFCX: this file only adds to the nodes of another file; open it together with that file".into()
        } else {
            "IFCX: every node is held by another (a cycle); nothing to draw".into()
        });
    }
    // (a node that many hold is drawn as often as it is held; without end is a fault)
    let mut scene = Scene::new(&tree, 1_000_000 + 8 * count, &mut notes);
    // (what the file has beside its modelled elements names both by their numbers)
    scene.number_after(highest);
    // the point its coordinates are drawn from: as it says, else one near what lies far from zero.
    // (the views in a file are drawn about the zero it was written with)
    let said = kept.iter().find_map(|path| names::point(graph.flat(path)?.attributes.get(names::ANCHOR)?.value()?));
    let viewed = drawings.iter().any(|(_, own)| own.iter().any(|(key, _)| &**key != "o3v::layer"));
    let anchor = said.or_else(|| if viewed { None } else { scene.far(&roots) }).filter(|at| *at != glam::DVec3::ZERO);
    if let Some(anchor) = anchor {
        scene.draw_from(anchor);
        info.push(("IFCX world origin (metres)".into(), format!("{}, {}, {}", anchor.x, anchor.y, anchor.z)));
    }
    for root in roots {
        scene.draw(root);
    }
    let Drawn { layers, facts, elements, mut levels, level_paths, branches, containment, authored_paths, nodes: drawn_of, phased, walls, mut definitions, site_elevation } = scene.finish();
    info.insert(2, ("IFCX elements".into(), elements.to_string()));
    if let Some(height) = site_elevation {
        info.push((crate::document::SITE_REFERENCE_KEY.into(), format!("{height:.3}")));
    }
    // the library a modelled project's file holds: its materials and types come back under their
    // own key, before the elements made of them (a project of which nothing is drawn yet has them too)
    if !definitions.is_empty() || layers.is_empty() && !(levels.is_empty() && drawings.is_empty()) {
        let nodes: Vec<Value> = kept.iter().filter_map(|path| {
            let attributes = &graph.flat(path)?.attributes;
            // (its name and its class with what makes it one, not the shape or the elements)
            let own = attributes.iter().filter_map(|(key, value)| match value {
                Attribute::Value(value) if (of_project(key) && !key.starts_with("openaec::obs::")) || !(key.starts_with("openaec::") || key.starts_with("points::") || key.starts_with("pcd::")) => Some((key.to_string(), (**value).clone())),
                _ => None,
            });
            Some(json!({ "path": &**path, "attributes": own.collect::<Map<String, Value>>() }))
        }).collect();
        let nodes = json!({ "data": nodes });
        match bim_library::ifcx::read(&nodes) {
            Ok(library) if library != bim_library::Library::default() => definitions.insert(0, json!({ names::LIBRARY: library })),
            Ok(_) => {}
            Err(why) => notes.say(&notes::LIBRARY, &why.to_string()),
        }
        // and its drawing standard, as the nodes it is kept in
        if let Some(standards) = nodes["data"].as_array().and_then(|nodes| bim_library::drawing::held(nodes)) {
            definitions.push(json!({ names::STANDARDS: standards }));
        }
        // and the house style it follows
        if let Some(style) = bim_library::house::read(&nodes).ok().and_then(|styles| styles.into_iter().next()) {
            definitions.push(json!({ names::HOUSE: style }));
        }
    }
    // the names given to its spaces, its groups and assemblies, the numberings kept with it, what
    // is said of its systems of building services, its design options and variants, and whether
    // the files composed are those of a variant or of a design option of such a project (by path,
    // so the same file each time)
    for key in [names::ROOMS, names::GROUPS, names::NUMBERINGS, names::SYSTEMS, names::OPTIONS, names::OPTION_LAYER, names::VARIANT] {
        if let Some(value) = kept.iter().find_map(|path| graph.flat(path)?.attributes.get(key)?.value()) {
            definitions.push(json!({ key: value }));
        }
    }
    let components = kept.iter().filter_map(|path| graph.flat(path)?.attributes.get(names::COMPONENTS)?.value()).map(|record| Arc::new(record.clone())).collect();
    drop(tree);
    // what the project has beside its elements, of which it names some by the paths of their nodes
    let beside: Vec<(&'static str, Value)> = kept.iter().filter_map(|path| graph.flat(path)).flat_map(|node| {
        node.attributes.iter().filter_map(|(key, value)| Some((beside::own_name(key)?, value.value()?.clone())))
    }).collect();
    let (nodes, classes) = if layers.is_empty() { graph.count() } else { Default::default() };
    drop(graph);
    let mut project = ProjectData::default();
    let mut back = beside::Back::default();
    if !beside.is_empty() {
        let mut elements: HashMap<Rc<str>, Vec<u64>> = HashMap::new();
        let made_here = authored_paths.iter().map(|(id, path)| (Rc::from(path.as_str()), *id));
        for (path, id) in drawn_of.into_iter().chain(made_here) {
            elements.entry(path).or_default().push(id);
        }
        back = beside::put_back(beside, &elements, &mut project);
        back.wrong.iter().for_each(|name| notes.say(&notes::BESIDE, name));
    }
    // (levels and drawings alone are work too: a project of which no element is drawn yet opens)
    if layers.is_empty() && definitions.is_empty() && levels.is_empty() && drawings.is_empty() && back.structural.is_empty() && project.sheets.is_empty() && project.drafts.is_empty() {
        // (what is not there cannot be told from what was left out: then the file is refused)
        if notes.left_out() {
            let why: Vec<String> = notes.rows().map(|(_, said)| said).collect();
            return Err(format!("IFCX: no meshes found. {}", why.join(". ")));
        }
        info.push((notes::CONTENTS.into(), notes::contents(nodes, &classes)));
    }
    info.append(&mut project.info);
    info.extend(notes.rows());
    let drawings = drawings.into_iter().map(|(path, own)| {
        let own: Map<String, Value> = own.into_iter().map(|(key, value)| (key.to_string(), Rc::try_unwrap(value).unwrap_or_else(|shared| (*shared).clone()))).collect();
        (path.to_string(), Value::Object(own))
    }).collect();
    levels.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    levels.dedup();
    let project = ProjectData {
        info,
        levels,
        level_paths,
        level_branches: branches,
        spatial_containment: containment,
        drawings,
        authored_paths,
        phased,
        walls,
        components,
        elements: definitions,
        facts: facts.map(Arc::new),
        ..project
    };
    Ok(Loaded { structural: back.structural, origin: anchor, layers, views: back.views, project })
}

/// What the files say of themselves: their version, names, author and schema.
fn about(files: &[(String, File)], notes: &mut Notes) -> Vec<(String, String)> {
    let header = files.last().map(|(_, file)| &file.header).unwrap_or(&Value::Null);
    let mut info = vec![
        ("IFCX version".to_string(), given(&header["ifcxVersion"]).unwrap_or_default()),
        ("IFCX files".to_string(), files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ")),
    ];
    if let Some(id) = files.first().and_then(|(_, file)| given(&file.header["id"])) {
        info.push(("IFCX id".into(), id));
    }
    if let Some(author) = given(&header["author"]) {
        info.push(("IFCX author".into(), author));
    }
    // the release of the shared schema a file was written by; what it says is known, not read
    let mut releases: BTreeSet<String> = BTreeSet::new();
    let mut in_headers: BTreeSet<String> = BTreeSet::new();
    let mut remote = 0;
    for (name, file) in files {
        if let Some(version) = given(&file.header["ifcxVersion"]).filter(|version| !version.to_ascii_lowercase().starts_with("ifcx_alpha")) {
            notes.say(&notes::VERSION, &format!("{version} ({name})"));
        }
        let imported: BTreeSet<&str> = file.imports.iter().filter_map(|uri| bim_library::schema::release_of(uri)).collect();
        remote += file.imports.iter().filter(|uri| uri.contains("://") && !uri.starts_with("file:") && bim_library::schema::release_of(uri).is_none()).count();
        // some tools say it in the header alone; where both say it the imports count
        if let Some(said) = given(&file.header["openaecSchema"]).map(|v| v.trim_start_matches('v').to_string()).filter(|v| !v.is_empty()) {
            if !imported.is_empty() && !imported.contains(said.as_str()) {
                notes.say(&notes::SCHEMA, &format!("{said}, {} ({name})", imported.iter().copied().collect::<Vec<_>>().join(", ")));
            }
            in_headers.insert(said);
        }
        releases.extend(imported.into_iter().map(str::to_string));
    }
    if releases.is_empty() {
        releases = in_headers;
    }
    if !releases.is_empty() {
        info.push(("IFCX schema".into(), releases.into_iter().collect::<Vec<_>>().join(", ")));
    }
    if remote > 0 {
        info.push(("IFCX imports not read (web)".into(), remote.to_string()));
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pile of the library, 0.5 m of it above the level it is cut off at, placed by its type.
    pub(crate) const PILE: &str = r#"{
  "header": {"id": "pile", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "test", "timestamp": "2026-12-25"},
  "imports": [], "schemas": {},
  "data": [
    {"path": "/types/p", "children": {"body": "/types/p/3d"}, "attributes": {"bsi::ifc::class": {"code": "IfcPile"}}},
    {"path": "/types/p/3d", "children": {"paal": "/types/p/3d/paal", "paalkop": "/types/p/3d/paalkop", "streng": "/types/p/3d/streng"}},
    {"path": "/types/p/3d/paal", "attributes": {"usd::usdgeom::mesh": {"points": [[0,0,-5],[0.2,0,-5],[0,0,0]], "faceVertexIndices": [0,1,2]}}},
    {"path": "/types/p/3d/paalkop", "attributes": {"openaec::label": "Heipaal paalkop", "openaec::library::phase": {"demolished": "cut-off"},
      "usd::usdgeom::mesh": {"points": [[0,0,0],[0.2,0,0],[0,0,0.5]], "faceVertexIndices": [0,1,2]}}},
    {"path": "/types/p/3d/streng", "attributes": {"usd::usdgeom::mesh": {"points": [[0.1,0,-5],[0.11,0,-5],[0.1,0,0]], "faceVertexIndices": [0,1,2]}}},
    {"path": "/project", "children": {"P1": "/p1"}, "attributes": {"bsi::ifc::class": {"code": "IfcProject"}}},
    {"path": "/p1", "inherits": {"type": "/types/p"}, "attributes": {"bsi::ifc::prop::Name": "Paal 1"}}
  ]}"#;

    #[test]
    fn the_head_of_a_pile_is_there_when_it_is_driven_and_gone_once_it_is_cut_off() {
        use crate::document::phases::{PhaseLook, PhaseShow, ViewPhase, CUT_OFF, DRIVING};
        let read = |text: &str| crate::loaders::load_with(&Source::Bytes { name: "pile.ifcx".into(), data: std::sync::Arc::new(text.as_bytes().to_vec()) }, &Progress::default()).unwrap();
        let names = |model: &crate::model::Model| {
            let mut all: Vec<_> = model.project.phased.iter().map(|(id, said)| {
                let name = model.element_props(*id).into_iter().find(|(k, _)| k == "Name").unwrap().1;
                (name, said.made.clone().unwrap_or_default(), said.gone.clone())
            }).collect();
            all.sort();
            all
        };
        let model = read(PILE);
        let expected = [("Heipaal paalkop".to_string(), DRIVING.to_string(), Some(CUT_OFF.to_string())), ("Paal 1".to_string(), DRIVING.to_string(), None)];
        assert_eq!(names(&model), expected);
        // the shaft and its strand are the pile; the head is a part by itself
        let of = |class: &str| model.layers.iter().find(|l| l.name == class).unwrap().elements.len();
        assert_eq!((of("IfcPile"), of("IfcBuildingElementPart")), (1, 1));

        let mut doc = crate::document::Document::default();
        doc.set_phases(["Existing", "New"].map(String::from).to_vec());
        doc.add_pile_phase("Pile driving");
        assert_eq!(doc.phases(), ["Existing", "Pile driving", "New"]);
        let look = |doc: &crate::document::Document, model: &crate::model::Model, phase: &str| {
            let view = ViewPhase { phase: phase.into(), show: PhaseShow::After };
            let mut all: Vec<_> = model.project.phased.values().map(|said| (said.gone.is_some(), doc.phase_look(&view, said))).collect();
            all.sort_by_key(|(gone, _)| *gone);
            all.into_iter().map(|(_, look)| look).collect::<Vec<_>>()
        };
        assert_eq!(look(&doc, &model, "Existing"), [PhaseLook::Hidden, PhaseLook::Hidden]);
        assert_eq!(look(&doc, &model, "Pile driving"), [PhaseLook::Plain, PhaseLook::Plain]);
        assert_eq!(look(&doc, &model, "New"), [PhaseLook::Plain, PhaseLook::Hidden]);

        // written and read again, with the phases of the project
        let text = crate::export::ifcx::write_value(&model, &doc, "again.ifcx", false).to_string();
        let again = read(&text);
        assert_eq!(names(&again), expected);
        let mut back = crate::document::Document::default();
        back.recognise(&again);
        assert_eq!((back.phases(), back.phase_of_work(CUT_OFF)), (doc.phases(), Some("New")));
        assert_eq!(look(&back, &again, "New"), [PhaseLook::Plain, PhaseLook::Hidden]);

        // among other models the ids are others, the phases go along
        let both = crate::model::Model::combine(&[std::sync::Arc::new(read(PILE)), std::sync::Arc::new(read(PILE))]);
        assert_eq!(both.project.phased.len(), 4);
        assert!(both.project.phased.keys().all(|id| both.props.contains_key(id)));
    }
    use super::scene::{base64, floats};
    use crate::export::ifcx::modelled;
    use crate::model::Layer;

    /// The document model the OpenAEC programs share, which writes a file as it was.
    fn parse(source: &Source) -> Result<ifcx_core::IfcxDocument, String> {
        ifcx_core::parser::from_slice(&source.read()?).map_err(|e| e.to_string())
    }

    /// A building with a brick wall (a box 4 x 0.2 x 3 m moved 2 m along x, its material
    /// inherited, a hidden void child), a door that inherits its type's panel (a quad, moved 1 m up
    /// the wall), and a translucent room; the wall's node is given twice, the later one winning.
    /// Our own sample, written after the structure of the public IFC5 examples.
    const BASE: &str = r#"{
  "header": {"id": "test/base.ifcx", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "test@example.org", "timestamp": "2026-11-05"},
  "imports": [{"uri": "https://ifcx.dev/@standards.buildingsmart.org/ifc/core/ifc@v5a.ifcx"}],
  "schemas": {},
  "data": [
    {"path": "p1", "children": {"Site_Building": "b1"}, "attributes": {"bsi::ifc::class": {"code": "IfcProject", "uri": "https://example.org/IfcProject"}}},
    {"path": "b1", "children": {"Wall": "w1", "Door": "d1", "Room": "s1"}, "attributes": {"bsi::ifc::class": {"code": "IfcBuilding"}}},
    {"path": "w1", "children": {"Body": "w1-body", "Void": "w1-void"}, "inherits": {"material": "brick"},
     "attributes": {"bsi::ifc::class": {"code": "IfcWall"}, "bsi::ifc::prop::IsExternal": true,
                    "usd::xformop": {"transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[2,0,0,1]]}}},
    {"path": "w1-body", "attributes": {"usd::usdgeom::mesh": {
      "points": [[0,0,0],[4,0,0],[4,0.2,0],[0,0.2,0],[0,0,3],[4,0,3],[4,0.2,3],[0,0.2,3]],
      "faceVertexIndices": [0,2,1, 0,3,2, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7]}}},
    {"path": "w1-void", "attributes": {"usd::usdgeom::visibility": {"visibility": "invisible"},
      "usd::usdgeom::mesh": {"points": [[0,0,0],[1,0,0],[0,0,1]], "faceVertexIndices": [0,1,2]}}},
    {"path": "brick", "attributes": {"bsi::ifc::presentation::diffuseColor": [0.8, 0.4, 0.2], "bsi::ifc::material": {"code": "BRICK"}}},
    {"path": "door-type", "children": {"Panel": "panel"}, "attributes": {"bsi::ifc::class": {"code": "IfcDoor"}, "bsi::ifc::prop::TypeName": "D1"}},
    {"path": "panel", "attributes": {"bsi::ifc::presentation::diffuseColor": [0.4, 0.25, 0.1],
      "usd::usdgeom::mesh": {"points": [0,-0.01,0, 1,-0.01,0, 1,-0.01,2, 0,-0.01,2], "faceVertexCounts": [4], "faceVertexIndices": [0,1,2,3]}}},
    {"path": "d1", "inherits": {"type": "door-type"}, "attributes": {"bsi::ifc::prop::Name": "Front door",
      "usd::xformop": {"transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[3,0,0,1]]}}},
    {"path": "d1/Panel", "attributes": {"bsi::ifc::presentation::diffuseColor": [0, 0, 1]}},
    {"path": "s1", "children": {"Body": "s1-body"}, "attributes": {"bsi::ifc::class": {"code": "IfcSpace"},
      "bsi::ifc::presentation::diffuseColor": [0.6, 0.7, 0.8], "bsi::ifc::presentation::opacity": 0.3}},
    {"path": "s1-body", "attributes": {"usd::usdgeom::mesh": {"points": [[0,0,0],[4,0,0],[4,4,0]], "faceVertexIndices": [0,1,2]}}},
    {"path": "w1", "attributes": {"bsi::ifc::prop::IsExternal": false, "nlsfb::class": {"code": "21.21"}}}
  ]
}"#;

    /// An overlay: a fire rating on the wall, and the door taken out of the building.
    const OVERLAY: &str = r#"{
  "header": {"id": "test/overlay.ifcx", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "test@example.org", "timestamp": "2026-11-05"},
  "imports": [], "schemas": {},
  "data": [
    {"path": "w1", "attributes": {"bsi::ifc::prop::FireRating": "R60"}},
    {"path": "b1", "children": {"Door": null}}
  ]
}"#;

    fn bytes(name: &str, text: &str) -> Source {
        Source::Bytes { name: name.into(), data: Arc::new(text.as_bytes().to_vec()) }
    }

    #[test]
    fn source_header_presence_survives_a_shared_core_save() {
        for header in [None, Some(serde_json::json!({})), Some(serde_json::json!({"author": ""})),
            Some(serde_json::json!({"ifcxVersion": "ifcx_alpha", "foreignHeader": {"revision": 7}})),
            Some(serde_json::json!({"id": "urn:test", "author": "Ada", "ifcxVersion": "ifcx_alpha", "dataVersion": "1", "timestamp": ""}))] {
            let mut input: Value = serde_json::from_str(BASE).unwrap();
            match header {
                Some(header) => { input["header"] = header; }
                None => { input.as_object_mut().unwrap().remove("header"); }
            }
            let parsed = parse(&bytes("source.ifcx", &input.to_string())).unwrap();
            let opened = crate::loaders::load_with(&bytes("source.ifcx", &input.to_string()), &Progress::default()).unwrap();
            for (key, field) in [("IFCX id", "id"), ("IFCX author", "author")] {
                let expected = input["header"][field].as_str().map(str::trim).filter(|s| !s.is_empty());
                assert_eq!(opened.project.info.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()), expected);
            }
            let version = input["header"]["ifcxVersion"].as_str().unwrap_or("");
            assert_eq!(opened.project.info.iter().find(|(k, _)| k == "IFCX version").map(|(_, v)| v.as_str()), Some(version));
            let saved = ifcx_core::parser::to_string(&parsed).unwrap();
            let output: Value = serde_json::from_str(&saved).unwrap();
            assert_eq!(output.get("header"), input.get("header"));
            assert_eq!(output["data"], input["data"]);
            let reopened = parse(&bytes("saved.ifcx", &saved)).unwrap();
            let saved_again: Value = serde_json::from_str(&ifcx_core::parser::to_string(&reopened).unwrap()).unwrap();
            assert_eq!(saved_again, output);
            let back = crate::loaders::load_with(&bytes("saved.ifcx", &saved), &Progress::default()).unwrap();
            assert_eq!(back.triangle_count(), opened.triangle_count());
        }
    }

    fn layer<'a>(model: &'a crate::model::Model, name: &str) -> &'a Layer {
        model.layers.iter().find(|l| l.name == name).unwrap_or_else(|| panic!("no layer {name}"))
    }

    #[test]
    fn paths_that_begin_with_a_slash_are_names_of_their_own() {
        // as IFCX Explorer writes: a project holding an element by its full path, the element
        // with its mesh and a part of its own
        let file = r#"{"header":{"ifcxVersion":"ifcx_alpha"},"imports":[],"data":[
            {"path":"/project","children":{"wall":"/elements/a"},"attributes":{"bsi::ifc::class":{"code":"IfcProject"}}},
            {"path":"/elements/a","children":{"part-0":"/elements/b"},"attributes":{"bsi::ifc::class":{"code":"IfcWall"}}},
            {"path":"/elements/b","attributes":{"bsi::ifc::class":{"code":"IfcBuildingElementProxy"},"usd::usdgeom::mesh":{"points":[[0,0,0],[1,0,0],[0,1,0]],"faceVertexIndices":[0,1,2]}}}
        ]}"#;
        let model = crate::loaders::load_with(&bytes("explorer.ifcx", file), &Progress::default()).expect("IFCX with absolute paths");
        assert_eq!(model.layers.iter().map(|l| l.indices.len() / 3).sum::<usize>(), 1);
        // IFCX Explorer's description of an element under openaec::element: the mesh is drawn
        let described = file.replace(r#""bsi::ifc::class":{"code":"IfcBuildingElementProxy"}"#, r#""bsi::ifc::class":{"code":"IfcBuildingElementProxy"},"openaec::element":{"category":"Overige bouwdelen","role":"component"}"#);
        let model = crate::loaders::load_with(&bytes("described.ifcx", &described), &Progress::default()).expect("IFCX with a description");
        assert_eq!(model.layers.iter().map(|l| l.indices.len() / 3).sum::<usize>(), 1);
        assert!(!modelled(&serde_json::json!({"category": "Overige bouwdelen"})));
    }

    #[test]
    fn composes_classes_types_materials_and_transforms() {
        let model = crate::loaders::load_with(&bytes("base.IFCX", BASE), &Progress::default()).expect("IFCX");
        assert_eq!(model.format, "IFCX");
        let names: Vec<&str> = model.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["IfcDoor", "IfcWall", "Helpers: IfcSpace"]);
        // the wall: 12 triangles, moved 2 m, brick red from its material; the invisible void left out
        let wall = layer(&model, "IfcWall");
        assert_eq!(wall.triangle_count(), 12);
        assert_eq!(wall.color, [0.8, 0.4, 0.2].map(|v: f32| (v * 255.0).round() / 255.0));
        let xs = wall.positions.chunks_exact(3).map(|p| p[0]);
        assert!(xs.clone().all(|x| (2.0..=6.0).contains(&x)));
        // closed and facing out
        assert!(wall.solid_indices().len() == 36);
        let props = &model.props[&wall.elements[0].0];
        assert!(props.contains("\"Class\":\"IfcWall\"") && props.contains("\"Material\":\"BRICK\""), "{props}");
        assert!(props.contains("\"IsExternal\":\"false\"") && props.contains("\"nlsfb::class::code\":\"21.21\""), "{props}");
        assert!(props.contains("\"Path\":\"p1/Site_Building/Wall\"") && props.contains("\"Name\":\"Wall\""), "{props}");
        // the door: its type's panel, a quad of two triangles, 3 m along x, blue through `d1/Panel`
        let door = layer(&model, "IfcDoor");
        assert_eq!(door.triangle_count(), 2);
        assert_eq!(door.color, [0.0, 0.0, 1.0]);
        assert!(door.positions.chunks_exact(3).all(|p| (3.0..=4.0).contains(&p[0])));
        assert!(door.normals.chunks_exact(3).all(|n| n[1] < -0.99));
        let props = &model.props[&door.elements[0].0];
        assert!(props.contains("\"Name\":\"Front door\"") && props.contains("\"TypeName\":\"D1\""), "{props}");
        // the room starts hidden and translucent
        let room = layer(&model, "Helpers: IfcSpace");
        assert!(room.hidden);
        assert_eq!(room.colors.as_ref().unwrap()[0][3], 77);
        assert!(model.project.info.iter().any(|(k, v)| k == "IFCX imports not read (web)" && v == "1"));
    }

    #[test]
    fn the_release_of_the_schema_is_read_from_the_imports_or_else_from_the_header() {
        let said = |header: Option<&str>, import: Option<Value>| {
            let mut file: Value = serde_json::from_str(BASE).unwrap();
            if let Some(v) = header {
                file["header"]["openaecSchema"] = v.into();
            }
            file["imports"] = import.into_iter().collect();
            let model = crate::loaders::load_with(&bytes("house.ifcx", &file.to_string()), &Progress::default()).unwrap();
            model.project.info.iter().find(|(k, _)| k == "IFCX schema").map(|(_, v)| v.clone())
        };
        assert_eq!(said(None, None), None);
        assert_eq!(said(Some("v2026.52.0"), None).as_deref(), Some("2026.52.0"));
        assert_eq!(said(Some("v2026.52.0"), Some(bim_library::schema::import())).as_deref(), Some(bim_library::schema::RELEASE), "what it imports counts");
    }

    #[test]
    fn later_files_layer_over_earlier_ones() {
        let model = crate::loaders::load_stack(&[bytes("base.ifcx", BASE), bytes("overlay.ifcx", OVERLAY)], &Progress::default()).expect("IFCX stack");
        let names: Vec<&str> = model.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["IfcWall", "Helpers: IfcSpace"], "the overlay removes the door");
        let wall = layer(&model, "IfcWall");
        let props = &model.props[&wall.elements[0].0];
        assert!(props.contains("\"FireRating\":\"R60\""), "{props}");
        assert!(model.file_name().starts_with("base"));
        assert!(model.project.info.iter().any(|(k, v)| k == "IFCX files" && v == "base.ifcx, overlay.ifcx"));
        // the overlay alone is a whole file with nothing to draw: it opens and says what it holds
        let alone = crate::loaders::load_with(&bytes("overlay.ifcx", OVERLAY), &Progress::default()).expect("the overlay alone");
        assert!(alone.layers.is_empty() && alone.project.levels.is_empty());
        assert!(alone.project.info.iter().any(|(k, v)| k == CONTENTS && v == "Nothing to draw; nodes in the file: 2"), "{:?}", alone.project.info);
        assert!(!model.project.info.iter().any(|(k, _)| k == CONTENTS), "a model with shapes does not say so");
    }

    #[test]
    fn a_register_entry_of_docs_layers_over_the_model_and_its_element_carries_the_document() {
        let mut document = bim_docs::Document::new("0b5c1c0e-7a52-4f6e-9a55-3a1d6a0c9f01", "drawings/A-101.pdf");
        document.title = "Ground floor plan".into();
        document.link(bim_docs::ElementLink { key: "w1".into(), path: "w1".into(), name: "Wall".into(), model: "base.ifcx".into() });
        assert_eq!(bim_docs::register::SCHEMA, bim_library::schema::import()["uri"], "one release for the whole suite");
        // (the platform and its page do not know the library, and have the release as text)
        for writer in [include_str!("../../../bim-platform/src/project.rs"), include_str!("../../../../web/platform/src/schema.js")] {
            assert!(writer.contains(bim_library::schema::import()["uri"].as_str().unwrap()));
        }
        let entry = serde_json::to_string(&document.to_ifcx("test", "2026-11-17T09:00:00Z")).unwrap();
        let alone = crate::loaders::load_stack(&[bytes("base.ifcx", BASE)], &Progress::default()).expect("the model");
        let model = crate::loaders::load_stack(&[bytes("base.ifcx", BASE), bytes("entry.ifcx", &entry)], &Progress::default()).expect("the model with the entry over it");
        // the model is as it was: the document's own node is no element and draws nothing
        let shape = |m: &crate::model::Model| m.layers.iter().map(|l| (l.name.clone(), l.elements.len(), l.indices.len())).collect::<Vec<_>>();
        assert_eq!(shape(&model), shape(&alone));
        // and the wall says which document is about it
        let wall = layer(&model, "IfcWall");
        let props = &model.props[&wall.elements[0].0];
        for said in ["::name\":\"Ground floor plan\"", "::file\":\"drawings/A-101.pdf\"", "::status\":\"work\""] {
            assert!(props.contains(&format!("\"openaec::document::0b5c1c0e-7a52-4f6e-9a55-3a1d6a0c9f01{said}")), "{said} in {props}");
        }
    }

    #[test]
    fn reads_local_imports_under_the_file() {
        let dir = std::env::temp_dir().join(format!("o3v-ifcx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("base.ifcx"), BASE).unwrap();
        let overlay = OVERLAY.replace("\"imports\": []", "\"imports\": [{\"uri\": \"./base.ifcx\"}]");
        std::fs::write(dir.join("overlay.ifcx"), overlay).unwrap();
        let model = crate::loaders::load(&dir.join("overlay.ifcx")).expect("IFCX with a local import");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(model.layers.iter().any(|l| l.name == "IfcWall"));
        assert!(!model.layers.iter().any(|l| l.name == "IfcDoor"));
        assert!(model.props.values().any(|p| p.contains("R60")));
    }

    #[test]
    fn reads_point_clouds_and_survives_cycles() {
        let raw: Vec<u8> = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut encoded = String::new();
        for chunk in raw.chunks(3) {
            let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
            for k in 0..=chunk.len() {
                encoded.push(ALPHABET[(n >> (18 - 6 * k) & 63) as usize] as char);
            }
        }
        assert_eq!(floats(&base64(&encoded)), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let text = format!(r#"{{"header": {{"ifcxVersion": "ifcx_alpha"}}, "imports": [], "schemas": {{}}, "data": [
            {{"path": "scan", "children": {{"A": "a", "B": "b"}}, "attributes": {{"usd::xformop": {{"transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,10,1]]}}}}}},
            {{"path": "a", "attributes": {{"points::array": {{"positions": [[0,0,0],[1,0,0]], "colors": [[1,0,0],[0,1,0]]}}}}}},
            {{"path": "b", "attributes": {{"points::base64": {{"positions": "{encoded}"}}}}}},
            {{"path": "loop1", "children": {{"x": "loop2"}}}}, {{"path": "loop2", "children": {{"y": "loop1"}}}},
            {{"path": "self", "inherits": {{"me": "self"}}}}
        ]}}"#);
        let model = crate::loaders::load_with(&bytes("cloud.ifcx", &text), &Progress::default()).expect("IFCX points");
        assert_eq!(model.point_count(), 4);
        assert!((model.bounds.min[2] - 10.0).abs() < 1e-6 && (model.bounds.max[2] - 16.0).abs() < 1e-6, "{:?}", model.bounds);
        assert_eq!(model.layers[0].colors.as_ref().unwrap()[0], [255, 0, 0, 255]);
    }

    #[test]
    fn rejects_other_json() {
        let error = IfcxLoader.load(&bytes("x.ifcx", "{\"type\": \"FeatureCollection\"}")).unwrap_err();
        assert!(error.contains("not an IFCX file"), "{error}");
    }

    /// A building 1 m up with three storeys: one with an `Elevation` (which wins over its
    /// placement), one placed only (its composed Z counts, the building's metre included), and
    /// one named by its child name; a slab gives the file a mesh.
    const STOREYS: &str = r#"{
  "header": {"id": "test/storeys.ifcx", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "test@example.org", "timestamp": "2026-11-07"},
  "imports": [], "schemas": {},
  "data": [
    {"path": "b1", "children": {"Ground": "g", "First": "f", "Roof": "r"}, "attributes": {"bsi::ifc::class": {"code": "IfcBuilding"},
      "usd::xformop": {"transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,1,1]]}}},
    {"path": "g", "children": {"Slab": "slab"}, "attributes": {"bsi::ifc::class": {"code": "IfcBuildingStorey"}, "bsi::ifc::prop::Name": "00 Ground floor",
      "bsi::ifc::prop::Elevation": 0.0, "usd::xformop": {"transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,5,1]]}}},
    {"path": "f", "attributes": {"bsi::ifc::class": {"code": "IfcBuildingStorey"}, "bsi::ifc::prop::Name": "01 First floor",
      "usd::xformop": {"transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,3,1]]}}},
    {"path": "r", "attributes": {"bsi::ifc::class": {"code": "IfcBuildingStorey"}, "bsi::ifc::prop::Elevation": "7.5"}},
    {"path": "slab", "attributes": {"bsi::ifc::class": {"code": "IfcSlab"},
      "usd::usdgeom::mesh": {"points": [[0,0,0],[4,0,0],[4,4,0]], "faceVertexIndices": [0,1,2]}}}
  ]
}"#;

    #[test]
    fn a_project_with_only_levels_and_drawings_opens_again_with_them() {
        let mut document = crate::document::Document::default();
        document.add_level("Ground floor", 0.0).unwrap();
        document.add_level("First floor", 3.0).unwrap();
        let plan = document.add_plan(&document.levels()[0].path.clone()).unwrap();
        document.add_note(&plan, [1.0, 2.0], "Kitchen");
        let empty = crate::loaders::Model::new("begun.ifcx".into(), "IFCX", Vec::new());
        let text = String::from_utf8(crate::export::to_bytes(&empty, &document, "begun.ifcx").unwrap()).unwrap();
        let model = crate::loaders::load_with(&bytes("begun.ifcx", &text), &Progress::default()).expect("it opens");
        let again = crate::document::Document::from_model(&model);
        assert_eq!(again.levels().iter().map(|l| (l.name.as_str(), l.elevation)).collect::<Vec<_>>(), [("Ground floor", 0.0), ("First floor", 3.0)]);
        assert_eq!(again.view_notes(&again.plans()[0].path.clone()).unwrap()[0].text, "Kitchen");
        // a file that is cut off is refused, and does not open as an empty project
        let error = crate::loaders::load_with(&bytes("half.ifcx", &text[..text.len() / 2]), &Progress::default()).unwrap_err();
        assert!(error.contains("half.ifcx") || error.contains("IFCX"), "{error}");
    }

    #[test]
    fn reads_building_storeys_as_levels() {
        let model = crate::loaders::load_with(&bytes("storeys.ifcx", STOREYS), &Progress::default()).expect("IFCX");
        let levels: Vec<(&str, f32)> = model.project.levels.iter().map(|(n, z)| (n.as_str(), *z)).collect();
        assert_eq!(levels, [("00 Ground floor", 0.0), ("01 First floor", 4.0), ("Roof", 7.5)]);
    }

    /// A plate of 5 mm and a line on it, in national coordinates.
    const FAR: &str = r#"{
  "header": {"id": "far", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "test", "timestamp": "2026-12-26"},
  "imports": [], "schemas": {},
  "data": [
    {"path": "p", "children": {"Plate": "a", "Axis": "c"}, "attributes": {"bsi::ifc::class": {"code": "IfcProject"}}},
    {"path": "a", "attributes": {"bsi::ifc::class": {"code": "IfcPlate"}, "usd::usdgeom::mesh": {"points": [[155000.123, 463000.456, 1.5], [155000.128, 463000.456, 1.5], [155000.123, 463000.956, 1.5]], "faceVertexIndices": [0, 1, 2]}}},
    {"path": "c", "attributes": {"bsi::ifc::class": {"code": "IfcAnnotation"}, "usd::usdgeom::basiscurves": {"points": [[155000.123, 463000.456, 1.5], [155000.128, 463000.459, 1.5]]}}}
  ]}"#;

    #[test]
    fn what_lies_in_national_coordinates_keeps_its_millimetres() {
        let model = crate::loaders::load_with(&bytes("far.ifcx", FAR), &Progress::default()).unwrap();
        let plate = layer(&model, "IfcPlate");
        let width = plate.positions[3] - plate.positions[0];
        assert!((width - 0.005).abs() < 1e-5, "{width}");
        let axis = layer(&model, "IfcAnnotation");
        assert!((axis.positions[4] - axis.positions[1] - 0.003).abs() < 1e-5, "{:?}", axis.positions);
        // and it says where it is
        let anchor = model.origins[0].anchor.expect("an origin");
        assert_eq!(anchor, glam::DVec3::new(155_000.0, 463_000.0, 0.0));
        assert!((anchor.x + f64::from(plate.positions[0]) - 155_000.123).abs() < 1e-5);
        assert!(model.project.info.iter().any(|(key, value)| key == "IFCX world origin (metres)" && value == "155000, 463000, 0"), "{:?}", model.project.info);
        // near zero nothing changes
        let near = crate::loaders::load_with(&bytes("near.ifcx", &FAR.replace("155000.", "5000.").replace("463000.", "3000.")), &Progress::default()).unwrap();
        assert_eq!((near.origins[0].anchor, layer(&near, "IfcPlate").positions[0]), (None, 5000.123));
        // the zero of a project that stands there itself is kept
        let placed = FAR.replace("155000.", "0.").replace("463000.", "0.").replace(r#"{"code": "IfcProject"}"#, r#"{"code": "IfcProject"}, "usd::xformop": {"transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[155010.5,463020.25,2,1]]}"#);
        let model = crate::loaders::load_with(&bytes("placed.ifcx", &placed), &Progress::default()).unwrap();
        assert_eq!(model.origins[0].anchor, Some(glam::DVec3::new(155_010.5, 463_020.25, 2.0)));
        assert_eq!(layer(&model, "IfcPlate").positions[..3], [0.123, 0.456, 1.5]);
    }

    #[test]
    fn two_files_in_national_coordinates_lie_as_they_do_in_the_world() {
        let read = |text: &str| std::sync::Arc::new(crate::loaders::load_with(&bytes("far.ifcx", text), &Progress::default()).unwrap());
        let (one, two) = (read(FAR), read(&FAR.replace("155000.", "155100.")));
        let both = crate::model::Model::combine(&[one, two]);
        let plates: Vec<f32> = both.layers.iter().filter(|l| l.name.ends_with("IfcPlate")).map(|l| l.positions[0]).collect();
        assert_eq!(plates.len(), 2);
        assert!((plates[1] - plates[0] - 100.0).abs() < 1e-3, "{plates:?}");
        // the curves of the second are its own elements too
        let of: Vec<u64> = both.layers.iter().filter(|l| l.name.ends_with("IfcAnnotation")).map(|l| l.line_elements[0].0).collect();
        assert!(of[0] != of[1] && both.element_props(of[1]).iter().any(|(key, value)| key == "Class" && value == "IfcAnnotation"), "{of:?}");
    }

    #[test]
    fn curves_have_the_colours_of_their_points() {
        let run = crate::export::ifcx::COLOUR_RUNS;
        let text = FAR.replace("463000.459, 1.5]]", &format!("463000.459, 1.5]], \"{run}\": [[1, 255, 0, 0, 255], [1, 0, 0, 255, 255]]"));
        let model = crate::loaders::load_with(&bytes("far.ifcx", &text), &Progress::default()).unwrap();
        assert_eq!(layer(&model, "IfcAnnotation").colors.as_deref(), Some(&[[255, 0, 0, 255], [0, 0, 255, 255]][..]));
    }

    #[test]
    fn the_documents_ifcx_levels_read_back_as_the_same_levels() {
        let mut model = crate::model::Model::new("house.rvt".into(), "Revit", Vec::new());
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        let mut document = crate::document::Document::from_model(&model);
        document.add_level("Roof", 6.25).unwrap();
        // the levels under a building, with a slab for a mesh
        let mut data = document.ifcx_nodes();
        let children: serde_json::Map<String, Value> =
            document.levels().iter().map(|l| (l.name.clone(), Value::from(l.path.clone()))).collect();
        data.push(serde_json::json!({"path": "b1", "children": children, "attributes": {"bsi::ifc::class": {"code": "IfcBuilding"}}}));
        data.push(serde_json::json!({"path": "slab", "attributes": {"bsi::ifc::class": {"code": "IfcSlab"},
            "usd::usdgeom::mesh": {"points": [[0,0,0],[4,0,0],[4,4,0]], "faceVertexIndices": [0,1,2]}}}));
        let file = serde_json::json!({
            "header": {"id": "test/document.ifcx", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "test@example.org", "timestamp": "2026-11-07"},
            "imports": [], "schemas": {}, "data": data,
        });
        let loaded = crate::loaders::load_with(&bytes("document.ifcx", &file.to_string()), &Progress::default()).expect("IFCX");
        let again = crate::document::Document::from_model(&loaded);
        let read: Vec<(&str, f64)> = again.levels().iter().map(|l| (l.name.as_str(), l.elevation)).collect();
        assert_eq!(read, [("00", 0.0), ("01", 3.0), ("Roof", 6.25)]);
    }
}
