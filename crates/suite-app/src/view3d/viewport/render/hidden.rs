//! What lies wholly behind something else is not drawn.
//!
//! After the opaque surfaces of a frame the graphics card is asked, for the box round every chunk
//! in view, whether any pixel of it would show. The answers come back a frame or two later and the
//! chunks whose box shows nowhere are left out from then on, and asked again every frame. A wall
//! with windows hides what is behind its brickwork and not what is behind its glass, whatever its
//! triangles are, as the pixels themselves are looked at.
//!
//! An answer is of the camera it was asked with. While the view moves it is used for the next
//! frames, so what comes round a corner can be a frame late; at rest only answers of that very
//! camera count, and all else is drawn.

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The most boxes one frame asks about (what a query set holds at most).
const MOST: usize = 4096;
/// Drawing a chunk of fewer triangles costs no more than asking about it.
const LEAST: u32 = 96;
/// Frames whose answers are under way at the same time.
const SLOTS: usize = 3;

/// The camera a question was asked with.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Look {
    pub clip: Mat4,
    pub eye: Vec3,
    /// The length the model measures across: how far the eye may have gone is a part of it.
    pub size: f32,
}

impl Look {
    fn towards(&self) -> Vec3 {
        // the row of the depth: what lies further along it lies deeper, in perspective and parallel
        self.clip.row(2).truncate().normalize_or_zero()
    }

    /// Whether what `self` did not see is still likely hidden for `now`: the view turned or went
    /// on a little, and did not jump elsewhere.
    fn near(&self, now: &Look) -> bool {
        self.towards().dot(now.towards()) > 0.96 && self.eye.distance(now.eye) < now.size * 0.25
    }
}

/// Free, asked by a frame, or on its way back.
#[derive(PartialEq)]
enum State {
    Free,
    Asked,
    Coming,
}

struct Slot {
    buffer: wgpu::Buffer,
    state: State,
    boxes: Vec<u32>,
    look: Option<Look>,
    turn: u64,
    /// The number of the frame that asked.
    frame: u64,
    /// The frame that asked was drawn.
    drawn: AtomicBool,
    /// 1: the answers are there; 2: they never come.
    ready: Arc<AtomicU8>,
}

