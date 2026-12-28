//! What a drawing shows of a model: the lines where a plane cuts its triangles, the edges seen
//! beyond the cut, those something nearer covers, and the cut faces. It asks for triangles by
//! layer and element ([`Scene`]) and knows nothing of an interface, a renderer or a file, so it
//! builds and is tested alone: `cargo test -p bim-projection`.
//!
//! Metres in the model's frame, Z up; a drawing is in its own plane (x, y), metres.

pub mod parallel;
#[cfg(test)]
mod properties;
pub mod sources;

use std::collections::HashMap;

/// The triangles of a model, by layer: what a drawing is made from. It borrows them.
#[derive(Debug, Clone, Default)]
pub struct Scene<'a> {
    pub layers: Vec<Layer<'a>>,
    /// The parts of elements of several materials (the layers of a wall): the layer, the first
    /// index, how many indices and the material, sorted by layer and first index.
    pub parts: &'a [(usize, u32, u32, u32)],
    /// Lower and upper corner of all that is in it.
    pub bounds: ([f32; 3], [f32; 3]),
    /// The height of the base of the earth under the ground, where that is known.
    pub earth: Option<f32>,
}

/// One layer of a [`Scene`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Layer<'a> {
    /// x, y, z per vertex.
    pub positions: &'a [f32],
    /// Three vertices per triangle.
    pub indices: &'a [u32],
    /// The elements: id, first index and how many indices, sorted by first index.
    pub elements: &'a [(u64, u32, u32)],
    /// Holds points and no triangles: a drawing leaves it out.
    pub points: bool,
    /// The surface of the ground: a section draws the earth under it.
    pub ground: bool,
}

impl Layer<'_> {
    /// The element triangle `tri` is of.
    pub fn element_at(&self, tri: usize) -> Option<u64> {
        let at = (3 * tri) as u32;
        let (id, first, count) = self.elements[self.elements.partition_point(|e| e.1 <= at).checked_sub(1)?];
        (at < first + count).then_some(id)
    }
}

impl Scene<'_> {
    pub fn triangle_count(&self) -> usize {
        self.layers.iter().map(|l| l.indices.len() / 3).sum()
    }

    /// The material of the part triangle `tri` of a layer is of, for an element of several.
    pub fn part_at(&self, layer: usize, tri: usize) -> Option<u32> {
        let at = (3 * tri) as u32;
        let (of, first, count, material) = self.parts[self.parts.partition_point(|p| (p.0, p.1) <= (layer, at)).checked_sub(1)?];
        (of == layer && at < first + count).then_some(material)
    }
}

/// A line on a drawing: from, to (x, y).
pub type Segment = [[f32; 2]; 2];

/// A circle on a drawing: a bar cut across. It is drawn round, whatever the scale, and never as
/// the sides of a polygon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Round {
    pub at: [f32; 2],
    pub radius: f32,
}

impl Round {
    /// How many lines draw it where a drawing holds nothing but lines (a file of lines, a view
    /// laid in the 3D model).
    const SIDES: usize = 48;

    /// It as lines that run on from each other and close.
    pub fn lines(&self) -> impl Iterator<Item = [[f64; 2]; 2]> + use<> {
        let (at, r) = (self.at.map(f64::from), f64::from(self.radius));
        let point = move |i: usize| {
            let (sin, cos) = (std::f64::consts::TAU * (i % Self::SIDES) as f64 / Self::SIDES as f64).sin_cos();
            [at[0] + r * cos, at[1] + r * sin]
        };
        (0..Self::SIDES).map(move |i| [point(i), point(i + 1)])
    }

    /// Whether a view cropped to `crop` shows it: its middle lies within.
    pub fn within(&self, crop: Option<([f64; 2], [f64; 2])>) -> bool {
        crop.is_none_or(|(lo, hi)| (0..2).all(|k| (lo[k]..=hi[k]).contains(&f64::from(self.at[k]))))
    }
}

/// The signs of the reinforcement a section cuts: the bars seen along their length as lines, and
/// those cut across as circles as thick as they are.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Signs {
    pub lines: Vec<Segment>,
    /// How thick the bar of each line is (metres), where that is known: else empty, and the
    /// lines are drawn as what is cut.
    pub thick: Vec<f32>,
    pub rounds: Vec<Round>,
}

/// The cut of a floor plan: the line segments where the triangles of the shown layers cross the
/// plane at height `z`, and their extent.
///
/// `S` is the picture of the faces an application lays under the lines; nothing here makes one.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut<S = ()> {
    pub segments: Vec<Segment>,
    /// The edges seen beyond the cut, between it and the plan's view depth (below it, or above
    /// it in a ceiling plan): outlines and creases of the triangles there, drawn thin.
    pub below: Vec<Segment>,
    /// The edges beyond the cut that something nearer covers, where the drawing shows them
    /// dashed (a structural plan, which looks through the floor): else none.
    pub hidden: Vec<Segment>,
    /// Lower left and upper right of the segments; `None` when nothing is cut.
    pub extent: Option<([f32; 2], [f32; 2])>,
    /// The cut faces: what each element shows where the plane goes through it.
    pub fills: Vec<Fill>,
    /// The cut lines and the edges beyond the cut of the elements the view draws faint (existing
    /// work in a view of a later phase, in halftone); they are not in `segments` and `below`.
    pub faint_segments: Vec<Segment>,
    pub faint_below: Vec<Segment>,
    /// The covered edges (see `hidden`) of the elements it draws faint: dashed in halftone.
    pub faint_hidden: Vec<Segment>,
    /// The cut lines and the edges beyond the cut of the elements the view draws in a pen of
    /// their own (a Revit view's filters); they are not in `segments` and `below`.
    pub inked: Vec<Inked>,
    /// The circles drawn with its cut lines: the bars it cuts across.
    pub rounds: Vec<Round>,
    /// The faces it sees, in tone, under its lines (an isometric view that asks for it).
    pub shade: Option<S>,
    /// The bars it cuts across are drawn filled.
    pub dots: bool,
    /// Which cut this is (see [`Stamp`]).
    pub stamp: Stamp,
}

impl<S> Default for Cut<S> {
    fn default() -> Self {
        Cut {
            segments: Vec::new(),
            below: Vec::new(),
            hidden: Vec::new(),
            extent: None,
            fills: Vec::new(),
            faint_segments: Vec::new(),
            faint_below: Vec::new(),
            faint_hidden: Vec::new(),
            inked: Vec::new(),
            rounds: Vec::new(),
            shade: None,
            dots: false,
            stamp: Stamp::default(),
        }
    }
}

impl<S> Cut<S> {
    /// Faces that are hatched alike and meet read as one: the lines between them go.
    pub fn join_alike(&mut self) {
        let looks: Vec<_> = self.fills.iter().map(|f| f.look).collect();
        let same = |a: usize, b: usize| looks[a] == looks[b];
        // (first where they overlap: the sides joined below lie on each other)
        drop_inside(self, &same);
        join(self, &same);
    }

    /// Draws the faces that `of` picks without their voids smaller than `small` (metres of the
    /// drawing), as at a small scale, where the cores of a slab would run into one black: solid,
    /// with nothing seen in the voids or through them.
    pub fn fill_voids(&mut self, of: impl Fn(&Fill) -> bool, small: f32) {
        type Bounds = ([f32; 2], [f32; 2]);
        let bounds = |ring: &[[f32; 2]]| -> Bounds { ring.iter().fold(([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])) };
        let within = |a: &Bounds, b: &Bounds| (0..2).all(|k| a.0[k] >= b.0[k] && a.1[k] <= b.1[k]);
        let (mut voids, mut solids): (Vec<Bounds>, Vec<(Bounds, Vec<[f32; 2]>)>) = Default::default();
        for fill in self.fills.iter_mut().filter(|f| f.loops.len() > 1 && of(f)) {
            let all: Vec<Bounds> = fill.loops.iter().map(|r| bounds(r)).collect();
            let void = |k: usize| (0..2).all(|i| all[k].1[i] - all[k].0[i] < small) && (0..all.len()).any(|j| j != k && within(&all[k], &all[j]) && !within(&all[j], &all[k]));
            let gone: Vec<bool> = (0..all.len()).map(void).collect();
            for (k, ring) in fill.loops.iter().enumerate() {
                if gone[k] {
                    voids.push(all[k]);
                } else if (0..all.len()).any(|j| gone[j] && within(&all[j], &all[k])) {
                    solids.push((all[k], ring.clone()));
                }
            }
            let mut k = 0;
            fill.loops.retain(|_| {
                k += 1;
                !gone[k - 1]
            });
        }
        if voids.is_empty() {
            return;
        }
        // (its own edge lies in a void too)
        const EDGE: f32 = 0.002;
        voids.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let in_void = |b: &Bounds| {
            let from = voids.partition_point(|v| v.0[0] < b.0[0] - small - EDGE);
            voids[from..].iter().take_while(|v| v.0[0] <= b.0[0] + EDGE).any(|v| within(b, &(v.0.map(|x| x - EDGE), v.1.map(|x| x + EDGE))))
        };
        let boxes: Vec<Segment> = solids.iter().map(|((lo, hi), _)| [*lo, *hi]).collect();
        let near = Near::within(boxes.iter());
        let in_solid = |s: &Segment| {
            let m = [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0];
            near.to(&[m, m]).into_iter().map(|k| &solids[k]).any(|(b, ring)| within(&(m, m), b) && in_face(std::slice::from_ref(ring), m))
        };
        for fill in &mut self.fills {
            fill.loops.retain(|r| !in_void(&bounds(r)));
        }
        self.fills.retain(|f| !f.loops.is_empty());
        for lines in [&mut self.segments, &mut self.faint_segments].into_iter().chain(self.inked.iter_mut().filter(|i| i.cut).map(|i| &mut i.lines)) {
            lines.retain(|s| !in_void(&bounds(s)));
        }
        let beyond = [&mut self.below, &mut self.hidden, &mut self.faint_below, &mut self.faint_hidden];
        for lines in beyond.into_iter().chain(self.inked.iter_mut().filter(|i| !i.cut).map(|i| &mut i.lines)) {
            lines.retain(|s| !in_solid(s));
        }
    }

    /// Every face it cuts in one colour, whatever it is of, without a hatch.
    pub fn plain_faces(&mut self, color: [u8; 3]) {
        for fill in &mut self.fills {
            fill.look = Some((color, color));
            fill.rows.clear();
            fill.spots.clear();
            fill.apart = 0.0;
        }
    }
}

/// Which cut a cut is, new for each one made: a drawing of it is kept by this, not by where the
/// cut lies in memory, for a new cut may come to lie where an old one did. Two cuts of the same
/// lines are equal whatever their stamps.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stamp(pub u64);

impl Stamp {
    pub fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Stamp(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl PartialEq for Stamp {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The pen a view draws some lines in: its colour and its width on paper (millimetres), each
/// where it gives one; else the drawing's own.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ink {
    pub color: Option<[u8; 3]>,
    pub width: Option<f32>,
}

impl Ink {
    /// Whether it changes anything.
    pub fn is_empty(&self) -> bool {
        self.color.is_none() && self.width.is_none()
    }

    /// The width of a line in this ink where the drawing draws such lines `plain` wide: as its
    /// pen stands to the drawing's own (0.35 mm for cut lines, 0.18 mm beyond the cut).
    pub fn wide(&self, plain: f32, cut: bool) -> f32 {
        self.width.map_or(plain, |mm| (plain * mm / if cut { 0.35 } else { 0.18 }).clamp(plain * 0.3, plain * 4.0))
    }
}

/// Lines drawn in an ink of their own: cut lines, or edges beyond the cut.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inked {
    pub ink: Ink,
    pub cut: bool,
    pub lines: Vec<Segment>,
}

/// A cut face: the outlines one element (or a layer outside its elements) shows where the plane
/// goes through it, and how it is hatched once the application has looked up what it is made of.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fill {
    /// The layer (index in [`Scene::layers`]) and the element cut; no element for what a layer
    /// draws outside its elements.
    pub layer: usize,
    pub element: Option<u64>,
    /// The material (see [`Scene::parts`]) of the part of the element this face is
    /// of, for an element of several materials: a face per layer of a wall.
    pub part: Option<u32>,
    /// Closed outlines; a point is in the face when an odd number of them goes round it.
    pub loops: Vec<Vec<[f32; 2]>>,
    /// The colour behind the hatch and that of its lines; `None` before it is hatched.
    pub look: Option<([u8; 3], [u8; 3])>,
    /// The hatch lines, each with its row: every n-th row draws a coarser hatch.
    pub rows: Vec<(i32, Segment)>,
    /// What of the hatch is filled (gravel, lead), over the colour and under the lines: shapes in
    /// their colour, each its outline and its holes.
    pub spots: Vec<([u8; 3], Vec<Vec<[f32; 2]>>)>,
    /// How far apart the rows are (metres of the drawing); 0 without lines.
    pub apart: f32,
    /// The view draws its element faint (in halftone).
    pub faint: bool,
}

/// Two faces meeting at a sharper angle than this (degrees) make a visible edge.
const CREASE_DEGREES: f32 = 20.0;
/// A face whose normal points less than this far along the viewing direction (as a share of its
/// length) is seen edge on, and counts as neither facing the viewer nor facing away.
pub const SIDE: f32 = 0.03;

/// What of the model a drawing takes: the layers that are on (all of them where the list ends)
/// and, on those, the triangles that are not hidden (by their layer and first vertex: the
/// elements hidden in the view).
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub layers: &'a [bool],
    pub hidden: &'a (dyn Fn(usize, u32) -> bool + Sync),
    /// The triangles drawn faint (in halftone), by their layer and first vertex; `None`: none.
    pub faint: Option<&'a (dyn Fn(usize, u32) -> bool + Sync)>,
    /// The pieces joined elements make (an element to its piece): the edges on the seam between
    /// two elements of one piece are left out where the faces round it lie in one plane. `None`:
    /// no elements are joined.
    pub pieces: Option<&'a HashMap<u64, u32>>,
    /// The triangles whose lines are drawn in an ink of their own, by their layer and first
    /// vertex: which of the inks (cut lines, edges beyond the cut) they take; `None`: none.
    pub inks: Option<(&'a (dyn Fn(usize, u32) -> Option<usize> + Sync), &'a [(Ink, Ink)])>,
    /// Per layer the stretches of its triangles (places among its indices, in order) that can
    /// come into the drawing at all, the others lying wholly outside the depth it looks through:
    /// a plan of one storey does not go through the triangles of the whole building. `None`: all.
    pub near: Option<&'a [Vec<std::ops::Range<usize>>]>,
    /// The triangles of floors laid of parts, by their layer and first vertex: a structural plan draws none of their covered edges
    /// dashed (the cores of a slab, its foot), only what carries them.
    pub floors: Option<&'a (dyn Fn(usize, u32) -> bool + Sync)>,
    /// Whether it draws the edges of those floors that are seen: their joints.
    pub joints: bool,
    /// The triangles, by their layer and first vertex, that cover what lies behind them and whose
    /// own edges are not drawn: the drawing has a sign in place of them. `None`: none.
    pub bare: Option<&'a (dyn Fn(usize, u32) -> bool + Sync)>,
}

/// Hides no triangle.
fn none_hidden(_: usize, _: u32) -> bool {
    false
}

impl<'a> Shown<'a> {
    /// The layers that are on, with no element hidden.
    pub fn layers(layers: &'a [bool]) -> Self {
        Shown { layers, hidden: &none_hidden, faint: None, pieces: None, inks: None, near: None, floors: None, joints: true, bare: None }
    }

    /// Every layer, with no element hidden.
    pub fn all() -> Self {
        Self::layers(&[])
    }

    /// Whether layer `i` is on.
    pub fn on(&self, i: usize) -> bool {
        self.layers.get(i).copied().unwrap_or(true)
    }

