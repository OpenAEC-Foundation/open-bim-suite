//! Pictures of a cloud: the cloud seen from above as a PNG with a world file, and a mesh with
//! its colours painted on a texture.
//!
//! The picture shows, in every pixel, the highest point that falls in it in its own colour, or
//! grey by its height when the cloud has no colours; what no point falls in stays clear. The
//! world file beside it (`.pgw`) puts the picture where the cloud lies, in the coordinates of
//! the cloud's file. With the section box on, the picture covers the box and the points in it.
//! The texture is the atlas the library paints from the colours of the mesh's vertices.

use crate::app::widgets::generated_language;
use crate::app::{App, Message};
use crate::cloud_ortho::{self, Grid};
use crate::{Event, Export, PointcloudExt, Typed};
use iced::widget::column;
use iced::{Element, Length};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;
use pointcloud_core::ops;
use pointcloud_core::{LoadError, OrientedBox, Point};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

fn name_of(file: &Path) -> String {
    file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn going(stop: &AtomicBool) -> Result<(), LoadError> {
    match stop.load(Ordering::Relaxed) {
        true => Err(LoadError::Cancelled),
        false => Ok(()),
    }
}

/// The colour a point shows: its own, else grey from dark (the lowest) to white (the highest).
fn colour_of(point: &Point, low: f64, high: f64) -> [u8; 3] {
    point.rgb.unwrap_or_else(|| {
        let t = if high > low { ((point.xyz[2] - low) / (high - low)).clamp(0.0, 1.0) } else { 1.0 };
        [(60.0 + 195.0 * t).round() as u8; 3]
    })
}

/// The size of a pixel as typed, the Dutch or the English way: `None` when it is empty or not more
/// than zero.
pub fn pixel_of(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|p| p.is_finite() && *p > 0.0)
}

/// Where the world file of `picture` goes: beside it, with the extension `pgw`.
pub fn world_file_of(picture: &Path) -> PathBuf {
    picture.with_extension("pgw")
}

/// The area to take a picture of: the cloud's, cut to the section box when there is one.
fn area(bounds: pointcloud_core::Bounds, section: Option<OrientedBox>) -> Option<([f64; 2], [f64; 2])> {
    let (mut min, mut max) = ([bounds.min[0], bounds.min[1]], [bounds.max[0], bounds.max[1]]);
    if let Some(section) = section {
        let cut = section.aabb();
        for k in 0..2 {
            min[k] = min[k].max(cut.min[k]);
            max[k] = max[k].min(cut.max[k]);
        }
    }
    (min[0] <= max[0] && min[1] <= max[1]).then_some((min, max))
}

/// Writes the picture of `file` seen from above to `to` (a PNG) and its world file beside it.
/// `pixel` is the size of a pixel in metres, or `None` for one that makes the longer side about
/// 4096 pixels.
pub fn export_top(file: &Path, to: &Path, pixel: Option<f64>, section: Option<OrientedBox>, stop: &AtomicBool) -> Result<String, String> {
    let start = Instant::now();
    let l = generated_language();
    let say = |e: LoadError| format!("Cannot write {}: {e}", name_of(to));
    let keep_going = || going(stop);
    let cloud = ops::open_source(file, &keep_going).map_err(say)?;
    let Some((min, max)) = area(cloud.bounds, section) else {
        return Err(l.text("Geen punten in de doorsnedebox", "No points in the section box").to_string());
    };
    let pixel = pixel.unwrap_or_else(|| cloud_ortho::auto_pixel(min, max));
    let mut grid = Grid::new(min, max, pixel)?;
    let (low, high) = (cloud.bounds.min[2], cloud.bounds.max[2]);
    let mut seen = 0u64;
    pointcloud_core::visit_points(file, &mut |point: Point| {
        seen += 1;
        if seen % 65_536 == 0 {
            going(stop)?;
        }
        if section.is_none_or(|s| s.contains(point.xyz)) {
            grid.add(point.xyz[0], point.xyz[1], point.xyz[2], colour_of(&point, low, high));
        }
        Ok(())
    })
    .map_err(say)?;
    going(stop).map_err(say)?;
    let picture = grid.png()?;
    std::fs::write(to, picture).map_err(|e| format!("Cannot write {}: {e}", name_of(to)))?;
    let world = world_file_of(to);
    std::fs::write(&world, grid.world_file()).map_err(|e| format!("Cannot write {}: {e}", name_of(&world)))?;
    Ok(l
        .text("{name} geschreven met {world}: {w} × {h} pixels van {pixel} m, {filled} met een punt, in {s} s", "Wrote {name} with {world}: {w} × {h} pixels of {pixel} m, {filled} with a point, in {s} s")
        .replace("{name}", &name_of(to))
        .replace("{world}", &name_of(&world))
        .replace("{w}", &grid.width.to_string())
        .replace("{h}", &grid.height.to_string())
        .replace("{pixel}", &format!("{pixel}"))
        .replace("{filled}", &crate::grouped(grid.filled() as u64))
        .replace("{s}", &format!("{:.1}", start.elapsed().as_secs_f32())))
}

