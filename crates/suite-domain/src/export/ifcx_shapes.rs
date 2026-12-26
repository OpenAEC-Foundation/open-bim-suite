//! Equal shapes of an IFCX file written once. What the Modeller makes repeats itself: the same
//! bar, stirrup, bolt, frame or column stands in a building hundreds of times, turned and moved.
//! Such a shape is a node of its own with the mesh, and each copy inherits it (`inherits`) and
//! says only where it stands (`usd::xformop`). An element that is a copy as a whole inherits the
//! shape itself; one with copies in it has them as its children, beside the mesh of the rest.
//!
//! Two bodies are equal when their triangles run over their points in the same order and a
//! rotation and a move bring the points of the one on those of the other within [`SAME`]. The
//! points of a modelled element are written to [`GRID`]: its definition, which the viewer reads
//! it back from, stays exact.

use super::ifcx::{Form, MeshData, Meshes};
use crate::document::uuid;
use glam::{DMat3, DVec3};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// How far the points of equal shapes may lie apart (metres).
const SAME: f64 = 1e-4;
/// What the points are rounded to (metres).
const GRID: f64 = 1e-4;
/// About what a copy takes in the file as a child of its element, as an element that is one
/// itself, a point of a mesh and a corner of its triangles (bytes).
const COPY: usize = 290;
const WHOLE: usize = 150;
const POINT: usize = 22;
const CORNER: usize = 3;

#[derive(Clone)]
struct Body {
    points: Vec<DVec3>,
    faces: Vec<u32>,
    colours: Vec<[u8; 4]>,
}

impl Body {
    fn bytes(&self) -> usize {
        self.points.len() * POINT + self.faces.len() * CORNER
    }

    /// The closed bodies it is made of, one after the other: one ends where every edge so far
    /// has its other side, or, for one that does not close, where nothing after it uses any of
    /// its points: one open body does not take the closed ones behind it with it.
    fn split(&self) -> Vec<Body> {
        // the last triangle each point is used in, and the last of all points so far
        let mut last = vec![0; self.points.len()];
        for (t, tri) in self.faces.chunks_exact(3).enumerate() {
            tri.iter().for_each(|k| last[*k as usize] = t);
        }
        let mut reach = 0;
        let mut open: HashMap<(u32, u32), u32> = HashMap::new();
        let mut out = Vec::new();
        let mut start = 0;
        for (t, tri) in self.faces.chunks_exact(3).enumerate() {
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                reach = reach.max(last[a as usize]);
                match open.get_mut(&(b, a)) {
                    Some(1) => drop(open.remove(&(b, a))),
                    Some(n) => *n -= 1,
                    None => *open.entry((a, b)).or_default() += 1,
                }
            }
            if open.is_empty() || reach == t {
                open.clear();
                out.push(self.part(&self.faces[start..t * 3 + 3]));
                start = t * 3 + 3;
            }
        }
        if start < self.faces.len() {
            out.push(self.part(&self.faces[start..]));
        }
        out
    }

    fn part(&self, faces: &[u32]) -> Body {
        let mut out = Body { points: Vec::new(), faces: Vec::with_capacity(faces.len()), colours: Vec::new() };
        let mut number: HashMap<u32, u32> = HashMap::new();
        for &k in faces {
            let n = *number.entry(k).or_insert_with(|| {
                out.points.push(self.points[k as usize]);
                out.colours.extend(self.colours.get(k as usize));
                out.points.len() as u32 - 1
            });
            out.faces.push(n);
        }
        out
    }

    fn add(&mut self, other: &Body) {
        let from = self.points.len() as u32;
        self.points.extend(&other.points);
        self.colours.extend(&other.colours);
        self.faces.extend(other.faces.iter().map(|k| k + from));
    }

    /// The colour it has all over, where it has colours of its own.
    fn colour(&self) -> Option<[u8; 4]> {
        let first = *self.colours.first()?;
        self.colours.iter().all(|c| *c == first).then_some(first)
    }
}

/// Where a copy stands: it is turned, then moved.
#[derive(Clone, Copy)]
struct Place {
    turn: DMat3,
    at: DVec3,
}

