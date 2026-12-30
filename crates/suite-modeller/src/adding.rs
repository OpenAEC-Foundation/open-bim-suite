//! Adding elements: at given coordinates, by a click on the work plane, and what follows an
//! element added (its type, its riser, its joins and the names of its fittings).

use super::*;

#[easy_ext::ext(ModellerAddExt)]
pub impl App {
    /// Place the selected appliance type at explicit project coordinates.
    fn place_service_points(&mut self, args: &serde_json::Value) -> Result<serde_json::Value, String> {
        if !self.annotates || !self.modeller.in_modeller || self.active_doc_tab() != 0
            || self.modeller.edit.is_some() || self.modeller.sketch.is_some() || !self.modeller.points.is_empty()
        {
            return Err("Open the Modeller 3D view and finish the current edit first".into());
        }
        let Some((ModelTool::Appliance, label)) = self.modeller.tool else {
            return Err("Select Appliance in the MEP ribbon".into());
        };
        let points = args["points"].as_array().filter(|v| (1..=512).contains(&v.len())).ok_or("Expected 1 to 512 points")?;
        let settings = self.modeller.placement.of(ModelTool::Appliance);
        let role = match args.get("class").and_then(|v| v.as_str()) {
            Some(class) => bim_core::PointRole::APPLIANCES.into_iter().find(|r| r.class() == class).ok_or("Unknown appliance class")?,
            None => settings.appliance,
        };
        let size = serde_json::from_value::<[f64; 3]>(args["size"].clone()).map(DVec3::from_array).map_err(|_| "Expected size [width, depth, height]")?;
        if size.min_element() <= 0.0 { return Err("All sizes must be positive".into()); }
        let level = match args.get("level").and_then(|v| v.as_str()) {
            Some(name) => Some(self.document.levels().iter().find(|l| l.name == name || l.path == name)
                .ok_or_else(|| format!("Unknown level {name}"))?.path.clone()),
            None => self.work_plane().2,
        };
        let mut next = self.modeller.model.clone();
        let mut ids = Vec::new();
        for (i, p) in points.iter().enumerate() {
            let at = serde_json::from_value::<[f64; 3]>(p["at"].clone()).map(DVec3::from_array).map_err(|_| format!("Point {} needs at [x, y, z]", i+1))?;
            let rotation = p["rotation"].as_f64().unwrap_or(0.0).to_radians();
            let shape = Shape::Point(PointDef { at, rotation, size, opening: None, mirrored: false, role });
            let mut element = Element::in_project(&next.grid, p["name"].as_str().unwrap_or(label), level.clone(), shape);
            element.service = self.tool_service(ModelTool::Appliance);
            // of the type picked, where it is the size of that type
            element.object_type = settings.kind.clone().filter(|id| self.library.object_type(id).is_some_and(|t| crate::placement::takes_object(role, t) && DVec3::from_array(t.size).abs_diff_eq(size, 1e-6)));
            element.type_connectors = crate::type_select::connectors_of(&self.library, element.object_type.as_deref());
            ids.push(next.add(element).map_err(|r| format!("Point {}: {}", i+1, r.reason()))?.0);
        }
        self.modeller.model = next;
        self.show_modelled();
        Ok(serde_json::json!({"created": ids}))
    }

