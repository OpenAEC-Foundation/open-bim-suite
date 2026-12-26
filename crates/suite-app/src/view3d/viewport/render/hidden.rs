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
//!
//! A question costs a draw call and time of the processor, so a moving view asks what it needs to
//! know soon: all that is hidden, as that may come into sight, some parts beside each other with one
//! question; and of what shows a part each frame. What shows without being asked about is drawn.

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The most boxes one frame asks about (what a query set holds at most).
const MOST: usize = 4096;
/// Drawing a chunk of fewer triangles costs no more than asking about it.
const LEAST: u32 = 96;
/// Frames whose answers are under way at the same time.
const SLOTS: usize = 3;
/// Hidden boxes a moving view asks about with one question.
const TOGETHER: usize = 8;
/// A moving view asks about a box that shows once in so many frames.
const TURNS: u64 = 4;
/// So few boxes that show are asked about in every frame.
const FEW: usize = 64;

/// A box a frame can ask about: its number, its triangles, and whether the frame leaves it out.
#[derive(Clone, Copy)]
pub(super) struct Asked {
    pub number: u32,
    pub triangles: u32,
    pub behind: bool,
}

/// The questions a frame asks about `boxes`, in the order of their numbers: from which to which
/// box each question goes, and the numbers of those it does not ask about. A `whole` frame asks
/// about each by itself. `soon`: the boxes to ask about whether it is their turn or not.
fn questions(boxes: &[Asked], soon: &mut [bool], frame: u64, whole: bool) -> (Vec<(usize, usize)>, Vec<u32>) {
    if whole {
        return ((0..boxes.len()).map(|k| (k, k + 1)).collect(), Vec::new());
    }
    let every = boxes.iter().filter(|b| !b.behind).count() <= FEW;
    let (mut asked, mut left): (Vec<(usize, usize)>, _) = (Vec::with_capacity(boxes.len() / 2), Vec::new());
    let mut turn = frame;
    for (k, b) in boxes.iter().enumerate() {
        if b.behind {
            // with the hidden ones before it, when they are near each other in the layer
            match asked.last_mut().filter(|(from, to)| *to == k && k - from < TOGETHER && boxes[k - 1].behind && b.number - boxes[k - 1].number <= TOGETHER as u32) {
                Some((_, to)) => *to = k + 1,
                None => asked.push((k, k + 1)),
            }
            continue;
        }
        turn += 1;
        if std::mem::take(&mut soon[b.number as usize]) || every || turn % TURNS == 0 {
            asked.push((k, k + 1));
        } else {
            left.push(b.number);
        }
    }
    (asked, left)
}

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
    /// The boxes asked about, one question after another, and where each question ends in them.
    boxes: Vec<u32>,
    ends: Vec<u32>,
    /// What the frame drew without asking about it.
    left: Vec<u32>,
    look: Option<Look>,
    /// It asked about everything in view.
    whole: bool,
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
    known: Option<Known>,
    /// Per box, whether it is asked about at the next chance: a question about several found that
    /// one of them shows.
    soon: Vec<bool>,
    /// The camera of the last frame that asked.
    asked_with: Option<Look>,
}

