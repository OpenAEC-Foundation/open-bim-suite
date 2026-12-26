//! The elements of a model by id, in pieces that copies of the model share: a copy costs a
//! pointer for a piece, and putting another element in costs its own piece. What two models share
//! is the same without a look inside, so finding what differs between them goes by what differs.

use super::held::Held;
use crate::element::{Element, ElementId};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How many ids a piece holds, as a power of two: ids are given out one after another, so what is
/// made together lies together.
const PIECE: u32 = 8;

/// The elements of one stretch of ids, in id order.
type Piece = Vec<(ElementId, Held)>;

#[derive(Debug, Clone, Default)]
pub(super) struct Elements {
    pieces: BTreeMap<u64, Arc<Piece>>,
    len: usize,
}

fn piece_of(id: ElementId) -> u64 {
    id.0 >> PIECE
}

fn place_in(piece: &Piece, id: ElementId) -> Result<usize, usize> {
    piece.binary_search_by_key(&id, |(of, _)| *of)
}

impl Elements {
    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(super) fn get(&self, id: &ElementId) -> Option<&Held> {
        #[cfg(test)]
        super::counted::look(1);
        let piece = self.pieces.get(&piece_of(*id))?;
        place_in(piece, *id).ok().map(|at| &piece[at].1)
    }

    pub(super) fn contains_key(&self, id: &ElementId) -> bool {
        self.get(id).is_some()
    }

    /// Puts an element in under `id`; what was there.
    pub(super) fn insert(&mut self, id: ElementId, element: Held) -> Option<Held> {
        let piece = Arc::make_mut(self.pieces.entry(piece_of(id)).or_default());
        match place_in(piece, id) {
            Ok(at) => Some(std::mem::replace(&mut piece[at].1, element)),
            Err(at) => {
                piece.insert(at, (id, element));
                self.len += 1;
                None
            }
        }
    }

    pub(super) fn remove(&mut self, id: &ElementId) -> Option<Held> {
        let piece = self.pieces.get_mut(&piece_of(*id))?;
        let at = place_in(piece, *id).ok()?;
        let (_, gone) = Arc::make_mut(piece).remove(at);
        if piece.is_empty() {
            self.pieces.remove(&piece_of(*id));
        }
        self.len -= 1;
        Some(gone)
    }

    /// The elements in id order.
    pub(super) fn values(&self) -> impl Iterator<Item = &Held> {
        let all = self.pieces.values().flat_map(|piece| piece.iter()).map(|(_, held)| held);
        #[cfg(test)]
        let all = all.inspect(|_| super::counted::look(1));
        all
    }

    /// What differs between these and `before`, in id order: each element that is another, was put
    /// in or was taken out, as it is here and as it was. A piece the two share is passed over.
    pub(super) fn differing<'a>(&'a self, before: &'a Self) -> Vec<(Option<&'a Element>, Option<&'a Element>)> {
        let mut out = Vec::new();
        let keys: std::collections::BTreeSet<u64> = self
            .pieces
            .iter()
            .filter(|(key, piece)| before.pieces.get(key).is_none_or(|was| !Arc::ptr_eq(piece, was)))
            .map(|(key, _)| *key)
            .chain(before.pieces.keys().copied().filter(|key| !self.pieces.contains_key(key)))
            .collect();
        for key in keys {
            let of = |all: &'a Self| all.pieces.get(&key).map_or(&[][..], |piece| &piece[..]);
            let (mut now, mut was) = (of(self).iter().peekable(), of(before).iter().peekable());
            loop {
                let next = match (now.peek(), was.peek()) {
                    (None, None) => break,
                    (Some((a, _)), Some((b, _))) if a == b => (now.next(), was.next()),
                    (Some((a, _)), Some((b, _))) if a > b => (None, was.next()),
                    (Some(_), _) => (now.next(), None),
                    (None, Some(_)) => (None, was.next()),
                };
                let (a, b) = (next.0.map(|(_, e)| e), next.1.map(|(_, e)| e));
                if a != b {
                    out.push((a.map(|e| &**e), b.map(|e| &**e)));
                }
            }
        }
        out
    }
}

