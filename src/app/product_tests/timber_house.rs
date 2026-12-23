//! A timber-frame house with the drawings it is made from: two storeys under a saddle roof, its
//! walls made in prefab units, a floor of joists and a roof of rafters; floor plans, elevations and
//! a section on sheets, and a sheet with the element drawings of every unit.
//!
//! `HOUSE_OUT=folder cargo test --lib writes_the_timber_house -- --ignored --nocapture` writes the
//! project and its sheets as one PDF into a folder.

use crate::app::{App, Message};
use crate::document::{PlanKind, SectionKind};
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape, SystemDef};
use glam::{DVec2, DVec3};
use openaec_ui::Language;
use std::sync::Arc;
use suite_modeller::*;

/// The house in plan, between the middles of its frames, and the height of its first floor.
const WIDTH: f64 = 9.0;
const DEPTH: f64 = 6.0;
const FLOOR: f64 = 3.0;
/// How high the walls under the eaves stand on the first floor, and the slope of the roof.
const KNEE: f64 = 1.2;
const PITCH: f64 = std::f64::consts::FRAC_PI_4;

/// The types of the project: the general ones without their lining, cladding, membranes and
/// insulation, for this is a model of the structure alone.
const OUTER: &str = "own.timber-frame.1";
const INNER: &str = "own.timber-frame.2";
const JOISTS: &str = "own.floor.1";
const ROOF: &str = "own.roof.1";

/// Adds those types to the project's library: of each the members and the boards that brace them.
fn structure_types(library: &mut bim_library::Library) {
    for (id, general, boards) in [(OUTER, "system.timber-frame-184", "plywood"), (INNER, "system.timber-frame-internal-89", ""), (JOISTS, "system.timber-floor-220", "plywood"), (ROOF, "system.roof-tiles-concrete", "")] {
        let mut t = library.system_type(general).unwrap().clone();
        t.id = id.into();
        t.panels.material = "air".into();
        t.layers.retain(|l| l.panels.material == boards);
        library.system_types.push(t);
    }
}

/// Where the house stands: its corner a little off the origin, so that all of it lies in one tile.
const AT: DVec2 = DVec2::new(10.0, 10.0);

/// A point of the house in the project.
fn p(x: f64, y: f64) -> DVec2 {
    AT + DVec2::new(x, y)
}

fn bare(start: DVec2, end: DVec2, base: f64, height: f64) -> SystemDef {
    SystemDef { start, end, base, height, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 }
}

/// Every corner of what the kernel makes of an element, in the project (a part has them from the
/// origin of its tile).
fn corners(app: &App, id: ElementId) -> Vec<DVec3> {
    let model = &app.modeller.model;
    model.evaluate(id).unwrap().into_iter().flat_map(|part| {
        let tile = model.grid.offset(part.tile, bim_core::TileKey::default());
        part.solid.positions.into_iter().map(move |q| q + tile)
    }).collect()
}

/// Moves a system up until the highest or lowest of its corners, as `measure` has it, is at `want`.
fn raise(app: &mut App, id: ElementId, want: f64, slope: f64, measure: impl Fn(&[DVec3]) -> f64) {
    let have = measure(&corners(app, id));
    let mut element = app.modeller.model.get(id).unwrap().clone();
    let Shape::System(s) = &mut element.shape else { panic!() };
    s.base += (want - have) / slope;
    app.modeller.model.replace(element).unwrap();
}

