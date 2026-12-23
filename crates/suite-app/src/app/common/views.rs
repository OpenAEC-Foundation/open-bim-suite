//! The explorer's Views tab: the views of the project document by kind. Plans (floor,
//! structural, ceiling) are made per level and shown from above (a ceiling plan from below), cut
//! at their height above the level; 3D views keep a camera and a section box; sections and
//! elevations, and the sheets.

use crate::app::{App, Message, FONT_BOLD};
use crate::document::{Camera3d, PlanKind, SectionKind, ViewBox};
use crate::explode::{ExplodeIndex, UnitOwner};
use crate::model::{PlanRange, SavedView, ViewKind};
use crate::section::SectionBox;
use crate::theme::Palette;
use crate::viewport::camera::Camera;
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::action::button;
use iced::widget::{column, container, row, scrollable, svg, text, Column};
use iced::{Center, Element, Fill, Padding, Task};
use openaec_ui::Language;
use std::sync::Arc;

/// What a view's tab keeps while another tab shows: its camera and section box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewSlot {
    pub camera: Camera,
    pub section: Option<SectionBox>,
    pub section_on: bool,
}

/// A view of the document open in its own tab.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenPlan {
    pub path: String,
    /// Its camera and section box while another tab shows.
    pub slot: ViewSlot,
}

/// A document tab: the 3D view (always first), views of the document, schedules, sheets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocTab {
    Model,
    /// Index in `App::open_plans`: a plan, section, elevation or 3D view of the document.
    Plan(usize),
    /// Index in `App::schedules`.
    Schedule(usize),
    /// Index in the model's sheets (read from the file).
    Sheet(usize),
    /// Index in the model's legends and drafting views (read from the file).
    Draft(usize),
    /// Index in `App::open_doc_sheets`: a sheet of the document.
    DocSheet(usize),
    /// How the model's IFCX file is built up.
    Ifc,
    /// The documents of the project folder.
    Docs,
    /// Every sheet of the document, one under the other.
    Booklet,
}

impl App {
    /// Makes a floor plan of a level and shows it in its tab.
    pub fn new_plan(&mut self, level: &str) {
        self.new_plan_of(level, PlanKind::Floor, "");
    }

    /// Makes a plan of `kind` of a level (named with `word` after the level's name, a floor plan
    /// excepted) and shows it in its tab; the level list of the Views tab closes.
    pub fn new_plan_of(&mut self, level: &str, kind: PlanKind, word: &str) {
        self.views_picker = None;
        if let Some(plan) = self.document.add_plan_of(level, kind, word) {
            self.view_made(&plan);
            self.open_plan(&plan);
        }
    }

    /// Whether the view at `path` is a structural plan, which leaves out what carries nothing.
    pub(crate) fn is_structural_plan(&self, path: Option<&str>) -> bool {
        path.and_then(|p| self.document.plan(p)).is_some_and(|p| p.kind.structural())
    }

    /// Per unit of the shown model, whether a structural plan leaves it out: an element whose
    /// class or `LoadBearing` says it carries nothing ([`crate::element_class::load_bearing`]).
    /// Elements nothing is known of, and the rest of a layer, stay. Worked out once per model.
    pub(crate) fn non_structural_units(&mut self) -> Arc<Vec<bool>> {
        let Some(index) = self.explode_index.clone() else { return Arc::default() };
        if let Some((of, units)) = &self.structure_units {
            if Arc::ptr_eq(of, &index) {
                return units.clone();
            }
        }
        let units = Arc::new(self.carrying_nothing(&index));
        self.structure_units = Some((index, units.clone()));
        units
    }

    pub(crate) fn carrying_nothing(&self, index: &ExplodeIndex) -> Vec<bool> {
        let Some(model) = self.model.as_deref() else { return Vec::new() };
        // the first layer of every element, for its category where its properties name none
        let mut layer_of = std::collections::HashMap::new();
        for (l, layer) in model.layers.iter().enumerate() {
            for e in &layer.elements {
                layer_of.entry(e.0).or_insert(l);
            }
        }
        let format = |id: u64| -> &str {
            let entry = model.keys.get(&id).and_then(|k| self.models.get(k.model as usize));
            entry.map_or(model.format.as_str(), |e| e.model.format.as_str())
        };
        (0..index.len())
            .map(|u| match index.owner(u).filter(|_| u > 0) {
                Some(UnitOwner::Element(id)) => {
                    let layer = layer_of.get(&id).and_then(|&l| model.layers.get(l)).map_or("", |l| l.name.as_str());
                    crate::element_class::load_bearing(format(id), layer, &model.element_props(id)) == Some(false)
                }
                _ => false,
            })
            .collect()
    }

