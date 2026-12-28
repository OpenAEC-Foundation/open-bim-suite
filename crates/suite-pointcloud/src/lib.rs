//! The Pointcloud product: what it does with an open point cloud beyond showing it.
//!
//! Every job works on the file of the cloud, not on the thinned points the view shows: the
//! library of Open Pointcloud Studio (`pointcloud-core`) reads the whole source. What a job makes
//! is in the coordinates of that file; a mesh is shown over the cloud in a copy moved to where
//! the view draws the cloud.
//!
//! - **Terrain mesh**: a surface over the points seen from above (ground, a site, a roof plane);
//!   no walls or overhangs.
//! - **Surface mesh**: a surface through the points in all directions (walls, ceilings, objects).
//! - **Closed mesh**: a surface fitted to the points voxel by voxel, with small gaps closed and
//!   flat parts simplified; the slowest and the best for buildings.
//! - **Faces**: the flat faces of walls, floors, ceilings and roofs and the round columns and
//!   pipes the points show, each as a face of its own in the colour of its kind.
//! - **Export of the points**: all of them, a share of them, or those in the section box, as LAS,
//!   LAZ, E57, PLY, XYZ, PTS or CSV.
//! - **Export of the mesh** made last: OBJ, PLY, STL, DXF, DWG or IFC.
//! - **Section drawing**: the points in a slab at a face of the section box, as DXF or DWG.
//! - **Drawing view**: that slab as a view in a tab of its own, with its box as its crop.
//! - **Index on disk**: an octree of a large cloud, made once and found again; the cloud is then read
//!   again in the detail the view needs.
//! - **Details**: what the file holds (points, extent, attributes, scanner stations).
//! - **Scanner stations**: where the scanner stood (E57 files), shown in the 3D view and in a list in
//!   the right pane; picking one puts the camera there and shows its photo when the file has one.
//!
//! The section box, when on, limits the meshes, the export of the points and the drawing.

pub mod bag;
pub mod drawing_view;
pub mod index;
pub mod ortho;
pub mod pane;
pub mod photo_colour;
pub mod points;
pub mod register;
pub mod scan_project;
pub mod stations;

// the core of the application, under the paths the code of the product has always used
use suite_app::*;


use crate::app::{App, Message, Status};
use crate::loaders;
use crate::section::SectionBox;
use iced::widget::{column, row};
use iced::{Element, Task};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;
use pointcloud_core::ops;
use pointcloud_core::{Bounds, LoadError, OrientedBox};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// The sizes a point is drawn at (pixels), from small to large.
pub const POINT_SIZES: [f32; 6] = [1.0, 1.5, 2.5, 4.0, 6.0, 9.0];

pub use crate::app::kinds::pointcloud::base::Mesh;

pub use crate::app::kinds::pointcloud::base::View;

pub use crate::app::kinds::pointcloud::base::Vertices;

pub use crate::app::kinds::pointcloud::base::Voxel;

/// A width in centimetres in a list of choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Width(pub u16);

pub use crate::app::kinds::pointcloud::base::Share;

const VERTICES: [Vertices; 6] = [Vertices(25_000), Vertices(50_000), Vertices(100_000), Vertices(250_000), Vertices(500_000), Vertices(1_000_000)];
const VOXELS: [Voxel; 6] = [Voxel(None), Voxel(Some(10)), Voxel(Some(20)), Voxel(Some(30)), Voxel(Some(50)), Voxel(Some(100))];
const HOLES: [Width; 6] = [Width(0), Width(10), Width(25), Width(50), Width(100), Width(200)];
const NEIGHBORS: [Vertices; 6] = [Vertices(6), Vertices(8), Vertices(12), Vertices(16), Vertices(24), Vertices(32)];
const EDGES: [Vertices; 5] = [Vertices(2), Vertices(3), Vertices(4), Vertices(6), Vertices(8)];
const SLABS: [Width; 7] = [Width(1), Width(2), Width(5), Width(10), Width(20), Width(50), Width(100)];
const SHARES: [Share; 6] = [Share(100), Share(50), Share(25), Share(10), Share(5), Share(1)];

impl std::fmt::Display for Width {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            cm if cm >= 100 => write!(f, "{} m", cm / 100),
            cm => write!(f, "{cm} cm"),
        }
    }
}

pub use crate::app::kinds::pointcloud::base::grouped;

pub use crate::app::kinds::pointcloud::base::{Faces, MeshSteps, Settings};

/// A choice of one of the settings of the search for faces: the number and what follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amount(pub u16, pub &'static str);

impl std::fmt::Display for Amount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.1 {
            // the least face is kept in square decimetres
            "m²" => write!(f, "{:.2} m²", self.0 as f32 / 100.0),
            unit => write!(f, "{} {unit}", self.0),
        }
    }
}

const FACE_DISTANCES: [Amount; 6] = [Amount(5, "mm"), Amount(10, "mm"), Amount(20, "mm"), Amount(30, "mm"), Amount(50, "mm"), Amount(100, "mm")];
const FACE_ANGLES: [Amount; 5] = [Amount(5, "°"), Amount(10, "°"), Amount(15, "°"), Amount(20, "°"), Amount(30, "°")];
const FACE_AREAS: [Amount; 6] = [Amount(5, "m²"), Amount(10, "m²"), Amount(25, "m²"), Amount(50, "m²"), Amount(100, "m²"), Amount(400, "m²")];
const FACE_VOXELS: [Amount; 5] = [Amount(10, "mm"), Amount(20, "mm"), Amount(30, "mm"), Amount(50, "mm"), Amount(100, "mm")];

/// The settings of the search for faces as the library takes them.
fn face_config(faces: Faces) -> pointcloud_core::surfaces::SurfaceDetectConfig {
    pointcloud_core::surfaces::SurfaceDetectConfig {
        distance_tolerance: faces.distance as f64 / 1000.0,
        angle_tolerance_deg: faces.angle as f64,
        min_region_area: faces.area as f64 / 100.0,
        voxel_size: faces.voxel as f64 / 1000.0,
        detect_cylinders: faces.cylinders,
        ..Default::default()
    }
}

pub use crate::app::kinds::pointcloud::base::Setting;

pub use crate::app::kinds::pointcloud::base::Details;

pub use crate::app::kinds::pointcloud::base::Meshed;

#[easy_ext::ext(MeshedExt)]
pub impl Meshed {
    /// The figures of the mesh in a line.
    fn figures(&self) -> String {
        if let Some([walls, floors, ceilings, sloped, cylinders]) = self.faces {
            return format!("{walls} walls, {floors} floors, {ceilings} ceilings, {sloped} sloped faces, {cylinders} cylinders");
        }
        let mut text = format!("{} vertices, {} triangles, {} open edges, {} parts", grouped(self.vertices as u64), grouped(self.triangles as u64), grouped(self.open_edges), self.parts);
        if let Some((mean, most)) = self.deviation {
            text.push_str(&format!(", deviation {:.1} mm (95 %: {:.1} mm)", mean * 1000.0, most * 1000.0));
        }
        text
    }
}

pub use crate::app::kinds::pointcloud::base::Export;

pub use crate::app::kinds::pointcloud::base::Done;

