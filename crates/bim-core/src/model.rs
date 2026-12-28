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
use std::collections::{BTreeMap, BTreeSet};

mod connectors;
mod couplings;
#[cfg(test)]
pub(crate) mod counted;
mod following;
mod held;
mod insulation;
mod laid;
mod nodes;
mod places;
mod ports;
mod store;
pub(crate) use places::Kind;
use places::{Lists, Places};
pub use insulation::Insulation;
pub use laid::Laid;
pub(crate) use ports::meeting;
pub use ports::{ServicePort, ServicePorts};

/// A door or window stands in a wall when its foot lies within the wall and this far beside it (metres).
pub(crate) const STANDS_IN: f64 = 0.01;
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
    elements: store::Elements,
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
/// a model of twenty thousand walls is not read twenty thousand times over. It is held in pieces
/// a copy of the model shares (see [`places`]), so a copy has it too.
#[derive(Debug, Default, Clone, PartialEq)]
struct Index {
    /// The connections each element is a member of, in id order.
    joints: Lists<ElementId>,
    /// The members connections have and the model has not.
    lost: std::collections::BTreeSet<ElementId>,
    /// How many connections there are.
    connections: usize,
    /// The cast-in items each element holds, in id order.
    cast_ins: Lists<ElementId>,
    /// What names an element otherwise: the walls under it or on it, what is on a circuit of it,
    /// the piles in it, the opening made for it; in id order.
    named_by: Lists<ElementId>,
    /// The elements by what their name is found by (see [`Model::has_name`]).
    names: Lists<u64>,
    /// The opening elements, in id order.
    voids: std::sync::Arc<Vec<ElementId>>,
    /// The elements by where they lie, for every [`Kind`].
    places: [Places; places::KINDS],
    /// The holes with a fire stop, by where they lie.
    stops: Places,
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

/// (A copy of the model keeps its own.)
impl Clone for KeptJoins {
    fn clone(&self) -> Self {
        Self::default()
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

impl Index {
    /// Puts `e` in, or takes it out: what it costs is what `e` itself is found by, however many
    /// elements there are.
    fn note(&mut self, grid: &TileGrid, e: &Element, there: bool) {
        self.volumes = Default::default();
        self.names.note(places::name_key(&e.name), e.id, there);
        if let Some(c) = &e.cast_in {
            self.cast_ins.note(c.host, e.id, there);
        }
        for named in names_of(e) {
            self.named_by.note(named, e.id, there);
        }
        if let Shape::Connection(c) = &e.shape {
            self.connections = if there { self.connections + 1 } else { self.connections - 1 };
            for m in c.members() {
                self.joints.note(m, e.id, there);
            }
        }
        if e.void_form().is_some() {
            let voids = std::sync::Arc::make_mut(&mut self.voids);
            if there { places::put_in(voids, e.id) } else { places::take_from(voids, e.id) }
        }
        if let Some((kind, lo, hi)) = places::placed(grid, e) {
            self.places[kind as usize].note(e.id, (lo, hi), there);
        }
        if let Some(place) = places::stopped(grid, e) {
            self.stops.note(e.id, place, there);
        }
    }

    /// Whether `id` is a member connections have and the model lacks, now that `there` says it is
    /// in the model or not.
    fn note_lost(&mut self, id: ElementId, there: bool) {
        if there || self.joints.get(&id).is_empty() {
            self.lost.remove(&id);
        } else {
            self.lost.insert(id);
        }
    }
}

/// The elements `e` names other than as a member of a connection or as what it is cast into.
fn names_of(e: &Element) -> impl Iterator<Item = ElementId> {
    [
        e.under,
        e.on,
        e.electric.as_ref().and_then(|x| x.on).map(|(board, _)| board),
        e.pile_data().and_then(|p| p.zone).map(|link| link.zone),
        e.void.and_then(|v| v.around),
    ]
    .into_iter()
    .flatten()
}

/// The members of `e`, when it is a connection.
fn members_of(e: &Element) -> impl Iterator<Item = ElementId> + '_ {
    let c = match &e.shape {
        Shape::Connection(c) => Some(c),
        _ => None,
    };
    c.into_iter().flat_map(|c| c.members())
}

/// The index of a model's elements, made when first asked for. It is no part of what the model
/// is: two models are the same whatever they have found. A copy has what was found already.
#[derive(Debug, Default, Clone)]
struct Kept(std::sync::OnceLock<Index>);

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
            _ if element.is_boundary() => None,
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
        Self { grid, elements: Default::default(), next: 1, grids: Vec::new(), groups: Vec::new(), numberings: Vec::new(), systems: Vec::new(), index: Kept::default() }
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
        (from..).map(named).find(|name| !self.has_name(name)).unwrap_or_else(|| named(from))
    }

