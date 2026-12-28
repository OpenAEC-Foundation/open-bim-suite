use super::*;

/// A door as an earlier file wrote it: no object type in it.
const OLD_DOOR: &str = r#"{"id":7,"name":"Door","tile":{"x":0,"y":0},"shape":{"point":{"at":[1.0,0.0,0.0],"size":[0.93,0.1,2.315],"opening":"door"}}}"#;

#[test]
fn an_element_of_an_earlier_file_has_no_object_type_and_writes_none() {
    let old: Element = serde_json::from_str(OLD_DOOR).unwrap();
    assert_eq!(old.object_type, None);
    // read and written again, it is as it was: no object type is written for none
    let written = serde_json::to_string(&old).unwrap();
    assert!(!written.contains("object_type"), "{written}");
    assert_eq!(serde_json::from_str::<Element>(&written).unwrap(), old);
    // set, it is written, and read back
    let typed = Element { object_type: Some("object.door".into()), ..old };
    let written = serde_json::to_string(&typed).unwrap();
    assert!(written.contains(r#""object_type":"object.door""#), "{written}");
    assert_eq!(serde_json::from_str::<Element>(&written).unwrap(), typed);
}

#[test]
fn a_reshaped_element_keeps_its_object_type() {
    let mut door: Element = serde_json::from_str(OLD_DOOR).unwrap();
    door.object_type = Some("object.door".into());
    let shape = door.shape.clone();
    assert_eq!(door.reshaped(&TileGrid::default(), shape).object_type.as_deref(), Some("object.door"));
}

fn linear(start: DVec3, end: DVec3, role: LinearRole) -> Element {
    Element::in_project(&TileGrid::default(), "L", None, Shape::Linear(LinearDef { start, end, profile: ProfileDef::Circle { diameter: 0.2 }, roll: 0.0, role }))
}

#[test]
fn the_kind_of_a_linear_element_follows_its_fields_in_one_order() {
    let up = (DVec3::ZERO, DVec3::new(0.0, 0.0, 3.0));
    let flat = (DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0));
    let slanted = (DVec3::ZERO, DVec3::new(3.0, 0.0, 3.0));
    let kind = |e: &Element| e.linear_kind();
    assert_eq!(kind(&linear(up.0, up.1, LinearRole::Member)), Some(LinearKind::Column));
    assert_eq!(kind(&linear(flat.0, flat.1, LinearRole::Member)), Some(LinearKind::Beam));
    assert_eq!(kind(&linear(slanted.0, slanted.1, LinearRole::Member)), Some(LinearKind::Member));
    assert_eq!(kind(&linear(DVec3::ZERO, DVec3::ZERO, LinearRole::Member)), Some(LinearKind::Member));
    // a service by its role, whichever way it runs
    assert_eq!(kind(&linear(up.0, up.1, LinearRole::Duct)), Some(LinearKind::Duct));
    assert_eq!(kind(&linear(flat.0, flat.1, LinearRole::Pipe)), Some(LinearKind::Pipe));
    assert_eq!(kind(&linear(flat.0, flat.1, LinearRole::CableTray)), Some(LinearKind::CableTray));
    // a bar before the role and the axis
    let mut bar = linear(up.0, up.1, LinearRole::Member);
    bar.kind_data = crate::kind_data::LinearData::Bar(Default::default());
    assert_eq!(kind(&bar), Some(LinearKind::ReinforcingBar));
    let mut pile = bar.clone();
    pile.kind_data.pile_mut().number = Some(3);
    assert_eq!(kind(&pile), Some(LinearKind::Pile));
    let mut typed = linear(flat.0, flat.1, LinearRole::Pipe);
    typed.kind_data.pile_data_mut();
    assert_eq!(kind(&typed), Some(LinearKind::Pile));
    // what is no linear element has none
    assert_eq!(kind(&Element::in_project(&TileGrid::default(), "W", None, Shape::Planar(wall(Vec::new())))), None);
}

#[test]
fn the_class_of_a_linear_element_is_the_class_of_its_kind() {
    let up = DVec3::new(0.0, 0.0, 3.0);
    for (e, class) in [
        (linear(DVec3::ZERO, up, LinearRole::Member), "IfcColumn"),
        (linear(DVec3::ZERO, DVec3::X, LinearRole::Member), "IfcBeam"),
        (linear(DVec3::ZERO, DVec3::new(1.0, 0.0, 1.0), LinearRole::Member), "IfcMember"),
        (linear(DVec3::ZERO, DVec3::X, LinearRole::Duct), "IfcDuctSegment"),
        (linear(DVec3::ZERO, DVec3::X, LinearRole::Pipe), "IfcPipeSegment"),
        (linear(DVec3::ZERO, DVec3::X, LinearRole::CableTray), "IfcCableCarrierSegment"),
    ] {
        assert_eq!(e.class(), class);
        assert_eq!(e.linear_kind().map(LinearKind::ifc_class), Some(class));
    }
}

#[test]
fn what_a_kind_may_do_is_asked_of_the_kind() {
    use LinearKind as K;
    let with = |f: fn(K) -> bool| K::ALL.into_iter().filter(|k| f(*k)).collect::<Vec<_>>();
    assert_eq!(with(K::is_service), [K::Duct, K::Pipe, K::CableTray]);
    assert_eq!(with(K::takes_fall), [K::Pipe]);
    assert_eq!(with(K::takes_grade), [K::Beam, K::Column, K::Member, K::Pile]);
    assert_eq!(with(K::may_carry_reinforcement), [K::Beam, K::Column, K::Member, K::Pile]);
    assert_eq!(with(K::may_register_as_pile), [K::Column]);
    assert_eq!(with(K::may_become_reinforcing_bar), [K::Beam, K::Column, K::Member]);
    assert_eq!(K::ALL.into_iter().filter(|k| !k.has_grips()).collect::<Vec<_>>(), [K::ReinforcingBar]);
    assert_eq!(with(K::is_pile_candidate), [K::Column, K::Pile]);
}

#[test]
fn the_library_and_the_kernel_name_a_kind_the_same_way() {
    use bim_library::LinearRole as R;
    use LinearKind as K;
    // every kind with a type of the library comes back as itself
    for kind in K::ALL.into_iter().filter(|k| *k != K::ReinforcingBar) {
        let role = kind.library_role().expect("a role");
        assert_eq!(K::from(role), kind);
        assert_eq!(role.ifc().0, kind.ifc_class(), "{kind:?}: the library and the kernel agree on the class");
    }
    assert_eq!(K::ReinforcingBar.library_role(), None);
    // a role of the library without a kind of its own is a member, but keeps its class there
    assert_eq!((K::from(R::Mullion), K::from(R::Skirting)), (K::Member, K::Skirting));
    // every role of the library maps, and the services map back to the role they are stored with
    for role in R::ALL {
        assert_eq!(LinearRole::of_library(role).library_role(), if K::from(role).is_service() { Some(role) } else { None });
    }
    for role in [LinearRole::Duct, LinearRole::Pipe, LinearRole::CableTray] {
        assert_eq!(LinearRole::of_library(role.library_role().unwrap()), role);
        assert_eq!(LinearKind::of_service(role).unwrap().service_role(), role);
    }
    assert_eq!(LinearRole::Member.library_role(), None);
}

#[test]
fn the_names_of_roles_in_saved_files_stay_as_written() {
    // the kernel's role in the project file: snake_case, a member left out
    let names: Vec<String> = [LinearRole::Member, LinearRole::Duct, LinearRole::Pipe, LinearRole::CableTray].iter().map(|r| serde_json::to_string(r).unwrap()).collect();
    assert_eq!(names, ["\"member\"", "\"duct\"", "\"pipe\"", "\"cable_tray\""]);
    let tray = linear(DVec3::ZERO, DVec3::X, LinearRole::CableTray);
    assert!(serde_json::to_string(&tray).unwrap().contains("\"role\":\"cable_tray\""));
    assert!(!serde_json::to_string(&linear(DVec3::ZERO, DVec3::X, LinearRole::Member)).unwrap().contains("\"role\""));
    let back: Element = serde_json::from_str(&serde_json::to_string(&tray).unwrap()).unwrap();
    assert_eq!(back, tray);
    // the library's role in its files: kebab-case
    let names: Vec<String> = bim_library::LinearRole::ALL.iter().map(|r| serde_json::to_string(r).unwrap()).collect();
    assert_eq!(names, ["\"column\"", "\"beam\"", "\"member\"", "\"mullion\"", "\"skirting\"", "\"pipe\"", "\"duct\"", "\"cable-tray\"", "\"pile\""]);
}

#[test]
fn a_floor_made_a_roof_is_the_same_planar_element_with_another_class() {
    let floor = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline: vec![DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: SlabRole::Floor, slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let class = |s: &Shape| Element::in_project(&TileGrid::default(), "Slab", None, s.clone()).class();
    assert_eq!(class(&floor), "IfcSlab");
    let roof = floor.with_slab_role(SlabRole::Roof).expect("a slab");
    let ceiling = floor.with_slab_role(SlabRole::Ceiling).expect("a slab");
    assert_eq!((class(&roof), class(&ceiling)), ("IfcRoof", "IfcCovering"));
    // nothing else of it changed: it is not made again
    assert_eq!(roof.with_slab_role(SlabRole::Floor), Some(floor.clone()));
    // a wall is no slab
    assert_eq!(Shape::Planar(wall(Vec::new())).with_slab_role(SlabRole::Roof), None);
}

fn wall(openings: Vec<Opening>) -> PlanarDef {
    PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings, build_up: None }
}

/// The solid of a planar element in one piece.
fn planar_solid(p: &PlanarDef) -> Result<Solid, Refusal> {
    planar_solids(p).map(|mut pieces| {
        assert_eq!(pieces.len(), 1, "one piece");
        pieces.remove(0)
    })
}

fn at(along: f64, sill: f64, width: f64, height: f64) -> Opening {
    Opening { along, sill, width, height, framing: None }
}

/// The volume of a 5 × 3 m wall 0.2 thick with `area` square metres of its elevation taken out.
fn less(area: f64) -> f64 {
    (5.0 * 3.0 - area) * 0.2
}

#[test]
fn a_slab_edge_with_a_bulge_bows_and_is_read_back() {
    // a 2 × 2 square whose east edge is a half circle outward (it runs north, bowing right)
    let outline = vec![DVec2::ZERO, DVec2::new(2.0, 0.0), DVec2::new(2.0, 2.0), DVec2::new(0.0, 2.0)];
    let ring = bowed(&outline, &[0.0, 1.0]);
    assert_eq!(ring.len(), 3 + 16);
    assert!(ring.iter().any(|p| (*p - DVec2::new(3.0, 1.0)).length() < 1e-9), "the arc reaches a metre out: {ring:?}");
    let form = PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: vec![0.0, 1.0], role: Default::default(), slope: None };
    let slab = PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None };
    let solid = planar_solid(&slab).unwrap();
    let area = 4.0 + std::f64::consts::PI / 2.0;
    assert!((solid.volume() - 0.2 * area).abs() < 0.2 * 0.02, "{}", solid.volume());
    // written and read, the bulges are kept; a slab without them writes none
    let text = serde_json::to_string(&slab).unwrap();
    assert_eq!(serde_json::from_str::<PlanarDef>(&text).unwrap(), slab);
    let straight = PlanarDef { form: PlanarForm::Slab { outline: vec![DVec2::ZERO, DVec2::X, DVec2::Y], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, ..slab.clone() };
    assert!(!serde_json::to_string(&straight).unwrap().contains("bulges"));
}

