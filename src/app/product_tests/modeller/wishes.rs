//! What is picked and shown as one (a group, the bars, the parts of a curtain wall), and the
//! tools on it: the gizmo, the preview of a move, the drawing templates and the numbering.

use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::kinds::modeller::explorer::ExplorerMessage;
use crate::app::kinds::modeller::element_props::{ElementField, FactChange};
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

/// The project written to a file and read again.
pub(super) fn round_trip(app: &App) -> App {
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document, "walls.ifcx").expect("IFCX");
    let source = crate::loaders::Source::Bytes { name: "walls.ifcx".into(), data: std::sync::Arc::new(bytes) };
    let mut back = App::default();
    back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back")));
    back
}

#[test]
fn a_library_changed_without_a_redraw_is_in_the_file_that_is_saved() {
    let mut app = two_walls();
    let written = |app: &App| String::from_utf8(crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "walls.ifcx").expect("IFCX")).unwrap();
    // a material named anew straight in the library: nothing shows the model again
    app.library.materials[0].names.en = "Timber of the save test".into();
    assert!(!written(&app).contains("Timber of the save test"), "the model shown has the library of before");
    let _ = app.start_save(std::env::temp_dir().join("o3v-library-save.ifcx"), true);
    assert_eq!(app.modeller.kept.library.as_ref(), Some(&app.library));
    assert!(written(&app).contains("Timber of the save test"), "what is saved has the library as it is");
    // a save with nothing changed shows nothing again
    app.status = crate::app::Status::Ready;
    let shown = app.model.as_ref().unwrap().id;
    let _ = app.start_save(std::env::temp_dir().join("o3v-library-save.ifcx"), true);
    assert_eq!(app.model.as_ref().unwrap().id, shown);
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
    wall.nets = Some(Nets { cover: None, bottom: Net { diameter: 0.008, spacing: 0.15 }, top: None, cages: None });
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
fn a_change_to_a_beam_leaves_the_bars_of_the_walls_as_they_are() {
    let mut app = two_walls();
    let mut wall = app.modeller.model.get(WALLS[0]).unwrap().clone();
    wall.nets = Some(Nets { cover: Some(0.03), bottom: Net { diameter: 0.008, spacing: 0.15 }, top: None, cages: None });
    app.modeller.model.replace(wall).unwrap();
    app.set_model_tool(Some((ModelTool::Linear(bim_core::LinearKind::Beam), "Beam")));
    click(&mut app, 0.0, 6.0);
    click(&mut app, 4.0, 6.0);
    app.select_tool();
    let beam = app.modeller.model.iter().find(|e| e.class() == "IfcBeam").unwrap().id;
    let mut reinforced = app.modeller.model.get(beam).unwrap().clone();
    reinforced.reinforcement = Some(bim_core::reinforcement::Reinforcement::default());
    app.modeller.model.replace(reinforced).unwrap();
    app.show_modelled();
    // the bars of each kind of element are a layer of their own
    let of_walls = layer(&app, "IfcWall › IfcReinforcingBar");
    let of_beams = layer(&app, "IfcBeam › IfcReinforcingBar");
    assert_ne!(of_walls, of_beams);
    let indices = |app: &App, name: &str| app.model.as_ref().unwrap().layers[layer(app, name)].indices.clone();
    let (walls, beams) = (indices(&app, "IfcWall › IfcReinforcingBar"), indices(&app, "IfcBeam › IfcReinforcingBar"));
    let mut closer = app.modeller.model.get(beam).unwrap().clone();
    closer.reinforcement.as_mut().unwrap().spacing /= 2.0;
    app.modeller.model.replace(closer).unwrap();
    app.show_modelled();
    assert!(indices(&app, "IfcBeam › IfcReinforcingBar").len() > beams.len());
    assert_eq!(indices(&app, "IfcWall › IfcReinforcingBar"), walls);
    // and they go off apart from each other, and from the concrete
    let of_beams = layer(&app, "IfcBeam › IfcReinforcingBar");
    let _ = app.update(Message::Layer(of_beams, false));
    let shown = ["IfcBeam › IfcReinforcingBar", "IfcWall › IfcReinforcingBar", "IfcWall"].map(|name| {
        app.visible[app.model.as_ref().unwrap().layers.iter().position(|l| l.name == name || l.name.ends_with(&format!(" / {name}"))).unwrap()]
    });
    assert_eq!(shown, [false, true, true]);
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
fn a_template_says_whether_dimensions_are_written_and_the_view_stands_over_it() {
    use crate::drawing::view_look::Field;
    let mut app = two_walls();
    let level: std::sync::Arc<str> = app.document.levels()[0].path.as_str().into();
    let _ = app.update(Message::NewPlan(level));
    let plan = app.document.plans()[0].path.clone();
    assert!(app.document.add_dimension(&plan, [0.0, 0.0], [4.0, 0.0]));
    let _ = app.update(Message::Escape);
    let drawn = |app: &App| app.document.view_dimensions(&plan).len();
    assert_eq!(drawn(&app), 1);
    // a preliminary design writes no dimensions; the dimension itself stays
    let _ = app.update(Message::ViewTemplateFollow(Some("floor-plan-vo-200".into())));
    assert_eq!((drawn(&app), app.document.view_marks(&plan).unwrap().0.len()), (0, 1));
    assert_eq!(app.template_detail(&plan), Some(bim_library::template::Detail::Outline));
    app.set_view_look(&plan, Field::Dimensions, "on".into());
    assert_eq!(drawn(&app), 1, "the view says it itself");
    app.set_view_look(&plan, Field::Dimensions, String::new());
    assert_eq!(drawn(&app), 0);
    // taken back with the template it followed
    let _ = app.update(Message::Undo);
    assert_eq!((drawn(&app), app.view_template_of(&plan)), (1, None));
}

#[test]
fn a_beam_and_a_column_drawn_in_a_section_land_at_its_plane() {
    use bim_core::{LinearKind, Refusal, Shape};
    let mut app = two_walls();
    // along x at y = 1, looking to the north
    let section = app.document.add_section("Section A", [0.0, 1.0], [6.0, 1.0], 4.0).unwrap();
    app.open_plan(&section);
    app.finish_animation();
    let at = |app: &mut App, x: f64, z: f64| {
        let (x, y) = app.on_screen(DVec3::new(x, 1.0, z), 1000.0, 800.0).expect("in sight");
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
    };
    let newest = |app: &App| app.modeller.model.iter().max_by_key(|e| e.id.0).map(|e| e.shape_in_project(&app.modeller.model.grid)).unwrap();
    let before = app.modeller.model.iter().count();
    app.set_model_tool(Some((ModelTool::Linear(LinearKind::Beam), "Beam")));
    at(&mut app, 1.0, 1.5);
    at(&mut app, 3.0, 2.3);
    let _ = app.update(Message::Escape);
    let Shape::Linear(beam) = newest(&app) else { panic!("a beam") };
    assert!(beam.start.distance(DVec3::new(1.0, 1.0, 1.5)) < 1e-6 && beam.end.distance(DVec3::new(3.0, 1.0, 2.3)) < 1e-6, "{beam:?}");
    // a column stands on the level under the click
    app.set_model_tool(Some((ModelTool::Linear(LinearKind::Column), "Column")));
    at(&mut app, 5.0, 1.0);
    let Shape::Linear(column) = newest(&app) else { panic!("a column") };
    assert!(column.start.truncate().distance(glam::DVec2::new(5.0, 1.0)) < 1e-6 && column.start.z.min(column.end.z).abs() < 1e-6, "{column:?}");
    // a floor needs its area: it says where it is drawn
    app.set_model_tool(Some((ModelTool::Slab, "Slab")));
    at(&mut app, 1.0, 0.5);
    assert_eq!(app.modeller.refusal, Some(Refusal::InPlan));
    assert_eq!(app.modeller.model.iter().count(), before + 2);
    // one step to take back each
    app.set_model_tool(None);
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.iter().count(), before + 1);
}

