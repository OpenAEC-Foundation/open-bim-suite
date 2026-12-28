//! Usual Dutch build-ups: the layered walls, floors, roofs and ceilings a Dutch house or a small
//! utility building is commonly made of, for the Dutch library beside the single layers of the INB
//! template and of Ocondat; and its usual doors, windows and stairs ([`objects`]).
//!
//! These are the suite's own examples, not taken from a source: constructions every Dutch
//! builder knows (a cavity wall of brick and sand-lime brick, a timber-frame facade, a
//! hollow-core floor with a screed, a warm flat roof), with layer thicknesses as they are
//! commonly built now. They are a start to change, not a specification: the thermal
//! resistance, the fire and sound performance and the structure of a build-up are the
//! designer's to check.
//!
//! - A build-up is named by the rule (its layers and its thickness), in every language.
//! - Its id is `nl.<role>.<what it is>`.
//! - Its NL-SfB code is the rule's, but for the internal walls the rule takes for external
//!   ones: a party wall of two leaves with a cavity, and partitions whose studs are filled
//!   with insulation.
//! - The rafters, purlins, battens and studs ([`members`]) are the sawn sizes of Project Ocondat's
//!   table, each with what it does; which of them carries a roof is calculated, not looked up here.
//! - It says whether it bears ([`bears`]): what such a construction is commonly made to do. Whether
//!   the wall of a building does is the designer's to say.
//! - Its materials are the starter library's and the INB template's, and those of the general
//!   library that a tiled, a green and a steel roof need besides ([`materials`]).

use crate::buildup::{BuildUp, Layer, Role};
use crate::ils::Delivery;
use crate::lod::Lod;
use crate::material::{Material, Names};
use crate::object::{ObjectGroup, ObjectType};
use crate::profile::{LinearRole, LinearType, MemberKind, ProfileShape};

/// The materials the build-ups and the objects need that the INB template lacks: the general
/// library's.
fn materials() -> Vec<Material> {
    let needed = ["roof-tile", "concrete-roof-tile", "sedum", "roof-substrate", "drainage-layer", "steel-deck", "plaster", "hardwood"];
    crate::material::common().into_iter().filter(|m| needed.contains(&m.key.as_str())).collect()
}

/// Whether the build-up `id` is one that commonly bears: every external and party wall by its inner
/// leaf, every floor and roof, but not a partition of studs, nor the skin of a roof that lies on
/// rafters of its own. Nothing is said of a ceiling: IFC asks it of none.
fn bears(id: &str, role: Role) -> Option<bool> {
    const SKINS: [&str; 5] = ["wall.metal-stud-100", "wall.metal-stud-125-double-board", "wall.metal-stud-150-double-board", "wall.timber-stud-114", "roof.tiled-pir-on-boards"];
    (role != Role::Ceiling).then(|| !SKINS.contains(&id))
}

