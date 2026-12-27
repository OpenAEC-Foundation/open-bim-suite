//! What draws the rendered view: the surfaces in the pattern of their material (`rendered.wgsl`)
//! and the sky behind them. Made when that view is first asked for, so a window that never shows it
//! does not wait for it.

use super::*;

/// The light of the rendered view while the sun is off: over the shoulder, high enough to throw
/// shadows that tell where things stand.
const DAYLIGHT: Vec3 = Vec3::new(-0.42, -0.62, 0.66);

pub(super) struct Rendered {
    pub lit: wgpu::RenderPipeline,
    pub whole_lit: wgpu::RenderPipeline,
    pub glass: wgpu::RenderPipeline,
    pub sky: wgpu::RenderPipeline,
    sky_uniforms: wgpu::Buffer,
    pub sky_group: wgpu::BindGroup,
}

pub(super) fn source() -> String {
    format!("{}\n{}", include_str!("../scene.wgsl"), include_str!("../rendered.wgsl"))
}

/// Towards the sun as the view is lit: the rendered one always has a sun.
pub(super) fn sun(settings: &RenderSettings) -> Option<Vec3> {
    settings.sun.or_else(|| (settings.mode == RenderMode::Rendered).then(|| DAYLIGHT.normalize()))
}

/// Whether the sky shows behind the model: with a perspective. A parallel view looks the same way
/// everywhere, and keeps its paper.
pub(super) fn sky_shows(primitive: &ScenePrimitive) -> bool {
    primitive.settings.mode == RenderMode::Rendered && !primitive.camera.ortho
}

impl Rendered {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, uniform_layout: &wgpu::BindGroupLayout) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("o3v.rendered.shader"), source: wgpu::ShaderSource::Wgsl(source().into()) });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("o3v.rendered.layout"), bind_group_layouts: &[uniform_layout], push_constant_ranges: &[] });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Uint32];
        let vertices = [wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attributes }];
        let pipeline = |label, vs: &str, fs: &str, buffers: &[wgpu::VertexBufferLayout], blend, depth_write_enabled, depth_compare, bias| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), buffers, compilation_options: Default::default() },
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH_FORMAT, depth_write_enabled, depth_compare, stencil: Default::default(), bias }),
                multisample: wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                multiview: None,
                cache: None,
            })
        };
        // pushed back a little, as the shaded surfaces are
        let bias = wgpu::DepthBiasState { constant: 2, slope_scale: 1.0, clamp: 0.0 };
        let near = wgpu::CompareFunction::LessEqual;
        let sky_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("o3v.uniforms.sky"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let nothing = offsets_texture(device, 1);
        Self {
            lit: pipeline("o3v.rendered", "vs_rendered", "fs_rendered", &vertices, None, true, near, bias),
            whole_lit: pipeline("o3v.rendered.whole", "vs_rendered", "fs_whole_rendered", &vertices, None, true, near, bias),
            glass: pipeline("o3v.rendered.glass", "vs_rendered", "fs_rendered_glass", &vertices, Some(wgpu::BlendState::ALPHA_BLENDING), false, near, bias),
            sky: pipeline("o3v.sky", "vs_sky", "fs_sky", &[], None, false, wgpu::CompareFunction::Always, Default::default()),
            sky_group: uniform_group(device, uniform_layout, &sky_uniforms, &nothing, &nothing),
            sky_uniforms,
        }
    }

    /// Where the view looks: the way through its middle, and what a place on screen adds to that.
    pub fn look(&self, queue: &wgpu::Queue, camera: &Camera, aspect: f32, uniforms: Uniforms) {
        let view = camera.view();
        let projection = camera.projection(aspect);
        let across = view.row(0).truncate() / projection.x_axis.x;
        let up = view.row(1).truncate() / projection.y_axis.y;
        let ahead = -view.row(2).truncate();
        let row = |v: Vec3| [v.x, v.y, v.z, 0.0];
        queue.write_buffer(&self.sky_uniforms, 0, bytemuck::bytes_of(&Uniforms { clip: [row(across), row(up), row(ahead)], ..uniforms }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// naga validates the shader of the rendered view, and translates it to GLSL ES 3.0 for the
    /// browser.
    #[test]
    fn the_rendered_shader_validates_and_translates_to_webgl2() {
        use naga::back::glsl;
        let source = source();
        let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::default())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        for (stage, entry) in [
            (naga::ShaderStage::Vertex, "vs_rendered"),
            (naga::ShaderStage::Fragment, "fs_rendered"),
            (naga::ShaderStage::Fragment, "fs_whole_rendered"),
            (naga::ShaderStage::Fragment, "fs_rendered_glass"),
            (naga::ShaderStage::Vertex, "vs_sky"),
            (naga::ShaderStage::Fragment, "fs_sky"),
        ] {
            let options = glsl::Options { version: glsl::Version::Embedded { version: 300, is_webgl: true }, ..Default::default() };
            let pipeline = glsl::PipelineOptions { shader_stage: stage, entry_point: entry.to_string(), multiview: None };
            let mut out = String::new();
            let mut writer = glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default()).unwrap_or_else(|e| panic!("{entry}: {e}"));
            writer.write().unwrap_or_else(|e| panic!("{entry}: {e}"));
        }
    }

    /// The numbers of the finishes are those the shader draws.
    #[test]
    fn the_shader_knows_the_finishes_by_their_numbers() {
        use suite_domain::finish::Finish;
        for (name, finish) in [("BRICK", Finish::Brick), ("BLOCK", Finish::Block), ("CONCRETE", Finish::Concrete), ("TIMBER", Finish::Timber), ("METAL", Finish::Metal), ("GLASS", Finish::Glass), ("PLASTER", Finish::Plaster), ("INSULATION", Finish::Insulation), ("ROOF_TILE", Finish::RoofTile), ("TILE", Finish::Tile), ("GRASS", Finish::Grass), ("SOIL", Finish::Soil), ("ROOFING", Finish::Roofing), ("STONE", Finish::Stone)] {
            assert!(source().contains(&format!("const {name}: u32 = {}u;", finish as u8)), "{name}");
        }
    }
}
