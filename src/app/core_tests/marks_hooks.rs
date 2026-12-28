#![allow(dead_code)]
use suite_app::app::drawings::marks::*;
use crate::app::{App, Message};
use glam::{Vec3};
use iced::widget::canvas::{self};
use iced::{mouse, Point, Rectangle, Size};
use openaec_ui::Language;
use std::sync::Arc;

pub mod tests {
    use super::*;
    use crate::model::{Layer, Model};
    use std::path::PathBuf;

    /// A room of 8 x 5 m with walls 3 m high, levels at 0 and 3, its floor plan shown in its tab
    /// in a viewport of 800 x 600, the camera where it went.
    fn plan_shown() -> (App, Arc<str>) {
        plan_shown_with(Vec::new())
    }

    /// The same, the model with these grids.
    fn plan_shown_with(grids: Vec<crate::model::GridLine>) -> (App, Arc<str>) {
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
        if let Some((_, to, _)) = app.anim.take() {
            app.camera = to;
        }
        let plan = Arc::<str>::from(app.document.plans()[0].path.as_str());
        (app, plan)
    }

    fn bounds() -> Rectangle {
        Rectangle::new(Point::ORIGIN, Size::new(800.0, 600.0))
    }

    fn layer(app: &App) -> ViewMarks {
        app.marks_layer(app.theme.palette(), Language::English).expect("the plan's tab shows")
    }

    /// Where a point of the plan's drawing is on screen.
    fn on_screen(app: &App, q: [f64; 2]) -> Point {
        let marks = layer(app);
        marks.px(&marks.screen(bounds()), q).expect("in front of the camera")
    }

    fn press(marks: &ViewMarks, state: &mut MarksState, at: Point) -> Option<canvas::Action<Message>> {
        let event = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        canvas::Program::update(marks, state, &event, bounds(), mouse::Cursor::Available(at))
    }

    fn message(action: Option<canvas::Action<Message>>) -> Option<Message> {
        action.and_then(|a| a.into_inner().0)
    }