#[test]
fn a_pile_plan_made_new_follows_the_template_for_pile_plans() {
    let mut app = two_walls();
    let level = app.document.levels()[0].path.clone();
    app.new_plan_of(&level, crate::document::PlanKind::StructuralUp, "Pile plan");
    let plan = app.document.plans().iter().find(|p| p.kind == crate::document::PlanKind::StructuralUp).map(|p| p.path.clone()).expect("the pile plan");
    assert_eq!(app.view_template_of(&plan), Some("structure-pile-plan"));
    assert_eq!((app.template_shows(&plan, "Level 0 › IfcPile"), app.template_shows(&plan, "Level 0 › IfcWall")), (Some(true), Some(false)));
    // a floor plan follows none by itself
    app.new_plan(&level);
    assert!(app.document.plans().iter().filter(|p| p.kind == crate::document::PlanKind::Floor).all(|p| app.view_template_of(&p.path).is_none()));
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
    let back = round_trip(&app);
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
    let drag = |app: &mut App, at: DVec3| {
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
    app.keep_model_history();
    let level: Arc<str> = app.document.levels()[0].path.as_str().into();
    app.keep_model_history();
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
    assert!(grids[0].bare == [true, false] && grids[0].b[1] > grids[0].a[1], "{:?}", grids[0]);
}

#[test]
fn where_a_level_and_a_grid_line_cross_the_nearest_is_picked() {
    use suite_modeller::{Cursor3dExt, GridsExt};
    let mut app = two_walls();
    app.viewport_size = (1000.0, 800.0);
    app.add_grid_line(glam::DVec2::new(1.0, -3.0), glam::DVec2::new(1.0, 9.0)).unwrap();
    app.show_modelled();
    let section = app.document.add_section("Section A", [-1.0, -1.0], [6.0, -1.0], 12.0).unwrap();
    assert!(app.document.set_view_presentation(&section, serde_json::json!({ "look": { "grid": { "heads": "high" } } })));
    let _ = app.update(Message::OpenPlan(section.as_str().into()));
    if let Some((_, to, _)) = app.anim.take() {
        app.camera = to;
    }
    app.settle_modelled();
    let lines = app.view_datums(&section);
    let level = lines.iter().find(|d| d.level.is_some()).unwrap().a[1];
    let cross = drawing_px(&app, [lines.iter().find(|d| d.level.is_none()).unwrap().a[0], level]);
    let click = |app: &mut App, x: f32, y: f32| {
        let _ = app.update(Message::PickLevel(None));
        app.pick_grid(None);
        app.click_marks(&[(x, y)]);
        if app.picked_level.is_none() {
            let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        }
        (app.picked_level.is_some(), app.picked_grid)
    };
    assert_eq!(click(&mut app, cross.x + 5.0, cross.y + 1.0), (true, None), "the level is nearer");
    assert_eq!(click(&mut app, cross.x + 1.0, cross.y - 5.0), (false, Some(0)), "the grid line is nearer (it ends at this level)");
    // nothing of the 3D view lies over the drawing
    assert!(app.cursor3d_overlay().is_none());
    assert!(app.grid_series_overlay(app.theme.palette(), English).is_none());
}

/// Two walls with grid lines 1 and 2 on a plan that says itself how they look: 1 runs 2 m there
/// with its bubble below, 2 as the model has it.
fn short_grids() -> (App, std::sync::Arc<str>) {
    let mut app = two_walls();
    for x in [1.0, 3.0] {
        app.add_grid_line(glam::DVec2::new(x, -3.0), glam::DVec2::new(x, 9.0)).unwrap();
    }
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    let first = app.modeller.model.grids()[0].name.clone();
    assert!(app.document.set_view_presentation(&plan, serde_json::json!({ "look": { "runs": { first: [[1.0, 0.0], [1.0, 2.0]] }, "grid": { "heads": "low" } } })));
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    app.settle_modelled();
    (app, plan.as_str().into())
}

#[test]
fn a_short_grid_line_of_a_view_is_picked_and_changed_as_it_is_drawn() {
    use iced::mouse;
    use iced::widget::canvas::Program;
    use openaec_ui::iced;
    let (mut app, plan) = short_grids();
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 800.0));
    let run = |app: &App, k: usize| crate::signs::runs(&app.document, &plan, &app.view_datums(&plan))[k].clone();
    let lines = app.modeller.model.grids().to_vec();
    let before = run(&app, 0);
    assert_eq!((before.ends, before.heads), ([[1.0, 0.0], [1.0, 2.0]], [true, false]));
    for on_paper in [true, false] {
        app.drawing_on_paper = on_paper;
        let at = |app: &App, q: [f64; 2]| {
            let layer = app.marks_layer(app.theme.palette(), English).unwrap();
            layer.px(&layer.screen(bounds), q).unwrap()
        };
        // the line is taken where the view draws it, not further on where the model has it
        let (on, past) = (at(&app, [1.0, 1.0]), at(&app, [1.0, 6.0]));
        assert_eq!(app.grid_within(on.x, on.y, 1000.0, 800.0, None, 5.0), Some(0));
        assert_eq!(app.grid_within(past.x, past.y, 1000.0, 800.0, None, 5.0), None);
        app.pick_grid(Some(0));
        assert!(!suite_modeller::GridsExt::can_edit_grid_ends(&app), "Tab does not open the ends of the model");
        let message = {
            let layer = app.marks_layer(app.theme.palette(), English).unwrap();
            let grips = layer.run_grips(&layer.screen(bounds));
            assert_eq!(grips.len(), 2, "one at either end");
            let (from, to) = (grips[1].2, at(&app, [1.0, 2.8]));
            let mut state = Default::default();
            let mut send = |event: mouse::Event, at: iced::Point| layer.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(at));
            assert!(send(mouse::Event::ButtonPressed(mouse::Button::Left), from).is_some());
            for share in [0.3, 0.6, 1.0] {
                let position = iced::Point::new(from.x + (to.x - from.x) * share + 4.0, from.y + (to.y - from.y) * share);
                let moved = send(mouse::Event::CursorMoved { position }, position).expect("it follows").into_inner().0;
                assert!(moved.is_none(), "no step while it is dragged");
            }
            send(mouse::Event::ButtonReleased(mouse::Button::Left), to).expect("the drag is put down").into_inner().0.expect("a message")
        };
        let _ = app.update(message);
        let after = run(&app, 0);
        assert_eq!(after.ends[0], [1.0, 0.0]);
        assert!(after.ends[1][0] == 1.0 && (after.ends[1][1] - 2.8).abs() < 0.03, "along the line: {after:?}");
        assert_eq!(app.modeller.model.grids(), lines, "the model keeps its length");
        let _ = app.update(Message::Undo);
        assert_eq!(run(&app, 0), before, "one step back");
        assert_eq!(app.modeller.history.can_undo(), false, "and no more than one");
        let _ = app.update(Message::Redo);
        assert_eq!(run(&app, 0), after);
        let _ = app.update(Message::Undo);
    }
}

#[test]
fn the_bubble_of_a_grid_line_goes_to_the_side_chosen_on_one_view() {
    let (mut app, plan) = short_grids();
    let heads = |app: &App| crate::signs::runs(&app.document, &plan, &app.view_datums(&plan)).into_iter().map(|r| r.heads).collect::<Vec<_>>();
    app.pick_grid(Some(0));
    for (chosen, before) in [([false, true], [true, false]), ([true, true], [true, false])] {
        let _ = app.update(Message::GridRunHeads(chosen));
        assert_eq!(heads(&app), [chosen, [true, false]], "the other line keeps its own");
        let _ = app.update(Message::Undo);
        assert_eq!(heads(&app)[0], before);
        assert!(!app.modeller.history.can_undo());
    }
    // a locked line keeps its ends, and what is changed is kept in the file
    let _ = app.update(Message::GridRunHeads([false, true]));
    assert_eq!(crate::signs::runs(&round_trip(&app).document, &plan, &app.view_datums(&plan))[0].heads, [false, true]);
    let _ = app.update(Message::GridLock);
    app.pick_grid(Some(0));
    let layer = app.marks_layer(app.theme.palette(), English).unwrap();
    assert!(layer.run_grips(&layer.screen(openaec_ui::iced::Rectangle::new(openaec_ui::iced::Point::ORIGIN, openaec_ui::iced::Size::new(1000.0, 800.0)))).is_empty());
}

