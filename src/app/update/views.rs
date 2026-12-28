//! Models, layers, views and levels: what the longer messages of [`super::UpdateExt::handle`] do.

use super::*;

#[easy_ext::ext(ViewsExt)]
pub(super) impl App {
    fn on_model_visible(&mut self, i: usize, shown: bool) -> Task<Message> {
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
        Task::none()
    }

    fn on_all_layers(&mut self, v: bool) -> Task<Message> {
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
        Task::none()
    }

    fn on_view_template_follow(&mut self, key: Option<String>) -> Task<Message> {
        if let Some(path) = self.properties_view().filter(|path| self.document.plan(path).is_some() || self.document.section(path).is_some()) {
            if self.set_view_template(&path, key.as_deref()) {
                // the drawing set of the template annotates a plan, once
                let set = key.and_then(|key| self.library.template_pile(&key).iter().find_map(|t| t.drawing_set.clone()));
                if let Some(set) = set {
                    self.follow_drawing_set(&path, Some(&set), crate::document::AnnotateMode::Once);
                }
            }
        }
        Task::none()
    }

    /// Whether what lies under the cursor is marked as what a click would select: with no tool
    /// on that takes the click or follows the cursor itself.
    fn preselects(&self) -> bool {
        self.model.is_some() && self.measure.tool.is_none() && !self.plane_picking && !self.explode_on && (!self.modeller.in_modeller || self.selecting())
    }

    fn on_navigate(&mut self, n: Navigate) -> Task<Message> {
        /// A dragged box no wider or higher than this (pixels) is taken as a click where it ended.
        const SMALL_BOX: f32 = 10.0;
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
        // another tool's hover took the cursor: what was marked under it is let go
        if matches!(n, Navigate::Hover { .. }) && !self.preselects() {
            self.preselect_off();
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
            if self.stretch_boxes() {
                if done {
                    self.stretch_box(rect, width, height);
                }
                return Task::none();
            }
            // a click during which the hand moved a few pixels is a click still, not a box too
            // small to hold anything
            if done && (x1 - x0).abs().max((y1 - y0).abs()) < SMALL_BOX {
                self.pick(x1, y1, width, height, add);
                return Task::none();
            }
            self.leave_ends();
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
            // with nothing else following the cursor, what a click would select is marked
            if self.preselects() {
                self.preselect_at(x, y, width, height);
            } else {
                self.preselect_off();
            }
            self.hover_request = Some((x, y, width, height));
            self.update_hover();
            if self.measure.tool.is_none() && !self.plane_picking {
                return self.hover_structural(x, y, width, height);
            }
        }
        Navigate::HoverOff => {
            self.preselect_off();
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
        Task::none()
    }

    fn on_context_menu(&mut self, item: MenuItem) -> Task<Message> {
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
        self.update(message)
    }

    fn on_remove_level(&mut self, path: Arc<str>) -> Task<Message> {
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
        Task::none()
    }
}
