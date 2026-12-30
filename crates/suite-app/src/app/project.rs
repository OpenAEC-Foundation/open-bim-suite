use super::*;

impl App {
    /// Starts saving the model to `path` (Save as, or `save_file`). One save at a time: a dialog
    /// that was open before another save started gets nothing, so the `Saved` that follows is
    /// always the answer to the save that is running.
    pub fn start_save(&mut self, mut path: PathBuf, replace: bool) -> Task<Message> {
        if self.model.is_none() || matches!(self.status, Status::Loading { .. } | Status::Saving { .. }) {
            return Task::none();
        }
        if path.extension().is_none() {
            path.set_extension(export::registry()[0].extensions()[0]);
        }
        // a variant's own file is looked at: it is not saved over
        if let Some(viewed) = self.modeller.options_ui.viewed.clone() {
            let same = path == viewed || matches!((path.canonicalize(), viewed.canonicalize()), (Ok(a), Ok(b)) if a == b);
            if same && self.refuse_view_only() {
                return Task::none();
            }
        }
        if crate::loaders::has_extension(&path, &["ifcx"]) {
            self.sync_library_for_save();
        }
        // a modelled project kept in Git: its files and a commit
        if let Some(task) = self.save_design_options(&path) {
            return task;
        }
        let Some(model) = self.model.clone() else { return Task::none() };
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.status = Status::Saving { file, since: Instant::now() };
        let schema = std::mem::take(&mut self.save_schema);
        save_task(self.opened_file(), model, self.document_now(), path, replace, schema)
    }

    /// Before a save into an IFCX file: the library goes into the file with the model shown, and
    /// not every change of it shows the model again (a code, a price, a drawing set). When the
    /// library is no longer the one the model was shown with, the model is shown again first.
    pub(crate) fn sync_library_for_save(&mut self) {
        if self.modeller.shown.is_some() && self.modeller.kept.library.as_ref().is_some_and(|shown| *shown != self.library) {
            self.show_modelled();
        }
    }

    /// The IFCX file a save goes into; none for several files together, which are written as one
    /// new file.
    pub fn opened_file(&self) -> OpenedFile {
        if self.models.len() > 1 { Arc::default() } else { self.opened.clone() }
    }

    /// Keeps the IFCX file `model` was read from, with the project as it is right after opening.
    fn keep_opened(&mut self, model: &Model, now: Arc<Model>, document: Document) {
        let opened = model.project.source_text.clone().map(|text| export::ifcx_keep::Opened::new(model.path.clone(), text, now, document));
        self.opened = Arc::new(std::sync::Mutex::new(opened));
    }

    pub fn set_model(&mut self, model: Arc<Model>) {
        // the types, the drawing standard and the house style of the project that was open are that
        // project's: another file starts with the usual ones, and may hold its own
        if self.modeller.shown.is_some() {
            self.library = bim_library::Library::starter();
            self.standard = bim_library::drawing::Standard::netherlands();
        }
        if self.model.is_some() {
            self.take_house(self.first_house());
        }
        self.put_model(model);
    }

    /// Shows `model` alone, in the library and the house style there are.
    fn put_model(&mut self, model: Arc<Model>) {
        self.work_packages = Default::default();
        self.fm.register = Default::default();
        self.fm.touched = true;
        self.fm.shown = None;
        self.models_base.clear();
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        { self.collab.packages = Default::default(); }
        // a point marked to orbit about belonged to the model before
        self.nav.marked = None;
        self.picked_model = None;
        self.folded.clear();
        self.projected.clear();
        self.closed_models.clear();
        self.hidden = Arc::default();
        self.history.clear();
        self.parked_layers = None;
        self.parked_hidden = None;
        self.parked_histories.clear();
        self.new_document();
        self.models = vec![ModelEntry::new(model.clone(), 0)];
        // a simulation file opens coloured by its first field, at its first step
        self.field = fields::FieldView::of(&model);
        // the product shown stays the one it was
        self.modeller = self.modeller.anew();
        self.set_scene(model.clone());
        // the cut the file opens with (Rhino: the clipping plane of its perspective view)
        self.plane = model.project.section;
        // the file with its levels is where the modelled project's history starts
        self.settle_modelled();
        self.adopt_elements(&model);
        let now = self.model.clone().unwrap_or_else(|| model.clone());
        self.keep_opened(&model, now, self.document_now());
    }

