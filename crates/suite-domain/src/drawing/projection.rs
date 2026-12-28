//! The drawings of the model: `bim-projection` asked for them, with what it takes of the model
//! ([`scene`]), and what more than its geometry decides (the hatch of a face by its material).

use crate::document::{CutPlane, SectionView};
use crate::model::{Bounds, Model};
use crate::section::SectionBox;
use bim_projection::{self as projection, Layer, Scene, SIDE};
use glam::Vec3;
use std::collections::HashMap;

pub use bim_projection::{chained, drawn, extent, join, view_axes, visible, Fill, Ink, Inked, Round, Segment, Shown, Signs, Stamp};

/// A drawing of the model, with the picture of its faces where the view asks for one.
pub type Cut = projection::Cut<crate::raster::PlacedImage>;

/// What a drawing takes of the model.
pub fn scene(model: &Model) -> Scene<'_> {
    fn layer(l: &crate::model::Layer) -> Layer<'_> {
        Layer { positions: &l.positions, indices: &l.indices, elements: &l.elements, points: l.points, ground: l.name.contains("Topograph") }
    }
    Scene {
        layers: model.layers.iter().map(layer).collect(),
        parts: &model.project.parts,
        bounds: (model.bounds.min, model.bounds.max),
        earth: model.project.earth.as_ref().map(|e| e.0),
    }
}

/// See [`projection::between`]; `of` gives the bounds of an element.
pub fn between(model: &Model, of: impl Fn(u64) -> Option<Bounds>, low: f32, high: f32) -> Vec<Vec<std::ops::Range<usize>>> {
    projection::between(&scene(model), |id| of(id).map(|b| [b.min[2], b.max[2]]), low, high)
}

/// See [`projection::plan_at`].
pub fn plan_at(model: &Model, shown: Shown, low: f32, high: f32) -> Cut {
    timed("a floor plan", || projection::plan_at(&scene(model), shown, low, high))
}

/// See [`projection::structural_at`].
pub fn structural_at(model: &Model, shown: Shown, low: f32, high: f32) -> Cut {
    timed("a structural plan", || projection::structural_at(&scene(model), shown, low, high))
}

/// See [`projection::ceiling_at`].
pub fn ceiling_at(model: &Model, shown: Shown, low: f32, high: f32) -> Cut {
    timed("a ceiling plan", || projection::ceiling_at(&scene(model), shown, low, high))
}

/// See [`projection::edges_between`].
pub fn edges_between(model: &Model, shown: Shown, low: f32, high: f32) -> Vec<Segment> {
    projection::edges_between(&scene(model), shown, low, high)
}

/// See [`projection::cut_at`].
pub fn cut_at(model: &Model, shown: Shown, z: f32) -> Cut {
    projection::cut_at(&scene(model), shown, z)
}

/// See [`projection::faces_at`].
pub fn faces_at(model: &Model, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3]) -> Vec<Fill> {
    projection::faces_at(&scene(model), shown, map)
}

/// A section's or elevation's drawing, in (u along the line `from` → `to`, v up): the cut where
/// the upright plane through the line meets what is shown, and the edges seen beyond it up to
/// `depth`, left out where something nearer covers them.
pub fn section_at(model: &Model, shown: Shown, from: [f64; 2], to: [f64; 2], depth: f64) -> Cut {
    cut_along(model, shown, CutPlane { from, to, depth, level: None })
}

/// A section's drawing along `plane`, upright or level (see [`CutPlane`]).
pub fn cut_along(model: &Model, shown: Shown, plane: CutPlane) -> Cut {
    timed("a section", || projection::beyond_plane(&scene(model), shown, move |p: [f32; 3]| plane.seen(p.map(f64::from)).map(|v| v as f32), plane.depth))
}

/// An isometric view's drawing in hidden lines (see [`SectionView::frame`] for its u and v), seen
/// from a corner and from above along the way to the left of `from` → `to`.
pub fn isometric_at(model: &Model, shown: Shown, view: &SectionView) -> Cut {
    timed("an isometric view", || projection::isometric_at(&scene(model), shown, view.frame(), view.looks()))
}

/// A 3D view's drawing in hidden lines, cut back to its section box (see [`projection::view_at`]).
pub fn view_at(model: &Model, shown: Shown, forward: [f32; 3], clip: Option<&SectionBox>) -> Cut {
    let scene = scene(model);
    let Some(clip) = clip else { return projection::view_at(&scene, shown, forward, None) };
    let (to_local, to_world) = (|p: Vec3| clip.to_local(p), |p: Vec3| clip.to_world(p));
    projection::view_at(&scene, shown, forward, Some(&projection::Clip { min: clip.min, max: clip.max, to_local: &to_local, to_world: &to_world }))
}

