//! Taking over a wall, a beam or a column of an opened file as an editable element, in the
//! Modeller.
//!
//! A beam, a column or a brace (IfcBeam, IfcColumn, IfcMember, or the structural categories of a
//! file) becomes an editable member made out of its mesh ([`member_from_mesh`]): its axis along
//! its longest way (upright for a column), its profile the steel profile its type names (HEA
//! 200, IPE 300, ...) else the rectangle of its section. It is taken over only when the member
//! made is what the mesh is: the same volume (to 2 %) and reaching as far (to 5 mm) every way;
//! else it stays the file's.
//!
//! A wall the file defines well enough ([`SourceWall`]: straight, with a thickness, a height, and
//! doors and windows whose extent can be told) has grips when it is selected in the Modeller, as a
//! modelled wall has. A press on one takes the wall over:
//! - an editable wall with the file's axis, base, height, thickness and openings is modelled in
//!   its place, on the level of the same name;
//! - the file's mesh of it leaves the scene;
//! - the drag goes on with the new wall.
//!
//! The rest of the file stays as it is: meshes, taken over one wall at a time as they are touched.
//! In the Viewer, a wall of a file has no grips.
//!
//! The first wall taken over makes the project an IFCX document, named after the file with the
//! extension `.ifcx`, in the file's folder. The title shows that name, and Save as writes it
//! there: the file's meshes, without the walls taken over, and the modelled elements with their
//! definitions.
//!
//! The file's location line is the axis, with the wall centred on it, as the mesher draws a wall.
//! Where the wall's own mesh is as thick as its type but lies beside that line (by more than a
//! millimetre), the axis moves to the middle of the mesh (to a tenth of a millimetre, as the mesh
//! is in single precision), so the editable wall stands where the wall was drawn.

use crate::ext::modeller::*;
use crate::app::{App, ModelEntry};
use crate::model::Model;
use crate::selection::Pickable;
use bim_core::element::PlanarForm;
use bim_core::{Element, ElementId, LinearDef, PlanarDef, ProfileDef, Shape};
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// A wall's mesh moves its axis only when it is this close to its type's thickness (metres).
const THICKNESS_TOLERANCE: f64 = 0.005;
/// The axis moves to the middle of the mesh when that lies farther from it than this (metres).
const OFF_AXIS: f64 = 0.001;

pub use crate::scene::pick::across_mesh;

/// The classes and file categories of members: what a beam, a column or a brace of a file is.
fn is_member(class: &str) -> Option<bool> {
    let c = class.trim().to_ascii_lowercase();
    // Some(true): upright (a column)
    match c.as_str() {
        "ifccolumn" | "ifccolumnstandardcase" | "structural columns" | "columns" => Some(true),
        "ifcbeam" | "ifcbeamstandardcase" | "ifcmember" | "ifcmemberstandardcase" | "structural framing" => Some(false),
        _ => None,
    }
}