    /// The triangles of layer `i` that can come into the drawing, each with its number.
    pub fn faces(self, i: usize, layer: &Layer<'a>) -> impl Iterator<Item = (usize, &'a [u32])> + use<'a> {
        let indices = layer.indices;
        let near = self.near.and_then(|n| n.get(i));
        let all = near.is_none().then_some(0..indices.len());
        all.into_iter().chain(near.into_iter().flatten().cloned()).flat_map(move |r| {
            let first = r.start / 3;
            indices.get(r).unwrap_or_default().chunks_exact(3).enumerate().map(move |(k, t)| (first + k, t))
        })
    }

    /// Whether what starts at index `first` of layer `i` can come into the drawing.
    fn reaches(&self, i: usize, first: usize) -> bool {
        self.near.and_then(|n| n.get(i)).is_none_or(|n| n.get(n.partition_point(|r| r.end <= first)).is_some_and(|r| r.start <= first))
    }
}

/// The stretches of the triangles of each layer (see [`Shown::near`]) without the elements that
/// lie wholly under `low` or over `high`, by the heights `of` gives an element; one without
/// bounds, and what is of no element, is always among them.
pub fn between(scene: &Scene, of: impl Fn(u64) -> Option<[f32; 2]>, low: f32, high: f32) -> Vec<Vec<std::ops::Range<usize>>> {
    // (an element that only touches the depth may still give a line on it)
    let (low, high) = (low.min(high) - 0.01, low.max(high) + 0.01);
    scene
        .layers
        .iter()
        .map(|layer| {
            let mut near: Vec<std::ops::Range<usize>> = Vec::new();
            let mut at = 0;
            for &(id, first, count) in layer.elements {
                let (first, end) = (first as usize, (first + count) as usize);
                if first % 3 != 0 || count % 3 != 0 || first < at {
                    return std::iter::once(0..layer.indices.len()).collect();
                }
                let far = of(id).is_some_and(|[foot, top]| top < low || foot > high);
                // what lies before it and is of no element, and itself
                let to = if far { first } else { end };
                if to > at {
                    match near.last_mut() {
                        Some(last) if last.end == at => last.end = to,
                        _ => near.push(at..to),
                    }
                }
                at = end;
            }
            if layer.indices.len() > at {
                match near.last_mut() {
                    Some(last) if last.end == at => last.end = layer.indices.len(),
                    _ => near.push(at..layer.indices.len()),
                }
            }
            near
        })
        .collect()
}

/// A floor plan's drawing: the cut at `high` and the edges seen from above between `low` and
/// `high`, of what is `shown`, left out where something nearer the cut covers them.
pub fn plan_at<S>(scene: &Scene, shown: Shown, low: f32, high: f32) -> Cut<S> {
    let (below, mut cut) = crate::parallel::both(|| seen_between(scene, shown, high - low, move |p| [p[0], p[1], high - p[2]]), || cut_at(scene, shown, high));
    cut.below = below;
    part(&mut cut, scene, shown, move |p| [p[0], p[1], high - p[2]], high - low, None);
    cut.extent = extent(drawn(&cut));
    cut
}

/// A structural plan's drawing: a floor plan's, with the edges something nearer the cut covers
/// (the piles and beams under a floor) kept apart, to draw dashed.
pub fn structural_at<S>(scene: &Scene, shown: Shown, low: f32, high: f32) -> Cut<S> {
    let map = move |p: [f32; 3]| [p[0], p[1], high - p[2]];
    let depth = high - low;
    let floor = |l: usize, v: u32| shown.floors.is_some_and(|of| of(l, v));
    let carrying = |l: usize, v: u32| floor(l, v) || (shown.hidden)(l, v);
    let laid = |l: usize, v: u32| !floor(l, v) || (shown.hidden)(l, v);
    let floors = shown.floors.is_some();
    let ((edges, joints), (mut cut, faces)) = crate::parallel::both(
        || {
            let joints = if floors && shown.joints { feature_edges(scene, Shown { hidden: &laid, ..shown }, map, 0.0, depth) } else { Vec::new() };
            (feature_edges(scene, if floors { Shown { hidden: &carrying, ..shown } } else { shown }, map, 0.0, depth), joints)
        },
        || {
            let faces: Vec<[[f32; 3]; 3]> = triangles(scene, shown)
                .map(|t| t.map(map))
                .filter(|c| c[0][2].max(c[1][2]).max(c[2][2]) > 0.0 && c[0][2].min(c[1][2]).min(c[2][2]) < depth)
                .collect();
            (cut_at(scene, shown, high), faces)
        },
    );
    let (mut seen, covered) = sorted(&faces, &edges);
    seen.extend(sorted(&faces, &joints).0);
    cut.below = seen;
    // a covered edge under a line already drawn (a seen one, or another covered one: the top and
    // the foot of a pile) is left out
    let mut drawn = Lines::default();
    for s in &cut.below {
        drawn.add(*s);
    }
    for s in covered {
        if !drawn.has(&s) {
            drawn.add(s);
            cut.hidden.push(s);
        }
    }
    part(&mut cut, scene, shown, map, depth, None);
    cut.extent = extent(self::drawn(&cut));
    cut
}

/// Sets apart what the view draws faint and what it draws in an ink of its own (see
/// [`Shown::inks`]): the lines of `cut` (in the frame `map` gives, its third coordinate the
/// depth from the cut, down to `depth`) that lie on an edge or a cut of such an element and on
/// none of another, and the cut faces of the faint elements. A faint element's covered edges are
/// not drawn dashed. `edges`: the edges of the faint elements and of the others, where known.
fn part<S>(cut: &mut Cut<S>, scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Copy + Sync + Send, depth: f32, edges: Option<[Vec<[[f32; 3]; 2]>; 2]>) {
    part_faint(cut, scene, shown, map, depth, edges);
    let Some((of, inks)) = shown.inks else { return };
    for (k, &(on_cut, beyond)) in inks.iter().enumerate() {
        let mine = move |l: usize, v: u32| of(l, v) == Some(k);
        let [(my_edges, other_edges), (my_cuts, other_cuts)] = lines_of(scene, Shown { faint: Some(&mine), ..shown }, map, depth, None);
        // a pen that changes nothing leaves its lines where they are
        let segments = if on_cut.is_empty() { Vec::new() } else { apart(&mut cut.segments, &my_cuts, &other_cuts) };
        let below = if beyond.is_empty() { Vec::new() } else { apart(&mut cut.below, &my_edges, &other_edges) };
        for (ink, is_cut, lines) in [(on_cut, true, segments), (beyond, false, below)] {
            if !lines.is_empty() {
                cut.inked.push(Inked { ink, cut: is_cut, lines });
            }
        }
    }
}

/// The lines of `all` that lie on `on` and not on `off`, taken out of it.
fn apart(all: &mut Vec<Segment>, on: &Lines, off: &Lines) -> Vec<Segment> {
    let (taken, kept): (Vec<Segment>, Vec<Segment>) = std::mem::take(all).into_iter().partition(|s| on.has(s) && !off.has(s));
    *all = kept;
    taken
}

/// The edges (as given, else found here) and the cuts of the triangles `shown.faint` takes, and
/// those of the others: [(edges of them, of the others), (cuts of them, of the others)].
fn lines_of(scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Copy + Sync + Send, depth: f32, edges: Option<[Vec<[[f32; 3]; 2]>; 2]>) -> [(Lines, Lines); 2] {
    let Some(faint) = shown.faint else { return Default::default() };
    let [of_faint, of_plain] = edges.unwrap_or_else(|| {
        let [_, of_faint, of_plain] = feature_edges_apart(scene, shown, map, 0.0, depth, true);
        [of_faint, of_plain]
    });
    let filed = |edges: Vec<[[f32; 3]; 2]>| {
        let mut lines = Lines::default();
        edges.into_iter().filter_map(flat).for_each(|e| lines.add(e));
        lines
    };
    let (faint_edges, plain_edges) = (filed(of_faint), filed(of_plain));
    let (mut faint_cuts, mut plain_cuts) = (Lines::default(), Lines::default());
    for (i, layer) in scene.layers.iter().enumerate().filter(|(i, l)| !l.points && shown.on(*i)) {
        let p = layer.positions;
        let corner = |k: u32| p.get(k as usize * 3..k as usize * 3 + 3).map(|v| [v[0], v[1], v[2]]);
        for (_, t) in shown.faces(i, layer).filter(|(_, t)| !(shown.hidden)(i, t[0])) {
            let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2])) else { continue };
            if let Some(s) = cross([a, b, c].map(map), 0.0) {
                if faint(i, t[0]) { &mut faint_cuts } else { &mut plain_cuts }.add(s);
            }
        }
    }
    [(faint_edges, plain_edges), (faint_cuts, plain_cuts)]
}

/// Sets apart what the view draws faint (see [`part`]).
fn part_faint<S>(cut: &mut Cut<S>, scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Copy + Sync + Send, depth: f32, edges: Option<[Vec<[[f32; 3]; 2]>; 2]>) {
    let Some(faint) = shown.faint else { return };
    // the edges and the cuts of the faint elements alone and of the others alone
    let [(faint_edges, plain_edges), (faint_cuts, plain_cuts)] = lines_of(scene, shown, map, depth, edges);
    cut.faint_segments = apart(&mut cut.segments, &faint_cuts, &plain_cuts);
    cut.faint_below = apart(&mut cut.below, &faint_edges, &plain_edges);
    cut.faint_hidden = apart(&mut cut.hidden, &faint_edges, &plain_edges);
    // the first vertex of each element cut
    let cut_ones: std::collections::HashSet<(usize, u64)> = cut.fills.iter().filter_map(|f| Some((f.layer, f.element?))).collect();
    let mut firsts: HashMap<(usize, u64), u32> = HashMap::new();
    for (l, layer) in scene.layers.iter().enumerate() {
        for &(id, first, _) in layer.elements.iter().filter(|e| cut_ones.contains(&(l, e.0))) {
            if let Some(v) = layer.indices.get(first as usize) {
                firsts.entry((l, id)).or_insert(*v);
            }
        }
    }
    for fill in &mut cut.fills {
        // by the first vertex of the element
        let first = fill.element.and_then(|id| firsts.get(&(fill.layer, id)).copied());
        fill.faint = first.is_some_and(|v| faint(fill.layer, v));
    }
}

/// Segments joined end to end into runs, so a dashed line runs on round a curve drawn as many
/// short pieces (a pile's outline) instead of starting a dash on every piece. Ends nearer than a
/// tenth of a millimetre meet; a run that branches goes on along one branch, the rest start runs
/// of their own.
pub fn chained(segments: &[Segment]) -> Vec<Vec<[f32; 2]>> {
    let key = |p: [f32; 2]| ((p[0] * 1e4).round() as i64, (p[1] * 1e4).round() as i64);
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in segments.iter().enumerate() {
        at.entry(key(s[0])).or_default().push(i);
        at.entry(key(s[1])).or_default().push(i);
    }
    let mut used = vec![false; segments.len()];
    // the next unused segment at `p`, and its other end
    let next = |p: [f32; 2], used: &mut Vec<bool>| {
        let i = at.get(&key(p))?.iter().copied().find(|&i| !used[i])?;
        used[i] = true;
        let s = segments[i];
        Some(if key(s[0]) == key(p) { s[1] } else { s[0] })
    };
    let mut runs = Vec::new();
    for i in 0..segments.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut run = vec![segments[i][0], segments[i][1]];
        // on from its end, then back from its start
        while let Some(p) = next(*run.last().unwrap(), &mut used) {
            run.push(p);
        }
        let mut back = Vec::new();
        while let Some(p) = next(*back.last().unwrap_or(&run[0]), &mut used) {
            back.push(p);
        }
        back.reverse();
        back.extend(run);
        runs.push(back);
    }
    runs
}

/// Gives `each` the squares, `side` metres wide, that a segment passes through or comes within
/// `margin` of. Only those, not all of the rectangle round it: what stands askew on the axes would
/// be filed far and wide. False, with nothing given, for one that passes too many to go through.
fn passes(s: &Segment, side: f64, margin: f64, mut each: impl FnMut((i32, i32))) -> bool {
    let [a, b] = s.map(|p| p.map(f64::from));
    // along x as far as it reaches
    let (a, b) = if a[0] <= b[0] { (a, b) } else { (b, a) };
    let cell = |v: f64| (v / side).floor() as i32;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    // (a place that is no number, or beyond all measure, as well)
    let measured = dx / side < 2000.0 && dy.abs() / side < 2000.0 && a.iter().chain(&b).all(|v| v.abs() / side < 1e9);
    if !measured {
        return false;
    }
    for x in cell(a[0] - margin)..=cell(b[0] + margin) {
        // its part in this column, a margin wider at either side
        let at = |edge: i32, by: f64| if dx > 0.0 { ((edge as f64 * side + by - a[0]) / dx).clamp(0.0, 1.0) } else { f64::from(by > 0.0) };
        let (p, q) = (a[1] + at(x, -margin) * dy, a[1] + at(x + 1, margin) * dy);
        for y in cell(p.min(q) - margin)..=cell(p.max(q) + margin) {
            each((x, y));
        }
    }
    true
}

/// Lines by the square metre they pass through, to find the ones a line lies on.
#[derive(Default)]
struct Lines {
    cells: HashMap<(i32, i32), Vec<Segment>>,
    /// The ones too long to file under every cell they pass.
    long: Vec<Segment>,
}

impl Lines {
    /// A line lies on another when both its ends are this near it (metres).
    const NEAR: f32 = 0.01;

    fn add(&mut self, s: Segment) {
        // (a hair wider than what is near, for the rounding)
        if !passes(&s, 1.0, f64::from(Self::NEAR) * 1.1, |cell| self.cells.entry(cell).or_default().push(s)) {
            self.long.push(s);
        }
    }

