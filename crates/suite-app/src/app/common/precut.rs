//! The views of the drawings cut ahead, on worker threads: cutting a plan, section or elevation
//! through a large model takes seconds, and a drawing holds several. Once the drawings of a file
//! are read, every view placed on one is cut in the background, those of the drawing being opened
//! first; a drawing then shows its views as they come in, and one opened later has them already.

use crate::app::{App, Message};
use crate::document::PlanKind;
use crate::drawing::{ceiling_at, cut_along, face_hatches, isometric_at, plan_at, seen_lines, structural_at, Cut, Ink, Shown};
use crate::explode::ExplodeIndex;
use crate::model::Model;
use iced::Task;
use std::sync::Arc;

/// What a view cuts through.
#[derive(Debug, Clone, PartialEq)]
pub enum CutKind {
    Section(crate::document::CutPlane),
    /// Nothing: the model from a corner, as this isometric view sees it.
    Isometric(Box<crate::document::SectionView>),
    Plan { kind: PlanKind, low: f64, high: f64 },
}

/// All a cut of a view needs, taken from the app so that it can be made on another thread.
pub struct CutJob {
    pub model: Arc<Model>,
    pub layers: Vec<bool>,
    /// The units (see [`ExplodeIndex`]) the view leaves out, and those it draws in halftone.
    pub units: Vec<bool>,
    pub halftone: Vec<bool>,
    /// The units of floors laid of parts, for a structural plan (see [`Shown::floors`]).
    pub laid: Vec<bool>,
    pub index: Option<Arc<ExplodeIndex>>,
    pub kind: CutKind,
    pub axes: Vec<[glam::DVec3; 2]>,
    /// The axes of what the view draws as one line, each in the pen of its look.
    pub members: Vec<([glam::DVec3; 2], Ink)>,
    /// The layers of what a plan draws as it stands, and not by a symbol.
    pub as_built: Vec<bool>,
    pub scale: f64,
    /// The standard whose pattern by its kind a material has that the library says no more of.
    pub standard: bim_library::DrawingStandard,
    /// Whether a structural plan draws the joints of a floor of planks.
    pub joints: bool,
    /// One colour for all it cuts, and whether the bars cut across are filled (the view's style).
    pub solid: Option<[u8; 3]>,
    pub dots: bool,
    /// What is hatched alike reads as one piece, joined in the model or not (cast in one).
    pub one_piece: bool,
    /// How much it shows of an element whose own look says nothing of that.
    pub whole: crate::hatching::Whole,
    /// How the view draws its elements otherwise than their materials say (its filters).
    pub looks: Option<Arc<std::collections::HashMap<u64, crate::hatching::Look>>>,
    /// The signs of the reinforcement a section cuts (see `App::rebar_signs`), in the cut's
    /// own coordinates: drawn with its cut lines.
    pub signs: crate::drawing::Signs,
    /// What an element's own drawing shows of its bars (see `App::element_bars`): thin lines, as
    /// what is seen beyond the cut.
    pub bars: crate::app::drawings::element_drawing::ElementBars,
    /// What a plan shows over its cut as well, up to what height: the layers of the services, on a
    /// plan of them.
    pub overhead: Option<(Vec<bool>, f64)>,
    /// The objects a section draws by a 2D component of their type.
    pub faced: Vec<crate::app::drawings::faces::Faced>,
}

