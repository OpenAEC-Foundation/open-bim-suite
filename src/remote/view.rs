//! The view for a remote client: the camera, how the model is displayed, exploding, the section
//! box and plane, remarks and measurements.

use super::*;

#[easy_ext::ext(RemoteViewExt)]
pub impl App {
    // ---- camera ----

    /// Frames `b` from the current direction, keeping near and far for the whole model.
    fn frame(&mut self, b: &Bounds) {
        self.anim = None;
        self.camera.fit(b, self.aspect());
        if let Some(world) = self.world_bounds() {
            self.camera.scene_radius = self.camera.scene_radius.max(world.radius());
        }
    }

    fn remote_set_view(&mut self, a: &Value) -> Answer {
        let preset = match a.get("preset").and_then(Value::as_str).unwrap_or("") {
            "iso" => ViewPreset::Iso,
            "top" => ViewPreset::Top,
            "bottom" => ViewPreset::Bottom,
            "front" => ViewPreset::Front,
            "back" => ViewPreset::Back,
            "left" => ViewPreset::Left,
            "right" => ViewPreset::Right,
            p => return Err(format!("unknown preset '{p}': iso, top, bottom, front, back, left, right")),
        };
        let _ = self.update(Message::Preset(preset));
        Ok(self.camera_json())
    }

    fn set_camera(&mut self, a: &Value) -> Answer {
        self.anim = None;
        let max_pitch = 89.9f32.to_radians();
        let c = &mut self.camera;
        match (a.get("eye").and_then(vec3), a.get("target").and_then(vec3)) {
            (Some(eye), Some(target)) => {
                let f = (target - eye).try_normalize().ok_or("eye and target are the same point")?;
                c.target = target;
                c.distance = eye.distance(target).max(1e-3);
                c.yaw = (-f.y).atan2(-f.x);
                c.pitch = (-f.z).clamp(-1.0, 1.0).asin().clamp(-max_pitch, max_pitch);
            }
            (Some(eye), None) => {
                // keep looking the same way from the new eye
                let f = (c.target - c.eye()).normalize_or(Vec3::Y);
                c.target = eye + f * c.distance;
            }
            (None, Some(target)) => c.target = target,
            (None, None) => {}
        }
        if let Some(v) = num(a, "yaw_deg") {
            c.yaw = v.to_radians();
        }
        if let Some(v) = num(a, "pitch_deg") {
            c.pitch = v.to_radians().clamp(-max_pitch, max_pitch);
        }
        if let Some(v) = num(a, "distance") {
            c.distance = v.max(1e-3);
        }
        if let Some(v) = num(a, "fov_deg") {
            c.fov_y = v.clamp(10.0, 120.0).to_radians();
        }
        match a.get("projection").and_then(Value::as_str) {
            Some("orthographic") => c.ortho = true,
            Some("perspective") => c.ortho = false,
            Some(p) => return Err(format!("unknown projection '{p}'")),
            None => {}
        }
        // the far plane must reach the model from wherever the camera is now
        if let Some(world) = self.world_bounds() {
            let c = &mut self.camera;
            c.scene_radius = c.scene_radius.max(world.radius() + c.target.distance(Vec3::from_array(world.center())));
        }
        Ok(self.camera_json())
    }

    fn navigate(&mut self, a: &Value) -> Answer {
        // an open sheet is zoomed and panned as the wheel and the middle button do it: zoom a
        // factor about its middle (2 = twice as large), pan in pixels
        if self.active_doc_sheet.is_some() && !self.booklet.shown {
            if let Some(f) = num(a, "zoom") {
                if f <= 0.0 {
                    return Err("zoom is a factor > 0 (2 = twice as large)".into());
                }
                self.sheet_zoom = (self.sheet_zoom * f64::from(f)).clamp(0.2, 400.0);
            }
            self.sheet_pan[0] += f64::from(num(a, "pan_right").unwrap_or(0.0));
            self.sheet_pan[1] -= f64::from(num(a, "pan_up").unwrap_or(0.0));
            return Ok(json!({ "sheet": self.active_doc_sheet, "zoom": self.sheet_zoom, "pan": self.sheet_pan }));
        }
        self.anim = None;
        let yaw = num(a, "orbit_yaw_deg").unwrap_or_default().to_radians();
        let pitch = num(a, "orbit_pitch_deg").unwrap_or_default().to_radians();
        if yaw != 0. || pitch != 0. {
            let pivot = self.orbit_anchor().unwrap_or(self.camera.target);
            self.camera.turn_about(pivot, self.camera.yaw + yaw, self.camera.pitch + pitch);
        }
        let c = &mut self.camera;
        let forward = (c.target - c.eye()).normalize_or(Vec3::Y);
        let right = forward.cross(Vec3::Z).normalize_or(Vec3::X);
        let up = right.cross(forward);
        c.target += right * num(a, "pan_right").unwrap_or(0.0) + up * num(a, "pan_up").unwrap_or(0.0) + forward * num(a, "move_forward").unwrap_or(0.0);
        if let Some(f) = num(a, "zoom") {
            if f <= 0.0 {
                return Err("zoom is a factor > 0 (2 = twice as close)".into());
            }
            c.distance = (c.distance / f).max(1e-3);
        }
        Ok(self.camera_json())
    }

