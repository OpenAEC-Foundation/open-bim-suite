//! A timber-frame house with the drawings it is made from: two storeys under a saddle roof, its
//! walls made in prefab units, a floor of joists and a roof of rafters; floor plans, elevations and
//! a section on sheets, and a sheet with the element drawings of every unit.
//!
//! `HOUSE_OUT=folder cargo test --lib writes_the_timber_house -- --ignored --nocapture` writes the
//! project and its sheets as one PDF into a folder; `HOUSE_STYLE=file` draws the whole set in the
//! house style of that file.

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

/// The ground floor slab, and the ground beams under it (metres).
const SLAB: f64 = 0.25;
const BEAM: (f64, f64) = (0.4, 0.6);

fn slab(outline: Vec<DVec2>, holes: Vec<Vec<DVec2>>, top: f64, thickness: f64) -> Shape {
    Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness, openings: Vec::new(), build_up: None })
}

/// The substructure under the ground floor `floor`: beams under the walls on a blinding, tied to
/// the floor with hairpins, all with their bars; anchors for the bottom plates and sleeves for the
/// pipes cast in the floor. Its sizes and its bars are assumed, not calculated.
fn substructure(app: &mut App, level: &Option<String>, floor: ElementId) {
    use bim_core::reinforcement::{Bars, Extra, LineForm, Net, Nets, Reinforcement};
    use bim_core::{cast_in::{CastIn, CastInKind}, kind_data::LinearData, LinearDef, PointDef, PointRole, ProfileDef};
    let put = |app: &mut App, name: &str, shape: Shape, change: &dyn Fn(&mut bim_core::Element)| {
        // (all of it in one go, one pour with the next: no joints between them)
        let mut element = bim_core::Element::in_project(&app.modeller.model.grid, name, level.clone(), shape);
        change(&mut element);
        app.modeller.model.add(element).unwrap_or_else(|refusal| panic!("{name}: {refusal:?}"))
    };
    let mut all = vec![floor];
    let mut e = app.modeller.model.get(floor).unwrap().clone();
    e.grade = Some("C30/37".into());
    e.nets = Some(Nets { cover: None, bottom: Net { diameter: 0.008, spacing: 0.15 }, top: Some(Net { diameter: 0.008, spacing: 0.15 }), cages: None });
    // hairpins round its edge, from its first corner
    let (long, deep) = (WIDTH + 0.5, DEPTH + 0.5);
    let round = [(0.0, 0.0), (long, 0.0), (long, deep), (0.0, deep)].map(DVec2::from);
    e.extras = (0..4).map(|k| Extra::Line { a: round[k], b: round[(k + 1) % 4], diameter: 0.008, spacing: 0.15, length: 0.5, form: LineForm::Hairpin, sort: None }).collect();
    app.modeller.model.replace(e).unwrap();

    let (wide, tall) = BEAM;
    let (half, middle) = (wide / 2.0, -SLAB - tall / 2.0);
    // the long ones run through at the corners, the others stand between them
    let lines = [
        ("FB1", (-half, 0.0), (WIDTH + half, 0.0)), ("FB1", (-half, DEPTH), (WIDTH + half, DEPTH)),
        ("FB2", (0.0, half), (0.0, DEPTH - half)), ("FB2", (WIDTH, half), (WIDTH, DEPTH - half)),
        ("FB3", (half, DEPTH / 2.0), (WIDTH - half, DEPTH / 2.0)), ("FB4", (3.6, half), (3.6, DEPTH / 2.0 - half)),
    ];
    for (name, a, b) in lines {
        let (a, b) = (p(a.0, a.1), p(b.0, b.1));
        let shape = Shape::Linear(LinearDef { start: a.extend(middle), end: b.extend(middle), profile: ProfileDef::Rectangle { width: wide, height: tall }, roll: 0.0, role: Default::default() });
        all.push(put(app, name, shape, &|e| {
            e.grade = Some("C30/37".into());
            e.reinforcement = Some(Reinforcement { cover: 0.035, top: Bars { count: 3, diameter: 0.016 }, bottom: Bars { count: 4, diameter: 0.016 }, stirrup: 0.008, spacing: 0.15, ..Default::default() });
        }));
        // hairpins out of it into the floor
        let (way, length) = ((b - a).normalize(), a.distance(b));
        let n = (length / 0.5).floor() as usize;
        for k in 0..n {
            let at = a + way * (length * (k as f64 + 0.5) / n as f64);
            let side = way.perp() * 0.11;
            let shape = Shape::Linear(LinearDef { start: (at - side).extend(-0.055), end: (at + side).extend(-0.055), profile: ProfileDef::Circle { diameter: 0.01 }, roll: 0.0, role: Default::default() });
            all.push(put(app, "Koppelhaarspeld", shape, &|e| e.kind_data = LinearData::bar_of(Some(0.45))));
        }
    }
    // the blinding, 50 mm wider on either side, open between the beams
    let o = half + 0.05;
    let ring = |a: (f64, f64), b: (f64, f64)| vec![p(a.0, a.1), p(b.0, a.1), p(b.0, b.1), p(a.0, b.1)];
    let holes = vec![ring((o, o), (3.6 - o, DEPTH / 2.0 - o)), ring((3.6 + o, o), (WIDTH - o, DEPTH / 2.0 - o)), ring((o, DEPTH / 2.0 + o), (WIDTH - o, DEPTH - o))];
    all.push(put(app, "Werkvloer", slab(ring((-o, -o), (WIDTH + o, DEPTH + o)), holes, -SLAB - tall, 0.05), &|e| e.grade = Some("C12/15".into())));

    let cast = |app: &mut App, name: &str, kind: CastInKind, at: DVec2, size: DVec3, designation: &str| {
        let shape = Shape::Point(PointDef { at: at.extend(0.0), rotation: 0.0, size, opening: None, mirrored: false, role: PointRole::CastIn });
        put(app, name, shape, &|e| e.cast_in = Some(CastIn { kind, host: floor, axis: -DVec3::Z, designation: designation.into(), neck: None }))
    };
    // anchors in the bottom plates, clear of the doors, at most 1.2 m apart
    let plates = [
        (p(0.0, 0.0), p(WIDTH, 0.0), &[(4.3, 5.3)][..]), (p(WIDTH, 0.0), p(WIDTH, DEPTH), &[]), (p(WIDTH, DEPTH), p(0.0, DEPTH), &[(WIDTH - 7.5, WIDTH - 5.7)]), (p(0.0, DEPTH), p(0.0, 0.0), &[]),
        (p(0.0, DEPTH / 2.0), p(WIDTH, DEPTH / 2.0), &[(1.935, 2.865), (7.535, 8.465)]), (p(3.6, 0.0), p(3.6, DEPTH / 2.0), &[(1.335, 2.265)]),
    ];
    for (a, b, doors) in plates {
        let (way, length) = ((b - a).normalize(), a.distance(b));
        let mut from = 0.0;
        for end in doors.iter().map(|d| Some(*d)).chain([None]) {
            let to = end.map_or(length, |d| d.0);
            let (first, last) = (from + 0.25, to - 0.25);
            // (one in the middle of a short piece)
            if last > first && last - first < 0.3 {
                all.push(cast(app, "Anker", CastInKind::Coupler, a + way * (first + last) / 2.0, DVec3::new(0.016, 0.016, 0.15), "M16x150"));
            } else if last > first {
                let n = ((last - first) / 1.2).ceil() as usize;
                for k in 0..=n {
                    all.push(cast(app, "Anker", CastInKind::Coupler, a + way * (first + (last - first) * k as f64 / n as f64), DVec3::new(0.016, 0.016, 0.15), "M16x150"));
                }
            }
            from = end.map_or(length, |d| d.1);
        }
    }
    for (x, y, d) in [(1.2, 3.9, 0.125), (2.4, 5.2, 0.125), (3.0, 3.6, 0.11), (3.15, 4.2, 0.075)] {
        all.push(cast(app, "Doorvoer", CastInKind::Sleeve, p(x, y), DVec3::new(d, d, SLAB), &format!("Ø{}", (d * 1000.0).round())));
    }
    app.modeller.model.add_group("Onderbouw", &all).unwrap();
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
    let slab = add(&mut app, "BG-vloer", &ground, slab(outline, Vec::new(), 0.0, SLAB));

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
    add(&mut app, "TR1", &ground, Shape::Planar(PlanarDef { form: PlanarForm::Stair { base: 0.0, height: FLOOR, risers: 15, shape: bim_core::element::StairShape::Run { path, width: wide, winders: 0 }, railing: false }, thickness: 0.04, openings: Vec::new(), build_up: None }));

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
    // (their prefab units meet at the ridge)
    for name in ["W12", "W14"] {
        let mut element = app.modeller.model.iter().find(|e| e.name == name).unwrap().clone();
        let Shape::System(s) = &mut element.shape else { panic!() };
        s.breaks = vec![long / 2.0];
        app.modeller.model.replace(element).unwrap();
    }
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
    substructure(&mut app, &ground, slab);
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
fn the_substructure_is_as_much_concrete_and_steel_as_its_sizes_say() {
    let app = house();
    let base = crate::drawing::substructure::Base::of(&app.modeller.model).unwrap();
    let volume = |name: &str| base.casts.iter().filter(|c| c.name == name).map(|c| c.volume).sum::<f64>();
    let (w, h) = BEAM;
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.01, "{a} {b}");
    near(volume("FB1"), 2.0 * (WIDTH + w) * w * h);
    near(volume("FB2"), 2.0 * (DEPTH - w) * w * h);
    near(volume("FB3"), (WIDTH - w) * w * h);
    // the floor less its sleeves and what is cast in it
    let floor = (WIDTH + 0.5) * (DEPTH + 0.5) * SLAB;
    assert!(volume("BG-vloer") <= floor + 1e-6 && volume("BG-vloer") > floor - 0.03, "{} {floor}", volume("BG-vloer"));
    let o = w + 0.1;
    near(volume("Werkvloer"), 0.05 * ((WIDTH + o) * (DEPTH + o) - (WIDTH - o) * (DEPTH / 2.0 - o) - (3.6 - o) * (DEPTH / 2.0 - o) - (WIDTH - 3.6 - o) * (DEPTH / 2.0 - o)));
    assert!(base.ties.len() > 60 && base.held.iter().filter(|h| h.sleeve).count() == 4);
    // one group, and every beam under the floor on the blinding
    assert!(app.modeller.model.groups().iter().any(|g| g.name == "Onderbouw"));
    // the schedule's steel is that of the bars in the model
    let modelled: f64 = base.casts.iter().flat_map(|c| c.bars.iter()).filter(|b| !b.stirrup && b.diameter > 0.013).map(|b| b.a.distance(b.b)).sum();
    near(modelled, base.casts.iter().filter_map(|c| match &c.kind { crate::drawing::substructure::Kind::Beam { start, end, .. } => Some(7.0 * (start.distance(*end) - 0.07)), _ => None }).sum());
}