impl CutJob {
    // A crop, title and annotations are applied after cutting. Compare the resolved
    // inputs within one sheet request only, where model and index are shared.
    fn same_cut(&self, other: &Self) -> bool {
        self.kind == other.kind && self.scale == other.scale && self.standard == other.standard && self.joints == other.joints && self.solid == other.solid && self.whole == other.whole && self.dots == other.dots && self.one_piece == other.one_piece
            && Arc::ptr_eq(&self.model, &other.model)
            && self.layers == other.layers && self.units == other.units
            && self.halftone == other.halftone && self.laid == other.laid && self.axes == other.axes && self.members == other.members && self.as_built == other.as_built
            && self.signs == other.signs && self.bars == other.bars && self.overhead == other.overhead && self.faced == other.faced && match (&self.looks, &other.looks) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
                _ => false,
            }
    }

    /// The cut, with its cut faces hatched.
    pub fn run(self) -> Cut {
        let mut cut = self.cut();
        cut.stamp = crate::drawing::Stamp::new();
        cut
    }

    fn cut(self) -> Cut {
        // a core smaller than this on paper (metres) is not drawn at a small scale
        const CORE: f64 = 0.0035;
        let CutJob { axes, members, as_built, model, layers, units, halftone, laid, index, kind, scale, standard, joints, solid, dots, one_piece, whole, looks, signs, bars, overhead, faced } = self;
        let mut steps = crate::frame_log::steps("a cut");
        let isometric = matches!(kind, CutKind::Isometric(_));
        // the pens the view's filters give the lines of elements: the inks, and per unit which
        let (inks, unit_ink) = inks(looks.as_deref(), index.as_deref());
        let inked = |l: usize, v: u32| index.as_ref().and_then(|ix| unit_ink.get(ix.unit(l, v)).copied().flatten());
        // a plan passes over what lies on the other storeys
        let near = match (&kind, &index) {
            (&CutKind::Plan { low, high, .. }, Some(ix)) => Some(crate::drawing::between(&model, |id| ix.unit_bounds(ix.element_unit(id)? as u32), low as f32, high as f32)),
            _ => None,
        };
        let near_over = match (&kind, &index, &overhead) {
            (&CutKind::Plan { high, .. }, Some(ix), &Some((_, top))) => Some(crate::drawing::between(&model, |id| ix.unit_bounds(ix.element_unit(id)? as u32), high as f32, top as f32)),
            _ => None,
        };
        let floors = index.clone().filter(|_| laid.contains(&true));
        let floors = floors.as_ref().map(|ix| |l: usize, v: u32| laid.get(ix.unit(l, v)).copied().unwrap_or(false));
        // the objects drawn by a component: their edges are left out, what they cover stays covered
        let by_component = index.clone().filter(|_| !faced.is_empty()).map(|ix| {
            let mut marked = vec![false; ix.len()];
            for unit in faced.iter().filter_map(|f| ix.element_unit(f.id)) {
                marked[unit] = true;
            }
            (ix, marked)
        });
        let bare = by_component.as_ref().map(|(ix, marked)| |l: usize, v: u32| marked.get(ix.unit(l, v)).copied().unwrap_or(false));
        let index = index.clone().filter(|_| units.iter().chain(&halftone).any(|u| *u));
        // reinforcing bars are left out as solids: a section draws signs for those it cuts, and a
        // reinforcement drawing has its own
        // and a floor plan draws a door's leaf open and a window's pane as a line (see
        // `tag_plans`): it does not cut them where they stand closed
        let plan = matches!(kind, CutKind::Plan { .. });
        let hidden = |l: usize, v: u32| model.project.bar_at(l, v) || (plan && as_built.get(l) != Some(&true) && model.project.symbol_at(l, v)) || index.as_ref().is_some_and(|ix| units.get(ix.unit(l, v)).copied().unwrap_or(false));
        let faint = |l: usize, v: u32| index.as_ref().is_some_and(|ix| halftone.get(ix.unit(l, v)).copied().unwrap_or(false));
        // the pieces joined elements of one material make: the seams within one are not drawn
        steps.done("storeys");
        let pieces = if one_piece { crate::hatching::pieces_alike(&model, standard) } else { crate::hatching::pieces(&model, standard) };
        steps.done("pieces");
        let shown = Shown { layers: &layers, hidden: &hidden, faint: halftone.iter().any(|h| *h).then_some(&faint as &(dyn Fn(usize, u32) -> bool + Sync)), pieces: (!pieces.is_empty()).then_some(&pieces), inks: (!inks.is_empty()).then_some((&inked as &(dyn Fn(usize, u32) -> Option<usize> + Sync), inks.as_slice())), near: near.as_deref(), floors: floors.as_ref().map(|f| f as &(dyn Fn(usize, u32) -> bool + Sync)), joints, bare: bare.as_ref().map(|b| b as &(dyn Fn(usize, u32) -> bool + Sync)) };
        // an opening is seen by the edges of its wall, not by the sides it is shown with in 3D
        let layers: Vec<bool> = layers.iter().zip(&model.layers).map(|(on, l)| *on && !l.name.starts_with("IfcOpeningElement")).collect();
        let shown = Shown { layers: &layers, ..shown };
        let made = |shown: Shown| match &kind {
            &CutKind::Section(plane) => cut_along(&model, shown, plane),
            CutKind::Isometric(view) => isometric_at(&model, shown, view),
            &CutKind::Plan { kind, low, high } if kind.looks_up() => ceiling_at(&model, shown, low as f32, high as f32),
            // a structural plan looks through the floor: what lies under it is drawn dashed
            &CutKind::Plan { kind: PlanKind::Structural, low, high } => structural_at(&model, shown, low as f32, high as f32),
            &CutKind::Plan { low, high, .. } => plan_at(&model, shown, low as f32, high as f32),
        };
        let mut cut = made(shown);
        if let CutKind::Isometric(view) = &kind {
            cut.shade = crate::drawing::shade::image(&model, shown, view, scale);
        }
        // what a plan passes over would have given nothing
        if near.is_some() && crate::testing::compares() {
            assert!(cut == made(Shown { near: None, ..shown }), "a plan without the other storeys is not the plan of all");
        }
        if let (&CutKind::Plan { high, .. }, Some((layers, top))) = (&kind, &overhead) {
            let over = ceiling_at(&model, Shown { layers, near: near_over.as_deref(), ..shown }, high as f32, *top as f32);
            cut.below.extend(over.below);
            cut.faint_below.extend(over.faint_below);
            cut.inked.extend(over.inked.into_iter().filter(|i| !i.cut));
        }
        steps.done("lines");
        // and what the objects are drawn by in place of their edges, in the pen of each
        if let (&CutKind::Section(plane), Some((ix, _))) = (&kind, &by_component) {
            let mut pens: Vec<((bool, Ink), Vec<[[f32; 3]; 2]>)> = Vec::new();
            for object in faced {
                let Some(unit) = ix.element_unit(object.id).filter(|u| !units.get(*u).copied().unwrap_or(false)) else { continue };
                let pen = (halftone.get(unit).copied().unwrap_or(false), unit_ink.get(unit).copied().flatten().map_or(Ink::default(), |k| inks[k].1));
                match pens.iter_mut().find(|(of, _)| *of == pen) {
                    Some((_, lines)) => lines.extend(object.lines),
                    None => pens.push((pen, object.lines)),
                }
            }
            for ((is_faint, ink), lines) in pens {
                let lines = seen_lines(&model, shown, plane, &lines);
                match (is_faint, ink.is_empty()) {
                    (true, _) => cut.faint_below.extend(lines),
                    (false, true) => cut.below.extend(lines),
                    (false, false) => cut.inked.push(crate::drawing::Inked { ink, cut: false, lines }),
                }
            }
        }
        // drawn small, the cores of a slab would run into one black: its thickness alone
        if matches!(kind, CutKind::Section(_)) && scale > crate::app::layers::BARS_TO {
            cut.fill_voids(|f| model.layers.get(f.layer).is_some_and(|l| l.name.rsplit(" / ").next().unwrap_or_default().starts_with("IfcSlab")), (CORE * scale) as f32);
        }
        // the cut faces in the hatch of what they are made of, or of what the view's filters say
        crate::hatching::hatch_as(&mut cut, &model, standard, scale, looks.as_deref(), whole);
        // and the faces a section sees beyond the cut in theirs (what is cast in one is drawn for
        // its bars, not for its faces)
        if let (&CutKind::Section(plane), false) = (&kind, one_piece) {
            cut.inked.extend(face_hatches(&model, shown, plane, scale));
        }
        if one_piece { cut.join_alike(); }
        if let Some(color) = solid { cut.plain_faces(color); }
        // (outlines alone: no line between what touches)
        if whole == crate::hatching::Whole::Plain { cut.join_alike(); }
        cut.dots = dots;
        steps.done("hatches");
        // (an isometric view cuts nothing: its bars are thin lines, as the edges it sees)
        if isometric {
            cut.below.extend(signs.lines);
        } else if signs.thick.len() == signs.lines.len() {
            // a bar no thicker than it is, or bars side by side would run into one
            for (line, thick) in signs.lines.into_iter().zip(signs.thick) {
                let ink = crate::drawing::Ink { color: None, width: Some((thick * 1000.0 / scale as f32).clamp(0.13, 0.35)) };
                match cut.inked.iter_mut().find(|i| i.cut && i.ink == ink) {
                    Some(same) => same.lines.push(line),
                    None => cut.inked.push(crate::drawing::Inked { ink, cut: true, lines: vec![line] }),
                }
            }
        } else {
            cut.segments.extend(signs.lines);
        }
        cut.rounds = signs.rounds;
        cut.below.extend(bars.plain);
        cut.faint_below.extend(bars.faint);
        cut.inked.extend(bars.inked);
        for axis in axes {
            if let Some(line) = kind.project_axis(axis) {
                cut.below.push(line);
            }
        }
        for (axis, ink) in members {
            let Some(line) = kind.project_axis(axis) else { continue };
            match cut.inked.iter_mut().find(|i| i.cut && i.ink == ink) {
                Some(same) => same.lines.push(line),
                None => cut.inked.push(crate::drawing::Inked { ink, cut: true, lines: vec![line] }),
            }
        }
        cut.extent = crate::drawing::extent(crate::drawing::drawn(&cut));
        cut
    }
}

