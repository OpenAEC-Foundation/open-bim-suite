use super::*;
use crate::app::kinds::modeller::sketch::SurfaceAction::*;
use crate::loaders::{Progress, Source};
use bim_core::SlabRole;

fn reopen(app: &App) -> App {
    let mut bytes = Vec::new();
    crate::export::ifcx::write(
        app.model.as_ref().unwrap(),
        &app.document_now(),
        "again.ifcx",
        &mut bytes,
    )
    .unwrap();
    open_typed(
        crate::loaders::load_with(
            &Source::Bytes {
                name: "again.ifcx".into(),
                data: std::sync::Arc::new(bytes),
            },
            &Progress::default(),
        )
        .unwrap(),
    )
}

fn start(mut layer: crate::model::Layer, props: serde_json::Value) -> App {
    layer.props = vec![(31, props.to_string())];
    let mut app = open_typed(crate::model::Model::new(
        "profile.ifcx".into(),
        "IFCX",
        vec![layer],
    ));
    pick_file(&mut app, 31);
    let _ = app.update(Message::EditProfile);
    assert!(!app.editing_mesh());
    assert!(app.modeller.sketch.is_some());
    app
}

#[test]
fn stepped_floor_changes_its_shared_edge_once_and_reopens() {
    let mut a = take_over::boxed(31, [0., 0., 0.], [4., 5., 0.25]);
    let b = take_over::boxed(31, [4., 0., 0.125], [6., 5., 0.375]);
    a.positions.extend(b.positions);
    a.indices.extend(b.indices.into_iter().map(|i| i + 8));
    a.elements[0].2 = 72;
    let mut app = start(
        a,
        serde_json::json!({"category":"Floors","type":"Step 250"}),
    );
    let _ = app.update(Message::SurfaceEdit(Select(1)));
    let sketch = app.modeller.sketch.as_mut().unwrap();
    assert_eq!(sketch.surface.as_ref().unwrap().pages.len(), 2);
    assert!((sketch.top - 0.375).abs() < 1e-6);
    for edge in &mut sketch.segments {
        for p in [&mut edge.a, &mut edge.b] {
            if (p.x - 4.).abs() < 1e-6 {
                p.x = 3.;
            }
        }
    }

    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_none(), "{:?}", app.modeller.refusal);
    let id = app.selected_modelled()[0];
    let kind = held(&app, id).unwrap();
    let mut again = reopen(&app);
    let e = again.modeller.model.get(id).unwrap();
    let Shape::Planar(slab) = e.shape_in_project(&again.modeller.model.grid) else {
        panic!()
    };
    let surface = e.surface.as_ref().unwrap();
    assert!((surface.regions[0].offset - 0.125).abs() < 1e-6);
    let parts = surface.parts(&slab).unwrap();
    assert_eq!(parts.len(), 2);
    for (_, part) in &parts {
        assert!((part.volume() - 3.75).abs() < 1e-5);
    }
    let saved = surface.clone();
    assert_eq!(held(&again, id), Some(kind.clone()));
    again.select_modelled(id);
    let alternative = again
        .type_choices(Language::English)
        .unwrap()
        .options
        .into_iter()
        .filter_map(|o| o.id)
        .find(|s| s != &kind)
        .unwrap();
    let _ = again.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(
        alternative.clone(),
    ))));
    assert_eq!(held(&again, id), Some(alternative));
    assert_eq!(
        again
            .modeller
            .model
            .get(id)
            .unwrap()
            .surface
            .as_ref()
            .unwrap(),
        &saved
    );
    let _ = again.update(Message::EditProfile);
    let _ = again.update(Message::SurfaceEdit(Select(1)));
    assert!((again.modeller.sketch.as_ref().unwrap().top - 0.375).abs() < 1e-6);
    let _ = again.update(Message::SurfaceEdit(Value(0, "0,45".into())));
    let _ = again.update(Message::SurfaceEdit(Select(0)));
    let _ = again.update(Message::EditProfile);
    assert!(
        (again
            .modeller
            .model
            .get(id)
            .unwrap()
            .surface
            .as_ref()
            .unwrap()
            .regions[0]
            .offset
            - 0.2)
            .abs()
            < 1e-6
    );
    let _ = again.update(Message::EditProfile);
    let _ = again.update(Message::SurfaceEdit(Select(1)));
    let _ = again.update(Message::SurfaceEdit(Remove));
    let _ = again.update(Message::EditProfile);
    assert!(again.modeller.model.get(id).unwrap().surface.is_none());
    let _ = app.update(Message::Undo);
    assert!(app.modeller.taken.is_empty());
}

