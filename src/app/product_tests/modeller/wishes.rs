//! What is picked and shown as one (a group, the bars, the parts of a curtain wall), and the
//! tools on it: the gizmo, the preview of a move, the drawing templates and the numbering.

use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::kinds::modeller::explorer::ExplorerMessage;
use crate::app::kinds::modeller::gizmo::GizmoEvent;
use crate::app::kinds::modeller::numbering::{NumberField, NumberingMessage};
use crate::app::modeller::keys::ModelKey;
use crate::app::{App, Message};
use crate::viewport::Navigate;
use bim_core::reinforcement::{BarSort, Extra, Net, Nets};
use bim_core::ElementId;
use glam::DVec3;
use openaec_ui::Language::English;
use suite_modeller::transform::TransformKind;
use suite_modeller::{GroupsExt, ModelTool};

const WALLS: [ElementId; 2] = [ElementId(1), ElementId(2)];

/// Two walls of 4 m, 2 m apart, in the Modeller, with no tool on.
fn two_walls() -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for y in [0.0, 2.0] {
        click(&mut app, 0.0, y);
        click(&mut app, 4.0, y);
        let _ = app.update(Message::Escape);
    }
    app.select_tool();
    app
}

fn grouped() -> App {
    let mut app = two_walls();
    app.select_modelled_group(&WALLS);
    let _ = app.update(Message::ModelKey(ModelKey::Group, English));
    app
}

fn starts(app: &App) -> Vec<DVec3> {
    WALLS.iter().map(|id| app.modeller.model.get(*id).unwrap().shape_in_project(&app.modeller.model.grid).placement().unwrap()).collect()
}

fn hover(app: &mut App, at: DVec3) {
    let (x, y) = app.on_screen(at, 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
}

fn layer(app: &App, name: &str) -> usize {
    let layers = &app.model.as_ref().unwrap().layers;
    layers.iter().position(|l| l.name.ends_with(name)).unwrap_or_else(|| panic!("{name}: {:?}", layers.iter().map(|l| &l.name).collect::<Vec<_>>()))
}

fn number(app: &mut App, message: NumberingMessage) {
    let _ = app.update(Message::Explorer(ExplorerMessage::Numbering(message)));
}

#[test]
fn the_bars_are_a_layer_of_their_own_apart_from_the_concrete() {
    let mut app = two_walls();
    let mut wall = app.modeller.model.get(WALLS[0]).unwrap().clone();
    wall.nets = Some(Nets { cover: 0.03, bottom: Net { diameter: 0.008, spacing: 0.15 }, top: None });
    app.modeller.model.replace(wall).unwrap();
    app.show_modelled();
    let (bars, walls) = (layer(&app, "IfcReinforcingBar"), layer(&app, "IfcWall"));
    assert_ne!(bars, walls);
    let was = app.visible[bars];
    let _ = app.update(Message::Layer(bars, !was));
    assert_eq!((app.visible[bars], app.visible[walls]), (!was, true));
    // and it stays as it was put when the model changes
    app.show_modelled();
    assert_eq!(app.visible[layer(&app, "IfcReinforcingBar")], !was);
}

#[test]
fn the_mullions_and_the_panels_of_a_curtain_wall_go_off_on_their_own() {
    let (mut app, _) = super::curtain::wall();
    let (members, panels) = (layer(&app, "IfcMember"), layer(&app, "IfcPlate"));
    let _ = app.update(Message::Layer(panels, false));
    assert!(app.visible[members] && !app.visible[panels]);
}

#[test]
fn moving_a_group_shows_it_where_it_would_come() {
    let mut app = grouped();
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 0.0, 0.0);
    let ink = iced::Color::BLACK;
    let source = app.placing_overlay(ink).expect("the walls are shown at once").faces;
    hover(&mut app, DVec3::new(0.0, 5.0, 0.0));
    let shown = app.placing_overlay(ink).unwrap().faces;
    assert_eq!(shown.len(), source.len());
    let by = shown[0][0][0] - source[0][0][0];
    assert!((by - glam::Vec3::new(0.0, 5.0, 0.0)).length() < 0.02, "{by}");
    assert!(starts(&app)[0].y.abs() < 1e-6, "nothing has moved yet");
}

