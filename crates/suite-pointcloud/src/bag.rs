//! The buildings of the 3D BAG service in the area of the open cloud.
//!
//! 3D BAG is the open register of the buildings of the Netherlands, as 3D models. The library asks
//! its service for the buildings in a box (the web address of the request holds that box and the
//! page size, nothing else: no file, no cloud and no point leaves the computer), joins them into one
//! OBJ file and writes it. The box is in RD New (EPSG:28992), metres, so the cloud must be in
//! those coordinates: its own extent is the box, or the section box when that is on, and a box may
//! not be longer than 2 km on a side.
//!
//! The file is made like the meshes of a cloud: once in the coordinates of the cloud's file and once
//! where the view draws the cloud, and the second is shown with the cloud.

use crate::app::widgets::generated_language;
use crate::app::{App, Message, Status};
use crate::{to_view, Done, Event, PointcloudExt, Source};
use iced::widget::{column, row};
use iced::{Element, Length, Task};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;
use pointcloud_core::{fetch_bag3d_obj_with, BagBounds, BagLod, BagProgress, BagStats, LoadError};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub use crate::app::kinds::pointcloud::base::BagLod as Lod;

/// The longest side of the box the service is asked for (metres).
pub const LONGEST_SIDE: f64 = 2_000.0;

/// The library's name for a level of detail.
pub fn level(lod: Lod) -> BagLod {
    match lod {
        Lod::Lod12 => BagLod::Lod12,
        Lod::Lod13 => BagLod::Lod13,
        Lod::Lod22 => BagLod::Lod22,
    }
}

/// The box of `min` to `max` (the coordinates of the cloud's file) as the service takes it, or why
/// the service cannot be asked: the area lies outside the Netherlands, or is too long.
pub fn bounds_of(min: [f64; 3], max: [f64; 3]) -> Result<BagBounds, String> {
    let bounds = BagBounds { min_x: min[0], min_y: min[1], max_x: max[0], max_y: max[1] };
    if !(min[..2].iter().chain(&max[..2]).all(|v| v.is_finite())) || max[0] <= min[0] || max[1] <= min[1] {
        return Err("The area of the cloud is empty".to_string());
    }
    if !bounds.within_rd_new() {
        return Err("The cloud does not lie in RD New (EPSG:28992), the coordinates of the 3D BAG: it is not in the Netherlands or is in other coordinates".to_string());
    }
    if max[0] - min[0] > LONGEST_SIDE || max[1] - min[1] > LONGEST_SIDE {
        return Err("The area is longer than 2 km: switch on the section box and put it round the part you want".to_string());
    }
    bounds.validate().map_err(|e| e.to_string())?;
    Ok(bounds)
}

/// Fetches the buildings of `bounds` with `get` (the service, in the application) and writes them
/// as the meshes of a cloud are: for the file's coordinates and for the view. The result is the file
/// to show and what to say.
pub fn fetch_buildings(
    cloud: &Source,
    bounds: BagBounds,
    lod: Lod,
    stop: &AtomicBool,
    get: impl FnOnce(BagBounds, BagLod, &Path, &AtomicBool) -> Result<BagStats, LoadError>,
) -> Result<(PathBuf, String), String> {
    let folder = std::env::temp_dir().join("open-bim-suite").join("meshes");
    let io = |e: std::io::Error| format!("Cannot write the buildings: {e}");
    std::fs::create_dir_all(folder.join("source")).map_err(io)?;
    let stem = cloud.file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "cloud".to_string());
    let file = format!("{stem}-bag3d-{}.obj", lod.label());
    let (shown, source) = (folder.join(&file), folder.join("source").join(&file));
    let stats = get(bounds, level(lod), &source, stop).map_err(|e| format!("Cannot fetch the 3D BAG buildings: {e}"))?;
    to_view(&source, &shown, cloud.origin).map_err(io)?;
    Ok((shown, format!("{} buildings of the 3D BAG (LoD {}): {} triangles", stats.buildings, lod.label(), stats.triangles)))
}