    pub fn add_model(&mut self, model: Arc<Model>) {
        if self.model.is_none() {
            // it opens as the first: what was kept for it goes, else the next would take that
            self.placing_added.pop_front();
            self.hiding_added.pop_front();
            self.set_model(model);
            return;
        }
        if self.models.is_empty() {
            self.models.push(ModelEntry::new(self.model.as_ref().unwrap().clone(), 0));
        }
        let first = self.models.last().map_or(0, |entry| entry.layers.end);
        self.models.push(ModelEntry::new(model, first));
        self.place_added();
        let opened = self.only_opened();
        self.combine_models();
        if opened {
            self.settle_opened();
        }
    }

    /// Puts the model added last where it was said to stand (`placing_added`), else lays it on
    /// the first by their grids.
    fn place_added(&mut self) {
        match (self.placing_added.pop_front().flatten(), self.models.last_mut()) {
            (Some((moved, turned)), Some(added)) => (added.placed.moved, added.placed.turned) = (moved, turned),
            // by the base of the project, once the scene says where its file lies (`place_new`)
            (_, Some(added)) if !self.models_base.is_empty() && self.project_opening.is_none() => added.placed.by_project = true,
            _ => self.align_added(),
        }
        if self.hiding_added.pop_front() == Some(true) {
            if let Some(added) = self.models.last_mut() {
                added.visible = false;
            }
        }
    }

    /// Lays the model added last on the first by the grids they share (see [`crate::align`]): the
    /// architect's and the structural engineer's model often each have their own zero point. The
    /// move is the model's own, as when typed in the right pane, so it shows there and can be
    /// changed.
    fn align_added(&mut self) {
        let [reference, .., added] = self.models.as_slice() else { return };
        if reference.placed.turned != 0.0 || added.placed.moved != glam::DVec3::ZERO {
            return;
        }
        let Some(aligned) = crate::align::on_grids(&reference.model.project.grids, &added.model.project.grids) else { return };
        let by = aligned.by + reference.placed.moved;
        if by.length() < 0.001 {
            return;
        }
        let name = added.model.file_name();
        self.aligned.push(format!("{name} laid on the first model by {} grids ({:.3}, {:.3} m)", aligned.grids, by.x, by.y));
        if let Some(added) = self.models.last_mut() {
            added.placed.moved = by;
        }
    }

    /// The discipline and the party of each open model, in the order of the models.
    pub fn model_labels(&self) -> Vec<(String, String)> {
        self.models.iter().map(|entry| (entry.discipline.clone(), entry.party.clone())).collect()
    }

    /// Builds the scene of the open models, each at its place, and says what was aligned.
    fn combine_models(&mut self) {
        // A linked project's first file established a provisional baseline.
        // Levels and drawings contributed by its other files are loaded data.
        // Never absorb edits made while those files were loading.
        let restoring = self.project_opening.is_some() && !self.unsaved();
        self.place_opening();
        let sources: Vec<_> = self.models.iter().map(|entry| entry.model.clone()).collect();
        let places = |app: &App| -> (Vec<glam::DVec3>, Vec<f64>) { app.models.iter().map(|entry| (entry.placed.moved, entry.placed.turned)).unzip() };
        let (moves, turns) = places(self);
        // around a page that switches its models on one by one, the view stays where it looks: a
        // model that is added (or read ahead, switched off) does not send it back to the whole
        let looks = (self.models_apart && self.model.is_some()).then_some(self.camera);
        let mut scene = self.compose_files(&sources, &moves, &turns);
        if self.place_new(&scene) {
            let (moves, turns) = places(self);
            scene = self.compose_files(&sources, &moves, &turns);
        }
        self.set_scene(Arc::new(scene));
        self.restore_model_visibility();
        if let Some(camera) = looks {
            self.anim = None;
            self.camera = camera;
            self.keep_reach();
        }
        if restoring {
            self.settle_modelled();
        }
        if !self.aligned.is_empty() {
            let said = std::mem::take(&mut self.aligned).join(" · ");
            if let Status::Loaded(loaded) = &mut self.status {
                loaded.push_str(" · ");
                loaded.push_str(&said);
            }
        }
    }