#[test]
fn a_wall_is_its_elevation_extruded_through_its_thickness() {
    let s = planar_solid(&wall(Vec::new())).unwrap();
    assert!((s.volume() - 5.0 * 3.0 * 0.2).abs() < 1e-12);
    let (lo, hi) = s.bounds();
    assert!((lo - DVec3::new(0.0, -0.1, 0.0)).length() < 1e-12 && (hi - DVec3::new(5.0, 0.1, 3.0)).length() < 1e-12, "{lo} {hi}");
}

#[test]
fn openings_cut_the_wall_without_booleans() {
    let door = at(0.5, 0.0, 0.9, 2.1);
    let window = Opening { along: 2.0, sill: 0.9, width: 1.5, height: 1.2, framing: None };
    let s = planar_solid(&wall(vec![door, window])).unwrap();
    let expected = (5.0 * 3.0 - 0.9 * 2.1 - 1.5 * 1.2) * 0.2;
    assert!((s.volume() - expected).abs() < 1e-12, "{} vs {expected}", s.volume());
}

#[test]
fn openings_that_take_nothing_touch_or_take_everything_are_refused() {
    assert_eq!(planar_solids(&wall(vec![at(5.5, 0.9, 1.0, 1.0)])), Err(Refusal::OpeningOutside), "past the end");
    assert_eq!(planar_solids(&wall(vec![at(1.0, 3.2, 1.0, 1.0)])), Err(Refusal::OpeningOutside), "above the top");
    assert_eq!(planar_solids(&wall(vec![at(-2.0, 0.9, 2.0, 1.0)])), Err(Refusal::OpeningOutside), "before the start");
    assert_eq!(planar_solids(&wall(vec![at(1.0, 0.9, 1.0, 1.0), at(1.5, 1.5, 1.0, 1.0)])), Err(Refusal::OpeningsOverlap));
    assert_eq!(planar_solids(&wall(vec![at(1.0, 0.9, 1.0, 1.0), at(2.0, 0.9, 1.0, 1.0)])), Err(Refusal::OpeningsOverlap), "touching");
    assert_eq!(planar_solids(&wall(vec![at(1.0, 0.9, 0.0, 1.0)])), Err(Refusal::NotPositive));
    assert_eq!(planar_solids(&wall(vec![at(-0.1, -0.1, 5.2, 3.2)])), Err(Refusal::Empty), "the whole wall");
}

