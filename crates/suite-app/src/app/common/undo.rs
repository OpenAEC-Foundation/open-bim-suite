//! Undo and redo across what the app changes: what is shown (hide, show, layers: kept per view)
//! and the modelled elements (every step that changes the model: placing, moving, joining,
//! deleting, typing a size). Ctrl+Z takes back the last of either, in the order they were made.
//!
//! The project's library and its drawing standard are part of a step of the model: a change of a
//! type is taken back with the elements that followed it, and a change of the library or the
//! standard alone is a step too, with or without a model. Typing in one field of a Library
//! editor that takes every keystroke, or dragging its sliders, is one step; so is typing on in a
//! field of the element selected.

use crate::app::kinds::library::buildups::BuildUpMessage;
use crate::app::kinds::library::materials::MaterialMessage;
use crate::app::kinds::modeller::base::Step;
use crate::app::kinds::library::profiles::ProfileMessage;
use crate::app::kinds::library::standards::{Field, Setting, StandardMessage};
use crate::app::{App, Message, ViewField};
use bim_library::Lang;
use std::sync::Arc;

/// A field of a Library editor that changes the library or the standard at every keystroke, or
/// a slider at every move: what is typed or dragged there in one go is one step to take back.
#[derive(Debug, Clone, PartialEq)]
pub enum Typing {
    /// The scale, the cut or the depth typed for a view (its path).
    View(String, ViewField),
    /// The address of the project.
    ProjectAddress,
    /// The name of the space selected.
    SpaceName,
    /// The air the space selected needs, one way.
    SpaceAir(crate::app::kinds::modeller::spaces::AirWay),
    /// The zone or the number of people of the space selected.
    SpaceSaid(crate::app::kinds::modeller::spaces::SpaceField),
    /// The classes typed for a rule (its key) of a view template (its key).
    ViewTemplateClasses(String, String),
    /// The property typed for a rule (its key) of a view template (its key).
    ViewTemplateProperty(String, String),
    /// The colour typed for a rule (its key) of a view template (its key).
    ViewTemplateColour(String, String),
    /// The fire rating typed for an object type (its id).
    ObjectRating(String),
    /// The fire rating typed for a system type (its id).
    SystemRating(String),
    /// The fire rating typed for a linear type (its id).
    ProfileRating(String),
    /// The fire rating typed for a build-up (its id).
    BuildUpRating(String),
    /// The price typed for a material (its key).
    MaterialPrice(String),
    /// The price typed for a type (the path of its node).
    TypePrice(String),
    /// A field of the property sets of a type or a material (the path of its node).
    PropertySet(String, crate::app::kinds::library::sets::Field),
    /// The physics typed for a material (its key).
    MaterialProperty(String),
    /// The maker's data typed for a material (its key).
    MaterialMaker(String),
    /// A field of a view template (its key).
    ViewTemplate(String, crate::app::kinds::library::view_templates::Field),
    /// A field of a drawing set (its key).
    DrawingSet(String, crate::app::kinds::library::drawing_sets::Field),
    /// The name of a material (its key) in a language.
    MaterialName(String, Lang),
    /// The colour of a material: typed, or a channel at a time.
    MaterialColour(String),
    /// A field of the house style.
    House(crate::app::kinds::library::house::Typed),
    /// The grade typed for a material (its key).
    MaterialGrade(String),
    /// The scale typed from which a material's hatch is drawn (its key).
    MaterialScale(String),
    /// A part typed of the own lines of a material's hatch (its key).
    MaterialLines(String, crate::app::kinds::library::materials::HatchSide, crate::app::kinds::library::materials::LineField),
    /// The name typed for a hatch standard (its key).
    HatchStandard(String),
    /// The name of a code in a language.
    CodeName(String, Lang),
    /// A size of a connection type (its key).
    Connection(String, crate::app::kinds::library::connections::Field),
    /// A field of a service type or of a cover type (its key).
    Service(String, crate::app::kinds::library::services::Field),
    /// A field of an object (its id).
    Object(String, crate::app::kinds::library::objects::Field),
    /// The name typed for a build-up (its id).
    BuildUpName(String),
    /// The name typed for a linear type (its id).
    ProfileName(String),
    /// A field of a setting of the drawing standard, in a language.
    Standard(Setting, Field, Lang),
    /// An own line of the general notes (their view).
    GeneralNote(Arc<str>, usize),
    /// A field of the mark picked on a view.
    Mark(String, crate::app::drawings::marks::MarkPick, crate::signs::edit::Field),
    /// A field of how a view (its path) looks.
    Look(String, crate::drawing::view_look::Field),
    /// A text of a label type; its name is another with every key, so that is not kept.
    LabelType(Option<String>, crate::app::drawings::label_types::LabelTypeText),
    /// A size of the type of the dimension picked.
    DimensionSize(crate::app::drawings::view_looks::DimensionSize),
    /// Where a view of a sheet (its path, the view's place) stands: across, or up.
    Placed(String, usize, bool),
    /// The place of a figure of a dimension along its line: the view, the dimension, the figure.
    Figure(String, usize, usize),
    /// A mark of a view that follows the pointer in a drag.
    Drag(String, crate::app::drawings::marks::MarkPick),
    /// A view (its place on the sheet) dragged over a sheet.
    PlacedView(Arc<str>, usize),
    /// All that is picked on a sheet, dragged over it.
    PickedOnSheet(Arc<str>),
    /// The title of a view dragged over a sheet.
    PlacedTitle(Arc<str>, usize),
    /// A field of a sheet's title block.
    SheetField(Arc<str>, bim_library::house::Field),
    /// A row of a sheet's revisions, its date or its text.
    SheetRevision(Arc<str>, usize, bool),
    /// A field of a pile legend (its path).
    PileLegend(Arc<str>, crate::document::PileLegendField),
    /// Where the zero level lies above NAP, else (`true`) the ground against the zero level.
    Height(bool),
    /// A field of the modelled elements selected.
    Element(Vec<bim_core::ElementId>, crate::app::kinds::modeller::element_props::ElementField),
}

