//! The explorer's tabs and its Levels tab: the levels of the project document (IfcX storeys),
//! high to low, a form to add one and a button to remove a level that was added. Floor plans and
//! sheets become further tabs.

use crate::app::{App, Message};
use crate::document::{parse_elevation, Document, LevelError};
use crate::theme::Palette;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, text_input};
use iced::{Color, Element, Fill};
use openaec_ui::Language;
use openaec_ui::design::a11y::{node as named, Node, Role};
#[cfg(test)]
use std::sync::Arc;

/// The tabs of the explorer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExplorerTab {
    /// Models, views, schedules, sheets, rooms and layers.
    #[default]
    Model,
    Levels,
    /// Floor plans (and further views) of the document.
    Views,
    /// The project's library of materials and types.
    Library,
    /// The Modeller's project browser: views, levels, grid lines and building components.
    Project,
}

/// The form of a new level, as typed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelForm {
    pub name: String,
    pub elevation: String,
    /// Why the last Add was refused.
    pub error: Option<LevelError>,
}

impl App {
    /// A new project: the document of the model only.
    pub(in crate::app) fn new_document(&mut self) {
        self.document = Document::default();
        self.level_form = None;
        self.cuts.clear();
        self.cut_epoch += 1;
        self.underlays.clear();
        self.refresh_underlays();
    }

    /// Opens the form of a new level, filled with the next free name (`word` and a number) and
    /// an elevation above the highest level.
    pub(in crate::app) fn new_level(&mut self, word: &str) {
        let (name, elevation) = self.document.next_level(word);
        self.level_form = Some(LevelForm { name, elevation: format!("{elevation:.3}"), error: None });
    }

    /// Adds the level of the form; a refusal stays in the form.
    pub(in crate::app) fn add_level(&mut self) {
        let Some(form) = &mut self.level_form else { return };
        let added = match parse_elevation(&form.elevation) {
            Some(elevation) => self.document.add_level(&form.name, elevation),
            None => Err(LevelError::BadElevation),
        };
        match added {
            Ok(index) => {
                self.level_form = None;
                // in the Modeller a new level gets its floor plan
                if let Some(path) = self.document.levels().get(index).map(|l| l.path.clone()) {
                    self.level_added(&path);
                }
            }
            Err(e) => form.error = Some(e),
        }
    }
}