    /// Whether `s` lies on a line added before.
    fn has(&self, s: &Segment) -> bool {
        let near = |p: [f32; 2], [a, b]: &Segment| {
            let (d, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let t = ((v[0] * d[0] + v[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
            (v[0] - t * d[0]).hypot(v[1] - t * d[1]) <= Self::NEAR
        };
        let middle = [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0];
        let here = self.cells.get(&(middle[0].floor() as i32, middle[1].floor() as i32));
        here.into_iter().flatten().chain(&self.long).any(|other| near(s[0], other) && near(s[1], other))
    }
}

/// A reflected ceiling plan's drawing: the cut at `low` and the edges seen from below between
/// `low` and `high`, of what is `shown`, left out where something nearer the cut covers them,
/// laid out as a floor plan (x, y as seen from above).
pub fn ceiling_at<S>(scene: &Scene, shown: Shown, low: f32, high: f32) -> Cut<S> {
    let mut cut = cut_at(scene, shown, low);
    cut.below = seen_between(scene, shown, high - low, move |p| [p[0], p[1], p[2] - low]);
    part(&mut cut, scene, shown, move |p| [p[0], p[1], p[2] - low], high - low, None);
    cut.extent = extent(drawn(&cut));
    cut
}

/// The outlines and creases of what is shown, in the frame `map` gives (its third coordinate the
/// depth from the cut), between the cut and `depth`: the parts no triangle nearer the cut covers.
fn seen_between(scene: &Scene, shown: Shown, depth: f32, map: impl Fn([f32; 3]) -> [f32; 3] + Copy + Sync + Send) -> Vec<Segment> {
    let (faces, edges) = crate::parallel::both(
        || {
            let faces: Vec<[[f32; 3]; 3]> = triangles(scene, shown)
                .map(|t| t.map(map))
                .filter(|c| c[0][2].max(c[1][2]).max(c[2][2]) > 0.0 && c[0][2].min(c[1][2]).min(c[2][2]) < depth)
                .collect();
            faces
        },
        || feature_edges(scene, shown, map, 0.0, depth),
    );
    visible(&faces, &edges)
}

/// The outlines and creases of the triangles between `low` and `high`, clipped to that range and
/// seen from above; an edge seen end on (a vertical one) gives nothing.
pub fn edges_between(scene: &Scene, shown: Shown, low: f32, high: f32) -> Vec<Segment> {
    feature_edges(scene, shown, |p| p, low, high).into_iter().filter_map(flat).collect()
}

/// An edge seen along its third coordinate: nothing when it is seen end on.
fn flat([a, b]: [[f32; 3]; 2]) -> Option<Segment> {
    ((b[0] - a[0]).hypot(b[1] - a[1]) > 1e-4).then_some([[a[0], a[1]], [b[0], b[1]]])
}

/// The corners of each triangle that is shown.
fn triangles<'a>(scene: &'a Scene<'a>, shown: Shown<'a>) -> impl Iterator<Item = [[f32; 3]; 3]> + 'a {
    scene.layers.iter().enumerate().filter(move |(i, l)| !l.points && shown.on(*i)).flat_map(move |(i, layer)| {
        let p = layer.positions;
        shown.faces(i, layer).filter(move |(_, t)| !(shown.hidden)(i, t[0])).filter_map(move |(_, t)| {
            let corner = |k: u32| p.get(k as usize * 3..k as usize * 3 + 3).map(|v| [v[0], v[1], v[2]]);
            Some([corner(t[0])?, corner(t[1])?, corner(t[2])?])
        })
    })
}

/// The outlines and creases of the triangles shown in the frame `map` gives (its third
/// coordinate the depth), clipped to `low` ≤ depth ≤ `high`.
fn feature_edges(scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Sync, low: f32, high: f32) -> Vec<[[f32; 3]; 2]> {
    let [all, ..] = feature_edges_apart(scene, shown, map, low, high, false);
    all
}

/// A hasher for the keys of edges (whole numbers): mixing them is enough, and several times as
/// fast as the standard one on the millions of edges of a large model.
#[derive(Default)]
struct Mix(u64);

impl std::hash::Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_i64(&mut self, v: i64) {
        self.write_u64(v as u64);
    }

    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
}

/// What the faces round an edge are to each other, whichever way round the file gives each of
/// them: a normal is taken as if its triangle ran along the edge one way, so of two triangles
/// that go on in one plane the two are opposite, and of two that lie on each other alike.
#[derive(Clone, Copy, Default)]
struct Meeting {
    /// The normal of the first face.
    first: [f32; 3],
    faces: u32,
    seen: u8,
}

impl Meeting {
    /// Two faces meet in a crease.
    const SHARP: u8 = 1;
    /// A face goes on in the plane of the first, on the other side of the edge.
    const GOES_ON: u8 = 2;
    /// Two faces lie on one side of the edge as it is drawn: a body turns away there.
    const ONE_SIDE: u8 = 4;
    /// And two on either side of it.
    const BOTH_SIDES: u8 = 8;

    fn add(&mut self, n: [f32; 3], crease: f32) {
        self.faces += 1;
        if self.faces == 1 {
            self.first = n;
            return;
        }
        let alike = self.first[0] * n[0] + self.first[1] * n[1] + self.first[2] * n[2];
        if alike.abs() < crease {
            self.seen |= Self::SHARP;
        } else if alike < 0.0 {
            self.seen |= Self::GOES_ON;
        }
        // a face seen edge on (a vertical wall) is on neither side
        let across = self.first[2] * n[2];
        if across > SIDE * SIDE {
            self.seen |= Self::ONE_SIDE;
        } else if across < -SIDE * SIDE {
            self.seen |= Self::BOTH_SIDES;
        }
    }

    /// Whether it is drawn: the border of a face (given once or more), a crease, or the outline
    /// of a rounded body that has no crease.
    fn is_edge(self) -> bool {
        let is = |what: u8| self.seen & what != 0;
        self.faces > 0 && (is(Self::SHARP) || !is(Self::GOES_ON) || is(Self::ONE_SIDE) && !is(Self::BOTH_SIDES))
    }
}

/// [`feature_edges`] of all triangles shown and, with `apart` and where the view draws elements
/// faint, of the faint ones alone and of the others alone (else those two are empty): found in
/// one walk over the triangles, each edge keeping what it is among each of the three.
fn feature_edges_apart(scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Sync, low: f32, high: f32, apart: bool) -> [Vec<[[f32; 3]; 2]>; 3] {
    // edges by their ends rounded to 0.1 mm, so faces that do not share vertices still meet
    let key = |p: [f32; 3]| p.map(|v| (v * 1e4).round() as i64);
    let crease = CREASE_DEGREES.to_radians().cos();
    let faint = shown.faint.filter(|_| apart);
    // per edge its ends and, among all faces, the faint ones and the others: what the faces on it are
    type Edge = ([f32; 3], [f32; 3], [Meeting; 3]);
    // a large model is walked by several threads, each keeping the edges of its own share
    let shares: Vec<u64> = (0..if scene.triangle_count() > 20_000 { 8 } else { 1 }).collect();
    let share_of = |(a, b): &([i64; 3], [i64; 3])| {
        let mut mix = Mix::default();
        a.iter().chain(b).for_each(|v| std::hash::Hasher::write_i64(&mut mix, *v));
        (mix.0 >> 32) % shares.len() as u64
    };
    let walk = |share: u64| {
    let mut edges: HashMap<([i64; 3], [i64; 3]), Edge, std::hash::BuildHasherDefault<Mix>> = HashMap::default();
    for (i, layer) in scene.layers.iter().enumerate().filter(|(i, l)| !l.points && shown.on(*i)) {
        let p = layer.positions;
        let corner = |k: u32| p.get(k as usize * 3..k as usize * 3 + 3).map(|v| [v[0], v[1], v[2]]);
        for (_, t) in shown.faces(i, layer).filter(|(_, t)| !(shown.hidden)(i, t[0]) && !shown.bare.is_some_and(|bare| bare(i, t[0]))) {
            let (Some(c0), Some(c1), Some(c2)) = (corner(t[0]), corner(t[1]), corner(t[2])) else { continue };
            let c = [c0, c1, c2].map(&map);
            let (lo, hi) = (c[0][2].min(c[1][2]).min(c[2][2]), c[0][2].max(c[1][2]).max(c[2][2]));
            if hi < low || lo > high {
                continue;
            }
            let keys = c.map(key);
            let ids = [0, 1, 2].map(|k| {
                let (ka, kb) = (keys[k], keys[(k + 1) % 3]);
                if ka <= kb { (ka, kb) } else { (kb, ka) }
            });
            let mine = ids.map(|id| share_of(&id) == share);
            if !mine.contains(&true) {
                continue;
            }
            let (u, v) = (sub(c[1], c[0]), sub(c[2], c[0]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len <= 1e-12 {
                continue;
            }
            let n = n.map(|x| x / len);
            // which of the two it is a face of besides all
            let own = faint.map(|faint| if faint(i, t[0]) { 1 } else { 2 });
            // (a side whose ends fall together is no edge: its key would gather unlike ones)
            for k in (0..3).filter(|k| mine[*k] && ids[*k].0 != ids[*k].1) {
                let (a, b) = (c[k], c[(k + 1) % 3]);
                let along = keys[k] == ids[k].0;
                let entry = edges.entry(ids[k]).or_insert((a, b, [Meeting::default(); 3]));
                for among in std::iter::once(0).chain(own) {
                    entry.2[among].add(if along { n } else { n.map(|x| -x) }, crease);
                }
            }
        }
    }
    let mut out: [Vec<[[f32; 3]; 2]>; 3] = Default::default();
    for (a, b, among) in edges.into_values() {
        // the part of the edge between low and high
        let (za, zb) = (a[2], b[2]);
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        if (za - zb).abs() > 1e-9 {
            let (ta, tb) = ((low - za) / (zb - za), (high - za) / (zb - za));
            t0 = t0.max(ta.min(tb));
            t1 = t1.min(ta.max(tb));
        } else if za < low || za > high {
            continue;
        }
        if t0 >= t1 {
            continue;
        }
        let at = |t: f32| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), a[2] + t * (b[2] - a[2])];
        for (k, _) in among.iter().enumerate().filter(|(_, round)| round.is_edge()) {
            out[k].push([at(t0), at(t1)]);
        }
    }
    out
    };
    let (seams, walked) = crate::parallel::both(
        || seams(scene, shown, &map),
        || crate::parallel::stretches(&shares, 1, |mine| mine.iter().map(|share| walk(*share)).collect::<Vec<_>>()),
    );
    let mut out: [Vec<[[f32; 3]; 2]>; 3] = Default::default();
    for part in walked.into_iter().flatten() {
        for (all, some) in out.iter_mut().zip(part) {
            all.extend(some);
        }
    }
    // the seams between joined elements are no edges
    out.map(|edges| without_seams(edges, &seams))
}

/// A straight line in space, to find the edges that lie on one line: its direction (turned one
/// way) and its point nearest the origin, both rounded to a millimetre.
type LineKey = ([i32; 3], [i32; 3]);

/// The line an edge lies on, its direction, and where along it the edge starts and ends.
fn line_of(a: [f32; 3], b: [f32; 3]) -> Option<(LineKey, [f32; 3], f32, f32)> {
    let d = sub(b, a);
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if length < 1e-4 {
        return None;
    }
    let mut d = d.map(|v| v / length);
    // one way round, whichever way the edge runs
    if d.iter().find(|v| v.abs() > 1e-4).is_some_and(|v| *v < 0.0) {
        d = d.map(|v| -v);
    }
    let dot = |p: [f32; 3]| p[0] * d[0] + p[1] * d[1] + p[2] * d[2];
    let (s, e) = (dot(a), dot(b));
    let foot = [a[0] - d[0] * s, a[1] - d[1] * s, a[2] - d[2] * s];
    let round = |p: [f32; 3]| p.map(|v| (v * 1e3).round() as i32);
    Some(((round(d), round(foot)), d, s.min(e), s.max(e)))
}

/// The seams between joined elements: the stretches of line where an edge of one element lies on
/// an edge of another of the same piece and, their faces against each other left aside, the
/// faces round it lie in one plane: a wall standing flush on a floor, two beams of one height
/// side by side. Per line, the stretches along it. In the frame `map` gives.
fn seams(scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Sync) -> HashMap<LineKey, Vec<(f32, f32)>> {
    let Some(pieces) = shown.pieces else { return HashMap::new() };
    let flat = CREASE_DEGREES.to_radians().cos();
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // per line: the edges on it, each with its piece, its element, its stretch and its faces
    let mut on: HashMap<LineKey, Vec<(u32, u64, f32, f32, Vec<[f32; 3]>)>> = HashMap::new();
    let key = |p: [f32; 3]| p.map(|v| (v * 1e4).round() as i64);
    for (i, layer) in scene.layers.iter().enumerate().filter(|(i, l)| !l.points && shown.on(*i)) {
        let p = layer.positions;
        for &(id, first, count) in layer.elements {
            let Some(&piece) = pieces.get(&id).filter(|_| shown.reaches(i, first as usize)) else { continue };
            let Some(indices) = layer.indices.get(first as usize..(first + count) as usize) else { continue };
            if indices.first().is_some_and(|v| (shown.hidden)(i, *v)) {
                continue;
            }
            // the element's own edges with the normals of their faces
            let mut edges: HashMap<([i64; 3], [i64; 3]), ([f32; 3], [f32; 3], Vec<[f32; 3]>)> = HashMap::new();
            for t in indices.chunks_exact(3) {
                let corner = |k: u32| p.get(k as usize * 3..k as usize * 3 + 3).map(|v| map([v[0], v[1], v[2]]));
                let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2])) else { continue };
                let (u, v) = (sub(b, a), sub(c, a));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let len = dot(n, n).sqrt();
                if len <= 1e-12 {
                    continue;
                }
                let n = n.map(|x| x / len);
                for (a, b) in [(a, b), (b, c), (c, a)] {
                    let (ka, kb) = (key(a), key(b));
                    edges.entry(if ka <= kb { (ka, kb) } else { (kb, ka) }).or_insert_with(|| (a, b, Vec::new())).2.push(n);
                }
            }
            for (a, b, normals) in edges.into_values() {
                // an edge within a flat face is none
                if normals.len() == 2 && dot(normals[0], normals[1]) >= flat {
                    continue;
                }
                if let Some((line, _, from, to)) = line_of(a, b) {
                    on.entry(line).or_default().push((piece, id, from, to, normals));
                }
            }
        }
    }
    let mut out: HashMap<LineKey, Vec<(f32, f32)>> = HashMap::new();
    for (line, edges) in on {
        let mut ends: Vec<f32> = edges.iter().flat_map(|e| [e.2, e.3]).collect();
        ends.sort_by(f32::total_cmp);
        ends.dedup_by(|a, b| *a - *b < 1e-3);
        for stretch in ends.windows(2) {
            // the faces each element has round this stretch: a side cut in pieces (a wall with a
            // slot) has its edge in other pieces than the side next to it
            let middle = (stretch[0] + stretch[1]) / 2.0;
            let mut round: Vec<(u32, u64, Vec<[f32; 3]>)> = Vec::new();
            for (piece, id, _, _, normals) in edges.iter().filter(|e| e.2 < middle && middle < e.3) {
                let at = round.iter().position(|r| r.1 == *id).unwrap_or_else(|| {
                    round.push((*piece, *id, Vec::new()));
                    round.len() - 1
                });
                for n in normals {
                    if !round[at].2.iter().any(|m| dot(*n, *m) >= flat) {
                        round[at].2.push(*n);
                    }
                }
            }
            let joined = round.iter().enumerate().any(|(k, (piece, _, normals))| {
                round[k + 1..].iter().any(|(other_piece, _, other_normals)| {
                    if piece != other_piece {
                        return false;
                    }
                    // the faces that lie against each other fall away; what is left must be one plane
                    let mut left: Vec<[f32; 3]> = normals.clone();
                    let mut theirs: Vec<[f32; 3]> = other_normals.clone();
                    left.retain(|n| match theirs.iter().position(|m| dot(*n, *m) <= -flat) {
                        Some(at) => {
                            theirs.swap_remove(at);
                            false
                        }
                        None => true,
                    });
                    left.extend(theirs);
                    left.len() < normals.len() + other_normals.len() && left.iter().all(|n| dot(*n, left[0]) >= flat)
                })
            });
            if joined {
                out.entry(line).or_default().push((stretch[0], stretch[1]));
            }
        }
    }
    out
}

/// The edges without their stretches along the seams.
fn without_seams(edges: Vec<[[f32; 3]; 2]>, seams: &HashMap<LineKey, Vec<(f32, f32)>>) -> Vec<[[f32; 3]; 2]> {
    if seams.is_empty() {
        return edges;
    }
    let mut out = Vec::with_capacity(edges.len());
    for [a, b] in edges {
        let Some((line, d, from, to)) = line_of(a, b) else { continue };
        let Some(gaps) = seams.get(&line) else {
            out.push([a, b]);
            continue;
        };
        let mut gaps: Vec<(f32, f32)> = gaps.iter().copied().filter(|(s, e)| *e > from && *s < to).collect();
        gaps.sort_by(|x, y| x.0.total_cmp(&y.0));
        // a point of the line by its place along it
        let s0 = a[0] * d[0] + a[1] * d[1] + a[2] * d[2];
        let at = |s: f32| {
            let t = s - s0;
            [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t]
        };
        let mut start = from;
        for (s, e) in gaps {
            if s - start > 1e-3 {
                out.push([at(start), at(s)]);
            }
            start = start.max(e);
        }
        if to - start > 1e-3 {
            out.push([at(start), at(to)]);
        }
    }
    out
}