/// The service in the application: one request per page of buildings, each carrying the box.
pub fn from_service(bounds: BagBounds, lod: BagLod, destination: &Path, stop: &AtomicBool) -> Result<BagStats, LoadError> {
    fetch_bag3d_obj_with(bounds, lod, destination, &|_: BagProgress| {}, stop)
}

#[easy_ext::ext(BuildingsExt)]
pub impl App {
    /// The cloud the buildings are for and the box asked for: the section box when it is on, else
    /// the extent of the cloud, both in the coordinates of the cloud's file.
    fn buildings_area(&self) -> Result<(Source, BagBounds), String> {
        let l = generated_language();
        let Some(cloud) = self.cloud() else { return Err(l.text("Open eerst een puntenwolk", "Open a point cloud first").to_string()) };
        let (min, max) = match self.cloud_box(&cloud) {
            Some(section) => {
                let around = section.aabb();
                (around.min, around.max)
            }
            None => {
                let Some(entry) = self.models.iter().find(|e| e.model.path == cloud.file) else { return Err(l.text("Open eerst een puntenwolk", "Open a point cloud first").to_string()) };
                let b = &entry.model.bounds;
                (std::array::from_fn(|k| f64::from(b.min[k]) + cloud.origin[k]), std::array::from_fn(|k| f64::from(b.max[k]) + cloud.origin[k]))
            }
        };
        bounds_of(min, max).map(|bounds| (cloud, bounds))
    }

