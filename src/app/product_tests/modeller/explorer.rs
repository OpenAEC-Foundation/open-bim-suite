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

#[test]
fn a_type_is_one_row_with_all_that_is_of_it() {
    use bim_core::element::{BuildUpDef, LayerDef};
    use bim_core::{LinearDef, ProfileDef};
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let beam = |x: f64, profile: &str| Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 3.0), end: DVec3::new(x, 4.0, 3.0), profile: ProfileDef::steel(profile).unwrap(), roll: 0.0, role: Default::default() });
    // (a build-up the library does not have is called by its id. A file can hold such a one: an
    // element drawn has its build-up added to the library, under a name made of its layers)
    let wall = |x: f64, id: &str| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: Some(BuildUpDef { id: id.into(), layers: vec![LayerDef { material: "concrete".into(), thickness: 0.2, cavity: false }] }) });
    let grid = app.modeller.model.grid;
    let ids: Vec<_> = [beam(0.0, "HEA 200"), wall(10.0, "own"), beam(1.0, "IPE 300"), wall(20.0, "HEA 200"), beam(2.0, "HEA 200"), beam(3.0, "IPE 300"), wall(30.0, "own")]
        .into_iter()
        .enumerate()
        .map(|(k, shape)| app.modeller.model.add(bim_core::Element::in_project(&grid, format!("Part {k}"), None, shape)).unwrap())
        .collect();
    app.show_modelled();
    open(&mut app, "types");
    let rows = app.explorer_rows(Language::English);
    // in the order they come in, each with its elements in theirs
    let types: Vec<(&str, Vec<_>)> = rows
        .iter()
        .skip_while(|r| r.key != "types")
        .skip(1)
        .take_while(|r| r.depth == 2)
        .filter_map(|r| match &r.on_click {
            ExplorerMessage::Select(ids) => Some((r.label.as_str(), ids.clone())),
            _ => None,
        })
        .collect();
    let of = |k: &[usize]| k.iter().map(|k| ids[*k]).collect::<Vec<_>>();
    assert_eq!(types, [("HEA 200", of(&[0, 3, 4])), ("own", of(&[1, 6])), ("IPE 300", of(&[2, 5]))]);
}
