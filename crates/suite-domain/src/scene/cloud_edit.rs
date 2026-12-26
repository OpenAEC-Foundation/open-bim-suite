//! Editing the points of a cloud: points picked in a rectangle on screen or by their class, then
//! deleted, moved or scaled, every step to be taken back and made again.
//!
//! The points are those the 3D view draws (the layers of a cloud with `points` set), not the
//! full source of the file. A step keeps what it needs to be reversed exactly: the points a
//! delete removed, and the positions a move or scale changed before and after.

use super::model::{Layer, Layers};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

/// How many steps can be taken back.
pub const STEPS: usize = 8;

/// Points of a cloud: per layer the indices of its points, ascending.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    layers: BTreeMap<usize, Vec<u32>>,
}

impl Selection {
    /// The points of `layers` for which `screen` gives where they lie on screen (`None`: not to
    /// be picked, behind the eye, hidden or cut away), inside the rectangle between `from` and
    /// `to` (any two opposite corners).
    pub fn in_box<'a>(layers: impl IntoIterator<Item = &'a Layer>, mut screen: impl FnMut(usize, [f32; 3]) -> Option<[f32; 2]>, from: [f32; 2], to: [f32; 2]) -> Self {
        let (low, high) = ([from[0].min(to[0]), from[1].min(to[1])], [from[0].max(to[0]), from[1].max(to[1])]);
        let mut found = Self::default();
        for (l, layer) in layers.into_iter().enumerate().filter(|(_, layer)| layer.points) {
            let hits: Vec<u32> = layer
                .positions
                .chunks_exact(3)
                .enumerate()
                .filter(|(_, p)| screen(l, [p[0], p[1], p[2]]).is_some_and(|s| s[0] >= low[0] && s[0] <= high[0] && s[1] >= low[1] && s[1] <= high[1]))
                .map(|(i, _)| i as u32)
                .collect();
            if !hits.is_empty() {
                found.layers.insert(l, hits);
            }
        }
        found
    }

    /// Every point of the layers named `class` (and its parts: "Ground (part 2/3)").
    pub fn of_class<'a>(layers: impl IntoIterator<Item = &'a Layer>, class: &str) -> Self {
        Self::of_layers(layers, |layer| class_of(&layer.name) == class)
    }

    /// Every point of every layer of points.
    pub fn of_cloud<'a>(layers: impl IntoIterator<Item = &'a Layer>) -> Self {
        Self::of_layers(layers, |_| true)
    }

    /// Every point of the layers of points whose place in `layers` lies in `range`: the cloud of one
    /// model of a scene of several.
    pub fn of_range<'a>(layers: impl IntoIterator<Item = &'a Layer>, range: std::ops::Range<usize>) -> Self {
        let layers = layers
            .into_iter()
            .enumerate()
            .filter(|(l, layer)| range.contains(l) && layer.points && !layer.positions.is_empty())
            .map(|(l, layer)| (l, (0..layer.vertex_count() as u32).collect()))
            .collect();
        Self { layers }
    }

    fn of_layers<'a>(layers: impl IntoIterator<Item = &'a Layer>, wanted: impl Fn(&Layer) -> bool) -> Self {
        let layers = layers
            .into_iter()
            .enumerate()
            .filter(|(_, layer)| layer.points && !layer.positions.is_empty() && wanted(layer))
            .map(|(l, layer)| (l, (0..layer.vertex_count() as u32).collect()))
            .collect();
        Self { layers }
    }

    /// What is in either selection.
    pub fn union(&mut self, other: &Selection) {
        for (l, theirs) in &other.layers {
            let mine = self.layers.entry(*l).or_default();
            let mut joined = Vec::with_capacity(mine.len() + theirs.len());
            let (mut a, mut b) = (mine.iter().peekable(), theirs.iter().peekable());
            while let (Some(&&x), Some(&&y)) = (a.peek(), b.peek()) {
                match x.cmp(&y) {
                    std::cmp::Ordering::Less => {
                        joined.push(x);
                        a.next();
                    }
                    std::cmp::Ordering::Greater => {
                        joined.push(y);
                        b.next();
                    }
                    std::cmp::Ordering::Equal => {
                        joined.push(x);
                        a.next();
                        b.next();
                    }
                }
            }
            joined.extend(a.copied());
            joined.extend(b.copied());
            *mine = joined;
        }
    }

    pub fn len(&self) -> usize {
        self.layers.values().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Those of the points that are one too many when each cube of `cell` wide keeps one: the
    /// first in it stays. None for a cube of no size.
    pub fn crowded(&self, layers: &[Layer], cell: f32) -> Self {
        let mut found = Self::default();
        if !(cell.is_finite() && cell > 0.0) {
            return found;
        }
        let mut taken: std::collections::HashSet<[i64; 3]> = Default::default();
        for (l, indices) in &self.layers {
            let Some(layer) = layers.get(*l) else { continue };
            let at = |i: u32| layer.positions.get(3 * i as usize..3 * i as usize + 3);
            let extra: Vec<u32> = indices.iter().copied().filter(|&i| at(i).is_some_and(|p| !taken.insert([p[0], p[1], p[2]].map(|v| (v as f64 / cell as f64).floor() as i64)))).collect();
            if !extra.is_empty() {
                found.layers.insert(*l, extra);
            }
        }
        found
    }

    /// The centre of the box around the points.
    pub fn centre(&self, layers: &[Layer]) -> Option<[f32; 3]> {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        for (l, indices) in &self.layers {
            let Some(layer) = layers.get(*l) else { continue };
            for &i in indices {
                let Some(p) = layer.positions.get(3 * i as usize..3 * i as usize + 3) else { continue };
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
        }
        low[0].is_finite().then(|| [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0))
    }

    /// Colours the picked points `colour` (keeping what they reflected), so they show among the
    /// others. What they were is in the result, to put back with [`Painted::restore`].
    pub fn paint(&self, layers: &mut [Layer], colour: [u8; 3]) -> Painted {
        let mut painted = Painted::default();
        for (l, indices) in &self.layers {
            let Some(layer) = layers.get_mut(*l) else { continue };
            let count = layer.vertex_count();
            let was_plain = layer.colors.is_none();
            let base = [(layer.color[0] * 255.0).round() as u8, (layer.color[1] * 255.0).round() as u8, (layer.color[2] * 255.0).round() as u8, 255];
            let colors = layer.colors.get_or_insert_with(|| vec![base; count]);
            let before = indices.iter().filter_map(|&i| colors.get(i as usize).copied()).collect::<Vec<_>>();
            for &i in indices {
                if let Some(c) = colors.get_mut(i as usize) {
                    *c = [colour[0], colour[1], colour[2], c[3]];
                }
            }
            painted.layers.push((*l, indices.clone(), before, was_plain));
        }
        painted
    }
}

/// The colours points had before they were painted.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Painted {
    layers: Vec<(usize, Vec<u32>, Vec<[u8; 4]>, bool)>,
}

