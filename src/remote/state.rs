//! What a remote client reads of the app: the model, the camera, the section, the selection,
//! layers, models, views and the project.

use super::*;

#[easy_ext::ext(RemoteStateExt)]
pub impl App {
    // ---- state ----

    fn model_json(&self) -> Value {
        let Some(m) = &self.model else { return Value::Null };
        let elements: usize = element_layers(m).len();
        let mut out = json!({
            "file": m.path.display().to_string(),
            "format": m.format,
            "file_size_bytes": m.file_size.get(),
            "load_time_s": round(m.load_time.as_secs_f32()),
            "layers": m.layers.len(),
            "vertices": m.vertex_count(),
            "triangles": m.triangle_count(),
            "points": m.point_count(),
            "elements": elements,
            "views": m.views.len(),
            "levels": m.project.levels.len(),
            "rooms": m.project.rooms.len(),
            "grids": m.project.grids.len(),
            "bounds": self.world_bounds().map(|b| jbounds(&b)),
            "fit_bounds": self.fit_bounds().map(|b| jbounds(&b)),
            "units": "metres (Revit, SketchUp, glTF); OBJ, STL and PLY keep the file's own units",
            "up_axis": "Z",
        });
        // of a file too heavy to show in full
        if let Some(c) = m.project.coverage.or_else(|| self.models.iter().find_map(|e| e.model.project.coverage)) {
            out["coverage"] = json!({
                "models_shown": c.shown,
                "models_in_file": c.models,
                "simplified_elements": c.simplified,
                "note": "simplified elements have fewer triangles than in the file: what is measured or checked on their shape is about right",
            });
        }
        if !m.structural.is_empty() {
            let count = |f: fn(&bim_structural::AnalysisModel) -> usize| m.structural.iter().map(|p| f(&p.doc)).sum::<usize>();
            out["structural"] = json!({
                "models": m.structural.len(),
                "nodes": count(|d| d.nodes.len()),
                "members": count(|d| d.members.len()),
                "surfaces": count(|d| d.surfaces.len()),
                "objects": m.structural_index.len(),
                "note": "structural objects are elements: get_element, find_elements and the *_structural tools take their ids",
            });
        }
        out
    }

    fn camera_json(&self) -> Value {
        let c = &self.camera;
        json!({
            "eye": jv(c.eye()),
            "target": jv(c.target),
            "view_direction": jv((c.target - c.eye()).normalize_or_zero()),
            "yaw_deg": round(c.yaw.to_degrees()),
            "pitch_deg": round(c.pitch.to_degrees()),
            "distance": round(c.distance),
            "fov_deg": round(c.fov_y.to_degrees()),
            "projection": if c.ortho { "orthographic" } else { "perspective" },
        })
    }

    fn section_json(&self) -> Value {
        match self.section {
            Some(s) => json!({
                "enabled": self.section_on,
                "min": jv(s.min),
                "max": jv(s.max),
                "turn_deg": round(s.turn.to_degrees()),
                "pivot": jv(s.pivot),
                "world_bounds": jbounds(&s.world_bounds()),
                "fill_cut": self.section_fill,
            }),
            None => Value::Null,
        }
    }

    fn plane_json(&self) -> Value {
        match (self.plane, self.world_bounds()) {
            (Some(p), Some(world)) => {
                let (lo, hi) = p.range(&world);
                json!({
                    "normal": jv(p.normal),
                    "offset": round(p.offset),
                    "cuts_away": "points with normal Â· p > offset",
                    "range": [round(lo), round(hi)],
                    "fill_cut": self.section_fill,
                })
            }
            _ => Value::Null,
        }
    }

    /// The selected elements (or layer) and the first one's properties; structural objects listed
    /// apart (`structural`), their first one's properties shown when no mesh element is
    /// selected.
    fn selection_json(&self) -> Value {
        let Some(model) = &self.model else { return Value::Null };
        // a picked grid line, picked alone
        if let Some(grid) = self.picked_grid.and_then(|g| model.project.grids.get(g)) {
            return grid_json(grid);
        }
        let structural: Vec<Value> = self.structural.selected.iter().map(|&id| crate::structural::id_json(id)).collect();
        let Some((layer, element)) = self.selected else {
            let Some(&first) = self.structural.selected.first() else { return Value::Null };
            return json!({
                "layer": Value::Null,
                "element": crate::structural::id_json(first),
                "elements": [],
                "structural": structural,
                "properties": props_json(model.element_props(first)),
                "bounds": self.selection_bounds().map(|b| jbounds(&b)),
            });
        };
        let mut ids: Vec<u64> = self
            .selection
            .iter()
            .filter_map(|&(l, first, _)| model.layers.get(l)?.element_at(first as usize / 3))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        json!({
            "layer": model.layers.get(layer).map(|l| l.name.clone()),
            "element": element,
            "elements": ids,
            "properties": element.map(|id| props_json(model.element_props(id))),
            "project_data": element.and_then(|id| self.project_metadata(id)),
            "facts": element.map(|id| facts_json(self.element_facts(id))),
            "structural": structural,
            "bounds": self.selection_bounds().map(|b| jbounds(&b)),
        })
    }

