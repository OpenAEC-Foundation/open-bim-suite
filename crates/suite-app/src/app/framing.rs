use super::*;

impl App {
    pub fn model_matrix(&self) -> Mat4 {
        match (&self.model, self.flip_up) {
            (Some(m), true) if m.source_y_up => Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            (Some(_), true) => Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
            _ => Mat4::IDENTITY,
        }
    }

    /// The point of the work plane under the cursor (scene coordinates).
    pub fn plane_point(&self, x: f32, y: f32, width: f32, height: f32, z: f64) -> Option<glam::DVec3> {
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let b = inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3();
        let d = b - a;
        if d.z.abs() < 1e-12 {
            return None;
        }
        let t = (z - a.z) / d.z;
        (t >= 0.0).then(|| a + d * t)
    }

    /// Lets the camera animation under way run to its end at once.
    pub fn finish_animation(&mut self) {
        if let Some((_, to, _)) = self.anim.take() {
            self.camera = to;
        }
    }

    pub fn aspect(&self) -> f32 {
        self.viewport_size.0 / self.viewport_size.1.max(1.0)
    }

    pub fn fit(&mut self) {
        if self.active_doc_sheet.is_some() {
            self.sheet_zoom = 1.;
            self.sheet_pan = [0.; 2];
            return;
        }
        self.anim = None;
        self.camera = self.fitted(self.camera);
    }

    /// `fit` for a film: the model fills the picture, and stays in it while the camera goes round.
    pub fn fit_close(&mut self, turning: bool) {
        self.fit();
        if self.active_doc_sheet.is_some() {
            return;
        }
        if let Some(b) = self.fit_bounds() {
            self.camera.fit_close(&b, self.aspect(), 0.85, turning);
        }
    }

    /// `camera` framing the whole model.
    pub fn fitted(&self, mut camera: Camera) -> Camera {
        if let Some(b) = self.fit_bounds() {
            camera.fit(&b, self.aspect());
        }
        camera
    }

    /// The box Fit frames: the models shown, else all there is to frame.
    pub fn fit_bounds(&self) -> Option<Bounds> {
        let part = || self.preview_shown().map(|p| p.model.bounds).filter(|b| b.is_valid());
        self.visible_model_bounds().or_else(|| self.framing_bounds()).or_else(part)
    }

    /// Fit visible source models in their scene positions. Use the source boxes so fitting
    /// a large federation remains proportional to the number of models, not its vertices.
    fn visible_model_bounds(&self) -> Option<Bounds> {
        if self.explode_bounds.is_some() || self.models.iter().all(|e| e.visible) {
            return None;
        }
        let scene = self.model.as_ref()?;
        let mut first = 0;
        let mut bounds = Bounds::empty();
        for entry in &self.models {
            let pivot = entry.model.origins.first().map_or(Vec3::ZERO, |o| o.shift.as_vec3());
            let placed = scene.origins.get(first).filter(|_| !entry.model.origins.is_empty())
                .map_or(entry.placed.moved.as_vec3(), |o| o.shift.as_vec3());
            first += entry.model.origins.len().max(1);
            if !entry.visible || !entry.model.bounds.is_valid() {
                continue;
            }
            let transform = self.model_matrix() * Mat4::from_translation(placed)
                * Mat4::from_rotation_z(entry.placed.turned.to_radians() as f32)
                * Mat4::from_translation(-pivot);
            let visible = transform_bounds(&entry.model.bounds, &transform);
            bounds.extend(visible.min);
            bounds.extend(visible.max);
        }
        bounds.is_valid().then_some(bounds)
    }

    /// Keeps the depth drawn reaching the whole model from wherever the view looks. The near and
    /// far planes hang on the radius of what was framed last (a selection, a view, a clash) about
    /// the point looked at: zoomed in on that, the rest of the model was cut away.
    pub fn keep_reach(&mut self) {
        self.camera.cut_at_eye = self.front_cut;
        if let Some(b) = self.framing_bounds() {
            let reach = b.radius() + self.camera.target.distance(Vec3::from_array(b.center()));
            if reach.is_finite() {
                self.camera.scene_radius = self.camera.scene_radius.max(reach);
            }
        }
    }