/// Makes a drawing, and says how long that took where the frame log is on.
fn timed(what: &'static str, make: impl FnOnce() -> Cut) -> Cut {
    let mut steps = crate::frame_log::steps(what);
    let cut = make();
    steps.done("made");
    cut
}

/// The most lines the hatches of the faces of one drawing take: a pattern over a whole town would
/// only turn it grey.
const MOST_FACE_LINES: usize = 200_000;
/// The width of those lines on paper (millimetres): the thinnest a drawing has.
const FACE_LINE: f32 = 0.13;
/// How far the lines of a face stand before it (metres), so the face does not cover them.
const BEFORE_FACE: f32 = 0.005;

/// The hatches of the faces an upright section or an elevation along `plane` sees at 1 : `scale`:
/// the joints of brickwork, the boards of a cladding, on every face beyond the cut whose material
/// has a hatch for it, left out where something nearer covers them. A drawing of what is only
/// faintly shown has none on it.
pub fn face_hatches(model: &Model, shown: Shown, plane: CutPlane, scale: f64) -> Vec<Inked> {
    let materials = &model.project.part_materials;
    let face = |k: usize| materials.get(k)?.face.as_ref().filter(|f| f.drawn_at(scale)).map(|f| &f.pattern);
    if plane.level.is_some() || !(0..materials.len()).any(|k| face(k).is_some()) {
        return Vec::new();
    }
    let map = move |p: [f32; 3]| plane.seen(p.map(f64::from)).map(|v| v as f32);
    let depth = plane.depth as f32;
    let by_name: HashMap<&str, usize> = materials.iter().enumerate().rev().map(|(k, m)| (m.name.as_str(), k)).collect();
    // an element of one material names it in its properties
    let mut of_element: HashMap<u64, Option<usize>> = HashMap::new();
    let mut named = |id: u64| *of_element.entry(id).or_insert_with(|| model.element_props(id).iter().find(|(k, _)| k == "Material").and_then(|(_, v)| by_name.get(v.as_str()).copied()));
    let scene = scene(model);
    let mut beyond = Vec::new();
    // the corners of the faces that take each hatch
    let mut taken: std::collections::BTreeMap<usize, Vec<f32>> = std::collections::BTreeMap::new();
    for (i, layer) in scene.layers.iter().enumerate().filter(|(i, l)| !l.points && shown.on(*i)) {
        let corner = |k: u32| layer.positions.get(k as usize * 3..k as usize * 3 + 3).map(|v| [v[0], v[1], v[2]]);
        for (k, t) in shown.faces(i, layer).filter(|(_, t)| !(shown.hidden)(i, t[0])) {
            let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2])) else { continue };
            let seen = [a, b, c].map(map);
            let (near, far) = (seen[0][2].min(seen[1][2]).min(seen[2][2]), seen[0][2].max(seen[1][2]).max(seen[2][2]));
            if far <= 0.0 || near >= depth {
                continue;
            }
            beyond.push(seen);
            // a face seen edge on would show its hatch as one line
            let (u, v) = (Vec3::from(seen[1]) - Vec3::from(seen[0]), Vec3::from(seen[2]) - Vec3::from(seen[0]));
            let n = u.cross(v);
            if n.z.abs() <= SIDE * n.length() || shown.faint.is_some_and(|faint| faint(i, t[0])) || shown.bare.is_some_and(|bare| bare(i, t[0])) {
                continue;
            }
            let of = scene.part_at(i, k).map(|part| part as usize).or_else(|| named(layer.element_at(k)?));
            if let Some(material) = of.filter(|k| face(*k).is_some()) {
                taken.entry(material).or_default().extend([a, b, c].into_iter().flatten());
            }
        }
    }
    let mut left = MOST_FACE_LINES;
    let mut out: Vec<Inked> = Vec::new();
    for (material, positions) in taken {
        let Some(pattern) = face(material) else { continue };
        let corners: Vec<u32> = (0..positions.len() as u32 / 3).collect();
        let (lines, _) = crate::surface_pattern::lines(&positions, &corners, pattern, left);
        left -= lines.len().min(left);
        // what lies before the cut is gone, and what lies too far is not looked at
        let edges: Vec<[[f32; 3]; 2]> = lines.into_iter().filter_map(|l| between_depths(l.map(map), 0.0, depth)).map(|l| l.map(|p| [p[0], p[1], p[2] - BEFORE_FACE])).collect();
        let lines = visible(&beyond, &edges);
        if !lines.is_empty() {
            out.push(Inked { ink: Ink { color: Some(pattern.line), width: Some(FACE_LINE) }, cut: false, lines });
        }
    }
    out
}

