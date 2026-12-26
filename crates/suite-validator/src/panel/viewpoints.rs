use super::*;

#[easy_ext::ext(ViewpointsExt)]
pub impl App {
    /// The elements of the model by GlobalId, worked out once per model.
    fn collab_guids(&mut self) -> Arc<HashMap<String, u64>> {
        let Some(model) = self.model.clone() else { return Arc::default() };
        if let Some((id, known)) = &self.collab.guids {
            if *id == model.id {
                return known.clone();
            }
        }
        let index: HashMap<String, u64> = model.props.iter().filter_map(|(&id, props)| Some((field(props, "GlobalId")?.into_owned(), id))).collect();
        let index = Arc::new(index);
        self.collab.guids = Some((model.id, index.clone()));
        index
    }

    fn collab_guid_of(&self, id: u64) -> Option<String> {
        self.model.as_ref()?.props.get(&id).and_then(|p| field(p, "GlobalId")).map(String::from)
    }

    /// The model's place in the world: BCF's coordinates are the model's own, in metres.
    fn collab_to_display(&self, world: [f64; 3]) -> Vec3 {
        let world = DVec3::from_array(world);
        self.model.as_ref().and_then(|m| m.origins.first().copied()).map_or(world, |o| o.display(world)).as_vec3()
    }

    fn collab_to_world(&self, display: Vec3) -> [f64; 3] {
        let display = display.as_dvec3();
        self.model.as_ref().and_then(|m| m.origins.first().copied()).map_or(display, |o| o.world(display)).to_array()
    }

    /// Selects these elements and nothing else.
    fn collab_select(&mut self, ids: impl IntoIterator<Item = u64>) {
        self.sel.clear();
        self.sel.extend(ids.into_iter().map(Pickable::Element));
        self.selection_changed();
    }

    /// Moves the camera so the selection fills the view.
    fn collab_frame_selection(&mut self) {
        if let Some(bounds) = self.selection_bounds() {
            let mut to = self.camera;
            to.fit(&bounds, self.aspect());
            self.anim = Some((self.camera, to, Instant::now()));
        }
    }

    /// Shows the element of a finding as the panel's choice for a click asks: only selected,
    /// the camera close on it, alone, or in a section box.
    fn collab_show_finding(&mut self, model: &Model, id: u64) {
        if self.collab.isolate {
            self.show_all_elements();
        }
        self.collab.pointed = vec![(id, false)];
        self.collab_select([id]);
        match self.collab.on_click {
            OnClick::Nothing => {}
            OnClick::Isolate => {
                self.isolate_selection();
                self.collab_frame_finding(model, id);
            }
            OnClick::Zoom | OnClick::Box => self.collab_frame_finding(model, id),
        }
    }

