//! `--bench FILE`: loads a model and renders frames of the viewport pipeline offscreen
//! (1920x1080, 4x MSAA, orbiting camera), reporting load time and frame times; the last pass
//! cuts the model with a section box (lower 60 %, filled cuts). With `O3V_BENCH_PNG=path` the
//! first section frame is also written as a PNG. `WGPU_BACKEND` chooses the backend.
//!
//! These frame times are latencies: the bench waits for the GPU after every frame. With
//! `--throughput` it instead keeps two frames in flight, as a swap chain does, and checks the
//! 120 fps criterion per camera scenario (orbit, pan, zoom): at least 120 submitted frames per
//! second and a p95 frame time of at most 8.33 ms, counting the frames over 16.67 ms.
//!
//! Instead of a file, FILE may name a generated scenario: `synthetic:N` (N boxes, each its own
//! element), `structural:N` (a 3D frame of N members with their nodes, fixed supports on the
//! ground nodes and hinges at 10 % of the member ends), or several joined with `+`
//! (`structural:100000+synthetic:100000`), combined as Add does. For a model with structural
//! objects it also times, on the CPU, deriving the display, building the hover grid and a click,
//! and adds a pass (and a throughput run) with every third member selected.
//!
//! `O3V_BENCH_EDGES=1` runs `--throughput` with the edges of the elements, as the Modeller shows
//! them; `O3V_NO_OCCLUSION=1` draws what is hidden and every edge too, to tell what leaving them
//! out gains; `O3V_CULL_STATS=1` says per frame how much was drawn; `O3V_BENCH_FRAMES=1` leaves
//! out the timings of the processor, for a quick look at the frames alone; `O3V_BENCH_LAYERS=1`
//! shows the layers too that the file switches off; `O3V_BENCH_CUT=1` cuts the model to the middle
//! half of its length, width and height, with the cut faces filled.
//!
//! Of every model it first times what the processor still does and a user waits for: a plan, a
//! section and an elevation, the edges of the 3D view, and a click.

use crate::loaders;
use crate::model::Model;
use crate::structural::display::Marks;
use crate::structural::StructuralPart;
use bim_structural::{
    dofs_all, frame, sam_id, AnalysisModel, Curve, Dof, DofFrame, Hinge, IdKind, Insertion, Member, MemberKind, Node, NodeOrigin,
    Orientation, SourceInfo, Support, SupportPreset,
};
use glam::DVec3;
use crate::selection::Pickable;
use crate::units::{unit_state, UNIT_HIDDEN, UNIT_SELECTED};
use crate::theme::{srgb3, srgb4, ThemeKind};
use crate::viewport::camera::{Camera, ViewPreset};
use crate::viewport::render::{RenderMode, RenderSettings, ScenePipeline, ScenePrimitive};
use iced::futures::executor::block_on;
use iced::wgpu;
use iced::widget::shader::{Primitive, Viewport};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use web_time::Instant;

/// The 120 fps criterion: submitted frames per second, p95 frame time, and the time after which
/// a frame counts as late.
const MIN_FPS: f64 = 120.0;
const MAX_P95_MS: f64 = 8.33;
const LATE_MS: f64 = 16.67;
/// Frames in flight in the throughput mode, as with a double-buffered swap chain.
const IN_FLIGHT: usize = 2;

/// Frame times of one scenario.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameStats {
    pub frames: u32,
    pub fps: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
    pub over_budget: u32,
}

impl FrameStats {
    /// Meets the 120 fps criterion.
    pub fn passes(&self) -> bool {
        self.fps >= MIN_FPS && self.p95_ms <= MAX_P95_MS
    }
}

/// Stats of `durations_ms` (one per frame) over `wall_s` seconds: p95 by nearest rank.
pub fn frame_stats(durations_ms: &[f64], wall_s: f64) -> FrameStats {
    let mut sorted = durations_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let p95_ms = if n == 0 { 0.0 } else { sorted[((0.95 * n as f64).ceil() as usize).clamp(1, n) - 1] };
    FrameStats {
        frames: n as u32,
        fps: if wall_s > 0.0 { n as f64 / wall_s } else { 0.0 },
        p95_ms,
        max_ms: sorted.last().copied().unwrap_or(0.0),
        over_budget: sorted.iter().filter(|&&d| d > LATE_MS).count() as u32,
    }
}

/// How the camera moves from frame to frame in the throughput mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    Orbit,
    Pan,
    Zoom,
}

impl Scenario {
    pub const ALL: [Scenario; 3] = [Scenario::Orbit, Scenario::Pan, Scenario::Zoom];

    fn name(self) -> &'static str {
        match self {
            Scenario::Orbit => "orbit",
            Scenario::Pan => "pan",
            Scenario::Zoom => "zoom",
        }
    }

    /// Moves the camera for `frame`; pan and zoom turn back every 100 frames, so the model
    /// stays in view.
    fn step(self, camera: &mut Camera, frame: u32, height: f32) {
        let back = if (frame / 100) % 2 == 0 { 1.0 } else { -1.0 };
        match self {
            Scenario::Orbit => camera.orbit(4.0, 0.0),
            Scenario::Pan => camera.pan(3.0 * back, 0.0, height),
            Scenario::Zoom => camera.zoom(0.02 * back),
        }
    }
}

/// The GPU to bench: `O3V_BENCH_GPU=low` (or `integrated`) asks for the integrated one, for the
/// baseline on integrated graphics; otherwise the high-performance one.
pub fn power_preference(asked: Option<&str>) -> wgpu::PowerPreference {
    match asked {
        Some("low" | "integrated") => wgpu::PowerPreference::LowPower,
        _ => wgpu::PowerPreference::HighPerformance,
    }
}

/// Boxes per layer of the synthetic model.
const SYNTHETIC_LAYER: usize = 10_000;