    /// Shows a view of the document in its tab, opening the tab the first time: a plan from
    /// above, orthographic, the section box from just under its level up to its cut; a section
    /// or elevation level, in its box; a 3D view as it was left.
    pub fn open_plan(&mut self, path: &str) {
        self.active_doc_sheet = None; self.booklet.shown = false;
        let mut drawing = None;
        if !self.open_plans.iter().any(|o| o.path == path) {
            let slot = match self.view_3d_slot(path) {
                Some(slot) => slot,
                None => {
                    let Some(view) = self.saved_view_of(path) else { return };
                    drawing = Some(view);
                    self.view_slot()
                }
            };
            self.open_plans.push(OpenPlan { path: path.to_string(), slot });
        }
        self.active_sheet = None; self.active_draft = None;
        self.active_schedule = None;
        self.ifc.shown = false;
        self.docs.shown = false;
        self.load_view(Some(path.to_string()));
        if let Some(view) = drawing {
            self.show_view(&view);
            // A drawing has fixed axes. A pan during a camera transition used to
            // leave the projection partway between the previous tab and the cut.
            if let Some((from, target, _)) = &mut self.anim {
                from.yaw = target.yaw;
                from.pitch = target.pitch;
                from.ortho = target.ortho;
                self.camera = *from;
            }
            self.fit_plan_section(path);
        }
        // a 3D view that keeps what shows of the loads and results brings it back
        if let Some(shown) = self.document.view_3d(path).and_then(|v| v.analysis) {
            if shown != self.analysis {
                self.analysis = shown;
                self.analysis_scale = None;
                self.refresh_structural_visibility();
                self.refresh_overlay();
            }
        }
    }

    /// Makes a 3D view of what the 3D tab shows (its camera, section box, layers and hidden
    /// elements), named `<word> <n>`, and shows it in its tab.
    pub fn new_view_3d(&mut self, word: &str) {
        if self.model.is_none() {
            return;
        }
        let in_3d = self.active_plan.is_none();
        let slot = if in_3d { self.view_slot() } else { self.model_view.unwrap_or_else(|| self.view_slot()) };
        let switches = match (&self.parked_layers, in_3d) {
            (Some((visible, models)), false) => {
                let mut on = visible.clone();
                for (entry, layers) in self.models.iter().zip(models) {
                    for (i, &v) in entry.layers.clone().zip(layers) {
                        if let Some(o) = on.get_mut(i) {
                            *o = v;
                        }
                    }
                }
                on
            }
            _ => self.viewport_switches(),
        };
        let layers = self.own_switches(&switches);
        let hidden = if in_3d { self.hidden.clone() } else { self.parked_hidden.clone().unwrap_or_default() };
        let name = self.document.next_view_3d_name(word);
        let section = slot.section.filter(|_| slot.section_on).map(|b| view_box(&b));
        let path = self.document.add_view_3d(&name, camera_3d(&slot.camera), section, layers, hidden);
        // with what shows of the loads and results of an analysis model
        let shown = self.analysis.anything().then_some(self.analysis);
        self.document.set_view_3d_analysis(&path, shown);
        self.open_plan(&path);
    }

    /// The camera and section box a 3D view opens with: as it was left.
    pub(crate) fn view_3d_slot(&self, path: &str) -> Option<ViewSlot> {
        let view = self.document.view_3d(path)?;
        let radius = self.world_bounds().map_or(10.0, |b| b.radius().max(1e-3));
        let section = view.section.map(|b| section_box(&b));
        Some(ViewSlot { camera: camera_of(&view.camera, radius), section, section_on: section.is_some() })
    }

    /// Lets the 3D view at `path` (if it is one) keep the camera and section box of `slot`.
    pub(crate) fn keep_view_3d(&mut self, path: &str, slot: &ViewSlot) {
        if !self.annotates { return; }
        let section = slot.section.filter(|_| slot.section_on).map(|b| view_box(&b));
        self.document.set_view_3d_camera(path, camera_3d(&slot.camera), section);
        // a view that had its say in the loads and results keeps what shows now
        if self.document.view_3d(path).is_some_and(|v| v.analysis.is_some()) {
            let shown = self.analysis;
            self.document.set_view_3d_analysis(path, Some(shown));
        }
    }

    /// The document as it is now: with the camera and section box of the 3D view whose tab
    /// shows, which it keeps for good when its tab is left.
    pub fn document_now(&self) -> crate::document::Document {
        let mut document = self.document.clone();
        if let Some(path) = self.active_plan.as_deref().filter(|p| document.view_3d(p).is_some()) {
            let slot = self.view_slot();
            let section = slot.section.filter(|_| slot.section_on).map(|b| view_box(&b));
            document.set_view_3d_camera(path, camera_3d(&slot.camera), section);
        }
        document
    }

