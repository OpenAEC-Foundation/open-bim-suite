#![allow(unused_imports)]
use suite_app::app::drawings::drawn_edit::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::marks::MarkPick;
use crate::app::App;
use openaec_ui::Language;

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn offset_and_explode_take_the_shape_picked_on_the_floor_plan() {
        use crate::app::marks::DrawKind;
        use crate::app::Message;
        use crate::document::ShapeKind;
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        app.anim = None;
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = glam::Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Rectangle, DrawKind::Rectangle.shape_lines(&[[0.0, 0.0], [4.0, 2.0]])));
        // nothing picked: neither tool has anything to take
        let _ = app.update(Message::OffsetTool);
        assert!(app.modeller.offset.is_none() && !app.shape_picked() && !app.explode_drawn());
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(0))));
        let _ = app.update(Message::OffsetTool);
        assert_eq!(app.modeller.offset.as_deref(), Some(OFFSET_DEFAULT));
        assert!(app.offset_hint(Language::English).is_some());
        // 250 mm typed, a click below the rectangle: a rectangle of 4.5 by 2.5 around it, picked
        let _ = app.update(Message::OffsetText("250".into()));
        assert_eq!(app.offset_distance(), Some(0.25));
        let (x, y) = app.on_screen(glam::DVec3::new(2.0, -3.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        assert_eq!(app.document.view_shapes(&plan).iter().map(|s| (s.kind, s.run())).collect::<Vec<_>>(), [(ShapeKind::Rectangle, 0..4), (ShapeKind::Rectangle, 4..8)]);
        let l = app.document.view_lines(&plan)[4];
        assert!((l[0][0] + 0.25).abs() < 1e-9 && (l[0][1] + 0.25).abs() < 1e-9 && (l[1][0] - 4.25).abs() < 1e-9, "{l:?}");
        assert_eq!(app.mark_pick, Some(MarkPick::Line(4)));
        // a distance that is none offsets nothing; Esc ends the tool
        let _ = app.update(Message::OffsetText("x".into()));
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        assert_eq!(app.document.view_lines(&plan).len(), 8);
        let _ = app.update(Message::Escape);
        assert!(app.modeller.offset.is_none());
        // Explode: the picked rectangle is four lines, each picked and removed alone
        assert!(app.shape_picked());
        let _ = app.update(Message::ExplodeDrawn);
        assert_eq!(app.document.view_shapes(&plan).iter().map(|s| s.run()).collect::<Vec<_>>(), [0..4]);
        assert!(!app.shape_picked());
        let _ = app.update(Message::RemoveMark);
        assert_eq!(app.document.view_lines(&plan).len(), 7);
    }

    #[test]
    fn the_tools_of_two_clicks_trim_extend_round_and_bevel() {
        let close = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
        let level = [[0.0, 0.0], [4.0, 0.0]];
        let upright = [[2.0, -1.0], [2.0, 3.0]];
        assert_eq!(crossing(&level, &upright), Some([2.0, 0.0]));
        assert_eq!(crossing(&level, &[[0.0, 1.0], [4.0, 1.0]]), None);
        // trim the upright against the level line: the part clicked goes
        let (lines, between) = pair_edit(PairKind::Trim, level, [1.0, 0.0], upright, [2.0, 2.0], 0.0).unwrap();
        assert_eq!((lines, between.len()), ([None, Some([[2.0, -1.0], [2.0, 0.0]])], 0));
        let (lines, _) = pair_edit(PairKind::Trim, level, [1.0, 0.0], upright, [2.0, -0.5], 0.0).unwrap();
        assert_eq!(lines[1], Some([[2.0, 0.0], [2.0, 3.0]]));
        // a line that does not reach the other has nothing to trim, and is extended to it
        let short = [[2.0, 1.0], [2.0, 3.0]];
        assert!(pair_edit(PairKind::Trim, level, [1.0, 0.0], short, [2.0, 2.0], 0.0).is_none());
        let (lines, _) = pair_edit(PairKind::Extend, level, [1.0, 0.0], short, [2.0, 2.0], 0.0).unwrap();
        assert_eq!(lines, [None, Some([[2.0, 0.0], [2.0, 3.0]])]);
        assert!(pair_edit(PairKind::Extend, level, [0.0, 0.0], [[0.0, 1.0], [4.0, 1.0]], [1.0, 1.0], 0.0).is_none(), "parallel");
        // a fillet of radius 0: a corner of the sides clicked
        let (lines, between) = pair_edit(PairKind::Fillet, level, [3.0, 0.0], upright, [2.0, 2.0], 0.0).unwrap();
        assert_eq!((lines, between.len()), ([Some([[4.0, 0.0], [2.0, 0.0]]), Some([[2.0, 3.0], [2.0, 0.0]])], 0));
        // radius 0.5 in a right angle: each line ends 0.5 short, the arc is on the circle about (2.5, 0.5)
        let (lines, arc) = pair_edit(PairKind::Fillet, level, [3.0, 0.0], upright, [2.0, 2.0], 0.5).unwrap();
        assert!(close(lines[0].unwrap()[1], [2.5, 0.0]) && close(lines[1].unwrap()[1], [2.0, 0.5]));
        assert!(arc.len() >= 2 && close(arc[0][0], [2.5, 0.0]) && close(arc[arc.len() - 1][1], [2.0, 0.5]));
        assert!(arc.iter().all(|l| ((l[0][0] - 2.5).hypot(l[0][1] - 0.5) - 0.5).abs() < 1e-9), "{arc:?}");
        // a radius that does not fit the lines is refused
        assert!(pair_edit(PairKind::Fillet, level, [3.0, 0.0], upright, [2.0, 2.0], 5.0).is_none());
        // a chamfer of 0.5: a bevel between the two points 0.5 back
        let (lines, bevel) = pair_edit(PairKind::Chamfer, level, [1.0, 0.0], upright, [2.0, -0.5], 0.5).unwrap();
        assert!(close(lines[0].unwrap()[0], [0.0, 0.0]) && close(lines[0].unwrap()[1], [1.5, 0.0]) && close(lines[1].unwrap()[1], [2.0, -0.5]));
        assert_eq!(bevel.len(), 1);
        assert!(close(bevel[0][0], [1.5, 0.0]) && close(bevel[0][1], [2.0, -0.5]));
        for kind in PairKind::ALL {
            assert!(crate::b2::IDS.contains(&kind.icon()) && !kind.hint(Language::Dutch, true).is_empty() && !kind.label(Language::English).is_empty());
        }
    }

    #[test]
    fn two_clicks_on_a_floor_plan_round_a_corner_of_a_rectangle() {
        use crate::app::marks::DrawKind;
        use crate::app::Message;
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        // no floor plan: the tool has nowhere to work
        let _ = app.update(Message::PairEdit(PairKind::Fillet));
        assert!(app.modeller.pair_edit.is_none());
        let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        app.anim = None;
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = glam::Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Rectangle, DrawKind::Rectangle.shape_lines(&[[0.0, 0.0], [8.0, 6.0]])));
        let click = |app: &mut App, x: f64, y: f64| {
            let (x, y) = app.on_screen(glam::DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
            let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        };
        let _ = app.update(Message::PairEdit(PairKind::Fillet));
        let _ = app.update(Message::PairSize("1000".into()));
        assert!(app.pair_hint(Language::English).is_some());
        // a click on nothing takes no line
        click(&mut app, 4.0, 3.0);
        assert!(app.modeller.pair_edit.as_ref().is_some_and(|e| e.first.is_none()));
        // the bottom side, then the right side: the corner (8, 0) is rounded with radius 1
        click(&mut app, 4.0, 0.0);
        assert_eq!(app.modeller.pair_edit.as_ref().and_then(|e| e.first).map(|f| f.0), Some(0));
        click(&mut app, 8.0, 3.0);
        let lines = app.document.view_lines(&plan);
        assert!((lines[0][1][0] - 7.0).abs() < 1e-6 && (lines[1][1][1] - 1.0).abs() < 1e-6, "{:?} {:?}", lines[0], lines[1]);
        assert!(lines.len() > 5 && lines[4..].iter().all(|l| ((l[0][0] - 7.0).hypot(l[0][1] - 1.0) - 1.0).abs() < 1e-6));
        // the rectangle is loose lines now, the arc a shape; the tool waits for the next pair
        assert_eq!(app.document.view_shapes(&plan).iter().map(|s| (s.kind, s.first)).collect::<Vec<_>>(), [(crate::document::ShapeKind::Arc, 4)]);
        assert!(app.modeller.pair_edit.as_ref().is_some_and(|e| e.first.is_none()));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.pair_edit.is_none());
    }

    #[test]
    fn an_offset_keeps_the_shape_and_goes_to_the_side_clicked() {
        let close = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
        // a line: parallel, on the side of the click
        let line = [[[0.0, 0.0], [4.0, 0.0]]];
        assert_eq!(offset_lines(&line, 0.5, [1.0, 3.0]), Some(vec![[[0.0, 0.5], [4.0, 0.5]]]));
        assert_eq!(offset_lines(&line, 0.5, [1.0, -3.0]), Some(vec![[[0.0, -0.5], [4.0, -0.5]]]));
        assert_eq!(offset_lines(&line, 0.0, [1.0, 3.0]), None);
        assert_eq!(offset_lines(&[], 1.0, [0.0, 0.0]), None);
        // a rectangle of 4 by 2, clicked outside: 5 by 3 about the same middle, still closed
        let square = crate::app::marks::DrawKind::Rectangle.shape_lines(&[[0.0, 0.0], [4.0, 2.0]]);
        let outside = offset_lines(&square, 0.5, [2.0, -1.0]).unwrap();
        assert!(close(outside[0][0], [-0.5, -0.5]) && close(outside[0][1], [4.5, -0.5]) && close(outside[1][1], [4.5, 2.5]), "{outside:?}");
        assert!(outside.windows(2).all(|w| close(w[0][1], w[1][0])) && close(outside[3][1], outside[0][0]));
        // clicked inside: 3 by 1
        let inside = offset_lines(&square, 0.5, [2.0, 0.2]).unwrap();
        assert!(close(inside[0][0], [0.5, 0.5]) && close(inside[1][1], [3.5, 1.5]), "{inside:?}");
        // a circle of radius 2 clicked outside: its chords on the circle of radius 2.5 (to a chord's sag)
        let circle = crate::app::marks::DrawKind::Circle.shape_lines(&[[1.0, 1.0], [3.0, 1.0]]);
        let wider = offset_lines(&circle, 0.5, [9.0, 1.0]).unwrap();
        assert!(wider.len() == 48 && wider.iter().all(|l| ((l[0][0] - 1.0).hypot(l[0][1] - 1.0) - 2.5).abs() < 0.01));
        // an open corner: the ends square off, the corner meets
        let corner = [[[0.0, 0.0], [2.0, 0.0]], [[2.0, 0.0], [2.0, 2.0]]];
        let left = offset_lines(&corner, 1.0, [1.0, 1.0]).unwrap();
        assert!(close(left[0][0], [0.0, 1.0]) && close(left[0][1], [1.0, 1.0]) && close(left[1][1], [1.0, 2.0]), "{left:?}");
    }
}