impl std::ops::Index<&ElementId> for Elements {
    type Output = Held;

    fn index(&self, id: &ElementId) -> &Held {
        self.get(id).expect("an element of the model")
    }
}

impl PartialEq for Elements {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.pieces.len() == other.pieces.len() && self.pieces.iter().zip(&other.pieces).all(|((a, x), (b, y))| a == b && (Arc::ptr_eq(x, y) || x == y))
    }
}

/// (Stored as a map from the id to the element, as it always was.)
impl Serialize for Elements {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.pieces.values().flat_map(|piece| piece.iter()).map(|(id, e)| (id, e)))
    }
}

impl<'de> Deserialize<'de> for Elements {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut all = Self::default();
        for (id, element) in BTreeMap::<ElementId, Held>::deserialize(d)? {
            all.insert(id, element);
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{LinearDef, Shape};
    use crate::{ProfileDef, TileGrid};
    use glam::DVec3;

    fn held(id: u64, long: f64) -> Held {
        let shape = Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::X * long, profile: ProfileDef::Rectangle { width: 0.1, height: 0.1 }, roll: 0.0, role: Default::default() });
        Held::new(Element { id: ElementId(id), ..Element::in_project(&TileGrid::default(), "e", None, shape) })
    }

    #[test]
    fn the_pieces_say_what_a_map_says_whatever_is_put_in_and_taken_out() {
        let (mut pieces, mut map) = (Elements::default(), BTreeMap::new());
        let mut at = 7_u64;
        for step in 0..4000 {
            at = at.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let id = ElementId((at >> 33) % 1500);
            if step % 3 == 2 {
                assert_eq!(pieces.remove(&id), map.remove(&id));
            } else {
                let e = held(id.0, 1.0 + f64::from(step));
                assert_eq!(pieces.insert(id, e.clone()), map.insert(id, e));
            }
            assert_eq!((pieces.len(), pieces.is_empty(), pieces.contains_key(&id)), (map.len(), map.is_empty(), map.contains_key(&id)));
        }
        assert!(pieces.values().eq(map.values()) && map.len() > 300);
        // a file has them as it had the map
        let text = serde_json::to_string(&pieces).unwrap();
        assert_eq!(text, serde_json::to_string(&map).unwrap());
        assert_eq!(serde_json::from_str::<Elements>(&text).unwrap(), pieces);
        let ids: Vec<ElementId> = map.keys().copied().collect();
        ids.iter().for_each(|id| assert!(pieces.remove(id).is_some()));
        assert_eq!(pieces, Elements::default());
    }

    #[test]
    fn what_differs_is_what_was_changed_put_in_or_taken_out() {
        let mut before = Elements::default();
        for id in 0..2000 {
            before.insert(ElementId(id), held(id, 1.0));
        }
        let mut now = before.clone();
        assert!(now == before && now.differing(&before).is_empty());
        now.insert(ElementId(5), held(5, 2.0));
        // (put back as it was: no difference)
        now.insert(ElementId(900), held(900, 1.0));
        now.remove(&ElementId(901));
        now.insert(ElementId(9000), held(9000, 1.0));
        let of = |pairs: Vec<(Option<&Element>, Option<&Element>)>| pairs.into_iter().map(|(a, b)| (a.map(|e| e.id.0), b.map(|e| e.id.0))).collect::<Vec<_>>();
        assert_eq!(of(now.differing(&before)), [(Some(5), Some(5)), (None, Some(901)), (Some(9000), None)]);
        assert_eq!(of(before.differing(&now)), [(Some(5), Some(5)), (Some(901), None), (None, Some(9000))]);
        assert!(now != before);
        // the pieces nothing was done in are held once
        let shared = now.pieces.iter().filter(|(key, piece)| before.pieces.get(key).is_some_and(|was| Arc::ptr_eq(piece, was))).count();
        assert_eq!((shared, before.pieces.len()), (6, 8));
    }
}
