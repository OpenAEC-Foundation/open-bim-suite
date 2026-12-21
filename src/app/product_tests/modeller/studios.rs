use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use openaec_ui::Language::English;
use serde_json::json;
use suite_modeller::{
    studio_design::{apply, selection},
    ModelTool,
};
#[test]
fn frame_uses_the_editor_members_and_retains_placement_and_document() {
    let mut app = modelling();
    let r = |x, y, w, h| json!({"x":x,"y":y,"width":w,"height":h});
    let mut data = json!({"project":{"kozijnen":[{"id":"a","frame":{"outerWidth":1200,"outerHeight":1400,"frameDepth":114}}]},
       "selected":"a","geometry":{"frameRects":[r(0,0,1200,67),r(0,1333,1200,67),r(0,67,67,1266),r(1133,67,67,1266)],
       "vDividers":[r(570,67,60,1266)],"cellRects":[{"rect":r(67,67,503,1266)},{"rect":r(630,67,503,1266)}]}});
    apply(&mut app, "frame", &data, false, English).unwrap();
    app.place_opening_at(ModelTool::Window, 2., 4., 0.35, None);
    let id = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(id);
    assert_eq!(app.modeller.model.evaluate(id).unwrap().len(), 7);
    let pos = |e: &bim_core::Element| match &e.shape {
        bim_core::Shape::Point(p) => (p.at, p.rotation),
        _ => panic!(),
    };
    let before = pos(app.modeller.model.get(id).unwrap());
    data["project"]["kozijnen"][0]["frame"]["frameDepth"] = json!(130);
    apply(&mut app, "frame", &data, true, English).unwrap();
    let e = app.modeller.model.get(id).unwrap();
    assert_eq!(pos(e), before);
    assert_eq!(
        selection(&app, "frame").unwrap()["project"],
        data["project"]
    );
    let mut bytes = Vec::new();
    crate::export::ifcx::write(
        app.model.as_ref().unwrap(),
        &app.document_now(),
        "frame.ifcx",
        &mut bytes,
    )
    .unwrap();
    use crate::loaders::{Progress, Source};
    let file = crate::loaders::load_with(
        &Source::Bytes {
            name: "frame.ifcx".into(),
            data: std::sync::Arc::new(bytes),
        },
        &Progress::default(),
    )
    .unwrap();
    let mut back = modelling();
    back.set_model(std::sync::Arc::new(file));
    assert_eq!(back.modeller.model.get(id).unwrap().studio, e.studio);
    data["geometry"]["frameRects"] = json!([]);
    assert!(apply(&mut app, "frame", &data, true, English).is_err());
    assert_eq!(pos(app.modeller.model.get(id).unwrap()), before);
}
#[test]
fn straight_stair_keeps_the_foot_and_workshop_settings() {
    let mut app = modelling();
    let mut data = json!({"project":{"units":"mm","stair":{"type":"straight","width":880,"going":220,"risers":16,"floorHeight":3000,"railSide":"none","nosing":28}}});
    apply(&mut app, "stair", &data, false, English).unwrap();
    click(&mut app, 2., 3.);
    click(&mut app, 2., 9.);
    let id = app.modeller.model.iter().next().unwrap().id;
    app.select_modelled(id);
    let before = selection(&app, "stair").unwrap();
    assert_eq!(before["project"]["stair"]["nosing"], 28);
    data["project"]["stair"]["width"] = json!(980);
    data["project"]["stair"]["going"] = json!(240);
    apply(&mut app, "stair", &data, true, English).unwrap();
    let after = selection(&app, "stair").unwrap();
    assert_eq!(after["project"]["stair"]["width"].as_f64(), Some(980.));
    assert_eq!(after["project"]["stair"]["going"].as_f64(), Some(240.));
    let def = app
        .modeller
        .model
        .get(id)
        .unwrap()
        .shape_in_project(&app.modeller.model.grid);
    let bim_core::Shape::Planar(p) = def else {
        panic!()
    };
    let bim_core::element::PlanarForm::Stair {
        shape: bim_core::StairShape::Run { path, .. },
        ..
    } = p.form
    else {
        panic!()
    };
    assert_eq!(path[0], glam::DVec2::new(2., 3.));
    assert!((path[1].y - 6.6).abs() < 1e-6);
}