/// The build-ups, walls first.
pub fn buildups() -> Vec<BuildUp> {
    use Role::*;
    let b = |id: &str, role, code: Option<&str>, layers: &[(&str, f64)]| BuildUp { code: code.map(str::to_string), delivery: Delivery { load_bearing: bears(id, role), ..Delivery::default() }, ..BuildUp::new(&format!("nl.{id}"), role, layers.iter().map(|&(material, millimetres)| Layer::new(material, millimetres / 1000.0)).collect()) };
    vec![
        // external walls: cavity walls of brick, from the exterior in
        b("wall.cavity-mineral-wool-sand-lime-100", Wall, None, &[("brick", 100.0), ("air", 40.0), ("mineral-wool", 140.0), ("sand-lime", 100.0)]),
        b("wall.cavity-mineral-wool-sand-lime-120", Wall, None, &[("brick", 100.0), ("air", 40.0), ("mineral-wool", 140.0), ("sand-lime", 120.0)]),
        b("wall.cavity-mineral-wool-sand-lime-150", Wall, None, &[("brick", 100.0), ("air", 40.0), ("mineral-wool", 140.0), ("sand-lime", 150.0)]),
        b("wall.cavity-pir-sand-lime-100", Wall, None, &[("brick", 100.0), ("air", 40.0), ("insulation-pir", 120.0), ("sand-lime", 100.0)]),
        b("wall.cavity-pir-concrete-200", Wall, None, &[("brick", 100.0), ("air", 40.0), ("insulation-pir", 120.0), ("concrete", 200.0)]),
        b("wall.cavity-eps-porous-brick-100", Wall, None, &[("brick", 100.0), ("air", 40.0), ("insulation-eps", 140.0), ("brick-porous", 100.0)]),
        // external walls: timber frame, with cladding or with a brick outer leaf
        b("wall.timber-frame-cladding-184", Wall, None, &[("timber-cladding", 20.0), ("air", 28.0), ("breather-membrane", 0.5), ("timber-frame-insulated", 184.0), ("vapour-control-membrane", 0.2), ("gypsum-board", 12.5)]),
        b("wall.timber-frame-cladding-235", Wall, None, &[("timber-cladding", 20.0), ("air", 28.0), ("breather-membrane", 0.5), ("timber-frame-insulated", 235.0), ("vapour-control-membrane", 0.2), ("gypsum-board", 12.5)]),
        b("wall.timber-frame-brick-184", Wall, None, &[("brick", 100.0), ("air", 40.0), ("breather-membrane", 0.5), ("osb", 12.0), ("timber-frame-insulated", 184.0), ("vapour-control-membrane", 0.2), ("gypsum-board", 12.5)]),
        b("wall.clt-cladding-100", Wall, None, &[("timber-cladding", 20.0), ("air", 28.0), ("breather-membrane", 0.5), ("mineral-wool", 160.0), ("timber-clt", 100.0)]),
        // internal walls: a party wall of two leaves, and partitions
        b("wall.party-sand-lime-120-cavity-60", Wall, Some("22"), &[("sand-lime", 120.0), ("air", 60.0), ("sand-lime", 120.0)]),
        b("wall.metal-stud-100", Wall, Some("22"), &[("gypsum-board", 12.5), ("metal-stud-insulated", 75.0), ("gypsum-board", 12.5)]),
        b("wall.metal-stud-125-double-board", Wall, Some("22"), &[("gypsum-board", 12.5), ("gypsum-board", 12.5), ("metal-stud-insulated", 75.0), ("gypsum-board", 12.5), ("gypsum-board", 12.5)]),
        b("wall.metal-stud-150-double-board", Wall, Some("22"), &[("gypsum-board", 12.5), ("gypsum-board", 12.5), ("metal-stud-insulated", 100.0), ("gypsum-board", 12.5), ("gypsum-board", 12.5)]),
        b("wall.timber-stud-114", Wall, Some("22"), &[("gypsum-board", 12.5), ("timber-frame-insulated", 89.0), ("gypsum-board", 12.5)]),
        // floors, from the top down: on the ground with insulation under the slab, and storeys
        b("floor.ground-hollow-core-200-eps", Floor, None, &[("screed", 70.0), ("hollow-core-concrete", 200.0), ("insulation-eps", 150.0)]),
        b("floor.ground-concrete-200-eps", Floor, None, &[("screed", 70.0), ("concrete", 200.0), ("insulation-eps", 150.0)]),
        b("floor.ground-screed-pir-concrete", Floor, None, &[("screed", 70.0), ("insulation-pir", 100.0), ("concrete", 200.0)]),
        b("floor.storey-hollow-core-200", Floor, None, &[("screed", 70.0), ("hollow-core-concrete", 200.0)]),
        b("floor.storey-hollow-core-260", Floor, None, &[("screed", 70.0), ("hollow-core-concrete", 260.0)]),
        b("floor.storey-concrete-260", Floor, None, &[("screed", 70.0), ("concrete", 260.0)]),
        b("floor.storey-timber-joists-196", Floor, None, &[("plywood", 18.0), ("timber", 196.0), ("gypsum-board", 12.5)]),
        b("floor.storey-clt-160", Floor, None, &[("screed", 50.0), ("mineral-wool", 30.0), ("timber-clt", 160.0)]),
        // roofs, from the top down: warm flat roofs and an insulated pitched roof
        b("roof.flat-hollow-core-200-pir", Roof, None, &[("roofing", 10.0), ("insulation-pir", 160.0), ("vapour-control-membrane", 0.2), ("hollow-core-concrete", 200.0)]),
        b("roof.flat-concrete-200-pir", Roof, None, &[("roofing", 10.0), ("insulation-pir", 160.0), ("vapour-control-membrane", 0.2), ("concrete", 200.0)]),
        b("roof.flat-timber-joists-221-pir", Roof, None, &[("roofing", 10.0), ("insulation-pir", 160.0), ("vapour-control-membrane", 0.2), ("plywood", 18.0), ("timber", 221.0), ("gypsum-board", 12.5)]),
        b("roof.pitched-timber-insulated-235", Roof, None, &[("breather-membrane", 0.5), ("timber-frame-insulated", 235.0), ("vapour-control-membrane", 0.2), ("gypsum-board", 12.5)]),
        b("roof.flat-clt-160-pir", Roof, None, &[("roofing", 10.0), ("insulation-pir", 160.0), ("vapour-control-membrane", 0.2), ("timber-clt", 160.0)]),
        b("roof.flat-steel-deck-106-pir", Roof, None, &[("roofing", 10.0), ("insulation-pir", 140.0), ("vapour-control-membrane", 0.2), ("steel-deck", 106.0)]),
        b("roof.green-concrete-200-pir", Roof, None, &[("sedum", 30.0), ("roof-substrate", 60.0), ("drainage-layer", 25.0), ("roofing", 10.0), ("insulation-pir", 160.0), ("vapour-control-membrane", 0.2), ("concrete", 200.0)]),
        // tiled roofs: the tiles, the room of the battens they hang on and of the counter battens
        // under these, and the roof below
        b("roof.tiled-timber-insulated-235", Roof, None, &[("roof-tile", 50.0), ("air", 45.0), ("breather-membrane", 0.5), ("timber-frame-insulated", 235.0), ("vapour-control-membrane", 0.2), ("gypsum-board", 12.5)]),
        b("roof.tiled-concrete-tiles-timber-insulated-235", Roof, None, &[("concrete-roof-tile", 50.0), ("air", 45.0), ("breather-membrane", 0.5), ("timber-frame-insulated", 235.0), ("vapour-control-membrane", 0.2), ("gypsum-board", 12.5)]),
        b("roof.tiled-pir-on-boards", Roof, None, &[("roof-tile", 50.0), ("air", 45.0), ("breather-membrane", 0.5), ("insulation-pir", 140.0), ("vapour-control-membrane", 0.2), ("plywood", 18.0)]),
        // ceilings, from the top down: boards on battens, and insulated between the profiles (a
        // suspended ceiling of tiles in a grid is a system type)
        b("ceiling.battens-gypsum", Ceiling, None, &[("timber", 22.0), ("gypsum-board", 12.5)]),
        b("ceiling.battens-gypsum-double", Ceiling, None, &[("timber", 22.0), ("gypsum-board", 12.5), ("gypsum-board", 12.5)]),
        b("ceiling.battens-gypsum-plaster", Ceiling, None, &[("timber", 22.0), ("gypsum-board", 12.5), ("plaster", 3.0)]),
        b("ceiling.insulated-gypsum", Ceiling, None, &[("mineral-wool", 50.0), ("gypsum-board", 12.5)]),
        b("ceiling.insulated-gypsum-double", Ceiling, None, &[("mineral-wool", 50.0), ("gypsum-board", 12.5), ("gypsum-board", 12.5)]),
        b("ceiling.battens-timber-cladding", Ceiling, None, &[("timber", 22.0), ("timber-cladding", 18.0)]),
    ]
}