impl Painted {
    /// Puts the colours back. Call it before a step is taken, so the step keeps true colours.
    pub fn restore(self, layers: &mut [Layer]) {
        for (l, indices, before, was_plain) in &self.layers {
            if let Some(layer) = layers.get_mut(*l) {
                unpaint(layer, indices, before, *was_plain);
            }
        }
    }

    /// Puts the colours back in `layers`, a copy that shares its layers with the painted ones: only
    /// the layers that hold painted points become its own.
    pub fn take_off(&self, layers: &mut Layers) {
        for (l, indices, before, was_plain) in &self.layers {
            if let Some(layer) = layers.get_mut(*l) {
                unpaint(layer, indices, before, *was_plain);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
}

fn unpaint(layer: &mut Layer, indices: &[u32], before: &[[u8; 4]], was_plain: bool) {
    if was_plain {
        layer.colors = None;
    } else if let Some(colors) = layer.colors.as_mut() {
        for (&i, c) in indices.iter().zip(before) {
            if let Some(slot) = colors.get_mut(i as usize) {
                *slot = *c;
            }
        }
    }
}

use crate::model::unsplit_layer as class_of;

/// The classes (or scans) of the point layers: the name without a part, and how many points.
pub fn classes<'a>(layers: impl IntoIterator<Item = &'a Layer>) -> Vec<(String, usize)> {
    let mut found: Vec<(String, usize)> = Vec::new();
    for layer in layers.into_iter().filter(|layer| layer.points && !layer.positions.is_empty()) {
        let class = class_of(&layer.name);
        match found.iter_mut().find(|(name, _)| name == class) {
            Some((_, n)) => *n += layer.vertex_count(),
            None => found.push((class.to_string(), layer.vertex_count())),
        }
    }
    found
}

/// What a step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Delete,
    /// Points taken out where they lay close together.
    Thin,
    Move,
    Scale,
    /// A turn and a shift that laid the cloud over another.
    Align,
}

/// Points taken out of a layer, to be put back at their places.
#[derive(Debug, Clone, PartialEq)]
struct Removed {
    layer: usize,
    indices: Vec<u32>,
    positions: Vec<f32>,
    colors: Option<Vec<[u8; 4]>>,
}

/// Positions of points of a layer, before and after a move or a scale.
#[derive(Debug, Clone, PartialEq)]
struct Changed {
    layer: usize,
    indices: Vec<u32>,
    before: Vec<f32>,
    after: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
enum Step {
    Delete(Vec<Removed>),
    Change(Vec<Changed>),
}

impl Step {
    /// Makes the step.
    fn forward(&self, layers: &mut [Layer]) {
        match self {
            Step::Delete(removed) => removed.iter().for_each(|r| with(layers, r.layer, |layer| take_out(layer, r))),
            Step::Change(changed) => changed.iter().for_each(|c| with(layers, c.layer, |layer| write(layer, &c.indices, &c.after))),
        }
    }