#[test]
fn an_opening_may_reach_the_top_or_an_end() {
    let volume = |o: Opening| planar_solid(&wall(vec![o])).unwrap().volume();
    let cases = [
        (at(0.0, 0.9, 1.0, 1.0), 1.0, "at the start"),
        (at(4.5, 0.9, 0.5, 1.0), 0.5, "at the end"),
        (at(1.0, 2.0, 1.0, 1.0), 1.0, "to the top"),
        (at(1.0, 2.5, 1.0, 1.0), 0.5, "past the top: what lies in the wall"),
        (at(1.0, -0.1, 1.0, 1.0), 0.9, "from below the base: a door"),
        (at(4.0, 2.0, 1.5, 1.5), 1.0, "in the top corner at the end"),
        (at(-0.3, 0.0, 1.3, 2.1), 2.1, "a door at the start, past it"),
    ];
    for (o, area, what) in cases {
        assert!((volume(o) - less(area)).abs() < 1e-12, "{what}: {} vs {}", volume(o), less(area));
    }
}

#[test]
fn an_opening_through_the_whole_height_or_length_splits_the_wall() {
    // a door to the top: two pieces, from the start
    let pieces = planar_solids(&wall(vec![at(2.0, 0.0, 1.0, 3.0)])).unwrap();
    assert_eq!(pieces.len(), 2);
    let (lo, hi) = pieces[0].bounds();
    assert!(lo.x.abs() < 1e-12 && (hi.x - 2.0).abs() < 1e-12, "{lo} {hi}");
    let (lo, hi) = pieces[1].bounds();
    assert!((lo.x - 3.0).abs() < 1e-12 && (hi.x - 5.0).abs() < 1e-12, "{lo} {hi}");
    assert!(pieces.iter().all(|p| (p.volume() - 2.0 * 3.0 * 0.2).abs() < 1e-12));
    // a band through the whole length: below and above it, bottom up
    let pieces = planar_solids(&wall(vec![at(-0.5, 1.0, 6.0, 1.0)])).unwrap();
    assert_eq!(pieces.len(), 2);
    assert!((pieces[0].bounds().1.z - 1.0).abs() < 1e-12 && (pieces[1].bounds().0.z - 2.0).abs() < 1e-12);
    // with a window in one piece and a door to the top beside it
    let pieces = planar_solids(&wall(vec![at(0.5, 0.9, 1.0, 1.2), at(2.0, 0.0, 1.0, 3.0), at(3.5, 0.0, 0.9, 2.1)])).unwrap();
    let volume: f64 = pieces.iter().map(Solid::volume).sum();
    assert_eq!(pieces.len(), 2);
    assert!((volume - less(1.2 + 3.0 + 0.9 * 2.1)).abs() < 1e-12, "{volume}");
    // every layer of a layered wall is split alike
    let mut w = cavity_wall();
    w.openings = vec![at(2.0, 0.0, 1.0, 3.0)];
    let parts = planar_parts(&w).unwrap();
    assert_eq!(parts.len(), 3 * 2);
    let volume: f64 = parts.iter().map(|(_, s)| s.volume()).sum();
    assert!((volume - 4.0 * 3.0 * 0.32).abs() < 1e-9, "{volume}");
}

