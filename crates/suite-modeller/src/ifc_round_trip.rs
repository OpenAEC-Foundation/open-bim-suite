//! A building with one of everything the Modeller makes goes out as IFC and is read back: as
//! many elements of every class, each with its name, its type, on its storey, of its size and
//! volume; and once more, from what was read.

use crate::sample_building::sample_elements;
use bim_core::element::PlanarForm;
use bim_core::{Element, ElementId, LinearDef, LinearRole, OpeningKind, PlanarDef, PointDef, PointRole, ProfileDef, Shape, SlabRole, StairShape, SystemDef};
use bim_library::{Library, SystemGroup};
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;
use std::sync::Arc;
use suite_app::document::{uuid, Document};
use suite_app::export::IfcSchema;
use suite_app::loaders::ifc_facts::{Facet, IfcFacts};
use suite_app::loaders::{load_with, Progress, Source};
use suite_app::model::Model;

/// The sample building with what it lacks beside it: stairs that turn, a ceiling, a roof plane, a
/// curtain wall and a framed one, a brace, a pile, a beam with bars in it, a hole of its own in a
/// wall askew to the axes, every appliance and every run; on two storeys.
fn everything(library: &Library) -> bim_core::Model {
    let mut model = sample_elements(library);
    let grid = model.grid;
    let mut put = |name: &str, level: &str, shape: Shape, change: &dyn Fn(&mut Element)| -> ElementId {
        let mut e = Element::in_project(&grid, name, Some(level.into()), shape);
        change(&mut e);
        model.add(e).unwrap_or_else(|e| panic!("{name}: {e:?}"))
    };
    let p = DVec2::new;
    let same = |_: &mut Element| {};
    let stair = |shape: StairShape| Shape::Planar(PlanarDef { form: PlanarForm::Stair { base: 0.0, height: 3.0, risers: 17, shape, railing: false }, thickness: 0.15, openings: Vec::new(), build_up: None });
    put("Straight stair", "ground", stair(StairShape::Run { path: vec![p(20.0, 0.0), p(24.0, 0.0)], width: 1.0, winders: 0 }), &same);
    put("Turning stair", "ground", stair(StairShape::Run { path: vec![p(20.0, 4.0), p(23.0, 4.0), p(23.0, 7.0)], width: 1.0, winders: 0 }), &same);
    put("Spiral stair", "ground", stair(StairShape::Spiral { centre: p(28.0, 4.0), foot: p(29.0, 4.0), width: 0.9, turn: 4.0 }), &same);
    let slab = |x: f64, top: f64, thickness: f64, role: SlabRole| Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: vec![p(x, 12.0), p(x + 3.0, 12.0), p(x + 4.0, 15.0), p(x, 15.0)], holes: vec![vec![p(x + 1.0, 13.0), p(x + 1.0, 14.0), p(x + 2.0, 14.0), p(x + 2.0, 13.0)]], top, bulges: Vec::new(), role, slope: None }, thickness, openings: Vec::new(), build_up: None });
    put("Ceiling", "ground", slab(0.0, 2.6, 0.02, SlabRole::Ceiling), &same);
    put("Upper floor", "first", slab(6.0, 3.0, 0.2, SlabRole::Floor), &same);
    let system = |start: DVec2, end: DVec2| SystemDef { start, end, base: 3.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    put("Curtain wall", "first", Shape::System(system(p(20.0, 12.0), p(26.0, 12.0))), &same);
    let framed = library.system_types_of(SystemGroup::TimberFrame).next().expect("a timber frame").id.clone();
    put("Framed wall", "first", Shape::System(system(p(20.0, 16.0), p(24.0, 19.0)).typed_from(library, &framed).expect("its type")), &same);
    let run = |a: DVec3, b: DVec3, profile: ProfileDef, role: LinearRole| Shape::Linear(LinearDef { start: a, end: b, profile, roll: 0.0, role });
    let steel = ProfileDef::steel("HEA 200").expect("a steel profile");
    put("Brace", "ground", run(DVec3::new(0.0, 20.0, 0.0), DVec3::new(3.0, 20.0, 3.0), steel, LinearRole::Member), &same);
    put("Pile", "ground", run(DVec3::new(6.0, 20.0, -12.0), DVec3::new(6.0, 20.0, -0.5), ProfileDef::Circle { diameter: 0.3 }, LinearRole::Member), &|e| *e.kind_data.pile_data_mut() = bim_core::pile::PileData { kind: Some("precast-concrete".into()), ..Default::default() });
    put("Concrete beam", "first", run(DVec3::new(10.0, 20.0, 5.0), DVec3::new(14.0, 23.0, 5.0), ProfileDef::Rectangle { width: 0.3, height: 0.5 }, LinearRole::Member), &|e| e.reinforcement = Some(Default::default()));
    put("Pipe", "ground", run(DVec3::new(20.0, 22.0, 2.0), DVec3::new(24.0, 22.0, 2.0), ProfileDef::Circle { diameter: 0.1 }, LinearRole::Pipe), &same);
    put("Cable tray", "ground", run(DVec3::new(20.0, 24.0, 2.0), DVec3::new(24.0, 24.0, 2.0), ProfileDef::Rectangle { width: 0.3, height: 0.06 }, LinearRole::CableTray), &same);
    // a wall askew to the axes, with a hole that is an element of its own
    let (from, along) = (p(0.0, 30.0), p(0.8, 0.6));
    put("Skewed wall", "first", Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: from, end: from + along * 5.0, base: 3.0, height: 2.7 }, thickness: 0.2, openings: Vec::new(), build_up: None }), &same);
    let hole = PointDef { at: (from + along * 2.0).extend(4.0), rotation: along.y.atan2(along.x), size: DVec3::new(0.6, 0.2, 0.5), opening: Some(OpeningKind::Void), mirrored: false, role: PointRole::Object };
    put("Hole", "first", Shape::Point(hole), &same);
    for (k, role) in PointRole::APPLIANCES.into_iter().enumerate() {
        let (size, above) = role.usual();
        put(&format!("Appliance {k}"), "ground", Shape::Point(PointDef { at: DVec3::new(3.0 * k as f64, 40.0, above), rotation: 0.3, size, opening: None, mirrored: false, role }), &same);
    }
    model
}

