#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::rebar::*;
use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::reinforcement::{Extra, LineForm};
use bim_core::{PlanarDef, Shape};
use glam::{DVec2, DVec3, Vec3};
use openaec_ui::Language;


use suite_modeller::element_props::ElementField;

use crate::app::Message;

use crate::viewport::Navigate;

use bim_core::{LinearDef, ProfileDef};

/// A new model seen from the top, 10 px per metre, with a beam of 300 × 500 from (0, 0) to
/// (6, 0) and a slab of 6 × 4 from (0, 2), 250 thick.
pub fn model() -> (App, bim_core::ElementId, bim_core::ElementId) {
    let mut app = App::default();
    app.new_model("Level 0");
    let level = app.work_plane().2;
    let beam = Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(0.0, 0.0, 3.0), end: DVec3::new(6.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 });
    let beam = app.add_element("Beam", level.clone(), beam).unwrap();
    let p = DVec2::new;
    let slab = PlanarForm::Slab { outline: vec![p(0.0, 2.0), p(6.0, 2.0), p(6.0, 6.0), p(0.0, 6.0)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
    let slab = app.add_element("Slab", level, Shape::Planar(PlanarDef { form: slab, thickness: 0.25, openings: Vec::new(), build_up: None })).unwrap();
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    (app, beam, slab)
}

pub fn click(app: &mut App, at: DVec3) {
    let (x, y) = app.on_screen(at, 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: 1000.0, height: 800.0, add: false }));
}

pub fn hover(app: &mut App, at: DVec3) {
    let (x, y) = app.on_screen(at, 1000.0, 800.0).unwrap();
    let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: 1000.0, height: 800.0 }));
}

#[test]
fn a_section_shows_the_bars_it_cuts_as_circles_and_those_beyond_as_lines() {
    let (mut app, beam, slab) = model();
    let _ = app.update(Message::RebarTool(RebarTool::Usual));
    click(&mut app, DVec3::new(1.0, 0.0, 3.25));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    let (r, nets) = (app.modeller.model.get(beam).unwrap().reinforcement.unwrap(), app.modeller.model.get(slab).unwrap().nets);
    assert!(nets.is_some());
    let long = |s: &crate::drawing::Segment| (s[0][0] - s[1][0]).hypot(s[0][1] - s[1][1]);
    // across the beam: a circle as thick as it is for every bar, and the stirrups beyond the
    // plane as the four sides of one rectangle, all inside the beam's section
    let signs = app.rebar_signs([2.0, -1.0], [2.0, 1.0], 10.0);
    let bars = (r.top.count + r.bottom.count) as usize;
    assert_eq!(signs.rounds.len(), bars);
    assert!(signs.rounds.iter().all(|c| [r.top.diameter, r.bottom.diameter].iter().any(|d| (f64::from(c.radius) * 2.0 - d).abs() < 1e-6)));
    let sides: Vec<_> = signs.lines.iter().filter(|s| long(s) > 0.1).collect();
    assert!(!sides.is_empty() && sides.len() % 4 == 0, "{}", sides.len());
    assert!(signs.lines.iter().flatten().chain(signs.rounds.iter().map(|c| &c.at)).all(|p| (0.85..=1.15).contains(&p[0]) && (2.75..=3.25).contains(&p[1])), "inside 300 × 500 round (1, 3)");
    // along the slab's short side: the bars along the cut as lines over its width, those
    // across as circles, all within its thickness
    let signs = app.rebar_signs([3.0, 1.0], [3.0, 7.0], 10.0);
    assert!(signs.lines.iter().any(|s| long(s) > 3.5) && signs.rounds.len() >= 2 * 20);
    assert!(signs.lines.iter().flatten().chain(signs.rounds.iter().map(|c| &c.at)).all(|p| (1.0..=5.0).contains(&p[0]) && (-0.25..=0.0).contains(&p[1])));
    // the section's drawing has the signs with its cut lines, and the beam's cut face whole
    app.new_section([2.0, -1.0], [2.0, 1.0], "Section");
    let path = app.document.sections()[0].path.clone();
    app.cut_view(&path);
    let cut = app.cuts.get(&path).expect("cut").clone();
    assert!(cut.rounds.len() >= bars);
    // drawn so small that they would run together it has none, on a sheet of that scale too;
    // unless they are switched on in it
    let sheet = app.document.add_sheet("Section");
    app.document.place_plan(&sheet, &path).unwrap();
    for (scale, shown) in [(100.0, false), (50.0, true), (100.0, false)] {
        app.scale_placed_view(&sheet, 0, scale);
        assert_eq!(app.document.view_scale(&path), Some(scale));
        app.cut_view(&path);
        assert_eq!(!app.cuts[&path].rounds.is_empty(), shown, "1 : {scale}");
        // (a layer with very many bars is in parts)
        assert_eq!(app.discipline_default(&path, "IfcPile › IfcReinforcingBar (part 2/4)", false), shown, "1 : {scale}");
    }
    app.scale_placed_view(&sheet, 0, 50.0);
    let faces: Vec<_> = cut.fills.iter().filter(|f| f.element == Some(beam.0)).collect();
    assert!(faces.len() == 1 && faces[0].loops.len() == 1, "{:?}", faces.iter().map(|f| (f.part, f.loops.len(), f.rows.len())).collect::<Vec<_>>());
    // of no material told, with bars in it: it is cut as concrete
    let scene = app.model.clone().unwrap();
    assert!(scene.element_props(beam.0).iter().any(|(k, v)| k == "Material" && v == "Reinforced concrete"));
    assert_eq!(crate::hatching::kind_of(&scene, faces[0].layer, Some(beam.0)), crate::hatching::kind_in("concrete").unwrap());
    // a section that goes right through a stirrup: the beam's cut face is whole there too
    let at = r.stirrups_in(6.0, &[])[5].0;
    app.new_section([at, -1.0], [at, 1.0], "Section");
    let path = app.document.sections()[1].path.clone();
    app.cut_view(&path);
    let cut = app.cuts.get(&path).expect("cut").clone();
    let faces: Vec<_> = cut.fills.iter().filter(|f| f.element == Some(beam.0)).collect();
    assert!(faces.len() == 1 && faces[0].loops.len() == 1, "{:?}", faces.iter().map(|f| (f.part, f.loops.len(), f.rows.len())).collect::<Vec<_>>());
    // a section that goes through nothing reinforced shows none
    assert!(app.rebar_signs([10.0, -1.0], [10.0, 1.0], 10.0) == Default::default());
}