    /// Use the same placement cache for linking, deferred drawings and edits.
    /// A source with a changed transform or id mapping gets fresh geometry.
    pub(crate) fn compose_files(&mut self, sources: &[Arc<Model>], moves: &[glam::DVec3], turns: &[f64]) -> Model {
        let labels = self.model_labels();
        if self.modeller.in_modeller {
            Model::combine_edited(sources, moves, turns, &labels, &mut self.modeller.kept.properties)
        } else {
            Model::combine_labelled(sources, moves, turns, &labels)
        }
    }

    /// Files to add after the one that is loading (see `add_queue`).
    pub fn queue_added(&mut self, sources: Vec<loaders::Source>) {
        self.add_queue = sources;
    }

    /// What the scene of the open models takes with `model` added to them, in bytes: the geometry
    /// of every file is copied into it. Nothing for the first, which is the scene itself.
    pub fn scene_bytes_with(&self, model: &Model) -> u64 {
        let Some(shown) = &self.model else { return 0 };
        let open = if self.models.is_empty() { shown.bytes() } else { self.models.iter().map(|entry| entry.model.bytes()).sum() };
        open + model.bytes()
    }

    /// Takes a model in among the open ones without building the scene: more follow, and the
    /// scene is built once (`add_model` of the last, or `rebuild_scene`).
    pub fn add_model_later(&mut self, model: Arc<Model>) {
        if self.models.is_empty() {
            if let Some(shown) = self.model.clone() {
                self.models.push(ModelEntry::new(shown, 0));
            }
        }
        let first = self.models.last().map_or(0, |entry| entry.layers.end);
        self.models.push(ModelEntry::new(model, first));
        self.place_added();
        self.scene_stale = true;
    }

    /// Builds the scene again from the open models.
    pub fn rebuild_scene(&mut self) {
        if self.models.len() > 1 {
            let opened = self.only_opened();
            self.combine_models();
            if opened {
                self.settle_opened();
            }
        }
    }

    pub fn restore_model_visibility(&mut self) {
        for entry in &self.models {
            for (layer, shown) in entry.layers.clone().zip(&entry.layer_visibility) {
                self.visible[layer] = entry.visible && *shown;
            }
        }
        self.refresh_structural_visibility();
    }

    pub(in crate::app) fn set_layer_visible(&mut self, layer: usize, shown: bool) {
        for entry in &mut self.models {
            if entry.layers.contains(&layer) {
                if shown && !entry.visible {
                    entry.visible = true;
                    for (i, value) in entry.layers.clone().zip(&entry.layer_visibility) { self.visible[i] = *value; }
                }
                entry.layer_visibility[layer - entry.layers.start] = shown;
                break;
            }
        }
        if let Some(value) = self.visible.get_mut(layer) { *value = shown; }
        self.refresh_structural_visibility();
    }