/// The model: its elements, named by the marks they have on the drawings.
pub fn house() -> App {
    let mut app = App::default();
    app.new_model("Begane grond");
    app.modeller.in_modeller = true;
    app.viewport_size = (1000.0, 800.0);
    app.document.add_level("Verdieping", FLOOR).unwrap();
    let level = |app: &App, z: f64| app.document.levels().iter().find(|l| (l.elevation - z).abs() < 1e-6).map(|l| l.path.clone());
    let (ground, first) = (level(&app, 0.0), level(&app, FLOOR));
    // past the dimensions of the plans
    for x in [0.0, 3.6, WIDTH] {
        app.add_grid_line(p(x, -2.6), p(x, DEPTH + 2.6)).unwrap();
    }
    for y in [0.0, DEPTH / 2.0, DEPTH] {
        app.add_grid_line(p(-2.6, y), p(WIDTH + 2.6, y)).unwrap();
    }
    structure_types(&mut app.library);
    let library = app.library.clone();
    let add = |app: &mut App, name: &str, level: &Option<String>, shape: Shape| {
        let id = app.add_element(name, level.clone(), shape).unwrap_or_else(|refusal| panic!("{name}: {refusal:?}"));
        // the mark on the drawings, not a number after the kind
        let mut element = app.modeller.model.get(id).unwrap().clone();
        element.name = name.to_string();
        app.modeller.model.replace(element).unwrap();
        id
    };
    let wall = |app: &mut App, name: &str, level: &Option<String>, id: &str, a: DVec2, b: DVec2, base: f64, height: f64, outline: Vec<DVec2>| {
        let s = SystemDef { outline, ..bare(a, b, base, height).typed_from(&library, id).unwrap() };
        add(app, name, level, Shape::System(s))
    };
    let lying = |app: &mut App, name: &str, level: &Option<String>, id: &str, a: DVec2, b: DVec2, depth: f64, pitch: f64| {
        let s = SystemDef { pitch, ..bare(a, b, 0.0, depth) }.laid(library.system_type(id).unwrap()).unwrap();
        add(app, name, level, Shape::System(s))
    };
    // an opening in the frame of a wall, no door or window in it: its middle from the wall's start
    let opening = |app: &mut App, name: &str, middle: f64, sill: f64, width: f64, height: f64| {
        let mut element = app.modeller.model.iter().find(|e| e.name == name).unwrap().clone();
        let Shape::System(s) = &mut element.shape else { panic!() };
        s.openings.push(bim_core::Opening { along: middle - width / 2.0, sill, width, height, framing: None });
        app.modeller.model.replace(element).unwrap();
    };

    // the ground floor slab
    let e = 0.25;
    let outline = vec![p(-e, -e), p(WIDTH + e, -e), p(WIDTH + e, DEPTH + e), p(-e, DEPTH + e)];
    add(&mut app, "BG-vloer", &ground, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None }));

    // the ground floor, its outside to the right of every line; the first floor's joists between
    let thick = bare(p(0.0, 0.0), p(1.0, 0.0), 0.0, 1.0).laid(library.system_type(JOISTS).unwrap()).unwrap().thickness();
    let height = ((FLOOR - thick) * 1000.0).floor() / 1000.0;
    let round = [p(0.0, 0.0), p(WIDTH, 0.0), p(WIDTH, DEPTH), p(0.0, DEPTH)];
    for (k, name) in ["W01", "W02", "W03", "W04"].into_iter().enumerate() {
        wall(&mut app, name, &ground, OUTER, round[k], round[(k + 1) % 4], 0.0, height, Vec::new());
    }
    let half = DEPTH / 2.0;
    wall(&mut app, "B01", &ground, INNER, p(0.0, half), p(WIDTH, half), 0.0, height, Vec::new());
    wall(&mut app, "B02", &ground, INNER, p(3.6, 0.0), p(3.6, half), 0.0, height, Vec::new());
    // (the lines run round the house: the back wall from the right to the left)
    for (name, middle, sill, width, height) in [
        ("W01", 1.5, 0.9, 1.2, 1.4), ("W01", 4.8, 0.0, 1.0, 2.315), ("W01", 6.9, 0.9, 1.8, 1.4), ("W02", 1.5, 0.9, 1.0, 1.4),
        ("W03", WIDTH - 6.6, 0.0, 1.8, 2.315), ("W03", WIDTH - 1.8, 0.9, 1.2, 1.4), ("B01", 2.4, 0.0, 0.93, 2.315), ("B01", 8.0, 0.0, 0.93, 2.315), ("B02", 1.8, 0.0, 0.93, 2.315),
    ] {
        opening(&mut app, name, middle, sill, width, height);
    }

    // the floor of joists in fields, from the outside of the frames to the wall between; behind
    // that wall three of them, round the hole the stairs come up through (each has its own rim)
    let frame = 0.184 / 2.0;
    let (foot, run, wide, beside) = (4.0, 14.0 * 0.22, 0.9, 0.08);
    let (west, east, back) = (-frame, WIDTH + frame, DEPTH + frame);
    let (head, clear) = (foot + run + 0.05, half + beside + wide + 0.05);
    for (name, a, b) in [("VL1", (west, -frame), (east, half)), ("VL2", (west, half), (foot, back)), ("VL3", (foot, clear), (head, back)), ("VL4", (head, half), (east, back))] {
        // (its outer joists stand with their middle on its edge)
        let rim = 0.045 / 2.0;
        let id = lying(&mut app, name, &first, JOISTS, p(a.0 + rim, a.1 + rim), p(b.0 - rim, a.1 + rim), b.1 - a.1 - 2.0 * rim, 0.0);
        raise(&mut app, id, FLOOR, 1.0, |q| q.iter().map(|q| q.z).fold(f64::NEG_INFINITY, f64::max));
    }
    // the stairs along the wall between
    let path = vec![p(foot, half + beside + wide / 2.0), p(foot + run, half + beside + wide / 2.0)];
    add(&mut app, "TR1", &ground, Shape::Planar(PlanarDef { form: PlanarForm::Stair { base: 0.0, height: FLOOR, risers: 15, shape: bim_core::element::StairShape::Run { path, width: wide }, railing: false }, thickness: 0.04, openings: Vec::new(), build_up: None }));

    // the first floor: walls under the eaves, gables and a wall between that follow the roof
    // how far the cladding stands out before the middle of the frame (the roof lies on that edge)
    // and the lining in behind it
    let typical = app.modeller.model.iter().find(|e| e.name == "W01").unwrap().id;
    let faces = corners(&app, typical);
    let out = AT.y - faces.iter().map(|q| q.y).fold(f64::INFINITY, f64::min);
    let inner = faces.iter().map(|q| q.y).fold(f64::NEG_INFINITY, f64::max) - AT.y;
    // the walls under the eaves run through at the corners, the gables stand between them
    for (a, b, name) in [(p(-out, 0.0), p(WIDTH + out, 0.0), "W11"), (p(WIDTH + out, DEPTH), p(-out, DEPTH), "W13")] {
        wall(&mut app, name, &first, OUTER, a, b, FLOOR, KNEE, Vec::new());
    }
    let (side, top, long) = (KNEE + out + inner, KNEE + out + half, DEPTH - 2.0 * inner);
    let gable: Vec<DVec2> = [(0.0, 0.0), (long, 0.0), (long, side), (long / 2.0, top), (0.0, side)].map(DVec2::from).to_vec();
    wall(&mut app, "W12", &first, OUTER, p(WIDTH, inner), p(WIDTH, DEPTH - inner), FLOOR, top, gable.clone());
    wall(&mut app, "W14", &first, OUTER, p(0.0, DEPTH - inner), p(0.0, inner), FLOOR, top, gable.clone());
    wall(&mut app, "B11", &first, INNER, p(3.6, inner), p(3.6, DEPTH - inner), FLOOR, top, gable);
    for (name, middle, sill, width, height) in [("W12", 2.1 - inner, 0.9, 1.2, 1.4), ("W14", DEPTH - inner - 3.9, 0.9, 1.2, 1.4), ("B11", 3.9 - inner, 0.0, 0.93, 2.315)] {
        opening(&mut app, name, middle, sill, width, height);
    }

    // the roof: a plane from either eaves to the ridge, its underside on the walls
    let (eaves, verge) = (0.5, 0.4);
    let (west, east) = (-verge, WIDTH + verge);
    let planes = [("DK1", p(west, -eaves), p(east, -eaves), 1.0), ("DK2", p(east, DEPTH + eaves), p(west, DEPTH + eaves), -1.0)];
    for (name, a, b, way) in planes {
        let id = lying(&mut app, name, &first, ROOF, a, b, eaves + half, PITCH);
        // the height over the slope of a point: measured square to the roof
        let foot = AT.y + if way > 0.0 { 0.0 } else { DEPTH };
        let over = move |q: DVec3| q.z * PITCH.cos() - (q.y - foot) * way * PITCH.sin();
        let want = over(DVec3::new(0.0, foot - way * out, FLOOR + KNEE));
        raise(&mut app, id, want, PITCH.cos(), |q| q.iter().map(|q| over(*q)).fold(f64::INFINITY, f64::min));
    }
    let roof = app.modeller.model.iter().find(|e| e.name == "DK1").unwrap().id;
    let ridge = corners(&app, roof).iter().map(|q| q.z).fold(f64::NEG_INFINITY, f64::max);
    app.document.add_level("Nok", (ridge * 1000.0).round() / 1000.0).unwrap();
    app.show_modelled();
    app
}

