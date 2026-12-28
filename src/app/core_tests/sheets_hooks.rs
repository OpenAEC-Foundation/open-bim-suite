#![allow(dead_code)]
use suite_app::app::drawings::sheets::*;
use crate::app::{App};
use crate::model::{Sheet, SheetRect};
use std::sync::Arc;
use iced::{Size};

pub mod tests {
    use super::*;
    use crate::model::{Layer, Model, SavedView, SheetViewport, ViewKind};
    
    fn app_with_sheet() -> App {
        let layer = Layer {
            name: "Walls".into(),
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            normals: [0.0, 0.0, 1.0].repeat(3),
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let mut model = Model::new("house.rvt".into(), "Revit", vec![layer]);
        model.views = vec![SavedView { folder: Vec::new(), shadows: None, style: None, drawing: None, name: "Level 1".into(), kind: ViewKind::Plan, camera: None, clip: None, plan: None, level: None }];
        let viewport = |view| SheetViewport {
            title: "Level 1".into(),
            view,
            rect: SheetRect::around([-0.6, 0.4], [0.4, 0.3]),
            estimated: false,
            scale: "1:50".into(),
            detail: Some("1".into()),
            origin: [-0.6, 0.4],
            ratio: 0.02,
            label: None,
            drawing: None,
            anchor: None,
            turn: [1.0, 0.0],
            draft: None,
            written: None,
            face: Default::default(),
            split: None,
            outline: None,
        };
        model.project.sheets = vec![
            Sheet::new("A-1".into(), "Plans".into(), Some(SheetRect { min: [-1.189, 0.0], max: [0.0, 0.841] }), vec![viewport(Some(0))]),
            Sheet::new("A-2".into(), "Legend".into(), None, vec![viewport(None)]),
        ];
        let mut app = App::default();
        app.set_model(Arc::new(model));
        app
    }

    #[test]
    fn a_click_on_a_view_finds_it() {
        let app = app_with_sheet();
        let d = SheetDrawing { model: app.model.clone().unwrap(), sheet: 0, placed: Vec::new(), tables: Vec::new(), schedule_indices: Vec::new(), styles: Vec::new(), palette: app.theme.palette(), empty: String::new() };
        let state = DrawingState::default();
        let size = Size::new(1189.0 + 2.0 * MARGIN, 841.0 + 2.0 * MARGIN);
        let fit = d.fit(&state, size).unwrap();
        assert!((fit.scale - 1000.0).abs() < 1.0);
        assert_eq!(d.viewport_at(&state, size, fit.point([-0.6, 0.4])), Some(0));
        assert_eq!(d.viewport_at(&state, size, fit.point([-0.1, 0.1])), None);
        // a legend (no view the viewer shows) is not clickable
        let legend = SheetDrawing { sheet: 1, ..d };
        assert_eq!(legend.viewport_at(&state, size, legend.fit(&state, size).unwrap().point([-0.6, 0.4])), None);
    }

    #[test]
    fn a_drawing_with_nothing_but_sheets_opens_with_its_first() {
        let mut model = Model::new("plan.dwg".into(), "DWG/DXF", Vec::new());
        model.project.sheets = ["A-1", "A-2"].map(|number| Sheet::new(number.into(), "Plan".into(), None, Vec::new())).to_vec();
        let mut app = App::default();
        app.set_model(Arc::new(model));
        assert_eq!((app.open_sheets.clone(), app.active_sheet), (vec![0], Some(0)));
    }

    #[test]
    fn sheet_and_schedule_tabs_take_turns() {
        let mut app = app_with_sheet();
        let _ = app.open_sheet(1);
        let _ = app.open_sheet(0);
        assert_eq!((app.open_sheets.clone(), app.active_sheet), (vec![1, 0], Some(0)));
        let _ = app.close_sheet(0);
        assert_eq!(app.active_sheet, Some(1));
        // a view on the sheet: the 3D view shows it
        let _ = app.sheet_view(0);
        assert_eq!((app.active_sheet, app.active_view), (None, Some(0)));
        // a new model closes the sheets
        let model = app.model.clone().unwrap();
        app.set_model(model);
        assert!(app.open_sheets.is_empty() && app.active_sheet.is_none());
    }
}
