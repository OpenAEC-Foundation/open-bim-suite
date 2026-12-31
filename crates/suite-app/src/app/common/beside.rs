//! Two views of the project beside each other (WT): the one worked in, and another that shows what
//! it is of and is worked in after a click on it. Both are of the same model, so an element
//! selected or moved in the one is so in the other.
//!
//! The app has one view at work, with its camera, its section and what it leaves out. Of the view
//! beside it this keeps what it draws ([`Seen`]), gathered again after everything that can change it.

use crate::app::paper::PaperDrawing;
use crate::app::marks::ViewMarks;
use crate::app::{App, Message, Status};
use crate::section::SectionBox;
use crate::viewport::camera::Camera;
use crate::viewport::Navigate;
use openaec_ui::Language;
use std::sync::Arc;

/// A view that can stand in a half of the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Side {
    /// The 3D view (`None`), or a view of the document by its path.
    View(Option<String>),
    /// A sheet of the document.
    Sheet(String),
}

/// What the view beside the one worked in draws.
pub enum Seen {
    Scene(Box<SeenScene>),
    Sheet(Arc<PaperDrawing>),
}

pub struct SeenScene {
    pub camera: Camera,
    pub section: Option<SectionBox>,
    pub visible: Vec<bool>,
    pub units: Arc<Vec<[f32; 4]>>,
    pub looks: Arc<Vec<[f32; 4]>>,
    pub overlay: Arc<Vec<crate::views3d::Colored>>,
    pub faces: Arc<Vec<crate::structural::diagrams::Face>>,
    pub labels: Vec<(String, [f32; 3])>,
    pub caps: Arc<crate::caps::CutFaces>,
    /// The grid lines and levels over the model, and none where the view draws them as signs.
    pub datums: Vec<crate::annotations::Datum>,
    /// Which ends of the grid lines show their bubble; all where it says nothing.
    pub heads: Vec<[bool; 2]>,
    pub marks: Option<ViewMarks>,
    /// Drawn as on a sheet: the model lies wholly under it.
    pub on_paper: bool,
}

/// What a picture was gathered from, as far as that can change without a message that says so.
type Of = (usize, u64, usize, usize);

/// Which ends of the grid lines show their bubble, for a camera and what shows of a model (see
/// [`App::heads_key`]).
type Heads = (Option<(Camera, u64, (f32, f32), usize, usize)>, Vec<[bool; 2]>);

/// The view beside the one worked in.
pub struct Beside {
    pub side: Side,
    /// The view worked in is the right one.
    pub right: bool,
    pub seen: Option<Seen>,
    /// The view worked in when this was last looked at.
    with: Side,
    of: Option<Of>,
    /// The cut faces of the 3D view as it last had them, and what they were made from.
    caps: Option<(super::caps::CutFacesKey, Arc<crate::caps::CutFaces>)>,
    /// The bubbles of grid lines the 3D view shows, and what that was worked out for.
    heads: Heads,
    /// How far a sheet was zoomed and where it lay when it was left.
    sheet: Option<(String, f64, [f64; 2])>,
    /// The cameras that stepped back for the smaller halves: before that and after it.
    stepped: Vec<(Side, Camera, Camera)>,
}

/// Whether nothing the view beside shows follows from `message`: looking round in the view worked
/// in, the clock, and the pointer.
pub fn leaves_beside(message: &Message) -> bool {
    match message {
        Message::Navigate(n) => !matches!(n, Navigate::Pick { .. } | Navigate::Pivot { .. } | Navigate::Context { .. } | Navigate::Box { done: true, .. }),
        Message::NavigateSheet { .. } | Message::Tick | Message::Modifiers(_) | Message::WalkKey { .. } | Message::WalkStop | Message::Cube(_) => true,
        _ => false,
    }
}

