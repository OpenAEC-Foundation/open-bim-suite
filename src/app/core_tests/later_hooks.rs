#![allow(dead_code)]
use crate::app::{App};
use crate::model::{Drawings, Model};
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

    /// A plan that comes in with the drawings has its pile symbols tied to the piles at once, not
    /// only after the first change of the model, and that is no work to save.
    #[test]
    fn the_pile_symbols_of_drawings_that_come_in_are_tied_to_their_piles() {
        let mut app = App::default();
        let pile = Layer { name: "Structural foundations".into(), positions: vec![0.0, 0.0, -9.0, 0.25, 0.0, -9.0, 0.25, 0.25, -1.0], normals: [0.0, 0.0, 1.0].repeat(3), indices: vec![0, 1, 2], elements: vec![(21, 0, 3)],
            props: vec![(21, serde_json::json!({ "category": "Structural foundations", "family": "NL_funderingspaal", "type": "P1", "SourceDocument": "doc", "SourceElementId": "21" }).to_string())], ..Default::default() };
        let first = Arc::new(Model::new("a.rvt".into(), "Revit", vec![pile]));
        app.set_model(first.clone());
        app.document.add_level("A", 0.0).unwrap();
        let level = app.document.levels()[0].path.clone();
        let view = app.document.add_plan_of(&level, crate::document::PlanKind::StructuralUp, "Piles").unwrap();
        // a cross on the head of the pile and a square around it
        let (lo, hi, c) = (0.0, 0.25, 0.125);
        app.document.add_view_lines(&view, &[[[c - 0.25, c], [c + 0.25, c]], [[c, c - 0.25], [c, c + 0.25]], [[lo, lo], [hi, lo]], [[hi, lo], [hi, hi]], [[hi, hi], [lo, hi]], [[lo, hi], [lo, lo]], [[5.0, 5.0], [9.0, 5.0]]]);
        app.drawings_pending.insert(first.id);
        let _ = app.take_drawings(first.id, Drawings::default());
        let plan = app.document.plan(&view).unwrap();
        assert_eq!((plan.lines.len(), plan.symbols.len()), (1, 6));
        assert_eq!(plan.symbol_hits.iter().map(|h| h.element).collect::<Vec<_>>(), [21]);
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
