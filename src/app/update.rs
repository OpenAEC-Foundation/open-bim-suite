use crate::app::ext::*;
use super::*;

#[easy_ext::ext(UpdateExt)]
pub impl App {
    fn run_update(&mut self, message: Message) -> Task<Message> {
        // (a step of the frame log's own turning is a move of the sheet too)
        if !matches!(message, Message::NavigateSheet { .. }) && !(matches!(message, Message::Tick) && crate::frame_log::spin()) { self.sheet_kept.forget(); }
        if !self.annotates && !message.allowed_in_viewer() && !(self.marks_drawings && message.marks_a_drawing()) { return Task::none(); }
        if let Message::ModelVisible(i, on) = &message {
            if self.models.get(*i).is_none_or(|entry| entry.visible == *on) { return Task::none(); }
        }
        // a size typed is used before anything else is done, as a step of its own
        if self.modeller.typing_waits && self.leaves_element_field(&message) {
            let used = self.run_update(Message::ElementFieldDone);
            return Task::batch([used, self.run_update(message)]);
        }
        self.show_waiting_before(&message);
        let mut steps = crate::frame_log::steps("a message");
        let before = changes_visibility(&message).then(|| self.view_state());
        let shown = before.is_some() || matches!(message, Message::Undo | Message::Redo);
        let switches = shown.then(|| self.models.iter().map(|m| m.visible).collect::<Vec<_>>());
        // typing in one field of a Library editor or of an element is one step to take back
        self.look_at_typing(&message);
        self.step_typing = self.typing_of(&message);
        self.look_at_setup();
        self.remember_command(&message);
        let (commands, view) = (self.commands_on(), self.active_plan.clone());
        let sketch_field = self.sketch_field(&message);
        steps.done("before");
        let task = self.handle(message);
        steps.done("the message");
        self.keep_one_command(commands, view.as_deref());
        // (a sketch put aside while the project is only looked at keeps its steps)
        if self.modeller.parked_sketch.is_none() {
            self.modeller.sketch_steps.keep(self.modeller.sketch.as_ref(), sketch_field);
        }
        if self.modeller.grid_name_edit.is_some() && (!self.selecting() || !self.grid_surface() || self.picked_grid.is_none() || self.modeller.grid_edit.is_some()) {
            self.modeller.grid_name_edit = None;
        }
        // a text is typed into where it stands only while it is the one picked on the view shown
        if self.note_edit.is_some_and(|k| self.mark_pick != Some(crate::app::marks::MarkPick::Note(k)) || self.shown_view().is_none()) {
            self.note_edit = None;
        }
        self.follow_matching();
        self.keep_reach();
        if let Some(before) = before.filter(|b| *b != self.view_state()) {
            self.history.record(before);
            self.note_step(false);
        }
        let task = if switches.is_some_and(|old| old.len() == self.models.len()
            && old.into_iter().ne(self.models.iter().map(|m| m.visible))) {
            self.refresh_structural_visibility();
            Task::batch([task, self.model_switch_changed()])
        } else { task };
        if shown {
            self.keep_view_layers();
        }
        steps.done("views");
        // the elements that dimensions keep in their place go with what moved, in the same step
        if self.modeller.touched && !shown && !self.moving() {
            self.keep_ties();
            self.keep_dimensions();
        }
        if self.modeller.touched && !shown && !self.moving() {
            self.keep_named_lines();
        }
        self.share_dependent_views();
        // a step that changed the modelled elements can be taken back
        self.keep_model_history();
        steps.done("history");
        self.keep_views_in_3d();
        let faces = self.keep_cut_faces();
        steps.done("cut faces");
        self.follow_selection();
        steps.done("selection");
        self.refresh_numbering();
        steps.done("numbering");
        // the view in its tab is cut, to show its cut faces in their hatch
        if let Some(view) = self.shown_view().filter(|v| !self.cuts.contains_key(*v)).map(str::to_string) {
            self.cut_view(&view);
        }
        // and the views of the sheet shown, cut again after the model changed
        if let Some(sheet) = self.active_doc_sheet.as_ref().map(|s| s.to_string()) {
            self.cut_placed_plans(&sheet);
        }
        steps.done("cut views");
        self.refresh_hover();
        steps.done("hover");
        // the structural hover goes when the camera moves (it no longer lies under the cursor) and
        // while measuring or placing a section plane
        if self.structural.note_camera(self.camera) || self.measure.tool.is_some() || self.plane_picking {
            self.set_structural_hover(None);
        }
        // the IFC tab follows the element selected in the model
        let task = Task::batch([task, faces]);
        let task = if self.ifc.shown { Task::batch([task, self.ifc_follow()]) } else { task };
        match self.build_edges() {
            Some(edges) => Task::batch([task, edges]),
            None => task,
        }
    }

    /// A measure tool is on: builds the edges of the shown layers that have none yet, in the
    /// background, so the cursor does not wait for them.
    fn build_edges(&mut self) -> Option<Task<Message>> {
        if self.measure.tool.is_none() || self.measure.building_edges {
            return None;
        }
        let model = self.model.clone()?;
        let layers = self.measure.edges_to_build((0..model.layers.len()).filter(|&l| self.visible.get(l) == Some(&true)));
        if layers.is_empty() {
            return None;
        }
        self.measure.building_edges = true;
        Some(edges_task(model, layers))
    }

    /// The last of the files opened together did not open: those read before it are in the scene
    /// yet to be built.
    fn last_answered(&mut self) -> Task<Message> {
        self.adding_model = false;
        if std::mem::take(&mut self.scene_stale) {
            self.rebuild_scene();
        }
        self.opening_done()
    }

