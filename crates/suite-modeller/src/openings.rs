//! The Door and Window tools: a click places a door or a window, an element of its own (a point
//! element that cuts an opening, see `bim_core::Model::standing_openings`). It is not tied to a
//! wall: it cuts every wall or timber frame wall it stands in, moved out of one it stays and the
//! wall closes, and a wall that goes leaves it standing. A click on a wall puts it in that wall;
//! a click away from any wall places it free.
//!
//! On a wall the opening is centred on the point clicked along the wall, kept
//! [`JAMB`] inside the wall's ends and rounded to 10 mm; a door stands on the wall's base, a window on its sill.
//! While the cursor is over a wall, the opening shows there as a box through the wall.
//!
//! The wall is found by the cursor's ray against each wall's box (axis, thickness, base, height),
//! so a click on a wall's face in 3D finds it as well as one on its axis in a floor plan.

use crate::ext::modeller::*;
use crate::element_props::{DOOR, WINDOW};
use crate::ModelTool;
use crate::app::App;
use bim_core::element::{Opening, PlanarForm};
use bim_core::{ElementId, FaceHit, OpeningKind, PlanarDef, PointDef, Shape};
use glam::{DVec2, DVec3, Vec3};

/// How thick the leaf of a door or the pane of a window is drawn (metres).
pub(crate) const LEAF: f64 = 0.04;
/// How deep an opening is that stands in no wall (metres).
const FREE: f64 = 0.2;
/// Openings are placed to this (metres).
const ROUND: f64 = 0.01;
/// The wall an opening keeps beside it at the wall's ends (metres): the kernel makes an opening
/// with wall on both sides, and a corner reaches into a wall's end.
pub const JAMB: f64 = 0.1;

pub use crate::app::kinds::modeller::openings::Aim;

/// What an opening tool places.
pub(crate) fn opening_kind(tool: ModelTool) -> OpeningKind {
    match tool {
        ModelTool::Door => OpeningKind::Door,
        ModelTool::Void => OpeningKind::Void,
        _ => OpeningKind::Window,
    }
}

