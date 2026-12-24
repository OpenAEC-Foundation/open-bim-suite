//! Levels in the Modeller: a level of the modelled project can be renamed and put at another
//! elevation, and what stands on it follows.
//!
//! - **The form.** In the Modeller, every level of the Levels tab has an Edit button. It opens the
//!   level's name and elevation to type in; Apply changes the level, a refusal stays in the form.
//! - **What follows.** The modelled elements of that level move up or down with it: a wall's and
//!   a system's base, a slab's top, a member's ends, an object's place. An element the kernel
//!   cannot make there stays, and the level with it: nothing changes and the form says so.
//! - **A new level** gets a floor plan of its own, as every storey has one.
//!
//! The level itself is the document's, so undo takes back the elements' move but not the level's.

use crate::ext::modeller::*;
use crate::app::{App, Message, FONT_BOLD};
use crate::document::{parse_elevation, LevelError};
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::{Element, Shape};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::action::button;
use openaec_ui::design::a11y::{self, Node, Role};
use iced::widget::{column, container, row, text, text_input};
use iced::{Color, Element as Widget, Fill};
use openaec_ui::Language;
use std::sync::Arc;

pub use crate::app::kinds::modeller::levels::LevelEdit;

pub use crate::app::kinds::modeller::levels::LevelEditError;

pub use crate::app::kinds::modeller::levels::LevelEditMessage;

/// `shape` (in project coordinates) lifted by `dz`.
fn lifted(mut shape: Shape, dz: f64) -> Shape {
    match &mut shape {
        Shape::Point(p) => p.at.z += dz,
        Shape::Linear(l) => {
            l.start.z += dz;
            l.end.z += dz;
        }
        Shape::Planar(p) => match &mut p.form {
            PlanarForm::Wall { base, .. } => *base += dz,
            PlanarForm::Slab { top, .. } => *top += dz,
            PlanarForm::Stair { base, .. } => *base += dz,
        },
        Shape::System(s) => s.base += dz,
        Shape::Connection(_) => {}
    }
    shape
}

#[easy_ext::ext(LevelsExt)]
pub impl App {
    /// Whether the levels can be edited: the Modeller is shown and a project is modelled.
    fn levels_editable(&self) -> bool {
        self.modeller.in_modeller && self.modeller.shown.is_some()
    }

    /// A message of a level's form.
    fn level_edit_message(&mut self, message: LevelEditMessage) {
        match message {
            LevelEditMessage::Open(path) => {
                self.modeller.level_edit = self.document.level(&path).map(|l| LevelEdit { level: l.path.clone(), name: l.name.clone(), elevation: format!("{:.3}", l.elevation), error: None });
            }
            LevelEditMessage::Name(name) => {
                if let Some(form) = &mut self.modeller.level_edit {
                    (form.name, form.error) = (name, None);
                }
            }
            LevelEditMessage::Elevation(elevation) => {
                if let Some(form) = &mut self.modeller.level_edit {
                    (form.elevation, form.error) = (elevation, None);
                }
            }
            LevelEditMessage::Apply => self.apply_level_edit(),
            LevelEditMessage::Cancel => self.modeller.level_edit = None,
        }
    }

    /// Changes the level of the form to what was typed; a refusal stays in the form.
    fn apply_level_edit(&mut self) {
        let Some(form) = self.modeller.level_edit.clone() else { return };
        let changed = match parse_elevation(&form.elevation) {
            Some(elevation) => self.set_level(&form.level, &form.name, elevation),
            None => Err(LevelEditError::Level(LevelError::BadElevation)),
        };
        match changed {
            Ok(()) => {
                // a level renamed or put elsewhere is a step, also with nothing modelled on it
                self.modeller.touched = true;
                // (a level picked on a view stays picked, with its form)
                self.modeller.level_edit = None;
                if let Some(path) = self.picked_level.clone().filter(|p| *p == form.level) {
                    if let Some(level) = self.document.level(&path) {
                        self.modeller.level_edit = Some(LevelEdit { level: level.path.clone(), name: level.name.clone(), elevation: format!("{:.3}", level.elevation), error: None });
                    }
                }
            }
            Err(error) => {
                if let Some(form) = &mut self.modeller.level_edit {
                    form.error = Some(error);
                }
            }
        }
    }

