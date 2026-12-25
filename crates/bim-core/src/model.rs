//! The model: elements by id over a tile grid, and their evaluation to solids.
//!
//! Elements hold definitions; [`Model::evaluate`] derives their solids. A connection joins linear
//! elements ([`crate::join`]): it trims their ends, takes material out of them and adds to them, so
//! a member is evaluated with the connections that name it; the connection's own parts (plates,
//! bolts) are its body. A connection that cannot be made is refused by its own evaluation and
//! leaves its members as they are.

use crate::element::{opening_solids, planar_parts, ConnectionDef, ConnectionKind, Element, ElementId, LinearDef, LinearKind, Opening, PlanarDef, PlanarForm, PointDef, Shape};
use glam::{DVec2, DVec3};
use crate::join::{self, JoinKind, JoinResult, Member, MemberEnd};
use crate::solid::{Plane, Solid};
use crate::tile::{TileGrid, TileKey};
use crate::boolean::{boolean, difference, BooleanOp};
use crate::connector;
use crate::Refusal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod connectors;
mod held;
mod nodes;
mod ports;
pub use ports::{ServicePort, ServicePorts};

/// A door or window stands in a wall when its foot lies within the wall and this far beside it (metres).
const STANDS_IN: f64 = 0.01;
/// Its foot may lie this far under the wall's (metres): a door on the floor, the wall on a bed of
/// mortar.
const UNDER: f64 = 0.1;
/// Less of it than this within the wall's height is no opening (metres): one of the storey over
/// it that starts at the wall's top.
const SHOWS: f64 = 1e-3;
/// And faces along it: the sine of the angle between them is at most this.
const FACES_ALONG: f64 = 0.02;

/// How far apart (metres) the ends of members may be and still be joined.
pub const JOIN_TOLERANCE: f64 = 1e-3;

/// A solid of an element, in the frame of the element's tile.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The IFC class of the part (a curtain wall's members are `IfcMember`).
    pub class: &'static str,
    pub tile: TileKey,
    pub solid: Solid,
    /// What it is made of: the material key of its layer, for a planar element with a build-up.
    pub material: Option<String>,
}

/// The elements of a project over its tile grid.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub grid: TileGrid,
    elements: BTreeMap<ElementId, held::Held>,
    next: u64,
    /// The grid lines the project is set out on (see [`crate::datum`]).
    #[serde(default)]
    pub(crate) grids: Vec<crate::datum::GridDef>,
    /// The groups of elements (see [`crate::group`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) groups: Vec<crate::group::Group>,
    /// The numberings kept with the project (see [`crate::numbering`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) numberings: Vec<crate::numbering::Rule>,
    /// What the user says of the systems of the building services (see [`crate::service_system`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) systems: Vec<crate::service_system::NamedSystem>,
    /// Where to look for what an element is made with (see [`Index`]): found when first asked
    /// for, and kept up to date with every element put in or taken out.
    #[serde(skip)]
    index: Kept,
}

/// What evaluating an element looks up among the others, so it does not go through all of them:
/// a model of twenty thousand walls is not read twenty thousand times over.
#[derive(Debug, Default, PartialEq)]
struct Index {
    /// The connections each element is a member of, in id order.
    joints: std::collections::HashMap<ElementId, Vec<ElementId>>,
    /// The doors and windows, in id order.
    openings: Vec<ElementId>,
    /// The cast-in items each element holds, in id order.
    cast_ins: std::collections::HashMap<ElementId, Vec<ElementId>>,
    /// The walls by the cells of a square grid (in the project's own coordinates) their boxes,
    /// a little larger than they are, lie in; each cell's in id order.
    walls: std::collections::HashMap<(i64, i64), Vec<ElementId>>,
    /// The walls too long for the grid: looked at for every point.
    long_walls: Vec<ElementId>,
    /// See [`Model::volumes`], once asked for.
    volumes: std::sync::OnceLock<(f64, f64)>,
    /// See [`Model::keep_joins`].
    joins: KeptJoins,
}

/// What a connection does to its members (their ids, in order), or why it cannot be made.
type MadeJoin = Result<(Vec<ElementId>, JoinResult), Refusal>;

/// The joins kept while they are asked for over and over (see [`Model::keep_joins`]).
#[derive(Debug, Default)]
struct KeptJoins(std::sync::Mutex<JoinsUnderWay>);

#[derive(Debug, Default)]
struct JoinsUnderWay {
    /// How many keep them: with none left they go.
    keepers: usize,
    made: std::collections::HashMap<ElementId, std::sync::Arc<std::sync::OnceLock<std::sync::Arc<MadeJoin>>>>,
}

impl KeptJoins {
    fn lock(&self) -> std::sync::MutexGuard<'_, JoinsUnderWay> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// (No part of what an index says: only what was worked out from it.)
impl PartialEq for KeptJoins {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Keeps the joins of a model made as long as it lives (see [`Model::keep_joins`]).
#[must_use]
pub struct JoinsKept<'a>(&'a Model);

impl Drop for JoinsKept<'_> {
    fn drop(&mut self) {
        let mut joins = self.0.index().joins.lock();
        joins.keepers -= 1;
        if joins.keepers == 0 {
            joins.made = Default::default();
        }
    }
}

/// The size of the cells walls are found by (metres), and how many cells a wall may lie in.
const CELL: f64 = 4.0;
const MOST_CELLS: i64 = 1024;

/// Puts `id` in its place in a list in id order.
fn put_in(ids: &mut Vec<ElementId>, id: ElementId) {
    if let Err(at) = ids.binary_search(&id) {
        ids.insert(at, id);
    }
}

/// Takes `id` out of the list of `key`; a list with nothing left in it goes.
fn take_from<K: std::hash::Hash + Eq>(lists: &mut std::collections::HashMap<K, Vec<ElementId>>, key: K, id: ElementId) {
    let Some(ids) = lists.get_mut(&key) else { return };
    if let Ok(at) = ids.binary_search(&id) {
        ids.remove(at);
    }
    if ids.is_empty() {
        lists.remove(&key);
    }
}

/// The cells `e` is found by when it is a wall: those its box in plan lies in, larger by its half
/// thickness and what counts as touching; `None` for one too long for the grid.
fn wall_cells(grid: &TileGrid, e: &Element, start: DVec2, end: DVec2, thickness: f64) -> Option<Vec<(i64, i64)>> {
    let origin = grid.origin(e.tile).truncate();
    let reach = thickness.abs() / 2.0 + 4.0 * JOIN_TOLERANCE;
    let (lo, hi) = (start.min(end) + origin - reach, start.max(end) + origin + reach);
    let cell = |v: f64| (v / CELL).floor() as i64;
    let (x0, x1, y0, y1) = (cell(lo.x), cell(hi.x), cell(lo.y), cell(hi.y));
    if !(lo.is_finite() && hi.is_finite()) || (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) > MOST_CELLS {
        return None;
    }
    Some((x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))).collect())
}

impl Index {
    /// Puts `e` in, or takes it out: what it costs is what `e` itself is found by, however many
    /// elements there are.
    fn note(&mut self, grid: &TileGrid, e: &Element, there: bool) {
        self.volumes = Default::default();
        if let Some(c) = &e.cast_in {
            if there { put_in(self.cast_ins.entry(c.host).or_default(), e.id) } else { take_from(&mut self.cast_ins, c.host, e.id) }
        }
        match &e.shape {
            Shape::Connection(c) => {
                for m in c.members() {
                    if there { put_in(self.joints.entry(m).or_default(), e.id) } else { take_from(&mut self.joints, m, e.id) }
                }
            }
            Shape::Point(PointDef { opening: Some(_), .. }) => {
                if there { put_in(&mut self.openings, e.id) } else { self.openings.retain(|id| *id != e.id) }
            }
            Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => match wall_cells(grid, e, *start, *end, p.total_thickness()) {
                None if there => put_in(&mut self.long_walls, e.id),
                None => self.long_walls.retain(|id| *id != e.id),
                Some(cells) => for cell in cells {
                    if there { put_in(self.walls.entry(cell).or_default(), e.id) } else { take_from(&mut self.walls, cell, e.id) }
                },
            },
            _ => {}
        }
    }
}

/// The index of a model's elements, made when first asked for. It is no part of what the model
/// is: a copy finds its own, and two models are the same whatever they have found.
#[derive(Debug, Default)]
struct Kept(std::sync::OnceLock<Index>);

impl Clone for Kept {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for Kept {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// How near two points are to count as one (metres).
const TOUCH: f64 = 1e-3;

/// How far the profile of a member reaches from its axis (metres).
fn outer_radius(def: &LinearDef) -> f64 {
    def.profile.profile().map_or(0.0, |p| p.outer().iter().map(|q| q.length()).fold(0.0, f64::max))
}

/// Whether `l` is a block standing up that is wider than it is high, as a pile cap: beams run into
/// it, it is no column that ends under one.
pub fn is_block(l: &LinearDef) -> bool {
    let run = l.end - l.start;
    let Ok(p) = l.profile.profile() else { return false };
    let (lo, hi) = p.outer().iter().fold((glam::DVec2::INFINITY, glam::DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
    run.truncate().length() <= 1e-6 && (hi - lo).max_element() > run.length()
}

/// Whether the profile of `l` fills at least half the box round it, as one of concrete or timber
/// does and one of rolled steel does not.
fn is_full(l: &LinearDef) -> bool {
    let Ok(p) = l.profile.profile() else { return false };
    let (lo, hi) = p.outer().iter().fold((glam::DVec2::INFINITY, glam::DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
    let size = hi - lo;
    p.area() > 0.5 * size.x * size.y
}

/// Whether what is of service `a` connects to what is of `b`: the same service, or either of none.
fn serves(a: Option<crate::element::Service>, b: Option<crate::element::Service>) -> bool {
    a.is_none() || b.is_none() || a == b
}

/// What the volume of an element counts as in [`Model::volumes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volumed {
    Wall,
    Slab,
}

impl Volumed {
    /// `None` for an element whose volume is not counted.
    pub fn of(element: &Element) -> Option<Self> {
        match &element.shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => Some(Self::Wall),
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => Some(Self::Slab),
            // (a floor laid of slabs)
            Shape::System(s) if s.lies() => Some(Self::Slab),
            _ => None,
        }
    }
}

impl Model {
    pub fn new(grid: TileGrid) -> Self {
        Self { grid, elements: BTreeMap::new(), next: 1, grids: Vec::new(), groups: Vec::new(), numberings: Vec::new(), systems: Vec::new(), index: Kept::default() }
    }

    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    pub fn get(&self, id: ElementId) -> Option<&Element> {
        self.elements.get(&id).map(|e| &**e)
    }

    /// The next name `base` with a number: `from`, or the first number after it that no element
    /// has with that name (one of them may have gone, so counting alone gives a name twice).
    pub fn free_name(&self, base: &str, from: usize) -> String {
        let named = |n: usize| format!("{base} {n}");
        let first = named(from);
        if !self.iter().any(|e| e.name == first) {
            return first;
        }
        let taken: std::collections::HashSet<&str> = self.iter().map(|e| e.name.as_str()).collect();
        (from + 1..).map(named).find(|n| !taken.contains(n.as_str())).unwrap_or(first)
    }

    /// The elements in id order.
    pub fn iter(&self) -> impl Iterator<Item = &Element> {
        self.elements.values().map(|e| &**e)
    }

    fn index(&self) -> &Index {
        self.index.0.get_or_init(|| {
            let mut index = Index::default();
            for e in self.iter() {
                index.note(&self.grid, e, true);
            }
            index
        })
    }

    /// Keeps what each connection does to its members once it is worked out, until what this
    /// gives is dropped. A connection is asked for by itself and by each of its members, several
    /// times over: whoever evaluates many elements keeps them, on any number of threads. (The
    /// model cannot change meanwhile: it is lent.)
    pub fn keep_joins(&self) -> JoinsKept<'_> {
        self.index().joins.lock().keepers += 1;
        JoinsKept(self)
    }

    /// What connection `e` does to its members: as kept, where the joins are and it is one of
    /// this model's own, else worked out now.
    fn join_of(&self, e: &Element) -> std::sync::Arc<MadeJoin> {
        let Shape::Connection(c) = &e.shape else { return std::sync::Arc::new(Err(Refusal::Missing)) };
        let own = self.get(e.id).is_some_and(|own| std::ptr::eq(own, e));
        let slot = {
            let mut joins = self.index().joins.lock();
            (own && joins.keepers > 0).then(|| joins.made.entry(e.id).or_default().clone())
        };
        let make = || std::sync::Arc::new(self.join(c));
        slot.map_or_else(make, |slot| slot.get_or_init(make).clone())
    }

    /// Puts `element` in under its id, in the place of the one that is there.
    fn put(&mut self, element: Element) {
        let (id, held) = (element.id, held::Held::new(element));
        let old = self.elements.insert(id, held);
        if let Some(index) = self.index.0.get_mut() {
            if let Some(old) = &old {
                index.note(&self.grid, old, false);
            }
            index.note(&self.grid, &self.elements[&id], true);
        }
    }

    /// Takes element `id` out.
    fn take_out(&mut self, id: ElementId) -> Option<Element> {
        let old = self.elements.remove(&id)?;
        if let Some(index) = self.index.0.get_mut() {
            index.note(&self.grid, &old, false);
        }
        Some(old.take())
    }

    /// Takes out `id`, of which what it stood on is gone. A fitting of three runs or more stays
    /// with those that are left: a cross that loses a branch is a tee. When all are there still,
    /// those of `moved` go.
    fn loosen(&mut self, id: ElementId, moved: &[ElementId]) -> Option<Element> {
        if let Some(rest) = self.without_branch(id, moved) {
            self.put(rest);
            return None;
        }
        self.take_out(id)
    }

    /// The ids of the cast-in items element `host` holds, in id order.
    pub fn cast_ins_of(&self, host: ElementId) -> Vec<ElementId> {
        self.index().cast_ins.get(&host).cloned().unwrap_or_default()
    }

    /// The connections element `id` is a member of, in id order.
    pub fn connections_of(&self, id: ElementId) -> impl Iterator<Item = &Element> {
        self.index().joints.get(&id).into_iter().flatten().filter_map(|c| self.get(*c))
    }

    /// The joints wall `id` makes with other walls, as they are made: at its start and end per
    /// height band, and where walls cross it, each with its finish (a mitre, a bevelled sharp
    /// corner, running through, stopping at a face, cut, or left unjoined). Empty for an element
    /// that is no wall or meets none.
    pub fn wall_joints(&self, id: ElementId) -> Vec<crate::joins::WallJoint> {
        self.get(id).and_then(|e| crate::joins::wall_join(self, e)).map(|j| j.joints).unwrap_or_default()
    }

    /// The walls that may reach into the box from `lo` to `hi` in plan (in the project's own
    /// coordinates), in id order: every wall whose footprint reaches into it is among them. A box
    /// over too many cells gives all walls.
    pub(crate) fn walls_in(&self, lo: DVec2, hi: DVec2) -> Vec<&Element> {
        let cell = |v: f64| (v / CELL).floor() as i64;
        let (x0, x1, y0, y1) = (cell(lo.x), cell(hi.x), cell(lo.y), cell(hi.y));
        if !(lo.is_finite() && hi.is_finite()) || (x1 - x0 + 1).saturating_mul(y1 - y0 + 1) > MOST_CELLS {
            return self.iter().filter(|e| matches!(e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }))).collect();
        }
        let index = self.index();
        let mut ids: Vec<ElementId> = index.long_walls.clone();
        for x in x0..=x1 {
            for y in y0..=y1 {
                ids.extend(index.walls.get(&(x, y)).into_iter().flatten());
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter().filter_map(|id| self.get(id)).collect()
    }

    /// Adds `element` under a new id, if it evaluates; a refusal leaves the model as it was.
    pub fn add(&mut self, mut element: Element) -> Result<ElementId, Refusal> {
        let id = ElementId(self.next.max(1));
        element.id = id;
        // A copy is a new pile. Zero requests the next issued number on refresh.
        element.kind_data.issued_afresh();
        // (and the mark of what it was copied from is that one's)
        element.mark = None;
        element.rehome(&self.grid);
        self.evaluate_element(&element)?;
        self.put(element);
        self.next = id.0 + 1;
        Ok(id)
    }

    /// Adds `elements` in one go, each under a new id, if every one of them evaluates among the
    /// others: what is looked up to evaluate them is found once for all. A refusal leaves the model
    /// as it was and says which of them it was (its place in the list).
    pub fn add_all(&mut self, elements: Vec<Element>) -> Result<Vec<ElementId>, (usize, Refusal)> {
        let mut next = self.clone();
        let mut ids = Vec::with_capacity(elements.len());
        for mut element in elements {
            let id = ElementId(next.next.max(1));
            element.id = id;
            element.kind_data.issued_afresh();
            element.mark = None;
            element.rehome(&next.grid);
            next.insert(element);
            ids.push(id);
        }
        for (k, id) in ids.iter().enumerate() {
            next.evaluate_element(&next.elements[id]).map_err(|refusal| (k, refusal))?;
        }
        *self = next;
        Ok(ids)
    }

    /// Removes the elements `ids` as [`Model::remove`] does each, looking through the model once.
    /// Returns what went.
    pub fn remove_all(&mut self, ids: &[ElementId]) -> Vec<Element> {
        let mut gone: std::collections::BTreeSet<ElementId> = ids.iter().copied().collect();
        gone.extend(ids.iter().flat_map(|id| self.cast_ins_of(*id)));
        let joined: std::collections::BTreeSet<ElementId> = gone.iter().flat_map(|id| self.connections_of(*id).map(|e| e.id)).filter(|id| !gone.contains(id)).collect();
        let mut removed: Vec<Element> = gone.iter().filter_map(|id| self.take_out(*id)).collect();
        removed.extend(joined.into_iter().filter_map(|id| self.loosen(id, &[])));
        removed.sort_by_key(|e| e.id);
        self.ungroup_removed(&removed);
        removed
    }

    /// Puts `element` back under its own id (reading a file): kept even when it does not evaluate,
    /// so nothing is lost; its evaluation reports the refusal.
    pub fn insert(&mut self, element: Element) {
        self.next = self.next.max(element.id.0 + 1);
        self.put(element);
    }

    /// Changes an element, if the change evaluates.
    pub fn replace(&mut self, mut element: Element) -> Result<(), Refusal> {
        if !self.elements.contains_key(&element.id) {
            return Err(Refusal::Missing);
        }
        element.rehome(&self.grid);
        let previous = &self.elements[&element.id];
        if (previous.shape != element.shape || previous.type_connectors != element.type_connectors)
            && (previous.linear_kind().is_some_and(LinearKind::is_service) || !previous.connectors().is_empty()) {
            return self.edit_connected(vec![element], &[]).map(|_| ());
        }
        // An imported branch often ends on the physical face. Keep that reference
        // even when a smaller section puts its old end beyond the search radius.
        if let Some(changes) = self.face_followers(&element)? {
            let mut next = self.clone();
            let id = element.id;
            next.insert(element);
            for e in &changes { next.insert(e.clone()); }
            for k in std::iter::once(id).chain(changes.iter().map(|e| e.id)) {
                if next.evaluate(k)?.is_empty() { return Err(Refusal::TooShortForFitting); }
            }
            *self = next;
            return Ok(());
        }
        self.evaluate_element(&element)?;
        self.put(element);
        Ok(())
    }

    fn face_followers(&self, changed: &Element) -> Result<Option<Vec<Element>>, Refusal> {
        let Some(old) = self.get(changed.id).filter(|e| e.source.is_some()) else { return Ok(None) };
        let (Shape::Linear(a), Shape::Linear(b)) = (old.shape_in_project(&self.grid), changed.shape_in_project(&self.grid)) else { return Ok(None) };
        if (a.profile == b.profile && a.roll == b.roll) || a.start != b.start || a.end != b.end { return Ok(None); }
        let mut edits = Vec::new();
        let dir = (a.end - a.start).normalize_or_zero();
        let reach = |beam: &LinearDef, normal: DVec3| -> Result<f64, Refusal> {
            let axes = crate::element::linear_axes(beam)?.0;
            Ok(beam.profile.profile()?.support(DVec2::new(normal.dot(axes.x), normal.dot(axes.y))))
        };
        for joint in self.connections_of(changed.id) {
            let Shape::Connection(c) = &joint.shape else { continue };
            if c.primary != changed.id || c.kind != ConnectionKind::Butt { continue; }
            for id in c.members().skip(1) {
                let Some(e) = self.get(id).filter(|e| e.source.is_some()) else { continue };
                let mut l = self.member(id)?;
                let start = join::to_segment(l.start, a.start, a.end) <= join::to_segment(l.end, a.start, a.end);
                let (q, far) = if start { (l.start, l.end) } else { (l.end, l.start) };
                let into = (far - q).normalize_or_zero();
                let Some(n) = (into - dir * into.dot(dir)).try_normalize() else { continue };
                let old_face = reach(&a, n)?;
                if ((q - a.start).dot(n) - old_face).abs() > JOIN_TOLERANCE { continue; }
                let point = q + into * ((reach(&b, n)? - old_face) / n.dot(into));
                if (far - point).dot(into) < crate::LINEAR_TOLERANCE { return Err(Refusal::TooShortForFitting); }
                if start { l.start = point; } else { l.end = point; }
                edits.push(e.reshaped(&self.grid, Shape::Linear(l)));
            }
        }
        Ok((!edits.is_empty()).then_some(edits))
    }

    /// Removes an element and the connections that join it (of any number of members); returns
    /// what was removed.
    pub fn remove(&mut self, id: ElementId) -> Vec<Element> {
        // what is cast into it goes with it
        let held = self.cast_ins_of(id);
        let Some(element) = self.take_out(id) else { return Vec::new() };
        let joined: Vec<ElementId> = held
            .into_iter()
            .chain(self.connections_of(id).map(|e| e.id).filter(|j| *j != id))
            .collect();
        let removed: Vec<Element> = std::iter::once(element).chain(joined.into_iter().filter_map(|j| self.loosen(j, &[]))).collect();
        self.ungroup_removed(&removed);
        removed
    }

    /// The point where a join's members meet, in the project frame: the end of its second member
    /// nearest the first's axis. `None` for a cut, or a join whose members are gone.
    pub fn join_node(&self, id: ElementId) -> Option<glam::DVec3> {
        let Shape::Connection(c) = &self.get(id)?.shape else { return None };
        if c.kind == ConnectionKind::Cut {
            return None;
        }
        if let Some(at) = self.movable_node(id) { return Some(at); }
        // a connector of slabs and walls: the middle of the floor, or of where they meet
        if let ConnectionKind::Joint(j) = &c.kind {
            if crate::precast::joins_blocks(j.form) {
                return self.blocks_node(c);
            }
        }
        // a connector of one member: the end it is on
        if c.primary == c.secondary {
            let (_, made) = self.join(c).ok()?;
            let l = self.member(c.primary).ok()?;
            let at = made.parts.first().map(|p| { let (a, b) = p.solid.bounds(); (a + b) / 2.0 })?;
            return Some(if at.distance(l.start) <= at.distance(l.end) { l.start } else { l.end });
        }
        if self.joins_systems(c) {
            return crate::system::connection_node(self, c);
        }
        let (p, s) = (self.member(c.primary).ok()?, self.member(c.secondary).ok()?);
        let near = |q| join::to_segment(q, p.start, p.end);
        Some(if near(s.start) <= near(s.end) { s.start } else { s.end })
    }

    /// The kind of linear element `id`, none for any other element.
    fn kind_of(&self, id: ElementId) -> Option<LinearKind> {
        self.get(id)?.linear_kind()
    }

    /// The connectors of a point element in the frame of tile (0, 0), each with the run that ends
    /// on it when one does: a run of the connector's kind and of its service (the appliance's own
    /// service when the connector has none; a run or a connector of no service takes any).
    pub fn connectors(&self, id: ElementId) -> Vec<(crate::element::Connector, Option<ElementId>)> {
        let Some(e) = self.get(id) else { return Vec::new() };
        let offset = self.grid.origin(e.tile);
        e.connectors()
            .into_iter()
            .map(|mut c| {
                c.at += offset;
                c.service = c.service.or(e.service);
                let kind = LinearKind::of_service(c.role);
                let run = self.iter().find(|r| {
                    let Ok(l) = self.member(r.id) else { return false };
                    r.linear_kind() == kind && serves(r.service, c.service) && (l.start.distance(c.at) < TOUCH || l.end.distance(c.at) < TOUCH)
                });
                (c, run.map(|r| r.id))
            })
            .collect()
    }

    /// Ends without a compatible run, branch, cap or equipment connector in project coordinates.
    pub fn open_service_ends(&self, id: ElementId) -> Vec<DVec3> {
        let mut ends = self.free_service_ends(id);
        if let Ok(line) = self.member(id) {
            for e in self.connections_of(id) {
                if let Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(cap), .. }) = &e.shape {
                    let closed = if cap.at_end { line.end } else { line.start };
                    ends.retain(|end| end.distance(closed) >= TOUCH);
                }
            }
        }
        ends
    }

