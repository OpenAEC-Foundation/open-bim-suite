//! wgpu side of the viewport: the custom primitive drawn by iced's `shader` widget.
//!
//! The scene is drawn into an own 4x multisampled colour + depth target the size of the
//! viewport, resolved, and then blitted into iced's frame at the widget bounds.
//! Mesh buffers are requested after visibility testing and reused across frames.
//!
//! Point clouds are drawn as squares of the size the settings give (2.5 pixels unless set), whatever their distance: each
//! point is an instance of a four-vertex triangle strip that the vertex shader spreads round the
//! point on screen. Instanced quads rather than `PointList`, whose points are one pixel on every
//! backend that matters (WebGL2 and WebGPU have no point size).
//!
//! Splat scenes (layers with `SplatData`) are drawn by `super::splats` after the opaque surfaces:
//! sorted, blended Gaussians, not dots.

use super::camera::Camera;
use super::chunks;
use super::splats::{GpuSplats, SplatPipeline};
use super::structural::{GpuStructural, StructUniforms, StructuralPipelines};
use crate::structural::display::Marks;
use crate::structural::pick::Lod;
use crate::explode::ExplodeIndex;
use crate::model::{Bounds, Model};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use iced::widget::shader::{self, Viewport};
use iced::wgpu;
use iced::wgpu::util::DeviceExt;
use iced::Rectangle;
use crate::section::SectionBox;
use std::sync::Arc;

pub const SAMPLES: u32 = 4;
/// With stencil, for the cut fill of the section box.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
/// The depth the ambient shadows read: a texture of its own, as a multisampled one cannot be
/// read everywhere (WebGL2).
const SHADOW_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// How far an ambient shadow reaches (metres), how dark it gets per unit of depth, and the
/// darkest it gets.
const SHADOW_REACH: f32 = 0.45;
const SHADOW_STRENGTH: f32 = 1.6;
const SHADOW_DARKEST: f32 = 0.5;
/// The shadows of the sun are drawn from a depth of at most this many pixels a side.
const SUN_TEXELS: u32 = 4096;
/// The depth shading of point clouds: how strong, and how far the neighbours it compares a
/// point with lie (logical pixels).
const DOME_STRENGTH: f32 = 60.0;
const DOME_RADIUS: f32 = 1.5;
/// Cut fill: a dark neutral grey (as Open Pointcloud Studio), hatched every 9 pixels.
const CAP_COLOR: [f32; 3] = [0.345, 0.345, 0.345];
const CAP_HATCH: f32 = 9.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    #[default]
    Solid,
    Wireframe,
    /// Solid with feature edges (creases and open borders) on top.
    SolidEdges,
    /// Hidden lines: the faces white, unlit, hiding what lies behind them, and their feature
    /// edges in black on top.
    HiddenLine,
    /// Each surface in the pattern of what it is made of, in the light of the sun and the sky,
    /// with their shadows.
    Rendered,
}

/// What each vertex is made of (`suite_domain::finish::finishes`), per layer; none of a layer that
/// has none.
pub type Finishes = Vec<Option<Arc<Vec<u8>>>>;

impl RenderMode {
    /// Whether the mode draws edges, of features or of all triangles.
    pub fn edged(self) -> bool {
        !matches!(self, RenderMode::Solid | RenderMode::Rendered)
    }

    /// Whether the mode draws the feature edges (else all triangle edges, or none).
    pub fn features(self) -> bool {
        matches!(self, RenderMode::SolidEdges | RenderMode::HiddenLine)
    }
}

/// Colours and switches that come from the UI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderSettings {
    /// The whole scene lies under something that lets nothing through (a view shown on paper):
    /// none of it is drawn.
    pub covered: bool,
    pub mode: RenderMode,
    pub grid: bool,
    /// sRGB 0..1
    pub background: [f32; 3],
    pub grid_minor: [f32; 4],
    pub grid_major: [f32; 4],
    /// Extra model rotation (up-axis override).
    pub model_matrix: Mat4,
    /// The section box (world), when on.
    pub section: Option<SectionBox>,
    /// The section plane, when placed: `SectionPlane::uniform`.
    pub plane: Option<[[f32; 4]; 2]>,
    /// Fill the cut faces of solids where the box or the plane cuts them.
    pub caps: bool,
    /// Draw the model's grid lines (Revit grids).
    pub grids: bool,
    /// Ambient shadows: surfaces darker in corners, under overhangs and behind what stands in
    /// front of them (shaded styles only).
    pub ambient: bool,
    /// Towards the sun (world, of length 1), where it lights the model and throws its shadows;
    /// `None`: the light comes from a fixed side, without shadows.
    pub sun: Option<Vec3>,
    /// The size a point of a cloud is drawn at (logical pixels).
    pub point_size: f32,
    /// Depth shading of point clouds: a point is darker where it lies behind its neighbours.
    pub cloud_depth: bool,
    /// How the points of a cloud are coloured.
    pub cloud_color: crate::cloud_color::CloudColor,
    /// World bounds of the model as drawn (pulled apart by the exploded view), for the ground
    /// grid; `None`: the model's own.
    pub bounds: Option<Bounds>,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [u8; 4],
    /// Unit of the exploded view: index into the offsets (0 never moves). Its upper byte says what
    /// the vertex is made of, once the rendered view was asked for.
    unit: u32,
}

/// A point of a point cloud: an instance of `vs_point`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PointVertex {
    position: [f32; 3],
    color: [u8; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    model: [[f32; 4]; 4],
    eye: [f32; 4],
    params: [f32; 4],
    clip: [[f32; 4]; 3],
    cap: [f32; 4],
    plane: [[f32; 4]; 2],
    sun: [f32; 4],
}

/// Which picture of the scene a frame draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Half {
    /// The only one in the window.
    #[default]
    Whole,
    /// The one worked in, with another view beside it.
    Worked,
    /// The view beside it.
    Beside,
}

/// One frame of the viewport, created by the widget's `draw`.
#[derive(Debug, Clone)]
pub struct ScenePrimitive {
    pub model: Option<Arc<Model>>,
    pub visible: Vec<bool>,
    pub camera: Camera,
    pub settings: RenderSettings,
    /// The units of the exploded view (`crate::explode`), uploaded with the model.
    pub explode: Option<Arc<ExplodeIndex>>,
    /// The state of every unit (`crate::units`): its offset (world) in the exploded view and
    /// its flags (hidden, selected); written when it is another vector.
    pub offsets: Arc<Vec<[f32; 4]>>,
    /// How every unit looks otherwise than its material (`crate::units::unit_looks`): the
    /// colour of its surfaces and of its lines, its transparency and halftone; written when it
    /// is another vector.
    pub looks: Arc<Vec<[f32; 4]>>,
    /// Structural instances drawn again on top: the selection and the hover.
    pub structural_selected: Arc<Marks>,
    pub structural_hovered: Arc<Marks>,
    /// The structural instances of the source models shown (`None`: all are).
    pub structural_shown: Option<Arc<Marks>>,
    /// The datum lines (grid lines, levels) where the view shown draws them, as world segments;
    /// `None`: the model's grids where they are.
    pub datum: Option<Arc<Vec<DatumSegment>>>,
    /// The lines drawn over the model with their colours (world), solid: the underlays', the
    /// views' in 3D.
    pub overlay: Arc<Vec<crate::views3d::Colored>>,
    /// Lines (world) seen through everything that stands before them.
    pub through: Arc<Vec<crate::views3d::Colored>>,
    /// The patterns of the materials on their surfaces, on the units of their elements.
    pub patterns: Arc<crate::surface_pattern::Drawn>,
    /// What the surfaces are made of; read in the rendered view alone.
    pub finishes: Arc<Finishes>,
    /// Filled triangles in their colours, drawn unlit with the model: what a structural analysis
    /// model shows as solids (arrows, supports, the deformed profiles).
    pub faces: Arc<Vec<crate::structural::diagrams::Face>>,
    /// The cut faces of the section box and plane in their hatches (`crate::caps`), drawn over
    /// the model's own cut fill.
    pub caps: Arc<crate::caps::CutFaces>,
    /// The view moved since the frame before: elements too small to show are left out.
    pub moving: bool,
    pub half: Half,
}

impl ScenePrimitive {
    /// Whether `other` draws the same picture. (Every field is named: one that is added has to be
    /// thought of here.)
    fn draws_as(&self, other: &Self) -> bool {
        fn alike<T>(a: &Arc<T>, b: &Arc<T>, empty: impl Fn(&T) -> bool) -> bool {
            Arc::ptr_eq(a, b) || (empty(a) && empty(b))
        }
        let Self { model, visible, camera, settings, explode, offsets, looks, structural_selected, structural_hovered, structural_shown, datum, overlay, through, patterns, finishes, faces, caps, moving, half: _ } = self;
        let pointer = |p: &Option<Arc<ExplodeIndex>>| p.as_ref().map(Arc::as_ptr);
        *moving == other.moving
            && *camera == other.camera
            && *settings == other.settings
            && model.as_ref().map(Arc::as_ptr) == other.model.as_ref().map(Arc::as_ptr)
            && *visible == other.visible
            && pointer(explode) == pointer(&other.explode)
            && alike(offsets, &other.offsets, Vec::is_empty)
            && alike(looks, &other.looks, Vec::is_empty)
            && alike(structural_selected, &other.structural_selected, Marks::is_empty)
            && alike(structural_hovered, &other.structural_hovered, Marks::is_empty)
            && structural_shown.as_ref().map(Arc::as_ptr) == other.structural_shown.as_ref().map(Arc::as_ptr)
            && *datum == other.datum
            && alike(overlay, &other.overlay, Vec::is_empty)
            && alike(through, &other.through, Vec::is_empty)
            && alike(patterns, &other.patterns, |p| p.lines.is_empty())
            && (settings.mode != RenderMode::Rendered || alike(finishes, &other.finishes, |f| f.iter().all(Option::is_none)))
            && alike(faces, &other.faces, Vec::is_empty)
            && alike(caps, &other.caps, crate::caps::CutFaces::is_empty)
    }
}

/// A datum line (a grid line or a level) as drawn: its two ends (world).
pub type DatumSegment = [[f32; 3]; 2];

impl shader::Primitive for ScenePrimitive {
    type Pipeline = ScenePipeline;

    fn prepare(
        &self,
        pipeline: &mut ScenePipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        crate::frame_log::time(crate::frame_log::Phase::Prepare, String::new, || match self.half {
            Half::Whole => {
                pipeline.beside = None;
                pipeline.prepare(self, device, queue, bounds, viewport);
            }
            half => pipeline.prepare_half(self, half == Half::Beside, device, queue, bounds, viewport),
        });
    }

    fn render(
        &self,
        pipeline: &ScenePipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        pipeline.render(self, encoder, target, clip_bounds);
    }
}

mod hidden;
mod rendered;
mod residency;

struct GpuLayer {
    mesh: Option<residency::MeshBuffers>,
    /// [`Vertex`]es of a mesh, [`PointVertex`]es of a point cloud.
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    /// The points of a point cloud layer (no indices); 0 for a mesh.
    points: u32,
    /// The feature edges as a line list, uploaded on first use: what wireframe, edges and
    /// hidden lines draw.
    features: Option<(wgpu::Buffer, chunks::ChunkedEdges)>,
    /// Triangles that enclose volume (cut fill), built on first use.
    solid: Option<Solid>,
    /// The layer's own line segments (curves, text, hatches) as a line list.
    lines: Option<(wgpu::Buffer, u32)>,
    /// The triangles as they lie in `indices`: by where they are and how large (`chunks`).
    chunks: Vec<chunks::Chunk>,
}

/// The triangles of a layer that enclose volume, by the elements they are of.
struct Solid {
    indices: wgpu::Buffer,
    bodies: Vec<crate::model::SolidBody>,
    /// With what lies within closed bodies.
    all: bool,
}

/// What the picture of one view has of its own: where it is drawn and lies in the window, and
/// what it was drawn from. The model, its buffers and all else are one for both halves.
struct Picture {
    targets: Option<Targets>,
    blit_uniforms: wgpu::Buffer,
    rect: (u32, u32, u32, u32),
    last: Option<(ScenePrimitive, f32)>,
    drawn: bool,
}