impl CutKind {
    /// Where the view shows the part of a line within its depth; `None` for one it sees end on.
    pub(crate) fn project_axis(&self, axis: [glam::DVec3; 2]) -> Option<crate::drawing::Segment> {
        use glam::{DVec2, DVec3};
        let (points, low, high) = match *self {
            Self::Isometric(ref view) => {
                let [a, b] = axis.map(|p| view.seen(p.to_array()).map(|v| v as f32));
                return ((a[0] - b[0]).hypot(a[1] - b[1]) > 1e-4).then_some([a, b]);
            }
            Self::Plan { low, high, .. } => (axis, low, high),
            Self::Section(plane) => {
                (DVec2::from_array(plane.to) - DVec2::from_array(plane.from)).try_normalize()?;
                (axis.map(|q| DVec3::from(plane.seen(q.to_array()))), 0.0, plane.depth)
            }
        };
        let [a, b] = points;
        let v = b - a;
        let (start, end) = if v.z.abs() < 1e-12 {
            if a.z < low || a.z > high { return None; }
            (0.0, 1.0)
        } else {
            let (p, q) = ((low - a.z) / v.z, (high - a.z) / v.z);
            (p.min(q).max(0.0), p.max(q).min(1.0))
        };
        let projected = [start, end].map(|t| (a + t * v).truncate().as_vec2().to_array());
        (start <= end && projected[0] != projected[1]).then_some(projected)
    }
}