    /// Takes the step back.
    fn backward(&self, layers: &mut [Layer]) {
        match self {
            Step::Delete(removed) => removed.iter().for_each(|r| with(layers, r.layer, |layer| put_back(layer, r, &r.positions))),
            Step::Change(changed) => changed.iter().for_each(|c| with(layers, c.layer, |layer| write(layer, &c.indices, &c.before))),
        }
    }
}

/// A step as it was just made or taken back, to do the same to the points of the file they came
/// from and to what marks one of them.
#[derive(Debug, Clone)]
pub struct Made {
    step: Arc<Step>,
    forward: bool,
}

impl Made {
    /// Does the same to `layers`, which are the layers of `range` where they came from. `place`
    /// takes a point as the step has it to where it lies there.
    pub fn repeat(&self, layers: &mut Layers, range: &Range<usize>, place: impl Fn([f32; 3]) -> [f32; 3]) {
        let placed = |positions: &[f32]| -> Vec<f32> { positions.chunks_exact(3).flat_map(|p| place([p[0], p[1], p[2]])).collect() };
        match &*self.step {
            Step::Delete(removed) => {
                for r in removed.iter().filter(|r| range.contains(&r.layer)) {
                    let Some(layer) = layers.get_mut(r.layer - range.start) else { continue };
                    if self.forward {
                        take_out(layer, r);
                    } else {
                        put_back(layer, r, &placed(&r.positions));
                    }
                }
            }
            Step::Change(changed) => {
                for c in changed.iter().filter(|c| range.contains(&c.layer)) {
                    let Some(layer) = layers.get_mut(c.layer - range.start) else { continue };
                    write(layer, &c.indices, &placed(if self.forward { &c.after } else { &c.before }));
                }
            }
        }
    }

    /// Whether it did something to a layer of `range`.
    pub fn touches(&self, range: &Range<usize>) -> bool {
        match &*self.step {
            Step::Delete(removed) => removed.iter().any(|r| range.contains(&r.layer)),
            Step::Change(changed) => changed.iter().any(|c| range.contains(&c.layer)),
        }
    }

