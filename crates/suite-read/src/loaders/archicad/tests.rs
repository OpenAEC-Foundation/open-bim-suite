use super::*;
use crate::model::Model;
use std::path::PathBuf;
use std::sync::Arc;

/// The folder with the sample projects `CH04_Part2_Walls.pln`, `CH05_Result.pln` (Archicad 25)
/// and `DEMO.pln` (Archicad 26) of PacktPublishing/A-BIM-Professionals-Guide-to-Learning-Archicad (MIT), from
/// `ARCHICAD_SAMPLES`. The samples are not in the repository; without it the tests that need
/// them pass without checking anything.
fn sample(name: &str) -> Option<PathBuf> {
    let Some(dir) = std::env::var_os("ARCHICAD_SAMPLES") else {
        eprintln!("skipped: set ARCHICAD_SAMPLES to the folder with {name}");
        return None;
    };
    let path = PathBuf::from(dir).join(name);
    assert!(path.exists(), "ARCHICAD_SAMPLES has no {name}");
    Some(path)
}

/// Reads a sample: the stats and the model as the app gets it.
fn open(name: &str) -> Option<(Stats, Model)> {
    let path = sample(name)?;
    let (_, stats) = convert(read_source(&Source::File(path.clone())).expect(name)).expect(name);
    Some((stats, crate::loaders::load(&path).expect(name)))
}

/// Bottom and top of every element of a layer.
fn z_ranges(model: &Model, layer: &str) -> Vec<(f32, f32)> {
    let layer = model.layers.iter().find(|l| l.name == layer).expect(layer);
    layer
        .elements
        .iter()
        .map(|&(_, first, count)| {
            let z = layer.indices[first as usize..(first + count) as usize].iter().map(|&i| layer.positions[3 * i as usize + 2]);
            z.clone().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)))
        })
        .collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn check_stories(stats: &Stats, model: &Model) {
    let stories: Vec<(&str, f64)> = stats.stories.iter().map(|(n, z)| (n.as_str(), *z)).collect();
    assert_eq!(stories, [("Ground Floor", 0.0), ("", 3.0), ("", 6.0)]);
    assert_eq!(stats.levels, [0.0, 3.0, 6.0, 9.0]);
    let levels: Vec<(&str, f32)> = model.project.levels.iter().map(|(n, z)| (n.as_str(), *z)).collect();
    assert_eq!(levels, [("Ground Floor", 0.0), ("Story 1", 3.0), ("Story 2", 6.0)]);
}

/// §11 (v0.2): walls with a top linked to a story and without, the highest wall top and the
/// lowest wall bottom; no wall with its top at or below its bottom.
fn check_walls(stats: &Stats, model: &Model, linked: usize, unlinked: usize, highest: f32, lowest: f32) {
    assert_eq!((stats.walls_linked, stats.walls_unlinked, stats.walls_no_height), (linked, unlinked, 0));
    let walls = z_ranges(model, "Walls");
    assert!(walls.iter().all(|(bottom, top)| top > bottom), "{walls:?}");
    let top = walls.iter().map(|w| w.1).fold(f32::NEG_INFINITY, f32::max);
    let bottom = walls.iter().map(|w| w.0).fold(f32::INFINITY, f32::min);
    assert!(near(top, highest) && near(bottom, lowest), "walls from {bottom} to {top}");
}

/// The bounds of the walls and slabs only (§11 gives their x and y ranges; roofs reach
/// beyond them).
fn walls_and_slabs_bounds(model: &Model) -> crate::model::Bounds {
    let mut b = crate::model::Bounds::empty();
    for layer in model.layers.iter().filter(|l| l.name == "Walls" || l.name == "Slabs") {
        for p in layer.positions.chunks_exact(3) {
            b.extend([p[0], p[1], p[2]]);
        }
    }
    b
}

/// A roof plane of §11 (v0.4): name, pitch, thickness, x, y and z ranges.
type RoofRow = (&'static str, f64, f64, [f64; 2], [f64; 2], [f64; 2]);

/// The roof planes (§11 v0.4), sorted by name.
fn check_roofs(stats: &Stats, expected: &[RoofRow]) {
    let near = |a: f64, b: f64, tolerance: f64| (a - b).abs() < tolerance;
    let mut roofs = stats.roofs.clone();
    roofs.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!((roofs.len(), stats.roofs_skipped), (expected.len(), 0), "{roofs:?}");
    for (r, (name, pitch, thickness, x, y, z)) in roofs.iter().zip(expected) {
        assert_eq!(&r.name, name);
        assert!(near(r.pitch, *pitch, 2e-3) && near(r.thickness, *thickness, 1e-3), "{r:?}");
        assert!(near(r.x.0, x[0], 1e-3) && near(r.x.1, x[1], 1e-3) && near(r.y.0, y[0], 1e-3) && near(r.y.1, y[1], 1e-3), "{r:?}");
        assert!(near(r.z.0, z[0], 1e-3) && near(r.z.1, z[1], 1e-3), "{r:?}");
    }
}

/// The single roof plane of `CH04_Part2_Walls.pln` and `CH05_Result.pln`.
const RT_002: RoofRow = ("RT - 002", 12.0, 0.3, [0.711, 11.311], [5.141, 12.741], [5.372, 7.932]);

/// §11 (v0.6): the library objects drawn as boxes, those whose ZZYZX is known, none skipped;
/// one pickable element each in the visible layer Objects.
/// A zone of §11 (v0.8): number, name, z, x and y range, area.
type ZoneRow = (&'static str, &'static str, (f64, f64), (f64, f64), (f64, f64), f64);

/// §11 (v0.8): exactly these zones, all linked, without holes; hidden, closed bodies.
fn check_zones(stats: &Stats, model: &Model, expected: &[ZoneRow]) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let pair = |a: (f64, f64), b: (f64, f64)| near(a.0, b.0) && near(a.1, b.1);
    assert_eq!((stats.zones.len(), stats.zones_skipped), (expected.len(), 0), "{:?}", stats.zones);
    for &(number, name, z, x, y, area) in expected {
        let zone = stats.zones.iter().find(|zone| zone.number == number).unwrap_or_else(|| panic!("{number}: {:?}", stats.zones));
        assert!(zone.name == name && zone.linked && zone.holes == 0, "{zone:?}");
        assert!(pair(zone.z, z) && pair(zone.x, x) && pair(zone.y, y) && near(zone.area, area), "{zone:?}");
    }
    let layer = model.layers.iter().find(|l| l.name == "Zones").expect("zones");
    assert!(layer.hidden && layer.elements.len() == expected.len());
    assert_eq!(layer.solid_indices().len(), layer.indices.len());
    assert!(layer.colors.as_ref().is_some_and(|c| c.len() == layer.vertex_count() && c.iter().all(|c| c[3] < 255)), "half transparent");
}

fn check_objects(stats: &Stats, model: &Model, objects: usize, known: usize) {
    let with_height = stats.objects.iter().filter(|o| o.height_known).count();
    assert_eq!((stats.objects.len(), with_height, stats.objects_skipped), (objects, known, 0), "{:?}", stats.objects);
    let layer = model.layers.iter().find(|l| l.name == "Objects").expect("objects");
    assert!(!layer.hidden && layer.elements.len() == objects);
    assert_eq!(layer.solid_indices().len(), layer.indices.len());
    let unknown = model.props.values().filter(|p| p.contains("\"Height\":\"unknown")).count();
    assert_eq!(unknown, objects - known);
}

/// §11 (v0.9): the one stair of a file: name, risers, riser, going, bottom and top, the tops of
/// its first and last tread, starting with a riser, its treads' x and y range; closed blocks.
fn check_stair(stats: &Stats, model: &Model, (name, risers, riser, going): (&str, usize, f64, f64), z: (f64, f64), treads: (f64, f64), x: (f64, f64), y: (f64, f64)) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let pair = |a: (f64, f64), b: (f64, f64)| near(a.0, b.0) && near(a.1, b.1);
    assert_eq!((stats.stairs.len(), stats.stairs_skipped, stats.stairs_floor_treads), (1, 0, 0));
    let s = &stats.stairs[0];
    assert!(s.name == name && s.risers == risers && s.treads == risers && s.starts_with_riser && !s.mirrored, "{s:?}");
    assert!(near(s.riser, riser) && near(s.going, going) && pair(s.z, z) && pair(s.tread_z, treads) && pair(s.x, x) && pair(s.y, y), "{s:?}");
    let layer = model.layers.iter().find(|l| l.name == "Stairs").expect("stairs");
    assert!(layer.elements.len() == 1 && layer.solid_indices().len() == layer.indices.len());
}

/// An opening of §11 (v0.5): name, wall, wall length, middle, width, height, sill.
type OpeningRow = (&'static str, &'static str, f64, f64, f64, f64, f64);

/// §11 (v0.5): the doors and windows cut, these among them; the openings layer starts hidden
/// and the walls stay closed bodies.
fn check_openings(stats: &Stats, model: &Model, doors: usize, windows: usize, expected: &[OpeningRow]) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let found_doors = stats.openings.iter().filter(|o| o.door).count();
    assert_eq!((found_doors, stats.openings.len() - found_doors, stats.openings_skipped), (doors, windows, 0));
    for &(name, wall, length, middle, width, height, sill) in expected {
        let o = stats.openings.iter().find(|o| o.name == name && o.wall == wall && near(o.wall_length, length) && near(o.middle, middle));
        let o = o.unwrap_or_else(|| panic!("{name} in {wall}: {:?}", stats.openings));
        assert!(near(o.width, width) && near(o.height, height) && near(o.sill, sill), "{o:?}");
    }
    let layer = model.layers.iter().find(|l| l.name == "Openings").expect("openings");
    assert!(layer.hidden && layer.elements.len() == doors + windows);
    let walls = model.layers.iter().find(|l| l.name == "Walls").unwrap();
    assert_eq!(walls.solid_indices().len(), walls.indices.len(), "closed walls");
}

/// The expected values of the specification (§11) for `CH04_Part2_Walls.pln`.
#[test]
fn sample_ch04_walls_archicad_25() {
    let Some((stats, model)) = open("CH04_Part2_Walls.pln") else { return };
    assert_eq!(model.format, "Archicad");
    assert_eq!((stats.walls, stats.walls_skipped, stats.walls_polygon), (20, 0, 0));
    assert_eq!((stats.slabs, stats.slabs_skipped), (3, 0));
    check_stories(&stats, &model);
    let mut slabs = z_ranges(&model, "Slabs");
    slabs.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(slabs.len(), 3);
    for ((bottom, top), expected) in slabs.iter().zip([(-0.2, 0.1), (2.47, 2.85), (2.8, 3.1)]) {
        assert!(near(*bottom, expected.0) && near(*top, expected.1), "slab {slabs:?}");
    }
    let b = walls_and_slabs_bounds(&model);
    assert!(near(b.min[0], 1.011) && near(b.max[0], 11.011) && near(b.min[1], 1.441) && near(b.max[1], 12.441), "{b:?}");
    assert!(near(b.min[2], -0.2) && near(model.bounds.min[2], -0.2), "{b:?}");
    check_roofs(&stats, &[RT_002]);
    check_walls(&stats, &model, 16, 4, 9.0, -0.2);
    // §11 (v0.5): no windows or doors
    assert_eq!((stats.openings.len(), stats.openings_skipped), (0, 0));
    // §11 (v0.9): no stairs or railings
    assert_eq!((stats.stairs.len(), stats.stairs_skipped, stats.railings.len(), stats.railings_skipped), (0, 0, 0, 0));
    // §11 (v0.6): no library objects; (v0.8) no meshes or zones
    assert_eq!((stats.objects.len(), stats.objects_skipped), (0, 0));
    assert_eq!((stats.meshes.len(), stats.meshes_skipped, stats.zones.len(), stats.zones_skipped), (0, 0, 0, 0));
    // §11 (v0.3): no columns or beams
    assert_eq!((stats.columns.len(), stats.columns_skipped, stats.beams.len(), stats.beams_skipped), (0, 0, 0, 0));
    // the walls are on their stories, for the explorer and the exploded view
    assert!(model.props.values().filter(|p| p.contains("\"category\":\"Wall\"")).all(|p| p.contains("\"level\":")));
    // 20 walls, 3 slabs and the roof
    assert_eq!(model.layers.iter().map(|l| l.elements.len()).sum::<usize>(), 24);
}

