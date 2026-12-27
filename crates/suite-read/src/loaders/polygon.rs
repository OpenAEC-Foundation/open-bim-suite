//! The triangles of a polygon with its corners in space, as the mesh formats store their faces.

use glam::DVec3;

/// The triangles of the polygon with the corners `p`, as places in `p`, each turned the way the
/// polygon is: a fan when it is convex, else cut into ears on its own plane (a fan from its first
/// corner would cover what lies outside a gable with a notch).
pub(super) fn triangles(p: &[DVec3]) -> Vec<[usize; 3]> {
    let n = p.len();
    let fan = || (1..n.saturating_sub(1)).map(|k| [0, k, k + 1]).collect();
    if n <= 3 {
        return fan();
    }
    // Newell's normal, from the first corner: exact enough far from the origin
    let at = |k: usize| p[k % n] - p[0];
    let Some(normal) = (0..n).fold(DVec3::ZERO, |sum, k| sum + at(k).cross(at(k + 1))).try_normalize() else { return fan() };
    // every triangle of the fan of a convex polygon turns the way the polygon does
    if (1..n - 1).all(|k| at(k).cross(at(k + 1)).dot(normal) >= 0.0) && (0..n).all(|k| (at(k + 1) - at(k)).cross(at(k + 2) - at(k + 1)).dot(normal) >= 0.0) {
        return fan();
    }
    let u = normal.any_orthonormal_vector();
    let v = normal.cross(u);
    let flat: Vec<[f64; 2]> = (0..n).map(|k| [at(k).dot(u), at(k).dot(v)]).collect();
    let cut = earcutr::earcut(flat.as_flattened(), &[], 2).unwrap_or_default();
    if cut.is_empty() {
        return fan();
    }
    cut.chunks_exact(3)
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|k| flat[k]);
            let turned = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) < 0.0;
            if turned { [t[0], t[2], t[1]] } else { [t[0], t[1], t[2]] }
        })
        .collect()
}