#[test]
fn a_face_that_is_clicked_gets_the_cover_chosen_and_the_nets_lie_inside_it() {
    use bim_core::reinforcement::Cover;
    let (mut app, beam, slab) = model();
    // the usual nets lie 30 inside every face
    let _ = app.update(Message::RebarTool(RebarTool::Usual));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    let nets = |app: &App| app.modeller.model.get(slab).unwrap().nets.unwrap();
    let highest = |app: &App| {
        let e = app.modeller.model.get(slab).unwrap();
        let bim_core::Shape::Planar(p) = e.shape_in_project(&app.modeller.model.grid) else { panic!("a slab") };
        nets(app).lines(&p, &[], &[], &e.covers()).unwrap().iter().map(|l| l.a.z + l.diameter / 2.0).fold(f64::MIN, f64::max)
    };
    assert!(nets(&app).cover.is_none() && (highest(&app) + 0.03).abs() < 1e-9);
    // the Cover tool, 45 typed: a click on the slab seen from above is its top
    let _ = app.update(Message::RebarTool(RebarTool::Cover));
    let _ = app.update(Message::CoverDepth("45".into()));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    let cover = |app: &App| app.modeller.model.get(slab).unwrap().covers();
    assert_eq!(cover(&app), Cover { top: 0.045, ..Cover::default() });
    assert!((highest(&app) + 0.045).abs() < 1e-9 && app.modeller.rebar_tool == Some(RebarTool::Cover), "the tool stays on");
    // what is no cover gives none, and a beam has no faces for it
    let _ = app.update(Message::CoverDepth("x".into()));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    let _ = app.update(Message::CoverDepth("50".into()));
    click(&mut app, DVec3::new(1.0, 0.0, 3.25));
    assert!(cover(&app).top == 0.045 && app.modeller.model.get(beam).unwrap().cover.is_none());
    // seen from the front: its side, the first of its outline
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Front);
    app.camera.ortho = true;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    // (the slab is selected, but its handles make way: they would take the click)
    app.select_modelled(slab);
    assert!(app.handles_shown().is_none_or(|h| h.is_empty()));
    click(&mut app, DVec3::new(3.0, 2.0, -0.12));
    assert_eq!(cover(&app).sides, [(0, 0.05)]);
    // one step of undo takes it back
    let _ = app.update(Message::Undo);
    assert!(cover(&app).sides.is_empty() && cover(&app).top == 0.045);
    let _ = app.update(Message::Redo);
    // typed in the properties; a cover the nets do not fit in is refused
    app.select_modelled(slab);
    app.type_element_field(ElementField::CoverSides, "0,035".into());
    app.type_element_field(ElementField::CoverBottom, "0,3".into());
    assert!(cover(&app).side == 0.035 && cover(&app).bottom == 0.03 && app.modeller.refusal.is_some());
    let _ = app.update(Message::CoverSideClear(0));
    assert!(cover(&app).sides.is_empty());
    // the nets given a cover of their own go by that, and back again
    let _ = app.update(Message::CoverOwn(true));
    app.type_element_field(ElementField::Cover, "0,06".into());
    assert!(nets(&app).cover == Some(0.06) && (highest(&app) + 0.06).abs() < 1e-9 && cover(&app).top == 0.045);
    let _ = app.update(Message::CoverOwn(false));
    assert!(nets(&app).cover.is_none() && (highest(&app) + 0.045).abs() < 1e-9);
    // it is shown with the element's properties
    let scene = app.model.clone().unwrap();
    assert!(scene.element_props(slab.0).iter().any(|(k, v)| k == "Cover" && v == "top 45, bottom 30, sides 35"));
}

