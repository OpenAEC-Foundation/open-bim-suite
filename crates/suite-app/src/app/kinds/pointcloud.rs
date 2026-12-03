//! Data types of the pointcloud product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod base {
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// Extension of a scan project file: a ZIP container whose XML document lists
/// the scans of one project.
pub const PROJECT_EXTENSION: &str = "rcp";
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use openaec_ui::Language;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use std::path::PathBuf;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use std::sync::atomic::AtomicBool;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
use std::sync::Arc;

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What the product keeps beside the project: its settings, the mesh made last, the details read
/// last (of which file) and the switch that stops a running job.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub settings: Settings,
    pub last: Option<Meshed>,
    pub details: Option<(PathBuf, Result<Details, String>)>,
    pub stop: Arc<AtomicBool>,
    /// Picking, deleting, moving and scaling the points drawn.
    pub points: Points,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What the product keeps of editing the points of the cloud shown.
#[derive(Debug, Clone, Default)]
pub struct Points {
    /// The steps taken, to take back and make again.
    pub edits: crate::cloud_edit::Edits,
    /// The points picked, shown in colour.
    pub picked: crate::cloud_edit::Selection,
    /// What the picked points looked like before they were coloured.
    pub painted: crate::cloud_edit::Painted,
    /// A drag over the 3D view picks points.
    pub picking: bool,
    /// What is typed for a move (metres along x, y and z) and for a scale (a factor).
    pub shift: [String; 3],
    pub factor: String,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A field of the editing of points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// A move along x, y or z.
    Shift(usize),
    Factor,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    /// Mesh the cloud of the project.
    Mesh(Mesh),
    /// Draw the points a step larger (true) or smaller.
    PointSize(bool),
    Set(Setting),
    /// Read what the file of the cloud holds, unless it is known.
    Inspect,
    Inspected(PathBuf, Result<Details, String>),
    /// Ask where to write, then write.
    Export(Export),
    ExportTo(Export, Option<PathBuf>),
    Done(Result<Done, String>),
    /// Stop the running job.
    Cancel,
    /// A drag over the 3D view picks points: on or off.
    Picking,
    /// Pick the points of a class or scan, or all of them, or none (`Pick::Add` keeps what is picked).
    Pick(Pick),
    /// Take the picked points out.
    Delete,
    /// Type in a field of a move or a scale.
    Type(Typed, String),
    /// Move the picked points (all points when none is picked) by what is typed.
    Shift,
    /// Scale the picked points (all points when none is picked) by the factor typed, about their centre.
    Scale,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What to pick besides a drag.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// The points of a class or scan, by its name.
    Class(String),
    All,
    None,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// How the jobs of the product are done.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// At most this many vertices in a terrain or surface mesh.
    pub vertices: usize,
    /// The voxel of a closed mesh and the least cell of a surface mesh (millimetres).
    pub voxel: Option<u16>,
    /// A closed mesh closes gaps up to this wide (centimetres).
    pub hole: u16,
    /// A surface mesh joins a vertex to this many neighbours.
    pub neighbors: usize,
    /// A surface mesh leaves out edges longer than this many times the usual one.
    pub edge: usize,
    /// The share of the points a closed mesh is fitted to (percent).
    pub sample: u8,
    /// The share of the points an export keeps (percent).
    pub share: u8,
    /// The face of the section box a drawing is made at.
    pub view: View,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl Default for Settings {
    fn default() -> Self {
        Self { vertices: 100_000, voxel: None, hole: 25, neighbors: 12, edge: 4, sample: 100, share: 100, view: View::Plan }
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A mesh made of a cloud: the file shown over the cloud, the same mesh in the coordinates of
/// the cloud's file, its vertices and triangles, and how long it took.
#[derive(Debug, Clone)]
pub struct Meshed {
    pub file: PathBuf,
    pub source: PathBuf,
    pub vertices: usize,
    pub triangles: usize,
    pub seconds: f32,
    /// How the triangles hang together: edges of one triangle only, and loose parts.
    pub open_edges: u64,
    pub parts: u32,
    /// How far the points lie from a closed mesh (metres): the mean, and what 95 % stay within.
    pub deviation: Option<(f64, f64)>,
    /// Of detected faces: the walls, floors, ceilings, sloped faces and cylinders found.
    pub faces: Option<[usize; 5]>,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What a file of a cloud holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Details {
    pub format: String,
    pub points: u64,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub rgb: bool,
    pub intensity: bool,
    pub classification: bool,
    pub stations: usize,
    pub photos: usize,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A way to mesh a cloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mesh {
    Terrain,
    Surface,
    Closed,
    /// Not a mesh of the surface but the flat faces and cylinders found in the points.
    Faces,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl Mesh {
    /// What its file is named after, behind the cloud's own name.
    pub fn word(self) -> &'static str {
        match self {
            Mesh::Terrain => "terrain",
            Mesh::Surface => "surface",
            Mesh::Closed => "closed",
            Mesh::Faces => "faces",
        }
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A change of one setting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Setting {
    Vertices(usize),
    Voxel(Option<u16>),
    Hole(u16),
    Neighbors(usize),
    Edge(usize),
    Sample(u8),
    Share(u8),
    View(View),
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What can be written to a file of the user's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    Points,
    Mesh,
    Drawing,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What a job gave.
#[derive(Debug, Clone)]
pub enum Done {
    Meshed(Meshed),
    /// A file was written: what to say about it.
    Wrote(String),
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// The face of the section box a drawing is made at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Plan,
    Front,
    Back,
    Left,
    Right,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl View {
    pub const ALL: [View; 5] = [View::Plan, View::Front, View::Back, View::Left, View::Right];

    pub fn label(self, l: Language) -> &'static str {
        match self {
            View::Plan => l.text("Plattegrond", "Plan"),
            View::Front => l.text("Voor", "Front"),
            View::Back => l.text("Achter", "Back"),
            View::Left => l.text("Links", "Left"),
            View::Right => l.text("Rechts", "Right"),
        }
    }

    pub fn of_library(self) -> pointcloud_core::DrawingView {
        use pointcloud_core::DrawingView as V;
        match self {
            View::Plan => V::Plan,
            View::Front => V::Front,
            View::Back => V::Back,
            View::Left => V::Left,
            View::Right => V::Right,
        }
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A number of vertices in a list of choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vertices(pub usize);

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl std::fmt::Display for Vertices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&grouped(self.0 as u64))
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// The edge of a voxel in millimetres in a list of choices; none lets the mesher choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voxel(pub Option<u16>);

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl std::fmt::Display for Voxel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            None => f.write_str("Auto"),
            Some(mm) => write!(f, "{} cm", mm / 10),
        }
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A share in percent in a list of choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share(pub u8);

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl std::fmt::Display for Share {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} %", self.0)
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A count with its thousands apart: 1 250 000.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    out
}
}
