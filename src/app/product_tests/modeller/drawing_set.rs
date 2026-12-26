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