    pub fn set_scene(&mut self, model: Arc<Model>) {
        // Build expensive picking data on the existing edge worker before
        // the first wheel event. An edited scene gets its own slot by id.
        let pick = (model.triangle_count() >= 250_000).then(|| Arc::new(std::sync::OnceLock::new()));
        self.pick_index = Some((model.id, pick.clone().unwrap_or_default()));
        self.nav.wheel = None;
        self.nav.flat = None;
        crate::viewport::render::precompute_edges(&model, pick);
        // the views' tabs close: the 3D view's layers and undo come back first
        self.load_view(None);
        self.parked_histories.clear();
        self.context_menu = None;
        self.visible = model.layers.iter().map(|l| !l.hidden).collect();
        let (file, secs) = (model.file_name(), seconds_text(model.load_time.as_secs_f32()));
        self.status = Status::Loaded(
            generated_language().text("{file} geladen in {secs} s", "Loaded {file} in {secs} s").replace("{file}", &file).replace("{secs}", &secs)
                + &coverage_text(&model, generated_language()).or_else(|| contents_text(&model, generated_language())).map_or_else(String::new, |said| format!(" · {said}")),
        );
        self.document.recognise(&model);
        self.settle_pile_phases(&model);
        self.layer_bounds = Arc::new(model.layers.bounds().collect());
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        self.collab_before_scene_change();
        let previous = self.model.replace(model);
        self.settle_cloud(previous.as_deref());
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        self.refresh_package_index();
        self.section = None;
        self.section_on = false;
        self.plane = None;
        self.plane_picking = false;
        self.active_view = None;
        self.active_plan = None;
        self.open_plans.clear();
        self.model_view = None;
        self.open_doc_sheets.clear();
        self.active_doc_sheet = None;
        self.booklet = paper::Booklet::default();
        self.cuts.clear();
        self.cut_epoch += 1;
        self.sheet_pick = None;
        self.sheet_picks.clear();
        self.cut_edit = None;
        self.view_typing = None;
        self.mark_pick = None;
        self.open_schedules.clear();
        self.active_schedule = None;
        self.close_ifc();
        self.schedules.clear();
        self.own_tables = Default::default();
        self.schedules_pending = false;
        self.open_sheets.clear();
        self.open_drafts.clear();
        self.draft_pick = None;
        self.active_sheet = None; self.active_draft = None;
        self.explorer_open[0] = false;
        self.sel.clear();
        self.selected = None;
        self.selection.clear();
        self.picked_grid = None;
        self.structural.reset();
        self.measure.reset();
        self.measurements.clear();
        self.flip_up = false;
        self.layer_filter.clear();
        // Linked models keep each unchanged layer's vertex-to-element index.
        let reuse = previous.as_deref().filter(|_| self.modeller.in_modeller && self.models.len() > 1)
            .zip(self.explode_index.as_deref());
        self.hovered = None;
        self.explode_index = self.model.as_deref().map(|m| Arc::new(ExplodeIndex::rebuild(m, reuse)));
        self.refresh_surface_patterns();
        self.refresh_finishes();
        self.retag_read_labels();
        self.explode_on = false;
        self.explode = [0.0; 3];
        self.update_explode();
        self.first_view();
        // a drawing with nothing but sheets shows its first (there is nothing in 3D to look at)
        if self.model.as_ref().is_some_and(|m| m.layers.is_empty() && !m.project.sheets.is_empty()) {
            self.open_sheets.push(0);
            self.active_sheet = Some(0);
        }
    }

    /// For `--window-screenshot --drawing NAME`: the drawing is opened once the model is in.
    pub fn open_window_drawing(&mut self) {
        let Some(name) = self.window_drawing.take() else { return };
        let document = self.document_now();
        let plan = document.plans().iter().find(|p| p.name == name).map(|p| p.path.clone());
        let path = plan.or_else(|| document.sections().iter().find(|s| s.name == name).map(|s| s.path.clone()));
        match path {
            Some(path) => {
                let _ = self.update(Message::OpenPlan(Arc::from(path.as_str())));
                self.finish_animation();
            }
            None => eprintln!("error: no drawing {name} in the file"),
        }
    }

    /// For `--window-screenshot`: give the window time to render, then capture it.
    pub fn shot_after_delay(&self) -> Task<Message> {
        if self.window_shot.is_none() {
            return Task::none();
        }
        Task::perform(async { std::thread::sleep(std::time::Duration::from_millis(1500)) }, |_| Message::TakeShot)
    }

