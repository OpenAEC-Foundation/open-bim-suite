//! What elements are found by: lists of ids under a key, and the elements by where they lie in
//! plan. Both are in pieces that copies share, so a copy of a model has them at once, and an edit
//! costs the pieces it changes.

use super::{is_block, outer_radius, JOIN_TOLERANCE};
use crate::element::{Element, ElementId, PlanarDef, PlanarForm, PointDef, Shape};
use crate::tile::TileGrid;
use glam::DVec2;
use std::collections::HashMap;
use std::sync::Arc;

/// How many pieces the lists are in.
const PIECES: usize = 256;

/// What a list of ids is found by. Those near each other are in one piece where they can be: what
/// is changed together lies together.
pub(super) trait Key: std::hash::Hash + Eq + Clone + std::fmt::Debug {
    fn piece(&self) -> usize;
}

impl Key for ElementId {
    fn piece(&self) -> usize {
        (self.0 >> 4) as usize % PIECES
    }
}

/// (The hash of a name.)
impl Key for u64 {
    fn piece(&self) -> usize {
        *self as usize % PIECES
    }
}

/// (A cell in plan.)
impl Key for (i64, i64) {
    fn piece(&self) -> usize {
        (self.0 >> 2).wrapping_mul(37).wrapping_add(self.1 >> 2).rem_euclid(PIECES as i64) as usize
    }
}

type Piece<K> = HashMap<K, Vec<ElementId>>;

/// Lists of ids, each in id order, by what they are found by. A list with nothing in it is none.
#[derive(Debug, Clone)]
pub(super) struct Lists<K>(Vec<Option<Arc<Piece<K>>>>);

impl<K> Default for Lists<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// (The pieces are made when the first list comes in.)
impl<K: Key> PartialEq for Lists<K> {
    fn eq(&self, other: &Self) -> bool {
        let of = |lists: &Self, at: usize| lists.0.get(at).cloned().flatten();
        (0..PIECES).all(|at| of(self, at) == of(other, at))
    }
}

impl<K: Key> Lists<K> {
    /// The ids under `key`, in id order.
    pub(super) fn get(&self, key: &K) -> &[ElementId] {
        self.0.get(key.piece()).and_then(|piece| piece.as_ref()?.get(key)).map_or(&[][..], |ids| &ids[..])
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &K> {
        self.0.iter().flatten().flat_map(|piece| piece.keys())
    }

    /// Puts `id` under `key`, or takes it from there.
    pub(super) fn note(&mut self, key: K, id: ElementId, there: bool) {
        let at = key.piece();
        if there {
            if self.0.is_empty() {
                self.0.resize_with(PIECES, || None);
            }
            put_in(Arc::make_mut(self.0[at].get_or_insert_with(Arc::default)).entry(key).or_default(), id);
            return;
        }
        let Some(slot) = self.0.get_mut(at) else { return };
        let Some(piece) = slot.as_mut().filter(|piece| piece.get(&key).is_some_and(|ids| ids.binary_search(&id).is_ok())) else { return };
        let piece = Arc::make_mut(piece);
        let Some(ids) = piece.get_mut(&key) else { return };
        take_from(ids, id);
        if ids.is_empty() {
            piece.remove(&key);
        }
        if piece.is_empty() {
            *slot = None;
        }
    }
}

/// Puts `id` in its place in a list in id order.
pub(super) fn put_in(ids: &mut Vec<ElementId>, id: ElementId) {
    if let Err(at) = ids.binary_search(&id) {
        ids.insert(at, id);
    }
}

/// Takes `id` out of a list in id order.
pub(super) fn take_from(ids: &mut Vec<ElementId>, id: ElementId) {
    if let Ok(at) = ids.binary_search(&id) {
        ids.remove(at);
    }
}

/// The size of the cells elements are found by (metres), how many cells one may lie in, and how
/// many are looked at for a box.
const CELL: f64 = 4.0;
const MOST_CELLS: i64 = 1024;
const MOST_ASKED: i64 = 16_384;

/// The elements of one kind by the cells of a square grid, in the project's own coordinates,
/// their boxes in plan lie in.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Places {
    cells: Lists<(i64, i64)>,
    /// Those too large for the grid: looked at wherever is looked.
    large: Arc<Vec<ElementId>>,
}

/// The cells a box lies in; `None` for more than `most`.
fn cells(lo: DVec2, hi: DVec2, most: i64) -> Option<impl Iterator<Item = (i64, i64)>> {
    let cell = |v: f64| (v / CELL).floor() as i64;
    let (x0, x1, y0, y1) = (cell(lo.x), cell(hi.x), cell(lo.y), cell(hi.y));
    let count = x1.saturating_sub(x0).saturating_add(1).saturating_mul(y1.saturating_sub(y0).saturating_add(1));
    (lo.is_finite() && hi.is_finite() && count <= most).then(|| (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y))))
}