/// A reference model that needs no file (`--bench synthetic:N`): `n` boxes of 1 m with 0.5 m
/// gaps on a square grid, each box its own element (ids 1..=n, 12 triangles), 10 000 elements
/// per layer.
pub fn synthetic(n: usize) -> crate::model::Model {
    use crate::model::{Layer, Model};
    // the six faces of a unit box: normal and four corners, counter-clockwise from outside
    const FACES: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0.0, 0.0, -1.0], [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.0, 0.0]]),
        ([0.0, 0.0, 1.0], [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]),
        ([0.0, -1.0, 0.0], [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]]),
        ([0.0, 1.0, 0.0], [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]]),
        ([-1.0, 0.0, 0.0], [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]]),
        ([1.0, 0.0, 0.0], [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]]),
    ];
    let side = (n as f64).sqrt().ceil().max(1.0) as usize;
    let mut layers = Vec::new();
    for (part, first) in (0..n).step_by(SYNTHETIC_LAYER).enumerate() {
        let mut layer = Layer { name: format!("Boxes {}", part + 1), color: [0.75, 0.72, 0.66], ..Layer::default() };
        for i in first..(first + SYNTHETIC_LAYER).min(n) {
            let (x, y) = ((i % side) as f32 * 1.5, (i / side) as f32 * 1.5);
            let id = i as u64 + 1;
            let start = layer.indices.len() as u32;
            for (normal, corners) in FACES {
                let base = layer.vertex_count() as u32;
                for c in corners {
                    layer.positions.extend_from_slice(&[x + c[0], y + c[1], c[2]]);
                    layer.normals.extend_from_slice(&normal);
                }
                layer.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            layer.elements.push((id, start, 36));
            layer.props.push((id, format!(r#"{{"Name":"Box {id}"}}"#)));
        }
        layers.push(layer);
    }
    Model::new(format!("synthetic-{n}").into(), "Synthetic", layers)
}

pub fn run(file: &Path, frames: u32, throughput: bool) -> Result<(), String> {
    crate::app::wiring::install();
    let mut model = Arc::new(scenario(file)?);
    // a project of the Modeller has its meshes from the app, as the window shows it
    let mut patterns = Arc::default();
    if model.layers.is_empty() && model.structural_display.is_none() {
        let mut app = crate::app::App::default();
        app.set_model(model.clone());
        patterns = app.surface_pattern_lines.clone();
        model = app.model.clone().ok_or("an empty project")?;
    }
    let edges = std::env::var_os("O3V_BENCH_EDGES").is_some();
    let section = std::env::var_os("O3V_BENCH_CUT").is_some().then(|| {
        let whole = crate::section::SectionBox::around(&model.bounds);
        let quarter = (whole.max - whole.min) / 4.0;
        crate::section::SectionBox { min: whole.min + quarter, max: whole.max - quarter, ..whole }
    });
    // the layers a file switches off are left out, unless asked for
    let all_layers = std::env::var_os("O3V_BENCH_LAYERS").is_some();
    println!(
        "{}: {} layers, {} vertices, {} triangles, {} points, loaded in {:.2} s",
        model.file_name(),
        model.layers.len(),
        model.vertex_count(),
        model.triangle_count(),
        model.point_count(),
        model.load_time.as_secs_f32()
    );
    let mut largest: Vec<_> = model.layers.iter().filter(|l| !l.indices.is_empty()).collect();
    largest.sort_by_key(|l| std::cmp::Reverse(l.indices.len()));
    for l in largest.iter().take(8) {
        println!("  {}{}: {} triangles in {} elements", l.name, if l.hidden { " (off)" } else { "" }, l.indices.len() / 3, l.elements.len());
    }
    if std::env::var_os("O3V_BENCH_FRAMES").is_none() {
        processor_timings(&model);
    }
    if let Some(d) = &model.structural_display {
        println!(
            "structural: {} nodes, {} members, {} segment instances, {} glyph instances",
            d.items.iter().filter(|i| i.kind == bim_structural::ItemKind::Node).count(),
            d.items.iter().filter(|i| i.kind == bim_structural::ItemKind::Member).count(),
            d.segs.len(),
            d.glyphs.len()
        );
        structural_timings(&model, (1920.0, 1080.0));
    }
    // every third member selected: drawn again on top from its own instances
    let third: Option<Arc<Marks>> = model.structural_display.as_ref().filter(|d| !d.is_empty()).map(|d| {
        let members = d.items.iter().enumerate().filter(|(_, i)| i.kind == bim_structural::ItemKind::Member);
        Arc::new(d.marks(members.step_by(3).map(|(k, _)| k as u32)))
    });

    // WGPU_BACKEND picks the backend, as for the window
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: power_preference(std::env::var("O3V_BENCH_GPU").ok().as_deref()),
        force_fallback_adapter: false,
        compatible_surface: None,
    }))
    .map_err(|e| e.to_string())?;
    let info = adapter.get_info();
    println!("adapter: {} ({:?})", info.name, info.backend);
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).map_err(|e| e.to_string())?;

    let (w, h) = (1920u32, 1080u32);
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bench.target"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut pipeline = ScenePipeline::new(&device, format);
    let viewport = Viewport::with_physical_size(iced::Size::new(w, h), 1.0);
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(w as f32, h as f32));
    let clip = iced::Rectangle { x: 0, y: 0, width: w, height: h };

    let mut camera = Camera::default();
    camera.set_preset(ViewPreset::Iso);
    camera.fit(&model.bounds, w as f32 / h as f32);
    let p = ThemeKind::Light.palette();

    if throughput {
        let settings = RenderSettings {
            covered: false,
            mode: if edges { RenderMode::SolidEdges } else { RenderMode::Solid },
            grid: true,
            background: srgb3(p.viewport),
            grid_minor: srgb4(p.grid_minor),
            grid_major: srgb4(p.grid_major),
            model_matrix: glam::Mat4::IDENTITY,
            section,
            plane: None,
            caps: section.is_some(),
            grids: true,
            ambient: false,
            sun: None,
            point_size: 2.5,
            cloud_depth: false,
            cloud_color: Default::default(),
            bounds: None,
        };
        // the units of every element, as the app uploads them, so their flags work
        let index = Arc::new(crate::explode::ExplodeIndex::new(&model));
        let submit = |camera: Camera, units: &Arc<Vec<[f32; 4]>>, marked: &Arc<Marks>, pipeline: &mut ScenePipeline| {
            let primitive = ScenePrimitive {
                model: Some(model.clone()),
                visible: model.layers.iter().map(|l| all_layers || !l.hidden).collect(),
                camera,
                settings,
                explode: Some(index.clone()),
                offsets: units.clone(),
                looks: Default::default(),
                structural_selected: marked.clone(),
                structural_hovered: Arc::default(),
                structural_shown: None,
                datum: None,
                overlay: Default::default(),
                through: Default::default(),
                patterns: patterns.clone(),
                finishes: Default::default(),
                faces: Default::default(),
                caps: Default::default(),
                moving: std::env::var_os("O3V_BENCH_STILL").is_none(),
                half: Default::default(),
            };
            primitive.prepare(pipeline, &device, &queue, &bounds, &viewport);
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            primitive.render(pipeline, &mut encoder, &view, &clip);
            queue.submit([encoder.finish()])
        };
        let plain: Arc<Vec<[f32; 4]>> = Arc::new(unit_state(&[], &[]));
        // with elements, also every element selected and every second one hidden
        let none: Arc<Marks> = Arc::default();
        let mut runs = Scenario::ALL.map(|s| (s.name().to_string(), s, plain.clone(), none.clone())).to_vec();
        if index.len() > 1 {
            let flags = |f: &dyn Fn(usize) -> u8| Arc::new(unit_state(&[], &(0..index.len()).map(f).collect::<Vec<u8>>()));
            runs.push(("orbit, all selected".into(), Scenario::Orbit, flags(&|_| UNIT_SELECTED), none.clone()));
            runs.push(("orbit, half hidden".into(), Scenario::Orbit, flags(&|u| if u % 2 == 0 { UNIT_HIDDEN } else { 0 }), none.clone()));
        }
        if let Some(third) = &third {
            runs.push(("orbit, every 3rd member selected".into(), Scenario::Orbit, plain.clone(), third.clone()));
        }
        // the GPU upload, not counted
        submit(camera, &plain, &none, &mut pipeline);
        device.poll(wgpu::PollType::wait_indefinitely()).ok();
        let mut all = true;
        for (name, scenario, units, marked) in &runs {
            let scenario = *scenario;
            let done: Arc<Mutex<Vec<Instant>>> = Arc::default();
            let mut pending = VecDeque::with_capacity(IN_FLIGHT + 1);
            let mut c = camera;
            let start = Instant::now();
            for i in 0..frames {
                if pending.len() >= IN_FLIGHT {
                    let oldest = pending.pop_front();
                    device.poll(wgpu::PollType::Wait { submission_index: oldest, timeout: None }).ok();
                }
                scenario.step(&mut c, i, h as f32);
                pending.push_back(submit(c, units, marked, &mut pipeline));
                let done = done.clone();
                queue.on_submitted_work_done(move || done.lock().unwrap().push(Instant::now()));
            }
            device.poll(wgpu::PollType::wait_indefinitely()).ok();
            let ends = done.lock().unwrap().clone();
            let durations: Vec<f64> =
                std::iter::once(start).chain(ends.iter().copied()).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
            let wall = ends.last().map_or(0.0, |t| (*t - start).as_secs_f64());
            let s = frame_stats(&durations, wall);
            all &= s.passes();
            println!(
                "{} @ {w}x{h} 4xMSAA: {} frames, {:.0} fps, p95 {:.2} ms, max {:.2} ms, {} over 16.67 ms: {}",
                name,
                s.frames,
                s.fps,
                s.p95_ms,
                s.max_ms,
                s.over_budget,
                if s.passes() { "PASS" } else { "FAIL" }
            );
        }
        if std::env::var_os("O3V_BENCH_FRAMES").is_some() {
            return Ok(());
        }
        // selecting, isolating and hiding every element must each be done within one frame
        let mut timed = |what: String, ms: f64| {
            let pass = ms <= MAX_P95_MS;
            all &= pass;
            println!("{what}: {ms:.2} ms in update: {}", if pass { "PASS" } else { "FAIL" });
        };
        if index.len() > 1 {
            let mut app = crate::app::App::default();
            app.set_model(model.clone());
            app.fit();
            let (vw, vh) = app.viewport_size;
            // a crossing box over the whole viewport: everything it touches
            let boxed = crate::viewport::Navigate::Box { x0: vw, y0: vh, x1: 0.0, y1: 0.0, width: vw, height: vh, done: true, add: true };
            let t = Instant::now();
            let _ = app.update(crate::app::Message::Navigate(boxed));
            timed(format!("box select {} elements", app.sel.len()), t.elapsed().as_secs_f64() * 1000.0);
            // a model of only structural objects has units but no layer to isolate an element of
            if let Some(first) = model.layers.iter().find_map(|l| l.elements.first()) {
                app.click(Some(Pickable::Element(first.0)), false);
                let t = Instant::now();
                let _ = app.update(crate::app::Message::IsolateSelection);
                timed(format!("isolate 1 of {} elements", app.hidden.len() + 1), t.elapsed().as_secs_f64() * 1000.0);
            }
        }
        if index.len() > 1 {
            let mut app = crate::app::App::default();
            app.set_model(model.clone());
            app.sel.extend(model.layers.iter().flat_map(|l| l.elements.iter().map(|e| Pickable::Element(e.0))));
            app.selection_changed();
            let t = Instant::now();
            let _ = app.update(crate::app::Message::HideSelection);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            timed(format!("hide {} elements", app.hidden.len()), ms);
        }
        drop(timed);
        println!("120 fps criterion: {}", if all { "PASS" } else { "FAIL" });
        return Ok(());
    }

    // lower 60 % of the model, a little turned
    let mut section = crate::section::SectionBox::around(&model.bounds);
    section.max.z = section.min.z + (section.max.z - section.min.z) * 0.6;
    section.turn_by(0.3);
    // or, with `O3V_BENCH_VIEW=name`, a view saved in the file as the app shows it
    let mut view_camera = None;
    if let Ok(name) = std::env::var("O3V_BENCH_VIEW") {
        let i = model.views.iter().position(|v| v.name == name).ok_or_else(|| format!("no view {name:?}"))?;
        let mut app = crate::app::App::default();
        app.viewport_size = (w as f32, h as f32);
        app.set_model(model.clone());
        app.apply_view(i);
        view_camera = app.anim.map(|a| a.1);
        match app.active_section() {
            Some(s) => section = s,
            None => section.max = section.min, // marks "no box" below
        }
    }
    let last = (section.max != section.min).then_some(section);
    let mut passes = vec![(RenderMode::Solid, None, None), (RenderMode::SolidEdges, None, None), (RenderMode::SolidEdges, last, None)];
    if let Some(third) = &third {
        passes.push((RenderMode::Solid, None, Some(third.clone())));
    }
    for (mode, section, selected) in passes {
        let is_last = mode == RenderMode::SolidEdges && (section.is_some() || last.is_none()) && section == last;
        let camera = match (is_last, view_camera) {
            (true, Some(c)) => c,
            _ => camera,
        };
        let settings = RenderSettings {
            covered: false,
            mode,
            grid: true,
            background: srgb3(p.viewport),
            grid_minor: srgb4(p.grid_minor),
            grid_major: srgb4(p.grid_major),
            model_matrix: glam::Mat4::IDENTITY,
            section,
            plane: None,
            caps: section.is_some(),
            grids: true,
            ambient: false,
            sun: None,
            point_size: 2.5,
            cloud_depth: false,
            cloud_color: Default::default(),
            bounds: None,
        };
        let selected_marks: Arc<Marks> = selected.clone().unwrap_or_default();
        let frame = |camera: Camera, pipeline: &mut ScenePipeline| {
            let primitive = ScenePrimitive {
                model: Some(model.clone()),
                visible: model.layers.iter().map(|l| all_layers || !l.hidden).collect(),
                camera,
                settings,
                explode: None,
                offsets: Arc::default(),
                looks: Default::default(),
                structural_selected: selected_marks.clone(),
                structural_hovered: Arc::default(),
                structural_shown: None,
                datum: None,
                overlay: Default::default(),
                through: Default::default(),
                patterns: patterns.clone(),
                finishes: Default::default(),
                faces: Default::default(),
                caps: Default::default(),
                moving: std::env::var_os("O3V_BENCH_STILL").is_none(),
                half: Default::default(),
            };
            primitive.prepare(pipeline, &device, &queue, &bounds, &viewport);
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            primitive.render(pipeline, &mut encoder, &view, &clip);
            queue.submit([encoder.finish()]);
            device.poll(wgpu::PollType::wait_indefinitely()).ok();
        };
        // First frame includes the GPU upload
        let t = Instant::now();
        frame(camera, &mut pipeline);
        let first = t.elapsed();
        if let (true, Some(path)) = (is_last && (section.is_some() || view_camera.is_some()), std::env::var_os("O3V_BENCH_PNG")) {
            write_target(&device, &queue, &target, (w, h), std::path::Path::new(&path))?;
        }
        let mut times = Vec::with_capacity(frames as usize);
        for i in 0..frames {
            let mut c = camera;
            c.yaw += i as f32 * 0.02;
            let t = Instant::now();
            frame(c, &mut pipeline);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
        let median = times.get(times.len() / 2).copied().unwrap_or(0.0);
        let p95 = times.get(times.len() * 95 / 100).copied().unwrap_or(0.0);
        println!(
            "{mode:?}{}{} @ {w}x{h} 4xMSAA: first frame (upload) {:.1} ms, {frames} frames: mean {mean:.2} ms ({:.0} fps), median {median:.2} ms, p95 {p95:.2} ms",
            if section.is_some() { " + section box" } else { "" },
            match &selected {
                Some(m) => format!(" + every 3rd member selected ({} ranges)", m.segs.len() + m.glyphs.len()),
                None => String::new(),
            },
            first.as_secs_f64() * 1000.0,
            1000.0 / mean
        );
    }
    Ok(())
}

