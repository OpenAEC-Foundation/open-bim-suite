//! The analysis model of what is modelled: a member for every beam, column and other structural
//! member along its axis, whichever way it runs (level, upright or sloping), and nodes where they
//! meet.
//!
//! Nothing is assumed that the model does not say:
//!
//! - **A node** lies where a connection joins two members, or where the end of one lies on the
//!   axis of the other. It is on the axis of the one that runs through; an end that stops short of
//!   it, or beside it, has a rigid offset from it.
//! - **A release** follows from the connection ([`bim_core::ConnectionDef::fixity`]): a hinge
//!   releases both bending moments, a known rotational stiffness is a spring about the strong axis.
//!   Where no connection says how two members meet they are taken as rigid, and a diagnostic says so.
//! - **A support** is at the end of a member with a connection to what is no member (the base
//!   plate of a column on a slab). No other end is supported.
//! - **A section** has the shape of the profile; **a material** is a name alone, without values.
//!
//! There are no loads in it.

use bim_core::{Element, ElementId, Fixity, LinearKind, Model, ProfileDef, Shape};
use bim_structural as sam;
use bim_structural::{sam_id, AnalysisModel, IdKind};
use glam::DVec3;
use std::collections::HashMap;

/// Two points this near each other are one node (metres).
const SAME: f64 = 1e-3;
/// How far the end of a member may lie from the axis of the one a connection joins it to (metres).
const FAR: f64 = 1.5;

/// One physical member, and what is found along it.
struct Bar<'a> {
    element: &'a Element,
    ends: [DVec3; 2],
    /// Which way the depth of its profile lies.
    up: DVec3,
    profile: ProfileDef,
    /// The node of either end, and how the end is held to it.
    nodes: [Option<usize>; 2],
    release: [Option<sam::Hinge>; 2],
    /// Whether a connection says how that end is held.
    said: [bool; 2],
    /// The nodes between its ends, by where they lie along it.
    between: Vec<(f64, usize)>,
}

impl Bar<'_> {
    /// Where along it (0 to 1) the point of its axis nearest to `p` lies, that point, and how far
    /// it is.
    fn nearest(&self, p: DVec3) -> (f64, DVec3, f64) {
        let [a, b] = self.ends;
        let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        let q = a.lerp(b, t);
        (t, q, q.distance(p))
    }

    /// Which of its ends lies at `q`, when one does.
    fn end_at(&self, q: DVec3) -> Option<usize> {
        (0..2).find(|k| self.ends[*k].distance(q) < SAME)
    }
}

/// The nodes under way: where they lie, whether that is on the axis of a member that runs through,
/// and which of them turned out to be one.
#[derive(Default)]
struct Nodes {
    at: Vec<(DVec3, bool)>,
    same: Vec<usize>,
    cells: HashMap<[i64; 3], Vec<usize>>,
}

impl Nodes {
    fn cell(p: DVec3) -> [i64; 3] {
        (p / (4.0 * SAME)).floor().to_array().map(|v| v as i64)
    }

    /// The node at `p`, made when there is none.
    fn put(&mut self, p: DVec3, through: bool) -> usize {
        let [x, y, z] = Self::cell(p);
        let around = (-1..=1).flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| [x + i, y + j, z + k])));
        let found = around.filter_map(|c| self.cells.get(&c)).flatten().copied().find(|n| self.at[*n].0.distance(p) < SAME);
        if let Some(n) = found {
            let n = self.of(n);
            self.at[n].1 |= through && self.at[n].0.distance(p) < SAME;
            return n;
        }
        self.at.push((p, through));
        self.same.push(self.same.len());
        self.cells.entry([x, y, z]).or_default().push(self.at.len() - 1);
        self.at.len() - 1
    }

    fn of(&self, mut n: usize) -> usize {
        while self.same[n] != n {
            n = self.same[n];
        }
        n
    }

    /// Makes `a` and `b` one node, where the one of the two that has to stay lies, else at `b`.
    /// Whether they can be.
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.of(a), self.of(b));
        if a == b {
            return true;
        }
        let (gone, stays) = if self.at[a].1 { (b, a) } else { (a, b) };
        if self.at[gone].1 {
            return false;
        }
        self.same[gone] = stays;
        true
    }
}