#[test]
fn area_reinforcement_is_drawn_on_a_slab_picked_changed_and_taken_away_as_an_object() {
    use crate::app::rebar::{AreaField, AreaMessage};
    use bim_core::reinforcement::{BarArea, BarKind, Frame};
    let l = Language::English;
    let (mut app, beam, slab) = model();
    app.modeller.in_modeller = true;
    let _ = app.update(Message::RebarTool(RebarTool::Usual));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    let e = |app: &App| app.modeller.model.get(slab).unwrap().clone();
    let rows = |app: &App| suite_modeller::element_props::bars_of(&app.modeller.model, &e(app)).unwrap().unwrap();
    let base = rows(&app);
    // the tool takes no beam; on a slab it opens a sketch, the first corner where it is clicked
    let _ = app.update(Message::RebarTool(RebarTool::Area));
    click(&mut app, DVec3::new(1.0, 0.0, 3.25));
    assert!(app.modeller.sketch.is_none() && app.modeller.model.get(beam).unwrap().bar_areas.is_empty());
    click(&mut app, DVec3::new(2.0, 4.0, 0.0));
    let draw = |app: &mut App, a: DVec2, b: DVec2| {
        let sketch = app.modeller.sketch.as_mut().expect("a sketch");
        assert!(sketch.bars.is_some_and(|(id, _)| id == slab));
        sketch.segments = suite_modeller::sketch::rectangle(a, b).to_vec();
        sketch.first = None;
        let _ = app.update(Message::EditMode);
    };
    assert!(app.modeller.sketch.as_ref().is_some_and(|s| s.first.is_some()));
    // one beside the slab is refused, and the sketch stays open
    draw(&mut app, DVec2::new(20.0, 20.0), DVec2::new(22.0, 22.0));
    assert!(app.modeller.sketch.is_some() && app.modeller.refusal.is_some() && e(&app).bar_areas.is_empty());
    draw(&mut app, DVec2::new(1.0, 3.0), DVec2::new(3.0, 5.0));
    assert!(app.modeller.sketch.is_none() && app.modeller.refusal.is_none());
    let area = |app: &App| e(app).bar_areas[0].clone();
    assert!(e(&app).bar_areas.len() == 1 && (area(&app).surface() - 4.0).abs() < 1e-9 && app.picked_area() == Some(0));
    // the nets of the slab are as they were, its own bars come after them
    assert_eq!(rows(&app)[..base.len()], base[..]);
    assert!(rows(&app)[base.len()..].iter().all(|r| r.area == Some(0)));
    let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
    assert!(listed.rows.last().unwrap().cells.iter().flatten().any(|c| c.contains(&area(&app).name)));
    // one step of undo, and back
    let _ = app.update(Message::Undo);
    assert!(e(&app).bar_areas.is_empty() && app.picked_area().is_none());
    let _ = app.update(Message::Redo);
    // a click selects the slab, a second one in the area the area, one beside it the slab again
    app.sel.clear();
    app.selection_changed();
    click(&mut app, DVec3::new(2.0, 4.0, 0.0));
    assert!(app.defined().is_some_and(|e| e.id == slab) && app.picked_area().is_none());
    click(&mut app, DVec3::new(2.0, 4.0, 0.0));
    assert_eq!(app.picked_area(), Some(0));
    assert!(app.handles_shown().is_none_or(|h| h.is_empty()));
    click(&mut app, DVec3::new(5.0, 4.0, 0.0));
    assert!(app.defined().is_some_and(|e| e.id == slab) && app.picked_area().is_none());
    // its sizes, typed in millimetres; a net goes with a diameter of 0, but not the last one
    let _ = app.update(Message::Area(AreaMessage::Pick(slab, 0), l));
    let kind = |app: &mut App, of: AreaField, typed: &str| app.type_element_field(ElementField::Area(0, of), typed.into());
    kind(&mut app, AreaField::BottomBar, "16");
    kind(&mut app, AreaField::BottomSpacing, "100");
    kind(&mut app, AreaField::TopBar, "0");
    kind(&mut app, AreaField::BottomBar, "0");
    kind(&mut app, AreaField::Name, "Column strip");
    assert!(area(&app).top.is_none() && area(&app).bottom.is_some_and(|n| (n.diameter, n.spacing) == (0.016, 0.1)) && area(&app).name == "Column strip");
    // what does not fit is refused
    kind(&mut app, AreaField::Cover, "240");
    assert!(area(&app).cover.is_none() && app.modeller.refusal.is_some());
    // instead of the net below, lapped by the rules: the bars there are its own
    let _ = app.update(Message::Area(AreaMessage::Instead(0, true), l));
    let _ = app.update(Message::Area(AreaMessage::Lap(0), l));
    assert!(area(&app).instead && area(&app).beyond > 0.4 && area(&app).beyond < 1.5);
    let below = |rows: &[bim_core::reinforcement::BarRow]| rows.iter().filter(|r| r.kind == BarKind::NetBottom && r.area.is_none()).map(|r| r.length * f64::from(r.count)).sum::<f64>();
    assert!(below(&rows(&app)) < below(&base) - 40.0);
    // its outline again as a sketch
    let _ = app.update(Message::Area(AreaMessage::Outline(0), l));
    assert_eq!(app.modeller.sketch.as_ref().map(|s| s.segments.len()), Some(4));
    draw(&mut app, DVec2::new(1.0, 3.0), DVec2::new(4.0, 5.0));
    assert!((area(&app).surface() - 6.0).abs() < 1e-9 && area(&app).name == "Column strip" && e(&app).bar_areas.len() == 1);
    // mirrored with its slab it lies at the other side, and a file keeps it
    let shape = |app: &App| match e(app).shape_in_project(&app.modeller.model.grid) { Shape::Planar(p) => p.form, _ => panic!("a slab") };
    let written = serde_json::to_value(e(&app)).unwrap();
    assert_eq!(serde_json::from_value::<bim_core::Element>(written).unwrap().bar_areas, e(&app).bar_areas);
    assert!(area(&app).placed(&shape(&app)).iter().all(|p| p.x > 0.99 && p.x < 4.01) && Frame::of(&shape(&app)).is_some());
    // Esc goes back to the slab, Delete takes the area and not its slab
    let _ = app.update(Message::Area(AreaMessage::Pick(slab, 0), l));
    let _ = app.update(Message::Escape);
    assert!(app.picked_area().is_none() && app.defined().is_some_and(|e| e.id == slab));
    let _ = app.update(Message::Area(AreaMessage::Pick(slab, 0), l));
    let _ = app.update(Message::DeletePicked);
    assert!(e(&app).bar_areas.is_empty() && rows(&app) == base);
    // a slab with an area alone is reinforced too
    let mut alone = e(&app);
    alone.nets = None;
    alone.bar_areas = vec![BarArea::new("Area 1", vec![DVec2::ZERO, DVec2::new(2.0, 0.0), DVec2::new(2.0, 2.0)])];
    app.modeller.model.replace(alone).unwrap();
    assert!(!rows(&app).is_empty() && app.modeller.model.evaluate(slab).unwrap().len() > 10);
}