fn blit_uniforms(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("o3v.blit.uniforms"),
        size: 224,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

struct Targets {
    size: (u32, u32),
    msaa: wgpu::TextureView,
    resolve: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// The depth of the opaque surfaces, not multisampled: what the ambient shadows read.
    shadow_depth: wgpu::TextureView,
    /// The same with the points of the clouds over it: what their depth shading reads.
    cloud_depth: wgpu::TextureView,
    /// How far the opaque surfaces lie from the sun, and its pixels a side (1 until it is asked for).
    sun_depth: wgpu::TextureView,
    sun_texels: u32,
    /// `shadow_depth` and `cloud_depth` are there (else a pixel each).
    depths: bool,
    blit_group: wgpu::BindGroup,
}

pub struct ScenePipeline {
    format: wgpu::TextureFormat,
    srgb: bool,
    lit: wgpu::RenderPipeline,
    /// As `lit`, `lines` and `shadow_depth` where no section cuts and nothing is seen through: the
    /// shader throws no pixel away, so the graphics card skips those that lie behind others
    /// before it works out their colour.
    whole_lit: wgpu::RenderPipeline,
    whole_lines: wgpu::RenderPipeline,
    whole_depth: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    /// What draws the rendered view, once that was asked for.
    rendered: Option<rendered::Rendered>,
    stencil_clear: wgpu::RenderPipeline,
    /// Counts the surfaces behind a cut, one layer to a bit of the stencil: eight layers a pass.
    face_count: [wgpu::RenderPipeline; 8],
    cap: wgpu::RenderPipeline,
    /// As `cap`, leaving no depth: under cut faces that are drawn themselves.
    cap_under: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    /// As `lines`, whatever stands before them.
    through_lines: wgpu::RenderPipeline,
    /// Flat coloured triangles, not cut by the section: the cut faces in their hatches.
    flat: wgpu::RenderPipeline,
    flat_lines: wgpu::RenderPipeline,
    curves: wgpu::RenderPipeline,
    pattern_lines: wgpu::RenderPipeline,
    points: wgpu::RenderPipeline,
    blit: wgpu::RenderPipeline,
    /// The opaque surfaces into the depth the ambient shadows read.
    shadow_depth: wgpu::RenderPipeline,
    /// The points of the clouds into the depth their shading reads.
    points_depth: wgpu::RenderPipeline,
    blit_layout: wgpu::BindGroupLayout,
    blit_uniforms: wgpu::Buffer,
    uniform_layout: wgpu::BindGroupLayout,
    model_uniforms: wgpu::Buffer,
    model_group: wgpu::BindGroup,
    world_uniforms: wgpu::Buffer,
    world_group: wgpu::BindGroup,
    edge_uniforms: wgpu::Buffer,
    edge_group: wgpu::BindGroup,
    /// Exploded view: the offset of every unit of the model (a float texture, bound with the
    /// uniforms), its length in units, and the vector last written into it.
    offsets: wgpu::Texture,
    offsets_len: usize,
    offsets_written: Option<Arc<Vec<[f32; 4]>>>,
    /// How every unit looks (a float texture beside the offsets), and the vector last written.
    looks: wgpu::Texture,
    looks_written: Option<Arc<Vec<[f32; 4]>>>,
    /// A unit is see-through: the opaque surfaces are drawn in the glass pass too.
    see_through: bool,
    /// The section box or plane cuts this frame.
    cuts: bool,
    targets: Option<Targets>,
    /// The picture of the view beside the one worked in, once two are shown.
    beside: Option<Picture>,
    model_id: u64,
    uploaded_units: Option<Arc<ExplodeIndex>>,
    /// How the points of the uploaded model are coloured.
    cloud_color: crate::cloud_color::CloudColor,
    model: Option<Arc<Model>>,
    layers: Vec<GpuLayer>,
    /// What this frame draws of the layers (layer, first index, end), opaque and transparent:
    /// the chunks in view, without the elements too small to show.
    lit_draws: Vec<(u32, u32, u32)>,
    glass_draws: Vec<(u32, u32, u32)>,
    /// The chunks this frame draws, and those left out as wholly hidden.
    parts: Vec<chunks::Part>,
    behind: Vec<chunks::Part>,
    /// The feature edges this frame draws: those of the elements it draws.
    edge_draws: Vec<(u32, u32, u32)>,
    /// The lines of the patterns this frame draws (first, end).
    pattern_draws: Vec<(u32, u32)>,
    /// What the graphics card said is hidden; none in the browser, where it cannot be asked.
    hidden: Option<hidden::Hidden>,
    /// Per layer, the number of its first chunk among the boxes asked about, and the state of the
    /// model besides the camera those answers hold for.
    first_box: Vec<u32>,
    /// Draws in a window: a frame does not wait for what is still being worked out.
    in_window: bool,
    /// Per layer with something within its elements' bodies: the layers those bodies are on.
    bodies: Vec<Vec<usize>>,
    /// Per layer, whether what lies within its elements' bodies is left out of this frame.
    closed: Vec<bool>,
    hidden_for: Option<(u64, Vec<bool>, Arc<Vec<[f32; 4]>>, Option<crate::section::Cut>)>,
    /// What the section leaves something of, worked out once for a cut: per layer its chunks, and
    /// the parts of the patterns. Of which model, and for which cut.
    left: Option<(u64, crate::section::Cut, Vec<Vec<bool>>, Vec<bool>)>,
    /// Per face of the section, what it cuts of the solids: layer, first index, end.
    cap_draws: [Vec<(u32, u32, u32)>; 7],
    /// What those were found for: model, cut, what shows, and the solids there were.
    cap_for: Option<(u64, crate::section::Cut, Vec<bool>, bool, u64)>,
    /// Goes up whenever solids are sent anew.
    solids_sent: u64,
    /// What the view from the sun sees of them.
    sun_draws: Vec<(u32, u32, u32)>,
    /// This frame draws the ambient shadows.
    shadows: bool,
    /// This frame draws the shadows of the sun.
    sun: bool,
    sun_uniforms: wgpu::Buffer,
    sun_group: wgpu::BindGroup,
    /// This frame shades the clouds by depth.
    dome: bool,
    /// The exploded view moves elements: everything is drawn then.
    moved: bool,
    grid: Option<(wgpu::Buffer, u32, [i64; 6])>,
    /// The datum lines (grid lines, levels) of the view shown, dash-dot, and what they were
    /// built from.
    datum: Option<(wgpu::Buffer, u32)>,
    datum_source: Vec<DatumSegment>,
    /// The lines drawn over the model and what they were built from.
    overlay: Option<(wgpu::Buffer, u32)>,
    overlay_source: Arc<Vec<crate::views3d::Colored>>,
    through: Option<(wgpu::Buffer, u32)>,
    through_source: Arc<Vec<crate::views3d::Colored>>,
    patterns: Option<wgpu::Buffer>,
    patterns_source: Arc<crate::surface_pattern::Drawn>,
    /// The pattern lines by where they lie: the layer, the first line, how many, and their box.
    pattern_parts: Vec<(usize, u32, u32, Vec3, Vec3)>,
    overlay_faces: Option<(wgpu::Buffer, u32)>,
    overlay_faces_source: Arc<Vec<crate::structural::diagrams::Face>>,
    /// The cut faces in their hatches: their triangles, their lines, and what they were built from.
    cut_faces: Option<(wgpu::Buffer, u32)>,
    cut_lines: Option<(wgpu::Buffer, u32)>,
    cut_source: Arc<crate::caps::CutFaces>,
    /// Viewport rectangle in target pixels, from the last `prepare`.
    rect: (u32, u32, u32, u32),
    /// What the last frame was drawn from and at which scale; `None` while a next one of the same
    /// could be drawn from less, or with more (what is hidden is being asked, edges are being found).
    last: Option<(ScenePrimitive, f32)>,
    /// That frame was drawn, so its picture is there.
    drawn: std::sync::atomic::AtomicBool,
    /// This frame is that same picture: the window is drawn anew for something beside or over the
    /// view (a button under the pointer, a line being drawn), and the scene is not.
    kept: bool,
    edges_missing: bool,
    /// Member axes and node glyphs (`super::structural`), made with the first model that has
    /// any, and the model's instances.
    structural: Option<StructuralPipelines>,
    gpu_structural: Option<GpuStructural>,
    /// The structural selection and hover as last gathered (the marks they were gathered from).
    structural_marked: [(Arc<Marks>, Option<GpuStructural>); 2],
    /// The splat scenes: their pipeline and the model's splat layers.
    splat_pipeline: SplatPipeline,
    splats: GpuSplats,
}

impl shader::Pipeline for ScenePipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        // (the browser has no thread to find edges on: there the frame waits for them)
        Self { in_window: cfg!(not(target_arch = "wasm32")), ..Self::new(device, format) }
    }
}

fn to_linear(c: f32) -> f64 {
    let c = c as f64;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

impl ScenePipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("o3v.uniforms.layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // the offsets of the exploded view
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // how every unit looks
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let make_uniforms = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<Uniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let model_uniforms = make_uniforms("o3v.uniforms.model");
        let world_uniforms = make_uniforms("o3v.uniforms.world");
        let edge_uniforms = make_uniforms("o3v.uniforms.edges");
        let sun_uniforms = make_uniforms("o3v.uniforms.sun");
        let offsets = offsets_texture(device, 1);
        let looks = offsets_texture(device, 1);
        let model_group = uniform_group(device, &uniform_layout, &model_uniforms, &offsets, &looks);
        let world_group = uniform_group(device, &uniform_layout, &world_uniforms, &offsets, &looks);
        let edge_group = uniform_group(device, &uniform_layout, &edge_uniforms, &offsets, &looks);
        let sun_group = uniform_group(device, &uniform_layout, &sun_uniforms, &offsets, &looks);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("o3v.scene.shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
        });
        let splat_pipeline = SplatPipeline::new(device, format, &uniform_layout, SAMPLES, DEPTH_FORMAT);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("o3v.scene.layout"),
            bind_group_layouts: &[&uniform_layout],
            push_constant_ranges: &[],
        });
        let vertex_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32];
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &vertex_attributes,
        };
        let make_compared = |label, topology, fs: &str, blend, bias: wgpu::DepthBiasState, depth_write: bool, depth_compare: wgpu::CompareFunction| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[vertex_layout.clone()],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState { topology, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: depth_write,
                    depth_compare,
                    stencil: wgpu::StencilState::default(),
                    bias,
                }),
                multisample: wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                multiview: None,
                cache: None,
            })
        };
        let make_pipeline = |label, topology, fs: &str, blend, bias: wgpu::DepthBiasState, depth_write: bool| make_compared(label, topology, fs, blend, bias, depth_write, wgpu::CompareFunction::LessEqual);
        // The depth of the opaque surfaces once more, without multisampling, for the shadows.
        let [shadow_depth, whole_depth] = ["fs_depth", "fs_whole_depth"].map(|fs| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("o3v.shadow_depth"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout.clone()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SHADOW_DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fs),
                targets: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview: None,
            cache: None,
        }));
        // The points of the clouds into a depth of their own kind, for their depth shading.
        let points_depth = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("o3v.points_depth"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_point"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<PointVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SHADOW_DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_point_depth"),
                targets: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview: None,
            cache: None,
        });
        // Triangles are pushed back a little so edges drawn on top win the depth test.
        let [lit, whole_lit] = ["fs_lit", "fs_whole_lit"].map(|fs| make_pipeline(
            "o3v.lit",
            wgpu::PrimitiveTopology::TriangleList,
            fs,
            None,
            wgpu::DepthBiasState { constant: 2, slope_scale: 1.0, clamp: 0.0 },
            true,
        ));
        let glass = make_pipeline(
            "o3v.glass",
            wgpu::PrimitiveTopology::TriangleList,
            "fs_glass",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::DepthBiasState { constant: 2, slope_scale: 1.0, clamp: 0.0 },
            false,
        );
        // Cut fill: stencil clear, surface count per box face, the face where the count is odd.
        let stencil = |compare, pass_op| {
            let face = wgpu::StencilFaceState {
                compare,
                fail_op: wgpu::StencilOperation::Keep,
                depth_fail_op: wgpu::StencilOperation::Keep,
                pass_op,
            };
            wgpu::StencilState { front: face, back: face, read_mask: 0xff, write_mask: 0xff }
        };
        let special = |label, vs: &str, fs: &str, with_vertices: bool, depth: (wgpu::CompareFunction, bool), stencil, colour| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers: if with_vertices { std::slice::from_ref(&vertex_layout) } else { &[] },
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: depth.1,
                    depth_compare: depth.0,
                    stencil,
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: colour })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                multiview: None,
                cache: None,
            })
        };
        let stencil_clear = special(
            "o3v.stencil_clear",
            "vs_full",
            "fs_none",
            false,
            (wgpu::CompareFunction::Always, false),
            stencil(wgpu::CompareFunction::Always, wgpu::StencilOperation::Zero),
            wgpu::ColorWrites::empty(),
        );
        // each layer turns a bit of its own: two models that lie in each other (a supplier's
        // slabs in the engineer's floor) then do not cancel each other out
        let face_count = std::array::from_fn(|bit| {
            special(
                "o3v.face_count",
                "vs_face",
                "fs_face_count",
                true,
                (wgpu::CompareFunction::Always, false),
                wgpu::StencilState { write_mask: 1 << bit, ..stencil(wgpu::CompareFunction::Always, wgpu::StencilOperation::Invert) },
                wgpu::ColorWrites::empty(),
            )
        });
        let [cap, cap_under] = [true, false].map(|depth| {
            special(
                "o3v.cap",
                "vs_cap",
                "fs_cap",
                false,
                (wgpu::CompareFunction::LessEqual, depth),
                stencil(wgpu::CompareFunction::NotEqual, wgpu::StencilOperation::Keep),
                wgpu::ColorWrites::ALL,
            )
        });
        let [lines, whole_lines] = ["fs_line", "fs_whole_line"].map(|fs| make_pipeline(
            "o3v.lines",
            wgpu::PrimitiveTopology::LineList,
            fs,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::DepthBiasState::default(),
            true,
        ));
        let through_lines = make_compared(
            "o3v.through_lines",
            wgpu::PrimitiveTopology::LineList,
            "fs_line",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::DepthBiasState::default(),
            false,
            wgpu::CompareFunction::Always,
        );
        // The cut faces in their hatches: unlit, and not cut away by the section they stand on.
        let flat = make_pipeline("o3v.flat", wgpu::PrimitiveTopology::TriangleList, "fs_point", None, wgpu::DepthBiasState::default(), true);
        let flat_lines = make_pipeline("o3v.flat_lines", wgpu::PrimitiveTopology::LineList, "fs_point", None, wgpu::DepthBiasState::default(), true);
        // the model's own lines: unlit, cut by the section box and plane
        let curves = make_pipeline("o3v.curves", wgpu::PrimitiveTopology::LineList, "fs_curve", Some(wgpu::BlendState::ALPHA_BLENDING), wgpu::DepthBiasState::default(), true);
        // the patterns of materials: as those, fainter the further off
        let pattern_lines = make_pipeline("o3v.patterns", wgpu::PrimitiveTopology::LineList, "fs_pattern", Some(wgpu::BlendState::ALPHA_BLENDING), wgpu::DepthBiasState::default(), true);
        // Point clouds: a square per point (instance), unlit.
        let point_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
        let points = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("o3v.points"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_point"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<PointVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &point_attributes,
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_point"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview: None,
            cache: None,
        });

        // the browser's WebGL2 has no way back for the answers without waiting for them
        let hidden = (!cfg!(target_arch = "wasm32")).then(|| hidden::Hidden::new(device, format, &shader, &layout));

        // Blit
        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("o3v.blit.layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // the depth the ambient shadows read
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                // the depth the shading of the clouds reads
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                // the depth the shadows of the sun read
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                // what those depths are read through: a pixel as it is
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });
        let blit_shader = device.create_shader_module
