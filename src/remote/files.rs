//! Opening and saving a file for a remote client, and the screenshot it asks for.

use super::*;

#[easy_ext::ext(RemoteFilesExt)]
pub impl App {
    fn require_model(&self) -> Result<Arc<Model>, String> {
        self.model.clone().ok_or_else(|| "no model is open: call open_file first".to_string())
    }

    // ---- files ----

    /// Takes the house style of a `brand.yaml`, or of the folder one is in, with the logo beside
    /// it, as the Library does with a file picked there. How many things it took.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    fn take_brand_file(&mut self, path: &str) -> Result<usize, String> {
        let given = std::path::Path::new(path);
        let file = if given.is_dir() { ["brand.yaml", "brand.yml"].map(|name| given.join(name)).into_iter().find(|f| f.is_file()).ok_or(format!("{path}: there is no brand.yaml in this folder"))? } else { given.to_path_buf() };
        let size = file.metadata().map_err(|e| format!("{}: {e}", file.display()))?.len();
        if size > 8 << 20 {
            return Err(format!("{}: too large for a brand.yaml", file.display()));
        }
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        // (a logo elsewhere on the disk is not read: only the folder was named)
        let beside = bim_library::house::brand_value(&text, "logos", "main").is_none_or(|name| std::path::Path::new(&name).components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)));
        let text = if beside { suite_library::house::with_logo(text, &file) } else { text };
        let text = suite_library::house::with_letterhead(text, &file);
        let _ = self.update(Message::House(crate::app::kinds::library::house::HouseMessage::BrandRead(Some(Ok(text)))));
        match self.house_view.refused.take() {
            Some(why) => Err(format!("{}: {why}", file.display())),
            None => Ok(self.house_view.brand.as_deref().and_then(|taken| taken.parse().ok()).unwrap_or(0)),
        }
    }

    fn remote_open(&mut self, call: RemoteCall) -> Task<Message> {
        // several files at once: all added (the first opened, without `add`), the scene built once
        if let Some(list) = call.args.get("paths").and_then(Value::as_array) {
            let mut sources = Vec::new();
            for p in list.iter().filter_map(Value::as_str) {
                match confine(p) {
                    // a file, or a model kept as a folder (a Tekla model folder)
                    Ok(path) if path.is_file() || crate::loaders::opens_folder(&path) => sources.push(crate::loaders::Source::File(path)),
                    Ok(path) => {
                        call.answer(Err(format!("no such file: {}", path.display())));
                        return Task::none();
                    }
                    Err(e) => {
                        call.answer(Err(e));
                        return Task::none();
                    }
                }
            }
            if sources.is_empty() || matches!(self.status, Status::Loading { .. }) {
                call.answer(Err("paths is empty, or another file is still loading".into()));
                return Task::none();
            }
            let add = flag(&call.args, "add").unwrap_or(false) && self.model.is_some();
            let task = if add {
                self.update(Message::AddSeveral(sources))
            } else {
                let first = sources.remove(0);
                let crate::loaders::Source::File(first) = first else { return Task::none() };
                let task = self.update(Message::Open(first));
                self.queue_added(sources);
                task
            };
            self.remote.pending_load.push(call);
            return task;
        }
        let Some(path) = call.args.get("path").and_then(Value::as_str) else {
            call.answer(Err("path or paths is required".into()));
            return Task::none();
        };
        let path = match confine(path) {
            Ok(p) => p,
            Err(e) => {
                call.answer(Err(e));
                return Task::none();
            }
        };
        if !path.is_file() && !crate::loaders::opens_folder(&path) {
            call.answer(Err(format!("no such file: {}", path.display())));
            return Task::none();
        }
        if matches!(self.status, Status::Loading { .. }) {
            call.answer(Err("another file is still loading".into()));
            return Task::none();
        }
        // beside the models open, as Add does, or in their place
        let add = flag(&call.args, "add").unwrap_or(false) && self.model.is_some();
        let task = self.update(if add { Message::AddPicked(Some(crate::loaders::Source::File(path))) } else { Message::Open(path) });
        if let Status::Error(message) = &self.status {
            // A linked project with no accessible sources fails before a load task exists.
            call.answer(Err(message.clone()));
        } else {
            self.remote.pending_load.push(call);
        }
        task
    }

    /// The IFCX file that is open, when a save goes into it: what others wrote in it stays, also
    /// what they wrote since it was opened. None for several files together and for a file that is
    /// written anew (a packed one, an earlier version of IFCX).
    fn saved_into(&self) -> Option<PathBuf> {
        let opened = self.opened_file();
        // (held while a save is under way)
        let opened = opened.try_lock().ok()?;
        opened.as_ref().map(|file| file.path().to_path_buf()).filter(|path| crate::loaders::has_extension(path, &["ifcx"]))
    }

    /// Whether a call of `save_file` that names no path is to go into the open file.
    fn saves_in_place(&self, a: &Value, path: &std::path::Path) -> bool {
        a.get("path").and_then(Value::as_str).is_none_or(|p| p.trim().is_empty()) && self.saved_into().is_some_and(|open| open == path)
    }

    /// Where `save_file` writes: `path` (in the work folder), else into the open IFCX file, else
    /// next to the open file as IFCX. Only formats the viewer writes, and another file that exists
    /// only with `overwrite`. An IFCX file that would be written anew is not replaced by itself:
    /// `a.ifcx` is then saved as `a-viewer.ifcx` beside it.
    fn save_target(&self, a: &Value) -> Result<PathBuf, String> {
        let model = self.require_model()?;
        if matches!(self.status, Status::Loading { .. } | Status::Saving { .. }) {
            return Err("a file is still loading or saving".into());
        }
        // a variant's own file is looked at, as in the interface: Save is not what it takes, and
        // the default path (beside the file, in the project's folder) is not a place for a copy
        if let Some(viewed) = self.modeller.options_ui.viewed.clone() {
            let asked = a.get("path").and_then(Value::as_str).filter(|p| !p.trim().is_empty());
            let same = asked.is_none_or(|p| confine(p).is_ok_and(|p| p == viewed || matches!((p.canonicalize(), viewed.canonicalize()), (Ok(x), Ok(y)) if x == y)));
            if same {
                let language = a.get("language").and_then(Value::as_str).and_then(openaec_ui::Language::from_code).unwrap_or(openaec_ui::Language::English);
                return Err(suite_modeller::options::refusal_text(bim_core::options::OptionsRefusal::ViewOnly, language).to_string());
            }
        }
        let default_ext = crate::export::registry()[0].extensions()[0];
        let mut path = match a.get("path").and_then(Value::as_str).filter(|p| !p.trim().is_empty()) {
            Some(p) => confine(p)?,
            None if self.saved_into().is_some() => {
                let path = self.saved_into().unwrap_or_default();
                #[cfg(not(target_arch = "wasm32"))]
                choice::may_save(a, &path)?;
                // (the place as it was opened: a save goes into that file by its path)
                confine(&path.to_string_lossy())?;
                path
            }
            None if model.path.as_os_str().is_empty() => return Err("the model has no file; give a path".into()),
            None => {
                let mut path = model.path.with_extension(default_ext);
                if crate::loaders::has_extension(&model.path, &[default_ext]) {
                    let stem = model.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    path.set_file_name(format!("{stem}-viewer.{default_ext}"));
                }
                #[cfg(not(target_arch = "wasm32"))]
                choice::may_save(a, &path)?;
                confine(&path.to_string_lossy())?
            }
        };
        if path.extension().is_none() {
            path.set_extension(default_ext);
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        crate::export::writer_for(&name).map_err(|e| format!("{e}: the viewer saves models as IFCX (.ifcx) or IFC (.ifc)"))?;
        if path.parent().is_some_and(|d| !d.as_os_str().is_empty() && !d.is_dir()) {
            return Err(format!("the folder of {} does not exist", path.display()));
        }
        if path.exists() && !flag(a, "overwrite").unwrap_or(false) && !self.saves_in_place(a, &path) {
            return Err(format!("{} exists; pass overwrite: true to replace it, or another path", path.display()));
        }
        Ok(path)
    }

    /// The schema `save_file` writes a `.ifc` in: `schema` (IFC4, IFC4X3), else IFC 4. Only for a
    /// `.ifc`.
    fn save_schema_of(a: &Value, path: &std::path::Path) -> Result<crate::export::IfcSchema, String> {
        let Some(name) = a.get("schema").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
            return Ok(crate::export::IfcSchema::Ifc4);
        };
        let schema = crate::export::IfcSchema::parse(name).ok_or_else(|| format!("unknown schema {name}: IFC4 or IFC4X3"))?;
        if !crate::loaders::has_extension(path, &["ifc"]) {
            return Err("a schema is for a .ifc path".into());
        }
        Ok(schema)
    }

    fn remote_save(&mut self, call: RemoteCall) -> Task<Message> {
        match self.save_target(&call.args).and_then(|path| Self::save_schema_of(&call.args, &path).map(|schema| (path, schema))) {
            Ok((path, _)) if path.to_string_lossy().to_ascii_lowercase().ends_with(crate::app::project_file::SUFFIX) => {
                let started = std::time::Instant::now();
                let result = self.write_project(&path, flag(&call.args, "overwrite").unwrap_or(false));
                call.answer(result.map(|count| json!({
                    "saved": path.display().to_string(), "models": count,
                    "bytes": std::fs::metadata(&path).ok().map(|f| f.len()),
                    "seconds": round(started.elapsed().as_secs_f32())
                })));
                Task::none()
            }
            Ok((path, schema)) => {
                self.save_schema = schema;
                let replace = flag(&call.args, "overwrite").unwrap_or(false) || self.saves_in_place(&call.args, &path);
                let task = self.start_save(path, replace);
                self.remote.pending_save.push(call);
                task
            }
            Err(e) => {
                call.answer(Err(e));
                Task::none()
            }
        }
    }

    /// Answers the `save_file` calls once the file is written (one save runs at a time, see
    /// [`App::start_save`], so this result is theirs).
    fn remote_saved(&mut self, result: &Result<(PathBuf, f32), String>) {
        let answer = result.clone().map(|(path, secs)| {
            let bytes = std::fs::metadata(&path).map(|m| m.len()).ok();
            json!({ "saved": path.display().to_string(), "bytes": bytes, "seconds": round(secs) })
        });
        for call in self.remote.pending_save.drain(..) {
            call.answer(answer.clone());
        }
    }

    /// Answers the `open_file` calls once a load has finished.
    fn remote_loaded(&mut self) {
        let answer = match &self.status {
            Status::Error(e) => Err(e.clone()),
            _ => Ok(self.model_json()),
        };
        for call in self.remote.pending_load.drain(..) {
            call.answer(answer.clone());
        }
    }

    // ---- screenshots ----

    /// Answers the `screenshot` calls with the captured window (or its viewport).
    fn remote_shot(&mut self, shot: window::Screenshot) {
        for call in std::mem::take(&mut self.remote.pending_shots) {
            let answer = self.shot_answer(&shot, &call.args);
            call.answer(answer);
        }
    }

    /// The captured window, or its viewport alone: the size and the pixels.
    fn shot_area(&self, shot: &window::Screenshot, viewport: bool) -> (u32, u32, Vec<u8>) {
        let s = shot.scale_factor;
        let (w, h) = (shot.size.width, shot.size.height);
        if !viewport {
            return (w, h, shot.rgba.to_vec());
        }
        let x = ((self.viewport_origin.0 * s).round().max(0.0) as u32).min(w.saturating_sub(1));
        let y = ((self.viewport_origin.1 * s).round().max(0.0) as u32).min(h.saturating_sub(1));
        let cw = ((self.viewport_size.0 * s).round() as u32).clamp(1, w - x);
        let ch = ((self.viewport_size.1 * s).round() as u32).clamp(1, h - y);
        (cw, ch, crop(&shot.rgba, w, x, y, cw, ch))
    }

    fn shot_answer(&mut self, shot: &window::Screenshot, a: &Value) -> Answer {
        if shot.size.width == 0 || shot.size.height == 0 {
            return Err("the window is minimised: there is nothing to see of it".into());
        }
        let viewport = a.get("area").and_then(Value::as_str).unwrap_or("viewport") != "window";
        let (mut w, mut h, mut rgba) = self.shot_area(shot, viewport);
        let max = a.get("max_size").and_then(Value::as_u64).unwrap_or(1600).clamp(64, 8192) as u32;
        if w.max(h) > max {
            let f = max as f32 / w.max(h) as f32;
            let (nw, nh) = (((w as f32 * f).round() as u32).max(1), ((h as f32 * f).round() as u32).max(1));
            rgba = downscale(&rgba, w, h, nw, nh);
            (w, h) = (nw, nh);
        }
        // the viewport shows through: make the PNG opaque
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        let png = encode_png(w, h, &rgba)?;
        let mut out = json!({ "area": if viewport { "viewport" } else { "window" }, "width": w, "height": h });
        if viewport {
            self.remote.shot_image = Some((w, h));
            out["note"] = json!("Screen coordinates for pick, select, section_plane and measure are pixels of this image.");
        }
        if let Some(path) = a.get("save_to") {
            let path = shot_target(path, a)?;
            crate::export::write_file(&path, flag(a, "overwrite").unwrap_or(false), |out| out.write_all(&png))
                .map_err(|e| format!("save_to {}: {e}", path.display()))?;
            out["saved_to"] = json!(path.display().to_string());
        }
        out["png_base64"] = json!(base64(&png));
        Ok(out)
    }
}
