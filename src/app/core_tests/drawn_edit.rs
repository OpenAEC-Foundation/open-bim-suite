use suite_app::app::drawings::drawn_edit::*;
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
            assert!(crate::b2::has(kind.icon()) && !kind.hint(Language::Dutch, true).is_empty() && !kind.label(Language::English).is_empty());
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
    fn a_box_and_two_clicks_stretch_what_is_drawn_and_picked_lines_join() {
        use crate::app::marks::DrawKind;
        use crate::app::modeller::transform::TransformKind;
        use crate::app::Message;
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        let _ = app.update(Message::Transform(TransformKind::Stretch));
        assert!(app.modeller.transform.is_none(), "in 3D there is nothing to stretch");
        let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        app.anim = None;
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = glam::Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Rectangle, DrawKind::Rectangle.shape_lines(&[[0.0, 0.0], [8.0, 6.0]])));
        let screen = |app: &App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let click = |app: &mut App, x: f64, y: f64| {
            let (x, y) = screen(app, x, y);
            let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        };
        let boxed = |app: &mut App, a: (f64, f64), b: (f64, f64)| {
            let ((x0, y0), (x1, y1)) = (screen(app, a.0, a.1), screen(app, b.0, b.1));
            let _ = app.update(Message::Navigate(crate::viewport::Navigate::Box { x0, y0, x1, y1, width: 1000.0, height: 800.0, done: true, add: false }));
        };
        let _ = app.update(Message::Transform(TransformKind::Stretch));
        // a click before there is a box takes nothing, and a box over nothing waits for another
        click(&mut app, 20.0, 10.0);
        boxed(&mut app, (20.0, 10.0), (24.0, 12.0));
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.is_empty() && t.ends.is_empty()));
        // the right side: it goes 5 m along, the left side stays
        boxed(&mut app, (6.0, -2.0), (10.0, 8.0));
        assert_eq!(app.modeller.transform.as_ref().map(|t| t.ends.len()), Some(4));
        click(&mut app, 20.0, 10.0);
        let before = app.document.view_lines(&plan).to_vec();
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Hover { x: screen(&app, 25.0, 10.0).0, y: screen(&app, 25.0, 10.0).1, width: 1000.0, height: 800.0 }));
        assert_eq!(app.placing_overlay(iced::Color::BLACK).map(|o| o.faces.len()), Some(4), "three sides and the way it goes");
        click(&mut app, 25.0, 10.0);
        assert!(app.modeller.transform.is_none());
        let after = app.document.view_lines(&plan).to_vec();
        assert!((after[0][1][0] - 13.0).abs() < 1e-3 && after[0][0] == before[0][0] && after[3] == before[3], "{after:?}");
        // one step to take back
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_lines(&plan), before);
        // two lines that meet become one thing; with one that does not, nothing changes
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, vec![[[20.0, 0.0], [22.0, 0.0]]]));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, vec![[[22.0, 3.0], [22.0, 0.0]]]));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, vec![[[30.0, 3.0], [30.0, 0.0]]]));
        app.set_lines_picked(vec![4, 6]);
        let _ = app.update(Message::JoinDrawn);
        assert!(matches!(app.status, crate::app::Status::Error(_)) && app.document.view_lines(&plan).len() == 7);
        app.set_lines_picked(vec![4, 5]);
        let _ = app.update(Message::JoinDrawn);
        assert_eq!(app.document.view_shapes(&plan).iter().map(|s| s.run()).collect::<Vec<_>>(), [0..4, 5..7]);
        assert_eq!(app.lines_picked(), [5]);
        // Lengthen: 500 mm more at the loose end clicked
        let _ = app.update(Message::PairEdit(PairKind::Lengthen));
        let _ = app.update(Message::PairSize("500".into()));
        click(&mut app, 30.0, 2.9);
        assert_eq!(app.document.view_lines(&plan)[4], [[30.0, 3.5], [30.0, 0.0]]);
    }

    #[test]
    fn what_is_drawn_is_copied_grouped_broken_and_its_texts_replaced_each_as_one_step() {
        use crate::app::drawings::clip_edit::{ClipEdit, FindEvent};
        use crate::app::marks::DrawKind;
        use crate::app::Message;
        use crate::document::ShapeKind;
        let mut app = App::default();
        app.new_model("Level 0");
        app.modeller.in_modeller = true;
        app.viewport_size = (1000.0, 800.0);
        let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        app.anim = None;
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = glam::Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
        let edit = |app: &mut App, e: ClipEdit| {
            let _ = app.update(Message::ClipEdit(e));
        };
        let find = |app: &mut App, e: FindEvent| {
            let _ = app.update(Message::ClipEdit(ClipEdit::Find(e)));
        };
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::LShape, DrawKind::LShape.shape_lines(&[[0.0, 0.0], [4.0, 3.0], [1.0, 1.0]])));
        assert_eq!(app.document.shape_of(&plan, 0), (0..6, Some(ShapeKind::Polyline)));
        assert!(DrawKind::LShape.shape_lines(&[[0.0, 0.0], [4.0, 3.0], [5.0, 1.0]]).is_empty(), "an inner corner outside it");
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, vec![[[10.0, 0.0], [14.0, 0.0]]]));
        let _ = app.update(Message::AddNote(plan.clone(), [2.0, 0.5], "Wall".into()));
        // all of it picked, and let go again
        edit(&mut app, ClipEdit::SelectAll);
        assert_eq!((app.lines_picked(), app.marks_picked()), (vec![0, 6], vec![MarkPick::Note(0)]));
        edit(&mut app, ClipEdit::Deselect);
        assert!(app.lines_picked().is_empty() && !app.can_copy_drawn() && !app.can_paste_drawn());
        // copied and pasted: beside it, picked, one step to take back
        edit(&mut app, ClipEdit::SelectAll);
        edit(&mut app, ClipEdit::Copy);
        edit(&mut app, ClipEdit::Paste);
        assert_eq!((app.lines_picked(), app.document.view_lines(&plan).len(), app.document.view_notes(&plan).unwrap().len()), (vec![7, 13], 14, 2));
        let beside = app.document.view_lines(&plan)[7][0];
        assert!(beside[0] > 0.0 && beside[1] < 0.0, "{beside:?}");
        let _ = app.update(Message::Undo);
        assert_eq!((app.document.view_lines(&plan).len(), app.document.view_notes(&plan).unwrap().len()), (7, 1));
        // a group is picked as one; taken back, it is loose
        app.set_lines_picked(vec![0, 6]);
        edit(&mut app, ClipEdit::Group);
        assert_eq!((app.lines_picked(), app.document.shape_of(&plan, 3)), (vec![0], (0..7, Some(ShapeKind::Group))));
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.shape_of(&plan, 6), (6..7, None));
        let _ = app.update(Message::Redo);
        assert_eq!(app.document.shape_of(&plan, 6), (0..7, Some(ShapeKind::Group)));
        app.set_lines_picked(vec![2]);
        let _ = app.update(Message::ExplodeDrawn);
        assert_eq!((app.document.shape_of(&plan, 6), app.document.shape_of(&plan, 2)), ((6..7, None), (0..6, Some(ShapeKind::Polyline))));
        // Break: the line loses what lies between the two clicks
        let click = |app: &mut App, x: f64, y: f64| {
            let (x, y) = app.on_screen(glam::DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
            let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        };
        let _ = app.update(Message::PairEdit(PairKind::Break));
        click(&mut app, 11.0, 0.0);
        click(&mut app, 13.0, 0.0);
        let lines = app.document.view_lines(&plan);
        assert!(lines.len() == 8 && (lines[6][1][0] - 11.0).abs() < 1e-3 && (lines[7][0][0] - 13.0).abs() < 1e-3, "{lines:?}");
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_lines(&plan).len(), 7);
        let _ = app.update(Message::Escape);
        // cut goes, and comes back on another view where it was
        app.set_lines_picked(vec![0]);
        edit(&mut app, ClipEdit::Cut);
        assert_eq!(app.document.view_lines(&plan).len(), 1);
        // the texts
        find(&mut app, FindEvent::Open);
        find(&mut app, FindEvent::Text("wall".into()));
        assert_eq!(app.texts_found(), 1);
        let mut card = crate::app::tests::test_ui_of(iced::Size::new(600.0, 400.0), app.find_text_card(app.theme.palette(), Language::English).expect("open"));
        assert!(card.find("1 found").is_ok());
        drop(card);
        find(&mut app, FindEvent::By("Floor".into()));
        find(&mut app, FindEvent::Replace);
        assert_eq!((app.document.view_notes(&plan).unwrap()[0].text.as_str(), app.find_text.as_ref().unwrap().done), ("Floor", Some(1)));
        find(&mut app, FindEvent::Close);
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_notes(&plan).unwrap()[0].text, "Wall");
    }

    #[test]
    fn a_component_of_the_library_is_chosen_and_laid_on_a_drawing_as_one_step() {
        use crate::app::marks::DrawKind;
        use crate::app::Message;
        let mut app = App::default();
        app.new_model("Level 0");
        app.modeller.in_modeller = true;
        app.viewport_size = (1000.0, 800.0);
        let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
        let _ = app.update(Message::DrawTool(app.component_tool()));
        assert!(matches!(app.draw_tool, Some(DrawKind::Component(_))));
        // the list in the pane is that of what is typed, and the one pressed is placed
        let _ = app.update(Message::ComponentFind("betonanker m10".into()));
        let mut ui = crate::app::tests::test_ui(&app, iced::Size::new(1400.0, 2000.0));
        let id = "gen-betonanker-m10";
        let name = bim_library::component::item(id).unwrap().component.name.clone();
        ui.click(name.as_str()).expect("it is in the list");
        let messages: Vec<Message> = ui.into_messages().collect();
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!(app.draw_tool, Some(DrawKind::Component(id)));
        // it follows the pointer, and is laid with its lower left corner on the click
        let kind = DrawKind::Component(id);
        let lines = kind.shape_lines(&[[2.0, 1.0]]);
        assert!(kind.clicks() == Some(1) && lines.iter().flatten().all(|q| q[0] >= 2.0 - 1e-9 && q[1] >= 1.0 - 1e-9));
        let _ = app.update(Message::AddShape(plan.clone(), kind, lines.clone()));
        assert_eq!((app.document.view_lines(&plan), app.document.component_of(&plan, 0).as_deref()), (&lines[..], Some(id)));
        // the tool goes on, and starts with the same one when it is taken again
        let _ = app.update(Message::DrawTool(None));
        assert_eq!(app.component_tool(), Some(kind));
        let _ = app.update(Message::Undo);
        assert!(app.document.view_lines(&plan).is_empty());
    }

    #[test]
    fn a_block_is_made_placed_and_changed_and_every_placement_follows_in_one_step() {
        use crate::app::drawings::blocks::BlockMessage;
        use crate::app::marks::DrawKind;
        use crate::app::Message;
        let mut app = App::default();
        app.new_model("Level 0");
        app.modeller.in_modeller = true;
        app.viewport_size = (1000.0, 800.0);
        let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
        let _ = app.update(Message::AddLines(plan.clone(), vec![[[1.0, 1.0], [2.0, 1.0]], [[2.0, 1.0], [2.0, 2.0]]]));
        // nothing picked: nothing to make a block of
        assert!(!app.block_can_begin());
        app.set_lines_picked(vec![0, 1]);
        let _ = app.update(Message::Block(BlockMessage::Begin));
        assert_eq!(app.draw_tool, Some(DrawKind::BlockBase));
        let _ = app.update(Message::Block(BlockMessage::Make(plan.clone(), [1.0, 1.0])));
        // one thing now, picked as a whole
        assert_eq!((app.document.blocks_on(&plan), app.lines_picked(), app.draw_tool), (vec![(0..2, 1)], vec![0], None));
        let _ = app.update(Message::Block(BlockMessage::Tool(None)));
        assert_eq!(app.draw_tool, Some(DrawKind::Block(1)));
        let _ = app.update(Message::Block(BlockMessage::Place(plan.clone(), 1, [5.0, 0.0])));
        assert_eq!((app.document.block_places(1), app.draw_tool), (2, Some(DrawKind::Block(1))));
        // opened in a tab of its own; a line more there is one more in both places, one step back
        let _ = app.update(Message::Block(BlockMessage::Edit(1)));
        let own = std::sync::Arc::<str>::from(app.document.block(1).unwrap().view);
        assert_eq!((app.shown_view(), app.draw_tool), (Some(&*own), None));
        let _ = app.update(Message::AddLines(own.clone(), vec![[[0.0, 0.0], [0.0, 3.0]]]));
        assert_eq!(app.document.blocks_on(&plan), [(0..3, 1), (3..6, 1)]);
        assert_eq!(app.document.view_lines(&plan)[5], [[5.0, 0.0], [5.0, 3.0]]);
        let _ = app.update(Message::Undo);
        assert_eq!((app.document.blocks_on(&plan), app.document.view_lines(&own).len()), (vec![(0..2, 1), (2..4, 1)], 2));
        let _ = app.update(Message::Redo);
        assert_eq!(app.document.blocks_on(&plan).len(), 2);
        assert_eq!(app.document.view_lines(&plan).len(), 6);
        let shows = |app: &App, words: &str| crate::app::tests::test_ui(app, iced::Size::new(1400.0, 900.0)).find(words).is_ok();
        let finish = crate::app::standalone_language().text("Klaar", "Finish");
        assert!(shows(&app, finish), "on its own view it can be finished");
        // done: back on the drawing it was opened from
        let _ = app.update(Message::Block(BlockMessage::Done));
        assert_eq!(app.shown_view(), Some(&*plan));
        // exploded it is loose, and follows no more
        app.set_lines_picked(vec![0]);
        let _ = app.update(Message::ExplodeDrawn);
        assert_eq!(app.document.block_places(1), 1);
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