pub use crate::app::kinds::pointcloud::base::State;

pub use crate::app::kinds::pointcloud::base::Event;

pub use crate::app::kinds::pointcloud::base::{Pick, Points, Typed};

pub use crate::app::common::cloud_points::PICKED;

pub use crate::points::PointsExt;

pub use crate::app::kinds::pointcloud::base::{Detailed, Found, IndexInfo, Indexed, Photo, PhotoRef, Stations};

pub use crate::index::IndexExt;

pub use crate::ortho::OrthoExt;

pub use crate::register::RegisterExt;

pub use crate::bag::BuildingsExt;

pub use crate::cloud_register::Rigid;

pub use crate::app::kinds::pointcloud::base::{Fit, Register};

pub use crate::app::kinds::pointcloud::base::BagLod;

pub use crate::pane::PaneExt;

pub use crate::drawing_view::DrawingViewExt;

/// The photos a scanner took, as the library describes them.
pub use pointcloud_core::{ScanImage, ScanImageFormat};

pub use crate::stations::StationsExt;

/// The cloud a job works on: its file, and where the view draws the origin of that file
/// (the loader moves a cloud with survey coordinates to a local origin).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub file: PathBuf,
    pub origin: [f64; 3],
}

#[easy_ext::ext(PointcloudExt)]
pub impl App {
    /// A scan project file or a folder of scans: the scans it lists or holds are opened one after
    /// another. `None` when `path` is neither (a folder that is a model of its own, such as a Tekla
    /// model folder, opens as that model).
    fn open_scan_project_impl(&mut self, path: &std::path::Path, add: bool) -> Option<Task<Message>> {
        if (path.is_dir() && !loaders::opens_folder(path)) || loaders::has_extension(path, &[scan_project::PROJECT_EXTENSION]) {
            let open: Vec<PathBuf> = if add { self.models.iter().map(|entry| entry.model.path.clone()).collect() } else { Vec::new() };
            let found = scan_project::expand(std::slice::from_ref(&path.to_path_buf()), &open);
            let mut scans = found.files.iter().cloned().map(loaders::Source::File);
            let Some(first) = scans.next() else {
                self.status = Status::Error(found.summary());
                return Some(Task::none());
            };
            self.add_queue.extend(scans);
            if found.has_notes() {
                eprintln!("{}", found.summary());
            }
            return Some(self.open(first, add));
        }
        None
    }

    /// A model finished loading: what the product reads of a cloud then (its scanner stations).
    fn cloud_loaded(&mut self) -> Task<Message> {
        self.read_stations()
    }

    /// The cloud the Pointcloud product works on: the model picked in the explorer when that is
    /// a cloud, else the first cloud of the project.
    fn cloud(&self) -> Option<Source> {
        let is_cloud = |m: &crate::model::Model| m.layers.iter().any(|l| l.points) && m.path.is_file();
        let picked = self.picked_model.and_then(|i| self.models.get(i)).map(|e| &e.model).filter(|m| is_cloud(m));
        let model = picked.or_else(|| self.models.iter().map(|e| &e.model).find(|m| is_cloud(m)))?;
        Some(Source { file: model.path.clone(), origin: origin_of(&model.project.info) })
    }

    /// The file of that cloud.
    fn cloud_file(&self) -> Option<PathBuf> {
        self.cloud().map(|c| c.file)
    }

    /// The section box, when on, in the coordinates of the cloud's file.
    fn cloud_box(&self, cloud: &Source) -> Option<OrientedBox> {
        self.active_section().map(|section| source_box(&section, cloud.origin))
    }