/// Whether `now` is `before` with one character typed or taken away: the next keystroke in a
/// field, not another value picked or put in at once.
fn one_keystroke(before: &str, now: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (before.chars().collect(), now.chars().collect());
    let same = a.iter().zip(&b).take_while(|(p, q)| p == q).count();
    let (short, long) = if a.len() < b.len() { (&a, &b) } else { (&b, &a) };
    long.len() == short.len() + 1 && short[same..] == long[same + 1..]
}

impl App {
    /// The path of the node of the type picked in the project: what a price is typed for.
    pub fn priced_type(&self) -> Option<String> {
        use bim_library::ifcx::{buildup_path, linear_type_path, system_type_path};
        let buildup = self.buildup_view.picked.as_deref().filter(|id| self.library.buildup(id).is_some()).map(buildup_path);
        let linear = || self.profile_view.picked.as_deref().filter(|id| self.library.linear_type(id).is_some()).map(linear_type_path);
        let system = || self.system_view.picked.as_deref().filter(|id| self.library.system_type(id).is_some()).map(system_type_path);
        buildup.or_else(linear).or_else(system)
    }

    /// The field `message` types into, when it is one that takes every keystroke.
    pub fn typing_of(&self, message: &Message) -> Option<Typing> {
        match message {
            Message::ReferenceHeight(_) => Some(Typing::Height(false)),
            Message::GroundHeight(_) => Some(Typing::Height(true)),
            Message::MoveTitle(sheet, i, _) => Some(Typing::PlacedTitle(sheet.clone(), *i)),
            Message::Material(MaterialMessage::Named(lang, _)) => Some(Typing::MaterialName(self.material_view.picked.clone()?, *lang)),
            Message::Material(MaterialMessage::Hex(_) | MaterialMessage::Channel(..) | MaterialMessage::Shown) => Some(Typing::MaterialColour(self.material_view.picked.clone()?)),
            Message::House(crate::app::kinds::library::house::HouseMessage::Typed(field, _, _)) => Some(Typing::House(*field)),
            Message::Material(MaterialMessage::Property(..)) => Some(Typing::MaterialProperty(self.material_view.picked.clone()?)),
            Message::Material(MaterialMessage::MakerData(..)) => Some(Typing::MaterialMaker(self.material_view.picked.clone()?)),
            Message::Material(MaterialMessage::Priced(..)) => Some(Typing::MaterialPrice(self.material_view.picked.clone()?)),
            Message::Price(crate::app::kinds::library::prices::PriceMessage::Typed(..)) => Some(Typing::TypePrice(self.priced_type()?)),
            Message::Sets(crate::app::kinds::library::sets::SetsMessage::Typed(item, field, _)) => Some(Typing::PropertySet(item.clone(), *field)),
            Message::Material(MaterialMessage::Graded(_)) => Some(Typing::MaterialGrade(self.material_view.picked.clone()?)),
            Message::Material(MaterialMessage::From(_)) => Some(Typing::MaterialScale(self.material_view.picked.clone()?)),
            Message::Material(MaterialMessage::Lines(side, field, _)) => Some(Typing::MaterialLines(self.material_view.picked.clone()?, *side, *field)),
            Message::Material(MaterialMessage::StandardNamed(_)) => Some(Typing::HatchStandard(self.library.hatch_standard()?.key.clone())),
            Message::Code(crate::app::kinds::library::codes::CodeMessage::Named(lang, _)) => Some(Typing::CodeName(self.code_view.picked.clone()?, *lang)),
            Message::Connection(crate::app::kinds::library::connections::ConnectionMessage::Typed(field, _)) => Some(Typing::Connection(self.connection_view.picked.clone()?, *field)),
            Message::ViewTemplate(crate::app::kinds::library::view_templates::ViewTemplateMessage::Classes(rule, _)) => Some(Typing::ViewTemplateClasses(self.view_template_view.picked.clone()?, rule.clone())),
            Message::ViewTemplate(crate::app::kinds::library::view_templates::ViewTemplateMessage::Property(rule, _)) => Some(Typing::ViewTemplateProperty(self.view_template_view.picked.clone()?, rule.clone())),
            Message::ViewTemplate(crate::app::kinds::library::view_templates::ViewTemplateMessage::Colour(rule, _)) => Some(Typing::ViewTemplateColour(self.view_template_view.picked.clone()?, rule.clone())),
            Message::ViewTemplate(crate::app::kinds::library::view_templates::ViewTemplateMessage::Typed(field, _)) => Some(Typing::ViewTemplate(self.view_template_view.picked.clone()?, *field)),
            Message::DrawingSet(crate::app::kinds::library::drawing_sets::DrawingSetMessage::Typed(field, _)) => Some(Typing::DrawingSet(self.drawing_set_view.picked.clone()?, field.clone())),
            Message::Service(crate::app::kinds::library::services::ServiceMessage::Typed(field @ (crate::app::kinds::library::services::Field::Cover | crate::app::kinds::library::services::Field::CoverName), _)) => Some(Typing::Service(self.service_view.cover.clone()?, *field)),
            Message::Service(crate::app::kinds::library::services::ServiceMessage::Typed(field, _)) => Some(Typing::Service(self.service_view.picked.clone()?, *field)),
            Message::Object(crate::app::kinds::library::objects::ObjectMessage::FireRating(_)) => Some(Typing::ObjectRating(self.object_view.picked.clone()?)),
            Message::Object(crate::app::kinds::library::objects::ObjectMessage::Typed(field, _)) => Some(Typing::Object(self.object_view.picked.clone()?, *field)),
            Message::BuildUp(BuildUpMessage::FireRating(_)) => Some(Typing::BuildUpRating(self.buildup_view.picked.clone()?)),
            Message::BuildUp(BuildUpMessage::Named(_)) => Some(Typing::BuildUpName(self.buildup_view.picked.clone()?)),
            Message::SystemType(crate::app::kinds::library::systems::SystemMessage::FireRating(_)) => Some(Typing::SystemRating(self.system_view.picked.clone()?)),
            Message::Profile(ProfileMessage::FireRating(_)) => Some(Typing::ProfileRating(self.profile_view.picked.clone()?)),
            Message::Profile(ProfileMessage::Named(_)) => Some(Typing::ProfileName(self.profile_view.picked.clone()?)),
            Message::ViewField(field @ (ViewField::Name | ViewField::Scale | ViewField::Cut | ViewField::Depth), _) | Message::ViewTyping(field, _) => Some(Typing::View(self.properties_view()?, *field)),
            Message::ViewLook(view, field, _) => Some(Typing::Look(view.to_string(), field.clone())),
            Message::EditLabelType(name, crate::app::drawings::label_types::LabelTypeChange::Typed(what, _)) => {
                Some(Typing::LabelType((*what != crate::app::drawings::label_types::LabelTypeText::Name).then(|| name.clone()), *what))
            }
            Message::DimensionSize(size, _) => Some(Typing::DimensionSize(*size)),
            Message::FigureShift(view, k, figure, _) => Some(Typing::Figure(view.to_string(), *k, *figure)),
            Message::PlacedTyped(sheet, k, up, _) => Some(Typing::Placed(sheet.to_string(), *k, *up)),
            Message::TypeMark(field, _) => Some(Typing::Mark(self.shown_view()?.to_string(), self.mark_pick?, *field)),
            Message::MoveNote(view, k, _) => Some(Typing::Drag(view.to_string(), crate::app::drawings::marks::MarkPick::Note(*k))),
            Message::CropPlan(view, Some(_)) => Some(Typing::Drag(view.to_string(), crate::app::drawings::marks::MarkPick::Crop)),
            Message::DragOnSheet(sheet, i, _) => Some(Typing::PlacedView(sheet.clone(), *i)),
            Message::ShiftPicked(sheet, _, true) => Some(Typing::PickedOnSheet(sheet.clone())),
            Message::ProjectAddress(_) => Some(Typing::ProjectAddress),
            Message::SpaceName(_) => Some(Typing::SpaceName),
            Message::SpaceAir(way, _) => Some(Typing::SpaceAir(*way)),
            Message::SpaceSaid(field, _) => Some(Typing::SpaceSaid(*field)),
            Message::SheetField(sheet, field, _) => Some(Typing::SheetField(sheet.clone(), *field)),
            Message::SheetRevision(sheet, row, date, _) => Some(Typing::SheetRevision(sheet.clone(), *row, *date)),
            Message::PileLegendField(path, field, _) if *field != crate::document::PileLegendField::Layout => Some(Typing::PileLegend(path.clone(), field.clone())),
            Message::GeneralNote(view, k, _) => Some(Typing::GeneralNote(view.clone(), *k)),
            Message::ElementField(field, _) | Message::ElementTyping(field, _) => Some(Typing::Element(self.selected_modelled(), *field)),
            Message::Standard(StandardMessage::Typed(field, _, lang)) => Some(Typing::Standard(self.standard_view.picked.clone()?, *field, *lang)),
            _ => None,
        }
    }