    /// Where the point of a layer of `range` that lay at `at` lies now; `None` when the step did
    /// not move it.
    pub fn moved(&self, range: &Range<usize>, at: [f32; 3]) -> Option<[f32; 3]> {
        let Step::Change(changed) = &*self.step else { return None };
        changed.iter().filter(|c| range.contains(&c.layer)).find_map(|c| {
            let (from, to) = if self.forward { (&c.before, &c.after) } else { (&c.after, &c.before) };
            let k = from.chunks_exact(3).position(|p| *p == at)?;
            Some([to[3 * k], to[3 * k + 1], to[3 * k + 2]])
        })
    }
}

fn with(layers: &mut [Layer], layer: usize, act: impl FnOnce(&mut Layer)) {
    if let Some(layer) = layers.get_mut(layer) {
        act(layer);
    }
}

fn take_out(layer: &mut Layer, removed: &Removed) {
    let gone = |i: usize| removed.indices.binary_search(&(i as u32)).is_ok();
    let mut at = 0;
    layer.positions.retain(|_| {
        let keep = !gone(at / 3);
        at += 1;
        keep
    });
    if let Some(colors) = layer.colors.as_mut() {
        let mut at = 0;
        colors.retain(|_| {
            let keep = !gone(at);
            at += 1;
            keep
        });
    }
}

/// Puts the points of `removed` back in their places in the layer, at `at`.
fn put_back(layer: &mut Layer, removed: &Removed, at: &[f32]) {
    let total = layer.vertex_count() + removed.indices.len();
    let mut positions = Vec::with_capacity(3 * total);
    let mut colors = layer.colors.as_ref().map(|_| Vec::with_capacity(total));
    let (mut kept, mut back) = (0usize, 0usize);
    for i in 0..total {
        if removed.indices.get(back) == Some(&(i as u32)) {
            positions.extend_from_slice(&at[3 * back..3 * back + 3]);
            if let (Some(out), Some(old)) = (colors.as_mut(), removed.colors.as_ref()) {
                out.push(old[back]);
            }
            back += 1;
        } else {
            positions.extend_from_slice(&layer.positions[3 * kept..3 * kept + 3]);
            if let (Some(out), Some(now)) = (colors.as_mut(), layer.colors.as_ref()) {
                out.push(now[kept]);
            }
            kept += 1;
        }
    }
    layer.positions = positions;
    layer.colors = colors;
}

fn write(layer: &mut Layer, indices: &[u32], positions: &[f32]) {
    for (&i, p) in indices.iter().zip(positions.chunks_exact(3)) {
        if let Some(slot) = layer.positions.get_mut(3 * i as usize..3 * i as usize + 3) {
            slot.copy_from_slice(p);
        }
    }
}

/// The steps taken on the points of a cloud, and those taken back.
#[derive(Debug, Clone, Default)]
pub struct Edits {
    done: Vec<(Kind, Arc<Step>)>,
    undone: Vec<(Kind, Arc<Step>)>,
    /// Steps that fell off the far end of the list.
    dropped: usize,
    /// What was made and taken back since [`Edits::take_made`] was asked last.
    made: Vec<Made>,
}

impl Edits {
    /// How many steps have been taken, counting from the start: what the view's own undo keeps
    /// to know where the points stood.
    pub fn applied(&self) -> usize {
        self.dropped + self.done.len()
    }

    /// What the last step did, if it can be taken back.
    pub fn last(&self) -> Option<Kind> {
        self.done.last().map(|(k, _)| *k)
    }

    /// Forgets every step: the cloud was opened again.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Lets the steps go because the points they were taken on are no longer there: none can be
    /// taken back or made again. They still count, so that what the view's own undo keeps goes on
    /// meaning the same.
    pub fn let_go(&mut self) {
        self.dropped = self.applied();
        self.done.clear();
        self.undone.clear();
        self.made.clear();
    }

    /// The steps made and taken back since this was asked last, in their order.
    pub fn take_made(&mut self) -> Vec<Made> {
        std::mem::take(&mut self.made)
    }

    fn take(&mut self, kind: Kind, step: Step, layers: &mut [Layer]) {
        step.forward(layers);
        let step = Arc::new(step);
        self.made.push(Made { step: step.clone(), forward: true });
        self.undone.clear();
        self.done.push((kind, step));
        if self.done.len() > STEPS {
            self.done.remove(0);
            self.dropped += 1;
        }
    }

    /// Takes the selected points out. Returns how many went.
    pub fn delete(&mut self, layers: &mut [Layer], selection: &Selection) -> usize {
        self.remove(Kind::Delete, layers, selection)
    }

    /// Leaves one of the selected points in each cube of `cell` wide. Returns how many went.
    pub fn thin(&mut self, layers: &mut [Layer], selection: &Selection, cell: f32) -> usize {
        let extra = selection.crowded(layers, cell);
        self.remove(Kind::Thin, layers, &extra)
    }

    fn remove(&mut self, kind: Kind, layers: &mut [Layer], selection: &Selection) -> usize {
        let removed: Vec<Removed> = selection
            .layers
            .iter()
            .filter_map(|(&l, indices)| {
                let layer = layers.get(l)?;
                let at = |i: u32| layer.positions.get(3 * i as usize..3 * i as usize + 3);
                let indices: Vec<u32> = indices.iter().copied().filter(|&i| at(i).is_some()).collect();
                (!indices.is_empty()).then(|| Removed {
                    layer: l,
                    positions: indices.iter().flat_map(|&i| at(i).unwrap_or(&[0.0; 3]).iter().copied()).collect(),
                    colors: layer.colors.as_ref().map(|c| indices.iter().map(|&i| c.get(i as usize).copied().unwrap_or([255; 4])).collect()),
                    indices,
                })
            })
            .collect();
        let count = removed.iter().map(|r| r.indices.len()).sum();
        if count > 0 {
            self.take(kind, Step::Delete(removed), layers);
        }
        count
    }