#[test]
fn what_is_drawn_in_a_slab_is_mirrored_with_it() {
    use bim_core::reinforcement::BarArea;
    let (mut app, _, slab) = model();
    let mut e = app.modeller.model.get(slab).unwrap().clone();
    e.bar_areas = vec![BarArea::new("Area 1", vec![DVec2::new(1.0, 1.0), DVec2::new(2.0, 1.0), DVec2::new(2.0, 3.0), DVec2::new(1.0, 3.0)])];
    app.modeller.model.replace(e).unwrap();
    // over the line x = 10: what lay from 1 to 2 lies from 18 to 19
    app.select_modelled(slab);
    app.transform_elements_alone(&[slab], &suite_modeller::transform::Map::Flip { on: DVec2::new(10.0, 0.0), along: DVec2::Y }, false);
    let e = app.modeller.model.get(slab).unwrap();
    let Shape::Planar(p) = e.shape_in_project(&app.modeller.model.grid) else { panic!("a slab") };
    let ring = e.bar_areas[0].placed(&p.form);
    let (lo, hi) = ring.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    assert!(lo.distance(DVec2::new(18.0, 3.0)) < 1e-9 && hi.distance(DVec2::new(19.0, 5.0)) < 1e-9, "{lo} {hi}");
}

#[test]
fn with_the_dutch_extension_a_face_gets_the_cover_its_exposure_class_asks() {
    use bim_core::reinforcement::{detailing::Detailing, CoverFace};
    let (mut app, _, slab) = model();
    app.modeller.netherlands = true;
    let _ = app.update(Message::RebarTool(RebarTool::Usual));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    let e = |app: &App| app.modeller.model.get(slab).unwrap().clone();
    // XC4 on top of a slab of C30/37 for 50 years: S4, 30 + 5
    let _ = app.update(Message::RebarTool(RebarTool::Cover));
    let _ = app.update(Message::CoverClass("XC4".into()));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    let cover = e(&app).covers();
    assert_eq!((cover.top, cover.bottom, cover.class_at(CoverFace::Top)), (0.035, 0.03, Some("XC4")));
    let short = |app: &App| app.dutch_covers(&e(app)).iter().map(|(face, _, asked, short)| (*face, asked.structural_class, asked.nominal, *short)).collect::<Vec<_>>();
    assert_eq!(short(&app), [(CoverFace::Top, 4, 35.0, false)]);
    // made for 100 years it asks more, and the face is told to be short of it
    let rules = app.document.bar_rules();
    let _ = app.update(Message::BarRules(Detailing { life: 100.0, ..rules }));
    assert_eq!(short(&app), [(CoverFace::Top, 6, 45.0, true)]);
    app.select_modelled(slab);
    let _ = app.update(Message::CoverByClass);
    assert!(e(&app).covers().top == 0.045 && !short(&app)[0].3);
    // the conditions are kept with the project
    assert!(serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap().contains(r#""life":100.0"#));
    // stronger concrete of the slab itself asks a class less
    let mut strong = e(&app);
    strong.grade = Some("C40/50".into());
    app.modeller.model.replace(strong).unwrap();
    assert_eq!(short(&app), [(CoverFace::Top, 5, 40.0, false)]);
    // a cover typed for the tool gives a face no class; without the extension a class is not used
    let _ = app.update(Message::CoverDepth("50".into()));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    assert!(e(&app).covers().top == 0.05 && e(&app).covers().classes.is_empty());
    app.modeller.netherlands = false;
    let _ = app.update(Message::CoverClass("XC4".into()));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    assert!(e(&app).covers().top == 0.05 && e(&app).covers().classes.is_empty());
}

#[test]
fn after_the_first_click_the_preview_runs_to_the_cursor() {
    let (mut app, _, _) = model();
    let ink = iced::Color::BLACK;
    // no preview before a click, nor for the tool that takes one click
    let _ = app.update(Message::RebarTool(RebarTool::Stirrups));
    hover(&mut app, DVec3::new(1.0, 0.0, 3.25));
    assert!(app.rebar_overlay(ink).is_none() && app.placing_overlay(ink).is_none());
    // a stretch of stirrups: a ring for each, and beside the cursor how many and where
    click(&mut app, DVec3::new(0.5, 0.0, 3.25));
    assert!(app.rebar_overlay(ink).is_none(), "the cursor has not moved yet");
    hover(&mut app, DVec3::new(1.5, 0.0, 3.25));
    let overlay = app.placing_overlay(ink).unwrap();
    assert_eq!(overlay.readout.as_deref(), Some("11 × Ø8-100 · x = 500-1500"));
    assert!(overlay.faces.len() == 11 && overlay.faces.iter().all(|f| f[0].len() == 4), "{}", overlay.faces.len());
    assert!((overlay.points[0].x - 0.5).abs() < 1e-6 && (overlay.cursor.x - 1.5).abs() < 1e-6);
    // Esc drops the first click and its preview
    let _ = app.update(Message::Escape);
    assert!(app.rebar_overlay(ink).is_none() && app.modeller.rebar_at.is_none());
    // a line of hairpins in the slab: the line, and three lines for every hairpin
    let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
    click(&mut app, DVec3::new(1.0, 2.0, 0.0));
    hover(&mut app, DVec3::new(4.0, 2.0, 0.0));
    let overlay = app.placing_overlay(ink).unwrap();
    assert_eq!(overlay.readout.as_deref(), Some("20 × Ø8-150 · 3000 mm"));
    assert_eq!(overlay.faces.len(), 1 + 3 * 20);
    // the second click draws it, and the preview is gone
    click(&mut app, DVec3::new(4.0, 2.0, 0.0));
    assert!(app.rebar_overlay(ink).is_none() && app.modeller.rebar_at.is_none());
}

#[test]
fn two_clicks_on_a_beam_draw_stirrups_or_bars_over_a_stretch() {
    let (mut app, beam, _) = model();
    let _ = app.update(Message::RebarTool(RebarTool::Stirrups));
    click(&mut app, DVec3::new(0.0, 0.0, 3.25));
    // the beam had no reinforcement: it gets its usual one, and the stretch starts
    assert!(app.modeller.model.get(beam).unwrap().reinforcement.is_some() && app.modeller.rebar_on == Some(beam));
    click(&mut app, DVec3::new(1.5, 0.0, 3.25));
    let e = app.modeller.model.get(beam).unwrap().clone();
    let [Extra::Stirrups { from, to, diameter, spacing, .. }] = e.extras[..] else { panic!("{:?}", e.extras) };
    assert!(from.abs() < 1e-9 && (to - 1.5).abs() < 1e-9 && diameter == 0.008 && spacing == 0.1, "{from} {to}");
    assert!(app.modeller.rebar_tool == Some(RebarTool::Stirrups) && app.modeller.rebar_on.is_none(), "the tool stays on for the next");
    // bars over the middle
    let _ = app.update(Message::RebarTool(RebarTool::Bars));
    click(&mut app, DVec3::new(4.0, 0.0, 3.25));
    click(&mut app, DVec3::new(2.0, 0.0, 3.25));
    let e = app.modeller.model.get(beam).unwrap().clone();
    assert_eq!(e.extras[1], Extra::Bars { from: 2.0, to: 4.0, count: 2, diameter: 0.016, top: false, sort: None });
    // the schedule lists them: the usual stirrups past the stretch, the stretch, the bars
    let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
    let cells: Vec<Vec<String>> = listed.rows.iter().map(|r| r.cells[1..5].iter().map(|c| c.clone().unwrap_or_default()).collect()).collect();
    assert_eq!(cells[2..], [["3", "stirrup", "8", "30"], ["4", "stirrups", "8", "15"], ["5", "additional bars", "16", "2"]]);
    // its sizes are typed in the properties; what does not fit is refused and told
    app.select_modelled(beam);
    app.type_element_field(ElementField::ExtraAmount(0), "0,075".into());
    app.type_element_field(ElementField::ExtraAmount(1), "9".into());
    let e = app.modeller.model.get(beam).unwrap().clone();
    assert!(matches!(e.extras[0], Extra::Stirrups { spacing, .. } if spacing == 0.075) && matches!(e.extras[1], Extra::Bars { count: 2, .. }));
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::BarsDoNotFit));
    // on top, and taken away again
    let _ = app.update(Message::ExtraForm(1));
    assert!(matches!(app.modeller.model.get(beam).unwrap().extras[1], Extra::Bars { top: true, .. }));
    let _ = app.update(Message::ExtraRemove(0));
    assert_eq!(app.modeller.model.get(beam).unwrap().extras.len(), 1);
    // Esc drops the first click, then lets the tool go
    click(&mut app, DVec3::new(1.0, 0.0, 3.25));
    assert!(app.modeller.rebar_on.is_some());
    let _ = app.update(Message::Escape);
    assert!(app.modeller.rebar_on.is_none() && app.modeller.rebar_tool.is_some());
    let _ = app.update(Message::Escape);
    assert!(app.modeller.rebar_tool.is_none());
}

