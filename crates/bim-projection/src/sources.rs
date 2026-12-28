//! Which elements the lines of a drawing come from, all of them: where a wall and a column meet,
//! the line between them is of both. A line is split where that changes. So a drawing that is
//! kept can say what each of its lines shows, and what an element shows can be found back.

use crate::{cross, feature_edges, lies_on, triangles, Cut, Layer, Near, Scene, Segment, Shown, MEET};
use std::collections::{BTreeMap, BTreeSet};

/// What a line is to its drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The plane of the drawing goes through what it shows.
    Cut,
    /// It is seen beyond that plane.
    Projected,
}

/// A line of a drawing, or a stretch of one, with the elements it comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Sourced {
    pub line: Segment,
    pub role: Role,
    /// In order of their numbers. None: it was not found what it is of (a layer without
    /// elements), and nothing may be said about it.
    pub elements: Vec<u64>,
}

/// A line an element gives, and how deep its two ends lie beyond the cut.
struct Own {
    element: u64,
    line: Segment,
    depth: [f32; 2],
}

/// The lines of the floor plan `cut` with what they come from: `cut` is [`crate::plan_at`] of the
/// same scene between the same heights. Lines that lie on each other come once, a cut line before
/// one seen beyond it.
pub fn plan_sources<S>(scene: &Scene, shown: Shown, low: f32, high: f32, cut: &Cut<S>) -> Vec<Sourced> {
    sources(scene, shown, move |p| [p[0], p[1], high - p[2]], move |t| cross(t, high), high - low, cut)
}

/// The same of a section or an elevation: `cut` is [`crate::beyond_plane`] with this `map` and
/// `depth`.
pub fn beyond_sources<S>(scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Copy + Sync + Send, depth: f32, cut: &Cut<S>) -> Vec<Sourced> {
    sources(scene, shown, map, move |t| cross(t.map(map), 0.0), depth, cut)
}

fn sources<S>(scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Copy + Sync + Send, through: impl Fn([[f32; 3]; 3]) -> Option<Segment>, depth: f32, cut: &Cut<S>) -> Vec<Sourced> {
    let mut owned: [Vec<Own>; 2] = Default::default();
    for (element, layers) in by_element(scene, shown) {
        // the element by itself, its layers where they were: what is hidden goes by their number
        let mut alone = vec![Layer::default(); scene.layers.len()];
        for (l, indices) in &layers {
            alone[*l] = Layer { positions: scene.layers[*l].positions, indices, ..Layer::default() };
        }
        let alone = Scene { layers: alone, ..Scene::default() };
        let shown = Shown { near: None, pieces: None, ..shown };
        owned[0].extend(triangles(&alone, shown).filter_map(&through).map(|line| Own { element, line, depth: [0.0; 2] }));
        owned[1].extend(feature_edges(&alone, shown, map, 0.0, depth).into_iter().map(|[a, b]| Own { element, line: [[a[0], a[1]], [b[0], b[1]]], depth: [a[2], b[2]] }));
    }
    let near = [0, 1].map(|k| Near::of(owned[k].iter().map(|o| &o.line)));
    let inked = |of_cut: bool| cut.inked.iter().filter(move |i| i.cut == of_cut).flat_map(|i| &i.lines);
    let of_cut = cut.segments.iter().chain(&cut.faint_segments).chain(inked(true)).map(|s| (*s, Role::Cut));
    let beyond = cut.below.iter().chain(&cut.faint_below).chain(inked(false)).map(|s| (*s, Role::Projected));
    let lines: Vec<(Segment, Role)> = of_cut.chain(beyond).collect();
    let drawn = Near::of(lines.iter().map(|l| &l.0));
    let mut out = Vec::new();
    for (i, &(line, role)) in lines.iter().enumerate() {
        let k = usize::from(role == Role::Projected);
        // where a line before it lies on it already
        let covered: Vec<(f32, f32)> = drawn.to(&line).into_iter().filter(|j| *j < i).filter_map(|j| lies_on(&line, &lines[j].0)).collect();
        let on: Vec<(f32, f32, &Own)> = near[k].to(&line).into_iter().filter_map(|j| lies_on(&line, &owned[k][j].line).map(|(a, b)| (a, b, &owned[k][j]))).collect();
        for (from, to, elements) in stretches(&line, &covered, &on) {
            out.push(Sourced { line: [at(&line, from), at(&line, to)], role, elements });
        }
    }
    out
}

/// The triangles of every element that can come into the drawing: per layer its indices.
fn by_element(scene: &Scene, shown: Shown) -> BTreeMap<u64, BTreeMap<usize, Vec<u32>>> {
    let mut all: BTreeMap<u64, BTreeMap<usize, Vec<u32>>> = BTreeMap::new();
    for (l, layer) in scene.layers.iter().enumerate().filter(|(l, layer)| !layer.points && shown.on(*l)) {
        for &(id, first, count) in layer.elements.iter().filter(|e| shown.reaches(l, e.1 as usize)) {
            if let Some(indices) = layer.indices.get(first as usize..first as usize + count as usize) {
                all.entry(id).or_default().entry(l).or_default().extend(indices);
            }
        }
    }
    all
}