/// A plan with one sign of each kind, a region filled, a dimension and a crop, away from the
/// walls; and where on it each sign is clicked.
fn drawn_plan() -> (App, std::sync::Arc<str>, Vec<[f64; 2]>) {
    use serde_json::json;
    let mut app = two_walls();
    app.viewport_size = (1000.0, 800.0);
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    let signs = [
        (json!({"kind": "line", "points": [[0.0, -1.0], [2.0, -1.0]]}), [1.0, -1.0]),
        (json!({"kind": "dots", "points": [[3.0, -1.0], [3.5, -1.0]], "size": 2.0}), [3.5, -1.0]),
        (json!({"kind": "leader", "text": "bars", "at": [0.0, -2.0], "size": 4.0, "lines": [[[1.0, -2.0], [2.0, -2.0]]]}), [1.4, -2.0]),
        (json!({"kind": "leader", "text": "loose", "at": [3.0, -2.0], "size": 4.0}), [3.1, -1.95]),
        (json!({"kind": "net", "at": [0.5, -4.0], "text": "8-150"}), [1.3, -4.0]),
        (json!({"kind": "slab", "at": [3.0, -4.0], "text": ["250", "0"]}), [3.0, -4.0]),
        (json!({"kind": "section", "at": [5.0, -4.0], "looks": [0.0, 1.0]}), [5.0, -3.95]),
        (json!({"kind": "callout", "from": [5.5, -3.0], "to": [6.5, -2.0]}), [6.0, -3.0]),
        (json!({"kind": "level", "at": [4.5, -1.0]}), [4.9, -1.0]),
        (json!({"kind": "area", "points": [[7.0, -4.0], [8.0, -4.0], [8.0, -3.0], [7.0, -3.0]]}), [7.5, -3.5]),
    ];
    let all: Vec<_> = signs.iter().map(|(s, _)| s.clone()).collect();
    assert!(app.document.set_view_presentation(&plan, json!({ "signs": all })));
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    if let Some((_, to, _)) = app.anim.take() {
        app.camera = to;
    }
    // all of the drawing in the window
    app.camera.target = glam::Vec3::new(4.0, 1.0, app.camera.target.z);
    app.camera.distance = 9.0 / (app.camera.fov_y * 0.5).tan();
    app.settle_modelled();
    (app, plan.as_str().into(), signs.iter().map(|(_, at)| *at).collect())
}

fn mouse_bounds() -> openaec_ui::iced::Rectangle {
    openaec_ui::iced::Rectangle::new(openaec_ui::iced::Point::ORIGIN, openaec_ui::iced::Size::new(1000.0, 800.0))
}

fn drawing_px(app: &App, q: [f64; 2]) -> openaec_ui::iced::Point {
    let marks = app.marks_layer(app.theme.palette(), English).unwrap();
    marks.px(&marks.screen(mouse_bounds()), q).unwrap()
}

/// What the layer of marks does with the mouse or a key: the message of it is handled.
fn on_marks(app: &mut App, state: &mut crate::app::marks::MarksState, event: openaec_ui::iced::Event, at: openaec_ui::iced::Point) -> Option<Message> {
    use iced::widget::canvas::Program;
    use openaec_ui::iced;
    let layer = app.marks_layer(app.theme.palette(), English).unwrap();
    let message = layer.update(state, &event, mouse_bounds(), iced::mouse::Cursor::Available(at)).and_then(|a| a.into_inner().0);
    if let Some(m) = &message {
        let _ = app.update(m.clone());
    }
    message
}

/// A press at `from`, the pointer to `to` in a few moves, and the button let go.
fn drag_on_drawing(app: &mut App, state: &mut crate::app::marks::MarksState, from: [f64; 2], to: [f64; 2]) {
    use openaec_ui::iced::{mouse, Event, Point};
    let (a, b) = (drawing_px(app, from), drawing_px(app, to));
    on_marks(app, state, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)), a);
    for t in [0.3, 0.7, 1.0] {
        let position = Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        on_marks(app, state, Event::Mouse(mouse::Event::CursorMoved { position }), position);
    }
    on_marks(app, state, Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)), b);
}

#[test]
fn every_sign_on_a_drawing_is_picked_dragged_removed_and_taken_back() {
    use crate::app::marks::{MarkPick, MarksState};
    let (mut app, plan, at) = drawn_plan();
    let before = app.document.view_signs(&plan).to_vec();
    for (k, q) in at.into_iter().enumerate() {
        let mut state = MarksState::default();
        let kind = before[k]["kind"].clone();
        let p = drawing_px(&app, q);
        app.click_marks(&[(p.x, p.y)]);
        assert_eq!(app.mark_pick, Some(MarkPick::Sign(k)), "{kind}");
        assert!(app.view_mark_properties(app.theme.palette(), English).is_some());
        // dragged: that sign alone, in one step
        drag_on_drawing(&mut app, &mut state, q, [q[0] + 0.5, q[1] + 0.3]);
        let now = app.document.view_signs(&plan).to_vec();
        assert!((0..now.len()).all(|i| (now[i] != before[i]) == (i == k)), "{kind} moved: {now:?}");
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_signs(&plan), before, "{kind}");
        assert!(!app.modeller.history.can_undo(), "{kind}: one step");
        // removed
        let _ = app.update(Message::PickMark(Some(MarkPick::Sign(k))));
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.document.view_signs(&plan).len(), before.len() - 1, "{kind}");
        assert_eq!(app.mark_pick, None);
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_signs(&plan), before, "{kind}");
    }
}

#[test]
fn a_point_of_a_sign_is_dragged_and_its_words_are_typed_in_one_step() {
    use crate::app::marks::{MarkPick, MarksState};
    use crate::signs::edit::Field;
    let (mut app, plan, _) = drawn_plan();
    let before = app.document.view_signs(&plan).to_vec();
    let _ = app.update(Message::PickMark(Some(MarkPick::Sign(2))));
    drag_on_drawing(&mut app, &mut MarksState::default(), [2.0, -2.0], [2.5, -2.5]);
    let tip = app.document.view_signs(&plan)[2]["lines"][0].clone();
    assert_eq!(tip[0], before[2]["lines"][0][0], "the other end stays");
    assert!((tip[1][0].as_f64().unwrap() - 2.5).abs() < 0.02 && (tip[1][1].as_f64().unwrap() + 2.5).abs() < 0.02, "{tip}");
    let _ = app.update(Message::Undo);
    // typed a letter at a time
    let _ = app.update(Message::PickMark(Some(MarkPick::Sign(2))));
    for typed in ["bars ", "bars 8", "bars 8-", "bars 8-1"] {
        let _ = app.update(Message::TypeMark(Field::Text(0), typed.into()));
    }
    assert_eq!(app.document.view_signs(&plan)[2]["text"], "bars 8-1");
    // a size that says nothing yet leaves the sign as it is
    let _ = app.update(Message::TypeMark(Field::Size, "".into()));
    assert_eq!(app.document.view_signs(&plan)[2]["size"], 4.0);
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.view_signs(&plan), before);
    assert!(!app.modeller.history.can_undo(), "one step");
}

#[test]
fn tab_goes_on_to_what_lies_under_the_mark_picked() {
    use crate::app::marks::{MarkPick, MarksState};
    use openaec_ui::iced::{keyboard, mouse, Event};
    let (mut app, plan, _) = drawn_plan();
    // a line over a wall, and a region filled under both
    let wall = app.modeller.model.iter().next().unwrap().id;
    let signs = serde_json::json!({"signs": [{"kind": "line", "points": [[2.0, -1.0], [2.0, 1.0]]}, {"kind": "line", "points": [[1.9, -1.0], [2.1, 1.0]]}]});
    assert!(app.document.set_view_presentation(&plan, signs));
    let mut state = MarksState::default();
    let p = drawing_px(&app, [2.0, 0.0]);
    let tab = || Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(keyboard::key::Named::Tab),
        modified_key: keyboard::Key::Named(keyboard::key::Named::Tab),
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Tab),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    });
    on_marks(&mut app, &mut state, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)), p);
    let first = app.mark_pick.expect("the line on top");
    on_marks(&mut app, &mut state, tab(), p).expect("the next");
    let second = app.mark_pick.expect("the line under it");
    assert!(first != second && matches!((first, second), (MarkPick::Sign(_), MarkPick::Sign(_))), "{first:?} {second:?}");
    on_marks(&mut app, &mut state, tab(), p).expect("the model");
    assert_eq!((app.mark_pick, app.selected_modelled()), (None, vec![wall]));
    on_marks(&mut app, &mut state, tab(), p).expect("round again");
    assert_eq!((app.mark_pick, app.selected_modelled().len()), (Some(first), 0));
    // something else picked since: Tab is what it was
    let _ = app.update(Message::PickMark(None));
    assert!(on_marks(&mut app, &mut state, tab(), p).is_none());
}