    /// What the events of the buildings do.
    fn buildings_event(&mut self, event: Event) -> Task<Message> {
        let l = generated_language();
        match event {
            Event::BuildingsLod(lod) => self.cloud.buildings = lod,
            Event::Buildings => {
                if self.meshing {
                    return Task::none();
                }
                match self.buildings_area() {
                    Ok((cloud, bounds)) => {
                        let lod = self.cloud.buildings;
                        return self.cloud_job(l.text("3D BAG-gebouwen ophalen…", "Fetching the 3D BAG buildings…").to_string(), move |stop| {
                            fetch_buildings(&cloud, bounds, lod, stop, from_service).map(|(file, said)| Done::Buildings(file, said))
                        });
                    }
                    Err(e) => self.status = Status::Error(e),
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// The buildings are in: they show with the cloud.
    fn buildings_done(&mut self, file: PathBuf, said: String) -> Task<Message> {
        self.status = Status::Loaded(said);
        self.open(crate::loaders::Source::File(file), true)
    }

    /// The buildings of the 3D BAG in the right pane.
    fn buildings_card(&self, look: Look, l: Language) -> Element<'_, Message> {
        let go = |e: Event| Message::Pointcloud(e);
        let open = self.cloud_file().is_some() && !self.meshing;
        let mut levels = row![].spacing(4);
        for lod in Lod::ALL {
            levels = levels.push(w::button(look, lod.label(), if self.cloud.buildings == lod { K::Secondary } else { K::Quiet }, D::Compact, None, Some(go(Event::BuildingsLod(lod)))));
        }
        column![
            w::mono_label(look, l.text("Gebouwen van de 3D BAG", "Buildings of the 3D BAG")),
            w::secondary(
                look,
                l.text(
                    "Haalt de gebouwen van de open 3D BAG-dienst op voor het gebied van de wolk, of de snijbox als die aan staat, en toont ze erbij. De wolk moet in RD New staan; er gaat alleen het gebied het net op, geen punten. Een gebied is hoogstens 2 km lang.",
                    "Fetches the buildings from the open 3D BAG service for the area of the cloud, or the section box when that is on, and shows them with it. The cloud must be in RD New; only the area goes over the network, no points. An area is at most 2 km long.",
                ),
            ),
            w::property_row(look, l.text("Detailniveau", "Level of detail"), levels.into()),
            w::button(look, l.text("Gebouwen ophalen", "Fetch the buildings"), K::Secondary, D::Compact, None, open.then(|| go(Event::Buildings))),
        ]
        .spacing(6)
        .width(Length::Fill)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn the_box_asked_for_is_the_extent_in_rd_new_and_no_more_than_two_kilometres() {
        let b = bounds_of([155_000.0, 463_000.0, -2.0], [155_400.0, 463_300.0, 50.0]).unwrap();
        assert_eq!((b.min_x, b.min_y, b.max_x, b.max_y), (155_000.0, 463_000.0, 155_400.0, 463_300.0));
        // a cloud in local coordinates, or somewhere else in the world, is not in the Netherlands
        let e = bounds_of([0.0, 0.0, 0.0], [100.0, 100.0, 10.0]).unwrap_err();
        assert!(e.contains("RD New"), "{e}");
        let e = bounds_of([4_500_000.0, 5_000_000.0, 0.0], [4_500_100.0, 5_000_100.0, 1.0]).unwrap_err();
        assert!(e.contains("RD New"), "{e}");
        // too long, and empty
        let e = bounds_of([150_000.0, 460_000.0, 0.0], [153_000.0, 461_000.0, 1.0]).unwrap_err();
        assert!(e.contains("2 km") && e.contains("section box"), "{e}");
        assert!(bounds_of([155_000.0, 463_000.0, 0.0], [155_000.0, 463_100.0, 1.0]).is_err());
        assert!(bounds_of([f64::NAN, 463_000.0, 0.0], [155_100.0, 463_100.0, 1.0]).is_err());
    }

    #[test]
    fn the_levels_of_detail_map_onto_the_librarys() {
        assert_eq!(Lod::ALL.map(level), BagLod::ALL);
        assert_eq!(Lod::default(), Lod::Lod22);
        assert_eq!(Lod::ALL.map(Lod::label), ["1.2", "1.3", "2.2"]);
    }

    #[test]
    fn what_the_service_gave_is_written_for_the_file_and_for_the_view_and_a_failure_writes_nothing() {
        let origin = [155_000.0, 463_000.0, 0.0];
        let cloud = Source { file: PathBuf::from("amsterdam-test.las"), origin };
        let bounds = bounds_of([155_000.0, 463_000.0, 0.0], [155_100.0, 463_100.0, 20.0]).unwrap();
        let stop = AtomicBool::new(false);
        // a service that answers with one building: a roof triangle in RD coordinates, z up
        let ask = |b: BagBounds, lod: BagLod, to: &Path, _: &AtomicBool| {
            assert_eq!((b.min_x, b.max_y, lod), (155_000.0, 463_100.0, BagLod::Lod22));
            std::fs::write(to, "v 155010 463020 12\nv 155020 463020 12\nv 155010 463030 15\nf 1 2 3\n").unwrap();
            Ok(BagStats { buildings: 1, vertices: 3, triangles: 1, pages: 1 })
        };
        let (shown, said) = fetch_buildings(&cloud, bounds, Lod::Lod22, &stop, ask).unwrap();
        assert!(said.contains("1 buildings") && said.contains("2.2"), "{said}");
        // where the view draws the cloud: moved by the origin, y up
        let text = std::fs::read_to_string(&shown).unwrap();
        assert!(text.contains("v 10 12 -20"), "{text}");
        assert!(text.contains("v 20 12 -20") && text.contains("v 10 15 -30"), "{text}");
        // where the file's coordinates stay: beside it
        let source = shown.parent().unwrap().join("source").join(shown.file_name().unwrap());
        assert!(std::fs::read_to_string(&source).unwrap().contains("v 155010 463020 12"));
        // a service that fails (or a job that is stopped) gives an error, and says which
        let down = |_: BagBounds, _: BagLod, _: &Path, _: &AtomicBool| Err(LoadError::InvalidData("service down".into()));
        let e = fetch_buildings(&cloud, bounds, Lod::Lod12, &stop, down).unwrap_err();
        assert!(e.contains("3D BAG") && e.contains("service down"), "{e}");
        stop.store(true, Ordering::Relaxed);
        let stopped = |_: BagBounds, _: BagLod, _: &Path, stop: &AtomicBool| if stop.load(Ordering::Relaxed) { Err(LoadError::Cancelled) } else { unreachable!() };
        assert!(fetch_buildings(&cloud, bounds, Lod::Lod13, &stop, stopped).is_err());
        let _ = std::fs::remove_file(&shown);
        let _ = std::fs::remove_file(&source);
    }
}
