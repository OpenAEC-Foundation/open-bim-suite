use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::Message;
use suite_modeller::element_props::ElementField;
use bim_core::element::PlanarForm;
use bim_core::{CastInKind, ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3};
use openaec_ui::Language;
use suite_modeller::placement::{PlaceField, PlaceMessage};
use suite_modeller::ModelTool;

/// A model with a concrete floor of 6 x 4 m, 250 mm thick, its top at 0 (id 1), the Recess tool on.
fn with_floor() -> crate::app::App {
    let mut app = modelling();
    let outline = vec![DVec2::ZERO, DVec2::new(6.0, 0.0), DVec2::new(6.0, 4.0), DVec2::new(0.0, 4.0)];
    let form = PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
    app.add_element("Floor", None, Shape::Planar(PlanarDef { form, thickness: 0.25, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.set_model_tool(Some((ModelTool::Recess, "Hammerhead or slot")));
    app
}

fn volume(app: &crate::app::App) -> f64 {
    app.modeller.model.evaluate(ElementId(1)).unwrap().iter().map(|p| p.solid.volume()).sum()
}

/// The box around what element `id` shows, in the project.
fn bounds(app: &crate::app::App, id: u64) -> (DVec3, DVec3) {
    let m = &app.modeller.model;
    let o = m.grid.origin(m.get(ElementId(id)).unwrap().tile);
    m.evaluate(ElementId(id)).unwrap().iter().map(|p| p.solid.bounds()).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), (lo, hi)| (a.min(lo + o), b.max(hi + o)))
}

const HAMMER: f64 = (0.15 * 0.115 + 0.45 * 0.1) * 0.15;

#[test]
fn a_hammerhead_is_placed_by_itself_at_the_edge_of_a_floor_in_one_undo_step() {
    let mut app = with_floor();
    let whole = volume(&app);
    click(&mut app, 3.0, 0.2);
    let e = app.modeller.model.get(ElementId(2)).expect("a recess");
    assert_eq!((e.class(), e.name.as_str(), e.cast_in.as_ref().unwrap().host), ("IfcOpeningElement", "Hammerhead recess 1", ElementId(1)));
    let (lo, hi) = bounds(&app, 2);
    assert!(lo.y.abs() < 1e-6 && (hi.y - 0.215).abs() < 1e-6 && (hi.x - lo.x - 0.45).abs() < 1e-6 && (lo.z + 0.15).abs() < 1e-6, "{lo} {hi}");
    assert!((whole - volume(&app) - HAMMER).abs() < 1e-6);
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), 1);
    assert!((whole - volume(&app)).abs() < 1e-9, "the floor is whole again");
    let _ = app.update(Message::Redo);
    assert!((whole - volume(&app) - HAMMER).abs() < 1e-6);
}

#[test]
fn the_pane_offers_the_two_kinds_and_takes_their_sizes_in_millimetres() {
    let mut app = with_floor();
    let list = app.tool_options(Language::Dutch).into_iter().find(|(name, _, _)| *name == "kind").unwrap();
    assert_eq!(list.1.iter().map(|k| k.1.as_str()).collect::<Vec<_>>(), ["Hamerkopsparing", "Sleufsparing"]);
    app.place_message(PlaceMessage::Field(PlaceField::NeckWidth, "200".into()));
    app.place_message(PlaceMessage::Field(PlaceField::Height, "120".into()));
    click(&mut app, 3.0, 0.2);
    let Shape::Point(p) = &app.modeller.model.get(ElementId(2)).unwrap().shape else { panic!() };
    assert_eq!((p.size.z, app.modeller.model.get(ElementId(2)).unwrap().cast_in.as_ref().unwrap().neck.unwrap().width), (0.12, 0.2));
    assert!(app.pick_tool_option("kind", "sleufsparing", Language::Dutch));
    app.place_message(PlaceMessage::Field(PlaceField::Depth, "800".into()));
    // the cursor shows it where it comes, before the click
    click(&mut app, 0.3, 2.0);
    let (lo, hi) = bounds(&app, 3);
    assert!(lo.x.abs() < 1e-6 && (hi.x - 0.8).abs() < 1e-6 && (hi.y - lo.y - 0.1).abs() < 1e-6, "{lo} {hi}");
    // the cast-in tool beside it still places its own
    app.set_model_tool(Some((ModelTool::CastIn, "Cast-in item")));
    assert_eq!(app.tool_settings().map(|(_, s)| s.cast_in), Some(CastInKind::Coupler));
}

#[test]
fn its_properties_change_it_and_the_hole_with_it_each_in_one_step() {
    let mut app = with_floor();
    click(&mut app, 3.0, 0.2);
    let whole = volume(&app) + HAMMER;
    app.set_model_tool(None);
    app.select_modelled_all(&[ElementId(2)]);
    let typed = |app: &mut crate::app::App, f: ElementField, v: &str| {
        let _ = app.update(Message::ElementField(f, v.into()));
        let _ = app.update(Message::ElementFieldDone);
    };
    typed(&mut app, ElementField::RecessWidth, "600");
    assert!((whole - volume(&app) - (0.15 * 0.115 + 0.6 * 0.1) * 0.15).abs() < 1e-6, "{}", whole - volume(&app));
    // a neck longer than it reaches is not taken
    typed(&mut app, ElementField::RecessNeckLength, "300");
    assert!((whole - volume(&app) - (0.15 * 0.115 + 0.6 * 0.1) * 0.15).abs() < 1e-6);
    let _ = app.update(Message::Undo);
    assert!((whole - volume(&app) - HAMMER).abs() < 1e-6);
}

