//! The faces an isometric view sees, in tone, as an image that lies under its lines: a colour per
//! way a face looks (up, to the left, to the right), darker where other faces stand round it. It
//! is made in software, so a drawing made without a window has it too.

use crate::document::SectionView;
use crate::drawing::{scene, Shown};
use bim_projection::keyed;
use crate::model::Model;
use crate::raster::PlacedImage;
use glam::{DVec3, Vec3};
use serde_json::Value;

/// The longest side of the image (pixels) and how many a millimetre of paper has at most.
const LONGEST: f64 = 2400.0;
const PER_MM: f64 = 10.0;
/// How far round a point other faces darken it (metres).
const REACH: f32 = 1.6;

/// The colours of the faces: those that look up, to the left and to the right of the view.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tones {
    up: [f32; 3],
    left: [f32; 3],
    right: [f32; 3],
    /// How much darker a face gets that is wholly closed in (0 to 1).
    depth: f32,
}

impl Tones {
    /// What the view's `shade` says, `true` or its colours; `None`: the view has no tones.
    fn read(v: &Value) -> Option<Self> {
        if !(v.is_object() || v == true) {
            return None;
        }
        let one = |key: &str, or: [f32; 3]| serde_json::from_value::<[u8; 3]>(v[key].clone()).map_or(or, |c| c.map(f32::from));
        Some(Tones { up: one("up", [255.0; 3]), left: one("left", [183.0, 185.0, 163.0]), right: one("right", [169.0, 171.0, 149.0]), depth: v["depth"].as_f64().map_or(0.75, |d| d.clamp(0.0, 1.0) as f32) })
    }
}

/// Whether the view shows its faces in tone.
pub fn shaded(view: &SectionView) -> bool {
    view.is_isometric() && Tones::read(&view.presentation["shade"]).is_some()
}