#[easy_ext::ext(OpeningsExt)]
pub impl App {
    /// Where `tool` (a door or a window) would go with a click at (x, y) in a viewport of
    /// width × height: on the nearest wall the cursor's ray meets. `None` when it meets none.
    fn opening_at(&self, tool: ModelTool, x: f32, y: f32, width: f32, height: f32) -> Option<Aim> {
        // (a drain goes in a slab, a dormer on a roof)
        if self.modeller.draining.is_some() || self.modeller.dormer_on.is_some() {
            return None;
        }
        // the size and sill typed in the strip
        let s = self.modeller.placement.of(tool);
        let (w, h, sill) = (s.width, s.height.unwrap_or(if tool == ModelTool::Door { DOOR.1 } else { WINDOW.1 }), if tool == ModelTool::Door { 0.0 } else { s.sill });
        // one that goes to another wall keeps its own
        let (w, h, sill) = self.modeller.rehosting.and_then(|id| self.own_opening(id)).unwrap_or((w, h, sill));
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let d = inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - a;
        let grid = self.modeller.model.grid;
        let mut best: Option<(f64, Aim)> = None;
        for e in self.modeller.model.iter() {
            // a wall, or a framed system (a timber frame wall): what can take an opening
            let (start, end, base, height, thickness) = match e.shape_in_project(&grid) {
                Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => (start, end, base, height, p.total_thickness()),
                Shape::System(s) if s.system_type.as_ref().is_some_and(|t| t.framing.is_some()) => (s.start, s.end, s.base, s.height, s.member.max_element()),
                _ => continue,
            };
            // in a wall along an arc: in the straight one that runs there as the arc does
            if let Some(arc) = e.arc() {
                let origin = grid.origin(e.tile).truncate();
                let points = arc.points(0.0);
                let step = arc.length() / (points.len() - 1) as f64;
                let met = points.windows(2).enumerate().filter_map(|(k, pair)| {
                    let (from, long) = (pair[0] + origin, pair[0].distance(pair[1]));
                    let way = (pair[1] - pair[0]) / long;
                    let local = |v: DVec2| DVec2::new(v.dot(way), v.dot(way.perp()));
                    let (o, dir) = (local(a.truncate() - from).extend(a.z - base), local(d.truncate()).extend(d.z));
                    let t = enter_box(o, dir, DVec3::new(0.0, -thickness / 2.0, 0.0), DVec3::new(long, thickness / 2.0, height))?;
                    Some((t, k as f64 * step + (o + dir * t).x))
                });
                let Some((t, s)) = met.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(t, _)| best.as_ref().is_none_or(|(b, _)| t < b)) else { continue };
                let placed = ((s - w / 2.0).clamp(JAMB, (arc.length() - w - JAMB).max(JAMB)) / ROUND).round() * ROUND;
                let (start, along) = arc.line_at(placed + w / 2.0);
                let opening = Opening { along: placed, sill, width: w, height: h, framing: None };
                best = Some((t, Aim { wall: e.id, opening, hit: a + d * t, start: start + origin, along, across: along.perp(), base, thickness }));
                continue;
            }
            let length = start.distance(end);
            if length <= 0.0 {
                continue;
            }
            let along = (end - start) / length;
            let across = along.perp();
            // the ray in the wall's frame: s along it, c across it, z up from its base
            let local = |q: DVec3| DVec3::new((q.truncate() - start).dot(along), (q.truncate() - start).dot(across), q.z - base);
            let (o, dir) = (local(a), DVec3::new(d.truncate().dot(along), d.truncate().dot(across), d.z));
            let Some(t) = enter_box(o, dir, DVec3::new(0.0, -thickness / 2.0, 0.0), DVec3::new(length, thickness / 2.0, height)) else { continue };
            if best.as_ref().is_some_and(|(b, _)| *b <= t) {
                continue;
            }
            let s = (o + dir * t).x;
            let placed = ((s - w / 2.0).clamp(JAMB, (length - w - JAMB).max(JAMB)) / ROUND).round() * ROUND;
            let aim = Aim { wall: e.id, opening: Opening { along: placed, sill, width: w, height: h, framing: None }, hit: a + d * t, start, along, across, base, thickness };
            best = Some((t, aim));
        }
        best.map(|(_, aim)| aim)
    }

    /// The door, window or opening in a wall that is selected, alone.
    fn walled_opening(&self) -> Option<(ElementId, ModelTool)> {
        let e = self.defined().filter(|e| e.void_form().is_none_or(|f| !f.lying))?;
        let Shape::Point(PointDef { opening: Some(kind), .. }) = &e.shape else { return None };
        Some((e.id, [ModelTool::Door, ModelTool::Window, ModelTool::Void].into_iter().find(|t| opening_kind(*t) == *kind)?))
    }

    /// The width, the height and the sill of opening `id`: above the wall it stands in, else
    /// above the level worked on.
    fn own_opening(&self, id: ElementId) -> Option<(f64, f64, f64)> {
        let model = &self.modeller.model;
        let Shape::Point(p) = model.get(id)?.shape_in_project(&model.grid) else { return None };
        let walls = model.iter().filter(|e| !matches!(e.shape, Shape::Point(_)));
        let stands = walls.flat_map(|w| model.hosted_openings(w)).find(|(e, _)| *e == id).map(|(_, o)| o.sill);
        Some((p.size.x, p.size.z, stands.unwrap_or_else(|| (p.at.z - self.work_plane().0).max(0.0))))
    }

    /// The opening selected goes to the wall clicked next, with its size, its type and its sill.
    fn pick_wall(&mut self) {
        let Some((id, tool)) = self.walled_opening() else { return };
        self.set_model_tool(None);
        self.set_model_tool(Some((tool, "Door")));
        self.modeller.rehosting = self.modeller.tool.map(|_| id);
    }

    /// The click of [`OpeningsExt::pick_wall`]: opening `id` stands in the wall at `aim`.
    fn rehost(&mut self, id: ElementId, aim: Option<Aim>) {
        // beside every wall: it waits for another click
        let Some(aim) = aim else {
            self.modeller.refusal = Some(bim_core::Refusal::NotTouching);
            return;
        };
        let grid = self.modeller.model.grid;
        let level = self.modeller.model.get(aim.wall).and_then(|w| w.level.clone());
        let Some(mut e) = self.modeller.model.get(id).cloned() else { return };
        let Shape::Point(now) = e.shape_in_project(&grid) else { return };
        let o = aim.opening;
        let foot = (aim.start + aim.along * (o.along + o.width / 2.0)).extend(aim.base + o.sill);
        if let Shape::Point(p) = &mut e.shape {
            p.at += foot - now.at;
            p.rotation = aim.along.y.atan2(aim.along.x);
            if p.opening == Some(OpeningKind::Void) {
                p.size.y = aim.thickness;
            }
        }
        e.level = level.or(e.level);
        self.set_model_tool(None);
        match self.modeller.model.edit_connected(vec![e], &[]) {
            Ok(_) => {
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// The level slab a click of the Opening tool lands on, when no wall lies in front of it.
    fn floor_hit(&self, tool: ModelTool, x: f32, y: f32, width: f32, height: f32) -> Option<FaceHit> {
        if tool != ModelTool::Void {
            return None;
        }
        let hit = self.cast_in_hit(x, y, width, height)?;
        self.modeller.model.get(hit.host).filter(|e| crate::voids::is_level_slab(e))?;
        // a framed wall in front of it takes the opening
        let to_screen = self.camera.view_proj(width / height) * self.model_matrix();
        let depth = |q: DVec3| to_screen.project_point3(q.as_vec3()).z;
        self.opening_at(tool, x, y, width, height).is_none_or(|aim| depth(hit.point) < depth(aim.hit)).then_some(hit)
    }

    /// A click of the Door or Window tool: a door or window is placed, an element of its own. On
    /// a wall it stands in the wall, where the opening showed, and cuts its opening there; away
    /// from any wall it stands free, on the level worked on, facing along x. The tool stays on.
    fn place_opening(&mut self, tool: ModelTool, x: f32, y: f32, width: f32, height: f32) {
        if let Some(id) = self.modeller.dormer_on {
            return crate::dormers::DormersExt::place_dormer(self, id, x, y, width, height);
        }
        if let Some(id) = self.modeller.draining {
            return crate::falls::FallsExt::place_drain(self, id, x, y, width, height);
        }
        if let Some(id) = self.modeller.rehosting {
            let aim = self.opening_at(tool, x, y, width, height);
            return self.rehost(id, aim);
        }
        let kind = opening_kind(tool);
        // an opening clicked on a floor goes down through it
        if let Some(hit) = self.floor_hit(tool, x, y, width, height) {
            let s = self.modeller.placement.of(tool);
            let form = bim_core::VoidForm { draft: s.depth, left: s.mirrored, round: s.round, ..Default::default() };
            let at = (hit.point.truncate() / ROUND).round() * ROUND;
            match crate::VoidsExt::void_through(self, hit.host, at, DVec2::new(s.width, s.height.unwrap_or(s.width)), form) {
                Ok(_) => {
                    self.modeller.refusal = None;
                    self.show_modelled();
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        let mut aim = self.opening_at(tool, x, y, width, height);
        // in a wall of an opened file: that one becomes the project's, as when it is dragged
        if let Some(wall) = self.wall_of_file(x, y, width, height).filter(|_| aim.is_none()) {
            let taken = self.source_of(wall).filter(|s| matches!(s.shape, Shape::Planar(_))).ok_or(bim_core::Refusal::OfFile);
            let source = match taken {
                Ok(source) => source,
                Err(refusal) => {
                    self.modeller.refusal = Some(refusal);
                    return;
                }
            };
            // (what the kernel could not make of it is said already)
            if self.take_over(source).is_none() {
                return;
            }
            aim = self.opening_at(tool, x, y, width, height);
            if aim.is_none() {
                self.modeller.refusal = Some(bim_core::Refusal::OpeningOutside);
                return;
            }
        }
        let (z, _, level) = self.work_plane();
        let def = match aim {
            Some(aim) => {
                let o = aim.opening;
                let foot = (aim.start + aim.along * (o.along + o.width / 2.0)).extend(aim.base + o.sill);
                PointDef { at: foot, rotation: aim.along.y.atan2(aim.along.x), size: DVec3::new(o.width, if kind == OpeningKind::Void { aim.thickness } else { LEAF }, o.height), opening: Some(kind), mirrored: tool == ModelTool::Door && self.modeller.placement.of(tool).mirrored, role: Default::default() }
            }
            None => {
                let s = self.modeller.placement.of(tool);
                let (h, sill) = (s.height.unwrap_or(if tool == ModelTool::Door { DOOR.1 } else { WINDOW.1 }), if tool == ModelTool::Door { 0.0 } else { s.sill });
                let Some(p) = self.plane_point(x, y, width, height, z) else { return };
                let p = self.snapped(p, x, y, width, height);
                PointDef { at: DVec3::new(p.x, p.y, z + sill), rotation: 0.0, size: DVec3::new(s.width, if kind == OpeningKind::Void { FREE } else { LEAF }, h), opening: Some(kind), mirrored: tool == ModelTool::Door && s.mirrored, role: Default::default() }
            }
        };
        let name = self.modeller.tool.map_or("Door", |(_, name)| name);
        match self.add_element(name, level, Shape::Point(def)) {
            Ok(_) => self.modeller.refusal = None,
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// The wall of an opened file under the cursor, by its number in the scene.
    fn wall_of_file(&mut self, x: f32, y: f32, width: f32, height: f32) -> Option<u64> {
        let scene = self.model.clone()?;
        let (layer, triangle, _) = self.hit_under(&scene, x, y, width.max(1.0), height.max(1.0)).2?;
        let id = scene.layers[layer].element_at(triangle)?;
        let own = self.models.get(scene.element_key(id).model as usize).is_some_and(|m| Some(m.model.id) == self.modeller.shown);
        let props = scene.element_props(id);
        let is = |word: &str| word.trim().to_ascii_lowercase().starts_with("ifcwall") || word.trim().eq_ignore_ascii_case("walls");
        let of_layer = scene.layers[layer].name.rsplit('/').next().unwrap_or("").to_string();
        let wall = scene.project.walls.contains_key(&id) || is(&of_layer) || props.iter().any(|(k, v)| matches!(k.as_str(), "IfcType" | "IfcClass" | "class" | "category") && is(v));
        (wall && !own).then_some(id)
    }

    /// The face a click of the Cast-in tool at (x, y) lands on: the first face of a wall or a slab
    /// the cursor's ray meets. In a plan it is the face of the wall or slab under the click.
    fn cast_in_hit(&self, x: f32, y: f32, width: f32, height: f32) -> Option<FaceHit> {
        let plan = self.shown_view().is_some_and(|view| self.document.plan(view).is_some());
        if plan {
            let (z, _, _) = self.work_plane();
            return self.cast_in_plan_hit(self.plane_point(x, y, width, height, z)?.truncate());
        }
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let d = inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - a;
        self.modeller.model.face_hit(a, d)
    }

    /// The face a point `at` of a plan stands for: of the wall under it, the side it is nearer to,
    /// at the height typed in the strip above the level worked on; of a slab, its top.
    fn cast_in_plan_hit(&self, at: DVec2) -> Option<FaceHit> {
        let model = &self.modeller.model;
        let top = self.under_in_storey(at)?;
        let Shape::Planar(wall @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) = model.get(top.host)?.shape_in_project(&model.grid) else { return Some(top) };
        let across = (end - start).try_normalize()?.perp();
        let out = if (at - start).dot(across) >= 0.0 { across } else { -across };
        let (z, _, _) = self.work_plane();
        let level = (z + self.modeller.placement.of(ModelTool::CastIn).offset).clamp(base + 0.05, (base + height - 0.05).max(base + 0.05));
        // from beyond the side the click is nearer to, towards the wall
        model.face_hit((at + out * wall.total_thickness()).extend(level), -out.extend(0.0))
    }

    /// What lies under `at` in the storey worked on: a wall of it or its floor. The floor over it,
    /// whose top may lie a little under the next level (a finish goes on it), is passed through.
    fn under_in_storey(&self, at: DVec2) -> Option<FaceHit> {
        let model = &self.modeller.model;
        let (z, storey, _) = self.work_plane();
        let (mut from, mut passed) = (z + storey - 1e-3, false);
        // (a floor with cores is met more than once on the way through)
        for _ in 0..16 {
            let Some(hit) = model.face_hit(at.extend(from), -DVec3::Z) else { break };
            let wall = matches!(model.get(hit.host).map(|e| &e.shape), Some(Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })));
            if wall || hit.point.z <= z + storey / 2.0 {
                return Some(hit);
            }
            (from, passed) = (hit.point.z - 1e-3, true);
        }
        // nothing in the storey: what stands higher, but not the floor over an opening
        if passed { None } else { model.face_hit(at.extend(1.0e4), -DVec3::Z) }
    }

    /// A click of the Cast-in tool: its item goes on the face the click lands on (see
    /// [`OpeningsExt::cast_in_hit`]), held by the element that has it.
    fn place_cast_in(&mut self, x: f32, y: f32, width: f32, height: f32) {
        match self.cast_in_hit(x, y, width, height) {
            Some(hit) => self.place_on(hit),
            None => self.modeller.refusal = Some(bim_core::Refusal::NotTouching),
        }
    }

    /// What the tool on puts on the face `hit`: a cast-in item or a recess.
    fn place_on(&mut self, hit: FaceHit) {
        if self.modeller.tool.is_some_and(|t| t.0 == ModelTool::Recess) {
            self.place_recess_on(hit);
        } else {
            self.place_cast_in_on(hit);
        }
    }

    /// The recess a click on `hit` makes, in the kind and sizes of the right pane.
    fn recess_on(&self, hit: &FaceHit) -> Result<bim_core::Element, bim_core::Refusal> {
        let s = self.modeller.placement.of(ModelTool::Recess);
        let size = DVec3::new(s.width, s.depth, s.height.unwrap_or(s.cast_in.usual().z));
        let model = &self.modeller.model;
        let level = model.get(hit.host).and_then(|h| h.level.clone());
        let word = crate::placement::cast_in_label(s.cast_in, crate::app::generated_language());
        let number = model.iter().filter(|e| e.cast_in.as_ref().is_some_and(|c| c.kind == s.cast_in)).count() + 1;
        model.recess_at(&model.grid, s.cast_in, size, s.neck, hit, &model.free_name(word, number), level)
    }

    fn place_recess_on(&mut self, hit: FaceHit) {
        match self.recess_on(&hit).and_then(|e| self.modeller.model.add(e)) {
            Ok(_) => {
                self.modeller.refusal = None;
                self.show_modelled();
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// The Cast-in tool on the wall or slab under the point (x, y) of a plan.
    fn place_cast_in_plan(&mut self, at: DVec2) {
        match self.cast_in_plan_hit(at) {
            Some(hit) => self.place_on(hit),
            None => self.modeller.refusal = Some(bim_core::Refusal::NotTouching),
        }
    }

    /// The item of the Cast-in tool, in the kind and sizes of its strip, put on `hit`: its axis
    /// square to the face and into the host, its outer end flush with the face.
    fn place_cast_in_on(&mut self, hit: FaceHit) {
        let s = self.modeller.placement.of(ModelTool::CastIn);
        let size = DVec3::new(s.width, s.depth, s.height.unwrap_or(s.cast_in.usual().z));
        let grid = self.modeller.model.grid;
        let level = self.modeller.model.get(hit.host).and_then(|h| h.level.clone());
        let made = self.modeller.model.cast_in_at(&grid, s.cast_in, size, &hit, "", level);
        let result = made.and_then(|mut element| {
            // named for what it is and its designation, numbered per class: Threaded coupler M30 1
            let word = crate::placement::cast_in_label(s.cast_in, crate::app::generated_language());
            let designation = element.cast_in.as_ref().map(|c| c.designation.clone()).unwrap_or_default();
            let number = self.modeller.model.iter().filter(|e| e.class() == element.class()).count() + 1;
            element.name = self.modeller.model.free_name(&format!("{word} {designation}"), number);
            self.modeller.model.add(element)
        });
        match result {
            Ok(_) => {
                self.modeller.refusal = None;
                self.show_modelled();
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// A door or a window of `tool` placed by its numbers and not by a click: the middle of its
    /// foot at (x, y) on the level worked on (a window its sill above it), its width running at
    /// `rotation` (radians from the x axis), with the sizes of the strip; a door hung the other
    /// way with `mirrored` (as the strip says when not given). It cuts the walls it stands in, as
    /// one clicked does.
    fn place_opening_at(&mut self, tool: ModelTool, x: f64, y: f64, rotation: f64, mirrored: Option<bool>) {
        let kind = opening_kind(tool);
        let (z, _, level) = self.work_plane();
        let s = self.modeller.placement.of(tool);
        let (h, sill) = (s.height.unwrap_or(if tool == ModelTool::Door { DOOR.1 } else { WINDOW.1 }), if tool == ModelTool::Door { 0.0 } else { s.sill });
        let def = PointDef { at: DVec3::new(x, y, z + sill), rotation, size: DVec3::new(s.width, if kind == OpeningKind::Void { FREE } else { LEAF }, h), opening: Some(kind), mirrored: tool == ModelTool::Door && mirrored.unwrap_or(s.mirrored), role: Default::default() };
        let name = self.modeller.tool.map_or("Door", |(_, name)| name);
        match self.add_element(name, level, Shape::Point(def)) {
            Ok(_) => self.modeller.refusal = None,
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }
}

/// Where a ray from `o` along `d` enters the box from `lo` to `hi` (as a multiple of `d`), if it
/// meets it in front of `o`.
fn enter_box(o: DVec3, d: DVec3, lo: DVec3, hi: DVec3) -> Option<f64> {
    let (mut near, mut far) = (0.0f64, f64::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-12 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
        near = near.max(t0.min(t1));
        far = far.min(t0.max(t1));
    }
    (near <= far).then_some(near)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_enters_a_box_where_it_meets_it() {
        let lo = DVec3::ZERO;
        let hi = DVec3::ONE;
        assert_eq!(enter_box(DVec3::new(0.5, 0.5, 5.0), -DVec3::Z, lo, hi), Some(4.0));
        assert_eq!(enter_box(DVec3::new(2.0, 0.5, 5.0), -DVec3::Z, lo, hi), None);
        assert_eq!(enter_box(DVec3::new(0.5, 0.5, -5.0), -DVec3::Z, lo, hi), None, "behind");
    }
}