/// Writes the mesh in the OBJ file `mesh` as an OBJ with texture coordinates, a material file and
/// PNG pages of its colours, to `to` (a new `.obj` name).
pub fn export_texture(mesh: &Path, to: &Path, stop: &AtomicBool) -> Result<String, String> {
    let start = Instant::now();
    let l = generated_language();
    let say = |e: LoadError| format!("Cannot write {}: {e}", name_of(to));
    let geometry = pointcloud_core::read_obj_mesh(mesh).map_err(say)?;
    if geometry.colors.is_none() {
        return Err(l.text("De mesh heeft geen kleuren om als textuur te schrijven", "The mesh has no colours to write as a texture").to_string());
    }
    let report = pointcloud_core::write_colored_obj_atlas(&geometry, to, pointcloud_core::AtlasOptions::default(), &|| stop.load(Ordering::Relaxed), &mut |_, _| {}).map_err(say)?;
    Ok(l
        .text("{name} geschreven met textuur: {n} driehoeken op {pages} pagina's, in {s} s", "Wrote {name} with texture: {n} triangles on {pages} pages, in {s} s")
        .replace("{name}", &name_of(to))
        .replace("{n}", &crate::grouped(report.triangles as u64))
        .replace("{pages}", &report.pages.to_string())
        .replace("{s}", &format!("{:.1}", start.elapsed().as_secs_f32())))
}