    /// What fitting the view frames (world space): the model, without a few small things that
    /// stand far from the rest of it at rest (`ExplodeIndex::framed`). They stay in the model;
    /// zooming to them shows them.
    /// What the layers that are switched on cover (world space); none when every layer is on,
    /// or none is.
    pub fn shown_layer_bounds(&self) -> Option<Bounds> {
        if self.layer_bounds.len() != self.visible.len() || self.visible.iter().all(|on| *on) {
            return None;
        }
        let mut b = Bounds::empty();
        for layer in self.layer_bounds.iter().zip(&self.visible).filter(|(layer, on)| **on && layer.is_valid()).map(|(layer, _)| layer) {
            b.extend(layer.min);
            b.extend(layer.max);
        }
        b.is_valid().then(|| transform_bounds(&b, &self.model_matrix()))
    }

    pub fn framing_bounds(&self) -> Option<Bounds> {
        let at_rest = self.explode_bounds.is_none();
        let current = |i: &&Arc<ExplodeIndex>| self.model.as_ref().is_some_and(|m| i.rest() == m.bounds);
        let framed = match self.explode_index.as_ref().filter(|_| at_rest).filter(current).and_then(|i| i.framed()) {
            Some(framed) => Some(transform_bounds(&framed, &self.model_matrix())),
            None => self.world_bounds(),
        };
        // with layers or whole models switched off: what is in sight, not what is only read
        let framed = if at_rest { self.shown_layer_bounds().or(framed) } else { framed };
        // the grid lines shown too, with their bubbles: a model just begun may hold only them
        let grids = self.model.as_ref().filter(|_| self.grids_shown()).map(|m| m.project.grids.as_slice()).unwrap_or_default();
        if grids.is_empty() {
            return framed;
        }
        let mut b = framed.unwrap_or_else(Bounds::empty);
        for g in grids {
            for p in g.points() {
                b.extend([p[0] - GRID_MARGIN, p[1] - GRID_MARGIN, p[2]]);
                b.extend([p[0] + GRID_MARGIN, p[1] + GRID_MARGIN, p[2]]);
            }
        }
        b.is_valid().then_some(b)
    }

    /// The model's bounds in world space (after the up-axis override), as drawn: pulled apart
    /// by the exploded view, and without what is switched off.
    pub fn world_bounds(&self) -> Option<Bounds> {
        let model = self.model.as_ref()?;
        // an empty model (one to model in) has no bounds yet
        // with layers or whole models switched off: what is in sight. A model that is only read
        // (a page reads its small models ahead) or that the user hid does not stretch the views,
        // the section box, the levels or the grids to where it lies.
        self.explode_bounds.or_else(|| self.shown_layer_bounds()).or_else(|| model.bounds.is_valid().then(|| transform_bounds(&model.bounds, &self.model_matrix())))
    }

    /// The offset (world) of vertex `i` of layer `l` in the exploded view.
    pub fn explode_offset(&self, l: usize, i: u32) -> Vec3 {
        let unit = self.explode_index.as_ref().map_or(0, |e| e.unit(l, i));
        self.explode_offsets.get(unit).map_or(Vec3::ZERO, |o| Vec3::new(o[0], o[1], o[2]))
    }

    /// Recomputes where the units of the exploded view are drawn, after its switch, mode or
    /// amounts, or the up axis changed; the far plane makes room for the model pulled apart.
    pub fn update_explode(&mut self) {
        let Some(index) = self.explode_index.clone() else { return };
        let amount = if self.explode_on { self.explode.map(|v| v / 100.0) } else { [0.0; 3] };
        let mm = self.model_matrix();
        self.explode_offsets = Arc::new(index.offsets(self.explode_mode, amount, &mm));
        self.explode_bounds = (amount != [0.0; 3]).then(|| index.bounds(&self.explode_offsets, &mm)).filter(Bounds::is_valid);
        if let Some(b) = self.world_bounds() {
            self.camera.scene_radius = self.camera.scene_radius.max(b.radius());
        }
        self.update_units();
    }