    // ---- display ----

    fn set_display(&mut self, a: &Value) -> Answer {
        if let Some(m) = a.get("mode").and_then(Value::as_str) {
            self.set_mode(match m {
                "solid" => RenderMode::Solid,
                "wireframe" => RenderMode::Wireframe,
                "edges" => RenderMode::SolidEdges,
                "hidden" => RenderMode::HiddenLine,
                "rendered" => RenderMode::Rendered,
                _ => return Err(format!("unknown mode '{m}': solid, wireframe, edges, hidden, rendered")),
            });
        }
        if let Some(v) = flag(a, "grid") {
            self.grid = v;
        }
        if let Some(v) = flag(a, "model_origins") {
            self.show_model_origins = v;
        }
        if let Some(v) = flag(a, "grid_lines") {
            self.show_grids = v;
        }
        if let Some(v) = flag(a, "grid_dimensions") {
            self.grid_dims = v;
        }
        if let Some(v) = flag(a, "levels_3d") {
            self.levels_3d = v;
        }
        // how far the grid lines run past their ends to their bubbles (metres)
        if let Some(v) = a.get("grid_extension").and_then(Value::as_f64) {
            crate::annotations::set_grid_extension(v as f32);
        }
        if let Some(v) = flag(a, "gizmo") {
            self.gizmo_parts.shown = v;
        }
        if let Some(parts) = a.get("gizmo_parts") {
            let g = &mut self.gizmo_parts;
            let [x, y, z] = &mut g.rings;
            for (key, on) in [("arrows", &mut g.arrows), ("square", &mut g.square), ("ring_x", x), ("ring_y", y), ("ring_z", z)] {
                if let Some(v) = flag(parts, key) {
                    *on = v;
                }
            }
        }
        if let Some(v) = flag(a, "grid_heads_hidden") {
            self.grid_heads_hidden = v;
        }
        if let Some(v) = flag(a, "section_fill") {
            self.section_fill = v;
        }
        // the background and the grid of the view, after the theme of the page around it
        if let Some(theme) = a.get("theme").and_then(Value::as_str) {
            self.theme = match theme {
                "light" | "high-contrast-light" => crate::theme::ThemeKind::Light,
                "dark" | "high-contrast-dark" => crate::theme::ThemeKind::Night,
                "blueprint" => crate::theme::ThemeKind::Blueprint,
                _ => return Err(format!("unknown theme '{theme}': light, dark, blueprint, high-contrast-dark, high-contrast-light")),
            };
        }
        if let Some(v) = flag(a, "flip_up") {
            if v != self.flip_up {
                let _ = self.update(Message::ToggleFlipUp);
            }
        }
        Ok(json!({
            "mode": mode_name(self.mode),
            "grid": self.grid,
            "model_origins": self.show_model_origins,
            "grid_lines": self.show_grids,
            "grid_extension": crate::annotations::grid_extension(),
            "flip_up": self.flip_up,
            "section_fill": self.section_fill,
        }))
    }

    /// The exploded view: on or off, per storey or per element, and how far per axis (percent).
    fn remote_explode(&mut self, a: &Value) -> Answer {
        let index = self.explode_index.clone().ok_or("no model is open: call open_file first")?;
        if let Some(m) = a.get("mode").and_then(Value::as_str) {
            let mode = match m {
                "storeys" if index.storeys() == 0 => return Err("this model has no storeys: use mode elements".into()),
                "storeys" => ExplodeMode::Storeys,
                "elements" => ExplodeMode::Elements,
                _ => return Err(format!("unknown mode '{m}': storeys, elements")),
            };
            let _ = self.update(Message::ExplodeMode(mode));
        }
        if let Some(percent) = a.get("percent").and_then(Value::as_array) {
            for (axis, value) in percent.iter().enumerate().take(3) {
                if let Some(v) = value.as_f64() {
                    let _ = self.update(Message::Explode(axis, v as f32));
                }
            }
        }
        if let Some(on) = flag(a, "enabled") {
            if on != self.explode_on {
                let _ = self.update(Message::ToggleExplode);
            }
        }
        Ok(json!({
            "enabled": self.explode_on,
            "mode": match self.explode_mode { ExplodeMode::Storeys => "storeys", ExplodeMode::Elements => "elements" },
            "percent": self.explode,
        }))
    }