    /// Before a message is handled: a value of an element that is not the next keystroke of the
    /// one typed there is a step of its own (another choice picked, a value typed anew).
    pub fn look_at_typing(&mut self, message: &Message) {
        // pressing on a view of a sheet begins a drag: a step of its own, also of the same view
        if matches!(message, Message::PickOnSheet(_) | Message::PickAllOnSheet(_)) {
            self.last_typing = None;
        }
        if let Message::ElementField(field, typed) | Message::ElementTyping(field, typed) = message {
            let on = self.modeller.typing.as_ref().is_some_and(|(_, f, before)| f == field && one_keystroke(before, typed));
            if !on {
                self.last_typing = None;
            }
        }
    }

    /// What is typed or dragged next is a step of its own.
    pub fn end_typing(&mut self) {
        self.last_typing = None;
    }

    /// Before a message is handled: when the history has not looked at the library and the
    /// drawing standard yet (at the start, or in a project just begun), it notes how they are,
    /// so the first change of them is a step too.
    pub fn look_at_setup(&mut self) {
        let base = &mut self.modeller.base;
        if base.library.is_none() {
            base.library = Some(Arc::new(self.library.clone()));
        }
        if base.standard.is_none() {
            base.standard = Some(Arc::new(self.standard.clone()));
        }
        if base.house.is_none() {
            base.house = Some(Arc::new(self.house.clone()));
        }
        if base.annotations.is_none() {
            base.annotations = Some(Arc::new(self.document.annotations()));
        }
        if base.sheets.is_none() {
            base.sheets = Some(Arc::new(self.document.sheets().to_vec()));
        }
    }