fn at([a, b]: &Segment, t: f32) -> [f32; 2] {
    // (its own ends exactly, so what met still meets)
    if t >= 1.0 { *b } else { [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])] }
}

/// `line` without where it is `covered`, split where the elements on it change.
fn stretches(line: &Segment, covered: &[(f32, f32)], on: &[(f32, f32, &Own)]) -> Vec<(f32, f32, Vec<u64>)> {
    let length = (line[1][0] - line[0][0]).hypot(line[1][1] - line[0][1]);
    if length < MEET {
        return Vec::new();
    }
    let mut ends: Vec<f32> = [0.0, 1.0].into_iter().chain(covered.iter().flat_map(|c| [c.0, c.1])).chain(on.iter().flat_map(|o| [o.0, o.1])).collect();
    ends.sort_by(f32::total_cmp);
    ends.dedup_by(|b, a| (*b - *a) * length <= MEET);
    match ends.len() {
        1 => ends.push(1.0),
        n => ends[n - 1] = 1.0,
    }
    let mut out: Vec<(f32, f32, Vec<u64>)> = Vec::new();
    for pair in ends.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let middle = (from + to) / 2.0;
        if covered.iter().any(|(a, b)| (*a..=*b).contains(&middle)) {
            continue;
        }
        let here: Vec<(f32, u64)> = on.iter().filter(|(a, b, _)| (*a..=*b).contains(&middle)).map(|(_, _, own)| (own.deep(at(line, middle)), own.element)).collect();
        // of edges right behind each other the nearest is seen
        let nearest = here.iter().map(|h| h.0).fold(f32::INFINITY, f32::min);
        let elements: BTreeSet<u64> = here.into_iter().filter(|h| h.0 <= nearest + MEET).map(|h| h.1).collect();
        let elements: Vec<u64> = elements.into_iter().collect();
        match out.last_mut() {
            Some(last) if last.1 == from && last.2 == elements => last.1 = to,
            _ => out.push((from, to, elements)),
        }
    }
    out
}