    /// A view of the document as the viewport shows it: a floor plan from above in its range, a
    /// section or elevation level, looking to the left of its line, in its box.
    pub(crate) fn saved_view_of(&self, path: &str) -> Option<SavedView> {
        if let Some(plan) = self.document.plan(path) {
            let (low, high) = self.document.plan_range(plan)?;
            return Some(SavedView {
                folder: Vec::new(), style: None, drawing: None,
                name: plan.name.clone(),
                kind: ViewKind::Plan,
                camera: None,
                // its crop: what the camera frames
                clip: plan.crop.map(|(lo, hi)| SectionBox::around(&crate::model::Bounds { min: [lo[0] as f32, lo[1] as f32, low as f32], max: [hi[0] as f32, hi[1] as f32, high as f32] })),
                plan: Some(PlanRange { low: low as f32, high: high as f32, from_below: plan.kind.seen_from_below() }),
                level: self.document.level(&plan.level).map(|l| l.name.clone()),
            });
        }
        let section = self.document.section(path)?;
        let world = self.world_bounds()?;
        let looks = section.looks().map(|v| v as f32);
        let middle = [(section.from[0] + section.to[0]) / 2.0, (section.from[1] + section.to[1]) / 2.0];
        let camera = crate::model::ViewCamera {
            eye: [middle[0] as f32 - looks[0], middle[1] as f32 - looks[1], section.level().map_or((world.min[2] + world.max[2]) / 2.0, |z| z as f32 + 1.0)],
            forward: looks,
            perspective: false,
            fov_y: None,
        };
        Some(SavedView { folder: Vec::new(), style: None, drawing: None, name: section.name.clone(), kind: ViewKind::Section, camera: Some(camera), clip: self.section_box(path), plan: None, level: None })
    }

    /// The box a section or elevation shows: beyond its line up to its depth, within its crop
    /// (u along the line, v up), else the model's height.
    pub(crate) fn section_box(&self, path: &str) -> Option<SectionBox> {
        // (an isometric view sees all of the model)
        let section = self.document.section(path).filter(|s| !s.is_isometric())?;
        let world = self.world_bounds()?;
        let (u, v) = match section.crop {
            Some((lo, hi)) => ([lo[0] as f32, hi[0] as f32], [lo[1] as f32, hi[1] as f32]),
            None if section.level().is_some() => ([-1.0e5, 1.0e5], [-1.0e5, 1.0e5]),
            None => ([-1.0e5, 1.0e5], [world.min[2] - 0.01, world.max[2] + 0.01]),
        };
        let model = |p: [f64; 3]| glam::Vec3::from(p.map(|x| x as f32));
        let [origin, along, up] = section.frame().map(model);
        let basis = [along, model(section.looks()), up];
        SectionBox::from_frame(origin, basis, glam::Vec3::new(u[0], 0.0, v[0]), glam::Vec3::new(u[1], section.depth as f32, v[1]))
    }

    /// The section box of a view's open tab: a floor plan's range in height and crop in plan
    /// (all of the model without one), a section's box.
    pub fn fit_plan_section(&mut self, path: &str) {
        let b = if self.document.section(path).is_some() {
            let Some(b) = self.section_box(path) else { return };
            b
        } else {
            let Some(plan) = self.document.plan(path) else { return };
            let Some((low, high)) = self.document.plan_range(plan) else { return };
            let crop = plan.crop;
            let Some(world) = self.world_bounds() else { return };
            let mut b = SectionBox::around(&world);
            b.min.z = low as f32;
            b.max.z = (high as f32).max(low as f32 + 0.01);
            if let Some((lo, hi)) = crop {
                (b.min.x, b.min.y, b.max.x, b.max.y) = (lo[0] as f32, lo[1] as f32, hi[0] as f32, hi[1] as f32);
            }
            b
        };
        if self.active_plan.as_deref() == Some(path) {
            self.section = Some(b);
            self.section_on = true;
        } else if let Some(open) = self.open_plans.iter_mut().find(|o| o.path == path) {
            open.slot.section = Some(b);
            open.slot.section_on = true;
        }
    }

    /// Closes a floor plan's tab; when it showed, the plan before it (or the 3D view) shows.
    pub fn close_plan(&mut self, path: &str) {
        let Some(k) = self.open_plans.iter().position(|o| o.path == path) else { return };
        if self.active_plan.as_deref() == Some(path) {
            let next = k.checked_sub(1).or((self.open_plans.len() > 1).then_some(1)).map(|i| self.open_plans[i].path.clone());
            self.load_view(next);
        }
        self.open_plans.remove(k);
        self.parked_histories.remove(path);
    }

    /// Shows the Docs tab again, as it was.
    pub fn show_docs(&mut self) {
        self.active_schedule = None;
        self.active_sheet = None;
        self.active_draft = None;
        self.active_doc_sheet = None; self.booklet.shown = false;
        self.ifc.shown = false;
        self.load_view(None);
        self.docs.shown = true;
    }

    /// Closes the Docs tab; the project folder stays chosen.
    pub fn close_docs(&mut self) {
        self.docs.open = false;
        self.docs.shown = false;
    }

    /// The camera and section box shown now (where the camera is going, while it turns).
    pub(crate) fn view_slot(&self) -> ViewSlot {
        let camera = self.anim.map_or(self.camera, |(_, to, _)| to);
        ViewSlot { camera, section: self.section, section_on: self.section_on }
    }