/// A region of a plane: the corners of its outlines and the triangles that fill it, turned
/// counter-clockwise. An outline within another is a hole in it, one within that is filled again.
pub(super) fn region(outlines: &[Vec<[f64; 2]>]) -> (Vec<[f64; 2]>, Vec<[u32; 3]>) {
    struct Outline { points: Vec<[f64; 2]>, area: f64, low: [f64; 2], high: [f64; 2] }
    let Some(from) = outlines.iter().flatten().find(|p| p[0].is_finite() && p[1].is_finite()).copied() else { return Default::default() };
    // measured from its first corner: exact enough far from the origin
    let mut parts: Vec<Outline> = outlines.iter().filter(|o| o.iter().flatten().all(|v| v.is_finite())).filter_map(|outline| {
        let mut points: Vec<[f64; 2]> = outline.iter().map(|p| [p[0] - from[0], p[1] - from[1]]).collect();
        points.dedup();
        while points.len() > 1 && points.first() == points.last() { points.pop(); }
        let turned: f64 = (0..points.len()).map(|k| (points[k], points[(k + 1) % points.len()])).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum();
        let of = |k: usize, pick: fn(f64, f64) -> f64, start: f64| points.iter().map(|p| p[k]).fold(start, pick);
        let (low, high) = ([0, 1].map(|k| of(k, f64::min, f64::INFINITY)), [0, 1].map(|k| of(k, f64::max, f64::NEG_INFINITY)));
        (points.len() > 2 && turned != 0.0).then(|| Outline { area: turned.abs(), low, high, points })
    }).collect();
    parts.sort_by(|a, b| b.area.total_cmp(&a.area));
    // an outline lies in a larger one when most of its corners do (one may lie on it)
    let within = |inner: &Outline, outer: &Outline| {
        (0..2).all(|k| inner.low[k] >= outer.low[k] && inner.high[k] <= outer.high[k]) && {
            let step = (inner.points.len() / 5).max(1);
            let seen: Vec<bool> = inner.points.iter().step_by(step).map(|p| {
                (0..outer.points.len()).map(|k| (outer.points[k], outer.points[(k + 1) % outer.points.len()]))
                    .filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1
            }).collect();
            2 * seen.iter().filter(|inside| **inside).count() > seen.len()
        }
    };
    let holders: Vec<Vec<usize>> = (0..parts.len()).map(|i| (0..i).filter(|&k| within(&parts[i], &parts[k])).collect()).collect();
    let (mut points, mut triangles) = (Vec::new(), Vec::new());
    for (i, outer) in parts.iter().enumerate().filter(|(i, _)| holders[*i].len() % 2 == 0) {
        let mut flat = outer.points.clone();
        let mut holes = Vec::new();
        for (k, hole) in parts.iter().enumerate().skip(i + 1) {
            if holders[k].len() == holders[i].len() + 1 && holders[k].contains(&i) {
                holes.push(flat.len());
                flat.extend(&hole.points);
            }
        }
        let first = points.len() as u32;
        for t in earcutr::earcut(flat.as_flattened(), &holes, 2).unwrap_or_default().chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|k| flat[k]);
            let turned = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if turned != 0.0 {
                triangles.push(if turned > 0.0 { [t[0], t[1], t[2]] } else { [t[0], t[2], t[1]] }.map(|k| first + k as u32));
            }
        }
        points.extend(flat.into_iter().map(|p| [p[0] + from[0], p[1] + from[1]]));
    }
    (points, triangles)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::loaders::{load_with, Progress, Source};

    fn load(name: &str, text: String) -> crate::model::Model {
        load_with(&Source::Bytes { name: name.into(), data: std::sync::Arc::new(text.into_bytes()) }, &Progress::default()).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    /// An L of 3 square metres, from a corner a fan would go wrong at, in every format that
    /// stores polygons.
    #[test]
    fn a_face_with_a_notch_has_its_own_area_in_every_format() {
        let corners = [[2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0], [0.0, 0.0], [2.0, 0.0]];
        let list = |scale: f64, end: &str, between: &str| corners.iter().map(|c| format!("{} {} 0{end}", c[0] * scale, c[1] * scale)).collect::<Vec<_>>().join(between);
        let fbx = crate::loaders::fbx::tests::ASCII
            .replace("0,0,0,100,0,0,100,0,-100,0,0,-100", &corners.map(|c| format!("{},0,{}", 100.0 * c[0], -100.0 * c[1])).join(","))
            .replace("0,1,2,-4", "0,1,2,3,4,-6");
        // (the model there stands in the file twice)
        for (name, text, area) in [
            ("l.obj", format!("{}\nf 1 2 3 4 5 6\n", corners.map(|c| format!("v {} {} 0", c[0], c[1])).join("\n")), 3.0),
            ("l.off", format!("OFF\n6 1 0\n{}\n6 0 1 2 3 4 5\n", list(1.0, "", "\n")), 3.0),
            ("l.wrl", format!("#VRML V2.0 utf8\nShape {{ geometry IndexedFaceSet {{ coord Coordinate {{ point [ {} ] }} coordIndex [ 0 1 2 3 4 5 -1 ] }} }}\n", list(1.0, "", ", ")), 3.0),
            ("l.dae", format!("<COLLADA><library_geometries><geometry id=\"g\"><mesh><source id=\"p\"><float_array id=\"f\" count=\"18\">{}</float_array></source><vertices id=\"v\"><input semantic=\"POSITION\" source=\"#p\"/></vertices><polylist count=\"1\"><input semantic=\"VERTEX\" source=\"#v\" offset=\"0\"/><vcount>6</vcount><p>0 1 2 3 4 5</p></polylist></mesh></geometry></library_geometries><library_visual_scenes><visual_scene id=\"s\"><node><instance_geometry url=\"#g\"/></node></visual_scene></library_visual_scenes><scene><instance_visual_scene url=\"#s\"/></scene></COLLADA>", list(1.0, "", " ")), 3.0),
            ("l.fbx", fbx, 6.0),
            ("l.usda", format!("#usda 1.0\n(\n    metersPerUnit = 0.001\n)\ndef Mesh \"L\"\n{{\n    int[] faceVertexCounts = [6]\n    int[] faceVertexIndices = [0, 1, 2, 3, 4, 5]\n    point3f[] points = [{}]\n}}\n", corners.map(|c| format!("({}, {}, 0)", 1000.0 * c[0], 1000.0 * c[1])).join(", ")), 3.0),
        ] {
            let model = load(name, text);
            let covered: f32 = model.layers.iter().flat_map(|l| {
                let at = |i: u32| glam::Vec3::from_slice(&l.positions[3 * i as usize..]);
                l.indices.chunks_exact(3).map(move |t| (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0])).length() / 2.0)
            }).sum();
            assert!((covered - area).abs() < 1e-3, "{name}: {covered} m2");
        }
    }

    /// Glass of half and of a quarter keeps its colour and lets that much through.
    #[test]
    fn a_see_through_material_stays_so_in_every_format() {
        use crate::loaders::{collada::tests::DAE, fbx::tests::ASCII, usd::tests::USDA};
        let dae = |inside: &str| DAE.replace("</diffuse>", &format!("</diffuse>{inside}"));
        let fbx = |property: &str, v: f64| ASCII.replace("\t\t\tP: \"DiffuseColor\"", &format!("\t\t\tP: \"{property}\", \"double\", \"Number\", \"\",{v}\n\t\t\tP: \"DiffuseColor\""));
        for (name, text, alpha) in [
            ("a.dae", dae("<transparent opaque=\"A_ONE\"><color>1 1 1 1</color></transparent><transparency><float>0.5</float></transparency>"), 128),
            ("rgb.dae", dae("<transparent opaque=\"RGB_ZERO\"><color>1 1 1 1</color></transparent><transparency><float>0.75</float></transparency>"), 64),
            // (written the other way round: not invisible)
            ("old.dae", dae("<transparent><color>0 0 0 1</color></transparent><transparency><float>0</float></transparency>"), 255),
            ("factor.fbx", fbx("TransparencyFactor", 0.5), 128),
            ("opacity.fbx", fbx("Opacity", 0.25), 64),
            ("none.fbx", fbx("TransparencyFactor", 1.0), 255),
            ("glass.usda", USDA.replace("color3f inputs:diffuseColor", "float inputs:opacity = 0.5\n                color3f inputs:diffuseColor"), 128),
            ("glass.urdf", "<robot name=\"r\"><link name=\"Red\"><visual><geometry><box size=\"1 1 1\"/></geometry><material name=\"m\"><color rgba=\"1 0 0 0.25\"/></material></visual></link></robot>".into(), 64),
        ] {
            let model = load(name, text);
            let red = model.layers.iter().find(|l| l.name == "Red").unwrap_or_else(|| panic!("{name}"));
            assert_eq!(red.color, [1.0, 0.0, 0.0], "{name}");
            match &red.colors {
                Some(colors) => assert!(colors.len() == red.positions.len() / 3 && colors.iter().all(|c| *c == [255, 0, 0, alpha]), "{name}: {:?}", colors[0]),
                None => assert_eq!(alpha, 255, "{name}"),
            }
        }
    }

    /// The area of the triangles, and of the sum of their turned areas (the same when they all
    /// turn one way).
    fn areas(p: &[DVec3]) -> (f64, f64) {
        let cross: Vec<DVec3> = triangles(p).iter().map(|t| (p[t[1]] - p[t[0]]).cross(p[t[2]] - p[t[0]]) / 2.0).collect();
        (cross.iter().map(|c| c.length()).sum(), cross.iter().sum::<DVec3>().length())
    }

    #[test]
    fn a_polygon_with_a_notch_is_covered_once() {
        // an L of 3, far from the origin, on a leaning plane, from each of its corners, both ways
        let corners = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
        let (u, v) = (DVec3::new(0.6, 0.0, 0.8), DVec3::Y);
        for first in 0..6 {
            let mut l: Vec<DVec3> = (0..6).map(|k| corners[(k + first) % 6]).map(|c| DVec3::new(155_000.0, 463_000.0, 0.0) + u * c[0] + v * c[1]).collect();
            for _ in 0..2 {
                let (covered, turned) = areas(&l);
                assert!((covered - 3.0).abs() < 1e-6 && (turned - 3.0).abs() < 1e-6, "{first}: {covered} {turned}");
                l.reverse();
            }
        }
        // a quad with one corner pushed inward
        let dart = [[0.0, 0.0], [4.0, 0.0], [1.0, 1.0], [0.0, 4.0]].map(|c| DVec3::new(c[0], c[1], 0.0));
        for first in 0..4 {
            let turned: Vec<DVec3> = (0..4).map(|k| dart[(k + first) % 4]).collect();
            assert!((areas(&turned).0 - 4.0).abs() < 1e-9);
        }
    }

    #[test]
    fn a_region_has_holes_and_what_lies_in_a_hole_is_filled_again() {
        let square = |from: f64, size: f64| vec![[155_000.0 + from, 463_000.0 + from], [155_000.0 + from + size, 463_000.0 + from], [155_000.0 + from + size, 463_000.0 + from + size], [155_000.0 + from, 463_000.0 + from + size]];
        // a square of 10 with a hole of 6 with an island of 2, whatever their order and turn, and
        // one of 1 beside it
        let mut turned = square(2.0, 6.0);
        turned.reverse();
        let (points, triangles) = region(&[square(4.0, 2.0), turned, square(20.0, 1.0), square(0.0, 10.0)]);
        let area: f64 = triangles.iter().map(|t| t.map(|k| points[k as usize])).map(|[a, b, c]| ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0).inspect(|a| assert!(*a > 0.0)).sum();
        assert!((area - (100.0 - 36.0 + 4.0 + 1.0)).abs() < 1e-6, "{area}");
        assert_eq!(region(&[vec![[0.0, 0.0], [1.0, 0.0]], vec![[f64::NAN, 0.0]; 3]]).1.len(), 0);
    }

    #[test]
    fn a_convex_polygon_is_a_fan_and_one_without_a_plane_does_not_fail() {
        let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|c| DVec3::new(c[0], c[1], 0.0));
        assert_eq!(triangles(&square), [[0, 1, 2], [0, 2, 3]]);
        assert_eq!(triangles(&[DVec3::ONE; 5]).len(), 3);
        assert_eq!(triangles(&[DVec3::NAN; 5]).len(), 3);
        assert!(triangles(&square[..2]).is_empty() && triangles(&[]).is_empty());
    }
}