/// The expected values of the specification (§11) for `DEMO.pln`.
#[test]
fn sample_demo_archicad_26() {
    let Some((stats, model)) = open("DEMO.pln") else { return };
    assert_eq!((stats.walls, stats.walls_skipped, stats.walls_polygon), (56, 0, 54));
    // §11 (v0.9): 8 slabs, the one with arcs (§8.16.1) too
    assert_eq!((stats.slabs, stats.slabs_skipped), (8, 0));
    check_stories(&stats, &model);
    let b = walls_and_slabs_bounds(&model);
    assert!(near(b.min[0], 1.412) && near(b.max[0], 14.667) && near(b.min[1], -1.0) && near(b.max[1], 12.698), "{b:?}");
    // the lowest slab at -1.089; the model reaches down to the bottom of the terrain (§8.11)
    assert!(near(b.min[2], -1.089) && near(model.bounds.min[2], -1.65), "{b:?}");
    let arcs = stats.slab_list.iter().find(|s| s.guid.starts_with("30081d88")).expect("the slab with arcs");
    let close = |a: f64, b: f64| (a - b).abs() < 1e-3;
    assert!(close(arcs.x.0, 7.427) && close(arcs.x.1, 14.667) && close(arcs.y.0, -1.0) && close(arcs.y.1, 12.373), "{arcs:?}");
    assert!(close(arcs.z.0, -1.089) && close(arcs.z.1, 0.0) && (arcs.area - 52.24).abs() < 0.01, "{arcs:?}");
    check_roofs(
        &stats,
        &[
            ("Roo 2.01", 11.39, 0.271, [1.827, 11.025], [6.108, 12.306], [7.482, 9.611]),
            ("SEO 1.01", 11.393, 0.3, [11.023, 11.219], [5.838, 12.582], [7.35, 7.695]),
        ],
    );
    check_openings(&stats, &model, 6, 7, &[("Di 1.03", "Wai 1.11", 6.6, 5.65, 0.83, 2.115, 0.0), ("We 1.01", "Wae 1.04", 5.303, 2.98, 2.4, 0.95, 1.2)]);
    // §11 (v0.6): 8 library objects, including lowercase height names; the examples of the table
    check_objects(&stats, &model, 8, 8);
    // §11 (v0.8): the mesh and the 8 zones
    assert_eq!((stats.meshes.len(), stats.meshes_skipped), (1, 0));
    let m = &stats.meshes[0];
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    assert_eq!((m.name.as_str(), m.cached, m.vertices, m.triangles, m.outer_edges), ("Ter 0.00", true, 22, 32, 10), "{m:?}");
    assert!(near(m.reference, -0.15) && near(m.thickness, 1.5) && near(m.bottom, -1.65), "{m:?}");
    assert!(near(m.x.0, -1.0) && near(m.x.1, 14.667) && near(m.y.0, -1.0) && near(m.y.1, 15.238), "{m:?}");
    assert!(near(m.top.0, -1.021) && near(m.top.1, -0.15), "{m:?}");
    let terrain = model.layers.iter().find(|l| l.name == "Terrain").expect("terrain");
    assert!(!terrain.hidden && terrain.triangle_count() == 84 && terrain.solid_indices().len() == terrain.indices.len());
    check_zones(&stats, &model, &[
        ("0.01", "Living Room", (0.0, 2.8), (1.829, 7.025), (6.098, 12.296), 32.205),
        ("0.02", "Kitchen", (0.0, 2.8), (1.829, 5.527), (2.100, 6.098), 14.410),
        ("0.03", "WC", (0.0, 2.8), (5.652, 7.025), (4.948, 5.973), 1.407),
        ("0.04", "Storage", (0.0, 2.8), (5.652, 7.025), (2.100, 4.823), 3.739),
        ("1.01", "Bathroom", (3.0, 8.633), (1.829, 5.027), (9.598, 12.296), 8.528),
        ("1.02", "Bedroom", (3.0, 9.105), (1.829, 6.002), (6.098, 9.473), 14.084),
        ("1.03", "Master Bedroom", (3.0, 8.633), (7.150, 11.027), (6.098, 12.296), 24.030),
        ("1.04", "Stair/Hall", (3.0, 8.633), (5.152, 7.025), (6.098, 12.296), 8.196),
    ]);
    // the names as Archicad shows them (§8.10 v0.7): without ".gsm"; also check the lowercase height
    assert!(stats.objects.iter().all(|o| !o.name.is_empty() && !o.name.ends_with(".gsm")), "{:?}", stats.objects);
    assert!(stats.objects.iter().any(|o| o.height_known && o.name.starts_with("Shower Cabin")));
    for (a, b, h, z, x, y, shape) in [
        (1.6, 1.381, 0.85, (0.0, 0.85), (3.804, 5.184), (6.567, 8.167), ObjectShape::Turned),
        (3.0, 2.9, 0.8, (0.0, 0.8), (3.045, 4.945), (8.85, 11.85), ObjectShape::Outline),
        (2.352, 2.5, 2.25, (0.0, 2.25), (3.027, 5.527), (3.622, 5.973), ObjectShape::Turned),
        (4.231, 0.1, 0.6, (6.524, 7.124), (11.427, 11.527), (5.991, 10.222), ObjectShape::Turned),
    ] {
        let near = |p: f64, q: f64| (p - q).abs() < 1e-3;
        let pair = |p: (f64, f64), q: (f64, f64)| near(p.0, q.0) && near(p.1, q.1);
        let o = stats.objects.iter().find(|o| near(o.size[0], a) && near(o.size[1], b)).unwrap_or_else(|| panic!("{a} × {b}: {:?}", stats.objects));
        assert!(near(o.size[2], h) && pair(o.z, z) && pair(o.x, x) && pair(o.y, y) && o.shape == shape, "{o:?}");
    }
    check_walls(&stats, &model, 32, 24, 7.588, -0.272);
    // §11 (v0.3): two round columns, linked; the four beams have a profile section
    check_columns(&stats, &[("C 0.01", [11.102, 12.373]), ("C 0.02", [11.102, 6.023])], (-0.25, 2.78));
    // §11 (v0.9): the stair and the two railings
    check_stair(&stats, &model, ("St 0.01", 16, 0.1875, 0.25125), (0.0, 3.0), (0.1875, 3.0), (6.127, 7.027), (7.278, 11.298));
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let pair = |a: (f64, f64), b: (f64, f64)| near(a.0, b.0) && near(a.1, b.1);
    assert_eq!((stats.railings.len(), stats.railings_skipped, stats.railings_boxed, stats.railing_bad_segments), (2, 0, 0, 0));
    type RailingRow = (&'static str, usize, f64, (f64, f64), (f64, f64), (f64, f64));
    let rows: [RailingRow; 2] = [
        ("89af20b0", 4, 5.740, (6.057, 6.177), (7.278, 11.348), (0.1875, 4.0)),
        ("4923dd38", 3, 4.020, (6.977, 7.027), (7.278, 11.298), (0.0, 4.0)),
    ];
    for (guid, segments, length, x, y, z) in rows {
        let r = stats.railings.iter().find(|r| r.guid.starts_with(guid)).unwrap_or_else(|| panic!("{guid}: {:?}", stats.railings));
        assert!(r.name == "Ra 0.01" && r.segments == segments && near(r.length, length) && near(r.height, 1.0) && !r.boxed, "{r:?}");
        assert!(pair(r.x, x) && pair(r.y, y) && pair(r.z, z), "{r:?}");
    }
    let railings = model.layers.iter().find(|l| l.name == "Railings").expect("railings");
    assert_eq!(railings.solid_indices().len(), railings.indices.len());
    // §11 (v0.8): the four profile beams (gutters) are drawn now
    assert_eq!((stats.beams.len(), stats.beams_skipped, stats.beams_profile, stats.profile_blocks), (4, 0, 0, 0));
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let pair = |a: (f64, f64), b: (f64, f64)| near(a.0, b.0) && near(a.1, b.1);
    type ProfileRow = (&'static str, u8, usize, usize, [f64; 4], (f64, f64), (f64, f64), (f64, f64), f64);
    let rows: [ProfileRow; 4] = [
        ("RF 2.01", 0, 14, 70, [-0.1, 0.0, 0.412, 0.317], (1.829, 11.027), (5.696, 6.208), (5.386, 7.556), 0.05806),
        ("RF 2.02", 1, 14, 70, [-0.1, 0.0, 0.412, 0.317], (1.829, 11.027), (12.208, 12.72), (5.389, 7.56), 0.05806),
        ("RF 2.03", 0, 13, 65, [-0.098, 0.0, 0.412, 0.3844], (10.929, 11.439), (6.108, 12.308), (7.199, 7.583), 0.06733),
        ("RF 2.04", 0, 14, 70, [-0.412, 0.0, 0.0997, 0.3923], (1.417, 1.929), (6.108, 12.308), (5.339, 5.731), 0.06508),
    ];
    for (name, flag, fills, points, bbox, x, y, z, area) in rows {
        let p = stats.profiles.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name}: {:?}", stats.profiles));
        assert!(p.beam && !p.block && p.flag == Some(flag) && p.fills == fills && p.points == points, "{p:?}");
        assert!((0..4).all(|k| near(p.bbox[k], bbox[k])) && pair(p.x, x) && pair(p.y, y) && pair(p.z, z), "{p:?}");
        assert!((p.area - area).abs() < 1e-5, "{p:?}");
    }
    let beams = model.layers.iter().find(|l| l.name == "Beams").expect("beams");
    assert_eq!(beams.solid_indices().len(), beams.indices.len());
    assert_eq!(model.layers.iter().find(|l| l.name == "Columns").map(|l| l.elements.len()), Some(2));
    assert!(model.props.values().any(|p| p.contains("\"Name\":\"") && p.contains("\"category\":\"Wall\"")));
}

/// Round columns of diameter 0.2, linked, with these middles, from `z.0` to `z.1` (§11 v0.3).
fn check_columns(stats: &Stats, expected: &[(&str, [f64; 2])], z: (f64, f64)) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let mut columns = stats.columns.clone();
    columns.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(columns.len(), expected.len(), "{columns:?}");
    assert_eq!(stats.columns_skipped, 0);
    for (c, (name, center)) in columns.iter().zip(expected) {
        assert_eq!(&c.name, name);
        assert!(near(c.center[0], center[0]) && near(c.center[1], center[1]), "{c:?}");
        assert!(matches!(c.section, Section::Round(b, d) if near(b, 0.2) && near(d, 0.2)), "{c:?}");
        assert!(near(c.z.0, z.0) && near(c.z.1, z.1) && c.linked, "{c:?}");
    }
}

/// The specification's values (§11 v0.3) for `CH05_Result.pln`: two round columns and four
/// rectangular beams.
#[test]
fn sample_ch05_columns_and_beams_archicad_25() {
    let Some((stats, model)) = open("CH05_Result.pln") else { return };
    check_columns(&stats, &[("CRE - 001", [10.721, 5.731]), ("CRE - 002", [10.721, 12.151])], (0.0, 2.8));
    // the anchor of the first lies 0.1 left of and above its middle
    let first = stats.columns.iter().find(|c| c.name == "CRE - 001").unwrap();
    assert!((first.anchor[0] - 10.621).abs() < 1e-3 && (first.anchor[1] - 5.831).abs() < 1e-3, "{first:?}");
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let mut beams = stats.beams.clone();
    beams.sort_by(|a, b| a.name.cmp(&b.name));
    let expected = [
        ("BMR - 001", [10.721, 5.731], [6.621, 5.731], 0.2, 0.35, 2.8),
        ("BMR - 002", [10.721, 5.731], [10.721, 12.151], 0.2, 0.35, 2.8),
        ("BMR - 003", [10.721, 12.151], [6.621, 12.151], 0.2, 0.35, 2.8),
        ("BMR - 004", [6.621, 5.730], [1.186, 5.730], 0.227, 0.38, 2.85),
    ];
    assert_eq!((beams.len(), stats.beams_skipped), (4, 0), "{beams:?}");
    for (beam, (name, start, end, b, h, top)) in beams.iter().zip(expected) {
        assert_eq!(beam.name, name);
        assert!(near(beam.start[0], start[0]) && near(beam.start[1], start[1]), "{beam:?}");
        assert!(near(beam.end[0], end[0]) && near(beam.end[1], end[1]), "{beam:?}");
        assert!(matches!(beam.section, Section::Rect(w, d) if near(w, b) && near(d, h)), "{beam:?}");
        assert!(near(beam.top.0, top) && near(beam.top.1, top), "{beam:?}");
    }
    // the beams in the model: from their top down by their height, one element each
    let layer = model.layers.iter().find(|l| l.name == "Beams").expect("beams");
    assert_eq!(layer.elements.len(), 4);
    let z: Vec<f32> = layer.positions.chunks_exact(3).map(|p| p[2]).collect();
    let (low, high) = z.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    assert!((low - 2.45).abs() < 1e-3 && (high - 2.85).abs() < 1e-3, "{low} {high}");
    check_roofs(&stats, &[RT_002]);
    check_openings(
        &stats,
        &model,
        6,
        8,
        &[
            ("DOO - 001", "SW - 002", 11.0, 4.712, 1.0, 2.1, 0.0),
            ("WD - 004", "SW - 003", 7.0, 5.74, 2.2, 1.2, 0.9),
            ("WD - 003", "SW - 004", 10.0, 4.84, 0.9, 2.26, -0.2),
        ],
    );
    // §11 (v0.6): 26 library objects, including lowercase height names
    check_objects(&stats, &model, 26, 26);
    // §11 (v0.9): the stair, no railings
    check_stair(&stats, &model, ("STAIR - 002", 17, 0.17647, 0.25), (0.1, 3.1), (0.2765, 3.1), (5.811, 6.609), (6.666, 10.916));
    assert_eq!(stats.railings.len(), 0);
    // §11 (v0.8): no meshes; 8 zones
    assert_eq!(stats.meshes.len(), 0);
    check_zones(&stats, &model, &[
        ("01", "Living Room", (0.0, 2.8), (1.413, 6.609), (5.666, 12.039), 33.114),
        ("02", "Toilet", (0.0, 2.8), (5.361, 6.609), (4.541, 5.541), 1.248),
        ("03", "Storage", (0.0, 2.8), (5.361, 6.609), (1.843, 4.416), 3.211),
        ("04", "Kitchen", (0.0, 2.8), (1.413, 5.236), (1.843, 5.666), 14.340),
        ("05", "Bedroom", (3.0, 5.8), (1.413, 5.711), (5.843, 9.141), 14.175),
        ("06", "Master Bedroom", (3.0, 5.8), (6.836, 10.609), (5.843, 12.039), 23.378),
        ("07", "Hallway", (3.0, 5.8), (4.686, 6.711), (5.843, 12.039), 8.724),
        ("08", "Bathroom", (3.0, 5.8), (1.413, 4.586), (9.241, 12.039), 8.796),
    ]);
    let roofs = model.layers.iter().find(|l| l.name == "Roofs").expect("roofs");
    assert_eq!(roofs.solid_indices().len(), roofs.indices.len(), "a closed roof body");
}

#[test]
fn sample_browser_bytes_give_the_same_model() {
    let Some(path) = sample("CH04_Part2_Walls.pln") else { return };
    let source = Source::Bytes { name: "CH04.PLN".into(), data: Arc::new(std::fs::read(&path).unwrap()) };
    let bytes = crate::loaders::load_with(&source, &Progress::default()).expect("bytes");
    let file = crate::loaders::load(&path).unwrap();
    assert_eq!(bytes.triangle_count(), file.triangle_count());
    assert_eq!(bytes.bounds, file.bounds);
}

#[test]
fn rejects_other_files_and_old_versions() {
    let load = |data: &[u8]| ArchicadLoader.load(&Source::Bytes { name: "x.pln".into(), data: Arc::new(data.to_vec()) }).unwrap_err();
    assert!(load(b"not an Archicad project at all, but long enough").contains("no ROF FDB signature"));
    assert!(load(b"MM\0\0 an Archicad 10 project of more than 32 bytes").contains("before Archicad 17"));
    // the container with nothing in it: no elements, as an Archicad 17-23 file gives
    let mut empty = b"ROF FDB ".to_vec();
    empty.resize(64, 0);
    let message = load(&empty);
    assert!(message.contains("supports Archicad 24 to 29") && message.contains("Archicad 17 to 23 are not supported"), "{message}");
    // an item that is not a block, free space or a group
    empty[48] = 1;
    assert!(load(&empty).contains("unknown item at offset 48"));
}

#[test]
fn zero_byte_mask() {
    // mask 0b0000_0101: byte, zero, byte, zeros; then 0b1: byte
    assert_eq!(unmask(&[0x05, 7, 9, 0x01, 3], 9), Some(vec![7, 0, 9, 0, 0, 0, 0, 0, 3]));
    assert_eq!(unmask(&[0x05, 7, 9, 0x01, 3, 99], 9), None, "input left over");
    assert_eq!(unmask(&[0xFF, 1], 2), None, "input too short");
    assert_eq!(unmask(&[0xFF, 1], 1 << 30), None, "more output than the input can give");
}

const STORY_ID: Guid = guid("00112233445566778899aabbccddeeff");

/// An object record (§4): class, data and associations.
fn record(class: Guid, data: &[u8], assoc: &[u8]) -> Vec<u8> {
    let mut p = class.to_vec();
    p.resize(35, 0);
    p.extend((data.len() as u32).to_le_bytes());
    p.extend(data);
    p.extend((assoc.len() as u32).to_le_bytes());
    p.extend(assoc);
    p
}

/// A block (§3) around an encoded payload; `size` is the decoded length (0x85, 0x86).
fn block(object: Guid, encoding: u8, payload: &[u8], size: usize) -> Vec<u8> {
    let mut b = b"BL".to_vec();
    b.extend([0; 4]);
    b.extend([0, 0, 1, 0xA1, encoding]);
    b.extend(object);
    b.extend((payload.len() as u16).to_le_bytes());
    if encoding != 0x84 {
        b.extend((size as u32).to_le_bytes());
    }
    b.extend([0; 4]);
    b.extend(payload);
    b.resize(b.len().div_ceil(16) * 16, 0);
    let units = (b.len() / 16) as u32;
    b[2..6].copy_from_slice(&units.to_le_bytes());
    b
}

/// §3.1 the other way round: a mask byte per 8 bytes, then the bytes that are not zero.
fn mask(p: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for group in p.chunks(8) {
        out.push(group.iter().enumerate().fold(0u8, |m, (i, &b)| m | (u8::from(b != 0) << i)));
        out.extend(group.iter().filter(|&&b| b != 0));
    }
    out
}

/// One association item `op 0x12` (§4.1) and the end of the list.
fn link(assoc: Guid, target: Guid) -> Vec<u8> {
    [&[0u8, 0, 0x12][..], &assoc, &target, &[0]].concat()
}

/// Polygon data (§7): a 4 x 2 rectangle with a 1 x 1 hole behind 5 bytes of other data, and its
/// z cache from -0.2 to 0.1.
fn polygon_data() -> Vec<u8> {
    let outer: [[f64; 2]; 5] = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0], [0.0, 0.0]];
    let hole: [[f64; 2]; 5] = [[1.0, 0.5], [1.0, 1.5], [2.0, 1.5], [2.0, 0.5], [1.0, 0.5]];
    let mut data = vec![1u8; 5];
    let bbox: Vec<u8> = [0.0f64, 0.0, 4.0, 2.0].iter().flat_map(|v| v.to_le_bytes()).collect();
    data.extend(&bbox);
    data.extend([10u32, 0, 2].iter().flat_map(|v| v.to_le_bytes()));
    for p in [[0.0f64, 0.0]].iter().chain(&outer).chain(&hole) {
        data.extend(p[0].to_le_bytes());
        data.extend(p[1].to_le_bytes());
    }
    data.extend([0u32, 5, 10].iter().flat_map(|v| v.to_le_bytes()));
    data.extend([3u8; 7]);
    data.extend(&bbox);
    data.extend([-0.2f64, 0.1].iter().flat_map(|v| v.to_le_bytes()));
    data
}

/// Wall data (§8.2): a 4 m reference line from (1, y), 0.3 m thick, height B, no polygon.
fn wall_data(id: &str, y: f64, height: f64) -> Vec<u8> {
    let mut data = vec![0u8; 38];
    data.extend([1, 0]);
    data.extend((id.len() as u32).to_le_bytes());
    data.extend(id.encode_utf16().flat_map(u16::to_le_bytes));
    let q = data.len();
    data.extend([1.0f64, y, 5.0, y].iter().flat_map(|v| v.to_le_bytes()));
    data.extend([1i32; 6].iter().flat_map(|v| v.to_le_bytes()));
    data.resize(q + 169, 0);
    for (at, v) in [(77, 0.3f64), (85, 0.3), (93, 0.0), (145, 0.0), (153, height), (161, 0.0)] {
        data[q + at..q + at + 8].copy_from_slice(&v.to_le_bytes());
    }
    data
}

/// Several association items (§4.1) and the end of the list.
fn links_of(items: &[(u8, Guid, Guid)]) -> Vec<u8> {
    let mut out = vec![0, 0];
    for (op, assoc, target) in items {
        out.push(*op);
        out.extend(assoc);
        out.extend(target);
    }
    out.push(0);
    out
}