    /// Runs `job` on a thread of its own, with the switch that stops it.
    fn cloud_job(&mut self, saying: String, job: impl FnOnce(&AtomicBool) -> Result<Done, String> + Send + 'static) -> Task<Message> {
        self.meshing = true;
        self.status = Status::Loaded(saying);
        let stop = Arc::new(AtomicBool::new(false));
        self.cloud.stop = stop.clone();
        Task::perform(
            async move {
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(job(&stop));
                });
                rx.await.unwrap_or_else(|_| Err("the worker thread stopped".to_string()))
            },
            |done| Message::Pointcloud(Event::Done(done)),
        )
    }

    fn pointcloud_update(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::PointSize(larger) => {
                let at = POINT_SIZES.iter().position(|&s| s >= self.point_size).unwrap_or(POINT_SIZES.len() - 1);
                let next = if larger { (at + 1).min(POINT_SIZES.len() - 1) } else { at.saturating_sub(1) };
                self.point_size = POINT_SIZES[next];
            }
            Event::Set(setting) => {
                let s = &mut self.cloud.settings;
                match setting {
                    Setting::Vertices(n) => s.vertices = n,
                    Setting::Voxel(v) => s.voxel = v,
                    Setting::Hole(h) => s.hole = h,
                    Setting::Neighbors(n) => s.neighbors = n,
                    Setting::Edge(e) => s.edge = e,
                    Setting::Sample(p) => s.sample = p,
                    Setting::Share(p) => s.share = p,
                    Setting::View(v) => s.view = v,
                    Setting::Slab(cm) => s.slab = cm,
                    Setting::Lines(on) => s.lines = on,
                    Setting::Steps(steps) => self.cloud.steps = steps,
                    Setting::Faces(f) => s.faces = f,
                    Setting::Reach(m) => s.reach = m,
                }
            }
            Event::DrawingView => self.cloud_drawing_view(crate::app::widgets::generated_language()),
            Event::Inspect => {
                let Some(cloud) = self.cloud() else { return Task::none() };
                if self.cloud.details.as_ref().is_some_and(|(file, _)| *file == cloud.file) {
                    return Task::none();
                }
                let file = cloud.file.clone();
                return Task::perform(
                    async move {
                        let (tx, rx) = iced::futures::channel::oneshot::channel();
                        let read = file.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(details(&read));
                        });
                        (file, rx.await.unwrap_or_else(|_| Err("the worker thread stopped".to_string())))
                    },
                    |(file, details)| Message::Pointcloud(Event::Inspected(file, details)),
                );
            }
            Event::Inspected(file, details) => self.cloud.details = Some((file, details)),
            Event::Mesh(kind) => {
                let Some(cloud) = self.cloud().filter(|_| !self.meshing) else { return Task::none() };
                let (settings, section) = (self.cloud.settings, self.cloud_box(&cloud));
                let name = file_name(&cloud.file);
                return self.cloud_job(format!("Meshing {name}…"), move |stop| mesh(&cloud, kind, &settings, section, stop).map(Done::Meshed));
            }
            Event::Export(what) => {
                let Some(cloud) = self.cloud().filter(|_| !self.meshing) else { return Task::none() };
                let l = crate::app::widgets::generated_language();
                let stem = cloud.file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "cloud".to_string());
                let (title, name, filters): (&str, String, &[(&str, &[&str])]) = match what {
                    Export::Points => ("Export points", format!("{stem}.laz"), &[("LAZ", &["laz"]), ("LAS", &["las"]), ("E57", &["e57"]), ("PLY", &["ply"]), ("XYZ", &["xyz"]), ("PTS", &["pts"]), ("CSV", &["csv"])]),
                    Export::Photos => (l.text("Punten in de kleur van de foto's", "Points in the colour of the photos"), format!("{stem}-photos.laz"), &[("LAZ", &["laz"]), ("LAS", &["las"]), ("E57", &["e57"]), ("PLY", &["ply"]), ("XYZ", &["xyz"]), ("PTS", &["pts"]), ("CSV", &["csv"])]),
                    Export::Mesh => match &self.cloud.last {
                        Some(mesh) => ("Export mesh", file_name(&mesh.file), &[("OBJ", &["obj"]), ("PLY", &["ply"]), ("STL", &["stl"]), ("DXF", &["dxf"]), ("DWG", &["dwg"]), ("IFC", &["ifc"])]),
                        None => return Task::none(),
                    },
                    Export::Ortho => (l.text("Bovenaanzicht exporteren", "Export top view"), format!("{stem}-top.png"), &[("PNG", &["png"])]),
                    Export::Texture => match &self.cloud.last {
                        Some(mesh) => (l.text("Mesh met textuur exporteren", "Export mesh with texture"), format!("{}.obj", mesh.file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| stem.clone())), &[("OBJ", &["obj"])]),
                        None => return Task::none(),
                    },
                    Export::Faces => match self.cloud.last.as_ref().and_then(|mesh| mesh.faces_file.as_ref()) {
                        Some(file) => (l.text("Vlakken exporteren", "Export faces"), file_name(file), &[("JSON", &["json"])]),
                        None => return Task::none(),
                    },
                    Export::Drawing if self.active_section().is_some() => ("Export section drawing", format!("{stem}-section.dxf"), &[("DXF", &["dxf"]), ("DWG", &["dwg"])]),
                    Export::Drawing => return Task::none(),
                };
                let mut dialog = crate::app::dialog_beside(title, Some(&cloud.file)).set_file_name(name);
                for (name, extensions) in filters {
                    dialog = dialog.add_filter(*name, extensions);
                }
                return crate::app::ask_path(dialog, crate::app::Asked::Save, move |to| Message::Pointcloud(Event::ExportTo(what, to)));
            }
            Event::ExportTo(_, None) => {}
            Event::ExportTo(what, Some(to)) => {
                let Some(cloud) = self.cloud().filter(|_| !self.meshing) else { return Task::none() };
                let (settings, section) = (self.cloud.settings, self.cloud_box(&cloud));
                let saying = format!("Writing {}…", file_name(&to));
                match what {
                    Export::Points => return self.cloud_job(saying, move |stop| export_points(&cloud.file, &to, settings.share, section, stop).map(Done::Wrote)),
                    Export::Photos => return self.cloud_job(saying, move |stop| photo_colour::export(&cloud, &to, settings.reach, section, stop).map(Done::Wrote)),
                    Export::Mesh => {
                        if let Some(mesh) = self.cloud.last.clone() {
                            return self.cloud_job(saying, move |_| export_mesh(&mesh.source, &to).map(Done::Wrote));
                        }
                    }
                    Export::Ortho => {
                        let pixel = ortho::pixel_of(&self.cloud.ortho_pixel);
                        return self.cloud_job(saying, move |stop| ortho::export_top(&cloud.file, &to, pixel, section, stop).map(Done::Wrote));
                    }
                    Export::Texture => {
                        if let Some(mesh) = self.cloud.last.clone() {
                            return self.cloud_job(saying, move |stop| ortho::export_texture(&mesh.source, &to, stop).map(Done::Wrote));
                        }
                    }
                    Export::Faces => {
                        if let Some(file) = self.cloud.last.as_ref().and_then(|mesh| mesh.faces_file.clone()) {
                            return self.cloud_job(saying, move |_| export_faces(&file, &to).map(Done::Wrote));
                        }
                    }
                    Export::Drawing => {
                        if let Some(section) = section {
                            return self.cloud_job(saying, move |stop| drawing(&cloud.file, &to, section, &settings, stop).map(Done::Wrote));
                        }
                    }
                }
            }
            Event::Cancel => self.cloud.stop.store(true, Ordering::Relaxed),
            Event::Picking | Event::Pick(_) | Event::Delete | Event::Thin | Event::Type(..) | Event::Shift | Event::Scale => self.points_event(event),
            Event::Index | Event::Detail => return self.index_event(event),
            Event::BuildingsLod(_) | Event::Buildings => return self.buildings_event(event),
            Event::RegisterRole(..) | Event::RegisterPicking | Event::RegisterDelete(_) | Event::RegisterClear | Event::RegisterApply | Event::RegisterRefine => return self.register_event(event),
            Event::StationPhoto(_) | Event::StationPhotoRead(..) | Event::StationPick(_) | Event::StationMarks | Event::StationsRead(..) => return self.stations_event(event),
            Event::Done(done) => {
                self.meshing = false;
                match done {
                    Ok(Done::Meshed(mesh)) => {
                        self.status = Status::Loaded(format!("Meshed: {} in {:.1} s", mesh.figures(), mesh.seconds));
                        let file = mesh.file.clone();
                        self.cloud.last = Some(mesh);
                        return self.open(loaders::Source::File(file), true);
                    }
                    Ok(Done::Wrote(text)) => self.status = Status::Loaded(text),
                    Ok(done @ (Done::Indexed(_) | Done::Detailed(_))) => self.index_done(done),
                    Ok(Done::Refined(rigid, fit)) => self.register_done(rigid, fit),
                    Ok(Done::Buildings(file, said)) => return self.buildings_done(file, said),
                    Err(e) => self.status = Status::Error(e),
                }
            }
        }
        Task::none()
    }

    /// The card of the product: what the file of the cloud holds, and how the jobs are done.
    fn cloud_card(&self, look: Look, l: Language) -> Element<'_, Message> {
        let go = |e: Event| Message::Pointcloud(e);
        let s = self.cloud.settings;
        let mut card = column![w::mono_label(look, l.text("Bestand", "File"))].spacing(6);
        let known = self.cloud().and_then(|cloud| self.cloud.details.as_ref().filter(|(file, _)| *file == cloud.file).map(|(_, d)| (cloud, d)));
        match (self.cloud(), known) {
            (None, _) => card = card.push(w::secondary(look, l.text("Geen puntenwolk geopend", "No point cloud open"))),
            (Some(_), None) => card = card.push(w::secondary(look, l.text("Het bestand wordt gelezen…", "Reading the file…"))),
            (Some(_), Some((_, Err(e)))) => card = card.push(w::secondary(look, e.clone())),
            (Some(_), Some((cloud, Ok(d)))) => {
                let yes_no = |on: bool| l.text(if on { "Ja" } else { "Nee" }, if on { "Yes" } else { "No" });
                let size = [0, 1, 2].map(|k| d.max[k] - d.min[k]);
                let line = |label: &'static str, value: String| w::property_row(look, label, w::body(look, value).into());
                card = card
                    .push(line(l.text("Naam", "Name"), file_name(&cloud.file)))
                    .push(line(l.text("Formaat", "Format"), d.format.to_uppercase()))
                    .push(line(l.text("Punten", "Points"), grouped(d.points)))
                    .push(line(l.text("Afmetingen", "Size"), format!("{:.2} × {:.2} × {:.2} m", size[0], size[1], size[2])))
                    .push(line(l.text("Laagste hoek", "Lowest corner"), format!("{:.3}, {:.3}, {:.3}", d.min[0], d.min[1], d.min[2])))
                    .push(line(l.text("Kleur", "Colour"), yes_no(d.rgb).to_string()))
                    .push(line(l.text("Intensiteit", "Intensity"), yes_no(d.intensity).to_string()))
                    .push(line(l.text("Classificatie", "Classification"), yes_no(d.classification).to_string()))
                    .push(line(l.text("Scanposities", "Scanner stations"), d.stations.to_string()))
                    .push(line(l.text("Foto's bij de scanposities", "Photos at the stations"), d.photos.to_string()));
            }
        }
        let views = View::ALL.into_iter().fold(row![].spacing(4), |views, view| {
            views.push(w::button(look, view.label(l), if s.view == view { K::Secondary } else { K::Quiet }, D::Compact, None, Some(go(Event::Set(Setting::View(view))))))
        });
        card.push(self.mesh_steps(look, l))
            .push(w::mono_label(look, l.text("Exporteren", "Export")))
            .push(w::property_row(
                look,
                l.text("Aandeel van de punten (export)", "Share of the points (export)"),
                w::select(look, &SHARES[..], Some(Share(s.share)), move |p: Share| go(Event::Set(Setting::Share(p.0))), D::Regular),
            ))
            .push(w::property_row(look, l.text("Doorsnedetekening van", "Section drawing of"), views.into()))
            .push(w::property_row(
                look,
                l.text("Dikte van de plak (tekening)", "Depth of the slab (drawing)"),
                w::select(look, &SLABS[..], Some(Width(s.slab)), move |d: Width| go(Event::Set(Setting::Slab(d.0))), D::Regular),
            ))
            .push(w::checkbox(look, l.text("Ook rechte lijnen om de doorgesneden wanden", "Straight lines around the walls cut as well"), s.lines, Some(move |on| go(Event::Set(Setting::Lines(on))))))
            .push(w::secondary(
                look,
                l.text(
                    "Staat de doorsnedebox aan, dan gaan de meshes, de export van de punten en de tekening alleen over wat erin ligt.",
                    "With the section box on, the meshes, the export of the points and the drawing cover only what lies in it.",
                ),
            ))
            .into()
    }

    /// Making a mesh in steps: which way, the settings that count for it, and what it will cover
    /// with the button that makes it.
    fn mesh_steps(&self, look: Look, l: Language) -> Element<'_, Message> {
        let set = |setting: Setting| Message::Pointcloud(Event::Set(setting));
        let (s, steps) = (self.cloud.settings, self.cloud.steps);
        let ways = [
            (Mesh::Terrain, l.text("Terreinmesh", "Terrain mesh"), l.text("Maakt een oppervlak over de punten, van boven gezien: maaiveld, een terrein, een dakvlak. Wanden en overstekken komen er niet in.", "Makes a surface over the points as seen from above: ground, a site, a roof plane. Walls and overhangs are left out.")),
            (Mesh::Surface, l.text("Oppervlakmesh", "Surface mesh"), l.text("Maakt een oppervlak door de punten in alle richtingen: wanden, plafonds, objecten.", "Makes a surface through the points in all directions: walls, ceilings, objects.")),
            (Mesh::Closed, l.text("Gesloten mesh", "Closed mesh"), l.text("Past een oppervlak op de punten, dicht kleine gaten en vereenvoudigt vlakke delen. Het langzaamst en het best voor gebouwen; zet de doorsnedebox om het deel dat je nodig hebt.", "Fits a surface to the points, closes small gaps and simplifies flat parts. The slowest and the best for buildings; put the section box around the part you need.")),
            (Mesh::Faces, l.text("Vlakken", "Faces"), l.text("Zoekt de vlakke wanden, vloeren, plafonds en daken en de ronde kolommen en leidingen in de punten, elk als een eigen vlak in de kleur van zijn soort. Zet de doorsnedebox om de ruimte die je nodig hebt.", "Finds the flat walls, floors, ceilings and roofs and the round columns and pipes in the points, each as a face of its own in the colour of its kind. Put the section box around the room you need.")),
        ];
        let (_, name, what) = ways.into_iter().find(|(kind, ..)| *kind == steps.kind).unwrap_or(ways[0]);
        let title = match steps.at {
            0 => l.text("Mesh, stap 1 van 3: manier", "Mesh, step 1 of 3: the way"),
            1 => l.text("Mesh, stap 2 van 3: instellingen", "Mesh, step 2 of 3: settings"),
            _ => l.text("Mesh, stap 3 van 3: maken", "Mesh, step 3 of 3: make it"),
        };
        let mut card = column![w::mono_label(look, title)].spacing(6);
        match steps.at {
            0 => {
                for (kind, name, _) in ways {
                    card = card.push(w::radio(look, name, kind, Some(steps.kind), move |kind| set(Setting::Steps(MeshSteps { at: 0, kind }))));
                }
                card = card.push(w::secondary(look, what));
            }
            1 => {
                let vertices = || {
                    w::property_row(look, l.text("Hoekpunten", "Vertices"), w::select(look, &VERTICES[..], VERTICES.iter().copied().find(|v| v.0 == s.vertices), move |c: Vertices| set(Setting::Vertices(c.0)), D::Regular))
                };
                let voxel = || w::property_row(look, l.text("Voxel", "Voxel"), w::select(look, &VOXELS[..], Some(Voxel(s.voxel)), move |v: Voxel| set(Setting::Voxel(v.0)), D::Regular));
                card = card.push(w::secondary(look, name));
                card = match steps.kind {
                    Mesh::Terrain => card.push(vertices()),
                    Mesh::Surface => card
                        .push(vertices())
                        .push(voxel())
                        .push(w::property_row(
                            look,
                            l.text("Buren per hoekpunt", "Neighbours per vertex"),
                            w::select(look, &NEIGHBORS[..], Some(Vertices(s.neighbors)), move |n: Vertices| set(Setting::Neighbors(n.0)), D::Regular),
                        ))
                        .push(w::property_row(
                            look,
                            l.text("Langste rand, maal de gewone", "Longest edge, times the usual"),
                            w::select(look, &EDGES[..], Some(Vertices(s.edge)), move |e: Vertices| set(Setting::Edge(e.0)), D::Regular),
                        )),
                    Mesh::Closed => card
                        .push(voxel())
                        .push(w::property_row(
                            look,
                            l.text("Gaten dichten tot", "Close gaps up to"),
                            w::select(look, &HOLES[..], Some(Width(s.hole)), move |h: Width| set(Setting::Hole(h.0)), D::Regular),
                        ))
                        .push(w::property_row(
                            look,
                            l.text("Aandeel van de punten", "Share of the points"),
                            w::select(look, &SHARES[..], Some(Share(s.sample)), move |p: Share| set(Setting::Sample(p.0)), D::Regular),
                        )),
                    Mesh::Faces => card
                        .push(w::property_row(
                            look,
                            l.text("Een punt ligt op een vlak tot", "A point lies on a face up to"),
                            w::select(look, &FACE_DISTANCES[..], Some(Amount(s.faces.distance, "mm")), move |a: Amount| set(Setting::Faces(Faces { distance: a.0, ..s.faces })), D::Regular),
                        ))
                        .push(w::property_row(
                            look,
                            l.text("En staat gedraaid tot", "And is turned up to"),
                            w::select(look, &FACE_ANGLES[..], Some(Amount(s.faces.angle, "°")), move |a: Amount| set(Setting::Faces(Faces { angle: a.0, ..s.faces })), D::Regular),
                        ))
                        .push(w::property_row(
                            look,
                            l.text("Kleinste vlak", "Least face"),
                            w::select(look, &FACE_AREAS[..], Some(Amount(s.faces.area, "m²")), move |a: Amount| set(Setting::Faces(Faces { area: a.0, ..s.faces })), D::Regular),
                        ))
                        .push(w::property_row(
                            look,
                            l.text("Voxel om mee te beginnen", "Voxel to begin with"),
                            w::select(look, &FACE_VOXELS[..], Some(Amount(s.faces.voxel, "mm")), move |a: Amount| set(Setting::Faces(Faces { voxel: a.0, ..s.faces })), D::Regular),
                        ))
                        .push(w::checkbox(look, l.text("Ook ronde kolommen en leidingen", "Round columns and pipes as well"), s.faces.cylinders, Some(move |on| set(Setting::Faces(Faces { cylinders: on, ..s.faces }))))),
                };
            }
            _ => {
                let part = if self.active_section().is_some() { l.text("Alleen wat in de doorsnedebox ligt.", "Only what lies in the section box.") } else { l.text("De hele puntenwolk: de doorsnedebox staat uit.", "The whole point cloud: the section box is off.") };
                card = card.push(w::secondary(look, name)).push(w::secondary(look, part));
                if let Some(mesh) = &self.cloud.last {
                    card = card.push(w::secondary(look, format!("{}: {}", file_name(&mesh.file), mesh.figures())));
                }
            }
        }
        let go_to = |at: u8| set(Setting::Steps(MeshSteps { at, ..steps }));
        let mut buttons = row![w::button(look, l.text("Vorige", "Previous"), K::Quiet, D::Regular, None, (steps.at > 0).then(|| go_to(steps.at.min(2) - 1)))].spacing(6);
        buttons = if steps.at < 2 {
            buttons.push(w::button(look, l.text("Volgende", "Next"), K::Secondary, D::Regular, None, Some(go_to(steps.at + 1))))
        } else if self.meshing {
            buttons.push(w::button(look, l.text("Stoppen", "Stop"), K::Secondary, D::Regular, None, Some(Message::Pointcloud(Event::Cancel))))
        } else {
            buttons.push(w::button(look, l.text("Mesh maken", "Make the mesh"), K::Primary, D::Regular, None, self.cloud().is_some().then_some(Message::Pointcloud(Event::Mesh(steps.kind)))))
        };
        card.push(buttons).into()
    }
}

