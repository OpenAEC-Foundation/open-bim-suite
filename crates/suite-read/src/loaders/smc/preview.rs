//! A part of the model to look at while the rest of a large file is read: some of the elements
//! read so far, as one surface without names or properties. The model itself takes its place.

use super::{is_space, is_void, mesh, stream};
use crate::loaders::{Progress, Source, DEFAULT_COLOR};
use crate::model::{Layer, Model};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The most triangles of a preview.
const MOST: usize = 180_000;
/// How many elements are tried, and how many triangles taken, each time.
const TRIED: usize = 160;
const TAKEN: usize = 4_500;
/// The heaviest element taken, by what it is weighed at and by what it turns out to be.
const HEAVIEST: usize = 512;
/// How long after one another elements are taken, and a preview is shown.
const TAKE_EVERY: Duration = Duration::from_millis(420);
const SHOW_EVERY: Duration = Duration::from_millis(1800);

/// Where the previews of a load go.
#[derive(Clone)]
pub struct Shown {
    progress: Progress,
    path: PathBuf,
}

impl Shown {
    /// Nothing when nobody looks, or when only some of the file's models are asked for: which
    /// elements are theirs is known at the end.
    pub fn of(progress: &Progress, source: &Source) -> Option<Shown> {
        (progress.wants_preview() && std::env::var_os("O3V_SMC_MODELS").is_none()).then(|| Shown { progress: progress.clone(), path: source.model_path() })
    }

    /// What the reader of the stream calls with all it has read so far.
    pub fn hook(self) -> stream::Preview {
        self.paced(TAKE_EVERY, SHOW_EVERY)
    }

    fn paced(self, take_every: Duration, show_every: Duration) -> stream::Preview {
        let mut layer = Layer { name: "Preview".into(), color: DEFAULT_COLOR, colors: Some(Vec::new()), ..Layer::default() };
        let grey = DEFAULT_COLOR.map(|c| (c * 255.0).round() as u8);
        let mut mesh = mesh::Mesh::default();
        let (mut taken, mut showed) = (Instant::now(), Instant::now());
        let (mut first, mut shown) = (0, 0);
        Box::new(move |data| {
            if layer.triangle_count() >= MOST || taken.elapsed() < take_every {
                return;
            }
            taken = Instant::now();
            // (a shape that stands for one read later is left to the model itself)
            let none = HashMap::new();
            let mut shapes = mesh::Shapes::new(data, &none);
            let new = &data.elems[first..];
            first = data.elems.len();
            let before = layer.triangle_count();
            for e in new.iter().step_by((new.len() / TRIED).max(1)) {
                if is_void(data, e) || is_space(data, e) || !(1..=HEAVIEST).contains(&shapes.weight(e)) {
                    continue;
                }
                mesh.clear();
                shapes.element(e, &mut mesh);
                if mesh.triangles() == 0 || mesh.triangles() > 2 * HEAVIEST {
                    continue;
                }
                mesh.append_to(&mut layer.positions, &mut layer.normals, layer.colors.get_or_insert_with(Vec::new), &mut layer.indices, grey);
                if layer.triangle_count() >= before + TAKEN {
                    break;
                }
            }
            let count = layer.triangle_count();
            if count == shown || (shown != 0 && count < MOST && showed.elapsed() < show_every) {
                return;
            }
            let model = Model::new(self.path.clone(), "SMC preview", vec![layer.clone()]);
            if !model.bounds.is_valid() {
                return;
            }
            self.progress.show(model);
            (shown, showed) = (count, Instant::now());
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loaders::smc::tests::plates;

    #[test]
    fn a_part_shows_while_the_rest_is_read_and_grows() {
        let source = Source::Bytes { name: "town hall.smc".into(), data: Default::default() };
        // nobody looks: nothing is made
        assert!(Shown::of(&Progress::default(), &source).is_none());
        let progress = Progress::with_preview();
        let mut hook = Shown::of(&progress, &source).unwrap().paced(Duration::ZERO, Duration::ZERO);
        hook(&plates(10, 2));
        let first = progress.take_preview().expect("a part");
        assert_eq!((first.triangle_count(), first.path.to_str()), (40, Some("town hall.smc")));
        assert!(progress.take_preview().is_none(), "it is given once");
        // more was read: what showed stays, the new elements join
        hook(&plates(25, 2));
        assert_eq!(progress.take_preview().expect("more").triangle_count(), 100);
        // nothing new, nothing shown
        hook(&plates(25, 2));
        assert!(progress.take_preview().is_none());
        // nothing of it can be picked
        assert!(first.layers.iter().all(|layer| layer.elements.is_empty()) && first.props.is_empty());
    }

    #[test]
    fn a_part_leaves_out_what_is_too_heavy_to_make_in_passing() {
        let progress = Progress::with_preview();
        let source = Source::Bytes { name: "a.smc".into(), data: Default::default() };
        let mut hook = Shown::of(&progress, &source).unwrap().paced(Duration::ZERO, Duration::ZERO);
        hook(&plates(3, HEAVIEST));
        assert!(progress.take_preview().is_none());
    }
}