/// The fields of a new level, Add and Cancel, and why the last Add was refused.
pub fn level_form<'a>(p: Palette, l: Language, form: &'a LevelForm) -> Element<'a, Message> {
    let label = |s: &'static str| text(s).size(11).color(p.text_secondary);
    let mut fields = column![
        label(l.text("Naam", "Name")),
        named(text_input("", &form.name).on_input(Message::LevelName).on_submit(Message::AddLevel).size(12).padding([5, 8]), Node::new(Role::TextField, l.text("Naam bouwlaag", "Level name"))),
        label(l.text("Hoogte (m)", "Elevation (m)")),
        named(text_input("0.000", &form.elevation).on_input(Message::LevelElevation).on_submit(Message::AddLevel).size(12).padding([5, 8]), Node::new(Role::TextField, l.text("Bouwlaaghoogte", "Level elevation"))),
    ]
    .spacing(4);
    if let Some(error) = form.error {
        let why = match error {
            LevelError::EmptyName => l.text("Geef het niveau een naam.", "Give the level a name."),
            LevelError::DuplicateName => l.text("Er is al een niveau met deze naam.", "A level with this name exists."),
            LevelError::BadElevation => l.text("De hoogte is geen getal.", "The elevation is not a number."),
        };
        let red = if p.dark { Color::from_rgb8(0xF8, 0x71, 0x71) } else { Color::from_rgb8(0xDC, 0x26, 0x26) };
        fields = fields.push(text(why).size(11).color(red).wrapping(Wrapping::WordOrGlyph));
    }
    let add = button(text(l.text("Toevoegen", "Add")).size(12)).padding([4, 12]).style(move |_, s| p.primary_button(s)).on_press(Message::AddLevel);
    let cancel = button(text(l.text("Annuleren", "Cancel")).size(12)).padding([4, 12]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::CancelLevel);
    fields = fields.push(row![named(add, Node::new(Role::Button, l.text("Bouwlaag toevoegen", "Add level"))), cancel].spacing(6));
    container(fields).padding([6, 8]).width(Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use std::path::PathBuf;

    fn simulator(app: &App) -> iced_test::Simulator<'_, Message> {
        crate::app::test_ui(app, iced::Size::new(1400.0, 900.0))
    }

    fn model(levels: &[(&str, f32)]) -> Arc<Model> {
        let mut model = Model::new(PathBuf::from("house.rvt"), "Revit", Vec::new());
        model.project.levels = levels.iter().map(|(n, z)| (n.to_string(), *z)).collect();
        Arc::new(model)
    }

    fn names(app: &App) -> Vec<&str> {
        app.document.levels().iter().map(|l| l.name.as_str()).collect()
    }

    /// Clicks `label` and hands the messages it sent to the app.
    fn click(app: &mut App, label: &str) -> Vec<Message> {
        let mut ui = simulator(app);
        ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
        let messages: Vec<Message> = ui.into_messages().collect();
        for m in messages.clone() {
            let _ = app.update(m);
        }
        messages
    }

    #[test]
    fn the_explorer_has_a_levels_tab() {
        let mut app = App::default();
        app.set_model(model(&[]));
        let sent = click(&mut app, "Levels");
        assert!(matches!(sent[..], [Message::ExplorerTab(ExplorerTab::Levels)]), "{sent:?}");
        assert!(simulator(&app).find("This model has no levels. Add one.").is_ok());
        click(&mut app, "Model");
        assert_eq!(app.explorer_tab, ExplorerTab::Model);
    }

    #[test]
    fn lists_the_models_levels_as_ifcx_levels() {
        let mut app = App::default();
        app.set_model(model(&[("00 ground floor", 0.0), ("01 first floor", 3.0)]));
        let _ = app.update(Message::ExplorerTab(ExplorerTab::Levels));
        assert_eq!(names(&app), ["00 ground floor", "01 first floor"]);
        let mut ui = simulator(&app);
        for shown in ["01 first floor", "+3.000 m", "00 ground floor", "+0.000 m", "Add level"] {
            assert!(ui.find(shown).is_ok(), "{shown}");
        }
    }

    /// The levels have their own tab: the properties pane does not list them as well.
    #[test]
    fn the_properties_pane_leaves_the_levels_to_their_tab() {
        let mut app = App::default();
        app.set_model(model(&[("00 ground floor", 0.0), ("01 first floor", 3.0)]));
        assert_eq!(app.explorer_tab, ExplorerTab::Model);
        let mut ui = simulator(&app);
        for hidden in ["01 first floor", "+3.000 m", "LEVELS"] {
            assert!(ui.find(hidden).is_err(), "{hidden}");
        }
    }

    #[test]
    fn adds_a_level_with_the_form() {
        let mut app = App::default();
        app.set_model(model(&[("Level 0", 0.0), ("Level 1", 3.0)]));
        let _ = app.update(Message::ExplorerTab(ExplorerTab::Levels));
        click(&mut app, "Add level");
        // filled in: the next name, 3 m above the highest level
        assert_eq!(app.level_form, Some(LevelForm { name: "Level 2".into(), elevation: "6.000".into(), error: None }));
        let _ = app.update(Message::LevelName("Roof".into()));
        let _ = app.update(Message::LevelElevation("7,25".into()));
        click(&mut app, "Add");
        assert_eq!(app.level_form, None);
        assert_eq!(names(&app), ["Level 0", "Level 1", "Roof"]);
        let roof = &app.document.levels()[2];
        assert!(roof.added);
        assert_eq!(roof.elevation, 7.25);
        let mut ui = simulator(&app);
        assert!(ui.find("added").is_ok() && ui.find("+7.250 m").is_ok());
    }

    #[test]
    fn a_refused_level_says_why_and_cancel_closes_the_form() {
        let mut app = App::default();
        app.set_model(model(&[("Level 0", 0.0)]));
        let _ = app.update(Message::ExplorerTab(ExplorerTab::Levels));
        let _ = app.update(Message::NewLevel("Level"));
        let _ = app.update(Message::LevelName("level 0".into()));
        let _ = app.update(Message::AddLevel);
        assert_eq!(app.level_form.as_ref().and_then(|f| f.error), Some(LevelError::DuplicateName));
        assert!(simulator(&app).find("A level with this name exists.").is_ok());
        let _ = app.update(Message::LevelName("Level 1".into()));
        let _ = app.update(Message::LevelElevation("high".into()));
        let _ = app.update(Message::AddLevel);
        assert!(simulator(&app).find("The elevation is not a number.").is_ok());
        click(&mut app, "Cancel");
        assert_eq!(app.level_form, None);
        assert_eq!(names(&app), ["Level 0"]);
    }

    #[test]
    fn only_added_levels_can_be_removed() {
        let mut app = App::default();
        app.set_model(model(&[("00", 0.0)]));
        let _ = app.update(Message::NewLevel("Level"));
        let _ = app.update(Message::AddLevel);
        let [own, added] = [0, 1].map(|i| Arc::<str>::from(app.document.levels()[i].path.as_str()));
        let _ = app.update(Message::RemoveLevel(own));
        let _ = app.update(Message::RemoveLevel(added));
        assert_eq!(names(&app), ["00"]);
    }

    #[test]
    fn added_levels_stay_when_a_model_is_added_and_go_when_another_is_opened() {
        let mut app = App::default();
        app.set_model(model(&[("00", 0.0)]));
        app.document.add_level("Roof", 9.0).unwrap();
        app.add_model(model(&[("01", 3.0)]));
        assert_eq!(names(&app), ["00", "01", "Roof"]);
        // a re-layered last model (IFCX) keeps them too
        app.replace_last_model(model(&[("01", 3.0), ("02", 6.0)]));
        assert_eq!(names(&app), ["00", "01", "02", "Roof"]);
        app.set_model(model(&[("A", 1.0)]));
        assert_eq!(names(&app), ["A"]);
    }

    #[test]
    fn saving_as_ifc_writes_the_added_levels() {
        let mut app = App::default();
        let layer = crate::model::Layer {
            name: "Plate".into(),
            positions: vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 1.0, 0.0],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        app.set_model(Arc::new(Model::new(PathBuf::from("plate.obj"), "OBJ", vec![layer])));
        app.document.add_level("Ground", 0.0).unwrap();
        app.document.add_level("Roof", 4.5).unwrap();
        let model = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&model, &app.document, "plate.ifc").unwrap();
        let s = String::from_utf8(bytes).unwrap();
        assert_eq!(s.matches("=IFCBUILDINGSTOREY(").count(), 2);
        assert!(s.contains(",'Roof',") && s.contains(",'Ground',"));
    }
}