/// Times the work on the triangles of a model that the processor does: a drawing of it cut and
/// with its hidden lines worked out, the edges the 3D view draws, and a click, that looks in an
/// index made once.
fn processor_timings(model: &Model) {
    use crate::drawing::{cut_along, plan_at, Shown};
    use crate::scene::pick::{pick_triangle, PickIndex};
    use glam::Vec3;
    if model.triangle_count() == 0 {
        return;
    }
    let timed = |what: &str, work: &mut dyn FnMut() -> usize| {
        let t = Instant::now();
        let n = work();
        println!("processor, {what}: {:.1} ms ({n})", t.elapsed().as_secs_f64() * 1000.0);
    };
    let layers = vec![true; model.layers.len()];
    let (low, high) = (Vec3::from(model.bounds.min), Vec3::from(model.bounds.max));
    let middle = (low + high) / 2.0;
    // a storey and a half up, or halfway a lower model
    let at = (low.z + 4.5).min(middle.z);
    timed("floor plan, lines", &mut || plan_at(model, Shown::layers(&layers), at - 1.7, at).segments.len());
    let (from, to) = ([f64::from(low.x) - 1.0, f64::from(middle.y)], [f64::from(high.x) + 1.0, f64::from(middle.y)]);
    let plane = |y: f64| crate::document::CutPlane { from: [from[0], y], to: [to[0], y], depth: f64::from(high.y - low.y) + 2.0, level: None };
    timed("section, lines seen beyond", &mut || cut_along(model, Shown::layers(&layers), plane(from[1])).below.len());
    timed("elevation, lines seen", &mut || cut_along(model, Shown::layers(&layers), plane(f64::from(low.y) - 1.0)).below.len());
    timed("edges of the 3D view, lines", &mut || model.layers.iter().map(|l| crate::viewport::render::feature_edges(&l.positions, &l.indices, 30.0).len() / 2).sum());
    let mut index = None;
    timed("index to click in, layers", &mut || {
        let made = PickIndex::new(model);
        let n = made.layers.len();
        index = Some(made);
        n
    });
    let mut camera = Camera::default();
    camera.set_preset(ViewPreset::Iso);
    camera.fit(&model.bounds, 16.0 / 9.0);
    timed("1000 clicks, hits", &mut || {
        (0..1000)
            .filter(|k| {
                let ndc = ((k % 40) as f32 / 20.0 - 0.975, (k / 40) as f32 / 12.5 - 0.96);
                let (eye, way) = camera.ray(ndc, 16.0 / 9.0);
                pick_triangle(model, &layers, eye, way, &|_, _| Vec3::ZERO, &|_| true, &|_, _| false, index.as_ref()).is_some()
            })
            .count()
    });
}

/// Times the CPU side of the structural objects for a viewport of `size` logical pixels: deriving
/// the display, building the hover grid (zoomed to fit and zoomed in) and a click that scans every
/// instance against one that looks in the grid. Medians of a few runs.
fn structural_timings(model: &Model, size: (f32, f32)) {
    use crate::structural::display::StructuralDisplay;
    use crate::structural::pick::{Lod, Scene, View};
    let median = |mut f: Box<dyn FnMut() -> usize + '_>| {
        let mut runs: Vec<(f64, usize)> = (0..5)
            .map(|_| {
                let t = Instant::now();
                let n = f();
                (t.elapsed().as_secs_f64() * 1000.0, n)
            })
            .collect();
        runs.sort_by(|a, b| a.0.total_cmp(&b.0));
        runs[2]
    };
    let (ms, _) = median(Box::new(|| StructuralDisplay::build(&model.structural, &model.origins).items.len()));
    println!("structural display derived in {ms:.1} ms");
    let Some(display) = model.structural_display.as_deref() else { return };
    let mut camera = Camera::default();
    camera.set_preset(ViewPreset::Iso);
    camera.fit(&model.bounds, size.0 / size.1);
    for (name, zoom) in [("zoomed to fit", 1.0), ("zoomed in 4x", 0.25)] {
        let mut c = camera;
        c.distance *= zoom;
        let aspect = size.0 / size.1;
        let view = View { view_proj: c.view_proj(aspect), model: glam::Mat4::IDENTITY, proj11: c.projection(aspect).y_axis.y, size: glam::Vec2::new(size.0, size.1) };
        let scene = Scene { display, units: &[], offsets: &[], view, lod: Lod::default(), shown_items: None };
        let (grid_ms, entries) = median(Box::new(|| scene.grid().len()));
        let grid = scene.grid();
        let cursor = glam::Vec2::new(size.0 * 0.5, size.1 * 0.5);
        let all = |_: glam::Vec3| true;
        let (scan_ms, _) = median(Box::new(|| scene.hits(cursor, &all).len()));
        let (cell_ms, _) = median(Box::new(|| grid.hits(&scene, cursor, &all).len()));
        println!(
            "structural {name}: hover grid built in {grid_ms:.1} ms ({entries} entries, off the UI thread), click {scan_ms:.2} ms scanning everything, {cell_ms:.3} ms in the grid"
        );
    }
}

/// The model of `--bench FILE`: a file, or generated scenarios joined with `+` (see the module
/// documentation).
pub fn scenario(file: &Path) -> Result<Model, String> {
    let name = file.to_string_lossy().into_owned();
    let generated = |part: &str| -> Option<Result<Model, String>> {
        let (kind, n) = part.split_once(':')?;
        if !matches!(kind, "synthetic" | "structural") {
            return None;
        }
        let Ok(n) = n.parse::<usize>() else { return Some(Err(format!("{part}: {kind}:N with N a whole number"))) };
        Some(Ok(if kind == "synthetic" { synthetic(n) } else { structural(n) }))
    };
    let parts: Vec<&str> = name.split('+').collect();
    if !parts.iter().all(|p| generated(p).is_some()) {
        return loaders::load(file);
    }
    let start = Instant::now();
    let mut models = Vec::new();
    for p in &parts {
        models.push(Arc::new(generated(p).expect("checked")?));
    }
    let mut model = match models.len() {
        1 => Arc::try_unwrap(models.pop().expect("one")).map_err(|_| "shared model".to_string())?,
        _ => Model::combine(&models),
    };
    model.path = name.into();
    model.load_time = start.elapsed();
    Ok(model)
}

/// A model of only [`structural_frame`]`(n)`.
pub fn structural(n: usize) -> Model {
    let mut model = Model::new(format!("structural:{n}").into(), "Structural frame (generated)", Vec::new());
    model.set_structural(vec![StructuralPart::new(0, Arc::new(structural_frame(n)))]);
    model
}

/// A 3D grid frame of `n` members (columns 4 m, beams 6 m both ways, up to ten storeys) with
/// their nodes, fixed supports on the ground nodes and a moment hinge at both ends of every tenth
/// member (10 % of the member ends).
pub fn structural_frame(n: usize) -> AnalysisModel {
    const BAY: f64 = 6.0;
    const STOREY: f64 = 4.0;
    let levels = ((n as f64 / 3.0).cbrt().round() as usize).clamp(1, 10);
    let k = ((n as f64 / (3.0 * levels as f64)).sqrt().ceil() as usize + 1).max(2);
    let lattice = |i: usize, j: usize, z: usize| (z * k + j) * k + i;
    let mut ends: Vec<(usize, usize)> = Vec::with_capacity(n);
    'levels: for z in 1..=levels {
        for j in 0..k {
            for i in 0..k {
                let column = Some((lattice(i, j, z - 1), lattice(i, j, z)));
                let beam_x = (i + 1 < k).then(|| (lattice(i, j, z), lattice(i + 1, j, z)));
                let beam_y = (j + 1 < k).then(|| (lattice(i, j, z), lattice(i, j + 1, z)));
                for member in [column, beam_x, beam_y].into_iter().flatten() {
                    if ends.len() == n {
                        break 'levels;
                    }
                    ends.push(member);
                }
            }
        }
    }
    let mut used = vec![false; k * k * (levels + 1)];
    for &(a, b) in &ends {
        used[a] = true;
        used[b] = true;
    }
    let at = |l: usize| DVec3::new((l % k) as f64 * BAY, (l / k % k) as f64 * BAY, (l / (k * k)) as f64 * STOREY);
    let node_id = |l: usize| sam_id(IdKind::Node, l as u64 + 1);
    let mut m = AnalysisModel::new(1, "Bench frame", SourceInfo::default());
    for l in (0..used.len()).filter(|&l| used[l]) {
        let ground = l < k * k;
        m.nodes.push(Node {
            id: node_id(l),
            number: (l + 1).to_string(),
            p: at(l),
            frame: None,
            support: ground.then(|| Support { dofs: dofs_all(Dof::Fixed), frame: DofFrame::Global, named: None, preset: SupportPreset::Fixed }),
            origin: NodeOrigin::Analytical,
        });
    }
    let hinge = Hinge { dofs: [Dof::Fixed, Dof::Fixed, Dof::Fixed, Dof::Fixed, Dof::Free, Dof::Free], named: None };
    for (e, &(a, b)) in ends.iter().enumerate() {
        m.members.push(Member {
            id: sam_id(IdKind::Member, e as u64 + 1),
            number: (e + 1).to_string(),
            kind: MemberKind::Beam,
            nodes: vec![node_id(a), node_id(b)],
            geometry: Curve::Line,
            z_ref: frame::default_z_ref(at(b) - at(a)),
            orientation: Orientation::Default,
            section: None,
            section_rotation: 0.0,
            insertion: Insertion::default(),
            releases: [0, 1].map(|_| (e % 10 == 0).then(|| hinge.clone())),
            material: None,
            links: Vec::new(),
        });
    }
    m.rebuild_index();
    m
}