(wgpu::ShaderModuleDescriptor {
            label: Some("o3v.blit.shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
        });
        let blit_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("o3v.blit.pipeline_layout"),
            bind_group_layouts: &[&blit_layout],
            push_constant_ranges: &[],
        });
        let blit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("o3v.blit"),
            layout: Some(&blit_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &blit_shader,
                entry_point: Some("vs_blit"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &blit_shader,
                entry_point: Some("fs_blit"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview: None,
            cache: None,
        });
        let blit_uniforms = blit_uniforms(device);

        Self {
            format,
            srgb: format.is_srgb(),
            lit,
            whole_lit,
            whole_lines,
            whole_depth,
            glass,
            rendered: None,
            stencil_clear,
            face_count,
            cap,
            cap_under,
            lines,
            through_lines,
            flat,
            flat_lines,
            curves,
            pattern_lines,
            points,
            blit,
            shadow_depth,
            points_depth,
            blit_layout,
            blit_uniforms,
            uniform_layout,
            model_uniforms,
            model_group,
            world_uniforms,
            world_group,
            edge_uniforms,
            edge_group,
            offsets,
            offsets_len: 1,
            offsets_written: None,
            looks,
            looks_written: None,
            see_through: false,
            cuts: false,
            targets: None,
            beside: None,
            model_id: 0,
            uploaded_units: None,
            cloud_color: Default::default(),
            model: None,
            layers: Vec::new(),
            lit_draws: Vec::new(),
            glass_draws: Vec::new(),
            parts: Vec::new(),
            behind: Vec::new(),
            edge_draws: Vec::new(),
            pattern_draws: Vec::new(),
            hidden,
            first_box: Vec::new(),
            hidden_for: None,
            left: None,
            cap_draws: Default::default(),
            cap_for: None,
            solids_sent: 0,
            in_window: false,
            bodies: Vec::new(),
            closed: Vec::new(),
            sun_draws: Vec::new(),
            shadows: false,
            sun: false,
            sun_uniforms,
            sun_group,
            dome: false,
            moved: false,
            grid: None,
            datum: None,
            overlay: None,
            overlay_source: Default::default(),
            through: None,
            through_source: Default::default(),
            patterns: None,
            patterns_source: Default::default(),
            pattern_parts: Vec::new(),
            overlay_faces: None,
            overlay_faces_source: Default::default(),
            cut_faces: None,
            cut_lines: None,
            cut_source: Default::default(),
            datum_source: Vec::new(),
            rect: (0, 0, 1, 1),
            last: None,
            drawn: Default::default(),
            kept: false,
            edges_missing: false,
            structural: None,
            gpu_structural: None,
            structural_marked: Default::default(),
            splat_pipeline,
            splats: GpuSplats::default(),
        }
    }

    /// How many triangles of the model the last frame drew, and how many it left out as hidden
    /// behind others.
    pub fn drawn_and_hidden(&self) -> (u64, u64) {
        let of = |parts: &[chunks::Part]| parts.iter().map(|p| u64::from(self.layers[p.layer as usize].chunks[p.chunk as usize].end_of(p.steps) / 3)).sum();
        (of(&self.parts), of(&self.behind))
    }

    /// How many draw calls the last frame gave for the model (its surfaces, edges, patterns and cut
    /// faces), and how many it gave to ask what of it is hidden.
    pub fn draws_and_questions(&self) -> (usize, usize) {
        if self.kept {
            return (0, 0);
        }
        let model = self.lit_draws.len() + self.glass_draws.len() + self.edge_draws.len() + self.pattern_draws.len() + self.cap_draws.iter().map(Vec::len).sum::<usize>();
        (model, self.hidden.as_ref().map_or(0, hidden::Hidden::questions))
    }

    /// What the shadows of the sun take: the pixels a side of the depth seen from it (1 until they
    /// are first asked for), and how many draws the last frame gave for it.
    pub fn sun_work(&self) -> (u32, usize) {
        (self.targets.as_ref().map_or(1, |t| t.sun_texels), self.sun_draws.len())
    }

    /// Whether the last frame was the picture of the one before it, not drawn again.
    pub fn kept(&self) -> bool {
        self.kept
    }

    /// The textures a frame of `size` is drawn in; `sun`: with one for the shadows of the sun (it
    /// is kept once it is there); `depths`: with those the shadows and the shading of clouds read.
    fn ensure_targets(&mut self, device: &wgpu::Device, size: (u32, u32), sun: bool, depths: bool) {
        let had = self.targets.as_ref().map_or(1, |t| t.sun_texels);
        let sun_texels = if sun { SUN_TEXELS.min(device.limits().max_texture_dimension_2d) } else { had };
        if self.targets.as_ref().is_some_and(|t| t.size == size && t.sun_texels == sun_texels && t.depths == depths) {
            return;
        }
        let sized = |size: (u32, u32), label, format, samples, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let texture = |label, format, samples, usage| sized(size, label, format, samples, usage);
        let sun_depth = sized((sun_texels, sun_texels), "o3v.sun_depth", SHADOW_DEPTH_FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let msaa = texture("o3v.msaa", self.format, SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let resolve = texture(
            "o3v.resolve",
            self.format,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth = texture("o3v.depth", DEPTH_FORMAT, SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let shadow_depth = sized(if depths { size } else { (1, 1) }, "o3v.shadow_depth", SHADOW_DEPTH_FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let cloud_depth = sized(if depths { size } else { (1, 1) }, "o3v.cloud_depth", SHADOW_DEPTH_FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let pixels = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("o3v.blit.pixels"), ..Default::default() });
        let blit_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("o3v.blit.group"),
            layout: &self.blit_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&resolve) },
                wgpu::BindGroupEntry { binding: 1, resource: self.blit_uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&shadow_depth) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&cloud_depth) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&sun_depth) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&pixels) },
            ],
        });
        self.targets = Some(Targets { size, msaa, resolve, depth, shadow_depth, cloud_depth, sun_depth, sun_texels, depths, blit_group });
    }

    /// Makes room for the offsets of `units` units of the exploded view (all zero) and binds it.
    fn resize_offsets(&mut self, device: &wgpu::Device, units: usize) {
        self.offsets = offsets_texture(device, units);
        self.looks = offsets_texture(device, units);
        self.offsets_len = units.max(1);
        self.offsets_written = None;
        self.looks_written = None;
        self.see_through = false;
        self.model_group = uniform_group(device, &self.uniform_layout, &self.model_uniforms, &self.offsets, &self.looks);
        self.world_group = uniform_group(device, &self.uniform_layout, &self.world_uniforms, &self.offsets, &self.looks);
        self.edge_group = uniform_group(device, &self.uniform_layout, &self.edge_uniforms, &self.offsets, &self.looks);
        self.sun_group = uniform_group(device, &self.uniform_layout, &self.sun_uniforms, &self.offsets, &self.looks);
    }

    fn upload_model(&mut self, device: &wgpu::Device, model: Option<&Arc<Model>>, units: Option<&Arc<ExplodeIndex>>) {
        let explode = units.map(Arc::as_ref);
        let id = model.map_or(0, |m| m.id);
        if id == self.model_id {
            return;
        }
        self.model_id = id;
        let previous = std::mem::replace(&mut self.model, model.cloned());
        let previous_units = std::mem::replace(&mut self.uploaded_units, units.cloned());
        let mut buffers = std::mem::take(&mut self.layers).into_iter();
        self.gpu_structural = None;
        self.structural_marked = Default::default();
        self.resize_offsets(device, explode.map_or(1, ExplodeIndex::len));
        let Some(model) = model else { return };
        // beside the datum grid: the structural instances, built on the load worker, with the units
        // of the exploded view written in
        if let Some(display) = &model.structural_display {
            self.gpu_structural = GpuStructural::new(device, display, explode.map_or(&[][..], ExplodeIndex::display_units));
            if self.gpu_structural.is_some() && self.structural.is_none() {
                self.structural = Some(StructuralPipelines::new(device, self.format, &self.uniform_layout));
            }
        }
        // the grid of cells the layers' triangles are put in
        let (low, high) = (Vec3::from(model.bounds.min), Vec3::from(model.bounds.max));
        let cell = ((high - low).max_element() / chunks::cells(model.triangle_count())).max(1e-3);
        // the heights of the model's clouds, for colouring them by height
        let heights = model.layers.iter().filter(|l| l.points && l.splats.is_none()).flat_map(|l| l.positions.chunks_exact(3).map(|p| p[2]));
        let (floor, top) = heights.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
        let kept: Vec<Option<GpuLayer>> = model.layers.iter().enumerate().map(|(l, layer)| {
            // A new scene id after an edit need not invalidate all reference buffers.
            // Chunk bounds are in model coordinates, independent of the grouping grid.
            let buffer = buffers.next()?;
            let unchanged = previous.as_ref().is_some_and(|old| {
                (!layer.points && layer.splats.is_none() && old.layers.shared_with(l, &model.layers))
                    || old.layers.get(l).is_some_and(|prior| same_mesh_buffers(prior, layer))
            });
            (unchanged && previous_units.as_ref().and_then(|e| e.vertex_units.get(l)) == explode.and_then(|e| e.vertex_units.get(l))).then_some(buffer)
        }).collect();
        // the triangles of the others in chunks: the first frame waits for it, so all at the same time
        let fresh = model.layers.iter().enumerate().filter(|(l, layer)| kept[*l].is_none() && !layer.points && layer.splats.is_none());
        let fresh = fresh.map(|(l, layer)| (layer, explode.and_then(|e| e.vertex_units.get(l)).map_or(&[][..], |u| u.as_slice()))).collect();
        let mut fresh = chunks::chunked_layers(fresh, low, cell).into_iter();
        for (layer, kept) in model.layers.iter().zip(kept) {
            if let Some(buffer) = kept {
                self.layers.push(buffer);
                continue;
            }
            let base = layer.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            let base = [base[0], base[1], base[2], 255];
            if layer.splats.is_some() {
                // drawn by `GpuSplats`: nothing here
                let empty = || device.create_buffer(&wgpu::BufferDescriptor { label: Some("o3v.layer.splats"), size: 4, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::INDEX, mapped_at_creation: false });
                self.layers.push(GpuLayer { mesh:None, vertices: empty(), indices: empty(), index_count: 0, points: 0, features: None, solid: None, lines: None, chunks: Vec::new() });
                continue;
            }
            if layer.points {
                self.layers.push(upload_points(device, layer, base, self.cloud_color, (floor, top)));
                continue;
            }
            let chunked = fresh.next().unwrap_or_default();
            self.layers.push(GpuLayer {
                mesh: Some(residency::MeshBuffers { state: residency::Resident::Empty, source: Some(chunked.indices), origin: low, cell, finish: None }),
                vertices: residency::empty(device),
                indices: residency::empty(device),
                index_count: layer.indices.len() as u32,
                points: 0,
                features: None,
                solid: None,
                lines: None,
                chunks: chunked.chunks,
            });
        }
        self.bodies = model.layers.iter().enumerate().map(|(l, layer)| {
            if layer.inside.is_empty() {
                return Vec::new();
            }
            let ids: std::collections::HashSet<u64> = layer.elements.iter().map(|e| e.0).collect();
            (0..model.layers.len()).filter(|&k| k != l && model.layers[k].elements.iter().any(|e| ids.contains(&e.0))).collect()
        }).collect();
    }

    /// Cut faces need the whole of each visible shell, including its back faces; not what lies
    /// within closed bodies, which their fill covers.
    fn ensure_solids(&mut self, device: &wgpu::Device, visible: &[bool]) {
        let Some(model) = self.model.clone() else { return };
        for (i, (gpu, layer)) in self.layers.iter_mut().zip(&model.layers).enumerate() {
            let all = self.closed.get(i) != Some(&true);
            let there = gpu.solid.as_ref().is_some_and(|s| s.all || !all);
            let Some(mesh) = gpu.mesh.as_ref().filter(|_| !there && visible.get(i).copied().unwrap_or(true)) else { continue };
            let (mut indices, bodies) = layer.solid_bodies(all);
            if let Some(places) = mesh.state.places(layer.vertex_count()) {
                indices.iter_mut().for_each(|v| *v = places[*v as usize]);
            }
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("o3v.layer.solid"),
                contents: bytemuck::cast_slice(if indices.is_empty() { &[0u32, 0, 0][..] } else { &indices }),
                usage: wgpu::BufferUsages::INDEX,
            });
            gpu.solid = Some(Solid { indices: buffer, bodies, all });
            self.solids_sent += 1;
        }
    }

    /// Finds what each face of the section cuts, when that may be other than it was: everything
    /// when `all` (moved apart, it is not where its boxes say).
    fn find_cut_solids(&mut self, cut: crate::section::Cut, visible: &[bool], all: bool) {
        let now = (self.model_id, cut, visible.to_vec(), all, self.solids_sent);
        if self.cap_for.as_ref() == Some(&now) {
            return;
        }
        for (face, draws) in self.cap_draws.iter_mut().enumerate() {
            draws.clear();
            if (face as u32 == crate::section::Cut::PLANE && cut.plane.is_none()) || ((face as u32) < crate::section::Cut::PLANE && cut.section.is_none()) {
                continue;
            }
            for (l, layer) in self.layers.iter().enumerate().filter(|(l, _)| visible.get(*l).copied().unwrap_or(true)) {
                for body in layer.solid.iter().flat_map(|s| &s.bodies) {
                    if all || cut.crosses(face as u32, body.min, body.max) {
                        chunks::add_range(draws, l as u32, body.from, body.to);
                    }
                }
            }
        }
        self.cap_for = Some(now);
    }

    /// Builds the line index buffers for visible layers on first use.
    fn ensure_edges(&mut self, device: &wgpu::Device, visible: &[bool]) {
        let Some(model) = self.model.clone() else { return };
        if self.layers.iter().zip(&model.layers).enumerate().all(|(i, (gpu, layer))| !visible.get(i).copied().unwrap_or(true) || layer.points || gpu.features.is_some()) {
            if self.in_window {
                EDGES_TO_COME.store(false, std::sync::atomic::Ordering::Relaxed);
            }
            return;
        }
        let slots = edge_slots(&model);
        let mut to_come = false;
        let mut to_find = Vec::new();
        for (i, (gpu, layer)) in self.layers.iter_mut().zip(&model.layers).enumerate() {
            if !visible.get(i).copied().unwrap_or(true) || layer.points || gpu.features.is_some() {
                continue;
            }
            // where only a part of the vertices is on the card: the edges of that part, by its numbers
            let there = gpu.mesh.as_ref().and_then(|m| m.state.places(layer.vertex_count()));
            // a window draws without them until they are found
            if self.in_window && !slots[i].found(layer, there.is_some()) {
                to_come = true;
                if slots[i].ask(there.is_some()) {
                    to_find.push((i, there.is_some()));
                }
                continue;
            }
            let found = slots[i].find(layer, there.is_some());
            let kept: Option<Vec<u32>> = there.as_ref().map(|there| found.chunks_exact(2).filter(|l| l.iter().all(|&v| there[v as usize] != u32::MAX)).flatten().copied().collect());
            let mut edges = chunks::ChunkedEdges::new(kept.as_deref().unwrap_or(&found), &layer.indices, layer.vertex_count(), &gpu.chunks);
            let mut lines = std::mem::take(&mut edges.lines);
            if let Some(there) = &there {
                lines.iter_mut().for_each(|v| *v = there[*v as usize]);
            }
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("o3v.layer.edges"),
                contents: bytemuck::cast_slice(&lines),
                usage: wgpu::BufferUsages::INDEX,
            });
            gpu.features = Some((buffer, edges));
        }
        if !to_find.is_empty() {
            std::thread::spawn(move || {
                crate::units::work_in_background();
                for (i, outer) in to_find {
                    slots[i].find(&model.layers[i], outer);
                }
            });
        }
        self.edges_missing = to_come;
        if self.in_window {
            EDGES_TO_COME.store(to_come, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The datum lines of the view shown (else the model's grids), built again when they move.
    fn upload_datum(&mut self, device: &wgpu::Device, primitive: &ScenePrimitive) {
        let segments: Vec<DatumSegment> = match (&primitive.datum, &primitive.model) {
            (Some(datum), _) => datum.to_vec(),
            (None, Some(model)) => model.project.grids.iter().flat_map(|g| g.points().windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()).collect(),
            (None, None) => Vec::new(),
        };
        if segments == self.datum_source && (self.datum.is_some() || segments.is_empty()) {
            return;
        }
        let vertices = datum_lines(&segments);
        self.datum = (!vertices.is_empty()).then(|| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("o3v.datum"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            (buffer, vertices.len() as u32)
        });
        self.datum_source = segments;
    }

    /// The lines drawn over the model, built again when they change.
    fn upload_overlay(&mut self, device: &wgpu::Device, primitive: &ScenePrimitive) {
        if Arc::ptr_eq(&primitive.overlay, &self.overlay_source) {
            return;
        }
        let vertices = overlay_lines(&primitive.overlay);
        self.overlay = (!vertices.is_empty()).then(|| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("o3v.overlay"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            (buffer, vertices.len() as u32)
        });
        self.overlay_source = primitive.overlay.clone();
    }

    /// The patterns of the materials, built again when they change.
    fn upload_patterns(&mut self, device: &wgpu::Device, primitive: &ScenePrimitive) {
        if Arc::ptr_eq(&primitive.patterns, &self.patterns_source) || (primitive.patterns.lines.is_empty() && self.patterns_source.lines.is_empty()) {
            return;
        }
        // by where they lie, as the chunks of the model
        let drawn = &primitive.patterns;
        let cell = primitive.model.as_ref().map_or(1.0, |m| (Vec3::from(m.bounds.max) - Vec3::from(m.bounds.min)).max_element() / chunks::cells(m.triangle_count())).max(1e-3);
        let mut order: Vec<u32> = Vec::with_capacity(drawn.lines.len());
        self.pattern_parts.clear();
        for &(layer, first, count) in &drawn.runs {
            let mut cells: std::collections::BTreeMap<[i32; 3], Vec<u32>> = Default::default();
            for k in first..first + count {
                let [a, b] = drawn.lines[k as usize].0.map(Vec3::from);
                cells.entry(((a + b) / 2.0 / cell).floor().as_ivec3().to_array()).or_default().push(k);
            }
            for lines in cells.into_values() {
                let ends = lines.iter().flat_map(|k| drawn.lines[*k as usize].0).map(Vec3::from);
                let (min, max) = ends.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
                self.pattern_parts.push((layer, order.len() as u32, lines.len() as u32, min, max));
                order.extend(lines);
            }
        }
        self.hidden_for = None;
        self.left = None;
        let vertices: Vec<Vertex> = order.iter().map(|k| &drawn.lines[*k as usize]).flat_map(|([a, b], color, unit)| [*a, *b].map(|p| Vertex { position: p, normal: [0.0, 0.0, 1.0], color: *color, unit: *unit })).collect();
        self.patterns = (!vertices.is_empty()).then(|| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("o3v.patterns"), contents: bytemuck::cast_slice(&vertices), usage: wgpu::BufferUsages::VERTEX }));
        self.patterns_source = primitive.patterns.clone();
    }

    /// The filled triangles of the overlay, built again when they change.
    fn upload_overlay_faces(&mut self, device: &wgpu::Device, primitive: &ScenePrimitive) {
        if Arc::ptr_eq(&primitive.faces, &self.overlay_faces_source) {
            return;
        }
        let vertices: Vec<Vertex> = primitive.faces.iter().flat_map(|(t, colors)| [0, 1, 2].map(|k| Vertex { position: t[k], normal: [0.0, 0.0, 1.0], color: colors[k], unit: 0 })).collect();
        self.overlay_faces = (!vertices.is_empty()).then(|| {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("o3v.overlay_faces"), contents: bytemuck::cast_slice(&vertices), usage: wgpu::BufferUsages::VERTEX });
            (buffer, vertices.len() as u32)
        });
        self.overlay_faces_source = primitive.faces.clone();
    }

    /// The cut faces in their hatches, built again when they change.
    fn upload_cut_faces(&mut self, device: &wgpu::Device, primitive: &ScenePrimitive) {
        if Arc::ptr_eq(&primitive.caps, &self.cut_source) {
            return;
        }
        let vertex = |p: [f32; 3], color: [u8; 4]| Vertex { position: p, normal: [0.0, 0.0, 1.0], color, unit: 0 };
        let buffer = |label, vertices: Vec<Vertex>| {
            (!vertices.is_empty()).then(|| {
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytemuck::cast_slice(&vertices), usage: wgpu::BufferUsages::VERTEX });
                (buffer, vertices.len() as u32)
            })
        };
        self.cut_faces = buffer("o3v.cut_faces", primitive.caps.triangles.iter().flat_map(|(t, color)| t.map(|p| vertex(p, *color))).collect());
        self.cut_lines = buffer("o3v.cut_lines", overlay_lines(&primitive.caps.lines));
        self.cut_source = primitive.caps.clone();
    }

    fn ensure_grid(&mut self, device: &wgpu::Device, bounds: &Bounds, settings: &RenderSettings) {
        let (center, extent, spacing, z) = grid_layout(bounds);
        let colour_key = |c: [f32; 4]| c.iter().fold(0i64, |k, v| k * 1000 + (v * 999.0) as i64);
        let key = [
            (center[0] / spacing).round() as i64,
            (center[1] / spacing).round() as i64,
            (extent / spacing).round() as i64,
            (spacing * 1e6) as i64 ^ ((z * 1000.0) as i64),
            colour_key(settings.grid_minor),
            colour_key(settings.grid_major),
        ];
        if self.grid.as_ref().is_some_and(|g| g.2 == key) {
            return;
        }
        let to8 = |c: [f32; 4]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let minor = to8(settings.grid_minor);
        let major = to8(settings.grid_major);
        let x_axis = [217, 70, 60, 255];
        let y_axis = [80, 170, 80, 255];
        let n = (extent / spacing).round() as i64;
        let cx = (center[0] / spacing).round() as i64;
        let cy = (center[1] / spacing).round() as i64;
        let mut vertices = Vec::new();
        let mut push = |a: [f32; 3], b: [f32; 3], color: [u8; 4]| {
            vertices.push(Vertex { position: a, normal: [0.0; 3], color, unit: 0 });
            vertices.push(Vertex { position: b, normal: [0.0; 3], color, unit: 0 });
        };
        let (x0, x1) = ((cx - n) as f32 * spacing, (cx + n) as f32 * spacing);
        let (y0, y1) = ((cy - n) as f32 * spacing, (cy + n) as f32 * spacing);
        for i in -n..=n {
            let gx = cx + i;
            let gy = cy + i;
            let colx = if gx == 0 { y_axis } else if gx % 10 == 0 { major } else { minor };
            let coly = if gy == 0 { x_axis } else if gy % 10 == 0 { major } else { minor };
            let x = gx as f32 * spacing;
            let y = gy as f32 * spacing;
            push([x, y0, z], [x, y1, z], colx);
            push([x0, y, z], [x1, y, z], coly);
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("o3v.grid"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.grid = Some((buffer, vertices.len() as u32, key));
    }

    /// Trades the picture drawn now for the one of the view beside it, or back.
    fn trade(&mut self, other: &mut Picture) {
        std::mem::swap(&mut self.targets, &mut other.targets);
        std::mem::swap(&mut self.blit_uniforms, &mut other.blit_uniforms);
        std::mem::swap(&mut self.rect, &mut other.rect);
        std::mem::swap(&mut self.last, &mut other.last);
        std::mem::swap(self.drawn.get_mut(), &mut other.drawn);
    }

    /// Prepares one of two pictures and draws it at once, in a submission of its own: both are
    /// drawn from the same buffers, which hold what the last one prepared wrote.
    fn prepare_half(&mut self, primitive: &ScenePrimitive, beside: bool, device: &wgpu::Device, queue: &wgpu::Queue, bounds: &Rectangle, viewport: &Viewport) {
        let mut other = beside.then(|| self.beside.take().unwrap_or_else(|| Picture { targets: None, blit_uniforms: blit_uniforms(device), rect: (0, 0, 1, 1), last: None, drawn: false }));
        // (what the graphics card said is hidden is of the view worked in)
        let hidden = other.as_mut().and_then(|other| {
            self.trade(other);
            self.hidden.take()
        });
        self.prepare(primitive, device, queue, bounds, viewport);
        if !self.kept && !primitive.settings.covered {
            if let Some(targets) = &self.targets {
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("o3v.half") });
                self.draw_scene(primitive, &mut encoder, targets);
                queue.submit([encoder.finish()]);
            }
            *self.drawn.get_mut() = true;
        }
        if let Some(mut other) = other {
            self.trade(&mut other);
            self.beside = Some(other);
            self.hidden = hidden;
        }
    }

    fn prepare(
        &mut self,
        primitive: &ScenePrimitive,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let scale = viewport.scale_factor();
        let target = viewport.physical_size();
        let x = ((bounds.x * scale).round().max(0.0) as u32).min(target.width.saturating_sub(1));
        let y = ((bounds.y * scale).round().max(0.0) as u32).min(target.height.saturating_sub(1));
        let w = ((bounds.width * scale).round() as u32).clamp(1, target.width - x);
        let h = ((bounds.height * scale).round() as u32).clamp(1, target.height - y);
        self.rect = (x, y, w, h);
        self.kept = !primitive.moving
            && (*self.drawn.get_mut() || primitive.settings.covered)
            && self.targets.as_ref().is_some_and(|t| t.size == (w, h))
            && self.last.as_ref().is_some_and(|(last, at)| *at == scale && last.draws_as(primitive));
        if self.kept {
            // only its place in the window may be another
            queue.write_buffer(&self.blit_uniforms, 0, bytemuck::cast_slice(&[x as f32, y as f32]));
            return;
        }
        *self.drawn.get_mut() = false;
        self.last = None;
        // the ambient shadows: in the shaded styles, read from the depth of the model
        let shaded = matches!(primitive.settings.mode, RenderMode::Solid | RenderMode::SolidEdges | RenderMode::Rendered);
        // the rendered view has its shadows whatever the switches of the others say
        let day = primitive.settings.mode == RenderMode::Rendered;
        let asked_sun = rendered::sun(&primitive.settings);
        if day && self.rendered.is_none() {
            self.rendered = Some(rendered::Rendered::new(device, self.format, &self.uniform_layout));
        }
        // The viewport requests a full frame at rest. Avoid a second geometry pass
        // and the screen-space shadow filter while navigating dense scenes.
        let light = primitive.model.as_ref().is_some_and(|m| !primitive.moving || m.triangle_count() < 250_000);
        self.shadows = (primitive.settings.ambient || day) && shaded && light;
        // the shadows of the sun, while it is up: with the hidden lines too
        let model_bounds = primitive.settings.bounds.or_else(|| primitive.model.as_ref().map(|m| transform_bounds(&m.bounds, &primitive.settings.model_matrix))).filter(Bounds::is_valid);
        let sun = asked_sun.filter(|sun| light && sun.z > 0.02 && primitive.settings.mode != RenderMode::Wireframe).zip(model_bounds);
        self.sun = sun.is_some();
        // the depth shading of the clouds, where the model has one
        self.dome = primitive.settings.cloud_depth && primitive.model.as_ref().is_some_and(|m| m.layers.iter().any(|l| l.points && l.splats.is_none()));
        self.ensure_targets(device, (w, h), self.sun, primitive.settings.ambient || asked_sun.is_some() || self.dome);
        let sun_texels = self.targets.as_ref().map_or(1, |t| t.sun_texels);
        let seen = primitive.camera.view_proj(w as f32 / h as f32);
        let sun = sun.map(|(sun, bounds)| (sun, bounds, suite_domain::view3d::sun::light(sun, &bounds, seen, sun_texels)));
        {
            let camera = &primitive.camera;
            let projection = camera.projection(w as f32 / h as f32);
            // pixels a metre is at depth 1 (perspective) or anywhere (parallel)
            let per_metre = projection.y_axis.y * h as f32 / 2.0;
            // the depth range, as `Camera::projection` sets it: a parallel view's from its start
            let (near, far) = match camera.depth_range() {
                (near, far) if camera.ortho => (0.0, far - near),
                (near, far) => (near.max(1e-4), far),
            };
            let on = if self.shadows { 1.0 } else { 0.0 };
            let parallel = if camera.ortho { 1.0 } else { 0.0 };
            let dome = if self.dome { 1.0 } else { 0.0 };
            let mut params: Vec<f32> = vec![x as f32, y as f32, 0.0, 0.0, on, parallel, near, far, per_metre, SHADOW_REACH, SHADOW_STRENGTH, SHADOW_DARKEST, dome, DOME_STRENGTH, (DOME_RADIUS * scale).max(1.0), 0.0];
            params.extend(seen.as_dmat4().inverse().as_mat4().to_cols_array());
            match &sun {
                Some((sun, bounds, light)) => {
                    params.extend(light.view_proj.to_cols_array());
                    params.extend([sun.x, sun.y, sun.z, 1.0]);
                    params.extend([light.size / sun_texels as f32, light.depth, suite_domain::view3d::sun::ground(bounds), if self.srgb { 1.0 } else { 0.0 }]);
                }
                None => params.extend([0.0; 24]),
            }
            queue.write_buffer(&self.blit_uniforms, 0, bytemuck::cast_slice(&params));
        }

        // another way to colour a cloud: its points are sent again
        if primitive.settings.cloud_color != self.cloud_color {
            self.cloud_color = primitive.settings.cloud_color;
            if self.model.as_ref().is_some_and(|m| m.layers.iter().any(|l| l.points)) {
                self.model_id = 0;
            }
        }
        self.upload_model(device, primitive.model.as_ref(), primitive.explode.as_ref());
        self.splats.upload(device, queue, &self.splat_pipeline, primitive.model.as_ref());
        {
            let camera = &primitive.camera;
            let forward = (camera.target - camera.eye()).normalize_or_zero();
            self.splats.prepare(queue, primitive.model.as_ref(), primitive.settings.model_matrix, camera.eye(), forward, (w, h));
        }
        self.upload_datum(device, primitive);
        self.upload_overlay(device, primitive);
        if !Arc::ptr_eq(&primitive.through, &self.through_source) {
            let vertices = overlay_lines(&primitive.through);
            self.through = (!vertices.is_empty()).then(|| {
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("o3v.through"), contents: bytemuck::cast_slice(&vertices), usage: wgpu::BufferUsages::VERTEX });
                (buffer, vertices.len() as u32)
            });
            self.through_source = primitive.through.clone();
        }
        self.upload_patterns(device, primitive);
        self.upload_overlay_faces(device, primitive);
        self.upload_cut_faces(device, primitive);
        self.gather_structural_marks(device, primitive);
        if !self.offsets_written.as_ref().is_some_and(|o| Arc::ptr_eq(o, &primitive.offsets) || **o == *primitive.offsets) {
            // all zero where it was written longer before: in its place, shown and not selected
            let mut offsets = primitive.offsets.as_ref().clone();
            offsets.resize(self.offsets_len, [0.0; 4]);
            write_offsets(queue, &self.offsets, &offsets);
            self.offsets_written = Some(primitive.offsets.clone());
            self.moved = primitive.offsets.iter().any(|o| o[0] != 0.0 || o[1] != 0.0 || o[2] != 0.0);
        }
        if !self.looks_written.as_ref().is_some_and(|o| Arc::ptr_eq(o, &primitive.looks) || **o == *primitive.looks) {
            // all zero where it was written longer before: as its material
            let mut looks = primitive.looks.as_ref().clone();
            looks.resize(self.offsets_len, [0.0; 4]);
            write_offsets(queue, &self.looks, &looks);
            self.see_through = primitive.looks.iter().any(|l| l[2] > 0.0);
            self.looks_written = Some(primitive.looks.clone());
        }
        let settings = &primitive.settings;
        if settings.grid {
            let world_bounds = settings
                .bounds
                .or_else(|| primitive.model.as_ref().map(|m| transform_bounds(&m.bounds, &settings.model_matrix)))
                .unwrap_or(Bounds { min: [-5.0, -5.0, 0.0], max: [5.0, 5.0, 0.0] });
            self.ensure_grid(device, &world_bounds, settings);
        }

        let camera = &primitive.camera;
        let view_proj = camera.view_proj(w as f32 / h as f32);
        let eye = camera.eye();
        let srgb = if self.srgb { 1.0 } else { 0.0 };
        let clip = settings.section.map(|s| s.uniform()).unwrap_or([[0.0, 0.0, 0.0, 1.0], [0.0; 4], [0.0; 4]]);
        let plane = settings.plane.unwrap_or([[0.0; 4]; 2]);
        // half the point size in clip units (x, y), for `vs_point`
        let point = settings.point_size.clamp(0.5, 32.0) * scale;
        // eye.w: 2 draws the faces white and unlit (hidden lines)
        let faces = if settings.mode == RenderMode::HiddenLine { 2.0 } else { 1.0 };
        let uniforms = |model: Mat4, line_scale: f32, clip: [[f32; 4]; 3], plane: [[f32; 4]; 2]| Uniforms {
            view_proj: view_proj.to_cols_array_2d(),
            model: model.to_cols_array_2d(),
            eye: [eye.x, eye.y, eye.z, faces],
            params: [srgb, line_scale, point / w as f32, point / h as f32],
            clip,
            cap: [CAP_COLOR[0], CAP_COLOR[1], CAP_COLOR[2], CAP_HATCH * viewport.scale_factor() as f32],
            plane,
            sun: sun.as_ref().map_or([0.0; 4], |(s, _, _)| [s.x, s.y, s.z, 1.0]),
        };
        // what of the layers this frame draws
        let sight = chunks::Sight {
            clip: view_proj * settings.model_matrix,
            eye: settings.model_matrix.inverse().transform_point3(eye),
            scale: camera.projection(w as f32 / h as f32).y_axis.y * h as f32 / 2.0,
            parallel: camera.ortho,
            all: self.moved,
            still: !primitive.moving,
            closed: false,
        };
        // The visibility proof uses this frame's geometry only. Cuts, per-unit
        // transparency and explosion invalidate that proof. Keep their usual path.
        static DISABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("O3V_NO_OCCLUSION").is_some());
        static STATS: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("O3V_CULL_STATS").is_some());
        let mut mask = suite_domain::view3d::occlusion::Occlusion::default();
        let enabled = !*DISABLED && !self.moved && !self.see_through
            && settings.mode != RenderMode::Wireframe
            && primitive.model.as_ref().is_some_and(|m| m.triangle_count() >= 50_000);
        // bars in their concrete show nowhere while that is there, opaque and whole
        // (nor where it is cut: the fill of the cut covers them)
        let cut = (settings.section.is_some() || settings.plane.is_some()).then(|| crate::section::Cut { section: settings.section, plane: settings.plane.map(|p| p[0]), model: settings.model_matrix });
        self.cuts = cut.is_some();
        let caps = cut.is_some() && settings.caps && settings.mode != RenderMode::Wireframe;
        let whole = !*DISABLED && !self.moved && !self.see_through && (cut.is_none() || caps) && settings.mode != RenderMode::Wireframe;
        let on = |l: usize| primitive.visible.get(l).copied().unwrap_or(true);
        self.closed = self.bodies.iter().map(|bodies| whole && !bodies.is_empty() && bodies.iter().all(|&l| on(l))).collect();
        let extent = primitive.model.as_ref().map_or(1.0, |m| (Vec3::from(m.bounds.max) - Vec3::from(m.bounds.min)).length());
        let margin = extent * 2e-4;
        let look = hidden::Look { clip: sight.clip, eye: sight.eye, size: extent };
        if let Some(hidden) = &mut self.hidden {
            hidden.collect(device);
            // the answers hold as long as the model shows as it did when they were asked
            // (they are only asked and used where nothing is moved or see-through)
            let same = self.hidden_for.as_ref().is_some_and(|(id, visible, offsets, of)| *id == self.model_id && *of == cut && *visible == primitive.visible && hides_alike(offsets, &primitive.offsets));
            if enabled && !same {
                let model = self.hidden_for.as_ref().map(|f| f.0);
                if model != Some(self.model_id) {
                    let mut n = 0;
                    self.first_box = self.layers.iter().map(|l| {
                        let first = n;
                        n += l.chunks.len() as u32;
                        first
                    }).collect();
                    let boxes = self.layers.iter().flat_map(|l| l.chunks.iter().map(|c| (c.min, c.max)));
                    hidden.set_boxes(device, boxes.chain(self.pattern_parts.iter().map(|p| (p.3, p.4))), margin);
                } else {
                    hidden.forget();
                }
                self.hidden_for = Some((self.model_id, primitive.visible.clone(), primitive.offsets.clone(), cut));
            } else if let Some(asked_for) = self.hidden_for.as_mut().filter(|_| same) {
                asked_for.2 = primitive.offsets.clone();
            }
        }
        // what the section cuts away as a whole (where it lies when nothing is moved)
        let leaves = cut.filter(|_| !self.moved && !*DISABLED);
        if let Some(cut) = leaves.filter(|cut| !self.left.as_ref().is_some_and(|(id, of, ..)| *id == self.model_id && of == cut)) {
            let layers = self.layers.iter().map(|l| l.chunks.iter().map(|c| cut.leaves(c.min, c.max)).collect()).collect();
            self.left = Some((self.model_id, cut, layers, self.pattern_parts.iter().map(|p| cut.leaves(p.3, p.4)).collect()));
        }
        let left = self.left.as_ref().filter(|_| leaves.is_some());
        // without the graphics card's answers: what single large faces prove
        // (a cut may take that face away)
        if enabled && self.hidden.is_none() && cut.is_none() {
            for (i, layer) in self.layers.iter().enumerate() {
                if primitive.visible.get(i).copied().unwrap_or(true) {
                    for face in layer.chunks.iter().flat_map(|c| &c.faces) {
                        mask.consider(face, sight.clip, &primitive.offsets);
                    }
                }
            }
        }
        self.lit_draws.clear();
        self.glass_draws.clear();
        self.parts.clear();
        self.behind.clear();
        self.pattern_draws.clear();
        let left_out = self.hidden.as_ref().filter(|_| enabled).map_or(&[][..], |h| h.left_out(&look, primitive.moving));
        for (l, layer) in self.layers.iter().enumerate() {
            if !primitive.visible.get(l).copied().unwrap_or(true) || layer.index_count == 0 {
                continue;
            }
            let first = self.first_box.get(l).map_or(0, |n| *n as usize);
            let hidden = left_out.get(first..first + layer.chunks.len()).unwrap_or(&[]);
            let from = [self.parts.len(), self.behind.len()];
            let sight = chunks::Sight { closed: self.closed.get(l) == Some(&true), ..sight };
            chunks::parts(&layer.chunks, &sight, l as u32, hidden, &mask, &mut self.parts, &mut self.behind);
            if let Some((_, _, left, _)) = left {
                for (parts, from) in [&mut self.parts, &mut self.behind].into_iter().zip(from) {
                    let mut n = from;
                    for k in from..parts.len() {
                        if left[l][parts[k].chunk as usize] {
                            parts.swap(n, k);
                            n += 1;
                        }
                    }
                    parts.truncate(n);
                }
            }
            for part in &self.parts[from[0]..] {
                let chunk = &layer.chunks[part.chunk as usize];
                let draws = if chunk.glass { &mut self.glass_draws } else { &mut self.lit_draws };
                chunks::add_range(draws, part.layer, chunk.start, chunk.start + chunk.end_of(part.steps));
            }
            // a unit made see-through by the view: its opaque surfaces blend in the glass pass
            if self.see_through {
                chunks::draws(&layer.chunks, &sight, false, l as u32, &mut self.glass_draws);
            }
        }
        // the patterns on what shows
        let first_pattern = self.first_box.last().zip(self.layers.last()).map_or(0, |(n, l)| *n as usize + l.chunks.len());
        let sides = chunks::Sides::new(&sight.clip);
        // what of all of it to ask about again, unless this very view was answered already
        let asks = self.hidden.as_ref().is_some_and(|h| enabled && !settings.covered && !h.knows(&look));
        let mut boxes = Vec::with_capacity(if asks { self.parts.len() + self.behind.len() } else { 0 });
        for (k, &(layer, first, count, min, max)) in self.pattern_parts.iter().enumerate() {
            let shows = primitive.visible.get(layer).copied().unwrap_or(true) && (sight.all || sides.meet(min, max) && left.is_none_or(|l| l.3[k]));
            let behind = left_out.get(first_pattern + k) == Some(&true);
            if shows && asks && hidden::before(&sight.clip, min, max, margin) {
                boxes.push(hidden::Asked { number: (first_pattern + k) as u32, triangles: count, behind });
            }
            if !shows || behind {
                continue;
            }
            match self.pattern_draws.last_mut() {
                Some((_, end)) if *end == first => *end = first + count,
                _ => self.pattern_draws.push((first, first + count)),
            }
        }
        if let Some(hidden) = self.hidden.as_mut().filter(|_| asks) {
            for (parts, behind) in [(&self.parts, false), (&self.behind, true)] {
                for part in parts {
                    let chunk = &self.layers[part.layer as usize].chunks[part.chunk as usize];
                    if hidden::before(&sight.clip, chunk.min, chunk.max, margin) {
                        boxes.push(hidden::Asked { number: self.first_box[part.layer as usize] + part.chunk, triangles: chunk.end_of(part.steps) / 3, behind });
                    }
                }
            }
            hidden.ask(boxes, look, primitive.moving);
        }
        // what the sun sees, in the frame or not: that throws its shadows
        self.sun_draws.clear();
        if let Some((_, _, light)) = &sun {
            let from_sun = chunks::Sight { clip: light.view_proj * settings.model_matrix, eye: Vec3::ZERO, scale: sun_texels as f32 / light.size, parallel: true, all: self.moved, still: !primitive.moving, closed: false };
            for (l, layer) in self.layers.iter().enumerate() {
                if primitive.visible.get(l).copied().unwrap_or(true) && layer.index_count > 0 {
                    let from_sun = chunks::Sight { closed: self.closed.get(l) == Some(&true), ..from_sun };
                    chunks::draws(&layer.chunks, &from_sun, false, l as u32, &mut self.sun_draws);
                }
            }
            queue.write_buffer(&self.sun_uniforms, 0, bytemuck::bytes_of(&Uniforms { view_proj: light.view_proj.to_cols_array_2d(), ..uniforms(settings.model_matrix, 1.0, clip, plane) }));
        }
        self.prepare_meshes(device,primitive,caps,*STATS);
        self.edge_draws.clear();
        self.edges_missing = false;
        if !settings.mode.edged() && self.in_window {
            EDGES_TO_COME.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        if settings.mode.edged() {
            self.ensure_edges(device,&primitive.visible);
            // (measuring without it all: every chunk, in view or not)
            let all: Vec<chunks::Part> = if *DISABLED {
                self.layers.iter().enumerate().filter(|(l, _)| primitive.visible.get(*l).copied().unwrap_or(true))
                    .flat_map(|(l, layer)| layer.chunks.iter().enumerate().map(move |(k, c)| chunks::Part { layer: l as u32, chunk: k as u32, steps: c.steps.len() as u32 })).collect()
            } else {
                Vec::new()
            };
            for part in if *DISABLED { &all } else { &self.parts } {
                if let Some((_, edges)) = &self.layers[part.layer as usize].features {
                    let (from, to) = edges.range(part.chunk, part.steps);
                    chunks::add_range(&mut self.edge_draws, part.layer, from, to);
                }
            }
        }
        if let Some(cut) = cut.filter(|_| caps) {
            self.ensure_solids(device, &primitive.visible);
            self.find_cut_solids(cut, &primitive.visible, self.moved || *DISABLED);
        }
        if *STATS {
            let submitted: u64 = self.lit_draws.iter().chain(&self.glass_draws).map(|(_, a, b)| u64::from((b-a)/3)).sum();
            let skipped: u64 = self.behind.iter().map(|p| u64::from(self.layers[p.layer as usize].chunks[p.chunk as usize].end_of(p.steps) / 3)).sum();
            let edges: u64 = self.edge_draws.iter().map(|(_, a, b)| u64::from((b-a)/2)).sum();
            let patterns: u64 = self.pattern_draws.iter().map(|(a, b)| u64::from(b-a)).sum();
            eprintln!("visibility enabled={enabled} submitted={submitted} occluded={skipped} edges={edges} patterns={patterns} parts={}+{}", self.parts.len(), self.behind.len());
        }
        // the edges darker than their colour; black in hidden lines
        let wire_scale = match settings.mode {
            RenderMode::SolidEdges => 0.35,
            RenderMode::HiddenLine => 0.0,
            _ => 0.8,
        };
        queue.write_buffer(&self.model_uniforms, 0, bytemuck::bytes_of(&uniforms(settings.model_matrix, 1.0, clip, plane)));
        queue.write_buffer(&self.edge_uniforms, 0, bytemuck::bytes_of(&uniforms(settings.model_matrix, wire_scale, clip, plane)));
        // the grid is never cut
        let no_clip = [[0.0, 0.0, 0.0, 1.0], [0.0; 4], [0.0; 4]];
        queue.write_buffer(&self.world_uniforms, 0, bytemuck::bytes_of(&uniforms(Mat4::IDENTITY, 1.0, no_clip, [[0.0; 4]; 2])));
        if let Some(rendered) = self.rendered.as_ref().filter(|_| rendered::sky_shows(primitive)) {
            rendered.look(queue, camera, w as f32 / h as f32, uniforms(Mat4::IDENTITY, 1.0, no_clip, [[0.0; 4]; 2]));
        }
        if let (Some(structural), Some(_)) = (&self.structural, &self.gpu_structural) {
            let proj11 = camera.projection(w as f32 / h as f32).y_axis.y;
            let logical = (w as f32 / scale, h as f32 / scale);
            structural.write(queue, &StructUniforms::new(logical, proj11, settings.background, &Lod::default()));
        }
        let asks = self.hidden.as_ref().is_some_and(hidden::Hidden::asks);
        if !primitive.moving && !asks && !self.edges_missing {
            self.last = Some((primitive.clone(), scale));
        }
    }

    /// Draws index ranges of the layers (layer, first index, end), as `prepare` chose them.
    fn draw_layers(&self, pass: &mut wgpu::RenderPass<'_>, draws: &[(u32, u32, u32)]) {
        let mut bound = u32::MAX;
        for &(l, from, to) in draws {
            let Some(layer) = self.layers.get(l as usize) else { continue };
            if l != bound {
                pass.set_vertex_buffer(0, layer.vertices.slice(..));
                pass.set_index_buffer(layer.indices.slice(..), wgpu::IndexFormat::Uint32);
                bound = l;
            }
            pass.draw_indexed(from..to, 0, 0..1);
        }
    }

    /// Gathers the instances of the structural selection and hover into buffers of their own when
    /// they changed (another `Arc`), so drawing them costs a draw per pipeline whatever their size.
    fn gather_structural_marks(&mut self, device: &wgpu::Device, primitive: &ScenePrimitive) {
        let display = primitive.model.as_ref().and_then(|m| m.structural_display.as_ref()).filter(|_| self.gpu_structural.is_some());
        let units = primitive.explode.as_deref().map_or(&[][..], ExplodeIndex::display_units);
        for (k, marks) in [&primitive.structural_selected, &primitive.structural_hovered].into_iter().enumerate() {
            let (last, gathered) = &mut self.structural_marked[k];
            if Arc::ptr_eq(last, marks) {
                continue;
            }
            *last = marks.clone();
            *gathered = display.and_then(|d| GpuStructural::gather(device, d, units, marks));
        }
    }

    fn render(
        &self,
        primitive: &ScenePrimitive,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        if primitive.settings.covered {
            return;
        }
        let (targets, rect) = match (&self.beside, primitive.half) {
            (Some(beside), Half::Beside) => (&beside.targets, beside.rect),
            _ => (&self.targets, self.rect),
        };
        let Some(targets) = targets else { return };
        // (one of two was drawn when it was prepared)
        if primitive.half == Half::Whole && !self.kept {
            self.draw_scene(primitive, encoder, targets);
            self.drawn.store(true, std::sync::atomic::Ordering::Relaxed);
        }

        // Copy into iced's frame
        let (x, y, w, h) = rect;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("o3v.blit.pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
        pass.set_scissor_rect(clip_bounds.x, clip_bounds.y, clip_bounds.width, clip_bounds.height);
        pass.set_pipeline(&self.blit);
        pass.set_bind_group(0, &targets.blit_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Draws the scene into the textures it is copied from into the window.
    fn draw_scene(&self, primitive: &ScenePrimitive, encoder: &mut wgpu::CommandEncoder, targets: &Targets) {
        let bg = primitive.settings.background;
        let clear = if self.srgb {
            wgpu::Color { r: to_linear(bg[0]), g: to_linear(bg[1]), b: to_linear(bg[2]), a: 1.0 }
        } else {
            wgpu::Color { r: bg[0] as f64, g: bg[1] as f64, b: bg[2] as f64, a: 1.0 }
        };
        let whole = !self.cuts && !self.see_through;
        let depth_alone = if whole { &self.whole_depth } else { &self.shadow_depth };
        // how far the opaque surfaces lie from the sun
        if self.sun {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("o3v.sun_depth.pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.sun_depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(depth_alone);
            pass.set_bind_group(0, &self.sun_group, &[]);
            self.draw_layers(&mut pass, &self.sun_draws);
        }
        // the depth of the opaque surfaces for the shadows, before the frame itself
        if self.shadows || self.dome || self.sun {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("o3v.shadow_depth.pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.shadow_depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(depth_alone);
            pass.set_bind_group(0, &self.model_group, &[]);
            self.draw_layers(&mut pass, &self.lit_draws);
        }
        // the same with the points of the clouds over it, for their depth shading
        if self.dome {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("o3v.cloud_depth.pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.cloud_depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(depth_alone);
            pass.set_bind_group(0, &self.model_group, &[]);
            self.draw_layers(&mut pass, &self.lit_draws);
            pass.set_pipeline(&self.points_depth);
            pass.set_bind_group(0, &self.model_group, &[]);
            let shown: u64 = self.layers.iter().enumerate().filter(|(i, _)| primitive.visible.get(*i).copied().unwrap_or(true)).map(|(_, l)| u64::from(l.points)).sum();
            for (i, layer) in self.layers.iter().enumerate() {
                if primitive.visible.get(i).copied().unwrap_or(true) && layer.points > 0 {
                    pass.set_vertex_buffer(0, layer.vertices.slice(..));
                    pass.draw(0..4, 0..points_drawn(layer.points, shown, primitive.moving));
                }
            }
        }
        {
            let hidden = self.hidden.as_ref().filter(|h| h.asks());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("o3v.scene.pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.msaa,
                    depth_slice: None,
                    resolve_target: Some(&targets.resolve),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                timestamp_writes: None,
                occlusion_query_set: hidden.map(|h| &h.queries),
            });

            let mode = primitive.settings.mode;
            let visible = |i: usize| primitive.visible.get(i).copied().unwrap_or(true);

            let rendered = self.rendered.as_ref().filter(|_| mode == RenderMode::Rendered);
            if let Some(rendered) = rendered.filter(|_| rendered::sky_shows(primitive)) {
                pass.set_pipeline(&rendered.sky);
                pass.set_bind_group(0, &rendered.sky_group, &[]);
                pass.draw(0..3, 0..1);
            }
            let (lit, whole_lit, glass) = rendered.map_or((&self.lit, &self.whole_lit, &self.glass), |r| (&r.lit, &r.whole_lit, &r.glass));
            if mode != RenderMode::Wireframe {
                pass.set_pipeline(if whole { whole_lit } else { lit });
                pass.set_bind_group(0, &self.model_group, &[]);
                self.draw_layers(&mut pass, &self.lit_draws);
            }
            if let Some(hidden) = hidden {
                hidden.draw(&mut pass, &self.model_group);
            }
            // point clouds in every mode: they have no faces or edges
            if self.layers.iter().any(|l| l.points > 0) {
                pass.set_pipeline(&self.points);
                pass.set_bind_group(0, &self.model_group, &[]);
                let shown: u64 = self.layers.iter().enumerate().filter(|(i, _)| visible(*i)).map(|(_, l)| u64::from(l.points)).sum();
                for (i, layer) in self.layers.iter().enumerate() {
                    if visible(i) && layer.points > 0 {
                        pass.set_vertex_buffer(0, layer.vertices.slice(..));
                        pass.draw(0..4, 0..points_drawn(layer.points, shown, primitive.moving));
                    }
                }
            }
            // the patterns of the materials on the surfaces, off with their layers
            if let Some(patterns) = self.patterns.as_ref().filter(|_| !matches!(mode, RenderMode::Wireframe | RenderMode::Rendered)) {
                pass.set_pipeline(&self.pattern_lines);
                pass.set_bind_group(0, &self.model_group, &[]);
                pass.set_vertex_buffer(0, patterns.slice(..));
                for &(from, to) in &self.pattern_draws {
                    pass.draw(from * 2..to * 2, 0..1);
                }
            }
            // splat scenes in every mode, over the opaque surfaces and clouds
            if !self.splats.is_empty() {
                self.splats.draw(&mut pass, &self.splat_pipeline, &self.model_group, visible);
            }
            // the layers' own lines (curves, text, hatches) in every mode, unlit in their colours
            if self.layers.iter().any(|l| l.lines.is_some()) {
                pass.set_pipeline(&self.curves);
                pass.set_bind_group(0, &self.model_group, &[]);
                for (i, layer) in self.layers.iter().enumerate() {
                    if let (true, Some((lines, count))) = (visible(i), &layer.lines) {
                        pass.set_vertex_buffer(0, layer.vertices.slice(..));
                        pass.set_index_buffer(lines.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..*count, 0, 0..1);
                    }
                }
            }
            // member axes and nodes, after the lit layers and point clouds, before the cut fill
            if let (Some(structural), Some(gpu)) = (&self.structural, &self.gpu_structural) {
                pass.set_bind_group(0, &self.model_group, &[]);
                let [(_, selected), (_, hovered)] = &self.structural_marked;
                structural.draw(&mut pass, gpu, primitive.structural_shown.as_deref(), selected.as_ref(), hovered.as_ref());
            }
            // the solids of the overlay: unlit, in the depth of the model
            if let Some((faces, count)) = &self.overlay_faces {
                pass.set_pipeline(&self.flat);
                pass.set_bind_group(0, &self.world_group, &[]);
                pass.set_vertex_buffer(0, faces.slice(..));
                pass.draw(0..*count, 0..1);
            }
            if primitive.settings.caps && mode != RenderMode::Wireframe {
                pass.set_bind_group(0, &self.model_group, &[]);
                pass.set_stencil_reference(0);
                let mut faces = primitive.settings.section.map(|s| cap_faces(&s, &primitive.camera)).unwrap_or_default();
                if primitive.settings.plane.is_some_and(|p| plane_cap_visible(p[0], &primitive.camera)) {
                    faces.push(6);
                }
                // the fill is one square as large as the model, whose depth is not exact close by:
                // under drawn cut faces it leaves none, so they always lie over it
                let fill = if self.cut_faces.is_some() { &self.cap_under } else { &self.cap };
                for face in faces {
                    // the layers with solids this face cuts, eight at a time: each counts in a bit
                    // of its own, and the face is filled where any of them is cut
                    let solids: Vec<&[(u32, u32, u32)]> = self.cap_draws[face as usize].chunk_by(|a, b| a.0 == b.0).collect();
                    for group in solids.chunks(self.face_count.len()) {
                        pass.set_pipeline(&self.stencil_clear);
                        pass.draw(0..3, 0..1);
                        for (draws, count_bit) in group.iter().zip(&self.face_count) {
                            let layer = &self.layers[draws[0].0 as usize];
                            let Some(solid) = &layer.solid else { continue };
                            pass.set_pipeline(count_bit);
                            pass.set_vertex_buffer(0, layer.vertices.slice(..));
                            pass.set_index_buffer(solid.indices.slice(..), wgpu::IndexFormat::Uint32);
                            for &(_, from, to) in *draws {
                                pass.draw_indexed(from..to, 0, face..face + 1);
                            }
                        }
                        pass.set_pipeline(fill);
                        pass.draw(0..6, face..face + 1);
                    }
                }
                // the cut faces in their hatches, over that fill
                for (pipeline, drawn) in [(&self.flat, &self.cut_faces), (&self.flat_lines, &self.cut_lines)] {
                    if let Some((vertices, count)) = drawn {
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(0, &self.world_group, &[]);
                        pass.set_vertex_buffer(0, vertices.slice(..));
                        pass.draw(0..*count, 0..1);
                    }
                }
            }
            if mode != RenderMode::Wireframe {
                pass.set_pipeline(glass);
                pass.set_bind_group(0, &self.model_group, &[]);
                self.draw_layers(&mut pass, &self.glass_draws);
            }
            pass.set_pipeline(if self.cuts { &self.lines } else { &self.whole_lines });
            if mode.edged() {
                pass.set_bind_group(0, &self.edge_group, &[]);
                let mut bound = u32::MAX;
                for &(l, from, to) in &self.edge_draws {
                    let layer = &self.layers[l as usize];
                    let Some((edges, _)) = &layer.features else { continue };
                    if l != bound {
                        pass.set_vertex_buffer(0, layer.vertices.slice(..));
                        pass.set_index_buffer(edges.slice(..), wgpu::IndexFormat::Uint32);
                        bound = l;
                    }
                    pass.draw_indexed(from..to, 0, 0..1);
                }
            }
            if let (true, Some((datum, count))) = (primitive.settings.grids, &self.datum) {
                pass.set_bind_group(0, &self.world_group, &[]);
                pass.set_vertex_buffer(0, datum.slice(..));
                pass.draw(0..*count, 0..1);
            }
            if let Some((overlay, count)) = &self.overlay {
                pass.set_bind_group(0, &self.world_group, &[]);
                pass.set_vertex_buffer(0, overlay.slice(..));
                pass.draw(0..*count, 0..1);
            }
            if primitive.settings.grid {
                if let Some((grid, count, _)) = &self.grid {
                    pass.set_bind_group(0, &self.world_group, &[]);
                    pass.set_vertex_buffer(0, grid.slice(..));
                    pass.draw(0..*count, 0..1);
                }
            }
            if let Some((through, count)) = &self.through {
                pass.set_pipeline(&self.through_lines);
                pass.set_bind_group(0, &self.world_group, &[]);
                pass.set_vertex_buffer(0, through.slice(..));
                pass.draw(0..*count, 0..1);
            }
        }

        if let Some(hidden) = &self.hidden {
            hidden.send(encoder);
        }
    }
}

/// At most this many points are drawn while the view moves, over all the clouds shown: a frame
/// of a turning view takes a fraction of the time, and the full cloud is back when it rests.
pub const MOVING_POINTS: u32 = 1_500_000;

/// The step by which the points of a cloud of `n` points are laid in their buffer: the point at
/// place k of the buffer is point (k * step) mod n of the cloud. The step is near n times the
/// golden ratio and shares no divisor with n, so every point is laid once and any first part of
/// the buffer is spread evenly over the cloud as its file has it.
pub fn spread_step(n: usize) -> usize {
    fn gcd(a: usize, b: usize) -> usize {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    if n < 3 {
        return 1;
    }
    let mut step = ((n as f64) * 0.618_033_988_75) as usize;
    while gcd(step.max(1), n) != 1 {
        step += 1;
    }
    step.max(1) % n
}

/// How many of a layer's `points` are drawn: all of them when the view rests, and while it moves
/// its share of [`MOVING_POINTS`] among the `shown` points of all clouds.
pub fn points_drawn(points: u32, shown: u64, moving: bool) -> u32 {
    if !moving || shown <= u64::from(MOVING_POINTS) {
        return points;
    }
    ((u64::from(points) * u64::from(MOVING_POINTS)) / shown).max(1) as u32
}

/// The points of a point cloud layer as an instance buffer, written straight into the mapped
/// buffer (no second copy of a large cloud in memory). Points without a colour take `base`;
/// `color` says how they are coloured, `heights` the lowest and highest point of their cloud.
fn upload_points(device: &wgpu::Device, layer: &crate::model::Layer, base: [u8; 4], color: crate::cloud_color::CloudColor, heights: (f32, f32)) -> GpuLayer {
    let span = (heights.1 - heights.0).max(1e-6);
    let n = layer.vertex_count();
    let size = std::mem::size_of::<PointVertex>();
    let vertices = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("o3v.layer.points"),
        size: (n.max(1) * size) as u64,
        usage: wgpu::BufferUsages::VERTEX,
        mapped_at_creation: true,
    });
    {
        let mut view = vertices.slice(..).get_mapped_range_mut();
        let out: &mut [PointVertex] = bytemuck::cast_slice_mut(&mut view[..n * size]);
        // in a spread order ([`spread_step`]): any first part of the buffer is an even sample of
        // the cloud, which is what is drawn while the view moves
        let step = spread_step(n);
        let mut i = 0;
        for v in out.iter_mut() {
            let p = &layer.positions[3 * i..3 * i + 3];
            let stored = layer.colors.as_ref().and_then(|c| c.get(i).copied()).unwrap_or(base);
            *v = PointVertex { position: [p[0], p[1], p[2]], color: color.of(stored, (p[2] - heights.0) / span, base) };
            i = (i + step) % n;
        }
    }
    vertices.unmap();
    let indices = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("o3v.layer.indices"),
        size: 4,
        usage: wgpu::BufferUsages::INDEX,
        mapped_at_creation: false,
    });
    GpuLayer { mesh:None, vertices, indices, index_count: 0, points: n as u32, features: None, solid: None, lines: None, chunks: Vec::new() }
}

/// Units per row of the offsets texture; `OFFSETS_WIDTH` in scene.wgsl. With WebGL2's 2048 rows
/// that leaves room for two million units.
const OFFSETS_WIDTH: usize = 1024;

/// The state of `units` units (at least one), zero: the offset of the exploded view and the
/// flags of `crate::units`. A float texture rather than a storage buffer, so the scene also
/// draws through WebGL2.
fn offsets_texture(device: &wgpu::Device, units: usize) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("o3v.explode.offsets"),
        size: wgpu::Extent3d { width: OFFSETS_WIDTH as u32, height: units.max(1).div_ceil(OFFSETS_WIDTH) as u32, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// Writes the unit state (`crate::units::unit_state`) into the texture from unit 0, the last
/// row padded with zeros.
fn write_offsets(queue: &wgpu::Queue, texture: &wgpu::Texture, offsets: &[[f32; 4]]) {
    let rows = offsets.len().div_ceil(OFFSETS_WIDTH);
    let mut data = offsets.to_vec();
    data.resize(rows * OFFSETS_WIDTH, [0.0; 4]);
    queue.write_texture(
        texture.as_image_copy(),
        bytemuck::cast_slice(&data),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some((OFFSETS_WIDTH * std::mem::size_of::<[f32; 4]>()) as u32),
            rows_per_image: Some(rows as u32),
        },
        wgpu::Extent3d { width: OFFSETS_WIDTH as u32, height: rows as u32, depth_or_array_layers: 1 },
    );
}

/// A bind group of the scene shader: its uniforms and the offsets of the exploded view.
fn uniform_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, uniforms: &wgpu::Buffer, offsets: &wgpu::Texture, looks: &wgpu::Texture) -> wgpu::BindGroup {
    let offsets = offsets.create_view(&wgpu::TextureViewDescriptor::default());
    let looks = looks.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("o3v.uniforms"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&offsets) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&looks) },
        ],
    })
}