#[test]
fn the_crop_a_dimension_and_a_line_of_a_drawing_are_picked_and_dragged_in_one_step() {
    use crate::app::marks::{MarkPick, MarksState};
    let (mut app, plan, _) = drawn_plan();
    let mut state = MarksState::default();
    let crop = ([-1.0, -5.0], [9.0, 7.0]);
    assert!(app.document.set_crop(&plan, Some(crop)));
    app.settle_modelled();
    // its edge picks the crop; dragged from there that side goes along
    let p = drawing_px(&app, [9.0, 3.0]);
    app.click_marks(&[(p.x, p.y)]);
    assert_eq!(app.mark_pick, Some(MarkPick::Crop));
    drag_on_drawing(&mut app, &mut state, [9.0, 3.0], [8.5, 3.0]);
    assert!((app.shown_crop().unwrap().1[0] - 8.5).abs() < 0.03, "{:?}", app.shown_crop());
    let side = app.shown_crop().unwrap().1[0];
    drag_on_drawing(&mut app, &mut state, [side, 3.0], [8.2, 3.0]);
    let _ = app.update(Message::Undo);
    assert!((app.shown_crop().unwrap().1[0] - 8.5).abs() < 0.03, "each drag is a step");
    let _ = app.update(Message::Undo);
    assert_eq!(app.shown_crop(), Some(crop));
    assert!(!app.modeller.history.can_undo());
    let _ = app.update(Message::DeletePicked);
    assert_eq!(app.shown_crop(), None, "Delete shows all");
    let _ = app.update(Message::Undo);
    assert_eq!(app.shown_crop(), Some(crop));
    // a dimension, picked by its witness line and dragged off
    assert!(app.document.add_dimension(&plan, [0.0, 6.0], [4.0, 6.0]));
    app.settle_modelled();
    let _ = app.update(Message::PickMark(Some(MarkPick::Dimension(0))));
    let kept = app.document.view_marks(&plan).unwrap().0[0].clone();
    let marks = app.marks_layer(app.theme.palette(), English).unwrap();
    let screen = marks.screen(mouse_bounds());
    let (a, b) = marks.dimension_line(&screen, 0).unwrap();
    let middle = marks.at(&screen, openaec_ui::iced::Point::new(a.x * 0.8 + b.x * 0.2, a.y * 0.8 + b.y * 0.2)).unwrap();
    drag_on_drawing(&mut app, &mut state, middle, [middle[0], middle[1] - 0.5]);
    assert_ne!(app.document.view_marks(&plan).unwrap().0[0], kept);
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.view_marks(&plan).unwrap().0[0], kept);
    // a line drawn on the view, by one of its ends
    app.document.add_view_lines(&plan, &[[[0.0, 5.0], [2.0, 5.0]]]);
    app.settle_modelled();
    let _ = app.update(Message::PickMark(Some(MarkPick::Line(0))));
    drag_on_drawing(&mut app, &mut state, [2.0, 5.0], [3.0, 5.5]);
    let line = app.document.view_lines(&plan)[0];
    assert!(line[0] == [0.0, 5.0] && (line[1][0] - 3.0).abs() < 0.03 && (line[1][1] - 5.5).abs() < 0.03, "{line:?}");
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.view_lines(&plan)[0], [[0.0, 5.0], [2.0, 5.0]]);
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
fn a_dormer_goes_on_a_sloping_roof_as_a_group_in_one_step() {
    use crate::app::kinds::modeller::dormers::{DormerField, DormerMessage};
    use bim_core::{PlanarDef, PlanarForm, Shape, SlabRole, Slope};
    use glam::DVec2;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let outline = vec![DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(10.0, 5.0), DVec2::new(0.0, 5.0)];
    let form = PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: SlabRole::Roof, slope: Some(Slope { edge: 0, angle: 0.8 }) };
    let roof = app.add_element("Roof", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(roof);
    let volume = |app: &App| app.modeller.model.evaluate(roof).unwrap()[0].solid.volume();
    let whole = volume(&app);
    let _ = app.update(Message::Dormer(DormerMessage::Typed(DormerField::Width, "2,4".into())));
    let _ = app.update(Message::Dormer(DormerMessage::Place));
    assert_eq!(app.modeller.dormer_size.0, 2.4);
    click(&mut app, 5.0, 1.0);
    app.keep_model_history();
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let groups = app.modeller.model.groups();
    assert_eq!((groups.len(), groups[0].members.len()), (1, 4), "a front, two sides and a roof");
    for id in groups[0].members.clone() {
        assert!(app.modeller.model.evaluate(id).unwrap().iter().all(|p| p.solid.volume() > 0.0));
    }
    assert!(volume(&app) < whole - 0.1, "the roof is open under it");
    let _ = app.update(Message::Undo);
    assert_eq!((app.modeller.model.groups().len(), app.modeller.model.iter().count()), (0, 1));
    assert!((volume(&app) - whole).abs() < 1e-9);
}

#[test]
fn a_wall_kept_flush_follows_the_other_one_and_is_let_go() {
    use bim_core::{PlanarDef, PlanarForm, Shape};
    let mut app = two_walls();
    // the second in line with the first, further on
    app.transform_elements(&[WALLS[1]], &suite_modeller::transform::Map::Shift(DVec3::new(6.0, -2.0, 0.0)), false);
    app.keep_model_history();
    app.select_modelled_all(&WALLS);
    let _ = app.update(Message::TieSelected);
    assert_eq!(app.modeller.model.get(WALLS[1]).unwrap().ties.len(), 1, "one way: across the walls");
    app.select_modelled_all(&[WALLS[1], WALLS[0]]);
    assert!(app.tie_wanted().is_none(), "the first would follow what follows it");
    let across = |app: &App, k: usize| {
        let e = app.modeller.model.get(WALLS[k]).unwrap();
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, .. }, .. }) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
        start.to_array().map(|v| (v * 1000.0).round())
    };
    app.transform_elements(&[WALLS[0]], &suite_modeller::transform::Map::Shift(DVec3::new(1.0, 0.5, 0.0)), false);
    app.keep_ties();
    app.keep_model_history();
    assert_eq!((across(&app, 0), across(&app, 1)), ([1000.0, 500.0], [6000.0, 500.0]));
    let _ = app.update(Message::Undo);
    assert_eq!((across(&app, 0), across(&app, 1)), ([0.0, 0.0], [6000.0, 0.0]), "both in one step");
    app.select_modelled(WALLS[1]);
    let _ = app.update(Message::Untie(WALLS[0]));
    app.transform_elements(&[WALLS[0]], &suite_modeller::transform::Map::Shift(DVec3::new(0.0, 0.5, 0.0)), false);
    app.keep_ties();
    assert_eq!(across(&app, 1), [6000.0, 0.0]);
}

#[test]
fn a_side_of_a_wall_shows_in_the_colour_of_its_finish_and_undo_takes_it_off() {
    use bim_core::paint::Side;
    let mut app = two_walls();
    app.keep_model_history();
    app.select_modelled(WALLS[0]);
    let first = &app.library.materials[0];
    let bare = |app: &App| app.modeller.model.get(WALLS[0]).unwrap().paint.is_empty();
    // a colour no layer of the wall has
    let (key, colour) = (first.key.clone(), [1, 2, 3]);
    app.library.materials[0].colour = colour;
    let _ = app.update(Message::PaintSide(Side::Outside, Some(key.clone())));
    assert!(!bare(&app));
    let coloured = |app: &App| app.model.as_ref().unwrap().layers.iter().filter_map(|l| l.colors.as_ref()).flatten().filter(|c| c[..3] == colour[..]).count();
    assert!(coloured(&app) >= 4, "a face of four corners at least");
    let _ = app.update(Message::PaintSide(Side::Top, Some(key)));
    assert_eq!(app.modeller.model.get(WALLS[0]).unwrap().paint.len(), 1, "a wall has no such side");
    let _ = app.update(Message::Undo);
    assert!(bare(&app));
}

#[test]
fn a_mass_becomes_floors_walls_and_a_roof_in_one_step() {
    use crate::app::kinds::modeller::massing::{MassMessage, MassPart};
    use bim_core::{LinearDef, PlanarDef, PlanarForm, Shape, SlabRole};
    use glam::DVec2;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let outer = vec![DVec2::new(-5.0, -3.0), DVec2::new(5.0, -3.0), DVec2::new(5.0, 3.0), DVec2::new(-5.0, 3.0)];
    let profile = bim_core::profile::ProfileDef::Polygon { outer, holes: Vec::new() };
    let base = app.document.levels().iter().map(|l| l.elevation).fold(f64::INFINITY, f64::min).min(0.0);
    let body = |top: f64| Shape::Linear(LinearDef { start: DVec3::new(20.0, 20.0, base), end: DVec3::new(20.0, 20.0, base + top), profile: profile.clone(), roll: 0.0, role: Default::default() });
    let mass = app.add_element("Free body", None, body(2.5)).unwrap();
    app.keep_model_history();
    app.select_modelled(mass);
    assert!(app.mass_rows(app.modeller.model.get(mass).unwrap(), app.theme.palette(), English).is_some());
    let count = app.modeller.model.iter().count();
    let _ = app.update(Message::Massing(MassMessage::Part(MassPart::Keep, false)));
    let _ = app.update(Message::Massing(MassMessage::Make));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    assert!(app.modeller.model.get(mass).is_none(), "the body made way");
    assert_eq!(app.modeller.model.iter().count(), count - 1 + 6);
    let slabs: Vec<SlabRole> = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, .. }, build_up: Some(_), .. }) => Some(*role), _ => None }).collect();
    assert!(slabs.contains(&SlabRole::Floor) && slabs.contains(&SlabRole::Roof), "each of a type of the library: {slabs:?}");
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.get(mass).is_some());
    assert_eq!(app.modeller.model.iter().count(), count);
    // a beam or a small part is no mass
    let small = app.add_element("Free body", None, body(0.5)).unwrap();
    assert!(app.mass_rows(app.modeller.model.get(small).unwrap(), app.theme.palette(), English).is_none());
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