/// How much larger a frame is than the leaf in it, at each side: a member 67 mm wide with a rebate
/// of 17 mm the leaf lies in.
const PAST_LEAF: f64 = 0.05;

/// The underside of the lintel over the doors and the windows of a storey, above its floor: that
/// of a leaf of 2315 mm in its frame.
const HEAD: f64 = 2.365;

/// The usual doors, windows and stairs of a Dutch house and a small utility building.
///
/// The suite's own examples, as the build-ups are: sizes commonly made, of no maker. They are a
/// start to change, not a specification: whether a door is wide enough, a window opens far enough
/// or a stair is easy enough for the building it is in is the designer's to check.
///
/// - The size of a door or a window is that over its frame, which is the opening it makes in a
///   wall; the size of a door's leaf is in its name and in its properties.
/// - A window hangs with its head in line with that of the doors.
/// - The size of a stair is the width of its flight, the length of its longest side and the height
///   it climbs; its steps are in its properties, under the names IFC has for them.
/// - Its id is `nl.<door, window or stair>.<what it is>`.
pub fn objects() -> Vec<ObjectType> {
    use ObjectGroup::{Door, Stair, Window};
    let mm = |v: f64| format!("{} mm", (v * 1000.0).round());
    let of = |id: String, group, code: &str, material: &str, names: Names, size: [f64; 3], properties: Vec<(&str, String)>| ObjectType {
        code: Some(code.into()),
        material: Some(material.into()),
        lod: Lod::L300,
        properties: properties.into_iter().map(|(name, value)| (name.to_string(), value)).collect(),
        ..ObjectType::new(&format!("nl.{id}"), group, names, size)
    };
    let mut all = Vec::new();
    // doors: `leaves` of a size in a frame `depth` deep, and `beside` them what else the frame holds
    let mut door = |key: &str, code: &str, material: &str, names: [&str; 4], leaves: u32, [width, height]: [f64; 2], depth: f64, beside: f64| {
        let millimetres = |v: f64| (v * 1000.0).round() as u32;
        let leaf = format!("{}{} × {}", if leaves > 1 { format!("{leaves} × ") } else { String::new() }, millimetres(width), millimetres(height));
        let [nl, en, de, fr] = names.map(|name| name.replace("{}", &leaf));
        let id = format!("door.{key}-{}x{}", millimetres(width), millimetres(height));
        let tidy = |v: f64| (v * 1000.0).round() / 1000.0;
        let size = [tidy(f64::from(leaves) * width + beside + 2.0 * PAST_LEAF), depth, tidy(height + PAST_LEAF)];
        all.push(of(id, Door, code, material, Names::new(&nl, &en, &de, &fr), size, vec![("LeafWidth", mm(width)), ("LeafHeight", mm(height)), ("NumberOfLeaves", leaves.to_string())]));
    };
    for height in [2.015, 2.115, 2.315] {
        for width in [0.73, 0.78, 0.83, 0.88, 0.93] {
            door("inner", "32.31", "timber", ["binnendeur {} met kozijn", "inner door {} with frame", "Innentür {} mit Zarge", "porte intérieure {} avec huisserie"], 1, [width, height], 0.09, 0.0);
        }
    }
    door("inner-double", "32.31", "timber", ["dubbele binnendeur {} met kozijn", "double inner door {} with frame", "zweiflügelige Innentür {} mit Zarge", "porte intérieure double {} avec huisserie"], 2, [0.93, 2.315], 0.09, 0.0);
    door("front", "31.31", "hardwood", ["voordeur {} met kozijn", "front door {} with frame", "Haustür {} mit Rahmen", "porte d'entrée {} avec dormant"], 1, [0.93, 2.315], 0.114, 0.0);
    door("front-side-light", "31.31", "hardwood", ["voordeur {} met zijlicht", "front door {} with side light", "Haustür {} mit Seitenteil", "porte d'entrée {} avec châssis latéral"], 1, [0.93, 2.315], 0.114, 0.45);
    door("back", "31.31", "hardwood", ["achterdeur {} met kozijn", "back door {} with frame", "Nebeneingangstür {} mit Rahmen", "porte de service {} avec dormant"], 1, [0.88, 2.315], 0.114, 0.0);
    door("garden", "31.31", "hardwood", ["tuindeuren {} met kozijn", "garden doors {} with frame", "Terrassentüren {} mit Rahmen", "portes-fenêtres {} avec dormant"], 2, [0.83, 2.315], 0.114, 0.0);
    all.push(of("door.sliding-2380x2365".into(), Door, "31.32", "hardwood", Names::new("schuifpui 2380 × 2365", "sliding patio door 2380 × 2365", "Schiebetür 2380 × 2365", "baie coulissante 2380 × 2365"), [2.38, 0.17, HEAD], vec![("NumberOfLeaves", "2".into())]));
    all.push(of("door.garage-2375x2125".into(), Door, "31.3", "steel", Names::new("garagedeur 2375 × 2125", "garage door 2375 × 2125", "Garagentor 2375 × 2125", "porte de garage 2375 × 2125"), [2.375, 0.1, 2.125], Vec::new()));
    // windows, by the size over the frame
    let mut window = |key: &str, code: &str, names: [&str; 4], [width, height]: [f64; 2]| {
        let size = format!("{} × {}", (width * 1000.0_f64).round(), (height * 1000.0_f64).round());
        let [nl, en, de, fr] = names.map(|name| format!("{name} {size}"));
        let id = format!("window.{key}-{}", size.replace(" × ", "x"));
        // (to the millimetre, as it is typed)
        let sill = ((HEAD - height) * 1000.0).round() / 1000.0;
        all.push(ObjectType { base: sill, ..of(id, Window, code, "hardwood", Names::new(&nl, &en, &de, &fr), [width, 0.114, height], Vec::new()) });
    };
    let fixed = ["vast raam", "fixed window", "Festverglasung", "châssis fixe"];
    let turn = ["draai-kiepraam", "tilt-and-turn window", "Drehkippfenster", "fenêtre oscillo-battante"];
    window("fixed", "31.21", fixed, [0.98, 1.465]);
    window("fixed", "31.21", fixed, [1.78, 1.465]);
    window("fixed", "31.21", ["vaste pui", "full-height fixed window", "raumhohe Festverglasung", "châssis fixe toute hauteur"], [0.98, HEAD]);
    window("fixed", "31.21", ["vaste pui", "full-height fixed window", "raumhohe Festverglasung", "châssis fixe toute hauteur"], [2.38, HEAD]);
    window("tilt-turn", "31.22", turn, [0.58, 0.965]);
    window("tilt-turn", "31.22", turn, [0.98, 1.465]);
    window("tilt-turn-fixed", "31.25", ["draai-kiepraam met vast deel", "tilt-and-turn window with fixed light", "Drehkippfenster mit Festteil", "fenêtre oscillo-battante avec partie fixe"], [1.78, 1.465]);
    window("top-hung", "31.22", ["uitzetraam", "top-hung window", "Klappfenster", "fenêtre à l'italienne"], [0.78, 0.665]);
    // stairs: so many risers of a height and goings of a length, in a flight of a width. (A
    // corner of winders is as long as the flight is wide.)
    let mut stair = |key: &str, code: &str, kind: &str, material: &str, names: [&str; 4], width: f64, risers: u32, [riser, going]: [f64; 2], corners: u32| {
        // (each corner takes four treads)
        let straight = risers - 1 - 4 * corners;
        let length = f64::from(straight) * going + f64::from(corners) * width;
        let tidy = |v: f64| (v * 1000.0).round() / 1000.0;
        let steps = vec![("NumberOfRiser", risers.to_string()), ("NumberOfTreads", (risers - 1).to_string()), ("RiserHeight", mm(riser)), ("TreadLength", mm(going))];
        let [nl, en, de, fr] = names;
        let named = |name: &str, risers_word: &str| format!("{name}, {risers} {risers_word}");
        let names = Names::new(&named(nl, "optreden"), &named(en, "risers"), &named(de, "Steigungen"), &named(fr, "hauteurs"));
        all.push(ObjectType { predefined: Some(kind.into()), ..of(format!("stair.{key}-{risers}"), Stair, code, material, names, [width, tidy(length), tidy(f64::from(risers) * riser)], steps) });
    };
    let house = [0.185, 0.22];
    stair("straight", "24.11", "STRAIGHT_RUN_STAIR", "timber", ["rechte houten trap", "straight timber stair", "gerade Holztreppe", "escalier droit en bois"], 0.9, 15, house, 0);
    stair("straight", "24.11", "STRAIGHT_RUN_STAIR", "timber", ["rechte houten trap", "straight timber stair", "gerade Holztreppe", "escalier droit en bois"], 0.9, 16, house, 0);
    stair("quarter-turn", "24.1", "QUARTER_WINDING_STAIR", "timber", ["houten trap met kwart", "timber stair with quarter turn", "viertelgewendelte Holztreppe", "escalier en bois quart tournant"], 0.9, 16, house, 1);
    stair("two-quarter-turns", "24.1", "TWO_QUARTER_WINDING_STAIR", "timber", ["houten trap met twee kwarten", "timber stair with two quarter turns", "zweimal viertelgewendelte Holztreppe", "escalier en bois à deux quarts tournants"], 0.9, 16, house, 2);
    stair("concrete", "24.11", "STRAIGHT_RUN_STAIR", "precast-concrete", ["rechte betontrap, 1200 breed", "straight concrete stair, 1200 wide", "gerade Betontreppe, 1200 breit", "escalier droit en béton, largeur 1200"], 1.2, 20, [0.17, 0.28], 0);
    all
}