    /// Absolute 3D entry for the active services tool. A group is one edit:
    /// validate every axis before publishing it, then resolve the connections
    /// together so the result does not depend on the input order.
    fn place_service_runs(&mut self, args: &serde_json::Value) -> Result<serde_json::Value, String> {
        if !self.annotates || !self.modeller.in_modeller || self.active_doc_tab() != 0
            || self.modeller.edit.is_some() || self.modeller.sketch.is_some() || !self.modeller.points.is_empty()
        {
            return Err("Open the Modeller 3D view and finish the current edit first".into());
        }
        let Some((tool @ ModelTool::Linear(kind), label)) = self.modeller.tool.filter(|(t, _)| matches!(t,ModelTool::Linear(k) if k.is_member() || k.is_service())) else {
            return Err("Choose a beam, column, duct, pipe or cable tray".into());
        };
        let runs = args["runs"].as_array().filter(|v| (1..=512).contains(&v.len())).ok_or("Expected 1 to 512 runs")?;
        let settings = self.modeller.placement.of(tool);
        let service = self.tool_service(tool);
        let mut next = self.modeller.model.clone();
        let mut ids = Vec::new();
        for (i, run) in runs.iter().enumerate() {
            let point = |key: &str| -> Result<DVec3, String> {
                serde_json::from_value::<[f64; 3]>(run[key].clone()).map(DVec3::from_array)
                    .map_err(|_| format!("Run {} needs {} [x, y, z] in metres", i + 1, key))
            };
            let (start, end) = (point("start")?, point("end")?);
            let dimension = |key: &str, fallback| match run.get(key) {
                None => Ok(fallback),
                Some(v) => v.as_f64().filter(|q| *q > 0.0).ok_or_else(|| format!("Invalid {key} on run {}", i+1)),
            };
            let width = dimension("width", settings.width)?;
            let depth = dimension("depth", settings.depth)?;
            let series=settings.kind.as_deref().and_then(|id|self.library.service_type(id))
                .filter(|t|kind.carriers().any(|c|c==t.carrier) && (t.section==bim_library::service::Section::Round)==kind.is_round(settings.round));
            let size=series.and_then(|t|t.sizes.iter().find(|s|(s.width-width).abs()<1e-6 && (kind.is_round(settings.round) || (s.height-depth).abs()<1e-6)));
            let profile = if kind.is_member() { ProfileDef::Rectangle { width, height:depth } } else { run_profile(series, kind, settings.round, width, depth, size.map(|s|s.wall)) };
            let line = LinearDef { start, end, profile, roll: 0.0, role: kind.service_role() };
            let level = match run.get("level").and_then(|v| v.as_str()) {
                Some(name) => Some(self.document.levels().iter().find(|l| l.name == name || l.path == name)
                    .ok_or_else(|| format!("Unknown level {name}"))?.path.clone()),
                None => self.work_plane().2,
            };
            let name = run["name"].as_str().unwrap_or(label);
            let mut element = Element::in_project(&next.grid, name, level, Shape::Linear(line));
            element.service = service;
            if size.is_some() { element.service_type = settings.kind.clone(); }
            ids.push(next.add(element).map_err(|r| format!("Run {}: {}", i + 1, r.reason()))?);
        }
        // an upright run among them turns its profile as the level run it meets lies, whichever
        // of the two was given first
        if kind.has_risers() {
            for &id in &ids {
                let Some(mut element) = next.get(id).cloned() else { continue };
                let Shape::Linear(run) = element.shape_in_project(&next.grid) else { continue };
                if (run.end - run.start).truncate().length() > 1e-6 || (run.end.z - run.start.z).abs() < 1e-6 {
                    continue;
                }
                let Some(flat) = level_run_at(&next, kind, &run, Some(id)) else { continue };
                if let Shape::Linear(l) = &mut element.shape {
                    l.roll = upright_roll(flat, run.end.z > run.start.z);
                }
                next.replace(element).map_err(|r| r.reason().to_string())?;
            }
        }
        let before: std::collections::HashSet<_> = next.iter().map(|e| e.id).collect();
        self.modeller.model = next;
        self.joins_follow(&ids);
        self.show_modelled();
        let fittings: Vec<_> = self.modeller.model.iter().filter(|e| !before.contains(&e.id) && matches!(e.shape, Shape::Connection(_))).map(|e| e.id.0).collect();
        Ok(serde_json::json!({"created": ids.iter().map(|id| id.0).collect::<Vec<_>>(), "connections": fittings}))
    }