fn file_name(file: &Path) -> String {
    file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The origin the loader took off the cloud, from the project information it left; zero when the
/// cloud is drawn in its own coordinates.
fn origin_of(info: &[(String, String)]) -> [f64; 3] {
    let Some((_, value)) = info.iter().find(|(key, _)| key.contains("world origin (source coordinates)")) else { return [0.0; 3] };
    let mut parts = value.split(',').map(|p| p.trim().parse::<f64>());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Ok(x)), Some(Ok(y)), Some(Ok(z))) => [x, y, z],
        _ => [0.0; 3],
    }
}

/// The section box of the view in the coordinates of a cloud's file: the library turns a box
/// about its own middle, the view about a pivot.
pub fn source_box(section: &SectionBox, origin: [f64; 3]) -> OrientedBox {
    let middle = section.to_world((section.min + section.max) * 0.5);
    let half = (section.max - section.min) * 0.5;
    let at = |k: usize| middle[k] as f64 + origin[k];
    let bounds = Bounds { min: std::array::from_fn(|k| at(k) - half[k] as f64), max: std::array::from_fn(|k| at(k) + half[k] as f64) };
    OrientedBox::new(bounds, (section.turn as f64).to_degrees())
}

/// Says no more once `stop` is set.
fn going(stop: &AtomicBool) -> Result<(), LoadError> {
    match stop.load(Ordering::Relaxed) {
        true => Err(LoadError::Cancelled),
        false => Ok(()),
    }
}

