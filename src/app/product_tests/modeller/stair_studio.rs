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