    /// The ends of a service run that nothing meets, capped or not.
    fn free_service_ends(&self, id: ElementId) -> Vec<DVec3> {
        let Some(run) = self.get(id) else { return Vec::new() };
        let Some(kind) = run.linear_kind().filter(|k| k.is_service()) else { return Vec::new() };
        let Ok(line) = self.member(id) else { return Vec::new() };
        let mut ends = vec![line.start, line.end];
        // an offset closes the end it leaves from, though the next run begins elsewhere
        for joint in self.connections_of(id) {
            let Shape::Connection(c @ ConnectionDef { kind: ConnectionKind::Transition(join::Transition { offset: Some(_), .. }), .. }) = &joint.shape else { continue };
            let next = if c.primary == id { c.secondary } else { c.primary };
            let Some((mine, _)) = self.member(next).ok().and_then(|next| join::offset_ends((line.start, line.end), (next.start, next.end))) else { continue };
            let at = if mine == MemberEnd::Start { line.start } else { line.end };
            ends.retain(|pt| *pt != at);
        }
        for other in self.iter() {
            if other.id == id { continue; }
            if ends.is_empty() { break; }
            if matches!(other.shape, Shape::Point(_)) {
                for port in other.connectors() {
                    if LinearKind::of_service(port.role) == Some(kind) && serves(run.service, port.service.or(other.service)) {
                        let at = port.at + self.grid.origin(other.tile);
                        ends.retain(|pt| pt.distance(at) >= TOUCH);
                    }
                }
            } else if other.linear_kind() == Some(kind) && serves(run.service, other.service) {
                if let Ok(next) = self.member(other.id) {
                    ends.retain(|pt| join::to_segment(*pt, next.start, next.end) >= TOUCH);
                }
            }
        }
        ends
    }

    /// The network `id` is part of: the linear elements of its kind that meet (a run of ducts, a
    /// frame of beams and columns), their connections and fittings, and for services the
    /// appliances and terminals they end on, `id` among them. Empty for an element that is no
    /// part of one.
    pub fn network(&self, id: ElementId) -> Vec<ElementId> {
        // what `id` is, or what a connection of it joins: it says which linear elements count
        let anchor = self.kind_of(id).or_else(|| match &self.get(id)?.shape {
            Shape::Connection(c) => self.kind_of(c.primary),
            _ => None,
        });
        let counts = |k: LinearKind| anchor.map_or(k.is_service(), |a| a.runs_with(k));
        let runs: Vec<(ElementId, LinearDef, LinearKind, Option<crate::element::Service>)> =
            self.iter().filter_map(|e| Some((e.id, self.member(e.id).ok()?, e.linear_kind().filter(|k| counts(*k))?, e.service))).collect();
        let is_run = |id: &ElementId| runs.iter().any(|(r, ..)| r == id);
        // what touches what
        let mut links: Vec<(ElementId, ElementId)> = Vec::new();
        for (k, (a, la, ka, sa)) in runs.iter().enumerate() {
            for (b, lb, kb, sb) in &runs[k + 1..] {
                let meet = |l: &LinearDef, o: &LinearDef| [l.start, l.end].into_iter().any(|q| join::to_segment(q, o.start, o.end) < TOUCH);
                if ka.runs_with(*kb) && serves(*sa, *sb) && (meet(la, lb) || meet(lb, la)) {
                    links.push((*a, *b));
                }
            }
        }
        for e in self.iter() {
            match &e.shape {
                Shape::Connection(c) if is_run(&c.primary) && is_run(&c.secondary) => links.extend(c.members().map(|member| (e.id,member))),
                Shape::Point(_) if anchor.is_none_or(LinearKind::is_service) => links.extend(self.connectors(e.id).into_iter().filter_map(|(_, run)| Some((e.id, run?)))),
                _ => {}
            }
        }
        if !links.iter().any(|(a, b)| *a == id || *b == id) {
            return if is_run(&id) { vec![id] } else { Vec::new() };
        }
        let mut found = vec![id];
        let mut next = 0;
        while next < found.len() {
            let at = found[next];
            next += 1;
            for (a, b) in &links {
                let other = if *a == at { *b } else if *b == at { *a } else { continue };
                if !found.contains(&other) {
                    found.push(other);
                }
            }
        }
        found.sort();
        found
    }

