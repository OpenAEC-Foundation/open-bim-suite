#![allow(unused_imports, dead_code)]
use suite_app::app::drawings::export_drawing::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::drawing2d::{sheet_drawing_with_style, view_drawing, Datum2, Drawing2d};
use crate::export::drawing::{file_name, write, DrawingFormat};
use crate::theme::Palette;
use iced::widget::{button, text, Row};
use iced::{Center, Element, Task};
use openaec_ui::Language;
use std::path::PathBuf;
use web_time::Instant;

pub mod tests {
    use super::*;
    use crate::drawing2d::Pen;
    use crate::model::{Layer, Model};
    use std::path::PathBuf;
    use std::sync::Arc;

    /// A room of 8 x 5 m with walls 3 m high, levels at 0 and 3, its floor plan shown in its tab.
    fn plan_shown() -> (App, String) {
        plan_shown_with(Vec::new())
    }

    /// The same, the model with these grids.
    fn plan_shown_with(grids: Vec<crate::model::GridLine>) -> (App, String) {
        let positions = vec![0.,0.,0., 8.,0.,0., 8.,5.,0., 0.,5.,0., 0.,0.,3., 8.,0.,3., 8.,5.,3., 0.,5.,3.];
        let indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let layer = Layer { name: "Walls".into(), positions, indices, ..Layer::default() };
        let mut model = Model::new(PathBuf::from("room.rvt"), "Revit", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        model.project.grids = grids;
        let mut app = App::default();
        app.viewport_size = (800.0, 600.0);
        app.set_model(Arc::new(model));
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = app.document.plans()[0].path.clone();
        (app, plan)
    }

    fn cut_lines(d: &Drawing2d) -> usize {
        d.lines.iter().filter(|l| l.pen == Pen::Cut).count()
    }

    #[test]
    fn export_of_a_floor_plan_gives_its_cut_dimensions_and_texts() {
        let (mut app, plan) = plan_shown();
        assert!(app.document.add_dimension(&plan, [0.0, 0.0], [8.0, 0.0]));
        app.document.add_note(&plan, [1.0, 1.0], "Kamer");
        let d = app.drawing_to_export().expect("the plan's tab shows");
        assert_eq!(d.name, app.document.view_name(&plan).unwrap());
        assert!(cut_lines(&d) >= 4, "{:?}", d.lines);
        assert_eq!((d.dimensions.len(), d.texts.len()), (1, 1));
    }

    #[test]
    fn export_of_a_sheet_computes_the_cuts_of_its_views() {
        let (mut app, plan) = plan_shown();
        let sheet = app.document.add_sheet("Plattegronden");
        app.document.place_plan(&sheet, &plan).unwrap();
        let _ = app.update(Message::OpenDocSheet(Arc::from(sheet.as_str())));
        app.cuts.clear();
        let d = app.drawing_to_export().expect("the sheet's tab shows");
        assert_eq!(d.paper, Some(crate::document::A3_LANDSCAPE));
        assert!(app.cuts.contains_key(&plan), "cut for the export");
        assert!(cut_lines(&d) >= 4, "{:?}", d.lines);
    }

    #[test]
    fn the_export_menu_opens_and_a_format_closes_it() {
        let (mut app, _) = plan_shown();
        let _ = app.update(Message::ExportMenu(true));
        assert!(app.export_menu);
        let _ = app.update(Message::ExportDrawing(DrawingFormat::Dwg));
        assert!(!app.export_menu);
    }

    #[test]
    fn nothing_to_export_without_a_view_or_sheet_shown() {
        let mut app = App::default();
        assert!(app.drawing_to_export().is_none());
        // and the status says so
        let _ = app.update(Message::ExportDrawing(DrawingFormat::Pdf));
        assert!(matches!(&app.status, crate::app::Status::Error(e) if e.contains("export")), "{:?}", std::mem::discriminant(&app.status));
    }

    #[test]
    fn a_floor_plans_drawing_has_its_grids_and_a_sections_its_levels() {
        let (mut app, _) = plan_shown_with(vec![
            crate::model::GridLine { name: "A".into(), a: [-2.0, 2.5, 0.0], b: [10.0, 2.5, 0.0] },
            crate::model::GridLine { name: "1".into(), a: [4.0, -2.0, 0.0], b: [4.0, 7.0, 0.0] },
        ]);
        let d = app.drawing_to_export().unwrap();
        assert!(d.texts.iter().any(|t| t.text == "A") && d.texts.iter().any(|t| t.text == "1"), "{:?}", d.texts);
        // in the grid line style of the plan's kind of drawing: 0.18 mm wide, a chain line whose
        // long dash is 24 line widths on paper
        let dash = 0.18 * 24.0 / 1000.0 / d.paper_per_unit();
        assert!(d.lines.iter().any(|l| l.pen == crate::drawing2d::Pen::Grids && l.width == 0.18 && l.a == [-2.0, 2.5] && (l.b[0] - (-2.0 + dash)).abs() < 1e-9 && l.b[1] == 2.5), "the first dash of the horizontal grid");
        // a section across: grid 1 upright where it crosses, the levels across
        let _ = app.update(Message::NewSection([0.0, 2.0], [8.0, 2.0], "Section"));
        let d = app.drawing_to_export().unwrap();
        assert!(d.texts.iter().any(|t| t.text == "1"), "{:?}", d.texts);
        assert!(d.texts.iter().any(|t| t.text.starts_with("01 +3.000")), "{:?}", d.texts);
        // in the section's drawing: u along its line (grid 1 at u = 4), v up
        assert!(d.lines.iter().any(|l| l.pen == crate::drawing2d::Pen::Grids && (l.a[0] - 4.0).abs() < 1e-3 && (l.b[0] - 4.0).abs() < 1e-3), "{:?}", d.lines);
    }

}