/// What an element is, to compare it by.
#[derive(Debug, Clone, PartialEq)]
struct Told {
    class: String,
    name: String,
    of_type: String,
    storey: String,
    lo: DVec3,
    hi: DVec3,
    volume: f64,
}

fn props(model: &Model, id: u64) -> BTreeMap<String, String> {
    model.element_props(id).into_iter().collect()
}

/// What the file says of record `id` itself: its class and its name.
fn record(facts: &IfcFacts, id: u64) -> BTreeMap<String, String> {
    facts.of(id as u32).into_iter().filter(|f| f.facet == Facet::Attributes).flat_map(|f| f.rows).collect()
}

/// The element that prefab unit `id` of a file is a part of. A framed wall is written as its units:
/// they have its body, the wall itself (written before them) has none.
fn whole(facts: &IfcFacts, id: u64) -> u64 {
    let (class, name) = facts.of(id as u32).into_iter().find(|f| f.facet == Facet::PartOf).and_then(|f| f.rows.into_iter().next()).expect("a unit is part of something");
    (1..id).rev().find(|k| Some(&*class) == record(facts, *k).get("Class").map(String::as_str) && Some(&*name) == record(facts, *k).get("Name").map(String::as_str)).expect("what it is part of")
}

/// The elements of a model that are bodies, by the name that says which each is. `wholes`: the
/// prefab units of a file as the element they make.
fn told(model: &Model, wholes: bool) -> BTreeMap<String, Told> {
    let facts = model.project.facts.as_ref();
    let mut whole_of: BTreeMap<u64, u64> = BTreeMap::new();
    let mut corners: BTreeMap<u64, Vec<[DVec3; 3]>> = BTreeMap::new();
    for layer in &model.layers {
        // (the bars in a beam are beside it, not of its body)
        if layer.name.contains("› IfcReinforcingBar") {
            continue;
        }
        let at = |i: u32| DVec3::from_array(std::array::from_fn(|k| layer.positions[3 * i as usize + k] as f64));
        for (id, first, count) in &layer.elements {
            let of = *whole_of.entry(*id).or_insert_with(|| match facts {
                Some(facts) if wholes && props(model, *id).get("IfcType").is_some_and(|c| c == "IfcElementAssembly") => whole(facts, *id),
                _ => *id,
            });
            corners.entry(of).or_default().extend(layer.indices[*first as usize..(first + count) as usize].chunks_exact(3).map(|t| [at(t[0]), at(t[1]), at(t[2])]));
        }
    }
    let anchor = model.origins.first().and_then(|o| o.anchor).unwrap_or_default();
    let mut out = BTreeMap::new();
    let mut numbers: BTreeMap<String, usize> = BTreeMap::new();
    for (id, triangles) in corners {
        let props = facts.map_or_else(|| props(model, id), |f| record(f, id));
        let get = |k: &str| props.get(k).cloned().unwrap_or_default();
        let class = if facts.is_some() { get("Class") } else { get("class") };
        if class == "IfcOpeningElement" || class == "IfcReinforcingBar" {
            continue;
        }
        let mut lo = DVec3::MAX;
        let mut hi = DVec3::MIN;
        for corner in triangles.iter().flatten() {
            lo = lo.min(*corner);
            hi = hi.max(*corner);
        }
        let volume = triangles.iter().map(|[a, b, c]| (*a - lo).dot((*b - lo).cross(*c - lo))).sum::<f64>() / 6.0;
        let (of_type, storey) = match facts {
            Some(facts) => {
                let ty = facts.of(id as u32).into_iter().find(|f| f.facet == Facet::Type);
                (ty.and_then(|t| t.rows.into_iter().find(|(k, _)| k == "Name")).map(|(_, v)| v).unwrap_or_default(), facts.storey_of(id as u32).unwrap_or_default())
            }
            None => {
                let ty = if ["IfcBeam", "IfcColumn", "IfcMember", "IfcPile", "IfcDuctSegment", "IfcPipeSegment", "IfcCableCarrierSegment"].contains(&class.as_str()) { get("Profile") } else { get("Type") };
                (ty, get("level"))
            }
        };
        // (four outer walls have one name: they are told apart by their number)
        let n = numbers.entry(get("Name")).or_insert(0);
        *n += 1;
        out.insert(format!("{} {n}", get("Name")), Told { class, name: get("Name"), of_type, storey, lo: lo + anchor, hi: hi + anchor, volume });
    }
    out
}

