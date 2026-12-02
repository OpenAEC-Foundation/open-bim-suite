#![allow(unused_imports, dead_code)]
use suite_app::app::drawings::views_in_3d::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, DocTab};
use crate::views3d::{self, Colored, Views3d};
use glam::{Mat4, Vec3};
use iced::widget::canvas::{self, Frame};
use iced::{alignment, mouse, Color, Point, Rectangle};
use std::sync::Arc;

pub mod tests {
    use super::*;
    use crate::app::Message;
    use crate::model::{Layer, Model};
    use crate::views3d::{CUT, FRAME};
    use std::path::PathBuf;

    /// A room of 8 x 5 m with walls 3 m high and levels at 0 and 3, a floor plan of the lower level
    /// made, and the 3D view's tab shown again.
    fn room_with_a_plan() -> App {
        let positions = vec![0.,0.,0., 8.,0.,0., 8.,5.,0., 0.,5.,0., 0.,0.,3., 8.,0.,3., 8.,5.,3., 0.,5.,3.];
        let indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let layer = Layer { name: "Walls".into(), positions, indices, ..Layer::default() };
        let mut model = Model::new(PathBuf::from("room.rvt"), "Revit", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        let mut app = App::default();
        app.viewport_size = (800.0, 600.0);
        app.set_model(Arc::new(model));
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let _ = app.update(Message::SelectTab(0));
        app
    }

    fn colored(app: &App, color: [u8; 4]) -> Vec<[[f32; 3]; 2]> {
        app.overlay_lines.iter().filter(|(_, c)| *c == color).map(|(s, _)| *s).collect()
    }

    #[test]
    fn a_floor_plan_lies_in_the_3d_view_with_its_name() {
        let mut app = room_with_a_plan();
        assert!(colored(&app, CUT).is_empty(), "off at first");
        let _ = app.update(Message::ToggleViewsIn3d);
        let cut = colored(&app, CUT);
        assert!(cut.len() >= 4, "the walls cut: {cut:?}");
        assert!(cut.iter().flatten().all(|p| (p[2] - 1.2).abs() < 1e-4), "at the cut, 1.2 m up");
        assert_eq!(colored(&app, FRAME).len(), 4);
        assert_eq!(app.views_3d_labels.len(), 1);
        let _ = app.update(Message::ToggleViewsIn3d);
        assert!(colored(&app, CUT).is_empty() && app.views_3d_labels.is_empty());
    }

    #[test]
    fn a_new_section_shows_in_the_3d_view_at_once() {
        let mut app = room_with_a_plan();
        let _ = app.update(Message::ToggleViewsIn3d);
        let before = colored(&app, FRAME).len();
        let _ = app.update(Message::NewSection([0.0, 2.0], [8.0, 2.0], "Section"));
        // the section opened in its tab: views in 3D show in the 3D view's tab only
        assert!(colored(&app, FRAME).is_empty());
        let _ = app.update(Message::SelectTab(0));
        assert_eq!(colored(&app, FRAME).len(), before + 4);
    }

    #[test]
    fn the_underlays_lines_stay_with_the_views_off() {
        let mut app = room_with_a_plan();
        let upper = Arc::<str>::from(app.document.levels()[1].path.as_str());
        let _ = app.update(Message::UnderlayRead(upper, "plan.dxf".into(), Ok((vec![[[1.0, 1.0], [7.0, 1.0]]], 0))));
        assert_eq!(colored(&app, UNDERLAY).len(), 1);
    }
}