#[test]
fn edges_within_the_tolerance_of_the_wall_or_each_other_are_taken_as_one() {
    // a window a micrometre from the start and one whose edge lies a nanometre beside the first's
    let near = 1e-7;
    let s = planar_solid(&wall(vec![at(near, 0.9, 1.0, 1.0), at(2.0, 0.9 + 1e-9, 1.0, 1.0)])).unwrap();
    // the first taken onto the start, so it is that much wider; the second onto the first's lines
    assert!((s.volume() - less(2.0 + near)).abs() < 1e-12, "{}", s.volume());
    assert_eq!(s.positions.len(), 2 * (8 + 4), "an outline of eight corners and a hole of four on either face: no slivers");
}

#[test]
fn a_slab_hangs_under_its_top() {
    let outline = vec![DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];
    // rising at 45° from its first edge, its top goes up as far as it goes in, and it is as
    // much longer as the slope is
    let pitched = PlanarDef { form: PlanarForm::Slab { outline: outline.clone(), holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: SlabRole::Roof, slope: Some(Slope { edge: 0, angle: std::f64::consts::FRAC_PI_4 }) }, thickness: 0.25, openings: Vec::new(), build_up: None };
    let roof = planar_solid(&pitched).unwrap();
    let level = planar_solid(&PlanarDef { form: PlanarForm::Slab { outline: outline.clone(), holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None }).unwrap();
    assert!((roof.volume() - level.volume() * std::f64::consts::SQRT_2).abs() < 1e-9, "{} {}", roof.volume(), level.volume());
    let depth = outline.iter().map(|p| (*p - outline[0]).dot((outline[1] - outline[0]).normalize().perp()).abs()).fold(0.0, f64::max);
    let highest = roof.bounds().1.z;
    assert!((highest - (3.0 + depth)).abs() < 1e-9, "{highest} {depth}");
    let s = planar_solid(&PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None }).unwrap();
    let (lo, hi) = s.bounds();
    assert_eq!((lo.z, hi.z), (2.75, 3.0));
    assert!((s.volume() - 4.0 * 3.0 * 0.25).abs() < 1e-12);
}

fn cavity_wall() -> PlanarDef {
    let layer = |material: &str, thickness, cavity| LayerDef { material: material.into(), thickness, cavity };
    let build_up = BuildUpDef {
        id: "wall.cavity-pir-360".into(),
        layers: vec![layer("brick", 0.1, false), layer("air", 0.04, true), layer("insulation-pir", 0.1, false), layer("sand-lime", 0.12, false)],
    };
    wall(Vec::new()).with_build_up(Some(build_up))
}

#[test]
fn a_layered_wall_is_a_solid_per_layer_from_its_exterior_on_the_right() {
    let w = cavity_wall();
    assert!((w.thickness - 0.36).abs() < 1e-12, "the thickness follows the layers");
    let parts = planar_parts(&w).unwrap();
    let materials: Vec<&str> = parts.iter().map(|(m, _)| m.as_deref().unwrap()).collect();
    assert_eq!(materials, ["brick", "insulation-pir", "sand-lime"], "the cavity has no solid");
    // the wall runs along +x, so its right (exterior) side is -y; it is centred on its axis
    let (lo, hi) = parts[0].1.bounds();
    assert!((lo.y + 0.18).abs() < 1e-12 && (hi.y + 0.08).abs() < 1e-12, "the brick outside: {lo} {hi}");
    let (lo, hi) = parts[2].1.bounds();
    assert!((lo.y - 0.06).abs() < 1e-12 && (hi.y - 0.18).abs() < 1e-12, "the sand-lime inside: {lo} {hi}");
    let volume: f64 = parts.iter().map(|(_, s)| s.volume()).sum();
    assert!((volume - 5.0 * 3.0 * 0.32).abs() < 1e-9, "all but the 40 mm cavity: {volume}");
    assert!((planar_solid(&w).unwrap().volume() - 5.0 * 3.0 * 0.36).abs() < 1e-9, "one body through all layers");
}

#[test]
fn openings_go_through_every_layer() {
    let mut w = cavity_wall();
    w.openings = vec![Opening { along: 1.0, sill: 0.9, width: 1.2, height: 1.2, framing: None }];
    let volume: f64 = planar_parts(&w).unwrap().iter().map(|(_, s)| s.volume()).sum();
    assert!((volume - (5.0 * 3.0 - 1.2 * 1.2) * 0.32).abs() < 1e-9, "{volume}");
}

#[test]
fn a_layered_slab_has_its_first_layer_on_top() {
    let layer = |material: &str, thickness| LayerDef { material: material.into(), thickness, cavity: false };
    let outline = vec![DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];
    let slab = PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.0, openings: Vec::new(), build_up: None }
        .with_build_up(Some(BuildUpDef { id: "floor".into(), layers: vec![layer("screed", 0.05), layer("concrete", 0.2), layer("insulation", 0.1)] }));
    let parts = planar_parts(&slab).unwrap();
    let z = |i: usize| {
        let (lo, hi) = parts[i].1.bounds();
        (lo.z, hi.z)
    };
    let near = |(a, b): (f64, f64), (c, d): (f64, f64)| (a - c).abs() < 1e-12 && (b - d).abs() < 1e-12;
    assert!(near(z(0), (2.95, 3.0)), "the screed on top: {:?}", z(0));
    assert!(near(z(1), (2.75, 2.95)), "{:?}", z(1));
    assert!(near(z(2), (2.65, 2.75)), "{:?}", z(2));
}

#[test]
fn a_build_up_of_cavities_or_empty_layers_is_refused() {
    let mut w = cavity_wall();
    w.build_up.as_mut().unwrap().layers.iter_mut().for_each(|l| l.cavity = true);
    assert_eq!(planar_parts(&w), Err(Refusal::NoLayers));
    assert_eq!(planar_solid(&w), Err(Refusal::NoLayers));
    let mut w = cavity_wall();
    w.build_up.as_mut().unwrap().layers[1].thickness = 0.0;
    assert_eq!(planar_parts(&w), Err(Refusal::NotPositive));
    let mut w = cavity_wall();
    w.build_up.as_mut().unwrap().layers.clear();
    assert_eq!(planar_parts(&w), Err(Refusal::NoLayers), "no layers at all");
    // (said as such, not as a thickness of nothing, whichever way its solids are asked for)
    assert_eq!(planar_solids(&w), Err(Refusal::NoLayers));
    assert_eq!(planar_parts_extended(&w, [0.1, 0.1]), Err(Refusal::NoLayers));
}