impl Place {
    /// As IFCX has it: rows, the move in the last one.
    fn value(&self) -> Value {
        let number = |v: f64, to: f64| {
            let v = (v / to).round() * to;
            let v = (v * 1e9).round() / 1e9;
            if v.fract() == 0.0 { json!(v as i64) } else { json!(v) }
        };
        let row = |v: DVec3, to: f64, last: i64| json!([number(v.x, to), number(v.y, to), number(v.z, to), last]);
        json!({"transform": [row(self.turn.x_axis, 1e-7, 0), row(self.turn.y_axis, 1e-7, 0), row(self.turn.z_axis, 1e-7, 0), row(self.at, 1e-5, 1)]})
    }
}

/// A shape: its body about its first point, and the two points that say how a copy is turned.
struct Kind {
    body: Body,
    along: usize,
    aside: usize,
    frame: DMat3,
    count: usize,
}

/// The axes of three points: from the first to the second, and the third beside that.
fn frame(o: DVec3, along: DVec3, aside: DVec3) -> Option<DMat3> {
    let x = (along - o).try_normalize()?;
    let z = x.cross(aside - o).try_normalize()?;
    Some(DMat3::from_cols(x, z.cross(x), z))
}

impl Kind {
    fn new(mut body: Body) -> Option<Kind> {
        let o = *body.points.first()?;
        let farthest = |far: &dyn Fn(DVec3) -> f64| (0..body.points.len()).map(|k| (k, far(body.points[k]))).fold((0, 0.0), |a, b| if b.1 > a.1 + SAME { b } else { a });
        let (along, length) = farthest(&|p| p.distance(o));
        let way = (body.points[along] - o).try_normalize()?;
        let (aside, wide) = farthest(&|p| (p - o).cross(way).length());
        if length < 1e-3 || wide < 1e-3 {
            return None;
        }
        let frame = frame(o, body.points[along], body.points[aside])?;
        body.points.iter_mut().for_each(|p| *p -= o);
        Some(Kind { body, along, aside, frame, count: 1 })
    }

    /// Where `body`, with the same triangles, stands as a copy of it.
    fn place(&self, body: &Body) -> Option<Place> {
        let (o, a, b) = (body.points[0], body.points[self.along], body.points[self.aside]);
        let own = &self.body.points;
        if (a.distance(o) - own[self.along].length()).abs() > SAME || (b.distance(o) - own[self.aside].length()).abs() > SAME {
            return None;
        }
        let mut turn = frame(o, a, b)? * self.frame.transpose();
        // one that is only moved has round numbers
        for v in [&mut turn.x_axis, &mut turn.y_axis, &mut turn.z_axis] {
            *v = DVec3::from_array(v.to_array().map(|n| if (n - n.round()).abs() < 2e-6 { n.round() } else { n }));
        }
        own.iter().zip(&body.points).all(|(p, q)| (turn * *p + o).distance_squared(*q) <= SAME * SAME).then_some(Place { turn, at: o })
    }
}

/// The shapes found so far, by their triangles and colours and by how far they reach from their
/// first point: walls that differ in length alone have the same triangles, all of a building.
#[derive(Default)]
struct Kinds {
    all: Vec<Kind>,
    by: HashMap<(u64, i64), Vec<usize>>,
}

impl Kinds {
    /// The shape `body` is a copy of, and where it stands; it is a new one when it is like none.
    fn find(&mut self, body: &Body) -> Option<(usize, Place)> {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (body.points.len(), &body.faces, &body.colours).hash(&mut hash);
        let hash = hash.finish();
        // (a copy reaches as far to within [`SAME`]: it is in the same step or the one beside it)
        let first = *body.points.first()?;
        let reach = body.points.iter().map(|p| p.distance_squared(first)).fold(0.0, f64::max).sqrt();
        let step = (reach / (SAME * 4.0)).floor() as i64;
        let mut like: Vec<usize> = (step - 1..=step + 1).filter_map(|s| self.by.get(&(hash, s))).flatten().copied().collect();
        like.sort_unstable();
        for k in like {
            let kind = &mut self.all[k];
            if kind.body.faces != body.faces || kind.body.colours != body.colours {
                continue;
            }
            if let Some(place) = kind.place(body) {
                kind.count += 1;
                return Some((k, place));
            }
        }
        let kind = Kind::new(body.clone())?;
        self.by.entry((hash, step)).or_default().push(self.all.len());
        self.all.push(kind);
        Some((self.all.len() - 1, Place { turn: DMat3::IDENTITY, at: body.points[0] }))
    }
}

/// The meshes of the modelled elements of a file, by the node they belong to.
#[derive(Default)]
pub(super) struct Shapes {
    own: Vec<(usize, Body)>,
}