/// Every corner of what the kernel makes of `ids`, in the project.
fn corners(app: &App, ids: &[ElementId]) -> Vec<DVec3> {
    let model = &app.modeller.model;
    ids.iter().flat_map(|id| model.evaluate(*id).unwrap()).flat_map(|part| {
        let origin = model.grid.origin(part.tile);
        part.solid.positions.into_iter().map(move |p| p + origin)
    }).collect()
}

fn alike(a: &[DVec3], b: &[DVec3]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.distance(*b) < 1e-6)
}

fn turn_group(app: &mut App, axis: &str, degrees: f64) {
    crate::remote::groups::groups(app, &serde_json::json!({ "action": "turn", "group": 1, "axis": axis, "degrees": degrees })).unwrap();
    let picked = app.selected_modelled();
    assert!(WALLS.iter().all(|w| picked.contains(w)), "still picked: {picked:?}");
    app.keep_model_history();
}

#[test]
fn a_group_turns_about_x_and_y_by_the_rings() {
    use crate::app::kinds::modeller::gizmo::Part;
    for (k, u, v) in [(0, DVec3::Y, DVec3::Z), (1, DVec3::Z, DVec3::X)] {
        let mut app = grouped();
        // (from above the rings about x and y are seen as lines)
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Iso);
        let before = corners(&app, &WALLS);
        let middle = app.gizmo_at().expect("a gizmo");
        assert_eq!(app.gizmo_overlay(iced::Color::BLACK).unwrap().rings, [true; 3]);
        let _ = app.update(Message::Gizmo(GizmoEvent::Press(Part::Ring(k))));
        for at in [middle + u, middle + v] {
            let (x, y) = app.on_screen(at, 1000.0, 800.0).unwrap();
            let _ = app.update(Message::Gizmo(GizmoEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
        }
        let _ = app.update(Message::Gizmo(GizmoEvent::Release));
        let turned = corners(&app, &WALLS);
        let quarter = glam::DQuat::from_axis_angle([DVec3::X, DVec3::Y][k], std::f64::consts::FRAC_PI_2);
        let expected: Vec<DVec3> = before.iter().map(|p| middle + quarter * (*p - middle)).collect();
        assert!(turned.iter().zip(&expected).all(|(a, b)| a.distance(*b) < 1e-3), "about axis {k}: {:?} {:?}", turned[0], expected[0]);
        // the group stands elsewhere now: a move and a turn about z bring it along as it lies
        app.transform_elements(&WALLS, &suite_modeller::transform::Map::Shift(DVec3::new(1.0, 2.0, 3.0)), false);
        app.keep_model_history();
        let shifted: Vec<DVec3> = turned.iter().map(|p| *p + DVec3::new(1.0, 2.0, 3.0)).collect();
        assert!(alike(&corners(&app, &WALLS), &shifted));
        app.transform_elements(&WALLS, &suite_modeller::transform::Map::turn(DVec3::Z, DVec3::ZERO, 0.5), false);
        app.keep_model_history();
        let round: Vec<DVec3> = shifted.iter().map(|p| glam::DQuat::from_rotation_z(0.5) * *p).collect();
        assert!(alike(&corners(&app, &WALLS), &round));
        for _ in 0..3 {
            let _ = app.update(Message::Undo);
        }
        assert_eq!(corners(&app, &WALLS), before, "each one step back");
    }
}

#[test]
fn a_tilted_group_is_kept_in_the_file_copied_and_brought_back_upright() {
    let mut app = grouped();
    let before = corners(&app, &WALLS);
    turn_group(&mut app, "x", 90.0);
    let tilted = corners(&app, &WALLS);
    let mut back = round_trip(&app);
    back.modeller.in_modeller = true;
    assert!(alike(&corners(&back, &WALLS), &tilted), "as saved");
    let by = DVec3::new(10.0, 0.0, 0.0);
    let copies = app.transform_elements(&WALLS, &suite_modeller::transform::Map::Shift(by), true);
    assert!(alike(&corners(&app, &copies), &tilted.iter().map(|p| *p + by).collect::<Vec<_>>()));
    turn_group(&mut app, "x", -90.0);
    assert!(alike(&corners(&app, &WALLS), &before), "back upright");
    assert!(WALLS.iter().all(|id| app.modeller.model.get(*id).unwrap().tilt.is_none()));
}

#[test]
fn what_is_joined_and_cast_in_tilts_along() {
    let mut app = grouped();
    let door = {
        let shape = bim_core::Shape::Point(bim_core::PointDef { at: DVec3::new(2.0, 0.0, 0.0), rotation: 0.0, size: DVec3::new(0.9, 0.1, 2.1), opening: Some(bim_core::OpeningKind::Door), mirrored: false, role: Default::default() });
        app.add_element("Door", None, shape).unwrap()
    };
    app.keep_model_history();
    let volume = |app: &App| app.modeller.model.evaluate(WALLS[0]).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let with_hole = volume(&app);
    turn_group(&mut app, "y", 30.0);
    assert!((volume(&app) - with_hole).abs() < 1e-9, "the hole stays in the wall");
    let model = &app.modeller.model;
    assert_eq!(model.get(door).unwrap().tilt, model.get(WALLS[0]).unwrap().tilt, "the door went with its wall");
    // a column among walls is tilted with them, by itself it runs another way
    let id = column(&mut app);
    app.transform_elements(&[id], &suite_modeller::transform::Map::turn(DVec3::X, DVec3::ZERO, 0.4), false);
    assert!(app.modeller.model.get(id).unwrap().tilt.is_none());
    app.transform_elements(&[id, WALLS[1]], &suite_modeller::transform::Map::turn(DVec3::X, DVec3::ZERO, 0.4), false);
    assert!(app.modeller.model.get(id).unwrap().tilt.is_some());
}

#[test]
fn the_parts_of_the_gizmo_are_switched() {
    use crate::app::kinds::modeller::gizmo::GizmoSwitch;
    let mut app = grouped();
    let size = iced::Size::new(1000.0, 800.0);
    let _ = app.update(Message::ToggleGizmo(GizmoSwitch::Ring(0)));
    let _ = app.update(Message::ToggleGizmo(GizmoSwitch::Arrows));
    let shown = app.gizmo_overlay(iced::Color::BLACK).unwrap();
    assert_eq!((shown.rings, shown.square), ([false, true, true], true));
    assert!(shown.ring(size, 0).is_empty() && !shown.ring(size, 2).is_empty());
    assert!(shown.tips(size).unwrap().1.iter().all(Option::is_none));
    // set for the program: another project has it too
    assert_eq!(app.new_project().gizmo_parts, app.gizmo_parts);
    let _ = app.update(Message::ToggleGizmo(GizmoSwitch::Shown));
    assert!(app.gizmo_overlay(iced::Color::BLACK).is_none());
}

#[test]
fn the_origin_of_a_group_is_moved_and_goes_along() {
    use crate::app::kinds::modeller::explorer::{ExplorerMessage, GroupMessage};
    use crate::app::kinds::modeller::gizmo::Part;
    let mut app = grouped();
    let before = corners(&app, &WALLS);
    let middle = app.gizmo_at().unwrap();
    let start = |app: &mut App| { let _ = app.update(Message::Explorer(ExplorerMessage::Group(GroupMessage::MoveOrigin(1)))); };
    // a click on a corner of the group
    start(&mut app);
    let corner = *before.iter().max_by(|a, b| a.z.total_cmp(&b.z)).unwrap();
    let (x, y) = app.on_screen(corner, 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
    let origin = |app: &App| app.modeller.model.group(1).unwrap().origin;
    let set = origin(&app).expect("an origin");
    assert!(before.iter().any(|p| p.distance(set) < 1e-4), "on a corner: {set}");
    assert_eq!(app.gizmo_at(), Some(set));
    assert_eq!(corners(&app, &WALLS), before, "the group stays");
    let _ = app.update(Message::Undo);
    assert_eq!(origin(&app), None, "one step back");
    let _ = app.update(Message::Redo);
    // an arrow takes it along its axis
    app.select_modelled_group(&WALLS);
    start(&mut app);
    let _ = app.update(Message::Gizmo(GizmoEvent::Press(Part::Arrow(0))));
    for at in [set, set + DVec3::X] {
        let (x, y) = app.on_screen(at, 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Gizmo(GizmoEvent::Drag { x, y, width: 1000.0, height: 800.0 }));
    }
    let _ = app.update(Message::Gizmo(GizmoEvent::Release));
    let along = origin(&app).unwrap();
    assert!((along - set - DVec3::X).length() < 0.02, "{along} {set}");
    assert_eq!(corners(&app, &WALLS), before);
    // the group moved takes it along, turned it stands still; a copy has its own; it is saved
    app.transform_elements(&WALLS, &suite_modeller::transform::Map::Shift(DVec3::Y), false);
    assert!(origin(&app).unwrap().distance(along + DVec3::Y) < 1e-9);
    turn_group(&mut app, "x", 90.0);
    assert!(origin(&app).unwrap().distance(along + DVec3::Y) < 1e-9);
    assert_eq!(round_trip(&app).modeller.model.group(1).unwrap().origin, origin(&app));
    app.transform_elements(&WALLS, &suite_modeller::transform::Map::Shift(DVec3::Z), true);
    assert!(app.modeller.model.groups()[1].origin.unwrap().distance(along + DVec3::Y + DVec3::Z) < 1e-9);
    let _ = app.update(Message::Explorer(ExplorerMessage::Group(GroupMessage::ResetOrigin(1))));
    assert_eq!(origin(&app), None);
    let _ = middle;
}

/// A click at `q` of the drawing with the layer of marks.
fn click_drawing(app: &mut App, state: &mut crate::app::marks::MarksState, q: [f64; 2]) {
    use openaec_ui::iced::{mouse, Event};
    let position = drawing_px(app, q);
    on_marks(app, state, Event::Mouse(mouse::Event::CursorMoved { position }), position);
    on_marks(app, state, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)), position);
    on_marks(app, state, Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)), position);
}