/// Its drawings: the floor plans, the elevations and a section on sheets, and the element drawings.
pub fn draw(app: &mut App) -> Vec<String> {
    let levels: Vec<(String, String)> = app.document.levels().iter().take(2).map(|l| (l.path.clone(), l.name.clone())).collect();
    let sheet = |app: &mut App, name: &str, views: &[String]| {
        let sheet = app.document.add_sheet(name);
        app.document.set_paper(&sheet, crate::document::PAPERS[2].1);
        for view in views {
            app.document.place_plan(&sheet, view).unwrap();
        }
        app.arrange_sheet(&sheet);
        sheet
    };
    let far = 2.0;
    let section = app.document.add_section("Doorsnede A-A", p(4.8, -far).to_array(), p(4.8, DEPTH + far).to_array(), 4.0).unwrap();
    let mut sheets = Vec::new();
    for (level, name) in &levels {
        let plan = app.document.add_plan_of(level, PlanKind::Structural, "").unwrap();
        app.document.set_view_name(&plan, &format!("Plattegrond {}", name.to_lowercase()));
        app.document.set_view_scale(&plan, 50.0);
        let _ = app.update(Message::StandardDimensions(Arc::from(plan.as_str())));
        app.document.set_view_presentation(&plan, serde_json::json!({ "section_marks": [section] }));
        let plans = sheet(app, &format!("Plattegrond {}", name.to_lowercase()), &[plan]);
        // its title clear of the dimensions and the grid heads under the plan
        app.document.move_placed_title(&plans, 0, [0.0, -0.055]);
        sheets.push(plans);
    }
    let sides = [("Voorgevel", p(-far, -far), p(WIDTH + far, -far)), ("Rechtergevel", p(WIDTH + far, -far), p(WIDTH + far, DEPTH + far)), ("Achtergevel", p(WIDTH + far, DEPTH + far), p(-far, DEPTH + far)), ("Linkergevel", p(-far, DEPTH + far), p(-far, -far))];
    let sides: Vec<String> = sides.into_iter().map(|(name, a, b)| app.document.add_section_of(SectionKind::Elevation, name, a.to_array(), b.to_array(), 12.0).unwrap()).collect();
    // two over two: beside each its levels are named
    let elevations = sheet(app, "Gevels", &sides);
    for (i, at) in [[0.17, 0.31], [0.42, 0.31], [0.17, 0.16], [0.42, 0.16]].into_iter().enumerate() {
        app.document.set_scale(&elevations, i, 100.0);
        app.document.put_placed(&elevations, i, at);
    }
    sheets.push(elevations);
    sheets.push(sheet(app, "Doorsnede", &[section]));
    sheets.extend(app.element_sheets(&[], Language::Dutch));
    sheets
}

