use suite_app::app::common::grids::*;
use crate::app::{App};
use crate::annotations::{DatumKind};

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn the_grids_of_a_model_switched_off_go_with_it() {
        use crate::app::Message;
        use crate::model::{Layer, Model};
        let source = |name: &str, x: f32, grid: &str| {
            let layer = Layer { name: name.into(), positions: vec![x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x, 1.0, 0.0], indices: vec![0, 1, 2], elements: vec![(1, 0, 3)], ..Layer::default() };
            let mut model = Model::new(name.into(), "OBJ", vec![layer]);
            model.project.grids = vec![GridLine { name: grid.into(), a: [x, -5.0, 0.0], b: [x, 5.0, 0.0], rise: 0.0, bare: [false; 2] }];
            std::sync::Arc::new(model)
        };
        let mut app = App::default();
        app.set_model(source("first.obj", 0.0, "A"));
        app.add_model(source("second.obj", 6.0, "B"));
        app.show_grids = true;
        let names = |app: &App| app.datums().iter().filter(|d| matches!(d.kind, DatumKind::Grid(_))).map(|d| d.line.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&app), ["A", "B"]);
        let _ = app.update(Message::ModelVisible(1, false));
        assert_eq!(names(&app), ["A"]);
        let _ = app.update(Message::ModelVisible(1, true));
        let _ = app.update(Message::ModelVisible(0, false));
        assert_eq!(names(&app), ["B"]);
    }

    #[test]
    fn grids_that_run_the_same_way_are_dimensioned_in_a_chain_and_over_all() {
        let g = |name: &str, a: [f32; 3], b: [f32; 3]| GridLine { name: name.into(), a, b, rise: 0.0, bare: [false; 2] };
        // three lines along y at x = 0, 5.4 and 9, and two along x
        let grids = [g("1", [0.0, 0.0, 0.0], [0.0, 10.0, 0.0]), g("3", [9.0, 10.0, 0.0], [9.0, 0.0, 0.0]), g("2", [5.4, 0.0, 0.0], [5.4, 10.0, 0.0]), g("A", [-1.0, 2.0, 0.0], [10.0, 2.0, 0.0]), g("B", [-1.0, 8.0, 0.0], [10.0, 8.0, 0.0])];
        let dims = grid_dimensions(&grids);
        let labels: Vec<&str> = dims.iter().map(|d| d.label.as_str()).collect();
        assert_eq!(labels, ["3600", "5400", "9000", "6000"]);
        let extension = crate::annotations::grid_extension();
        let chain = dims[0].points[0].y;
        let total = dims[2].points[0].y;
        assert!(-extension < total && total < chain && chain < 10.0 + extension);
        assert!(dims[..2].iter().flat_map(|d| &d.points).all(|p| p.y == chain));
        assert!(dims[3].points.iter().all(|p| p.x > -1.0 - extension && p.x < 10.0 + extension));

        // Reversed, staggered ends still put both rows on every drawn grid.
        let mut staggered = grids[..3].to_vec();
        staggered[1].b[1] = 4.0;
        let rows = grid_dimensions(&staggered);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().flat_map(|d| &d.points).all(|p| p.y > 4.0 - extension && p.y < 10.0 + extension));
        assert!(grid_dimensions(&grids[..1]).is_empty());
    }
    use crate::model::{GridLine, Layer, Model};
    use crate::viewport::camera::ViewPreset;
    use crate::viewport::Navigate;
    use crate::app::Message;
    use glam::Vec3;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// A floor of 24 x 24 m at z = 0 (element 10), a slab over it at z = 3 from x = 4 to 13 along
    /// grid A (element 20), and grids A (along x) and 1 (along y) on the floor, seen from above.
    fn app() -> App {
        let square = |x0: f32, y0: f32, x1: f32, y1: f32, z: f32| [x0, y0, z, x1, y0, z, x1, y1, z, x0, y1, z];
        let mut positions = square(-12.0, -12.0, 12.0, 12.0, 0.0).to_vec();
        positions.extend(square(4.0, -1.0, 13.0, 1.0, 3.0));
        let layer = Layer {
            name: "Floors".into(),
            positions,
            indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
            elements: vec![(10, 0, 6), (20, 6, 6)],
            ..Layer::default()
        };
        let mut model = Model::new(PathBuf::from("grids.rvt"), "Revit", vec![layer]);
        model.project.grids = vec![
            GridLine { name: "A".into(), a: [-10.0, 0.0, 0.0], b: [10.0, 0.0, 0.0], rise: 0.0, bare: [false; 2] },
            GridLine { name: "1".into(), a: [0.0, -10.0, 0.0], b: [0.0, 10.0, 0.0], rise: 0.0, bare: [false; 2] },
        ];
        let mut app = App::default();
        app.set_model(Arc::new(model));
        app.camera.set_preset(ViewPreset::Top);
        app.fit();
        if let Some((_, to, _)) = app.anim.take() {
            app.camera = to;
        }
        app
    }

    /// A click `dy` pixels below where world point `p` is on screen.
    fn click(app: &mut App, p: Vec3, dy: f32) {
        let (w, h) = app.viewport_size;
        let n = app.camera.view_proj(w / h).project_point3(p);
        click_px(app, (n.x + 1.0) * 0.5 * w, (1.0 - n.y) * 0.5 * h + dy);
    }

    fn click_px(app: &mut App, x: f32, y: f32) {
        let (width, height) = app.viewport_size;
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width, height, add: false }));
    }

    /// Where grid `g`'s second bubble is on screen.
    fn bubble(app: &App, g: usize) -> iced::Point {
        let (w, h) = app.viewport_size;
        let grid = &app.model.as_ref().unwrap().project.grids[g];
        crate::annotations::bubble_centres(&app.camera.view_proj(w / h), (w, h), grid).expect("on screen")[1]
    }

    fn shows(app: &App, wording: &str) -> bool {
        let mut ui = crate::app::test_ui(app, iced::Size::new(1400.0, 900.0));
        ui.find(wording).is_ok()
    }

    #[test]
    fn a_click_on_a_grid_picks_it_and_shows_its_properties() {
        let mut app = app();
        // beside the line, over the floor in the same plane
        click(&mut app, Vec3::new(-5.0, 0.0, 0.0), 3.0);
        assert_eq!(app.picked_grid, Some(0));
        assert!(!app.has_selection());
        for shown in ["GRID", "A", "20000 mm", "0.0°", "+0 mm"] {
            assert!(shows(&app, shown), "{shown}");
        }
        // the slab in front of the line takes the click there
        click(&mut app, Vec3::new(5.0, 0.0, 0.0), 0.0);
        assert_eq!(app.picked_grid, None);
        assert_eq!(app.sel.primary(), Some(crate::app::Pickable::Element(20)));
        assert!(!shows(&app, "GRID"));
        // a bubble is always seen, also over the slab
        let end = bubble(&app, 0);
        click_px(&mut app, end.x, end.y + 4.0);
        assert_eq!(app.picked_grid, Some(0));
        assert!(!app.has_selection());
        click(&mut app, Vec3::new(0.0, 6.0, 0.0), 0.0);
        assert_eq!(app.picked_grid, Some(1));
        assert!(shows(&app, "90.0°"));
        let _ = app.update(Message::Escape);
        assert_eq!(app.picked_grid, None);
    }

    #[test]
    fn switching_the_grid_lines_off_lets_the_picked_grid_go_and_clicks_pass_through() {
        let mut app = app();
        click(&mut app, Vec3::new(-5.0, 0.0, 0.0), 0.0);
        assert_eq!(app.picked_grid, Some(0));
        let _ = app.update(Message::ToggleGrids);
        assert_eq!(app.picked_grid, None);
        click(&mut app, Vec3::new(-5.0, 0.0, 0.0), 0.0);
        assert_eq!(app.picked_grid, None);
        assert_eq!(app.sel.primary(), Some(crate::app::Pickable::Element(10)));
    }

    /// A room of 8 x 5 m with walls 3 m high and a slab over it at 3, levels 00 at 0 and 01 at 3,
    /// grids 1 (x = 0) and 2 (x = 8) along y and A (y = 0) along x, on the ground.
    fn building() -> App {
        let mut positions = vec![0.,0.,0., 8.,0.,0., 8.,5.,0., 0.,5.,0., 0.,0.,3., 8.,0.,3., 8.,5.,3., 0.,5.,3.];
        let mut indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        positions.extend([-1.,-1.,3., 9.,-1.,3., 9.,6.,3., -1.,6.,3.]);
        indices.extend([8, 9, 10, 8, 10, 11]);
        let layer = Layer { name: "Walls".into(), positions, indices, elements: vec![(10, 0, 24), (20, 24, 6)], ..Layer::default() };
        let mut model = Model::new(PathBuf::from("room.rvt"), "Revit", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        let grid = |name: &str, a: [f32; 2], b: [f32; 2]| GridLine { name: name.into(), a: [a[0], a[1], 0.0], b: [b[0], b[1], 0.0], rise: 0.0, bare: [false; 2] };
        model.project.grids = vec![grid("1", [0.0, -1.0], [0.0, 6.0]), grid("2", [8.0, -1.0], [8.0, 6.0]), grid("A", [-1.0, 0.0], [9.0, 0.0])];
        let mut app = App::default();
        app.set_model(Arc::new(model));
        app
    }

    fn settle(app: &mut App) {
        if let Some((_, to, _)) = app.anim.take() {
            app.camera = to;
        }
    }

    fn close(p: [f32; 3], q: [f32; 3]) -> bool {
        p.iter().zip(q).all(|(a, b)| (a - b).abs() < 1e-3)
    }

    /// A floor plan shows the grids just above its cut, so the floor it looks at does not hide
    /// them, and a click on one picks it there.
    #[test]
    fn a_floor_plan_shows_the_grids_at_its_cut_over_what_is_below_it() {
        let mut app = building();
        let level = app.document.levels()[1].path.clone();
        let _ = app.update(Message::NewPlan(Arc::from(level.as_str())));
        settle(&mut app);
        let z = 3.0 + 1.2 + IN_FRONT;
        let datums = app.datums();
        let model = app.model.clone().unwrap();
        assert_eq!(datums.len(), 3);
        for (i, (d, g)) in datums.iter().zip(&model.project.grids).enumerate() {
            assert_eq!(d.kind, DatumKind::Grid(i));
            assert_eq!(d.line.name, g.name);
            assert!(close(d.line.a, [g.a[0], g.a[1], z]) && close(d.line.b, [g.b[0], g.b[1], z]), "{d:?}");
        }
        // the slab at 3 lies over the model's grids, not over the plan's
        click(&mut app, Vec3::new(0.0, 2.5, z), 2.0);
        assert_eq!(app.picked_grid, Some(0));
        // the 3D view shows them where they are
        let _ = app.update(Message::SelectTab(0));
        let datums = app.datums();
        assert!(close(datums[0].line.a, model.project.grids[0].a), "{datums:?}");
    }

    /// A section shows the grids it crosses upright, from the bottom to the top of the model, and
    /// the levels across it, just in front of its cut; a click on a grid there picks it.
    #[test]
    fn a_section_shows_the_grids_it_crosses_upright_and_the_levels_across_it() {
        let mut app = building();
        let section = app.document.add_section("Section A", [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap();
        app.open_plan(&section);
        settle(&mut app);
        let datums = app.datums();
        // it looks to the left of its line (+y): in front of the cut is towards -y
        let y = 2.5 - IN_FRONT;
        let grids: Vec<_> = datums.iter().filter(|d| matches!(d.kind, DatumKind::Grid(_))).collect();
        assert_eq!(grids.iter().map(|d| d.line.name.as_str()).collect::<Vec<_>>(), ["1", "2"], "A runs along it");
        assert_eq!(grids[1].kind, DatumKind::Grid(1));
        assert!(close(grids[0].line.a, [0.0, y, 0.0]) && close(grids[0].line.b, [0.0, y, 3.0]), "{:?}", grids[0]);
        assert!(close(grids[1].line.a, [8.0, y, 0.0]) && close(grids[1].line.b, [8.0, y, 3.0]), "{:?}", grids[1]);
        // the levels across the model's width along the line, 1 m past it on both sides
        let levels: Vec<_> = datums.iter().filter(|d| matches!(d.kind, DatumKind::Level(_))).collect();
        assert_eq!(levels.iter().map(|d| d.line.name.as_str()).collect::<Vec<_>>(), ["00", "01"]);
        assert_eq!(levels[1].kind, DatumKind::Level(3.0));
        assert!(close(levels[1].line.a, [-2.0, y, 3.0]) && close(levels[1].line.b, [10.0, y, 3.0]), "{:?}", levels[1]);
        click(&mut app, Vec3::new(8.0, y, 1.5), 2.0);
        assert_eq!(app.picked_grid, Some(1));
    }
}