    // ---- sections ----

    fn remote_section_box(&mut self, a: &Value) -> Answer {
        let world = self.world_bounds().ok_or("no model is open: call open_file first")?;
        if flag(a, "reset").unwrap_or(false) {
            self.section = Some(SectionBox::around(&world));
            self.section_on = true;
        }
        if let Some(target) = a.get("fit") {
            let b = self.target_bounds(target)?;
            self.section = Some(SectionBox::around(&b));
            self.section_on = true;
        }
        if a.get("min").is_some() || a.get("max").is_some() {
            let current = self.section.unwrap_or_else(|| SectionBox::around(&world));
            let min = a.get("min").map_or(Some(current.min), |v| partial_vec3(v, current.min)).ok_or("min must be [x, y, z]")?;
            let max = a.get("max").map_or(Some(current.max), |v| partial_vec3(v, current.max)).ok_or("max must be [x, y, z]")?;
            if (0..3).any(|i| max[i] <= min[i]) {
                return Err("max must be above min on every axis".into());
            }
            self.section = Some(SectionBox { min, max, turn: current.turn, pivot: if current.turn == 0.0 { (min + max) * 0.5 } else { current.pivot } });
            self.section_on = true;
        }
        if let Some(deg) = num(a, "turn_deg") {
            let s = self.section.get_or_insert_with(|| SectionBox::around(&world));
            s.turn_by(deg.to_radians() - s.turn);
            self.section_on = true;
        }
        if let Some(on) = flag(a, "enabled") {
            if on && self.section.is_none() {
                self.section = Some(SectionBox::around(&world));
            }
            self.section_on = on;
        }
        Ok(self.section_json())
    }

    fn remote_section_plane(&mut self, a: &Value) -> Answer {
        let world = self.world_bounds().ok_or("no model is open: call open_file first")?;
        if flag(a, "remove").unwrap_or(false) {
            self.plane = None;
            self.plane_picking = false;
            return Ok(Value::Null);
        }
        if let Some(screen) = a.get("screen") {
            let (x, y) = Self::screen_xy(screen).ok_or("screen must be [x, y]")?;
            let (vx, vy) = self.to_viewport(x, y);
            let hit = self.hit_at(vx, vy).ok_or("no face at that screen point")?;
            self.plane = Some(SectionPlane::on_face(hit.point, hit.normal, &world).ok_or("the face has no usable normal")?);
        } else if let Some(axis) = a.get("axis").and_then(Value::as_str) {
            let normal = match axis {
                "x" => Vec3::X,
                "y" => Vec3::Y,
                "z" => Vec3::Z,
                _ => return Err("axis is x, y or z".into()),
            };
            let at = num(a, "at").ok_or("at (the coordinate along the axis) is required with axis")?;
            self.plane = Some(SectionPlane { normal, offset: at });
        } else if let Some(normal) = a.get("normal").and_then(vec3) {
            let normal = normal.try_normalize().ok_or("normal has no length")?;
            let point = a.get("point").and_then(vec3).ok_or("point is required with normal")?;
            self.plane = Some(SectionPlane { normal, offset: normal.dot(point) });
        }
        self.plane_picking = false;
        let plane = self.plane.as_mut().ok_or("no section plane: give screen, axis + at, or normal + point")?;
        if flag(a, "flip").unwrap_or(false) {
            plane.flip();
        }
        if let Some(offset) = num(a, "offset") {
            plane.offset = offset;
        }
        if let Some(d) = num(a, "move") {
            plane.move_by(d, &world);
        }
        Ok(self.plane_json())
    }

    // ---- measuring ----

    /// A point: [x, y, z] (world), {"screen": [x, y], "snap": bool} (what is under that pixel of
    /// the last viewport screenshot, optionally snapped to the nearest corner of the face) or
    /// {"element": id} (the centre of its bounds).
    fn point(&self, v: &Value) -> Result<(Vec3, Value), String> {
        if let Some(p) = vec3(v).filter(|_| v.get("screen").is_none() && v.get("element").is_none()) {
            return Ok((p, json!({ "point": jv(p) })));
        }
        if let Some(screen) = v.get("screen") {
            let (x, y) = Self::screen_xy(screen).ok_or("screen must be [x, y]")?;
            let (vx, vy) = self.to_viewport(x, y);
            let hit = self.hit_at(vx, vy).ok_or(format!("nothing under screen point ({x}, {y})"))?;
            let p = if flag(v, "snap").unwrap_or(false) { self.snap(&hit) } else { hit.point };
            let mut info = self.hit_json(&hit);
            info["point"] = jv(p);
            return Ok((p, info));
        }
        if let Some(id) = v.get("element").and_then(id_of) {
            let b = self.target_bounds(&json!(id))?;
            let c = Vec3::from_array(b.center());
            return Ok((c, json!({ "point": jv(c), "element": id, "at": "centre of its bounds" })));
        }
        Err("a point is [x, y, z], {\"screen\": [x, y]} or {\"element\": id}".into())
    }

