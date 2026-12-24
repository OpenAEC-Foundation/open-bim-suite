//! Inline naming at a selected grid head in the model view.
use crate::app::{App, Message};
use iced::widget::{column, container, operation, text, text_input};
use iced::{Element, Padding, Task};
use openaec_ui::design::a11y;
use openaec_ui::Language;

const FIELD: &str = "model-grid-name";



fn focus_name() -> Task<Message> {
    operation::focus(FIELD).chain(operation::select_all(FIELD))
}

use crate::ext::modeller::*;
pub use crate::app::kinds::modeller::grid_name::*;
#[easy_ext::ext(GridNameExt)]
pub impl App {
    /// Whether grid lines are shown here to be picked and named: the model view or a floor plan.
    fn grid_surface(&self) -> bool {
        self.can_walk() || (self.model.is_some() && self.shown_view().is_some_and(|v| self.document.plan(v).is_some()))
    }

    /// Only a click (not a drag) on an already selected bubble edits its label.
    fn grid_name_hit(
        &self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) -> Option<(usize, usize)> {
        if !self.annotates
            || !self.modeller.in_modeller
            || !self.grid_surface()
            || !self.selecting()
            || self.modeller.grid_edit.is_some()
            || !self.grids_shown()
        {
            return None;
        }
        let shown = self.picked_grid?;
        let index = self.picked_modelled_grid()?;
        let end = self.grid_end_at(shown, x, y, width, height)?;
        Some((index, end))
    }

    fn start_grid_name(&mut self, index: usize, end: usize) -> Task<Message> {
        if self.modeller.model.grid_locked(index) {
            self.modeller.refusal = Some(bim_core::Refusal::Locked);
            return Task::none();
        }
        self.modeller.refusal = None;
        let original = self.modeller.model.grids()[index].name.clone();
        self.modeller.grid_name_edit = Some(GridName {
            index,
            end,
            value: original.clone(),
            original,
            invalid: false,
        });
        focus_name()
    }

    fn type_grid_name(&mut self, value: String) {
        if let Some(editor) = &mut self.modeller.grid_name_edit {
            editor.value = value;
            editor.invalid = false;
        }
    }

    fn apply_grid_name_edit(&mut self) -> Task<Message> {
        let Some(mut editor) = self.modeller.grid_name_edit.take() else {
            return Task::none();
        };
        let index = editor.index;
        if !self.annotates
            || !self.modeller.in_modeller
            || !self.grid_surface()
            || self.picked_modelled_grid() != Some(index)
        {
            return Task::none();
        }
        let lines = self.modeller.model.grids();
        let name = editor.value.trim();
        if lines[index].name != editor.original || name == editor.original {
            return Task::none();
        }
        if name.is_empty()
            || lines
                .iter()
                .enumerate()
                .any(|(i, line)| i != index && line.name.eq_ignore_ascii_case(name))
        {
            editor.invalid = true;
            self.modeller.grid_name_edit = Some(editor);
            return focus_name();
        }
        let mut line = lines[index].clone();
        line.name = name.to_owned();
        if let Err(reason) = self.modeller.model.set_grid(index, line) {
            self.modeller.refusal = Some(reason);
        } else {
            self.refresh_grid_ends();
        }
        Task::none()
    }

    fn grid_name_field(&self, l: Language) -> Option<Element<'_, Message>> {
        let editor = self.modeller.grid_name_edit.as_ref()?;
        if self.picked_modelled_grid()? != editor.index
            || !self.grid_surface()
            || !self.modeller.in_modeller
        {
            return None;
        }
        let (w, h) = self.viewport_size;
        let picked=self.picked_grid?;
        let center = if self.own_look().is_some() {
            self.run_bubbles(picked, w, h)?.into_iter().find(|(end, ..)| *end == editor.end)?.1
        } else {
            let datum = self.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(i) if i == picked))?;
            datum.bubbles(&self.camera.view_proj(self.aspect()), (w, h))?[editor.end].0
        };
        let label = l.text("Stramiennaam", "Grid name");
        let field = text_input(label, &editor.value)
            .id(FIELD)
            .on_input(Message::GridNameTyped)
            .on_submit(Message::GridNameApply)
            .size(13)
            .padding([4, 7])
            .width(112);
        let mut body = column![a11y::node(
            field,
            a11y::Node::new(a11y::Role::TextField, label).value(editor.value.clone())
        )]
        .spacing(3);
        if editor.invalid {
            let why = l.text("Geef een unieke naam op", "Enter a unique name");
            body = body.push(
                container(text(why).size(12))
                    .padding(4)
                    .style(container::rounded_box),
            );
        }
        let left =
            (center.x - 56.).clamp(0., (w - if editor.invalid { 172. } else { 112. }).max(0.));
        let top = (center.y - 13.).clamp(0., (h - if editor.invalid { 54. } else { 28. }).max(0.));
        Some(
            container(body)
                .padding(Padding {
                    top,
                    left,
                    ..Padding::ZERO
                })
                .into(),
        )
    }
}