/// An isometric view's drawing in hidden lines, in the frame of its origin, u and v and looking
/// along `looks`: the outlines and creases of what is shown, left out where something nearer
/// covers them.
pub fn isometric_at<S>(scene: &Scene, shown: Shown, frame: [[f64; 3]; 3], looks: [f64; 3]) -> Cut<S> {
    use glam::DVec3;
    let ([origin, u, v], f) = (frame.map(DVec3::from), DVec3::from(looks));
    // depths count from a plane in front of everything, so it cuts nothing
    let (lo, hi) = (scene.bounds.0.map(f64::from), scene.bounds.1.map(f64::from));
    let deep = (0..8).map(|k| (DVec3::from(std::array::from_fn(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] })) - origin).dot(f));
    let (near, far) = deep.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), d| (a.min(d), b.max(d)));
    if near > far {
        return Cut::default();
    }
    let map = move |p: [f32; 3]| {
        let p = DVec3::from(p.map(f64::from)) - origin;
        [p.dot(u) as f32, p.dot(v) as f32, (p.dot(f) - near + 1.0) as f32]
    };
    beyond_plane(scene, shown, map, far - near + 2.0)
}

/// The drawing of what is shown in the frame `map` gives (its third coordinate the depth): cut
/// at depth 0, and seen beyond it up to `depth`. A section and an elevation are this, with u
/// along their line, v up and the depth square to it.
pub fn beyond_plane<S>(scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3] + Copy + Sync + Send, depth: f64) -> Cut<S> {
    let mut segments = Vec::new();
    let mut beyond = Vec::new();
    let mut faces = Faces::default();
    // where the cut meets the terrain: a surface, that closes no face of its own
    let terrain: Vec<bool> = scene.layers.iter().map(|l| l.ground).collect();
    let mut ground: HashMap<(usize, Option<u64>), Vec<Segment>> = HashMap::new();
    for (key, part, t) in keyed(scene, shown) {
        let c = t.map(map);
        if let Some(segment) = cross(c, 0.0) {
            segments.push(segment);
            faces.add(key, part, segment);
            if terrain.get(key.0).copied().unwrap_or(false) {
                ground.entry(key).or_default().push(segment);
            }
        }
        let (near, far) = (c[0][2].min(c[1][2]).min(c[2][2]), c[0][2].max(c[1][2]).max(c[2][2]));
        if far > 0.0 && near < depth as f32 {
            beyond.push(c);
        }
    }
    // the edges of all that is shown, and of what is drawn faint and what is not apart
    let [edges, of_faint, of_plain] = feature_edges_apart(scene, shown, map, 0.0, depth as f32, true);
    let below = visible(&beyond, &edges);
    let extent = extent(segments.iter().chain(&below));
    let mut cut = Cut { segments, below, extent, fills: faces.fills(), ..Cut::default() };
    cut.fills.extend(earth(ground, &cut.fills, scene.earth));
    // the faces are drawn in this order: the earth first, behind all that stands in it
    cut.fills.sort_by_key(|f| (!terrain.get(f.layer).copied().unwrap_or(false), f.layer, f.element));
    part(&mut cut, scene, shown, map, depth as f32, Some([of_faint, of_plain]));
    cut
}

/// How far under its lowest cut point the earth of a cut terrain is drawn (metres), where the
/// file does not say down to what height.
pub const EARTH: f32 = 3.0;

/// The earth under the terrain a section cuts: per piece of terrain the face between its cut line
/// and its base (`base`: the height the file gives; else `EARTH` under the lowest point of that
/// line), to be hatched as what the terrain is made of. A terrain with a thickness closes a face of its own (it is among `closed`) and gets
/// none here.
fn earth(ground: HashMap<(usize, Option<u64>), Vec<Segment>>, closed: &[Fill], base: Option<f32>) -> Vec<Fill> {
    let mut fills = Vec::new();
    for ((layer, element), segments) in ground {
        if closed.iter().any(|f| f.layer == layer && f.element == element) {
            continue;
        }
        let base = base.unwrap_or_else(|| segments.iter().flatten().map(|p| p[1]).fold(f32::INFINITY, f32::min) - EARTH);
        // under each piece of the line a strip down to the base; a piece seen end on has none
        let mut loops: Vec<Vec<[f32; 2]>> = segments.iter().filter(|[a, b]| (a[0] - b[0]).abs() > 1e-5 && a[1].min(b[1]) > base).map(|&[a, b]| vec![a, b, [b[0], base], [a[0], base]]).collect();
        // a pit cut in the terrain (a building pad): between its two walls, which are seen end on,
        // the earth starts at their foot
        let mut walls: Vec<[f32; 2]> = segments.iter().filter(|[a, b]| (a[0] - b[0]).abs() <= 1e-5 && (a[1] - b[1]).abs() > 1e-5).map(|[a, b]| [a[0], a[1].min(b[1])]).collect();
        walls.sort_by(|a, b| a[0].total_cmp(&b[0]));
        walls.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-4);
        let covered = |u: f32| segments.iter().any(|[a, b]| (a[0] - b[0]).abs() > 1e-5 && u > a[0].min(b[0]) && u < a[0].max(b[0]));
        for pair in walls.windows(2) {
            let (left, right) = (pair[0], pair[1]);
            let foot = left[1].max(right[1]);
            if right[0] - left[0] > 1e-3 && foot > base && !covered((left[0] + right[0]) / 2.0) {
                loops.push(vec![[left[0], foot], [right[0], foot], [right[0], base], [left[0], base]]);
            }
        }
        if !loops.is_empty() {
            fills.push(Fill { layer, element, loops, ..Fill::default() });
        }
    }
    fills
}

#[cfg(test)]
mod earth_tests {
    use super::*;

    #[test]
    fn the_earth_under_a_pit_starts_at_the_foot_of_its_walls() {
        // terrain at 0 from 0 to 4 and from 6 to 10, a pit from 4 to 6 with walls down to -0.5
        let line = vec![[[0.0, 0.0], [4.0, 0.0]], [[4.0, 0.0], [4.0, -0.5]], [[6.0, -0.5], [6.0, 0.0]], [[6.0, 0.0], [10.0, 0.0]]];
        let ground: HashMap<(usize, Option<u64>), Vec<Segment>> = [((0, Some(1)), line)].into_iter().collect();
        let fills = earth(ground, &[], Some(-2.0));
        let loops = &fills[0].loops;
        assert_eq!(loops.len(), 3, "{loops:?}");
        // the strip under the pit: from its foot down to the base
        let pit = loops.iter().find(|l| l.iter().all(|p| p[0] >= 4.0 && p[0] <= 6.0)).expect("under the pit");
        let top = pit.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        assert!((top + 0.5).abs() < 1e-6, "{pit:?}");
        // a terrain without a pit has no such strip
        let plain: HashMap<(usize, Option<u64>), Vec<Segment>> = [((0, Some(1)), vec![[[0.0, 0.0], [10.0, 0.0]]])].into_iter().collect();
        assert_eq!(earth(plain, &[], Some(-2.0))[0].loops.len(), 1);
    }
}

/// The axes a 3D view is drawn along, from the direction it looks in: to the right and up on
/// the drawing, the vertical upright (a view straight down has north up).
pub fn view_axes(forward: [f32; 3]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let f = glam::Vec3::from(forward).try_normalize().unwrap_or(glam::Vec3::NEG_Z);
    let right = f.cross(glam::Vec3::Z).try_normalize().unwrap_or(glam::Vec3::X);
    (right.to_array(), right.cross(f).to_array(), f.to_array())
}

/// The box a 3D view is cut back to: its limits in a frame of its own, and the ways to and from it.
pub struct Clip<'a> {
    pub min: glam::Vec3,
    pub max: glam::Vec3,
    pub to_local: &'a dyn Fn(glam::Vec3) -> glam::Vec3,
    pub to_world: &'a dyn Fn(glam::Vec3) -> glam::Vec3,
}

/// A 3D view's drawing in hidden lines, in (u to the right, v up) of the view, metres: the
/// outlines and creases of what is shown, looked at along `forward` from far away (no
/// perspective), left out where something nearer covers them. With a section box, only what
/// lies in it, with the outlines of where it cuts.
pub fn view_at<S>(scene: &Scene, shown: Shown, forward: [f32; 3], clip: Option<&Clip>) -> Cut<S> {
    use glam::Vec3;
    let (right, up, f) = view_axes(forward);
    let (right, up, f) = (Vec3::from(right), Vec3::from(up), Vec3::from(f));
    // depths count from a plane in front of everything
    let (lo, hi) = scene.bounds;
    let corners = (0..8).map(|k| Vec3::new(if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }));
    let base = corners.map(|c| c.dot(f)).fold(f32::INFINITY, f32::min) - 1.0;
    let map = move |p: [f32; 3]| {
        let p = Vec3::from(p);
        [p.dot(right), p.dot(up), p.dot(f) - base]
    };
    let unmap = move |q: [f32; 3]| right * q[0] + up * q[1] + f * (q[2] + base);
    let mut faces: Vec<[[f32; 3]; 3]> = Vec::new();
    let mut edges = feature_edges(scene, shown, map, f32::NEG_INFINITY, f32::INFINITY);
    match clip {
        None => faces.extend(keyed(scene, shown).map(|(_, _, t)| t.map(map))),
        Some(clip) => {
            let (lo, hi) = (clip.min, clip.max);
            // a line's part in the box (the box's own coordinates)
            let within = |a: Vec3, z: Vec3| -> Option<(Vec3, Vec3)> {
                let (mut from, mut to) = (0.0f32, 1.0f32);
                for i in 0..3 {
                    let d = z[i] - a[i];
                    if d.abs() < 1e-9 {
                        if a[i] < lo[i] - 1e-5 || a[i] > hi[i] + 1e-5 {
                            return None;
                        }
                        continue;
                    }
                    let (s, t) = ((lo[i] - a[i]) / d, (hi[i] - a[i]) / d);
                    from = from.max(s.min(t));
                    to = to.min(s.max(t));
                }
                (to - from > 1e-6).then(|| (a + (z - a) * from, a + (z - a) * to))
            };
            let seen = |a: Vec3, z: Vec3| [map((clip.to_world)(a).to_array()), map((clip.to_world)(z).to_array())];
            edges = edges.into_iter().filter_map(|[a, z]| within((clip.to_local)(unmap(a)), (clip.to_local)(unmap(z))).map(|(a, z)| seen(a, z))).collect();
            for (_, _, t) in keyed(scene, shown) {
                let local = t.map(|p| (clip.to_local)(Vec3::from(p)));
                // the triangle's part in the box: cut back side by side
                let mut polygon: Vec<Vec3> = local.to_vec();
                for i in 0..3 {
                    for (limit, keep_above) in [(lo[i], true), (hi[i], false)] {
                        let inside = |p: Vec3| if keep_above { p[i] >= limit } else { p[i] <= limit };
                        let mut next = Vec::with_capacity(polygon.len() + 2);
                        for k in 0..polygon.len() {
                            let (a, z) = (polygon[k], polygon[(k + 1) % polygon.len()]);
                            if inside(a) {
                                next.push(a);
                            }
                            if inside(a) != inside(z) {
                                next.push(a + (z - a) * ((limit - a[i]) / (z[i] - a[i])));
                            }
                        }
                        polygon = next;
                    }
                }
                for k in 1..polygon.len().saturating_sub(1) {
                    faces.push([polygon[0], polygon[k], polygon[k + 1]].map(|p| map((clip.to_world)(p).to_array())));
                }
                // where a side of the box goes through it: the outline of the cut
                for i in 0..3 {
                    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                    for limit in [lo[i], hi[i]] {
                        let Some([a, z]) = cross(local.map(|p| [p[j], p[k], p[i]]), limit) else { continue };
                        let lift = |q: [f32; 2]| {
                            let mut p = Vec3::ZERO;
                            (p[j], p[k], p[i]) = (q[0], q[1], limit);
                            p
                        };
                        edges.extend(within(lift(a), lift(z)).map(|(a, z)| seen(a, z)));
                    }
                }
            }
        }
    }
    let below = visible(&faces, &edges);
    let extent = extent(below.iter());
    Cut { below, extent, ..Cut::default() }
}

/// How many pixels the longer side of a section's depth image has.
const DEPTH_PIXELS: f32 = 2048.0;

/// The parts of `edges` (u, v, depth) that no triangle of `faces` covers.
pub fn visible(faces: &[[[f32; 3]; 3]], edges: &[[[f32; 3]; 2]]) -> Vec<Segment> {
    sorted(faces, edges).0
}

/// The parts of `edges` (u, v, depth) that no triangle of `faces` covers, and the parts one does:
/// the faces are drawn into a depth image of their part beyond depth 0, and every edge is walked
/// through it.
fn sorted(faces: &[[[f32; 3]; 3]], edges: &[[[f32; 3]; 2]]) -> (Vec<Segment>, Vec<Segment>) {
    let corners = faces.iter().flatten().chain(edges.iter().flatten());
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for c in corners {
        lo = [lo[0].min(c[0]), lo[1].min(c[1])];
        hi = [hi[0].max(c[0]), hi[1].max(c[1])];
    }
    if !(lo[0] <= hi[0] && lo[1] <= hi[1]) {
        return (Vec::new(), Vec::new());
    }
    let pixel = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / DEPTH_PIXELS).max(1e-4);
    let (w, h) = (((hi[0] - lo[0]) / pixel) as usize + 2, ((hi[1] - lo[1]) / pixel) as usize + 2);
    let mut depth = vec![(f32::INFINITY, 0.0); w * h];
    // the nearest faces first, so that what lies wholly behind them (the cores of a floor under its
    // top, most of a building under its roof) is passed over without drawing it
    let near = |t: &[[f32; 3]; 3]| t[0][2].min(t[1][2]).min(t[2][2]);
    let mut order: Vec<(f32, u32)> = faces.iter().enumerate().map(|(k, t)| (near(t), k as u32)).collect();
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    // band by band, spread over the cores: each draws the rows of its own of every face
    crate::parallel::stretches_mut(&mut depth, w * Behind::SIDE, 200_000, |first, depth| {
        let rows = first / w..(first + depth.len()) / w;
        let from = [lo[0], lo[1] + rows.start as f32 * pixel];
        let mut behind = Behind::new(w, rows.len());
        let mut look = order.len() / 64;
        for (n, &(nearest, k)) in order.iter().enumerate() {
            if n == look && n > 0 {
                behind.look(depth, w);
                look *= 2;
            }
            let face = &faces[k as usize];
            let row = |v: f32| (v - lo[1]) / pixel;
            let (low, high) = (row(face[0][1].min(face[1][1]).min(face[2][1])), row(face[0][1].max(face[1][1]).max(face[2][1])));
            if high + 2.0 < rows.start as f32 || low - 2.0 > rows.end as f32 || behind.hides(face, nearest, from, pixel) {
                continue;
            }
            let polygon = in_front(face);
            for k in 1..polygon.len().saturating_sub(1) {
                draw_depth(depth, w, rows.clone(), lo, pixel, [polygon[0], polygon[k], polygon[k + 1]]);
            }
        }
    });
    // an edge lies on its own faces: it shows unless something is clearly nearer, which in a pixel
    // of a face that slopes is as much as the face falls in it
    let clear = |z: f32, x: usize, y: usize| {
        let (nearest, falls) = depth[y.min(h - 1) * w + x.min(w - 1)];
        z <= nearest + 0.02 + falls.min(4.0 * pixel)
    };
    // what is just nearer may lie beside the edge, in the same pixel (the pixels of a large building
    // are wide): then the edge is in the open on one side at least
    let shows = |p: [f32; 3]| {
        let (x, y) = (((p[0] - lo[0]) / pixel) as usize, ((p[1] - lo[1]) / pixel) as usize);
        let nearest = depth[y.min(h - 1) * w + x.min(w - 1)].0;
        clear(p[2], x, y) || (p[2] <= nearest + 0.02 + 4.0 * pixel && (clear(p[2], x + 1, y) || clear(p[2], x.saturating_sub(1), y) || clear(p[2], x, y + 1) || clear(p[2], x, y.saturating_sub(1))))
    };
    // each edge is walked by itself: spread over the cores
    let walked = crate::parallel::stretches(edges, 2000, |edges| {
    let (mut out, mut covered) = (Vec::new(), Vec::new());
    for &[a, b] in edges {
        let steps = (((b[0] - a[0]).hypot(b[1] - a[1]) / pixel * 1.5).ceil() as usize).max(1);
        let point = |k: usize| {
            let t = k as f32 / steps as f32;
            [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), a[2] + t * (b[2] - a[2])]
        };
        // the run being walked: where it began, and whether it is seen
        let mut run: Option<([f32; 3], bool)> = None;
        let mut last = a;
        for k in 0..=steps {
            let p = point(k);
            let seen = shows(p);
            match run {
                None => run = Some((p, seen)),
                Some((s, was)) if was != seen => {
                    if was { &mut out } else { &mut covered }.extend(flat([s, last]));
                    run = Some((last, seen));
                }
                _ => {}
            }
            last = p;
        }
        if let Some((s, was)) = run {
            if was { &mut out } else { &mut covered }.extend(flat([s, b]));
        }
    }
    (out, covered)
    });
    let (mut out, mut covered) = (Vec::new(), Vec::new());
    for (seen, not) in walked {
        out.extend(seen);
        covered.extend(not);
    }
    (out, covered)
}