#[test]
fn two_clicks_on_a_slab_draw_a_line_with_hairpins_shown_in_its_drawing() {
    let (mut app, _, slab) = model();
    let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
    // along its first edge, a little inside it
    click(&mut app, DVec3::new(1.5, 2.0, 0.0));
    click(&mut app, DVec3::new(4.5, 2.0, 0.0));
    let e = app.modeller.model.get(slab).unwrap().clone();
    assert!(e.nets.is_some(), "the slab gets its nets first");
    let [Extra::Line { a, b, diameter, spacing, length, form, .. }] = e.extras[..] else { panic!("{:?} {:?}", e.extras, app.modeller.refusal) };
    assert!((a - DVec2::new(1.5, 0.0)).length() < 0.02 && (b - DVec2::new(4.5, 0.0)).length() < 0.02, "{a} {b}");
    assert_eq!((diameter, spacing, length, form), (0.008, 0.15, 0.6, LineForm::Hairpin));
    // 2.94 of line takes 20 hairpins: a row of the schedule, and in the model three rods each
    let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
    let last: Vec<String> = listed.rows.last().unwrap().cells[1..9].iter().map(|c| c.clone().unwrap_or_default()).collect();
    // (cut to its centre line: legs of 600 from the middle of the bar that joins them, 146 apart;
    // each of the two bends, of radius 20, takes 2 × 20 off and puts a quarter circle of 31.4 back)
    assert_eq!(last, ["5", "hairpins", "8", "20", "hairpin", "600", "146", "1329"]);
    // the drawing names them at the line
    app.select_modelled(slab);
    let _ = app.update(Message::ElementDrawing(Language::English));
    let view = app.document.plans().iter().find(|v| v.name.starts_with("Reinforcement drawing")).expect("the drawing");
    assert!(view.notes.iter().any(|n| n.text == "(5) hairpins Ø8-150"), "{:?}", view.notes.iter().map(|n| &n.text).collect::<Vec<_>>());
    // made straight bars on top with the button, longer, and listed so
    app.select_modelled(slab);
    let _ = app.update(Message::ExtraForm(0));
    app.type_element_field(ElementField::ExtraLength(0), "1,2".into());
    assert!(matches!(app.modeller.model.get(slab).unwrap().extras[0], Extra::Line { form: LineForm::Top, length, .. } if length == 1.2));
    // the stirrups tool draws nothing in a slab
    let _ = app.update(Message::RebarTool(RebarTool::Stirrups));
    click(&mut app, DVec3::new(3.0, 4.0, 0.0));
    assert!(app.modeller.rebar_on.is_none());
}

