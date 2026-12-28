//! The explorer's tabs and its Levels tab: the levels of the project document (IfcX storeys),
//! high to low, a form to add one and a button to remove a level that was added. Floor plans and
//! sheets become further tabs.

use crate::app::{App, Message};
use crate::document::{parse_elevation, Document, LevelError};
use crate::theme::Palette;
use iced::widget::{column, container, row};
use iced::{Element, Fill};
use openaec_ui::Language;
use openaec_ui::design::widgets as w;

/// The tabs of the explorer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExplorerTab {
    /// Models, views, schedules, sheets, rooms and layers.
    #[default]
    Model,
    /// The elements of every open model in one tree.
    Elements,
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
    pub(crate) fn new_document(&mut self) {
        self.document = Document::default();
        self.level_form = None;
        self.reference_draft = None;
        self.ground_draft = None;
        self.cuts.clear();
        self.cut_epoch += 1;
        self.underlays.clear();
        self.refresh_underlays();
    }

    /// Opens the form of a new level, filled with the next free name (`word` and a number) and
    /// an elevation above the highest level.
    pub fn new_level(&mut self, word: &str) {
        let (name, elevation) = self.document.next_level(word);
        self.level_form = Some(LevelForm { name, elevation: format!("{elevation:.3}"), error: None });
    }

    /// The project zero's height above NAP typed as `text`: empty says it is not known, a number
    /// sets it; anything else is left as typed until it is a number.
    pub fn set_reference_text(&mut self, text: String) {
        match parse_elevation(&text) {
            Some(height) => {
                let _ = self.document.set_reference_height(Some(height));
            }
            None if text.trim().is_empty() => {
                let _ = self.document.set_reference_height(None);
            }
            None => {}
        }
        self.reference_draft = Some(text);
        self.modeller.touched = true;
    }

    /// The height of the ground against the zero level typed as `text`, taken as the height above
    /// NAP is. Whether it is another than it was.
    pub fn set_ground_text(&mut self, text: String) -> bool {
        let before = self.document.ground_height();
        let typed = parse_elevation(&text);
        if typed.is_some() || text.trim().is_empty() {
            let _ = self.document.set_ground_height(typed);
        }
        self.ground_draft = Some(text);
        self.modeller.touched = true;
        self.document.ground_height() != before
    }

    /// Adds the level of the form; a refusal stays in the form.
    pub fn add_level(&mut self) {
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
pub fn level_form(p: Palette, l: Language, form: &LevelForm) -> Element<'static, Message> {
    let look = p.look;
    let label = |s: &str| w::note(look, s);
    let field = |name: &str, hint: &str, value: &str, typed: fn(String) -> Message| w::text_field_named(look, name, hint, value, Some(typed), Some(Message::AddLevel), w::Density::Regular, None);
    let mut fields = column![
        label(l.text("Naam", "Name")),
        field(l.text("Naam bouwlaag", "Level name"), "", &form.name, Message::LevelName),
        label(l.text("Hoogte (m)", "Elevation (m)")),
        field(l.text("Bouwlaaghoogte", "Level elevation"), "0.000", &form.elevation, Message::LevelElevation),
    ]
    .spacing(4);
    if let Some(error) = form.error {
        let why = match error {
            LevelError::EmptyName => l.text("Geef het niveau een naam.", "Give the level a name."),
            LevelError::DuplicateName => l.text("Er is al een niveau met deze naam.", "A level with this name exists."),
            LevelError::BadElevation => l.text("De hoogte is geen getal.", "The elevation is not a number."),
        };
        fields = fields.push(w::note(look, why).color(look.color.error));
    }
    let add = w::button_named(look, l.text("Toevoegen", "Add"), l.text("Bouwlaag toevoegen", "Add level"), w::ButtonKind::Primary, w::Density::Compact, None, Some(Message::AddLevel));
    let cancel = w::button(look, l.text("Annuleren", "Cancel"), w::ButtonKind::Secondary, w::Density::Compact, None, Some(Message::CancelLevel));
    fields = fields.push(row![add, cancel].spacing(6));
    container(fields).padding([6, 8]).width(Fill).into()
}