/// The part of a triangle at depth 0 or more (a polygon of 0, 3 or 4 corners).
fn in_front(t: &[[f32; 3]; 3]) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(4);
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        if a[2] >= 0.0 {
            out.push(a);
        }
        if (a[2] >= 0.0) != (b[2] >= 0.0) {
            let s = a[2] / (a[2] - b[2]);
            out.push([a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1]), 0.0]);
        }
    }
    out
}

/// The farthest depth in each square of a depth image, to tell at a glance that a face lies behind
/// all that is drawn there.
struct Behind {
    farthest: Vec<f32>,
    across: usize,
    down: usize,
}

impl Behind {
    /// The side of a square (pixels).
    const SIDE: usize = 16;

    fn new(w: usize, h: usize) -> Self {
        let (across, down) = (w.div_ceil(Self::SIDE), h.div_ceil(Self::SIDE));
        Self { farthest: vec![f32::INFINITY; across * down], across, down }
    }

    /// Looks at the depth image, `w` wide, as it is now.
    fn look(&mut self, depth: &[(f32, f32)], w: usize) {
        self.farthest.fill(f32::NEG_INFINITY);
        for (y, row) in depth.chunks_exact(w).enumerate() {
            let squares = &mut self.farthest[y / Self::SIDE * self.across..][..self.across];
            for (square, cells) in squares.iter_mut().zip(row.chunks(Self::SIDE)) {
                *square = cells.iter().fold(*square, |far, c| far.max(c.0));
            }
        }
    }

    /// Whether a face, `nearest` its least depth, lies behind what is drawn wherever it is.
    fn hides(&self, face: &[[f32; 3]; 3], nearest: f32, lo: [f32; 2], pixel: f32) -> bool {
        let range = |axis: usize, most: usize| {
            let (a, b) = face.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), c| (a.min(c[axis]), b.max(c[axis])));
            let square = |v: f32| ((v - lo[axis]) / pixel / Self::SIDE as f32) as usize;
            // (a pixel wider: a face is drawn in the pixels its edges run through)
            square(a - pixel)..=square(b + pixel).min(most - 1)
        };
        let xs = range(0, self.across);
        range(1, self.down).all(|y| self.farthest[y * self.across..][xs.clone()].iter().all(|far| nearest > *far))
    }
}

/// Draws a triangle (u, v, depth) into `depth`, those `rows` of the depth image, keeping per pixel
/// the nearest depth and how much the face there falls over a pixel.
fn draw_depth(depth: &mut [(f32, f32)], w: usize, rows: std::ops::Range<usize>, lo: [f32; 2], pixel: f32, t: [[f32; 3]; 3]) {
    let px = t.map(|c| [(c[0] - lo[0]) / pixel, (c[1] - lo[1]) / pixel, c[2]]);
    let area = (px[1][0] - px[0][0]) * (px[2][1] - px[0][1]) - (px[2][0] - px[0][0]) * (px[1][1] - px[0][1]);
    if area.abs() < 1e-9 {
        return;
    }
    let x0 = px.iter().map(|c| c[0]).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize;
    let x1 = (px.iter().map(|c| c[0]).fold(f32::NEG_INFINITY, f32::max).ceil() as usize).min(w - 1);
    let y0 = px.iter().map(|c| c[1]).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize;
    let y1 = (px.iter().map(|c| c[1]).fold(f32::NEG_INFINITY, f32::max).ceil() as usize).min(rows.end - 1);
    let y0 = y0.max(rows.start);
    let (p, q) = (sub(px[1], px[0]), sub(px[2], px[0]));
    let falls = ((p[2] * q[1] - q[2] * p[1]) / area).abs() + ((q[2] * p[0] - p[2] * q[0]) / area).abs();
    let edge = |a: [f32; 3], b: [f32; 3], x: f32, y: f32| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
    // where the triangle is widest along x its rows are short: only the pixels between its sides in
    // a row are looked at (one more at either end, for the rounding)
    let span = |y: usize| {
        let (lo, hi) = (y as f32, y as f32 + 1.0);
        let (mut a, mut b) = (f32::INFINITY, f32::NEG_INFINITY);
        for k in 0..3 {
            let (p, q) = (px[k], px[(k + 1) % 3]);
            let (p, q) = if p[1] <= q[1] { (p, q) } else { (q, p) };
            if q[1] < lo || p[1] > hi {
                continue;
            }
            let at = |v: f32| if q[1] - p[1] < 1e-6 { p[0] } else { p[0] + ((v - p[1]) / (q[1] - p[1])).clamp(0.0, 1.0) * (q[0] - p[0]) };
            for x in [at(lo), at(hi)].into_iter().chain((q[1] - p[1] < 1e-6).then_some(q[0])) {
                a = a.min(x);
                b = b.max(x);
            }
        }
        (((a - 1.0).max(0.0) as usize).max(x0), ((b + 1.0).max(0.0) as usize).min(x1))
    };
    for y in y0..=y1 {
        let (from, to) = span(y);
        for x in from..=to {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (w0, w1, w2) = (edge(px[1], px[2], cx, cy) / area, edge(px[2], px[0], cx, cy) / area, edge(px[0], px[1], cx, cy) / area);
            if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                continue;
            }
            let z = w0 * px[0][2] + w1 * px[1][2] + w2 * px[2][2];
            let cell = &mut depth[(y - rows.start) * w + x];
            if z < cell.0 {
                *cell = (z, falls);
            }
        }
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// All the lines a cut draws solid: its cut lines and the edges beyond it, plain, faint and inked.
pub fn drawn<S>(cut: &Cut<S>) -> impl Iterator<Item = &Segment> {
    cut.segments.iter().chain(&cut.below).chain(&cut.faint_segments).chain(&cut.faint_below).chain(cut.inked.iter().flat_map(|i| &i.lines))
}

/// Lower left and upper right of segments.
pub fn extent<'a>(segments: impl Iterator<Item = &'a Segment>) -> Option<([f32; 2], [f32; 2])> {
    segments.flatten().fold(None, |e: Option<([f32; 2], [f32; 2])>, q| {
        Some(match e {
            None => (*q, *q),
            Some((lo, hi)) => ([lo[0].min(q[0]), lo[1].min(q[1])], [hi[0].max(q[0]), hi[1].max(q[1])]),
        })
    })
}

/// Cuts what is `shown` at height `z`. Point layers are left out.
pub fn cut_at<S>(scene: &Scene, shown: Shown, z: f32) -> Cut<S> {
    let mut segments = Vec::new();
    let mut faces = Faces::default();
    for (key, part, corners) in keyed(scene, shown) {
        if let Some(segment) = cross(corners, z) {
            segments.push(segment);
            faces.add(key, part, segment);
        }
    }
    let extent = extent(segments.iter());
    Cut { segments, extent, fills: faces.fills(), ..Cut::default() }
}

/// Lines nearer than this (metres) lie on each other: where two cut faces meet.
const MEET: f32 = 0.001;

/// The part of segment `e` that segment `f` lies on, as the stretch of `e` it covers (0 at its
/// start, 1 at its end); none when they do not lie on one line or share less than [`MEET`].
fn lies_on(e: &Segment, f: &Segment) -> Option<(f32, f32)> {
    let d = [e[1][0] - e[0][0], e[1][1] - e[0][1]];
    let length = d[0].hypot(d[1]);
    if length < MEET {
        return None;
    }
    let u = [d[0] / length, d[1] / length];
    let place = |p: [f32; 2]| {
        let v = [p[0] - e[0][0], p[1] - e[0][1]];
        ((v[0] * u[1] - v[1] * u[0]).abs() <= MEET).then_some((v[0] * u[0] + v[1] * u[1]) / length)
    };
    let (a, b) = (place(f[0])?, place(f[1])?);
    let (from, to) = (a.min(b).max(0.0), a.max(b).min(1.0));
    ((to - from) * length > MEET).then_some((from, to))
}

/// Segments, or rectangles, by the half metre squares they lie in, to find the ones near a segment.
#[derive(Default)]
struct Near {
    cells: HashMap<(i32, i32), Vec<usize>>,
    /// The ones too large to file under every square they lie in.
    long: Vec<usize>,
}

impl Near {
    /// How wide a square is (metres).
    const SIDE: f64 = 0.5;
    /// A rectangle in more squares than this is looked at for every segment.
    const MOST: i64 = 4096;

    /// (a hair wider than what meets, for the rounding)
    fn passed(s: &Segment, each: impl FnMut((i32, i32))) -> bool {
        passes(s, Self::SIDE, f64::from(MEET) * 1.1, each)
    }

    fn of<'a>(segments: impl Iterator<Item = &'a Segment>) -> Self {
        let mut near = Near::default();
        for (i, s) in segments.enumerate() {
            if !Self::passed(s, |cell| near.cells.entry(cell).or_default().push(i)) {
                near.long.push(i);
            }
        }
        near
    }

    /// Those of rectangles, each from its lower left to its upper right.
    fn within<'a>(rectangles: impl Iterator<Item = &'a Segment>) -> Self {
        let mut near = Near::default();
        let cell = |v: f32| (f64::from(v) / Self::SIDE).floor() as i64;
        for (i, [lo, hi]) in rectangles.enumerate() {
            let [(x0, x1), (y0, y1)] = [0, 1].map(|k| (cell(lo[k] - MEET), cell(hi[k] + MEET)));
            if (x1.saturating_sub(x0)).saturating_add(1).saturating_mul(y1.saturating_sub(y0).saturating_add(1)) > Self::MOST {
                near.long.push(i);
                continue;
            }
            for x in x0..=x1 {
                for y in y0..=y1 {
                    near.cells.entry((x as i32, y as i32)).or_default().push(i);
                }
            }
        }
        near
    }

    /// The ones that may lie on `s`, each once.
    fn to(&self, s: &Segment) -> Vec<usize> {
        let mut found = self.long.clone();
        if !Self::passed(s, |cell| found.extend(self.cells.get(&cell).into_iter().flatten())) {
            found.extend(self.cells.values().flatten());
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// Whether `q` lies in the face with these outlines, one within another being a hole.
fn in_face(loops: &[Vec<[f32; 2]>], q: [f32; 2]) -> bool {
    let mut inside = false;
    for l in loops {
        for k in 0..l.len() {
            let (a, b) = (l[k], l[(k + 1) % l.len()]);
            if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                inside = !inside;
            }
        }
    }
    inside
}

/// Leaves out the lines of the cut that run through another face of the same piece, where two of
/// them overlap (a floor whose edge reaches into a wall): only the outline of the two together
/// stays. What lies on a side of the other is for [`join`].
fn drop_inside<S>(cut: &mut Cut<S>, same: &dyn Fn(usize, usize) -> bool) {
    let bounds: Vec<Segment> = cut
        .fills
        .iter()
        .map(|f| {
            f.loops.iter().flatten().fold([[f32::INFINITY; 2], [f32::NEG_INFINITY; 2]], |[lo, hi], p| [[lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]])
        })
        .collect();
    let near = Near::within(bounds.iter());
    let at = |s: &Segment, t: f32| [s[0][0] + t * (s[1][0] - s[0][0]), s[0][1] + t * (s[1][1] - s[0][1])];
    let mut gone: Vec<Segment> = Vec::new();
    for (i, fill) in cut.fills.iter().enumerate() {
        for l in &fill.loops {
            for k in 0..l.len() {
                let side = [l[k], l[(k + 1) % l.len()]];
                let d = [side[1][0] - side[0][0], side[1][1] - side[0][1]];
                let length = d[0].hypot(d[1]);
                if length < MEET {
                    continue;
                }
                for j in near.to(&side) {
                    let [lo, hi] = bounds[j];
                    let apart = (0..2).any(|a| side[0][a].max(side[1][a]) <= lo[a] + MEET || side[0][a].min(side[1][a]) >= hi[a] - MEET);
                    if j == i || apart || !same(i, j) {
                        continue;
                    }
                    // where it goes in and out of the other face
                    let other = &cut.fills[j].loops;
                    let mut places = vec![0.0f32, 1.0];
                    for m in other {
                        for n in 0..m.len() {
                            let (a, b) = (m[n], m[(n + 1) % m.len()]);
                            let e = [b[0] - a[0], b[1] - a[1]];
                            let across = d[0] * e[1] - d[1] * e[0];
                            if across.abs() < 1e-9 {
                                continue;
                            }
                            let v = [a[0] - side[0][0], a[1] - side[0][1]];
                            let (t, u) = ((v[0] * e[1] - v[1] * e[0]) / across, (v[0] * d[1] - v[1] * d[0]) / across);
                            if (0.0..=1.0).contains(&t) && (-1e-4..=1.0001).contains(&u) {
                                places.push(t);
                            }
                        }
                    }
                    places.sort_by(f32::total_cmp);
                    for w in places.windows(2).filter(|w| (w[1] - w[0]) * length > MEET) {
                        // well inside: just beside the line on either hand too, so not on a side of it
                        let q = at(&side, (w[0] + w[1]) / 2.0);
                        let off = [-d[1] / length * 2.0 * MEET, d[0] / length * 2.0 * MEET];
                        if in_face(other, [q[0] + off[0], q[1] + off[1]]) && in_face(other, [q[0] - off[0], q[1] - off[1]]) {
                            gone.push([at(&side, w[0]), at(&side, w[1])]);
                        }
                    }
                }
            }
        }
    }
    leave_out(cut, &gone);
}

/// Joins the cut faces `same` says are of one piece (two walls of one material that meet): the
/// lines of the cut where two such faces lie against each other are left out, so they read as one
/// face. The faces themselves stay apart, each with its hatch.
pub fn join<S>(cut: &mut Cut<S>, same: &dyn Fn(usize, usize) -> bool) {
    // the sides of the faces, each with its face
    let sides: Vec<(usize, Segment)> = cut
        .fills
        .iter()
        .enumerate()
        .flat_map(|(i, f)| f.loops.iter().flat_map(move |l| (0..l.len()).map(move |k| (i, [l[k], l[(k + 1) % l.len()]]))))
        .collect();
    let near = Near::of(sides.iter().map(|s| &s.1));
    let at = |s: &Segment, t: f32| [s[0][0] + t * (s[1][0] - s[0][0]), s[0][1] + t * (s[1][1] - s[0][1])];
    // where a side of one face lies on a side of another of the same piece
    let mut met: Vec<Segment> = Vec::new();
    for (k, (i, side)) in sides.iter().enumerate() {
        for o in near.to(side) {
            let (j, other) = &sides[o];
            if o <= k || i == j || !same(*i, *j) {
                continue;
            }
            if let Some((from, to)) = lies_on(side, other) {
                met.push([at(side, from), at(side, to)]);
            }
        }
    }
    leave_out(cut, &met);
}

/// Takes the stretches `met` out of the cut lines.
fn leave_out<S>(cut: &mut Cut<S>, met: &[Segment]) {
    if met.is_empty() {
        return;
    }
    let at = |s: &Segment, t: f32| [s[0][0] + t * (s[1][0] - s[0][0]), s[0][1] + t * (s[1][1] - s[0][1])];
    let near = Near::of(met.iter());
    // the cut lines, and those of what the view draws faint
    let inked = cut.inked.iter_mut().filter(|i| i.cut).map(|i| &mut i.lines);
    for lines in [&mut cut.segments, &mut cut.faint_segments].into_iter().chain(inked) {
        let mut kept = Vec::with_capacity(lines.len());
        for s in lines.iter() {
            let mut gaps: Vec<(f32, f32)> = near.to(s).into_iter().filter_map(|o| lies_on(s, &met[o])).collect();
            if gaps.is_empty() {
                kept.push(*s);
                continue;
            }
            gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
            let length = (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]);
            let mut from = 0.0f32;
            for (start, end) in gaps {
                if (start - from) * length > MEET {
                    kept.push([at(s, from), at(s, start)]);
                }
                from = from.max(end);
            }
            if (1.0 - from) * length > MEET {
                kept.push([at(s, from), at(s, 1.0)]);
            }
        }
        *lines = kept;
    }
}

