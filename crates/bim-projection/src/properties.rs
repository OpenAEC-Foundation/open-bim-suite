//! What holds for every drawing, whatever the model: turned, moved, in more pieces or with its
//! faces the other way round, a model gives the same drawing (turned and moved along with it).

use super::{Cut as Plain, Layer as Of, *};

type Cut = Plain<()>;

/// Triangles with their own corners, by element.
#[derive(Clone, Default)]
struct Body {
    triangles: Vec<[[f32; 3]; 3]>,
}

impl Body {
    /// The faces of four corners each, as two triangles.
    fn quads(quads: &[[[f32; 3]; 4]]) -> Self {
        Body { triangles: quads.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect() }
    }

    /// A body standing on the outline `foot` (counter-clockwise), from `low` to the height of
    /// each corner of `top`.
    fn prism(foot: [[f32; 2]; 4], low: f32, top: [f32; 4]) -> Self {
        let under: [[f32; 3]; 4] = std::array::from_fn(|k| [foot[k][0], foot[k][1], low]);
        let over: [[f32; 3]; 4] = std::array::from_fn(|k| [foot[k][0], foot[k][1], top[k]]);
        let mut quads = vec![over, [under[0], under[3], under[2], under[1]]];
        for k in 0..4 {
            let n = (k + 1) % 4;
            quads.push([under[k], under[n], over[n], over[k]]);
        }
        Self::quads(&quads)
    }

    fn block(lo: [f32; 3], hi: [f32; 3]) -> Self {
        Self::prism([[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]], lo[2], [hi[2]; 4])
    }

    /// A ball: no crease, so all that is seen of it is where it turns away.
    fn ball(centre: [f32; 3], radius: f32) -> Self {
        let (round, up) = (24usize, 12usize);
        let at = |i: usize, j: usize| {
            let (a, b) = (std::f32::consts::TAU * (i % round) as f32 / round as f32 + 0.05, std::f32::consts::PI * j as f32 / up as f32);
            [centre[0] + radius * b.sin() * a.cos(), centre[1] + radius * b.sin() * a.sin(), centre[2] - radius * b.cos()]
        };
        let mut triangles = Vec::new();
        for i in 0..round {
            for j in 0..up {
                let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                if j > 0 {
                    triangles.push([a, b, c]);
                }
                if j + 1 < up {
                    triangles.push([a, c, d]);
                }
            }
        }
        Body { triangles }
    }

    fn map(&self, to: impl Fn([f32; 3]) -> [f32; 3]) -> Self {
        Body { triangles: self.triangles.iter().map(|t| t.map(&to)).collect() }
    }

    /// The triangles `which` picks turned the other way round.
    fn reversed(&self, which: impl Fn(usize) -> bool) -> Self {
        Body { triangles: self.triangles.iter().enumerate().map(|(k, &[a, b, c])| if which(k) { [a, c, b] } else { [a, b, c] }).collect() }
    }

    fn and(mut self, more: Body) -> Self {
        self.triangles.extend(more.triangles);
        self
    }

    /// Each triangle in four.
    fn finer(&self) -> Self {
        let half = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|k| (a[k] + b[k]) / 2.0);
        Body {
            triangles: self
                .triangles
                .iter()
                .flat_map(|&[a, b, c]| {
                    let (ab, bc, ca) = (half(a, b), half(b, c), half(c, a));
                    [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
                })
                .collect(),
        }
    }
}

/// A model of one layer, each body an element of it.
struct Model {
    positions: Vec<f32>,
    indices: Vec<u32>,
    elements: Vec<(u64, u32, u32)>,
}

impl Model {
    fn of(bodies: &[Body]) -> Self {
        let mut model = Model { positions: Vec::new(), indices: Vec::new(), elements: Vec::new() };
        for (id, body) in bodies.iter().enumerate() {
            let first = model.indices.len() as u32;
            for corner in body.triangles.iter().flatten() {
                model.indices.push(model.positions.len() as u32 / 3);
                model.positions.extend(corner);
            }
            model.elements.push((id as u64 + 1, first, model.indices.len() as u32 - first));
        }
        model
    }