#[test]
fn every_unit_of_the_house_has_a_sheet_with_its_element_drawings() {
    let mut app = house();
    let sheets = app.element_sheets(&[], Language::Dutch);
    let names: Vec<String> = sheets.iter().map(|s| app.document.sheet(s).unwrap().name.clone()).collect();
    // walls of three units, of two and the plans of the floor and of the roof
    for name in ["W01-1", "W01-2", "W01-3", "W12-1", "W12-2", "B02", "VL1", "DK2"] {
        assert!(names.contains(&format!("Elementtekening {name}")), "{name}: {names:?}");
    }
    let first = sheets[names.iter().position(|n| n.ends_with("W01-1")).unwrap()].clone();
    let views: Vec<String> = app.document.sheet(&first).unwrap().views.iter().map(|v| v.plan.clone()).collect();
    assert!(views.len() >= 3);
    // they lie on the paper, clear of one another
    let paper = app.document.sheet(&first).unwrap().paper;
    let boxes: Vec<[f64; 4]> = app.document.sheet(&first).unwrap().views.iter().map(|v| {
        let (lo, hi) = app.document.view_marks(&v.plan).unwrap().1.unwrap();
        let o = app.document.view_origin(&v.plan).unwrap_or_default();
        [v.at[0] + (lo[0] - o[0]) / v.scale, v.at[1] + (lo[1] - o[1]) / v.scale, v.at[0] + (hi[0] - o[0]) / v.scale, v.at[1] + (hi[1] - o[1]) / v.scale]
    }).collect();
    for (i, a) in boxes.iter().enumerate() {
        assert!(a[0] > 0.0 && a[1] > 0.0 && a[2] < paper[0] && a[3] < paper[1], "{a:?} on {paper:?}");
        assert!(boxes[..i].iter().all(|b| a[0] >= b[2] || b[0] >= a[2] || a[1] >= b[3] || b[1] >= a[3]), "{boxes:?}");
    }
    // the frame says its members and its sizes, its lines in the pens of a drawing
    let said = |app: &App| app.document.view_tags(&views[0]).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
    assert!(said(&app).iter().any(|t| t.contains("38×184 L=")), "{:?}", said(&app));
    let pens = app.document.detail_pens(&views[0]);
    assert!(pens.iter().any(|p| p.2 == 0.5 && !p.0.is_empty()) && pens.last().unwrap().0.end == app.document.view_symbols(&views[0]).len());
    // asked again there are no more sheets; the drawings stand on their sheets, not with the plans
    let count = app.document.sheets().len();
    assert_eq!(app.element_sheets(&[], Language::Dutch), sheets);
    assert_eq!(app.document.sheets().len(), count);
    assert!(app.is_workshop_view(&views[0]));
    // and they follow the model: a wall made higher has longer studs
    let before = said(&app);
    let wall = app.modeller.model.iter().find(|e| e.name == "W01").unwrap().id;
    let mut e = app.modeller.model.get(wall).unwrap().clone();
    let Shape::System(s) = &mut e.shape else { panic!() };
    s.height += 0.2;
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    assert_ne!(before, said(&app));
    // kept in the file
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "house.ifcx").unwrap();
    assert!(String::from_utf8(bytes).unwrap().contains(" L1 "), "its layers' drawings");
}