/// `new`, or `old` where that says the same: the scene is then not drawn again.
fn same_or(old: Option<&Arc<Vec<[f32; 4]>>>, new: Arc<Vec<[f32; 4]>>) -> Arc<Vec<[f32; 4]>> {
    old.filter(|old| **old == new).cloned().unwrap_or(new)
}

/// A sheet beside the view worked in, as its own tab draws it.
pub fn sheet_canvas<'a>(drawing: Arc<PaperDrawing>, p: crate::theme::Palette) -> iced::Element<'a, Message> {
    crate::app::paper::paper_canvas(drawing, p)
}

impl App {
    /// The view worked in; `None` for a page that is none of the model (a schedule, a sheet as the
    /// file has it, the documents).
    pub fn side_now(&self) -> Option<Side> {
        if self.docs.shown || self.booklet.shown || self.ifc.shown || self.active_sheet.is_some() || self.active_draft.is_some() || self.active_schedule.is_some() {
            return None;
        }
        Some(match &self.active_doc_sheet {
            Some(sheet) => Side::Sheet(sheet.clone()),
            None => Side::View(self.active_plan.clone()),
        })
    }

    /// Whether `side` still has its tab.
    fn side_is_open(&self, side: &Side) -> bool {
        self.model.is_some()
            && match side {
                Side::View(None) => true,
                Side::View(Some(path)) => self.open_plans.iter().any(|o| o.path == *path),
                Side::Sheet(path) => self.open_doc_sheets.contains(path) && self.document.sheet(path).is_some(),
            }
    }