#[test]
fn turned_and_mirrored_with_its_floor_it_still_opens_at_the_same_edge() {
    use suite_modeller::transform::Map;
    for map in [
        Map::Turn { about: DVec2::new(1.0, 1.0), angle: 0.6 },
        Map::Flip { on: DVec2::new(2.0, 0.0), along: DVec2::new(0.6, 0.8) },
        Map::Flip { on: DVec2::ZERO, along: DVec2::X },
        Map::Shift(DVec3::new(3.0, -2.0, 1.0)),
    ] {
        let mut app = with_floor();
        let whole = volume(&app);
        click(&mut app, 3.0, 0.2);
        app.set_model_tool(None);
        app.transform_elements(&[ElementId(1)], &map, false);
        // a mouth not at the edge would cut a neck and a head all the same, but for this: what it
        // takes out is its size only when all of it lies within the floor
        assert!((whole - volume(&app) - HAMMER).abs() < 1e-6, "{map:?}: {}", whole - volume(&app));
        let e = app.modeller.model.get(ElementId(2)).unwrap();
        let Shape::Point(p) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
        let way = bim_core::recess::inward(&p, e.cast_in.as_ref().unwrap()).unwrap();
        // square to the edge it was on
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) = app.modeller.model.get(ElementId(1)).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        let (a, b, middle) = (outline[0], outline[1], outline.iter().sum::<DVec2>() / 4.0);
        let near = |p: DVec2, (a, b): (DVec2, DVec2)| ((p - a).perp_dot(b - a) / (b - a).length()).abs() < 1e-6;
        let edge = (0..4).map(|k| (outline[k], outline[(k + 1) % 4])).find(|e| near(p.at.truncate(), *e)).unwrap_or((a, b));
        assert!(near(p.at.truncate(), edge), "{map:?}: its mouth on an edge");
        assert!(way.truncate().dot(edge.1 - edge.0).abs() < 1e-6 && (middle - p.at.truncate()).dot(way.truncate()) > 1.0, "{map:?}");
    }
}

#[test]
fn a_recess_comes_back_from_a_file_and_still_moves_with_its_floor() {
    let mut app = with_floor();
    let whole = volume(&app);
    click(&mut app, 3.0, 0.2);
    let mut back = super::wishes::round_trip(&app);
    assert_eq!(back.modeller.model.get(ElementId(2)).map(|e| (e.name.clone(), e.cast_in.clone())), app.modeller.model.get(ElementId(2)).map(|e| (e.name.clone(), e.cast_in.clone())));
    assert!((whole - volume(&back) - HAMMER).abs() < 1e-6);
    back.transform_elements(&[ElementId(1)], &suite_modeller::transform::Map::Shift(DVec3::new(2.0, 0.0, 0.0)), false);
    assert!((whole - volume(&back) - HAMMER).abs() < 1e-6, "it went along");
}

#[test]
fn a_recess_goes_into_the_slabs_of_a_hollow_core_floor() {
    let mut app = super::placement::slab_floor(&[&[(0.0, 0.0), (3.6, 0.0), (3.6, 6.0), (0.0, 6.0)]]);
    let id = app.modeller.model.iter().next().unwrap().id;
    let concrete = |app: &crate::app::App| -> f64 { app.modeller.model.evaluate(id).unwrap().iter().filter(|p| p.material.as_deref() == Some("hollow-core-concrete")).map(|p| p.solid.volume()).sum() };
    let whole = concrete(&app);
    app.set_model_tool(Some((ModelTool::Recess, "Hammerhead or slot")));
    click(&mut app, 1.8, 0.1);
    let recess = app.modeller.model.iter().find(|e| e.cast_in.is_some()).unwrap_or_else(|| panic!("a recess: {:?}", app.modeller.refusal));
    assert_eq!(recess.cast_in.as_ref().unwrap().host, id);
    // (the cores it runs into were empty already)
    let taken = whole - concrete(&app);
    assert!(taken > 0.3 * HAMMER && taken <= HAMMER + 1e-9, "{taken}");
}

#[test]
fn in_a_plan_it_goes_into_the_floor_of_the_storey_not_the_one_over_it() {
    let mut app = with_floor();
    // the floor over it, its top just under the next level; and one where the storey has none
    let (z, storey, _) = app.work_plane();
    for (x, top) in [(0.0, z + storey - 0.03), (10.0, z + storey - 0.03)] {
        let outline = vec![DVec2::new(x, 0.0), DVec2::new(x + 6.0, 0.0), DVec2::new(x + 6.0, 4.0), DVec2::new(x, 4.0)];
        let form = PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None };
        app.add_element("Floor", None, Shape::Planar(PlanarDef { form, thickness: 0.25, openings: Vec::new(), build_up: None })).unwrap();
    }
    app.place_cast_in_plan(DVec2::new(3.0, 0.2));
    let hosts = |app: &crate::app::App| app.modeller.model.iter().filter_map(|e| e.cast_in.as_ref().map(|c| c.host)).collect::<Vec<_>>();
    assert_eq!(hosts(&app), [ElementId(1)]);
    // where the storey has no floor, the one over it is not taken for it
    app.place_cast_in_plan(DVec2::new(13.0, 0.2));
    assert_eq!(hosts(&app).len(), 1);
}