    /// Lets the viewport show the 3D view (`None`) or a floor plan's tab: the camera and section
    /// box of the tab shown so far stay with it, those of the other come back.
    pub fn load_view(&mut self, target: Option<String>) {
        if self.active_plan == target {
            return;
        }
        self.modeller.grid_name = None;
        if self.measure.tool == Some(crate::measure::Tool::Dimension) {
            self.measure.toggle(crate::measure::Tool::Dimension);
            self.hover_request = None;
        }
        let slot = self.view_slot();
        match self.active_plan.clone() {
            Some(path) => {
                if let Some(open) = self.open_plans.iter_mut().find(|o| o.path == path) {
                    open.slot = slot;
                }
                self.keep_view_3d(&path, &slot);
            }
            None => self.model_view = Some(slot),
        }
        let back = match &target {
            Some(path) => self.open_plans.iter().find(|o| o.path == *path).map(|o| o.slot),
            None => self.model_view.take(),
        };
        if let Some(back) = back {
            self.camera = back.camera;
            self.section = back.section;
            self.section_on = back.section_on;
        }
        self.anim = None;
        self.swap_view_layers(target.as_deref());
        let structural = self.is_structural_plan(self.active_plan.as_deref()) || self.is_structural_plan(target.as_deref());
        // a view that leaves elements out because their family shows none of their solids there
        let leaves_out = |path: &Option<String>| path.as_ref().zip(self.model.as_ref()).is_some_and(|(p, m)| m.project.switched_off.contains_key(p));
        let structural = structural || leaves_out(&self.active_plan) || leaves_out(&target);
        self.active_plan = target;
        self.mark_pick = None;
        self.let_go_level();
        // into or out of a structural plan: what carries nothing goes or comes back
        if structural {
            self.update_units();
        }
    }

    /// The document tabs, in order: the 3D view, the open floor plans, schedules and sheets.
    pub fn doc_tabs(&self) -> Vec<DocTab> {
        let plans = (0..self.open_plans.len()).map(DocTab::Plan);
        let schedules = self.open_schedules.iter().copied().filter(|&i| i < self.schedules.len()).map(DocTab::Schedule);
        let sheets = self.open_sheets.iter().copied().filter(|&i| i < self.sheets().len()).map(DocTab::Sheet);
        let drafts = self.open_drafts.iter().copied().filter(|&i| i < self.drafts().len()).map(DocTab::Draft);
        let own = (0..self.open_doc_sheets.len()).map(DocTab::DocSheet);
        let ifc = self.ifc.open.then_some(DocTab::Ifc);
        let docs = self.docs.open.then_some(DocTab::Docs);
        let booklet = self.booklet.open.then_some(DocTab::Booklet);
        std::iter::once(DocTab::Model).chain(plans).chain(schedules).chain(sheets).chain(drafts).chain(own).chain(booklet).chain(ifc).chain(docs).collect()
    }

    /// The tab that shows: a sheet, else a floor plan, else a schedule (under the 3D view), else
    /// the 3D view.
    pub fn active_doc_tab(&self) -> usize {
        let tabs = self.doc_tabs();
        let at = |want: DocTab| tabs.iter().position(|t| *t == want);
        let plan = self.active_plan.as_ref().and_then(|p| self.open_plans.iter().position(|o| o.path == *p));
        let own = self.active_doc_sheet.as_ref().and_then(|p| self.open_doc_sheets.iter().position(|s| s == p));
        // Docs fills the workspace: nothing else shows with it
        self.docs.shown.then(|| at(DocTab::Docs)).flatten().or_else(|| self.booklet.shown.then(|| at(DocTab::Booklet)).flatten()).or_else(|| own.and_then(|k| at(DocTab::DocSheet(k))))
            .or_else(|| self.active_sheet.and_then(|s| at(DocTab::Sheet(s))))
            .or_else(|| self.active_draft.and_then(|d| at(DocTab::Draft(d))))
            .or_else(|| plan.and_then(|k| at(DocTab::Plan(k))))
            .or_else(|| self.active_schedule.and_then(|s| at(DocTab::Schedule(s))))
            .or_else(|| self.ifc.shown.then(|| at(DocTab::Ifc)).flatten())
            .unwrap_or(0)
    }

    /// The title of a tab (the 3D view's is the model's file name, given by the shell).
    pub fn tab_title(&self, tab: DocTab) -> &str {
        match tab {
            DocTab::Model => "3D",
            DocTab::Plan(k) => self.open_plans.get(k).and_then(|o| self.document.view_name(&o.path)).unwrap_or(""),
            DocTab::Schedule(i) => self.schedules.get(i).map_or("", |s| s.name.as_str()),
            DocTab::Sheet(i) => self.sheets().get(i).map_or("", |s| s.title.as_str()),
            DocTab::Draft(i) => self.drafts().get(i).map_or("", |d| d.name.as_str()),
            DocTab::DocSheet(k) => self.open_doc_sheets.get(k).and_then(|p| self.document.sheet(p)).map_or("", |s| s.title.as_str()),
            DocTab::Ifc => "IFC",
            DocTab::Docs => "Docs",
            DocTab::Booklet => "Booklet",
        }
    }