    /// The files opened together have all answered: what follows once they are in.
    fn opening_done(&mut self) -> Task<Message> {
        let opened = self.settle_together();
        self.remote_loaded();
        if !opened {
            return self.shot_after_delay();
        }
        self.open_window_drawing();
        // the register of the project folder, so the elements say which documents are about them
        let register = self.docs_register();
        // what the Pointcloud product reads of a cloud when it is in
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        let cloud = self.cloud_loaded();
        #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
        let cloud = Task::none();
        Task::batch([self.compute_schedules(), self.shot_after_delay(), register, cloud])
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::OpenDialog => return pick_model_task(false),
            Message::OpenFolderDialog => return pick_folder_task(),
            Message::AddDialog => return pick_model_task(true),
            Message::Picked(None) => {}
            Message::AddPicked(None) => {}
            Message::Picked(Some(source)) => return self.open(source, false),
            Message::AddPicked(Some(source)) => return self.open(source, true),
            Message::AddSeveral(mut sources) => {
                if sources.is_empty() || matches!(self.status, Status::Loading { .. }) {
                    return Task::none();
                }
                let first = sources.remove(0);
                self.add_queue = sources;
                return self.open(first, true);
            }
            Message::Open(path) => return self.open(loaders::Source::File(path), false),
            Message::Dropped(path) => {
                // issues and information requirements go to the Validator, beside the models
                #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
                {
                    use collab::{Event, File};
                    match path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
                        Some("bcf" | "bcfzip") => return self.collab_update(Event::Opened(File::Bcf, Some(path))),
                        Some("ids") => return self.collab_update(Event::Opened(File::Ids, Some(path))),
                        _ => {}
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                if project_file::Project::peek(&path).is_some() {
                    return self.open(loaders::Source::File(path), false);
                }
                // several files dropped at once come one by one: they follow the one loading
                if matches!(self.status, Status::Loading { .. }) {
                    self.add_queue.push(loaders::Source::File(path));
                    return Task::none();
                }
                let add = self.model.is_some();
                return self.open(loaders::Source::File(path), add);
            }
            Message::Loaded(Ok(model)) => {
                // no room for the scene with this file in it: it is left out, as one that does not
                // read, where the copy would end the program
                if self.adding_model && self.replacing.is_none() {
                    if let Some(short) = suite_domain::memory::shortage(self.scene_bytes_with(&model)) {
                        let why = loaders::no_room(&model.file_name(), short);
                        return self.handle(Message::Loaded(Err(why)));
                    }
                }
                let drawings = self.read_drawings(&model);
                let (mut stack, restack) = std::mem::take(&mut self.loading_stack);
                if self.independent_links || !stack.last().is_some_and(loaders::composes) {
                    stack.clear();
                }
                let id = model.id;
                self.opened_together.0 += 1;
                // more files wait to be added: this one joins the models, and the scene is built
                // once, after the last
                if self.adding_model && !restack && self.replacing.is_none() && !self.add_queue.is_empty() && self.model.is_some() {
                    self.add_model_later(model);
                    return Task::batch([drawings, self.open_next(true)]);
                }
                self.scene_stale = false;
                if restack {
                    self.replace_last_model(model);
                } else if let Some(i) = self.replacing.take().filter(|_| self.adding_model) {
                    self.replace_model(i, model);
                } else if self.adding_model {
                    self.add_model(model);
                } else {
                    self.set_model(model);
                }
                self.layer_stack = (stack, Some(id));
                self.adding_model = false;
                // the first of several is in: the others are added after it
                if !self.add_queue.is_empty() {
                    return Task::batch([drawings, self.open_next(true)]);
                }
                return Task::batch([drawings, self.opening_done()]);
            }
            Message::Loaded(Err(e)) => {
                // one of several files does not read: the others still come
                if let Some(next) = self.not_opened(e) {
                    return next;
                }
                return self.last_answered();
            }
            Message::CancelLoad => {
                // an answer that is on its way is not held back: the file is read
                if !matches!(&self.status, Status::Loading { progress, .. } if progress.cancel()) {
                    return Task::none();
                }
                let project = self.project_opening.is_some();
                let waiting = std::mem::take(&mut self.add_queue);
                let _ = self.not_opened(loaders::CANCELLED.into());
                self.opened_together.1.extend(waiting.iter().map(|file| (file.name(), loaders::CANCELLED.to_string())));
                self.placing_added.clear();
                self.hiding_added.clear();
                let (opened, left) = (self.opened_together.0, self.opened_together.1.len());
                let task = self.last_answered();
                // (a project says which of its files are not there, as Save may not lose them)
                if opened == 0 || !project {
                    let l = crate::app::generated_language();
                    self.status = Status::Loaded(if opened == 0 {
                        l.text("Openen geannuleerd", "Opening cancelled").into()
                    } else {
                        l.text("Openen geannuleerd: {count} van de {all} bestanden zijn geopend", "Opening cancelled: {count} of the {all} files are open")
                            .replace("{count}", &opened.to_string()).replace("{all}", &(opened + left).to_string())
                    });
                }
                return task;
            }
            Message::Remote(call) => return self.remote_with_crew(call),
            Message::Crew(message) => return self.crew_update(message),
            Message::ShowWaiting => return self.show_waiting_soon(),
            Message::RemoteShot(shot) => self.remote_shot(shot),
            Message::ClearMeasurements => self.measurements.clear(),
            Message::NewModel(level) => {
                self.save_target = None;
                self.new_model(level);
            }
            Message::Reinforcement(action) => self.rebar_action(action),
            Message::TraceDialog => return self.trace_dialog(),
            Message::TraceRead(data) => {
                self.status = match self.trace_reference(&data) {
                    Ok(summary) => Status::Loaded(summary),
                    Err(message) => Status::Error(message),
                };
            }
            Message::DrawingSetDialog => return self.drawing_set_dialog(),
            Message::DrawingSetRead(bytes) => {
                if let Err(e) = self.import_drawing_set(&bytes) {
                    self.status = Status::Error(e);
                }
            }
            Message::StairDialog(action, l) => return self.stair_dialog(action, l),
            Message::StairReady(project, l) => self.stair_ready(&project, l),
            Message::StairFailed(e) => self.status = Status::Error(e),
            Message::StairSaved(name) => self.status = Status::Loaded(name),
            Message::ModelTool(tool) => self.start_model_tool(tool),
            Message::LinearTool(kind, round) => self.linear_tool(kind, round, true),
            Message::GridTool => self.toggle_grid_tool(),
            Message::RebarTool(tool) => self.toggle_rebar_tool(tool),
            Message::Area(message, l) => self.area_message(message, l),
            Message::CoverDepth(typed) => {
                self.modeller.cover_class = None;
                self.modeller.cover_typed = Some(typed);
            }
            Message::CoverClass(class) => self.modeller.cover_class = Some(class).filter(|c| self.modeller.cover_class.as_ref() != Some(c)),
            Message::CoverByClass => self.take_dutch_covers(),
            Message::CoverSideClear(k) => self.clear_cover_side(k),
            Message::CoverOwn(own) => self.set_own_cover(own),
            Message::Facts(change) => self.change_facts(change),
            Message::ExtraRemove(k) => self.remove_extra(k),
            Message::ExtraAdd(what) => self.add_member_extra(what),
            Message::ExtraForm(k) => self.next_extra_form(k),
            Message::ExtraSort(k, sort) => self.set_extra_sort(k, sort),
            Message::BarSort(sort) => self.set_bar_sort(sort),
            Message::AddStarters => self.add_wall_bars(false),
            Message::AddHeadHairpins => self.add_wall_bars(true),
            Message::SelectTool => self.select_tool(),
            Message::ModelKey(key, l) => self.model_key(key, l),
            Message::LevelEdit(message) => self.level_edit_message(message),
            Message::Browser(message) => self.browser_message(message),
            // a save of a project kept in Git came back: it ends as any save does
            Message::Explorer(crate::app::kinds::modeller::explorer::ExplorerMessage::Options(crate::app::kinds::modeller::options::OptionsMessage::Saved(result))) => return self.design_saved(result),
            Message::Explorer(message) => self.explorer_message(message),
            Message::Top(message) => self.top_message(message),
            Message::Connect(kind, name) => self.connect_selected(kind, name),
            Message::JoinAgain => self.join_again(),
            Message::ConnectFrame => self.connect_frame(),
            Message::Connector(m) => self.connector_message(m),
            Message::Transform(kind) => self.begin_transform(kind),
            Message::EditMode => self.toggle_edit(),
            Message::EditProfile => self.toggle_profile(),
            Message::MeshCancel => {
                if self.modeller.edit.as_ref().is_some_and(|e| e.mesh.is_some()) {
                    self.modeller.edit = None;
                    self.modeller.refusal = None;
                }
            }
            Message::MeshPress { x, y, width, height, add } => self.mesh_press(x,y,width,height,add),
            Message::Edit(event) => self.edit_event(event),
            Message::Gizmo(event) => self.gizmo_event(event),
            Message::EditKey(key) => self.edit_key(key),
            Message::Cursor3dHome => self.cursor3d_home(),
            Message::SketchCancel => self.cancel_sketch(),
            Message::SketchTool(tool) => self.sketch_set_tool(tool),
            Message::SketchEdit => self.edit_sketch_of_selected(),
            Message::TempDim(message) => return self.temp_dim_message(message),
            Message::ElementField(field, typed) => self.type_element_field(field, typed),
            Message::ElementTyping(field, typed) => self.hold_element_field(field, typed),
            Message::ElementFieldDone => self.finish_element_field(),
            Message::ElementFieldDrop => self.drop_element_field(),
            Message::ElementFieldTab(back) => {
                use openaec_ui::keyboard::{navigate, Navigation};
                self.finish_element_field();
                return navigate(if back { Navigation::Previous } else { Navigation::Next });
            }
            Message::ToolDigit(c) => {
                self.tool_digit(c);
            }
            Message::GridSeries(message) => {
                // the plus opens the field with the cursor in it: the spacings are typed at once
                let opens = matches!(message, crate::app::kinds::modeller::grids::SeriesMessage::Toggle) && self.modeller.grid_series.is_none();
                self.series_message(message);
                if opens {
                    return iced::widget::operation::focus(suite_modeller::grids::SERIES_FIELD);
                }
            }
            Message::GridSelectAll => {
                self.select_all_grids();
            }
            Message::GridLock => {
                self.toggle_grid_lock();
            }
            Message::GridLockNew(on) => self.modeller.lock_new_grids = on,
            Message::GridNameTyped(value) => self.type_grid_name(value),
            Message::GridNameApply => return self.apply_grid_name_edit(),
            Message::GridLength(typed) => self.modeller.grid_length = Some(typed),
            Message::GridLengthDone => self.apply_grid_length(),
            Message::GridRise(typed) => self.modeller.grid_rise = Some(typed),
            Message::GridRiseDone => self.apply_grid_rise(),
            Message::GridBubbles(bare) => self.set_grid_bubbles(bare),
            Message::GridCurved(on) => self.modeller.grid_curved = on,
            Message::GridName(typed) => self.modeller.grid_name = Some(typed),
            Message::GridNameDone => self.apply_grid_name(),
            Message::CurtainTool(tool) => self.toggle_curtain_tool(tool),
            Message::RemoveGridLine(upright, index) => self.remove_grid_line(upright, index),
            Message::EqualGrid => self.equal_grid(),
            Message::SelectNetwork => self.select_network(),
            Message::CapOpenEnds => self.cap_open_ends(),
            Message::SleeveRuns => self.sleeve_runs(),
            Message::RunBeside => self.run_beside(),
            Message::SizeRuns => self.size_runs(),
            Message::OffsetRuns => self.offset_runs(),
            Message::StairSketch => self.toggle_stair_sketch(),
            Message::RoofTool(name) => self.start_roof_tool(name),
            Message::SystemTool(group, name) => self.start_system_tool(group, name),
            Message::RampTool => self.toggle_ramp(),
            Message::CeilingTool(name) => self.start_ceiling_tool(name),
            Message::CeilingRoomTool => self.toggle_ceiling_room(),
            Message::SplitTool => self.toggle_split(),
            Message::MatchType => self.toggle_match_type(),
            Message::SplitLine(view, k, at) => {
                if let Some(new) = self.document.split_view_line(&view, k, at) {
                    self.mark_pick = Some(crate::app::marks::MarkPick::Line(new));
                }
            }
            Message::ZoneTool => self.start_zone_tool(),
            Message::BodyTool(tool) => self.start_body_tool(tool),
            Message::PushPull => self.push_pull(),
            Message::PileZone(zone) => self.set_pile_zone(zone),
            Message::NetworkService(service) => self.set_network_service(service),
            Message::InsulateRuns(cover) => self.insulate_runs(cover.as_deref()),
            Message::PileLock(on) => self.lock_pile_to_zone(on),
            Message::AssignToZone => self.assign_selected_to_zone(),
            Message::SurfaceEdit(action) => self.surface_edit(action),
            Message::SketchSlope(typed) => self.sketch_slope_typed(typed),
            Message::TurnTyped(typed) => self.modeller.turn_typed = typed,
            Message::TurnApply => self.turn_by_typed(),
            Message::SnapToggle(snap) => self.modeller.snaps.toggle(snap),
            Message::AngleStep(step) => {
                self.modeller.angles.step = step;
                self.modeller.angle_text = None;
            }
            Message::AngleStepText(text) => {
                if let Some(step) = crate::app::modeller::snaps::parse_step(&text) {
                    self.modeller.angles.step = step;
                }
                self.modeller.angle_text = Some(text);
            }
            Message::AngleFromLast => self.modeller.angles.from_last = !self.modeller.angles.from_last,
            Message::SnapsOffOnce => self.modeller.snaps_off_once = !self.modeller.snaps_off_once,
            Message::SnapsMaster => self.toggle_snaps_master(),
            Message::RepeatCommand => {
                self.repeat_last_command();
            }
            Message::ToolAxis(c) => self.tool_axis(c),
            Message::ToolTab => {
                self.tool_tab();
            }
            Message::SpaceName(typed) => self.type_space_name(typed),
            Message::SpaceNameDone => self.modeller.space_typing = None,
            Message::Place(message) => self.place_message(message),
            Message::TypeSelect(message) => self.type_select_message(message),
            Message::AddOpening(door) => self.add_opening(door),
            Message::PlacePileLegend(sheet, name) => self.place_pile_legend(&sheet, name),
            Message::PlaceGeneralNotes(sheet, name) => self.place_general_notes(&sheet, name),
            Message::PlaceSchedule(sheet, name) => self.place_schedule(&sheet, &name),
            Message::GeneralNote(view, k, text) => self.set_general_note(&view, k, text),
            Message::NewPileSchedule(level, name) => self.new_pile_schedule_view(&level, name),
            Message::DesignatePiles => self.designate_piles(),
            Message::ReleasePiles => self.release_piles(),
            Message::ElementDrawing(l) => self.element_drawing(l),
            Message::LayingSheet(l) => self.laying_sheet(l),
            Message::RemakeDrawing(sheet, l) => self.remake_drawing(&sheet, l),
            Message::Void(message) => self.void_message(message),
            Message::FlipMembers => self.flip_members(),
            Message::Reinforce(on) => self.reinforce(on),
            Message::Cages(on) => self.set_cages(on),
            Message::Basket(on) => self.set_basket(on),
            Message::ReinforceEqual => self.reinforce_equal(),
            Message::ReinforceType => self.reinforce_type(),
            Message::TieToSlab => self.tie_to_slab(),
            Message::JoinAlike => self.join_all_alike(),
            Message::SlabRole(role) => self.set_slab_role(role),
            Message::AttachTop(on) => self.attach_top(on),
            Message::AttachBase(on) => self.attach_base(on),
            Message::RemoveOpening(index) => self.remove_opening(index),
            Message::ResetOpeningFraming(index) => self.reset_opening_framing(index),
            Message::AddBreak => self.add_break(),
            Message::AddRecess(round) => self.add_recess(round),
            Message::SetDivision(division) => self.set_division(division),
            Message::RemoveBreak(index) => self.remove_break(index),
            Message::ElementSheets(l) => self.element_sheets_shown(l),
            Message::FramedSet(l) => self.framed_set_shown(l),
            Message::ElementDrawings(l) => return self.element_drawings_dialog(l),
            Message::ElementDrawingsTo(folder, l) => {
                if let Some(folder) = folder {
                    self.element_drawings_to(&folder, l);
                }
            }
            Message::JoinKind(kind) => self.set_join_kind(kind),
            Message::SwapJoin => self.swap_join(),
            Message::JoinFinish(finish) => self.set_join_finish(finish),
            Message::JoinGap(gap) => self.set_join_line(|line| line.gap = gap),
            Message::JoinSquareEnd(on) => self.set_join_line(|line| line.square_end = on),
            Message::JoinFilled(on) => self.set_join_line(|line| line.open = !on),
            Message::JoinPlanes(name) => self.join_planes(name),
            Message::JoinWallsThrough(name) => self.join_walls(true, name),
            Message::JoinWallsMitre(name) => self.join_walls(false, name),
            Message::JoinThrough(id) => self.join_through(id),
            Message::JoinOnWeb(on) => self.set_join_on_web(on),
            Message::PickJoin(id) => self.select_modelled(id),
            #[cfg(not(target_arch = "wasm32"))]
            Message::SourceArchive { extract } => return source_archive_task(extract),
            #[cfg(not(target_arch = "wasm32"))]
            Message::SourceFinished(result) => {
                if let Some(result) = result {
                    self.status = match result {
                        Ok(path) => Status::Loaded(path.display().to_string()),
                        Err(e) => Status::Error(e),
                    };
                }
            }
            Message::SaveDialog => {
                let Some(model) = &self.model else { return Task::none() };
                if matches!(self.status, Status::Loading { .. } | Status::Saving { .. }) {
                    return Task::none();
                }
                self.save_schema = export::IfcSchema::Ifc4;
                return save_dialog_task(model);
            }
            Message::SaveIfcDialog(schema) => {
                let Some(model) = &self.model else { return Task::none() };
                if matches!(self.status, Status::Loading { .. } | Status::Saving { .. }) {
                    return Task::none();
                }
                self.save_schema = schema;
                return ifc_dialog_task(model, schema);
            }
            Message::SavePicked(None) => self.save_schema = export::IfcSchema::Ifc4,
            Message::BuildFilmDialog => {
                let Some(model) = &self.model else { return Task::none() };
                if matches!(self.status, Status::Loading { .. } | Status::Saving { .. }) {
                    return Task::none();
                }
                return build_film_dialog_task(model);
            }
            Message::BuildFilmPicked(None) | Message::RenderPicked(None) => {}
            Message::RenderDialog => {
                let Some(model) = &self.model else { return Task::none() };
                if matches!(self.status, Status::Loading { .. } | Status::Saving { .. }) {
                    return Task::none();
                }
                return render_dialog_task(model);
            }
            Message::RenderPicked(Some(mut path)) => {
                let Some(model) = self.model.clone() else { return Task::none() };
                if path.extension().is_none() {
                    path.set_extension("png");
                }
                let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.status = Status::Saving { file, since: Instant::now() };
                // from where the view looks now
                let shot = crate::build_film::Shot { eye: self.camera.eye().to_array(), target: self.camera.target.to_array(), fov: self.camera.fov_y.to_degrees() };
                return render_task(model, path, shot);
            }
            Message::BuildFilmPicked(Some(mut path)) => {
                let Some(model) = self.model.clone() else { return Task::none() };
                if path.extension().is_none() {
                    path.set_extension("mp4");
                }
                let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.status = Status::Saving { file, since: Instant::now() };
                return build_film_task(model, path);
            }
            Message::BuildFilmDone(result) => {
                self.status = match result {
                    Ok((path, said)) => {
                        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        Status::Loaded(format!("{file}: {said}"))
                    }
                    Err(e) => Status::Error(e),
                };
            }
            // the dialog asked before replacing a file
            Message::SavePicked(Some(path)) => {
                if self.model.is_some() && !matches!(self.status, Status::Loading { .. } | Status::Saving { .. }) {
                    self.save_target = Some(SaveTarget::Model(path.clone(), self.save_schema));
                }
                return self.start_save(path, true);
            }
            Message::Save => match self.save_target.clone() {
                Some(SaveTarget::Model(path, schema)) => {
                    self.save_schema = schema;
                    return self.start_save(path, true);
                }
                Some(SaveTarget::Project(path)) => return self.update(Message::SaveProjectPicked(Some(path))),
                None if self.models.len() > 1 && self.modeller.project_file.is_none() => return self.update(Message::SaveProjectDialog),
                None => return self.update(Message::SaveDialog),
            },
            Message::SaveProjectDialog => {
                if !self.models.is_empty() || self.model.is_some() {
                    return project_file::save_dialog_task(self);
                }
            }
            Message::SaveProjectPicked(None) => {}
            Message::SaveProjectPicked(Some(path)) => self.save_project(path),
            Message::Saved(result) => {
                self.remote_saved(&result);
                if let Ok((path, _)) = &result {
                    self.saved_to(path);
                }
                // a file saved into the project folder shows in Docs
                let docs = result.as_ref().map_or_else(|_| Task::none(), |(path, _)| self.docs_saved(path));
                self.status = match result {
                    Ok((path, secs)) => {
                        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        Status::Loaded(crate::app::generated_language().text("{file} opgeslagen in {secs} s", "Saved {file} in {secs} s").replace("{file}", &file).replace("{secs}", &crate::app::seconds_text(secs)))
                    }
                    Err(e) => Status::Error(e),
                };
                return docs;
            }
            Message::BlenderRender => {
                #[cfg(target_arch = "wasm32")]
                if crate::host::can_render() {
                    self.status = Status::Loaded("Blender renders the model as it is stored in Docs…".to_string());
                    return Task::perform(crate::host::render(), Message::BlenderRendered);
                }
            }
            Message::BlenderRendered(result) => {
                self.status = match result {
                    Ok(name) => Status::Loaded(format!("Blender rendered {name}: it is next to the model in Docs")),
                    Err(e) => Status::Error(e),
                };
            }
            Message::TakeShot => {
                return crate::app::window_picture().map(Message::Shot);
            }
            Message::Shot(shot) => {
                if let Some(path) = self.window_shot.take() {
                    match crate::write_png(&path, shot.size.width, shot.size.height, &shot.rgba) {
                        Ok(()) => eprintln!("wrote {}", path.display()),
                        Err(e) => eprintln!("error: {e}"),
                    }
                    return iced::exit();
                }
            }
            Message::Mode(m) => self.mode = m,
            Message::ToggleGrid => self.grid = !self.grid,
            Message::ToggleFlipUp => {
                self.flip_up = !self.flip_up;
                self.update_explode();
                // the box, the plane and the measurements are in world space: start again
                self.section = None;
                self.plane = None;
                self.measure.reset();
                if self.section_on {
                    self.section = self.world_bounds().map(|b| SectionBox::around(&b));
                }
                self.fit();
            }
            Message::Theme(t) => self.theme = t,
            Message::Tab(t) => self.tab = t,
            // a plan, a section or an elevation looks one way: the views of the cube leave it so
            Message::Preset(p) if !self.fixed_view() => {
                let (yaw, pitch) = p.orientation();
                self.turn_to(yaw, pitch);
            }
            Message::Preset(_) => {}
            Message::Cube(CubeEvent::Orbit { dx, dy }) => {
                self.anim = None;
                self.orbit_pixels(dx, dy);
            }
            Message::Cube(CubeEvent::OrbitEnd) => self.release(),
            Message::Cube(CubeEvent::Snap(target)) => match target {
                CubeTarget::Face(p) => {
                    let (yaw, pitch) = p.orientation();
                    self.turn_to(yaw, pitch);
                }
                CubeTarget::Edge(d) | CubeTarget::Corner(d) => {
                    let (yaw, pitch) = view_from(d);
                    self.turn_to(yaw, pitch);
                }
                CubeTarget::Home => {
                    let (yaw, pitch) = ViewPreset::Iso.orientation();
                    self.turn_to(yaw, pitch);
                }
                CubeTarget::Lens => self.camera.ortho = !self.camera.ortho,
            },
            Message::Ortho(o) => self.camera.ortho = o,
            Message::Fit => self.fit(),
            Message::NavigateSheet { zoom, pan } => { self.sheet_zoom = zoom; self.sheet_pan = pan; self.sheet_kept.moved(); }
            Message::WalkKey { key, down, fast } => self.walk_key(key, down, fast),
            Message::WalkStop => self.walk_stop(),
            Message::Modifiers(m) => {
                self.modifiers = m;
                // Shift pressed or let go on the way: run, or walk on
                if self.walking.any() {
                    self.walking.fast = m.shift();
                }
            }
            Message::ToggleLayersPanel => self.show_layers = !self.show_layers,
            Message::TogglePropertiesPanel => self.show_properties = !self.show_properties,
            Message::Layer(i, v) => self.switch_layers(&[i], v),
            Message::ProjectView(path) => {
                if !self.projected.remove(&*path) {
                    self.projected.insert(path.to_string());
                }
            }
            Message::Origin(m) => return self.update_origin(m),
            Message::Gis(m) => return self.update_gis(m),
            Message::Frames(m) => self.update_frames(m),
            Message::ViewOrder(order) => self.view_order = order,
            Message::ToggleFolder(path) => {
                if !self.folded.remove(&path) {
                    self.folded.insert(path);
                }
            }
            Message::PickModel(i) => {
                if self.picked_model == Some(i) {
                    if !self.closed_models.remove(&i) {
                        self.closed_models.insert(i);
                    }
                } else if i < self.models.len() {
                    self.picked_model = Some(i);
                }
                self.side_tab = SideTab::Properties;
                return self.load_map();
            }
            Message::LookAtFiles => self.models.iter_mut().for_each(ModelEntry::look_at_file),
            Message::RereadModel(i) => {
                if matches!(self.status, Status::Loading { .. }) {
                    return Task::none();
                }
                let Some(path) = self.models.get(i).map(|entry| entry.model.path.clone()) else { return Task::none() };
                self.replacing = Some(i);
                return self.open(loaders::Source::File(path), true);
            }
            Message::ModelVisible(i, shown) => {
                if let Some(entry) = self.models.get_mut(i) {
                    entry.visible = shown;
                    for (layer, &on) in entry.layers.clone().zip(&entry.layer_visibility) {
                        if let Some(value) = self.visible.get_mut(layer) { *value = shown && on; }
                    }
                    if !self.sel.items().is_empty() || self.picked_grid.is_some() {
                        self.sel.clear();
                        self.selection_changed();
                    }
                    if !self.structural.selected.is_empty() {
                        self.set_structural_selection(Vec::new());
                    }
                    // a model that comes in sight may reach further than what was framed
                    self.keep_reach();
                }
            }
            Message::AllLayers(v) => {
                let layers = self.layers_found();
                self.switch_layers(&layers, v);
                // unfiltered in the viewport, it shows or hides the structural objects too (a
                // model of only those has no layers: its entry follows)
                if self.layers_query.trim().is_empty() && !matches!(self.layers_of(), Some(layers::LayersOf::Placed(_))) {
                    self.structural.all_hidden = !v;
                    for entry in self.models.iter_mut().filter(|e| e.layers.is_empty()) {
                        entry.visible = v;
                    }
                    self.refresh_structural_visibility();
                }
            }
            Message::ToggleLayerGroup(group) => {
                if !self.open_layer_groups.remove(&group) {
                    self.open_layer_groups.insert(group);
                }
            }
            Message::LayerGroup(group, v) => {
                if let Some(m) = &self.model {
                    let layers: Vec<usize> = (0..m.layers.len()).filter(|&i| layer_group(&m.layers[i].name).0 == Some(group.as_str())).collect();
                    self.switch_layers(&layers, v);
                }
            }
            Message::ClassShown(class, v) => self.switch_layers(&self.class_layers(&class), v),
            Message::LayerFilter(f) => self.layer_filter = f,
            Message::SideTab(tab) => {
                self.side_tab = tab;
                if tab == SideTab::Frames {
                    self.count_frames();
                }
            }
            Message::LayersQuery(q) => self.layers_query = q,
            Message::ViewField(field, typed) => self.type_view_field(field, typed),
            Message::SchemeColour(path, value, typed) => self.type_scheme_colour(&path, &value, typed),
            Message::PileLegendField(path, field, value) => {
                if self.document.set_pile_legend_field(&path, &field, value) { self.tag_plans(); }
            }
            Message::ViewFieldDone => {
                self.view_typing = None;
                self.end_typing();
            }
            Message::ViewDiscipline(value) => {
                if let Some(path) = self.properties_view() {
                    if self.document.set_view_discipline(&path, value) {
                        self.refresh_discipline(&path);
                    }
                }
            }
            Message::ViewTemplateFollow(key) => {
                if let Some(path) = self.properties_view().filter(|path| self.document.plan(path).is_some() || self.document.section(path).is_some()) {
                    if self.set_view_template(&path, key.as_deref()) {
                        // the drawing set of the template annotates a plan, once
                        let set = key.and_then(|key| self.library.template_pile(&key).iter().find_map(|t| t.drawing_set.clone()));
                        if let Some(set) = set {
                            self.follow_drawing_set(&path, Some(&set), crate::document::AnnotateMode::Once);
                        }
                    }
                }
            }
            Message::ViewKind(key) => self.set_view_kind(&key),
            Message::ViewDrawingSet(set) => {
                if let Some(path) = self.properties_view() {
                    let mode = self.document.view_annotation(&path).mode;
                    self.follow_drawing_set(&path, set.as_deref(), mode);
                }
            }
            Message::ViewAnnotateMode(mode) => {
                if let Some(path) = self.properties_view() {
                    let set = self.document.view_annotation(&path).set;
                    self.follow_drawing_set(&path, set.as_deref(), mode);
                }
            }
            Message::ViewAnnotateNow => {
                if let Some(path) = self.properties_view() {
                    self.apply_drawing_set(&path);
                    self.measure_drawing_set(&path);
                    self.tag_plans();
                }
            }
            Message::ViewScale(scale) => self.set_view_scale(scale),
            Message::ViewKindEdit(open) => self.edit_view_kind(open),
            Message::Navigate(n) => {
                // a box that is dragged ends with its own last message; any other gesture of the view
                // means the drag was let go where the view did not hear of it (outside the window,
                // or as another tab took the view's place), and its box does not stay on the screen
                if !matches!(n, Navigate::Box { .. }) {
                    self.box_select = None;
                }
                if matches!(n, Navigate::Orbit { .. } | Navigate::Pan { .. } | Navigate::Look { .. } | Navigate::Zoom { .. })
                    && self.active_doc_tab() == 0
                {
                    self.moving_camera = Some(Instant::now());
                } else if matches!(n, Navigate::Release | Navigate::Pick { .. }) {
                    self.moving_camera = None;
                }
                if !matches!(n, Navigate::Hover { .. } | Navigate::HoverOff | Navigate::Resized { .. } | Navigate::Context { .. }) {
                    self.context_menu = None;
                }
                match n {
                // the point to orbit about or the depth to pan at, looked up once (`navigation`)
                Navigate::Grab { x, y, width, height, orbit } => self.grab(x, y, width, height, orbit),
                Navigate::Release => self.release(),
                Navigate::Hold { x, y } => self.hold(x, y),
                Navigate::Pivot { x, y, width, height } if self.clicks_go_to_a_tool() => self.pick(x, y, width, height, false),
                Navigate::Pivot { x, y, width, height } => self.mark_pivot(x, y, width, height),
                // a drawing view is not turned either
                Navigate::Look { dx, dy } if self.drawing_view_shown() => {
                    self.measure.hover = None;
                    self.pan_drag(dx, dy, self.viewport_size.1)
                }
                Navigate::Look { dx, dy } => {
                    self.measure.hover = None;
                    self.look_drag(dx, dy)
                }
                // a drawing view is not turned: dragging moves it (a 3D view turns)
                Navigate::Orbit { dx, dy } if self.drawing_view_shown() => {
                    self.measure.hover = None;
                    self.pan_drag(dx, dy, self.viewport_size.1)
                }
                Navigate::Orbit { dx, dy } => {
                    self.measure.hover = None;
                    self.orbit_drag(dx, dy)
                }
                Navigate::Pan { dx, dy, height } => {
                    self.measure.hover = None;
                    self.pan_drag(dx, dy, height)
                }
                Navigate::Zoom { steps, x, y, width, height } => {
                    // the viewport looks again on the next frame
                    self.measure.hover = None;
                    self.wheel_zoom(steps, x, y, width, height);
                }
                Navigate::Resized { x, y, width, height } => {
                    self.viewport_origin = (x, y);
                    self.viewport_size = (width, height);
                }
                Navigate::Pick { x, y, width, height, add } if self.grid_end_pick(x,y,width,height,add) => {}
                Navigate::Pick { x, y, width, height, add } => {
                    self.modeller.grid_name_edit = None;
                    if !add {
                        if let Some((index, end)) = self.grid_name_hit(x, y, width, height) {
                            return self.start_grid_name(index, end);
                        }
                    }
                    self.pick(x, y, width, height, add);
                }
                Navigate::Context { .. } if self.sketch_right_click() => {}
                Navigate::Context { .. } if self.measure.tool == Some(Tool::Dimension) => {
                    self.measure.toggle(Tool::Dimension);
                    self.hover_request = None;
                }
                Navigate::Context { .. } if self.right_click_ends_command() => {}
                Navigate::Context { x, y, width, height } => self.context_click(x, y, width, height),
                Navigate::Cursor3d { x, y, width, height } => self.place_cursor3d(x, y, width, height),
                // in a sketch a box selects its lines
                Navigate::Box { x0, y0, x1, y1, width, height, done, add } if self.sketch_box(Vec2::new(x0, y0), Vec2::new(x1, y1), width, height, done, add) => {}
                // with the Grid line tool on, a drag moves the line of a curtain wall it began on
                Navigate::Box { x0, y0, x1, y1, width, height, done, add } if self.editing_mesh() => {
                    let rect = (Vec2::new(x0, y0), Vec2::new(x1, y1));
                    self.box_select = (!done).then_some(rect);
                    if done { self.mesh_select_box(rect, width, height, add); }
                }
                Navigate::Box { x0, y0, x1, y1, width, height, done, .. } if self.curtain_drag((x0, y0), (x1, y1), width, height, done) => {}
                // a drag that starts on a picked grid line moves the picked grid lines
                Navigate::Box { x0, y0, x1, y1, width, height, done, .. } if self.drag_grids((x0, y0), (x1, y1), width, height, done) => {}
                // with the cloud's Drag a box tool on, a drag picks the points in it
                #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
                Navigate::Box { x0, y0, x1, y1, width, height, done, add } if self.cloud_picking() => self.pick_points_box(Vec2::new(x0, y0), Vec2::new(x1, y1), (width, height), done, add),
                Navigate::Box { x0, y0, x1, y1, width, height, done, add } => {
                    let mut rect = (Vec2::new(x0, y0), Vec2::new(x1, y1));
                    if self.modeller.in_modeller && !self.fixed_view() && x0 < x1 {
                        rect = (rect.1, rect.0);
                    }
                    self.box_select = (!done).then_some(rect);
                    if done && !self.grid_end_box(rect,width,height,add) {
                        let was = self.selected_modelled();
                        self.select_box(rect, width, height, add);
                        if self.modeller.in_modeller {
                            crate::app::modeller::GroupsExt::pick_whole_group(self, &was, false);
                        }
                    }
                }
                Navigate::Hover { x, y, width, height } if self.rebar_hover(x, y, width, height) || self.rebar_area_hover(x, y, width, height) => {}
                Navigate::Hover { x, y, width, height } if self.grid_move_hover(x,y,width,height) => {}
                Navigate::Hover { x, y, width, height } if self.grab_hover(x, y, width, height) => {}
                Navigate::Hover { x, y, width, height } if self.sketch_hover(x, y, width, height) => {}
                Navigate::Hover { x, y, width, height } if self.edit_hover(x, y, width, height) => {}
                Navigate::Hover { x, y, width, height } if self.model_hover(x, y, width, height) || self.grid_hover(x, y, width, height) => {}
                Navigate::Hover { x, y, width, height } => {
                    self.hover_request = Some((x, y, width, height));
                    self.update_hover();
                    if self.measure.tool.is_none() && !self.plane_picking {
                        return self.hover_structural(x, y, width, height);
                    }
                }
                Navigate::HoverOff => {
                    self.modeller.cursor = None;
                    self.modeller.rebar_at = None;
                    self.modeller.aim = None;
                    if let Some(sketch) = &mut self.modeller.sketch { sketch.cursor = None; }
                    self.hover_request = None;
                    self.measure.hover = None;
                    self.structural_hover_off();
                }
                Navigate::Pinch { dx, dy, steps, x, y, width, height } => {
                    self.anim = None;
                    self.measure.hover = None;
                    self.camera.pan(dx, dy, height);
                    self.zoom_towards(steps, x, y, width, height);
                }
                }
            }
            Message::ContextMenu(item) => {
                let at = self.context_menu.take();
                let message = match item {
                    MenuItem::PivotHere => {
                        if let Some(at) = at {
                            self.place_pivot(at.x, at.y);
                        }
                        return Task::none();
                    }
                    MenuItem::ClearPivot => {
                        self.clear_pivot();
                        return Task::none();
                    }
                    MenuItem::Hide => Message::HideSelection,
                    MenuItem::Isolate => Message::IsolateSelection,
                    MenuItem::ShowAll => Message::ShowAllElements,
                    MenuItem::RevealHidden => Message::ToggleRevealHidden,
                    MenuItem::Unhide => Message::UnhideSelection,
                    MenuItem::SelectInstances => {
                        self.select_instances();
                        return Task::none();
                    }
                    MenuItem::SelectInstancesInView => {
                        self.select_instances_where(true);
                        return Task::none();
                    }
                    MenuItem::CreateSimilar => {
                        self.create_similar(crate::app::generated_language());
                        return Task::none();
                    }
                    MenuItem::SelectLayer => Message::SelectLayerOfSelection,
                    MenuItem::Undo => Message::Undo,
                    MenuItem::Delete => Message::DeletePicked,
                    MenuItem::ClearSelection => {
                        self.sel.clear();
                        self.selection_changed();
                        self.set_structural_selection(Vec::new());
                        return Task::none();
                    }
                };
                return self.update(message);
            }
            Message::CloseContextMenu => self.context_menu = None,
            Message::ApplyView(i) => self.apply_view(i),
            Message::ToggleGrids => {
                self.show_grids = !self.show_grids;
                if !self.show_grids {
                    self.modeller.grid_edit = None;
                    self.modeller.grid_drag = None;
                    self.picked_grid = None;
                }
            }
            Message::ToggleViewGroup(group) => {
                if !self.collapsed_view_groups.remove(group) { self.collapsed_view_groups.insert(group); }
            }
            Message::ToggleExplorer(i) => {
                if let Some(open) = self.explorer_open.get_mut(i) {
                    *open = !*open;
                }
            }
            Message::ExplorerTab(tab) => self.explorer_tab = tab,
            Message::ElementTree(message) => self.element_tree_update(message),
            Message::Library(message) => return self.library_update(message),
            Message::Docs(message) => return self.docs_update(message),
            Message::Fm(event) => return self.fm_update(event),
            Message::Libraries(message) => return self.libraries_update(message),
            Message::Standard(message) => return self.standard_update(message),
            Message::BuildUp(message) => return self.buildup_update(message),
            Message::Material(message) => return self.material_update(message),
            Message::Price(message) => return self.price_update(message),
            Message::Code(message) => return self.code_update(message),
            Message::Object(message) => self.object_update(message),
            Message::Connection(message) => self.connection_update(message),
            Message::Service(message) => self.service_update(message),
            Message::JoinType(id) => self.set_join_type(&id),
            Message::Online(message) => return self.online_update(message),
            Message::DrawingSet(message) => self.drawing_set_update(message),
            Message::ViewTemplate(message) => self.view_template_update(message),
            Message::House(message) => return self.house_update(message),
            Message::Profile(message) => return self.profile_update(message),
            Message::SystemType(message) => return self.system_update(message),
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            Message::Collab(event) => return self.collab_update(event),
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            Message::Pointcloud(event) => return self.pointcloud_update(event),
            Message::NewLevel(word) => {
                // the form is in the Levels tab
                self.explorer_tab = ExplorerTab::Levels;
                self.new_level(word);
            }
            Message::LevelName(name) => {
                if let Some(form) = &mut self.level_form {
                    form.name = name;
                }
            }
            Message::LevelElevation(elevation) => {
                if let Some(form) = &mut self.level_form {
                    form.elevation = elevation;
                }
            }
            Message::ReferenceHeight(text) => self.set_reference_text(text),
            Message::LevelBasis(basis) => self.document.set_level_basis(basis),
            Message::AddLevel => self.add_level(),
            Message::CancelLevel => self.level_form = None,
            Message::RemoveLevel(path) => {
                if self.document.remove_level(&path) {
                    // what reached it with its top keeps its height
                    self.free_tops_of(&path);
                    // a step of its own, also where nothing modelled stood on it
                    self.modeller.touched = true;
                    if self.picked_level.as_deref() == Some(&*path) {
                        self.let_go_level();
                        self.modeller.level_edit = None;
                    }
                }
            }
            Message::NewPlan(level) => {
                self.new_plan(&level);
                self.tag_plans();
            }
            Message::NewPlanOf(level, kind, word) => {
                self.new_plan_of(&level, kind, word);
                self.tag_plans();
            }
            Message::PickLevelFor(kind) => {
                // the levels to pick from are listed in the Views tab
                if let Some(kind) = kind {
                    self.collapsed_view_groups.remove(kind.key());
                    self.explorer_tab = ExplorerTab::Views;
                }
                self.views_picker = kind;
            }
            Message::OpenPlan(plan) => {
                if self.document.view_presentation(&plan)["schedule"].is_object() {
                    self.register_sheet_schedules();
                    if let Some(index) = self.schedules.iter().position(|s| Some(s.name.as_str())==self.document.view_name(&plan)) {
                        return self.open_schedule(index);
                    }
                }
                self.open_plan(&plan);
            }
            Message::RemovePlan(plan) => {
                self.close_plan(&plan);
                self.document.remove_plan(&plan);
                self.list_own_schedules();
                self.cuts.remove(&*plan);
                self.cut_epoch += 1;
            }
            Message::NewView3d(word) => self.new_view_3d(word),
            Message::RemoveView3d(view) => {
                self.close_plan(&view);
                self.document.remove_view_3d(&view);
            }
            Message::NewSheet(name) => self.new_sheet(name),
            Message::ArrangeSheet(sheet) => self.arrange_sheet(&sheet),
            Message::FillSheets(names) => self.fill_sheets(names),
            Message::OpenDocSheet(sheet) => {
                self.title_typing = None;
                self.open_doc_sheet(&sheet);
            }
            Message::ShowBooklet => self.show_booklet(),
            Message::ExportBooklet => return self.export_booklet(None),
            #[cfg(not(target_arch = "wasm32"))]
            Message::ExportBookletTo(path, overwrite) => return self.export_booklet(Some((path, overwrite))),
            #[cfg(not(target_arch = "wasm32"))]
            Message::ExportStairTo(path, overwrite) => {
                let Some(project) = self.stair_project() else { return Task::none() };
                return Task::perform(async move {
                    crate::export::write_file(&path, overwrite, |out| {
                        serde_json::to_writer_pretty(out, &project).map_err(std::io::Error::other)
                    }).map(|_| path.file_name().unwrap_or_default().to_string_lossy().into_owned())
                }, |result| match result {
                    Ok(name) => Message::StairSaved(name),
                    Err(error) => Message::StairFailed(error.to_string()),
                });
            }
            Message::SheetExport(event) => return self.sheet_export_handle(event),
            Message::SheetsExported(None) => {}
            Message::SheetsExported(Some(result)) => {
                self.status = match result {
                    Ok((folder, count, secs)) => Status::Loaded(crate::app::generated_language().text("{count} bladen geëxporteerd naar {folder} in {secs} s", "Exported {count} sheets to {folder} in {secs} s").replace("{count}", &count.to_string()).replace("{folder}", &folder.display().to_string()).replace("{secs}", &crate::app::seconds_text(secs))),
                    Err(e) => Status::Error(e),
                };
            }
            Message::ExportStep => return self.export_step(),
            Message::RemoveSheet(sheet) => {
                self.close_doc_sheet(&sheet);
                self.document.remove_sheet(&sheet);
            }
            Message::PlaceOnSheet(sheet, plan) => self.place_on_sheet(&sheet, &plan),
            Message::MoveOnSheet(sheet, i, at) | Message::DragOnSheet(sheet, i, at) => {
                // near where it lines up with another view of the sheet it takes that place
                let at = self.line_up_on_sheet(&sheet, i, at);
                self.document.put_placed(&sheet, i, at);
            }
            Message::DimensionTool(on) if self.modeller.in_modeller && self.can_walk() => {
                if on {
                    if self.modeller.edit.is_some() || self.modeller.grid_edit.is_some() || self.modeller.sketch.is_some() { return Task::none(); }
                    self.select_tool();
                    self.measure.toggle(Tool::Dimension);
                    self.moving_model = None;
                    self.plane_picking = false;
                    if self.explode_on {
                        self.explode_on = false;
                        self.update_explode();
                    }
                } else if self.measure.tool == Some(Tool::Dimension) {
                    self.measure.toggle(Tool::Dimension);
                }
                self.hover_request = None;
            }
            Message::DimensionTool(on) => {
                if self.measure.tool == Some(Tool::Dimension) {
                    self.measure.toggle(Tool::Dimension);
                }
                self.dimension_tool = on;
                self.modeller.dimension_chain = None;
                if on {
                    self.section_tool = false;
                    self.note_tool = false;
                    self.draw_tool = None;
                    // the view in its tab is cut, to snap to its lines
                    if let Some(view) = self.shown_view().map(str::to_string) {
                        self.cut_view(&view);
                    }
                }
                self.pick_on_sheet(None);
                self.mark_pick = None;
            }
            Message::LevelTool(on) => {
                let _ = self.update(Message::NoteTool(on));
                self.level_tool = on;
            }
            Message::AddLevelMark(view, at) => {
                self.document.add_level_mark_as(&view, at, self.spot_basis);
            }
            Message::SpotBasis(basis) => self.spot_basis = basis,
            Message::LevelMarkBasis(view, k, basis) => {
                self.document.set_level_mark_basis(&view, k, basis);
            }
            Message::PickLevel(path) => self.pick_level(path),
            Message::LevelCopyText(typed) => {
                if self.level_copy.is_some() {
                    self.level_copy = Some(typed);
                }
            }
            Message::LevelCopyApply => self.apply_level_copy(),
            Message::LevelCopyAt(_, at) => {
                if self.level_copy.is_some() {
                    self.copy_level_to(at[1]);
                }
            }
            Message::LevelCopyCancel => self.level_copy = None,
            Message::LevelEnd(view, level, right, u) => self.set_level_end(&view, &level, right, u),
            Message::GridRun(view, end, by) => self.move_grid_runs(&view, end, by),
            Message::GridRunHeads(heads) => self.set_grid_run_heads(heads),
            Message::LevelAreaReset(level) => {
                self.modeller.touched |= self.document.set_level_area(&level, None);
            }
            Message::NoteTool(on) => {
                self.level_tool = false;
                self.coordinate_tool = false;
                self.note_tool = on;
                if on {
                    self.section_tool = false;
                    self.dimension_tool = false;
                    self.draw_tool = None;
                    if self.mark_pick.is_some() || self.sheet_pick.is_some() {
                        self.note_text.clear();
                    }
                }
                self.pick_on_sheet(None);
                self.mark_pick = None;
            }
            Message::LabelTool(mode) => {
                // the same mode again switches it off
                self.label_tool = mode.filter(|m| self.label_tool != Some(*m));
                if self.label_tool.is_some() {
                    self.note_tool = false;
                    self.dimension_tool = false;
                    self.section_tool = false;
                    self.draw_tool = None;
                    self.mark_pick = None;
                }
            }
            Message::LabelType(name) => self.label_type = name,
            Message::LabelAt(view, at) => {
                if let Some(all) = self.label_tool {
                    self.label_at(&view, at, all);
                }
            }
            Message::EditLabelType(name, change) => self.change_label_type(&name, change),
            Message::ChangeLabel(view, index, change) => self.alter_label(&view, index, change),
            Message::NoteText(wording) => self.note_text_changed(wording),
            Message::EditNote(k) => return self.edit_note(k),
            Message::NoteEditDone => self.note_edit = None,
            Message::DrawTool(kind) => {
                // the same tool again switches it off
                self.draw_tool = kind.filter(|k| self.draw_tool != Some(*k));
                self.modeller.mark_typed = None;
                if self.draw_tool.is_some() {
                    self.dimension_tool = false;
                    self.section_tool = false;
                    self.note_tool = false;
                    self.mark_pick = None;
                }
            }
            Message::AddLines(view, lines) => {
                self.document.add_view_lines(&view, &lines);
            }
            Message::AddShape(view, kind, lines) => {
                match kind.shape() {
                    Some(shape) => self.document.add_view_shape(&view, shape, &lines),
                    None => self.document.add_view_lines(&view, &lines),
                };
            }
            Message::AddSign(view, sign, points) => self.add_sign_at(&view, sign, &points),
            Message::AddLeader => self.add_leader(),
            Message::MakeDetail => self.make_detail(),
            Message::NewEmptyView(name, laps) => self.new_empty_view(name, laps),
            Message::ViewLook(view, field, typed) => self.set_view_look(&view, field, typed),
            Message::ViewLookClass(class) => self.modeller.look_class = Some(class).filter(|c| !c.is_empty()),
            Message::DimensionSize(size, typed) => self.type_dimension_size(size, typed),
            Message::FigureShift(view, k, figure, typed) => self.type_figure_shift(&view, k, figure, typed),
            Message::PlacedTyped(sheet, k, up, typed) => self.type_placed(&sheet, k, up, typed),
            Message::AddNote(view, at, wording) => {
                self.document.add_note(&view, at, &wording);
            }
            Message::ShiftMark(view, pick, delta) => self.shift_marks(&view, pick, delta),
            Message::TurnNote(view, k, angle) => {
                if let Some(label) = self.document.label_of_text(&view, k) {
                    self.alter_label(&view, label, crate::app::LabelChange::Turn(Some(angle)));
                } else if let Some(now) = self.document.view_notes(&view).and_then(|n| n.get(k)).map(|n| n.angle) {
                    self.document.turn_note(&view, k, angle - now, &|at| at);
                }
            }
            Message::MoveNote(view, k, at) => {
                if self.document.move_view_tag(&view, k, at) {
                    self.tag_plans();
                } else {
                    self.document.move_note(&view, k, at);
                }
            }
            Message::PickMark(pick) => self.pick_mark(pick),
            Message::PickUnder { x, y, width, height } => {
                self.pick_mark(None);
                return self.update(Message::from(crate::viewport::Navigate::Pick { x, y, width, height, add: false }));
            }
            Message::DragMark(view, pick, grip, by) => self.drag_mark(&view, pick, grip, by),
            Message::DragDone => self.end_typing(),
            Message::TypeMark(field, typed) => self.type_mark(field, typed),
            Message::RemoveMark => self.remove_mark(),
            Message::ExplodeDrawn => {
                self.explode_drawn();
            }
            Message::OffsetTool => self.toggle_offset(),
            Message::PairEdit(kind) => self.toggle_pair_edit(kind),
            Message::PairSize(typed) => {
                if let Some(e) = self.modeller.pair_edit.as_mut() {
                    e.size = typed;
                }
            }
            Message::OffsetText(typed) => {
                if let Some(text) = self.modeller.offset.as_mut() {
                    *text = typed;
                }
            }
            Message::ArmDimensionReference(target) => self.reference_target = target,
            Message::InsertDimensionReference(view, index, at) => {
                let (at, anchor) = self.hold_reference(&view, at);
                self.document.insert_dimension_reference(&view, index, at, anchor);
            }
            Message::AddChainTotal(view, index) => { self.document.add_dimension_chain_total(&view, index); }
            Message::RemoveDimensionReference(view, index, reference) => {
                self.document.remove_dimension_reference(&view, index, reference);
            }
            Message::FlipDimension => self.flip_dimension(),
            Message::ShiftDimensionLine(view, index, d) => {
                if let Some(dimension) = self.document.dimension_mut(&view, index) {
                    dimension.shift_baseline(d);
                }
            }
            Message::MoveDimensionReference(view, index, reference, at) => {
                let (at, anchor) = self.hold_reference(&view, at);
                self.document.move_dimension_reference(&view, index, reference, at, anchor);
            }
            Message::HoldDimension(view, index, on) => self.hold_dimension(&view, index, on),
            Message::KeepDimension(view, index, equal) => self.toggle_keep(&view, index, equal),
            Message::DimensionLook(edit) => self.edit_dimension_look(edit),
            Message::DimensionTypeName(name) => self.modeller.dimension_type_name = Some(name),
            Message::DimensionTypeNameApply => self.apply_dimension_type_name(),
            Message::StandardDimensions(view) => {
                self.standard_dimensions(&view);
            }
            Message::AddUnderlay(level) => return self.add_underlay(level),
            Message::InsertImage => return self.insert_image(),
            Message::ImageRead(view, bytes) => self.image_read(&view, bytes),
            Message::PlaceImage(view, k, bounds) => {
                self.document.place_view_image(&view, k, bounds);
            }
            Message::UnderlayRead(level, name, read) => self.underlay_read(&level, &name, read),
            Message::ToggleUnderlay(i) => self.toggle_underlay(i),
            Message::RemoveUnderlay(i) => self.remove_underlay(i),
            Message::UnderlayScale(i) => self.next_underlay_scale(i),
            Message::ToggleViewsIn3d => {
                // off: also the views laid in the 3D view one by one go
                if self.views_in_3d || !self.projected.is_empty() {
                    self.views_in_3d = false;
                    self.projected.clear();
                } else {
                    self.views_in_3d = true;
                }
            }
            Message::ToggleThinLines => self.thin_lines = !self.thin_lines,
            Message::ToggleAmbient => self.ambient = !self.ambient,
            Message::ToggleSun => self.sun.on = !self.sun.on,
            Message::SunDay(day) => self.sun.day = day.clamp(1, 365),
            Message::SunTime(minutes) => self.sun.minutes = minutes.min(24 * 60 - 1),
            Message::MouseButtons(buttons) => self.mouse_buttons = buttons,
            Message::KeyNavigation(nav) => {
                self.key_navigation = nav;
                self.walk_stop();
            }
            Message::CloudColor(color) => self.cloud_color = color,
            Message::Field(change) => self.change_field(change),
            Message::ToggleCloudDepth => self.cloud_depth = !self.cloud_depth,
            Message::AnalysisScale(typed) => {
                if let Some(change) = self.type_analysis_scale(typed) {
                    let kept = self.analysis_scale.take();
                    let task = self.update(Message::Analysis(change));
                    self.analysis_scale = kept;
                    return task;
                }
            }
            Message::AnalysisScaleDone => self.analysis_scale = None,
            Message::Analysis(change) => {
                self.analysis_scale = None;
                let kinds = (self.analysis.hide_nodes, self.analysis.hide_members);
                let doc = self.model.as_ref().and_then(|m| m.structural.first()).map(|p| p.doc.clone());
                let (cases, sets) = doc.as_ref().map_or((0, 0), |d| (d.load_cases.len(), d.results.len()));
                self.analysis.apply(change, cases, sets);
                // which load case and result set that is
                if let Some(doc) = doc {
                    let case = self.analysis.loads.and_then(|k| doc.load_cases.get(k)).map(|c| format!("Loads: {}", c.name));
                    let set = (self.analysis.force.is_some() || self.analysis.deformed || self.analysis.reactions).then(|| doc.results.get(self.analysis.set).map(|r| format!("Results: {}", r.name))).flatten();
                    let said: Vec<String> = [case, set].into_iter().flatten().collect();
                    if !said.is_empty() {
                        self.status = Status::Loaded(said.join(" · "));
                    }
                }
                self.refresh_overlay();
                if kinds != (self.analysis.hide_nodes, self.analysis.hide_members) {
                    self.refresh_structural_visibility();
                }
            }
            Message::ToggleGridHeadsHidden => self.grid_heads_hidden = !self.grid_heads_hidden,
            Message::ToggleGridDims => self.grid_dims = !self.grid_dims,
            Message::ToggleCropView => self.toggle_crop_view(),
            Message::ToggleCropShown => self.crop_shown = !self.crop_shown,
            Message::ToggleLevels3d => self.levels_3d = !self.levels_3d,
            Message::ToggleGizmo(switch) => self.gizmo_parts.toggle(switch),
            Message::ToggleFrontCut => self.front_cut = !self.front_cut,
            Message::ExportMenu(open) => self.export_menu = open,
            Message::ExportDrawing(format) => {
                self.export_menu = false;
                return self.export_drawing(format);
            }
            Message::Exported(None) => {}
            Message::Exported(Some(result)) => {
                self.status = match result {
                    Ok((path, secs)) => {
                        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        Status::Loaded(crate::app::generated_language().text("{file} geëxporteerd in {secs} s", "Exported {file} in {secs} s").replace("{file}", &file).replace("{secs}", &crate::app::seconds_text(secs)))
                    }
                    Err(e) => Status::Error(e),
                };
            }
            // in Docs Backspace goes to the folder above, as in a file manager
            Message::DeletePicked if self.docs.shown => return self.docs_update(DocsMessage::Up),
            Message::DeletePicked if self.modeller.grid_edit.is_some() => {
                if let Some(m) = self.modeller.grid_edit.as_mut().and_then(|e| e.moving.as_mut()) { m.typed.pop(); }
            }
            Message::DeletePicked => {
                if self.tool_backspace() {
                    // a length typed for what a tool draws: its last character goes
                } else if self.grab_backspace() {
                    // a distance typed in a grab: its last character goes
                } else if self.edit_backspace() {
                    // a distance being typed: its last character goes
                } else if self.sketch_delete() {
                    // in the sketch of a floor: the picked line goes
                } else if self.delete_picked_area() {
                    // area reinforcement picked: that goes, its slab stays
                } else if self.modeller.edit.is_some() {
                    // in edit mode Delete takes nothing: the element stays
                } else if self.delete_modelled() | self.delete_picked_grid() | self.remove_marks_picked() | self.remove_lines_picked() {
                    // modelled elements selected, the picked grid lines of the modelled project
                    // and the picked lines drawn on the view: they go
                } else if let Some(path) = self.picked_level_now().filter(|l| l.added).map(|l| l.path.clone()) {
                    // the level picked on a section goes, if it was added in the app
                    let _ = self.update(Message::RemoveLevel(Arc::from(path.as_str())));
                } else if self.active_doc_sheet.is_some() {
                    if !self.picked_on_sheet().is_empty() {
                        self.remove_picked();
                    }
                } else if self.mark_pick.is_some() {
                    self.remove_mark();
                }
            }
            Message::PickOnSheet(pick) => self.pick_on_sheet(pick),
            Message::PickAllOnSheet(picks) => self.pick_all_on_sheet(picks),
            Message::ShiftPicked(sheet, d, _) => {
                if self.active_doc_sheet.as_deref() == Some(&*sheet) {
                    self.shift_picked_on_sheet(d);
                }
            }
            Message::GrabView(view) => self.grab_view(view),
            Message::ReleaseView(view) => {
                let carried = self.dragging_view.take();
                if carried.is_none_or(|c| c == view) {
                    self.open_plan(&view);
                }
            }
            Message::DropOnSheet(view, at) => self.drop_on_sheet(&view, at),
            Message::LetGoView => self.dragging_view = None,
            Message::CropPlan(plan, crop) => {
                if self.document.set_crop(&plan, crop) {
                    self.tag_plans();
                    self.fit_plan_section(&plan);
                }
            }
            Message::RemovePicked => self.remove_picked(),
            Message::SetPlacedTitle(sheet, i, show) => self.document.set_placed_title(&sheet, i, show),
            Message::MoveTitle(sheet, i, offset) => {
                self.document.move_placed_title(&sheet, i, offset);
            }
            Message::SetTitleType(sheet, i, name) => {
                self.document.set_placed_title_type(&sheet, i, &name);
            }
            Message::SetScale(sheet, i, scale) => {
                self.scale_placed_view(&sheet, i, scale);
            }
            Message::ProjectAddress(value) => self.document.set_project_address(value),
            Message::SheetRevision(sheet, row, date, value) => self.document.set_revision(&sheet, row, date, value),
            Message::TypeTitle(sheet, field) => {
                let now = self.document.sheet(&sheet).map(|s| self.document.title_value(s, field).to_owned()).unwrap_or_default();
                self.end_typing();
                self.title_typing = Some((sheet, field, now));
                return suite_app::app::drawings::paper::select_title_field();
            }
            Message::TitleTyped(kept) => {
                if let Some((sheet, field, before)) = self.title_typing.take().filter(|_| !kept) {
                    return self.update(Message::SheetField(sheet, field, before));
                }
            }
            Message::SheetField(sheet, field, value) => {
                self.document.set_title_value(&sheet, field, value);
                // (what the cover and the codes on the element drawings say)
                if matches!(field, bim_library::house::Field::Project | bim_library::house::Field::ProjectNumber | bim_library::house::Field::Date | bim_library::house::Field::Status) {
                    self.tag_plans();
                }
            }
            Message::SheetFieldsEverywhere(sheet) => {
                self.document.share_title_values(&sheet);
                self.tag_plans();
            }
            Message::SetPaper(sheet, paper) => {
                self.document.set_paper(&sheet, paper);
            }
            Message::CutText(text) => {
                if let Some((_, t)) = &mut self.cut_edit {
                    *t = text;
                }
            }
            Message::ApplyCut => self.apply_cut(),
            Message::AddDimension(plan, from, to) => {
                // level or plumb unless the tool is set to measure along the line clicked
                let added = if self.dimension_aligned { self.document.add_dimension(&plan, from, to) } else { self.document.add_linear_dimension(&plan, from, to) };
                if added {
                    // in the Modeller its ends hold on to the elements they were clicked on
                    self.anchor_last_dimension(&plan);
                    // the tool goes on with its next clicks as more references of this dimension
                    if self.dimension_tool && self.shown_view() == Some(&*plan) {
                        let last = self.document.view_marks(&plan).map_or(0, |(d, _)| d.len()).saturating_sub(1);
                        self.modeller.dimension_chain = Some((plan.clone(), last));
                    }
                }
            }
            Message::DimensionReference(choice) => self.modeller.dimension_reference = choice,
            Message::EndDimensionChain => self.modeller.dimension_chain = None,
            Message::DimensionAligned(on) => self.dimension_aligned = on,
            Message::SetSectionLine(index, from, to) => self.set_section_line_at(index, from, to),
            Message::SectionDepth(text) => self.modeller.section_depth = Some(text),
            Message::SectionDepthApply => self.apply_section_depth(),
            Message::FlipSection(index) => self.flip_section_at(index),
            Message::OpenSection(index) => self.open_section_at(index),
            Message::DimensionValue(text) => self.modeller.dimension_value = Some(text),
            Message::DimensionValueApply => self.apply_dimension_value(),
            Message::SelectTab(i) => return self.select_tab(i),
            Message::RemoveSection(path) => {
                self.close_plan(&path);
                self.document.remove_section(&path);
                self.cuts.remove(&*path);
                self.cut_epoch += 1;
            }
            Message::MakeElevations(names) => self.make_elevations(names),
            Message::NewIsometric(word) => self.new_isometric(word),
            Message::IsometricFrom(path, corner) => self.isometric_from(&path, corner),
            Message::NewSection(from, to, word) => {
                self.section_tool = false;
                if std::mem::take(&mut self.camera_tool) {
                    self.new_camera(from, to);
                } else {
                    self.new_section(from, to, word);
                }
            }
            Message::DrawingOnPaper(on) => self.drawing_on_paper = on,
            Message::NewDependentView => self.new_dependent_view(),
            Message::MakeIndependent(view) => {
                self.document.make_independent(&view);
            }
            Message::CameraTool(on) => {
                let _ = self.handle(Message::SectionTool(on));
                self.camera_tool = on;
            }
            Message::SectionTool(on) => {
                self.camera_tool = false;
                self.section_tool = on;
                if on {
                    self.dimension_tool = false;
                    self.note_tool = false;
                    self.draw_tool = None;
                    // a floor plan in its tab is cut, to snap to its lines
                    if let Some(view) = self.shown_view().map(str::to_string) {
                        self.cut_view(&view);
                    }
                }
                self.pick_on_sheet(None);
            }
            Message::CloseTab(i) => return self.close_tab(i),
            Message::OpenSheet(i) => return self.open_sheet(i),
            Message::OpenDraft(i) => return self.open_draft(i),
            Message::PickDraft(pick) => self.draft_pick = pick,
            Message::ShowSheet(i) => return self.show_sheet(i),
            Message::CloseSheet(i) => return self.close_sheet(i),
            Message::SheetView(view) => return self.sheet_view(view),
            Message::OpenSchedule(i) => return self.open_schedule(i),
            Message::ShowSchedule(i) => return self.show_schedule(i),
            Message::CloseSchedule(i) => return self.close_schedule(i),
            Message::TieSelected => self.tie_selected(),
            Message::Untie(to) => self.untie(to),
            Message::PaintSide(side, material) => self.paint_side(side, material),
            Message::Dig(message) => self.dig_update(message),
            Message::Dormer(message) => self.dormer_update(message),
            Message::Massing(message) => self.massing_update(message),
            Message::Falls(message) => self.falls_update(message),
            Message::PickWall => self.pick_wall(),
            Message::Circuit(message) => return self.circuit_update(message),
            Message::Phase(message) => return self.phase_update(message),
            Message::OwnSchedule(message) => return self.own_schedule_update(message),
            Message::ExportSchedules => return self.export_schedules(),
            Message::ExportBars => return self.export_bars(),
            Message::BarRules(rules) => {
                // the schedule says its bars anew: other laps, other pieces
                if self.document.set_bar_rules(rules) {
                    self.list_bars();
                }
            }
            Message::ScheduleRow(s, r) => self.select_row(s, r),
            Message::ScheduleScroll(v) => return self.scrolled(v),
            Message::OpenIfc => return self.open_ifc(),
            Message::CloseIfc => self.close_ifc(),
            Message::IfcView(view) => return self.ifc_show_view(view),
            Message::IfcScroll(view, v) => return self.ifc_scrolled(view, v),
            Message::IfcPick(node) => self.ifc_pick(node),
            Message::IfcCards(event) => self.ifc_cards_event(event),
            Message::IfcToggle(key) => self.ifc_toggle(key),
            Message::IfcRelation(relation) => return self.ifc_relation(relation),
            Message::IfcQuery(query) => return self.ifc_query(query),
            Message::IfcNext(forward) => return self.ifc_next(forward),
            Message::Drawings(id, drawings) => return self.take_drawings(id, *drawings),
            Message::CutAhead(epoch, view, cut) => return self.take_cut(epoch, view, cut),
            Message::CutFaces(key, faces) => return self.take_cut_faces(*key, faces),
            Message::Schedules(id, schedules) => {
                if self.model.as_ref().is_some_and(|m| m.id == id) {
                    self.schedules = schedules;
                    self.register_sheet_schedules();
                    self.schedules_pending = false;
                }
            }
            Message::ToggleSection => {
                let world = self.world_bounds();
                // switched on over a level or upright section plane: the plane becomes a face of
                // a box round the model, instead of a second cut
                if !self.section_on {
                    if let Some(b) = self.plane.zip(world).and_then(|(plane, world)| SectionBox::from_plane(&plane, &world)) {
                        self.section = Some(b);
                        self.plane = None;
                    }
                }
                if self.section.is_none() {
                    self.section = world.map(|b| SectionBox::around(&b));
                }
                self.section_on = !self.section_on && self.section.is_some();
            }
            Message::ResetSection => {
                if self.section_on {
                    self.section = self.world_bounds().map(|b| SectionBox::around(&b));
                }
                // the section plane back where it was placed: moves and flips undone
                if self.plane.is_some() {
                    self.plane = self.plane_placed;
                }
            }
            Message::SectionToSelection => {
                if let Some(b) = self.selection_bounds() {
                    self.section = Some(SectionBox::around(&b));
                    self.section_on = true;
                }
            }
            Message::ToggleSectionFill => self.section_fill = !self.section_fill,
            Message::Section(event) => {
                if let Some(s) = self.section.as_mut() {
                    match event {
                        SectionEvent::Move { axis, is_min, delta } => s.move_face(axis, is_min, delta),
                        SectionEvent::Turn(radians) => s.turn_by(radians),
                    }
                }
            }
            Message::SectionSlider(axis, is_min, percent) => {
                if let (Some(world), Some(s)) = (self.world_bounds(), self.section.as_mut()) {
                    let r = s.local_bounds(&world);
                    let to = r.min[axis] + (r.max[axis] - r.min[axis]) * percent / 100.0;
                    let now = if is_min { s.min[axis] } else { s.max[axis] };
                    s.move_face(axis, is_min, to - now);
                }
            }
            Message::SectionTurn(degrees) => {
                if let Some(s) = self.section.as_mut() {
                    s.turn_by(degrees.to_radians() - s.turn);
                }
            }
            Message::Pressed(fingers) => self.fingers = fingers,
            Message::Tick if crate::frame_log::spin() => {
                let (w, h) = self.viewport_size;
                let (zoom, pan) = (self.sheet_zoom, self.sheet_pan);
                return self.update(match crate::frame_log::spin_step() {
                    (true, way) if self.active_doc_sheet.is_some() => Message::NavigateSheet { zoom: zoom * (1.0 + 0.01 * f64::from(way)), pan },
                    (false, way) if self.active_doc_sheet.is_some() => Message::NavigateSheet { zoom, pan: [pan[0] + 3.0 * f64::from(way), pan[1] + f64::from(way)] },
                    (true, way) => Message::Navigate(Navigate::Zoom { steps: way * 0.05, x: w / 2.0, y: h / 2.0, width: w, height: h }),
                    (false, way) => Message::Navigate(Navigate::Pan { dx: way * 3.0, dy: way, height: h }),
                });
            }
            Message::Tick => {
                if self.moving_camera.is_some_and(|t| t.elapsed().as_millis() >= 90) {
                    self.moving_camera = None;
                }
                self.walk_frame(Instant::now());
                if let Some((from, to, start)) = self.anim {
                    let t = (start.elapsed().as_secs_f32() / ANIM_SECONDS).min(1.0);
                    let eased = t * t * (3.0 - 2.0 * t);
                    self.camera = from.lerp(&to, eased);
                    if t >= 1.0 {
                        self.anim = None;
                    }
                }
                self.update_heads_seen();
                self.update_hover();
                return self.crew_frame();
            }
            Message::TogglePlane => {
                if self.plane.is_some() || self.plane_picking {
                    self.plane = None;
                    self.plane_picking = false;
                } else {
                    self.plane_picking = self.model.is_some();
                    self.measure.tool = None;
                    self.measure.picks.clear();
                    self.measure.hover = None;
                }
            }
            Message::FlipPlane => {
                if let Some(plane) = self.plane.as_mut() {
                    plane.flip();
                }
            }
            Message::PlaneMove(delta) => {
                if let (Some(world), Some(plane)) = (self.world_bounds(), self.plane.as_mut()) {
                    plane.move_by(delta, &world);
                }
            }
            Message::PlaneSlider(percent) => {
                if let (Some(world), Some(plane)) = (self.world_bounds(), self.plane.as_mut()) {
                    let (lo, hi) = plane.range(&world);
                    plane.move_by(lo + (hi - lo) * percent / 100.0 - plane.offset, &world);
                }
            }
            Message::ToggleExplode => {
                self.explode_on = !self.explode_on && self.explode_index.is_some();
                // measurements are on the model as it is, not taken apart
                if self.explode_on {
                    self.measure.tool = None;
                    self.measure.picks.clear();
                    self.measure.hover = None;
                }
                self.update_explode();
            }
            Message::ExplodeMode(mode) => {
                self.explode_mode = mode;
                self.update_explode();
            }
            Message::Explode(axis, percent) => {
                if let Some(a) = self.explode.get_mut(axis) {
                    *a = percent.clamp(0.0, 100.0);
                }
                self.update_explode();
            }
            Message::ResetExplode => {
                self.explode = [0.0; 3];
                self.update_explode();
            }
            Message::AlignModelByPairs => {
                let _ = self.update(Message::MoveModelByPoints);
                self.align_pairs = self.moving_model.is_some();
            }
            Message::ReplaceModelDialog => {
                if self.picked_model.is_some_and(|i| i < self.models.len()) && !matches!(self.status, Status::Loading { .. }) {
                    return pick_model_task(false).map(|m| match m {
                        Message::Picked(source) => Message::ReplacePicked(source),
                        other => other,
                    });
                }
            }
            Message::ReplacePicked(None) => {}
            Message::ReplacePicked(Some(source)) => {
                if let Some(i) = self.picked_model.filter(|&i| i < self.models.len()) {
                    self.replacing = Some(i);
                    return self.open(source, true);
                }
            }
            Message::MoveModelByPoints => {
                self.align_pairs = false;
                if let Some(i) = self.picked_model.filter(|&i| i < self.models.len() && self.model.is_some()) {
                    self.moving_model = Some((i, self.measure.results.len()));
                    self.measure.picks.clear();
                    self.measure.tool = Some(Tool::Line);
                    self.plane_picking = false;
                    if self.explode_on {
                        self.explode_on = false;
                        self.update_explode();
                    }
                }
            }
            Message::Measure(tool) => {
                self.moving_model = None;
                self.measure.toggle(tool);
                if self.measure.tool.is_some() {
                    self.plane_picking = false;
                    if self.explode_on {
                        self.explode_on = false;
                        self.update_explode();
                    }
                }
            }
            // Enter while a distance is typed in a move puts the move down
            Message::MeasureFinish if self.modeller.grid_name_edit.is_some() => return self.apply_grid_name_edit(),
            Message::MeasureFinish if self.tool_enter() => {}
            Message::MeasureFinish if self.modeller.rebar_edit.is_some() => self.rebar_action(reinforcement::Action::Finish),
            Message::MeasureFinish if self.modeller.grid_edit.is_some() => { self.finish_grid_move(); }
            Message::MeasureFinish if self.confirm_profile_move() => {}
            Message::MeasureFinish if self.modeller.sketch.is_some() => self.sketch_enter(),
            Message::MeasureFinish if self.modeller.tool.is_some() => self.set_model_tool(None),
            // in Docs Enter opens the picked file
            Message::MeasureFinish if self.docs.shown => return self.docs_update(DocsMessage::Enter),
            Message::MeasureFinish if self.put_grab_down() => {}
            Message::MeasureFinish if self.edit_enter() => {}
            Message::MeasureFinish if self.edit_follows_cursor() => self.put_down(),
            // Enter while Rotate waits for its centre: about the 3D cursor
            Message::MeasureFinish if self.rotate_about_cursor3d() => {}
            // Enter with no command running: the last one again
            Message::MeasureFinish if self.repeat_last_command() => {}
            Message::MeasureFinish => self.measure.finish(),
            Message::StructuralGrid(built) => return self.structural_grid_built(built),
            Message::MeasureEdges(edges) => {
                if self.model.as_ref().is_some_and(|m| m.id == edges.0) {
                    self.measure.add_edges(edges.1);
                    // snap to them where the cursor rests
                    if let Some(h) = self.measure.hover.take() {
                        self.hover_request = Some((h.cursor.x, h.cursor.y, h.screen.size.0, h.screen.size.1));
                        self.hover_last = None;
                        self.update_hover();
                    }
                }
            }
            Message::MeasureNote(text) => self.measure.note = text,
            Message::DeleteDimension3d(i) => {
                if self.document.dimensions_3d.get(i).is_some_and(|d| d.view == self.active_plan) {
                    Arc::make_mut(&mut self.document.dimensions_3d).remove(i);
                }
            }
            Message::MeasureDelete(i) => {
                if i < self.measure.results.len() {
                    self.measure.results.remove(i);
                }
            }
            Message::MeasureClear => {
                self.measure.results.clear();
                self.measure.picks.clear();
                self.measurements.clear();
            }
            Message::MeasureLength(u) => self.measure.units.length = u,
            Message::MeasureArea(u) => self.measure.units.area = u,
            Message::MeasureVolume(u) => self.measure.units.volume = u,
            Message::MeasureDecimals(category, n) => {
                let n = n.min(MAX_DECIMALS);
                let u = &mut self.measure.units;
                match category {
                    Category::Length => u.length_decimals = n,
                    Category::Area => u.area_decimals = n,
                    Category::Volume => u.volume_decimals = n,
                    Category::Angle => u.angle_decimals = n,
                }
            }
            Message::Undo => self.undo_step(),
            Message::Redo => self.redo_step(),
            Message::SelectWhere(key, value) => {
                if let Some(model) = self.model.clone() {
                    self.sel.clear();
                    self.sel.extend(model.elements_with(&key, &value).into_iter().map(Pickable::Element));
                    self.selection_changed();
                }
            }
            Message::SelectLayerOfSelection => self.select_layer_of_selection(),
            Message::SelectFrames => self.select_frames(),
            Message::TakeFramesOver => self.take_frames_over(),
            Message::HideSelection => self.hide_selection(),
            Message::IsolateSelection => self.isolate_selection(),
            Message::ShowAllElements => self.show_all_elements(),
            Message::ToggleRevealHidden => self.toggle_reveal_hidden(),
            Message::UnhideSelection => self.unhide_selection(),
            Message::Escape if self.modeller.typing_waits => self.drop_element_field(),
            Message::Escape if self.reference_target.is_some() => self.reference_target = None,
            Message::Escape if self.plane_picking => self.plane_picking = false,
            Message::Escape if self.moving_model.is_some() => {
                self.moving_model = None;
                self.measure.picks.clear();
                self.measure.hover = None;
                self.measure.tool = None;
            }
            Message::Escape if self.modeller.ceiling_room => self.modeller.ceiling_room = false,
            Message::Escape if self.modeller.split => self.modeller.split = false,
            Message::Escape if self.modeller.matching.is_some() => self.modeller.matching = None,
            Message::Escape if self.modeller.ramp.is_some() => {
                // the ramp begun is let go first, then the tool
                self.modeller.ramp = match self.modeller.ramp { Some(Some(_)) => Some(None), _ => None };
            }
            Message::Escape if self.modeller.grab.is_some() => {
                self.drop_grab();
            }
            Message::Escape if self.modeller.grid_name_edit.is_some() => self.modeller.grid_name_edit = None,
            Message::Escape if self.note_edit.is_some() => self.note_edit = None,
            Message::Escape if self.temp_dim_escape() => {}
            Message::Escape if self.modeller.grid_edit.is_some() => self.cancel_grid_ends(),
            Message::Escape if self.modeller.sketch.is_some() => {
                self.sketch_escape();
            }
            Message::Escape if self.modeller.slab_drag.is_some() => {
                self.slab_escape();
            }
            Message::Escape if self.modeller.edit.is_some() => {
                self.edit_escape();
            }
            Message::Escape if self.modeller.rebar_edit.is_some() => self.rebar_action(reinforcement::Action::Cancel),
            Message::Escape if self.modeller.transform.is_some() => {
                self.escape_transform();
            }
            Message::Escape if self.modeller.offset.is_some() => self.modeller.offset = None,
            Message::Escape if self.modeller.pair_edit.is_some() => {
                self.escape_pair_edit();
            }
            // Esc drops a length being typed first; the tool goes on drawing
            Message::Escape if !self.modeller.length_typed.is_empty() => self.modeller.length_typed.clear(),
            Message::Escape if self.modeller.grid_tool => self.escape_grid_tool(),
            Message::Escape if self.modeller.rebar_tool.is_some() => self.escape_rebar_tool(),
            Message::Escape if self.modeller.tool.is_some() || self.modeller.refusal.is_some() => {
                if !self.escape_model_tool() {
                    self.modeller.refusal = None;
                }
            }
            Message::Escape if self.measure.tool == Some(Tool::Dimension) && self.context_menu.is_none() => {
                self.measure.escape();
                self.measure.hover = None;
                self.hover_request = None;
            }
            // in the Modeller a tool still on goes, back to Select, before the selection does
            // the agents are done at once
            Message::Escape if self.crew.runs() => self.crew_end(),
            Message::Escape if self.context_menu.is_none() && self.picked_area().is_some() => self.modeller.area_on = None,
            Message::Escape if self.modeller.in_modeller && self.context_menu.is_none() && self.modeller_escape() => {}
            Message::Escape if self.context_menu.is_none() && crate::app::modeller::GroupsExt::escape_group(self) => {}
            Message::Escape => {
                if self.context_menu.take().is_some() {
                    return Task::none();
                }
                if !self.measure.escape() {
                    return self.update(Message::DropSelection);
                }
            }
            Message::DropSelection => {
                self.pick_mark(None);
                self.sel.clear();
                self.selection_changed();
                self.set_structural_selection(Vec::new());
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let ticks = if matches!(self.status, Status::Loading { .. } | Status::Saving { .. })
            || self.anim.is_some()
            || self.moving_camera.is_some()
            || self.hover_request.is_some()
            || self.heads_stale()
            || self.walking.any()
            || self.crew.runs()
            || crate::frame_log::spin()
        {
            window::frames().map(|_| Message::Tick)
        } else {
            Subscription::none()
        };
        let events = event::listen_with(|event, status, _window| match event {
            iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
            iced::Event::Window(window::Event::Focused) => Some(Message::LookAtFiles),
            iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::Modifiers(m)),
            iced::Event::Touch(iced::touch::Event::FingerPressed { .. }) => Some(Message::Pressed(true)),
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => Some(Message::Pressed(false)),
            // (a text field takes the Escape that leaves it: one in a title block then says again
            // what it did)
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. })
                if status == event::Status::Captured => Some(Message::TitleTyped(false)),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if status == event::Status::Ignored =>
            {
                use keyboard::key::Named;
                use keyboard::Key;
                // the other keys are shortcuts of the shell's commands (`shell::Studio::commands`),
                // and Escape goes through the shell, which closes a dialog first
                let _ = modifiers;
                match key.as_ref() {
                    Key::Named(Named::Home) => Some(Message::Preset(ViewPreset::Iso)),
                    Key::Named(Named::Enter) => Some(Message::MeasureFinish),
                    // what is picked on a sheet or a view; not while a text field takes the key
                    Key::Named(Named::Delete | Named::Backspace) => Some(Message::DeletePicked),
                    // through the list of files of Docs, as in a file manager
                    Key::Named(Named::ArrowUp) => Some(Message::Docs(DocsMessage::Step(-1))),
                    Key::Named(Named::ArrowDown) => Some(Message::Docs(DocsMessage::Step(1))),
                    _ => None,
                }
            }
            _ => None,
        });
        let remote = if self.remote.enabled { Subscription::run(crate::remote::serve) } else { Subscription::none() };
        // files from the page: `?file=URL` and drag and drop
        #[cfg(target_arch = "wasm32")]
        let remote = Subscription::batch([remote, crate::web::subscription()]);
        // a view carried from the Views list is let go wherever the button goes up
        let letting_go = if self.dragging_view.is_some() {
            event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Message::LetGoView),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        // a walking key is let go wherever the keyboard is, and all of them when the window
        // loses it (its release would go elsewhere)
        let walking = if self.walking.any() || self.modeller.in_modeller {
            event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyReleased { key: keyboard::Key::Character(c), .. }) => {
                    c.chars().next().and_then(|c| Message::walk(c, false, false))
                }
                iced::Event::Window(window::Event::Unfocused) => Some(Message::WalkStop),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        Subscription::batch([events, ticks, remote, letting_go, walking])
    }
}

/// The messages that change what is shown, and so go into the undo history when they do.
fn changes_visibility(message: &Message) -> bool {
    // a step on the points of a cloud is one to take back with the rest
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    if matches!(message, Message::Pointcloud(crate::app::pointcloud::Event::Delete | crate::app::pointcloud::Event::Thin | crate::app::pointcloud::Event::Shift | crate::app::pointcloud::Event::Scale | crate::app::pointcloud::Event::RegisterApply)) {
        return true;
    }
    // and so is the fine fit that comes back to lay a cloud over another
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    if matches!(message, Message::Pointcloud(crate::app::pointcloud::Event::Done(Ok(crate::app::pointcloud::Done::Refined(..))))) {
        return true;
    }
    matches!(
        message,
        Message::Layer(..)
            | Message::AllLayers(_)
            | Message::LayerGroup(..)
            | Message::ClassShown(..)
            | Message::ModelVisible(..)
            | Message::HideSelection
            | Message::IsolateSelection
            | Message::ShowAllElements
    )
}
