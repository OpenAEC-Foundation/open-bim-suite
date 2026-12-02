#![allow(unused_imports)]
use suite_app::app::drawings::element_drawing::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::App;
use crate::document::{PlanKind, SectionKind, ShapeKind, NOTE_HEIGHT};
use bim_core::element::PlanarForm;
use bim_core::{Element, PlanarDef, Shape};
use glam::DVec2;
use openaec_ui::Language;

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::Message;
    use bim_core::{LinearDef, Opening, ProfileDef};
    use glam::DVec3;

    fn wall() -> Shape {
        Shape::Planar(PlanarDef {
            form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(7.0, 2.0), base: 0.0, height: 3.0 },
            thickness: 0.14,
            openings: vec![Opening { along: 2.0, sill: 0.9, width: 1.2, height: 1.5, framing: None }],
            build_up: None,
        })
    }

    #[test]
    fn a_wall_is_seen_from_its_right_no_deeper_than_it_is_thick() {
        let f = frame(&wall()).unwrap();
        let (from, to, depth) = f.side.unwrap();
        // drawn along +x: its right is -y
        assert!((from[1] - (2.0 - 0.09)).abs() < 1e-9 && (to[0] - 7.0).abs() < 1e-9 && (depth - 0.18).abs() < 1e-9, "{f:?}");
        assert_eq!((f.lo, f.hi), (DVec2::new(0.0, 0.0), DVec2::new(6.0, 3.0)));
        assert_eq!((f.across.clone(), f.up.clone()), (vec![2.0, 3.2], vec![0.9, 2.4]));
        assert!((f.volume - (18.0 - 1.8) * 0.14).abs() < 1e-9);
        // 6 m by 3 m fits an A3 sheet at 1 : 20; a 12 m beam needs 1 : 50
        assert_eq!((scale_for(f.hi - f.lo), scale_for(DVec2::new(12.0, 0.4)), scale_for(DVec2::new(0.3, 0.3))), (20.0, 50.0, 5.0));
    }

    #[test]
    fn a_beam_a_column_and_a_slab_have_frames_and_an_object_none() {
        let beam = Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.8), end: DVec3::new(0.0, 5.0, 2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
        let f = frame(&beam).unwrap();
        assert!((f.lo - DVec2::new(0.0, 2.6)).length() < 1e-9 && (f.hi - DVec2::new(5.0, 3.0)).length() < 1e-9 && (f.volume - 0.4).abs() < 1e-9, "{f:?}");
        let column = Shape::Linear(LinearDef { start: DVec3::new(4.0, 4.0, 0.0), end: DVec3::new(4.0, 4.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0, role: Default::default() });
        let f = frame(&column).unwrap();
        assert!((f.hi.x - f.lo.x - 0.3).abs() < 1e-9 && (f.lo.y, f.hi.y) == (0.0, 3.0) && f.sizes == [0.3, 3.0, 0.5], "{f:?}");
        let slab = Shape::Planar(PlanarDef {
            form: PlanarForm::Slab { outline: vec![DVec2::ZERO, DVec2::new(2.4, 0.0), DVec2::new(2.4, 6.0), DVec2::new(0.0, 6.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: bim_core::SlabRole::Floor, slope: None },
            thickness: 0.2,
            openings: Vec::new(),
            build_up: None,
        });
        let f = frame(&slab).unwrap();
        assert!(f.side.is_none() && (f.volume - 2.88).abs() < 1e-9, "{f:?}");
        let object = Shape::Point(bim_core::PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::ONE, opening: None, mirrored: false, role: Default::default() });
        assert!(frame(&object).is_none());
    }

    #[test]
    fn a_reinforced_beam_is_drawn_with_its_bars_its_stirrups_and_its_section() {
        let mut app = App::default();
        app.new_model("Level 0");
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let id = app.add_element("Beam", None, beam).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let [view] = app.document.sections() else { panic!() };
        // two levels of bars along it and 40 stirrups up it; then the section: its outline,
        // its stirrup and five bars
        let level = |l: &&Line| (l[0][1] - l[1][1]).abs() < 1e-9;
        let own = &view.lines[..42];
        assert_eq!((own.iter().filter(level).count(), own.iter().filter(|l| !level(l)).count()), (2, 40));
        assert!(own.iter().filter(level).all(|l| ((l[1][0] - l[0][0]).abs() - 5.94).abs() < 1e-9), "bars as long as the beam less its cover");
        assert_eq!(view.shapes.iter().map(|s| s.kind).collect::<Vec<_>>(), [ShapeKind::Rectangle, ShapeKind::Rectangle, ShapeKind::Circle, ShapeKind::Circle, ShapeKind::Circle, ShapeKind::Circle, ShapeKind::Circle]);
        // the section stands to the right of the beam, at its height, and the crop keeps it
        let section = &view.lines[42..46];
        let (left, right) = (section.iter().flatten().map(|p| p[0]).fold(f64::INFINITY, f64::min), section.iter().flatten().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max));
        assert!(left > 6.0 && (right - left - 0.3).abs() < 1e-9, "{left} {right}");
        let (_, high) = view.crop.unwrap();
        assert!(high[0] > right);
        let text: Vec<&str> = view.notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(&text[..3], ["(1) 2Ø12", "(3) Ø8-150", "(2) 3Ø16"]);
        assert!(text.contains(&"(3) 40 Ø8 L = 1488 stirrup 232 × 432") && view.name.starts_with("Reinforcement drawing"), "{text:?}");
        assert!(text.contains(&"Reinforcement: 2Ø12 + 3Ø16, Ø8-150"), "{text:?}");
        // without reinforcement: no lines of its own
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(false));
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        assert!(app.document.sections()[1].lines.is_empty());
    }

    #[test]
    fn a_reinforced_column_has_its_bars_upright_and_its_stirrups_across() {
        let column = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(4.0, 4.0, 0.0), end: DVec3::new(4.0, 4.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let mut e = Element::in_project(&bim_core::TileGrid::default(), "Column", None, column.clone());
        e.reinforcement = Some(Default::default());
        let f = frame(&column).unwrap();
        let b = bar_drawing(&e, &column, &f, 20.0, 0.1, 1).unwrap();
        // seen across its width: the bars at 44, 46, 150, 254 and 256 from its side, upright
        let upright: Vec<&Line> = b.lines.iter().filter(|l| (l[0][0] - l[1][0]).abs() < 1e-9).collect();
        assert_eq!(upright.len(), 5);
        assert!(upright.iter().all(|l| (l[0][1] - 0.03).abs() < 1e-9 && (l[1][1] - 2.97).abs() < 1e-9));
        assert_eq!(b.lines.len() - 5, 20, "a stirrup every 150 over 2.94");
        // a sloping member has none drawn, nor one without reinforcement
        let rafter = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::ZERO, end: DVec3::new(4.0, 0.0, 2.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        assert!(bar_drawing(&e, &rafter, &frame(&rafter).unwrap(), 20.0, 0.1, 1).is_none());
        e.reinforcement = None;
        assert!(bar_drawing(&e, &column, &f, 20.0, 0.1, 1).is_none());
    }

    #[test]
    fn the_drawing_of_a_wall_is_an_elevation_with_dimensions_and_a_text_block_on_a_sheet() {
        let mut app = App::default();
        app.new_model("Level 0");
        let id = app.add_element("Wall", None, wall()).unwrap();
        let other = app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(1.0, 6.0), base: 0.0, height: 3.0 }, thickness: 0.14, openings: Vec::new(), build_up: None })).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let [view] = app.document.sections() else { panic!() };
        // the other wall is hidden in it, the wall itself not
        let key = |id: bim_core::ElementId| crate::units::UnitKey::Element(crate::model::ElementKey { model: 0, source: id.0 });
        assert!(view.hidden.contains(&key(other)) && !view.hidden.contains(&key(id)));
        // the dimension lines lie outside it: under its foot and left of its start
        assert!(view.dimensions.iter().all(|d| d.from[1] <= 1e-9 || d.from[0] <= 1e-9), "{:?}", view.dimensions);
        assert_eq!((view.name.as_str(), view.kind, view.scale), ("Element drawing Wall 1", SectionKind::Elevation, 20.0));
        // three along its foot through the opening and its length; three up and its height
        let lengths: Vec<i64> = view.dimensions.iter().flat_map(|d| d.intervals()).map(|(_, [a,b])| ((b[0]-a[0]).hypot(b[1]-a[1]) * 1000.).round() as i64).collect();
        assert_eq!(lengths, [2800, 1200, 2000, 6000, 900, 1500, 600, 3000]);
        let text: Vec<&str> = view.notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(text, ["Wall 1", "6000 × 3000 × 140 mm", "Volume: 2.268 m³"]);
        assert!(view.crop.is_some());
        let [sheet] = app.document.sheets() else { panic!() };
        assert_eq!((sheet.name.as_str(), sheet.views.len(), sheet.views[0].scale), ("Element drawing Wall 1", 1, 20.0));
        // a second one of the same element gets a name of its own
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        assert_eq!(app.document.sections()[1].name, "Element drawing Wall 1 (2)");
    }

    #[test]
    fn a_slab_with_nets_gets_a_reinforcement_drawing_and_rows_in_the_schedule() {
        let mut app = App::default();
        app.new_model("Level 0");
        let p = DVec2::new;
        let slab = PlanarForm::Slab { outline: vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
        let level = app.work_plane().2;
        let id = app.add_element("Slab", level, Shape::Planar(PlanarDef { form: slab, thickness: 0.25, openings: Vec::new(), build_up: None })).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        assert!(app.modeller.refusal.is_none() && app.modeller.model.get(id).unwrap().nets.is_some());
        // the schedule: the bottom net's bars both ways, then the top net's
        let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").expect("the bar schedule");
        let cells: Vec<Vec<String>> = listed.rows.iter().map(|r| r.cells[1..9].iter().map(|c| c.clone().unwrap_or_default()).collect()).collect();
        assert_eq!(cells, [
            ["1", "bottom net", "10", "27", "straight", "", "", "5940"],
            ["2", "bottom net", "10", "40", "straight", "", "", "3940"],
            ["3", "top net", "8", "27", "straight", "", "", "5940"],
            ["4", "top net", "8", "40", "straight", "", "", "3940"],
        ]);
        app.select_modelled(id);
        let _ = app.update(Message::ElementDrawing(Language::English));
        let view = app.document.plans().iter().find(|v| v.name.starts_with("Reinforcement drawing")).expect("the drawing");
        let text: Vec<&str> = view.notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(&text[..4], ["(1) Ø10-150 bottom net", "(2) Ø10-150 bottom net", "(3) Ø8-150 top net", "(4) Ø8-150 top net"]);
        assert!(text.contains(&"Reinforcement: bottom Ø10-150 #, top Ø8-150 #") && text.contains(&"(2) 40 Ø10 L = 3940 straight"), "{text:?}");
        // a dot per row; the bottom bars whole lines, as long as the slab less its cover
        assert_eq!(view.shapes.iter().filter(|s| s.kind == ShapeKind::Circle).count(), 4);
        let long = |l: &&Line| (DVec2::from(l[0]).distance(DVec2::from(l[1])) - 5.94).abs() < 1e-9;
        assert_eq!(view.lines.iter().filter(long).count(), 1, "the top bar along it is dashed");
        // a top diameter of 0 takes the top net away
        app.select_modelled(id);
        app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::TopBar, "0".into());
        assert!(app.modeller.model.get(id).unwrap().nets.unwrap().top.is_none());
        assert_eq!(app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap().rows.len(), 2);
    }

    #[test]
    fn a_wall_with_nets_has_its_bars_drawn_in_its_elevation_round_its_opening() {
        let wall = wall();
        let mut e = Element::in_project(&bim_core::TileGrid::default(), "Wall", None, wall.clone());
        e.nets = Some(Default::default());
        let f = frame(&wall).unwrap();
        let Shape::Planar(def) = &wall else { panic!() };
        let d = net_drawing(&e, &wall, &f, 50.0, &def.openings, 5, ["left net", "right net", "", "", "", ""]).unwrap();
        assert!(d.notes.iter().any(|(_, t)| t == "(5) Ø10-150 left net") && d.notes.iter().any(|(_, t)| t.ends_with("right net")), "{:?}", d.notes);
        // all of it stays in the wall: 6 long, 3 high
        assert!(d.lines.iter().flatten().all(|q| q[0] > -0.1 && q[0] < 6.1 && q[1] > -0.1 && q[1] < 3.1));
        // beside the window the bars are short: more rows than the four of a wall without one
        assert!(d.notes.len() > 4, "{}", d.notes.len());
        e.nets = None;
        assert!(net_drawing(&e, &wall, &f, 50.0, &def.openings, 5, [""; 6]).is_none());
    }

    #[test]
    fn the_reinforcement_tool_reinforces_what_is_clicked_and_esc_lets_it_go() {
        let mut app = App::default();
        app.new_model("Level 0");
        let level = app.work_plane().2;
        let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
        let id = app.add_element("Beam", level, beam).unwrap();
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
        app.camera.ortho = true;
        app.camera.target = glam::Vec3::ZERO;
        app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
        let _ = app.update(Message::RebarTool(crate::app::rebar::RebarTool::Usual));
        assert!(app.modeller.rebar_tool.is_some() && !app.selecting());
        let (x, y) = app.on_screen(DVec3::new(3.0, 0.0, 3.0), 1000.0, 800.0).unwrap();
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        assert!(app.modeller.model.get(id).unwrap().reinforcement.is_some(), "the beam clicked is reinforced");
        assert!(app.modeller.rebar_tool.is_some(), "the tool stays on");
        // a second click leaves it as it is
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
        assert_eq!(app.modeller.model.get(id).unwrap().reinforcement, Some(Default::default()));
        let _ = app.update(Message::Escape);
        assert!(app.modeller.rebar_tool.is_none() && app.selecting());
    }
}