/// The inks (cut lines, lines beyond the cut) the looks of a view give its elements' lines, and
/// per unit of `index` which of them it takes.
fn inks(looks: Option<&std::collections::HashMap<u64, crate::hatching::Look>>, index: Option<&ExplodeIndex>) -> (Vec<(Ink, Ink)>, Vec<Option<usize>>) {
    let (Some(looks), Some(index)) = (looks, index) else { return Default::default() };
    if looks.values().all(|l| l.cut_line.is_empty() && l.seen_line.is_empty()) {
        return Default::default();
    }
    let mut inks: Vec<(Ink, Ink)> = Vec::new();
    let of_unit = (0..index.len())
        .map(|unit| {
            let Some(crate::explode::UnitOwner::Element(id)) = index.owner(unit) else { return None };
            let look = looks.get(&id).filter(|l| !l.cut_line.is_empty() || !l.seen_line.is_empty())?;
            let pair = (look.cut_line, look.seen_line);
            Some(inks.iter().position(|p| *p == pair).unwrap_or_else(|| {
                inks.push(pair);
                inks.len() - 1
            }))
        })
        .collect();
    (inks, of_unit)
}

/// How many views are cut at a time: half the cores, so the window stays quick.
fn workers() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8)
}

impl App {
    /// Resolve a sheet once per distinct cut. Keep the parallel working set small
    /// because each projection builds a temporary index over the geometry.
    pub(in crate::app) fn cut_sheet_views(&mut self, paths: Vec<String>) {
        let mut jobs: Vec<(CutJob, Vec<String>)> = Vec::new();
        for path in paths {
            if self.cuts.contains_key(&path) { continue; }
            let Some(job) = self.cut_job(&path) else { continue };
            if let Some((_, group)) = jobs.iter_mut().find(|(other, _)| job.same_cut(other)) {
                group.push(path);
            } else {
                jobs.push((job, vec![path]));
            }
        }
        let limit = if cfg!(target_arch = "wasm32") { 1 } else { workers().min(4) };
        while !jobs.is_empty() {
            let count = jobs.len().min(limit);
            let mut batch = jobs.drain(..count);
            let (job, paths) = batch.next().unwrap();
            let mut keep = |paths: Vec<String>, cut: Cut| {
                let cut = Arc::new(cut);
                for path in paths { self.cuts.insert(path, cut.clone()); }
            };
            if count == 1 {
                keep(paths, job.run());
                continue;
            }
            std::thread::scope(|scope| {
                let pending: Vec<_> = batch.map(|(job, paths)| (paths, scope.spawn(move || job.run()))).collect();
                keep(paths, job.run());
                for (paths, task) in pending {
                    keep(paths, task.join().unwrap());
                }
            });
        }
    }