    /// Close on the finding: room around its element, as much as the element is large (a door
    /// shows its wall and floor, a wall the rooms beside it), the camera on that from outside
    /// the building, on a side the element shows from. With the section box chosen a box cuts
    /// there: the automatic one, as a clash's, which the next pick takes away.
    fn collab_frame_finding(&mut self, model: &Model, id: u64) {
        let Some(bounds) = self.selection_bounds() else { return };
        let (lo, hi) = (Vec3::from_array(bounds.min), Vec3::from_array(bounds.max));
        let margin = Vec3::splat(((hi - lo).length() * 0.5 * FINDING_ROOM).clamp(FINDING_ROOM_MIN, FINDING_ROOM_MAX));
        let cut = crate::section::SectionBox::around(&crate::model::Bounds { min: (lo - margin).to_array(), max: (hi + margin).to_array() });
        if self.collab.on_click == OnClick::Box {
            self.section = Some(cut);
            self.section_on = true;
            self.collab.clash_cut = Some(cut);
        }
        let mut view = self.camera;
        view.fit(&cut.world_bounds(), self.aspect());
        let full = self.fitted(self.camera);
        let centre = Vec3::from_array(bounds.center());
        let outward = centre - full.target;
        if outward.truncate().length() > full.scene_radius * 0.001 {
            view.yaw = outward.y.atan2(outward.x);
        }
        view.pitch = 20_f32.to_radians();
        let fallback = view;
        // points on its real faces, spread by area: a door leaf counts for more than its handle,
        // though that has more triangles. Each with the way its face looks
        const SAMPLES: usize = 24;
        let matrix = self.model_matrix();
        let mut faces: Vec<([Vec3; 3], f32)> = Vec::new();
        let mut area = 0.0;
        for &(layer, first, count) in &self.selection {
            let mesh = &model.layers[layer];
            for face in mesh.indices.get(first as usize..(first + count) as usize).unwrap_or_default().chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| {
                    let at = 3 * face[k] as usize;
                    matrix.transform_point3(Vec3::from_slice(&mesh.positions[at..at + 3])) + self.explode_offset(layer, face[k])
                });
                area += (b - a).cross(c - a).length() * 0.5;
                faces.push(([a, b, c], area));
            }
        }
        let samples: Vec<(Vec3, Vec3)> = (0..SAMPLES).filter_map(|k| {
            let upto = area * (k as f32 + 0.5) / SAMPLES as f32;
            let ([a, b, c], _) = *faces.get(faces.partition_point(|f| f.1 < upto))?;
            // somewhere else on the face each time: a wall is only a few large ones
            let (mut u, mut v) = ((k as f32 * 0.754_877_7 + 0.33).fract(), (k as f32 * 0.569_840_3 + 0.33).fract());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            Some((a + (b - a) * u + (c - a) * v, (b - a).cross(c - a).normalize_or_zero()))
        }).collect();
        // how much of the element shows from a view: its points that nothing stands before, each
        // for as much as its face is turned to the eye. `best`: a view that cannot do better with
        // nothing before it is not looked into
        let shows = |app: &mut App, view: &crate::viewport::camera::Camera, best: f32| -> f32 {
            let eye = view.eye();
            let worth = |(p, n): &(Vec3, Vec3)| 0.15 + 0.85 * n.dot((*p - eye).normalize_or_zero()).abs();
            if samples.iter().map(worth).sum::<f32>() <= best {
                return 0.0;
            }
            let projection = view.view_proj(app.aspect());
            samples.iter().filter(|(p, _)| {
                let clip = projection * p.extend(1.0);
                let at = clip.truncate() / clip.w;
                clip.w > 0.0 && at.x.abs() <= 1.0 && at.y.abs() <= 1.0 && (0.0..=1.0).contains(&at.z) && {
                    let (_, _, hit) = app.cast_from_view(model, projection, at.x, at.y);
                    hit.is_some_and(|(l, t, _)| model.layers[l].element_at(t) == Some(id))
                }
            }).map(worth).sum()
        };
        // the distance stays, the place to look from is where most shows: all round, from low to
        // high and from below, then a little beside the best of those. From outside and slightly
        // above goes first, and wins where another is hardly better
        let (mut chosen, mut most) = (fallback, 0.0_f32);
        let mut look_from = |app: &mut App, yaw: f32, pitch: f32, chosen: &mut crate::viewport::camera::Camera, most: &mut f32| {
            view.yaw = yaw;
            view.pitch = pitch.clamp(-1.4, 1.4);
            let seen = shows(app, &view, *most * 1.05);
            if seen > *most * 1.05 {
                (*chosen, *most) = (view, seen);
            }
        };
        for pitch in [20_f32, 45., 5., 70., -25.] {
            for angle in [0_f32, 45., -45., 90., -90., 135., -135., 180.] {
                look_from(self, fallback.yaw + angle.to_radians(), pitch.to_radians(), &mut chosen, &mut most);
            }
        }
        let near = chosen;
        if most > 0.0 {
            for (angle, pitch) in [(22.5_f32, 0.0_f32), (-22.5, 0.0), (0.0, 12.0), (0.0, -12.0), (22.5, 12.0), (-22.5, 12.0)] {
                look_from(self, near.yaw + angle.to_radians(), near.pitch + pitch.to_radians(), &mut chosen, &mut most);
            }
        }
        self.anim = Some((self.camera, chosen, Instant::now()));
    }

    /// What a clash test can take as a side, worked out once per model and language: everything,
    /// the structure and the services, each model, each layer and each class of the model.
    fn collab_refresh_sides(&mut self) {
        let l = self.collab.language;
        // a coordination file brought its issues: they come in, unless issues are being worked on
        if self.collab.issues.topics.is_empty() && !self.collab.issues_changed {
            if let Some((path, issues)) = crate::loaders::take_file_issues() {
                let count = issues.topics.len();
                self.collab.issues = issues;
                self.collab.issues_path = None;
                self.collab.topic = None;
                self.collab_clear_markup();
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.collab_note(Tone::Success, format!("{count} {} {name}", l.text("issues uit", "issues from")));
            }
        }
        let key = self.model.as_ref().map(|m| (m.id, l));
        if self.collab.sides_for == key && !self.collab.sides.is_empty() && self.collab.model_names.len() == self.models.len() {
            return;
        }
        let mut sides = vec![
            Side { label: l.text("Alles", "Everything").to_string(), selector: Selector::default() },
            Side { label: l.text("Constructie", "Structure").to_string(), selector: Selector::classes(&crate::collab::rules::STRUCTURE) },
            Side { label: l.text("Installaties", "Services").to_string(), selector: Selector::classes(&crate::collab::rules::SERVICES) },
            Side { label: l.text("Bouwkundig", "Architecture").to_string(), selector: Selector::classes(&crate::collab::rules::ARCHITECTURE) },
        ];
        if let Some(model) = &self.model {
            if self.models.len() > 1 {
                for entry in &self.models {
                    let name = entry.model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    sides.push(Side { label: format!("{}: {name}", l.text("Model", "Model")), selector: Selector { models: vec![name], ..Selector::default() } });
                }
            }
            for layer in model.layers.iter().filter(|layer| !layer.elements.is_empty()) {
                sides.push(Side { label: format!("{}: {}", l.text("Laag", "Layer"), layer.name), selector: Selector { layers: vec![layer.name.clone()], ..Selector::default() } });
            }
            let classes: std::collections::BTreeSet<std::borrow::Cow<str>> = model.props.values().filter_map(|p| field(p, "IfcType")).collect();
            for class in classes {
                sides.push(Side { label: format!("{}: {class}", l.text("Klasse", "Class")), selector: Selector::classes(&[&*class]) });
            }
        }
        self.collab.model_names = self.models.iter().enumerate().map(|(k, e)| Choice(k, e.model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())).collect();
        self.collab.sides = sides;
        self.collab.sides_for = key;
    }

    /// Goes to elements a list names: selects them, alone when the panel isolates, and frames
    /// them.
    fn collab_go_to_impl(&mut self, ids: impl IntoIterator<Item = u64>) {
        if self.collab.isolate {
            self.show_all_elements();
        }
        self.collab_select(ids);
        if self.collab.isolate {
            self.isolate_selection();
        }
        self.collab_frame_selection();
    }

    /// The shortest distances to draw, each from the one element to the other: those of the
    /// clashes a picture is taken of, else of the clash picked, else of the group open.
    fn collab_nearest(&self) -> Vec<[Vec3; 2]> {
        // so many lines are still read; a group of more is looked at clash by clash
        const MOST: usize = 60;
        let state = &self.collab;
        let of = |c: &ClashRow| c.nearest.map(|pair| pair.map(Vec3::from_array));
        if state.clash_shot_back.is_some() {
            return state.clash_shots.first().map(|(_, rows)| rows.iter().filter_map(of).take(MOST).collect()).unwrap_or_default();
        }
        match (state.clash.and_then(|k| state.clashes.get(k)), state.open_group) {
            (Some(clash), _) => of(clash).into_iter().collect(),
            (None, Some(g)) => state.clashes.iter().filter(|c| c.group == g).filter_map(of).take(MOST).collect(),
            _ => Vec::new(),
        }
    }

    /// The length of each of those distances: where it is written, half way, and the text.
    fn collab_lengths_impl(&self) -> Vec<(Vec3, String)> {
        let matrix = self.model_matrix();
        self.collab_nearest().into_iter().map(|[p, q]| (matrix.transform_point3((p + q) * 0.5), format!("{} mm", (p.distance(q) * 1000.0).round()))).collect()
    }

    /// The lines the 3D view draws for the clash picked: a cross where its elements clash, and
    /// the gap between them. (The edges of the elements: `App::pointed_edges`.)
    fn collab_marks_impl(&self) -> Vec<crate::views3d::Colored> {
        const AT: [u8; 4] = [255, 140, 0, 255];
        const ROUTE: [u8; 4] = [20, 150, 60, 255];
        const NEAREST: [u8; 4] = [200, 30, 200, 255];
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        let matrix = self.model_matrix();
        let world = |p: Vec3| matrix.transform_point3(p).to_array();
        let mut lines = Vec::new();
        // the walk of the room picked to its way out, a little above the floor
        if let Some(walk) = self.collab.route_shown.and_then(|id| self.collab.routes.get(&id)) {
            let up = |p: &[f32; 3]| world(Vec3::from_array(*p) + Vec3::Z * 0.1);
            lines.extend(walk.windows(2).map(|w| ([up(&w[0]), up(&w[1])], ROUTE)));
        }
        // clashes on clearance: the line across the gap, between the two nearest points
        lines.extend(self.collab_nearest().into_iter().map(|[p, q]| ([world(p), world(q)], NEAREST)));
        let Some(clash) = self.collab.clash.and_then(|k| self.collab.clashes.get(k)) else { return lines };
        let at = Vec3::from_array(clash.at);
        let reach = model.element_bounds(clash.a).map_or(0.3, |b| (b.radius() * 0.08).clamp(0.08, 0.5));
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            lines.push(([world(at - axis * reach), world(at + axis * reach)], AT));
        }
        lines
    }

    /// Shows a viewpoint: what it hides, selects and cuts, from where it looks.
    /// Takes away the dimensions and remarks an issue's viewpoint drew, with what was measured
    /// over them; what was measured while no issue drew any stays.
    fn collab_clear_markup(&mut self) {
        if std::mem::take(&mut self.collab.markup) {
            self.measure.results.clear();
            self.measure.picks.clear();
        }
    }

    fn collab_show_viewpoint(&mut self, view: &Viewpoint) {
        let guids = self.collab_guids();
        let ids = |list: &[String]| -> Vec<u64> { list.iter().filter_map(|g| guids.get(g).copied()).collect() };
        self.show_all_elements();
        let exceptions = ids(&view.exceptions);
        if !exceptions.is_empty() {
            if view.default_visibility {
                let hidden = exceptions.iter().map(|&id| self.unit_key(crate::explode::UnitOwner::Element(id))).collect();
                self.hidden = Arc::new(hidden);
                self.update_units();
            } else {
                self.collab_select(exceptions);
                self.isolate_selection();
            }
        }
        let coloring: Vec<(String, Vec<u64>)> = view.coloring.iter().map(|(color, list)| (color.clone(), ids(list))).collect();
        self.collab_select(ids(&view.selection));
        self.colour_as_viewpoint(&coloring);
        // the panel isolates what is clicked: the issue's own elements alone
        if self.collab.isolate && view.exceptions.is_empty() && !view.selection.is_empty() && !self.sel.is_empty() {
            self.isolate_selection();
        }
        // its dimensions and remarks come back in place of what was measured; those of the issue
        // shown before go, also when this one has none
        self.collab_clear_markup();
        if !(view.lines.is_empty() && view.notes.is_empty() && view.marks.is_empty()) {
            let lines = view.lines.iter().map(|(from, to)| crate::measure::Measurement::Distance(crate::measure::geometry::Distance { p1: self.collab_to_display(*from), p2: self.collab_to_display(*to), extensions: Vec::new() }));
            let notes = view.notes.iter().map(|(at, text)| crate::measure::Measurement::Note { at: self.collab_to_display(*at), text: text.clone() });
            let marks = view.marks.iter().filter_map(|(kind, points)| Some(crate::measure::Measurement::Mark { kind: crate::measure::MarkKind::parse(kind)?, points: points.iter().map(|p| self.collab_to_display(*p)).collect() }));
            self.measure.results = lines.chain(notes).chain(marks).collect();
            self.collab.markup = true;
        }
        // A clash viewpoint carries six outward-facing planes around its local section.
        let mut lo = Vec3::splat(f32::NEG_INFINITY);
        let mut hi = Vec3::splat(f32::INFINITY);
        if view.clipping_planes.len() == 6 {
            for plane in &view.clipping_planes {
                let n = Vec3::from_array(plane.direction.map(|v| v as f32)).normalize_or_zero();
                let p = self.collab_to_display(plane.location);
                for k in 0..3 {
                    if n[k] > 0.999999 { hi[k] = p[k]; }
                    if n[k] < -0.999999 { lo[k] = p[k]; }
                }
            }
        }
        self.section_on = lo.is_finite() && hi.is_finite() && lo.cmplt(hi).all();
        if self.section_on {
            self.section = Some(crate::section::SectionBox { min: lo, max: hi, turn: 0.0, pivot: (lo + hi) * 0.5 });
            self.plane = None;
        } else {
            self.plane = view.clipping_planes.first().and_then(|plane| {
                let normal = Vec3::from_array(plane.direction.map(|v| v as f32)).try_normalize()?;
                Some(SectionPlane { normal, offset: normal.dot(self.collab_to_display(plane.location)) })
            });
        }
        match view.camera {
            Some(camera) => {
                let Some(f) = Vec3::new(camera.direction[0] as f32, camera.direction[1] as f32, camera.direction[2] as f32).try_normalize() else { return };
                let eye = self.collab_to_display(camera.position);
                // a viewpoint of another model, or of other coordinates: far outside this one
                if let Some(bounds) = self.model.as_ref().map(|m| m.bounds) {
                    if eye.distance(Vec3::from_array(bounds.center())) > bounds.radius() * 20.0 + 100.0 {
                        let l = self.collab.language;
                        self.collab_note(Tone::Warning, l.text("Het standpunt van dit issue ligt ver buiten het model: de camera blijft waar hij is.", "The viewpoint of this issue lies far outside the model: the camera stays where it is."));
                        return;
                    }
                }
                // it looks at what it selects, else at the model
                let aim = self.selection_bounds().or_else(|| self.model.as_ref().map(|m| m.bounds)).map(|b| Vec3::from_array(b.center()));
                let max_pitch = 89.9f32.to_radians();
                let mut to = self.camera;
                to.yaw = (-f.y).atan2(-f.x);
                to.pitch = (-f.z).clamp(-1.0, 1.0).asin().clamp(-max_pitch, max_pitch);
                match camera.lens {
                    Lens::Perspective { field_of_view } => {
                        to.ortho = false;
                        to.fov_y = (field_of_view as f32).clamp(5.0, 120.0).to_radians();
                        to.distance = aim.map_or(10.0, |a| (a - eye).dot(f)).max(1.0);
                    }
                    Lens::Orthogonal { view_to_world_scale } => {
                        to.ortho = true;
                        // the height it sees is what the lens sees at its distance
                        to.distance = (view_to_world_scale as f32 / 2.0 / (to.fov_y / 2.0).tan()).max(0.5);
                    }
                }
                to.target = eye + f * to.distance;
                self.anim = Some((self.camera, to, Instant::now()));
            }
            None => self.collab_frame_selection(),
        }
    }

    /// The view as it is, as a viewpoint without a picture.
    fn collab_viewpoint_now(&self) -> Viewpoint {
        let mut view = Viewpoint::new();
        let eye = self.camera.eye();
        let f = (self.camera.target - eye).try_normalize().unwrap_or(Vec3::X);
        let up = (Vec3::Z - f * Vec3::Z.dot(f)).try_normalize().unwrap_or(Vec3::Y);
        let lens = if self.camera.ortho {
            Lens::Orthogonal { view_to_world_scale: (2.0 * self.camera.distance * (self.camera.fov_y / 2.0).tan()) as f64 }
        } else {
            Lens::Perspective { field_of_view: self.camera.fov_y.to_degrees() as f64 }
        };
        view.camera = Some(ViewCamera { position: self.collab_to_world(eye), direction: f.as_dvec3().to_array(), up: up.as_dvec3().to_array(), lens });
        view.selection = self.sel.items().iter().filter_map(|item| if let Pickable::Element(id) = item { self.collab_guid_of(*id) } else { None }).collect();
        if let Some(model) = &self.model {
            view.exceptions = self.hidden.iter().filter_map(|key| if let UnitKey::Element(k) = key { model.element_with_key(*k) } else { None }).filter_map(|id| self.collab_guid_of(id)).collect();
            view.exceptions.sort();
        }
        if let Some(plane) = self.plane {
            view.clipping_planes.push(ClippingPlane { location: self.collab_to_world(plane.normal * plane.offset), direction: plane.normal.as_dvec3().to_array() });
        }
        // the colours it shows go with it
        for (color, ids) in self.colours_shown() {
            let named: Vec<String> = ids.into_iter().filter_map(|id| self.collab_guid_of(id)).collect();
            if !named.is_empty() {
                view.coloring.push((format!("FF{:02X}{:02X}{:02X}", color[0], color[1], color[2]), named));
            }
        }
        // what is measured and remarked in the view goes with it
        for result in &self.measure.results {
            match result {
                crate::measure::Measurement::Distance(d) => view.lines.push((self.collab_to_world(d.p1), self.collab_to_world(d.p2))),
                crate::measure::Measurement::Note { at, text } => view.notes.push((self.collab_to_world(*at), text.clone())),
                crate::measure::Measurement::Mark { kind, points } => view.marks.push((kind.key().to_string(), points.iter().map(|p| self.collab_to_world(*p)).collect())),
                _ => {}
            }
        }
        view
    }

    /// A viewpoint that looks at a place from where the camera looks now, with elements selected.
    fn collab_viewpoint_at(&self, at: Vec3, reach: f32, ids: &[u64]) -> Viewpoint {
        let mut view = Viewpoint::new();
        let f = (self.camera.target - self.camera.eye()).try_normalize().unwrap_or(Vec3::new(-0.5, 0.6, -0.6).normalize());
        let up = (Vec3::Z - f * Vec3::Z.dot(f)).try_normalize().unwrap_or(Vec3::Y);
        let eye = at - f * (reach * 3.0).max(2.0);
        view.camera = Some(ViewCamera { position: self.collab_to_world(eye), direction: f.as_dvec3().to_array(), up: up.as_dvec3().to_array(), lens: Lens::Perspective { field_of_view: 45.0 } });
        view.selection = ids.iter().filter_map(|&id| self.collab_guid_of(id)).collect();
        view
    }

    fn collab_topic_mut(&mut self) -> Option<&mut Topic> {
        let guid = self.collab.topic.clone()?;
        self.collab.issues_changed = true;
        self.collab.issues.topics.iter_mut().find(|t| t.guid == guid)
    }

    fn collab_note(&mut self, tone: Tone, message: impl Into<String>) {
        self.collab.notice = Some((tone, message.into()));
    }

    /// Where a clash is to be looked at: around where it clashes, as far as the smaller of its
    /// two elements reaches (the window, not the wall it stands in), at least a metre across.
    fn collab_clash_focus(&self, row: &ClashRow) -> Option<crate::model::Bounds> {
        let model = self.model.as_ref()?;
        let (a, b) = (model.element_bounds(row.a), model.element_bounds(row.b));
        let small = match (a, b) {
            (Some(a), Some(b)) => {
                if a.radius() <= b.radius() {
                    a
                } else {
                    b
                }
            }
            (a, b) => a.or(b)?,
        };
        let at = Vec3::from_array(row.at);
        // the smaller element, cut down to a few metres about the clash when it is long
        let reach = Vec3::splat(2.5);
        let lo = Vec3::from_array(small.min).max(at - reach).min(at);
        let hi = Vec3::from_array(small.max).min(at + reach).max(at);
        let grow = Vec3::splat(0.3).max((Vec3::splat(1.0) - (hi - lo)) * 0.5);
        Some(crate::model::Bounds { min: (lo - grow).to_array(), max: (hi + grow).to_array() })
    }

    /// The section box for a clash and the camera that looks into it: the box around where it
    /// clashes, cut through the middle of the clash across the thin side of the smaller element
    /// (the depth of a window or a door, the thickness of a wall), on the side the camera is
    /// on; the camera turned to look at the cut face, a little from the side and from above.
    /// The turn is the camera's yaw and pitch (radians).
    fn collab_clash_cut(&self, row: &ClashRow) -> Option<(crate::section::SectionBox, f32, f32)> {
        let model = self.model.as_ref()?;
        let focus = self.collab_clash_focus(row)?;
        let matrix = self.model_matrix();
        let mut cut = crate::section::SectionBox::around(&crate::viewport::render::transform_bounds(&focus, &matrix));
        let at = matrix.transform_point3(Vec3::from_array(row.at));
        let small = [row.a, row.b].iter().filter_map(|&id| model.element_bounds(id)).min_by(|x, y| x.radius().total_cmp(&y.radius()))?;
        let small = crate::viewport::render::transform_bounds(&small, &matrix);
        let size = Vec3::from_array(small.max) - Vec3::from_array(small.min);
        let k = if size.z < size.x.min(size.y) { 2 } else if size.x <= size.y { 0 } else { 1 };
        // the side the camera is on: towards it the box is cut away
        let looks = self.camera.target - self.camera.eye();
        let side = if looks[k] >= 0.0 { 1.0 } else { -1.0 };
        // what stands behind it (steel behind a facade) and beside it comes along
        let other = if k == 0 { 1 } else { 0 };
        cut.min[other] -= 0.3;
        cut.max[other] += 0.3;
        if side > 0.0 {
            cut.min[k] = at[k];
            cut.max[k] += 0.8;
        } else {
            cut.max[k] = at[k];
            cut.min[k] -= 0.8;
        }
        // the eye on that side, a little along the element
        let mut from = Vec3::ZERO;
        from[k] = -side;
        from[other] = if looks[other] > 0.0 { -0.4 } else { 0.4 };
        let pitch = if k == 2 { -side * 65f32.to_radians() } else { 22f32.to_radians() };
        Some((cut, from.y.atan2(from.x), pitch))
    }

    /// Selects the two elements of a clash, to be drawn wholly in their own colours.
    fn collab_pick_pair(&mut self, row: &ClashRow) {
        self.collab.pointed = if row.a == row.b { vec![(row.a, false)] } else { vec![(row.a, false), (row.b, true)] };
        self.collab_go_to([row.a, row.b]);
    }

    /// The section box around the two whole elements of a clash, and what the camera shows of
    /// it: all, but of an element far larger than the other (a floor a pipe goes through) the
    /// part around the clash, or the clash would be too small to see.
    fn collab_clash_whole(&self, row: &ClashRow) -> Option<(crate::section::SectionBox, crate::model::Bounds)> {
        let model = self.model.as_ref()?;
        let matrix = self.model_matrix();
        let at = matrix.transform_point3(Vec3::from_array(row.at));
        let (mut lo, mut hi, mut small) = (at, at, f32::MAX);
        for bounds in [row.a, row.b].into_iter().filter_map(|id| model.element_bounds(id)) {
            let bounds = crate::viewport::render::transform_bounds(&bounds, &matrix);
            lo = lo.min(Vec3::from_array(bounds.min));
            hi = hi.max(Vec3::from_array(bounds.max));
            small = small.min(bounds.radius());
        }
        if small == f32::MAX {
            return None;
        }
        let room = Vec3::splat(0.3);
        let cut = crate::section::SectionBox::around(&crate::model::Bounds { min: (lo - room).to_array(), max: (hi + room).to_array() });
        let near = Vec3::splat((3.0 * small).max(2.0));
        Some((cut, crate::model::Bounds { min: lo.max(at - near).to_array(), max: hi.min(at + near).to_array() }))
    }

    /// Open the local section directly, even when the previous view had clipping switched off.
    fn collab_look_at_clash(&mut self, row: &ClashRow) {
        let (Some((_, yaw, pitch)), Some((cut, seen))) = (self.collab_clash_cut(row), self.collab_clash_whole(row)) else { return };
        self.collab.clash_cut = Some(cut);
        self.section = Some(cut);
        self.section_on = true;
        let mut to = self.camera;
        to.fit(&seen, self.aspect());
        (to.yaw, to.pitch) = (yaw, pitch);
        self.anim = Some((self.camera, to, Instant::now()));
    }

    /// Shows the clashes of group `g` as an issue of them shows.
    fn collab_show_clashes(&mut self, g: usize) {
        let rows: Vec<ClashRow> = self.collab.clashes.iter().filter(|c| c.group == g).cloned().collect();
        self.collab_show_rows(rows);
    }

    /// Shows clashes as an issue of them shows: the camera on where they clash, as near as
    /// their smaller elements ask, looking the way it looked; their elements red (the first of
    /// each clash) and blue, everything else see-through.
    fn collab_show_rows(&mut self, rows: Vec<ClashRow>) {
        let Some(model) = self.model.clone() else { return };
        // clashes spread over the building make a picture of nothing: of such a group the
        // picture shows those within a few metres of the one with the most others near it
        let near = |c: &ClashRow, d: &ClashRow| Vec3::from_array(c.at).distance(Vec3::from_array(d.at)) <= 4.0;
        let middle = rows.iter().max_by_key(|c| rows.iter().filter(|d| near(c, d)).count()).cloned();
        let rows: Vec<ClashRow> = match middle {
            Some(m) if rows.iter().any(|c| !near(&m, c)) => rows.into_iter().filter(|c| near(&m, c)).collect(),
            _ => rows,
        };
        let mut bounds = crate::model::Bounds::empty();
        for c in &rows {
            // the smaller of the two is what to look at: the pipe, not the floor it goes through
            let (a, b) = (model.element_bounds(c.a), model.element_bounds(c.b));
            let small = match (a, b) {
                (Some(a), Some(b)) => Some(if a.radius() <= b.radius() { a } else { b }),
                (a, b) => a.or(b),
            };
            let at = Vec3::from_array(c.at);
            let reach = small.map_or(0.5, |s| s.radius()).clamp(0.4, 4.0);
            bounds.extend((at - Vec3::splat(reach)).to_array());
            bounds.extend((at + Vec3::splat(reach)).to_array());
        }
        // what stands within reach shows as the surroundings; the rest is left out
        if self.collab.boxes.as_ref().map(|b| b.0) != Some(model.id) {
            let mut boxes = HashMap::new();
            for layer in &model.layers {
                for &(id, ..) in &layer.elements {
                    if !boxes.contains_key(&id) {
                        if let Some(b) = model.element_bounds(id) {
                            boxes.insert(id, b);
                        }
                    }
                }
            }
            self.collab.boxes = Some((model.id, Arc::new(boxes)));
        }
        let grow = bounds.radius() * 0.5;
        let (lo, hi) = (Vec3::from_array(bounds.min) - Vec3::splat(grow), Vec3::from_array(bounds.max) + Vec3::splat(grow));
        let reach = bounds.radius() * 4.0;
        self.collab.clash_near = self
            .collab
            .boxes
            .as_ref()
            .map(|(_, boxes)| boxes.iter().filter(|(_, b)| Vec3::from_array(b.min).cmple(hi).all() && Vec3::from_array(b.max).cmpge(lo).all() && b.radius() <= reach.max(6.0)).map(|(&id, _)| id).collect())
            .unwrap_or_default();
        // the element most clashes of a group share
        let mut count: HashMap<u64, usize> = HashMap::new();
        for id in rows.iter().flat_map(|c| [c.a, c.b]) {
            *count.entry(id).or_default() += 1;
        }
        self.collab.clash_shared = count.into_iter().filter(|(_, n)| rows.len() > 1 && *n * 2 > rows.len()).max_by_key(|(_, n)| *n).map(|(id, _)| id);
        self.collab.clash_shown = Some((rows.iter().map(|c| c.a).collect(), rows.iter().map(|c| c.b).collect()));
        self.update_units();
        let mut to = self.camera;
        to.fit(&crate::viewport::render::transform_bounds(&bounds, &self.model_matrix()), self.aspect());
        self.camera = to;
        self.anim = None;
    }

    /// The look of each unit while a picture of clashes is taken; None otherwise.
    fn clash_looks_impl(&self, units: usize, owner: impl Fn(usize) -> Option<crate::explode::UnitOwner>) -> Option<Vec<[f32; 4]>> {
        let (first, second) = self.collab.clash_shown.as_ref()?;
        let (near, shared) = (&self.collab.clash_near, self.collab.clash_shared);
        let pack = |[r, g, b]: [u8; 3]| ((u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)) + 1) as f32;
        Some(
            (0..units)
                .map(|u| match owner(u).filter(|_| u > 0) {
                    Some(crate::explode::UnitOwner::Element(id)) if shared == Some(id) => [pack([0xE8, 0x9A, 0x94]), 0.0, 0.7, 0.0],
                    Some(crate::explode::UnitOwner::Element(id)) if first.contains(&id) => [pack([0xD0, 0x34, 0x2C]), 0.0, 0.0, 0.0],
                    Some(crate::explode::UnitOwner::Element(id)) if second.contains(&id) => [pack([0x2F, 0x6F, 0xDE]), 0.0, 0.0, 0.0],
                    Some(crate::explode::UnitOwner::Element(id)) if near.contains(&id) => [pack([0xC8, 0xC8, 0xC8]), 0.0, 0.8, 0.0],
                    _ if u > 0 => [pack([0xFF, 0xFF, 0xFF]), 0.0, 1.0, 0.0],
                    _ => [0.0; 4],
                })
                .collect(),
        )
    }
}
