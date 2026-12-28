//! A temporary vertex editor for imported triangle geometry. Keep the source, object
//! identifiers, colours and materials intact. Store committed edits in source coordinates.
use super::edit::Edit;
use crate::app::{App, ModelEntry};
use crate::model::{ElementKey, Model};
use crate::selection::Pickable;
use glam::{Vec2, Vec3};
use std::collections::HashMap;
use std::sync::Arc;

/// Original file ID and source object ID to triangle corners, in source index order.
fn box_hits<const N: usize>(points: [Vec2; N], lo: Vec2, hi: Vec2, crossing: bool) -> bool {
    if !crossing {
        return points.iter().all(|p| p.cmpge(lo).all() && p.cmple(hi).all());
    }
    let middle = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    let overlaps = |axis: Vec2| {
        let r = axis.abs().dot(half);
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        for p in &points {
            let d = (*p - middle).dot(axis);
            min = min.min(d);
            max = max.max(d);
        }
        min <= r && max >= -r
    };
    overlaps(Vec2::X) && overlaps(Vec2::Y)
        && (0..N).all(|i| overlaps((points[(i + 1) % N] - points[i]).perp()))
}



/// Apply changes only to this object's own vertices, including duplicated face corners.
pub fn apply(model: &mut Model, file: u64, changes: &Changes) {
    for (&(_, id), change) in changes.iter().filter(|((owner, _), _)| *owner == file) {
        let Some(moved) = &change.moved else { continue };
        let mut at = 0;
        for (layer, start, count) in ranges(model, id) {
            let l = &mut model.layers[layer];
            let end = at + count as usize;
            let Some(positions) = moved.get(at..end) else { break };
            let mut shared = HashMap::new();
            for (index, point) in l.indices[start as usize..(start + count) as usize].iter_mut().zip(positions) {
                let old = *index as usize;
                *index = *shared.entry(old).or_insert_with(|| {
                    let next = l.positions.len() / 3;
                    l.positions.extend_from_slice(&point.to_array());
                    if l.normals.len() == next * 3 {
                        l.normals.extend_from_slice(&[0.0; 3]);
                    }
                    if let Some(colors) = l.colors.as_mut().filter(|c| c.len() == next) {
                        colors.push(colors[old]);
                    }
                    if let Some(t) = l.texturing.as_mut().filter(|t| t.vertices.len() == next) {
                        t.vertices.push(t.vertices[old].clone());
                    }
                    model.bounds.extend(point.to_array());
                    next as u32
                });
            }
            if l.normals.len() == l.positions.len() {
                let indices = &l.indices[start as usize..(start + count) as usize];
                for tri in indices.chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_slice(&l.positions[3 * tri[i] as usize..]));
                    let normal = (b - a).cross(c - a);
                    for &i in tri {
                        let n = &mut l.normals[3 * i as usize..][..3];
                        n.copy_from_slice(&(Vec3::from_slice(n) + normal).to_array());
                    }
                }
                for &i in shared.values() {
                    let n = &mut l.normals[3 * i as usize..][..3];
                    n.copy_from_slice(&Vec3::from_slice(n).normalize_or_zero().to_array());
                }
            }
            at = end;
        }
        if let Pickable::Element(element) = id {
            model.project.walls.remove(&element);
        }
    }
}

pub(crate) mod sweep;
use crate::ext::modeller::*;
pub use crate::app::kinds::modeller::mesh_edit::*;
#[easy_ext::ext(MeshEditExt)]
pub impl App {
    fn imported_key(&self) -> Option<(Pickable, usize, Pickable, u64)> {
        if !self.modeller.in_modeller || !self.annotates || self.plane_picking {
            return None;
        }
        let [shown] = self.sel.items()[..] else { return None };
        let (owner, source) = self.imported_of(shown)?;
        let file = self.models.get(owner).map_or(self.model.as_ref()?.id, |e| e.model.id);
        Some((shown, owner, source, file))
    }

