#![allow(dead_code)]
use crate::app::{App, Message, Status};
use std::sync::Arc;

pub mod tests {
    use super::*;
    use crate::model::{Layer, Model};
    use std::path::PathBuf;

    /// A room of 8 x 5 m with levels at 0 and 3; the path of the upper level.
    fn room() -> (App, Arc<str>) {
        let positions = vec![0.,0.,0., 8.,0.,0., 8.,5.,0., 0.,5.,0., 0.,0.,3., 8.,0.,3., 8.,5.,3., 0.,5.,3.];
        let indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let layer = Layer { name: "Walls".into(), positions, indices, ..Layer::default() };
        let mut model = Model::new(PathBuf::from("room.rvt"), "Revit", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        let mut app = App::default();
        app.set_model(Arc::new(model));
        let upper = app.document.levels().iter().find(|l| l.name == "01").unwrap().path.clone();
        (app, Arc::from(upper.as_str()))
    }

    fn read_one(app: &mut App, level: &Arc<str>) {
        let _ = app.update(Message::UnderlayRead(level.clone(), "plan.dxf".into(), Ok((vec![[[1.0, 1.0], [7.0, 1.0]]], 2))));
    }

    #[test]
    fn the_remote_command_lists_places_and_removes_underlays() {
        use serde_json::json;
        let (mut app, upper) = room();
        read_one(&mut app, &upper);
        let listed = app.underlays_command(&json!({})).unwrap();
        assert_eq!(listed["levels"].as_array().map(Vec::len), Some(2));
        assert_eq!((listed["underlays"][0]["name"].as_str(), listed["underlays"][0]["level"].as_str(), listed["underlays"][0]["scale"].as_f64()), (Some("plan.dxf"), Some(&*upper), Some(1.0)));
        // its scale, its place and its level (by its name) are set; the last underlay without an index
        let set = app.underlays_command(&json!({"action": "set", "scale": 100.0, "offset": [2.0, 3.0], "level": "00"})).unwrap();
        assert_eq!((set["underlays"][0]["scale"].as_f64(), set["underlays"][0]["offset"][0].as_f64(), set["underlays"][0]["offset"][1].as_f64()), (Some(100.0), Some(2.0), Some(3.0)));
        let lines = app.underlay_segments();
        assert_eq!((lines[0][0][0], lines[0][0][1]), (102.0, 103.0));
        assert!(lines[0][0][2] < 0.01, "on the lower level now: {lines:?}");
        // hidden, it draws nothing; an underlay of no level lies at the zero of the model
        let _ = app.underlays_command(&json!({"action": "set", "index": 0, "shown": false})).unwrap();
        assert!(app.underlay_segments().is_empty());
        let _ = app.underlays_command(&json!({"action": "set", "index": 0, "shown": true})).unwrap();
        app.underlays[0].level.clear();
        assert!(app.underlay_segments()[0][0][2] < 0.01);
        // an index that is not there, an action that is not there
        assert!(app.underlays_command(&json!({"action": "set", "index": 5, "shown": true})).is_err());
        assert!(app.underlays_command(&json!({"action": "turn"})).is_err());
        let removed = app.underlays_command(&json!({"action": "remove", "index": 0})).unwrap();
        assert_eq!(removed["underlays"].as_array().map(Vec::len), Some(0));
    }

    #[test]
    fn an_underlay_lies_on_its_level_in_the_3d_view() {
        let (mut app, upper) = room();
        read_one(&mut app, &upper);
        assert_eq!(app.underlays.len(), 1);
        assert_eq!((app.underlays[0].name.as_str(), &*app.underlays[0].level), ("plan.dxf", &*upper));
        let lines = app.underlay_segments();
        assert_eq!(lines.len(), 1);
        assert!(lines.iter().flatten().all(|p| p[2] > 3.0 && p[2] < 3.01), "{lines:?}");
        // near the model: where it is
        assert_eq!((lines[0][0][0], lines[0][0][1]), (1.0, 1.0));
        assert!(matches!(&app.status, Status::Loaded(s) if s.contains("plan.dxf") && s.contains("2 left out")));
    }

    #[test]
    fn an_underlay_is_switched_off_and_taken_away() {
        let (mut app, upper) = room();
        read_one(&mut app, &upper);
        let _ = app.update(Message::ToggleUnderlay(0));
        assert!(app.underlay_segments().is_empty() && app.underlays.len() == 1);
        let _ = app.update(Message::ToggleUnderlay(0));
        assert_eq!(app.underlay_segments().len(), 1);
        let _ = app.update(Message::RemoveUnderlay(0));
        assert!(app.underlays.is_empty());
    }

    #[test]
    fn a_drawing_that_cannot_be_read_says_why() {
        let (mut app, upper) = room();
        let _ = app.update(Message::UnderlayRead(upper, "plan.dwg".into(), Err("plan.dwg: not a drawing".into())));
        assert!(app.underlays.is_empty());
        assert!(matches!(&app.status, Status::Error(e) if e.contains("not a drawing")));
    }

    #[test]
    fn a_pdf_is_laid_at_1_100_and_its_scale_changes() {
        let (mut app, upper) = room();
        let _ = app.update(Message::UnderlayRead(upper, "plan.pdf".into(), Ok((vec![[[0.0, 0.0], [0.08, 0.0]]], 0))));
        assert!(matches!(&app.status, Status::Loaded(s) if s.contains("1:100")));
        let length = |app: &App| {
            let s = app.underlay_segments()[0];
            (s[1][0] - s[0][0]).abs()
        };
        // 8 cm of paper: 8 m at 1:100, 16 m at 1:200
        assert!((length(&app) - 8.0).abs() < 1e-4);
        let _ = app.update(Message::UnderlayScale(0));
        assert_eq!(app.underlays[0].scale, 200.0);
        assert!((length(&app) - 16.0).abs() < 1e-4);
    }

    #[test]
    fn underlays_go_with_their_model() {
        let (mut app, upper) = room();
        read_one(&mut app, &upper);
        let (other, _) = room();
        app.set_model(other.model.clone().unwrap());
        assert!(app.underlays.is_empty());
    }

    /// A box from `min` to `max`: its corners and its twelve triangles, the corners numbered from `first`.
    fn boxed(min: [f32; 3], max: [f32; 3], first: u32) -> (Vec<f32>, Vec<u32>) {
        let corners: Vec<f32> = (0..8).flat_map(|k| [if k & 1 == 0 { min[0] } else { max[0] }, if k & 2 == 0 { min[1] } else { max[1] }, if k & 4 == 0 { min[2] } else { max[2] }]).collect();
        let faces = [0, 1, 3, 0, 3, 2, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 3, 7, 1, 7, 5];
        (corners, faces.into_iter().map(|i| i + first).collect())
    }

    #[test]
    fn the_label_tool_labels_an_element_that_was_read() {
        // a model that was read: a beam (10) of 6 m along x and a column (11), with their properties
        let (beam, beam_faces) = boxed([1.0, 2.0, 0.5], [7.0, 2.2, 0.8], 0);
        let (column, column_faces) = boxed([0.0, 0.0, 0.0], [0.3, 0.3, 3.0], 8);
        let layer = Layer {
            name: "Steel".into(),
            positions: [beam, column].concat(),
            indices: [beam_faces, column_faces].concat(),
            elements: vec![(10, 0, 36), (11, 36, 36)],
            props: vec![(10, r#"{"Name":"LIGGER","IfcType":"IfcBeam"}"#.into()), (11, r#"{"Name":"KOLOM","IfcType":"IfcColumn"}"#.into())],
            ..Layer::default()
        };
        let mut model = Model::new(PathBuf::from("read.ifc"), "IFC", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        let mut app = App::default();
        app.set_model(Arc::new(model));
        let level: Arc<str> = Arc::from(app.document.levels().iter().find(|l| l.name == "00").unwrap().path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let view: Arc<str> = Arc::from(app.document.plans()[0].path.as_str());
        // a click on the beam labels it; a click beside everything labels nothing
        let _ = app.update(Message::LabelTool(Some(false)));
        let _ = app.update(Message::LabelAt(view.clone(), [20.0, 20.0]));
        assert!(app.document.plans()[0].labels.is_empty());
        let _ = app.update(Message::LabelAt(view.clone(), [4.0, 2.1]));
        let plan = &app.document.plans()[0];
        assert_eq!(plan.labels.iter().map(|l| (l.read.as_ref().map(|r| (r.model.as_str(), r.source)), l.last.as_str())).collect::<Vec<_>>(), [(Some(("read.ifc", 10)), "LIGGER")]);
        // its text stands above the beam, turned along it
        let said = plan.tags.iter().find(|n| n.text == "LIGGER").expect("the label of the beam");
        assert!((said.at[0] - 4.0).abs() < 1e-3 && said.at[1] > 2.1 && said.angle.abs() < 1e-4, "{:?}", (said.at, said.angle));
        // the same click again makes no second label; every column of the storey with one click
        let _ = app.update(Message::LabelAt(view.clone(), [4.0, 2.1]));
        let _ = app.update(Message::LabelTool(Some(true)));
        let _ = app.update(Message::LabelAt(view.clone(), [0.1, 0.1]));
        let plan = &app.document.plans()[0];
        assert_eq!(plan.labels.iter().map(|l| l.last.as_str()).collect::<Vec<_>>(), ["LIGGER", "KOLOM"]);
        // kept with the views: the file and the id in it
        let kept = serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap();
        assert!(kept.contains(r#""read":{"model":"read.ifc","source":10}"#), "{kept}");
    }
}