#[test]
fn the_gizmo_moves_a_group_along_one_axis_in_one_step() {
    let mut app = two_walls();
    app.select_modelled(WALLS[0]);
    assert!(app.gizmo_at().is_none(), "one element has its grips");
    app.select_modelled_group(&WALLS);
    let before = starts(&app);
    let at = app.gizmo_at().expect("several elements have the gizmo");
    let _ = app.update(Message::Gizmo(GizmoEvent::Press(crate::app::kinds::modeller::gizmo::Part::Arrow(0))));
    // dragged off to the side too: only x counts
    let (x, y) = app.on_screen(at + DVec3::new(3.0, 1.5, 0.0), 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Gizmo(GizmoEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
    let _ = app.update(Message::Gizmo(GizmoEvent::Release));
    for (was, is) in before.iter().zip(starts(&app)) {
        assert!((is - *was - DVec3::new(3.0, 0.0, 0.0)).length() < 0.02, "{was} {is}");
    }
    let _ = app.update(Message::Undo);
    assert!(starts(&app).iter().zip(&before).all(|(a, b)| (*a - *b).length() < 1e-9), "one step back");
}

#[test]
fn the_type_box_names_the_group_that_is_picked() {
    let mut app = grouped();
    let id = app.modeller.model.groups()[0].id;
    app.rename_group(id, "Hull");
    app.select_modelled_group(&WALLS);
    let p = crate::theme::ThemeKind::Light.palette();
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 600.0), app.type_selector(p, English).expect("the type box"));
    assert!(ui.find("Hull").is_ok());
}

#[test]
fn the_drawings_of_an_assembly_stand_apart_and_the_model_in_3d_is_always_listed() {
    let mut app = grouped();
    let id = app.modeller.model.groups()[0].id;
    app.set_group_assembly(id, true);
    app.assembly_drawing(id, English);
    for key in ["views", "views-plans", "views-sections", "views-3d", "views-sheets", "assemblies"] {
        app.modeller.explorer_open.insert(key.into());
    }
    app.modeller.explorer_open.insert(format!("assembly:{id}"));
    let rows = app.explorer_rows(English);
    let at = |label: &str| rows.iter().position(|r| r.label == label).unwrap_or_else(|| panic!("{label}"));
    let (views, assemblies) = (at("Views and sheets"), at("Assemblies"));
    assert!(rows[views..assemblies].iter().any(|r| r.label == "Model in 3D"));
    let paths = |rows: &[suite_modeller::explorer::ExplorerRow]| rows.iter().filter(|r| matches!(r.on_click, ExplorerMessage::View(_) | ExplorerMessage::Sheet(_))).count();
    // the views, tables and two sheets of it, and none of them among the views of the model
    let (plans, sections, sheets) = (app.document.plans(), app.document.sections(), app.document.sheets());
    let own = |path: &str| app.document.view_presentation(path)["assembly"].as_u64() == Some(id);
    let of_it = plans.iter().filter(|v| own(&v.path)).count() + sections.iter().filter(|s| own(&s.path)).count() + sheets.len();
    assert_eq!((paths(&rows[assemblies..]), sheets.len()), (of_it, 2));
    assert_eq!(paths(&rows[views..assemblies]), plans.iter().filter(|v| !own(&v.path)).count());
}

#[test]
fn a_view_follows_a_drawing_template_and_lets_it_go() {
    let mut app = two_walls();
    let level: std::sync::Arc<str> = app.document.levels()[0].path.as_str().into();
    let _ = app.update(Message::NewPlan(level));
    let plan = app.document.plans().first().map(|v| v.path.clone()).expect("a plan of the level");
    assert!(app.view_template_of(&plan).is_none());
    assert!(app.set_view_template(&plan, Some("fabrication-prefab-concrete-reinforcement")));
    assert_eq!(app.template_shows(&plan, "Level 0 › IfcReinforcingBar"), Some(true));
    assert!(app.set_view_template(&plan, Some("fabrication-prefab-concrete-formwork")));
    assert_eq!(app.template_shows(&plan, "Level 0 › IfcReinforcingBar"), Some(false));
    assert!(app.set_view_template(&plan, None));
    assert_eq!(app.template_shows(&plan, "Level 0 › IfcReinforcingBar"), None);
}