    fn editing_mesh(&self) -> bool {
        self.modeller.edit.as_ref().is_some_and(|e| e.mesh.is_some())
    }

    fn mesh_box_ready(&self) -> bool {
        self.modeller.edit.as_ref().is_some_and(|e| e.grab.is_none() && !e.picked.is_empty()
            && e.mesh.as_ref().is_some_and(|m| m.boxed))
    }

    fn mesh_selection_count(&self) -> usize {
        self.modeller.edit.as_ref().filter(|e| e.mesh.is_some()).map_or(0, |e| e.picked.len())
    }

    /// Project once on release. Include coincident front and back vertices and
    /// union shared corners only once, even on densely triangulated surfaces.
    fn mesh_select_box(&mut self, rect: (Vec2, Vec2), width: f32, height: f32, add: bool) {
        let matrix = self.camera.view_proj(width / height.max(1.)) * self.model_matrix();
        let Some(edit) = self.modeller.edit.as_mut().filter(|e| e.grab.is_none()) else { return };
        let Some(mesh) = &mut edit.mesh else { return };
        let (lo, hi) = (rect.0.min(rect.1), rect.0.max(rect.1));
        let crossing = rect.1.x < rect.0.x;
        let size = iced::Size::new(width, height);
        let screen: Vec<_> = mesh.points.iter().map(|p| {
            super::edit::project(&matrix, size, p.as_vec3()).map(|p| Vec2::new(p.x, p.y))
        }).collect();
        let mut selected = vec![false; screen.len()];
        if add {
            for &i in &edit.picked { selected[i] = true; }
        }
        match mesh.mode {
            Mode::Vertex | Mode::Profile | Mode::Depth | Mode::Void => {
                for (i, p) in screen.iter().enumerate() {
                    selected[i] |= p.is_some_and(|p| p.cmpge(lo).all() && p.cmple(hi).all());
                }
            }
            Mode::Edge => {
                for &[i, j] in mesh.edges.iter() {
                    let (Some(a), Some(b)) = (screen[i], screen[j]) else { continue };
                    if box_hits([a, b], lo, hi, crossing) {
                        selected[i] = true;
                        selected[j] = true;
                    }
                }
            }
            Mode::Face => {
                for tri in mesh.corners.chunks_exact(3) {
                    let (i, j, k) = (tri[0], tri[1], tri[2]);
                    let (Some(a), Some(b), Some(c)) = (screen[i], screen[j], screen[k]) else { continue };
                    if box_hits([a, b, c], lo, hi, crossing) {
                        selected[i] = true;
                        selected[j] = true;
                        selected[k] = true;
                    }
                }
            }
        }
        edit.picked = selected.into_iter().enumerate().filter_map(|(i, yes)| yes.then_some(i)).collect();
        sweep::expand(mesh,&mut edit.picked);
        mesh.boxed = !edit.picked.is_empty();
    }

    fn can_edit_mesh(&self) -> bool {
        self.imported_key().is_some()
    }

    fn open_mesh(&mut self) {
        let Some((shown, owner, source, file)) = self.imported_key() else { return };
        let Some(mut mesh) = self.model.as_ref().and_then(|scene| Mesh::from_scene(scene, shown, owner, source, file)) else { return };
        mesh.sweep=sweep::detect(&mesh.points,&mesh.corners);
        self.select_tool();
        self.modeller.edit = Some(Edit { element: bim_core::ElementId(0), mesh: Some(Box::new(mesh)), picked: Vec::new(), grab: None, grips: false, ends: false });
    }

    fn moving_imported(&self) -> bool {
        self.modeller.edit.as_ref().and_then(|e| e.mesh.as_ref()).is_some_and(|m| m.whole)
    }

