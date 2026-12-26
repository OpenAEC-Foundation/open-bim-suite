//! The pointer for a remote client: a point of a screenshot in the viewport, what lies under it,
//! dragging a handle and picking.

use super::*;

#[easy_ext::ext(RemotePointerExt)]
pub impl App {
    /// Screen pixels of the last viewport screenshot to viewport logical pixels.
    fn to_viewport(&self, x: f32, y: f32) -> (f32, f32) {
        match self.remote.shot_image {
            Some((w, h)) => (x / w as f32 * self.viewport_size.0, y / h as f32 * self.viewport_size.1),
            None => (x, y),
        }
    }

    /// The ends of a `drag`: its `from` and `to` are pixels of the last viewport screenshot, as
    /// for `pick`, and come back as viewport logical pixels.
    fn drag_ends(&self, a: &Value) -> Result<((f32, f32), (f32, f32)), String> {
        let point = |key: &str| -> Result<(f32, f32), String> {
            let p = a.get(key).and_then(|v| v.as_array()).filter(|p| p.len() == 2).ok_or_else(|| format!("{key} is required: [x, y]"))?;
            let (x, y) = (p[0].as_f64().ok_or("a number")? as f32, p[1].as_f64().ok_or("a number")? as f32);
            Ok(self.to_viewport(x, y))
        };
        Ok((point("from")?, point("to")?))
    }

    /// `edit_points`: picking, deleting, moving and scaling the points of a cloud, as the right
    /// pane and the Pointcloud ribbon do.
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    fn edit_points_command(&mut self, a: &Value) -> Answer {
        use crate::app::pointcloud::{Event, Pick, Typed};
        let action = a.get("action").and_then(Value::as_str).ok_or("action is required: picking, pick_box, pick_class, pick_all, pick_none, delete, move or scale")?;
        if !self.model.as_ref().is_some_and(|m| m.layers.iter().any(|l| l.points)) {
            return Err("no point cloud is open: call open_file first".into());
        }
        let send = |app: &mut Self, event: Event| {
            let _ = app.update(Message::Pointcloud(event));
        };
        match action {
            "picking" => {
                let on = a.get("on").and_then(Value::as_bool).unwrap_or(!self.cloud.points.picking);
                if on != self.cloud.points.picking {
                    send(self, Event::Picking);
                }
            }
            "pick_box" => {
                if !self.cloud_picking() {
                    return Err("switch the picking on first: action \"picking\"".into());
                }
                let ((x0, y0), (x1, y1)) = self.drag_ends(a)?;
                let add = a.get("add").and_then(Value::as_bool).unwrap_or(false);
                let (width, height) = self.viewport_size;
                for done in [false, true] {
                    let _ = self.update(Message::Navigate(crate::viewport::Navigate::Box { x0, y0, x1, y1, width, height, done, add }));
                }
            }
            "pick_class" => {
                let class = a.get("class").and_then(Value::as_str).ok_or("class is required: the name of a class or scan, as list_layers shows it without its part")?;
                send(self, Event::Pick(Pick::Class(class.to_string())));
            }
            "pick_all" => send(self, Event::Pick(Pick::All)),
            "pick_none" => send(self, Event::Pick(Pick::None)),
            "delete" => send(self, Event::Delete),
            "move" => {
                let by = a.get("by").and_then(Value::as_array).filter(|b| b.len() == 3).ok_or("by is required: [x, y, z] in metres")?;
                for (axis, v) in by.iter().enumerate() {
                    send(self, Event::Type(Typed::Shift(axis), v.as_f64().ok_or("by holds numbers")?.to_string()));
                }
                send(self, Event::Shift);
            }
            "scale" => {
                let factor = a.get("factor").and_then(Value::as_f64).ok_or("factor is required: a number above 0")?;
                send(self, Event::Type(Typed::Factor, factor.to_string()));
                send(self, Event::Scale);
            }
            other => return Err(format!("unknown action '{other}'")),
        }
        let total: usize = self.model.as_ref().map_or(0, |m| m.layers.iter().filter(|l| l.points).map(|l| l.vertex_count()).sum());
        let status = match &self.status {
            Status::Loaded(text) | Status::Error(text) => text.clone(),
            _ => String::new(),
        };
        Ok(json!({ "picking": self.cloud.points.picking, "picked": self.cloud.points.picked.len(), "points": total, "steps": self.cloud_steps(), "status": status }))
    }

    #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
    fn edit_points_command(&mut self, _a: &Value) -> Answer {
        Err("this build has no point cloud product".into())
    }

    fn screen_xy(v: &Value) -> Option<(f32, f32)> {
        let a = v.as_array().filter(|a| a.len() == 2)?;
        Some((a[0].as_f64()? as f32, a[1].as_f64()? as f32))
    }

