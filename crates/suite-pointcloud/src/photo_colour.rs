//! The points of a scan in the colour of the photos taken with it: many scanners measure without
//! colour and take photos beside it. The library finds of every point the photos that see it and
//! that nothing of the cloud stands before; the coloured cloud goes to a file of its own.

use crate::stations::{photo_bytes, photos_of};
use crate::{file_name, going, grouped, Found, PhotoRef, Source};
use pointcloud_core::photo_colour::{colour_from_photos, PhotoColourConfig, PhotoPixels, PointColours};
use pointcloud_core::region_source::{RegionSource, EVERYWHERE};
use pointcloud_core::{ops, FilePhoto, LoadError, OrientedBox};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// All the photos of a file that have a place: the panoramas, then the pinhole photos.
fn photos(found: &Found) -> Vec<(PhotoRef, FilePhoto)> {
    let panoramas = found.panoramas.iter().enumerate().map(|(i, photo)| (PhotoRef::Panorama(i), photo.clone()));
    let images = found.images.iter().enumerate().map(|(i, photo)| (PhotoRef::Image(i), photo.as_file_photo()));
    panoramas.chain(images).collect()
}

/// Whether the file of a cloud has photos to take colours from.
pub fn has_photos(found: &Found) -> bool {
    !found.panoramas.is_empty() || !found.images.is_empty() || (0..found.list.len()).any(|k| !photos_of(found, k).is_empty())
}

