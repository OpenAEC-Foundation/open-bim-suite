#![allow(unused_imports)]
use suite_app::app::common::undo::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::kinds::library::buildups::BuildUpMessage;
use crate::app::kinds::library::materials::MaterialMessage;
use crate::app::kinds::modeller::base::Step;
use crate::app::kinds::library::profiles::ProfileMessage;
use crate::app::kinds::library::standards::{Field, Setting, StandardMessage};
use crate::app::{App, Message};
use bim_library::Lang;
use std::sync::Arc;

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::kinds::modeller::base::ModelTool;

    /// An app in a new model.
    fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app
    }

    /// Places a wall from `from` to `to` on the work plane, as the tool's two clicks do.
    fn place(app: &mut App, from: [f64; 2], to: [f64; 2]) {
        let shape = app.shape_for(ModelTool::Wall, glam::DVec3::new(from[0], from[1], 0.0), glam::DVec3::new(to[0], to[1], 0.0));
        app.add_element("Wall", None, shape).expect("a wall");
        // as after any message
        app.keep_model_history();
    }

    #[test]
    fn a_placed_element_is_taken_back_and_made_again() {
        let mut app = modelling();
        assert!(!app.can_undo(), "a new model has nothing to take back");
        place(&mut app, [0.0, 0.0], [4.0, 0.0]);
        place(&mut app, [4.0, 0.0], [4.0, 3.0]);
        let both = app.modeller.model.clone();
        assert!(both.len() >= 2 && app.can_undo() && !app.can_redo());
        let _ = app.update(Message::Undo);
        let one = app.modeller.model.len();
        assert!(one < both.len(), "the second wall, and the join it made, are gone");
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.is_empty() && !app.can_undo() && app.can_redo());
        let _ = app.update(Message::Redo);
        assert_eq!(app.modeller.model.len(), one);
        let _ = app.update(Message::Redo);
        assert_eq!(app.modeller.model, both, "made again as it was");
        assert!(!app.can_redo());
    }

    #[test]
    fn a_new_step_ends_what_could_be_redone() {
        let mut app = modelling();
        place(&mut app, [0.0, 0.0], [4.0, 0.0]);
        let _ = app.update(Message::Undo);
        assert!(app.can_redo());
        place(&mut app, [0.0, 2.0], [4.0, 2.0]);
        assert!(!app.can_redo());
        assert_eq!(app.modeller.model.len(), 1);
    }

    #[test]
    fn a_change_of_the_library_is_a_step_with_or_without_a_model() {
        let mut app = App::default();
        let materials = app.library.materials.len();
        // the first message of all: the history has the library as it was before it
        let _ = app.update(Message::Material(MaterialMessage::Add));
        assert_eq!(app.library.materials.len(), materials + 1);
        assert!(app.can_undo());
        // taken back: the material is gone, its editor lets go of it, and no model is shown
        // for it
        let _ = app.update(Message::Undo);
        assert_eq!((app.library.materials.len(), app.material_view.picked.clone(), app.modeller.shown, app.models.len()), (materials, None, None, 0));
        assert!(!app.can_undo() && app.can_redo());
        let _ = app.update(Message::Redo);
        assert_eq!(app.library.materials.len(), materials + 1);
        // a message that changes nothing is no step
        let _ = app.update(Message::Material(MaterialMessage::Pick("brick".into())));
        let _ = app.update(Message::Undo);
        assert!(app.library.materials.len() == materials && !app.can_undo());
    }

    #[test]
    fn typing_in_one_field_is_one_step() {
        let mut app = App::default();
        let _ = app.update(Message::Material(MaterialMessage::Pick("brick".into())));
        let was = app.library.material("brick").unwrap().clone();
        let brick = |app: &App| app.library.material("brick").unwrap().clone();
        // a name, a keystroke at a time
        for typed in ["b", "ba", "bak", "baks", "bakst", "bakste", "bakstee", "baksteen"] {
            let _ = app.update(Message::Material(MaterialMessage::Named(Lang::Nl, typed.into())));
        }
        assert_eq!(brick(&app).name(Lang::Nl), "baksteen");
        // its colour: a slider dragged and let go, then typed
        for value in [10, 60, 120] {
            let _ = app.update(Message::Material(MaterialMessage::Channel(0, value)));
        }
        let _ = app.update(Message::Material(MaterialMessage::Shown));
        let _ = app.update(Message::Material(MaterialMessage::Hex("#102030".into())));
        assert_eq!(brick(&app).colour, [16, 32, 48]);
        // one step back is the colour before the slider moved; what was being typed is
        // forgotten, so the fields show what is there
        let _ = app.update(Message::Undo);
        assert_eq!((brick(&app).colour, brick(&app).name(Lang::Nl).to_string()), (was.colour, "baksteen".to_string()));
        assert_eq!((app.material_view.hex.clone(), app.material_view.name.clone()), (None, None));
        // one more is the name before its first keystroke
        let _ = app.update(Message::Undo);
        assert_eq!(brick(&app), was);
        assert!(!app.can_undo());
        // typing after a step taken back, and in another language, are steps of their own
        let _ = app.update(Message::Material(MaterialMessage::Named(Lang::Nl, "klinker".into())));
        let _ = app.update(Message::Material(MaterialMessage::Named(Lang::En, "clinker".into())));
        let _ = app.update(Message::Undo);
        assert_eq!((brick(&app).name(Lang::Nl).to_string(), brick(&app).name(Lang::En).to_string()), ("klinker".to_string(), was.name(Lang::En).to_string()));
        let _ = app.update(Message::Undo);
        assert_eq!(brick(&app), was);
    }

    #[test]
    fn the_drawing_standard_is_taken_back_too() {
        let mut app = App::default();
        let kinds = app.standard.kinds.len();
        let _ = app.update(Message::Standard(StandardMessage::AddKind));
        assert_eq!(app.standard.kinds.len(), kinds + 1);
        let _ = app.update(Message::Undo);
        assert_eq!(app.standard.kinds.len(), kinds);
        let _ = app.update(Message::Redo);
        assert_eq!(app.standard.kinds.len(), kinds + 1);
    }

    #[test]
    fn a_library_step_between_model_steps_is_taken_back_in_its_turn() {
        let mut app = modelling();
        place(&mut app, [0.0, 0.0], [4.0, 0.0]);
        let one = app.modeller.model.clone();
        let materials = app.library.materials.len();
        let _ = app.update(Message::Material(MaterialMessage::Add));
        place(&mut app, [4.0, 0.0], [4.0, 3.0]);
        // the second wall goes first, and the library keeps its new material
        let _ = app.update(Message::Undo);
        assert_eq!((app.modeller.model.clone(), app.library.materials.len()), (one.clone(), materials + 1));
        // then the material, and the first wall stands
        let _ = app.update(Message::Undo);
        assert_eq!((app.modeller.model.clone(), app.library.materials.len()), (one, materials));
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.is_empty() && app.library.materials.len() == materials && !app.can_undo());
    }

    #[test]
    fn a_step_that_changes_nothing_is_no_step() {
        let mut app = modelling();
        place(&mut app, [0.0, 0.0], [4.0, 0.0]);
        app.show_modelled();
        app.keep_model_history();
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.is_empty(), "one step back empties the model");
    }
}