    /// World bounds of the selected triangles.
    pub fn selection_bounds(&self) -> Option<Bounds> {
        let model = self.model.as_ref()?;
        let mm = self.model_matrix();
        let mut b = Bounds::empty();
        for &(l, first, count) in &self.selection {
            let layer = model.layers.get(l)?;
            for &i in layer.indices.get(first as usize..(first + count) as usize)? {
                let at = 3 * i as usize;
                if let Some(p) = layer.positions.get(at..at + 3) {
                    b.extend((mm.transform_point3(Vec3::new(p[0], p[1], p[2])) + self.explode_offset(l, i)).to_array());
                }
            }
        }
        // structural objects: their point or segment box (a load's: its member's), moved with
        // their unit
        for &id in &self.structural.selected {
            let Some(item) = model.structural_item(id) else { continue };
            let Some(at_rest) = item.bounds(&model.origins) else { continue };
            let unit = item.unit_key().and_then(|u| self.explode_index.as_ref()?.structural_unit(u));
            let o = unit.and_then(|u| self.explode_offsets.get(u as usize)).map_or(Vec3::ZERO, |o| Vec3::new(o[0], o[1], o[2]));
            let w = transform_bounds(&at_rest, &mm);
            b.extend((Vec3::from(w.min) + o).to_array());
            b.extend((Vec3::from(w.max) + o).to_array());
        }
        b.is_valid().then_some(b)
    }

    /// The world bounds of what is shown when some of the model is hidden; None when nothing is.
    fn shown_bounds(&self) -> Option<Bounds> {
        let index = self.explode_index.as_ref()?;
        let hidden = |u: usize| self.units.get(u).is_some_and(|s| (s[3] as u8) & UNIT_HIDDEN != 0);
        if !(1..index.len()).any(hidden) {
            return None;
        }
        let m = self.model_matrix();
        let mut out = Bounds::empty();
        for u in (1..index.len()).filter(|&u| !hidden(u)) {
            if let Some(b) = index.unit_bounds(u as u32) {
                let w = transform_bounds(&b, &m);
                out.extend(w.min);
                out.extend(w.max);
            }
        }
        out.is_valid().then_some(out)
    }

    /// The section box when it is on.
    pub fn active_section(&self) -> Option<SectionBox> {
        self.section.filter(|_| self.section_on)
    }

    /// Shows a saved view, animated: its camera (a 3D view's eye and lens, the direction of a
    /// section or elevation, from above for a plan) and what it shows (a 3D view's section box,
    /// a section's crop, a plan's range from the view depth up to the cut plane) as the section
    /// box.
    pub fn apply_view(&mut self, i: usize) {
        let Some(view) = self.model.as_ref().and_then(|m| m.views.get(i).cloned()) else { return };
        // a plan, section, elevation or detail whose drawing is read opens as that drawing, as
        // its sheets show it (until then, and for a 3D view: the model as the view cuts it)
        if let Some(path) = view.drawing.as_deref().filter(|p| self.document.plan(p).is_some() || self.document.section(p).is_some()) {
            self.active_view = Some(i);
            self.open_plan(path);
            return;
        }
        // the view shown chosen again: the whole model again, as its materials draw it
        if self.active_view == Some(i) && self.active_plan.is_none() {
            self.active_view = None;
            self.update_units();
            return;
        }
        // a saved view of the model shows in the 3D view's tab, with what it leaves out (so
        // the camera frames what it shows)
        self.load_view(None);
        let before = self.active_view.replace(i);
        self.update_units();
        if !self.show_view(&view) {
            self.active_view = before;
            self.update_units();
        } else {
            // in its visual style
            if let Some(style) = view.style {
                self.set_mode(match style {
                    crate::model::ViewStyle::Wireframe => RenderMode::Wireframe,
                    crate::model::ViewStyle::HiddenLine => RenderMode::HiddenLine,
                    crate::model::ViewStyle::Shaded => RenderMode::Solid,
                    crate::model::ViewStyle::ShadedEdges => RenderMode::SolidEdges,
                });
            }
            // and with the shadows of the sun, or without
            if let Some(shadows) = view.shadows {
                self.sun.on = shadows;
            }
        }
    }