#[test]
fn service_presets_and_open_ends_respect_systems_and_branches() {
    use bim_core::Service;
    let mut app = modelling();
    for service in Service::ALL {
        app.start_service_run(service, English);
        let tool = app.modeller.tool.unwrap().0;
        assert_eq!(tool.service(), Some(service.role()));
        assert_eq!(app.tool_service(tool), Some(service));
    }
    app.start_service_run(Service::SupplyAir, English);
    click(&mut app, 0., 0.);
    click(&mut app, 6., 0.);
    click(&mut app, 6., 3.);
    app.set_model_tool(None);
    app.start_service_run(Service::SupplyAir, English);
    click(&mut app, 3., 0.);
    click(&mut app, 3., -4.);
    app.start_service_run(Service::ReturnAir, English);
    click(&mut app, 0., 0.);
    click(&mut app, 0., -3.);
    app.set_model_tool(None);
    app.select_open_runs(English);
    let ids = app.selected_modelled();
    assert_eq!(ids.len(), 4);
    let mut ends: Vec<_> = ids
        .iter()
        .map(|id| app.modeller.model.open_service_ends(*id).len())
        .collect();
    ends.sort();
    assert_eq!(ends, [1, 1, 1, 2]);
}

fn place_design(data: &serde_json::Value) {
    use suite_modeller::studio_design::{editor_for, stair_context};
    let frame = data["selected"].is_string();
    let editor = if frame { "frame" } else { "stair" };
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "wall")));
    click(&mut app, 0., 0.);
    click(&mut app, 6., 0.);
    app.set_model_tool(None);
    let wall = app.modeller.model.iter().next().unwrap().id;
    let volume = |app: &crate::app::App| {
        app.modeller
            .model
            .evaluate(wall)
            .unwrap()
            .iter()
            .map(|p| p.solid.volume())
            .sum::<f64>()
    };
    let original = volume(&app);
    apply(&mut app, editor, data, false, English).unwrap();
    if frame {
        let tool = app.modeller.tool.unwrap().0;
        app.place_opening_at(tool, 3., 0., 0., None);
    } else {
        click(&mut app, 2., 2.);
        click(&mut app, 2., 8.);
    }
    app.set_model_tool(None);
    let id = app.modeller.model.iter().find(|e| e.id != wall).unwrap().id;
    app.select_modelled(id);
    assert_eq!(editor_for(&app), Some(editor));
    assert_eq!(selection(&app, editor).unwrap()["project"], data["project"]);
    assert_eq!(
        app.modeller.model.evaluate(id).unwrap().len(),
        data["parts"].as_array().unwrap().len()
    );
    if frame {
        assert!(volume(&app) < original - 0.01);
    } else {
        let ctx = stair_context(&app, Some(id));
        assert!(!ctx.is_empty());
        assert!(ctx.iter().all(|row| row[0].abs() > 1.5));
    }
    let before = app.modeller.model.get(id).unwrap().shape.clone();
    apply(&mut app, editor, data, true, English).unwrap();
    assert_eq!(app.modeller.model.iter().count(), 2);
    assert_eq!(app.modeller.model.get(id).unwrap().shape, before);
    let mut bytes = Vec::new();
    crate::export::ifcx::write(
        app.model.as_ref().unwrap(),
        &app.document_now(),
        "assembly.ifcx",
        &mut bytes,
    )
    .unwrap();
    use crate::loaders::{Progress, Source};
    let file = crate::loaders::load_with(
        &Source::Bytes {
            name: "assembly.ifcx".into(),
            data: std::sync::Arc::new(bytes),
        },
        &Progress::default(),
    )
    .unwrap();
    let mut back = modelling();
    back.set_model(std::sync::Arc::new(file));
    back.select_modelled(id);
    assert_eq!(
        selection(&back, editor).unwrap()["project"],
        data["project"]
    );
    assert_eq!(
        back.modeller.model.get(id).unwrap().studio,
        app.modeller.model.get(id).unwrap().studio
    );
}

#[test]
fn editor_assemblies_keep_their_source_and_placement() {
    let parts = json!([{"vertices":[[0,0,0],[1,0,0],[0,1,0],[0,0,1]],"triangles":[[0,2,1],[0,1,3],[0,3,2],[1,2,3]]}]);
    place_design(
        &json!({"project":{"units":"mm","stair":{"type":"quarter","width":900,"going":220,"risers":15,"floorHeight":2800}},"parts":parts}),
    );
    place_design(
        &json!({"project":{"kozijnen":[{"id":"a","frame":{"outerWidth":1200,"outerHeight":1400}}]},"selected":"a","parts":parts,"outline":[[-0.6,0],[0.6,0],[0,1.4]]}),
    );
}

#[test]
#[ignore = "requires editor output files in STUDIO_DESIGNS"]
fn editor_examples_roundtrip() {
    let dir = std::env::var("STUDIO_DESIGNS").unwrap();
    let mut count = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|x| x == "json") {
            println!("Checking {}", path.display());
            let data = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            place_design(&data);
            count += 1;
        }
    }
    assert!(count > 0);
}