    pub fn select_tab(&mut self, i: usize) -> Task<Message> {
        match self.doc_tabs().get(i).copied() {
            Some(DocTab::Model) => {
                self.active_sheet = None; self.active_draft = None;
                self.active_doc_sheet = None; self.booklet.shown = false;
                self.ifc.shown = false;
                self.docs.shown = false;
                self.load_view(None);
                self.show_schedule(None)
            }
            Some(DocTab::Plan(k)) => {
                let path = self.open_plans[k].path.clone();
                self.open_plan(&path);
                Task::none()
            }
            Some(DocTab::Schedule(s)) => self.show_schedule(Some(s)),
            Some(DocTab::Sheet(s)) => self.show_sheet(Some(s)),
            Some(DocTab::Draft(d)) => self.show_draft(Some(d)),
            Some(DocTab::DocSheet(k)) => {
                let path = self.open_doc_sheets[k].clone();
                self.open_doc_sheet(&path);
                Task::none()
            }
            Some(DocTab::Ifc) => {
                self.show_ifc();
                Task::none()
            }
            Some(DocTab::Docs) => {
                self.show_docs();
                Task::none()
            }
            Some(DocTab::Booklet) => {
                self.show_booklet();
                Task::none()
            }
            None => Task::none(),
        }
    }

    pub fn close_tab(&mut self, i: usize) -> Task<Message> {
        match self.doc_tabs().get(i).copied() {
            Some(DocTab::Plan(k)) => {
                let path = self.open_plans[k].path.clone();
                self.close_plan(&path);
                Task::none()
            }
            Some(DocTab::Schedule(s)) => self.close_schedule(s),
            Some(DocTab::Sheet(s)) => self.close_sheet(s),
            Some(DocTab::Draft(d)) => self.close_draft(d),
            Some(DocTab::DocSheet(k)) => {
                let path = self.open_doc_sheets[k].clone();
                self.close_doc_sheet(&path);
                Task::none()
            }
            Some(DocTab::Ifc) => {
                self.close_ifc();
                Task::none()
            }
            Some(DocTab::Docs) => {
                self.close_docs();
                Task::none()
            }
            Some(DocTab::Booklet) => {
                self.close_booklet();
                Task::none()
            }
            Some(DocTab::Model) | None => Task::none(),
        }
    }

    /// The Views tab.
    pub fn view_group_header(&self, p: Palette, key: &'static str, label: &str) -> Element<'static, Message> {
        let arrow = if self.collapsed_view_groups.contains(key) { "▸" } else { "▾" };
        button(row![text(arrow).size(12), text(if key == "view-root" { label.to_owned() } else { label.to_uppercase() }).size(11).font(FONT_BOLD)].spacing(5).align_y(Center))
            .padding([3, 7]).width(Fill).style(move |_, state| p.row_button(state))
            .on_press(Message::ToggleViewGroup(key)).into()
    }

    pub fn views_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        if self.model.is_none() {
            return text(l.text("Geen model geopend", "No model loaded")).size(12).color(p.text_muted).into();
        }
        let document = &self.document;
        let mut body = Column::new().spacing(1);
        body = body.push(self.view_group_header(p, "view-root", l.text("Weergaven", "Views")));
        if self.collapsed_view_groups.contains("view-root") { return body.into(); }

        // the plans per kind, each by level from high to low; New lists the levels to make one of
        for kind in PlanKind::ALL {
            let (label, word) = match kind {
                PlanKind::Floor => (l.text("Plattegronden", "Floor plans"), ""),
                PlanKind::Structural => (l.text("Constructieve plattegronden", "Structural plans"), l.text("constructie", "structure")),
                PlanKind::Ceiling => (l.text("Plafondplannen", "Ceiling plans"), l.text("plafond", "ceiling")),
                PlanKind::StructuralUp => (l.text("Constructieve plattegronden, omhoog gezien", "Structural plans, looking up"), l.text("constructie omhoog", "structure up")),
            };
            let picking = self.views_picker == Some(kind);
            let plus = svg(crate::icons::handle(crate::icons::ADD)).width(12).height(12).style(move |_, _| svg::Style { color: Some(p.accent) });
            let new = button(row![plus, text(l.text("Nieuw", "New")).size(11).color(p.text)].spacing(4).align_y(Center))
                .padding([2, 6])
                .style(move |_, s| if picking { p.ribbon_button(true, s) } else { p.row_button(s) })
                .on_press(Message::PickLevelFor((!picking).then_some(kind)));
            body = body.push(row![container(self.view_group_header(p, kind.key(), label)).width(Fill), container(new).padding(Padding { top: 6.0, right: 4.0, bottom: 0.0, left: 0.0 })].align_y(iced::alignment::Vertical::Bottom));
            if self.collapsed_view_groups.contains(kind.key()) { continue; }
            if picking {
                body = self.level_picker(p, l, body, kind, word);
            }
            let mut any = false;
            for level in document.levels().iter().rev() {
                for plan in document.plans().iter().filter(|plan| plan.level == level.path && plan.kind == kind && !self.is_workshop_view(&plan.path) && self.assembly_of_view(&plan.path).is_none()) {
                    any = true;
                    let active = self.active_plan.as_deref() == Some(plan.path.as_str());
                    let name = text(plan.name.clone())
                        .size(12)
                        .color(if active { p.accent } else { p.text })
                        .wrapping(Wrapping::WordOrGlyph)
                        .width(Fill);
                    let open = button(draggable(name, &plan.path))
                        .padding([3, 6])
                        .width(Fill)
                        .style(move |_, s| if active { p.ribbon_button(true, s) } else { p.row_button(s) })
                        .on_press(Message::OpenPlan(Arc::from(plan.path.as_str())));
                    let close = svg(svg::Handle::from_memory(openaec_ui::icons::Icon::Close.bytes()))
                        .width(12)
                        .height(12)
                        .style(move |_, _| svg::Style { color: Some(p.text_secondary) });
                    let remove = button(close).padding(3).style(move |_, s| p.row_button(s)).on_press(Message::RemovePlan(Arc::from(plan.path.as_str())));
                    // a plus lays it in the 3D view in full, where it is taken; a minus takes it out again
                    let laid = self.projected.contains(plan.path.as_str());
                    let project = button(text(if laid { "−" } else { "+" }).size(13).font(FONT_BOLD).color(if laid { p.accent } else { p.text_secondary }))
                        .padding([2, 4])
                        .style(move |_, s| if laid { p.ribbon_button(true, s) } else { p.row_button(s) })
                        .on_press(Message::ProjectView(Arc::from(plan.path.as_str())));
                    body = body.push(container(row![open, project, remove].spacing(4).align_y(Center)).padding(Padding { top: 0.0, right: 4.0, bottom: 0.0, left: 8.0 }));
                }
            }
            if !any && !picking {
                let none = l.text("Nog geen. Nieuw maakt er een van een niveau.", "None yet. New makes one of a level.");
                body = body.push(container(text(none).size(12).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)).padding([2, 8]));
            }
        }

