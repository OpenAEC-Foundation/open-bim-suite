//! A temporary vertex editor for imported triangle geometry. Keep the source, object
//! identifiers, colours and materials intact. Store committed edits in source coordinates.
use super::edit::Edit;
use crate::app::{App, ModelEntry};
use crate::model::{ElementKey, Model};
use crate::selection::Pickable;
use glam::{DVec3, Vec2, Vec3};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Original file ID and source object ID to triangle corners, in source index order.
pub(in crate::app) type Changes = Arc<HashMap<(u64, Pickable), Arc<Vec<Vec3>>>>;

fn ranges(model: &Model, target: Pickable) -> Vec<(usize, u32, u32)> {
    match target {
        Pickable::Element(id) => model.element_ranges(id),
        Pickable::Layer(i) => {
            model.layers.get(i).filter(|l| l.elements.is_empty() && !l.indices.is_empty()).map(|l| vec![(i, 0, l.indices.len() as u32)]).unwrap_or_default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::app) struct Mesh {
    owner: usize,
    source: Pickable,
    file: u64,
    pub points: Vec<DVec3>,
    initial: Vec<DVec3>,
    corners: Vec<usize>,
    pub edges: Arc<Vec<[usize; 2]>>,
    pub mode: Mode,
    pub anchor_pending: bool,
    /// Tab starts a move immediately after a non-empty box selection.
    pub boxed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Mode {
    Vertex,
    Edge,
    Face,
}

/// Window selection requires containment. Crossing uses the separating axes of
/// both polygons, so a rectangle entirely inside a triangle counts as well.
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

impl Mesh {
    pub fn triangles(&self) -> usize {
        self.corners.len() / 3
    }

    fn from_scene(scene: &Model, shown: Pickable, owner: usize, source: Pickable, file: u64) -> Option<Self> {
        let mut points = Vec::new();
        let mut lookup = HashMap::new();
        let mut corners = Vec::new();
        for (layer, start, count) in ranges(scene, shown) {
            let layer = &scene.layers[layer];
            for index in layer.indices.get(start as usize..(start + count) as usize)? {
                let v = Vec3::from_slice(layer.positions.get(*index as usize * 3..)?.get(..3)?);
                if !v.is_finite() {
                    return None;
                }
                // A hard edge often duplicates the same position with different normals.
                let bits = v.to_array().map(|x| if x == 0.0 { 0 } else { x.to_bits() });
                corners.push(*lookup.entry(bits).or_insert_with(|| {
                    points.push(v.as_dvec3());
                    points.len() - 1
                }));
            }
        }
        if corners.is_empty() || corners.len() % 3 != 0 {
            return None;
        }
        let mut seen = HashSet::new();
        let mut edges = Vec::new();
        for t in corners.chunks_exact(3) {
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let edge = [a.min(b), a.max(b)];
                if a != b && seen.insert(edge) {
                    edges.push(edge);
                }
            }
        }
        Some(Self { owner, source, file, initial: points.clone(), points, corners, edges: Arc::new(edges), mode: Mode::Vertex, anchor_pending: false, boxed: false })
    }

    fn moved(&self, source: &Model, angle: f64) -> Option<Vec<Vec3>> {
        let undo_turn = glam::DQuat::from_rotation_z(-angle.to_radians());
        let delta: Vec<_> = self.points.iter().zip(&self.initial).map(|(p, q)| undo_turn * (*p - *q)).collect();
        let mut moved = Vec::with_capacity(self.corners.len());
        for (layer, start, count) in ranges(source, self.source) {
            let layer = &source.layers[layer];
            for &i in &layer.indices[start as usize..(start + count) as usize] {
                let original = Vec3::from_slice(&layer.positions[3 * i as usize..]);
                let d = delta[*self.corners.get(moved.len())?];
                let p = (original.as_dvec3() + d).as_vec3();
                if !p.is_finite() {
                    return None;
                }
                moved.push(p);
            }
        }
        if moved.len() != self.corners.len() {
            return None;
        }
        for (tri, ids) in moved.chunks_exact(3).zip(self.corners.chunks_exact(3)) {
            if ids.iter().any(|&i| delta[i] != DVec3::ZERO) && (tri[1] - tri[0]).cross(tri[2] - tri[0]).length_squared() <= 1e-22 {
                return None;
            }
        }
        Some(moved)
    }
}

/// Apply changes only to this object's own vertices, including duplicated face corners.
pub(super) fn apply(model: &mut Model, file: u64, changes: &Changes) {
    for (&(_, id), moved) in changes.iter().filter(|((owner, _), _)| *owner == file) {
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

impl App {
    fn imported_key(&self) -> Option<(Pickable, usize, Pickable, u64)> {
        if !self.modeller.in_modeller || !self.annotates || self.plane_picking {
            return None;
        }
        let [shown] = self.sel.items()[..] else { return None };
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
        (Some(file) != self.modeller.shown && !ranges(scene, shown).is_empty()).then_some((shown, owner, source, file))
    }

    pub(crate) fn editing_mesh(&self) -> bool {
        self.modeller.edit.as_ref().is_some_and(|e| e.mesh.is_some())
    }

    pub(crate) fn mesh_box_ready(&self) -> bool {
        self.modeller.edit.as_ref().is_some_and(|e| e.grab.is_none() && !e.picked.is_empty()
            && e.mesh.as_ref().is_some_and(|m| m.boxed))
    }

    pub(crate) fn mesh_selection_count(&self) -> usize {
        self.modeller.edit.as_ref().filter(|e| e.mesh.is_some()).map_or(0, |e| e.picked.len())
    }

    /// Project once on release. Include coincident front and back vertices and
    /// union shared corners only once, even on densely triangulated surfaces.
    pub(in crate::app) fn mesh_select_box(&mut self, rect: (Vec2, Vec2), width: f32, height: f32, add: bool) {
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
            Mode::Vertex => {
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
        mesh.boxed = !edit.picked.is_empty();
    }

    pub(super) fn can_edit_mesh(&self) -> bool {
        self.imported_key().is_some()
    }

    pub(super) fn open_mesh(&mut self) {
        let Some((shown, owner, source, file)) = self.imported_key() else { return };
        let Some(mesh) = self.model.as_ref().and_then(|scene| Mesh::from_scene(scene, shown, owner, source, file)) else { return };
        self.select_tool();
        self.modeller.edit = Some(Edit { element: bim_core::ElementId(0), mesh: Some(Box::new(mesh)), picked: Vec::new(), grab: None, grips: false });
    }

    pub(super) fn finish_mesh(&mut self) {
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
        Arc::make_mut(&mut changes).insert((file, target), Arc::new(moved));
        self.modeller.edit = None;
        self.modeller.refusal = None;
        self.show_file_edits(self.modeller.taken.clone(), changes);
        if self.modeller.shown.is_some() {
            self.modeller.touched = true;
            self.recompose_modelled();
            self.follow_dimensions();
        } else {
            self.show_modelled();
        }
        let shown = match target {
            Pickable::Element(source) => {
                self.model.as_ref().and_then(|m| m.element_with_key(ElementKey { model: owner as u32, source })).map(Pickable::Element)
            }
            Pickable::Layer(i) => self.models.get(owner).map(|m| Pickable::Layer(m.layers.start + i)),
        };
        if let Some(shown) = shown {
            self.sel.set(Some(shown));
            self.selection_changed();
        }
    }

    /// Each mode picks directly on the displayed mesh.
    pub(in crate::app) fn mesh_bar(&self, p: crate::theme::Palette, l: openaec_ui::Language) -> Option<iced::Element<'_, crate::app::Message>> {
        use crate::app::Message;
        use openaec_ui::design::a11y::action::button;
        use iced::widget::{row, text};
        use openaec_ui::design::a11y::{node, Node, Role};
        let mesh = self.modeller.edit.as_ref()?.mesh.as_ref()?;
        let mut bar = row![].spacing(4);
        for (mode, key, label) in [
            (Mode::Vertex, '1', l.text("Punt (1)", "Vertex (1)")),
            (Mode::Edge, '2', l.text("Rand (2)", "Edge (2)")),
            (Mode::Face, '3', l.text("Vlak (3)", "Face (3)")),
        ] {
            let on = mesh.mode == mode;
            let control = button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(Message::EditKey(key));
            bar = bar.push(node(control, Node::new(Role::ToggleButton, label).checked(on)));
        }
        let ready = self.mesh_box_ready();
        let move_label = if ready { l.text("Verplaats (Tab)", "Move (Tab)") } else { l.text("Verplaats (MV)", "Move (MV)") };
        let enabled = self.mesh_selection_count() > 0 && !self.edit_follows_cursor();
        let control = button(text(move_label).size(12)).padding([3, 8])
            .style(move |_, s| p.ribbon_button(ready, s)).on_press_maybe(enabled.then_some(Message::EditKey('g')));
        bar = bar.push(node(control, Node::new(Role::Button, move_label).disabled(!enabled)));
        let done = if ready { l.text("Klaar", "Finish") } else { l.text("Klaar (Tab)", "Finish (Tab)") };
        let cancel = l.text("Annuleren", "Cancel");
        for (label, action) in [(done, Message::EditMode), (cancel, Message::MeshCancel)] {
            let control = button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(action);
            bar = bar.push(node(control, Node::new(Role::Button, label)));
        }
        Some(bar.wrap().into())
    }

    /// Pick the frontmost triangle under the pointer or one of its edges.
    pub(in crate::app) fn mesh_pick(&mut self, x: f32, y: f32, width: f32, height: f32, add: bool) -> bool {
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
            if mesh.mode == Mode::Face {
                continue;
            }
            let mut distance = f32::INFINITY;
            for k in 0..3 {
                let j = (k + 1) % 3;
                let start = pts[k].truncate();
                let d = pts[j].truncate() - start;
                let nearest = start + d * ((mouse - start).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                if mouse.distance(nearest) < distance {
                    hit = vec![t[k], t[j]];
                    distance = mouse.distance(nearest);
                }
            }
        }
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
    pub(in crate::app) fn mesh_preview(&self) -> Option<Arc<Vec<crate::structural::diagrams::Face>>> {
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

    pub(in crate::app) fn mesh_hint(&self, l: openaec_ui::Language) -> Option<String> {
        let edit = self.modeller.edit.as_ref()?;
        let mesh = edit.mesh.as_ref()?;
        let action = self
            .modeller
            .refusal
            .map(|r| l.translate(r.reason()))
            .unwrap_or_else(|| {
                if self.mesh_box_ready() {
                    l.text("Tab / MV / G verplaats · Shift voegt toe", "Tab / MV / G move · Shift adds")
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
    use crate::app::Message;
    use iced::{mouse, widget::canvas::Program, Color, Point, Rectangle, Size};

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

    #[test]
    fn dragging_in_mesh_edit_then_tab_moves_only_the_boxed_corner() {
        let layer = crate::model::Layer {
            positions: vec![0., 0., 0., 4., 0., 0., 0., 4., 0.],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let mut app = App::default();
        app.set_model(Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![layer])));
        app.modeller.in_modeller = true;
        app.viewport_size = (1000., 800.);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.fit();
        app.click(Some(Pickable::Layer(0)), false);
        let _ = app.update(Message::EditProfile);
        let (x, y) = app.on_screen(DVec3::ZERO, 1000., 800.).unwrap();
        let start = Point::new(x + 24., y + 24.);
        let end = Point::new(x - 24., y - 24.);
        let mut state = Default::default();
        for (event, at) in [
            (mouse::Event::ButtonPressed(mouse::Button::Left), start),
            (mouse::Event::CursorMoved { position: end }, end),
            (mouse::Event::ButtonReleased(mouse::Button::Left), end),
        ] {
            let overlay = app.edit_overlay(Color::BLACK, Color::WHITE).unwrap();
            let bounds = Rectangle::new(Point::ORIGIN, Size::new(1000., 800.));
            let action = overlay.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(at)).unwrap();
            if let Some(message) = action.into_inner().0 { let _ = app.update(message); }
        }
        assert_eq!(app.mesh_selection_count(), 1);
        assert!(app.mesh_box_ready());
        let _ = app.update(Message::EditProfile);
        assert!(app.edit_follows_cursor());
        for key in "z1".chars() { let _ = app.update(Message::EditKey(key)); }
        let _ = app.update(Message::MeasureFinish);
        let (points, _) = app.edit_points_now().unwrap();
        assert_eq!(points, [DVec3::Z, DVec3::X * 4., DVec3::Y * 4.]);
        assert!(!app.mesh_box_ready());
        let _ = app.update(Message::EditProfile);
        assert!(!app.editing_mesh());
    }
}