    /// Keeps the joins of linear elements up to date, as a model is drawn and changed:
    ///
    /// - a join whose members no longer meet (or that lost a member) goes;
    /// - a linear element's end that meets another linear element and is not joined yet gets a
    ///   join, named `name` and a number: a mitre between two of one profile meeting end to end at
    ///   an angle; a butt where it ends on the other's side (the other runs through), or where two
    ///   profiles meet end to end (the larger runs through). Members in one straight line get none.
    ///   A block that is wider than it is high (a pile cap) stays whole: the beams that run into it
    ///   or over it have it cut out of them.
    ///   Two elements of different services are not joined; a fitting takes its runs' service.
    ///   Two runs that end at one place of a third, on either side of it, get one fitting: a cross.
    ///   Only meetings that involve an element of `changed` are joined (all, when `None`), so a join
    ///   taken away stays away until one of its members changes.
    ///
    /// Returns the joins added (or given a member more) and removed.
    pub fn update_joins(&mut self, name: &str, changed: Option<&[ElementId]>) -> (Vec<ElementId>, Vec<ElementId>) {
        // a join between elements that did not change is as it was: only those of a changed
        // element, or of one that is gone, are looked at again
        let of_change: Option<std::collections::HashSet<ElementId>> = changed.map(|ids| ids.iter().copied().collect());
        let touched = |c: &ConnectionDef| of_change.as_ref().is_none_or(|ids| c.members().any(|m| ids.contains(&m) || !self.elements.contains_key(&m)));
        let broken: Vec<ElementId> = self
            .iter()
            .filter_map(|e| match &e.shape {
                // a cap goes when something meets the end it closes, whatever changed
                Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(cap), primary, .. }) => {
                    let closed = self.member(*primary).ok().map(|l| if cap.at_end { l.end } else { l.start });
                    let free = closed.is_some_and(|at| self.free_service_ends(*primary).iter().any(|end| end.distance(at) < TOUCH));
                    (!free).then_some(e.id)
                }
                Shape::Connection(c) if c.kind != ConnectionKind::Cut && touched(c) => {
                    (!c.members().all(|m| self.tilted_alike(c.primary, m)) || matches!(self.join(c), Err(Refusal::NotTouching | Refusal::Parallel | Refusal::Missing | Refusal::NotLinear | Refusal::SystemJoin))
                        // (a transition of runs that turned from each other is none any more)
                        || matches!(c.kind, ConnectionKind::Transition(_)) && matches!(self.join(c), Err(Refusal::NotInLine))).then_some(e.id)
                }
                // a beam that no longer runs into the block it stops at
                Shape::Connection(c) if c.kind == ConnectionKind::Cut && touched(c) && self.member(c.primary).is_ok_and(|l| is_block(&l)) => {
                    matches!(self.check_connection(c), Err(Refusal::NotTouching | Refusal::Missing)).then_some(e.id)
                }
                _ => None,
            })
            .collect();
        let broken: Vec<ElementId> = broken.into_iter().filter(|id| self.loosen(*id, changed.unwrap_or_default()).is_some()).collect();
        // New automatic joins require a changed linear member. Broken connections were
        // still checked above, including those between systems.
        if changed.is_some_and(|ids| !ids.iter().any(|id| self.member(*id).is_ok())) {
            return (Vec::new(), broken);
        }
        // the ends joined already (found for an element when it comes up), and the pairs joined
        // already
        let mut taken: std::collections::HashSet<(ElementId, MemberEnd)> = Default::default();
        let mut found: std::collections::HashSet<ElementId> = Default::default();
        let mut paired: std::collections::HashSet<(ElementId, ElementId)> = Default::default();
        for e in self.iter() {
            let Shape::Connection(c) = &e.shape else { continue };
            for a in c.members() {
                for b in c.members().filter(|b| *b > a) { paired.insert((a,b)); }
            }
        }
        let linear: Vec<(ElementId, LinearDef)> = self.iter().filter_map(|e| Some((e.id, self.member(e.id).ok()?))).collect();
        let radii: Vec<std::cell::OnceCell<f64>> = (0..linear.len()).map(|_| Default::default()).collect();
        let mut added = Vec::new();
        // an end is joined to a changed element only: one that none of them comes near is passed
        // over
        let round = |k: usize| *radii[k].get_or_init(|| outer_radius(&linear[k].1));
        let moved: Vec<(ElementId, &LinearDef, f64)> = of_change.iter().flat_map(|ids| linear.iter().enumerate().filter(|(_, (id, _))| ids.contains(id)).map(|(k, (id, def))| (*id, def, round(k)))).collect();
        for (id, me) in &linear {
            let own = of_change.as_ref().is_none_or(|ids| ids.contains(id));
            for (end, at) in [(MemberEnd::Start, me.start), (MemberEnd::End, me.end)] {
                if !own && !moved.iter().any(|(_, def, radius)| join::to_segment(at, def.start, def.end) <= radius + JOIN_TOLERANCE) {
                    continue;
                }
                if found.insert(*id) {
                    for joint in self.connections_of(*id).filter(|e| !added.contains(&e.id)) {
                        let Shape::Connection(c) = &joint.shape else { continue };
                        let Ok((members, result)) = self.join(c) else { continue };
                        taken.extend(result.trims.into_iter().filter_map(|(k, end, _)| members.get(k).filter(|m| *m == id).map(|m| (*m, end))));
                    }
                }
                if taken.contains(&(*id, end)) {
                    continue;
                }
                let Some((other, other_end, def)) = self.partner(*id, at, &linear, &radii, &paired) else {
                    // a smaller or larger run that goes on from here with one side flush
                    let next = self.flush_partner(*id, end, me, &linear, &paired).filter(|(other, other_end)| !taken.contains(&(*other, *other_end)) && changed.is_none_or(|c| c.contains(id) || c.contains(other)));
                    let Some(((other, other_end), role)) = next.zip(self.kind_of(*id).map(LinearKind::service_role)) else { continue };
                    let number = self.iter().filter(|e| e.base() == crate::element::BaseKind::Connection).count() + 1;
                    let kind = ConnectionKind::Transition(join::Transition::beside(role, join::Offset::Straight));
                    let of = |id: ElementId| self.get(id);
                    let (level, service) = (of(*id).and_then(|e| e.level.clone()), of(*id).and_then(|e| e.service).or_else(|| of(other).and_then(|e| e.service)));
                    let mut joint = Element::in_project(&self.grid, format!("{name} {number}"), level, Shape::Connection(ConnectionDef::new(kind, other, *id)));
                    joint.service = service;
                    if let Ok(joint) = self.add(joint) {
                        added.push(joint);
                        paired.insert((other.min(*id), other.max(*id)));
                        taken.extend([(*id, end), (other, other_end)]);
                    }
                    continue;
                };
                if changed.is_some_and(|c| !c.contains(id) && !c.contains(&other)) {
                    continue;
                }
                let service = |id: &ElementId| self.get(*id).and_then(|e| e.service);
                let (mine, theirs) = (service(id), service(&other));
                let (Some(mine_kind), Some(other_kind)) = (self.kind_of(*id), self.kind_of(other)) else { continue };
                let Some(kind) = auto_kind((mine_kind, me), (other_kind, &def), other_end) else { continue };
                let (primary, secondary) = match (kind, other_end) {
                    // in a butt end to end, the larger profile runs through
                    (ConnectionKind::Butt, Some(_)) if profile_area(me) > profile_area(&def) => (*id, other),
                    _ => (other, *id),
                };
                let number = self.iter().filter(|e| e.base() == crate::element::BaseKind::Connection).count() + 1;
                let level = self.get(*id).and_then(|e| e.level.clone());
                let mut joint = Element::in_project(&self.grid, format!("{name} {number}"), level, Shape::Connection(ConnectionDef::new(kind, primary, secondary)));
                // a fitting is of the service of its runs
                joint.service = mine.or(theirs).filter(|_| kind.is_fitting());
                if let Ok(joint) = self.add(joint) {
                    // Two joins may fit separately, yet their end cuts can
                    // overlap on a short run. Keep the run and decline the last
                    // join instead of losing the run on display and export.
                    if [primary, secondary].into_iter().any(|member| self.trimmed_away(member)) {
                        self.remove(joint);
                        continue;
                    }
                    // two branches at one place of a run are one fitting: a cross
                    let joint = self.cross_with(joint).unwrap_or(joint);
                    if !added.contains(&joint) {
                        added.push(joint);
                    }
                    paired.insert((primary.min(secondary), primary.max(secondary)));
                    taken.insert((*id, end));
                    if let Some(e) = other_end {
                        taken.insert((other, e));
                    }
                }
            }
        }
        // the beams that run into a block or over it: their concrete stops at its sides, their
        // bars run on through it
        for (block, cap) in linear.iter().filter(|(_, l)| is_block(l)) {
            let own = of_change.as_ref().is_none_or(|ids| ids.contains(block));
            let middle = (cap.start + cap.end) / 2.0;
            let reach = outer_radius(cap) + (cap.end - cap.start).length() / 2.0;
            for (k, (beam, l)) in linear.iter().enumerate() {
                let run = l.end - l.start;
                if !own && of_change.as_ref().is_some_and(|ids| !ids.contains(beam))
                    || run.z.abs() > run.truncate().length()
                    || paired.contains(&((*block).min(*beam), (*block).max(*beam)))
                    || join::to_segment(middle, l.start, l.end) > reach + round(k)
                    || !is_full(l)
                    || self.get(*beam).is_none_or(|e| e.service.is_some())
                {
                    continue;
                }
                let number = self.iter().filter(|e| e.base() == crate::element::BaseKind::Connection).count() + 1;
                let level = self.get(*beam).and_then(|e| e.level.clone());
                let joint = Element::in_project(&self.grid, format!("{name} {number}"), level, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, *block, *beam)));
                if let Ok(joint) = self.add(joint) {
                    added.push(joint);
                    paired.insert(((*block).min(*beam), (*block).max(*beam)));
                }
            }
        }
        (added, broken)
    }

    /// The run of a building service that goes on where `id` ends, beside its line and of another
    /// size, so that one side of the two is flush: what an eccentric reducer joins.
    fn flush_partner(&self, id: ElementId, end: MemberEnd, me: &LinearDef, linear: &[(ElementId, LinearDef)], paired: &std::collections::HashSet<(ElementId, ElementId)>) -> Option<(ElementId, MemberEnd)> {
        let kind = self.kind_of(id).filter(|k| k.is_service())?;
        let service = self.get(id)?.service;
        let at = if end == MemberEnd::Start { me.start } else { me.end };
        let way = (me.end - me.start).try_normalize()?;
        // how far a run reaches to a side of its line
        let reach = |def: &LinearDef, side: DVec3| -> Option<f64> {
            let (axes, _) = crate::element::linear_axes(def).ok()?;
            Some(def.profile.profile().ok()?.support(DVec2::new(side.dot(axes.x), side.dot(axes.y))))
        };
        linear.iter().filter(|(o, def)| *o != id && def.profile != me.profile && !paired.contains(&(id.min(*o), id.max(*o)))).find_map(|(o, def)| {
            if self.kind_of(*o) != Some(kind) || !serves(service, self.get(*o)?.service) {
                return None;
            }
            let (mine, theirs) = join::offset_ends((me.start, me.end), (def.start, def.end))?;
            let by = if theirs == MemberEnd::Start { def.start } else { def.end } - at;
            let aside = by.length();
            if mine != end || by.dot(way).abs() > JOIN_TOLERANCE || aside <= JOIN_TOLERANCE {
                return None;
            }
            let side = by / aside;
            let flush = |side: DVec3, off: f64| Some((reach(def, side)? + off - reach(me, side)?).abs() <= JOIN_TOLERANCE);
            (flush(side, aside)? || flush(-side, -aside)?).then_some((*o, theirs))
        })
    }

    /// The linear element that element `id` meets with its end at `at`, not joined to it
    /// yet: one whose end lies there (and which of its ends), else one on whose side it ends. One
    /// that goes on from here in the same line comes last: where both end on the side of a third,
    /// it is the third that each is joined to.
    fn partner(
        &self,
        id: ElementId,
        at: glam::DVec3,
        linear: &[(ElementId, LinearDef)],
        radii: &[std::cell::OnceCell<f64>],
        paired: &std::collections::HashSet<(ElementId, ElementId)>,
    ) -> Option<(ElementId, Option<MemberEnd>, LinearDef)> {
        // two runs of different services are never joined
        let service = |id: ElementId| self.get(id).and_then(|e| e.service);
        let mine = service(id);
        let my_kind = self.kind_of(id)?;
        let apart = |o: ElementId| {
            !serves(mine, service(o)) || self.kind_of(o).is_none_or(|kind| {
                my_kind.is_service() && kind.is_service() && !my_kind.runs_with(kind)
            })
        };
        let others = linear.iter().zip(radii).filter(|((o, _), _)| *o != id && !paired.contains(&(id.min(*o), id.max(*o))) && !apart(*o));
        let way = linear.iter().find(|(i, _)| *i == id).map_or(DVec3::ZERO, |(_, me)| (me.end - me.start).normalize_or_zero());
        let (mut side, mut on) = (None, None);
        for ((o, def), radius) in others {
            let end = [(MemberEnd::Start, def.start), (MemberEnd::End, def.end)].into_iter().find(|(_, p)| p.distance(at) <= JOIN_TOLERANCE);
            if let Some((end, _)) = end {
                if (def.end - def.start).normalize_or_zero().cross(way).length() >= 1e-6 {
                    return Some((*o, Some(end), def.clone()));
                }
                on.get_or_insert_with(|| (*o, Some(end), def.clone()));
                continue;
            }
            let axis = def.end - def.start;
            let t = (at - def.start).dot(axis) / axis.length_squared().max(1e-300);
            let length = axis.length();
            if t * length <= JOIN_TOLERANCE || (1.0 - t) * length <= JOIN_TOLERANCE {
                continue;
            }
            let radius = radius.get_or_init(|| outer_radius(def));
            let d = join::to_segment(at, def.start, def.end);
            if d <= *radius + JOIN_TOLERANCE {
                // A bounding circle is too generous for measured beams. Only
                // attach to a real face or an intersecting centre line.
                if self.elements[&id].source.is_some() && self.elements[o].source.is_some() && d > JOIN_TOLERANCE {
                    let Some(own) = linear.iter().find(|(i,_)| *i == id).map(|p| &p.1) else { continue };
                    let into = if at == own.start { own.end - at } else { own.start - at };
                    let Some(n) = (into - axis * (into.dot(axis) / axis.length_squared())).try_normalize() else { continue };
                    let Ok((axes, _)) = crate::element::linear_axes(def) else { continue };
                    let Ok(profile) = def.profile.profile() else { continue };
                    let reach = profile.support(DVec2::new(n.dot(axes.x), n.dot(axes.y)));
                    if ((at - def.start).dot(n) - reach).abs() > JOIN_TOLERANCE { continue; }
                }
                if side.as_ref().is_none_or(|(_, best, _): &(ElementId, f64, LinearDef)| d < *best) {
                    side = Some((*o, d, def.clone()));
                }
            }
        }
        side.map(|(o, _, def)| (o, None, def)).or(on)
    }

    /// The elements per tile.
    pub fn tiles(&self) -> BTreeMap<TileKey, Vec<ElementId>> {
        let mut tiles: BTreeMap<TileKey, Vec<ElementId>> = BTreeMap::new();
        for e in self.iter() {
            tiles.entry(e.tile).or_default().push(e.id);
        }
        tiles
    }

    /// The solids of element `id`, in its tile's frame.
    pub fn evaluate(&self, id: ElementId) -> Result<Vec<Part>, Refusal> {
        self.evaluate_element(self.get(id).ok_or(Refusal::Missing)?)
    }

    /// The volume of the walls and that of the slabs (m³), openings and cuts taken off. Makes the
    /// body of every one of them, once after every change of the elements: seconds for a large
    /// model. Who has those bodies already adds up theirs (see [`Self::volumes_of`]).
    pub fn volumes(&self) -> (f64, f64) {
        *self.index().volumes.get_or_init(|| {
            self.volumes_of(|e| Some(self.evaluate_element(e).map_or(0.0, |parts| parts.iter().map(|p| p.solid.volume()).sum()))).unwrap_or_default()
        })
    }

    /// [`Self::volumes`], with the volume of each wall and slab as `known`; `None` when that of
    /// one of them is not.
    pub fn volumes_of(&self, known: impl Fn(&Element) -> Option<f64>) -> Option<(f64, f64)> {
        let (mut walls, mut slabs) = (0.0, 0.0);
        for e in self.iter() {
            match Volumed::of(e) {
                Some(Volumed::Wall) => walls += known(e)?,
                Some(Volumed::Slab) => slabs += known(e)?,
                None => {}
            }
        }
        Some((walls, slabs))
    }

    /// The solids of `element` where it is: made as it is defined, and tilted when it is.
    fn evaluate_element(&self, element: &Element) -> Result<Vec<Part>, Refusal> {
        let mut parts = self.evaluate_upright(element)?;
        // the plates and bolts of a connection go with the element it is made to
        let tilt = match &element.shape {
            Shape::Connection(c) => self.elements.get(&c.primary).and_then(|e| e.tilt),
            _ => element.tilt,
        };
        if let Some(tilt) = tilt {
            let origin = self.grid.origin(element.tile);
            parts.iter_mut().for_each(|p| p.solid = tilt.solid(&p.solid, origin));
        }
        Ok(parts)
    }

    /// Whether elements `a` and `b` are tilted alike: only then do they meet as defined.
    fn tilted_alike(&self, a: ElementId, b: ElementId) -> bool {
        let tilt = |id| self.elements.get(&id).and_then(|e| e.tilt.as_ref());
        crate::tilt::same(tilt(a), tilt(b))
    }

    /// The doors, windows and openings that stand in `target` (a wall or a standing system), and the
    /// openings that go down through it (a level slab).
    pub fn standing_in(&self, target: ElementId) -> Vec<ElementId> {
        self.elements.get(&target).map(|e| self.hosted_openings(e).into_iter().map(|(id, _)| id).chain(self.floor_voids(e)).collect()).unwrap_or_default()
    }

    fn parts_of_join(&self, element: &Element, parts: &[crate::element::PartSolid]) -> Vec<Part> {
        let offset = self.grid.offset(TileKey::default(), element.tile);
        parts.iter().map(|p| Part { class: p.class, tile: element.tile, solid: p.solid.translated(offset), material: p.material.clone() }).collect()
    }

    /// The bolts and anchors of a connection; none of another element, or of one that is not made.
    pub fn bolts(&self, id: ElementId) -> Vec<bim_library::bolt::Bolt> {
        let Some(e) = self.get(id).filter(|e| matches!(e.shape, Shape::Connection(_))) else { return Vec::new() };
        self.join_of(e).as_ref().as_ref().map_or_else(|_| Vec::new(), |(_, made)| made.bolts.clone())
    }

    fn evaluate_upright(&self, element: &Element) -> Result<Vec<Part>, Refusal> {
        if let Shape::Connection(c) = &element.shape {
            let made = self.join_of(element);
            // (one of the catalogue can be made where its join can: that is not worked out twice)
            match (&c.kind, made.as_ref()) {
                (ConnectionKind::Joint(_), made) => {
                    c.check_stiffness()?;
                    made.as_ref().map_err(|why| *why)?;
                }
                _ => self.check_connection(c)?,
            }
            // its own parts (plates, bolts), from the frame of tile (0, 0) to its own
            let Ok((_, result)) = made.as_ref() else { return Ok(Vec::new()) };
            return Ok(self.parts_of_join(element, &result.parts));
        }
        let mut parts = self.body(element)?;
        // the cuts made in it, in id order; a cut that cannot be made leaves it as it is
        for e in self.connections_of(element.id) {
            if let Shape::Connection(c) = &e.shape {
                if c.kind == ConnectionKind::Cut && c.secondary == element.id {
                    if let Ok(cut) = self.cut(&parts, element, c.primary) {
                        parts = cut;
                    }
                }
            }
        }
        // the holes the sleeves cast in it leave; one that cannot be made leaves it as it is
        let holes: Vec<Solid> = self.cast_ins_of(element.id).into_iter().filter_map(|id| self.elements.get(&id)).filter_map(|e| match (&e.shape, &e.cast_in) {
            (Shape::Point(p), Some(c)) if c.kind.through() => crate::cast_in::hole(p, c).ok().map(|s| s.translated(self.grid.offset(e.tile, element.tile))),
            // (and the recesses made in it)
            (Shape::Point(p), Some(c)) if c.kind.recess() => {
                let p = PointDef { at: p.at + self.grid.offset(e.tile, element.tile), ..p.clone() };
                crate::recess::tool(&p, c, &parts).ok()
            }
            _ => None,
        })
        // (and the openings that go down through a floor)
        .chain(self.floor_voids(element).into_iter().filter_map(|id| self.void_solid(id, element, 0.01)))
        .collect();
        if !holes.is_empty() {
            match take_out(&parts, &holes) {
                Ok(rest) => parts = rest,
                Err(_) => {
                    for hole in &holes {
                        if let Ok(rest) = take_out(&parts, std::slice::from_ref(hole)) {
                            parts = rest;
                        }
                    }
                }
            }
        }
        // the line joins with other planar elements (a wall and a floor, two slabs); one that
        // cannot be made leaves it as it is
        for e in self.connections_of(element.id) {
            if let Shape::Connection(c) = &e.shape {
                if crate::line_join::applies(self, c) {
                    if let Ok(rest) = crate::line_join::removals(self, c, element).and_then(|tools| take_out(&parts, &tools)) {
                        parts = rest;
                    }
                }
            }
        }
        // the recesses of connectors between precast slabs and walls; one that cannot be made is
        // left out (a straight member has its own among the joins of its ends)
        if !matches!(element.shape, Shape::Linear(_)) {
            let tools = self.recesses(element);
            match take_out(&parts, &tools) {
                Ok(rest) => parts = rest,
                Err(_) => {
                    for tool in &tools {
                        if let Ok(rest) = take_out(&parts, std::slice::from_ref(tool)) {
                            parts = rest;
                        }
                    }
                }
            }
        }
        // its reinforcement: the bars and stirrups in its concrete, as its definition gives them
        // (within what a halved end leaves of it; not cut otherwise); one that cannot be made is
        // left out of the body
        if let (Some(r), Shape::Linear(l)) = (&element.reinforcement, &element.shape) {
            if let Ok(bars) = r.solids_cut(l, &element.extras, &self.tongues(element.id)) {
                parts.extend(bars.into_iter().map(|(_, solid)| Part { class: crate::reinforcement::BAR_CLASS, tile: element.tile, solid, material: Some(crate::reinforcement::BAR_MATERIAL.into()) }));
            }
        }
        if let (Some(nets), Shape::Planar(p)) = (element.plate_bars(), &element.shape) {
            // (those of a floor stop at the openings in it)
            let holed = self.slab_with_voids(element);
            let laid = holed.as_ref().and_then(|p| nets.solids(p, &[]).ok());
            if let Ok(bars) = laid.map_or_else(|| nets.solids(p, &self.openings_of(element.id)), Ok) {
                parts.extend(bars.into_iter().map(|(_, solid)| Part { class: crate::reinforcement::BAR_CLASS, tile: element.tile, solid, material: Some(crate::reinforcement::BAR_MATERIAL.into()) }));
            }
            // the starters and head hairpins of a wall, on the slab it stands on
            if let Ok(bars) = nets.bent_solids(p, &self.openings_of(element.id), &self.footings_of(element)) {
                parts.extend(bars.into_iter().map(|(_, solid)| Part { class: crate::reinforcement::BAR_CLASS, tile: element.tile, solid, material: Some(crate::reinforcement::BAR_MATERIAL.into()) }));
            }
        }
        Ok(parts)
    }

    /// The openings the doors and windows standing in `target` (a wall or a standing system) cut
    /// in it, in its own terms: along its axis from its start, above its base. A door or window
    /// stands in it when its foot lies within the wall's thickness of the axis (and a centimetre),
    /// it faces along the wall, its width lies between the wall's ends, and its foot is not below
    /// the wall's base or above its top. One that reaches above the wall is cut off at its top.
    pub fn standing_openings(&self, target: &Element) -> Vec<Opening> {
        self.cutting_openings(target).into_iter().map(|(_,o)|o).collect()
    }

    /// The opening of every door, window and opening element standing in `target`, with that
    /// element.
    pub fn hosted_openings(&self, target: &Element) -> Vec<(ElementId,Opening)> {
        self.index().openings.iter().filter_map(|id| self.get(*id)).filter_map(|e| Some((e.id, self.stands_in(target, e)?))).collect()
    }

    /// The opening door, window or opening element `e` makes in `target`, when it stands in it:
    /// of an opening element with a draft that of its wide face.
    pub(crate) fn stands_in(&self, target: &Element, e: &Element) -> Option<Opening> {
        let (start, end, base, height, half) = match &target.shape {
            Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) => (*start, *end, *base, *height, p.total_thickness() / 2.0),
            // a framed system (a timber frame wall) frames them; a curtain wall takes none
            Shape::System(s) if !s.lies() && s.system_type.as_ref().is_some_and(|t| t.framing.is_some()) => (s.start, s.end, s.base, s.height, s.member.max_element() / 2.0),
            _ => return None,
        };
        let length = start.distance(end);
        let along = (end - start).try_normalize()?;
        let Shape::Point(p @ PointDef { opening: Some(_), .. }) = &e.shape else { return None };
        // (one that goes down through a floor stands in no wall)
        if e.void_form().is_some_and(|f| f.lying) { return None }
        if !crate::tilt::same(e.tilt.as_ref(), target.tilt.as_ref()) { return None }
        let at = p.at + self.grid.offset(e.tile, target.tile);
        let from_start = at.truncate() - start;
        let facing = DVec2::from_angle(p.rotation);
        if from_start.perp_dot(along).abs() > half + STANDS_IN || facing.perp_dot(along).abs() > FACES_ALONG {
            return None;
        }
        // its draft makes it wider, and higher and lower where the wall goes on
        let draft = e.void_form().map_or(0.0, |f| f.draft.max(0.0));
        let width = p.size.x + 2.0 * draft;
        let (mut left, sill) = (from_start.dot(along) - width / 2.0, at.z - base);
        let mut width = width;
        // a rectangular recess at the end of a wall may run past it: what lies in the wall counts
        if e.void_form().is_some_and(|f| !f.round && f.around.is_none()) {
            let right = (left + width).min(length);
            left = left.max(0.0);
            width = right - left;
            if width < SHOWS {
                return None;
            }
        }
        let sill = if sill.abs() < crate::LINEAR_TOLERANCE { 0.0 } else { sill };
        // what of it lies within the wall's height
        let foot = sill - draft;
        let high = (p.size.z + 2.0 * draft + foot.min(0.0)).min(height - foot.max(0.0));
        if left < 0.0 || left + width > length || sill < -UNDER || sill >= height || high < SHOWS {
            return None;
        }
        Some(Opening { along: left, sill: foot.max(0.0), width, height: high, framing: None })
    }

    /// The first of the slabs wall `wall` meets: see [`Model::footings_of`].
    pub fn footing_of(&self, wall: &Element) -> Option<crate::reinforcement::Footing> {
        self.footings_of(wall).first().copied()
    }

    /// The level floors a wall meets, for the bars that tie them together: first the one it stands
    /// on (its base lies within that slab), then those that end against one of its faces or that
    /// it goes through, from low to high.
    pub fn footings_of(&self, wall: &Element) -> Vec<crate::reinforcement::Footing> {
        use crate::predicates::{point_in_ring, Inside};
        let Shape::Planar(def @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) = &wall.shape else { return Vec::new() };
        let Some(along) = (*end - *start).try_normalize() else { return Vec::new() };
        let (mut under, mut beside) = (Vec::new(), Vec::new());
        for e in self.elements.values().filter(|e| e.id != wall.id) {
            let Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { outline, holes, top, role, slope: None, bulges }, .. }) = &e.shape else { continue };
            if !role.is_floor() || !crate::tilt::same(e.tilt.as_ref(), wall.tilt.as_ref()) {
                continue;
            }
            let shift = self.grid.offset(e.tile, wall.tile);
            let (top, thickness) = (*top + shift.z, p.total_thickness());
            if *base > top + 1e-3 || base + height < top - thickness {
                continue;
            }
            let ring = crate::element::bowed(outline, bulges);
            let at = |q: DVec2| {
                let q = q - shift.truncate();
                holes.iter().all(|h| point_in_ring(q, h) == Inside::Outside) && point_in_ring(q, &ring) != Inside::Outside
            };
            // beside its faces, anywhere along it: within a thick wall at the edge there is slab on both sides
            let off = along.perp() * (def.total_thickness() / 2.0 + 0.1);
            let slab_on = |side: DVec2| [0.25, 0.5, 0.75].iter().any(|f| at(*start + (*end - *start) * *f + side));
            let (left, right) = (slab_on(off), slab_on(-off));
            let stands = slab_on(DVec2::ZERO) && *base >= top - thickness - 1e-3;
            // (a floor at its head has no wall above it for a starter to stand in)
            if !stands && (!left && !right || base + height < top + 0.05) {
                continue;
            }
            let nets = e.nets;
            let cover = nets.map_or_else(|| e.covers(), |n| n.covers(&e.covers()));
            let footing = crate::reinforcement::Footing {
                top,
                thickness,
                cover: cover.top,
                under: cover.bottom,
                top_net: nets.and_then(|n| n.top).map_or(0.0, |n| 2.0 * n.diameter),
                inward_left: if left != right { Some(left) } else { None },
            };
            let floors = if stands { &mut under } else { &mut beside };
            floors.push(footing);
        }
        // (one slab under it, the first made, as there always was)
        under.truncate(1);
        beside.sort_by(|a: &crate::reinforcement::Footing, b| a.top.total_cmp(&b.top));
        under.append(&mut beside);
        under
    }

    /// The openings of wall or system `id`: its own and those of the doors and windows standing
    /// in it.
    pub fn openings_of(&self, id: ElementId) -> Vec<Opening> {
        let Some(e) = self.get(id) else { return Vec::new() };
        let own = match &e.shape {
            Shape::Planar(p) => p.openings.clone(),
            Shape::System(s) => s.openings.clone(),
            _ => Vec::new(),
        };
        own.into_iter().chain(self.standing_openings(e)).collect()
    }

    /// An element's solids before any cut is made in it (with the ends its joints give it). A
    /// cutter cuts with this body, so cuts never depend on each other. A wall or a system is made
    /// with the openings of the doors and windows standing in it, those of a wall also where they
    /// overlap; when it cannot be made with them (one in a frame too near its end), without.
    pub(crate) fn body(&self, element: &Element) -> Result<Vec<Part>, Refusal> {
        let mut parts = self.body_with_openings(element)?;
        if !matches!(&element.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) | Shape::System(_)) {
            return Ok(parts);
        }
        // a wall under a roof or a floor: up to its underside; one on a floor or a roof: from its top
        for (slab, below) in [(element.under, false), (element.on, true)] {
            if let Some(slab) = slab.filter(|id| *id != element.id).and_then(|id| self.get(id)).filter(|s| crate::tilt::same(s.tilt.as_ref(), element.tilt.as_ref())) {
                parts = self.capped(parts, element, slab, below);
            }
        }
        Ok(parts)
    }

    /// The roof or floor a wall can reach up to: of the slabs whose outline holds the middle of the
    /// wall in plan and whose underside lies above its foot there, the lowest; with the height the
    /// wall needs to reach that underside all along. None for what is not a wall.
    pub fn slab_above(&self, wall: &Element) -> Option<(ElementId, f64)> {
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) = &wall.shape else { return None };
        let middle = (*start + *end) / 2.0;
        let z_at = |point: DVec3, normal: DVec3, q: DVec2| point.z - (normal.x * (q.x - point.x) + normal.y * (q.y - point.y)) / normal.z;
        self.iter()
            .filter(|e| e.id != wall.id && crate::tilt::same(e.tilt.as_ref(), wall.tilt.as_ref()))
            .filter_map(|e| {
                let (point, normal, outline) = self.underside(e, wall)?;
                if normal.z.abs() < 1e-6 || crate::predicates::point_in_ring(middle, &outline) == crate::predicates::Inside::Outside {
                    return None;
                }
                let low = z_at(point, normal, middle);
                if low <= base + 1e-3 {
                    return None;
                }
                let high = [*start, middle, *end].into_iter().map(|q| z_at(point, normal, q)).fold(low, f64::max);
                Some((e.id, low, high - base))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _, height)| (id, height))
    }

    /// The floor or roof a wall can stand on: of the slabs whose outline holds the middle of the
    /// wall in plan and whose top lies below the wall's top there, the highest; with how low the
    /// foot of the wall must be to reach that top all along. None for what is not a wall.
    pub fn slab_below(&self, wall: &Element) -> Option<(ElementId, f64)> {
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) = &wall.shape else { return None };
        let middle = (*start + *end) / 2.0;
        let z_at = |point: DVec3, normal: DVec3, q: DVec2| point.z - (normal.x * (q.x - point.x) + normal.y * (q.y - point.y)) / normal.z;
        self.iter()
            .filter(|e| e.id != wall.id && crate::tilt::same(e.tilt.as_ref(), wall.tilt.as_ref()))
            .filter_map(|e| {
                let (point, normal, outline) = self.topside(e, wall)?;
                if normal.z.abs() < 1e-6 || crate::predicates::point_in_ring(middle, &outline) == crate::predicates::Inside::Outside {
                    return None;
                }
                let at = z_at(point, normal, middle);
                if at >= base + height - 1e-3 {
                    return None;
                }
                Some((e.id, at, [*start, *end].into_iter().map(|q| z_at(point, normal, q)).fold(at, f64::min)))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _, low)| (id, low))
    }

    /// The underside of slab `above` (a floor or a roof, level or sloped), in the frame of
    /// `target`'s tile: a point on it, its normal (upwards) and its outline in plan.
    pub fn underside(&self, above: &Element, target: &Element) -> Option<(DVec3, DVec3, Vec<DVec2>)> {
        self.slab_face(above, target, true)
    }

    /// The top face of slab `below`, as [`Model::underside`].
    pub fn topside(&self, below: &Element, target: &Element) -> Option<(DVec3, DVec3, Vec<DVec2>)> {
        self.slab_face(below, target, false)
    }

    fn slab_face(&self, above: &Element, target: &Element, under: bool) -> Option<(DVec3, DVec3, Vec<DVec2>)> {
        let deep = |thickness: f64| if under { thickness } else { 0.0 };
        // a plane of a roof made as a system
        if let Shape::System(s) = &above.shape {
            if !s.slopes() {
                return None;
            }
            let offset = self.grid.offset(above.tile, target.tile);
            let d = (s.end - s.start).try_normalize()?.perp();
            let (sin, cos) = s.pitch.sin_cos();
            let normal = (-d * sin).extend(cos);
            let outline = if s.outline.is_empty() { vec![s.start, s.end, s.end + d * s.height, s.start + d * s.height] } else { s.outline.clone() };
            return Some((s.start.extend(s.base) - normal * deep(s.thickness()) + offset, normal, outline.iter().map(|q| *q + offset.truncate()).collect()));
        }
        let Shape::Planar(p) = &above.shape else { return None };
        let PlanarForm::Slab { outline, top, slope, .. } = &p.form else { return None };
        let n = outline.len();
        if n < 3 {
            return None;
        }
        let offset = self.grid.offset(above.tile, target.tile);
        let thickness = deep(p.total_thickness());
        let (point, normal) = match slope.filter(|s| s.angle.abs() > 1e-9) {
            None => (DVec3::new(0.0, 0.0, top - thickness), DVec3::Z),
            Some(s) => {
                // as the slab is made: the eave, the way in from it, the plane it rises in
                let (a, b) = (outline[s.edge % n], outline[(s.edge + 1) % n]);
                let along = (b - a).try_normalize()?;
                let area: f64 = (0..n).map(|k| outline[k].perp_dot(outline[(k + 1) % n])).sum();
                let d = if area >= 0.0 { along.perp() } else { -along.perp() };
                let (sin, cos) = s.angle.sin_cos();
                let normal = (-d * sin).extend(cos);
                (a.extend(*top) - normal * thickness, normal)
            }
        };
        Some((point + offset, normal, outline.iter().map(|q| *q + offset.truncate()).collect()))
    }

    /// `parts` of `target` with what lies above the underside of `slab` (or, with `below`, under its
    /// top), within its outline, taken out. A part that lies wholly there goes; one that the face
    /// misses stays.
    fn capped(&self, parts: Vec<Part>, target: &Element, slab: &Element, below: bool) -> Vec<Part> {
        let Some((point, normal, outline)) = self.slab_face(slab, target, !below) else { return parts };
        let high = parts.iter().map(|p| p.solid.bounds().1.z).fold(point.z, f64::max) + 10.0;
        let low = parts.iter().map(|p| p.solid.bounds().0.z).fold(point.z, f64::min) - 10.0;
        let cap = (|| {
            let profile = crate::profile::Profile::new(outline, Vec::new())?;
            let axes = crate::solid::Axes::new(DVec3::ZERO, DVec3::X, DVec3::Z)?;
            if below {
                return Solid::sweep_between(&profile, &axes, crate::solid::Plane { point: DVec3::new(0.0, 0.0, low), normal: -DVec3::Z }, crate::solid::Plane { point, normal });
            }
            Solid::sweep_between(&profile, &axes, crate::solid::Plane { point, normal: -normal }, crate::solid::Plane { point: DVec3::new(0.0, 0.0, high), normal: DVec3::Z })
        })();
        let Ok(cap) = cap else { return parts };
        let (clo, chi) = cap.bounds();
        parts
            .into_iter()
            .filter_map(|part| {
                let (lo, hi) = part.solid.bounds();
                if !(lo.cmplt(chi).all() && clo.cmplt(hi).all()) {
                    return Some(part);
                }
                match boolean(&part.solid, &cap, BooleanOp::Difference) {
                    Ok(rest) => Some(Part { solid: rest, ..part }),
                    Err(Refusal::Empty) => None,
                    Err(_) => Some(part),
                }
            })
            .collect()
    }

    /// An element's solids with the openings of the doors and windows standing in it.
    fn body_with_openings(&self, element: &Element) -> Result<Vec<Part>, Refusal> {
        let hosted = self.cutting_openings(element);
        if hosted.is_empty() {return self.body_as_defined(element);}
        let standing:Vec<_> = hosted.iter().map(|(_,o)|o.clone()).collect();
        if let Shape::Planar(wall @ PlanarDef { form:PlanarForm::Wall {start,end,base,..}, .. }) = &element.shape {
            let mut tools = Vec::new();
            let mut with = element.clone();
            for (id,opening) in &hosted {
                let Some(e) = self.get(*id) else { continue };
                if e.void_form().is_some_and(|f| f.draft > 0.0 || f.round) {
                    tools.extend(self.void_solid(*id, element, 0.01));
                    continue;
                }
                let outline = match e.studio.as_deref() {
                    Some(crate::studio::StudioDesign::Assembly{outline,..}) if outline.len()>=3 => outline,
                    _ => {
                        if let Shape::Planar(p) = &mut with.shape {p.openings.push(opening.clone());}
                        continue;
                    }
                };
                let Shape::Point(point) = &e.shape else {continue};
                let u=(*end-*start).normalize();
                let reverse = (DVec2::from_angle(point.rotation).dot(u)<0.) ^ point.mirrored;
                let origin=(*start+u*(opening.along+opening.width/2.)).extend(base+opening.sill);
                let normal=u.extend(0.).cross(DVec3::Z);
                let depth=wall.total_thickness()+0.02;
                let axes=crate::Axes::new(origin-normal*depth*0.5,u.extend(0.),normal)?;
                let ring=outline.iter().map(|[x,z]| DVec2::new(if reverse {-*x} else {*x},*z)).collect();
                let profile=crate::Profile::new(ring,Vec::new())?;
                tools.push(Solid::extrude(&profile,&axes,depth)?);
            }
            if !tools.is_empty() {
                let parts=self.body_as_defined(&with)?;
                return take_out(&parts,&tools);
            }
        }
        if !standing.is_empty() {
            let mut with = element.clone();
            match &mut with.shape {
                Shape::Planar(p) => p.openings.extend(standing),
                Shape::System(s) => s.openings.extend(standing),
                _ => {}
            }
            if let Ok(parts) = self.body_as_defined(&with) {
                return Ok(parts);
            }
            // one overlaps another or reaches the wall's end: each is taken out by itself
            if let Shape::Planar(wall @ PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) = &element.shape {
                let u = (*end - *start).normalize().extend(0.0);
                let normal = u.cross(DVec3::Z);
                let depth = wall.total_thickness() + 0.02;
                let tools = hosted.iter().map(|(_, o)| {
                    // a door's opening goes on under the wall's foot
                    let under = if o.sill > 0.0 { 0.0 } else { 0.01 };
                    let foot = start.extend(base + o.sill - under) + u * o.along - normal * depth / 2.0;
                    let ring = [(0.0, 0.0), (o.width, 0.0), (o.width, o.height + under), (0.0, o.height + under)].map(|(x, z)| DVec2::new(x, z)).to_vec();
                    Solid::extrude(&crate::Profile::new(ring, Vec::new())?, &crate::Axes::new(foot, u, normal)?, depth)
                });
                if let Ok(parts) = tools.collect::<Result<Vec<_>, _>>().and_then(|tools| take_out(&self.body_as_defined(element)?, &tools)) {
                    return Ok(parts);
                }
            }
        }
        self.body_as_defined(element)
    }

    /// An element's solids as its own definition gives them.
    fn body_as_defined(&self, element: &Element) -> Result<Vec<Part>, Refusal> {
        let class = element.class();
        let part = |solid: Solid| Part { class, tile: element.tile, solid, material: None };
        // what is cast in: its steel, a tube for a sleeve
        if let (Shape::Point(p), Some(cast)) = (&element.shape, &element.cast_in) {
            // (a recess is nothing but its sides)
            if cast.kind.recess() {
                return Ok(crate::recess::sides(p, cast)?.into_iter().map(part).collect());
            }
            return Ok(vec![Part { material: Some("steel".into()), ..part(crate::cast_in::solid(p, cast)?) }]);
        }
        if let (Shape::Point(p), Some(form)) = (&element.shape, element.void_form()) {
            return Ok(crate::void::sides(p, &form)?.into_iter().map(part).collect());
        }
        if let Some(design @ crate::studio::StudioDesign::Assembly { .. }) = element.studio.as_deref() {
            return Ok(design.assembly(&element.shape)?.into_iter().map(|(solid, glass)| {
                if glass { Part { class: "IfcPlate", tile: element.tile, solid, material: Some("glass".into()) } }
                else { part(solid) }
            }).collect());
        }
        if let (Shape::Planar(p), Some(surface)) = (&element.shape, &element.surface) {
            return Ok(surface.parts(p)?.into_iter().map(|(material, solid)| Part { material, ..part(solid) }).collect());
        }
        if let Some(form) = &element.fitted {
            let mut solid = form.solid(&element.shape)?;
            // Measured openings already belong to the contour. New openings cut across it.
            if let Shape::Planar(p) = &element.shape {
                if let (Some((outer, holes)), PlanarForm::Wall { start, end, base, height }) = (element.wall_rings().split_first(), &p.form) {
                    // Clip the measured body without replacing its recesses or angled ends.
                    let thickness = p.total_thickness() + 0.02;
                    let (axes, length) = crate::element::wall_axes(*start, *end, *base, thickness)?;
                    let profile = wall_section(outer, holes, DVec2::new(length, *height), [0.0; 2])?;
                    let mask = Solid::extrude(&profile, &axes, thickness)?;
                    solid = boolean(&solid, &mask, BooleanOp::Intersection)?;
                }
                cut_wall_openings(&mut solid, p)?;
            }
            return Ok(vec![part(solid)]);
        }
        match &element.shape {
            // a door or a window: its frame, and its leaf or its pane of glass
            Shape::Point(p) => Ok(match element.studio.as_deref() {
                Some(frame @ crate::studio::StudioDesign::Frame{..}) if p.opening.is_some()=>frame.frame_solids(p)?,
                _=>opening_solids(p, &element.type_connectors)?,
            }
                .into_iter()
                .map(|(solid, glass)| if glass { Part { class: "IfcPlate", tile: element.tile, solid, material: Some("glass".into()) } } else { part(solid) })
                .collect()),
            Shape::Planar(p) => {
                // a wall meeting other walls is cut to its corners; when that cannot be made, it is
                // made as it is
                let rings = element.wall_rings();
                let joined = crate::joins::wall_join(self, element).filter(|join| join.cuts()).and_then(|join| joined_parts(p, &rings, &join).ok());
                let parts = match joined {
                    Some(parts) => parts,
                    None => profiled_parts(p, &rings, [0.0; 2])?,
                };
                Ok(parts.into_iter().map(|(material, solid)| Part { material, ..part(solid) }).collect())
            }
            // a framed system meeting another at a corner ends there as the corner says
            Shape::System(s) => Ok(crate::system::joined_parts(self, element, s)?.into_iter().map(|p| Part { class: p.class, tile: element.tile, solid: p.solid, material: p.material }).collect()),
            Shape::Linear(l) => {
                if let Some(leg) = element.hairpin_leg() {
                    return Ok(vec![part(crate::reinforcement::hairpin_solid(l, leg)?)]);
                }
                let joined = self.joined(element.id, element.tile);
                let [start, end] = joined.ends();
                let body = join::finish(&Member::of(l)?, start, end, &joined.additions, &joined.removals);
                // additions or removals that cannot be made leave the member with its trims only
                // and trims that would leave nothing of it are not made: a member never goes from
                // the model (or from the file it is saved in) by what it is joined to
                let body = match body {
                    Ok(body) => body,
                    Err(_) => match join::finish(&Member::of(l)?, start, end, &[], &[]) {
                        Ok(body) => body,
                        Err(_) => join::finish(&Member::of(l)?, None, None, &[], &[])?,
                    },
                };
                Ok(vec![part(body)])
            }
            Shape::Connection(_) => Err(Refusal::NoBody),
        }
    }

    /// `parts` of `target` with the body of element `cutter` taken out. A part the cutter takes
    /// wholly goes; when nothing is left, or the cutter does not reach the target, it is refused.
    fn cut(&self, parts: &[Part], target: &Element, cutter: ElementId) -> Result<Vec<Part>, Refusal> {
        let tool = self.get(cutter).ok_or(Refusal::Missing)?;
        let offset = self.grid.offset(tool.tile, target.tile);
        let mut tools: Vec<Solid> = self.body(tool)?.iter().map(|p| p.solid.translated(offset)).collect();
        // tilted otherwise than what it cuts: where it is as seen from there
        if !crate::tilt::same(tool.tilt.as_ref(), target.tilt.as_ref()) {
            let origin = self.grid.origin(target.tile);
            let (of_tool, of_target) = (tool.tilt.unwrap_or_default(), target.tilt.unwrap_or_default());
            tools.iter_mut().for_each(|t| *t = of_target.undone(&of_tool.solid(t, origin), origin));
        }
        if !tools.iter().any(|t| parts.iter().any(|p| overlaps(t, &p.solid))) {
            return Err(Refusal::NotTouching);
        }
        take_out(parts, &tools)
    }

    /// The line join two planar elements (walls or slabs) are given unless told otherwise: the
    /// order they are joined in (the primary runs through) and the kind. Two walls: a mitre, the
    /// thicker one first (of two equally thick, the one with the lower id), as where they cross.
    /// A wall and a slab: square, the slab running through (a floor runs over a wall, a roof over
    /// a wall's head). Two slabs: square, the thicker one running through (of two equally thick,
    /// the one with the lower id). Refused when either is no wall or slab, or they do not meet.
    pub fn line_join_default(&self, a: ElementId, b: ElementId) -> Result<ConnectionDef, Refusal> {
        let planar = |id: ElementId| match self.get(id).map(|e| &e.shape) {
            Some(Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. })) => Ok((true, p.total_thickness())),
            Some(Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { .. }, .. })) => Ok((false, p.total_thickness())),
            Some(_) => Err(Refusal::WallJoin),
            None => Err(Refusal::Missing),
        };
        let ((wall_a, ta), (wall_b, tb)) = (planar(a)?, planar(b)?);
        let a_first = match (wall_a, wall_b) {
            (true, false) => false,
            (false, true) => true,
            _ if (ta - tb).abs() > crate::LINEAR_TOLERANCE => ta > tb,
            _ => a < b,
        };
        let (primary, secondary) = if a_first { (a, b) } else { (b, a) };
        let kind = if wall_a && wall_b { ConnectionKind::Mitre } else { ConnectionKind::Butt };
        let c = ConnectionDef::new(kind, primary, secondary);
        self.check_connection(&c)?;
        Ok(c)
    }

    /// Whether a connection can be made.
    fn check_connection(&self, c: &ConnectionDef) -> Result<(), Refusal> {
        c.check_stiffness()?;
        if let ConnectionKind::Joint(j) = &c.kind {
            return self.connector_join(c, j).map(|_| ());
        }
        if matches!(c.kind, ConnectionKind::Cap(_)) {
            return self.join(c).map(|_| ());
        }
        if c.primary == c.secondary {
            return Err(Refusal::SameMember);
        }
        // Multiple members share a wall corner or a linear junction.
        if !c.others.is_empty() && (c.kind == ConnectionKind::Cut || (!crate::joins::both_walls(self, c) && self.kind_of(c.primary).is_none())) {
            return Err(Refusal::TwoMembers);
        }
        c.line.check()?;
        if c.kind != ConnectionKind::Cut && !c.members().all(|m| self.tilted_alike(c.primary, m)) {
            return Err(Refusal::NotTouching);
        }
        if crate::line_join::applies(self, c) {
            return crate::line_join::connection(self, c);
        }
        match c.kind {
            ConnectionKind::Butt | ConnectionKind::ButtToProfile | ConnectionKind::Mitre | ConnectionKind::EndPlate(_) | ConnectionKind::FinPlate(_) | ConnectionKind::Bend(_) | ConnectionKind::Tee(_) | ConnectionKind::Transition(_) | ConnectionKind::Splice(_) | ConnectionKind::BasePlate(_) | ConnectionKind::Gusset(_) | ConnectionKind::Apart => self.join(c).map(|_| ()),
            ConnectionKind::Joint(j) => self.connector_join(c, &j).map(|_| ()),
            ConnectionKind::Cap(_) => self.join(c).map(|_| ()),
            ConnectionKind::Cut => {
                let target = self.get(c.secondary).ok_or(Refusal::Missing)?;
                let parts = self.body(target)?;
                self.cut(&parts, target, c.primary).map(|_| ())
            }
        }
    }

    /// What the connections joining member `id` do to it (in its tile's frame), where they can be
    /// made: its end planes, and what they add to it and take out of it. Where several cut one
    /// end, it is cut by the one that leaves it shortest: it runs into none of what they join it to.
    fn joined(&self, id: ElementId, tile: TileKey) -> Joined {
        let mut joined = Joined::default();
        let offset = self.grid.offset(TileKey::default(), tile);
        let axes = self.member(id).and_then(|l| crate::element::linear_axes(&l)).ok().map(|(axes, _)| axes);
        for e in self.connections_of(id) {
            let Shape::Connection(c) = &e.shape else { continue };
            if !c.joins(id) {
                continue;
            }
            let made = self.join_of(e);
            let Ok((members, result)) = made.as_ref() else { continue };
            let mine = |k: usize| members.get(k) == Some(&id);
            for &(k, which, plane) in &result.trims {
                if mine(k) {
                    let at = axes.as_ref().and_then(|axes| join::along(axes, &plane));
                    let own = match which {
                        MemberEnd::Start => &mut joined.start,
                        MemberEnd::End => &mut joined.end,
                    };
                    if own.as_ref().is_none_or(|(before, _)| join::shorter(which, *before, at)) {
                        *own = Some((at, Plane { point: plane.point + offset, normal: plane.normal }));
                    }
                }
            }
            joined.additions.extend(result.additions.iter().filter(|(k, _)| mine(*k)).map(|(_, s)| s.translated(offset)));
            joined.removals.extend(result.removals.iter().filter(|(k, _)| mine(*k)).map(|(_, s)| s.translated(offset)));
        }
        joined
    }

    /// Whether the end cuts of its connections leave nothing of member `id`.
    fn trimmed_away(&self, id: ElementId) -> bool {
        let Some(e) = self.get(id) else { return false };
        let Shape::Linear(l) = &e.shape else { return false };
        let joined = self.joined(id, e.tile);
        let [start, end] = joined.ends();
        (start.is_some() || end.is_some()) && Member::of(l).and_then(|m| join::finish(&m, start, end, &[], &[])).is_err()
    }

    /// Whether a connection joins a building system (its other member must be one too).
    fn joins_systems(&self, c: &ConnectionDef) -> bool {
        [c.primary, c.secondary].iter().any(|id| matches!(self.get(*id).map(|e| &e.shape), Some(Shape::System(_))))
    }

    /// A member of a connection: its definition in the frame of tile (0, 0), so both members
    /// share one frame.
    fn member(&self, id: ElementId) -> Result<LinearDef, Refusal> {
        let e = self.get(id).ok_or(Refusal::Missing)?;
        let Shape::Linear(l) = &e.shape else { return Err(Refusal::NotLinear) };
        let offset = self.grid.origin(e.tile);
        Ok(LinearDef { start: l.start + offset, end: l.end + offset, ..l.clone() })
    }

    /// The piece of the level slab `id` under the foot of `column` (its lower end), as a member
    /// a base plate stands on: a block a metre square from the slab's underside to its top.
    /// Refused where the foot is not on the slab: beside its outline, or not at its top.
    fn slab_under(&self, id: ElementId, column: &LinearDef) -> Result<LinearDef, Refusal> {
        let e = self.get(id).ok_or(Refusal::Missing)?;
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, slope: None, .. }, thickness, .. }) = &e.shape else { return Err(Refusal::NotLinear) };
        let offset = self.grid.origin(e.tile);
        let foot = if column.start.z <= column.end.z { column.start } else { column.end };
        let (at, top) = (foot.truncate() - offset.truncate(), top + offset.z);
        let n = outline.len();
        let within = (0..n).filter(|&i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
        }).count() % 2 == 1;
        if !within || (foot.z - top).abs() > 0.1 {
            return Err(Refusal::NotTouching);
        }
        Ok(LinearDef { start: foot.truncate().extend(top - thickness), end: foot.truncate().extend(top), profile: crate::ProfileDef::Rectangle { width: 1.0, height: 1.0 }, roll: 0.0, role: Default::default() })
    }

    /// What a connection does to its members (their ids, in order) in the frame of tile (0, 0);
    /// nothing for a cut, which [`Model::cut`] makes.
    fn join(&self, c: &ConnectionDef) -> Result<(Vec<ElementId>, JoinResult), Refusal> {
        if let ConnectionKind::Joint(j) = &c.kind {
            return self.connector_join(c, j);
        }
        if let ConnectionKind::Cap(cap) = &c.kind {
            if c.primary != c.secondary || !c.others.is_empty() {
                return Err(Refusal::TwoMembers);
            }
            let run = self.member(c.primary)?;
            if !self.kind_of(c.primary).is_some_and(LinearKind::is_service) {
                return Err(Refusal::NotLinear);
            }
            return Ok((vec![c.primary], join::cap(&Member::of(&run)?, cap)?));
        }
        if c.primary == c.secondary {
            return Err(Refusal::SameMember);
        }
        if !c.others.is_empty() && (c.kind == ConnectionKind::Cut || (!crate::joins::both_walls(self, c) && self.kind_of(c.primary).is_none())) {
            return Err(Refusal::TwoMembers);
        }
        if c.kind == ConnectionKind::Cut {
            return Ok((Vec::new(), JoinResult::default()));
        }
        // two walls: the connection says how their joint is made (see `crate::joins`)
        if crate::joins::both_walls(self, c) {
            crate::joins::connection(self, c)?;
            return Ok((Vec::new(), JoinResult { parts: crate::joins::filling(self, c), ..JoinResult::default() }));
        }
        // a wall and a slab, or two slabs: their evaluation takes the join (see `crate::line_join`)
        if crate::line_join::applies(self, c) {
            crate::line_join::connection(self, c)?;
            return Ok((Vec::new(), JoinResult::default()));
        }
        // two building systems: they end at each other as their corner or T junction says
        if self.joins_systems(c) {
            crate::system::connection(self, c)?;
            return Ok((Vec::new(), JoinResult::default()));
        }
        let kind = match c.kind {
            ConnectionKind::Cut => return Ok((Vec::new(), JoinResult::default())),
            ConnectionKind::Joint(j) => return self.connector_join(c, &j),
            // (of one member: made above)
            ConnectionKind::Cap(_) => return Err(Refusal::SameMember),
            ConnectionKind::Butt => JoinKind::Butt,
            ConnectionKind::ButtToProfile => JoinKind::ButtToProfile,
            ConnectionKind::Mitre => JoinKind::Mitre,
            ConnectionKind::EndPlate(plate) => JoinKind::EndPlate(plate),
            ConnectionKind::FinPlate(plate) => JoinKind::FinPlate(plate),
            ConnectionKind::Splice(plate) => JoinKind::Splice(plate),
            ConnectionKind::BasePlate(plate) => JoinKind::BasePlate(plate),
            ConnectionKind::Gusset(plate) => JoinKind::Gusset(plate),
            ConnectionKind::Bend(b) => JoinKind::Bend(b),
            ConnectionKind::Tee(t) => JoinKind::Tee(t),
            ConnectionKind::Transition(t) => JoinKind::Transition(t),
            // two members kept apart: no join
            ConnectionKind::Apart => {
                self.member(c.primary)?;
                self.member(c.secondary)?;
                return Ok((Vec::new(), JoinResult::default()));
            }
        };
        if !c.others.is_empty() { return self.linear_node(c,kind); }
        let second = self.member(c.secondary)?;
        // a column's base plate stands on a slab as on a member: on the slab under its foot
        let first = match (kind, self.member(c.primary)) {
            (JoinKind::BasePlate(_), Err(Refusal::NotLinear)) => self.slab_under(c.primary, &second)?,
            (_, first) => first?,
        };
        let members = [Member::of(&first)?, Member::of(&second)?];
        Ok((vec![c.primary, c.secondary], join::cuts(kind, &members)?))
    }
}