    /// Starts loading a model, unless one is loading already.
    pub fn open(&mut self, source: loaders::Source, add: bool) -> Task<Message> {
        self.pending_open = None;
        if matches!(self.status, Status::Loading { .. }) {
            return Task::none();
        }
        // another model: Save no longer writes over the file of the one before
        if !add {
            self.save_target = None;
        }
        // a project file: the files it names, each put back where the project had it
        #[cfg(not(target_arch = "wasm32"))]
        if let (loaders::Source::File(path), false) = (&source, add) {
            if let Some(project) = project_file::Project::peek(path) {
                let path = path.clone();
                return self.open_project(&path, project);
            }
        }
        // a scan project file or a folder of scans: the scans it lists or holds, one after another
        // (a folder that is a model of its own, such as a Tekla model folder, opens as that model)
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        if let loaders::Source::File(path) = &source {
            if let Some(task) = self.open_scan_project(path, add) {
                return task;
            }
        }
        // an IFCX file added to an IFCX model layers over it: the files load again as one model
        let last = self.models.last().map(|entry| entry.model.id).or(self.model.as_ref().map(|m| m.id));
        let composes = loaders::composes(&source);
        let restack = !self.independent_links && !self.models_apart && self.project_opening.is_none() && add && composes && !self.layer_stack.0.is_empty() && last.is_some() && last == self.layer_stack.1;
        let mut sources = if restack { self.layer_stack.0.clone() } else { Vec::new() };
        sources.push(source.clone());
        self.loading_stack = (sources.clone(), restack);
        self.adding_model = add;
        // (a part of it may show while it is read where nothing shows yet)
        self.preview = None;
        let progress = Arc::new(if self.model.is_none() && !add { loaders::Progress::with_preview() } else { loaders::Progress::default() });
        self.status = Status::Loading { file: source.name(), since: Instant::now(), progress: progress.clone() };
        load_task(sources, progress)
    }

    /// Opens the first of the files that wait (`add_queue`), beside the models that are in or, when
    /// none is, in the place of the file they were opened with. Every file that waits gives one
    /// answer ([`Message::Loaded`]), also when there is nothing to load (a folder without scans).
    pub fn open_next(&mut self, add: bool) -> Task<Message> {
        let next = self.add_queue.remove(0);
        // Save writes where it did for the first: these files belong to the same project
        let target = self.save_target.clone();
        self.status = Status::Loaded(String::new());
        let task = self.open(next.clone(), add);
        self.save_target = target;
        if matches!(self.status, Status::Loading { .. }) {
            return task;
        }
        let why = match std::mem::replace(&mut self.status, Status::Ready) {
            Status::Error(why) => why,
            _ => "there is nothing in it to open".into(),
        };
        self.loading_stack = (vec![next], false);
        self.adding_model = add;
        Task::done(Message::Loaded(Err(why)))
    }

    /// A file did not open: what was kept for it goes with it, and the files opened with it still
    /// come. The task that opens the next of them, or `None` when this was the last.
    pub fn not_opened(&mut self, why: String) -> Option<Task<Message>> {
        self.preview = None;
        let (stack, restack) = std::mem::take(&mut self.loading_stack);
        // a new revision that does not read leaves the model it was for as it is
        let revision = self.replacing.take().is_some();
        if self.adding_model && !restack && !revision {
            // its place among those that follow
            self.placing_added.pop_front();
            self.hiding_added.pop_front();
        }
        self.opened_together.1.push((stack.last().map(loaders::Source::name).unwrap_or_default(), why));
        (!self.add_queue.is_empty()).then(|| self.open_next(self.adding_model))
    }

    /// The last of the files opened together has answered: a project is set up with those that are
    /// in, and those that did not open are named. Whether any is in.
    pub fn settle_together(&mut self) -> bool {
        let (opened, failed) = std::mem::take(&mut self.opened_together);
        let mut named: Vec<String> = failed.iter().map(|(name, why)| format!("{name}: {why}")).collect();
        if opened == 0 && self.project_opening.take().is_some() {
            // no file of the project is in: what is shown is what was open before it, and Save
            // must not write that over the project
            self.save_target = None;
        }
        if let Some(opening) = &mut self.project_opening {
            opening.missing.append(&mut named);
        }
        self.settle_project();
        if !named.is_empty() {
            let l = crate::app::generated_language();
            let said = if opened == 0 {
                l.text("Geen van de {all} bestanden is geopend: {files}", "None of the {all} files opened: {files}")
            } else {
                l.text("{count} van de {all} bestanden niet geopend, de andere wel: {files}", "{count} of the {all} files did not open, the others did: {files}")
            };
            self.status = Status::Error(match failed.as_slice() {
                [(_, why)] if opened == 0 => why.clone(),
                _ => said.replace("{count}", &named.len().to_string()).replace("{all}", &(opened + named.len()).to_string()).replace("{files}", &named.join("; ")),
            });
        }
        opened > 0
    }

