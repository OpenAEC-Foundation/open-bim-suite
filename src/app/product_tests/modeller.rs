#![allow(dead_code)]
//! Tests of the modeller crate that drive `update` or the views, or need the hooks of the top, so they run here.

pub mod browser {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::browser::*;
    use crate::app::ext::*;
    use crate::app::{App, Message};
    use openaec_ui::Language;
    use std::sync::Arc;

    use super::modeller_lib::modelling;


    use crate::app::ExplorerTab;

    use glam::DVec2;

    pub fn simulator(app: &App) -> iced_test::Simulator<'_, Message> {
        iced_test::simulator(app.explorer_body(crate::theme::ThemeKind::Light.palette(), Language::English))
    }

    #[test]
    fn the_modeller_has_a_project_tab_that_lists_the_project() {
        let mut app = App::default();
        app.add_demo_building();
        app.keep_model_history();
        // not in the Viewer
        assert!(simulator(&app).find("Project").is_err());
        app.modeller.in_modeller = true;
        let _ = app.update(Message::ExplorerTab(ExplorerTab::Project));
        app.add_grid_line(DVec2::new(0.0, -1.0), DVec2::new(0.0, 7.0)).unwrap();
        let _ = app.document.add_section_of(crate::document::SectionKind::Elevation, "North", [0.0, 8.0], [10.0, 8.0], 20.0);
        let _ = app.document.add_section("Section A", [5.0, -1.0], [5.0, 7.0], 20.0);
        let ui = |app: &App, label: &str| simulator(app).find(label).is_ok();
        // the views and the building components, as the reference modeller's browser has them
        for label in ["Views", "FLOOR PLANS", "ELEVATIONS", "North", "SECTIONS", "Section A", "Building components", "Walls", "Slabs", "Curtain walls", "Connections"] {
            assert!(ui(&app, label), "{label}");
        }
        // the levels and the grid lines are the model explorer's
        for label in ["Level 0", "Grid lines"] {
            assert!(!ui(&app, label), "{label}");
        }
        // the counts: three walls, the joins of either class as one kind
        let counts = app.component_counts();
        assert_eq!(counts.iter().find(|c| c.0 == "IfcWall").map(|c| c.1), Some(3));
        let joins = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Connection).count();
        assert_eq!(counts.iter().filter(|c| matches!(c.0, "IfcElementAssembly" | "IfcRelConnectsElements")).map(|c| c.1).sum::<usize>(), joins);
        assert_eq!(counts.iter().filter(|c| matches!(c.0, "IfcElementAssembly" | "IfcRelConnectsElements")).count(), 1);
    }

    #[test]
    fn a_click_opens_a_levels_plan_picks_a_grid_line_and_selects_a_kind() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        // the level has no floor plan yet: one is made and shown; the next click opens that one
        let _ = app.update(Message::Browser(BrowserMessage::Level(level.clone())));
        assert_eq!(app.document.plans().len(), 1);
        let plan = app.document.plans()[0].path.clone();
        assert_eq!(app.active_plan.as_deref(), Some(plan.as_str()));
        let _ = app.update(Message::Browser(BrowserMessage::Level(level)));
        assert_eq!(app.document.plans().len(), 1);
        // a grid line is picked by its row
        app.add_grid_line(DVec2::new(0.0, -1.0), DVec2::new(0.0, 7.0)).unwrap();
        app.add_grid_line(DVec2::new(-1.0, 2.0), DVec2::new(7.0, 2.0)).unwrap();
        let _ = app.update(Message::Browser(BrowserMessage::Grid(0)));
        assert_eq!(app.picked_modelled_grid(), Some(0));
        // every wall is selected by the row of the walls
        for x in [1.0, 3.0] {
            let form = bim_core::element::PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 };
            app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        }
        let _ = app.update(Message::Browser(BrowserMessage::Class("IfcWall")));
        assert_eq!(app.selected_modelled().len(), 2);
        assert_eq!(app.picked_grid, None, "the grid line is let go");
    }
}

pub mod cursor3d {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::cursor3d::*;
    use suite_modeller::transform::TransformKind;
    use crate::app::App;
    use glam::{DVec3, Vec3};

    use super::modeller_lib::click;

    use suite_modeller::ModelTool;


    use suite_modeller::edit::edit_points;

    use crate::app::Message;

    use crate::viewport::Navigate;

    use bim_core::Shape;

    use glam::DVec2;

    /// A new model in the Modeller, seen from above.
    pub fn modelling() -> App {
        let mut app = super::modeller_lib::modelling();
        app.modeller.in_modeller = true;
        app
    }

    /// Shift and the right button at scene point (x, y) on the ground.
    pub fn place(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Cursor3d { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    }

    pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
        let (p, _) = edit_points(&app.modeller.model.get(bim_core::ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
        (p[0].truncate(), p[1].truncate())
    }

    #[test]
    fn the_cursor_is_placed_shows_and_goes_home() {
        let mut app = modelling();
        assert_eq!(app.modeller.cursor3d, Cursor3d::default());
        assert!(app.cursor3d_overlay().is_some(), "it shows at home too");
        assert!(app.cursor3d_snap().is_none(), "at home it is no snap point");
        place(&mut app, 3.004, 2.0);
        assert_eq!(app.modeller.cursor3d, Cursor3d { at: DVec3::new(3.0, 2.0, 0.0), placed: true, fresh: true });
        assert_eq!(app.cursor3d_overlay().map(|m| m.at), Some(Vec3::new(3.0, 2.0, 0.0)));
        // dragged a little, it moves: where it was does not hold it
        place(&mut app, 3.2, 2.0);
        assert_eq!(app.modeller.cursor3d.at, DVec3::new(3.2, 2.0, 0.0));
        let _ = app.update(Message::Cursor3dHome);
        assert_eq!(app.modeller.cursor3d, Cursor3d::default());
        // not in the Viewer
        app.modeller.in_modeller = false;
        place(&mut app, 3.0, 2.0);
        assert_eq!(app.modeller.cursor3d, Cursor3d::default());
        assert!(app.cursor3d_overlay().is_none());
    }

    #[test]
    fn a_fresh_cursor_is_the_first_point_of_the_next_wall_and_a_snap_point_after() {
        let mut app = modelling();
        place(&mut app, 2.0, 1.0);
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        assert_eq!(app.modeller.points, vec![DVec3::new(2.0, 1.0, 0.0)]);
        assert!(!app.modeller.cursor3d.fresh, "spent");
        click(&mut app, 6.0, 1.0);
        assert_eq!(ends(&app, 1), (DVec2::new(2.0, 1.0), DVec2::new(6.0, 1.0)));
        // the tool taken again starts where the user clicks: the cursor is spent
        app.set_model_tool(None);
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        assert!(app.modeller.points.is_empty());
        app.set_model_tool(None);
        // a column has one click: the cursor does not place it by itself
        place(&mut app, 7.0, 5.0);
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        assert!(app.modeller.points.is_empty() && app.modeller.cursor3d.fresh);
        // but a click near the cursor lands on it: 0.3 m off is 3 px
        click(&mut app, 7.3, 5.2);
        let column = app.modeller.model.iter().find(|e| matches!(e.shape, Shape::Linear(_))).expect("a column");
        let Shape::Linear(c) = column.shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!(c.start.truncate(), DVec2::new(7.0, 5.0));
    }

    #[test]
    fn enter_takes_the_cursor_as_the_base_of_a_move_and_the_centre_of_a_rotate() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        app.set_model_tool(None);
        app.select_modelled(bim_core::ElementId(1));
        // the cursor on the wall's end; Move, Enter: it goes from there with one click
        place(&mut app, 4.0, 0.0);
        app.begin_transform(TransformKind::Move);
        assert_eq!(app.modeller.transform.as_ref().map(|t| t.points.len()), Some(0));
        let _ = app.update(Message::MeasureFinish);
        assert_eq!(app.modeller.transform.as_ref().map(|t| t.points.len()), Some(1));
        click(&mut app, 4.0, 2.0);
        assert_eq!(ends(&app, 1), (DVec2::new(0.0, 2.0), DVec2::new(4.0, 2.0)));
        // a second move asks for its base again
        app.begin_transform(TransformKind::Move);
        assert_eq!(app.modeller.transform.as_ref().map(|t| t.points.len()), Some(0));
        let _ = app.update(Message::Escape);
        // Rotate, Enter: about the cursor at (4, 0); from east to north is a quarter turn
        app.select_modelled(bim_core::ElementId(1));
        app.begin_transform(TransformKind::Rotate);
        let _ = app.update(Message::MeasureFinish);
        assert_eq!(app.modeller.transform.as_ref().map(|t| t.points.clone()), Some(vec![DVec3::new(4.0, 0.0, 0.0)]));
        click(&mut app, 6.0, 0.0);
        click(&mut app, 4.0, 3.0);
        let (a, b) = ends(&app, 1);
        assert!((a - DVec2::new(2.0, -4.0)).length() < 1e-9 && (b - DVec2::new(2.0, 0.0)).length() < 1e-9, "{a} {b}");
    }
}

pub mod curtain {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::curtain::*;
    use crate::app::App;
    use bim_core::{BayPanel, ElementId, Shape, SystemDef};
    use glam::{DVec3};

    use super::modeller_lib::{click, modelling};

    use suite_modeller::ModelTool;


    use crate::app::Message;

    use crate::viewport::Navigate;

    /// A curtain wall of 6 m along x, 3 m high, in bays of 1.5, and its id.
    pub fn wall() -> (App, ElementId) {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
        app.place_message(suite_modeller::placement::PlaceMessage::Field(suite_modeller::placement::PlaceField::Height, "3".into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 0.0);
        app.set_model_tool(None);
        app.modeller.points.clear();
        let id = app.modeller.model.iter().next().unwrap().id;
        (app, id)
    }

    pub fn system(app: &App, id: ElementId) -> SystemDef {
        let Shape::System(s) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        s
    }

    /// A click on the wall's face at `u` along and `v` up, seen from the front.
    pub fn face_click(app: &mut App, u: f64, v: f64, add: bool) {
        let (sx, sy) = app.on_screen(DVec3::new(u, 0.0, v), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add }));
    }

    #[test]
    fn curtain_members_become_regular_lines_without_duplicate_solids() {
        let (mut app, id) = wall();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let count = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.class == "IfcMember").count();
        let n = count(&app);
        let _ = app.update(Message::CurtainTool(CurtainTool::Member));
        face_click(&mut app, 1.5, 0.6, false);
        assert_eq!(count(&app), n - 1);
        let first = app.selected_modelled()[0];
        let linear = |app: &App, id| {
            let Shape::Linear(line) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
            line
        };
        let upright = linear(&app, first);
        assert!((upright.start.x - 1.5).abs() < 1e-6 && upright.end.z > upright.start.z);
        let _ = app.update(Message::CurtainTool(CurtainTool::Member));
        face_click(&mut app, 0.7, 1.5, false);
        assert_eq!(count(&app), n - 2);
        let rail = linear(&app, app.selected_modelled()[0]);
        assert!((rail.end.x - 1.5).abs() < 1e-6 && (rail.start.z - 1.5).abs() < 1e-6);
        let grid = system(&app, id).grid.unwrap();
        assert_eq!(grid.released, vec![(1, None), (0, Some(1))]);
        let encoded = serde_json::to_string(&grid).unwrap();
        assert_eq!(serde_json::from_str::<bim_core::OwnGrid>(&encoded).unwrap(), grid);
    }

    #[test]
    fn grid_lines_are_added_taken_away_and_typed_and_a_bay_gets_a_panel_of_its_own() {
        let (mut app, id) = wall();
        assert_eq!(system(&app, id).grid, None);
        // from above a click on the wall adds an upright line there
        let _ = app.update(Message::CurtainTool(CurtainTool::Line));
        click(&mut app, 2.2, 0.1);
        assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 3.0, 4.5]);
        // from the front: near the foot an upright line, in the middle of a bay near its side a level one
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        face_click(&mut app, 5.2, 0.1, false);
        face_click(&mut app, 0.1, 2.0, false);
        let own = system(&app, id).grid.unwrap();
        assert_eq!((own.along.clone(), own.up.clone()), (vec![1.5, 2.2, 3.0, 4.5, 5.2], vec![1.5, 2.0]));
        // Shift and a click takes the line nearest away
        face_click(&mut app, 3.05, 0.6, true);
        assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 4.5, 5.2]);
        // the Panel tool steps a bay through closed, open and glass again
        let plates = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| matches!(p.class, "IfcPlate" | "IfcCovering" | "IfcDoor")).count();
        let all = plates(&app);
        let _ = app.update(Message::CurtainTool(CurtainTool::Panel));
        face_click(&mut app, 0.7, 0.7, false);
        assert_eq!((system(&app, id).grid.unwrap().panels, plates(&app)), (vec![(0, 0, BayPanel::Solid)], all));
        face_click(&mut app, 0.7, 0.7, false);
        assert_eq!(system(&app, id).grid.unwrap().panels, vec![(0, 0, BayPanel::Door)]);
        assert_eq!(app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.class == "IfcDoor").count(), 1);
        face_click(&mut app, 0.7, 0.7, false);
        assert_eq!((system(&app, id).grid.unwrap().panels, plates(&app)), (vec![(0, 0, BayPanel::Open)], all - 1));
        face_click(&mut app, 0.7, 0.7, false);
        assert_eq!(plates(&app), all);
        // a drag with the Grid line tool moves the line it began on: the one at 4.5 to 4.0
        let _ = app.update(Message::CurtainTool(CurtainTool::Line));
        let (a, b) = (app.on_screen(DVec3::new(4.52, 0.0, 0.8), 1000.0, 800.0).unwrap(), app.on_screen(DVec3::new(4.0, 0.0, 0.9), 1000.0, 800.0).unwrap());
        for done in [false, true] {
            let _ = app.update(Message::Navigate(Navigate::Box { x0: a.0, y0: a.1, x1: b.0, y1: b.1, width: 1000.0, height: 800.0, done, add: false }));
        }
        assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.2, 4.0, 5.2]);
        assert!(app.box_select.is_none());
        let _ = app.update(Message::CurtainTool(CurtainTool::Line));
        // a line is typed where it stands and removed in the properties; one step back each
        let _ = app.update(Message::CurtainTool(CurtainTool::Panel));
        app.select_modelled(id);
        let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::GridAlong(1), "2.4".into()));
        assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.4, 4.0, 5.2]);
        let _ = app.update(Message::RemoveGridLine(false, 0));
        assert_eq!(system(&app, id).grid.unwrap().up, [2.0]);
        let _ = app.update(Message::Undo);
        assert_eq!(system(&app, id).grid.unwrap().up, [1.5, 2.0]);
        app.select_modelled(id);
        // a line closer to the next than a member is wide is refused, and the wall stays
        let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::GridAlong(1), "1.52".into()));
        assert_eq!(system(&app, id).grid.unwrap().along, [1.5, 2.4, 4.0, 5.2]);
        assert!(app.modeller.refusal.is_some(), "and it is told why");
        // Equal bays gives the grid of its spacing back
        let _ = app.update(Message::EqualGrid);
        assert_eq!(system(&app, id).grid, None);
    }
}

pub mod dim_refs {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::edit::edit_points;
    use suite_modeller::transform::Map;
    use crate::app::{App, Message};
    use bim_core::element::PlanarForm;
    use bim_core::{ElementId, PlanarDef, Shape};
    use glam::{DVec2, DVec3};

    use super::modeller_lib::click;

    use suite_modeller::ModelTool;


    use std::sync::Arc;

    /// Two walls along x, at y = 0 and y = 3, in the Modeller, with a floor plan and a dimension
    /// between them at x = 2, from the first wall to the second.
    pub fn dimensioned() -> (App, Arc<str>) {
        let mut app = super::modeller_lib::modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 0.0);
        app.set_model_tool(None);
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 3.0);
        click(&mut app, 6.0, 3.0);
        app.set_model_tool(None);
        let level = app.document.levels()[0].path.clone();
        let plan: Arc<str> = Arc::from(app.document.add_plan(&level).expect("a floor plan").as_str());
        let _ = app.update(Message::AddDimension(plan.clone(), [2.0, 0.0], [2.0, 3.0]));
        app.keep_model_history();
        (app, plan)
    }

    pub fn dimension(app: &App, plan: &str) -> crate::document::Dimension {
        app.document.plan(plan).unwrap().dimensions[0].clone()
    }

    /// Wall `id` with its end at `end`.
    pub fn with_end(app: &App, id: ElementId, end: DVec2) -> bim_core::Element {
        let e = app.modeller.model.get(id).unwrap().clone();
        let grid = app.modeller.model.grid;
        let mut shape = e.shape_in_project(&grid);
        if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { end: its, .. }, .. }) = &mut shape {
            *its = end;
        }
        e.reshaped(&grid, shape)
    }

    #[test]
    fn a_dimension_holds_on_to_the_walls_it_was_clicked_on_and_follows_them() {
        let (mut app, plan) = dimensioned();
        let d = dimension(&app, &plan);
        assert_eq!(d.anchors.map(|a| a.map(|a| (a.element, a.point))), [Some((1, 0)), Some((2, 0))]);
        // 2 m along each wall from its start, on its axis
        assert!(d.anchors.iter().flatten().all(|a| (a.offset[0] - 2.0).abs() < 1e-9 && a.offset[1].abs() < 1e-9));
        // the second wall moved a metre north: the dimension is a metre longer
        app.select_modelled(ElementId(2));
        app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
        let d = dimension(&app, &plan);
        assert_eq!((d.from, d.to), ([2.0, 0.0], [2.0, 4.0]));
        assert!((d.length() - 4.0).abs() < 1e-9);
        // its end dragged, the wall turns: the end stays 2 m along it
        let turned = with_end(&app, ElementId(2), DVec2::new(6.0, 7.0));
        app.modeller.model.replace(turned).unwrap();
        app.show_modelled();
        let d = dimension(&app, &plan);
        let along = DVec2::new(6.0, 3.0).normalize() * 2.0;
        assert!((DVec2::from_array(d.to) - (DVec2::new(0.0, 4.0) + along)).length() < 1e-9, "{:?}", d.to);
    }

    #[test]
    fn an_end_whose_wall_is_gone_is_marked_and_holds_on_again_when_it_comes_back() {
        let (mut app, plan) = dimensioned();
        app.select_modelled(ElementId(2));
        let _ = app.update(Message::DeletePicked);
        let d = dimension(&app, &plan);
        assert_eq!(d.anchors.map(|a| a.map(|a| a.lost)), [Some(false), Some(true)]);
        assert_eq!(d.to, [2.0, 3.0], "it stays where it was");
        let _ = app.update(Message::Undo);
        assert_eq!(dimension(&app, &plan).anchors.map(|a| a.map(|a| a.lost)), [Some(false), Some(false)]);
    }

    #[test]
    fn a_length_typed_moves_the_wall_picked_last_in_one_step() {
        let (mut app, plan) = dimensioned();
        assert!(app.set_dimension_length(&plan, 0, 3.6));
        let (p, _) = edit_points(&app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&app.modeller.model.grid));
        assert!((p[0].y - 3.6).abs() < 1e-9 && (p[1].y - 3.6).abs() < 1e-9, "{p:?}");
        let (first, _) = edit_points(&app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid));
        assert!(first[0].y.abs() < 1e-9, "the wall picked first stays");
        assert!((dimension(&app, &plan).length() - 3.6).abs() < 1e-9);
        app.keep_model_history();
        let _ = app.update(Message::Undo);
        assert!((dimension(&app, &plan).length() - 3.0).abs() < 1e-9, "one step back, and the dimension with it");
        // no length, or a dimension that holds on to nothing: nothing moves
        assert!(!app.set_dimension_length(&plan, 0, 0.0));
        let _ = app.update(Message::AddDimension(plan.clone(), [10.0, 10.0], [12.0, 10.0]));
        assert_eq!(app.document.plan(&plan).unwrap().dimensions[1].anchors, [None, None]);
        assert!(!app.set_dimension_length(&plan, 1, 5.0));
    }

    /// Where wall `id` lies across the plan.
    fn y_of(app: &App, id: u64) -> f64 {
        edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid)).0[0].y
    }

    #[test]
    fn a_dimension_that_divides_equally_keeps_the_wall_between_in_the_middle() {
        let (mut app, plan) = dimensioned();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 8.0);
        click(&mut app, 6.0, 8.0);
        app.set_model_tool(None);
        let _ = app.update(Message::InsertDimensionReference(plan.clone(), 0, [2.0, 8.0]));
        assert_eq!(dimension(&app, &plan).references().filter(|(_, a)| a.is_some()).count(), 3);
        app.keep_model_history();
        let _ = app.update(Message::KeepDimension(plan.clone(), 0, true));
        assert!((y_of(&app, 2) - 4.0).abs() < 1e-9, "{}", y_of(&app, 2));
        let says = |app: &App| {
            let d = dimension(app, &plan);
            let style = app.document.dimension_style(0).clone();
            d.intervals().map(|(_, [a, b])| style.figure(d.interval_value(a, b, &style))).collect::<Vec<_>>()
        };
        assert_eq!(says(&app), ["EQ", "EQ"]);
        // one step back: the wall and the dimension as they were
        let _ = app.update(Message::Undo);
        assert!((y_of(&app, 2) - 3.0).abs() < 1e-9 && dimension(&app, &plan).keep().is_none());
        let _ = app.update(Message::Redo);
        assert!((y_of(&app, 2) - 4.0).abs() < 1e-9 && says(&app) == ["EQ", "EQ"]);
        // the wall at its end moved: the one between follows, in that step
        app.select_modelled(ElementId(3));
        app.transform_elements(&[ElementId(3)], &Map::Shift(DVec3::Y * 2.0), false);
        let _ = app.update(Message::ToggleGrid);
        assert!((y_of(&app, 2) - 5.0).abs() < 1e-9);
        assert_eq!(app.selected_modelled(), [ElementId(3)], "what was selected still is");
        let _ = app.update(Message::Undo);
        assert_eq!([2, 3].map(|id| y_of(&app, id).round()), [4.0, 8.0]);
    }

    #[test]
    fn a_locked_dimension_keeps_two_walls_as_far_apart_whichever_moves() {
        let (mut app, plan) = dimensioned();
        let _ = app.update(Message::KeepDimension(plan.clone(), 0, false));
        for (moved, by, at) in [(1, 1.0, [1.0, 4.0]), (2, -0.5, [0.5, 3.5])] {
            app.transform_elements(&[ElementId(moved)], &Map::Shift(DVec3::Y * by), false);
            let _ = app.update(Message::ToggleGrid);
            assert!([1, 2].map(|id| y_of(&app, id)).iter().zip(at).all(|(a, b)| (a - b).abs() < 1e-9), "{at:?}");
            assert!(!dimension(&app, &plan).broken());
        }
        // along the walls nothing is kept
        app.transform_elements(&[ElementId(1)], &Map::Shift(DVec3::X), false);
        let _ = app.update(Message::ToggleGrid);
        assert!((y_of(&app, 2) - 3.5).abs() < 1e-9);
        // a length typed is what it is locked at from then on
        assert!(app.set_dimension_length(&plan, 0, 4.0));
        let _ = app.update(Message::ToggleGrid);
        assert!((y_of(&app, 1) - 0.5).abs() < 1e-9 && (y_of(&app, 2) - 4.5).abs() < 1e-9);
        // unlocked it only measures
        let _ = app.update(Message::KeepDimension(plan.clone(), 0, false));
        app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::Y), false);
        let _ = app.update(Message::ToggleGrid);
        assert!((y_of(&app, 1) - 0.5).abs() < 1e-9);
    }

    /// The two walls with their floor plan open in its tab (no dimension yet): the plan's name.
    pub(super) fn plan_open() -> (App, Arc<str>) {
        let (mut app, _) = dimensioned();
        let level = app.document.levels()[0].path.clone();
        let _ = app.update(Message::NewPlan(Arc::from(level.as_str())));
        if let Some((_, to, _)) = app.anim.take() {
            app.camera = to;
        }
        for plan in app.document.plans().iter().map(|p| p.path.clone()).collect::<Vec<_>>() {
            while app.document.remove_dimension(&plan, 0) {}
        }
        let plan: Arc<str> = Arc::from(app.shown_view().expect("the plan shows"));
        (app, plan)
    }

    /// Where drawing point `q` of the plan shown is on screen.
    fn at_px(app: &App, q: [f64; 2]) -> (f32, f32) {
        let marks = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).expect("the tab shows");
        let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(app.viewport_size.0, app.viewport_size.1));
        let p = marks.px(&marks.screen(bounds), q).expect("in front of the camera");
        (p.x, p.y)
    }

    fn thickness_of(app: &App, id: u64) -> f64 {
        match app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(p) => p.total_thickness(),
            _ => panic!("no wall"),
        }
    }

    #[test]
    fn a_dimension_to_wall_faces_holds_on_to_the_faces_and_follows_the_thickness() {
        let (mut app, plan) = plan_open();
        let t = thickness_of(&app, 1);
        app.modeller.dimension_reference = suite_modeller::DimensionReference::Faces;
        // clicked 30 mm off each wall's axis, facing each other: the ends go on to the faces
        let _ = app.update(Message::AddDimension(plan.clone(), [2.0, 0.03], [2.0, 2.97]));
        let d = dimension(&app, &plan);
        assert_eq!(d.anchors.map(|a| a.map(|a| a.side)), [Some(1), Some(-1)]);
        assert!((d.from[1] - t / 2.0).abs() < 1e-9 && (d.to[1] - (3.0 - t / 2.0)).abs() < 1e-9, "{d:?}");
        assert!((d.length() - (3.0 - t)).abs() < 1e-9);
        // both walls 0.4 thick: the faces move with them
        for id in [1, 2] {
            let e = app.modeller.model.get(ElementId(id)).unwrap().clone();
            let grid = app.modeller.model.grid;
            let mut shape = e.shape_in_project(&grid);
            if let Shape::Planar(p) = &mut shape {
                p.build_up = None;
                p.thickness = 0.4;
            }
            app.modeller.model.replace(e.reshaped(&grid, shape)).unwrap();
        }
        app.show_modelled();
        let d = dimension(&app, &plan);
        assert!((d.length() - 2.6).abs() < 1e-9, "3 m between the axes, 0.4 thick: 2.6 between the faces, {d:?}");
    }

    #[test]
    fn a_dimension_to_the_centre_line_of_a_wall_goes_on_to_the_axis() {
        let (mut app, plan) = plan_open();
        app.modeller.dimension_reference = suite_modeller::DimensionReference::Centre;
        let _ = app.update(Message::AddDimension(plan.clone(), [2.0, 0.04], [2.0, 2.96]));
        let d = dimension(&app, &plan);
        assert_eq!((d.from, d.to), ([2.0, 0.0], [2.0, 3.0]));
        assert_eq!(d.anchors.map(|a| a.map(|a| a.side)), [Some(0), Some(0)]);
        // clicked as it is: where it was clicked
        app.modeller.dimension_reference = suite_modeller::DimensionReference::AsClicked;
        let _ = app.update(Message::AddDimension(plan.clone(), [3.0, 0.04], [3.0, 2.96]));
        assert_eq!(app.document.plan(&plan).unwrap().dimensions[1].from, [3.0, 0.04]);
    }

    #[test]
    fn a_dimension_to_grid_lines_lies_on_them_and_follows_them() {
        let (mut app, plan) = plan_open();
        app.modeller.model.add_grid(DVec2::new(1.0, -1.0), DVec2::new(1.0, 4.0)).unwrap();
        app.modeller.model.add_grid(DVec2::new(5.0, -1.0), DVec2::new(5.0, 4.0)).unwrap();
        app.modeller.dimension_reference = suite_modeller::DimensionReference::Grids;
        // clicked a little beside each line: the ends are on them
        let _ = app.update(Message::AddDimension(plan.clone(), [1.1, 1.5], [4.9, 1.5]));
        let d = dimension(&app, &plan);
        assert_eq!((d.from, d.to), ([1.0, 1.5], [5.0, 1.5]));
        assert_eq!(d.anchors.map(|a| a.map(|a| a.grid)), [Some(true), Some(true)]);
        assert!((d.length() - 4.0).abs() < 1e-9);
        // the second line moved a metre east: the dimension is a metre longer
        let mut moved = app.modeller.model.grids()[1].clone();
        moved.start.x = 6.0;
        moved.end.x = 6.0;
        app.modeller.model.set_grid(1, moved).unwrap();
        app.show_modelled();
        let d = dimension(&app, &plan);
        assert_eq!((d.from, d.to), ([1.0, 1.5], [6.0, 1.5]));
        // a line is no element: a length typed moves nothing
        assert!(!app.set_dimension_length(&plan, 0, 7.0));
    }

    #[test]
    fn the_lines_a_floor_plan_draws_are_lines_to_land_on() {
        use suite_modeller::snaps::SnapsExt;
        // what the plan cuts is drawn as lines, whatever file it is of: each is there to land on
        let (app, _) = plan_open();
        let cut: Vec<_> = app.face_outlines_except(ElementId(0)).into_iter().filter(|(ring, _, _)| ring.len() == 2).collect();
        assert!(!cut.is_empty(), "the lines of the cut");
        let half = thickness_of(&app, 1) / 2.0;
        assert!(cut.iter().any(|(ring, _, _)| ring.iter().all(|p| (p.y - half).abs() < 1e-4)), "the face of the first wall as the plan draws it");
        // no plan shown: only the elements themselves
        let (app, _) = dimensioned();
        assert!(app.face_outlines_except(ElementId(0)).iter().all(|(ring, _, _)| ring.len() != 2));
    }

    #[test]
    fn a_dimension_clicked_beside_a_grid_line_or_a_face_lands_on_it() {
        let (mut app, plan) = plan_open();
        app.modeller.model.add_grid(DVec2::new(1.0, -1.0), DVec2::new(1.0, 4.0)).unwrap();
        app.modeller.model.add_grid(DVec2::new(5.0, -1.0), DVec2::new(5.0, 4.0)).unwrap();
        app.show_modelled();
        let _ = app.update(Message::DimensionTool(true));
        // a few centimetres beside each grid line, as the tool is from the ribbon (no choice of
        // Grids): the ends are on the lines, and hold on to them
        let clicks = [at_px(&app, [1.03, 1.5]), at_px(&app, [4.96, 1.5])];
        app.click_marks(&clicks).expect("a drawing shows");
        let d = dimension(&app, &plan);
        assert!((d.from[0] - 1.0).abs() < 1e-6 && (d.to[0] - 5.0).abs() < 1e-6, "{:?} {:?}", d.from, d.to);
        assert_eq!(d.anchors.map(|a| a.map(|a| a.grid)), [Some(true), Some(true)]);
        let _ = app.update(Message::EndDimensionChain);
        // beside the faces of the two walls, outside them: on the faces
        let half = thickness_of(&app, 1) / 2.0;
        let clicks = [at_px(&app, [2.0, half + 0.03]), at_px(&app, [2.0, 3.0 - half - 0.03])];
        app.click_marks(&clicks).expect("a drawing shows");
        let d = app.document.plan(&plan).unwrap().dimensions[1].clone();
        assert!((d.from[1] - half).abs() < 1e-5 && (d.to[1] - (3.0 - half)).abs() < 1e-5, "{:?} {:?} for {half}", d.from, d.to);
        assert!((d.length() - (3.0 - 2.0 * half)).abs() < 1e-5, "the clear width between the walls: {}", d.length());
    }

    #[test]
    fn the_dimension_tool_goes_on_with_a_chain_until_it_is_ended() {
        let (mut app, plan) = plan_open();
        let _ = app.update(Message::DimensionTool(true));
        let points: Vec<(f32, f32)> = [[0.0, 1.0], [2.0, 1.0], [5.0, 1.0], [6.0, 1.0]].into_iter().map(|q| at_px(&app, q)).collect();
        // two clicks make the dimension; each click after them adds a reference to it
        app.click_marks(&points[..2]).expect("a drawing shows");
        assert_eq!(app.document.plan(&plan).unwrap().dimensions.len(), 1);
        assert_eq!(app.modeller.dimension_chain.as_ref().map(|(p, i)| (p.clone(), *i)), Some((plan.clone(), 0)));
        app.click_marks(&points[2..]).expect("a drawing shows");
        let made = app.document.plan(&plan).unwrap();
        assert_eq!(made.dimensions.len(), 1, "one dimension line, not a new dimension");
        let lengths: Vec<f64> = made.dimensions[0].intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round()).collect();
        assert_eq!(lengths, [2000.0, 3000.0, 1000.0]);
        // Enter ends the chain: the next two clicks make a dimension of their own
        let _ = app.update(Message::EndDimensionChain);
        assert!(app.modeller.dimension_chain.is_none());
        let two = [at_px(&app, [0.0, 2.0]), at_px(&app, [3.0, 2.0])];
        app.click_marks(&two).expect("a drawing shows");
        assert_eq!(app.document.plan(&plan).unwrap().dimensions.len(), 2);
        // a reference of the chain taken away, the others stay
        assert!(app.document.remove_dimension_reference(&plan, 0, 1));
        let lengths: Vec<f64> = app.document.plan(&plan).unwrap().dimensions[0].intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round()).collect();
        assert_eq!(lengths, [5000.0, 1000.0]);
    }

    #[test]
    fn a_point_added_to_a_chain_holds_on_to_the_wall_it_is_on() {
        let (mut app, plan) = plan_open();
        let _ = app.update(Message::AddDimension(plan.clone(), [0.0, -1.0], [2.0, -1.0]));
        let _ = app.update(Message::InsertDimensionReference(plan.clone(), 0, [3.0, 3.0]));
        let d = dimension(&app, &plan);
        let held: Vec<Option<u64>> = d.references().map(|(_, a)| a.map(|a| a.element)).collect();
        assert_eq!(held, [None, None, Some(2)]);
    }

    /// A section along x = 2 from y = -1 to y = 5 (u = y + 1, v = up), with these dimensions.
    fn sectioned(dimensions: &[([f64; 2], [f64; 2])]) -> (App, Arc<str>) {
        let (mut app, _) = dimensioned();
        let section: Arc<str> = Arc::from(app.document.add_section("Section A", [2.0, -1.0], [2.0, 5.0], 20.0).expect("a section").as_str());
        for (from, to) in dimensions {
            let _ = app.update(Message::AddDimension(section.clone(), *from, *to));
        }
        (app, section)
    }

    fn section_dimension(app: &App, section: &str, index: usize) -> crate::document::Dimension {
        app.document.section(section).unwrap().dimensions[index].clone()
    }

    #[test]
    fn a_dimension_in_a_section_measures_to_the_centre_the_faces_or_the_grids() {
        use suite_modeller::DimensionReference as R;
        // the walls stand at u = 1 and u = 4; clicked 20 mm beside their axes
        let clicked = ([1.02, 1.0], [3.98, 1.0]);
        let measured = |choice: R| {
            let (mut app, section) = sectioned(&[]);
            app.modeller.model.insert_grid(bim_core::GridDef { name: "A".into(), start: glam::DVec2::new(-1.0, 0.1), end: glam::DVec2::new(7.0, 0.1), z_offsets: [0.0; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
            app.modeller.dimension_reference = choice;
            let _ = app.update(Message::AddDimension(section.clone(), clicked.0, clicked.1));
            (app, section)
        };
        let (app, section) = measured(R::Centre);
        let d = section_dimension(&app, &section, 0);
        assert!((d.from[0] - 1.0).abs() < 1e-9 && (d.to[0] - 4.0).abs() < 1e-9, "{d:?}");
        // the faces: they follow the thickness of the wall
        let (mut app, section) = measured(R::Faces);
        let thick = |app: &App| match app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(p) => p.total_thickness(),
            _ => panic!("no wall"),
        };
        let d = section_dimension(&app, &section, 0);
        assert!((d.length() - (3.0 - thick(&app))).abs() < 1e-9, "between the walls: {d:?}");
        app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
        assert!((section_dimension(&app, &section, 0).length() - (4.0 - thick(&app))).abs() < 1e-9);
        // the grid line at y = 0.1 stands at u = 1.1; there is none by the other end
        let (mut app, section) = measured(R::Grids);
        let d = section_dimension(&app, &section, 0);
        assert!((d.from[0] - 1.1).abs() < 1e-9 && d.anchors[0].is_some_and(|a| a.grid) && d.anchors[1].is_none(), "{d:?}");
        app.modeller.model.set_grid(0, bim_core::GridDef { name: "A".into(), start: glam::DVec2::new(-1.0, 0.5), end: glam::DVec2::new(7.0, 0.5), z_offsets: [0.0; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
        app.follow_dimensions();
        assert!((section_dimension(&app, &section, 0).from[0] - 1.5).abs() < 1e-9, "it follows the line");
    }

    fn wall_height(app: &App, id: u64) -> f64 {
        match app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) => height,
            _ => panic!("no wall"),
        }
    }

    #[test]
    fn a_dimension_in_a_section_holds_on_to_the_walls_there_and_follows_them() {
        // from the axis of the wall at y = 0 (u = 1) to that of the wall at y = 3 (u = 4), 1 m up
        let (mut app, section) = sectioned(&[([1.0, 1.0], [4.0, 1.0])]);
        let d = section_dimension(&app, &section, 0);
        assert_eq!(d.anchors.map(|a| a.map(|a| a.element)), [Some(1), Some(2)]);
        assert_eq!((d.from, d.to), ([1.0, 1.0], [4.0, 1.0]), "an end stays where it was clicked");
        assert!((d.length() - 3.0).abs() < 1e-9);
        // the second wall moved a metre north: the dimension is a metre longer
        app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
        let d = section_dimension(&app, &section, 0);
        assert_eq!((d.from, d.to), ([1.0, 1.0], [5.0, 1.0]));
        // the same wall moved a metre up: its end follows up
        app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 0.0, 1.0)), false);
        let d = section_dimension(&app, &section, 0);
        assert_eq!(d.to, [5.0, 2.0]);
        // its wall gone: the end stays and is marked
        app.select_modelled(ElementId(2));
        let _ = app.update(Message::DeletePicked);
        let d = section_dimension(&app, &section, 0);
        assert_eq!(d.anchors.map(|a| a.map(|a| a.lost)), [Some(false), Some(true)]);
        assert_eq!(d.to, [5.0, 2.0]);
    }

    #[test]
    fn a_dimension_in_a_section_follows_a_walls_height() {
        let h = {
            let (app, _) = sectioned(&[]);
            wall_height(&app, 1)
        };
        // from the foot of the wall at y = 0 to its head
        let (mut app, section) = sectioned(&[([1.0, 0.0], [1.0, h])]);
        let d = section_dimension(&app, &section, 0);
        assert_eq!(d.anchors.map(|a| a.map(|a| a.element)), [Some(1), Some(1)]);
        assert_ne!(d.anchors[0].unwrap().point, d.anchors[1].unwrap().point, "the head is a point of its own");
        let e = app.modeller.model.get(ElementId(1)).unwrap().clone();
        let grid = app.modeller.model.grid;
        let mut shape = e.shape_in_project(&grid);
        if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) = &mut shape {
            *height += 0.5;
        }
        app.modeller.model.replace(e.reshaped(&grid, shape)).unwrap();
        app.show_modelled();
        let d = section_dimension(&app, &section, 0);
        assert!((d.length() - (h + 0.5)).abs() < 1e-9, "half a metre higher, {d:?}");
    }

    #[test]
    fn a_length_typed_for_a_dimension_in_a_section_moves_the_wall_along_it() {
        let (mut app, section) = sectioned(&[([1.0, 1.0], [4.0, 1.0])]);
        assert!(app.set_dimension_length(&section, 0, 3.6));
        let (p, _) = edit_points(&app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&app.modeller.model.grid));
        assert!((p[0].y - 3.6).abs() < 1e-9 && (p[1].y - 3.6).abs() < 1e-9 && p[0].z.abs() < 1e-9, "{p:?}");
        assert!((section_dimension(&app, &section, 0).length() - 3.6).abs() < 1e-9);
    }

    #[test]
    fn a_dimension_in_an_elevation_holds_on_follows_and_moves_the_wall() {
        let (mut app, _) = dimensioned();
        app.make_elevations(["North", "East", "South", "West"]);
        // from the east looking west: u runs north, as y does
        let east = app.document.sections().iter().find(|s| s.name == "East").unwrap().clone();
        assert_eq!(east.kind, crate::document::SectionKind::Elevation);
        let path: Arc<str> = Arc::from(east.path.as_str());
        let u = |y: f64| y - east.from[1];
        let _ = app.update(Message::AddDimension(path.clone(), [u(0.0), 1.0], [u(3.0), 1.0]));
        let d = section_dimension(&app, &path, 0);
        assert_eq!(d.anchors.map(|a| a.map(|a| a.element)), [Some(1), Some(2)]);
        assert!((d.length() - 3.0).abs() < 1e-9, "{d:?}");
        // the wall moved: the dimension follows
        app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
        assert!((section_dimension(&app, &path, 0).length() - 4.0).abs() < 1e-9);
        // a length typed: the wall moves
        assert!(app.set_dimension_length(&path, 0, 3.6));
        let (p, _) = edit_points(&app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&app.modeller.model.grid));
        assert!((p[0].y - 3.6).abs() < 1e-9, "{p:?}");
    }

    /// The two walls with a section along x = 2 from y = -1 to y = 5 (looking west), made as the
    /// section tool makes it, and the floor plan open again: the plan's and the section's names.
    fn plan_with_section() -> (App, Arc<str>, Arc<str>) {
        let (mut app, plan) = plan_open();
        let _ = app.update(Message::NewSection([2.0, -1.0], [2.0, 5.0], "Section"));
        let section: Arc<str> = Arc::from(app.document.sections()[0].path.as_str());
        assert_eq!(app.shown_view(), Some(&*section), "the new section opens");
        app.open_plan(&plan);
        if let Some((_, to, _)) = app.anim.take() {
            app.camera = to;
        }
        assert_eq!(app.shown_view(), Some(&*plan));
        (app, plan, section)
    }

    #[test]
    fn a_click_on_a_sections_mark_picks_it_and_a_double_click_goes_to_it() {
        use crate::app::drawings::marks::MarkPick;
        let (mut app, _, section) = plan_with_section();
        let on_line = at_px(&app, [2.0, 4.2]);
        let sent = app.click_marks(&[on_line]).expect("a drawing shows");
        assert_eq!(app.mark_pick, Some(MarkPick::Section(0)), "{sent:?}");
        // the mark of a section that is open shows in the accent colour
        assert_eq!(app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap().open_sections, [0]);
        // two clicks one after the other: the section opens
        let _ = app.update(Message::PickMark(None));
        app.click_marks(&[on_line, on_line]).expect("a drawing shows");
        assert_eq!(app.shown_view(), Some(&*section));
    }

    #[test]
    fn a_section_marks_depth_and_direction_are_changed_in_the_pane_and_it_is_cut_anew() {
        use crate::app::drawings::marks::MarkPick;
        let (mut app, _, section) = plan_with_section();
        let _ = app.update(Message::PickMark(Some(MarkPick::Section(0))));
        app.cuts.insert(section.to_string(), Arc::default());
        let _ = app.update(Message::SectionDepth("7.5".to_string()));
        let _ = app.update(Message::SectionDepthApply);
        assert_eq!(app.document.section(&section).unwrap().depth, 7.5);
        assert!(!app.cuts.contains_key(&*section), "cut anew");
        // a text that is no length changes nothing
        let _ = app.update(Message::SectionDepth("far".to_string()));
        let _ = app.update(Message::SectionDepthApply);
        assert_eq!(app.document.section(&section).unwrap().depth, 7.5);
        // a dimension in it between the two walls, then the section looks the other way: the line
        // runs from y = 5 to y = -1, u = 5 - y, the dimension stays on its walls
        let _ = app.update(Message::AddDimension(section.clone(), [1.0, 1.0], [4.0, 1.0]));
        let _ = app.update(Message::FlipSection(0));
        let s = app.document.section(&section).unwrap();
        assert_eq!((s.from, s.to), ([2.0, 5.0], [2.0, -1.0]));
        let d = &s.dimensions[0];
        assert_eq!(d.anchors.map(|a| a.map(|a| a.element)), [Some(2), Some(1)], "the walls changed places");
        assert_eq!((d.from, d.to), ([2.0, 1.0], [5.0, 1.0]));
    }

    #[test]
    fn dragging_an_end_of_a_picked_section_mark_turns_it_and_a_drag_of_the_line_moves_it() {
        use crate::app::drawings::marks::{MarkPick, MarksState};
        use iced::widget::canvas::Program;
        let (mut app, _, section) = plan_with_section();
        // a line that lies in the picture
        let _ = app.update(Message::SetSectionLine(0, [2.0, -0.5], [2.0, 3.5]));
        let _ = app.update(Message::PickMark(Some(MarkPick::Section(0))));
        let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(app.viewport_size.0, app.viewport_size.1));
        let message = |action: Option<iced::widget::canvas::Action<Message>>| action.and_then(|a| a.into_inner().0);
        let press = iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
        let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: iced::Point::ORIGIN });
        let at = |app: &App, q: [f64; 2]| {
            let (x, y) = at_px(app, q);
            iced::mouse::Cursor::Available(iced::Point::new(x, y))
        };
        // the end at y = 3.5 taken and brought to (4, 3.8): the section turns
        let marks = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap();
        let mut state = MarksState::default();
        let _ = marks.update(&mut state, &press, bounds, at(&app, [2.0, 3.5]));
        let sent = message(marks.update(&mut state, &moved, bounds, at(&app, [4.0, 3.8]))).expect("the line moves");
        let Message::SetSectionLine(0, from, to) = sent else { panic!("{sent:?}") };
        assert_eq!(from, [2.0, -0.5], "the other end stays");
        assert!((to[0] - 4.0).abs() < 0.05 && (to[1] - 3.8).abs() < 0.05, "{to:?}");
        let _ = app.update(Message::SetSectionLine(0, from, to));
        assert_eq!(app.document.section(&section).unwrap().to, to);
        // the line dragged by its middle: it moves as the pointer does
        let marks = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap();
        let mut state = MarksState::default();
        let (a, b) = (app.document.section(&section).unwrap().from, app.document.section(&section).unwrap().to);
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let _ = marks.update(&mut state, &press, bounds, at(&app, middle));
        let sent = message(marks.update(&mut state, &moved, bounds, at(&app, [middle[0] + 1.0, middle[1]]))).expect("the line moves");
        let Message::SetSectionLine(0, from, to2) = sent else { panic!("{sent:?}") };
        assert!((from[0] - (a[0] + 1.0)).abs() < 1e-3 && (to2[0] - (b[0] + 1.0)).abs() < 1e-3 && (from[1] - a[1]).abs() < 1e-3, "{from:?} {to2:?}");
    }

    #[test]
    fn a_dimension_in_a_section_follows_the_line_when_it_is_moved() {
        let (mut app, _, section) = plan_with_section();
        let _ = app.update(Message::AddDimension(section.clone(), [1.0, 1.0], [4.0, 1.0]));
        // the line starts a metre further south: u = y + 2, so the walls are at u = 2 and u = 5
        let _ = app.update(Message::SetSectionLine(0, [2.0, -2.0], [2.0, 5.0]));
        let d = section_dimension(&app, &section, 0);
        assert_eq!((d.from, d.to), ([2.0, 1.0], [5.0, 1.0]));
        assert!((d.length() - 3.0).abs() < 1e-9, "the walls did not move");
    }

    #[test]
    fn a_dimension_keeps_what_it_holds_on_to_in_the_file() {
        let (app, plan) = dimensioned();
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        let read = &back.document.plans()[0].dimensions[0];
        assert_eq!(read.anchors, dimension(&app, &plan).anchors);
    }
}

pub mod edit {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::edit::*;
    use crate::app::{App, Message};
    use bim_core::element::PlanarForm;
    use bim_core::{ElementId, PlanarDef, Shape};
    use glam::{DVec3, Vec3};


    use bim_core::{LinearDef, ProfileDef, Refusal};

    use glam::DVec2;

    use suite_modeller::ModelTool;

    use crate::viewport::Navigate;

    pub(super) fn check_tab_navigation(app: &App) {
        use iced::{Size, Point, mouse, keyboard};
        use crate::app::ext::*;
        use iced_test::runtime::UserInterface;
        let size = Size::new(1000., 800.);
        let mut renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(12.)));
        let view = app.viewport_view(app.theme.palette(), openaec_ui::Language::English);
        let mut ui = UserInterface::build(view, size, Default::default(), &mut renderer);
        let mut messages = Vec::new();
        if app.edit_follows_cursor() || app.modeller.sketch.is_some() {
            let position = Point::new(480.,355.);
            let redraw = || iced::Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()));
            let events = [redraw(), iced::Event::Mouse(mouse::Event::CursorMoved { position }), redraw()];
            let _ = ui.update(&events, mouse::Cursor::Available(position), &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
            assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Hover { .. }))), "preview blocked: {messages:?}");
        }
        let mut send = |event, x| {
            let cursor = mouse::Cursor::Available(Point::new(x, 355.));
            let _ = ui.update(&[iced::Event::Mouse(event)], cursor, &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
        };
        send(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0., y: 1. } }, 480.);
        send(mouse::Event::ButtonPressed(mouse::Button::Middle), 480.);
        for x in [490., 500., 510.] {
            send(mouse::Event::CursorMoved { position: Point::new(x, 355.) }, x);
        }
        send(mouse::Event::ButtonReleased(mouse::Button::Middle), 510.);
        assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Zoom { .. }))), "wheel blocked: {messages:?}");
        assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Pan { .. }))), "middle drag must pan: {messages:?}");
        messages.clear();
        let cursor = mouse::Cursor::Available(Point::new(520., 355.));
        let events = [
            iced::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)),
        ];
        let _ = ui.update(&events, cursor, &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
        for x in [540.,560.,580.] {
            let position = Point::new(x,355.);
            let event = iced::Event::Mouse(mouse::Event::CursorMoved { position });
            let _ = ui.update(&[event], mouse::Cursor::Available(position), &mut renderer, &mut iced_test::core::clipboard::Null, &mut messages);
        }
        assert!(messages.iter().any(|m| matches!(m, Message::Navigate(Navigate::Orbit { .. }))), "Shift + middle must orbit: {messages:?}");
    }

    /// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
    pub fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app
    }

    #[test]
    fn zoom_all_frames_a_model_of_grid_lines_alone() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let _ = app.update(crate::app::Message::GridTool);
        let (x, y) = screen(&app, 0.0, 0.0, 0.0);
        let _ = app.update(crate::app::Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        let (x, y) = screen(&app, 0.0, 30.0, 0.0);
        let _ = app.update(crate::app::Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        assert_eq!(app.model.as_ref().unwrap().project.grids.len(), 1);
        // looking far away, Zoom All brings the line in view
        app.camera.target = Vec3::new(500.0, 500.0, 0.0);
        let _ = app.update(crate::app::Message::Fit);
        let t = app.camera.target;
        assert!(t.x.abs() < 1.0 && (t.y - 15.0).abs() < 1.0, "{t:?}");
    }

    #[test]
    fn pick_lines_takes_the_face_of_the_wall_clicked_on_its_side_before_a_grid_line_and_shows_it_first() {
        use crate::app::Message;
        let mut app = modelling();
        app.modeller.in_modeller = true;
        // four walls round 10.8 by 8 m, a grid line along the middle of the left one
        let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
        for (x, y) in [(0.0, 0.0), (10.8, 0.0), (10.8, 8.0), (0.0, 8.0), (0.0, 0.0)] {
            click(&mut app, x, y);
        }
        let _ = app.update(Message::ModelTool(None));
        let _ = app.update(Message::GridTool);
        click(&mut app, 0.0, -1.0);
        click(&mut app, 0.0, 9.0);
        assert_eq!(app.modeller.model.iter().count(), 4);
        // a floor by its outline, the walls' inner faces picked: a click just inside the middle
        let _ = app.update(Message::ModelTool(Some((ModelTool::Slab, "Slab"))));
        let _ = app.update(Message::SketchTool(crate::app::kinds::modeller::sketch::SketchTool::Trace));
        // resting on the left wall, its inner face lights up (not the grid line on its middle)
        let (x, y) = screen(&app, 0.03, 4.0, 0.0);
        let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
        let lit = app.modeller.sketch.as_ref().and_then(|s| s.tracing).expect("a line lit");
        assert!((lit.a.x - 0.1).abs() < 1e-9 && (lit.b.x - 0.1).abs() < 1e-9, "{lit:?}");
        for (x, y) in [(5.0, 0.03), (10.77, 4.0), (5.0, 7.97), (0.03, 4.0)] {
            click(&mut app, x, y);
        }
        let _ = app.update(Message::EditMode);
        let slab = app.modeller.model.iter().find(|e| matches!(&e.shape, bim_core::Shape::Planar(p) if matches!(p.form, bim_core::element::PlanarForm::Slab { .. }))).expect("a floor");
        let bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Slab { outline, .. }, .. }) = slab.shape_in_project(&app.modeller.model.grid) else { unreachable!() };
        let (lo, hi) = outline.iter().fold((glam::DVec2::splat(f64::MAX), glam::DVec2::splat(f64::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        assert!(lo.distance(glam::DVec2::new(0.1, 0.1)) < 1e-6 && hi.distance(glam::DVec2::new(10.7, 7.9)) < 1e-6, "{outline:?}");
    }

    pub fn screen(app: &App, x: f64, y: f64, z: f64) -> (f32, f32) {
        app.on_screen(DVec3::new(x, y, z), 1000.0, 800.0).unwrap()
    }

    pub fn click(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = screen(app, x, y, 0.0);
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    /// Drags point `index` of the edited element to scene point (x, y) at height z.
    pub fn drag(app: &mut App, index: usize, x: f64, y: f64, z: f64) {
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        let (sx, sy) = screen(app, x, y, z);
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    }

    /// An app with a wall from (0, 0) to (5, 0), selected, in edit mode.
    pub fn editing_a_wall() -> App {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        app.set_model_tool(None);
        app.select_modelled(ElementId(1));
        app.open_edit_mode(ElementId(1));
        assert!(app.modeller.edit.is_some());
        app
    }

    pub fn wall_ends(app: &App) -> (DVec2, DVec2) {
        let e = app.modeller.model.get(ElementId(1)).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
        (start, end)
    }

    #[test]
    fn tab_opens_and_closes_edit_mode_on_the_selected_element() {
        let mut app = editing_a_wall();
        assert!(app.wants_tab());
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.edit.is_none());
        // nothing selected: Tab is not edit mode's
        app.sel.clear();
        assert!(!app.wants_tab());
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.edit.is_none());
    }

    #[test]
    fn dragging_a_wall_end_moves_it_and_the_wall_follows() {
        let mut app = editing_a_wall();
        drag(&mut app, 1, 8.0, 2.0, 0.0);
        assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(8.0, 2.0)));
        let volume = app.modeller.model.evaluate(ElementId(1)).unwrap()[0].solid.volume();
        assert!((volume - DVec2::new(8.0, 2.0).length() * 3.0 * 0.2).abs() < 1e-9);
        assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_none()), "still in edit mode, the move put down");
    }

    #[test]
    fn a_move_the_kernel_refuses_leaves_the_element_as_it_was() {
        let mut app = editing_a_wall();
        drag(&mut app, 1, 0.0, 0.0, 0.0);
        assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
        assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
    }

    #[test]
    fn g_grabs_the_picked_points_and_a_click_puts_them_down_held_to_an_axis() {
        let mut app = editing_a_wall();
        // pick the end without moving it
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let _ = app.update(Message::EditKey('g'));
        assert!(app.edit_follows_cursor());
        let _ = app.update(Message::EditKey('x'));
        let (sx, sy) = screen(&app, 7.0, 3.0, 0.0);
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        click(&mut app, 7.0, 3.0);
        assert_eq!(wall_ends(&app).1, DVec2::new(7.0, 0.0), "held to X: y stays");
    }

    #[test]
    fn esc_drops_a_move_then_leaves() {
        let mut app = editing_a_wall();
        let _ = app.update(Message::Edit(EditEvent::Press { index: 0, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let _ = app.update(Message::EditKey('g'));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_none()));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.edit.is_none());
        assert_eq!(wall_ends(&app), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
    }

    #[test]
    fn a_drag_snaps_to_the_point_of_another_element() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        click(&mut app, 6.0, 4.0);
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        app.set_model_tool(None);
        let wall = ElementId(2);
        app.select_modelled(wall);
        app.open_edit_mode(wall);
        // 0.3 m off the column is 3 px: the end lands on it
        drag(&mut app, 1, 6.2, 4.2, 0.0);
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { end, .. }, .. }) = app.modeller.model.get(wall).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!(end, DVec2::new(6.0, 4.0));
    }

    #[test]
    fn z_lifts_a_column_end() {
        let mut app = modelling();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let id = app
            .add_element("Column", None, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }))
            .unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::EditMode);
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        let _ = app.update(Message::EditKey('z'));
        let (sx, sy) = screen(&app, 0.0, 0.0, 4.0);
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.end - DVec3::new(0.0, 0.0, 4.0)).length() < 1e-9, "{}", l.end);
    }
}

pub mod element_props {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::element_props::*;
    use crate::app::{App, Message};
    use bim_core::element::PlanarForm;
    use bim_core::{ConnectionDef, ConnectionKind, Opening, PlanarDef, ProfileDef, Shape};


    use suite_modeller::ModelTool;

    use bim_core::{ElementId, LinearDef, Refusal};

    use glam::{DVec2, DVec3};

    pub fn type_in(app: &mut App, field: ElementField, typed: &str) {
        let _ = app.update(Message::ElementField(field, typed.into()));
    }

    /// A new model with a 5 m wall, selected.
    pub fn wall_selected() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }))
            .unwrap();
        app.set_model_tool(None);
        app.select_modelled(ElementId(1));
        app
    }

    pub fn wall(app: &App) -> PlanarDef {
        let Shape::Planar(p) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        p
    }

    pub fn wall_selected_def() -> PlanarDef {
        wall(&wall_selected())
    }

    /// A new model with a timber frame 7.2 m long with a window in it, selected.
    pub fn frame_selected() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
        let generic = bim_core::SystemDef { start: DVec2::ZERO, end: DVec2::new(7.2, 0.0), base: 0.0, height: 2.7, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: vec![window], breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let frame = generic.typed_from(&bim_library::Library::starter(), "system.timber-frame-140").unwrap();
        app.add_element("Frame", None, Shape::System(frame)).unwrap();
        app.select_modelled(ElementId(1));
        app
    }

    pub fn frame(app: &App) -> bim_core::SystemDef {
        let Shape::System(s) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        s
    }

    #[test]
    fn a_thickness_typed_changes_nothing_its_type_gives_it_and_a_height_typed_changes_the_wall() {
        let mut app = wall_selected();
        assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Thickness), "0.200");
        // the thickness is what the type gives: typing in it changes nothing
        type_in(&mut app, ElementField::Thickness, "0,3");
        assert_eq!(wall(&app).thickness, 0.2);
        // the height is the wall's own
        type_in(&mut app, ElementField::Height, "2,5");
        assert!(app.defined().is_some(), "still selected");
        let volume = app.modeller.model.evaluate(ElementId(1)).unwrap()[0].solid.volume();
        assert!((volume - 5.0 * 2.5 * 0.2).abs() < 1e-9);
    }

    #[test]
    fn a_value_the_kernel_refuses_is_kept_in_the_field_and_not_used() {
        let mut app = wall_selected();
        for typed in ["0", "-1", "abc", ""] {
            type_in(&mut app, ElementField::Height, typed);
            assert_eq!(wall(&app), wall_selected_def(), "{typed:?}");
            assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Height), typed);
        }
        type_in(&mut app, ElementField::Height, "0");
        assert_eq!(app.modeller.refusal, Some(Refusal::NotPositive));
        let _ = app.update(Message::ElementFieldDone);
        assert_eq!(app.element_field_text(app.defined().unwrap(), ElementField::Height), "3.000");
    }

    #[test]
    fn doors_and_windows_are_added_typed_and_removed() {
        let mut app = wall_selected();
        let _ = app.update(Message::AddOpening(true));
        let _ = app.update(Message::AddOpening(false));
        // the window in the middle overlaps the door there: refused, the wall keeps one opening
        assert_eq!(wall(&app).openings.len(), 1);
        assert_eq!(app.modeller.refusal, Some(Refusal::OpeningsOverlap));
        type_in(&mut app, ElementField::Along(0), "0.5");
        assert_eq!(wall(&app).openings[0], Opening { along: 0.5, sill: 0.0, width: 0.9, height: 2.1, framing: None });
        let _ = app.update(Message::AddOpening(false));
        assert_eq!(wall(&app).openings.len(), 2);
        assert_eq!(wall(&app).openings[1], Opening { along: 1.9, sill: 0.9, width: 1.2, height: 1.2, framing: None });
        let volume = app.modeller.model.evaluate(ElementId(1)).unwrap()[0].solid.volume();
        assert!((volume - (15.0 - 0.9 * 2.1 - 1.2 * 1.2) * 0.2).abs() < 1e-9);
        let _ = app.update(Message::RemoveOpening(0));
        assert_eq!(wall(&app).openings.len(), 1);
    }

    #[test]
    fn a_join_changes_kind_and_its_end_plate_takes_typed_sizes() {
        let mut app = App::default();
        app.new_model("Level 0");
        let column = app
            .add_element("Column", None, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }))
            .unwrap();
        let beam = app
            .add_element("Beam", None, Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.5), end: DVec3::new(5.0, 0.0, 2.5), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() }))
            .unwrap();
        let joint = app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, beam))).unwrap();
        let kind = |app: &App| match &app.modeller.model.get(joint).unwrap().shape {
            Shape::Connection(c) => c.kind,
            _ => unreachable!(),
        };
        // a butt to an end plate, in the Definition section: the join gets a body of its own
        app.select_modelled(joint);
        let _ = app.update(Message::JoinKind(ConnectionKind::EndPlate(bim_core::join::EndPlate::default())));
        assert!(matches!(kind(&app), ConnectionKind::EndPlate(_)));
        assert_eq!(app.modeller.model.evaluate(joint).unwrap().len(), 9, "a plate, four bolts and the four welds of the member on the plate");
        assert_eq!(app.defined().map(|e| e.id), Some(joint), "still selected");
        type_in(&mut app, ElementField::PlateThickness, "0,02");
        type_in(&mut app, ElementField::BoltRows, "3");
        let ConnectionKind::EndPlate(plate) = kind(&app) else { panic!() };
        assert_eq!((plate.thickness, plate.rows), (0.02, 3));
        type_in(&mut app, ElementField::BoltRows, "2,5");
        let ConnectionKind::EndPlate(plate) = kind(&app) else { panic!() };
        assert_eq!(plate.rows, 3, "not a whole number of bolts: kept");
        // to a fin plate: a plate, three bolts and a weld on each side of the plate, a hinge; two bolts typed
        let _ = app.update(Message::JoinKind(ConnectionKind::FinPlate(bim_core::join::FinPlate::default())));
        assert_eq!((app.modeller.model.evaluate(joint).unwrap().len(), kind(&app).fixity()), (6, Some(bim_core::Fixity::Pinned)));
        type_in(&mut app, ElementField::BoltRows, "2");
        type_in(&mut app, ElementField::PlateMargin, "0.05");
        let ConnectionKind::FinPlate(plate) = kind(&app) else { panic!() };
        assert_eq!((plate.rows, plate.edge), (2, 0.05));
        assert_eq!(app.modeller.model.evaluate(joint).unwrap().len(), 5, "a plate, two bolts and its two welds");
        // and back to a mitre
        let _ = app.update(Message::JoinKind(ConnectionKind::Butt));
        assert_eq!(kind(&app), ConnectionKind::Butt);
    }

    #[test]
    fn a_timber_frame_takes_a_door_and_a_window_and_a_curtain_wall_none() {
        use bim_core::SystemDef;
        let mut app = App::default();
        app.new_model("Level 0");
        let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
        app.select_modelled(id);
        let system = |app: &App| match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::System(s) => s,
            _ => panic!(),
        };
        // a curtain wall has no openings to add
        let _ = app.update(Message::AddOpening(false));
        assert!(system(&app).openings.is_empty());
        assert_eq!(app.assign_system_type("system.timber-frame-140"), 1);
        {
            // 5 m in prefab units of at most 3300, on the stud lines
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Prefab units").is_ok() && ui.find("2400 + 2600").is_ok());
        }
        let _ = app.update(Message::AddOpening(false));
        assert_eq!(system(&app).openings, [Opening { along: 1.9, sill: 0.9, width: 1.2, height: 1.2, framing: None }]);
        // its header: a member as deep as the studs, 200 high, over the window and its trimmers
        let header = |app: &App| {
            app.modeller.model.evaluate(id).unwrap().iter().any(|p| {
                let (lo, hi) = p.solid.bounds();
                p.material.as_deref() == Some("timber") && (hi.z - lo.z - 0.2).abs() < 1e-9 && (lo.z - 2.1).abs() < 1e-9
            })
        };
        assert!(header(&app));
        type_in(&mut app, ElementField::Along(0), "0.5");
        assert_eq!(system(&app).openings[0].along, 0.5);
        let _ = app.update(Message::AddOpening(true));
        assert_eq!(system(&app).openings.len(), 2, "a door in the middle beside the window");
        let _ = app.update(Message::RemoveOpening(0));
        assert_eq!(system(&app).openings, [Opening { along: 2.05, sill: 0.0, width: 0.9, height: 2.1, framing: None }]);
        // the right pane lists it with its fields and the buttons to add more
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Door 1").is_ok() && ui.find("Add window").is_ok());
    }

    #[test]
    fn a_timber_frame_against_the_side_of_another_shows_its_t_junction() {
        use bim_core::system::tees;
        use bim_core::SystemDef;
        let mut app = App::default();
        app.new_model("Level 0");
        let frame = |app: &App, start: DVec2, end: DVec2, id: &str| {
            let s = SystemDef { start, end, base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
            Shape::System(s.typed_from(&app.library, id).unwrap())
        };
        let outer = frame(&app, DVec2::ZERO, DVec2::new(4.8, 0.0), "system.timber-frame-140");
        let inner = frame(&app, DVec2::new(2.4, 0.0), DVec2::new(2.4, 3.0), "system.timber-frame-internal-89");
        let x = app.add_element("Timber frame", None, outer).unwrap();
        // alone nothing stands against it, and its two units meet in the middle
        app.select_modelled(x);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("2400 + 2400").is_ok() && ui.find("Frames against it").is_err());
        }
        let y = app.add_element("Inner wall", None, inner).unwrap();
        let model = &app.modeller.model;
        assert_eq!(tees(model, model.get(y).unwrap()).ends, [Some(x), None]);
        // the one that runs through: one frame against it, and its units meet clear of it
        app.select_modelled(x);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Frames against it").is_ok() && ui.find("T junction at start").is_err());
            assert!(ui.find("1800 + 3000").is_ok());
        }
        // what the viewer shows is the model's: its plywood left out across the other's frame
        let boarded = |app: &App| app.modeller.model.evaluate(x).unwrap().iter().filter(|p| p.material.as_deref() == Some("plywood")).map(|p| p.solid.bounds()).any(|(lo, hi)| lo.x < 2.44 && hi.x > 2.36);
        assert!(!boarded(&app));
        // the one that stands against it says at which end
        app.select_modelled(y);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("T junction at start").is_ok() && ui.find("Stands against the other").is_ok());
            assert!(ui.find("T junction at end").is_err() && ui.find("Frames against it").is_err());
        }
        // made higher it no longer stands against the other, which is whole again
        type_in(&mut app, ElementField::Height, "3");
        let model = &app.modeller.model;
        assert_eq!(tees(model, model.get(y).unwrap()).ends, [None, None]);
        assert!(boarded(&app));
        app.select_modelled(x);
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("2400 + 2400").is_ok() && ui.find("Frames against it").is_err());
    }

    #[test]
    fn two_timber_frames_at_a_corner_show_which_runs_through() {
        use bim_core::system::{corners, Meeting};
        use bim_core::SystemDef;
        let mut app = App::default();
        app.new_model("Level 0");
        let frame = |app: &App, start: DVec2, end: DVec2| {
            let s = SystemDef { start, end, base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
            Shape::System(s.typed_from(&app.library, "system.timber-frame-140").unwrap())
        };
        let (long, short) = (frame(&app, DVec2::ZERO, DVec2::new(4.8, 0.0)), frame(&app, DVec2::new(4.8, 0.0), DVec2::new(4.8, 3.0)));
        let x = app.add_element("Timber frame", None, long).unwrap();
        // alone it has no corner, and is as long as it is drawn
        app.select_modelled(x);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("2400 + 2400").is_ok() && ui.find("Corner at end").is_err());
        }
        let y = app.add_element("Timber frame", None, short).unwrap();
        let model = &app.modeller.model;
        assert_eq!(corners(model, model.get(x).unwrap()), [None, Some(Meeting { with: y, through: true })]);
        // the longer one runs on to the outer face of the other's frame: 70 mm longer
        app.select_modelled(x);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Corner at end").is_ok() && ui.find("Runs through").is_ok() && ui.find("Corner at start").is_err());
            assert!(ui.find("2400 + 2470").is_ok());
        }
        // the other stops at its inner face: 70 mm shorter
        app.select_modelled(y);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Corner at start").is_ok() && ui.find("Stops against the other").is_ok());
            assert!(ui.find("2930").is_ok());
        }
        // what the viewer shows is the model's: the frame that runs through, redrawn to the corner
        let reach = |app: &App, id| app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.material.as_deref() == Some("timber")).map(|p| p.solid.bounds().1.x).fold(f64::MIN, f64::max);
        assert!((reach(&app, x) - 4.87).abs() < 1e-9);
        // a frame made higher no longer makes the corner
        type_in(&mut app, ElementField::Height, "3");
        let model = &app.modeller.model;
        assert_eq!(corners(model, model.get(x).unwrap()), [None, None]);
        assert!((reach(&app, x) - 4.8).abs() < 1e-9);
    }

    #[test]
    fn a_grade_typed_is_kept_with_the_member_and_shown_in_its_properties() {
        let mut app = App::default();
        app.new_model("Level 0");
        let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.8), end: DVec3::new(4.0, 0.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
        let id = app.add_element("Beam", None, beam).unwrap();
        app.select_modelled(id);
        type_in(&mut app, ElementField::Grade, " S355 ");
        assert_eq!(app.modeller.model.get(id).unwrap().grade.as_deref(), Some("S355"));
        // emptied: not given
        type_in(&mut app, ElementField::Grade, "");
        assert_eq!(app.modeller.model.get(id).unwrap().grade, None);
    }

    #[test]
    fn a_name_typed_renames_the_element() {
        let mut app = wall_selected();
        type_in(&mut app, ElementField::Name, "Party wall");
        assert_eq!(app.modeller.model.get(ElementId(1)).unwrap().name, "Party wall");
        type_in(&mut app, ElementField::Name, "  ");
        assert_eq!(app.modeller.model.get(ElementId(1)).unwrap().name, "Party wall");
    }

    #[test]
    fn an_opening_of_a_timber_frame_takes_a_framing_of_its_own() {
        use ElementField as F;
        let mut app = frame_selected();
        // it shows what its type gives it
        let nominal = frame(&app).system_type.unwrap().framing.unwrap().header;
        assert_eq!(value(&Shape::System(frame(&app)), F::OpeningHeader(0)), Some(nominal));
        assert_eq!(value(&Shape::System(frame(&app)), F::OpeningKings(0)), Some(1.0));
        type_in(&mut app, F::OpeningHeader(0), "0,3");
        type_in(&mut app, F::OpeningKings(0), "2");
        type_in(&mut app, F::OpeningTrimmers(0), "2");
        let own = frame(&app).openings[0].framing.expect("a framing of its own");
        assert_eq!((own.header, own.kings, own.trimmers), (Some(0.3), Some(2), Some(2)));
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        // three either side is not a framing; back to one is the type's again
        type_in(&mut app, F::OpeningKings(0), "3");
        assert_eq!(frame(&app).openings[0].studs_beside(), (2, 2));
        type_in(&mut app, F::OpeningKings(0), "1");
        assert_eq!(frame(&app).openings[0].framing.unwrap().kings, None);
        let _ = app.update(Message::ResetOpeningFraming(0));
        assert_eq!(frame(&app).openings[0].framing, None);
    }

    #[test]
    fn a_timber_frame_takes_the_unit_joints_asked_for() {
        use ElementField as F;
        let mut app = frame_selected();
        let units = |app: &App| bim_core::system::joined_units(&app.modeller.model, app.modeller.model.get(ElementId(1)).unwrap()).unwrap();
        let before = units(&app);
        let _ = app.update(Message::AddBreak);
        assert_eq!(frame(&app).breaks.len(), 1);
        assert_eq!(units(&app).len(), before.len() + 1, "{:?} after {before:?}", units(&app));
        // typed in: the joint goes there, and the first unit is as long
        type_in(&mut app, F::Break(0), "4,8");
        assert_eq!(frame(&app).breaks, vec![4.8]);
        assert!(units(&app).iter().scan(0.0, |at, u| { *at += u; Some(*at) }).any(|at| (at - 4.8).abs() < 1e-9), "{:?}", units(&app));
        // in the window's framing it cannot be made: refused, and the frame stays as it was
        type_in(&mut app, F::Break(0), "1,8");
        assert_eq!(frame(&app).breaks, vec![4.8]);
        assert_eq!(app.modeller.refusal, Some(Refusal::NoUnitJoint));
        let _ = app.update(Message::RemoveBreak(0));
        assert!(frame(&app).breaks.is_empty());
        assert_eq!(units(&app), before);
    }

    #[test]
    fn a_floor_system_is_sketched_gets_openings_and_keeps_its_place_mirrored() {
        use suite_modeller::transform::{transformed, Map};
        let mut app = App::default();
        app.new_model("Level 0");
        let generic = bim_core::SystemDef { start: DVec2::ZERO, end: DVec2::new(4.8, 0.0), base: 3.0, height: 6.0, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let floor = generic.laid(app.library.system_type("system.hollow-core-200").unwrap()).unwrap();
        let id = app.add_element("Floor", None, Shape::System(floor)).unwrap();
        app.select_modelled(id);
        let system = |app: &App| match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::System(s) => s,
            _ => panic!("a system"),
        };
        let volume = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let whole = volume(&app);
        // its sketch opens on its rectangle, and finished it is laid in that outline
        assert!(app.sketchable(id));
        app.open_sketch(id);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 4);
        app.finish_sketch();
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none());
        assert_eq!(system(&app).outline.len(), 4);
        // an opening and a round one, in its middle
        let _ = app.update(Message::SetDivision(bim_core::Division::Centred));
        assert!(matches!(&app.modeller.model.get(id).unwrap().shape, Shape::System(s) if s.division == Some(bim_core::Division::Centred)));
        let _ = app.update(Message::AddRecess(false));
        let _ = app.update(Message::AddRecess(true));
        let s = system(&app);
        assert_eq!(s.openings.len(), 2);
        assert!((s.openings[0].along - 2.1).abs() < 1e-9 && (s.openings[0].sill - 2.7).abs() < 1e-9 && s.openings[1].framing.is_some_and(|f| f.round));
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        // 600 wide in a floor of slabs: whole slabs stop at it, in trimmers
        assert!(volume(&app) < whole - 0.6 * 0.6 * 0.2);
        assert!(app.modeller.model.evaluate(id).unwrap().iter().any(|p| p.material.as_deref() == Some("steel")));
        // mirrored in the line x = 6 it covers 7.2 to 12, its openings mirrored with it
        let mirrored = transformed(&Shape::System(s.clone()), &Map::Flip { on: DVec2::new(6.0, 0.0), along: DVec2::Y }).unwrap();
        let Shape::System(m) = &mirrored else { panic!("a system") };
        let parts = bim_core::system::parts(m).unwrap();
        let (lo, hi) = parts.iter().map(|p| p.solid.bounds()).fold((glam::DVec3::splat(f64::INFINITY), glam::DVec3::splat(f64::NEG_INFINITY)), |acc, b| (acc.0.min(b.0), acc.1.max(b.1)));
        assert!((lo.x - 7.2).abs() < 0.02 && (hi.x - 12.0).abs() < 0.02 && lo.y.abs() < 0.02 && (hi.y - 6.0).abs() < 0.02, "{lo} {hi}");
        let before: f64 = bim_core::system::parts(&s).unwrap().iter().map(|p| p.solid.volume()).sum();
        let after: f64 = parts.iter().map(|p| p.solid.volume()).sum();
        assert!((before - after).abs() < 1e-6, "{before} {after}");
    }
}

pub mod explorer {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::explorer::*;
    use crate::app::{App, Message};
    use bim_core::{Shape};
    use openaec_ui::Language;

    use super::modeller_lib::modelling;



    use bim_core::element::PlanarForm;

    use bim_core::{PlanarDef, PointDef};

    use glam::{DVec2, DVec3};


    pub fn labels(rows: &[ExplorerRow]) -> Vec<String> {
        rows.iter().map(|r| r.label.clone()).collect()
    }

    pub fn row<'a>(rows: &'a [ExplorerRow], label: &str) -> &'a ExplorerRow {
        rows.iter().find(|r| r.label == label).unwrap_or_else(|| panic!("no row {label}: {:?}", labels(rows)))
    }

    pub fn open(app: &mut App, key: &str) {
        let _ = app.update(Message::Explorer(ExplorerMessage::Toggle(key.to_string())));
    }

    #[test]
    fn the_tree_lists_storeys_kinds_and_elements_lowest_first() {
        let mut app = App::default();
        app.add_demo_building();
        app.modeller.in_modeller = true;
        for x in [0.0, 5.0, 10.0] {
            app.add_grid_line(DVec2::new(x, -2.0), DVec2::new(x, 8.0)).unwrap();
        }
        let ground = app.document.levels()[0].path.clone();
        let rows = app.explorer_rows(Language::English);
        assert_eq!(labels(&rows)[..2], ["Project".to_string(), "Storeys".to_string()]);
        open(&mut app, "storeys");
        let rows = app.explorer_rows(Language::English);
        let (zero, one) = (rows.iter().position(|r| r.label == "Level 0").unwrap(), rows.iter().position(|r| r.label == "Level 1").unwrap());
        assert!(zero < one, "the lowest first");
        open(&mut app, &format!("level:{ground}"));
        open(&mut app, &format!("level:{ground}/IfcWall"));
        let rows = app.explorer_rows(Language::English);
        assert_eq!(row(&rows, "Walls").count, Some(3));
        assert_eq!(rows.iter().filter(|r| r.depth == 4 && r.label.starts_with("Wall")).count(), 3, "{:?}", labels(&rows));
        open(&mut app, "grids");
        let rows = app.explorer_rows(Language::English);
        assert_eq!(row(&rows, "Grid lines").count, Some(3));
        assert!(rows.iter().any(|r| r.label == "1" && matches!(r.on_click, ExplorerMessage::Grid(0))));
        // types and views are there too
        assert!(rows.iter().any(|r| r.label == "Types") && rows.iter().any(|r| r.label == "Views and sheets"));
    }

    #[test]
    fn an_element_without_a_level_is_listed_apart() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        assert!(!labels(&app.explorer_rows(Language::English)).contains(&"No level".to_string()));
        let object = Shape::Point(PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::splat(0.5), opening: None, mirrored: false, role: Default::default() });
        app.add_element("Object", None, object).unwrap();
        open(&mut app, "nolevel");
        open(&mut app, "nolevel/IfcBuildingElementProxy");
        let rows = app.explorer_rows(Language::English);
        assert_eq!(row(&rows, "No level").count, Some(1));
        assert!(rows.iter().any(|r| r.label == "Object 1"), "{:?}", labels(&rows));
    }

    #[test]
    fn a_branch_lists_400_rows_and_says_how_many_more() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let ground = app.document.levels()[0].path.clone();
        for i in 0..405 {
            let object = Shape::Point(PointDef { at: DVec3::new(i as f64, 0.0, 0.0), rotation: 0.0, size: DVec3::splat(0.5), opening: None, mirrored: false, role: Default::default() });
            app.add_element("Object", Some(ground.clone()), object).unwrap();
        }
        for key in ["storeys".to_string(), format!("level:{ground}"), format!("level:{ground}/IfcBuildingElementProxy")] {
            open(&mut app, &key);
        }
        let rows = app.explorer_rows(Language::English);
        assert_eq!(rows.iter().filter(|r| r.depth == 4).count(), 401, "400 and the row of the rest");
        assert!(rows.iter().any(|r| r.label == "More" && r.count == Some(5)), "the row of the rest");
    }

    #[test]
    fn a_click_selects_toggles_and_the_selection_opens_its_branch() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let ground = app.document.levels()[0].path.clone();
        let wall = |x: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let a = app.add_element("Wall", Some(ground.clone()), wall(0.0)).unwrap();
        let b = app.add_element("Wall", Some(ground.clone()), wall(3.0)).unwrap();
        // a click on a row selects its element
        let _ = app.update(Message::Explorer(ExplorerMessage::Select(vec![b])));
        assert_eq!(app.selected_modelled(), vec![b]);
        // selecting in the viewport marks the row, its branches open
        app.select_modelled(a);
        let rows = app.explorer_rows(Language::English);
        let picked: Vec<&str> = rows.iter().filter(|r| r.picked).map(|r| r.label.as_str()).collect();
        assert_eq!(picked, ["Wall 1"]);
        // a branch closes and opens again
        open(&mut app, "storeys");
        assert!(!labels(&app.explorer_rows(Language::English)).contains(&"Level 0".to_string()));
        open(&mut app, "storeys");
        assert!(labels(&app.explorer_rows(Language::English)).contains(&"Level 0".to_string()));
        // a removed element leaves no row
        let _ = app.update(Message::DeletePicked);
        if !labels(&app.explorer_rows(Language::English)).contains(&"Level 0".to_string()) {
            open(&mut app, "storeys");
        }
        let rows = app.explorer_rows(Language::English);
        assert!(!rows.iter().any(|r| r.label == "Wall 1"));
        assert_eq!(row(&rows, "Walls").count, Some(1));
    }
}

pub mod grab {
    #![allow(dead_code)]
    use suite_modeller::*;
    use crate::app::App;
    use bim_core::{ElementId, Shape};
    use glam::DVec3;
    use openaec_ui::Language;

    use super::modeller_lib::click;

    use suite_modeller::ModelTool;


    use suite_modeller::edit::edit_points;

    use suite_modeller::keys::ModelKey;

    use crate::app::Message;

    use crate::viewport::Navigate;

    use glam::DVec2;

    /// A new model in the Modeller, seen from above, with a wall from (0, 0) to (4, 0), selected.
    pub fn wall_selected() -> App {
        let mut app = super::modeller_lib::modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        app.set_model_tool(None);
        app.keep_model_history();
        app.select_modelled(ElementId(1));
        app
    }

    pub fn hover(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    }

    pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
        let (p, _) = edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
        (p[0].truncate(), p[1].truncate())
    }

    pub fn near(a: (DVec2, DVec2), b: [(f64, f64); 2]) -> bool {
        (a.0 - DVec2::new(b[0].0, b[0].1)).length() < 1e-9 && (a.1 - DVec2::new(b[1].0, b[1].1)).length() < 1e-9
    }

    #[test]
    fn g_grabs_the_selection_which_follows_the_cursor_until_a_click() {
        let mut app = wall_selected();
        let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
        assert!(app.modeller.grab.is_some() && app.modeller.transform.is_none(), "a grab, not Move's two clicks");
        // where the cursor first is, is where the move starts; from there it follows
        hover(&mut app, 6.0, 5.0);
        assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]));
        hover(&mut app, 7.0, 7.5);
        assert!(near(ends(&app, 1), [(1.0, 2.5), (5.0, 2.5)]), "{:?}", ends(&app, 1));
        hover(&mut app, 6.5, 6.0);
        assert!(near(ends(&app, 1), [(0.5, 1.0), (4.5, 1.0)]), "always from where it was, not step on step");
        // a click puts it down: the grab ends, one step to take back
        click(&mut app, 6.5, 6.0);
        assert!(app.modeller.grab.is_none());
        assert!(near(ends(&app, 1), [(0.5, 1.0), (4.5, 1.0)]));
        assert_eq!(app.selected_modelled(), vec![ElementId(1)]);
        let _ = app.update(Message::Undo);
        assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]), "one step back: {:?}", ends(&app, 1));
    }

    #[test]
    fn an_axis_holds_the_move_a_typed_distance_sets_it_and_esc_puts_it_back() {
        let mut app = wall_selected();
        let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
        hover(&mut app, 2.0, 2.0);
        // held to y: the cursor's way along x counts for nothing
        let _ = app.update(Message::EditKey('y'));
        hover(&mut app, 5.0, 3.5);
        assert!(near(ends(&app, 1), [(0.0, 1.5), (4.0, 1.5)]), "{:?}", ends(&app, 1));
        // 2.4 typed: that far along y, whatever the cursor does; Backspace takes a character back
        for c in "2400,5".chars() {
            let _ = app.update(Message::EditKey(c));
        }
        let _ = app.update(Message::DeletePicked);
        hover(&mut app, 9.0, 9.0);
        assert!(near(ends(&app, 1), [(0.0, 2.4), (4.0, 2.4)]), "{:?}", ends(&app, 1));
        assert!(app.grab_hint(Language::English).unwrap().ends_with(" · Y · 2400, mm"));
        // Esc: back where it was, nothing to take back
        let _ = app.update(Message::Escape);
        assert!(app.modeller.grab.is_none());
        assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]));
        assert_eq!(app.selected_modelled(), vec![ElementId(1)], "it stays selected");
        // again, held to x and typed, put down with Enter
        let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
        for c in "x-1500".chars() {
            let _ = app.update(Message::EditKey(c));
        }
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.grab.is_none());
        assert!(near(ends(&app, 1), [(-1.5, 0.0), (2.5, 0.0)]), "{:?}", ends(&app, 1));
        let _ = app.update(Message::Undo);
        assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]));
    }

    #[test]
    fn in_an_elevation_the_grab_moves_along_the_view_and_up_and_down() {
        let mut app = wall_selected();
        // from the front: x runs across the view, z up; y is the view's depth
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let at = |app: &App, x: f64, z: f64| app.on_screen(DVec3::new(x, 0.0, z), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
        for (x, z) in [(1.0, 0.5), (2.5, 1.7)] {
            let (sx, sy) = at(&app, x, z);
            let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        }
        let base = |app: &App| match app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { base, .. }, .. }) => base,
            _ => panic!(),
        };
        assert!(near(ends(&app, 1), [(1.5, 0.0), (5.5, 0.0)]), "{:?}", ends(&app, 1));
        assert!((base(&app) - 1.2).abs() < 1e-9, "{}", base(&app));
        // held to z: only up and down
        let _ = app.update(Message::EditKey('z'));
        let (sx, sy) = at(&app, 4.0, 0.9);
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        assert!(near(ends(&app, 1), [(0.0, 0.0), (4.0, 0.0)]) && (base(&app) - 0.4).abs() < 1e-9, "{:?} {}", ends(&app, 1), base(&app));
        let _ = app.update(Message::MeasureFinish);
        let _ = app.update(Message::Undo);
        assert!((base(&app)).abs() < 1e-9, "one step back");
    }

    #[test]
    fn in_an_elevation_a_walls_end_grip_moves_along_the_view_and_keeps_its_height() {
        use suite_modeller::edit::EditEvent;
        let mut app = wall_selected();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let (sx, sy) = app.on_screen(DVec3::new(6.0, 0.0, 2.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        assert!(near(ends(&app, 1), [(0.0, 0.0), (6.0, 0.0)]), "{:?}", ends(&app, 1));
        let (p, _) = edit_points(&app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid));
        assert!(p[0].z.abs() < 1e-9 && p[1].z.abs() < 1e-9, "the wall stays on its base");
    }

    #[test]
    fn with_nothing_selected_g_grabs_nothing() {
        let mut app = wall_selected();
        let _ = app.update(Message::Escape);
        assert!(app.selected_modelled().is_empty());
        let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
        assert!(app.modeller.grab.is_none());
    }
}

pub mod grids {
    #![allow(dead_code)]
    use suite_modeller::*;
    use glam::{DVec2};


    use super::modeller_lib::{click, modelling};

    use suite_modeller::ModelTool;

    use crate::app::Message;

    use bim_core::Shape;


    pub fn names(app: &crate::app::App) -> Vec<String> {
        app.model.as_ref().unwrap().project.grids.iter().map(|g| g.name.clone()).collect()
    }

    /// Three vertical grid lines at x = 2, 5 and 8, from y = -1 up to 8, 4 and 8.
    pub fn three_grid_lines() -> crate::app::App {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        for (x, top) in [(2.0, 8.0), (5.0, 4.0), (8.0, 8.0)] {
            app.add_grid_line(DVec2::new(x, -1.0), DVec2::new(x, top)).unwrap();
        }
        app
    }

    pub fn drag(app: &mut crate::app::App, from: (f32, f32), to: (f32, f32)) {
        use crate::viewport::Navigate;
        let (w, h) = app.viewport_size;
        for done in [false, true] {
            let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done, add: false }));
        }
    }

    /// Where the bubble at the end `end` (0 or 1) of modelled grid line `index` is on screen.
    pub fn bubble(app: &crate::app::App, index: usize, end: usize) -> (f32, f32) {
        let (w, h) = app.viewport_size;
        let shown = app.shown_grid(index).unwrap();
        let view_proj = app.camera.view_proj(w / h);
        let datum = app.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(g) if g == shown)).unwrap();
        let c = crate::annotations::bubble_centres(&view_proj, (w, h), &datum.line).unwrap()[end];
        (c.x, c.y)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn viewport_click_confirms_grid_move_in_empty_space() {
        let mut app = three_grid_lines();
        app.set_picked_grids(vec![0]);
        let _ = app.update(Message::EditProfile);
        let click = |app: &mut crate::app::App, (x, y): (f32, f32)| {
            let args = serde_json::json!({ "x": x, "y": y, "select": true });
            let (call, reply) = crate::remote::RemoteCall::new("pick", args);
            let _ = app.update(Message::Remote(call));
            reply.try_recv().unwrap().unwrap()
        };
        let end = app.handles_shown().unwrap()[1].unwrap();
        assert_eq!(click(&mut app, end)["selected_grid_ends"], 1);
        for c in "gz1000".chars() { let _ = app.update(Message::EditKey(c)); }
        assert!(app.modeller.grid_edit.as_ref().unwrap().moving.is_some());
        assert_eq!(click(&mut app, (1., 1.))["moving"], false);
        assert_eq!(app.modeller.model.grids()[0].z_offsets, [0., 1.]);
    }

    #[test]
    fn tab_box_moves_only_the_enclosed_ends_and_preserves_height() {
        use suite_modeller::keys::ModelKey;
        use crate::viewport::Navigate;
        let mut app = three_grid_lines();
        app.set_picked_grids(vec![0,1,2]);
        let before = app.modeller.model.grids().to_vec();
        let original = app.model.clone().unwrap();
        let units = app.explode_index.clone().unwrap();
        let _ = app.update(Message::EditProfile);
        let hs = app.handles_shown().unwrap();
        let (a,b) = (hs[1].unwrap(),hs[5].unwrap());
        let (width,height) = app.viewport_size;
        let _ = app.update(Message::Navigate(Navigate::Box {
            x0:a.0.max(b.0)+14., y0:a.1-14., x1:a.0.min(b.0)-14., y1:b.1+14., width,height,done:true,add:false
        }));
        assert_eq!(app.modeller.grid_edit.as_ref().unwrap().selected.len(),2);
        for (command,value) in [(ModelKey::Grab,"x1000"),(ModelKey::Move,"y-500,0"),(ModelKey::Grab,"z2000")] {
            let _ = app.update(Message::ModelKey(command,openaec_ui::Language::English));
            for c in value.chars() { let _ = app.update(Message::EditKey(c)); }
            assert!(app.modeller.grid_edit.as_ref().unwrap().moving.is_some());
            let _ = app.update(Message::MeasureFinish);
        }
        let now = app.modeller.model.grids().to_vec();
        assert_eq!(original.id, app.model.as_ref().unwrap().id);
        assert!(std::sync::Arc::ptr_eq(&units, app.explode_index.as_ref().unwrap()));
        assert_ne!(original.project.grids,app.model.as_ref().unwrap().project.grids);
        assert_eq!(now[1],before[1]);
        for i in [0,2] {
            assert_eq!(now[i].start,before[i].start);
            assert_eq!(now[i].end,before[i].end + DVec2::new(1.,-0.5));
            assert_eq!(now[i].z_offsets,[0.,2.]);
        }
        for c in "gx2000".chars() {let _ = app.update(Message::EditKey(c));}
        let _ = app.update(Message::Escape);
        assert!(app.modeller.grid_edit.is_some());
        let _ = app.update(Message::EditProfile);
        assert_eq!(app.modeller.model.grids(),now);
        let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "grid.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name:"grid.ifcx".into(), data:std::sync::Arc::new(bytes) };
        let mut back = crate::app::App::default();
        back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source,&crate::loaders::Progress::default()).unwrap()));
        assert_eq!(back.modeller.model.grids(),now);
    }

    /// The plan of the first level of a project with three grid lines, shown in its tab.
    fn grid_plan() -> crate::app::App {
        let mut app = three_grid_lines();
        let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::Browser(suite_modeller::browser::BrowserMessage::Level(level)));
        if let Some((_, to, _)) = app.anim.take() { app.camera = to; }
        assert!(app.active_plan.is_some() && app.drawing_on_paper);
        app
    }

    /// Clicks viewport point `at`, as the mouse does.
    fn plan_click(app: &mut crate::app::App, at: (f32, f32)) {
        let (w, h) = app.viewport_size;
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: at.0, y: at.1, width: w, height: h, add: false }));
    }

    #[test]
    fn in_a_floor_plan_a_click_picks_a_grid_line_and_tab_edits_its_ends_in_one_undo_step() {
        let mut app = grid_plan();
        app.modeller.touched = true;
        app.keep_model_history();
        let before = app.modeller.model.grids().to_vec();
        let (w, h) = app.viewport_size;
        let at = app.on_screen(glam::DVec3::new(5.0, 1.0, 0.0), w, h).unwrap();
        plan_click(&mut app, at);
        assert_eq!(app.picked_modelled_grids(), [1], "the click picks the grid line");
        assert!(app.wants_tab());
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.grid_edit.is_some(), "Tab edits its ends");
        let handles = app.handles_shown().unwrap();
        assert_eq!(handles.len(), 2);
        // the plan draws a grip at each end, where the grid line has them
        let marks = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).expect("the plan's tab shows");
        assert_eq!(marks.grid_grips.iter().map(|g| g.0).collect::<Vec<_>>(), [[5.0, -1.0], [5.0, 4.0]]);
        let p = handles[1].unwrap();
        drag(&mut app, p, (p.0, p.1 - 20.));
        assert!(app.modeller.model.grids()[1].end.y > before[1].end.y, "the end follows the drag");
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.grid_edit.is_none());
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids(), before.as_slice(), "the whole edit is one step");
    }

    #[test]
    fn in_a_floor_plan_the_grid_line_drawn_follows_a_drag_and_escape_ends_the_edit() {
        let mut app = grid_plan();
        app.set_picked_grids(vec![0]);
        let _ = app.update(Message::EditMode);
        let p = app.handles_shown().unwrap()[1].unwrap();
        let (w, h) = app.viewport_size;
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Box { x0: p.0, y0: p.1, x1: p.0, y1: p.1 - 20., width: w, height: h, done: false, add: false }));
        let drawn = app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap().datums;
        assert!(drawn[0].b[1] > 8.0, "the drawing shows the end where it is dragged to");
        let _ = app.update(Message::Escape);
        assert!(app.modeller.grid_edit.is_none());
        assert_eq!(app.marks_layer(app.theme.palette(), openaec_ui::Language::English).unwrap().datums[0].b[1], 8.0);
    }

    #[test]
    fn in_a_floor_plan_a_click_on_a_picked_bubble_names_the_grid_line_and_delete_removes_it() {
        let mut app = grid_plan();
        app.modeller.touched = true;
        app.keep_model_history();
        let before = app.modeller.model.grids().to_vec();
        app.set_picked_grids(vec![0]);
        let (w, h) = app.viewport_size;
        let shown = app.picked_grid.unwrap();
        let datum = app.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(g) if g == shown)).unwrap();
        let bubble = datum.bubbles(&app.camera.view_proj(w / h), (w, h)).unwrap()[1].0;
        plan_click(&mut app, (bubble.x, bubble.y));
        assert!(app.modeller.grid_name_edit.is_some(), "the bubble opens the name");
        let _ = app.update(Message::GridNameTyped("Z9".into()));
        let _ = app.update(Message::GridNameApply);
        assert_eq!(app.modeller.model.grids()[0].name, "Z9");
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids(), before.as_slice(), "the name is one step");
        app.set_picked_grids(vec![0]);
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.modeller.model.grids().len(), 2);
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids(), before.as_slice(), "the removal is one step");
    }

    #[test]
    fn tab_edits_the_selected_grid_ends_and_escape_restores_them() {
        let mut app = three_grid_lines();
        app.modeller.touched = true;
        app.keep_model_history();
        app.set_picked_grids(vec![0, 1]);
        let before = app.modeller.model.grids().to_vec();
        assert!(app.wants_tab());
        let _ = app.update(Message::EditMode);
        let handles = app.handles_shown().unwrap();
        assert_eq!(handles.len(),4);
        let p = handles[1].unwrap();
        let (width, height) = app.viewport_size;
        let move_end = |done| Message::Navigate(crate::viewport::Navigate::Box {
            x0: p.0, y0: p.1, x1: p.0 + 5., y1: p.1 - 20., width, height, done, add: false,
        });
        let _ = app.update(move_end(false));
        assert_eq!(app.modeller.model.grids(), before.as_slice());
        assert!(app.handles_shown().unwrap()[1].unwrap().1 < p.1);
        let _ = app.update(move_end(true));
        let now = app.modeller.model.grids();
        assert_eq!(now[0].start,before[0].start);
        assert!(now[0].end.y > before[0].end.y);
        assert_eq!(now[0].end.x,before[0].end.x);
        assert_eq!(now[2],before[2]);
        let _ = app.update(Message::Escape);
        assert_eq!(app.modeller.model.grids(),before.as_slice());
        assert!(app.modeller.grid_edit.is_none());
        let _ = app.update(Message::EditMode);
        drag(&mut app,p,(p.0,p.1-20.));
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.grid_edit.is_none());
        assert_ne!(app.modeller.model.grids(),before.as_slice());
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids(), before.as_slice());
    }

    #[test]
    fn a_series_typed_beside_a_picked_grid_line_adds_parallel_lines_with_the_next_names() {
        use super::modeller_lib::modelling;
        use suite_modeller::grids::spacings;
        use suite_modeller::grids::SeriesMessage;
        use crate::app::Message;
        use glam::DVec2;
        assert_eq!(spacings("5000 3000 3x5400"), Some(vec![5.0, 3.0, 5.4, 5.4, 5.4]));
        assert_eq!(spacings(" 2X1200,5 "), Some(vec![1.2005, 1.2005]));
        for wrong in ["", "abc", "0", "-5", "3x", "x5", "0x5"] {
            assert_eq!(spacings(wrong), None, "{wrong}");
        }
        let mut app = modelling();
        // a line up the plan is numbered: its series goes to the right
        app.add_grid_line(DVec2::new(0.0, 0.0), DVec2::new(0.0, 8.0)).unwrap();
        assert!(app.grid_series_overlay(crate::theme::ThemeKind::Light.palette(), openaec_ui::Language::English).is_some());
        // the field for the series is in the right pane, not over the view: there only when asked for
        let light = crate::theme::ThemeKind::Light.palette();
        assert!(app.grid_series_options(light, openaec_ui::Language::English).is_none());
        let _ = app.update(Message::GridSeries(SeriesMessage::Toggle));
        assert!(app.grid_series_options(light, openaec_ui::Language::English).is_some());
        let _ = app.update(Message::GridSeries(SeriesMessage::Typed("5000 2x3000".into())));
        let _ = app.update(Message::GridSeries(SeriesMessage::Create));
        let lines: Vec<(String, f64)> = app.modeller.model.grids().iter().map(|g| (g.name.clone(), g.start.x)).collect();
        assert_eq!(lines, [("1".to_string(), 0.0), ("2".to_string(), 5.0), ("3".to_string(), 8.0), ("4".to_string(), 11.0)]);
        assert!(app.modeller.grid_series.is_none() && app.picked_modelled_grid() == Some(0), "the field closes, the line stays picked");
        // a line across the plan is lettered: its series goes up
        app.add_grid_line(DVec2::new(12.0, 0.0), DVec2::new(-1.0, 0.0)).unwrap();
        assert!(app.add_grid_series(&[4.0]));
        let across: Vec<(String, f64)> = app.modeller.model.grids().iter().skip(4).map(|g| (g.name.clone(), g.start.y)).collect();
        assert_eq!(across, [("A".to_string(), 0.0), ("B".to_string(), 4.0)]);
        // a text that is no series adds nothing
        let _ = app.update(Message::GridSeries(SeriesMessage::Typed("abc".into())));
        let _ = app.update(Message::GridSeries(SeriesMessage::Create));
        assert_eq!(app.modeller.model.grids().len(), 6);
    }

    #[test]
    fn copy_and_move_take_the_picked_grid_line_when_no_element_is_selected() {
        use suite_modeller::transform::TransformKind;
        let mut app = modelling();
        app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
        app.show_modelled();
        app.pick_grid(Some(0));
        // CO: from one click to the next, the line stays and a parallel one gets the next number
        let _ = app.update(Message::Transform(TransformKind::Copy));
        // (a click near a grid line's end snaps to it, so the clicks are on the ends)
        click(&mut app, 2.0, -1.0);
        click(&mut app, 7.4, -1.0);
        assert_eq!(names(&app), ["1", "2"]);
        let grids = app.modeller.model.grids();
        assert_eq!((grids[0].start, grids[1].start, grids[1].end), (DVec2::new(2.0, -1.0), DVec2::new(7.4, -1.0), DVec2::new(7.4, 8.0)));
        assert_eq!(app.picked_grid, Some(1), "the copy is picked, to copy on");
        // MV: the picked line itself goes, and keeps its name
        let _ = app.update(Message::Transform(TransformKind::Move));
        click(&mut app, 7.4, -1.0);
        click(&mut app, 9.0, -1.0);
        assert_eq!(names(&app), ["1", "2"]);
        assert_eq!(app.modeller.model.grids()[1].start, DVec2::new(9.0, -1.0));
        // a turn takes it too: by the angle typed, about its own middle
        let light = crate::theme::ThemeKind::Light.palette();
        assert!(app.turn_options(light, openaec_ui::Language::English).is_none());
        let _ = app.update(Message::Transform(TransformKind::Rotate));
        assert!(app.turn_options(light, openaec_ui::Language::English).is_some(), "the angle field is in the right pane");
        let _ = app.update(Message::TurnTyped("90".into()));
        let _ = app.update(Message::TurnApply);
        let turned = &app.modeller.model.grids()[1];
        assert!(app.modeller.transform.is_none());
        assert!((turned.start - DVec2::new(13.5, 3.5)).length() < 1e-9 && (turned.end - DVec2::new(4.5, 3.5)).length() < 1e-9, "{turned:?}");
        assert_eq!(app.picked_grid, Some(1), "it stays picked");
    }

    #[test]
    fn a_box_picks_several_grid_lines_which_are_dragged_turned_and_deleted_together() {
        use crate::viewport::Navigate;
        let mut app = modelling();
        app.modeller.in_modeller = true;
        for x in [2.0, 5.0, 8.0] {
            app.add_grid_line(DVec2::new(x, -1.0), DVec2::new(x, 8.0)).unwrap();
        }
        let (w, h) = app.viewport_size;
        let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
        // a box drawn to the right over the first two, whole: they are picked, the third is not
        let (a, b) = (at(&app, 1.0, 9.0), at(&app, 6.0, -2.0));
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let _ = app.update(Message::Navigate(Navigate::Box { x0, y0, x1, y1, width: w, height: h, done: true, add: false }));
        assert_eq!(app.picked_modelled_grids(), [0, 1]);
        // a drag that starts on one of them moves both, as one step
        let (from, to) = (at(&app, 2.0, 3.0), at(&app, 3.5, 3.0));
        let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done: false, add: false }));
        let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done: true, add: false }));
        let xs: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.start.x).collect();
        assert!((xs[0] - 3.5).abs() < 0.011 && (xs[1] - 6.5).abs() < 0.011 && xs[2] == 8.0, "{xs:?}");
        assert!(app.box_select.is_none() && app.modeller.grid_drag.is_none());
        assert_eq!(app.picked_modelled_grids(), [0, 1], "they stay picked");
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids()[0].start.x, 2.0, "one step back");
        let _ = app.update(Message::Redo);
        // dragged to near the side of a wall that runs its way, the line held lands on that side
        use bim_core::element::PlanarForm;
        let form = PlanarForm::Wall { start: DVec2::new(12.0, -1.0), end: DVec2::new(12.0, 8.0), base: 0.0, height: 3.0 };
        app.add_element("Wall", None, Shape::Planar(bim_core::PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: None })).unwrap();
        app.set_picked_grids(vec![2]);
        let (from, to) = (at(&app, 8.0, 3.0), at(&app, 11.6, 3.0));
        for done in [false, true] {
            let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done, add: false }));
        }
        assert!((app.modeller.model.grids()[2].start.x - 11.85).abs() < 1e-9, "{:?}", app.modeller.model.grids()[2]);
        // and near its middle, on its axis
        let (from, to) = (at(&app, 11.85, 3.0), at(&app, 12.04, 3.0));
        for done in [false, true] {
            let _ = app.update(Message::Navigate(Navigate::Box { x0: from.0, y0: from.1, x1: to.0, y1: to.1, width: w, height: h, done, add: false }));
        }
        assert!((app.modeller.model.grids()[2].start.x - 12.0).abs() < 1e-9, "{:?}", app.modeller.model.grids()[2]);
        // Delete takes both
        app.set_picked_grids(vec![0, 1]);
        let _ = app.update(Message::DeletePicked);
        assert_eq!(names(&app), ["3"]);
    }

    #[test]
    fn two_clicks_draw_a_grid_line_that_names_itself_and_is_picked() {
        let mut app = modelling();
        let _ = app.update(Message::GridTool);
        assert!(app.modeller.grid_tool && app.grid_hint(openaec_ui::Language::English).is_some());
        click(&mut app, 2.0, -1.0);
        // nearly straight up: put in line with the first point
        click(&mut app, 2.05, 8.0);
        assert!(app.modeller.grid_tool && app.modeller.points.is_empty(), "the tool stays on for the next line");
        let grid = &app.modeller.model.grids()[0];
        assert_eq!((grid.name.as_str(), grid.start, grid.end), ("1", DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)));
        assert_eq!(names(&app), ["1"]);
        assert_eq!(app.picked_grid, Some(0));
        // one across it: lettered
        click(&mut app, -1.0, 3.0);
        click(&mut app, 9.0, 3.0);
        assert_eq!(names(&app), ["1", "A"]);
        // a click of a modelling tool snaps to where they cross
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        click(&mut app, 2.2, 3.2);
        let column = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid);
        let Shape::Linear(l) = column else { panic!() };
        assert_eq!(l.start.truncate(), DVec2::new(2.0, 3.0));
        app.set_model_tool(None);
    }

    #[test]
    fn a_grid_line_is_taken_back_removed_and_refused_without_length() {
        let mut app = modelling();
        let _ = app.update(Message::GridTool);
        click(&mut app, 0.0, 0.0);
        click(&mut app, 0.0, 6.0);
        click(&mut app, 4.0, 0.0);
        click(&mut app, 4.0, 6.0);
        assert_eq!(names(&app), ["1", "2"]);
        // Esc with no point given puts the tool away at once
        let _ = app.update(Message::Escape);
        assert!(!app.modeller.grid_tool);
        // undo takes the last one back, redo gives it again
        let _ = app.update(Message::Undo);
        assert_eq!(names(&app), ["1"]);
        let _ = app.update(Message::Redo);
        assert_eq!(names(&app), ["1", "2"]);
        // Delete removes the picked one
        app.pick_grid(Some(0));
        let _ = app.update(Message::DeletePicked);
        assert_eq!(names(&app), ["2"]);
        assert_eq!(app.picked_grid, None);
        // a line without length is refused and the tool stays on; Esc drops the point, then the tool
        let _ = app.update(Message::GridTool);
        click(&mut app, 8.0, 8.0);
        click(&mut app, 8.0, 8.0);
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::ZeroLength));
        assert!(app.modeller.grid_tool);
        click(&mut app, 1.0, 1.0);
        let _ = app.update(Message::Escape);
        assert!(app.modeller.grid_tool && app.modeller.points.is_empty());
        let _ = app.update(Message::Escape);
        assert!(!app.modeller.grid_tool);
    }

    #[test]
    fn every_grid_line_is_picked_at_once() {
        let mut app = three_grid_lines();
        app.pick_grid(None);
        let _ = app.update(Message::GridSelectAll);
        assert_eq!(app.picked_modelled_grids(), [0, 1, 2]);
        // grid lines and elements are not picked together
        assert!(app.selected_modelled().is_empty());
        // none to pick in a project without
        let mut app = modelling();
        assert!(!app.select_all_grids());
    }

    #[test]
    fn the_length_typed_goes_to_every_grid_line_picked_and_is_one_step() {
        let mut app = three_grid_lines();
        let _ = app.update(Message::GridSelectAll);
        // they differ in length (9, 5, 9): the field shows nothing until one is typed
        assert_eq!(app.grid_length_text(), "");
        let _ = app.update(Message::GridLength("12000".into()));
        assert_eq!(app.grid_length_text(), "12000", "what is typed shows as typed");
        let _ = app.update(Message::GridLengthDone);
        let ends: Vec<(DVec2, DVec2)> = app.modeller.model.grids().iter().map(|g| (g.start, g.end)).collect();
        assert_eq!(
            ends,
            [(DVec2::new(2.0, -1.0), DVec2::new(2.0, 11.0)), (DVec2::new(5.0, -1.0), DVec2::new(5.0, 11.0)), (DVec2::new(8.0, -1.0), DVec2::new(8.0, 11.0))],
            "the starts stay, the ends go to 12 m"
        );
        assert_eq!(app.grid_length_text(), "12000", "they have one length now");
        assert_eq!(app.picked_modelled_grids(), [0, 1, 2], "they stay picked");
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids()[1].end, DVec2::new(5.0, 4.0), "one step back");
        // a comma is a decimal point, and a length of nothing is refused
        let _ = app.update(Message::GridLength("6500,0".into()));
        let _ = app.update(Message::GridLengthDone);
        assert_eq!(app.modeller.model.grids()[1].end, DVec2::new(5.0, 5.5));
        let _ = app.update(Message::GridLength("0".into()));
        let _ = app.update(Message::GridLengthDone);
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotPositive));
        assert_eq!(app.modeller.model.grids()[1].end, DVec2::new(5.0, 5.5));
        // what is not a number leaves them alone
        let _ = app.update(Message::GridLength("abc".into()));
        let _ = app.update(Message::GridLengthDone);
        assert_eq!(app.modeller.model.grids()[0].end, DVec2::new(2.0, 5.5));
    }

    #[test]
    fn a_drag_by_a_bubble_changes_the_length_of_every_grid_line_picked_by_the_same_distance() {
        let mut app = three_grid_lines();
        let _ = app.update(Message::GridSelectAll);
        let (w, h) = app.viewport_size;
        let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
        // the bubble at the far end of the first line, pulled 2 m on
        let from = bubble(&app, 0, 1);
        let (a, b) = (at(&app, 2.0, 8.0), at(&app, 2.0, 10.0));
        drag(&mut app, from, (from.0 + b.0 - a.0, from.1 + b.1 - a.1));
        let tops: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.end.y).collect();
        assert!((tops[0] - 10.0).abs() < 0.05 && (tops[1] - 6.0).abs() < 0.05 && (tops[2] - 10.0).abs() < 0.05, "{tops:?}");
        assert!(app.modeller.model.grids().iter().all(|g| g.start.y == -1.0), "the starts stay");
        assert_eq!(names(&app), ["1", "2", "3"]);
        assert_eq!(app.picked_modelled_grids(), [0, 1, 2], "they stay picked");
        assert!(app.modeller.grid_drag.is_none());
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids()[0].end, DVec2::new(2.0, 8.0), "one step");
        // the bubble at the start end moves the start; a line that would shrink to nothing stays as it is
        let from = bubble(&app, 0, 0);
        let (a, b) = (at(&app, 2.0, -1.0), at(&app, 2.0, 5.0));
        drag(&mut app, from, (from.0 + b.0 - a.0, from.1 + b.1 - a.1));
        let g = app.modeller.model.grids();
        assert!((g[0].start.y - 5.0).abs() < 0.05 && g[0].end.y == 8.0, "{:?}", g[0]);
        assert!(g[1].start.y == -1.0 && g[1].end.y == 4.0, "the short one would pass its other end: it stays {:?}", g[1]);
    }

    #[test]
    fn a_grid_line_not_picked_is_dragged_at_once_and_alone() {
        let mut app = three_grid_lines();
        let (w, h) = app.viewport_size;
        let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
        // nothing picked: grabbed by its line, the middle one moves, the others stay
        app.pick_grid(None);
        assert!(app.picked_modelled_grids().is_empty());
        let (from, to) = (at(&app, 5.0, 2.0), at(&app, 6.2, 2.0));
        drag(&mut app, from, to);
        let xs: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.start.x).collect();
        assert!(xs[0] == 2.0 && (xs[1] - 6.2).abs() < 0.011 && xs[2] == 8.0, "{xs:?}");
        assert_eq!(app.picked_modelled_grids(), [1], "it is picked after");
        assert!(app.box_select.is_none());
    }

    #[test]
    fn a_locked_grid_line_is_not_moved_dragged_lengthened_or_deleted() {
        use suite_modeller::transform::TransformKind;
        let mut app = three_grid_lines();
        // the middle one is locked
        app.set_picked_grids(vec![1]);
        let _ = app.update(Message::GridLock);
        assert!(app.modeller.model.grid_locked(1) && app.picked_grids_locked());
        assert_eq!(app.locked_shown_grids(), [app.shown_grid(1).unwrap()]);
        let _ = app.update(Message::GridSelectAll);
        // a drag of all three moves the free ones, the locked one stays, picked, and the status line says why
        let (w, h) = app.viewport_size;
        let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
        let (from, to) = (at(&app, 2.0, 3.0), at(&app, 3.5, 3.0));
        drag(&mut app, from, to);
        let xs: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.start.x).collect();
        assert!((xs[0] - 3.5).abs() < 0.011 && xs[1] == 5.0 && (xs[2] - 9.5).abs() < 0.011, "{xs:?}");
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::Locked));
        assert_eq!(app.picked_modelled_grids(), [0, 1, 2]);
        // a drag that starts on the locked one alone moves nothing, and starts no selection box
        app.set_picked_grids(vec![1]);
        let (from, to) = (at(&app, 5.0, 2.0), at(&app, 6.0, 2.0));
        drag(&mut app, from, to);
        assert_eq!(app.modeller.model.grids()[1].start.x, 5.0);
        assert!(app.box_select.is_none());
        // a length typed leaves it too
        let _ = app.update(Message::GridSelectAll);
        let _ = app.update(Message::GridLength("20000".into()));
        let _ = app.update(Message::GridLengthDone);
        let tops: Vec<f64> = app.modeller.model.grids().iter().map(|g| g.end.y).collect();
        assert_eq!(tops, [19.0, 4.0, 19.0]);
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::Locked));
        // Move takes the free ones as well
        let _ = app.update(Message::Transform(TransformKind::Move));
        click(&mut app, 3.5, -1.0);
        click(&mut app, 4.5, -1.0);
        assert_eq!(app.modeller.model.grids()[1].start.x, 5.0);
        // Delete takes the free ones; the locked one stays, picked, under its own name
        let _ = app.update(Message::GridSelectAll);
        let _ = app.update(Message::DeletePicked);
        assert_eq!(names(&app), ["2"]);
        assert_eq!(app.picked_modelled_grids(), [0]);
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::Locked));
        // unlocked (the button again, all being locked), it goes
        let _ = app.update(Message::GridLock);
        assert!(!app.modeller.model.grid_locked(0));
        let _ = app.update(Message::DeletePicked);
        assert!(names(&app).is_empty());
    }


    #[test]
    fn a_dragged_grid_line_slides_sideways_only_and_does_not_drift_along_its_length() {
        let mut app = three_grid_lines();
        let (w, h) = app.viewport_size;
        let at = |app: &crate::app::App, x: f64, y: f64| app.on_screen(glam::DVec3::new(x, y, 0.0), w, h).unwrap();
        app.pick_grid(None);
        // the cursor goes 1.2 m across and 3 m up: the line goes 1.2 m across and stays as long
        let (from, to) = (at(&app, 5.0, 2.0), at(&app, 6.2, 5.0));
        drag(&mut app, from, to);
        let line = &app.modeller.model.grids()[1];
        assert!((line.start - DVec2::new(6.2, -1.0)).length() < 0.011 && (line.end - DVec2::new(6.2, 4.0)).length() < 0.011, "{line:?}");
        assert_eq!(line.start.x, line.end.x, "it stays upright");
        // a line across the plan only goes up and down
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.add_grid_line(DVec2::new(-1.0, 3.0), DVec2::new(9.0, 3.0)).unwrap();
        app.pick_grid(None);
        let (from, to) = (at(&app, 2.0, 3.0), at(&app, 6.0, 5.0));
        drag(&mut app, from, to);
        let line = &app.modeller.model.grids()[0];
        assert!((line.start - DVec2::new(-1.0, 5.0)).length() < 0.011 && (line.end - DVec2::new(9.0, 5.0)).length() < 0.011, "{line:?}");
    }

    #[test]
    fn a_click_move_of_a_grid_line_goes_square_to_it_only() {
        use suite_modeller::transform::TransformKind;
        let mut app = three_grid_lines();
        app.show_modelled();
        app.set_picked_grids(vec![2]);
        let _ = app.update(Message::Transform(TransformKind::Move));
        click(&mut app, 8.0, -1.0);
        click(&mut app, 9.5, 3.0);
        let line = &app.modeller.model.grids()[2];
        assert_eq!((line.start, line.end), (DVec2::new(9.5, -1.0), DVec2::new(9.5, 8.0)));
    }

    #[test]
    fn the_grid_tool_snaps_to_the_origin_and_to_the_crossings_of_grid_lines() {
        let mut app = modelling();
        // Ortho would hold the second point along an axis: this is about the snap
        app.modeller.snaps.ortho = false;
        app.add_grid_line(DVec2::new(3.0, -2.0), DVec2::new(3.0, 6.0)).unwrap();
        app.add_grid_line(DVec2::new(-2.0, 4.0), DVec2::new(8.0, 4.0)).unwrap();
        app.show_modelled();
        app.pick_grid(None);
        let _ = app.update(Message::GridTool);
        // a click near the origin (a few pixels off) lands exactly on it
        let (sx, sy) = app.on_screen(glam::DVec3::new(0.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: sx + 3.0, y: sy - 2.0, width: 1000.0, height: 800.0, add: false }));
        assert_eq!(app.modeller.points.first().copied(), Some(glam::DVec3::ZERO));
        // the second click near where two grid lines cross lands on the crossing
        let (sx, sy) = app.on_screen(glam::DVec3::new(3.0, 4.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: sx - 2.0, y: sy + 2.0, width: 1000.0, height: 800.0, add: false }));
        let line = app.modeller.model.grids().last().unwrap();
        assert_eq!((line.start, line.end), (DVec2::ZERO, DVec2::new(3.0, 4.0)));
        // and another tool snaps to the crossing too: the first point of a wall
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        let (sx, sy) = app.on_screen(glam::DVec3::new(3.0, 4.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x: sx + 2.0, y: sy - 3.0, width: 1000.0, height: 800.0, add: false }));
        assert_eq!(app.modeller.points.first().copied(), Some(glam::DVec3::new(3.0, 4.0, 0.0)));
    }

    #[test]
    fn a_new_project_shows_its_origin_at_zero_and_other_tools_snap_to_it() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        // the mark sits at (0, 0, 0) of a project that has no model opened
        let mark = app.project_origin_mark(openaec_ui::Language::English).unwrap();
        assert_eq!((mark.0, mark.1.as_str()), (glam::Vec3::ZERO, "Origin"));
        assert_eq!(app.project_origin_mark(openaec_ui::Language::Dutch).unwrap().1, "Oorsprong");
        // outside the Modeller there is none
        app.modeller.in_modeller = false;
        assert!(app.project_origin_mark(openaec_ui::Language::English).is_none());
    }
    #[test]
    fn the_lock_button_locks_all_picked_unless_all_are_locked_and_is_a_step_to_take_back() {
        let mut app = three_grid_lines();
        // nothing picked: nothing to lock
        app.pick_grid(None);
        assert!(!app.toggle_grid_lock());
        app.set_picked_grids(vec![0]);
        let _ = app.update(Message::GridLock);
        let _ = app.update(Message::GridSelectAll);
        // one of three is locked: the button locks the rest
        assert!(!app.picked_grids_locked());
        let _ = app.update(Message::GridLock);
        assert!((0..3).all(|i| app.modeller.model.grid_locked(i)));
        let _ = app.update(Message::Undo);
        assert_eq!((0..3).map(|i| app.modeller.model.grid_locked(i)).collect::<Vec<_>>(), [true, false, false], "one step back");
        let _ = app.update(Message::Redo);
        // all locked: it unlocks them
        let _ = app.update(Message::GridLock);
        assert!((0..3).all(|i| !app.modeller.model.grid_locked(i)));
        assert!(app.locked_shown_grids().is_empty());
    }

    #[test]
    fn new_grid_lines_are_locked_when_asked() {
        use suite_modeller::transform::TransformKind;
        let mut app = modelling();
        // not to begin with
        app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
        assert!(!app.modeller.model.grid_locked(0));
        let _ = app.update(Message::GridLockNew(true));
        // one drawn, a series beside it, a copy of it
        app.add_grid_line(DVec2::new(4.0, -1.0), DVec2::new(4.0, 8.0)).unwrap();
        assert!(app.modeller.model.grid_locked(1));
        app.set_picked_grids(vec![0]);
        assert!(app.add_grid_series(&[3.0, 3.0]));
        assert_eq!(app.modeller.model.grids().len(), 4);
        assert!(!app.modeller.model.grid_locked(0) && (1..4).all(|i| app.modeller.model.grid_locked(i)));
        app.set_picked_grids(vec![0]);
        let _ = app.update(Message::Transform(TransformKind::Copy));
        click(&mut app, 2.0, -1.0);
        click(&mut app, 9.0, -1.0);
        assert_eq!(app.modeller.model.grids().len(), 5);
        assert!(app.modeller.model.grid_locked(4) && !app.modeller.model.grid_locked(0));
        let _ = app.update(Message::GridLockNew(false));
        app.add_grid_line(DVec2::new(12.0, -1.0), DVec2::new(12.0, 8.0)).unwrap();
        assert!(!app.modeller.model.grid_locked(5));
    }

    #[test]
    fn a_locked_grid_line_is_written_with_the_project_and_read_back_locked() {
        let mut app = three_grid_lines();
        app.set_picked_grids(vec![2]);
        let _ = app.update(Message::GridLock);
        let json = serde_json::to_value(app.modeller.model.grids()).unwrap();
        let read: Vec<bim_core::GridDef> = serde_json::from_value(json).unwrap();
        assert_eq!(read.iter().map(|g| g.locked).collect::<Vec<_>>(), [false, false, true]);
    }

    /// Types `text` the way the keyboard does while a tool draws, then Enter.
    fn type_and_enter(app: &mut crate::app::App, text: &str) {
        for c in text.chars() {
            let _ = app.update(Message::ToolDigit(c));
        }
        let _ = app.update(Message::MeasureFinish);
    }

    fn type_name(app: &mut crate::app::App, name: &str) {
        let _ = app.update(Message::GridName(name.into()));
        let _ = app.update(Message::GridNameDone);
    }

    fn starts(app: &crate::app::App) -> Vec<(String, f64, f64)> {
        app.modeller.model.grids().iter().map(|g| (g.name.clone(), g.start.x, g.start.y)).collect()
    }

    #[test]
    fn copy_with_typed_distances_makes_a_row_of_grid_lines_in_one_step() {
        use suite_modeller::transform::TransformKind;
        let mut app = modelling();
        app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
        app.show_modelled();
        app.pick_grid(Some(0));
        let _ = app.update(Message::Transform(TransformKind::Copy));
        // no click is needed: the distances are typed at once, one after another
        type_and_enter(&mut app, "5400, 5400, 3600");
        let rounded: Vec<(String, f64, f64)> = starts(&app).into_iter().map(|(n, x, y)| (n, (x * 1000.0).round() / 1000.0, y)).collect();
        assert_eq!(rounded, [("1".into(), 2.0, -1.0), ("2".into(), 7.4, -1.0), ("3".into(), 12.8, -1.0), ("4".into(), 16.4, -1.0)]);
        // each copy keeps the length of its source
        assert!(app.modeller.model.grids().iter().all(|g| (g.end.y - 8.0).abs() < 1e-9));
        assert!(app.modeller.transform.is_none() && app.modeller.length_typed.is_empty());
        assert_eq!(app.picked_modelled_grids(), vec![3], "the last copy is picked, to copy on");
        let _ = app.update(Message::Undo);
        assert_eq!(names(&app), ["1"], "one undo takes the row back");
    }

    #[test]
    fn copy_with_a_count_and_a_spacing_goes_towards_the_cursor_and_names_letters() {
        use suite_modeller::transform::TransformKind;
        let mut app = modelling();
        app.add_grid_line(DVec2::new(-1.0, 4.0), DVec2::new(9.0, 4.0)).unwrap();
        app.show_modelled();
        app.pick_grid(Some(0));
        let _ = app.update(Message::Transform(TransformKind::Copy));
        // the cursor is below the line: the copies go down
        app.modeller.cursor = Some(glam::DVec3::new(3.0, 1.0, 0.0));
        type_and_enter(&mut app, "3*2500");
        let ys: Vec<(String, f64)> = app.modeller.model.grids().iter().map(|g| (g.name.clone(), (g.start.y * 1000.0).round() / 1000.0)).collect();
        assert_eq!(ys, [("A".into(), 4.0), ("B".into(), 1.5), ("C".into(), -1.0), ("D".into(), -3.5)]);
        // a text that is no list leaves everything as it is, and stays typed
        let _ = app.update(Message::Transform(TransformKind::Copy));
        for c in "abc".chars() {
            let _ = app.update(Message::ToolDigit(c));
        }
        let _ = app.update(Message::MeasureFinish);
        assert_eq!(app.modeller.model.grids().len(), 4);
    }

    #[test]
    fn a_click_copy_of_a_grid_line_goes_square_to_it_and_every_picked_line_is_copied() {
        use suite_modeller::transform::TransformKind;
        let mut app = three_grid_lines();
        app.show_modelled();
        // the first two, together
        app.set_picked_grids(vec![0, 1]);
        let _ = app.update(Message::Transform(TransformKind::Copy));
        // 3 m across, 2 m up: only the 3 m counts
        click(&mut app, 2.0, -1.0);
        click(&mut app, 5.0, 1.0);
        let grids = app.modeller.model.grids();
        assert_eq!(names(&app), ["1", "2", "3", "4", "5"]);
        assert_eq!((grids[3].start, grids[3].end), (DVec2::new(5.0, -1.0), DVec2::new(5.0, 8.0)));
        assert_eq!((grids[4].start, grids[4].end), (DVec2::new(8.0, -1.0), DVec2::new(8.0, 4.0)));
    }

    #[test]
    fn a_copy_names_itself_in_every_floor_plan_and_the_name_can_be_changed() {
        use suite_modeller::transform::TransformKind;
        let mut app = modelling();
        app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
        app.show_modelled();
        // a second storey, with its plan shown
        app.document.add_level("Level 1", 3.0).unwrap();
        app.show_modelled();
        let level = std::sync::Arc::<str>::from(app.document.levels()[1].path.as_str());
        let _ = app.update(Message::Browser(suite_modeller::browser::BrowserMessage::Level(level)));
        assert!(app.shown_view().is_some(), "a floor plan is shown");
        app.pick_grid(Some(0));
        let _ = app.update(Message::Transform(TransformKind::Copy));
        type_and_enter(&mut app, "5400");
        assert_eq!(names(&app), ["1", "2"]);
        assert!((app.modeller.model.grids()[1].start.x - 7.4).abs() < 1e-9);
        // the copy is picked: its name is typed in the properties
        type_name(&mut app, "B1");
        assert_eq!(names(&app), ["1", "B1"]);
        // a name in use, or none, is not taken
        type_name(&mut app, "1");
        type_name(&mut app, "  ");
        assert_eq!(names(&app), ["1", "B1"]);
        let _ = app.update(Message::Undo);
        assert_eq!(names(&app), ["1", "2"], "the rename is a step of its own");
    }

    #[test]
    fn selected_grid_bubble_renames_only_its_line_and_respects_locks() {
        use crate::app::Message;
        use crate::viewport::Navigate;
        let mut app = three_grid_lines();
        app.pick_grid(None);
        let click = |app: &mut crate::app::App, end| {
            let (width, height) = app.viewport_size;
            let (x, y) = bubble(app, 0, end);
            let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width, height, add: false }));
        };
        let original = app.modeller.model.grids().to_vec();
        click(&mut app, 0);
        assert!(app.modeller.grid_name_edit.is_none());
        click(&mut app, 1);
        assert_eq!(app.modeller.grid_name_edit.as_ref().unwrap().value, original[0].name);
        for bad in [String::from(" "), original[1].name.clone()] {
            let _ = app.update(Message::GridNameTyped(bad));
            let _ = app.update(Message::GridNameApply);
            assert!(app.modeller.grid_name_edit.is_some());
            assert_eq!(app.modeller.model.grids(), original);
        }
        let _ = app.update(Message::GridNameTyped("  A-12  ".into()));
        let _ = app.update(Message::GridNameApply);
        assert!(app.modeller.grid_name_edit.is_none());
        assert_eq!(app.modeller.model.grids()[0].name, "A-12");
        assert_eq!(app.model.as_ref().unwrap().project.grids[0].name, "A-12");
        assert_eq!(&app.modeller.model.grids()[1..], &original[1..]);
        click(&mut app, 0);
        let _ = app.update(Message::GridNameTyped("100".into()));
        let _ = app.update(Message::Escape);
        assert_eq!(app.modeller.model.grids()[0].name, "A-12");
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.grids(), original);
        app.pick_grid(Some(0));
        app.modeller.model.lock_grid(0, true).unwrap();
        click(&mut app, 1);
        assert!(app.modeller.grid_name_edit.is_none());
        assert!(matches!(app.modeller.refusal, Some(bim_core::Refusal::Locked)));
    }
}

pub mod grips {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::edit::{edit_points};
    use crate::app::App;
    use bim_core::{ElementId};
    use glam::{DVec2, DVec3};
    use iced::Color;


    use suite_modeller::edit::EditEvent;

    use suite_modeller::ModelTool;

    use crate::app::Message;

    use crate::viewport::Navigate;

    use bim_core::Refusal;

    use glam::Vec3;

    /// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
    pub fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app
    }

    pub fn click(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    /// Walls drawn through `points`, one after the other; the tool is off after.
    pub fn walls(app: &mut App, points: &[(f64, f64)]) {
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        for &(x, y) in points {
            click(app, x, y);
        }
        app.set_model_tool(None);
    }

    /// Drags grip `index` of the selected element to scene point (x, y).
    pub fn drag(app: &mut App, index: usize, x: f64, y: f64) {
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    }

    pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
        let (p, _) = edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
        (p[0].truncate(), p[1].truncate())
    }

    /// A run of `role` from (0, 0) to (5, 0) at the foot of the level, 400 by 200.
    fn run(app: &mut App, role: bim_core::LinearRole) -> ElementId {
        let shape = bim_core::Shape::Linear(bim_core::LinearDef { start: DVec3::ZERO, end: DVec3::new(5.0, 0.0, 0.0), profile: bim_core::ProfileDef::Rectangle { width: 0.4, height: 0.2 }, roll: 0.0, role });
        let id = app.add_element("Run", None, shape).expect("a run");
        app.keep_model_history();
        id
    }

    #[test]
    fn a_selected_duct_has_the_grips_of_a_beam_and_dragging_an_end_moves_it_in_one_step() {
        let grips = |app: &App| app.grip_overlay(Color::BLACK, Color::WHITE).map(|o| o.points);
        let mut beam = modelling();
        let b = run(&mut beam, bim_core::LinearRole::Member);
        beam.select_modelled(b);
        let beam_grips = grips(&beam).expect("a beam has grips: its ends and its middle");
        assert_eq!(beam_grips, vec![Vec3::ZERO, Vec3::new(5.0, 0.0, 0.0), Vec3::new(2.5, 0.0, 0.0)]);
        for role in [bim_core::LinearRole::Duct, bim_core::LinearRole::Pipe, bim_core::LinearRole::CableTray] {
            let mut app = modelling();
            let id = run(&mut app, role);
            app.select_modelled(id);
            assert_eq!(grips(&app), Some(beam_grips.clone()), "{role:?}");
            // the end grip drags the end, without edit mode; one undo takes it back
            let length = |app: &App| match &app.modeller.model.get(id).unwrap().shape {
                bim_core::Shape::Linear(l) => (l.end - l.start).length(),
                _ => unreachable!(),
            };
            assert!((length(&app) - 5.0).abs() < 1e-9);
            drag(&mut app, 1, 7.0, 0.0);
            assert_eq!(ends(&app, id.0), (DVec2::ZERO, DVec2::new(7.0, 0.0)), "{role:?}");
            assert!((length(&app) - 7.0).abs() < 1e-9 && app.modeller.edit.is_none());
            assert_eq!(app.selected_modelled(), vec![id], "it stays selected, its grips at its new ends");
            let _ = app.update(Message::Undo);
            assert_eq!(ends(&app, id.0), (DVec2::ZERO, DVec2::new(5.0, 0.0)), "one undo: {role:?}");
        }
    }

    #[test]
    fn only_a_kind_that_may_carry_reinforcement_is_given_it() {
        for role in [bim_core::LinearRole::Duct, bim_core::LinearRole::Pipe, bim_core::LinearRole::CableTray] {
            let mut app = modelling();
            let id = run(&mut app, role);
            app.select_modelled(id);
            let _ = app.update(Message::Reinforce(true));
            assert!(app.modeller.model.get(id).unwrap().reinforcement.is_none(), "{role:?} takes no reinforcement");
        }
        // a reinforcing bar is no host for reinforcement either
        let mut app = modelling();
        let id = run(&mut app, bim_core::LinearRole::Member);
        let mut bar = app.modeller.model.get(id).unwrap().clone();
        bar.kind_data = bim_core::LinearData::bar_of(None);
        app.modeller.model.replace(bar).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        assert!(app.modeller.model.get(id).unwrap().reinforcement.is_none());
        // a member is
        let mut app = modelling();
        let id = run(&mut app, bim_core::LinearRole::Member);
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        assert!(app.modeller.model.get(id).unwrap().reinforcement.is_some());
    }

    #[test]
    fn curtain_grip_tracks_the_fixed_end_and_ignores_its_old_axis() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
        click(&mut app, 0., 0.);
        click(&mut app, 8., 0.);
        app.set_model_tool(None);
        app.select_modelled(ElementId(1));
        app.modeller.snaps.polar = true;
        app.modeller.snaps.ortho = false;
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        let (x, y) = app.on_screen(DVec3::new(6., 6.1, 0.), 1000., 800.).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: 1000., height: 800. }));
        let preview = app.placing_overlay(Color::BLACK).unwrap();
        assert_eq!(preview.mark.unwrap().0, suite_modeller::snaps::Snap::Polar);
        assert!((preview.cursor.x - preview.cursor.y).abs() < 1e-5);
        let _ = app.update(Message::Edit(EditEvent::Release));
        let (a, b) = ends(&app, 1);
        assert_eq!(a, DVec2::ZERO);
        assert!(b.distance(DVec2::splat(6.05)) < 0.001);
        assert!(app.modeller.snap_mark.is_none());
        app.modeller.snaps.polar = false;
        app.modeller.snaps.ortho = true;
        app.modeller.snaps.grid = false;
        drag(&mut app, 0, 3.0, 3.1);
        let (a, fixed) = ends(&app, 1);
        assert_eq!(fixed, b);
        assert!(a.distance(DVec2::new(3., 3.1)) > 0.01);
        app.modeller.snaps.ortho = false;
        drag(&mut app, 0, 3.0, 3.1);
        assert!(ends(&app, 1).0.distance(DVec2::new(3., 3.1)) < 0.001);
    }

    #[test]
    fn a_selected_wall_has_grips_and_dragging_an_end_moves_it_without_edit_mode() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
        assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "nothing selected");
        app.select_modelled(ElementId(1));
        let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
        assert_eq!(grips.points, vec![Vec3::ZERO, Vec3::new(5.0, 0.0, 0.0), Vec3::new(2.5, 0.0, 0.0)]);
        drag(&mut app, 1, 7.0, 2.0);
        assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(7.0, 2.0)));
        assert!(app.modeller.edit.is_none(), "no edit mode after");
        assert_eq!(app.selected_modelled(), vec![ElementId(1)], "the wall stays selected, its grips at its new ends");
        assert_eq!(app.grip_overlay(Color::BLACK, Color::WHITE).unwrap().points[1], Vec3::new(7.0, 2.0, 0.0));
    }

    #[test]
    fn in_perspective_a_walls_end_takes_no_point_of_a_storey_below_that_shows_under_the_cursor() {
        let mut app = App::default();
        app.new_model("Level 0");
        let wall = |a: DVec2, b: DVec2, base: f64| bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start: a, end: b, base, height: 2.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let high = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0), 6.0)).unwrap();
        // seen from 14 m above the wall's foot, a point 6 m lower at 20 / 14 of the way from the
        // middle shows where the wall is to end
        let middle = DVec2::new(2.5, 0.0);
        let goal = DVec2::new(1.0, 0.8);
        let below = middle + (goal - middle) * 20.0 / 14.0;
        app.add_element("Wall", None, wall(below, below + DVec2::new(-4.0, 1.0), 0.0)).unwrap();
        app.select_modelled(high);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        (app.camera.ortho, app.camera.distance) = (false, 14.0);
        app.camera.target = (app.model_matrix()).transform_point3(glam::Vec3::new(2.5, 0.0, 6.0));
        let (w, h) = app.viewport_size;
        let to = app.on_screen(goal.extend(6.0), w, h).unwrap();
        let low = app.on_screen(below.extend(0.0), w, h).unwrap();
        assert!((to.0 - low.0).hypot(to.1 - low.1) < 12.0, "the low point shows there too: {to:?} {low:?}");
        let from = app.handles_shown().unwrap()[0].unwrap();
        assert_eq!(app.drag_handle(from, to), Some(0));
        let (start, _) = ends(&app, high.0);
        assert!((start - goal).length() < 0.03, "{start}");
    }

    #[test]
    fn ctrl_and_a_click_on_an_end_picks_it_and_g_and_mv_move_it() {
        use crate::app::modeller::keys::ModelKey;
        for key in [ModelKey::Grab, ModelKey::Move] {
            let mut app = modelling();
            walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
            app.select_modelled(ElementId(1));
            let steps = app.modeller.model.clone();
            let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: true }));
            let _ = app.update(Message::Edit(EditEvent::Release));
            assert!(app.points_picked() && app.modeller.edit.as_ref().unwrap().picked == [1]);
            assert_eq!(app.modeller.model, steps, "nothing moved yet");
            let _ = app.update(Message::ModelKey(key, openaec_ui::Language::English));
            assert!(app.edit_follows_cursor());
            let (x, y) = app.on_screen(DVec3::new(7.0, 2.0, 0.0), 1000.0, 800.0).unwrap();
            // MV asks for its base point first: until that click nothing moves
            if key == ModelKey::Move {
                assert!(app.edit_hover(x, y, 1000.0, 800.0));
                let (bx, by) = app.on_screen(DVec3::new(5.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
                assert!(app.edit_hover(bx + 3.0, by, 1000.0, 800.0));
                assert_eq!(app.modeller.edit.as_ref().unwrap().grab.as_ref().unwrap().delta, DVec3::ZERO);
                app.edit_click();
                assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
                assert!(app.edit_follows_cursor(), "the base point is said, the move goes on");
            }
            assert!(app.edit_hover(x, y, 1000.0, 800.0));
            app.edit_click();
            assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(7.0, 2.0)));
        }
    }

    #[test]
    fn a_wall_selected_on_a_plan_lights_up_whole_also_where_the_plan_does_not_cut_it() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
        let level = app.document.levels()[0].path.clone();
        let plan = app.document.add_plan(&level).unwrap();
        assert!(app.selected_outlines(&plan).is_empty());
        app.select_modelled(ElementId(1));
        let outlines = app.selected_outlines(&plan);
        assert_eq!((outlines.len(), outlines[0].1.len()), (1, 1), "{outlines:?}");
        let xs = outlines[0].1[0].iter().map(|p| p[0]);
        assert!(xs.clone().fold(f64::MAX, f64::min).abs() < 1e-3 && (xs.fold(f64::MIN, f64::max) - 5.0).abs() < 1e-3);
        assert!(std::sync::Arc::ptr_eq(&outlines, &app.selected_outlines(&plan)), "kept until something changes");
        // seen from aside its whole face
        let side = app.document.add_section("A", [-1.0, -2.0], [6.0, -2.0], 10.0).unwrap();
        assert_eq!(app.selected_outlines(&side).len(), 1);
        // and not from a section that looks the other way
        let away = app.document.add_section("B", [6.0, -2.0], [-1.0, -2.0], 10.0).unwrap();
        assert!(app.selected_outlines(&away).is_empty());
    }

    #[test]
    fn the_middle_grip_moves_the_wall_and_the_walls_joined_to_it_follow() {
        let mut app = modelling();
        // three walls in a U, open to the south: 1 west, 2 north, 3 east
        walls(&mut app, &[(0.0, 0.0), (0.0, 4.0), (6.0, 4.0), (6.0, 0.0)]);
        app.select_modelled(ElementId(2));
        drag(&mut app, 2, 3.0, 5.0);
        assert_eq!(ends(&app, 2), (DVec2::new(0.0, 5.0), DVec2::new(6.0, 5.0)), "the north wall a metre north");
        assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(0.0, 5.0)), "the corners go with it");
        assert_eq!(ends(&app, 3), (DVec2::new(6.0, 5.0), DVec2::new(6.0, 0.0)));
    }

    #[test]
    fn a_wall_ending_on_the_moved_one_slides_along_its_own_line_to_meet_it() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
        walls(&mut app, &[(3.0, 0.0), (3.0, 4.0)]);
        // the second starts on the first's axis: a T-junction
        app.select_modelled(ElementId(1));
        drag(&mut app, 2, 3.0, -2.0);
        assert_eq!(ends(&app, 1), (DVec2::new(0.0, -2.0), DVec2::new(6.0, -2.0)));
        assert_eq!(ends(&app, 2), (DVec2::new(3.0, -2.0), DVec2::new(3.0, 4.0)));
        // dragging an END of the first wall brings nothing along: the T stays where it is
        drag(&mut app, 1, 6.0, 2.0);
        assert_eq!(ends(&app, 2), (DVec2::new(3.0, -2.0), DVec2::new(3.0, 4.0)));
    }

    #[test]
    fn dragging_an_end_grip_moves_only_that_end_and_leaves_the_walls_at_the_corner() {
        let mut app = modelling();
        // two walls meeting at (4, 0)
        walls(&mut app, &[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)]);
        app.select_modelled(ElementId(1));
        drag(&mut app, 1, 6.0, 1.0);
        assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(6.0, 1.0)), "that end only");
        assert_eq!(ends(&app, 2), (DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0)), "the wall at the corner stays");
        // and the start end the same way
        drag(&mut app, 0, -5.0, -3.0);
        assert_eq!(ends(&app, 1), (DVec2::new(-5.0, -3.0), DVec2::new(6.0, 1.0)));
    }

    #[test]
    fn a_grip_move_the_kernel_refuses_moves_nothing() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (5.0, 0.0), (5.0, 4.0)]);
        app.select_modelled(ElementId(1));
        // the first wall's end onto its start: no length
        drag(&mut app, 1, 0.0, 0.0);
        assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
        assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
        assert_eq!(ends(&app, 2), (DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0)), "the joined wall stays too");
        assert!(app.modeller.edit.is_none());
    }

    #[test]
    fn esc_drops_a_grip_drag_and_tab_still_opens_edit_mode() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (5.0, 0.0)]);
        app.select_modelled(ElementId(1));
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grips));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.edit.is_none());
        assert_eq!(ends(&app, 1), (DVec2::ZERO, DVec2::new(5.0, 0.0)));
        // Tab on the wall opens its sketch now, and Esc leaves it again
        assert!(app.wants_tab());
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.edit.is_none() && app.modeller.sketch.is_some());
        let _ = app.update(Message::SketchCancel);
        // its points are edit mode's when that is opened
        app.open_edit_mode(ElementId(1));
        assert!(app.modeller.edit.as_ref().is_some_and(|e| !e.grips));
        assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "edit mode shows its own points");
    }
}

pub mod key_actions {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::ModelTool;
    use crate::app::{App};




    use crate::product::Product;

    use crate::shell::{Msg, Studio};

    use iced::keyboard::{key::Named, Key, Modifiers};

    use openaec_ui::keyboard::KeyPress;

    /// The Studio in the Modeller with a new model.
    pub fn modelling_studio() -> Studio {
        let mut studio = Studio::new(App::default());
        studio.set_product(Product::Modeller);
        studio.app.new_model("Level 0");
        studio
    }

    pub fn press_with(studio: &mut Studio, key: &str, modifiers: Modifiers) {
        let _ = studio.update(Msg::Key(KeyPress { key: Key::Character(key.into()), modifiers }));
    }

    pub fn press(studio: &mut Studio, key: &str) {
        press_with(studio, key, Modifiers::empty());
    }

    pub fn escape(studio: &mut Studio) {
        let _ = studio.update(Msg::Key(KeyPress { key: Key::Named(Named::Escape), modifiers: Modifiers::empty() }));
    }

    #[test]
    fn letters_start_the_modellers_tools() {
        let mut studio = modelling_studio();
        press(&mut studio, "w");
        press(&mut studio, "a");
        assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall));
        press(&mut studio, "c");
        press(&mut studio, "l");
        assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Linear(bim_core::LinearKind::Column)));
        // a letter that waits does what it does alone once its time is up
        press(&mut studio, "d");
        assert!(studio.keys.pending().is_some());
        studio.expire_keys(web_time::Instant::now() + web_time::Duration::from_secs(1));
        assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Door));
        press(&mut studio, "s");
        assert!(studio.app.modeller.tool.is_none(), "s selects");
    }

    #[test]
    fn cs_starts_the_tool_of_the_element_selected_with_its_sizes_and_gr_the_grid_tool() {
        let mut studio = modelling_studio();
        let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::ZERO, end: glam::DVec2::new(4.0, 0.0), base: 0.0, height: 2.4 };
        let wall = studio.app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.35, openings: Vec::new(), build_up: None })).unwrap();
        // nothing selected: CS does nothing
        press(&mut studio, "c");
        press(&mut studio, "s");
        assert!(studio.app.modeller.tool.is_none());
        studio.app.select_modelled(wall);
        press(&mut studio, "c");
        press(&mut studio, "s");
        assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall));
        let s = studio.app.modeller.placement.of(ModelTool::Wall);
        assert_eq!((s.width, s.height), (0.35, Some(2.4)), "the next wall is as thick and as high");
        // GR with the wall selected: G grabs it, R lets it go where it was and starts the grid
        escape(&mut studio);
        studio.app.select_modelled(wall);
        let before = studio.app.modeller.model.get(wall).cloned();
        press(&mut studio, "g");
        assert!(studio.app.modeller.grab.is_some());
        press(&mut studio, "r");
        assert!(studio.app.modeller.grab.is_none() && studio.app.modeller.grid_tool);
        assert_eq!(studio.app.modeller.model.get(wall).cloned(), before);
    }

    #[test]
    fn the_viewer_keeps_its_keys_and_ctrl_its_shortcuts() {
        let mut studio = modelling_studio();
        studio.set_product(Product::Viewer);
        press(&mut studio, "i");
        assert!(!studio.app.modeller.grid_tool, "i is no key of the Viewer");
        studio.set_product(Product::Modeller);
        // Ctrl or Alt with a letter is not a Modeller key
        press_with(&mut studio, "i", Modifiers::CTRL);
        press_with(&mut studio, "i", Modifiers::ALT);
        assert!(!studio.app.modeller.grid_tool);
        assert!(studio.app.modeller.tool.is_none());
    }

    #[test]
    fn the_apps_own_letters_still_work_in_the_modeller() {
        let mut studio = modelling_studio();
        studio.app.camera.ortho = true;
        // p: perspective, a shortcut of the app, after the Modeller waited for pl (a polyline)
        press(&mut studio, "p");
        assert!(studio.app.camera.ortho, "it waits for the l");
        studio.expire_keys(web_time::Instant::now() + web_time::Duration::from_secs(1));
        assert!(!studio.app.camera.ortho);
        // f: fit, after the Modeller waited for fl (a wall to fit to)
        let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::ZERO, end: glam::DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        studio.app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        studio.app.camera.distance = 1.0e6;
        press(&mut studio, "f");
        studio.expire_keys(web_time::Instant::now() + web_time::Duration::from_secs(1));
        assert!(studio.app.camera.distance < 1.0e6, "fitted");
    }

    #[test]
    fn in_edit_mode_letters_start_no_tool_and_select_leaves_it() {
        let mut studio = modelling_studio();
        let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::ZERO, end: glam::DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        let wall = studio.app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        studio.app.select_modelled(wall);
        studio.app.open_edit_mode(wall);
        assert!(studio.app.modeller.edit.is_some());
        press(&mut studio, "w");
        press(&mut studio, "a");
        assert!(studio.app.modeller.tool.is_none(), "no Wall tool while editing");
        let _ = studio.update(Msg::App(crate::app::Message::SelectTool));
        assert!(studio.app.modeller.edit.is_none() && studio.app.selecting(), "Select leaves edit mode");
    }

    #[test]
    fn digits_are_a_distance_only_while_a_point_is_grabbed() {
        let mut studio = modelling_studio();
        let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::ZERO, end: glam::DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        let wall = studio.app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        // no grab: 1 is the camera's view from the top
        let yaw = studio.app.camera.yaw;
        studio.app.camera.pitch = 0.3;
        press(&mut studio, "1");
        assert!(studio.app.typed_distance().is_none());
        assert!(studio.app.anim.is_some() || studio.app.camera.pitch != 0.3 || studio.app.camera.yaw != yaw, "the view turns");
        // a point grabbed in edit mode: digits type its distance
        studio.app.select_modelled(wall);
        studio.app.open_edit_mode(wall);
        let _ = studio.update(Msg::App(crate::app::Message::Edit(suite_modeller::edit::EditEvent::Press { index: 1, add: false })));
        let _ = studio.update(Msg::App(crate::app::Message::Edit(suite_modeller::edit::EditEvent::Release)));
        press(&mut studio, "g");
        press(&mut studio, "x");
        press(&mut studio, "1");
        press(&mut studio, ",");
        press(&mut studio, "5");
        assert_eq!(studio.app.typed_distance(), Some("1,5"));
    }

    #[test]
    fn esc_drops_a_pending_letter_only() {
        let mut studio = modelling_studio();
        press(&mut studio, "w");
        press(&mut studio, "m");
        assert_eq!(studio.keys.pending(), Some('m'));
        escape(&mut studio);
        assert_eq!(studio.keys.pending(), None);
        assert!(studio.app.modeller.tool.is_some(), "the Wall tool stays on");
    }

}

pub mod levels {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::levels::*;
    use crate::app::{App, Message};
    use crate::document::{LevelError};
    use bim_core::element::PlanarForm;
    use bim_core::{Shape};
    use openaec_ui::Language;
    use std::sync::Arc;

    use super::modeller_lib::modelling;


    use bim_core::PlanarDef;

    use glam::DVec2;

    pub fn wall(app: &mut App, level: Option<String>, base: f64) -> bim_core::ElementId {
        let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(4.0, 0.0), base, height: 3.0 };
        app.add_element("Wall", level, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap()
    }

    pub fn base_of(app: &App, id: bim_core::ElementId) -> f64 {
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        base
    }

    #[test]
    fn a_level_is_renamed_and_moved_and_its_elements_follow() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let ground = app.document.levels()[0].path.clone();
        let _ = app.document.add_level("Level 1", 3.0);
        let first = app.document.levels()[1].path.clone();
        let (low, high, loose) = (wall(&mut app, Some(ground.clone()), 0.0), wall(&mut app, Some(first.clone()), 3.0), wall(&mut app, None, 6.0));
        // the form of the first floor: another name, 3.4 m up
        let send = |app: &mut App, m: LevelEditMessage| {
            let _ = app.update(Message::LevelEdit(m));
        };
        send(&mut app, LevelEditMessage::Open(Arc::from(first.as_str())));
        assert_eq!(app.modeller.level_edit.as_ref().map(|f| (f.name.as_str(), f.elevation.as_str())), Some(("Level 1", "3.000")));
        send(&mut app, LevelEditMessage::Name("Verdieping".into()));
        send(&mut app, LevelEditMessage::Elevation("3,4".into()));
        send(&mut app, LevelEditMessage::Apply);
        assert!(app.modeller.level_edit.is_none());
        let level = app.document.level(&first).unwrap();
        assert_eq!((level.name.as_str(), level.elevation), ("Verdieping", 3.4));
        assert!((base_of(&app, high) - 3.4).abs() < 1e-9, "its wall went up with it");
        assert_eq!((base_of(&app, low), base_of(&app, loose)), (0.0, 6.0), "the others stay");
        // what the viewport shows follows
        let top = app.world_bounds().unwrap().max[2];
        assert!((top - 9.0).abs() < 1e-3, "{top}");
        // a name another level has, and an elevation that is no number, stay in the form
        send(&mut app, LevelEditMessage::Open(Arc::from(first.as_str())));
        send(&mut app, LevelEditMessage::Name("level 0".into()));
        send(&mut app, LevelEditMessage::Apply);
        assert_eq!(app.modeller.level_edit.as_ref().and_then(|f| f.error), Some(LevelEditError::Level(LevelError::DuplicateName)));
        send(&mut app, LevelEditMessage::Name("Verdieping".into()));
        send(&mut app, LevelEditMessage::Elevation("hoog".into()));
        send(&mut app, LevelEditMessage::Apply);
        assert_eq!(app.modeller.level_edit.as_ref().and_then(|f| f.error), Some(LevelEditError::Level(LevelError::BadElevation)));
        assert!((base_of(&app, high) - 3.4).abs() < 1e-9, "nothing moved");
        send(&mut app, LevelEditMessage::Cancel);
        assert!(app.modeller.level_edit.is_none());
    }

    #[test]
    fn a_new_level_of_the_modeller_gets_a_floor_plan() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let _ = app.update(Message::NewLevel("Level"));
        let _ = app.update(Message::AddLevel);
        let added = app.document.levels().last().unwrap().path.clone();
        assert!(app.document.plans().iter().any(|p| p.level == added));
        // outside the Modeller a level is a level only
        app.modeller.in_modeller = false;
        let _ = app.update(Message::NewLevel("Level"));
        let _ = app.update(Message::AddLevel);
        assert_eq!(app.document.plans().len(), 1);
        assert!(app.level_edit_button(&added, "Level", crate::theme::ThemeKind::Light.palette(), Language::English).is_none());
    }
}

pub mod openings {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::openings::*;
    use suite_modeller::element_props::{DOOR, WINDOW};
    use suite_modeller::ModelTool;
    use crate::app::App;
    use bim_core::element::{Opening};
    use bim_core::{Shape};
    use bim_core::ElementId;
    use glam::{DVec3, Vec3};
    use glam::DVec2;


    use crate::app::Message;

    use crate::viewport::Navigate;

    /// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800,
    /// with a wall from (0, 0) to (6, 0).
    pub fn a_wall() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        for x in [0.0, 6.0] {
            click(&mut app, x, 0.0);
        }
        app.set_model_tool(None);
        app
    }

    pub fn at(app: &App, x: f64, y: f64) -> (f32, f32) {
        app.on_screen(DVec3::new(x, y, 3.0), 1000.0, 800.0).unwrap()
    }

    pub fn click(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = at(app, x, y);
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    /// The openings of the wall: those the doors and windows standing in it cut.
    pub fn openings(app: &App) -> Vec<Opening> {
        app.modeller.model.openings_of(ElementId(1))
    }

    #[test]
    fn a_door_is_an_element_of_its_own_moved_from_wall_to_wall_and_left_when_its_wall_goes() {
        let mut app = a_wall();
        // a second wall, 4 m north of the first
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 4.0);
        click(&mut app, 6.0, 4.0);
        app.set_model_tool(Some((ModelTool::Door, "Door")));
        click(&mut app, 2.0, 0.0);
        let door = app.modeller.model.iter().find(|e| e.class() == "IfcDoor").map(|e| e.id).expect("a door of its own");
        assert_eq!(app.modeller.model.get(door).unwrap().name, "Door 1");
        let cut = |app: &App, wall: u64| app.modeller.model.openings_of(ElementId(wall)).len();
        assert_eq!((cut(&app, 1), cut(&app, 2)), (1, 0));
        // a click away from any wall: a door that stands free
        click(&mut app, 2.0, 2.0);
        assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcDoor").count(), 2);
        assert_eq!((cut(&app, 1), cut(&app, 2)), (1, 0));
        // the first door moved 4 m north, into the second wall: the first closes, the second opens
        app.set_model_tool(None);
        app.select_modelled(door);
        app.begin_transform(suite_modeller::transform::TransformKind::Move);
        click(&mut app, 8.0, 1.0);
        click(&mut app, 8.0, 5.0);
        assert_eq!((cut(&app, 1), cut(&app, 2)), (0, 1));
        let whole = 6.0 * 3.0;
        let face = |app: &App, wall: u64| app.modeller.model.evaluate(ElementId(wall)).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>() / app.modeller.model.get(ElementId(wall)).map(|e| match &e.shape { Shape::Planar(p) => p.total_thickness(), _ => 1.0 }).unwrap();
        assert!((face(&app, 1) - whole).abs() < 1e-6 && face(&app, 2) < whole - 1.0, "{} {}", face(&app, 1), face(&app, 2));
        // the wall put on another level takes its door along
        let height = |app: &App| match app.modeller.model.get(door).unwrap().shape_in_project(&app.modeller.model.grid) { Shape::Point(p) => p.at.z, _ => panic!() };
        let (below, _) = (height(&app), app.document.add_level("Level 1", 3.0).unwrap());
        let first = app.document.levels().iter().find(|l| l.name == "Level 1").unwrap().path.clone();
        app.select_modelled(ElementId(2));
        let _ = app.update(Message::Top(suite_modeller::tops::TopMessage::Base(first.clone())));
        assert_eq!((app.modeller.refusal, cut(&app, 2)), (None, 1));
        assert!((height(&app) - below - 3.0).abs() < 1e-9);
        assert_eq!(app.modeller.model.get(door).unwrap().level, Some(first));
        // the wall deleted, its door still stands
        app.select_modelled(ElementId(2));
        let _ = app.update(Message::DeletePicked);
        assert!(app.modeller.model.get(ElementId(2)).is_none() && app.modeller.model.get(door).is_some());
    }

    #[test]
    fn a_roof_falls_to_the_drains_clicked_and_keeps_them_when_its_outline_changes() {
        use suite_app::app::kinds::modeller::falls::FallMessage;
        use bim_core::{PlanarDef, PlanarForm};
        let mut app = a_wall();
        app.modeller.in_modeller = true;
        let form = |x: f64| PlanarForm::Slab { outline: vec![DVec2::new(x, 2.0), DVec2::new(9.0, 2.0), DVec2::new(9.0, 8.0), DVec2::new(x, 8.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: bim_core::SlabRole::Roof, slope: None };
        let roof = app.add_element("Roof", None, Shape::Planar(PlanarDef { form: form(1.0), thickness: 0.3, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        app.select_modelled(roof);
        let volume = |app: &App| app.modeller.model.evaluate(roof).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let level = volume(&app);
        let _ = app.update(crate::app::Message::Falls(FallMessage::Place));
        click(&mut app, 3.0, 5.0);
        app.keep_model_history();
        click(&mut app, 7.0, 5.0);
        app.keep_model_history();
        let drains = |app: &App| {
            let e = app.modeller.model.get(roof).unwrap();
            let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
            e.surface.as_ref().and_then(|s| s.falls.as_ref()).map_or(Vec::new(), |f| f.drains.iter().map(|d| (outline[0] + *d).round()).collect())
        };
        assert_eq!(drains(&app), [DVec2::new(3.0, 5.0), DVec2::new(7.0, 5.0)]);
        assert!(volume(&app) < level - 0.1, "thinner at the drains");
        assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Void), "the next click places the next");
        app.set_model_tool(None);
        // the underside falls along: as thick everywhere
        let _ = app.update(crate::app::Message::Falls(FallMessage::Even(true)));
        assert!((volume(&app) - level).abs() < 1e-3);
        let _ = app.update(crate::app::Message::Falls(FallMessage::Typed("2,5".into())));
        let _ = app.update(crate::app::Message::Falls(FallMessage::Apply));
        assert_eq!(app.modeller.model.get(roof).unwrap().surface.as_ref().unwrap().falls.as_ref().unwrap().fall, 0.025);
        // its first corner moves: the drains stay where they are
        let was = app.modeller.model.get(roof).unwrap().clone();
        let wider = was.reshaped(&app.modeller.model.grid, Shape::Planar(PlanarDef { form: form(0.0), thickness: 0.3, openings: Vec::new(), build_up: None }));
        app.modeller.model.replace(wider).unwrap();
        app.show_modelled();
        assert_eq!(drains(&app), [DVec2::new(3.0, 5.0), DVec2::new(7.0, 5.0)]);
        app.keep_model_history();
        for left in [2, 2, 2, 1, 0] {
            let _ = app.update(crate::app::Message::Undo);
            assert_eq!(drains(&app).len(), left);
        }
    }

    #[test]
    fn a_window_goes_to_another_wall_with_its_size_and_its_sill() {
        let mut app = a_wall();
        app.modeller.in_modeller = true;
        let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::new(8.0, 0.0), end: glam::DVec2::new(8.0, 6.0), base: 0.0, height: 3.0 };
        let other = app.add_element("Wall", None, Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.set_model_tool(Some((ModelTool::Window, "Window")));
        click(&mut app, 4.0, 0.0);
        app.set_model_tool(None);
        let window = app.modeller.model.iter().find(|e| e.class() == "IfcWindow").unwrap().id;
        let first = app.modeller.model.hosted_openings(app.modeller.model.get(ElementId(1)).unwrap());
        assert_eq!(first.len(), 1);
        app.keep_model_history();
        app.select_modelled(window);
        let _ = app.update(crate::app::Message::PickWall);
        // beside the walls: it waits
        click(&mut app, 3.0, 2.0);
        assert_eq!(app.modeller.rehosting, Some(window));
        click(&mut app, 8.0, 3.0);
        assert_eq!((app.modeller.rehosting, app.modeller.tool), (None, None));
        app.keep_model_history();
        let model = &app.modeller.model;
        assert!(model.hosted_openings(model.get(ElementId(1)).unwrap()).is_empty());
        let now = model.hosted_openings(model.get(other).unwrap());
        assert_eq!((now.len(), now[0].0), (1, window), "the same window");
        let (was, now) = (first[0].1, now[0].1);
        assert!((now.width - was.width).abs() < 1e-9 && (now.height - was.height).abs() < 1e-9 && (now.sill - was.sill).abs() < 1e-9, "{now:?}");
        let _ = app.update(crate::app::Message::Undo);
        assert_eq!(app.modeller.model.hosted_openings(app.modeller.model.get(ElementId(1)).unwrap()).len(), 1, "one step");
    }

    #[test]
    fn a_click_on_a_wall_puts_a_door_there_and_a_window_on_its_sill() {
        let mut app = a_wall();
        app.set_model_tool(Some((ModelTool::Door, "Door")));
        click(&mut app, 2.0, 0.05);
        app.set_model_tool(Some((ModelTool::Window, "Window")));
        click(&mut app, 4.5, -0.05);
        let placed = openings(&app);
        let expected = [Opening { along: 1.55, sill: DOOR.2, width: DOOR.0, height: DOOR.1, framing: None }, Opening { along: 3.9, sill: WINDOW.2, width: WINDOW.0, height: WINDOW.1, framing: None }];
        assert_eq!(placed.len(), 2);
        for (o, e) in placed.iter().zip(&expected) {
            assert!((o.along - e.along).abs() < 1e-9 && (o.sill, o.width, o.height) == (e.sill, e.width, e.height), "{o:?}");
        }
        assert!(app.modeller.tool.is_some(), "the tool stays on for the next");
        // beside the wall: nothing
        click(&mut app, 3.0, 2.0);
        assert_eq!(openings(&app).len(), 2);
    }

    #[test]
    fn a_click_on_a_timber_frame_wall_frames_a_door_and_a_window_and_a_curtain_wall_takes_none() {
        use bim_core::SystemDef;
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
        let framed = |app: &App| app.modeller.model.openings_of(id);
        // a curtain wall is no wall to put a door in: the door placed there stands free
        app.set_model_tool(Some((ModelTool::Door, "Door")));
        click(&mut app, 2.0, 0.0);
        assert!(framed(&app).is_empty());
        let free = app.modeller.model.iter().find(|e| e.class() == "IfcDoor").map(|e| e.id).expect("a door of its own");
        app.modeller.model.remove(free);
        // as a timber frame it takes the door and the window where they are clicked
        app.select_modelled(id);
        assert_eq!(app.assign_system_type("system.timber-frame-140"), 1);
        // the Door tool is still on
        click(&mut app, 2.0, 0.0);
        assert_eq!((app.modeller.refusal.clone(), framed(&app).len()), (None, 1), "the door is framed");
        app.set_model_tool(Some((ModelTool::Window, "Window")));
        click(&mut app, 4.5, 0.0);
        let placed = framed(&app);
        let expected = [Opening { along: 1.55, sill: DOOR.2, width: DOOR.0, height: DOOR.1, framing: None }, Opening { along: 3.9, sill: WINDOW.2, width: WINDOW.0, height: WINDOW.1, framing: None }];
        assert_eq!(placed.len(), 2, "{placed:?}");
        for (o, e) in placed.iter().zip(&expected) {
            assert!((o.along - e.along).abs() < 1e-9 && (o.sill, o.width, o.height) == (e.sill, e.width, e.height), "{o:?}");
        }
        // and one step back takes the window out again
        let _ = app.update(Message::Undo);
        assert_eq!(framed(&app).len(), 1);
    }

    #[test]
    fn a_metal_stud_partition_is_built_and_takes_a_door() {
        use bim_core::SystemDef;
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
        app.select_modelled(id);
        for (kind, boards) in [("system.metal-stud-75-1", 2), ("system.metal-stud-100-2", 4)] {
            app.select_modelled(id);
            assert_eq!(app.assign_system_type(kind), 1, "{kind}");
            let parts = app.modeller.model.evaluate(id).unwrap();
            // studs at 600 over 6 m, between a bottom and a top track
            assert!(parts.len() > 12, "{kind}: {} parts", parts.len());
            let Shape::System(typed) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
            let t = typed.system_type.as_ref().unwrap();
            assert_eq!((t.member_material.as_str(), t.layers.len()), ("steel", boards), "{kind}");
        }
        app.set_model_tool(Some((ModelTool::Door, "Door")));
        click(&mut app, 3.0, 0.0);
        assert_eq!((app.modeller.refusal.clone(), app.modeller.model.openings_of(id).len()), (None, 1));
    }

    #[test]
    fn near_the_end_the_opening_stays_inside_the_wall_and_shows_before_the_click() {
        let mut app = a_wall();
        app.set_model_tool(Some((ModelTool::Window, "Window")));
        let (sx, sy) = at(&app, 5.9, 0.0);
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let aim = app.modeller.aim.clone().expect("over the wall");
        assert!((aim.opening.along - (6.0 - WINDOW.0 - JAMB)).abs() < 1e-9, "{}", aim.opening.along);
        let preview = app.placing_overlay(iced::Color::BLACK).unwrap();
        assert_eq!(preview.faces.len(), 6, "the opening's box");
        let z: Vec<f32> = preview.faces.iter().flatten().flatten().map(|p| p.z).collect();
        assert!((z.iter().cloned().fold(f32::INFINITY, f32::min) - WINDOW.2 as f32).abs() < 1e-5);
        click(&mut app, 5.9, 0.0);
        assert_eq!(openings(&app).len(), 1);
    }
}

pub mod placement {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::placement::*;
    use suite_modeller::ModelTool;
    use crate::app::{App, Message};
    use bim_core::element::PlanarForm;
    use bim_core::{PlanarDef, Shape};
    use bim_core::ElementId;
    use glam::{DVec2, DVec3};
    use openaec_ui::Language;


    use crate::viewport::Navigate;

    use glam::Vec3;

    /// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
    pub fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app
    }

    pub fn click(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    pub fn place(app: &mut App, message: PlaceMessage) {
        let _ = app.update(Message::Place(message));
    }

    pub fn wall(app: &App, id: u64) -> PlanarDef {
        let Shape::Planar(p) = app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        p
    }

    pub fn ends(p: &PlanarDef) -> (DVec2, DVec2, f64, f64) {
        let PlanarForm::Wall { start, end, base, height } = p.form else { panic!() };
        (start, end, base, height)
    }

    pub fn system(app: &App, id: u64) -> bim_core::SystemDef {
        let Shape::System(s) = app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        s
    }

    pub fn beam(app: &App) -> bim_core::LinearDef {
        let beam = app.modeller.model.iter().last().unwrap();
        let Shape::Linear(l) = beam.shape_in_project(&app.modeller.model.grid) else { panic!() };
        l
    }

    #[test]
    fn a_wall_takes_the_thickness_height_and_base_typed_in_the_strip() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "0,3".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Height, "2.6".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Offset, "0.5".into()));
        // a value it cannot take is kept in the field and not used
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "-1".into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        let w = wall(&app, 1);
        assert_eq!((w.thickness, ends(&w).2, ends(&w).3), (0.3, 0.5, 2.6));
        // an empty height runs up to the next level again
        place(&mut app, PlaceMessage::Field(PlaceField::Height, "".into()));
        assert_eq!(app.modeller.placement.of(ModelTool::Wall).height, None);
    }

    #[test]
    fn a_wall_type_from_the_library_gives_its_layers_and_the_preview_shows_them() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        let kinds = app.kinds(ModelTool::Wall, Language::Dutch).unwrap();
        assert!(kinds.len() > 1 && kinds[0].id.is_none(), "generic, then the library's wall types");
        let id = kinds[1].id.clone().unwrap();
        place(&mut app, PlaceMessage::Kind(Some(id.clone())));
        click(&mut app, 0.0, 0.0);
        let (sx, sy) = app.on_screen(DVec3::new(4.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let Some(Shape::Planar(preview)) = app.placing() else { panic!() };
        assert_eq!(preview.build_up.as_ref().map(|b| b.id.as_str()), Some(id.as_str()));
        click(&mut app, 4.0, 0.0);
        let w = wall(&app, 1);
        assert_eq!(w.build_up.map(|b| b.id), Some(id));
    }

    #[test]
    fn a_material_and_a_thickness_typed_make_a_wall_of_that_material_hatched_as_it() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        // the strip lists the library's materials; one picked is the type of that material alone
        let lists = app.tool_options(Language::Dutch);
        let (_, materials, picked) = lists.iter().find(|(name, ..)| *name == "material").expect("the material list");
        assert!(picked == "-" && materials.iter().any(|(en, _)| en == "sand-lime brick"), "{materials:?}");
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.3".into()));
        assert!(app.pick_tool_option("material", "sand-lime brick", Language::English));
        let before = app.library.buildups.len();
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let w = wall(&app, 1);
        let b = w.build_up.clone().expect("a build-up");
        assert!((w.total_thickness() - 0.3).abs() < 1e-12 && b.layers.len() == 1 && b.layers[0].material == "sand-lime", "{b:?}");
        assert_eq!(app.library.name(&b.id, bim_library::Lang::Nl).as_deref(), Some("Kalkzandsteen 300"), "a type of the library, named as its others");
        let props = app.model.as_ref().unwrap().element_props(1);
        assert!(props.iter().any(|(k, v)| k == "Material" && v == "sand-lime brick"), "its cut takes the hatch of its material: {props:?}");
        // another thickness typed over it: the type of that thickness, the library's own where it has it
        let _ = app.update(Message::ModelTool(None));
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.214".into()));
        click(&mut app, 0.0, 5.0);
        click(&mut app, 4.0, 5.0);
        let second = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Planar(p) => Some(p.clone()), _ => None }).last().unwrap();
        assert_eq!(second.build_up.as_ref().map(|b| b.id.as_str()), Some("wall.sand-lime-214"));
        assert_eq!(app.library.buildups.len(), before, "no type more than the one of 300 made before");
        // a type of several layers keeps its thickness, and '-' is a wall of no material again
        assert!(app.pick_tool_option("material", "-", Language::English));
        assert_eq!(app.tool_settings().unwrap().1.kind, None);
    }

    #[test]
    fn a_wall_and_a_column_of_an_inb_type_are_placed_and_say_what_they_are_made_of() {
        let mut app = modelling();
        let _ = app.update(Message::Library(crate::app::library::explorer_tab::LibraryMessage::AddInb));
        // the wall tool lists the catalogue's types under the names the template gives them
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        let kinds = app.kinds(ModelTool::Wall, Language::Dutch).unwrap();
        let kzst = kinds.iter().find(|k| k.id.as_deref() == Some("inb.wall.kzst_100")).expect("the INB sand-lime wall");
        assert_eq!(kzst.name, "kzst_100");
        place(&mut app, PlaceMessage::Kind(kzst.id.clone()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let w = wall(&app, 1);
        assert!((w.total_thickness() - 0.1).abs() < 1e-12);
        let props = app.model.as_ref().unwrap().element_props(1);
        let said = |key: &str| props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        assert_eq!((said("Type"), said("Layers")), (Some("kzst_100"), Some("sand-lime brick 100")));
        // and a concrete column of the catalogue
        app.set_model_tool(None);
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        let kinds = app.kinds(ModelTool::Linear(bim_core::LinearKind::Column), Language::Dutch).unwrap();
        let bk = kinds.iter().find(|k| k.id.as_deref() == Some("inb.column.bk-300x300")).expect("the INB concrete column");
        assert_eq!(bk.name, "BK 300x300");
        place(&mut app, PlaceMessage::Kind(bk.id.clone()));
        click(&mut app, 8.0, 3.0);
        let column = app.modeller.model.iter().find(|e| e.class() == "IfcColumn").expect("a column");
        let Shape::Linear(c) = &column.shape else { panic!() };
        assert_eq!(c.profile.name(), "BK 300x300");
        let outline = c.profile.profile().unwrap();
        assert!((outline.area() - 0.09).abs() < 1e-9, "300 × 300");
    }

    #[test]
    fn the_slab_tool_makes_a_roof_or_a_ceiling_classed_and_typed_as_such() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Slab, "Slab")));
        // a roof: the types offered are the library's roof types
        place(&mut app, PlaceMessage::Role(bim_core::SlabRole::Roof));
        let kinds = app.kinds(ModelTool::Slab, Language::English).unwrap();
        let mut roofs: Vec<String> = app.library.names(bim_library::Role::Roof, bim_library::Lang::En).into_iter().map(|(_, n)| n).collect();
        // and the building systems of a roof after them
        roofs.extend(app.library.system_types_of(bim_library::SystemGroup::Roof).map(|t| app.library.system_name(&t.id, bim_library::Lang::En).unwrap()));
        assert_eq!(kinds.iter().skip(1).map(|k| k.name.clone()).collect::<Vec<_>>(), roofs);
        place(&mut app, PlaceMessage::Field(PlaceField::Offset, "3".into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 4.0);
        place(&mut app, PlaceMessage::Role(bim_core::SlabRole::Ceiling));
        place(&mut app, PlaceMessage::Field(PlaceField::Offset, "2.6".into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 4.0);
        let classes: Vec<&str> = app.modeller.model.iter().map(|e| e.class()).collect();
        assert_eq!(classes, ["IfcRoof", "IfcCovering"]);
        // each on a layer of its own, and a roof in IFC 4 is a slab of the roof
        let scene = app.model.clone().unwrap();
        let layers: Vec<&str> = scene.layers.iter().map(|l| l.name.as_str()).collect();
        assert!(layers.contains(&"IfcRoof") && layers.contains(&"IfcCovering"), "{layers:?}");
        let text = String::from_utf8(crate::export::to_bytes(&scene, &app.document_now(), "roof.ifc").unwrap()).unwrap();
        assert!(text.contains("=IFCSLAB(") && text.contains(".ROOF.)") && text.contains("=IFCCOVERING(") && text.contains(".CEILING.)"), "{}", text.lines().filter(|l| l.contains("IFCSLAB(") || l.contains("IFCCOVERING(")).collect::<Vec<_>>().join("\n"));
        // the definition keeps the role, and a floor writes none
        let json = serde_json::to_string(&app.modeller.model.iter().next().unwrap().shape).unwrap();
        assert!(json.contains("\"role\":\"roof\""), "{json}");
        // a roof is shaped as a floor is: Tab opens the sketch of its outline
        app.set_model_tool(None);
        app.select_modelled(ElementId(1));
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_some());
    }

    #[test]
    fn the_wall_tool_draws_a_rectangle_of_four_walls_with_two_clicks() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        place(&mut app, PlaceMessage::Rectangle(true));
        click(&mut app, 0.0, 0.0);
        assert_eq!(app.modeller.model.len(), 0);
        click(&mut app, 6.0, 4.0);
        let walls: Vec<(DVec2, DVec2)> = (1..=4).map(|id| {
            let w = wall(&app, id);
            let bim_core::element::PlanarForm::Wall { start, end, .. } = w.form else { panic!() };
            (start, end)
        }).collect();
        let c = |x: f64, y: f64| DVec2::new(x, y);
        assert_eq!(walls, vec![(c(0.0, 0.0), c(6.0, 0.0)), (c(6.0, 0.0), c(6.0, 4.0)), (c(6.0, 4.0), c(0.0, 4.0)), (c(0.0, 4.0), c(0.0, 0.0))]);
        assert!(app.modeller.points.is_empty(), "the next click starts a new rectangle");
        // the corners are cut: each wall's solid is shorter than its axis by what the others take
        let volume: f64 = (1..=4).map(|id| app.modeller.model.evaluate(ElementId(id)).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>()).sum();
        assert!((volume - (2.0 * (6.0 + 4.0)) * 0.2 * 3.0).abs() < 0.2 * 0.2 * 3.0 * 4.0 + 1e-9, "{volume}");
        // two clicks on one line make nothing
        click(&mut app, 10.0, 0.0);
        click(&mut app, 12.0, 0.0);
        assert_eq!(app.modeller.model.len(), 4);
    }

    #[test]
    fn walls_drawn_on_their_exterior_face_meet_at_their_corners() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        place(&mut app, PlaceMessage::Location(LocationLine::Exterior));
        // anticlockwise round a 6 × 4 rectangle seen from above: the exterior (right) is outside
        for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0)] {
            click(&mut app, x, y);
        }
        let (a, b) = (ends(&wall(&app, 1)), ends(&wall(&app, 2)));
        // the axes lie 0.1 inside the lines drawn, and the first's end is the second's start
        assert!((a.0 - DVec2::new(0.0, 0.1)).length() < 1e-9, "{:?}", a.0);
        assert!((a.1 - DVec2::new(5.9, 0.1)).length() < 1e-9 && (b.0 - a.1).length() < 1e-9, "{:?} {:?}", a.1, b.0);
        assert!((b.1 - DVec2::new(5.9, 4.0)).length() < 1e-9, "{:?}", b.1);
        // so they get a corner: the first wall's volume is less than a box to the line's end
        let volume: f64 = app.modeller.model.evaluate(ElementId(1)).unwrap().iter().map(|p| p.solid.volume()).sum();
        assert!(volume > 0.0);
    }

    #[test]
    fn a_wall_on_its_face_lies_half_its_own_thickness_in_whatever_the_type_of_the_list() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        // a concrete wall of the list, 200 thick, typed thinner: a wall of 100
        place(&mut app, PlaceMessage::Kind(Some("wall.concrete-200".into())));
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.1".into()));
        place(&mut app, PlaceMessage::Location(LocationLine::Exterior));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 0.0);
        let placed = wall(&app, 1);
        assert!((placed.thickness - 0.1).abs() < 1e-9, "{}", placed.thickness);
        let (start, end, ..) = ends(&placed);
        assert!((start - DVec2::new(0.0, 0.05)).length() < 1e-9 && (end.y - 0.05).abs() < 1e-9, "{start:?} {end:?}");
    }

    #[test]
    fn without_chain_the_next_wall_starts_afresh() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        assert_eq!(app.modeller.points.len(), 1, "chained: the next starts at the end");
        place(&mut app, PlaceMessage::Chain(false));
        assert!(app.modeller.points.is_empty());
        click(&mut app, 0.0, 3.0);
        click(&mut app, 4.0, 3.0);
        assert!(app.modeller.points.is_empty());
        assert_eq!(app.modeller.model.len(), 2);
    }

    #[test]
    fn a_column_takes_a_steel_profile_and_a_window_its_sill() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        place(&mut app, PlaceMessage::Kind(Some("HEA 200".into())));
        place(&mut app, PlaceMessage::Field(PlaceField::Height, "4".into()));
        click(&mut app, 2.0, 2.0);
        let Shape::Linear(c) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!(c.profile.name(), "HEA 200");
        assert!((c.end.z - c.start.z - 4.0).abs() < 1e-9);
        // a wall, and a window in it on a sill typed in
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 4.0, 0.0);
        click(&mut app, 10.0, 0.0);
        app.set_model_tool(Some((ModelTool::Window, "Window")));
        place(&mut app, PlaceMessage::Field(PlaceField::Sill, "0.6".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "1.5".into()));
        let (sx, sy) = app.on_screen(DVec3::new(7.0, 0.0, 3.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
        let o = app.modeller.model.openings_of(ElementId(2));
        assert_eq!(o.len(), 1);
        assert_eq!((o[0].sill, o[0].width), (0.6, 1.5));
    }

    #[test]
    fn a_system_type_picked_in_the_strip_is_what_the_tool_draws() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
        // generic first, then the upright types under their own names: a ceiling is not drawn as a wall
        let kinds = app.kinds(ModelTool::System, Language::English).unwrap();
        assert!(kinds[0].id.is_none());
        let timber = kinds.iter().find(|k| k.id.as_deref() == Some("system.timber-frame-140")).expect("a timber frame");
        assert!(timber.name.starts_with("Timber frame") && timber.name.ends_with("600"), "{}", timber.name);
        assert!(app.library.system_type("system.ceiling-600x600").is_some());
        assert!(kinds.iter().any(|k| k.id.as_deref() == Some("system.ceiling-600x600")), "a lying type is laid in a rectangle, so it is offered too");
        let names: std::collections::HashSet<&str> = kinds.iter().map(|k| k.name.as_str()).collect();
        assert_eq!(names.len(), kinds.len(), "each type is told from the others by its name");
        // the type picked is what the cursor shows and what the second click places
        place(&mut app, PlaceMessage::Kind(Some("system.timber-frame-140".into())));
        click(&mut app, 0.0, 0.0);
        let (sx, sy) = app.on_screen(DVec3::new(4.8, 0.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let Some(Shape::System(preview)) = app.placing() else { panic!() };
        assert_eq!(preview.system_type.as_ref().map(|t| t.id.as_str()), Some("system.timber-frame-140"));
        click(&mut app, 4.8, 0.0);
        let frame = system(&app, 1);
        assert_eq!(frame.system_type.as_ref().map(|t| t.id.as_str()), Some("system.timber-frame-140"));
        assert_eq!((frame.start, frame.end), (DVec2::ZERO, DVec2::new(4.8, 0.0)));
        // it is named after what it is, the generic one after its tool
        assert_eq!(app.modeller.model.get(ElementId(1)).unwrap().name, "Timber frame 1");
        place(&mut app, PlaceMessage::Chain(false));
        place(&mut app, PlaceMessage::Kind(None));
        click(&mut app, 0.0, 6.0);
        click(&mut app, 4.8, 6.0);
        assert!(system(&app, 2).system_type.is_none());
        assert_eq!(app.modeller.model.get(ElementId(2)).unwrap().name, "Curtain wall 1");
        // the frame's studs, plates and layers are its type's: far more than a generic grid as long
        let parts = |id| app.modeller.model.evaluate(ElementId(id)).unwrap().len();
        assert!(parts(1) > parts(2), "{} {}", parts(1), parts(2));
    }

    #[test]
    fn a_column_is_placed_turned_as_its_tool_says() {
        use bim_core::Shape;
        let mut app = modelling();
        let column = ModelTool::Linear(bim_core::LinearKind::Column);
        app.set_model_tool(Some((column, "Kolom")));
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.5".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Depth, "0.3".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Sill, "22.5".into()));
        place(&mut app, PlaceMessage::Done);
        click(&mut app, 2.0, 1.0);
        let e = app.modeller.model.iter().next().unwrap();
        let Shape::Linear(l) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.roll.to_degrees() - 22.5).abs() < 1e-9);
        // the tool goes on with it, and a beam knows no turn
        assert_eq!(app.modeller.placement.of(column).sill, 22.5);
        assert!(!suite_modeller::placement::fields(ModelTool::Linear(bim_core::LinearKind::Beam), false, openaec_ui::Language::English).iter().any(|(f, _)| *f == PlaceField::Sill));
    }

    /// The Slab tool with the hollow-core type on, and the lines drawn through `rings`, finished.
    pub(super) fn slab_floor(rings: &[&[(f64, f64)]]) -> crate::app::App {
        let mut app = modelling();
        app.start_model_tool(Some((ModelTool::Slab, "Vloer")));
        let choices = app.kinds(ModelTool::Slab, openaec_ui::Language::English).unwrap();
        assert!(choices.iter().any(|c| c.id.as_deref() == Some("system.hollow-core-320")));
        assert!(!choices.iter().any(|c| c.id.as_deref() == Some("system.ceiling-600x600")), "a ceiling is no floor");
        place(&mut app, PlaceMessage::Kind(Some("system.hollow-core-200".into())));
        for (k, ring) in rings.iter().enumerate() {
            // the Line tool is on in a new sketch, and off again once a loop is closed
            if k > 0 {
                app.sketch_key('l');
                app.sketch_key('i');
            }
            for p in ring.iter().chain(ring.first()) {
                app.sketch_place_at(DVec2::new(p.0, p.1));
            }
        }
        let _ = app.update(Message::EditMode);
        app
    }

    #[test]
    fn a_floor_of_slabs_is_sketched_and_its_slabs_bear_on_the_line_drawn_first() {
        use bim_core::Shape;
        let shape = |app: &crate::app::App| match app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::System(s) => s,
            other => panic!("{other:?}"),
        };
        // a wedge of a curved building: its back 3.6 long drawn first, along a line that turns up
        let app = slab_floor(&[&[(0.0, 0.0), (2.88, 2.16), (-0.72, 6.96), (-3.6, 4.8)]]);
        assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
        let floor = shape(&app);
        let along = (floor.end - floor.start).normalize();
        assert!((along - DVec2::new(0.8, 0.6)).length() < 1e-9, "{along:?}");
        assert!((floor.start.distance(floor.end) - 3.6).abs() < 1e-9 && (floor.height - 6.0).abs() < 1e-9);
        // its top at the level, as a slab's is
        assert_eq!(floor.base, 0.0);
        let id = app.modeller.model.iter().next().unwrap().id;
        let parts = app.modeller.model.evaluate(id).unwrap();
        assert_eq!(parts.iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).count(), 3, "three slabs 1200 wide");
        // one step back and it is gone
        let mut app = app;
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.len(), 0);
        // a shaft drawn in it is an opening along its slabs; one askew is refused
        let shaft = slab_floor(&[&[(0.0, 0.0), (6.0, 0.0), (6.0, 7.0), (0.0, 7.0)], &[(2.0, 3.0), (3.0, 3.0), (3.0, 4.5), (2.0, 4.5)]]);
        assert_eq!(shape(&shaft).openings.len(), 1, "{:?}", shaft.modeller.refusal);
        let askew = slab_floor(&[&[(0.0, 0.0), (6.0, 0.0), (6.0, 7.0), (0.0, 7.0)], &[(2.0, 3.0), (3.0, 3.5), (2.5, 4.5), (1.5, 4.0)]]);
        assert!(askew.modeller.sketch.as_ref().is_some_and(|s| s.error.is_some()) && askew.modeller.model.len() == 0);
    }

    #[test]
    fn the_slabs_of_a_floor_are_turned_by_typing_their_direction() {
        use bim_core::Shape;
        use suite_modeller::element_props::ElementField as F;
        let mut app = slab_floor(&[&[(0.0, 0.0), (6.0, 0.0), (6.0, 4.8), (0.0, 4.8)]]);
        let slabs = |app: &crate::app::App| {
            let e = app.modeller.model.iter().next().unwrap();
            let Shape::System(s) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
            let count = app.modeller.model.evaluate(e.id).unwrap().iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).count();
            (app.element_field_text(e, F::Turn), s.start.distance(s.end), s.height, count)
        };
        let (_, length, height, count) = slabs(&app);
        assert_eq!((length.round(), (height * 10.0).round(), count), (6.0, 48.0, 5));
        let _ = app.update(Message::ElementField(F::Turn, "0".into()));
        let _ = app.update(Message::ElementFieldDone);
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let (_, length, height, count) = slabs(&app);
        assert_eq!(((length * 10.0).round(), height.round(), count), (48.0, 6.0, 4), "the slabs run the other way over the same floor");
        let _ = app.update(Message::Undo);
        assert_eq!(slabs(&app).3, 5);
    }

    #[test]
    fn a_lying_type_is_laid_in_the_rectangle_between_two_clicks() {
        use bim_core::Shape;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::System, "Systeem")));
        // the floors and ceilings are among the types to choose
        let choices = app.kinds(ModelTool::System, openaec_ui::Language::English).unwrap();
        assert!(choices.iter().any(|c| c.id.as_deref() == Some("system.hollow-core-200")) && choices.iter().any(|c| c.id.as_deref() == Some("system.ceiling-600x600")));
        place(&mut app, PlaceMessage::Kind(Some("system.hollow-core-200".into())));
        place(&mut app, PlaceMessage::Chain(false));
        click(&mut app, 3.6, 6.0);
        click(&mut app, 0.0, 0.0);
        let model = &app.modeller.model;
        assert_eq!(model.len(), 1);
        let Shape::System(floor) = model.get(ElementId(1)).unwrap().shape_in_project(&model.grid) else { panic!() };
        // whichever corner is clicked first: its line along the near side, 6 m wide, its top 3 m up
        assert!(floor.lies());
        assert_eq!((floor.start, floor.end, floor.height, floor.base), (DVec2::ZERO, DVec2::new(3.6, 0.0), 6.0, 3.0));
        let parts = model.evaluate(ElementId(1)).unwrap();
        assert_eq!(parts.iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).count(), 3, "three slabs 1200 wide");
        // another lying type fits it, an upright one does not
        app.select_modelled(ElementId(1));
        assert_eq!(app.assignable_systems("system.hollow-core-260"), [ElementId(1)]);
        assert!(app.assignable_systems("system.timber-frame-140").is_empty());
        assert_eq!(app.assign_system_type("system.hollow-core-260"), 1);
    }

    #[test]
    fn every_building_system_has_a_button_that_draws_its_types() {
        use crate::app::modeller::SystemPreset;
        use bim_library::SystemGroup;
        // each group has a button: its own, or the curtain wall's
        for group in SystemGroup::ALL {
            assert_eq!(SystemPreset::ALL.iter().filter(|p| p.group == group).count(), usize::from(group != SystemGroup::CurtainWall), "{group:?}");
        }
        let name = ModelTool::System.label(Language::Dutch);
        // (a roof is sketched, and the slabs of a floor are laid in an outline: tests of their own)
        for preset in SystemPreset::ALL.into_iter().filter(|p| !matches!(p.group, SystemGroup::Floor | SystemGroup::Roof)) {
            let mut app = modelling();
            let _ = app.update(Message::SystemTool(preset.group, name));
            assert_eq!((app.modeller.tool.map(|t| t.0), app.system_group()), (Some(ModelTool::System), preset.group));
            // its types go first in the list, after the generic one
            let kinds = app.kinds(ModelTool::System, Language::Dutch).unwrap();
            let own = app.library.system_types_of(preset.group).count();
            assert!(own > 0 && kinds[1..=own].iter().all(|c| app.library.system_type(c.id.as_deref().unwrap()).unwrap().group == preset.group), "{}", preset.id);
            // two clicks place it, and undo takes it back in one step
            click(&mut app, 0.0, 0.0);
            click(&mut app, 4.8, if preset.group.lies() { 3.6 } else { 0.0 });
            assert_eq!(app.modeller.model.len(), 1, "{}", preset.id);
            let made = system(&app, 1).system_type.expect("a type");
            assert_eq!(app.library.system_type(&made.id).unwrap().group, preset.group);
            assert!(app.modeller.model.evaluate(ElementId(1)).unwrap().len() > 1, "{}", preset.id);
            let _ = app.update(Message::Undo);
            assert_eq!(app.modeller.model.len(), 0, "{}", preset.id);
        }
    }

    /// The planes of the roofs made as systems: the area in plan, the pitch in degrees, the type.
    fn system_roofs(app: &App) -> Vec<(f64, f64, String)> {
        let grid = app.modeller.model.grid;
        app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) {
            Shape::System(s) if s.lies() => {
                let o = &s.outline;
                let area = (0..o.len()).map(|i| o[i].perp_dot(o[(i + 1) % o.len()])).sum::<f64>().abs() / 2.0;
                // (the clicks fall within a pixel of 8 by 6)
                Some((area.round(), (s.pitch.to_degrees() * 1e6).round() / 1e6, s.system_type?.id))
            }
            _ => None,
        }).collect()
    }

    /// The roof systems' button, then a rectangle of 8 by 6 drawn and finished.
    fn system_roof(app: &mut App, kind: &str) {
        let _ = app.update(Message::SystemTool(bim_library::SystemGroup::Roof, ModelTool::System.label(Language::Dutch)));
        assert!(app.roof_system_on() && app.sketching_roof(), "the button opens the sketch of a roof");
        app.place_message(PlaceMessage::Kind(Some(kind.into())));
        crate::app::product_tests::modeller::sketch::type_keys(app, "rc");
        click(app, 0.0, 0.0);
        click(app, 8.0, 6.0);
        let _ = app.update(Message::EditMode);
        assert_eq!(app.modeller.refusal, None, "{kind}");
    }

    #[test]
    fn the_roof_systems_button_makes_a_hip_roof_of_every_pitched_type_and_one_plane_of_a_flat_one() {
        for t in bim_library::Library::starter().system_types_of(bim_library::SystemGroup::Roof) {
            let mut app = modelling();
            system_roof(&mut app, &t.id);
            let mut made = system_roofs(&app);
            made.sort_by(|a, b| a.0.total_cmp(&b.0));
            match t.pitch {
                Some(pitch) => assert_eq!(made, [9.0, 9.0, 15.0, 15.0].map(|area| (area, pitch, t.id.clone()))),
                None => assert_eq!(made, [(48.0, 0.0, t.id.clone())]),
            }
            let ids: Vec<ElementId> = app.modeller.model.iter().map(|e| e.id).collect();
            for id in ids {
                let parts = app.modeller.model.evaluate(id).unwrap_or_else(|e| panic!("{}: {e}", t.id));
                assert!(parts.iter().all(|p| bim_core::Mesh::of(&p.solid).is_ok()), "{}", t.id);
            }
            assert!(app.modeller.model.iter().next().unwrap().name.starts_with("Dak"));
            let _ = app.update(Message::Undo);
            assert_eq!(app.modeller.model.len(), 0, "{}: one step", t.id);
        }
    }

    #[test]
    fn the_plain_roof_button_and_the_roof_systems_button_keep_apart() {
        let mut app = modelling();
        let press = |app: &mut App| { let _ = app.update(Message::SystemTool(bim_library::SystemGroup::Roof, "Curtain wall")); };
        press(&mut app);
        assert_eq!(app.modeller.placement.of(ModelTool::Slab).sill, 40.0, "the pitch of clay tiles");
        press(&mut app);
        assert!(app.modeller.tool.is_none() && app.modeller.sketch.is_none(), "pressed again: off");
        let _ = app.update(Message::RoofTool("Roof"));
        assert!(!app.roof_system_on() && app.sketching_roof(), "the plain roof has no system");
        press(&mut app);
        assert!(app.roof_system_on() && app.modeller.sketch.is_some(), "straight to the systems");
    }

    #[test]
    fn a_roof_system_changes_its_pitch_and_its_type_moves_mirrors_and_takes_a_wall_under_it() {
        use bim_core::{element::PlanarForm, PlanarDef};
        let mut app = modelling();
        system_roof(&mut app, "system.roof-tiles-clay");
        let grid = app.modeller.model.grid;
        // the plane that rises from the south side
        let id = app.modeller.model.iter().find(|e| matches!(e.shape_in_project(&grid), Shape::System(s) if s.start.y.abs() < 1e-9 && s.end.y.abs() < 1e-9)).unwrap().id;
        app.select_modelled(id);
        assert!(app.assignable_systems("system.roof-slate").contains(&id));
        assert_eq!(app.assign_system_type("system.roof-slate"), 1);
        let now = |app: &App| match app.modeller.model.get(id).unwrap().shape_in_project(&grid) { Shape::System(s) => s, _ => panic!() };
        assert!((now(&app).pitch.to_degrees() - 40.0).abs() < 1e-9, "another type keeps the pitch");
        // mirrored over a line along y it rises the same way, over one along x the other way
        let volume = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let (before, was) = (volume(&app), now(&app));
        let mirrored = suite_modeller::transform::transformed(&Shape::System(was.clone()), &suite_modeller::transform::Map::Flip { on: DVec2::ZERO, along: DVec2::X }).unwrap();
        let Shape::System(m) = &mirrored else { panic!() };
        let top = |s: &bim_core::SystemDef| bim_core::system::parts(s).unwrap().iter().map(|p| p.solid.bounds().1).fold(DVec3::NEG_INFINITY, |a, b| a.max(b));
        assert!((top(m).z - top(&was).z).abs() < 1e-6 && top(m).y < 1e-6, "it rises away from its eave");
        assert!((bim_core::system::parts(m).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>() - before).abs() < 0.02 * before);
        // a wall up its slope reaches its underside
        let wall = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(4.0, 0.5), end: DVec2::new(4.0, 2.5), base: 0.0, height: 9.0 }, thickness: 0.1, openings: Vec::new(), build_up: None });
        let wall = app.add_element("Wall", None, wall).unwrap();
        let mut e = app.modeller.model.get(wall).unwrap().clone();
        assert_eq!(app.modeller.model.slab_above(&e).map(|a| a.0), Some(id));
        e.under = Some(id);
        app.modeller.model.replace(e).unwrap();
        let high = app.modeller.model.evaluate(wall).unwrap().iter().map(|p| p.solid.bounds().1.z).fold(0.0, f64::max);
        let (sin, cos) = was.pitch.sin_cos();
        let expected = was.base + 2.5 * sin / cos - now(&app).thickness() / cos;
        assert!((high - expected).abs() < 1e-6, "{high} {expected}");
    }

    #[test]
    fn a_system_has_the_class_of_what_it_is_in_the_explorer_and_in_ifc() {
        use bim_library::SystemGroup as G;
        for (group, class, written) in [
            (G::CurtainWall, "IfcCurtainWall", ("=IFCCURTAINWALL(", ".NOTDEFINED.")),
            (G::Frame, "IfcWindow", ("=IFCWINDOW(", ".WINDOW.")),
            (G::TimberFrame, "IfcWall", ("=IFCWALL(", ".STANDARD.")),
            (G::Masonry, "IfcWall", ("=IFCWALL(", ".STANDARD.")),
            (G::Precast, "IfcWall", ("=IFCWALL(", ".ELEMENTEDWALL.")),
            (G::Cladding, "IfcCovering", ("=IFCCOVERING(", ".CLADDING.")),
            (G::Ceiling, "IfcCovering", ("=IFCCOVERING(", ".CEILING.")),
            (G::Floor, "IfcSlab", ("=IFCSLAB(", ".FLOOR.")),
            (G::Roof, "IfcRoof", ("=IFCSLAB(", ".ROOF.")),
        ] {
            let mut app = modelling();
            let t = app.library.system_types_of(group).next().unwrap().clone();
            app.set_model_tool(Some((ModelTool::System, "System")));
            place(&mut app, PlaceMessage::Kind(Some(t.id.clone())));
            click(&mut app, 0.0, 0.0);
            click(&mut app, 4.0, 3.0);
            let e = app.modeller.model.iter().next().unwrap().clone();
            assert_eq!(e.class(), class, "{group:?}");
            let scene = app.model.clone().unwrap();
            assert!(scene.layers.iter().all(|l| l.name.starts_with(class) && l.name.contains(" › ") == (group == G::CurtainWall)), "{group:?}: {:?}", scene.layers.iter().map(|l| &l.name).collect::<Vec<_>>());
            let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document_now(), "system.ifc").unwrap()).unwrap();
            let line = ifc.lines().find(|l| l.contains(written.0)).unwrap_or_else(|| panic!("{group:?}: no {}", written.0));
            assert!(line.contains(written.1), "{line}");
            assert!(group == G::CurtainWall || !ifc.contains("=IFCCURTAINWALL("), "{group:?}");
            // a file of before the group was kept: the id of the type says it
            let mut old = serde_json::to_value(&e).unwrap();
            fn forget(v: &mut serde_json::Value) {
                match v {
                    serde_json::Value::Object(o) => {
                        if o.contains_key("member_material") {
                            assert!(o.remove("group").is_some());
                        }
                        o.values_mut().for_each(forget);
                    }
                    serde_json::Value::Array(a) => a.iter_mut().for_each(forget),
                    _ => {}
                }
            }
            forget(&mut old);
            assert_eq!(serde_json::from_value::<bim_core::Element>(old).unwrap().class(), class);
        }
    }

    #[test]
    fn the_floor_button_lays_slabs_in_an_outline_and_no_solid_floor_is_called_a_slab_floor() {
        use bim_core::Shape;
        use bim_library::SystemGroup;
        let mut app = modelling();
        let floor = |app: &mut App| { let _ = app.update(Message::SystemTool(SystemGroup::Floor, "Vliesgevel")); };
        floor(&mut app);
        assert!(app.modeller.sketch.is_some() && app.system_tool_on(SystemGroup::Floor));
        let picked = app.modeller.placement.of(ModelTool::Slab).kind.unwrap();
        assert!(app.library.system_type(&picked).unwrap().whole, "{picked}");
        // the slabs go first in the list, and what is only of their material is not in it
        let names: Vec<String> = app.kinds(ModelTool::Slab, Language::English).unwrap().into_iter().map(|c| c.name).collect();
        assert!(names[1].starts_with("Hollow-core slab") && names[1].contains("1200"), "{names:?}");
        assert!(!names.iter().any(|n| n == "Hollow-core slab 200"), "{names:?}");
        for p in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.8), (0.0, 4.8), (0.0, 0.0)] {
            app.sketch_place_at(DVec2::new(p.0, p.1));
        }
        let _ = app.update(Message::EditMode);
        assert!(matches!(&app.modeller.model.iter().next().unwrap().shape, Shape::System(s) if s.lies() && s.base == 0.0), "{:?}", app.modeller.refusal);
        // pressed once more it is off
        app.start_model_tool(None);
        floor(&mut app);
        floor(&mut app);
        assert!(app.modeller.tool.is_none() && app.modeller.sketch.is_none());
        // a wall of a system is called what it is while it is drawn
        let _ = app.update(Message::SystemTool(SystemGroup::TimberFrame, "Vliesgevel"));
        assert_ne!(app.placed_name(ModelTool::System, "Vliesgevel"), "Vliesgevel");
    }

    #[test]
    fn what_does_not_show_in_the_plan_open_says_so_in_the_hint() {
        let (mut app, _) = crate::app::product_tests::modeller::dim_refs::plan_open();
        // a slab lies on the level of the plan: it shows
        assert_eq!(app.unseen_note(ModelTool::Slab, Language::English), "");
        // a beam with its top far above the cut does not
        let beam = ModelTool::Linear(bim_core::LinearKind::Beam);
        let mut s = app.modeller.placement.of(beam);
        s.height = Some(3.0);
        app.modeller.placement.set(beam, s.clone());
        assert!(app.unseen_note(beam, Language::English).contains("3000 mm above the level"), "{}", app.unseen_note(beam, Language::English));
        s.height = Some(0.0);
        app.modeller.placement.set(beam, s);
        assert_eq!(app.unseen_note(beam, Language::English), "");
    }

    #[test]
    fn a_length_is_shown_and_typed_in_millimetres() {
        use suite_modeller::element_props::{shown_mm, typed_mm};
        assert_eq!((shown_mm("0.2605").as_str(), shown_mm("-3.000").as_str(), shown_mm("").as_str()), ("260.5", "-3000", ""));
        // what is typed stays as it is typed, and is read as metres
        assert_eq!(shown_mm(&typed_mm("26,")), "26,");
        for (typed, metres) in [("260", 0.26), ("260,5", 0.2605), ("260 mm", 0.26), ("-120", -0.12)] {
            assert!((crate::document::parse_elevation(&typed_mm(typed)).unwrap() - metres).abs() < 1e-12, "{typed}");
        }
        // half of the unit typed is no length yet
        assert!(crate::document::parse_elevation(&typed_mm("260 m")).is_none());
        // an empty field stays empty: a height left out means up to the next level
        assert_eq!(typed_mm(""), "");
    }

    #[test]
    fn a_floor_of_one_piece_is_laid_with_slabs_by_picking_their_type() {
        use bim_core::Shape;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Slab, "Vloer")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.8, 7.2);
        app.set_model_tool(None);
        app.select_modelled(ElementId(1));
        let choices = app.type_choices(Language::English).unwrap();
        assert!(choices.options.iter().any(|c| c.id.as_deref() == Some("system.hollow-core-260")));
        let _ = app.update(Message::TypeSelect(suite_modeller::type_select::TypeSelectMessage::Pick(Some("system.hollow-core-260".into()))));
        let made = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid);
        let Shape::System(s) = made else { panic!("{:?}", app.modeller.refusal) };
        // over the same outline, its slabs the short way: six of 1200 on a side of 7.2
        assert!((s.start.distance(s.end) - 7.2).abs() < 1e-9 && (s.height - 4.8).abs() < 1e-9 && s.base == 0.0, "{s:?}");
        let count = |app: &App| app.modeller.model.evaluate(ElementId(1)).unwrap().iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).count();
        assert_eq!(count(&app), 6);
        let _ = app.update(Message::Undo);
        assert!(matches!(app.modeller.model.get(ElementId(1)).unwrap().shape, Shape::Planar(_)));
    }

    #[test]
    fn a_building_system_button_keeps_the_type_picked_and_switches_off_when_pressed_again() {
        use bim_library::SystemGroup::*;
        let mut app = modelling();
        let press = |app: &mut App, group| { let _ = app.update(Message::SystemTool(group, "Curtain wall")); };
        press(&mut app, TimberFrame);
        place(&mut app, PlaceMessage::Kind(Some("system.timber-frame-184".into())));
        press(&mut app, TimberFrame);
        assert!(app.modeller.tool.is_none(), "pressed again: off");
        press(&mut app, TimberFrame);
        assert_eq!(app.modeller.placement.of(ModelTool::System).kind.as_deref(), Some("system.timber-frame-184"));
        // from one system straight to another: the tool stays on, with that one's type
        press(&mut app, MassTimber);
        assert!(app.modeller.tool.is_some() && app.system_group() == MassTimber);
        // the curtain wall is the generic one again, not the type of the button before
        press(&mut app, CurtainWall);
        assert!(app.modeller.tool.is_some() && app.modeller.placement.of(ModelTool::System).kind.is_none());
    }

    #[test]
    fn every_system_type_is_made_and_one_that_stands_takes_a_window() {
        let app = modelling();
        let volume = |id: &str, s: &bim_core::SystemDef| bim_core::system::parts(s).unwrap_or_else(|e| panic!("{id}: {e}")).iter().map(|p| p.solid.volume()).sum::<f64>();
        for t in &app.library.system_types {
            let mut a = modelling();
            // (a roof type laid with the System tool is one slope over its rectangle)
            a.set_model_tool(Some((ModelTool::System, "Curtain wall")));
            place(&mut a, PlaceMessage::Kind(Some(t.id.clone())));
            click(&mut a, 0.0, 0.0);
            click(&mut a, 4.8, if t.lying.is_some() { 3.6 } else { 0.0 });
            let whole = system(&a, 1);
            assert_eq!(whole.system_type.as_ref().map(|d| &d.id), Some(&t.id));
            let closed = volume(&t.id, &whole);
            for part in bim_core::system::parts(&whole).unwrap() {
                assert!(bim_core::Mesh::of(&part.solid).is_ok(), "{}: a part that cannot be drawn", t.id);
            }
            assert!(closed > 0.0, "{}", t.id);
            if t.lying.is_none() {
                let holed = bim_core::SystemDef { openings: vec![bim_core::Opening { along: 1.8, sill: 0.9, width: 1.0, height: 1.2, framing: None }], ..whole };
                assert!(volume(&t.id, &holed) < closed, "{}: the window takes something out", t.id);
            }
        }
    }

    #[test]
    fn timber_frames_drawn_with_the_tool_make_their_corners_and_t_junctions() {
        use bim_core::system::{corners, tees};
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::System, "Vliesgevel")));
        place(&mut app, PlaceMessage::Kind(Some("system.timber-frame-140".into())));
        // chained: the second starts where the first ends, and there they make a corner
        for (x, y) in [(0.0, 0.0), (4.8, 0.0), (4.8, 3.6)] {
            click(&mut app, x, y);
        }
        let model = &app.modeller.model;
        assert_eq!(model.len(), 2);
        assert_eq!(corners(model, model.get(ElementId(1)).unwrap())[1].map(|m| m.with), Some(ElementId(2)));
        assert_eq!(corners(model, model.get(ElementId(2)).unwrap())[0].map(|m| m.with), Some(ElementId(1)));
        // named in the language the tool is named in
        assert_eq!(model.get(ElementId(2)).unwrap().name, "Houtskeletbouw 2");
        // an inner wall of another type, drawn from the first one's side, stands against it
        place(&mut app, PlaceMessage::Chain(false));
        place(&mut app, PlaceMessage::Kind(Some("system.timber-frame-internal-89".into())));
        click(&mut app, 2.4, 0.0);
        click(&mut app, 2.4, 3.0);
        let model = &app.modeller.model;
        assert_eq!(system(&app, 3).system_type.map(|t| t.id), Some("system.timber-frame-internal-89".to_string()));
        assert_eq!(tees(model, model.get(ElementId(3)).unwrap()).ends, [Some(ElementId(1)), None]);
        let against: Vec<ElementId> = tees(model, model.get(ElementId(1)).unwrap()).sides.iter().map(|a| a.with).collect();
        assert_eq!(against, [ElementId(3)]);
    }

    #[test]
    fn a_placed_element_is_named_after_its_tool_unless_a_system_type_says_what_it_is() {
        let mut app = modelling();
        // no type: the tool's name, in whatever language it is given
        assert_eq!(app.placed_name(ModelTool::System, "Vliesgevel"), "Vliesgevel");
        // a wall's type does not rename it
        app.set_model_tool(Some((ModelTool::Wall, "Wand")));
        let wall_type = app.kinds(ModelTool::Wall, Language::Dutch).unwrap()[1].id.clone();
        place(&mut app, PlaceMessage::Kind(wall_type));
        assert_eq!(app.placed_name(ModelTool::Wall, "Wand"), "Wand");
        // a system type names it after its group, in the tool's language
        app.set_model_tool(Some((ModelTool::System, "Vliesgevel")));
        for (id, nl, en) in [
            ("system.timber-frame-140", "Houtskeletbouw", "Timber frame"),
            ("system.masonry-waal-stretcher", "Metselwerk", "Masonry"),
            ("system.curtain-wall-aluminium-1500", "Vliesgevel", "Curtain wall"),
        ] {
            place(&mut app, PlaceMessage::Kind(Some(id.into())));
            assert_eq!(app.placed_name(ModelTool::System, ModelTool::System.label(Language::Dutch)), nl);
            assert_eq!(app.placed_name(ModelTool::System, ModelTool::System.label(Language::English)), en);
            for l in [Language::German, Language::French] {
                let group = app.library.system_type(id).unwrap().group;
                assert_eq!(app.placed_name(ModelTool::System, ModelTool::System.label(l)), group.name(crate::app::kinds::library::explorer_tab::lang(l)));
            }
        }
        // a name that is no language's name of the tool is kept
        assert_eq!(app.placed_name(ModelTool::System, "E"), "E");
    }

    #[test]
    fn a_beam_lies_with_the_side_picked_on_the_line_drawn() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        place(&mut app, PlaceMessage::Chain(false));
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.4".into()));
        // drawn along +x: its left is +y
        for (location, y) in [(LocationLine::Centre, 0.0), (LocationLine::Interior, -0.2), (LocationLine::Exterior, 0.2)] {
            place(&mut app, PlaceMessage::Location(location));
            click(&mut app, 0.0, 0.0);
            click(&mut app, 4.0, 0.0);
            let l = beam(&app);
            assert!((l.start.y - y).abs() < 1e-9 && (l.end.y - y).abs() < 1e-9 && l.start.x.abs() < 1e-9, "{location:?}: {l:?}");
        }
        // a steel profile is as wide as its flanges: an HEA 200 is 200 mm
        place(&mut app, PlaceMessage::Kind(Some("HEA 200".into())));
        place(&mut app, PlaceMessage::Location(LocationLine::Interior));
        click(&mut app, 0.0, 5.0);
        click(&mut app, 0.0, 9.0);
        let l = beam(&app);
        // drawn along +y: its left is -x, so its axis lies 100 mm to the right of the line
        assert!((l.start.x - 0.1).abs() < 1e-6 && (l.end.x - 0.1).abs() < 1e-6, "{l:?}");
    }

    #[test]
    fn a_member_takes_the_grade_picked_and_create_similar_takes_it_back() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        place(&mut app, PlaceMessage::Kind(Some("IPE 200".into())));
        place(&mut app, PlaceMessage::Grade(Some("S355".into())));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let placed = app.modeller.model.iter().last().unwrap().clone();
        assert_eq!(placed.grade.as_deref(), Some("S355"));
        // a wall has none
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 10.0);
        click(&mut app, 4.0, 10.0);
        assert_eq!(app.modeller.model.iter().last().unwrap().grade, None);
        // create similar: the beam's grade is the strip's again
        place(&mut app, PlaceMessage::Grade(None));
        app.set_model_tool(None);
        app.select_modelled(placed.id);
        app.create_similar(Language::English);
        assert_eq!(app.tool_settings().map(|(tool, s)| (tool, s.grade)), Some((ModelTool::Linear(bim_core::LinearKind::Beam), Some("S355".to_string()))));
    }

    /// A foundation beam: its top typed below the level it is drawn on.
    #[test]
    fn a_beams_top_may_lie_below_its_level() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        place(&mut app, PlaceMessage::Field(PlaceField::Depth, "0.5".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Height, "-0.43".into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let beam = app.modeller.model.iter().last().unwrap();
        let Shape::Linear(l) = beam.shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.start.z - (-0.43 - 0.25)).abs() < 1e-9 && (l.end.z - l.start.z).abs() < 1e-9, "{l:?}");
        // a column keeps to heights above 0
        assert!(with_typed(ModelTool::Linear(bim_core::LinearKind::Column), &Settings::default_for(ModelTool::Linear(bim_core::LinearKind::Column)), PlaceField::Height, "-1").is_none());
    }

    /// A brace or a rafter: its end lies higher (or lower) than its start by the rise typed.
    #[test]
    fn a_beam_with_a_rise_slopes_up_to_its_end() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        place(&mut app, PlaceMessage::Field(PlaceField::Depth, "0.2".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Height, "0.5".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Offset, "3.2".into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let beam = app.modeller.model.iter().last().unwrap();
        let Shape::Linear(l) = beam.shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.start.z - 0.4).abs() < 1e-9 && (l.end.z - 3.6).abs() < 1e-9 && (l.end.x - 4.0).abs() < 1e-9, "{l:?}");
        // without a rise it lies level, as it did
        place(&mut app, PlaceMessage::Field(PlaceField::Offset, "0".into()));
        place(&mut app, PlaceMessage::Chain(false));
        click(&mut app, 0.0, 2.0);
        click(&mut app, 4.0, 2.0);
        let level = app.modeller.model.iter().last().unwrap();
        let Shape::Linear(l) = level.shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.end.z - l.start.z).abs() < 1e-9, "{l:?}");
    }

    #[test]
    fn create_similar_works_for_every_object() {
        use bim_core::{ConnectionDef, ConnectionKind, LinearKind, LinearRole};
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let wall = |y: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0., y), end: DVec2::new(4., y), base: 0., height: 3. }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let line = |role| Shape::Linear(bim_core::LinearDef { start: DVec3::ZERO, end: DVec3::X * 3., profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.1 }, roll: 0., role });
        let a = app.add_element("Wall", None, wall(0.)).unwrap();
        let b = app.add_element("Wall", None, wall(2.)).unwrap();
        let beam = app.add_element("Beam", None, line(LinearRole::default())).unwrap();
        let post = app.add_element("Beam", None, Shape::Linear(bim_core::LinearDef { start: DVec3::X * 3., end: DVec3::new(3., 3., 0.), profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.1 }, roll: 0., role: LinearRole::default() })).unwrap();
        let joint = app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, post, beam))).unwrap();
        let similar = |app: &mut App, ids: &[ElementId]| {
            app.select_tool();
            app.modeller.transform = None;
            app.modeller.pair_edit = None;
            app.select_modelled_all(ids);
            assert!(app.can_create_similar(), "{ids:?}");
            app.create_similar(Language::English);
            (app.modeller.tool.map(|t| t.0), app.modeller.transform.as_ref().map(|t| (t.kind, t.elements.len())), app.modeller.pair_edit.is_some())
        };
        use suite_modeller::transform::TransformKind::Copy;
        assert_eq!(similar(&mut app, &[a]), (Some(ModelTool::Wall), None, false));
        assert_eq!(similar(&mut app, &[a, b]), (Some(ModelTool::Wall), None, false), "two of a kind: one more like them");
        assert_eq!(similar(&mut app, &[beam]), (Some(ModelTool::Linear(LinearKind::Beam)), None, false));
        assert_eq!(similar(&mut app, &[a, beam]), (None, Some((Copy, 2)), false), "different things: a copy of them");
        assert_eq!(similar(&mut app, &[joint]), (None, None, false), "a join in 3D: said that it needs a floor plan");
        assert!(matches!(&app.status, crate::app::Status::Error(why) if why.contains("floor plan")));
        let level = app.document.levels()[0].path.clone();
        let plan = app.document.add_plan(&level).unwrap();
        let _ = app.update(crate::app::Message::OpenPlan(plan.into()));
        assert_eq!(similar(&mut app, &[joint]), (None, None, true), "a join over a floor plan: the tool that joins");
        // nothing picked: said, not passed over
        app.select_tool();
        app.sel.clear();
        app.modeller.pair_edit = None;
        app.create_similar(Language::English);
        assert!(matches!(app.status, crate::app::Status::Error(_)) && app.modeller.tool.is_none());
    }

    #[test]
    fn create_similar_starts_a_fresh_wall_with_the_selected_offset() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        place(&mut app, PlaceMessage::Field(PlaceField::Width, "0.14".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Offset, "-0.27".into()));
        place(&mut app, PlaceMessage::Field(PlaceField::Height, "3.59".into()));
        click(&mut app, 0., 0.);
        click(&mut app, 5., 0.);
        let first = wall(&app, 1);
        place(&mut app, PlaceMessage::Field(PlaceField::Offset, "0".into()));
        app.select_modelled(ElementId(1));
        app.create_similar(Language::English);
        assert!(app.modeller.points.is_empty());
        click(&mut app, 0., 4.);
        assert_eq!(app.modeller.model.iter().count(), 1);
        click(&mut app, 5., 4.);
        let second = wall(&app, 2);
        assert_eq!(wall(&app, 1), first);
        assert_eq!(second.thickness, first.thickness);
        assert_eq!(ends(&second).2, ends(&first).2);
        assert_eq!(ends(&second).3, ends(&first).3);
    }
}

pub mod placing {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::placing::*;
    use crate::app::App;
    use bim_core::{Shape};
    use glam::{Vec3};
    use iced::{Color};


    use suite_modeller::ModelTool;

    use crate::app::Message;

    use crate::viewport::Navigate;

    use bim_core::element::PlanarForm;

    use bim_core::PlanarDef;

    use glam::{DVec2, DVec3};

    /// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
    pub fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app
    }

    pub fn screen(app: &App, x: f64, y: f64) -> (f32, f32) {
        app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap()
    }

    pub fn hover(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = screen(app, x, y);
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
    }

    pub fn click(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = screen(app, x, y);
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    /// The smallest box round the preview's faces.
    pub fn bounds(o: &PlacingOverlay) -> (Vec3, Vec3) {
        let all = o.faces.iter().flatten().flatten();
        (all.clone().fold(Vec3::INFINITY, |a, p| a.min(*p)), all.fold(Vec3::NEG_INFINITY, |a, p| a.max(*p)))
    }

    #[test]
    fn a_wall_follows_the_cursor_at_its_full_size_and_is_placed_as_shown() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        hover(&mut app, 0.0, 0.0);
        assert!(app.placing_overlay(Color::BLACK).unwrap().faces.is_empty(), "no body before the first click");
        click(&mut app, 0.0, 0.0);
        // nearly straight: the preview straightens as the click will
        hover(&mut app, 4.0, 0.2);
        let preview = app.placing_overlay(Color::BLACK).unwrap();
        assert_eq!(preview.faces.len(), 6, "a box");
        let (lo, hi) = bounds(&preview);
        assert!((lo - Vec3::new(0.0, -0.1, 0.0)).length() < 1e-5 && (hi - Vec3::new(4.0, 0.1, 3.0)).length() < 1e-5, "{lo} {hi}");
        let shown = app.placing().unwrap();
        click(&mut app, 4.0, 0.2);
        let placed = app.modeller.model.get(bim_core::ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid);
        assert_eq!(placed, shown);
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { end, .. }, .. }) = placed else { panic!() };
        assert_eq!(end, DVec2::new(4.0, 0.0));
        // the next wall starts at that end: no length yet, so no body until the cursor moves on
        assert!(app.placing_overlay(Color::BLACK).unwrap().faces.is_empty());
        hover(&mut app, 4.0, 3.0);
        assert_eq!(app.placing_overlay(Color::BLACK).unwrap().faces.len(), 6);
    }

    #[test]
    fn a_column_shows_under_the_cursor_before_a_click_and_esc_takes_the_preview_away() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        hover(&mut app, 2.0, 1.0);
        let (lo, hi) = bounds(&app.placing_overlay(Color::BLACK).unwrap());
        assert!((lo - Vec3::new(1.85, 0.85, 0.0)).length() < 1e-5 && (hi - Vec3::new(2.15, 1.15, 3.0)).length() < 1e-5, "{lo} {hi}");
        let _ = app.update(Message::Escape);
        assert!(app.modeller.tool.is_none());
        assert!(app.placing_overlay(Color::BLACK).is_none());
        // off the viewport: no preview
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        hover(&mut app, 2.0, 1.0);
        let _ = app.update(Message::Navigate(Navigate::HoverOff));
        assert!(app.placing_overlay(Color::BLACK).is_none());
    }
}

pub mod rebar {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::rebar::*;
    use crate::app::App;
    use bim_core::element::PlanarForm;
    use bim_core::reinforcement::{Extra, LineForm};
    use bim_core::{PlanarDef, Shape};
    use glam::{DVec2, DVec3, Vec3};
    use openaec_ui::Language;


    use suite_modeller::element_props::ElementField;

    use crate::app::Message;

    use crate::viewport::Navigate;

    use bim_core::{LinearDef, ProfileDef};

    /// A new model seen from the top, 10 px per metre, with a beam of 300 × 500 from (0, 0) to
    /// (6, 0) and a slab of 6 × 4 from (0, 2), 250 thick.
    pub fn model() -> (App, bim_core::ElementId, bim_core::ElementId) {
        let mut app = App::default();
        app.new_model("Level 0");
        let level = app.work_plane().2;
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let beam = app.add_element("Beam", level.clone(), beam).unwrap();
        let p = DVec2::new;
        let slab = PlanarForm::Slab { outline: vec![p(0.0, 2.0), p(6.0, 2.0), p(6.0, 6.0), p(0.0, 6.0)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
        let slab = app.add_element("Slab", level, Shape::Planar(PlanarDef { form: slab, thickness: 0.25, openings: Vec::new(), build_up: None })).unwrap();
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        (app, beam, slab)
    }

    pub fn click(app: &mut App, at: DVec3) {
        let (x, y) = app.on_screen(at, 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
    }

    pub fn hover(app: &mut App, at: DVec3) {
        let (x, y) = app.on_screen(at, 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
    }

    #[test]
    fn a_section_shows_the_bars_it_cuts_as_circles_and_those_beyond_as_lines() {
        let (mut app, beam, slab) = model();
        let _ = app.update(Message::RebarTool(RebarTool::Usual));
        click(&mut app, DVec3::new(1.0, 0.0, 3.25));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        let (r, nets) = (app.modeller.model.get(beam).unwrap().reinforcement.unwrap(), app.modeller.model.get(slab).unwrap().nets);
        assert!(nets.is_some());
        let long = |s: &crate::drawing::Segment| (s[0][0] - s[1][0]).hypot(s[0][1] - s[1][1]);
        // across the beam: a circle as thick as it is for every bar, and the stirrups beyond the
        // plane as the four sides of one rectangle, all inside the beam's section
        let signs = app.rebar_signs([2.0, -1.0], [2.0, 1.0], 10.0);
        let bars = (r.top.count + r.bottom.count) as usize;
        assert_eq!(signs.rounds.len(), bars);
        assert!(signs.rounds.iter().all(|c| [r.top.diameter, r.bottom.diameter].iter().any(|d| (f64::from(c.radius) * 2.0 - d).abs() < 1e-6)));
        let sides: Vec<_> = signs.lines.iter().filter(|s| long(s) > 0.1).collect();
        assert!(!sides.is_empty() && sides.len() % 4 == 0, "{}", sides.len());
        assert!(signs.lines.iter().flatten().chain(signs.rounds.iter().map(|c| &c.at)).all(|p| (0.85..=1.15).contains(&p[0]) && (2.75..=3.25).contains(&p[1])), "inside 300 × 500 round (1, 3)");
        // along the slab's short side: the bars along the cut as lines over its width, those
        // across as circles, all within its thickness
        let signs = app.rebar_signs([3.0, 1.0], [3.0, 7.0], 10.0);
        assert!(signs.lines.iter().any(|s| long(s) > 3.5) && signs.rounds.len() >= 2 * 20);
        assert!(signs.lines.iter().flatten().chain(signs.rounds.iter().map(|c| &c.at)).all(|p| (1.0..=5.0).contains(&p[0]) && (-0.25..=0.0).contains(&p[1])));
        // the section's drawing has the signs with its cut lines, and the beam's cut face whole
        app.new_section([2.0, -1.0], [2.0, 1.0], "Section");
        let path = app.document.sections()[0].path.clone();
        app.cut_view(&path);
        let cut = app.cuts.get(&path).expect("cut").clone();
        assert!(cut.rounds.len() >= bars);
        // drawn so small that they would run together it has none, on a sheet of that scale too;
        // unless they are switched on in it
        let sheet = app.document.add_sheet("Section");
        app.document.place_plan(&sheet, &path).unwrap();
        for (scale, shown) in [(100.0, false), (50.0, true), (100.0, false)] {
            app.scale_placed_view(&sheet, 0, scale);
            assert_eq!(app.document.view_scale(&path), Some(scale));
            app.cut_view(&path);
            assert_eq!(!app.cuts[&path].rounds.is_empty(), shown, "1 : {scale}");
            // (a layer with very many bars is in parts)
            assert_eq!(app.discipline_default(&path, "IfcPile › IfcReinforcingBar (part 2/4)", false), shown, "1 : {scale}");
        }
        app.scale_placed_view(&sheet, 0, 50.0);
        let faces: Vec<_> = cut.fills.iter().filter(|f| f.element == Some(beam.0)).collect();
        assert!(faces.len() == 1 && faces[0].loops.len() == 1, "{:?}", faces.iter().map(|f| (f.part, f.loops.len(), f.rows.len())).collect::<Vec<_>>());
        // of no material told, with bars in it: it is cut as concrete
        let scene = app.model.clone().unwrap();
        assert!(scene.element_props(beam.0).iter().any(|(k, v)| k == "Material" && v == "Reinforced concrete"));
        assert_eq!(crate::hatching::kind_of(&scene, faces[0].layer, Some(beam.0)), crate::hatching::kind_in("concrete").unwrap());
        // a section that goes right through a stirrup: the beam's cut face is whole there too
        let at = r.stirrups_in(6.0, &[])[5].0;
        app.new_section([at, -1.0], [at, 1.0], "Section");
        let path = app.document.sections()[1].path.clone();
        app.cut_view(&path);
        let cut = app.cuts.get(&path).expect("cut").clone();
        let faces: Vec<_> = cut.fills.iter().filter(|f| f.element == Some(beam.0)).collect();
        assert!(faces.len() == 1 && faces[0].loops.len() == 1, "{:?}", faces.iter().map(|f| (f.part, f.loops.len(), f.rows.len())).collect::<Vec<_>>());
        // a section that goes through nothing reinforced shows none
        assert!(app.rebar_signs([10.0, -1.0], [10.0, 1.0], 10.0) == Default::default());
    }

    #[test]
    fn a_face_that_is_clicked_gets_the_cover_chosen_and_the_nets_lie_inside_it() {
        use bim_core::reinforcement::Cover;
        let (mut app, beam, slab) = model();
        // the usual nets lie 30 inside every face
        let _ = app.update(Message::RebarTool(RebarTool::Usual));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        let nets = |app: &App| app.modeller.model.get(slab).unwrap().nets.unwrap();
        let highest = |app: &App| {
            let e = app.modeller.model.get(slab).unwrap();
            let bim_core::Shape::Planar(p) = e.shape_in_project(&app.modeller.model.grid) else { panic!("a slab") };
            nets(app).lines(&p, &[], &[], &e.covers()).unwrap().iter().map(|l| l.a.z + l.diameter / 2.0).fold(f64::MIN, f64::max)
        };
        assert!(nets(&app).cover.is_none() && (highest(&app) + 0.03).abs() < 1e-9);
        // the Cover tool, 45 typed: a click on the slab seen from above is its top
        let _ = app.update(Message::RebarTool(RebarTool::Cover));
        let _ = app.update(Message::CoverDepth("45".into()));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        let cover = |app: &App| app.modeller.model.get(slab).unwrap().covers();
        assert_eq!(cover(&app), Cover { top: 0.045, ..Cover::default() });
        assert!((highest(&app) + 0.045).abs() < 1e-9 && app.modeller.rebar_tool == Some(RebarTool::Cover), "the tool stays on");
        // what is no cover gives none, and a beam has no faces for it
        let _ = app.update(Message::CoverDepth("x".into()));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        let _ = app.update(Message::CoverDepth("50".into()));
        click(&mut app, DVec3::new(1.0, 0.0, 3.25));
        assert!(cover(&app).top == 0.045 && app.modeller.model.get(beam).unwrap().cover.is_none());
        // seen from the front: its side, the first of its outline
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        app.camera.ortho = true;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        // (the slab is selected, but its handles make way: they would take the click)
        app.select_modelled(slab);
        assert!(app.handles_shown().is_none_or(|h| h.is_empty()));
        click(&mut app, DVec3::new(3.0, 2.0, -0.12));
        assert_eq!(cover(&app).sides, [(0, 0.05)]);
        // one step of undo takes it back
        let _ = app.update(Message::Undo);
        assert!(cover(&app).sides.is_empty() && cover(&app).top == 0.045);
        let _ = app.update(Message::Redo);
        // typed in the properties; a cover the nets do not fit in is refused
        app.select_modelled(slab);
        app.type_element_field(ElementField::CoverSides, "0,035".into());
        app.type_element_field(ElementField::CoverBottom, "0,3".into());
        assert!(cover(&app).side == 0.035 && cover(&app).bottom == 0.03 && app.modeller.refusal.is_some());
        let _ = app.update(Message::CoverSideClear(0));
        assert!(cover(&app).sides.is_empty());
        // the nets given a cover of their own go by that, and back again
        let _ = app.update(Message::CoverOwn(true));
        app.type_element_field(ElementField::Cover, "0,06".into());
        assert!(nets(&app).cover == Some(0.06) && (highest(&app) + 0.06).abs() < 1e-9 && cover(&app).top == 0.045);
        let _ = app.update(Message::CoverOwn(false));
        assert!(nets(&app).cover.is_none() && (highest(&app) + 0.045).abs() < 1e-9);
        // it is shown with the element's properties
        let scene = app.model.clone().unwrap();
        assert!(scene.element_props(slab.0).iter().any(|(k, v)| k == "Cover" && v == "top 45, bottom 30, sides 35"));
    }

    #[test]
    fn area_reinforcement_is_drawn_on_a_slab_picked_changed_and_taken_away_as_an_object() {
        use crate::app::rebar::{AreaField, AreaMessage};
        use bim_core::reinforcement::{BarArea, BarKind, Frame};
        let l = Language::English;
        let (mut app, beam, slab) = model();
        app.modeller.in_modeller = true;
        let _ = app.update(Message::RebarTool(RebarTool::Usual));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        let e = |app: &App| app.modeller.model.get(slab).unwrap().clone();
        let rows = |app: &App| suite_modeller::element_props::bars_of(&app.modeller.model, &e(app)).unwrap().unwrap();
        let base = rows(&app);
        // the tool takes no beam; on a slab it opens a sketch, the first corner where it is clicked
        let _ = app.update(Message::RebarTool(RebarTool::Area));
        click(&mut app, DVec3::new(1.0, 0.0, 3.25));
        assert!(app.modeller.sketch.is_none() && app.modeller.model.get(beam).unwrap().bar_areas.is_empty());
        click(&mut app, DVec3::new(2.0, 4.0, 0.0));
        let draw = |app: &mut App, a: DVec2, b: DVec2| {
            let sketch = app.modeller.sketch.as_mut().expect("a sketch");
            assert!(sketch.bars.is_some_and(|(id, _)| id == slab));
            sketch.segments = suite_modeller::sketch::rectangle(a, b).to_vec();
            sketch.first = None;
            let _ = app.update(Message::EditMode);
        };
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.first.is_some()));
        // one beside the slab is refused, and the sketch stays open
        draw(&mut app, DVec2::new(20.0, 20.0), DVec2::new(22.0, 22.0));
        assert!(app.modeller.sketch.is_some() && app.modeller.refusal.is_some() && e(&app).bar_areas.is_empty());
        draw(&mut app, DVec2::new(1.0, 3.0), DVec2::new(3.0, 5.0));
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none());
        let area = |app: &App| e(app).bar_areas[0].clone();
        assert!(e(&app).bar_areas.len() == 1 && (area(&app).surface() - 4.0).abs() < 1e-9 && app.picked_area() == Some(0));
        // the nets of the slab are as they were, its own bars come after them
        assert_eq!(rows(&app)[..base.len()], base[..]);
        assert!(rows(&app)[base.len()..].iter().all(|r| r.area == Some(0)));
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
        assert!(listed.rows.last().unwrap().cells.iter().flatten().any(|c| c.contains(&area(&app).name)));
        // one step of undo, and back
        let _ = app.update(Message::Undo);
        assert!(e(&app).bar_areas.is_empty() && app.picked_area().is_none());
        let _ = app.update(Message::Redo);
        // a click selects the slab, a second one in the area the area, one beside it the slab again
        app.sel.clear();
        app.selection_changed();
        click(&mut app, DVec3::new(2.0, 4.0, 0.0));
        assert!(app.defined().is_some_and(|e| e.id == slab) && app.picked_area().is_none());
        click(&mut app, DVec3::new(2.0, 4.0, 0.0));
        assert_eq!(app.picked_area(), Some(0));
        assert!(app.handles_shown().is_none_or(|h| h.is_empty()));
        click(&mut app, DVec3::new(5.0, 4.0, 0.0));
        assert!(app.defined().is_some_and(|e| e.id == slab) && app.picked_area().is_none());
        // its sizes, typed in millimetres; a net goes with a diameter of 0, but not the last one
        let _ = app.update(Message::Area(AreaMessage::Pick(slab, 0), l));
        let kind = |app: &mut App, of: AreaField, typed: &str| app.type_element_field(ElementField::Area(0, of), typed.into());
        kind(&mut app, AreaField::BottomBar, "16");
        kind(&mut app, AreaField::BottomSpacing, "100");
        kind(&mut app, AreaField::TopBar, "0");
        kind(&mut app, AreaField::BottomBar, "0");
        kind(&mut app, AreaField::Name, "Column strip");
        assert!(area(&app).top.is_none() && area(&app).bottom.is_some_and(|n| (n.diameter, n.spacing) == (0.016, 0.1)) && area(&app).name == "Column strip");
        // what does not fit is refused
        kind(&mut app, AreaField::Cover, "240");
        assert!(area(&app).cover.is_none() && app.modeller.refusal.is_some());
        // instead of the net below, lapped by the rules: the bars there are its own
        let _ = app.update(Message::Area(AreaMessage::Instead(0, true), l));
        let _ = app.update(Message::Area(AreaMessage::Lap(0), l));
        assert!(area(&app).instead && area(&app).beyond > 0.4 && area(&app).beyond < 1.5);
        let below = |rows: &[bim_core::reinforcement::BarRow]| rows.iter().filter(|r| r.kind == BarKind::NetBottom && r.area.is_none()).map(|r| r.length * f64::from(r.count)).sum::<f64>();
        assert!(below(&rows(&app)) < below(&base) - 40.0);
        // its outline again as a sketch
        let _ = app.update(Message::Area(AreaMessage::Outline(0), l));
        assert_eq!(app.modeller.sketch.as_ref().map(|s| s.segments.len()), Some(4));
        draw(&mut app, DVec2::new(1.0, 3.0), DVec2::new(4.0, 5.0));
        assert!((area(&app).surface() - 6.0).abs() < 1e-9 && area(&app).name == "Column strip" && e(&app).bar_areas.len() == 1);
        // mirrored with its slab it lies at the other side, and a file keeps it
        let shape = |app: &App| match e(app).shape_in_project(&app.modeller.model.grid) { Shape::Planar(p) => p.form, _ => panic!("a slab") };
        let written = serde_json::to_value(e(&app)).unwrap();
        assert_eq!(serde_json::from_value::<bim_core::Element>(written).unwrap().bar_areas, e(&app).bar_areas);
        assert!(area(&app).placed(&shape(&app)).iter().all(|p| p.x > 0.99 && p.x < 4.01) && Frame::of(&shape(&app)).is_some());
        // Esc goes back to the slab, Delete takes the area and not its slab
        let _ = app.update(Message::Area(AreaMessage::Pick(slab, 0), l));
        let _ = app.update(Message::Escape);
        assert!(app.picked_area().is_none() && app.defined().is_some_and(|e| e.id == slab));
        let _ = app.update(Message::Area(AreaMessage::Pick(slab, 0), l));
        let _ = app.update(Message::DeletePicked);
        assert!(e(&app).bar_areas.is_empty() && rows(&app) == base);
        // a slab with an area alone is reinforced too
        let mut alone = e(&app);
        alone.nets = None;
        alone.bar_areas = vec![BarArea::new("Area 1", vec![DVec2::ZERO, DVec2::new(2.0, 0.0), DVec2::new(2.0, 2.0)])];
        app.modeller.model.replace(alone).unwrap();
        assert!(!rows(&app).is_empty() && app.modeller.model.evaluate(slab).unwrap().len() > 10);
    }

    #[test]
    fn what_is_drawn_in_a_slab_is_mirrored_with_it() {
        use bim_core::reinforcement::BarArea;
        let (mut app, _, slab) = model();
        let mut e = app.modeller.model.get(slab).unwrap().clone();
        e.bar_areas = vec![BarArea::new("Area 1", vec![DVec2::new(1.0, 1.0), DVec2::new(2.0, 1.0), DVec2::new(2.0, 3.0), DVec2::new(1.0, 3.0)])];
        app.modeller.model.replace(e).unwrap();
        // over the line x = 10: what lay from 1 to 2 lies from 18 to 19
        app.select_modelled(slab);
        app.transform_elements_alone(&[slab], &suite_modeller::transform::Map::Flip { on: DVec2::new(10.0, 0.0), along: DVec2::Y }, false);
        let e = app.modeller.model.get(slab).unwrap();
        let Shape::Planar(p) = e.shape_in_project(&app.modeller.model.grid) else { panic!("a slab") };
        let ring = e.bar_areas[0].placed(&p.form);
        let (lo, hi) = ring.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        assert!(lo.distance(DVec2::new(18.0, 3.0)) < 1e-9 && hi.distance(DVec2::new(19.0, 5.0)) < 1e-9, "{lo} {hi}");
    }

    #[test]
    fn with_the_dutch_extension_a_face_gets_the_cover_its_exposure_class_asks() {
        use bim_core::reinforcement::{detailing::Detailing, CoverFace};
        let (mut app, _, slab) = model();
        app.modeller.netherlands = true;
        let _ = app.update(Message::RebarTool(RebarTool::Usual));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        let e = |app: &App| app.modeller.model.get(slab).unwrap().clone();
        // XC4 on top of a slab of C30/37 for 50 years: S4, 30 + 5
        let _ = app.update(Message::RebarTool(RebarTool::Cover));
        let _ = app.update(Message::CoverClass("XC4".into()));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        let cover = e(&app).covers();
        assert_eq!((cover.top, cover.bottom, cover.class_at(CoverFace::Top)), (0.035, 0.03, Some("XC4")));
        let short = |app: &App| app.dutch_covers(&e(app)).iter().map(|(face, _, asked, short)| (*face, asked.structural_class, asked.nominal, *short)).collect::<Vec<_>>();
        assert_eq!(short(&app), [(CoverFace::Top, 4, 35.0, false)]);
        // made for 100 years it asks more, and the face is told to be short of it
        let rules = app.document.bar_rules();
        let _ = app.update(Message::BarRules(Detailing { life: 100.0, ..rules }));
        assert_eq!(short(&app), [(CoverFace::Top, 6, 45.0, true)]);
        app.select_modelled(slab);
        let _ = app.update(Message::CoverByClass);
        assert!(e(&app).covers().top == 0.045 && !short(&app)[0].3);
        // the conditions are kept with the project
        assert!(serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap().contains(r#""life":100.0"#));
        // stronger concrete of the slab itself asks a class less
        let mut strong = e(&app);
        strong.grade = Some("C40/50".into());
        app.modeller.model.replace(strong).unwrap();
        assert_eq!(short(&app), [(CoverFace::Top, 5, 40.0, false)]);
        // a cover typed for the tool gives a face no class; without the extension a class is not used
        let _ = app.update(Message::CoverDepth("50".into()));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        assert!(e(&app).covers().top == 0.05 && e(&app).covers().classes.is_empty());
        app.modeller.netherlands = false;
        let _ = app.update(Message::CoverClass("XC4".into()));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        assert!(e(&app).covers().top == 0.05 && e(&app).covers().classes.is_empty());
    }

    #[test]
    fn after_the_first_click_the_preview_runs_to_the_cursor() {
        let (mut app, _, _) = model();
        let ink = iced::Color::BLACK;
        // no preview before a click, nor for the tool that takes one click
        let _ = app.update(Message::RebarTool(RebarTool::Stirrups));
        hover(&mut app, DVec3::new(1.0, 0.0, 3.25));
        assert!(app.rebar_overlay(ink).is_none() && app.placing_overlay(ink).is_none());
        // a stretch of stirrups: a ring for each, and beside the cursor how many and where
        click(&mut app, DVec3::new(0.5, 0.0, 3.25));
        assert!(app.rebar_overlay(ink).is_none(), "the cursor has not moved yet");
        hover(&mut app, DVec3::new(1.5, 0.0, 3.25));
        let overlay = app.placing_overlay(ink).unwrap();
        assert_eq!(overlay.readout.as_deref(), Some("11 × Ø8-100 · x = 500-1500"));
        assert!(overlay.faces.len() == 11 && overlay.faces.iter().all(|f| f[0].len() == 4), "{}", overlay.faces.len());
        assert!((overlay.points[0].x - 0.5).abs() < 1e-6 && (overlay.cursor.x - 1.5).abs() < 1e-6);
        // Esc drops the first click and its preview
        let _ = app.update(Message::Escape);
        assert!(app.rebar_overlay(ink).is_none() && app.modeller.rebar_at.is_none());
        // a line of hairpins in the slab: the line, and three lines for every hairpin
        let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
        click(&mut app, DVec3::new(1.0, 2.0, 0.0));
        hover(&mut app, DVec3::new(4.0, 2.0, 0.0));
        let overlay = app.placing_overlay(ink).unwrap();
        assert_eq!(overlay.readout.as_deref(), Some("20 × Ø8-150 · 3000 mm"));
        assert_eq!(overlay.faces.len(), 1 + 3 * 20);
        // the second click draws it, and the preview is gone
        click(&mut app, DVec3::new(4.0, 2.0, 0.0));
        assert!(app.rebar_overlay(ink).is_none() && app.modeller.rebar_at.is_none());
    }

    #[test]
    fn two_clicks_on_a_beam_draw_stirrups_or_bars_over_a_stretch() {
        let (mut app, beam, _) = model();
        let _ = app.update(Message::RebarTool(RebarTool::Stirrups));
        click(&mut app, DVec3::new(0.0, 0.0, 3.25));
        // the beam had no reinforcement: it gets its usual one, and the stretch starts
        assert!(app.modeller.model.get(beam).unwrap().reinforcement.is_some() && app.modeller.rebar_on == Some(beam));
        click(&mut app, DVec3::new(1.5, 0.0, 3.25));
        let e = app.modeller.model.get(beam).unwrap().clone();
        let [Extra::Stirrups { from, to, diameter, spacing, .. }] = e.extras[..] else { panic!("{:?}", e.extras) };
        assert!(from.abs() < 1e-9 && (to - 1.5).abs() < 1e-9 && diameter == 0.008 && spacing == 0.1, "{from} {to}");
        assert!(app.modeller.rebar_tool == Some(RebarTool::Stirrups) && app.modeller.rebar_on.is_none(), "the tool stays on for the next");
        // bars over the middle
        let _ = app.update(Message::RebarTool(RebarTool::Bars));
        click(&mut app, DVec3::new(4.0, 0.0, 3.25));
        click(&mut app, DVec3::new(2.0, 0.0, 3.25));
        let e = app.modeller.model.get(beam).unwrap().clone();
        assert_eq!(e.extras[1], Extra::Bars { from: 2.0, to: 4.0, count: 2, diameter: 0.016, top: false, sort: None });
        // the schedule lists them: the usual stirrups past the stretch, the stretch, the bars
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
        let cells: Vec<Vec<String>> = listed.rows.iter().map(|r| r.cells[1..5].iter().map(|c| c.clone().unwrap_or_default()).collect()).collect();
        assert_eq!(cells[2..], [["3", "stirrup", "8", "30"], ["4", "stirrups", "8", "15"], ["5", "additional bars", "16", "2"]]);
        // its sizes are typed in the properties; what does not fit is refused and told
        app.select_modelled(beam);
        app.type_element_field(ElementField::ExtraAmount(0), "0,075".into());
        app.type_element_field(ElementField::ExtraAmount(1), "9".into());
        let e = app.modeller.model.get(beam).unwrap().clone();
        assert!(matches!(e.extras[0], Extra::Stirrups { spacing, .. } if spacing == 0.075) && matches!(e.extras[1], Extra::Bars { count: 2, .. }));
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::BarsDoNotFit));
        // on top, and taken away again
        let _ = app.update(Message::ExtraForm(1));
        assert!(matches!(app.modeller.model.get(beam).unwrap().extras[1], Extra::Bars { top: true, .. }));
        let _ = app.update(Message::ExtraRemove(0));
        assert_eq!(app.modeller.model.get(beam).unwrap().extras.len(), 1);
        // Esc drops the first click, then lets the tool go
        click(&mut app, DVec3::new(1.0, 0.0, 3.25));
        assert!(app.modeller.rebar_on.is_some());
        let _ = app.update(Message::Escape);
        assert!(app.modeller.rebar_on.is_none() && app.modeller.rebar_tool.is_some());
        let _ = app.update(Message::Escape);
        assert!(app.modeller.rebar_tool.is_none());
    }

    #[test]
    fn two_clicks_on_a_slab_draw_a_line_with_hairpins_shown_in_its_drawing() {
        let (mut app, _, slab) = model();
        let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
        // along its first edge, a little inside it
        click(&mut app, DVec3::new(1.5, 2.0, 0.0));
        click(&mut app, DVec3::new(4.5, 2.0, 0.0));
        let e = app.modeller.model.get(slab).unwrap().clone();
        assert!(e.nets.is_some(), "the slab gets its nets first");
        let [Extra::Line { a, b, diameter, spacing, length, form, .. }] = e.extras[..] else { panic!("{:?} {:?}", e.extras, app.modeller.refusal) };
        assert!((a - DVec2::new(1.5, 0.0)).length() < 0.02 && (b - DVec2::new(4.5, 0.0)).length() < 0.02, "{a} {b}");
        assert_eq!((diameter, spacing, length, form), (0.008, 0.15, 0.6, LineForm::Hairpin));
        // 2.94 of line takes 20 hairpins: a row of the schedule, and in the model three rods each
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
        let last: Vec<String> = listed.rows.last().unwrap().cells[1..9].iter().map(|c| c.clone().unwrap_or_default()).collect();
        assert_eq!(last, ["5", "hairpins", "8", "20", "hairpin", "600", "146", "1321"]);
        // the drawing names them at the line
        app.select_modelled(slab);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let view = app.document.plans().iter().find(|v| v.name.starts_with("Reinforcement drawing")).expect("the drawing");
        assert!(view.notes.iter().any(|n| n.text == "(5) hairpins Ø8-150"), "{:?}", view.notes.iter().map(|n| &n.text).collect::<Vec<_>>());
        // made straight bars on top with the button, longer, and listed so
        app.select_modelled(slab);
        let _ = app.update(Message::ExtraForm(0));
        app.type_element_field(ElementField::ExtraLength(0), "1,2".into());
        assert!(matches!(app.modeller.model.get(slab).unwrap().extras[0], Extra::Line { form: LineForm::Top, length, .. } if length == 1.2));
        // the stirrups tool draws nothing in a slab
        let _ = app.update(Message::RebarTool(RebarTool::Stirrups));
        click(&mut app, DVec3::new(3.0, 4.0, 0.0));
        assert!(app.modeller.rebar_on.is_none());
    }

    #[test]
    fn a_line_with_hairpins_starts_and_ends_on_the_very_points_given() {
        let (mut app, _, slab) = model();
        app.modeller.in_modeller = true;
        app.annotates = true;
        // the tool with its points in metres: taken as given, no snap and no rounding
        let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
        assert_eq!(app.place_model_point(1.503, 2.104, None, None).unwrap()["started"], true);
        assert_eq!(app.place_model_point(4.507, 2.104, None, None).unwrap()["extras"], 1);
        // on the very corner of the slab, where nothing is hit on the screen
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) = app.modeller.model.get(slab).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        let (from, to) = (outline[3], outline[0]);
        let _ = app.update(Message::Escape);
        let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
        app.select_modelled(slab);
        if app.modeller.rebar_tool.is_none() {
            let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
        }
        assert_eq!(app.place_model_point(from.x, from.y, None, None).unwrap()["started"], true);
        assert_eq!(app.place_model_point(to.x, to.y, None, None).unwrap()["extras"], 2);
        let Extra::Line { a, b, .. } = app.modeller.model.get(slab).unwrap().extras[0] else { panic!() };
        assert!((a - DVec2::new(1.503, 0.104)).length() < 1e-6 && (b - DVec2::new(4.507, 0.104)).length() < 1e-6, "{a} {b}");
    }

    #[test]
    fn beams_are_tied_to_the_slab_over_them_with_one_button_in_one_step() {
        use bim_core::{LinearDef, ProfileDef};
        let (mut app, _, slab) = model();
        let Shape::Planar(def) = app.modeller.model.get(slab).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        let PlanarForm::Slab { top, .. } = def.form else { panic!() };
        let foot = top - def.total_thickness();
        let mut beam = |y: f64, z: f64| {
            let shape = Shape::Linear(LinearDef { start: DVec3::new(1.0, y, z), end: DVec3::new(5.0, y, z), profile: ProfileDef::Rectangle { width: 0.4, height: 0.6 }, roll: 0.0, role: Default::default() });
            let id = app.add_element("Beam", None, shape).unwrap();
            app.select_modelled(id);
            let _ = app.update(Message::Reinforce(true));
            id
        };
        // one under the slab, one a metre lower
        let (under, low) = (beam(3.0, foot - 0.3), beam(4.0, foot - 1.3));
        app.keep_model_history();
        let before = app.modeller.model.len();
        app.select_modelled(low);
        let _ = app.update(Message::TieToSlab);
        assert_eq!(app.modeller.model.len(), before, "no slab lies on it");
        app.select_modelled(under);
        let _ = app.update(Message::TieToSlab);
        let ties: Vec<_> = app.modeller.model.iter().filter(|e| e.hairpin_leg() == Some(0.45)).cloned().collect();
        assert_eq!((ties.len(), app.modeller.model.len()), (8, before + 8), "one per half metre");
        for t in &ties {
            let Shape::Linear(l) = t.shape_in_project(&app.modeller.model.grid) else { panic!() };
            assert!((l.start.distance(l.end) - 0.22).abs() < 1e-9 && l.start.z < top - 0.03 && l.start.z > foot);
        }
        // a second press adds none; one undo takes them all away
        let _ = app.update(Message::TieToSlab);
        assert_eq!(app.modeller.model.len(), before + 8);
        app.keep_model_history();
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.len(), before);
    }

    #[test]
    fn starter_bars_and_head_hairpins_given_to_a_wall_are_one_undo_step_each() {
        let (mut app, _, slab) = model();
        // a wall along the first edge of the slab, standing on it
        let level = app.work_plane().2;
        let wall = PlanarForm::Wall { start: DVec2::new(0.0, 2.0), end: DVec2::new(6.0, 2.0), base: 0.0, height: 3.0 };
        let wall = app.add_element("Wall", level, Shape::Planar(PlanarDef { form: wall, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        // the wall itself is a step of its own, before the starters
        let _ = app.update(Message::Escape);
        app.select_modelled(wall);
        let _ = app.update(Message::AddStarters);
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let e = app.modeller.model.get(wall).unwrap().clone();
        // the wall gets its usual nets first; the slab leg points into the slab, to the left of the wall
        assert!(e.nets.is_some());
        assert_eq!(e.extras, [Extra::Starters { diameter: 0.008, spacing: 0.1, up: 0.9, into: 0.8, left: true, floor: 0, sort: None }]);
        // they are listed with the bars of the wall: 60 of 1700, and rods stand in the model
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
        let last: Vec<String> = listed.rows.last().unwrap().cells[1..9].iter().map(|c| c.clone().unwrap_or_default()).collect();
        assert_eq!(last, ["5", "starters", "8", "60", "starter", "900", "800", "1691"]);
        // one undo takes the starters and the nets given with them away together
        let _ = app.update(Message::Undo);
        app.select_modelled(wall);
        let e = app.modeller.model.get(wall).unwrap();
        assert!(e.extras.is_empty() && e.nets.is_none());
        let _ = app.update(Message::Redo);
        app.select_modelled(wall);
        assert_eq!(app.modeller.model.get(wall).unwrap().extras.len(), 1);
        // hairpins over its head, a step of their own
        let _ = app.update(Message::AddHeadHairpins);
        assert!(matches!(app.modeller.model.get(wall).unwrap().extras[..], [Extra::Starters { .. }, Extra::HeadHairpins { diameter, spacing, leg, sort: None }] if diameter == 0.008 && spacing == 0.1 && leg == 0.3));
        let _ = app.update(Message::Undo);
        app.select_modelled(wall);
        assert_eq!(app.modeller.model.get(wall).unwrap().extras.len(), 1);
        let _ = app.update(Message::Redo);
        app.select_modelled(wall);
        // their sizes are typed in the properties, one step each, and the starters point the other way
        app.type_element_field(ElementField::ExtraLength(0), "1".into());
        app.type_element_field(ElementField::ExtraInto(0), "0,6".into());
        assert!(matches!(app.modeller.model.get(wall).unwrap().extras[0], Extra::Starters { up, into, .. } if up == 1.0 && into == 0.6));
        let _ = app.update(Message::ExtraForm(0));
        assert!(matches!(app.modeller.model.get(wall).unwrap().extras[0], Extra::Starters { left: false, .. }));
        // taken away, one step, and back
        let _ = app.update(Message::ExtraRemove(0));
        assert!(matches!(app.modeller.model.get(wall).unwrap().extras[..], [Extra::HeadHairpins { .. }]));
        let _ = app.update(Message::Undo);
        app.select_modelled(wall);
        assert!(matches!(app.modeller.model.get(wall).unwrap().extras[0], Extra::Starters { left: false, .. }));
        // a slab is no wall: it gets none
        app.select_modelled(slab);
        let _ = app.update(Message::AddStarters);
        assert!(app.modeller.model.get(slab).unwrap().extras.is_empty());
    }

    #[test]
    fn starters_go_into_each_floor_a_wall_meets_also_one_that_ends_against_it() {
        let mut app = App::default();
        app.new_model("Level 0");
        let floor = |y0: f64, y1: f64, top: f64| {
            let outline = [(0.0, y0), (6.0, y0), (6.0, y1), (0.0, y1)].map(|(x, y)| DVec2::new(x, y)).to_vec();
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None })
        };
        // a wall on the lowest floor, and a higher one that ends against its left face
        app.add_element("Lowest", None, floor(-1.0, 4.0, 0.0)).unwrap();
        let high = app.add_element("High", None, floor(0.1, 4.0, 1.5)).unwrap();
        let wall = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 };
        let wall = app.add_element("Wall", None, Shape::Planar(PlanarDef { form: wall, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        app.select_modelled(wall);
        let _ = app.update(Message::AddStarters);
        let _ = app.update(Message::AddStarters);
        let of = |app: &App| app.modeller.model.get(wall).unwrap().extras.iter().map(|x| if let Extra::Starters { floor, left, .. } = x { (*floor, *left) } else { panic!() }).collect::<Vec<_>>();
        assert_eq!(of(&app), [(0, true), (1, true)], "{:?}", app.modeller.refusal);
        // the lying legs of the second lie in the high floor, its other legs in the wall above it
        let legs = |app: &App| {
            let e = app.modeller.model.get(wall).unwrap();
            let Shape::Planar(def) = &e.shape else { panic!() };
            let bars = e.nets.unwrap().bent(def, &[], &e.extras, &app.modeller.model.footings_of(e), &e.covers()).unwrap();
            bars.into_iter().filter(|b| b.extra == 1).map(|b| b.path).collect::<Vec<_>>()
        };
        for path in legs(&app) {
            assert!((1.25..1.5).contains(&path[1].y) && path[1].y == path[2].y && path[2].x > 0.1, "{path:?}");
            assert!(path[0].x.abs() < 0.1 && (path[0].y - path[1].y - 0.9).abs() < 1e-9, "{path:?}");
        }
        assert!(!legs(&app).is_empty());
        // the floor moved: they go with it
        app.transform_elements(&[high], &suite_modeller::transform::Map::Shift(DVec3::new(0.0, 0.0, 0.3)), false);
        assert!(legs(&app).iter().all(|p| (1.55..1.8).contains(&p[1].y)));
        // the button goes on to the next floor; the high one lies on one side only
        app.select_modelled(wall);
        let _ = app.update(Message::ExtraForm(1));
        assert_eq!(of(&app)[1], (0, true));
        let _ = app.update(Message::ExtraForm(1));
        assert_eq!(of(&app)[1], (0, false));
        let _ = app.update(Message::ExtraForm(1));
        assert_eq!(of(&app)[1], (1, true));
        // a wall that meets no floor there any more keeps them, in the first
        app.select_modelled(high);
        let _ = app.update(Message::DeletePicked);
        assert!(legs(&app).iter().all(|p| p[1].y < 0.0));
    }

    #[test]
    fn a_plan_shows_the_bars_it_cuts_once_that_is_switched_on() {
        use crate::drawing::view_look::Field;
        let (mut app, _, _) = model();
        let level = app.work_plane().2;
        let wall = PlanarForm::Wall { start: DVec2::new(0.0, 2.0), end: DVec2::new(6.0, 2.0), base: 0.0, height: 3.0 };
        let wall = app.add_element("Wall", level, Shape::Planar(PlanarDef { form: wall, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        let _ = app.update(Message::Escape);
        app.select_modelled(wall);
        let _ = app.update(Message::AddStarters);
        // a structural plan cut just above the floor, through the legs that stand in the wall
        let path = app.document.levels()[0].path.clone();
        let plan = app.document.add_plan_of(&path, crate::document::PlanKind::Structural, "Bars").unwrap();
        app.document.set_cut(&plan, 0.3);
        app.keep_model_history();
        app.cut_view(&plan);
        assert!(app.cuts[&*plan].rounds.is_empty(), "a plan shows no bars unless it is asked to");
        let _ = app.update(Message::ViewLook(plan.as_str().into(), Field::Bars(false), "on".into()));
        app.cut_view(&plan);
        let rounds = app.cuts[&*plan].rounds.clone();
        assert!(rounds.len() > 20, "{}", rounds.len());
        assert!(rounds.iter().all(|r| (0.0..=6.0).contains(&r.at[0]) && (1.9..=2.1).contains(&r.at[1])), "in the wall: {:?}", rounds[0]);
        // one step to undo
        let _ = app.update(Message::Undo);
        app.cut_view(&plan);
        assert!(app.cuts[&*plan].rounds.is_empty());
    }
}

pub mod shape_handles {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::shape_handles::*;
    use suite_modeller::edit::{edit_points};
    use crate::app::App;
    use bim_core::element::PlanarForm;
    use bim_core::{ElementId, PlanarDef, Shape};
    use glam::DVec3;
    use iced::Color;

    use super::modeller_lib::modelling;


    use suite_modeller::edit::EditEvent;

    use crate::app::Message;

    use glam::{DVec2, Vec3};

    /// A wall 4 m long and 3 m high on the ground, selected, seen from the front and above.
    pub fn wall_selected() -> (App, ElementId) {
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        // placing it is a step of its own, as it is when a tool places it
        app.keep_model_history();
        app.select_modelled(id);
        (app, id)
    }

    pub fn height_of(app: &App, id: ElementId) -> f64 {
        stands(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap().1
    }

    /// Drags the top grip to scene height `z` (above the wall's middle) and lets go.
    pub fn drag_top(app: &mut App, z: f64) {
        let (sx, sy) = app.on_screen(DVec3::new(2.0, 0.0, z), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Press { index: TOP_GRIP, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    }

    #[test]
    fn the_foot_grip_moves_the_base_and_leaves_the_top_where_it_is() {
        use suite_modeller::shape_handles::BASE_GRIP;
        let (mut app, id) = wall_selected();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let stands_now = |app: &App| stands(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap();
        assert_eq!(stands_now(&app), (0.0, 3.0));
        // the foot dragged up to 0.5 m: the base is there, the top still at 3 m
        let (sx, sy) = app.on_screen(DVec3::new(2.0, 0.0, 0.5), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Press { index: BASE_GRIP, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let (base, height) = stands_now(&app);
        assert!((base - 0.5).abs() < 1e-9 && (height - 2.5).abs() < 1e-9, "{base} {height}");
        let (ends, _) = edit_points(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid));
        assert!((ends[0].truncate() - glam::DVec2::ZERO).length() < 1e-9 && (ends[1].truncate() - glam::DVec2::new(4.0, 0.0)).length() < 1e-9);
        // one step takes it back
        let _ = app.update(Message::Undo);
        assert_eq!(stands_now(&app), (0.0, 3.0));
    }

    #[test]
    fn the_top_grip_shows_where_it_stands_apart_and_drags_the_height() {
        let (mut app, id) = wall_selected();
        // from straight above the top lies on the middle: three grips
        assert_eq!(app.grip_overlay(Color::BLACK, Color::WHITE).unwrap().points.len(), 3);
        // from the front: the middle at half the height, one at the middle of the top, one at the foot
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let grips = app.grip_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert_eq!(grips.points.len(), 5);
        assert_eq!(grips.points[2], Vec3::new(2.0, 0.0, 1.5));
        assert_eq!(grips.points[TOP_GRIP], Vec3::new(2.0, 0.0, 3.0));
        assert_eq!(grips.points[suite_modeller::shape_handles::BASE_GRIP], Vec3::new(2.0, 0.0, 0.0));
        // dragged up to 3.5 m: the wall is that high, its base and its ends as they were
        drag_top(&mut app, 3.5);
        assert!((height_of(&app, id) - 3.5).abs() < 1e-9, "{}", height_of(&app, id));
        let (ends, _) = edit_points(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid));
        assert_eq!((ends[0], ends[1]), (DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
        assert!(app.modeller.edit.is_none());
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
        // one step to take back
        let _ = app.update(Message::Undo);
        assert!((height_of(&app, id) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_top_near_a_level_goes_to_it_and_a_height_refused_changes_nothing() {
        let (mut app, id) = wall_selected();
        let _ = app.document.add_level("Level 1", 2.8);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        // 2.76 m is within reach of the level at 2.8 m
        drag_top(&mut app, 2.76);
        assert!((height_of(&app, id) - 2.8).abs() < 1e-9, "{}", height_of(&app, id));
        // below its own base: refused, the wall as it was
        drag_top(&mut app, -1.0);
        assert!((height_of(&app, id) - 2.8).abs() < 1e-9);
        assert!(app.modeller.refusal.is_some());
        assert!(app.modeller.edit.is_none());
    }

    #[test]
    fn the_top_grip_takes_the_level_it_is_dropped_on_and_frees_the_top_elsewhere() {
        let (mut app, id) = wall_selected();
        let _ = app.document.add_level("Level 1", 2.8);
        let first = app.document.levels()[1].path.clone();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        // dropped near Level 1: the top reaches that level, and follows it
        drag_top(&mut app, 2.76);
        assert_eq!(app.modeller.model.get(id).unwrap().top, Some(bim_core::Top { level: first.clone(), offset: 0.0 }));
        app.set_level(&first, "Level 1", 3.1).unwrap();
        assert!((height_of(&app, id) - 3.1).abs() < 1e-9);
        // dropped away from any level: a height of its own
        app.select_modelled(id);
        drag_top(&mut app, 3.5);
        assert_eq!(app.modeller.model.get(id).unwrap().top, None);
        assert!((height_of(&app, id) - 3.5).abs() < 1e-9);
        // which a level's move then leaves alone
        app.set_level(&first, "Level 1", 3.2).unwrap();
        assert!((height_of(&app, id) - 3.5).abs() < 1e-9);
    }

    #[test]
    fn base_drag_keeps_top_constraint_and_is_undoable() {
        let (mut app, id) = wall_selected();
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let _ = app.document.add_level("Upper", 3.2);
        drag_top(&mut app, 3.2);
        let constraint = app.modeller.model.get(id).unwrap().top.clone();
        let p = app.handles_shown().unwrap()[BASE_GRIP].unwrap();
        assert_eq!(app.drag_handle(p, (p.0, p.1 + 6.0)), Some(BASE_GRIP));
        let e = app.modeller.model.get(id).unwrap();
        let (base, height) = stands(&e.shape_in_project(&app.modeller.model.grid)).unwrap();
        assert!((base + 0.6).abs() < 1e-6 && (base + height - 3.2).abs() < 1e-6);
        assert!(constraint.is_some());
        assert_eq!(e.top, constraint);
        let _ = app.update(Message::Undo);
        assert!((height_of(&app, id) - 3.2).abs() < 1e-6);
    }
}

pub mod sketch {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::sketch::*;
    use suite_modeller::edit::{EditEvent};
    use crate::app::App;
    use bim_core::element::{bowed, PlanarForm};
    use bim_core::{ElementId, PlanarDef, Shape};
    use glam::{DVec2, DVec3};
    use iced::Color;
    use openaec_ui::Language;
    use std::f64::consts::{PI};

    use super::modeller_lib::modelling;


    use crate::app::Message;

    use crate::viewport::Navigate;

    pub fn seg(a: (f64, f64), b: (f64, f64)) -> Segment {
        Segment::line(DVec2::new(a.0, a.1), DVec2::new(b.0, b.1))
    }

    pub fn near(a: &[Segment], b: &[Segment]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(s, o)| s.a.distance(o.a) < 1e-9 && s.b.distance(o.b) < 1e-9 && (s.bulge - o.bulge).abs() < 1e-9)
    }

    /// A floor 4 × 3 m with its top at 0, selected.
    pub fn floor() -> (App, ElementId) {
        let mut app = modelling();
        let outline = vec![DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];
        let shape = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None });
        let id = app.add_element("Floor", None, shape).unwrap();
        app.keep_model_history();
        app.select_modelled(id);
        (app, id)
    }

    /// A click on the point of the sketch's plane (the ground when no sketch is open) under (x, y).
    pub fn click(app: &mut App, x: f64, y: f64) {
        let z = app.modeller.sketch.as_ref().filter(|s| s.face.is_none()).map_or(0.0, |s| s.top);
        let (sx, sy) = app.on_screen(DVec3::new(x, y, z), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    /// The letters typed in the sketch, one after the other: a tool is two (LI, TR ...).
    pub fn type_keys(app: &mut App, keys: &str) {
        for c in keys.chars() {
            let _ = app.update(Message::EditKey(c));
        }
    }

    /// The outline, the openings and the bulges of floor `id`.
    pub fn slab_of(app: &App, id: ElementId) -> (Vec<DVec2>, Vec<Vec<DVec2>>, Vec<f64>) {
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        (outline, holes, bulges)
    }

    /// A new project with the Slab tool chosen as from the ribbon: the sketch of a new floor.
    pub fn new_floor() -> App {
        let mut app = modelling();
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Slab, "Slab"))));
        app
    }

    pub fn slabs(app: &App) -> Vec<ElementId> {
        app.modeller.model.iter().filter(|e| e.class() == "IfcSlab").map(|e| e.id).collect()
    }

    pub fn stairs(app: &App) -> Vec<ElementId> {
        app.modeller.model.iter().filter(|e| e.class() == "IfcStair").map(|e| e.id).collect()
    }

    pub fn stair_of(app: &App, id: ElementId) -> (f64, f64, usize, bim_core::StairShape) {
        let Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, height, risers, shape, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        (base, height, risers, shape)
    }

    pub fn roofs(app: &App) -> Vec<(f64, Option<bim_core::Slope>)> {
        let grid = app.modeller.model.grid;
        let area = |ring: &[DVec2]| (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>().abs() / 2.0;
        app.modeller
            .model
            .iter()
            .filter(|e| e.class() == "IfcRoof")
            .filter_map(|e| match e.shape_in_project(&grid) {
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, slope, .. }, .. }) => Some(((area(&outline) * 1e6).round() / 1e6, slope)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn tab_from_rotate_picks_the_floor_edge_on_mouse_down() {
        use iced::{mouse, Point, Rectangle, Size};
        use iced::widget::canvas::Program;
        let (mut app, _) = floor();
        let _ = app.update(Message::Transform(suite_modeller::transform::TransformKind::Rotate));
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.transform.is_none());
        let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
        let (x, y) = app.on_screen(DVec3::new(2.0, 0.0, 0.0), 1000.0, 800.0).unwrap();
        let action = overlay.update(&mut Default::default(), &iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Rectangle::new(Point::ORIGIN, Size::new(1000.0, 800.0)), mouse::Cursor::Available(Point::new(x, y))).unwrap();
        let _ = app.update(action.into_inner().0.unwrap());
        assert_eq!(app.modeller.sketch.as_ref().unwrap().picked, Some(0));
        assert_eq!(app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap().selected_sketch_line.unwrap().len(), 2);
    }

    #[test]
    fn co_copies_the_selected_floor_edge_from_the_clicked_base_point() {
        use crate::product::Product;
        use crate::shell::{Msg, Studio};
        use iced::keyboard::{Key, Modifiers};
        use openaec_ui::keyboard::KeyPress;
        let (app, floor) = floor();
        let mut studio = Studio::new(app);
        studio.set_product(Product::Modeller);
        studio.app.select_modelled(floor);
        let co = |studio: &mut Studio| {
            for key in ["c", "o"] {
                let _ = studio.update(Msg::Key(KeyPress { key: Key::Character(key.into()), modifiers: Modifiers::empty() }));
            }
        };
        studio.app.modeller.cursor3d.fresh = true;
        co(&mut studio);
        let copy = studio.app.modeller.transform.as_ref().unwrap();
        assert_eq!(copy.kind, suite_modeller::transform::TransformKind::Copy);
        assert!(copy.points.is_empty());
        let _ = studio.update(Msg::App(Message::Escape));
        let _ = studio.update(Msg::App(Message::EditMode));
        click(&mut studio.app, 2.0, 0.0);
        let original = studio.app.modeller.sketch.as_ref().unwrap().segments[0];
        studio.app.camera.ortho = false;
        co(&mut studio);
        assert!(!studio.app.camera.ortho);
        click(&mut studio.app, 10.0, 10.0);
        click(&mut studio.app, 12.0, 13.0);
        let sketch = studio.app.modeller.sketch.as_ref().unwrap();
        assert_eq!(sketch.segments.len(), 5);
        assert_eq!(sketch.segments[0], original);
        let copy = sketch.segments[4];
        assert!(copy.a.distance(original.a + DVec2::new(2.0, 3.0)) < MEET);
        assert!(copy.b.distance(original.b + DVec2::new(2.0, 3.0)) < MEET);
    }

    #[test]
    fn shift_holds_a_line_of_the_sketch_straight_on_from_its_last_point() {
        let (mut app, _) = floor();
        let _ = app.update(Message::EditMode);
        let lines = |app: &App| app.modeller.sketch.as_ref().unwrap().segments.len();
        let before = lines(&app);
        type_keys(&mut app, "li");
        // without Shift a line goes where it is clicked, askew as it may be
        click(&mut app, 1.0, 1.0);
        click(&mut app, 3.0, 1.4);
        let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
        assert!(lines(&app) == before + 1 && (s.b - glam::DVec2::new(3.0, 1.4)).length() < 1e-9, "{s:?}");
        // with Shift held the next one runs level from there, as far as the cursor is along it,
        // and the one after it plumb
        let _ = app.update(Message::Modifiers(iced::keyboard::Modifiers::SHIFT));
        click(&mut app, 5.0, 1.9);
        let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
        assert!((s.a - glam::DVec2::new(3.0, 1.4)).length() < 1e-9 && (s.b - glam::DVec2::new(5.0, 1.4)).length() < 1e-9, "{s:?}");
        click(&mut app, 5.6, 5.0);
        let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
        assert!(lines(&app) == before + 3 && (s.b - glam::DVec2::new(5.0, 5.0)).length() < 1e-9, "{s:?}");
        // released, it is free again
        let _ = app.update(Message::Modifiers(iced::keyboard::Modifiers::empty()));
        click(&mut app, 8.0, 6.5);
        let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
        assert!(lines(&app) == before + 4 && (s.b - glam::DVec2::new(8.0, 6.5)).length() < 1e-9, "{s:?}");
    }

    #[test]
    fn a_line_of_the_sketch_drawn_nearly_straight_runs_straight_and_closes_square() {
        let mut app = new_floor();
        // an outline clicked by hand: each corner a little off the line from the one before
        click(&mut app, 1.0, 1.0);
        click(&mut app, 6.0, 1.07);
        click(&mut app, 6.06, 4.0);
        // back to above the first point, a little off level and a little past it: level, and
        // plumb above the first point
        click(&mut app, 1.04, 4.05);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        let points: Vec<DVec2> = sketch.segments.iter().map(|s| s.b).collect();
        let want = [DVec2::new(6.0, 1.0), DVec2::new(6.0, 4.0), DVec2::new(1.0, 4.0)];
        assert_eq!(points.len(), 3);
        for (p, w) in points.iter().zip(want) {
            assert!(p.distance(w) < 1e-9, "{p} for {w}: {points:?}");
        }
        // a line that is meant askew stays askew
        click(&mut app, 3.0, 6.0);
        let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
        assert!(s.b.distance(DVec2::new(3.0, 6.0)) < 1e-9, "{s:?}");
        // and with Ortho off a line goes where it is clicked
        app.modeller.snaps.toggle(suite_modeller::snaps::Snap::Ortho);
        click(&mut app, 7.0, 6.05);
        let s = *app.modeller.sketch.as_ref().unwrap().segments.last().unwrap();
        assert!(s.b.distance(DVec2::new(7.0, 6.05)) < 1e-9, "{s:?}");
    }

    #[test]
    fn a_rectangle_drawn_on_a_floor_and_trimmed_becomes_its_outline() {
        let (mut app, id) = floor();
        let _ = app.update(Message::EditMode);
        assert_eq!(app.modeller.sketch.as_ref().map(|s| s.segments.len()), Some(4), "Tab opens the sketch");
        assert!(app.modeller.edit.is_none());
        // a rectangle over the east side: from (3, 1) to (6, 2)
        type_keys(&mut app, "rc");
        click(&mut app, 3.0, 1.0);
        click(&mut app, 6.0, 2.0);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 8);
        // as it is, the two loops cross: the kernel makes no floor of them, the sketch stays
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_some() && app.modeller.refusal.is_some());
        // trim what lies inside: the rectangle's west side with its two stubs, and the floor's
        // east side between them
        type_keys(&mut app, "tr");
        click(&mut app, 3.0, 1.5);
        click(&mut app, 3.5, 1.0);
        click(&mut app, 3.5, 2.0);
        click(&mut app, 4.0, 1.5);
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.sketch.as_ref().map(|s| (s.error, s.segments.clone())));
        let (outline, holes, bulges) = slab_of(&app, id);
        assert_eq!((outline.len(), holes.len(), bulges.len()), (8, 0, 0), "{outline:?}");
        assert!((area2(&outline) - 2.0 * (12.0 + 2.0)).abs() < 1e-9, "the floor and the part of the rectangle outside it");
        assert_eq!(app.selected_modelled(), vec![id]);
        // one step to take back
        let _ = app.update(Message::Undo);
        assert_eq!(slab_of(&app, id).0.len(), 4);
    }

    #[test]
    fn a_loop_inside_the_outline_is_an_opening_and_opens_again_as_lines() {
        let (mut app, id) = floor();
        let _ = app.update(Message::EditMode);
        type_keys(&mut app, "rc");
        click(&mut app, 1.0, 1.0);
        click(&mut app, 2.0, 2.0);
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
        let (outline, holes, _) = slab_of(&app, id);
        assert_eq!((outline.len(), holes.len()), (4, 1));
        assert!((area2(&holes[0]) - 2.0).abs() < 1e-9);
        // opened again the opening's sides are lines too; removed, the floor is whole again
        app.select_modelled(id);
        let _ = app.update(Message::EditMode);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 8);
        for _ in 0..4 {
            if let Some(sketch) = app.modeller.sketch.as_mut() {
                sketch.picked = Some(4);
            }
            let _ = app.update(Message::DeletePicked);
        }
        let _ = app.update(Message::EditMode);
        assert_eq!(slab_of(&app, id).1.len(), 0);
        // an opening outside the outline is refused
        app.select_modelled(id);
        let _ = app.update(Message::EditMode);
        type_keys(&mut app, "rc");
        click(&mut app, 6.0, 1.0);
        click(&mut app, 7.0, 2.0);
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_some() && app.modeller.refusal.is_some());
    }

    #[test]
    fn a_side_drawn_as_an_arc_is_kept_as_an_arc() {
        let (mut app, id) = floor();
        let _ = app.update(Message::EditMode);
        // the east side goes, an arc from corner to corner through (5, 1.5) takes its place
        click(&mut app, 4.0, 1.5);
        let _ = app.update(Message::DeletePicked);
        type_keys(&mut app, "ar");
        click(&mut app, 4.0, 0.0);
        click(&mut app, 4.0, 3.0);
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.second.is_some()));
        click(&mut app, 5.0, 1.5);
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
        let (outline, _, bulges) = slab_of(&app, id);
        assert_eq!(outline.len(), 4);
        assert_eq!(bulges.iter().filter(|b| **b != 0.0).count(), 1, "{bulges:?}");
        // it bows outward: the floor is larger than its four corners
        let ring = bowed(&outline, &bulges);
        assert!(ring.iter().any(|p| p.distance(DVec2::new(5.0, 1.5)) < 1e-6), "{ring:?}");
        assert!(area2(&ring) > 2.0 * 13.5);
        // opened again the arc is still one line
        app.select_modelled(id);
        let _ = app.update(Message::EditMode);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert_eq!((sketch.segments.len(), sketch.segments.iter().filter(|s| s.bulge != 0.0).count()), (4, 1));
    }

    #[test]
    fn esc_leaves_the_sketch_with_the_floor_unchanged_and_a_gap_is_told() {
        let (mut app, id) = floor();
        let _ = app.update(Message::EditMode);
        // a line picked and removed: the outline has a gap, Tab says so and the sketch stays
        click(&mut app, 2.0, 0.0);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().picked, Some(0));
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 3);
        let _ = app.update(Message::EditMode);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().error, Some(SketchError::Gap));
        assert!(app.sketch_hint(Language::English).unwrap().contains("not closed"));
        // a line drawn back in, from corner to corner (the clicks land on the points)
        type_keys(&mut app, "li");
        click(&mut app, 0.05, 0.05);
        click(&mut app, 3.95, 0.05);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments[3], seg((0.0, 0.0), (4.0, 0.0)));
        assert_eq!(app.modeller.sketch.as_ref().unwrap().tool, SketchTool::Pick);
        type_keys(&mut app, "li");
        click(&mut app, 8.0, 8.0);
        // Esc: the line under way stops, then the tool goes, then the sketch leaves
        let _ = app.update(Message::Escape);
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.first.is_none() && s.tool == SketchTool::Line));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.tool == SketchTool::Pick));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.sketch.is_none());
        assert_eq!(slab_of(&app, id).0.len(), 4, "the floor as it was");
    }

    #[test]
    fn line_and_arc_share_the_endpoint_and_enter_commits_only_a_closed_floor() {
        let (mut app, id) = floor();
        let _ = app.update(Message::EditMode);
        click(&mut app, 2.0, 0.0);
        let _ = app.update(Message::DeletePicked);
        type_keys(&mut app, "li");
        click(&mut app, 0.0, 0.0);
        click(&mut app, 2.0, -1.0);
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.sketch.as_ref().unwrap().error.is_some());
        type_keys(&mut app, "ar");
        click(&mut app, 4.0, 0.0);
        click(&mut app, 4.0, -3.0);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert_eq!(sketch.tool, SketchTool::Pick);
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.sketch.is_none());
        let (outline, _, bows) = slab_of(&app, id);
        assert_eq!(outline.len(), 5);
        assert_eq!(bows.iter().filter(|b| **b != 0.0).count(), 1);
    }

    #[test]
    fn a_point_dragged_takes_the_ends_that_met_there() {
        let (mut app, id) = floor();
        let _ = app.update(Message::EditMode);
        let overlay = app.edit_overlay(Color::BLACK, Color::WHITE).expect("the sketch shows");
        assert_eq!((overlay.points.len(), overlay.lines.as_ref().map(Vec::len)), (4, Some(4)));
        // the corner at (4, 3), point 2, out to (5, 4)
        let (sx, sy) = app.on_screen(DVec3::new(5.0, 4.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Press { index: 2, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let _ = app.update(Message::EditMode);
        let (outline, ..) = slab_of(&app, id);
        assert!(outline.iter().any(|p| p.distance(DVec2::new(5.0, 4.0)) < 1e-9), "{outline:?}");
        assert!((area2(&outline) - 2.0 * (12.0 + 3.5)).abs() < 1e-9, "{outline:?}");
    }

    #[test]
    fn the_sketch_of_a_floor_or_a_roof_lands_on_the_grid_lines_and_the_faces_of_the_model() {
        let mut app = modelling();
        // grid lines at y = 5.08 and x = -8.16, and a block whose east face is at x = 24.005
        app.add_grid_line(DVec2::new(-14.44, 5.08), DVec2::new(40.0, 5.08)).unwrap();
        app.add_grid_line(DVec2::new(-8.16, -7.47), DVec2::new(-8.16, 20.0)).unwrap();
        let block = bim_core::PointDef { at: DVec3::new(20.0, -10.0, 0.0), rotation: 0.0, size: DVec3::new(8.01, 8.0, 2.0), opening: None, mirrored: false, role: Default::default() };
        app.add_element("Block", None, Shape::Point(block)).unwrap();
        app.show_modelled();
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Slab, "Slab"))));
        // beside the grid line: on it, whole along it; beside the crossing of the two: on it
        click(&mut app, 3.4567, 5.11);
        click(&mut app, -8.13, 5.05);
        // beside the block's east face and beside its corner
        click(&mut app, 24.06, -7.4321);
        click(&mut app, 24.04, -5.97);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        let points: Vec<DVec2> = sketch.segments.iter().map(|s| s.a).chain(sketch.segments.last().map(|s| s.b)).collect();
        let want = [DVec2::new(3.46, 5.08), DVec2::new(-8.16, 5.08), DVec2::new(24.005, -7.43), DVec2::new(24.005, -6.0)];
        assert_eq!(points.len(), 4, "{points:?}");
        for (p, w) in points.iter().zip(want) {
            assert!(p.distance(w) < 1e-9, "{p} for {w}: {points:?}");
        }
    }

    #[test]
    fn the_slab_tool_opens_a_sketch_and_an_l_drawn_with_lines_becomes_a_floor() {
        let mut app = new_floor();
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some() && s.tool == SketchTool::Line));
        for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 2.0), (2.0, 2.0), (2.0, 5.0), (0.0, 5.0), (0.0, 0.0)] {
            click(&mut app, x, y);
        }
        assert!(slabs(&app).is_empty(), "not before it is finished");
        let _ = app.update(Message::EditMode);
        let made = slabs(&app);
        assert_eq!(made.len(), 1);
        let (outline, holes, _) = slab_of(&app, made[0]);
        assert_eq!((outline.len(), holes.len()), (6, 0));
        assert!((area2(&outline).abs() / 2.0 - 18.0).abs() < 1e-9);
        // the sketch and the tool are gone, the floor is selected; one step takes it back
        assert!(app.modeller.sketch.is_none() && app.modeller.tool.is_none());
        assert_eq!(app.selected_modelled(), made);
        let _ = app.update(Message::Undo);
        assert!(slabs(&app).is_empty());
    }

    #[test]
    fn c_closes_the_line_under_way_and_the_right_button_finishes_an_outline_that_closes() {
        use crate::viewport::Navigate;
        let right = |app: &mut App| {
            let _ = app.update(Message::Navigate(Navigate::Context { x: 500.0, y: 400.0, width: 1000.0, height: 800.0 }));
        };
        // three corners of a triangle by the Line tool, then C: the line back to the first closes it
        let mut app = new_floor();
        for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)] {
            click(&mut app, x, y);
        }
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.tool == SketchTool::Line && s.first.is_some()));
        type_keys(&mut app, "cl");
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert_eq!((sketch.segments.len(), sketch.tool, sketch.first), (3, SketchTool::Pick, None), "closed: the tool lets go");
        assert!(loops(&sketch.segments).is_ok());
        let _ = app.update(Message::MeasureFinish);
        let made = slabs(&app);
        assert_eq!(made.len(), 1);
        assert!((area2(&slab_of(&app, made[0]).0).abs() / 2.0 - 6.0).abs() < 1e-9);
        // with no line under way C is still the Circle tool
        let mut app = new_floor();
        type_keys(&mut app, "ci");
        assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Circle));
        // the right button with an outline that is not closed stops the line under way, then the
        // tool, and neither opens the menu nor makes anything
        let mut app = new_floor();
        for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)] {
            click(&mut app, x, y);
        }
        right(&mut app);
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.first.is_none() && s.tool == SketchTool::Line) && app.context_menu.is_none());
        right(&mut app);
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.tool == SketchTool::Pick) && slabs(&app).is_empty());
        // a closed outline: the right button makes the floor, as Enter does
        let mut app = new_floor();
        type_keys(&mut app, "rc");
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 2.0);
        right(&mut app);
        assert!(app.modeller.sketch.is_none() && app.context_menu.is_none());
        assert_eq!(slabs(&app).len(), 1);
    }

    #[test]
    fn an_ellipse_drawn_in_the_sketch_is_a_round_of_arcs_through_points_of_the_ellipse() {
        let mut app = new_floor();
        type_keys(&mut app, "el");
        assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Ellipse));
        // its centre, the end of one axis (3 m out along x), a point that gives the other half axis (1 m)
        click(&mut app, 5.0, 4.0);
        click(&mut app, 8.0, 4.0);
        click(&mut app, 5.0, 5.0);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert!(sketch.segments.len() >= 8 && sketch.segments.iter().all(|s| s.bulge != 0.0), "arcs: {:?}", sketch.segments.len());
        assert!(loops(&sketch.segments).is_ok());
        // every arc's middle lies on the ellipse, and its area is that of the ellipse
        let on = |p: DVec2| (((p.x - 5.0) / 3.0).powi(2) + ((p.y - 4.0) / 1.0).powi(2) - 1.0).abs();
        assert!(sketch.segments.iter().all(|s| on(s.at(0.5)) < 2e-3), "{:?}", sketch.segments.iter().map(|s| on(s.at(0.5))).fold(0.0, f64::max));
        let ring = bowed(&sketch.segments.iter().map(|s| s.a).collect::<Vec<_>>(), &sketch.segments.iter().map(|s| s.bulge).collect::<Vec<_>>());
        assert!((area2(&ring).abs() / 2.0 - PI * 3.0).abs() < 0.03 * PI * 3.0, "{}", area2(&ring) / 2.0);
        // finished it is a floor that holds as much
        let _ = app.update(Message::EditMode);
        assert_eq!(slabs(&app).len(), 1, "{:?}", app.modeller.refusal);
    }

    #[test]
    fn edit_sketch_on_a_floor_takes_a_notch_a_hole_and_an_ellipse_in_one_step_and_keeps_the_floor() {
        use suite_modeller::sketch::SketchError;
        let (mut app, id) = floor();
        let before = slab_of(&app, id);
        assert!(app.sketchable(id));
        // the sketch opens on the floor's four sides
        let _ = app.update(Message::EditMode);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert_eq!((sketch.element, sketch.segments.len()), (Some(id), 4));
        // a notch: a rectangle over the corner at (4, 0), trimmed to the corner's cut
        type_keys(&mut app, "rc");
        click(&mut app, 3.0, -1.0);
        click(&mut app, 5.0, 1.0);
        type_keys(&mut app, "tr");
        for (x, y) in [(3.5, 0.0), (4.0, 0.5), (3.0, -0.5), (4.0, -1.0), (5.0, 0.0), (4.5, 1.0)] {
            click(&mut app, x, y);
        }
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert!(loops(&sketch.segments).is_ok(), "{:?}", sketch.segments);
        // a round hole by the Circle tool, an oval one by the Ellipse tool
        type_keys(&mut app, "ci");
        click(&mut app, 1.0, 1.5);
        click(&mut app, 1.5, 1.5);
        type_keys(&mut app, "el");
        for (x, y) in [(2.3, 2.0), (2.8, 2.0), (2.3, 2.3)] {
            let _ = app.sketch_place_at(DVec2::new(x, y));
        }
        // with a line gone the outline does not close: told, and the sketch stays open
        let lines = app.modeller.sketch.as_ref().unwrap().segments.len();
        app.modeller.sketch.as_mut().unwrap().picked = Some(0);
        assert!(app.sketch_delete());
        let _ = app.update(Message::EditMode);
        assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::Gap));
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), lines - 1);
        // the line back (the floor's bottom side up to the notch), and Enter makes it all in one step
        app.modeller.sketch.as_mut().unwrap().segments.push(seg((0.0, 0.0), (3.0, 0.0)));
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let (outline, holes, bulges) = slab_of(&app, id);
        assert_eq!(outline.len(), 6, "{outline:?}");
        assert_eq!(holes.len(), 2);
        assert!(bulges.is_empty() || bulges.iter().all(|b| *b == 0.0));
        assert_eq!(app.modeller.model.get(id).unwrap().id, id);
        // one step takes it all back
        let _ = app.update(Message::Undo);
        let back = slab_of(&app, id);
        assert_eq!((back.0.len(), back.1.len()), (before.0.len(), before.1.len()), "one Undo takes it all back");
        // Escape leaves a sketch untouched
        app.select_modelled(id);
        let _ = app.update(Message::EditMode);
        type_keys(&mut app, "rc");
        click(&mut app, 1.0, 1.0);
        click(&mut app, 2.0, 2.0);
        let _ = app.update(Message::SketchCancel);
        assert!(app.modeller.sketch.is_none());
        assert_eq!(slab_of(&app, id).1.len(), 0);
    }

    #[test]
    fn edit_sketch_on_a_plain_wall_is_the_same_sketch_in_its_face_with_its_openings_as_lines() {
        use suite_modeller::sketch::SketchError;
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::new(1.0, 1.0), end: DVec2::new(5.0, 1.0), base: 0.0, height: 3.0 };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        app.select_modelled(id);
        assert!(!app.sketchable(id) && app.outlined(id), "Tab and Edit sketch open the face of a wall");
        let _ = app.update(Message::SketchEdit);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert_eq!((sketch.element, sketch.segments.len(), sketch.face.is_some()), (Some(id), 4, true));
        // a window by the Rectangle tool: 1 m wide and 1.2 high, 1.5 m along and 0.9 up
        type_keys(&mut app, "rc");
        let p = DVec2::new;
        {
            let sketch = app.modeller.sketch.as_mut().unwrap();
            sketch.place(p(1.5, 0.9));
            sketch.place(p(2.5, 2.1));
        }
        // A gap keeps the profile open for correction.
        app.modeller.sketch.as_mut().unwrap().segments[1..3].clone_from_slice(&[seg((4.0, 0.0), (4.0, 2.0)), seg((4.0, 2.1), (0.0, 3.0))]);
        let _ = app.update(Message::EditMode);
        assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::Gap));
        app.modeller.sketch.as_mut().unwrap().segments[1..3].clone_from_slice(&[seg((4.0, 0.0), (4.0, 3.0)), seg((4.0, 3.0), (0.0, 3.0))]);
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let Shape::Planar(PlanarDef { openings, form: PlanarForm::Wall { height, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!(height, 3.0);
        assert_eq!(openings.len(), 1);
        let o = openings[0];
        assert!((o.along - 1.5).abs() < 1e-6 && (o.sill - 0.9).abs() < 1e-6 && (o.width - 1.0).abs() < 1e-6 && (o.height - 1.2).abs() < 1e-6, "{o:?}");
        // one step takes it back
        let _ = app.update(Message::Undo);
        let Shape::Planar(PlanarDef { openings, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!(openings.is_empty());
    }

    #[test]
    fn a_tool_is_two_letters_a_single_one_waits_and_esc_lets_it_go() {
        let (mut app, _) = floor();
        let _ = app.update(Message::EditMode);
        let state = |app: &App| {
            let s = app.modeller.sketch.as_ref().unwrap();
            (s.tool, s.pending)
        };
        // a letter alone does nothing but wait for its pair
        type_keys(&mut app, "t");
        assert_eq!(state(&app), (SketchTool::Pick, Some('t')));
        type_keys(&mut app, "r");
        assert_eq!(state(&app), (SketchTool::Trim, None), "T then R turns Trim on");
        // the same pair again lets the tool go
        type_keys(&mut app, "tr");
        assert_eq!(state(&app), (SketchTool::Pick, None));
        // a letter that starts no pair, or a second letter that makes none, is no command
        type_keys(&mut app, "x");
        assert_eq!(state(&app), (SketchTool::Pick, None));
        type_keys(&mut app, "lx");
        assert_eq!(state(&app), (SketchTool::Pick, None));
        // the second letter of a failed pair may start a pair of its own
        type_keys(&mut app, "ltr");
        assert_eq!(state(&app), (SketchTool::Trim, None));
        type_keys(&mut app, "tr");
        // Esc lets a waiting letter go and nothing else: the sketch stays, and the next letter waits again
        type_keys(&mut app, "t");
        let _ = app.update(Message::Escape);
        assert_eq!(state(&app), (SketchTool::Pick, None));
        assert!(app.modeller.sketch.is_some());
        type_keys(&mut app, "r");
        assert_eq!(state(&app), (SketchTool::Pick, Some('r')), "R waits for C");
        let _ = app.update(Message::Escape);
        // every pair, in either case
        for (pair, tool) in [("li", SketchTool::Line), ("RC", SketchTool::Rectangle), ("ci", SketchTool::Circle), ("ar", SketchTool::Arc), ("EL", SketchTool::Ellipse), ("sp", SketchTool::Spline), ("pk", SketchTool::Trace), ("tr", SketchTool::Trim)] {
            type_keys(&mut app, pair);
            assert_eq!(state(&app), (tool, None), "{pair}");
        }
        // the climb line is a stair's only
        type_keys(&mut app, "tr");
        type_keys(&mut app, "lp");
        assert_eq!(state(&app), (SketchTool::Pick, None));
        // CO takes the Copy tool and keeps the line picked
        click(&mut app, 2.0, 0.0);
        let picked = app.modeller.sketch.as_ref().unwrap().picked;
        assert!(picked.is_some());
        type_keys(&mut app, "co");
        assert_eq!(state(&app), (SketchTool::Copy, None));
        assert_eq!(app.modeller.sketch.as_ref().unwrap().picked, picked);
        // a stair's sketch has the climb line
        let _ = app.update(Message::Escape);
        let _ = app.update(Message::SketchCancel);
        let mut app = modelling();
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
        app.toggle_stair_sketch();
        type_keys(&mut app, "lp");
        assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Path));
    }

    #[test]
    fn cl_closes_the_chain_under_way_and_c_alone_waits() {
        let mut app = new_floor();
        for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0)] {
            click(&mut app, x, y);
        }
        type_keys(&mut app, "c");
        assert_eq!(app.modeller.sketch.as_ref().map(|s| (s.segments.len(), s.pending)), Some((2, Some('c'))), "C alone closes nothing");
        type_keys(&mut app, "l");
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert_eq!((sketch.segments.len(), sketch.tool, sketch.first, sketch.pending), (3, SketchTool::Pick, None, None));
        assert!(loops(&sketch.segments).is_ok());
    }

    #[test]
    fn a_spline_runs_smoothly_through_its_points_and_ends_with_the_right_button_or_enter() {
        let mut app = new_floor();
        type_keys(&mut app, "sp");
        assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Spline));
        for (x, y) in [(0.0, 0.0), (2.0, 2.0), (4.0, 0.0)] {
            click(&mut app, x, y);
        }
        // the points are held, and a curve to the cursor is the preview
        let sketch = app.modeller.sketch.as_mut().unwrap();
        assert_eq!((sketch.spline.len(), sketch.segments.len()), (3, 0));
        sketch.cursor = Some(DVec2::new(6.0, 2.0));
        let preview = sketch.preview();
        assert!(preview.len() > 12 && preview.last().unwrap().b.distance(DVec2::new(6.0, 2.0)) < 1e-9, "{}", preview.len());
        // the right button ends it: the curve joins the lines and goes through every point
        assert!(app.sketch_right_click());
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert!(sketch.spline.is_empty() && sketch.tool == SketchTool::Spline && sketch.segments.len() > 12);
        let curve = &sketch.segments;
        assert!(curve.windows(2).all(|w| w[0].b.distance(w[1].a) < 1e-9), "one chain");
        assert!(curve[0].a.distance(DVec2::ZERO) < 1e-9 && curve.last().unwrap().b.distance(DVec2::new(4.0, 0.0)) < 1e-9);
        assert!(curve.iter().any(|s| s.a.distance(DVec2::new(2.0, 2.0)) < 1e-9), "through its middle point");
        // smooth, not two straight lines: it bows out above the chord between its ends
        assert!(curve.iter().map(|s| s.a.y).fold(0.0, f64::max) >= 2.0 - 1e-9 && curve.iter().filter(|s| s.a.y > 1.0).count() > 3);
        // a further right button lets the tool go, as it does after lines
        assert!(app.sketch_right_click());
        assert_eq!(app.modeller.sketch.as_ref().map(|s| s.tool), Some(SketchTool::Pick));
        // Enter ends a spline too; a second Enter finishes the sketch (and says it does not close)
        type_keys(&mut app, "sp");
        click(&mut app, 0.0, 5.0);
        click(&mut app, 3.0, 6.0);
        let before = app.modeller.sketch.as_ref().unwrap().segments.len();
        let _ = app.update(Message::MeasureFinish);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert!(sketch.spline.is_empty() && sketch.segments.len() > before && sketch.error.is_none());
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.error.is_some()));
        // Esc drops a spline that is not done
        click(&mut app, 8.0, 8.0);
        click(&mut app, 9.0, 9.0);
        let _ = app.update(Message::Escape);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert!(sketch.spline.is_empty() && sketch.tool == SketchTool::Spline);
    }

    #[test]
    fn a_click_on_the_first_point_closes_a_spline_into_a_floor_in_one_step() {
        let mut app = new_floor();
        app.keep_model_history();
        type_keys(&mut app, "sp");
        for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)] {
            click(&mut app, x, y);
        }
        assert_eq!(app.modeller.sketch.as_ref().map(|s| s.spline.len()), Some(4));
        click(&mut app, 0.0, 0.0);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert!(sketch.spline.is_empty());
        assert_eq!(loops(&sketch.segments).map(|rings| rings.len()), Ok(1), "a closed curve is one loop");
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.sketch.is_none());
        let made = slabs(&app);
        assert_eq!(made.len(), 1);
        let (outline, ..) = slab_of(&app, made[0]);
        let area = area2(&outline).abs() / 2.0;
        assert!(outline.len() > 20 && area > 10.0 && area < 18.0, "{} points, {area}", outline.len());
        assert!(outline.iter().any(|p| p.distance(DVec2::new(4.0, 3.0)) < 1e-9));
        // one step takes it back
        let _ = app.update(Message::Undo);
        assert!(slabs(&app).is_empty());
    }

    #[test]
    fn a_spline_is_trimmed_where_a_line_crosses_it() {
        let mut app = new_floor();
        type_keys(&mut app, "sp");
        for (x, y) in [(0.0, 0.0), (2.0, 2.0), (4.0, 0.0)] {
            click(&mut app, x, y);
        }
        let _ = app.sketch_right_click();
        let sketch = app.modeller.sketch.as_mut().unwrap();
        let whole = sketch.segments.len();
        // a line across the top of the curve cuts it in two places
        sketch.segments.push(seg((0.0, 1.5), (4.0, 1.5)));
        type_keys(&mut app, "tr");
        click(&mut app, 2.0, 2.0);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert!(sketch.segments.len() < whole + 1 && sketch.segments.len() > 4);
        let curve: Vec<&Segment> = sketch.segments.iter().filter(|s| s.curve).collect();
        assert!(curve.iter().all(|s| s.a.y <= 1.5 + 1e-6 && s.b.y <= 1.5 + 1e-6), "the whole top of the curve above the line is gone at one click");
        assert!(curve.iter().any(|s| s.a.distance(DVec2::ZERO) < 1e-9) && curve.iter().any(|s| s.b.distance(DVec2::new(4.0, 0.0)) < 1e-9), "both feet stay");
    }

    #[test]
    fn tab_on_a_plain_wall_opens_its_sketch_in_its_face_and_tab_makes_the_wall_of_it_in_one_step() {
        use suite_modeller::sketch::SketchError;
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::new(1.0, 1.0), end: DVec2::new(5.0, 1.0), base: 0.0, height: 3.0 };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        app.select_modelled(id);
        assert!(app.wants_tab());
        let _ = app.update(Message::EditMode);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert_eq!((sketch.element, sketch.segments.len(), sketch.face.is_some()), (Some(id), 4, true));
        assert!(app.modeller.edit.is_none(), "Tab on a wall no longer opens its grips");
        // the outline is made 5 m long and 2.5 m high; a window of 1 m by 1.2 m inside it
        let p = DVec2::new;
        {
            let sketch = app.modeller.sketch.as_mut().unwrap();
            sketch.segments = suite_modeller::sketch::rectangle(p(0.0, 0.0), p(5.0, 2.5)).to_vec();
        }
        type_keys(&mut app, "rc");
        {
            let sketch = app.modeller.sketch.as_mut().unwrap();
            sketch.place(p(1.5, 0.9));
            sketch.place(p(2.5, 2.1));
        }
        // A gap keeps the profile open for correction.
        let before = app.modeller.model.clone();
        let saved = app.modeller.sketch.as_ref().unwrap().segments.clone();
        app.modeller.sketch.as_mut().unwrap().segments[1..3].clone_from_slice(&[seg((5.0, 0.0), (5.0, 2.0)), seg((5.0, 2.1), (0.0, 2.5))]);
        let _ = app.update(Message::EditMode);
        assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::Gap));
        assert_eq!(app.modeller.model, before);
        app.modeller.sketch.as_mut().unwrap().segments = saved;
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let Shape::Planar(PlanarDef { openings, form: PlanarForm::Wall { start, end, height, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!(start.distance(p(1.0, 1.0)) < 1e-9 && end.distance(p(6.0, 1.0)) < 1e-9 && (height - 2.5).abs() < 1e-9);
        assert_eq!(openings.len(), 1);
        assert!((openings[0].along - 1.5).abs() < 1e-6 && (openings[0].sill - 0.9).abs() < 1e-6 && (openings[0].width - 1.0).abs() < 1e-6 && (openings[0].height - 1.2).abs() < 1e-6);
        // one step takes it all back
        let _ = app.update(Message::Undo);
        let Shape::Planar(PlanarDef { openings, form: PlanarForm::Wall { end, height, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!(openings.is_empty() && end.distance(p(5.0, 1.0)) < 1e-9 && height == 3.0);
    }

    #[test]
    fn the_element_whose_sketch_is_open_is_left_out_of_the_view_so_its_lines_show() {
        let (mut app, id) = floor();
        let hidden = |app: &App| {
            let index = app.explode_index.clone().expect("the model is shown");
            let unit = index.element_unit(app.shown_modelled(id).expect("the floor is shown")).unwrap();
            app.units[unit][3] as u8 & crate::units::UNIT_HIDDEN != 0
        };
        assert!(!hidden(&app));
        let _ = app.update(Message::EditMode);
        assert!(hidden(&app), "the floor is not drawn while its outline is a sketch");
        // and the lines are there to be drawn
        let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert!(overlay.lines.as_ref().is_some_and(|l| l.len() >= 4) && overlay.points.len() == 4);
        let _ = app.update(Message::SketchCancel);
        assert!(!hidden(&app), "Esc shows it again");
        // finishing shows the floor made from the lines
        let _ = app.update(Message::EditMode);
        assert!(hidden(&app));
        let _ = app.update(Message::EditMode);
        assert!(app.modeller.sketch.is_none() && !hidden(&app));
    }

    #[test]
    fn a_circle_drawn_in_the_sketch_is_a_round_floor() {
        let mut app = new_floor();
        type_keys(&mut app, "ci");
        click(&mut app, 3.0, 3.0);
        click(&mut app, 5.0, 3.0);
        let sketch = app.modeller.sketch.as_ref().unwrap();
        // four quarter arcs, each bowing out to the circle
        assert_eq!(sketch.segments.len(), 4);
        assert!(sketch.segments.iter().all(|s| (s.at(0.5).distance(DVec2::new(3.0, 3.0)) - 2.0).abs() < 1e-9), "{:?}", sketch.segments);
        let _ = app.update(Message::EditMode);
        let made = slabs(&app);
        assert_eq!(made.len(), 1);
        let volume: f64 = app.modeller.model.evaluate(made[0]).unwrap().iter().map(|p| p.solid.volume()).sum();
        let thickness = app.modeller.placement.of(suite_modeller::ModelTool::Slab).width;
        // (the kernel makes the round of chords: a little less than the circle)
        assert!((volume / thickness - PI * 4.0).abs() < 0.15, "{volume}");
    }

    #[test]
    fn the_sides_of_walls_taken_over_end_in_their_corners_and_cancel_makes_nothing() {
        use bim_core::element::PlanarForm;
        let mut app = modelling();
        // four walls round a room of 4 by 3 (their axes), 0.2 thick
        let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let form = PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 };
            app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        }
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Slab, "Slab"))));
        type_keys(&mut app, "pk");
        // a click on the inner side of each wall
        for (x, y) in [(2.0, 0.1), (3.9, 1.5), (2.0, 2.9), (0.1, 1.5)] {
            click(&mut app, x, y);
        }
        let _ = app.update(Message::EditMode);
        let made = slabs(&app);
        assert_eq!(made.len(), 1, "{:?} {:?}", app.modeller.sketch.as_ref().map(|s| (s.error, s.segments.clone())), app.modeller.refusal);
        let (outline, ..) = slab_of(&app, made[0]);
        // the room between the inner sides: 3.8 by 2.8
        assert!((area2(&outline).abs() / 2.0 - 3.8 * 2.8).abs() < 1e-9, "{outline:?}");
        // Cancel in a new sketch makes nothing and lets the tool go
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Slab, "Slab"))));
        click(&mut app, 10.0, 10.0);
        click(&mut app, 12.0, 10.0);
        let _ = app.update(Message::SketchCancel);
        assert!(app.modeller.sketch.is_none() && app.modeller.tool.is_none());
        assert_eq!(slabs(&app).len(), 1);
    }

    #[test]
    fn two_clicks_of_the_stair_tool_draw_a_straight_stair_as_long_as_its_treads() {
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        let mut app = modelling();
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
        assert!(app.modeller.sketch.is_none(), "the tool draws at once; its sketch is asked for");
        app.place_message(PlaceMessage::Field(PlaceField::Height, "3".into()));
        // (without its railing: the treads are counted)
        app.place_message(PlaceMessage::Railing(false));
        // the second click says the way: 3 m in 17 steps of 176 mm, 16 treads of 250 mm, 4 m long
        click(&mut app, 1.0, 1.0);
        click(&mut app, 2.0, 1.0);
        let made = stairs(&app);
        assert_eq!(made.len(), 1);
        let (base, height, risers, shape) = stair_of(&app, made[0]);
        assert_eq!((base, height, risers), (0.0, 3.0, 17));
        assert_eq!(shape, bim_core::StairShape::Run { path: vec![DVec2::new(1.0, 1.0), DVec2::new(5.0, 1.0)], width: 1.0, winders: 0 });
        assert_eq!(app.modeller.model.evaluate(made[0]).unwrap().len(), 16);
        // with the strip's Railing on (as it starts) the next has balusters and handrails too
        app.place_message(PlaceMessage::Railing(true));
        click(&mut app, 1.0, 12.0);
        click(&mut app, 2.0, 12.0);
        let railed = *stairs(&app).last().unwrap();
        assert_eq!(app.modeller.model.evaluate(railed).unwrap().len(), 16 + 2 * 16 + 2 * 15);
        app.modeller.model.remove(railed);
        app.place_message(PlaceMessage::Railing(false));
        // steps typed, and no going: from click to click
        app.place_message(PlaceMessage::Field(PlaceField::Sill, "13".into()));
        app.place_message(PlaceMessage::Field(PlaceField::Depth, "0".into()));
        click(&mut app, 1.0, 5.0);
        click(&mut app, 1.0, 8.0);
        let (_, _, risers, shape) = stair_of(&app, stairs(&app)[1]);
        assert_eq!((risers, shape), (13, bim_core::StairShape::Run { path: vec![DVec2::new(1.0, 5.0), DVec2::new(1.0, 8.0)], width: 1.0, winders: 0 }));
        // its steps are typed in its properties, and it shows what they come to
        let second = stairs(&app)[1];
        app.set_model_tool(None);
        app.select_modelled(second);
        let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::Risers, "16".into()));
        assert_eq!(stair_of(&app, second).2, 16);
        let el = app.modeller.model.get(second).unwrap();
        assert_eq!(app.element_field_text(el, suite_modeller::element_props::ElementField::Risers), "16", "a count, not a length");
        let scene = app.model.as_ref().unwrap();
        let going: Vec<String> = scene.elements_with("Risers", "16").iter().flat_map(|e| scene.element_props(*e)).filter(|(k, _)| k == "Going" || k == "Riser height").map(|(_, v)| v).collect();
        assert_eq!(going, ["200 mm", "187.5 mm"]);
        // the extension for the Netherlands holds it to the limits of the building decree
        let says = |app: &App, words: &str| crate::app::test_ui(app, iced::Size::new(1400.0, 2400.0)).find(words).is_ok();
        let least = "Meets the least sizes of an existing building";
        app.modeller.netherlands = false;
        assert!(!says(&app, least));
        app.modeller.netherlands = true;
        assert!(says(&app, least));
        // ten steps of 300 mm are too high
        let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::Risers, "10".into()));
        assert!(!says(&app, least) && says(&app, "Riser 300 mm: at most 220 mm"));
    }

    #[test]
    fn a_spiral_stair_stands_round_the_first_click_and_mirrored_turns_the_other_way() {
        use suite_modeller::element_props::ElementField as F;
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        let mut app = modelling();
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
        app.place_message(PlaceMessage::Field(PlaceField::Height, "3".into()));
        app.place_message(PlaceMessage::Spiral(true));
        click(&mut app, 1.0, 1.0);
        click(&mut app, 2.0, 1.0);
        let made = stairs(&app);
        assert_eq!(made.len(), 1, "{:?}", app.modeller.refusal);
        let turned = |app: &App| match stair_of(app, stairs(app)[0]).3 {
            bim_core::StairShape::Spiral { centre, foot, width, turn } => (centre, foot, width, turn),
            other => panic!("{other:?}"),
        };
        let (centre, foot, width, turn) = turned(&app);
        assert!(centre.distance(DVec2::ONE) < 1e-9 && foot.distance(DVec2::new(2.1, 1.0)) < 1e-9 && width == 1.0);
        // 16 treads of 250 mm on the middle of their length, 600 mm from the centre
        assert!((turn - 4.0 / 0.6).abs() < 1e-9);
        // its turn is typed, in one step to take back
        app.set_model_tool(None);
        app.select_modelled(made[0]);
        app.keep_model_history();
        let _ = app.update(Message::ElementField(F::Turn, "-270".into()));
        assert!((turned(&app).3.to_degrees() + 270.0).abs() < 1e-9);
        let _ = app.update(Message::Undo);
        assert!((turned(&app).3 - turn).abs() < 1e-9);
        // the next one drawn turns the other way
        let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
        app.place_message(PlaceMessage::Mirrored(true));
        click(&mut app, 8.0, 1.0);
        click(&mut app, 9.0, 1.0);
        let last = *stairs(&app).last().unwrap();
        assert!(matches!(stair_of(&app, last).3, bim_core::StairShape::Spiral { turn, .. } if turn < 0.0));
    }

    #[test]
    fn a_stair_is_sketched_in_an_outline_or_along_a_line_with_a_landing() {
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        let stair_tool = |app: &mut App| {
            let _ = app.update(Message::ModelTool(Some((suite_modeller::ModelTool::Stair, "Stair"))));
            app.place_message(PlaceMessage::Field(PlaceField::Height, "3".into()));
            app.place_message(PlaceMessage::Railing(false));
            let _ = app.update(Message::StairSketch);
        };
        let mut app = modelling();
        stair_tool(&mut app);
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.stair && s.new.is_some()));
        // an outline alone is told to want its line
        type_keys(&mut app, "rc");
        click(&mut app, 0.0, 0.0);
        click(&mut app, 8.0, 6.0);
        let _ = app.update(Message::EditMode);
        assert_eq!(app.modeller.sketch.as_ref().and_then(|s| s.error), Some(SketchError::NoPath));
        // with the line from its foot to its head: 17 steps, 16 treads across the outline
        type_keys(&mut app, "lp");
        click(&mut app, 0.0, 3.0);
        click(&mut app, 8.0, 3.0);
        let _ = app.update(Message::EditMode);
        let made = stairs(&app);
        assert_eq!(made.len(), 1, "{:?}", app.modeller.refusal);
        let (_, height, risers, shape) = stair_of(&app, made[0]);
        assert!(matches!(shape, bim_core::StairShape::Outline { foot, head, .. } if foot == DVec2::new(0.0, 3.0) && head == DVec2::new(8.0, 3.0)));
        assert_eq!((height, risers, app.modeller.model.evaluate(made[0]).unwrap().len()), (3.0, 17, 16));
        assert!(app.modeller.sketch.is_none() && app.modeller.tool.is_none());
        // a line alone with a corner: two flights and a landing, as wide as the strip says
        stair_tool(&mut app);
        type_keys(&mut app, "lp");
        for (x, y) in [(20.0, 0.0), (23.0, 0.0), (23.0, 3.0)] {
            click(&mut app, x, y);
        }
        let _ = app.update(Message::EditMode);
        let made = stairs(&app);
        assert_eq!(made.len(), 2, "{:?}", app.modeller.refusal);
        let (.., shape) = stair_of(&app, made[1]);
        assert_eq!(shape, bim_core::StairShape::Run { path: vec![DVec2::new(20.0, 0.0), DVec2::new(23.0, 0.0), DVec2::new(23.0, 3.0)], width: 1.0, winders: 0 });
        assert_eq!(app.modeller.model.evaluate(made[1]).unwrap().len(), 16);
        // one step takes it back
        let _ = app.update(Message::Undo);
        assert_eq!(stairs(&app).len(), 1);
    }

    /// The top of every roof plane, sorted.
    pub fn roof_tops(app: &App) -> Vec<f64> {
        let grid = app.modeller.model.grid;
        let mut tops: Vec<f64> = app
            .modeller
            .model
            .iter()
            .filter(|e| e.class() == "IfcRoof")
            .filter_map(|e| match e.shape_in_project(&grid) {
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) => Some((top * 1e6).round() / 1e6),
                _ => None,
            })
            .collect();
        tops.sort_by(f64::total_cmp);
        tops
    }

    #[test]
    fn a_roof_lies_on_top_of_the_storey_it_is_drawn_on_and_the_height_typed_adds_to_it() {
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        let mut app = modelling();
        let ground = app.document.levels()[0].path.clone();
        let _ = app.document.add_level("Level 1", 3.4);
        let first = app.document.levels()[1].path.clone();
        let draw = |app: &mut App, raised: &str| {
            let _ = app.update(Message::RoofTool("Roof"));
            app.place_message(PlaceMessage::Field(PlaceField::Sill, "0".into()));
            app.place_message(PlaceMessage::Field(PlaceField::Offset, raised.into()));
            type_keys(app, "rc");
            click(app, 0.0, 0.0);
            click(app, 4.0, 4.0);
            let _ = app.update(Message::EditMode);
        };
        // on the ground level, with a level 3.4 m above it: the roof's top is that level's
        app.modeller.level = Some(ground);
        draw(&mut app, "0");
        assert_eq!(roof_tops(&app), [3.4], "{:?}", app.modeller.refusal);
        // on the top level, which has no level above it: the storey walls are given there (3 m)
        let _ = app.update(Message::Undo);
        app.modeller.level = Some(first);
        draw(&mut app, "0");
        assert_eq!(roof_tops(&app), [6.4]);
        // a height typed in the strip is added to the top of the walls
        let _ = app.update(Message::Undo);
        draw(&mut app, "0,5");
        assert_eq!(roof_tops(&app), [6.9]);
    }

    #[test]
    fn the_roof_tool_makes_a_plane_from_every_eave_and_a_gable_where_a_line_has_no_slope() {
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        let mut app = modelling();
        let _ = app.update(Message::RoofTool("Roof"));
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some()) && app.sketching_roof());
        assert_eq!(app.modeller.placement.of(suite_modeller::ModelTool::Slab).sill, ROOF_PITCH);
        // a rectangle of 10 by 6, every line an eave at 30 degrees: a hip roof of four planes
        type_keys(&mut app, "rc");
        click(&mut app, 0.0, 0.0);
        click(&mut app, 10.0, 6.0);
        let _ = app.update(Message::EditMode);
        let mut made = roofs(&app);
        made.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(made.iter().map(|r| r.0).collect::<Vec<_>>(), [9.0, 9.0, 21.0, 21.0], "{:?}", app.modeller.refusal);
        assert!(made.iter().all(|r| r.1.is_some_and(|s| (s.angle.to_degrees() - 30.0).abs() < 1e-9)));
        assert!(app.modeller.sketch.is_none() && app.modeller.tool.is_none());
        // the ridge and the four hips are mitres, so that no plane runs through another
        let mitres = |app: &App| app.modeller.model.iter().filter(|e| matches!(&e.shape, Shape::Connection(c) if c.kind == bim_core::ConnectionKind::Mitre)).count();
        assert_eq!(mitres(&app), 5);
        // one step takes the whole roof back
        let _ = app.update(Message::Undo);
        assert!(roofs(&app).is_empty() && mitres(&app) == 0);
        // the short sides without a slope (H on the picked line), the long ones at 45: a gable roof
        let _ = app.update(Message::RoofTool("Roof"));
        app.place_message(PlaceMessage::Field(PlaceField::Sill, "45".into()));
        type_keys(&mut app, "rc");
        click(&mut app, 0.0, 0.0);
        click(&mut app, 10.0, 6.0);
        type_keys(&mut app, "rc");
        for (x, y) in [(0.0, 3.0), (10.0, 3.0)] {
            click(&mut app, x, y);
            assert!(app.modeller.sketch.as_ref().unwrap().picked.is_some());
            app.sketch_key('h');
        }
        let _ = app.update(Message::EditMode);
        let made = roofs(&app);
        assert_eq!(made.iter().map(|r| r.0).collect::<Vec<_>>(), [30.0, 30.0], "{:?}", app.modeller.refusal);
        // every line without a slope, or the strip's angle at 0: one flat roof
        let _ = app.update(Message::RoofTool("Roof"));
        app.place_message(PlaceMessage::Field(PlaceField::Sill, "0".into()));
        type_keys(&mut app, "rc");
        click(&mut app, 20.0, 0.0);
        click(&mut app, 24.0, 4.0);
        let _ = app.update(Message::EditMode);
        let made = roofs(&app);
        assert_eq!((made.len(), made[2]), (3, (16.0, None)));
        // a picked line gets an angle of its own: a single pitch of 10 degrees from that eave
        let _ = app.update(Message::RoofTool("Roof"));
        app.place_message(PlaceMessage::Field(PlaceField::Sill, "0".into()));
        type_keys(&mut app, "rc");
        click(&mut app, 30.0, 0.0);
        click(&mut app, 34.0, 4.0);
        type_keys(&mut app, "rc");
        click(&mut app, 32.0, 0.0);
        let _ = app.update(Message::SketchSlope("10".into()));
        let _ = app.update(Message::EditMode);
        let made = roofs(&app);
        assert_eq!(made.len(), 4, "{:?}", app.modeller.refusal);
        assert!(made[3].0 == 16.0 && made[3].1.is_some_and(|s| (s.angle.to_degrees() - 10.0).abs() < 1e-9), "{:?}", made[3]);
    }

    #[test]
    fn the_roof_tool_roofs_an_l_wing_by_wing() {
        let mut app = modelling();
        let _ = app.update(Message::RoofTool("Roof"));
        for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (4.0, 4.0), (4.0, 10.0), (0.0, 10.0), (0.0, 0.0)] {
            click(&mut app, x, y);
        }
        let _ = app.update(Message::EditMode);
        let mut made: Vec<f64> = roofs(&app).iter().map(|r| r.0).collect();
        made.sort_by(f64::total_cmp);
        // two hip roofs, 10 by 4 and 4 by 10: two triangles of 4 and two trapezia of 16 each
        assert_eq!(made, [4.0, 4.0, 4.0, 4.0, 16.0, 16.0, 16.0, 16.0], "{:?}", app.modeller.refusal);
        let _ = app.update(Message::Undo);
        assert!(roofs(&app).is_empty(), "one step");
    }

    #[test]
    fn g_moves_a_picked_profile_line_and_a_single_corner_with_numeric_preview() {
        let (mut app, id) = floor();
        let _ = app.update(Message::EditProfile);
        click(&mut app, 4., 1.5);
        for c in "gx0,5".chars() { let _ = app.update(Message::EditKey(c)); }
        let profile = |a:&App| a.modeller.sketch.as_ref().unwrap().segments.clone();
        assert_eq!(profile(&app)[1].a.x, 4.5);
        assert_eq!(profile(&app)[1].b.x, 4.5);
        assert_eq!(profile(&app)[2].a.x, 4.5);
        let _ = app.update(Message::Escape);
        assert_eq!(profile(&app)[1].b.x, 4.);
        let _ = app.update(Message::Edit(EditEvent::Press { index:0,add:false }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        for c in "gy-0.58".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::DeletePicked);
        let _ = app.update(Message::MeasureFinish);
        assert_eq!(profile(&app)[0].a.y, -0.5);
        assert_eq!(profile(&app)[0].b.y, 0.);
        let _ = app.update(Message::EditProfile);
        assert!(slab_of(&app,id).0.contains(&DVec2::new(0.,-0.5)));
    }

    #[test]
    fn tab_navigation_on_floor() {
        let (mut app, _) = floor();
        let _ = app.update(Message::EditProfile);
        assert!(app.modeller.sketch.is_some());
        super::edit::check_tab_navigation(&app);
    }

    #[test]
    fn an_arc_of_a_sketch_bends_by_the_grip_in_its_middle() {
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::X * 4., base: 1., height: 3. };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::EditProfile);
        // the top, 3 m above the foot, as an arc that rises 2 m
        let sketch = app.modeller.sketch.as_mut().unwrap();
        let (a, b) = (sketch.segments[2].a, sketch.segments[2].b);
        sketch.segments[2] = Segment::through(a, b, DVec2::new(2., 5.));
        let before = sketch.segments.clone();
        let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert_eq!((overlay.wall_edges.unwrap().len(), overlay.arc_grips.len(), overlay.arc_grips[0].0), (3, 1, 2));
        let press = EditEvent::Press { index: overlay.points.len() + 2, add: false };
        app.sketch_event(press);
        let middle = |app: &App| app.modeller.sketch.as_ref().unwrap().segments[2].at(0.5);
        for (to, height) in [(DVec2::new(2.3, 6.504), 6.5), (DVec2::new(1.0, 3.2), 3.2), (DVec2::new(2., 4.8), 4.8)] {
            app.modeller.sketch.as_mut().unwrap().drag_grip(to);
            assert!(middle(&app).distance(DVec2::new(2., height)) < 1e-9, "{}", middle(&app));
        }
        let sketch = app.modeller.sketch.as_ref().unwrap();
        assert_eq!((sketch.segments[2].a, sketch.segments[2].b), (a, b), "its ends stay");
        assert!(loops(&sketch.segments).is_ok(), "{:?}", sketch.segments);
        let hint = app.sketch_hint(Language::English).unwrap();
        assert!(hint.contains("1800 mm"), "{hint}");
        // Esc puts it back; let go, the wall takes it, as one step
        app.sketch_escape();
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments, before);
        app.sketch_event(press);
        app.modeller.sketch.as_mut().unwrap().drag_grip(DVec2::new(2., 4.8));
        app.sketch_event(EditEvent::Release);
        let _ = app.update(Message::EditProfile);
        assert!(app.modeller.sketch.is_none(), "taken: {:?}", app.modeller.refusal);
        app.select_modelled(id);
        let _ = app.update(Message::EditProfile);
        let again = &app.modeller.sketch.as_ref().unwrap().segments;
        assert!(again.iter().any(|s| s.bulge != 0. && s.at(0.5).distance(DVec2::new(2., 4.8)) < 0.02), "{again:?}");
    }

    #[test]
    fn wall_edge_drag_keeps_neighbours_connected_and_can_be_cancelled() {
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::X * 4., base: 1., height: 3. };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::EditProfile);
        let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert_eq!(overlay.wall_edges.unwrap().len(), 4);
        let press = EditEvent::Press { index: overlay.points.len() + 2, add: false };
        let original = app.modeller.sketch.as_ref().unwrap().segments.clone();
        app.sketch_event(press);
        let sketch = app.modeller.sketch.as_mut().unwrap();
        sketch.drag_grip(DVec2::new(1.7, 3.5));
        sketch.drag_grip(DVec2::new(2.1, 3.25));
        assert_eq!(sketch.segments[0], original[0]);
        assert_eq!(sketch.segments[2].a, DVec2::new(4., 3.25));
        assert_eq!(sketch.segments[2].b, DVec2::new(0., 3.25));
        assert!(loops(&sketch.segments).is_ok());
        app.sketch_escape();
        app.sketch_event(EditEvent::Release);
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments, original);
        app.sketch_event(press);
        app.modeller.sketch.as_mut().unwrap().drag_grip(DVec2::new(2., 3.5));
        app.sketch_event(EditEvent::Release);
        assert!(!app.profile_moving());
        assert_eq!(app.modeller.sketch.as_ref().unwrap().segments[2].a.y, 3.5);
        app.sketch_event(EditEvent::Press { index: 2, add: false });
        let sketch = app.modeller.sketch.as_mut().unwrap();
        sketch.drag_grip(DVec2::new(0., 3.5));
        sketch.drag_grip(DVec2::new(3., 3.5));
        assert_eq!(sketch.segments[2], Segment::line(DVec2::new(3., 3.5), DVec2::new(0., 3.5)));
        app.sketch_event(EditEvent::Release);
        app.sketch_key('l');
        app.sketch_key('i');
        assert!(app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap().wall_edges.unwrap().is_empty());
    }

    #[test]
    fn tab_edits_the_elevation_and_the_same_wall_reopens_in_ifcx() {
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::X * 4.0, base: 1.0, height: 3.0 };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::EditProfile);
        let sketch = app.modeller.sketch.as_mut().unwrap();
        assert_eq!(sketch.lift(DVec2::new(4.0, 3.0)), DVec3::new(4.0, 0.0, 4.0));
        sketch.segments[1].b.y = 2.0;
        sketch.segments[2].a.y = 2.0;
        sketch.segments.extend(rectangle(DVec2::new(1.0, 0.5), DVec2::new(2.0, 1.5)));
        let _ = app.update(Message::EditProfile);
        assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
        let volume = app.modeller.model.evaluate(id).unwrap()[0].solid.volume();
        assert!((volume - 1.8).abs() < 1e-6, "{volume}");
        let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "wall.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name: "wall.ifcx".into(), data: std::sync::Arc::new(bytes) };
        let mut back = modelling();
        back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap()));
        back.select_modelled(id);
        let _ = back.update(Message::EditProfile);
        assert_eq!(back.modeller.sketch.as_ref().unwrap().segments.len(), 8);
        let _ = back.update(Message::Escape);
        let wall = back.modeller.model.get(id).unwrap();
        assert_eq!(wall.wall_profile.len(), 1, "only the sloped outline belongs to the profile");
        let Shape::Planar(planar) = wall.shape_in_project(&back.modeller.model.grid) else { panic!() };
        assert_eq!(planar.openings.len(), 1, "the rectangular opening stays editable after import");
        let opening = planar.openings[0];
        assert_eq!((opening.along, opening.sill, opening.width, opening.height), (1., 0.5, 1., 1.));
        let restored = back.modeller.model.evaluate(id).unwrap()[0].solid.volume();
        assert!((restored - volume).abs() < 1e-6);
    }

    #[test]
    fn tab_follows_the_roof_plane_and_preserves_its_slope() {
        let (mut app, id) = floor();
        let mut host = app.modeller.model.get(id).unwrap().clone();
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, slope, .. }, .. }) = &mut host.shape else { panic!() };
        *role = bim_core::SlabRole::Roof;
        *slope = Some(bim_core::Slope { edge: 0, angle: PI / 4.0 });
        app.modeller.model.replace(host).unwrap();
        app.show_modelled();
        app.select_modelled(id);
        let _ = app.update(Message::EditProfile);
        assert!(app.sketch_hint(Language::English).unwrap().contains("roof"));
        let overlay = app.sketch_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert!((overlay.points[2].z - 3.0).abs() < 1e-5);
        let sketch = app.modeller.sketch.as_mut().unwrap();
        sketch.segments[1].b.x = 5.0;
        sketch.segments[2].a.x = 5.0;
        let _ = app.update(Message::EditProfile);
        assert_eq!(slab_of(&app, id).0[2].x, 5.0);
        let _ = app.update(Message::EditProfile);
        assert!(app.modeller.sketch.as_ref().unwrap().rise.is_some());
    }

    #[test]
    fn tr_trims_a_profile_without_switching_to_rectangle_and_starts_plan_trim() {
        use crate::product::Product;
        use crate::shell::{Msg, Studio};
        use iced::keyboard::{Key, Modifiers, key::Named};
        use openaec_ui::keyboard::KeyPress;
        let (app, floor) = floor();
        let mut studio = Studio::new(app);
        studio.set_product(Product::Modeller);
        studio.app.select_modelled(floor);
        let _ = studio.update(Msg::App(Message::EditProfile));
        let press = |s: &mut Studio, key| {
            let _ = s.update(Msg::Key(KeyPress { key, modifiers: Modifiers::empty() }));
        };
        let tool = |s: &Studio| s.app.modeller.sketch.as_ref().unwrap().tool;
        press(&mut studio, Key::Character("T".into()));
        assert_eq!(studio.app.modeller.sketch.as_ref().unwrap().pending, Some('t'));
        press(&mut studio, Key::Character("r".into()));
        assert_eq!(tool(&studio), SketchTool::Trim);
        click(&mut studio.app, 2., 0.);
        assert_eq!(studio.app.modeller.sketch.as_ref().unwrap().segments.len(), 3);
        press(&mut studio, Key::Named(Named::Escape));
        press(&mut studio, Key::Character("t".into()));
        press(&mut studio, Key::Named(Named::Escape));
        assert_eq!(tool(&studio), SketchTool::Pick);
        press(&mut studio, Key::Character("r".into()));
        press(&mut studio, Key::Character("c".into()));
        assert_eq!(tool(&studio), SketchTool::Rectangle);
        let _ = studio.update(Msg::App(Message::SketchCancel));
        let level = std::sync::Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
        let _ = studio.update(Msg::App(Message::NewPlan(level)));
        for key in ["t", "r"] {
            press(&mut studio, Key::Character(key.into()));
        }
        assert_eq!(studio.app.modeller.pair_edit.as_ref().unwrap().kind, crate::app::drawn_edit::PairKind::Trim);
    }
}

pub mod slab_handles {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::slab_handles::*;
    use suite_modeller::edit::{EditEvent};
    use crate::app::App;
    use bim_core::element::PlanarForm;
    use bim_core::{ElementId, PlanarDef, Shape, SystemDef};
    use glam::{DVec2, DVec3};
    use iced::Color;

    use super::modeller_lib::modelling;


    use crate::app::Message;

    use crate::viewport::camera::ViewPreset;

    pub fn slab_shape(outline: &[(f64, f64)], top: f64, thickness: f64) -> Shape {
        let outline = outline.iter().map(|&(x, y)| DVec2::new(x, y)).collect();
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness, openings: Vec::new(), build_up: None })
    }

    pub fn parts(shape: &Shape) -> (Vec<DVec2>, f64, f64) {
        let (outline, top, thickness) = slab(shape).unwrap();
        (outline, top, thickness)
    }

    /// A floor 4 × 3 m, its top at 3 m, 0.25 m thick, selected, seen from above.
    pub fn floor_selected() -> (App, ElementId) {
        let mut app = modelling();
        let id = app.add_element("Floor", None, slab_shape(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)], 3.0, 0.25)).unwrap();
        app.keep_model_history();
        app.select_modelled(id);
        (app, id)
    }

    pub fn now(app: &App, id: ElementId) -> (Vec<DVec2>, f64, f64) {
        parts(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid))
    }

    /// Drags `handle` of the selected floor to under scene point `to` and lets go.
    pub fn drag(app: &mut App, id: ElementId, handle: SlabHandle, to: DVec3) {
        let index = app.slab_grips(id).iter().position(|(h, _)| *h == handle).expect("the grip shows");
        let (sx, sy) = app.on_screen(to, 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    }

    pub fn close(a: &[DVec2], b: &[(f64, f64)]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(p, &(x, y))| (*p - DVec2::new(x, y)).length() < 1e-9)
    }

    const RECT: [(f64, f64); 4] = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];

    /// A floor of hollow-core slabs, 3.6 m of line along y = 0 and 6 m wide, its top at 3 m,
    /// selected, seen from above.
    pub fn lying_selected() -> (App, ElementId) {
        let mut app = modelling();
        let library = bim_library::Library::starter();
        let generic = SystemDef { start: DVec2::ZERO, end: DVec2::new(3.6, 0.0), base: 3.0, height: 6.0, spacing: DVec2::new(1.2, 6.0), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let floor = generic.laid(library.system_type("system.hollow-core-260").unwrap()).unwrap();
        let id = app.add_element("Floor", None, Shape::System(floor)).unwrap();
        app.keep_model_history();
        app.select_modelled(id);
        (app, id)
    }

    pub fn lying(app: &App, id: ElementId) -> SystemDef {
        let Shape::System(s) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!("a system") };
        s
    }

    #[test]
    fn a_selected_slab_has_a_grip_on_every_edge_and_dragging_one_moves_the_edge() {
        let (mut app, id) = floor_selected();
        // from above: the four edges; the top and the underside go the way the view looks
        let grips = app.slab_grips(id);
        assert_eq!(grips.iter().map(|(h, _)| *h).collect::<Vec<_>>(), (0..4).map(SlabHandle::Edge).collect::<Vec<_>>());
        assert!((grips[1].1 - DVec3::new(4.0, 1.5, 2.875)).length() < 1e-9);
        let overlay = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
        assert_eq!(overlay.points.len(), 4);
        assert_eq!(overlay.lines.as_ref().map(Vec::len), Some(4));
        // the east edge a metre out; the cursor off its line counts for nothing
        drag(&mut app, id, SlabHandle::Edge(1), DVec3::new(5.0, 2.6, 0.0));
        assert!(close(&now(&app, id).0, &[(0.0, 0.0), (5.0, 0.0), (5.0, 3.0), (0.0, 3.0)]), "{:?}", now(&app, id).0);
        assert!(app.modeller.slab_drag.is_none());
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
        let _ = app.update(Message::Undo);
        assert!(close(&now(&app, id).0, &RECT), "one step back");
    }

    #[test]
    fn in_a_section_the_side_of_a_floor_is_dragged() {
        let (mut app, id) = floor_selected();
        app.camera.set_preset(ViewPreset::Front);
        // from the front: the two sides the view cuts, the top and the underside
        let shown: Vec<SlabHandle> = app.slab_grips(id).iter().map(|(h, _)| *h).collect();
        assert_eq!(shown, vec![SlabHandle::Edge(1), SlabHandle::Edge(3), SlabHandle::Top]);
        drag(&mut app, id, SlabHandle::Edge(1), DVec3::new(5.0, 0.0, 2.9));
        assert!(close(&now(&app, id).0, &[(0.0, 0.0), (5.0, 0.0), (5.0, 3.0), (0.0, 3.0)]), "{:?}", now(&app, id).0);
        // the top up 0.2 m: the whole floor goes up, as thick as it was (its thickness is its type's)
        app.select_modelled(id);
        drag(&mut app, id, SlabHandle::Top, DVec3::new(1.0, 0.0, 3.2));
        let (_, top, thickness) = now(&app, id);
        assert!((top - 3.2).abs() < 1e-9 && (thickness - 0.25).abs() < 1e-9, "{top} {thickness}");
    }

    #[test]
    fn a_floor_has_no_grip_on_its_underside_and_an_edge_pushed_through_is_refused() {
        let (mut app, id) = floor_selected();
        app.camera.set_preset(ViewPreset::Front);
        assert_eq!(app.slab_grips(id).len(), 3, "two sides and the top");
        // an edge pushed through the far side: the outline would cross itself
        app.camera.set_preset(ViewPreset::Top);
        drag(&mut app, id, SlabHandle::Edge(1), DVec3::new(-2.0, 1.5, 0.0));
        assert!(app.modeller.refusal.is_some());
        assert!(close(&now(&app, id).0, &RECT));
    }

    #[test]
    fn a_top_near_a_level_goes_to_it_and_esc_drops_a_drag() {
        let (mut app, id) = floor_selected();
        let _ = app.document.add_level("Level 1", 3.3);
        app.camera.set_preset(ViewPreset::Front);
        drag(&mut app, id, SlabHandle::Top, DVec3::new(2.0, 0.0, 3.26));
        assert!((now(&app, id).1 - 3.3).abs() < 1e-9, "{}", now(&app, id).1);
        app.select_modelled(id);
        let index = app.slab_grips(id).iter().position(|(h, _)| *h == SlabHandle::Edge(1)).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        assert!(app.modeller.slab_drag.is_some());
        let _ = app.update(Message::Escape);
        assert!(app.modeller.slab_drag.is_none());
        assert!(close(&now(&app, id).0, &RECT));
        assert_eq!(app.selected_modelled(), vec![id], "the floor stays selected");
    }

    #[test]
    fn a_lying_system_has_a_grip_on_each_side_and_they_keep_it_a_rectangle() {
        let (mut app, id) = lying_selected();
        let shown: Vec<SlabHandle> = app.slab_grips(id).into_iter().map(|(h, _)| h).collect();
        assert_eq!(shown, (0..4).map(SlabHandle::Edge).collect::<Vec<_>>(), "from above: its four sides");
        let near = |a: DVec2, x: f64, y: f64| (a - DVec2::new(x, y)).length() < 1e-9;
        // the far side: it reaches farther, its line stays
        drag(&mut app, id, SlabHandle::Edge(2), DVec3::new(1.8, 7.2, 3.0));
        let s = lying(&app, id);
        assert!(near(s.start, 0.0, 0.0) && near(s.end, 3.6, 0.0) && (s.height - 7.2).abs() < 1e-9, "{s:?}");
        // the side on its line: the line goes along, the far side stays
        drag(&mut app, id, SlabHandle::Edge(0), DVec3::new(1.8, -1.2, 3.0));
        let s = lying(&app, id);
        assert!(near(s.start, 0.0, -1.2) && near(s.end, 3.6, -1.2) && (s.height - 8.4).abs() < 1e-9, "{s:?}");
        // its ends: the line longer at either one
        drag(&mut app, id, SlabHandle::Edge(1), DVec3::new(4.8, 3.0, 3.0));
        drag(&mut app, id, SlabHandle::Edge(3), DVec3::new(-1.2, 3.0, 3.0));
        let s = lying(&app, id);
        assert!(near(s.start, -1.2, -1.2) && near(s.end, 4.8, -1.2) && (s.height - 8.4).abs() < 1e-9, "{s:?}");
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
    }

    #[test]
    fn a_lying_system_dragged_through_itself_is_refused_and_its_top_moves_all_of_it() {
        let (mut app, id) = lying_selected();
        let before = lying(&app, id);
        drag(&mut app, id, SlabHandle::Edge(2), DVec3::new(1.8, -3.0, 3.0));
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotPositive));
        assert_eq!(lying(&app, id), before, "nothing changed");
        // in an elevation the top shows, and no underside: its type makes its thickness
        app.select_modelled(id);
        app.camera.set_preset(ViewPreset::Front);
        let shown: Vec<SlabHandle> = app.slab_grips(id).into_iter().map(|(h, _)| h).collect();
        assert!(shown.contains(&SlabHandle::Top) && shown.iter().all(|h| matches!(h, SlabHandle::Top | SlabHandle::Edge(_))), "{shown:?}");
        drag(&mut app, id, SlabHandle::Top, DVec3::new(1.8, 0.0, 3.5));
        let s = lying(&app, id);
        assert!((s.base - 3.5).abs() < 1e-9 && (s.height - 6.0).abs() < 1e-9, "{s:?}");
    }
}

pub mod snaps {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::snaps::*;
    use crate::app::App;





    use glam::DVec3;

    #[test]
    fn a_floor_plan_looks_straight_down_even_when_empty_and_does_not_turn_and_the_origin_snaps() {
        let mut app = App::default();
        app.modeller.in_modeller = true;
        app.new_model("Level 0");
        // a floor plan of its level, opened: from above, flat, also with nothing in it yet
        let level = app.document.levels()[0].path.clone();
        let plan = app.document.add_plan(&level).expect("a plan");
        let _ = app.update(crate::app::Message::OpenPlan(plan.into()));
        app.finish_animation();
        assert!(app.camera.ortho, "a plan is flat");
        assert!(app.camera.pitch.to_degrees() > 89.0, "from above: {}", app.camera.pitch.to_degrees());
        assert!(app.fixed_view());
        // a drag that would turn it moves it instead
        let (yaw, pitch, target) = (app.camera.yaw, app.camera.pitch, app.camera.target);
        app.orbit_drag(40.0, 25.0);
        assert_eq!((app.camera.yaw, app.camera.pitch), (yaw, pitch));
        assert_ne!(app.camera.target, target);
        // nor do the views of the cube (keys 1 to 7, Home) turn it
        for preset in [crate::viewport::camera::ViewPreset::Right, crate::viewport::camera::ViewPreset::Iso] {
            let _ = app.update(crate::app::Message::Preset(preset));
            app.finish_animation();
            assert_eq!((app.camera.yaw, app.camera.pitch), (yaw, pitch), "{preset:?}");
        }
        // the Grid tool lands on the origin from near it
        app.toggle_grid_tool();
        let (w, h) = (800.0, 600.0);
        let near = DVec3::new(0.04, -0.03, 0.0);
        let (x, y) = app.on_screen(near, w, h).unwrap();
        assert_eq!(app.snapped_as(near, x, y, w, h), (DVec3::ZERO, Some(Snap::Grid)));
    }
}

pub mod spaces {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::spaces::*;
    use crate::app::App;
    use glam::{DVec2};
    use iced::{Color};

    use super::modeller_lib::{click, modelling};

    use suite_modeller::ModelTool;


    pub fn wall(a: (f64, f64), b: (f64, f64)) -> Bound {
        Bound { a: DVec2::new(a.0, a.1), b: DVec2::new(b.0, b.1), half: 0.1, reach: 0.1 }
    }

    pub fn areas(bounds: &[Bound]) -> Vec<f64> {
        let mut areas: Vec<f64> = regions(bounds).iter().map(|r| (signed_area(r) * 1e6).round() / 1e6).collect();
        areas.sort_by(f64::total_cmp);
        areas
    }

    #[test]
    fn a_ceiling_is_sketched_from_its_button_or_made_by_a_click_in_a_room() {
        use bim_core::element::PlanarForm;
        use bim_core::{PlanarDef, Shape, SlabRole};
        use crate::app::Message;
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0), (0.0, 0.0)] {
            click(&mut app, x, y);
        }
        app.set_model_tool(None);
        let walls = app.modeller.model.len();
        // Automatic ceiling: a click outside every room makes nothing, one in the room its ceiling
        let _ = app.update(Message::CeilingRoomTool);
        assert!(app.modeller.ceiling_room && app.ceiling_room_hint(openaec_ui::Language::English).is_some());
        click(&mut app, 9.0, 2.0);
        assert_eq!(app.modeller.model.len(), walls);
        click(&mut app, 3.0, 2.0);
        assert_eq!(app.modeller.model.len(), walls + 1);
        assert!(app.modeller.ceiling_room, "on for the next room");
        let grid = app.modeller.model.grid;
        let ceiling = app.modeller.model.iter().find_map(|e| match e.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, role: SlabRole::Ceiling, .. }, .. }) => Some((outline, top)),
            _ => None,
        }).expect("a ceiling");
        // along the faces of the walls, at the ceiling height above the level
        let (lo, hi) = ceiling.0.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
        assert!(((hi.x - lo.x) - 5.8).abs() < 1e-6 && ((hi.y - lo.y) - 3.8).abs() < 1e-6, "{lo} {hi}");
        assert!((ceiling.1 - suite_modeller::sketch::CEILING_HEIGHT).abs() < 1e-9, "{}", ceiling.1);
        // Esc ends it; one step takes the ceiling back
        let _ = app.update(Message::Escape);
        assert!(!app.modeller.ceiling_room);
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.len(), walls);
        // the Ceiling button: the sketch of a new slab that is a ceiling
        let _ = app.update(Message::CeilingTool("Ceiling"));
        assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some()));
        assert_eq!(app.modeller.placement.of(ModelTool::Slab).role, SlabRole::Ceiling);
    }

    #[test]
    fn the_walls_drawn_give_spaces_that_follow_them() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0), (0.0, 0.0)] {
            click(&mut app, x, y);
        }
        app.set_model_tool(None);
        let spaces = app.spaces();
        assert_eq!(spaces.len(), 1);
        assert_eq!(spaces[0].name, "Space 1");
        assert!((spaces[0].area - 5.8 * 3.8).abs() < 1e-9, "{}", spaces[0].area);
        let labels = app.space_labels(Color::BLACK).expect("a label");
        assert_eq!(labels.labels[0].1, "Space 1\n22.04 m²");
        // a wall moved, the space is what the walls close in now: the east wall a metre out
        app.select_modelled(bim_core::ElementId(2));
        assert!(app.set_temp_dim(0, 7.0), "the east wall 7 m from the west wall");
        assert!((app.spaces()[0].area - 6.8 * 3.8).abs() < 1e-9, "{}", app.spaces()[0].area);
        // the model shown holds the space as an element of its own, on a layer switched off
        let scene = app.model.clone().unwrap();
        let k = scene.layers.iter().position(|l| l.name == SPACE_LAYER).expect("a layer of spaces");
        assert!(scene.layers[k].hidden && !app.visible[k]);
        assert_eq!(scene.layers[k].elements.len(), 1);
        let props = scene.element_props(scene.layers[k].elements[0].0);
        let prop = |key: &str| props.iter().find(|(p, _)| p == key).map(|(_, v)| v.as_str());
        assert_eq!((prop("Name"), prop("class"), prop("Area"), prop("Volume")), (Some("Space 1"), Some("IfcSpace"), Some("25.84 m²"), Some("67.18 m³")));
        // the Project tab lists it with its area; its row selects it
        let _ = app.update(crate::app::Message::Browser(suite_modeller::browser::BrowserMessage::Space(0)));
        let picked = app.sel.primary();
        assert!(matches!(picked, Some(crate::selection::Pickable::Element(e)) if scene.element_props(e).iter().any(|(k, v)| k == "Name" && v == "Space 1")), "{picked:?}");
        app.sel.set(None);
        // a name typed for it is its own: the plan, the list and the files say it
        let _ = app.update(crate::app::Message::Browser(suite_modeller::browser::BrowserMessage::Space(0)));
        assert_eq!(app.selected_space(), Some(0));
        assert!(app.selected_modelled().is_empty() && app.space_properties(crate::theme::ThemeKind::Light.palette(), openaec_ui::Language::English).is_some());
        let _ = app.update(crate::app::Message::SpaceName("Living room".into()));
        let _ = app.update(crate::app::Message::SpaceNameDone);
        assert_eq!(app.spaces()[0].name, "Living room");
        assert_eq!(app.selected_space(), Some(0), "it stays selected while its name is typed");
        let scene = app.model.clone().unwrap();
        // an IFC file says it as a space, an IFCX file too; read again, the project makes it anew
        let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document, "house.ifc").unwrap()).unwrap();
        assert!(ifc.contains("IFCSPACE("), "the space is in the IFC file");
        let ifcx = crate::export::to_bytes(&scene, &app.document, "house.ifcx").unwrap();
        assert!(String::from_utf8_lossy(&ifcx).contains("IfcSpace"));
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: std::sync::Arc::new(ifcx) };
        let read = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap();
        assert!(read.layers.iter().all(|l| l.indices.is_empty()), "a space is no mesh of the file's own");
        assert!(ifc.contains("Living room"));
        let mut back = App::default();
        back.set_model(std::sync::Arc::new(read));
        assert_eq!(back.spaces().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Living room"], "the file keeps the name");
        // without a name it has its number again
        app.name_space(0, "");
        assert_eq!(app.spaces()[0].name, "Space 1");
        app.sel.set(None);
        // a floor plan says its spaces itself, and draws the swing of a door standing on it
        let level = app.document.levels()[0].path.clone();
        let plan = app.document.add_plan(&level).unwrap();
        app.set_model_tool(Some((ModelTool::Door, "Door")));
        click(&mut app, 3.0, 0.0);
        app.set_model_tool(None);
        let tags: Vec<String> = app.document.view_tags(&plan).iter().map(|n| n.text.clone()).collect();
        assert_eq!(tags, ["Space 1", "25.84 m²"]);
        // a tag dragged on the plan stays where it was put, name and area together, as one step
        let ats = |app: &App| app.document.view_tags(&plan).iter().map(|n| n.at).collect::<Vec<_>>();
        let made = ats(&app);
        let to = [made[0][0] + 1.0, made[0][1] + 0.5];
        let _ = app.update(crate::app::Message::MoveNote(plan.as_str().into(), 0, to));
        let near = |a: [f64; 2], b: [f64; 2]| DVec2::from(a).distance(b.into()) < 1e-9;
        assert!(near(ats(&app)[0], to) && near(ats(&app)[1], [made[1][0] + 1.0, made[1][1] + 0.5]), "{:?}", ats(&app));
        app.undo_step();
        assert!(near(ats(&app)[0], made[0]) && near(ats(&app)[1], made[1]), "{:?}", ats(&app));
        app.redo_step();
        assert!(near(ats(&app)[0], to));
        app.undo_step();
        let swing = app.document.view_symbols(&plan);
        assert_eq!(swing.len(), 15, "the leaf open (three sides of it) and the quarter circle in twelve chords");
        // the leaf stands square to the wall at the hinge on its jamb, as long as the door is
        // wide between its jambs
        let (a, b) = (DVec2::from_array(swing[0][0]), DVec2::from_array(swing[0][1]));
        assert!((a - DVec2::new(2.61, 0.0)).length() < 1e-9 && (b - DVec2::new(2.61, 0.78)).length() < 1e-9, "{a} {b}");
        // a door hung the other way is hinged on its other jamb, and opens to the same side
        app.set_model_tool(Some((ModelTool::Door, "Door")));
        app.place_opening_at(ModelTool::Door, 7.0, 4.0, 0.0, Some(true));
        app.set_model_tool(None);
        let other = app.document.view_symbols(&plan)[15..].to_vec();
        let (a, b) = (DVec2::from_array(other[0][0]), DVec2::from_array(other[0][1]));
        assert!((a - DVec2::new(7.39, 4.0)).length() < 1e-9 && (b - DVec2::new(7.39, 4.78)).length() < 1e-9, "{a} {b}");
        app.select_modelled(bim_core::ElementId(app.modeller.model.iter().map(|e| e.id.0).max().unwrap()));
        let _ = app.update(crate::app::Message::DeletePicked);
        app.sel.set(None);
        // and the plan does not cut the leaf where it stands closed
        let scene = app.model.clone().unwrap();
        assert_eq!(scene.project.symbolised.len(), 1, "the door's leaf");
        // drawn as on a sheet, the plan's drawing holds both
        let drawing = crate::drawing2d::view_drawing(&app.document, &plan, &crate::drawing::Cut::default(), &crate::drawing2d::Rules::default()).unwrap();
        assert!(drawing.texts.iter().any(|t| t.text == "Space 1") && drawing.lines.len() >= 15);
        // a wall gone, no space, and the plan says none
        app.select_modelled(bim_core::ElementId(2));
        let _ = app.update(crate::app::Message::DeletePicked);
        assert!(app.spaces().is_empty() && app.space_labels(Color::BLACK).is_none());
        assert!(app.document.view_tags(&plan).is_empty());
    }
}

pub mod structure {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::structure::*;
    use bim_core::{ElementId, LinearDef, Model, Shape};


    use bim_core::{Element, ProfileDef, TileGrid};

    use glam::DVec3;

    pub fn model() -> Model {
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        let mut add = |name: &str, grade: Option<&str>, start: DVec3, end: DVec3, profile: ProfileDef| {
            let mut e = Element::in_project(&grid, name, Some("ground".into()), Shape::Linear(LinearDef { start, end, profile, roll: 0.0, role: Default::default() }));
            e.grade = grade.map(str::to_string);
            model.add(e).unwrap()
        };
        let pile = |x: f64, y: f64| (DVec3::new(x, y, -18.93), DVec3::new(x, y, -0.93));
        let round = || ProfileDef::Circle { diameter: 0.3 };
        // two rows of piles, given out of order
        for (x, y) in [(6.0, 0.0), (0.0, 5.0), (0.0, 0.0), (6.0, 5.02)] {
            let (a, b) = pile(x, y);
            add("Pile", Some("C35/45"), a, b, round());
        }
        // a foundation beam over the lower row, its top 430 under the level, drawn from right to left
        add("Beam", Some("C30/37"), DVec3::new(6.0, 0.0, -0.68), DVec3::new(0.0, 0.0, -0.68), ProfileDef::Rectangle { width: 0.4, height: 0.5 });
        // a beam running up the sheet and a column standing on the level
        add("Beam", None, DVec3::new(3.0, 0.0, 2.6), DVec3::new(3.0, 5.0, 2.6), ProfileDef::Rectangle { width: 0.2, height: 0.4 });
        add("Column", Some("S355"), DVec3::new(3.0, 2.0, 0.0), DVec3::new(3.0, 2.0, 3.0), ProfileDef::steel("HEA 200").unwrap());
        model
    }

    /// A column that hangs under its storey and stands on the one below is no pile. Registered as
    /// one by hand it is, until it is taken out again, one step each; a column that goes into the
    /// ground is a pile by itself and offers no way out.
    #[test]
    fn a_column_of_a_storey_is_a_pile_only_when_registered_and_can_be_taken_out_again() {
        use crate::app::{App, Message};
        use bim_core::LinearKind;
        let mut app = App::default();
        app.new_model("Ground");
        let ground = app.document.levels()[0].elevation;
        let first = app.document.add_level("First", ground + 4.0).unwrap();
        let storey = app.document.levels()[first].path.clone();
        let grid = app.modeller.model.grid;
        let column = |x: f64, foot: f64, head: f64| Element::in_project(&grid, "Column", Some(storey.to_string()), Shape::Linear(LinearDef { role: Default::default(),
            start: DVec3::new(x, 0.0, ground + foot), end: DVec3::new(x, 0.0, ground + head), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0 }));
        let standing = app.modeller.model.add(column(0.0, 0.0, 3.4)).unwrap();
        let driven = app.modeller.model.add(column(5.0, -12.0, -0.5)).unwrap();
        app.show_modelled();
        app.settle_modelled();
        let kind = |app: &App, id| app.modeller.model.get(id).unwrap().linear_kind();
        assert_eq!((kind(&app, standing), kind(&app, driven)), (Some(LinearKind::Column), Some(LinearKind::Pile)));

        // with both selected there is something to register, and with that done to take out
        let switches = |app: &App| app.pile_switches(&[standing, driven], openaec_ui::Language::English).len();
        app.select_modelled(standing);
        assert_eq!((switches(&app), app.may_release_pile(app.modeller.model.get(standing).unwrap())), (1, false));
        let _ = app.update(Message::DesignatePiles);
        assert_eq!(kind(&app, standing), Some(LinearKind::Pile));
        assert_eq!(app.selected_modelled(), vec![standing], "it stays selected");
        assert_eq!((switches(&app), app.may_release_pile(app.modeller.model.get(standing).unwrap())), (1, true));
        assert!(!app.may_release_pile(app.modeller.model.get(driven).unwrap()));
        let _ = app.update(Message::ReleasePiles);
        assert_eq!(kind(&app, standing), Some(LinearKind::Column));
        let _ = app.update(Message::Undo);
        assert_eq!(kind(&app, standing), Some(LinearKind::Pile));
        let _ = app.update(Message::Redo);
        assert_eq!(kind(&app, standing), Some(LinearKind::Column));

        app.select_modelled(driven);
        let _ = app.update(Message::ReleasePiles);
        assert_eq!(kind(&app, driven), Some(LinearKind::Pile));
    }

    #[test]
    fn pile_legend_renvooi_edits_print_and_survive_ifcx_reopening() {
        use crate::app::{App, Message};
        use crate::document::PileLegendField;
        use crate::loaders::{load_with, Progress, Source};
        use std::sync::Arc;
        let mut app = App::default();
        app.new_model("Foundation");
        let level = app.document.levels()[0].path.clone();
        let grid = app.modeller.model.grid;
        let mut e = Element::in_project(&grid, "Paal", Some(level.clone()), Shape::Linear(LinearDef { role: Default::default(),
            start: DVec3::new(0.0,0.0,-3.0), end: DVec3::new(0.0,0.0,1.0),
            profile: ProfileDef::Rectangle { width: 0.29,height: 0.29 }, roll: 0.0,
        }));
        e.kind_data.pile_mut().number = Some(0);
        app.modeller.model.add(e).unwrap();
        app.show_modelled();
        let path = app.add_pile_legend(&level,"Renvooi").unwrap();
        let plan = app.document.plan(&path).unwrap();
        let key = plan.presentation["legend"]["rows"][0]["key"].as_str().unwrap().to_string();
        assert!(plan.tags.iter().any(|n| n.text == "Rapport: —"));
        for (field,value) in [(PileLegendField::Report,"Advies R-12"),(PileLegendField::Datum,"+0,20 m"),(PileLegendField::Cutoff(key),"+0,85 m NAP")] {
            let _ = app.update(Message::PileLegendField(path.as_str().into(),field,value.into()));
        }
        let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(),&app.document_now(),"fundering.ifcx").unwrap();
        let mut back = App::default();
        back.set_model(Arc::new(load_with(&Source::Bytes{name:"fundering.ifcx".into(),data:Arc::new(bytes)},&Progress::default()).unwrap()));
        let sheet = back.document.add_sheet("Fundering");
        let plan = back.document.plan(&path).unwrap();
        let (lo, hi) = plan.crop.unwrap();
        let paper = back.document.sheet(&sheet).unwrap().paper;
        let centre = back.pile_legend_centre(&sheet, &path).unwrap();
        for i in 0..2 {
            assert!((paper[i] - centre[i] - (hi[i] - lo[i]) / (2.0 * plan.scale) - 0.015).abs() < 1e-9);
        }
        back.place_on_sheet(&sheet, &path);
        back.open_doc_sheet(&sheet);
        let drawing = back.drawing_to_export().unwrap();
        for expected in ["290 × 290","Rapport: Advies R-12","Peil t.o.v. NAP: +0,20 m","+0,85 m NAP","-3,00","+1,00"] {
            assert!(drawing.texts.iter().any(|n| n.text == expected), "{expected}");
        }
    }

    #[test]
    fn the_pile_schedule_follows_the_model() {
        use suite_modeller::ModelTool;
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        use crate::app::{App, Message};
        let mut app = App::default();
        app.new_model("Level 0");
        assert!(app.schedules.is_empty());
        // a round concrete column from 18.93 under the level, 18 long: a pile
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        for message in [PlaceMessage::Kind(Some("column.concrete-round-300".into())), PlaceMessage::Grade(Some("C35/45".into())), PlaceMessage::Field(PlaceField::Offset, "-18.93".into()), PlaceMessage::Field(PlaceField::Height, "18".into())] {
            let _ = app.update(Message::Place(message));
        }
        let level = app.document.levels()[0].path.clone();
        for (x, y) in [(2.0, 0.0), (0.0, 0.0)] {
            app.model_point(ModelTool::Linear(bim_core::LinearKind::Column), "Column", Some(level.clone()), DVec3::new(x, y, 0.0));
        }
        let [schedule] = &app.schedules[..] else { panic!("{:?}", app.schedules) };
        assert_eq!((schedule.name.as_str(), schedule.columns.len(), schedule.rows.len()), ("Pile schedule", 9, 2));
        let cells = |row: usize| schedule.rows[row].cells.iter().map(|c| c.clone().unwrap()).collect::<Vec<_>>();
        assert_eq!(cells(0), ["Level 0", "1", "2000", "0", "Concrete round 300", "C35/45", "-930", "-18930", "18000"]);
        assert_eq!(cells(1)[1..4], ["2", "0", "0"]);
        // a structural plan says their numbers
        let _ = app.update(Message::NewPlanOf(level.into(), crate::document::PlanKind::Structural, "structure"));
        let plan = app.document.plans()[0].path.clone();
        let tags: Vec<&str> = app.document.view_tags(&plan).iter().map(|n| n.text.as_str()).collect();
        assert_eq!(tags, ["1", "2"]);
        // the piles gone: the schedule stays, empty
        for id in [1, 2] {
            app.select_modelled(ElementId(id));
            let _ = app.update(Message::DeletePicked);
        }
        assert_eq!((app.schedules.len(), app.schedules[0].rows.len()), (1, 0));
    }

    #[test]
    fn a_reinforced_beam_lists_its_bars_and_loses_them_again() {
        use crate::app::{App, Message};
        use bim_core::{LinearDef, Shape};
        let mut app = App::default();
        let _ = app.update(Message::NewModel("Level 0"));
        let level = app.work_plane().2;
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let id = app.add_element("Beam", level.clone(), beam).unwrap();
        let steel = app.add_element("Steel", level, Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 4.0, 3.0), end: DVec3::new(6.0, 4.0, 3.0), profile: ProfileDef::steel("IPE 300").unwrap(), roll: 0.0 })).unwrap();
        assert!(app.schedules.iter().all(|s| s.name != "Bar schedule"));
        let select = |app: &mut App, id: bim_core::ElementId| {
            let scene = app.model.clone().unwrap();
            let shown = scene.element_with_key(crate::model::ElementKey { model: 0, source: id.0 }).unwrap();
            app.sel.set(Some(crate::selection::Pickable::Element(shown)));
        };
        select(&mut app, id);
        let _ = app.update(Message::Reinforce(true));
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").expect("the bar schedule");
        let cells: Vec<Vec<String>> = listed.rows.iter().map(|r| r.cells.iter().map(|c| c.clone().unwrap_or_default()).collect()).collect();
        assert_eq!(cells[0], ["Beam 1", "1", "top", "12", "2", "straight", "", "", "5940", "10.5"]);
        assert_eq!(cells[1][..9], ["Beam 1", "2", "bottom", "16", "3", "straight", "", "", "5940"]);
        // a stirrup is cut to the length of its centre line round its five bends
        assert_eq!(cells[2][..9], ["Beam 1", "3", "stirrup", "8", "40", "stirrup", "232", "432", "1468"]);
        assert_eq!(listed.rows[0].elements, vec![id.0]);
        // for the bending shop: a line a mark, the thickest bars first
        let exchange = app.bar_exchange().expect("the bending schedule");
        let lines: Vec<&str> = exchange.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("@p1@l5940@n3@") && lines[0].contains("@d16@gB500B@") && lines[2].contains("@p3@l1520@n40@") && lines[2].contains("@Gl80@w135@l240@w90@l440@w90@l240@w90@l440@w135@l80@w0@C"), "{exchange}");
        // a beam longer than the bars are delivered in: its bars are pieces that lap (4a, 4b)
        let long = app.add_element("Long", app.work_plane().2, Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 8.0, 3.0), end: DVec3::new(20.0, 8.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 })).unwrap();
        select(&mut app, long);
        let _ = app.update(Message::Reinforce(true));
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
        let of_long: Vec<Vec<String>> = listed.rows.iter().filter(|r| r.elements == vec![long.0]).map(|r| r.cells[1..5].iter().chain(&r.cells[8..9]).map(|c| c.clone().unwrap_or_default()).collect()).collect();
        // top bars Ø12, held poorly: a lap of 1.5 × 613 mm, in whole centimetres 920
        assert_eq!(of_long[..2], [["4a", "top", "12", "2", "12000"], ["4b", "top", "12", "2", "8860"]], "{of_long:?}");
        assert!(of_long[2][0] == "5a" && of_long[4][..2] == ["6", "stirrup"], "{of_long:?}");
        // the rules of the project: bars delivered 16 m long, a quarter of them lapped at one place
        let rules = app.document.bar_rules();
        let _ = app.update(Message::BarRules(bim_core::reinforcement::detailing::Detailing { stock: 16.0, lapped: 0.25, ..rules }));
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
        let top: Vec<String> = listed.rows.iter().filter(|r| r.elements == vec![long.0]).take(2).map(|r| r.cells[8].clone().unwrap_or_default()).collect();
        // a lap of 613 mm, in whole centimetres 620: 16 m and 19.94 - 16 + 0.62
        assert_eq!(top, ["16000", "4560"]);
        // they are kept with the file, and rules that cannot be are not taken
        assert!(serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap().contains(r#""bar_rules":{"fck":30.0,"fyk":500.0,"lapped":0.25,"stock":16.0}"#));
        let _ = app.update(Message::BarRules(bim_core::reinforcement::detailing::Detailing { stock: 0.0, ..rules }));
        assert_eq!(app.document.bar_rules().stock, 16.0);
        let _ = app.update(Message::BarRules(rules));
        select(&mut app, long);
        let _ = app.update(Message::Reinforce(false));
        assert!(app.modeller.model.get(long).unwrap().reinforcement.is_none());
        // an I section takes none
        select(&mut app, steel);
        let _ = app.update(Message::Reinforce(true));
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotRectangular));
        assert!(app.modeller.model.get(steel).unwrap().reinforcement.is_none());
        // taken away again: the schedule stays, empty
        select(&mut app, id);
        let _ = app.update(Message::Reinforce(false));
        assert!(app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap().rows.is_empty());
    }

    #[test]
    fn a_hollow_core_floor_is_marked_plank_by_plank_and_listed() {
        use crate::app::{App, Message};
        use bim_core::SystemDef;
        use glam::DVec2;
        let mut app = App::default();
        let _ = app.update(Message::NewModel("Level 0"));
        let level = app.work_plane().2;
        let path = level.clone().unwrap();
        // 4.2 m wide (three planks of 1200 and a narrow one) spanning 6 m
        let t = app.library.system_type("system.hollow-core-200").unwrap().clone();
        let generic = SystemDef { grid: None, start: DVec2::ZERO, end: DVec2::new(4.2, 0.0), base: t.lying.unwrap(), height: 6.0, spacing: DVec2::splat(0.6), member: DVec2::new(0.045, 0.14), panel: 0.012, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
        let floor = app.add_element("Floor", level, Shape::System(generic.clone().laid(&t).unwrap())).unwrap();
        // a second floor beside it, spanning 4 m: other planks, another mark
        let short = SystemDef { start: DVec2::new(5.0, 0.0), end: DVec2::new(7.4, 0.0), height: 4.0, ..generic.clone() };
        app.add_element("Floor", app.work_plane().2, Shape::System(short.laid(&t).unwrap())).unwrap();
        let planks = planks(&app.modeller.model, &app.library, &path);
        // Standard-width planks are 3 apart at their foot, and a narrower one closes the floor.
        let first: Vec<&Plank> = planks.iter().filter(|p| p.floor == floor).collect();
        assert_eq!(first.len(), 4, "{planks:?}");
        assert_eq!(first.iter().map(|p| p.sizes).collect::<Vec<_>>(), [[6000,1197,200],[6000,1197,200],[6000,1197,200],[6000,599,200]]);
        assert!(first.iter().all(|p| (p.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9) && first[1].mark == first[2].mark);
        // one laid askew has the same planks, each named along the way it spans
        {
            let on = |x: f64, y: f64| DVec2::new(20.0, 0.0) + DVec2::from_angle(0.5).rotate(DVec2::new(x, y));
            let mut other = App::default();
            let _ = other.update(Message::NewModel("Level 0"));
            let level = other.work_plane().2;
            let askew = SystemDef { start: on(0.0, 0.0), end: on(4.2, 0.0), ..generic.clone() };
            other.add_element("Floor", level.clone(), Shape::System(askew.laid(&t).unwrap())).unwrap();
            let own = suite_modeller::structure::planks(&other.modeller.model, &other.library, &level.unwrap());
            let mut sizes: Vec<_> = own.iter().map(|p| p.sizes).collect();
            sizes.sort();
            // (the narrow one is 598.5 wide, which rounds either way)
            assert!(matches!(sizes[..], [[6000, 598 | 599, 200], [6000, 1197, 200], [6000, 1197, 200], [6000, 1197, 200]]), "{sizes:?}");
            assert!(own.iter().all(|p| (p.angle - (0.5 - std::f64::consts::FRAC_PI_2)).abs() < 1e-9), "{own:?}");
            let foot = own.iter().map(|p| (p.at - on(0.0, 0.0)).dot(DVec2::from_angle(0.5))).fold(f64::INFINITY, f64::min);
            assert!((0.25..0.7).contains(&foot), "{foot}");
        }
        let other: Vec<&Plank> = planks.iter().filter(|p| p.floor != floor).collect();
        assert!(!other.is_empty() && other.iter().all(|p| p.sizes[0] == 4000 && p.mark != first[0].mark), "{planks:?}");
        // whole and narrow of 6 m, and whole of 4 m
        assert_eq!(planks.iter().map(|p| p.mark).collect::<std::collections::BTreeSet<_>>(), [1, 2, 3].into(), "{planks:?}");
        // a wide-slab floor: its planks of 60 count, its joints and its topping do not
        let wide = app.library.system_type("system.wide-slab-200").unwrap().clone();
        let slab = SystemDef { start: DVec2::new(10.0, 0.0), end: DVec2::new(14.8, 0.0), ..generic.clone() };
        let slab = app.add_element("Floor", app.work_plane().2, Shape::System(slab.laid(&wide).unwrap())).unwrap();
        let planks = suite_modeller::structure::planks(&app.modeller.model, &app.library, &path);
        let wide: Vec<&Plank> = planks.iter().filter(|p| p.floor == slab).collect();
        assert!(wide.len() == 2 && wide.iter().all(|p| p.sizes[2] == 60 && p.sizes[1] > 2000), "{wide:?}");
        // the plan says each plank's mark and length; the schedule counts them
        let notes = tags(&app.modeller.model, &app.library, &path, 0.0, 100.0, "top");
        assert_eq!(notes.iter().filter(|n| n.text.starts_with('P')).count(), planks.len());
        let listed = app.schedules.iter().find(|s| s.name == "Precast schedule").expect("the precast schedule");
        let number: usize = listed.rows.iter().map(|r| r.cells[6].as_deref().unwrap().parse::<usize>().unwrap()).sum();
        assert_eq!(number, planks.len());
        assert_eq!(listed.rows.iter().map(|r| r.cells[1].as_deref().unwrap()).collect::<Vec<_>>(), (1..=planks.iter().map(|p| p.mark).max().unwrap()).map(|n| format!("P{n}")).collect::<Vec<_>>());
        assert!(listed.rows.iter().any(|r| r.elements == vec![floor.0]));
        // the plan may say how each field spans instead: its outline, an arrow and what it is
        app.keep_model_history();
        let _ = app.update(Message::NewPlanOf(path.as_str().into(), crate::document::PlanKind::Structural, "structure"));
        let plan = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::Structural).unwrap().path.clone();
        app.keep_model_history();
        let _ = app.update(Message::OpenPlan(plan.as_str().into()));
        let said = |app: &App| app.document.view_tags(&plan).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
        assert_eq!((said(&app).len(), app.document.view_symbols(&plan).len()), (planks.len(), 0));
        // the cores of its planks are not dashed as what lies under a floor is (these floors lie 3 m
        // over their level)
        let _ = app.update(Message::ViewField(crate::app::common::view_props::ViewField::Cut, "4000".into()));
        app.cut_view(&plan);
        assert!(!app.cuts[&plan].below.is_empty() && app.cuts[&plan].hidden.is_empty(), "{}", app.cuts[&plan].hidden.len());
        let _ = app.update(Message::ViewField(crate::app::common::view_props::ViewField::FloorNames, "span".into()));
        app.cut_view(&plan);
        assert!(app.cuts[&plan].below.is_empty() && app.cuts[&plan].hidden.is_empty(), "nor are its joints drawn");
        let spans = said(&app);
        assert_eq!(spans.len(), 3, "{spans:?}");
        assert!(spans.iter().filter(|t| t.contains("200")).count() == 3 && spans.iter().all(|t| !t.starts_with('P')), "{spans:?}");
        let lines = app.document.view_symbols(&plan).to_vec();
        assert_eq!(lines.len(), 3 * 7, "four sides, an arrow and its two barbs each");
        // the arrow of the first: along the 6 m it spans, over seven tenths of that
        let long = |[a, b]: &[[f64; 2]; 2]| (b[0] - a[0], b[1] - a[1]);
        assert!(lines.iter().map(long).any(|(x, y)| x.abs() < 1e-9 && (y - 4.2).abs() < 1e-9), "{lines:?}");
        // the loads typed for two floors at once stand in the field of each, one step to take back
        {
            use crate::app::modeller::element_props::ElementField;
            use bim_core::FloorLoad;
            app.select_modelled_all(&[floor, slab]);
            app.keep_model_history();
            let _ = app.update(Message::ElementField(ElementField::Load(FloorLoad::Imposed), "4".into()));
            let with = |app: &App, line: &str| said(app).iter().filter(|t| t.lines().any(|own| own == line)).count();
            assert_eq!((with(&app, "imposed 4 kN/m²"), app.selected_modelled().len()), (2, 2), "{:?}", said(&app));
            let _ = app.update(Message::ElementField(ElementField::Load(FloorLoad::Finish), "1,2".into()));
            assert_eq!((with(&app, "imposed 4 kN/m²"), with(&app, "finish 1.2 kN/m²")), (2, 2), "{:?}", said(&app));
            assert!(app.floor_load_rows(app.theme.palette(), openaec_ui::Language::English).is_some());
            let _ = app.update(Message::Undo);
            assert_eq!((with(&app, "imposed 4 kN/m²"), with(&app, "finish 1.2 kN/m²")), (2, 0), "{:?}", said(&app));
            let _ = app.update(Message::Undo);
            assert_eq!(said(&app), spans);
        }
        let _ = app.update(Message::Undo);
        assert_eq!(said(&app).len(), planks.len(), "one step back");
    }
}

pub mod take_over {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::take_over::*;
    use crate::app::{App};
    use crate::model::Model;
    use crate::selection::Pickable;
    use bim_core::element::PlanarForm;
    use bim_core::{Element, LinearDef, PlanarDef, ProfileDef, Shape};
    use glam::{DVec3};
    use std::sync::Arc;


    use suite_modeller::edit::{edit_points, EditEvent};

    use crate::app::Message;

    use crate::model::ElementKey;

    use glam::Vec3;

    use iced::Color;

    use std::path::PathBuf;

    /// The app with the house open, seen from the top (10 px per metre, the origin in the middle
    /// of 1000 × 800), in the Modeller.
    pub fn opened() -> App {
        let mut app = App::default();
        app.set_model(house());
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app.modeller.in_modeller = true;
        app
    }

    pub fn select(app: &mut App, id: u64) {
        app.click(Some(Pickable::Element(id)), false);
    }

    /// Drags grip `index` of the selected wall to scene point (x, y) on the floor.
    pub fn drag(app: &mut App, index: usize, x: f64, y: f64) {
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Edit(EditEvent::Drag { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
    }

    /// A file with a concrete beam (21) along x, a column (22) and a floor (23).
    pub fn frame() -> Arc<Model> {
        let with = |mut layer: crate::model::Layer, props: &str| {
            let id = layer.elements[0].0;
            layer.name = "Structure".into();
            layer.props = vec![(id, props.into())];
            layer
        };
        let layers = vec![
            with(boxed(21, [0.0, 5.0, 2.5], [6.0, 5.3, 3.0]), r#"{"IfcType":"IfcBeam","type":"Concrete beam 300x500"}"#),
            with(boxed(22, [10.0, 0.0, 0.0], [10.4, 0.4, 3.0]), r#"{"IfcType":"IfcColumn","type":"Column 400x400"}"#),
            with(boxed(23, [0.0, 0.0, -0.2], [6.0, 4.0, 0.0]), r#"{"IfcType":"IfcSlab","type":"Floor 200"}"#),
        ];
        let mut model = Model::new(std::path::PathBuf::from("C:/work/frame.ifc"), "IFC", layers);
        model.project.levels = vec![("Level 0".into(), 0.0)];
        Arc::new(model)
    }

    #[test]
    fn a_beam_and_a_column_of_the_file_are_made_out_of_their_meshes_and_a_floor_is_not() {
        let model = frame();
        // the beam: along x through the middle of its section, 0.3 wide and 0.5 high
        let beam = member_from_mesh(&model, 21, false, None).expect("a beam");
        assert!(beam.start.abs_diff_eq(DVec3::new(0.0, 5.15, 2.75), 1e-4) && beam.end.abs_diff_eq(DVec3::new(6.0, 5.15, 2.75), 1e-4), "{beam:?}");
        assert_eq!(beam.profile, ProfileDef::Rectangle { width: 0.3, height: 0.5 });
        // the column: upright, from its foot to its top
        let column = member_from_mesh(&model, 22, true, None).expect("a column");
        assert!(column.start.abs_diff_eq(DVec3::new(10.2, 0.2, 0.0), 1e-4) && column.end.abs_diff_eq(DVec3::new(10.2, 0.2, 3.0), 1e-4), "{column:?}");
        // a steel profile its type names, as the library's table has it
        assert!(named_profile(&["HEA 200".into()]).is_some() && named_profile(&["Beam IPE300 S355".into()]).is_some());
        assert!(named_profile(&["Concrete beam 300x500".into()]).is_none());
        // a profile that is not what the mesh is: not taken
        assert!(member_from_mesh(&model, 21, false, named_profile(&["HEA 200".into()])).is_some(), "the rectangle, when the named profile does not fit");
        // in the Modeller: the beam has grips and a drag takes it over; the floor stays the file's
        let mut app = App::default();
        app.set_model(frame());
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app.modeller.in_modeller = true;
        select(&mut app, 23);
        assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "a floor is no member");
        select(&mut app, 21);
        let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("the beam's grips");
        assert_eq!(grips.points.len(), 3);
        // pressed on a grip: taken over, as the editable beam it is, and the file's mesh of it leaves
        let _ = app.update(Message::Edit(EditEvent::Press { index: 1, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let members: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&app.modeller.model.grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
        assert_eq!(members.len(), 1, "taken over as an editable beam");
        assert!(members[0].start.abs_diff_eq(DVec3::new(0.0, 5.15, 2.75), 1e-4) && members[0].end.abs_diff_eq(DVec3::new(6.0, 5.15, 2.75), 1e-4), "{:?}", members[0]);
        assert!(matches!(&members[0].profile, ProfileDef::Catalogue {
            designation, shape: bim_library::ProfileShape::Rectangle {width:0.3,depth:0.5}
        } if designation == "Concrete beam 300x500"));
        assert_eq!(app.modeller.taken.len(), 1);
    }

    /// The house with grid lines A (along its wall 7) and 1 (across it).
    fn house_on_grids() -> Arc<Model> {
        let mut model = Arc::try_unwrap(house()).unwrap();
        let line = |name: &str, a: [f32; 3], b: [f32; 3]| crate::model::GridLine { name: name.into(), a, b, rise: 0.0, bare: [false; 2] };
        model.project.grids = vec![line("A", [-1.0, 0.0, 0.0], [7.0, 0.0, 0.0]), line("1", [0.0, -1.0, 0.0], [0.0, 5.0, 0.0])];
        Arc::new(model)
    }

    #[test]
    fn the_grid_lines_of_the_file_come_with_the_first_wall_taken_over_and_only_once() {
        use glam::DVec2;
        let mut app = App::default();
        app.set_model(house_on_grids());
        app.modeller.in_modeller = true;
        select(&mut app, 7);
        let source = app.source_gripped().expect("a wall to take over");
        assert!(app.take_over(source).is_some());
        let grids: Vec<(String, DVec2, DVec2)> = app.modeller.model.grids().iter().map(|g| (g.name.clone(), g.start, g.end)).collect();
        assert_eq!(grids, vec![("A".to_string(), DVec2::new(-1.0, 0.0), DVec2::new(7.0, 0.0)), ("1".to_string(), DVec2::new(0.0, -1.0), DVec2::new(0.0, 5.0))]);
        // a second time adds none
        app.take_grids_over(&grids);
        assert_eq!(app.modeller.model.grids().len(), 2);
    }

    #[test]
    fn a_wall_of_a_file_that_was_moved_and_turned_is_taken_over_where_the_scene_shows_it_with_its_grid_lines() {
        use glam::DVec2;
        let mut app = App::default();
        app.set_model(Arc::new(Model::new(PathBuf::from("C:/work/site.ifc"), "IFC", vec![boxed(1, [-20.0, -20.0, -1.0], [-19.0, -19.0, 0.0])])));
        app.add_model(house_on_grids());
        app.models[1].placed.moved = DVec3::new(10.0, 5.0, 1.5);
        app.models[1].placed.turned = 90.0;
        app.replace_models();
        app.modeller.in_modeller = true;
        let scene = app.model.clone().unwrap();
        let shown = scene.element_with_key(ElementKey { model: 1, source: 7 }).unwrap();
        let mesh = scene.element_bounds(shown).unwrap();
        let line = scene.project.grids.iter().find(|g| g.name == "A").expect("the file's grid line in the scene").clone();
        select(&mut app, shown);
        let source = app.source_gripped().expect("a wall to take over");
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) = &source.shape else { panic!() };
        // the wall's axis runs through the middle of its mesh in the scene, not where the file drew it
        let middle = (*start + *end) / 2.0;
        let centre = DVec2::new(f64::from(mesh.min[0] + mesh.max[0]) / 2.0, f64::from(mesh.min[1] + mesh.max[1]) / 2.0);
        assert!(middle.distance(centre) < 1e-3, "{middle} is not {centre}");
        assert!((start.distance(*end) - 6.0).abs() < 1e-6 && (start.x - end.x).abs() < 1e-6, "turned a quarter: along y, {start} {end}");
        assert!((base - f64::from(mesh.min[2])).abs() < 1e-3, "{base}");
        // and the grid lines come where the scene shows them
        assert!(app.take_over(source).is_some());
        let taken = app.modeller.model.grids().iter().find(|g| g.name == "A").expect("grid line A taken over").clone();
        let shown_line = [DVec2::new(f64::from(line.a[0]), f64::from(line.a[1])), DVec2::new(f64::from(line.b[0]), f64::from(line.b[1]))];
        assert!(taken.start.distance(shown_line[0]) < 1e-3 && taken.end.distance(shown_line[1]) < 1e-3, "{taken:?} is not {shown_line:?}");
        assert!((taken.start.x - taken.end.x).abs() < 1e-3, "turned with the file: {taken:?}");
    }

    #[test]
    fn dragging_a_wall_of_the_file_takes_it_over_and_the_project_becomes_ifcx() {
        let mut app = opened();
        select(&mut app, 7);
        drag(&mut app, 1, 8.0, 0.15);
        // one modelled wall, as the file defines it, its end where it was dragged
        let walls: Vec<&Element> = app.modeller.model.iter().collect();
        assert_eq!(walls.len(), 1);
        let shape = walls[0].shape_in_project(&app.modeller.model.grid);
        let Shape::Planar(p) = &shape else { panic!() };
        assert_eq!((p.thickness, p.openings.len()), (0.3, 1));
        assert_eq!(edit_points(&shape).0, vec![DVec3::new(0.0, 0.15, 0.0), DVec3::new(8.0, 0.15, 0.0)]);
        assert_eq!(walls[0].name, "Basic 300 1");
        let level = app.document.levels().iter().find(|l| l.name == "Level 0").map(|l| l.path.clone());
        assert_eq!(walls[0].level, level);
        assert_eq!(app.selected_modelled(), vec![walls[0].id], "the new wall selected, its grips shown");
        assert!(app.modeller.edit.is_none());
        // the file's mesh of it is gone; the other wall is still the file's
        let scene = app.model.clone().unwrap();
        assert!(scene.element_with_key(ElementKey { model: 0, source: 7 }).is_none());
        assert!(scene.element_with_key(ElementKey { model: 0, source: 8 }).is_some());
        // an IFCX document named after the file, in its folder
        assert_eq!(scene.path, PathBuf::from("C:/work/house.ifcx"));
        assert!(app.title().starts_with("house.ifcx"));
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("openaec::obs::modelElement"), "the wall's definition is saved");
        // opened again: the wall taken over is editable, the file's other wall a mesh, each once
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        let read: Vec<Element> = back.modeller.model.iter().cloned().collect();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].shape_in_project(&back.modeller.model.grid), shape);
        let shown = back.model.as_ref().unwrap();
        assert_eq!(shown.layers.iter().map(|l| l.elements.len()).sum::<usize>(), 2, "the wall taken over and the file's other wall");
    }

    #[test]
    fn a_layered_wall_of_the_file_keeps_its_layers_and_materials() {
        // the house, its wall 7 a cavity wall with its exterior on the left of its line
        let mut model = Arc::try_unwrap(house()).ok().expect("one owner");
        let layer = |material: &str, thickness: f64, colour| crate::model::SourceLayer { material: material.into(), thickness, function: "Structure".into(), colour };
        let wall = model.project.walls.get_mut(&7).unwrap();
        wall.layers = vec![layer("Metselwerk", 0.1, None), layer("Luchtspouw", 0.04, None), layer("Steenwol plaat", 0.06, Some([230, 200, 90])), layer("Kalkzandsteen", 0.1, None)];
        wall.exterior_left = true;
        let mut app = opened();
        app.set_model(Arc::new(model));
        app.modeller.in_modeller = true;
        select(&mut app, 7);
        // the grip at the file's end of the wall, (6, 0.15), dragged out to 8 m
        drag(&mut app, 1, 8.0, 0.15);
        let taken = app.modeller.model.iter().next().expect("taken over").clone();
        let shape = taken.shape_in_project(&app.modeller.model.grid);
        let Shape::Planar(p) = &shape else { panic!() };
        let build_up = p.build_up.as_ref().expect("a build-up");
        assert_eq!(build_up.layers.iter().map(|l| l.material.as_str()).collect::<Vec<_>>(), ["brick", "luchtspouw", "steenwol-plaat", "sand-lime"]);
        assert_eq!(build_up.layers.iter().map(|l| l.cavity).collect::<Vec<_>>(), [false, true, false, false]);
        assert!((p.total_thickness() - 0.3).abs() < 1e-12);
        // its exterior is on the right now: the wall runs the other way, and the end dragged is
        // the one that was pressed; the door is where it was, counted from the other end
        assert_eq!(edit_points(&shape).0, vec![DVec3::new(8.0, 0.15, 0.0), DVec3::new(0.0, 0.15, 0.0)]);
        assert!((p.openings[0].along - 6.1).abs() < 1e-9 && (p.openings[0].width - 0.9).abs() < 1e-9, "{:?}", p.openings);
        // the library has the file's materials and the type; the solids are in their colours
        assert_eq!(app.library.material("steenwol-plaat").map(|m| m.colour), Some([230, 200, 90]));
        assert!(app.library.buildup(&build_up.id).is_some());
        let parts = app.modeller.model.evaluate(taken.id).unwrap();
        assert_eq!(parts.len(), 3, "the cavity has no solid");
        // saved and opened again, the wall has the same layers and the library the materials
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        let read = back.modeller.model.iter().next().expect("the wall").clone();
        assert_eq!(read.shape_in_project(&back.modeller.model.grid), shape);
        assert_eq!(back.library.material("steenwol-plaat").map(|m| m.colour), Some([230, 200, 90]));
    }

    /// A wall of a sample taken over, and how many of its walls the kernel makes. Set `RVT_SAMPLE`
    /// to a Revit 2024+ file; skipped when absent.
    #[test]
    fn a_wall_of_a_sample_is_taken_over() {
        let Some(path) = std::env::var_os("RVT_SAMPLE").map(PathBuf::from).filter(|p| p.exists()) else {
            eprintln!("skipped: set RVT_SAMPLE to a Revit 2024+ file");
            return;
        };
        let model = Arc::new(crate::loaders::load(&path).expect("rvt"));
        // how many of the file's drawn walls the kernel makes, and why not the others
        let grid = bim_core::TileGrid::default();
        let mut refusals = std::collections::BTreeMap::<String, usize>::new();
        let drawn: Vec<u64> = model.project.walls.keys().copied().filter(|id| !model.element_ranges(*id).is_empty()).collect();
        for id in &drawn {
            let w = &model.project.walls[id];
            let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
            if let Err(r) = bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))) {
                *refusals.entry(format!("{r:?}")).or_default() += 1;
            }
        }
        eprintln!("{} drawn walls, the kernel makes {}; refused: {refusals:?}", drawn.len(), drawn.len() - refusals.values().sum::<usize>());
        // the drawn walls with doors or windows: how many are made, and why not the others
        let mut with_openings = (0, 0);
        for id in drawn.iter().filter(|id| !model.project.walls[id].openings.is_empty()) {
            let w = &model.project.walls[id];
            let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
            with_openings.0 += 1;
            match bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))) {
                Ok(_) => with_openings.1 += 1,
                Err(r) => eprintln!("drawn wall {id} refused, {r:?}: {:.3} m long, {:.3} high, openings {:?}", w.start.distance(w.end), w.height, w.openings),
            }
        }
        eprintln!("{} drawn walls with doors or windows, the kernel makes {}", with_openings.0, with_openings.1);
        // a drawn wall the kernel makes, one with a door or window when there is one, taken over
        let mut app = App::default();
        app.set_model(model.clone());
        app.modeller.in_modeller = true;
        let makes = |id: &u64| {
            let w = &model.project.walls[id];
            let wall = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: w.thickness, openings: w.openings.clone(), build_up: None };
            bim_core::Model::new(grid).add(Element::in_project(&grid, "", None, Shape::Planar(wall))).is_ok()
        };
        let with_openings = drawn.iter().find(|id| !model.project.walls[id].openings.is_empty() && makes(id));
        let Some(&id) = with_openings.or_else(|| drawn.iter().find(|id| makes(id))) else {
            eprintln!("no drawn wall the kernel makes");
            return;
        };
        select(&mut app, id);
        let _ = app.update(Message::Edit(EditEvent::Press { index: 2, add: false }));
        app.modeller.edit.as_mut().unwrap().grab.as_mut().unwrap().delta = DVec3::new(0.5, 0.0, 0.0);
        let _ = app.update(Message::Edit(EditEvent::Release));
        let taken: Vec<&Element> = app.modeller.model.iter().collect();
        assert_eq!(taken.len(), 1, "{:?}", app.modeller.refusal);
        let Shape::Planar(p) = &taken[0].shape else { panic!() };
        assert_eq!(p.openings.len(), model.project.walls[&id].openings.len());
        let scene = app.model.clone().unwrap();
        assert!(scene.element_with_key(ElementKey { model: 0, source: id }).is_none());
        assert_eq!(scene.path.extension().and_then(|e| e.to_str()), Some("ifcx"));
        let t = std::time::Instant::now();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "taken.ifcx").unwrap();
        eprintln!("took over wall {id} ({}, {} openings); IFCX of {} MB written in {:?}", taken[0].name, p.openings.len(), bytes.len() / 1_000_000, t.elapsed());
    }

    #[test]
    fn undo_gives_the_files_wall_back_and_redo_takes_it_over_again() {
        let mut app = opened();
        select(&mut app, 7);
        drag(&mut app, 1, 8.0, 0.15);
        let files = |app: &App, id: u64| app.model.as_ref().unwrap().element_with_key(ElementKey { model: 0, source: id }).is_some();
        assert!(!files(&app, 7) && app.modeller.model.len() == 1);
        // taken back: no modelled wall, the wall of the file where it was, the project the file again
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.is_empty());
        assert!(files(&app, 7) && files(&app, 8), "the wall is the file's again");
        assert!(app.modeller.project_file.is_none() && app.modeller.taken.is_empty());
        assert_eq!(app.document.levels().len(), 1, "the file's level stays");
        let shown = app.model.as_ref().unwrap().element_with_key(ElementKey { model: 0, source: 7 }).unwrap();
        select(&mut app, shown);
        assert!(app.source_gripped().is_some(), "and can be taken over again");
        // made again: the editable wall with its dragged end, the file's mesh of it gone
        let _ = app.update(Message::Redo);
        assert!(!files(&app, 7) && files(&app, 8));
        let wall = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid);
        assert_eq!(edit_points(&wall).0[1], DVec3::new(8.0, 0.15, 0.0));
        assert_eq!(app.modeller.project_file, Some(PathBuf::from("C:/work/house.ifcx")));
        // a second step on the wall is taken back alone: the wall stays the project's
        let id = app.modeller.model.iter().next().unwrap().id;
        app.select_modelled(id);
        drag(&mut app, 1, 9.0, 0.15);
        let _ = app.update(Message::Undo);
        assert!(!files(&app, 7) && app.modeller.model.len() == 1);
        let wall = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid);
        assert_eq!(edit_points(&wall).0[1], DVec3::new(8.0, 0.15, 0.0));
    }

    #[test]
    fn a_wall_the_kernel_cannot_make_stays_the_files() {
        let mut model = Arc::try_unwrap(house()).unwrap();
        // two openings that overlap
        model.project.walls.get_mut(&7).unwrap().openings.push(bim_core::Opening { along: 1.5, sill: 1.0, width: 1.0, height: 1.0, framing: None });
        let mut app = opened();
        app.set_model(Arc::new(model));
        app.modeller.in_modeller = true;
        select(&mut app, 7);
        drag(&mut app, 1, 8.0, 0.15);
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::OpeningsOverlap));
        assert!(app.modeller.model.is_empty());
        let scene = app.model.clone().unwrap();
        assert!(scene.element_with_key(ElementKey { model: 0, source: 7 }).is_some());
        assert!(app.modeller.project_file.is_none());
    }

    #[test]
    fn repeated_edits_share_static_layers_but_refresh_bounds_and_pick_ids() {
        use crate::explode::ExplodeIndex;
        use crate::model::EditProperties;
        let mut cache = EditProperties::default();
        let source = frame();
        let mut sources = [source.clone(), frame()];
        let a = Model::combine_edited(&sources, &[], &[], &[], &mut cache);
        let ia = ExplodeIndex::new(&a);
        let mut edited = source.without_elements(&Default::default());
        let original = source.layers[1].positions[0];
        edited.layers[1].positions[0] = 70.;
        assert_eq!(source.layers[1].positions[0], original);
        sources[0] = Arc::new(edited);
        let b = Model::combine_edited(&sources, &[], &[], &[], &mut cache);
        let ib = ExplodeIndex::rebuild(&b, Some((&a, &ia)));
        for i in 0..a.layers.len() {
            assert_eq!(a.layers.shared_with(i, &b.layers), i != 1);
            assert_eq!(Arc::ptr_eq(&ia.vertex_units[i], &ib.vertex_units[i]), i != 1);
        }
        assert_eq!(b.bounds.max[0], 70.);
        assert_ne!(a.bounds.max[0], 70.);
        assert_eq!(ib.vertex_units, ExplodeIndex::new(&b).vertex_units);
        // Keep the second source but change how the first numbers its elements.
        let mut changed = source.as_ref().clone();
        changed.layers[0].elements[0].0 = 99;
        sources[0] = Arc::new(changed);
        let moves = [DVec3::ZERO, DVec3::Y];
        let turns = [0., 90.];
        for (m, t) in [(&[][..], &[][..]), (&moves[..], &turns[..])] {
            let fresh = Model::combine_labelled(&sources, m, t, &[]);
            let cached = Model::combine_edited(&sources, m, t, &[], &mut cache);
            let reuse = ExplodeIndex::rebuild(&cached, Some((&b, &ib)));
            let full = ExplodeIndex::new(&fresh);
            // the numbers may differ (what stays keeps its own), what they stand for does not
            let owners = |i: &ExplodeIndex| i.vertex_units.iter().map(|l| l.iter().map(|&u| i.owner(u as usize)).collect::<Vec<_>>()).collect::<Vec<_>>();
            assert_eq!(owners(&reuse), owners(&full));
            assert_eq!(cached.bounds.min, fresh.bounds.min);
            assert_eq!(cached.bounds.max, fresh.bounds.max);
            for (old, new) in fresh.layers.iter().zip(&cached.layers) {
                assert_eq!(old.elements, new.elements);
                assert_eq!(old.positions, new.positions);
            }
        }
    }

    #[test]
    fn a_change_leaves_the_layers_it_does_not_touch_as_they_were() {
        use bim_core::{Element, LinearDef, ProfileDef, Shape};
        let mut app = App::default();
        app.new_model("Level 0");
        let member = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
        let add = |app: &mut App, name: &str, x: f64, up: bool| {
            let a = DVec3::new(x, 0.0, 0.0);
            let e = Element::in_project(&app.modeller.model.grid, name, None, member(a, if up { a + DVec3::Z * 3.0 } else { a + DVec3::Y * 4.0 }));
            let id = app.modeller.model.add(e).unwrap();
            app.show_modelled();
            id
        };
        let column = add(&mut app, "Column", 0.0, true);
        let beam = add(&mut app, "Beam", 20.0, false);
        let layer = |app: &App, id: bim_core::ElementId| app.model.as_ref().unwrap().layers.iter().position(|l| l.elements.iter().any(|e| e.0 == id.0)).unwrap();
        assert_ne!(layer(&app, column), layer(&app, beam));
        let (before, units) = (app.model.clone().unwrap(), app.explode_index.clone().unwrap());
        // a column more: the layer of the beam is the same one, down to the numbers of its vertices
        let second = add(&mut app, "Column", 5.0, true);
        let (after, now) = (app.model.clone().unwrap(), app.explode_index.clone().unwrap());
        let (c, b) = (layer(&app, column), layer(&app, beam));
        assert!(after.layers.shared_with(b, &before.layers) && !after.layers.shared_with(c, &before.layers));
        assert!(Arc::ptr_eq(&units.vertex_units[b], &now.vertex_units[b]));
        assert_eq!(units.element_unit(beam.0), now.element_unit(beam.0));
        assert_ne!(now.element_unit(second.0), now.element_unit(beam.0));
        // the column goes: its number is given out again, to nobody else's harm
        let free = now.element_unit(column.0);
        app.modeller.model.remove(column);
        app.show_modelled();
        assert_eq!(app.explode_index.as_ref().unwrap().element_unit(column.0), None);
        let third = add(&mut app, "Column", 9.0, true);
        let last = app.explode_index.clone().unwrap();
        assert_eq!(last.element_unit(third.0), free);
        assert_eq!(last.len(), now.len());
        let made_anew = crate::explode::ExplodeIndex::new(app.model.as_ref().unwrap());
        for id in [beam, second, third] {
            assert_eq!(last.unit_bounds(last.element_unit(id.0).unwrap() as u32), made_anew.unit_bounds(made_anew.element_unit(id.0).unwrap() as u32));
        }
        assert_eq!((last.rest(), last.storeys()), (made_anew.rest(), made_anew.storeys()));
    }

    #[test]
    fn tab_on_a_plain_mesh_layer_moves_its_vertices_too() {
        let mut layer = boxed(5, [0.0; 3], [1.0; 3]);
        layer.elements.clear();
        layer.props.clear();
        let mut app = App::default();
        app.set_model(Arc::new(Model::new(PathBuf::from("box.obj"), "OBJ", vec![layer])));
        app.modeller.in_modeller = true;
        app.click(Some(Pickable::Layer(0)), false);
        assert!(app.wants_tab());
        let _ = app.update(Message::EditProfile);
        assert!(app.editing_mesh());
        super::edit::check_tab_navigation(&app);
        for c in "ag".chars() { let _ = app.update(Message::EditKey(c)); }
        assert!(app.edit_follows_cursor());
        super::edit::check_tab_navigation(&app);
        for c in "x2000".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::MeasureFinish);
        let _ = app.update(Message::EditProfile);
        let l = &app.models[0].model.layers[0];
        assert!(l.indices.iter().all(|i| l.positions[3 * *i as usize] >= 2.0));
    }

    #[test]
    fn tab_edits_unclassified_geometry_and_undo_restores_the_original_file() {
        let mut app = App::default();
        let mut original = frame();
        // Keep mesh editing coverage on an object without a planar definition.
        Arc::make_mut(&mut original).props.insert(23, r#"{"IfcType":"IfcBuildingElementProxy","type":"Block"}"#.into());
        app.set_model(original.clone());
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.modeller.in_modeller = true;
        select(&mut app, 23);
        assert!(app.wants_tab());
        let _ = app.update(Message::EditProfile);
        let overlay = app.edit_overlay(Color::BLACK, Color::WHITE).unwrap();
        assert_eq!(overlay.points.len(), 8);
        assert_eq!(overlay.mesh.unwrap().0.len(), 18);
        let (sx,sy) = app.on_screen(DVec3::new(4.0, 1.0, 0.0), 1000.0, 800.0).unwrap();
        for (mode, count) in [('3', 3), ('2', 2)] {
            let _ = app.update(Message::EditKey(mode));
            assert!(app.mesh_pick(sx,sy,1000.0,800.0,false));
            assert_eq!(app.modeller.edit.as_ref().unwrap().picked.len(), count);
        }
        let _ = app.update(Message::EditKey('1'));
        let _ = app.update(Message::EditKey('a'));
        for c in "gz1000".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::MeasureFinish);
        assert_eq!(app.edit_overlay(Color::BLACK, Color::WHITE).unwrap().points[0].z, 0.8);
        assert_eq!(app.mesh_preview().unwrap().len(), 12);
        let _ = app.update(Message::Escape);
        assert!(app.modeller.mesh_changes.is_empty());
        select(&mut app, 23);
        let _ = app.update(Message::EditProfile);
        for c in "agz1000".chars() { let _ = app.update(Message::EditKey(c)); }
        let _ = app.update(Message::MeasureFinish);
        let _ = app.update(Message::EditProfile);
        let top = |app: &App, source| {
            let model = app.model.as_ref().unwrap();
            model.element_bounds(model.element_with_key(ElementKey { model: 0, source }).unwrap()).unwrap().max[2]
        };
        assert_eq!(top(&app, 23), 1.0);
        assert_eq!(top(&app, 21), 3.0);
        assert_eq!(original.element_bounds(23).unwrap().max[2], 0.0);
        assert!(app.unsaved());
        let _ = app.update(Message::Undo);
        assert_eq!(top(&app, 23), 0.0);
        let _ = app.update(Message::Redo);
        assert_eq!(top(&app, 23), 1.0);
        let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "frame.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name: "frame.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap();
        assert!(loaded.layers.iter().flat_map(|l| &l.elements).any(|(id, _, _)| loaded.element_bounds(*id).is_some_and(|b| (b.max[2] - 1.0).abs() < 1e-5)));
    }

    #[test]
    fn create_similar_reads_a_reference_wall_without_removing_it() {
        for id in [7, 8] {
            let mut app = opened();
            select(&mut app, id);
            app.create_similar(openaec_ui::Language::English);
            let (tool, settings) = app.tool_settings().unwrap();
            assert_eq!(tool, crate::app::modeller::ModelTool::Wall);
            assert!((settings.width - 0.3).abs() < 1e-5);
            assert_eq!(settings.height, Some(3.0));
            assert!(app.modeller.taken.is_empty());
            assert!(!app.model.as_ref().unwrap().element_ranges(id).is_empty());
        }
    }
}

pub mod temp_dims {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::temp_dims::*;
    use suite_modeller::edit::{edit_points};
    use crate::app::{App, Message};
    use crate::app::view::ViewportExt;
    use bim_core::{ElementId};
    use glam::{DVec2, DVec3};
    use iced::{Color, Point};

    use super::modeller_lib::click;

    use suite_modeller::ModelTool;


    /// A new model in the Modeller, seen from above.
    pub fn modelling() -> App {
        let mut app = super::modeller_lib::modelling();
        app.modeller.in_modeller = true;
        app
    }

    pub fn walls(app: &mut App, points: &[(f64, f64)]) {
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        for &(x, y) in points {
            click(app, x, y);
        }
        app.set_model_tool(None);
    }

    pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
        let (p, _) = edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
        (p[0].truncate(), p[1].truncate())
    }

    #[test]
    fn a_wall_3_m_from_a_grid_line_is_put_at_3_60_by_typing_in_one_step() {
        let mut app = modelling();
        // a grid line along x at y = 0, a wall along x at y = 3
        app.modeller.model.add_grid(DVec2::new(-2.0, 0.0), DVec2::new(10.0, 0.0)).unwrap();
        walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
        app.keep_model_history();
        assert!(app.temp_dims().is_empty(), "nothing selected");
        app.select_modelled(ElementId(1));
        let dims: Vec<TempDim> = app.temp_dims().into_iter().filter(|d| d.kind == TempDimKind::Distance).collect();
        assert_eq!(dims.len(), 1);
        assert!((dims[0].distance - 3.0).abs() < 1e-9);
        assert_eq!((dims[0].from, dims[0].to), (DVec3::new(3.0, 3.0, 0.0), DVec3::new(3.0, 0.0, 0.0)));
        assert!(app.temp_dim_marks(Color::BLACK).is_some());
        // 3.60 typed in its field, Enter
        let _ = app.update(Message::TempDim(TempDimMessage::Typed(0, "3,60".into())));
        let _ = app.update(Message::TempDim(TempDimMessage::Apply(0)));
        assert_eq!(ends(&app, 1), (DVec2::new(0.0, 3.6), DVec2::new(6.0, 3.6)));
        assert!((app.temp_dims()[0].distance - 3.6).abs() < 1e-9, "it stays selected, its dimension the new value");
        // one step to take back
        let _ = app.update(Message::Undo);
        assert_eq!(ends(&app, 1), (DVec2::new(0.0, 3.0), DVec2::new(6.0, 3.0)));
    }

    #[test]
    fn a_click_in_a_dimensions_field_types_there_and_leaves_the_selection() {
        let mut app = modelling();
        app.modeller.model.add_grid(DVec2::new(-2.0, 0.0), DVec2::new(10.0, 0.0)).unwrap();
        walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
        app.select_modelled(ElementId(1));
        // the viewport alone, at the size the app knows it has: the field at the middle of the line
        let (x, y) = app.on_screen(DVec3::new(3.0, 1.5, 0.0), 1000.0, 800.0).unwrap();
        let p = app.theme.palette();
        let messages: Vec<Message> = {
            let settings = iced::Settings::default();
            let mut ui = iced_test::Simulator::with_size(settings, iced::Size::new(1000.0, 800.0), app.viewport_view(p, openaec_ui::Language::English));
            ui.point_at(Point::new(x, y));
            let _ = ui.simulate(iced_test::simulator::click());
            let _ = ui.typewrite("7");
            ui.into_messages().collect()
        };
        let typed: Vec<&Message> = messages.iter().filter(|m| matches!(m, Message::TempDim(_))).collect();
        assert!(!typed.is_empty(), "the field takes what is typed: {messages:?}");
        assert!(!messages.iter().any(|m| matches!(m, Message::Navigate(crate::viewport::Navigate::Pick { .. }))), "the click is the field's, not the viewport's: {messages:?}");
    }

    fn dim_of(app: &App, kind: TempDimKind) -> Option<usize> {
        app.temp_dims().iter().position(|d| d.kind == kind)
    }

    fn type_dim(app: &mut App, index: usize, text: &str) {
        let _ = app.update(Message::TempDim(TempDimMessage::Typed(index, text.into())));
        let _ = app.update(Message::TempDim(TempDimMessage::Apply(index)));
    }

    fn height_of(app: &App, id: u64) -> f64 {
        suite_modeller::shape_handles::stands(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap().1
    }

    #[test]
    fn a_selected_wall_shows_its_length_and_only_from_aside_its_height() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
        app.select_modelled(ElementId(1));
        let length = app.temp_dims()[dim_of(&app, TempDimKind::Length).expect("a length")];
        assert!((length.distance - 6.0).abs() < 1e-9);
        assert_eq!((length.from, length.to), (DVec3::new(0.0, 0.0, 0.0), DVec3::new(6.0, 0.0, 0.0)));
        assert!(dim_of(&app, TempDimKind::Height).is_none(), "not from straight above");
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let height = app.temp_dims()[dim_of(&app, TempDimKind::Height).expect("a height")];
        assert!((height.distance - height_of(&app, 1)).abs() < 1e-9);
        assert_eq!((height.to - height.from).truncate(), DVec2::ZERO);
        assert!((height.to.z - height.from.z - height.distance).abs() < 1e-9);
        assert!(app.temp_dim_marks(Color::BLACK).is_some());
    }

    #[test]
    fn a_length_typed_moves_only_the_end_along_the_wall_in_one_step() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
        walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
        app.keep_model_history();
        app.select_modelled(ElementId(1));
        let k = dim_of(&app, TempDimKind::Length).unwrap();
        type_dim(&mut app, k, "4,5");
        assert_eq!(ends(&app, 1), (DVec2::new(0.0, 0.0), DVec2::new(4.5, 0.0)));
        assert_eq!(ends(&app, 2), (DVec2::new(0.0, 3.0), DVec2::new(6.0, 3.0)), "the other wall stays");
        assert_eq!(app.selected_modelled(), vec![ElementId(1)]);
        assert!((app.temp_dims()[dim_of(&app, TempDimKind::Length).unwrap()].distance - 4.5).abs() < 1e-9);
        let _ = app.update(Message::Undo);
        assert_eq!(ends(&app, 1), (DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0)));
    }

    #[test]
    fn a_height_typed_changes_the_height_in_one_step() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
        app.keep_model_history();
        app.select_modelled(ElementId(1));
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let before = height_of(&app, 1);
        let k = dim_of(&app, TempDimKind::Height).unwrap();
        type_dim(&mut app, k, "3,5");
        assert!((height_of(&app, 1) - 3.5).abs() < 1e-9, "{}", height_of(&app, 1));
        assert_eq!(ends(&app, 1), (DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0)));
        assert!(app.modeller.edit.is_none());
        let _ = app.update(Message::Undo);
        assert!((height_of(&app, 1) - before).abs() < 1e-9);
    }

    #[test]
    fn a_length_or_height_the_kernel_refuses_changes_nothing() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
        app.keep_model_history();
        app.select_modelled(ElementId(1));
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let before = height_of(&app, 1);
        let (l, h) = (dim_of(&app, TempDimKind::Length).unwrap(), dim_of(&app, TempDimKind::Height).unwrap());
        type_dim(&mut app, l, "0");
        assert_eq!(ends(&app, 1), (DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0)));
        assert!(app.modeller.refusal.is_some(), "the banner says why");
        app.modeller.refusal = None;
        type_dim(&mut app, h, "0");
        assert!((height_of(&app, 1) - before).abs() < 1e-9);
        assert!(app.modeller.refusal.is_some(), "the banner says why");
    }

    #[test]
    fn esc_drops_what_was_typed_and_a_text_that_is_no_number_moves_nothing() {
        let mut app = modelling();
        walls(&mut app, &[(0.0, 0.0), (6.0, 0.0)]);
        walls(&mut app, &[(0.0, 3.0), (6.0, 3.0)]);
        app.select_modelled(ElementId(2));
        let _ = app.update(Message::TempDim(TempDimMessage::Typed(0, "4".into())));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.temp_dim.is_none());
        assert_eq!(app.selected_modelled(), vec![ElementId(2)], "Esc took the typing, not the selection");
        let _ = app.update(Message::TempDim(TempDimMessage::Typed(0, "abc".into())));
        let _ = app.update(Message::TempDim(TempDimMessage::Apply(0)));
        assert_eq!(ends(&app, 2), (DVec2::new(0.0, 3.0), DVec2::new(6.0, 3.0)));
    }
}

pub mod tops {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::tops::*;
    use crate::app::{App};
    use bim_core::element::PlanarForm;
    use bim_core::{ElementId, PlanarDef, Shape, Top};

    use super::modeller_lib::{click, modelling};



    use bim_core::{LinearDef, ProfileDef};

    use glam::{DVec2, DVec3};

    /// A modelling app with Level 0 at 0 m and Level 1 at 3 m: their paths.
    pub fn two_levels() -> (App, String, String) {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let _ = app.document.add_level("Level 1", 3.0);
        let paths: Vec<String> = app.document.levels().iter().map(|l| l.path.clone()).collect();
        (app, paths[0].clone(), paths[1].clone())
    }

    pub fn wall(app: &mut App, level: &str, height: f64) -> ElementId {
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height };
        app.add_element("Wall", Some(level.to_string()), Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap()
    }

    /// A wall's base and height.
    pub fn stands(app: &App, id: ElementId) -> (f64, f64) {
        match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) => (base, height),
            other => panic!("{other:?}"),
        }
    }

    pub fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn undo_puts_the_level_and_its_walls_back() {
        use suite_modeller::levels::LevelEditMessage as Edit;
        use crate::app::Message;
        let (mut app, ground, first) = two_levels();
        let w = wall(&mut app, &ground, 2.0);
        app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
        app.keep_model_history();
        for m in [Edit::Open(std::sync::Arc::from(first.as_str())), Edit::Elevation("3.4".into()), Edit::Apply] {
            let _ = app.update(Message::LevelEdit(m));
        }
        assert_eq!(app.document.level(&first).unwrap().elevation, 3.4);
        assert!(close(stands(&app, w), (0.0, 3.4)));
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.level(&first).unwrap().elevation, 3.0, "the level is back");
        assert!(close(stands(&app, w), (0.0, 3.0)), "and the wall with it");
        let _ = app.update(Message::Redo);
        assert_eq!(app.document.level(&first).unwrap().elevation, 3.4);
        assert!(close(stands(&app, w), (0.0, 3.4)));
    }

    #[test]
    fn undoing_the_first_element_of_a_new_model_keeps_its_level() {
        use suite_modeller::ModelTool;
        use crate::app::Message;
        let mut app = modelling();
        let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        assert_eq!(app.modeller.model.len(), 1);
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.is_empty());
        assert_eq!(app.document.levels().len(), 1, "the first level stays");
    }

    #[test]
    fn a_level_added_by_its_form_stays_when_a_later_step_is_taken_back() {
        use suite_modeller::ModelTool;
        use crate::app::Message;
        let mut app = modelling();
        let _ = app.update(Message::NewLevel("Level"));
        let _ = app.update(Message::AddLevel);
        assert_eq!(app.document.levels().len(), 2);
        let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.is_empty());
        assert_eq!(app.document.levels().len(), 2, "the level added before the wall stays");
    }

    #[test]
    fn the_properties_set_a_top_and_typing_a_height_frees_it() {
        use suite_modeller::element_props::ElementField;
        use crate::app::Message;
        let (mut app, ground, first) = two_levels();
        let w = wall(&mut app, &ground, 2.0);
        app.select_modelled(w);
        // the levels a top can take: free, then those above the base
        let choices = app.top_choices(app.modeller.model.get(w).unwrap(), openaec_ui::Language::English);
        assert_eq!(choices.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Free", "Level 1"]);
        let _ = app.update(Message::Top(TopMessage::Level(Some(first.clone()))));
        assert!(close(stands(&app, w), (0.0, 3.0)));
        assert_eq!(app.selected_modelled(), vec![w], "it stays selected");
        // an offset typed: the top that far above the level
        let _ = app.update(Message::Top(TopMessage::Offset("-0,25".into())));
        assert!(close(stands(&app, w), (0.0, 2.75)), "{:?}", stands(&app, w));
        assert_eq!(app.modeller.model.get(w).unwrap().top, Some(Top { level: first.clone(), offset: -0.25 }));
        // a height typed frees the top
        let _ = app.update(Message::ElementField(ElementField::Height, "2.4".into()));
        assert_eq!(app.modeller.model.get(w).unwrap().top, None);
        assert!(close(stands(&app, w), (0.0, 2.4)));
        // free by the list
        let _ = app.update(Message::Top(TopMessage::Level(Some(first))));
        let _ = app.update(Message::Top(TopMessage::Level(None)));
        assert_eq!(app.modeller.model.get(w).unwrap().top, None);
        assert!(close(stands(&app, w), (0.0, 3.0)), "its height stays what it was");
        // a beam has no top to set
        let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 5.0, 2.8), end: DVec3::new(4.0, 5.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
        let b = app.add_element("Beam", Some(ground), beam).unwrap();
        assert!(app.top_choices(app.modeller.model.get(b).unwrap(), openaec_ui::Language::English).is_empty());
    }

    #[test]
    fn the_properties_put_an_element_on_another_base_level() {
        use crate::app::Message;
        let (mut app, ground, first) = two_levels();
        let w = wall(&mut app, &ground, 2.0);
        app.select_modelled(w);
        app.keep_model_history();
        let shown = |app: &App| crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.base_level_row(app.modeller.model.get(w).unwrap(), app.theme.palette(), openaec_ui::Language::English).unwrap()).find("Base level").is_ok();
        assert!(shown(&app), "the level is there to choose");
        // it goes up with the level, as high as it was, and is one step to take back
        let _ = app.update(Message::Top(TopMessage::Base(first.clone())));
        assert!(close(stands(&app, w), (3.0, 2.0)), "{:?}", stands(&app, w));
        assert_eq!(app.modeller.model.get(w).unwrap().level.as_deref(), Some(first.as_str()));
        assert_eq!(app.selected_modelled(), vec![w], "it stays selected");
        let _ = app.update(Message::Undo);
        assert!(close(stands(&app, w), (0.0, 2.0)));
        assert_eq!(app.modeller.model.get(w).unwrap().level.as_deref(), Some(ground.as_str()));
        // a wall whose top reaches the first floor cannot stand on it: nothing changes
        app.select_modelled(w);
        let _ = app.update(Message::Top(TopMessage::Level(Some(first.clone()))));
        let _ = app.update(Message::Top(TopMessage::Base(first.clone())));
        assert!(app.modeller.refusal.is_some());
        assert!(close(stands(&app, w), (0.0, 3.0)), "{:?}", stands(&app, w));
        assert_eq!(app.modeller.model.get(w).unwrap().level.as_deref(), Some(ground.as_str()));
        // a beam goes too, as far under the level as it lay
        let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 5.0, -0.2), end: DVec3::new(4.0, 5.0, -0.2), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
        let b = app.add_element("Beam", Some(ground), beam).unwrap();
        app.select_modelled(b);
        let _ = app.update(Message::Top(TopMessage::Base(first)));
        let Shape::Linear(l) = app.modeller.model.get(b).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.start.z - 2.8).abs() < 1e-9 && (l.end.z - 2.8).abs() < 1e-9);
    }

    #[test]
    fn the_wall_tool_reaches_the_level_above() {
        use suite_modeller::ModelTool;
        use crate::app::Message;
        let (mut app, _ground, first) = two_levels();
        let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let placed = app.modeller.model.iter().next().unwrap().clone();
        assert_eq!(placed.top, Some(Top { level: first.clone(), offset: 0.0 }), "up to Level 1");
        // on the highest level there is none above: a height of its own
        let _ = app.update(Message::SelectTool);
        app.step_level(true);
        let _ = app.update(Message::ModelTool(Some((ModelTool::Wall, "Wall"))));
        click(&mut app, 0.0, 5.0);
        click(&mut app, 4.0, 5.0);
        let upper = app.modeller.model.iter().find(|e| e.level.as_deref() == Some(first.as_str())).unwrap();
        assert_eq!(upper.top, None);
    }

    #[test]
    fn removing_a_level_frees_the_tops_that_reach_it() {
        let (mut app, ground, first) = two_levels();
        let w = wall(&mut app, &ground, 2.0);
        app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
        let _ = app.update(crate::app::Message::RemoveLevel(std::sync::Arc::from(first.as_str())));
        assert!(app.document.level(&first).is_none());
        assert_eq!(app.modeller.model.get(w).unwrap().top, None);
        assert!(close(stands(&app, w), (0.0, 3.0)), "its height kept");
    }
}

pub mod transform {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::transform::*;
    use super::modeller_lib::modelling;
    use crate::app::App;
    use bim_core::element::{Opening, PlanarForm};
    use bim_core::{ElementId, LinearDef, Shape};
    use glam::{DVec2, DVec3};


    use suite_modeller::ModelTool;

    use crate::app::Message;

    use crate::viewport::Navigate;

    use bim_core::PlanarDef;

    use glam::Vec3;

    /// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800,
    /// with a wall from (0, 0) to (4, 0), selected.
    pub fn a_wall() -> (App, ElementId) {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let shape = app.shape_for(ModelTool::Wall, DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0));
        let id = app.add_element("Wall", None, shape).unwrap();
        app.keep_model_history();
        app.select_modelled(id);
        (app, id)
    }

    pub fn click(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    pub fn ends(app: &App, id: ElementId) -> (DVec2, DVec2) {
        match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => (start, end),
            other => panic!("{other:?}"),
        }
    }

    pub fn near(a: DVec2, b: [f64; 2]) -> bool {
        a.distance(DVec2::from(b)) < 1e-6
    }

    #[test]
    fn a_shape_picked_on_a_floor_plan_is_moved_copied_turned_and_mirrored() {
        use crate::app::drawings::marks::{DrawKind, MarkPick};
        use crate::document::ShapeKind;
        let (mut app, _) = a_wall();
        app.click(None, false);
        let level = std::sync::Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        app.anim = None;
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let plan = std::sync::Arc::<str>::from(app.shown_view().expect("the plan shows"));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Line, vec![[[20.0, 20.0], [21.0, 20.0]]]));
        let _ = app.update(Message::AddShape(plan.clone(), DrawKind::Rectangle, DrawKind::Rectangle.shape_lines(&[[10.0, 10.0], [12.0, 11.0]])));
        let corners = |app: &App, run: std::ops::Range<usize>| app.document.view_lines(&plan)[run].iter().map(|l| l[0]).collect::<Vec<_>>();
        let close = |a: &[[f64; 2]], b: &[[f64; 2]]| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6);
        // nothing picked: the move waits for a click on an element, and Esc ends it
        assert!(app.drawn_picked().is_none());
        let _ = app.update(Message::Transform(TransformKind::Move));
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.elements.is_empty()));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.transform.is_none());
        // a side of the rectangle picked: Move takes all of it from one click to the next
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(2))));
        assert_eq!(app.drawn_picked(), Some((plan.clone(), 1..5)));
        let _ = app.update(Message::Transform(TransformKind::Move));
        click(&mut app, -10.0, -5.0);
        click(&mut app, -9.0, -3.0);
        assert!(app.modeller.transform.is_none());
        assert!(close(&corners(&app, 1..5), &[[11.0, 12.0], [13.0, 12.0], [13.0, 13.0], [11.0, 13.0]]), "{:?}", corners(&app, 1..5));
        assert_eq!(app.mark_pick, Some(MarkPick::Line(1)), "it stays picked");
        // Copy leaves it and makes another rectangle after the other lines, picked
        let _ = app.update(Message::Transform(TransformKind::Copy));
        click(&mut app, -10.0, -5.0);
        click(&mut app, -15.0, -5.0);
        assert_eq!(app.document.view_lines(&plan).len(), 9);
        assert_eq!(app.document.view_shapes(&plan).iter().map(|s| (s.kind, s.run())).collect::<Vec<_>>(), [(ShapeKind::Rectangle, 1..5), (ShapeKind::Rectangle, 5..9)]);
        assert!(close(&corners(&app, 5..9), &[[6.0, 12.0], [8.0, 12.0], [8.0, 13.0], [6.0, 13.0]]));
        assert_eq!(app.mark_pick, Some(MarkPick::Line(5)));
        // Rotate turns the copy a quarter about a point: from east of it to north of it
        let _ = app.update(Message::Transform(TransformKind::Rotate));
        click(&mut app, -10.0, -10.0);
        click(&mut app, -5.0, -10.0);
        click(&mut app, -10.0, -5.0);
        assert!(close(&corners(&app, 5..9), &[[-32.0, 6.0], [-32.0, 8.0], [-33.0, 8.0], [-33.0, 6.0]]), "{:?}", corners(&app, 5..9));
        // Mirror leaves a mirrored copy of the line alone, which is no shape
        let _ = app.update(Message::PickMark(Some(MarkPick::Line(0))));
        let _ = app.update(Message::Transform(TransformKind::Mirror));
        click(&mut app, -10.0, -10.0);
        click(&mut app, -10.0, -5.0);
        assert_eq!(app.document.view_lines(&plan).len(), 10);
        assert_eq!(app.document.view_shapes(&plan).len(), 2);
        let l = app.document.view_lines(&plan)[9];
        assert!(close(&l, &[[-40.0, 20.0], [-41.0, 20.0]]), "{l:?}");
        // the wall did not move with any of it
        assert!(near(ends(&app, ElementId(1)).0, [0.0, 0.0]));
    }

    #[test]
    fn move_takes_the_selected_wall_from_one_click_to_the_next_and_undo_brings_it_back() {
        let (mut app, id) = a_wall();
        let _ = app.update(Message::Transform(TransformKind::Move));
        assert!(app.modeller.transform.is_some());
        click(&mut app, 10.0, 5.0);
        click(&mut app, 12.0, 8.0);
        let (a, b) = ends(&app, id);
        assert!(near(a, [2.0, 3.0]) && near(b, [6.0, 3.0]), "{a} {b}");
        assert!(app.modeller.transform.is_none(), "done after its two clicks");
        assert_eq!(app.selected_modelled(), [id], "what was moved stays selected");
        assert_eq!(app.modeller.model.len(), 1);
        let _ = app.update(Message::Undo);
        let (a, b) = ends(&app, id);
        assert!(near(a, [0.0, 0.0]) && near(b, [4.0, 0.0]), "one step back: {a} {b}");
    }

    #[test]
    fn copy_leaves_the_wall_and_makes_another_with_the_next_number() {
        let (mut app, id) = a_wall();
        let _ = app.update(Message::Transform(TransformKind::Copy));
        let ink = iced::Color::BLACK;
        assert!(app.placing_overlay(ink).is_none());
        click(&mut app, 10.0, 5.0);
        let source = app.placing_overlay(ink).unwrap().faces;
        assert!(!source.is_empty());
        let (x, y) = app.on_screen(DVec3::new(10.0, 8.0, 0.0), 1000.0, 800.0).unwrap();
        let hover = Navigate::Hover { x, y, width: 1000.0, height: 800.0 };
        let _ = app.update(Message::Navigate(hover.clone()));
        let preview = app.placing_overlay(ink).unwrap();
        assert_eq!(app.modeller.model.len(), 1);
        assert_eq!(preview.faces[0][0][0] - source[0][0][0], glam::Vec3::new(0.0, 3.0, 0.0));
        let _ = app.update(Message::Navigate(Navigate::HoverOff));
        assert!(app.placing_overlay(ink).is_none());
        let _ = app.update(Message::Navigate(hover));
        click(&mut app, 10.0, 8.0);
        // the copy stays on, from the same base point, for the next copy
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.len() == 1));
        let walls: Vec<&bim_core::Element> = app.modeller.model.iter().filter(|e| e.class() == "IfcWall").collect();
        assert_eq!(walls.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Wall 1", "Wall 2"]);
        let (a, b) = ends(&app, id);
        assert!(near(a, [0.0, 0.0]) && near(b, [4.0, 0.0]), "the first stays");
        let copy = walls[1].id;
        let (a, b) = ends(&app, copy);
        assert!(near(a, [0.0, 3.0]) && near(b, [4.0, 3.0]), "{a} {b}");
        assert_eq!(app.selected_modelled(), [copy], "the copy is selected, to copy on");
    }

    #[test]
    fn rotate_turns_about_the_first_click_by_the_angle_between_the_next_two() {
        let (mut app, id) = a_wall();
        let _ = app.update(Message::Transform(TransformKind::Rotate));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        assert!(app.modeller.transform.is_some(), "a turn takes three clicks");
        click(&mut app, 0.0, 5.0);
        let (a, b) = ends(&app, id);
        assert!(near(a, [0.0, 0.0]) && near(b, [0.0, 4.0]), "a quarter turn: {a} {b}");
    }

    #[test]
    fn x_and_y_typed_while_turning_in_3d_are_the_axis_it_turns_about() {
        let mut app = modelling();
        let run = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { start: a, end: b, profile: bim_core::ProfileDef::Circle { diameter: 0.1 }, roll: 0.0, role: bim_core::LinearRole::Pipe });
        let id = app.add_element("Pipe", None, run(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0))).unwrap();
        let _ = app.update(Message::Escape);
        app.select_modelled(id);
        app.keep_model_history();
        let _ = app.update(Message::Transform(TransformKind::Rotate));
        assert!(app.turns_in_3d());
        // X, then Y in its place; the same key again is upright
        for (key, axis) in [('x', Some(DVec3::X)), ('y', Some(DVec3::Y)), ('y', None), ('y', Some(DVec3::Y)), ('z', None), ('y', Some(DVec3::Y))] {
            let _ = app.update(Message::ToolAxis(key));
            assert_eq!(app.modeller.transform.as_ref().unwrap().upright, axis, "{key}");
        }
        click(&mut app, 0.0, 0.0);
        enter(&mut app, "-90");
        let grid = app.modeller.model.grid;
        let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&grid) else { panic!("a pipe") };
        assert!(l.start.length() < 1e-6 && (l.end - DVec3::new(0.0, 0.0, 4.0)).length() < 1e-6, "a riser now: {l:?}");
        let _ = app.update(Message::Undo);
        let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&grid) else { panic!("a pipe") };
        assert!((l.end.x - 4.0).abs() < 1e-6, "in one step");
    }

    /// The walls of the model as they lie, in the order they were made.
    fn walls_of(app: &App) -> Vec<(DVec2, DVec2)> {
        let ids: Vec<ElementId> = app.modeller.model.iter().filter(|e| e.class() == "IfcWall").map(|e| e.id).collect();
        ids.into_iter().map(|id| ends(app, id)).collect()
    }

    /// `text` typed and Enter, as the keys send them.
    fn enter(app: &mut App, text: &str) {
        for c in text.chars() {
            let _ = app.update(Message::ToolDigit(c));
        }
        let _ = app.update(Message::MeasureFinish);
    }

    #[test]
    fn scale_makes_a_wall_longer_about_its_base_point_by_clicks_or_a_typed_factor() {
        let (mut app, id) = a_wall();
        // three clicks: about the wall's start, a length of 2 m becomes 4 m: twice as long
        let _ = app.update(Message::Transform(TransformKind::Scale));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 2.0, 0.0);
        click(&mut app, 4.0, 0.0);
        assert!(app.modeller.transform.is_none());
        let (a, b) = ends(&app, id);
        assert!(near(a, [0.0, 0.0]) && near(b, [8.0, 0.0]), "{a} {b}");
        assert_eq!(app.modeller.model.len(), 1, "scaled, not copied");
        // a factor typed after the base point: half as long again, about its end
        app.select_modelled(id);
        let _ = app.update(Message::Transform(TransformKind::Scale));
        click(&mut app, 8.0, 0.0);
        for c in "0,5".chars() {
            let _ = app.update(Message::ToolDigit(c));
        }
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.transform.is_none());
        let (a, b) = ends(&app, id);
        assert!(near(a, [4.0, 0.0]) && near(b, [8.0, 0.0]), "{a} {b}");
        // one step takes it back
        let _ = app.update(Message::Undo);
        assert!(near(ends(&app, id).1, [8.0, 0.0]) && near(ends(&app, id).0, [0.0, 0.0]));
    }

    #[test]
    fn split_cuts_a_wall_in_two_where_it_is_clicked_and_a_drawn_line_too() {
        let (mut app, id) = a_wall();
        let _ = app.update(Message::SplitTool);
        assert!(app.modeller.split);
        // a click off every element cuts nothing; one on the wall cuts it there
        click(&mut app, 2.0, 9.0);
        assert_eq!(app.modeller.model.len(), 1);
        // (the click snaps as every click does: seen from this far, to the wall's middle)
        click(&mut app, 1.7, 0.0);
        assert_eq!(app.modeller.model.len(), 2);
        assert!(app.modeller.split, "on for the next cut");
        let other = app.modeller.model.iter().map(|e| e.id).find(|e| *e != id).unwrap();
        let ((a, b), (c, d)) = (ends(&app, id), ends(&app, other));
        assert!(near(a, [0.0, 0.0]) && near(b, [2.0, 0.0]) && near(c, [2.0, 0.0]) && near(d, [4.0, 0.0]), "{a} {b} {c} {d}");
        // unsnapped, the cut is where it is asked for
        let third = app.split_element(id, DVec2::new(0.6, 0.3)).expect("a cut");
        assert!(near(ends(&app, id).1, [0.6, 0.0]) && near(ends(&app, third).0, [0.6, 0.0]) && near(ends(&app, third).1, [2.0, 0.0]));
        let _ = app.update(Message::Undo);
        // a cut at an end makes nothing
        assert!(app.split_element(id, DVec2::new(0.0, 0.0)).is_none());
        assert_eq!(app.modeller.model.len(), 2);
        // Esc ends it, and one step takes the cut back
        let _ = app.update(Message::Escape);
        assert!(!app.modeller.split);
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.len(), 1);
        assert!(near(ends(&app, id).1, [4.0, 0.0]));
    }

    #[test]
    fn a_ramp_is_drawn_with_two_clicks_and_rises_from_its_lower_end() {
        use bim_core::{PlanarDef, SlabRole};
        let (mut app, _) = a_wall();
        let before = app.modeller.model.len();
        let _ = app.update(Message::RampTool);
        assert!(app.modeller.ramp == Some(None) && app.ramp_hint(openaec_ui::Language::English).is_some());
        // its lower end, then its upper end six metres on
        click(&mut app, 0.0, 5.0);
        assert!(matches!(app.modeller.ramp, Some(Some(_))));
        assert_eq!(app.modeller.model.len(), before, "one click makes nothing yet");
        // the outline shows before the second click, and the bar says how steep
        let (sx, sy) = app.on_screen(DVec3::new(6.0, 5.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        assert!(!app.placing_overlay(iced::Color::BLACK).expect("a preview").faces.is_empty());
        assert!(app.ramp_hint(openaec_ui::Language::English).unwrap().contains("1:"), "{:?}", app.ramp_hint(openaec_ui::Language::English));
        click(&mut app, 6.0, 5.0);
        assert_eq!(app.modeller.model.len(), before + 1);
        assert_eq!(app.modeller.ramp, Some(None), "on for the next ramp");
        let grid = app.modeller.model.grid;
        let rise = app.ramp_rise();
        let (outline, slope, class) = app.modeller.model.iter().find_map(|e| match e.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, slope, role: SlabRole::Ramp, .. }, .. }) => Some((outline, slope, e.class())),
            _ => None,
        }).expect("a ramp");
        assert_eq!(class, "IfcRamp");
        // 1.2 m wide about the line clicked, rising from its last edge (the lower end) to the storey above
        let (lo, hi) = outline.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
        assert!((lo.x - 0.0).abs() < 1e-6 && (hi.x - 6.0).abs() < 1e-6 && (lo.y - 4.4).abs() < 1e-6 && (hi.y - 5.6).abs() < 1e-6, "{lo} {hi}");
        let slope = slope.expect("it rises");
        assert_eq!(slope.edge, 3);
        assert!((slope.angle.tan() - rise / 6.0).abs() < 1e-9 && rise > 0.0, "{} {rise}", slope.angle);
        assert!(near(outline[3], [0.0, 5.6]) && near(outline[0], [0.0, 4.4]), "its last edge is the lower end: {outline:?}");
        // Esc ends the tool; one step takes the ramp back
        let _ = app.update(Message::Escape);
        assert!(app.modeller.ramp.is_none());
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.len(), before);
    }

    #[test]
    fn a_move_follows_the_cursor_and_says_so_in_its_pointer() {
        let (mut app, id) = a_wall();
        let hover = |app: &mut App, x: f64, y: f64| {
            let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
            let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        };
        assert_eq!(TransformKind::Move.pointer(), iced::mouse::Interaction::Move);
        assert_eq!(TransformKind::Copy.pointer(), iced::mouse::Interaction::Copy);
        let _ = app.update(Message::Transform(TransformKind::Move));
        // before the base point the cursor's point shows
        hover(&mut app, 0.5, 3.3);
        let before = app.placing_overlay(iced::Color::BLACK).expect("the cursor");
        assert!(before.faces.is_empty() && before.points.is_empty());
        // after it the wall hangs on the cursor, with the line it is moved along
        click(&mut app, 0.0, 3.3);
        hover(&mut app, 2.0, 6.3);
        let shown = app.placing_overlay(iced::Color::BLACK).expect("the wall at the cursor");
        let way = shown.faces.last().unwrap();
        assert!((way[0][0] - Vec3::new(0.0, 3.3, 0.0)).length() < 1e-3 && (way[0][1] - Vec3::new(2.0, 6.3, 0.0)).length() < 1e-3, "{way:?}");
        let ghost: Vec<Vec3> = shown.faces[..shown.faces.len() - 1].iter().flatten().flatten().copied().collect();
        assert!(!ghost.is_empty());
        let (lo, hi) = ghost.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        assert!((lo.x - 2.0).abs() < 0.3 && (hi.x - 6.0).abs() < 0.3 && lo.y > 2.5 && hi.y < 3.5, "{lo} {hi}");
        // the wall itself has not moved yet; the second click moves it there
        assert!(near(ends(&app, id).0, [0.0, 0.0]));
        click(&mut app, 2.0, 6.3);
        assert!(near(ends(&app, id).0, [2.0, 3.0]) && app.placing_overlay(iced::Color::BLACK).is_none());
    }

    #[test]
    fn a_mirror_shows_its_axis_and_the_image_across_it_before_the_second_click() {
        let (mut app, id) = a_wall();
        let hover = |app: &mut App, x: f64, y: f64| {
            let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
            let _ = app.update(Message::Navigate(Navigate::Hover { x: sx, y: sy, width: 1000.0, height: 800.0 }));
        };
        let _ = app.update(Message::Transform(TransformKind::Mirror));
        // before the first click the cursor's point shows, and nothing else
        hover(&mut app, -1.0, 3.3);
        let before = app.placing_overlay(iced::Color::BLACK).expect("the cursor");
        assert!(before.faces.is_empty() && before.points.is_empty());
        // the axis from the first point to the cursor, and the wall's image across it
        click(&mut app, -1.0, 3.3);
        hover(&mut app, 5.3, 3.3);
        let shown = app.placing_overlay(iced::Color::BLACK).expect("the axis");
        assert_eq!(shown.points.len(), 1);
        let axis = shown.faces.last().unwrap();
        assert_eq!(axis.len(), 1);
        assert!((axis[0][0] - Vec3::new(-1.0, 3.3, 0.0)).length() < 1e-3 && (axis[0][1] - Vec3::new(5.3, 3.3, 0.0)).length() < 1e-3, "{axis:?}");
        let image: Vec<Vec3> = shown.faces[..shown.faces.len() - 1].iter().flatten().flatten().copied().collect();
        assert!(!image.is_empty(), "the wall across the axis");
        let (lo, hi) = image.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
        assert!(lo > 6.0 && hi < 7.2, "about y = 6.6: {lo} to {hi}");
        // it turns with the cursor: an upright axis puts the image to the other side
        hover(&mut app, -1.0, 8.0);
        let turned = app.placing_overlay(iced::Color::BLACK).unwrap();
        let xs: Vec<f32> = turned.faces[..turned.faces.len() - 1].iter().flatten().flatten().map(|p| p.x).collect();
        assert!(xs.iter().all(|x| *x < -1.9 && *x > -6.1), "{xs:?}");
        // the second click makes what was shown, and the preview is gone
        click(&mut app, -1.0, 8.0);
        assert!(app.modeller.transform.is_none() && app.placing_overlay(iced::Color::BLACK).is_none());
        assert_eq!(app.modeller.model.len(), 2);
        assert!(near(ends(&app, id).0, [0.0, 0.0]), "the wall itself stays");
    }

    #[test]
    fn an_array_makes_a_row_of_copies_a_step_apart_and_is_one_step_to_take_back() {
        let (mut app, _) = a_wall();
        let _ = app.update(Message::Transform(TransformKind::Array));
        click(&mut app, 10.0, 5.0);
        click(&mut app, 10.0, 8.0);
        // the points are in: nothing is made until the number is given
        assert_eq!(app.modeller.model.len(), 1);
        assert!(app.array_counting());
        assert_eq!(app.placing_overlay(iced::Color::BLACK).unwrap().faces.len() % 2, 0, "three to begin with: two copies shown");
        assert!(!app.tool_digit('<'), "the number is digits");
        enter(&mut app, "4");
        let walls = walls_of(&app);
        assert_eq!(walls.len(), 4);
        for (k, (a, b)) in walls.iter().enumerate() {
            assert!(near(*a, [0.0, 3.0 * k as f64]) && near(*b, [4.0, 3.0 * k as f64]), "{k}: {a} {b}");
        }
        assert!(app.modeller.transform.is_none() && app.modeller.length_typed.is_empty());
        assert_eq!(app.selected_modelled().len(), 3, "the copies are selected");
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.len(), 1, "one step back takes the row");
        // the number is kept for the next array, which a click makes as it is
        app.select_modelled(ElementId(1));
        let _ = app.update(Message::Transform(TransformKind::Array));
        click(&mut app, 10.0, 5.0);
        click(&mut app, 10.0, 6.0);
        click(&mut app, 20.0, 20.0);
        assert_eq!(walls_of(&app).len(), 4);
    }

    #[test]
    fn an_array_to_the_last_spreads_its_copies_and_takes_a_typed_distance() {
        let (mut app, _) = a_wall();
        let _ = app.update(Message::Transform(TransformKind::Array));
        // Tab: the points say where the last one comes
        assert!(app.tool_tab() && app.modeller.array_last);
        click(&mut app, 10.0, 5.0);
        let (x, y) = app.on_screen(DVec3::new(10.0, 9.0, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
        enter(&mut app, "6000");
        assert!(app.array_counting(), "the distance is in, the number is next");
        enter(&mut app, "5");
        let walls = walls_of(&app);
        assert_eq!(walls.len(), 5);
        for (k, (a, _)) in walls.iter().enumerate() {
            assert!(near(*a, [0.0, 1.5 * k as f64]), "{k}: {a}");
        }
    }

    #[test]
    fn a_radial_array_turns_its_copies_about_the_centre() {
        let (mut app, _) = a_wall();
        let _ = app.update(Message::Transform(TransformKind::ArrayRadial));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        click(&mut app, 0.0, 5.0);
        assert!(app.array_counting() && app.modeller.model.len() == 1);
        enter(&mut app, "3");
        let walls = walls_of(&app);
        assert_eq!(walls.len(), 3);
        assert!(near(walls[1].1, [0.0, 4.0]) && near(walls[2].1, [-4.0, 0.0]), "a quarter turn each: {:?}", walls);
        // to the last, a whole turn typed: spread evenly round the circle
        let _ = app.update(Message::Undo);
        app.select_modelled(ElementId(1));
        let _ = app.update(Message::Transform(TransformKind::ArrayRadial));
        app.modeller.array_last = true;
        click(&mut app, 0.0, 0.0);
        enter(&mut app, "360");
        assert!(app.array_counting());
        enter(&mut app, "4");
        let walls = walls_of(&app);
        assert_eq!(walls.len(), 4);
        assert!(near(walls[1].1, [0.0, 4.0]) && near(walls[2].1, [-4.0, 0.0]) && near(walls[3].1, [0.0, -4.0]), "{:?}", walls);
    }

    #[test]
    fn ar_is_the_array_of_what_is_selected_and_the_arc_with_nothing_selected() {
        let (mut app, _) = a_wall();
        use suite_modeller::keys::ModelKey;
        let l = openaec_ui::Language::English;
        let _ = app.update(Message::ModelKey(ModelKey::Array, l));
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::Array));
        let _ = app.update(Message::Escape);
        let _ = app.update(Message::Escape);
        let _ = app.update(Message::ModelKey(ModelKey::ArrayRadial, l));
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.kind == TransformKind::ArrayRadial));
        // nothing selected: the arc on the view, as before
        let _ = app.update(Message::Escape);
        app.click(None, false);
        assert!(app.selected_modelled().is_empty());
        let _ = app.update(Message::ModelKey(ModelKey::Array, l));
        assert!(app.modeller.transform.is_none());
    }

    #[test]
    fn mirror_makes_a_copy_across_the_axis_that_keeps_its_sides_and_its_openings() {
        let (mut app, id) = a_wall();
        // a door 0.5 from the wall's start
        let grid = app.modeller.model.grid;
        let mut e = app.modeller.model.get(id).cloned().unwrap();
        let mut shape = e.shape_in_project(&grid);
        if let Shape::Planar(p) = &mut shape {
            p.openings.push(Opening { along: 0.5, sill: 0.0, width: 0.9, height: 2.1, framing: None });
        }
        e = e.reshaped(&grid, shape);
        app.modeller.model.replace(e).unwrap();
        app.show_modelled();
        app.select_modelled(id);
        let _ = app.update(Message::Transform(TransformKind::Mirror));
        // the axis: the line x = 5
        click(&mut app, 5.0, -3.0);
        click(&mut app, 5.0, 3.0);
        assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcWall").count(), 2, "the wall and its mirror image");
        let copy = app.selected_modelled()[0];
        assert_ne!(copy, id);
        let (a, b) = ends(&app, copy);
        // its ends changed places, so it still runs the way the first does
        assert!(near(a, [6.0, 0.0]) && near(b, [10.0, 0.0]), "{a} {b}");
        let Shape::Planar(p) = app.modeller.model.get(copy).unwrap().shape_in_project(&grid) else { panic!() };
        // the door, 0.5 from the first's start, is 0.5 from the image's end: at x = 9.5 back to 8.6
        assert!((p.openings[0].along - 2.6).abs() < 1e-9, "{:?}", p.openings);
    }

    /// A ledge beam from (`x`, 0) to (`x` + 6, 0), its nib to the south, with closer stirrups over
    /// its first metre.
    fn a_ledge_beam(app: &mut App, x: f64) -> ElementId {
        use bim_core::{LinearDef, ProfileDef};
        let shape = bim_library::ProfileShape::Ledge { h: 1.0, b: 0.5, web: 0.2, left: 0.1, left_seat: 0.4, right_seat: 0.7, nib: 0.1, nib_h: 0.2 };
        let profile = ProfileDef::Catalogue { designation: "Ledge".into(), shape };
        let id = app.add_element("Beam", None, Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 3.0), end: DVec3::new(x + 6.0, 0.0, 3.0), profile, roll: 0.0, role: Default::default() })).unwrap();
        let mut e = app.modeller.model.get(id).cloned().unwrap();
        e.reinforcement = Some(Default::default());
        e.extras = vec![bim_core::reinforcement::Extra::Stirrups { from: 0.0, to: 1.0, diameter: 0.008, spacing: 0.1, sort: None }];
        app.modeller.model.replace(e).unwrap();
        app.show_modelled();
        id
    }

    /// How far a member of [`a_ledge_beam`] stands out below its shoulder, to the south and to the
    /// north, and the middle of its closer stirrups.
    fn ledge_sides(app: &App, id: ElementId) -> (f64, f64, f64) {
        let model = &app.modeller.model;
        let e = model.get(id).unwrap();
        let origin = model.grid.origin(e.tile);
        let (mut south, mut north) = (f64::MAX, f64::MIN);
        let concrete = model.evaluate(id).unwrap().into_iter().find(|p| p.class != bim_core::reinforcement::BAR_CLASS).unwrap();
        for p in bim_core::Mesh::of(&concrete.solid).unwrap().positions {
            let p = origin + p;
            // (between the underside of the nib and its top)
            if p.z > 2.65 && p.z < 2.95 { (south, north) = (south.min(p.y), north.max(p.y)); }
        }
        let Shape::Linear(l) = e.shape_in_project(&model.grid) else { panic!() };
        let bim_core::reinforcement::Extra::Stirrups { from, to, .. } = e.extras[0] else { panic!() };
        (south, north, (l.start + (l.end - l.start).normalize() * ((from + to) / 2.0)).x)
    }

    #[test]
    fn a_beam_whose_sides_differ_is_mirrored_with_its_profile_and_its_reinforcement() {
        let (mut app, _) = a_wall();
        let id = a_ledge_beam(&mut app, 0.0);
        let was = ledge_sides(&app, id);
        assert!((was.0 + 0.3).abs() < 1e-6 && (was.2 - 0.5).abs() < 1e-9, "the nib is at the south: {was:?}");
        app.select_modelled(id);
        let _ = app.update(Message::Transform(TransformKind::Mirror));
        // across x = 10: its image has the nib at the south too, and its closer stirrups at the far end
        click(&mut app, 10.0, -3.0);
        click(&mut app, 10.0, 3.0);
        let image = app.selected_modelled()[0];
        assert_ne!(image, id);
        let now = ledge_sides(&app, image);
        assert!((now.0 - was.0).abs() < 1e-6 && (now.1 - was.1).abs() < 1e-6 && (now.2 - 19.5).abs() < 1e-9, "{now:?} of {was:?}");
    }

    #[test]
    fn beams_are_flipped_about_their_own_axis_in_one_step() {
        let (mut app, _) = a_wall();
        let ids = [a_ledge_beam(&mut app, 0.0), a_ledge_beam(&mut app, 20.0)];
        let was = ids.map(|id| ledge_sides(&app, id));
        app.keep_model_history();
        app.select_modelled(ids[0]);
        app.select_modelled_all(&ids);
        let _ = app.update(Message::FlipMembers);
        for (id, was) in ids.iter().zip(was) {
            let now = ledge_sides(&app, *id);
            // the sides change places, the stirrups stay where they are
            assert!((now.0 + was.1).abs() < 1e-6 && (now.1 + was.0).abs() < 1e-6 && (now.2 - was.2).abs() < 1e-9, "{now:?} of {was:?}");
        }
        assert_eq!(app.selected_modelled().len(), 2, "they stay selected");
        let _ = app.update(Message::Undo);
        assert_eq!(ids.map(|id| ledge_sides(&app, id)), was);
        // a beam that is the same on both sides has nothing to flip
        let plain = app.add_element("Beam", None, Shape::Linear(bim_core::LinearDef { start: DVec3::new(0.0, 9.0, 3.0), end: DVec3::new(6.0, 9.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0, role: Default::default() })).unwrap();
        app.select_modelled(plain);
        assert!(app.members_to_flip().is_empty());
    }

    #[test]
    fn the_reinforcement_of_a_beam_is_given_to_those_of_its_type_without_any() {
        use bim_core::reinforcement::Extra;
        let (mut app, _) = a_wall();
        let ids: Vec<_> = (0..4).map(|k| a_ledge_beam(&mut app, 20.0 * f64::from(k))).collect();
        let change = |app: &mut App, id, f: &dyn Fn(&mut bim_core::Element)| { let mut e = app.modeller.model.get(id).cloned().unwrap(); f(&mut e); app.modeller.model.replace(e).unwrap(); };
        // the first with closer stirrups at both ends; the second has its own; the third is longer
        // and the fourth has another profile, both without any
        let closer = |from: f64, to: f64| Extra::Stirrups { from, to, diameter: 0.008, spacing: 0.1, sort: None };
        change(&mut app, ids[0], &|e| e.extras = vec![closer(0.2, 1.2), closer(4.8, 5.8)]);
        change(&mut app, ids[2], &|e| { (e.reinforcement, e.extras) = (None, Vec::new()); if let Shape::Linear(l) = &mut e.shape { l.end.x += 2.0; } });
        change(&mut app, ids[3], &|e| { (e.reinforcement, e.extras) = (None, Vec::new()); if let Shape::Linear(l) = &mut e.shape { l.profile = bim_core::ProfileDef::Rectangle { width: 0.3, height: 0.5 }; } });
        app.show_modelled();
        app.keep_model_history();
        let own = app.modeller.model.get(ids[1]).cloned();
        app.select_modelled(ids[0]);
        let _ = app.update(Message::ReinforceType);
        let get = |app: &App, k: usize| app.modeller.model.get(ids[k]).cloned().unwrap();
        assert_eq!(get(&app, 2).reinforcement, get(&app, 0).reinforcement);
        let Extra::Stirrups { from, to, .. } = get(&app, 2).extras[1] else { panic!() };
        assert!((from - 6.8).abs() < 1e-9 && (to - 7.8).abs() < 1e-9, "as far from its own end: {from} {to}");
        assert_eq!(get(&app, 2).extras[0], closer(0.2, 1.2));
        assert!(Some(get(&app, 1)) == own && get(&app, 3).reinforcement.is_none());
        let _ = app.update(Message::Undo);
        assert!(get(&app, 2).reinforcement.is_none() && get(&app, 2).extras.is_empty());
    }

    #[test]
    fn a_beam_gets_closer_stirrups_and_more_bars_at_a_press() {
        use bim_core::reinforcement::Extra;
        use crate::app::kinds::modeller::rebar::MemberExtra;
        let (mut app, _) = a_wall();
        let line = bim_core::LinearDef { role: Default::default(), start: DVec3::new(0.0, 20.0, 3.0), end: DVec3::new(7.0, 20.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 0.5, height: 0.54 }, roll: 0.0 };
        let id = app.add_element("Beam", None, Shape::Linear(line)).unwrap();
        app.show_modelled();
        app.keep_model_history();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        let extras = |app: &App| app.modeller.model.get(id).unwrap().extras.clone();
        let _ = app.update(Message::ExtraAdd(MemberExtra::EndStirrups));
        let r = app.modeller.model.get(id).unwrap().reinforcement.unwrap();
        let [Extra::Stirrups { from: a, to: b, spacing, .. }, Extra::Stirrups { from: c, to: d, .. }] = extras(&app)[..] else { panic!("{:?}", extras(&app)) };
        assert!((a - r.cover).abs() < 1e-9 && (b - a - 1.0).abs() < 1e-9 && (d - 7.0 + r.cover).abs() < 1e-9 && (d - c - 1.0).abs() < 1e-9);
        assert_eq!(spacing, r.spacing / 2.0);
        let _ = app.update(Message::ExtraAdd(MemberExtra::Below));
        let _ = app.update(Message::ExtraAdd(MemberExtra::EndTops));
        assert!(matches!(extras(&app)[2..], [Extra::Bars { top: false, .. }, Extra::Bars { top: true, .. }, Extra::Bars { top: true, .. }]));
        // a step each
        let _ = app.update(Message::Undo);
        assert_eq!(extras(&app).len(), 3);
        let _ = app.update(Message::Undo);
        let _ = app.update(Message::Undo);
        assert!(extras(&app).is_empty());
    }

    #[test]
    fn a_pile_cap_gets_a_basket_and_a_column_a_cage() {
        use bim_core::reinforcement::BarKind;
        let (mut app, _) = a_wall();
        let block = |app: &mut App, x: f64, width: f64, height: f64, up: f64| {
            let line = bim_core::LinearDef { role: Default::default(), start: DVec3::new(x, 20.0, -up), end: DVec3::new(x, 20.0, 0.0), profile: bim_core::ProfileDef::Rectangle { width, height }, roll: 0.0 };
            app.add_element("Column", None, Shape::Linear(line)).unwrap()
        };
        let (cap, column) = (block(&mut app, 0.0, 2.2, 3.1, 1.2), block(&mut app, 10.0, 0.4, 0.4, 3.0));
        app.show_modelled();
        app.keep_model_history();
        let given = |app: &App, id| app.modeller.model.get(id).unwrap().reinforcement;
        app.select_modelled(column);
        let _ = app.update(Message::Reinforce(true));
        assert!(given(&app, column).is_some_and(|r| !r.basket));
        app.select_modelled(cap);
        let _ = app.update(Message::Reinforce(true));
        let laid = given(&app, cap).unwrap();
        assert!(laid.basket && laid.bottom.count == 14 && laid.side.count == 20, "{laid:?}");
        let rows = laid.bars(&bim_core::Profile::rectangle(2.2, 3.1).unwrap(), 1.2).unwrap();
        assert_eq!(rows.iter().map(|b| b.kind).collect::<Vec<_>>(), [BarKind::Top, BarKind::Bottom, BarKind::Side, BarKind::Stirrup, BarKind::Top]);
        // its sizes are those of a basket, and it can be a cage again: a step each
        let _ = app.update(Message::Basket(false));
        assert!(!given(&app, cap).unwrap().basket);
        let _ = app.update(Message::Undo);
        assert_eq!(given(&app, cap), Some(laid));
        let _ = app.update(Message::Undo);
        assert_eq!(given(&app, cap), None);
        // the caps have a schedule of their own: equal ones under one mark, what has none last
        app.select_modelled(cap);
        let _ = app.update(Message::Reinforce(true));
        {
            let more = [("PO10", 4.0, 2.2), ("PO2", 30.0, 1.0), ("PO2", 34.0, 1.0)].map(|(mark, x, wide)| {
                let id = block(&mut app, x, wide, 2.2, 1.2);
                let mut e = app.modeller.model.get(id).unwrap().clone();
                (e.mark, e.reinforcement) = (Some(mark.into()), Some(laid));
                app.modeller.model.edit_connected(vec![e], &[]).unwrap();
                id
            });
            app.show_modelled();
            let listed = app.schedules.iter().find(|s| ["Poerenstaat", "Pile cap schedule"].contains(&s.name.as_str())).expect("a schedule");
            let said: Vec<String> = listed.rows.iter().map(|r| r.cells.iter().enumerate().filter(|(k, _)| *k != 5 && *k != 6 && *k != 7).map(|(_, c)| c.clone().unwrap_or_default()).collect::<Vec<_>>().join(" ")).collect();
            assert_eq!((listed.columns.len(), said.len()), (9, 4), "{said:?}");
            assert_eq!(said[..3], ["PO2 2 2200 1000 1200 5.3", "PO10 1 2200 2200 1200 5.8", " 1 3100 2200 1200 8.2"]);
            assert!(said[3].contains(" 4 ") && said[3].ends_with(" 19.3"), "{said:?}");
            assert_eq!(listed.rows[0].elements, [more[1].0, more[2].0]);
            // on a sheet it is a table that says the same, and follows it
            let name = listed.name.clone();
            app.keep_model_history();
            let _ = app.update(Message::NewSheet("Caps"));
            let sheet: std::sync::Arc<str> = app.active_doc_sheet.as_deref().unwrap().into();
            assert!(app.schedules_to_place(app.document.sheet(&sheet).unwrap()).contains(&name));
            let _ = app.update(Message::PlaceSchedule(sheet.clone(), name.clone()));
            let placed = app.document.sheet(&sheet).unwrap().views[0].plan.clone();
            assert!(!app.schedules_to_place(app.document.sheet(&sheet).unwrap()).contains(&name), "once on a sheet");
            let table = |app: &App| app.document.view_tags(&placed).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
            let all = table(&app);
            assert!([&name[..], "PO2", "PO10", "2200", "19.3"].iter().all(|t| all.iter().any(|a| a == t)), "{all:?}");
            app.select_modelled(more[0]);
            let _ = app.update(Message::DeletePicked);
            assert!(!table(&app).iter().any(|t| t == "PO10"), "{:?}", table(&app));
            let _ = app.update(Message::Undo);
            assert_eq!(table(&app), all);
            let _ = app.update(Message::Undo);
            assert!(app.document.sheet(&sheet).is_some_and(|s| s.views.is_empty()), "placing it is a step");
        }
    }

    #[test]
    fn align_moves_the_wall_square_to_the_line_clicked_first() {
        let (mut app, id) = a_wall();
        // a second wall along y = 3 to align to
        let shape = app.shape_for(ModelTool::Wall, DVec3::new(-2.0, 3.0, 0.0), DVec3::new(8.0, 3.0, 0.0));
        let other = app.add_element("Wall", None, shape).unwrap();
        app.show_modelled();
        app.select_modelled(id);
        let _ = app.update(Message::Transform(TransformKind::Align));
        click(&mut app, 12.0, 12.0);
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.line.is_none()), "a click on no line is not taken");
        click(&mut app, 7.0, 3.0);
        click(&mut app, 0.0, 0.0);
        let (a, b) = ends(&app, id);
        assert!(near(a, [0.0, 3.0]) && near(b, [4.0, 3.0]), "up to the line, not along it: {a} {b}");
        assert!(app.modeller.transform.is_none());
        // nothing selected: the wall under the second click moves, and its face clicked comes
        // onto the face clicked of the other
        app.sel.clear();
        let half = match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(w) => w.total_thickness() / 2.0,
            other => panic!("{other:?}"),
        };
        let _ = app.update(Message::Transform(TransformKind::Move));
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.elements.is_empty()), "a move with nothing selected waits for its first click");
        let _ = app.update(Message::Escape);
        assert!(app.modeller.transform.is_none());
        app.select_modelled(id);
        let _ = app.update(Message::Transform(TransformKind::Move));
        click(&mut app, 0.0, 3.0);
        click(&mut app, 0.0, 0.0);
        app.sel.clear();
        let _ = app.update(Message::Transform(TransformKind::Align));
        assert!(app.modeller.transform.is_some(), "Align starts with nothing selected");
        // the far face of the other wall, then the near face of this one
        click(&mut app, 7.0, 3.0 + half);
        click(&mut app, 2.0, -half);
        let (a, b) = ends(&app, id);
        assert!(near(a, [0.0, 3.0 + 2.0 * half]) && near(b, [4.0, 3.0 + 2.0 * half]), "face on face: {a} {b}");
        let _ = other;
    }

    #[test]
    fn align_brings_a_wall_end_onto_a_line_across_it_as_its_shape_handle_would_in_one_step() {
        let (mut app, id) = a_wall();
        // a wall across at x = 6, its face toward ours at 6 - half
        let shape = app.shape_for(ModelTool::Wall, DVec3::new(6.0, -3.0, 0.0), DVec3::new(6.0, 3.0, 0.0));
        app.add_element("Wall", None, shape).unwrap();
        app.show_modelled();
        app.keep_model_history();
        app.select_modelled(id);
        let half = match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(w) => w.total_thickness() / 2.0,
            other => panic!("{other:?}"),
        };
        let _ = app.update(Message::Transform(TransformKind::Align));
        click(&mut app, 6.0 - half, 2.0);
        // the end of the wall: it runs on to the face, its start stays
        click(&mut app, 4.0, 0.0);
        let (a, b) = ends(&app, id);
        assert!(near(a, [0.0, 0.0]) && near(b, [6.0 - half, 0.0]), "the end onto the face: {a} {b}");
        let _ = app.update(Message::Undo);
        let (a, b) = ends(&app, id);
        assert!(near(a, [0.0, 0.0]) && near(b, [4.0, 0.0]), "one step back: {a} {b}");
    }

    #[test]
    fn align_to_the_top_of_a_floor_brings_a_wall_top_onto_it_and_moves_nothing_else() {
        let (mut app, id) = a_wall();
        let outline = vec![DVec2::new(10.0, 0.0), DVec2::new(14.0, 0.0), DVec2::new(14.0, 4.0), DVec2::new(10.0, 4.0)];
        let slab = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.5, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
        app.add_element("Floor", None, slab).unwrap();
        app.show_modelled();
        app.keep_model_history();
        app.sel.clear();
        let _ = app.update(Message::Transform(TransformKind::Align));
        // the floor's top, clicked inside it away from its edges: a face, not a line
        click(&mut app, 12.0, 2.0);
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.line.is_none() && t.plane.is_some_and(|(on, n)| (on.z - 3.5).abs() < 1e-9 && n == DVec3::Z)), "the floor's top is the reference");
        // the wall's top, seen from above: its height runs up to the floor's top, its foot stays
        click(&mut app, 2.0, 0.0);
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, start, end }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!((base, height), (0.0, 3.5));
        assert!(near(start, [0.0, 0.0]) && near(end, [4.0, 0.0]), "it does not move: {start} {end}");
        assert!(app.modeller.transform.is_none());
    }

    #[test]
    fn esc_drops_the_points_then_the_transform_and_nothing_selected_waits_for_a_click() {
        let (mut app, id) = a_wall();
        let _ = app.update(Message::Transform(TransformKind::Move));
        click(&mut app, 1.0, 1.0);
        let _ = app.update(Message::Escape);
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.points.is_empty()));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.transform.is_none());
        assert!(near(ends(&app, id).0, [0.0, 0.0]), "nothing moved");
        app.sel.clear();
        let _ = app.update(Message::Transform(TransformKind::Move));
        assert!(app.modeller.transform.as_ref().is_some_and(|t| t.elements.is_empty() && t.points.is_empty()), "it waits for a click on an element");
    }
}

pub mod type_follow {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::type_follow::*;
    use crate::app::App;
    use bim_core::{BuildUpDef, ElementId, LinearDef, ProfileDef, Refusal, Shape};
    use bim_library::{Lang, Library, LinearRole};
    use openaec_ui::Language;

    use crate::app::buildups::BuildUpMessage;

    use crate::app::materials::MaterialMessage;

    use crate::app::profiles::ProfileMessage;

    use crate::app::systems::{Part, Size, SystemMessage};

    use crate::app::Message;


    use bim_core::element::PlanarForm;

    use bim_core::{PlanarDef, SystemDef};

    use bim_library::HatchKind;

    use glam::{DVec2, DVec3};

    pub fn wall(app: &App, x: f64, build_up: &str) -> Shape {
        let form = PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 };
        Shape::Planar(PlanarDef { form, thickness: 0.1, openings: Vec::new(), build_up: None }.with_build_up(BuildUpDef::from_library(&app.library, build_up)))
    }

    pub fn column(app: &App, x: f64, id: &str) -> Shape {
        let profile = linear_profile(&app.library, id).expect("a linear type of the library");
        Shape::Linear(LinearDef { start: DVec3::new(x, 10.0, 0.0), end: DVec3::new(x, 10.0, 3.0), profile, roll: 0.0, role: Default::default() })
    }

    pub fn thickness(app: &App, id: ElementId) -> f64 {
        match &app.modeller.model.get(id).unwrap().shape {
            Shape::Planar(p) => p.total_thickness(),
            _ => panic!("no wall"),
        }
    }

    pub fn profile(app: &App, id: ElementId) -> ProfileDef {
        match &app.modeller.model.get(id).unwrap().shape {
            Shape::Linear(l) => l.profile.clone(),
            _ => panic!("no column"),
        }
    }

    /// An app with a project of its own to model in.
    pub fn project() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app
    }

    #[test]
    fn walls_and_slabs_follow_their_build_up() {
        let mut app = project();
        let concrete = app.library.buildups.iter().find(|b| b.layers.len() == 1 && b.layers[0].material == "concrete" && b.role == bim_library::Role::Wall).expect("a concrete wall").id.clone();
        let other = app.library.buildups.iter().find(|b| b.id != concrete && b.role == bim_library::Role::Wall).unwrap().id.clone();
        let a = app.add_element("Wall", None, wall(&app, 0.0, &concrete)).unwrap();
        let b = app.add_element("Wall", None, wall(&app, 2.0, &concrete)).unwrap();
        let c = app.add_element("Wall", None, wall(&app, 4.0, &other)).unwrap();
        let before = (thickness(&app, a), thickness(&app, c));
        assert_eq!(app.type_use(TypeRef::BuildUp(&concrete)), Use { elements: vec![a, b], stale: Vec::new() });
        // the type gets thicker: its walls do, the other type's wall does not
        let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(concrete.clone())));
        let _ = app.update(Message::BuildUp(BuildUpMessage::Typed(0, "275".into())));
        let _ = app.update(Message::BuildUp(BuildUpMessage::Done));
        assert_eq!((thickness(&app, a), thickness(&app, b), thickness(&app, c)), (0.275, 0.275, before.1));
        assert_eq!(app.type_use(TypeRef::BuildUp(&concrete)), Use { elements: vec![a, b], stale: Vec::new() });
        // a layer more: the walls have it too
        let _ = app.update(Message::BuildUp(BuildUpMessage::AddLayer(0)));
        assert_eq!(thickness(&app, a), 0.55);
        // the change of the type and of its walls is one step: taken back, the type has one
        // layer again and so have its walls; made again, both have two
        assert!(app.can_undo());
        let _ = app.update(Message::Undo);
        assert_eq!((thickness(&app, a), app.library.buildup(&concrete).unwrap().layers.len()), (0.275, 1));
        assert!(app.type_use(TypeRef::BuildUp(&concrete)).stale.is_empty());
        let _ = app.update(Message::Redo);
        assert_eq!((thickness(&app, a), app.library.buildup(&concrete).unwrap().layers.len()), (0.55, 2));
        // a type changed without its elements (as in a file whose elements are older than
        // their type): the walls are told to be behind it, and are made as it is when asked
        crate::app::buildups::change(&mut app.library, &concrete, |b| b.layers[0].thickness = 0.3).unwrap();
        assert_eq!(app.type_use(TypeRef::BuildUp(&concrete)).stale, vec![a, b]);
        let _ = app.update(Message::BuildUp(BuildUpMessage::Follow));
        assert!((thickness(&app, a) - 0.575).abs() < 1e-12 && app.type_use(TypeRef::BuildUp(&concrete)).stale.is_empty());
        // a name of its own changes no element: its step shares the elements of the one before
        let base = app.modeller.base.model.clone();
        let _ = app.update(Message::BuildUp(BuildUpMessage::Named("Kernwand".into())));
        assert!(std::sync::Arc::ptr_eq(&base, &app.modeller.base.model));
        // and an element placed changes no type: its step shares the library, the standard, the
        // house style and the levels of the one before
        let base = app.modeller.base.clone();
        app.add_element("Wall", None, wall(&app, 9.0, &concrete)).unwrap();
        app.keep_model_history();
        let now = &app.modeller.base;
        assert_ne!(now.model, base.model);
        let shares = |a: bool, what: &str| assert!(a, "{what} copied");
        shares(std::sync::Arc::ptr_eq(now.library.as_ref().unwrap(), base.library.as_ref().unwrap()), "library");
        shares(std::sync::Arc::ptr_eq(now.standard.as_ref().unwrap(), base.standard.as_ref().unwrap()), "standard");
        shares(std::sync::Arc::ptr_eq(now.house.as_ref().unwrap(), base.house.as_ref().unwrap()), "house style");
        shares(std::sync::Arc::ptr_eq(&now.levels, &base.levels), "levels");
    }

    #[test]
    fn a_material_hatched_as_air_is_a_cavity_in_the_walls_made_of_it() {
        let mut app = project();
        let cavity_wall = app.library.buildups.iter().find(|b| b.layers.iter().any(|layer| layer.material == "air")).expect("a cavity wall").id.clone();
        let a = app.add_element("Wall", None, wall(&app, 0.0, &cavity_wall)).unwrap();
        let cavities = |app: &App| match &app.modeller.model.get(a).unwrap().shape {
            Shape::Planar(p) => p.build_up.as_ref().unwrap().layers.iter().filter(|layer| layer.cavity).count(),
            _ => 0,
        };
        assert_eq!(cavities(&app), 1);
        // the cavity's material drawn as insulation: it is a solid layer of the wall
        let _ = app.update(Message::Material(MaterialMessage::Pick("air".into())));
        let _ = app.update(Message::Material(MaterialMessage::Hatch(HatchKind::Insulation)));
        assert_eq!((cavities(&app), app.type_use(TypeRef::BuildUp(&cavity_wall)).stale), (0, Vec::new()));
        let _ = app.update(Message::Material(MaterialMessage::Hatch(HatchKind::Air)));
        assert_eq!(cavities(&app), 1);
    }

    #[test]
    fn a_wall_of_one_material_is_cut_with_that_materials_own_hatch() {
        let mut app = project();
        let timber = app.library.buildups.iter().find(|b| b.layers.len() == 1 && b.layers[0].material == "timber" && b.role == bim_library::Role::Wall).expect("a timber wall").id.clone();
        let a = app.add_element("Wall", None, wall(&app, 0.0, &timber)).unwrap();
        let pattern = |app: &App| {
            let shown = app.modeller.shown.and_then(|id| app.models.iter().find(|e| e.model.id == id)).expect("the model shows").model.clone();
            let layer = shown.layers.iter().position(|l| l.elements.iter().any(|e| e.0 == a.0)).expect("the wall's layer");
            crate::hatching::pattern_of(&shown, layer, Some(a.0), bim_library::DrawingStandard::Nen47)
        };
        // timber starts with the softwood sign: lines at 45°, 1.5 mm of the tile apart at 0.75
        let softwood = pattern(&app);
        assert_eq!((softwood.grids.len(), softwood.fill), (1, Some([230, 190, 155])));
        assert!((softwood.grids[0].offset - 1.5 * 0.75 * 0.05).abs() < 1e-12);
        // given the hardwood sign it is crossed; without a hatch of its own, its hatch kind
        let _ = app.update(Message::Material(MaterialMessage::Pick("timber".into())));
        let _ = app.update(Message::Material(MaterialMessage::Sign(Some("openaec-13".into()))));
        assert_eq!(pattern(&app).grids.len(), 2);
        let _ = app.update(Message::Material(MaterialMessage::Sign(None)));
        assert_eq!(pattern(&app), bim_library::HatchKind::Timber.pattern(bim_library::DrawingStandard::Nen47).into());
    }

    #[test]
    fn an_element_has_the_nl_sfb_code_of_its_type() {
        let mut app = project();
        let a = app.add_element("Wall", None, wall(&app, 0.0, "wall.cavity-pir-360")).unwrap();
        let b = app.add_element("Wall", None, wall(&app, 3.0, "wall.metal-stud-75")).unwrap();
        let code = |app: &App, id: ElementId| {
            let shown = app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).expect("the model shows").model.clone();
            shown.element_props(id.0).into_iter().find(|(k, _)| k == "NL-SfB").map(|(_, v)| v)
        };
        assert_eq!((code(&app, a).as_deref(), code(&app, b).as_deref()), (Some("21"), Some("21")));
        // the partition's type is given the code of an internal wall: its elements have it
        let _ = app.update(Message::BuildUp(BuildUpMessage::Pick("wall.metal-stud-75".into())));
        let _ = app.update(Message::BuildUp(BuildUpMessage::Coded(Some("22".into()))));
        assert_eq!((code(&app, a).as_deref(), code(&app, b).as_deref()), (Some("21"), Some("22")));
        // and the file has it as IFCX has a classification
        let shown = app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).unwrap().model.clone();
        let mut out = Vec::new();
        crate::export::ifcx::write(&shown, &app.document, "codes.ifcx", &mut out).unwrap();
        let text = serde_json::to_string(&serde_json::from_slice::<serde_json::Value>(&out).unwrap()).unwrap();
        assert!(text.contains(r#""nlsfb::class":{"code":"22","uri":"https://identifier.buildingsmart.org/uri/nlsfb/nlsfb2005/2.2/class/22"}"#), "the partition's node has its code");
        assert!(!text.contains("bsi::ifc::prop::NL-SfB"));
    }

    #[test]
    fn an_element_says_what_its_type_says_for_a_delivery_and_the_file_has_it_in_ifcs_own_sets() {
        let mut app = project();
        let id = "wall.cavity-pir-360";
        let a = app.add_element("Wall", None, wall(&app, 0.0, id)).unwrap();
        let shown = |app: &App| app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).expect("the model shows").model.clone();
        let said = |app: &App, key: &str| shown(app).element_props(a.0).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
        // an external wall by its code; a fire rating nobody filled in is not made up
        assert_eq!((said(&app, "IsExternal").as_deref(), said(&app, "FireRating")), (Some("true"), None));
        let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(id.into())));
        let _ = app.update(Message::BuildUp(BuildUpMessage::FireRating("60".into())));
        assert_eq!(said(&app, "FireRating").as_deref(), Some("60"));
        // the strength classes of its layers, each once
        let layer = app.library.buildup(id).unwrap().layers[0].material.clone();
        app.library.materials.iter_mut().find(|m| m.key == layer).unwrap().grade = Some("C20/25".into());
        app.show_modelled();
        assert_eq!(said(&app, "Grade").map(|g| g.matches("C20/25").count()), Some(1));
        let mut out = Vec::new();
        crate::export::ifc::write(&shown(&app), &app.document, "delivery.ifc", &mut out).unwrap();
        let step = String::from_utf8(out).unwrap();
        for line in ["'IsExternal',$,IFCBOOLEAN(.T.),$", "'FireRating',$,IFCLABEL('60'),$", "'Pset_WallCommon'", "'Pset_MaterialConcrete'"] {
            assert!(step.contains(line), "{line}");
        }
        assert_eq!(step.matches("'IsExternal'").count(), 1, "not twice");
    }

    #[test]
    fn systems_follow_their_type() {
        let mut app = project();
        let line = |y: f64| SystemDef { start: DVec2::new(0.0, y), end: DVec2::new(6.0, y), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let frame = app.add_element("Frame", None, Shape::System(line(0.0).typed_from(&app.library, "system.timber-frame-140").unwrap())).unwrap();
        let masonry = app.add_element("Masonry", None, Shape::System(line(8.0).typed_from(&app.library, "system.masonry-waal-stretcher").unwrap())).unwrap();
        let untyped = app.add_element("Curtain wall", None, Shape::System(line(16.0))).unwrap();
        let system = |app: &App, id: ElementId| match &app.modeller.model.get(id).unwrap().shape {
            Shape::System(s) => s.clone(),
            _ => panic!("no system"),
        };
        assert_eq!(app.type_use(TypeRef::System("system.timber-frame-140")), Use { elements: vec![frame], stale: Vec::new() });
        // studs and insulation of 184: the frame has them, with its layers moved out; the
        // others are as they were
        let (other, plain) = (system(&app, masonry), system(&app, untyped));
        let _ = app.update(Message::SystemType(SystemMessage::Pick("system.timber-frame-140".into())));
        for size in [Size::Depth, Size::Thickness] {
            let _ = app.update(Message::SystemType(SystemMessage::Typed(Part::Face, size, "184".into())));
            let _ = app.update(Message::SystemType(SystemMessage::Done));
        }
        let now = system(&app, frame);
        let t = app.library.system_type("system.timber-frame-140").unwrap();
        assert_eq!((now.member.y, now.panel, &now.system_type.as_ref().unwrap().layers), (0.184, 0.184, &t.layers));
        assert!((t.layers[0].offset - 0.09225).abs() < 1e-12, "the membrane lies against the deeper frame");
        assert_eq!((system(&app, masonry), system(&app, untyped)), (other, plain));
        assert!(app.type_use(TypeRef::System("system.timber-frame-140")).stale.is_empty() && app.follow_refused.is_empty());
        // a layer away: the frame loses it; taken back, the type and the frame have it again
        let _ = app.update(Message::SystemType(SystemMessage::RemoveLayer(0)));
        assert_eq!(system(&app, frame).system_type.unwrap().layers.len(), 4);
        let _ = app.update(Message::Undo);
        assert_eq!((system(&app, frame).system_type.unwrap().layers.len(), app.library.system_type("system.timber-frame-140").unwrap().layers.len()), (5, 5));
        assert!(app.type_use(TypeRef::System("system.timber-frame-140")).stale.is_empty());
        // a type changed without its elements: the frame is behind it until asked
        crate::app::systems::change(&mut app.library, "system.timber-frame-140", |t| {
            t.layers.remove(0);
        })
        .unwrap();
        assert_eq!(app.type_use(TypeRef::System("system.timber-frame-140")).stale, vec![frame]);
        let _ = app.update(Message::SystemType(SystemMessage::Follow));
        assert_eq!(system(&app, frame).system_type.unwrap().layers.len(), 4);
    }

    #[test]
    fn columns_and_beams_follow_their_linear_type_by_its_name() {
        let mut app = project();
        let types: Vec<String> = app.library.linear_types_of(LinearRole::Column).map(|t| t.id.clone()).collect();
        let (first, second) = (types[0].clone(), types[1].clone());
        let a = app.add_element("Column", None, column(&app, 0.0, &first)).unwrap();
        let b = app.add_element("Column", None, column(&app, 2.0, &second)).unwrap();
        // a beam named as the column type is no column of it
        let lying = match column(&app, 0.0, &first) {
            Shape::Linear(l) => Shape::Linear(LinearDef { start: DVec3::new(0.0, 20.0, 3.0), end: DVec3::new(4.0, 20.0, 3.0), ..l }),
            shape => shape,
        };
        let beam = app.add_element("Beam", None, lying).unwrap();
        assert_eq!(app.type_use(TypeRef::Linear(&first)), Use { elements: vec![a], stale: Vec::new() });
        let (other, beam_before) = (profile(&app, b), profile(&app, beam));
        // its profile changes: its name does, and the column takes both
        let _ = app.update(Message::Profile(ProfileMessage::Pick(first.clone())));
        let _ = app.update(Message::Profile(ProfileMessage::Typed(0, "450".into())));
        let _ = app.update(Message::Profile(ProfileMessage::Done));
        let name = app.library.linear_name(&first, Lang::En).unwrap();
        let t = app.library.linear_type(&first).unwrap().clone();
        assert_eq!(profile(&app, a), ProfileDef::Catalogue { designation: name.clone(), shape: t.profile.clone() });
        assert_ne!(Some(&name), linear_links(&Library::starter()).iter().find(|link| link.id == first).map(|link| &link.name), "the name follows the profile");
        assert_eq!((profile(&app, b), profile(&app, beam)), (other, beam_before));
        assert_eq!(app.type_use(TypeRef::Linear(&first)), Use { elements: vec![a], stale: Vec::new() });
        // a name typed for it: the column is named so too, and stays of its type
        let _ = app.update(Message::Profile(ProfileMessage::Named("K1".into())));
        assert_eq!(profile(&app, a), ProfileDef::Catalogue { designation: "K1".into(), shape: t.profile.clone() });
        assert_eq!(app.type_use(TypeRef::Linear(&first)).elements, vec![a]);
        // a profile of the steel table: the column is of steel's HEB 300
        let _ = app.update(Message::Profile(ProfileMessage::Named(String::new())));
        let _ = app.update(Message::Profile(ProfileMessage::Steel("HEB 300".into())));
        assert_eq!(Some(profile(&app, a)), ProfileDef::steel("HEB 300"));
        // taken back, the type is of concrete again and so is its column
        let _ = app.update(Message::Undo);
        assert_eq!(profile(&app, a), ProfileDef::Catalogue { designation: name.clone(), shape: t.profile.clone() });
        assert_eq!(app.type_use(TypeRef::Linear(&first)), Use { elements: vec![a], stale: Vec::new() });
    }

    #[test]
    fn a_column_of_a_concrete_type_is_of_concrete_and_looks_so() {
        let mut app = project();
        let concrete = app.library.linear_types_of(LinearRole::Column).find(|t| t.material == "concrete").unwrap().id.clone();
        let id = app.add_element("Column", None, column(&app, 0.0, &concrete)).unwrap();
        let shown = app.modeller.kept.shown[&id].clone().expect("a column shows");
        let grey = app.library.material("concrete").unwrap().colour;
        assert_eq!(shown[0].colours[0][..3], grey[..3]);
        assert!(shown[0].props.contains("\"Material\":\"concrete\""), "{}", shown[0].props);
        // one of no type looks so once there are bars in it
        let shape = |x: f64| Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(x, 5.0, 0.0), end: DVec3::new(x, 5.0, 3.0), profile: ProfileDef::Rectangle { width: 0.31, height: 0.31 }, roll: 0.0 });
        let id = app.add_element("Column", None, shape(4.0)).unwrap();
        let colour = |app: &App| app.modeller.kept.shown[&id].as_ref().unwrap()[0].colours[0];
        assert_ne!(colour(&app)[..3], grey[..3]);
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        assert!(app.modeller.model.get(id).unwrap().reinforcement.is_some());
        assert_eq!(colour(&app)[..3], grey[..3]);
    }

    #[test]
    fn typing_at_a_linear_type_makes_only_its_own_members_again() {
        let mut app = project();
        let types: Vec<String> = app.library.linear_types_of(LinearRole::Column).map(|t| t.id.clone()).collect();
        let a = app.add_element("Column", None, column(&app, 0.0, &types[0])).unwrap();
        let b = app.add_element("Column", None, column(&app, 20.0, &types[1])).unwrap();
        let shown = |app: &App, id: ElementId| app.modeller.kept.shown[&id].clone().expect("a column shows");
        let _ = app.update(Message::Profile(ProfileMessage::Pick(types[0].clone())));
        // a name, a profile and a code: the column of the type each time, the other never
        for message in [ProfileMessage::Named("K1".into()), ProfileMessage::Coded(Some("28.99".into()))] {
            let (own, other) = (shown(&app, a), shown(&app, b));
            let _ = app.update(Message::Profile(message));
            assert!(!std::sync::Arc::ptr_eq(&own, &shown(&app, a)));
            assert!(std::sync::Arc::ptr_eq(&other, &shown(&app, b)), "a column of another type is kept");
        }
        // (and all of it is as when it is all made again: `show_modelled` compares that in a test)
        assert!(shown(&app, a)[0].props.contains("28.99"), "{}", shown(&app, a)[0].props);
    }

    #[test]
    fn an_element_the_kernel_refuses_stays_as_it_was_and_is_told_of() {
        let mut app = project();
        let cavity_wall = app.library.buildups.iter().find(|b| b.layers.iter().any(|layer| layer.material == "air")).expect("a cavity wall").id.clone();
        let a = app.add_element("Wall", None, wall(&app, 0.0, &cavity_wall)).unwrap();
        let solid = |app: &App| match &app.modeller.model.get(a).unwrap().shape {
            Shape::Planar(p) => p.build_up.as_ref().unwrap().layers.iter().filter(|layer| !layer.cavity).count(),
            _ => 0,
        };
        // every layer a cavity: a type the library holds, and no wall the kernel makes; the
        // wall follows until its last solid layer would go, and keeps that one
        let layers = app.library.buildup(&cavity_wall).unwrap().layers.len();
        let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(cavity_wall.clone())));
        for layer in 0..layers {
            let _ = app.update(Message::BuildUp(BuildUpMessage::Material(layer, "air".into())));
        }
        assert!(app.library.buildup(&cavity_wall).unwrap().layers.iter().all(|layer| layer.material == "air"));
        assert_eq!(solid(&app), 1);
        assert_eq!(app.follow_refused, vec![(a, Refusal::NoLayers)]);
        assert_eq!(app.type_use(TypeRef::BuildUp(&cavity_wall)), Use { elements: vec![a], stale: vec![a] });
        // the pane says so, with the way to try again
        let l = Language::English;
        let used = app.type_use(TypeRef::BuildUp(&cavity_wall));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 200.0), use_note(app.theme.palette(), l, &used, &app.follow_refused, Message::BuildUp(BuildUpMessage::Follow)));
        assert!(pane.find("Elements of this type in the model: 1. They follow a change of the type.").is_ok());
        assert!(pane.find("Not as the type is now: 1").is_ok() && pane.find("Update").is_ok());
        assert!(pane.find(format!("Not updated: 1 ({})", Refusal::NoLayers.reason()).as_str()).is_ok());
    }
}

pub mod typed_length {
    #![allow(dead_code)]
    use suite_modeller::*;
    use glam::DVec3;


    use super::modeller_lib::{click, modelling};

    use suite_modeller::ModelTool;

    use crate::app::Message;

    use bim_core::element::PlanarForm;

    use bim_core::{PlanarDef, Shape};

    use glam::DVec2;

    #[test]
    fn a_length_typed_after_the_first_click_places_the_wall_that_long_the_way_the_cursor_points() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        assert!(!app.tool_digit('3'), "nothing to type a length for before the first click");
        click(&mut app, 1.0, 1.0);
        // the cursor points north; 3600 typed, a digit taken back and typed again
        app.modeller.cursor = Some(DVec3::new(1.0, 2.5, 0.0));
        assert_eq!(app.tool_readout().as_deref(), Some("1500 mm  90.0°"));
        for c in "3609".chars() {
            assert!(app.tool_digit(c));
        }
        let _ = app.update(Message::DeletePicked);
        assert!(app.tool_digit('0'));
        assert_eq!(app.tool_readout().as_deref(), Some("3600 mm"));
        let _ = app.update(Message::MeasureFinish);
        let ends = |app: &crate::app::App, k: usize| match app.modeller.model.iter().nth(k).map(|e| e.shape_in_project(&app.modeller.model.grid)) {
            Some(Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. })) => (start, end),
            other => panic!("{other:?}"),
        };
        let (a, b) = ends(&app, 0);
        assert!((a - DVec2::new(1.0, 1.0)).length() < 1e-9 && (b - DVec2::new(1.0, 4.6)).length() < 1e-9, "{a} {b}");
        // the chain goes on from its end: east, 2 m
        app.modeller.cursor = Some(DVec3::new(3.0, 4.6, 0.0));
        for c in "2000".chars() {
            assert!(app.tool_digit(c));
        }
        let _ = app.update(Message::MeasureFinish);
        let (a, b) = ends(&app, 1);
        assert!((a - DVec2::new(1.0, 4.6)).length() < 1e-9 && (b - DVec2::new(3.0, 4.6)).length() < 1e-9, "{a} {b}");
        // Esc drops what is typed and keeps the tool drawing
        assert!(app.tool_digit('5'));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.length_typed.is_empty() && app.tool_drawing());
        // a grid line takes a typed length too, and its tool stays on as after a click
        let _ = app.update(Message::Escape);
        let _ = app.update(Message::Escape);
        app.toggle_grid_tool();
        app.modeller.points.push(DVec3::new(0.0, -2.0, 0.0));
        app.modeller.cursor = Some(DVec3::new(0.0, 5.0, 0.0));
        for c in "9000".chars() {
            assert!(app.tool_digit(c));
        }
        let _ = app.update(Message::MeasureFinish);
        let line = app.modeller.model.grids()[0].clone();
        assert!((line.end - DVec2::new(0.0, 7.0)).length() < 1e-9 && app.modeller.grid_tool, "{line:?}");
    }

    #[test]
    fn the_points_of_a_grid_line_are_placed_in_metres_as_the_remote_does() {
        let mut app = modelling();
        app.annotates = true;
        app.modeller.in_modeller = true;
        app.toggle_grid_tool();
        // the first point starts the line, the second ends it; the tool waits for the next
        let first = app.place_model_point(-5.0, -3.0, None, None).expect("the grid tool takes a point");
        assert_eq!(first["started"], true, "{first}");
        assert!(app.modeller.model.grids().is_empty());
        let second = app.place_model_point(8.0, -3.0, None, None).expect("and the end");
        assert_eq!(second["grid_line"], 0, "{second}");
        let line = app.modeller.model.grids()[0].clone();
        assert!((line.start - DVec2::new(-5.0, -3.0)).length() < 1e-9 && (line.end - DVec2::new(8.0, -3.0)).length() < 1e-9, "{line:?}");
        assert!(app.modeller.grid_tool);
    }

    #[test]
    fn the_preview_of_a_grid_line_and_a_wall_ends_at_the_length_typed() {
        let mut app = modelling();
        // a grid line from (0, -2): the cursor lies far north, 9000 typed, the preview ends there
        app.toggle_grid_tool();
        app.modeller.points.push(DVec3::new(0.0, -2.0, 0.0));
        app.modeller.cursor = Some(DVec3::new(0.0, 5.0, 0.0));
        let end = |app: &crate::app::App| app.placing_overlay(iced::Color::BLACK).unwrap().faces[0][0][1];
        assert_eq!(end(&app).y, 5.0, "without a length the line goes to the cursor");
        for c in "9000".chars() {
            assert!(app.tool_digit(c));
        }
        assert!((end(&app) - glam::Vec3::new(0.0, 7.0, 0.0)).length() < 1e-5, "{}", end(&app));
        // an angle typed turns it: 3000 at 90 degrees from the point
        app.modeller.length_typed = "3000<0".into();
        let turned = end(&app);
        assert!((turned - glam::Vec3::new(3.0, -2.0, 0.0)).length() < 1e-4, "{turned}");
        // what Enter places is what was shown
        app.modeller.length_typed = "9000".into();
        let shown = end(&app);
        let _ = app.update(Message::MeasureFinish);
        let line = app.modeller.model.grids()[0].clone();
        assert!((line.end.as_vec2() - shown.truncate()).length() < 1e-5, "{line:?} {shown}");
        // a wall's body follows the typed length too
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 1.0, 1.0);
        app.modeller.cursor = Some(DVec3::new(2.0, 1.0, 0.0));
        let width = |app: &crate::app::App| {
            let o = app.placing_overlay(iced::Color::BLACK).unwrap();
            let all: Vec<glam::Vec3> = o.faces.iter().flatten().flatten().copied().collect();
            all.iter().map(|p| p.x).fold(f32::MIN, f32::max) - all.iter().map(|p| p.x).fold(f32::MAX, f32::min)
        };
        assert!((width(&app) - 1.0).abs() < 1e-4);
        for c in "4000".chars() {
            assert!(app.tool_digit(c));
        }
        assert!((width(&app) - 4.0).abs() < 1e-4, "{}", width(&app));
    }
}

pub mod typed_move {
    #![allow(dead_code)]
    use suite_modeller::*;
    use crate::app::App;
    use bim_core::Shape;
    use glam::DVec3;


    use super::modeller_lib::modelling;

    use suite_modeller::edit::{edit_points, EditEvent};

    use crate::app::Message;

    use bim_core::element::PlanarForm;

    use bim_core::{ElementId, LinearDef, PlanarDef, ProfileDef};

    use glam::DVec2;

    pub fn beam(app: &mut App) -> ElementId {
        let shape = Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.8), end: DVec3::new(4.0, 0.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
        let id = app.add_element("Beam", None, shape).unwrap();
        app.keep_model_history();
        id
    }

    pub fn ends(app: &App, id: ElementId) -> (DVec3, DVec3) {
        let (p, _) = edit_points(&app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid));
        (p[0], p[1])
    }

    /// Tab on the element, its point `index` picked and grabbed with G.
    pub fn grab(app: &mut App, id: ElementId, index: usize) {
        // Tab opens edit mode; it stays open after a move is put down
        if app.modeller.edit.is_none() {
            app.select_modelled(id);
            app.open_edit_mode(id);
        }
        let _ = app.update(Message::Edit(EditEvent::Press { index, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let _ = app.update(Message::EditKey('g'));
    }

    pub fn keys(app: &mut App, typed: &str) {
        for c in typed.chars() {
            let _ = app.update(Message::EditKey(c));
        }
    }

    #[test]
    fn a_typed_distance_lifts_a_beams_end_in_one_step() {
        let mut app = modelling();
        let id = beam(&mut app);
        grab(&mut app, id, 1);
        keys(&mut app, "z500");
        assert_eq!(app.typed_distance(), Some("500"));
        let _ = app.update(Message::MeasureFinish);
        assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 3.3)).length() < 1e-9, "{:?}", ends(&app, id));
        assert!(app.modeller.edit.is_some(), "edit mode stays");
        let _ = app.update(Message::Undo);
        assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 2.8)).length() < 1e-9, "one step back");
    }

    #[test]
    fn with_no_axis_a_member_grows_along_itself() {
        let mut app = modelling();
        let id = beam(&mut app);
        grab(&mut app, id, 1);
        keys(&mut app, "1000");
        let _ = app.update(Message::MeasureFinish);
        assert!((ends(&app, id).1 - DVec3::new(5.0, 0.0, 2.8)).length() < 1e-9, "{:?}", ends(&app, id));
        // its start, a minus: 0.5 m shorter from that end
        grab(&mut app, id, 0);
        keys(&mut app, "-500,0");
        let _ = app.update(Message::MeasureFinish);
        assert!((ends(&app, id).0 - DVec3::new(0.5, 0.0, 2.8)).length() < 1e-9, "{:?}", ends(&app, id));
    }

    #[test]
    fn backspace_takes_a_character_back_and_enter_needs_a_number() {
        let mut app = modelling();
        let id = beam(&mut app);
        grab(&mut app, id, 1);
        keys(&mut app, "x12");
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.typed_distance(), Some("1"));
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.typed_distance(), None);
        // a minus alone is no number: Enter puts nothing down
        keys(&mut app, "-");
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_some()), "the grab is still on");
        assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 2.8)).length() < 1e-9);
        // Esc drops the move and what was typed
        let _ = app.update(Message::Escape);
        assert_eq!(app.typed_distance(), None);
        assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 2.8)).length() < 1e-9);
    }

    #[test]
    fn typing_on_a_walls_end_without_an_axis_moves_nothing() {
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        grab(&mut app, id, 1);
        keys(&mut app, "2");
        let _ = app.update(Message::MeasureFinish);
        assert!((ends(&app, id).1 - DVec3::new(4.0, 0.0, 0.0)).length() < 1e-9, "no direction: nothing moves");
        // held to x it does
        keys(&mut app, "x2000");
        let _ = app.update(Message::MeasureFinish);
        assert!((ends(&app, id).1 - DVec3::new(6.0, 0.0, 0.0)).length() < 1e-9, "{:?}", ends(&app, id));
    }

    #[test]
    fn the_top_grip_takes_a_typed_distance() {
        let mut app = modelling();
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        app.select_modelled(id);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        let _ = app.update(Message::Edit(EditEvent::Press { index: suite_modeller::shape_handles::TOP_GRIP, add: false }));
        keys(&mut app, "400");
        let _ = app.update(Message::MeasureFinish);
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((height - 3.4).abs() < 1e-9, "{height}");
    }
}

pub mod modeller_lib {
    #![allow(dead_code)]
    use suite_modeller::*;
    use crate::app::{App};
    use crate::selection::Pickable;
    use bim_core::element::PlanarForm;
    use bim_core::{ConnectionKind, Element, ElementId, LinearDef, PlanarDef, Refusal, Shape, SystemDef};
    use glam::{DVec2, DVec3, Vec3};
    use openaec_ui::Language;
    use std::sync::Arc;


    use crate::viewport::Navigate;

    use crate::app::Message;

    /// An app with a new model, seen from the top, the viewport 1000 × 800 with the origin in
    /// its middle and 10 px per metre.
    pub fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        // ortho framing: half height = distance · tan(fov / 2) = 40 m for 400 px
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app
    }

    /// Clicks at scene point (x, y) on the work plane.
    pub fn click(app: &mut App, x: f64, y: f64) {
        let (sx, sy) = app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
    }

    #[test]
    fn a_change_makes_only_what_it_touches_again() {
        let mut app = modelling();
        let wall = |a: (f64, f64), b: (f64, f64)| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let near = app.add_element("Wall", None, wall((0.0, 0.0), (5.0, 0.0))).unwrap();
        let far = app.add_element("Wall", None, wall((20.0, 0.0), (25.0, 0.0))).unwrap();
        let shown = |app: &App, id: ElementId| app.modeller.kept.shown[&id].clone().expect("a wall shows");
        let (near_before, far_before) = (shown(&app, near), shown(&app, far));
        // a wall at the corner of the first: that one is cut to the corner, the far one is kept
        // as it was made (every change is checked against the model made anew, see `show_modelled`)
        app.add_element("Wall", None, wall((5.0, 0.0), (5.0, 4.0))).unwrap();
        assert!(!Arc::ptr_eq(&near_before, &shown(&app, near)), "the wall at the corner is made again");
        assert!(Arc::ptr_eq(&far_before, &shown(&app, far)), "the wall away from it is kept");
        // a material's colour changed: everything is made again
        app.library.materials[0].colour = [1, 2, 3];
        app.show_modelled();
        assert!(!Arc::ptr_eq(&far_before, &shown(&app, far)));
        // and a wall removed is no longer kept
        app.select_modelled(far);
        let _ = app.update(Message::DeletePicked);
        assert!(!app.modeller.kept.shown.contains_key(&far));
    }

    #[test]
    fn service_entry_is_atomic_and_uses_the_same_joins_as_the_ribbon() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
        let mut data = serde_json::json!({"runs":[
            {"start":[0,0,2.7],"end":[5,0,2.7],"width":0.3},
            {"start":[5,0,2.7],"end":[5,0,2.7],"width":0.3}
        ]});
        assert!(app.place_service_runs(&data).is_err());
        assert_eq!(app.modeller.model.iter().count(), 0);
        data["runs"][1]["end"] = serde_json::json!([5,0,6.1]);
        app.annotates = false;
        assert!(app.place_service_runs(&data).is_err());
        app.annotates = true;
        let result = app.place_service_runs(&data).unwrap();
        assert_eq!(result["connections"].as_array().unwrap().len(), 1);
        assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcDuctSegment").count(), 2);
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        app.place_service_points(&serde_json::json!({
            "class":"IfcLightFixture","size":[0.6,0.6,0.015],"points":[{"at":[1,1,2.635]}]
        })).unwrap();
        assert!(app.modeller.model.iter().any(|e| e.class() == "IfcLightFixture"));
    }

    #[test]
    fn a_flat_oval_duct_is_drawn_and_a_rectangular_one_becomes_oval_by_its_type() {
        use suite_modeller::placement::PlaceMessage;
        let mut app = modelling();
        let oval = |app: &App| -> Vec<(bool, Option<String>)> {
            app.modeller.model.iter().filter_map(|e| match &e.shape {
                Shape::Linear(l) => Some((matches!(&l.profile, bim_core::ProfileDef::Catalogue { shape, .. } if shape.is_flat_oval()), e.service_type.clone())),
                _ => None,
            }).collect()
        };
        let ty = "duct.oval-galvanised";
        // offered with the ducts that have a width and a height, and drawn with its round ends
        let _ = app.update(Message::LinearTool(bim_core::LinearKind::Duct, false));
        assert!(app.type_choices(openaec_ui::Language::Dutch).is_some_and(|c| c.options.iter().any(|c| c.id.as_deref() == Some(ty))));
        app.place_message(PlaceMessage::Kind(Some(ty.into())));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        app.set_model_tool(None);
        assert_eq!(oval(&app), [(true, Some(ty.to_string()))]);
        // a rectangular one takes the type from the list, in one step
        let _ = app.update(Message::LinearTool(bim_core::LinearKind::Duct, false));
        app.place_message(PlaceMessage::Kind(Some("duct.rectangular-galvanised".into())));
        click(&mut app, 0.0, 5.0);
        click(&mut app, 4.0, 5.0);
        app.set_model_tool(None);
        assert!(!oval(&app)[1].0);
        let id = app.modeller.model.iter().last().unwrap().id;
        app.select_modelled(id);
        let _ = app.update(Message::TypeSelect(suite_modeller::type_select::TypeSelectMessage::Pick(Some(ty.into()))));
        assert_eq!(oval(&app)[1], (true, Some(ty.to_string())));
        let _ = app.update(Message::Undo);
        assert!(!oval(&app)[1].0);
    }

    #[test]
    fn ducts_drawn_one_after_another_get_a_bend_where_they_turn_and_a_branch_gets_a_tee() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 10.0, 0.0);
        // the chain goes on from the end of the first
        click(&mut app, 10.0, 8.0);
        let _ = app.update(Message::LinearTool(bim_core::LinearKind::Duct, true));
        click(&mut app, 5.0, 0.0);
        click(&mut app, 5.0, -6.0);
        app.set_model_tool(None);
        let classes = |app: &App| {
            let mut c: Vec<&'static str> = app.modeller.model.iter().map(|e| e.class()).collect();
            c.sort();
            c
        };
        // two ducts and their bend; the round branch is a duct too, and ends on the first in a tee
        assert_eq!(classes(&app), ["IfcDuctFitting", "IfcDuctFitting", "IfcDuctSegment", "IfcDuctSegment", "IfcDuctSegment"]);
        let grid = app.modeller.model.grid;
        let duct = app.modeller.model.iter().find(|e| e.class() == "IfcDuctSegment").unwrap();
        let Shape::Linear(l) = duct.shape_in_project(&grid) else { panic!() };
        assert_eq!((l.start.z, l.role, l.profile.name().as_str()), (SERVICE_HEIGHT, bim_core::LinearRole::Duct, "400×200"));
        // every fitting has a body
        for e in app.modeller.model.iter().filter(|e| e.class() == "IfcDuctFitting") {
            assert!(!app.modeller.model.evaluate(e.id).unwrap().is_empty(), "{}", e.name);
        }
        // a pipe and a cable tray are runs of their own kind, and get no fitting to a duct
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        click(&mut app, -20.0, 5.0);
        click(&mut app, -10.0, 5.0);
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::CableTray), "Cable tray")));
        click(&mut app, -20.0, 9.0);
        click(&mut app, -10.0, 9.0);
        app.set_model_tool(None);
        let all = classes(&app);
        assert!(all.contains(&"IfcPipeSegment") && all.contains(&"IfcCableCarrierSegment"), "{all:?}");
    }

    #[test]
    fn the_linear_tool_places_the_kind_the_pane_switched_it_to() {
        use bim_core::LinearKind as K;
        use suite_modeller::placement::PlaceMessage;
        let mut app = modelling();
        let last = |app: &App| {
            let e = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Linear).last().unwrap().clone();
            (e.linear_kind(), e.shape_in_project(&app.modeller.model.grid))
        };
        // two clicks as a beam make a beam
        app.set_model_tool(Some((ModelTool::Linear(K::Beam), "Beam")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        assert_eq!(last(&app).0, Some(K::Beam));
        // the pane switches the kind: the tool stays on, and the same clicks make a duct
        app.place_message(PlaceMessage::Linear(K::Duct, false));
        assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Linear(K::Duct)));
        click(&mut app, 0.0, 10.0);
        click(&mut app, 4.0, 10.0);
        let (kind, shape) = last(&app);
        let Shape::Linear(duct) = shape else { panic!() };
        assert_eq!((kind, duct.role, duct.start.z), (Some(K::Duct), bim_core::LinearRole::Duct, SERVICE_HEIGHT));
        // a round section is a parameter of the same tool
        app.place_message(PlaceMessage::Linear(K::Duct, true));
        assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Linear(K::Duct)));
        click(&mut app, 0.0, 20.0);
        click(&mut app, 4.0, 20.0);
        let Shape::Linear(round) = last(&app).1 else { panic!() };
        assert!(matches!(round.profile, bim_core::ProfileDef::Catalogue { shape: bim_library::ProfileShape::Chs { .. }, .. }), "{:?}", round.profile);
        // and back to a beam: the beam's own settings are there again
        app.place_message(PlaceMessage::Linear(K::Beam, false));
        click(&mut app, 0.0, 30.0);
        click(&mut app, 4.0, 30.0);
        let (kind, shape) = last(&app);
        let Shape::Linear(beam) = shape else { panic!() };
        assert_eq!((kind, beam.role), (Some(K::Beam), bim_core::LinearRole::Member));
        // the ribbon commands keep their ids and start the tool as their kind
        let _ = app.update(Message::LinearTool(K::Pipe, false));
        assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Linear(K::Pipe)));
        let _ = app.update(Message::LinearTool(K::Pipe, false));
        assert!(app.modeller.tool.is_none(), "pressed again, it stops");
        assert_eq!(ModelTool::LINEAR.map(|p| p.id), ["model.column", "model.beam", "mep.duct", "mep.round-duct", "mep.pipe", "mep.cable-tray", "model.pile"]);
        // a pile is the same element, its head at the level clicked on
        let _ = app.update(Message::LinearTool(K::Pile, false));
        click(&mut app, 20.0, 0.0);
        let (kind, shape) = last(&app);
        let Shape::Linear(pile) = shape else { panic!() };
        assert_eq!(kind, Some(K::Pile));
        assert!(pile.end.z.abs() < 1e-9 && (pile.start.z + 10.0).abs() < 1e-9, "{pile:?}");
    }

    #[test]
    fn an_upright_duct_drawn_on_the_end_of_a_level_one_lies_as_that_one_does() {
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 0.0, 8.0);
        // both clicks on its end, with a rise: a riser, its width across the run it stands on
        app.place_message(PlaceMessage::Field(PlaceField::Offset, "1.5".into()));
        click(&mut app, 0.0, 8.0);
        let grid = app.modeller.model.grid;
        let runs: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
        assert_eq!(runs.len(), 2, "{runs:?}");
        let (level, riser) = (&runs[0], &runs[1]);
        assert!((riser.end - riser.start).truncate().length() < 1e-9 && (riser.end.z - riser.start.z - 1.5).abs() < 1e-9, "{riser:?}");
        let (across, _) = bim_core::element::linear_axes(riser).unwrap();
        let (lying, _) = bim_core::element::linear_axes(level).unwrap();
        assert!(across.x.cross(lying.x).length() < 1e-9, "the widths lie the same way: {:?} {:?}", across.x, lying.x);
        // so the bend between them is one body that does not twist
        let bends: Vec<_> = app.modeller.model.iter().filter(|e| e.class() == "IfcDuctFitting").map(|e| e.id).collect();
        assert_eq!(bends.len(), 1);
        assert_eq!(app.modeller.model.evaluate(bends[0]).unwrap().len(), 1);
        // one step to take back
        let _ = app.update(Message::Undo);
        assert_eq!(app.modeller.model.iter().filter(|e| e.linear_kind().is_some()).count(), 1);
        // given by their coordinates, the upright one first: the same
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
        let made = app.place_service_runs(&serde_json::json!({ "runs": [{ "start": [0, 8, 2.6], "end": [0, 8, 4.1] }, { "start": [0, 0, 2.6], "end": [0, 8, 2.6] }] })).unwrap();
        assert_eq!(made["created"].as_array().map(Vec::len), Some(2), "{made}");
        let grid = app.modeller.model.grid;
        let runs: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
        let (across, _) = bim_core::element::linear_axes(&runs[0]).unwrap();
        let (lying, _) = bim_core::element::linear_axes(&runs[1]).unwrap();
        assert!(across.x.cross(lying.x).length() < 1e-9, "{:?} {:?}", across.x, lying.x);
    }

    #[test]
    fn a_duct_drawn_on_at_another_height_gets_a_riser_and_at_another_size_a_transition() {
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 10.0, 0.0);
        // the chain goes on 0.9 higher: a riser at the end of the first, a bend at its foot and top
        app.place_message(PlaceMessage::Field(PlaceField::Height, "3.5".into()));
        click(&mut app, 20.0, 0.0);
        let grid = app.modeller.model.grid;
        let runs: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
        assert_eq!(runs.len(), 3);
        let riser = &runs[1];
        assert!((riser.start - DVec3::new(10.0, 0.0, 2.6)).length() < 1e-9 && (riser.end - DVec3::new(10.0, 0.0, 3.5)).length() < 1e-9, "{riser:?}");
        let fittings: Vec<_> = app.modeller.model.iter().filter(|e| e.class() == "IfcDuctFitting").map(|e| e.id).collect();
        assert_eq!(fittings.len(), 2);
        for id in fittings {
            assert_eq!(app.modeller.model.evaluate(id).unwrap().len(), 1, "a bend is one body");
        }
        // and on, at the same height but smaller: a transition
        app.place_message(PlaceMessage::Field(PlaceField::Width, "0.2".into()));
        click(&mut app, 30.0, 0.0);
        let kinds: Vec<_> = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => Some(c.kind), _ => None }).collect();
        assert!(matches!(kinds.last(), Some(bim_core::ConnectionKind::Transition(_))), "{kinds:?}");
        // a pipe with a rise typed and both clicks on one point is a riser; the next starts at its top
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        app.place_message(PlaceMessage::Field(PlaceField::Height, "0.3".into()));
        app.place_message(PlaceMessage::Field(PlaceField::Offset, "2.5".into()));
        click(&mut app, 0.0, 20.0);
        click(&mut app, 0.0, 20.0);
        click(&mut app, 6.0, 20.0);
        let pipes: Vec<LinearDef> = app.modeller.model.iter().filter(|e| e.class() == "IfcPipeSegment").filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
        assert_eq!(pipes.len(), 2);
        assert!((pipes[0].start - DVec3::new(0.0, 20.0, 0.3)).length() < 1e-9 && (pipes[0].end - DVec3::new(0.0, 20.0, 2.8)).length() < 1e-9, "{:?}", pipes[0]);
        assert!((pipes[1].start.z - 2.8).abs() < 1e-9 && (pipes[1].end.z - 2.8).abs() < 1e-9, "{:?}", pipes[1]);
        assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcPipeFitting").count(), 1);
        // a pipe drawn in a service is of it, as is the fitting to the next; one of another service
        // ending at the same point is not joined to them
        use bim_core::Service;
        app.place_message(PlaceMessage::Field(PlaceField::Offset, "0".into()));
        app.modeller.points.clear();
        app.place_message(PlaceMessage::Service(Some(Service::HeatingSupply)));
        click(&mut app, 0.0, 40.0);
        click(&mut app, 6.0, 40.0);
        click(&mut app, 6.0, 46.0);
        app.modeller.points.clear();
        app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
        click(&mut app, 6.0, 46.0);
        click(&mut app, 12.0, 46.0);
        let served: Vec<(&str, Option<Service>)> = app.modeller.model.iter().filter(|e| e.service.is_some()).map(|e| (e.class(), e.service)).collect();
        let (pipe, fitting) = ("IfcPipeSegment", "IfcPipeFitting");
        assert_eq!(served, [(pipe, Some(Service::HeatingSupply)), (pipe, Some(Service::HeatingSupply)), (fitting, Some(Service::HeatingSupply)), (pipe, Some(Service::ColdWater))]);
        let scene = app.model.as_ref().unwrap();
        assert_eq!(scene.elements_with("System type", "HEATING").len(), 3);
        // fittings are named for what they are, and have no mark over them: they are picked by their body
        let names: Vec<&str> = app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Connection(_))).map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Bend 1", "Bend 2", "Transition 1", "Bend 3", "Bend 4"]);
        app.set_model_tool(None);
        assert!(app.join_marks(iced::Color::BLACK, iced::Color::WHITE).is_none());
    }

    #[test]
    fn the_appliance_tool_places_a_radiator_of_its_usual_size_in_a_service() {
        use suite_modeller::placement::PlaceMessage;
        use bim_core::{PointRole, Service};
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        app.place_message(PlaceMessage::Service(Some(Service::HeatingSupply)));
        click(&mut app, 2.0, 3.0);
        // another kind takes its own usual size and class, and keeps the service
        app.place_message(PlaceMessage::Appliance(PointRole::Boiler));
        click(&mut app, 5.0, 3.0);
        let placed: Vec<(&str, &str, Option<Service>, DVec3, f64)> = app
            .modeller
            .model
            .iter()
            .filter_map(|e| match &e.shape {
                Shape::Point(p) => Some((e.name.as_str(), e.class(), e.service, p.size, p.at.z)),
                _ => None,
            })
            .collect();
        assert_eq!(
            placed,
            [
                ("Radiator 1", "IfcSpaceHeater", Some(Service::HeatingSupply), DVec3::new(1.0, 0.1, 0.6), 0.15),
                ("Boiler 1", "IfcBoiler", Some(Service::HeatingSupply), DVec3::new(0.45, 0.35, 0.7), 1.2),
            ]
        );
        // the remote control picks in the strip's lists by name, in English or as shown
        assert!(app.pick_tool_option("kind", "pomp", Language::Dutch) && app.pick_tool_option("service", "Cold water", Language::Dutch));
        assert_eq!(app.tool_settings().map(|(_, s)| (s.appliance, s.service, s.width)), Some((PointRole::Pump, Some(Service::ColdWater), 0.18)));
        assert!(!app.pick_tool_option("kind", "sofa", Language::Dutch));
        assert!(app.pick_tool_option("service", "verwarming aanvoer", Language::Dutch));
        // picked up again, the tool takes its kind, size and service
        let boiler = app.modeller.model.iter().last().unwrap().id;
        app.place_message(PlaceMessage::Appliance(PointRole::Pump));
        app.set_model_tool(None);
        app.select_modelled(boiler);
        app.create_similar(Language::English);
        assert_eq!(app.tool_settings().map(|(tool, s)| (tool, s.appliance, s.service, s.width)), Some((ModelTool::Appliance, PointRole::Boiler, Some(Service::HeatingSupply), 0.45)));
    }

    #[test]
    fn a_run_takes_a_size_of_its_type_from_the_list_of_the_strip() {
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        let sizes = |app: &App| app.tool_options(Language::Dutch).into_iter().find(|(name, ..)| *name == "size").map(|(_, sizes, picked)| (sizes.len(), picked));
        assert_eq!(sizes(&app), None, "a pipe of no type is typed");
        let series = app.library.service_types_of(bim_library::service::Carrier::Pipe).find(|t| t.sizes.len() > 2).unwrap().clone();
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some(series.id.clone()))));
        let last = series.sizes.last().unwrap();
        let _ = app.update(Message::Place(PlaceMessage::Size(last.nominal.clone())));
        assert_eq!(sizes(&app), Some((series.sizes.len(), last.nominal.clone())));
        assert_eq!(app.tool_settings().unwrap().1.width, last.width);
        // the remote control picks in the list too; what the type is not made in is not there
        let first = &series.sizes[0];
        assert!(app.pick_tool_option("size", &first.nominal, Language::Dutch) && !app.pick_tool_option("size", "9999", Language::Dutch));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 3.0, 0.0);
        let run = app.modeller.model.iter().last().unwrap();
        assert_eq!(run.service_type.as_deref(), Some(series.id.as_str()));
        let Shape::Linear(l) = &run.shape else { panic!("a run") };
        assert!((l.profile.profile().unwrap().outer().iter().map(|p| p.x).fold(f64::MIN, f64::max) * 2.0 - first.width).abs() < 1e-3);
        // the list is in the pane while the type is, and goes with it
        let shows = |app: &App| iced_test::simulator(app.placement_bar(crate::theme::ThemeKind::Light.palette(), Language::Dutch).unwrap()).find("Maat").is_ok();
        assert!(shows(&app));
        app.place_message(PlaceMessage::Field(PlaceField::Width, "0.0333".into()));
        assert!(!shows(&app));
    }

    #[test]
    fn a_pile_is_placed_of_a_type_of_the_library_and_changed_to_another() {
        use suite_modeller::placement::PlaceMessage;
        use suite_modeller::type_select::{Current, TypeSelectMessage};
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pile), "Pile")));
        let offered = app.tool_types(Language::English).unwrap().0;
        for wanted in ["pile.precast-320x320", "pile.in-situ-round-500", "pile.steel-tube-273x10", "pile.screw-410"] {
            assert!(offered.iter().any(|(id, _)| id.as_deref() == Some(wanted)), "{wanted} in {offered:?}");
        }
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some("pile.precast-320x320".into()))));
        click(&mut app, 2.0, 3.0);
        app.set_model_tool(None);
        let id = app.modeller.model.iter().last().unwrap().id;
        assert!(app.modeller.model.get(id).unwrap().is_pile());
        let name = |app: &App| {
            let Shape::Linear(l) = &app.modeller.model.get(id).unwrap().shape else { panic!("a pile is linear") };
            l.profile.name()
        };
        assert_eq!(name(&app), "Precast concrete 320x320");
        app.select_modelled(id);
        assert!(matches!(app.type_choices(Language::English).unwrap().current, Current::Type(t) if t.id.as_deref() == Some("pile.precast-320x320")));
        let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some("pile.in-situ-round-500".into()))));
        assert_eq!(name(&app), "Concrete, cast in situ round 500");
        let _ = app.update(Message::Undo);
        assert_eq!(name(&app), "Precast concrete 320x320", "one step");
    }

    #[test]
    fn a_pile_plan_and_its_legend_show_the_symbol_of_the_pile_type() {
        use crate::app::profiles::ProfileMessage;
        use bim_library::PileSymbol;
        use suite_modeller::placement::PlaceMessage;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pile), "Pile")));
        for (id, x) in [("pile.precast-320x320", 0.0), ("pile.in-situ-round-500", 3.0)] {
            let _ = app.update(Message::Place(PlaceMessage::Kind(Some(id.into()))));
            click(&mut app, x, 0.0);
        }
        app.set_model_tool(None);
        let level = app.document.levels()[0].path.clone();
        let legend = app.add_pile_legend(&level, "Legend").unwrap();
        let fills = |app: &App| app.document.plan(&legend).unwrap().symbol_fills.len();
        assert_eq!(fills(&app), 1, "a cross by its size, and the quarter of a cast pile");
        for (id, symbol) in [("pile.precast-320x320", PileSymbol::Solid), ("pile.in-situ-round-500", PileSymbol::Hourglass)] {
            let _ = app.update(Message::Profile(ProfileMessage::Pick(id.into())));
            let _ = app.update(Message::Profile(ProfileMessage::Symbol(Some(symbol))));
        }
        assert_eq!(fills(&app), 3, "one filled shaft and two quarters");
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), suite_library::profiles::ProfilesExt::profile_pane(&app, app.theme.palette(), Language::English));
            assert!(pane.find("Symbol on a pile plan").is_ok());
        }
        // the legend names both types
        let text: String = app.document.plan(&legend).unwrap().tags.iter().map(|n| n.text.clone() + "\n").collect();
        assert!(text.contains("Precast concrete 320x320") && text.contains("Concrete, cast in situ round 500"), "{text}");
        // kept with the type in the library's file
        let file = bim_library::ifcx::file(&app.library, "a", "b", "2026-01-01T00:00:00Z");
        assert_eq!(bim_library::ifcx::read(&file).unwrap().linear_type("pile.in-situ-round-500").unwrap().symbol, Some(PileSymbol::Hourglass));
        let _ = app.update(Message::Undo);
        assert_eq!((app.library.linear_type("pile.in-situ-round-500").unwrap().symbol, fills(&app)), (Some(PileSymbol::Quarter), 2), "one step");
        // how it is made names it, here and on the legend
        let _ = app.update(Message::Profile(ProfileMessage::PileKind(Some(bim_library::PileKind::Bored))));
        let text: String = app.document.plan(&legend).unwrap().tags.iter().map(|n| n.text.clone() + "\n").collect();
        assert!(text.contains("Bored pile 500"), "{text}");
    }

    #[test]
    fn a_pile_plan_without_grids_gives_the_places_of_its_piles_and_the_whole() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pile), "Pile")));
        for (x, y) in [(0.0, 0.0), (2.0, 0.0), (5.0, 0.0), (0.0, 3.0), (5.0, 3.0)] {
            click(&mut app, x, y);
        }
        app.set_model_tool(None);
        app.show_modelled();
        let level = app.document.levels()[0].path.clone();
        app.new_plan_of(&level, crate::document::PlanKind::StructuralUp, "Pile plan");
        let plan: Arc<str> = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::StructuralUp).map(|p| Arc::from(p.path.as_str())).unwrap();
        let _ = app.update(Message::StandardDimensions(plan.clone()));
        let mut lengths: Vec<i64> = app.document.plan(&plan).unwrap().dimensions.iter().flat_map(|d| d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round() as i64).collect::<Vec<_>>()).collect();
        lengths.sort();
        assert_eq!(lengths, [2000, 3000, 3000, 5000], "between the piles, the depth and the whole width");
    }

    #[test]
    fn a_pile_plan_goes_on_a_sheet_with_its_grids_symbols_numbers_and_dimensions() {
        use suite_modeller::placement::PlaceMessage;
        let mut app = modelling();
        for (name, start, end) in [("1", [0.0, -2.0], [0.0, 8.0]), ("2", [5.4, -2.0], [5.4, 8.0]), ("A", [-2.0, 0.0], [8.0, 0.0]), ("B", [-2.0, 6.0], [8.0, 6.0])] {
            app.modeller.model.insert_grid(bim_core::GridDef { name: name.into(), start: start.into(), end: end.into(), z_offsets: [0.0; 2], locked: false, rise: 0.0, bare: [false; 2] }).unwrap();
        }
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pile), "Pile")));
        for (id, x) in [("pile.steel-tube-273x10", 0.0), ("pile.screw-410", 5.4)] {
            let _ = app.update(Message::Place(PlaceMessage::Kind(Some(id.into()))));
            for y in [0.0, 6.0] {
                click(&mut app, x, y);
            }
        }
        app.set_model_tool(None);
        app.show_modelled();
        let level = app.document.levels()[0].path.clone();
        app.new_plan_of(&level, crate::document::PlanKind::StructuralUp, "Pile plan");
        let plan: Arc<str> = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::StructuralUp).map(|p| Arc::from(p.path.as_str())).expect("the pile plan");
        let _ = app.update(Message::StandardDimensions(plan.clone()));
        app.new_sheet("Piles");
        let sheet: Arc<str> = Arc::from(app.document.sheets()[0].path.as_str());
        let _ = app.update(Message::PlaceOnSheet(sheet.clone(), plan.clone()));
        let drawn = app.sheet_drawing(&crate::app::drawings::sheet_export::SheetRef::Doc(sheet.to_string())).expect("the sheet as it is exported");
        let texts: Vec<&str> = drawn.texts.iter().map(|t| t.text.as_str()).collect();
        for grid in ["1", "2", "A", "B"] {
            assert!(texts.contains(&grid), "grid {grid}: {texts:?}");
        }
        for number in ["01", "02", "03", "04"] {
            assert!(texts.iter().any(|t| t.lines().any(|l| l.trim() == number)), "pile {number}: {texts:?}");
        }
        // the distances between the piles, and the marks of the two types: half a shaft filled for
        // each of the two screwed piles
        let lengths: Vec<i64> = app.document.plan(&plan).unwrap().dimensions.iter().flat_map(|d| d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round() as i64).collect::<Vec<_>>()).collect();
        assert!(lengths.contains(&5400) && lengths.contains(&6000), "{lengths:?}");
        assert!(!drawn.dimensions.is_empty() || drawn.texts.iter().any(|t| t.text.contains("5400")), "the dimensions go along");
        assert!(drawn.polygons.len() >= 2, "{} filled marks", drawn.polygons.len());
    }

    #[test]
    fn an_object_type_has_connectors_of_its_own_and_its_elements_follow_them() {
        use crate::app::kinds::library::objects::{Field, ObjectMessage};
        use bim_core::{PointRole, Service};
        use bim_library::object::Side;
        use suite_modeller::placement::PlaceMessage;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        app.place_message(PlaceMessage::Appliance(PointRole::Light));
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.luminaire".into()))));
        click(&mut app, 2.0, 3.0);
        let first = app.modeller.model.iter().last().unwrap().id;
        let connectors = |app: &App, id| -> Vec<(DVec3, Option<Service>)> { app.modeller.model.connectors(id).into_iter().map(|(c, _)| (c.at, c.service)).collect() };
        let at_only = |found: Vec<(DVec3, Option<Service>)>, at: DVec3| assert!(found.len() == 1 && found[0].0.distance(at) < 1e-9, "{found:?}");
        at_only(connectors(&app, first), DVec3::new(2.0, 3.0, 2.6));
        // one of its own takes the place of that one, on the side and of the service picked
        let send = |app: &mut App, message: ObjectMessage| drop(app.update(Message::Object(message)));
        send(&mut app, ObjectMessage::Pick("object.luminaire".into()));
        send(&mut app, ObjectMessage::AddConnector);
        at_only(connectors(&app, first), DVec3::new(2.0, 3.3, 2.56));
        send(&mut app, ObjectMessage::ConnectorSide(0, Side::Left));
        send(&mut app, ObjectMessage::ConnectorService(0, Some(Service::Data)));
        send(&mut app, ObjectMessage::Typed(Field::Connector(0, 0), "100".into()));
        let near = |found: Vec<(DVec3, Option<Service>)>, at: DVec3| assert!(found.len() == 1 && found[0].0.distance(at) < 1e-9 && found[0].1 == Some(Service::Data), "{found:?}");
        near(connectors(&app, first), DVec3::new(1.7, 3.1, 2.56));
        // outside the side it is on it is not taken
        send(&mut app, ObjectMessage::Typed(Field::Connector(0, 0), "900".into()));
        assert!(app.object_view.refused.is_some());
        near(connectors(&app, first), DVec3::new(1.7, 3.1, 2.56));
        // a cable to a pipe: the service does not go along
        send(&mut app, ObjectMessage::ConnectorRole(0, bim_library::LinearRole::Pipe));
        assert_eq!(app.library.object_type("object.luminaire").unwrap().connectors[0].service, None);
        // one step takes the change of the type and of its elements back
        let _ = app.update(Message::Undo);
        near(connectors(&app, first), DVec3::new(1.7, 3.1, 2.56));
        assert_eq!(app.library.object_type("object.luminaire").unwrap().connectors[0].service.as_deref(), Some("data"));
        // the next one placed has it at once (a tool that is on goes off when it is picked again)
        app.set_model_tool(None);
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        app.place_message(PlaceMessage::Appliance(PointRole::Light));
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.luminaire".into()))));
        click(&mut app, 6.0, 3.0);
        let second = app.modeller.model.iter().last().unwrap().id;
        assert_ne!(first, second);
        near(connectors(&app, second), DVec3::new(5.7, 3.1, 2.56));
    }

    #[test]
    fn a_fire_damper_is_put_in_the_duct_under_the_cursor_and_the_flow_goes_through_it() {
        use crate::app::kinds::modeller::element_props::ElementField;
        use bim_core::{ElementId, PointRole, Service};
        use suite_modeller::placement::PlaceMessage;
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
        app.place_message(PlaceMessage::Service(Some(Service::SupplyAir)));
        app.place_service_runs(&serde_json::json!({"runs":[
            {"start":[0,0,2.7],"end":[8,0,2.7],"width":0.5},
            {"start":[4,0,2.7],"end":[4,3,2.7],"width":0.2},
            {"start":[8,0,2.7],"end":[8,3,2.7],"width":0.2}
        ]})).unwrap();
        let of = |app: &App, class: &str| -> Vec<ElementId> { app.modeller.model.iter().filter(|e| e.class() == class).map(|e| e.id).collect() };
        let at = |app: &mut App, x: f64, y: f64, z: f64| {
            let (sx, sy) = app.on_screen(DVec3::new(x, y, z), 1000.0, 800.0).unwrap();
            let _ = app.update(Message::Navigate(Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false }));
        };
        let main = of(&app, "IfcDuctSegment")[0];
        // (the ducts were not made by a message: a step of their own)
        app.keep_model_history();
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        app.place_message(PlaceMessage::Appliance(PointRole::FireDamper));
        // it is shown in the duct before it is clicked
        let (sx, sy) = app.on_screen(DVec3::new(2.0, 0.0, 2.7), 1000.0, 800.0).unwrap();
        app.model_hover(sx, sy, 1000.0, 800.0);
        assert!(matches!(app.placing(), Some(Shape::Point(p)) if (p.at.x - 2.0).abs() < 0.02 && p.at.z > 2.0), "{:?}", app.placing());
        at(&mut app, 2.0, 0.0, 2.7);
        assert_eq!((of(&app, "IfcDuctSegment").len(), of(&app, "IfcDamper").len()), (4, 1), "{:?}", app.modeller.refusal);
        let damper = app.modeller.model.get(of(&app, "IfcDamper")[0]).unwrap().clone();
        let Shape::Point(p) = damper.shape_in_project(&app.modeller.model.grid) else { panic!("a point") };
        assert!((p.at.x - 2.0).abs() < 0.02 && p.at.y.abs() < 1e-6 && (p.at.z + p.size.z / 2.0 - 2.7).abs() < 1e-6 && p.size.y >= 0.5, "{p:?}");
        assert_eq!((damper.name.as_str(), damper.service), ("Fire damper 1", Some(Service::SupplyAir)));
        assert!(app.modeller.model.connectors(damper.id).iter().all(|(_, run)| run.is_some()), "a duct ends on either side");
        // one step takes it out and makes the duct whole again
        let _ = app.update(Message::Undo);
        assert_eq!((of(&app, "IfcDuctSegment").len(), of(&app, "IfcDamper").len()), (3, 0));
        let _ = app.update(Message::Redo);
        assert_eq!((of(&app, "IfcDuctSegment").len(), of(&app, "IfcDamper").len()), (4, 1));
        // too near the end: refused, nothing is placed; beside the ducts it stands by itself
        app.set_model_tool(None);
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        app.place_message(PlaceMessage::Appliance(PointRole::Damper));
        at(&mut app, 0.05, 0.0, 2.7);
        assert_eq!((app.modeller.refusal, of(&app, "IfcDamper").len()), (Some(bim_core::Refusal::TooShortForFitting), 1));
        at(&mut app, 2.0, 5.0, 0.0);
        assert_eq!((of(&app, "IfcDuctSegment").len(), of(&app, "IfcDamper").len()), (4, 2));
        // two terminals at the ends of the branches, given their flow together
        app.place_message(PlaceMessage::Appliance(PointRole::AirTerminal));
        app.place_service_points(&serde_json::json!({"size":[0.3,0.3,0.1],"points":[{"at":[4,3,2.6]},{"at":[8,3,2.6]}]})).unwrap();
        app.set_model_tool(None);
        let terminals = of(&app, "IfcAirTerminal");
        app.select_modelled_all(&terminals);
        let _ = app.update(Message::ElementField(ElementField::Flow, "150".into()));
        assert!(app.modeller.flows.is_empty(), "not before Enter");
        let _ = app.update(Message::ElementFieldDone);
        let hourly = |app: &App, id| app.modeller.flows.get(&id).map(|f| f.hourly);
        assert_eq!(hourly(&app, main), Some(300.0), "{:?}", app.modeller.flows);
        assert_eq!(app.modeller.flows.values().filter(|f| f.hourly == 150.0).count(), 2);
        let _ = app.update(Message::Undo);
        assert!(app.modeller.flows.is_empty());
        let _ = app.update(Message::Redo);
        // a text that is no figure changes nothing, an empty one takes the flow away
        app.select_modelled_all(&terminals);
        for (typed, left) in [("much", Some(300.0)), ("", None)] {
            let _ = app.update(Message::ElementField(ElementField::Flow, typed.into()));
            let _ = app.update(Message::ElementFieldDone);
            assert_eq!(hourly(&app, main), left, "{typed}");
        }
    }

    #[test]
    fn a_duct_takes_the_smallest_size_of_its_type_for_the_speed_typed() {
        use crate::app::kinds::modeller::element_props::ElementField;
        use bim_core::{ElementId, PointRole, Service};
        use suite_modeller::placement::PlaceMessage;
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let _ = app.update(Message::LinearTool(bim_core::LinearKind::Duct, true));
        let ty = app.library.service_types.iter().find(|t| t.carrier == bim_library::service::Carrier::Duct && t.section == bim_library::service::Section::Round).expect("a round duct").id.clone();
        app.place_message(PlaceMessage::Kind(Some(ty.clone())));
        app.place_message(PlaceMessage::Service(Some(Service::SupplyAir)));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        app.set_model_tool(None);
        let duct = app.modeller.model.iter().find(|e| e.class() == "IfcDuctSegment").unwrap().id;
        let end = match app.modeller.model.get(duct).unwrap().shape_in_project(&app.modeller.model.grid) { Shape::Linear(l) => l.end, _ => panic!("a duct") };
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        app.place_message(PlaceMessage::Appliance(PointRole::AirTerminal));
        let terminal = ElementId(app.place_service_points(&serde_json::json!({"size":[0.3,0.3,0.1],"points":[{"at":[end.x,end.y,end.z - 0.1]}]})).unwrap()["created"][0].as_u64().unwrap());
        app.set_model_tool(None);
        app.select_modelled(terminal);
        let _ = app.update(Message::ElementField(ElementField::Flow, "600".into()));
        let _ = app.update(Message::ElementFieldDone);
        let air = app.modeller.model.get(terminal).unwrap();
        assert!(app.modeller.flows.contains_key(&duct), "{:?} {:?} {:?} {end}", air.flow, air.service, air.connectors());
        let state = |app: &App| -> (f64, f64) {
            let Shape::Linear(l) = &app.modeller.model.get(duct).unwrap().shape else { panic!("a duct") };
            (bim_core::flow::clear_area(&l.profile), app.modeller.flows[&duct].speed.unwrap())
        };
        let areas: Vec<f64> = app.library.service_type(&ty).unwrap().sizes.iter().map(|s| std::f64::consts::PI * (s.width / 2.0 - s.wall).powi(2)).collect();
        // (a circle is drawn as a polygon a little smaller)
        let smallest = |limit: f64| areas.iter().copied().filter(|a| 600.0 / 3600.0 / a <= limit * 0.99).fold(f64::INFINITY, f64::min);
        // it starts in a size that is neither of the two asked for after
        app.select_modelled(duct);
        let _ = app.update(Message::ElementField(ElementField::SpeedLimit, "1".into()));
        let _ = app.update(Message::SizeRuns);
        let was = state(&app);
        assert!(was.1 <= 1.0, "{was:?}");
        for (typed, limit) in [("4", 4.0), ("2.5", 2.5)] {
            let _ = app.update(Message::ElementField(ElementField::SpeedLimit, typed.into()));
            let _ = app.update(Message::SizeRuns);
            let (area, speed) = state(&app);
            assert!(speed <= limit && (area / smallest(limit) - 1.0).abs() < 0.03, "{typed}: {area} {speed} {}", smallest(limit));
            assert_eq!(app.modeller.model.get(duct).unwrap().service_type.as_deref(), Some(ty.as_str()));
        }
        // each time one step
        let _ = app.update(Message::Undo);
        assert!(state(&app).1 > 2.5);
        let _ = app.update(Message::Undo);
        assert_eq!(state(&app), was);
    }

    #[test]
    fn an_appliance_is_placed_of_a_type_of_the_library_that_gives_its_size() {
        use suite_modeller::placement::{PlaceField, PlaceMessage};
        use bim_core::PointRole;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        app.place_message(PlaceMessage::Appliance(PointRole::Light));
        // only the lights are offered for a light
        let (types, picked) = app.tool_types(Language::English).unwrap();
        assert_eq!((types, picked), (vec![(None, "Generic".to_string()), (Some("object.luminaire".to_string()), "luminaire".to_string())], None));
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.luminaire".into()))));
        click(&mut app, 2.0, 3.0);
        let e = app.modeller.model.iter().last().unwrap().clone();
        let Shape::Point(p) = &e.shape else { panic!("a point") };
        assert_eq!((e.object_type.as_deref(), p.size, p.at.z, e.class()), (Some("object.luminaire"), DVec3::new(0.6, 0.6, 0.08), 2.52, "IfcLightFixture"));
        assert_eq!(app.modeller.model.connectors(e.id).len(), 1, "a cable comes to it");
        // another size is no longer of the type, and another kind of thing neither
        app.place_message(PlaceMessage::Field(PlaceField::Width, "1.2".into()));
        assert_eq!(app.tool_settings().unwrap().1.kind, None);
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some("object.luminaire".into()))));
        app.place_message(PlaceMessage::Appliance(PointRole::Outlet));
        assert_eq!(app.tool_settings().unwrap().1.kind, None);
        click(&mut app, 5.0, 3.0);
        assert_eq!(app.modeller.model.iter().last().unwrap().object_type, None);
    }

    #[test]
    fn a_column_snaps_to_where_a_grid_line_crosses_the_inside_of_a_wall() {
        let mut app = modelling();
        // a wall along x, 0.3 thick: its sides at y = -0.15 and 0.15; a grid line across it at x = 4
        let form = PlanarForm::Wall { start: DVec2::new(0.0, 0.0), end: DVec2::new(8.0, 0.0), base: 0.0, height: 3.0 };
        app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: None })).unwrap();
        app.add_grid_line(DVec2::new(4.0, -3.0), DVec2::new(4.0, 5.0)).unwrap();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        // a click a few centimetres off lands on the crossing with the inner side
        click(&mut app, 4.04, 0.19);
        let column = app.modeller.model.iter().last().unwrap().shape_in_project(&app.modeller.model.grid);
        let Shape::Linear(l) = column else { panic!() };
        assert!((l.start.truncate() - DVec2::new(4.0, 0.15)).length() < 1e-9, "{:?}", l.start);
    }

    #[test]
    fn a_click_beside_a_thin_element_still_selects_it() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::System, "Curtain wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 0.0);
        app.set_model_tool(None);
        app.modeller.points.clear();
        let id = app.modeller.model.iter().next().unwrap().id;
        // from above a curtain wall is a line 5 cm wide: a click 30 cm beside it (3 pixels here)
        // takes it, one a metre and a half away does not and clears the selection
        click(&mut app, 3.0, 0.3);
        assert_eq!(app.selected_modelled(), [id]);
        click(&mut app, 3.0, 1.5);
        assert!(app.selected_modelled().is_empty());
    }

    #[test]
    fn square_only_draws_along_x_or_y_whatever_is_clicked_and_off_any_angle() {
        let mut app = modelling();
        let walls = |app: &App| -> Vec<(DVec2, DVec2)> {
            let grid = app.modeller.model.grid;
            app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((start, end)), _ => None }).collect()
        };
        // off (as it starts), with Ortho off too: a wall at any angle
        app.modeller.snaps.toggle(snaps::Snap::Ortho);
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        app.modeller.placement.chain = false;
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 3.0);
        assert_eq!(walls(&app), [(DVec2::ZERO, DVec2::new(4.0, 3.0))]);
        // on: the same clicks give a wall along x, the longer way; and one mostly up a wall along y
        let _ = app.update(Message::SnapToggle(snaps::Snap::Square));
        click(&mut app, 0.0, 10.0);
        click(&mut app, 4.0, 13.0);
        click(&mut app, 10.0, 10.0);
        click(&mut app, 11.0, 15.0);
        assert_eq!(walls(&app)[1..], [(DVec2::new(0.0, 10.0), DVec2::new(4.0, 10.0)), (DVec2::new(10.0, 10.0), DVec2::new(10.0, 15.0))]);
        // even a click on the corner of another wall is held to the axis
        click(&mut app, 0.0, 20.0);
        click(&mut app, 4.0, 13.0);
        assert_eq!(walls(&app)[3], (DVec2::new(0.0, 20.0), DVec2::new(0.0, 13.0)));
    }

    #[test]
    fn a_wall_lands_on_the_faces_and_corners_of_another_element() {
        let wall_start = |app: &App| {
            let grid = app.modeller.model.grid;
            app.modeller.model.iter().find_map(|e| match e.shape_in_project(&grid) {
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, .. }, .. }) => Some(start),
                _ => None,
            }).expect("a wall")
        };
        // an object 8 by 8 about the origin, and a square column 6 by 6 at (20, 0): large, so that
        // a face, its middle and its corners are well apart on the screen
        let with = || {
            let mut app = modelling();
            let block = bim_core::PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::new(8.0, 8.0, 2.0), opening: None, mirrored: false, role: Default::default() };
            app.add_element("Block", None, Shape::Point(block)).unwrap();
            let column = bim_core::LinearDef { start: DVec3::new(20.0, 0.0, 0.0), end: DVec3::new(20.0, 0.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 6.0, height: 6.0 }, roll: 0.0, role: Default::default() };
            app.add_element("Column", None, Shape::Linear(column)).unwrap();
            app.set_model_tool(Some((ModelTool::Wall, "Wall")));
            app
        };
        // near the block's east face, well away from its middle and its corners: on that face
        let mut app = with();
        click(&mut app, 4.07, 2.0);
        click(&mut app, 9.0, 2.0);
        assert!(wall_start(&app).distance(glam::DVec2::new(4.0, 2.0)) < 1e-4, "{}", wall_start(&app));
        // near its corner: on the corner
        let mut app = with();
        click(&mut app, 4.06, 3.94);
        click(&mut app, 9.0, 4.0);
        assert!(wall_start(&app).distance(glam::DVec2::new(4.0, 4.0)) < 1e-6, "{}", wall_start(&app));
        // near the column's west face: on that face, not on its centre three metres away
        let mut app = with();
        click(&mut app, 16.94, 1.5);
        click(&mut app, 12.0, 1.5);
        assert!(wall_start(&app).distance(glam::DVec2::new(17.0, 1.5)) < 1e-4, "{}", wall_start(&app));
        // and at its centre the centre is still what a click takes
        let mut app = with();
        click(&mut app, 20.05, 0.04);
        click(&mut app, 30.0, 0.0);
        assert!(wall_start(&app).distance(glam::DVec2::new(20.0, 0.0)) < 1e-6, "{}", wall_start(&app));
    }

    #[test]
    fn a_wall_on_a_grid_line_or_a_face_lies_on_whole_centimetres_along_it() {
        let wall = |app: &App| {
            let grid = app.modeller.model.grid;
            app.modeller.model.iter().find_map(|e| match e.shape_in_project(&grid) {
                Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((start, end)),
                _ => None,
            }).expect("a wall")
        };
        // a grid line along x at y = 5.08, one along y at x = -8.16, and a block whose east face is
        // at x = 24.005: none of them on a round number
        let with = || {
            let mut app = modelling();
            app.add_grid_line(DVec2::new(-14.44, 5.08), DVec2::new(40.0, 5.08)).unwrap();
            app.add_grid_line(DVec2::new(-8.16, -7.47), DVec2::new(-8.16, 20.0)).unwrap();
            let block = bim_core::PointDef { at: DVec3::new(20.0, -10.0, 0.0), rotation: 0.0, size: DVec3::new(8.01, 8.0, 2.0), opening: None, mirrored: false, role: Default::default() };
            app.add_element("Block", None, Shape::Point(block)).unwrap();
            app.show_modelled();
            app.set_model_tool(Some((ModelTool::Wall, "Wall")));
            app
        };
        // both ends beside the grid line, at places that are no whole centimetres: on the line,
        // and whole along it
        let mut app = with();
        click(&mut app, 3.4567, 5.11);
        click(&mut app, 12.3421, 5.04);
        let (a, b) = wall(&app);
        assert!(a.distance(DVec2::new(3.46, 5.08)) < 1e-9 && b.distance(DVec2::new(12.34, 5.08)) < 1e-9, "{a} {b}");
        // from the line square down: the end keeps the start's x
        let mut app = with();
        click(&mut app, 3.4567, 5.11);
        click(&mut app, 3.49, -3.2468);
        let (a, b) = wall(&app);
        assert!(a.distance(DVec2::new(3.46, 5.08)) < 1e-9 && b.distance(DVec2::new(3.46, -3.25)) < 1e-9, "{a} {b}");
        // drawn along x towards the grid line that runs along y: it ends on that line, square
        let mut app = with();
        click(&mut app, 2.0, 1.0);
        click(&mut app, -8.11, 1.03);
        let (a, b) = wall(&app);
        assert!(a.distance(DVec2::new(2.0, 1.0)) < 1e-9 && b.distance(DVec2::new(-8.16, 1.0)) < 1e-9, "{a} {b}");
        // beside the block's east face: on the face, whole along it
        let mut app = with();
        click(&mut app, 24.06, -7.4321);
        click(&mut app, 30.0, -7.4321);
        let (a, _) = wall(&app);
        assert!(a.distance(DVec2::new(24.005, -7.43)) < 1e-9, "{a}");
    }

    #[test]
    fn a_wall_lands_on_the_grid_line_of_a_file_open_beside_the_project() {
        let wall_start = |app: &App| match app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, .. }, .. }) => start,
            _ => panic!("a wall"),
        };
        // without a grid line the wall starts where it is clicked
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 3.04, 1.0);
        click(&mut app, 8.0, 1.0);
        assert!((wall_start(&app).x - 3.04).abs() < 1e-9, "{}", wall_start(&app));
        // a grid line of a file at x = 3: shown by the view, not one of the modelled project's
        let mut app = modelling();
        assert!(app.modeller.model.grids().is_empty());
        let scene = std::sync::Arc::make_mut(app.model.as_mut().expect("the project's scene"));
        scene.project.grids.push(crate::model::GridLine { name: "A".into(), a: [3.0, -5.0, 0.0], b: [3.0, 20.0, 0.0], rise: 0.0, bare: [false; 2] });
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 3.04, 1.0);
        click(&mut app, 8.0, 1.0);
        assert!((wall_start(&app).x - 3.0).abs() < 1e-6 && (wall_start(&app).y - 1.0).abs() < 1e-6, "{}", wall_start(&app));
        // and its end is a point to land on
        let mut app = modelling();
        let scene = std::sync::Arc::make_mut(app.model.as_mut().unwrap());
        scene.project.grids.push(crate::model::GridLine { name: "A".into(), a: [3.0, -5.0, 0.0], b: [3.0, 20.0, 0.0], rise: 0.0, bare: [false; 2] });
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 3.05, -4.96);
        click(&mut app, 8.0, -5.0);
        assert!(wall_start(&app).distance(glam::DVec2::new(3.0, -5.0)) < 1e-6, "{}", wall_start(&app));
    }

    #[test]
    fn two_clicks_place_a_wall_and_the_next_one_starts_at_its_end() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        assert_eq!(app.modeller.model.len(), 1);
        let wall = app.modeller.model.iter().next().unwrap();
        assert_eq!(wall.name, "Wall 1");
        assert_eq!(wall.class(), "IfcWall");
        assert_eq!(app.modeller.points.len(), 1, "chained: the next wall starts here");
        click(&mut app, 5.0, 4.0);
        assert_eq!(app.modeller.model.len(), 2);
        // shown: one layer of walls with two elements
        let scene = app.model.as_ref().unwrap();
        let walls = scene.layers.iter().find(|l| l.name.ends_with("IfcWall")).expect("a wall layer");
        assert_eq!(walls.elements.len(), 2);
        assert!(app.escape_model_tool() && app.modeller.tool.is_some(), "Esc drops the points first");
        assert!(app.escape_model_tool() && app.modeller.tool.is_none(), "then the tool");
    }

    #[test]
    fn enter_finishes_a_wall_chain_without_placing_an_extra_segment() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.tool.is_none() && app.modeller.points.is_empty());
        click(&mut app, 7.0, 2.0);
        assert_eq!(app.modeller.model.len(), 1);
    }

    #[test]
    fn clicks_near_an_end_snap_to_it_and_nearly_straight_lines_straighten() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 0.15);
        let Shape::Linear(l) = app.modeller.model.iter().next().unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!((l.end - l.start).truncate(), DVec2::new(6.0, 0.0), "in line with the first point");
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Column), "Column")));
        // 0.4 m off the beam's end is 4 px on screen: it snaps
        click(&mut app, 6.3, 0.2);
        let column = app.modeller.model.iter().find(|e| e.class() == "IfcColumn").expect("a column");
        let Shape::Linear(c) = column.shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert_eq!(c.start.truncate(), DVec2::new(6.0, 0.0));
        // the beam's end on the column's side: joined, the column running through
        let join = app.modeller.model.iter().find_map(|e| match &e.shape {
            Shape::Connection(j) => Some(j.clone()),
            _ => None,
        });
        assert!(join.is_some_and(|j| j.kind == ConnectionKind::Butt && j.primary == column.id));
    }

    #[test]
    fn every_tool_places_its_base_element() {
        let mut app = modelling();
        for (i, tool) in ModelTool::ALL.into_iter().chain(ModelTool::LINEAR.map(|p| ModelTool::Linear(p.kind))).enumerate() {
            app.set_model_tool(Some((tool, "E")));
            let y = 10.0 * i as f64;
            click(&mut app, 0.0, y);
            if tool.clicks() == 2 {
                click(&mut app, 6.0, y + 3.0);
            }
            app.set_model_tool(None);
        }
        let bases: std::collections::HashSet<_> = app.modeller.model.iter().map(|e| e.base()).collect();
        assert_eq!(bases.len(), 4, "point, linear, planar, system");
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    }

    #[test]
    fn two_selected_members_join_and_delete_takes_the_joint_along() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        click(&mut app, 4.0, 3.0);
        app.set_model_tool(None);
        let ids: Vec<u64> = app.modeller.model.iter().map(|e| e.id.0).collect();
        let scene = app.model.clone().unwrap();
        for id in &ids {
            let shown = scene.element_with_key(crate::model::ElementKey { model: if app.models.len() == 1 { 0 } else { (app.models.len() - 1) as u32 }, source: *id }).unwrap();
            app.sel.toggle(Pickable::Element(shown));
        }
        app.connect_selected(ConnectionKind::Mitre, "Joint");
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        assert_eq!(app.modeller.model.len(), 3);
        // select the first beam again and delete it: its joint goes with it
        let scene = app.model.clone().unwrap();
        let shown = scene.element_with_key(crate::model::ElementKey { model: if app.models.len() == 1 { 0 } else { (app.models.len() - 1) as u32 }, source: ids[0] }).unwrap();
        app.sel.set(Some(Pickable::Element(shown)));
        assert!(app.delete_modelled());
        assert_eq!(app.modeller.model.len(), 1);
    }

    #[test]
    fn the_first_selected_element_cuts_the_second() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 0.0);
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        click(&mut app, 3.0, -2.0);
        click(&mut app, 3.0, 2.0);
        app.set_model_tool(None);
        let (wall, beam) = (ElementId(1), ElementId(2));
        let before = app.modeller.model.evaluate(wall).unwrap()[0].solid.volume();
        app.select_modelled(beam);
        let scene = app.model.clone().unwrap();
        let shown = scene.element_with_key(crate::model::ElementKey { model: 0, source: wall.0 }).unwrap();
        app.sel.toggle(Pickable::Element(shown));
        assert_eq!(app.selected_bodies(), 2);
        app.connect_selected(ConnectionKind::Cut, "Cut-out");
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let after = app.modeller.model.evaluate(wall).unwrap()[0].solid.volume();
        assert!((before - after - 0.2 * 0.4 * 0.2).abs() < 1e-9, "the beam's section through the wall: {before} - {after}");
    }

    #[test]
    fn a_pile_cap_sawed_by_a_beam_is_whole_again_when_it_is_joined_again() {
        let mut app = modelling();
        let member = |a: [f64; 3], b: [f64; 3], side: f64| Shape::Linear(bim_core::LinearDef { start: a.into(), end: b.into(), profile: bim_core::ProfileDef::Rectangle { width: side, height: side }, roll: 0.0, role: Default::default() });
        // the cap 1.2 high
        let block = Shape::Linear(bim_core::LinearDef { start: DVec3::new(0.0, 0.0, -1.47), end: DVec3::new(0.0, 0.0, -0.27), profile: bim_core::ProfileDef::Rectangle { width: 2.2, height: 2.2 }, roll: 0.0, role: Default::default() });
        let beam = app.add_element("Beam", None, member([-3.0, 0.0, -0.57], [3.0, 0.0, -0.57], 0.6)).unwrap();
        let cap = app.add_element("Cap", None, block).unwrap();
        let joints: Vec<ElementId> = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Connection).map(|e| e.id).collect();
        for id in joints {
            app.modeller.model.remove(id);
        }
        app.modeller.model.add(Element::in_project(&bim_core::TileGrid::default(), "Old", None, Shape::Connection(bim_core::ConnectionDef::new(ConnectionKind::Butt, beam, cap)))).unwrap();
        app.show_modelled();
        let volume = |app: &App, id| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let whole = 2.2 * 2.2 * 1.2;
        assert!(volume(&app, cap) < whole - 1.0, "sawed: {}", volume(&app, cap));
        // (as an opened file stands: the step below is its first)
        app.settle_modelled();
        app.select_modelled(cap);
        let _ = app.update(Message::JoinAgain);
        assert!((volume(&app, cap) - whole).abs() < 1e-9 && (volume(&app, beam) - 0.36 * 3.8).abs() < 1e-9, "{} {}", volume(&app, cap), volume(&app, beam));
        let _ = app.update(Message::Undo);
        assert!(volume(&app, cap) < whole - 1.0, "one step back");
    }

    #[test]
    fn beams_drawn_corner_to_corner_are_joined_and_picked_by_their_mark() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        click(&mut app, 4.0, 3.0);
        app.set_model_tool(None);
        let joins: Vec<&Element> = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Connection).collect();
        assert_eq!(joins.len(), 1, "the chained beams meet at a corner");
        let joint = joins[0].id;
        assert!(matches!(&joins[0].shape, Shape::Connection(c) if c.kind == ConnectionKind::Mitre));
        // nothing selected: no mark over the model; a member selected: the mark of its join, at the
        // corner and at the beams' height
        app.sel.clear();
        app.selection_changed();
        assert!(app.join_marks(iced::Color::BLACK, iced::Color::WHITE).is_none());
        let beam = app.modeller.model.iter().find(|e| e.base() == bim_core::BaseKind::Linear).unwrap().id;
        app.select_modelled(beam);
        let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("a mark");
        assert_eq!(marks.marks.len(), 1);
        assert!((marks.marks[0].1 - Vec3::new(4.0, 0.0, 2.8)).length() < 1e-4, "{}", marks.marks[0].1);
        // a click on the mark picks the join; its kind can then change
        let _ = app.update(Message::PickJoin(joint));
        assert_eq!(app.selected_modelled(), vec![joint]);
        // the end plate on the same two beams changes that join, it adds none
        let scene = app.model.clone().unwrap();
        app.sel.clear();
        for id in [ElementId(1), ElementId(2)] {
            let shown = scene.element_with_key(crate::model::ElementKey { model: 0, source: id.0 }).unwrap();
            app.sel.toggle(Pickable::Element(shown));
        }
        app.connect_selected(ConnectionKind::Butt, "Joint");
        let joins: Vec<&Element> = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Connection).collect();
        assert_eq!(joins.len(), 1);
        assert!(matches!(&joins[0].shape, Shape::Connection(c) if c.kind == ConnectionKind::Butt));
    }

    #[test]
    fn the_mark_of_a_join_behind_a_floor_is_left_out_but_for_one_just_under_it() {
        let mut app = modelling();
        // three frames of two beams: on the floor, just under it, far below it, beside each other
        // in plan so that none hides the one under it
        let mut beams = Vec::new();
        for (z, d) in [(4.0, 0.3), (2.7, -0.3), (1.0, 0.0)] {
            let line = |a: DVec3, b: DVec3| Shape::Linear(bim_core::LinearDef { start: a + DVec3::new(d, -d, 0.0), end: b + DVec3::new(d, -d, 0.0), profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.1 }, roll: 0., role: Default::default() });
            let one = app.add_element("Beam", None, line(DVec3::new(1.0, 1.0, z), DVec3::new(4.0, 1.0, z))).unwrap();
            let two = app.add_element("Beam", None, line(DVec3::new(4.0, 1.0, z), DVec3::new(4.0, 4.0, z))).unwrap();
            app.add_element("Joint", None, Shape::Connection(bim_core::ConnectionDef::new(ConnectionKind::Butt, one, two))).unwrap();
            beams.extend([one, two]);
        }
        let slab = |outline: Vec<glam::DVec2>, holes| Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges: Vec::new(), top: 3.2, role: bim_core::SlabRole::Floor, slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let ring = |lo: f64, hi: f64| vec![glam::DVec2::new(lo, lo), glam::DVec2::new(hi, lo), glam::DVec2::new(hi, hi), glam::DVec2::new(lo, hi)];
        let floor = app.add_element("Slab", None, slab(ring(0.0, 9.0), Vec::new())).unwrap();
        let heights = |app: &mut App| {
            app.select_modelled_all(&beams);
            let mut z: Vec<i32> = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).map_or(Vec::new(), |m| m.marks.iter().map(|m| (m.1.z * 10.0).round() as i32).collect());
            z.sort_unstable();
            // (beams that meet are joined by themselves too)
            z.dedup();
            z
        };
        app.fit();
        // from above, without perspective and with it
        for ortho in [true, false] {
            app.camera.ortho = ortho;
            assert_eq!(heights(&mut app), [27, 40], "{ortho}");
        }
        // hidden, it hides nothing; nor does a wire model
        app.mode = crate::viewport::render::RenderMode::Wireframe;
        assert_eq!(heights(&mut app), [10, 27, 40]);
        app.mode = Default::default();
        // through a hole it is seen
        let mut e = app.modeller.model.get(floor).unwrap().clone();
        e.shape = slab(ring(0.0, 9.0), vec![ring(0.5, 4.5)]);
        app.modeller.model.replace(e).unwrap();
        app.show_modelled();
        app.camera.ortho = true;
        assert_eq!(heights(&mut app), [10, 27, 40]);
        // a floor of hollow-core slabs hides as a cast one does, and is seen through at its opening
        app.modeller.model.remove(floor);
        let generic = SystemDef { start: glam::DVec2::ZERO, end: glam::DVec2::new(9.0, 0.0), base: 3.2, height: 9.0, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let mut laid = generic.laid(app.library.system_type("system.hollow-core-200").unwrap()).unwrap();
        let slabs = app.add_element("Slab", None, Shape::System(laid.clone())).unwrap();
        assert_eq!(heights(&mut app), [27, 40]);
        // (an opening as wide as the slabs beside it can carry, looked through from right above)
        laid.openings.push(bim_core::Opening { along: 3.55, sill: 0.5, width: 0.9, height: 1.0, framing: None });
        app.camera.pitch = 1.55;
        let mut e = app.modeller.model.get(slabs).unwrap().clone();
        e.shape = Shape::System(laid);
        app.modeller.model.replace(e).unwrap();
        app.show_modelled();
        assert_eq!(heights(&mut app), [10, 27, 40]);
    }

    #[test]
    fn the_mark_of_a_join_deep_behind_a_wall_is_left_out_from_every_side() {
        let mut app = modelling();
        // pairs of beams along a wall: against its back, 0.5 m and 3.2 m behind its face
        let mut beams = Vec::new();
        for y in [0.0, 0.3, 3.0] {
            let line = |a: f64, b: f64, z: f64| Shape::Linear(bim_core::LinearDef { start: DVec3::new(a, y, 1.5), end: DVec3::new(b, y, z), profile: bim_core::ProfileDef::Rectangle { width: 0.05, height: 0.05 }, roll: 0., role: Default::default() });
            let one = app.add_element("Beam", None, line(1.0, 4.0, 1.5)).unwrap();
            let two = app.add_element("Beam", None, line(4.0, 7.0, 2.5)).unwrap();
            app.add_element("Joint", None, Shape::Connection(bim_core::ConnectionDef::new(ConnectionKind::Butt, one, two))).unwrap();
            beams.extend([one, two]);
        }
        app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: glam::DVec2::new(0.0, -0.1), end: glam::DVec2::new(8.0, -0.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.select_modelled_all(&beams);
        app.fit();
        let depths = |app: &App| {
            let mut y: Vec<i32> = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).map_or(Vec::new(), |m| m.marks.iter().map(|m| (m.1.y * 10.0).round() as i32).collect());
            y.sort_unstable();
            y.dedup();
            y
        };
        let (front, back) = (-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
        for ortho in [true, false] {
            app.camera.ortho = ortho;
            app.camera.pitch = 0.05;
            // before the wall only what lies against it, turned a little too; behind it everything
            for yaw in [front, front + 0.6] {
                app.camera.yaw = yaw;
                assert_eq!(depths(&app), [0, 3], "{ortho} {yaw}");
            }
            app.camera.yaw = back;
            app.camera.pitch = 0.3;
            assert_eq!(depths(&app), [0, 3, 30], "{ortho}");
        }
    }

    #[test]
    fn two_timber_frames_are_connected_at_their_corner() {
        let mut app = modelling();
        let frame = |a: (f64, f64), b: (f64, f64)| {
            let s = SystemDef { start: glam::DVec2::new(a.0, a.1), end: glam::DVec2::new(b.0, b.1), base: 0.0, height: 2.7, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
            Shape::System(s.typed_from(&bim_library::Library::starter(), "system.timber-frame-140").unwrap())
        };
        let long = app.add_element("Frame", None, frame((0.0, 0.0), (4.8, 0.0))).unwrap();
        let short = app.add_element("Frame", None, frame((4.8, 0.0), (4.8, 3.0))).unwrap();
        let through = |app: &App| bim_core::system::corners(&app.modeller.model, app.modeller.model.get(short).unwrap())[0].map(|m| m.through);
        assert_eq!(through(&app), Some(false), "the longer one runs through");
        // the short one picked first: it runs through
        let scene = app.model.clone().unwrap();
        app.sel.clear();
        for id in [short, long] {
            app.sel.toggle(Pickable::Element(scene.element_with_key(crate::model::ElementKey { model: 0, source: id.0 }).unwrap()));
        }
        assert!(app.selected_joinable());
        app.connect_selected(ConnectionKind::Butt, "Connection");
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        assert_eq!(through(&app), Some(true));
        app.select_modelled(long);
        // its mark at the corner, seen from outside, picks it; turned round, the long one runs
        // through again
        (app.camera.yaw, app.camera.pitch) = (-std::f32::consts::FRAC_PI_4, 0.3);
        let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("a mark");
        assert!((marks.marks[0].1 - Vec3::new(4.8, 0.0, 1.35)).length() < 1e-4, "{}", marks.marks[0].1);
        let _ = app.update(Message::PickJoin(marks.marks[0].0));
        let _ = app.update(Message::SwapJoin);
        assert_eq!(through(&app), Some(false));
        // apart: no corner
        let _ = app.update(Message::JoinKind(ConnectionKind::Apart));
        assert_eq!(through(&app), None);
        // a frame and a beam are not joined
        app.sel.clear();
        assert!(!app.selected_joinable());
    }

    #[test]
    fn a_saved_project_opens_again_as_one_model_under_its_name() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        app.set_model_tool(None);
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        // the project, not an empty file with a model beside it
        assert_eq!(back.models.len(), 1);
        assert_eq!(back.modeller.model.len(), 1);
        let shown = back.model.clone().unwrap();
        assert_eq!(shown.path.file_name().and_then(|n| n.to_str()), Some("house.ifcx"));
        assert!(back.title().starts_with("house.ifcx"), "{}", back.title());
        // and it stays so after a change
        back.set_model_tool(Some((ModelTool::Wall, "Wall")));
        back.viewport_size = (1000.0, 800.0);
        let again = back.modeller.model.iter().next().unwrap().shape.clone();
        let _ = back.add_element("Wall", None, again);
        assert_eq!(back.models.len(), 1);
        assert_eq!(back.model.as_ref().unwrap().path.file_name().and_then(|n| n.to_str()), Some("house.ifcx"));
    }

    #[test]
    fn a_refusal_is_kept_to_show() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 1.0, 1.0);
        click(&mut app, 1.0, 1.0);
        assert_eq!(app.modeller.refusal, Some(Refusal::ZeroLength));
        assert!(app.modeller.model.is_empty());
    }

    #[test]
    fn modelled_elements_show_their_definition_as_properties() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        let scene = app.model.clone().unwrap();
        let id = scene.layers.iter().flat_map(|l| &l.elements).next().unwrap().0;
        let props: std::collections::HashMap<String, String> = scene.element_props(id).into_iter().collect();
        assert_eq!(props["class"], "IfcWall");
        assert_eq!(props["Length"], "5.000 m");
        assert_eq!(props["Base element"], "Planar");
        assert_eq!(props["Volume"], "3.000 m³");
    }
}

pub mod temp_dims_more {
    #![allow(dead_code)]
    use suite_modeller::*;
    use suite_modeller::edit::{edit_points};
    use crate::app::{App};
    use bim_core::{ElementId};
    use glam::{DVec2};

    use super::modeller_lib::click;

    use suite_modeller::ModelTool;


    /// A new model in the Modeller, seen from above.
    pub fn modelling() -> App {
        let mut app = super::modeller_lib::modelling();
        app.modeller.in_modeller = true;
        app
    }

    pub fn walls(app: &mut App, points: &[(f64, f64)]) {
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        for &(x, y) in points {
            click(app, x, y);
        }
        app.set_model_tool(None);
    }

    pub fn ends(app: &App, id: u64) -> (DVec2, DVec2) {
        let (p, _) = edit_points(&app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid));
        (p[0].truncate(), p[1].truncate())
    }

    #[test]
    fn a_wall_between_two_others_has_a_dimension_to_each_and_the_joined_walls_follow() {
        let mut app = modelling();
        // seen from this far a click is near every line: the walls go where they are clicked
        app.modeller.snaps.line = false;
        app.modeller.snaps.middle = false;
        // a U open to the east: south wall 1, west wall 2, north wall 3; and a loose wall 4 in between
        walls(&mut app, &[(6.0, 0.0), (0.0, 0.0), (0.0, 4.0), (6.0, 4.0)]);
        walls(&mut app, &[(1.0, 1.5), (5.0, 1.5)]);
        app.select_modelled(ElementId(4));
        let dims = app.temp_dims();
        let mut distances: Vec<f64> = dims.iter().filter(|d| d.kind == suite_modeller::temp_dims::TempDimKind::Distance).map(|d| d.distance).collect();
        distances.sort_by(f64::total_cmp);
        assert_eq!(distances, vec![1.5, 2.5], "to the south wall and to the north wall");
        // the dimension to the north wall set to 1 m: the loose wall moves north by 1.5
        let north = dims.iter().position(|d| (d.distance - 2.5).abs() < 1e-9).unwrap();
        assert!(app.set_temp_dim(north, 1.0));
        assert_eq!(ends(&app, 4), (DVec2::new(1.0, 3.0), DVec2::new(5.0, 3.0)));
        // the west wall is not parallel to it: no dimension to it; a value below zero is refused
        assert!(!app.set_temp_dim(0, -1.0));
        // the north wall moved by its dimension to the loose one: the west wall's corner follows
        app.select_modelled(ElementId(3));
        let to_loose = app.temp_dims().iter().position(|d| (d.distance - 1.0).abs() < 1e-9).expect("to the loose wall");
        assert!(app.set_temp_dim(to_loose, 2.0));
        assert_eq!(ends(&app, 3), (DVec2::new(0.0, 5.0), DVec2::new(6.0, 5.0)));
        assert_eq!(ends(&app, 2).1, DVec2::new(0.0, 5.0), "the corner goes with it");
    }
}

pub mod exchange_more2 {
    #![allow(dead_code)]

    /// The systems showcase: a house of timber frames, floors, a roof, a stair, steel and
    /// services, every kind of element the Modeller makes.
    #[test]
    fn the_modelled_showcase_goes_out_whole_as_step() {
        let (app, _) = crate::app::product_tests::modeller_showcase::build();
        assert!(!app.modeller.model.is_empty());
        let (text, left_out) = bim_core::exact::step(&app.modeller.model, "showcase").unwrap();
        for id in &left_out {
            let e = app.modeller.model.get(*id).unwrap();
            let parts = app.modeller.model.evaluate(*id).unwrap();
            for (i, p) in parts.iter().enumerate() {
                if bim_core::exact::from_solid(&p.solid).is_err() {
                    eprintln!("{} ({}): part {i} {} of {} faces, volume {}", e.name, p.class, i, p.solid.faces.len(), p.solid.volume());
                }
            }
        }
        assert!(left_out.is_empty(), "every element has an exact solid: {left_out:?} of {}", app.modeller.model.len());
        assert!(text.contains("MANIFOLD_SOLID_BREP"));
    }
}

pub mod grids_more2 {
    #![allow(dead_code)]
    use suite_modeller::*;
    use super::modeller_lib::*;
    use glam::{DVec2};





    pub fn names(app: &crate::app::App) -> Vec<String> {
        app.model.as_ref().unwrap().project.grids.iter().map(|g| g.name.clone()).collect()
    }

    /// Three vertical grid lines at x = 2, 5 and 8, from y = -1 up to 8, 4 and 8.
    pub fn three_grid_lines() -> crate::app::App {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        for (x, top) in [(2.0, 8.0), (5.0, 4.0), (8.0, 8.0)] {
            app.add_grid_line(DVec2::new(x, -1.0), DVec2::new(x, top)).unwrap();
        }
        app
    }

    /// Where the bubble at the end `end` (0 or 1) of modelled grid line `index` is on screen.
    pub fn bubble(app: &crate::app::App, index: usize, end: usize) -> (f32, f32) {
        let (w, h) = app.viewport_size;
        let shown = app.shown_grid(index).unwrap();
        let view_proj = app.camera.view_proj(w / h);
        let datum = app.datums().into_iter().find(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(g) if g == shown)).unwrap();
        let c = crate::annotations::bubble_centres(&view_proj, (w, h), &datum.line).unwrap()[end];
        (c.x, c.y)
    }

    #[test]
    fn the_grid_lines_of_a_project_come_back_when_it_is_opened_again() {
        use std::sync::Arc;
        let mut app = modelling();
        app.add_grid_line(DVec2::new(2.0, -1.0), DVec2::new(2.0, 8.0)).unwrap();
        app.add_grid_line(DVec2::new(-1.0, 3.25), DVec2::new(9.0, 3.25)).unwrap();
        let written = app.modeller.model.grids().to_vec();
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document, "house.ifcx").expect("IFCX");
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("openaec::grid") && text.contains("IfcGridAxis"));
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = crate::app::App::default();
        back.set_model(Arc::new(loaded));
        assert_eq!(back.modeller.model.grids(), written, "every grid line comes back");
        // shown once, and the project's own: the next one takes the next name
        assert_eq!(names(&back), ["1", "A"]);
        back.add_grid_line(DVec2::new(6.0, -1.0), DVec2::new(6.0, 8.0)).unwrap();
        assert_eq!(names(&back), ["1", "A", "2"]);
    }
}

pub mod services_more2 {
    #![allow(dead_code)]
    use suite_modeller::*;
    use super::modeller_lib::*;
    use crate::app::{App, Message};
    use bim_core::{ConnectionDef, ConnectionKind, LinearDef, Shape};
    use suite_modeller::ModelTool;


    use suite_modeller::placement::PlaceMessage;

    use bim_core::{PointRole, Service};

    use glam::DVec3;

    #[test]
    fn a_pipe_lands_on_the_connector_of_its_service_and_gets_a_riser_to_it() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Appliance, "Appliance")));
        click(&mut app, 2.0, 3.0);
        let radiator = app.modeller.model.iter().next().unwrap().id;
        // the supply pipe sees the supply connector only, and a click near it lands on it
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        app.place_message(PlaceMessage::Service(Some(Service::HeatingSupply)));
        let open = app.open_connectors(ModelTool::Linear(bim_core::LinearKind::Pipe));
        assert_eq!(open.len(), 1);
        assert!((open[0].at - DVec3::new(1.5, 3.0, 0.21)).length() < 1e-9, "{:?}", open[0].at);
        click(&mut app, 1.53, 3.04);
        click(&mut app, 1.5, 8.0);
        let lines = |app: &App| -> Vec<(DVec3, DVec3)> {
            app.modeller.model.iter().filter_map(|e| if let Shape::Linear(l) = e.shape_in_project(&app.modeller.model.grid) { Some((l.start, l.end)) } else { None }).collect()
        };
        let h = suite_modeller::SERVICE_HEIGHT;
        assert_eq!(lines(&app), [(DVec3::new(1.5, 3.0, h), DVec3::new(1.5, 8.0, h)), (DVec3::new(1.5, 3.0, h), DVec3::new(1.5, 3.0, 0.21))]);
        assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcPipeFitting").count(), 1, "a bend at the top of the riser");
        // the return pipe ends over its connector: a riser down, and the chain stops
        app.modeller.points.clear();
        app.place_message(PlaceMessage::Service(Some(Service::HeatingReturn)));
        assert!(app.open_connectors(ModelTool::Linear(bim_core::LinearKind::Pipe)).iter().all(|c| c.service == Some(Service::HeatingReturn)));
        click(&mut app, 6.0, 3.0);
        click(&mut app, 2.5, 3.0);
        assert!(app.modeller.points.is_empty());
        assert_eq!(lines(&app).len(), 4);
        assert!(app.modeller.model.connectors(radiator).iter().all(|(_, run)| run.is_some()));
        assert!(app.open_connectors(ModelTool::Linear(bim_core::LinearKind::Pipe)).is_empty());
        // the radiator's network is all of it, selected as one
        app.set_model_tool(None);
        app.select_modelled(radiator);
        app.select_network();
        assert_eq!(app.selected_modelled().len(), 7, "a radiator, four pipes and two bends");
        assert_eq!(PointRole::Radiator.class(), "IfcSpaceHeater");
        // in IFC: each part with its ports, connected, in a system for the supply and one for the
        // return that both hold the radiator
        let ifc = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "heating.ifc").unwrap();
        let ifc = String::from_utf8(ifc).unwrap();
        let count = |what: &str| ifc.lines().filter(|line| line.contains(what)).count();
        assert_eq!([count("=IFCDISTRIBUTIONPORT("), count("=IFCRELNESTS("), count("=IFCRELCONNECTSPORTS(")], [14, 7, 6]);
        assert!(ifc.contains(",.NOTDEFINED.,.PIPE.,.HEATING.)"), "{ifc}");
        let of = |line: &str| line.split('=').next().unwrap().to_string();
        let heater = ifc.lines().find(|line| line.contains("=IFCSPACEHEATER(")).map(of).unwrap();
        for name in ["Heating supply", "Heating return"] {
            let system = ifc.lines().find(|line| line.contains("=IFCDISTRIBUTIONSYSTEM(") && line.contains(&format!("'{name}'"))).map(of).unwrap_or_else(|| panic!("{name} in {ifc}"));
            let group = ifc.lines().find(|line| line.contains("=IFCRELASSIGNSTOGROUP(") && line.ends_with(&format!(",$,{system});"))).unwrap();
            let members = group.split('(').nth(2).unwrap().split(')').next().unwrap();
            assert_eq!(members.split(',').count(), 4, "two pipes, a bend and the radiator: {group}");
            assert!(members.split(',').any(|m| m == heater), "{group}");
        }
    }

    #[test]
    fn runs_are_drawn_by_their_side_and_at_the_height_of_their_top_or_bottom() {
        use suite_modeller::placement::{LevelOn, LocationLine, PlaceField};
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
        app.place_message(PlaceMessage::Location(LocationLine::Exterior));
        app.place_message(PlaceMessage::LevelOn(LevelOn::Bottom));
        app.place_message(PlaceMessage::Field(PlaceField::Height, "2.5".into()));
        for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 8.0)] {
            click(&mut app, x, y);
        }
        let runs = |app: &App| -> Vec<(DVec3, DVec3)> {
            let model = &app.modeller.model;
            model.iter().filter_map(|e| match e.shape_in_project(&model.grid) { Shape::Linear(l) => Some((l.start, l.end)), _ => None }).collect()
        };
        let near = |a: DVec3, x: f64, y: f64, z: f64| assert!(a.distance(DVec3::new(x, y, z)) < 1e-6, "{a} for {x} {y} {z}");
        // 400 × 200, its right side on the line and its underside at 2.5
        let made = runs(&app);
        assert_eq!(made.len(), 2, "no riser between them");
        near(made[0].0, 0.0, 0.2, 2.6);
        near(made[0].1, 9.8, 0.2, 2.6);
        near(made[1].0, 9.8, 0.2, 2.6);
        near(made[1].1, 9.8, 8.0, 2.6);
        let fittings = |app: &App| app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => c.kind.meeting().map(bim_library::meeting::Meeting::english), _ => None }).collect::<Vec<_>>();
        assert_eq!(fittings(&app), ["Bend"]);
        // straight on in a smaller size: on the axis of the one before, with a transition
        app.place_message(PlaceMessage::Field(PlaceField::Width, "0.2".into()));
        app.place_message(PlaceMessage::Field(PlaceField::Depth, "0.1".into()));
        click(&mut app, 10.0, 16.0);
        let made = runs(&app);
        near(made[2].0, 9.8, 8.0, 2.6);
        near(made[2].1, 9.8, 16.0, 2.6);
        assert_eq!(fittings(&app), ["Bend", "Transition"]);
        // a new run that starts on another keeps to that point; one that starts free has its
        // own underside at the height
        app.modeller.points.clear();
        click(&mut app, 20.0, 0.0);
        click(&mut app, 20.0, 5.0);
        near(runs(&app)[3].0, 19.9, 0.0, 2.55);
        app.modeller.points.clear();
        click(&mut app, 9.8, 16.0);
        click(&mut app, 14.0, 16.0);
        near(runs(&app)[4].0, 9.8, 16.0, 2.6);
    }

    #[test]
    fn a_bend_has_the_radius_of_the_type_of_its_runs() {
        let mut app = modelling();
        // a type with a bend of its own radius
        let mut series = app.library.service_types_of(bim_library::service::Carrier::Pipe).next().unwrap().clone();
        series.id = "service.pipe.long".into();
        series.fittings.radius = 2.5;
        app.library.add_service_type(series).unwrap();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        let radii = |app: &App| -> Vec<f64> {
            app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(b), .. }) => Some(b.radius), _ => None }).collect()
        };
        for (x, y) in [(0.0, 0.0), (3.0, 0.0), (3.0, 3.0)] {
            click(&mut app, x, y);
        }
        assert_eq!(radii(&app), [1.0], "a pipe of no type has the kernel's own bend");
        app.modeller.points.clear();
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some("service.pipe.long".into()))));
        for (x, y) in [(0.0, 10.0), (3.0, 10.0), (3.0, 13.0)] {
            click(&mut app, x, y);
        }
        assert_eq!(radii(&app), [1.0, 2.5]);
    }

    #[test]
    fn a_smaller_duct_goes_on_with_its_top_in_line_when_its_type_reduces_eccentrically() {
        let mut app = modelling();
        let series = app.library.service_types_of(bim_library::service::Carrier::Duct).find(|t| t.fittings.transition == bim_library::service::TransitionStyle::Eccentric).unwrap().clone();
        let size = |height: f64| series.sizes.iter().find(|s| (s.height - height).abs() < 1e-6).unwrap().nominal.clone();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Duct), "Duct")));
        let _ = app.update(Message::Place(PlaceMessage::Kind(Some(series.id.clone()))));
        let _ = app.update(Message::Place(PlaceMessage::Size(size(0.3))));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        let _ = app.update(Message::Place(PlaceMessage::Size(size(0.2))));
        click(&mut app, 8.0, 0.0);
        // and round a corner in the same size
        click(&mut app, 8.0, 4.0);
        let runs: Vec<(f64, f64)> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&app.modeller.model.grid) {
            Shape::Linear(l) => Some((l.start.z, l.end.z)),
            _ => None,
        }).collect();
        assert_eq!(runs.len(), 3, "no riser of 50 mm between them");
        for (start, end) in &runs[1..] {
            assert!((start - runs[0].0 - 0.05).abs() < 1e-6 && (end - start).abs() < 1e-9, "{runs:?}");
        }
        let kinds: Vec<&ConnectionKind> = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => Some(&c.kind), _ => None }).collect();
        assert!(matches!(kinds[..], [ConnectionKind::Transition(bim_core::join::Transition { offset: Some(bim_core::join::Offset::Straight), .. }), ConnectionKind::Bend(_)]), "{kinds:?}");
    }

    #[test]
    fn runs_get_a_sleeve_or_an_opening_where_they_go_through_a_wall_in_one_step() {
        use suite_modeller::placement::PlaceField;
        use crate::app::kinds::modeller::element_props::ElementField;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 2.0, -4.0);
        click(&mut app, 2.0, 4.0);
        app.modeller.points.clear();
        app.set_model_tool(None);
        let wall = app.modeller.model.iter().next().unwrap().id;
        let mut runs = Vec::new();
        for (kind, y) in [(bim_core::LinearKind::Pipe, -2.0), (bim_core::LinearKind::Duct, 2.0)] {
            let _ = app.update(Message::LinearTool(kind, false));
            app.place_message(PlaceMessage::Field(PlaceField::Height, "1".into()));
            click(&mut app, 0.0, y);
            click(&mut app, 5.0, y);
            app.modeller.points.clear();
            app.set_model_tool(None);
            runs.push(app.modeller.model.iter().find(|e| e.linear_kind() == Some(kind)).unwrap().id);
        }
        let volume = |app: &App| -> f64 { app.modeller.model.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum() };
        let (whole, count) = (volume(&app), app.modeller.model.iter().count());
        app.select_modelled_all(&runs);
        let _ = app.update(Message::SleeveRuns);
        assert_eq!(app.modeller.refusal, None);
        let made = |app: &App| (app.modeller.model.cast_ins_of(wall).len(), app.modeller.model.iter().filter(|e| e.void_form().is_some()).count());
        assert_eq!((made(&app), app.modeller.model.iter().count()), ((1, 1), count + 2), "the pipe a sleeve, the duct an opening");
        assert_eq!(app.selected_modelled(), runs, "the runs stay selected");
        // the hole of the opening is that of the duct with a centimetre all round
        let opening = app.modeller.model.iter().find(|e| e.void_form().is_some()).unwrap();
        let Shape::Point(hole) = opening.shape_in_project(&app.modeller.model.grid) else { panic!("an opening") };
        let Shape::Linear(duct) = app.modeller.model.get(runs[1]).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!("a duct") };
        assert!((hole.at.z + hole.size.z / 2.0 - duct.start.z).abs() < 1e-3 && (hole.at.y - 2.0).abs() < 1e-3, "{hole:?} {duct:?}");
        assert!(volume(&app) < whole - 1e-3);
        // once is enough
        let _ = app.update(Message::SleeveRuns);
        assert_eq!((made(&app), app.modeller.refusal), ((1, 1), Some(bim_core::Refusal::HasRoom)));
        // a duct made larger gets an opening that fits in place of the one too tight for it
        let hole = |app: &App| match app.modeller.model.iter().find(|e| e.void_form().is_some()).unwrap().shape {
            Shape::Point(ref p) => p.size.x,
            _ => panic!("an opening"),
        };
        let was = hole(&app);
        app.select_modelled(runs[1]);
        let _ = app.update(Message::ElementField(ElementField::Width, "0.8".into()));
        let _ = app.update(Message::ElementFieldDone);
        let _ = app.update(Message::SleeveRuns);
        assert_eq!((made(&app), app.modeller.refusal), ((1, 1), None));
        assert!((hole(&app) - 0.82).abs() < 1e-3 && was < 0.8, "{was} {}", hole(&app));
        for _ in 0..2 {
            let _ = app.update(Message::Undo);
        }
        assert!((hole(&app) - was).abs() < 1e-9);
        let _ = app.update(Message::Undo);
        assert_eq!((made(&app), app.modeller.model.iter().count()), ((0, 0), count), "both are one step");
        assert!((volume(&app) - whole).abs() < 1e-9);
    }

    #[test]
    fn the_open_ends_of_a_run_are_capped_in_one_step() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 4.0, 0.0);
        app.modeller.points.clear();
        app.set_model_tool(None);
        let run = app.modeller.model.iter().next().unwrap().id;
        app.select_modelled(run);
        let caps = |app: &App| -> Vec<(String, Option<Service>)> {
            app.modeller.model.iter().filter(|e| matches!(&e.shape, Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(_), .. }))).map(|e| (e.name.clone(), e.service)).collect()
        };
        assert!(app.selected_open_runs());
        let _ = app.update(Message::CapOpenEnds);
        assert_eq!(caps(&app), [("Cap 1".to_string(), Some(Service::ColdWater)), ("Cap 2".to_string(), Some(Service::ColdWater))]);
        assert!(app.modeller.model.open_service_ends(run).is_empty() && !app.selected_open_runs());
        assert_eq!(app.selected_modelled(), [run], "the run stays selected");
        // a cap says what it is and takes a type of the library, on the end it is on
        let cap = app.modeller.model.iter().find(|e| e.name == "Cap 1").unwrap().id;
        app.select_modelled(cap);
        let pane = app.element_properties(crate::theme::ThemeKind::Light.palette(), openaec_ui::Language::Dutch).expect("the definition");
        assert!(iced_test::simulator(pane).find("Lengte (mm)").is_ok());
        let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::FittingLength, "0,05".into()));
        let kind = |app: &App| match &app.modeller.model.get(cap).unwrap().shape { Shape::Connection(c) => c.kind, _ => panic!("a connection") };
        let ConnectionKind::Cap(typed) = kind(&app) else { panic!("a cap") };
        assert_eq!(typed.length, 0.05);
        let _ = app.update(Message::JoinType("services.cap.pipe".into()));
        assert_eq!(kind(&app), ConnectionKind::Cap(bim_core::join::Cap { length: 0.02, ..typed }));
        for _ in 0..3 {
            let _ = app.update(Message::Undo);
        }
        assert!(caps(&app).is_empty(), "both caps are one step");
    }

    #[test]
    fn a_riser_through_several_levels_gets_a_branch_on_each_and_what_is_of_no_system_is_listed_apart() {
        use suite_modeller::placement::PlaceField;
        use bim_core::Service;
        use openaec_ui::Language::English;
        use suite_modeller::explorer::ExplorerMessage;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
        // nine metres up from one point, with both clicks on it
        app.place_message(PlaceMessage::Field(PlaceField::Height, "0".into()));
        app.place_message(PlaceMessage::Field(PlaceField::Offset, "9".into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 0.0, 0.0);
        app.place_message(PlaceMessage::Field(PlaceField::Offset, "0".into()));
        // a branch on two storeys, and a run on from its top
        for height in ["3", "6", "9"] {
            app.modeller.points.clear();
            app.place_message(PlaceMessage::Field(PlaceField::Height, height.into()));
            click(&mut app, 0.0, 0.0);
            click(&mut app, 4.0, 0.0);
        }
        let grid = app.modeller.model.grid;
        let runs: Vec<LinearDef> = app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) { Shape::Linear(l) => Some(l), _ => None }).collect();
        let upright: Vec<&LinearDef> = runs.iter().filter(|l| (l.end - l.start).truncate().length() < 1e-6).collect();
        assert_eq!((runs.len(), upright.len()), (4, 1), "the riser stays one, and no branch needs another: {runs:?}");
        assert!((upright[0].end.z - upright[0].start.z - 9.0).abs() < 1e-9);
        let kinds: Vec<_> = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Connection(c) => Some(c.kind), _ => None }).collect();
        assert_eq!(kinds.iter().filter(|k| matches!(k, ConnectionKind::Tee(_))).count(), 2, "{kinds:?}");
        assert_eq!(kinds.iter().filter(|k| matches!(k, ConnectionKind::Bend(_))).count(), 1, "{kinds:?}");
        assert_eq!(app.modeller.systems.len(), 1, "all of it is one system");
        assert_eq!(app.modeller.refusal, None);
        // one pipe elsewhere, of nothing: the tree has it apart from the systems, and picks it
        app.modeller.points.clear();
        app.place_message(PlaceMessage::Service(None));
        click(&mut app, 0.0, 20.0);
        click(&mut app, 4.0, 20.0);
        app.set_model_tool(None);
        let _ = app.update(Message::Explorer(ExplorerMessage::Toggle("systems".into())));
        let rows = app.explorer_rows(English);
        let row = rows.iter().find(|r| r.label == "Of no system").expect("a row of its own");
        assert_eq!(row.beside, "1");
        let _ = app.update(Message::Explorer(row.on_click.clone()));
        let picked = app.selected_modelled();
        assert!(picked.len() == 1 && app.modeller.model.get(picked[0]).unwrap().service.is_none());
    }

    #[test]
    fn a_run_takes_the_service_it_starts_on_and_a_network_changes_service_as_one() {
        use bim_core::Service;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 6.0, 0.0);
        app.modeller.points.clear();
        // with no service in the strip the next one, from the end of the first, is of the first's
        app.place_message(PlaceMessage::Service(None));
        click(&mut app, 6.0, 0.0);
        click(&mut app, 6.0, 5.0);
        app.modeller.points.clear();
        // one that starts on nothing is of none, and one of another service is not of this network
        click(&mut app, 0.0, 20.0);
        click(&mut app, 6.0, 20.0);
        app.modeller.points.clear();
        app.set_model_tool(None);
        let services = |app: &App| app.modeller.model.iter().map(|e| (e.class(), e.service)).collect::<Vec<_>>();
        let (pipe, bend) = ("IfcPipeSegment", "IfcPipeFitting");
        let cold = Some(Service::ColdWater);
        assert_eq!(services(&app), [(pipe, cold), (pipe, cold), (bend, cold), (pipe, None)]);
        app.keep_model_history();
        // the service picked for one of them: the network follows, its bend too, the loose one not
        let first = app.modeller.model.iter().next().unwrap().id;
        app.select_modelled(first);
        let _ = app.update(Message::NetworkService(Some(Service::HotWater)));
        let hot = Some(Service::HotWater);
        assert_eq!(services(&app), [(pipe, hot), (pipe, hot), (bend, hot), (pipe, None)]);
        assert_eq!(app.modeller.refusal, None);
        let _ = app.update(Message::Undo);
        assert_eq!(services(&app), [(pipe, cold), (pipe, cold), (bend, cold), (pipe, None)], "one step back");
        // the tree lists them by what they are
        assert_eq!(app.component_counts(), [(pipe, 3), (bend, 1)]);
    }

    #[test]
    fn a_system_has_a_name_and_a_colour_and_a_run_gets_another_beside_it() {
        use bim_core::Service;
        use suite_modeller::element_props::ElementField as F;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        app.place_message(PlaceMessage::Service(Some(Service::ColdWater)));
        for (x, y) in [(0.0, 0.0), (6.0, 0.0), (6.0, 5.0)] {
            click(&mut app, x, y);
        }
        app.set_model_tool(None);
        let runs = |app: &App| app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Linear(_))).map(|e| e.id).collect::<Vec<_>>();
        let first = runs(&app)[0];
        assert_eq!(app.modeller.systems.len(), 1);
        app.keep_model_history();
        app.select_modelled(first);
        // typed in the pane: the tree, the colour in 3D and the IFC follow
        for typed in 1..="Cold west".len() {
            let _ = app.update(Message::ElementField(F::SystemName, "Cold west"[..typed].into()));
        }
        let _ = app.update(Message::ElementFieldDone);
        let _ = app.update(Message::ElementField(F::SystemColour, "#ff0080".into()));
        let _ = app.update(Message::ElementFieldDone);
        assert_eq!(app.system_label(0, openaec_ui::Language::Dutch), "Cold west");
        let colours = |app: &App| app.model.as_ref().unwrap().layers.iter().filter(|l| l.name.contains("IfcPipe")).map(|l| l.colors.as_ref().and_then(|c| c.first()).map_or_else(|| l.color.map(|c| (c * 255.0).round() as u8), |c| [c[0], c[1], c[2]])).collect::<Vec<_>>();
        assert!(colours(&app).iter().all(|c| *c == [255, 0, 128]) && !colours(&app).is_empty(), "{:?}", colours(&app));
        let ifc = String::from_utf8(crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "water.ifc").unwrap()).unwrap();
        assert!(ifc.lines().any(|line| line.contains("=IFCDISTRIBUTIONSYSTEM(") && line.contains("'Cold west'")));
        let _ = app.update(Message::Undo);
        assert!(colours(&app).iter().all(|c| *c != [255, 0, 128]), "the colour is one step");
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.named_systems().is_empty(), "the name typed is one step");
        let _ = app.update(Message::Redo);
        // one beside it, 200 mm to its left, with a bend of its own and of the same service
        app.select_modelled(first);
        let _ = app.update(Message::ElementField(F::Beside, "200".into()));
        let _ = app.update(Message::RunBeside);
        assert_eq!(app.modeller.refusal, None);
        assert_eq!(app.component_counts(), [("IfcPipeSegment", 4), ("IfcPipeFitting", 2)]);
        let made = app.selected_modelled()[0];
        let grid = app.modeller.model.grid;
        let Shape::Linear(l) = app.modeller.model.get(made).unwrap().shape_in_project(&grid) else { panic!("a run") };
        assert!((l.start.y - 0.2).abs() < 1e-6 && (l.end.x - 5.8).abs() < 1e-6, "{l:?}");
        assert_eq!(app.modeller.model.get(made).unwrap().service, Some(Service::ColdWater));
        // the bend of the first is made of straight pieces, in one step
        let bend = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if c.primary == first || c.secondary == first)).unwrap().id;
        let make = |app: &App| match &app.modeller.model.get(bend).unwrap().shape { Shape::Connection(c) => match c.kind { ConnectionKind::Bend(b) => b, _ => panic!("a bend") }, _ => panic!("a join") };
        app.select_modelled(bend);
        let round = make(&app);
        let _ = app.update(Message::JoinKind(ConnectionKind::Bend(bim_core::join::Bend { make: bim_core::join::BendMake::Segments, ..round })));
        assert_eq!((make(&app).make, app.modeller.refusal), (bim_core::join::BendMake::Segments, None));
        let _ = app.update(Message::Undo);
        assert_eq!(make(&app), round);
        // it is a system of its own: the name stays with the first
        assert_eq!(app.modeller.systems.len(), 2);
        assert!(app.modeller.model.named_system_of(first).is_some() && app.modeller.model.named_system_of(made).is_none());
        let _ = app.update(Message::Undo);
        assert_eq!(runs(&app).len(), 2, "all of it is one step");
    }

    #[test]
    fn a_connection_is_given_to_every_meeting_alike_in_one_step() {
        use bim_core::join::FinPlate;
        let mut app = modelling();
        let member = |a: DVec3, b: DVec3, size: f64| Shape::Linear(bim_core::LinearDef { start: a, end: b, profile: bim_core::ProfileDef::Rectangle { width: size, height: size }, roll: 0.0, role: bim_core::LinearRole::Member });
        // a girder with three equal beams on its side, a heavier one, and one at a slant
        let girder = app.add_element("Beam", None, member(DVec3::ZERO, DVec3::new(20.0, 0.0, 0.0), 0.4)).unwrap();
        let mut on = |x: f64, to: f64, size: f64| {
            let beam = app.add_element("Beam", None, member(DVec3::new(x, 0.0, 0.0), DVec3::new(to, 4.0, 0.0), size)).unwrap();
            let joined = app.modeller.model.connections_of(beam).next().map(|e| e.id);
            joined.unwrap_or_else(|| app.add_element("Connection", None, Shape::Connection(bim_core::ConnectionDef::new(ConnectionKind::Butt, girder, beam))).unwrap())
        };
        let joints = [on(2.0, 2.0, 0.3), on(6.0, 6.0, 0.3), on(10.0, 10.0, 0.3), on(14.0, 14.0, 0.35), on(16.0, 18.0, 0.3)];
        let _ = app.update(Message::Escape);
        app.select_modelled(joints[0]);
        let plate = ConnectionKind::FinPlate(FinPlate::default());
        let _ = app.update(Message::JoinKind(plate));
        assert_eq!(app.modeller.refusal, None);
        let kinds = |app: &App| joints.map(|id| match &app.modeller.model.get(id).unwrap().shape { Shape::Connection(c) => c.kind == plate, _ => false });
        assert_eq!(kinds(&app), [true, false, false, false, false]);
        let _ = app.update(Message::JoinAlike);
        assert_eq!(kinds(&app), [true, true, true, false, false], "only those of the same members at the same angle");
        assert_eq!(app.selected_modelled(), [joints[0]]);
        let _ = app.update(Message::Undo);
        assert_eq!(kinds(&app), [true, false, false, false, false]);
    }

    #[test]
    fn two_runs_beside_each_other_are_joined_by_one_fitting() {
        use bim_core::join::{Offset, Transition};
        let mut app = modelling();
        let pipe = |a: DVec3, b: DVec3| Shape::Linear(bim_core::LinearDef { start: a, end: b, profile: bim_core::ProfileDef::Circle { diameter: 0.1 }, roll: 0.0, role: bim_core::LinearRole::Pipe });
        let a = app.add_element("Pipe", None, pipe(DVec3::ZERO, DVec3::new(3.0, 0.0, 0.0))).unwrap();
        let b = app.add_element("Pipe", None, pipe(DVec3::new(3.4, 0.5, 0.0), DVec3::new(6.0, 0.5, 0.0))).unwrap();
        let _ = app.update(Message::Escape);
        app.select_modelled_group(&[a, b]);
        let _ = app.update(Message::OffsetRuns);
        assert_eq!(app.modeller.refusal, None);
        let made = |app: &App| app.modeller.model.iter().find_map(|e| match &e.shape { Shape::Connection(c) => match c.kind { ConnectionKind::Transition(t) => Some((e.id, t)), _ => None }, _ => None });
        let (joint, round) = made(&app).expect("one fitting");
        assert_eq!((round.offset, app.selected_modelled()), (Some(Offset::Round), vec![joint]));
        // straight instead, in the pane, in one step
        let _ = app.update(Message::JoinKind(ConnectionKind::Transition(Transition { offset: Some(Offset::Straight), ..round })));
        assert_eq!(made(&app).unwrap().1.offset, Some(Offset::Straight));
        let _ = app.update(Message::Undo);
        assert_eq!(made(&app).unwrap().1.offset, Some(Offset::Round));
        let _ = app.update(Message::Undo);
        assert!(made(&app).is_none(), "the fitting is one step");
        // two that cross have no such fitting
        let c = app.add_element("Pipe", None, pipe(DVec3::new(0.0, 5.0, 0.0), DVec3::new(0.0, 9.0, 0.0))).unwrap();
        app.select_modelled_group(&[a, c]);
        let _ = app.update(Message::OffsetRuns);
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotInLine));
    }

    #[test]
    fn the_inside_bottom_of_a_pipe_is_typed_and_takes_the_run_along() {
        use suite_modeller::element_props::ElementField as F;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        app.place_message(PlaceMessage::Service(Some(bim_core::Service::Waste)));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        app.set_model_tool(None);
        let id = app.modeller.model.iter().next().unwrap().id;
        app.select_modelled(id);
        let line = |app: &App| match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) { Shape::Linear(l) => l, _ => unreachable!() };
        let before = line(&app);
        let bim_core::ProfileDef::Catalogue { shape: bim_library::ProfileShape::Chs { d, t }, .. } = before.profile else { panic!("{:?}", before.profile) };
        app.type_element_field(F::Invert, "-0.8".into());
        app.finish_element_field();
        let after = line(&app);
        assert!((after.start.z - (-0.8 + d / 2.0 - t)).abs() < 1e-9, "{after:?}");
        assert!(((after.end.z - after.start.z) - (before.end.z - before.start.z)).abs() < 1e-9, "its fall is kept");
        let e = app.defined().unwrap().clone();
        assert_eq!(app.element_field_text(&e, F::Invert), "-0.800");
    }

    #[test]
    fn a_waste_pipe_falls_as_it_runs_and_the_next_goes_on_from_where_it_ended() {
        use suite_modeller::placement::PlaceField;
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Pipe), "Pipe")));
        app.place_message(PlaceMessage::Service(Some(Service::Waste)));
        app.place_message(PlaceMessage::Field(PlaceField::Height, "1".into()));
        // typed as 1:50 or as 50
        app.place_message(PlaceMessage::Field(PlaceField::Sill, "1:50".into()));
        click(&mut app, 0.0, 0.0);
        click(&mut app, 5.0, 0.0);
        click(&mut app, 5.0, 10.0);
        let ends: Vec<(f64, f64)> = app.modeller.model.iter().filter_map(|e| if let Shape::Linear(l) = &e.shape { Some((l.start.z, l.end.z)) } else { None }).collect();
        assert_eq!(ends.len(), 2);
        assert!((ends[0].0 - 1.0).abs() < 1e-9 && (ends[0].1 - 0.9).abs() < 1e-9, "{ends:?}");
        assert!((ends[1].0 - 0.9).abs() < 1e-9 && (ends[1].1 - 0.7).abs() < 1e-9, "{ends:?}");
        assert_eq!(app.modeller.model.iter().filter(|e| e.class() == "IfcPipeFitting").count(), 1, "a bend where it turns");
        // its fall shows in its properties and is typed there: 1:100 keeps the high end
        app.set_model_tool(None);
        let first = app.modeller.model.iter().next().unwrap().id;
        app.select_modelled(first);
        let e = app.defined().unwrap().clone();
        assert_eq!(app.element_field_text(&e, suite_modeller::element_props::ElementField::Fall), "50");
        app.type_element_field(suite_modeller::element_props::ElementField::Fall, "100".into());
        app.finish_element_field();
        let Shape::Linear(l) = &app.modeller.model.get(first).unwrap().shape else { panic!() };
        assert!((l.start.z - 1.0).abs() < 1e-9 && (l.end.z - 0.95).abs() < 1e-9);
        let next = app.modeller.model.iter().find_map(|e| match &e.shape {
            Shape::Linear(axis) if e.id != first => Some(axis), _ => None,
        }).unwrap();
        assert!(l.end.distance(next.start) < 1e-9);
        assert_eq!(app.modeller.model.connections_of(first).count(), 1);
    }
}

pub mod snaps_more2 {
    #![allow(dead_code)]
    use suite_modeller::*;
    use super::modeller_lib::*;
    use suite_modeller::snaps::*;
    use crate::app::App;



    use glam::DVec3;

    #[test]
    fn with_ortho_on_a_wall_runs_straight_from_its_last_point_whatever_the_click_lands_on() {
        let mut app = modelling();
        // a wall to snap to: its end off the line of the next one
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, -40.0, -30.0);
        click(&mut app, 60.0, -30.0);
        app.set_model_tool(None);
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        let (w, h) = (800.0, 600.0);
        let at = |app: &App, p: DVec3| {
            let (x, y) = app.on_screen(p, w, h).unwrap();
            app.snapped(p, x, y, w, h)
        };
        // 15 degrees off: still along x, not only within a few degrees of it
        assert_eq!(at(&app, DVec3::new(5.0, 1.34, 0.0)), DVec3::new(5.0, 0.0, 0.0));
        // nearer upright: along y
        assert_eq!(at(&app, DVec3::new(1.2, 4.0, 0.0)), DVec3::new(0.0, 4.0, 0.0));
        // the end of the other wall, taken across onto the axis: its x, along x from the start
        let end = at(&app, DVec3::new(60.02, -29.98, 0.0));
        assert_eq!(end, DVec3::new(60.0, 0.0, 0.0), "the end's x along the first axis");
        // Ortho off: any angle; Polar on: the diagonals too, so not held to x or y
        app.modeller.snaps.toggle(Snap::Ortho);
        assert_eq!(at(&app, DVec3::new(5.0, 1.34, 0.0)), DVec3::new(5.0, 1.34, 0.0));
        app.modeller.snaps.toggle(Snap::Ortho);
        app.modeller.snaps.toggle(Snap::Polar);
        assert_eq!(at(&app, DVec3::new(5.0, 1.34, 0.0)), DVec3::new(5.0, 1.34, 0.0));
    }

    #[test]
    fn a_click_lands_on_the_middle_of_a_wall_and_on_its_line_unless_switched_off() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, -20.0, 0.0);
        click(&mut app, 20.0, 0.0);
        app.set_model_tool(None);
        let (w, h) = (800.0, 600.0);
        let at = |app: &App, p: DVec3| {
            let (x, y) = app.on_screen(p, w, h).unwrap();
            app.snapped(p, x, y, w, h)
        };
        // near the middle: the middle; near the line elsewhere: on the line, and on whole
        // centimetres along it as a free click is
        assert_eq!(at(&app, DVec3::new(0.03, 0.04, 0.0)), DVec3::new(0.0, 0.0, 0.0));
        let on = at(&app, DVec3::new(10.513, 0.04, 0.0));
        assert!((on - DVec3::new(10.51, 0.0, 0.0)).length() < 1e-9, "{on}");
        // switched off, the click is where it is, in whole centimetres; and not even those (the
        // grid's off too: the wall's middle is on the origin, which the grid snaps to)
        app.modeller.snaps.toggle(Snap::Middle);
        app.modeller.snaps.toggle(Snap::Line);
        app.modeller.snaps.toggle(Snap::Grid);
        assert_eq!(at(&app, DVec3::new(0.03, 0.04, 0.0)), DVec3::new(0.03, 0.04, 0.0));
        assert_eq!(at(&app, DVec3::new(10.513, 0.044, 0.0)), DVec3::new(10.51, 0.04, 0.0));
        app.modeller.snaps.toggle(Snap::Round);
        assert_eq!(at(&app, DVec3::new(10.513, 0.044, 0.0)), DVec3::new(10.513, 0.044, 0.0));
        // the ends go with their own switch
        assert_eq!(at(&app, DVec3::new(20.02, 0.03, 0.0)), DVec3::new(20.0, 0.0, 0.0));
        app.modeller.snaps.toggle(Snap::End);
        assert_eq!(at(&app, DVec3::new(20.02, 0.03, 0.0)), DVec3::new(20.02, 0.03, 0.0));
        app.modeller.snaps.toggle(Snap::Intersection);
        app.modeller.snaps.toggle(Snap::Perpendicular);
        app.modeller.snaps.toggle(Snap::Center);
        app.modeller.snaps.toggle(Snap::Tangent);
        assert!(Snap::ALL.iter().filter(|s| app.modeller.snaps.is(**s)).count() == 1);
        // the cursor's point carries the mark of its snap: the grid, with all snaps on again
        app.modeller.snaps = Snaps::default();
        app.add_grid_line(glam::DVec2::new(5.0, -3.0), glam::DVec2::new(5.0, 9.0)).unwrap();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        let hover = |app: &mut App, p: DVec3| {
            let (x, y) = app.on_screen(p, w, h).unwrap();
            app.model_hover(x, y, w, h);
            (app.modeller.cursor.unwrap(), app.modeller.snap_mark)
        };
        assert_eq!(hover(&mut app, DVec3::new(5.02, 9.03, 0.0)), (DVec3::new(5.0, 9.0, 0.0), Some(Snap::Grid)));
        assert_eq!(hover(&mut app, DVec3::new(-20.02, 0.03, 0.0)), (DVec3::new(-20.0, 0.0, 0.0), Some(Snap::End)));
        assert_eq!(hover(&mut app, DVec3::new(0.02, 0.03, 0.0)), (DVec3::new(0.0, 0.0, 0.0), Some(Snap::Middle)));
        assert_eq!(hover(&mut app, DVec3::new(-10.513, 0.04, 0.0)).1, Some(Snap::Line));
        assert_eq!(hover(&mut app, DVec3::new(-10.513, 7.0, 0.0)).1, None);
    }

    #[test]
    fn a_click_lands_where_two_lines_cross_and_on_the_foot_of_a_perpendicular_from_the_last_point() {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, -20.0, 0.0);
        click(&mut app, 20.0, 0.0);
        app.set_model_tool(None);
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 3.0, -20.0);
        click(&mut app, 3.0, 30.0);
        app.set_model_tool(None);
        let (w, h) = (800.0, 600.0);
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        let hover = |app: &mut App, p: DVec3| {
            let (x, y) = app.on_screen(p, w, h).unwrap();
            app.model_hover(x, y, w, h);
            (app.modeller.cursor.unwrap(), app.modeller.snap_mark)
        };
        // the walls cross at (3, 0), away from their ends and their middles
        assert_eq!(hover(&mut app, DVec3::new(3.02, 0.03, 0.0)), (DVec3::new(3.0, 0.0, 0.0), Some(Snap::Intersection)));
        // switched off, it is a point on a line
        app.modeller.snaps.toggle(Snap::Intersection);
        assert_eq!(hover(&mut app, DVec3::new(3.02, 0.03, 0.0)).1, Some(Snap::Line));
        app.modeller.snaps.toggle(Snap::Intersection);
        // a first point at (8, 6): the foot of the perpendicular to the first wall is (8, 0)
        click(&mut app, 8.0, 6.0);
        assert_eq!(hover(&mut app, DVec3::new(8.03, 0.04, 0.0)), (DVec3::new(8.0, 0.0, 0.0), Some(Snap::Perpendicular)));
        app.modeller.snaps.toggle(Snap::Perpendicular);
        assert_eq!(hover(&mut app, DVec3::new(8.03, 0.04, 0.0)).1, Some(Snap::Line));
        // both have a name and a tip for their switches
        assert!(Snap::ALL.contains(&Snap::Intersection) && Snap::ALL.contains(&Snap::Perpendicular));
        assert_eq!(Snap::Perpendicular.label(openaec_ui::Language::Dutch), "Haaks");
    }
}

pub mod tops_more2 {
    #![allow(dead_code)]
    use suite_modeller::*;
    use super::modeller_lib::*;
    use crate::app::{App};
    use bim_core::element::PlanarForm;
    use bim_core::{ElementId, PlanarDef, Shape, Top};


    use suite_modeller::transform::TransformKind;

    use bim_core::{LinearDef, ProfileDef};

    use glam::{DVec2, DVec3};

    /// A modelling app with Level 0 at 0 m and Level 1 at 3 m: their paths.
    pub fn two_levels() -> (App, String, String) {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let _ = app.document.add_level("Level 1", 3.0);
        let paths: Vec<String> = app.document.levels().iter().map(|l| l.path.clone()).collect();
        (app, paths[0].clone(), paths[1].clone())
    }

    pub fn wall(app: &mut App, level: &str, height: f64) -> ElementId {
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height };
        app.add_element("Wall", Some(level.to_string()), Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap()
    }

    /// A wall's base and height.
    pub fn stands(app: &App, id: ElementId) -> (f64, f64) {
        match app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) => (base, height),
            other => panic!("{other:?}"),
        }
    }

    pub fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn a_wall_moved_keeps_its_top() {
        let (mut app, ground, first) = two_levels();
        let w = wall(&mut app, &ground, 2.0);
        app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
        app.select_modelled(w);
        app.begin_transform(TransformKind::Move);
        click(&mut app, 0.0, 0.0);
        click(&mut app, 0.0, 2.0);
        assert_eq!(app.modeller.model.get(w).unwrap().top, Some(Top { level: first, offset: 0.0 }));
    }

    #[test]
    fn a_wall_reaches_its_top_level_and_follows_it() {
        let (mut app, ground, first) = two_levels();
        let w = wall(&mut app, &ground, 2.0);
        app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
        assert!(close(stands(&app, w), (0.0, 3.0)), "{:?}", stands(&app, w));
        app.set_level(&first, "Level 1", 3.4).unwrap();
        assert!(close(stands(&app, w), (0.0, 3.4)), "{:?}", stands(&app, w));
        app.set_level(&ground, "Level 0", 0.2).unwrap();
        assert!(close(stands(&app, w), (0.2, 3.2)), "{:?}", stands(&app, w));
    }

    #[test]
    fn a_top_offset_and_a_column() {
        let (mut app, ground, first) = two_levels();
        let w = wall(&mut app, &ground, 2.0);
        app.set_top(w, Some(Top { level: first.clone(), offset: -0.3 })).unwrap();
        assert!(close(stands(&app, w), (0.0, 2.7)));
        let column = Shape::Linear(LinearDef { start: DVec3::new(6.0, 0.0, 0.0), end: DVec3::new(6.0, 0.0, 2.5), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
        let c = app.add_element("Column", Some(ground.clone()), column).unwrap();
        app.set_top(c, Some(Top { level: first, offset: 0.0 })).unwrap();
        let Shape::Linear(l) = app.modeller.model.get(c).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.end.z - 3.0).abs() < 1e-9 && l.start.z == 0.0, "{l:?}");
    }

    #[test]
    fn a_level_moved_below_a_base_is_refused() {
        let (mut app, ground, first) = two_levels();
        let w = wall(&mut app, &ground, 2.0);
        app.set_top(w, Some(Top { level: first.clone(), offset: 0.0 })).unwrap();
        assert!(app.set_level(&first, "Level 1", -1.0).is_err());
        assert_eq!(app.document.level(&first).unwrap().elevation, 3.0);
        assert!(close(stands(&app, w), (0.0, 3.0)));
    }
}

pub mod select_t1 {
    #![allow(dead_code)]
    use crate::app::ext::*;
    use super::modeller_lib::{click, modelling};
    use suite_modeller::ModelTool;
    use suite_modeller::transform::TransformKind;
    use crate::app::{App, Message};
    use bim_core::element::PlanarForm;
    use bim_core::{PlanarDef, Shape};
    use glam::DVec2;

    fn wall_shape(a: (f64, f64), b: (f64, f64)) -> Shape {
        let form = PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 };
        Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    fn walls(app: &App) -> usize {
        app.modeller.model.iter().filter(|e| e.class() == "IfcWall").count()
    }

    #[test]
    fn select_is_on_when_no_tool_is_and_the_command_switches_tools_off() {
        let mut app = modelling();
        assert!(app.selecting());
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        assert!(!app.selecting());
        let _ = app.update(Message::SelectTool);
        assert!(app.selecting() && app.modeller.tool.is_none());
        let _ = app.update(Message::GridTool);
        assert!(!app.selecting());
        let _ = app.update(Message::SelectTool);
        assert!(app.selecting());
        // the tools that draw on a view as well
        let _ = app.update(Message::DrawTool(Some(crate::app::marks::DrawKind::Line)));
        assert!(!app.selecting());
        let _ = app.update(Message::SelectTool);
        assert!(app.selecting() && app.draw_tool.is_none());
        let _ = app.update(Message::DrawTool(Some(crate::app::marks::DrawKind::Line)));
        app.modeller.in_modeller = true;
        assert!(app.right_click_ends_command() && app.draw_tool.is_none());
    }

    #[test]
    fn esc_drops_the_step_then_the_tool_then_the_selection() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 0.0);
        let _ = app.update(Message::Escape);
        assert!(app.modeller.points.is_empty() && app.modeller.tool.is_some(), "the point goes first");
        let _ = app.update(Message::Escape);
        assert!(app.selecting(), "then the tool");
        let wall = app.add_element("Wall", None, wall_shape((0.0, 0.0), (4.0, 0.0))).unwrap();
        app.select_modelled(wall);
        // a tool on with a selection: Esc goes to Select and keeps the selection
        let _ = app.update(Message::GridTool);
        let _ = app.update(Message::Escape);
        assert!(app.selecting() && app.selected_modelled() == vec![wall]);
        let _ = app.update(Message::Escape);
        assert!(app.selected_modelled().is_empty(), "then the selection");
    }

    #[test]
    fn tools_end_as_the_reference_modeller_ends_them() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        // Move: back to Select after its last click
        let wall = app.add_element("Wall", None, wall_shape((0.0, 0.0), (4.0, 0.0))).unwrap();
        app.select_modelled(wall);
        app.begin_transform(TransformKind::Move);
        click(&mut app, 0.0, 0.0);
        click(&mut app, 0.0, 2.0);
        assert!(app.selecting(), "Move ends in Select");
        // Wall: chains until Esc
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        click(&mut app, 0.0, 5.0);
        click(&mut app, 4.0, 5.0);
        click(&mut app, 4.0, 9.0);
        assert_eq!(walls(&app), 3);
        assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall), "the Wall tool stays on");
        // Door: stays on for the next
        app.set_model_tool(Some((ModelTool::Door, "Door")));
        click(&mut app, 2.0, 5.05);
        assert_eq!(app.modeller.tool.map(|t| t.0), Some(ModelTool::Door));
    }

    #[test]
    fn the_status_line_names_select_and_its_key() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let line = app.select_hint(openaec_ui::Language::English).unwrap_or_default();
        app.modeller.in_modeller = false;
        assert!(app.select_hint(openaec_ui::Language::English).is_none(), "not in the Viewer");
        assert!(line.contains("Select (S)"), "{line}");
    }
}

pub mod select_t2 {
    #![allow(dead_code)]
    use crate::app::ext::*;
    use super::modeller_lib::modelling;
    use crate::app::{App, Message};
    use crate::viewport::Navigate;
    use bim_core::element::PlanarForm;
    use bim_core::{PlanarDef, Shape};
    use glam::{DVec2, DVec3};

    /// The modelling app with two walls 4 m long, on y = 0 and on y = 6, in the Modeller.
    fn modelling_with_two_walls() -> App {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        for y in [0.0, 6.0] {
            let form = PlanarForm::Wall { start: DVec2::new(0.0, y), end: DVec2::new(4.0, y), base: 0.0, height: 3.0 };
            app.add_element("Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        }
        app
    }

    fn screen(app: &App, x: f64, y: f64) -> (f32, f32) {
        app.on_screen(DVec3::new(x, y, 0.0), 1000.0, 800.0).unwrap()
    }

    /// A box dragged from `a` to `b` on screen, adding to the selection or not.
    fn boxed(app: &mut App, a: (f32, f32), b: (f32, f32), add: bool) {
        let _ = app.update(Message::Navigate(Navigate::Box { x0: a.0, y0: a.1, x1: b.0, y1: b.1, width: 1000.0, height: 800.0, done: true, add }));
    }

    #[test]
    fn a_box_replaces_the_selection_and_shift_adds() {
        let mut app = modelling_with_two_walls();
        let (a, b) = (screen(&app, -1.0, -1.0), screen(&app, 5.0, 1.0));
        boxed(&mut app, a, b, false);
        assert_eq!(app.selected_modelled().len(), 1);
        let (c, d) = (screen(&app, -1.0, 5.0), screen(&app, 5.0, 7.0));
        boxed(&mut app, c, d, false);
        assert_eq!(app.selected_modelled().len(), 1, "replaced");
        boxed(&mut app, a, b, true);
        assert_eq!(app.selected_modelled().len(), 2, "Shift adds");
    }

    #[test]
    fn a_partial_drag_crosses_in_both_directions_in_3d() {
        let mut app = modelling_with_two_walls();
        let (a, b) = (screen(&app, 1.0, -0.5), screen(&app, 2.0, 0.5));
        boxed(&mut app, a, b, false);
        assert_eq!(app.selected_modelled().len(), 1);
        boxed(&mut app, b, a, false);
        assert_eq!(app.selected_modelled().len(), 1);
    }

    #[test]
    fn left_drags_select_in_3d_with_and_without_a_tool() {
        let mut app = modelling_with_two_walls();
        assert!(app.drag_selects());
        app.set_model_tool(Some((suite_modeller::ModelTool::Wall, "Wall")));
        assert!(app.drag_selects());
        app.select_tool();
        app.modeller.in_modeller = false;
        assert!(!app.drag_selects(), "the Viewer orbits");
    }
}

pub mod select_t3 {
    #![allow(dead_code)]
    use crate::app::ext::*;
    use super::modeller_lib::modelling;
    use openaec_ui::Language;

    #[test]
    fn the_gestures_line_of_the_modeller_says_a_drag_draws_a_box() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let line = app.modeller_gestures(Language::English).unwrap();
        assert!(line.contains("crossing selection") && !line.contains("walk") && !line.contains("left drag: orbit"), "{line}");
        app.set_model_tool(Some((suite_modeller::ModelTool::Wall, "Wall")));
        assert_eq!(app.modeller_gestures(Language::English), Some(line));
        app.select_tool();
        app.modeller.in_modeller = false;
        assert!(app.modeller_gestures(Language::English).is_none());
    }
}

pub mod key_level_t {
    #![allow(dead_code)]
    use crate::app::ext::*;
    use super::modeller_lib::modelling;
    use crate::app::Message;

    #[test]
    fn page_up_and_down_step_through_the_levels() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let _ = app.document.add_level("Level 1", 3.0);
        app.step_level(true);
        assert_eq!(app.work_plane().0, 3.0);
        app.step_level(true);
        assert_eq!(app.work_plane().0, 3.0, "no level above the highest");
        app.step_level(false);
        app.step_level(false);
        assert_eq!(app.work_plane().0, 0.0, "none below the lowest");
        // the keys do the same, and the status line names the level
        let _ = app.update(Message::ModelKey(suite_modeller::keys::ModelKey::LevelUp, openaec_ui::Language::English));
        assert_eq!(app.work_plane().0, 3.0);
        assert!(app.select_hint(openaec_ui::Language::English).unwrap_or_default().contains("Level 1"));
    }

    #[test]
    fn with_a_floor_plan_shown_the_levels_floor_plan_opens() {
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let _ = app.document.add_level("Level 1", 3.0);
        let ground = app.document.levels()[0].path.clone();
        app.new_plan(&ground);
        app.step_level(true);
        let shown = app.active_plan.clone().and_then(|p| app.document.plan(&p).map(|p| p.level.clone()));
        assert_eq!(shown, Some(app.document.levels()[1].path.clone()), "Level 1's plan, made for it");
        assert_eq!(app.work_plane().0, 3.0);
    }
}

pub mod lib_more3 {
    #![allow(dead_code)]
    use suite_modeller::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use bim_core::element::PlanarForm;
    use bim_core::{Element, PlanarDef, Shape};
    use glam::{DVec2, Vec3};
    use std::sync::Arc;




    /// An app with a new model, seen from the top, the viewport 1000 × 800 with the origin in
    /// its middle and 10 px per metre.
    pub fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        // ortho framing: half height = distance · tan(fov / 2) = 40 m for 400 px
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app
    }

    #[test]
    fn a_new_model_has_a_level_and_shows_the_viewport() {
        let app = modelling();
        assert!(app.model.is_some());
        assert_eq!(app.document.levels().len(), 1);
        assert_eq!(app.work_plane().0, 0.0);
    }

    #[test]
    fn tab_on_a_framed_wall_opens_its_sketch_and_a_rectangle_in_it_is_a_framed_opening() {
        use suite_modeller::sketch::{Segment, SketchError};
        let mut app = App::default();
        let generic = bim_core::SystemDef { grid: None, start: glam::DVec2::new(2.0, 1.0), end: glam::DVec2::new(6.8, 1.0), base: 0.0, height: 2.7, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
        let s = generic.typed_from(&app.library, "system.timber-frame-140").unwrap();
        let grid = app.modeller.model.grid;
        let id = app.modeller.model.add(Element::in_project(&grid, "Frame", None, Shape::System(s))).unwrap();
        app.show_modelled();
        let whole = app.modeller.model.evaluate(id).unwrap().len();
        assert!(app.sketchable(id));
        app.open_sketch(id);
        // its outline in its own face: four lines, upright from its base at its start
        let sketch = app.modeller.sketch.clone().unwrap();
        assert_eq!(sketch.segments.len(), 4);
        let face = sketch.face.unwrap();
        assert_eq!((face.origin, face.along), (glam::DVec3::new(2.0, 1.0, 0.0), glam::DVec3::X));
        // a window drawn in it, 1.2 by 1.2 at 1.2 along and 0.9 up
        let p = glam::DVec2::new;
        let rectangle = |a: glam::DVec2, b: glam::DVec2| [Segment::line(a, p(b.x, a.y)), Segment::line(p(b.x, a.y), b), Segment::line(b, p(a.x, b.y)), Segment::line(p(a.x, b.y), a)];
        app.modeller.sketch.as_mut().unwrap().segments.extend(rectangle(p(1.2, 0.9), p(2.4, 2.1)));
        app.finish_sketch();
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let Shape::System(made) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
        let mm = |v: f64| (v * 1000.0).round() as i64;
        assert_eq!(made.openings.iter().map(|o| (mm(o.along), mm(o.sill), mm(o.width), mm(o.height))).collect::<Vec<_>>(), [(1200, 900, 1200, 1200)]);
        assert!(made.outline.is_empty());
        // framed: a header, a sill, trimmers and king studs more than the studs it took out
        assert!(app.modeller.model.evaluate(id).unwrap().len() > whole);

        // again: the window is there as four lines; a corner off the top at the end
        app.open_sketch(id);
        let sketch = app.modeller.sketch.as_mut().unwrap();
        assert_eq!(sketch.segments.len(), 8);
        sketch.segments.splice(0..4, [Segment::line(p(0.0, 0.0), p(4.8, 0.0)), Segment::line(p(4.8, 0.0), p(4.8, 1.8)), Segment::line(p(4.8, 1.8), p(3.9, 2.7)), Segment::line(p(3.9, 2.7), p(0.0, 2.7)), Segment::line(p(0.0, 2.7), p(0.0, 0.0))]);
        app.finish_sketch();
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let Shape::System(made) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
        assert_eq!((made.outline.len(), made.openings.len(), made.height), (5, 1, 2.7));
        // as high as ever at its start, and under the cut at its end
        let highest = |from: f64, to: f64| app.modeller.model.evaluate(id).unwrap().iter().flat_map(|part| part.solid.positions.clone()).filter(|q| q.x - 2.0 >= from && q.x - 2.0 <= to).map(|q| q.z).fold(0.0, f64::max);
        assert!(highest(0.0, 1.0) > 2.69 && highest(4.6, 4.8) < 2.0 && highest(4.6, 4.8) > 1.7, "{} {}", highest(0.0, 1.0), highest(4.6, 4.8));

        // an opening that is not a rectangle is told, and the sketch stays open
        app.open_sketch(id);
        app.modeller.sketch.as_mut().unwrap().segments.extend([Segment::line(p(0.3, 0.3), p(0.9, 0.3)), Segment::line(p(0.9, 0.3), p(0.6, 0.9)), Segment::line(p(0.6, 0.9), p(0.3, 0.3))]);
        app.finish_sketch();
        assert_eq!(app.modeller.sketch.as_ref().unwrap().error, Some(SketchError::OpeningNotSquare));
    }

    #[test]
    fn a_gable_is_drawn_in_the_sketch_of_a_framed_wall_with_points_in_metres() {
        use crate::app::kinds::modeller::sketch::SketchTool;
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let generic = bim_core::SystemDef { grid: None, start: glam::DVec2::new(2.0, 1.0), end: glam::DVec2::new(2.0, 7.0), base: 3.0, height: 4.2, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
        let s = generic.typed_from(&app.library, "system.timber-frame-140").unwrap();
        let grid = app.modeller.model.grid;
        let id = app.modeller.model.add(Element::in_project(&grid, "Gable", None, Shape::System(s))).unwrap();
        app.show_modelled();
        app.open_sketch(id);
        // the slopes of the roof across the wall, from 1.2 up its sides to the ridge
        app.sketch_set_tool(SketchTool::Line);
        for (x, y) in [(0.0, 1.2), (3.0, 4.2), (6.0, 1.2)] {
            app.place_model_point(x, y, None, None).unwrap();
        }
        // and what stands out above them cut off
        app.sketch_set_tool(SketchTool::Trim);
        for (x, y) in [(0.0, 2.5), (1.0, 4.2), (5.0, 4.2), (6.0, 2.5)] {
            app.place_model_point(x, y, None, None).unwrap();
        }
        assert!(app.place_model_point(3.0, 2.0, None, None).is_err(), "no line lies there");
        // with no tool a line is selected
        app.sketch_set_tool(SketchTool::Pick);
        let picked = app.place_model_point(3.0, 0.0, None, None).unwrap();
        assert_eq!((&picked["sketch_lines"], &picked["selected_lines"]), (&serde_json::json!(5), &serde_json::json!(1)));
        assert_eq!(picked["point"], serde_json::json!([2.0, 4.0, 3.0]));
        app.finish_sketch();
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let Shape::System(made) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
        let mm = |q: &glam::DVec2| ((q.x * 1000.0).round() as i64, (q.y * 1000.0).round() as i64);
        let corners: std::collections::BTreeSet<_> = made.outline.iter().map(mm).collect();
        assert_eq!(corners, [(0, 0), (6000, 0), (6000, 1200), (3000, 4200), (0, 1200)].into_iter().collect());
    }

    #[test]
    fn an_opening_sketched_in_brickwork_goes_to_the_courses_and_gets_a_lintel() {
        use suite_modeller::sketch::Segment;
        let mut app = App::default();
        let generic = bim_core::SystemDef { grid: None, start: glam::DVec2::new(2.0, 1.0), end: glam::DVec2::new(6.4, 1.0), base: 0.0, height: 2.5, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
        let s = generic.typed_from(&app.library, "system.masonry-waal-stretcher").unwrap();
        let grid = app.modeller.model.grid;
        let id = app.modeller.model.add(Element::in_project(&grid, "Wall", None, Shape::System(s))).unwrap();
        app.show_modelled();
        assert!(app.sketchable(id));
        app.open_sketch(id);
        // a window drawn from 0.92 to 2.13 up: its sill goes to course 15, its head to course 34
        let p = glam::DVec2::new;
        let (a, b) = (p(1.5, 0.92), p(2.5, 2.13));
        app.modeller.sketch.as_mut().unwrap().segments.extend([Segment::line(a, p(b.x, a.y)), Segment::line(p(b.x, a.y), b), Segment::line(b, p(a.x, b.y)), Segment::line(p(a.x, b.y), a)]);
        app.finish_sketch();
        assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let Shape::System(made) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
        let o = made.openings[0];
        assert!((o.sill - 15.0 * 0.0625).abs() < 1e-9 && (o.sill + o.height - 34.0 * 0.0625).abs() < 1e-9, "{o:?}");
        let parts = app.modeller.model.evaluate(id).unwrap();
        assert_eq!(parts.iter().filter(|p| p.class == "IfcBeam").count(), 1);
        // no brick thinner than a whole one less its joints
        let thin = parts.iter().filter(|p| p.class == "IfcPlate").filter(|p| {
            let (lo, hi) = p.solid.bounds();
            hi.z - lo.z < 0.05
        }).count();
        assert_eq!(thin, 0);
    }

    #[test]
    fn a_timber_frame_is_exported_as_an_assembly_for_every_prefab_unit() {
        // 7.2 m of timber frame: three units of 2400
        let mut app = App::default();
        let generic = bim_core::SystemDef { grid: None, start: glam::DVec2::new(2.0, 1.0), end: glam::DVec2::new(9.2, 1.0), base: 0.0, height: 2.7, spacing: glam::DVec2::new(1.5, 1.5), member: glam::DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
        let s = generic.typed_from(&app.library, "system.timber-frame-140").unwrap();
        let grid = app.modeller.model.grid;
        let id = app.modeller.model.add(Element::in_project(&grid, "Frame", None, Shape::System(s))).unwrap();
        app.show_modelled();
        let scene = app.model.clone().unwrap();
        let units = &scene.project.assemblies;
        assert_eq!(units.iter().map(|a| (a.element, a.number, a.of, a.mark.as_str())).collect::<Vec<_>>(), [(id.0, 1, 3, "Frame 1-1"), (id.0, 2, 3, "Frame 1-2"), (id.0, 3, 3, "Frame 1-3")]);
        // together they are the element's triangles, one after the other
        let (li, &(_, first, count)) = scene.layers.iter().enumerate().find_map(|(li, l)| l.elements.iter().find(|e| e.0 == id.0).map(|e| (li, e))).unwrap();
        assert!(units.iter().all(|a| a.layer == li && a.count > 0));
        assert_eq!((units[0].first, units[1].first, units[2].first + units[2].count), (first, units[0].first + units[0].count, first + count));
        assert!(scene.element_props(id.0).iter().any(|(k, v)| k == "Assemblies" && v == "Frame 1-1, Frame 1-2, Frame 1-3"));

        // IFCX: the frame without a mesh, its three assemblies under it with theirs
        let bytes = crate::export::to_bytes(&scene, &app.document, "frame.ifcx").expect("IFCX");
        let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let nodes = file["data"].as_array().unwrap();
        let class = |n: &serde_json::Value| n["attributes"]["bsi::ifc::class"]["code"].as_str().unwrap_or_default().to_string();
        let frame = nodes.iter().find(|n| class(n) == "IfcWall").unwrap();
        assert!(frame["attributes"].get("usd::usdgeom::mesh").is_none() && frame["attributes"].get("openaec::obs::modelElement").is_some());
        let children: Vec<&str> = frame["children"].as_object().unwrap().values().filter_map(|v| v.as_str()).collect();
        let made: Vec<&serde_json::Value> = nodes.iter().filter(|n| class(n) == "IfcElementAssembly").collect();
        assert_eq!(made.len(), 3);
        for n in &made {
            assert!(children.contains(&n["path"].as_str().unwrap()));
            assert!(!n["attributes"]["usd::usdgeom::mesh"]["points"].as_array().unwrap().is_empty());
            assert_eq!(n["attributes"]["bsi::ifc::prop::Length"], 2.4);
        }
        // read back: the one frame, to be edited as before
        let source = crate::loaders::Source::Bytes { name: "frame.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        assert_eq!(back.modeller.model.iter().count(), 1);

        // IFC: the wall without a shape, three assemblies made in the workshop, part of it
        let ifc = String::from_utf8(crate::export::to_bytes(&scene, &app.document, "frame.ifc").expect("IFC")).unwrap();
        let wall = ifc.lines().find(|l| l.contains("=IFCWALL(")).unwrap();
        assert!(wall.contains(".STANDARD."), "{wall}");
        assert!(wall.contains(",$,'1',"), "no shape: {wall}");
        let made: Vec<&str> = ifc.lines().filter(|l| l.contains("=IFCELEMENTASSEMBLY(")).collect();
        assert_eq!(made.len(), 3);
        assert!(made.iter().all(|l| l.contains(".FACTORY.") && l.contains("'Frame 1-")), "{made:?}");
        let number = |l: &str| l.split('=').next().unwrap().to_string();
        let parts = format!("{},({},{},{}))", number(wall), number(made[0]), number(made[1]), number(made[2]));
        assert!(ifc.lines().any(|l| l.contains("=IFCRELAGGREGATES(") && l.ends_with(&format!("{parts};"))), "{parts}");
        // in the storey: the wall, not its assemblies
        let contained = ifc.lines().find(|l| l.contains("=IFCRELCONTAINEDINSPATIALSTRUCTURE(")).unwrap();
        assert!(contained.contains(&number(wall)) && !contained.contains(&number(made[0])), "{contained}");
    }

    #[test]
    fn an_ifcx_file_keeps_the_definitions_and_gives_editable_elements_back() {
        let mut app = App::default();
        app.add_demo_building();
        let written: Vec<Element> = app.modeller.model.iter().cloned().collect();
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document, "house.ifcx").expect("IFCX");
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains("openaec::obs::modelElement") && text.contains("IfcCurtainWall") && text.contains("IfcWall"));
        assert!(!text.contains(crate::export::ifcx::DEFINITION), "the definition is an attribute, not a property");
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        let read: Vec<Element> = back.modeller.model.iter().cloned().collect();
        assert_eq!(read, written, "every definition comes back exactly");
        // shown once: from the definitions, not also as the file's meshes
        let shown = back.model.as_ref().unwrap();
        let walls = shown.layers.iter().filter(|l| l.name.ends_with("IfcWall")).map(|l| l.elements.len()).sum::<usize>();
        assert_eq!(walls, 3);
        // and editable: a new wall gets the next id
        back.set_model_tool(Some((ModelTool::Wall, "Wall")));
        let id = back.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, 10.0), end: DVec2::new(4.0, 10.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        assert!(id.0 > written.iter().map(|e| e.id.0).max().unwrap());
    }

    /// A wall of a level made in the app still belongs to that level after the project is saved
    /// and opened again.
    #[test]
    fn a_wall_keeps_its_level_when_the_project_is_opened_again() {
        let mut app = modelling();
        let _ = app.document.add_level("Level 1", 3.0);
        let level = app.document.levels().iter().find(|l| l.name == "Level 1").unwrap().path.clone();
        let wall = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 3.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let id = app.add_element("Wall", Some(level), wall).unwrap();
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document, "house.ifcx").expect("IFCX");
        let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
        let loaded = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        let names: Vec<&str> = back.document.levels().iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Level 0", "Level 1"]);
        let kept = back.modeller.model.get(id).and_then(|e| e.level.clone()).expect("the wall names a level");
        let of = back.document.level(&kept).map(|l| l.name.as_str());
        assert_eq!(of, Some("Level 1"), "the wall's level is one of the project's");
    }
}

pub mod take_over_more3 {
    #![allow(dead_code)]
    use suite_modeller::take_over::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use crate::model::Model;
    use crate::selection::Pickable;
    use std::sync::Arc;





    use glam::Vec3;

    use iced::Color;


    /// The app with the house open, seen from the top (10 px per metre, the origin in the middle
    /// of 1000 × 800), in the Modeller.
    fn opened() -> App {
        let mut app = App::default();
        app.set_model(house());
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app.modeller.in_modeller = true;
        app
    }

    fn select(app: &mut App, id: u64) {
        app.click(Some(Pickable::Element(id)), false);
    }

    /// A file with a concrete beam (21) along x, a column (22) and a floor (23).
    fn frame() -> Arc<Model> {
        let with = |mut layer: crate::model::Layer, props: &str| {
            let id = layer.elements[0].0;
            layer.name = "Structure".into();
            layer.props = vec![(id, props.into())];
            layer
        };
        let layers = vec![
            with(boxed(21, [0.0, 5.0, 2.5], [6.0, 5.3, 3.0]), r#"{"IfcType":"IfcBeam","type":"Concrete beam 300x500"}"#),
            with(boxed(22, [10.0, 0.0, 0.0], [10.4, 0.4, 3.0]), r#"{"IfcType":"IfcColumn","type":"Column 400x400"}"#),
            with(boxed(23, [0.0, 0.0, -0.2], [6.0, 4.0, 0.0]), r#"{"IfcType":"IfcSlab","type":"Floor 200"}"#),
        ];
        let mut model = Model::new(std::path::PathBuf::from("C:/work/frame.ifc"), "IFC", layers);
        model.project.levels = vec![("Level 0".into(), 0.0)];
        Arc::new(model)
    }

    #[test]
    fn a_wall_of_the_file_has_grips_in_the_modeller_only_on_the_middle_of_its_mesh() {
        let mut app = opened();
        app.modeller.in_modeller = false;
        select(&mut app, 7);
        assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "not in the Viewer");
        app.modeller.in_modeller = true;
        let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
        // the location line is the outer face: the axis lies on the mesh's middle, 0.15 m in
        assert_eq!(grips.points, vec![Vec3::new(0.0, 0.15, 0.0), Vec3::new(6.0, 0.15, 0.0), Vec3::new(3.0, 0.15, 0.0)]);
        select(&mut app, 8);
        assert!(app.grip_overlay(Color::BLACK, Color::WHITE).is_none(), "a wall without a definition stays a mesh");
    }
}

pub mod element_props_more3 {
    #![allow(dead_code)]
    use suite_modeller::element_props::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use bim_core::element::PlanarForm;
    use bim_core::{Opening, PlanarDef, ProfileDef, Shape};


    use suite_modeller::ModelTool;

    use bim_core::{ElementId, LinearDef, PointDef};

    use glam::{DVec2, DVec3};

    /// A new model with a 5 m wall, selected.
    fn wall_selected() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }))
            .unwrap();
        app.set_model_tool(None);
        app.select_modelled(ElementId(1));
        app
    }

    fn wall(app: &App) -> PlanarDef {
        let Shape::Planar(p) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        p
    }

    fn wall_selected_def() -> PlanarDef {
        wall(&wall_selected())
    }

    /// A new model with a timber frame 7.2 m long with a window in it, selected.
    fn frame_selected() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
        let generic = bim_core::SystemDef { start: DVec2::ZERO, end: DVec2::new(7.2, 0.0), base: 0.0, height: 2.7, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: vec![window], breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let frame = generic.typed_from(&bim_library::Library::starter(), "system.timber-frame-140").unwrap();
        app.add_element("Frame", None, Shape::System(frame)).unwrap();
        app.select_modelled(ElementId(1));
        app
    }

    fn frame(app: &App) -> bim_core::SystemDef {
        let Shape::System(s) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        s
    }

    #[test]
    fn a_member_shows_its_ends_and_its_length() {
        let mut app = App::default();
        app.new_model("Level 0");
        let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 1.0, 2.8), end: DVec3::new(3.0, 5.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
        let id = app.add_element("Beam", None, beam).unwrap();
        app.select_modelled(id);
        let rows = app.member_rows(app.defined().unwrap(), openaec_ui::Language::English);
        assert_eq!(rows, [("Start".to_string(), "0.000; 1.000; 2.800".to_string()), ("End".to_string(), "3.000; 5.000; 2.800".to_string()), ("Length".to_string(), "5.000 m".to_string())]);
        // a wall has none
        let wall = wall_selected();
        assert!(wall.member_rows(wall.defined().unwrap(), openaec_ui::Language::English).is_empty());
    }

    #[test]
    fn every_value_a_shape_shows_can_be_set_back() {
        use ElementField as F;
        let shapes = [
            Shape::Point(PointDef { at: DVec3::new(1.0, 2.0, 0.5), rotation: 0.3, size: DVec3::ONE, opening: None, mirrored: false, role: Default::default() }),
            Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(4.0, 0.0, 0.0), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.1, role: Default::default() }),
            Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(4.0, 0.0, 0.0), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0, role: Default::default() }),
            wall_selected().modeller.model.get(ElementId(1)).unwrap().shape.clone(),
        ];
        for shape in shapes {
            for f in [F::Height, F::Thickness, F::Base, F::Width, F::Depth, F::Diameter, F::Turn, F::SpacingAlong, F::SpacingUp, F::Fall] {
                if let Some(v) = value(&shape, f) {
                    let back = with_value(&shape, f, v).unwrap();
                    assert!((value(&back, f).unwrap() - v).abs() < 1e-12, "{f:?}");
                }
            }
        }
    }

    #[test]
    fn a_rectangle_sketched_in_a_floor_of_slabs_is_an_opening_trimmed_as_its_type_says() {
        use suite_modeller::sketch::{Segment, SketchError};
        for (of, trimmed) in [("system.hollow-core-200", true), ("system.wide-slab-200", false)] {
            let mut app = App::default();
            app.new_model("Level 0");
            let generic = bim_core::SystemDef { grid: None, start: DVec2::ZERO, end: DVec2::new(4.8, 0.0), base: 3.0, height: 6.0, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0 };
            let floor = generic.laid(app.library.system_type(of).unwrap()).unwrap();
            let id = app.add_element("Floor", None, Shape::System(floor)).unwrap();
            let volume = |app: &App| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
            let whole = volume(&app);
            // a stair hole of 1.0 by 2.4 drawn in its sketch
            app.open_sketch(id);
            let p = DVec2::new;
            let rectangle = |a: DVec2, b: DVec2| [Segment::line(a, p(b.x, a.y)), Segment::line(p(b.x, a.y), b), Segment::line(b, p(a.x, b.y)), Segment::line(p(a.x, b.y), a)];
            app.modeller.sketch.as_mut().unwrap().segments.extend(rectangle(p(1.5, 2.0), p(2.5, 4.4)));
            app.finish_sketch();
            assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none(), "{of}: {:?}", app.modeller.refusal);
            let Shape::System(s) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!("a system") };
            assert_eq!(s.openings.len(), 1, "{of}");
            let o = s.openings[0];
            assert!((o.along - 1.5).abs() < 1e-6 && (o.sill - 2.0).abs() < 1e-6 && (o.width - 1.0).abs() < 1e-6 && (o.height - 2.4).abs() < 1e-6, "{of}: {o:?}");
            assert!(volume(&app) < whole - 0.5 * 1.0 * 2.4 * 0.05, "{of}");
            // hollow-core slabs hang in steel trimmers beside it; a wide-slab floor is cut
            assert_eq!(app.modeller.model.evaluate(id).unwrap().iter().any(|p| p.material.as_deref() == Some("steel")), trimmed, "{of}");
            // opened again it is there as four lines more, and removed it is gone
            app.open_sketch(id);
            assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(), 8, "{of}");
            app.modeller.sketch.as_mut().unwrap().segments.truncate(4);
            app.finish_sketch();
            assert!((volume(&app) - whole).abs() < 1e-6, "{of}");
            // a loop askew is told
            app.open_sketch(id);
            app.modeller.sketch.as_mut().unwrap().segments.extend([Segment::line(p(1.0, 1.0), p(2.0, 1.0)), Segment::line(p(2.0, 1.0), p(1.5, 2.0)), Segment::line(p(1.5, 2.0), p(1.0, 1.0))]);
            app.finish_sketch();
            assert_eq!(app.modeller.sketch.as_ref().unwrap().error, Some(SketchError::OpeningNotAlong), "{of}");
        }
    }
}

pub mod type_follow_more3 {
    #![allow(dead_code)]
    use suite_modeller::type_follow::*;
    use crate::app::ext::*;
    use crate::app::App;
    use bim_core::{BuildUpDef, ElementId, LinearDef, ProfileDef, Shape};


    use bim_core::element::PlanarForm;

    use bim_core::{PlanarDef};


    use glam::{DVec2, DVec3};

    fn wall(app: &App, x: f64, build_up: &str) -> Shape {
        let form = PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 };
        Shape::Planar(PlanarDef { form, thickness: 0.1, openings: Vec::new(), build_up: None }.with_build_up(BuildUpDef::from_library(&app.library, build_up)))
    }

    fn column(app: &App, x: f64, id: &str) -> Shape {
        let profile = linear_profile(&app.library, id).expect("a linear type of the library");
        Shape::Linear(LinearDef { start: DVec3::new(x, 10.0, 0.0), end: DVec3::new(x, 10.0, 3.0), profile, roll: 0.0, role: Default::default() })
    }

    fn thickness(app: &App, id: ElementId) -> f64 {
        match &app.modeller.model.get(id).unwrap().shape {
            Shape::Planar(p) => p.total_thickness(),
            _ => panic!("no wall"),
        }
    }

    fn profile(app: &App, id: ElementId) -> ProfileDef {
        match &app.modeller.model.get(id).unwrap().shape {
            Shape::Linear(l) => l.profile.clone(),
            _ => panic!("no column"),
        }
    }

    /// An app with a project of its own to model in.
    fn project() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app
    }

    #[test]
    fn a_layered_wall_is_cut_layer_by_layer_each_with_its_materials_hatch() {
        let mut app = project();
        let a = app.add_element("Wall", None, wall(&app, 0.0, "wall.cavity-pir-360")).unwrap();
        let shown = app.modeller.shown.and_then(|id| app.models.iter().find(|e| e.model.id == id)).expect("the model shows").model.clone();
        // a plan at 1 m: the brick, the insulation and the sand-lime brick are each a face (the
        // cavity is no solid), and each is hatched as its material
        let mut cut = crate::drawing::cut_at(&shown, crate::drawing::Shown::all(), 1.0);
        let of_wall: Vec<&crate::drawing::Fill> = cut.fills.iter().filter(|f| f.element == Some(a.0)).collect();
        assert_eq!(of_wall.len(), 3, "a face per solid layer");
        let material = |fill: &crate::drawing::Fill| shown.project.part_materials[fill.part.expect("a part") as usize].name.clone();
        let mut names: Vec<String> = of_wall.iter().map(|f| material(f)).collect();
        names.sort();
        assert_eq!(names, ["PIR insulation", "brickwork", "sand-lime brick"]);
        let pattern = |name: &str| crate::hatching::fill_pattern(&shown, of_wall.iter().find(|f| material(f) == name).unwrap(), bim_library::DrawingStandard::Nen47);
        // brickwork: the pairs of lines of its sign; PIR: the crossed lines of insulation in its own colour
        assert_eq!((pattern("brickwork").grids.len(), pattern("PIR insulation").grids.len(), pattern("PIR insulation").fill), (2, 2, Some([245, 235, 195])));
        assert_ne!(pattern("brickwork"), pattern("sand-lime brick"));
        // hatched, every face has lines
        crate::hatching::hatch(&mut cut, &shown, bim_library::DrawingStandard::Nen47, 50.0);
        assert!(cut.fills.iter().filter(|f| f.element == Some(a.0)).all(|f| !f.rows.is_empty() && f.look.is_some()));
        // a wall of one material is one face, as before
        let concrete = app.library.buildups.iter().find(|b| b.layers.len() == 1 && b.layers[0].material == "concrete" && b.role == bim_library::Role::Wall).unwrap().id.clone();
        let b = app.add_element("Wall", None, wall(&app, 5.0, &concrete)).unwrap();
        let shown = app.modeller.shown.and_then(|id| app.models.iter().find(|e| e.model.id == id)).unwrap().model.clone();
        let cut = crate::drawing::cut_at(&shown, crate::drawing::Shown::all(), 1.0);
        assert_eq!(cut.fills.iter().filter(|f| f.element == Some(b.0)).map(|f| f.part).collect::<Vec<_>>(), [None]);
    }
}

pub mod structure_more3 {
    #![allow(dead_code)]
    use crate::app::ext::*;
    use crate::document::{Align, Note, NOTE_HEIGHT};
    use bim_core::{LinearDef, Model, Shape};


    use bim_core::{Element, ProfileDef, TileGrid};

    use glam::DVec3;

    fn model() -> Model {
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        let mut add = |name: &str, grade: Option<&str>, start: DVec3, end: DVec3, profile: ProfileDef| {
            let mut e = Element::in_project(&grid, name, Some("ground".into()), Shape::Linear(LinearDef { start, end, profile, roll: 0.0, role: Default::default() }));
            e.grade = grade.map(str::to_string);
            model.add(e).unwrap()
        };
        let pile = |x: f64, y: f64| (DVec3::new(x, y, -18.93), DVec3::new(x, y, -0.93));
        let round = || ProfileDef::Circle { diameter: 0.3 };
        // two rows of piles, given out of order
        for (x, y) in [(6.0, 0.0), (0.0, 5.0), (0.0, 0.0), (6.0, 5.02)] {
            let (a, b) = pile(x, y);
            add("Pile", Some("C35/45"), a, b, round());
        }
        // a foundation beam over the lower row, its top 430 under the level, drawn from right to left
        add("Beam", Some("C30/37"), DVec3::new(6.0, 0.0, -0.68), DVec3::new(0.0, 0.0, -0.68), ProfileDef::Rectangle { width: 0.4, height: 0.5 });
        // a beam running up the sheet and a column standing on the level
        add("Beam", None, DVec3::new(3.0, 0.0, 2.6), DVec3::new(3.0, 5.0, 2.6), ProfileDef::Rectangle { width: 0.2, height: 0.4 });
        add("Column", Some("S355"), DVec3::new(3.0, 2.0, 0.0), DVec3::new(3.0, 2.0, 3.0), ProfileDef::steel("HEA 200").unwrap());
        model
    }

    #[test]
    fn grouped_pile_legend_migrates_changes_members_and_reopens() {
        use crate::app::App;
        use crate::document::{PlanKind, PlanView};
        use crate::loaders::{load_with, Progress, Source};
        use serde_json::json;
        use std::sync::Arc;

        let mut app = App::default();
        app.new_model("Ground");
        let level = app.document.levels()[0].path.clone();
        let view = app.document.add_plan_of(&level, PlanKind::Structural, "Legenda").unwrap();
        let sheet = app.document.add_sheet("Fundering");
        app.document.place_plan(&sheet, &view).unwrap();
        let grid = app.modeller.model.grid;
        let pile = |x| Element::in_project(&grid, "T1 object", Some(level.clone()), Shape::Linear(LinearDef { role: Default::default(),
            start: DVec3::new(x, 0.0, 0.5), end: DVec3::new(x, 0.0, 4.5),
            profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0,
        }));
        let a = app.modeller.model.add(pile(2.0)).unwrap();
        let b = app.modeller.model.add(pile(8.0)).unwrap();
        app.document.set_plan_tags(|p| {
            p.crop = Some(([1000.0, 990.0], [1010.0, 1000.0]));
            p.presentation = json!({"origin":[0,0], "legend":{"source":"openaec::element","symbolSource":"pile profile",
                "elementIds":[b.0,a.0], "rows":[{"type":"T1","count":2}]}});
            p.layers.insert("IfcColumn".into(), false);
            p.lines.push([[0.0, 0.0], [10.0, 0.0]]);
            for (i, text) in ["Legenda", "Type", "Symbool", "Schacht [mm]", "Aantal", "Lengte [m]", "Punt [m NAP]", "Kop [m NAP]",
                "T1", "300 × 300", "2", "4,00", "+0,50", "+4,50", "Paalnummers 01 t/m 02. Toelichting"].into_iter().enumerate() {
                p.notes.push(Note { rule: None, at: [1000.0, 1000.0-i as f64*0.4], text: text.into(), size: NOTE_HEIGHT, angle: 0.0,
                    align: Align::Left, level: false, face: Default::default(), ty: None });
            }
            (vec![], vec![])
        });
        app.show_modelled();
        let counts = |p: &PlanView| p.presentation["legend"]["rows"].as_array().unwrap().iter()
            .map(|r| (r["type"].as_str().unwrap().to_owned(), r["count"].as_u64().unwrap())).collect::<std::collections::BTreeMap<_,_>>();
        let p = app.document.plan(&view).unwrap();
        assert_eq!(counts(p)["T1"], 2);
        assert_eq!(p.layers["IfcPile"], false);
        assert!(p.lines.is_empty());
        assert_eq!(p.notes.len(), 1);
        assert_eq!(p.notes[0].text, "Toelichting");
        assert_eq!(app.modeller.model.get(b).unwrap().pile_number(), Some(1));
        assert_eq!(app.modeller.model.get(a).unwrap().pile_number(), Some(2));

        let mut changed = app.modeller.model.get(a).unwrap().clone();
        let Shape::Linear(l) = &mut changed.shape else { unreachable!() };
        l.profile = ProfileDef::Catalogue { designation: "Rond".into(), shape: bim_library::ProfileShape::Circle { diameter: 0.4 } };
        app.modeller.model.replace(changed.clone()).unwrap();
        app.show_modelled();
        let p = app.document.plan(&view).unwrap();
        assert_eq!((counts(p)["T1"], counts(p)["Rond"]), (1, 1));
        assert!(p.tags.iter().any(|n| n.text == "Ø400"));
        assert!(p.tags.iter().any(|n| n.text == "+4,50"));
        let new = app.modeller.model.add(changed).unwrap();
        app.show_modelled();
        assert_eq!(counts(app.document.plan(&view).unwrap())["Rond"], 2);
        app.modeller.model.remove(b);
        app.show_modelled();
        let p = app.document.plan(&view).unwrap();
        assert_eq!(counts(p).into_values().collect::<Vec<_>>(), vec![2]);
        let (lo, hi) = p.crop.unwrap();
        assert_eq!((lo[0], hi[1]), (1000.0, 1000.0));
        for n in p.notes.iter().chain(&p.tags) { assert!(n.at[0] >= lo[0] && n.at[0] <= hi[0] && n.at[1] >= lo[1] && n.at[1] <= hi[1]); }
        let encoded = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "piles.ifcx").unwrap();
        let source = Source::Bytes { name: "piles.ifcx".into(), data: Arc::new(encoded) };
        let mut back = App::default();
        back.set_model(Arc::new(load_with(&source, &Progress::default()).unwrap()));
        let restored = back.document.plan(&view).unwrap();
        assert_eq!(restored.presentation, p.presentation);
        assert_eq!(restored.tags, p.tags);
        assert_eq!(restored.symbols, p.symbols);
        assert_eq!(restored.notes, p.notes);
        assert_eq!(back.document.sheet(&sheet).unwrap().views[0].plan, view);
        assert_eq!(back.modeller.model.get(new).unwrap().pile_number(), Some(3));
    }

    #[test]
    fn pile_legend_groups_free_profiles_independently_of_object_names_and_fits_every_row() {
        use crate::app::App;
        let mut app = App::default();
        app.new_model("Ground");
        let level = app.document.levels()[0].path.clone();
        let grid = app.modeller.model.grid;
        for (i, length) in [2.0, 2.0, 3.0, 4.0, 5.0].into_iter().enumerate() {
            let mut pile = Element::in_project(&grid, format!("Paal {i}"), Some(level.clone()), Shape::Linear(LinearDef { role: Default::default(),
                start: DVec3::new(i as f64, 0.0, -length), end: DVec3::new(i as f64, 0.0, 0.0),
                profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0,
            }));
            pile.kind_data.pile_mut().number = Some(0);
            app.modeller.model.add(pile).unwrap();
        }
        app.show_modelled();
        let path = app.add_pile_legend(&level, "Legenda").unwrap();
        let plan = app.document.plan(&path).unwrap();
        let rows = plan.presentation["legend"]["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|r| r["type"] == "Ø300"));
        assert_eq!(rows[0]["count"], 2);
        let (lo, hi) = plan.crop.unwrap();
        for [x,y] in plan.symbols.iter().flatten() {
            assert!((lo[0]..=hi[0]).contains(x) && (lo[1]..=hi[1]).contains(y));
        }
    }

    #[test]
    fn a_pile_legend_counts_the_piles_by_length_and_a_pile_plan_leaves_the_columns_unnamed() {
        use crate::app::{App, Message};
        use crate::document::{PileLegendField, PlanKind};
        let mut app = App::default();
        app.new_model("Ground");
        let level = app.document.levels()[0].path.clone();
        let square = |side: f64| ProfileDef::Rectangle { width: side, height: side };
        // three of 350, of which two up to 8 m, and one of 450
        for (i, (side, length)) in [(0.35, 7.93), (0.35, 7.83), (0.35, 8.43), (0.45, 8.0)].into_iter().enumerate() {
            let x = i as f64 * 3.0;
            let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(x, 0.0, -0.5 - length), end: DVec3::new(x, 0.0, -0.5), profile: square(side), roll: 0.3 });
            let id = app.add_element("Pile", Some(level.clone()), shape).unwrap();
            let mut pile = app.modeller.model.get(id).unwrap().clone();
            pile.kind_data.pile_mut().number = Some(i as u64 + 1);
            app.modeller.model.insert(pile);
        }
        // on the piles a cap, on that a column
        for (side, from, to) in [(1.2, -0.5, 0.0), (0.4, 0.0, 3.0)] {
            let shape = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, from), end: DVec3::new(0.0, 0.0, to), profile: square(side), roll: 0.0 });
            app.add_element("Column", Some(level.clone()), shape).unwrap();
        }
        app.show_modelled();
        let plan = app.document.add_plan_of(&level, PlanKind::StructuralUp, "piles").unwrap();
        let path = app.add_pile_legend(&level, "Legend").unwrap();
        app.tag_plans();
        let said = |app: &App, path: &str| app.document.view_tags(path).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
        let names = said(&app, &plan);
        assert!(!names.iter().any(|t| t.contains("400")), "{names:?}");
        assert!(["01", "02", "03", "04"].iter().all(|n| names.iter().any(|t| t == n)), "{names:?}");
        let before = said(&app, &path);
        // (what was made above is a step of its own)
        app.keep_model_history();
        let _ = app.update(Message::PileLegendField(path.as_str().into(), PileLegendField::Layout, "lengths".into()));
        let table = said(&app, &path);
        // title, the head, a row for each size, the totals and what the lengths are
        let wanted = ["Paallegenda", "Paal [mm]", "Aantal", "8,00 m", "8,50 m", "350 × 350", "3", "2", "1", "450 × 450", "1", "1", "–", "Totaal", "4", "3", "1", "Paallengte naar boven afgerond op 0,5 m."];
        assert_eq!(table, wanted);
        let view = app.document.plan(&path).unwrap();
        let (lo, hi) = view.crop.unwrap();
        assert!(view.symbols.iter().flatten().all(|[x, y]| (lo[0]..=hi[0]).contains(x) && (lo[1]..=hi[1]).contains(y)));
        assert_eq!(view.symbol_fills.len(), 2, "the slender one is marked with two triangles, the thick one is left open");
        let _ = app.update(Message::Undo);
        assert_eq!(said(&app, &path), before, "one step back");
        // the plan names the piles alone when that is picked for it, and the cap again after a step back
        let _ = app.update(Message::OpenPlan(plan.as_str().into()));
        assert!(names.iter().any(|t| t.contains("1200")), "{names:?}");
        let _ = app.update(Message::ViewField(crate::app::common::view_props::ViewField::MemberNames, "piles".into()));
        let mut numbers = said(&app, &plan);
        numbers.sort();
        assert_eq!(numbers, ["01", "02", "03", "04"]);
        let _ = app.update(Message::Undo);
        assert!(said(&app, &plan).iter().any(|t| t.contains("1200")));
    }
}

pub mod spaces_more3 {
    #![allow(dead_code)]
    use suite_modeller::spaces::*;
    use crate::app::ext::*;
    use crate::app::App;
    use bim_core::element::PlanarForm;
    use bim_core::{PlanarDef, Shape};
    use glam::{DVec2};


    fn wall(a: (f64, f64), b: (f64, f64)) -> Bound {
        Bound { a: DVec2::new(a.0, a.1), b: DVec2::new(b.0, b.1), half: 0.1, reach: 0.1 }
    }

    fn areas(bounds: &[Bound]) -> Vec<f64> {
        let mut areas: Vec<f64> = regions(bounds).iter().map(|r| (signed_area(r) * 1e6).round() / 1e6).collect();
        areas.sort_by(f64::total_cmp);
        areas
    }

    #[test]
    fn a_door_between_two_wall_ends_closes_the_room() {
        use suite_modeller::ModelTool;
        let mut app = App::default();
        app.new_model("Level 0");
        let level = app.work_plane().2;
        let wall = |a: (f64, f64), b: (f64, f64)| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        // four walls with a gap of a metre in the south one
        for (a, b) in [((0.0, 0.0), (2.0, 0.0)), ((3.0, 0.0), (6.0, 0.0)), ((6.0, 0.0), (6.0, 4.0)), ((6.0, 4.0), (0.0, 4.0)), ((0.0, 4.0), (0.0, 0.0))] {
            app.add_element("Wall", level.clone(), wall(a, b)).unwrap();
        }
        assert!(app.spaces().is_empty());
        app.set_model_tool(Some((ModelTool::Door, "Door")));
        app.place_message(suite_modeller::placement::PlaceMessage::Field(suite_modeller::placement::PlaceField::Width, "1.0".into()));
        app.place_opening_at(ModelTool::Door, 2.5, 0.0, 0.0, None);
        assert_eq!(app.spaces().len(), 1, "{:?}", app.modeller.refusal);
    }
}

pub mod placement_more3 {
    #![allow(dead_code)]
    use suite_modeller::placement::*;
    use crate::app::ext::*;
    use suite_modeller::ModelTool;
    use crate::app::{App};
    use bim_core::element::PlanarForm;
    use bim_core::{PlanarDef, Shape};
    use bim_core::ElementId;
    use glam::{DVec2};
    use openaec_ui::Language;



    use glam::Vec3;

    /// A new model seen from the top, 10 px per metre, the origin in the middle of 1000 × 800.
    fn modelling() -> App {
        let mut app = App::default();
        app.new_model("Level 0");
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        app
    }

    fn wall(app: &App, id: u64) -> PlanarDef {
        let Shape::Planar(p) = app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        p
    }

    fn ends(p: &PlanarDef) -> (DVec2, DVec2, f64, f64) {
        let PlanarForm::Wall { start, end, base, height } = p.form else { panic!() };
        (start, end, base, height)
    }

    fn system(app: &App, id: u64) -> bim_core::SystemDef {
        let Shape::System(s) = app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        s
    }

    fn beam(app: &App) -> bim_core::LinearDef {
        let beam = app.modeller.model.iter().last().unwrap();
        let Shape::Linear(l) = beam.shape_in_project(&app.modeller.model.grid) else { panic!() };
        l
    }

    #[test]
    fn the_strip_shows_while_a_tool_is_on() {
        let mut app = modelling();
        assert!(app.placement_bar(crate::theme::ThemeKind::Light.palette(), Language::Dutch).is_none());
        for tool in ModelTool::ALL.into_iter().chain(ModelTool::OPENINGS).chain(ModelTool::LINEAR.map(|p| ModelTool::Linear(p.kind))) {
            app.set_model_tool(Some((tool, "E")));
            assert!(app.placement_bar(crate::theme::ThemeKind::Light.palette(), Language::Dutch).is_some(), "{tool:?}");
            assert!(!fields(tool, false, Language::Dutch).is_empty());
            app.set_model_tool(None);
        }
    }
}

pub mod angle_settings {
    #![allow(dead_code)]
    use super::modeller_lib::{click, modelling};
    use crate::app::{App, Message};
    use bim_core::element::PlanarForm;
    use bim_core::{PlanarDef, Shape};
    use glam::{DVec2, DVec3};
    use suite_modeller::snaps::{AxisHold, Snap};
    use suite_modeller::*;

    /// The point the cursor at scene point `p` is taken to.
    fn at(app: &App, p: DVec3) -> DVec3 {
        let (w, h) = (800.0, 600.0);
        let (x, y) = app.on_screen(p, w, h).unwrap();
        app.snapped(p, x, y, w, h)
    }

    fn near(a: DVec3, b: DVec3) -> bool {
        (a - b).length() < 0.02
    }

    fn walls(app: &App) -> Vec<(DVec2, DVec2)> {
        let grid = app.modeller.model.grid;
        app.modeller.model.iter().filter_map(|e| match e.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((start, end)),
            _ => None,
        }).collect()
    }

    /// A wall tool with its first point at (x, y), single walls or a chain.
    fn drawing_from(x: f64, y: f64, chain: bool) -> App {
        let mut app = modelling();
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        app.modeller.placement.chain = chain;
        click(&mut app, x, y);
        app
    }

    #[test]
    fn ortho_holds_the_line_on_the_nearest_step_however_far_the_cursor_is_off() {
        let mut app = drawing_from(0.0, 0.0, true);
        assert!(app.modeller.snaps.ortho);
        // 90 degrees to begin with: 40 degrees off along x is still along x, 80 off is along y
        assert!(near(at(&app, DVec3::new(6.0, 5.0, 0.0)), DVec3::new(6.0, 0.0, 0.0)));
        assert!(near(at(&app, DVec3::new(1.0, 7.0, 0.0)), DVec3::new(0.0, 7.0, 0.0)));
        // steps of 45 degrees: (3, 4) is 53 degrees, so on the diagonal, 7 / sqrt 2 along it
        let _ = app.update(Message::AngleStep(45.0));
        assert!(near(at(&app, DVec3::new(3.0, 4.0, 0.0)), DVec3::new(3.5, 3.5, 0.0)));
        // far off, nearly upright: onto the y axis, not within a few degrees only
        assert!(near(at(&app, DVec3::new(0.5, 10.0, 0.0)), DVec3::new(0.0, 10.0, 0.0)));
        // steps of 30: 100 degrees is 90
        let _ = app.update(Message::AngleStep(30.0));
        let p = at(&app, DVec3::new(-1.0, 5.5, 0.0));
        assert!(p.x.abs() < 0.02, "{p}");
        // a step typed in the status bar: 22.5 degrees, and 30 degrees is held to it
        let _ = app.update(Message::AngleStepText("22,5".into()));
        assert_eq!(app.modeller.angles.step, 22.5);
        let p = at(&app, DVec3::new(10.0 * 30f64.to_radians().cos(), 10.0 * 30f64.to_radians().sin(), 0.0));
        let held = (p.y).atan2(p.x).to_degrees();
        assert!((held - 22.5).abs() < 0.2, "{held}");
        // text that is no step leaves the step alone
        let _ = app.update(Message::AngleStepText("abc".into()));
        assert_eq!(app.modeller.angles.step, 22.5);
        // a preset picked takes the text away
        let _ = app.update(Message::AngleStep(45.0));
        assert!(app.modeller.angle_text.is_none() && app.modeller.angles.step == 45.0);
    }

    #[test]
    fn shift_holds_the_line_for_the_moment_and_ortho_off_leaves_it_free() {
        let mut app = drawing_from(0.0, 0.0, true);
        app.modeller.snaps.toggle(Snap::Ortho);
        let free = DVec3::new(5.0, 1.34, 0.0);
        assert!(near(at(&app, free), free));
        app.modifiers = iced::keyboard::Modifiers::SHIFT;
        assert!(near(at(&app, free), DVec3::new(5.0, 0.0, 0.0)), "Shift holds it on the step");
        app.modifiers = iced::keyboard::Modifiers::empty();
        assert!(near(at(&app, free), free));
    }

    #[test]
    fn the_steps_count_from_the_last_segment_when_asked() {
        // a chain: first wall to (4, 3), 36.87 degrees; the next one counts from there
        let mut app = drawing_from(0.0, 0.0, true);
        app.modeller.snaps.toggle(Snap::Ortho);
        click(&mut app, 4.0, 3.0);
        assert!(app.modeller.last_heading.is_some_and(|h| (h - 3f64.atan2(4.0).to_degrees()).abs() < 1e-9));
        app.modeller.snaps.toggle(Snap::Ortho);
        let _ = app.update(Message::AngleFromLast);
        assert!(app.modeller.angles.from_last);
        // 90 degree steps from that segment: 36.87, 126.87 (up and to the left), and so on
        let held = at(&app, DVec3::new(3.0, 11.0, 0.0));
        let d = held - DVec3::new(4.0, 3.0, 0.0);
        let heading = d.y.atan2(d.x).to_degrees();
        assert!((heading - 126.87).abs() < 0.3, "{heading}");
        assert!((d.length() - 7.0).abs() < 0.05, "{}", d.length());
        // from the x axis again
        let _ = app.update(Message::AngleFromLast);
        assert!(near(at(&app, DVec3::new(3.0, 11.0, 0.0)), DVec3::new(4.0, 11.0, 0.0)));
        // the readout counts the angle the way the setting says
        app.modeller.cursor = Some(DVec3::new(4.0, 7.0, 0.0));
        assert_eq!(app.tool_readout().as_deref(), Some("4000 mm  90.0°"));
        let _ = app.update(Message::AngleFromLast);
        let shown = app.tool_readout().unwrap();
        assert!(shown.ends_with("53.1°"), "{shown}");
    }

    #[test]
    fn a_new_run_has_no_last_segment_to_count_from() {
        let mut app = drawing_from(0.0, 0.0, false);
        click(&mut app, 4.0, 3.0);
        assert!(app.modeller.last_heading.is_none());
        app.modeller.placement.chain = true;
        click(&mut app, 0.0, 20.0);
        click(&mut app, 5.0, 20.0);
        assert!(app.modeller.last_heading.is_some_and(|h| h.abs() < 1e-9));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.last_heading.is_none());
    }

    #[test]
    fn x_and_y_hold_the_line_to_an_axis_until_pressed_again_or_clicked() {
        let mut app = drawing_from(2.0, 3.0, true);
        app.modeller.snaps.toggle(Snap::Ortho);
        let free = DVec3::new(8.0, 7.0, 0.0);
        app.tool_axis('x');
        assert_eq!(app.modeller.axis_hold, Some(AxisHold::X));
        assert!(near(at(&app, free), DVec3::new(8.0, 3.0, 0.0)));
        app.tool_axis('y');
        assert!(near(at(&app, free), DVec3::new(2.0, 7.0, 0.0)));
        // the same key again lets go
        app.tool_axis('y');
        assert!(app.modeller.axis_hold.is_none());
        assert!(near(at(&app, free), free));
        // the hold ends with the click
        app.tool_axis('x');
        click(&mut app, 8.0, 7.0);
        assert_eq!(walls(&app), [(DVec2::new(2.0, 3.0), DVec2::new(8.0, 3.0))]);
        assert!(app.modeller.axis_hold.is_none());
        // nothing to hold while no tool draws
        app.set_model_tool(None);
        app.tool_axis('x');
        assert!(app.modeller.axis_hold.is_none());
    }

    #[test]
    fn a_typed_angle_next_to_the_typed_length_places_the_wall_that_way() {
        let mut app = drawing_from(1.0, 1.0, false);
        for c in "2000".chars() {
            assert!(app.tool_digit(c));
        }
        assert!(app.tool_digit('<') && !app.tool_digit('<'), "one angle only");
        assert!(app.tool_digit('-'), "a minus right after the < is the angle's");
        assert!(!app.tool_digit('-'), "and only there");
        for c in "45".chars() {
            assert!(app.tool_digit(c));
        }
        assert_eq!(app.tool_readout().as_deref(), Some("2000 mm  <-45°"));
        let _ = app.update(Message::MeasureFinish);
        let (a, b) = walls(&app)[0];
        let r = 2.0 / 2f64.sqrt();
        assert!((a - DVec2::new(1.0, 1.0)).length() < 1e-9 && (b - DVec2::new(1.0 + r, 1.0 - r)).length() < 1e-9, "{a} {b}");
        // an angle alone keeps the cursor's distance
        let mut app = drawing_from(0.0, 0.0, false);
        app.modeller.cursor = Some(DVec3::new(3.0, 4.0, 0.0));
        for c in "<90".chars() {
            assert!(app.tool_digit(c));
        }
        let _ = app.update(Message::MeasureFinish);
        let (_, b) = walls(&app)[0];
        assert!((b - DVec2::new(0.0, 5.0)).length() < 1e-9, "{b}");
        // Backspace takes the angle back digit by digit, Esc drops it all
        let mut app = drawing_from(0.0, 0.0, false);
        for c in "500<30".chars() {
            app.tool_digit(c);
        }
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.modeller.length_typed, "500<3");
        let _ = app.update(Message::Escape);
        assert!(app.modeller.length_typed.is_empty());
    }

    #[test]
    fn a_typed_angle_counts_from_the_last_segment_when_the_setting_says_so() {
        // the last wall ran along y; 90 degrees from it turns left, to the west
        let mut app = drawing_from(0.0, 0.0, true);
        click(&mut app, 0.0, 3.0);
        let _ = app.update(Message::AngleFromLast);
        for c in "1000<90".chars() {
            assert!(app.tool_digit(c));
        }
        let _ = app.update(Message::MeasureFinish);
        let (a, b) = walls(&app)[1];
        assert!((a - DVec2::new(0.0, 3.0)).length() < 1e-9 && (b - DVec2::new(-1.0, 3.0)).length() < 1e-9, "{a} {b}");
    }

    #[test]
    fn all_snaps_off_for_one_click_takes_the_point_as_it_is_and_then_goes_back() {
        let mut app = drawing_from(0.0, 0.0, false);
        let free = DVec3::new(5.0, 1.34, 0.0);
        assert!(near(at(&app, free), DVec3::new(5.0, 0.0, 0.0)), "Ortho holds it");
        let _ = app.update(Message::SnapsOffOnce);
        assert!(app.modeller.snaps_off_once);
        assert!(near(at(&app, free), free), "no snap holds it");
        click(&mut app, 5.0, 1.34);
        assert!(!app.modeller.snaps_off_once, "one click only");
        let (_, b) = walls(&app)[0];
        assert!((b - DVec2::new(5.0, 1.34)).length() < 0.02, "{b}");
        // the switch pressed twice before the click: back to what it was
        click(&mut app, 0.0, 10.0);
        let _ = app.update(Message::SnapsOffOnce);
        let _ = app.update(Message::SnapsOffOnce);
        assert!(near(at(&app, free + DVec3::new(0.0, 10.0, 0.0)), DVec3::new(5.0, 10.0, 0.0)));
    }
}

pub mod join_finishes {
    #![allow(dead_code)]
    use crate::app::{App, Message};
    use bim_core::element::PlanarForm;
    use bim_core::{ConnectionDef, ConnectionKind, LinearDef, PlanarDef, ProfileDef, Shape, WallFinish};
    use glam::{DVec2, DVec3};
    use openaec_ui::Language;
    use suite_modeller::element_props::ElementField;
    use suite_modeller::*;

    fn wall(start: DVec2, end: DVec2) -> Shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    /// Two walls 2° apart at (5, 0): not even a bevel fits, so the corner stays unjoined.
    fn sharp_corner() -> (App, bim_core::ElementId, bim_core::ElementId) {
        let mut app = App::default();
        app.new_model("Level 0");
        let back = 2f64.to_radians();
        let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        let b = app.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0 - 5.0 * back.cos(), 5.0 * back.sin()))).unwrap();
        (app, a, b)
    }

    fn i_column_and_beam() -> (App, bim_core::ElementId, bim_core::ElementId) {
        let mut app = App::default();
        app.new_model("Level 0");
        let column = app
            .add_element("Column", None, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::ISection { height: 0.3, width: 0.3, web: 0.01, flange: 0.02 }, roll: 0.0, role: Default::default() }))
            .unwrap();
        let beam = app
            .add_element("Beam", None, Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.5), end: DVec3::new(5.0, 0.0, 2.5), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() }))
            .unwrap();
        (app, column, beam)
    }

    #[test]
    fn a_butt_to_the_profile_is_made_from_the_selection_and_changed_back_to_the_square_butt() {
        let (mut app, column, beam) = i_column_and_beam();
        app.select_modelled(column);
        app.select_modelled_all(&[column, beam]);
        let volume = |app: &App| app.modeller.model.evaluate(beam).unwrap()[0].solid.volume();
        let _ = app.update(Message::Connect(ConnectionKind::ButtToProfile, "Connection"));
        let joint = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(_))).map(|e| e.id).expect("a join");
        let kind = |app: &App| match &app.modeller.model.get(joint).unwrap().shape {
            Shape::Connection(ConnectionDef { kind, .. }) => *kind,
            _ => unreachable!(),
        };
        assert_eq!(kind(&app), ConnectionKind::ButtToProfile);
        assert!((volume(&app) - 4.995 * 0.2 * 0.4).abs() < 1e-9, "the beam runs on to the web: {}", volume(&app));
        // the join's properties offer it beside the square butt, which stays the default
        app.select_modelled(joint);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Butt to profile").is_ok() && ui.find("Butt").is_ok());
        }
        let _ = app.update(Message::JoinKind(ConnectionKind::Butt));
        assert_eq!(kind(&app), ConnectionKind::Butt);
        assert!((volume(&app) - 4.85 * 0.2 * 0.4).abs() < 1e-9, "the square butt stops at the flange tips: {}", volume(&app));
    }

    fn pick_connector(app: &mut App, key: &str) {
        use crate::app::kinds::modeller::connectors::ConnectorMessage;
        let _ = app.update(Message::Connector(ConnectorMessage::Pick(key.into(), Language::English)));
    }

    /// The connectors in the model, as they are.
    fn connectors(app: &App) -> Vec<(bim_core::ElementId, bim_library::joint::Joint)> {
        app.modeller.model.iter().filter_map(|e| match &e.shape {
            Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) => Some((e.id, *j)),
            _ => None,
        }).collect()
    }

    #[test]
    fn one_pick_joins_the_beams_on_every_column_selected_and_undoes_in_one_step() {
        let mut app = App::default();
        app.new_model("Level 0");
        let mut add = |start: glam::DVec3, end: glam::DVec3, height: f64| {
            app.add_element("member", None, Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.4, height }, roll: 0.0, role: Default::default() })).unwrap()
        };
        let at = |k: i32, z: f64| glam::DVec3::new(f64::from(k) * 5.0, 0.0, z);
        let mut ids: Vec<_> = (0..4).map(|k| add(at(k, 0.0), at(k, 3.0), 0.4)).collect();
        ids.extend((0..3).map(|k| add(at(k, 3.27), at(k + 1, 3.27), 0.5)));
        // of three beams in a row the list has what joins two of them, after what joins three
        app.annotates = true;
        app.select_modelled_all(&ids[4..]);
        let _ = app.update(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Open(true)));
        let _ = app.update(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Typed("halved onto".into())));
        let lap = bim_library::joint::entry("precast.lap.beams").unwrap();
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find(lap.en.as_str()).is_ok() || ui.find(lap.nl.as_str()).is_ok(), "the list shows it");
        }
        app.select_modelled_all(&ids);
        pick_connector(&mut app, "precast.head.two");
        assert_eq!(connectors(&app).len(), 2, "refused: {:?}", app.modeller.refusal);
        let _ = app.update(Message::Undo);
        assert!(connectors(&app).is_empty(), "one step");
    }

    #[test]
    fn a_beam_picked_with_the_columns_at_both_its_ends_gets_a_corbel_on_each() {
        use crate::app::kinds::modeller::connectors::ConnectorMessage;
        let mut app = App::default();
        app.new_model("Level 0");
        let mut add = |start: [f64; 3], end: [f64; 3], height: f64| {
            app.add_element("member", None, Shape::Linear(LinearDef { start: start.into(), end: end.into(), profile: ProfileDef::Rectangle { width: 0.4, height }, roll: 0.0, role: Default::default() })).unwrap()
        };
        let ids = [add([0.0; 3], [0.0, 0.0, 4.0], 0.4), add([5.0, 0.0, 0.0], [5.0, 0.0, 4.0], 0.4), add([0.2, 0.0, 3.0], [4.8, 0.0, 3.0], 0.5)];
        app.annotates = true;
        app.select_modelled_all(&ids);
        let shows = |app: &App, key: &str| {
            let entry = bim_library::joint::entry(key).unwrap();
            let mut ui = crate::app::test_ui(app, iced::Size::new(1400.0, 900.0));
            ui.find(entry.en.as_str()).is_ok() || ui.find(entry.nl.as_str()).is_ok()
        };
        let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
        let _ = app.update(Message::Connector(ConnectorMessage::Typed("on a corbel with a dowel".into())));
        assert!(shows(&app, "precast.corbel.dapped"), "one of two elements, with three selected");
        // what cannot be made of these three is shown too, instead of that nothing was found
        let _ = app.update(Message::Connector(ConnectorMessage::Typed("four short slots".into())));
        assert!(shows(&app, "precast.slot.four"));
        pick_connector(&mut app, "precast.corbel.dowel");
        assert_eq!(connectors(&app).len(), 2, "refused: {:?}", app.modeller.refusal);
        let _ = app.update(Message::Undo);
        assert!(connectors(&app).is_empty(), "one step");
    }

    #[test]
    fn a_connector_is_picked_from_the_catalogue_and_its_sizes_are_typed_in_millimetres() {
        use bim_library::joint::Param;
        use crate::app::kinds::modeller::connectors::ConnectorMessage;
        // selected in either order, the beam comes against the column
        for turned in [false, true] {
            let (mut app, column, beam) = i_column_and_beam();
            app.select_modelled(column);
            app.select_modelled_all(&if turned { [beam, column] } else { [column, beam] });
            let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
            let entry = bim_library::joint::entry("steel.end-plate.flush").unwrap();
            {
                let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
                assert!(ui.find(entry.en.as_str()).is_ok() || ui.find(entry.nl.as_str()).is_ok(), "the list shows it");
            }
            let before = app.modeller.model.iter().count();
            pick_connector(&mut app, "timber.bracket.beam");
            let made = connectors(&app);
            assert_eq!(made.len(), 1, "refused: {:?}", app.modeller.refusal);
            assert_eq!(app.selected_modelled(), [made[0].0], "it is selected");
            assert!(!app.modeller.connectors.open, "and the list is closed");
            let was = made[0].1.shown(Param::Thickness);
            let _ = app.update(Message::ElementField(ElementField::Joint(Param::Thickness), format!("{}", was + 2.0)));
            assert!((connectors(&app)[0].1.shown(Param::Thickness) - was - 2.0).abs() < 1e-6, "typed in millimetres");
            // each is a step of its own
            let _ = app.update(Message::Undo);
            assert!((connectors(&app)[0].1.shown(Param::Thickness) - was).abs() < 1e-6);
            // typed a key at a time it is one step, and typed anew another
            let shown = |app: &App| connectors(app)[0].1.shown(Param::Height);
            let high = shown(&app);
            app.select_modelled(made[0].0);
            for typed in ["1", "15", "150", "1", "14", "140"] {
                let _ = app.update(Message::ElementField(ElementField::Joint(Param::Height), typed.into()));
            }
            assert!((shown(&app) - 140.0).abs() < 1e-6, "{:?}", app.modeller.refusal);
            let _ = app.update(Message::Undo);
            assert!((shown(&app) - 150.0).abs() < 1e-6, "{}", shown(&app));
            let _ = app.update(Message::Undo);
            assert!((shown(&app) - high).abs() < 1e-6, "{}", shown(&app));
            let _ = app.update(Message::Undo);
            assert!(connectors(&app).is_empty());
            assert_eq!(app.modeller.model.iter().count(), before);
        }
    }

    #[test]
    fn a_connection_shows_and_lists_its_bolts_and_another_class_is_picked_from_a_list() {
        use bim_library::joint::Param;
        let (mut app, column, beam) = i_column_and_beam();
        app.select_modelled(column);
        app.select_modelled_all(&[column, beam]);
        pick_connector(&mut app, "steel.end-plate.extended");
        let id = connectors(&app).first().unwrap_or_else(|| panic!("refused: {:?}", app.modeller.refusal)).0;
        let listed = |app: &App| {
            let s = app.schedules.iter().find(|s| ["Boutenstaat", "Bolt schedule"].contains(&s.name.as_str())).expect("a bolt schedule");
            assert_eq!(s.columns.len(), 9);
            s.rows.iter().map(|r| (r.cells.iter().take(3).map(|c| c.clone().unwrap_or_default()).collect::<Vec<_>>(), r.elements.clone())).collect::<Vec<_>>()
        };
        let bolts = app.modeller.model.bolts(id);
        let first = listed(&app);
        assert_eq!(first[0], (vec![bolts.len().to_string(), bolts[0].name(), "8.8".to_string()], vec![id.0]));
        // the pane says them, with what one carries
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1600.0));
            let said = format!("{} × {} – 8.8", bolts.len(), bolts[0].name());
            assert!(ui.find(said.as_str()).is_ok(), "{said}");
            assert!(ui.find(format!("Fv,Rd {:.0} kN · Ft,Rd {:.0} kN", bolts[0].shear(), bolts[0].tension()).as_str()).is_ok());
        }
        // another class and another diameter, each one step; the hole goes with the diameter
        let _ = app.update(Message::ElementField(ElementField::Joint(Param::BoltGrade), "3".into()));
        assert_eq!(listed(&app)[0].0[2], "10.9");
        let _ = app.update(Message::ElementField(ElementField::Joint(Param::Bolt), "16".into()));
        assert!(listed(&app)[0].0[1].starts_with("M16 × "), "{:?} {:?}", listed(&app), app.modeller.refusal);
        assert_eq!(connectors(&app)[0].1.shown(Param::Hole), 18.0);
        let _ = app.update(Message::Undo);
        assert!(listed(&app)[0].0[1].starts_with(bolts[0].name().split(' ').next().unwrap()) && listed(&app)[0].0[2] == "10.9");
        let _ = app.update(Message::Undo);
        assert_eq!(listed(&app), first);
        // and without the connection nothing is listed
        let _ = app.update(Message::Undo);
        assert!(connectors(&app).is_empty() && listed(&app).is_empty());
    }

    #[test]
    fn a_connector_picked_with_nothing_selected_waits_for_its_members_and_another_takes_its_place() {
        let (mut app, column, beam) = i_column_and_beam();
        app.select_modelled_all(&[]);
        pick_connector(&mut app, "timber.bracket.beam");
        assert!(connectors(&app).is_empty());
        assert_eq!(app.modeller.connectors.wanted.as_deref(), Some("timber.bracket.beam"));
        app.select_modelled(column);
        app.select_modelled_all(&[column, beam]);
        pick_connector(&mut app, "timber.bracket.beam");
        let (id, first) = connectors(&app)[0];
        // with the connector selected, another is made of the same members
        app.select_modelled(id);
        pick_connector(&mut app, "timber.hanger.plain");
        let now = connectors(&app);
        assert_eq!(now.len(), 1, "one in the place of the other: {:?}", app.modeller.refusal);
        assert_ne!(now[0].1.form, first.form);
    }

    #[test]
    fn a_search_finds_a_connector_of_another_material_than_the_members() {
        use crate::app::kinds::modeller::connectors::ConnectorMessage;
        use bim_library::joint::Material;
        let (mut app, column, beam) = i_column_and_beam();
        app.select_modelled_all(&[column, beam]);
        let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
        assert_eq!(app.connectors_listed().1, Some(Material::Steel));
        let _ = app.update(Message::Connector(ConnectorMessage::Typed("cast strip".into())));
        let (_, of, listed) = app.connectors_listed();
        assert_eq!(of, None);
        assert!(listed.iter().any(|e| e.key == "precast.infill.middle"), "{}", listed.len());
        // with steel chosen by hand only what is of steel is looked through
        let _ = app.update(Message::Connector(ConnectorMessage::Of(Some(Material::Steel))));
        assert!(app.connectors_listed().2.is_empty());
    }

    #[test]
    fn a_connector_of_one_member_goes_on_its_end() {
        let (mut app, column, _) = i_column_and_beam();
        app.select_modelled(column);
        pick_connector(&mut app, "steel.cap.over");
        assert_eq!(connectors(&app).len(), 1, "refused: {:?}", app.modeller.refusal);
        let _ = app.update(Message::Undo);
        assert!(connectors(&app).is_empty());
    }

    #[test]
    fn a_hollow_core_floor_gets_hammerhead_recesses_in_its_joints_from_the_list() {
        use crate::app::kinds::modeller::connectors::ConnectorMessage;
        use bim_library::joint::Param;
        let mut app = super::slab_handles::lying_selected().0;
        let floor = app.modeller.model.iter().next().unwrap().id;
        app.select_modelled(floor);
        let _ = app.update(Message::Connector(ConnectorMessage::Open(true)));
        let (members, of, listed) = app.connectors_listed();
        assert_eq!((members, of), (Some(1), Some(bim_library::joint::Material::Precast)), "a floor asks for the connectors of precast concrete");
        assert!(listed.iter().any(|e| e.key == "precast.hammer.floor"));
        pick_connector(&mut app, "precast.hammer.floor");
        let made = connectors(&app);
        assert_eq!(made.len(), 1, "refused: {:?}", app.modeller.refusal);
        let bars = |app: &App| app.modeller.model.evaluate(made[0].0).unwrap().iter().filter(|p| p.class == "IfcReinforcingBar").count();
        assert_eq!(bars(&app), 24, "two recesses in both joints of the three slabs");
        let _ = app.update(Message::ElementField(ElementField::Joint(Param::Seam), "1".into()));
        assert_eq!(bars(&app), 12, "in the first joint only");
        let _ = app.update(Message::Undo);
        let _ = app.update(Message::Undo);
        assert!(connectors(&app).is_empty());
    }

    #[test]
    fn a_row_of_edge_beams_is_connected_at_once_and_the_sizes_are_changed_together() {
        use bim_library::joint::Param;
        let mut app = App::default();
        app.new_model("Level 0");
        let ring = ProfileDef::Catalogue { designation: "ring".into(), shape: bim_library::ProfileShape::Ledge { h: 1.03, b: 0.5, web: 0.25, left: 0.1, left_seat: 0.413, right_seat: 0.68, nib: 0.07, nib_h: 0.15 } };
        let beam = |x: f64| Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 3.0), end: DVec3::new(x + 4.0, 0.0, 3.0), profile: ring.clone(), roll: 0.0, role: Default::default() });
        let beams: Vec<_> = (0..4).map(|i| app.add_element("Beam", None, beam(f64::from(i) * 4.0)).unwrap()).collect();
        let _ = app.update(Message::Escape);
        app.select_modelled_all(&beams);
        assert_eq!(app.connectors_listed().1, Some(bim_library::joint::Material::Precast), "a beam with ledges is of concrete");
        pick_connector(&mut app, "precast.lap.beams");
        let made = connectors(&app);
        assert_eq!(made.len(), 3, "one at every joint: {:?}", app.modeller.refusal);
        // the three are selected: a size typed goes to all of them, as one step a time
        assert!(app.connectors_together(app.theme.palette(), Language::English).is_some());
        let size = |app: &App, p: Param| connectors(app).iter().map(|(_, j)| (j.get(p) * 1000.0).round()).collect::<Vec<_>>();
        let was = size(&app, Param::Gauge);
        let _ = app.update(Message::ElementField(ElementField::Joint(Param::Gauge), "150".into()));
        assert_eq!(size(&app, Param::Gauge), vec![150.0; 3], "{:?}", app.modeller.refusal);
        assert_eq!(app.selected_modelled().len(), 3);
        // one that does not fit changes none
        let _ = app.update(Message::ElementField(ElementField::Joint(Param::Anchor), "2500".into()));
        assert!(app.modeller.refusal.is_some());
        assert_eq!(size(&app, Param::Anchor), vec![400.0; 3]);
        let _ = app.update(Message::Undo);
        assert_eq!(size(&app, Param::Gauge), was);
        let _ = app.update(Message::Undo);
        assert!(connectors(&app).is_empty(), "one step back takes them all");
    }

    #[test]
    fn a_connector_of_one_element_is_made_on_each_of_those_selected_in_one_step() {
        let mut app = App::default();
        app.new_model("Level 0");
        let post = |x: f64| Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 0.0), end: DVec3::new(x, 0.0, 3.0), profile: ProfileDef::steel("HEA 200").unwrap(), roll: 0.0, role: Default::default() });
        let posts: Vec<_> = (0..3).map(|i| app.add_element("Column", None, post(f64::from(i) * 4.0)).unwrap()).collect();
        let _ = app.update(Message::Escape);
        app.select_modelled_all(&posts);
        let entry = bim_library::joint::find(Some(1), Some(bim_library::joint::Material::Steel), "").into_iter().next().unwrap();
        pick_connector(&mut app, &entry.key);
        assert_eq!(connectors(&app).len(), 3, "refused: {:?}", app.modeller.refusal);
        assert_eq!(app.selected_modelled().len(), 3, "the connectors made are selected");
        let _ = app.update(Message::Undo);
        assert!(connectors(&app).is_empty(), "one step back takes them all");
        assert_eq!(app.modeller.model.len(), 3);
    }

    #[test]
    fn the_finish_of_a_selected_walls_joints_shows_in_its_properties() {
        let mut app = App::default();
        app.new_model("Level 0");
        let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        let b = app.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0))).unwrap();
        let wall_a = app.modeller.model.get(a).unwrap().clone();
        // a plain corner of walls of one thickness is a mitre, seen from either wall
        assert_eq!(app.wall_joint_lines(&wall_a, Language::English), [("Wall 2 · end".to_string(), "Mitre".to_string())]);
        let wall_b = app.modeller.model.get(b).unwrap().clone();
        assert_eq!(app.wall_joint_lines(&wall_b, Language::Dutch), [("Wall 1 · begin".to_string(), "Verstek".to_string())]);
        // and the pane lists it
        app.select_modelled(a);
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Joints").is_ok() && ui.find("Mitre").is_ok(), "the joints are listed");
        // a lone wall has no joints to list
        let mut app = App::default();
        app.new_model("Level 0");
        let alone = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        app.select_modelled(alone);
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Joints").is_err());
    }

    #[test]
    fn join_marks_reuse_geometry_until_the_next_edit() {
        let (mut app, _, b) = sharp_corner();
        let marks = |app: &App| app.join_marks(iced::Color::BLACK, iced::Color::WHITE);
        assert_eq!(marks(&app).unwrap().unjoined.len(), 1);
        let cached = app.modeller.join_geometry.clone();
        assert!(cached.get().is_some());
        app.camera.yaw += 0.3;
        app.select_modelled(b);
        assert_eq!(marks(&app).unwrap().unjoined.len(), 1);
        assert!(std::sync::Arc::ptr_eq(&cached, &app.modeller.join_geometry));
        assert!(app.delete_modelled());
        assert!(!std::sync::Arc::ptr_eq(&cached, &app.modeller.join_geometry));
        assert!(marks(&app).is_none());
    }

    #[test]
    fn the_marks_of_hidden_elements_are_hidden_with_them() {
        let (mut app, a, _) = sharp_corner();
        let marks = |app: &App| app.join_marks(iced::Color::BLACK, iced::Color::WHITE);
        assert_eq!(marks(&app).unwrap().unjoined.len(), 1);
        // one mark tells the corner of both walls: it is of the first, and goes with it
        app.select_modelled(a);
        let _ = app.update(Message::HideSelection);
        assert!(marks(&app).is_none(), "{:?}", marks(&app).map(|m| m.unjoined));
        let _ = app.update(Message::ShowAllElements);
        assert_eq!(marks(&app).unwrap().unjoined.len(), 1);
        // a connection goes with what it joins, or by itself
        let mut app = App::default();
        app.new_model("Level 0");
        let line = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: 0.1, height: 0.2 }, roll: 0.0, role: Default::default() });
        let one = app.add_element("Beam", None, line(DVec3::new(0.0, 0.0, 3.0), DVec3::new(4.0, 0.0, 3.0))).unwrap();
        let two = app.add_element("Beam", None, line(DVec3::new(4.0, 0.0, 3.0), DVec3::new(4.0, 4.0, 3.0))).unwrap();
        // the two are joined where they are drawn: marked while one of them is selected
        app.sel.clear();
        assert!(marks(&app).is_none());
        app.select_modelled(one);
        assert_eq!(marks(&app).unwrap().marks.len(), 1);
        app.select_modelled(one);
        let _ = app.update(Message::HideSelection);
        app.select_modelled(two);
        assert_eq!(marks(&app).map(|m| m.marks.len()), Some(1), "one of its members still shows");
        let _ = app.update(Message::HideSelection);
        assert!(marks(&app).is_none());
    }

    #[test]
    fn a_corner_left_unjoined_is_marked_and_said_as_a_refusal_is() {
        let (mut app, a, b) = sharp_corner();
        // the kernel tells it, and the pane says so
        assert_eq!(app.modeller.model.wall_joints(a)[0].finish, WallFinish::Unjoined);
        let wall_a = app.modeller.model.get(a).unwrap().clone();
        assert_eq!(app.wall_joint_lines(&wall_a, Language::English), [("Wall 2 · end".to_string(), "Not joined".to_string())]);
        // one mark for the corner, where the two ends lie, though both walls tell it
        let corners = app.unjoined_corners();
        assert_eq!(corners.len(), 1);
        assert!((corners[0].1 - glam::Vec3::new(5.0, 0.0, 0.0)).length() < 1e-3, "{}", corners[0].1);
        let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("the mark is drawn");
        assert_eq!(marks.unjoined.len(), 1);
        // it stays while a tool is on, as a refusal does
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        assert_eq!(app.join_marks(iced::Color::BLACK, iced::Color::WHITE).map(|m| m.unjoined.len()), Some(1));
        app.set_model_tool(None);
        // and the hint names both walls while one is selected
        assert!(app.unjoined_hint(Language::English).is_none());
        app.select_modelled(b);
        let hint = app.unjoined_hint(Language::English).unwrap();
        assert!(hint.starts_with("Wall 2 / Wall 1") && hint.contains("too sharp"), "{hint}");
        // a good corner has none of it
        let mut ok = App::default();
        ok.new_model("Level 0");
        ok.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        ok.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0))).unwrap();
        assert!(ok.unjoined_corners().is_empty() && ok.join_marks(iced::Color::BLACK, iced::Color::WHITE).is_none());
    }

    fn slab(outline: [(f64, f64); 4], top: f64) -> Shape {
        let outline = outline.iter().map(|(x, y)| DVec2::new(*x, *y)).collect();
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    fn line_of(app: &App, join: bim_core::ElementId) -> (ConnectionKind, bim_core::LineJoin) {
        match &app.modeller.model.get(join).unwrap().shape {
            Shape::Connection(c) => (c.kind, c.line),
            _ => unreachable!(),
        }
    }

    fn joins(app: &App) -> Vec<bim_core::ElementId> {
        app.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect()
    }

    #[test]
    fn trim_brings_two_walls_together_and_selects_their_join_which_takes_a_filled_gap() {
        use super::grips::{click, ends, modelling};
        use bim_core::EdgeFinish;
        let mut app = modelling();
        app.modeller.in_modeller = true;
        let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        let b = app.add_element("Wall", None, wall(DVec2::new(8.0, 2.0), DVec2::new(8.0, 6.0))).unwrap();
        let level = app.document.levels()[0].path.clone();
        let _ = app.update(Message::NewPlan(level.as_str().into()));
        app.finish_animation();
        app.viewport_size = (1000.0, 800.0);
        app.keep_model_history();
        let before = app.modeller.model.clone();
        let _ = app.update(Message::ModelKey(crate::app::modeller::keys::ModelKey::Trim, Language::English));
        click(&mut app, 1.0, 0.0);
        assert_eq!(app.modeller.pair_edit.as_ref().and_then(|e| e.element).map(|e| e.0), Some(a));
        assert!(app.pair_hint(Language::English).unwrap().contains("second wall"));
        click(&mut app, 8.0, 5.0);
        assert_eq!((ends(&app, a.0), ends(&app, b.0)), ((DVec2::ZERO, DVec2::new(8.0, 0.0)), (DVec2::new(8.0, 0.0), DVec2::new(8.0, 6.0))));
        let join = app.selected_modelled()[0];
        assert_eq!(line_of(&app, join).0, ConnectionKind::Mitre);
        app.keep_model_history();
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1200.0));
            for word in ["Half lap", "No gap", "Prefab, 10 mm"] {
                assert!(ui.find(word).is_ok(), "{word}");
            }
        }
        let _ = app.update(Message::JoinGap(Some(0.01)));
        assert_eq!(app.modeller.model.evaluate(join).unwrap().len(), 1, "the filling");
        let _ = app.update(Message::JoinFinish(EdgeFinish::Lap));
        assert_eq!(app.modeller.model.wall_joints(a)[0].finish, WallFinish::Lap);
        let _ = app.update(Message::JoinFilled(false));
        assert!(app.modeller.model.evaluate(join).unwrap().is_empty());
        let _ = app.update(Message::ElementField(ElementField::JoinGap, "0,02".into()));
        assert_eq!(line_of(&app, join).1.gap, Some(0.02));
        // every change one step back, the trim with its join too
        for _ in 0..5 {
            let _ = app.update(Message::Undo);
        }
        assert_eq!(app.modeller.model, before);
    }

    #[test]
    fn the_finish_and_the_bevel_of_a_selected_join_are_set_in_its_properties() {
        use bim_core::EdgeFinish;
        let mut app = App::default();
        app.new_model("Level 0");
        let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        let b = app.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0))).unwrap();
        let join = app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b))).unwrap();
        app.select_modelled(join);
        app.keep_model_history();
        // the pane offers the three finishes
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            for word in ["Square", "Mitre", "Bevel"] {
                assert!(ui.find(word).is_ok(), "{word}");
            }
        }
        let _ = app.update(Message::JoinFinish(EdgeFinish::Square));
        assert_eq!(line_of(&app, join).1.finish, Some(EdgeFinish::Square));
        // one step back
        let _ = app.update(Message::Undo);
        assert_eq!(line_of(&app, join).1, bim_core::LineJoin::default());
        app.select_modelled(join);
        let _ = app.update(Message::JoinFinish(EdgeFinish::Bevel));
        // a bevel as far out as the corner reaches is a plain mitre
        assert_eq!(app.modeller.model.wall_joints(a)[0].finish, WallFinish::Mitre);
        // the distance shows once it is a bevel, in millimetres
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Bevel distance (mm)").is_ok());
        }
        let _ = app.update(Message::ElementField(ElementField::Bevel, "0,05".into()));
        assert_eq!(line_of(&app, join).1, bim_core::LineJoin { finish: Some(EdgeFinish::Bevel), bevel: Some(0.05), ..Default::default() });
        assert_eq!(app.modeller.model.wall_joints(a)[0].finish, WallFinish::Bevel);
        // nothing at or below zero
        let _ = app.update(Message::ElementField(ElementField::Bevel, "0".into()));
        assert_eq!(line_of(&app, join).1.bevel, Some(0.05));
    }

    #[test]
    fn a_wall_and_a_slab_or_two_slabs_are_joined_from_the_selection() {
        let mut app = App::default();
        app.new_model("Level 0");
        let w = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        let floor = app.add_element("Slab", None, slab([(-1.0, -1.0), (6.0, -1.0), (6.0, 1.0), (-1.0, 1.0)], 0.1)).unwrap();
        let far = app.add_element("Slab", None, slab([(20.0, 20.0), (26.0, 20.0), (26.0, 24.0), (20.0, 24.0)], 0.1)).unwrap();
        app.keep_model_history();
        // a wall and a slab: one join, the slab running through
        app.select_modelled_all(&[w, floor]);
        assert!(app.selected_planars());
        let _ = app.update(Message::JoinPlanes("Connection"));
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let made = joins(&app);
        assert_eq!(made.len(), 1);
        let primary = |app: &App| match &app.modeller.model.get(made[0]).unwrap().shape {
            Shape::Connection(c) => c.primary,
            _ => unreachable!(),
        };
        assert_eq!(primary(&app), floor);
        // the join is selected, to be turned or finished in the pane; its mark lies where they meet
        assert_eq!(app.selected_modelled(), made);
        let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("a mark");
        let at = marks.marks.iter().find(|m| m.0 == made[0]).expect("the mark of the join").1;
        assert!(at.x > 0.0 && at.x < 5.0 && at.y.abs() < 0.2, "{at}");
        // pressed again, it is the same join, not another
        app.select_modelled_all(&[w, floor]);
        let _ = app.update(Message::JoinPlanes("Connection"));
        assert_eq!(joins(&app).len(), 1);
        // its properties swap who runs through
        app.select_modelled(made[0]);
        let _ = app.update(Message::SwapJoin);
        assert_eq!(primary(&app), w);
        // not touching: refused as other refusals are, and nothing is made
        app.select_modelled_all(&[floor, far]);
        let _ = app.update(Message::JoinPlanes("Connection"));
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::NotTouching));
        assert_eq!(joins(&app).len(), 1);
        // two slabs that lie over each other run parallel: square, but no mitre
        let upper = app.add_element("Slab", None, slab([(0.0, -1.0), (7.0, -1.0), (7.0, 1.0), (0.0, 1.0)], 0.2)).unwrap();
        app.select_modelled_all(&[floor, upper]);
        let _ = app.update(Message::JoinPlanes("Connection"));
        let second = *joins(&app).iter().find(|j| **j != made[0]).expect("a join of two slabs");
        app.select_modelled(second);
        let _ = app.update(Message::JoinFinish(bim_core::EdgeFinish::Mitre));
        assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::Parallel));
        assert_eq!(line_of(&app, second).1.finish, None);
        // a column is no planar element
        let (mut app, column, beam) = i_column_and_beam();
        app.select_modelled_all(&[column, beam]);
        assert!(!app.selected_planars());
    }

    #[test]
    fn three_walls_meeting_at_one_point_are_one_join() {
        let mut app = App::default();
        app.new_model("Level 0");
        let east = app.add_element("East", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        let north = app.add_element("North", None, wall(DVec2::ZERO, DVec2::new(0.0, 4.0))).unwrap();
        let west = app.add_element("West", None, wall(DVec2::ZERO, DVec2::new(-3.0, 0.0))).unwrap();
        app.keep_model_history();
        app.select_modelled_all(&[north, east, west]);
        assert!(app.selected_wall_node() && !app.selected_planars());
        let _ = app.update(Message::JoinWallsThrough("Connection"));
        assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
        let made = joins(&app);
        assert_eq!(made.len(), 1, "one connection of all three");
        let members = |app: &App| match &app.modeller.model.get(made[0]).unwrap().shape {
            Shape::Connection(c) => (c.kind, c.members().collect::<Vec<_>>()),
            _ => unreachable!(),
        };
        // the one picked first runs through, the others stop at its face
        assert_eq!(members(&app), (ConnectionKind::Butt, vec![north, east, west]));
        // selected, and marked where the three meet
        assert_eq!(app.selected_modelled(), made);
        let marks = app.join_marks(iced::Color::BLACK, iced::Color::WHITE).expect("a mark");
        let at = marks.marks.iter().find(|m| m.0 == made[0]).expect("the mark of the join").1;
        assert!(at.x.abs() < 0.3 && at.y.abs() < 0.3, "{at}");
        let finishes = |app: &App, id| app.modeller.model.wall_joints(id).into_iter().map(|j| j.finish).collect::<Vec<_>>();
        assert!(finishes(&app, east).contains(&WallFinish::Stops), "{:?}", finishes(&app, east));
        // the wall's own list shows how the node is finished
        app.select_modelled(east);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Joints").is_ok() && ui.find("Stops against it").is_ok());
        }
        // another wall runs through: picked in the join's properties
        app.select_modelled(made[0]);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("One runs through").is_ok() && ui.find("All mitred").is_ok());
        }
        let _ = app.update(Message::JoinThrough(west));
        assert_eq!(members(&app).1[0], west);
        assert_eq!(members(&app).1.len(), 3);
        // or all are mitred to the centre
        let _ = app.update(Message::JoinKind(ConnectionKind::Mitre));
        assert_eq!(members(&app).0, ConnectionKind::Mitre);
        assert!(finishes(&app, east).iter().all(|f| *f == WallFinish::Mitre), "{:?}", finishes(&app, east));
        // asked for again with all mitred: the same join changes, no second is made
        app.select_modelled_all(&[north, east, west]);
        let _ = app.update(Message::JoinWallsThrough("Connection"));
        assert_eq!(joins(&app).len(), 1);
        assert_eq!(members(&app).0, ConnectionKind::Butt);
        app.select_modelled_all(&[north, east, west]);
        let _ = app.update(Message::JoinWallsMitre("Connection"));
        assert_eq!(joins(&app).len(), 1);
        assert_eq!(members(&app).0, ConnectionKind::Mitre);
        // walls that do not meet there are refused
        let apart = app.add_element("Apart", None, wall(DVec2::new(30.0, 0.0), DVec2::new(35.0, 0.0))).unwrap();
        app.select_modelled_all(&[north, east, apart]);
        let _ = app.update(Message::JoinWallsThrough("Connection"));
        assert!(app.modeller.refusal.is_some());
        assert_eq!(joins(&app).len(), 1);
    }

    #[test]
    fn connect_frame_joins_the_steel_members_that_meet_in_one_step() {
        let mut app = App::default();
        app.new_model("Level 0");
        let steel = |start: [f64; 3], end: [f64; 3], profile: &str, roll: f64| Shape::Linear(LinearDef { start: DVec3::from(start), end: DVec3::from(end), profile: ProfileDef::steel(profile).unwrap(), roll, role: Default::default() });
        let column = app.add_element("Column", None, steel([0.0, 0.0, 0.0], [0.0, 0.0, 4.0], "HEA 200", std::f64::consts::FRAC_PI_2)).unwrap();
        let beam = app.add_element("Beam", None, steel([0.0, 0.0, 3.0], [5.0, 0.0, 3.0], "IPE 300", 0.0)).unwrap();
        let _secondary = app.add_element("Secondary", None, steel([2.5, 0.0, 3.0], [2.5, 4.0, 3.0], "IPE 200", 0.0)).unwrap();
        app.keep_model_history();
        let before = app.modeller.model.len();
        let _ = app.update(Message::ConnectFrame);
        let kinds: Vec<ConnectionKind> = joins(&app).into_iter().map(|id| line_of(&app, id).0).collect();
        assert_eq!(kinds.iter().filter(|k| matches!(k, ConnectionKind::EndPlate(_))).count(), 1, "{kinds:?}");
        assert_eq!(kinds.iter().filter(|k| matches!(k, ConnectionKind::FinPlate(_))).count(), 1, "{kinds:?}");
        // the end plate joins the column and the beam, and says so in the status line
        assert!(app.modeller.model.connections_of(column).any(|e| matches!(&e.shape, Shape::Connection(c) if c.joins(beam) && matches!(c.kind, ConnectionKind::EndPlate(_)))));
        assert!(matches!(&app.status, crate::app::Status::Loaded(said) if said.contains("1 end plate") && said.contains("1 fin plate")), "{:?}", app.status);
        assert!(app.modeller.refusal.is_none());
        // asked again there is nothing to join, and one undo takes all of it back
        let joined = app.modeller.model.clone();
        let _ = app.update(Message::ConnectFrame);
        assert_eq!(app.modeller.model, joined);
        app.keep_model_history();
        let _ = app.update(Message::Undo);
        assert!(joins(&app).iter().all(|id| !matches!(line_of(&app, *id).0, ConnectionKind::EndPlate(_) | ConnectionKind::FinPlate(_))));
        assert!(app.modeller.model.len() <= before);
    }

    #[test]
    fn an_end_plate_goes_against_the_web_of_an_i_section_when_asked() {
        let (mut app, column, beam) = i_column_and_beam();
        app.select_modelled_all(&[column, beam]);
        let _ = app.update(Message::Connect(ConnectionKind::EndPlate(bim_core::join::EndPlate::default()), "End plate"));
        let join = joins(&app)[0];
        let follows = |app: &App| match line_of(app, join).0 {
            ConnectionKind::EndPlate(p) => p.follows_profile,
            _ => panic!("an end plate"),
        };
        assert!(!follows(&app));
        app.select_modelled(join);
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            assert!(ui.find("Plate against the web").is_ok());
        }
        app.keep_model_history();
        let _ = app.update(Message::JoinOnWeb(true));
        assert!(follows(&app));
        let _ = app.update(Message::Undo);
        assert!(!follows(&app));
    }
}

pub mod options {
    //! Design options and variants: a terraced house with a dormer, an extension of 1.2 m or of
    //! 2.4 m and a garage, in the variants Basis, Comfort and Maximaal.
    use suite_modeller::options::{quantities, Quantities};
    use suite_modeller::explorer::ExplorerRow;
    use crate::app::ext::*;
    use crate::app::kinds::modeller::explorer::ExplorerMessage;
    use crate::app::kinds::modeller::options::{OptionField, OptionsMessage};
    use crate::app::{App, Message};
    use crate::loaders::{load_with, Progress, Source};
    use bim_core::{ElementId, Shape};
    use openaec_ui::Language;
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::process::Command;
    use std::sync::Arc;

    const BASIS: Quantities = Quantities { elements: 11, walls: 34.56, slabs: 38.64 };
    const COMFORT: Quantities = Quantities { elements: 20, walls: 41.0, slabs: 43.76 };
    const MAXIMAAL: Quantities = Quantities { elements: 26, walls: 52.16, slabs: 57.04 };

    fn send(app: &mut App, m: OptionsMessage) {
        let _ = app.update(Message::Explorer(ExplorerMessage::Options(m)));
    }

    fn house() -> App {
        let mut app = App::default();
        app.modeller.in_modeller = true;
        app.add_housing_demo();
        app
    }

    /// The connections of the project as (kind, primary, secondary) by name, sorted.
    fn connections(app: &App) -> Vec<String> {
        let name = |id| app.modeller.model.get(id).map_or_else(String::new, |e| e.name.clone());
        let mut found: Vec<String> = app
            .modeller
            .options
            .all(&app.modeller.model)
            .filter_map(|e| match &e.shape {
                Shape::Connection(c) => Some(format!("{:?} {} {}", c.kind, name(c.primary), name(c.secondary))),
                _ => None,
            })
            .collect();
        found.sort();
        found
    }

    #[test]
    fn the_housing_demo_has_no_connection_elements_before_and_after_the_rule_table() {
        // its walls are joined at their corners by the walls themselves, so no connection element
        // exists; a connection that appeared here would be the rule table joining what it must not
        assert_eq!(connections(&house()), Vec::<String>::new());
    }

    #[test]
    fn the_housing_demo_has_no_corner_left_unjoined() {
        for variant in [None, Some("Basis"), Some("Comfort"), Some("Maximaal")] {
            let mut app = house();
            if let Some(v) = variant {
                send(&mut app, OptionsMessage::Activate(Some(v.into())));
            }
            let corners = app.unjoined_corners();
            assert!(corners.is_empty(), "{variant:?}: unjoined corners at {corners:?}");
        }
    }

    #[test]
    fn the_housing_demo_names_its_levels_walls_and_options_in_the_language_of_the_window() {
        let names = |language: openaec_ui::Language| {
            crate::app::set_ui_language(language);
            let mut app = App::default();
            app.modeller.in_modeller = true;
            app.add_housing_demo();
            let mut names: Vec<String> = app.document.levels().iter().map(|l| l.name.clone()).collect();
            names.extend(app.modeller.options.options.iter().map(|o| o.name.clone()));
            names
        };
        let dutch = names(openaec_ui::Language::Dutch);
        for expected in ["Begane grond", "Eerste verdieping", "Dakkapel", "Uitbouw 1,2 m", "Uitbouw 2,4 m", "Garage"] {
            assert!(dutch.iter().any(|n| n == expected), "{expected} in {dutch:?}");
        }
        let english = names(openaec_ui::Language::English);
        for expected in ["Ground floor", "First floor", "Dormer", "Extension 1.2 m", "Extension 2.4 m"] {
            assert!(english.iter().any(|n| n == expected), "{expected} in {english:?}");
        }
    }

    fn same(a: Quantities, b: Quantities, what: &str) {
        assert_eq!(a.elements, b.elements, "{what}: elements");
        assert!((a.walls - b.walls).abs() < 1e-6, "{what}: walls {} m3, not {}", a.walls, b.walls);
        assert!((a.slabs - b.slabs).abs() < 1e-6, "{what}: slabs {} m3, not {}", a.slabs, b.slabs);
    }

    /// The quantities of the variant named (none: the base alone), as the app shows it.
    fn shown(app: &mut App, variant: Option<&str>) -> Quantities {
        send(app, OptionsMessage::Activate(variant.map(str::to_string)));
        quantities(&app.modeller.model)
    }

    /// The elements (without joins) of a model.
    fn bodies(model: &bim_core::Model) -> BTreeSet<ElementId> {
        model.iter().filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect()
    }

    // ---- the data model and the filtering

    #[test]
    fn the_variants_of_the_terraced_house_hold_what_was_worked_out_by_hand() {
        let mut app = house();
        // Basis: two storeys of walls on a 5.4 x 9 m centre line, 0.2 thick, 3 m high:
        // 2 x 28.8 x 0.2 x 3 = 34.56 m3; three slabs of 5.6 x 9.2 x 0.25 = 3 x 12.88 = 38.64 m3
        same(shown(&mut app, Some("Basis")), BASIS, "Basis");
        // Comfort: the dormer's walls (10 m x 0.2 x 2.5 = 5.0) and slab (3.2 x 2.2 x 0.25 = 1.76)
        // added, the extension's walls (7.8 m x 0.2 x 3 = 4.68) and two slabs (2 x 5.6 x 1.2 x
        // 0.25 = 3.36) added, the rear wall it takes away (5.4 x 0.2 x 3 = 3.24) less
        same(shown(&mut app, Some("Comfort")), COMFORT, "Comfort");
        // Maximaal: the extension of 2.4 m (10.2 m x 0.6 = 6.12; 2 x 5.6 x 2.4 x 0.25 = 6.72) and
        // the garage (18 m x 0.2 x 2.7 = 9.72; 2 x 3.2 x 6.2 x 0.25 = 9.92)
        same(shown(&mut app, Some("Maximaal")), MAXIMAAL, "Maximaal");
        same(shown(&mut app, None), BASIS, "the base alone");
        // what is shown is what the view, the plans and the schedules are made of
        same(shown(&mut app, Some("Comfort")), COMFORT, "Comfort again");
        let scene = app.model.clone().unwrap();
        let in_view: BTreeSet<u64> = scene.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
        assert!(bodies(&app.modeller.model).iter().all(|id| in_view.contains(&id.0)), "every element of the variant is in the view");
        let parked: Vec<u64> = app.modeller.options.parked.iter().map(|e| e.id.0).collect();
        assert!(!parked.is_empty() && parked.iter().all(|id| !in_view.contains(id)), "what the variant leaves out is not");
    }

    #[test]
    fn an_exclusive_group_holds_one_option_at_a_time() {
        let mut app = house();
        let comfort = app.modeller.options.variant("Comfort").unwrap().options.clone();
        assert_eq!(comfort, ["dormer", "extension-1-2-m"]);
        // the other extension in Comfort takes the place of the first
        send(&mut app, OptionsMessage::InVariant("Comfort".into(), "extension-2-4-m".into(), true));
        assert_eq!(app.modeller.options.variant("Comfort").unwrap().options, ["dormer", "extension-2-4-m"]);
        // editing an option shows it in the place of the others of its group
        send(&mut app, OptionsMessage::Activate(Some("Maximaal".into())));
        send(&mut app, OptionsMessage::Edit(Some("extension-1-2-m".into())));
        assert_eq!(app.modeller.options.choice(), ["dormer", "garage", "extension-1-2-m"]);
        let short = app.modeller.options.option("extension-1-2-m").unwrap().elements.clone();
        let long = app.modeller.options.option("extension-2-4-m").unwrap().elements.clone();
        assert!(short.iter().all(|id| app.modeller.model.get(*id).is_some()));
        assert!(long.iter().all(|id| app.modeller.model.get(*id).is_none()));
        // a variant made of an option and its group mate keeps one
        assert!(app.modeller.options.add_variant("Both", &["extension-1-2-m", "extension-2-4-m"]).is_ok());
        assert_eq!(app.modeller.options.variant("Both").unwrap().options.len(), 1);
    }

    #[test]
    fn a_new_element_goes_into_the_option_edited_and_undo_takes_it_back() {
        let mut app = house();
        send(&mut app, OptionsMessage::Edit(Some("garage".into())));
        let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::new(3.0, 14.0), end: glam::DVec2::new(5.0, 14.0), base: 0.0, height: 2.7 };
        let id = app.add_element("Wall", None, Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        assert_eq!(app.modeller.options.option_of(id), Some("garage"));
        // the base shown: the garage and its new wall are parked, not gone
        send(&mut app, OptionsMessage::Edit(None));
        send(&mut app, OptionsMessage::Activate(Some("Basis".into())));
        assert!(app.modeller.model.get(id).is_none() && app.modeller.options.parked.iter().any(|e| e.id == id));
        // back, step by step: the garage edited again, then the wall gone with its option
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.get(id).is_some(), "the garage is edited again");
        assert_eq!(app.modeller.options.editing.as_deref(), Some("garage"));
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model.get(id).is_none() && app.modeller.options.option_of(id).is_none());
        // the option itself is deleted with its elements
        let garage: Vec<ElementId> = app.modeller.options.option("garage").unwrap().elements.iter().copied().collect();
        send(&mut app, OptionsMessage::DeleteOption("garage".into()));
        // it has elements: what becomes of them is asked, and here they go with it
        assert_eq!(app.modeller.options_ui.deleting.as_deref(), Some("garage"));
        send(&mut app, OptionsMessage::ConfirmDelete("garage".into(), false));
        assert!(app.modeller.options.option("garage").is_none());
        assert!(garage.iter().all(|id| app.modeller.model.get(*id).is_none() && !app.modeller.options.parked.iter().any(|e| e.id == *id)));
        assert_eq!(app.modeller.options.variant("Maximaal").unwrap().options, ["dormer", "extension-2-4-m"]);
    }

    #[test]
    fn selected_elements_move_to_an_option_and_an_option_takes_base_elements_away() {
        let mut app = house();
        send(&mut app, OptionsMessage::Activate(None));
        let wall = app.modeller.model.iter().find(|e| e.name.starts_with("Wall")).unwrap().id;
        app.select_elements(&[wall]);
        send(&mut app, OptionsMessage::AssignSelected(Some("garage".into())));
        assert_eq!(app.modeller.options.option_of(wall), Some("garage"));
        assert!(app.modeller.model.get(wall).is_none(), "the base alone no longer shows it");
        send(&mut app, OptionsMessage::Edit(Some("garage".into())));
        app.select_elements(&[wall]);
        send(&mut app, OptionsMessage::AssignSelected(None));
        assert_eq!(app.modeller.options.option_of(wall), None);
        // taken away by the dormer: the dormer shown leaves it out
        app.select_elements(&[wall]);
        send(&mut app, OptionsMessage::RemoveSelected("dormer".into(), true));
        assert!(app.modeller.options.option("dormer").unwrap().removes.contains(&wall));
        send(&mut app, OptionsMessage::Edit(Some("dormer".into())));
        assert!(app.modeller.model.get(wall).is_none());
        send(&mut app, OptionsMessage::RestoreAll("dormer".into()));
        assert!(app.modeller.model.get(wall).is_some());
    }

    #[test]
    fn options_and_variants_are_named_added_and_refused_in_the_panel() {
        let mut app = house();
        send(&mut app, OptionsMessage::NewOptionName("Dormer".into()));
        send(&mut app, OptionsMessage::AddOption);
        assert_eq!(app.modeller.options_ui.refusal, Some(bim_core::options::OptionsRefusal::NameTaken));
        send(&mut app, OptionsMessage::NewOptionName("Veranda".into()));
        send(&mut app, OptionsMessage::NewOptionGroup("garden".into()));
        send(&mut app, OptionsMessage::AddOption);
        assert_eq!(app.modeller.options.option("veranda").unwrap().group.as_deref(), Some("garden"));
        send(&mut app, OptionsMessage::Typed("veranda".into(), OptionField::Name, "Porch".into()));
        send(&mut app, OptionsMessage::TypedDone);
        assert_eq!(app.modeller.options.option("veranda").unwrap().name, "Porch");
        // a variant of what is shown now
        send(&mut app, OptionsMessage::Activate(Some("Comfort".into())));
        send(&mut app, OptionsMessage::NewVariantName("Comfort plus".into()));
        send(&mut app, OptionsMessage::AddVariant);
        assert_eq!(app.modeller.options.variant("Comfort plus").unwrap().options, ["dormer", "extension-1-2-m"]);
        assert_eq!(app.modeller.options.active.as_deref(), Some("Comfort plus"));
        // the explorer lists them; a click on a variant shows it
        app.modeller.explorer_open.extend(["options".to_string(), "variants".to_string()]);
        let rows: Vec<ExplorerRow> = app.explorer_rows(Language::English);
        let row = |label: &str| rows.iter().find(|r| r.label == label).cloned().unwrap_or_else(|| panic!("no row {label}"));
        assert_eq!(row("Design options").count, Some(5));
        assert_eq!(row("Variants").count, Some(4));
        assert_eq!(row("Comfort plus").beside, "shown");
        assert_eq!(row("Base").beside, "editing");
        let _ = app.update(Message::Explorer(row("Maximaal").on_click));
        same(quantities(&app.modeller.model), MAXIMAAL, "Maximaal from the explorer");
        // the right pane shows the panel with its Git tick
        let p = app.theme.palette();
        let messages: Vec<Message> = {
            let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 2400.0), app.options_panel(p, Language::English).expect("the panel"));
            assert!(ui.find("Keep in Git").is_ok() && ui.find("Add option").is_ok());
            ui.click("Base only").expect("the tick of the base alone");
            ui.into_messages().collect()
        };
        for m in messages {
            let _ = app.update(m);
        }
        assert_eq!(app.modeller.options.active, None);
    }

    // ---- the files and Git

    fn git(folder: &Path, args: &[&str]) -> String {
        let out = Command::new("git").arg("-C").arg(folder).args(args).output().expect("git runs");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A folder that is a checkout with a name and an address of its own; none without git.
    fn checkout() -> Option<tempfile::TempDir> {
        if !suite_domain::project_git::installed() {
            return None;
        }
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        for (k, v) in [("user.name", "Tester"), ("user.email", "tester@firm.example"), ("commit.gpgsign", "false")] {
            git(dir.path(), &["config", k, v]);
        }
        Some(dir)
    }

    fn subjects(folder: &Path) -> Vec<String> {
        git(folder, &["log", "--format=%s"]).lines().map(str::to_string).collect()
    }

    #[test]
    fn a_project_kept_in_git_is_a_file_per_option_and_variant_and_a_commit_per_save() {
        let Some(repo) = checkout() else { return };
        // the project in a folder of a checkout: that checkout keeps it
        let folder = repo.path().join("rijwoning");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("rij.ifcx");
        let mut app = house();
        send(&mut app, OptionsMessage::Git(true));
        let saved = app.save_design_now(&path).unwrap();
        assert!(!folder.join(".git").exists(), "the checkout around it is used");
        for f in ["rij.ifcx", "options/dormer.ifcx", "options/extension-1-2-m.ifcx", "options/extension-2-4-m.ifcx", "options/garage.ifcx", "variants/basis.ifcx", "variants/comfort.ifcx", "variants/maximaal.ifcx"] {
            assert!(folder.join(f).is_file(), "{f}");
        }
        assert_eq!(saved.written, 8);
        assert!(matches!(&saved.commit, Ok(Some(_))), "{:?}", saved.commit);
        assert_eq!(subjects(repo.path()), ["Save: project 'rij' started, option 'Dormer' added, option 'Extension 1.2 m' added, option 'Extension 2.4 m' added, option 'Garage' added, variant 'Basis' added, variant 'Comfort' added, variant 'Maximaal' added"]);
        // only the project's files are committed
        std::fs::write(repo.path().join("notes.txt"), "not the project's").unwrap();
        // a node a line
        let text = std::fs::read_to_string(folder.join("options/dormer.ifcx")).unwrap();
        assert!(text.lines().filter(|l| l.trim_start().starts_with("{\"")).count() >= 6, "{text}");
        let variant = std::fs::read_to_string(folder.join("variants/comfort.ifcx")).unwrap();
        assert!(variant.contains("\"uri\":\"../rij.ifcx\"") && variant.contains("\"uri\":\"../options/dormer.ifcx\"") && variant.contains("\"uri\":\"../options/extension-1-2-m.ifcx\""), "{variant}");
        // saved again unchanged: no file written, no commit
        let again = app.save_design_now(&path).unwrap();
        assert_eq!((again.written, &again.commit), (0, &Ok(None)));
        assert_eq!(subjects(repo.path()).len(), 1);
        // another variant shown: said so
        send(&mut app, OptionsMessage::Activate(Some("Comfort".into())));
        app.save_design_now(&path).unwrap();
        assert_eq!(subjects(repo.path())[0], "Save: variant 'Comfort' shown");
        // an option renamed, a variant removed
        send(&mut app, OptionsMessage::Typed("garage".into(), OptionField::Name, "Carport".into()));
        send(&mut app, OptionsMessage::TypedDone);
        send(&mut app, OptionsMessage::DeleteVariant("Basis".into()));
        app.save_design_now(&path).unwrap();
        assert_eq!(subjects(repo.path())[0], "Save: option 'Carport' changed, variant 'Basis' removed");
        assert!(!folder.join("variants/basis.ifcx").exists());
        // the base changed: an element of the base renamed
        send(&mut app, OptionsMessage::Activate(None));
        let wall = app.modeller.model.iter().find(|e| e.name.starts_with("Wall")).unwrap().id;
        let mut e = app.modeller.model.get(wall).unwrap().clone();
        e.name = "Front wall".into();
        app.modeller.model.insert(e);
        app.show_modelled();
        app.save_design_now(&path).unwrap();
        assert_eq!(subjects(repo.path())[0], "Save: base changed, base shown");
        assert_eq!(git(repo.path(), &["status", "--porcelain"]), "?? notes.txt");
        // the history in the right pane
        assert_eq!(app.modeller.options_ui.history.len(), 4);
        assert_eq!(app.modeller.options_ui.history[0].subject, "Save: base changed, base shown");
    }

    #[test]
    fn a_project_kept_in_git_opens_again_as_it_was_and_each_variant_file_opens_as_that_variant() {
        let Some(repo) = checkout() else { return };
        let path = repo.path().join("rij.ifcx");
        let mut app = house();
        send(&mut app, OptionsMessage::Git(true));
        send(&mut app, OptionsMessage::Activate(Some("Comfort".into())));
        app.save_design_now(&path).unwrap();
        // opened again: the same options, variants and elements
        let mut back = App::default();
        back.modeller.in_modeller = true;
        back.set_model(Arc::new(load_with(&Source::File(path.clone()), &Progress::default()).unwrap()));
        let (a, b) = (&app.modeller.options, &back.modeller.options);
        assert_eq!((&a.options, &a.variants, &a.active, a.git), (&b.options, &b.variants, &b.active, b.git));
        assert_eq!(back.modeller.file.as_deref(), Some(path.as_path()));
        assert!(matches!(&back.save_target, Some(crate::app::SaveTarget::Model(to, _)) if *to == path), "Save writes over the project that was opened");
        let all = |app: &App| -> BTreeSet<ElementId> { app.modeller.options.all(&app.modeller.model).filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect() };
        assert_eq!(all(&back), all(&app));
        for (variant, q) in [(Some("Basis"), BASIS), (Some("Comfort"), COMFORT), (Some("Maximaal"), MAXIMAAL), (None, BASIS)] {
            same(shown(&mut back, variant), q, &format!("{variant:?} opened again"));
        }
        // a variant's file read by the ordinary loader: the elements of that variant
        for (name, q) in [("Basis", BASIS), ("Comfort", COMFORT), ("Maximaal", MAXIMAAL)] {
            let file = repo.path().join(crate::export::variants::variant_file(name));
            let loaded = load_with(&Source::File(file.clone()), &Progress::default()).unwrap();
            let defined: BTreeSet<ElementId> = loaded.project.elements.iter().filter_map(|d| serde_json::from_value::<bim_core::Element>(d.clone()).ok()).filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect();
            let choice = app.modeller.options.choice_of(Some(name));
            assert_eq!(defined, bodies(&app.modeller.options.model_of(&app.modeller.model, &choice)), "{name}");
            // and in the Modeller: shown to look at, not tied to a file to save over
            let mut look = App::default();
            look.modeller.in_modeller = true;
            look.set_model(Arc::new(loaded));
            same(quantities(&look.modeller.model), q, name);
            assert!(look.modeller.file.is_none() && look.modeller.options_ui.composed && look.modeller.options.is_empty());
        }
    }

    #[test]
    fn without_git_the_options_are_kept_in_the_one_file() {
        let mut app = house();
        send(&mut app, OptionsMessage::Activate(Some("Maximaal".into())));
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "rij.ifcx").unwrap();
        let loaded = load_with(&Source::Bytes { name: "rij.ifcx".into(), data: Arc::new(bytes) }, &Progress::default()).unwrap();
        let mut back = App::default();
        back.modeller.in_modeller = true;
        back.set_model(Arc::new(loaded));
        assert_eq!(back.modeller.options.options, app.modeller.options.options);
        assert_eq!(back.modeller.options.variants, app.modeller.options.variants);
        same(quantities(&back.modeller.model), MAXIMAAL, "Maximaal opened again");
        for (variant, q) in [(Some("Basis"), BASIS), (Some("Comfort"), COMFORT), (None, BASIS)] {
            same(shown(&mut back, variant), q, &format!("{variant:?} from the one file"));
        }
    }
}

pub mod reference_height {
    //! The project's zero level against NAP: typed in the Levels tab, shown on the levels and on
    //! the level marks of a section, and kept in the saved file.
    use crate::app::ext::*;
    use crate::app::{App, ExplorerTab, Message};
    use crate::loaders::{load_with, Progress, Source};
    use crate::model::{Layer, Model};
    use bim_core::LevelBasis;
    use openaec_ui::Language;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// A triangle on two levels: ground at 0 and a first floor at 3 m above the project zero.
    fn two_levels() -> Arc<Model> {
        let layer = Layer { name: "Slab".into(), color: [0.8, 0.8, 0.8], positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], indices: vec![0, 1, 2], ..Layer::default() };
        let mut model = Model::new(PathBuf::from("peil.rvt"), "Revit", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        Arc::new(model)
    }

    fn shows(app: &App, text: &str) -> bool {
        iced_test::simulator(app.explorer_body(crate::theme::ThemeKind::Light.palette(), Language::English)).find(text).is_ok()
    }

    fn send(app: &mut App, message: Message) {
        let _ = app.update(message);
    }

    #[test]
    fn the_levels_and_the_level_marks_show_their_height_against_nap_and_it_is_kept_in_the_file() {
        let mut app = App::default();
        app.set_model(two_levels());
        send(&mut app, Message::ExplorerTab(ExplorerTab::Levels));
        assert!(shows(&app, "+3.000 m") && shows(&app, "Zero level above NAP (m)"), "relative to the zero until it is told otherwise");

        // the zero lies 1.25 m above NAP; typed with a decimal comma, a half-typed number waits
        send(&mut app, Message::ReferenceHeight("1,25".into()));
        assert_eq!(app.document.reference_height(), Some(1.25));
        send(&mut app, Message::ReferenceHeight("1,2x".into()));
        assert_eq!(app.document.reference_height(), Some(1.25), "not a number: the height stays");
        send(&mut app, Message::ReferenceHeight("1,25".into()));
        send(&mut app, Message::LevelBasis(LevelBasis::Nap));
        assert!(shows(&app, "NAP +4.250 m") && shows(&app, "NAP +1.250 m"));
        send(&mut app, Message::LevelBasis(LevelBasis::Both));
        assert!(shows(&app, "+3.000 = NAP +4.250 m") && shows(&app, "+0.000 = NAP +1.250 m"));

        // a level mark in a section says both
        let section: Arc<str> = app.document.add_section("Section A", [0.0, 0.0], [8.0, 0.0], 6.0).unwrap().into();
        send(&mut app, Message::AddLevelMark(section.clone(), [1.0, 2.7]));
        assert_eq!(app.document.view_notes(&section).unwrap()[0].text, "+2.700 = NAP +3.950");

        // saved and opened again: the height, the basis and the mark are as they were
        let model = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&model, &app.document_now(), "peil.ifcx").unwrap();
        let loaded = load_with(&Source::Bytes { name: "peil.ifcx".into(), data: Arc::new(bytes) }, &Progress::default()).unwrap();
        let mut back = App::default();
        back.set_model(Arc::new(loaded));
        send(&mut back, Message::ExplorerTab(ExplorerTab::Levels));
        assert_eq!((back.document.reference_height(), back.document.level_basis()), (Some(1.25), LevelBasis::Both));
        assert_eq!(back.document.view_notes(&section).unwrap()[0].text, "+2.700 = NAP +3.950");
        assert!(shows(&back, "+3.000 = NAP +4.250 m"));

        // emptied, the project says no height: levels are shown against the zero again
        send(&mut back, Message::ReferenceHeight(String::new()));
        assert_eq!(back.document.reference_height(), None);
        assert!(shows(&back, "+3.000 m"));
        assert_eq!(back.document.view_notes(&section).unwrap()[0].text, "+2.700");
    }
}

pub mod options_loose_ends {
    //! The loose ends of the design options: a variant's own file is looked at and not edited or
    //! saved over, its joins come along, the project row shows the Git tick, an option with
    //! elements asks what becomes of them before it goes, and the panel reads in Dutch.
    use suite_modeller::explorer::ExplorerRow;
    use suite_modeller::options::quantities;
    use suite_modeller::ModelTool;
    use crate::app::ext::*;
    use crate::app::kinds::modeller::explorer::ExplorerMessage;
    use crate::app::kinds::modeller::options::OptionsMessage;
    use crate::app::{App, Message, Status};
    use crate::loaders::{load_with, Progress, Source};
    use bim_core::element::PlanarForm;
    use bim_core::options::OptionsRefusal;
    use bim_core::{ConnectionDef, ConnectionKind, ElementId, PlanarDef, Shape};
    use glam::DVec2;
    use openaec_ui::Language;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    fn send(app: &mut App, m: OptionsMessage) {
        let _ = app.update(Message::Explorer(ExplorerMessage::Options(m)));
    }

    fn house() -> App {
        let mut app = App::default();
        app.modeller.in_modeller = true;
        app.add_housing_demo();
        app
    }

    #[test]
    fn the_quantities_in_the_pane_are_added_up_from_the_bodies_already_made() {
        use suite_modeller::options::quantities_shown;
        let mut app = house();
        let same = |app: &App, what: &str| {
            let (model, kept) = (&app.modeller.model, &app.modeller.kept);
            let known = model.volumes_of(|e| kept.shown.get(&e.id).map(|_| 0.0));
            assert!(known.is_some(), "{what}: the body of every wall and slab is there");
            let (shown, made) = (quantities_shown(model, kept), quantities(model));
            assert_eq!(shown.elements, made.elements, "{what}");
            assert!((shown.walls - made.walls).abs() < 1e-6 && (shown.slabs - made.slabs).abs() < 1e-6, "{what}: {shown:?}, not {made:?}");
            shown
        };
        let base = same(&app, "the base");
        assert!(base.walls > 1.0 && base.slabs > 1.0);
        let variant = app.modeller.options.variants.last().expect("a variant").name.clone();
        send(&mut app, OptionsMessage::Activate(Some(variant)));
        assert_ne!(same(&app, "a variant"), base);
        // a wall more, that crosses another
        let level = app.document.levels().first().map(|l| l.path.clone());
        let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(1.0, -1.0), end: DVec2::new(1.0, 2.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let before = same(&app, "before the wall");
        app.add_element("Wall", level, shape).unwrap();
        assert!(same(&app, "a wall more").walls > before.walls);
    }

    /// The elements (without joins) of the model shown.
    fn bodies(app: &App) -> BTreeSet<ElementId> {
        app.modeller.model.iter().filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect()
    }

    /// Every element of the project (without joins), whatever the variant shown leaves out.
    fn everything(app: &App) -> BTreeSet<ElementId> {
        app.modeller.options.all(&app.modeller.model).filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect()
    }

    /// The project with a base wall A (0,0)-(5,0) and an option "Annex" with wall B (2.5,-2)-(2.5,2)
    /// crossing it, and a cut join of A through B (a base element's join); a base wall D (0,3)-(5,3)
    /// and the option's wall C (4.5,2.5)-(4.5,3.5) crossing it, with a join of C through D (an
    /// option element's join); saved as the files of a project kept in Git (not committed) in
    /// `folder`. Gives the app, the walls A, B, C, D and the joins.
    fn crossing(folder: &Path) -> (App, [ElementId; 4], [ElementId; 2]) {
        let mut app = App::default();
        app.modeller.in_modeller = true;
        app.new_model("Ground floor");
        let level = app.document.levels().first().map(|l| l.path.clone());
        let wall = |app: &mut App, a: DVec2, b: DVec2| {
            let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
            app.add_element("Wall", level.clone(), shape).unwrap()
        };
        let a = wall(&mut app, DVec2::new(0.0, 0.0), DVec2::new(5.0, 0.0));
        let d = wall(&mut app, DVec2::new(0.0, 3.0), DVec2::new(5.0, 3.0));
        let id = app.modeller.options.add_option("Annex", None).unwrap();
        send(&mut app, OptionsMessage::Edit(Some(id)));
        let b = wall(&mut app, DVec2::new(2.5, -2.0), DVec2::new(2.5, 2.0));
        let c = wall(&mut app, DVec2::new(4.5, 2.5), DVec2::new(4.5, 3.5));
        let join = app.add_element("Cut", level.clone(), Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, a, b))).unwrap();
        let join2 = app.add_element("Cut", level, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, c, d))).unwrap();
        send(&mut app, OptionsMessage::Edit(None));
        app.modeller.options.add_variant("With annex", &["annex"]).unwrap();
        send(&mut app, OptionsMessage::Activate(Some("With annex".into())));
        let saved = app.save_design_now(&folder.join("huis.ifcx")).unwrap();
        assert!(saved.written >= 3, "{saved:?}");
        (app, [a, b, c, d], [join, join2])
    }

    fn open(path: &Path) -> App {
        let mut look = App::default();
        look.modeller.in_modeller = true;
        look.set_model(Arc::new(load_with(&Source::File(path.to_path_buf()), &Progress::default()).unwrap()));
        look
    }

    // ---- a variant's own file is looked at

    #[test]
    fn a_variant_file_opened_directly_is_not_edited_and_not_saved_over() {
        let dir = tempfile::tempdir().unwrap();
        let (_, [a, ..], _) = crossing(dir.path());
        let file: PathBuf = dir.path().join("variants").join("with-annex.ifcx");
        let on_disk = std::fs::read(&file).unwrap();
        let mut look = open(&file);
        assert!(look.modeller.options_ui.composed);
        let before = look.modeller.model.clone();
        assert!(before.get(a).is_some());
        // its tab is named after the file
        assert_eq!(look.model.as_ref().unwrap().file_name(), "with-annex.ifcx");
        // a tool does not come on
        look.set_model_tool(Some((ModelTool::Wall, "Wall")));
        assert!(look.modeller.tool.is_none(), "no tool on a file for viewing");
        assert_eq!(look.modeller.options_ui.refusal, Some(OptionsRefusal::ViewOnly));
        // a wall picked and deleted stays
        let _ = look.update(Message::Explorer(ExplorerMessage::Select(vec![a])));
        assert!(look.delete_modelled());
        look.keep_model_history();
        assert_eq!(look.modeller.model, before, "the model is as the file gave it");
        assert!(matches!(look.status, Status::Error(_)), "{:?}", look.status);
        // Save over the file is refused, and the file is as it was
        look.status = Status::Ready;
        let task = look.start_save(file.clone(), true);
        assert!(matches!(look.status, Status::Error(_)), "{:?}", look.status);
        drop(task);
        assert_eq!(std::fs::read(&file).unwrap(), on_disk);
    }

    // ---- its joins come along

    #[test]
    fn a_variant_file_opened_directly_holds_the_joins_of_its_option_to_a_base_element() {
        let dir = tempfile::tempdir().unwrap();
        let (app, [a, b, c, d], [join, join2]) = crossing(dir.path());
        // in the project: the joins are of the base and the option, shown with the variant
        let all = |app: &App| -> BTreeSet<ElementId> { app.modeller.model.iter().map(|e| e.id).collect() };
        assert_eq!(all(&app), BTreeSet::from([a, b, c, d, join, join2]));
        // the variant's file: the base walls, the option's walls and the joins between them
        let look = open(&dir.path().join("variants").join("with-annex.ifcx"));
        assert_eq!(all(&look), BTreeSet::from([a, b, c, d, join, join2]), "the joins of base walls with the option's walls come along");
        let joined = look.modeller.model.get(join).map(|e| e.shape.clone());
        assert_eq!(joined, Some(Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, a, b))), "a base wall cuts the option's wall");
        let joined = look.modeller.model.get(join2).map(|e| e.shape.clone());
        assert_eq!(joined, Some(Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, c, d))), "the option's wall cuts a base wall");
        // the base alone has no join
        let base = open(&dir.path().join("huis.ifcx"));
        assert_eq!(all(&base), BTreeSet::from([a, d]));
    }

    // ---- the project row

    #[test]
    fn the_project_row_shows_the_projects_panel_with_the_git_tick() {
        let mut app = house();
        let wall = app.modeller.model.iter().find(|e| e.name.starts_with("Wall")).unwrap().id;
        let _ = app.update(Message::Explorer(ExplorerMessage::Select(vec![wall])));
        assert!(!app.selected_modelled().is_empty());
        let rows: Vec<ExplorerRow> = app.explorer_rows(Language::English);
        assert_eq!(rows[0].label, "Project");
        assert!(!rows[0].picked);
        let _ = app.update(Message::Explorer(rows[0].on_click.clone()));
        assert!(app.selected_modelled().is_empty(), "the project is picked, no element");
        assert!(app.explorer_rows(Language::English)[0].picked);
        // the right pane shows the project's panel, with the tick for Git
        let p = app.theme.palette();
        {
            let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 2400.0), app.options_panel(p, Language::English).expect("the panel"));
            assert!(ui.find("Keep in Git").is_ok());
        }
        // picking an element leaves the project row
        let _ = app.update(Message::Explorer(ExplorerMessage::Select(vec![wall])));
        assert!(!app.explorer_rows(Language::English)[0].picked);
    }

    // ---- an option with elements asks first

    #[test]
    fn deleting_an_option_with_elements_asks_and_moves_them_to_the_base_or_deletes_them() {
        for keep in [true, false] {
            let mut app = house();
            let base_shown = bodies(&app);
            let all_before = everything(&app);
            let dormer: BTreeSet<ElementId> = app.modeller.options.option("dormer").unwrap().elements.clone();
            assert_eq!(dormer.len(), 5, "four walls and a roof slab");
            send(&mut app, OptionsMessage::DeleteOption("dormer".into()));
            // asked: nothing is removed yet
            assert_eq!(app.modeller.options_ui.deleting.as_deref(), Some("dormer"));
            assert!(app.modeller.options.option("dormer").is_some());
            // the question is in the panel, in Dutch
            let p = app.theme.palette();
            let messages: Vec<Message> = {
                let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 2400.0), app.options_panel(p, Language::Dutch).expect("the panel"));
                assert!(ui.find("Wat gebeurt er met de elementen van 'Dormer' (5)?").is_ok());
                ui.click(if keep { "Naar de basis verplaatsen" } else { "Mee verwijderen" }).expect("the answer");
                ui.into_messages().collect()
            };
            for m in messages {
                let _ = app.update(m);
            }
            assert!(app.modeller.options_ui.deleting.is_none());
            assert!(app.modeller.options.option("dormer").is_none());
            if keep {
                assert_eq!(everything(&app), all_before, "nothing is lost");
                // in the base now: shown with the base alone
                let base = app.modeller.options.model_of(&app.modeller.model, &[]);
                let ids: BTreeSet<ElementId> = base.iter().filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect();
                assert_eq!(ids, base_shown.union(&dormer).copied().collect::<BTreeSet<_>>());
                assert_eq!(quantities(&base).elements, 16, "the base of 11 elements and the dormer's 5");
            } else {
                assert_eq!(everything(&app), all_before.difference(&dormer).copied().collect::<BTreeSet<_>>());
            }
            // one step: taken back, the option and its elements are there again
            app.undo_step();
            assert!(app.modeller.options.option("dormer").is_some());
            assert_eq!(everything(&app), all_before);
        }
        // an option without elements goes at once
        let mut app = house();
        let empty = app.modeller.options.add_option("Porch", None).unwrap();
        send(&mut app, OptionsMessage::DeleteOption(empty.clone()));
        assert!(app.modeller.options.option(&empty).is_none() && app.modeller.options_ui.deleting.is_none());
        // the question can be dropped
        send(&mut app, OptionsMessage::DeleteOption("garage".into()));
        send(&mut app, OptionsMessage::CancelDelete);
        assert!(app.modeller.options_ui.deleting.is_none() && app.modeller.options.option("garage").is_some());
    }

    // ---- the panel in Dutch

    /// Whether the panel in `language` shows `text`.
    fn shows(app: &App, language: Language, text: &str) -> bool {
        let p = app.theme.palette();
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 3000.0), app.options_panel(p, language).expect("the panel"));
        ui.find(text).is_ok()
    }

    #[test]
    fn the_options_panel_reads_in_dutch() {
        let mut app = house();
        send(&mut app, OptionsMessage::Git(true));
        // what the panel holds, in Dutch
        let dutch = ["In Git bijhouden", "Ontwerpopties", "Varianten", "Alleen de basis", "Bewerken", "Verwijderen", "Optie toevoegen", "Elementen", "Wanden (m³)", "Vloeren (m³)", "Opties in één groep sluiten elkaar uit.", "Variant van het getoonde toevoegen", "5 elementen · 0 weggehaald"];
        let missing: Vec<&&str> = dutch.iter().filter(|t| !shows(&app, Language::Dutch, t)).collect();
        assert!(missing.is_empty(), "not in Dutch: {missing:?}");
        // and none of it in English, or in the awkward words used before
        let english = ["Keep in Git", "Design options", "Variants", "Base only", "Edit", "Delete", "Add option", "Elements", "Walls (m³)", "Slabs (m³)", "Options in one group exclude each other.", "Variant of what is shown", "Bijhouden in Git", "Variant van wat getoond wordt"];
        let left: Vec<&&str> = english.iter().filter(|t| shows(&app, Language::Dutch, t)).collect();
        assert!(left.is_empty(), "found in the Dutch panel: {left:?}");
        // the explorer's rows
        app.modeller.explorer_open.extend(["options".to_string(), "variants".to_string()]);
        let rows = app.explorer_rows(Language::Dutch);
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        for l in ["Ontwerpopties", "Varianten", "Basis", "Alleen de basis"] {
            assert!(labels.contains(&l), "{l} in {labels:?}");
        }
        assert!(rows.iter().any(|r| r.beside == "in bewerking"), "{rows:?}");
        // the selected elements: what option they belong to
        let wall = app.modeller.model.iter().find(|e| e.name.starts_with("Wall")).unwrap().id;
        let _ = app.update(Message::Explorer(ExplorerMessage::Select(vec![wall])));
        let p = app.theme.palette();
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 2400.0), app.option_of_selection(p, Language::Dutch).expect("the selection's panel"));
        for t in ["Hoort bij", "Verplaatsen naar", "Weggehaald door"] {
            assert!(ui.find(t).is_ok(), "{t}");
        }
    }
}

pub mod section_edit {
    //! Editing the model from a section: what is picked, moved and changed in the section's tab is
    //! the model itself, so the floor plan follows, and what is changed in the plan shows in the
    //! section.
    use suite_modeller::edit::{edit_points, EditEvent};
    use suite_modeller::shape_handles::{stands, TOP_GRIP};
    use suite_modeller::keys::ModelKey;
    use crate::app::ext::*;
    use crate::app::kinds::modeller::element_props::ElementField;
    use crate::app::{App, Message};
    use crate::viewport::Navigate;
    use bim_core::{ElementId, PlanarDef, Shape};
    use glam::DVec3;
    use iced::Color;
    use openaec_ui::Language;
    use std::sync::Arc;

    /// Two walls along x at y = 0 and y = 3 (elements 1 and 2, 6 m long and 3 m high), a floor
    /// plan with a dimension between them, and a section along x = 2 from y = -1 to y = 5 (looking
    /// west) shown in its tab.
    fn in_section() -> (App, Arc<str>, Arc<str>) {
        let (mut app, plan) = super::dim_refs::dimensioned();
        let _ = app.update(Message::NewSection([2.0, -1.0], [2.0, 5.0], "Section"));
        let section: Arc<str> = Arc::from(app.document.sections()[0].path.as_str());
        if let Some((_, to, _)) = app.anim.take() {
            app.camera = to;
        }
        assert_eq!(app.shown_view(), Some(&*section));
        (app, plan, section)
    }

    fn at(app: &App, p: DVec3) -> (f32, f32) {
        let (x, y) = app.on_screen(p, 1000.0, 800.0).expect("on screen");
        assert!((0.0..1000.0).contains(&x) && (0.0..800.0).contains(&y), "{p:?}: ({x}, {y}) is off the viewport");
        (x, y)
    }

    fn pick(app: &mut App, p: DVec3, add: bool) {
        let (x, y) = at(app, p);
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add }));
    }

    fn shape_of(app: &App, id: u64) -> Shape {
        app.modeller.model.get(ElementId(id)).unwrap().shape_in_project(&app.modeller.model.grid)
    }

    fn height_of(app: &App, id: u64) -> f64 {
        stands(&shape_of(app, id)).unwrap().1
    }

    /// The wall's first end (project coordinates) and its base.
    fn start_of(app: &App, id: u64) -> DVec3 {
        edit_points(&shape_of(app, id)).0[0]
    }

    /// The top of everything the viewport shows (what the floor plan and the 3D view are made of).
    fn top_shown(app: &App) -> f64 {
        f64::from(app.model.as_ref().unwrap().bounds.max[2])
    }

    #[test]
    fn a_wall_is_picked_by_a_click_on_its_cut_in_the_section() {
        let (mut app, _, _) = in_section();
        // the cut of the wall at y = 0 (u = 1) half way up, and of the one at y = 3 (u = 4)
        pick(&mut app, DVec3::new(2.0, 0.0, 1.5), false);
        assert_eq!(app.selected_modelled(), [ElementId(1)]);
        pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
        assert_eq!(app.selected_modelled(), [ElementId(2)]);
        pick(&mut app, DVec3::new(2.0, 0.0, 1.5), true);
        assert_eq!(app.selected_modelled().len(), 2, "Shift adds the other");
    }

    #[test]
    fn the_top_grip_of_a_wall_picked_in_the_section_changes_its_height_and_the_plan_follows() {
        let (mut app, plan, _) = in_section();
        pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
        // the section looks from the side: the grip of the top shows apart from the middle one
        let grips = app.grip_overlay(Color::BLACK, Color::WHITE).expect("grips");
        assert_eq!(grips.points.len(), 5);
        assert_eq!(grips.points[TOP_GRIP], glam::Vec3::new(3.0, 3.0, 3.0));
        assert!((top_shown(&app) - 3.0).abs() < 1e-3);
        // dragged up to 3.5 m
        let (x, y) = at(&app, DVec3::new(3.0, 3.0, 3.5));
        let _ = app.update(Message::Edit(EditEvent::Press { index: TOP_GRIP, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        assert!((height_of(&app, 2) - 3.5).abs() < 1e-9, "{}", height_of(&app, 2));
        assert!((height_of(&app, 1) - 3.0).abs() < 1e-9, "the other wall stays");
        // the floor plan, opened again, is made of the model as it is now
        app.open_plan(&plan);
        assert!((top_shown(&app) - 3.5).abs() < 1e-3, "{}", top_shown(&app));
        // and one step takes it back
        let _ = app.update(Message::Undo);
        assert!((height_of(&app, 2) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_wall_grabbed_in_the_section_moves_along_the_section_and_up_and_the_dimension_in_the_plan_follows() {
        let (mut app, plan, _) = in_section();
        pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
        // G, then the cursor from the wall's foot to half a metre further along, a quarter up
        let _ = app.update(Message::ModelKey(ModelKey::Grab, Language::English));
        for p in [DVec3::new(2.0, 3.0, 0.0), DVec3::new(2.0, 3.5, 0.25)] {
            let (x, y) = at(&app, p);
            let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
        }
        let _ = app.update(Message::MeasureFinish);
        let start = start_of(&app, 2);
        assert!((start.y - 3.5).abs() < 1e-9 && (start.z - 0.25).abs() < 1e-9 && start.x.abs() < 1e-9, "{start:?}");
        // the plan's dimension between the two walls follows: 3.5 m now
        let d = app.document.plan(&plan).unwrap().dimensions[0].clone();
        assert!((d.length() - 3.5).abs() < 1e-9, "{d:?}");
        let _ = app.update(Message::Undo);
        assert!((start_of(&app, 2).y - 3.0).abs() < 1e-9 && start_of(&app, 2).z.abs() < 1e-9, "one step back");
    }

    #[test]
    fn an_end_of_a_wall_dragged_in_the_section_moves_along_the_view_and_keeps_its_height() {
        let (mut app, _, _) = in_section();
        pick(&mut app, DVec3::new(2.0, 3.0, 1.5), false);
        // its first end, seen end-on, taken sideways to y = 3.6
        let (x, y) = at(&app, DVec3::new(0.0, 3.6, 0.0));
        let _ = app.update(Message::Edit(EditEvent::Press { index: 0, add: false }));
        let _ = app.update(Message::Edit(EditEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
        let _ = app.update(Message::Edit(EditEvent::Release));
        let start = start_of(&app, 2);
        assert!((start.y - 3.6).abs() < 0.011 && start.z.abs() < 1e-9 && start.x.abs() < 1e-9, "{start:?}");
    }

    #[test]
    fn a_height_typed_for_the_wall_picked_in_the_section_is_the_wall_in_the_plan() {
        let (mut app, plan, _) = in_section();
        pick(&mut app, DVec3::new(2.0, 0.0, 1.5), false);
        app.type_element_field(ElementField::Height, "3.4".into());
        assert!((height_of(&app, 1) - 3.4).abs() < 1e-9);
        app.open_plan(&plan);
        assert!((top_shown(&app) - 3.4).abs() < 1e-3);
    }

    #[test]
    fn a_sill_typed_for_a_window_in_the_wall_picked_in_the_section_changes_it() {
        let (mut app, _, _) = in_section();
        pick(&mut app, DVec3::new(2.0, 0.0, 1.5), false);
        app.add_opening(false);
        let sill = |app: &App| match shape_of(app, 1) {
            Shape::Planar(PlanarDef { openings, .. }) => openings[0].sill,
            _ => panic!(),
        };
        let first = sill(&app);
        assert!(first > 0.0);
        app.type_element_field(ElementField::Sill(0), "1.1".into());
        assert!((sill(&app) - 1.1).abs() < 1e-9, "{} was {first}", sill(&app));
    }
    #[test]
    fn a_level_line_of_the_section_is_picked_and_changed_and_the_section_follows() {
        let (mut app, _, _) = in_section();
        let _ = app.document.add_level("Level 1", 3.0);
        app.modeller.in_modeller = true;
        let first = app.document.levels().iter().find(|l| l.name == "Level 1").unwrap().path.clone();
        let level_line = |app: &App| app.datums().into_iter().find_map(|d| match d.kind {
            crate::annotations::DatumKind::Level(e) if d.line.name == "Level 1" => Some(e),
            _ => None,
        });
        assert_eq!(level_line(&app), Some(3.0));
        // a click on the line between the two walls (nothing else lies there)
        pick(&mut app, DVec3::new(2.0, 1.5, 3.0), false);
        assert_eq!(app.modeller.level_edit.as_ref().map(|f| f.level.as_str()), Some(first.as_str()));
        assert!(app.selected_modelled().is_empty());
        // another height typed in the form: the line in the section moves
        let _ = app.update(Message::LevelEdit(suite_modeller::levels::LevelEditMessage::Elevation("3,4".into())));
        let _ = app.update(Message::LevelEdit(suite_modeller::levels::LevelEditMessage::Apply));
        assert_eq!(app.document.level(&first).map(|l| l.elevation), Some(3.4));
        assert_eq!(level_line(&app), Some(3.4));
    }

    #[test]
    fn a_wall_changed_in_the_plan_shows_in_the_section_when_it_is_opened_again() {
        let (mut app, plan, section) = in_section();
        assert!((top_shown(&app) - 3.0).abs() < 1e-3);
        // back in the plan: the second wall made 3.6 m high
        app.open_plan(&plan);
        app.select_modelled(ElementId(2));
        app.type_element_field(ElementField::Height, "3.6".into());
        assert!((height_of(&app, 2) - 3.6).abs() < 1e-9);
        app.open_plan(&section);
        assert!((top_shown(&app) - 3.6).abs() < 1e-3, "{}", top_shown(&app));
    }

}

pub mod labels {
    //! Labels on a floor plan: an object of its own that reads its element and follows it.
    use suite_modeller::*;
    use suite_modeller::transform::Map;
    use crate::app::{App, Message};
    use crate::document::{LabelField, LabelType};
    use bim_core::ElementId;
    use glam::DVec3;
    use std::sync::Arc;

    fn said(app: &App, plan: &str) -> Vec<(String, [f64; 2])> {
        app.document.view_tags(plan).iter().map(|n| (n.text.clone(), n.at)).collect()
    }

    fn wall_name(app: &App, id: u64) -> String {
        app.modeller.model.get(ElementId(id)).unwrap().name.clone()
    }

    fn height_type() -> LabelType {
        LabelType { name: "Height".into(), fields: vec![LabelField::Name, LabelField::Height], separator: " h=".into(), prefix: "[".into(), suffix: " m]".into(), size: 0.0025, text_type: None, face: Default::default(), frame: bim_library::annotate::Frame::Rectangle, leader: true, place: bim_library::annotate::Place::Above }
    }

    #[test]
    fn a_label_says_what_its_element_says_and_follows_it() {
        let (mut app, plan) = super::dim_refs::dimensioned();
        app.document.set_label_type(height_type());
        assert!(app.label_element(&plan, ElementId(2), "Height"));
        let name = wall_name(&app, 2);
        let before = said(&app, &plan);
        let [(text, at)] = before.as_slice() else { panic!("{before:?}") };
        assert_eq!(text, &format!("[{name} h=3.00 m]"));
        // the wall's middle is (3, 3): the text stands above it, and the frame and the leader are drawn
        assert!((at[0] - 3.0).abs() < 1e-9 && at[1] > 3.0, "{at:?}");
        assert_eq!(app.document.plan(&plan).unwrap().symbols.len(), 5);
        // the wall moved a metre north: the label went with it
        app.select_modelled(ElementId(2));
        app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
        let after = said(&app, &plan);
        assert!((after[0].1[1] - at[1] - 1.0).abs() < 1e-9 && (after[0].1[0] - at[0]).abs() < 1e-9, "{after:?}");
        // the wall made higher: the text says so
        app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::Height, "3.4".into());
        assert_eq!(said(&app, &plan)[0].0, format!("[{name} h=3.40 m]"));
    }

    #[test]
    fn a_door_is_labelled_in_its_swing_and_a_label_has_the_letters_of_a_text_type() {
        use crate::app::drawings::label_types::{LabelTypeChange as C, LabelTypeText};
        use bim_library::annotate::Place;
        let (mut app, plan) = super::dim_refs::dimensioned();
        let door = |rotation: f64| bim_core::Shape::Point(bim_core::PointDef { at: DVec3::new(2.0, 0.0, 0.0), rotation, size: DVec3::new(0.93, 0.04, 2.315), opening: Some(bim_core::OpeningKind::Door), mirrored: false, role: Default::default() });
        let id = app.add_element("Door", None, door(0.0)).unwrap();
        app.document.set_label_type(LabelType { place: Place::Centre, leader: false, frame: bim_library::annotate::Frame::None, ..height_type() });
        assert!(app.label_element(&plan, id, "Height"));
        let middle = said(&app, &plan)[0].1;
        // on the side its leaf opens to, half its width from the wall
        let edit = |app: &mut App, change: C| drop(app.update(Message::EditLabelType("Height".into(), change)));
        edit(&mut app, C::Place(Place::Swing));
        let swung = said(&app, &plan)[0].1;
        assert!((swung[0] - middle[0]).abs() < 1e-9 && (0.38..0.47).contains(&(swung[1] - middle[1])), "{middle:?} {swung:?}");
        // turned round it opens to the other side, and the label goes along
        let mut e = app.modeller.model.get(id).unwrap().clone();
        e = e.reshaped(&app.modeller.model.grid, door(std::f64::consts::PI));
        app.modeller.model.replace(e).unwrap();
        app.tag_plans();
        assert!((said(&app, &plan)[0].1[1] - middle[1] + (swung[1] - middle[1])).abs() < 1e-9);
        // the letters of a text type, that follow when it changes
        let head = |size: f64, family: &str| crate::document::TextType { name: "Head".into(), size, face: crate::typeface::Face { family: family.into(), ..Default::default() }, align: crate::document::Align::Center };
        app.document.set_text_type(head(0.005, "Arial"));
        edit(&mut app, C::TextType(Some("Head".into())));
        let letters = |app: &App| { let n = &app.document.view_tags(&plan)[0]; (n.size, n.face.family.to_string()) };
        assert_eq!(letters(&app), (0.005, "Arial".into()));
        app.document.set_text_type(head(0.007, "Georgia"));
        app.tag_plans();
        assert_eq!(letters(&app), (0.007, "Georgia".into()));
        // a height typed is its own again
        edit(&mut app, C::Typed(LabelTypeText::Size, "3".into()));
        assert_eq!(letters(&app), (0.003, String::new()));
    }

    #[test]
    fn a_label_says_the_top_of_steel_of_a_beam() {
        let (mut app, plan) = super::dim_refs::dimensioned();
        let beam = bim_core::Shape::Linear(bim_core::LinearDef { start: DVec3::new(0.0, 6.0, 3.0), end: DVec3::new(5.0, 6.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.2 }, roll: 0.0, role: Default::default() });
        let id = app.add_element("Beam", None, beam).unwrap();
        let mut e = app.modeller.model.get(id).unwrap().clone();
        app.document.set_label_type(LabelType { name: "Top".into(), fields: vec![LabelField::TopOfSteel], prefix: "b.k.st. ".into(), suffix: String::new(), frame: bim_library::annotate::Frame::None, leader: false, ..height_type() });
        assert!(app.label_element(&plan, id, "Top"));
        // no steel: it has nothing to say
        assert!(said(&app, &plan).iter().all(|(t, _)| !t.contains("b.k.st.")));
        e.grade = Some("S235".into());
        app.modeller.model.replace(e).unwrap();
        app.tag_plans();
        assert!(said(&app, &plan).iter().any(|(t, _)| t == "b.k.st. +3.100"), "{:?}", said(&app, &plan));
    }

    #[test]
    fn a_picked_label_is_changed_in_the_panel_and_a_value_typed_in_it_changes_its_element() {
        use crate::app::marks::MarkPick;
        use crate::app::LabelChange as C;
        let (mut app, plan) = super::dim_refs::dimensioned();
        app.document.set_label_type(height_type());
        assert!(app.label_element(&plan, ElementId(2), "Height"));
        app.keep_model_history();
        app.open_plan(&plan);
        app.annotates = true;
        // the label is the only text on the plan
        assert_eq!(app.document.label_of_text(&plan, 0), Some(0));
        app.pick_mark(Some(MarkPick::Note(0)));
        let send = |app: &mut App, change: C| { let _ = app.update(Message::ChangeLabel(plan.clone(), 0, change)); };
        send(&mut app, C::Leader(Some(false)));
        send(&mut app, C::Turn(Some(1.0)));
        let label = app.document.view_labels(&plan)[0].clone();
        assert_eq!((label.leader, label.angle), (Some(false), Some(1.0)));
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_labels(&plan)[0].angle, None, "one step back");
        // the leader pulled to a place of the view: it ends there, and goes along with the wall
        send(&mut app, C::Point([2.5, 0.75]));
        let ends = |app: &App| app.document.plan(&plan).unwrap().symbols.last().unwrap()[1];
        assert!((glam::DVec2::from(ends(&app)) - glam::DVec2::new(2.5, 0.75)).length() < 1e-9, "{:?}", ends(&app));
        let before = app.document.view_labels(&plan)[0].clone();
        assert_eq!((before.leader, before.tip.is_some()), (Some(true), true));
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_labels(&plan)[0].tip, None, "one step back");
        // the height typed in the label makes the wall as high
        assert!(app.label_values(&plan, 0).iter().any(|(f, v)| *f == LabelField::Height && v.starts_with('3')));
        send(&mut app, C::Value(LabelField::Height, "3.4".into()));
        assert!(said(&app, &plan)[0].0.contains("3.40"), "{:?}", said(&app, &plan));
        // Delete takes the label off, not the wall
        app.pick_mark(Some(MarkPick::Note(0)));
        assert!(app.remove_marks_picked());
        assert!(app.document.view_labels(&plan).is_empty() && app.modeller.model.get(ElementId(2)).is_some());
    }

    #[test]
    fn a_label_says_the_area_the_material_and_any_property_of_its_element() {
        let (mut app, plan) = super::dim_refs::dimensioned();
        let fields = vec![LabelField::Area, LabelField::Property("Base element".into()), LabelField::Property("No such".into())];
        assert_eq!(fields.iter().map(|f| LabelField::from_key(&f.key()).unwrap()).collect::<Vec<_>>(), fields, "the file gives them back");
        app.document.set_label_type(LabelType { fields, separator: " | ".into(), prefix: String::new(), suffix: String::new(), ..height_type() });
        assert!(app.label_element(&plan, ElementId(2), "Height"));
        let e = app.modeller.model.get(ElementId(2)).unwrap().clone();
        let bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start, end, height, .. }, .. }) = &e.shape else { panic!() };
        assert_eq!(said(&app, &plan)[0].0, format!("{:.2} m² | {}", start.distance(*end) * height, e.base().name()));
        // its type's material, from the library
        let build_up = app.library.buildups.iter().find(|b| b.role == bim_library::Role::Wall && b.layers.len() == 1).expect("a wall of one layer").clone();
        let named = app.library.material(&build_up.layers[0].material).unwrap().name(bim_library::Lang::En).to_string();
        let mut wall = e;
        if let bim_core::Shape::Planar(p) = &mut wall.shape {
            p.build_up = Some(bim_core::BuildUpDef { id: build_up.id.clone(), layers: vec![bim_core::LayerDef { material: build_up.layers[0].material.clone(), thickness: 0.2, cavity: false }] });
        }
        app.modeller.model.replace(wall).unwrap();
        app.document.set_label_type(LabelType { fields: vec![LabelField::Material], prefix: String::new(), suffix: String::new(), ..height_type() });
        app.show_modelled();
        assert_eq!(said(&app, &plan)[0].0, named);
    }

    #[test]
    fn a_label_whose_element_is_gone_says_so_and_is_whole_again_when_it_comes_back() {
        let (mut app, plan) = super::dim_refs::dimensioned();
        assert!(app.label_element(&plan, ElementId(2), "Name and level"));
        app.keep_model_history();
        let name = format!("{} {}", wall_name(&app, 2), app.document.levels()[0].name);
        assert_eq!(said(&app, &plan)[0].0, name);
        app.select_modelled(ElementId(2));
        let _ = app.update(Message::DeletePicked);
        assert_eq!(said(&app, &plan)[0].0, format!("{}{name}", suite_modeller::labels::GONE));
        let _ = app.update(Message::Undo);
        assert_eq!(said(&app, &plan)[0].0, name);
    }

    #[test]
    fn all_the_elements_of_a_kind_in_the_view_are_labelled_at_once_and_only_once() {
        let (mut app, plan) = super::dim_refs::dimensioned();
        assert_eq!(app.label_kind(&plan, ElementId(1), "Name and level"), 2, "both walls");
        assert_eq!(said(&app, &plan).len(), 2);
        assert_eq!(app.label_kind(&plan, ElementId(1), "Name and level"), 0, "they have one already");
        // and the labels are in the file
        let nodes: Vec<(String, serde_json::Value)> = app.document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        assert!(nodes.iter().any(|(_, a)| a["o3v::view::plan"]["labels"].as_array().is_some_and(|l| l.len() == 2)));
    }

    #[test]
    fn a_label_type_is_changed_in_the_pane_and_its_labels_follow_a_step_at_a_time() {
        use crate::app::drawings::label_types::{LabelTypeChange as C, LabelTypeText as T};
        use crate::app::marks::MarkPick;
        use bim_library::annotate::{Frame, Place};
        let (mut app, plan) = super::dim_refs::dimensioned();
        for id in [1, 2] {
            assert!(app.label_element(&plan, ElementId(id), "Name and level"));
        }
        app.keep_model_history();
        app.open_plan(&plan);
        app.annotates = true;
        app.pick_mark(Some(MarkPick::Note(0)));
        assert_eq!(app.picked_label(), Some((plan.to_string(), 0)));
        let send = |app: &mut App, name: &str, change: C| { let _ = app.update(Message::EditLabelType(name.into(), change)); };
        send(&mut app, "Name and level", C::Typed(T::Prefix, "<".into()));
        send(&mut app, "Name and level", C::Add(LabelField::Text("d=".into())));
        assert!(said(&app, &plan).iter().all(|(t, _)| t.starts_with('<') && t.ends_with("d=")), "{:?}", said(&app, &plan));
        // the name typed letter by letter is one step, and the labels stay of it
        for name in ["Wal", "Wall"] {
            let now = app.document.view_labels(&plan)[0].ty.clone();
            send(&mut app, &now, C::Typed(T::Name, name.into()));
        }
        assert!(app.document.view_labels(&plan).iter().all(|l| l.ty == "Wall"));
        let _ = app.update(Message::Undo);
        assert!(app.document.view_labels(&plan).iter().all(|l| l.ty == "Name and level"));
        let _ = app.update(Message::Undo);
        assert!(said(&app, &plan).iter().all(|(t, _)| t.starts_with('<') && !t.ends_with("d=")));
        // one like it for the label picked alone
        app.pick_mark(Some(MarkPick::Note(0)));
        send(&mut app, "Name and level", C::Copy);
        send(&mut app, "Name and level (2)", C::Frame(Frame::Circle));
        send(&mut app, "Name and level (2)", C::Place(Place::Right));
        assert_eq!(app.document.view_labels(&plan).iter().map(|l| l.ty.as_str()).collect::<Vec<_>>(), ["Name and level (2)", "Name and level"]);
        assert_eq!(app.document.label_type("Name and level").unwrap().frame, Frame::None);
        assert_eq!(app.document.plan(&plan).unwrap().symbols.len(), 32, "a circle round the one");
        let _ = app.label_type_rows("Name and level (2)", app.theme.palette(), openaec_ui::Language::English);
    }

    #[test]
    fn a_section_labels_the_walls_it_cuts_and_its_labels_move_and_are_kept() {
        let (mut app, _) = super::dim_refs::dimensioned();
        // across both walls (at y 0 and y 3), looking along them
        let section: std::sync::Arc<str> = app.document.add_section_of(crate::document::SectionKind::Section, "A", [2.0, -1.0], [2.0, 5.0], 1.0).unwrap().into();
        app.keep_model_history();
        app.annotates = true;
        let _ = app.update(Message::LabelType("Name and level".into()));
        let _ = app.update(Message::LabelTool(Some(false)));
        // between the walls stands nothing; at u 4 the second wall is cut
        let _ = app.update(Message::LabelAt(section.clone(), [2.5, 1.5]));
        assert!(app.document.view_labels(&section).is_empty());
        let _ = app.update(Message::LabelAt(section.clone(), [4.0, 1.0]));
        assert_eq!(app.document.view_labels(&section).iter().map(|l| l.element).collect::<Vec<_>>(), [2]);
        let at = app.document.view_tags(&section)[0].at;
        assert!((at[0] - 4.0).abs() < 1e-6 && at[1] > 1.0 && at[1] < 3.0, "at the middle of the wall: {at:?}");
        // it is picked, dragged and put back as one step
        assert_eq!(app.document.label_of_text(&section, 0), Some(0));
        let _ = app.update(Message::MoveNote(section.clone(), 0, [4.5, at[1]]));
        assert!((app.document.view_tags(&section)[0].at[0] - 4.5).abs() < 1e-6);
        let _ = app.update(Message::Undo);
        assert!((app.document.view_tags(&section)[0].at[0] - 4.0).abs() < 1e-6);
        // all of its kind: the other wall it cuts too
        let _ = app.update(Message::LabelTool(Some(true)));
        let _ = app.update(Message::LabelAt(section.clone(), [4.0, 1.0]));
        assert_eq!(app.document.view_labels(&section).len(), 2);
        // kept in the file
        let nodes: Vec<(String, serde_json::Value)> = app.document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        assert!(nodes.iter().any(|(_, a)| a["o3v::view::section"]["labels"].as_array().is_some_and(|l| l.len() == 2)));
        // the wall gone: its label says so
        let _ = app.modeller.model.remove(ElementId(2));
        app.tag_plans();
        assert!(app.document.view_tags(&section).iter().any(|n| n.text.starts_with(suite_modeller::labels::GONE)));
    }

    #[test]
    fn the_label_tool_labels_the_element_clicked_or_all_of_its_kind() {
        let (mut app, plan) = super::dim_refs::dimensioned();
        let count = |app: &App| app.document.view_labels(&plan).len();
        // nothing happens while the tool is off, or where nothing stands
        let _ = app.update(Message::LabelAt(plan.clone(), [2.0, 3.0]));
        assert_eq!(count(&app), 0);
        let _ = app.update(Message::LabelTool(Some(false)));
        let _ = app.update(Message::LabelAt(plan.clone(), [2.0, 1.5]));
        assert_eq!(count(&app), 0, "the space between the walls is no element");
        // on the second wall (3 m up): that wall alone, with the type chosen
        let _ = app.update(Message::LabelType("Name and level".into()));
        let _ = app.update(Message::LabelAt(plan.clone(), [2.0, 3.0]));
        assert_eq!(app.document.view_labels(&plan).iter().map(|l| (l.element, l.ty.as_str())).collect::<Vec<_>>(), [(2, "Name and level")]);
        // the tool of all of a kind: the other wall too, the first one not twice
        let _ = app.update(Message::LabelTool(Some(true)));
        assert_eq!(app.label_tool, Some(true));
        let _ = app.update(Message::LabelAt(plan.clone(), [2.0, 3.0]));
        assert_eq!(count(&app), 2);
        // the same mode again switches the tool off
        let _ = app.update(Message::LabelTool(Some(true)));
        assert_eq!(app.label_tool, None);
    }

    #[test]
    fn a_label_is_moved_turned_and_given_a_leader_and_a_value_typed_in_it_changes_the_element() {
        let (mut app, plan) = super::dim_refs::dimensioned();
        app.document.set_label_type(height_type());
        assert!(app.label_element(&plan, ElementId(2), "Height"));
        let first = said(&app, &plan)[0].1;
        // moved half a metre along x and a quarter up: the text went with it, the frame too
        assert!(app.move_label(&plan, 0, [0.5, 0.25]));
        let moved = said(&app, &plan)[0].1;
        assert!((moved[0] - first[0] - 0.5).abs() < 1e-9 && (moved[1] - first[1] - 0.25).abs() < 1e-9, "{first:?} {moved:?}");
        // turned a quarter: the text says so
        assert!(app.turn_label(&plan, 0, std::f64::consts::FRAC_PI_2));
        assert!((app.document.view_tags(&plan)[0].angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // the leader of its type taken off: the frame's four lines stay
        assert!(app.set_label_leader(&plan, 0, Some(false)));
        assert_eq!(app.document.plan(&plan).unwrap().symbols.len(), 4);
        assert!(!app.move_label(&plan, 3, [1.0, 0.0]), "no such label");
        // the height typed in the label is the wall's height; what is only worked out (the level) is not changeable
        assert!(app.edit_label_value(&plan, 0, LabelField::Height, "3.7".into()));
        assert!((suite_modeller::shape_handles::stands(&app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap().1 - 3.7).abs() < 1e-9);
        assert!(said(&app, &plan)[0].0.ends_with("h=3.70 m]"), "{:?}", said(&app, &plan));
        assert!(!app.edit_label_value(&plan, 0, LabelField::Level, "Roof".into()));
        assert!(!app.edit_label_value(&plan, 0, LabelField::Height, "tall".into()), "not a number");
    }


    fn plain_wall(from: (f64, f64), to: (f64, f64)) -> bim_core::Shape {
        bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start: glam::DVec2::new(from.0, from.1), end: glam::DVec2::new(to.0, to.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    fn by_rule(app: &App, plan: &str) -> Vec<(u64, Option<String>)> {
        app.document.view_labels(plan).iter().map(|l| (l.element, l.rule.clone())).collect()
    }

    #[test]
    fn a_floor_is_made_a_roof_from_the_pane_as_the_same_element_in_one_step() {
        let (mut app, _) = super::dim_refs::dimensioned();
        let form = bim_core::element::PlanarForm::Slab { outline: vec![glam::DVec2::ZERO, glam::DVec2::new(4.0, 0.0), glam::DVec2::new(4.0, 3.0), glam::DVec2::new(0.0, 3.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: bim_core::SlabRole::Floor, slope: None };
        let id = app.add_element("Slab", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        app.select_modelled(id);
        let class = |app: &App| app.modeller.model.get(id).unwrap().class();
        assert_eq!(class(&app), "IfcSlab");
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Roof").is_ok() && ui.find("Ceiling").is_ok(), "the kinds are offered in the pane");
        drop(ui);
        let count = app.modeller.model.iter().count();
        let _ = app.update(crate::app::Message::SlabRole(bim_core::SlabRole::Roof));
        assert_eq!((class(&app), app.modeller.model.iter().count()), ("IfcRoof", count), "the same element, not made again");
        assert_eq!(app.selected_modelled(), vec![id]);
        let _ = app.update(crate::app::Message::Undo);
        assert_eq!(class(&app), "IfcSlab", "one step");
    }

    #[test]
    fn a_wall_is_held_up_to_the_roof_above_from_the_pane_and_let_go_in_one_step_each() {
        let mut app = super::modeller_lib::modelling();
        app.modeller.in_modeller = true;
        let wall = app.add_element("Wall", None, plain_wall((0.0, 1.0), (4.0, 1.0))).unwrap();
        let form = bim_core::element::PlanarForm::Slab { outline: vec![glam::DVec2::new(-1.0, -1.0), glam::DVec2::new(5.0, -1.0), glam::DVec2::new(5.0, 3.0), glam::DVec2::new(-1.0, 3.0)], holes: Vec::new(), top: 4.0, bulges: Vec::new(), role: bim_core::SlabRole::Roof, slope: None };
        let roof = app.add_element("Roof", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        app.keep_model_history();
        app.select_modelled(wall);
        let state = |app: &App| {
            let e = app.modeller.model.get(wall).unwrap();
            let bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { height, .. }, .. }) = &e.shape else { panic!() };
            (e.under, (height * 1000.0).round() / 1000.0)
        };
        assert_eq!(state(&app), (None, 3.0));
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Top up to the roof or floor above").is_ok(), "offered in the pane");
        drop(ui);
        let _ = app.update(crate::app::Message::AttachTop(true));
        assert_eq!(state(&app), (Some(roof), 3.8), "raised to the underside of the roof");
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Let go of the top").is_ok());
        drop(ui);
        let _ = app.update(crate::app::Message::AttachTop(false));
        assert_eq!(state(&app), (None, 3.8));
        let _ = app.update(crate::app::Message::Undo);
        assert_eq!(state(&app), (Some(roof), 3.8), "letting go is one step");
        let _ = app.update(crate::app::Message::Undo);
        assert_eq!(state(&app), (None, 3.0), "holding up is one step");
    }

    #[test]
    fn a_wall_is_put_on_the_floor_below_from_the_pane_and_let_go_in_one_step_each() {
        let mut app = super::modeller_lib::modelling();
        app.modeller.in_modeller = true;
        let form = bim_core::element::PlanarForm::Slab { outline: vec![glam::DVec2::new(-1.0, -1.0), glam::DVec2::new(5.0, -1.0), glam::DVec2::new(5.0, 3.0), glam::DVec2::new(-1.0, 3.0)], holes: Vec::new(), top: -0.5, bulges: Vec::new(), role: Default::default(), slope: None };
        let floor = app.add_element("Floor", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
        let wall = app.add_element("Wall", None, plain_wall((0.0, 1.0), (4.0, 1.0))).unwrap();
        app.keep_model_history();
        app.select_modelled(wall);
        let state = |app: &App| {
            let e = app.modeller.model.get(wall).unwrap();
            let bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { base, height, .. }, .. }) = &e.shape else { panic!() };
            (e.on, (base * 1000.0).round() / 1000.0, (height * 1000.0).round() / 1000.0)
        };
        assert_eq!(state(&app), (None, 0.0, 3.0));
        let _ = app.update(crate::app::Message::AttachBase(true));
        assert_eq!(state(&app), (Some(floor), -0.5, 3.5), "down to the floor, its top where it was");
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("Let go of the foot").is_ok());
        drop(ui);
        let _ = app.update(crate::app::Message::AttachBase(false));
        assert_eq!(state(&app), (None, -0.5, 3.5));
        let _ = app.update(crate::app::Message::Undo);
        let _ = app.update(crate::app::Message::Undo);
        assert_eq!(state(&app), (None, 0.0, 3.0));
    }

    #[test]
    fn applying_a_drawing_set_labels_what_its_rules_speak_of_and_marks_it() {
        use crate::document::AnnotateMode;
        let (mut app, plan) = super::dim_refs::dimensioned();
        assert!(app.document.view_labels(&plan).is_empty());
        assert!(!app.follow_drawing_set(&plan, Some("no-such-set"), AnnotateMode::Manual), "a set the library has");
        assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
        // both walls, by the rule of the wall codes
        assert_eq!(by_rule(&app, &plan), [(1, Some("wall-codes".to_string())), (2, Some("wall-codes".to_string()))]);
        // by hand from now on: a new wall gets nothing until it is asked for
        app.add_element("Wall", None, plain_wall((0.0, 8.0), (6.0, 8.0))).unwrap();
        app.tag_plans();
        assert_eq!(app.document.view_labels(&plan).len(), 2);
        let again = app.apply_drawing_set(&plan);
        assert_eq!((again.added, again.removed), (1, 0), "applying again adds what is new and keeps the rest");
        assert_eq!(app.document.view_labels(&plan).len(), 3);
        // what the user deleted stays off, what was moved stays where it was put
        assert!(app.document.remove_label(&plan, 0));
        assert!(app.move_label(&plan, 0, [0.5, 0.0]));
        let moved = app.document.view_labels(&plan)[0].clone();
        let third = app.apply_drawing_set(&plan);
        assert_eq!((third.added, third.removed), (0, 0));
        assert_eq!(app.document.view_labels(&plan)[0], moved);
        assert!(app.document.view_labels(&plan).iter().all(|l| l.element != 1));
        // a wall that is gone takes its label of the rule with it, but a moved one stays
        let id = bim_core::ElementId(3);
        app.modeller.model.remove(id);
        let after = app.apply_drawing_set(&plan);
        assert_eq!(after.removed, 1, "{after:?}");
    }

    #[test]
    fn the_dimension_rules_of_a_drawing_set_place_dimensions_that_follow_and_leave_the_users_alone() {
        use crate::document::AnnotateMode;
        let (mut app, plan) = super::dim_refs::dimensioned();
        let own = app.document.plan(&plan).unwrap().dimensions.len();
        assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
        let of = |app: &App, element: u64| app.document.plan(&plan).unwrap().dimensions.iter().filter(|d| d.rule().is_some_and(|m| m.element == element)).cloned().collect::<Vec<_>>();
        // each wall its length, and nothing twice
        let (first, second) = (of(&app, 1), of(&app, 2));
        assert_eq!((first.len(), second.len()), (1, 1), "{first:?} {second:?}");
        assert!((first[0].length() - 6.0).abs() < 1e-9 && first[0].holds_on());
        let again = app.apply_drawing_set(&plan);
        assert_eq!((again.dimensions, again.dimensions_removed), (0, 0));
        // the plan has the dimension of the user and one of each wall
        assert_eq!(app.document.plan(&plan).unwrap().dimensions.len(), own + 2);
        // taken off by the user: it does not come back
        let at = app.document.plan(&plan).unwrap().dimensions.iter().position(|d| d.rule().is_some_and(|m| m.element == 1)).unwrap();
        assert!(app.document.remove_dimension(&plan, at));
        app.apply_drawing_set(&plan);
        assert!(of(&app, 1).is_empty());
        // its line moved by the user: it stays where it was put, also when its wall goes
        let at = app.document.plan(&plan).unwrap().dimensions.iter().position(|d| d.rule().is_some_and(|m| m.element == 2)).unwrap();
        app.document.dimension_mut(&plan, at).unwrap().shift_baseline([0.0, 1.5]);
        let moved = of(&app, 2);
        app.apply_drawing_set(&plan);
        assert_eq!(of(&app, 2), moved);
        // marked, so the rules leave it alone from now on
        assert!(moved[0].rule().unwrap().by_hand);
        // a new wall gets its own, and one that is gone takes it along
        app.add_element("Wall", None, plain_wall((0.0, 8.0), (4.0, 8.0))).unwrap();
        assert_eq!(app.apply_drawing_set(&plan).dimensions, 1);
        app.modeller.model.remove(bim_core::ElementId(3));
        assert_eq!(app.apply_drawing_set(&plan).dimensions_removed, 1);
    }

    #[test]
    fn labels_the_rules_place_do_not_lie_over_each_other() {
        use crate::document::AnnotateMode;
        let (mut app, plan) = super::dim_refs::dimensioned();
        // a third wall right over the first: its label would stand over the first one's
        app.add_element("Wall", None, plain_wall((0.0, 0.0), (6.0, 0.0))).unwrap();
        assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
        let labels = app.document.view_labels(&plan).to_vec();
        assert_eq!(labels.len(), 3);
        let nudged: Vec<_> = labels.iter().filter(|l| l.nudge != [0.0, 0.0]).collect();
        assert!(!nudged.is_empty() && nudged.iter().all(|l| l.offset == [0.0, 0.0]), "moved aside by the rules, not by the user: {labels:?}");
        let notes: Vec<_> = app.document.view_tags(&plan).iter().filter(|n| !n.text.is_empty()).map(|n| n.at).collect();
        for (k, a) in notes.iter().enumerate() {
            for b in &notes[k + 1..] {
                assert!(a != b, "two labels in one place: {notes:?}");
            }
        }
    }

    #[test]
    fn labels_the_rules_place_keep_clear_of_a_text_and_of_the_figure_of_a_dimension() {
        use crate::document::AnnotateMode;
        let (mut app, plan) = super::dim_refs::dimensioned();
        let path: Arc<str> = Arc::from(&plan[..]);
        assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
        app.tag_plans();
        let stood = |app: &App| -> Vec<(u64, glam::DVec2)> {
            let labels = app.document.view_labels(&plan);
            labels.iter().map(|l| (l.element, glam::DVec2::from(app.document.view_tags(&plan).iter().find(|n| n.text == l.last && !n.text.is_empty()).unwrap().at))).collect()
        };
        let before = stood(&app);
        // a dimension whose figure falls right on the label of the first wall
        let at = before[0].1;
        let _ = app.update(Message::AddDimension(path, [at.x - 2.0, at.y - 0.9], [at.x + 2.0, at.y - 0.9]));
        app.apply_drawing_set(&plan);
        app.tag_plans();
        let after = stood(&app);
        assert_ne!(before[0].1, after[0].1, "moved off the figure");
        // applied once more: it stays where it is
        app.apply_drawing_set(&plan);
        app.tag_plans();
        assert_eq!(stood(&app), after);
    }

    #[test]
    fn the_label_of_a_door_stands_clear_of_its_leaf_and_swing_with_its_frame_whole() {
        use crate::document::AnnotateMode;
        let (mut app, plan) = super::dim_refs::dimensioned();
        let size = glam::DVec3::new(0.93, 0.1, 2.115);
        let door = bim_core::PointDef { at: glam::DVec3::new(3.0, 0.0, 0.0), rotation: 0.0, size, opening: Some(bim_core::OpeningKind::Door), mirrored: false, role: Default::default() };
        let door = app.add_element("Door", None, bim_core::Shape::Point(door)).unwrap();
        app.tag_plans();
        let swing = app.document.plan(&plan).unwrap().symbols.clone();
        assert!(swing.len() > 10, "its leaf and its arc: {}", swing.len());
        assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
        app.tag_plans();
        let label = app.document.view_labels(&plan).iter().find(|l| l.element == door.0).expect("a label of the door").clone();
        assert_ne!(label.nudge, [0.0, 0.0], "moved aside");
        let at = app.document.view_tags(&plan).iter().find(|n| n.text == label.last).unwrap().at;
        // (a circle of a good 3 mm on paper round its text)
        for l in &swing {
            for t in 0..=10 {
                let p = glam::DVec2::from(l[0]).lerp(glam::DVec2::from(l[1]), f64::from(t) / 10.0);
                assert!((p - glam::DVec2::from(at)).length() > 0.3, "{p} lies in the label at {at:?}");
            }
        }
    }

    #[test]
    fn a_view_template_carries_the_drawing_set_so_a_new_plan_of_its_kind_is_annotated_when_it_is_made() {
        use crate::document::AnnotateMode;
        let (mut app, plan) = super::dim_refs::dimensioned();
        assert!(!app.use_view_template(&plan, "no-such-template"));
        // the template of an architectural plan at 1:100 names its drawing set
        assert!(app.use_view_template(&plan, "floor-plan-ov-100"));
        assert_eq!(app.document.plan(&plan).unwrap().scale, 100.0);
        let follows = app.document.view_annotation(&plan);
        assert_eq!((follows.set.as_deref(), follows.mode), (Some("architectural-plan-100"), AnnotateMode::Manual), "applied once, by hand after");
        assert_eq!(app.document.view_labels(&plan).len(), 2);
        // a template without a drawing set annotates nothing
        let (mut plain, plan) = super::dim_refs::dimensioned();
        assert!(plain.use_view_template(&plan, "floor-plan-vo-200"));
        assert!(plain.document.view_labels(&plan).is_empty() && plain.document.view_annotation(&plan).set.is_none());
    }

    #[test]
    fn a_drawing_set_gives_a_section_level_marks_floor_thicknesses_and_storey_heights() {
        use super::modeller_lib::modelling;
        use crate::document::AnnotateMode;
        use bim_core::{element::PlanarForm, PlanarDef, Shape};
        let mut app = modelling();
        let slab = |top: f64, thick: f64| {
            let outline = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)].map(|(x, y)| glam::DVec2::new(x, y)).to_vec();
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: thick, openings: Vec::new(), build_up: None })
        };
        let low = app.add_element("Slab", None, slab(0.0, 0.2)).unwrap();
        let high = app.add_element("Slab", None, slab(3.0, 0.25)).unwrap();
        let view = app.document.add_section("Section A", [-1.0, 2.0], [7.0, 2.0], 5.0).unwrap();
        assert!(!app.follow_drawing_set(&view, Some("no-such-set"), AnnotateMode::Auto));
        assert!(app.follow_drawing_set(&view, Some("architectural-section-50"), AnnotateMode::Auto));
        let heights = |app: &App| app.document.view_notes(&view).unwrap().iter().filter(|n| n.level).map(|n| (n.at[1], n.text.clone())).collect::<Vec<_>>();
        let thick = |app: &App| app.document.section(&view).unwrap().dimensions.iter().map(|d| (d.length() * 1000.0).round()).collect::<Vec<_>>();
        assert_eq!(heights(&app).iter().map(|h| h.0).collect::<Vec<_>>(), [0.0, 3.0]);
        assert_eq!(thick(&app), [200.0, 250.0]);
        // beside what is drawn, which ends at 7 metres along the section
        assert!(app.document.view_notes(&view).unwrap().iter().all(|n| n.at[0] > 7.0));
        // a floor that goes up takes its mark and its dimension along
        let mut e = app.modeller.model.get(high).unwrap().clone();
        e.shape = slab(3.2, 0.3);
        app.modeller.model.replace(e).unwrap();
        app.tag_plans();
        assert_eq!((heights(&app)[1].0, thick(&app)[1]), (3.2, 300.0));
        // what the user moved stays, what the user took off does not come back
        assert!(app.document.move_note(&view, 1, [9.0, 3.2]) && app.document.remove_note(&view, 0));
        app.tag_plans();
        let marks = app.document.view_notes(&view).unwrap();
        assert_eq!((marks.len(), marks[0].at), (1, [9.0, 3.2]));
        app.modeller.model.remove(low);
        app.tag_plans();
        assert_eq!(thick(&app), [300.0]);
    }

    #[test]
    fn a_drawing_set_gives_a_section_the_heights_of_openings_and_the_places_between_the_grids() {
        use super::modeller_lib::modelling;
        use bim_core::Shape;
        use bim_library::annotate::{Gives, Measure};
        let mut app = modelling();
        let mut wall = plain_wall((0.0, 0.0), (6.0, 0.0));
        if let Shape::Planar(p) = &mut wall {
            let window = |along: f64, sill: f64| bim_core::Opening { along, sill, width: 1.0, height: 1.5, framing: None };
            p.openings = vec![window(1.0, 0.9), window(3.0, 0.9)];
        }
        let wall = app.add_element("Wall", None, wall).unwrap();
        for x in [-1.0, 7.0] {
            app.modeller.model.add_grid(glam::DVec2::new(x, -3.0), glam::DVec2::new(x, 3.0)).unwrap();
        }
        // a wall across the section, 2 m from the one line and 6 m from the other
        let cross = app.add_element("Wall", None, plain_wall((1.0, -1.5), (1.0, -0.5))).unwrap();
        let set = |chain: bool| {
            let mut set = app.library.drawing_sets.iter().find(|s| s.key == "architectural-section-50").unwrap().clone();
            let mut rule = set.rules[0].clone();
            rule.filter = Default::default();
            set.rules = [("heights", Measure::Openings), ("grids", Measure::Grids)].map(|(key, measure)| bim_library::annotate::Rule { key: key.into(), gives: Gives::Dimension { measure, chain }, ..rule.clone() }).to_vec();
            set
        };
        let (each, whole) = (set(false), set(true));
        // it looks at the wall from the south
        let view = app.document.add_section("Section A", [-2.0, -2.0], [8.0, -2.0], 5.0).unwrap();
        let made = |app: &App| app.document.section(&view).unwrap().dimensions.iter().map(|d| (d.rule().unwrap().element, d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round()).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(app.apply_section_rules(&view, &each).0, 2, "windows alike give one, what runs along the section no place: {:?}", made(&app));
        assert_eq!(made(&app), [(wall.0, vec![1500.0]), (cross.0, vec![2000.0])]);
        app.apply_section_rules(&view, &whole);
        assert_eq!(made(&app), [(wall.0, vec![900.0, 1500.0, 600.0]), (cross.0, vec![6000.0, 2000.0])]);
        // the line of the one stands under the wall
        let d = &app.document.section(&view).unwrap().dimensions[1];
        assert!(d.from[0] > d.to[0] && d.holds_on(), "{d:?}");
    }

    #[test]
    fn a_view_set_to_follow_automatically_is_annotated_again_after_a_change_and_once_is_by_hand_after() {
        use crate::document::AnnotateMode;
        let (mut app, plan) = super::dim_refs::dimensioned();
        assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Auto));
        app.add_element("Wall", None, plain_wall((0.0, 8.0), (6.0, 8.0))).unwrap();
        app.tag_plans();
        assert_eq!(app.document.view_labels(&plan).len(), 3, "automatic: the new wall is labelled by itself");
        assert_eq!(app.document.view_annotation(&plan).mode, AnnotateMode::Auto);
        // once: applied now, by hand from then on
        assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Once));
        assert_eq!(app.document.view_annotation(&plan).mode, AnnotateMode::Manual);
        app.add_element("Wall", None, plain_wall((0.0, 10.0), (6.0, 10.0))).unwrap();
        app.tag_plans();
        assert_eq!(app.document.view_labels(&plan).len(), 3);
        // a view that follows none is left alone
        assert!(app.follow_drawing_set(&plan, None, AnnotateMode::Manual));
        assert_eq!(app.document.view_annotation(&plan).set, None);
    }
    #[test]
    fn the_label_types_of_a_drawing_set_of_the_library_become_the_documents() {
        let (mut app, plan) = super::dim_refs::dimensioned();
        // the structural set of the library: its member label says name, profile and grade, along the member
        let set = app.library.drawing_sets.iter().find(|s| s.labels.iter().any(|l| l.key == "member")).expect("a set with a member label").key.clone();
        assert!(app.use_drawing_set_labels(&set, bim_library::Lang::En) > 0);
        let ty = app.document.label_type("profile").expect("named after the set's own name for it");
        assert_eq!(ty.fields, [LabelField::Name, LabelField::Profile, LabelField::Grade]);
        assert_eq!((ty.place, ty.frame, ty.leader), (bim_library::annotate::Place::Along, bim_library::annotate::Frame::None, false));
        assert!((ty.size - 0.0025).abs() < 1e-12);
        // a wall's type and thickness with a fixed text read from the wall
        let slab = app.library.drawing_sets.iter().flat_map(|s| &s.labels).find(|l| l.key == "slab").expect("a slab label").clone();
        app.document.set_label_type(suite_modeller::labels::from_drawing_set(&slab, "Slab"));
        assert!(app.label_element(&plan, ElementId(1), "Slab"));
        let said = said(&app, &plan);
        assert!(said[0].0.contains(" d= ") && said[0].0.chars().last().is_some_and(|c| c.is_ascii_digit()), "{said:?}");
    }

}

pub mod drawing_set {
    use crate::app::{App, ext::*};
    use bim_library::drawing::Discipline;
    use crate::app::core_tests::layers::tests::room;
    use serde_json::json;

    #[test]
    fn discipline_register_rejects_partial_sets_and_centres_views() {
        let mut app = App::default();
        app.set_model(room());
        let mut data = json!({
            "project":"Example", "number":"01", "client":"Client",
            "grids":[{"name":"A", "start":[0,-1], "end":[0,6]}],
            "sheets":[{"number":"P1","title":"Plan","paper_mm":[420,297],
                "views":[{"name":"Floor","kind":"floor","level":"00","discipline":"architecture",
                "crop":[[0,0],[8,5]],"centre_mm":[180,150],"scale":50}]}]
        });
        let mut invalid = data["sheets"][0].clone();
        invalid["number"] = "P2".into();
        invalid["views"][0]["name"] = "Other".into();
        invalid["views"][0]["level"] = "missing".into();
        data["sheets"].as_array_mut().unwrap().push(invalid);
        assert!(app.import_drawing_set(data.to_string().as_bytes()).is_err());
        assert!(app.document.sheets().is_empty() && app.document.plans().is_empty());
        assert!(app.modeller.model.grids().is_empty());
        data["sheets"].as_array_mut().unwrap().pop();
        app.import_drawing_set(data.to_string().as_bytes()).unwrap();
        let sheet = &app.document.sheets()[0];
        let path = &sheet.views[0].plan;
        assert_eq!(
            app.document.view_discipline(path),
            Some(Discipline::Architecture)
        );
        assert_eq!(app.document.view_origin(path), Some([4., 2.5]));
        assert_eq!(sheet.views[0].at, [0.18, 0.15]);
        assert_eq!(app.modeller.model.grids()[0].name, "A");
        assert!(app.import_drawing_set(data.to_string().as_bytes()).is_err());
        assert_eq!(app.document.sheets().len(), 1);
    }
}

pub mod trace {
    use crate::app::{App, ext::*};
    use bim_core::{Shape,element::PlanarForm};
    use crate::app::Message;
    use std::sync::Arc;
    use serde_json::{json, Value};

    fn sample() -> (App, Value) {
        let mut app = App::default();
        let mut room = crate::app::core_tests::layers::tests::room();
        let model = Arc::get_mut(&mut room).unwrap();
        model.path = "sample.ifc".into();
        model
            .props
            .insert(10, json!({"GlobalId":"wall"}).to_string());
        model
            .props
            .insert(20, json!({"GlobalId":"other"}).to_string());
        app.set_model(room);
        app.modeller.in_modeller = true;
        let item = json!({"name":"Wall","level":"00","refs":["wall"],
            "bounds":[[0,0,0],[8,5,3]],"sketch":{"kind":"wall","start":[0,2.5],"end":[8,2.5],
            "base":0,"height":3,"thickness":0.1}});
        (app, item)
    }

    fn data(items: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({"source":"sample.ifc","items":items})).unwrap()
    }

    #[test]
    fn trace_keeps_unmatched_geometry_and_can_be_undone() {
        let (mut app, item) = sample();
        let mut stale = item.clone();
        stale["refs"] = json!(["other"]);
        let _ = app.update(Message::TraceRead(data(json!([item, stale]))));
        assert_eq!(app.modeller.model.iter().count(), 1);
        assert!(app.models[0].model.element_ranges(10).is_empty());
        assert!(!app.models[0].model.element_ranges(20).is_empty());
        assert_eq!(app.modeller.taken.len(), 1);
        let _ = app.update(Message::Undo);
        assert!(app.modeller.taken.is_empty());
        assert_eq!(app.modeller.model.iter().count(), 0);
    }

    #[test]
    fn separate_floor_islands_share_a_source_but_keep_their_own_sketches() {
        let (mut app, mut item) = sample();
        item["sketch"] = json!({"kind":"floor","top":3,"thickness":0.2,"contours":[
            {"outline":[[0,0],[4,0],[4,5],[0,5]],"holes":[[[1,1],[1,2],[2,2],[2,1]]]},
            {"outline":[[6,0],[8,0],[8,5],[6,5]]}
        ]});
        app.trace_reference(&data(json!([item]))).unwrap();
        assert_eq!(app.modeller.model.iter().count(), 2);
        assert_eq!(app.modeller.taken.len(), 1);
    }

    #[test]
    fn measured_wall_stretches_with_the_axis_and_refuses_an_open_shell() {
        let (mut app, mut item) = sample();
        item["sketch"]["thickness"] = json!(5);
        // A triangular prism, with one end sloping from the base to the head.
        item["fitted"] = json!({
            "vertices":[[0,0,0],[1,0,0],[0,0,1],[0,1,0],[1,1,0],[0,1,1]],
            "triangles":[[0,1,2],[3,5,4],[0,3,4],[0,4,1],[1,4,5],[1,5,2],[2,5,3],[2,3,0]]
        });
        let mut bad = item.clone();
        bad["fitted"]["triangles"].as_array_mut().unwrap().pop();
        assert!(app.trace_reference(&data(json!([bad]))).is_err());
        assert!(app.modeller.taken.is_empty());
        app.trace_reference(&data(json!([item]))).unwrap();
        let model = &mut app.modeller.model;
        let element = model.iter().next().unwrap().clone();
        let mut next = element.shape_in_project(&model.grid);
        if let Shape::Planar(p) = &mut next {
            p.thickness = 2.;
            if let PlanarForm::Wall { end, .. } = &mut p.form {
                end.x = 12.;
            }
        }
        model.replace(element.reshaped(&model.grid, next)).unwrap();
        let solid = &model.evaluate(element.id).unwrap()[0].solid;
        assert!((solid.volume() - 36.).abs() < 1e-6);
    }

    #[test]
    fn conflicting_sources_abort_the_entire_batch() {
        let (mut app, item) = sample();
        assert!(app.trace_reference(&data(json!([item, item]))).is_err());
        assert!(app.modeller.taken.is_empty());
        assert_eq!(app.modeller.model.iter().count(), 0);
        app.modeller.in_modeller = false;
        assert!(app.trace_reference(&data(json!([item]))).is_err());
        assert!(app.modeller.taken.is_empty());
    }
}

pub mod mesh_edit {
    use crate::app::{App, ext::*};
    use crate::{model::Model,selection::Pickable};
    use glam::DVec3;
    use std::sync::Arc;
    use crate::app::Message;
    use iced::{mouse, widget::canvas::Program, Color, Point, Rectangle, Size};

    #[test]
    fn g_on_an_imported_component_is_a_single_reversible_move() {
        let layer = crate::model::Layer {
            positions: vec![0., 0., 0., 4., 0., 0., 0., 4., 0.],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let mut app = App::default();
        app.set_model(Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![layer])));
        app.click(Some(Pickable::Layer(0)), false);
        assert!(!app.begin_grab_objects());
        app.modeller.in_modeller = true;
        assert!(app.begin_grab_objects());
        for key in "z1000".chars() { let _ = app.update(Message::EditKey(key)); }
        let (preview, _) = app.edit_points_now().unwrap();
        assert!(preview.iter().all(|p| p.z == 1.));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.edit.is_none());
        assert!(app.modeller.mesh_changes.is_empty());
        assert!(app.begin_grab_objects());
        for key in "x-1500".chars() { let _ = app.update(Message::EditKey(key)); }
        let _ = app.update(Message::MeasureFinish);
        assert!(app.modeller.edit.is_none());
        assert_eq!(app.modeller.mesh_changes.len(), 1);
        app.open_mesh();
        assert_eq!(app.edit_points_now().unwrap().0, [
            DVec3::new(-1.5, 0., 0.), DVec3::new(2.5, 0., 0.), DVec3::new(-1.5, 4., 0.)
        ]);
        app.edit_escape();
        let _ = app.update(Message::Undo);
        assert!(app.modeller.mesh_changes.is_empty());
    }

    #[test]
    fn dragging_in_mesh_edit_then_tab_moves_only_the_boxed_corner() {
        let layer = crate::model::Layer {
            positions: vec![0., 0., 0., 4., 0., 0., 0., 4., 0.],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let mut app = App::default();
        app.set_model(Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![layer])));
        app.modeller.in_modeller = true;
        app.viewport_size = (1000., 800.);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.fit();
        app.click(Some(Pickable::Layer(0)), false);
        let _ = app.update(Message::EditProfile);
        let (x, y) = app.on_screen(DVec3::ZERO, 1000., 800.).unwrap();
        let start = Point::new(x + 24., y + 24.);
        let end = Point::new(x - 24., y - 24.);
        let mut state = Default::default();
        for (event, at) in [
            (mouse::Event::ButtonPressed(mouse::Button::Left), start),
            (mouse::Event::CursorMoved { position: end }, end),
            (mouse::Event::ButtonReleased(mouse::Button::Left), end),
        ] {
            let overlay = app.edit_overlay(Color::BLACK, Color::WHITE).unwrap();
            let bounds = Rectangle::new(Point::ORIGIN, Size::new(1000., 800.));
            let action = overlay.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(at)).unwrap();
            if let Some(message) = action.into_inner().0 { let _ = app.update(message); }
        }
        assert_eq!(app.mesh_selection_count(), 1);
        assert!(app.mesh_box_ready());
        let _ = app.update(Message::EditProfile);
        assert!(app.edit_follows_cursor());
        for key in "z1000".chars() { let _ = app.update(Message::EditKey(key)); }
        let _ = app.update(Message::MeasureFinish);
        let (points, _) = app.edit_points_now().unwrap();
        assert_eq!(points, [DVec3::Z, DVec3::X * 4., DVec3::Y * 4.]);
        assert!(!app.mesh_box_ready());
        let _ = app.update(Message::EditProfile);
        assert!(!app.editing_mesh());
    }
}

mod studios;
mod sketch_lines;
mod installation;
mod groups;
mod isometric;
mod wishes;
mod voids;
pub mod stair_studio {
    use crate::app::ext::*;
    use suite_modeller::stair_studio::straight;
    use openaec_ui::Language;
    use serde_json::json;
    use super::modeller_lib::{click, modelling};

    #[test]
    fn straight_stair_round_trip_keeps_dimensions_and_appears_in_browser() {
        let mut app = modelling();
        let project =
            json!({"units":"mm","stair":{"type":"straight","width":880,"going":220,"risers":16,"floorHeight":3000,"railSide":"none"}});
        app.stair_ready(&project, Language::English);
        click(&mut app, 0., 0.);
        click(&mut app, 0., 5.);
        let id = app.modeller.model.iter().next().unwrap().id;
        assert_eq!(app.component_counts(), [("IfcStair", 1)]);
        app.select_modelled(id);
        let saved = app.stair_project().unwrap();
        let s = straight(&saved, Language::English).unwrap();
        assert_eq!((s.width, s.depth, s.height, s.sill, s.railing), (0.88, 0.22, Some(3.), 16., false));
    }

    #[test]
    fn refuses_unsupported_layouts_and_units() {
        let mut project = json!({"units":"mm","stair":{"type":"straight","width":900,"going":250,"floorHeight":3000,"risers":16}});
        assert!(straight(&project, Language::English).is_ok());
        project["stair"]["type"] = json!("quarter");
        assert!(straight(&project, Language::English).is_err());
        project["stair"]["type"] = json!("straight");
        project["units"] = json!("m");
        assert!(straight(&project, Language::English).is_err());
    }
}

mod cast_in;
mod recesses;
mod drawings;