    /// Whether the project's library or its drawing standard is no longer as the history last
    /// saw it.
    pub(crate) fn setup_changed(&mut self) -> bool {
        self.look_at_setup();
        let base = &self.modeller.base;
        base.library.as_deref() != Some(&self.library) || base.standard.as_deref() != Some(&self.standard) || base.house.as_deref() != Some(&self.house) || !base.annotations.as_deref().is_some_and(|a| self.document.annotations_are(a)) || !base.sheets.as_deref().is_some_and(|s| self.document.sheets_are(s))
            || (self.fm.touched && *base.fm.0 != self.fm.register)
            || (self.placing && base.places.as_deref() != Some(&self.places()))
    }

    /// The id of a type that follows the general library but is not as the general library has it
    /// (it was edited here), when there is one.
    pub fn edited_linked_type(&self) -> Option<String> {
        self.library.links.iter().filter(|k| !k.broken).find(|k| self.library.fingerprint(k.kind, &k.id).is_some_and(|now| now != k.state)).map(|k| k.id.clone())
    }

    /// A move being made in edit mode or with a grip: the model changes at every move of the
    /// cursor, and is one step once it is put down.
    pub fn moving(&self) -> bool {
        self.modeller.edit.as_ref().is_some_and(|e| e.grab.is_some()) || self.modeller.grab.is_some() || self.modeller.grid_drag.is_some() || self.modeller.grid_edit.is_some()
    }

    /// The field of the open sketch `message` types into.
    pub fn sketch_field(&self, message: &Message) -> Option<crate::app::kinds::modeller::sketch::SketchField> {
        use crate::app::kinds::modeller::sketch::SurfaceAction;
        let sketch = self.modeller.sketch.as_ref()?;
        let field = match message {
            Message::SurfaceEdit(SurfaceAction::Value(field, _)) => *field,
            Message::SketchSlope(_) => usize::MAX,
            _ => return None,
        };
        Some((field, sketch.picked, sketch.active()))
    }

    /// After any message: when the modelled elements, the library or the drawing standard
    /// changed, the project as it was goes into the history, as one step to take back.
    pub fn keep_model_history(&mut self) {
        if self.moving() {
            return;
        }
        // a variant's own file is looked at: what changed in it is taken back
        if self.modeller.options_ui.composed {
            let base = &self.modeller.base;
            if self.modeller.model != *base.model || self.document.levels() != base.levels.as_slice() {
                let base = base.clone();
                self.restore_modelled(base);
                self.refuse_view_only();
            }
            self.modeller.touched = false;
            return;
        }
        let typing = self.step_typing.take();
        self.look_at_setup();
        let setup_changed = self.setup_changed();
        // a type that follows the general library is changed there, not here: a step that changed
        // one is taken back at once, with the elements that followed it, and the status says why
        if setup_changed && self.edited_linked_type().is_some() {
            let base = self.modeller.base.clone();
            self.restore_modelled(base);
            self.status = crate::app::Status::Error(crate::app::generated_language().text("Dit type is gekoppeld aan de algemene bibliotheek en volgt die: verbreek de koppeling om het te wijzigen.", "This type is linked to the general library and follows it: break the link to change it.").to_string());
            return;
        }
        // a line drawn on a view, moved or removed: a step as a change of the model is
        let drawn_changed = !self.document.drawn_is(&self.modeller.base.drawn)
            || self.document.dimensions_3d != self.modeller.base.dimensions_3d;
        if !self.modeller.touched && !setup_changed && !drawn_changed && self.modeller.drawing_sets_there == self.modeller.base.drawing_sets {
            // the levels changed without the model (a level of the form, a file added): no step,
            // and what later steps are measured against has them
            if self.document.levels() != self.modeller.base.levels.as_slice() {
                self.modeller.base.levels = Arc::new(self.document.levels().to_vec());
            }
            // (so do the heights an opened file says)
            self.modeller.base.heights = self.document.heights();
            self.placing = false;
            return;
        }
        self.modeller.touched = false;
        let base = &self.modeller.base;
        let model_same = self.modeller.model == *base.model;
        let options_same = self.modeller.options == *base.options;
        if model_same && self.modeller.mesh_changes == base.mesh_changes && options_same && self.modeller.rooms == *base.rooms && self.modeller.drawing_sets_there == base.drawing_sets && self.modeller.taken == base.taken && self.modeller.project_file == base.project_file && self.document.levels() == base.levels.as_slice() && self.document.heights() == base.heights && !setup_changed && !drawn_changed {
            return;
        }
        // (a step that left the elements as they were shares them with the step before)
        let model = if model_same { base.model.clone() } else { Arc::new(self.modeller.model.clone()) };
        let now = self.modelled_step_of(model);
        let before = std::mem::replace(&mut self.modeller.base, now);
        self.fm.touched = false;
        self.placing = false;
        // typing on in the field the last step was typed in is that step: what is kept to go
        // back to is the project before its first keystroke
        if typing.is_some() && typing == self.last_typing {
            return;
        }
        self.modeller.history.record(before);
        self.note_step(true);
        self.last_typing = typing;
    }

    /// The modelled project as it is now: its elements, the walls taken over from opened files,
    /// the document it became, and its library and drawing standard.
    pub(crate) fn modelled_step(&self) -> Step {
        self.modelled_step_of(Arc::new(self.modeller.model.clone()))
    }