#[test]
fn a_line_with_hairpins_starts_and_ends_on_the_very_points_given() {
    let (mut app, _, slab) = model();
    app.modeller.in_modeller = true;
    app.annotates = true;
    // the tool with its points in metres: taken as given, no snap and no rounding
    let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
    assert_eq!(app.place_model_point(1.503, 2.104, None, None).unwrap()["started"], true);
    assert_eq!(app.place_model_point(4.507, 2.104, None, None).unwrap()["extras"], 1);
    // on the very corner of the slab, where nothing is hit on the screen
    let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) = app.modeller.model.get(slab).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    let (from, to) = (outline[3], outline[0]);
    let _ = app.update(Message::Escape);
    let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
    app.select_modelled(slab);
    if app.modeller.rebar_tool.is_none() {
        let _ = app.update(Message::RebarTool(RebarTool::Hairpins));
    }
    assert_eq!(app.place_model_point(from.x, from.y, None, None).unwrap()["started"], true);
    assert_eq!(app.place_model_point(to.x, to.y, None, None).unwrap()["extras"], 2);
    let Extra::Line { a, b, .. } = app.modeller.model.get(slab).unwrap().extras[0] else { panic!() };
    assert!((a - DVec2::new(1.503, 0.104)).length() < 1e-6 && (b - DVec2::new(4.507, 0.104)).length() < 1e-6, "{a} {b}");
}