    fn grab_imported(&mut self) -> bool {
        if self.modeller.edit.is_some() || self.modeller.sketch.is_some() { return false; }
        self.open_mesh();
        let Some(edit) = self.modeller.edit.as_mut() else { return false };
        let Some(mesh) = edit.mesh.as_mut() else { return false };
        mesh.whole = true;
        edit.picked = (0..mesh.points.len()).collect();
        self.begin_grab(0, true);
        true
    }

    fn finish_mesh(&mut self) {
        if self.edit_follows_cursor() {
            self.put_down();
        }
        let Some(mesh) = self.modeller.edit.as_ref().and_then(|e| e.mesh.as_deref()) else { return };
        if mesh.initial == mesh.points {
            self.modeller.edit = None;
            self.modeller.refusal = None;
            return;
        }
        let (owner, target) = (mesh.owner, mesh.source);
        let entry = self.models.get(owner);
        let Some(source) = entry.map(|e| e.model.clone()).or_else(|| self.model.clone()).filter(|s| s.id == mesh.file) else { return };
        let Some(moved) = mesh.moved(&source, entry.map_or(0.0, |e| e.placed.turned)) else {
            self.modeller.refusal = Some(bim_core::Refusal::Degenerate);
            return;
        };
        if self.models.is_empty() {
            self.models.push(ModelEntry::new(source.clone(), 0));
        }
        let file = self.modeller.files.iter().find(|(_, (_, now))| *now == source.id).map_or(source.id, |(id, _)| *id);
        self.modeller.files.entry(file).or_insert((source.clone(), source.id));
        self.modeller.project_file.get_or_insert_with(|| source.path.with_extension("ifcx"));
        let mut changes = self.modeller.mesh_changes.clone();
        Arc::make_mut(&mut changes).entry((file, target)).or_default().moved = Some(Arc::new(moved));
        self.show_mesh_changes(self.modeller.taken.clone(), changes, &[(owner, target)]);
    }

    /// Shows the opened files as `changes` and `taken` make them, and selects `picked` of them.
    fn show_mesh_changes(&mut self, taken: Arc<Vec<(u64, u64)>>, changes: Changes, picked: &[(usize, Pickable)]) {
        self.modeller.edit = None;
        self.modeller.refusal = None;
        self.show_file_edits(taken, changes);
        if self.modeller.shown.is_some() {
            self.modeller.touched = true;
            self.recompose_modelled();
            self.follow_dimensions();
            self.tag_plans();
        } else {
            self.show_modelled();
        }
        let shown: Vec<Pickable> = picked.iter().filter_map(|&(owner, target)| self.shown_in_scene(owner, target)).collect();
        self.sel.clear();
        if let [one] = shown[..] {
            self.sel.set(Some(one));
        } else {
            self.sel.extend(shown);
        }
        self.selection_changed();
    }

    /// Object `target` of opened model `owner` as the scene numbers it.
    fn shown_in_scene(&self, owner: usize, target: Pickable) -> Option<Pickable> {
        match target {
            Pickable::Element(source) => self.model.as_ref()?.element_with_key(ElementKey { model: owner as u32, source }).map(Pickable::Element),
            Pickable::Layer(i) if self.models.is_empty() => Some(Pickable::Layer(i)),
            Pickable::Layer(i) => self.models.get(owner).map(|m| Pickable::Layer(m.layers.start + i)),
        }
    }

    /// The objects of opened files among the selection, as [`Transform::imported`] keeps them.
    ///
    /// [`Transform::imported`]: crate::app::kinds::modeller::transform::Transform::imported
    fn imported_picked(&self) -> Vec<(usize, Pickable)> {
        self.sel.items().iter().filter_map(|item| self.imported_of(*item)).collect()
    }