/// The sine of the least angle at which a member is cut on the side of another by itself (10°).
const SHALLOW: f64 = 0.17;

/// The kind a join made automatically gets between `me` and `other`, which meet end to end (with
/// `other_end`) or end to side (`None`): `None` for two in one straight line that need none, or
/// nearly so where one would be cut on the other's side. The rule table is the kind's (`LinearKind::join_rules`).
fn auto_kind(me: (LinearKind, &LinearDef), other: (LinearKind, &LinearDef), other_end: Option<MemberEnd>) -> Option<ConnectionKind> {
    let ((kind, me), (other_kind, other)) = (me, other);
    if other_end.is_none() && is_block(me) && !is_block(other) {
        return None;
    }
    let rules = kind.join_rules(other_kind);
    let role = kind.service_role();
    let like = me.profile == other.profile;
    let (a, b) = ((me.end - me.start).normalize_or_zero(), (other.end - other.start).normalize_or_zero());
    if a.cross(b).length() < 1e-6 {
        return rules.in_line.filter(|_| other_end.is_some() && !like).map(|make| make.connection(like, role));
    }
    let made = match other_end {
        Some(_) => rules.end_to_end.connection(like, role),
        None => rules.end_to_side.connection(false, role),
    };
    // two that run on nearly in line are not cut on each other's side, which would take metres
    // off one of them: each ends where it was drawn
    (made != ConnectionKind::Butt || a.cross(b).length() >= SHALLOW).then_some(made)
}

/// The area of a member's profile (0 when it has none).
fn profile_area(l: &LinearDef) -> f64 {
    l.profile.profile().map_or(0.0, |p| p.area())
}

/// What the connections joining a member do to it, in its tile's frame.
#[derive(Debug, Default)]
struct Joined {
    /// The plane an end is cut to, and how far along the member it crosses its axis.
    start: Option<(Option<f64>, Plane)>,
    end: Option<(Option<f64>, Plane)>,
    additions: Vec<Solid>,
    removals: Vec<Solid>,
}

impl Joined {
    fn ends(&self) -> [Option<Plane>; 2] {
        [&self.start, &self.end].map(|e| e.as_ref().map(|(_, plane)| *plane))
    }
}

/// Whether the boxes round two solids overlap.
fn overlaps(a: &Solid, b: &Solid) -> bool {
    let ((alo, ahi), (blo, bhi)) = (a.bounds(), b.bounds());
    alo.cmplt(bhi).all() && blo.cmplt(ahi).all()
}

/// `parts` with `tools` taken out of them. A part a tool takes wholly goes; when nothing is left,
/// it is refused.
fn take_out(parts: &[Part], tools: &[Solid]) -> Result<Vec<Part>, Refusal> {
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let near: Vec<Solid> = tools.iter().filter(|t| overlaps(t, &part.solid)).cloned().collect();
        if near.len() > 1 {
            // all at once; one after another where that does not close
            match difference(&part.solid, &near) {
                Ok(solid) => {
                    out.push(Part { solid, ..part.clone() });
                    continue;
                }
                Err(Refusal::Empty) => continue,
                Err(_) => {}
            }
        }
        let mut solid = Some(part.solid.clone());
        for t in &near {
            solid = match solid.map(|s| difference(&s, std::slice::from_ref(t))) {
                Some(Ok(rest)) => Some(rest),
                Some(Err(Refusal::Empty)) | None => None,
                Some(Err(other)) => return Err(other),
            };
        }
        if let Some(solid) = solid {
            out.push(Part { solid, ..part.clone() });
        }
    }
    if out.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(out)
}

/// A wall's layers reaching past its ends, cut back to its footprint at its corners, with the
/// walls that run through it taken out.
/// Extrude a sketched elevation through the original layers, before cutting the joins.
fn profiled_parts(p: &PlanarDef, rings: &[Vec<DVec2>], extend: [f64; 2]) -> Result<Vec<(Option<String>, Solid)>, Refusal> {
    let (Some((outer, holes)), PlanarForm::Wall { start, end, base, height }) = (rings.split_first(), &p.form) else {
        return if extend == [0.0; 2] { planar_parts(p) } else { crate::element::planar_parts_extended(p, extend) };
    };
    let thickness = p.total_thickness();
    let (axes, length) = crate::element::wall_axes(*start, *end, *base, thickness)?;
    let profile = wall_section(outer, holes, DVec2::new(length, *height), extend)?;
    let mut parts = crate::element::extrude_layers(p, &[profile], axes)?;
    for (_, solid) in &mut parts {
        cut_wall_openings(solid, p)?;
    }
    Ok(parts)
}



fn wall_section(outer: &[DVec2], holes: &[Vec<DVec2>], size: DVec2, extend: [f64; 2]) -> Result<crate::Profile, Refusal> {
    let outline = outer.iter().map(|v| {
        let mut point = *v * size;
        if v.x <= 1e-9 { point.x -= extend[0]; }
        if v.x >= 1.0 - 1e-9 { point.x += extend[1]; }
        point
    }).collect();
    let holes = holes.iter().map(|ring| ring.iter().map(|v| *v * size).collect()).collect();
    crate::Profile::new(outline, holes)
}

fn cut_wall_openings(solid: &mut Solid, p: &PlanarDef) -> Result<(), Refusal> {
    if let PlanarForm::Wall { start, end, base, .. } = p.form {
        let u = (end - start).normalize();
        for o in &p.openings {
            let at = (start + u * (o.along + o.width * 0.5)).extend(base + o.sill);
            let axes = crate::Axes::new(at, u.extend(0.), glam::DVec3::Z)?;
            let profile = crate::Profile::rectangle(o.width, p.total_thickness() + 0.02)?;
            let tool = Solid::extrude(&profile, &axes, o.height)?;
            *solid = boolean(solid, &tool, BooleanOp::Difference)?;
        }
    }
    Ok(())
}