const LINKED_TO_TOP: Guid = guid("0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a");
const LINKED_TO_OTHER: Guid = guid("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b");

/// A whole project: a wall W1 (0x85) in the outer layer, then a group in two chunks with a
/// story ("Hall", index 2, 0x84), free space, its level (4.5 m, 0x86, across the chunk
/// boundary), the level of the story above the top story (7.5 m), a slab, a wall W2 and a wall
/// W3 (0x84), and two link objects (§8.3). W1's top is linked to the story above the top story,
/// W2's link object points at something that is not a story, W3 has no link and no height.
pub(in crate::loaders) fn synthetic_file() -> Vec<u8> {
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let level = record(STORY_LEVEL, &[[0; 8], 4.5f64.to_le_bytes()].concat(), &link(other, STORY_ID));
    let packed = quicklz::compress(&level, quicklz::CompressionLevel::Lvl1);
    let mut inner = block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0);
    inner.extend([0; 16]);
    inner.extend(block(guid("0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f"), 0x86, &packed, level.len()));
    inner.extend(block(guid("0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e"), 0x84, &record(SLAB, &polygon_data(), &link(ON_STORY, STORY_ID)), 0));
    let top_level = record(STORY_LEVEL, &7.5f64.to_le_bytes(), &link(other, TOP_STORY));
    inner.extend(block(guid("0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c"), 0x84, &top_level, 0));
    let linked_wall = |id: &str, y: f64, height: f64, link: Option<Guid>| {
        let mut items = vec![(0x12, ON_STORY, STORY_ID)];
        items.extend(link.map(|l| (0x11, TOP_LINK, l)));
        record(WALL, &wall_data(id, y, height), &links_of(&items))
    };
    inner.extend(block(guid("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b01"), 0x84, &linked_wall("W2", 3.0, 2.7, Some(LINKED_TO_OTHER)), 0));
    inner.extend(block(guid("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b02"), 0x84, &linked_wall("W3", 5.0, 0.0, None), 0));
    for (object, target) in [(LINKED_TO_TOP, TOP_STORY), (LINKED_TO_OTHER, other)] {
        inner.extend(block(object, 0x84, &record(LINK, &[0; 16], &links_of(&[(0x11, LINK_STORY, target)])), 0));
    }
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    let wall = linked_wall("W1", 1.0, 2.7, Some(LINKED_TO_TOP));
    file.extend(block(guid("0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d"), 0x85, &mask(&wall), wall.len()));
    file.extend(GROUP);
    file.extend((inner.len() as u64).to_le_bytes());
    file.extend(2u64.to_le_bytes());
    for part in [&inner[..140], &inner[140..]] {
        let chunk = quicklz::compress(part, quicklz::CompressionLevel::Lvl1);
        file.extend((chunk.len() as u32).to_le_bytes());
        file.extend(chunk);
    }
    let pad = (16 - (file.len() + 2) % 16) % 16;
    file.extend((pad as u16).to_le_bytes());
    file.resize(file.len() + pad, 0);
    file.extend([0; 16]);
    file
}

/// All passes of the reader (§8.10), as for a file the browser hands over.
fn read_bytes(file: &[u8]) -> Result<Records, String> {
    read_source(&Source::Bytes { name: "x.pln".into(), data: Arc::new(file.to_vec()) })
}

#[test]
fn damaged_files_do_not_panic() {
    crate::loaders::damage::assert_robust("Archicad", &synthetic_file(), |bytes| {
        let source = Source::Bytes { name: "x.pln".into(), data: Arc::new(bytes.to_vec()) };
        let _ = ArchicadLoader.load_with(&source, &Progress::default());
    });
}

#[test]
fn reads_a_synthetic_project() {
    let records = read_bytes(&synthetic_file()).expect("container");
    assert_eq!(records.stories.get(&STORY_ID), Some(&("Hall".to_string(), 2)));
    assert_eq!(records.levels, [(vec![STORY_ID], 4.5), (vec![TOP_STORY], 7.5)]);
    assert_eq!((records.walls.len(), records.slabs.len(), records.top_links.len(), records.damaged), (3, 1, 2, 0));
    let (loaded, stats) = convert(records).expect("elements");
    assert_eq!((stats.walls, stats.walls_skipped, stats.slabs), (2, 1, 1));
    // W1 linked; W2's link object points at no story, so B counts; W3 has no height
    assert_eq!((stats.walls_linked, stats.walls_unlinked, stats.walls_no_height), (1, 1, 1));
    assert_eq!(loaded.project.levels, [("Hall".to_string(), 4.5)]);
    let walls = &loaded.layers[0];
    let range = |element: usize, axis: usize| {
        let (_, first, count) = walls.elements[element];
        walls.indices[first as usize..(first + count) as usize]
            .iter()
            .map(|&i| walls.positions[3 * i as usize + axis])
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
    };
    // W1, left of its reference line, from its story at 4.5 m up to the linked level 7.5 m + A
    assert_eq!((range(0, 0), range(0, 1), range(0, 2)), ((1.0, 5.0), (1.0, 1.3), (4.5, 7.5)));
    assert!(walls.props[0].1.contains("\"Name\":\"W1\"") && walls.props[0].1.contains("\"level\":\"Hall\""));
    assert!(walls.props[0].1.contains("\"Top\":\"linked to the story above the top story\""));
    // W2: 2.7 m from its bottom
    assert_eq!((range(1, 1), range(1, 2)), ((3.0, 3.3), (4.5, 7.2)));
    assert!(walls.props[1].1.contains("\"Name\":\"W2\"") && walls.props[1].1.contains("\"Top\":\"not linked\""));
    assert_eq!(loaded.layers[1].triangle_count(), 2 * 8 + 8 * 2);
}

/// Every prefix of a valid file, random bytes behind a valid signature and random changes to a
/// valid file: an answer (model or error) every time, quickly, without a panic.
#[test]
fn truncated_or_garbage_input_does_not_panic() {
    for file in [synthetic_file(), columns_and_beams_file(), roofs_file(), openings_file(), objects_file(), meshes_and_zones_file(), profiles_file(), arcs_file(), morphs_file(), stairs_file()] {
        garbage_rounds(&file);
    }
}

fn garbage_rounds(file: &[u8]) {
    for cut in 0..file.len() {
        let _ = read_bytes(&file[..cut]).and_then(convert);
    }
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..300 {
        let mut garbage = b"ROF FDB ".to_vec();
        garbage.resize(32 + 16 * (round % 64), 0);
        for b in &mut garbage[32..] {
            *b = next() as u8;
        }
        // the items start like real ones now and then
        if round % 3 == 0 && garbage.len() > 48 {
            garbage[32..34].copy_from_slice(b"BL");
        } else if round % 3 == 1 && garbage.len() > 48 {
            garbage[32..48].copy_from_slice(&GROUP);
        }
        let _ = read_bytes(&garbage).and_then(convert);
        let mut changed = file.to_vec();
        for _ in 0..(1 + round % 20) {
            let at = 32 + (next() as usize) % (file.len() - 32);
            changed[at] = next() as u8;
        }
        let _ = read_bytes(&changed).and_then(convert);
    }
}

/// Lengths in the file are never trusted for an allocation: a group that claims 2^64 bytes with
/// a block of 64 GiB in it, and an outer block longer than the file.
#[test]
fn huge_lengths_are_skipped_not_allocated() {
    let mut huge = b"BL".to_vec();
    huge.extend(u32::MAX.to_le_bytes());
    huge.extend([0, 0, 1, 0xA1, 0x86]);
    huge.resize(64, 0x5A);
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(GROUP);
    file.extend(u64::MAX.to_le_bytes());
    file.extend(3u64.to_le_bytes());
    for part in [&huge[..], &[0x5A; 4096][..], &[0x5A; 4096][..]] {
        let chunk = quicklz::compress(part, quicklz::CompressionLevel::Lvl1);
        file.extend((chunk.len() as u32).to_le_bytes());
        file.extend(chunk);
    }
    let pad = (16 - (file.len() + 2) % 16) % 16;
    file.extend((pad as u16).to_le_bytes());
    file.resize(file.len() + pad, 0);
    let records = read_bytes(&file).expect("the group is read past");
    assert_eq!(records.damaged, 1);
    // an outer block of 64 GiB in a file of 64 bytes
    let mut short = b"ROF FDB ".to_vec();
    short.resize(32, 0);
    short.extend(&huge[..32]);
    assert!(read_bytes(&short).err().unwrap().contains("past the end of the file"));
}

#[test]
fn finds_polygon_and_z_cache() {
    let polygon = find_polygon(&polygon_data()).expect("polygon");
    assert_eq!(polygon.coords, 10);
    let rectangle = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0]];
    let hole = vec![[1.0, 0.5], [1.0, 1.5], [2.0, 1.5], [2.0, 0.5]];
    assert_eq!(polygon.contours, [rectangle, hole]);
    assert_eq!(polygon.z, Some((-0.2, 0.1)));
    let mut layer = Layer::default();
    assert!(push_prism(&mut layer, &Prism { contours: polygon.contours, z: (-0.2, 0.1) }));
    // caps of 8 triangles each, 8 side faces of 2
    assert_eq!(layer.triangle_count(), 2 * 8 + 8 * 2);
    assert!(!crate::model::Model::new("x.pln".into(), "Archicad", vec![layer]).layers[0].solid_indices().is_empty());
}

/// Data that passes the cheap checks of the polygon search at every offset (2, 2, 2: two points,
/// two arcs, two contours) must not make it read 20 000 contour ends per offset.
#[test]
fn polygon_search_stays_fast() {
    let start = web_time::Instant::now();
    let data: Vec<u8> = std::iter::repeat_n(2u32.to_le_bytes(), MAX_ELEMENT_DATA / 4).flatten().collect();
    assert!(find_polygon(&data).is_none());
    let mut larger = data.clone();
    larger.push(0);
    assert!(find_polygon(&larger).is_none());
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// Column data (§8.5): the axis at 0 (anchor, bottom offset, anchor, 3 m) and the middle of
/// the section, the ID string at 100, then k = 0, A, H, C, 0, the anchor, the slope (vertical)
/// and the rotation.
fn column_data(id: &str, center: [f64; 2], anchor: [f64; 2], rotation: f64, [a, h, c]: [f64; 3]) -> Vec<u8> {
    let mut data: Vec<u8> = [anchor[0], anchor[1], c, anchor[0], anchor[1], 3.0, center[0], center[1]].iter().flat_map(|v| v.to_le_bytes()).collect();
    data.resize(98, 0);
    data.extend([1, 0]);
    data.extend((id.len() as u32).to_le_bytes());
    data.extend(id.encode_utf16().flat_map(u16::to_le_bytes));
    let q = data.len();
    data.extend(0u32.to_le_bytes());
    data.extend([a, h, c, 0.0, anchor[0], anchor[1]].iter().flat_map(|v| v.to_le_bytes()));
    data.resize(q + 95, 0);
    data[q + 79..q + 87].copy_from_slice(&std::f64::consts::FRAC_PI_2.to_le_bytes());
    data[q + 87..q + 95].copy_from_slice(&rotation.to_le_bytes());
    data
}

/// Beam data (§8.6): the axis with its heights at 0 if given, the ID string at 100, then
/// k = 0, s, zr and the axis.
fn beam_data(id: &str, offset: f64, zr: f64, line: [f64; 4], heights: Option<(f64, f64)>) -> Vec<u8> {
    let mut data = Vec::new();
    if let Some((z1, z2)) = heights {
        data.extend([line[0], line[1], z1, line[2], line[3], z2].iter().flat_map(|v| v.to_le_bytes()));
    }
    data.resize(98, 0);
    data.extend([1, 0]);
    data.extend((id.len() as u32).to_le_bytes());
    data.extend(id.encode_utf16().flat_map(u16::to_le_bytes));
    data.push(0);
    data.extend([offset, zr, line[0], line[1], line[2], line[3]].iter().flat_map(|v| v.to_le_bytes()));
    data
}

/// Section data (§8.7): b and d at 40 (0x82) or 52 (0x83).
fn section_data(kind: u8, b: f64, d: f64) -> Vec<u8> {
    let mut data = vec![kind];
    data.resize(if kind == 0x82 { 40 } else { 52 }, 0);
    data.extend(b.to_le_bytes());
    data.extend(d.to_le_bytes());
    data
}

/// A project of columns and beams on the story "Hall" (4.5 m), all 0x84 blocks in the outer
/// layer:
/// - K1: rectangular 0.4 × 0.2, turned 30°, middle (3, 3), anchor (2.9, 3.1), top linked to the
///   story above the top story (7.5 m) with A = -0.3 (its H of 1 m is out of date);
/// - K2: round ⌀ 0.3, middle (6, 3), not linked: from C = 0.1 up H = 2;
/// - B1: 0.2 × 0.4 from (1, 6) to (5, 6), s = 0.1, its axis from 0.5 to 1.0 above the story;
/// - B2: the same section from (1, 8) to (1, 10), no axis: horizontal at zr = 0.8;
/// - B3: a profile section, B4: no segment.
pub(in crate::loaders) fn columns_and_beams_file() -> Vec<u8> {
    let id = |k: u8| [k; 16];
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let mut blocks = vec![
        block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0),
        block(id(0x21), 0x84, &record(STORY_LEVEL, &4.5f64.to_le_bytes(), &link(other, STORY_ID)), 0),
        block(id(0x22), 0x84, &record(STORY_LEVEL, &7.5f64.to_le_bytes(), &link(other, TOP_STORY)), 0),
        block(LINKED_TO_TOP, 0x84, &record(LINK, &[0; 16], &links_of(&[(0x12, LINK_STORY, TOP_STORY)])), 0),
    ];
    // sections S1 (K1), S2 (K2), S3 (B1, B2), S4 (B3, a profile); a segment per element
    for (section, class, data) in [
        (id(0x31), SECTION_RECT, section_data(0x82, 0.4, 0.2)),
        (id(0x32), SECTION_ROUND, section_data(0x83, 0.3, 0.3)),
        (id(0x33), SECTION_RECT, section_data(0x83, 0.2, 0.4)),
        (id(0x34), SECTION_PROFILE, vec![0; 8]),
    ] {
        blocks.push(block(section, 0x84, &record(class, &data, &[0, 0, 0]), 0));
    }
    for (segment, class, section) in [
        (id(0x41), COLUMN_SEGMENT, id(0x31)),
        (id(0x42), COLUMN_SEGMENT, id(0x32)),
        (id(0x43), BEAM_SEGMENT, id(0x33)),
        (id(0x44), BEAM_SEGMENT, id(0x33)),
        (id(0x45), BEAM_SEGMENT, id(0x34)),
    ] {
        blocks.push(block(segment, 0x84, &record(class, &[0; 8], &links_of(&[(0x12, SECTION_LINK, section)])), 0));
    }
    let element = |class: Guid, data: Vec<u8>, segment: Option<Guid>, top: Option<Guid>| {
        let mut items = vec![(0x12, ON_STORY, STORY_ID)];
        let segment_link = if class == COLUMN { COLUMN_SEGMENT_LINK } else { BEAM_SEGMENT_LINK };
        items.extend(segment.map(|s| (0x12, segment_link, s)));
        items.extend(top.map(|t| (0x12, COLUMN_TOP_LINK, t)));
        record(class, &data, &links_of(&items))
    };
    let k1 = column_data("K1", [3.0, 3.0], [2.9, 3.1], std::f64::consts::FRAC_PI_6, [-0.3, 1.0, 0.0]);
    let k2 = column_data("K2", [6.0, 3.0], [6.0, 3.0], 0.0, [0.0, 2.0, 0.1]);
    blocks.push(block(id(0x51), 0x84, &element(COLUMN, k1, Some(id(0x41)), Some(LINKED_TO_TOP)), 0));
    blocks.push(block(id(0x52), 0x84, &element(COLUMN, k2, Some(id(0x42)), None), 0));
    let b1 = beam_data("B1", 0.1, 0.5, [1.0, 6.0, 5.0, 6.0], Some((0.5, 1.0)));
    let b2 = beam_data("B2", 0.0, 0.8, [1.0, 8.0, 1.0, 10.0], None);
    let b3 = beam_data("B3", 0.0, 0.8, [1.0, 11.0, 4.0, 11.0], None);
    let b4 = beam_data("B4", 0.0, 0.8, [1.0, 12.0, 4.0, 12.0], None);
    for (object, data, segment) in [(id(0x61), b1, Some(id(0x43))), (id(0x62), b2, Some(id(0x44))), (id(0x63), b3, Some(id(0x45))), (id(0x64), b4, None)] {
        blocks.push(block(object, 0x84, &element(BEAM, data, segment, None), 0));
    }
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    file
}