/// The lines drawn over the model as a line list, solid, each in its own colour.
fn overlay_lines(lines: &[crate::views3d::Colored]) -> Vec<Vertex> {
    let vertex = |p: [f32; 3], color: [u8; 4]| Vertex { position: p, normal: [0.0, 0.0, 1.0], color, unit: 0 };
    lines.iter().flat_map(|([a, b], color)| [vertex(*a, *color), vertex(*b, *color)]).collect()
}

/// Grid lines and levels as a dash-dot line list (Revit's grid line pattern: long dash, gap, dot,
/// gap) in a neutral grey that reads on light and dark backgrounds.
fn datum_lines(segments: &[DatumSegment]) -> Vec<Vertex> {
    let color = [120, 122, 132, 230];
    let vertex = |p: Vec3| Vertex { position: p.to_array(), normal: [0.0, 0.0, 1.0], color, unit: 0 };
    let mut out = Vec::new();
    for [a, b] in segments {
        let (a, b) = (Vec3::from_array(*a), Vec3::from_array(*b));
        crate::annotations::datum_strokes(a,b, |start,end| {
            out.push(vertex(start));
            out.push(vertex(end));
        });
    }
    out
}

/// The box faces (axis * 2 + 1 for the max face) whose cut can be seen: the camera is on the
/// side the box cuts away (perspective), or looks into the face (orthographic).
fn cap_faces(section: &SectionBox, camera: &Camera) -> Vec<u32> {
    let eye = section.to_local(camera.eye());
    let dir = section.to_local(section.pivot + (camera.target - camera.eye()).normalize_or_zero()) - section.pivot;
    (0..6u32)
        .filter(|&face| {
            let axis = (face / 2) as usize;
            let is_min = face % 2 == 0;
            match (camera.ortho, is_min) {
                (true, true) => dir[axis] > 0.0,
                (true, false) => dir[axis] < 0.0,
                (false, true) => eye[axis] < section.min[axis],
                (false, false) => eye[axis] > section.max[axis],
            }
        })
        .collect()
}