    /// Puts a model in the place of the last one (an IFCX stack with a file added).
    pub fn replace_last_model(&mut self, model: Arc<Model>) {
        if self.models.len() <= 1 {
            // the same project: the levels added stay, and its library and house style
            let document = std::mem::take(&mut self.document);
            self.put_model(model.clone());
            self.document = document;
            self.document.recognise(&model);
            self.settle_pile_phases(&model);
        } else {
            self.models.pop();
            self.add_model(model);
        }
    }

    /// Moving a model by two points: once the line between them is drawn, the model moves by it
    /// (its zero point along) and the line is not kept.
    pub fn move_model_by_line(&mut self) {
        let Some((i, before)) = self.moving_model else { return };
        if self.measure.results.len() <= before {
            return;
        }
        if self.align_pairs {
            return self.align_model_by_lines(i, before);
        }
        let line = match self.measure.results.pop() {
            Some(crate::measure::Measurement::Mark { points, .. }) if points.len() == 2 => Some((points[0], points[1])),
            _ => None,
        };
        self.moving_model = None;
        self.measure.tool = None;
        self.measure.picks.clear();
        self.measure.hover = None;
        let Some((from, to)) = line else { return };
        // the scene's frame: the points are in the view's, which may be turned up
        let by = self.model_matrix().inverse().transform_vector3(to - from).as_dvec3();
        self.note_placing();
        let Some(entry) = self.models.get_mut(i) else { return };
        entry.placed.base.clear();
        entry.placed.moved += by;
        let name = entry.model.file_name();
        self.replace_models();
        self.status = Status::Loaded(format!("{name} moved by {:.3}, {:.3}, {:.3} m", by.x, by.y, by.z));
    }

    /// Aligning by two pairs: once the second line is drawn, the model is turned and moved so
    /// the first point of each line lands on its second.
    fn align_model_by_lines(&mut self, i: usize, before: usize) {
        if self.measure.results.len() < before + 2 {
            return;
        }
        let mut line = || match self.measure.results.pop() {
            Some(crate::measure::Measurement::Mark { points, .. }) if points.len() == 2 => Some((points[0], points[1])),
            _ => None,
        };
        let (second, first) = (line(), line());
        self.moving_model = None;
        self.align_pairs = false;
        self.measure.tool = None;
        self.measure.picks.clear();
        self.measure.hover = None;
        let (Some(first), Some(second)) = (first, second) else { return };
        match self.align_model(i, first, second) {
            Ok(said) => self.status = Status::Loaded(said),
            Err(e) => self.status = Status::Error(e),
        }
    }

    /// Turns and moves model `i` so the first point of each pair (as the view shows it) lands
    /// on its second; says what it did.
    pub(crate) fn align_model(&mut self, i: usize, first: (Vec3, Vec3), second: (Vec3, Vec3)) -> Result<String, String> {
        // the scene's frame: the points are in the view's, which may be turned up
        let inverse = self.model_matrix().inverse();
        let scene = |p: Vec3| inverse.transform_point3(p).as_dvec3();
        let (Some(entry), Some(model)) = (self.models.get(i), self.model.as_ref()) else { return Err(format!("no model {i}")) };
        // where the model's zero point lies in the scene: the turn is about it
        let first_origin: usize = self.models[..i].iter().map(|e| e.model.origins.len().max(1)).sum();
        let pivot = model.origins.get(first_origin).map_or(glam::DVec3::ZERO, |o| o.shift);
        let (moved, turned) = origin::aligned_by_pairs(entry.placed.moved, entry.placed.turned, pivot, [scene(first.0), scene(second.0)], [scene(first.1), scene(second.1)])
            .ok_or("The two points of a pair lie on top of each other in plan: pick points further apart")?;
        self.note_placing();
        let Some(entry) = self.models.get_mut(i) else { return Err(format!("no model {i}")) };
        entry.placed.base.clear();
        entry.placed.moved = moved;
        entry.placed.turned = turned;
        let name = entry.model.file_name();
        self.replace_models();
        Ok(format!("{name} aligned: moved {:.3}, {:.3}, {:.3} m, turned {turned:.3}°", moved.x, moved.y, moved.z))
    }