    /// The modelled project as it is now, its elements being `model`.
    pub(crate) fn modelled_step_of(&self, model: Arc<bim_core::Model>) -> Step {
        // what did not change since the last step is shared with it: a step costs what it changed
        fn kept<T: Clone + PartialEq>(before: &Option<Arc<T>>, now: &T) -> Option<Arc<T>> {
            Some(before.as_ref().filter(|b| ***b == *now).cloned().unwrap_or_else(|| Arc::new(now.clone())))
        }
        let base = &self.modeller.base;
        Step {
            model,
            taken: self.modeller.taken.clone(),
            mesh_changes: self.modeller.mesh_changes.clone(),
            project_file: self.modeller.project_file.clone(),
            levels: if self.document.levels() == base.levels.as_slice() { base.levels.clone() } else { Arc::new(self.document.levels().to_vec()) },
            heights: self.document.heights(),
            library: kept(&base.library, &self.library),
            standard: kept(&base.standard, &self.standard),
            house: kept(&base.house, &self.house),
            annotations: Some(match &self.modeller.base.annotations {
                Some(kept) if self.document.annotations_are(kept) => kept.clone(),
                _ => Arc::new(self.document.annotations()),
            }),
            sheets: Some(match &self.modeller.base.sheets {
                Some(kept) if kept.as_slice() == self.document.sheets() => kept.clone(),
                _ => Arc::new(self.document.sheets().to_vec()),
            }),
            dimensions_3d: self.document.dimensions_3d.clone(),
            drawn: if self.document.drawn_is(&self.modeller.base.drawn) { self.modeller.base.drawn.clone() } else { Arc::new(self.document.drawn()) },
            options: if self.modeller.options == *self.modeller.base.options { self.modeller.base.options.clone() } else { Arc::new(self.modeller.options.clone()) },
            drawing_sets: self.modeller.drawing_sets_there.clone(),
            fm: if self.fm.touched && *base.fm.0 != self.fm.register { crate::app::kinds::fm::KeptRegister(Arc::new(self.fm.register.clone())) } else { base.fm.clone() },
            places: if self.placing { Some(Arc::new(self.places())) } else { base.places.clone() },
            rooms: if self.modeller.rooms == *base.rooms { base.rooms.clone() } else { Arc::new(self.modeller.rooms.clone()) },
        }
    }

    /// A step went into a history (`modelled`: the model's, else the view's): it is the next to
    /// take back, and what was undone before can no longer be redone.
    pub fn note_step(&mut self, modelled: bool) {
        self.undo_trail.push(modelled);
        self.redo_trail.clear();
        // (typing after another step is a step of its own)
        self.last_typing = None;
        if modelled {
            self.history.clear_redo();
        } else {
            self.modeller.history.clear_redo();
        }
    }

    /// Where the history of the model is, for [`Self::one_step_since`].
    pub fn step_mark(&self) -> (usize, usize) {
        (self.modeller.history.steps(), self.undo_trail.len())
    }

    /// What went into the history of the model since `mark` is one step to take back, however
    /// many it was made in.
    pub fn one_step_since(&mut self, mark: (usize, usize)) {
        if self.modeller.history.steps() > mark.0 + 1 {
            if let Some(before) = self.cut_steps(mark) {
                self.modeller.history.record(before);
                self.undo_trail.push(true);
                self.last_typing = None;
            }
        }
    }

    /// Puts the modelled project back as it was at `mark`, as if nothing happened since.
    pub fn back_to(&mut self, mark: (usize, usize)) {
        // (what is not in the history yet was changed too)
        self.keep_model_history();
        if let Some(before) = self.cut_steps(mark) {
            self.restore_modelled(before);
        }
    }

    /// Takes the steps of the model since `mark` out of the history; gives how it was before them.
    fn cut_steps(&mut self, (steps, trail): (usize, usize)) -> Option<Step> {
        let before = self.modeller.history.cut(steps)?;
        let since = self.undo_trail.split_off(trail.min(self.undo_trail.len()));
        self.undo_trail.extend(since.into_iter().filter(|modelled| !modelled));
        Some(before)
    }

    /// What was made again of the modelled elements to show them (their labels, what a schedule
    /// lists) belongs to the step that changed them: it is none of its own.
    pub fn settle_shown(&mut self) {
        self.modeller.base = self.modelled_step();
        self.modeller.touched = false;
    }

    /// The model as it is now is what later changes are measured against, with nothing to take
    /// back: after a file gave its elements.
    pub fn settle_modelled(&mut self) {
        self.modeller.base = self.modelled_step();
        self.modeller.history.clear();
        self.modeller.touched = false;
        self.fm.touched = false;
        self.placing = false;
        self.modeller.saved = Some(self.modeller.base.clone());
    }

    /// Whether the project is only opened files: nothing modelled in it, no project file of its
    /// own, and no change to save.
    pub(crate) fn only_opened(&self) -> bool {
        let m = &self.modeller;
        m.model.is_empty() && m.taken.is_empty() && m.mesh_changes.is_empty() && m.project_file.is_none() && !self.unsaved()
    }

    /// What a file opened beside the others brought (its levels) is loaded, not changed: later
    /// changes are measured against the project with it.
    pub(crate) fn settle_opened(&mut self) {
        self.modeller.base = self.modelled_step();
        self.fm.touched = false;
        self.placing = false;
        self.modeller.saved = Some(self.modeller.base.clone());
    }