/// Whether the cut of the section plane (normal + offset) can be seen: the camera is on the side
/// it cuts away (perspective), or looks against its normal (orthographic).
fn plane_cap_visible(plane: [f32; 4], camera: &Camera) -> bool {
    let n = Vec3::new(plane[0], plane[1], plane[2]);
    if camera.ortho {
        n.dot(camera.target - camera.eye()) < 0.0
    } else {
        n.dot(camera.eye()) > plane[3]
    }
}

/// Grid placement for world bounds: (centre, half extent, spacing, z).
fn grid_layout(bounds: &Bounds) -> ([f32; 2], f32, f32, f32) {
    let size = bounds.size();
    let span = size[0].max(size[1]).max(1e-3);
    // ~20-50 cells across the model, on a 1-2-5 sequence
    let raw = span / 20.0;
    let mag = 10f32.powf(raw.log10().floor());
    let spacing = [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    let extent = (span * 0.5 * 1.6 / spacing).ceil() * spacing;
    let c = bounds.center();
    // The working grid stays on the project datum regardless of pile depth.
    ([c[0], c[1]], extent, spacing, 0.0)
}

pub use crate::model::transform_bounds;

/// The feature edges of a layer, found once: of all of it, and of what shows while the bodies of
/// its elements are closed (`Layer::inside` left out: the bars of a building take many times as
/// long as the rest of it, and hardly ever show).
#[derive(Default)]
struct LayerEdges {
    all: std::sync::OnceLock<Arc<Vec<u32>>>,
    outer: std::sync::OnceLock<Arc<Vec<u32>>>,
    /// A thread finds them, or is about to: all, and what shows.
    asked: [std::sync::atomic::AtomicBool; 2],
}

impl LayerEdges {
    /// The edges as found ahead, else found now (waiting for the thread that is at it).
    fn find(&self, layer: &crate::model::Layer, outer: bool) -> Arc<Vec<u32>> {
        let of = |indices: &[u32]| Arc::new(if layer.points { Vec::new() } else { feature_edges(&layer.positions, indices, 25.0) });
        if !outer || layer.inside.is_empty() {
            return self.all.get_or_init(|| of(&layer.indices)).clone();
        }
        self.outer.get_or_init(|| {
            let mut indices = Vec::with_capacity(layer.indices.len());
            let mut at = 0;
            for &(first, count) in &layer.inside {
                indices.extend_from_slice(&layer.indices[at..first as usize]);
                at = (first + count) as usize;
            }
            indices.extend_from_slice(&layer.indices[at..]);
            of(&indices)
        }).clone()
    }

    /// Whether nobody was at it yet; from now on somebody is.
    fn ask(&self, outer: bool) -> bool {
        !self.asked[usize::from(outer)].swap(true, std::sync::atomic::Ordering::Relaxed)
    }

    fn found(&self, layer: &crate::model::Layer, outer: bool) -> bool {
        if outer && !layer.inside.is_empty() { self.outer.get().is_some() } else { self.all.get().is_some() }
    }
}

/// The edges of the model shown, found ahead on a thread of their own when it comes in
/// ([`precompute_edges`]), so wireframe and hidden lines show without the window waiting for them
/// (a large model takes seconds). Of one model at a time; what an edit leaves as it was keeps
/// what was found of it.
type KeptEdges = (u64, Vec<(std::sync::Weak<crate::model::Layer>, Arc<LayerEdges>)>);
static EDGES: std::sync::Mutex<Option<KeptEdges>> = std::sync::Mutex::new(None);

/// Edges are being found that the last frame went without: it is drawn again when they are there.
static EDGES_TO_COME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn edges_to_come() -> bool {
    EDGES_TO_COME.load(std::sync::atomic::Ordering::Relaxed)
}

/// A place for the edges of each of the `layers`: for one that was there `before`, the place it had.
fn slots_for(layers: &crate::model::Layers, before: &[(std::sync::Weak<crate::model::Layer>, Arc<LayerEdges>)]) -> Vec<(std::sync::Weak<crate::model::Layer>, Arc<LayerEdges>)> {
    layers.shared().map(|layer| {
        let weak = Arc::downgrade(layer);
        let same = before.iter().find(|(old, _)| old.ptr_eq(&weak)).map(|(_, slot)| slot.clone());
        (weak, same.unwrap_or_default())
    }).collect()
}

/// The place the edges of each layer of `model` are kept.
fn edge_slots(model: &Model) -> Vec<Arc<LayerEdges>> {
    let mut kept = EDGES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, slots)) = kept.as_ref().filter(|(id, slots)| *id == model.id && slots.len() == model.layers.len()) {
        return slots.iter().map(|s| s.1.clone()).collect();
    }
    let before = kept.take().map_or_else(Vec::new, |k| k.1);
    let slots = slots_for(&model.layers, &before);
    let made = slots.iter().map(|s| s.1.clone()).collect();
    *kept = Some((model.id, slots));
    made
}

