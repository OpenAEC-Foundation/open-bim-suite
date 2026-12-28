//! Sections, measuring and moving: what the longer messages of [`super::UpdateExt::handle`] do.

use super::*;

#[easy_ext::ext(ToolsExt)]
pub(super) impl App {
    fn on_section_tool(&mut self, on: bool) -> Task<Message> {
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
        Task::none()
    }

    fn on_toggle_section(&mut self) -> Task<Message> {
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
        Task::none()
    }

    fn on_tick(&mut self) -> Task<Message> {
        let (w, h) = self.viewport_size;
        let (zoom, pan) = (self.sheet_zoom, self.sheet_pan);
        self.update(match crate::frame_log::spin_step() {
            (true, way) if self.active_doc_sheet.is_some() => Message::NavigateSheet { zoom: zoom * (1.0 + 0.01 * f64::from(way)), pan },
            (false, way) if self.active_doc_sheet.is_some() => Message::NavigateSheet { zoom, pan: [pan[0] + 3.0 * f64::from(way), pan[1] + f64::from(way)] },
            (true, way) => Message::Navigate(Navigate::Zoom { steps: way * 0.05, x: w / 2.0, y: h / 2.0, width: w, height: h }),
            (false, way) => Message::Navigate(Navigate::Pan { dx: way * 3.0, dy: way, height: h }),
        })
    }

    fn on_tick_2(&mut self) -> Task<Message> {
        if self.moving_camera.is_some_and(|t| t.elapsed().as_millis() >= 90) {
            self.moving_camera = None;
        }
        self.take_preview();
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
        self.preselect_due();
        self.crew_frame()
    }

    fn on_toggle_plane(&mut self) -> Task<Message> {
        if self.plane.is_some() || self.plane_picking {
            self.plane = None;
            self.plane_picking = false;
        } else {
            self.plane_picking = self.model.is_some();
            self.measure.tool = None;
            self.measure.picks.clear();
            self.measure.hover = None;
        }
        Task::none()
    }

    fn on_toggle_explode(&mut self) -> Task<Message> {
        self.explode_on = !self.explode_on && self.explode_index.is_some();
        // measurements are on the model as it is, not taken apart
        if self.explode_on {
            self.measure.tool = None;
            self.measure.picks.clear();
            self.measure.hover = None;
        }
        self.update_explode();
        Task::none()
    }

    fn on_move_model_by_points(&mut self) -> Task<Message> {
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
        Task::none()
    }

    fn on_measure(&mut self, tool: Tool) -> Task<Message> {
        self.moving_model = None;
        self.measure.toggle(tool);
        if self.measure.tool.is_some() {
            self.plane_picking = false;
            if self.explode_on {
                self.explode_on = false;
                self.update_explode();
            }
        }
        Task::none()
    }

    fn on_measure_edges(&mut self, edges: crate::measure::Edges) -> Task<Message> {
        if self.model.as_ref().is_some_and(|m| m.id == edges.0) {
            self.measure.add_edges(edges.1);
            // snap to them where the cursor rests
            if let Some(h) = self.measure.hover.take() {
                self.hover_request = Some((h.cursor.x, h.cursor.y, h.screen.size.0, h.screen.size.1));
                self.hover_last = None;
                self.update_hover();
            }
        }
        Task::none()
    }

    fn on_measure_decimals(&mut self, category: Category, n: u8) -> Task<Message> {
        let n = n.min(MAX_DECIMALS);
        let u = &mut self.measure.units;
        match category {
            Category::Length => u.length_decimals = n,
            Category::Area => u.area_decimals = n,
            Category::Volume => u.volume_decimals = n,
            Category::Angle => u.angle_decimals = n,
        }
        Task::none()
    }
}