#[test]
fn every_sign_is_placed_with_its_tool_in_one_step() {
    use crate::app::marks::{DrawKind, MarksState};
    use crate::signs::place::SignKind;
    use openaec_ui::iced::{keyboard, Event};
    let (mut app, plan, _) = drawn_plan();
    let before = app.document.view_signs(&plan).to_vec();
    let kinds = ["leader", "net", "slab", "section", "callout", "level", "dots", "line", "line", "area", "cloud", "angle", "radius", "arc-length", "coordinate", "slope", "repeat"];
    for (tool, kind) in SignKind::ALL.into_iter().zip(kinds) {
        let mut state = MarksState::default();
        let _ = app.update(Message::DrawTool(Some(DrawKind::Sign(tool))));
        assert!(app.view_mark_properties(app.theme.palette(), English).is_some(), "{tool:?}");
        for q in [[1.0, -2.6], [2.2, -3.4], [3.1, -2.7], [2.6, -2.2]] {
            click_drawing(&mut app, &mut state, q);
            if app.document.view_signs(&plan).len() > before.len() {
                break;
            }
        }
        // what goes on until it is ended ends with Enter
        if app.document.view_signs(&plan).len() == before.len() {
            let named = keyboard::Key::Named(keyboard::key::Named::Enter);
            let enter = Event::Keyboard(keyboard::Event::KeyPressed { key: named.clone(), modified_key: named, physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Enter), location: keyboard::Location::Standard, modifiers: keyboard::Modifiers::empty(), text: None, repeat: false });
            let at = drawing_px(&app, [3.1, -2.7]);
            on_marks(&mut app, &mut state, enter, at);
        }
        let now = app.document.view_signs(&plan).to_vec();
        assert_eq!(now.len(), before.len() + 1, "{tool:?}");
        assert_eq!(now.last().unwrap()["kind"], kind, "{tool:?}");
        assert!(!crate::signs::edit::one(&app.document, now.last().unwrap(), 100.0).is_empty(), "{tool:?} is drawn");
        let _ = app.update(Message::DrawTool(None));
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_signs(&plan), before, "{tool:?}");
        assert!(!app.modeller.history.can_undo(), "{tool:?}: one step");
    }
}

#[test]
fn what_is_set_for_a_sign_s_tool_holds_for_the_next_it_places() {
    use crate::app::marks::{DrawKind, MarkPick, MarksState};
    use crate::signs::edit::Field;
    use crate::signs::place::SignKind;
    let (mut app, plan, at) = drawn_plan();
    let n = app.document.view_signs(&plan).len();
    let _ = app.update(Message::DrawTool(Some(DrawKind::Sign(SignKind::Slab))));
    for (field, typed) in [(Field::Text(0), "140"), (Field::Text(1), "-2450")] {
        let _ = app.update(Message::TypeMark(field, typed.into()));
    }
    assert!(!app.modeller.history.can_undo(), "setting a tool is no step");
    click_drawing(&mut app, &mut MarksState::default(), [2.0, -3.0]);
    assert_eq!(app.document.view_signs(&plan)[n]["text"], serde_json::json!(["140", "-2450"]));
    // a detail made of a frame is a view of what that stands round, and the frame knows it
    let _ = app.update(Message::DrawTool(None));
    let callout = at.iter().position(|q| *q == [6.0, -3.0]).unwrap();
    let _ = app.update(Message::PickMark(Some(MarkPick::Sign(callout))));
    let plans = app.document.plans().len();
    let _ = app.update(Message::MakeDetail);
    assert_eq!(app.document.plans().len(), plans + 1);
    let detail = app.document.plans().last().unwrap().clone();
    assert_eq!((detail.crop, detail.scale), (Some(([5.5, -3.0], [6.5, -2.0])), 20.0));
    assert_eq!(app.document.view_signs(&plan)[callout]["view"], detail.path.as_str());
    assert!(app.document.view_signs(&detail.path).is_empty());
    let _ = app.update(Message::Undo);
    assert!(app.document.view_signs(&plan)[callout]["view"].is_null());
}

#[test]
fn a_detail_frame_drawn_with_its_tool_makes_its_detail_at_once_in_one_step() {
    use crate::app::marks::DrawKind;
    use crate::signs::place::SignKind;
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).expect("a floor plan");
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    app.keep_model_history();
    let (plans, signs) = (app.document.plans().len(), app.document.view_signs(&plan).len());
    let _ = app.update(Message::DrawTool(Some(DrawKind::Sign(SignKind::Callout))));
    let _ = app.update(Message::AddSign(plan.as_str().into(), SignKind::Callout, vec![[1.0, 1.0], [3.0, 2.5]]));
    assert_eq!((app.document.plans().len(), app.document.view_signs(&plan).len()), (plans + 1, signs + 1));
    let detail = app.document.plans().last().unwrap().clone();
    assert_eq!((detail.crop, detail.scale), (Some(([1.0, 1.0], [3.0, 2.5])), 20.0));
    let sign = app.document.view_signs(&plan)[signs].clone();
    assert_eq!(sign["view"], detail.path.as_str());
    assert_eq!(app.shown_view(), Some(plan.as_str()), "the plan it was drawn on stays");
    // the detail's own crop changed: the frame on the plan stands round that
    assert!(app.document.set_crop(&detail.path, Some(([1.0, 1.0], [4.0, 3.0]))));
    assert_eq!(crate::signs::edit::frame(&app.document.view_signs(&plan)[signs]), Some(([1.0, 1.0], [4.0, 3.0])));
    // (that is no message: the step before it is what is taken back)
    assert!(app.document.set_crop(&detail.path, Some(([1.0, 1.0], [3.0, 2.5]))));
    // one step back: neither the frame nor its detail
    let _ = app.update(Message::Undo);
    assert_eq!((app.document.plans().len(), app.document.view_signs(&plan).len()), (plans, signs));
}

#[test]
fn a_view_is_given_a_look_of_its_own_a_step_at_a_time() {
    use crate::drawing::view_look::Field;
    let (mut app, plan, _) = drawn_plan();
    let look = |app: &App| app.document.view_presentation(&plan).clone();
    let first = look(&app);
    for typed in ["0", "0.", "0.3", "0.35"] {
        let _ = app.update(Message::ViewLook(plan.clone(), Field::Cut, typed.into()));
    }
    assert_eq!(look(&app)["drawingStyle"]["cut_mm"], 0.35);
    let _ = app.update(Message::ViewLook(plan.clone(), Field::Caption, "on".into()));
    let _ = app.update(Message::ViewLook(plan.clone(), Field::CaptionText, "Bovenaanzicht".into()));
    assert_eq!((&look(&app)["caption"]["text"], &look(&app)["sheet_caption"]), (&serde_json::json!("Bovenaanzicht"), &serde_json::json!(false)));
    let _ = app.look_rows(&plan, app.theme.palette(), English);
    for _ in 0..3 {
        let _ = app.update(Message::Undo);
    }
    let plain = |mut v: serde_json::Value| { v.as_object_mut().unwrap().retain(|_, v| !v.is_null() && *v != serde_json::json!({})); v };
    assert_eq!(plain(look(&app)), plain(first));
    assert!(!app.modeller.history.can_undo(), "three steps");
}