/// The cut faces of what is `shown` on the plane where the third coordinate `map` gives is 0, in
/// its first two: what each element shows there, not hatched yet.
pub fn faces_at(scene: &Scene, shown: Shown, map: impl Fn([f32; 3]) -> [f32; 3]) -> Vec<Fill> {
    let mut faces = Faces::default();
    for (key, part, corners) in keyed(scene, shown) {
        if let Some(segment) = cross(corners.map(&map), 0.0) {
            faces.add(key, part, segment);
        }
    }
    faces.fills()
}

/// The corners of each triangle that is shown, with its layer and the element it draws, and the
/// material of the part of that element it is of (an element of several materials).
pub fn keyed<'a>(scene: &'a Scene<'a>, shown: Shown<'a>) -> impl Iterator<Item = ((usize, Option<u64>), Option<u32>, [[f32; 3]; 3])> + 'a {
    scene.layers.iter().enumerate().filter(move |(i, l)| !l.points && shown.on(*i)).flat_map(move |(i, layer)| {
        let p = layer.positions;
        shown.faces(i, layer).filter(move |(_, t)| !(shown.hidden)(i, t[0])).filter_map(move |(k, t)| {
            let corner = |k: u32| p.get(k as usize * 3..k as usize * 3 + 3).map(|v| [v[0], v[1], v[2]]);
            Some(((i, layer.element_at(k)), scene.part_at(i, k), [corner(t[0])?, corner(t[1])?, corner(t[2])?]))
        })
    })
}

/// The cut segments per element (per part of an element of several materials), to close into
/// its cut faces.
#[derive(Default)]
struct Faces {
    of: HashMap<((usize, Option<u64>), Option<u32>), Vec<Segment>>,
}

/// Points nearer than this (metres) are one point of an outline.
const WELD: f32 = 5e-5;
/// An outline enclosing less than this (square metres) is left out.
const SLIVER: f32 = 1e-6;

impl Faces {
    fn add(&mut self, key: (usize, Option<u64>), part: Option<u32>, segment: Segment) {
        self.of.entry((key, part)).or_default().push(segment);
    }

    /// The faces whose segments close into outlines, in the order of their layers and elements.
    fn fills(self) -> Vec<Fill> {
        let mut fills: Vec<Fill> = self
            .of
            .into_iter()
            .map(|(((layer, element), part), segments)| Fill { layer, element, part, loops: outlines(&segments), ..Fill::default() })
            .filter(|f| !f.loops.is_empty())
            .collect();
        fills.sort_by_key(|f| (f.layer, f.element, f.part));
        fills
    }
}

/// The closed outlines the segments make end to end, each going over a point once; segments that
/// close nothing are left out.
fn outlines(segments: &[Segment]) -> Vec<Vec<[f32; 2]>> {
    // the ends as points, those that are one point under one number
    let mut points: HashMap<(i64, i64), (usize, [f32; 2])> = HashMap::new();
    let mut count = 0;
    let mut number = |p: [f32; 2]| {
        let (x, y) = ((p[0] / WELD).round() as i64, (p[1] / WELD).round() as i64);
        if let Some((n, _)) = points.get(&(x, y)) {
            return *n;
        }
        // rounding may part two points a hair from each other: a point beside it is it as well
        let beside = (0..9).filter(|k| *k != 4).filter_map(|k| points.get(&(x + k % 3 - 1, y + k / 3 - 1)));
        let same = beside.filter(|(_, q)| (p[0] - q[0]).hypot(p[1] - q[1]) <= WELD).map(|(n, _)| *n).min();
        let n = same.unwrap_or_else(|| {
            count += 1;
            count - 1
        });
        points.insert((x, y), (n, p));
        n
    };
    let ends: Vec<[usize; 2]> = segments.iter().map(|s| s.map(&mut number)).collect();
    // the segments at each point, and how many of those have been looked at
    let mut at: Vec<(Vec<usize>, usize)> = vec![Default::default(); count];
    for (i, [a, b]) in ends.iter().enumerate().filter(|(_, [a, b])| a != b) {
        at[*a].0.push(i);
        at[*b].0.push(i);
    }
    let mut used = vec![false; segments.len()];
    // a body whose every face is given twice (to be seen from both sides) has one outline, not
    // two that would make a hole of each other; a side two bodies share is there twice as well,
    // but then not all of them are
    let mut times: HashMap<[usize; 2], u32> = HashMap::new();
    let pair = |[a, b]: [usize; 2]| [a.min(b), a.max(b)];
    ends.iter().for_each(|e| *times.entry(pair(*e)).or_default() += 1);
    if times.values().all(|n| n % 2 == 0) {
        for (i, e) in ends.iter().enumerate() {
            used[i] = times.remove(&pair(*e)).is_none();
        }
    }
    let mut loops = Vec::new();
    // the points walked over that no outline has taken yet, and where each of them is among those
    let mut path: Vec<(usize, [f32; 2])> = Vec::new();
    let mut place: Vec<Option<usize>> = vec![None; count];
    for first in 0..segments.len() {
        if used[first] || ends[first][0] == ends[first][1] {
            continue;
        }
        path.push((ends[first][0], segments[first][0]));
        place[ends[first][0]] = Some(0);
        while let Some(&(here, _)) = path.last() {
            let (of, looked) = &mut at[here];
            while of.get(*looked).is_some_and(|i| used[*i]) {
                *looked += 1;
            }
            let Some(&next) = of.get(*looked) else {
                // nothing goes on from here: the way to it is of no outline (a loose sheet on a
                // body), and the walk goes on where it left one
                place[here] = None;
                path.pop();
                continue;
            };
            used[next] = true;
            let to = usize::from(ends[next][0] == here);
            let (there, point) = (ends[next][to], segments[next][to]);
            let Some(start) = place[there] else {
                place[there] = Some(path.len());
                path.push((there, point));
                continue;
            };
            // back at a point walked over: what lies between is an outline
            let ring: Vec<[f32; 2]> = path[start..].iter().map(|p| p.1).collect();
            path.drain(start + 1..).for_each(|(n, _)| place[n] = None);
            // (measured from its first corner: far from the origin the products are too large to
            // tell a small face from none)
            let from = |p: [f32; 2]| [p[0] - ring[0][0], p[1] - ring[0][1]];
            let area: f32 = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| (from(*a), from(*b))).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum();
            if ring.len() >= 3 && area.abs() / 2.0 > SLIVER {
                loops.push(ring);
            }
        }
    }
    loops
}