/// The timber members of a roof and of a framed wall: the sizes Ocondat's table has, as what they are
/// commonly used for. Battens are the small sizes, rafters the ones up to 71 mm wide, purlins those
/// from 71 mm, studs the planed sizes 38 mm wide.
pub fn members() -> Vec<LinearType> {
    use MemberKind::{Batten, Purlin, Rafter, Stud};
    let sizes: [(MemberKind, &[[u32; 2]]); 4] = [
        (Rafter, &[[46, 146], [46, 171], [71, 146], [71, 171], [71, 196], [71, 221]]),
        (Purlin, &[[71, 171], [71, 196], [71, 221], [96, 171], [96, 196], [96, 221]]),
        (Batten, &[[22, 100], [38, 38], [44, 44], [44, 70]]),
        (Stud, &[[38, 89], [38, 121], [38, 140], [38, 156], [38, 184], [38, 235]]),
    ];
    let metres = |mm: u32| f64::from(mm) / 1000.0;
    let of = |kind: MemberKind, [width, depth]: [u32; 2]| {
        let id = format!("nl.member.{}-{width}x{depth}", kind.label(crate::Lang::En).to_lowercase());
        // (those of a roof are part of it; a stud has the code of the structure, by rule)
        LinearType { member: Some(kind), code: (kind != Stud).then(|| "27".to_string()), ..LinearType::new(&id, LinearRole::Member, "spruce", ProfileShape::Rectangle { width: metres(width), depth: metres(depth) }) }
    };
    sizes.into_iter().flat_map(|(kind, sizes)| sizes.iter().map(move |size| of(kind, *size))).collect()
}