    fn change(&mut self, kind: Kind, layers: &mut [Layer], selection: &Selection, to: impl Fn([f32; 3]) -> [f32; 3]) -> usize {
        let changed: Vec<Changed> = selection
            .layers
            .iter()
            .filter_map(|(&l, indices)| {
                let layer = layers.get(l)?;
                let indices: Vec<u32> = indices.iter().copied().filter(|&i| layer.positions.len() >= 3 * i as usize + 3).collect();
                let before: Vec<f32> = indices.iter().flat_map(|&i| layer.positions[3 * i as usize..3 * i as usize + 3].iter().copied()).collect();
                let after: Vec<f32> = before.chunks_exact(3).flat_map(|p| to([p[0], p[1], p[2]])).collect();
                (!indices.is_empty()).then_some(Changed { layer: l, indices, before, after })
            })
            .collect();
        let count = changed.iter().map(|c| c.indices.len()).sum();
        if count > 0 {
            self.take(kind, Step::Change(changed), layers);
        }
        count
    }

    /// Moves the selected points by `by`. Returns how many moved.
    pub fn shift(&mut self, layers: &mut [Layer], selection: &Selection, by: [f32; 3]) -> usize {
        self.change(Kind::Move, layers, selection, |p| [p[0] + by[0], p[1] + by[1], p[2] + by[2]])
    }

    /// Scales the selected points by `factor` about `about`. Returns how many moved.
    pub fn scale(&mut self, layers: &mut [Layer], selection: &Selection, about: [f32; 3], factor: f32) -> usize {
        self.change(Kind::Scale, layers, selection, |p| [0, 1, 2].map(|k| about[k] + (p[k] - about[k]) * factor))
    }

