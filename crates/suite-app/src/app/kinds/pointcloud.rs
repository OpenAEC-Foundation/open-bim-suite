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
    /// Where the steps that make a mesh are.
    pub steps: MeshSteps,
    pub last: Option<Meshed>,
    pub details: Option<(PathBuf, Result<Details, String>)>,
    pub stop: Arc<AtomicBool>,
    /// Picking, deleting, moving and scaling the points drawn.
    pub points: Points,
    /// The scanner stations of the clouds open, and the photo shown of one.
    pub stations: Stations,
    /// The index on disk of a cloud, when it was made or found.
    pub index: Option<Indexed>,
    /// The cloud was read again from its index in the detail of a view: of which file, how many
    /// points it now draws, and how many the file holds.
    pub detail: Option<(PathBuf, usize, u64)>,
    /// The size of a pixel of the picture of the cloud from above, as typed (metres); empty is a size
    /// that makes the longer side about 4096 pixels.
    pub ortho_pixel: String,
    /// Laying one open cloud over another.
    pub register: Register,
    /// The level of detail asked of the 3D BAG service.
    pub buildings: BagLod,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// The three steps that make a mesh: which way, how, and making it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshSteps {
    /// 0, 1 or 2.
    pub at: u8,
    pub kind: Mesh,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl Default for MeshSteps {
    fn default() -> Self {
        Self { at: 0, kind: Mesh::Terrain }
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// The level of detail of the 3D BAG buildings, as the service names the three it offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BagLod {
    Lod12,
    Lod13,
    #[default]
    Lod22,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl BagLod {
    pub const ALL: [BagLod; 3] = [BagLod::Lod12, BagLod::Lod13, BagLod::Lod22];

    /// How the service names it.
    pub fn label(self) -> &'static str {
        match self {
            BagLod::Lod12 => "1.2",
            BagLod::Lod13 => "1.3",
            BagLod::Lod22 => "2.2",
        }
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// How well a cloud was laid over another: the distances left between the pairs (or, after the
/// fine fit, between the surfaces), in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub rms: f64,
    pub largest: f64,
    /// How many pairs, or how many points matched in the fine fit.
    pub count: usize,
    pub refined: bool,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// Which cloud moves and which stays, the pairs of points picked, and the last fit.
#[derive(Debug, Clone, Default)]
pub struct Register {
    /// The files of the cloud that moves and of the one that stays.
    pub moving: Option<PathBuf>,
    pub fixed: Option<PathBuf>,
    /// A click on the 3D view picks the point of a pair.
    pub picking: bool,
    /// The point picked on the moving cloud, waiting for its partner on the fixed one.
    pub pending: Option<[f32; 3]>,
    /// The pairs, as (moving, fixed) in the scene.
    pub pairs: Vec<([f32; 3], [f32; 3])>,
    pub last: Option<Fit>,
    /// The marks of the pairs as the view draws them, and their numbers.
    pub drawn: Vec<crate::views3d::Colored>,
    pub names: Vec<(String, [f32; 3])>,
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
    /// What is typed for a move (metres along x, y and z), for a scale (a factor) and for thinning
    /// out (millimetres between the points that stay).
    pub shift: [String; 3],
    pub factor: String,
    pub spacing: String,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What a file says about the scanners that stood where it was scanned.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// Where each stood, in the order of the file.
    pub list: Vec<crate::cloud_stations::Station>,
    /// The pinhole photos the scanners took (several per station: the faces of a cube).
    pub images: Vec<pointcloud_core::ScanImage>,
    /// The panoramas and other photos of the file.
    pub panoramas: Vec<pointcloud_core::FilePhoto>,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// One photo of a station: a panorama of the file or a pinhole photo of the scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoRef {
    Panorama(usize),
    Image(usize),
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// The photo of a station shown in the right pane.
#[derive(Debug, Clone)]
pub struct Photo {
    pub file: PathBuf,
    pub station: usize,
    /// Which of the photos of the station (see `Found`), and how many it has.
    pub index: usize,
    pub of: usize,
    pub what: PhotoRef,
    pub handle: iced::widget::image::Handle,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// The scanner stations of the clouds open (by file), and what is shown of them.
#[derive(Debug, Clone)]
pub struct Stations {
    pub found: std::collections::BTreeMap<PathBuf, Found>,
    /// The marks of the stations are drawn in the 3D view.
    pub marks: bool,
    /// The station picked: of which file, and which.
    pub picked: Option<(PathBuf, usize)>,
    /// The files whose stations are being read.
    pub reading: std::collections::BTreeSet<PathBuf>,
    pub photo: Option<Photo>,
    /// The lines and names of the marks as the view draws them, and of which file.
    pub drawn: Option<(PathBuf, Vec<crate::views3d::Colored>, Vec<(String, [f32; 3])>)>,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl Default for Stations {
    fn default() -> Self {
        Self { found: Default::default(), reading: Default::default(), marks: true, picked: None, photo: None, drawn: None }
    }
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What an index on disk holds: the points, the boxes of the octree, the leaves among them and
/// how deep it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexInfo {
    pub points: u64,
    pub nodes: u64,
    pub leaves: u64,
    pub depth: u8,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// The index on disk of a cloud's file, open: what it holds and the tree to read from.
#[derive(Debug, Clone)]
pub struct Indexed {
    pub file: PathBuf,
    pub info: IndexInfo,
    pub tree: Arc<pointcloud_core::OctreeIndex>,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A cloud read from its index in the detail a view needs: the layers to draw (in the
/// coordinates the view draws), how many points they hold, and how many the file holds.
#[derive(Debug, Clone)]
pub struct Detailed {
    pub file: PathBuf,
    pub layers: Vec<crate::model::Layer>,
    pub points: usize,
    pub total: u64,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// A field of the editing of points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// A move along x, y or z.
    Shift(usize),
    Factor,
    /// The distance to thin the points out to, in millimetres.
    Spacing,
    /// The size of a pixel of the picture from above.
    Pixel,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    /// Mesh the cloud of the project.
    Mesh(Mesh),
    /// Draw the points a step larger (true) or smaller.
    PointSize(bool),
    Set(Setting),
    /// Show the slab a section drawing is made of in a view of its own.
    DrawingView,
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
    /// Thin out the picked points (all points when none is picked): one stays in each cube as wide
    /// as is typed.
    Thin,
    /// Type in a field of a move or a scale.
    Type(Typed, String),
    /// Move the picked points (all points when none is picked) by what is typed.
    Shift,
    /// Scale the picked points (all points when none is picked) by the factor typed, about their centre.
    Scale,
    /// A step the photo of the station shown goes (1 on, -1 back).
    StationPhoto(i32),
    /// The photo of a station read: which file, which station, which photo.
    StationPhotoRead(PathBuf, usize, usize, Result<Vec<u8>, String>),
    /// The stations of a file read.
    StationsRead(PathBuf, Result<Found, String>),
    /// Pick a station: the camera goes there and its photo shows.
    StationPick(usize),
    /// The marks of the stations in the 3D view: on or off.
    StationMarks,
    /// Make the index of the cloud on disk, or find the one made before.
    Index,
    /// Read the cloud again from its index in the detail the view needs.
    Detail,
    /// The cloud that moves (true) or the one that stays (false), by its file.
    RegisterRole(PathBuf, bool),
    /// Clicks on the 3D view pick the points of pairs: on or off.
    RegisterPicking,
    /// Take a pair out of the list.
    RegisterDelete(usize),
    /// Forget the pairs.
    RegisterClear,
    /// Fit the moving cloud to the pairs and lay it over the fixed one.
    RegisterApply,
    /// Refine the fit by the surfaces of the two clouds.
    RegisterRefine,
    /// The level of detail of the buildings to fetch.
    BuildingsLod(BagLod),
    /// Fetch the 3D BAG buildings of the area of the cloud and show them with it.
    Buildings,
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
    /// How deep the slab behind that face is that is drawn (centimetres).
    pub slab: u16,
    /// The drawing has the outline of what is cut as straight lines too, on a layer of their own.
    pub lines: bool,
    /// How the faces are found.
    pub faces: Faces,
    /// A photo gives its colour to points up to this far from it (metres).
    pub reach: u16,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl Default for Settings {
    fn default() -> Self {
        Self { vertices: 100_000, voxel: None, hole: 25, neighbors: 12, edge: 4, sample: 100, share: 100, view: View::Plan, slab: 10, lines: false, faces: Faces::default(), reach: 20 }
    }
}

/// How faces are found in the points of a cloud: what the library starts from.
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Faces {
    /// How far a point may lie from a face and still belong to it (millimetres).
    pub distance: u16,
    /// How far the surface at a point may be turned from the face (degrees).
    pub angle: u16,
    /// Smaller faces are left out (square decimetres).
    pub area: u16,
    /// The size of the voxels the search begins with (millimetres).
    pub voxel: u16,
    /// Round columns and pipes are looked for as well.
    pub cylinders: bool,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
impl Default for Faces {
    fn default() -> Self {
        Self { distance: 20, angle: 10, area: 25, voxel: 30, cylinders: true }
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
    /// And the file with what is known of each: its plane, outline, area and fit.
    pub faces_file: Option<PathBuf>,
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
    Slab(u16),
    Lines(bool),
    Steps(MeshSteps),
    Faces(Faces),
    Reach(u16),
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What can be written to a file of the user's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    Points,
    Mesh,
    Drawing,
    /// The cloud seen from above as a PNG with a world file.
    Ortho,
    /// The mesh made last as an OBJ with a texture.
    Texture,
    /// The faces found last, each with its plane, outline, area and fit, as JSON.
    Faces,
    /// The points in the colour of the photos taken with the scan.
    Photos,
}

#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
/// What a job gave.
#[derive(Debug, Clone)]
pub enum Done {
    Meshed(Meshed),
    /// A file was written: what to say about it.
    Wrote(String),
    /// An index was made or found.
    Indexed(Indexed),
    /// The points of a view were read from the index.
    Detailed(Detailed),
    /// The fine fit of one cloud to another: the move, and what it left.
    Refined(crate::cloud_register::Rigid, Fit),
    /// The 3D BAG buildings were fetched: the file to show with the cloud, and what to say.
    Buildings(PathBuf, String),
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