        // 3D views; New keeps what the 3D tab shows
        let plus = svg(crate::icons::handle(crate::icons::ADD)).width(12).height(12).style(move |_, _| svg::Style { color: Some(p.accent) });
        let new = button(row![plus, text(l.text("Nieuw", "New")).size(11).color(p.text)].spacing(4).align_y(Center))
            .padding([2, 6])
            .style(move |_, s| p.row_button(s))
            .on_press(Message::NewView3d(l.text("3D-weergave", "3D view")));
        let header = self.view_group_header(p, "3d", l.text("3D-weergaven", "3D views"));
        body = body.push(row![container(header).width(Fill), container(new).padding(Padding { top: 6.0, right: 4.0, bottom: 0.0, left: 0.0 })].align_y(iced::alignment::Vertical::Bottom));
        for view in document.views_3d().iter().filter(|_| !self.collapsed_view_groups.contains("3d")) {
            let active = self.active_plan.as_deref() == Some(view.path.as_str());
            let name = text(view.name.clone()).size(12).color(if active { p.accent } else { p.text }).wrapping(Wrapping::WordOrGlyph).width(Fill);
            let open = button(name)
                .padding([3, 6])
                .width(Fill)
                .style(move |_, s| if active { p.ribbon_button(true, s) } else { p.row_button(s) })
                .on_press(Message::OpenPlan(Arc::from(view.path.as_str())));
            let close = svg(svg::Handle::from_memory(openaec_ui::icons::Icon::Close.bytes()))
                .width(12)
                .height(12)
                .style(move |_, _| svg::Style { color: Some(p.text_secondary) });
            let remove = button(close).padding(3).style(move |_, s| p.row_button(s)).on_press(Message::RemoveView3d(Arc::from(view.path.as_str())));
            body = body.push(container(row![open, remove].spacing(4).align_y(Center)).padding(Padding { top: 0.0, right: 4.0, bottom: 0.0, left: 8.0 }));
        }
        if !self.collapsed_view_groups.contains("3d") && document.views_3d().is_empty() {
            let none = l.text("Nog geen. Nieuw legt vast wat het tabblad 3D toont.", "None yet. New keeps what the 3D tab shows.");
            body = body.push(container(text(none).size(12).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)).padding([2, 8]));
        }

        // sections, drawn on a sheet; elevations, the four at once
        for kind in [SectionKind::Section, SectionKind::Elevation, SectionKind::Isometric] {
            body = body.push(match kind {
                SectionKind::Section => self.view_group_header(p, kind.key(), l.text("Doorsneden", "Sections")),
                SectionKind::Elevation => self.view_group_header(p, kind.key(), l.text("Aanzichten", "Elevations")),
                SectionKind::Isometric => self.view_group_header(p, kind.key(), l.text("Isometrieën", "Isometric views")),
            });
            if self.collapsed_view_groups.contains(kind.key()) { continue; }
            body = self.section_rows(p, body, kind);
            body = body.push(match kind {
                SectionKind::Section => {
                    let hint = l.text("Een doorsnede teken je op een blad: Doorsnede, dan twee punten op een plattegrond.", "Draw a section on a sheet: Section, then two points on a floor plan.");
                    container(text(hint).size(11).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)).padding([2, 8]).into()
                }
                SectionKind::Isometric => {
                    let plus = svg(crate::icons::handle(crate::icons::ADD)).width(12).height(12).style(move |_, _| svg::Style { color: Some(p.accent) });
                    Element::from(
                        button(row![plus, text(l.text("Isometrie maken", "Make an isometric view")).size(12).color(p.text)].spacing(6).align_y(Center))
                            .padding([4, 8])
                            .width(Fill)
                            .style(move |_, s| p.row_button(s))
                            .on_press(Message::NewIsometric(l.text("Isometrie", "Isometric"))),
                    )
                }
                SectionKind::Elevation => {
                    let plus = svg(crate::icons::handle(crate::icons::ADD)).width(12).height(12).style(move |_, _| svg::Style { color: Some(p.accent) });
                    let names = [l.text("Aanzicht noord", "North elevation"), l.text("Aanzicht oost", "East elevation"), l.text("Aanzicht zuid", "South elevation"), l.text("Aanzicht west", "West elevation")];
                    Element::from(
                        button(row![plus, text(l.text("Vier aanzichten maken", "Make four elevations")).size(12).color(p.text)].spacing(6).align_y(Center))
                            .padding([4, 8])
                            .width(Fill)
                            .style(move |_, s| p.row_button(s))
                            .on_press(Message::MakeElevations(names)),
                    )
                }
            });
        }

        // the drawings of the assemblies, apart from those of the model: of each its sheets and its views
        let assemblies = self.assembly_drawings();
        if !assemblies.is_empty() {
            body = body.push(self.view_group_header(p, "assemblies", l.text("Assemblies", "Assemblies")));
            for of in assemblies.into_iter().filter(|_| !self.collapsed_view_groups.contains("assemblies")) {
                body = body.push(container(text(of.title).size(12).font(FONT_BOLD).color(p.text)).padding(Padding { top: 4.0, right: 6.0, bottom: 2.0, left: 14.0 }));
                let sheets = of.sheets.into_iter().map(|(path, name)| (path, name, true));
                for (path, name, sheet) in sheets.chain(of.views.into_iter().map(|(path, name)| (path, name, false))) {
                    let active = if sheet { self.active_doc_sheet.as_deref() } else { self.active_plan.as_deref() } == Some(path.as_str());
                    let label = text(name).size(12).color(if active { p.accent } else { p.text }).wrapping(Wrapping::WordOrGlyph).width(Fill);
                    let label: Element<'_, Message> = if sheet { label.into() } else { draggable(label, &path) };
                    let at: Arc<str> = Arc::from(path.as_str());
                    let open = button(label)
                        .padding([3, 6])
                        .width(Fill)
                        .style(move |_, s| if active { p.ribbon_button(true, s) } else { p.row_button(s) })
                        .on_press(if sheet { Message::OpenDocSheet(at) } else { Message::OpenPlan(at) });
                    body = body.push(container(open).padding(Padding { top: 0.0, right: 4.0, bottom: 0.0, left: 16.0 }));
                }
            }
        }

        // the sheets, then a new one
        body = body.push(self.view_group_header(p, "sheets", l.text("Tekenbladen", "Sheets")));
        if !self.collapsed_view_groups.contains("sheets") { body = crate::app::paper::sheets_list(self, p, l, body); }
        scrollable(body.padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 })).height(Fill).spacing(4).into()
    }

    /// The sections or the elevations of the document, to open (a click), drag onto a sheet or
    /// remove.
    pub(crate) fn section_rows<'a>(&self, p: Palette, mut body: Column<'a, Message>, kind: SectionKind) -> Column<'a, Message> {
        for section in self.document.sections().iter().filter(|s| s.kind == kind && self.assembly_of_view(&s.path).is_none()) {
            let active = self.active_plan.as_deref() == Some(section.path.as_str());
            let name = text(section.name.clone()).size(12).color(if active { p.accent } else { p.text }).wrapping(Wrapping::WordOrGlyph).width(Fill);
            let open = button(draggable(name, &section.path))
                .padding([3, 6])
                .width(Fill)
                .style(move |_, s| if active { p.ribbon_button(true, s) } else { p.row_button(s) })
                .on_press(Message::OpenPlan(Arc::from(section.path.as_str())));
            let close = svg(svg::Handle::from_memory(openaec_ui::icons::Icon::Close.bytes()))
                .width(12)
                .height(12)
                .style(move |_, _| svg::Style { color: Some(p.text_secondary) });
            let remove = button(close).padding(3).style(move |_, s| p.row_button(s)).on_press(Message::RemoveSection(Arc::from(section.path.as_str())));
            // a plus lays it in the 3D view in full, where it is taken; a minus takes it out again
            let laid = self.projected.contains(section.path.as_str());
            let project = button(text(if laid { "−" } else { "+" }).size(13).font(FONT_BOLD).color(if laid { p.accent } else { p.text_secondary }))
                .padding([2, 4])
                .style(move |_, s| if laid { p.ribbon_button(true, s) } else { p.row_button(s) })
                .on_press(Message::ProjectView(Arc::from(section.path.as_str())));
            body = body.push(container(row![open, project, remove].spacing(4).align_y(Center)).padding(Padding { top: 0.0, right: 4.0, bottom: 0.0, left: 8.0 }));
        }
        body
    }

    /// The levels to make a plan of `kind` of, high to low, under its kind's header.
    pub(crate) fn level_picker<'a>(&self, p: Palette, l: Language, mut body: Column<'a, Message>, kind: PlanKind, word: &'static str) -> Column<'a, Message> {
        let levels = self.document.levels();
        let hint = if levels.is_empty() { l.text("Dit model heeft geen niveaus. Voeg er een toe in het tabblad Niveaus.", "This model has no levels. Add one in the Levels tab.") } else { l.text("Van niveau", "Of level") };
        body = body.push(container(text(hint).size(11).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)).padding([2, 8]));
        if let Some(first) = levels.first().filter(|_| kind == PlanKind::StructuralUp) {
            let name = l.text("Paallegenda", "Pile legend");
            let plus = svg(crate::icons::handle(crate::icons::ADD)).width(12).height(12).style(move |_, _| svg::Style { color: Some(p.accent) });
            body = body.push(
                button(row![plus, text(name).size(12).color(p.text).width(Fill), text(l.text("hele project", "whole project")).size(11).color(p.text_secondary)].spacing(6).align_y(Center))
                    .padding(Padding { top: 4.0, right: 8.0, bottom: 4.0, left: 16.0 })
                    .width(Fill)
                    .style(move |_, s| p.row_button(s))
                    .on_press(Message::NewPileSchedule(Arc::from(first.path.as_str()), name)),
            );
        }
        for level in levels.iter().rev() {
            let plus = svg(crate::icons::handle(crate::icons::ADD)).width(12).height(12).style(move |_, _| svg::Style { color: Some(p.accent) });
            let label = column![text(level.name.clone()).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph)].width(Fill);
            let elevation = text(format!("{:+.3} m", level.elevation)).size(11).color(p.text_secondary);
            let make = match kind {
                PlanKind::Floor => Message::NewPlan(Arc::from(level.path.as_str())),
                _ => Message::NewPlanOf(Arc::from(level.path.as_str()), kind, word),
            };
            body = body.push(
                button(row![plus, label, elevation].spacing(6).align_y(Center))
                    .padding(Padding { top: 4.0, right: 8.0, bottom: 4.0, left: 16.0 })
                    .width(Fill)
                    .style(move |_, s| p.row_button(s))
                    .on_press(make),
            );
        }
        body
    }
}