#[test]
fn a_build_up_comes_from_the_library_with_its_cavities() {
    let library = bim_library::Library::starter();
    let b = BuildUpDef::from_library(&library, "wall.cavity-pir-360").unwrap();
    assert_eq!(b, cavity_wall().build_up.unwrap());
    assert!(BuildUpDef::from_library(&library, "wall.nothing").is_none());
}

#[test]
fn a_layered_definition_round_trips_and_an_old_one_still_reads() {
    let w = cavity_wall();
    let json = serde_json::to_string(&w).unwrap();
    assert!(json.contains("\"cavity\":true") && json.matches("cavity").count() == 2, "{json}");
    assert_eq!(serde_json::from_str::<PlanarDef>(&json).unwrap(), w);
    let old = r#"{"form":{"wall":{"start":[0.0,0.0],"end":[5.0,0.0],"base":0.0,"height":3.0}},"thickness":0.2}"#;
    assert_eq!(serde_json::from_str::<PlanarDef>(old).unwrap(), wall(Vec::new()));
}

#[test]
fn linear_elements_have_their_class_by_direction() {
    assert_eq!(linear_class(DVec3::new(5.0, 0.0, 0.0)), "IfcBeam");
    assert_eq!(linear_class(DVec3::new(0.0, 0.0, 3.0)), "IfcColumn");
    assert_eq!(linear_class(DVec3::new(3.0, 0.0, 3.0)), "IfcMember");
}

#[test]
fn a_beam_has_its_profile_upright() {
    let l = LinearDef { start: DVec3::ZERO, end: DVec3::new(6.0, 0.0, 0.0), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() };
    let s = linear_solid(&l, None, None).unwrap();
    let (lo, hi) = s.bounds();
    assert!((hi - lo - DVec3::new(6.0, 0.2, 0.4)).length() < 1e-12, "{}", hi - lo);
    let column = LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0, role: Default::default() };
    let (lo, hi) = linear_solid(&column, None, None).unwrap().bounds();
    assert!((hi - lo - DVec3::new(0.3, 0.5, 3.0)).length() < 1e-12, "{}", hi - lo);
}

#[test]
fn a_system_fills_its_domain_with_members_and_panels() {
    let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(3.0, 0.0), base: 0.0, height: 3.0, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.03, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let parts = system_parts(&s).unwrap();
    let members = parts.iter().filter(|p| p.class == "IfcMember").count();
    let panels = parts.iter().filter(|p| p.class == "IfcPlate").count();
    // 3 mullions, 2 bays × 3 transoms, 2 × 2 panels
    assert_eq!((members, panels), (3 + 6, 4));
    let glass: f64 = parts.iter().filter(|p| p.class == "IfcPlate").map(|p| p.solid.volume()).sum();
    assert!((glass - 4.0 * 1.45 * 1.45 * 0.03).abs() < 1e-12);
    let tight = SystemDef { spacing: DVec2::new(0.04, 1.0), ..s };
    assert_eq!(system_parts(&tight), Err(Refusal::NotPositive));
}

#[test]
fn an_element_lives_in_the_tile_of_its_placement() {
    let grid = TileGrid::default();
    let shape = Shape::Point(PointDef { at: DVec3::new(1500.25, -20.5, 1.0), rotation: 0.0, size: DVec3::ONE, opening: None, mirrored: false, role: Default::default() });
    let mut e = Element::in_project(&grid, "Box", None, shape.clone());
    assert_eq!(e.tile, TileKey { x: 1, y: -1 });
    assert_eq!(e.shape_in_project(&grid), shape);
    e.translate(&grid, DVec3::new(-600.0, 0.0, 0.0));
    assert_eq!(e.tile, TileKey { x: 0, y: -1 }, "it moved to the tile that holds it now");
    let Shape::Point(p) = &e.shape else { unreachable!() };
    assert_eq!(p.at, DVec3::new(900.25, 979.5, 1.0));
}

#[test]
fn an_element_moved_keeps_everything_that_is_said_of_it() {
    let grid = TileGrid::default();
    let at = |x: f64| Shape::Point(PointDef { at: DVec3::new(x, 0.0, 2.6), rotation: 0.0, size: DVec3::ONE, opening: None, mirrored: false, role: PointRole::AirTerminal });
    let mut e = Element::in_project(&grid, "Grille", Some("1".into()), at(1.0));
    e.flow = Some(75.0);
    e.service = Some(Service::SupplyAir);
    e.object_type = Some("grille".into());
    e.mark = Some("G1".into());
    // all but its shape and its tile is as it was, also far away in another tile
    let moved = e.reshaped(&grid, at(2500.0));
    assert_ne!(moved.tile, e.tile);
    assert_eq!(moved.shape_in_project(&grid), at(2500.0));
    assert_eq!(Element { tile: e.tile, shape: e.shape.clone(), ..moved }, e);
}

#[test]
fn a_mirrored_appliance_has_its_connectors_at_the_other_side() {
    let radiator = PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::new(1.0, 0.1, 0.6), opening: None, mirrored: true, role: PointRole::Radiator };
    let c = radiator.connectors();
    // the supply, at the left of one that is not mirrored
    assert_eq!(c[0].service, Some(Service::HeatingSupply));
    assert!((c[0].at - DVec3::new(0.5, 0.0, 0.06)).length() < 1e-9 && (c[0].out - DVec3::X).length() < 1e-9, "{c:?}");
    // the back stays the back
    let basin = PointDef { role: PointRole::Sanitary, ..radiator };
    assert!(basin.connectors().iter().all(|c| (c.out - DVec3::Y).length() < 1e-9));
}