    /// The remarks pinned in the 3D view: `set` replaces them (each `{ at: [x, y, z], number,
    /// text, done, open }`), `clear` takes them away; without either they are listed.
    fn remarks_command(&mut self, a: &Value) -> Answer {
        if flag(a, "clear").unwrap_or(false) {
            self.remarks.clear();
        }
        if let Some(list) = a.get("set") {
            let list = list.as_array().ok_or("set is a list of remarks: { at: [x, y, z], number, text }")?;
            let mut remarks = Vec::with_capacity(list.len());
            for (k, r) in list.iter().enumerate() {
                let at = r.get("at").and_then(|v| v.as_array()).filter(|v| v.len() == 3).ok_or(format!("remark {}: at is [x, y, z]", k + 1))?;
                let at: Vec<f32> = at.iter().map(|v| v.as_f64().unwrap_or(f64::NAN) as f32).collect();
                if at.iter().any(|v| !v.is_finite()) {
                    return Err(format!("remark {}: at is three numbers", k + 1));
                }
                let word = |name: &str| r.get(name).map(value_text).unwrap_or_default();
                remarks.push(crate::annotations::Remark {
                    at: Vec3::new(at[0], at[1], at[2]),
                    number: if r.get("number").is_some() { word("number") } else { (k + 1).to_string() },
                    text: word("text"),
                    done: flag(r, "done").unwrap_or(false),
                    open: flag(r, "open").unwrap_or(false),
                });
            }
            self.remarks = remarks;
        }
        Ok(json!({ "remarks": self.remarks.iter().map(|r| json!({ "at": [r.at.x, r.at.y, r.at.z], "number": r.number, "text": r.text, "done": r.done, "open": r.open })).collect::<Vec<_>>() }))
    }

    fn add_measurement(&mut self, a: &Value, points: Vec<Vec3>, label: String) {
        if flag(a, "show").unwrap_or(true) {
            self.measurements.push(Measurement { points, label });
        }
    }

    fn measure_distance(&mut self, a: &Value) -> Answer {
        self.require_model()?;
        let (pa, ia) = self.point(a.get("a").ok_or("a is required")?)?;
        let (pb, ib) = self.point(a.get("b").ok_or("b is required")?)?;
        let d = pb - pa;
        let distance = d.length();
        self.add_measurement(a, vec![pa, pb], crate::document::metres_text(distance, 3));
        Ok(json!({
            "distance": round(distance),
            "delta": jv(d),
            "horizontal": round(d.truncate().length()),
            "vertical": round(d.z.abs()),
            "a": ia,
            "b": ib,
        }))
    }

    fn measure_angle(&mut self, a: &Value) -> Answer {
        self.require_model()?;
        let (pa, _) = self.point(a.get("a").ok_or("a is required")?)?;
        let (pv, _) = self.point(a.get("vertex").ok_or("vertex is required")?)?;
        let (pb, _) = self.point(a.get("b").ok_or("b is required")?)?;
        let (u, v) = ((pa - pv).try_normalize().ok_or("a is on the vertex")?, (pb - pv).try_normalize().ok_or("b is on the vertex")?);
        let degrees = u.dot(v).clamp(-1.0, 1.0).acos().to_degrees();
        self.add_measurement(a, vec![pa, pv, pb], format!("{degrees:.1}Â°"));
        Ok(json!({ "angle_deg": round(degrees), "a": jv(pa), "vertex": jv(pv), "b": jv(pb) }))
    }

    fn measure_between_elements(&mut self, a: &Value) -> Answer {
        let model = self.require_model()?;
        let ida = a.get("a").and_then(id_of).ok_or("a (element id) is required")?;
        let idb = a.get("b").and_then(id_of).ok_or("b (element id) is required")?;
        let (ta, tb) = (self.element_triangles(&model, ida), self.element_triangles(&model, idb));
        if ta.is_empty() || tb.is_empty() {
            return Err(not_drawn(&model, if ta.is_empty() { ida } else { idb }, "measuring between"));
        }
        let (d, p, q) = closest_between(&ta, &tb);
        self.add_measurement(a, vec![p, q], crate::document::metres_text(d, 3));
        Ok(json!({
            "distance": round(d),
            "closest_on_a": jv(p),
            "closest_on_b": jv(q),
            "delta": jv(q - p),
            "note": "shortest distance from the corners of one element to the faces of the other, both ways",
        }))
    }
}