/// The corners (x, y) and the bottom and top of an element of a layer.
fn element_shape(layer: &Layer, element: usize) -> (Vec<[f32; 2]>, (f32, f32)) {
    let (_, first, count) = layer.elements[element];
    let mut xy: Vec<[f32; 2]> = Vec::new();
    let mut z = (f32::INFINITY, f32::NEG_INFINITY);
    for &i in &layer.indices[first as usize..(first + count) as usize] {
        let p = &layer.positions[3 * i as usize..3 * i as usize + 3];
        if !xy.iter().any(|q| (q[0] - p[0]).abs() < 1e-5 && (q[1] - p[1]).abs() < 1e-5) {
            xy.push([p[0], p[1]]);
        }
        z = (z.0.min(p[2]), z.1.max(p[2]));
    }
    (xy, z)
}

/// §8.6 (v0.4): of two candidates that both meet the conditions, the one whose axis is found
/// counts; without any axis, the first.
#[test]
fn beam_candidate_with_axis_first() {
    let data = |axis: bool| {
        let mut data = Vec::new();
        if axis {
            data.extend([1.0f64, 6.0, 0.5, 5.0, 6.0, 1.0].iter().flat_map(|v| v.to_le_bytes()));
        }
        for (at, id, values) in [(100, "X", [0.0f64, 0.5, 7.0, 7.0, 9.0, 7.0]), (200, "B5", [0.1, 0.5, 1.0, 6.0, 5.0, 6.0])] {
            data.resize(at - 2, 0);
            data.extend([1, 0]);
            data.extend((id.len() as u32).to_le_bytes());
            data.extend(id.encode_utf16().flat_map(u16::to_le_bytes));
            data.push(0);
            data.extend(values.iter().flat_map(|v| v.to_le_bytes()));
        }
        data
    };
    let with = beam_fields(&data(true)).expect("beam");
    assert_eq!((with.id.as_str(), with.top, with.offset), ("B5", (0.5, 1.0), 0.1));
    let without = beam_fields(&data(false)).expect("beam");
    assert_eq!((without.id.as_str(), without.top), ("X", (0.5, 0.5)));
}

/// Polygon data (§7) of these contours (outer first), each closed, without arcs or z cache.
fn polygon_bytes(contours: &[Vec<[f64; 2]>]) -> Vec<u8> {
    let all = contours.iter().flatten();
    let (lo, hi) = all.fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
    let coords: usize = contours.iter().map(|c| c.len() + 1).sum();
    let mut data: Vec<u8> = [lo[0], lo[1], hi[0], hi[1]].iter().flat_map(|v| v.to_le_bytes()).collect();
    data.extend([coords as u32, 0, contours.len() as u32].iter().flat_map(|v| v.to_le_bytes()));
    let points = std::iter::once([0.0, 0.0]).chain(contours.iter().flat_map(|c| c.iter().copied().chain([c[0]])));
    data.extend(points.flat_map(|p| [p[0], p[1]]).flat_map(f64::to_le_bytes));
    let mut end = 0u32;
    data.extend(0u32.to_le_bytes());
    for c in contours {
        end += c.len() as u32 + 1;
        data.extend(end.to_le_bytes());
    }
    data
}

/// Roof data (§8.8): the ID string at 40 with t at q+1, then hp, α and the pivot line before
/// the polygon at `p`.
fn roof_data(id: &str, p: usize, [hp, pitch, thickness]: [f64; 3], line: [f64; 4], contours: &[Vec<[f64; 2]>]) -> Vec<u8> {
    let mut data = vec![0u8; 38];
    data.extend([1, 0]);
    data.extend((id.len() as u32).to_le_bytes());
    data.extend(id.encode_utf16().flat_map(u16::to_le_bytes));
    data.push(0);
    data.extend(thickness.to_le_bytes());
    data.resize(p - 62, 0);
    data.extend(hp.to_le_bytes());
    data.push(0);
    data.extend(pitch.to_le_bytes());
    data.extend(line.iter().flat_map(|v| v.to_le_bytes()));
    data.resize(p, 0);
    data.extend(polygon_bytes(contours));
    data
}

/// A rectangle from (x0, y0) to (x1, y1), counter-clockwise.
fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Roofs on the story "Hall" (4.5 m), 0x84 blocks in the outer layer:
/// - R1: 30°, hp 0.2, t 0.25, pivot line (0, 0)-(4, 0), the plane to its left (y 0 to 3):
///   rising to the left of the line;
/// - R2: the same to its right (y −3 to 0): rising to the right;
/// - R3: flat, t 0.3, no pivot line;
/// - R4: 20°, a 4 × 4 plane with a 1 × 1 hole;
/// - R5: no polygon; R6: its polygon too near the start (p < 300); R7: thickness 0.
pub(in crate::loaders) fn roofs_file() -> Vec<u8> {
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let mut blocks = vec![
        block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0),
        block([0x21; 16], 0x84, &record(STORY_LEVEL, &4.5f64.to_le_bytes(), &link(other, STORY_ID)), 0),
    ];
    let line = [0.0, 0.0, 4.0, 0.0];
    let roofs = [
        roof_data("R1", 320, [0.2, 30.0, 0.25], line, &[rectangle(0.0, 0.0, 4.0, 3.0)]),
        roof_data("R2", 320, [0.2, 30.0, 0.25], line, &[rectangle(0.0, -3.0, 4.0, 0.0)]),
        roof_data("R3", 320, [0.2, 0.0, 0.3], [0.0; 4], &[rectangle(10.0, 0.0, 12.0, 2.0)]),
        roof_data("R4", 320, [0.0, 20.0, 0.2], [20.0, 0.0, 24.0, 0.0], &[rectangle(20.0, 0.0, 24.0, 4.0), rectangle(21.0, 1.0, 22.0, 2.0)]),
        roof_data("R5", 320, [0.0, 20.0, 0.2], line, &[]).into_iter().take(320).collect(),
        roof_data("R6", 290, [0.0, 20.0, 0.2], line, &[rectangle(0.0, 0.0, 1.0, 1.0)]),
        roof_data("R7", 320, [0.0, 20.0, 0.0], line, &[rectangle(0.0, 0.0, 1.0, 1.0)]),
    ];
    for (k, data) in roofs.iter().enumerate() {
        blocks.push(block([0x70 + k as u8; 16], 0x84, &record(ROOF, data, &link(ON_STORY, STORY_ID)), 0));
    }
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    file
}

/// Window or door data (§8.9): b and h at 16 and 24, the ID string at 100, m and s 24 and 64
/// bytes after its end.
fn opening_data(id: &str, [middle, width, height, sill]: [f64; 4]) -> Vec<u8> {
    let mut data = vec![0u8; 16];
    data.extend([width, height].iter().flat_map(|v| v.to_le_bytes()));
    data.resize(98, 0);
    data.extend([1, 0]);
    data.extend((id.len() as u32).to_le_bytes());
    data.extend(id.encode_utf16().flat_map(u16::to_le_bytes));
    let q = data.len();
    data.resize(q + 72, 0);
    data[q + 24..q + 32].copy_from_slice(&middle.to_le_bytes());
    data[q + 64..q + 72].copy_from_slice(&sill.to_le_bytes());
    data
}

/// Walls on the story "Hall" (4.5 m), each 4 m from (1, y) to (5, y), 0.3 thick to the left
/// of that line, 2.7 high, with their windows and doors (middle, width, height, sill):
/// - W1 (y 0): a door D1 (1, 0.8, 2.1, 0);
/// - W2 (y 2): a window N1 (2, 1, 1.2, 0.9);
/// - W3 (y 4): a door D2 (1, 0.8, 2.1, 0) and a window N2 (3, 1, 1, 1);
/// - W4 (y 6): a window N3 (3.8, 1, 1, 1) that reaches 0.3 past the end of the wall, one
///   whose width is 0 and one whose record is missing.
pub(in crate::loaders) fn openings_file() -> Vec<u8> {
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let mut blocks = vec![
        block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0),
        block([0x21; 16], 0x84, &record(STORY_LEVEL, &4.5f64.to_le_bytes(), &link(other, STORY_ID)), 0),
    ];
    let openings: [(u8, bool, &str, [f64; 4]); 6] = [
        (0x81, true, "D1", [1.0, 0.8, 2.1, 0.0]),
        (0x82, false, "N1", [2.0, 1.0, 1.2, 0.9]),
        (0x83, true, "D2", [1.0, 0.8, 2.1, 0.0]),
        (0x84, false, "N2", [3.0, 1.0, 1.0, 1.0]),
        (0x85, false, "N3", [3.8, 1.0, 1.0, 1.0]),
        (0x86, false, "N4", [2.0, 0.0, 1.0, 1.0]),
    ];
    for (k, door, id, values) in openings {
        blocks.push(block([k; 16], 0x84, &record(if door { DOOR } else { WINDOW }, &opening_data(id, values), &[0, 0, 0]), 0));
    }
    let walls: [(&str, f64, &[u8]); 4] = [("W1", 0.0, &[0x81]), ("W2", 2.0, &[0x82]), ("W3", 4.0, &[0x83, 0x84]), ("W4", 6.0, &[0x85, 0x86, 0x87])];
    for (k, (id, y, openings)) in walls.into_iter().enumerate() {
        let mut items = vec![(0x12, ON_STORY, STORY_ID)];
        let doors: Vec<Guid> = openings.iter().filter(|&&o| o == 0x81 || o == 0x83).map(|&o| [o; 16]).collect();
        let windows: Vec<Guid> = openings.iter().filter(|&&o| o != 0x81 && o != 0x83).map(|&o| [o; 16]).collect();
        items.extend(doors.iter().map(|&d| (0x11, WALL_DOORS, d)));
        let mut assoc = links_of(&items);
        // the windows of W3 and W4 as one 0x01 item with several targets
        assoc.pop();
        if !windows.is_empty() {
            assoc.push(0x01);
            assoc.extend(WALL_WINDOWS);
            assoc.extend((windows.len() as u32).to_le_bytes());
            assoc.extend(windows.concat());
        }
        assoc.push(0);
        blocks.push(block([0x90 + k as u8; 16], 0x84, &record(WALL, &wall_data(id, y, 2.7), &assoc), 0));
    }
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    file
}

/// The volume of an element of a layer (divergence theorem; a closed body).
fn volume(layer: &Layer, element: usize) -> f64 {
    let (_, first, count) = layer.elements[element];
    let p = |i: u32| glam::DVec3::from_array(std::array::from_fn(|k| layer.positions[3 * i as usize + k] as f64));
    layer.indices[first as usize..(first + count) as usize].chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0).sum()
}

/// §8.9: a wall with 1500 openings, each a millimetre wide in a row: the first 1000 are cut,
/// quickly, the rest skipped and counted.
#[test]
fn many_openings_in_one_wall_stay_fast() {
    let start = web_time::Instant::now();
    let mut story = vec![0u8; 10];
    story.extend(0u32.to_le_bytes());
    story.extend(0i16.to_le_bytes());
    let mut blocks = vec![block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0)];
    let count = 1500u32;
    let id = |k: u32| {
        let mut g = [0x5A; 16];
        g[..4].copy_from_slice(&k.to_le_bytes());
        g
    };
    for k in 0..count {
        let data = opening_data("N", [0.001 + 0.0025 * k as f64, 0.001, 1.0, 0.5]);
        blocks.push(block(id(k), 0x84, &record(WINDOW, &data, &[0, 0, 0]), 0));
    }
    let mut assoc = vec![0, 0, 0x12];
    assoc.extend(ON_STORY);
    assoc.extend(STORY_ID);
    assoc.push(0x01);
    assoc.extend(WALL_WINDOWS);
    assoc.extend(count.to_le_bytes());
    assoc.extend((0..count).flat_map(id));
    assoc.push(0);
    blocks.push(block([0x91; 16], 0x84, &record(WALL, &wall_data("W", 0.0, 2.7), &assoc), 0));
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    let (loaded, stats) = convert(read_bytes(&file).unwrap()).unwrap();
    assert_eq!((stats.openings.len(), stats.openings_skipped, stats.openings_too_many), (1000, 500, 500));
    assert!(loaded.project.info.iter().any(|(k, v)| k == "Archicad openings" && v.contains("500 past the first 1000 of one wall")));
    let walls = &loaded.layers[0];
    assert_eq!(walls.solid_indices().len(), walls.indices.len());
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

/// Library-object data (§8.10): x, y, rotation, z, A, B at 64, with the marks 17 bytes before
/// them when `marked`; a second set at 150 makes the place ambiguous.
fn object_data(fields: [f64; 6], marked: bool, twice: bool) -> Vec<u8> {
    let mut data = vec![0u8; 40];
    for p in if twice { vec![64, 150] } else { vec![64] } {
        data.resize(p - 17, 0);
        if marked {
            data.extend([1, 0, 0, 0, 0, 0, 1, 0]);
        }
        data.resize(p, 0);
        data.extend(fields.iter().flat_map(|v| v.to_le_bytes()));
    }
    data.resize(data.len() + 20, 0);
    data
}