/// Per box, whether it showed nowhere, and the camera that was asked with. `whole`: everything in
/// view was asked about, so that it holds for a view at rest too.
struct Known {
    look: Look,
    whole: bool,
    hidden: Vec<bool>,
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
                ends: Vec::new(),
                left: Vec::new(),
                look: None,
                whole: false,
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
            soon: Vec::new(),
            asked_with: None,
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
        self.asked_with = None;
        self.soon.clear();
        self.soon.resize(self.count as usize, false);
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
            slot.buffer.slice(..(slot.ends.len() * 8) as u64).map_async(wgpu::MapMode::Read, move |r| ready.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release));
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
                    let part = slot.buffer.slice(..(slot.ends.len() * 8) as u64);
                    // of several that came back at once, the last one asked
                    if let Some(look) = slot.look.filter(|_| slot.turn == self.turn && slot.frame > newest) {
                        newest = slot.frame;
                        let samples: Vec<u64> = bytemuck::pod_collect_to_vec(&part.get_mapped_range());
                        let mut hidden = vec![false; self.count as usize];
                        // a frame in which nothing shows was not counted at all
                        if samples.iter().any(|n| *n > 0) {
                            // what it did not ask about stays as it was known
                            if let Some(known) = self.known.as_ref().filter(|k| k.look.near(&look)) {
                                slot.left.iter().for_each(|&b| hidden[b as usize] = known.hidden[b as usize]);
                            }
                            let mut from = 0;
                            for (&end, n) in slot.ends.iter().zip(&samples) {
                                let boxes = &slot.boxes[from..end as usize];
                                from = end as usize;
                                let of = if *n == 0 { &mut hidden } else { &mut self.soon };
                                if *n == 0 || boxes.len() > 1 {
                                    boxes.iter().for_each(|&b| of[b as usize] = true);
                                }
                            }
                        }
                        self.known = Some(Known { look, whole: slot.whole, hidden });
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
            Some(Known { look, whole, hidden }) if (*whole && look == now) || (moving && look.near(now)) => hidden,
            _ => &[],
        }
    }

    /// Whether all answers for camera `now` are there: they need not be asked again.
    pub fn knows(&self, now: &Look) -> bool {
        self.known.as_ref().is_some_and(|k| k.whole && k.look == *now)
    }

    /// This frame asks about `boxes`, about the largest when they are too many. A view that moves
    /// on asks about a part of them; one that rests, or pauses where it was, about all.
    pub fn ask(&mut self, mut boxes: Vec<Asked>, look: Look, moving: bool) {
        let paused = self.asked_with.replace(look) == Some(look);
        boxes.retain(|b| b.triangles >= LEAST && b.number < self.count);
        if boxes.is_empty() || self.boxes.is_none() {
            return;
        }
        let Some(k) = self.slots.iter().position(|s| s.state == State::Free) else { return };
        self.frame += 1;
        let slot = &mut self.slots[k];
        slot.whole = !moving || paused;
        boxes.sort_unstable_by_key(|b| b.number);
        let (mut asked, left) = questions(&boxes, &mut self.soon, self.frame, slot.whole);
        if asked.len() > MOST {
            asked.select_nth_unstable_by_key(MOST, |&(from, to)| std::cmp::Reverse(boxes[from..to].iter().map(|b| b.triangles).sum::<u32>()));
            asked.truncate(MOST);
            asked.sort_unstable();
        }
        slot.left = left;
        slot.boxes.clear();
        slot.ends.clear();
        for (from, to) in asked {
            slot.boxes.extend(boxes[from..to].iter().map(|b| b.number));
            slot.ends.push(slot.boxes.len() as u32);
        }
        (slot.look, slot.turn, slot.frame, slot.state) = (Some(look), self.turn, self.frame, State::Asked);
        self.asking = Some(k);
    }

    pub fn asks(&self) -> bool {
        self.asking.is_some()
    }

    /// How many questions this frame asks.
    pub fn questions(&self) -> usize {
        self.asking.map_or(0, |k| self.slots[k].ends.len())
    }

    /// Draws the boxes asked about against the depth of the opaque surfaces, leaving no trace.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, group: &wgpu::BindGroup) {
        let (Some(k), Some(boxes)) = (self.asking, &self.boxes) else { return };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_vertex_buffer(0, boxes.slice(..));
        let slot = &self.slots[k];
        let mut from = 0;
        for (q, &end) in slot.ends.iter().enumerate() {
            pass.begin_occlusion_query(q as u32);
            // boxes that follow each other with one draw call
            for run in slot.boxes[from..end as usize].chunk_by(|a, b| a + 1 == *b) {
                pass.draw(0..36, run[0]..run[0] + run.len() as u32);
            }
            pass.end_occlusion_query();
            from = end as usize;
        }
    }

    /// Sends the answers on their way back, after the pass.
    pub fn send(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(slot) = self.asking.map(|k| &self.slots[k]) else { return };
        let n = slot.ends.len();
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
    fn a_moving_view_asks_about_all_that_is_hidden_and_about_what_shows_in_turns() {
        // two hundred boxes in a row, of every ten the first two showing
        let boxes: Vec<Asked> = (0..200).map(|k| Asked { number: k, triangles: 500, behind: k % 10 > 1 }).collect();
        let mut soon = vec![false; 200];
        let (asked, left) = questions(&boxes, &mut soon, 1, true);
        assert_eq!((asked.len(), left.len()), (200, 0), "at rest each by itself");
        // (few show: all of those are asked about)
        assert_eq!(questions(&boxes[..100], &mut soon, 1, false).0.len(), 30);
        let more: Vec<Asked> = boxes.iter().map(|b| Asked { behind: b.number % 10 > 4, ..*b }).collect();
        let mut seen = vec![0; 200];
        for frame in 10..10 + TURNS {
            let (asked, left) = questions(&more, &mut soon, frame, false);
            assert_eq!(asked.len(), 20 + 100 / TURNS as usize);
            assert_eq!(asked.iter().map(|(from, to)| to - from).sum::<usize>() + left.len(), 200, "each is asked about or known to be left");
            assert!(left.iter().all(|b| !more[*b as usize].behind));
            for &(from, to) in &asked {
                assert!(to - from == 1 || more[from..to].iter().all(|b| b.behind), "only hidden ones share a question");
                more[from..to].iter().for_each(|b| seen[b.number as usize] += 1);
            }
        }
        assert!(more.iter().all(|b| seen[b.number as usize] == if b.behind { TURNS } else { 1 }), "{seen:?}");
        // one that a question about several found to show is asked about at once, not in its turn
        let frame = (10..).find(|f| !questions(&more, &mut soon, *f, false).0.contains(&(1, 2))).unwrap();
        soon[1] = true;
        assert!(questions(&more, &mut soon, frame, false).0.contains(&(1, 2)));
        assert!(!questions(&more, &mut soon, frame, false).0.contains(&(1, 2)));
    }

    #[test]
    fn a_box_the_camera_is_in_always_counts_as_seen() {
        let view = look(Vec3::new(50.0, 0.0, 10.0), Vec3::ZERO);
        assert!(before(&view.clip, Vec3::splat(-5.0), Vec3::splat(5.0), 0.1));
        assert!(!before(&view.clip, Vec3::splat(-60.0), Vec3::splat(60.0), 0.1));
        assert!(!before(&view.clip, Vec3::new(55.0, -1.0, 9.0), Vec3::new(60.0, 1.0, 11.0), 0.1), "behind the camera");
    }
}