/// What the file of a cloud holds.
pub fn details(file: &Path) -> Result<Details, String> {
    let cloud = ops::open_source(file, &ops::never_stop).map_err(|e| format!("Cannot read {}: {e}", file_name(file)))?;
    let seen = ops::inspect(&cloud);
    Ok(Details {
        format: seen.format,
        points: seen.points,
        min: seen.bounds.min,
        max: seen.bounds.max,
        rgb: seen.attributes.rgb,
        intensity: seen.attributes.intensity,
        classification: seen.attributes.classification,
        stations: seen.stations.len(),
        photos: seen.station_photos,
    })
}

/// Meshes a cloud into two OBJ files in the system's temporary folder, named after the cloud:
/// one in the coordinates of the cloud's file (for export), one where the view draws the cloud.
/// With a `section`, only the points in it take part.
pub fn mesh(cloud: &Source, kind: Mesh, settings: &Settings, section: Option<OrientedBox>, stop: &AtomicBool) -> Result<Meshed, String> {
    let start = Instant::now();
    let name = file_name(&cloud.file);
    let say = |e: LoadError| format!("Cannot mesh {name}: {e}");
    let io = |e: std::io::Error| format!("Cannot mesh {name}: {e}");
    let folder = std::env::temp_dir().join("open-bim-suite").join("meshes");
    std::fs::create_dir_all(folder.join("source")).map_err(io)?;
    let stem = cloud.file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "cloud".to_string());
    let file = format!("{stem}-{}.obj", kind.word());
    let (shown, source) = (folder.join(&file), folder.join("source").join(&file));
    let keep_going = || going(stop);
    let points = ops::open_source(&cloud.file, &keep_going).map_err(say)?;
    let inside = |p: &pointcloud_core::Point| section.is_none_or(|b| b.contains(p.xyz));
    let cell = settings.voxel.map_or(0.0, |mm| mm as f64 / 1000.0);
    let mut deviation = None;
    let mut faces = None;
    let mut faces_file = None;
    let (vertices, triangles) = match kind {
        Mesh::Terrain => {
            let config = pointcloud_core::MeshConfig { max_vertices: settings.vertices, ..Default::default() };
            let stats = pointcloud_core::mesh_terrain_obj_where_progress(&points, &source, config, |_, p| inside(p), |_| keep_going()).map_err(say)?;
            (stats.vertices, stats.triangles)
        }
        Mesh::Surface => {
            let config = pointcloud_core::SurfaceMeshConfig { max_vertices: settings.vertices, mesh_size: cell, neighbors: settings.neighbors, max_edge_factor: settings.edge as f64 };
            let stats = pointcloud_core::mesh_surface_obj_where_progress(&points, &source, config, |_, p| inside(p), |_| keep_going()).map_err(say)?;
            (stats.vertices, stats.triangles)
        }
        Mesh::Closed => {
            // the closed mesher reads tile by tile, through an index of the cloud on disk
            let index = ops::build_index(&points, &ops::IndexOptions::default(), &mut |_| keep_going()).map_err(say)?;
            let layers = [pointcloud_core::surfels::SurfelSource::new(&points, Some(&index), Default::default())];
            let config = pointcloud_core::ClosedMeshConfig { voxel: settings.voxel.map(|mm| mm as f64 / 1000.0), max_hole: settings.hole as f64 / 100.0, sample_percent: settings.sample as f64, ..Default::default() };
            let accept = |_: usize, _: u64, p: &pointcloud_core::Point| inside(p);
            let (mesh, report) = pointcloud_core::mesh_closed(&layers, section.map(|b| b.aabb()), &accept, &config, &mut |_| keep_going()).map_err(say)?;
            pointcloud_core::write_mesh(&mesh, &source, pointcloud_core::MeshFormat::Obj, &[]).map_err(say)?;
            deviation = (report.deviation.samples > 0).then_some((report.deviation.mean, report.deviation.p95));
            (mesh.vertices.len(), mesh.triangles.len())
        }
        Mesh::Faces => {
            use pointcloud_core::surfaces::{self, FaceClass};
            // read through an index of the cloud on disk, as the closed mesher
            let index = ops::build_index(&points, &ops::IndexOptions::default(), &mut |_| keep_going()).map_err(say)?;
            let layers = [surfaces::SurfaceSource { points: pointcloud_core::region_source::RegionSource::new(&points, Some(&index), Default::default()), cloud: Some(&points) }];
            let region = section.map_or(pointcloud_core::region_source::EVERYWHERE, |b| b.aabb());
            let accept = |_: usize, _: u64, p: &pointcloud_core::Point| inside(p);
            let found = surfaces::detect_surfaces(&layers, 0, region, &face_config(settings.faces), &accept, &mut |_| keep_going()).map_err(say)?;
            if found.planes.is_empty() && found.cylinders.is_empty() {
                return Err(format!("No faces found in {name}"));
            }
            surfaces::write_faces_obj(&found, &source, &[]).map_err(say)?;
            // what is known of each face beside it, to export when asked
            let json = source.with_extension("json");
            surfaces::write_faces_json(&found, &name, &json).map_err(say)?;
            faces_file = Some(json);
            let count = |class: FaceClass| found.planes.iter().filter(|f| f.class == class).count();
            faces = Some([count(FaceClass::Wall), count(FaceClass::Floor), count(FaceClass::Ceiling), count(FaceClass::Sloped), found.cylinders.len()]);
            let mesh = pointcloud_core::read_obj_mesh(&source).map_err(say)?;
            (mesh.vertices.len(), mesh.triangles.len())
        }
    };
    to_view(&source, &shown, cloud.origin).map_err(io)?;

    // how the triangles hang together, corners at one position counted as one
    let topology = pointcloud_core::mesh_topology_by_position(&pointcloud_core::read_obj_mesh(&source).map_err(say)?);
    Ok(Meshed { file: shown, source, vertices, triangles, seconds: start.elapsed().as_secs_f32(), open_edges: topology.open_edges, parts: topology.components, deviation, faces, faces_file })
}