/// Whether every layer whose edges are kept in `slots` is gone.
fn all_gone(slots: &[(std::sync::Weak<crate::model::Layer>, Arc<LayerEdges>)]) -> bool {
    slots.iter().all(|(layer, _)| layer.strong_count() == 0)
}

/// Lets go of the edges kept of a model that is closed: nothing asks for them any more, and they
/// would stay until another model is shown.
pub fn release_edges() {
    let mut kept = EDGES.lock().unwrap_or_else(|e| e.into_inner());
    if kept.as_ref().is_some_and(|(_, slots)| all_gone(slots)) {
        *kept = None;
    }
}

/// Whether two states of the units (`crate::units`) hide the same ones: a selection hides nothing,
/// and leaves standing what is known to lie behind something.
fn hides_alike(a: &Arc<Vec<[f32; 4]>>, b: &Arc<Vec<[f32; 4]>>) -> bool {
    let hidden = |all: &[[f32; 4]], k: usize| all.get(k).is_some_and(|u| u[3] as u8 & crate::units::UNIT_HIDDEN != 0);
    Arc::ptr_eq(a, b) || (0..a.len().max(b.len())).all(|k| hidden(a, k) == hidden(b, k))
}

fn same_mesh_buffers(a: &crate::model::Layer, b: &crate::model::Layer) -> bool {
    !a.points && !b.points && a.splats.is_none() && b.splats.is_none()
        && a.color == b.color && a.elements == b.elements && a.inside == b.inside && a.indices == b.indices
        && a.lines == b.lines && a.colors == b.colors
        && bytemuck::cast_slice::<f32, u8>(&a.positions) == bytemuck::cast_slice::<f32, u8>(&b.positions)
        && bytemuck::cast_slice::<f32, u8>(&a.normals) == bytemuck::cast_slice::<f32, u8>(&b.normals)
}