/// A camera as a 3D view keeps it.
pub fn camera_3d(c: &Camera) -> Camera3d {
    let f = |v: glam::Vec3| [f64::from(v.x), f64::from(v.y), f64::from(v.z)];
    Camera3d { eye: f(c.eye()), target: f(c.target), perspective: !c.ortho, fov: f64::from(c.fov_y.to_degrees()) }
}

/// The camera of a 3D view, orbiting its target; `radius`: the scene's, for the near and far
/// planes.
pub(crate) fn camera_of(v: &Camera3d, radius: f32) -> Camera {
    let f = |a: [f64; 3]| glam::Vec3::new(a[0] as f32, a[1] as f32, a[2] as f32);
    let (eye, target) = (f(v.eye), f(v.target));
    let d = eye - target;
    let distance = d.length().max(1e-3);
    let max_pitch = 89.9f32.to_radians();
    Camera {
        target,
        distance,
        yaw: d.y.atan2(d.x),
        pitch: (d.z / distance).clamp(-1.0, 1.0).asin().clamp(-max_pitch, max_pitch),
        fov_y: (v.fov as f32).clamp(1.0, 179.0).to_radians(),
        scene_radius: radius,
        ortho: !v.perspective,
        cut_at_eye: false,
    }
}

/// A section box as a 3D view keeps it.
pub(crate) fn view_box(b: &SectionBox) -> ViewBox {
    let f = |v: glam::Vec3| [f64::from(v.x), f64::from(v.y), f64::from(v.z)];
    ViewBox { min: f(b.min), max: f(b.max), turn: f64::from(b.turn), pivot: f(b.pivot) }
}

/// The section box of a 3D view.
pub(crate) fn section_box(b: &ViewBox) -> SectionBox {
    let f = |a: [f64; 3]| glam::Vec3::new(a[0] as f32, a[1] as f32, a[2] as f32);
    SectionBox { min: f(b.min), max: f(b.max), turn: b.turn as f32, pivot: f(b.pivot) }
}

/// The name of a view in the list, which a press takes (to drag onto the sheet shown) and a
/// release on it opens; the press does not reach the row's button, so the click is the release.
pub(crate) fn draggable<'a>(name: iced::widget::Text<'a>, path: &str) -> Element<'a, Message> {
    let path: Arc<str> = Arc::from(path);
    iced::widget::mouse_area(name).on_press(Message::GrabView(path.clone())).on_release(Message::ReleaseView(path)).into()
}