#[test]
fn beams_are_tied_to_the_slab_over_them_with_one_button_in_one_step() {
    use bim_core::{LinearDef, ProfileDef};
    let (mut app, _, slab) = model();
    let Shape::Planar(def) = app.modeller.model.get(slab).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
    let PlanarForm::Slab { top, .. } = def.form else { panic!() };
    let foot = top - def.total_thickness();
    let mut beam = |y: f64, z: f64| {
        let shape = Shape::Linear(LinearDef { start: DVec3::new(1.0, y, z), end: DVec3::new(5.0, y, z), profile: ProfileDef::Rectangle { width: 0.4, height: 0.6 }, roll: 0.0, role: Default::default() });
        let id = app.add_element("Beam", None, shape).unwrap();
        app.select_modelled(id);
        let _ = app.update(Message::Reinforce(true));
        id
    };
    // one under the slab, one a metre lower
    let (under, low) = (beam(3.0, foot - 0.3), beam(4.0, foot - 1.3));
    app.keep_model_history();
    let before = app.modeller.model.len();
    app.select_modelled(low);
    let _ = app.update(Message::TieToSlab);
    assert_eq!(app.modeller.model.len(), before, "no slab lies on it");
    app.select_modelled(under);
    let _ = app.update(Message::TieToSlab);
    let ties: Vec<_> = app.modeller.model.iter().filter(|e| e.hairpin_leg() == Some(0.45)).cloned().collect();
    assert_eq!((ties.len(), app.modeller.model.len()), (8, before + 8), "one per half metre");
    for t in &ties {
        let Shape::Linear(l) = t.shape_in_project(&app.modeller.model.grid) else { panic!() };
        assert!((l.start.distance(l.end) - 0.22).abs() < 1e-9 && l.start.z < top - 0.03 && l.start.z > foot);
    }
    // a second press adds none; one undo takes them all away
    let _ = app.update(Message::TieToSlab);
    assert_eq!(app.modeller.model.len(), before + 8);
    app.keep_model_history();
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.len(), before);
}