/// An outline cache (§8.10): xmin, xmax, ymin, ymax at 9; rotation, x, y at 67.
fn outline_data([x0, x1, y0, y1]: [f64; 4], [rotation, x, y]: [f64; 3]) -> Vec<u8> {
    let mut data = vec![0u8; 91];
    for (at, v) in [(9, x0), (17, x1), (25, y0), (33, y1), (67, rotation), (75, x), (83, y)] {
        data[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
    data
}

/// A parameter block (§8.10): items of 72 bytes, the value before a 32-byte name.
fn parameters_data(items: &[(&str, f64)]) -> Vec<u8> {
    let mut data = vec![0u8; 32];
    for (name, value) in items {
        data.extend(value.to_le_bytes());
        let mut field = [0u8; 32];
        field[..name.len()].copy_from_slice(name.as_bytes());
        data.extend(field);
        data.resize(data.len() + 32, 0);
    }
    data
}

/// A library reference (§8.10): some bytes, then the library part's file name as a u32
/// length and UTF-16 characters.
fn library_data(name: &str) -> Vec<u8> {
    let mut data = vec![7u8; 40];
    for text in [format!("{name}.gsm"), name.to_string(), "Library 26".to_string()] {
        data.extend([1, 0]);
        data.extend((text.encode_utf16().count() as u32).to_le_bytes());
        data.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        data.extend([0u8; 6]);
    }
    data
}

/// Library objects on the story "Hall" (4.5 m), 0x84 blocks in the outer layer:
/// - O1 "Table 26": 2 × 1, z 0.1, ZZYZX 0.8, anchored at its corner (1, 1) and a cache
///   1..3 × 1..2 that A × B fits: drawn around the middle of the cache;
/// - O2 "Sofa 26": 1 × 1, ZZYZX 0.7, a larger cache 5..7 × 5..6.5: drawn as the cache;
/// - O3 "Lamp 26": no cache, 1 × 0.5 turned 90° around (10, 10), ZZYZX 0.9 in a parameter
///   block that comes before its library reference in the file;
/// - O4 "Chair 26": no cache, no ZZYZX: 1 m high, height unknown;
/// - O5 "Tree 26": ZZYZX 0: skipped; O6: no story, a 2D symbol: ignored;
/// - O7: two places for its fields: skipped.
pub(in crate::loaders) fn objects_file() -> Vec<u8> {
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let mut blocks = vec![
        block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0),
        block([0x21; 16], 0x84, &record(STORY_LEVEL, &4.5f64.to_le_bytes(), &link(other, STORY_ID)), 0),
    ];

    let id = |kind: u8, k: u8| [kind, k, kind, k, kind, k, kind, k, kind, k, kind, k, kind, k, kind, k];
    // O3's parameter block before everything that refers to it
    blocks.push(block(id(0xB3, 3), 0x84, &record(PARAMETERS, &parameters_data(&[("A", 1.0), ("ZZYZX", 0.9)]), &[0, 0, 0]), 0));
    // number, library part, fields, outline cache (bounds, rotation and x, y), ZZYZX, placed
    // on a story, fields twice
    type Synthetic = (u8, &'static str, [f64; 6], Option<([f64; 4], [f64; 3])>, Option<f64>, bool, bool);
    let objects: [Synthetic; 7] = [
        (1, "Table 26", [1.0, 1.0, 0.0, 0.1, 2.0, 1.0], Some(([1.0, 3.0, 1.0, 2.0], [0.0, 1.0, 1.0])), Some(0.8), true, false),
        (2, "Sofa 26", [5.0, 5.0, 0.0, 0.0, 1.0, 1.0], Some(([5.0, 7.0, 5.0, 6.5], [0.0, 5.0, 5.0])), Some(0.7), true, false),
        (3, "Lamp 26", [10.0, 10.0, std::f64::consts::FRAC_PI_2, 0.0, 1.0, 0.5], None, Some(0.9), true, false),
        (4, "Chair 26", [12.0, 1.0, 0.0, 0.0, 0.5, 0.5], None, None, true, false),
        (5, "Tree 26", [14.0, 1.0, 0.0, 0.0, 3.0, 3.0], None, Some(0.0), true, false),
        (6, "Symbol 26", [16.0, 1.0, 0.0, 0.0, 1.0, 1.0], None, Some(1.0), false, false),
        (7, "Twice 26", [18.0, 1.0, 0.0, 0.0, 1.0, 1.0], None, Some(1.0), true, true),
    ];
    for (k, name, fields, outline, height, story, twice) in objects {
        let mut items = Vec::new();
        if story {
            items.push((0x12, ON_STORY, STORY_ID));
        }
        if let Some((bounds, at)) = outline {
            items.push((0x11, OBJECT_OUTLINE, id(0xA0, k)));
            blocks.push(block(id(0xA0, k), 0x84, &record(OUTLINE, &outline_data(bounds, at), &[0, 0, 0]), 0));
        }
        items.push((0x11, OBJECT_LIBRARY, id(0xB0, k)));
        let data = object_data(fields, outline.is_none(), twice);
        blocks.push(block(id(0xD0, k), 0x84, &record(OBJECT, &data, &links_of(&items)), 0));
        let parameters = match height {
            Some(h) => vec![("A", fields[4]), ("ZZYZX", h)],
            None => vec![("A", fields[4]), ("B", fields[5])],
        };
        blocks.push(block(id(0xB0, k), 0x84, &record(LIBRARY, &library_data(name), &links_of(&[(0x11, LIBRARY_PARAMETERS, id(0xB3, k))])), 0));
        if k != 3 {
            blocks.push(block(id(0xB3, k), 0x84, &record(PARAMETERS, &parameters_data(&parameters), &[0, 0, 0]), 0));
        }
    }
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    file
}

/// An ID string as in §8.2: `01 00`, u32 n and n UTF-16LE units.
fn id_string(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = vec![1, 0];
    out.extend((units.len() as u32).to_le_bytes());
    out.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    out
}

/// Mesh data (§8.11): its name ending at P − 115 where ref starts, t at P − 60, the outline
/// polygon at P, then `after` (the layout without cache).
fn mesh_data(name: &str, [reference, thickness]: [f64; 2], outline: &[Vec<[f64; 2]>], after: &[u8]) -> Vec<u8> {
    let mut data = vec![0u8; 20];
    data.extend(id_string(name));
    let q = data.len();
    data.extend(reference.to_le_bytes());
    data.resize(q + 55, 0);
    data.extend(thickness.to_le_bytes());
    data.resize(q + 115, 0);
    data.extend(polygon_bytes(outline));
    data.extend(after);
    data
}

/// The layout after the polygon of a mesh without cache (§8.11): the vertex numbers of the
/// polygon points (point 0 first), and the heights of those vertices.
fn mesh_fallback(ids: &[u32], heights: &[(u32, f64)]) -> Vec<u8> {
    let list = |n: usize| [&1u16.to_le_bytes()[..], &(n as u32).to_le_bytes()].concat();
    let mut out = list(ids.len());
    out.extend(ids.iter().flat_map(|v| v.to_le_bytes()));
    for _ in 0..2 {
        out.extend(list(ids.len()));
        out.extend(vec![0u8; 4 * ids.len()]);
    }
    out.extend(list(1));
    out.extend([0u8; 16]);
    out.extend([0u8; 16]);
    // one point inside the outline, left out
    out.extend(1u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend([5.0f64, 5.0, 9.0].iter().flat_map(|v| v.to_le_bytes()));
    out.extend(99u32.to_le_bytes());
    out.extend(list(0));
    out.extend([0u8; 10]);
    out.extend((heights.len() as u32).to_le_bytes());
    for (id, z) in heights {
        out.extend(id.to_le_bytes());
        out.extend(z.to_le_bytes());
    }
    out
}

/// A triangulation cache (§8.11): the vertices, triangles (status, e0, e1, e2) and edges
/// (kind, va, vb).
fn mesh_cache_data(vertices: &[[f64; 3]], triangles: &[[i32; 4]], edges: &[[i32; 3]]) -> Vec<u8> {
    let mut out = vec![1, 0, 3, 0, 0];
    out.extend((vertices.len() as u32).to_le_bytes());
    out.extend(vertices.iter().flatten().flat_map(|v| v.to_le_bytes()));
    out.extend((triangles.len() as u32).to_le_bytes());
    out.extend(triangles.iter().flatten().flat_map(|v| v.to_le_bytes()));
    out.extend((edges.len() as u32).to_le_bytes());
    for [kind, a, b] in edges {
        out.extend([*kind, 0, 0, *a, *b, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
    }
    out
}

/// Zone data (§8.12): its name ending where its number's ID string starts, the number ending
/// at P0 − 63 where Cb, H and S start, the polygon at P0, and T 33 bytes before the end.
fn zone_data(number: &str, name: &str, [bottom, height, floor, top]: [f64; 4], outline: &[Vec<[f64; 2]>]) -> Vec<u8> {
    let mut data = vec![0u8; 20];
    data.extend(id_string(name));
    data.extend(id_string(number));
    let q = data.len();
    data.extend([bottom, height, floor].iter().flat_map(|v| v.to_le_bytes()));
    data.resize(q + 63, 0);
    data.extend(polygon_bytes(outline));
    data.extend([0u8; 8]);
    data.extend(top.to_le_bytes());
    data.extend([0u8; 25]);
    data
}

/// Meshes and zones on the story "Hall" (4.5 m), with the story above the top story at 7.5 m:
/// - M1 "Hill": the square 0..10, ref 0.2, t 1: a cache of the 4 corners (z 0, 0, 1, 1) and a
///   middle (z 2), 4 triangles around the middle, a free one and one with a bad edge;
/// - M2 "Flat": the square 20..30 without cache, its corners at 0, 0.5, 1 and 0.5;
/// - Z1 "01 Hall room  ": 6 × 4 with a 1 × 1 hole, its top linked (7.5 − 0.3);
/// - Z2 "02 Store": not linked, Cb 0.1, S 0.1, H 2 (its T of 99 out of date);
/// - Z3 "03 Void": not linked, H 0: skipped.
pub(in crate::loaders) fn meshes_and_zones_file() -> Vec<u8> {
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let square = |x: f64| vec![rectangle(x, 0.0, x + 10.0, 10.0)];
    let mut blocks = vec![
        block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0),
        block([0x21; 16], 0x84, &record(STORY_LEVEL, &4.5f64.to_le_bytes(), &link(other, STORY_ID)), 0),
        block([0x22; 16], 0x84, &record(STORY_LEVEL, &7.5f64.to_le_bytes(), &link(other, TOP_STORY)), 0),
        block(LINKED_TO_TOP, 0x84, &record(LINK, &[0; 16], &links_of(&[(0x12, LINK_STORY, TOP_STORY)])), 0),
    ];
    // M1: edges 1-4 along the outline, 5-8 from the middle (4) to each corner
    let vertices = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 1.0], [0.0, 10.0, 1.0], [5.0, 5.0, 2.0]];
    let mut edges: Vec<[i32; 3]> = (0..4).map(|k| [12, k, (k + 1) % 4]).collect();
    edges.extend((0..4).map(|k| [0, 4, k]));
    let mut triangles: Vec<[i32; 4]> = (0..4).map(|k| [0, k + 1, -(5 + (k + 1) % 4), 5 + k]).collect();
    triangles.push([1, 1, 2, 3]);
    triangles.push([0, 0, 2, 3]);
    blocks.push(block([0x31; 16], 0x84, &record(MESH_CACHE, &mesh_cache_data(&vertices, &triangles, &edges), &[0, 0, 0]), 0));
    let hill = mesh_data("Hill", [0.2, 1.0], &square(0.0), &[1, 2, 3, 4, 5]);
    blocks.push(block([0x32; 16], 0x84, &record(MESH, &hill, &links_of(&[(0x12, ON_STORY, STORY_ID), (0x11, MESH_CACHE_LINK, [0x31; 16])])), 0));
    let fallback = mesh_fallback(&[0, 11, 12, 13, 14, 11], &[(11, 0.0), (12, 0.5), (13, 1.0), (14, 0.5)]);
    let flat = mesh_data("Flat", [0.2, 1.0], &square(20.0), &fallback);
    blocks.push(block([0x33; 16], 0x84, &record(MESH, &flat, &links_of(&[(0x12, ON_STORY, STORY_ID)])), 0));
    let hall = vec![rectangle(0.0, 20.0, 6.0, 24.0), rectangle(2.0, 21.0, 3.0, 22.0)];
    let zones: [(&str, &str, [f64; 4], bool); 3] =
        [("01", "Hall room  ", [0.0, 2.5, 0.1, -0.3], true), ("02", "Store", [0.1, 2.0, 0.1, 99.0], false), ("03", "Void", [0.0, 0.0, 0.0, 0.0], false)];
    for (k, (number, name, values, linked)) in zones.into_iter().enumerate() {
        let mut items = vec![(0x12, ON_STORY, STORY_ID)];
        if linked {
            items.push((0x11, ZONE_TOP_LINK, LINKED_TO_TOP));
        }
        let outline = if k == 0 { hall.clone() } else { vec![rectangle(10.0 * k as f64, 20.0, 10.0 * k as f64 + 2.0, 22.0)] };
        blocks.push(block([0x40 + k as u8; 16], 0x84, &record(ZONE, &zone_data(number, name, values, &outline), &links_of(&items)), 0));
    }
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    file
}

/// A fill of a profile (§8.13): `u16 1`, the points (point 0 at (0, 0), each contour closed),
/// `u16 1`, the arcs, `u16 1`, the contour ends.
fn fill_bytes(contours: &[Vec<[f64; 2]>], arcs: &[(u32, u32, f64)]) -> Vec<u8> {
    let mut points = vec![[0.0, 0.0]];
    let mut ends = vec![0u32];
    for c in contours {
        points.extend(c.iter().copied().chain([c[0]]));
        ends.push(points.len() as u32 - 1);
    }
    let list = |n: usize| [&1u16.to_le_bytes()[..], &(n as u32).to_le_bytes()].concat();
    let mut out = list(points.len());
    out.extend(points.iter().flatten().flat_map(|v| v.to_le_bytes()));
    out.extend(list(arcs.len()));
    for (from, to, angle) in arcs {
        out.extend(from.to_le_bytes());
        out.extend(to.to_le_bytes());
        out.extend(angle.to_le_bytes());
    }
    out.extend(list(ends.len()));
    out.extend(ends.iter().flat_map(|v| v.to_le_bytes()));
    out
}

/// A profile object (§8.13): version 2, "$mm" and the bounding box at 366, K at 430, the fills
/// from 434, then the same fills once more.
fn profile_data(bbox: [f64; 4], k: u32, fills: &[Vec<u8>]) -> Vec<u8> {
    let mut data = 2u16.to_le_bytes().to_vec();
    data.resize(366, 0);
    data.extend(b"$mm");
    data.extend(bbox.iter().flat_map(|v| v.to_le_bytes()));
    data.resize(430, 0);
    data.extend(k.to_le_bytes());
    for _ in 0..2 {
        for fill in fills {
            data.extend(fill);
            data.extend([0u8; 3]);
        }
    }
    data
}

/// Profile beams and a profile column on the story "Hall" (4.5 m), each with its own segment,
/// profile section and profile object:
/// - BA: 0.2 × 0.1 with its top edge an arc of +π (bulging up to 0.2), along +x at y 0, the
///   axis at zr 0.5, mirror flag 0;
/// - BM: 0.3 × 0.1 along +x at y 5, mirror flag 1;
/// - BS: 0.3 × 0.1 along +x at y 10, its axis from 0 to 1 above the story (sloped);
/// - BB: a header with K 2 and its fills cut off: drawn as the box −0.05..0.05 × 0..0.2, at y 15;
/// - BX: a profile object whose header does not read: skipped;
/// - KP: a column with an L-shaped profile around (20, 20), C 0, H 2.
pub(in crate::loaders) fn profiles_file() -> Vec<u8> {
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let mut blocks = vec![
        block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0),
        block([0x21; 16], 0x84, &record(STORY_LEVEL, &4.5f64.to_le_bytes(), &link(other, STORY_ID)), 0),
    ];
    let square = |w: f64| vec![rectangle(0.0, 0.0, w, 0.1)];
    let arc = fill_bytes(&square(0.2), &[(3, 4, std::f64::consts::PI)]);
    let flat = fill_bytes(&square(0.3), &[]);
    let ell = fill_bytes(&[vec![[0.0, 0.0], [0.3, 0.0], [0.3, 0.1], [0.1, 0.1], [0.1, 0.3], [0.0, 0.3]]], &[]);
    let mut bad = profile_data([0.0, 0.0, 0.3, 0.1], 1, std::slice::from_ref(&flat));
    bad[366..369].copy_from_slice(b"xxx");
    let mut alternate = profile_data([0.0, 0.0, 0.2, 0.2], 1, std::slice::from_ref(&arc));
    alternate[27..30].copy_from_slice(b"$WW");
    alternate[366..369].copy_from_slice(b"$WW");
    let profiles = [
        alternate,
        profile_data([0.0, 0.0, 0.3, 0.1], 1, std::slice::from_ref(&flat)),
        profile_data([0.0, 0.0, 0.3, 0.1], 1, std::slice::from_ref(&flat)),
        profile_data([-0.05, 0.0, 0.05, 0.2], 2, &[fill_bytes(&[rectangle(-0.05, 0.0, 0.05, 0.2)], &[])])[..434 + 100].to_vec(),
        bad,
        profile_data([0.0, 0.0, 0.3, 0.3], 1, std::slice::from_ref(&ell)),
    ];
    let id = |kind: u8, k: usize| [kind, k as u8, kind, k as u8, kind, k as u8, kind, k as u8, kind, k as u8, kind, k as u8, kind, k as u8, kind, k as u8];
    for (k, profile) in profiles.iter().enumerate() {
        blocks.push(block(id(0xE0, k), 0x84, &record(PROFILE, profile, &[0, 0, 0]), 0));
        blocks.push(block(id(0xE1, k), 0x84, &record(SECTION_PROFILE, &[0; 32], &links_of(&[(0x11, PROFILE_LINK, id(0xE0, k))])), 0));
        let class = if k == 5 { COLUMN_SEGMENT } else { BEAM_SEGMENT };
        blocks.push(block(id(0xE2, k), 0x84, &record(class, &[0; 8], &links_of(&[(0x12, SECTION_LINK, id(0xE1, k))])), 0));
    }
    // name, y, axis heights, mirror flag
    type Synthetic = (&'static str, f64, Option<(f64, f64)>, u8);
    let beams: [Synthetic; 5] =
        [("BA", 0.0, None, 0), ("BM", 5.0, None, 1), ("BS", 10.0, Some((0.0, 1.0)), 0), ("BB", 15.0, None, 0), ("BX", 20.0, None, 0)];
    for (k, (name, y, heights, flag)) in beams.into_iter().enumerate() {
        let mut data = beam_data(name, 0.0, 0.5, [1.0, y, 5.0, y], heights);
        let q = 104 + 2 * name.len();
        data.resize(q + 96, 0);
        data[q + 95] = flag;
        let items = [(0x12, ON_STORY, STORY_ID), (0x12, BEAM_SEGMENT_LINK, id(0xE2, k))];
        blocks.push(block(id(0xE3, k), 0x84, &record(BEAM, &data, &links_of(&items)), 0));
    }
    let column = column_data("KP", [20.0, 20.0], [20.0, 20.0], 0.0, [0.0, 2.0, 0.0]);
    let items = [(0x12, ON_STORY, STORY_ID), (0x12, COLUMN_SEGMENT_LINK, id(0xE2, 5))];
    blocks.push(block(id(0xE4, 5), 0x84, &record(COLUMN, &column, &links_of(&items)), 0));
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    file
}

/// Slab data with a polygon with arcs (§8.16.1): its bbox, counts, points (point 0 at (0, 0),
/// one closed contour), the arcs after an empty item, the contour ends, and the z cache 0..0.3.
fn arc_slab_data(points: &[[f64; 2]], arcs: &[(u32, u32, f64)], bbox: [f64; 4]) -> Vec<u8> {
    let mut data = vec![1u8; 5];
    let bbox_bytes: Vec<u8> = bbox.iter().flat_map(|v| v.to_le_bytes()).collect();
    data.extend(&bbox_bytes);
    data.extend([points.len() as u32, arcs.len() as u32, 1].iter().flat_map(|v| v.to_le_bytes()));
    data.extend(std::iter::once([0.0, 0.0]).chain(points.iter().copied()).flatten().flat_map(f64::to_le_bytes));
    data.extend([0u8; 16]);
    for (from, to, angle) in arcs {
        data.extend(from.to_le_bytes());
        data.extend(to.to_le_bytes());
        data.extend(angle.to_le_bytes());
    }
    data.extend([0u32, points.len() as u32].iter().flat_map(|v| v.to_le_bytes()));
    data.extend([3u8; 7]);
    data.extend(&bbox_bytes);
    data.extend([0.0f64, 0.3].iter().flat_map(|v| v.to_le_bytes()));
    data
}

/// Slabs with arcs (§8.16.1): S1, 4 × 2 whose right edge is an arc of +π/2 (bulging out to
/// x = 3 + √2); S2, the same at x 10 with also its left edge an arc of −π/2 (bulging in).
pub(in crate::loaders) fn arcs_file() -> Vec<u8> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let out = 3.0 + 2f64.sqrt();
    let s1 = arc_slab_data(&[[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0], [0.0, 0.0]], &[(2, 3, quarter)], [0.0, 0.0, out, 2.0]);
    let s2 = arc_slab_data(
        &[[10.0, 0.0], [14.0, 0.0], [14.0, 2.0], [10.0, 2.0], [10.0, 0.0]],
        &[(2, 3, quarter), (4, 5, -quarter)],
        [10.0, 0.0, 10.0 + out, 2.0],
    );
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(block([0x51; 16], 0x84, &record(SLAB, &s1, &[0, 0, 0]), 0));
    file.extend(block([0x52; 16], 0x84, &record(SLAB, &s2, &[0, 0, 0]), 0));
    file
}

/// A morph body (§8.16.3) of these vertices and faces (loops of vertex indices, the outer one
/// counter-clockwise seen from outside, holes the other way): the edges and their faces, the
/// edge references (0 between loops), a normal per face and the faces.
fn body_data(vertices: &[[f64; 3]], faces: &[Vec<Vec<usize>>]) -> Vec<u8> {
    let mut edges: Vec<(usize, usize, u32, u32)> = Vec::new();
    let mut refs: Vec<i32> = Vec::new();
    let mut spans = Vec::new();
    for (f, loops) in faces.iter().enumerate() {
        let first = refs.len();
        for (k, l) in loops.iter().enumerate() {
            if k > 0 {
                refs.push(0);
            }
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                let found = edges.iter().position(|e| (e.0, e.1) == (a, b) || (e.0, e.1) == (b, a));
                let k = found.unwrap_or_else(|| {
                    edges.push((a, b, u32::MAX, u32::MAX));
                    edges.len() - 1
                });
                let e = &mut edges[k];
                if e.2 == u32::MAX { e.2 = f as u32 } else { e.3 = f as u32 }
                refs.push(if (e.0, e.1) == (a, b) { k as i32 + 1 } else { -(k as i32 + 1) });
            }
        }
        spans.push((first, refs.len() - 1));
    }
    let mut data = 4u16.to_le_bytes().to_vec();
    data.push(0x83);
    data.resize(156, 0);
    data.extend((vertices.len() as u32).to_le_bytes());
    data.extend(vertices.iter().flatten().flat_map(|v| v.to_le_bytes()));
    data.extend(0u32.to_le_bytes());
    data.extend((edges.len() as u32).to_le_bytes());
    for (a, b, f1, f2) in &edges {
        data.extend([0x40000u32, 0, *a as u32, *b as u32, *f1, *f2].iter().flat_map(|v| v.to_le_bytes()));
    }
    data.extend((refs.len() as u32).to_le_bytes());
    data.extend(refs.iter().flat_map(|v| v.to_le_bytes()));
    data.extend((faces.len() as u32).to_le_bytes());
    data.extend(std::iter::repeat_n([0.0f64, 0.0, 1.0], faces.len()).flatten().flat_map(f64::to_le_bytes));
    data.extend((faces.len() as u32).to_le_bytes());
    for (f, (first, last)) in spans.iter().enumerate() {
        data.extend([2u32, 0, 0, 0, 0, f as u32 + 1, *first as u32, *last as u32, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
    }
    data.extend([0u8; 16]);
    data
}

/// A box from (0, 0, 0) to `size`: 8 vertices, 6 faces facing out.
fn box_body(size: [f64; 3]) -> Vec<u8> {
    let v: Vec<[f64; 3]> = (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { size[k] } else { 0.0 })).collect();
    let middle = size.map(|s| s / 2.0);
    let faces: Vec<Vec<Vec<usize>>> = [[0, 2, 6, 4], [1, 5, 7, 3], [0, 4, 5, 1], [2, 3, 7, 6], [0, 1, 3, 2], [4, 6, 7, 5]]
        .iter()
        .map(|f| {
            // turned to face away from the middle (counter-clockwise seen from outside)
            let (a, b, c) = (v[f[0]], v[f[1]], v[f[2]]);
            let (u, w) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
            let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            let out: f64 = (0..3).map(|k| n[k] * (a[k] - middle[k])).sum();
            let mut l = f.to_vec();
            if out < 0.0 {
                l.reverse();
            }
            vec![l]
        })
        .collect();
    body_data(&v, &faces)
}

/// A 4 × 4 × 1 block with a 2 × 2 hole through it: top and bottom faces with a hole loop.
fn frame_body() -> Vec<u8> {
    let square = |a: f64, b: f64| [[a, a], [b, a], [b, b], [a, b]];
    let mut v = Vec::new();
    for (ring, z) in [(square(0.0, 4.0), 0.0), (square(0.0, 4.0), 1.0), (square(1.0, 3.0), 0.0), (square(1.0, 3.0), 1.0)] {
        v.extend(ring.iter().map(|p| [p[0], p[1], z]));
    }
    // outer bottom 0-3, outer top 4-7, inner bottom 8-11, inner top 12-15
    let mut faces = vec![vec![vec![4, 5, 6, 7], vec![12, 15, 14, 13]], vec![vec![0, 3, 2, 1], vec![8, 9, 10, 11]]];
    for k in 0..4 {
        let j = (k + 1) % 4;
        faces.push(vec![vec![k, j, 4 + j, 4 + k]]);
        faces.push(vec![vec![8 + j, 8 + k, 12 + k, 12 + j]]);
    }
    body_data(&v, &faces)
}

/// Morph data (§8.16.3): its ID string at 40, then 5 bytes and the matrix [R | t].
fn morph_data(id: &str, m: [f64; 12]) -> Vec<u8> {
    let mut data = vec![0u8; 38];
    data.extend(id_string(id));
    data.extend([0u8; 5]);
    data.extend(m.iter().flat_map(|v| v.to_le_bytes()));
    data.extend([0u8; 8]);
    data
}

/// Morphs on the story "Hall" (4.5 m): A, a 2 × 1 × 1 box moved to x 10; B, the same body
/// turned 90° about z and moved to x 20; C, the block with a hole at x 30; D, an open body (one
/// square face) at x 40; E, a body that does not read; F, no placement (a matrix that is not a
/// rotation).
pub(in crate::loaders) fn morphs_file() -> Vec<u8> {
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let mut blocks = vec![
        block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0),
        block([0x21; 16], 0x84, &record(STORY_LEVEL, &4.5f64.to_le_bytes(), &link(other, STORY_ID)), 0),
    ];
    let square = body_data(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], &[vec![vec![0, 1, 2, 3]]]);
    let bodies = [box_body([2.0, 1.0, 1.0]), frame_body(), square, vec![0u8; 200]];
    for (k, body) in bodies.iter().enumerate() {
        blocks.push(block([0x60 + k as u8; 16], 0x84, &record(MORPH_BODY, body, &[0, 0, 0]), 0));
    }
    let moved = |x: f64| [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let turned = [0.0, -1.0, 0.0, 20.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let mut skewed = moved(50.0);
    skewed[1] = 0.5;
    let morphs = [("A", moved(10.0), 0), ("B", turned, 0), ("C", moved(30.0), 1), ("D", moved(40.0), 2), ("E", moved(45.0), 3), ("F", skewed, 0)];
    for (k, (name, m, body)) in morphs.into_iter().enumerate() {
        let items = [(0x12, ON_STORY, STORY_ID), (0x11, MORPH_BODY_LINK, [0x60 + body as u8; 16])];
        blocks.push(block([0x70 + k as u8; 16], 0x84, &record(MORPH, &morph_data(name, m), &links_of(&items)), 0));
    }
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    file
}

/// §8.16.3: face ranges that are not contiguous (overlapping, or adding up to many times the
/// references, or leaving a gap) make the body unreadable, quickly: each reference is visited
/// once at most.
#[test]
fn morph_face_ranges_may_not_overlap() {
    let start = web_time::Instant::now();
    // a box whose second face starts inside the first face's range
    let mut overlapping = box_body([1.0, 1.0, 1.0]);
    let faces_at = overlapping.len() - 16 - 6 * 40;
    overlapping[faces_at + 40 + 24..faces_at + 40 + 28].copy_from_slice(&0u32.to_le_bytes());
    assert!(morph_body(&box_body([1.0, 1.0, 1.0])).is_some() && morph_body(&overlapping).is_none());
    // a gap: the last face ends before the last reference
    let mut gap = box_body([1.0, 1.0, 1.0]);
    let last_at = gap.len() - 16 - 40 + 28;
    let last = u32::from_le_bytes(gap[last_at..last_at + 4].try_into().unwrap());
    gap[last_at..last_at + 4].copy_from_slice(&(last - 1).to_le_bytes());
    assert!(morph_body(&gap).is_none());
    // 10 000 faces, each claiming all 100 000 references: 1e9 steps if each were walked
    let np = 100_000u32;
    let nf = 10_000u32;
    let mut huge = 4u16.to_le_bytes().to_vec();
    huge.resize(156, 0);
    huge.extend(4u32.to_le_bytes());
    huge.extend([[0.0f64, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]].iter().flatten().flat_map(|v| v.to_le_bytes()));
    huge.extend(0u32.to_le_bytes());
    huge.extend(4u32.to_le_bytes());
    for k in 0..4u32 {
        huge.extend([0x40000, 0, k, (k + 1) % 4, 0, u32::MAX].iter().flat_map(|v| v.to_le_bytes()));
    }
    huge.extend(np.to_le_bytes());
    huge.extend((0..np).flat_map(|k| ((k % 5) as i32 % 5).to_le_bytes()));
    huge.extend(1u32.to_le_bytes());
    huge.extend([0.0f64, 0.0, 1.0].iter().flat_map(|v| v.to_le_bytes()));
    huge.extend(nf.to_le_bytes());
    for _ in 0..nf {
        huge.extend([2u32, 0, 0, 0, 0, 1, 0, np - 1, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
    }
    assert!(huge.len() <= MAX_ELEMENT_DATA, "{}", huge.len());
    assert!(morph_body(&huge).is_none());
    // in a project: the morph is skipped and counted
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(block([0x61; 16], 0x84, &record(MORPH_BODY, &huge, &[0, 0, 0]), 0));
    file.extend(block([0x62; 16], 0x84, &record(MORPH_BODY, &overlapping, &[0, 0, 0]), 0));
    for k in 0..2u8 {
        let m = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        file.extend(block([0x70 + k; 16], 0x84, &record(MORPH, &morph_data("M", m), &links_of(&[(0x11, MORPH_BODY_LINK, [0x61 + k; 16])])), 0));
    }
    file.extend(block([0x51; 16], 0x84, &record(SLAB, &polygon_data(), &[0, 0, 0]), 0));
    let (_, stats) = convert(read_bytes(&file).unwrap()).unwrap();
    assert_eq!((stats.morphs.len(), stats.morphs_no_body), (0, 2));
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// Stair data (§8.14): its ID string at 40; the width and H, then (29 bytes after the width)
/// the anchor: n, r, g, the distance of the walking line, the origin, the bottom offset and
/// the matrix.
fn stair_data(id: &str, (n, r, g): (u32, f64, f64), origin: [f64; 2], m: [f64; 9]) -> Vec<u8> {
    let mut data = vec![0u8; 38];
    data.extend(id_string(id));
    let width_at = data.len() + 10;
    data.resize(width_at, 0);
    data.extend([1.0, n as f64 * r].iter().flat_map(|v| v.to_le_bytes()));
    let a = width_at + 29;
    data.resize(a, 0);
    data.extend(n.to_le_bytes());
    data.extend([r, g].iter().flat_map(|v| v.to_le_bytes()));
    data.resize(a + 25, 0);
    data.extend([0.5, origin[0], origin[1], 0.0].iter().chain(&m).flat_map(|v| v.to_le_bytes()));
    data.extend([0u8; 12]);
    data
}

/// A stair scheme (§8.14): 9 bytes, the riser lines (318 bytes each), L1 and L2 (the same
/// treads, without nosing), then five empty lists.
fn scheme_data(risers: &[[f64; 4]], treads: &[Vec<[f64; 2]>]) -> Vec<u8> {
    let mut data = vec![0u8; 9];
    data.extend((risers.len() as u32).to_le_bytes());
    for line in risers {
        let start = data.len();
        data.extend([3, 0, 0x3D, 0]);
        data.extend(line.iter().flat_map(|v| v.to_le_bytes()));
        data.resize(start + 318, 0);
    }
    for _ in 0..2 {
        data.extend((treads.len() as u32).to_le_bytes());
        for tread in treads {
            let polygon = polygon_bytes(std::slice::from_ref(tread));
            data.extend([2, 1]);
            data.extend((3 + polygon.len() as u32 + 4).to_le_bytes());
            data.extend([1, 0x1F, 0]);
            data.extend(polygon);
            data.extend([0u8; 4]);
        }
    }
    data.extend([0u8; 20]);
    data
}

/// A railing segment cache (§8.15): from 9, the lines t 0 to 5 (the reference line, the lower
/// line and the upper one h above it, and their copies), each `u32 t · u32 2 · six f64`;
/// `upper` false leaves out lines 2 and 5.
fn segment_data(a: [f64; 3], b: [f64; 3], h: f64, upper: bool) -> Vec<u8> {
    let mut data = vec![0u8; 9];
    for t in 0u32..6 {
        let up = if t == 2 || t == 5 { h } else { 0.0 };
        if !upper && up > 0.0 {
            continue;
        }
        data.extend(t.to_le_bytes());
        data.extend(2u32.to_le_bytes());
        data.extend([a[0], a[1], a[2] + up, b[0], b[1], b[2] + up].iter().flat_map(|v| v.to_le_bytes()));
    }
    data.extend([0u8; 30]);
    data
}

/// Stairs and railings on the story "Hall" (4.5 m):
/// - S1: 4 risers of 0.2 and 4 treads of 1 × 0.3, a riser at the front of each tread, at
///   (10, 0), not turned;
/// - S2: the same mirrored (x turned to −x) at (20, 0);
/// - S3: 3 risers and 4 treads: it starts with a tread on the floor, at (30, 0);
/// - S4: a scheme with fewer riser lines than the stair has risers: skipped;
/// - R1: two segments, (0, 10, 4.5) → (2, 10, 4.5) → (2, 12, 5.0), 1 m high;
/// - R2: one segment without upper lines, and a bounding box: drawn as the box;
/// - R3: one segment without upper lines and no box: skipped.
pub(in crate::loaders) fn stairs_file() -> Vec<u8> {
    let mut story = vec![0u8; 10];
    story.extend(4u32.to_le_bytes());
    story.extend("Hall".encode_utf16().flat_map(u16::to_le_bytes));
    story.extend(2i16.to_le_bytes());
    let other = guid("ffeeddccbbaa99887766554433221100");
    let mut blocks = vec![
        block(STORY_ID, 0x84, &record(STORY, &story, &[0, 0, 0]), 0),
        block([0x21; 16], 0x84, &record(STORY_LEVEL, &4.5f64.to_le_bytes(), &link(other, STORY_ID)), 0),
    ];
    let g = 0.3;
    let treads: Vec<Vec<[f64; 2]>> = (0..4).map(|i| rectangle(0.0, i as f64 * g, 1.0, (i + 1) as f64 * g)).collect();
    let riser = |i: usize| [0.0, i as f64 * g, 1.0, i as f64 * g];
    let schemes = [
        scheme_data(&(0..4).map(riser).collect::<Vec<_>>(), &treads),
        scheme_data(&(1..4).map(riser).collect::<Vec<_>>(), &treads),
    ];
    for (k, scheme) in schemes.iter().enumerate() {
        blocks.push(block([0x80 + k as u8; 16], 0x84, &record(STAIR_SCHEME, scheme, &[0, 0, 0]), 0));
    }
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let mirrored = [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let stairs = [("S1", 4, 10.0, identity, 0), ("S2", 4, 20.0, mirrored, 0), ("S3", 3, 30.0, identity, 1), ("S4", 4, 40.0, identity, 1)];
    for (k, (id, n, x, m, scheme)) in stairs.into_iter().enumerate() {
        let data = stair_data(id, (n, 0.2, g), [x, 0.0], m);
        let items = [(0x12, ON_STORY, STORY_ID), (0x11, STAIR_SCHEME_LINK, [0x80 + scheme as u8; 16])];
        blocks.push(block([0x88 + k as u8; 16], 0x84, &record(STAIR, &data, &links_of(&items)), 0));
    }
    let caches = [
        segment_data([0.0, 10.0, 4.5], [2.0, 10.0, 4.5], 1.0, true),
        segment_data([2.0, 10.0, 4.5], [2.0, 12.0, 5.0], 1.0, true),
        segment_data([0.0, 20.0, 4.5], [2.0, 20.0, 4.5], 1.0, false),
        segment_data([0.0, 30.0, 4.5], [2.0, 30.0, 4.5], 1.0, false),
    ];
    for (k, cache) in caches.iter().enumerate() {
        blocks.push(block([0x90 + k as u8; 16], 0x84, &record(SEGMENT_CACHE, cache, &[0, 0, 0]), 0));
        blocks.push(block([0x98 + k as u8; 16], 0x84, &record(RAILING_SEGMENT, &[0; 8], &links_of(&[(0x11, SEGMENT_CACHE_LINK, [0x90 + k as u8; 16])])), 0));
    }
    let mut bbox = vec![2u8; 5];
    bbox.extend([0.0f64, 20.0, 2.0, 20.1, 4.5, 5.5].iter().flat_map(|v| v.to_le_bytes()));
    blocks.push(block([0xA0; 16], 0x84, &record(RAILING_CACHE, &bbox, &[0, 0, 0]), 0));
    for (k, (name, segments, cache)) in [("R1", vec![0u8, 1], false), ("R2", vec![2], true), ("R3", vec![3], false)].into_iter().enumerate() {
        let mut assoc = links_of(&[(0x12, ON_STORY, STORY_ID)]);
        assoc.pop();
        assoc.push(0x01);
        assoc.extend(RAILING_SEGMENTS);
        assoc.extend((segments.len() as u32).to_le_bytes());
        assoc.extend(segments.iter().flat_map(|&s| [0x98 + s; 16]));
        if cache {
            assoc.push(0x11);
            assoc.extend(RAILING_CACHE_LINK);
            assoc.extend([0xA0; 16]);
        }
        assoc.push(0);
        let mut data = vec![0u8; 38];
        data.extend(id_string(name));
        data.extend([0u8; 20]);
        blocks.push(block([0xB0 + k as u8; 16], 0x84, &record(RAILING, &data, &assoc), 0));
    }
    let mut file = b"ROF FDB ".to_vec();
    file.resize(32, 0);
    file.extend(blocks.concat());
    file
}

#[test]
fn draws_stairs_and_railings() {
    let (loaded, stats) = convert(read_bytes(&stairs_file()).expect("container")).expect("elements");
    assert_eq!((stats.stairs.len(), stats.stairs_skipped, stats.stairs_scheme, stats.stairs_floor_treads), (3, 1, 1, 1));
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
    let by = |name: &str| stats.stairs.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name}: {:?}", stats.stairs));
    // S1: starts with a riser: its first tread one riser up, its last at the top
    let s1 = by("S1");
    assert!(s1.starts_with_riser && near(s1.z, (4.5, 5.3)) && near(s1.tread_z, (4.7, 5.3)) && near(s1.x, (10.0, 11.0)) && near(s1.y, (0.0, 1.2)), "{s1:?}");
    // S2: mirrored: the scheme's x to −x
    let s2 = by("S2");
    assert!(s2.mirrored && near(s2.x, (19.0, 20.0)) && near(s2.tread_z, (4.7, 5.3)), "{s2:?}");
    // S3: starts with a tread on the floor (left out): the next one a riser up
    let s3 = by("S3");
    assert!(!s3.starts_with_riser && near(s3.z, (4.5, 5.1)) && near(s3.tread_z, (4.5, 5.1)), "{s3:?}");
    let stairs = loaded.layers.iter().find(|l| l.name == "Stairs").expect("stairs");
    assert_eq!(stairs.solid_indices().len(), stairs.indices.len());
    let (_, _, count) = stairs.elements[2];
    assert_eq!(count / 3, 3 * 12, "three blocks of 12 triangles");
    // the volume of S1: 4 blocks of 1 × 0.3 × 0.2
    let volume = |element: usize| {
        let (_, first, count) = stairs.elements[element];
        let p = |i: u32| glam::DVec3::from_array(std::array::from_fn(|k| stairs.positions[3 * i as usize + k] as f64));
        stairs.indices[first as usize..(first + count) as usize].chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0).sum::<f64>()
    };
    assert!((volume(0) - 0.24).abs() < 1e-4 && (volume(1) - 0.24).abs() < 1e-4, "{} {}", volume(0), volume(1));

    // railings: R1 from its two segments, R2 as its box, R3 skipped
    assert_eq!((stats.railings.len(), stats.railings_skipped, stats.railings_boxed, stats.railing_bad_segments), (2, 1, 1, 2));
    let r1 = stats.railings.iter().find(|r| r.name == "R1").unwrap();
    assert!(r1.segments == 2 && (r1.length - 4.0).abs() < 1e-9 && (r1.height - 1.0).abs() < 1e-9 && near(r1.z, (4.5, 6.0)), "{r1:?}");
    let r2 = stats.railings.iter().find(|r| r.name == "R2").unwrap();
    assert!(r2.boxed && near(r2.y, (20.0, 20.1)), "{r2:?}");
    let railings = loaded.layers.iter().find(|l| l.name == "Railings").expect("railings");
    assert_eq!(railings.solid_indices().len(), railings.indices.len());
    // the bands half transparent, the rails and posts not; R1: 2 bands, 2 rails and 3 posts
    let colors = railings.colors.as_ref().unwrap();
    assert_eq!(colors.len(), railings.vertex_count());
    assert!(colors.iter().any(|c| c[3] < 255) && colors.iter().any(|c| c[3] == 255));
    let (_, _, count) = railings.elements[0];
    assert_eq!(count / 3, 7 * 12);
    assert!(railings.props[0].1.contains("\"Height\":\"1000 mm\""));
}

#[test]
fn draws_morphs() {
    let records = read_bytes(&morphs_file()).expect("container");
    assert_eq!((records.morphs.len(), records.bodies.len(), records.bodies.values().filter(|b| b.is_some()).count()), (6, 4, 3));
    let (loaded, stats) = convert(records).expect("morphs");
    assert_eq!((stats.morphs.len(), stats.morphs_skipped, stats.morphs_no_body, stats.morphs_no_matrix, stats.morphs_open), (4, 2, 1, 1, 1));
    assert!(loaded.project.info.iter().any(|(k, v)| k == "Archicad morphs"
        && v == "4 read, 2 skipped (1 without a body that reads, 1 without a placement); 1 open"));
    let layer = &loaded.layers[0];
    assert_eq!((layer.name.as_str(), layer.elements.len()), ("Morphs", 4));
    let volume = |element: usize| {
        let (_, first, count) = layer.elements[element];
        let p = |i: u32| glam::DVec3::from_array(std::array::from_fn(|k| layer.positions[3 * i as usize + k] as f64));
        layer.indices[first as usize..(first + count) as usize].chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0).sum::<f64>()
    };
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
    let by = |name: &str| stats.morphs.iter().find(|m| m.name == name).unwrap_or_else(|| panic!("{name}: {:?}", stats.morphs));
    // A and B share one body: the same volume, B turned 90° about z; both on the story at 4.5
    let (a, b) = (by("A"), by("B"));
    assert!(near(a.x, (10.0, 12.0)) && near(a.y, (0.0, 1.0)) && near(a.z, (4.5, 5.5)), "{a:?}");
    assert!(near(b.x, (19.0, 20.0)) && near(b.y, (0.0, 2.0)) && near(b.z, (4.5, 5.5)), "{b:?}");
    assert!((volume(0) - 2.0).abs() < 1e-4 && (volume(1) - 2.0).abs() < 1e-4, "{} {}", volume(0), volume(1));
    // C: the faces with a hole leave it open through: 16 − 4
    assert!((volume(2) - 12.0).abs() < 1e-4 && by("C").faces == 10, "{}", volume(2));
    // D: open, drawn all the same
    assert!(by("D").open && layer.props[3].1.contains("\"Body\":\"open"));
    // the closed ones are closed and face out
    let (_, first, _) = layer.elements[3];
    assert_eq!(layer.solid_indices().len(), first as usize);
}

#[test]
fn draws_polygons_with_arcs() {
    let (loaded, stats) = convert(read_bytes(&arcs_file()).expect("container")).expect("slabs");
    assert_eq!((stats.slabs, stats.slabs_skipped), (2, 0));
    let segment = 0.5 * (std::f64::consts::FRAC_PI_2 - 1.0) * 2.0; // r² / 2 · (φ − sin φ), r = √2
    let (s1, s2) = (&stats.slab_list[0], &stats.slab_list[1]);
    // S1: the arc bulges out (positive: counter-clockwise, its middle left of the chord); drawn
    // as 8 segments, a little less than the arc
    assert!((s1.x.1 - (3.0 + 2f64.sqrt())).abs() < 1e-9 && s1.area < 8.0 + segment && (s1.area - 8.0 - segment).abs() < 0.02, "{s1:?}");
    // S2: one arc out, one in (negative: clockwise): the area of the rectangle
    assert!((s2.area - 8.0).abs() < 1e-9 && (s2.x.0 - 10.0).abs() < 1e-9 && (s2.x.1 - (13.0 + 2f64.sqrt())).abs() < 1e-9, "{s2:?}");
    let slabs = &loaded.layers[0];
    let inward = slabs.positions.chunks_exact(3).any(|p| (p[0] as f64 - (9.0 + 2f64.sqrt())).abs() < 1e-5 && (p[1] - 1.0).abs() < 1e-5);
    assert!(inward, "the left edge of S2 bulges in to 9 + √2");
    assert_eq!(slabs.solid_indices().len(), slabs.indices.len());
}

#[test]
fn draws_profile_beams_and_columns() {
    let (loaded, stats) = convert(read_bytes(&profiles_file()).expect("container")).expect("elements");
    assert_eq!((stats.beams.len(), stats.beams_skipped, stats.beams_profile, stats.profile_blocks), (4, 1, 1, 1));
    assert_eq!((stats.columns.len(), stats.profiles.len()), (1, 5));
    let by = |name: &str| stats.profiles.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name}: {:?}", stats.profiles));
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
    // BA: the arc bulges the top to 0.2 above the axis (4.5 + 0.5); px to the right of +x: −y
    let ba = by("BA");
    assert!(near(ba.x, (1.0, 5.0)) && near(ba.y, (-0.2, 0.0)) && near(ba.z, (5.0, 5.2)), "{ba:?}");
    let half_disc = std::f64::consts::PI * 0.01 / 2.0;
    assert!((ba.area - (0.02 + half_disc)).abs() < 2e-4 && ba.area < 0.02 + half_disc, "{ba:?}");
    // BM: mirrored, px to the left: +y
    assert!(near(by("BM").y, (5.0, 5.3)), "{:?}", by("BM"));
    // BS: sloped from 4.5 to 5.5, the section staying vertical
    let bs = by("BS");
    assert!(near(bs.z, (4.5, 5.6)), "{bs:?}");
    let beams = loaded.layers.iter().find(|l| l.name == "Beams").expect("beams");
    let (_, first, count) = beams.elements[2];
    let at_end: Vec<f32> = beams.indices[first as usize..(first + count) as usize]
        .iter()
        .map(|&i| &beams.positions[3 * i as usize..3 * i as usize + 3])
        .filter(|p| (p[0] - 5.0).abs() < 1e-5)
        .map(|p| p[2])
        .collect();
    assert!(at_end.iter().all(|z| (z - 5.5).abs() < 1e-5 || (z - 5.6).abs() < 1e-5) && !at_end.is_empty());
    // BB: fewer fills than K: the box of the header
    let bb = by("BB");
    assert!(bb.block && near(bb.y, (14.95, 15.05)) && near(bb.z, (5.0, 5.2)), "{bb:?}");
    // KP: the L around (20, 20), from the story up 2 m
    let kp = by("KP");
    assert!(!kp.beam && near(kp.x, (20.0, 20.3)) && near(kp.y, (20.0, 20.3)) && near(kp.z, (4.5, 6.5)) && (kp.area - 0.05).abs() < 1e-9, "{kp:?}");
    // closed bodies facing out
    let columns = loaded.layers.iter().find(|l| l.name == "Columns").expect("columns");
    assert_eq!(beams.solid_indices().len(), beams.indices.len());
    assert_eq!(columns.solid_indices().len(), columns.indices.len());
    assert!(beams.props[1].1.contains("\"Profile\":\"mirrored\"") && beams.props[3].1.contains("drawn as its bounding box"));
}

#[test]
fn reads_meshes_and_zones() {
    let (loaded, stats) = convert(read_bytes(&meshes_and_zones_file()).expect("container")).expect("elements");
    assert_eq!((stats.meshes.len(), stats.meshes_skipped, stats.meshes_without_cache, stats.mesh_bad_triangles), (2, 0, 1, 1));
    assert!(loaded.project.info.iter().any(|(k, v)| k == "Archicad meshes"
        && v == "2 read, 0 skipped; 1 from its outline, without cache; 1 cache triangles left out"));
    let terrain = loaded.layers.iter().find(|l| l.name == "Terrain").expect("terrain");
    assert!(!terrain.hidden);
    // every body closed and facing out
    assert_eq!(terrain.solid_indices().len(), terrain.indices.len());
    // M1: 4 triangles up, 4 down, 4 outer edges; its top at 4.5 + 0.2 + z, its bottom 1 below 4.7
    let hill = &stats.meshes[0];
    assert_eq!((hill.cached, hill.vertices, hill.triangles, hill.outer_edges), (true, 5, 4, 4));
    assert!((hill.top.0 - 4.7).abs() < 1e-9 && (hill.top.1 - 6.7).abs() < 1e-9 && (hill.bottom - 3.7).abs() < 1e-9, "{hill:?}");
    let (_, _, count) = terrain.elements[0];
    assert_eq!(count / 3, 4 + 4 + 4 * 2);
    // the volume: the 10 × 10 base 1 m deep, plus the pyramid of the cache over it
    let volume = |element: usize| {
        let (_, first, count) = terrain.elements[element];
        let p = |i: u32| glam::DVec3::from_array(std::array::from_fn(|k| terrain.positions[3 * i as usize + k] as f64));
        terrain.indices[first as usize..(first + count) as usize].chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0).sum::<f64>()
    };
    // the top over the base: the mean of z over each triangle, times its area (25 each)
    let top = 25.0 * ((0.0 + 0.0 + 2.0) + (0.0 + 1.0 + 2.0) + (1.0 + 1.0 + 2.0) + (1.0 + 0.0 + 2.0)) / 3.0;
    assert!((volume(0) - (100.0 + top)).abs() < 1e-3, "{}", volume(0));
    // M2: from its outline, each corner at its own height: two triangles up, two down, 4 sides
    let flat = &stats.meshes[1];
    assert_eq!((flat.cached, flat.vertices, flat.triangles, flat.outer_edges), (false, 4, 2, 4));
    assert!((flat.top.0 - 4.7).abs() < 1e-9 && (flat.top.1 - 5.7).abs() < 1e-9, "{flat:?}");
    assert!(terrain.props[1].1.contains("\"Surface\":\"from the outline (no cache)\"") && terrain.props[1].1.contains("\"Name\":\"Flat\""));

    // zones: Z1 with its hole and linked top, Z2 not linked, Z3 without a height
    assert_eq!((stats.zones.len(), stats.zones_skipped, stats.zones_no_height), (2, 1, 1));
    let zones = loaded.layers.iter().find(|l| l.name == "Zones").expect("zones");
    assert!(zones.hidden && zones.solid_indices().len() == zones.indices.len());
    assert_eq!(loaded.project.rooms.len(), 2);
    let room = &loaded.project.rooms[0];
    assert_eq!((room.number.as_str(), room.name.as_str(), room.level.as_deref()), ("01", "Hall room", Some("Hall")));
    assert!(room.extra.contains(&("Area".into(), "23.00 m² (computed)".into())));
    assert!(room.extra.contains(&("Height".into(), "2700 mm".into())));
    let (hall, store) = (&stats.zones[0], &stats.zones[1]);
    assert_eq!((hall.number.as_str(), hall.name.as_str(), hall.holes, hall.linked), ("01", "Hall room", 1, true));
    assert!((hall.z.0 - 4.5).abs() < 1e-9 && (hall.z.1 - 7.2).abs() < 1e-9 && (hall.area - 23.0).abs() < 1e-9, "{hall:?}");
    assert!(!store.linked && (store.z.0 - 4.6).abs() < 1e-9 && (store.z.1 - 6.7).abs() < 1e-9, "{store:?}");
    for want in ["\"Name\":\"01 Hall room\"", "\"Number\":\"01\"", "\"Area\":\"23.00 m² (computed)\"", "linked to the story above"] {
        assert!(zones.props[0].1.contains(want), "{want} in {}", zones.props[0].1);
    }
    // the hole stays open: 8 triangles per face around it, 8 sides
    let (_, _, count) = zones.elements[0];
    assert_eq!(count / 3, 2 * 8 + 8 * 2);
}