/// Writes the mesh of `source`, in the coordinates of the cloud's file and Z up as the library
/// writes it, as it is shown: moved by the `origin` the loader took off the cloud, and Y up, as
/// an OBJ file is by convention and as it is read here. A point (x, y, z) becomes
/// (x − ox, z − oz, −(y − oy)); a normal turns the same way without the move. What follows the
/// three numbers of a line (a colour) stays.
fn to_view(source: &Path, shown: &Path, origin: [f64; 3]) -> std::io::Result<()> {
    let text = std::fs::read_to_string(source)?;
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let turned = line.strip_prefix("v ").map(|rest| ("v", rest, origin)).or_else(|| line.strip_prefix("vn ").map(|rest| ("vn", rest, [0.0; 3]))).and_then(|(word, rest, o)| {
            let mut parts = rest.split_whitespace();
            let (x, y, z) = (parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?);
            let (x, y, z) = (x - o[0], z - o[2], o[1] - y);
            let tail: Vec<&str> = parts.collect();
            // no minus before a zero
            let y_back = if z == 0.0 { 0.0 } else { z };
            Some(if tail.is_empty() { format!("{word} {x} {y} {y_back}") } else { format!("{word} {x} {y} {y_back} {}", tail.join(" ")) })
        });
        out.push_str(turned.as_deref().unwrap_or(line));
        out.push('\n');
    }
    std::fs::write(shown, out)
}

/// Writes the points of `file` to `to`, in the format its extension names: all of them, or
/// `share` percent of them spread evenly, and only those in `section` when there is one.
pub fn export_points(file: &Path, to: &Path, share: u8, section: Option<OrientedBox>, stop: &AtomicBool) -> Result<String, String> {
    let start = Instant::now();
    let say = |e: LoadError| format!("Cannot write {}: {e}", file_name(to));
    let format = ops::export_format_for_path(to).ok_or_else(|| format!("Cannot write {}: not a point cloud format", file_name(to)))?;
    let keep_going = || going(stop);
    let cloud = ops::open_source(file, &keep_going).map_err(say)?;
    let all = ops::Convert { format, section, max_points: None };
    let written = if share >= 100 {
        ops::convert(&cloud, to, all, &keep_going).map_err(say)?
    } else if section.is_none() {
        pointcloud_core::export_thin_percent_where(&cloud, to, format, cloud.total_points, share, |_, _| true).map_err(say)?
    } else {
        // the part in the box first, to a file beside the destination, then the share of that
        let part = to.with_file_name(format!(".{}.part.{}", file_name(to), to.extension().and_then(|e| e.to_str()).unwrap_or("laz")));
        let thinned = (|| {
            ops::convert(&cloud, &part, all, &keep_going)?;
            let boxed = ops::open_source(&part, &keep_going)?;
            pointcloud_core::export_thin_percent_where(&boxed, to, format, boxed.total_points, share, |_, _| true)
        })();
        let _ = std::fs::remove_file(&part);
        thinned.map_err(say)?
    };
    Ok(format!("Wrote {}: {} of {} points in {:.1} s", file_name(to), grouped(written), grouped(cloud.total_points), start.elapsed().as_secs_f32()))
}

/// Writes the mesh of `source` (an OBJ file in the coordinates of the cloud's file) to `to`, in
/// the format its extension names.
pub fn export_mesh(source: &Path, to: &Path) -> Result<String, String> {
    let say = |e: LoadError| format!("Cannot write {}: {e}", file_name(to));
    let format = pointcloud_core::MeshFormat::from_path(to).ok_or_else(|| format!("Cannot write {}: not a mesh format", file_name(to)))?;
    let mesh = pointcloud_core::read_obj_mesh(source).map_err(say)?;
    pointcloud_core::write_mesh(&mesh, to, format, &[]).map_err(say)?;
    Ok(format!("Wrote {}: {} vertices, {} triangles", file_name(to), grouped(mesh.vertices.len() as u64), grouped(mesh.triangles.len() as u64)))
}