    /// What is under viewport point (x, y) (logical pixels), as the click picks it.
    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        let model = self.model.clone()?;
        let (width, height) = (self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0));
        let mm = self.model_matrix();
        let inv = (self.camera.view_proj(width / height) * mm).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let origin = inv.project_point3(Vec3::new(nx, ny, 0.0));
        let dir = inv.project_point3(Vec3::new(nx, ny, 1.0)) - origin;
        let (section, plane) = (self.active_section(), self.plane);
        let keep = |p: Vec3| {
            let w = mm.transform_point3(p);
            section.is_none_or(|s| s.contains(w)) && plane.is_none_or(|pl| !pl.cuts(w))
        };
        // the exploded view moves the triangles: their offsets back in model space
        let back = mm.inverse();
        let shift = |l: usize, i: u32| back.transform_vector3(self.explode_offset(l, i));
        let (layer, triangle) = pick_triangle(&model, &self.visible, origin, dir, &shift, &keep, &self.hidden_test(), None)?;
        let s = model.layers[layer].indices.get(3 * triangle).map_or(Vec3::ZERO, |&i| shift(layer, i));
        let (point, normal) = face_at(&model.layers[layer], triangle, origin - s, dir)?;
        let (point, mut normal) = (mm.transform_point3(point + s), mm.transform_vector3(normal).normalize_or_zero());
        if normal.dot(mm.transform_vector3(dir)) > 0.0 {
            normal = -normal;
        }
        Some(Hit { layer, triangle, element: model.layers[layer].element_at(triangle), point, normal })
    }

    /// The corner of the hit triangle nearest to the hit point (world).
    fn snap(&self, hit: &Hit) -> Vec3 {
        let Some(model) = &self.model else { return hit.point };
        let layer = &model.layers[hit.layer];
        let mm = self.model_matrix();
        let corners = layer.indices.get(3 * hit.triangle..3 * hit.triangle + 3).unwrap_or(&[]).iter().filter_map(|&i| {
            layer.positions.get(3 * i as usize..3 * i as usize + 3).map(|p| mm.transform_point3(Vec3::new(p[0], p[1], p[2])) + self.explode_offset(hit.layer, i))
        });
        corners.min_by(|a, b| a.distance(hit.point).total_cmp(&b.distance(hit.point))).unwrap_or(hit.point)
    }

    fn hit_json(&self, hit: &Hit) -> Value {
        let model = self.model.as_ref();
        json!({
            "point": jv(hit.point),
            "normal": jv(hit.normal),
            "layer": model.map(|m| m.layers[hit.layer].name.clone()),
            "element": hit.element,
            "properties": hit.element.and_then(|id| Some(props_json(model?.element_props(id)))),
            "distance_from_camera": round(hit.point.distance(self.camera.eye())),
        })
    }

    /// The handles the viewport shows (edit mode's points, a sketch's, the grips of the selected
    /// element), and one of them dragged: pressed at `from`, moved to `to` and let go, as the
    /// mouse does. Without `from` the handles are only listed, in pixels of the last screenshot.
    fn remote_drag_handle(&mut self, a: &Value) -> Answer {
        let shown = self.handles_shown().ok_or("no handles: select one modelled element, or open edit mode or a sketch with Tab")?;
        let (w, h) = self.viewport_size;
        // viewport pixels back to those of the last screenshot
        let (sx, sy) = match self.remote.shot_image {
            Some((iw, ih)) => (iw as f32 / w, ih as f32 / h),
            None => (1.0, 1.0),
        };
        let handles: Vec<Value> = shown.iter().map(|p| p.map_or(Value::Null, |(x, y)| json!([(x * sx).round(), (y * sy).round()]))).collect();
        let Some(from) = a.get("from").and_then(Self::screen_xy) else { return Ok(json!({ "handles": handles })) };
        let to = a.get("to").and_then(Self::screen_xy).ok_or("to: [x, y] is required with from")?;
        let index = self.drag_handle(self.to_viewport(from.0, from.1), self.to_viewport(to.0, to.1)).ok_or("no handle within reach of from; call drag_handle without arguments to list them")?;
        Ok(json!({ "dragged": index, "handles": handles.len(), "message": self.modeller.refusal.map(|r| r.reason()) }))
    }

    fn remote_pick(&mut self, a: &Value) -> Answer {
        self.require_model()?;
        let (x, y) = (num(a, "x").ok_or("x is required")?, num(a, "y").ok_or("y is required")?);
        let (vx, vy) = self.to_viewport(x, y);
        let (w, h) = self.viewport_size;
        let selecting = flag(a, "select").unwrap_or(false);
        let selected_before = self.selection_json();
        // a drawing shown (a floor plan, a section, an elevation): a click takes a mark of it
        // first (a dimension, a text, a section line), as the mouse does
        if selecting && self.annotates && self.shown_drawing().is_some() {
            let before = self.mark_pick;
            let sent = self.click_marks(&[(vx, vy)]).unwrap_or_default();
            if self.mark_pick.is_some() && self.mark_pick != before {
                return Ok(json!({ "hit": true, "mark": format!("{:?}", self.mark_pick), "messages": sent, "note": "a mark of the drawing shown was picked" }));
            }
            // (a level line takes the click too)
            if sent.iter().any(|m| m.starts_with("PickLevel(Some")) {
                return Ok(json!({ "hit": true, "messages": sent, "note": "a level of the drawing shown was picked" }));
            }
        }
        if self.measure.tool == Some(crate::measure::Tool::Dimension) && flag(a, "select").unwrap_or(false) {
            let before = (self.measure.picks.len(), self.document.dimensions_3d.len());
            let _ = self.update(Message::Navigate(crate::viewport::Navigate::Pick {
                x: vx, y: vy, width: w, height: h, add: false,
            }));
            return Ok(json!({
                "hit": before != (self.measure.picks.len(), self.document.dimensions_3d.len()),
                "dimension_references": self.measure.picks.len(),
                "placed": self.document.dimensions_3d.len() > before.1,
            }));
        }
        if flag(a, "select").unwrap_or(false) && self.grid_name_hit(vx, vy, w, h).is_some() {
            let _ = self.update(Message::Navigate(crate::viewport::Navigate::Pick {
                x: vx, y: vy, width: w, height: h, add: false,
            }));
            return Ok(json!({ "hit": true, "grid_name": self.modeller.grid_name_edit.as_ref().map(|g| &g.value) }));
        }
        // Grid handles own the click even over a solid or empty space. Dispatch
        // through the viewport before doing any ray or structural hit tests.
        if self.modeller.grid_edit.is_some() && flag(a, "select").unwrap_or(false) {
            let _ = self.update(Message::Navigate(crate::viewport::Navigate::Pick {
                x: vx, y: vy, width: w, height: h, add: false,
            }));
            let edit = self.modeller.grid_edit.as_ref();
            let count = edit.map_or(0, |e| e.selected.len());
            return Ok(json!({
                "hit": count > 0, "selected_grid_ends": count,
                "moving": edit.is_some_and(|e| e.moving.is_some()),
            }));
        }
        let hit = self.hit_at(vx, vy);
        // Profile and line tools own the click even over a grid or a structural member.
        let editing_lines = flag(a, "select").unwrap_or(false) && (self.modeller.sketch.is_some() || self.modeller.pair_edit.is_some());
        // a grid line drawn there (its bubble, or within 5 px of its line where it is seen), as a
        // click takes it first (unless it measures or places a plane)
        // a tool of the Modeller takes the click before a grid line does (see `App::pick`)
        let tool = self.modeller.transform.is_some() || self.modeller.grid_tool || self.modeller.tool.is_some() || self.modeller.edit.is_some();
        let clicks = !editing_lines && self.measure.tool.is_none() && !self.plane_picking && !(tool && flag(a, "select").unwrap_or(false));
        let grid = self.grid_under(vx, vy, w, h, hit.as_ref().map(|h| h.point)).filter(|_| clicks);
        if let (Some(g), Some(model)) = (grid, self.model.clone()) {
            if flag(a, "select").unwrap_or(false) {
                self.pick_grid(Some(g));
            }
            let mut out = grid_json(&model.project.grids[g]);
            out["hit"] = json!(true);
            return Ok(out);
        }
        let structural = if editing_lines { None } else { self.pick_structural(vx, vy, w, h, hit.as_ref().map(|h| h.point)) };
        if flag(a, "select").unwrap_or(false) {
            match &structural {
                // what was found is selected, as a click would (no second pick)
                Some(s) if self.measure.tool.is_none() && !self.plane_picking => self.click_structural(s.element, false),
                _ => self.pick(vx, vy, w, h, false),
            }
        }
        // a structural node or member drawn there (within 8 px of a node, 6 px of a member)
        if let (Some(s), Some(model)) = (structural, self.model.as_ref()) {
            return Ok(json!({
                "hit": true,
                "structural": if s.node { "node" } else { "member" },
                "element": crate::structural::id_json(s.element),
                "point": jv(s.world),
                "pixels_away": round(s.px),
                "properties": props_json(model.element_props(s.element)),
                "distance_from_camera": round(s.world.distance(self.camera.eye())),
            }));
        }
        Ok(match hit {
            Some(h) => {
                let mut out = self.hit_json(&h);
                out["snapped_corner"] = jv(self.snap(&h));
                out
            }
            None => {
                // a click picks more than a triangle of the 3D view: when it selected something
                // the answer says so
                let selected = self.selection_json();
                if selecting && selected != selected_before && !selected.is_null() {
                    json!({ "hit": true, "selected": selected, "note": "no triangle of the 3D view lies under the pixel, but the click selected this" })
                } else {
                    json!({ "hit": false, "note": "nothing there (empty space, hidden layer or cut away)" })
                }
            }
        })
    }
}