/// Where a triangle crosses the plane at height `z`: a corner on the plane counts as above it,
/// so a triangle lying in the plane or touching it at one corner gives nothing.
fn cross(corners: [[f32; 3]; 3], z: f32) -> Option<Segment> {
    let above = corners.map(|c| c[2] >= z);
    let ups = above.iter().filter(|a| **a).count();
    if ups == 0 || ups == 3 {
        return None;
    }
    let mut points = Vec::with_capacity(2);
    for k in 0..3 {
        let (a, b) = (corners[k], corners[(k + 1) % 3]);
        if above[k] != above[(k + 1) % 3] {
            // from the same end whichever way the edge runs, so two triangles sharing it meet
            // in the very same point
            let (a, b) = if a[2] <= b[2] { (a, b) } else { (b, a) };
            let t = (z - a[2]) / (b[2] - a[2]);
            points.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    let [a, b] = points[..] else { return None };
    (a != b).then_some([a, b])
}

/// A polygon cut back to the rectangle `lo`–`hi`, side by side.
fn within(mut polygon: Vec<[f64; 2]>, lo: [f64; 2], hi: [f64; 2]) -> Vec<[f64; 2]> {
    for (axis, at, above) in [(0, lo[0], true), (0, hi[0], false), (1, lo[1], true), (1, hi[1], false)] {
        let inside = |p: &[f64; 2]| if above { p[axis] >= at } else { p[axis] <= at };
        let mut out = Vec::with_capacity(polygon.len() + 4);
        for k in 0..polygon.len() {
            let (a, b) = (polygon[k], polygon[(k + 1) % polygon.len()]);
            if inside(&a) {
                out.push(a);
            }
            if inside(&a) != inside(&b) {
                let t = (at - a[axis]) / (b[axis] - a[axis]);
                out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
            }
        }
        polygon = out;
    }
    polygon
}

/// `loops` within `crop` (all of them without one), each cut back on its own.
fn cropped(loops: &[Vec<[f32; 2]>], crop: Option<([f64; 2], [f64; 2])>) -> Vec<Vec<[f64; 2]>> {
    let wide = loops.iter().map(|l| l.iter().map(|p| p.map(f64::from)).collect::<Vec<_>>());
    match crop {
        None => wide.collect(),
        Some((lo, hi)) => wide.map(|l| within(l, lo, hi)).filter(|l| l.len() >= 3).collect(),
    }
}

impl Fill {
    /// Its outlines within `crop` (all of them without one), each cut back on its own, which
    /// keeps what the even-odd rule fills.
    pub fn cropped(&self, crop: Option<([f64; 2], [f64; 2])>) -> Vec<Vec<[f64; 2]>> {
        cropped(&self.loops, crop)
    }

    /// The filled shapes of its hatch within `crop`, each in its colour (see [`Fill::spots`]).
    pub fn spots_within(&self, crop: Option<([f64; 2], [f64; 2])>) -> impl Iterator<Item = ([u8; 3], Vec<Vec<[f64; 2]>>)> + '_ {
        self.spots.iter().map(move |(colour, loops)| (*colour, cropped(loops, crop))).filter(|(_, loops)| !loops.is_empty())
    }

    /// The hatch lines to draw when a row is `apart` on the medium (pixels, or what `least` is
    /// in): every row, or every n-th when they would stand closer than `least`.
    pub fn lines(&self, apart: f32, least: f32) -> impl Iterator<Item = &Segment> {
        let every = if apart > 0.0 && apart < least { (least / apart).ceil() as i32 } else { 1 };
        self.rows.iter().filter(move |(row, _)| row.rem_euclid(every) == 0).map(|(_, s)| s)
    }

    /// How far apart its rows are (metres of the drawing); 0 without lines.
    pub fn spacing(&self) -> f32 {
        self.apart
    }
}

#[cfg(test)]
mod tests {
    use super::{Cut as Plain, Layer as Of, *};

    type Cut = Plain<()>;

    /// A layer that holds its own geometry.
    #[derive(Debug, Clone, Default)]
    struct Layer {
        name: &'static str,
        positions: Vec<f32>,
        indices: Vec<u32>,
        elements: Vec<(u64, u32, u32)>,
        points: bool,
    }

    struct Model(Vec<Layer>);

    impl Model {
        fn scene(&self) -> Scene<'_> {
            let layers = self.0.iter().map(|l| Of { positions: &l.positions, indices: &l.indices, elements: &l.elements, points: l.points, ground: l.name == "Topography" }).collect();
            let corners = || self.0.iter().flat_map(|l| l.positions.chunks_exact(3));
            let end = |start: f32, pick: fn(f32, f32) -> f32| std::array::from_fn(|k| corners().map(|p| p[k]).fold(start, pick));
            Scene { layers, bounds: (end(f32::INFINITY, f32::min), end(f32::NEG_INFINITY, f32::max)), ..Scene::default() }
        }
    }

    fn cut_at(model: &Model, shown: Shown, z: f32) -> Cut {
        super::cut_at(&model.scene(), shown, z)
    }

    fn plan_at(model: &Model, shown: Shown, low: f32, high: f32) -> Cut {
        super::plan_at(&model.scene(), shown, low, high)
    }

    fn structural_at(model: &Model, shown: Shown, low: f32, high: f32) -> Cut {
        super::structural_at(&model.scene(), shown, low, high)
    }

    /// A section along a line in the direction of x, looking along y.
    fn section_at(model: &Model, shown: Shown, from: [f32; 2], to: [f32; 2], depth: f64) -> Cut {
        assert!(from[1] == to[1] && to[0] > from[0]);
        super::beyond_plane(&model.scene(), shown, move |p| [p[0] - from[0], p[2], p[1] - from[1]], depth)
    }

    /// A closed box from (0, 0, 0) to (4, 2, 3).
    fn box_layer(name: &'static str) -> Layer {
        let positions = vec![0.,0.,0., 4.,0.,0., 4.,2.,0., 0.,2.,0., 0.,0.,3., 4.,0.,3., 4.,2.,3., 0.,2.,3.];
        let indices = vec![0,2,1, 0,3,2, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        Layer { name, positions, indices, ..Layer::default() }
    }

    #[test]
    fn a_box_cut_through_its_middle_is_its_outline() {
        let model = Model(vec![box_layer("Box")]);
        let cut = cut_at(&model, Shown::all(), 1.2);
        // the four sides, two triangles each
        assert_eq!(cut.segments.len(), 8);
        assert_eq!(cut.extent, Some(([0.0, 0.0], [4.0, 2.0])));
        let length: f32 = cut.segments.iter().map(|[a, b]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()).sum();
        assert!((length - 12.0).abs() < 1e-4, "the perimeter, {length}");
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

    #[test]
    fn a_plan_shows_the_edges_below_its_cut() {
        let model = Model(vec![box_layer("Wall"), table()]);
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
        assert!(edges_between(&model.scene(), Shown::all(), 1.0, 1.2).iter().all(|[a, b]| a[0] < 5.0 && b[0] < 5.0));
    }

    /// A ceiling plan cuts the wall at its cut and sees what hangs above it, not what stands under
    /// it, in plan as a floor plan has it.
    #[test]
    fn a_ceiling_plan_shows_the_edges_above_its_cut() {
        let lamp = block("Lamp", [1.0, 0.5, 2.6], [1.5, 1.0, 2.9]);
        let model = Model(vec![box_layer("Wall"), table(), lamp]);
        let ceiling = super::ceiling_at::<()>(&model.scene(), Shown::all(), 2.3, 3.0);
        assert_eq!(ceiling.segments.len(), 8, "the wall cut at 2.3 m");
        assert!(ceiling.below.iter().all(|[a, b]| a[0] < 5.0 && b[0] < 5.0), "no table: it stands under the cut");
        let lamp: Vec<&Segment> = ceiling.below.iter().filter(|[a, b]| (1.0..=1.5).contains(&a[0]) && (1.0..=1.5).contains(&b[0]) && a[1] >= 0.5 && b[1] <= 1.0).collect();
        let length: f32 = lamp.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
        assert!(length >= 2.0 - 1e-4, "the lamp's outline, {length}: {lamp:?}");
        assert_eq!(ceiling.extent, Some(([0.0, 0.0], [4.0, 2.0])));
    }

    /// A box from `lo` to `hi`, its own vertices per face.
    fn block(name: &'static str, lo: [f32; 3], hi: [f32; 3]) -> Layer {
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
        Layer { name, positions, indices, ..Layer::default() }
    }

    #[test]
    fn a_plan_hides_what_lies_under_a_floor() {
        // a floor over a table, both under the cut
        let layers = vec![block("Floor", [0.0, 0.0, 2.0], [4.0, 4.0, 2.2]), block("Under", [1.0, 1.0, 0.0], [2.0, 2.0, 0.8]), block("Beside", [6.0, 0.0, 0.0], [7.0, 1.0, 0.8])];
        let model = Model(layers);
        let plan = plan_at(&model, Shown::all(), -0.5, 3.0);
        let inside = |[a, b]: &&Segment| [a, b].iter().all(|p| (0.9..=2.1).contains(&p[0]) && (0.9..=2.1).contains(&p[1]));
        let under: Vec<&Segment> = plan.below.iter().filter(inside).collect();
        assert!(under.is_empty(), "{under:?}");
        assert!(plan.below.iter().any(|[a, b]| a[0] >= 6.0 && b[0] >= 6.0), "the table beside the floor shows");
        // a ceiling plan under the floor sees the floor, not what stands on it
        let on = block("On", [1.0, 1.0, 2.2], [2.0, 2.0, 2.9]);
        let model = Model(vec![block("Floor", [0.0, 0.0, 2.0], [4.0, 4.0, 2.2]), on]);
        let ceiling = super::ceiling_at::<()>(&model.scene(), Shown::all(), 1.5, 3.0);
        assert!(ceiling.below.iter().filter(inside).count() == 0, "{:?}", ceiling.below);
        assert!(!ceiling.below.is_empty());
    }

    #[test]
    fn a_plan_of_a_large_building_hides_what_lies_just_under_a_floors_top() {
        // a duct cast in a floor 200 thick, 60 mm under its top, in a building 150 m long; and a kerb
        // on the floor, whose foot shows
        let layers = vec![block("Floor", [0.0, 0.0, 2.0], [150.0, 14.0, 2.2]), block("Duct", [10.0, 4.0, 2.04], [140.0, 4.1, 2.14]), block("Kerb", [10.0, 8.0, 2.2], [140.0, 8.4, 2.35])];
        let model = Model(layers);
        let plan = plan_at(&model, Shown::all(), -0.5, 3.0);
        let between = |lo: f32, hi: f32| plan.below.iter().filter(|[a, b]| (lo..=hi).contains(&a[1]) && (lo..=hi).contains(&b[1])).map(|[a, b]| (a[0] - b[0]).abs()).sum::<f32>();
        assert!(between(3.9, 4.2) < 1.0, "the duct is seen through the floor: {}", between(3.9, 4.2));
        assert!(between(7.9, 8.1) > 129.0 && between(8.3, 8.5) > 129.0);
    }

    /// A closed pillow, 0.8 x 0.5 m at `(x, y)`, its widest ring at height `z` and 0.1 m above and
    /// under it its faces: the sides lean in 15 mm per 0.1 m, so the two faces that meet at the
    /// widest ring turn only 17 degrees (under the crease angle) and the ring is the outline of
    /// the body seen from above, though no crease.
    fn pillow(x: f32, y: f32, z: f32) -> Layer {
        let ring = |inset: f32, z: f32| [[x - 0.4 + inset, y - 0.25 + inset], [x + 0.4 - inset, y - 0.25 + inset], [x + 0.4 - inset, y + 0.25 - inset], [x - 0.4 + inset, y + 0.25 - inset]].map(|p| [p[0], p[1], z]);
        // widest, top, bottom ring, then the centres of the top and bottom
        let mut positions: Vec<f32> = [ring(0.0, z), ring(0.015, z + 0.1), ring(0.015, z - 0.1)].iter().flatten().flatten().copied().collect();
        positions.extend([x, y, z + 0.1, x, y, z - 0.1]);
        let mut indices = Vec::new();
        for i in 0..4u32 {
            let j = (i + 1) % 4;
            let (a, t, b) = (i, 4 + i, 8 + i);
            let (a2, t2, b2) = (j, 4 + j, 8 + j);
            indices.extend([a, a2, t2, a, t2, t, a2, a, b, a2, b, b2, t, t2, 12, b2, b, 13]);
        }
        Layer { name: "Pillow", positions, indices, ..Layer::default() }
    }

    /// The lines on the widest ring of a pillow at `(x, y)`: the long and the short sides.
    fn ring_of(lines: &[Segment], x: f32, y: f32) -> usize {
        let near = |v: f32, w: f32| (v - w).abs() < 1e-3;
        lines.iter().filter(|[a, b]| (a[0] - x).abs() < 0.5 && (b[0] - x).abs() < 0.5).filter(|[a, b]| (near(a[0], x - 0.4) && near(b[0], x - 0.4)) || (near(a[0], x + 0.4) && near(b[0], x + 0.4)) || (near(a[1], y - 0.25) && near(b[1], y - 0.25)) || (near(a[1], y + 0.25) && near(b[1], y + 0.25))).count()
    }

    #[test]
    fn a_plan_draws_the_outline_of_a_rounded_body() {
        let model = Model(vec![pillow(1.0, 1.0, 0.5)]);
        let plan = plan_at(&model, Shown::all(), 0.0, 1.0);
        // the four sides of its widest ring, where its faces turn from up to down
        assert_eq!(ring_of(&plan.below, 1.0, 1.0), 4, "{:?}", plan.below);
        let on_ring: f32 = plan.below.iter().filter(|[a, b]| ring_of(&[[*a, *b]], 1.0, 1.0) == 1).map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
        assert!((on_ring - 2.6).abs() < 1e-3, "{on_ring}");
    }

    #[test]
    fn the_outline_of_a_rounded_body_is_hidden_where_something_nearer_covers_it() {
        // one pillow beside a table top (0.75 m), one under it
        let top = block("Top", [3.0, 0.0, 0.7], [5.0, 2.0, 0.75]);
        let model = Model(vec![top, pillow(1.0, 1.0, 0.3), pillow(4.0, 1.0, 0.3)]);
        let plan = plan_at(&model, Shown::all(), 0.0, 1.0);
        assert_eq!(ring_of(&plan.below, 1.0, 1.0), 4, "the one beside the table shows its ring");
        assert_eq!(ring_of(&plan.below, 4.0, 1.0), 0, "the one under the table top stays hidden");
    }

    #[test]
    fn the_seam_between_joined_elements_is_not_drawn() {
        // a floor and a beam beside it, their tops level, seen from above
        let part = |name: &'static str, id: u64, lo: [f32; 3], hi: [f32; 3]| {
            let mut layer = block(name, lo, hi);
            layer.elements = vec![(id, 0, layer.indices.len() as u32)];
            layer
        };
        let between = |cut: &Cut| cut.below.iter().filter(|[a, b]| (a[0] - 4.0).abs() < 1e-3 && (b[0] - 4.0).abs() < 1e-3).map(|[a, b]| (b[1] - a[1]).abs()).sum::<f32>();
        let level = Model(vec![part("Floor", 1, [0.0, 0.0, 0.0], [4.0, 3.0, 0.3]), part("Beam", 2, [4.0, 0.0, -0.2], [4.5, 3.0, 0.3])]);
        let pieces: HashMap<u64, u32> = HashMap::from([(1, 1), (2, 1)]);
        let joined = Shown { pieces: Some(&pieces), ..Shown::all() };
        assert!(between(&plan_at(&level, Shown::all(), -1.0, 1.2)) > 2.9, "not joined: the line between them is drawn");
        let plan = plan_at(&level, joined, -1.0, 1.2);
        assert!(between(&plan) < 1e-3, "joined, their tops in one plane: {:?}", plan.below);
        assert!(plan.below.iter().any(|[a, b]| a[0] < 1e-3 && b[0] < 1e-3) && plan.below.iter().any(|[a, b]| a[0] > 4.49 && b[0] > 4.49), "their outline stays");
        // the beam higher than the floor: a real step, drawn though they are joined
        let step = Model(vec![part("Floor", 1, [0.0, 0.0, 0.0], [4.0, 3.0, 0.3]), part("Beam", 2, [4.0, 0.0, -0.2], [4.5, 3.0, 0.6])]);
        assert!(between(&plan_at(&step, joined, -1.0, 1.2)) > 2.9, "a step between them stays");
        // of two pieces nothing is left out
        let apart: HashMap<u64, u32> = HashMap::from([(1, 1), (2, 2)]);
        assert!(between(&plan_at(&level, Shown { pieces: Some(&apart), ..Shown::all() }, -1.0, 1.2)) > 2.9);
    }

    #[test]
    fn a_corner_of_two_walls_is_no_seam_where_one_has_its_side_in_pieces() {
        // two walls that meet at a corner cut on the bevel, standing on their outline; the
        // sides of one that `pieces` names are in two pieces, one over the other
        let wall = |name: &'static str, id: u64, foot: &[[f32; 2]; 4], pieces: &[usize]| {
            let mut layer = block(name, [0.0; 3], [1.0; 3]);
            layer.positions.clear();
            for (k, (a, b)) in foot.iter().zip(foot.iter().cycle().skip(1)).enumerate() {
                let heights: &[f32] = if pieces.contains(&k) { &[0.0, 0.5, 2.0] } else { &[0.0, 2.0] };
                for h in heights.windows(2) {
                    let at = |p: &[f32; 2], z: f32| [p[0], p[1], z];
                    for q in [at(a, h[0]), at(b, h[0]), at(b, h[1]), at(a, h[0]), at(b, h[1]), at(a, h[1])] {
                        layer.positions.extend(q);
                    }
                }
            }
            let n = layer.positions.len() as u32 / 3;
            layer.indices = (0..n).collect();
            layer.elements = vec![(id, 0, n)];
            layer
        };
        let along = [[0.0, 0.0], [4.0, 0.0], [3.9, 0.1], [0.0, 0.1]];
        let up = [[4.0, 0.0], [4.0, 3.0], [3.9, 3.0], [3.9, 0.1]];
        let pieces: HashMap<u64, u32> = HashMap::from([(1, 1), (2, 1)]);
        // the plumb ones: these walls have no top and no foot
        let plumb = |model: &Model| {
            let mut found = seams(&model.scene(), Shown { pieces: Some(&pieces), ..Shown::all() }, |p| p);
            found.retain(|line, _| line.0[2].abs() == 1000);
            found
        };
        for split in [&[][..], &[3], &[0]] {
            let model = Model(vec![wall("A", 1, &along, &[]), wall("B", 2, &up, split)]);
            let found = plumb(&model);
            assert!(found.is_empty(), "{split:?}: {found:?}");
        }
        // two in one line do have a seam, in pieces or not
        let on = [[4.0, 0.0], [8.0, 0.0], [8.0, 0.1], [3.9, 0.1]];
        for split in [&[][..], &[3], &[0]] {
            let model = Model(vec![wall("A", 1, &along, &[]), wall("B", 2, &on, split)]);
            let found = plumb(&model);
            let long: f32 = found.values().flatten().map(|(a, b)| b - a).sum();
            assert!((long - 4.0).abs() < 0.01, "both sides, 2 high: {split:?}: {long}");
        }
    }

    #[test]
    fn what_a_view_draws_faint_is_set_apart() {
        // an existing wall cut by the plan, an existing block and a new one under the cut
        let layers = vec![block("Old wall", [0.0, 0.0, 0.0], [4.0, 0.3, 3.0]), block("Old", [0.0, 2.0, 0.0], [1.0, 3.0, 0.5]), block("New", [2.0, 2.0, 0.0], [3.0, 3.0, 0.5])];
        let model = Model(layers);
        let old = |layer: usize, _: u32| layer < 2;
        let shown = Shown { faint: Some(&old), ..Shown::all() };
        let plan = plan_at(&model, shown, -0.5, 1.2);
        let length = |s: &[Segment]| s.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum::<f32>();
        assert!(plan.segments.is_empty(), "the only wall cut is faint: {:?}", plan.segments);
        assert!((length(&plan.faint_segments) - 8.6).abs() < 0.05, "the wall's outline, 4 by 0.3: {}", length(&plan.faint_segments));
        assert!((3.8..=8.2).contains(&length(&plan.below)), "the new block's outline, where its foot lies under its top maybe twice: {}", length(&plan.below));
        assert!(plan.below.iter().all(|[a, b]| a[0] >= 1.9 && b[0] >= 1.9), "{:?}", plan.below);
        let old_block: Vec<Segment> = plan.faint_below.iter().copied().filter(|[a, b]| a[1] >= 1.9 && b[1] >= 1.9).collect();
        assert!((3.8..=8.2).contains(&length(&old_block)) && old_block.iter().all(|[a, b]| a[0] <= 1.1 && b[0] <= 1.1), "the old block's outline: {old_block:?}");
        assert_eq!(plan.fills.iter().map(|f| f.faint).collect::<Vec<_>>(), [false], "the wall's face: of a layer without elements, so by none");
        assert_eq!(plan.extent.map(|(lo, hi)| (lo[0], hi[0])), Some((0.0, 4.0)), "the faint lines count for its extent");
        // without faint elements nothing is set apart
        let plain = plan_at(&model, Shown::all(), -0.5, 1.2);
        assert!(plain.faint_segments.is_empty() && plain.faint_below.is_empty() && !plain.segments.is_empty());
    }

    #[test]
    fn what_a_view_draws_in_a_pen_of_its_own_is_set_apart() {
        // a wall cut by the plan in a red pen, a block under the cut in a thick one, another plain
        let layers = vec![block("Wall", [0.0, 0.0, 0.0], [4.0, 0.3, 3.0]), block("Thick", [0.0, 2.0, 0.0], [1.0, 3.0, 0.5]), block("Plain", [2.0, 2.0, 0.0], [3.0, 3.0, 0.5])];
        let model = Model(layers);
        let red = Ink { color: Some([255, 0, 0]), width: None };
        let thick = Ink { color: None, width: Some(0.5) };
        let inks = [(red, Ink::default()), (Ink::default(), thick)];
        let of = |layer: usize, _: u32| (layer < 2).then_some(layer);
        let shown = Shown { inks: Some((&of, &inks)), ..Shown::all() };
        let plan = plan_at(&model, shown, -0.5, 1.2);
        let length = |s: &[Segment]| s.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum::<f32>();
        assert!(plan.segments.is_empty(), "the only wall cut is red: {:?}", plan.segments);
        let wall = plan.inked.iter().find(|i| i.cut).expect("the wall's cut");
        assert_eq!(wall.ink, red);
        assert!((length(&wall.lines) - 8.6).abs() < 0.05, "the wall's outline, 4 by 0.3: {}", length(&wall.lines));
        let block = plan.inked.iter().find(|i| !i.cut).expect("the thick block");
        assert_eq!(block.ink, thick);
        assert!(block.lines.iter().all(|[a, b]| a[0] <= 1.1 && b[0] <= 1.1), "{:?}", block.lines);
        assert!(!plan.below.iter().any(|[a, b]| a[1] >= 1.9 && b[1] >= 1.9 && a[0] <= 1.1 && b[0] <= 1.1), "not the thick block: {:?}", plan.below);
        assert!(plan.below.iter().any(|[a, b]| a[0] >= 1.9 && b[0] >= 1.9), "the plain block: {:?}", plan.below);
        assert_eq!(plan.extent.map(|(lo, hi)| (lo[0], hi[0])), Some((0.0, 4.0)), "the inked lines count for its extent");
        // a thick pen draws wider, within reason
        assert!(thick.wide(0.5, false) > 1.0 && red.wide(1.2, true) == 1.2);
    }

    #[test]
    fn a_plan_passes_over_the_other_storeys_and_draws_the_same() {
        // one layer: a block of each of three storeys, a loose triangle between them, and one
        // whose top just touches what the plan looks at
        let mut layer = block("Walls", [0.0, 0.0, 0.0], [4.0, 0.3, 3.0]);
        let mut bounds: HashMap<u64, [f32; 2]> = HashMap::new();
        layer.elements.clear();
        let mut boxes = vec![(10u64, [0.0, 0.0, 0.0], [4.0, 0.3, 3.0])];
        for (id, x, lo, hi) in [(11, 0.0, 3.0, 6.0), (12, 6.0, 6.0, 9.0), (13, 12.0, 2.0, 3.5)] {
            boxes.push((id, [x, 0.0, lo], [x + 4.0, 0.3, hi]));
        }
        for (k, &(id, lo, hi)) in boxes.iter().enumerate() {
            if k > 0 {
                let other = block("", lo, hi);
                let base = (layer.positions.len() / 3) as u32;
                layer.positions.extend(&other.positions);
                layer.indices.extend(other.indices.iter().map(|i| i + base));
            }
            let first = layer.elements.last().map_or(0, |e| e.1 + e.2);
            layer.elements.push((id, first, layer.indices.len() as u32 - first));
            bounds.insert(id, [lo[2], hi[2]]);
        }
        // of no element: always looked at
        let base = (layer.positions.len() / 3) as u32;
        layer.positions.extend([20.0, 0.0, 3.6, 21.0, 0.0, 3.6, 20.0, 1.0, 3.6]);
        layer.indices.extend([base, base + 1, base + 2]);
        let ends: Vec<usize> = layer.elements.iter().map(|e| (e.1 + e.2) as usize).collect();
        let all = layer.indices.len();
        let model = Model(vec![layer]);
        let near = between(&model.scene(), |id| bounds.get(&id).copied(), 3.5, 4.5);
        assert_eq!(near, [vec![ends[0]..ends[1], ends[2]..all]], "the storey itself, what touches it and the loose triangle");
        let whole = plan_at(&model, Shown::all(), 3.5, 4.5);
        assert_eq!(plan_at(&model, Shown { near: Some(&near), ..Shown::all() }, 3.5, 4.5), whole);
        assert!(!whole.segments.is_empty() && !whole.below.is_empty() && whole.fills.iter().all(|f| f.element == Some(11)));
        // an element whose bounds are not known is not passed over
        assert_eq!(between(&model.scene(), |_| None, 3.5, 4.5), [vec![0..all]]);
    }

    #[test]
    fn short_pieces_join_into_runs_whatever_their_order() {
        // a square in pieces, given out of order and some the other way round, and a lone line
        let square: Vec<Segment> = vec![[[1.0, 0.0], [1.0, 1.0]], [[0.0, 0.0], [1.0, 0.0]], [[0.0, 1.0], [0.0, 0.0]], [[0.0, 1.0], [1.0, 1.0]], [[5.0, 5.0], [6.0, 5.0]]];
        let mut runs = chained(&square);
        runs.sort_by_key(|r| r.len());
        assert_eq!(runs.len(), 2, "{runs:?}");
        assert_eq!(runs[0].len(), 2, "the lone line");
        assert_eq!(runs[1].len(), 5, "the square: four pieces, five points, round: {:?}", runs[1]);
        assert_eq!(runs[1].first(), runs[1].last());
        let length: f32 = runs[1].windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        assert!((length - 4.0).abs() < 1e-6);
    }

    #[test]
    fn a_structural_plan_keeps_what_lies_under_a_floor_to_draw_dashed() {
        let layers = vec![block("Floor", [0.0, 0.0, 2.0], [4.0, 4.0, 2.2]), block("Pile", [1.0, 1.0, 0.0], [2.0, 2.0, 2.0]), block("Beside", [6.0, 0.0, 0.0], [7.0, 1.0, 0.8])];
        let model = Model(layers);
        let plan = structural_at(&model, Shown::all(), -0.5, 3.0);
        let inside = |[a, b]: &&Segment| [a, b].iter().all(|p| (0.9..=2.1).contains(&p[0]) && (0.9..=2.1).contains(&p[1]));
        assert_eq!(plan.below.iter().filter(inside).count(), 0, "the pile is not seen");
        let pile: f32 = plan.hidden.iter().filter(inside).map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
        assert!((3.5..=4.5).contains(&pile), "its outline once, 4 m round: {pile}");
        assert!(plan.hidden.iter().all(|s| !(s[0][0] >= 6.0 && s[1][0] >= 6.0)), "what is seen is not dashed too");
        assert!(plan_at(&model, Shown::all(), -0.5, 3.0).hidden.is_empty(), "a floor plan dashes nothing");
    }

    #[test]
    fn a_structural_plan_dashes_what_carries_a_floor_of_planks_and_not_what_is_in_it() {
        let layers = vec![block("Floor", [0.0, 0.0, 2.0], [4.0, 4.0, 2.2]), block("Core", [0.5, 0.2, 2.05], [0.6, 3.8, 2.15]), block("Beam", [1.0, 1.0, 1.5], [3.0, 1.3, 2.0])];
        let model = Model(layers);
        let long = |lines: &[Segment]| lines.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum::<f32>();
        let all = structural_at(&model, Shown::all(), 1.0, 3.0);
        assert!((long(&all.hidden) - 4.6 - 7.4).abs() < 0.05, "the beam and the core: {}", long(&all.hidden));
        let floors = |l: usize, _: u32| l < 2;
        let laid = structural_at(&model, Shown { floors: Some(&floors), ..Shown::all() }, 1.0, 3.0);
        assert!((long(&laid.hidden) - 4.6).abs() < 0.05, "the beam alone: {}", long(&laid.hidden));
        assert_eq!(long(&laid.below), long(&all.below), "what is seen of the floor stays");
        let bare = structural_at(&model, Shown { floors: Some(&floors), joints: false, ..Shown::all() }, 1.0, 3.0);
        assert!(bare.below.is_empty() && bare.hidden.len() == laid.hidden.len(), "{:?}", bare.below);
    }

    #[test]
    fn the_terrain_a_section_cuts_has_earth_under_it() {
        // a terrain of two triangles at height 0.5, and a wall standing on it
        let terrain = Layer { name: "Topography", positions: vec![0., 0., 0.5, 10., 0., 0.5, 10., 4., 0.5, 0., 4., 0.5], indices: vec![0, 1, 2, 0, 2, 3], ..Layer::default() };
        let model = Model(vec![terrain, block("Wall", [2.0, 1.0, 0.5], [3.0, 3.0, 3.0])]);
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
        let model = Model(layers);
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
    fn nothing_is_cut_above_below_or_on_hidden_layers() {
        let mut points = box_layer("Cloud");
        points.points = true;
        let model = Model(vec![box_layer("Box"), points]);
        assert_eq!(cut_at(&model, Shown::all(), 5.0), Cut::default());
        assert_eq!(cut_at(&model, Shown::all(), -1.0), Cut::default());
        assert_eq!(cut_at(&model, Shown::layers(&[false, true]), 1.0), Cut::default(), "hidden, and a point layer");
        // at the top: the top face lies in the plane and gives nothing; its edges, once each
        assert_eq!(cut_at(&model, Shown::layers(&[true]), 3.0).segments.len(), 4);
    }

    #[test]
    fn the_triangles_of_an_element_hidden_in_the_view_are_left_out() {
        // a wall and, on the same layer, a table: its triangles from vertex 24 on
        let (wall, table) = (block("Room", [0.0, 0.0, 0.0], [4.0, 0.2, 3.0]), block("Table", [1.0, 1.0, 0.0], [2.0, 2.0, 0.8]));
        let mut room = wall.clone();
        room.indices.extend(table.indices.iter().map(|i| i + 24));
        room.positions.extend(&table.positions);
        let model = Model(vec![room]);
        let table_hidden = |_: usize, v: u32| v >= 24;
        let shown = Shown { layers: &[], hidden: &table_hidden, ..Shown::all() };
        let all = plan_at(&model, Shown::all(), 0.0, 0.5);
        let without = plan_at(&model, shown, 0.0, 0.5);
        assert!(without.segments.len() < all.segments.len());
        assert!(without.segments.iter().chain(&without.below).all(|[a, b]| a[1] <= 0.2 + 1e-4 && b[1] <= 0.2 + 1e-4), "only the wall");
        // a section through the table alone
        assert!(!section_at(&model, Shown::all(), [0.0, 1.5], [4.0, 1.5], 5.0).segments.is_empty());
        assert!(section_at(&model, shown, [0.0, 1.5], [4.0, 1.5], 5.0).segments.is_empty());
    }

    #[test]
    fn faces_of_one_piece_lose_the_line_between_them() {
        // two walls end to end, and a third of another piece against the second
        let square = |x: f32| vec![[x, 0.0], [x + 1.0, 0.0], [x + 1.0, 1.0], [x, 1.0]];
        let sides = |l: &[[f32; 2]]| (0..4).map(|k| [l[k], l[(k + 1) % 4]]).collect::<Vec<Segment>>();
        let fills: Vec<Fill> = [0.0, 1.0, 2.0].iter().map(|&x| Fill { loops: vec![square(x)], ..Fill::default() }).collect();
        let segments: Vec<Segment> = fills.iter().flat_map(|f| sides(&f.loops[0])).collect();
        let mut cut = Cut { segments, fills, ..Cut::default() };
        join(&mut cut, &|a, b| a.max(b) < 2);
        // the two sides at x = 1 are gone, those at x = 2 stay
        let upright_at = |x: f32| cut.segments.iter().filter(|s| (s[0][0] - x).abs() < 1e-6 && (s[1][0] - x).abs() < 1e-6).count();
        assert_eq!((upright_at(0.0), upright_at(1.0), upright_at(2.0), upright_at(3.0)), (1, 0, 2, 1));
        assert_eq!(cut.segments.len(), 10);
    }

    #[test]
    fn faces_of_one_piece_that_overlap_keep_the_outline_of_the_two_together() {
        // a floor whose edge reaches 42 mm into a wall, and a face of something else over both
        let face = |x0: f32, y0: f32, x1: f32, y1: f32| vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let of = |loops: Vec<[f32; 2]>, look| Fill { loops: vec![loops], look, ..Fill::default() };
        let fills = vec![of(face(0.0, 0.0, 0.2, 3.0), None), of(face(0.158, 0.5, 4.0, 0.7), None), of(face(0.1, 0.6, 0.15, 2.0), Some(([1; 3], [1; 3])))];
        let segments: Vec<Segment> = fills.iter().flat_map(|f| (0..4).map(|k| [f.loops[0][k], f.loops[0][(k + 1) % 4]]).collect::<Vec<_>>()).collect();
        let mut cut = Cut { segments, fills, ..Cut::default() };
        cut.join_alike();
        let mid = |s: &Segment| [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0];
        // nothing of the wall and the floor runs through the other
        assert!(cut.segments.iter().map(mid).all(|m| !(0.157..0.201).contains(&m[0]) || !(0.499..0.701).contains(&m[1])), "{:?}", cut.segments);
        // the wall's face is open where the floor meets it, over the floor's thickness
        let face: f32 = cut.segments.iter().filter(|s| (s[0][0] - 0.2).abs() < 1e-5 && (s[1][0] - 0.2).abs() < 1e-5).map(|s| (s[0][1] - s[1][1]).abs()).sum();
        assert!((face - 2.8).abs() < 1e-3, "{face}");
        // the other face keeps its four sides
        assert_eq!(cut.segments.iter().filter(|s| s.iter().all(|p| (0.099..0.151).contains(&p[0]))).count(), 4);
    }

    /// A view along the ground sees the box beside, and not the one behind; a box round part of the
    /// model cuts it back.
    #[test]
    fn a_view_hides_what_is_behind_and_is_cut_back_to_its_box() {
        let model = Model(vec![block("Wall", [0.0, 0.0, 0.0], [4.0, 2.0, 3.0]), block("Behind", [1.0, 3.0, 1.0], [2.0, 3.5, 2.0]), block("Beside", [6.0, 0.0, 0.0], [7.0, 1.0, 1.0])]);
        let north = [0.0, 1.0, 0.0];
        assert_eq!(view_axes(north), ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], north));
        let length = |cut: &Cut| cut.below.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum::<f32>();
        let whole: Cut = view_at(&model.scene(), Shown::all(), north, None);
        assert_eq!(whole.extent, Some(([0.0, 0.0], [7.0, 3.0])));
        assert!(!whole.below.iter().any(|[a, b]| a[0] > 0.9 && b[0] < 2.1 && a[1] > 0.9 && b[1] < 2.1 && a[1] < 2.1), "{:?}", whole.below);
        let half = Clip { min: glam::Vec3::new(-1.0, -1.0, -1.0), max: glam::Vec3::new(5.0, 5.0, 1.5), to_local: &|p| p, to_world: &|p| p };
        let half: Cut = view_at(&model.scene(), Shown::all(), north, Some(&half));
        let (lo, hi) = half.extent.expect("the lower half of the wall");
        assert!(lo[0].abs() < 0.01 && lo[1].abs() < 0.01 && (hi[0] - 4.0).abs() < 0.01 && (hi[1] - 1.5).abs() < 0.01, "{lo:?} {hi:?}");
        assert!(length(&half) < length(&whole));
    }

    #[test]
    fn a_slab_drawn_small_loses_its_cores_and_what_is_seen_through_them() {
        let square = |x: f32, y: f32, w: f32, h: f32| vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
        let sides = |l: &[[f32; 2]]| (0..4).map(|k| [l[k], l[(k + 1) % 4]]).collect::<Vec<Segment>>();
        // a slab with two cores, the second filled over a part; a wall with a niche as large
        let slab = Fill { layer: 0, loops: vec![square(0.0, 0.0, 1.2, 0.26), square(0.1, 0.04, 0.18, 0.18), square(0.5, 0.04, 0.18, 0.18)], ..Fill::default() };
        let plug = Fill { layer: 1, loops: vec![square(0.5, 0.04, 0.18, 0.18)], ..Fill::default() };
        let wall = Fill { layer: 2, loops: vec![square(3.0, 0.0, 1.0, 1.0), square(3.4, 0.4, 0.18, 0.18)], ..Fill::default() };
        let segments: Vec<Segment> = [&slab, &plug, &wall].iter().flat_map(|f| f.loops.iter().flat_map(|l| sides(l))).collect();
        let below: Vec<Segment> = vec![[[0.12, 0.1], [0.2, 0.1]], [[3.45, 0.5], [3.5, 0.5]], [[0.0, -1.0], [1.2, -1.0]]];
        let mut cut = Cut { segments, below, fills: vec![slab, plug, wall], ..Cut::default() };
        let whole = cut.clone();
        cut.fill_voids(|f| f.layer == 0, 0.1);
        assert_eq!(cut, whole, "cores large enough on paper stay");
        cut.fill_voids(|f| f.layer == 0, 0.3);
        assert_eq!(cut.fills.iter().map(|f| (f.layer, f.loops.len())).collect::<Vec<_>>(), [(0, 1), (2, 2)]);
        assert_eq!(cut.segments.len(), 4 + 8, "the slab's edge and the wall with its niche");
        assert_eq!(cut.below, whole.below[1..]);
    }

    /// Triangles without a place, a layer without any and a scene without layers draw nothing.
    #[test]
    fn an_empty_or_broken_scene_draws_nothing() {
        let broken = Layer { positions: vec![0.0, 0.0, 0.0], indices: vec![0, 1, 2, 7], ..Layer::default() };
        for model in [Model(Vec::new()), Model(vec![Layer::default()]), Model(vec![broken])] {
            assert_eq!(plan_at(&model, Shown::all(), 0.0, 1.0), Cut::default());
            assert_eq!(structural_at(&model, Shown::all(), 0.0, 1.0), Cut::default());
            assert_eq!(section_at(&model, Shown::all(), [0.0, 0.0], [1.0, 0.0], 5.0), Cut::default());
        }
    }
}

#[cfg(test)]
mod stamp_tests {
    use super::*;

    /// Each cut made is another to draw, even where it lies where an old one lay; the same lines
    /// are still the same cut.
    #[test]
    fn every_cut_has_a_stamp_of_its_own_and_equal_lines_stay_equal() {
        let (a, b) = (Stamp::new(), Stamp::new());
        assert_ne!(a.0, b.0);
        let one = Cut { stamp: a, ..Cut::<()>::default() };
        let other = Cut { stamp: b, ..Cut::<()>::default() };
        assert_eq!(one, other);
    }
}