fn shape_of(profile: &ProfileDef) -> sam::Shape {
    match profile {
        ProfileDef::Rectangle { width, height } => sam::Shape::Rect { b: *width, h: *height },
        ProfileDef::Circle { diameter } => sam::Shape::Circle { d: *diameter },
        ProfileDef::ISection { height, width, web, flange } => sam::Shape::I { h: *height, b: *width, tw: *web, tf: *flange, r: 0.0, slope: 0.0 },
        ProfileDef::Catalogue { shape, .. } => shape.structural(),
        ProfileDef::Polygon { .. } => profile.profile().map_or(sam::Shape::Unknown, |p| sam::Shape::Polygon { outer: p.outer().to_vec(), holes: p.holes().to_vec() }),
    }
}

/// The release of a member's end by a connection that is `fixity`, `stiffness` in kNm/rad.
fn release(fixity: Fixity, stiffness: Option<f64>) -> Option<sam::Hinge> {
    match (fixity, stiffness) {
        (Fixity::Rigid, _) | (Fixity::SemiRigid, None) => None,
        (Fixity::Pinned, _) => Some(sam::Hinge { dofs: sam::hinge::expand("hinge")?, named: Some("hinge".into()) }),
        (Fixity::SemiRigid, Some(k)) => {
            let mut dofs = sam::dofs_all(sam::Dof::Fixed);
            dofs[4] = sam::Dof::Spring(k * 1000.0);
            Some(sam::Hinge { dofs, named: None })
        }
    }
}

/// The support a connection that is `fixity` gives the end of a member.
fn support(fixity: Fixity, stiffness: Option<f64>) -> Option<sam::Support> {
    let name = if fixity == Fixity::Rigid { "fixed" } else { "pinned" };
    let mut dofs = sam::support::expand(name)?;
    let spring = stiffness.filter(|_| fixity == Fixity::SemiRigid);
    if let Some(k) = spring {
        (dofs[3], dofs[4]) = (sam::Dof::Spring(k * 1000.0), sam::Dof::Spring(k * 1000.0));
    }
    let preset = sam::support::classify(&dofs, sam::Dimension::Space3d);
    Some(sam::Support { dofs, frame: sam::DofFrame::Global, named: spring.is_none().then(|| name.to_string()), preset })
}