    /// Turns and shifts the selected points by `by`, as one step. Returns how many moved.
    pub fn transform(&mut self, layers: &mut [Layer], selection: &Selection, by: &super::cloud_register::Rigid) -> usize {
        self.change(Kind::Align, layers, selection, |p| by.apply_f32(p))
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Takes the last step back.
    pub fn undo(&mut self, layers: &mut [Layer]) -> bool {
        let Some((kind, step)) = self.done.pop() else { return false };
        step.backward(layers);
        self.made.push(Made { step: step.clone(), forward: false });
        self.undone.push((kind, step));
        true
    }

    /// Makes the step taken back last again.
    pub fn redo(&mut self, layers: &mut [Layer]) -> bool {
        let Some((kind, step)) = self.undone.pop() else { return false };
        step.forward(layers);
        self.made.push(Made { step: step.clone(), forward: true });
        self.done.push((kind, step));
        true
    }

    /// Takes steps back or makes them again until `applied` steps stand. False when that cannot
    /// be reached (a step that fell off the list).
    pub fn goto(&mut self, layers: &mut [Layer], applied: usize) -> bool {
        while self.applied() > applied {
            if self.done.is_empty() || !self.undo(layers) {
                return false;
            }
        }
        while self.applied() < applied {
            if !self.redo(layers) {
                return false;
            }
        }
        self.applied() == applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A layer of points on a line along x: 0, 1, 2, ... with a grey that counts.
    fn line(name: &str, n: usize) -> Layer {
        Layer {
            name: name.into(),
            points: true,
            positions: (0..n).flat_map(|i| [i as f32, 0.0, 0.0]).collect(),
            colors: Some((0..n).map(|i| [i as u8, 0, 0, 255]).collect()),
            ..Layer::default()
        }
    }

    /// The screen of a camera that looks down z: x and y as they are.
    fn flat(_: usize, p: [f32; 3]) -> Option<[f32; 2]> {
        Some([p[0], p[1]])
    }

    fn xs(layer: &Layer) -> Vec<f32> {
        layer.positions.chunks_exact(3).map(|p| p[0]).collect()
    }

    #[test]
    fn a_rectangle_on_screen_picks_the_points_inside_it_whichever_corner_it_starts_at() {
        let layers = [line("Ground", 6), line("Building", 3)];
        let picked = Selection::in_box(&layers, flat, [3.5, 1.0], [0.5, -1.0]);
        assert_eq!(picked.len(), 3 + 2);
        let mut again = Selection::in_box(&layers, flat, [0.5, -1.0], [3.5, 1.0]);
        assert_eq!(picked, again);
        // what the screen leaves out is not picked
        again = Selection::in_box(&layers, |l, p| (l == 0).then_some([p[0], p[1]]), [0.5, -1.0], [3.5, 1.0]);
        assert_eq!(again.len(), 3);
    }

    #[test]
    fn points_are_picked_by_class_with_the_parts_of_the_class() {
        let layers = [line("Ground (part 1/2)", 4), line("Ground (part 2/2)", 2), line("Building", 3), line("Ground floor", 5)];
        assert_eq!(Selection::of_class(&layers, "Ground").len(), 6);
        assert_eq!(Selection::of_class(&layers, "Building").len(), 3);
        assert!(Selection::of_class(&layers, "Water").is_empty());
        assert_eq!(classes(&layers), vec![("Ground".to_string(), 6), ("Building".to_string(), 3), ("Ground floor".to_string(), 5)]);
    }

    #[test]
    fn a_second_pick_joins_the_first_without_doubling_a_point() {
        let layers = [line("A", 6)];
        let mut picked = Selection::in_box(&layers, flat, [-0.5, -1.0], [2.5, 1.0]);
        picked.union(&Selection::in_box(&layers, flat, [1.5, -1.0], [4.5, 1.0]));
        assert_eq!(picked.len(), 5);
    }

    #[test]
    fn delete_takes_the_points_out_and_undo_puts_them_back_in_place() {
        let mut layers = [line("A", 6), line("B", 3)];
        let before = layers.clone();
        let picked = Selection::in_box(&layers, flat, [0.5, -1.0], [3.5, 1.0]);
        let mut edits = Edits::default();
        assert_eq!(edits.delete(&mut layers, &picked), 3 + 2);
        assert_eq!(xs(&layers[0]), vec![0.0, 4.0, 5.0]);
        assert_eq!(layers[0].colors.as_ref().unwrap().len(), 3);
        assert_eq!(xs(&layers[1]), vec![0.0]);
        assert!(edits.undo(&mut layers));
        assert_eq!(xs(&layers[0]), xs(&before[0]));
        assert_eq!(layers[0].colors, before[0].colors);
        assert_eq!(layers[1].positions, before[1].positions);
        assert!(edits.redo(&mut layers));
        assert_eq!(xs(&layers[0]), vec![0.0, 4.0, 5.0]);
    }

    #[test]
    fn thinning_keeps_one_point_in_each_cube_and_undo_puts_the_others_back() {
        // points 1 m apart at 0 .. 5, and a second scan over the first three of them
        let mut layers = [line("A", 6), line("B", 3)];
        let before = layers.clone();
        let all = Selection::of_cloud(&layers);
        let mut edits = Edits::default();
        assert_eq!(edits.thin(&mut layers, &all, 2.0), 3 + 3);
        assert_eq!((xs(&layers[0]), xs(&layers[1])), (vec![0.0, 2.0, 4.0], vec![]));
        assert_eq!((edits.last(), layers[0].colors.as_ref().unwrap().len()), (Some(Kind::Thin), 3));
        assert!(edits.undo(&mut layers));
        assert_eq!((&layers[0].positions, &layers[1].positions), (&before[0].positions, &before[1].positions));
        // only the points picked thin out, also across nought; nothing to take out is no step
        let one = Selection::of_class(&layers, "B");
        assert_eq!(edits.thin(&mut layers, &one, 2.0), 1);
        assert_eq!(xs(&layers[0]).len(), 6);
        let mut across = [Layer { positions: vec![-0.5, 0.0, 0.0, 0.5, 0.0, 0.0], ..line("C", 0) }];
        let all = Selection::of_cloud(&across);
        for cell in [1.0, 0.0, -1.0, f32::NAN] {
            assert_eq!(edits.thin(&mut across, &all, cell), 0, "{cell}");
        }
        assert_eq!(edits.applied(), 1);
    }

    #[test]
    fn a_move_and_a_scale_change_only_the_picked_points_and_undo_is_exact() {
        let mut layers = [line("A", 4)];
        let before = layers.clone();
        let picked = Selection::in_box(&layers, flat, [0.5, -1.0], [2.5, 1.0]);
        let mut edits = Edits::default();
        assert_eq!(edits.shift(&mut layers, &picked, [0.1, 0.2, 0.3]), 2);
        assert_eq!(&layers[0].positions[..3], &before[0].positions[..3]);
        assert_eq!(&layers[0].positions[3..6], &[1.1, 0.2, 0.3]);
        assert_eq!(&layers[0].positions[9..], &before[0].positions[9..]);
        assert_eq!(edits.scale(&mut layers, &picked, [1.1, 0.2, 0.3], 2.0), 2);
        assert_eq!(&layers[0].positions[6..9], &[3.1, 0.2, 0.3]);
        assert!(edits.undo(&mut layers) && edits.undo(&mut layers));
        assert_eq!(layers[0].positions, before[0].positions);
        assert!(!edits.undo(&mut layers));
    }

    #[test]
    fn the_centre_of_a_selection_is_the_middle_of_its_box() {
        let layers = [line("A", 5)];
        let picked = Selection::in_box(&layers, flat, [0.5, -1.0], [3.5, 1.0]);
        assert_eq!(picked.centre(&layers), Some([2.0, 0.0, 0.0]));
        assert_eq!(Selection::default().centre(&layers), None);
    }

    #[test]
    fn a_new_step_ends_what_was_taken_back_and_goto_walks_the_steps() {
        let mut layers = [line("A", 8)];
        let mut edits = Edits::default();
        for k in 0..3 {
            let picked = Selection::in_box(&layers, flat, [-0.5, -100.0], [0.5, 100.0]);
            edits.shift(&mut layers, &picked, [0.0, k as f32 + 1.0, 0.0]);
        }
        assert_eq!(edits.applied(), 3);
        assert!(edits.goto(&mut layers, 1));
        assert_eq!(layers[0].positions[1], 1.0);
        assert!(edits.goto(&mut layers, 3));
        assert_eq!(layers[0].positions[1], 6.0);
        edits.goto(&mut layers, 2);
        let picked = Selection::of_cloud(&layers);
        edits.delete(&mut layers, &picked);
        assert!(!edits.can_redo());
        assert_eq!(edits.applied(), 3);
        assert_eq!(edits.last(), Some(Kind::Delete));
    }

    #[test]
    fn only_the_last_eight_steps_can_be_taken_back() {
        let mut layers = [line("A", 2)];
        let all = Selection::of_cloud(&layers);
        let mut edits = Edits::default();
        for _ in 0..STEPS + 3 {
            edits.shift(&mut layers, &all, [1.0, 0.0, 0.0]);
        }
        assert_eq!(edits.applied(), STEPS + 3);
        assert!(!edits.goto(&mut layers, 2));
        assert!(edits.goto(&mut layers, 3));
        assert_eq!(layers[0].positions[0], 3.0 + 0.0);
    }

    #[test]
    fn nothing_picked_is_no_step() {
        let mut layers = [line("A", 2)];
        let mut edits = Edits::default();
        assert_eq!(edits.delete(&mut layers, &Selection::default()), 0);
        assert_eq!(edits.shift(&mut layers, &Selection::default(), [1.0; 3]), 0);
        assert_eq!(edits.applied(), 0);
    }

    #[test]
    fn picked_points_show_in_a_colour_of_their_own_and_get_theirs_back() {
        let mut layers = [line("A", 4), Layer { name: "Plain".into(), points: true, color: [0.2, 0.4, 0.6], positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0], ..Layer::default() }];
        let before = layers.clone();
        let picked = Selection::of_cloud(&layers);
        let painted = picked.paint(&mut layers, [255, 140, 0]);
        assert_eq!(layers[0].colors.as_ref().unwrap()[2], [255, 140, 0, 255]);
        assert_eq!(layers[1].colors.as_ref().unwrap()[1], [255, 140, 0, 255]);
        painted.restore(&mut layers);
        assert_eq!(layers[0].colors, before[0].colors);
        assert_eq!(layers[1].colors, None);
    }
}

#[cfg(test)]
mod align_tests {
    use super::*;
    use crate::scene::cloud_register::Rigid;