#[test]
fn an_extra_is_said_to_be_a_starter_net_in_one_step() {
    let mut app = two_walls();
    app.select_modelled(WALLS[0]);
    let _ = app.update(Message::AddStarters);
    let sort = |app: &App| app.modeller.model.get(WALLS[0]).unwrap().extras.first().map(Extra::sort);
    assert_eq!(sort(&app), Some(BarSort::Starters));
    app.select_modelled(WALLS[0]);
    let _ = app.update(Message::ExtraSort(0, BarSort::StarterNet));
    assert_eq!(sort(&app), Some(BarSort::StarterNet));
    let _ = app.update(Message::Undo);
    assert_eq!(sort(&app), Some(BarSort::Starters));
}

#[test]
fn walls_are_numbered_from_the_pane_after_a_preview_and_the_numbering_is_kept() {
    let mut app = two_walls();
    app.sel.clear();
    app.selection_changed();
    number(&mut app, NumberingMessage::Open(None));
    let marks = |app: &App| WALLS.map(|id| app.modeller.model.get(id).unwrap().mark.clone());
    // the wall at the top of the plan is the first
    let shown: Vec<(u64, String)> = app.modeller.numbering.as_ref().unwrap().preview.numbered.iter().map(|n| (n.id, n.after.clone())).collect();
    assert_eq!(shown, [(2, "Wall-1".into()), (1, "Wall-2".into())]);
    assert_eq!(marks(&app), [None, None], "a preview writes nothing");
    // typed: from 10 on, in two digits
    number(&mut app, NumberingMessage::Typed(NumberField::Start(2), "9".into()));
    number(&mut app, NumberingMessage::Typed(NumberField::Width(2), "2".into()));
    number(&mut app, NumberingMessage::Apply);
    assert_eq!(marks(&app), [Some("Wall-10".into()), Some("Wall-09".into())]);
    assert!(app.modeller.numbering.as_ref().unwrap().preview.numbered.iter().all(|n| n.before == n.after));
    let _ = app.update(Message::Undo);
    assert_eq!(marks(&app), [None, None], "one step back");
    let _ = app.update(Message::Redo);
    number(&mut app, NumberingMessage::Save);
    // the file has the marks and the numbering
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document, "walls.ifcx").expect("IFCX");
    let source = crate::loaders::Source::Bytes { name: "walls.ifcx".into(), data: std::sync::Arc::new(bytes) };
    let mut back = App::default();
    back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back")));
    assert_eq!(marks(&back), marks(&app));
    assert_eq!(back.modeller.model.numberings(), app.modeller.model.numberings());
    assert_eq!(back.modeller.model.numberings().len(), 1);
}

/// Selects a column 0.3 by 0.5 m at (6, 0).
fn column(app: &mut App) -> ElementId {
    let profile = bim_core::profile::ProfileDef::Rectangle { width: 0.3, height: 0.5 };
    let shape = bim_core::Shape::Linear(bim_core::LinearDef { start: DVec3::new(6.0, 0.0, 0.0), end: DVec3::new(6.0, 0.0, 3.0), profile, roll: 0.0, role: Default::default() });
    let id = app.add_element("Column", None, shape).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    id
}

fn roll(app: &App, id: ElementId) -> f64 {
    let bim_core::Shape::Linear(l) = &app.modeller.model.get(id).unwrap().shape else { panic!("a column") };
    l.roll
}

fn quarter(app: &mut App, about: DVec3) {
    app.begin_transform(TransformKind::Rotate);
    let t = app.modeller.transform.take().expect("a turn is under way");
    app.finish_transform(suite_modeller::transform::Transform { points: vec![about, about + DVec3::X, about + DVec3::Y], ..t });
    app.keep_model_history();
}