/// The parts of `lines` (u, v, depth) an upright section or an elevation along `plane` sees: what
/// is shown beyond the cut covers the rest.
pub fn seen_lines(model: &Model, shown: Shown, plane: CutPlane, lines: &[[[f32; 3]; 2]]) -> Vec<Segment> {
    let map = move |p: [f32; 3]| plane.seen(p.map(f64::from)).map(|v| v as f32);
    let depth = plane.depth as f32;
    let scene = scene(model);
    let mut beyond = Vec::new();
    for (i, layer) in scene.layers.iter().enumerate().filter(|(i, l)| !l.points && shown.on(*i)) {
        let corner = |k: u32| layer.positions.get(k as usize * 3..k as usize * 3 + 3).map(|v| map([v[0], v[1], v[2]]));
        for (_, t) in shown.faces(i, layer).filter(|(_, t)| !(shown.hidden)(i, t[0])) {
            let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2])) else { continue };
            if a[2].max(b[2]).max(c[2]) > 0.0 && a[2].min(b[2]).min(c[2]) < depth {
                beyond.push([a, b, c]);
            }
        }
    }
    visible(&beyond, lines)
}

/// The part of a line (u, v, depth) from depth `low` to `high`.
fn between_depths([a, b]: [[f32; 3]; 2], low: f32, high: f32) -> Option<[[f32; 3]; 2]> {
    let run = b[2] - a[2];
    let (mut from, mut to) = (0.0f32, 1.0f32);
    if run.abs() < 1e-9 {
        if a[2] < low || a[2] > high {
            return None;
        }
    } else {
        let (p, q) = ((low - a[2]) / run, (high - a[2]) / run);
        (from, to) = (p.min(q).max(0.0), p.max(q).min(1.0));
    }
    let at = |t: f32| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
    (from < to).then(|| [at(from), at(to)])
}