/// What IFC has for a class of the Modeller.
fn in_ifc(class: &str) -> &str {
    match class {
        // the plane of a roof is a slab of it
        "IfcRoof" => "IfcSlab",
        class => class,
    }
}

/// How much of a round section the reader may take off: the file has all sides of its outline, the
/// library that meshes it draws a smooth outline with fewer.
const FEWER_SIDES: f64 = 0.05;

/// Every difference between the two is told at once. `round`: the names of the elements the file
/// of the second has as a round outline along a line.
fn compare(one: &BTreeMap<String, Told>, other: &BTreeMap<String, Told>, round: &[&str], what: &str) {
    assert_eq!(one.keys().collect::<Vec<_>>(), other.keys().collect::<Vec<_>>(), "{what}: the elements there are");
    let mut wrong = Vec::new();
    for (key, a) in one {
        let b = &other[key];
        // (the sample building says no level: its elements are on the ground)
        let storey = if a.storey.is_empty() { "Ground floor" } else { &a.storey };
        if (in_ifc(&a.class), &a.name, &a.of_type, storey) != (b.class.as_str(), &b.name, &b.of_type, b.storey.as_str()) {
            wrong.push(format!("{key} is {a:?}, read {b:?}"));
        }
        if !(a.lo.abs_diff_eq(b.lo, 1e-3) && a.hi.abs_diff_eq(b.hi, 1e-3)) {
            wrong.push(format!("{key} reaches from {} to {}, read from {} to {}", a.lo, a.hi, b.lo, b.hi));
        }
        let less = if round.contains(&&*a.name) { FEWER_SIDES } else { 2e-3 };
        let more = b.volume - a.volume;
        if more < -less * a.volume.abs() - 1e-6 || more > 2e-3 * a.volume.abs() + 1e-6 {
            wrong.push(format!("{key} is {} m³, read {} m³", a.volume, b.volume));
        }
    }
    assert!(wrong.is_empty(), "{what}:\n{}", wrong.join("\n"));
}