#[test]
fn definitions_round_trip_through_json_exactly() {
    let grid = TileGrid::default();
    let shape = Shape::Planar(PlanarDef {
        form: PlanarForm::Wall { start: DVec2::new(0.1, 0.2), end: DVec2::new(7.3, 0.2), base: 0.0, height: 2.7 },
        thickness: 0.214,
        openings: vec![Opening { along: 1.0, sill: 0.0, width: 0.93, height: 2.315, framing: None }],
        build_up: None,
    });
    let e = Element::in_project(&grid, "Wall 1", Some("level-path".into()), shape);
    let json = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Element>(&json).unwrap(), e, "{json}");
}

#[test]
fn an_element_keeps_its_top_when_reshaped_and_reads_without_one() {
    let grid = TileGrid::default();
    let wall = |x: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x + 4.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let mut e = Element::in_project(&grid, "Wall 1", Some("ground".into()), wall(0.0));
    assert_eq!(e.top, None);
    // a file of before tops reads without one
    let old = serde_json::to_string(&e).unwrap();
    assert!(!old.contains("top\""), "{old}");
    assert_eq!(serde_json::from_str::<Element>(&old).unwrap().top, None);
    e.id = ElementId(7);
    e.top = Some(Top { level: "first".into(), offset: -0.3 });
    let json = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Element>(&json).unwrap(), e, "{json}");
    // reshaped: the id, name, level and top stay, the shape is the new one
    let moved = e.reshaped(&grid, wall(5.0));
    assert_eq!((moved.id, moved.name.as_str(), moved.level.as_deref(), moved.top.clone()), (e.id, "Wall 1", Some("ground"), e.top.clone()));
    assert_eq!(moved.shape_in_project(&grid), wall(5.0));
}

#[test]
fn an_element_keeps_its_grade_when_reshaped_and_reads_without_one() {
    let grid = TileGrid::default();
    let beam = |x: f64| Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 3.0), end: DVec3::new(x + 4.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
    let mut e = Element::in_project(&grid, "Beam 1", None, beam(0.0));
    let old = serde_json::to_string(&e).unwrap();
    assert!(!old.contains("grade"), "{old}");
    assert_eq!(serde_json::from_str::<Element>(&old).unwrap().grade, None);
    e.grade = Some("S355".into());
    let json = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Element>(&json).unwrap(), e, "{json}");
    assert_eq!(e.reshaped(&grid, beam(5.0)).grade.as_deref(), Some("S355"));
}