/// The image of isometric view `view` at 1 to `scale`; `None` where it has no tones or sees
/// nothing.
pub fn image(model: &Model, shown: Shown, view: &SectionView, scale: f64) -> Option<PlacedImage> {
    let tones = Tones::read(&view.presentation["shade"]).filter(|_| view.is_isometric())?;
    let ([origin, u, v], f) = (view.frame().map(DVec3::from), DVec3::from(view.looks()));
    let seen = |p: [f32; 3]| {
        let p = DVec3::from(p.map(f64::from)) - origin;
        DVec3::new(p.dot(u), p.dot(v), p.dot(f)).as_vec3()
    };
    let triangles: Vec<[Vec3; 3]> = keyed(&scene(model), shown).map(|(_, _, t)| t.map(seen)).filter(|t| t.iter().all(|p| p.is_finite())).collect();
    let (lo, hi) = triangles.iter().flatten().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
    let size = (hi - lo).truncate().as_dvec2();
    if !(size.x > 1e-6 && size.y > 1e-6 && scale > 0.0) {
        return None;
    }
    // drawn at twice its size, so the edges of its faces come out smooth
    let per_metre = (PER_MM * 1000.0 / scale).min(LONGEST / size.max_element()) * 2.0;
    let (w, h) = (((size.x * per_metre).ceil() as usize).next_multiple_of(2).max(2), ((size.y * per_metre).ceil() as usize).next_multiple_of(2).max(2));
    let k = per_metre as f32;
    let mut depth = vec![f32::INFINITY; w * h];
    let mut face = vec![Vec3::ZERO; w * h];
    for t in &triangles {
        // rows run down from the top of the drawing
        let q = t.map(|p| Vec3::new((p.x - lo.x) * k, (hi.y - p.y) * k, p.z));
        let area = (q[1] - q[0]).truncate().perp_dot((q[2] - q[0]).truncate());
        if area.abs() < 1e-6 {
            continue;
        }
        let mut n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
        // the side that is seen
        if n.z > 0.0 {
            n = -n;
        }
        let (a, b) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
        for y in (a.y - 0.5).max(0.0) as usize..=((b.y + 0.5) as usize).min(h - 1) {
            for x in (a.x - 0.5).max(0.0) as usize..=((b.x + 0.5) as usize).min(w - 1) {
                let p = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let part = |i: usize| (q[(i + 1) % 3].truncate() - p).perp_dot(q[(i + 2) % 3].truncate() - p) / area;
                let (s0, s1, s2) = (part(0), part(1), part(2));
                if s0 < -1e-4 || s1 < -1e-4 || s2 < -1e-4 {
                    continue;
                }
                let z = s0 * q[0].z + s1 * q[1].z + s2 * q[2].z;
                if z < depth[y * w + x] {
                    depth[y * w + x] = z;
                    face[y * w + x] = n;
                }
            }
        }
    }
    // the way up as the view sees it: along v and towards who looks
    let up = Vec3::new(u.z as f32, v.z as f32, f.z as f32);
    let place = |x: usize, y: usize| Vec3::new((x as f32 + 0.5) / k, -(y as f32 + 0.5) / k, depth[y * w + x]);
    // how far a point is closed in: by what of its surroundings stands over its face
    let closed = |x: usize, y: usize| {
        let (at, n) = (place(x, y), face[y * w + x]);
        let (mut shut, mut all) = (0.0, 0.0);
        for ring in 1..=6 {
            for step in 0..12 {
                let (sin, cos) = ((step as f32 + 0.5 * (ring % 2) as f32) * std::f32::consts::TAU / 12.0).sin_cos();
                let far = REACH * k * ring as f32 / 6.0;
                let (sx, sy) = (x as f32 + cos * far, y as f32 + sin * far);
                all += 1.0;
                if sx < 0.0 || sy < 0.0 || sx >= w as f32 || sy >= h as f32 || depth[sy as usize * w + sx as usize].is_infinite() {
                    continue;
                }
                let to = place(sx as usize, sy as usize) - at;
                let long = to.length();
                shut += (to.dot(n) / long.max(1e-6) - 0.05).max(0.0) * (1.0 - long / (3.0 * REACH)).max(0.0);
            }
        }
        (shut / all * 2.0).min(1.0)
    };
    // worked out on every fourth pixel each way, and carried over from there on the same face
    let (cw, ch) = (w.div_ceil(4), h.div_ceil(4));
    let coarse: Vec<f32> = (0..cw * ch).map(|i| (i % cw * 4, i / cw * 4)).map(|(x, y)| if depth[y * w + x].is_finite() { closed(x, y) } else { -1.0 }).collect();
    let tone = |x: usize, y: usize| -> Option<Vec3> {
        let i = y * w + x;
        if depth[i].is_infinite() {
            return None;
        }
        let n = face[i];
        let base = Vec3::from(if n.dot(up) > 0.7 { tones.up } else if n.x < 0.0 { tones.left } else { tones.right });
        let (at, mut sum, mut weight) = (place(x, y), 0.0, 0.0);
        for (cx, cy) in [(x / 4, y / 4), (x / 4 + 1, y / 4), (x / 4, y / 4 + 1), (x / 4 + 1, y / 4 + 1)] {
            if cx >= cw || cy >= ch || coarse[cy * cw + cx] < 0.0 {
                continue;
            }
            let (px, py) = (cx * 4, cy * 4);
            if face[py * w + px].dot(n) > 0.99 && (place(px, py) - at).dot(n).abs() < 0.01 {
                let near = (1.0 - (px as f32 - x as f32).abs() / 4.0) * (1.0 - (py as f32 - y as f32).abs() / 4.0) + 1e-3;
                sum += coarse[cy * cw + cx] * near;
                weight += near;
            }
        }
        let shut = if weight > 0.0 { sum / weight } else { closed(x, y) };
        Some(base * (1.0 - tones.depth * shut))
    };
    let mut out = image::RgbaImage::new((w / 2) as u32, (h / 2) as u32);
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let (x, y) = (x as usize * 2, y as usize * 2);
        let on: Vec<Vec3> = [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().filter_map(|(i, j)| tone(x + i, y + j)).collect();
        if on.is_empty() {
            continue;
        }
        let mean = on.iter().sum::<Vec3>() / on.len() as f32;
        let byte = |c: f32| c.round().clamp(0.0, 255.0) as u8;
        *pixel = image::Rgba([byte(mean.x), byte(mean.y), byte(mean.z), (on.len() * 255 / 4) as u8]);
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    out.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    let (left, top) = (f64::from(lo.x), f64::from(hi.y));
    PlacedImage::new(bytes.into_inner(), [[left, top - h as f64 / per_metre], [left + w as f64 / per_metre, top]]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_has_tones_only_where_it_says_so() {
        assert_eq!(Tones::read(&Value::Null), None);
        assert_eq!(Tones::read(&serde_json::json!(false)), None);
        assert_eq!(Tones::read(&serde_json::json!(true)).unwrap().up, [255.0; 3]);
        assert_eq!(Tones::read(&serde_json::json!({"left": [1, 2, 3]})).unwrap().left, [1.0, 2.0, 3.0]);
    }
}