#[test]
fn the_house_is_its_structure_alone() {
    let app = house();
    // bare openings: no doors and windows stand in them
    assert!(app.modeller.model.iter().all(|e| !matches!(e.shape, Shape::Point(_))));
    let openings: usize = app.modeller.model.iter().filter_map(|e| match &e.shape { Shape::System(s) => Some(s.openings.len()), _ => None }).sum();
    assert_eq!(openings, 12);
    // timber and the boards that brace it, on a slab
    for e in app.modeller.model.iter() {
        let Shape::System(s) = &e.shape else { continue };
        let t = s.system_type.as_ref().unwrap();
        assert!(t.panel_material == "air" && t.layers.iter().all(|l| l.panels.material == "plywood"), "{}", e.name);
    }
}

#[test]
fn a_roof_is_drawn_up_its_slope_with_its_rafters_as_long_as_they_are() {
    let mut app = house();
    // with its tiles, to see its battens listed
    let mut roof = app.modeller.model.iter().find(|e| e.name == "DK1").unwrap().clone();
    let Shape::System(s) = &roof.shape else { panic!() };
    roof.shape = Shape::System(s.clone().laid(app.library.system_type("system.roof-tiles-concrete").unwrap()).unwrap());
    app.modeller.model.replace(roof.clone()).unwrap();
    let drawings = crate::element_drawing::element_drawings(&app.modeller.model, &roof, &|k| k.to_string());
    let [d] = &drawings[..] else { panic!("{}", drawings.len()) };
    // the rafters at 600: the longest as long as the plane is up its slope
    let long = d.texts.iter().find(|t| t.text.contains("71×221 L=")).unwrap();
    let length: f64 = long.text.rsplit('=').next().unwrap().parse().unwrap();
    assert!((length - 3500.0 / PITCH.cos()).abs() < 260.0, "{}", long.text);
    assert!(d.texts.iter().any(|t| t.text.contains("38×25 · ")), "its battens: {:?}", d.texts.iter().map(|t| &t.text).collect::<Vec<_>>());
    // (its bays of 600 made equal over its length)
    assert!(d.dimensions.iter().filter(|x| (x.value - 0.6).abs() < 0.03).count() > 10);
    // the list stands under the drawing
    let foot = d.lines.iter().flat_map(|l| [l.a[1], l.b[1]]).fold(f64::INFINITY, f64::min);
    assert!(d.texts.iter().filter(|t| t.at[0] == 0.0).all(|t| t.at[1] < foot));
}

