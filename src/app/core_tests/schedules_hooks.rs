#![allow(unused_imports, dead_code)]
use suite_app::app::common::schedules::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{group_header, App, Message, FONT, FONT_BOLD};
use crate::model::Schedule;
use crate::selection::Pickable;
use crate::theme::Palette;
use iced::widget::operation::AbsoluteOffset;
use iced::widget::scrollable::{Direction, RelativeOffset, Scrollbar, Viewport};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, operation, row, rule, scrollable, text, Column, Space};
use iced::{Center, Element, Fill, Padding, Task};
use openaec_ui::Language;
use serde_json::{json, Value};
use std::collections::HashSet;

pub mod tests {
    use super::*;
    use crate::model::{Layer, Model, ScheduleRow};
    use std::sync::Arc;

    /// Two drawn elements (7 and 8) and an element without geometry (9).
    fn app_with_schedule() -> App {
        let layer = Layer {
            name: "Doors".into(),
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0],
            normals: [0.0, 0.0, 1.0].repeat(4),
            indices: vec![0, 1, 2, 1, 3, 2],
            elements: vec![(7, 0, 3), (8, 3, 3)],
            ..Default::default()
        };
        let mut app = App::default();
        app.set_model(Arc::new(Model::new("doors.rvt".into(), "Revit", vec![layer])));
        let row = |cells: &[&str], elements: Vec<u64>| ScheduleRow { images: Vec::new(), cells: cells.iter().map(|c| Some(c.to_string())).collect(), elements, total: false };
        app.schedules = vec![Schedule {
            name: "Door Schedule".into(),
            columns: vec!["Mark".into()],
            rows: vec![row(&["D1"], vec![9, 8]), row(&["D2, D3"], vec![7, 8])],
            computed: true,
            ..Default::default()
        }];
        app
    }

    #[test]
    fn a_row_selects_its_drawn_elements() {
        let mut app = app_with_schedule();
        app.select_row(0, 1);
        assert_eq!(app.selection.len(), 2);
        assert_eq!(app.selected.map(|s| s.1), Some(Some(7)));
        // the first drawn element of the row shows its properties
        app.select_row(0, 0);
        assert_eq!(app.selected.map(|s| s.1), Some(Some(8)));
        assert_eq!(app.selection.len(), 1);
    }

    #[test]
    fn closing_the_shown_tab_shows_the_one_before() {
        let mut app = app_with_schedule();
        app.schedules.push(app.schedules[0].clone());
        let _ = app.open_schedule(0);
        let _ = app.open_schedule(1);
        assert_eq!(app.active_schedule, Some(1));
        let _ = app.close_schedule(1);
        assert_eq!((app.open_schedules.clone(), app.active_schedule), (vec![0], Some(0)));
        let _ = app.close_schedule(0);
        assert_eq!(app.active_schedule, None);
        // a new model closes the tabs
        let _ = app.open_schedule(0);
        let model = app.model.clone().unwrap();
        app.set_model(model);
        assert!(app.open_schedules.is_empty() && app.schedules.is_empty());
    }
}