/// The path of a shape: made of what it is, so that files that hold the same one agree.
fn path_of(body: &Body) -> String {
    // (its points to a tenth of a millimetre)
    let mut text = String::with_capacity(body.bytes());
    for p in &body.points {
        for v in p.to_array() {
            text += &format!("{},", (v / GRID).round() as i64);
        }
    }
    text += &format!("{:?}{:?}", body.faces, body.colours);
    uuid(&format!("shape/{text}"))
}

fn merge(node: &mut Value, group: &str, key: &str, value: Value) {
    let Some(node) = node.as_object_mut() else { return };
    let of = node.entry(group).or_insert_with(|| Value::Object(Map::new()));
    if let Some(of) = of.as_object_mut() {
        of.insert(key.into(), value);
    }
}

/// Gives `node` the colour a body has all over.
fn paint(node: &mut Value, colour: [u8; 4]) {
    let c = colour.map(|v| (f64::from(v) / 255.0 * 1e4).round() / 1e4);
    merge(node, "attributes", "bsi::ifc::presentation::diffuseColor", json!([c[0], c[1], c[2]]));
    if colour[3] < 255 {
        merge(node, "attributes", "bsi::ifc::presentation::opacity", json!(c[3]));
    }
}

/// `body` as the mesh of a node, its points to [`GRID`].
fn mesh(body: Body, meshes: &mut Meshes) -> Value {
    let points = body.points.iter().map(|p| p.to_array().map(|v| ((v / GRID).round() * GRID) as f32 + 0.0)).collect();
    let colours = if body.colours.windows(2).all(|w| w[0] == w[1]) { Vec::new() } else { body.colours };
    meshes.keep_mesh(MeshData { form: Form::Mesh, points, indices: body.faces, colours })
}

impl Shapes {
    /// Keeps the mesh of the node at `node` in the file's data.
    pub(super) fn keep(&mut self, node: usize, points: Vec<[f32; 3]>, faces: Vec<u32>, colours: Vec<[u8; 4]>) {
        self.own.push((node, Body { points: points.into_iter().map(|p| p.map(f64::from).into()).collect(), faces, colours }));
    }