#[test]
fn the_roof_lies_on_the_walls_and_the_floors_on_theirs() {
    let app = house();
    let of = |name: &str| corners(&app, app.modeller.model.iter().find(|e| e.name == name).unwrap().id);
    let high = |q: &[DVec3]| q.iter().map(|q| q.z).fold(f64::NEG_INFINITY, f64::max);
    let low = |q: &[DVec3]| q.iter().map(|q| q.z).fold(f64::INFINITY, f64::min);
    for name in ["VL1", "VL2", "VL3", "VL4"] {
        assert!((high(&of(name)) - FLOOR).abs() < 1e-6);
        assert!((0.0..0.002).contains(&(low(&of(name)) - high(&of("W01")))), "{name} on the walls: {} {}", low(&of(name)), high(&of("W01")));
    }
    // both planes as high, their eaves under the top of the walls and their ridge over the gable
    let (a, b) = (of("DK1"), of("DK2"));
    assert!((high(&a) - high(&b)).abs() < 1e-6 && (low(&a) - low(&b)).abs() < 1e-6);
    assert!(low(&a) < FLOOR + KNEE && low(&a) > FLOOR && high(&a) > high(&of("W12")) && high(&a) < 8.5, "{} {}", low(&a), high(&a));
}

#[test]
fn a_joist_that_an_opening_cuts_through_is_drawn_and_listed_as_what_is_left_of_it() {
    let mut app = house();
    let mut floor = app.modeller.model.iter().find(|e| e.name == "VL1").unwrap().clone();
    let drawn = |app: &App, id: ElementId| {
        let made = crate::element_drawing::element_drawings(&app.modeller.model, app.modeller.model.get(id).unwrap(), &|k| k.to_string());
        made[0].texts.iter().filter(|t| t.text.contains("45×220 L=")).map(|t| t.text.clone()).collect::<Vec<_>>()
    };
    let whole = drawn(&app, floor.id);
    let Shape::System(s) = &mut floor.shape else { panic!() };
    s.openings.push(bim_core::Opening { along: 1.0, sill: 1.0, width: 1.0, height: 0.8, framing: None });
    let id = floor.id;
    app.modeller.model.replace(floor).unwrap();
    let cut = drawn(&app, id);
    // two lengths more: before the hole and after it
    assert_eq!(cut.len(), whole.len() + 2, "{whole:?} {cut:?}");
}

#[test]
#[ignore = "writes a project and its drawings; run it by name"]
fn writes_the_timber_house() {
    let folder = std::path::PathBuf::from(std::env::var("HOUSE_OUT").unwrap_or_else(|_| "target/timber-house".into()));
    std::fs::create_dir_all(&folder).unwrap();
    crate::app::widgets::set_ui_language(Language::Dutch);
    let mut app = house();
    app.document.project_address = String::new();
    let sheets = draw(&mut app);
    let scene = app.model.clone().unwrap();
    for name in ["HSB-woning.ifcx", "HSB-woning.ifc"] {
        std::fs::write(folder.join(name), crate::export::to_bytes(&scene, &app.document_now(), name).unwrap()).unwrap();
    }
    let done = app.export_sheets_command(&serde_json::json!({ "path": folder.join("HSB-woning tekeningen.pdf").display().to_string() })).unwrap();
    super::modeller_showcase::report_overlaps(&app);
    println!("{} sheets, {done}", sheets.len());
    for s in &sheets {
        let s = app.document.sheet(s).unwrap();
        println!("{} {} {:?} {} views", s.number, s.name, s.paper, s.views.len());
    }
    if let Ok(pictures) = std::env::var("HOUSE_PICTURES") {
        app.export_sheets_command(&serde_json::json!({ "folder": pictures, "format": "png" })).unwrap();
    }
}