#[test]
fn starter_bars_and_head_hairpins_given_to_a_wall_are_one_undo_step_each() {
    let (mut app, _, slab) = model();
    // a wall along the first edge of the slab, standing on it
    let level = app.work_plane().2;
    let wall = PlanarForm::Wall { start: DVec2::new(0.0, 2.0), end: DVec2::new(6.0, 2.0), base: 0.0, height: 3.0 };
    let wall = app.add_element("Wall", level, Shape::Planar(PlanarDef { form: wall, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    // the wall itself is a step of its own, before the starters
    let _ = app.update(Message::Escape);
    app.select_modelled(wall);
    let _ = app.update(Message::AddStarters);
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    let e = app.modeller.model.get(wall).unwrap().clone();
    // the wall gets its usual nets first; the slab leg points into the slab, to the left of the wall
    assert!(e.nets.is_some());
    assert_eq!(e.extras, [Extra::Starters { diameter: 0.008, spacing: 0.1, up: 0.9, into: 0.8, left: true, floor: 0, sort: None }]);
    // they are listed with the bars of the wall: 60 of 1700, and rods stand in the model
    let listed = app.schedules.iter().find(|s| s.name == "Bar schedule").unwrap();
    let last: Vec<String> = listed.rows.last().unwrap().cells[1..9].iter().map(|c| c.clone().unwrap_or_default()).collect();
    assert_eq!(last, ["5", "starters", "8", "60", "starter", "900", "800", "1691"]);
    // one undo takes the starters and the nets given with them away together
    let _ = app.update(Message::Undo);
    app.select_modelled(wall);
    let e = app.modeller.model.get(wall).unwrap();
    assert!(e.extras.is_empty() && e.nets.is_none());
    let _ = app.update(Message::Redo);
    app.select_modelled(wall);
    assert_eq!(app.modeller.model.get(wall).unwrap().extras.len(), 1);
    // hairpins over its head, a step of their own
    let _ = app.update(Message::AddHeadHairpins);
    assert!(matches!(app.modeller.model.get(wall).unwrap().extras[..], [Extra::Starters { .. }, Extra::HeadHairpins { diameter, spacing, leg, sort: None }] if diameter == 0.008 && spacing == 0.1 && leg == 0.3));
    let _ = app.update(Message::Undo);
    app.select_modelled(wall);
    assert_eq!(app.modeller.model.get(wall).unwrap().extras.len(), 1);
    let _ = app.update(Message::Redo);
    app.select_modelled(wall);
    // their sizes are typed in the properties, one step each, and the starters point the other way
    app.type_element_field(ElementField::ExtraLength(0), "1".into());
    app.type_element_field(ElementField::ExtraInto(0), "0,6".into());
    assert!(matches!(app.modeller.model.get(wall).unwrap().extras[0], Extra::Starters { up, into, .. } if up == 1.0 && into == 0.6));
    let _ = app.update(Message::ExtraForm(0));
    assert!(matches!(app.modeller.model.get(wall).unwrap().extras[0], Extra::Starters { left: false, .. }));
    // taken away, one step, and back
    let _ = app.update(Message::ExtraRemove(0));
    assert!(matches!(app.modeller.model.get(wall).unwrap().extras[..], [Extra::HeadHairpins { .. }]));
    let _ = app.update(Message::Undo);
    app.select_modelled(wall);
    assert!(matches!(app.modeller.model.get(wall).unwrap().extras[0], Extra::Starters { left: false, .. }));
    // a slab is no wall: it gets none
    app.select_modelled(slab);
    let _ = app.update(Message::AddStarters);
    assert!(app.modeller.model.get(slab).unwrap().extras.is_empty());
}

#[test]
fn starters_go_into_each_floor_a_wall_meets_also_one_that_ends_against_it() {
    let mut app = App::default();
    app.new_model("Level 0");
    let floor = |y0: f64, y1: f64, top: f64| {
        let outline = [(0.0, y0), (6.0, y0), (6.0, y1), (0.0, y1)].map(|(x, y)| DVec2::new(x, y)).to_vec();
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None })
    };
    // a wall on the lowest floor, and a higher one that ends against its left face
    app.add_element("Lowest", None, floor(-1.0, 4.0, 0.0)).unwrap();
    let high = app.add_element("High", None, floor(0.1, 4.0, 1.5)).unwrap();
    let wall = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 };
    let wall = app.add_element("Wall", None, Shape::Planar(PlanarDef { form: wall, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(wall);
    let _ = app.update(Message::AddStarters);
    let _ = app.update(Message::AddStarters);
    let of = |app: &App| app.modeller.model.get(wall).unwrap().extras.iter().map(|x| if let Extra::Starters { floor, left, .. } = x { (*floor, *left) } else { panic!() }).collect::<Vec<_>>();
    assert_eq!(of(&app), [(0, true), (1, true)], "{:?}", app.modeller.refusal);
    // the lying legs of the second lie in the high floor, its other legs in the wall above it
    let legs = |app: &App| {
        let e = app.modeller.model.get(wall).unwrap();
        let Shape::Planar(def) = &e.shape else { panic!() };
        let bars = e.nets.unwrap().bent(def, &[], &e.extras, &app.modeller.model.footings_of(e), &e.covers()).unwrap();
        bars.into_iter().filter(|b| b.extra == 1).map(|b| b.path).collect::<Vec<_>>()
    };
    for path in legs(&app) {
        assert!((1.25..1.5).contains(&path[1].y) && path[1].y == path[2].y && path[2].x > 0.1, "{path:?}");
        assert!(path[0].x.abs() < 0.1 && (path[0].y - path[1].y - 0.9).abs() < 1e-9, "{path:?}");
    }
    assert!(!legs(&app).is_empty());
    // the floor moved: they go with it
    app.transform_elements(&[high], &suite_modeller::transform::Map::Shift(DVec3::new(0.0, 0.0, 0.3)), false);
    assert!(legs(&app).iter().all(|p| (1.55..1.8).contains(&p[1].y)));
    // the button goes on to the next floor; the high one lies on one side only
    app.select_modelled(wall);
    let _ = app.update(Message::ExtraForm(1));
    assert_eq!(of(&app)[1], (0, true));
    let _ = app.update(Message::ExtraForm(1));
    assert_eq!(of(&app)[1], (0, false));
    let _ = app.update(Message::ExtraForm(1));
    assert_eq!(of(&app)[1], (1, true));
    // a wall that meets no floor there any more keeps them, in the first
    app.select_modelled(high);
    let _ = app.update(Message::DeletePicked);
    assert!(legs(&app).iter().all(|p| p[1].y < 0.0));
}

#[test]
fn a_plan_shows_the_bars_it_cuts_once_that_is_switched_on() {
    use crate::drawing::view_look::Field;
    let (mut app, _, _) = model();
    let level = app.work_plane().2;
    let wall = PlanarForm::Wall { start: DVec2::new(0.0, 2.0), end: DVec2::new(6.0, 2.0), base: 0.0, height: 3.0 };
    let wall = app.add_element("Wall", level, Shape::Planar(PlanarDef { form: wall, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    let _ = app.update(Message::Escape);
    app.select_modelled(wall);
    let _ = app.update(Message::AddStarters);
    // a structural plan cut just above the floor, through the legs that stand in the wall
    let path = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan_of(&path, crate::document::PlanKind::Structural, "Bars").unwrap();
    app.document.set_cut(&plan, 0.3);
    app.keep_model_history();
    app.cut_view(&plan);
    assert!(app.cuts[&*plan].rounds.is_empty(), "a plan shows no bars unless it is asked to");
    let _ = app.update(Message::ViewLook(plan.as_str().into(), Field::Bars(false), "on".into()));
    app.cut_view(&plan);
    let rounds = app.cuts[&*plan].rounds.clone();
    assert!(rounds.len() > 20, "{}", rounds.len());
    assert!(rounds.iter().all(|r| (0.0..=6.0).contains(&r.at[0]) && (1.9..=2.1).contains(&r.at[1])), "in the wall: {:?}", rounds[0]);
    // one step to undo
    let _ = app.update(Message::Undo);
    app.cut_view(&plan);
    assert!(app.cuts[&*plan].rounds.is_empty());
}