    /// Shows a view: its section box or plan range and its camera, animated; false without a
    /// model to show.
    pub(in crate::app) fn show_view(&mut self, view: &crate::model::SavedView) -> bool {
        // views are in the file's coordinates, of the model at rest
        if self.flip_up {
            self.flip_up = false;
            self.section = None;
        }
        if self.explode_on {
            self.explode_on = false;
            self.update_explode();
        }
        let world = match (self.world_bounds(), view.plan) {
            (Some(world), _) => world,
            // nothing drawn yet: a plan still looks down at its level, 20 m around the origin
            (None, Some(plan)) => crate::model::Bounds { min: [-10.0, -10.0, plan.low], max: [10.0, 10.0, plan.high.max(plan.low + 0.01)] },
            (None, None) => return false,
        };
        let clip = match (view.plan, view.clip) {
            (Some(plan), crop) => {
                // within its crop, where it has one
                let mut b = crop.unwrap_or_else(|| SectionBox::around(&world));
                b.min.z = plan.low;
                b.max.z = plan.high.max(plan.low + 0.01);
                Some(b)
            }
            (None, Some(c)) => Some(c.clamped_to(&world)),
            _ => None,
        };
        if clip.is_some() {
            self.section = clip;
        }
        self.section_on = clip.is_some();
        // what it shows: its box, else what it does not leave out
        let frame = clip.map(|c| c.world_bounds()).or_else(|| self.shown_bounds()).unwrap_or(world);

        let max_pitch = 89.9f32.to_radians();
        let (yaw, pitch) = match (view.plan, view.camera) {
            (Some(plan), _) => if plan.from_below { ViewPreset::Bottom } else { ViewPreset::Top }.orientation(),
            (None, Some(c)) => {
                let f = Vec3::from_array(c.forward);
                ((-f.y).atan2(-f.x), (-f.z).clamp(-1.0, 1.0).asin())
            }
            _ => ViewPreset::Iso.orientation(),
        };
        let mut to = self.camera;
        to.yaw = yaw;
        to.pitch = pitch.clamp(-max_pitch, max_pitch);
        to.fov_y = 45f32.to_radians();
        match view.camera.filter(|c| c.perspective) {
            // a camera: its own eye and lens
            Some(c) => {
                let (eye, f) = (Vec3::from_array(c.eye), Vec3::from_array(c.forward));
                let d = (Vec3::from_array(frame.center()) - eye).dot(f).max(1.0);
                to.ortho = false;
                to.target = eye + f * d;
                to.distance = d;
                to.scene_radius = world.radius();
                if let Some(fov) = c.fov_y {
                    to.fov_y = fov.clamp(10f32.to_radians(), 120f32.to_radians());
                }
            }
            // Revit's other views are orthographic
            None => {
                to.ortho = true;
                to.fit(&frame, self.aspect());
            }
        }
        self.anim = Some((self.camera, to, Instant::now()));
        true
    }

    /// Turns the camera to (yaw, pitch) and frames the model, animated.
    pub fn turn_to(&mut self, yaw: f32, pitch: f32) {
        let mut to = self.camera;
        to.yaw = yaw;
        to.pitch = pitch.clamp(-89.9f32.to_radians(), 89.9f32.to_radians());
        let to = self.fitted(to);
        self.anim = Some((self.camera, to, Instant::now()));
    }
}

/// How far past a grid line's end Zoom All looks: its run past the end and its bubble.
const GRID_MARGIN: f32 = 2.0;