/// The steel profile a type or name names: its designation (HEA 200, IPE 300) as the library's
/// table has it.
pub fn named_profile(names: &[String]) -> Option<ProfileDef> {
    for name in names {
        let upper = name.to_ascii_uppercase();
        let words: Vec<&str> = upper.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
        for pair in words.windows(2) {
            if pair[0].chars().all(|c| c.is_ascii_alphabetic()) && pair[1].chars().all(|c| c.is_ascii_digit()) {
                if let Some(p) = ProfileDef::steel(&format!("{} {}", pair[0], pair[1])) {
                    return Some(p);
                }
            }
        }
        // written together: HEA200
        for word in &words {
            let split = word.find(|c: char| c.is_ascii_digit());
            if let Some(i) = split.filter(|&i| i > 0) {
                if let Some(p) = ProfileDef::steel(&format!("{} {}", &word[..i], &word[i..])) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// The member element `id` of `model` is, made out of its mesh: its axis along its longest way
/// (upright when `upright`), from end to end of the mesh; its profile `named` where its type names
/// one, else the rectangle of its section. None when the member made is not what the mesh is:
/// another volume (by more than 2 %, where the mesh is closed) or reaching farther or less far
/// (by more than 5 mm) any way.
pub fn member_from_mesh(model: &Model, id: u64, upright: bool, named: Option<ProfileDef>) -> Option<LinearDef> {
    let mut points: Vec<DVec3> = Vec::new();
    let mut triangles: Vec<[DVec3; 3]> = Vec::new();
    for (layer, first, count) in model.element_ranges(id) {
        let layer = &model.layers[layer];
        let at = |i: u32| layer.positions.get(3 * i as usize..3 * i as usize + 3).map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64));
        for t in layer.indices.get(first as usize..(first + count) as usize)?.chunks_exact(3) {
            let corners = [at(t[0])?, at(t[1])?, at(t[2])?];
            points.extend(corners);
            triangles.push(corners);
        }
    }
    if points.len() < 6 {
        return None;
    }
    // each corner once, however many triangles share it
    let mut seen = std::collections::HashSet::new();
    points.retain(|p| seen.insert((*p * 1e5).round().as_i64vec3().to_array()));
    let mean = points.iter().copied().sum::<DVec3>() / points.len() as f64;
    // its way: upright, else the way its points spread most (by their covariance, in plan for a
    // beam that lies near level)
    let way = if upright {
        DVec3::Z
    } else {
        let mut c = [[0.0f64; 3]; 3];
        for p in &points {
            let d = (*p - mean).to_array();
            for i in 0..3 {
                for j in 0..3 {
                    c[i][j] += d[i] * d[j];
                }
            }
        }
        let mut v = DVec3::new(1.0, 0.7, 0.3);
        for _ in 0..60 {
            let next = DVec3::new(c[0][0] * v.x + c[0][1] * v.y + c[0][2] * v.z, c[1][0] * v.x + c[1][1] * v.y + c[1][2] * v.z, c[2][0] * v.x + c[2][1] * v.y + c[2][2] * v.z);
            v = next.try_normalize()?;
        }
        // a way within a hair of an axis or of level lies on it
        let v = DVec3::new(if v.x.abs() < 1e-5 { 0.0 } else { v.x }, if v.y.abs() < 1e-5 { 0.0 } else { v.y }, if v.z.abs() < 1e-5 { 0.0 } else { v.z }).normalize();
        // pointing the way its numbers grow, so a beam runs from its lower end
        if v.x + v.y * 1e-3 + v.z * 1e-6 < 0.0 { -v } else { v }
    };
    // its ends, and the middle of its section
    let along: Vec<f64> = points.iter().map(|p| (*p - mean).dot(way)).collect();
    let (t0, t1) = along.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
    let frame = bim_core::element::linear_axes(&LinearDef { start: mean, end: mean + way, profile: ProfileDef::Rectangle { width: 1.0, height: 1.0 }, roll: 0.0, role: Default::default() }).ok()?.0;
    let across: Vec<DVec2> = points.iter().map(|p| DVec2::new((*p - mean).dot(frame.x), (*p - mean).dot(frame.y))).collect();
    let (lo, hi) = across.iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
    let middle = (lo + hi) / 2.0;
    let centre = mean + frame.x * middle.x + frame.y * middle.y;
    let round = |p: DVec3| (p / 1e-4).round() * 1e-4;
    let (start, end) = (round(centre + way * t0), round(centre + way * t1));
    let size = hi - lo;
    let rectangle = ProfileDef::Rectangle { width: (size.x / 1e-4).round() * 1e-4, height: (size.y / 1e-4).round() * 1e-4 };
    // the mesh's volume, where it is closed, and where it reaches
    let closed = {
        let mut edges: std::collections::HashMap<([i64; 3], [i64; 3]), i32> = std::collections::HashMap::new();
        let key = |p: DVec3| (p * 1e4).round().as_i64vec3().to_array();
        for t in &triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (key(a), key(b));
                *edges.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
            }
        }
        !edges.is_empty() && edges.values().all(|&n| n == 2)
    };
    let volume = triangles.iter().map(|[a, b, c]| (*a - mean).dot((*b - mean).cross(*c - mean))).sum::<f64>().abs() / 6.0;
    let (mlo, mhi) = points.iter().fold((DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    // the named profile turned either way, else the rectangle: the first the kernel makes as the mesh is
    let grid = bim_core::TileGrid::default();
    let candidates = named.into_iter().flat_map(|p| [(p.clone(), 0.0), (p, std::f64::consts::FRAC_PI_2)]).chain(std::iter::once((rectangle, 0.0)));
    for (profile, roll) in candidates {
        let member = LinearDef { start, end, profile, roll, role: Default::default() };
        let mut alone = bim_core::Model::new(grid);
        let Ok(made) = alone.add(Element::in_project(&grid, "", None, Shape::Linear(member.clone()))) else { continue };
        let Ok(parts) = alone.evaluate(made) else { continue };
        let solid_volume: f64 = parts.iter().map(|p| p.solid.volume()).sum();
        let (mut slo, mut shi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        for part in &parts {
            let (a, b) = part.solid.bounds();
            let origin = grid.origin(part.tile);
            slo = slo.min(a + origin);
            shi = shi.max(b + origin);
        }
        let same_volume = !closed || (solid_volume - volume).abs() <= volume * 0.02;
        if same_volume && slo.abs_diff_eq(mlo, 0.005) && shi.abs_diff_eq(mhi, 0.005) {
            return Some(member);
        }
    }
    None
}

/// A selected wall of an opened file, as it would be taken over.
pub struct Source {
    /// Its entry in `App::models`; `None` while the scene is that file alone.
    entry: Option<usize>,
    /// Its id in that file.
    id: u64,
    /// The editable element it becomes (scene coordinates): a wall, or a member.
    pub shape: Shape,
    /// The name of its base level.
    level: Option<String>,
    /// What the new wall is named after: its type, as the file names it, else "Wall".
    name: String,
    /// Its type's layers, from the exterior in, and whether that exterior is on its left (see
    /// `modeller::file_types`).
    layers: Vec<crate::model::SourceLayer>,
    exterior_left: bool,
}

#[easy_ext::ext(TakeOverExt)]
pub impl App {
    /// Read the dimensions of a straight wall without consuming its reference.
    fn reference_wall_shape(&self) -> Option<Shape> {
        let [Pickable::Element(id)] = self.sel.items()[..] else { return None };
        let scene = self.model.as_ref()?;
        let ranges = scene.element_ranges(id);
        let wall = |s: &str| s.split('/').next_back().unwrap_or("").trim().to_ascii_lowercase();
        let is_wall = |s: &str| matches!(wall(s).as_str(), "wall" | "walls" | "ifcwall" | "ifcwallstandardcase") || wall(s).starts_with("a-wall-");
        if !scene.element_props(id).iter().any(|(k,v)| matches!(k.as_str(), "class" | "IfcType" | "IfcClass" | "category" | "SourceLayer") && is_wall(v))
            && !ranges.iter().any(|r| is_wall(&scene.layers[r.0].name)) { return None; }
        let mut points = Vec::new();
        let mut longest = DVec2::ZERO;
        for (i, start, count) in ranges {
            let l = &scene.layers[i];
            for tri in l.indices[start as usize..(start + count) as usize].chunks_exact(3) {
                let vs = [0,1,2].map(|j| glam::Vec3::from_slice(&l.positions[3*tri[j] as usize..]).as_dvec3());
                points.extend(vs);
                // Ignore diagonals of cap triangles when finding the wall direction.
                if (vs[1].z-vs[0].z).abs().max((vs[2].z-vs[0].z).abs()) < 1e-5 { continue; }
                for j in 0..3 {
                    let edge = vs[(j+1)%3] - vs[j];
                    if edge.z.abs() < 1e-5 && edge.truncate().length_squared() > longest.length_squared() {
                        longest = edge.truncate();
                    }
                }
            }
        }
        let u = longest.try_normalize()?;
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for v in points {
            let p = DVec3::new(u.dot(v.truncate()),u.perp_dot(v.truncate()),v.z);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let size = hi-lo;
        if size.y < 0.001 || size.y >= size.x || size.z <= 0. {return None;}
        let mm = |x: f64| (x*10000.).round()/10000.;
        Some(Shape::Planar(PlanarDef {
            form: PlanarForm::Wall {start: DVec2::ZERO, end: size.x*u, base: mm(lo.z), height: mm(size.z)},
            thickness: mm(size.y), openings: vec![], build_up: None,
        }))
    }

    /// The selected wall of an opened file that a grip would take over: in the Modeller, selected
    /// alone, outside edit mode and with no tool on.
    fn source_gripped(&self) -> Option<Source> {
        if !self.modeller.in_modeller || self.modeller.edit.is_some() || self.modeller.tool.is_some() || self.measure.tool.is_some() || self.plane_picking {
            return None;
        }
        let [Pickable::Element(shown)] = self.sel.items()[..] else { return None };
        let scene = self.model.as_ref()?;
        let (entry, id, file) = if self.models.is_empty() {
            (None, shown, scene.clone())
        } else {
            let key = scene.element_key(shown);
            let entry = self.models.get(key.model as usize)?;
            if Some(entry.model.id) == self.modeller.shown {
                return None;
            }
            (Some(key.model as usize), key.source, entry.model.clone())
        };
        let Some(w) = file.project.walls.get(&id) else {
            // a beam, a column or a brace: made out of its mesh, when it is what the mesh is
            let props = scene.element_props(shown);
            let said = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone()).filter(|v| !v.trim().is_empty());
            let class = said("IfcType").or_else(|| said("category")).or_else(|| scene.layers.get(scene.element_ranges(shown).first()?.0).map(|l| l.name.clone()))?;
            let upright = is_member(&class)?;
            let names: Vec<String> = ["type", "ObjectType", "Type", "Name", "family"].iter().filter_map(|k| said(k)).collect();
            let member = member_from_mesh(scene, shown, upright, named_profile(&names))?;
            let name = said("type").unwrap_or_else(|| if upright { "Column".into() } else { "Beam".into() });
            return Some(Source { entry, id, shape: Shape::Linear(member), level: said("level"), name, layers: Vec::new(), exterior_left: false });
        };
        // the axis moves onto the middle of the wall's mesh when that lies beside it
        let (mut start, mut end) = (w.start, w.end);
        if let Some((lo, hi)) = across_mesh(scene, shown, w.start, w.end) {
            // the mesh is f32: its middle to a tenth of a millimetre
            let middle = ((lo + hi) / 2.0 / 1e-4).round() * 1e-4;
            if ((hi - lo) - w.thickness).abs() <= THICKNESS_TOLERANCE && middle.abs() > OFF_AXIS {
                let left = (w.end - w.start).normalize().perp();
                start += left * middle;
                end += left * middle;
            }
        }
        let wall = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None });
        let name = scene.element_props(shown).into_iter().find(|(k, _)| k == "type").map(|(_, v)| v).filter(|v| !v.is_empty()).unwrap_or_else(|| "Wall".into());
        Some(Source { entry, id, shape: wall, level: w.level.clone(), name, layers: w.layers.clone(), exterior_left: w.exterior_left })
    }

    /// Shows every opened file a wall was taken over from without the walls `taken` names (the
    /// file, the wall), and keeps `taken` as what is taken over now. A file whose walls are all
    /// back is shown as it was opened. The scene is put together again by the next
    /// [`App::show_modelled`].
    fn show_files_without_impl(&mut self, taken: Arc<Vec<(u64, u64)>>) {
        self.show_file_edits(taken, self.modeller.mesh_changes.clone());
    }

    fn show_file_edits_impl(&mut self, taken: Arc<Vec<(u64, u64)>>, changes: super::mesh_edit::Changes) {
        if *taken != *self.modeller.taken || *changes != *self.modeller.mesh_changes {
            let files: Vec<(u64, Arc<Model>, u64)> = self.modeller.files.iter().map(|(id, (original, shown))| (*id, original.clone(), *shown)).collect();
            for (id, original, shown) in files {
                let gone = |list: &[(u64, u64)]| list.iter().filter(|t| t.0 == id).map(|t| t.1).collect::<std::collections::HashSet<u64>>();
                let ids = gone(&taken);
                let edited = changes.keys().any(|k| k.0 == id);
                let before = self.modeller.mesh_changes.keys().any(|k| k.0 == id);
                let Some(k) = self.models.iter().position(|e| e.model.id == shown) else { continue };
                if !edited && !before && ids == gone(&self.modeller.taken) { continue; }
                let model = if ids.is_empty() && !edited {
                    original.clone()
                } else {
                    let mut file = original.without_elements(&ids);
                    if edited { super::mesh_edit::apply(&mut file, id, &changes); }
                    Arc::new(file)
                };
                self.modeller.files.insert(id, (original, model.id));
                let file = std::mem::replace(&mut self.models[k], ModelEntry::new(model, 0));
                // its layers keep their switches by name (a layer that emptied is gone), and it
                // stays where it was placed
                let switched: std::collections::HashMap<&str, bool> = file.model.layers.iter().map(|l| l.name.as_str()).zip(file.layer_visibility.iter().copied()).collect();
                let entry = &mut self.models[k];
                (entry.visible, entry.placed) = (file.visible, file.placed);
                (entry.discipline, entry.party) = (file.discipline, file.party);
                for (layer, shown) in entry.model.layers.iter().zip(entry.layer_visibility.iter_mut()) {
                    if let Some(&s) = switched.get(layer.name.as_str()) {
                        *shown = s;
                    }
                }
            }
        }
        self.modeller.taken = taken;
        self.modeller.mesh_changes = changes;
    }

    /// Takes wall `source` over: models it, takes the file's mesh of it out of the scene and
    /// selects the new wall, which it returns. When the kernel cannot make the wall, nothing
    /// changes and the banner says why.
    fn take_over(&mut self, source: Source) -> Option<ElementId> {
        let grid = self.modeller.model.grid;
        let shape = match source.shape {
            // the file's layers as a wall type of the library; its exterior comes on the right
            Shape::Planar(mut wall) => {
                if let Some(build_up) = crate::file_types::file_build_up(&mut self.library, &source.name, wall.total_thickness(), &source.layers) {
                    if source.exterior_left {
                        wall = crate::file_types::turned_round(wall);
                    }
                    wall = wall.with_build_up(Some(build_up));
                }
                Shape::Planar(wall)
            }
            other => other,
        };
        // the kernel must make the wall before anything changes
        if let Err(refusal) = bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, shape.clone())) {
            self.modeller.refusal = Some(refusal);
            return None;
        }
        if self.models.is_empty() {
            self.models.push(ModelEntry::new(self.model.clone()?, 0));
        }
        let k = source.entry.unwrap_or(0);
        // the file as it was opened: kept, so the wall can come back when the step is taken back
        let shown = self.models[k].model.clone();
        let original = self.modeller.files.iter().find(|(_, (_, now))| *now == shown.id).map_or(shown.id, |(id, _)| *id);
        self.modeller.files.entry(original).or_insert((shown.clone(), shown.id));
        let before = self.modeller.taken.clone();
        let mut taken = (*before).clone();
        taken.push((original, source.id));
        self.show_files_without(Arc::new(taken));
        let first = self.modeller.project_file.is_none();
        if first {
            self.modeller.project_file = Some(shown.path.with_extension("ifcx"));
        }
        let level = source.level.and_then(|name| self.document.levels().iter().find(|l| l.name == name).map(|l| l.path.clone()));
        match self.add_element(&source.name, level, shape) {
            Ok(id) => {
                self.select_modelled(id);
                Some(id)
            }
            Err(refusal) => {
                // not expected after the check above; put the file back as it was
                self.show_files_without(before);
                if first {
                    self.modeller.project_file = None;
                }
                self.modeller.refusal = Some(refusal);
                self.show_modelled();
                None
            }
        }
    }
}