    /// The drawings of an opened file came in, some time after the file showed: they are of the file
    /// and no change to take back or to save, and going back to before a change made meanwhile
    /// keeps them. `before`: the project before they came, and whether it had changes to save.
    pub fn settle_drawings(&mut self, (before, unsaved): (Step, bool)) {
        // each view as it is now, but one changed since the step as it was then
        fn views<T: PartialEq + Clone>(step: &[T], before: &[T], now: &[T], path: impl Fn(&T) -> &str) -> Vec<T> {
            let of = |all: &[T], view: &T| all.iter().find(|v| path(v) == path(view)).cloned();
            let kept = now.iter().filter_map(|view| match (of(before, view), of(step, view)) {
                (Some(was), then) if Some(&was) != then.as_ref() => then,
                _ => Some(view.clone()),
            });
            kept.chain(step.iter().filter(|view| of(now, view).is_none()).cloned()).collect()
        }
        let now = self.modelled_step();
        let there = |step: &mut Step| {
            step.drawn = if step.drawn == before.drawn { now.drawn.clone() } else { Arc::new(views(&step.drawn, &before.drawn, &now.drawn, |v| &v.0)) };
            if step.annotations == before.annotations {
                step.annotations = now.annotations.clone();
            } else if let (Some(then), Some(was), Some(is)) = (&mut step.annotations, &before.annotations, &now.annotations) {
                let merged = views(&then.views, &was.views, &is.views, |v| &v.path);
                Arc::make_mut(then).views = merged;
            }
            if step.sheets == before.sheets {
                step.sheets = now.sheets.clone();
            }
            if step.levels == before.levels {
                step.levels = now.levels.clone();
            }
            if step.heights == before.heights {
                step.heights = now.heights;
            }
        };
        self.modeller.history.each_mut().for_each(there);
        self.modeller.saved.as_mut().map(there);
        self.modeller.base = now;
        if !unsaved {
            self.modeller.saved = Some(self.modeller.base.clone());
        }
    }

    /// The project as it is just before the drawings of a file come in, for
    /// [`App::settle_drawings`].
    pub fn before_drawings(&mut self) -> (Step, bool) {
        self.look_at_setup();
        (self.modelled_step(), self.unsaved())
    }

    /// The register of a project file just opened: what later changes are measured against has it.
    pub(crate) fn settle_register(&mut self, register: crate::app::kinds::fm::Register) {
        self.fm.register = register;
        self.fm.touched = false;
        let kept = crate::app::kinds::fm::KeptRegister(Arc::new(self.fm.register.clone()));
        self.modeller.base.fm = kept.clone();
        if let Some(saved) = &mut self.modeller.saved {
            saved.fm = kept;
        }
    }

    /// The project shown is a variant's own file, put together from the files of its project: it
    /// is looked at, so a change is refused, said in the status bar and in the right pane. Whether
    /// that is so.
    pub fn refuse_view_only(&mut self) -> bool {
        if !self.modeller.options_ui.composed {
            return false;
        }
        let refusal = bim_core::options::OptionsRefusal::ViewOnly;
        self.modeller.options_ui.refusal = Some(refusal);
        self.status = crate::app::Status::Error(refusal.reason().to_string());
        true
    }

    /// A grid line drawn, as the Grid tool draws one: a change to save.
    pub fn modeller_insert_grid_for_test(&mut self) {
        let n = self.modeller.model.grids().len();
        let grid = bim_core::GridDef { name: format!("T{n}"), start: glam::DVec2::new(n as f64, 0.0), end: glam::DVec2::new(n as f64, 5.0), z_offsets: [0.; 2], locked: false, rise: 0.0, bare: [false; 2] };
        let _ = self.modeller.model.insert_grid(grid);
    }

    pub fn saved_to_for_test(&mut self, path: &std::path::Path) {
        self.saved_to(path);
    }

    /// Keep a consistent view of this revision without copying the scene's geometry.
    pub fn recovery_snapshot(&self) -> Option<impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static> {
        if !self.unsaved() {
            return None;
        }
        let model = self.model.clone()?;
        let document = self.document_now();
        let opened = self.opened_file();
        Some(move || {
            // with what others wrote in the file it came from, as a save has it
            let from = opened.lock().unwrap_or_else(|e| e.into_inner()).clone();
            match crate::export::ifcx_keep::bytes(from.as_ref(), model.clone(), document.clone(), "recovery.ifcx") {
                Ok((bytes, _)) => Ok(bytes),
                Err(_) => crate::export::to_bytes(&model, &document, "recovery.ifcx"),
            }
        })
    }

    /// Whether the modelled project has changes that were not saved: closing it would lose them.
    /// A project never saved, opened or made new has them when it holds anything modelled.
    pub fn unsaved(&self) -> bool {
        match &self.modeller.saved {
            Some(saved) => {
                let mut now = self.modelled_step();
                // where the models stand is kept in a project file only: with none, a model moved
                // to look at it is nothing to save
                if !matches!(self.save_target, Some(crate::app::SaveTarget::Project(_))) {
                    now.places = saved.places.clone();
                }
                *saved != now
            }
            None => !self.modeller.model.is_empty() || !self.modeller.taken.is_empty() || !self.modeller.mesh_changes.is_empty(),
        }
    }

    /// The project was written to `path`: when that keeps the modelled project (its IFCX file or
    /// a project file), it is saved as it is now.
    pub fn saved_to(&mut self, path: &std::path::Path) {
        for entry in self.models.iter_mut().filter(|entry| entry.model.path == path) {
            entry.file_is_read();
        }
        // (what shows may be put together of several, or stand elsewhere than its file says)
        if let Some(shown) = self.model.as_ref().filter(|_| !self.models.is_empty()) {
            shown.file_size.set(self.models.iter().map(|entry| entry.model.file_size.get()).sum());
        }
        let ifcx = crate::loaders::has_extension(path, &["ifcx"]);
        if ifcx || crate::app::project_file::Project::peek(path).is_some() {
            let mut now = self.modelled_step();
            if ifcx {
                // the sensors go into a project file only: those not saved there are still to save
                now.fm = self.modeller.saved.as_ref().map(|saved| saved.fm.clone()).unwrap_or_default();
            }
            self.modeller.saved = Some(now);
        }
    }

