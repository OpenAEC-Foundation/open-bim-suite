//! The scanner stations of a scan: where the scanner stood, and the photos it took there.
//!
//! The library reads them from the file's metadata, without decoding a point. Only E57 files
//! carry them: LAS, LAZ, PLY, PCD, PTS, PTX and XYZ hold no scanner position, and a cloud made
//! of one scan whose pose only places its coordinates has none either. A station is shown in the
//! 3D view as a mark with its name, and in the right pane as a list; picking one puts the camera
//! where the scanner stood and shows a photo of it when the file has one.

use crate::app::widgets::generated_language;
use crate::app::{App, Message, Status};
use crate::cloud_stations::{self, Station};
use crate::{Event, Found, Photo, PhotoRef, PointcloudExt};
use glam::Vec3;
use iced::widget::{column, row};
use iced::{Element, Length, Task};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;
use std::path::{Path, PathBuf};

/// How far ahead of the eye the camera looks when it stands where a scanner stood (metres).
pub const REACH: f32 = 3.0;

/// How far a photo may colour points, to choose from (metres).
const REACHES: [crate::Amount; 5] = [crate::Amount(5, "m"), crate::Amount(10, "m"), crate::Amount(20, "m"), crate::Amount(50, "m"), crate::Amount(100, "m")];

/// What the file says about its stations and photos.
pub fn read(file: &Path) -> Result<Found, String> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (poses, images) = pointcloud_core::scan_stations(file).map_err(|e| format!("Cannot read the stations of {name}: {e}"))?;
    let panoramas = pointcloud_core::file_photos(file).map_err(|e| format!("Cannot read the photos of {name}: {e}"))?.photos;
    let list = poses.into_iter().map(|pose| Station { name: pose.label, position: pose.position }).collect();
    Ok(Found { list, images, panoramas })
}

/// The photos of a station: the panoramas of the file first, then the pinhole photos of the
/// scanner (several, one per face of a cube).
pub fn photos_of(found: &Found, station: usize) -> Vec<PhotoRef> {
    let panoramas = found.panoramas.iter().enumerate().filter(|(_, p)| p.station == Some(station)).map(|(i, _)| PhotoRef::Panorama(i));
    let images = found.images.iter().enumerate().filter(|(_, p)| p.station == Some(station)).map(|(i, _)| PhotoRef::Image(i));
    panoramas.chain(images).collect()
}

/// The encoded bytes (JPEG or PNG) of one photo, read from the file.
pub fn photo_bytes(file: &Path, found: &Found, what: PhotoRef) -> Result<Vec<u8>, String> {
    let said = |e: pointcloud_core::LoadError| format!("Cannot read the photo: {e}");
    match what {
        PhotoRef::Panorama(i) => pointcloud_core::read_file_photo(file, found.panoramas.get(i).ok_or("No such photo")?).map_err(said),
        PhotoRef::Image(i) => {
            let image = found.images.get(i).ok_or("No such photo")?;
            pointcloud_core::read_scan_images(file, std::slice::from_ref(image)).map_err(said)?.pop().ok_or_else(|| "No such photo".to_string())
        }
    }
}

/// Runs `job` on a thread of its own.
async fn on_thread<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job());
    });
    rx.await.ok()
}

#[easy_ext::ext(StationsExt)]
pub impl App {
    /// Reads the stations of every cloud open of which they are not read yet.
    fn read_stations(&mut self) -> Task<Message> {
        let wanted: Vec<PathBuf> = self
            .models
            .iter()
            .filter(|e| e.model.path.is_file() && e.model.layers.iter().any(|l| l.points))
            .map(|e| e.model.path.clone())
            .filter(|file| !self.cloud.stations.found.contains_key(file) && !self.cloud.stations.reading.contains(file))
            .collect();
        let tasks = wanted.into_iter().map(|file| {
            self.cloud.stations.reading.insert(file.clone());
            Task::perform(
                async move {
                    let read = file.clone();
                    let found = on_thread(move || read_found(&read)).await.unwrap_or_else(|| Err("the worker thread stopped".to_string()));
                    (file, found)
                },
                |(file, found)| Message::Pointcloud(Event::StationsRead(file, found)),
            )
        });
        Task::batch(tasks)
    }