    /// Project a metric work-plane point onto the active viewport, then use the GUI placement path.
    fn place_model_point(&mut self, x: f64, y: f64, rotation: Option<f64>, mirrored: Option<bool>) -> Result<serde_json::Value, String> {
        let plan = self.shown_view().is_some_and(|view| self.document.plan(view).is_some());
        if !self.annotates || !self.modeller.in_modeller || (self.active_doc_tab() != 0 && !plan) {
            return Err("Open the Modeller 3D view or a floor plan first".into());
        }
        // a sketch that is open takes the point: of a floor's outline in plan, of a wall's in its
        // face, along it from its start and up from its foot
        if self.modeller.sketch.is_some() {
            let lines = self.sketch_place_at(DVec2::new(x, y)).ok_or("No line of the sketch at that point, or a sketch tool that takes no points: press Line, Rectangle, Circle, Arc or Trim first, or Escape to select a line")?;
            let sketch = self.modeller.sketch.as_ref();
            let point = sketch.map_or(DVec3::new(x, y, self.work_plane().0), |s| s.lift(DVec2::new(x, y)));
            return Ok(serde_json::json!({"point": point.to_array(), "snap": null, "created": [], "sketch_lines": lines, "selected_lines": sketch.map_or(0, |s| s.chosen().len())}));
        }
        if self.modeller.grid_tool {
            let target = DVec3::new(x, y, self.work_plane().0);
            let (w, h) = self.viewport_size;
            let (px, py) = self.on_screen(target, w, h).filter(|(a, b)| (0.0..w).contains(a) && (0.0..h).contains(b)).ok_or("Point outside the current viewport")?;
            self.modeller.exact = Some(target);
            let (p, snap) = self.snapped_as(target, px, py, w, h);
            self.modeller.exact = None;
            let before = self.modeller.model.grids().len();
            let point = self.grid_point(p);
            if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
            return Ok(serde_json::json!({
                "point": point.to_array(), "snap": snap.map(|s| s.label(openaec_ui::Language::English)),
                "created": [], "grid_line": (self.modeller.model.grids().len() > before).then_some(before), "started": !self.modeller.points.is_empty(), "grid_created": !self.modeller.grid_tool
            }));
        }
        if self.modeller.rebar_tool.is_some() {
            // a reinforcement tool: the element under the point, then the ends of its line or stretch
            let z = self.defined().filter(|_| self.modeller.rebar_on.is_some()).map_or(self.work_plane().0, |e| match e.shape_in_project(&self.modeller.model.grid) {
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) => top,
                _ => self.work_plane().0,
            });
            let target = DVec3::new(x, y, z);
            let (w, h) = self.viewport_size;
            let (px, py) = self.on_screen(target, w, h).filter(|(a, b)| (0.0..w).contains(a) && (0.0..h).contains(b)).ok_or("Point outside the current viewport")?;
            self.modeller.exact = Some(target);
            let first = self.modeller.rebar_on.is_none();
            let _ = self.update(crate::app::Message::Navigate(crate::viewport::Navigate::Pick { x: px, y: py, width: w, height: h, add: false }));
            // a point on the very edge of a slab hits nothing on the screen: the slab it lies on
            // takes it (as long as no other element was hit)
            if let (true, None, Some(tool)) = (first, self.modeller.rebar_on, self.modeller.rebar_tool) {
                let q = DVec2::new(x, y);
                let slab = self.modeller.model.iter().filter_map(|e| match e.shape_in_project(&self.modeller.model.grid) {
                    Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, slope: None, .. }, .. }) if e.nets.is_some() && (top - z).abs() < 0.05 => {
                        (bim_core::predicates::point_in_ring(q, &outline) != bim_core::predicates::Inside::Outside).then_some(e.id)
                    }
                    _ => None,
                }).next();
                if let Some(id) = slab.filter(|_| matches!(tool, crate::rebar::RebarTool::Hairpins | crate::rebar::RebarTool::Bars)) {
                    self.select_modelled(id);
                    crate::rebar::RebarExt::rebar_first(self, tool, px, py, w, h);
                }
            }
            self.modeller.exact = None;
            if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
            let on = self.defined().ok_or("No element that takes reinforcement under that point")?;
            return Ok(serde_json::json!({"point": target.to_array(), "snap": null, "created": [], "element": on.id.0, "started": self.modeller.rebar_on.is_some(), "extras": on.extras.len()}));
        }
        let (tool, _) = self.modeller.tool.ok_or("Choose a modelling tool in the ribbon first")?;
        if tool.on_face() {
            // on the face of the wall or slab under the point, in plan
            let before = self.modeller.model.iter().map(|e| e.id.0).max().unwrap_or(0);
            self.place_cast_in_plan(DVec2::new(x, y));
            if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
            let created: Vec<_> = self.modeller.model.iter().filter(|e| e.id.0 > before).map(|e| e.id.0).collect();
            if created.is_empty() { return Err("No wall or slab under that point".into()) }
            return Ok(serde_json::json!({"point": [x, y, self.work_plane().0], "snap": null, "created": created}));
        }
        if tool.opens() {
            // a door or a window with the way its width runs given: it stands there, its foot's
            // middle at the point, and cuts the walls it stands in
            let degrees = rotation.ok_or("A door or a window is clicked on a wall in the viewport (pick), or placed here with rotation: the way its width runs, in degrees from the x axis")?;
            let before = self.modeller.model.iter().map(|e| e.id.0).max().unwrap_or(0);
            self.place_opening_at(tool, x, y, degrees.to_radians(), mirrored);
            if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
            let created: Vec<_> = self.modeller.model.iter().filter(|e| e.id.0 > before).map(|e| e.id.0).collect();
            return Ok(serde_json::json!({"point": [x, y, self.work_plane().0], "snap": null, "created": created}));
        }
        let (z, _, _) = self.work_plane();
        let (w, h) = self.viewport_size;
        let target = DVec3::new(x, y, z);
        let (px, py) = self.on_screen(target, w, h).filter(|(a,b)| (0.0..w).contains(a) && (0.0..h).contains(b)).ok_or("Point outside the current viewport")?;
        let before = self.modeller.model.iter().map(|e| e.id.0).max().unwrap_or(0);
        self.modeller.exact = Some(target);
        let clicked = self.click_work_plane(tool, px, py, w, h);
        self.modeller.exact = None;
        let (point, snap) = clicked.ok_or("The work plane is edge-on")?;
        if let Some(reason) = self.modeller.refusal { return Err(reason.reason().into()) }
        let created: Vec<_> = self.modeller.model.iter().filter(|e| e.id.0 > before).map(|e| e.id.0).collect();
        Ok(serde_json::json!({"point": point.to_array(), "snap": snap.map(|s| s.label(openaec_ui::Language::English)), "created": created}))
    }

    /// A click in the viewport while a tool is on.
    fn model_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let Some((tool, name)) = self.modeller.tool else { return };
        if tool.opens() {
            return self.place_opening(tool, x, y, width, height);
        }
        if tool.on_face() {
            return self.place_cast_in(x, y, width, height);
        }
        if self.place_in_run(tool, name, x, y, width, height) {
            return;
        }
        if self.section_click(tool, name, x, y, width, height) {
            return;
        }
        let _ = self.click_work_plane(tool, x, y, width, height);
    }

    fn click_work_plane(&mut self, tool: ModelTool, x: f32, y: f32, width: f32, height: f32) -> Option<(DVec3, Option<snaps::Snap>)> {
        let (_, name) = self.modeller.tool?;
        let (z, _, level) = self.work_plane();
        let p = self.plane_point(x, y, width, height, z)?;
        let mut steps = crate::frame_log::steps("a click of a tool");
        let (p, snap) = self.snapped_as(p, x, y, width, height);
        steps.done("snap");
        // F3 switched every snap off for this click only
        self.modeller.snaps_off_once = false;
        // a point given in metres (see `place_model_point`) is taken as given where no snap
        // moved it: the way through the screen and back costs it its last digits
        let p = match self.modeller.exact.take() {
            Some(given) if snap.is_none() && p.distance(given) < 1e-4 => given,
            _ => p,
        };
        let end = self.drawing_end(Some(p)).unwrap_or(p);
        let (p, snap) = if end == p { (p, snap) } else { (end, None) };
        // walls as a rectangle: the second click is the opposite corner, and four walls go
        // round, each from the end of the one before, as a chain does
        if tool == ModelTool::Wall && self.modeller.placement.rectangle {
            let Some(&a) = self.modeller.points.first() else {
                self.modeller.points.push(p);
                self.modeller.refusal = None;
                return Some((p, snap));
            };
            if (a.x - p.x).abs() < 1e-6 || (a.y - p.y).abs() < 1e-6 {
                return Some((p, snap));
            }
            let chained = std::mem::replace(&mut self.modeller.placement.chain, true);
            self.modeller.points.clear();
            self.modeller.placement.last_wall = None;
            for corner in [a, DVec3::new(p.x, a.y, a.z), DVec3::new(p.x, p.y, a.z), DVec3::new(a.x, p.y, a.z), a] {
                self.model_point(tool, name, level.clone(), corner);
            }
            self.modeller.points.clear();
            self.modeller.placement.last_wall = None;
            self.modeller.placement.chain = chained;
            return Some((p, snap));
        }
        self.model_point(tool, name, level, p);
        steps.done("point");
        Some((p, snap))
    }

    /// The next point of `tool`, already snapped: with its last point the element is placed.
    fn model_point(&mut self, tool: ModelTool, name: &'static str, level: Option<String>, p: DVec3) {
        // the first point of a new run has no last segment to count the angles from, or to meet
        if self.modeller.points.is_empty() {
            self.modeller.last_heading = None;
            self.modeller.placement.last_wall = None;
        }
        self.modeller.axis_hold = None;
        self.modeller.length_typed.clear();
        self.modeller.points.push(p);
        self.modeller.refusal = None;
        if self.modeller.points.len() < tool.clicks() {
            return;
        }
        let (a, b) = (self.modeller.points[0], *self.modeller.points.last().unwrap());
        let heading = (b - a).truncate().try_normalize().map(|d| d.y.atan2(d.x).to_degrees());
        let mut shape = self.shape_for(tool, a, b);
        self.turn_upright(tool, &mut shape);
        let reduced = self.keep_side_flush(tool, &mut shape);
        // a wall on a face or a run on its side, chained: the last one's end goes to where the
        // axes cross
        let joined = match (&shape, self.modeller.placement.last_wall.filter(|_| self.modeller.points.len() > 1)) {
            (Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, .. }, .. }), Some(last)) if tool == ModelTool::Wall => Some((last, *start)),
            (Shape::Linear(run), Some(last)) => self.chained_run().filter(|(_, end, _)| end.distance(run.start.truncate()) > 1e-6).map(|_| (last, run.start.truncate())),
            _ => None,
        };
        self.modeller.points.clear();
        if let Some((last, start)) = joined {
            self.move_wall_end(last, start);
        }
        let name = self.placed_name(tool, name);
        // a run of a service starting where one ends at another height: a riser between them
        let service = match &shape {
            Shape::Linear(run) => self.run_service(tool, run.start, run.end),
            _ => self.tool_service(tool),
        };
        // (an eccentric reducer takes the step between two sizes itself)
        if let Some(riser) = (!reduced).then(|| self.riser_to(tool, service, &shape)).flatten() {
            let _ = self.add_element_served(name, level.clone(), None, service, riser);
        }
        // and one from each end that is over or under a connector of an appliance
        let to_connectors = self.risers_to_connectors(tool, &shape);
        let rise = if let Shape::Linear(l) = &shape { l.end.z - l.start.z } else { 0.0 };
        let connector_level = level.clone();
        // with no height typed, what stands reaches the level above, when there is one
        let storey = (matches!(tool, ModelTool::Wall | ModelTool::System) || tool.linear_kind().is_some_and(|k| reference(k) == Reference::Stands)) && self.modeller.placement.of(tool).height.is_none() && tops::has_top(&shape);
        let top = if storey { self.level_above(level.as_deref()).map(|level| bim_core::Top { level, offset: 0.0 }) } else { None };
        // a column or a beam takes the strip's strength class
        let grade = self.modeller.placement.of(tool).grade.filter(|_| tool.linear_kind().is_some_and(bim_core::LinearKind::takes_grade));
        let pile = tool.linear_kind() == Some(bim_core::LinearKind::Pile);
        let added = self.add_typed_element(name, level, top, service, shape, pile, None, None, None);
        if let (Ok(id), Some(grade)) = (&added, grade) {
            if let Some(mut graded) = self.modeller.model.get(*id).cloned() {
                graded.grade = Some(grade);
                let _ = self.modeller.model.replace(graded);
                self.show_modelled();
            }
        }
        match added {
            Ok(id) if tool.service().is_some() => {
                self.modeller.placement.last_wall = None;
                self.modeller.placement.risen(tool, a.truncate().distance(b.truncate()) < 1e-6, rise);
                // a run that ended on a connector is done: the chain stops there
                let ended = to_connectors.iter().any(|r| matches!(r, Shape::Linear(l) if (l.start - b).truncate().length() < 1e-6));
                for riser in to_connectors {
                    let _ = self.add_element_served(name, connector_level.clone(), None, service, riser);
                }
                if self.modeller.placement.chain && !ended {
                    self.modeller.placement.last_wall = Some(id);
                    self.modeller.points = vec![b];
                    self.modeller.last_heading = heading.or(self.modeller.last_heading);
                }
            }
            Ok(id) if tool.chains() && self.modeller.placement.chain => {
                self.modeller.points = vec![b];
                self.modeller.last_heading = heading.or(self.modeller.last_heading);
                self.modeller.placement.last_wall = (tool == ModelTool::Wall).then_some(id);
            }
            Ok(_) => self.modeller.placement.last_wall = None,
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// The riser a run of a building service needs before it: when `shape`, a run `tool` is
    /// about to place, starts straight above or below the end of a run of the same kind and
    /// service (and it starts on none), a vertical run of that one's profile from that end to the
    /// start. A rectangular riser keeps its width across the run it comes from.
    fn riser_to(&self, tool: ModelTool, service: Option<bim_core::Service>, shape: &Shape) -> Option<Shape> {
        let kind = tool.linear_kind().filter(|k| k.has_risers())?;
        let Shape::Linear(run) = shape else { return None };
        // a run that is a riser itself needs none before it
        if (run.end - run.start).truncate().length() < 1e-6 {
            return None;
        }
        let grid = self.modeller.model.grid;
        let mut found: Option<(DVec3, DVec3, ProfileDef)> = None;
        for e in self.modeller.model.iter() {
            let Shape::Linear(l) = e.shape_in_project(&grid) else { continue };
            if e.linear_kind() != Some(kind) || e.service != service {
                continue;
            }
            // it starts on a run (a riser passing by, say): that is where it joins
            if bim_core::join::to_segment(run.start, l.start, l.end) < 1e-3 {
                return None;
            }
            for (end, other) in [(l.start, l.end), (l.end, l.start)] {
                let apart = end - run.start;
                if apart.truncate().length() > 1e-3 {
                    continue;
                }
                if apart.z.abs() < 1e-6 {
                    return None;
                }
                if found.as_ref().is_none_or(|(at, ..)| apart.z.abs() < (*at - run.start).z.abs()) {
                    found = Some((end, end - other, l.profile.clone()));
                }
            }
        }
        let (from, along, profile) = found?;
        let flat = along.truncate().try_normalize().or_else(|| (run.end - run.start).truncate().try_normalize())?;
        Some(vertical_run(kind, from, run.start, profile, upright_roll(flat, run.start.z > from.z)))
    }

    /// An upright run of a service drawn on the end of a level one (both clicks on one point, with
    /// a rise) turns its profile as that one lies: its width across it, so the bend between them
    /// does not twist. One that meets no level run stays as it is.
    fn turn_upright(&self, tool: ModelTool, shape: &mut Shape) {
        let (Shape::Linear(run), Some(kind)) = (shape, tool.linear_kind().filter(|k| k.has_risers())) else { return };
        if (run.end - run.start).truncate().length() > 1e-6 || (run.end.z - run.start.z).abs() < 1e-6 || run.roll != 0.0 {
            return;
        }
        if let Some(flat) = level_run_at(&self.modeller.model, kind, run, None) {
            run.roll = upright_roll(flat, run.end.z > run.start.z);
        }
    }

    /// Adds an element defined in scene coordinates, named `name` and a number, and shows it.
    fn add_element(&mut self, name: &str, level: Option<String>, shape: Shape) -> Result<ElementId, Refusal> {
        self.add_element_reaching(name, level, None, shape)
    }

    /// As [`App::add_element`], the element reaching `top` with its top (see `tops`).
    fn add_element_reaching(&mut self, name: &str, level: Option<String>, top: Option<bim_core::Top>, shape: Shape) -> Result<ElementId, Refusal> {
        self.add_element_served(name, level, top, None, shape)
    }

    /// As [`App::add_element_reaching`], the element of `service` when one is given: it joins
    /// only what is of its own service or of none.
    fn add_element_served(&mut self, name: &str, level: Option<String>, top: Option<bim_core::Top>, service: Option<bim_core::Service>, shape: Shape) -> Result<ElementId, Refusal> {
        self.add_typed_element(name, level, top, service, shape, false, None, None, None)
    }

    fn add_typed_element(&mut self, name: &str, level: Option<String>, top: Option<bim_core::Top>, service: Option<bim_core::Service>, shape: Shape, pile: bool, fitted: Option<bim_core::fitted::FittedForm>, source: Option<Box<std::collections::BTreeMap<String,String>>>, surface: Option<Box<bim_core::surface::Surface>>) -> Result<ElementId, Refusal> {
        let grid = self.modeller.model.grid;
        let mut element = Element::in_project(&grid, name, level, shape);
        element.source = source;
        element.surface = surface;
        element.phase.made = self.phase_drawn_in();
        use bim_core::studio::StudioDesign;
        if matches!((&element.shape,self.modeller.placement.studio.as_deref()),
            (Shape::Point(bim_core::PointDef{opening:Some(_),..}),Some(StudioDesign::Frame{..} | StudioDesign::Assembly{frame_id:Some(_),..})) |
            (Shape::Planar(PlanarDef{form:PlanarForm::Stair{..},..}),Some(StudioDesign::Stair{..} | StudioDesign::Assembly{frame_id:None,..}))) {
            element.studio = self.modeller.placement.studio.clone();
        }
        if let Some((tool,_)) = self.modeller.tool.filter(|_| matches!(element.shape,Shape::Point(_))) {
            element.object_type = self.modeller.placement.of(tool).kind.filter(|id|self.library.object_type(id).is_some());
            element.type_connectors = crate::type_select::connectors_of(&self.library, element.object_type.as_deref());
        }
        if element.void_form().is_some() {
            let s = self.modeller.placement.of(ModelTool::Void);
            element.void = Some(bim_core::VoidForm { draft: s.depth, left: s.mirrored, round: s.round, ..Default::default() });
        }
        element.fitted = fitted;
        if pile { element.kind_data.pile_mut(); }
        element.top = top;
        element.service = service;
        if let Some((tool,_)) = self.modeller.tool.filter(|(tool,_)| tool.service().is_some()) {
            if matches!(&element.shape, Shape::Linear(_)) {
                element.service_type = self.modeller.placement.of(tool).kind;
            }
        }
        // a build-up the library lacks (a material and a thickness of the strip) is added to it,
        // and is the type the tool goes on with
        if let Some(own) = self.keep_build_up(&element.shape) {
            if let Some((tool, _)) = self.modeller.tool.filter(|(tool, _)| matches!(tool, ModelTool::Wall | ModelTool::Slab)) {
                let mut s = self.modeller.placement.of(tool);
                s.kind = Some(own);
                self.modeller.placement.set(tool, s);
            }
        }
        // numbered per IFC class: Wall 1, Wall 2, Slab 1
        let number = self.modeller.model.iter().filter(|e| e.class() == element.class()).count() + 1;
        element.name = self.modeller.model.free_name(name, number);
        let mut steps = crate::frame_log::steps("an element more");
        let id = self.modeller.model.add(element)?;
        // the first element beside one opened file: together they are a project, named after it, as
        // when a wall of that file is taken over
        if self.modeller.project_file.is_none() {
            let mut files = self.models.iter().map(|entry| &entry.model).filter(|m| Some(m.id) != self.modeller.shown);
            let file = match (files.next(), files.next()) {
                (Some(one), None) => Some(one.path.clone()),
                (None, _) if self.modeller.shown.is_none() => self.model.as_ref().map(|m| m.path.clone()),
                _ => None,
            };
            self.modeller.project_file = file.filter(|path| path.file_stem().is_some()).map(|path| path.with_extension("ifcx"));
        }
        steps.done("add");
        self.joins_follow(&[id]);
        steps.done("joins");
        self.show_modelled();
        steps.done("shown");
        Ok(id)
    }

    /// Adds the build-up of `shape` to the library when it lacks it; the id of the one added.
    fn keep_build_up(&mut self, shape: &Shape) -> Option<String> {
        let Shape::Planar(PlanarDef { build_up: Some(b), form, .. }) = shape else { return None };
        if self.library.buildup(&b.id).is_some() {
            return None;
        }
        let role = match form {
            PlanarForm::Slab { role, .. } => crate::placement::slab_role(*role),
            _ => bim_library::Role::Wall,
        };
        let layers = b.layers.iter().map(|l| bim_library::Layer::new(&l.material, l.thickness)).collect();
        self.library.add_buildup(bim_library::BuildUp::new(&b.id, role, layers)).ok().map(|()| b.id.clone())
    }

    /// The joins follow a change of elements `changed`: joins whose members parted go, and their
    /// ends that meet another linear element get one (see `bim_core::Model::update_joins`), as do
    /// runs that go on from each other with a coupler (`bim_core::Model::update_couplings`).
    fn joins_follow(&mut self, changed: &[ElementId]) {
        let word = if self.modeller.join_word.is_empty() { "Connection" } else { self.modeller.join_word };
        self.modeller.model.refit_connections(changed);
        let (added, _) = self.modeller.model.update_joins(word, Some(changed));
        for id in &added {
            self.fit_to_type(*id);
        }
        // two runs that go on from each other get a coupling where the types of both join with one
        let library = &self.library;
        let coupler = |run: &bim_core::Element| Some(library.service_type(run.service_type.as_deref()?)?.fittings.joint == bim_library::service::Joint::Coupler);
        let (couplings, _) = self.modeller.model.update_couplings(word, Some(changed), coupler);
        self.name_fittings(added.into_iter().chain(couplings).collect());
    }

    /// Names the fittings `added` for what they are, each kind numbered separately, also when
    /// several are added at once.
    fn name_fittings(&mut self, added: Vec<ElementId>) {
        if added.is_empty() { return; }
        let mut used: std::collections::HashSet<_> = self.modeller.model.iter()
            .filter(|e| matches!(&e.shape, Shape::Connection(c) if c.kind.is_fitting()))
            .map(|e| e.name.clone()).collect();
        // (the last is of the crosses: a tee with a branch more)
        let mut numbers = [0usize; bim_library::meeting::Meeting::FITTINGS.len() + 1];
        for id in added {
            let Some(mut e) = self.modeller.model.get(id).cloned() else { continue };
            let Shape::Connection(c) = &e.shape else { continue };
            let Some((own, meeting)) = c.kind.meeting().and_then(|m| bim_library::meeting::Meeting::FITTINGS.iter().position(|f| *f == m).map(|i| (i, m))) else { continue };
            let cross = meeting == bim_library::meeting::Meeting::Tee && !c.others.is_empty();
            let (own, word, english) = if cross { (numbers.len() - 1, self.modeller.cross_word, "Cross") } else { (own, self.modeller.fitting_words[own], meeting.english()) };
            let word = Some(word).filter(|w| !w.is_empty()).unwrap_or(english);
            loop {
                numbers[own] += 1;
                e.name = format!("{word} {}", numbers[own]);
                if used.insert(e.name.clone()) { break; }
            }
            let _ = self.modeller.model.replace(e);
        }
    }
}