#[test]
fn winders_turn_round_the_inner_corner_in_place_of_a_landing() {
    let area = |ring: &[DVec2]| (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>() / 2.0;
    // to the left and to the right
    for y in [3.0, -3.0] {
        let shape = |winders: usize| StairShape::Run { path: vec![DVec2::ZERO, DVec2::X * 3.0, DVec2::new(3.0, y)], width: 1.0, winders };
        let treads = stair_treads(16, &shape(3)).unwrap();
        // the winders are shallower on the middle line than the treads of the flights
        let (wound, landed) = (stair_sizes(3.0, 16, &shape(3)).unwrap(), stair_sizes(3.0, 16, &shape(0)).unwrap());
        assert!(wound.landing.is_none() && landed.landing == landed.width && wound.width == landed.width);
        assert!((wound.riser - 0.1875).abs() < 1e-12 && wound.tread <= landed.width.unwrap() / 2.0 * std::f64::consts::FRAC_PI_2 / 3.0 + 1e-9, "{wound:?}");
        assert_eq!(treads.iter().map(|t| t.1).collect::<Vec<_>>(), (1..=15).collect::<Vec<_>>());
        let inner = DVec2::new(2.5, 0.5 * y.signum());
        let (corner, straight): (Vec<_>, Vec<_>) = treads.iter().partition(|t| t.0.iter().any(|p| p.distance(inner) < 1e-9) && t.0.iter().all(|p| p.x > 2.5 - 1e-9 && p.y * y.signum() < 0.5 + 1e-9));
        assert_eq!((corner.len(), straight.len()), (3, 12));
        // together they are the landing, the middle one of them its outer corner
        assert!((corner.iter().map(|t| area(&t.0)).sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(corner.iter().all(|t| area(&t.0) > 0.2));
        assert!(corner[1].0.iter().any(|p| p.distance(DVec2::new(3.5, -0.5 * y.signum())) < 1e-9));
        // they climb the way the stair does: the first lies against the first flight
        assert!(corner[0].0.iter().filter(|p| (p.x - 2.5).abs() < 1e-9).count() >= 2);
        // a file from before winders is a stair with a landing
        assert_eq!(stair_treads(16, &shape(0)).unwrap(), stair_treads(16, &shape(1)).unwrap());
        assert!(!serde_json::to_string(&shape(0)).unwrap().contains("winders"));
    }
}

#[test]
fn a_spiral_stair_turns_round_its_newel() {
    let shape = |turn: f64| StairShape::Spiral { centre: DVec2::ZERO, foot: DVec2::X, width: 0.9, turn };
    let turn = 1.5 * std::f64::consts::PI;
    let treads = stair_treads(16, &shape(turn)).unwrap();
    assert_eq!(treads.len(), 15);
    // each turns 18 degrees, from the foot on
    let at = |ring: &[DVec2]| ring.iter().copied().sum::<DVec2>() / ring.len() as f64;
    assert!((at(&treads[0].0).to_angle().to_degrees() - 9.0).abs() < 1e-6);
    assert!((at(&treads[1].0).to_angle().to_degrees() - 27.0).abs() < 1e-6);
    assert!(at(&stair_treads(16, &shape(-turn)).unwrap()[0].0).y < 0.0);
    assert!(treads.iter().flat_map(|t| &t.0).all(|p| (0.1 - 1e-9..=1.0 + 1e-9).contains(&p.length())));
    let stair = |railing: bool, width: f64| planar_solids(&PlanarDef { form: PlanarForm::Stair { base: 0.0, height: 3.0, risers: 16, shape: StairShape::Spiral { centre: DVec2::ZERO, foot: DVec2::X, width, turn }, railing }, thickness: 0.05, openings: Vec::new(), build_up: None });
    // its treads and its newel; a baluster on each and a handrail between them
    assert_eq!(stair(false, 0.9).unwrap().len(), 15 + 1);
    assert_eq!(stair(true, 0.9).unwrap().len(), 15 + 1 + 15 + 14);
    assert!(stair(true, 0.9).unwrap().iter().all(|s| s.check().is_ok()));
    // round a wide eye there is no newel, and treads longer than it is wide do not fit
    assert_eq!(stair(false, 0.5).unwrap().len(), 15);
    assert!(stair(false, 1.2).is_err());
}

#[test]
fn a_stair_drawn_as_a_line_has_a_tread_on_every_step_but_the_last() {
    let stair = |path: Vec<DVec2>, risers: usize| PlanarDef { form: PlanarForm::Stair { base: 0.0, height: 3.0, risers, shape: StairShape::Run { path, width: 1.0, winders: 0 }, railing: false }, thickness: 0.15, openings: Vec::new(), build_up: None };
    // 16 steps of 187.5 mm over 3.75 m: 15 treads of 250 mm
    let straight = stair(vec![DVec2::ZERO, DVec2::new(3.75, 0.0)], 16);
    let solids = planar_solids(&straight).unwrap();
    assert_eq!(solids.len(), 15);
    let (lo, hi) = solids[0].bounds();
    assert!((lo - DVec3::new(0.0, -0.5, 0.0)).length() < 1e-9 && (hi - DVec3::new(0.25, 0.5, 0.1875)).length() < 1e-9, "{lo} {hi}");
    let (lo, hi) = solids[14].bounds();
    // the top tread is one step under the floor it reaches, and 0.15 thick under the step before it
    assert!((hi.z - (3.0 - 0.1875)).abs() < 1e-9 && (hi.x - 3.75).abs() < 1e-9 && (lo.z - (3.0 - 2.0 * 0.1875 - 0.15)).abs() < 1e-9, "{lo} {hi}");
    assert!(solids.iter().all(|s| s.check().is_ok()));
    // a quarter turn: a landing 1 by 1 on the corner, a tread among the others
    let turned = stair(vec![DVec2::ZERO, DVec2::new(3.0, 0.0), DVec2::new(3.0, 3.0)], 16);
    let PlanarForm::Stair { risers, shape, .. } = &turned.form else { panic!() };
    let treads = stair_treads(*risers, shape).unwrap();
    assert_eq!(treads.len(), 15);
    assert_eq!(treads.iter().map(|t| t.1).collect::<Vec<_>>(), (1..=15).collect::<Vec<_>>());
    let area = |ring: &[DVec2]| (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>() / 2.0;
    let landing = treads.iter().find(|t| (area(&t.0) - 1.0).abs() < 1e-9).expect("a landing of 1 by 1");
    assert!(landing.0.iter().all(|p| (2.5 - 1e-9..=3.5 + 1e-9).contains(&p.x) && (-0.5 - 1e-9..=0.5 + 1e-9).contains(&p.y)), "{:?}", landing.0);
    assert_eq!(planar_solids(&turned).unwrap().len(), 15);
    // too few steps for its flights and landing, or none at all, is refused
    assert_eq!(planar_solids(&stair(vec![DVec2::ZERO, DVec2::new(3.0, 0.0), DVec2::new(3.0, 3.0)], 3)).err(), Some(Refusal::NotPositive));
    assert_eq!(planar_solids(&stair(vec![DVec2::ZERO, DVec2::new(3.0, 0.0)], 1)).err(), Some(Refusal::NotPositive));
    // with a railing: on each side a baluster on every tread and a handrail between them, but
    // none over the landing
    let railed = |p: &PlanarDef| {
        let mut p = p.clone();
        if let PlanarForm::Stair { railing, .. } = &mut p.form {
            *railing = true;
        }
        planar_solids(&p).unwrap()
    };
    let with = railed(&straight);
    assert_eq!(with.len(), 15 + 2 * 15 + 2 * 14);
    assert!(with.iter().all(|s| s.check().is_ok()));
    let (_, hi) = with.iter().map(|s| s.bounds()).fold((DVec3::MAX, DVec3::MIN), |(lo, hi), b| (lo.min(b.0), hi.max(b.1)));
    assert!((hi.z - (3.0 - 0.1875 + RAILING_HEIGHT)).abs() < 0.05, "{hi}");
    assert_eq!(railed(&turned).len(), 15 + 2 * 14 + 2 * 12);
    // it is an IfcStair, moves with its points and is kept in the file
    let e = Element::in_project(&TileGrid::default(), "Stair", None, Shape::Planar(turned.clone()));
    assert_eq!(e.class(), "IfcStair");
    assert_eq!(serde_json::from_str::<PlanarDef>(&serde_json::to_string(&turned).unwrap()).unwrap(), turned);
}

#[test]
fn a_stair_in_an_outline_is_the_outline_cut_into_treads_across_its_way() {
    // a tapering footprint: 2 wide at its foot, 1 wide at its head, 3 long; 11 steps: 10 treads of 0.3
    let outline = vec![DVec2::new(0.0, -1.0), DVec2::new(3.0, -0.5), DVec2::new(3.0, 0.5), DVec2::new(0.0, 1.0)];
    let shape = StairShape::Outline { outline, foot: DVec2::ZERO, head: DVec2::new(3.0, 0.0) };
    let treads = stair_treads(11, &shape).unwrap();
    assert_eq!(treads.len(), 10);
    let area = |ring: &[DVec2]| (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>() / 2.0;
    // together they are the footprint (4.5 m2), each narrower than the one before
    assert!((treads.iter().map(|t| area(&t.0)).sum::<f64>() - 4.5).abs() < 1e-9);
    assert!(treads.windows(2).all(|t| area(&t[1].0) < area(&t[0].0)));
    let p = PlanarDef { form: PlanarForm::Stair { base: 1.0, height: 2.2, risers: 11, shape, railing: true }, thickness: 0.1, openings: Vec::new(), build_up: None };
    let solids = planar_solids(&p).unwrap();
    assert!(solids.iter().all(|s| s.check().is_ok()));
    let (lo, hi) = solids[9].bounds();
    assert!((hi.z - (1.0 + 2.0)).abs() < 1e-9 && (lo.x - 2.7).abs() < 1e-9, "{lo} {hi}");
}

#[test]
fn a_roof_by_footprint_has_a_plane_from_every_eave() {
    let p = DVec2::new;
    let area = |ring: &[DVec2]| (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>() / 2.0;
    let rect = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 6.0), p(0.0, 6.0)];
    let deg = |d: f64| d.to_radians();
    // every edge an eave at 40 degrees: a hip roof, two trapezia and two triangles
    let hip = roof_planes(&rect, &[deg(40.0); 4]).unwrap();
    let mut sizes: Vec<f64> = hip.iter().map(|(ring, _)| area(ring)).collect();
    sizes.sort_by(f64::total_cmp);
    assert_eq!(hip.len(), 4);
    assert!((sizes[0] - 9.0).abs() < 1e-9 && (sizes[1] - 9.0).abs() < 1e-9 && (sizes[2] - 21.0).abs() < 1e-9 && (sizes[3] - 21.0).abs() < 1e-9, "{sizes:?}");
    // each plane's eave is the edge of the outline it rises from, and it makes a slab that holds
    for (ring, slope) in &hip {
        let slope = slope.unwrap();
        let (a, b) = (ring[slope.edge], ring[(slope.edge + 1) % ring.len()]);
        assert!(rect.iter().zip(rect.iter().cycle().skip(1)).any(|(c, d)| a.distance(*c) < 1e-9 && b.distance(*d) < 1e-9), "{ring:?} {slope:?}");
        let slab = PlanarDef { form: PlanarForm::Slab { outline: ring.clone(), holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: SlabRole::Roof, slope: Some(slope) }, thickness: 0.2, openings: Vec::new(), build_up: None };
        assert!(planar_solids(&slab).unwrap().iter().all(|s| s.check().is_ok()));
    }
    // the short sides without an angle: gables, and two planes that meet on the ridge
    let gable = roof_planes(&rect, &[deg(40.0), 0.0, deg(40.0), 0.0]).unwrap();
    assert_eq!(gable.len(), 2);
    assert!(gable.iter().all(|(ring, _)| (area(ring) - 30.0).abs() < 1e-9));
    // one eave: a single pitch over the whole outline; none: flat
    let mono = roof_planes(&rect, &[deg(15.0), 0.0, 0.0, 0.0]).unwrap();
    assert_eq!((mono.len(), mono[0].1), (1, Some(Slope { edge: 0, angle: deg(15.0) })));
    assert_eq!(roof_planes(&rect, &[]).unwrap(), vec![(rect.to_vec(), None)]);
    // two different angles: the ridge lies nearer the steeper eave
    let uneven = roof_planes(&rect, &[deg(30.0), 0.0, deg(60.0), 0.0]).unwrap();
    assert!(area(&uneven[0].0) > area(&uneven[1].0) * 2.9, "{uneven:?}");
    // an L is roofed in its two wings, 10 by 4 and 4 by 10: a hip roof each, and flat it is one
    let ell = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 4.0), p(4.0, 4.0), p(4.0, 10.0), p(0.0, 10.0)];
    let wings = roof_planes(&ell, &[deg(40.0); 6]).unwrap();
    assert_eq!(wings.len(), 8);
    let mut sizes: Vec<f64> = wings.iter().map(|(ring, _)| (area(ring) * 1e6).round() / 1e6).collect();
    sizes.sort_by(f64::total_cmp);
    assert_eq!(sizes, [4.0, 4.0, 4.0, 4.0, 16.0, 16.0, 16.0, 16.0]);
    assert_eq!(roof_planes(&ell, &[]).unwrap().len(), 1);
    // every plane of every wing is a slab the kernel makes
    for (ring, slope) in &wings {
        let slab = PlanarDef { form: PlanarForm::Slab { outline: ring.clone(), holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: SlabRole::Roof, slope: *slope }, thickness: 0.2, openings: Vec::new(), build_up: None };
        assert!(planar_solids(&slab).is_ok(), "{ring:?} {slope:?}");
    }
    // a U has four inner cuts and three wings' worth of planes, none lost
    let you = [p(0.0, 0.0), p(12.0, 0.0), p(12.0, 10.0), p(8.0, 10.0), p(8.0, 4.0), p(4.0, 4.0), p(4.0, 10.0), p(0.0, 10.0)];
    let wings = roof_planes(&you, &[deg(30.0); 8]).unwrap();
    let covered = |q: DVec2| wings.iter().any(|(ring, _)| (0..ring.len()).all(|k| (ring[(k + 1) % ring.len()] - ring[k]).perp_dot(q - ring[k]) >= -1e-9));
    assert!([p(1.0, 9.0), p(11.0, 9.0), p(6.0, 1.0), p(2.0, 2.0), p(10.0, 5.0)].into_iter().all(covered));
}