    /// Which object of which opened file `shown` is; none for what is modelled.
    fn imported_of(&self, shown: Pickable) -> Option<(usize, Pickable)> {
        if !self.modeller.in_modeller || !self.annotates {
            return None;
        }
        let scene = self.model.as_ref()?;
        let (owner, source) = match shown {
            _ if self.models.is_empty() => (0, shown),
            Pickable::Element(id) => {
                let key = scene.element_key(id);
                (key.model as usize, Pickable::Element(key.source))
            }
            Pickable::Layer(i) => {
                let owner = self.models.iter().position(|m| m.layers.contains(&i))?;
                (owner, Pickable::Layer(i - self.models[owner].layers.start))
            }
        };
        let file = self.models.get(owner).map_or(scene.id, |e| e.model.id);
        (Some(file) != self.modeller.shown && !ranges(scene, shown).is_empty()).then_some((owner, source))
    }

    /// The edges of objects of opened files, which show where they come: of many, a part.
    fn imported_faces(&self, objects: &[(usize, Pickable)]) -> crate::app::kinds::modeller::placing::Faces {
        let Some(scene) = &self.model else { return Vec::new() };
        let meshes: Vec<Mesh> = objects.iter().filter_map(|&(owner, source)| Mesh::from_scene(scene, self.shown_in_scene(owner, source)?, owner, source, scene.id)).collect();
        let every = (meshes.iter().map(|m| m.edges.len()).sum::<usize>() / 4000).max(1);
        meshes.iter().flat_map(|mesh| mesh.edges.iter().step_by(every).map(|&[a, b]| vec![vec![mesh.points[a].as_vec3(), mesh.points[b].as_vec3()]])).collect()
    }

    /// Puts objects of opened files through `map`: where they are, or (`copy`) as new ones beside
    /// them. One step to take back; what came is selected. False, with why, when it cannot be.
    fn transform_imported(&mut self, objects: &[(usize, Pickable)], map: &crate::transform::Map, copy: bool) -> bool {
        let Some(scene) = self.model.clone().filter(|_| !objects.is_empty()) else { return true };
        if self.models.is_empty() {
            self.models.push(ModelEntry::new(scene.clone(), 0));
        }
        let mut changes = self.modeller.mesh_changes.clone();
        let mut came = Vec::new();
        for &(owner, source) in objects {
            let (Some(entry), Some(shown)) = (self.models.get(owner), self.shown_in_scene(owner, source)) else { continue };
            let (model, turned) = (entry.model.clone(), entry.placed.turned);
            let moved = Mesh::from_scene(&scene, shown, owner, source, model.id).and_then(|mut mesh| {
                mesh.points.iter_mut().for_each(|p| *p = map.point(*p));
                mesh.moved(&model, turned)
            });
            let Some(moved) = moved else {
                self.modeller.refusal = Some(bim_core::Refusal::Degenerate);
                return false;
            };
            let file = self.modeller.files.iter().find(|(_, (_, now))| *now == model.id).map_or(model.id, |(id, _)| *id);
            self.modeller.files.entry(file).or_insert((model.clone(), model.id));
            self.modeller.project_file.get_or_insert_with(|| model.path.with_extension("ifcx"));
            let edits = Arc::make_mut(&mut changes);
            match (copy, source) {
                (false, _) => {
                    edits.entry((file, source)).or_default().moved = Some(Arc::new(moved));
                    came.push((owner, source));
                }
                (true, Pickable::Element(id)) => {
                    let Some(copied) = Copied::of(&model, id, &moved, map.flips()) else { continue };
                    // a number no object of the file has, nor had
                    let there = |id: u64, edits: &HashMap<(u64, Pickable), FileEdit>| edits.contains_key(&(file, Pickable::Element(id)))
                        || [&model, &self.modeller.files[&file].0].iter().any(|m| m.layers.iter().any(|l| l.elements.iter().chain(&l.line_elements).any(|e| e.0 == id)));
                    let most = model.layers.iter().flat_map(|l| l.elements.iter().chain(&l.line_elements)).map(|e| e.0).max().unwrap_or(0);
                    let Some(new) = (most.saturating_add(1)..u64::MAX).chain((1..most).rev()).find(|id| !there(*id, edits)) else { continue };
                    edits.insert((file, Pickable::Element(new)), FileEdit { copy: Some(Arc::new(copied)), ..Default::default() });
                    came.push((owner, Pickable::Element(new)));
                }
                // (a layer without objects is all there is of its file: it is not copied in it)
                (true, Pickable::Layer(_)) => {}
            }
        }
        if came.is_empty() {
            return true;
        }
        self.show_mesh_changes(self.modeller.taken.clone(), changes, &came);
        true
    }