    fn layer(points: &[[f32; 3]]) -> Layer {
        Layer { name: "Scan".into(), points: true, positions: points.iter().flatten().copied().collect(), ..Layer::default() }
    }

    #[test]
    fn a_cloud_is_laid_over_another_in_one_step_that_one_undo_takes_back() {
        let mut layers = vec![layer(&[[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]), layer(&[[5.0, 5.0, 5.0]])];
        let before: Vec<Vec<f32>> = layers.iter().map(|l| l.positions.clone()).collect();
        // a quarter turn about z, then a shift along x
        let by = Rigid { rotation: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], translation: [10.0, 0.0, 0.0] };
        let mut edits = Edits::default();
        let moving = Selection::of_range(&layers, 0..1);
        assert_eq!(moving.len(), 2);
        assert_eq!(edits.transform(&mut layers, &moving, &by), 2);
        assert_eq!(layers[0].positions, vec![10.0, 1.0, 0.0, 10.0, 2.0, 0.0]);
        // the other cloud stays
        assert_eq!(layers[1].positions, before[1]);
        assert_eq!((edits.applied(), edits.last()), (1, Some(Kind::Align)));
        assert!(edits.undo(&mut layers));
        assert_eq!(layers.iter().map(|l| l.positions.clone()).collect::<Vec<_>>(), before);
        assert!(edits.redo(&mut layers));
        assert_eq!(layers[0].positions, vec![10.0, 1.0, 0.0, 10.0, 2.0, 0.0]);
    }