#[test]
fn a_building_of_everything_is_read_back_from_ifc_as_it_was_made() {
    let library = Library::starter();
    let kernel = everything(&library);
    let mut made = crate::viewer_model(&kernel, &[("ground".into(), "Ground floor".into()), ("first".into(), "First floor".into())], &library);
    made.project.levels = vec![("Ground floor".into(), 0.0), ("First floor".into(), 3.0)];
    made.project.types = bim_library::ifcx::nodes(&library);
    made.project.authored_paths = kernel.iter().map(|e| (e.id.0, uuid(&format!("node/{}", e.id.0)))).collect();
    let was = told(&made, false);
    assert!(was.len() > 40, "{}", was.len());

    let read = |bytes: Vec<u8>| load_with(&Source::Bytes { name: "everything.ifc".into(), data: Arc::new(bytes) }, &Progress::default()).expect("the file is read");
    let global_ids = |m: &Model| {
        let mut all: Vec<String> = m.props.keys().filter_map(|id| props(m, *id).get("GlobalId").cloned()).collect();
        all.sort();
        all
    };
    for schema in [IfcSchema::Ifc4, IfcSchema::Ifc4x3] {
        let bytes = suite_app::export::to_bytes_schema(&made, &Document::from_model(&made), "everything.ifc", schema).expect("it is written");
        let text = String::from_utf8_lossy(&bytes).into_owned();
        // (to look at with another program)
        let keep = |of: &str, bytes: &[u8]| {
            if let Some(folder) = std::env::var_os("OPEN_BIM_KEEP_IFC") {
                std::fs::write(std::path::Path::new(&folder).join(format!("{}{of}.ifc", schema.label().replace(' ', ""))), bytes).unwrap();
            }
        };
        keep("", &bytes);
        // the hole is an opening of its wall, the bars are beside their beam, the windows and
        // the door fill what they stand in
        let count = |class: &str| text.matches(&format!("={class}(")).count();
        assert_eq!((count("IFCRELVOIDSELEMENT"), count("IFCRELFILLSELEMENT"), count("IFCREINFORCINGBAR"), count("IFCBUILDINGSTOREY")), (6, 5, 1, 2));
        // what an appliance is among those of its class
        for (class, kind) in [("IFCWASTETERMINAL", "FLOORWASTE"), ("IFCSWITCHINGDEVICE", "TOGGLESWITCH"), ("IFCUNITARYCONTROLELEMENT", "THERMOSTAT"), ("IFCDAMPER", "FIREDAMPER")] {
            assert_eq!(text.lines().filter(|line| line.contains(&format!("={class}(")) && line.contains(&format!(".{kind}."))).count(), 1, "{class} {kind}");
        }
        // the kinds that follow from how a stair runs
        for kind in ["STRAIGHT_RUN_STAIR", "QUARTER_TURN_STAIR", "SPIRAL_STAIR"] {
            assert_eq!(text.matches(&format!(",.{kind}.);")).count(), 1, "{kind}");
        }
        let back = read(bytes.clone());
        compare(&was, &told(&back, true), &["Pile", "Pipe"], schema.label());

        // written again from what was read it is the same building, by the same ids
        let again = suite_app::export::to_bytes_schema(&back, &Document::from_model(&back), "again.ifc", schema).expect("it is written again");
        keep("-again", &again);
        let twice = read(again.clone());
        compare(&told(&back, false), &told(&twice, false), &[], "read, written and read again");
        assert_eq!(global_ids(&back), global_ids(&twice));
        assert!(!String::from_utf8_lossy(&again).contains("=IFCBUILDINGELEMENTPROXY("), "everything has a class");
    }
}