    /// Whether an element has this name.
    pub fn has_name(&self, name: &str) -> bool {
        self.index().names.get(&places::name_key(name)).iter().any(|id| self.get(*id).is_some_and(|e| e.name == name))
    }

    /// The elements in id order.
    pub fn iter(&self) -> impl Iterator<Item = &Element> {
        self.elements.values().map(|e| &**e)
    }

    /// What differs between this model and `before`: every element that is another, was added or
    /// was taken out, as it is now and as it was, in id order. What the two share since one was
    /// copied from the other is not looked at.
    pub fn differing<'a>(&'a self, before: &'a Model) -> Vec<(Option<&'a Element>, Option<&'a Element>)> {
        self.elements.differing(&before.elements)
    }

    /// The elements of `kind` that may reach into the box from `lo` to `hi` in plan (in the
    /// project's own coordinates), in id order: every one that does is among them.
    pub(crate) fn near(&self, kind: Kind, lo: DVec2, hi: DVec2) -> Vec<&Element> {
        match self.index().places[kind as usize].within(lo, hi) {
            Some(ids) => ids.into_iter().filter_map(|id| self.get(id)).collect(),
            None => self.iter().filter(|e| places::placed(&self.grid, e).is_some_and(|(of, ..)| of == kind)).collect(),
        }
    }

    /// The holes with a fire stop that reach into the box from `lo` to `hi` in plan (in the
    /// project's own coordinates), in id order.
    pub(crate) fn stopped_near(&self, lo: DVec2, hi: DVec2) -> Vec<ElementId> {
        let reaches = |e: &Element| places::stopped(&self.grid, e).is_some_and(|(a, b)| b.cmpge(lo).all() && a.cmple(hi).all());
        match self.index().stops.within(lo, hi) {
            Some(ids) => ids.into_iter().filter(|id| self.get(*id).is_some_and(reaches)).collect(),
            None => self.iter().filter(|e| reaches(e)).map(|e| e.id).collect(),
        }
    }

    /// Those of `kind` that may reach within `by` of `e` in plan (`e` itself among them, when it
    /// is one); none near what is not found by its place.
    pub(crate) fn near_element(&self, kind: Kind, e: &Element, by: f64) -> Vec<&Element> {
        self.place_of(e).map_or_else(Vec::new, |(lo, hi)| self.near(kind, lo - by, hi + by))
    }

    /// The box in plan `e` is found by, in the project's own coordinates (see [`places::placed`]).
    pub(crate) fn place_of(&self, e: &Element) -> Option<(DVec2, DVec2)> {
        places::placed(&self.grid, e).map(|(_, lo, hi)| (lo, hi))
    }

    /// Those of `kind` that may lie at `at` (in the project's own coordinates).
    fn near_point(&self, kind: Kind, at: DVec3, by: f64) -> Vec<&Element> {
        self.near(kind, at.truncate() - by, at.truncate() + by)
    }

    /// The elements that name `id` other than as a member or as what they are cast into, in id
    /// order: the walls under it or on it, what is on a circuit of it, the piles in it, the
    /// opening made for it.
    pub(crate) fn naming(&self, id: ElementId) -> impl Iterator<Item = &Element> {
        self.index().named_by.get(&id).iter().filter_map(|id| self.get(*id))
    }

    /// The opening elements, in id order.
    pub(crate) fn voids(&self) -> std::sync::Arc<Vec<ElementId>> {
        self.index().voids.clone()
    }

    fn index(&self) -> &Index {
        self.index.0.get_or_init(|| {
            let mut index = Index::default();
            for e in self.iter() {
                index.note(&self.grid, e, true);
            }
            let lost: Vec<ElementId> = index.joints.keys().copied().filter(|id| !self.elements.contains_key(id)).collect();
            index.lost.extend(lost);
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
            let new = &self.elements[&id];
            index.note(&self.grid, new, true);
            index.note_lost(id, true);
            for m in members_of(new).chain(old.iter().flat_map(|old| members_of(old))) {
                index.note_lost(m, self.elements.contains_key(&m));
            }
        }
    }

    /// Takes element `id` out.
    fn take_out(&mut self, id: ElementId) -> Option<Element> {
        let old = self.elements.remove(&id)?;
        if let Some(index) = self.index.0.get_mut() {
            index.note(&self.grid, &old, false);
            for m in std::iter::once(id).chain(members_of(&old)) {
                index.note_lost(m, self.elements.contains_key(&m));
            }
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
        self.index().cast_ins.get(&host).to_vec()
    }

    /// The connections element `id` is a member of, in id order.
    pub fn connections_of(&self, id: ElementId) -> impl Iterator<Item = &Element> {
        self.index().joints.get(&id).iter().filter_map(|c| self.get(*c))
    }

    /// The joints wall `id` makes with other walls, as they are made: at its start and end per
    /// height band, and where walls cross it, each with its finish (a mitre, a bevelled sharp
    /// corner, running through, stopping at a face, cut, or left unjoined). Empty for an element
    /// that is no wall or meets none.
    pub fn wall_joints(&self, id: ElementId) -> Vec<crate::joins::WallJoint> {
        self.get(id).and_then(|e| crate::joins::wall_join(self, e)).map(|j| j.joints).unwrap_or_default()
    }

    /// The walls that may reach into the box from `lo` to `hi` in plan (in the project's own
    /// coordinates), in id order: every wall whose footprint reaches into it is among them.
    pub(crate) fn walls_in(&self, lo: DVec2, hi: DVec2) -> Vec<&Element> {
        self.near(Kind::Wall, lo, hi)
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
        let near = |q: DVec3| join::to_segment(q, p.start, p.end);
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
                let run = self.near_point(Kind::Line, c.at, TOUCH).into_iter().find(|r| {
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
        ends.retain(|pt| {
            let port = |other: &Element| {
                let origin = self.grid.origin(other.tile);
                other.id != id && other.connectors().iter().any(|port| LinearKind::of_service(port.role) == Some(kind) && serves(run.service, port.service.or(other.service)) && pt.distance(port.at + origin) < TOUCH)
            };
            let line = |other: &Element| {
                other.id != id && other.linear_kind() == Some(kind) && serves(run.service, other.service) && self.member(other.id).is_ok_and(|next| join::to_segment(*pt, next.start, next.end) < TOUCH)
            };
            !self.near_point(Kind::Line, *pt, TOUCH).into_iter().any(line) && !self.near_point(Kind::Port, *pt, TOUCH).into_iter().any(port)
        });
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
        let found = self.links(counts, anchor.is_none_or(LinearKind::is_service)).connected(id);
        let is_run = self.kind_of(id).is_some_and(counts);
        if found.len() < 2 && !is_run { Vec::new() } else { found }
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
        let of_change: Option<BTreeSet<ElementId>> = changed.map(|ids| ids.iter().copied().collect());
        let looked_at: Vec<&Element> = match &of_change {
            None => self.iter().collect(),
            Some(ids) => {
                // (and the caps of the runs whose end something changed may meet now)
                let met = |id: &ElementId| -> Vec<ElementId> {
                    let Some(e) = self.get(*id) else { return Vec::new() };
                    self.near_element(Kind::Line, e, TOUCH).into_iter().map(|run| run.id).chain(members_of(e)).collect()
                };
                let around: BTreeSet<ElementId> = ids.iter().chain(&self.index().lost).copied().chain(ids.iter().flat_map(met)).collect();
                let joints: BTreeSet<ElementId> = around.into_iter().flat_map(|id| self.index().joints.get(&id)).copied().collect();
                joints.into_iter().filter_map(|id| self.get(id)).collect()
            }
        };
        let touched = |c: &ConnectionDef| of_change.as_ref().is_none_or(|ids| c.members().any(|m| ids.contains(&m) || !self.elements.contains_key(&m)));
        let broken: Vec<ElementId> = looked_at
            .into_iter()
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
                        || matches!(c.kind, ConnectionKind::Transition(_)) && matches!(self.join(c), Err(Refusal::NotInLine))
                        // (nor a coupling, of runs that got other sizes or have no room for it)
                        || matches!(c.kind, ConnectionKind::Coupling(_)) && self.join(c).is_err()).then_some(e.id)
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
        // the ends joined already (found for an element when it comes up)
        let mut taken: std::collections::HashSet<(ElementId, MemberEnd)> = Default::default();
        let mut found: std::collections::HashSet<ElementId> = Default::default();
        // an end is joined to a changed element only: what none of them comes near is passed over
        let linear: Vec<ElementId> = match &of_change {
            None => self.iter().filter(|e| matches!(e.shape, Shape::Linear(_))).map(|e| e.id).collect(),
            Some(ids) => {
                let near = |id: &ElementId| self.get(*id).filter(|e| matches!(e.shape, Shape::Linear(_))).map(|e| self.near_element(Kind::Line, e, JOIN_TOLERANCE)).unwrap_or_default();
                let near: BTreeSet<ElementId> = ids.iter().flat_map(near).map(|e| e.id).collect();
                near.into_iter().collect()
            }
        };
        let mut added = Vec::new();
        for id in &linear {
            let Ok(me) = self.member(*id) else { continue };
            let me = &me;
            let own = of_change.as_ref().is_none_or(|ids| ids.contains(id));
            for (end, at) in [(MemberEnd::Start, me.start), (MemberEnd::End, me.end)] {
                let comes_near = |e: &Element| of_change.as_ref().is_some_and(|ids| ids.contains(&e.id)) && self.member(e.id).is_ok_and(|def| join::to_segment(at, def.start, def.end) <= outer_radius(&def) + JOIN_TOLERANCE);
                if !own && !self.near_point(Kind::Line, at, JOIN_TOLERANCE).into_iter().any(comes_near) {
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
                let Some((other, other_end, def)) = self.partner(*id, at, me) else {
                    // a smaller or larger run that goes on from here with one side flush
                    let next = self.flush_partner(*id, end, me).filter(|(other, other_end)| !taken.contains(&(*other, *other_end)) && changed.is_none_or(|c| c.contains(id) || c.contains(other)));
                    let Some(((other, other_end), role)) = next.zip(self.kind_of(*id).map(LinearKind::service_role)) else { continue };
                    let number = self.index().connections + 1;
                    let kind = ConnectionKind::Transition(join::Transition::beside(role, join::Offset::Straight));
                    let of = |id: ElementId| self.get(id);
                    let (level, service) = (of(*id).and_then(|e| e.level.clone()), of(*id).and_then(|e| e.service).or_else(|| of(other).and_then(|e| e.service)));
                    let mut joint = Element::in_project(&self.grid, format!("{name} {number}"), level, Shape::Connection(ConnectionDef::new(kind, other, *id)));
                    joint.service = service;
                    if let Ok(joint) = self.add(joint) {
                        added.push(joint);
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
                let number = self.index().connections + 1;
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
                    taken.insert((*id, end));
                    if let Some(e) = other_end {
                        taken.insert((other, e));
                    }
                }
            }
        }
        // the beams that run into a block or over it: their concrete stops at its sides, their
        // bars run on through it
        let blocks_and_beams: BTreeSet<(ElementId, ElementId)> = linear
            .iter()
            .filter(|id| of_change.as_ref().is_none_or(|ids| ids.contains(id)))
            .flat_map(|id| {
                let block = self.member(*id).is_ok_and(|l| is_block(&l));
                let near = self.get(*id).map(|e| self.near_element(Kind::Line, e, JOIN_TOLERANCE)).unwrap_or_default();
                near.into_iter().filter(|o| o.id != *id).flat_map(move |o| {
                    let other = matches!(&o.shape, Shape::Linear(l) if is_block(l)).then_some((o.id, *id));
                    block.then_some((*id, o.id)).into_iter().chain(other)
                }).collect::<Vec<_>>()
            })
            .collect();
        for (block, beam) in &blocks_and_beams {
            let (Some(cap), Some(l)) = (self.member(*block).ok(), self.member(*beam).ok()) else { continue };
            let middle = (cap.start + cap.end) / 2.0;
            let reach = outer_radius(&cap) + (cap.end - cap.start).length() / 2.0;
            let run = l.end - l.start;
            if run.z.abs() > run.truncate().length()
                || self.joined_already(*block, *beam)
                || join::to_segment(middle, l.start, l.end) > reach + outer_radius(&l)
                || !is_full(&l)
                || self.get(*beam).is_none_or(|e| e.service.is_some())
            {
                continue;
            }
            let number = self.index().connections + 1;
            let level = self.get(*beam).and_then(|e| e.level.clone());
            let joint = Element::in_project(&self.grid, format!("{name} {number}"), level, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, *block, *beam)));
            if let Ok(joint) = self.add(joint) {
                added.push(joint);
            }
        }
        (added, broken)
    }

    /// Whether a connection has both `a` and `b` among its members.
    fn joined_already(&self, a: ElementId, b: ElementId) -> bool {
        self.connections_of(a).any(|e| members_of(e).any(|m| m == b))
    }

    /// The run of a building service that goes on where `id` ends, beside its line and of another
    /// size, so that one side of the two is flush: what an eccentric reducer joins.
    fn flush_partner(&self, id: ElementId, end: MemberEnd, me: &LinearDef) -> Option<(ElementId, MemberEnd)> {
        let kind = self.kind_of(id).filter(|k| k.is_service())?;
        let service = self.get(id)?.service;
        let at = if end == MemberEnd::Start { me.start } else { me.end };
        let way = (me.end - me.start).try_normalize()?;
        // how far a run reaches to a side of its line
        let reach = |def: &LinearDef, side: DVec3| -> Option<f64> {
            let (axes, _) = crate::element::linear_axes(def).ok()?;
            Some(def.profile.profile().ok()?.support(DVec2::new(side.dot(axes.x), side.dot(axes.y))))
        };
        // (the two lines lie no further apart than the two reach together)
        self.near_point(Kind::Line, at, outer_radius(me) + JOIN_TOLERANCE).into_iter().filter(|o| o.id != id && !self.joined_already(id, o.id)).find_map(|o| {
            let (def, o) = (&self.member(o.id).ok()?, &o.id);
            if def.profile == me.profile || self.kind_of(*o) != Some(kind) || !serves(service, self.get(*o)?.service) {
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
    fn partner(&self, id: ElementId, at: glam::DVec3, me: &LinearDef) -> Option<(ElementId, Option<MemberEnd>, LinearDef)> {
        // two runs of different services are never joined
        let service = |id: ElementId| self.get(id).and_then(|e| e.service);
        let mine = service(id);
        let my_kind = self.kind_of(id)?;
        let apart = |o: ElementId| {
            !serves(mine, service(o)) || self.kind_of(o).is_none_or(|kind| {
                my_kind.is_service() && kind.is_service() && !my_kind.runs_with(kind)
            })
        };
        let others = self.near_point(Kind::Line, at, JOIN_TOLERANCE).into_iter().filter(|o| o.id != id && !apart(o.id) && !self.joined_already(id, o.id));
        let way = (me.end - me.start).normalize_or_zero();
        let (mut side, mut on) = (None, None);
        for o in others {
            let Ok(def) = self.member(o.id) else { continue };
            let (o, def) = (&o.id, &def);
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
            let d = join::to_segment(at, def.start, def.end);
            if d <= outer_radius(def) + JOIN_TOLERANCE {
                // A bounding circle is too generous for measured beams. Only
                // attach to a real face or an intersecting centre line.
                if self.elements[&id].source.is_some() && self.elements[o].source.is_some() && d > JOIN_TOLERANCE {
                    let into = if at == me.start { me.end - at } else { me.start - at };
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
        #[cfg(test)]
        counted::evaluate();
        Ok(self.tilted(element, self.evaluate_upright(element)?))
    }

    /// System `id` as a drawing at LOD 200 shows it: one band, as deep as its layers reach
    /// together, with what is cut out of the system cut out of it. Refused for another element.
    pub fn band(&self, id: ElementId) -> Result<Vec<Part>, Refusal> {
        let element = self.get(id).ok_or(Refusal::Missing)?;
        let Shape::System(s) = &element.shape else { return Err(Refusal::Missing) };
        let (solid, openings) = crate::system::band(self, element, s, &self.openings_of(id))?;
        let whole = vec![Part { class: element.class(), tile: element.tile, solid, material: None }];
        let parts = if openings.is_empty() { whole } else { take_out(&whole, &openings)? };
        Ok(self.tilted(element, self.cut_and_joined(element, self.between_slabs(element, parts))))
    }

    /// The `parts` of `element` tilted, when it is.
    fn tilted(&self, element: &Element, mut parts: Vec<Part>) -> Vec<Part> {
        // the plates and bolts of a connection go with the element it is made to
        let tilt = match &element.shape {
            Shape::Connection(c) => self.elements.get(&c.primary).and_then(|e| e.tilt),
            _ => element.tilt,
        };
        if let Some(tilt) = tilt {
            let origin = self.grid.origin(element.tile);
            parts.iter_mut().for_each(|p| p.solid = tilt.solid(&p.solid, origin));
        }
        parts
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
            let mut parts = self.parts_of_join(element, &result.parts);
            parts.extend(self.insulation_parts(element));
            return Ok(parts);
        }
        Ok(self.cut_and_joined(element, self.body(element)?))
    }

    /// The body `parts` of `element` with all that others cut out of it, and with what is laid in
    /// it and round it: its bars, its insulation, its fire stops.
    fn cut_and_joined(&self, element: &Element, mut parts: Vec<Part>) -> Vec<Part> {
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
                } else if crate::line_join::has_piece(c) && crate::joins::both_walls(self, c) {
                    // (walls make their corner in plan, and room for a post on it here)
                    if let Ok(rest) = crate::line_join::piece(self, c, element.tile).and_then(|post| take_out(&parts, &[post])) {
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
        parts.extend(self.insulation_parts(element));
        parts.extend(self.stop_parts(element));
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
        parts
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
        if !(target.shape.is_wall() || matches!(target.shape, Shape::System(_))) {
            return Vec::new();
        }
        self.near_element(Kind::Opening, target, STANDS_IN).into_iter().filter_map(|e| Some((e.id, self.stands_in(target, e)?))).collect()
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
        let Shape::Point(p @ PointDef { opening: Some(_), .. }) = &e.shape else { return None };
        // (in one along an arc: as in the straight one that runs there as it does)
        let (start, along, length) = match target.arc() {
            Some(arc) => {
                let (far, _) = arc.along((p.at + self.grid.offset(e.tile, target.tile)).truncate())?;
                let (start, along) = arc.line_at(far);
                (start, along, arc.length())
            }
            None => (start, (end - start).try_normalize()?, start.distance(end)),
        };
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
        for e in self.near_element(Kind::Slab, wall, 0.1) {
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
        Ok(self.between_slabs(element, self.body_with_openings(element)?))
    }

    /// The `parts` of `element`, those of a wall or a system ending at the slabs it was attached to.
    fn between_slabs(&self, element: &Element, mut parts: Vec<Part>) -> Vec<Part> {
        if !matches!(&element.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) | Shape::System(_)) {
            return parts;
        }
        // a wall under a roof or a floor: up to its underside; one on a floor or a roof: from its top
        for (slab, below) in [(element.under, false), (element.on, true)] {
            if let Some(slab) = slab.filter(|id| *id != element.id).and_then(|id| self.get(id)).filter(|s| crate::tilt::same(s.tilt.as_ref(), element.tilt.as_ref())) {
                parts = self.capped(parts, element, slab, below);
            }
        }
        parts
    }

    /// The slabs and the systems that may lie over or under `wall`, in id order.
    fn lying_near(&self, wall: &Element) -> Vec<&Element> {
        let mut near = self.near_element(Kind::Slab, wall, 0.0);
        near.extend(self.near_element(Kind::System, wall, 0.0));
        near.sort_by_key(|e| e.id);
        near
    }

    /// The roof or floor a wall can reach up to: of the slabs whose outline holds the middle of the
    /// wall in plan and whose underside lies above its foot there, the lowest; with the height the
    /// wall needs to reach that underside all along. None for what is not a wall.
    pub fn slab_above(&self, wall: &Element) -> Option<(ElementId, f64)> {
        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) = &wall.shape else { return None };
        let middle = wall.arc().map_or((*start + *end) / 2.0, |arc| arc.at(arc.length() / 2.0).0);
        let z_at = |point: DVec3, normal: DVec3, q: DVec2| point.z - (normal.x * (q.x - point.x) + normal.y * (q.y - point.y)) / normal.z;
        self.lying_near(wall)
            .into_iter()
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
        let middle = wall.arc().map_or((*start + *end) / 2.0, |arc| arc.at(arc.length() / 2.0).0);
        let z_at = |point: DVec3, normal: DVec3, q: DVec2| point.z - (normal.x * (q.x - point.x) + normal.y * (q.y - point.y)) / normal.z;
        self.lying_near(wall)
            .into_iter()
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
        if matches!(&above.shape, Shape::System(s) if !s.slopes()) {
            return None;
        }
        lying_face(above, self.grid.offset(above.tile, target.tile), under)
    }

    /// How high it is free above `at` (both in the project's own coordinates): the underside of
    /// the lowest floor, roof or ceiling, of one piece or a system, that lies over it more than
    /// `from` higher. None where nothing does; a hole in a slab is nothing over it.
    pub fn free_over(&self, at: DVec3, from: f64) -> Option<f64> {
        self.lying_at(at, true).into_iter().map(|(_, z, _)| z).filter(|z| *z > at.z + from).min_by(f64::total_cmp)
    }

    /// The floors, roofs and ceilings, of one piece or a system, that lie over or under the point
    /// `at` in plan (the project's own coordinates): each with how high its underside is there
    /// (else its top) and the normal of that face, upwards. One with a hole there is not among them.
    pub fn lying_at(&self, at: DVec3, underside: bool) -> Vec<(ElementId, f64, DVec3)> {
        let plan = at.truncate();
        let lies = |ring: &[DVec2]| crate::predicates::point_in_ring(plan, ring) != crate::predicates::Inside::Outside;
        let face = |e: &Element| {
            let open = matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Slab { holes, .. }, .. }) if holes.iter().any(|h| lies(&h.iter().map(|q| *q + self.grid.origin(e.tile).truncate()).collect::<Vec<_>>())));
            if e.tilt.is_some() || e.zone.is_some() || open || matches!(&e.shape, Shape::System(s) if !s.lies()) {
                return None;
            }
            let (point, normal, outline) = lying_face(e, self.grid.origin(e.tile), underside)?;
            if normal.z.abs() < 1e-6 || !lies(&outline) {
                return None;
            }
            let z = point.z - (normal.x * (at.x - point.x) + normal.y * (at.y - point.y)) / normal.z;
            Some((e.id, z, if normal.z < 0.0 { -normal } else { normal }))
        };
        [Kind::Slab, Kind::System].into_iter().flat_map(|kind| self.near_point(kind, at, 0.0)).filter_map(face).collect()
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
        if let (Some(arc), Shape::Planar(p)) = (element.arc(), &element.shape) {
            return self.bowed_body(element, p, &arc, &hosted);
        }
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

    /// The body of wall `element` along `arc`, with its own openings and those `hosted` in it. An
    /// opening that takes nothing of it is passed over.
    fn bowed_body(&self, element: &Element, p: &PlanarDef, arc: &crate::bowed::Arc, hosted: &[(ElementId, Opening)]) -> Result<Vec<Part>, Refusal> {
        let PlanarForm::Wall { base, .. } = p.form else { return Err(Refusal::NoBody) };
        let class = element.class();
        let mut parts: Vec<Part> = crate::bowed::layers(p, arc)?.into_iter().map(|(material, solid)| Part { class, tile: element.tile, solid, material }).collect();
        let shaped = |id: ElementId| self.get(id).and_then(Element::void_form).filter(|f| f.draft > 0.0 || f.round).and_then(|_| self.void_solid(id, element, 0.05));
        let own = p.openings.iter().map(|o| (None, o));
        for (id, o) in own.chain(hosted.iter().map(|(id, o)| (Some(*id), o))) {
            let Some(tool) = id.and_then(shaped).or_else(|| crate::bowed::opening(arc, base, p.total_thickness(), o).ok()) else { continue };
            if let Ok(rest) = take_out(&parts, &[tool]) {
                parts = rest;
            }
        }
        Ok(parts)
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
                if let Some(solid) = self.laid_body(element, l) {
                    return Ok(vec![part(solid)]);
                }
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
    /// the one with the lower id). A framed system (a timber frame wall, a floor of panels) and a wall
    /// or a slab: square, the system stopping at it. Refused when either is none of these, or they do
    /// not meet.
    pub fn line_join_default(&self, a: ElementId, b: ElementId) -> Result<ConnectionDef, Refusal> {
        let planar = |id: ElementId| match self.get(id).map(|e| &e.shape) {
            Some(Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. })) => Ok((1, p.total_thickness())),
            Some(Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { .. }, .. })) => Ok((0, p.total_thickness())),
            Some(Shape::System(_)) => Ok((2, 0.0)),
            Some(_) => Err(Refusal::WallJoin),
            None => Err(Refusal::Missing),
        };
        let ((sort_a, ta), (sort_b, tb)) = (planar(a)?, planar(b)?);
        if (sort_a, sort_b) == (2, 2) {
            return Err(Refusal::WallJoin);
        }
        let a_first = match (sort_a, sort_b) {
            _ if sort_a != sort_b => sort_a < sort_b,
            _ if (ta - tb).abs() > crate::LINEAR_TOLERANCE => ta > tb,
            _ => a < b,
        };
        let (primary, secondary) = if a_first { (a, b) } else { (b, a) };
        let kind = if (sort_a, sort_b) == (1, 1) { ConnectionKind::Mitre } else { ConnectionKind::Butt };
        let c = ConnectionDef::new(kind, primary, secondary);
        self.check_connection(&c)?;
        Ok(c)
    }

    /// The line joins the walls, slabs and framed systems `ids` have yet to get: with each other
    /// one they stand into and are not joined to, as [`Model::line_join_default`] makes it. Two
    /// walls are left out: they make their corner by themselves.
    pub fn line_joins_wanted(&self, ids: &[ElementId]) -> Vec<ConnectionDef> {
        crate::line_join::wanted(self, ids)
    }

    /// The line join of the walls and slabs `ids`: of two as [`Model::line_join_default`] says; of
    /// more with a slab among them one square join, the slabs before the walls and these before the
    /// framed systems, of each the thicker first (of equally thick, the lower id); of walls alone a mitre to their centre.
    pub fn line_join_of(&self, ids: &[ElementId]) -> Result<ConnectionDef, Refusal> {
        if let [a, b] = ids {
            return self.line_join_default(*a, *b);
        }
        let mut order = Vec::with_capacity(ids.len());
        for id in ids {
            match &self.get(*id).ok_or(Refusal::Missing)?.shape {
                Shape::Planar(p) if !matches!(p.form, PlanarForm::Stair { .. }) => order.push((u8::from(matches!(p.form, PlanarForm::Wall { .. })), p.total_thickness(), *id)),
                Shape::System(_) => order.push((2, 0.0, *id)),
                _ => return Err(Refusal::WallJoin),
            }
        }
        let walls = order.iter().all(|o| o.0 == 1);
        order.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
        let members: Vec<ElementId> = order.iter().map(|o| o.2).collect();
        let c = ConnectionDef::of(if walls { ConnectionKind::Mitre } else { ConnectionKind::Butt }, &members).ok_or(Refusal::TwoMembers)?;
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
        if !c.others.is_empty() && (c.kind == ConnectionKind::Cut || (!crate::joins::both_walls(self, c) && !crate::line_join::applies(self, c) && self.kind_of(c.primary).is_none())) {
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
            ConnectionKind::Butt | ConnectionKind::ButtToProfile | ConnectionKind::Mitre | ConnectionKind::EndPlate(_) | ConnectionKind::FinPlate(_) | ConnectionKind::Bend(_) | ConnectionKind::Tee(_) | ConnectionKind::Transition(_) | ConnectionKind::Coupling(_) | ConnectionKind::Splice(_) | ConnectionKind::BasePlate(_) | ConnectionKind::Gusset(_) | ConnectionKind::Steps | ConnectionKind::Apart => self.join(c).map(|_| ()),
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
        if !crate::predicates::even_odd(outline, at) || (foot.z - top).abs() > 0.1 {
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
        // a hose needs no bend, and what is not laid yet has no fittings (see `Laid`)
        if c.kind.is_fitting() && !self.laid_for(c) {
            return Err(Refusal::NotLinear);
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
        if !c.others.is_empty() && (c.kind == ConnectionKind::Cut || (!crate::joins::both_walls(self, c) && !crate::line_join::applies(self, c) && self.kind_of(c.primary).is_none())) {
            return Err(Refusal::TwoMembers);
        }
        if c.kind == ConnectionKind::Cut {
            return Ok((Vec::new(), JoinResult::default()));
        }
        // two walls: the connection says how their joint is made (see `crate::joins`)
        if crate::joins::both_walls(self, c) {
            crate::joins::connection(self, c)?;
            let parts = crate::joins::filling(self, c).into_iter().chain(crate::line_join::piece_part(self, c)).collect();
            return Ok((Vec::new(), JoinResult { parts, ..JoinResult::default() }));
        }
        // a wall and a slab, or two slabs: their evaluation takes the join (see `crate::line_join`)
        if crate::line_join::applies(self, c) {
            crate::line_join::connection(self, c)?;
            return Ok((Vec::new(), JoinResult { parts: crate::line_join::filling(self, c), ..JoinResult::default() }));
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
            // (its steps say what is made, see `crate::steps`)
            ConnectionKind::Butt | ConnectionKind::Steps => JoinKind::Butt,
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
            ConnectionKind::Coupling(c) => JoinKind::Coupling(c),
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
        let made = if c.kind == ConnectionKind::Steps { crate::steps::make(&c.steps, &members[0], &members[1])? } else { join::cuts(kind, &members)? };
        Ok((vec![c.primary, c.secondary], made))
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
pub(crate) fn overlaps(a: &Solid, b: &Solid) -> bool {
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
/// walls that run through it taken out. A layer of which nothing is left (that of a short wall
/// between two corners) goes; refused where nothing at all is.
fn joined_parts(p: &crate::element::PlanarDef, rings: &[Vec<DVec2>], join: &crate::joins::WallJoin) -> Result<Vec<(Option<String>, Solid)>, Refusal> {
    let prism = if join.bands.is_empty() { None } else { Some(join.prism()?) };
    let slots: Vec<Solid> = join.slots.iter().map(|s| s.solid()).collect::<Result<_, _>>()?;
    let cut = |solid: Solid| {
        let mut solid = match &prism {
            Some(prism) => boolean(&solid, prism, BooleanOp::Intersection)?,
            None => solid,
        };
        for slot in &slots {
            solid = boolean(&solid, slot, BooleanOp::Difference)?;
        }
        Ok(solid)
    };
    let mut parts = Vec::new();
    for (k, (material, solid)) in profiled_parts(p, rings, join.extend)?.into_iter().enumerate() {
        let mut solid = match cut(solid) {
            Ok(solid) => solid,
            Err(Refusal::Empty) => continue,
            Err(refused) => return Err(refused),
        };
        // what of it goes on into the wall it stops at
        for (_, tongue) in join.tongues.iter().filter(|(layer, _)| *layer == k) {
            solid = boolean(&solid, &tongue.solid()?, BooleanOp::Union)?;
        }
        // the layer that goes round the end, and the others that stop before it
        let mut left = Some(solid);
        for (layer, room) in &join.wraps {
            let Some(solid) = left.take() else { break };
            let round = room.solid()?;
            left = if *layer == k {
                Some(boolean(&solid, &round, BooleanOp::Union)?)
            } else {
                match boolean(&solid, &round, BooleanOp::Difference) {
                    Err(Refusal::Empty) => None,
                    cut => Some(cut?),
                }
            };
        }
        let Some(solid) = left else { continue };
        parts.push((material, solid));
    }
    if parts.is_empty() { Err(Refusal::Empty) } else { Ok(parts) }
}

#[cfg(test)]
mod large_tests;
#[cfg(test)]
mod tests;

/// The underside (or, not `under`, the top) of what lies: a slab, or a system that is laid. A point
/// on it, its normal (upwards) and its outline in plan, moved by `offset`.
fn lying_face(above: &Element, offset: DVec3, under: bool) -> Option<(DVec3, DVec3, Vec<DVec2>)> {
    let deep = |thickness: f64| if under { thickness } else { 0.0 };
    // a plane of a roof made as a system
    if let Shape::System(s) = &above.shape {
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