#[test]
fn a_view_shows_as_much_of_an_element_as_it_says_over_its_template() {
    use crate::drawing::view_look::{ClassPart, Field};
    use crate::hatching::Whole;
    use bim_library::template::Detail;
    let (mut app, plan, _) = drawn_plan();
    let shows = |app: &mut App| {
        let job = app.cut_job(&plan).unwrap();
        let of: std::collections::BTreeSet<_> = job.looks.iter().flat_map(|l| l.values()).filter_map(|l| l.whole.map(|w| format!("{w:?}"))).collect();
        (job.whole, of.into_iter().collect::<Vec<_>>())
    };
    assert_eq!(shows(&mut app), (Whole::Parts, vec![]));
    assert!(app.set_view_template(&plan, Some("floor-plan-vo-200")));
    let detail = app.view_detail(&plan);
    assert_eq!((detail, shows(&mut app).0), (Some(Detail::Outline), Whole::Plain));
    let say = |app: &mut App, field: Field, text: &str| { let _ = app.update(Message::ViewLook(plan.clone(), field, text.into())); };
    say(&mut app, Field::Detail, "layers");
    say(&mut app, Field::Class("IfcWall".into(), ClassPart::Detail), "outline");
    let detail = app.template_detail(&plan);
    assert_eq!((detail, shows(&mut app)), (Some(Detail::Outline), (Whole::Parts, vec!["Plain".to_string()])));
    let _ = app.look_rows(&plan, app.theme.palette(), English);
    let _ = app.update(Message::Undo);
    assert_eq!(shows(&mut app), (Whole::Parts, vec![]), "the walls as the view again");
}

#[test]
fn a_view_draws_the_elements_of_one_class_its_own_way() {
    use crate::drawing::view_look::{ClassPart, Field};
    let (mut app, plan, _) = drawn_plan();
    app.cut_view(&plan);
    let wall = |part| Field::Class("IfcWall".into(), part);
    let looks = |app: &mut App| app.cut_job(&plan).unwrap().looks.map(|l| l.values().cloned().collect::<Vec<_>>()).unwrap_or_default();
    assert!(looks(&mut app).iter().all(|l| l.cut_line.width != Some(0.9)));
    // the class is picked in the pane, which then has its fields
    let _ = app.update(Message::ViewLookClass("IfcWall".into()));
    let _ = app.look_rows(&plan, app.theme.palette(), English);
    for (part, typed) in [(ClassPart::Cut, "0."), (ClassPart::Cut, "0.9"), (ClassPart::Colour, "#ff0000"), (ClassPart::Hatched, "off")] {
        let _ = app.update(Message::ViewLook(plan.clone(), wall(part), typed.into()));
    }
    let now = looks(&mut app);
    let walls = now.iter().filter(|l| l.cut_line.width == Some(0.9)).count();
    assert_eq!(walls, 2, "both walls: {now:?}");
    assert!(now.iter().filter(|l| l.cut_line.width == Some(0.9)).all(|l| l.color == Some([255, 0, 0]) && l.no_pattern));
    // each field is a step
    for _ in 0..3 {
        let _ = app.update(Message::Undo);
    }
    assert!(looks(&mut app).iter().all(|l| l.cut_line.width != Some(0.9) && !l.no_pattern));
}

#[test]
fn an_empty_view_and_the_lap_table_are_made_opened_and_placed_on_a_sheet() {
    let (mut app, _, _) = drawn_plan();
    let _ = app.update(Message::NewEmptyView("Legend", true));
    let path = app.document.plans().last().unwrap().path.clone();
    assert_eq!((app.shown_view(), app.document.view_scale(&path)), (Some(path.as_str()), Some(1.0)));
    assert!(app.document.view_signs(&path).len() > 100);
    let sheet = app.document.add_sheet("Sheet");
    let _ = app.update(Message::PlaceOnSheet(sheet.as_str().into(), path.as_str().into()));
    for (up, typed) in [(false, "105.5"), (true, "80")] {
        let _ = app.update(Message::PlacedTyped(sheet.as_str().into(), 0, up, typed.into()));
    }
    let at = app.document.sheet(&sheet).unwrap().views[0].at;
    assert!((at[0] - 0.1055).abs() < 1e-9 && (at[1] - 0.08).abs() < 1e-9, "{at:?}");
    // framed by another office the table is in the colours of that one
    let _ = app.update(Message::House(crate::app::house::HouseMessage::Frame("3bm".into())));
    let _ = app.update(Message::NewEmptyView("Legend of the frame", true));
    let path = app.document.plans().last().unwrap().path.clone();
    let [r, g, b] = app.house.framed().colour("primary").expect("a colour of the frame");
    assert_ne!(app.house.colour("primary"), Some([r, g, b]));
    assert_eq!(app.document.view_signs(&path)[0]["color"], serde_json::json!([r, g, b]));
}

#[test]
fn a_text_is_turned_along_what_it_is_about_as_one_step() {
    use crate::signs::edit::Field;
    let (mut app, plan, _) = drawn_plan();
    let _ = app.update(Message::AddNote(plan.clone(), [1.0, 1.0], "expansion joint".into()));
    let k = app.document.view_notes(&plan).unwrap().len() - 1;
    app.settle_modelled();
    let _ = app.update(Message::PickMark(Some(crate::app::marks::MarkPick::Note(k))));
    let note = |app: &App| app.document.view_notes(&plan).unwrap()[k].clone();
    for typed in ["-", "-7", "-76", "-76,5"] {
        let _ = app.update(Message::TypeMark(Field::Turn, typed.into()));
    }
    assert!((note(&app).angle.to_degrees() - 283.5).abs() < 1e-9 && note(&app).at == [1.0, 1.0], "{:?}", note(&app));
    let _ = app.update(Message::Undo);
    assert_eq!((note(&app).angle, &note(&app).text[..]), (0.0, "expansion joint"), "one step");
}

#[test]
fn a_figure_of_a_dimension_is_put_aside_as_one_step() {
    let (mut app, plan, _) = drawn_plan();
    assert!(app.document.add_dimension(&plan, [0.0, 0.0], [2.0, 0.0]));
    let k = app.document.view_marks(&plan).unwrap().0.len() - 1;
    let _ = app.update(Message::PickMark(Some(crate::app::marks::MarkPick::Dimension(k))));
    let shift = |app: &App| app.document.view_marks(&plan).unwrap().0[k].figure_shift(0);
    for typed in ["-", "-4", "-4.5"] {
        let _ = app.update(Message::FigureShift(plan.clone(), k, 0, typed.into()));
    }
    assert!((shift(&app) + 0.0045).abs() < 1e-9);
    let _ = app.update(Message::Undo);
    assert_eq!(shift(&app), 0.0, "one step");
}

#[test]
fn an_element_takes_properties_of_its_own_among_them_its_planning_and_its_costs() {
    let mut app = two_walls();
    let wall = WALLS[0];
    app.keep_model_history();
    app.select_modelled(wall);
    let facts = |app: &App| app.modeller.model.get(wall).unwrap().facts.clone();
    let _ = app.update(Message::Facts(FactChange::Planning));
    let _ = app.update(Message::Facts(FactChange::Planning));
    assert_eq!(facts(&app).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["PlannedStart", "PlannedFinish"], "once");
    // typed a letter at a time: one step
    for typed in ["2", "20", "202", "2027"] {
        let _ = app.update(Message::ElementField(ElementField::FactValue(0), typed.into()));
    }
    let _ = app.update(Message::Facts(FactChange::Add));
    let _ = app.update(Message::ElementField(ElementField::FactName(2), "Supplier".into()));
    let _ = app.update(Message::ElementField(ElementField::FactValue(2), "North".into()));
    // they are among what the element says, so in schedules, labels and files; an empty one is not
    let props = app.model.as_ref().unwrap().props.values().find(|json| json.contains("Supplier")).expect("told").clone();
    let props: serde_json::Value = serde_json::from_str(&props).unwrap();
    assert_eq!((props["PlannedStart"].as_str(), props["Supplier"].as_str(), props.get("PlannedFinish")), (Some("2027"), Some("North"), None));
    // moved, it keeps them
    app.transform_elements(&[wall], &suite_modeller::transform::Map::Shift(glam::DVec3::new(1.0, 0.0, 0.0)), false);
    app.keep_model_history();
    assert_eq!(facts(&app).len(), 3);
    let _ = app.update(Message::Undo);
    app.select_modelled(wall);
    let _ = app.update(Message::Facts(FactChange::Remove(1)));
    assert_eq!(facts(&app), [("PlannedStart".to_string(), "2027".to_string()), ("Supplier".to_string(), "North".to_string())]);
    for left in [3, 3, 3, 2, 2, 0] {
        let _ = app.update(Message::Undo);
        assert_eq!(facts(&app).len(), left);
    }
}