#[test]
fn a_connection_in_ifcx_has_its_plates_bolts_and_welds_under_it_and_comes_back_as_it_was() {
    let library = Library::starter();
    let mut kernel = bim_core::Model::default();
    let grid = kernel.grid;
    let mut put = |name: &str, a: DVec3, b: DVec3, profile: &str, roll: f64| {
        let shape = Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::steel(profile).unwrap(), roll, role: LinearRole::Member });
        kernel.add(Element::in_project(&grid, name, None, shape)).unwrap()
    };
    put("Column", DVec3::ZERO, DVec3::new(0.0, 0.0, 4.0), "HEA 200", std::f64::consts::FRAC_PI_2);
    put("Beam", DVec3::new(0.0, 0.0, 3.0), DVec3::new(5.0, 0.0, 3.0), "IPE 240", 0.0);
    let joint = kernel.connect_frame().made[0].0;
    let (parts, bolts) = (kernel.evaluate(joint).unwrap(), kernel.bolts(joint));
    let mut made = crate::viewer_model(&kernel, &[], &library);
    made.project.types = bim_library::ifcx::nodes(&library);
    let bytes = suite_app::export::to_bytes(&made, &Document::from_model(&made), "joints.ifcx").expect("it is written");
    let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let nodes = file["data"].as_array().unwrap();
    let class = |n: &serde_json::Value| n["attributes"]["bsi::ifc::class"]["code"].as_str().unwrap_or_default().to_string();
    let assembly = nodes.iter().find(|n| class(n) == "IfcElementAssembly").expect("the connection");
    let under: Vec<&serde_json::Value> = assembly["children"].as_object().unwrap().values().map(|path| nodes.iter().find(|n| n["path"] == *path).unwrap()).collect();
    assert_eq!(under.len(), parts.len());
    // each bolt with its size, its standard and what it is made of
    let fasteners: Vec<_> = under.iter().filter(|n| class(n) == "IfcMechanicalFastener").collect();
    assert_eq!(fasteners.len(), bolts.len());
    let said = |n: &serde_json::Value, key: &str| n["attributes"][format!("bsi::ifc::prop::{key}")].clone();
    for (n, b) in fasteners.iter().zip(&bolts) {
        assert_eq!((said(n, "PredefinedType"), said(n, "NominalDiameter"), said(n, "NominalLength")), ("BOLT".into(), b.d.into(), b.length.into()));
        assert_eq!((said(n, "Grade"), said(n, "Standard")), (b.grade.name().into(), b.standard().into()));
        assert!(n["attributes"]["bsi::ifc::material"].is_object(), "{n}");
    }
    assert!(under.iter().any(|n| class(n) == "IfcPlate") && under.iter().all(|n| n["attributes"]["openaec::derived"] == "part"));
    // read back it is the three elements, the connection made again from what it is
    let back = load_with(&Source::Bytes { name: "joints.ifcx".into(), data: Arc::new(bytes) }, &Progress::default()).expect("the file is read");
    let mut read: Vec<Element> = back.project.elements.iter().filter_map(|d| serde_json::from_value(d.clone()).ok()).collect();
    read.sort_by_key(|e| e.id.0);
    read.dedup_by_key(|e| e.id.0);
    assert_eq!(read.iter().map(|e| e.id).collect::<Vec<_>>(), kernel.iter().map(|e| e.id).collect::<Vec<_>>());
    assert!(back.layers.iter().all(|l| l.indices.is_empty()), "its parts are no elements of their own");
}