/// Copies the render target to the CPU and writes it as a PNG.
fn write_target(device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture, (w, h): (u32, u32), path: &Path) -> Result<(), String> {
    let rgba = read_target(device, queue, target, (w, h))?;
    crate::write_png(path, w, h, &rgba)?;
    println!("wrote {}", path.display());
    Ok(())
}

/// Copies the render target to the CPU: RGBA8, row by row.
fn read_target(device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture, (w, h): (u32, u32)) -> Result<Vec<u8>, String> {
    let row = (w * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bench.readback"),
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
    let data = buffer.slice(..).get_mapped_range();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let start = (y * row) as usize;
        rgba.extend_from_slice(&data[start..start + (w * 4) as usize]);
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explode::ExplodeIndex;
    use crate::model::{Layer, Model};
    use crate::units::{unit_state, UNIT_HIDDEN};
    use suite_domain::view3d::section::SectionBox;

    /// The colour in the middle of `model` rendered from above (64x64, solid), with `offsets`
    /// as the units texture.
    fn render_middle(model: &Arc<Model>, index: &Arc<ExplodeIndex>, offsets: Arc<Vec<[f32; 4]>>) -> [u8; 4] {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("adapter");
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
        let (w, h) = (64u32, 64u32);
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pipeline = ScenePipeline::new(&device, format);
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Top);
        camera.fit(&model.bounds, 1.0);
        let p = ThemeKind::Light.palette();
        let primitive = ScenePrimitive {
            model: Some(model.clone()),
            visible: vec![true; model.layers.len()],
            camera,
            settings: RenderSettings {
                covered: false,
                mode: RenderMode::Solid,
                grid: false,
                background: srgb3(p.viewport),
                grid_minor: srgb4(p.grid_minor),
                grid_major: srgb4(p.grid_major),
                model_matrix: glam::Mat4::IDENTITY,
                section: None,
                plane: None,
                caps: false,
                grids: false,
                ambient: false,
                sun: None,
            point_size: 2.5,
            cloud_depth: false,
            cloud_color: Default::default(),
                bounds: None,
            },
            explode: Some(index.clone()),
            offsets,
            looks: Default::default(),
            structural_selected: Arc::default(),
            structural_hovered: Arc::default(),
            structural_shown: None,
            datum: None,
            overlay: Default::default(),
            through: Default::default(),
            patterns: Default::default(),
            finishes: Default::default(),
            faces: Default::default(),
            caps: Default::default(),
            moving: false,
            half: Default::default(),
        };
        let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(w as f32, h as f32));
        primitive.prepare(&mut pipeline, &device, &queue, &bounds, &Viewport::with_physical_size(iced::Size::new(w, h), 1.0));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        primitive.render(&pipeline, &mut encoder, &view, &iced::Rectangle { x: 0, y: 0, width: w, height: h });
        queue.submit([encoder.finish()]);
        let rgba = read_target(&device, &queue, &target, (w, h)).expect("read back");
        let at = ((h / 2 * w + w / 2) * 4) as usize;
        [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
    }

    /// A box added to `layer` as an element.
    fn block(layer: &mut Layer, low: [f32; 3], high: [f32; 3], id: u64) {
        let first = layer.indices.len() as u32;
        for side in 0..6 {
            let (axis, up) = (side / 2, side % 2 == 1);
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let base = layer.vertex_count() as u32;
            for (a, b) in [(false, false), (true, false), (true, true), (false, true)] {
                let mut p = [0.0f32; 3];
                p[axis] = if up { high[axis] } else { low[axis] };
                p[u] = if a { high[u] } else { low[u] };
                p[v] = if b { high[v] } else { low[v] };
                layer.positions.extend(p);
                let mut n = [0.0f32; 3];
                n[axis] = if up { 1.0 } else { -1.0 };
                layer.normals.extend(n);
                layer.colors.get_or_insert_default().push([(40 + id * 37 % 200) as u8, (40 + id * 91 % 200) as u8, 90, 255]);
            }
            layer.indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
        }
        layer.elements.push((id, first, layer.indices.len() as u32 - first));
    }

    /// A facade with a window in it, and thousands of boxes in the building behind.
    fn building() -> Arc<Model> {
        let mut layer = Layer { name: "Building".into(), ..Layer::default() };
        let mut block = |low: [f32; 3], high: [f32; 3], id: u64| block(&mut layer, low, high, id);
        // the facade round a window of 4 by 4 m
        for (k, (low, high)) in [([0.0, 0.0, 0.0], [13.0, 0.3, 20.0]), ([17.0, 0.0, 0.0], [30.0, 0.3, 20.0]), ([13.0, 0.0, 0.0], [17.0, 0.3, 8.0]), ([13.0, 0.0, 12.0], [17.0, 0.3, 20.0])].into_iter().enumerate() {
            block(low, high, k as u64 + 1);
        }
        for k in 0..24_000u64 {
            let (x, y, z) = ((k % 30) as f32, 3.0 + (k / 600) as f32 * 0.5, (k / 30 % 20) as f32);
            block([x + 0.2, y, z + 0.2], [x + 0.8, y + 0.3, z + 0.8], k + 10);
        }
        Arc::new(Model::new("building".into(), "Test", vec![layer]))
    }

    /// The pixels two pictures of 800 wide differ in: place, and both colours.
    #[allow(clippy::type_complexity)]
    fn differences(a: &[u8], b: &[u8]) -> Vec<((usize, usize), [u8; 4], [u8; 4])> {
        let of = |p: &[u8]| [p[0], p[1], p[2], p[3]];
        a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate().filter(|(_, (a, b))| a != b).map(|(k, (a, b))| ((k % 800, k / 800), of(a), of(b))).collect()
    }

    /// How the model is cut in a picture, and whether its cut faces are filled.
    #[derive(Clone, Copy, Default)]
    struct Cutting {
        section: Option<SectionBox>,
        plane: Option<crate::section::SectionPlane>,
        caps: bool,
    }

    /// The graphics card with a picture to draw a model in.
    struct Easel {
        device: wgpu::Device,
        queue: wgpu::Queue,
        target: wgpu::Texture,
        size: (u32, u32),
        pipeline: ScenePipeline,
        model: Arc<Model>,
        index: Arc<ExplodeIndex>,
        looks: Arc<Vec<[f32; 4]>>,
    }

    impl Easel {
        fn new(model: Arc<Model>, size: (u32, u32), power_preference: wgpu::PowerPreference) -> Self {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
            let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference, ..Default::default() })).expect("adapter");
            Self::of(model, size, block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device"))
        }

        /// One held to what the browser gives (WebGL2), on this computer's OpenGL; none without it.
        fn as_in_the_browser(model: Arc<Model>, size: (u32, u32)) -> Option<Self> {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::GL, ..Default::default() });
            let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
            let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
            let device = block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })).ok()?;
            Some(Self::of(model, size, device))
        }

        fn of(model: Arc<Model>, size: (u32, u32), (device, queue): (wgpu::Device, wgpu::Queue)) -> Self {
            let format = wgpu::TextureFormat::Rgba8UnormSrgb;
            let target = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let pipeline = ScenePipeline::new(&device, format);
            Self { index: Arc::new(ExplodeIndex::new(&model)), device, queue, target, size, pipeline, model, looks: Arc::default() }
        }

        /// The model with its edges, as `camera` sees it.
        fn scene(&self, camera: Camera, units: &Arc<Vec<[f32; 4]>>, moving: bool, cutting: Option<Cutting>) -> ScenePrimitive {
            let cutting = cutting.unwrap_or_default();
            let p = ThemeKind::Light.palette();
            ScenePrimitive {
                model: Some(self.model.clone()),
                visible: vec![true; self.model.layers.len()],
                camera,
                settings: RenderSettings {
                    covered: false,
                    mode: RenderMode::SolidEdges,
                    grid: false,
                    background: srgb3(p.viewport),
                    grid_minor: srgb4(p.grid_minor),
                    grid_major: srgb4(p.grid_major),
                    model_matrix: glam::Mat4::IDENTITY,
                    section: cutting.section,
                    plane: cutting.plane.map(|p| p.uniform(&self.model.bounds)),
                    caps: cutting.caps,
                    grids: false,
                    ambient: false,
                    sun: None,
                    point_size: 2.5,
                    cloud_depth: false,
                    cloud_color: Default::default(),
                    bounds: None,
                },
                explode: Some(self.index.clone()),
                offsets: units.clone(),
                looks: self.looks.clone(),
                structural_selected: Arc::default(),
                structural_hovered: Arc::default(),
                structural_shown: None,
                datum: None,
                overlay: Default::default(),
                through: Default::default(),
                patterns: Default::default(),
                finishes: Default::default(),
                faces: Default::default(),
                caps: Default::default(),
                moving,
                half: Default::default(),
            }
        }

        /// Draws `scene`: the time the processor took for it, and until the graphics card was done
        /// with it (ms).
        fn draw(&mut self, scene: &ScenePrimitive) -> [f64; 2] {
            let (w, h) = self.size;
            let start = Instant::now();
            let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(w as f32, h as f32));
            scene.prepare(&mut self.pipeline, &self.device, &self.queue, &bounds, &Viewport::with_physical_size(iced::Size::new(w, h), 1.0));
            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            scene.render(&self.pipeline, &mut encoder, &self.target.create_view(&Default::default()), &iced::Rectangle { x: 0, y: 0, width: w, height: h });
            self.queue.submit([encoder.finish()]);
            let sent = start.elapsed();
            self.device.poll(wgpu::PollType::wait_indefinitely()).expect("drawn");
            [sent, start.elapsed()].map(|t| t.as_secs_f64() * 1000.0)
        }

        /// Draws `scene` until it need not be drawn any more: how often it was.
        fn settle(&mut self, scene: &ScenePrimitive) -> usize {
            (0..10).find(|_| {
                self.draw(scene);
                self.pipeline.kept()
            }).expect("a view at rest is kept")
        }

        fn picture(&self) -> Vec<u8> {
            read_target(&self.device, &self.queue, &self.target, self.size).expect("read back")
        }
    }

    /// Draws frames of `model`, one after another: the picture, and how many triangles were
    /// drawn and left out as hidden.
    #[allow(clippy::type_complexity)]
    fn frames(model: Arc<Model>) -> impl FnMut(Camera, &Arc<Vec<[f32; 4]>>, bool, Option<Cutting>) -> (Vec<u8>, (u64, u64)) {
        let mut easel = Easel::new(model, (800, 600), Default::default());
        move |camera: Camera, units: &Arc<Vec<[f32; 4]>>, moving: bool, cutting: Option<Cutting>| {
            // (waits for the frame, so its answers are there for the next)
            easel.draw(&easel.scene(camera, units, moving, cutting));
            (easel.picture(), easel.pipeline.drawn_and_hidden())
        }
    }

    /// `scene` drawn by a pipeline that drew nothing before.
    fn drawn_afresh(scene: &ScenePrimitive) -> Vec<u8> {
        let mut easel = Easel::new(scene.model.clone().unwrap(), (800, 600), Default::default());
        easel.draw(scene);
        easel.picture()
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_view_at_rest_is_drawn_once_and_shown_again_until_something_in_it_changes() {
        let model = building();
        let mut easel = Easel::new(model.clone(), (800, 600), Default::default());
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Front);
        camera.yaw += 0.4;
        camera.fit(&model.bounds, 800.0 / 600.0);
        let plain = Arc::new(unit_state(&[], &[]));
        let scene = easel.scene(camera, &plain, false, None);
        // once whole, asking what is hidden, and once without that
        assert!(easel.settle(&scene) <= 2);
        let first = easel.picture();
        assert!(first == drawn_afresh(&scene));
        // the same again, from values of its own: what the app hands over anew every frame
        easel.draw(&easel.scene(camera, &plain, false, None));
        assert!(easel.pipeline.kept() && easel.picture() == first);

        let units = |flag: u8| Arc::new(unit_state(&[], &[0, flag, flag, 0, 0]));
        let line = Arc::new(vec![([[0.0, -1.0, 0.0], [30.0, -1.0, 20.0]], [200, 0, 0, 255])]);
        let cut = Cutting { section: Some(SectionBox { max: glam::Vec3::new(20.0, 9.0, 12.0), ..SectionBox::around(&model.bounds) }), plane: None, caps: true };
        let same = || scene.clone();
        for (what, changed) in [
            ("the camera", ScenePrimitive { camera: Camera { yaw: camera.yaw + 0.1, ..camera }, ..same() }),
            ("a selection", ScenePrimitive { offsets: units(UNIT_SELECTED), ..same() }),
            ("a hidden element", ScenePrimitive { offsets: units(UNIT_HIDDEN), ..same() }),
            ("the display style", ScenePrimitive { settings: RenderSettings { mode: RenderMode::HiddenLine, ..scene.settings }, ..same() }),
            ("the rendered view", ScenePrimitive { settings: RenderSettings { mode: RenderMode::Rendered, ..scene.settings }, ..same() }),
            ("ambient shadows", ScenePrimitive { settings: RenderSettings { ambient: true, ..scene.settings }, ..same() }),
            ("the sun", ScenePrimitive { settings: RenderSettings { sun: Some(glam::Vec3::new(-0.5, -0.6, 0.6).normalize()), ..scene.settings }, ..same() }),
            ("a section", easel.scene(camera, &plain, false, Some(cut))),
            ("a line over it", ScenePrimitive { overlay: line, ..same() }),
            ("a layer switched off", ScenePrimitive { visible: vec![false], ..same() }),
        ] {
            easel.draw(&changed);
            assert!(!easel.pipeline.kept(), "{what} is drawn at once");
            let now = easel.picture();
            assert!(now != first, "{what} shows");
            assert!(now == drawn_afresh(&changed), "{what}: as when drawn afresh");
            easel.settle(&changed);
            assert!(easel.picture() == now, "{what}: kept as it was drawn");
            easel.settle(&scene);
            assert!(easel.picture() == first, "{what}: and back");
        }
        // a view that moves is drawn every frame
        let moving = ScenePrimitive { moving: true, ..same() };
        for _ in 0..3 {
            easel.draw(&moving);
            assert!(!easel.pipeline.kept());
        }
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn two_views_of_one_model_beside_each_other_are_each_as_drawn_alone() {
        use crate::viewport::render::Half;
        let model = building();
        let mut easel = Easel::new(model.clone(), (800, 600), Default::default());
        let camera = |preset| {
            let mut camera = Camera::default();
            camera.set_preset(preset);
            camera.fit(&model.bounds, 400.0 / 600.0);
            camera
        };
        let units = |flag: u8| Arc::new(unit_state(&[], &[0, flag, 0, 0, 0]));
        let cut = Cutting { section: Some(SectionBox { max: glam::Vec3::new(20.0, 9.0, 12.0), ..SectionBox::around(&model.bounds) }), plane: None, caps: true };
        let (plain, picked) = (units(0), units(UNIT_SELECTED));
        let worked = ScenePrimitive { half: Half::Worked, ..easel.scene(camera(ViewPreset::Iso), &plain, false, None) };
        let beside = ScenePrimitive { half: Half::Beside, ..easel.scene(camera(ViewPreset::Top), &picked, false, Some(cut)) };
        // both prepared, then both drawn, as the window does it: each in its half
        let both = |easel: &mut Easel, scenes: [&ScenePrimitive; 2]| {
            let port = Viewport::with_physical_size(iced::Size::new(800, 600), 1.0);
            let bounds = |k: usize| iced::Rectangle::new(iced::Point::new(400.0 * k as f32, 0.0), iced::Size::new(400.0, 600.0));
            for (k, scene) in scenes.iter().enumerate() {
                scene.prepare(&mut easel.pipeline, &easel.device, &easel.queue, &bounds(k), &port);
            }
            let mut encoder = easel.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            for (k, scene) in scenes.iter().enumerate() {
                scene.render(&easel.pipeline, &mut encoder, &easel.target.create_view(&Default::default()), &iced::Rectangle { x: 400 * k as u32, y: 0, width: 400, height: 600 });
            }
            easel.queue.submit([encoder.finish()]);
            easel.device.poll(wgpu::PollType::wait_indefinitely()).expect("drawn");
            easel.picture()
        };
        let alone = |scene: &ScenePrimitive, k: usize| {
            let mut easel = Easel::new(model.clone(), (800, 600), Default::default());
            let port = Viewport::with_physical_size(iced::Size::new(800, 600), 1.0);
            let whole = ScenePrimitive { half: Half::Whole, ..scene.clone() };
            whole.prepare(&mut easel.pipeline, &easel.device, &easel.queue, &iced::Rectangle::new(iced::Point::new(400.0 * k as f32, 0.0), iced::Size::new(400.0, 600.0)), &port);
            let mut encoder = easel.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            whole.render(&easel.pipeline, &mut encoder, &easel.target.create_view(&Default::default()), &iced::Rectangle { x: 400 * k as u32, y: 0, width: 400, height: 600 });
            easel.queue.submit([encoder.finish()]);
            easel.device.poll(wgpu::PollType::wait_indefinitely()).expect("drawn");
            easel.picture()
        };
        let half = |picture: &[u8], k: usize| -> Vec<u8> { picture.chunks_exact(800 * 4).flat_map(|row| row[k * 1600..(k + 1) * 1600].to_vec()).collect() };
        for round in 0..4 {
            let picture = both(&mut easel, [&worked, &beside]);
            assert!(half(&picture, 0) == half(&alone(&worked, 0), 0), "the one worked in, round {round}");
            assert!(half(&picture, 1) == half(&alone(&beside, 1), 1), "the one beside it, round {round}");
        }
        // the one worked in turns: the other stays, and is the same when the halves trade places
        let turned = ScenePrimitive { camera: Camera { yaw: 1.0, ..worked.camera }, ..worked.clone() };
        let picture = both(&mut easel, [&turned, &beside]);
        assert!(half(&picture, 0) == half(&alone(&turned, 0), 0) && half(&picture, 1) == half(&alone(&beside, 1), 1));
        let (left, right) = (ScenePrimitive { half: Half::Beside, ..turned.clone() }, ScenePrimitive { half: Half::Worked, ..beside.clone() });
        let picture = both(&mut easel, [&left, &right]);
        assert!(half(&picture, 0) == half(&alone(&turned, 0), 0) && half(&picture, 1) == half(&alone(&beside, 1), 1));
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn the_shaders_of_a_whole_model_draw_what_those_of_a_cut_one_do() {
        // a box round everything cuts nothing, and has the model drawn by the shaders that look
        // whether a pixel is cut away
        let model = building();
        let mut easel = Easel::new(model.clone(), (800, 600), Default::default());
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Iso);
        camera.fit(&model.bounds, 800.0 / 600.0);
        let units = Arc::new(unit_state(&[], &[0, UNIT_SELECTED]));
        let all = SectionBox::around(&model.bounds);
        let round = Cutting { section: Some(SectionBox { min: all.min - glam::Vec3::splat(5.0), max: all.max + glam::Vec3::splat(5.0), ..all }), ..Default::default() };
        for mode in [RenderMode::Solid, RenderMode::SolidEdges, RenderMode::HiddenLine, RenderMode::Wireframe, RenderMode::Rendered] {
            for shadows in [false, true] {
                let [whole, cut] = [None, Some(round)].map(|cutting| {
                    let mut scene = easel.scene(camera, &units, false, cutting);
                    scene.settings.mode = mode;
                    scene.settings.ambient = shadows;
                    scene.settings.sun = shadows.then(|| glam::Vec3::new(-0.5, -0.6, 0.6).normalize());
                    easel.settle(&scene);
                    easel.picture()
                });
                assert_eq!(differences(&whole, &cut).len(), 0, "{mode:?}, shadows {shadows}");
            }
        }
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn the_rendered_view_shows_the_materials_with_the_sky_behind_them() {
        // a wall of 4 by 3 m seen square on, from near by
        let mut layer = Layer { name: "Walls".into(), ..Layer::default() };
        block(&mut layer, [0.0, 0.0, 0.0], [4.0, 0.2, 3.0], 1);
        layer.colors.as_mut().unwrap().fill([170, 90, 70, 255]);
        let count = layer.vertex_count();
        let model = Arc::new(Model::new("wall".into(), "Test", vec![layer]));
        let mut easel = Easel::new(model.clone(), (800, 600), Default::default());
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Front);
        camera.fit(&model.bounds, 800.0 / 600.0);
        let plain = Arc::new(unit_state(&[], &[0, 0]));
        let mut scene = easel.scene(camera, &plain, false, None);
        scene.settings.mode = RenderMode::Rendered;
        easel.settle(&scene);
        let bare = easel.picture();
        // how many colours the middle of the wall has
        let colours = |picture: &[u8]| {
            let row = |y: usize| (300..500).map(move |x| (y * 800 + x) * 4);
            (260..340).flat_map(row).map(|k| [picture[k], picture[k + 1], picture[k + 2]]).collect::<std::collections::HashSet<_>>().len()
        };
        assert!(colours(&bare) < 30, "one colour and its light: {}", colours(&bare));
        // the sky: blue above, paler towards the horizon, and the same view without it when parallel
        let at = |picture: &[u8], x: usize, y: usize| { let k = (y * 800 + x) * 4; [picture[k], picture[k + 1], picture[k + 2]] };
        let top = at(&bare, 5, 5);
        assert!(top[2] > top[0] + 20, "{top:?}");
        // brickwork: its bricks and joints; what is told later goes to the card later
        let of = |finish: suite_domain::finish::Finish| Arc::new(vec![Some(Arc::new(vec![finish as u8; count]))]);
        scene.finishes = of(suite_domain::finish::Finish::Brick);
        easel.settle(&scene);
        let brick = easel.picture();
        assert!(colours(&brick) > 200, "{}", colours(&brick));
        scene.finishes = of(suite_domain::finish::Finish::Concrete);
        easel.settle(&scene);
        assert!(easel.picture() != brick, "another material looks another way");
        assert!(easel.picture() == drawn_afresh(&scene));
        // the shaded view knows nothing of it
        let solid = |finishes| ScenePrimitive { settings: RenderSettings { mode: RenderMode::Solid, ..scene.settings }, finishes, ..scene.clone() };
        easel.settle(&solid(scene.finishes.clone()));
        let after = easel.picture();
        assert!(after == drawn_afresh(&solid(Default::default())));
        // a parallel view keeps its paper
        scene.camera.ortho = true;
        easel.settle(&scene);
        let paper = at(&easel.picture(), 5, 5);
        assert!(paper[0].abs_diff(paper[2]) < 12, "{paper:?}");
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_turning_view_asks_little_and_comes_to_rest_as_drawn_afresh() {
        let model = building();
        let mut easel = Easel::new(model.clone(), (800, 600), Default::default());
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Front);
        camera.fit(&model.bounds, 800.0 / 600.0);
        let units = Arc::new(unit_state(&[], &[]));
        easel.settle(&easel.scene(camera, &units, false, None));
        easel.draw(&easel.scene(camera, &units, true, None));
        let (_, hidden) = easel.pipeline.drawn_and_hidden();
        assert!(hidden > 0, "what is known at rest is used when it starts to move");
        let mut asked = Vec::new();
        for _ in 0..12 {
            camera.yaw += 0.01;
            easel.draw(&easel.scene(camera, &units, true, None));
            asked.push(easel.pipeline.draws_and_questions().1);
        }
        let (drawn, still_hidden) = easel.pipeline.drawn_and_hidden();
        assert!(still_hidden * 2 > hidden, "a good part stays out while it turns: {drawn} drawn, {still_hidden} hidden");
        // the hand pauses: everything is asked about, and the frame at rest needs no more
        easel.draw(&easel.scene(camera, &units, true, None));
        let all = easel.pipeline.draws_and_questions().1;
        assert!(asked[4..].iter().all(|n| *n > 0 && n * 2 < all), "{asked:?} of {all}");
        let rest = easel.scene(camera, &units, false, None);
        easel.draw(&rest);
        assert!(easel.pipeline.drawn_and_hidden().1 > 0);
        assert!(easel.picture() == drawn_afresh(&rest));
        // a click selects, and hides nothing: what is known stays known
        let selected = easel.scene(camera, &Arc::new(unit_state(&[], &[UNIT_SELECTED; 40])), false, None);
        easel.draw(&selected);
        assert!(!easel.pipeline.kept() && easel.pipeline.drawn_and_hidden().1 > 0);
        assert!(easel.picture() == drawn_afresh(&selected));
    }

    /// A building of ten trades, each of ten thousand boxes all over it, behind facades with
    /// windows: many parts in many layers, most of them out of sight.
    fn trades() -> Arc<Model> {
        let mut layers = Vec::new();
        for l in 0..10u64 {
            let mut layer = Layer { name: format!("Trade {l}"), ..Layer::default() };
            for k in 0..10_000u64 {
                let n = k * 10 + l;
                let (x, y, z) = ((n % 100) as f32 * 0.6, (n / 100 % 25) as f32 * 1.2 + 1.0, (n / 2500) as f32 * 0.75);
                block(&mut layer, [x, y, z], [x + 0.4, y + 0.5, z + 0.4], n + 1000);
            }
            layers.push(layer);
        }
        let mut facades = Layer { name: "Facades".into(), ..Layer::default() };
        for k in 0..20u64 {
            let x = k as f32 * 3.0;
            for (y, id) in [(0.0, 1), (32.0, 101)] {
                block(&mut facades, [x, y, 0.0], [x + 2.2, y + 0.3, 30.0], id + k);
            }
        }
        layers.push(facades);
        Arc::new(Model::new("trades".into(), "Test", layers))
    }

    /// What a frame costs, printed: the time of the processor and of the whole frame (medians),
    /// the draw calls and the parts asked about.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_soft_shadow_lies_in_a_corner_and_not_behind_what_stands_in_front() {
        // a wall seen square on, with a ledge on it to the left and a panel 10 m before it to the right
        let mut layer = Layer { name: "Walls".into(), ..Layer::default() };
        block(&mut layer, [-6.0, 10.0, 0.0], [6.0, 10.2, 6.0], 1);
        block(&mut layer, [-4.0, 9.7, 2.0], [-2.0, 10.0, 4.0], 2);
        block(&mut layer, [2.0, 0.0, 2.0], [4.0, 0.1, 4.0], 3);
        let model = Arc::new(Model::new("walls".into(), "Test", vec![layer]));
        let mut easel = Easel::new(model.clone(), (800, 600), Default::default());
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Front);
        camera.ortho = true;
        camera.fit(&model.bounds, 800.0 / 600.0);
        let mut scene = easel.scene(camera, &Arc::new(unit_state(&[], &[0, 0, 0, 0])), false, None);
        scene.settings.mode = RenderMode::Solid;
        easel.settle(&scene);
        let bare = easel.picture();
        scene.settings.ambient = true;
        easel.settle(&scene);
        let soft = easel.picture();
        // how much darker each column became, over the rows in the middle (steps of 255)
        let darker: Vec<f32> = (0..800).map(|x| (290..310).map(|y| {
            let k = (y * 800 + x) * 4;
            f32::from(bare[k]) - f32::from(soft[k])
        }).sum::<f32>() / 20.0).collect();
        let (left, right) = darker.split_at(400);
        let most = |part: &[f32]| part.iter().copied().fold(0.0, f32::max);
        assert!(most(left) > 15.0, "a shadow beside the ledge: {}", most(left));
        assert!(most(&right[20..380]) < 1.0, "none beside the panel: {}", most(&right[20..380]));
        // it fades: outside the ledge there is one step into it, at its edge, and no more
        let steps = left.windows(2).filter(|w| (w[1] - w[0]).abs() > 8.0).count();
        assert!(steps <= 4, "{steps} steps: {left:?}");
    }

    /// A post of 6 m on a floor, seen from above with the sun in the east at 45 degrees: its shadow lies
    /// as long as it is high to the west, and nowhere else. Off, the picture is what it was.
    fn a_post_throws_its_shadow_away_from_the_sun(mut easel: Easel) {
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Top);
        camera.ortho = true;
        camera.fit(&easel.model.bounds, 800.0 / 600.0);
        let mut scene = easel.scene(camera, &Arc::new(unit_state(&[], &[0, 0, 0])), false, None);
        scene.settings.mode = RenderMode::Solid;
        easel.settle(&scene);
        let bare = easel.picture();
        assert_eq!(easel.pipeline.sun_work(), (1, 0), "no depth from the sun is kept until it is asked for");
        // how light the picture is around a place on the floor
        let light = |picture: &[u8], x: f32, y: f32| {
            let c = camera.view_proj(800.0 / 600.0).project_point3(glam::Vec3::new(x, y, 0.0));
            let (px, py) = (((c.x * 0.5 + 0.5) * 800.0) as usize, ((0.5 - c.y * 0.5) * 600.0) as usize);
            (0..25).map(|k| f32::from(picture[((py + k / 5 - 2) * 800 + px + k % 5 - 2) * 4])).sum::<f32>() / 25.0
        };
        scene.settings.sun = Some(glam::Vec3::new(1.0, 0.0, 1.0).normalize());
        easel.settle(&scene);
        let sunny = easel.picture();
        assert!(easel.pipeline.sun_work().0 > 1 && easel.pipeline.sun_work().1 > 0);
        let open = light(&sunny, 4.0, 0.0);
        for x in [-1.5, -3.0, -5.5] {
            assert!(light(&sunny, x, 0.0) < 0.85 * open, "{x} m west lies in the shadow: {} beside {open}", light(&sunny, x, 0.0));
        }
        for (x, y) in [(-7.5, 0.0), (1.5, 0.0), (-3.0, 2.0), (-3.0, -2.0), (0.0, 3.0)] {
            assert!((light(&sunny, x, y) - open).abs() < 3.0, "{x}, {y} lies in the sun: {} beside {open}", light(&sunny, x, y));
        }
        // turned to the south, the shadow turns with it to the north
        scene.settings.sun = Some(glam::Vec3::new(0.0, -1.0, 1.0).normalize());
        easel.settle(&scene);
        let south = easel.picture();
        assert!(light(&south, 0.0, 3.0) < 0.85 * light(&south, -3.0, 0.0));
        scene.settings.sun = None;
        easel.settle(&scene);
        assert!(easel.picture() == bare, "off, the picture is what it was");
        assert_eq!(easel.pipeline.sun_work().1, 0, "and nothing is drawn for the sun");
    }

    fn post() -> Arc<Model> {
        let mut layer = Layer { name: "Post".into(), ..Layer::default() };
        block(&mut layer, [-9.0, -7.0, -0.2], [9.0, 7.0, 0.0], 1);
        block(&mut layer, [-0.5, -0.5, 0.0], [0.5, 0.5, 6.0], 2);
        // (one colour, so only the light tells places apart)
        layer.colors = None;
        Arc::new(Model::new("post".into(), "Test", vec![layer]))
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn the_sun_throws_a_shadow_away_from_it_and_costs_nothing_when_off() {
        a_post_throws_its_shadow_away_from_the_sun(Easel::new(post(), (800, 600), Default::default()));
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn the_sun_throws_its_shadow_in_the_browser_too() {
        match Easel::as_in_the_browser(post(), (800, 600)) {
            Some(easel) => a_post_throws_its_shadow_away_from_the_sun(easel),
            None => println!("no OpenGL on this computer: not measured in ms, nothing tested"),
        }
    }

    #[test]
    #[ignore = "needs a GPU; prints what a frame costs"]
    fn the_cost_of_a_frame() {
        let model = trades();
        let mut easel = Easel::new(model.clone(), (1920, 1080), power_preference(std::env::var("O3V_BENCH_GPU").ok().as_deref()));
        let units = Arc::new(unit_state(&[], &[]));
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Front);
        camera.yaw += 0.3;
        camera.pitch = 0.3;
        camera.fit(&model.bounds, 1920.0 / 1080.0);
        let whole = SectionBox::around(&model.bounds);
        let cut = Cutting { section: Some(SectionBox { min: whole.min + glam::Vec3::splat(4.0), max: whole.max - glam::Vec3::splat(4.0), turn: 0.1, ..whole }), plane: None, caps: true };
        for (name, mode, cutting, moving) in [
            ("turning", RenderMode::Solid, None, true),
            ("turning, edges", RenderMode::SolidEdges, None, true),
            ("turning, edges, cut and filled", RenderMode::SolidEdges, Some(cut), true),
            ("at rest, edges", RenderMode::SolidEdges, None, false),
        ] {
            let mut times = [Vec::new(), Vec::new()];
            let (mut draws, mut asked) = (0, 0);
            for frame in 0..70 {
                let turned = Camera { yaw: camera.yaw + if moving { frame as f32 * 0.01 } else { 0.0 }, ..camera };
                let mut scene = easel.scene(turned, &units, moving, cutting);
                scene.settings.mode = mode;
                let took = easel.draw(&scene);
                // the first frames send the model, and wait for the first answers
                if frame >= 10 {
                    times.iter_mut().zip(took).for_each(|(all, t)| all.push(t));
                    let (d, a) = easel.pipeline.draws_and_questions();
                    (draws, asked) = (draws + d, asked + a);
                }
            }
            let [processor, frame] = times.map(|mut t| {
                t.sort_by(f64::total_cmp);
                t[t.len() / 2]
            });
            println!("{name}: processor {processor:.2} ms, frame {frame:.2} ms, {} draws, {} questions, {:?} triangles drawn and hidden", draws / 60, asked / 60, easel.pipeline.drawn_and_hidden());
        }
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn leaving_out_what_a_facade_hides_changes_no_pixel_and_what_a_window_shows_stays() {
        let model = building();
        let index = ExplodeIndex::new(&model);
        let mut frame = frames(model.clone());
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Front);
        camera.fit(&model.bounds, 800.0 / 600.0);
        let units = Arc::new(unit_state(&[], &[]));
        let mut turned = camera;
        for step in 0..6 {
            turned.yaw = camera.yaw + step as f32 * 0.12;
            let (whole, counts) = frame(turned, &units, false, None);
            assert_eq!(counts.1, 0, "another view at rest: nothing is known of it yet");
            let (mut less, mut left) = frame(turned, &units, false, None);
            for _ in 0..2 {
                (less, left) = frame(turned, &units, false, None);
            }
            assert!(left.1 * 3 > left.0, "a good part lies behind the facade: {left:?}");
            assert!(whole == less, "step {step}: the picture changed ({left:?})");
        }
        // hiding the facade shows the building behind it in that same frame
        let mut flags = vec![0u8; index.len()];
        for k in 0..4 {
            flags[index.unit(0, k * 24)] = UNIT_HIDDEN;
        }
        let (_, open) = frame(turned, &Arc::new(unit_state(&[], &flags)), false, None);
        assert_eq!(open.1, 0);
        // and turning on leaves parts out while it moves
        for step in 0..6 {
            turned.yaw += step as f32 * 0.01;
            frame(turned, &units, true, None);
        }
        assert!(frame(turned, &units, true, None).1 .1 > 0);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn a_cut_view_draws_what_is_left_and_shows_and_no_pixel_changes() {
        let model = building();
        let index = ExplodeIndex::new(&model);
        let (mut frame, mut whole) = (frames(model.clone()), frames(model.clone()));
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Front);
        camera.yaw += 0.3;
        camera.fit(&model.bounds, 800.0 / 600.0);
        let units = Arc::new(unit_state(&[], &[]));
        // everything is drawn where something is moved: a part of the facade, which each cut takes away
        let mut offsets = vec![[0.0f32; 4]; index.len()];
        offsets[index.unit(0, 0)] = [0.0, -0.001, 0.0, 0.0];
        let moved = Arc::new(unit_state(&offsets, &[]));
        let bounds = SectionBox::around(&model.bounds);
        let section = |turn: f32| Some(SectionBox { min: glam::Vec3::new(4.3, 7.15, 2.4), max: glam::Vec3::new(21.4, 19.2, 14.5), turn, ..bounds });
        let plane = Some(crate::section::SectionPlane { normal: glam::Vec3::NEG_Y, offset: -7.15 });
        for (k, cutting) in [
            Cutting { section: section(0.0), plane: None, caps: true },
            Cutting { section: section(0.2), plane: None, caps: true },
            Cutting { section: section(0.0), plane: None, caps: false },
            Cutting { section: None, plane, caps: true },
        ].into_iter().enumerate() {
            let (all, every) = whole(camera, &moved, false, Some(cutting));
            let (first, left) = frame(camera, &units, false, Some(cutting));
            let other = differences(&first, &all);
            println!("cut {k}: {left:?} of {every:?}, {} pixels differ: {:?}", other.len(), &other[..other.len().min(12)]);
            if let Some(dir) = std::env::var_os("O3V_TEST_PICTURES").map(std::path::PathBuf::from) {
                crate::write_png(&dir.join(format!("cut{k}-all.png")), 800, 600, &all).expect("png");
                crate::write_png(&dir.join(format!("cut{k}-less.png")), 800, 600, &first).expect("png");
            }
            assert!(other.is_empty(), "cut {k}: what is cut away is left out");
            assert!(left.0 < every.0, "cut {k}: {left:?} of {every:?}");
            let (mut less, mut known) = (first, left);
            for _ in 0..3 {
                (less, known) = frame(camera, &units, false, Some(cutting));
            }
            assert!(less == all, "cut {k}: what lies behind something is left out");
            assert!(known.1 > 0, "cut {k}: {known:?}");
        }
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn bars_left_out_in_closed_concrete_change_no_pixel_and_a_cut_shows_them() {
        // a beam with bars in it and one that comes out, the bars known to be cast in or not
        let beam = |inside: Vec<(u32, u32)>| {
            let mut concrete = Layer { name: "Beams".into(), ..Layer::default() };
            block(&mut concrete, [0.0; 3], [5.0, 0.4, 0.6], 1);
            let mut bars = Layer { name: "Beams › Bars".into(), inside, ..Layer::default() };
            for (low, high) in [([0.1, 0.1, 0.1], [4.9, 0.13, 0.13]), ([0.1, 0.25, 0.1], [4.9, 0.28, 0.13]), ([0.1, 0.1, 0.4], [5.6, 0.13, 0.43])] {
                block(&mut bars, low, high, 1);
            }
            bars.elements = vec![(1, 0, 108)];
            Arc::new(Model::new("beam".into(), "Test", vec![concrete, bars]))
        };
        let units = Arc::new(unit_state(&[], &[]));
        let (known, unknown) = (beam(vec![(0, 72)]), beam(Vec::new()));
        let mut camera = Camera::default();
        camera.fit(&known.bounds, 800.0 / 600.0);
        let (mut less, mut whole) = (frames(known), frames(unknown));
        let (a, drawn) = less(camera, &units, false, None);
        let (b, all) = whole(camera, &units, false, None);
        assert!(a == b, "the picture is the same without the bars in the concrete");
        assert_eq!((drawn.0, all.0), (24, 48));
        // cut lengthwise: the bars show, as they did
        let section = Some(SectionBox { min: glam::Vec3::new(-1.0, 0.11, -1.0), max: glam::Vec3::splat(9.0), turn: 0.0, pivot: glam::Vec3::ZERO });
        let cut = Some(Cutting { section, ..Default::default() });
        let (c, _) = less(camera, &units, false, cut);
        let (d, _) = whole(camera, &units, false, cut);
        assert!(c == d && c != a);
        // with the cut filled they lie behind the fill: left out again
        let filled = Some(Cutting { section, caps: true, ..Default::default() });
        let (e, drawn) = less(camera, &units, false, filled);
        assert!(e != c && e != a);
        assert_eq!(drawn.0, 24);
        assert!(less(camera, &units, false, cut).0 == c, "and there when the fill goes");
        // and closed again
        assert!(less(camera, &units, false, None).0 == a);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn hidden_unit_is_not_drawn() {
        // two unit squares facing +Z: red element 10 at z = 0 under green element 20 at z = 1
        let mut positions = Vec::new();
        for z in [0.0, 1.0] {
            positions.extend_from_slice(&[0.0, 0.0, z, 1.0, 0.0, z, 1.0, 1.0, z, 0.0, 1.0, z]);
        }
        let colors = [[255, 0, 0, 255]; 4].into_iter().chain([[0, 255, 0, 255]; 4]).collect();
        let layer = Layer {
            name: "Squares".into(),
            positions,
            normals: [0.0, 0.0, 1.0].repeat(8),
            colors: Some(colors),
            indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
            elements: vec![(10, 0, 6), (20, 6, 6)],
            ..Layer::default()
        };
        let model = Arc::new(Model::new("squares".into(), "Test", vec![layer]));
        let index = Arc::new(ExplodeIndex::new(&model));
        let shown = render_middle(&model, &index, Arc::new(unit_state(&[], &[])));
        assert!(shown[1] > shown[0], "the green square on top: {shown:?}");
        let mut flags = vec![0u8; index.len()];
        flags[index.unit(0, 4)] = UNIT_HIDDEN;
        let hidden = render_middle(&model, &index, Arc::new(unit_state(&[], &flags)));
        assert!(hidden[0] > hidden[1], "the red square once the green one is hidden: {hidden:?}");
    }

    #[test]
    fn frame_stats_counts_frames_over_budget() {
        let s = frame_stats(&[5.0, 5.0, 20.0, 8.0], 0.038);
        assert_eq!(s.frames, 4);
        assert_eq!(s.over_budget, 1);
        assert_eq!(s.max_ms, 20.0);
        assert_eq!(s.p95_ms, 20.0);
        assert!((s.fps - 105.26).abs() < 0.01);
    }

    #[test]
    fn power_preference_picks_the_integrated_gpu_on_request() {
        assert_eq!(power_preference(Some("low")), wgpu::PowerPreference::LowPower);
        assert_eq!(power_preference(Some("integrated")), wgpu::PowerPreference::LowPower);
        assert_eq!(power_preference(Some("high")), wgpu::PowerPreference::HighPerformance);
        assert_eq!(power_preference(None), wgpu::PowerPreference::HighPerformance);
    }

    #[test]
    fn synthetic_has_one_element_per_box() {
        let m = synthetic(25);
        let ids: std::collections::BTreeSet<u64> = m.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
        assert_eq!(ids, (1..=25).collect());
        assert_eq!(m.triangle_count(), 25 * 12);
        assert_eq!(m.element_props(7).first().map(|(k, v)| (k.as_str(), v.as_str())), Some(("Name", "Box 7")));
    }

    #[test]
    fn passes_needs_fps_and_p95() {
        let s = |fps, p95_ms| FrameStats { frames: 300, fps, p95_ms, max_ms: p95_ms, over_budget: 0 };
        assert!(s(130.0, 8.0).passes());
        assert!(!s(130.0, 9.0).passes());
        assert!(!s(110.0, 7.0).passes());
    }

    #[test]
    fn the_structural_frame_has_n_members_supports_and_hinges() {
        for n in [1, 7, 300, 2000] {
            let f = structural_frame(n);
            assert_eq!(f.members.len(), n, "n = {n}");
            // every member end is a node of the model, and every node is used
            let used: std::collections::HashSet<u64> = f.members.iter().flat_map(|m| m.nodes.iter().copied()).collect();
            assert_eq!(used.len(), f.nodes.len());
            assert!(used.iter().all(|id| f.node(*id).is_some()));
            // supports on the ground nodes only
            assert!(f.nodes.iter().all(|nd| nd.support.is_some() == (nd.p.z == 0.0)));
            // 10 % of the member ends hinged: both ends of every tenth member
            let hinged: usize = f.members.iter().map(|m| m.releases.iter().filter(|r| r.is_some()).count()).sum();
            assert_eq!(hinged, 2 * n.div_ceil(10));
            assert!(f.members.iter().all(|m| m.releases[0].is_some() == m.releases[1].is_some()));
            // no member of zero length
            assert!(f.members.iter().all(|m| f.member_ends(m).is_some_and(|(a, b)| a.distance(b) > 1.0)));
        }
    }

    /// Renders the portal frame fixture offscreen, from the front with one member selected, and
    /// checks the axes, the nodes and the selection are drawn where they project; then in the iso
    /// view with one member selected and one hovered, and checks both are marked along their whole
    /// length. Writes `target/structural-renders/portal_frame.png` and `portal_frame_iso.png`.
    /// `cargo test --release --lib bench -- --ignored`.
    #[test]
    #[ignore = "needs a GPU; writes a PNG file"]
    fn renders_the_portal_frame() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/bim-structural/tests/fixtures/portal_frame.samjson");
        let model = Arc::new(loaders::load(&path).expect("portal frame"));
        let display = model.structural_display.clone().expect("a display");
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("an adapter");
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
        let (w, h) = (960u32, 600u32);
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.target"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pipeline = ScenePipeline::new(&device, format);
        let mut camera = Camera::default();
        camera.set_preset(ViewPreset::Front);
        camera.fit(&model.bounds, w as f32 / h as f32);
        let p = ThemeKind::Light.palette();
        let settings = RenderSettings {
            covered: false,
            mode: RenderMode::Solid,
            grid: false,
            background: srgb3(p.viewport),
            grid_minor: srgb4(p.grid_minor),
            grid_major: srgb4(p.grid_major),
            model_matrix: glam::Mat4::IDENTITY,
            section: None,
            plane: None,
            caps: false,
            grids: false,
            ambient: false,
            sun: None,
            point_size: 2.5,
            cloud_depth: false,
            cloud_color: Default::default(),
            bounds: None,
        };
        // the last member selected
        let member = display.items.iter().rposition(|i| i.kind == bim_structural::ItemKind::Member).unwrap() as u32;
        let viewport = Viewport::with_physical_size(iced::Size::new(w, h), 1.0);
        let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(w as f32, h as f32));
        let mut render = |camera: Camera, selected: Marks, hovered: Marks, name: &str| {
            let primitive = ScenePrimitive {
                model: Some(model.clone()),
                visible: Vec::new(),
                camera,
                settings,
                explode: None,
                offsets: Arc::default(),
                looks: Default::default(),
                structural_selected: Arc::new(selected),
                structural_hovered: Arc::new(hovered),
                structural_shown: None,
                datum: None,
                overlay: Default::default(),
                through: Default::default(),
                patterns: Default::default(),
                finishes: Default::default(),
                faces: Default::default(),
                caps: Default::default(),
                moving: false,
                half: Default::default(),
            };
            primitive.prepare(&mut pipeline, &device, &queue, &bounds, &viewport);
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            primitive.render(&pipeline, &mut encoder, &view, &iced::Rectangle { x: 0, y: 0, width: w, height: h });
            queue.submit([encoder.finish()]);
            let rgba = read_target(&device, &queue, &target, (w, h)).expect("read back");
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/structural-renders");
            std::fs::create_dir_all(&dir).expect("folder");
            crate::write_png(&dir.join(name), w, h, &rgba).expect("png");
            rgba
        };
        let rgba = render(camera, display.marks([member]), Marks::default(), "portal_frame.png");
        let pixel = |rgba: &[u8], camera: &Camera, q: [f32; 3]| {
            let c = camera.view_proj(w as f32 / h as f32) * glam::Vec3::from(q).extend(1.0);
            let (x, y) = (((c.x / c.w + 1.0) * 0.5 * w as f32) as usize, ((1.0 - c.y / c.w) * 0.5 * h as f32) as usize);
            let at = 4 * (y * w as usize + x);
            [rgba[at], rgba[at + 1], rgba[at + 2]]
        };
        let near = |a: [u8; 3], b: [u8; 3], tol: i32| (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol);
        let bg = settings.background.map(|v| (v * 255.0).round() as u8);
        assert!(near([rgba[0], rgba[1], rgba[2]], bg, 2), "background in the corner");
        let axis = [28u8, 77, 135];
        let amber = [217u8, 119, 6];
        // the axis colour 65 % of the way to the hover tint (light background)
        let hover = [167u8, 130, 77];
        for (k, item) in display.items.iter().enumerate() {
            match item.kind {
                bim_structural::ItemKind::Member => {
                    let s = display.segs[item.segs.0 as usize];
                    let mid = [0, 1, 2].map(|i| 0.5 * (s.a[i] + s.b[i]));
                    let want = if k as u32 == member { amber } else { axis };
                    let got = pixel(&rgba, &camera, mid);
                    assert!(near(got, want, 40), "member {k}: {got:?}, want {want:?}");
                }
                _ => {
                    let g = display.glyphs[item.glyphs.0 as usize];
                    assert!(!near(pixel(&rgba, &camera, g.pos), bg, 30), "node {k} drawn: {:?}", pixel(&rgba, &camera, g.pos));
                }
            }
        }

        // in perspective from the side, members recede: their two ends lie at different depths. The
        // selected and the hovered member are wider on top and must win the depth test along their
        // whole length, not only on the half where the wider quad happens to lie in front.
        let mut iso = Camera::default();
        iso.set_preset(ViewPreset::Iso);
        iso.fit(&model.bounds, w as f32 / h as f32);
        let first = display.items.iter().position(|i| i.kind == bim_structural::ItemKind::Member).unwrap() as u32;
        let rgba = render(iso, display.marks([member]), display.marks([first]), "portal_frame_iso.png");
        let vp = iso.view_proj(w as f32 / h as f32);
        for (k, want) in [(member, amber), (first, hover)] {
            let s = display.segs[display.items[k as usize].segs.0 as usize];
            let (za, zb) = ((vp * glam::Vec3::from(s.a).extend(1.0)), (vp * glam::Vec3::from(s.b).extend(1.0)));
            assert!((za.z / za.w - zb.z / zb.w).abs() > 1e-4, "member {k} recedes");
            for t in [0.2f32, 0.35, 0.65, 0.8] {
                let q = [0, 1, 2].map(|i| s.a[i] + (s.b[i] - s.a[i]) * t);
                let got = pixel(&rgba, &iso, q);
                assert!(near(got, want, 40), "member {k} at {t}: {got:?}, want {want:?}");
            }
        }
    }

    #[test]
    fn scenarios_generate_and_combine() {
        let m = scenario(Path::new("structural:300")).unwrap();
        let d = m.structural_display.as_ref().expect("a display");
        assert_eq!(d.segs.len(), 300);
        assert_eq!(d.glyphs.len(), m.structural[0].doc.nodes.len());
        let both = scenario(Path::new("structural:300+synthetic:50")).unwrap();
        assert_eq!(both.triangle_count(), 50 * 12);
        assert_eq!(both.structural_display.as_ref().unwrap().segs.len(), 300);
        assert_eq!(both.file_name(), "structural:300+synthetic:50");
        assert!(scenario(Path::new("structural:many")).is_err());
    }
}