    pub fn reindex_model_layers(&mut self) {
        let mut first = 0;
        for e in &mut self.models {
            e.layers = first..first + e.model.layers.len();
            first = e.layers.end;
        }
    }

    /// Whether the file of model `i` was written since it was read and can be read again: not
    /// the project that is worked in, whose own changes would be lost.
    pub fn newer_file(&self, i: usize) -> bool {
        self.models.get(i).is_some_and(|entry| entry.newer && self.modeller.shown != Some(entry.model.id)) && (self.models.len() > 1 || !self.unsaved())
    }

    /// Puts `model`, a new revision of model `i`'s file, in its place: shown or not, moved and
    /// turned as the one it replaces.
    pub fn replace_model(&mut self, i: usize, model: Arc<Model>) {
        let Some(old) = self.models.get(i) else { return self.add_model(model) };
        let (mut placed, visible, was) = (old.placed.clone(), old.visible, old.model.file_name());
        let changes = crate::scene::revision::compare(&old.model, &model);
        placed.map = origin::Map::None;
        let mut entry = ModelEntry::new(model, 0);
        entry.discipline = old.discipline.clone();
        entry.party = old.party.clone();
        // what the project says of its objects goes with them into the new revision
        entry.metadata.records = old.metadata.records.clone();
        entry.placed = placed;
        entry.visible = visible;
        let now = entry.model.file_name();
        if self.models.len() == 1 {
            // what the project adds to the new revision (a level of its own) counts as a change
            let model = entry.model.clone();
            self.keep_opened(&model, model.clone(), Document::from_model(&model));
        }
        self.models[i] = entry;
        // the layers of the models after it shift by what the new revision has more or less
        self.reindex_model_layers();
        self.combine_models();
        self.picked_model = Some(i);
        self.status = Status::Loaded(format!(
            "{was} replaced by {now}: {} new, {} gone, {} changed, {} the same, {} unmatched",
            changes.added.len(), changes.removed.len(), changes.changed.len(), changes.same, changes.unmatched
        ));
    }
}

impl App {
    /// What a check on shapes says beside its outcome when elements of the open models have fewer
    /// triangles than in their files; nothing when all are whole.
    pub fn shapes_reduced(&self, l: Language) -> Option<String> {
        let count = self.elements_reduced();
        (count > 0).then(|| {
            l.text(
                "{count} elementen hebben hier minder detail dan in het bestand: een clash kan ontbreken, of alleen in de getoonde vorm zitten.",
                "{count} elements have less detail here than in the file: a clash can be missing, or be one of the shape shown only.",
            )
            .replace("{count}", &format_count(count))
        })
    }

    /// The same in a few words, for a report.
    pub fn shapes_reduced_short(&self, l: Language) -> Option<String> {
        reduced_words(self.elements_reduced(), l)
    }

    /// How many elements of the open models have fewer triangles than in their files.
    pub fn elements_reduced(&self) -> usize {
        self.models.iter().filter_map(|entry| entry.model.project.coverage).map(|c| c.simplified).sum()
    }
}

/// What is said of a model that shows its heaviest elements with fewer triangles than its file
/// has; nothing of one that is whole.
pub fn coverage_text(model: &Model, l: Language) -> Option<String> {
    model.project.coverage.and_then(|c| reduced_words(c.simplified, l))
}

/// The same in words for a `count` of elements, nothing for none.
fn reduced_words(count: usize, l: Language) -> Option<String> {
    (count > 0).then(|| l.text("{count} elementen met minder detail dan in het bestand", "{count} elements with less detail than in the file").replace("{count}", &format_count(count)))
}

/// What a file that holds nothing to draw does hold, as its reader says it.
fn contents_text(model: &Model, l: Language) -> Option<String> {
    let (_, said) = model.project.info.iter().find(|(key, _)| key == loaders::IFCX_CONTENTS)?;
    let dutch = (l == Language::Dutch).then(|| loaders::ifcx_note_in_dutch(said)).flatten();
    Some(dutch.unwrap_or_else(|| said.clone()))
}
