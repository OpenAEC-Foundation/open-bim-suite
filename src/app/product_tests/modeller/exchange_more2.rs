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