/// A wall's layers reaching past its ends, cut back to its footprint at its corners, with the
/// walls that run through it taken out.
fn joined_parts(p: &crate::element::PlanarDef, rings: &[Vec<DVec2>], join: &crate::joins::WallJoin) -> Result<Vec<(Option<String>, Solid)>, Refusal> {
    let prism = if join.bands.is_empty() { None } else { Some(join.prism()?) };
    let slots: Vec<Solid> = join.slots.iter().map(|s| s.solid()).collect::<Result<_, _>>()?;
    profiled_parts(p, rings, join.extend)?
        .into_iter()
        .map(|(material, solid)| {
            let mut solid = match &prism {
                Some(prism) => boolean(&solid, prism, BooleanOp::Intersection)?,
                None => solid,
            };
            for slot in &slots {
                solid = boolean(&solid, slot, BooleanOp::Difference)?;
            }
            Ok((material, solid))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DVec2, DVec3};
    use crate::element::{PlanarDef, PlanarForm, PointDef, SystemDef};
    use crate::mesh::Mesh;
    use crate::profile::ProfileDef;

    fn beam(start: DVec3, end: DVec3) -> Shape {
        Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() })
    }

    #[test]
    fn a_join_kept_is_worked_out_once_and_gone_with_the_last_that_keeps_it() {
        let mut m = Model::new(TileGrid::new(1000).unwrap());
        let post = |m: &mut Model, from: DVec3, to: DVec3| {
            let def = LinearDef { start: from, end: to, profile: crate::ProfileDef::Rectangle { width: 0.2, height: 0.2 }, roll: 0.0, role: Default::default() };
            let e = Element::in_project(&m.grid, "Member", None, Shape::Linear(def));
            m.add(e).unwrap()
        };
        let a = post(&mut m, DVec3::ZERO, DVec3::new(0.0, 0.0, 3.0));
        let b = post(&mut m, DVec3::new(0.0, 0.0, 3.0), DVec3::new(4.0, 0.0, 3.0));
        let mitre = Element::in_project(&m.grid, "Mitre", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b)));
        let c = m.add(mitre).unwrap();
        let loose: Vec<_> = [a, b, c].map(|id| m.evaluate(id)).into();
        let same = |m: &Model| std::sync::Arc::ptr_eq(&m.join_of(m.get(c).unwrap()), &m.join_of(m.get(c).unwrap()));
        assert!(!same(&m), "nothing keeps it");
        {
            let _first = m.keep_joins();
            let second = m.keep_joins();
            assert!(same(&m));
            assert_eq!(loose, [a, b, c].map(|id| m.evaluate(id)).to_vec(), "what is made of it is the same");
            // another connection that says it is this one is not taken for it
            let mut other = m.get(c).unwrap().clone();
            other.shape = Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, ElementId(999)));
            assert!(m.join_of(&other).is_err());
            drop(second);
            assert!(same(&m), "the first keeps it still");
        }
        assert!(!same(&m) && m.index().joins.lock().made.is_empty());
    }

    #[test]
    fn what_elements_are_found_by_is_kept_up_to_date_as_finding_it_anew_gives() {
        let mut m = Model::new(TileGrid::default());
        let wall = |x: f64, y: f64, long: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, y), end: DVec2::new(x + long, y), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let same = |m: &Model| {
            let mut anew = m.clone();
            anew.index = Kept::default();
            m.index();
            assert_eq!(m.index(), anew.index());
        };
        same(&m);
        let walls: Vec<ElementId> = (0..12).map(|k| add(&mut m, wall(f64::from(k) * 7.0, 0.0, 6.0))).collect();
        // one too long for the cells
        let long = add(&mut m, wall(0.0, 20.0, 50_000.0));
        let (a, b) = (add(&mut m, beam(DVec3::new(0.0, 5.0, 0.0), DVec3::new(4.0, 5.0, 0.0))), add(&mut m, beam(DVec3::new(4.0, 5.0, 0.0), DVec3::new(4.0, 9.0, 0.0))));
        assert!(!m.update_joins("join", None).0.is_empty());
        same(&m);
        assert_eq!(m.connections_of(a).count(), 1);
        // moved, turned into something else, put back over itself, taken out
        let mut moved = m.get(walls[3]).unwrap().clone();
        moved.shape = wall(300.0, 40.0, 9.0);
        m.replace(moved).unwrap();
        same(&m);
        let mut short = m.get(long).unwrap().clone();
        short.shape = wall(0.0, 20.0, 5.0);
        m.insert(short);
        same(&m);
        m.remove(b);
        same(&m);
        assert_eq!(m.connections_of(a).count(), 0);
        m.remove_all(&walls[5..9]);
        same(&m);
        assert!(m.volumes().0 > 0.0);
        let before = m.volumes().0;
        m.remove(walls[0]);
        assert!(m.volumes().0 < before, "the volume is worked out again after a change");
    }

    /// A straight member of a rectangle.
    fn bar_of(width: f64, height: f64, start: DVec3, end: DVec3) -> Shape {
        Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width, height }, roll: 0.0, role: Default::default() })
    }

    fn add(model: &mut Model, shape: Shape) -> ElementId {
        let grid = model.grid;
        model.add(Element::in_project(&grid, "e", None, shape)).unwrap()
    }

    #[test]
    fn a_copy_of_the_model_shares_the_elements_until_one_of_them_changes() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
        let b = add(&mut m, beam(DVec3::new(0.0, 5.0, 0.0), DVec3::new(4.0, 5.0, 0.0)));
        let before = m.clone();
        let mut e = m.get(a).unwrap().clone();
        e.name = "Edge beam".into();
        m.replace(e).unwrap();
        assert!(!m.elements[&a].same(&before.elements[&a]) && m.elements[&b].same(&before.elements[&b]));
        // the copy is as it was, and an element taken out of one stays in the other
        assert_ne!(before.get(a).unwrap().name, "Edge beam");
        assert_ne!(m, before);
        assert_eq!(m.remove(b).len(), 1);
        assert!(m.get(b).is_none() && before.get(b).is_some());
        // it is stored as an element is
        let text = serde_json::to_string(&before).unwrap();
        assert_eq!(serde_json::from_str::<Model>(&text).unwrap(), before);
    }

    #[test]
    fn the_volumes_of_walls_and_slabs_are_kept_until_an_element_changes() {
        use crate::element::Opening;
        let mut m = Model::new(TileGrid::default());
        assert_eq!(m.volumes(), (0.0, 0.0));
        let wall = |height: f64, openings: Vec<Opening>| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height }, thickness: 0.2, openings, build_up: None });
        let id = add(&mut m, wall(3.0, Vec::new()));
        add(&mut m, beam(DVec3::new(0.0, 5.0, 3.0), DVec3::new(4.0, 5.0, 3.0)));
        let outline = vec![DVec2::new(10.0, 0.0), DVec2::new(14.0, 0.0), DVec2::new(14.0, 5.0), DVec2::new(10.0, 5.0)];
        let slab = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None }));
        let near = |m: &Model, walls: f64, slabs: f64| {
            let v = m.volumes();
            assert!((v.0 - walls).abs() < 1e-9 && (v.1 - slabs).abs() < 1e-9, "{v:?}");
        };
        near(&m, 2.4, 5.0);
        near(&m, 2.4, 5.0);
        // a window in the wall, and the slab gone
        let mut e = m.get(id).unwrap().clone();
        e.shape = wall(3.0, vec![Opening { along: 1.0, sill: 1.0, width: 1.0, height: 1.0, framing: None }]);
        m.replace(e).unwrap();
        near(&m, 2.2, 5.0);
        m.remove(slab);
        near(&m, 2.2, 0.0);
        near(&m.clone(), 2.2, 0.0);
    }

    #[test]
    fn a_wall_under_a_sloped_roof_reaches_up_to_its_underside_and_follows_it() {
        use crate::element::{SlabRole, Slope};
        let mut m = Model::new(TileGrid::default());
        // a roof rising 30 degrees from its eave along x at y = -1, 0.2 thick, its top at 3 at the eave
        let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(7.0, -1.0), DVec2::new(7.0, 5.0), DVec2::new(-1.0, 5.0)];
        let roof = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: SlabRole::Roof, slope: Some(Slope { edge: 0, angle: 30f64.to_radians() }) }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let roof = add(&mut m, roof);
        // a wall up the slope, 6 m high: through the roof
        let wall = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(3.0, 0.0), end: DVec2::new(3.0, 4.0), base: 0.0, height: 6.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        let volume = |m: &Model| m.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let top = |m: &Model| m.evaluate(wall).unwrap().iter().map(|p| p.solid.bounds().1.z).fold(f64::MIN, f64::max);
        assert!((volume(&m) - 0.2 * 4.0 * 6.0).abs() < 1e-9);
        // under the roof: up to its underside, which rises along the wall
        let mut e = m.get(wall).unwrap().clone();
        e.under = Some(roof);
        m.replace(e).unwrap();
        let (t, c) = (30f64.to_radians().tan(), 30f64.to_radians().cos());
        let at = |y: f64| 3.0 + (y + 1.0) * t - 0.2 / c;
        let expected = 0.2 * 4.0 * (at(0.0) + at(4.0)) / 2.0;
        assert!((volume(&m) - expected).abs() < 1e-6, "{} {expected}", volume(&m));
        // its highest point is the underside over its far end (to the wall's far face)
        assert!((top(&m) - at(4.0)).abs() < 1e-6, "{}", top(&m));
        // the roof raised 0.3 m (under the wall's own 6 m all along): the wall follows, and the
        // change touches it
        let before = m.clone();
        let mut r = m.get(roof).unwrap().clone();
        if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) = &mut r.shape {
            *top += 0.3;
        }
        m.replace(r).unwrap();
        assert!(m.touched_since(&before).unwrap().contains(&wall));
        assert!((volume(&m) - 0.2 * 4.0 * (at(0.0) + at(4.0) + 0.6) / 2.0).abs() < 1e-6);
        // let go: as high as it is again
        let mut e = m.get(wall).unwrap().clone();
        e.under = None;
        m.replace(e).unwrap();
        assert!((volume(&m) - 0.2 * 4.0 * 6.0).abs() < 1e-9);
    }

    #[test]
    fn a_wall_stands_on_a_sloped_floor_and_follows_it() {
        use crate::element::Slope;
        let mut m = Model::new(TileGrid::default());
        // a floor rising 10 degrees along y from its edge at y = 0, its top at 0 there
        let angle = 10f64.to_radians();
        let outline = vec![DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0), DVec2::new(6.0, 5.0), DVec2::new(0.0, 5.0)];
        let floor = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: Some(Slope { edge: 0, angle }) }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        // a wall up the slope, over the floor at its low end: its foot from there, its top at 3
        let wall = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(3.0, 1.0), end: DVec2::new(3.0, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        let volume = |m: &Model| m.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let (on, low) = m.slab_below(m.get(wall).unwrap()).unwrap();
        assert!(on == floor && (low - angle.tan()).abs() < 1e-9, "{low}");
        let mut e = m.get(wall).unwrap().clone();
        e.on = Some(floor);
        m.replace(e).unwrap();
        let expected = |up: f64| 0.2 * 3.0 * (3.0 - up - 2.5 * angle.tan());
        assert!((volume(&m) - expected(0.0)).abs() < 1e-6, "{} {}", volume(&m), expected(0.0));
        let before = m.clone();
        let mut f = m.get(floor).unwrap().clone();
        if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) = &mut f.shape {
            *top += 0.4;
        }
        m.replace(f).unwrap();
        assert!(m.touched_since(&before).unwrap().contains(&wall));
        assert!((volume(&m) - expected(0.4)).abs() < 1e-6);
    }

    #[test]
    fn ids_are_never_reused() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, beam(DVec3::ZERO, DVec3::X));
        m.remove(a);
        let b = add(&mut m, beam(DVec3::ZERO, DVec3::X));
        assert!(b > a);
    }

    #[test]
    fn a_refused_element_is_not_added() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let bad = Element::in_project(&grid, "e", None, beam(DVec3::ONE, DVec3::ONE));
        assert_eq!(m.add(bad), Err(Refusal::ZeroLength));
        assert!(m.is_empty());
    }

    #[test]
    fn a_butt_stops_the_secondary_at_the_primary_face() {
        let mut m = Model::new(TileGrid::default());
        // a column at the origin, 400 wide along x (its profile's x is the project's x)
        let column = add(
            &mut m,
            Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() }),
        );
        let b = add(&mut m, beam(DVec3::new(0.0, 0.0, 2.5), DVec3::new(5.0, 0.0, 2.5)));
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, b)));
        let (lo, hi) = m.evaluate(b).unwrap()[0].solid.bounds();
        assert!((lo.x - 0.2).abs() < 1e-12 && (hi.x - 5.0).abs() < 1e-12, "{lo} {hi}");
        let (lo, _) = m.evaluate(column).unwrap()[0].solid.bounds();
        assert!((lo.x + 0.2).abs() < 1e-12, "the primary runs through");
    }

    #[test]
    fn a_mitre_cuts_both_members_on_the_bisector() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, beam(DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 0.0, 0.0)));
        let b = add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b)));
        let va = m.evaluate(a).unwrap()[0].solid.volume();
        let vb = m.evaluate(b).unwrap()[0].solid.volume();
        // a mitre on the bisector takes off as much on the inside as it adds on the outside
        assert!((va - 4.0 * 0.2 * 0.4).abs() < 1e-12, "{va}");
        assert!((vb - 3.0 * 0.2 * 0.4).abs() < 1e-12, "{vb}");
        let (_, hi) = m.evaluate(a).unwrap()[0].solid.bounds();
        assert!((hi.x - 4.1).abs() < 1e-12, "the outer corner reaches the outside of the other member: {hi}");
    }

    #[test]
    fn connections_that_cannot_be_made_are_refused() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
        let parallel = add(&mut m, beam(DVec3::new(0.0, 1.0, 0.0), DVec3::new(4.0, 1.0, 0.0)));
        let far = add(&mut m, beam(DVec3::new(10.0, 5.0, 0.0), DVec3::new(10.0, 8.0, 0.0)));
        let wall = add(
            &mut m,
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::Y, base: 0.0, height: 1.0 }, thickness: 0.1, openings: Vec::new(), build_up: None }),
        );
        let grid = m.grid;
        let try_join = |m: &mut Model, kind, primary, secondary| m.add(Element::in_project(&grid, "c", None, Shape::Connection(ConnectionDef::new(kind, primary, secondary))));
        assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, parallel), Err(Refusal::Parallel));
        assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, far), Err(Refusal::NotTouching));
        assert_eq!(try_join(&mut m, ConnectionKind::Mitre, a, far), Err(Refusal::NotTouching));
        assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, a), Err(Refusal::SameMember));
        assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, wall), Err(Refusal::NotLinear));
        assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, ElementId(999)), Err(Refusal::Missing));
    }

    #[test]
    fn removing_a_member_removes_its_connections() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
        let b = add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b)));
        assert_eq!(m.remove(b).len(), 2);
        assert_eq!(m.len(), 1);
        assert!((m.evaluate(a).unwrap()[0].solid.volume() - 4.0 * 0.08).abs() < 1e-12, "square again");
    }

    fn far_wall(o: DVec2) -> Shape {
        Shape::Planar(PlanarDef {
            form: PlanarForm::Wall { start: DVec2::new(0.123, 0.456) + o, end: DVec2::new(7.891, 3.21) + o, base: 0.0, height: 2.8 },
            thickness: 0.3,
            openings: Vec::new(),
            build_up: None,
        })
    }

    #[test]
    fn far_from_the_origin_a_tile_frame_gives_the_same_solid_bit_for_bit() {
        // the same definition in tile (500, 300), 500 km out, as in tile (0, 0): the kernel only
        // ever sees the small local coordinates, so the solids are identical
        let mut m = Model::new(TileGrid::default());
        let near = add(&mut m, far_wall(DVec2::ZERO));
        let mut far = m.get(near).unwrap().clone();
        far.tile = TileKey { x: 500, y: 300 };
        let far = m.add(far).unwrap();
        let (pn, pf) = (&m.evaluate(near).unwrap()[0], &m.evaluate(far).unwrap()[0]);
        assert_eq!(pf.tile, TileKey { x: 500, y: 300 });
        assert_eq!(pn.solid, pf.solid);
        let mesh = Mesh::of(&pf.solid).unwrap();
        assert!(mesh.positions.iter().all(|p| p.length() < 20.0), "mesh coordinates stay small in the tile frame");
    }

    #[test]
    fn far_from_the_origin_project_input_is_off_by_no_more_than_f64_resolves() {
        // typing the wall in project coordinates 500 km out rounds each coordinate once when it is
        // entered (f64 resolves about 6e-11 m there); the tile frame adds nothing to that
        let mut m = Model::new(TileGrid::default());
        let near = add(&mut m, far_wall(DVec2::ZERO));
        let far = add(&mut m, far_wall(DVec2::new(500_000.0, 300_000.0)));
        let (pn, pf) = (&m.evaluate(near).unwrap()[0], &m.evaluate(far).unwrap()[0]);
        let worst = pn.solid.positions.iter().zip(&pf.solid.positions).map(|(a, b)| (*a - *b).length()).fold(0.0, f64::max);
        assert!(worst < 2.0 * 500_000f64 * f64::EPSILON, "{worst}");
        assert!(worst < crate::LINEAR_TOLERANCE * 1e-4);
    }

    #[test]
    fn members_in_different_tiles_join_in_one_frame() {
        let mut m = Model::new(TileGrid::new(10).unwrap());
        // a beam crossing the tile boundary at x = 10 onto a column in the next tile
        let column = add(
            &mut m,
            Shape::Linear(LinearDef { start: DVec3::new(12.0, 0.0, 0.0), end: DVec3::new(12.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() }),
        );
        let b = add(&mut m, beam(DVec3::new(6.0, 0.0, 2.5), DVec3::new(12.0, 0.0, 2.5)));
        assert_ne!(m.get(column).unwrap().tile, m.get(b).unwrap().tile);
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, b)));
        let part = &m.evaluate(b).unwrap()[0];
        let (_, hi) = part.solid.bounds();
        // the beam's tile is (0, 0): its end stops at x = 11.8 in that frame
        assert!((hi.x - 11.8).abs() < 1e-12, "{hi}");
    }

    #[test]
    fn every_base_element_evaluates() {
        let mut m = Model::new(TileGrid::default());
        let point = add(&mut m, Shape::Point(PointDef { at: DVec3::new(1.0, 1.0, 0.0), rotation: 0.5, size: DVec3::new(0.6, 0.6, 0.9), opening: None, mirrored: false, role: Default::default() }));
        let system = add(
            &mut m,
            Shape::System(SystemDef { start: DVec2::new(0.0, 5.0), end: DVec2::new(6.0, 5.0), base: 0.0, height: 3.0, spacing: DVec2::new(1.2, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 }),
        );
        assert!((m.evaluate(point).unwrap()[0].solid.volume() - 0.6 * 0.6 * 0.9).abs() < 1e-12);
        assert!(m.evaluate(system).unwrap().len() > 10);
        for id in [point, system] {
            for part in m.evaluate(id).unwrap() {
                Mesh::of(&part.solid).unwrap();
            }
        }
        assert_eq!(m.tiles().len(), 1);
    }

    fn wall_along_x() -> Shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    #[test]
    fn a_beam_through_a_wall_cuts_its_way_through() {
        let mut m = Model::new(TileGrid::default());
        let wall = add(&mut m, wall_along_x());
        let b = add(&mut m, beam(DVec3::new(3.0, -2.0, 2.5), DVec3::new(3.0, 2.0, 2.5)));
        let before = m.evaluate(wall).unwrap()[0].solid.volume();
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, b, wall)));
        let after = m.evaluate(wall).unwrap()[0].solid.volume();
        assert!((before - after - 0.2 * 0.4 * 0.2).abs() < 1e-9, "{before} - {after}");
        assert!((m.evaluate(b).unwrap()[0].solid.volume() - 4.0 * 0.08).abs() < 1e-9, "the cutter keeps its body");
        // removing the beam removes the cut, and the wall is whole again
        m.remove(b);
        assert!((m.evaluate(wall).unwrap()[0].solid.volume() - before).abs() < 1e-12);
    }

    #[test]
    fn cuts_that_cannot_be_made_are_refused() {
        let mut m = Model::new(TileGrid::default());
        let wall = add(&mut m, wall_along_x());
        let far = add(&mut m, beam(DVec3::new(3.0, 5.0, 2.5), DVec3::new(3.0, 9.0, 2.5)));
        let block = add(&mut m, Shape::Point(PointDef { at: DVec3::new(3.0, 0.0, -1.0), rotation: 0.0, size: DVec3::new(8.0, 2.0, 6.0), opening: None, mirrored: false, role: Default::default() }));
        let grid = m.grid;
        let try_cut = |m: &mut Model, primary, secondary| m.add(Element::in_project(&grid, "c", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, primary, secondary))));
        assert_eq!(try_cut(&mut m, far, wall), Err(Refusal::NotTouching));
        assert_eq!(try_cut(&mut m, block, wall), Err(Refusal::Empty), "it would take the whole wall");
        assert_eq!(try_cut(&mut m, wall, wall), Err(Refusal::SameMember));
        let joint = try_cut(&mut m, block, far).map(|_| ()).err();
        assert_eq!(joint, Some(Refusal::NotTouching));
    }

    #[test]
    fn two_elements_cutting_each_other_do_not_go_round_in_circles() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, wall_along_x());
        let b = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(3.0, -2.0), end: DVec2::new(3.0, 2.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, a, b)));
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, b, a)));
        // each is cut by the other's whole body: the crossing goes from both
        let (va, vb) = (m.evaluate(a).unwrap()[0].solid.volume(), m.evaluate(b).unwrap()[0].solid.volume());
        assert!((va - (6.0 - 0.2) * 0.2 * 3.0).abs() < 1e-9 && (vb - (4.0 - 0.2) * 0.2 * 3.0).abs() < 1e-9, "{va} {vb}");
    }

    #[test]
    fn a_curtain_wall_cut_by_a_beam_loses_the_parts_it_takes() {
        let mut m = Model::new(TileGrid::default());
        let s = add(
            &mut m,
            Shape::System(SystemDef { start: DVec2::ZERO, end: DVec2::new(3.0, 0.0), base: 0.0, height: 3.0, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 }),
        );
        let parts = m.evaluate(s).unwrap().len();
        let b = add(&mut m, beam(DVec3::new(0.75, -1.0, 2.0), DVec3::new(0.75, 1.0, 2.0)));
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, b, s)));
        let cut = m.evaluate(s).unwrap();
        assert_eq!(cut.len(), parts, "the beam cuts a hole in one panel, no part goes");
        let glass: f64 = cut.iter().filter(|p| p.class == "IfcPlate").map(|p| p.solid.volume()).sum();
        assert!((glass - (4.0 * 1.45 * 1.45 * 0.02 - 0.2 * 0.4 * 0.02)).abs() < 1e-9, "{glass}");
    }

    #[test]
    fn a_butt_to_the_profile_connection_runs_the_secondary_on_to_the_web_of_an_i_column() {
        let mut m = Model::new(TileGrid::default());
        let column = add(
            &mut m,
            Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::ISection { height: 0.3, width: 0.3, web: 0.01, flange: 0.02 }, roll: 0.0, role: Default::default() }),
        );
        let b = add(&mut m, beam(DVec3::new(0.0, 0.0, 2.5), DVec3::new(5.0, 0.0, 2.5)));
        // the square butt stops at the flange tips (x = 0.15), 0.2 × 0.4 over 4.85 m
        let square = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, b)));
        assert!((m.evaluate(b).unwrap()[0].solid.volume() - 4.85 * 0.2 * 0.4).abs() < 1e-9);
        // the join that follows the profile is chosen in its place: the beam runs to the web (x = 0.005)
        m.remove(square);
        let joint = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::ButtToProfile, column, b)));
        assert!((m.evaluate(b).unwrap()[0].solid.volume() - 4.995 * 0.2 * 0.4).abs() < 1e-9);
        // it is a join like a butt: no body of its own, no fixity, and it reads back from JSON
        assert!(m.evaluate(joint).unwrap().is_empty());
        assert_eq!(ConnectionKind::ButtToProfile.fixity(), None);
        let json = serde_json::to_string(m.get(joint).unwrap()).unwrap();
        assert!(json.contains("butt_to_profile"), "{json}");
        assert_eq!(&serde_json::from_str::<Element>(&json).unwrap(), m.get(joint).unwrap());
    }

    #[test]
    fn an_end_plate_connection_has_a_body_and_changes_both_members() {
        let mut m = Model::new(TileGrid::default());
        let column = add(
            &mut m,
            Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }),
        );
        let b = add(&mut m, beam(DVec3::new(0.0, 0.0, 2.5), DVec3::new(5.0, 0.0, 2.5)));
        let (column_before, beam_before) = (m.evaluate(column).unwrap()[0].solid.volume(), m.evaluate(b).unwrap()[0].solid.volume());
        let plate = crate::join::EndPlate::default();
        let joint = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::EndPlate(plate), column, b)));
        assert_eq!(m.get(joint).unwrap().class(), "IfcElementAssembly");
        let parts = m.evaluate(joint).unwrap();
        assert_eq!(parts.len(), 9, "a plate, four bolts and the four welds of the beam on the plate");
        // the beam stops at the plate: 0.15 + 0.015 from the column's axis
        let beam_after = m.evaluate(b).unwrap()[0].solid.volume();
        assert!((beam_before - beam_after - 0.165 * 0.2 * 0.4).abs() < 1e-9, "{beam_before} - {beam_after}");
        // the column is drilled for the bolts, 50 mm deep (the holes start at its face)
        let hole = crate::profile::Profile::circle(0.022).unwrap().area();
        let column_after = m.evaluate(column).unwrap()[0].solid.volume();
        assert!((column_before - column_after - 4.0 * hole * 0.05).abs() < 1e-9, "{column_before} - {column_after}");
        // and it reads back from JSON with its sizes
        let json = serde_json::to_string(m.get(joint).unwrap()).unwrap();
        assert!(json.contains("end_plate") && json.contains("0.015"), "{json}");
        assert_eq!(&serde_json::from_str::<Element>(&json).unwrap(), m.get(joint).unwrap());
    }

    #[test]
    fn a_fin_plate_connection_is_a_hinge_with_a_plate_and_bolts_through_the_web() {
        let mut m = Model::new(TileGrid::default());
        let column = add(&mut m, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::steel("HEA 200").unwrap(), roll: 0.0, role: Default::default() }));
        let b = add(&mut m, Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.5), end: DVec3::new(5.0, 0.0, 2.5), profile: ProfileDef::steel("IPE 300").unwrap(), roll: 0.0, role: Default::default() }));
        let free = add(&mut m, Shape::Linear(LinearDef { start: DVec3::new(0.0, 9.0, 2.5), end: DVec3::new(5.0, 9.0, 2.5), profile: ProfileDef::steel("IPE 300").unwrap(), roll: 0.0, role: Default::default() }));
        let whole = m.evaluate(free).unwrap()[0].solid.volume();
        let plate = crate::join::FinPlate::default();
        let kind = ConnectionKind::FinPlate(plate);
        assert_eq!((kind.fixity(), ConnectionKind::EndPlate(Default::default()).fixity(), ConnectionKind::Butt.fixity()), (Some(crate::Fixity::Pinned), Some(crate::Fixity::Rigid), None));
        let joint = add(&mut m, Shape::Connection(ConnectionDef::new(kind, column, b)));
        assert_eq!(m.get(joint).unwrap().class(), "IfcElementAssembly");
        let parts = m.evaluate(joint).unwrap();
        assert_eq!(parts.iter().map(|p| p.class).collect::<Vec<_>>(), ["IfcPlate", "IfcMechanicalFastener", "IfcMechanicalFastener", "IfcMechanicalFastener", "IfcFastener", "IfcFastener"], "a plate, three bolts and a weld on each side of the plate");
        // the plate: 240 by 10 with three 22 mm holes, from the web of the HEA 200 (6.5 mm, 96.75 mm
        // behind its flanges' tips) to 90 mm past those tips: welded to steel, not hanging free
        let hole = crate::profile::Profile::circle(0.022).unwrap().area();
        assert!((parts[0].solid.volume() - ((0.09 + 0.09675) * 0.24 - 3.0 * hole) * 0.01).abs() < 1e-9, "{}", parts[0].solid.volume());
        assert!((parts[0].solid.bounds().0.x - 0.00325).abs() < 1e-6, "{:?}", parts[0].solid.bounds());
        // against the web's side: an IPE 300's web is 7.1 mm, so the plate lies from y = 3.55 mm
        let (lo, hi) = parts[0].solid.positions.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.y.abs()), hi.max(p.y.abs())));
        assert!((lo - 0.00355).abs() < 1e-4 && (hi - 0.01355).abs() < 1e-4, "{lo} {hi}");
        // the beam is shorter than a free one and its web is drilled
        let joined = m.evaluate(b).unwrap()[0].solid.volume();
        assert!(joined < whole - 3.0 * hole * 0.007, "{joined} {whole}");
        // a plate too high for the profile is refused
        let high = ConnectionKind::FinPlate(crate::join::FinPlate { rows: 5, ..plate });
        let mut changed = m.get(joint).unwrap().clone();
        changed.shape = Shape::Connection(ConnectionDef::new(high, column, b));
        assert_eq!(m.replace(changed), Err(Refusal::BoltsDoNotFit));
        let json = serde_json::to_string(m.get(joint).unwrap()).unwrap();
        assert!(json.contains("fin_plate"), "{json}");
        assert_eq!(&serde_json::from_str::<Element>(&json).unwrap(), m.get(joint).unwrap());
    }

    #[test]
    fn a_connection_with_a_stiffness_is_semi_rigid_and_keeps_it_in_a_file() {
        let mut m = Model::default();
        let column = add(&mut m, bar_of(0.3, 0.3, DVec3::ZERO, DVec3::new(0.0, 0.0, 6.0)));
        let beam = add(&mut m, bar_of(0.2, 0.4, DVec3::new(0.0, 0.0, 3.0), DVec3::new(5.0, 0.0, 3.0)));
        let plain = ConnectionDef::new(ConnectionKind::EndPlate(Default::default()), column, beam);
        assert_eq!(plain.fixity(), Some(crate::Fixity::Rigid));
        assert!(serde_json::to_value(&plain).unwrap().get("stiffness").is_none(), "written only where it is given");
        let sprung = ConnectionDef { stiffness: Some(25_000.0), ..plain.clone() };
        assert_eq!(sprung.fixity(), Some(crate::Fixity::SemiRigid));
        assert_eq!(serde_json::from_value::<ConnectionDef>(serde_json::to_value(&sprung).unwrap()).unwrap(), sprung);
        // a butt says nothing to the analysis, whatever is typed on it
        assert_eq!(ConnectionDef { kind: ConnectionKind::Butt, ..sprung.clone() }.fixity(), None);
        let of = |stiffness: f64| Element::in_project(&TileGrid::default(), "Joint", None, Shape::Connection(ConnectionDef { stiffness: Some(stiffness), ..plain.clone() }));
        assert_eq!(m.add(of(0.0)), Err(Refusal::NotPositive));
        assert!(m.add(of(25_000.0)).is_ok());
    }

    #[test]
    fn a_splice_and_a_base_plate_are_assemblies_with_their_fixity() {
        let mut m = Model::new(TileGrid::default());
        let steel = |a: DVec3, b: DVec3, name: &str| Shape::Linear(LinearDef { role: Default::default(), start: a, end: b, profile: ProfileDef::steel(name).unwrap(), roll: 0.0 });
        // two beams in one line: joined by nothing of themselves, spliced on request
        let a = add(&mut m, steel(DVec3::new(0.0, 0.0, 3.0), DVec3::new(4.0, 0.0, 3.0), "IPE 300"));
        let b = add(&mut m, steel(DVec3::new(4.0, 0.0, 3.0), DVec3::new(9.0, 0.0, 3.0), "IPE 300"));
        assert!(joints(&m).is_empty());
        let before = m.evaluate(a).unwrap()[0].solid.volume();
        let kind = ConnectionKind::Splice(crate::join::EndPlate::default());
        assert_eq!(kind.fixity(), Some(crate::Fixity::Rigid));
        let splice = add(&mut m, Shape::Connection(ConnectionDef::new(kind, a, b)));
        assert_eq!(m.get(splice).unwrap().class(), "IfcElementAssembly");
        assert_eq!(m.evaluate(splice).unwrap().len(), 14, "two plates, four bolts and four welds on each plate");
        assert!(m.evaluate(a).unwrap()[0].solid.volume() < before, "the beam makes room for its plate");
        // a steel column on a concrete pile: a base plate, a hinge to the analysis
        let pile = add(&mut m, Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(20.0, 0.0, -8.0), end: DVec3::new(20.0, 0.0, 0.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0 }));
        let column = add(&mut m, steel(DVec3::new(20.0, 0.0, 0.0), DVec3::new(20.0, 0.0, 3.0), "HEA 200"));
        let kind = ConnectionKind::BasePlate(crate::join::BasePlate::default());
        assert_eq!(kind.fixity(), Some(crate::Fixity::Pinned));
        let base = add(&mut m, Shape::Connection(ConnectionDef::new(kind, pile, column)));
        let parts = m.evaluate(base).unwrap();
        assert_eq!(parts.iter().filter(|p| p.class == "IfcMechanicalFastener").count(), 4);
        assert!(parts.iter().any(|p| p.material.as_deref() == Some("grout")));
        let (lo, _) = m.evaluate(column).unwrap()[0].solid.bounds();
        assert!((lo.z - 0.05).abs() < 1e-9, "the column stands on grout and plate: {lo}");
        let json = serde_json::to_string(m.get(base).unwrap()).unwrap();
        assert!(json.contains("base_plate"), "{json}");
        assert_eq!(&serde_json::from_str::<Element>(&json).unwrap(), m.get(base).unwrap());
        // a splice of members at an angle is refused
        let c = add(&mut m, steel(DVec3::new(30.0, 0.0, 3.0), DVec3::new(34.0, 0.0, 3.0), "IPE 300"));
        let d = add(&mut m, steel(DVec3::new(34.0, 0.0, 3.0), DVec3::new(34.0, 4.0, 3.0), "HEA 200"));
        let grid = m.grid;
        let bent = Element::in_project(&grid, "c", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Splice(Default::default()), c, d)));
        assert_eq!(m.add(bent).map(|_| ()), Err(Refusal::NotInLine));
    }

    fn joints(m: &Model) -> Vec<ConnectionDef> {
        m.iter()
            .filter_map(|e| match &e.shape {
                Shape::Connection(c) => Some(c.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn members_drawn_to_meet_are_joined_automatically() {
        let mut m = Model::new(TileGrid::default());
        // two beams of one profile at a corner: a mitre
        let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
        add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
        let (added, removed) = m.update_joins("Joint", None);
        assert_eq!((added.len(), removed.len()), (1, 0));
        assert_eq!(joints(&m)[0].kind, ConnectionKind::Mitre);
        assert_eq!(m.get(added[0]).unwrap().name, "Joint 1");
        // a third ending on the first's side: a butt, the first runs through
        let c = add(&mut m, beam(DVec3::new(2.0, -3.0, 0.0), DVec3::new(2.0, 0.0, 0.0)));
        let (added, _) = m.update_joins("Joint", None);
        assert_eq!(added.len(), 1);
        let butt = joints(&m).into_iter().find(|j| j.secondary == c).unwrap();
        assert_eq!((butt.kind, butt.primary), (ConnectionKind::Butt, a));
        // nothing more to join: running again adds nothing
        assert_eq!(m.update_joins("Joint", None), (Vec::new(), Vec::new()));
        // the node of the mitre is the corner
        let mitre = m.iter().find(|e| matches!(&e.shape, Shape::Connection(j) if j.kind == ConnectionKind::Mitre)).unwrap().id;
        assert!((m.join_node(mitre).unwrap() - DVec3::new(4.0, 0.0, 0.0)).length() < 1e-12);
    }

    #[test]
    fn a_larger_profile_runs_through_and_a_straight_line_gets_no_join() {
        let mut m = Model::new(TileGrid::default());
        let column = add(
            &mut m,
            Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 0.0), end: DVec3::new(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() }),
        );
        let b = add(&mut m, beam(DVec3::new(0.0, 0.0, 3.0), DVec3::new(5.0, 0.0, 3.0)));
        add(&mut m, beam(DVec3::new(5.0, 0.0, 3.0), DVec3::new(9.0, 0.0, 3.0)));
        let (added, _) = m.update_joins("Joint", None);
        assert_eq!(added.len(), 1, "the beams in one line get none");
        let j = &joints(&m)[0];
        assert_eq!((j.kind, j.primary, j.secondary), (ConnectionKind::Butt, column, b));
    }

    #[test]
    fn a_pile_cap_stays_whole_and_the_beams_stop_at_its_sides() {
        let mut m = Model::new(TileGrid::default());
        let member = |a: DVec3, b: DVec3, width: f64, height: f64| Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width, height }, roll: 0.0, role: Default::default() });
        let block = add(&mut m, member(DVec3::new(0.0, 0.0, -1.47), DVec3::new(0.0, 0.0, -0.27), 2.2, 2.2));
        // one through it, one that ends in it beside its middle, and one that passes it
        let through = add(&mut m, member(DVec3::new(-3.0, 0.0, -0.57), DVec3::new(3.0, 0.0, -0.57), 0.6, 0.6));
        let into = add(&mut m, member(DVec3::new(0.6, 0.7, -0.57), DVec3::new(0.6, 4.0, -0.57), 0.6, 0.6));
        let past = add(&mut m, member(DVec3::new(-3.0, 1.5, -0.57), DVec3::new(-1.2, 1.5, -0.57), 0.6, 0.6));
        m.update_joins("Joint", None);
        let volume = |m: &Model, id| m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        assert!((volume(&m, block) - 2.2 * 2.2 * 1.2).abs() < 1e-9, "{}", volume(&m, block));
        assert!((volume(&m, through) - 0.36 * 3.8).abs() < 1e-9, "{}", volume(&m, through));
        assert!((volume(&m, into) - 0.36 * 2.9).abs() < 1e-9, "{}", volume(&m, into));
        assert!((volume(&m, past) - 0.36 * 1.8).abs() < 1e-9);
        // the one that ends in it is joined to it as to any member it ends on
        assert_eq!(joints(&m).iter().map(|c| (c.kind, c.primary, c.secondary)).collect::<Vec<_>>(), [(ConnectionKind::Butt, block, into), (ConnectionKind::Cut, block, through)]);
        assert_eq!(m.update_joins("Joint", None), (Vec::new(), Vec::new()), "once");
        // moved aside, the beams are whole again
        let mut e = m.get(block).unwrap().clone();
        e.shape = member(DVec3::new(20.0, 0.0, -1.47), DVec3::new(20.0, 0.0, -0.27), 2.2, 2.2);
        m.replace(e).unwrap();
        assert_eq!(m.update_joins("Joint", Some(&[block])).1.len(), 2);
        assert!((volume(&m, through) - 0.36 * 6.0).abs() < 1e-9);
    }

    #[test]
    fn only_meetings_of_what_changed_are_joined() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
        let b = add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
        let c = add(&mut m, beam(DVec3::new(10.0, 0.0, 0.0), DVec3::new(10.0, 3.0, 0.0)));
        assert!(m.update_joins("Joint", Some(&[c])).0.is_empty(), "c meets nothing");
        assert_eq!(m.update_joins("Joint", Some(&[b])).0.len(), 1, "b meets a");
        let _ = a;
    }

    #[test]
    fn looking_only_at_what_changed_gives_the_joins_of_the_whole() {
        // a frame of four bays drawn beam by beam, then members moved and taken away: after every
        // step the joins are those found by going over the whole model
        let line = |a: (f64, f64), b: (f64, f64)| beam(DVec3::new(a.0, a.1, 0.0), DVec3::new(b.0, b.1, 0.0));
        let mut lines = Vec::new();
        for k in 0..5 {
            let at = k as f64 * 3.0;
            lines.push(line((at, 0.0), (at, 6.0)));
            if k > 0 {
                lines.extend([line((at - 3.0, 0.0), (at, 0.0)), line((at - 3.0, 2.0), (at, 2.0)), line((at, 6.0), (at - 3.0, 6.0))]);
            }
        }
        let (mut quick, mut whole) = (Model::new(TileGrid::default()), Model::new(TileGrid::default()));
        let seen = |m: &Model| {
            let mut found: Vec<_> = joints(m).into_iter().map(|j| (format!("{:?}", j.kind), j.primary, j.secondary)).collect();
            found.sort();
            found
        };
        let step = |quick: &mut Model, whole: &mut Model, changed: ElementId, what: &str| {
            let (a, b) = (quick.update_joins("Joint", Some(&[changed])), whole.update_joins("Joint", None));
            assert_eq!((a.0.len(), a.1.len()), (b.0.len(), b.1.len()), "{what}");
            assert_eq!(seen(quick), seen(whole), "{what}");
        };
        let mut ids = Vec::new();
        for shape in lines {
            let id = add(&mut quick, shape.clone());
            assert_eq!(add(&mut whole, shape), id);
            step(&mut quick, &mut whole, id, "drawn");
            ids.push(id);
        }
        assert!(seen(&quick).len() > 12, "{:?}", seen(&quick));
        for (k, by) in [(4, DVec3::new(0.0, 1.0, 0.0)), (0, DVec3::new(-1.0, 0.0, 0.0)), (0, DVec3::new(1.0, 0.0, 0.0))] {
            for m in [&mut quick, &mut whole] {
                let mut moved = m.get(ids[k]).unwrap().clone();
                moved.translate(&m.grid, by);
                m.replace(moved).unwrap();
            }
            step(&mut quick, &mut whole, ids[k], "moved");
        }
        for m in [&mut quick, &mut whole] {
            m.elements.remove(&ids[8]);
            m.index = Kept::default();
        }
        step(&mut quick, &mut whole, ids[8], "taken away");
    }

    #[test]
    fn a_join_goes_when_its_members_part() {
        let mut m = Model::new(TileGrid::default());
        add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
        let b = add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
        m.update_joins("Joint", None);
        let mut moved = m.get(b).unwrap().clone();
        moved.translate(&m.grid, DVec3::new(1.0, 0.0, 0.0));
        m.replace(moved).unwrap();
        let (added, removed) = m.update_joins("Joint", None);
        assert_eq!((added.len(), removed.len()), (0, 1));
        assert!(joints(&m).is_empty());
    }

    #[test]
    fn windows_that_overlap_are_both_cut_out_of_their_wall() {
        use crate::element::OpeningKind;
        let wall = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(7.0, 5.0), base: 0.5, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let u = DVec2::new(2.0, 1.0).normalize();
        let hole = |along: f64, sill: f64, w: f64, h: f64, kind| Shape::Point(PointDef { at: (DVec2::new(1.0, 2.0) + u * along).extend(0.5 + sill), rotation: u.to_angle(), size: DVec3::new(w, 0.04, h), opening: Some(kind), mirrored: false, role: Default::default() });
        let mut m = Model::new(TileGrid::default());
        let id = add(&mut m, wall);
        let volume = |m: &Model| m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let whole = volume(&m);
        // a window from 1.0 to 2.2, the same one from 0.3 to 1.6 over it, one beside them, a door
        // that overlaps that one
        add(&mut m, hole(1.5, 1.0, 1.2, 1.2, OpeningKind::Window));
        add(&mut m, hole(1.5, 0.3, 1.2, 1.3, OpeningKind::Window));
        assert!((volume(&m) - (whole - 0.2 * 1.2 * 1.9)).abs() < 1e-6, "{}", volume(&m));
        add(&mut m, hole(4.0, 1.0, 1.0, 1.0, OpeningKind::Window));
        add(&mut m, hole(4.6, 0.0, 1.0, 2.1, OpeningKind::Door));
        assert!((volume(&m) - (whole - 0.2 * (1.2 * 1.9 + 0.6 * 1.0 + 2.1))).abs() < 1e-6, "{}", volume(&m));
        // a wall on a bed of mortar: a door that stands on the floor opens it from its foot, and
        // one on the floor over it, that starts at the wall's top, leaves the others alone
        let mut m = Model::new(TileGrid::default());
        let id = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(7.0, 0.0), base: 11.32, height: 3.28 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
        let at = |x: f64, z: f64, h: f64| Shape::Point(PointDef { at: DVec3::new(x, 0.0, z), rotation: 0.0, size: DVec3::new(1.1, 0.04, h), opening: Some(OpeningKind::Window), mirrored: false, role: Default::default() });
        for shape in [at(1.0, 12.3, 1.26), at(3.0, 11.3, 2.12), at(5.0, 14.6, 1.0), at(5.0, 14.6 - 1e-10, 1.0)] {
            add(&mut m, shape);
        }
        assert_eq!(m.openings_of(id).len(), 2, "{:?}", m.openings_of(id));
        let volume = m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        assert!((volume - 0.2 * (7.0 * 3.28 - 1.1 * (1.26 + 2.1))).abs() < 1e-6, "{volume}");
    }

    #[test]
    fn a_door_cuts_the_wall_it_stands_in_and_moved_to_another_the_first_closes() {
        use crate::element::OpeningKind;
        let wall = |y: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, y), end: DVec2::new(6.0, y), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let door = |x: f64, y: f64, rotation: f64| Shape::Point(PointDef { at: DVec3::new(x, y, 0.0), rotation, size: DVec3::new(0.9, 0.04, 2.1), opening: Some(OpeningKind::Door), mirrored: false, role: Default::default() });
        let mut m = Model::new(TileGrid::default());
        let (south, north) = (add(&mut m, wall(0.0)), add(&mut m, wall(4.0)));
        let whole = 6.0 * 0.2 * 3.0;
        let hole = 0.9 * 0.2 * 2.1;
        let volume = |m: &Model, id| m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let id = add(&mut m, door(2.0, 0.05, 0.0));
        assert_eq!(m.get(id).unwrap().class(), "IfcDoor");
        // the door is a frame of three members and a leaf; a window a frame of four and a pane of glass
        let parts = m.evaluate(id).unwrap();
        assert_eq!((parts.len(), parts.iter().filter(|p| p.material.is_some()).count()), (4, 0));
        let window = add(&mut m, Shape::Point(PointDef { at: DVec3::new(4.5, 0.0, 0.9), rotation: 0.0, size: DVec3::new(1.2, 0.04, 1.2), opening: Some(OpeningKind::Window), mirrored: false, role: Default::default() }));
        let parts = m.evaluate(window).unwrap();
        assert_eq!(parts.len(), 5);
        let glass: Vec<_> = parts.iter().filter(|p| p.material.as_deref() == Some("glass")).collect();
        assert!(glass.len() == 1 && glass[0].class == "IfcPlate" && (glass[0].solid.volume() - 1.08 * 1.08 * 0.02).abs() < 1e-9);
        m.remove(window);
        assert!((volume(&m, south) - (whole - hole)).abs() < 1e-9 && (volume(&m, north) - whole).abs() < 1e-9);
        assert_eq!(m.openings_of(south), vec![Opening { along: 1.55, sill: 0.0, width: 0.9, height: 2.1, framing: None }]);
        // moved into the north wall: the south wall closes, the north one opens
        let mut moved = m.get(id).unwrap().clone();
        moved.shape = door(3.0, 4.0, std::f64::consts::PI);
        m.replace(moved).unwrap();
        assert!((volume(&m, south) - whole).abs() < 1e-9 && (volume(&m, north) - (whole - hole)).abs() < 1e-9);
        // square to the wall, beside it, or out past its end it cuts nothing; the wall stays whole
        for (x, y, rotation) in [(3.0, 4.0, 1.5), (3.0, 4.5, 0.0), (5.8, 4.0, 0.0)] {
            let mut e = m.get(id).unwrap().clone();
            e.shape = door(x, y, rotation);
            m.replace(e).unwrap();
            assert!((volume(&m, north) - whole).abs() < 1e-9, "{x} {y} {rotation}");
        }
        // the wall removed, the door still stands
        let mut back = m.get(id).unwrap().clone();
        back.shape = door(3.0, 4.0, 0.0);
        m.replace(back).unwrap();
        m.remove(north);
        assert!(m.get(id).is_some() && m.evaluate(id).is_ok());
    }

    #[test]
    fn a_model_round_trips_through_json() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, beam(DVec3::new(1000.5, 2.0, 0.0), DVec3::new(1004.5, 2.0, 0.0)));
        let b = add(&mut m, beam(DVec3::new(1004.5, 2.0, 0.0), DVec3::new(1004.5, 5.0, 0.0)));
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b)));
        let json = serde_json::to_string(&m).unwrap();
        let back: Model = serde_json::from_str(&json).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.evaluate(a), m.evaluate(a));
    }

    /// A rectangular duct 400 × 200, 1 mm of sheet, from `start` to `end`.
    fn duct(start: DVec3, end: DVec3) -> Shape {
        let shape = bim_library::ProfileShape::Rhs { h: 0.2, b: 0.4, t: 0.001, r_out: 0.0, r_in: 0.0 };
        Shape::Linear(LinearDef { start, end, profile: ProfileDef::Catalogue { designation: "400×200".into(), shape }, roll: 0.0, role: crate::element::LinearRole::Duct })
    }

    #[test]
    fn two_ducts_that_meet_at_a_corner_get_a_bend_and_one_that_ends_on_another_a_tee() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        let b = add(&mut m, duct(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 3.0, 2.6)));
        let branch = add(&mut m, duct(DVec3::new(2.0, 0.0, 2.6), DVec3::new(2.0, -2.0, 2.6)));
        assert_eq!(m.get(a).unwrap().class(), "IfcDuctSegment");
        let (added, _) = m.update_joins("Fitting", None);
        assert_eq!(added.len(), 2, "a bend and a tee");
        let kinds: Vec<ConnectionKind> = added.iter().map(|id| match &m.get(*id).unwrap().shape { Shape::Connection(c) => c.kind, other => panic!("{other:?}") }).collect();
        let bend = added[kinds.iter().position(|k| matches!(k, ConnectionKind::Bend(_))).expect("a bend")];
        let tee = added[kinds.iter().position(|k| matches!(k, ConnectionKind::Tee(_))).expect("a tee")];
        assert_eq!(m.get(bend).unwrap().class(), "IfcDuctFitting");
        // a quarter turn is one closed hollow solid of the fitting's class
        let parts = m.evaluate(bend).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!((parts[0].class, parts[0].solid.check()), ("IfcDuctFitting", Ok(())));
        assert!(parts[0].solid.volume() > 0.0 && parts[0].solid.volume() < 0.1 * 0.4 * 0.2 * 0.4 * std::f64::consts::FRAC_PI_2, "hollow: {}", parts[0].solid.volume());
        // the radius is once the width (0.4): both ducts stop 0.4 from the corner
        let (lo, hi) = m.evaluate(a).unwrap()[0].solid.bounds();
        assert!((hi.x - 3.6).abs() < 1e-9 && lo.x.abs() < 1e-9, "{lo} {hi}");
        let (lo, _) = m.evaluate(b).unwrap()[0].solid.bounds();
        assert!((lo.y - 0.4).abs() < 1e-9, "{lo}");
        // the bend stays within the corner's square, and reaches both ducts
        let (lo, hi) = parts.iter().map(|p| p.solid.bounds()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d))).unwrap();
        assert!((lo.x - 3.6).abs() < 1e-9 && (hi.y - 0.4).abs() < 1e-9 && hi.x <= 4.2 + 0.003 && lo.y >= -0.2 - 0.003, "{lo} {hi}");
        // the main has a hole where the branch leaves it: it is the wall of one side there, as wide
        // and as high as the branch is inside
        let Shape::Linear(LinearDef { profile, .. }) = &m.get(a).unwrap().shape else { panic!("a duct") };
        let section = profile.profile().unwrap();
        let (lo, hi) = section.holes()[0].iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let (inside, wall) = (hi - lo, 0.2 - hi.x);
        let whole = section.area() * 3.6;
        let cut = whole - m.evaluate(a).unwrap()[0].solid.volume();
        assert!((cut - inside.x * inside.y * wall).abs() < 1e-7, "{cut} {inside} {wall}");
        // the branch stops 0.1 short of the main's side (at y = −0.2), and the tee's branch fills that
        let (_, hi) = m.evaluate(branch).unwrap()[0].solid.bounds();
        assert!((hi.y + 0.3).abs() < 1e-9, "{hi}");
        let tee_parts = m.evaluate(tee).unwrap();
        let (lo, hi) = tee_parts[0].solid.bounds();
        assert!(tee_parts.len() == 1 && (lo.y + 0.3).abs() < 1e-9 && (hi.y + 0.2).abs() < 1e-9, "{lo} {hi}");
        // a structural beam meeting a duct gets no fitting
        let mut m = Model::new(TileGrid::default());
        add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        add(&mut m, beam(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 3.0, 2.6)));
        let (added, _) = m.update_joins("Joint", None);
        assert!(added.iter().all(|id| matches!(&m.get(*id).unwrap().shape, Shape::Connection(c) if !matches!(c.kind, ConnectionKind::Bend(_) | ConnectionKind::Tee(_)))));
    }

    #[test]
    fn a_tee_leaves_its_run_straight_on_a_collar_widening_or_at_a_slant() {
        use join::{Tee, TeeMake};
        let made = |m: &mut Model, joint: ElementId, tee: Tee| {
            let mut e = m.get(joint).unwrap().clone();
            let Shape::Connection(c) = e.shape else { panic!("a tee") };
            e.shape = Shape::Connection(ConnectionDef { kind: ConnectionKind::Tee(tee), ..c });
            m.replace(e.clone())?;
            assert_eq!(serde_json::from_value::<Element>(serde_json::to_value(&e).unwrap()).unwrap(), e);
            m.evaluate(joint)
        };
        // a duct 0.4 wide, and one like it from the middle of its side at y = −0.2
        let mut m = Model::new(TileGrid::default());
        let main = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        let branch = add(&mut m, duct(DVec3::new(2.0, 0.0, 2.6), DVec3::new(2.0, -2.0, 2.6)));
        let joint = m.update_joins("Fitting", None).0[0];
        let straight = m.evaluate(main).unwrap()[0].solid.volume();
        let of = |make, turned| Tee { make, turned, ..Tee::of(crate::LinearRole::Duct) };
        for (tee, from, to) in [
            (of(TeeMake::Straight, false), 1.8, 2.2),
            (of(TeeMake::Saddle, false), 1.77, 2.23),
            (of(TeeMake::Shoe, false), 1.8, 2.3),
            (of(TeeMake::Shoe, true), 1.7, 2.2),
            (of(TeeMake::Cone, false), 1.75, 2.25),
            (of(TeeMake::Wye, false), 1.8, 2.3),
            (of(TeeMake::Wye, true), 1.7, 2.2),
        ] {
            let parts = made(&mut m, joint, tee).unwrap();
            let (lo, hi) = parts[0].solid.bounds();
            assert_eq!((parts.len(), parts[0].class, parts[0].solid.check()), (1, "IfcDuctFitting", Ok(())), "{tee:?}");
            // from the side of the one to the end of the other, no higher than the duct it is on
            assert!((lo - DVec3::new(from, -0.3, 2.5)).length() < 1e-6 && (hi - DVec3::new(to, -0.2, 2.7)).length() < 1e-6, "{tee:?} {lo} {hi}");
            assert!((m.evaluate(branch).unwrap()[0].solid.bounds().1.y + 0.3).abs() < 1e-9);
            // what widens has a wider hole under it, the rest one as wide as the branch
            let left = m.evaluate(main).unwrap()[0].solid.volume();
            assert_eq!(left < straight - 1e-7, matches!(tee.make, TeeMake::Shoe | TeeMake::Cone), "{tee:?} {left} {straight}");
        }
        // on the end of the run there is no room to lean over it
        let mut m = Model::new(TileGrid::default());
        add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        add(&mut m, duct(DVec3::new(3.75, 0.0, 2.6), DVec3::new(3.75, -2.0, 2.6)));
        let joint = m.update_joins("Fitting", None).0[0];
        assert!(made(&mut m, joint, of(TeeMake::Wye, false)).is_err() && made(&mut m, joint, of(TeeMake::Wye, true)).is_ok());

        // on a round pipe each stands on its round face
        let mut m = Model::new(TileGrid::default());
        add(&mut m, pipe(DVec3::new(0.0, 0.0, 1.0), DVec3::new(4.0, 0.0, 1.0)));
        add(&mut m, pipe(DVec3::new(2.0, 0.0, 1.0), DVec3::new(2.0, 0.0, 3.0)));
        let joint = m.update_joins("Fitting", None).0[0];
        for make in TeeMake::ALL {
            let parts = made(&mut m, joint, Tee { make, ..Tee::of(crate::LinearRole::Pipe) }).unwrap();
            let (lo, _) = parts[0].solid.bounds();
            assert_eq!((parts.len(), parts[0].solid.check()), (1, Ok(())), "{make:?}");
            assert!(lo.z < 1.02 && lo.z > 1.0 - 1e-6, "{make:?} {lo}");
        }
    }

    #[test]
    fn a_bend_is_round_of_straight_pieces_or_one_sharp_corner() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        add(&mut m, duct(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 3.0, 2.6)));
        let bend = m.update_joins("Fitting", None).0[0];
        let section = m.get(a).map(|e| match &e.shape { Shape::Linear(l) => l.profile.profile().unwrap().area(), _ => panic!("a duct") }).unwrap();
        let mut volumes = Vec::new();
        for (make, sides) in [(join::BendMake::Smooth, 6), (join::BendMake::Segments, 4), (join::BendMake::Mitre, 2)] {
            let mut e = m.get(bend).unwrap().clone();
            e.shape = Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(join::Bend { make, ..join::Bend::of(crate::LinearRole::Duct) }), ..match e.shape { Shape::Connection(c) => c, _ => panic!("a bend") } });
            m.replace(e.clone()).unwrap();
            assert_eq!(serde_json::from_value::<Element>(serde_json::to_value(&e).unwrap()).unwrap(), e);
            // the runs stop where they did: at the width of the duct from the corner
            assert!((m.evaluate(a).unwrap()[0].solid.bounds().1.x - 3.6).abs() < 1e-9);
            let parts = m.evaluate(bend).unwrap();
            assert_eq!((parts.len(), parts[0].solid.check()), (1, Ok(())), "{make:?}");
            // two ends, and four sides outside and inside for each straight piece
            assert_eq!(parts[0].solid.faces.len(), 2 + 8 * sides, "{make:?}");
            volumes.push(parts[0].solid.volume() / section);
        }
        // a mitre is as long as the two legs of the corner, the round one as its arc
        assert!((volumes[2] - 0.8).abs() < 1e-6, "{volumes:?}");
        assert!(volumes[0] < volumes[1] && volumes[1] < volumes[2] && (volumes[0] - 0.4 * std::f64::consts::FRAC_PI_2).abs() < 0.01, "{volumes:?}");
        // and reaches the outer corner of the two ducts
        let (_, hi) = m.evaluate(bend).unwrap()[0].solid.bounds();
        assert!((hi.x - 4.2).abs() < 1e-9, "{hi}");
    }

    #[test]
    fn a_cap_closes_an_open_end_until_a_run_meets_it() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        assert_eq!(m.open_service_ends(a).len(), 2);
        let cap = |at_end| Shape::Connection(ConnectionDef::new(ConnectionKind::Cap(join::Cap { at_end, ..join::Cap::of(crate::LinearRole::Duct) }), a, a));
        let (start, end) = (add(&mut m, cap(false)), add(&mut m, cap(true)));
        assert!(m.open_service_ends(a).is_empty());
        // each is a closed piece of 20 mm within the duct's own length, and the duct stops at it
        for (id, from, to) in [(start, 0.0, 0.02), (end, 3.98, 4.0)] {
            let parts = m.evaluate(id).unwrap();
            let (lo, hi) = parts[0].solid.bounds();
            assert!(parts.len() == 1 && (lo.x - from).abs() < 1e-9 && (hi.x - to).abs() < 1e-9, "{lo} {hi}");
            assert!((parts[0].solid.volume() - 0.02 * (hi.y - lo.y) * (hi.z - lo.z)).abs() < 1e-9, "no hole through it");
            assert_eq!(m.get(id).unwrap().class(), "IfcDuctFitting");
        }
        let (lo, hi) = m.evaluate(a).unwrap()[0].solid.bounds();
        assert!((lo.x - 0.02).abs() < 1e-9 && (hi.x - 3.98).abs() < 1e-9, "{lo} {hi}");
        let back: Element = serde_json::from_value(serde_json::to_value(m.get(end).unwrap()).unwrap()).unwrap();
        assert_eq!(&back, m.get(end).unwrap());
        // a duct drawn on from the end takes the cap's place with a bend; the other cap stays
        let b = add(&mut m, duct(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 3.0, 2.6)));
        let (added, removed) = m.update_joins("Fitting", Some(&[b]));
        assert_eq!(removed, [end]);
        assert!(matches!(&m.get(added[0]).unwrap().shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::Bend(_))));
        assert!(m.get(start).is_some() && m.open_service_ends(a).is_empty() && m.open_service_ends(b).len() == 1);
        // a beam has no end to cap
        let beam = add(&mut m, beam(DVec3::new(0.0, 9.0, 0.0), DVec3::new(4.0, 9.0, 0.0)));
        let on_beam = Element::in_project(&m.grid, "Cap", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Cap(join::Cap::of(crate::LinearRole::Pipe)), beam, beam)));
        assert_eq!(m.add(on_beam), Err(Refusal::NotLinear));
    }

    #[test]
    fn runs_beside_each_other_get_one_fitting_flush_or_bent() {
        let small = |y: f64| Shape::Linear(LinearDef {
            start: DVec3::new(4.0, y, 2.6),
            end: DVec3::new(8.0, y, 2.6),
            profile: ProfileDef::Catalogue { designation: "ø200".into(), shape: bim_library::ProfileShape::Chs { d: 0.2, t: 0.001 } },
            roll: 0.0,
            role: crate::element::LinearRole::Duct,
        });
        // the duct is 400 wide: a round one of 200 that lies 100 aside has a side in line with it
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        let b = add(&mut m, small(0.1));
        let (added, _) = m.update_joins("Fitting", None);
        assert_eq!(added.len(), 1);
        let Shape::Connection(c) = &m.get(added[0]).unwrap().shape else { panic!() };
        assert!(matches!(c.kind, ConnectionKind::Transition(join::Transition { offset: Some(join::Offset::Straight), .. })));
        let (lo, hi) = m.evaluate(added[0]).unwrap()[0].solid.bounds();
        assert!((lo.x - 3.85).abs() < 1e-9 && (hi.x - 4.15).abs() < 1e-9 && (lo.y + 0.2).abs() < 1e-6 && (hi.y - 0.2).abs() < 1e-6, "{lo} {hi}");
        assert!(m.open_service_ends(a).len() == 1 && m.open_service_ends(b).len() == 1, "the ends it joins are closed");
        // not flush, two lines stay apart by themselves
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        let b = add(&mut m, duct(DVec3::new(4.5, 0.7, 2.6), DVec3::new(8.0, 0.7, 2.6)));
        assert!(m.update_joins("Fitting", None).0.is_empty());
        // joined by hand: 700 aside takes 700 along, of which 500 lies between them
        let kind = |offset| ConnectionKind::Transition(join::Transition::beside(crate::LinearRole::Duct, offset));
        let made = Element::in_project(&m.grid, "Offset", None, Shape::Connection(ConnectionDef::new(kind(join::Offset::Round), a, b)));
        let joint = m.add(made).unwrap();
        let end = m.evaluate(a).unwrap()[0].solid.bounds().1.x;
        assert!((end - 3.9).abs() < 1e-9, "{end}");
        let round = m.evaluate(joint).unwrap()[0].solid.clone();
        let (lo, hi) = round.bounds();
        assert!((lo.x - 3.9).abs() < 1e-9 && (hi.x - 4.6).abs() < 1e-9 && (lo.y + 0.2).abs() < 1e-6 && (hi.y - 0.9).abs() < 1e-6, "{lo} {hi}");
        round.check().unwrap();
        // it stays when a run is moved a little, and goes when that is turned
        assert!(m.update_joins("Fitting", Some(&[a])).1.is_empty());
        let mut turned = m.get(b).unwrap().clone();
        turned.shape = Element::in_project(&m.grid, "", None, duct(DVec3::new(4.5, 0.7, 2.6), DVec3::new(4.5, 5.0, 2.6))).shape;
        turned.tile = Element::in_project(&m.grid, "", None, duct(DVec3::new(4.5, 0.7, 2.6), DVec3::new(4.5, 5.0, 2.6))).tile;
        m.replace(turned).unwrap();
        assert_eq!(m.update_joins("Fitting", Some(&[b])).1, [joint]);
    }

    #[test]
    fn two_ducts_in_one_line_of_different_sizes_get_a_transition_and_a_riser_gets_bends() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        let round = Shape::Linear(LinearDef {
            start: DVec3::new(4.0, 0.0, 2.6),
            end: DVec3::new(8.0, 0.0, 2.6),
            profile: ProfileDef::Catalogue { designation: "ø250".into(), shape: bim_library::ProfileShape::Chs { d: 0.25, t: 0.001 } },
            roll: 0.0,
            role: crate::element::LinearRole::Duct,
        });
        let b = add(&mut m, round);
        // a second duct of the same size in line with the first: nothing between them
        add(&mut m, duct(DVec3::new(-3.0, 0.0, 2.6), DVec3::new(0.0, 0.0, 2.6)));
        let (added, _) = m.update_joins("Fitting", None);
        assert_eq!(added.len(), 1);
        let Shape::Connection(c) = &m.get(added[0]).unwrap().shape else { panic!() };
        assert!(matches!(c.kind, ConnectionKind::Transition(_)));
        // both stop 0.15 short; the fitting is one closed hollow solid between them, as wide as
        // the rectangle at the one end and as the circle at the other
        let (_, hi) = m.evaluate(a).unwrap()[0].solid.bounds();
        let (lo, _) = m.evaluate(b).unwrap()[0].solid.bounds();
        assert!((hi.x - 3.85).abs() < 1e-9 && (lo.x - 4.15).abs() < 1e-9, "{hi} {lo}");
        let parts = m.evaluate(added[0]).unwrap();
        let (lo, hi) = parts[0].solid.bounds();
        assert_eq!((parts.len(), parts[0].class), (1, "IfcDuctFitting"));
        assert!((lo.x - 3.85).abs() < 1e-9 && (hi.x - 4.15).abs() < 1e-9 && (hi.y - 0.2).abs() < 1e-6 && (hi.z - 2.725).abs() < 1e-6, "{lo} {hi}");
        let solid = 0.3 * (0.4 * 0.2 + 0.25 * 0.25 * 0.785) / 2.0;
        assert!(parts[0].solid.volume() < solid * 0.1, "hollow: {}", parts[0].solid.volume());

        // a duct going up from the end of a level one: a bend into the riser
        let mut m = Model::new(TileGrid::default());
        add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
        // rolled a quarter turn, so its width lies across the level run as that one's does
        let Shape::Linear(up) = duct(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 5.6)) else { panic!() };
        let riser = add(&mut m, Shape::Linear(LinearDef { roll: std::f64::consts::FRAC_PI_2, ..up }));
        let (added, _) = m.update_joins("Fitting", None);
        let parts = m.evaluate(added[0]).unwrap();
        assert_eq!((added.len(), parts.len()), (1, 1));
        // the bend turns in the duct's height (0.2): the riser starts 0.2 above the level run
        let (lo, _) = m.evaluate(riser).unwrap()[0].solid.bounds();
        assert!((lo.z - 2.8).abs() < 1e-9, "{lo}");
    }

    #[test]
    fn automatic_fittings_do_not_join_unclassified_pipes_to_ducts() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, duct(DVec3::ZERO, DVec3::X * 5.0));
        let b = add(&mut m, pipe(DVec3::Y, DVec3::ZERO));
        assert!(m.update_joins("Fitting", Some(&[a, b])).0.is_empty());
    }

    #[test]
    fn two_end_cuts_cannot_consume_a_short_run() {
        let mut m = Model::new(TileGrid::default());
        let a = DVec3::X * 3.0;
        let b = a + DVec3::Y * 0.6;
        add(&mut m, duct(DVec3::ZERO, a));
        let short = add(&mut m, duct(a, b));
        add(&mut m, duct(b, b + DVec3::X * 3.0));
        m.update_joins("Fitting", None);
        assert!(!m.evaluate(short).unwrap().is_empty());
    }

    #[test]
    fn beams_that_run_on_nearly_in_line_keep_their_length() {
        // the second begins 10 mm within the first, three degrees off its line; a third lies in
        // the first's own line with its end within it
        let turned = |deg: f64| DVec3::new(deg.to_radians().cos(), deg.to_radians().sin(), 0.0);
        for (width, height, turn, into) in [(0.5, 0.54, 3.0, 0.01), (0.24, 0.24, 0.05, 0.47), (0.5, 0.54, 8.0, 0.01)] {
            let mut m = Model::new(TileGrid::default());
            let first = add(&mut m, bar_of(width, height, DVec3::ZERO, DVec3::X * 7.0));
            let from = DVec3::X * (7.0 - into);
            let second = add(&mut m, bar_of(0.2, 0.2, from, from + turned(turn) * 4.0));
            m.update_joins("Join", None);
            for (id, length) in [(first, 7.0), (second, 4.0)] {
                let (lo, hi) = m.evaluate(id).unwrap()[0].solid.bounds();
                assert!((hi.x - lo.x - length).abs() < 0.05, "{turn}: {lo} {hi}");
            }
        }
    }

    #[test]
    fn a_join_that_would_leave_nothing_of_a_member_leaves_it_whole() {
        let mut m = Model::new(TileGrid::default());
        add(&mut m, bar_of(1.0, 1.0, DVec3::new(0.0, -5.0, 0.0), DVec3::new(0.0, 5.0, 0.0)));
        // a stub that lies within the beam it ends on
        let stub = add(&mut m, bar_of(0.18, 0.18, DVec3::ZERO, DVec3::X * 0.3));
        let (added, _) = m.update_joins("Join", None);
        assert!(added.is_empty());
        assert!((m.evaluate(stub).unwrap()[0].solid.volume() - 0.18 * 0.18 * 0.3).abs() < 1e-9);
        // nor when the join is there already, from a file
        let beam = m.iter().next().unwrap().id;
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, beam, stub)));
        assert!((m.evaluate(stub).unwrap()[0].solid.volume() - 0.18 * 0.18 * 0.3).abs() < 1e-9);
    }

    #[test]
    fn runs_of_different_services_are_not_joined_and_a_fitting_takes_its_runs_service() {
        use crate::element::Service;
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let of = |m: &mut Model, service: Option<Service>, start: DVec3, end: DVec3| {
            let mut e = Element::in_project(&grid, "e", None, duct(start, end));
            e.service = service;
            m.add(e).unwrap()
        };
        let (at, x, y) = (DVec3::new(4.0, 0.0, 2.6), DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 4.0, 2.6));
        of(&mut m, Some(Service::ReturnAir), at, y);
        of(&mut m, Some(Service::SupplyAir), x, at);
        assert!(m.update_joins("Fitting", None).0.is_empty(), "supply and return do not join");
        // a third of the supply's own service, and one of none: each joins the supply run
        of(&mut m, Some(Service::SupplyAir), at, DVec3::new(4.0, -4.0, 2.6));
        let (added, _) = m.update_joins("Fitting", None);
        assert_eq!(added.len(), 1);
        assert_eq!(m.get(added[0]).unwrap().service, Some(Service::SupplyAir));
        // it is kept when the element is written and read
        let read: Element = serde_json::from_str(&serde_json::to_string(m.get(added[0]).unwrap()).unwrap()).unwrap();
        assert_eq!(read.service, Some(Service::SupplyAir));
    }
    fn pipe(start: DVec3, end: DVec3) -> Shape {
        let shape = bim_library::ProfileShape::Chs { d: 0.022, t: 0.001 };
        Shape::Linear(LinearDef { start, end, profile: ProfileDef::Catalogue { designation: "Ø22".into(), shape }, roll: 0.0, role: crate::element::LinearRole::Pipe })
    }


    #[test]
    fn resized_device_moves_each_port_and_straight_pipe_segments_follow() {
        let mut m = Model::new(TileGrid::default());
        let pump = add(&mut m, Shape::Point(PointDef {
            at:DVec3::ZERO, rotation:0., size:DVec3::splat(1.), role:crate::PointRole::Pump,
            opening:None, mirrored:false,
        }));
        let q = DVec3::Z * 0.5;
        let left = add(&mut m,pipe(q-DVec3::X*4., q-DVec3::X*0.5));
        let right = add(&mut m,pipe(q+DVec3::X*0.5, q+DVec3::X*4.));
        let tail = add(&mut m,pipe(q+DVec3::X*4., q+DVec3::X*8.));
        let mut body=m.get(pump).unwrap().clone();
        let Shape::Point(p)=&mut body.shape else {panic!()};
        p.size.x=2.;
        m.replace(body).unwrap();
        assert_eq!(m.member(left).unwrap().end,q-DVec3::X);
        assert_eq!(m.member(right).unwrap().start,q+DVec3::X);
        let mut axis=m.member(right).unwrap();
        axis.end.x+=0.4;
        let moved=m.get(right).unwrap().reshaped(&m.grid,Shape::Linear(axis));
        m.edit_connected(vec![moved],&[]).unwrap();
        assert_eq!(m.member(tail).unwrap().start.x,4.4);
        assert_eq!(m.network(pump).len(),4);
    }

    #[test]
    fn resizing_a_duct_keeps_the_elbow_and_tee_and_rejects_an_oversize_turn() {
        let mut m=Model::new(TileGrid::default());
        let main=add(&mut m,duct(DVec3::ZERO,DVec3::X*6.));
        let end=add(&mut m,duct(DVec3::X*6.,DVec3::new(6.,4.,0.)));
        let branch=add(&mut m,duct(DVec3::X*3.,DVec3::new(3.,-4.,0.)));
        let (joints,_)=m.update_joins("Fitting",None);
        assert_eq!(joints.len(),2);
        let mut line=m.member(main).unwrap();
        line.profile=ProfileDef::Rectangle{width:0.6,height:0.3};
        let resized=m.get(main).unwrap().reshaped(&m.grid,Shape::Linear(line.clone()));
        m.replace(resized).unwrap();
        assert!(joints.iter().all(|&id|m.evaluate(id).is_ok()));
        assert_eq!(m.connections_of(end).count(),1);
        assert_eq!(m.connections_of(branch).count(),1);
        assert!(joints.iter().all(|&id|!m.evaluate(id).unwrap().is_empty()));
        let before=m.clone();
        let mut elbow=m.member(end).unwrap();
        elbow.profile=ProfileDef::Rectangle{width:12.,height:0.3};
        line.profile=elbow.profile.clone();
        let edits=vec![m.get(main).unwrap().reshaped(&m.grid,Shape::Linear(line)),
            m.get(end).unwrap().reshaped(&m.grid,Shape::Linear(elbow))];
        assert!(m.edit_connected(edits,&[]).is_err());
        assert_eq!(m,before);
    }

    #[test]
    fn an_appliance_has_connectors_and_a_run_ending_on_one_is_of_its_network() {
        use crate::element::{PointRole, Service};
        let mut m = Model::new(TileGrid::default());
        let boiler = add(&mut m, Shape::Point(PointDef { at: DVec3::new(0.0, 0.0, 1.2), rotation: 0.0, size: DVec3::new(0.5, 0.3, 0.7), opening: None, mirrored: false, role: PointRole::Boiler }));
        let found = m.connectors(boiler);
        assert_eq!(found.len(), 6, "five pipes below and the flue on top");
        assert!(found.iter().all(|(_, run)| run.is_none()));
        // its block and a stub at every connector
        assert_eq!(m.evaluate(boiler).unwrap().len(), 7);
        let cold = found.iter().find(|(c, _)| c.service == Some(Service::ColdWater)).unwrap().0;
        assert!((cold.at - DVec3::new(0.09, 0.0, 1.2)).length() < 1e-9 && cold.out == -DVec3::Z);
        // a cold water pipe up to it, a pipe on from that one, and one apart
        let served = |m: &mut Model, shape: Shape, service: Service| {
            let grid = m.grid;
            let mut e = Element::in_project(&grid, "p", None, shape);
            e.service = Some(service);
            m.add(e).unwrap()
        };
        let riser = served(&mut m, pipe(DVec3::new(0.09, 0.0, 0.2), cold.at), Service::ColdWater);
        let feed = served(&mut m, pipe(DVec3::new(3.0, 0.0, 0.2), DVec3::new(0.09, 0.0, 0.2)), Service::ColdWater);
        let apart = served(&mut m, pipe(DVec3::new(3.0, 2.0, 0.2), DVec3::new(0.0, 2.0, 0.2)), Service::ColdWater);
        // a hot water pipe ending on the cold connector does not connect
        let hot = served(&mut m, pipe(DVec3::new(0.09, -2.0, 1.2), cold.at), Service::HotWater);
        let (added, _) = m.update_joins("Joint", None);
        let on: Vec<_> = m.connectors(boiler).into_iter().filter_map(|(c, run)| Some((c.service?, run?))).collect();
        assert_eq!(on, vec![(Service::ColdWater, riser)]);
        let network = m.network(boiler);
        assert!(network.contains(&riser) && network.contains(&feed) && network.contains(&boiler));
        assert!(added.iter().any(|j| network.contains(j)), "the bend between them too");
        assert!(!network.contains(&apart) && !network.contains(&hot));
        assert_eq!(m.network(feed), network);
        assert_eq!(m.network(apart), vec![apart]);
        // a cable to a light from above and one to an outlet from the wall behind it, which is of
        // the outlet's own service
        let light = add(&mut m, Shape::Point(PointDef { at: DVec3::new(0.0, 20.0, 2.5), rotation: 0.0, size: DVec3::new(0.3, 0.3, 0.1), opening: None, mirrored: false, role: PointRole::Light }));
        let of_data = Shape::Point(PointDef { at: DVec3::new(0.0, 25.0, 0.3), rotation: 0.0, size: DVec3::new(0.08, 0.04, 0.08), opening: None, mirrored: false, role: PointRole::Outlet });
        let outlet = served(&mut m, of_data, Service::Data);
        let tray = |start: DVec3, end: DVec3| Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.02, height: 0.02 }, roll: 0.0, role: crate::LinearRole::CableTray });
        let above = served(&mut m, tray(DVec3::new(0.0, 20.0, 3.0), DVec3::new(0.0, 20.0, 2.6)), Service::Power);
        let behind = DVec3::new(0.0, 25.02, 0.34);
        served(&mut m, tray(DVec3::new(0.0, 26.0, 0.34), behind), Service::Power);
        assert_eq!(m.connectors(outlet)[0].1, None, "a power cable does not end on a data outlet");
        let data = served(&mut m, tray(DVec3::new(1.0, 25.02, 0.34), behind), Service::Data);
        assert_eq!((m.connectors(light)[0].1, m.connectors(outlet)[0].1), (Some(above), Some(data)));
        // turned a quarter, its connectors turn with it
        let turned = PointDef { at: DVec3::ZERO, rotation: std::f64::consts::FRAC_PI_2, size: DVec3::new(1.0, 0.1, 0.6), opening: None, mirrored: false, role: PointRole::Radiator };
        let c = turned.connectors();
        assert!((c[0].at - DVec3::new(0.0, -0.5, 0.06)).length() < 1e-9 && (c[0].out - DVec3::new(0.0, -1.0, 0.0)).length() < 1e-9);
    }

    #[test]
    fn the_connectors_of_its_type_go_before_those_of_the_role_and_the_run_follows_them() {
        use crate::element::{PointRole, Service};
        use bim_library::object::{Side, TypeConnector};
        for service in Service::ALL {
            assert_eq!((serde_json::to_value(service).unwrap(), Service::of_key(service.key())), (service.key().into(), Some(service)));
        }
        let mut m = Model::default();
        let own = TypeConnector { side: Side::Right, at: [0.0, 0.5], role: bim_library::LinearRole::Pipe, service: Some("heating_supply".into()), size: 0.02 };
        let radiator = PointDef { at: DVec3::new(2.0, 1.0, 0.0), rotation: 0.0, size: DVec3::new(1.0, 0.1, 0.6), opening: None, mirrored: false, role: PointRole::Radiator };
        let plain = Element::in_project(&m.grid, "Radiator", None, Shape::Point(radiator));
        assert!(serde_json::to_value(&plain).unwrap().get("type_connectors").is_none(), "written only where it has them");
        let id = m.add(Element { type_connectors: vec![own.clone()], ..plain }).unwrap();
        let found = m.connectors(id);
        assert_eq!(found.len(), 1, "in place of the two a radiator has");
        assert!(found[0].0.at.distance(DVec3::new(2.5, 1.0, 0.5)) < 1e-9 && found[0].0.service == Some(Service::HeatingSupply));
        // its box and the one stub
        assert_eq!(m.evaluate(id).unwrap().len(), 2);
        let profile = ProfileDef::Catalogue { designation: "Ø20".into(), shape: bim_library::ProfileShape::Chs { d: 0.02, t: 0.002 } };
        let line = LinearDef { start: DVec3::new(2.5, 1.0, 0.5), end: DVec3::new(6.0, 1.0, 0.5), profile, roll: 0.0, role: crate::LinearRole::Pipe };
        let mut run = Element::in_project(&m.grid, "Pipe", None, Shape::Linear(line));
        run.service = Some(Service::HeatingSupply);
        let run = m.add(run).unwrap();
        assert_eq!(m.connectors(id)[0].1, Some(run));
        // the type has it lower now: the element takes that, and the end of the run goes along
        let lower = Element { type_connectors: vec![TypeConnector { at: [0.0, 0.1], ..own }], ..m.get(id).unwrap().clone() };
        m.replace(lower.clone()).unwrap();
        assert_eq!(m.connectors(id)[0].1, Some(run));
        assert!(m.member(run).unwrap().start.distance(DVec3::new(2.5, 1.0, 0.1)) < 1e-9);
        // a type that takes no pipe there is refused while the run is on it
        let duct = TypeConnector { role: bim_library::LinearRole::Duct, service: None, ..lower.type_connectors[0].clone() };
        assert_eq!(m.replace(Element { type_connectors: vec![duct], ..lower.clone() }), Err(Refusal::NotTouching));
        assert_eq!(m.get(id).unwrap(), &lower);
        // moved, it keeps them
        let moved = lower.reshaped(&m.grid, lower.shape_in_project(&m.grid));
        assert_eq!(moved.type_connectors, lower.type_connectors);
    }

    /// The connections of `m` as (kind, primary, secondary), by the order the elements were added.
    fn connections_of_all(m: &Model, order: &[ElementId]) -> Vec<String> {
        let at = |id: ElementId| order.iter().position(|o| *o == id).unwrap();
        let mut found: Vec<String> = m
            .iter()
            .filter_map(|e| match &e.shape {
                Shape::Connection(c) => Some(format!("{:?} {} {}", c.kind, at(c.primary), at(c.secondary))),
                _ => None,
            })
            .collect();
        found.sort();
        found
    }

    /// A frame, a duct run and a pipe run with every way two elements can meet.
    fn mixed_run() -> (Model, Vec<ElementId>) {
        let mut m = Model::new(TileGrid::default());
        let v = DVec3::new;
        let shapes = vec![
            // 0..3: a column, a beam on its top (end to end), a beam at an angle, a beam ending on the side of the first
            Shape::Linear(LinearDef { start: v(0.0, 0.0, 0.0), end: v(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }),
            beam(v(0.0, 0.0, 3.0), v(5.0, 0.0, 3.0)),
            beam(v(5.0, 0.0, 3.0), v(5.0, 4.0, 3.0)),
            beam(v(2.5, 0.0, 3.0), v(2.5, -3.0, 3.0)),
            // 4..7: ducts: corner, tee, in line with another size
            duct(v(10.0, 0.0, 2.6), v(14.0, 0.0, 2.6)),
            duct(v(14.0, 0.0, 2.6), v(14.0, 3.0, 2.6)),
            duct(v(12.0, 0.0, 2.6), v(12.0, -2.0, 2.6)),
            {
                let shape = bim_library::ProfileShape::Rhs { h: 0.3, b: 0.5, t: 0.001, r_out: 0.0, r_in: 0.0 };
                Shape::Linear(LinearDef { start: v(14.0, 3.0, 2.6), end: v(14.0, 6.0, 2.6), profile: ProfileDef::Catalogue { designation: "500×300".into(), shape }, roll: 0.0, role: crate::element::LinearRole::Duct })
            },
            // 8..10: pipes: corner, a riser at the corner, a pipe ending on a duct's end
            pipe(v(20.0, 0.0, 1.0), v(23.0, 0.0, 1.0)),
            pipe(v(23.0, 0.0, 1.0), v(23.0, 0.0, 3.0)),
            pipe(v(14.0, 6.0, 2.6), v(14.0, 8.0, 2.6)),
            // 11: a beam against the end of a pipe, 12: a duct and a column where they touch
            beam(v(23.0, 0.0, 3.0), v(27.0, 0.0, 3.0)),
            duct(v(0.0, 0.0, 3.0), v(0.0, 4.0, 3.0)),
        ];
        let ids: Vec<ElementId> = shapes.into_iter().map(|s| add(&mut m, s)).collect();
        m.update_joins("Joint", None);
        (m, ids)
    }

    #[test]
    fn the_connections_of_a_mixed_model_are_what_they_were() {
        let (m, ids) = mixed_run();
        // pinned before the one rule table of `LinearKind::join_rules` replaced the service gate
        assert_eq!(
            connections_of_all(&m, &ids),
            [
                "Bend(Bend { radius: 1.0, role: Duct, make: Smooth }) 5 4",
                "Bend(Bend { radius: 1.0, role: Pipe, make: Smooth }) 9 8",
                "Butt 0 1",
                "Butt 0 12",
                "Butt 1 3",
                "Butt 11 9",
                "Mitre 2 1",
                "Tee(Tee { length: 0.1, role: Duct, make: Straight, turned: false }) 4 6",
                "Transition(Transition { length: 0.3, role: Duct, offset: None }) 7 5",
            ]
        );
    }

    #[test]
    fn a_frame_of_beams_and_columns_answers_the_network_query_as_a_duct_run_does() {
        let (m, ids) = mixed_run();
        let joined = m.network(ids[0]);
        // the column, its beams, and the connections between them; the duct that touches the
        // column is of another kind and is no part of it
        for i in [0, 1, 2, 3] {
            assert!(joined.contains(&ids[i]), "element {i}");
        }
        assert!(!joined.contains(&ids[12]) && !joined.contains(&ids[4]));
        assert_eq!(m.network(ids[3]), joined);
        let connections = joined.iter().filter(|id| m.get(**id).is_some_and(|e| matches!(e.shape, Shape::Connection(_)))).count();
        assert_eq!(connections, 3, "the column's butt, the beam's butt and the mitre");
        // the duct run is one network by itself, a pipe never joins it
        let ducts = m.network(ids[4]);
        assert!([5, 6, 7].iter().all(|i| ducts.contains(&ids[*i])) && !ducts.contains(&ids[8]) && !ducts.contains(&ids[10]));
        // a beam on its own is its own network
        let mut alone = Model::new(TileGrid::default());
        let b = add(&mut alone, beam(DVec3::ZERO, DVec3::new(3.0, 0.0, 0.0)));
        assert_eq!(alone.network(b), vec![b]);
    }

    #[test]
    fn one_steel_node_keeps_both_end_plates_and_moves_the_beam_ends() {
        let mut m = Model::new(TileGrid::default());
        let p = DVec3::Z * 2.5;
        let main = add(&mut m, Shape::Linear(LinearDef { start:DVec3::ZERO, end:DVec3::Z*5., profile: ProfileDef::Rectangle {width:0.35,height:0.35},roll:0.,role:Default::default() }));
        let a = add(&mut m, beam(p,p+DVec3::X*4.));
        let b = add(&mut m, beam(p-DVec3::X*4.,p));
        m.update_joins("Join",None);
        let id=m.connect_node(&[main,a,b],ConnectionKind::EndPlate(join::EndPlate::default()),"Node").unwrap();
        let count=m.evaluate(id).unwrap().len();
        assert!(count>=4);
        assert_eq!(m.connections_of(b).count(),1);
        m.edit_connected(vec![],&[(id,DVec3::Z*0.25)]).unwrap();
        assert_eq!(m.member(a).unwrap().start.z,2.75);
        assert_eq!(m.member(b).unwrap().end.z,2.75);
        assert_eq!(m.member(b).unwrap().start.z,2.5);
        assert_eq!(m.evaluate(id).unwrap().len(),count);
        let mut col=m.member(main).unwrap();
        col.start+=DVec3::X;col.end+=DVec3::X;
        let moved=m.get(main).unwrap().reshaped(&m.grid,Shape::Linear(col));
        m.edit_connected(vec![moved],&[]).unwrap();
        assert_eq!(m.member(a).unwrap().start.x,1.);
        assert_eq!(m.member(b).unwrap().end.x,1.);
        assert_eq!(m.connections_of(main).next().unwrap().id,id);
    }

    #[test]
    fn a_split_main_and_two_branches_share_one_node_across_save_and_move() {
        let mut m=Model::new(TileGrid::default());
        let z=DVec3::Z*3.;
        let runs=[-DVec3::X,DVec3::X,DVec3::Y,-DVec3::Y].map(|v|add(&mut m,duct(z,z+v*5.)));
        m.update_joins("Fitting",None);
        let kind=ConnectionKind::Tee(join::Tee::of(crate::LinearRole::Duct));
        let id=m.connect_node(&runs,kind,"Cross").unwrap();
        assert_eq!(m.network(id).len(),5);
        assert_eq!(m.evaluate(id).unwrap().len(),2);
        let mut m:Model=serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        m.edit_connected(vec![],&[(id,DVec3::X)]).unwrap();
        m.update_joins("Fitting",Some(&runs));
        for r in runs {
            assert_eq!(m.member(r).unwrap().start,z+DVec3::X);
            assert_eq!(m.connections_of(r).count(),1);
        }
        m.edit_connected(vec![],&[(id,DVec3::Y*0.52)]).unwrap();
        assert_eq!(m.member(runs[0]).unwrap().end.y,0.52);
        assert_eq!(m.member(runs[1]).unwrap().end.y,0.52);
        assert_eq!(m.evaluate(id).unwrap().len(),2);
        let before=m.clone();
        assert!(m.edit_connected(vec![],&[(id,DVec3::X*4.)]).is_err());
        assert_eq!(m,before);
        let wrong=add(&mut m,pipe(z+DVec3::X,z+DVec3::X+DVec3::Z));
        let before=m.clone();
        assert!(m.connect_node(&[runs[0],runs[1],wrong],kind,"Mixed").is_err());
        assert_eq!(m,before);
    }

    #[test]
    fn a_flat_oval_duct_turns_and_goes_over_into_a_round_and_a_rectangular_one() {
        let of = |shape: bim_library::ProfileShape| ProfileDef::Catalogue { designation: String::new(), shape };
        let run = |a: DVec3, b: DVec3, profile: ProfileDef| Shape::Linear(LinearDef { start: a, end: b, profile, roll: 0.0, role: crate::element::LinearRole::Duct });
        let oval = || of(bim_library::ProfileShape::flat_oval(0.4, 0.2, 0.001));
        let mut m = Model::new(TileGrid::default());
        let first = add(&mut m, run(DVec3::ZERO, DVec3::X * 4.0, oval()));
        // the section it has: a rectangle of the width less the height, and a circle
        let sheet = |w: f64, h: f64| (w - h) * h + std::f64::consts::PI * h * h / 4.0;
        let volume = m.evaluate(first).unwrap()[0].solid.volume();
        assert!((volume / 4.0 - (sheet(0.4, 0.2) - sheet(0.398, 0.198))).abs() < 2e-5, "{volume}");
        add(&mut m, run(DVec3::X * 4.0, DVec3::new(4.0, 4.0, 0.0), oval()));
        add(&mut m, run(DVec3::new(4.0, 4.0, 0.0), DVec3::new(4.0, 8.0, 0.0), of(bim_library::ProfileShape::Chs { d: 0.315, t: 0.001 })));
        add(&mut m, run(-DVec3::X * 4.0, DVec3::ZERO, of(bim_library::ProfileShape::Rhs { h: 0.2, b: 0.4, t: 0.001, r_out: 0.0, r_in: 0.0 })));
        add(&mut m, run(DVec3::X * 2.0, DVec3::new(2.0, -3.0, 0.0), oval()));
        let (added, _) = m.update_joins("Fitting", None);
        let kinds: Vec<&str> = added.iter().map(|id| match &m.get(*id).unwrap().shape { Shape::Connection(c) => c.kind.meeting().unwrap().id(), other => panic!("{other:?}") }).collect();
        assert_eq!(kinds.iter().filter(|k| **k == "bend").count(), 1, "{kinds:?}");
        assert_eq!(kinds.iter().filter(|k| **k == "transition").count(), 2, "{kinds:?}");
        assert_eq!(kinds.iter().filter(|k| **k == "tee").count(), 1, "{kinds:?}");
        for id in &added {
            assert!(m.evaluate(*id).unwrap().iter().all(|p| p.solid.check().is_ok() && p.solid.volume() > 0.0), "{id:?}");
        }
    }

    #[test]
    fn two_branches_on_either_side_of_a_run_get_one_cross_that_is_a_tee_without_one_of_them() {
        let mut m = Model::new(TileGrid::default());
        let main = add(&mut m, duct(-DVec3::X * 5.0, DVec3::X * 5.0));
        let a = add(&mut m, duct(DVec3::ZERO, DVec3::Y * 3.0));
        let (first, _) = m.update_joins("Fitting", Some(&[a]));
        let b = add(&mut m, duct(DVec3::ZERO, -DVec3::Y * 3.0));
        let (second, gone) = m.update_joins("Fitting", Some(&[b]));
        // the tee that was there takes the second branch too
        assert_eq!((&first, gone.len()), (&second, 0));
        let members = |m: &Model, id: ElementId| match &m.get(id).unwrap().shape { Shape::Connection(c) => c.members().collect::<Vec<_>>(), other => panic!("{other:?}") };
        assert_eq!(members(&m, first[0]), [main, a, b]);
        assert_eq!(m.connections_of(main).count(), 1);
        assert_eq!(m.evaluate(first[0]).unwrap().len(), 2, "a collar on each side");
        // all at once gives the same
        let mut once = Model::new(TileGrid::default());
        let runs = [duct(-DVec3::X * 5.0, DVec3::X * 5.0), duct(DVec3::ZERO, DVec3::Y * 3.0), duct(DVec3::ZERO, -DVec3::Y * 3.0)].map(|run| add(&mut once, run));
        let (added, _) = once.update_joins("Fitting", None);
        assert_eq!((added.len(), members(&once, added[0]).len()), (1, 3));
        // two beams on either side of a girder are each joined to it, also the last one
        let mut beams = Model::new(TileGrid::default());
        let of = |start: DVec3, end: DVec3| Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.2, height: 0.3 }, roll: 0.0, role: Default::default() });
        let girder = add(&mut beams, of(-DVec3::X * 5.0, DVec3::X * 5.0));
        for way in [DVec3::Y, -DVec3::Y] {
            let beam = add(&mut beams, of(DVec3::ZERO, way * 3.0));
            assert_eq!(beams.update_joins("Joint", Some(&[beam])).0.len(), 1);
        }
        assert_eq!(beams.connections_of(girder).count(), 2);
        // one branch deleted: a tee of the two that are left
        once.remove(runs[1]);
        assert_eq!(members(&once, added[0]), [runs[0], runs[2]]);
        // one branch moved along: the two have a tee each
        let grid = m.grid;
        m.insert(m.get(b).unwrap().reshaped(&grid, duct(DVec3::X * 2.0, DVec3::new(2.0, -3.0, 0.0))));
        let (added, gone) = m.update_joins("Fitting", Some(&[b]));
        assert_eq!((added.len(), gone.len()), (1, 0));
        assert_eq!((members(&m, first[0]), members(&m, added[0])), (vec![main, a], vec![main, b]));
        // the run itself deleted: nothing holds the branches together
        m.remove(main);
        assert!(m.iter().all(|e| !matches!(e.shape, Shape::Connection(_))));
    }

    #[test]
    fn a_branch_slide_takes_the_other_branches_at_the_same_station() {
        let mut m=Model::new(TileGrid::default());
        let main=add(&mut m,pipe(-DVec3::X*5.,DVec3::X*5.));
        let a=add(&mut m,pipe(DVec3::ZERO,DVec3::Y*3.));
        let b=add(&mut m,pipe(DVec3::ZERO,-DVec3::Y*3.));
        let id=m.connect_node(&[main,a,b],ConnectionKind::Tee(join::Tee::of(crate::LinearRole::Pipe)),"Node").unwrap();
        let moved=m.get(a).unwrap().reshaped(&m.grid,pipe(DVec3::X,DVec3::X+DVec3::Y*3.));
        m.edit_connected(vec![moved],&[]).unwrap();
        assert_eq!(m.member(main).unwrap().start,-DVec3::X*5.);
        assert_eq!(m.member(b).unwrap().start,DVec3::X);
        assert_eq!(m.member(b).unwrap().end,-DVec3::Y*3.);
        assert!(m.movable_node(id).unwrap().distance(DVec3::X)<1e-8);
    }
}