/// Finds the feature edges of a model's layers ahead, on a thread of its own (in the browser
/// they are found when first drawn). The thread holds a layer only while it is at it: a project
/// that is closed meanwhile is let go of, and what is left of it is not looked for.
pub fn precompute_edges(model: &Arc<Model>, pick: Option<Arc<std::sync::OnceLock<crate::scene::pick::PickIndex>>>) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // the slots now, so a model that came in later is not overtaken by this one
        let slots = edge_slots(model);
        slots.iter().for_each(|s| {
            s.ask(true);
        });
        let layers: Vec<_> = model.layers.shared().map(Arc::downgrade).collect();
        let pick = pick.map(|slot| (slot, model.clone()));
        std::thread::spawn(move || {
            crate::units::work_in_background();
            if let Some((slot, model)) = pick {
                slot.get_or_init(|| crate::scene::pick::PickIndex::new(&model));
            }
            for (slot, layer) in slots.iter().zip(&layers) {
                if let Some(layer) = layer.upgrade() {
                    slot.find(&layer, true);
                }
            }
            // (closed while it was at the last of them)
            release_edges();
        });
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (model, pick);
}

/// Edges where the faces meet at more than `angle_deg`, plus open borders, as a line index
/// list. Vertices are welded by exact position, so flat-shaded meshes work.
pub fn feature_edges(positions: &[f32], indices: &[u32], angle_deg: f32) -> Vec<u32> {
    // the keys come by the million: the default hasher takes several times as long
    use crate::units::FastHashMap as HashMap;
    let vertex_count = positions.len() / 3;
    let at = |i: u32| {
        let i = i as usize * 3;
        Vec3::new(positions[i], positions[i + 1], positions[i + 2])
    };
    // Weld: position bits -> canonical id
    let mut weld: HashMap<[u32; 3], u32> = HashMap::with_capacity_and_hasher(vertex_count, Default::default());
    let canon: Vec<u32> = (0..vertex_count)
        .map(|i| {
            let key = [positions[3 * i].to_bits(), positions[3 * i + 1].to_bits(), positions[3 * i + 2].to_bits()];
            let next = weld.len() as u32;
            *weld.entry(key).or_insert(next)
        })
        .collect();
    // Release the position table before reserving the larger edge table.
    drop(weld);
    // Edge (welded) -> first face normal, original endpoints, face count, crease flag
    struct Edge {
        normal: Vec3,
        a: u32,
        b: u32,
        faces: u32,
        crease: bool,
    }
    let cos_limit = angle_deg.to_radians().cos();
    let mut edges: HashMap<(u32, u32), Edge> = HashMap::with_capacity_and_hasher(indices.len(), Default::default());
    for t in indices.chunks_exact(3) {
        if t.iter().any(|&i| i as usize >= vertex_count) {
            continue;
        }
        let n = (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0]));
        if n.length_squared() == 0.0 {
            continue; // degenerate
        }
        let n = n.normalize();
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (ca, cb) = (canon[a as usize], canon[b as usize]);
            if ca == cb {
                continue;
            }
            let key = (ca.min(cb), ca.max(cb));
            edges
                .entry(key)
                .and_modify(|e| {
                    e.faces += 1;
                    // Two-sided: opposite windings count as the same plane
                    if e.normal.dot(n).abs() < cos_limit {
                        e.crease = true;
                    }
                })
                .or_insert(Edge { normal: n, a, b, faces: 1, crease: false });
        }
    }
    let mut lines = Vec::new();
    for e in edges.values() {
        if e.crease || e.faces != 2 {
            lines.extend_from_slice(&[e.a, e.b]);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_points_of_a_cloud_are_laid_once_each_and_any_first_part_is_spread_over_it() {
        for n in [1usize, 2, 3, 10, 1000, 65_536, 999_983] {
            let step = super::spread_step(n);
            let mut seen = vec![false; n];
            let mut i = 0;
            for _ in 0..n {
                assert!(!seen[i], "point {i} of {n} laid twice");
                seen[i] = true;
                i = (i + step) % n;
            }
            assert!(seen.iter().all(|s| *s), "every point of {n} is laid");
        }
        // the first tenth of the buffer reaches every tenth of the cloud
        let n = 100_000;
        let step = super::spread_step(n);
        let mut tenths = [0usize; 10];
        let mut i = 0;
        for _ in 0..n / 10 {
            tenths[i * 10 / n] += 1;
            i = (i + step) % n;
        }
        assert!(tenths.iter().all(|t| (900..=1100).contains(t)), "{tenths:?}");
    }

    #[test]
    fn a_moving_view_draws_a_share_of_the_points_and_a_resting_one_all() {
        use super::{points_drawn, MOVING_POINTS};
        assert_eq!(points_drawn(10_000_000, 10_000_000, false), 10_000_000);
        assert_eq!(points_drawn(10_000_000, 10_000_000, true), MOVING_POINTS);
        // two clouds share the budget by their size
        assert_eq!(points_drawn(6_000_000, 8_000_000, true) + points_drawn(2_000_000, 8_000_000, true), MOVING_POINTS);
        // a small cloud is drawn whole, moving or not
        assert_eq!(points_drawn(400_000, 400_000, true), 400_000);
    }

    use super::*;

    #[test]
    fn a_selection_keeps_what_is_known_to_be_hidden_and_hiding_an_element_does_not() {
        use crate::units::{unit_state, UNIT_HIDDEN, UNIT_SELECTED};
        let state = |flags: &[u8]| Arc::new(unit_state(&[], flags));
        let plain = state(&[0, 0, 0]);
        assert!(hides_alike(&plain, &state(&[0, UNIT_SELECTED, 0])));
        assert!(hides_alike(&plain, &Arc::default()), "nothing said of a unit: it shows");
        assert!(!hides_alike(&plain, &state(&[0, 0, UNIT_HIDDEN])));
        assert!(!hides_alike(&state(&[0, UNIT_HIDDEN, 0]), &state(&[0, UNIT_SELECTED, UNIT_HIDDEN])));
        assert!(hides_alike(&state(&[0, UNIT_HIDDEN]), &state(&[0, UNIT_HIDDEN | UNIT_SELECTED])));
    }

    #[test]
    fn gpu_reuse_requires_the_same_geometry_and_ranges() {
        let a = crate::model::Layer { positions: vec![0., 0., 0.], elements: vec![(1,0,3)], ..Default::default() };
        let mut b = a.clone();
        assert!(same_mesh_buffers(&a,&b));
        b.positions[0] = 0.1;
        assert!(!same_mesh_buffers(&a,&b));
        b.positions[0] = 0.;
        b.elements.clear();
        assert!(!same_mesh_buffers(&a,&b));
    }

    /// naga validates the shader that lays the shadows over the frame, and translates it to GLSL
    /// ES 3.0 for the browser. Its uniforms are as large as the buffer they are written in.
    #[test]
    fn the_shader_of_the_shadows_validates_and_translates_to_webgl2() {
        use naga::back::glsl;
        let source = include_str!("blit.wgsl");
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::default())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        let span = module.types.iter().find_map(|(_, t)| match &t.inner {
            naga::TypeInner::Struct { span, .. } if t.name.as_deref() == Some("BlitParams") => Some(*span),
            _ => None,
        });
        assert_eq!(span, Some(224));
        for (stage, entry) in [(naga::ShaderStage::Vertex, "vs_blit"), (naga::ShaderStage::Fragment, "fs_blit")] {
            let options = glsl::Options { version: glsl::Version::Embedded { version: 300, is_webgl: true }, ..Default::default() };
            let pipeline = glsl::PipelineOptions { shader_stage: stage, entry_point: entry.to_string(), multiview: None };
            let mut out = String::new();
            let mut writer = glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default()).unwrap_or_else(|e| panic!("{entry}: {e}"));
            writer.write().unwrap_or_else(|e| panic!("{entry}: {e}"));
        }
    }

    #[test]
    fn the_edges_that_show_are_found_without_those_of_what_lies_within() {
        // two loose triangles, the second within the body of its element
        let layer = crate::model::Layer {
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0],
            indices: vec![0, 1, 2, 3, 4, 5],
            elements: vec![(1, 0, 6)],
            inside: vec![(3, 3)],
            ..Default::default()
        };
        let edges = LayerEdges::default();
        assert!(!edges.found(&layer, true) && edges.ask(true) && !edges.ask(true));
        let outer = edges.find(&layer, true);
        assert_eq!(outer.len(), 6);
        assert!(outer.iter().all(|v| *v < 3));
        assert!(edges.found(&layer, true) && !edges.found(&layer, false));
        assert_eq!(edges.find(&layer, false).len(), 12);
    }

    #[test]
    fn a_layer_an_edit_leaves_alone_keeps_its_edges() {
        let layer = |x: f32| crate::model::Layer { positions: vec![x, 0.0, 0.0], ..Default::default() };
        let before = crate::model::Layers::from(vec![layer(1.0), layer(2.0)]);
        let slots = slots_for(&before, &[]);
        let same = slots_for(&before.clone(), &slots);
        assert!(slots.iter().zip(&same).all(|(a, b)| Arc::ptr_eq(&a.1, &b.1)));
        let other = slots_for(&crate::model::Layers::from(vec![layer(1.0)]), &slots);
        assert!(!Arc::ptr_eq(&other[0].1, &slots[0].1), "another layer, however alike");
        // while one of them is held somewhere the edges stay, and after that they go
        let held = before.shared().next().unwrap().clone();
        drop(before);
        assert!(!all_gone(&slots));
        drop(held);
        assert!(all_gone(&slots));
    }

    #[test]
    fn quad_diagonal_is_not_a_feature_edge() {
        // Two coplanar triangles sharing the diagonal 0-2
        let p = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0];
        let lines = feature_edges(&p, &[0, 1, 2, 0, 2, 3], 25.0);
        assert_eq!(lines.len(), 8, "4 border edges, no diagonal");
    }

    #[test]
    fn grid_stays_on_project_zero() {
        for bottom in [-24.5, 0.0, 3.2] {
            let (_, _, _, z) = grid_layout(&Bounds { min: [0.0, 0.0, bottom], max: [47.0, 40.0, 18.0] });
            assert_eq!(z, 0.0);
        }
    }

    #[test]
    fn grid_layout_spacing_is_nice() {
        let (_, _, spacing, _) = grid_layout(&Bounds { min: [0.0, 0.0, 0.0], max: [47.0, 40.0, 18.0] });
        assert_eq!(spacing, 5.0);
    }
}