    fn state_json(&self) -> Value {
        let (status, message) = match &self.status {
            Status::Ready => ("ready", String::new()),
            Status::Loading { file, since, .. } => ("loading", format!("{file}, {:.0} s", since.elapsed().as_secs_f32())),
            Status::Saving { file, since } => ("saving", format!("{file}, {:.0} s", since.elapsed().as_secs_f32())),
            Status::Loaded(s) => ("loaded", s.clone()),
            Status::Error(e) => ("error", e.clone()),
        };
        json!({
            "status": status,
            "message": message,
            // the file a save goes into, else the one that was opened, and whether something was
            // changed since it was opened or saved
            "path": self.saved_into().or_else(|| Some(self.model.as_ref()?.path.clone())).filter(|p| !p.as_os_str().is_empty()).map(|p| p.display().to_string()),
            "unsaved": self.unsaved(),
            // a part of the file being read shows; its model is not there yet
            "preview": self.preview_shown().is_some(),
            "model": self.model_json(),
            "camera": self.camera_json(),
            "display": {
                "mode": mode_name(self.mode),
                "grid": self.grid,
                "model_origins": self.show_model_origins,
                "grid_lines": self.show_grids,
                "flip_up": self.flip_up,
            },
            "section_box": self.section_json(),
            "section_plane": self.plane_json(),
            "placing_section_plane": self.plane_picking,
            "selection": self.selection_json(),
            "selection_count": self.sel.len(),
            "hidden_count": self.hidden.len(),
            "active_view": self.active_view.and_then(|i| self.model.as_ref()?.views.get(i).map(|v| v.name.clone())),
            "shown_sheet": self.active_sheet.and_then(|i| self.model.as_ref()?.project.sheets.get(i).map(|s| s.title.clone())),
            "shown_schedule": self.active_schedule.and_then(|i| self.schedules.get(i).map(|s| s.name.clone())),
            "viewport": { "width": round(self.viewport_size.0), "height": round(self.viewport_size.1) },
            "measurements": self.measurements.iter().map(|m| m.label.clone()).collect::<Vec<_>>(),
            "dimension_tool": self.measure.tool == Some(crate::measure::Tool::Dimension),
            "dimension_references": if self.measure.tool == Some(crate::measure::Tool::Dimension) { self.measure.picks.len() } else { 0 },
            "dimensions": self.scene_dimensions().map(|(_, d)| json!({
                "start": d.start, "end": d.end, "offset": d.offset,
                "length": glam::Vec3::from_array(d.start).distance(glam::Vec3::from_array(d.end)),
            })).collect::<Vec<_>>(),
        })
    }

    // ---- layers, views, project ----