#[test]
fn inclined_ceiling_can_taper_and_bad_depth_leaves_source_alone() {
    let mut layer = take_over::boxed(31, [0., 0., 0.], [6., 5., 0.25]);
    for v in layer.positions.chunks_exact_mut(3) {
        v[2] += v[0] * 0.1 + v[1] * 0.05;
    }
    let mut app = start(
        layer,
        serde_json::json!({"Class":"IfcCovering","PredefinedType":"CEILING","type":"Inclined 250"}),
    );
    let edit = app
        .modeller
        .sketch
        .as_ref()
        .unwrap()
        .surface
        .as_ref()
        .unwrap();
    assert_eq!(edit.role, SlabRole::Ceiling);
    assert!(!edit.pages[0].grade.normal);
    assert!(edit.pages[0]
        .grade
        .gradient
        .abs_diff_eq(DVec2::new(0.1, 0.05), 1e-6));
    let _ = app.update(Message::SurfaceEdit(Value(1, "-0.5".into())));
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.taken.is_empty() && app.modeller.sketch.is_some());
    for (i, s) in [(1, "0.3"), (2, "6"), (4, "1")] {
        let _ = app.update(Message::SurfaceEdit(Value(i, s.into())));
    }
    let _ = app.update(Message::EditProfile);
    let id = app.selected_modelled()[0];
    let again = reopen(&app);
    let e = again.modeller.model.get(id).unwrap();
    let g = e.surface.as_ref().unwrap().base;
    assert!((g.gradient.x - 0.06).abs() < 1e-8 && (g.taper.x - 0.01).abs() < 1e-8);
    assert!((thickness(&again, id) + g.extra - 0.3).abs() < 1e-6);
    assert_eq!(
        again
            .library
            .buildup(&held(&again, id).unwrap())
            .unwrap()
            .role,
        Role::Ceiling
    );
    let mut again = again;
    let copied = again.transform_elements(
        &[id],
        &transform::Map::Turn {
            about: DVec2::ZERO,
            angle: std::f64::consts::FRAC_PI_2,
        },
        true,
    );
    let grade = again
        .modeller
        .model
        .get(copied[0])
        .unwrap()
        .surface
        .as_ref()
        .unwrap()
        .base;
    assert!(grade.gradient.abs_diff_eq(g.gradient.perp(), 1e-8));
    let mirrored = again.transform_elements(
        &copied,
        &transform::Map::Flip {
            on: DVec2::ZERO,
            along: DVec2::X,
        },
        false,
    );
    let grade = again
        .modeller
        .model
        .get(mirrored[0])
        .unwrap()
        .surface
        .as_ref()
        .unwrap()
        .base;
    assert!(grade.taper.abs_diff_eq(DVec2::new(0., -0.01), 1e-8));
}

#[test]
fn inclined_roof_keeps_normal_depth() {
    let mut layer = take_over::boxed(31, [0., 0., 0.], [6., 5., 0.25]);
    for v in layer.positions.chunks_exact_mut(3) {
        let (x, z) = (v[0], v[2]);
        v[0] = 0.8 * x - 0.6 * z;
        v[2] = 0.6 * x + 0.8 * z;
    }
    let mut app = start(
        layer,
        serde_json::json!({"Class":"IfcRoof","type":"Roof 250"}),
    );
    let edit = app
        .modeller
        .sketch
        .as_ref()
        .unwrap()
        .surface
        .as_ref()
        .unwrap();
    assert_eq!(edit.role, SlabRole::Roof);
    assert!(edit.pages[0].grade.normal);
    assert!((edit.thickness - 0.25).abs() < 1e-6);
    let _ = app.update(Message::SurfaceEdit(Value(1, "0.4".into())));
    let _ = app.update(Message::EditProfile);
    let e = app.modeller.model.get(app.selected_modelled()[0]).unwrap();
    let Shape::Planar(slab) = &e.shape else {
        panic!()
    };
    let parts = e.surface.as_ref().unwrap().parts(slab).unwrap();
    assert!((parts[0].1.volume() - 12.).abs() < 1e-4);
}

#[test]
fn native_slab_can_add_a_step_and_validate_an_inactive_page() {
    let mut app = model();
    let id = floor(&mut app, "Slab", 0., None);
    app.select_modelled(id);
    let _ = app.update(Message::EditProfile);
    let _ = app.update(Message::SurfaceEdit(Add));
    let _ = app.update(Message::SurfaceEdit(Select(0)));
    let _ = app.update(Message::EditProfile);
    let sketch = app.modeller.sketch.as_mut().unwrap();
    assert_eq!(sketch.surface.as_ref().unwrap().active, 1);
    let points = [(1., 1.), (2., 1.), (2., 2.), (1., 2.), (1., 1.)];
    sketch.segments = points
        .windows(2)
        .map(|p| crate::app::kinds::modeller::sketch::Segment {
            a: p[0].into(),
            b: p[1].into(),
            curve: false,
            bulge: 0.,
        })
        .collect();
    let _ = app.update(Message::SurfaceEdit(Value(0, "3.1".into())));
    let _ = app.update(Message::EditProfile);
    assert_eq!(
        app.modeller
            .model
            .get(id)
            .unwrap()
            .surface
            .as_ref()
            .unwrap()
            .regions
            .len(),
        1
    );
}