#[test]
fn draws_library_objects_as_boxes() {
    let records = read_bytes(&objects_file()).expect("container");
    // O6 has no story: a 2D symbol, not even counted
    assert_eq!(records.objects.len(), 6);
    let (loaded, stats) = convert(records).expect("objects");
    assert_eq!((stats.objects.len(), stats.objects_skipped, stats.objects_flat, stats.objects_ambiguous), (4, 2, 1, 1));
    assert!(loaded.project.info.iter().any(|(k, v)| k == "Archicad library objects"
        && v == "4 drawn as boxes (1 with an unknown height), 2 skipped (1 without a single place for their fields, 1 two-dimensional)"));
    let layer = &loaded.layers[0];
    assert_eq!((layer.name.as_str(), layer.hidden, layer.elements.len()), ("Objects", false, 4));
    assert_eq!(layer.solid_indices().len(), layer.indices.len());
    let by = |name: &str| stats.objects.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("{name}: {:?}", stats.objects));
    let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 1e-9 && (p.1 - q.1).abs() < 1e-9;
    // O1: A × B fits the cache: around its middle, not around the anchor at the corner
    let o = by("Table 26");
    assert!(o.shape == ObjectShape::Turned && near(o.x, (1.0, 3.0)) && near(o.y, (1.0, 2.0)) && near(o.z, (4.6, 5.4)), "{o:?}");
    // O2: the cache is larger than A × B: the cache
    let o = by("Sofa 26");
    assert!(o.shape == ObjectShape::Outline && near(o.x, (5.0, 7.0)) && near(o.y, (5.0, 6.5)) && near(o.z, (4.5, 5.2)), "{o:?}");
    // O3: no cache: 1 × 0.5 turned 90° around (10, 10); its parameter block comes first in the file
    let o = by("Lamp 26");
    assert!(o.shape == ObjectShape::Centred && near(o.x, (9.75, 10.25)) && near(o.y, (9.5, 10.5)) && near(o.z, (4.5, 5.4)), "{o:?}");
    // O4: no ZZYZX: 1 m high, and the properties say the height is unknown
    let o = by("Chair 26");
    assert!(!o.height_known && near(o.z, (4.5, 5.5)) && near(o.x, (11.75, 12.25)), "{o:?}");
    let props = &layer.props.iter().find(|p| p.1.contains("Chair 26")).unwrap().1;
    for want in ["\"Size\":\"500 × 500 × 1000 mm\"", "\"Height\":\"unknown (drawn 1000 mm high)\"", "\"level\":\"Hall\"", "\"category\":\"Object\""] {
        assert!(props.contains(want), "{want} in {props}");
    }
    assert!(layer.props.iter().find(|p| p.1.contains("Table 26")).unwrap().1.contains("\"Size\":\"2000 × 1000 × 800 mm\""));
}

