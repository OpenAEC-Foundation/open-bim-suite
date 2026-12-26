//! The index on disk of a large cloud, and reading the cloud again from it by level of detail.
//!
//! The library keeps an octree of the cloud in a cache folder: every box holds a coarse sample of
//! its points and, at the bottom, the points themselves. It is made in one pass over the file
//! and found there the next time, for as long as the file is the same. Reading from it, a box
//! small on screen gives its coarse sample and a box large on screen is opened further, so the
//! points that are drawn go where the view looks and a cloud of a hundred million points needs
//! no more than a few million of them in memory.
//!
//! The cache folder is the library's own (under the local application data folder, as the
//! application of the same owner keeps it), so an index made there is found by both.

use crate::app::widgets::generated_language;
use crate::app::{App, Message, Status};
use crate::model::Layer;
use crate::{Done, Event, IndexInfo, Indexed, PointcloudExt};
use glam::Mat4;
use iced::widget::column;
use iced::{Element, Length, Task};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;
use pointcloud_core::{IndexConfig, IndexedPoint, LoadError, OctreeIndex};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// At most this many points are read for a view.
pub const DETAIL_POINTS: usize = 5_000_000;

/// How many points of the file are kept in memory while it is indexed (the library keeps its
/// own preview of that size).
const PREVIEW: usize = 4_096;

/// The settings of an index: `cache` is another folder than the library's own and `leaf_points`
/// how many points a box holds at the bottom, where the defaults of the library are not wanted.
pub fn config(cache: Option<&Path>, leaf_points: Option<u64>) -> IndexConfig {
    let mut config = IndexConfig::default();
    config.scratch_dir = cache.map(Path::to_path_buf);
    if let Some(leaf_points) = leaf_points {
        config.leaf_points = leaf_points;
    }
    config
}

fn going(stop: &AtomicBool) -> Result<(), LoadError> {
    match stop.load(Ordering::Relaxed) {
        true => Err(LoadError::Cancelled),
        false => Ok(()),
    }
}