impl Own {
    /// How deep it lies at point `p` on it.
    fn deep(&self, p: [f32; 2]) -> f32 {
        let [a, b] = self.line;
        let d = [b[0] - a[0], b[1] - a[1]];
        let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
        self.depth[0] + t * (self.depth[1] - self.depth[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{beyond_plane, plan_at};

    /// Boxes of elements, each from its lower to its upper corner, on one layer.
    #[derive(Default)]
    struct Blocks {
        positions: Vec<f32>,
        indices: Vec<u32>,
        elements: Vec<(u64, u32, u32)>,
    }

    impl Blocks {
        fn with(mut self, id: u64, boxes: &[([f32; 3], [f32; 3])]) -> Self {
            let first = self.indices.len() as u32;
            for (lo, hi) in boxes {
                let base = (self.positions.len() / 3) as u32;
                for k in 0..8 {
                    self.positions.extend([[lo, hi][k & 1][0], [lo, hi][k >> 1 & 1][1], [lo, hi][k >> 2][2]]);
                }
                let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [1, 3, 7, 5], [3, 2, 6, 7], [2, 0, 4, 6]];
                self.indices.extend(sides.iter().flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d]).map(|v: u32| base + v));
            }
            self.elements.push((id, first, self.indices.len() as u32 - first));
            self
        }

        fn scene(&self) -> Scene<'_> {
            Scene { layers: vec![Layer { positions: &self.positions, indices: &self.indices, elements: &self.elements, ..Layer::default() }], ..Scene::default() }
        }
    }

    /// How long the lines on y = `y` between x = `from` and `to` are, that are of `role` and
    /// come from just `elements`.
    fn length(all: &[Sourced], y: f32, [from, to]: [f32; 2], role: Role, elements: &[u64]) -> f32 {
        let on = |s: &&Sourced| s.line.iter().all(|p| (p[1] - y).abs() < 1e-3 && p[0] > from - 2e-2 && p[0] < to + 2e-2);
        all.iter().filter(on).filter(|s| s.role == role && s.elements == elements).map(|s| (s.line[1][0] - s.line[0][0]).abs()).sum()
    }

    const WALL: u64 = 7;
    const COLUMN: u64 = 3;

    /// A wall that is high over its first 200 mm and low over the rest, and a column against the
    /// high part.
    fn wall_and_column() -> Blocks {
        Blocks::default().with(WALL, &[([0.0, 0.0, 0.0], [0.2, 0.2, 3.0]), ([0.2, 0.0, 0.0], [1.8, 0.2, 1.0])]).with(COLUMN, &[([0.0, -0.2, 0.0], [0.2, 0.0, 3.0])])
    }

    #[test]
    fn the_line_between_a_wall_and_a_column_is_of_both() {
        let model = wall_and_column();
        let plan: Cut = plan_at(&model.scene(), Shown::all(), -0.1, 1.2);
        let all = plan_sources(&model.scene(), Shown::all(), -0.1, 1.2, &plan);
        let both = length(&all, 0.0, [0.0, 0.2], Role::Cut, &[COLUMN, WALL]);
        assert!((both - 0.2).abs() < 2e-3, "drawn once and of both: {both} of {all:?}");
        let seen = length(&all, 0.0, [0.2, 1.8], Role::Projected, &[WALL]);
        assert!((seen - 1.6).abs() < 2e-2, "seen beyond the cut, of the wall alone: {seen} of {all:?}");
        assert!(all.iter().all(|s| !s.elements.is_empty()), "every line comes from something: {all:?}");
        // and the other way round: the column shows no line that is only seen beyond the high wall
        assert!(all.iter().filter(|s| s.elements.contains(&COLUMN)).all(|s| s.line.iter().all(|p| p[0] < 0.2 + 1e-3)));
    }

    #[test]
    fn a_line_is_split_where_what_it_shows_changes() {
        // a long wall with a short one against the middle of its side
        let model = Blocks::default().with(1, &[([0.0, 0.0, 0.0], [6.0, 0.3, 3.0])]).with(2, &[([2.0, 0.3, 0.0], [3.0, 0.6, 3.0])]);
        let plan: Cut = plan_at(&model.scene(), Shown::all(), 0.5, 1.2);
        let all = plan_sources(&model.scene(), Shown::all(), 0.5, 1.2, &plan);
        for (stretch, elements, long) in [([0.0, 2.0], &[1][..], 2.0), ([2.0, 3.0], &[1, 2], 1.0), ([3.0, 6.0], &[1], 3.0)] {
            let found = length(&all, 0.3, stretch, Role::Cut, elements);
            assert!((found - long).abs() < 5e-3, "{stretch:?}: {found} of {all:?}");
        }
    }

    #[test]
    fn of_two_edges_behind_each_other_the_nearest_is_the_source() {
        // a low wall on a slab with the same side, both under the cut
        let model = Blocks::default().with(1, &[([0.0, 0.0, -0.2], [4.0, 2.0, 0.0])]).with(2, &[([0.0, 0.0, 0.0], [4.0, 0.2, 1.0])]);
        let plan: Cut = plan_at(&model.scene(), Shown::all(), -0.5, 1.2);
        let all = plan_sources(&model.scene(), Shown::all(), -0.5, 1.2, &plan);
        let of_wall = length(&all, 0.0, [0.0, 4.0], Role::Projected, &[2]);
        assert!((of_wall - 4.0).abs() < 3e-2, "{of_wall} of {all:?}");
        let of_slab = length(&all, 2.0, [0.0, 4.0], Role::Projected, &[1]);
        assert!((of_slab - 4.0).abs() < 3e-2, "{of_slab} of {all:?}");
    }

    #[test]
    fn a_section_says_it_too_and_what_is_hidden_is_no_source() {
        let model = wall_and_column();
        // along y = 0.1, looking to the back: through the wall alone
        let map = |p: [f32; 3]| [p[0], p[2], p[1] - 0.1];
        let section: Cut = beyond_plane(&model.scene(), Shown::all(), map, 5.0);
        let all = beyond_sources(&model.scene(), Shown::all(), map, 5.0, &section);
        assert!(!all.is_empty() && all.iter().all(|s| s.elements == [WALL]), "{all:?}");
        // with the column hidden the line it shared is of the wall alone
        let first = model.elements[1].1;
        let start = model.indices[first as usize];
        let hidden = move |_: usize, v: u32| v >= start;
        let shown = Shown { hidden: &hidden, ..Shown::all() };
        let plan: Cut = plan_at(&model.scene(), shown, -0.1, 1.2);
        let all = plan_sources(&model.scene(), shown, -0.1, 1.2, &plan);
        assert!((length(&all, 0.0, [0.0, 0.2], Role::Cut, &[WALL]) - 0.2).abs() < 2e-3, "{all:?}");
    }

    #[test]
    fn nothing_drawn_has_no_sources_and_a_layer_without_elements_names_none() {
        let empty = Scene::default();
        let plan: Cut = plan_at(&empty, Shown::all(), 0.0, 1.2);
        assert!(plan_sources(&empty, Shown::all(), 0.0, 1.2, &plan).is_empty());
        let model = wall_and_column();
        let loose = Scene { layers: vec![Layer { elements: &[], ..model.scene().layers[0] }], ..Scene::default() };
        let plan: Cut = plan_at(&loose, Shown::all(), -0.1, 1.2);
        let all = plan_sources(&loose, Shown::all(), -0.1, 1.2, &plan);
        assert!(!all.is_empty() && all.iter().all(|s| s.elements.is_empty()), "{all:?}");
    }
}