impl Places {
    pub(super) fn note(&mut self, id: ElementId, (lo, hi): (DVec2, DVec2), there: bool) {
        match cells(lo, hi, MOST_CELLS) {
            Some(cells) => cells.for_each(|cell| self.cells.note(cell, id, there)),
            None if there => put_in(Arc::make_mut(&mut self.large), id),
            None => take_from(Arc::make_mut(&mut self.large), id),
        }
    }

    /// Those whose box may reach into the box from `lo` to `hi`, in id order: every one that does
    /// is among them. `None` for a box over so many cells that going through all is as well.
    pub(super) fn within(&self, lo: DVec2, hi: DVec2) -> Option<Vec<ElementId>> {
        let mut ids: Vec<ElementId> = self.large.to_vec();
        for cell in cells(lo, hi, MOST_ASKED)? {
            ids.extend(self.cells.get(&cell));
        }
        ids.sort_unstable();
        ids.dedup();
        Some(ids)
    }
}

/// The kinds of elements that are looked for by where they lie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Wall,
    /// A floor, a roof or a ceiling of one piece.
    Slab,
    /// A building system: a framed or a curtain wall, a laid floor, a plane of a roof.
    System,
    /// A door, a window or an opening element.
    Opening,
    /// A linear element.
    Line,
    /// An appliance or a part with connectors.
    Port,
}

pub(super) const KINDS: usize = 6;

type Placed = (Kind, DVec2, DVec2);

/// The box in plan `e` is found by, in the project's own coordinates, and as what: a little larger
/// than it is, so what touches it reaches into its box. `None` for what is not found by its place.
pub(super) fn placed(grid: &TileGrid, e: &Element) -> Option<Placed> {
    let around = |points: &mut dyn Iterator<Item = DVec2>| points.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(q), hi.max(q)));
    let (kind, (lo, hi), by) = match &e.shape {
        // (what is not there is joined to nothing)
        _ if e.is_boundary() => return None,
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => (Kind::Wall, e.arc().map_or((start.min(*end), start.max(*end)), |arc| around(&mut arc.points(0.0).into_iter())), p.total_thickness().abs() / 2.0),
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, bulges, .. }, .. }) => (Kind::Slab, around(&mut crate::element::bowed(outline, bulges).into_iter()), 0.0),
        Shape::System(s) => {
            // (the outline of a standing one is in its own face)
            let across = s.lies().then(|| (s.end - s.start).normalize_or_zero().perp() * s.height);
            let corners = across.into_iter().flat_map(|by| [s.start + by, s.end + by]);
            let outline = across.map_or(&[][..], |_| &s.outline[..]);
            (Kind::System, around(&mut [s.start, s.end].into_iter().chain(corners).chain(outline.iter().copied())), s.member.max_element().max(s.panel).max(0.0))
        }
        Shape::Point(p @ PointDef { opening: Some(_), .. }) => {
            let draft = e.void_form().map_or(0.0, |f| f.draft.max(0.0));
            (Kind::Opening, (p.at.truncate(), p.at.truncate()), p.size.x.abs().max(p.size.y.abs()) / 2.0 + draft)
        }
        Shape::Point(_) => {
            let ports = e.connectors();
            if ports.is_empty() {
                return None;
            }
            (Kind::Port, around(&mut ports.iter().map(|c| c.at.truncate())), 0.0)
        }
        Shape::Linear(l) => {
            // (what runs into a block is held against it at half its height: see `update_joins`)
            let high = if is_block(l) { (l.end - l.start).length() / 2.0 } else { 0.0 };
            (Kind::Line, (l.start.min(l.end).truncate(), l.start.max(l.end).truncate()), outer_radius(l) + high)
        }
        _ => return None,
    };
    let origin = grid.origin(e.tile).truncate();
    let by = by + 4.0 * JOIN_TOLERANCE;
    Some((kind, lo + origin - by, hi + origin + by))
}

/// The box in plan a hole with a fire stop is found by, whichever way it goes, in the project's
/// own coordinates; `None` for what has none.
pub(super) fn stopped(grid: &TileGrid, e: &Element) -> Option<(DVec2, DVec2)> {
    let (Some(_), Shape::Point(p)) = (&e.fire_stop, &e.shape) else { return None };
    let (at, half) = ((p.at + grid.origin(e.tile)).truncate(), DVec2::splat(p.size.max_element().max(0.0)));
    Some((at - half, at + half))
}

/// What a name is found by.
pub(super) fn name_key(name: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut hasher);
    hasher.finish()
}