    /// The name of a side, as its tab has it (the 3D view's is given).
    pub fn side_name<'a>(&'a self, side: &'a Side, model: &'a str) -> &'a str {
        match side {
            Side::View(None) => model,
            Side::View(Some(path)) => self.document.view_name(path).unwrap_or(""),
            Side::Sheet(path) => self.document.sheet(path).map_or("", |s| s.title.as_str()),
        }
    }

    /// The open view to lay beside `now`: the one worked in before it, else the 3D view beside a
    /// drawing and the last drawing opened beside the 3D view.
    fn side_for(&self, now: &Side) -> Option<Side> {
        let fits = |side: &Side| side != now && self.side_is_open(side);
        let last_view = self.open_plans.iter().rev().map(|o| Side::View(Some(o.path.clone())));
        let last_sheet = self.open_doc_sheets.iter().rev().map(|s| Side::Sheet(s.clone()));
        self.side_before.iter().cloned().chain(std::iter::once(Side::View(None))).chain(last_view).chain(last_sheet).find(fits)
    }

    /// The plan to open beside the 3D view when it is the only one: a floor plan of the level
    /// worked on, or the one nearest it (a file can have several about one storey), at the scale
    /// of a building before one of the site or of a detail.
    fn plan_to_lay_beside(&self) -> Option<String> {
        let at = self.work_plane().0;
        let rank = |p: &crate::document::PlanView| {
            let floor = p.kind == crate::document::PlanKind::Floor && p.drawing.is_none();
            let off = self.document.level(&p.level).map_or(i64::MAX, |l| ((l.elevation - at).abs() * 1000.0).round() as i64);
            (!floor, off, !(50.0..=100.0).contains(&p.scale))
        };
        self.document.plans().iter().min_by_key(|p| rank(p)).map(|p| p.path.clone())
    }

    /// Lays another open view of the project beside the one shown, or takes it away again. With
    /// the 3D view alone open, a floor plan opens (see [`App::plan_to_lay_beside`]), or is made
    /// where the project has none.
    pub fn tile_views(&mut self, l: Language) {
        if let Some(beside) = self.beside.take() {
            // a view that was not moved since stands as it did
            for (side, before, after) in beside.stepped {
                self.set_side_camera(&side, |c| if *c == after { *c = before });
            }
            return;
        }
        if self.model.is_none() {
            return;
        }
        self.finish_animation();
        let Some(now) = self.side_now() else {
            self.status = Status::Error(l.text("Open eerst een 3D-weergave, tekening of blad.", "Open a 3D view, a drawing or a sheet first.").to_string());
            return;
        };
        let side = self.side_for(&now).or_else(|| {
            match self.plan_to_lay_beside() {
                Some(first) => self.open_plan(&first),
                // a file without a floor plan (IFC): in the Modeller that of the level is made
                None if self.modeller.in_modeller && self.annotates => {
                    let level = self.work_plane().2?;
                    self.new_plan(&level);
                }
                None => {}
            }
            let first = self.active_plan.clone()?;
            self.finish_animation();
            self.open_side(&now);
            Some(Side::View(Some(first))).filter(|side| self.side_is_open(side) && self.side_now().as_ref() == Some(&now))
        });
        let Some(side) = side else {
            self.status = Status::Error(l.text("Er is maar één weergave open. Open er in de verkenner een tweede bij, zoals een plattegrond.", "Only one view is open. Open a second one in the explorer, such as a floor plan.").to_string());
            return;
        };
        let stepped = [&now, &side].into_iter().filter_map(|s| self.step_back(s)).collect();
        self.beside = Some(Beside { side, right: false, seen: None, with: now, of: None, caps: None, heads: (None, Vec::new()), sheet: None, stepped });
    }

    /// Changes the camera of an open view, at work or not.
    fn set_side_camera(&mut self, side: &Side, change: impl FnOnce(&mut Camera)) {
        let Side::View(view) = side else { return };
        if *view == self.active_plan {
            return change(&mut self.camera);
        }
        let slot = match view {
            Some(path) => self.open_plans.iter_mut().find(|o| o.path == *path).map(|o| &mut o.slot),
            None => self.model_view.as_mut(),
        };
        if let Some(slot) = slot {
            change(&mut slot.camera);
        }
    }

    /// Takes the camera of `side` back as far as half the width needs to show what all of it
    /// showed: of a drawing everything, of a 3D view the model. The camera before and after, when
    /// it moved.
    fn step_back(&mut self, side: &Side) -> Option<(Side, Camera, Camera)> {
        let (bounds, aspect) = (self.world_bounds()?, self.aspect());
        let drawing = matches!(side, Side::View(Some(path)) if self.document.view_3d(path).is_none());
        let mut moved = None;
        self.set_side_camera(side, |camera| {
            let before = *camera;
            let seen = camera.view_proj(aspect);
            let widest = (0..8).fold(0.0f32, |w, k| {
                let at = |i: usize| if k >> i & 1 == 0 { bounds.min[i] } else { bounds.max[i] };
                let p = seen * glam::Vec4::new(at(0), at(1), at(2), 1.0);
                // (what lies behind the eye is wider than any view)
                w.max(if p.w > 1e-6 { (p.x / p.w).abs() } else { 1.0 })
            });
            // (a drawing has its grid lines, dimensions and marks round the model)
            camera.distance *= if drawing && widest > 0.4 { 2.0 } else { (2.2 * widest).clamp(1.0, 2.0) };
            moved = Some((before, *camera));
        });
        moved.filter(|(before, after)| before != after).map(|(before, after)| (side.clone(), before, after))
    }

    /// Shows an open view in the half worked in.
    fn open_side(&mut self, side: &Side) {
        match side {
            Side::View(None) => {
                let _ = self.select_tab(0);
            }
            Side::View(Some(path)) => self.open_plan(path),
            Side::Sheet(path) => self.open_doc_sheet(path),
        }
    }

    /// The view beside becomes the one worked in; the halves stay where they are.
    pub fn work_beside(&mut self) {
        let Some(side) = self.beside.as_ref().map(|b| b.side.clone()) else { return };
        self.finish_animation();
        self.open_side(&side);
        // a sheet lies as it was left
        if let Some((_, zoom, pan)) = self.beside.as_ref().and_then(|b| b.sheet.clone()).filter(|(path, ..)| self.active_doc_sheet.as_ref() == Some(path)) {
            (self.sheet_zoom, self.sheet_pan) = (zoom, pan);
        }
    }

    /// After every message: which view was worked in before, and the view beside with what it
    /// draws. `quiet`: the message left it as it is ([`leaves_beside`]).
    pub fn keep_beside(&mut self, before: Option<Side>, quiet: bool) {
        let now = self.side_now();
        if let Some(before) = before.filter(|b| Some(b) != now.as_ref()) {
            self.side_before = Some(before);
        }
        let Some(mut beside) = self.beside.take() else { return };
        if let Some(now) = &now {
            // the view beside was opened: the two trade places, so each stays in its half
            if *now == beside.side {
                beside.side = std::mem::replace(&mut beside.with, now.clone());
                beside.right = !beside.right;
                (beside.seen, beside.of) = (None, None);
            }
            beside.with = now.clone();
        }
        // its tab was closed: another open view takes its place
        if !self.side_is_open(&beside.side) || now.as_ref() == Some(&beside.side) {
            let Some(side) = self.side_for(now.as_ref().unwrap_or(&beside.with)).filter(|_| self.model.is_some()) else { return };
            (beside.side, beside.seen, beside.of) = (side, None, None);
        }
        match &now {
            Some(Side::View(None)) => {
                if let Some(key) = self.cut_faces_key.clone().filter(|_| !self.cut_faces.is_empty()) {
                    beside.caps = Some((key, self.cut_faces.clone()));
                }
            }
            Some(Side::Sheet(path)) => beside.sheet = Some((path.clone(), self.sheet_zoom, self.sheet_pan)),
            _ => {}
        }
        // (what the agents build shows in the view worked in)
        if !self.crew.busy() || beside.seen.is_none() {
            self.see_beside(&mut beside, quiet);
        }
        self.beside = Some(beside);
    }

    /// Gathers what the view beside draws, unless it is still the same.
    fn see_beside(&mut self, beside: &mut Beside, quiet: bool) {
        match &beside.side {
            Side::View(Some(path)) if self.document.view_3d(path).is_none() => self.cut_view(path),
            Side::Sheet(path) => self.cut_placed_plans(path),
            _ => {}
        }
        let cut = match &beside.side {
            Side::View(Some(path)) => self.cuts.get(path).map_or(0, |c| Arc::as_ptr(c) as usize),
            _ => 0,
        };
        let of = (self.model.as_ref().map_or(0, |m| Arc::as_ptr(m) as usize), self.cut_epoch, self.cuts.len(), cut);
        if quiet && beside.seen.is_some() && beside.of == Some(of) {
            return;
        }
        beside.of = Some(of);
        let (p, l) = (self.theme.palette(), crate::app::standalone_language());
        match beside.side.clone() {
            Side::Sheet(path) => {
                beside.seen = self.paper_drawing_of(&path, p, l).map(|mut drawing| {
                    (drawing.zoom, drawing.pan) = beside.sheet.as_ref().filter(|(of, ..)| *of == path).map_or((1.0, [0.0; 2]), |(_, zoom, pan)| (*zoom, *pan));
                    Seen::Sheet(Arc::new(drawing))
                });
            }
            Side::View(view) => {
                let old = match &beside.seen {
                    Some(Seen::Scene(old)) => Some((old.units.clone(), old.looks.clone())),
                    _ => None,
                };
                let mut seen = self.scene_of(view, beside.caps.as_ref(), &mut beside.heads);
                if let Some(seen) = &mut seen {
                    seen.units = same_or(old.as_ref().map(|o| &o.0), seen.units.clone());
                    seen.looks = same_or(old.as_ref().map(|o| &o.1), seen.looks.clone());
                }
                beside.seen = seen.map(|s| Seen::Scene(Box::new(s)));
            }
        }
    }

    /// What the open view `view` (`None`: the 3D view) draws. It is put to work for as long as
    /// that takes, and everything it changes put back.
    fn scene_of(&mut self, view: Option<String>, caps: Option<&(super::caps::CutFacesKey, Arc<crate::caps::CutFaces>)>, heads: &mut Heads) -> Option<SeenScene> {
        let at_work = view == self.active_plan;
        let slot = match &view {
            _ if at_work => self.view_slot(),
            Some(path) => self.open_plans.iter().find(|o| o.path == *path)?.slot,
            None => self.model_view?,
        };
        let hidden = match &view {
            _ if at_work => self.hidden.clone(),
            Some(path) => self.document.view_hidden(path).cloned().unwrap_or_else(|| self.hidden.clone()),
            None => self.parked_hidden.clone().unwrap_or_else(|| self.hidden.clone()),
        };
        let visible = match (&view, &self.parked_layers) {
            _ if at_work => self.visible.clone(),
            (Some(path), _) => self.view_visibility(path),
            (None, Some((visible, models))) => {
                let mut on = visible.clone();
                for (entry, layers) in self.models.iter().zip(models) {
                    for (i, &v) in entry.layers.clone().zip(layers) {
                        if let Some(shown) = on.get_mut(i) {
                            *shown = entry.visible && v;
                        }
                    }
                }
                on
            }
            (None, None) => self.visible.clone(),
        };
        use std::mem::{replace, take};
        let camera = replace(&mut self.camera, slot.camera);
        let section = (replace(&mut self.section, slot.section), replace(&mut self.section_on, slot.section_on));
        let anim = self.anim.take();
        let plan = replace(&mut self.active_plan, view);
        let pages = (self.active_doc_sheet.take(), self.active_sheet.take(), self.active_draft.take(), self.active_schedule.take());
        let shown = [&mut self.docs.shown, &mut self.booklet.shown, &mut self.ifc.shown].map(take);
        let was_hidden = replace(&mut self.hidden, hidden);
        let was_visible = replace(&mut self.visible, visible);
        let hovered = self.hovered.take();
        let pick = self.mark_pick.take();
        let units = (self.units.clone(), self.unit_looks.clone(), self.through_lines.clone());
        let overlay = (self.overlay_lines.clone(), self.overlay_faces.clone(), self.views_3d_labels.clone());

        let bubbles = (replace(&mut self.heads_seen, take(heads)), self.marks_seen.clone());

        self.update_units();
        self.refresh_overlay();
        self.update_heads_seen();
        let drawing = self.shown_view().is_some();
        let on_paper = drawing && self.on_paper();
        let seen = SeenScene {
            camera: self.camera,
            section: self.active_section(),
            visible: self.visible.clone(),
            units: self.units.clone(),
            looks: self.unit_looks.clone(),
            overlay: self.overlay_lines.clone(),
            faces: self.overlay_faces.clone(),
            labels: self.views_3d_labels.clone(),
            caps: caps.filter(|(of, _)| self.cut_faces_key().as_ref() == Some(of)).map(|(_, faces)| faces.clone()).unwrap_or_default(),
            datums: if on_paper || self.own_look().is_some() { Vec::new() } else { self.datums() },
            heads: self.heads_seen.1.clone(),
            marks: self.marks_layer(self.theme.palette(), crate::app::standalone_language()),
            on_paper,
        };

        self.camera = camera;
        (self.section, self.section_on) = section;
        self.anim = anim;
        self.active_plan = plan;
        (self.active_doc_sheet, self.active_sheet, self.active_draft, self.active_schedule) = pages;
        [self.docs.shown, self.booklet.shown, self.ifc.shown] = shown;
        self.hidden = was_hidden;
        self.visible = was_visible;
        self.hovered = hovered;
        self.mark_pick = pick;
        (self.units, self.unit_looks, self.through_lines) = units;
        (self.overlay_lines, self.overlay_faces, self.views_3d_labels) = overlay;
        *heads = replace(&mut self.heads_seen, bubbles.0);
        self.marks_seen = bubbles.1;
        Some(seen)
    }
}