/// Writes the points of `cloud` to `to`, in the format its extension names, each in the colour of
/// the photos that see it from at most `reach` metres; a point no photo sees keeps the colour it
/// has. With a `section` only the points in it are coloured and written.
pub fn export(cloud: &Source, to: &Path, reach: u16, section: Option<OrientedBox>, stop: &AtomicBool) -> Result<String, String> {
    let start = Instant::now();
    let l = crate::app::widgets::generated_language();
    let name = file_name(&cloud.file);
    let say = |e: LoadError| l.text("Kan {name} niet kleuren: {e}", "Cannot colour {name}: {e}").replace("{name}", &name).replace("{e}", &e.to_string());
    let format = ops::export_format_for_path(to).ok_or_else(|| format!("Cannot write {}: not a point cloud format", file_name(to)))?;
    let found = crate::stations::read(&cloud.file)?;
    let (refs, photos): (Vec<PhotoRef>, Vec<FilePhoto>) = photos(&found).into_iter().unzip();
    if photos.is_empty() {
        return Err(l.text("{name} heeft geen foto's met een plaats.", "{name} has no photos with a place.").replace("{name}", &name));
    }
    let keep_going = || going(stop);
    let mut points = ops::open_source(&cloud.file, &keep_going).map_err(say)?;
    // what stands before a point is found through an index of the cloud on disk
    let index = ops::build_index(&points, &ops::IndexOptions::default(), &mut |_| keep_going()).map_err(say)?;
    let inside = |p: &pointcloud_core::Point| section.is_none_or(|b| b.contains(p.xyz));
    let decode = |k: usize| -> Result<PhotoPixels, LoadError> {
        let bytes = photo_bytes(&cloud.file, &found, refs[k]).map_err(LoadError::InvalidData)?;
        let picture = image::load_from_memory(&bytes).map_err(|e| LoadError::InvalidData(e.to_string()))?.into_rgba8();
        Ok(PhotoPixels { width: picture.width(), height: picture.height(), rgba: picture.into_raw() })
    };
    let mut colours = PointColours::new(points.total_points);
    let done = colour_from_photos(
        RegionSource::new(&points, Some(&index), Default::default()),
        section.map_or(EVERYWHERE, |b| b.aabb()),
        &|_: usize, _: u64, p: &pointcloud_core::Point| inside(p),
        &photos,
        &decode,
        &PhotoColourConfig { max_distance: reach as f64, ..Default::default() },
        &mut |_| keep_going(),
        &mut |part: &[(u64, [u8; 3])]| {
            part.iter().for_each(|&(point, rgb)| colours.set(point, rgb));
            Ok(())
        },
        &|| stop.load(Ordering::Relaxed),
    )
    .map_err(say)?;
    if done.seen == 0 {
        return Err(l.text("Geen foto van {name} ziet een punt binnen {m} m.", "No photo of {name} sees a point within {m} m.").replace("{name}", &name).replace("{m}", &reach.to_string()));
    }
    // (a scan without colour has them now: without this the file would have no place for them)
    points.has_rgb = true;
    let written = pointcloud_core::export_map_auto_count(&points, to, format, |at, mut p| {
        if !inside(&p) {
            return None;
        }
        if let Some(rgb) = colours.get(at) {
            p.rgb = Some(rgb);
        }
        Some(p)
    })
    .map_err(say)?;
    Ok(l.text("{file} geschreven: {n} punten, {c} gekleurd uit {f} foto's, in {s} s", "Wrote {file}: {n} points, {c} coloured from {f} photos, in {s} s")
        .replace("{file}", &file_name(to))
        .replace("{n}", &grouped(written))
        .replace("{c}", &grouped(done.seen))
        .replace("{f}", &done.photos_used.to_string())
        .replace("{s}", &format!("{:.1}", start.elapsed().as_secs_f32())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use e57::{E57Writer, ImageFormat, PinholeImageProperties, Quaternion, Record, RecordValue, Transform, Translation};

    /// A floor of 2 by 2 m, without colour, scanned from 3 m above it with one red photo straight
    /// down that sees the middle of it.
    fn write_scan(file: &Path) {
        let pose = || Transform { rotation: Quaternion { w: 1.0, x: 0.0, y: 0.0, z: 0.0 }, translation: Translation { x: 0.0, y: 0.0, z: 3.0 } };
        let mut writer = E57Writer::from_file(file, "{00000000-0000-4000-8000-000000000100}").unwrap();
        let guid = "{00000000-0000-4000-8000-000000000201}";
        let mut scan = writer.add_pointcloud(guid, vec![Record::CARTESIAN_X_F64, Record::CARTESIAN_Y_F64, Record::CARTESIAN_Z_F64]).unwrap();
        scan.set_name(Some("Hall".into()));
        scan.set_transform(Some(pose()));
        for x in -20..=20 {
            for y in -20..=20 {
                scan.add_point(vec![RecordValue::Double(f64::from(x) * 0.05), RecordValue::Double(f64::from(y) * 0.05), RecordValue::Double(-3.0)]).unwrap();
            }
        }
        scan.finalize().unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(64, 64, image::Rgb([200, 10, 20])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let mut photo = writer.add_image("{00000000-0000-4000-8000-000000000301}").unwrap();
        photo.set_transform(pose());
        photo.set_pointcloud_guid(guid);
        // a field of view of half a metre to every side of the middle, at the floor
        photo
            .add_pinhole(ImageFormat::Png, &mut &png.into_inner()[..], PinholeImageProperties { width: 64, height: 64, focal_length: 0.192, pixel_width: 0.001, pixel_height: 0.001, principal_x: 31.5, principal_y: 31.5 }, None)
            .unwrap();
        photo.finalize().unwrap();
        writer.finalize().unwrap();
    }

    #[test]
    fn points_take_the_colour_of_the_photo_that_sees_them() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("floor.e57");
        write_scan(&file);
        let cloud = Source { file, origin: [0.0; 3] };
        let to = folder.path().join("coloured.ply");
        let said = export(&cloud, &to, 20, None, &AtomicBool::new(false)).unwrap();
        let points = pointcloud_core::open(&to, 10_000).unwrap();
        assert_eq!(points.total_points, 41 * 41, "{said}");
        let near = |rgb: Option<[u8; 3]>| rgb.is_some_and(|c| c[0].abs_diff(200) < 6 && c[1].abs_diff(10) < 6 && c[2].abs_diff(20) < 6);
        let at = |x: f64, y: f64| points.points.iter().find(|p| (p.xyz[0] - x).abs() < 0.01 && (p.xyz[1] - y).abs() < 0.01).unwrap().rgb;
        assert!(near(at(0.0, 0.0)) && near(at(0.3, -0.3)), "{:?}", at(0.0, 0.0));
        assert!(!near(at(1.0, 1.0)), "outside the photo");
        // out of reach of the photo there is nothing to colour, and no file
        let none = folder.path().join("none.ply");
        assert!(export(&cloud, &none, 1, None, &AtomicBool::new(false)).is_err() && !none.exists());
    }

    #[test]
    fn a_file_without_photos_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("flat.xyz");
        std::fs::write(&file, "0 0 0\n1 1 1\n").unwrap();
        assert!(!has_photos(&crate::stations::read(&file).unwrap()));
        assert!(export(&Source { file, origin: [0.0; 3] }, &folder.path().join("to.ply"), 20, None, &AtomicBool::new(false)).is_err());
    }
}
