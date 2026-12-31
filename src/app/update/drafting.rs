//! Dimensions, notes, labels and what is picked: what the longer messages of [`super::UpdateExt::handle`] do.

use super::*;

#[easy_ext::ext(DraftingExt)]
pub(super) impl App {
    fn on_dimension_tool(&mut self, on: bool) -> Task<Message> {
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
        Task::none()
    }

    fn on_dimension_tool_2(&mut self, on: bool) -> Task<Message> {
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
        Task::none()
    }

    fn on_note_tool(&mut self, on: bool) -> Task<Message> {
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
        Task::none()
    }

    fn on_label_tool(&mut self, mode: Option<bool>) -> Task<Message> {
        // the same mode again switches it off
        self.label_tool = mode.filter(|m| self.label_tool != Some(*m));
        if self.label_tool.is_some() {
            self.note_tool = false;
            self.dimension_tool = false;
            self.section_tool = false;
            self.draw_tool = None;
            self.mark_pick = None;
        }
        Task::none()
    }

    fn on_draw_tool(&mut self, kind: Option<marks::DrawKind>) -> Task<Message> {
        // the same tool again switches it off
        self.draw_tool = kind.filter(|k| self.draw_tool != Some(*k));
        self.modeller.mark_typed = None;
        if let Some(marks::DrawKind::Component(id)) = self.draw_tool {
            self.component_last = Some(id);
        }
        if self.draw_tool.is_some() {
            self.dimension_tool = false;
            self.section_tool = false;
            self.note_tool = false;
            self.mark_pick = None;
        }
        Task::none()
    }

    fn on_analysis(&mut self, change: crate::structural::diagrams::Change) -> Task<Message> {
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
        Task::none()
    }

    fn on_delete_picked(&mut self) -> Task<Message> {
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
        } else if self.delete_curtain_part() {
            // a line of a curtain wall picked: that goes, its wall stays
        } else if self.modeller.edit.is_some() {
            // in edit mode Delete takes nothing: the element stays
        } else if self.delete_imported() | self.delete_modelled() | self.delete_picked_grid() | self.remove_marks_picked() | self.remove_lines_picked() {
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
        Task::none()
    }

    fn on_add_dimension(&mut self, plan: Arc<str>, from: [f64; 2], to: [f64; 2]) -> Task<Message> {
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
        Task::none()
    }
}
