//! Scene snapshots share geometry. Mutating a layer detaches that layer and
//! invalidates only its derived spatial data.
use super::{Bounds, Layer};
use std::ops::{Index, IndexMut};
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone, Default)]
pub struct Layers(pub(super) Vec<SharedLayer>);

#[derive(Debug, Clone)]
pub(super) struct SharedLayer {
    pub data: Arc<Layer>,
    bounds: Arc<OnceLock<Bounds>>,
}

impl From<Layer> for SharedLayer {
    fn from(layer: Layer) -> Self {
        Self {
            data: Arc::new(layer),
            bounds: Default::default(),
        }
    }
}
impl SharedLayer {
    pub(super) fn bounds(&self) -> Bounds {
        *self.bounds.get_or_init(|| {
            let mut b = Bounds::empty();
            for p in self.data.positions.chunks_exact(3) {
                if p.iter().all(|v| v.is_finite()) {
                    b.extend([p[0], p[1], p[2]]);
                }
            }
            b
        })
    }
}

/// A layer made ready for a scene once: every element has vertices of its own and a layer too large
/// for a buffer is split. A copy shares it, so a scene that takes it over again after a change
/// elsewhere holds the very same geometry, and what was derived from it stays.
#[derive(Debug, Clone, Default)]
pub struct Ready(pub(super) Vec<SharedLayer>);

impl Ready {
    /// The layers it is in the scene.
    pub fn layers(&self) -> impl Iterator<Item = &Layer> {
        self.0.iter().map(|l| l.data.as_ref())
    }
    /// Whether `other` holds the same geometry, not a copy of it.
    pub fn same(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| Arc::ptr_eq(&a.data, &b.data))
    }
}

impl Layers {
    pub fn push(&mut self, layer: Layer) {
        self.0.push(layer.into());
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<&Layer> {
        self.0.get(index).map(|l| l.data.as_ref())
    }
    pub fn get_mut(&mut self, i: usize) -> Option<&mut Layer> {
        (i < self.len()).then(|| &mut self[i])
    }
    pub fn first(&self) -> Option<&Layer> {
        self.get(0)
    }
    pub fn last(&self) -> Option<&Layer> {
        self.0.last().map(|l| l.data.as_ref())
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Layer> + DoubleEndedIterator {
        self.into_iter()
    }
    pub fn iter_mut(&mut self) -> impl ExactSizeIterator<Item = &mut Layer> + DoubleEndedIterator {
        self.0.iter_mut().map(|layer| {
            layer.bounds = Default::default();
            Arc::make_mut(&mut layer.data)
        })
    }

    pub fn edit_slice<R>(&mut self, edit: impl FnOnce(&mut [Layer]) -> R) -> R {
        let mut data: Vec<_> = std::mem::take(&mut self.0).into_iter().map(|l| Arc::unwrap_or_clone(l.data)).collect();
        let result = edit(&mut data);
        *self = data.into();
        result
    }
    /// The box around each layer, worked out once and kept with it.
    pub fn bounds(&self) -> impl Iterator<Item = Bounds> + '_ {
        self.0.iter().map(SharedLayer::bounds)
    }
    /// The layers as they are held: what is derived from one holds as long as it is the same.
    pub fn shared(&self) -> impl Iterator<Item = &Arc<Layer>> {
        self.0.iter().map(|l| &l.data)
    }
    pub fn shared_with(&self, index: usize, other: &Self) -> bool {
        self.0
            .get(index)
            .zip(other.0.get(index))
            .is_some_and(|(a, b)| Arc::ptr_eq(&a.data, &b.data))
    }
}
impl From<Vec<Layer>> for Layers {
    fn from(layers: Vec<Layer>) -> Self {
        Self(layers.into_iter().map(Into::into).collect())
    }
}
impl Index<usize> for Layers {
    type Output = Layer;
    fn index(&self, i: usize) -> &Self::Output {
        &self.0[i].data
    }
}
impl IndexMut<usize> for Layers {
    fn index_mut(&mut self, i: usize) -> &mut Self::Output {
        let l = &mut self.0[i];
        l.bounds = Default::default();
        Arc::make_mut(&mut l.data)
    }
}
impl<'a> IntoIterator for &'a Layers {
    type Item = &'a Layer;
    type IntoIter = LayerIter<'a>;
    fn into_iter(self) -> Self::IntoIter {
        LayerIter(self.0.iter())
    }
}
pub struct LayerIter<'a>(std::slice::Iter<'a, SharedLayer>);
impl<'a> Iterator for LayerIter<'a> {
    type Item = &'a Layer;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|l| l.data.as_ref())
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}
impl ExactSizeIterator for LayerIter<'_> {}
impl DoubleEndedIterator for LayerIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(|l| l.data.as_ref())
    }
}

#[derive(Default, Debug, Clone)]
pub(super) struct Placed {
    name: String,
    offset: Option<glam::DVec3>,
    rotation: Option<((f64, f64), glam::DVec3)>,
    layers: Vec<(std::sync::Weak<Layer>, SharedLayer)>,
}

impl Placed {
    pub(super) fn set(
        &mut self,
        name: &str,
        offset: Option<glam::DVec3>,
        rotation: Option<((f64, f64), glam::DVec3)>,
        count: usize,
    ) {
        if self.name != name || self.offset != offset || self.rotation != rotation {
            self.layers.clear();
            self.name = name.to_owned();
            self.offset = offset;
            self.rotation = rotation;
        }
        self.layers.truncate(count);
    }
    /// Layer `i` as it was placed last, when `raw` and the ids of its elements are still the same.
    pub(super) fn kept(&self, i: usize, raw: &SharedLayer, remap: &crate::scene::units::FastHashMap<u64, u64>) -> Option<SharedLayer> {
        if let Some((weak, shown)) = self.layers.get(i) {
            // Even a shared source can move to a new element-id range.
            if weak.ptr_eq(&Arc::downgrade(&raw.data))
                && raw
                    .data
                    .elements
                    .iter()
                    .chain(&raw.data.line_elements)
                    .zip(shown.data.elements.iter().chain(&shown.data.line_elements))
                    .all(|(a, b)| remap[&a.0] == b.0)
            {
                return Some(shown.clone());
            }
        }
        None
    }
    /// The layers as they are placed now, each with the one it was made from.
    pub(super) fn keep(&mut self, raw: &[SharedLayer], placed: &[SharedLayer]) {
        self.layers = raw.iter().zip(placed).map(|(raw, placed)| (Arc::downgrade(&raw.data), placed.clone())).collect();
    }
}