#[test]
fn a_turn_takes_a_column_round_its_own_axis() {
    let mut app = two_walls();
    let id = column(&mut app);
    quarter(&mut app, DVec3::new(6.0, 0.0, 0.0));
    assert!((roll(&app, id) - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{}", roll(&app, id));
    let _ = app.update(Message::Undo);
    assert_eq!(roll(&app, id), 0.0, "one step");
}

#[test]
fn a_ring_of_the_gizmo_turns_a_group_in_3d() {
    use crate::app::kinds::modeller::gizmo::Part;
    let mut app = grouped();
    let before = starts(&app);
    let middle = app.gizmo_at().expect("a gizmo");
    let mut drag = |app: &mut App, at: DVec3| {
        let (x, y) = app.on_screen(at, 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Gizmo(GizmoEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
    };
    let _ = app.update(Message::Gizmo(GizmoEvent::Press(Part::Ring(2))));
    drag(&mut app, middle + DVec3::X * 3.0);
    drag(&mut app, middle + DVec3::Y * 3.0);
    let _ = app.update(Message::Gizmo(GizmoEvent::Release));
    let turned = starts(&app);
    for (a, b) in before.iter().zip(&turned) {
        let (a, b) = ((*a - middle).truncate(), (*b - middle).truncate());
        assert!((a.perp() - b).length() < 0.02, "{a} {b}");
    }
    let _ = app.update(Message::Undo);
    assert_eq!(starts(&app), before, "one step back");
}

#[test]
fn an_arc_of_a_wall_is_one_line_of_its_sketch_again() {
    use bim_core::element::WallCorner;
    let mut app = two_walls();
    let mut wall = app.modeller.model.get(WALLS[0]).unwrap().clone();
    // round at the top: a half circle over straight sides
    let size = glam::DVec2::new(4.0, 3.0);
    let corners = [glam::DVec2::ZERO, glam::DVec2::new(4.0, 0.0), glam::DVec2::new(4.0, 1.0), glam::DVec2::new(0.0, 1.0)];
    wall.wall_curves = vec![WallCorner::ring(&corners, &[0.0, 0.0, 1.0, 0.0], |p| p / size)];
    wall.wall_profile = wall.wall_rings().to_vec();
    let height = match &wall.shape { bim_core::Shape::Planar(p) => match p.form { bim_core::element::PlanarForm::Wall { height, .. } => height, _ => 0.0 }, _ => 0.0 };
    app.modeller.model.replace(wall.clone()).unwrap();
    app.show_modelled();
    for chords_only in [false, true] {
        // a wall kept in chords, as an earlier version made it, gets its arc back too
        if chords_only {
            let mut old = app.modeller.model.get(WALLS[0]).unwrap().clone();
            old.wall_curves.clear();
            app.modeller.model.replace(old).unwrap();
        }
        app.select_modelled(WALLS[0]);
        let _ = app.update(Message::EditProfile);
        let sketch = app.modeller.sketch.as_ref().expect("the wall's sketch");
        assert_eq!(sketch.segments.len(), 4, "chords only {chords_only}, height {height}: {:?}", sketch.segments.len());
        assert_eq!(sketch.segments.iter().filter(|s| s.bulge != 0.0).count(), 1);
        // finished with a change it is an arc still
        app.finish_sketch();
        assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
        let kept = app.modeller.model.get(WALLS[0]).unwrap();
        assert_eq!(kept.wall_curves[0].iter().filter(|c| c.through.is_some()).count(), 1);
        assert!(kept.wall_rings()[0].len() > 30, "smooth: {}", kept.wall_rings()[0].len());
    }
}

#[test]
fn an_end_of_a_levels_line_is_dragged_and_its_area_follows_in_3d() {
    use std::sync::Arc;
    let mut app = two_walls();
    let section: Arc<str> = app.document.add_section("Section A", [-1.0, -1.0], [6.0, -1.0], 6.0).unwrap().into();
    let level: Arc<str> = app.document.levels()[0].path.as_str().into();
    let line = |app: &App| app.view_datums(&section).into_iter().find(|d| d.level.is_some()).map(|d| (d.a[0].min(d.b[0]), d.a[0].max(d.b[0]))).unwrap();
    let before = line(&app);
    let _ = app.update(Message::LevelEnd(section.clone(), level.clone(), true, 9.0));
    let after = line(&app);
    assert!((after.1 - 9.0).abs() < 1e-3 && (after.0 - before.0).abs() < 1e-3, "{before:?} {after:?}");
    // the area is the level's own: 9 m along the section is x = 8
    let area = app.document.levels()[0].area.expect("an area");
    assert!((area[1][0] - 8.0).abs() < 1e-3, "{area:?}");
    // kept in the file
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document, "level.ifcx").expect("IFCX");
    let source = crate::loaders::Source::Bytes { name: "level.ifcx".into(), data: Arc::new(bytes) };
    let mut back = App::default();
    back.set_model(Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back")));
    assert_eq!(back.document.levels()[0].area, Some(area));
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.levels()[0].area, None, "one step back");
    assert_eq!(line(&app), before);
}

#[test]
fn a_grid_line_in_a_section_has_its_bubble_at_the_top_only() {
    let mut app = two_walls();
    app.add_grid_line(glam::DVec2::new(1.0, -3.0), glam::DVec2::new(1.0, 9.0)).unwrap();
    app.show_modelled();
    let section = app.document.add_section("Section A", [-1.0, -1.0], [6.0, -1.0], 12.0).unwrap();
    let grids: Vec<_> = app.view_datums(&section).into_iter().filter(|d| d.level.is_none()).collect();
    assert_eq!(grids.len(), 1);
    assert!(grids[0].one_head && grids[0].b[1] > grids[0].a[1], "{:?}", grids[0]);
}

#[test]
fn a_free_face_is_pushed_up_to_a_body_by_a_typed_height() {
    use crate::app::kinds::modeller::sketch::SketchTool;
    let mut app = two_walls();
    app.sel.clear();
    app.selection_changed();
    let count = app.modeller.model.iter().count();
    let _ = app.update(Message::BodyTool(SketchTool::Rectangle));
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.body));
    click(&mut app, 6.0, 0.0);
    click(&mut app, 8.0, 1.0);
    app.finish_sketch();
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
    assert_eq!(app.modeller.model.iter().count(), count + 1);
    assert!(app.edit_follows_cursor(), "it is pulled at once");
    for key in "2000".chars() {
        app.edit_key(key);
    }
    app.put_down();
    let body = app.modeller.model.iter().last().unwrap().id;
    let volume = app.modeller.model.evaluate(body).unwrap()[0].solid.volume();
    // the height typed goes on top of the 10 mm the face is thick
    assert!((volume - 2.0 * 2.01).abs() < 1e-6, "{volume}");
}

#[test]
fn the_mouse_drags_the_grip_at_an_end_of_the_level_picked() {
    use iced::mouse;
    use iced::widget::canvas::Program;
    use openaec_ui::iced;
    let mut app = two_walls();
    let _ = app.update(Message::NewSection([-1.0, -1.0], [6.0, -1.0], "Section"));
    let section = app.document.sections().last().unwrap().path.clone();
    let level: std::sync::Arc<str> = app.document.levels()[0].path.as_str().into();
    let _ = app.update(Message::PickLevel(Some(level)));
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 800.0));
    let right = |app: &App| app.view_datums(&section).into_iter().find(|d| d.level.is_some()).map(|d| d.a[0].max(d.b[0])).unwrap();
    let before = right(&app);
    let message = {
        let layer = app.marks_layer(app.theme.palette(), English).expect("the drawing's layer");
        let grips = layer.level_grips(&layer.screen(bounds));
        assert_eq!(grips.len(), 2, "one at either end");
        let from = grips.iter().find(|g| g.1).unwrap().2;
        let to = iced::Point::new(from.x + 60.0, from.y + 3.0);
        let mut state = Default::default();
        let mut send = |event: mouse::Event, at: iced::Point| layer.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(at));
        assert!(send(mouse::Event::ButtonPressed(mouse::Button::Left), from).is_some());
        assert!(send(mouse::Event::CursorMoved { position: to }, to).is_some());
        send(mouse::Event::ButtonReleased(mouse::Button::Left), to).expect("the drag is put down").into_inner().0.expect("a message")
    };
    let _ = app.update(message);
    assert!(right(&app) > before + 0.5, "{before} {}", right(&app));
    let _ = app.update(Message::Undo);
    assert_eq!(right(&app), before);
}