/// The triangles of a box from `lo` to `hi`, as a layer of element `id`.
pub fn boxed(id: u64, lo: [f32; 3], hi: [f32; 3]) -> crate::model::Layer {
    let c = |i: usize| [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }];
    let positions: Vec<f32> = (0..8).flat_map(c).collect();
    let indices = vec![0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5, 7, 1, 7, 3];
    crate::model::Layer { name: "Walls".into(), positions, indices, elements: vec![(id, 0, 36)], props: vec![(id, r#"{"type":"Basic 300"}"#.into())], ..crate::model::Layer::default() }
}

/// A file with two walls: 7, from (0, 0) to (6, 0) with a door, drawn with its location line
/// on its outer face (its mesh 0.3 thick to the left of the line), which the Modeller can take
/// over; and 8, along y, which it cannot (no definition, as a curved wall has none).
pub fn house() -> Arc<Model> {
    let mut model = Model::new(std::path::PathBuf::from("C:/work/house.rvt"), "Source", vec![boxed(7, [0.0, 0.0, 0.0], [6.0, 0.3, 3.0]), boxed(8, [0.0, 0.3, 0.0], [0.3, 4.0, 3.0])]);
    model.project.levels = vec![("Level 0".into(), 0.0)];
    let door = bim_core::Opening { along: 1.0, sill: 0.0, width: 0.9, height: 2.1, framing: None };
    let wall = crate::model::SourceWall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0, thickness: 0.3, openings: vec![door], level: Some("Level 0".into()), layers: Vec::new(), exterior_left: false };
    model.project.walls.insert(7, wall);
    Arc::new(model)
}