/// The application's own model through [`scene`]; the projection itself is tested in its crate.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Layer;
    use projection::EARTH;
    use std::path::PathBuf;

    /// A closed box from (0, 0, 0) to (4, 2, 3).
    fn box_layer(name: &str) -> Layer {
        let positions = vec![0.,0.,0., 4.,0.,0., 4.,2.,0., 0.,2.,0., 0.,0.,3., 4.,0.,3., 4.,2.,3., 0.,2.,3.];
        let indices = vec![0,2,1, 0,3,2, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        Layer { name: name.into(), positions, indices, ..Layer::default() }
    }

    /// A table 1 x 1 x 0.8 m at (5, 0), as a closed box with its own vertices per face.
    fn table() -> Layer {
        let (x0, x1, y0, y1, z0, z1) = (5.0, 6.0, 0.0, 1.0, 0.0, 0.8);
        let quads = [
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            [[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]],
            [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
        ];
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        for q in quads {
            let base = (positions.len() / 3) as u32;
            positions.extend(q.iter().flatten().copied());
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        Layer { name: "Table".into(), positions, indices, ..Layer::default() }
    }

    /// A box from `lo` to `hi`, its own vertices per face.
    fn block(name: &str, lo: [f32; 3], hi: [f32; 3]) -> Layer {
        let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
        let quads = [
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            [[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]],
            [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
        ];
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        for q in quads {
            let base = (positions.len() / 3) as u32;
            positions.extend(q.iter().flatten().copied());
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        Layer { name: name.into(), positions, indices, ..Layer::default() }
    }

    #[test]
    fn a_plan_shows_the_edges_below_its_cut() {
        let model = Model::new(PathBuf::from("room.obj"), "OBJ", vec![box_layer("Wall"), table()]);
        let plan = plan_at(&model, Shown::all(), -0.3, 1.2);
        // the wall is cut; the table under the cut shows its outline (top and bottom edges seen
        // from above), not the diagonals of its faces, not its vertical edges
        assert_eq!(plan.segments.len(), 8);
        let table: Vec<&Segment> = plan.below.iter().filter(|[a, b]| a[0] >= 5.0 && b[0] >= 5.0).collect();
        // its top's four edges; those of its foot lie right under them
        let length: f32 = table.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
        assert!((4.0 - 0.05..=8.0 + 1e-3).contains(&length), "{length}: {table:?}");
        assert_eq!(plan.extent, Some(([0.0, 0.0], [6.0, 2.0])));
        // above the table's top, the range shows nothing of it
        assert!(edges_between(&model, Shown::all(), 1.0, 1.2).iter().all(|[a, b]| a[0] < 5.0 && b[0] < 5.0));
    }

    #[test]
    fn the_terrain_a_section_cuts_has_earth_under_it() {
        // a terrain of two triangles at height 0.5, and a wall standing on it
        let terrain = Layer { name: "Topography".into(), positions: vec![0., 0., 0.5, 10., 0., 0.5, 10., 4., 0.5, 0., 4., 0.5], indices: vec![0, 1, 2, 0, 2, 3], ..Layer::default() };
        let model = Model::new(PathBuf::from("site.obj"), "OBJ", vec![terrain, block("Wall", [2.0, 1.0, 0.5], [3.0, 3.0, 3.0])]);
        let section = section_at(&model, Shown::all(), [0.0, 2.0], [10.0, 2.0], 20.0);
        let earth: Vec<&Fill> = section.fills.iter().filter(|f| f.layer == 0).collect();
        assert_eq!(earth.len(), 1, "the terrain is a surface: its cut closes no face, the earth under it is one");
        let points: Vec<[f32; 2]> = earth[0].loops.iter().flatten().copied().collect();
        let (low, high) = points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
        assert!((high - 0.5).abs() < 1e-4 && (low - (0.5 - EARTH)).abs() < 1e-4, "from the ground line down: {low} to {high}");
        let (left, right) = points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p[0]), hi.max(p[0])));
        assert!(left < 0.01 && right > 9.99, "under all of the cut line: {left} to {right}");
        // the wall keeps its own face; an elevation in front of the terrain cuts nothing of it
        assert!(section.fills.iter().any(|f| f.layer == 1));
        assert_eq!(section.fills.first().map(|f| f.layer), Some(0), "the earth is drawn first, behind the wall");
        assert!(section_at(&model, Shown::all(), [0.0, -1.0], [10.0, -1.0], 20.0).fills.is_empty());
    }

    #[test]
    fn a_section_cuts_along_its_line_and_hides_what_is_behind() {
        let layers = vec![
            block("Wall", [0.0, 0.0, 0.0], [4.0, 2.0, 3.0]),
            block("Behind", [1.0, 3.0, 1.0], [2.0, 3.5, 2.0]),
            block("Beside", [6.0, 0.0, 0.0], [7.0, 1.0, 1.0]),
        ];
        let model = Model::new(PathBuf::from("site.obj"), "OBJ", layers);
        // through the wall, looking north (+y): cut along y = 1, u = x + 1
        let section = section_at(&model, Shown::all(), [-1.0, 1.0], [9.0, 1.0], 20.0);
        let (lo, hi) = section.extent.unwrap();
        assert!(section.segments.iter().flatten().all(|p| (1.0..=8.0).contains(&p[0]) && (0.0..=3.0).contains(&p[1])));
        assert_eq!((lo, hi), ([1.0, 0.0], [8.0, 3.0]));
        // an elevation from the south: nothing cut; the box behind the wall hidden, the one
        // beside it seen
        let elevation = section_at(&model, Shown::all(), [-1.0, -1.0], [9.0, -1.0], 20.0);
        assert!(elevation.segments.is_empty());
        let hidden = |[a, b]: &&Segment| [a, b].iter().all(|p| (1.9..=3.1).contains(&p[0]) && (0.9..=2.1).contains(&p[1]));
        let behind: Vec<&Segment> = elevation.below.iter().filter(hidden).collect();
        assert!(behind.is_empty(), "{behind:?}");
        assert!(elevation.below.iter().any(|[a, b]| a[0] >= 7.0 && b[0] >= 7.0));
        // the wall's face, seen whole
        let wall: f32 = elevation.below.iter().filter(|[a, b]| a[0] <= 5.0 && b[0] <= 5.0).map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
        assert!(wall >= 14.0 - 0.2, "{wall}");
    }

    #[test]
    fn an_elevation_draws_the_hatch_of_the_faces_it_sees_from_its_scale_on() {
        use crate::hatching::{FacePattern, PartMaterial};
        use crate::surface_pattern::{PatternGrid, SurfacePattern};
        // a wall 4 m wide and 3 m high of a material with courses of 0.5 m, and a box of another
        // material before its left half
        let mut wall = block("IfcWall", [0.0, 2.0, 0.0], [4.0, 2.3, 3.0]);
        (wall.elements, wall.props) = (vec![(1, 0, 36)], vec![(1, r#"{"Name":"W","Material":"brickwork"}"#.into())]);
        let mut model = Model::new(PathBuf::from("house.ifcx"), "IFCX", vec![wall, block("Box", [0.0, 0.0, 0.0], [2.0, 1.0, 3.0])]);
        let courses = SurfacePattern { line: [10, 20, 30], grids: vec![PatternGrid { offset: 0.5, ..PatternGrid::default() }] };
        model.project.part_materials = vec![PartMaterial { name: "brickwork".into(), kind: bim_library::HatchKind::Brick, pattern: None, face: Some(FacePattern { pattern: courses, from: 50.0 }) }];
        let plane = |y: f64| crate::document::CutPlane { from: [-1.0, y], to: [9.0, y], depth: 20.0, level: None };
        let seen = |layers: &[bool], scale: f64, y: f64| face_hatches(&model, Shown::layers(layers), plane(y), scale);
        let length = |all: &[Inked]| all.iter().flat_map(|i| &i.lines).map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum::<f32>();
        // five courses over the wall alone; half of each where the box stands before it
        let alone = seen(&[true, false], 50.0, -1.0);
        assert!((length(&alone) - 20.0).abs() < 0.3, "{}", length(&alone));
        assert_eq!((alone.len(), alone[0].cut, alone[0].ink.color), (1, false, Some([10, 20, 30])));
        let behind = seen(&[true, true], 50.0, -1.0);
        assert!((length(&behind) - 10.0).abs() < 0.3 && behind[0].lines.iter().flatten().all(|p| p[0] >= 2.9), "{}", length(&behind));
        // a smaller drawing has none, and one that looks the other way sees no wall
        assert!(seen(&[true, false], 100.0, -1.0).is_empty() && seen(&[true, false], 50.0, 5.0).is_empty());
    }

    #[test]
    fn a_3d_view_draws_what_is_seen_and_a_section_box_cuts_it() {
        let model = Model::new(std::path::PathBuf::from("block.obj"), "OBJ", vec![block("Beton", [0.0, 0.0, 0.0], [4.0, 2.0, 3.0])]);
        let layers = [true];
        // from above the corner at (4, 2, 3), looking down at the block
        let forward = [-1.0, -2.0, -0.5];
        let (right, up, _) = view_axes(forward);
        let on = |p: [f32; 3]| [p[0] * right[0] + p[1] * right[1] + p[2] * right[2], p[0] * up[0] + p[1] * up[1] + p[2] * up[2]];
        let near = |q: [f32; 2], p: [f32; 3]| (q[0] - on(p)[0]).hypot(q[1] - on(p)[1]) < 1e-3;
        let whole = view_at(&model, Shown::layers(&layers), forward, None);
        // the three edges that meet at the far corner are hidden: nothing ends there
        assert!(!whole.below.is_empty());
        assert!(whole.below.iter().flatten().all(|q| !near(*q, [0.0, 0.0, 0.0])), "{:?}", whole.below);
        // the nearest corner shows, with its three edges
        assert!(whole.below.iter().flatten().filter(|q| near(**q, [4.0, 2.0, 3.0])).count() >= 3);
        // the drawing is as large as the block is seen: its outline's corners lie on its edge
        let (lo, hi) = whole.extent.unwrap();
        let corners: Vec<[f32; 2]> = (0..8).map(|k| on([if k & 1 == 0 { 0.0 } else { 4.0 }, if k & 2 == 0 { 0.0 } else { 2.0 }, if k & 4 == 0 { 0.0 } else { 3.0 }])).collect();
        let most = |axis: usize| corners.iter().map(|c| c[axis]).fold(f32::NEG_INFINITY, f32::max);
        assert!((hi[0] - most(0)).abs() < 1e-3 && (hi[1] - most(1)).abs() < 1e-3, "{lo:?} {hi:?}");
        // a section box that keeps the lower half: less high, and the cut's outline at 1.5 m
        let lower = crate::section::SectionBox { min: glam::Vec3::new(-1.0, -1.0, -1.0), max: glam::Vec3::new(5.0, 3.0, 1.5), turn: 0.0, pivot: glam::Vec3::ZERO };
        let half = view_at(&model, Shown::layers(&layers), forward, Some(&lower));
        assert!(half.extent.unwrap().1[1] < hi[1] - 0.5);
        assert!(half.below.iter().flatten().any(|q| near(*q, [4.0, 2.0, 1.5])), "{:?}", half.below);
        assert!(half.below.iter().flatten().all(|q| !near(*q, [4.0, 2.0, 3.0])));
    }
}