fn name_of(file: &Path) -> String {
    file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// What the tree holds.
pub fn info_of(tree: &OctreeIndex) -> IndexInfo {
    let summary = pointcloud_core::ops::index_summary(tree);
    IndexInfo { points: summary.points, nodes: summary.nodes, leaves: summary.leaves, depth: summary.depth }
}

/// Makes the index of `file` in one pass, or opens the one kept from before.
pub fn build(file: &Path, config: IndexConfig, stop: &AtomicBool) -> Result<Indexed, String> {
    let said = |e: LoadError| format!("Cannot index {}: {e}", name_of(file));
    let (_, tree) = OctreeIndex::open_and_build_cached_with_progress(file, PREVIEW, config, |_| going(stop)).map_err(said)?;
    Ok(Indexed { file: file.to_path_buf(), info: info_of(&tree), tree: Arc::new(tree) })
}

/// The view the detail is read for.
#[derive(Debug, Clone, Copy)]
pub struct ViewOf {
    /// From the coordinates the view draws to the screen, with the model's own matrix.
    pub view_proj: Mat4,
    pub size: (f32, f32),
    /// What the loader took off the cloud's coordinates.
    pub origin: [f64; 3],
}

/// The points of `indexed` that the view needs, at most `limit`, as layers in the coordinates the
/// view draws: a layer per class when the points have one, in their colours when they have, else
/// in grey by their intensity.
pub fn detail(indexed: &Indexed, view: ViewOf, limit: usize, stop: &AtomicBool) -> Result<crate::Detailed, String> {
    let said = |e: LoadError| format!("Cannot read the detail of {}: {e}", name_of(&indexed.file));
    let points = indexed
        .tree
        .sample_lod_indexed_cancellable(limit, |b| crate::cloud_detail::projected_span(view.view_proj, view.size, view.origin, b.min, b.max), || stop.load(Ordering::Relaxed))
        .map_err(said)?;
    let layers = layers_of(&points, view.origin, &name_of(&indexed.file));
    Ok(crate::Detailed { file: indexed.file.clone(), points: layers.iter().map(Layer::vertex_count).sum(), total: indexed.info.points, layers })
}

/// Layers of points, one per class when the points are classified, in the coordinates the view
/// draws (the file's less `origin`). A point keeps its colour; one without goes grey by its
/// intensity (the brightest of the sample white), or plain grey when it has none. The fourth byte
/// of a colour holds the intensity, as the readers of the files leave it.
pub fn layers_of(points: &[IndexedPoint], origin: [f64; 3], name: &str) -> Vec<Layer> {
    let classified = points.iter().any(|p| p.point.classification.is_some());
    let brightest = points.iter().filter_map(|p| p.point.intensity).max().unwrap_or(0).max(1) as f32;
    let mut layers: BTreeMap<u8, Layer> = BTreeMap::new();
    for IndexedPoint { point, .. } in points {
        let class = if classified { point.classification.unwrap_or(0) } else { 0 };
        let layer = layers.entry(class).or_insert_with(|| Layer {
            name: if classified { format!("Class {class}") } else { name.to_string() },
            points: true,
            colors: Some(Vec::new()),
            ..Layer::default()
        });
        layer.positions.extend((0..3).map(|k| (point.xyz[k] - origin[k]) as f32));
        let lit = point.intensity.map_or(255, |i| (f32::from(i) / brightest * 255.0).round() as u8);
        let [r, g, b] = point.rgb.unwrap_or_else(|| match point.intensity {
            Some(_) => [(60.0 + 195.0 * f32::from(lit) / 255.0).round() as u8; 3],
            None => [200; 3],
        });
        layer.colors.get_or_insert_with(Vec::new).push([r, g, b, lit]);
    }
    layers.into_values().collect()
}

#[easy_ext::ext(IndexExt)]
pub impl App {
    /// The index of the cloud the product works on, when it is open.
    fn index_of_cloud(&self) -> Option<&Indexed> {
        let file = self.cloud_file()?;
        self.cloud.index.as_ref().filter(|i| i.file == file)
    }

    /// What the events of the index do.
    fn index_event(&mut self, event: Event) -> Task<Message> {
        let l = generated_language();
        if self.meshing {
            return Task::none();
        }
        match event {
            Event::Index => {
                let Some(cloud) = self.cloud() else { return Task::none() };
                let saying = l.text("Index van {name} maken…", "Making the index of {name}…").replace("{name}", &name_of(&cloud.file));
                self.cloud_job(saying, move |stop| build(&cloud.file, config(None, None), stop).map(Done::Indexed))
            }
            Event::Detail => {
                let (Some(cloud), Some(indexed)) = (self.cloud(), self.index_of_cloud().cloned()) else {
                    self.status = Status::Error(l.text("Maak eerst de index", "Make the index first").to_string());
                    return Task::none();
                };
                let size = (self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0));
                let view = ViewOf { view_proj: self.camera.view_proj(size.0 / size.1) * self.model_matrix(), size, origin: cloud.origin };
                self.cloud_job(l.text("Detail van de weergave lezen…", "Reading the detail of the view…").to_string(), move |stop| detail(&indexed, view, DETAIL_POINTS, stop).map(Done::Detailed))
            }
            _ => Task::none(),
        }
    }

    /// What a finished index or detail read does.
    fn index_done(&mut self, done: Done) {
        let l = generated_language();
        match done {
            Done::Indexed(indexed) => {
                let info = indexed.info;
                self.status = Status::Loaded(
                    l.text("Index klaar: {nodes} vakken, {leaves} bladen", "Index ready: {nodes} boxes, {leaves} leaves").replace("{nodes}", &crate::grouped(info.nodes)).replace("{leaves}", &crate::grouped(info.leaves)),
                );
                self.cloud.index = Some(indexed);
            }
            Done::Detailed(detailed) if detailed.points == 0 => {
                self.status = Status::Error(l.text("Geen punten in beeld: de wolk blijft zoals hij is", "No points in view: the cloud stays as it is").to_string());
            }
            Done::Detailed(detailed) => {
                let (file, points, total) = (detailed.file.clone(), detailed.points, detailed.total);
                if self.replace_cloud_layers(&file, detailed.layers) {
                    self.cloud.detail = Some((file, points, total));
                    self.status = Status::Loaded(l.text("{n} van {total} punten in beeld, gelezen voor de weergave", "{n} of {total} points in view, read for the view").replace("{n}", &crate::grouped(points as u64)).replace("{total}", &crate::grouped(total)));
                }
            }
            _ => {}
        }
    }

    /// The index in the right pane: make it, and read the detail of the view from it.
    fn index_card(&self, look: Look, l: Language) -> Element<'_, Message> {
        let go = |e: Event| Message::Pointcloud(e);
        let mut card = column![w::mono_label(look, l.text("Index op schijf", "Index on disk"))].spacing(6);
        let open = self.cloud_file().is_some() && !self.meshing;
        let indexed = self.index_of_cloud();
        card = card.push(w::secondary(
            look,
            l.text(
                "Leest het hele bestand eenmaal in een index van vakken op schijf en vindt hem er de volgende keer. Een grote wolk is daarna opnieuw te lezen in het detail dat de weergave nodig heeft.",
                "Reads the whole file once into an index of boxes kept on disk, and finds it there the next time. A large cloud can then be read again in the detail the view needs.",
            ),
        ));
        card = card.push(w::button(look, l.text("Index maken", "Make the index"), K::Secondary, D::Compact, None, open.then(|| go(Event::Index))));
        if let Some(indexed) = indexed {
            let i = indexed.info;
            let text = l
                .text("{nodes} vakken, {leaves} bladen, {depth} niveaus diep, voor {points} punten", "{nodes} boxes, {leaves} leaves, {depth} levels deep, for {points} points")
                .replace("{nodes}", &crate::grouped(i.nodes))
                .replace("{leaves}", &crate::grouped(i.leaves))
                .replace("{depth}", &i.depth.to_string())
                .replace("{points}", &crate::grouped(i.points));
            card = card.push(w::secondary(look, text));
        }
        card = card.push(w::button(look, l.text("Detail van de weergave laden", "Load the detail of the view"), K::Secondary, D::Compact, None, (open && indexed.is_some()).then(|| go(Event::Detail))));
        if let Some((file, points, total)) = self.cloud.detail.as_ref().filter(|(file, _, _)| Some(file) == self.cloud_file().as_ref()) {
            let _ = file;
            let text = l.text("{n} van {total} punten in beeld, gelezen voor de weergave", "{n} of {total} points in view, read for the view").replace("{n}", &crate::grouped(*points as u64)).replace("{total}", &crate::grouped(*total));
            card = card.push(w::secondary(look, text));
        }
        card.width(Length::Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use pointcloud_core::Point;

    /// A block of 20 by 20 by 10 points 0.5 apart as an ASCII PLY, in colour: the red grows with x.
    fn write_block(path: &Path) {
        let mut text = String::from("ply\nformat ascii 1.0\nelement vertex 4000\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n");
        for x in 0..20 {
            for y in 0..20 {
                for z in 0..10 {
                    text.push_str(&format!("{} {} {} {} 10 20\n", f64::from(x) * 0.5, f64::from(y) * 0.5, f64::from(z) * 0.5, x * 10));
                }
            }
        }
        std::fs::write(path, text).unwrap();
    }

    /// The whole block seen from 30 m away on the x axis, in an 800 by 600 view.
    fn whole(origin: [f64; 3]) -> ViewOf {
        let view = Mat4::look_at_rh(Vec3::new(30.0, 5.0, 2.5), Vec3::new(5.0, 5.0, 2.5), Vec3::Z);
        ViewOf { view_proj: Mat4::perspective_rh(45f32.to_radians(), 800.0 / 600.0, 0.1, 200.0) * view, size: (800.0, 600.0), origin }
    }

    #[test]
    fn the_index_is_made_once_and_found_again_with_what_it_holds() {
        let folder = tempfile::tempdir().unwrap();
        let (cache, file) = (folder.path().join("cache"), folder.path().join("block.ply"));
        write_block(&file);
        let stop = AtomicBool::new(false);
        let made = build(&file, config(Some(&cache), Some(100)), &stop).unwrap();
        assert_eq!(made.info.points, 4000);
        assert!(made.info.leaves > 10 && made.info.depth >= 2 && made.info.nodes > made.info.leaves, "{:?}", made.info);
        // the index is on disk, in the folder asked for
        assert!(std::fs::read_dir(&cache).unwrap().next().is_some());
        let again = build(&file, config(Some(&cache), Some(100)), &stop).unwrap();
        assert_eq!(again.info, made.info);
        // a file that changed is not the one indexed: another index is made
        write_block(&file);
        let mut more = std::fs::read_to_string(&file).unwrap().replace("element vertex 4000", "element vertex 4001");
        more.push_str("20 20 20 0 0 0\n");
        std::fs::write(&file, more).unwrap();
        assert_eq!(build(&file, config(Some(&cache), Some(100)), &stop).unwrap().info.points, 4001);
    }

    #[test]
    fn a_stopped_index_is_an_error_and_leaves_none_behind() {
        let folder = tempfile::tempdir().unwrap();
        let (cache, file) = (folder.path().join("cache"), folder.path().join("block.ply"));
        write_block(&file);
        let stop = AtomicBool::new(true);
        assert!(build(&file, config(Some(&cache), Some(100)), &stop).is_err());
        let found = std::fs::read_dir(&cache).map(|d| d.flatten().filter(|e| e.path().join("source.meta").exists()).count()).unwrap_or(0);
        assert_eq!(found, 0);
    }

    #[test]
    fn the_detail_of_a_view_is_at_most_what_was_asked_in_the_colours_of_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let (cache, file) = (folder.path().join("cache"), folder.path().join("block.ply"));
        write_block(&file);
        let stop = AtomicBool::new(false);
        let indexed = build(&file, config(Some(&cache), Some(100)), &stop).unwrap();
        let whole_view = whole([0.0; 3]);
        let some = detail(&indexed, whole_view, 600, &stop).unwrap();
        assert!(some.points > 0 && some.points <= 600, "{}", some.points);
        assert_eq!(some.total, 4000);
        assert_eq!(some.points, some.layers.iter().map(Layer::vertex_count).sum::<usize>());
        let layer = &some.layers[0];
        assert!(layer.points && layer.colors.as_ref().unwrap().len() == layer.vertex_count());
        // the red of a point is 10 per half metre along x, as it was written
        for (p, c) in layer.positions.chunks_exact(3).zip(layer.colors.as_ref().unwrap()) {
            assert_eq!(f32::from(c[0]), p[0] * 20.0, "{p:?} {c:?}");
            assert_eq!(c[1..3], [10, 20]);
        }
        // asked for more than there is, every point comes
        assert_eq!(detail(&indexed, whole_view, 10_000, &stop).unwrap().points, 4000);
        // the origin the loader took off is taken off the points
        let moved = detail(&indexed, whole([100.0, 0.0, 0.0]), 10_000, &stop).unwrap();
        let low = moved.layers[0].positions.chunks_exact(3).map(|p| p[0]).fold(f32::INFINITY, f32::min);
        assert_eq!(low, -100.0);
    }

    #[test]
    fn a_view_that_looks_away_from_the_cloud_reads_no_points() {
        let folder = tempfile::tempdir().unwrap();
        let (cache, file) = (folder.path().join("cache"), folder.path().join("block.ply"));
        write_block(&file);
        let stop = AtomicBool::new(false);
        let indexed = build(&file, config(Some(&cache), Some(100)), &stop).unwrap();
        let away = Mat4::look_at_rh(Vec3::new(30.0, 5.0, 2.5), Vec3::new(60.0, 5.0, 2.5), Vec3::Z);
        let view = ViewOf { view_proj: Mat4::perspective_rh(45f32.to_radians(), 800.0 / 600.0, 0.1, 200.0) * away, size: (800.0, 600.0), origin: [0.0; 3] };
        let nothing = detail(&indexed, view, 1000, &stop).unwrap();
        assert_eq!((nothing.points, nothing.layers.len()), (0, 0));
    }

    fn point(xyz: [f64; 3], rgb: Option<[u8; 3]>, intensity: Option<u16>, class: Option<u8>) -> IndexedPoint {
        IndexedPoint { point: Point { xyz, rgb, intensity, classification: class }, ordinal: 0 }
    }

    #[test]
    fn classified_points_make_a_layer_per_class_and_those_without_colour_go_grey_by_intensity() {
        let points = [
            point([1001.0, 2000.0, 0.0], None, Some(1000), Some(2)),
            point([1002.0, 2000.0, 0.0], None, Some(500), Some(2)),
            point([1003.0, 2000.0, 0.0], Some([9, 8, 7]), Some(500), Some(6)),
        ];
        let layers = layers_of(&points, [1000.0, 2000.0, 0.0], "scan");
        let names: Vec<&str> = layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["Class 2", "Class 6"]);
        assert_eq!(layers[0].positions, vec![1.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
        let colours = layers[0].colors.as_ref().unwrap();
        // the brightest is white-grey, half of it darker, and the byte after the colour is the intensity
        assert_eq!(colours[0], [255, 255, 255, 255]);
        assert_eq!(colours[1], [158, 158, 158, 128]);
        assert_eq!(layers[1].colors.as_ref().unwrap()[0], [9, 8, 7, 128]);
    }

    #[test]
    fn points_without_class_or_colour_make_one_layer_named_after_the_file_in_plain_grey() {
        let layers = layers_of(&[point([1.0, 2.0, 3.0], None, None, None)], [0.0; 3], "scan");
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].name, "scan");
        assert_eq!(layers[0].colors.as_ref().unwrap()[0], [200, 200, 200, 255]);
    }
}