#[test]
fn cuts_windows_and_doors_from_walls() {
    let (loaded, stats) = convert(read_bytes(&openings_file()).expect("container")).expect("walls");
    let doors = stats.openings.iter().filter(|o| o.door).count();
    assert_eq!((doors, stats.openings.len() - doors), (2, 3));
    // N4 has no width, the third target of W4 has no record; W4 is drawn all the same
    assert_eq!((stats.openings_skipped, stats.openings_unreadable, stats.openings_missing, stats.walls), (2, 1, 1, 4));
    assert!(loaded.project.info.iter().any(|(k, v)| k == "Archicad openings" && v == "2 doors and 3 windows cut, 2 skipped (1 without a record, 1 whose fields do not read)"));
    let walls = &loaded.layers[0];
    assert_eq!(walls.name, "Walls");
    // every wall stays one closed body facing out, without the volume of its openings
    assert_eq!(walls.solid_indices().len(), walls.indices.len());
    let full = 4.0 * 0.3 * 2.7;
    let cut = |width: f64, height: f64| width * 0.3 * height;
    for (k, want) in [full - cut(0.8, 2.1), full - cut(1.0, 1.2), full - cut(0.8, 2.1) - cut(1.0, 1.0), full - cut(0.7, 1.0)].into_iter().enumerate() {
        assert!((volume(walls, k) - want).abs() < 1e-4, "wall {k}: {} not {want}", volume(walls, k));
    }
    assert!(walls.props[2].1.contains("\"Openings\":\"2\""));
    // the openings: hidden, through the wall, the door from the floor, the window from its sill
    let openings = loaded.layers.iter().find(|l| l.name == "Openings").expect("openings");
    assert!(openings.hidden);
    assert_eq!(openings.elements.len(), 5);
    let z = |element: usize| {
        let (_, first, count) = openings.elements[element];
        openings.indices[first as usize..(first + count) as usize]
            .iter()
            .map(|&i| openings.positions[3 * i as usize + 2])
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
    };
    assert!((z(0).0 - 4.5).abs() < 1e-5 && (z(0).1 - 6.6).abs() < 1e-5, "{:?}", z(0));
    assert!((z(1).0 - 5.4).abs() < 1e-5 && (z(1).1 - 6.6).abs() < 1e-5, "{:?}", z(1));
    assert!((volume(openings, 1) - cut(1.0, 1.2)).abs() < 1e-4);
    let props = &openings.props[0].1;
    for want in ["\"Name\":\"D1\"", "\"Type\":\"Door\"", "\"Size\":\"800 × 2100 mm\"", "\"Sill\":\"0 mm\"", "\"Wall\":\"W1\"", "\"level\":\"Hall\""] {
        assert!(props.contains(want), "{want} in {props}");
    }
}