    #[test]
    fn standard_dimensions_give_a_view_its_overall_size_and_its_grids() {
        let (mut app, plan) = plan_shown();
        let lengths = |app: &App, view: &str| -> Vec<f64> {
            app.document.view_marks(view).unwrap().0.iter().flat_map(|d| d.intervals())
                .map(|(_, [a,b])| ((b[0]-a[0]).hypot(b[1]-a[1]) * 1000.).round()).collect()
        };
        let _ = app.update(Message::StandardDimensions(plan.clone()));
        assert_eq!(lengths(&app, &plan), [8000.0, 5000.0]);
        // below the room and left of it
        let d = app.document.plan(&plan).unwrap().dimensions.clone();
        assert_eq!((d[0].from, d[0].to), ([8.0, 0.0], [0.0, 0.0]), "right to left: its line under the room");
        assert_eq!((d[1].from, d[1].to), ([0.0, 0.0], [0.0, 5.0]), "upwards: its line left of the room");
        let _ = app.update(Message::StandardDimensions(plan.clone()));
        assert_eq!(lengths(&app, &plan).len(), 2, "nothing twice");
        // with grids at x = 0, 3, 8 and y = 0, 5: a chain below, the overall 1 m further out
        let grid = |name: &str, a: [f32; 2], b: [f32; 2]| crate::model::GridLine { name: name.into(), a: [a[0], a[1], 0.0], b: [b[0], b[1], 0.0], rise: 0.0, bare: [false; 2] };
        let grids = vec![grid("1", [0.0, -1.0], [0.0, 6.0]), grid("2", [3.0, -1.0], [3.0, 6.0]), grid("3", [8.0, -1.0], [8.0, 6.0]), grid("A", [-1.0, 0.0], [9.0, 0.0]), grid("B", [-1.0, 5.0], [9.0, 5.0])];
        let (mut app, plan2) = plan_shown_with(grids);
        let _ = app.update(Message::StandardDimensions(plan2.clone()));
        assert_eq!(lengths(&app, &plan2), [5000.0, 3000.0, 8000.0, 5000.0]);
        let d = &app.document.plan(&plan2).unwrap().dimensions;
        assert_eq!(d[1].from[1], -1.0, "the overall width 1 m below the chain");
        assert_eq!(d[2].from[0], 0.0, "on the left only the overall: the grids are its ends");
        // a section across the room: its width, and its height between the levels
        let section = app.document.add_section("Section A", [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap();
        let _ = app.update(Message::StandardDimensions(Arc::from(section.as_str())));
        let made = lengths(&app, &section);
        assert!(made.contains(&3000.0), "{made:?}");
        assert!(made.contains(&3000.0) && made.iter().any(|&l| l >= 8000.0), "{made:?}");
        // the heights are clear of the level lines, that begin 1 m before the room, and their figures
        let heights: Vec<f64> = app.document.view_marks(&section).unwrap().0.iter().filter(|d| d.from[0] == d.to[0]).map(|d| d.from[0]).collect();
        assert!(!heights.is_empty() && heights.iter().all(|u| *u < 0.0), "{heights:?}");
        // at another scale they stand elsewhere: those that were there make room
        app.document.set_view_scale(&section, 100.0);
        let _ = app.update(Message::StandardDimensions(Arc::from(section.as_str())));
        let sorted = |mut v: Vec<f64>| { v.sort_by(f64::total_cmp); v };
        assert_eq!(sorted(lengths(&app, &section)), sorted(made), "nothing twice at another scale");
    }

    #[test]
    fn a_drawing_tool_draws_lines_on_the_view_shown_and_a_picked_line_is_removed() {
        let (mut app, plan) = plan_shown();
        assert_eq!(DrawKind::Line.lines([0.0, 0.0], [2.0, 1.0]), vec![[[0.0, 0.0], [2.0, 1.0]]]);
        assert_eq!(DrawKind::Rectangle.lines([0.0, 0.0], [2.0, 1.0]).len(), 4);
        let circle = DrawKind::Circle.lines([1.0, 1.0], [3.0, 1.0]);
        assert!(circle.len() == 48 && circle.iter().all(|l| ((l[0][0] - 1.0).hypot(l[0][1] - 1.0) - 2.0).abs() < 1e-9));
        // the tool goes on and off by its own command, and takes the place of the others
        let _ = app.update(Message::DimensionTool(true));
        let _ = app.update(Message::DrawTool(Some(DrawKind::Rectangle)));
        assert!(app.draw_tool == Some(DrawKind::Rectangle) && !app.dimension_tool);
        assert_eq!(layer(&app).drawing, Some(DrawKind::Rectangle));
        let _ = app.update(Message::AddLines(plan.clone(), DrawKind::Rectangle.lines([0.0, 0.0], [2.0, 1.0])));
        // a line without length is left out
        let _ = app.update(Message::AddLines(plan.clone(), vec![[[1.0, 1.0], [1.0, 1.0]]]));
        assert_eq!(app.document.view_lines(&plan).len(), 4);
        let _ = app.update(Message::DrawTool(Some(DrawKind::Rectangle)));
        assert!(app.draw_tool.is_none());
        // a line picked goes with Remove
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(1))));
        let _ = app.update(Message::RemoveMark);
        assert_eq!(app.document.view_lines(&plan).len(), 3);
    }

    #[test]
    fn plan_line_tracks_polar_and_respects_the_snap_switches() {
        let (mut app, plan) = plan_shown();
        app.modeller.in_modeller = true;
        let _ = app.update(Message::DrawTool(Some(DrawKind::Line)));
        let segment = |app: &App, end| {
            let marks = layer(app);
            let mut state = MarksState::default();
            let _ = press(&marks, &mut state, on_screen(app, [2., 1.]));
            let action = press(&marks, &mut state, on_screen(app, end)).unwrap();
            let Some(Message::AddShape(_, _, lines)) = action.into_inner().0 else { panic!("no line") };
            lines[0]
        };
        app.modeller.snaps.polar = true;
        let [a, b] = segment(&app, [4., 3.08]);
        assert!(((b[0] - a[0]) - (b[1] - a[1])).abs() < 1e-6);
        app.modeller.snaps.polar = false;
        assert_eq!(segment(&app, [4., 1.6])[1][1], 1.);
        app.modeller.snaps.ortho = false;
        assert!((segment(&app, [4., 1.6])[1][1] - 1.6).abs() < 1e-6);
        let _ = app.update(Message::AddLines(plan, vec![[[4., 2.], [6., 2.]]]));
        app.modeller.snaps.line = false;
        assert_eq!(segment(&app, [4.03, 2.02])[1], [4., 2.]);
        app.modeller.snaps.end = false;
        assert_ne!(segment(&app, [4.03, 2.02])[1], [4., 2.]);
    }

    #[test]
    fn a_section_drawn_in_the_plan_is_held_as_a_line_is() {
        let (mut app, _) = plan_shown();
        app.modeller.in_modeller = true;
        let _ = app.update(Message::SectionTool(true));
        let section = |app: &App, end| {
            let marks = layer(app);
            let mut state = MarksState::default();
            let _ = press(&marks, &mut state, on_screen(app, [2., 1.]));
            let action = press(&marks, &mut state, on_screen(app, end)).unwrap();
            let Some(Message::NewSection(from, to, _)) = action.into_inner().0 else { panic!("no section") };
            [from, to]
        };
        // Ortho: nearly level runs level
        let [a, b] = section(&app, [4., 1.3]);
        assert!((b[1] - a[1]).abs() < 1e-6 && (b[0] - 4.).abs() < 0.05, "{a:?} {b:?}");
        // Polar: nearly under 45 degrees runs under 45
        app.modeller.snaps.polar = true;
        let [a, b] = section(&app, [4., 3.08]);
        assert!(((b[0] - a[0]) - (b[1] - a[1])).abs() < 1e-6, "{a:?} {b:?}");
        // neither: where it was clicked
        app.modeller.snaps.polar = false;
        app.modeller.snaps.ortho = false;
        assert!((section(&app, [4., 1.3])[1][1] - 1.3).abs() < 1e-6);
    }

    #[test]
    fn a_drawing_tool_snaps_to_the_points_of_what_is_drawn() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, DrawKind::Line.shape_lines(&[[0.0, 0.0], [4.0, 0.0]])));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, DrawKind::Line.shape_lines(&[[1.0, -1.0], [1.0, 2.0]])));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Circle, DrawKind::Circle.shape_lines(&[[20.0, 23.0], [22.0, 23.0]])));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, DrawKind::Line.shape_lines(&[[30.0, 10.0], [34.0, 10.0]])));
        let marks = layer(&app);
        let screen = marks.screen(bounds());
        // a few pixels beside each point: the pointer is taken onto it, and told what it is
        let snap = |q: [f64; 2], from: Option<[f64; 2]>| {
            let at = on_screen(&app, q);
            marks.object_snap(&screen, Point::new(at.x + 3.0, at.y - 2.0), from).map(|(p, kind)| ([(p[0] * 1e6).round() / 1e6, (p[1] * 1e6).round() / 1e6], kind))
        };
        assert_eq!(snap([4.0, 0.0], None), Some(([4.0, 0.0], Osnap::End)));
        assert_eq!(snap([2.5, 0.0], None).map(|s| s.1), Some(Osnap::Nearest));
        assert_eq!(snap([2.0, 0.0], None), Some(([2.0, 0.0], Osnap::Middle)));
        assert_eq!(snap([1.0, 0.0], None), Some(([1.0, 0.0], Osnap::Crossing)));
        assert_eq!(snap([20.0, 23.0], None), Some(([20.0, 23.0], Osnap::Centre)));
        assert_eq!(snap([20.0, 25.0], None), Some(([20.0, 25.0], Osnap::Quadrant)));
        // on the circle away from its quadrants: its centre, as hovering a circle gives it
        let on = [20.0 + 2.0 * 0.6, 23.0 + 2.0 * 0.8];
        assert_eq!(snap(on, None), Some(([20.0, 23.0], Osnap::Centre)));
        // from a point above a line, near where the square line from it lands
        assert_eq!(snap([32.7, 10.0], Some([32.7, 14.0])), Some(([32.7, 10.0], Osnap::Square)));
        // away from everything: no object snap
        assert_eq!(snap([40.0, 30.0], None), None);
    }

    #[test]
    fn a_drawing_tool_snaps_where_a_line_touches_a_circle_or_an_arc() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::CircleAcross, DrawKind::CircleAcross.shape_lines(&[[17.0, 20.0], [23.0, 20.0]])));
        // the upper half of a circle of 3 m about (30, 20)
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Arc, DrawKind::Arc.shape_lines(&[[33.0, 20.0], [30.0, 23.0], [27.0, 20.0]])));
        app.modeller.snaps.tangent = true;
        let snap = |app: &App, q: [f64; 2], from: Option<[f64; 2]>| {
            let marks = layer(app);
            let at = on_screen(app, q);
            marks.object_snap(&marks.screen(bounds()), Point::new(at.x + 2.0, at.y - 1.0), from).map(|(p, kind)| ([(p[0] * 1e6).round() / 1e6, (p[1] * 1e6).round() / 1e6], kind))
        };
        // from 5 m to the right of the middle, a circle of 3 m: it is touched at 1.8 along and 2.4 up
        assert_eq!(snap(&app, [21.8, 22.4], Some([25.0, 20.0])), Some(([21.8, 22.4], Osnap::Tangent)));
        assert_eq!(snap(&app, [21.8, 17.6], Some([25.0, 20.0])), Some(([21.8, 17.6], Osnap::Tangent)));
        // without a point before it nothing touches: the circle gives its centre, as it did
        assert_eq!(snap(&app, [21.8, 22.4], None), Some(([20.0, 20.0], Osnap::Centre)));
        assert_eq!(snap(&app, [31.8, 22.4], Some([35.0, 20.0])), Some(([31.8, 22.4], Osnap::Tangent)));
        assert_ne!(snap(&app, [31.8, 17.6], Some([35.0, 20.0])).map(|s| s.1), Some(Osnap::Tangent), "the arc does not run there");
        app.modeller.snaps.tangent = false;
        assert_eq!(snap(&app, [21.8, 22.4], Some([25.0, 20.0])), Some(([20.0, 20.0], Osnap::Centre)));
    }

    #[test]
    fn a_dimension_snaps_to_corners_and_not_to_where_the_pieces_of_a_face_meet() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::DimensionTool(true));
        // a face of a wall as the cut gives it: in pieces, the only lines there are
        let corner = [6.0_f32, 1.0];
        let pieces = vec![[[2.0, 1.0], [3.3, 1.0]], [[3.3, 1.0], [4.9, 1.0]], [[4.9, 1.0], corner], [corner, [6.0, 4.0]]];
        let mut marks = layer(&app);
        marks.cut = Some(std::sync::Arc::new(crate::drawing::Cut { segments: pieces, ..Default::default() }));
        let screen = marks.screen(bounds());
        let beside = |x: f64, y: f64| { let at = on_screen(&app, [x, y]); Point::new(at.x + 3.0, at.y - 2.0) };
        assert_eq!(marks.snap(&screen, beside(6.0, 1.0)), Some([6.0, 1.0]), "the corner");
        assert_eq!(marks.snap(&screen, beside(2.0, 1.0)), Some([2.0, 1.0]), "the end of the line");
        let [x, y] = marks.snap(&screen, beside(3.3, 1.0)).unwrap();
        assert!((y - 1.0).abs() < 1e-6 && (x - 3.3).abs() > 1e-3, "on the line where it was clicked, not where two pieces meet: {x}");
        // the same point twice measures nothing: the dimension still starts at the first
        let mut state = MarksState::default();
        let _ = press(&marks, &mut state, on_screen(&app, [6.0, 1.0]));
        let again = press(&marks, &mut state, on_screen(&app, [6.0, 1.0])).unwrap();
        assert!(again.into_inner().0.is_none());
        let done = press(&marks, &mut state, on_screen(&app, [2.0, 1.0])).unwrap();
        let Some(Message::AddDimension(view, from, to)) = done.into_inner().0 else { panic!("no dimension") };
        assert_eq!((view, from, to), (plan.clone(), [6.0, 1.0], [2.0, 1.0]));
        // and one tool goes with another chosen
        let _ = app.update(Message::DrawTool(Some(DrawKind::Line)));
        let _ = app.update(Message::DimensionTool(true));
        assert!(app.draw_tool.is_none() && app.dimension_tool);
        // and Select puts every one of them down
        let _ = app.update(Message::DrawTool(Some(DrawKind::Line)));
        let _ = app.update(Message::SelectTool);
        assert!(app.draw_tool.is_none() && !app.dimension_tool);
    }

    #[test]
    fn a_selection_box_takes_the_lines_drawn_and_delete_removes_them_together() {
        use crate::viewport::Navigate;
        let (mut app, plan) = plan_shown();
        // three lines and a rectangle, away from the model
        for y in [20.0, 21.0, 22.0] {
            let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, DrawKind::Line.shape_lines(&[[20.0, y], [24.0, y]])));
        }
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Rectangle, DrawKind::Rectangle.shape_lines(&[[26.0, 20.0], [28.0, 22.0]])));
        assert_eq!(app.document.view_lines(&plan).len(), 3 + 4);
        let size = bounds();
        let boxed = |app: &mut App, a: [f64; 2], b: [f64; 2]| {
            let (p, q) = (on_screen(app, a), on_screen(app, b));
            let _ = app.update(Message::Navigate(Navigate::Box { x0: p.x, y0: p.y, x1: q.x, y1: q.y, width: size.width, height: size.height, done: true, add: false }));
        };
        // a box round the first two lines, whichever way it is on screen drawn to the right
        let (p, q) = (on_screen(&app, [19.5, 19.5]), on_screen(&app, [24.5, 21.5]));
        let (lo, hi) = (Point::new(p.x.min(q.x), p.y.min(q.y)), Point::new(p.x.max(q.x), p.y.max(q.y)));
        let _ = app.update(Message::Navigate(Navigate::Box { x0: lo.x, y0: lo.y, x1: hi.x, y1: hi.y, width: size.width, height: size.height, done: true, add: false }));
        assert_eq!(app.lines_picked(), [0, 1]);
        // drawn to the left over a corner of the rectangle: all of it, by its first line
        let _ = app.update(Message::Navigate(Navigate::Box { x0: hi.x, y0: hi.y, x1: lo.x, y1: lo.y, width: size.width, height: size.height, done: true, add: false }));
        assert_eq!(app.lines_picked(), [0, 1]);
        let _ = boxed;
        let (p, q) = (on_screen(&app, [25.5, 19.5]), on_screen(&app, [26.5, 20.5]));
        let (lo, hi) = (Point::new(p.x.min(q.x), p.y.min(q.y)), Point::new(p.x.max(q.x), p.y.max(q.y)));
        let _ = app.update(Message::Navigate(Navigate::Box { x0: hi.x, y0: hi.y, x1: lo.x, y1: lo.y, width: size.width, height: size.height, done: true, add: true }));
        assert_eq!(app.lines_picked(), [0, 1, 3]);
        // Delete takes the two lines and the rectangle; the third line stays
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.document.view_lines(&plan), [[[20.0, 22.0], [24.0, 22.0]]]);
        assert!(app.lines_picked().is_empty());
        // Ctrl+Z gives them back, and again takes back the rectangle's drawing
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_lines(&plan).len(), 3 + 4);
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_lines(&plan).len(), 3);
        let _ = app.update(Message::Redo);
        assert_eq!(app.document.view_lines(&plan).len(), 3 + 4);
    }

    #[test]
    fn a_shape_drawn_is_one_thing_and_a_line_is_a_line() {
        use crate::document::ShapeKind;
        let (mut app, plan) = plan_shown();
        // a line, a rectangle and a circle, as their tools send them
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, DrawKind::Line.shape_lines(&[[5.0, 5.0], [6.0, 5.0]])));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Rectangle, DrawKind::Rectangle.shape_lines(&[[0.0, 0.0], [2.0, 1.0]])));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Circle, DrawKind::Circle.shape_lines(&[[4.0, 4.0], [5.0, 4.0]])));
        assert_eq!(app.document.view_lines(&plan).len(), 1 + 4 + 48);
        let shapes = app.document.view_shapes(&plan).to_vec();
        assert_eq!(shapes.iter().map(|s| (s.kind, s.first, s.count)).collect::<Vec<_>>(), [(ShapeKind::Rectangle, 1, 4), (ShapeKind::Circle, 5, 48)]);
        assert_eq!(app.document.shape_of(&plan, 0), (0..1, None), "the line alone");
        assert_eq!(app.document.shape_of(&plan, 3), (1..5, Some(ShapeKind::Rectangle)));
        // the layer picks all of a shape by any of its lines
        assert_eq!(layer(&app).run_of(3), 1..5);
        assert_eq!(layer(&app).run_of(0), 0..1);
        // a side of the rectangle picked: Remove takes the rectangle, and the circle counts on
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(2))));
        let _ = app.update(Message::RemoveMark);
        assert_eq!(app.document.view_lines(&plan).len(), 1 + 48);
        assert_eq!(app.document.view_shapes(&plan).iter().map(|s| (s.kind, s.first, s.count)).collect::<Vec<_>>(), [(ShapeKind::Circle, 1, 48)]);
        // the line picked: only it goes
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(0))));
        let _ = app.update(Message::RemoveMark);
        assert_eq!(app.document.view_shapes(&plan).iter().map(|s| (s.kind, s.first, s.count)).collect::<Vec<_>>(), [(ShapeKind::Circle, 0, 48)]);
        assert_eq!(app.document.view_lines(&plan).len(), 48);
    }

    #[test]
    fn two_clicks_in_a_floor_plans_tab_dimension_it_between_snapped_corners() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::DimensionTool(true));
        assert!(app.cuts.contains_key(&*plan), "cut to snap to");
        let marks = layer(&app);
        assert!(marks.measuring);
        // the drawing is the plan at its cut, 1.2 m up
        let frame = app.drawing_frame(&plan).unwrap();
        assert_eq!(frame.world([2.0, 3.0]), Vec3::new(2.0, 3.0, 1.2));
        let mut state = MarksState::default();
        let off = iced::Vector::new(3.0, -2.0);
        assert!(message(press(&marks, &mut state, on_screen(&app, [0.0, 0.0]) + off)).is_none());
        assert_eq!(state.first, Some([0.0, 0.0]), "snapped to the corner");
        let made = message(press(&marks, &mut state, on_screen(&app, [8.0, 0.0]) + off)).expect("a dimension");
        assert!(matches!(&made, Message::AddDimension(v, [0.0, 0.0], [8.0, 0.0]) if *v == plan), "{made:?}");
        let _ = app.update(made);
        assert_eq!(app.document.plan(&plan).unwrap().dimensions.len(), 1);
        // picked by a click on its line, and removed with Delete
        let _ = app.update(Message::DimensionTool(false));
        let marks = layer(&app);
        let screen = marks.screen(bounds());
        let (a, b) = marks.dimension_line(&screen, 0).expect("drawn");
        let pick = message(press(&marks, &mut MarksState::default(), Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)));
        assert!(matches!(pick, Some(Message::PickMark(Some(MarkPick::Dimension(0))))), "{pick:?}");
        let _ = app.update(pick.unwrap());
        let _ = app.update(Message::DeletePicked);
        assert!(app.document.plan(&plan).unwrap().dimensions.is_empty());
        assert_eq!(app.mark_pick, None);
    }

    #[test]
    fn the_level_tool_marks_the_height_of_a_click_in_a_section_and_nothing_on_a_plan() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::LevelTool(true));
        assert!(app.note_tool && app.level_tool);
        assert!(!layer(&app).levelling, "a floor plan has no heights");
        let section: Arc<str> = app.document.add_section("Section A", [0.0, 0.0], [8.0, 0.0], 6.0).unwrap().into();
        let _ = app.update(Message::AddLevelMark(section.clone(), [1.0, 2.7]));
        let _ = app.update(Message::AddLevelMark(plan.clone(), [1.0, 2.7]));
        assert_eq!(app.document.view_notes(&section).unwrap().iter().map(|n| (n.text.as_str(), n.level)).collect::<Vec<_>>(), [("+2.700", true)]);
        assert!(app.document.view_notes(&plan).unwrap().is_empty());
        // the text tool takes over: texts again
        let _ = app.update(Message::NoteTool(true));
        assert!(app.note_tool && !app.level_tool);
        let _ = app.update(Message::OpenPlan(plan));
    }

    #[test]
    fn two_clicks_with_the_section_tool_draw_a_section_on_the_floor_plan() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::SectionTool(true));
        assert!(app.cuts.contains_key(&*plan), "cut to snap to");
        let marks = layer(&app);
        assert!(marks.cutting);
        let mut state = MarksState::default();
        let off = iced::Vector::new(3.0, -2.0);
        assert!(message(press(&marks, &mut state, on_screen(&app, [0.0, 0.0]) + off)).is_none());
        let made = message(press(&marks, &mut state, on_screen(&app, [8.0, 0.0]) + off)).expect("a section");
        assert!(matches!(&made, Message::NewSection([0.0, 0.0], [8.0, 0.0], _)), "{made:?}");
        let _ = app.update(made);
        assert_eq!(app.document.sections().len(), 1);
        assert!(!app.section_tool, "one section a time");
        // back on the floor plan, its tab draws the section's line with its letter
        let _ = app.update(Message::OpenPlan(plan.clone()));
        let marks = layer(&app);
        assert_eq!(marks.sections.len(), 1);
        assert_eq!((marks.sections[0].1, marks.sections[0].2), ([0.0, 0.0], [8.0, 0.0]));
        assert!(marks.sections[0].0.ends_with('A'), "{:?}", marks.sections[0]);
    }

    #[test]
    fn a_section_is_not_drawn_on_a_section() {
        let (mut app, _) = plan_shown();
        let _ = app.update(Message::NewSection([0.0, 0.0], [8.0, 0.0], "Section"));
        // the new section shows in its tab: no section tool and no section marks there
        let _ = app.update(Message::SectionTool(true));
        let marks = layer(&app);
        assert!(!marks.cutting && marks.sections.is_empty());
    }

    #[test]
    fn rotated_text_is_hit_along_its_baseline_only() {
        let (mut app, plan) = plan_shown();
        app.document.add_note(&plan,[2.,3.],"A long vertical label");
        let mut marks = layer(&app);
        marks.notes[0].angle = std::f64::consts::FRAC_PI_2;
        marks.notes[0].size = 0.006;
        let base = on_screen(&app, [2.,3.]);
        let picked = |dx,dy| message(press(&marks, &mut MarksState::default(), base + iced::Vector::new(dx,dy)));
        assert!(matches!(picked(-3.,-34.),Some(Message::PickMark(Some(MarkPick::Note(0))))));
        assert!(!matches!(picked(34.,-3.),Some(Message::PickMark(Some(MarkPick::Note(0))))));
    }

    fn drag_to(app: &mut App, from: Point, to: Point) -> Option<Message> {
        let marks = layer(app);
        let mut state = MarksState::default();
        let pressed = message(press(&marks, &mut state, from));
        if let Some(pick) = pressed {
            let _ = app.update(pick);
        }
        let marks = layer(app);
        let at = mouse::Cursor::Available(to);
        let moved = canvas::Program::update(&marks, &mut state, &iced::Event::Mouse(mouse::Event::CursorMoved { position: to }), bounds(), at);
        assert!(message(moved).is_none(), "nothing changes until it is let go");
        message(canvas::Program::update(&marks, &mut state, &iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)), bounds(), at))
    }

    #[test]
    fn the_grips_of_a_picked_dimension_move_its_points_and_its_line_one_step_each() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::AddDimension(plan.clone(), [1.0, 2.0], [4.0, 2.0]));
        app.pick_mark(Some(MarkPick::Dimension(0)));
        let grips = |app: &App| {
            let marks = layer(app);
            marks.dimension_grips(&marks.screen(bounds())).map_or(Vec::new(), |(_, g)| g)
        };
        let of = |app: &App| app.document.view_marks(&plan).unwrap().0[0].clone();
        let first = of(&app);
        assert_eq!(grips(&app).len(), 3, "both ends and the line");
        // the last point goes to where it is let go
        let at = grips(&app)[1].1;
        let there = on_screen(&app, [6.0, 2.0]);
        let sent = drag_to(&mut app, at, there).expect("a move");
        assert!(matches!(sent, Message::MoveDimensionReference(_, 0, 1, _)), "{sent:?}");
        let _ = app.update(sent);
        assert!((of(&app).length() - 5.0).abs() < 0.05, "{}", of(&app).length());
        // the line goes off it, and what it measures stays
        let (_, line) = grips(&app)[2];
        let longer = of(&app);
        let sent = drag_to(&mut app, line, line + iced::Vector::new(0.0, -40.0)).expect("a move");
        assert!(matches!(sent, Message::ShiftDimensionLine(_, 0, _)), "{sent:?}");
        let _ = app.update(sent);
        assert_eq!((of(&app).from, of(&app).to), (longer.from, longer.to));
        assert_ne!(of(&app).measured_ends(), longer.measured_ends());
        app.undo_step();
        assert_eq!(of(&app), longer);
        app.undo_step();
        assert_eq!(of(&app), first);
        // a press that goes nowhere changes nothing
        app.pick_mark(Some(MarkPick::Dimension(0)));
        let at = grips(&app)[0].1;
        assert!(drag_to(&mut app, at, at).is_none());
        // Escape lets go of it
        let _ = app.update(Message::Escape);
        assert!(app.mark_pick.is_none());
        app.pick_mark(Some(MarkPick::Dimension(0)));
        // twice soon after each other: its witness lines are edited
        let mut state = MarksState::default();
        assert!(message(press(&layer(&app), &mut state, at)).is_none());
        let sent = message(press(&layer(&app), &mut state, at)).expect("a second click");
        assert!(matches!(sent, Message::ArmDimensionReference(Some(_))), "{sent:?}");
    }

    #[test]
    fn a_box_drawn_to_the_left_takes_the_dimensions_and_texts_it_touches() {
        let (mut app, plan) = plan_shown();
        let view: Arc<str> = plan.clone();
        let _ = app.update(Message::AddDimension(view.clone(), [20.0, 20.0], [30.0, 20.0]));
        let _ = app.update(Message::AddDimension(view.clone(), [20.0, 40.0], [30.0, 40.0]));
        let _ = app.update(Message::AddNote(view, [24.0, 21.0], "Kitchen".into()));
        let (p, q) = (on_screen(&app, [23.0, 19.0]), on_screen(&app, [27.0, 23.0]));
        let (lo, hi) = (Point::new(p.x.min(q.x), p.y.min(q.y)), Point::new(p.x.max(q.x), p.y.max(q.y)));
        let size = bounds().size();
        let boxed = |app: &mut App, a: Point, b: Point| {
            let _ = app.update(Message::Navigate(crate::viewport::Navigate::Box { x0: a.x, y0: a.y, x1: b.x, y1: b.y, width: size.width, height: size.height, done: true, add: false }));
        };
        boxed(&mut app, hi, lo);
        assert_eq!(app.marks_picked(), [MarkPick::Dimension(0), MarkPick::Note(0)]);
        // drawn to the right only what lies in it whole
        boxed(&mut app, lo, hi);
        assert!(!app.marks_picked().contains(&MarkPick::Dimension(0)));
        boxed(&mut app, hi, lo);
        // a move takes them all, whole, in one step; Delete too
        let before = app.document.annotations();
        let _ = app.update(Message::ShiftMark(plan.clone(), MarkPick::Dimension(0), [1.0, 2.0]));
        let dims = |app: &App| app.document.view_marks(&plan).unwrap().0.iter().map(|d| d.from).collect::<Vec<_>>();
        assert_eq!(dims(&app), [[21.0, 22.0], [20.0, 40.0]]);
        assert_eq!(app.document.view_notes(&plan).unwrap()[0].at, [25.0, 23.0]);
        app.undo_step();
        assert!(app.document.annotations_are(&before));
        boxed(&mut app, hi, lo);
        let _ = app.update(Message::DeletePicked);
        assert_eq!(dims(&app), [[20.0, 40.0]]);
        assert!(app.document.view_notes(&plan).unwrap().is_empty() && app.marks_picked().is_empty());
        app.undo_step();
        assert!(app.document.annotations_are(&before));
    }

    #[test]
    fn a_text_dragged_moves_once_when_it_is_let_go() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::AddNote(plan.clone(), [2.0, 3.0], "Kitchen".into()));
        let on_it = on_screen(&app, [2.0, 3.0]) + iced::Vector::new(6.0, -5.0);
        let sent = drag_to(&mut app, on_it, on_it + iced::Vector::new(60.0, 0.0)).expect("a move");
        assert!(matches!(sent, Message::MoveNote(_, 0, _)), "{sent:?}");
        let _ = app.update(sent);
        assert!(app.document.view_notes(&plan).unwrap()[0].at[0] > 2.0);
        app.undo_step();
        assert_eq!(app.document.view_notes(&plan).unwrap()[0].at, [2.0, 3.0]);
    }

    #[test]
    fn a_picked_text_turns_by_its_grip_and_takes_steps_of_fifteen_degrees() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::AddNote(plan.clone(), [4.0, 2.0], "Kitchen".into()));
        let _ = app.update(Message::PickMark(None));
        let grip = |app: &App| { let marks = layer(app); marks.turn_grip(&marks.screen(bounds()), None) };
        assert!(grip(&app).is_none(), "no grip on what is not picked");
        let _ = app.update(Message::PickMark(Some(MarkPick::Note(0))));
        let (_, from) = grip(&app).expect("a grip");
        let about = on_screen(&app, [4.0, 2.0]);
        assert!(from.x > about.x + 14.0, "past the end of the text");
        // to nearly where the grip of an upright text is: upright, in one step
        let upright = { let marks = layer(&app); marks.turn_grip(&marks.screen(bounds()), Some(std::f64::consts::FRAC_PI_2)).unwrap().1 };
        let sent = drag_to(&mut app, from, upright + iced::Vector::new(1.0, 0.0)).expect("a turn");
        assert!(matches!(sent, Message::TurnNote(_, 0, _)), "{sent:?}");
        let _ = app.update(sent);
        let note = |app: &App| app.document.view_notes(&plan).unwrap()[0].clone();
        assert!((note(&app).angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9 && note(&app).at == [4.0, 2.0], "{:?}", note(&app).angle);
        let (_, up) = grip(&app).expect("it goes along");
        assert!(up.y < about.y - 14.0);
        app.undo_step();
        assert_eq!(note(&app).angle, 0.0);
    }

    #[test]
    fn the_leader_of_a_picked_label_is_pulled_by_its_end_or_out_of_a_label_without_one() {
        use crate::document::{LabelsSaid, Note, Stands};
        let (mut app, plan) = plan_shown();
        assert!(app.document.add_label(&plan, 7, "Profile"));
        // the label stands at (4, 2), its element at (3, 1)
        let say = |app: &mut App| app.document.add_label_tags(|_, _, labels| {
            labels[0].stands = Stands(Some([3.0, 1.0]));
            let note = Note { at: [4.0, 2.0], text: "HEA 200".into(), size: 0.0025, align: crate::document::Align::Center, angle: 0.0, face: Default::default(), level: false, ty: None, rule: None };
            LabelsSaid { notes: vec![note], lines: Vec::new(), whose: vec![(0, 0)] }
        });
        say(&mut app);
        let grip = |app: &App| { let marks = layer(app); marks.leader_grip(&marks.screen(bounds())) };
        let _ = app.update(Message::PickMark(None));
        assert!(grip(&app).is_none(), "no grip on what is not picked");
        let _ = app.update(Message::PickMark(Some(MarkPick::Note(0))));
        // without a leader: before the start of its text; pulled to a place, that is where it ends
        let from = grip(&app).expect("a grip");
        assert!(from.x < on_screen(&app, [4.0, 2.0]).x - 14.0);
        let to = on_screen(&app, [2.0, 0.5]);
        let sent = drag_to(&mut app, from, to).expect("a leader");
        let Message::ChangeLabel(_, 0, crate::app::LabelChange::Point(at)) = sent else { panic!("{sent:?}") };
        assert!((at[0] - 2.0).abs() < 0.02 && (at[1] - 0.5).abs() < 0.02, "{at:?}");
        // with one: on its end, where that was pulled to from the element
        let label = &mut app.document.view_labels_mut(&plan).unwrap()[0];
        (label.leader, label.tip) = (Some(true), Some([-1.0, 0.5]));
        assert!(grip(&app).unwrap().distance(on_screen(&app, [2.0, 1.5])) < 1.0);
        // a click on it without a pull changes nothing
        let at = grip(&app).unwrap();
        assert!(drag_to(&mut app, at, at).is_none());
    }

    #[test]
    fn a_double_click_on_a_text_types_into_it_where_it_stands() {
        let (mut app, plan) = plan_shown();
        app.document.add_note(&plan, [2.0, 3.0], "Kitchen");
        app.document.add_note(&plan, [6.0, 3.0], "Hall");
        let on_it = on_screen(&app, [2.0, 3.0]) + iced::Vector::new(6.0, -5.0);
        let mut state = MarksState::default();
        let field = |app: &App| app.note_edit_field(app.theme.palette(), crate::app::standalone_language()).is_some();
        // one click picks it and no more
        let pick = message(press(&layer(&app), &mut state, on_it)).expect("a pick");
        assert!(matches!(pick, Message::PickMark(Some(MarkPick::Note(0)))), "{pick:?}");
        let _ = app.update(pick);
        assert!(app.note_edit.is_none() && !field(&app));
        // the second one soon after opens a field over it, with its wording
        state.drag = None;
        let edit = message(press(&layer(&app), &mut state, on_it)).expect("an edit");
        assert!(matches!(edit, Message::EditNote(0)), "{edit:?}");
        assert!(state.drag.is_none(), "a double click drags nothing");
        let _ = app.update(edit);
        assert_eq!((app.note_edit, app.note_text.as_str()), (Some(0), "Kitchen"));
        assert!(field(&app));
        // what is typed is the text at once; Enter closes the field and leaves it picked
        let _ = app.update(Message::NoteText("Kitchen 12 m2".into()));
        assert_eq!(app.document.view_notes(&plan).unwrap()[0].text, "Kitchen 12 m2");
        let _ = app.update(Message::NoteEditDone);
        assert!(app.note_edit.is_none() && app.mark_pick == Some(MarkPick::Note(0)));
        // Esc closes it too, and so does picking another text
        let _ = app.update(Message::EditNote(0));
        let _ = app.update(Message::Escape);
        assert!(app.note_edit.is_none());
        let _ = app.update(Message::EditNote(0));
        let _ = app.update(Message::PickMark(Some(MarkPick::Note(1))));
        assert!(app.note_edit.is_none());
        assert_eq!(app.document.view_notes(&plan).unwrap()[1].text, "Hall");
    }

    #[test]
    fn the_points_of_a_spline_picked_are_grips_that_are_dragged() {
        use crate::document::{ShapeKind, SplineEdit};
        let (mut app, plan) = plan_shown();
        let spline_points = |app: &App| app.document.spline_at(&plan, app.document.view_shapes(&plan)[0].first).expect("a spline").1.points;
        let through = |points: &[[f64; 2]]| -> Vec<[[f64; 2]; 2]> {
            let all: Vec<glam::DVec2> = points.iter().map(|q| glam::DVec2::from(*q)).collect();
            bim_core::curve::through(&all, false).windows(2).map(|w| [w[0].to_array(), w[1].to_array()]).collect()
        };
        let drawn = [[1.0, 1.0], [3.0, 2.5], [5.0, 1.0], [7.0, 3.0]];
        let first = app.document.view_lines(&plan).len();
        assert_eq!(app.document.add_view_shape(&plan, ShapeKind::Spline, &through(&drawn)), through(&drawn).len());
        // (a line drawn after it, to see that it keeps its place among the lines)
        app.document.add_view_lines(&plan, &[[[0.0, 4.0], [8.0, 4.0]]]);
        let after = app.document.view_lines(&plan).len() - 1;
        // not picked: no grips; picked by any of its lines: one on every point it was drawn through
        assert!(layer(&app).spline_picked().is_none());
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(first + 5))));
        let marks = layer(&app);
        let (start, spline) = marks.spline_picked().expect("the spline");
        let points = spline.points.clone();
        assert_eq!((start, spline.closed, spline.control), (first, false, false));
        assert!(points.len() == 4 && points.iter().zip(&drawn).all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9), "{points:?}");
        // its second point dragged up: the curve goes through where it is let go
        let mut state = MarksState::default();
        assert!(press(&marks, &mut state, on_screen(&app, points[1])).is_some());
        assert_eq!(state.spline_drag.map(|d| d.0), Some(1));
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: Point::ORIGIN });
        let _ = canvas::Program::update(&marks, &mut state, &moved, bounds(), mouse::Cursor::Available(on_screen(&app, [3.0, 3.4])));
        let up = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let drop = message(canvas::Program::update(&marks, &mut state, &up, bounds(), mouse::Cursor::Available(on_screen(&app, [3.0, 3.4])))).expect("a point moved");
        let Message::EditSpline(_, line, SplineEdit::Move(k, to)) = &drop else { panic!("{drop:?}") };
        assert_eq!((*line, *k), (first, 1));
        assert!((to[0] - 3.0).abs() < 0.05 && (to[1] - 3.4).abs() < 0.05, "{to:?}");
        let _ = app.update(drop);
        let now = spline_points(&app);
        assert!(now.len() == 4 && (now[1][1] - 3.4).abs() < 0.05 && now[0] == drawn[0] && now[3] == drawn[3], "{now:?}");
        // the line after it is still the last one, and still its own
        let last = |app: &App| { let lines = app.document.view_lines(&plan); (lines[lines.len() - 1], app.document.shape_of(&plan, lines.len() - 1).1) };
        assert_eq!(last(&app), ([[0.0, 4.0], [8.0, 4.0]], None));
        let _ = after;
        assert_eq!(app.mark_pick, Some(MarkPick::Line(first)), "the spline stays picked");
        // a grip pressed twice takes its point out; a point more comes where the curve is asked
        let marks = layer(&app);
        let mut state = MarksState::default();
        let _ = press(&marks, &mut state, on_screen(&app, now[2]));
        let _ = canvas::Program::update(&marks, &mut state, &up, bounds(), mouse::Cursor::Available(on_screen(&app, now[2])));
        let gone = message(press(&marks, &mut state, on_screen(&app, now[2]))).expect("a point taken out");
        assert!(matches!(gone, Message::EditSpline(_, line, SplineEdit::Remove(2)) if line == first), "{gone:?}");
        let _ = app.update(gone);
        assert_eq!(spline_points(&app).len(), 3);
        let _ = app.update(Message::EditSpline(plan.clone(), first, SplineEdit::Add([6.0, 2.2])));
        let more = spline_points(&app);
        assert!(more.len() == 4 && more[0] == drawn[0] && more[3] == drawn[3], "{more:?}");
        assert!(more[2][0] > more[1][0] && more[2][0] < more[3][0], "the new point lies in the span it was asked on: {more:?}");
        assert!(app.document.edit_spline(&plan, first, SplineEdit::Remove(9)).is_none());
        assert_eq!(last(&app), ([[0.0, 4.0], [8.0, 4.0]], None));
    }

    #[test]
    fn a_spline_by_control_points_shows_and_moves_those() {
        use crate::app::marks::DrawKind;
        use crate::document::{ShapeKind, SplineEdit};
        let (mut app, plan) = plan_shown();
        let control = [[1.0, 1.0], [2.0, 3.0], [4.0, 3.5], [6.0, 1.0], [7.0, 2.0]];
        let lines = DrawKind::SplineControl.shape_lines(&control);
        assert_eq!(lines.len(), 2 * bim_core::curve::CONTROL_CHORDS);
        let first = app.document.view_lines(&plan).len();
        app.document.add_view_shape(&plan, ShapeKind::Spline, &lines);
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(first + 3))));
        let (_, spline) = layer(&app).spline_picked().expect("the spline");
        assert!(spline.control && spline.points.len() == 5 && spline.points.iter().zip(&control).all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6), "{spline:?}");
        // a control point moved, one more on a leg, one out: the curve is drawn towards them
        assert_eq!(app.document.edit_spline(&plan, first, SplineEdit::Move(2, [4.0, 5.0])), Some(first));
        assert_eq!(app.document.edit_spline(&plan, first, SplineEdit::Add([1.4, 2.1])), Some(first));
        let (_, now) = app.document.spline_at(&plan, first).unwrap();
        assert!(now.control && now.points.len() == 6 && (now.points[1][0] - 1.5).abs() < 0.2 && (now.points[3][1] - 5.0).abs() < 1e-6, "{now:?}");
        assert_eq!(app.document.edit_spline(&plan, first, SplineEdit::Remove(1)), Some(first));
        assert_eq!(app.document.spline_at(&plan, first).map(|s| (s.1.control, s.1.points.len())), Some((true, 5)));
    }

    #[test]
    fn a_rectangle_a_circle_and_an_arc_picked_have_points_to_reshape_them_by() {
        use crate::app::marks::DrawKind;
        use crate::document::ShapeKind;
        let (mut app, plan) = plan_shown();
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
        let add = |app: &mut App, kind: ShapeKind, lines: Vec<[[f64; 2]; 2]>| {
            let first = app.document.view_lines(&plan).len();
            app.document.add_view_shape(&plan, kind, &lines);
            first
        };
        let rectangle = add(&mut app, ShapeKind::Rectangle, DrawKind::Rectangle.lines([0.0, 0.0], [4.0, 2.0]));
        let circle = add(&mut app, ShapeKind::Circle, DrawKind::Circle.lines([10.0, 0.0], [12.0, 0.0]));
        let arc = add(&mut app, ShapeKind::Arc, DrawKind::Arc.shape_lines(&[[20.0, 0.0], [22.0, 2.0], [24.0, 0.0]]));
        let grips = |app: &mut App, first: usize| {
            let _ = app.update(Message::PickMark(Some(MarkPick::Line(first))));
            layer(app).picked_points()
        };
        // a rectangle: its four corners; one dragged, it stays a rectangle about the one across
        assert_eq!(grips(&mut app, rectangle).len(), 4);
        app.drag_mark(&plan, MarkPick::Line(rectangle), Some(2), [1.0, 1.0]);
        let corners = grips(&mut app, rectangle);
        assert!(near(corners[0], [0.0, 0.0]) && near(corners[1], [5.0, 0.0]) && near(corners[2], [5.0, 3.0]) && near(corners[3], [0.0, 3.0]), "{corners:?}");
        assert_eq!(app.document.shape_of(&plan, rectangle), (rectangle..rectangle + 4, Some(ShapeKind::Rectangle)));
        // a circle: its middle carries it, a point on it sets its radius
        let round = grips(&mut app, circle);
        assert!(round.len() == 5 && near(round[0], [10.0, 0.0]) && near(round[1], [12.0, 0.0]), "{round:?}");
        app.drag_mark(&plan, MarkPick::Line(circle), Some(1), [1.0, 0.0]);
        app.drag_mark(&plan, MarkPick::Line(circle), Some(0), [0.0, 5.0]);
        let round = grips(&mut app, circle);
        assert!(near(round[0], [10.0, 5.0]) && near(round[1], [13.0, 5.0]) && near(round[3], [7.0, 5.0]), "{round:?}");
        // an arc: its start, its middle and its end; the middle pulled out, it goes through there
        let bow = grips(&mut app, arc);
        assert!(bow.len() == 3 && near(bow[0], [20.0, 0.0]) && near(bow[2], [24.0, 0.0]), "{bow:?}");
        app.drag_mark(&plan, MarkPick::Line(arc), Some(1), [0.0, 1.0]);
        let bow = grips(&mut app, arc);
        assert!(near(bow[0], [20.0, 0.0]) && near(bow[2], [24.0, 0.0]) && (bow[1][1] - 3.0).abs() < 0.2, "{bow:?}");
        assert_eq!(app.document.shape_of(&plan, arc).1, Some(ShapeKind::Arc));
        // an ellipse: the end of an axis sets that axis, and the other stays
        let oval = add(&mut app, ShapeKind::Ellipse, DrawKind::Ellipse.shape_lines(&[[30.0, 0.0], [33.0, 0.0], [30.0, 1.0]]));
        let ends = grips(&mut app, oval);
        assert!(ends.len() == 5 && near(ends[0], [30.0, 0.0]) && near(ends[1], [33.0, 0.0]) && near(ends[2], [30.0, 1.0]), "{ends:?}");
        app.drag_mark(&plan, MarkPick::Line(oval), Some(4), [0.5, -1.0]);
        let ends = grips(&mut app, oval);
        assert!(near(ends[1], [33.0, 0.0]) && near(ends[2], [30.0, 2.0]) && near(ends[4], [30.0, -2.0]), "{ends:?}");
        // a loose line: its two ends and its middle, which carries it
        let line = app.document.view_lines(&plan).len();
        app.document.add_view_lines(&plan, &[[[0.0, 8.0], [2.0, 8.0]]]);
        assert_eq!(grips(&mut app, line).len(), 3);
        app.drag_mark(&plan, MarkPick::Line(line), Some(2), [1.0, 1.0]);
        assert_eq!(app.document.view_lines(&plan)[line], [[1.0, 9.0], [3.0, 9.0]]);
        // the shapes before it kept their lines
        assert_eq!(app.document.shape_of(&plan, circle).1, Some(ShapeKind::Circle));
    }

    #[test]
    fn a_view_is_cropped_in_its_tab_and_a_side_of_the_frame_is_dragged() {
        use suite_app::app::drawings::paper::Side;
        let (mut app, plan) = plan_shown();
        assert!(app.shown_crop().is_none() && !app.crop_shown);
        assert!(layer(&app).crop_grips().is_none(), "no frame without a crop");
        // Crop view: a frame about all the view draws, and it stands to be seen
        let _ = app.update(Message::ToggleCropView);
        let (lo, hi) = app.shown_crop().expect("cropped");
        assert!(lo[0] <= 0.0 && lo[1] <= 0.0 && hi[0] >= 8.0 && hi[1] >= 5.0, "{lo:?} {hi:?}");
        assert!(app.crop_shown);
        // the grip in the middle of its right side takes that side along
        let marks = layer(&app);
        let grips = marks.crop_grips().expect("the frame");
        let (side, at) = grips[1];
        assert_eq!(side, Side::Right);
        let mut state = MarksState::default();
        assert!(press(&marks, &mut state, on_screen(&app, at)).is_some());
        assert_eq!(state.crop_drag, Some(Side::Right));
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: Point::ORIGIN });
        let drag = message(canvas::Program::update(&marks, &mut state, &moved, bounds(), mouse::Cursor::Available(on_screen(&app, [5.0, 2.5])))).expect("a crop");
        let Message::CropPlan(_, Some((_, to))) = &drag else { panic!("{drag:?}") };
        assert!((to[0] - 5.0).abs() < 0.01, "{to:?}");
        let _ = app.update(drag);
        assert!((app.shown_crop().unwrap().1[0] - 5.0).abs() < 0.01);
        assert!((app.section.unwrap().max.x - 5.0).abs() < 0.01, "the tab shows no more than the crop");
        let up = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let _ = canvas::Program::update(&layer(&app), &mut state, &up, bounds(), mouse::Cursor::Available(Point::ORIGIN));
        assert!(state.crop_drag.is_none());
        // the frame hidden: nothing to take hold of, and the view stays cropped
        let _ = app.update(Message::ToggleCropShown);
        assert!(layer(&app).crop_grips().is_none() && app.shown_crop().is_some());
        // Crop view off shows all again; its frame stays with the view, to be seen and dragged
        let _ = app.update(Message::ToggleCropView);
        assert!(app.shown_crop().is_none());
        assert_eq!(app.document.plan(&plan).unwrap().crop, None);
        assert!((app.shown_crop_region().unwrap().1[0] - 5.0).abs() < 0.01);
        assert!(layer(&app).crop_grips().is_none(), "its frame is still hidden");
        let _ = app.update(Message::CropRegionShown(true));
        let marks = layer(&app);
        let (_, at) = marks.crop_grips().expect("the frame of a view that shows all")[1];
        let mut state = MarksState::default();
        assert!(press(&marks, &mut state, on_screen(&app, at)).is_some());
        let drag = message(canvas::Program::update(&marks, &mut state, &moved, bounds(), mouse::Cursor::Available(on_screen(&app, [6.0, 2.5])))).expect("a frame");
        let _ = app.update(drag);
        assert!(app.shown_crop().is_none(), "the view stays whole");
        assert!((app.shown_crop_region().unwrap().1[0] - 6.0).abs() < 0.01);
        // on again it is cropped to that frame
        let _ = app.update(Message::CropView(true));
        assert!((app.shown_crop().unwrap().1[0] - 6.0).abs() < 0.01);
        let _ = app.update(Message::CropView(true));
        assert!(app.shown_crop().is_some(), "asked twice, cropped still");
    }

    #[test]
    fn a_region_and_a_mask_are_closed_outlines_that_are_filled() {
        use crate::document::ShapeKind;
        let (mut app, plan) = plan_shown();
        let enter = iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter), modified_key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Enter), location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::default(), text: None, repeat: false,
        });
        // a region: its corners clicked, Enter closes it back to the first
        let _ = app.update(Message::DrawTool(Some(DrawKind::Region)));
        let mut state = MarksState::default();
        for q in [[1.0, 1.0], [3.0, 1.0]] {
            let _ = press(&layer(&app), &mut state, on_screen(&app, q));
        }
        // two corners are no region
        let none = message(canvas::Program::update(&layer(&app), &mut state, &enter, bounds(), mouse::Cursor::Available(Point::ORIGIN)));
        assert!(none.is_none() && app.document.view_shapes(&plan).is_empty(), "{none:?}");
        for q in [[1.0, 1.0], [3.0, 1.0], [3.0, 2.5]] {
            let _ = press(&layer(&app), &mut state, on_screen(&app, q));
        }
        let made = message(canvas::Program::update(&layer(&app), &mut state, &enter, bounds(), mouse::Cursor::Available(Point::ORIGIN))).expect("a region");
        let Message::AddShape(_, DrawKind::Region, lines) = &made else { panic!("{made:?}") };
        assert_eq!(lines.len(), 3, "closed: {lines:?}");
        assert!((lines[2][1][0] - lines[0][0][0]).abs() < 1e-9 && (lines[2][1][1] - lines[0][0][1]).abs() < 1e-9);
        let _ = app.update(made);
        // a mask: a click on its first point closes it
        let _ = app.update(Message::DrawTool(Some(DrawKind::Mask)));
        let mut state = MarksState::default();
        let mut made = None;
        for q in [[5.0, 1.0], [7.0, 1.0], [7.0, 3.0], [5.0, 3.0], [5.0, 1.0]] {
            made = message(press(&layer(&app), &mut state, on_screen(&app, q))).or(made);
        }
        let made = made.expect("a mask");
        assert!(matches!(&made, Message::AddShape(_, DrawKind::Mask, lines) if lines.len() == 4), "{made:?}");
        let _ = app.update(made);
        let shapes = app.document.view_shapes(&plan);
        assert_eq!(shapes.iter().map(|s| (s.kind, s.count)).collect::<Vec<_>>(), [(ShapeKind::Region, 3), (ShapeKind::Mask, 4)]);
        assert!(shapes.iter().all(|s| s.kind.fills()));
        // a region can be hatched in place of filled in, in one step
        use crate::app::drawings::clip_edit::ClipEdit;
        use crate::document::Hatch;
        let first = shapes[0].first;
        app.pick_mark(Some(MarkPick::Line(first)));
        let hatched = ShapeKind::Hatched(Hatch::Crossed);
        let _ = app.update(Message::ClipEdit(ClipEdit::Fill(hatched)));
        assert_eq!(app.document.view_shapes(&plan)[0].kind, hatched);
        assert_eq!(ShapeKind::from_key(hatched.key()), Some(hatched));
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_shapes(&plan)[0].kind, ShapeKind::Region);
        app.pick_mark(None);
        // both are kept by name in a file
        assert_eq!((ShapeKind::from_key("region"), ShapeKind::from_key("mask")), (Some(ShapeKind::Region), Some(ShapeKind::Mask)));
        // a line of one picks the whole of it, and it is removed as one
        let _ = app.update(Message::DrawTool(None));
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(0))));
        let _ = app.update(Message::RemoveMark);
        assert_eq!(app.document.view_shapes(&plan).iter().map(|s| s.kind).collect::<Vec<_>>(), [ShapeKind::Mask]);
    }

    #[test]
    fn an_image_is_laid_on_a_floor_plan_picked_dragged_sized_and_removed() {
        let (mut app, plan) = plan_shown();
        // a PNG of 192 x 96 dots: at 96 dots an inch and the view's scale it is 2 x 1 inches of paper
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(192, 96, image::Rgba([200, 30, 30, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let _ = app.update(Message::ImageRead(plan.clone(), png));
        let scale = app.document.view_scale(&plan).unwrap();
        let [lo, hi] = app.document.view_images(&plan)[0].bounds;
        assert!(((hi[0] - lo[0]) - 2.0 * 0.0254 * scale).abs() < 1e-9 && ((hi[1] - lo[1]) - 0.0254 * scale).abs() < 1e-9, "{lo:?} {hi:?}");
        assert_eq!(app.mark_pick, Some(MarkPick::Image(0)), "picked, to put it in its place");
        // no image: a file that is none says so and lays nothing
        let _ = app.update(Message::ImageRead(plan.clone(), b"not an image".to_vec()));
        assert_eq!(app.document.view_images(&plan).len(), 1);
        // a known place, to drag from
        let _ = app.update(Message::PlaceImage(plan.clone(), 0, [[1.0, 1.0], [3.0, 2.0]]));
        let marks = layer(&app);
        assert_eq!(marks.mark_at(&marks.screen(bounds()), on_screen(&app, [2.0, 1.5])), Some(MarkPick::Image(0)));
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: Point::ORIGIN });
        let up = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        // a drag on it moves it: taken at its middle, let go a metre to the right and half up
        let mut state = MarksState::default();
        assert!(press(&marks, &mut state, on_screen(&app, [2.0, 1.5])).is_some());
        let drag = message(canvas::Program::update(&marks, &mut state, &moved, bounds(), mouse::Cursor::Available(on_screen(&app, [3.0, 2.0])))).expect("a move");
        let _ = app.update(drag);
        let _ = canvas::Program::update(&layer(&app), &mut state, &up, bounds(), mouse::Cursor::Available(Point::ORIGIN));
        let [lo, hi] = app.document.view_images(&plan)[0].bounds;
        assert!((lo[0] - 2.0).abs() < 0.01 && (lo[1] - 1.5).abs() < 0.01 && (hi[0] - 4.0).abs() < 0.01 && (hi[1] - 2.5).abs() < 0.01, "{lo:?} {hi:?}");
        // its upper right corner dragged out: twice as large, its lower left where it was
        let marks = layer(&app);
        let (_, corners) = marks.image_corners().expect("its corners");
        assert!(press(&marks, &mut state, on_screen(&app, corners[2])).is_some());
        let size = message(canvas::Program::update(&marks, &mut state, &moved, bounds(), mouse::Cursor::Available(on_screen(&app, [6.0, 3.0])))).expect("a size");
        let _ = app.update(size);
        let [lo, hi] = app.document.view_images(&plan)[0].bounds;
        assert!((lo[0] - 2.0).abs() < 0.01 && (lo[1] - 1.5).abs() < 0.01 && (hi[0] - 6.0).abs() < 0.02 && (hi[1] - 3.5).abs() < 0.02, "{lo:?} {hi:?}");
        // a file keeps it, where it lies
        let nodes = app.document.ifcx_drawing_nodes();
        let node = nodes.iter().find(|n| n["path"].as_str() == Some(&*plan)).expect("the plan's node");
        let kept = crate::raster::PlacedImage::read_all(node["attributes"]["o3v::view::plan"].get("images"));
        assert!(kept.len() == 1 && kept[0].bounds == [lo, hi] && kept[0].pixels == [192, 96]);
        // Delete takes it off
        let _ = app.update(Message::RemoveMark);
        assert!(app.document.view_images(&plan).is_empty() && app.mark_pick.is_none());
    }

    #[test]
    fn the_dimension_tool_measures_level_or_plumb_unless_it_is_set_to_aligned() {
        let (mut app, plan) = plan_shown();
        assert!(!app.dimension_aligned, "linear as it starts");
        // two points 6 m apart in x and 4 cm in y: 6 m, level
        let _ = app.update(Message::AddDimension(plan.clone(), [1.0, 1.0], [7.0, 1.04]));
        let d = app.document.view_marks(&plan).unwrap().0[0].clone();
        assert_eq!(d.axis(), [1.0, 0.0]);
        assert!((d.length() - 6.0).abs() < 1e-9, "{}", d.length());
        // set to aligned: along the line between the points
        let _ = app.update(Message::EndDimensionChain);
        let _ = app.update(Message::DimensionAligned(true));
        let _ = app.update(Message::AddDimension(plan.clone(), [1.0, 3.0], [7.0, 3.04]));
        let d = app.document.view_marks(&plan).unwrap().0[1].clone();
        assert!((d.length() - 6.0f64.hypot(0.04)).abs() < 1e-9 && d.axis()[1] > 0.0, "{} {:?}", d.length(), d.axis());
    }

    #[test]
    fn a_text_is_placed_with_a_click_picked_dragged_and_reworded() {
        let (mut app, plan) = plan_shown();
        let _ = app.update(Message::NoteTool(true));
        let _ = app.update(Message::NoteText("Kitchen".into()));
        let marks = layer(&app);
        let placed = message(press(&marks, &mut MarksState::default(), on_screen(&app, [2.0, 3.0]))).expect("a text");
        let Message::AddNote(v, at, wording) = &placed else { panic!("{placed:?}") };
        assert!(*v == plan && (at[0] - 2.0).abs() < 1e-3 && (at[1] - 3.0).abs() < 1e-3 && wording == "Kitchen", "{placed:?}");
        let _ = app.update(placed);
        assert_eq!(app.document.view_notes(&plan).unwrap()[0].text, "Kitchen");
        // without a tool: a press on it picks it and a drag moves it
        let _ = app.update(Message::NoteTool(false));
        let marks = layer(&app);
        let mut state = MarksState::default();
        let on_it = on_screen(&app, [2.0, 3.0]) + iced::Vector::new(6.0, -5.0);
        let pick = message(press(&marks, &mut state, on_it));
        assert!(matches!(pick, Some(Message::PickMark(Some(MarkPick::Note(0))))), "{pick:?}");
        let _ = app.update(pick.unwrap());
        assert_eq!(app.note_text, "Kitchen", "its wording to edit");
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: Point::ORIGIN });
        let to = on_screen(&app, [4.0, 1.0]) + iced::Vector::new(6.0, -5.0);
        assert!(message(canvas::Program::update(&marks, &mut state, &moved, bounds(), mouse::Cursor::Available(to))).is_none());
        let up = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let drag = message(canvas::Program::update(&marks, &mut state, &up, bounds(), mouse::Cursor::Available(to))).expect("a move");
        let _ = app.update(drag);
        let note = &app.document.view_notes(&plan).unwrap()[0];
        assert!((note.at[0] - 4.0).abs() < 1e-3 && (note.at[1] - 1.0).abs() < 1e-3, "{note:?}");
        let _ = app.update(Message::NoteText("Kitchen 12 m2".into()));
        assert_eq!(app.document.view_notes(&plan).unwrap()[0].text, "Kitchen 12 m2");
        // a press beside it lets go of it without taking the click from the model
        let marks = layer(&app);
        let beside = press(&marks, &mut MarksState::default(), on_screen(&app, [7.0, 4.5]));
        let (beside, _, status) = beside.expect("lets go").into_inner();
        assert!(matches!(beside, Some(Message::PickMark(None))));
        assert_eq!(status, iced::event::Status::Ignored);
        // and a sheet the plan is on shows it
        let _ = app.update(Message::NewSheet("Sheet"));
        let sheet = Arc::<str>::from(app.document.sheets()[0].path.as_str());
        let _ = app.update(Message::PlaceOnSheet(sheet, plan.clone()));
        assert_eq!(app.marks_layer(app.theme.palette(), Language::English).map(|m| m.notes.len()), None, "no tab over the sheet");
    }

    #[test]
    fn a_plan_drawn_on_paper_marks_the_grid_lines_picked_and_locked() {
        let g = |name: &str, a: [f32; 2], b: [f32; 2]| crate::model::GridLine { name: name.into(), a: [a[0], a[1], 0.0], b: [b[0], b[1], 0.0], rise: 0.0, bare: [false; 2] };
        let (mut app, _) = plan_shown_with(vec![g("A", [-1.0, 1.0], [9.0, 1.0]), g("B", [-1.0, 4.0], [9.0, 4.0])]);
        assert!(app.drawing_on_paper);
        // none to begin with
        let marks = layer(&app);
        assert!(marks.picked_grids.is_empty() && marks.locked_grids.is_empty());
        // the second picked; a grid line of the modelled project locked
        app.set_picked_grids(vec![1]);
        let index = app.modeller.model.add_grid(glam::DVec2::new(2.0, -1.0), glam::DVec2::new(2.0, 6.0)).unwrap();
        app.modeller.model.lock_grid(index, true).unwrap();
        let marks = layer(&app);
        assert_eq!(marks.picked_grids, ["B"]);
        assert_eq!(marks.locked_grids, ["1"]);
    }

    /// The room of `plan_shown` with a section across it in the tab, as the Modeller shows it, the
    /// project zero 1.25 m above NAP.
    fn section_shown() -> (App, Arc<str>) {
        let (mut app, _) = plan_shown();
        app.modeller.in_modeller = true;
        let _ = app.update(Message::ReferenceHeight("1.25".into()));
        let section: Arc<str> = app.document.add_section("Section A", [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap().into();
        let _ = app.update(Message::OpenPlan(section.clone()));
        if let Some((_, to, _)) = app.anim.take() {
            app.camera = to;
        }
        (app, section)
    }

    fn level_named(app: &App, name: &str) -> Option<crate::document::Level> {
        app.document.levels().iter().find(|l| l.name == name).cloned()
    }

    /// Where the line of level `name` is on screen, in the middle of the drawing.
    fn on_level(app: &App, name: &str) -> (f32, f32) {
        let z = level_named(app, name).unwrap().elevation;
        let at = on_screen(app, [4.0, z]);
        (at.x, at.y)
    }

    #[test]
    fn a_click_on_a_level_line_of_a_section_picks_the_level_and_shows_its_properties() {
        let (mut app, section) = section_shown();
        assert_eq!(layer(&app).level_hits.len(), 2);
        let sent = app.click_marks(&[on_level(&app, "01")]).unwrap();
        assert!(sent.iter().any(|m| m.starts_with("PickLevel")), "{sent:?}");
        let first = level_named(&app, "01").unwrap();
        assert_eq!(app.picked_level.as_deref(), Some(first.path.as_str()));
        assert_eq!(app.modeller.level_edit.as_ref().map(|f| (f.name.as_str(), f.elevation.as_str())), Some(("01", "3.000")));
        assert_eq!(layer(&app).picked_level.as_deref(), Some("01"));
        assert!(app.view_mark_properties(app.theme.palette(), Language::English).is_some());
        assert_eq!(app.shown_view(), Some(&*section));
        // the NAP height is the peil and the project zero's height above NAP: 3.000 + 1.250
        assert_eq!(app.document.level_label(first.elevation), "+3.000");
        assert_eq!(bim_core::nap::level_label(first.elevation, app.document.reference_height(), bim_core::LevelBasis::Nap), "NAP +4.250");
        // a click past the lines lets it go; picking a mark does too
        let _ = app.click_marks(&[(5.0, 5.0)]);
        assert_eq!(app.picked_level, None);
    }

    #[test]
    fn the_name_and_elevation_of_a_level_picked_on_a_section_change_in_one_step() {
        let (mut app, _) = section_shown();
        let before = app.document.levels().to_vec();
        let _ = app.click_marks(&[on_level(&app, "01")]);
        let _ = app.update(Message::LevelEdit(suite_modeller::levels::LevelEditMessage::Name("Roof".into())));
        let _ = app.update(Message::LevelEdit(suite_modeller::levels::LevelEditMessage::Elevation("3,4".into())));
        let _ = app.update(Message::LevelEdit(suite_modeller::levels::LevelEditMessage::Apply));
        let roof = level_named(&app, "Roof").expect("renamed");
        assert!((roof.elevation - 3.4).abs() < 1e-9);
        assert_eq!(app.picked_level.as_deref(), Some(roof.path.as_str()), "it stays picked");
        assert!(app.modeller.level_edit.as_ref().is_some_and(|f| f.name == "Roof"));
        app.undo_step();
        assert_eq!(app.document.levels(), before.as_slice(), "one step takes the rename and the move back");
        app.redo_step();
        assert!(level_named(&app, "Roof").is_some());
    }

    #[test]
    fn copying_a_picked_level_makes_a_level_above_or_below_it_in_one_step() {
        let (mut app, _) = section_shown();
        let before = app.document.levels().to_vec();
        let _ = app.click_marks(&[on_level(&app, "01")]);
        // Copy: a typed distance in millimetres, downward
        let _ = app.update(Message::Transform(crate::app::kinds::modeller::transform::TransformKind::Copy));
        assert_eq!(app.level_copy.as_deref(), Some(""));
        assert!(layer(&app).level_copying && app.modeller.transform.is_none(), "the copy of the level, not of elements");
        let _ = app.update(Message::LevelCopyText("-1500".into()));
        let _ = app.update(Message::LevelCopyApply);
        let down = level_named(&app, "01 copy").expect("a copy with a name of its own");
        assert!((down.elevation - 1.5).abs() < 1e-9);
        assert_eq!(app.level_copy, None);
        assert_eq!(app.picked_level.as_deref(), Some(down.path.as_str()), "the copy is picked");
        app.undo_step();
        assert_eq!(app.document.levels(), before.as_slice(), "one step takes the copy back");
        // a click on the drawing gives the height, upward
        let _ = app.click_marks(&[on_level(&app, "01")]);
        let _ = app.update(Message::Transform(crate::app::kinds::modeller::transform::TransformKind::Copy));
        let above = on_screen(&app, [4.0, 5.0]);
        let sent = app.click_marks(&[(above.x, above.y)]).unwrap();
        assert!(sent.iter().any(|m| m.starts_with("LevelCopyAt")), "{sent:?}");
        let up = level_named(&app, "01 copy").expect("copied again");
        assert!((up.elevation - 5.0).abs() < 0.05, "{}", up.elevation);
        // Esc lets go of a copy under way
        let _ = app.update(Message::Transform(crate::app::kinds::modeller::transform::TransformKind::Copy));
        assert!(app.level_copy.is_some());
        let _ = app.update(Message::LevelCopyCancel);
        assert_eq!(app.level_copy, None);
    }

    #[test]
    fn a_level_added_in_the_app_is_removed_with_delete_in_one_step_and_one_of_the_model_stays() {
        let (mut app, _) = section_shown();
        let _ = app.click_marks(&[on_level(&app, "01")]);
        let _ = app.update(Message::DeletePicked);
        assert!(level_named(&app, "01").is_some(), "a level of the model stays");
        let _ = app.update(Message::Transform(crate::app::kinds::modeller::transform::TransformKind::Copy));
        let _ = app.update(Message::LevelCopyText("1000".into()));
        let _ = app.update(Message::LevelCopyApply);
        let with_copy = app.document.levels().to_vec();
        assert_eq!(with_copy.len(), 3);
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.document.levels().len(), 2);
        assert_eq!(app.picked_level, None);
        app.undo_step();
        assert_eq!(app.document.levels(), with_copy.as_slice(), "one step brings it back");
    }

    #[test]
    fn a_spot_elevation_says_its_height_on_the_basis_chosen_and_keeps_it() {
        let (mut app, section) = section_shown();
        let text = |app: &App| app.document.view_notes(&section).unwrap().iter().map(|n| n.text.clone()).collect::<Vec<_>>();
        let _ = app.update(Message::LevelTool(true));
        let _ = app.update(Message::SpotBasis(Some(bim_core::LevelBasis::Nap)));
        let _ = app.update(Message::AddLevelMark(section.clone(), [1.0, 2.7]));
        assert_eq!(text(&app), ["NAP +3.950"]);
        // another mark on the document's basis (the project zero)
        let _ = app.update(Message::SpotBasis(None));
        let _ = app.update(Message::AddLevelMark(section.clone(), [2.0, 2.7]));
        assert_eq!(text(&app), ["NAP +3.950", "+2.700"]);
        // the choice of a mark is changed in its properties, in one step
        let _ = app.update(Message::LevelMarkBasis(section.clone(), 1, bim_core::LevelBasis::Both));
        assert_eq!(text(&app)[1], "+2.700 = NAP +3.950");
        app.undo_step();
        assert_eq!(text(&app)[1], "+2.700");
        app.redo_step();
        // it keeps its basis when it moves and when the project zero is set anew
        let _ = app.update(Message::MoveNote(section.clone(), 0, [1.0, 1.0]));
        assert_eq!(text(&app)[0], "NAP +2.250");
        let _ = app.update(Message::ReferenceHeight("0.5".into()));
        assert_eq!(text(&app), ["NAP +1.500", "+2.700 = NAP +3.200"]);
        // the document's own basis, chosen anew, is for every mark
        let _ = app.update(Message::LevelBasis(bim_core::LevelBasis::Peil));
        assert_eq!(text(&app), ["+1.000", "+2.700"]);
        // the picked mark offers the choice
        let _ = app.update(Message::PickMark(Some(MarkPick::Note(0))));
        assert!(app.view_mark_properties(app.theme.palette(), Language::English).is_some());
    }
}