    /// Takes the selected objects of opened files out of the project, as one step to take back;
    /// the files themselves stay as they are. False when none is selected.
    fn delete_imported(&mut self) -> bool {
        let gone: Vec<(usize, u64)> = self.imported_picked().into_iter().filter_map(|(owner, source)| if let Pickable::Element(id) = source { Some((owner, id)) } else { None }).collect();
        let Some(scene) = self.model.clone().filter(|_| !gone.is_empty()) else { return false };
        if self.models.is_empty() {
            self.models.push(ModelEntry::new(scene, 0));
        }
        let mut taken = self.modeller.taken.as_ref().clone();
        for (owner, id) in gone {
            let Some(model) = self.models.get(owner).map(|e| e.model.clone()) else { continue };
            let file = self.modeller.files.iter().find(|(_, (_, now))| *now == model.id).map_or(model.id, |(id, _)| *id);
            self.modeller.files.entry(file).or_insert((model.clone(), model.id));
            self.modeller.project_file.get_or_insert_with(|| model.path.with_extension("ifcx"));
            taken.push((file, id));
        }
        self.show_mesh_changes(Arc::new(taken), self.modeller.mesh_changes.clone(), &[]);
        true
    }

    /// What of the mesh is picked, the move and the end of the editing, for the right pane. Each
    /// mode picks directly on the displayed mesh.
    fn mesh_tools(&self, p: crate::theme::Palette, l: openaec_ui::Language) -> Option<iced::Element<'static, crate::app::Message>> {
        use crate::app::Message;
        use iced::widget::{column, row};
        use openaec_ui::design::widgets::{self as w, ButtonKind, Density};
        let mesh = self.modeller.edit.as_ref()?.mesh.as_ref()?;
        if mesh.whole { return None; }
        let look = p.look;
        let mut modes = row![].spacing(4);
        for (mode, key, label) in [
            (Mode::Vertex, '1', l.text("Punt (1)", "Vertex (1)")),
            (Mode::Edge, '2', l.text("Rand (2)", "Edge (2)")),
            (Mode::Face, '3', l.text("Vlak (3)", "Face (3)")),
            (Mode::Profile, '4', l.text("Profiel (4)", "Profile (4)")),
            (Mode::Depth, '5', l.text("Extrusie (5)", "Sweep depth (5)")),
            (Mode::Void, '6', l.text("Uitsparing (6)", "Void (6)")),
        ] {
            if sweep::grouped(mode) && mesh.sweep.as_ref().is_none_or(|s|mode==Mode::Void && s.loops.len()<2) {continue}
            modes = modes.push(w::toggle_chip(look, label, mesh.mode == mode, Some(Message::EditKey(key))));
        }
        let ready = self.mesh_box_ready();
        let move_label = if ready { l.text("Verplaats (Tab)", "Move (Tab)") } else { l.text("Verplaats (MV)", "Move (MV)") };
        let enabled = self.mesh_selection_count() > 0 && !self.edit_follows_cursor();
        let done = if ready { l.text("Klaar", "Finish") } else { l.text("Klaar (Tab)", "Finish (Tab)") };
        let act = |label: &str, kind, message| w::button(look, label, kind, Density::Compact, None, message);
        let ends = row![
            act(move_label, ButtonKind::Secondary, enabled.then_some(Message::EditKey('g'))),
            act(done, ButtonKind::Primary, Some(Message::EditMode)),
            act(l.text("Annuleren", "Cancel"), ButtonKind::Secondary, Some(Message::MeshCancel)),
        ];
        Some(column![modes.wrap(), ends.spacing(4).wrap()].spacing(6).into())
    }

    /// Pick the frontmost triangle under the pointer or one of its edges.
    fn mesh_pick(&mut self, x: f32, y: f32, width: f32, height: f32, add: bool) -> bool {
        let vp = self.camera.view_proj(width / height) * self.model_matrix();
        let Some(edit) = self.modeller.edit.as_mut().filter(|e| e.grab.is_none()) else { return false };
        let Some(mesh) = &mut edit.mesh else { return false };
        mesh.boxed = false;
        // Vertex clicks are handled by the overlay. Empty space deselects.
        if mesh.mode == Mode::Vertex {
            if !add { self.modeller.edit.as_mut().unwrap().picked.clear(); }
            return true;
        }
        let screen: Vec<_> = mesh
            .points
            .iter()
            .map(|p| {
                let v = vp.project_point3(p.as_vec3());
                Vec3::new((1.0 + v.x) * width * 0.5, (1.0 - v.y) * height * 0.5, v.z)
            })
            .collect();
        let mouse = glam::Vec2::new(x, y);
        let mut depth = f32::INFINITY;
        let mut hit = Vec::new();
        for t in mesh.corners.chunks_exact(3) {
            let pts = [screen[t[0]], screen[t[1]], screen[t[2]]];
            if pts.iter().any(|p| !(0.0..=1.0).contains(&p.z)) {
                continue;
            }
            let [a, b, c] = pts.map(|p| p.truncate());
            let det = (b - a).perp_dot(c - a);
            if det.abs() < 1e-5 {
                continue;
            }
            let u = (mouse - a).perp_dot(c - a) / det;
            let v = (b - a).perp_dot(mouse - a) / det;
            if u < 0.0 || v < 0.0 || u + v > 1.0 {
                continue;
            }
            let z = pts[0].z * (1.0 - u - v) + pts[1].z * u + pts[2].z * v;
            if z >= depth {
                continue;
            }
            depth = z;
            hit.clear();
            hit.extend_from_slice(t);
            if sweep::grouped(mesh.mode) {
                let k=(0..3).min_by(|&i,&j|mouse.distance_squared(pts[i].truncate())
                    .total_cmp(&mouse.distance_squared(pts[j].truncate()))).unwrap();
                hit=vec![t[k]];
                continue;
            }
            if mesh.mode == Mode::Face {
                continue;
            }
            let mut distance = f64::INFINITY;
            for k in 0..3 {
                let j = (k + 1) % 3;
                let off = bim_core::predicates::to_segment(mouse, pts[k].truncate(), pts[j].truncate());
                if off < distance {
                    hit = vec![t[k], t[j]];
                    distance = off;
                }
            }
        }
        sweep::expand(mesh,&mut hit);
        let edit = self.modeller.edit.as_mut().unwrap();
        if !add && (hit.is_empty() || hit.iter().any(|i| !edit.picked.contains(i))) {
            edit.picked.clear();
        }
        if add && hit.iter().all(|i| edit.picked.contains(i)) {
            edit.picked.retain(|i| !hit.contains(i));
            return true;
        }
        for index in hit {
            if !edit.picked.contains(&index) {
                edit.picked.push(index);
            }
        }
        true
    }

    /// Only changed triangles go to the preview buffer. Keep the scene buffers intact until Tab.
    fn mesh_preview(&self) -> Option<Arc<Vec<crate::structural::diagrams::Face>>> {
        let edit = self.modeller.edit.as_ref()?;
        let mesh = edit.mesh.as_ref()?;
        if edit.grab.is_none() && mesh.points == mesh.initial {
            return None;
        }
        let (points, _) = self.edit_points_now()?;
        let transform = self.model_matrix();
        let mut faces = self.overlay_faces.as_ref().clone();
        for tri in mesh.corners.chunks_exact(3) {
            if tri.iter().all(|&i| points[i] == mesh.initial[i]) {
                continue;
            }
            let p = [0, 1, 2].map(|i| transform.transform_point3(points[tri[i]].as_vec3()));
            let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            let shade = normal.dot(Vec3::new(0.35, -0.5, 0.79)).abs();
            let color = [235, (133.0 + 65.0 * shade) as u8, (68.0 + 65.0 * shade) as u8, 205];
            faces.push((p.map(|v| v.to_array()), [color; 3]));
        }
        Some(Arc::new(faces))
    }

    fn mesh_hint(&self, l: openaec_ui::Language) -> Option<String> {
        let edit = self.modeller.edit.as_ref()?;
        let mesh = edit.mesh.as_ref()?;
        let action = self
            .modeller
            .refusal
            .map(|r| l.translate(r.reason()))
            .unwrap_or_else(|| {
                if self.mesh_box_ready() {
                    l.text("Tab / MV / G verplaats · Shift voegt toe", "Tab / MV / G move · Shift adds")
                } else if self.base_asked() {
                    l.text("Klik het basispunt · Esc: annuleren", "Click the base point · Esc: cancel")
                } else if edit.grab.is_some() {
                    l.text("X/Y/Z · Enter bevestig · Esc terug", "X/Y/Z · Enter confirm · Esc cancel")
                } else {
                    l.text("Sleep kader · G / MV verplaats · Tab klaar", "Drag box · G / MV move · Tab finish")
                }
            });
        let typed = edit.grab.as_ref().map(|g| {
            let axis = g.axis.map_or(String::new(), |a| format!("{a:?} "));
            let distance = if g.typed.is_empty() { format!("{:.3}", g.delta.length()) } else { g.typed.clone() };
            format!("G {axis}{distance} m")
        }).unwrap_or_default();
        if mesh.whole { return Some(format!("{typed} · {action}")); }
        if let Some(s)=&mesh.sweep {
            let pair=s.pairs[0];
            let depth=s.normal.dot(mesh.points[pair[1]]-mesh.points[pair[0]]);
            return Some(format!("{} · {:.1} mm · {} {} · {} · {typed} {action}",
                l.text("Extrusie","Extrusion"),depth*1000.,s.loops.len()-1,if s.loops.len()==2 {l.text("uitsparing","void")} else {l.text("uitsparingen","voids")},
                match mesh.mode {Mode::Depth=>l.text("5 wisselt zijde","5 switches end"),Mode::Void=>l.text("6 volgende uitsparing","6 next void"),Mode::Profile=>l.text("Profielpunten","Profile pairs"),_=>"Mesh"}));
        }
        Some(format!(
            "{} / {} {} · {} {} · {} {} · {typed} {action}",
            edit.picked.len(),
            mesh.points.len(),
            l.text("punten", "vertices"),
            mesh.edges.len(),
            l.text("randen", "edges"),
            mesh.triangles(),
            l.text("driehoeken", "triangles")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_takes_the_shape_and_not_just_its_bounds() {
        let v = Vec2::new;
        let inside = (v(1., 1.), v(2., 2.));
        let tri = [Vec2::ZERO, v(8., 0.), v(0., 8.)];
        assert!(box_hits(tri, inside.0, inside.1, true));
        assert!(!box_hits(tri, inside.0, inside.1, false));
        assert!(!box_hits(tri, v(6., 6.), v(7., 7.), true));
        let edge = [v(-2., -2.), v(5., 5.)];
        assert!(box_hits(edge, inside.0, inside.1, true));
        assert!(!box_hits(edge, inside.0, inside.1, false));
        assert!(!box_hits(edge, v(1., 3.), v(2., 4.), true));
        assert!(box_hits(tri, Vec2::ZERO, v(8., 8.), false));
    }
}