    /// Queues the views of every drawing of the file to be cut ahead, in the order of the
    /// drawings, and starts cutting.
    pub(in crate::app) fn cut_ahead(&mut self) -> Task<Message> {
        if !self.background_cuts {
            return Task::none();
        }
        let views: Vec<String> = self.sheets().iter().flat_map(|s| s.viewports.iter().filter_map(|v| v.drawing.clone())).collect();
        for view in views {
            if !self.cuts.contains_key(&view) && !self.cut_queue.contains(&view) {
                self.cut_queue.push_back(view);
            }
        }
        self.cut_next()
    }

    /// Puts `views` at the front of the queue (those of the drawing being opened) and goes on
    /// cutting.
    pub(in crate::app) fn cut_first(&mut self, views: Vec<String>) -> Task<Message> {
        for view in views.into_iter().rev() {
            self.cut_queue.retain(|queued| *queued != view);
            if !self.cuts.contains_key(&view) && !self.cutting.contains(&view) {
                self.cut_queue.push_front(view);
            }
        }
        self.cut_next()
    }

    /// Starts cutting the next views of the queue, as many as there are workers free.
    pub(in crate::app) fn cut_next(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        while self.cutting.len() < workers() {
            let Some(view) = self.cut_queue.pop_front() else { break };
            if self.cuts.contains_key(&view) || self.cutting.contains(&view) {
                continue;
            }
            let Some(job) = self.cut_job(&view) else { continue };
            self.cutting.insert(view.clone());
            let epoch = self.cut_epoch;
            tasks.push(Task::perform(
                async move {
                    let (tx, rx) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        // behind the window: it stays quick while the views are cut
                        crate::units::work_in_background();
                        let _ = tx.send(job.run());
                    });
                    rx.await.ok().map(Arc::new)
                },
                move |cut| Message::CutAhead(epoch, view.clone(), cut),
            ));
        }
        Task::batch(tasks)
    }

    /// Takes a view cut ahead: kept when nothing changed what views show since it was started.
    pub fn take_cut(&mut self, epoch: u64, view: String, cut: Option<Arc<Cut>>) -> Task<Message> {
        self.cutting.remove(&view);
        let changed = self.cut_stale.remove(&view);
        match cut {
            Some(cut) if epoch == self.cut_epoch && !changed => {
                self.cuts.entry(view.clone()).or_insert(cut);
                self.refresh_colour_scheme(&view);
            }
            // cut for what the views showed before: cut again
            Some(_) => self.cut_queue.push_back(view),
            None => {}
        }
        self.cut_next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_crops_share_geometry_but_keep_their_own_visibility_and_scale() {
        let mut app = App::default();
        use crate::model::Layer;
        let positions = vec![0.,0.,0., 8.,0.,0., 8.,5.,0., 0.,5.,0., 0.,0.,3., 8.,0.,3., 8.,5.,3., 0.,5.,3.];
        let indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let walls = Layer { name: "Walls".into(), positions, indices, elements: vec![(10, 0, 24)], ..Layer::default() };
        let positions = vec![3.,2.,0., 5.,2.,0., 5.,3.,0., 3.,3.,0., 3.,2.,2., 5.,2.,2., 5.,3.,2., 3.,3.,2.];
        let indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let cupboard = Layer { name: "Furniture".into(), positions, indices, elements: vec![(20, 0, 24)], ..Layer::default() };
        let mut model=crate::model::Model::new("room.ifc".into(),"IFC",vec![walls,cupboard]);
        model.project.levels=vec![("00".into(),0.), ("01".into(),3.)];
        // A cut only needs the model and its levels. Opening a document would
        // also initialise product overlays outside this crate.
        app.visible = vec![true; model.layers.len()];
        app.document.recognise(&model);
        app.model = Some(Arc::new(model));
        let level = app.document.levels()[0].path.clone();
        let paths: Vec<_> = (0..5).map(|_| app.document.add_plan(&level).unwrap()).collect();
        app.document.set_crop(&paths[1], Some(([1., 1.], [2., 2.])));
        app.document.set_view_layers(&paths[2], [("Furniture".into(), false)].into());
        app.document.set_view_scale(&paths[3], 5.);
        app.document.set_cut(&paths[4], 2.4);
        app.cut_sheet_views(paths.clone());
        assert!(Arc::ptr_eq(&app.cuts[&paths[0]], &app.cuts[&paths[1]]));
        for path in &paths[2..] {
            assert!(!Arc::ptr_eq(&app.cuts[&paths[0]], &app.cuts[path]));
        }
        let original = app.cuts[&paths[0]].clone();
        app.document.set_cut(&paths[1], 2.8);
        app.cut_again(&paths[1]);
        assert!(Arc::ptr_eq(&app.cuts[&paths[0]], &original));
        assert!(!Arc::ptr_eq(&app.cuts[&paths[1]], &original));
    }

    /// A view cut ahead is kept; one that was started before what views show changed is cut again.
    #[test]
    fn a_cut_started_before_a_change_is_not_kept() {
        let mut app = App::default();
        app.cutting.insert("plan".into());
        let _ = app.take_cut(0, "plan".into(), Some(Arc::new(Cut::default())));
        assert!(app.cuts.contains_key("plan") && app.cutting.is_empty());
        app.cuts.clear();
        app.cut_epoch += 1;
        let _ = app.take_cut(0, "plan".into(), Some(Arc::new(Cut::default())));
        assert!(!app.cuts.contains_key("plan"));
    }

    #[test]
    fn a_change_to_one_view_leaves_what_is_being_cut_of_the_others() {
        let mut app = App::default();
        app.cutting.extend(["plan".to_string(), "section".to_string()]);
        app.cut_again("plan");
        app.cut_again("elsewhere");
        for view in ["plan", "section"] {
            let _ = app.take_cut(app.cut_epoch, view.into(), Some(Arc::new(Cut::default())));
        }
        assert!(app.cuts.contains_key("section") && !app.cuts.contains_key("plan"));
        // cut once more, as it is now, it stands
        app.cutting.insert("plan".into());
        let _ = app.take_cut(app.cut_epoch, "plan".into(), Some(Arc::new(Cut::default())));
        assert!(app.cuts.contains_key("plan"));
    }
}

#[cfg(test)]
mod bar_projection_tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn a_reinforcing_axis_is_clipped_to_each_view_range() {
        let plan = CutKind::Plan { kind: PlanKind::Structural, low: -1.0, high: 1.0 };
        let axis = [DVec3::new(-2.0, 0.0, -2.0), DVec3::new(2.0, 0.0, 2.0)];
        assert_eq!(plan.project_axis(axis), Some([[-1.0, 0.0], [1.0, 0.0]]));
        let section = CutKind::Section(crate::document::CutPlane { from: [0.0, 0.0], to: [5.0, 0.0], depth: 1.0, level: None });
        let axis = [DVec3::new(-2.0, -2.0, -2.0), DVec3::new(2.0, 2.0, 2.0)];
        assert_eq!(section.project_axis(axis), Some([[0.0, 0.0], [1.0, 1.0]]));
        assert!(section.project_axis([DVec3::new(0.0, 2.0, -5.0), DVec3::new(3.0, 3.0, 0.0)]).is_none());
    }
}