/// How far `p` lies from element `id` of `model`, by the box around it.
fn away(model: &Model, id: ElementId, p: DVec3) -> Option<f64> {
    let origin = model.grid.origin(model.get(id)?.tile);
    let parts = model.evaluate(id).ok()?;
    let (lo, hi) = parts.iter().map(|part| part.solid.bounds()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    Some(p.clamp(lo + origin, hi + origin).distance(p))
}

/// The analysis model of `model`, called `name`; `material` gives the name of what an element is
/// made of. `None` when nothing in it is a structural member.
pub fn analysis_model(model: &Model, name: &str, material: &dyn Fn(&Element) -> Option<String>) -> Option<AnalysisModel> {
    let mut bars: Vec<Bar> = model
        .iter()
        .filter(|e| e.linear_kind().is_some_and(LinearKind::is_member))
        .filter_map(|e| {
            let Shape::Linear(l) = e.shape_in_project(&model.grid) else { return None };
            let (axes, _) = bim_core::element::linear_axes(&l).ok()?;
            Some(Bar { element: e, ends: [l.start, l.end], up: axes.y, profile: l.profile, nodes: [None; 2], release: [None, None], said: [false; 2], between: Vec::new() })
        })
        .collect();
    if bars.is_empty() {
        return None;
    }
    let place: HashMap<ElementId, usize> = bars.iter().enumerate().map(|(k, b)| (b.element.id, k)).collect();
    let mut nodes = Nodes::default();
    let mut notes: Vec<sam::Diagnostic> = Vec::new();
    let member_id = |id: ElementId| sam_id(IdKind::Member, id.0);
    let mut note = |id: ElementId, code: &str, message: String| notes.push(sam::Diagnostic { object: Some(member_id(id)), code: code.into(), message });

    // where a connection joins two members, and where one ends on something else
    let mut held: Vec<(usize, usize, sam::Support)> = Vec::new();
    for e in model.iter() {
        let Shape::Connection(c) = &e.shape else { continue };
        let fixity = c.fixity();
        let (members, rest): (Vec<ElementId>, Vec<ElementId>) = c.members().partition(|id| place.contains_key(id));
        if let ([only], [on]) = (&members[..], &rest[..]) {
            let k = place[only];
            let near = [0, 1].map(|end| away(model, *on, bars[k].ends[end]).unwrap_or(f64::INFINITY));
            let end = usize::from(near[1] < near[0]);
            if let Some(support) = fixity.filter(|_| near[end] < FAR).and_then(|f| support(f, c.stiffness)) {
                held.push((k, end, support));
            }
            continue;
        }
        let Some((first, others)) = members.split_first() else { continue };
        for other in others {
            let (a, b) = (place[first], place[other]);
            // the end that lies nearest to the axis of the other stops there: that of the
            // secondary where it makes no difference
            let near = |end_of: usize, on: usize, end: usize| (bars[on].nearest(bars[end_of].ends[end]).2, end_of, on, end);
            let best = [near(b, a, 0), near(b, a, 1), near(a, b, 0), near(a, b, 1)].into_iter().reduce(|x, y| if y.0 < x.0 - SAME { y } else { x });
            let Some((_, stops, runs, end)) = best.filter(|x| x.0 < FAR) else {
                note(*other, "joined-apart", format!("The axes of {} and {} lie too far apart for one node", bars[a].element.name, bars[b].element.name));
                continue;
            };
            if !attach(&mut bars, &mut nodes, stops, end, runs) {
                note(bars[stops].element.id, "end-joined-twice", format!("An end of {} is joined to two members at different places; it is on the first", bars[stops].element.name));
                continue;
            }
            if let Some(f) = fixity {
                bars[stops].release[end] = release(f, c.stiffness);
                bars[stops].said[end] = true;
            }
        }
    }
    // the ends that lie on the axis of another without a connection
    for k in 0..bars.len() {
        for end in 0..2 {
            let p = bars[k].ends[end];
            let on: Vec<usize> = (0..bars.len()).filter(|&o| o != k && bars[o].nearest(p).2 < SAME).collect();
            for o in on {
                if attach(&mut bars, &mut nodes, k, end, o) && !bars[k].said[end] && bars[o].end_at(p).is_none_or(|e| o > k && !bars[o].said[e]) {
                    note(bars[k].element.id, "release-not-said", format!("No connection says how {} is held by {}: taken as rigid", bars[k].element.name, bars[o].element.name));
                }
            }
        }
    }
    // the ends that meet nothing
    for bar in &mut bars {
        for end in 0..2 {
            if bar.nodes[end].is_none() {
                bar.nodes[end] = Some(nodes.put(bar.ends[end], false));
            }
        }
    }

    let source = sam::SourceInfo { format: "open-bim-suite".into(), file: name.into(), application: Some("Open BIM Suite".into()), eccentricity_policy: sam::EccentricityPolicy::Explicit, ..Default::default() };
    let mut out = AnalysisModel::new(1, name, source);
    out.kind = sam::ModelKind::PhysicalAxes;
    let mut number: HashMap<usize, usize> = HashMap::new();
    for bar in &bars {
        let on = [bar.nodes[0]].into_iter().flatten().chain(bar.between.iter().map(|b| b.1)).chain(bar.nodes[1]);
        for n in on.map(|n| nodes.of(n)) {
            number.entry(n).or_insert_with(|| {
                let k = out.nodes.len();
                let approximate = bar.nearest(nodes.at[n].0).2 >= SAME;
                out.nodes.push(sam::Node { id: sam_id(IdKind::Node, k as u64 + 1), number: (k + 1).to_string(), p: nodes.at[n].0, frame: None, support: None, origin: sam::NodeOrigin::DerivedFromPhysical { element: bar.element.id.0, approximate } });
                k
            });
        }
    }
    let node = |n: usize| number[&nodes.of(n)];
    for (k, end, support) in held {
        if let Some(n) = bars[k].nodes[end] {
            out.nodes[node(n)].support.get_or_insert(support);
        }
    }
    for bar in &bars {
        let e = bar.element;
        let Some(ends) = bar.nodes[0].zip(bar.nodes[1]).map(|(a, b)| [node(a), node(b)]) else { continue };
        if ends[0] == ends[1] {
            note(e.id, "no-length", format!("{} has no length between its nodes and is left out", e.name));
            continue;
        }
        let made_of = e.grade.clone().filter(|g| !g.trim().is_empty()).or_else(|| material(e));
        let material = made_of.map(|name| match out.materials.iter().find(|m| m.name == name) {
            Some(m) => m.id,
            None => {
                let id = sam_id(IdKind::Material, out.materials.len() as u64 + 1);
                out.materials.push(sam::Material { id, name, e: None, g: None, nu: None, density: None, alpha_t: None });
                id
            }
        });
        let (name, shape) = (bar.profile.name(), shape_of(&bar.profile));
        let section = match out.sections.iter().find(|s| s.name == name && s.shape == shape) {
            Some(s) => s.id,
            None => {
                let id = sam_id(IdKind::Section, out.sections.len() as u64 + 1);
                let (props, props_source) = sam::section::compute(&shape, None);
                out.sections.push(sam::Section { id, name, shape, props, props_source, imported: None, material: None });
                id
            }
        };
        let mut between = bar.between.clone();
        between.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut on: Vec<usize> = vec![ends[0]];
        for n in between.into_iter().map(|b| node(b.1)) {
            if !on.contains(&n) && n != ends[1] {
                on.push(n);
            }
        }
        on.push(ends[1]);
        let offset = |k: usize| {
            let by = bar.ends[k] - out.nodes[ends[k]].p;
            if by.length() < SAME { DVec3::ZERO } else { by }
        };
        // (square to the line between its nodes, which an offset turns a little from its own axis)
        let [from, to] = ends.map(|n| out.nodes[n].p);
        let up = sam::frame::member_frame(from, to, bar.up).or_else(|_| sam::frame::member_frame(from, to, sam::frame::default_z_ref(to - from))).map_or(bar.up, |f| f.z);
        out.members.push(sam::Member {
            id: member_id(e.id),
            number: e.mark.clone().unwrap_or_else(|| e.name.clone()),
            kind: sam::MemberKind::Beam,
            nodes: on.into_iter().map(|n| out.nodes[n].id).collect(),
            geometry: sam::Curve::Line,
            z_ref: up,
            orientation: sam::Orientation::RefVector(bar.up),
            section: Some((section, None)),
            section_rotation: 0.0,
            insertion: sam::Insertion { end_offsets: [offset(0), offset(1)], end_offset_frame: sam::OffsetFrame::Global, ..Default::default() },
            releases: bar.release.clone(),
            material,
            links: vec![e.id.0],
        });
    }
    out.diagnostics = notes;
    out.rebuild_index();
    Some(out)
}

/// Puts `end` of bar `stops` on the axis of bar `runs`. Whether it can be: not when it is on
/// another member at another place already.
fn attach(bars: &mut [Bar], nodes: &mut Nodes, stops: usize, end: usize, runs: usize) -> bool {
    let (t, q, _) = bars[runs].nearest(bars[stops].ends[end]);
    let there = match bars[runs].end_at(q) {
        // (at the end of the one that runs through: the node that end is on)
        Some(at) => match bars[runs].nodes[at] {
            Some(n) => n,
            None => {
                let n = nodes.put(q, false);
                bars[runs].nodes[at] = Some(n);
                n
            }
        },
        None => {
            let n = nodes.put(q, true);
            if nodes.at[nodes.of(n)].0.distance(q) >= SAME {
                return false;
            }
            if !bars[runs].between.iter().any(|b| b.1 == n) {
                bars[runs].between.push((t, n));
            }
            n
        }
    };
    match bars[stops].nodes[end] {
        Some(n) => nodes.join(n, there),
        None => {
            bars[stops].nodes[end] = Some(there);
            true
        }
    }
}

/// The analysis model of `model` as a `sam-json` file. `None` when there is no member in it.
pub fn sam_json(model: &Model, name: &str, material: &dyn Fn(&Element) -> Option<String>) -> Option<String> {
    let made = analysis_model(model, name, material)?;
    Some(sam::exchange::write(&sam::SamDocument { origin: made.nodes.first().map_or(DVec3::ZERO, |n| n.p.floor()), source: made.source.clone(), models: vec![made] }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_core::join::{BasePlate, EndPlate, FinPlate};
    use bim_core::{ConnectionDef, ConnectionKind, LinearDef, TileGrid};

    fn member(m: &mut Model, a: [f64; 3], b: [f64; 3], profile: &str) -> ElementId {
        let shape = Shape::Linear(LinearDef { role: Default::default(), start: a.into(), end: b.into(), profile: ProfileDef::steel(profile).unwrap(), roll: 0.0 });
        let mut e = Element::in_project(&m.grid, "Member", None, shape);
        e.grade = Some("S235".into());
        m.add(e).unwrap()
    }

    fn joined(m: &mut Model, kind: ConnectionKind, a: ElementId, b: ElementId, stiffness: Option<f64>) {
        // (as it is kept: whether its plates fit is not what is asked here)
        let mut e = Element::in_project(&m.grid, "Joint", None, Shape::Connection(ConnectionDef { stiffness, ..ConnectionDef::new(kind, a, b) }));
        e.id = ElementId(m.iter().map(|e| e.id.0).max().unwrap_or(0) + 1);
        m.insert(e);
    }

    #[test]
    fn a_sloping_beam_is_a_member_between_the_nodes_of_what_it_meets() {
        let mut m = Model::new(TileGrid::default());
        let low = member(&mut m, [0.0, 0.0, 0.0], [0.0, 0.0, 3.0], "HEA 200");
        let high = member(&mut m, [6.0, 0.0, 0.0], [6.0, 0.0, 6.0], "HEA 200");
        // on the head of the one, halfway up the other, where it stops at the face
        let rafter = member(&mut m, [0.0, 0.0, 3.0], [5.9, 0.0, 5.0], "IPE 200");
        joined(&mut m, ConnectionKind::EndPlate(EndPlate::default()), low, rafter, None);
        joined(&mut m, ConnectionKind::FinPlate(FinPlate::default()), high, rafter, None);
        let made = analysis_model(&m, "Frame", &|_| None).unwrap();
        assert_eq!((made.members.len(), made.nodes.len(), made.sections.len(), made.materials.len()), (3, 5, 2, 1));
        assert_eq!(made.kind, sam::ModelKind::PhysicalAxes);
        let of = |id: ElementId| made.member(sam_id(IdKind::Member, id.0)).unwrap();
        let (beam, post) = (of(rafter), of(high));
        // it shares its nodes with both posts; the high one goes on past it
        assert_eq!(beam.nodes[0], of(low).nodes[1]);
        assert_eq!((post.nodes.len(), post.nodes[1]), (3, beam.nodes[1]));
        assert_eq!(made.node(beam.nodes[1]).unwrap().p, DVec3::new(6.0, 0.0, 5.0));
        // the piece from the axis of the post to its face is a rigid offset
        assert!((beam.insertion.end_offsets[1] - DVec3::new(-0.1, 0.0, 0.0)).length() < 1e-9 && beam.insertion.end_offsets[0] == DVec3::ZERO);
        // rigid at the end plate, a hinge at the fin plate
        assert!(beam.releases[0].is_none());
        assert_eq!(beam.releases[1].as_ref().and_then(|h| h.named.as_deref()), Some("hinge"));
        // its depth stands square to its slope, in the vertical plane through it
        let (a, b) = made.member_ends(beam).unwrap();
        let frame = sam::frame::member_frame(a, b, beam.z_ref).unwrap();
        assert!(frame.y.z.abs() < 1e-9 && frame.z.z > 0.9 && (b - a).z > 1.9);
        assert_eq!(beam.links, [rafter.0]);
        assert!(made.nodes.iter().all(|n| n.support.is_none()) && made.diagnostics.is_empty(), "{:?}", made.diagnostics);
        // as a file it is a good one, and says the same
        let text = sam_json(&m, "Frame", &|_| None).unwrap();
        let read = sam::exchange::read(&text).expect("a file that checks");
        assert_eq!((read.models[0].members.len(), read.models[0].nodes.len()), (3, 5));
        assert!((read.models[0].member(beam.id).unwrap().insertion.end_offsets[1].x + 0.1).abs() < 1e-9);
    }

    #[test]
    fn a_base_plate_is_a_support_a_stiffness_a_spring_and_what_is_not_said_is_noted() {
        let mut m = Model::new(TileGrid::default());
        let form = bim_core::PlanarForm::Slab { outline: vec![glam::DVec2::new(-1.0, -1.0), glam::DVec2::new(9.0, -1.0), glam::DVec2::new(9.0, 1.0), glam::DVec2::new(-1.0, 1.0)], holes: Vec::new(), top: 0.0, role: bim_core::SlabRole::Floor, bulges: Vec::new(), slope: None };
        let slab = Element::in_project(&m.grid, "Slab", None, Shape::Planar(bim_core::PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: None }));
        let slab = m.add(slab).unwrap();
        let post = member(&mut m, [0.0, 0.0, 3.0], [0.0, 0.0, 0.0], "HEA 200");
        let beam = member(&mut m, [0.0, 0.0, 3.0], [4.0, 0.0, 4.0], "IPE 200");
        // a purlin across it, that nothing joins to it
        let across = member(&mut m, [2.0, 0.0, 3.5], [2.0, 3.0, 3.5], "IPE 200");
        joined(&mut m, ConnectionKind::BasePlate(BasePlate::default()), slab, post, None);
        joined(&mut m, ConnectionKind::EndPlate(EndPlate::default()), post, beam, Some(25_000.0));
        let made = analysis_model(&m, "Frame", &|_| Some("steel".into())).unwrap();
        let held: Vec<&sam::Node> = made.nodes.iter().filter(|n| n.support.is_some()).collect();
        assert_eq!(held.len(), 1);
        assert_eq!((held[0].p, held[0].support.as_ref().unwrap().preset), (DVec3::ZERO, sam::SupportPreset::Pinned));
        let of = |id: ElementId| made.member(sam_id(IdKind::Member, id.0)).unwrap();
        assert_eq!(of(beam).releases[0].as_ref().unwrap().dofs[4], sam::Dof::Spring(25e6));
        assert_eq!((of(beam).nodes.len(), of(beam).nodes[1]), (3, of(across).nodes[0]));
        assert_eq!(made.diagnostics.iter().map(|d| (d.code.as_str(), d.object)).collect::<Vec<_>>(), [("release-not-said", Some(of(across).id))]);
        // without a member there is no model
        m.remove_all(&[post, beam, across]);
        assert!(analysis_model(&m, "Frame", &|_| None).is_none());
    }
}