    #[test]
    fn a_step_and_taking_it_back_are_done_again_where_the_points_came_from() {
        let mut layers = vec![layer(&[[9.0, 9.0, 9.0]]), layer(&[[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 0.0, 0.0]])];
        // the second layer came from a file that lies ten metres lower along x
        let mut file: Layers = vec![layer(&[[-9.0, 0.0, 0.0], [-8.0, 0.0, 0.0], [-7.0, 0.0, 0.0]])].into();
        let back = |p: [f32; 3]| [p[0] - 10.0, p[1], p[2]];
        let xs = |file: &Layers| file[0].positions.chunks_exact(3).map(|p| p[0]).collect::<Vec<f32>>();
        let one = |i: u32| Selection { layers: [(1, vec![i])].into() };
        let mut edits = Edits::default();
        let follow = |edits: &mut Edits, file: &mut Layers| {
            for made in edits.take_made() {
                assert!(made.touches(&(1..2)) && !made.touches(&(0..1)));
                made.repeat(file, &(1..2), back);
            }
        };
        assert_eq!(edits.delete(&mut layers, &one(1)), 1);
        follow(&mut edits, &mut file);
        assert_eq!(xs(&file), vec![-9.0, -7.0]);
        assert_eq!(edits.shift(&mut layers, &one(1), [0.5, 0.0, 0.0]), 1);
        follow(&mut edits, &mut file);
        assert_eq!(xs(&file), vec![-9.0, -6.5]);
        assert!(edits.undo(&mut layers) && edits.undo(&mut layers));
        follow(&mut edits, &mut file);
        assert_eq!(xs(&file), vec![-9.0, -8.0, -7.0]);
        assert!(edits.take_made().is_empty(), "each step is told once");
    }

    #[test]
    fn a_marked_point_is_found_where_a_step_took_it() {
        let mut layers = vec![layer(&[[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]])];
        let mut edits = Edits::default();
        let all = Selection::of_range(&layers, 0..1);
        edits.shift(&mut layers, &all, [0.0, 3.0, 0.0]);
        edits.undo(&mut layers);
        let made = edits.take_made();
        assert_eq!(made[0].moved(&(0..1), [2.0, 0.0, 0.0]), Some([2.0, 3.0, 0.0]));
        assert_eq!(made[1].moved(&(0..1), [2.0, 3.0, 0.0]), Some([2.0, 0.0, 0.0]));
        // a point of no layer of the range, or one that was not there
        assert_eq!(made[0].moved(&(1..2), [2.0, 0.0, 0.0]), None);
        assert_eq!(made[0].moved(&(0..1), [5.0, 0.0, 0.0]), None);
    }

    #[test]
    fn steps_let_go_still_count_and_change_nothing_any_more() {
        let mut layers = vec![layer(&[[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]])];
        let mut edits = Edits::default();
        let all = Selection::of_range(&layers, 0..1);
        edits.shift(&mut layers, &all, [1.0, 0.0, 0.0]);
        edits.shift(&mut layers, &all, [1.0, 0.0, 0.0]);
        edits.let_go();
        assert_eq!((edits.applied(), edits.can_undo(), edits.can_redo()), (2, false, false));
        let before = layers[0].positions.clone();
        assert!(!edits.goto(&mut layers, 1));
        assert_eq!(layers[0].positions, before);
        // a new step comes after them, and is taken back alone
        edits.shift(&mut layers, &all, [1.0, 0.0, 0.0]);
        assert_eq!(edits.applied(), 3);
        assert!(edits.goto(&mut layers, 2));
        assert_eq!(layers[0].positions, before);
    }
}