/// Types `typed` in a field of the right pane letter by letter, as its text field sends it.
fn by_letter(app: &mut App, field: ElementField, typed: &str) {
    for end in 1..=typed.len() {
        let _ = app.update(Message::ElementTyping(field, typed[..end].into()));
    }
}

#[test]
fn a_property_typed_waits_until_its_field_is_done_and_is_one_step() {
    let mut app = two_walls();
    app.keep_model_history();
    app.select_modelled(WALLS[0]);
    let _ = app.update(Message::Facts(FactChange::Add));
    let facts = |app: &App, k: usize| app.modeller.model.get(WALLS[k]).unwrap().facts.clone();
    let of = |name: &str, value: &str| vec![(name.to_string(), value.to_string())];
    // the name waits, and its value begun uses it
    by_letter(&mut app, ElementField::FactName(0), "Supplier");
    assert_eq!(facts(&app, 0), of("", ""));
    by_letter(&mut app, ElementField::FactValue(0), "North");
    assert_eq!(facts(&app, 0), of("Supplier", ""));
    let _ = app.update(Message::ElementFieldDone);
    assert_eq!(facts(&app, 0), of("Supplier", "North"));
    let _ = app.update(Message::Undo);
    assert_eq!(facts(&app, 0), of("Supplier", ""), "the value is one step");
    let _ = app.update(Message::Undo);
    assert_eq!(facts(&app, 0), of("", ""), "the name is one step");
    let _ = app.update(Message::Redo);
    // Escape drops what is typed
    app.select_modelled(WALLS[0]);
    by_letter(&mut app, ElementField::FactName(0), "Other");
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::ElementFieldDone);
    assert_eq!(facts(&app, 0), of("Supplier", ""));
    // asked of every wall, for both selected at once: also when the field is left
    let _ = app.update(Message::Facts(FactChange::Ask("Supplier".into(), true)));
    app.sel.clear();
    app.select_modelled_group(&WALLS);
    by_letter(&mut app, ElementField::Asked(0), "South");
    assert_eq!((facts(&app, 0), facts(&app, 1)), (of("Supplier", ""), Vec::new()));
    let _ = app.update(Message::DropSelection);
    assert_eq!((facts(&app, 0), facts(&app, 1)), (of("Supplier", "South"), of("Supplier", "South")));
}

/// In the pane itself: a property's name typed waits, its tick asks the name that is typed, and a
/// click on that tick uses the name first.
#[test]
fn the_field_of_a_property_waits_and_its_tick_asks_the_name_typed() {
    let mut app = two_walls();
    app.select_modelled(WALLS[0]);
    let _ = app.update(Message::Facts(FactChange::Add));
    let _ = app.update(Message::ElementField(ElementField::FactName(0), "Maker".into()));
    let _ = app.update(Message::ElementFieldDone);
    let pane = |app: &App| {
        let e = app.modeller.model.get(WALLS[0]).unwrap();
        iced::Element::from(app.fact_rows(e, app.theme.palette(), English))
    };
    let size = iced::Size::new(300.0, 300.0);
    let mut ui = crate::app::test_ui_of(size, pane(&app));
    ui.click("Maker").expect("the field of the name");
    let _ = ui.typewrite("s");
    let said: Vec<Message> = ui.into_messages().collect();
    assert!(matches!(said.as_slice(), [Message::ElementTyping(ElementField::FactName(0), _)]), "{said:?}");
    // typed anew, with the tick for all walls pressed while the name still waits
    by_letter(&mut app, ElementField::FactName(0), "Supplier");
    let mut ui = crate::app::test_ui_of(size, pane(&app));
    ui.click("Supplier").expect("the field of the name");
    ui.click("Ask of all walls").expect("the tick");
    let said: Vec<Message> = ui.into_messages().collect();
    assert!(matches!(said.as_slice(), [Message::ElementFieldDone, Message::Facts(FactChange::Ask(name, true))] if name == "Supplier"), "{said:?}");
    for message in said {
        let _ = app.update(message);
    }
    assert!(app.document.asks("IfcWall", "Supplier") && !app.document.asks("IfcWall", "Maker"));
    assert_eq!(app.modeller.model.get(WALLS[0]).unwrap().facts[0].0, "Supplier");
}

#[test]
fn a_property_asked_of_a_kind_is_filled_in_for_all_selected_at_once() {
    let mut app = two_walls();
    app.keep_model_history();
    app.select_modelled(WALLS[0]);
    let _ = app.update(Message::Facts(FactChange::Add));
    let _ = app.update(Message::ElementField(ElementField::FactName(0), "Supplier".into()));
    let _ = app.update(Message::Facts(FactChange::Ask("Supplier".into(), true)));
    // both walls, one of which has not that property yet
    app.sel.clear();
    app.select_modelled_group(&WALLS);
    assert!(app.asked_rows(app.theme.palette(), openaec_ui::Language::English).is_some());
    for typed in ["N", "No", "Nor", "Nort", "North"] {
        let _ = app.update(Message::ElementField(ElementField::Asked(0), typed.into()));
    }
    let said = |app: &App| WALLS.map(|id| app.modeller.model.get(id).unwrap().facts.iter().find(|f| f.0 == "Supplier").map(|f| f.1.clone()));
    assert_eq!(said(&app), [Some("North".to_string()), Some("North".to_string())]);
    let _ = app.update(Message::Undo);
    assert_eq!(said(&app), [Some(String::new()), None], "one step for both");
    // asked no more: also a step
    let _ = app.update(Message::Undo);
    assert!(!app.document.asks("IfcWall", "Supplier"));
}

#[test]
fn a_project_saved_into_its_file_keeps_what_another_program_wrote_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("walls.ifcx");
    let save = |app: &App| crate::app::write_model(&app.opened_file(), app.model.clone().unwrap(), app.document_now(), &path, true, Default::default());
    let open = || {
        let mut app = App::default();
        app.modeller.in_modeller = true;
        app.set_model(std::sync::Arc::new(crate::loaders::load(&path).expect("read back")));
        // seen from above, as it was drawn
        let drawn = modelling();
        (app.viewport_size, app.camera) = (drawn.viewport_size, drawn.camera);
        app
    };
    let mut app = two_walls();
    save(&app).unwrap();
    // another program puts its own data on a wall, and a node of its own beside it
    let mut file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let nodes = file["data"].as_array_mut().unwrap();
    let wall = nodes.iter_mut().find(|n| n["attributes"]["bsi::ifc::class"]["code"].as_str().is_some_and(|c| c.starts_with("IfcWall"))).expect("a wall");
    let of = wall["path"].clone();
    wall["attributes"]["other::price"] = serde_json::json!({ "amount": 1250.5 });
    nodes.push(serde_json::json!({ "path": "other-task", "attributes": { "other::work": { "of": of } } }));
    let theirs = serde_json::to_string_pretty(&file).unwrap();
    std::fs::write(&path, &theirs).unwrap();
    // the project that is still open saves a change of its own: theirs stays
    app.modeller.model.remove(WALLS[1]);
    app.show_modelled();
    save(&app).unwrap();
    let kept = |text: &str| text.contains("other::price") && text.contains("1250.5") && text.contains("other::work");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(kept(&saved));
    // opened and saved without a change, the file stays the same to the byte
    let mut app = open();
    assert_eq!(app.modeller.model.iter().filter(|e| e.name.starts_with("Wall")).count(), 1);
    save(&app).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
    // and a wall moved in it is moved in the file, with their price on it
    let before = app.modeller.model.get(WALLS[0]).unwrap().shape_in_project(&app.modeller.model.grid).placement().unwrap();
    app.select_modelled(WALLS[0]);
    let _ = app.update(Message::Transform(TransformKind::Move));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 5.0);
    save(&app).unwrap();
    assert!(kept(&std::fs::read_to_string(&path).unwrap()));
    let again = open();
    let after = again.modeller.model.get(WALLS[0]).unwrap().shape_in_project(&again.modeller.model.grid).placement().unwrap();
    assert!((after - before - DVec3::Y * 5.0).length() < 1e-6, "{before} {after}");
}