    fn list_layers(&self, a: &Value) -> Answer {
        let model = self.require_model()?;
        let filter = a.get("filter").and_then(Value::as_str).unwrap_or("").to_lowercase();
        let layers: Vec<Value> = model
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| filter.is_empty() || l.name.to_lowercase().contains(&filter))
            .map(|(i, l)| {
                let [r, g, b] = l.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                json!({
                    "index": i,
                    "name": l.name,
                    "visible": self.visible.get(i).copied().unwrap_or(true),
                    "triangles": l.triangle_count(),
                    "points": l.point_count(),
                    "elements": l.elements.len(),
                    "color": format!("#{r:02x}{g:02x}{b:02x}"),
                })
            })
            .collect();
        Ok(paged("layers", layers, page(a, 100, MAX_LIST)))
    }

    /// Layer indices for a list of indices and/or names (exact name first, else name contains).
    fn layer_indices(&self, model: &Model, spec: &Value) -> Result<Vec<usize>, String> {
        if spec.as_str() == Some("all") {
            return Ok((0..model.layers.len()).collect());
        }
        let items: Vec<&Value> = match spec {
            Value::Array(a) => a.iter().collect(),
            Value::Null => return Err("layers is required (indices, names or \"all\")".into()),
            v => vec![v],
        };
        let mut out = Vec::new();
        for item in items {
            if let Some(i) = item.as_u64() {
                let i = i as usize;
                if i >= model.layers.len() {
                    return Err(format!("no layer {i}"));
                }
                out.push(i);
            } else if let Some(name) = item.as_str() {
                let lower = name.to_lowercase();
                let exact: Vec<usize> = (0..model.layers.len()).filter(|&i| model.layers[i].name.to_lowercase() == lower).collect();
                let found = if exact.is_empty() {
                    (0..model.layers.len()).filter(|&i| model.layers[i].name.to_lowercase().contains(&lower)).collect()
                } else {
                    exact
                };
                if found.is_empty() {
                    return Err(format!("no layer named '{name}'"));
                }
                out.extend(found);
            }
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    fn set_layer_visibility(&mut self, a: &Value) -> Answer {
        let model = self.require_model()?;
        let layers = self.layer_indices(&model, a.get("layers").unwrap_or(&Value::Null))?;
        if flag(a, "isolate").unwrap_or(false) {
            for (i, v) in self.visible.iter_mut().enumerate() {
                *v = layers.contains(&i);
            }
        } else {
            let visible = flag(a, "visible").ok_or("visible (true/false) or isolate is required")?;
            for &i in &layers {
                let _ = self.update(Message::Layer(i, visible));
            }
        }
        let shown: Vec<&str> = (0..model.layers.len()).filter(|&i| self.visible[i]).map(|i| model.layers[i].name.as_str()).collect();
        Ok(json!({ "changed": layers.len(), "visible_layers": shown.len(), "hidden_layers": model.layers.len() - shown.len() }))
    }

    /// The models open together, in the order they were opened: the file, whether it shows, and
    /// which layers are its own.
    fn models_json(&self) -> Value {
        let one = |i: usize, model: &Model, visible: bool, layers: std::ops::Range<usize>| {
            json!({ "index": i, "file": model.path.file_name().map(|n| n.to_string_lossy().to_string()), "format": model.format, "visible": visible, "first_layer": layers.start, "layers": layers.len() })
        };
        let models: Vec<Value> = if self.models.is_empty() {
            self.model.iter().map(|m| one(0, m, true, 0..m.layers.len())).collect()
        } else {
            self.models.iter().enumerate().map(|(i, e)| one(i, &e.model, e.visible, e.layers.clone())).collect()
        };
        json!({ "models": models })
    }

    fn list_views(&self, a: &Value) -> Answer {
        let model = self.require_model()?;
        let views: Vec<Value> = model
            .views
            .iter()
            .enumerate()
            .map(|(i, v)| json!({ "index": i, "name": v.name, "kind": kind_name(v.kind), "level": v.level, "active": self.active_view == Some(i) }))
            .collect();
        Ok(paged("views", views, page(a, 100, MAX_LIST)))
    }

    fn remote_apply_view(&mut self, a: &Value) -> Answer {
        let model = self.require_model()?;
        let spec = a.get("view").ok_or("view (index or name) is required")?;
        let i = match spec.as_u64() {
            Some(i) => i as usize,
            None => {
                let name = spec.as_str().ok_or("view must be an index or a name")?.to_lowercase();
                model
                    .views
                    .iter()
                    .position(|v| v.name.to_lowercase() == name)
                    .or_else(|| model.views.iter().position(|v| v.name.to_lowercase().contains(&name)))
                    .ok_or(format!("no view named '{name}'"))?
            }
        };
        if i >= model.views.len() {
            return Err(format!("no view {i}"));
        }
        self.apply_view(i);
        self.finish_animation();
        Ok(json!({ "view": model.views[i].name, "camera": self.camera_json(), "section_box": self.section_json() }))
    }

    fn project_info(&self, a: &Value) -> Answer {
        let model = self.require_model()?;
        let p = &model.project;
        // levels and grids up to MAX_LIST; rooms (with all their parameters) a page at a time
        let (offset, limit) = page(a, 20, 50);
        let rooms: Vec<Value> = p.rooms.iter().skip(offset).take(limit).map(|r| json!({
            "number": r.number,
            "name": r.name,
            "level": r.level,
            "parameters": Value::Object(r.extra.iter().map(|(k, v)| (k.clone(), json!(v))).collect()),
        })).collect();
        let authored = self.modeller.in_modeller && self.modeller.shown.is_some();
        let (level_count, levels): (usize, Vec<Value>) = if authored {
            let levels = self.document.levels();
            (levels.len(), levels.iter().take(MAX_LIST).map(|l| json!({"name": l.name, "elevation": l.elevation})).collect())
        } else {
            (p.levels.len(), p.levels.iter().take(MAX_LIST).map(|(n,z)| json!({"name":n, "elevation":round(*z)})).collect())
        };
        let truncated = level_count > MAX_LIST || p.grids.len() > MAX_LIST || offset.saturating_add(rooms.len()) < p.rooms.len();
        Ok(json!({
            "info": Value::Object(p.info.iter().map(|(k, v)| (k.clone(), json!(v))).collect()),
            "levels": levels,
            "level_count": level_count,
            "phases": p.phases,
            "grids": p.grids.iter().take(MAX_LIST).map(|g| json!({ "name": g.name, "a": g.a, "b": g.b })).collect::<Vec<_>>(),
            "grid_count": p.grids.len(),
            "rooms": rooms,
            "room_count": p.rooms.len(),
            "rooms_offset": offset,
            "truncated": truncated,
        }))
    }
}