    pub fn can_undo(&self) -> bool {
        if let Some(sketch) = &self.modeller.sketch { return self.modeller.sketch_steps.can_undo(sketch); }
        let view = self.history.can_undo();
        let model = self.modeller.history.can_undo();
        if self.annotates { return view || model; }
        view && (!model || self.undo_trail.last() != Some(&true))
    }

    pub fn can_redo(&self) -> bool {
        if let Some(sketch) = &self.modeller.sketch { return self.modeller.sketch_steps.can_redo(sketch); }
        let view = self.history.can_redo();
        let model = self.modeller.history.can_redo();
        if self.annotates { return view || model; }
        view && (!model || self.redo_trail.last() != Some(&true))
    }

    /// Which history the next step comes from: the one `trail` names last that still has a step
    /// (a view's history is parked with its tab, so the trail can name steps that are away),
    /// else whichever has one.
    pub(crate) fn next_step(trail: &mut Vec<bool>, view: bool, modelled: bool) -> Option<bool> {
        while let Some(of_model) = trail.pop() {
            if if of_model { modelled } else { view } {
                return Some(of_model);
            }
        }
        match (view, modelled) {
            (true, _) => Some(false),
            (false, true) => Some(true),
            (false, false) => None,
        }
    }

    /// Shows the modelled project as `step` has it, out of edit mode and with no step begun: its
    /// elements, and of the opened files the walls that were not taken over yet.
    pub(crate) fn restore_modelled(&mut self, step: Step) {
        // the library and the drawing standard as they stood: a type is taken back with the
        // elements that followed it
        let mut setup = false;
        if let Some(library) = step.library.as_ref().filter(|library| ***library != self.library) {
            self.library = (**library).clone();
            setup = true;
        }
        if let Some(standard) = step.standard.as_ref().filter(|standard| ***standard != self.standard) {
            self.standard = (**standard).clone();
            setup = true;
        }
        if let Some(house) = step.house.as_ref().filter(|house| ***house != self.house) {
            self.house = (**house).clone();
            self.house_view = crate::app::kinds::library::house::HouseView { sheet: self.house_view.sheet.take(), row: self.house_view.row, ..Default::default() };
        }
        if setup {
            self.settle_library_editors();
        }
        self.last_typing = None;
        self.modeller.model = (*step.model).clone();
        // the options as they stood, with what that step left out of the model; a new element
        // after it is one from its last id on
        self.modeller.options = (*step.options).clone();
        self.modeller.options_seen = self.modeller.options.all(&self.modeller.model).map(|e| e.id.0).max().unwrap_or(0);
        self.modeller.project_file = step.project_file.clone();
        self.modeller.rooms = (*step.rooms).clone();
        (self.modeller.space_typing, self.modeller.air_typing, self.modeller.zone_typing) = (None, None, None);
        // the levels as they stood: a level's move is taken back with what it moved
        if self.document.levels() != step.levels.as_slice() {
            self.document.set_levels(step.levels.to_vec());
        }
        if self.document.heights() != step.heights {
            self.document.set_heights(step.heights);
            (self.reference_draft, self.ground_draft) = (None, None);
        }
        self.document.dimensions_3d = step.dimensions_3d.clone();
        // the drawing sets that were there, before the sheets that show their views: one made since
        // goes, one taken back comes again
        self.restore_drawing_sets(&step.drawing_sets);
        // the views there were: one made since goes, one removed comes again. The 3D view shown is
        // kept as it stands now, for when it is put again
        if let Some(path) = self.active_plan.clone().filter(|path| self.document.view_3d(path).is_some()) {
            let slot = self.view_slot();
            self.keep_view_3d(&path, &slot);
        }
        let views = step.annotations.as_ref().is_some_and(|then| self.document.set_views_there(then));
        if views {
            self.cut_epoch += 1;
        }
        // the sheets as they stood, before what is on their views: a drawing's views come and go
        // with its sheet
        let sheets = step.sheets.as_ref().filter(|then| !self.document.sheets_are(then) || self.document.sheets_lack(then)).cloned();
        if let Some(then) = &sheets {
            self.document.set_sheets(then);
            self.cut_epoch += 1;
        }
        // what was drawn on the views as it stood
        if !self.document.drawn_is(&step.drawn) {
            let ranges = |app: &Self| app.document.plans().iter().map(|p| (p.path.clone(), p.cut, p.depth, p.scale, p.drawing.clone())).collect::<Vec<_>>();
            let before = ranges(self);
            self.document.set_drawn(&step.drawn);
            self.view_typing = None;
            // a plan cut at another height or of another kind shows another part of the model, and
            // one at another scale may draw it otherwise
            for (path, ..) in ranges(self).into_iter().filter(|now| !before.contains(now)) {
                self.view_changed(&path);
            }
            self.mark_pick = None;
            self.more_marks.clear();
            self.boxed_marks.clear();
        }
        // the marks and types as they stood: a type is taken back with the marks that followed it
        if let Some(then) = step.annotations.as_ref().filter(|then| !self.document.annotations_are(then)) {
            let cropped: Vec<String> = then.views.iter().filter(|v| self.document.view_marks(&v.path).is_some_and(|(_, crop)| crop != v.crop)).map(|v| v.path.clone()).collect();
            let followed: Vec<(String, Option<String>)> = then.views.iter().map(|v| (v.path.clone(), self.view_template_of(&v.path).map(str::to_string))).collect();
            // what is cut is drawn otherwise in a view whose look or colour scheme goes back
            const DRAWN_BY: [&str; 5] = ["phase", "drawingStyle", crate::drawing::view_look::CLASSES, "colourScheme", "colour_legend"];
            let shown = |app: &Self, view: &str| DRAWN_BY.map(|key| app.document.view_presentation(view)[key].clone());
            let looked: Vec<_> = then.views.iter().map(|v| (v.path.clone(), shown(self, &v.path))).collect();
            self.document.set_annotations(then);
            for (view, before) in looked {
                if shown(self, &view) != before {
                    self.cut_again(&view);
                }
            }
            // a view that follows another template again shows other things
            for (view, before) in followed {
                if self.view_template_of(&view) != before.as_deref() {
                    self.refresh_discipline(&view);
                }
            }
            // a view cropped otherwise shows more or less of the model
            if !cropped.is_empty() {
                self.tag_plans();
            }
            for view in &cropped {
                self.fit_plan_section(view);
            }
            self.mark_pick = self.mark_pick.filter(|m| self.mark_stands(*m));
            self.modeller.mark_typed = None;
        }
        // the tab of a sheet that is gone closes, and of a view
        if sheets.is_some() || views {
            let gone: Vec<_> = self.open_plans.iter().filter(|v| self.document.view_name(&v.path).is_none() && self.document.view_3d(&v.path).is_none()).map(|v| v.path.to_string()).collect();
            for view in gone {
                self.close_plan(&view);
            }
            let gone: Vec<String> = self.open_doc_sheets.iter().filter(|s| self.document.sheet(s).is_none()).cloned().collect();
            for sheet in gone {
                self.close_doc_sheet(&sheet);
            }
            self.pick_on_sheet(None);
            if let Some(sheet) = self.active_doc_sheet.clone() {
                self.cut_placed_plans(&sheet);
            }
        }
        self.show_file_edits(step.taken.clone(), step.mesh_changes.clone());
        // where the models stood, when this step is about that
        let stood = step.places.clone().filter(|then| self.modeller.base.places.as_ref() != Some(then));
        let moved = stood.is_some_and(|then| self.take_places(&then));
        self.modeller.base = step;
        self.modeller.rebar_edit = None;
        self.modeller.edit = None;
        self.modeller.points.clear();
        self.modeller.aim = None;
        self.modeller.typing = None;
        // what was typed for the line under way goes with it, or the next one begun would have it
        self.modeller.length_typed.clear();
        self.modeller.axis_hold = None;
        // and so does a move or a copy of what is no longer there
        let model = &self.modeller.model;
        if self.modeller.transform.as_ref().is_some_and(|t| t.elements.iter().any(|id| model.get(*id).is_none())) {
            self.modeller.transform = None;
        }
        // (a project with no model, in Library, gets none shown by a step taken back)
        if self.modeller.shown.is_some() || !self.modeller.model.is_empty() {
            self.show_modelled();
        } else {
            if moved {
                let tab = self.side_tab;
                self.replace_models();
                self.side_tab = tab;
            }
            self.list_own_schedules();
        }
        // what follows the model by itself (the dimensions of a drawing, the labels of a plan) was
        // made again from it and may differ a hair from what the step kept: that is no change of
        // the user's, and would be a step that ends what can be redone
        if !self.modeller.base.annotations.as_deref().is_some_and(|a| self.document.annotations_are(a)) {
            self.modeller.base.annotations = Some(Arc::new(self.document.annotations()));
        }
        if self.modeller.base.sheets.as_deref().is_none_or(|s| s.as_slice() != self.document.sheets()) {
            self.modeller.base.sheets = Some(Arc::new(self.document.sheets().to_vec()));
        }
        if !self.document.drawn_is(&self.modeller.base.drawn) {
            self.modeller.base.drawn = Arc::new(self.document.drawn());
        }
        self.modeller.touched = false;
        // the sensors and their readings as they stood, and the model in their colours
        if *self.modeller.base.fm.0 != self.fm.register {
            self.fm.register = (*self.modeller.base.fm.0).clone();
            self.fm.picked = self.fm.picked.filter(|k| *k < self.fm.register.sensors.len());
            self.fm.note = None;
            if self.fm.shown.is_some() {
                self.update_units();
            }
        }
        self.fm.touched = false;
        self.placing = false;
    }