    /// Renames the level at `path` and puts it at `elevation`; the modelled elements of the level
    /// move with it. When one of them cannot be made there, nothing changes.
    fn set_level(&mut self, path: &str, name: &str, elevation: f64) -> Result<(), LevelEditError> {
        let Some(before) = self.document.level(path).map(|l| l.elevation) else { return Ok(()) };
        // tried on a copy of the model first, so a refusal leaves everything as it was
        let grid = self.modeller.model.grid;
        let mut model = self.modeller.model.clone();
        let dz = elevation - before;
        let mut moved = Vec::new();
        if dz.is_finite() && dz != 0.0 {
            let on_level: Vec<Element> = model.iter().filter(|e| e.level.as_deref() == Some(path) && !matches!(e.shape, Shape::Connection(_))).cloned().collect();
            let mut services=Vec::new();
            for e in on_level {
                let mut lifted = e.reshaped(&grid, lifted(e.shape_in_project(&grid), dz));
                if e.linear_kind().is_some_and(bim_core::LinearKind::is_service)
                    || matches!(&e.shape,Shape::Point(p) if !p.connectors().is_empty()) {
                    services.push(lifted);
                    continue;
                }
                lifted.tilt = crate::transform::carried(&e, &crate::transform::Map::Shift(glam::DVec3::Z * dz));
                lifted.id = e.id;
                model.replace(lifted).map_err(LevelEditError::Element)?;
                moved.push(e.id);
            }
            if !services.is_empty() {
                moved.extend(model.edit_connected(services,&[]).map_err(LevelEditError::Element)?);
            }
        }
        // what reaches a level with its top follows: this level moved, or its own base did
        let now = |p: &str| if p == path { Some(elevation) } else { self.document.level(p).map(|l| l.elevation) };
        moved.extend(super::tops::fit_tops(&mut model, &now).map_err(LevelEditError::Element)?);
        self.document.set_level(path, name, elevation).map_err(LevelEditError::Level)?;
        self.modeller.model = model;
        self.joins_follow(&moved);
        self.show_modelled();
        Ok(())
    }

    /// A level was added to the document: in the Modeller it gets a floor plan of its own.
    fn level_added_impl(&mut self, path: &str) {
        if self.levels_editable() && !self.document.plans().iter().any(|p| p.level == path) {
            let _ = self.document.add_plan(path);
        }
    }

    /// The Edit button of a level's row in the Levels tab; none outside the Modeller.
    fn level_edit_button(&self, path: &str, name: &str, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        self.levels_editable().then(|| {
            let node = openaec_ui::design::a11y::Node::new(openaec_ui::design::a11y::Role::Button, format!("{} {name}", l.text("Bewerken", "Edit")));
            let icon = iced::widget::svg(iced::widget::svg::Handle::from_memory(openaec_ui::icons::Icon::Rename.bytes()))
                .width(14).height(14)
                .style(move |_, _| iced::widget::svg::Style { color: Some(p.text_secondary) });
            let edit = openaec_ui::design::a11y::node(
                button(icon).padding(3)
                    .style(move |_, s| p.row_button(s))
                    .on_press(Message::LevelEdit(LevelEditMessage::Open(Arc::from(path)))),
                node,
            );
            iced::widget::tooltip(edit,
                container(text(l.text("Niveau bewerken", "Edit level")).size(11)).padding(4).style(move |_| p.overlay()),
                iced::widget::tooltip::Position::Top).into()
        })
    }

    /// The form of the level at `path` when it is the one being edited.
    fn level_edit_form(&self, path: &str, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let form = self.modeller.level_edit.as_ref().filter(|f| f.level == path && self.levels_editable())?;
        let send = |m: LevelEditMessage| Message::LevelEdit(m);
        let label = |s: &'static str| text(s).size(11).color(p.text_secondary);
        let mut fields = column![
            text(l.text("Niveau bewerken", "Edit level")).size(12).font(FONT_BOLD),
            label(l.text("Naam", "Name")),
            a11y::node(text_input("", &form.name).on_input(move |s| send(LevelEditMessage::Name(s))).on_submit(send(LevelEditMessage::Apply)).size(12).padding([5, 8]), Node::new(Role::TextField, l.text("Naam bouwlaag", "Level name")).value(form.name.clone())),
            label(l.text("Hoogte (m)", "Elevation (m)")),
            a11y::node(text_input("0.000", &form.elevation).on_input(move |s| send(LevelEditMessage::Elevation(s))).on_submit(send(LevelEditMessage::Apply)).size(12).padding([5, 8]), Node::new(Role::TextField, l.text("Bouwlaaghoogte", "Level elevation")).value(form.elevation.clone())),
        ]
        .spacing(4);
        if let Some(error) = form.error {
            let why = match error {
                LevelEditError::Level(LevelError::EmptyName) => l.text("Geef het niveau een naam.", "Give the level a name.").to_string(),
                LevelEditError::Level(LevelError::DuplicateName) => l.text("Er is al een niveau met deze naam.", "A level with this name exists.").to_string(),
                LevelEditError::Level(LevelError::BadElevation) => l.text("De hoogte is geen getal.", "The elevation is not a number.").to_string(),
                LevelEditError::Element(refusal) => format!("{} {}", l.text("Een element van dit niveau kan daar niet staan:", "An element of this level cannot stand there:"), l.translate(refusal.reason())),
            };
            let red = if p.dark { Color::from_rgb8(0xF8, 0x71, 0x71) } else { Color::from_rgb8(0xDC, 0x26, 0x26) };
            fields = fields.push(text(why).size(11).color(red).wrapping(Wrapping::WordOrGlyph));
        }
        let apply = button(text(l.text("Toepassen", "Apply")).size(12)).padding([4, 12]).style(move |_, s| p.primary_button(s)).on_press(send(LevelEditMessage::Apply));
        let cancel = button(text(l.text("Annuleren", "Cancel")).size(12)).padding([4, 12]).style(move |_, s| p.ribbon_button(false, s)).on_press(send(LevelEditMessage::Cancel));
        fields = fields.push(row![apply, cancel].spacing(6));
        Some(container(fields).padding([6, 8]).width(Fill).into())
    }
}