#[test]
fn reads_roofs() {
    let (loaded, stats) = convert(read_bytes(&roofs_file()).expect("container")).expect("roofs");
    // R7 has thickness 0: a helper body (§8.16.2), skipped and counted, not an error
    assert_eq!((stats.roofs.len(), stats.roofs_skipped, stats.roofs_no_polygon, stats.roofs_unreadable, stats.roofs_zero_thickness), (4, 3, 2, 0, 1));
    assert!(loaded.project.info.iter().any(|(k, v)| k == "Archicad roofs" && v == "4 read, 3 skipped (2 without a polygon, 1 with thickness 0 (helper bodies))"));
    let roofs = &loaded.layers[0];
    assert_eq!((roofs.name.as_str(), roofs.elements.len()), ("Roofs", 4));
    // every body is closed and faces out
    assert_eq!(roofs.solid_indices().len(), roofs.indices.len());
    let (tan, up) = (30f64.to_radians().tan(), 0.25 / 30f64.to_radians().cos());
    // the corners of an element: (x, y) -> (lowest, highest z)
    let corners = |element: usize| {
        let (_, first, count) = roofs.elements[element];
        let mut out: Vec<([f32; 2], f32, f32)> = Vec::new();
        for &i in &roofs.indices[first as usize..(first + count) as usize] {
            let p = &roofs.positions[3 * i as usize..3 * i as usize + 3];
            match out.iter_mut().find(|c| (c.0[0] - p[0]).abs() < 1e-5 && (c.0[1] - p[1]).abs() < 1e-5) {
                Some(c) => (c.1, c.2) = (c.1.min(p[2]), c.2.max(p[2])),
                None => out.push(([p[0], p[1]], p[2], p[2])),
            }
        }
        out
    };
    let z_at = |element: usize, x: f32, y: f32| corners(element).into_iter().find(|c| c.0 == [x, y]).map(|c| (c.1 as f64, c.2 as f64)).unwrap();
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5;
    // R1: the underside on the pivot line at 4.5 + 0.2, rising to the left (+y)
    assert!(near(z_at(0, 0.0, 0.0), (4.7, 4.7 + up)) && near(z_at(0, 4.0, 3.0), (4.7 + 3.0 * tan, 4.7 + 3.0 * tan + up)));
    // R2: the plane right of the line rises to the right (−y)
    assert!(near(z_at(1, 4.0, 0.0), (4.7, 4.7 + up)) && near(z_at(1, 0.0, -3.0), (4.7 + 3.0 * tan, 4.7 + 3.0 * tan + up)));
    // the top of R1 faces up and away from its rise
    let (_, first, _) = roofs.elements[0];
    let top = roofs.indices[first as usize..].chunks_exact(3).map(|t| &roofs.normals[3 * t[0] as usize..3 * t[0] as usize + 3]).find(|n| n[2] > 0.5).unwrap();
    let s = 30f32.to_radians().sin_cos();
    assert!((top[0]).abs() < 1e-5 && (top[1] + s.0).abs() < 1e-5 && (top[2] - s.1).abs() < 1e-5, "{top:?}");
    // R3: flat from 4.7 up 0.3
    assert!(corners(2).iter().all(|c| (c.1 - 4.7).abs() < 1e-5 && (c.2 - 5.0).abs() < 1e-5));
    // R4: the hole stays open: 8 triangles per face around it, 8 sides
    let (_, _, count) = roofs.elements[3];
    assert_eq!(count / 3, 2 * 8 + 8 * 2);
    assert!(roofs.props[3].1.contains("\"Pitch\":\"20.00°\"") && roofs.props[3].1.contains("\"Thickness\":\"200 mm\""));
    assert_eq!(stats.roofs[0].z, (4.7, 4.7 + 3.0 * tan + up));
}

#[test]
fn columns_keep_flags_separate_and_check_the_axis_cache() {
    let mut data = column_data("C", [1.0, 2.0], [1.0, 2.0], 0.0, [0.0, 4.0, 8.88e-16]);
    let q = data.len() - 95;
    data[q + 2] = 1;
    assert!(!column_fields(&data).unwrap().from_anchor);
    data.splice(0..98, [0u8; 180]);
    let q = data.len() - 95;
    assert!(column_fields(&data).is_none());
    data[q + 57] = 1;
    assert!(column_fields(&data).unwrap().from_anchor);
    let slope = 4.0_f64.atan2(3.0);
    data[q + 79..q + 87].copy_from_slice(&slope.to_le_bytes());
    assert!(column_fields(&data).is_none());
    let axis: Vec<_> = [1.0_f64, 2.0, 0.0, 4.0, 2.0, 4.0].into_iter().flat_map(f64::to_le_bytes).collect();
    data[..48].copy_from_slice(&axis);
    data[48..96].copy_from_slice(&axis);
    let f = column_fields(&data).unwrap();
    let ends = inclined_column(f.center, f.incline.unwrap(), 0.2, 5.0, 9.0);
    assert_eq!(ends[0][0], [1.25, 2.0, 5.0]);
    assert_eq!(ends[1][0], [4.25, 2.0, 9.0]);
    data[48] ^= 1;
    assert!(column_fields(&data).is_none());
}

#[test]
fn rotated_furniture_uses_named_dimensions_and_rejects_bad_parts() {
    let mut p = object_parameters(&parameters_data(&[("zZyZx", 0.66), ("GS_SEAT_HEIGHT", 0.4), ("CushThk", 0.07)]));
    assert_eq!(p["zzyzx"], 0.66);
    let outline = Prism { contours: vec![vec![[2., 2.], [2., 3.], [1., 3.], [1., 2.]]], z: (4., 4.66) };
    let parts = furniture("Armchair 01", &p, &outline).unwrap();
    assert_eq!(parts.len(), 5);
    assert_eq!(parts[1].contours[0][0], [2., 2.07]);
    assert_eq!(parts[1].z.1, 4.4);
    assert!(furniture("Other", &p, &outline).is_none());
    p.insert("cushthk", 1.0);
    assert!(furniture("Armchair 01", &p, &outline).is_none());
}

#[test]
fn reads_columns_and_beams() {
    let records = read_bytes(&columns_and_beams_file()).expect("container");
    assert_eq!((records.columns.len(), records.beams.len(), records.segments.len(), records.sections.len()), (2, 4, 5, 4));
    let (loaded, stats) = convert(records).expect("elements");
    assert_eq!((stats.columns.len(), stats.columns_skipped), (2, 0));
    // B3 has a profile section, B4 no segment
    assert_eq!((stats.beams.len(), stats.beams_skipped, stats.beams_profile, stats.beams_no_section), (2, 2, 1, 1));
    let names: Vec<&str> = loaded.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Columns", "Beams"]);
    let (columns, beams) = (&loaded.layers[0], &loaded.layers[1]);
    assert!(loaded.project.info.iter().any(|(k, v)| k == "Archicad beams" && v == "2 read, 2 skipped (1 with a profile section, 1 without a section)"));

    // K1: the rectangle turned 30° around its middle, not around the anchor; linked: 7.5 - 0.3
    let (corners, z) = element_shape(columns, 0);
    let (s, c) = std::f64::consts::FRAC_PI_6.sin_cos();
    for (a, b) in [(-0.2, -0.1), (0.2, -0.1), (0.2, 0.1), (-0.2, 0.1)] {
        let want = [3.0 + c * a - s * b, 3.0 + s * a + c * b];
        assert!(corners.iter().any(|p| (p[0] as f64 - want[0]).abs() < 1e-5 && (p[1] as f64 - want[1]).abs() < 1e-5), "{want:?} in {corners:?}");
    }
    assert_eq!((corners.len(), z), (4, (4.5, 7.2)));
    assert!(stats.columns[0].linked && !stats.columns[1].linked);
    assert!(columns.props[0].1.contains("\"Section\":\"400 × 200 mm\"") && columns.props[0].1.contains("linked to the story above"));
    // K2: a circle of radius 0.15 around (6, 3); not linked: 4.5 + 0.1 up 2 m
    let (points, z) = element_shape(columns, 1);
    assert!(points.len() >= 16 && points.iter().all(|p| ((p[0] - 6.0).hypot(p[1] - 3.0) - 0.15).abs() < 1e-5), "{points:?}");
    assert_eq!(z, (4.6, 6.6));
    assert!(columns.props[1].1.contains("\"Section\":\"⌀ 300 mm\"") && columns.props[1].1.contains("\"Top\":\"not linked\""));

    // B1: s = 0.1 to the left of its axis, 0.2 wide; its top from 4.5 + 0.5 to 4.5 + 1.0, 0.4 high
    let (corners, z) = element_shape(beams, 0);
    assert_eq!(beams.triangle_count(), 2 * 12);
    let ys: Vec<f32> = corners.iter().map(|p| p[1]).collect();
    assert!(ys.iter().all(|y| (y - 6.0).abs() < 1e-5 || (y - 6.2).abs() < 1e-5), "{ys:?}");
    assert_eq!(z, (4.6, 5.5));
    let end_z = |x: f32| {
        let (_, first, count) = beams.elements[0];
        beams.indices[first as usize..(first + count) as usize]
            .iter()
            .map(|&i| &beams.positions[3 * i as usize..3 * i as usize + 3])
            .filter(|p| (p[0] - x).abs() < 1e-5)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| (a.min(p[2]), b.max(p[2])))
    };
    assert_eq!((end_z(1.0), end_z(5.0)), ((4.6, 5.0), (5.1, 5.5)));
    assert_eq!(stats.beams[0].top, (5.0, 5.5));
    // B2: no axis with heights: horizontal at 4.5 + 0.8, centred on its axis
    let (corners, z) = element_shape(beams, 1);
    assert!(corners.iter().all(|p| (p[0] - 0.9).abs() < 1e-5 || (p[0] - 1.1).abs() < 1e-5), "{corners:?}");
    assert!((z.0 - 4.9).abs() < 1e-5 && (z.1 - 5.3).abs() < 1e-5, "{z:?}");
    // every face of the bodies points out: the cut fill takes them as closed
    assert!(!columns.solid_indices().is_empty() && beams.solid_indices().len() == beams.indices.len());
}

#[test]
fn wall_rectangle_sides_and_heights() {
    let wall = |side: i32| WallFields {
        id: "W1".into(),
        line: [0.0, 0.0, 4.0, 0.0],
        side,
        thickness: [0.3, 0.3],
        offset: 0.0,
        top_offset: 0.0,
        height: 2.7,
        bottom_offset: 0.0,
    };
    let y = |side| wall_rectangle(&wall(side)).unwrap().iter().map(|p| p[1]).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| (a.min(y), b.max(y)));
    assert_eq!(y(1), (0.0, 0.3));
    assert_eq!(y(3), (-0.3, 0.0));
    assert_eq!(y(2), (-0.15, 0.15));
    // linked: the level of the linked story plus A (B is out of date); not linked: B
    assert_eq!(wall_heights(&WallFields { top_offset: -0.5, ..wall(1) }, 0.0, Some(3.0)), (0.0, 2.5));
    assert_eq!(wall_heights(&wall(1), 6.0, None), (6.0, 8.7));
}
