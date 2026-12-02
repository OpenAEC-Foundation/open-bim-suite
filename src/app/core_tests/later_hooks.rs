#![allow(unused_imports, dead_code)]
use suite_app::app::common::later::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::model::{Drawings, Model};
use iced::Task;
use std::sync::Arc;

pub mod tests {
    use super::*;
    use crate::model::{Later, Layer, Sheet};

    fn model(name: &str) -> Model {
        let layer = Layer { name: "Walls".into(), positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0], indices: vec![0, 1, 2], elements: vec![(1, 0, 3)], ..Default::default() };
        let mut model = Model::new(std::path::PathBuf::from(name), "Revit", vec![layer]);
        model.project.later = Later::new(|| Drawings { sheets: vec![Sheet::new("A1".into(), "Plan".into(), None, Vec::new())], ..Default::default() });
        model
    }

    /// The model shows without its sheets; they come in when they are read, and the model on
    /// screen stays the one it was (its id: nothing is uploaded again).
    #[test]
    fn drawings_come_in_after_the_model_shows() {
        let mut app = App::default();
        let first = Arc::new(model("a.rvt"));
        app.set_model(first.clone());
        // the task that reads them is not run here: its work is done by hand
        let _ = app.read_drawings(&first);
        assert!(app.reads_drawings(&first));
        assert!(app.sheets().is_empty());
        let read = model("a.rvt").project.later.take().expect("work left for later")();
        let _ = app.take_drawings(first.id, read);
        assert!(!app.reads_drawings(&first));
        assert_eq!(app.sheets().len(), 1);
        assert_eq!(app.model.as_ref().map(|m| m.id), Some(first.id));
    }

    /// With a second model beside it, the sheets land in the scene of both.
    #[test]
    fn drawings_of_one_of_two_models_come_into_the_scene() {
        let mut app = App::default();
        let (a, b) = (Arc::new(model("a.rvt")), Arc::new(model("b.rvt")));
        let work = b.project.later.take().expect("work left for later");
        app.set_model(a);
        app.add_model(b.clone());
        let shown = app.model.as_ref().map(|m| m.id);
        app.drawings_pending.insert(b.id);
        let _ = app.take_drawings(b.id, work());
        assert_eq!(app.sheets().len(), 1);
        assert_eq!(app.model.as_ref().map(|m| m.id), shown);
    }

}
