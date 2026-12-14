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

pub(crate) use crate::scene::pick::across_mesh;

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
pub(super) fn named_profile(names: &[String]) -> Option<ProfileDef> {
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
pub(crate) fn member_from_mesh(model: &Model, id: u64, upright: bool, named: Option<ProfileDef>) -> Option<LinearDef> {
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
pub(in crate::app) struct Source {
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

impl App {
    /// Read the dimensions of a straight wall without consuming its reference.
    pub(super) fn reference_wall_shape(&self) -> Option<Shape> {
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
    pub(in crate::app) fn source_gripped(&self) -> Option<Source> {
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
    pub(in crate::app) fn show_files_without(&mut self, taken: Arc<Vec<(u64, u64)>>) {
        self.show_file_edits(taken, self.modeller.mesh_changes.clone());
    }

    pub(in crate::app) fn show_file_edits(&mut self, taken: Arc<Vec<(u64, u64)>>, changes: super::mesh_edit::Changes) {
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
    pub(in crate::app) fn take_over(&mut self, source: Source) -> Option<ElementId> {
        let grid = self.modeller.model.grid;
        let shape = match source.shape {
            // the file's layers as a wall type of the library; its exterior comes on the right
            Shape::Planar(mut wall) => {
                if let Some(build_up) = crate::app::modeller::file_types::file_build_up(&mut self.library, &source.name, wall.total_thickness(), &source.layers) {
                    if source.exterior_left {
                        wall = crate::app::modeller::file_types::turned_round(wall);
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

#[cfg(test)]
/// The triangles of a box from `lo` to `hi`, as a layer of element `id`.
fn boxed(id: u64, lo: [f32; 3], hi: [f32; 3]) -> crate::model::Layer {
    let c = |i: usize| [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }];
    let positions: Vec<f32> = (0..8).flat_map(c).collect();
    let indices = vec![0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5, 7, 1, 7, 3];
    crate::model::Layer { name: "Walls".into(), positions, indices, elements: vec![(id, 0, 36)], props: vec![(id, r#"{"type":"Basic 300"}"#.into())], ..crate::model::Layer::default() }
}

#[cfg(test)]
/// A file with two walls: 7, from (0, 0) to (6, 0) with a door, drawn with its location line
/// on its outer face (its mesh 0.3 thick to the left of the line), which the Modeller can take
/// over; and 8, along y, which it cannot (no definition, as a curved wall has none).
pub(crate) fn house() -> Arc<Model> {
    let mut model = Model::new(std::path::PathBuf::from("C:/work/house.rvt"), "Revit", vec![boxed(7, [0.0, 0.0, 0.0], [6.0, 0.3, 3.0]), boxed(8, [0.0, 0.3, 0.0], [0.3, 4.0, 3.0])]);
    model.project.levels = vec![("Level 0".into(), 0.0)];
    let door = bim_core::Opening { along: 1.0, sill: 0.0, width: 0.9, height: 2.1, framing: None };
    let wall = crate::model::SourceWall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0, thickness: 0.3, openings: vec![door], level: Some("Level 0".into()), layers: Vec::new(), exterior_left: false };
    model.project.walls.insert(7, wall);
    Arc::new(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::edit::{edit_points, EditEvent};
    use crate::app::Message;
    use crate::model::ElementKey;
    use glam::{DVec3, Vec3};
    use iced::Color;
    use std::path::PathBuf;


    /// The app with the house open, seen from the top (10 px per metre, the origin in the middle
    /// of 1000 × 800), in the Modeller.
    fn opened() -> App {
        let mut app = App::default();
        app.set_model(house());
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app.modeller.in_modeller = true;
        app
    }

    fn select(app: &mut App, id: u64) {
        app.click(Some(Pickable::Element(id)), false);
    }

    /// Drags grip `index` of the selected wall to scene point (x, y) on the floor.
    fn drag(app: &mut App, index: usize, x: f64, y: f64) {
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    }

    /// A file with a concrete beam (21) along x, a column (22) and a floor (23).
    fn frame() -> Arc<Model> {
        let with = |mut layer: crate::model::Layer, props: &str| {
            let id = layer.elements[0].0;
            layer.name = "Structure".into();
            layer.props = vec![(id, props.into())];
            layer
        };
        let layers = vec![
            with(boxed(21, [0.0, 5.0, 2.5], [6.0, 5.3, 3.0]), r#"{"IfcType":"IfcBeam","type":"Concrete beam 300x500"}"#),
            with(boxed(22, [10.0, 0.0, 0.0], [10.4, 0.4, 3.0]), r#"{"IfcType":"IfcColumn","type":"Column 400x400"}"#),
            with(boxed(23, [0.0, 0.0, -0.2], [6.0, 4.0, 0.0]), r#"{"IfcType":"IfcSlab","type":"Floor 200"}"#),
        ];
        let mut model = Model::new(std::path::PathBuf::from("C:/work/frame.ifc"), "IFC", layers);
        model.project.levels = vec![("Level 0".into(), 0.0)];
        Arc::new(model)
    }

    #[test]
    fn repeated_edits_share_static_layers_but_refresh_bounds_and_pick_ids() {
        use crate::explode::ExplodeIndex;
        use crate::model::EditProperties;
        let mut cache = EditProperties::default();
        let source = frame();
        let mut sources = [source.clone(), frame()];
        let a = Model::combine_edited(&sources, &[], &[], &[], &mut cache);
        let ia = ExplodeIndex::new(&a);
        let mut edited = source.without_elements(&Default::default());
        let original = source.layers[1].positions[0];
        edited.layers[1].positions[0] = 70.;
        assert_eq!(source.layers[1].positions[0], original);
        sources[0] = Arc::new(edited);
        let b = Model::combine_edited(&sources, &[], &[], &[], &mut cache);
        let ib = ExplodeIndex::rebuild(&b, Some((&a, &ia)));
        for i in 0..a.layers.len() {
            assert_eq!(a.layers.shared_with(i, &b.layers), i != 1);
            assert_eq!(Arc::ptr_eq(&ia.vertex_units[i], &ib.vertex_units[i]), i != 1);
        }
        assert_eq!(b.bounds.max[0], 70.);
        assert_ne!(a.bounds.max[0], 70.);
        assert_eq!(ib.vertex_units, ExplodeIndex::new(&b).vertex_units);
        // Keep the second source but change how the first numbers its elements.
        let mut changed = source.as_ref().clone();
        changed.layers[0].elements[0].0 = 99;
        sources[0] = Arc::new(changed);
        let moves = [DVec3::ZERO, DVec3::Y];
        let turns = [0., 90.];
        for (m, t) in [(&[][..], &[][..]), (&moves[..], &turns[..])] {
            let fresh = Model::combine_labelled(&sources, m, t, &[]);
            let cached = Model::combine_edited(&sources, m, t, &[], &mut cache);
            let reuse = ExplodeIndex::rebuild(&cached, Some((&b, &ib)));
            let full = ExplodeIndex::new(&fresh);
            assert_eq!(reuse.vertex_units, full.vertex_units);
            assert_eq!(cached.bounds.min, fresh.bounds.min);
            assert_eq!(cached.bounds.max, fresh.bounds.max);
            for (old, new) in fresh.layers.iter().zip(&cached.layers) {
                assert_eq!(old.elements, new.elements);
                assert_eq!(old.positions, new.positions);
            }
        }
    }

    #[test]
    fn tab_on_a_plain_mesh_layer_moves_its_vertices_too() {
        let mut layer = boxed(5, [0.0; 3], [1.0; 3]);
        layer.elements.clear();
        layer.props.clear();
        let mut app = App::default();
        app.set_model(Arc::new(Model::new(PathBuf::from("box.obj"), "OBJ", vec![layer])));
        app.modeller.in_modeller = true;
        app.click(Some(Pickable::Layer(0)), false);
        assert!(app.wants_tab());
        let _ = app.update(Message::EditProfile);
        assert!(app.editing_mesh());
        super::super::edit::check_tab_navigation(&app);
        for c in "ag".chars() { let _ = app.update(Message::EditKey(c)); }
        assert!(app.edit_follows_cursor());
        super::super::edit::check_tab_navigation(&app);
        for c in "x2".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::MeasureFinish);
        let _ = app.update(Message::EditProfile);
        let l = &app.models[0].model.layers[0];
        assert!(l.indices.iter().all(|i| l.positions[3 * *i as usize] >= 2.0));
    }

    #[test]
    fn tab_edits_imported_geometry_and_undo_restores_the_original_file() {
        let mut app = App::default();
        let original = frame();
        app.set_model(original.clone());
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.modeller.in_modeller = true;
        select(&mut app, 23);
        assert!(app.wants_tab());
        let _ = app.update(Message::EditProfile);
        let overlay = app.edit_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert_eq!(overlay.points.len(), 8);
        assert_eq!(overlay.mesh.unwrap().0.len(), 18);
        let (sx,sy) = app.on_screen(DVec3::new(4.0, 1.0, 0.0), 1000.0, 800.0).unwrap();
        for (mode, count) in [('3', 3), ('2', 2)] {
            let _ = app.update(Message::EditKey(mode));
            assert!(app.mesh_pick(sx,sy,1000.0,800.0,false));
            assert_eq!(app.modeller.edit.as_ref().unwrap().picked.len(), count);
        }
        let _ = app.update(Message::EditKey('1'));
        let _ = app.update(Message::EditKey('a'));
        for c in "gz1".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::MeasureFinish);
        assert_eq!(app.edit_overlay(Color::BLACK, Color::WHITE).unwrap().points[0].z, 0.8);
        assert_eq!(app.mesh_preview().unwrap().len(), 12);
        let _ = app.update(Message::Escape);
        assert!(app.modeller.mesh_changes.is_empty());
        select(&mut app, 23);
        let _ = app.update(Message::EditProfile);
        for c in "agz1".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::MeasureFinish);
        let _ = app.update(Message::EditProfile);
        let top = |app: &App, source| {
            let model = app.model.as_ref().unwrap();
            model.element_bounds(model.element_with_key(ElementKey { model: 0, source }).unwrap()).unwrap().max[2]
        };
        assert_eq!(top(&app, 23), 1.0);
        assert_eq!(top(&app, 21), 3.0);
        assert_eq!(original.element_bounds(23).unwrap().max[2], 0.0);
        assert!(app.unsaved());
        let _ = app.update(Message::Undo);
        assert_eq!(top(&app, 23), 0.0);
        let _ = app.update(Message::Redo);
        assert_eq!(top(&app, 23), 1.0);
        let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "frame.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name: "frame.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap();
        assert!(loaded.layers.iter().flat_map(|l| &l.elements).any(|(id, _, _)| loaded.element_bounds(*id).is_some_and(|b| (b.max[2] - 1.0).abs() < 1e-5)));
    }

    #[test]
    fn a_beam_and_a_column_of_the_file_are_made_out_of_their_meshes_and_a_floor_is_not() {
        let model = frame();
        // the beam: along x through the middle of its section, 0.3 wide and 0.5 high
        let beam = member_from_mesh(&model, 21, false, None).expect("a beam");
        assert!(beam.start.abs_diff_eq(DVec3::new(0.0, 5.15, 2.75), 1e-4) && beam.end.abs_diff_eq(DVec3::new(6.0, 5.15, 2.75), 1e-4), "{beam:?}");
        assert_eq!(beam.profile, ProfileDef::Rectangle { width: 0.3, height: 0.5 });
        // the column: upright, from its foot to its top
        let column = member_from_mesh(&model, 22, true, None).expect("a column");
        assert!(column.start.abs_diff_eq(DVec3::new(10.2, 0.2, 0.0), 1e-4) && column.end.abs_diff_eq(DVec3::new(10.2, 0.2, 3.0), 1e-4), "{column:?}");
        // a steel profile its type names, as the library's table has it
        assert!(named_profile(&["HEA 200".into()]).is_some() && named_profile(&["Beam IPE300 S355".into()]).is_some());
        assert!(named_profile(&["Concrete beam 300x500".into()]).is_none());
        // a profile that is not what the mesh is: not taken
        assert!(member_from_mesh(&model, 21, false, named_profile(&["HEA 200".into()])).is_some(), "the rectangle, when the named profile does not fit");
        // in the Modeller: the beam has grips and a drag takes it over; the floor stays the file's
        let mut app = App::default();
        app.set_model(frame());
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app.modeller.in_modeller = true;
        select(&mut app, 23);
        assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "a floor is no member");
        select(&mut app, 21);
        let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("the beam's grips");
        assert_eq!(grips.points.len(), 3);
        // pressed on a grip: taken over, as the editable beam it is, and the file's mesh of it leaves
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let members: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&app.modeller.model.grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
        assert_eq!(members.len(), 1, "taken over as an editable beam");
        assert!(members[0].start.abs_diff_eq(DVec3::new(0.0, 5.15, 2.75), 1e-4) && members[0].end.abs_diff_eq(DVec3::new(6.0, 5.15, 2.75), 1e-4), "{:?}", members[0]);
        assert_eq!(members[0].profile, ProfileDef::Rectangle { width: 0.3, height: 0.5 });
        assert_eq!(app.modeller.taken.len(), 1);
    }

    #[test]
    fn create_similar_reads_a_reference_wall_without_removing_it() {
        for id in [7, 8] {
            let mut app = opened();
            select(&mut app, id);
            app.create_similar(openaec_ui::Language::English);
            let (tool, settings) = app.tool_settings().unwrap();
            assert_eq!(tool, crate::app::modeller::ModelTool::Wall);
            assert!((settings.width - 0.3).abs() < 1e-5);
            assert_eq!(settings.height, Some(3.0));
            assert!(app.modeller.taken.is_empty());
            assert!(!app.model.as_ref().unwrap().element_ranges(id).is_empty());
        }
    }

    #[test]
    fn a_wall_of_the_file_has_grips_in_the_modeller_only_on_the_middle_of_its_mesh() {
        let mut app = opened();
        app.modeller.in_modeller = false;
        select(&mut app, 7);
        assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "not in the Viewer");
        app.modeller.in_modeller = true;
        let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
        // the location line is the outer face: the axis lies on the mesh's middle, 0.15 m in
        assert_eq!(grips.points, vec![Vec3::new(0.0, 0.15, 0.0), Vec3::new(6.0, 0.15, 0.0), Vec3::new(3.0, 0.15, 0.0)]);
        select(&mut app, 8);
        assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "a wall without a definition stays a mesh");
    }

    #[test]
    fn dragging_a_wall_of_the_file_takes_it_over_and_the_project_becomes_ifcx() {
        let mut app = opened();
        select(&mut app, 7);
        drag(&mut app, 1, 8.0, 0.15);
        // one modelled wall, as the file defines it, its end where it was dragged
        let walls: Vec<&Element> = app.modeller.model.iter().collect();
        assert_eq!(walls.len(), 1);
        let shape = walls[0].shape_in_project(&app.modeller.model.grid);
        let Shape::Planar(p) = &shape else { panic!() };
        assert_eq!((p.thickness, p.openings.len()), (0.3, 1));
        assert_eq!(edit_points(&shape).0, vec![DVec3::new(0.0, 0.15, 0.0), DVec3::new(8.0, 0.15, 0.0)]);
        assert_eq!(walls[0].name, "Basic 300 1");
        let level = app.document.levels().iter().find(|l| l.name == "Level 0").map(|l| l.path.clone());
        assert_eq!(walls[0].level, level);
        assert_eq!(app.selected_modelled(), vec![walls[0].id], "the new wall selected, its grips shown");
        assert!(app.modeller.edit.is_none());
        // the file's mesh of it is gone; the other wall is still the file's
        let scene = app.model.clone().unwrap();
        assert!(scene.element_with_key(ElementKey { model: 0, source: 7 }).is_none());
        assert!(scene.element_with_key(ElementKey { model: 0, source: 8 }).is_some());
        // an IFCX document named after the file, in its folder
        assert_eq!(scene.path, PathBuf::from("C:/work/house.ifcx"));
        assert!(app.title().starts_with("house.ifcx"));
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("openaec::element"), "the wall's definition is saved");
        // opened again: the wall taken over is editable, the file's other wall a mesh, each once
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        let read: Vec<Element> = back.modeller.model.iter().cloned().collect();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].shape_in_project(&back.modeller.model.grid), shape);
        let shown = back.model.as_ref().unwrap();
        assert_eq!(shown.layers.iter().map(|l| l.elements.len()).sum::<usize>(), 2, "the wall taken over and the file's other wall");
    }

    #[test]
    fn a_layered_wall_of_the_file_keeps_its_layers_and_materials() {
        // the house, its wall 7 a cavity wall with its exterior on the left of its line
        let mut model = Arc::try_unwrap(house()).ok().expect("one owner");
        let layer = |material: &str, thickness: f64, colour| crate::model::SourceLayer { material: material.into(), thickness, function: "Structure".into(), colour };
        let wall = model.project.walls.get_mut(&7).unwrap();
        wall.layers = vec![layer("Metselwerk", 0.1, None), layer("Luchtspouw", 0.04, None), layer("Steenwol plaat", 0.06, Some([230, 200, 90])), layer("Kalkzandsteen", 0.1, None)];
        wall.exterior_left = true;
        let mut app = opened();
        app.set_model(Arc::new(model));
        app.modeller.in_modeller = true;
        select(&mut app, 7);
        // the grip at the file's end of the wall, (6, 0.15), dragged out to 8 m
        drag(&mut app, 1, 8.0, 0.15);
        let taken = app.modeller.model.iter().next().expect("taken over").clone();
        let shape = taken.shape_in_project(&app.modeller.model.grid);
        let Shape::Planar(p) = &shape else { panic!() };
        let build_up = p.build_up.as_ref().expect("a build-up");
        assert_eq!(build_up.layers.iter().map(|l| l.material.as_str()).collect::<Vec<_>>(), ["brick", "luchtspouw", "steenwol-plaat", "sand-lime"]);
        assert_eq!(build_up.layers.iter().map(|l| l.cavity).collect::<Vec<_>>(), [false, true, false, false]);
        assert!((p.total_thickness() - 0.3).abs() < 1e-12);
        // its exterior is on the right now: the wall runs the other way, and the end dragged is
        // the one that was pressed; the door is where it was, counted from the other end
        assert_eq!(edit_points(&shape).0, vec![DVec3::new(8.0, 0.15, 0.0), DVec3::new(0.0, 0.15, 0.0)]);
        assert!((p.openings[0].along - 6.1).abs() < 1e-9 && (p.openings[0].width - 0.9).abs() < 1e-9, "{:?}", p.openings);
        // the library has the file's materials and the type; the solids are in their colours
        assert_eq!(app.library.material("steenwol-plaat").map(|m| m.colour), Some([230, 200, 90]));
        assert!(app.library.buildup(&build_up.id).is_some());
        let parts = app.modeller.model.evaluate(taken.id).unwrap();
        assert_eq!(parts.len(), 3, "the cavity has no solid");
        // saved and opened again, the wall has the same layers and the library the materials
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        let read = back.modeller.model.iter().next().expect("the wall").clone();
        assert_eq!(read.shape_in_project(&back.modeller.model.grid), shape);
        assert_eq!(back.library.material("steenwol-plaat").map(|m| m.colour), Some([230, 200, 90]));
    }

    /// A wall of a sample taken over, and how many of its walls the kernel makes. Set `RVT_SAMPLE`
    /// to a Revit 2024+ file; skipped when absent.
    #[test]
    fn a_wall_of_a_sample_is_taken_over() {
        let Some(path) = std::env::var_os("RVT_SAMPLE").map(PathBuf::from).filter(|p| p.exists()) else {
            eprintln!("skipped: set RVT_SAMPLE to a Revit 2024+ file");
            return;
        };
        let model = Arc::new(crate::loaders::load(&path).expect("rvt"));
        // how many of the file's drawn walls the kernel makes, and why not the others
        let grid = bim_core::TileGrid::default();
        let mut refusals = std::collections::BTreeMap::<String, usize>::new();
        let drawn: Vec<u64> = model.project.walls.keys().copied().filter(|id| !model.element_ranges(*id).is_empty()).collect();
        for id in &drawn {
            let w = &model.project.walls[id];
            let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
            if let Err(r) = bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))) {
                *refusals.entry(format!("{r:?}")).or_default() += 1;
            }
        }
        eprintln!("{} drawn walls, the kernel makes {}; refused: {refusals:?}", drawn.len(), drawn.len() - refusals.values().sum::<usize>());
        // the drawn walls with doors or windows: how many are made, and why not the others
        let mut with_openings = (0, 0);
        for id in drawn.iter().filter(|id| !model.project.walls[id].openings.is_empty()) {
            let w = &model.project.walls[id];
            let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
            with_openings.0 += 1;
            match bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))) {
                Ok(_) => with_openings.1 += 1,
                Err(r) => eprintln!("drawn wall {id} refused, {r:?}: {:.3} m long, {:.3} high, openings {:?}", w.start.distance(w.end), w.height, w.openings),
            }
        }
        eprintln!("{} drawn walls with doors or windows, the kernel makes {}", with_openings.0, with_openings.1);
        // a drawn wall the kernel makes, one with a door or window when there is one, taken over
        let mut app = App::default();
        app.set_model(model.clone());
        app.modeller.in_modeller = true;
        let makes = |id: &u64| {
            let w = &model.project.walls[id];
            let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
            bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))).is_ok()
        };
        let with_openings = drawn.iter().find(|id| !model.project.walls[id].openings.is_empty() && makes(id));
        let Some(&id) = with_openings.or_else(|| drawn.iter().find(|id| makes(id))) else {
            eprintln!("no drawn wall the kernel makes");
            return;
        };
        select(&mut app, id);
        let _ = app.update(Message::Edit(EditEvent::Press { index: 2, add: false }));
        app.modeller.edit.as_mut().unwrap().grab.as_mut().unwrap().delta = DVec3::new(0.5, 0.0, 0.0);
        let _ = app.update(Message::Edit(EditEvent::Release));
        let taken: Vec<&Element> = app.modeller.model.iter().collect();
        assert_eq!(taken.len(), 1, "{:?}", app.modeller.refusal);
        let Shape::Planar(p) = &taken[0].shape else { panic!() };
        assert_eq!(p.openings.len(), model.project.walls[&id].openings.len());
        let scene = app.model.clone().unwrap();
        assert!(scene.element_with_key(ElementKey { model: 0, source: id }).is_none());
        assert_eq!(scene.path.extension().and_then(|e| e.to_str()), Some("ifcx"));
        let t = std::time::Instant::now();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "taken.ifcx").unwrap();
        eprintln!("took over wall {id} ({}, {} openings); IFCX of {} MB written in {:?}", taken[0].name, p.openings.len(), bytes.len() / 1_000_000, t.elapsed());
    }

    #[test]
    fn undo_gives_the_files_wall_back_and_redo_takes_it_over_again() {
        let mut app = opened();
        select(&mut app, 7);
        drag(&mut app, 1, 8.0, 0.15);
        let files = |app: &App, id: u64| app.model.as_ref().unwrap().element_with_key(ElementKey { model: 0, source: id }).is_some();
        assert!(!files(&app, 7) && app.modeller.model.len() == 1);
        // taken back: no modelled wall, the wall of the file where it was, the project the file again
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.is_empty());
        assert!(files(&app, 7) && files(&app, 8), "the wall is the file's again");
        assert!(app.modeller.project_file.is_none() && app.modeller.taken.is_empty());
        assert_eq!(app.document.levels().len(), 1, "the file's level stays");
        let shown = app.model.as_ref().unwrap().element_with_key(ElementKey { model: 0, source: 7 }).unwrap();
        select(&mut app, shown);
        assert!(app.source_gripped().is_some(), "and can be taken over again");
        // made again: the editable wall with its dragged end, the file's mesh of it gone
        let _ = app.update(Message::Redo);
        assert!(!files(&app, 7) && files(&app, 8));
        let wall = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid);
        assert_eq!(edit_points(&wall).0[1], DVec3::new(8.0, 0.15, 0.0));
        assert_eq!(app.modeller.project_file, Some(PathBuf::from("C:/work/house.ifcx")));
        // a second step on the wall is taken back alone: the wall stays the project's
        let id = app.modeller.model.iter().next().unwrap().id;
        app.select_modelled(id);
        drag(&mut app, 1, 9.0, 0.15);
        let _ = app.update(Message::Undo);
        assert!(!files(&app, 7) && app.modeller.model.len() == 1);
        let wall = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid);
        assert_eq!(edit_points(&wall).0[1], DVec3::new(8.0, 0.15, 0.0));
    }

    #[test]
    fn a_wall_the_kernel_cannot_make_stays_the_files() {
        let mut model = Arc::try_unwrap(house()).unwrap();
        // two openings that overlap
        model.project.walls.get_mut(&7).unwrap().openings.push(bim_core::Opening { along: 1.5, sill: 1.0, width: 1.0, height: 1.0, framing: None });
        let mut app = opened();
        app.set_model(Arc::new(model));
        app.modeller.in_modeller = true;
        select(&mut app, 7);
        drag(&mut app, 1, 8.0, 0.15);
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::OpeningsOverlap));
        assert!(app.modeller.model.is_empty());
        let scene = app.model.clone().unwrap();
        assert!(scene.element_with_key(ElementKey { model: 0, source: 7 }).is_some());
        assert!(app.modeller.project_file.is_none());
    }
}