    /// The stations of the cloud the product works on.
    fn stations_of_cloud(&self) -> Option<(crate::Source, &Found)> {
        let cloud = self.cloud()?;
        let found = self.cloud.stations.found.get(&cloud.file)?;
        Some((cloud, found))
    }

    /// Makes the marks of the stations the 3D view draws: of the cloud the product works on,
    /// where the view draws that cloud.
    fn refresh_station_marks(&mut self) {
        let drawn = self.stations_of_cloud().filter(|(_, found)| self.cloud.stations.marks && !found.list.is_empty()).map(|(cloud, found)| {
            let extent = self.model.as_ref().map_or(1.0, |m| m.bounds.radius() as f64 * 2.0);
            let size = cloud_stations::mark_size(extent);
            let picked = self.cloud.stations.picked.as_ref().filter(|(file, _)| *file == cloud.file).map(|(_, i)| *i);
            let matrix = self.model_matrix();
            let world = |p: [f32; 3]| matrix.transform_point3(Vec3::from(p)).to_array();
            let lines = cloud_stations::marks(&found.list, cloud.origin, size, picked).into_iter().map(|([a, b], color)| ([world(a), world(b)], color)).collect();
            let labels = cloud_stations::labels(&found.list, cloud.origin, size).into_iter().map(|(name, at)| (name, world(at))).collect();
            (cloud.file, lines, labels)
        });
        self.cloud.stations.drawn = drawn;
        self.refresh_overlay();
    }

    /// Reads the photo `index` of `station` of the file, to show it.
    fn read_station_photo(&mut self, file: PathBuf, station: usize, index: usize) -> Task<Message> {
        let Some(found) = self.cloud.stations.found.get(&file).cloned() else { return Task::none() };
        let Some(what) = photos_of(&found, station).get(index).copied() else { return Task::none() };
        Task::perform(
            async move {
                let read = file.clone();
                let bytes = on_thread(move || photo_bytes(&read, &found, what)).await.unwrap_or_else(|| Err("the worker thread stopped".to_string()));
                (file, bytes)
            },
            move |(file, bytes)| Message::Pointcloud(Event::StationPhotoRead(file, station, index, bytes)),
        )
    }