    fn scene(&self) -> Scene<'_> {
        let end = |start: f32, pick: fn(f32, f32) -> f32| std::array::from_fn(|k| self.positions.chunks_exact(3).map(|p| p[k]).fold(start, pick));
        let bounds = (end(f32::INFINITY, f32::min), end(f32::NEG_INFINITY, f32::max));
        Scene { layers: vec![Of { positions: &self.positions, indices: &self.indices, elements: &self.elements, ..Of::default() }], bounds, ..Scene::default() }
    }

    fn plan(&self, low: f32, high: f32) -> Cut {
        plan_at(&self.scene(), Shown::all(), low, high)
    }

    /// A section along x at `y`, looking up the drawing.
    fn section(&self, y: f32) -> Cut {
        beyond_plane(&self.scene(), Shown::all(), move |p| [p[0], p[2], p[1] - y], 50.0)
    }
}

/// A house of a floor, two walls (one askew), a table under the cut with something under it, a
/// ball beside it and a sloping top: straight, skew, round and hidden lines.
fn house() -> Vec<Body> {
    vec![
        Body::block([0.0, 0.0, -0.2], [8.0, 6.0, 0.0]),
        Body::block([0.0, 0.0, 0.0], [0.3, 6.0, 2.6]),
        Body::prism([[1.0, 5.0], [7.0, 4.2], [7.05, 4.5], [1.05, 5.3]], 0.0, [2.6; 4]),
        Body::block([2.0, 1.0, 0.7], [4.0, 2.0, 0.75]),
        Body::block([2.5, 1.25, 0.0], [3.0, 1.75, 0.4]),
        Body::ball([6.0, 2.0, 0.6], 0.5),
        Body::prism([[4.5, 0.5], [5.5, 0.5], [5.5, 1.2], [4.5, 1.2]], 0.0, [0.4, 0.9, 0.9, 0.4]),
    ]
}

/// The most a line may stand off where a depth image decides how far it is seen (metres): some
/// pixels of a drawing of ten metres.
const NEAR: f32 = 0.03;