/// Writes the faces found last (`source`, made with them) to `to` as JSON.
pub fn export_faces(source: &Path, to: &Path) -> Result<String, String> {
    let l = crate::app::widgets::generated_language();
    std::fs::copy(source, to).map_err(|e| format!("Cannot write {}: {e}", file_name(to)))?;
    Ok(l.text("{name} geschreven", "Wrote {name}").replace("{name}", &file_name(to)))
}

/// Draws the points of `file` in a slab at a face of `section` (the top face for a plan) to `to`,
/// a DXF or DWG file, with straight lines around what is cut when the settings ask for them.
pub fn drawing(file: &Path, to: &Path, section: OrientedBox, settings: &Settings, stop: &AtomicBool) -> Result<String, String> {
    use pointcloud_core::region_source::{RegionSource, SourceTransform};
    let start = Instant::now();
    let layer = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "cloud".to_string());
    let request = pointcloud_core::DrawingRequest {
        thickness: Some(f64::from(settings.slab) / 100.0),
        straight_lines: settings.lines.then(Default::default),
        ..pointcloud_core::DrawingRequest::for_view(settings.view.of_library())
    };
    let keep_going = || going(stop);
    let draw = || {
        let slab = pointcloud_core::slab_from_section(section, request.view, request.thickness, request.origin)?.thickness;
        let cloud = ops::open_source(file, &keep_going)?;
        let sources = [pointcloud_core::DrawingSource { source: RegionSource::new(&cloud, None, SourceTransform::default()), name: &layer }];
        let stats = pointcloud_core::export_section_drawing(&sources, section, &request, to, &|_, _, _| true, &mut |_| keep_going()).map_err(|e| ops::hint_empty_slab(e, request.view))?;
        Ok::<_, LoadError>((slab, stats))
    };
    let (slab, stats) = draw().map_err(|e| format!("Cannot write {}: {e}", file_name(to)))?;
    let lines = stats.straight_lines.map(|lines| format!(" and {} straight lines", grouped(lines.segments as u64))).unwrap_or_default();
    Ok(format!("Wrote {}: {} points{lines} of a slab of {slab:.2} m in {:.1} s", file_name(to), grouped(stats.drawn_points), start.elapsed().as_secs_f32()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// A folder of its own with a cloud in it: a floor of 30 by 30 points a metre apart, at
    /// survey coordinates when `far`.
    fn grid(name: &str, far: bool) -> (PathBuf, Source) {
        let folder = std::env::temp_dir().join(format!("o3v-cloud-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // named after the test: the meshes of clouds of one name share their files
        let file = folder.join(format!("{name}.xyz"));
        let (ox, oy) = if far { (155_000.0, 463_000.0) } else { (0.0, 0.0) };
        let mut points = String::new();
        for x in 0..30 {
            for y in 0..30 {
                points.push_str(&format!("{} {} {}\n", ox + x as f64, oy + y as f64, (x + y) % 3));
            }
        }
        std::fs::write(&file, points).unwrap();
        let origin = if far { [ox, oy, 0.0] } else { [0.0; 3] };
        (folder, Source { file, origin })
    }

    fn heights(file: &Path, at: usize) -> Vec<f64> {
        let text = std::fs::read_to_string(file).unwrap();
        text.lines().filter_map(|l| l.strip_prefix("v ")).filter_map(|l| l.split_whitespace().nth(at)?.parse().ok()).collect()
    }

    #[test]
    fn a_grid_of_points_meshes_into_a_terrain_file() {
        let (folder, cloud) = grid("terrain", false);
        let done = mesh(&cloud, Mesh::Terrain, &Settings::default(), None, &AtomicBool::new(false)).unwrap();
        assert!(done.vertices >= 100 && done.triangles >= 100 && done.parts == 1 && done.open_edges > 0, "{done:?}");
        assert!(done.file.is_file() && done.file.file_name().unwrap() == "terrain-terrain.obj");
        // the shown file is Y up: the heights of the grid (0 to 2) are its second number; the
        // file for export keeps Z up
        let (shown, kept) = (heights(&done.file, 1), heights(&done.source, 2));
        assert!(!shown.is_empty() && shown.iter().all(|h| (-0.01..=2.01).contains(h)), "{:?}", &shown[..shown.len().min(5)]);
        assert!(kept.len() == shown.len() && kept.iter().all(|h| (-0.01..=2.01).contains(h)));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_mesh_of_a_far_cloud_is_shown_where_the_cloud_is_drawn() {
        let (folder, cloud) = grid("far", true);
        let done = mesh(&cloud, Mesh::Terrain, &Settings::default(), None, &AtomicBool::new(false)).unwrap();
        let (shown, kept) = (heights(&done.file, 0), heights(&done.source, 0));
        assert!(shown.iter().all(|x| (-0.01..=29.01).contains(x)), "{:?}", &shown[..shown.len().min(5)]);
        assert!(kept.iter().all(|x| (154_999.99..=155_029.01).contains(x)));
        // and it leaves in the formats of the library, at the coordinates of the cloud
        let to = folder.join("grid.ply");
        let said = export_mesh(&done.source, &to).unwrap();
        assert!(to.is_file() && said.contains("grid.ply"), "{said}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_section_box_limits_a_mesh_and_an_export() {
        let (folder, cloud) = grid("box", false);
        // the box of the view over x and y from 9.5 to 20.5: 11 by 11 points
        let section = SectionBox { min: Vec3::new(9.5, 9.5, -1.0), max: Vec3::new(20.5, 20.5, 3.0), turn: 0.0, pivot: Vec3::new(15.0, 15.0, 1.0) };
        let boxed = source_box(&section, cloud.origin);
        assert!(boxed.contains([10.0, 20.0, 0.0]) && !boxed.contains([9.0, 20.0, 0.0]));
        let stop = AtomicBool::new(false);
        let done = mesh(&cloud, Mesh::Terrain, &Settings::default(), Some(boxed), &stop).unwrap();
        let xs = heights(&done.source, 0);
        assert!(!xs.is_empty() && xs.iter().all(|x| (9.4..=20.6).contains(x)), "{:?}", &xs[..xs.len().min(5)]);
        let to = folder.join("part.xyz");
        let said = export_points(&cloud.file, &to, 100, Some(boxed), &stop).unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap().lines().count(), 121, "{said}");
        // a share of all points
        let thin = folder.join("thin.xyz");
        export_points(&cloud.file, &thin, 10, None, &stop).unwrap();
        assert_eq!(std::fs::read_to_string(&thin).unwrap().lines().count(), 90);
        // and a share of those in the box
        let both = folder.join("both.xyz");
        export_points(&cloud.file, &both, 50, Some(boxed), &stop).unwrap();
        let kept = std::fs::read_to_string(&both).unwrap().lines().count();
        assert!((60..=61).contains(&kept), "{kept}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_turned_box_of_the_view_is_the_same_box_for_the_library() {
        let section = SectionBox { min: Vec3::new(0.0, 0.0, 0.0), max: Vec3::new(10.0, 2.0, 3.0), turn: std::f32::consts::FRAC_PI_2, pivot: Vec3::new(0.0, 0.0, 0.0) };
        let boxed = source_box(&section, [100.0, 200.0, 0.0]);
        for p in [Vec3::new(-1.0, 9.0, 1.0), Vec3::new(-1.0, 11.0, 1.0), Vec3::new(1.0, 5.0, 1.0), Vec3::new(-1.9, 0.1, 2.9)] {
            assert_eq!(section.contains(p), boxed.contains([p.x as f64 + 100.0, p.y as f64 + 200.0, p.z as f64]), "{p}");
        }
    }

    #[test]
    fn a_file_tells_what_it_holds_and_a_stopped_job_writes_nothing() {
        let (folder, cloud) = grid("details", false);
        let d = details(&cloud.file).unwrap();
        assert_eq!((d.points, d.format.as_str(), d.rgb), (900, "xyz", false));
        assert_eq!((d.min, d.max), ([0.0, 0.0, 0.0], [29.0, 29.0, 2.0]));
        let to = folder.join("stopped.laz");
        assert!(export_points(&cloud.file, &to, 100, None, &AtomicBool::new(true)).is_err());
        assert!(!to.exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_slab_of_the_section_box_is_drawn() {
        let (folder, cloud) = grid("drawing", false);
        let section = SectionBox { min: Vec3::new(-1.0, -1.0, -1.0), max: Vec3::new(30.0, 30.0, 2.05), turn: 0.0, pivot: Vec3::ZERO };
        let to = folder.join("plan.dxf");
        let said = drawing(&cloud.file, &to, source_box(&section, cloud.origin), &Settings::default(), &AtomicBool::new(false)).unwrap();
        assert!(to.is_file() && said.contains("plan.dxf"), "{said}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_wall_that_is_cut_is_drawn_in_straight_lines_where_asked_in_the_depth_asked() {
        // a wall of 4 by 0.2 m scanned all around, from 2.0 to 2.5 m high, a point every cm
        let folder = std::env::temp_dir().join(format!("o3v-cloud-wall-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("wall.xyz");
        let mut points = String::new();
        for k in 0..=50 {
            let z = 2.0 + k as f64 * 0.01;
            for i in 0..=400 {
                let x = i as f64 * 0.01;
                points.push_str(&format!("{x} 0 {z}\n{x} 0.2 {z}\n"));
            }
            for j in 1..20 {
                let y = j as f64 * 0.01;
                points.push_str(&format!("0 {y} {z}\n4 {y} {z}\n"));
            }
        }
        std::fs::write(&file, points).unwrap();
        let section = SectionBox { min: Vec3::new(-1.0, -1.0, 1.0), max: Vec3::new(5.0, 2.0, 2.405), turn: 0.0, pivot: Vec3::ZERO };
        let to = folder.join("wall.dxf");
        // the corners of the lines on the layer of the straight lines, and how many points
        let drawn = |settings: Settings| {
            let said = drawing(&file, &to, source_box(&section, [0.0; 3]), &settings, &AtomicBool::new(false)).unwrap();
            assert!(said.contains(&format!("slab of {:.2} m", f64::from(settings.slab) / 100.0)) && said.contains("straight lines") == settings.lines, "{said}");
            let drawing = pointcloud_core::read_drawing(&to).unwrap().drawing;
            let layer = drawing.layers.iter().position(|l| l.name == pointcloud_core::LAYER_STRAIGHT_LINES);
            let corners: Vec<[f64; 2]> = drawing.entities.iter().filter(|(at, _)| Some(usize::from(*at)) == layer).filter_map(|(_, e)| match e {
                pointcloud_core::DrawingEntity::Polyline { points, .. } => Some(points.clone()),
                _ => None,
            }).flatten().collect();
            (corners, drawing.entities.iter().filter(|(_, e)| matches!(e, pointcloud_core::DrawingEntity::Point { .. })).count())
        };
        let (none, some) = drawn(Settings::default());
        assert!(none.is_empty() && some > 0);
        let (corners, _) = drawn(Settings { lines: true, ..Settings::default() });
        assert!((4..=6).contains(&corners.len()), "{corners:?}");
        let span = |k: usize| corners.iter().map(|c| c[k]).fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| (low.min(v), high.max(v)));
        let (x, y) = (span(0), span(1));
        assert!((x.1 - x.0 - 4.0).abs() < 0.05 && (y.1 - y.0 - 0.2).abs() < 0.05, "{corners:?}");
        drawn(Settings { slab: 20, ..Settings::default() });
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_faces_of_a_room_are_found() {
        // a room of 4 by 3 m and 2.5 m high: its floor, ceiling and four walls, a point every 2.5 cm
        let folder = std::env::temp_dir().join(format!("o3v-cloud-faces-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("room.xyz");
        let (nx, ny, nz) = (160, 120, 100);
        let step = 0.025;
        let mut points = String::new();
        for i in 0..=nx {
            for j in 0..=ny {
                let (x, y) = (i as f64 * step, j as f64 * step);
                points.push_str(&format!("{x} {y} 0\n{x} {y} 2.5\n"));
            }
        }
        for k in 1..nz {
            let z = k as f64 * step;
            for i in 0..=nx {
                let x = i as f64 * step;
                points.push_str(&format!("{x} 0 {z}\n{x} 3 {z}\n"));
            }
            for j in 1..ny {
                let y = j as f64 * step;
                points.push_str(&format!("0 {y} {z}\n4 {y} {z}\n"));
            }
        }
        std::fs::write(&file, points).unwrap();
        let cloud = Source { file, origin: [0.0; 3] };
        let done = mesh(&cloud, Mesh::Faces, &Settings::default(), None, &AtomicBool::new(false)).unwrap();
        let [walls, floors, ceilings, _, _] = done.faces.unwrap();
        assert!(walls == 4 && floors + ceilings == 2, "{}", done.figures());
        assert!(done.file.is_file() && done.triangles > 0);
        // each face with what is known of it, as JSON where asked
        let to = folder.join("faces.json");
        let said = export_faces(done.faces_file.as_ref().unwrap(), &to).unwrap();
        assert!(said.contains("faces.json"), "{said}");
        let json = std::fs::read_to_string(&to).unwrap();
        assert_eq!((json.matches("\"type\": \"plane\"").count(), json.matches("\"class\": \"wall\"").count()), (6, 4), "{json}");

        // a least face larger than any wall leaves the floor and the ceiling
        let settings = Settings { faces: Faces { area: 1100, ..Faces::default() }, ..Settings::default() };
        let [walls, floors, ceilings, _, _] = mesh(&cloud, Mesh::Faces, &settings, None, &AtomicBool::new(false)).unwrap().faces.unwrap();
        assert_eq!((walls, floors + ceilings), (0, 2));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_point_size_steps_within_its_sizes() {
        let mut app = App::default();
        for _ in 0..10 {
            let _ = app.pointcloud_update(Event::PointSize(true));
        }
        assert_eq!(app.point_size, 9.0);
        for _ in 0..10 {
            let _ = app.pointcloud_update(Event::PointSize(false));
        }
        assert_eq!(app.point_size, 1.0);
    }

    #[test]
    fn counts_are_written_with_their_thousands_apart() {
        assert_eq!(grouped(1_250_000), "1\u{a0}250\u{a0}000");
        assert_eq!(grouped(999), "999");
    }
}