    /// What the events of the stations do.
    fn stations_event(&mut self, event: Event) -> Task<Message> {
        let l = generated_language();
        match event {
            Event::StationsRead(file, found) => {
                self.cloud.stations.reading.remove(&file);
                let found = found.unwrap_or_else(|e| {
                    eprintln!("{e}");
                    Found::default()
                });
                self.cloud.stations.found.insert(file, found);
                self.refresh_station_marks();
            }
            Event::StationMarks => {
                self.cloud.stations.marks = !self.cloud.stations.marks;
                self.refresh_station_marks();
            }
            Event::StationPick(i) => {
                let Some((cloud, found)) = self.stations_of_cloud() else { return Task::none() };
                let Some(station) = found.list.get(i).cloned() else { return Task::none() };
                let (file, origin) = (cloud.file, cloud.origin);
                let eye = self.model_matrix().transform_point3(Vec3::from(cloud_stations::in_scene(&station, origin)));
                self.camera.stand_at(eye, REACH);
                self.cloud.stations.picked = Some((file.clone(), i));
                self.cloud.stations.photo = None;
                self.status = Status::Loaded(l.text("Camera op {name}", "Camera at {name}").replace("{name}", &station.name));
                self.refresh_station_marks();
                return self.read_station_photo(file, i, 0);
            }
            Event::StationPhoto(step) => {
                let Some((file, station)) = self.cloud.stations.picked.clone() else { return Task::none() };
                let of = self.cloud.stations.found.get(&file).map_or(0, |found| photos_of(found, station).len());
                if of == 0 {
                    return Task::none();
                }
                let now = self.cloud.stations.photo.as_ref().map_or(0, |p| p.index);
                let next = (now as i64 + step as i64).rem_euclid(of as i64) as usize;
                return self.read_station_photo(file, station, next);
            }
            Event::StationPhotoRead(file, station, index, bytes) => {
                // a photo that is no longer the one asked for is let go
                if self.cloud.stations.picked != Some((file.clone(), station)) {
                    return Task::none();
                }
                match bytes {
                    Ok(bytes) => {
                        let Some(found) = self.cloud.stations.found.get(&file) else { return Task::none() };
                        let photos = photos_of(found, station);
                        let Some(what) = photos.get(index).copied() else { return Task::none() };
                        let handle = iced::widget::image::Handle::from_bytes(bytes);
                        self.cloud.stations.photo = Some(Photo { file, station, index, of: photos.len(), what, handle });
                    }
                    Err(e) => self.status = Status::Error(e),
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// The stations in the right pane: a list to pick from, and the photo of the one picked.
    fn stations_card(&self, look: Look, l: Language) -> Element<'_, Message> {
        let go = |e: Event| Message::Pointcloud(e);
        let mut card = column![w::mono_label(look, l.text("Scanposities", "Scanner stations"))].spacing(6);
        let Some(cloud) = self.cloud() else { return card.into() };
        let reading = self.cloud.stations.reading.contains(&cloud.file);
        let Some(found) = self.cloud.stations.found.get(&cloud.file) else {
            return card.push(w::secondary(look, if reading { l.text("De scanposities worden gelezen…", "Reading the scanner stations…") } else { l.text("Geen scanposities gelezen.", "No scanner stations read.") })).into();
        };
        if found.list.is_empty() {
            let text = l.text(
                "Dit bestand bewaart geen scanposities. Alleen E57-bestanden met meerdere scans of met scannernamen dragen ze.",
                "This file holds no scanner stations. Only E57 files with several scans or with scanner names carry them.",
            );
            return card.push(w::secondary(look, text)).into();
        }
        let marks = if self.cloud.stations.marks { K::Secondary } else { K::Quiet };
        card = card.push(w::button(look, l.text("In de 3D-weergave tonen", "Show in the 3D view"), marks, D::Compact, None, Some(go(Event::StationMarks))));
        if crate::photo_colour::has_photos(found) {
            let reach = self.cloud.settings.reach;
            card = card
                .push(w::property_row(
                    look,
                    l.text("Een foto kleurt punten tot", "A photo colours points up to"),
                    w::select(look, &REACHES[..], Some(crate::Amount(reach, "m")), move |a: crate::Amount| go(Event::Set(crate::Setting::Reach(a.0))), D::Compact),
                ))
                .push(w::button(look, l.text("Punten met fotokleur exporteren…", "Export points in photo colour…"), K::Secondary, D::Compact, None, (!self.meshing).then(|| go(Event::Export(crate::Export::Photos)))));
        }
        let picked = self.cloud.stations.picked.as_ref().filter(|(file, _)| *file == cloud.file).map(|(_, i)| *i);
        let mut list = column![].spacing(2);
        for (i, station) in found.list.iter().enumerate().take(200) {
            let photos = photos_of(found, i).len();
            let label = if photos > 0 { format!("{} ({})", station.name, l.text("{n} foto's", "{n} photos").replace("{n}", &photos.to_string())) } else { station.name.clone() };
            let kind = if picked == Some(i) { K::Secondary } else { K::Quiet };
            list = list.push(
                iced::widget::button(iced::widget::text(label).size(look.text.body))
                    .padding([3, 8])
                    .width(Length::Fill)
                    .style(move |_, status| w::button_style(look, kind, status))
                    .on_press(go(Event::StationPick(i))),
            );
        }
        card = card.push(list);
        if found.list.len() > 200 {
            card = card.push(w::secondary(look, l.text("Alleen de eerste 200 scanposities staan in de lijst.", "Only the first 200 stations are listed.")));
        }
        card = card.push(w::secondary(look, l.text("Een scanpositie kiezen zet de camera erheen.", "Picking a station puts the camera there.")));
        if let Some(photo) = self.cloud.stations.photo.as_ref().filter(|p| Some((&p.file, p.station)) == picked.map(|i| (&cloud.file, i))) {
            let caption = l.text("Foto {i} van {n}", "Photo {i} of {n}").replace("{i}", &(photo.index + 1).to_string()).replace("{n}", &photo.of.to_string());
            card = card.push(iced::widget::image(photo.handle.clone()).width(Length::Fill));
            card = card.push(w::secondary(look, caption));
            if photo.of > 1 {
                card = card.push(
                    row![
                        w::button(look, l.text("Vorige foto", "Previous photo"), K::Quiet, D::Compact, None, Some(go(Event::StationPhoto(-1)))),
                        w::button(look, l.text("Volgende foto", "Next photo"), K::Quiet, D::Compact, None, Some(go(Event::StationPhoto(1)))),
                    ]
                    .spacing(4),
                );
            }
        } else if picked.is_some_and(|i| photos_of(found, i).is_empty()) {
            card = card.push(w::secondary(look, l.text("Bij deze scanpositie hoort geen foto.", "This station has no photo.")));
        }
        card.width(Length::Fill).into()
    }
}

/// What a file says, with its failure said in a line.
fn read_found(file: &Path) -> Result<Found, String> {
    read(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use e57::{E57Writer, ImageFormat, PinholeImageProperties, Quaternion, Record, RecordValue, Transform, Translation};

    const FIRST: &str = "{00000000-0000-4000-8000-000000000201}";
    const SECOND: &str = "{00000000-0000-4000-8000-000000000202}";
    const JPEG: &[u8] = b"stand-in for a stored photo";

    fn pose(position: [f64; 3]) -> Transform {
        Transform { rotation: Quaternion { w: 1.0, x: 0.0, y: 0.0, z: 0.0 }, translation: Translation { x: position[0], y: position[1], z: position[2] } }
    }

    /// Two scans, each a station with a name: the first with one photo, the second with two.
    fn write_two_stations(path: &Path) {
        let mut writer = E57Writer::from_file(path, "{00000000-0000-4000-8000-000000000100}").unwrap();
        for (guid, name, at) in [(FIRST, "Hal", [10.0, 20.0, 3.0]), (SECOND, "Kantoor", [30.0, 20.0, 3.0])] {
            let mut scan = writer.add_pointcloud(guid, vec![Record::CARTESIAN_X_F64, Record::CARTESIAN_Y_F64, Record::CARTESIAN_Z_F64]).unwrap();
            scan.set_name(Some(name.into()));
            scan.set_transform(Some(pose(at)));
            for k in 0..4 {
                scan.add_point(vec![RecordValue::Double(at[0] + f64::from(k)), RecordValue::Double(at[1]), RecordValue::Double(at[2])]).unwrap();
            }
            scan.finalize().unwrap();
        }
        for (n, (guid, at)) in [(FIRST, [10.0, 20.0, 3.0]), (SECOND, [30.0, 20.0, 3.0]), (SECOND, [30.0, 20.0, 3.0])].into_iter().enumerate() {
            let mut image = writer.add_image(&format!("{{00000000-0000-4000-8000-0000000003{n:02}}}")).unwrap();
            image.set_transform(pose(at));
            image.set_pointcloud_guid(guid);
            image
                .add_pinhole(ImageFormat::Jpeg, &mut &JPEG[..], PinholeImageProperties { width: 64, height: 64, focal_length: 0.002, pixel_width: 0.000_002, pixel_height: 0.000_002, principal_x: 31.5, principal_y: 31.5 }, None)
                .unwrap();
            image.finalize().unwrap();
        }
        writer.finalize().unwrap();
    }

    #[test]
    fn an_e57_file_gives_its_stations_by_name_and_place_and_the_photos_of_each() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("two.e57");
        write_two_stations(&file);
        let found = read(&file).unwrap();
        let named: Vec<(&str, [f64; 3])> = found.list.iter().map(|s| (s.name.as_str(), s.position)).collect();
        assert_eq!(named, vec![("Hal", [10.0, 20.0, 3.0]), ("Kantoor", [30.0, 20.0, 3.0])]);
        assert_eq!(photos_of(&found, 0).len(), 1);
        assert_eq!(photos_of(&found, 1).len(), 2);
        assert!(photos_of(&found, 2).is_empty());
        // the bytes of a photo are the ones that were stored
        assert_eq!(photo_bytes(&file, &found, photos_of(&found, 1)[1]).unwrap(), JPEG);
    }

    #[test]
    fn a_format_without_scanner_positions_gives_no_stations() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("flat.xyz");
        std::fs::write(&file, "0 0 0\n1 1 1\n").unwrap();
        let found = read(&file).unwrap();
        assert!(found.list.is_empty() && found.images.is_empty() && found.panoramas.is_empty());
    }

    #[test]
    fn a_photo_asked_for_that_is_not_there_is_an_error_not_a_panic() {
        assert!(photo_bytes(Path::new("none.e57"), &Found::default(), PhotoRef::Image(3)).is_err());
        assert!(photo_bytes(Path::new("none.e57"), &Found::default(), PhotoRef::Panorama(0)).is_err());
    }
}