/// The places along `lines` (one every centimetre) that are on none of `others`.
fn astray(lines: &[Segment], others: &[Segment], near: f32) -> Vec<[f32; 2]> {
    let on = |p: [f32; 2], [a, b]: &Segment| {
        let (d, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        let t = ((v[0] * d[0] + v[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
        (v[0] - t * d[0]).hypot(v[1] - t * d[1]) <= near
    };
    let mut out = Vec::new();
    for [a, b] in lines {
        let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) * 100.0).ceil().max(1.0) as usize;
        out.extend((0..=steps).map(|k| k as f32 / steps as f32).map(|t| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]).filter(|p| !others.iter().any(|o| on(*p, o))));
    }
    out
}

#[track_caller]
fn same_lines(what: &str, a: &[Segment], b: &[Segment], near: f32) {
    assert!(!a.is_empty(), "{what}: nothing is drawn");
    let (more, less) = (astray(a, b, near), astray(b, a, near));
    assert!(more.is_empty() && less.is_empty(), "{what}: {} places too many ({:?}), {} missing ({:?})", more.len(), &more[..more.len().min(5)], less.len(), &less[..less.len().min(5)]);
}

/// The square metres of the cut faces, holes left out.
fn area(cut: &Cut) -> f32 {
    let of = |l: &Vec<[f32; 2]>| (0..l.len()).map(|k| (l[k], l[(k + 1) % l.len()])).map(|(a, b)| (a[0] - l[0][0]) * (b[1] - l[0][1]) - (b[0] - l[0][0]) * (a[1] - l[0][1])).sum::<f32>().abs() / 2.0;
    // a point just inside an outline, beside the middle of a side of it: outlines may touch
    let inner = |l: &Vec<[f32; 2]>| {
        let sides = (0..l.len()).map(|k| (l[k], l[(k + 1) % l.len()])).flat_map(|(a, b)| {
            let (d, m) = ([b[0] - a[0], b[1] - a[1]], [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
            let by = 2e-3 / d[0].hypot(d[1]).max(1e-6);
            [[m[0] - d[1] * by, m[1] + d[0] * by], [m[0] + d[1] * by, m[1] - d[0] * by]]
        });
        sides.into_iter().find(|q| in_face(std::slice::from_ref(l), *q)).expect("a point inside")
    };
    let mut sum = 0.0;
    for fill in &cut.fills {
        for (k, l) in fill.loops.iter().enumerate() {
            // a hole lies in an odd number of the others
            let others: Vec<_> = fill.loops.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, l)| l.clone()).collect();
            sum += if in_face(&others, inner(l)) { -of(l) } else { of(l) };
        }
    }
    sum
}

#[track_caller]
fn same_drawing(what: &str, a: &Cut, b: &Cut) {
    same_lines(&format!("{what}, cut"), &a.segments, &b.segments, 1e-3);
    same_lines(&format!("{what}, beyond"), &a.below, &b.below, NEAR);
    assert_eq!(a.fills.iter().map(|f| f.element).collect::<Vec<_>>(), b.fills.iter().map(|f| f.element).collect::<Vec<_>>(), "{what}: the elements cut");
    assert!((area(a) - area(b)).abs() < 2e-3, "{what}: {} and {} m²", area(a), area(b));
}

fn over(cut: &Cut, to: impl Fn([f32; 2]) -> [f32; 2] + Copy) -> Cut {
    let mut cut = cut.clone();
    cut.segments.iter_mut().chain(&mut cut.below).for_each(|s| *s = s.map(to));
    cut.fills.iter_mut().flat_map(|f| f.loops.iter_mut().flatten()).for_each(|p| *p = to(*p));
    cut
}

#[test]
fn a_model_turned_a_quarter_gives_the_turned_drawing() {
    let drawn = Model::of(&house()).plan(-0.5, 1.2);
    assert!(!drawn.below.is_empty() && drawn.fills.len() == 2);
    let turned: Vec<Body> = house().iter().map(|b| b.map(|[x, y, z]| [-y, x, z])).collect();
    same_drawing("turned", &Model::of(&turned).plan(-0.5, 1.2), &over(&drawn, |[x, y]| [-y, x]));
    // and mirrored, which turns every face inside out as well
    let mirrored: Vec<Body> = house().iter().map(|b| b.map(|[x, y, z]| [-x, y, z])).collect();
    same_drawing("mirrored", &Model::of(&mirrored).plan(-0.5, 1.2), &over(&drawn, |[x, y]| [-x, y]));
}

#[test]
fn moving_the_model_moves_the_drawing() {
    let model = Model::of(&house());
    let (plan, section) = (model.plan(-0.5, 1.2), model.section(1.6));
    for by in [[37.25f32, -120.5, 4.0], [-0.5, 0.125, -8.0], [512.0, 256.0, 0.0]] {
        let moved: Vec<Body> = house().iter().map(|b| b.map(|p| std::array::from_fn(|k| p[k] + by[k]))).collect();
        let moved = Model::of(&moved);
        same_drawing("plan", &moved.plan(-0.5 + by[2], 1.2 + by[2]), &over(&plan, |[x, y]| [x + by[0], y + by[1]]));
        same_drawing("section", &moved.section(1.6 + by[1]), &over(&section, |[x, z]| [x + by[0], z + by[2]]));
    }
}

#[test]
fn a_box_cut_in_two_gives_the_same_outline() {
    let whole = Model::of(&[Body::block([0.0; 3], [4.0, 2.0, 1.0])]);
    let halves = Model::of(&[Body::block([0.0; 3], [1.5, 2.0, 1.0]), Body::block([1.5, 0.0, 0.0], [4.0, 2.0, 1.0])]);
    // cut through: the two faces read as one once they are joined
    let (one, mut two) = (whole.plan(-1.0, 0.5), halves.plan(-1.0, 0.5));
    assert!(!astray(&two.segments, &one.segments, 1e-3).is_empty(), "two elements, a line between them");
    two.join_alike();
    same_lines("cut", &two.segments, &one.segments, 1e-3);
    assert!((area(&one) - 8.0).abs() < 1e-4 && (area(&two) - 8.0).abs() < 1e-4);
    // seen from above: joined, without the line where they meet
    let pieces: HashMap<u64, u32> = HashMap::from([(1, 1), (2, 1)]);
    let two: Cut = plan_at(&halves.scene(), Shown { pieces: Some(&pieces), ..Shown::all() }, -1.0, 2.0);
    same_lines("beyond", &two.below, &whole.plan(-1.0, 2.0).below, NEAR);
}

#[test]
fn faces_in_smaller_triangles_give_the_same_drawing() {
    let finer: Vec<Body> = house().iter().map(Body::finer).collect();
    same_drawing("finer", &Model::of(&finer).plan(-0.5, 1.2), &Model::of(&house()).plan(-0.5, 1.2));
}

/// A file may give its triangles either way round, all of them or one here and there.
#[test]
fn the_way_round_of_the_triangles_changes_nothing() {
    let model = Model::of(&house());
    for (what, which) in [("all", 1usize), ("every other", 2), ("one in three", 3)] {
        let reversed: Vec<Body> = house().iter().map(|b| b.reversed(|k| k % which == 0)).collect();
        let reversed = Model::of(&reversed);
        same_drawing(what, &reversed.plan(-0.5, 1.2), &model.plan(-0.5, 1.2));
        same_drawing(what, &reversed.section(1.6), &model.section(1.6));
    }
}

/// Faces given twice, to be seen from both sides or by mistake, draw what one of them does.
#[test]
fn faces_given_twice_draw_as_once() {
    let once = Model::of(&house());
    for (what, back) in [("both ways round", true), ("the same way round", false)] {
        let twice: Vec<Body> = house().iter().map(|b| b.clone().and(b.reversed(|_| back))).collect();
        let (one, two) = (once.plan(-0.5, 1.2), Model::of(&twice).plan(-0.5, 1.2));
        same_lines(&format!("{what}, beyond"), &two.below, &one.below, NEAR);
        same_lines(&format!("{what}, cut"), &two.segments, &one.segments, 1e-3);
        assert!((area(&two) - area(&one)).abs() < 1e-3, "{what}: {} of {} m²", area(&two), area(&one));
    }
}

/// A loose sheet on the corner of a body (a lip, a flange drawn as a plane) leaves its cut face.
#[test]
fn a_loose_sheet_on_a_body_leaves_its_cut_face() {
    let sheet = |a: [f32; 2], b: [f32; 2]| Body::quads(&[[[a[0], a[1], 0.0], [b[0], b[1], 0.0], [b[0], b[1], 1.0], [a[0], a[1], 1.0]]]);
    let body = || Body::block([0.0; 3], [4.0, 2.0, 1.0]);
    for (what, both) in [
        ("sheet first, towards it", sheet([-1.0, -1.0], [0.0, 0.0]).and(body())),
        ("sheet first, away from it", sheet([0.0, 0.0], [-1.0, -1.0]).and(body())),
        ("sheet last", body().and(sheet([4.0, 2.0], [5.0, 3.0]))),
        ("sheets on two corners", sheet([4.0, 0.0], [5.0, 0.0]).and(body()).and(sheet([0.0, 2.0], [0.0, 3.0]))),
        ("two bodies with a sheet between them", body().and(sheet([4.0, 2.0], [5.0, 3.0])).and(Body::block([5.0, 3.0, 0.0], [6.0, 4.0, 1.0]))),
    ] {
        let cut: Cut = cut_at(&Model::of(&[both]).scene(), Shown::all(), 0.5);
        let expected = if what.starts_with("two") { 9.0 } else { 8.0 };
        assert!((area(&cut) - expected).abs() < 1e-3, "{what}: {} m² of {expected}, {:?}", area(&cut), cut.fills);
    }
}

/// A hole, and an island in the hole, whichever is drawn first.
#[test]
fn an_island_in_a_hole_is_cut_and_the_hole_is_not() {
    let square = |r: f32| Body::block([-r, -r, 0.0], [r, r, 1.0]);
    for order in [[3.0f32, 2.0, 1.0], [1.0, 2.0, 3.0], [2.0, 3.0, 1.0]] {
        let body = order.into_iter().fold(Body::default(), |all, r| all.and(square(r)));
        let cut: Cut = cut_at(&Model::of(&[body]).scene(), Shown::all(), 0.5);
        let loops = &cut.fills[0].loops;
        assert_eq!(loops.len(), 3);
        for (at, inside) in [(0.0, true), (1.5, false), (2.5, true), (3.5, false)] {
            assert_eq!(in_face(loops, [at, 0.1]), inside, "at {at}, {order:?}");
        }
        assert!((area(&cut) - (36.0 - 16.0 + 4.0)).abs() < 1e-3);
    }
}

/// Two bodies of one element that touch at a corner, or share a whole side, stay whole.
#[test]
fn faces_that_touch_stay_whole() {
    for (what, lo, hi) in [("at a corner", [2.0f32, 2.0], [3.0f32, 3.0]), ("along a side", [2.0, 0.0], [3.0, 2.0])] {
        let both = Body::block([0.0; 3], [2.0, 2.0, 1.0]).and(Body::block([lo[0], lo[1], 0.0], [hi[0], hi[1], 1.0]));
        let cut: Cut = cut_at(&Model::of(&[both]).scene(), Shown::all(), 0.5);
        let loops = &cut.fills[0].loops;
        assert!(in_face(loops, [1.0, 0.9]) && in_face(loops, [2.5, hi[1] - 0.4]) && !in_face(loops, [1.0, 2.5]), "{what}: {loops:?}");
        let expected = 4.0 + (hi[0] - lo[0]) * (hi[1] - lo[1]);
        assert!((area(&cut) - expected).abs() < 1e-3, "{what}: {} of {expected} m²", area(&cut));
    }
}

/// Ends that differ in their last figures meet, also where rounding would part them.
#[test]
fn ends_a_hair_apart_close_an_outline() {
    let (a, b) = (1.00002f32, 1.00003f32);
    let round = |v: f32| (v / WELD).round();
    assert!(round(a) != round(b) && b - a < WELD, "they round to different places");
    let loops = outlines(&[[[0.0, 0.0], [a, 0.0]], [[b, 0.0], [b, 1.0]], [[a, 1.0], [0.0, 1.0]], [[0.0, 1.0], [0.0, 0.0]]]);
    assert_eq!(loops.len(), 1, "{loops:?}");
}

/// A small face far from the origin is as large as near it.
#[test]
fn a_small_face_far_away_is_found() {
    let square = |x: f32, y: f32, r: f32| [[[x, y], [x + r, y]], [[x + r, y], [x + r, y + r]], [[x + r, y + r], [x, y + r]], [[x, y + r], [x, y]]];
    let lost: Vec<usize> = (0..200).filter(|k| outlines(&square(1500.0 + *k as f32 * 7.25, 900.0 + *k as f32 * 3.5, 0.03125)).len() != 1).collect();
    assert!(lost.is_empty(), "lost {} of 200: {lost:?}", lost.len());
}

/// The lines of a building that stands askew on the axes are looked up by where they are, not
/// gone through one by one: twice as large a building takes twice as long, not four times.
#[test]
fn a_skew_line_is_looked_up_among_few() {
    // rafters of 20 metres under 45 degrees, 600 mm apart
    let rafter = |k: usize| {
        let (x, y) = (k as f32 * 0.6, k as f32 * -0.6);
        [[x, y], [x + 14.0, y + 14.0]]
    };
    let rafters: Vec<Segment> = (0..400).map(rafter).collect();
    let near = Near::of(rafters.iter());
    let most = rafters.iter().map(|s| near.to(s).len()).max().unwrap_or(0);
    assert!(most <= 5, "{most} of 400 looked at for one");
    assert!(rafters.iter().enumerate().all(|(k, s)| near.to(s).contains(&k)));
}