    /// Writes the meshes kept into `data`: the equal ones once, with a place for each copy.
    pub(super) fn write(self, data: &mut Vec<Value>, meshes: &mut Meshes) {
        // the elements that are a copy of another as a whole
        let mut wholes = Kinds::default();
        let found: Vec<_> = self.own.iter().map(|(_, body)| wholes.find(body)).collect();
        let mut rest: Vec<(usize, Body, Option<DVec3>)> = Vec::new();
        let mut shapes: HashMap<usize, String> = HashMap::new();
        for ((node, body), found) in self.own.into_iter().zip(found) {
            let copy = found.filter(|(k, _)| wholes.all[*k].count > 1 && body.bytes() > WHOLE);
            let Some((k, place)) = copy else {
                let origin = body.points.first().map(|p| (*p * 1e3).round() / 1e3);
                rest.push((node, body, origin));
                continue;
            };
            let path = shapes.entry(k).or_insert_with(|| {
                let body = wholes.all[k].body.clone();
                let path = path_of(&body);
                // (a shape in two orders of its points has one path twice: the one written last
                // is as good as the other)
                data.push(json!({"path": path, "attributes": {}}));
                rest.push((data.len() - 1, body, None));
                path
            });
            merge(&mut data[node], "inherits", "shape", json!(path));
            merge(&mut data[node], "attributes", "usd::xformop", place.value());
        }
        // and the equal bodies in what is left
        let mut parts = Kinds::default();
        let split: Vec<Vec<(Body, Option<(usize, Place)>)>> = rest
            .iter()
            .map(|(_, body, origin)| {
                let bodies = body.split();
                let alone = bodies.len() == 1;
                bodies
                    .into_iter()
                    .map(|mut b| {
                        b.points.iter_mut().for_each(|p| *p -= origin.unwrap_or_default());
                        let found = if alone || b.bytes() <= COPY { None } else { parts.find(&b) };
                        (b, found)
                    })
                    .collect()
            })
            .collect();
        let mut shapes: HashMap<usize, String> = HashMap::new();
        for ((node, whole, origin), bodies) in rest.into_iter().zip(split) {
            let mut left = Body { points: Vec::new(), faces: Vec::new(), colours: Vec::new() };
            let mut number = 0;
            for (body, found) in bodies {
                let copy = found.filter(|(k, _)| {
                    let n = parts.all[*k].count;
                    n * body.bytes() > body.bytes() + n * COPY
                });
                let Some((k, place)) = copy else {
                    left.add(&body);
                    continue;
                };
                let path = shapes.entry(k).or_insert_with(|| {
                    let body = parts.all[k].body.clone();
                    let path = path_of(&body);
                    let mut shape = json!({"path": path, "attributes": {}});
                    if let Some(colour) = body.colour() {
                        paint(&mut shape, colour);
                    }
                    merge(&mut shape, "attributes", "usd::usdgeom::mesh", mesh(body, meshes));
                    data.push(shape);
                    path
                });
                number += 1;
                let own = uuid(&format!("{}/part/{number}", data[node]["path"].as_str().unwrap_or_default()));
                data.push(json!({"path": own, "inherits": {"shape": path}, "attributes": {"usd::xformop": place.value()}}));
                merge(&mut data[node], "children", &format!("Part {number}"), json!(own));
            }
            if let Some(at) = origin.filter(|at| *at != DVec3::ZERO) {
                merge(&mut data[node], "attributes", "usd::xformop", Place { turn: DMat3::IDENTITY, at }.value());
            }
            if !left.faces.is_empty() {
                // (a body of one colour in an element of several keeps it in a node of its own)
                match left.colour().filter(|_| whole.colour().is_none()) {
                    Some(colour) => {
                        let own = uuid(&format!("{}/part/rest", data[node]["path"].as_str().unwrap_or_default()));
                        let mut rest = json!({"path": own, "attributes": {}});
                        paint(&mut rest, colour);
                        merge(&mut rest, "attributes", "usd::usdgeom::mesh", mesh(left, meshes));
                        data.push(rest);
                        merge(&mut data[node], "children", "Rest", json!(own));
                    }
                    None => merge(&mut data[node], "attributes", "usd::usdgeom::mesh", mesh(left, meshes)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rod with `sides` sides from `a` along `way`, `long` long: a closed body.
    fn rod(a: DVec3, turn: DMat3, sides: u32, long: f64) -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut points: Vec<DVec3> = Vec::new();
        for x in [0.0, long] {
            points.extend((0..sides).map(|k| {
                let (s, c) = (f64::from(k) * std::f64::consts::TAU / f64::from(sides)).sin_cos();
                DVec3::new(x, 0.01 * c, 0.01 * s)
            }));
        }
        let mut faces = Vec::new();
        for k in 1..sides - 1 {
            faces.extend([0, k + 1, k, sides, sides + k, sides + k + 1]);
        }
        for k in 0..sides {
            let n = (k + 1) % sides;
            faces.extend([k, n, n + sides, k, n + sides, k + sides]);
        }
        (points.into_iter().map(|p| (turn * p + a).to_array().map(|v| v as f32)).collect(), faces)
    }

    fn cage(rods: &[(Vec<[f32; 3]>, Vec<u32>)]) -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut out = (Vec::new(), Vec::new());
        for (points, faces) in rods {
            let from = out.0.len() as u32;
            out.0.extend_from_slice(points);
            out.1.extend(faces.iter().map(|k| k + from));
        }
        out
    }

    /// The points of the node at `path` in the project, with those of what it inherits and holds.
    fn points(data: &[Value], node: &Value, parent: glam::DMat4, out: &mut Vec<DVec3>) {
        let at = |path: &Value| data.iter().find(|n| n["path"] == *path).unwrap();
        let place = node["attributes"].get("usd::xformop").map_or(glam::DMat4::IDENTITY, |x| {
            let m: Vec<f64> = x["transform"].as_array().unwrap().iter().flat_map(|r| r.as_array().unwrap()).map(|v| v.as_f64().unwrap()).collect();
            glam::DMat4::from_cols_slice(&m)
        });
        let world = parent * place;
        let mut from = vec![node];
        from.extend(node.get("inherits").map(|i| at(&i["shape"])));
        for n in from {
            for p in n["attributes"]["usd::usdgeom::mesh"]["points"].as_array().into_iter().flatten() {
                let p: Vec<f64> = p.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
                out.push(world.transform_point3(DVec3::new(p[0], p[1], p[2])));
            }
            for child in n.get("children").and_then(Value::as_object).into_iter().flat_map(|c| c.values()) {
                points(data, at(child), world, out);
            }
        }
    }

    #[test]
    fn equal_shapes_are_written_once_and_every_copy_stands_where_it_stood() {
        let turned = |z: f64| DMat3::from_rotation_z(z);
        let up = DMat3::from_rotation_y(-1.2) * turned(0.4);
        // two equal cages, one turned, each of three equal rods and one of its own; and an odd one
        let one = |at: DVec3, turn: DMat3, last: f64| {
            let put = |p: DVec3| turn * p + at;
            cage(&[rod(put(DVec3::ZERO), turn, 24, 2.0), rod(put(DVec3::new(0.0, 0.3, 0.0)), turn, 24, 2.0), rod(put(DVec3::new(0.1, 0.1, 0.2)), turn * up, 24, 2.0), rod(put(DVec3::new(0.0, 0.0, 0.4)), turn, 24, last)])
        };
        let made = [one(DVec3::new(12.0, 30.0, 0.5), DMat3::IDENTITY, 1.0), one(DVec3::new(-40.0, 3.0, 0.5), turned(0.7), 1.0), one(DVec3::new(5.0, 5.0, 5.0), turned(-2.0), 1.5)];
        let mut data: Vec<Value> = (0..3).map(|k| json!({"path": format!("e{k}"), "attributes": {}})).collect();
        let (mut shapes, mut meshes) = (Shapes::default(), Meshes::default());
        for (k, (points, faces)) in made.iter().enumerate() {
            shapes.keep(k, points.clone(), faces.clone(), Vec::new());
        }
        shapes.write(&mut data, &mut meshes);
        data.iter_mut().for_each(|n| meshes.fill(n));
        // the two cages are copies of one shape; the rods of that and of the odd one of another
        assert_eq!(data[0]["inherits"], data[1]["inherits"]);
        assert!(data[0]["inherits"]["shape"].is_string() && data[2].get("inherits").is_none());
        assert_eq!(data[2]["children"].as_object().unwrap().len(), 3);
        let written: usize = data.iter().filter_map(|n| n["attributes"]["usd::usdgeom::mesh"]["points"].as_array()).map(Vec::len).sum();
        assert_eq!(written, 3 * 48, "a rod of 2 m, one of 1 m and one of 1.5 m");
        for (k, (own, _)) in made.iter().enumerate() {
            let mut back = Vec::new();
            points(&data, &data[k], glam::DMat4::IDENTITY, &mut back);
            assert_eq!(back.len(), own.len());
            for p in own.iter().map(|p| DVec3::from(p.map(f64::from))) {
                let off = back.iter().map(|q| q.distance(p)).fold(f64::INFINITY, f64::min);
                assert!(off < 3e-4, "element {k}: {p} is {off} off");
            }
        }
    }

    #[test]
    fn a_body_that_does_not_close_keeps_none_behind_it_from_being_a_copy() {
        let at = |x: f64| rod(DVec3::new(x, 0.0, 0.0), DMat3::IDENTITY, 24, 2.0);
        let mut open = at(0.0);
        open.1.truncate(open.1.len() - 3);
        let (points, faces) = cage(&[at(-3.0), open, at(3.0), at(6.0)]);
        let body = Body { points: points.iter().map(|p| DVec3::from(p.map(f64::from))).collect(), faces, colours: Vec::new() };
        let split = body.split();
        assert_eq!(split.iter().map(|b| b.faces.len() / 3).collect::<Vec<_>>(), [92, 91, 92, 92]);
        let mut kinds = Kinds::default();
        assert_eq!(split.iter().map(|b| kinds.find(b).unwrap().0).collect::<Vec<_>>(), [0, 1, 0, 0]);
    }

    #[test]
    fn a_mirrored_or_longer_body_is_no_copy() {
        let (points, faces) = rod(DVec3::ZERO, DMat3::IDENTITY, 24, 2.0);
        let body = |points: &[[f32; 3]]| Body { points: points.iter().map(|p| DVec3::from(p.map(f64::from))).collect(), faces: faces.clone(), colours: Vec::new() };
        let mut kinds = Kinds::default();
        assert_eq!(kinds.find(&body(&points)).unwrap().0, 0);
        let mirrored: Vec<[f32; 3]> = points.iter().map(|p| [p[0], p[1] + p[0], -p[2]]).collect();
        assert_eq!(kinds.find(&body(&mirrored)).unwrap().0, 1);
        let longer: Vec<[f32; 3]> = points.iter().map(|p| [p[0] * 1.001, p[1], p[2]]).collect();
        assert_eq!(kinds.find(&body(&longer)).unwrap().0, 2);
        assert_eq!(kinds.find(&body(&points)).unwrap().0, 0);
        assert_eq!(kinds.all[0].count, 2);
    }
}
