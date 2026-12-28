//! A placed object drawn in an elevation and a section by the 2D components of its type.

use crate::app::{App, Message};
use crate::drawing::view_look::{ClassPart, Drawn, Field};
use bim_core::{ElementId, PointDef, PointRole, Shape};
use bim_library::detail::Detail;
use bim_library::object::Face;
use crate::app::ext::*;
use crate::app::kinds::library::ObjectMessage;
use glam::DVec3;
use suite_library::objects::ObjectsExt;

/// A toilet of 0.4 × 0.55 × 0.4 m on the floor at (3, 2), its front to the south.
fn toilet(mirrored: bool) -> (App, ElementId, String) {
    let mut app = App::default();
    app.new_model("Level 0");
    app.modeller.in_modeller = true;
    let ty = app.library.object_types.iter().find(|t| t.plan_component.as_deref() == Some(bim_library::signs::TOILET)).unwrap().id.clone();
    let shape = PointDef { at: DVec3::new(3.0, 2.0, 0.0), rotation: 0.0, size: DVec3::new(0.4, 0.55, 0.4), opening: None, mirrored, role: PointRole::Sanitary };
    let id = app.add_element("Toilet", None, Shape::Point(shape)).unwrap();
    let mut element = app.modeller.model.get(id).unwrap().clone();
    element.object_type = Some(ty.clone());
    app.modeller.model.replace(element).unwrap();
    app.keep_model_history();
    app.show_modelled();
    (app, id, ty)
}

/// The line of the bowl under the seat: no edge of a box runs askew.
fn askew(app: &mut App, view: &str) -> Vec<[[f32; 2]; 2]> {
    app.cut_view(view);
    app.cuts[view].below.iter().filter(|s| (s[0][0] - s[1][0]).abs() > 0.005 && (s[0][1] - s[1][1]).abs() > 0.005).copied().collect()
}

fn has(lines: &[[[f32; 2]; 2]], at: [f32; 2]) -> bool {
    lines.iter().flatten().any(|p| (p[0] - at[0]).abs() < 0.01 && (p[1] - at[1]).abs() < 0.01)
}

#[test]
fn an_elevation_draws_an_object_by_the_component_of_the_side_it_sees() {
    let (mut app, id, ty) = toilet(false);
    let elevation = app.document.add_section("Front", [0.0, 0.0], [6.0, 0.0], 10.0).unwrap();
    // the seat overhangs by 20 mm: the bowl starts at 2.82 and at 3.18, 360 mm high
    let front = askew(&mut app, &elevation);
    assert!(has(&front, [2.82, 0.36]) && has(&front, [3.18, 0.36]), "{front:?}");
    // looking east its left side is seen, the front at the right: 20 mm from it at 5 - 1.745
    let from_west = app.document.add_section("Side", [0.0, 5.0], [0.0, -1.0], 10.0).unwrap();
    let side = askew(&mut app, &from_west);
    assert!(has(&side, [3.255, 0.36]) && !has(&side, [2.745, 0.36]), "{side:?}");
    // from the east the other way round: at 1.745 + 1
    let from_east = app.document.add_section("Other side", [6.0, -1.0], [6.0, 5.0], 10.0).unwrap();
    let side = askew(&mut app, &from_east);
    assert!(has(&side, [2.745, 0.36]) && !has(&side, [3.255, 0.36]), "{side:?}");
    // from behind there is no component, seen askew and cut through neither: its own shape
    for (from, to) in [([6.0, 5.0], [0.0, 5.0]), ([0.0, 0.0], [6.0, 1.0]), ([0.0, 2.0], [6.0, 2.0])] {
        let view = app.document.add_section("Own shape", from, to, 10.0).unwrap();
        assert!(!has(&askew(&mut app, &view), [2.82, 0.36]), "{from:?}");
        assert!(crate::drawing::drawn(&app.cuts[&view]).count() > 3, "{from:?}");
    }
    // what stands before it covers it
    let screen = PointDef { at: DVec3::new(2.9, 1.0, 0.0), rotation: 0.0, size: DVec3::new(0.2, 0.1, 1.0), opening: None, mirrored: false, role: PointRole::Object };
    app.add_element("Screen", None, Shape::Point(screen)).unwrap();
    app.keep_model_history();
    app.show_modelled();
    let half = askew(&mut app, &elevation);
    assert!(!has(&half, [2.82, 0.36]) && has(&half, [3.18, 0.36]), "{half:?}");

    // the view can draw the class as it stands, and says what is usual
    let class = app.modeller.model.get(id).unwrap().class();
    assert_eq!(app.usually_drawn(&elevation, class), Some(Drawn::Symbol));
    let _ = app.update(Message::ViewLook(elevation.as_str().into(), Field::Class(class.into(), ClassPart::Drawn), "geometry".into()));
    assert!(askew(&mut app, &elevation).is_empty());
    let _ = app.update(Message::ViewLook(elevation.as_str().into(), Field::Class(class.into(), ClassPart::Drawn), "".into()));
    assert!(!askew(&mut app, &elevation).is_empty());

    // another component from the front at one level of detail; the plan keeps its own
    app.object_view.picked = Some(ty.clone());
    app.object_update(ObjectMessage::PlanFace(Some(Face::Front)));
    app.object_update(ObjectMessage::PlanLevel(Some(Detail::D200)));
    app.object_update(ObjectMessage::Pictured(Some("sign-wastafel-basin-voor-front".into())));
    assert!(has(&askew(&mut app, &elevation), [3.18, 0.36]), "the view shows LOD 350");
    let _ = app.update(Message::ViewLook(elevation.as_str().into(), Field::Detail, "outline".into()));
    // (the bowl of the basin, 40 mm in from a width of 600 mm)
    assert!(has(&askew(&mut app, &elevation), [3.26, 0.15]));
    let kept = serde_json::to_value(app.library.object_type(&ty).unwrap()).unwrap();
    assert_eq!(kept["faces"]["front"]["at"]["200"], "sign-wastafel-basin-voor-front");
    assert_eq!(&serde_json::from_value::<bim_library::object::ObjectType>(kept.clone()).unwrap(), app.library.object_type(&ty).unwrap());
    assert_eq!(kept["plan_component"], bim_library::signs::TOILET);
    // taken away for every level the levels go with it
    app.object_update(ObjectMessage::PlanLevel(None));
    app.object_update(ObjectMessage::Pictured(None));
    assert!(askew(&mut app, &elevation).is_empty() && !app.library.object_type(&ty).unwrap().faces.contains_key(&Face::Front));
}

#[test]
fn a_mirrored_object_is_drawn_mirrored_from_its_side_too() {
    let (mut app, ..) = toilet(true);
    // its front stays to the south: from the west still at the right
    let from_west = app.document.add_section("Side", [0.0, 5.0], [0.0, -1.0], 10.0).unwrap();
    let side = askew(&mut app, &from_west);
    assert!(has(&side, [3.255, 0.36]) && !has(&side, [2.745, 0.36]), "{side:?}");
}