#[test]
fn the_house_is_its_structure_alone() {
    let app = house();
    // bare openings: no doors and windows stand in them
    assert!(app.modeller.model.iter().all(|e| !matches!(&e.shape, Shape::Point(p) if p.opening.is_some())));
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
    // with the house style of a file named in the surroundings: the whole set in that style
    let sheets = match std::env::var("HOUSE_STYLE") {
        Ok(file) => {
            let node: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
            app.house = bim_library::house::read(&serde_json::json!({ "data": [node] })).unwrap().remove(0);
            // (the project's file holds the style the model was shown with)
            app.show_modelled();
            let sheets = app.framed_set(Language::Dutch);
            use bim_library::house::Field;
            for s in &sheets {
                for (field, value) in [(Field::Project, "HSB-woning"), (Field::Client, "Voorbeeldproject"), (Field::ProjectNumber, "voorbeeld"), (Field::Phase, "Uitwerking"), (Field::Status, "Concept"), (Field::Date, "23-12-2026")] {
                    app.document.set_title_value(s, field, value.into());
                }
            }
            app.tag_plans();
            sheets
        }
        Err(_) => draw(&mut app),
    };
    let scene = app.model.clone().unwrap();
    for name in ["HSB-woning.ifcx", "HSB-woning.ifc"] {
        std::fs::write(folder.join(name), crate::export::to_bytes(&scene, &app.document_now(), name).unwrap()).unwrap();
    }
    // the quantities, for a spreadsheet
    {
        use crate::drawing::{substructure, workshop};
        let model = &app.modeller.model;
        let named = |key: &str| app.library.material(key).map_or_else(|| key.to_string(), |m| m.name(bim_library::Lang::Nl).to_string());
        let tables = substructure::total_rows(substructure::Base::of(model).as_ref(), &workshop::Framed::all(model), &|nl, _| nl, &named);
        let rows: Vec<String> = tables.iter().flat_map(|(name, rows)| std::iter::once(name.clone()).chain(rows.iter().map(|r| r.iter().enumerate().map(|(k, c)| format!("\"{}\"", if k == 1 { c.replace('.', ",") } else { workshop::decimals(c, &|nl, _| nl) })).collect::<Vec<_>>().join(";")))).collect();
        std::fs::write(folder.join("HSB-woning hoeveelheden.csv"), format!("\u{feff}{}\r\n", rows.join("\r\n"))).unwrap();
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

/// The project with the office's stamp and layout.
fn office_house() -> App {
    let mut app = house();
    app.house.key = "3bm".into();
    app
}

#[test]
fn the_whole_drawing_set_is_laid_out_in_the_office_style() {
    let mut app = office_house();
    let sheets = app.framed_set(Language::Dutch);
    let of = |app: &App, number: &str| app.document.sheets().iter().find(|s| app.document.title_value(s, bim_library::house::Field::Number) == number).unwrap_or_else(|| panic!("no sheet {number}")).clone();
    // elevations, fragments with the section, space with the timber, details, two plans and the list
    for (number, views) in [("00", 2), ("01", 1), ("OB-11", 2), ("OB-12", 1), ("OB-13", 8), ("OB-14", 2), ("OB-15", 3), ("OB-16", 2), ("OB-17", 2), ("HV-01", 1), ("HSB-21", 2), ("HSB-21-2", 2), ("HSB-22", 3), ("HSB-23", 2), ("HSB-23-2", 1), ("HSB-24", 3), ("HSB-24-3", 3), ("HSB-25", 1), ("HSB-26", 1), ("W01-1", 9), ("DK2", 4), ("DK2 (2)", 6)] {
        assert_eq!(of(&app, number).views.len(), views, "{number}");
    }
    let said = |app: &App, view: &str| app.document.view_tags(view).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
    // (a drawing with the sheets it goes on on)
    let on = |app: &App, number: &str| app.document.sheets().iter().filter(|s| { let n = app.document.title_value(s, bim_library::house::Field::Number); n == number || n.strip_prefix(number).is_some_and(|rest| number.starts_with("HSB") && rest.starts_with('-')) }).flat_map(|s| s.views.iter()).flat_map(|v| said(app, &v.plan)).collect::<Vec<_>>();
    // every kind of drawing has the marks of the elements it shows
    for (number, marks) in [("HSB-21", ["W01-1", "W12-2"]), ("HSB-23", ["DK1", "W01-3"]), ("HSB-25", ["W01-1", "B02"]), ("HSB-26", ["W11-1", "B11"])] {
        let words = on(&app, number);
        assert!(marks.iter().all(|m| words.iter().any(|w| w == m)), "{number}: {words:?}");
    }
    // the details say what they show, and stand by their code on the section and the plan
    assert!(on(&app, "HSB-24").iter().any(|w| w.contains("38 x 184")));
    assert!(on(&app, "HSB-22").iter().any(|w| w == "V01") && on(&app, "HSB-25").iter().any(|w| w == "H01"));
    // the substructure with what is in it, and its steel weighed
    let words = |number: &str| on(&app, number).join("|");
    for (number, word) in [("OB-11", "FB3"), ("OB-12", "M16x150"), ("OB-13", "FB3"), ("OB-17", "Tie hairpin")] {
        assert!(words(number).contains(word), "{number} without {word}: {}", words(number));
    }
    assert!(words("OB-15").contains("FB1 400 x 600") && words("HSB-22").contains("F01"), "{} {}", words("OB-15"), words("HSB-22"));
    assert!(words("HV-01").contains("Reinforcing steel B500B Ø16") && words("HV-01").contains("Timber"), "{}", words("HV-01"));
    // the list names every sheet
    let list = on(&app, "01");
    assert!(sheets.iter().all(|s| { let s = app.document.sheet(s).unwrap(); list.iter().any(|w| w == app.document.title_value(s, bim_library::house::Field::Number)) }), "{list:?}");
    // no view lies over another, over the edge or over the title block; every sheet is an A2
    for s in app.document.sheets() {
        assert_eq!(s.paper, [0.594, 0.420], "{}", s.name);
        let boxes: Vec<[f64; 4]> = s.views.iter().map(|v| {
            let (lo, hi) = app.document.view_marks(&v.plan).unwrap().1.unwrap();
            let o = app.document.view_origin(&v.plan).unwrap_or_default();
            [v.at[0] + (lo[0] - o[0]) / v.scale, v.at[1] + (lo[1] - o[1]) / v.scale, v.at[0] + (hi[0] - o[0]) / v.scale, v.at[1] + (hi[1] - o[1]) / v.scale]
        }).collect();
        let block = crate::title_block::title_block(&app.document, s, &app.house).bounds;
        for (i, a) in boxes.iter().enumerate() {
            assert!(a[0] > 0.0 && a[1] > 0.0 && a[2] < s.paper[0] && a[3] < s.paper[1], "{} view {i}: {a:?} on {:?}", s.name, s.paper);
            assert!(a[2] <= block[0][0] || a[1] >= block[1][1], "{} view {i} over the title block: {a:?} {block:?}", s.name);
            for (j, b) in boxes[..i].iter().enumerate() {
                assert!(a[0] >= b[2] - 1e-6 || b[0] >= a[2] - 1e-6 || a[1] >= b[3] - 1e-6 || b[1] >= a[3] - 1e-6, "{}: {i} over {j}: {a:?} {b:?}", s.name);
            }
        }
    }
    // asked again nothing is made twice
    let count = (app.document.sheets().len(), app.document.plans().len(), app.document.sections().len());
    assert_eq!(app.framed_set(Language::Dutch), sheets);
    assert_eq!((app.document.sheets().len(), app.document.plans().len(), app.document.sections().len()), count);
}

#[test]
fn an_element_sheet_follows_the_template_of_the_project() {
    use bim_library::template::{SheetLayout, UNIT_SHEET};
    let mut app = office_house();
    let wall = app.modeller.model.iter().find(|e| e.name == "W01").unwrap().id;
    let parts = |app: &App, sheet: &str| app.document.sheet(sheet).unwrap().views.iter().map(|v| app.document.view_presentation(&v.plan)["schedule"]["part"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let first = app.element_sheets(&[wall], Language::Dutch)[0].clone();
    assert_eq!(parts(&app, &first), ["side", "front", "timber", "code", "level", "quantities", "units", "space", "general"]);
    // how much it takes, and the squares of its code
    let view = |app: &App, sheet: &str, part: &str| app.document.sheet(sheet).unwrap().views.iter().map(|v| v.plan.clone()).find(|v| app.document.view_presentation(v)["schedule"]["part"] == part).unwrap();
    let words = app.document.view_tags(&view(&app, &first, "quantities")).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
    assert!(words.iter().any(|w| w == "m³") && words.iter().any(|w| w == "kg"), "{words:?}");
    let code = view(&app, &first, "code");
    assert!(app.document.plan(&code).unwrap().symbol_fills.len() > 100);
    // the project's own template: fewer parts, in other places, and a code that opens a page
    let mut own = app.library.template_known(UNIT_SHEET).unwrap().clone();
    own.sheet = Some(SheetLayout { rows: SheetLayout::rows_of("vooraanzicht, QR-code / horizontale doorsnede").unwrap(), address: "https://example.org/{project}/{element}".into(), ..Default::default() });
    app.library.view_templates.retain(|t| t.key != UNIT_SHEET);
    app.library.view_templates.push(own);
    let other = app.modeller.model.iter().find(|e| e.name == "W02").unwrap().id;
    let second = app.element_sheets(&[other], Language::Dutch)[0].clone();
    assert_eq!(parts(&app, &second), ["front", "code", "level"]);
    let f = crate::drawing::workshop::Framed::all(&app.modeller.model).into_iter().find(|f| f.id == other).unwrap();
    let about = crate::drawing::workshop::About { project: "Huis & tuin".into(), address: "https://example.org/{project}/{element}".into(), ..Default::default() };
    assert_eq!(crate::drawing::workshop::code_words(&f, 0, &about, &|nl, _| nl), "https://example.org/Huis%20%26%20tuin/W02-1");
}

#[test]
fn a_beam_with_a_catalogue_section_is_named_with_its_size() {
    let mut app = house();
    let mut beam = app.modeller.model.iter().find(|e| e.name == "FB1").unwrap().clone();
    let Shape::Linear(line) = &mut beam.shape else { panic!() };
    line.profile = bim_core::ProfileDef::Catalogue { designation: "Concrete 400x600".into(), shape: bim_library::ProfileShape::Rectangle { width: 0.4, depth: 0.6 } };
    app.modeller.model.replace(beam).unwrap();
    let words: Vec<String> = crate::drawing::workshop_views::Plain::all(&app.modeller.model).into_iter().map(|p| p.words).filter(|w| w.starts_with("FB1")).collect();
    assert!(words.len() == 2 && words.iter().all(|w| w.starts_with("FB1 400 x 600, ")), "{words:?}");
}

#[test]
fn the_drawing_set_is_one_step_to_take_back() {
    let mut app = office_house();
    app.keep_model_history();
    let count = |app: &App| (app.document.sheets().len(), app.document.plans().len(), app.document.sections().len());
    let before = count(&app);
    // the drawing frame is chosen from the wall the set is made from, which stays selected
    let wall = app.modeller.model.iter().find(|e| e.name == "W01").unwrap().id;
    app.select_modelled(wall);
    let frame = app.house.framed().key.clone();
    let other = app.offered_styles().into_iter().map(|s| s.key).find(|k| *k != frame).unwrap();
    for key in [other, frame] {
        let _ = app.update(Message::House(crate::app::kinds::library::house::HouseMessage::Frame(key.clone())));
        assert_eq!((app.house.framed().key.as_str(), app.selected_modelled()), (key.as_str(), vec![wall]));
    }
    let _ = app.update(Message::FramedSet(Language::Dutch));
    let made = count(&app);
    assert!(made.0 > before.0 + 10 && app.active_doc_sheet.is_some());
    let views: Vec<_> = app.document.sheets().iter().map(|s| s.views.clone()).collect();
    app.undo_step();
    assert_eq!(count(&app), before);
    assert!(app.active_doc_sheet.is_none());
    app.redo_step();
    assert_eq!(count(&app), made);
    assert_eq!(app.document.sheets().iter().map(|s| s.views.clone()).collect::<Vec<_>>(), views);
}