#[easy_ext::ext(OrthoExt)]
pub impl App {
    /// The pictures in the right pane: the cloud from above with its world file, and the mesh
    /// with its texture.
    fn pictures_card(&self, look: Look, l: Language) -> Element<'_, Message> {
        let go = |e: Event| Message::Pointcloud(e);
        let open = self.cloud_file().is_some() && !self.meshing;
        let mut card = column![w::mono_label(look, l.text("Afbeeldingen", "Pictures"))].spacing(6);
        card = card.push(w::secondary(
            look,
            l.text(
                "De wolk van boven gezien als PNG met een wereldbestand (pgw), zodat een kaart- of CAD-programma hem op zijn plaats zet. Elke pixel toont het hoogste punt in zijn eigen kleur; de doorsnedebox begrenst het beeld.",
                "The cloud seen from above as a PNG with a world file (pgw), so a map or CAD program puts it in place. Every pixel shows the highest point in its own colour; the section box limits the picture.",
            ),
        ));
        card = card.push(w::property_row(
            look,
            l.text("Pixelgrootte (m), leeg is automatisch", "Pixel size (m), empty is automatic"),
            w::text_field(look, "auto", &self.cloud.ortho_pixel, Some(move |t: String| go(Event::Type(Typed::Pixel, t))), D::Compact, None),
        ));
        card = card.push(w::button(look, l.text("Bovenaanzicht exporteren…", "Export top view…"), K::Secondary, D::Compact, None, open.then(|| go(Event::Export(Export::Ortho)))));
        card = card.push(w::button(look, l.text("Mesh met textuur exporteren…", "Export mesh with texture…"), K::Secondary, D::Compact, None, (open && self.cloud.last.is_some()).then(|| go(Event::Export(Export::Texture)))));
        card.width(Length::Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pointcloud_core::Bounds;

    /// A block of 20 by 20 by 3 points 0.5 apart as an ASCII PLY, at survey coordinates, in
    /// colour: the red grows with x and the top layer is blue.
    fn write_block(path: &Path) {
        let mut text = String::from("ply\nformat ascii 1.0\nelement vertex 1200\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n");
        for x in 0..20 {
            for y in 0..20 {
                for z in 0..3 {
                    let (green, blue) = if z == 2 { (0, 200) } else { (50, 0) };
                    text.push_str(&format!("{} {} {} {} {green} {blue}\n", 155_000.0 + f64::from(x) * 0.5, 463_000.0 + f64::from(y) * 0.5, f64::from(z) * 0.5, x * 10));
                }
            }
        }
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_cloud_seen_from_above_is_a_picture_of_its_highest_points_with_a_world_file() {
        let folder = tempfile::tempdir().unwrap();
        let (file, to) = (folder.path().join("block.ply"), folder.path().join("block-top.png"));
        write_block(&file);
        let said = export_top(&file, &to, Some(0.5), None, &AtomicBool::new(false)).unwrap();
        assert!(said.contains("block-top.png") && said.contains("block-top.pgw"), "{said}");
        let picture = image::open(&to).unwrap().to_rgba8();
        assert_eq!((picture.width(), picture.height()), (20, 20));
        // the top layer shows: blue, and red by x
        assert_eq!(picture.get_pixel(3, 5).0, [30, 0, 200, 255]);
        assert_eq!(picture.get_pixel(19, 19).0, [190, 0, 200, 255]);
        // the world file puts the middle of the upper-left pixel at the highest y, the lowest x
        let world: Vec<f64> = std::fs::read_to_string(world_file_of(&to)).unwrap().lines().map(|l| l.parse().unwrap()).collect();
        assert_eq!(world, vec![0.5, 0.0, 0.0, -0.5, 155_000.25, 463_009.75 + 0.0]);
    }

    #[test]
    fn the_section_box_cuts_the_picture_to_its_points() {
        let folder = tempfile::tempdir().unwrap();
        let (file, to) = (folder.path().join("block.ply"), folder.path().join("part.png"));
        write_block(&file);
        let part = OrientedBox::new(Bounds { min: [155_000.0, 463_000.0, -1.0], max: [155_004.75, 463_009.75, 5.0] }, 0.0);
        export_top(&file, &to, Some(0.5), Some(part), &AtomicBool::new(false)).unwrap();
        let picture = image::open(&to).unwrap().to_rgba8();
        assert_eq!((picture.width(), picture.height()), (10, 20));
        // a box that holds none of the cloud makes no picture
        let away = OrientedBox::new(Bounds { min: [0.0, 0.0, 0.0], max: [1.0, 1.0, 1.0] }, 0.0);
        let none = folder.path().join("none.png");
        assert!(export_top(&file, &none, Some(0.5), Some(away), &AtomicBool::new(false)).is_err());
        assert!(!none.exists());
    }

    #[test]
    fn a_stopped_export_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let (file, to) = (folder.path().join("block.ply"), folder.path().join("stopped.png"));
        write_block(&file);
        assert!(export_top(&file, &to, Some(0.5), None, &AtomicBool::new(true)).is_err());
        assert!(!to.exists() && !world_file_of(&to).exists());
    }

    #[test]
    fn a_pixel_size_is_typed_with_a_comma_or_a_point_and_nothing_else_means_the_automatic_size() {
        assert_eq!(pixel_of("0,05"), Some(0.05));
        assert_eq!(pixel_of(" 0.25 "), Some(0.25));
        assert_eq!((pixel_of(""), pixel_of("0"), pixel_of("-1"), pixel_of("abc")), (None, None, None, None));
    }

    #[test]
    fn points_without_colour_show_grey_by_their_height() {
        let low = Point { xyz: [0.0, 0.0, 0.0], rgb: None, intensity: None, classification: None };
        let high = Point { xyz: [0.0, 0.0, 10.0], ..low };
        assert_eq!(colour_of(&low, 0.0, 10.0), [60; 3]);
        assert_eq!(colour_of(&high, 0.0, 10.0), [255; 3]);
        assert_eq!(colour_of(&Point { rgb: Some([1, 2, 3]), ..low }, 0.0, 10.0), [1, 2, 3]);
    }

    #[test]
    fn a_coloured_mesh_is_written_with_its_texture_and_one_without_colours_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mesh = pointcloud_core::MeshGeometry {
            vertices: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            colors: Some(vec![[255, 0, 0], [0, 255, 0], [0, 0, 255]]),
            normals: None,
        };
        let (source, to) = (folder.path().join("mesh.obj"), folder.path().join("textured.obj"));
        pointcloud_core::write_obj_mesh(&mesh, &source, &[]).unwrap();
        let said = export_texture(&source, &to, &AtomicBool::new(false)).unwrap();
        assert!(said.contains("textured.obj"), "{said}");
        let written: Vec<String> = std::fs::read_dir(folder.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(written.iter().any(|n| n.ends_with(".mtl")) && written.iter().any(|n| n.ends_with(".png")), "{written:?}");
        // without colours there is nothing to paint
        let plain = pointcloud_core::MeshGeometry { colors: None, ..mesh };
        let (bare, to) = (folder.path().join("bare.obj"), folder.path().join("bare-textured.obj"));
        pointcloud_core::write_obj_mesh(&plain, &bare, &[]).unwrap();
        assert!(export_texture(&bare, &to, &AtomicBool::new(false)).is_err());
        assert!(!to.exists());
    }
}