pub(super) struct Hidden {
    pipeline: wgpu::RenderPipeline,
    pub queries: wgpu::QuerySet,
    answers: wgpu::Buffer,
    slots: [Slot; SLOTS],
    /// The slot this frame asks with.
    asking: Option<usize>,
    boxes: Option<wgpu::Buffer>,
    count: u32,
    /// Goes up when the boxes, or what shows of the model, change: older answers are void.
    turn: u64,
    frame: u64,
    /// Per box, whether it showed nowhere, and the camera that was asked with.
    known: Option<(Look, Vec<bool>)>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Box3 {
    low: [f32; 3],
    high: [f32; 3],
}

impl Hidden {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout) -> Self {
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("o3v.hidden"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_box"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Box3>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_none"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::empty() })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview: None,
            cache: None,
        });
        let buffer = |label, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (MOST * 8) as u64, usage, mapped_at_creation: false });
        Self {
            pipeline,
            queries: device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("o3v.hidden.queries"), ty: wgpu::QueryType::Occlusion, count: MOST as u32 }),
            answers: buffer("o3v.hidden.answers", wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            slots: std::array::from_fn(|_| Slot {
                buffer: buffer("o3v.hidden.back", wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                state: State::Free,
                boxes: Vec::new(),
                look: None,
                turn: 0,
                frame: 0,
                drawn: AtomicBool::new(false),
                ready: Arc::default(),
            }),
            asking: None,
            boxes: None,
            count: 0,
            turn: 0,
            frame: 0,
            known: None,
        }
    }

    /// The boxes from now on, each `margin` wider all round so that a surface on the side of its
    /// box does not hide it.
    pub fn set_boxes(&mut self, device: &wgpu::Device, boxes: impl Iterator<Item = (Vec3, Vec3)>, margin: f32) {
        let boxes: Vec<Box3> = boxes.map(|(low, high)| Box3 { low: (low - margin).to_array(), high: (high + margin).to_array() }).collect();
        self.count = boxes.len() as u32;
        self.boxes = (!boxes.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("o3v.hidden.boxes"), contents: bytemuck::cast_slice(&boxes), usage: wgpu::BufferUsages::VERTEX })
        });
        self.forget();
    }

    /// Something else than the camera changed: nothing is known to be hidden any more.
    pub fn forget(&mut self) {
        self.turn += 1;
        self.known = None;
    }

    /// Takes in the answers that came back since the frame before.
    pub fn collect(&mut self, device: &wgpu::Device) {
        self.asking = None;
        for slot in &mut self.slots {
            if slot.state != State::Asked {
                continue;
            }
            if !slot.drawn.swap(false, Ordering::Relaxed) {
                slot.state = State::Free;
                continue;
            }
            slot.ready = Arc::default();
            let ready = slot.ready.clone();
            slot.buffer.slice(..(slot.boxes.len() * 8) as u64).map_async(wgpu::MapMode::Read, move |r| ready.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release));
            slot.state = State::Coming;
        }
        device.poll(wgpu::PollType::Poll).ok();
        let mut newest = 0;
        for slot in &mut self.slots {
            if slot.state != State::Coming {
                continue;
            }
            match slot.ready.load(Ordering::Acquire) {
                0 => continue,
                1 => {
                    let part = slot.buffer.slice(..(slot.boxes.len() * 8) as u64);
                    // of several that came back at once, the last one asked
                    if let Some(look) = slot.look.filter(|_| slot.turn == self.turn && slot.frame > newest) {
                        newest = slot.frame;
                        let samples: Vec<u64> = bytemuck::pod_collect_to_vec(&part.get_mapped_range());
                        let mut hidden = vec![false; self.count as usize];
                        // a frame in which nothing shows was not counted at all
                        if samples.iter().any(|n| *n > 0) {
                            for (b, _) in slot.boxes.iter().zip(&samples).filter(|(_, n)| **n == 0) {
                                hidden[*b as usize] = true;
                            }
                        }
                        self.known = Some((look, hidden));
                    }
                    slot.buffer.unmap();
                }
                _ => {}
            }
            slot.state = State::Free;
        }
    }

    /// Per box, whether it is left out of a frame with camera `now`; empty when nothing is known.
    pub fn left_out(&self, now: &Look, moving: bool) -> &[bool] {
        match &self.known {
            Some((look, hidden)) if look == now || (moving && look.near(now)) => hidden,
            _ => &[],
        }
    }

    /// Whether the answers for camera `now` are there: at rest they need not be asked again.
    pub fn knows(&self, now: &Look) -> bool {
        self.known.as_ref().is_some_and(|(look, _)| look == now)
    }

    /// This frame asks about `boxes` (each with its triangles), the largest when they are too many.
    pub fn ask(&mut self, mut boxes: Vec<(u32, u32)>, look: Look) {
        boxes.retain(|b| b.1 >= LEAST && b.0 < self.count);
        if boxes.is_empty() || self.boxes.is_none() {
            return;
        }
        if boxes.len() > MOST {
            boxes.select_nth_unstable_by_key(MOST, |b| std::cmp::Reverse(b.1));
            boxes.truncate(MOST);
        }
        let Some(k) = self.slots.iter().position(|s| s.state == State::Free) else { return };
        self.frame += 1;
        let slot = &mut self.slots[k];
        slot.boxes.clear();
        slot.boxes.extend(boxes.iter().map(|b| b.0));
        slot.boxes.sort_unstable();
        (slot.look, slot.turn, slot.frame, slot.state) = (Some(look), self.turn, self.frame, State::Asked);
        self.asking = Some(k);
    }

    pub fn asks(&self) -> bool {
        self.asking.is_some()
    }

    /// How many questions this frame asks.
    pub fn questions(&self) -> usize {
        self.asking.map_or(0, |k| self.slots[k].boxes.len())
    }

    /// Draws the boxes asked about against the depth of the opaque surfaces, leaving no trace.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, group: &wgpu::BindGroup) {
        let (Some(k), Some(boxes)) = (self.asking, &self.boxes) else { return };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_vertex_buffer(0, boxes.slice(..));
        for (q, &b) in self.slots[k].boxes.iter().enumerate() {
            pass.begin_occlusion_query(q as u32);
            pass.draw(0..36, b..b + 1);
            pass.end_occlusion_query();
        }
    }

    /// Sends the answers on their way back, after the pass.
    pub fn send(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(slot) = self.asking.map(|k| &self.slots[k]) else { return };
        let n = slot.boxes.len();
        encoder.resolve_query_set(&self.queries, 0..n as u32, &self.answers, 0);
        encoder.copy_buffer_to_buffer(&self.answers, 0, &slot.buffer, 0, (n * 8) as u64);
        slot.drawn.store(true, Ordering::Relaxed);
    }
}

/// Whether the box lies in front of the camera as a whole: only then its sides on screen tell
/// whether it shows. One the camera is in, or beside, always counts as seen.
pub(super) fn before(clip: &Mat4, low: Vec3, high: Vec3, margin: f32) -> bool {
    let (low, high) = (low - margin, high + margin);
    (0..8).all(|k| {
        let corner = Vec3::new(if k & 1 == 0 { low.x } else { high.x }, if k & 2 == 0 { low.y } else { high.y }, if k & 4 == 0 { low.z } else { high.z });
        let c = *clip * corner.extend(1.0);
        c.w > 1e-4 && c.z > 0.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(eye: Vec3, target: Vec3) -> Look {
        Look { clip: Mat4::perspective_rh(1.0, 1.5, 0.1, 1000.0) * Mat4::look_at_rh(eye, target, Vec3::Z), eye, size: 60.0 }
    }

    #[test]
    fn an_answer_holds_for_a_view_that_turns_on_and_not_for_one_that_jumps() {
        let first = look(Vec3::new(50.0, 0.0, 10.0), Vec3::ZERO);
        let turned = look(Vec3::new(49.6, 6.0, 10.0), Vec3::ZERO);
        assert!(first.near(&turned));
        assert!(!first.near(&look(Vec3::new(-50.0, 0.0, 10.0), Vec3::ZERO)), "the other side of the building");
        assert!(!first.near(&look(Vec3::new(30.0, 0.0, 6.0), Vec3::ZERO)), "much closer by");
    }

    #[test]
    fn a_box_the_camera_is_in_always_counts_as_seen() {
        let view = look(Vec3::new(50.0, 0.0, 10.0), Vec3::ZERO);
        assert!(before(&view.clip, Vec3::splat(-5.0), Vec3::splat(5.0), 0.1));
        assert!(!before(&view.clip, Vec3::splat(-60.0), Vec3::splat(60.0), 0.1));
        assert!(!before(&view.clip, Vec3::new(55.0, -1.0, 9.0), Vec3::new(60.0, 1.0, 11.0), 0.1), "behind the camera");
    }
}