#[test]
fn the_bolts_plates_and_welds_of_a_connection_are_elements_of_the_file_and_parts_of_it() {
    let library = Library::starter();
    let mut kernel = bim_core::Model::default();
    let grid = kernel.grid;
    let mut put = |name: &str, shape: Shape| kernel.add(Element::in_project(&grid, name, Some("ground".into()), shape)).unwrap();
    let member = |a: DVec3, b: DVec3, profile: &str, roll: f64| Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::steel(profile).unwrap(), roll, role: LinearRole::Member });
    let outline = [(-1.0, -1.0), (6.0, -1.0), (6.0, 1.0), (-1.0, 1.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
    put("Slab", Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: SlabRole::Floor, slope: None }, thickness: 0.3, openings: Vec::new(), build_up: None }));
    // a beam on the flange of a column that stands on the slab
    put("Column", member(DVec3::ZERO, DVec3::new(0.0, 0.0, 4.0), "HEA 200", std::f64::consts::FRAC_PI_2));
    put("Beam", member(DVec3::new(0.0, 0.0, 3.0), DVec3::new(5.0, 0.0, 3.0), "IPE 240", 0.0));
    let joints: Vec<ElementId> = kernel.connect_frame().made.into_iter().map(|(id, _)| id).collect();
    assert_eq!(joints.len(), 2, "an end plate and a base plate");
    let parts: Vec<Vec<bim_core::Part>> = joints.iter().map(|id| kernel.evaluate(*id).unwrap()).collect();
    let bolts: Vec<bim_library::bolt::Bolt> = joints.iter().flat_map(|id| kernel.bolts(*id)).collect();
    assert_eq!(bolts.len(), 8, "four bolts and four anchors");

    let mut made = crate::viewer_model(&kernel, &[("ground".into(), "Ground floor".into())], &library);
    made.project.levels = vec![("Ground floor".into(), 0.0)];
    made.project.types = bim_library::ifcx::nodes(&library);
    for schema in [IfcSchema::Ifc4, IfcSchema::Ifc4x3] {
        let bytes = suite_app::export::to_bytes_schema(&made, &Document::from_model(&made), "joints.ifc", schema).expect("it is written");
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let of = |class: &str| text.lines().filter(|l| l.contains(&format!("={class}("))).collect::<Vec<_>>();
        let number = |l: &str| l.split('=').next().unwrap().to_string();
        // every bolt with its size and what it is, those of one size of one type
        let said = |v: f64| format!("{}", (v * 1e6).round() / 1e6);
        let written = of("IFCMECHANICALFASTENER");
        assert_eq!(written.len(), 8);
        for b in &bolts {
            let kind = if b.kind == bim_library::bolt::Kind::Anchor { "ANCHORBOLT" } else { "BOLT" };
            let end = format!(",{},{},.{kind}.);", said(b.d), said(b.length));
            assert_eq!(written.iter().filter(|l| l.ends_with(&end)).count(), 4, "{end} {written:?}");
        }
        assert_eq!(of("IFCMECHANICALFASTENERTYPE").len(), 2);
        // each connection is an assembly without a shape, and all its parts are parts of it
        let assemblies = of("IFCELEMENTASSEMBLY");
        assert_eq!(assemblies.len(), 2);
        let mut taken = Vec::new();
        for assembly in &assemblies {
            assert!(joints.iter().any(|id| assembly.contains(&format!(",$,'{}',.FACTORY.", id.0))), "no shape: {assembly}");
            let relation = of("IFCRELAGGREGATES").into_iter().find(|l| l.contains(&format!(",{},(", number(assembly)))).expect("it has parts");
            let list = relation.rsplit_once('(').unwrap().1.trim_end_matches("));");
            taken.push(list.split(',').map(str::to_string).collect::<Vec<_>>());
        }
        let mut counts = [taken.iter().map(Vec::len).collect::<Vec<_>>(), parts.iter().map(Vec::len).collect()];
        counts.iter_mut().for_each(|c| c.sort());
        assert_eq!(counts[0], counts[1]);
        let taken = taken.concat();
        for class in ["IFCMECHANICALFASTENER", "IFCPLATE", "IFCFASTENER", "IFCBUILDINGELEMENTPART"] {
            assert!(!of(class).is_empty() && of(class).iter().all(|l| taken.contains(&number(l))), "{class}");
        }
        // the storey has the connection, not its parts beside it
        let contained = of("IFCRELCONTAINEDINSPATIALSTRUCTURE").concat();
        let list: Vec<&str> = contained.rsplit_once(",(").unwrap().1.split(')').next().unwrap().split(',').collect();
        assert!(assemblies.iter().all(|a| list.contains(&&*number(a))) && taken.iter().all(|t| !list.contains(&&**t)), "{contained}");

        // and read back each is there, as large as it was made
        let back = load_with(&Source::Bytes { name: "joints.ifc".into(), data: Arc::new(bytes) }, &Progress::default()).expect("the file is read");
        let told = told(&back, false);
        for (class, own) in [("IfcMechanicalFastener", bim_core::bolt::CLASS), ("IfcPlate", "IfcPlate"), ("IfcFastener", "IfcFastener")] {
            let read: Vec<&Told> = told.values().filter(|t| t.class == class).collect();
            let was: Vec<f64> = parts.iter().flatten().filter(|p| p.class == own).map(|p| p.solid.volume()).collect();
            assert_eq!(read.len(), was.len(), "{class}");
            let (is, was) = (read.iter().map(|t| t.volume).sum::<f64>(), was.iter().sum::<f64>());
            assert!((is / was - 1.0).abs() < 0.01, "{class}: {is} m³ of {was}");
        }
    }
}