/// The Dutch library: the types of the INB template, with them the materials and the types of
/// one material of Project Ocondat that the template lacks, the usual Dutch layered build-ups, the
/// timber members, and the usual doors, windows and stairs.
pub fn library() -> crate::Library {
    let mut library = crate::inb::library();
    library.merge(&crate::ocondat::library());
    let own = crate::Library { materials: [library.materials.clone(), materials()].concat(), buildups: buildups(), linear_types: members(), object_types: objects(), ..crate::Library::default() };
    library.merge(&own);
    library
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Lang, Library};
    use std::collections::HashSet;

    #[test]
    fn every_build_up_checks_against_the_templates_materials_and_has_a_code() {
        let mut dutch = crate::inb::library();
        dutch.merge(&Library { materials: materials(), ..Library::default() });
        let all = buildups();
        let ids: HashSet<&str> = all.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids.len(), all.len(), "ids are unique");
        for b in &all {
            assert!(b.id.starts_with("nl.") && b.layers.len() > 1, "{}", b.id);
            dutch.add_buildup(b.clone()).unwrap_or_else(|e| panic!("{}: {e}", b.id));
            assert!(crate::nlsfb::valid(&b.nlsfb(&dutch.materials)), "{}", b.id);
        }
        // their names by rule are told apart in each role
        for role in Role::ALL {
            let names: Vec<String> = all.iter().filter(|b| b.role == role).map(|b| b.rule_name(&dutch.materials, Lang::Nl)).collect();
            assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len(), "{role:?}: {names:?}");
        }
    }

    #[test]
    fn a_build_up_says_whether_it_bears_and_a_door_and_a_window_their_size() {
        let dutch = library();
        let bears = |id: &str| dutch.buildup(id).unwrap_or_else(|| panic!("{id}")).load_bearing(&dutch.materials);
        assert_eq!((bears("nl.wall.cavity-pir-concrete-200"), bears("nl.wall.metal-stud-100"), bears("nl.floor.storey-clt-160"), bears("nl.roof.tiled-pir-on-boards")), (Some(true), Some(false), Some(true), Some(false)));
        // every one of them says so, and of a ceiling it is not asked
        for b in buildups() {
            assert!(!b.missing(&dutch.materials).contains(&crate::ils::Missing::LoadBearing), "{}", b.id);
            assert_eq!(b.delivery_properties(&dutch.materials).iter().any(|(name, _)| *name == "LoadBearing"), b.role != Role::Ceiling, "{}", b.id);
        }
        let nodes = crate::ifcx::nodes(&dutch);
        let sizes = |id: &str| {
            let path = crate::object::path(id);
            let of = &nodes.iter().find(|n| n["path"] == path.as_str()).unwrap_or_else(|| panic!("{id}"))["attributes"];
            (of["bsi::ifc::prop::Width"].as_f64(), of["bsi::ifc::prop::Height"].as_f64())
        };
        assert_eq!(sizes("nl.window.fixed-980x1465"), (Some(0.98), Some(1.465)));
        assert_eq!(sizes("nl.door.inner-880x2315"), (Some(0.98), Some(2.365)));
        assert_eq!(sizes("nl.stair.straight-15"), (None, None));
    }

    #[test]
    fn a_rafter_a_purlin_and_a_batten_are_sizes_of_the_table_and_say_what_they_do() {
        let dutch = library();
        let ocondat = crate::ocondat::library();
        let all = members();
        assert_eq!(dutch.linear_types.iter().filter(|t| t.role == LinearRole::Member).count(), all.len(), "each is in the library");
        for t in &all {
            assert!(ocondat.linear_types.iter().any(|o| o.material == t.material && o.profile == t.profile), "{} is a size of the table", t.id);
        }
        let of = |id: &str| dutch.linear_type(id).unwrap_or_else(|| panic!("{id}"));
        let rafter = of("nl.member.rafter-71x196");
        assert_eq!((rafter.ifc(), rafter.nlsfb().as_str()), (("IfcMember", "IfcMemberType", "RAFTER"), "27"));
        assert_eq!(Lang::ALL.map(|lang| dutch.linear_name(&rafter.id, lang).unwrap()), Lang::ALL.map(|lang| format!("{} 71x196", MemberKind::Rafter.label(lang))));
        assert_eq!((of("nl.member.purlin-71x196").ifc().2, of("nl.member.batten-38x38").ifc().2, of("nl.member.stud-38x140").nlsfb().as_str()), ("PURLIN", "USERDEFINED", "28"));
        // it goes to a file as what it is, and comes back
        let file = crate::ifcx::file(&dutch, "test", "test", "2026-12-28T00:00:00Z");
        let path = crate::ifcx::linear_type_path(&rafter.id);
        let node = file["data"].as_array().unwrap().iter().find(|n| n["path"] == path.as_str()).unwrap();
        assert_eq!(node["attributes"]["bsi::ifc::prop::PredefinedType"], "RAFTER");
        assert_eq!(crate::ifcx::read(&file).unwrap().linear_type(&rafter.id), Some(rafter));
    }

    #[test]
    fn a_tiled_roof_and_a_ceiling_are_of_the_dutch_library() {
        let dutch = library();
        let of = |id: &str| dutch.buildup(id).unwrap_or_else(|| panic!("{id}"));
        let tiled = of("nl.roof.tiled-timber-insulated-235");
        assert_eq!((tiled.nlsfb(&dutch.materials).as_str(), tiled.layers[0].material.as_str()), ("27", "roof-tile"));
        assert_eq!((tiled.thickness() * 10_000.0).round(), 3432.0);
        let ceilings = dutch.buildups_of(Role::Ceiling).count();
        assert_eq!((ceilings, of("nl.ceiling.battens-gypsum").nlsfb(&dutch.materials).as_str()), (6, "45"));
    }

    #[test]
    fn the_doors_windows_and_stairs_are_of_the_sizes_their_names_say() {
        let dutch = library();
        let of = |id: &str| dutch.object_type(id).unwrap_or_else(|| panic!("{id}"));
        let all = objects();
        assert_eq!(all.len(), dutch.object_types.len(), "every one is in the library");
        for group in [ObjectGroup::Door, ObjectGroup::Window, ObjectGroup::Stair] {
            for lang in Lang::ALL {
                let names: HashSet<&str> = dutch.object_types_of(group).map(|o| o.name(lang)).collect();
                assert_eq!(names.len(), dutch.object_types_of(group).count(), "{group:?} {lang:?}");
            }
        }
        let said = |o: &ObjectType, name: &str| o.properties.iter().find(|(key, _)| key == name).and_then(|(_, value)| value.trim_end_matches(" mm").parse::<f64>().ok());
        for o in &all {
            let [width, _, height] = o.size.map(|v| (v * 1000.0).round());
            match o.group {
                // the leaves lie in the frame, which is some way larger at each side
                ObjectGroup::Door => {
                    if let (Some(leaf), Some(tall), Some(leaves)) = (said(o, "LeafWidth"), said(o, "LeafHeight"), said(o, "NumberOfLeaves")) {
                        assert!(width >= leaves * leaf + 100.0 && height == tall + 50.0, "{}", o.id);
                        assert!(o.name(Lang::Nl).contains(&format!("{leaf} × {tall}")), "{}", o.id);
                    }
                }
                // the heads are in line
                ObjectGroup::Window => assert_eq!((o.base * 1000.0).round() + height, 2365.0, "{}", o.id),
                // the risers make its height; a step up and a step along are together a pace
                _ => {
                    let (risers, riser, going) = (said(o, "NumberOfRiser").unwrap(), said(o, "RiserHeight").unwrap(), said(o, "TreadLength").unwrap());
                    assert_eq!(risers * riser, height, "{}", o.id);
                    assert!((570.0..=640.0).contains(&(2.0 * riser + going)), "{}", o.id);
                }
            }
        }
        let inner = of("nl.door.inner-880x2315");
        assert_eq!((inner.size, inner.nlsfb().as_str(), inner.is_external()), ([0.98, 0.09, 2.365], "32.31", false));
        assert!(of("nl.door.front-930x2315").is_external() && of("nl.window.fixed-980x1465").is_external());
        assert_eq!(of("nl.stair.straight-16").size, [0.9, 3.3, 2.96]);
    }

    #[test]
    fn a_cavity_wall_a_party_wall_and_a_ground_floor() {
        let dutch = {
            let mut library = crate::inb::library();
            library.merge(&Library { buildups: buildups(), materials: library.materials.clone(), ..Library::default() });
            library
        };
        let of = |id: &str| dutch.buildup(id).unwrap_or_else(|| panic!("{id}"));
        let cavity = of("nl.wall.cavity-mineral-wool-sand-lime-100");
        assert_eq!(dutch.name(&cavity.id, Lang::Nl).as_deref(), Some("Metselwerk-spouw-minerale wol-kalkzandsteen 380"));
        assert_eq!((cavity.thickness(), cavity.nlsfb(&dutch.materials).as_str()), (0.38, "21"));
        // a party wall has a cavity and is an internal wall all the same; a partition too
        let party = of("nl.wall.party-sand-lime-120-cavity-60");
        assert_eq!((party.rule_code(&dutch.materials), party.nlsfb(&dutch.materials).as_str(), party.thickness()), ("21", "22", 0.3));
        assert_eq!(of("nl.wall.metal-stud-125-double-board").nlsfb(&dutch.materials), "22");
        let ground = of("nl.floor.ground-hollow-core-200-eps");
        assert_eq!((dutch.name(&ground.id, Lang::En).as_deref(), ground.nlsfb(&dutch.materials).as_str()), (Some("Screed-hollow-core slab-EPS insulation 420"), "23"));
        assert_eq!(of("nl.roof.flat-hollow-core-200-pir").nlsfb(&dutch.materials), "27");
    }
}