    /// Takes back the last step.
    pub fn undo_step(&mut self) {
        // while a sketch is open its own steps are taken back, not those of the model under it
        if let Some(sketch) = &mut self.modeller.sketch { return self.modeller.sketch_steps.undo(sketch); }
        // a move under way is dropped first: the model is then as its last step left it
        if self.moving() || !self.can_undo() { return; }
        match Self::next_step(&mut self.undo_trail, self.history.can_undo(), self.modeller.history.can_undo()) {
            Some(true) => {
                if let Some(model) = self.modeller.history.undo(self.modeller.base.clone()) {
                    self.restore_modelled(model);
                    self.redo_trail.push(true);
                }
            }
            Some(false) => {
                if let Some(state) = self.history.undo(self.view_state()) {
                    self.restore_view_state(state);
                    self.redo_trail.push(false);
                }
            }
            None => {}
        }
    }

    /// Makes the step taken back last again.
    pub fn redo_step(&mut self) {
        if let Some(sketch) = &mut self.modeller.sketch { return self.modeller.sketch_steps.redo(sketch); }
        if self.moving() || !self.can_redo() { return; }
        match Self::next_step(&mut self.redo_trail, self.history.can_redo(), self.modeller.history.can_redo()) {
            Some(true) => {
                if let Some(model) = self.modeller.history.redo(self.modeller.base.clone()) {
                    self.restore_modelled(model);
                    self.undo_trail.push(true);
                }
            }
            Some(false) => {
                if let Some(state) = self.history.redo(self.view_state()) {
                    self.restore_view_state(state);
                    self.undo_trail.push(false);
                }
            }
            None => {}
        }
    }
}
