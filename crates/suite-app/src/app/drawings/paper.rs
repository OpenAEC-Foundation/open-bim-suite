//! The sheets of the project document: their document tabs, the bar to place floor plans on a
//! sheet, and the sheet drawn on a canvas: the paper with its frame and title, and each placed
//! floor plan as the lines of its cut at its scale, which a drag moves over the paper. With the
//! dimension tool, two clicks on a floor plan (snapping to the ends of its lines) add a
//! dimension to that plan, shown wherever it is placed.

use super::sheet_select::{SheetDrag, PICKED};
use crate::app::{App, Message, FONT_BOLD};
use crate::document::{parse_elevation, Dimension, SectionKind, Sheet, A3_LANDSCAPE, PAPERS, SCALES};
use crate::drawing::Cut;
use crate::drawing2d::clip;
use crate::pen::{Line, Pen};
use crate::sheet_layout::{self, Item, Reach};
use crate::theme::Palette;
use iced::alignment;
use iced::keyboard;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use openaec_ui::design::a11y::action::button;
use iced::widget::{canvas as canvas_widget, container, row, text, Row};
use iced::{Center, Color, Element, Fill, Point, Rectangle, Size};
use openaec_ui::Language;
use std::sync::Arc;

/// Margin around the paper in the workspace (logical pixels).
pub const MARGIN: f32 = 24.0;
/// How high above the floor a camera set on a plan looks from (metres).
const EYE_HEIGHT: f64 = 1.6;
/// Space between a placed view's lines and its frame (paper metres).
pub const FRAME: f64 = 0.005;
/// How far a dimension line stands off the points it measures (paper metres).
pub(crate) const DIMENSION_OFFSET: f64 = 0.006;
/// How close the pointer must come to the end of a line to snap to it (logical pixels).
pub(crate) const SNAP: f32 = 8.0;
/// How close a click must come to a dimension line to pick it (logical pixels).
pub const PICK: f32 = 5.0;

/// The text field over the field of a title block that is typed into.
const TITLE_FIELD: &str = "sheet-title-field";
/// The blue of a field being typed into, and of what is selected in it.
const TYPED: Color = PICKED;

/// Puts the keys in that text field, with all it says selected: what is typed replaces it.
pub fn select_title_field() -> iced::Task<Message> {
    iced::widget::operation::focus(TITLE_FIELD).chain(iced::widget::operation::select_all(TITLE_FIELD))
}

/// A word as a label starts: with a capital.
fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

/// What can be picked on a sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetPick {
    Paper,
    /// A placed view (its index on the sheet).
    View(usize),
    /// A dimension: the placed view it shows on, its index in the floor plan.
    Dimension(usize, usize),
    /// A text: the placed view it shows on, its index in the view.
    Note(usize, usize),
    /// The title of a placed view.
    Title(usize),
    /// The title block with the frame around the drawing: one object.
    Block,
}

/// The booklet: every sheet of the document in one tab, one under the other.
#[derive(Debug, Default, Clone, Copy)]
pub struct Booklet {
    /// Its tab is open.
    pub open: bool,
    /// Its tab shows.
    pub shown: bool,
}

impl App {
    /// Shows the booklet in its tab, opening the tab the first time; the views on its sheets are
    /// cut first where they are not yet.
    pub fn show_booklet(&mut self) {
        let paths: Vec<String> = self.document.sheets().iter().map(|s| s.path.clone()).collect();
        for path in &paths {
            self.cut_placed_plans(path);
        }
        self.active_sheet = None; self.active_draft = None;
        self.active_schedule = None;
        self.active_doc_sheet = None;
        self.ifc.shown = false;
        self.docs.shown = false;
        self.load_view(None);
        self.booklet = Booklet { open: true, shown: true };
    }

    /// Closes the booklet's tab.
    pub(crate) fn close_booklet(&mut self) {
        self.booklet = Booklet::default();
    }

    /// Every sheet of the document as drawn for export, in their order; the views on them cut
    /// first where they are not yet.
    pub fn booklet_drawings(&mut self) -> Vec<crate::drawing2d::Drawing2d> {
        let paths: Vec<String> = self.document.sheets().iter().map(|s| s.path.clone()).collect();
        paths.iter().filter_map(|path| {
            let views: Vec<String> = self.document.sheet(path)?.views.iter().map(|v| v.plan.clone()).collect();
            for view in &views {
                self.cut_view(view);
            }
            crate::drawing2d::sheet_drawing_with_style(&self.document, &self.house, path, &|p| self.cuts.get(p).cloned(), &|p| self.view_datums(p), &|p, scale| self.view_rules_at(p, scale))
        }).collect()
    }

    /// Makes a sheet and shows it in its tab.
    pub fn new_sheet(&mut self, name: &str) {
        let path = self.document.add_sheet(name);
        self.open_doc_sheet(&path);
    }

    /// Shows a sheet of the document in its tab, opening the tab the first time.
    pub fn open_doc_sheet(&mut self, path: &str) {
        if self.document.sheet(path).is_none() {
            return;
        }
        if !self.open_doc_sheets.iter().any(|s| s == path) {
            self.open_doc_sheets.push(path.to_string());
        }
        self.active_sheet = None; self.active_draft = None;
        self.active_schedule = None;
        self.ifc.shown = false;
        self.docs.shown = false;
        self.booklet.shown = false;
        if self.active_doc_sheet.as_deref() != Some(path) {
            self.sheet_zoom = 1.;
            self.sheet_pan = [0.; 2];
            self.pick_on_sheet(None);
        }
        self.active_doc_sheet = Some(path.to_string());
        self.cut_placed_plans(path);
    }

    /// The floor plan of placed view `index` on the sheet shown.
    pub(crate) fn placed_plan(&self, index: usize) -> Option<String> {
        let sheet = self.document.sheet(self.active_doc_sheet.as_deref()?)?;
        Some(sheet.views.get(index)?.plan.clone())
    }

    /// Picks a placed view or a dimension on the sheet shown; a view's cut height can then be
    /// typed.
    pub fn pick_on_sheet(&mut self, pick: Option<SheetPick>) {
        self.reference_target = None;
        self.sheet_pick = pick;
        self.sheet_picks.clear();
        // (what is dragged from here is a step of its own)
        self.last_typing = None;
        if pick.is_some() {
            self.mark_pick = None;
            self.sel.set(None);
            self.selection_changed();
            self.side_tab = crate::app::SideTab::Properties;
        }
        self.cut_edit = match pick {
            Some(SheetPick::View(i)) => self.placed_plan(i).and_then(|plan| {
                if self.document.view_presentation(&plan)["schedule"].is_object() { return None; }
                let cut = self.document.plan(&plan)?.cut;
                Some((plan, format!("{cut:.3}")))
            }),
            _ => None,
        };
        if let Some(SheetPick::Note(i, k)) = pick {
            if let Some(note) = self.placed_plan(i).and_then(|v| self.document.view_notes(&v)?.get(k).cloned()) {
                self.note_text = note.text;
            }
        }
    }

    /// Removes what is picked: a view from the sheet, or a dimension from its floor plan.
    pub fn remove_picked(&mut self) {
        if self.remove_several_on_sheet() {
            return;
        }
        let Some(sheet) = self.active_doc_sheet.clone() else { return };
        match self.sheet_pick {
            Some(SheetPick::View(i)) => {
                self.document.remove_placed(&sheet, i);
            }
            Some(SheetPick::Dimension(i, k)) => {
                if let Some(plan) = self.placed_plan(i) {
                    self.document.remove_dimension(&plan, k);
                }
            }
            Some(SheetPick::Note(i, k)) => {
                if let Some(view) = self.placed_plan(i) {
                    self.document.remove_note(&view, k);
                }
            }
            // (its view stays, without a title)
            Some(SheetPick::Title(i)) => self.document.set_placed_title(&sheet, i, Some(false)),
            None | Some(SheetPick::Paper | SheetPick::Block) => return,
        }
        self.pick_on_sheet(None);
    }

    /// Uses the typed cut height for its floor plan: its drawing is cut again, and its tab's
    /// section box follows.
    pub fn apply_cut(&mut self) {
        let Some((plan, text)) = self.cut_edit.clone() else { return };
        let Some(cut) = parse_elevation(&text) else { return };
        if !self.document.set_cut(&plan, cut) {
            return;
        }
        self.view_changed(&plan);
        // the right pane shows the cut height in use
        if self.view_typing.as_ref().is_some_and(|(p, f, _)| *p == plan && *f == crate::app::ViewField::Cut) {
            self.view_typing = None;
        }
        self.cut_edit = Some((plan, format!("{cut:.3}")));
    }

    /// Closes a sheet's tab; when it showed, the sheet before it (or the view under it) shows.
    pub fn close_doc_sheet(&mut self, path: &str) {
        let Some(k) = self.open_doc_sheets.iter().position(|s| s == path) else { return };
        self.open_doc_sheets.remove(k);
        if self.active_doc_sheet.as_deref() == Some(path) {
            self.active_doc_sheet = k.checked_sub(1).or((!self.open_doc_sheets.is_empty()).then_some(0)).map(|i| self.open_doc_sheets[i].clone());
        }
    }

    /// Places a view on a sheet: in its middle, or when that would be over a view that lies there,
    /// in the nearest room beside it. A sheet with no room left gets it in the middle.
    pub fn place_on_sheet(&mut self, sheet: &str, plan: &str) {
        let Some(paper) = self.document.sheet(sheet).map(|s| s.paper) else { return };
        let Some(index) = self.place_view_at(sheet, plan, paper.map(|side| side / 2.0)) else { return };
        let views = self.document.sheet(sheet).map(|s| s.views.clone()).unwrap_or_default();
        let items = self.layout_items(&views.iter().map(|v| v.plan.clone()).collect::<Vec<_>>());
        let mut rooms: Vec<_> = views.iter().zip(&items).map(|(v, item)| item.room(v.scale, v.at)).collect();
        let own = rooms.remove(index);
        if !rooms.iter().any(|there| sheet_layout::overlap(*there, own)) {
            return;
        }
        if let Some(at) = sheet_layout::free(&items[index], views[index].scale, self.placement_area(paper), &rooms) {
            self.document.put_placed(sheet, index, at);
        }
    }

    pub fn place_pile_legend(&mut self, sheet: &str, name: &str) {
        if self.document.sheet(sheet).is_none() { return; }
        // The legend covers the whole project, so its placed views can share one definition.
        let existing = self.document.plans().iter()
            .find(|v| v.drawing.as_deref() == Some("pile-schedule"))
            .map(|v| v.path.clone());
        let path = existing.or_else(|| {
            let level = self.document.levels().first()?.path.clone();
            self.add_pile_legend(&level, name)
        });
        let Some(path) = path else { return };
        let Some(centre) = self.pile_legend_centre(sheet, &path) else { return };
        if let Some(index) = self.place_view_at(sheet, &path, centre) {
            self.pick_on_sheet(Some(SheetPick::View(index)));
        }
    }

    /// Places the general notes at the upper right of `sheet`: a table of what the model is made of
    /// and the lines typed under it. The sheets share one, so it is written once.
    pub fn place_general_notes(&mut self, sheet: &str, name: &str) {
        if self.document.sheet(sheet).is_none() { return; }
        let existing = self.document.plans().iter().find(|v| v.presentation["schedule"]["of"] == "notes").map(|v| v.path.clone());
        let path = existing.or_else(|| {
            let level = self.document.levels().first()?.path.clone();
            let path = self.document.add_plan_of(&level, crate::document::PlanKind::Floor, name)?;
            self.document.set_view_name(&path, name);
            self.document.set_view_presentation(&path, serde_json::json!({ "schedule": { "of": "notes", "level": level, "lines": [] }, "grids": false, "section_marks": false, "sheet_caption": false }));
            self.tag_plans();
            Some(path)
        });
        let Some(path) = path else { return };
        let Some(centre) = self.pile_legend_centre(sheet, &path) else { return };
        if let Some(index) = self.place_view_at(sheet, &path, centre) {
            self.pick_on_sheet(Some(SheetPick::View(index)));
        }
    }

    /// The schedules made of the modelled project: what each is of, and what it is called now (in
    /// the language of the program).
    fn made_schedules(&self) -> [(&'static str, &str); 5] {
        let m = &self.modeller;
        [("piles", &m.pile_schedule), ("caps", &m.cap_schedule), ("bars", &m.bar_schedule), ("bolts", &m.bolt_schedule), ("planks", &m.plank_schedule)].map(|(of, name)| (of, name.as_str()))
    }

    /// The schedule the table `shown` (the `schedule` of a view's presentation) lists: one made of
    /// the model by what it is of, another by its name.
    pub fn schedule_shown(&self, shown: &serde_json::Value) -> Option<&crate::model::Schedule> {
        if shown["of"] != "list" {
            return None;
        }
        let name = shown["made"].as_str().and_then(|made| self.made_schedules().into_iter().find(|(of, name)| *of == made && !name.is_empty())).map(|(_, name)| name).or_else(|| shown["name"].as_str())?;
        self.schedules.iter().find(|s| s.name == name)
    }

    /// The names of the schedules that can be placed on `sheet`: those that list something and do
    /// not stand on it.
    pub fn schedules_to_place(&self, sheet: &crate::document::Sheet) -> Vec<String> {
        let there: Vec<&str> = sheet.views.iter().filter_map(|v| self.schedule_shown(&self.document.view_presentation(&v.plan)["schedule"])).map(|s| s.name.as_str()).collect();
        self.schedules.iter().filter(|s| !s.rows.is_empty() && !s.columns.is_empty() && !there.contains(&s.name.as_str())).map(|s| s.name.clone()).collect()
    }

    /// Places the schedule `name` at the upper right of `sheet` as a table that follows it. The
    /// sheets share one, as they share a legend.
    pub fn place_schedule(&mut self, sheet: &str, name: &str) {
        if self.document.sheet(sheet).is_none() || !self.schedules.iter().any(|s| s.name == name) { return; }
        let existing = self.document.plans().iter().find(|v| self.schedule_shown(&v.presentation["schedule"]).is_some_and(|s| s.name == name)).map(|v| v.path.clone());
        let path = existing.or_else(|| {
            let made = self.made_schedules().into_iter().find(|(_, own)| *own == name).map(|(of, _)| of);
            let level = self.document.levels().first()?.path.clone();
            let path = self.document.add_plan_of(&level, crate::document::PlanKind::Floor, name)?;
            self.document.set_view_name(&path, name);
            self.document.set_view_presentation(&path, serde_json::json!({ "schedule": { "of": "list", "name": name, "made": made }, "grids": false, "section_marks": false, "sheet_caption": false }));
            self.tag_plans();
            Some(path)
        });
        let Some(path) = path else { return };
        let Some(centre) = self.pile_legend_centre(sheet, &path) else { return };
        if let Some(index) = self.place_view_at(sheet, &path, centre) {
            self.pick_on_sheet(Some(SheetPick::View(index)));
        }
    }

    /// Own line `k` of the general notes `view` says `text`; an empty one is taken out, and one
    /// past the last is a new one.
    pub fn set_general_note(&mut self, view: &str, k: usize, text: String) {
        let mut all = self.document.view_presentation(view)["schedule"].clone();
        let Some(lines) = all["lines"].as_array_mut() else { return };
        match (k < lines.len(), text.is_empty()) {
            (true, true) => { lines.remove(k); }
            (true, false) => lines[k] = text.into(),
            (false, true) => return,
            (false, false) => lines.push(text.into()),
        }
        self.present(view, "schedule", all);
        self.tag_plans();
    }

    /// Centre for placing a legend with 15 mm between its actual crop and the upper and right sheet edges.
    pub fn pile_legend_centre(&self, sheet: &str, legend: &str) -> Option<[f64; 2]> {
        let paper = self.document.sheet(sheet)?.paper;
        let plan = self.document.plan(legend)?;
        let (lo, hi) = plan.crop?;
        Some(std::array::from_fn(|i| paper[i] - 0.015 - (hi[i] - lo[i]) / (2.0 * plan.scale)))
    }

    /// The offset of a cropped drawing's visible centre from its placement anchor, in model metres.
    pub fn crop_offset(&self, path: &str) -> [f64; 2] {
        let Some((_, Some((lo, hi)))) = self.document.view_marks(path) else { return [0.0; 2] };
        let bounds = self.cuts.get(path).and_then(|c| c.extent);
        let origin = self.document.view_origin(path).or_else(|| bounds.map(|(a, b)| [(a[0] + b[0]) as f64 / 2.0, (a[1] + b[1]) as f64 / 2.0])).unwrap_or_default();
        [(lo[0] + hi[0]) / 2.0 - origin[0], (lo[1] + hi[1]) / 2.0 - origin[1]]
    }

    pub(crate) fn place_view_at(&mut self, sheet: &str, path: &str, centre: [f64; 2]) -> Option<usize> {
        let index = self.document.place_plan(sheet, path)?;
        self.cut_view(path);
        let delta = self.crop_offset(path);
        let scale = self.document.sheet(sheet)?.views[index].scale;
        self.document.put_placed(sheet, index, [centre[0] - delta[0] / scale, centre[1] - delta[1] / scale]);
        // its name goes under the dimension lines that run below it, as when the sheet is arranged
        self.drop_title(sheet, index);
        Some(index)
    }

    /// Puts the name of placed view `index` under all that stands around the view. A caption with
    /// a place of its own stays there.
    fn drop_title(&mut self, sheet: &str, index: usize) {
        let Some(view) = self.document.sheet(sheet).and_then(|s| s.views.get(index)).cloned() else { return };
        if self.document.placed_title_words(&view).1.is_none() {
            let item = self.layout_items(std::slice::from_ref(&view.plan)).remove(0);
            self.document.move_placed_title(sheet, index, [0.0, -item.name_drop(view.scale)]);
        }
    }

    /// Rescaling keeps the visible centre fixed, including crops far from their model origin.
    pub fn scale_placed_view(&mut self, sheet: &str, index: usize, scale: f64) {
        let Some(view) = self.document.sheet(sheet).and_then(|s| s.views.get(index)) else { return };
        let delta = self.crop_offset(&view.plan);
        let at = view.at;
        let old = view.scale;
        let (path, offset) = (view.plan.clone(), view.title_offset);
        // a name nobody moved keeps under what stands around the view
        let untouched = (offset[1] + self.layout_items(std::slice::from_ref(&path))[0].name_drop(old)).abs() < 1e-6 && offset[0] == 0.0;
        if self.document.set_scale(sheet, index, scale) {
            let factor = 1.0 / old - 1.0 / scale;
            self.document.put_placed(sheet, index, [at[0] + delta[0] * factor, at[1] + delta[1] * factor]);
            if untouched {
                self.drop_title(sheet, index);
            }
            self.follow_sheet_scale(sheet);
        }
    }

    /// The views that stand on sheet `path` and on no other take the scale they have there: their
    /// texts and dimensions are sized for the paper they are printed on.
    fn follow_sheet_scale(&mut self, path: &str) {
        let Some(sheet) = self.document.sheet(path) else { return };
        let placed = |plan: &str| self.document.sheets().iter().flat_map(|s| &s.views).filter(|v| v.plan == plan).count();
        let follow: Vec<(String, f64)> = sheet.views.iter().filter(|v| placed(&v.plan) == 1 && self.document.view_scale(&v.plan).is_some_and(|s| s != v.scale)).map(|v| (v.plan.clone(), v.scale)).collect();
        if follow.is_empty() {
            return;
        }
        for (view, scale) in &follow {
            self.document.set_view_scale(view, *scale);
        }
        self.tag_plans();
        for (view, _) in &follow {
            self.refresh_discipline(view);
        }
    }

    /// Takes a view from the Views list: while a sheet shows, it is cut now, so the sheet can
    /// show its frame under the pointer.
    pub fn grab_view(&mut self, view: Arc<str>) {
        if self.active_doc_sheet.is_some() {
            self.cut_view(&view);
        }
        self.dragging_view = Some(view);
    }

    /// Places a view let go over the sheet shown with its middle at `at` (paper), and picks it.
    pub fn drop_on_sheet(&mut self, view: &str, at: [f64; 2]) {
        self.dragging_view = None;
        let Some(sheet) = self.active_doc_sheet.clone() else { return };
        let Some(i) = self.place_view_at(&sheet, view, at) else { return };
        self.pick_on_sheet(Some(SheetPick::View(i)));
    }

    /// Cuts the views on a sheet that are not cut yet: a floor plan at its cut height, through
    /// its own layers.
    pub fn cut_placed_plans(&mut self, sheet: &str) {
        let Some(sheet) = self.document.sheet(sheet) else { return };
        let plans: Vec<String> = sheet.views.iter().map(|v| v.plan.clone()).collect();
        self.cut_sheet_views(plans);
    }

    /// Cuts a view when it is not cut yet: a floor plan at its cut height, a section or
    /// elevation along its line, through its own layers.
    pub fn cut_view(&mut self, path: &str) {
        if self.cuts.contains_key(path) {
            return;
        }
        if let Some(job) = self.cut_job(path) {
            self.cuts.insert(path.to_string(), Arc::new(job.run()));
            self.refresh_colour_scheme(path);
        }
    }

    /// What cutting a view takes (see `precut`): what it cuts through and what it leaves out or
    /// draws in halftone; `None` for a path that is no view.
    pub fn cut_job(&mut self, path: &str) -> Option<crate::app::precut::CutJob> {
        use crate::app::precut::{CutJob, CutKind};
        let model = self.model.clone()?;
        let data = self.document.view_presentation(path);
        if data["legend"].is_object() || data["schedule"].is_object() { return None; }
        let mut layers = self.view_visibility(path);
        // Pile heads are projected independently of the cut depth on these plans.
        if self.document.plan(path).is_some_and(|plan| plan.pile_symbols && plan.kind.structural()) {
            for (shown, layer) in layers.iter_mut().zip(&model.layers) {
                if layer.name == "IfcPile" { *shown = false; }
            }
        }
        // the elements hidden in the view, by the unit of a triangle's first vertex
        let mut units = self.document.view_hidden(path).map(|h| self.hidden_units(h)).unwrap_or_default();
        // a structural plan leaves out what carries nothing
        if self.is_structural_plan(Some(path)) {
            let left_out = self.non_structural_units();
            units.resize(left_out.len().max(units.len()), false);
            for (u, out) in units.iter_mut().zip(left_out.iter()) {
                *u |= *out;
            }
        }
        // the view's phase and phase filter: what it leaves out, and what it draws in halftone
        let mut halftone: Vec<bool> = Vec::new();
        let phasing = &model.project.phasing;
        if let (true, Some(index)) = (phasing.applies(path), self.explode_index.as_deref()) {
            units.resize(index.len().max(units.len()), false);
            halftone.resize(index.len(), false);
            for unit in 1..index.len() {
                let Some(crate::explode::UnitOwner::Element(id)) = index.owner(unit) else { continue };
                match phasing.look(path, id) {
                    crate::phasing::Look::Hidden => units[unit] = true,
                    crate::phasing::Look::Halftone => halftone[unit] = true,
                    crate::phasing::Look::Normal => {}
                }
            }
        }
        // what the view leaves out because the element's family shows none of its solids as the
        // view looks at it
        if let (Some(off), Some(index)) = (model.project.switched_off.get(path), self.explode_index.as_deref()) {
            units.resize(index.len().max(units.len()), false);
            for unit in 1..index.len() {
                if matches!(index.owner(unit), Some(crate::explode::UnitOwner::Element(id)) if off.contains(&id)) {
                    units[unit] = true;
                }
            }
        }
        // what the view's filters draw in halftone
        let mut looks = model.project.looks.get(path).cloned();
        // its drawing template: under what the file's own filters say
        let (mut templated, mut left_out) = self.template_looks(path, self.document.view_scale(path).unwrap_or(crate::document::SHEET_SCALE));
        if !templated.is_empty() {
            for (id, look) in looks.iter().flat_map(|l| l.iter()) {
                let under = templated.remove(id).unwrap_or_default();
                templated.insert(*id, look.clone().over(&under));
            }
            looks = Some(Arc::new(templated));
        }
        // what the view says itself of a class stands over both
        let own = crate::drawing::view_look::ClassLook::all(self.document.view_presentation(path));
        if !own.is_empty() {
            let mut all = looks.as_deref().cloned().unwrap_or_default();
            let mut seen = std::collections::HashSet::new();
            for layer in &model.layers {
                let own = own.get(crate::app::drawings::templates::class_of(&layer.name));
                for &(id, _, _) in &layer.elements {
                    // (an element on two layers is drawn as on its own one, the first)
                    if seen.insert(id) {
                        if let Some(own) = own {
                            own.put(all.entry(id).or_default());
                        }
                    }
                }
            }
            looks = Some(Arc::new(all));
        }
        // the phase it stands in: what is not there, what stays and what goes
        let phased = self.phase_looks(path);
        if !phased.is_empty() {
            use crate::document::phases::{PhaseLook, DEMOLISHED};
            let mut all = looks.as_deref().cloned().unwrap_or_default();
            for (id, how) in phased {
                match how {
                    PhaseLook::Hidden => left_out.push(id),
                    PhaseLook::Faint => all.entry(id).or_default().halftone = true,
                    PhaseLook::Goes => {
                        let look = all.entry(id).or_default();
                        (look.color, look.cut_line.color, look.seen_line.color) = (Some(DEMOLISHED), Some(DEMOLISHED), Some(DEMOLISHED));
                    }
                    PhaseLook::Plain => {}
                }
            }
            looks = Some(Arc::new(all));
        }
        if let (false, Some(index)) = (left_out.is_empty(), self.explode_index.as_deref()) {
            let left_out: std::collections::HashSet<u64> = left_out.into_iter().collect();
            units.resize(index.len().max(units.len()), false);
            for unit in 1..index.len() {
                units[unit] |= matches!(index.owner(unit), Some(crate::explode::UnitOwner::Element(id)) if left_out.contains(&id));
            }
        }
        if let (Some(looks), Some(index)) = (looks.as_ref().filter(|l| l.values().any(|l| l.halftone)), self.explode_index.as_deref()) {
            halftone.resize(index.len().max(halftone.len()), false);
            for unit in 1..index.len() {
                if matches!(index.owner(unit), Some(crate::explode::UnitOwner::Element(id)) if looks.get(&id).is_some_and(|l| l.halftone)) {
                    halftone[unit] = true;
                }
            }
        }
        // the floors laid of parts, that a structural plan looks through
        let mut laid = Vec::new();
        if let (true, Some(index)) = (self.document.plan(path).is_some_and(|p| p.kind == crate::document::PlanKind::Structural), self.explode_index.as_deref()) {
            laid.resize(index.len(), false);
            for unit in 1..index.len() {
                let Some(crate::explode::UnitOwner::Element(id)) = index.owner(unit) else { continue };
                let key = model.keys.get(&id);
                let own = self.models.get(key.map_or(0, |k| k.model as usize)).is_none_or(|entry| Some(entry.model.id) == self.modeller.shown);
                laid[unit] = own && self.modeller.model.get(bim_core::ElementId(key.map_or(id, |k| k.source))).is_some_and(|e| matches!(&e.shape, bim_core::Shape::System(s) if s.lies()));
            }
        }
        let spans = self.document.plan(path).is_some_and(|p| p.kind == crate::document::PlanKind::Structural) && self.document.view_presentation(path)["floor_names"] == "span";
        if let (true, Some(index)) = (spans, self.explode_index.as_deref()) {
            let modelled = &self.modeller.model;
            let floor = |id| modelled.get(id).is_some_and(|e| matches!(&e.shape, bim_core::Shape::System(s) if s.lies()));
            let joints: std::collections::HashSet<u64> = modelled.iter().filter(|e| matches!(&e.shape, bim_core::Shape::Connection(c) if c.members().any(floor))).map(|e| e.id.0).collect();
            units.resize(index.len().max(units.len()), false);
            for unit in 1..index.len() {
                let Some(crate::explode::UnitOwner::Element(id)) = index.owner(unit) else { continue };
                let key = model.keys.get(&id);
                let own = self.models.get(key.map_or(0, |k| k.model as usize)).is_none_or(|entry| Some(entry.model.id) == self.modeller.shown);
                units[unit] |= own && joints.contains(&key.map_or(id, |k| k.source));
            }
        }
        let kind = if let Some(s) = self.document.section(path) {
            if s.is_isometric() { CutKind::Isometric(Box::new(s.clone())) } else { CutKind::Section(s.plane()) }
        } else {
            let view = self.document.plan(path)?;
            let (low, high) = self.document.plan_range(view)?;
            CutKind::Plan { kind: view.kind, low, high }
        };
        let mut axes = Vec::new();
        if let (Some(source), Some(index)) = (self.modeller.shown, self.explode_index.as_ref()) {
            units.resize(index.len().max(units.len()), false);
            for (layer_index, layer) in model.layers.iter().enumerate().filter(|(i, l)| layers[*i] && crate::app::layers::holds_bars(&l.name)) {
                for &(id, first, _) in &layer.elements {
                    let Some(&vertex) = layer.indices.get(first as usize) else { continue };
                    let unit = index.unit(layer_index, vertex);
                    if units[unit] { continue; }
                    let key = model.keys.get(&id);
                    let slot = key.map_or(0, |k| k.model as usize);
                    if self.models.get(slot).is_none_or(|entry| entry.model.id != source) { continue; }
                    // (a loose bar: what carries its bars in its concrete is cut as concrete)
                    let Some(element) = self.modeller.model.get(bim_core::ElementId(key.map_or(id, |k| k.source))).filter(|e| e.class() == bim_core::reinforcement::BAR_CLASS) else { continue };
                    let bim_core::Shape::Linear(bar) = element.shape_in_project(&self.modeller.model.grid) else { continue };
                    let shift = model.origins.get(slot).map_or(glam::DVec3::ZERO, |o| o.shift);
                    axes.push([bar.start + shift, bar.end + shift]);
                    units[unit] = true;
                }
            }
        }
        let scale = self.document.view_scale(path).unwrap_or(crate::document::SHEET_SCALE);
        // the modelled elements hidden in the view: their bars are too
        let slot = self.models.iter().position(|m| Some(m.model.id) == self.modeller.shown).unwrap_or(0) as u32;
        // (of what kinds of elements the layer with their bars is off)
        let switched = |on: bool| model.layers.iter().zip(&layers).filter(move |(l, shown)| **shown == on && crate::app::layers::holds_bars(&l.name)).map(|(l, _)| crate::app::layer_group(&l.name).0);
        let kinds: Vec<&str> = switched(false).flatten().filter_map(|group| group.rsplit(" / ").next()).collect();
        let without = |app: &App| -> std::collections::HashSet<u64> {
            let of_kinds = app.modeller.model.iter().filter(|e| !kinds.is_empty() && kinds.contains(&e.class())).map(|e| e.id.0);
            app.document.view_hidden(path).into_iter().flat_map(|h| h.iter()).filter_map(|k| match k {
                crate::units::UnitKey::Element(k) if k.model == slot => Some(k.source),
                _ => None,
            }).chain(of_kinds).collect()
        };
        let style = &self.document.view_presentation(path)["drawingStyle"];
        let solid = serde_json::from_value(style["solid"].clone()).ok();
        let dots = style["dots"] == true;
        let one_piece = style["one_piece"] == true;
        // (what the view fills or joins itself stands over the detail its template asks)
        let detail = self.view_detail(path).filter(|_| style["solid"].is_null() && style["one_piece"].is_null());
        let whole = detail.map_or(crate::hatching::Whole::Parts, Into::into);
        // (every layer with bars switched off in the view: no signs of them)
        let off = style["bars"] == false || (switched(false).next().is_some() && switched(true).next().is_none());
        let bars = if off { Default::default() } else { self.element_bars(path, &without(self), scale) };
        let signs = match &kind {
            _ if off => Default::default(),
            &CutKind::Section(plane) => self.rebar_signs_without(plane, &without(self)),
            // an isometric view shows every bar as a line, through the concrete
            CutKind::Isometric(view) => {
                let without = without(self);
                let shift = model.origins.get(slot as usize).map_or(glam::DVec3::ZERO, |o| o.shift);
                let seen = |p: glam::DVec3| view.seen((p + shift).to_array()).map(|v| v as f32);
                let lines = self.rebar_lines(None).into_iter().filter(|(id, _)| !without.contains(id)).map(|(_, l)| [seen(l.a), seen(l.b)])
                    .filter(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-4).collect();
                crate::drawing::Signs { lines, ..Default::default() }
            }
            // a plan shows the bars its cut goes through, and those it looks down on, when asked to
            &CutKind::Plan { kind, low, high } if style["bars"] == true && !kind.looks_up() => {
                let shift = model.origins.get(slot as usize).map_or(glam::DVec3::ZERO, |o| o.shift);
                self.rebar_signs_in_plan(low, high, shift, &without(self))
            }
            CutKind::Plan { .. } => Default::default(),
        };
        Some(CutJob { axes, model, layers, units, halftone, laid, index: self.explode_index.clone(), kind, scale, joints: !spans, solid, dots, one_piece, whole, looks, signs, bars })
    }

    /// The drawings of views as the sheet layout takes them (`crate::sheet_layout`): the crop, or
    /// else the whole cut, with the points its dimensions measure, around the middle of the
    /// whole cut (the point a placed view's place stands for). Views not cut yet are cut first.
    pub fn layout_items(&mut self, views: &[String]) -> Vec<Item> {
        for view in views {
            self.cut_view(view);
        }
        views
            .iter()
            .map(|view| {
                let extent = self.cuts.get(view).and_then(|c| c.extent).map(|(lo, hi)| (lo.map(f64::from), hi.map(f64::from)));
                let middle = self.document.view_origin(view).or_else(|| extent.map(|(lo, hi)| [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0])).unwrap_or_default();
                let marks = self.document.view_marks(view);
                let (mut lo, mut hi) = match (marks.and_then(|(_, crop)| crop), extent) {
                    (Some(crop), _) => crop,
                    (None, Some(extent)) => extent,
                    (None, None) => ([middle[0] - 2.0, middle[1] - 1.5], [middle[0] + 2.0, middle[1] + 1.5]),
                };
                for d in self.document.view_dimensions(view) {
                    for p in [d.from, d.to] {
                        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
                    }
                }
                let from_middle = |p: [f64; 2]| [p[0] - middle[0], p[1] - middle[1]];
                let foot = match (marks.and_then(|(_, crop)| crop), extent) {
                    (Some((low, _)), _) | (None, Some((low, _))) => low[1],
                    (None, None) => lo[1],
                };
                let sized_at = self.keeps_its_size(view).then(|| self.document.view_scale(view)).flatten();
                let mut item = Item { foot: foot - middle[1], sized_at, ..Item::new(from_middle(lo), from_middle(hi)) };
                item.reaches = self.view_reaches(view).into_iter().map(|r| Reach { at: from_middle(r.at), ..r }).collect();
                item
            })
            .collect()
    }

    /// Whether a view is a table, which is as large on paper at every scale.
    fn keeps_its_size(&self, view: &str) -> bool {
        self.document.view_is_schedule(view) || (self.document.view_presentation(view)["schedule"]["of"].is_string() && !self.is_workshop_view(view))
    }

    /// What stands around a view at a size of its own on paper, in the view's own coordinates: its
    /// grid bubbles and the names of its levels, its dimension lines with their figures, and the
    /// ends of the section lines on it.
    fn view_reaches(&self, view: &str) -> Vec<Reach> {
        // the figure on a dimension line, and the letter at the end of a section line
        const FIGURE: f64 = 0.005;
        const LETTER: f64 = 0.012;
        let mut reaches: Vec<Reach> = self.view_datums(view).iter().flat_map(|d| d.reaches(&|z| self.document.level_label(z))).collect();
        for d in self.document.view_dimensions(view) {
            for (_, [a, b]) in d.intervals() {
                let run = (b[0] - a[0]).hypot(b[1] - a[1]);
                if run <= 0.0 {
                    continue;
                }
                // its line lies to the left of the way it runs
                let off = [-(b[1] - a[1]) / run * d.paper_offset(), (b[0] - a[0]) / run * d.paper_offset()];
                let paper = [FIGURE - off[0], FIGURE - off[1], FIGURE + off[0], FIGURE + off[1]];
                reaches.extend([a, b].map(|at| Reach { at, paper }));
            }
        }
        for (_, a, b) in crate::drawing2d::plan_sections(&self.document, view) {
            reaches.extend([a, b].map(|at| Reach { at, paper: [LETTER; 4] }));
        }
        reaches
    }

    /// Puts view `index` of a sheet where the layout has it, its name under all that stands
    /// around it. A caption with a place of its own stays there.
    fn put_item(&mut self, sheet: &str, index: usize, scale: f64, at: [f64; 2], item: &Item) {
        self.document.set_scale(sheet, index, scale);
        self.document.put_placed(sheet, index, at);
        let own = self.document.sheet(sheet).and_then(|s| s.views.get(index)).is_some_and(|v| self.document.placed_title_words(v).1.is_some());
        if !own {
            self.document.move_placed_title(sheet, index, [0.0, -item.name_drop(scale)]);
        }
    }

    pub(crate) fn placement_area(&self, paper: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let (mut lo, hi) = sheet_layout::area(paper);
        lo[1] = lo[1].max(crate::title_block::reserved_bottom(paper, &self.house));
        (lo, hi)
    }

    /// Lays the views of a sheet out: one scale for all, the largest drawing at which they fit,
    /// in rows, centred on the paper.
    pub fn arrange_sheet(&mut self, path: &str) {
        let Some(sheet) = self.document.sheet(path) else { return };
        let paper = sheet.paper;
        let views: Vec<String> = sheet.views.iter().map(|v| v.plan.clone()).collect();
        if views.is_empty() {
            return;
        }
        let items = self.layout_items(&views);
        let (scale, places) = sheet_layout::arrange(&items, self.placement_area(paper), &SCALES);
        for (i, at) in places.into_iter().enumerate() {
            self.put_item(path, i, scale, at, &items[i]);
        }
        self.follow_sheet_scale(path);
    }

    /// The views on no sheet yet: the floor plans from the lowest level up, then the sections
    /// and elevations as they were made.
    pub(crate) fn unplaced_views(&self) -> (Vec<String>, Vec<String>) {
        let placed: std::collections::HashSet<&str> = self.document.sheets().iter().flat_map(|s| s.views.iter().map(|v| v.plan.as_str())).collect();
        let mut plans: Vec<&crate::document::PlanView> = self.document.plans().iter().filter(|p| !placed.contains(p.path.as_str())).collect();
        let elevation = |p: &crate::document::PlanView| self.document.level(&p.level).map_or(f64::INFINITY, |l| l.elevation);
        plans.sort_by(|a, b| elevation(a).total_cmp(&elevation(b)).then_with(|| a.name.cmp(&b.name)));
        let plans = plans.into_iter().map(|p| p.path.clone()).collect();
        let sections = self.document.sections().iter().map(|s| s.path.clone()).filter(|s| !placed.contains(s.as_str())).collect();
        (plans, sections)
    }

    /// Puts the views that are on no sheet on new A3 sheets, the floor plans on sheets named
    /// `names[0]`, the sections and elevations on sheets named `names[1]`: per kind one scale,
    /// as many on a sheet as fit; the first new sheet shows.
    pub fn fill_sheets(&mut self, names: [&str; 2]) {
        let (plans, sections) = self.unplaced_views();
        let mut first = None;
        for (name, views) in [(names[0], plans), (names[1], sections)] {
            if views.is_empty() {
                continue;
            }
            let items = self.layout_items(&views);
            let (scale, sheets) = sheet_layout::fill(&items, self.placement_area(A3_LANDSCAPE), &SCALES);
            for group in sheets {
                let sheet = self.document.add_sheet(name);
                first.get_or_insert_with(|| sheet.clone());
                for (k, at) in group {
                    if let Some(i) = self.document.place_plan(&sheet, &views[k]) {
                        self.put_item(&sheet, i, scale, at, &items[k]);
                    }
                }
            }
        }
        if let Some(sheet) = first {
            self.open_doc_sheet(&sheet);
        }
    }

    /// Makes the four elevations of the model: 2 m outside it, each looking at it across its
    /// whole depth, and opens the first.
    pub fn make_elevations(&mut self, names: [&str; 4]) {
        let Some(b) = self.world_bounds() else { return };
        let ([x0, y0, _], [x1, y1, _]) = (b.min.map(f64::from), b.max.map(f64::from));
        let m = 2.0;
        let depth = (x1 - x0).max(y1 - y0) + 2.0 * m;
        // from the north looking south, from the east looking west, ..: the line runs so that
        // its left is the model
        let lines = [([x1, y1 + m], [x0, y1 + m]), ([x1 + m, y0], [x1 + m, y1]), ([x0, y0 - m], [x1, y0 - m]), ([x0 - m, y1], [x0 - m, y0])];
        let mut first = None;
        for (name, (from, to)) in names.iter().zip(lines) {
            if let Some(path) = self.document.add_section_of(SectionKind::Elevation, name, from, to, depth) {
                self.view_made(&path);
                first.get_or_insert(path);
            }
        }
        if let Some(path) = first {
            self.open_plan(&path);
        }
    }

    /// Makes and opens a 3D view in perspective from a person's eyes at `from` on the plan shown,
    /// looking level to `to`.
    pub fn new_camera(&mut self, from: [f64; 2], to: [f64; 2]) {
        if (to[0] - from[0]).hypot(to[1] - from[1]) < 0.1 {
            return;
        }
        let shown = self.shown_view().and_then(|v| self.document.plan(v)).map(|p| p.level.clone());
        let floor = shown.and_then(|l| self.document.level(&l)).or_else(|| self.document.levels().iter().find(|l| l.elevation >= 0.0)).map_or(0.0, |l| l.elevation);
        let at = |p: [f64; 2]| [p[0], p[1], floor + EYE_HEIGHT];
        let name = self.document.next_view_3d_name(crate::app::generated_language().text("Camera", "Camera"));
        let camera = crate::document::Camera3d { eye: at(from), target: at(to), perspective: true, fov: 60.0 };
        let path = self.document.add_view_3d(&name, camera, None, Default::default(), Default::default());
        self.open_plan(&path);
    }

    /// Makes and opens a view that depends on the one shown: a part of it, to be cropped.
    pub fn new_dependent_view(&mut self) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        if let Some(path) = self.document.add_dependent_view(&view, crate::app::generated_language().text("deel", "part")) {
            self.tag_plans();
            self.open_plan(&path);
        }
    }

    /// What was changed on a view goes to the views it shares its marks and look with.
    pub fn share_dependent_views(&mut self) {
        let changed = self.document.share_dependents();
        if !changed.is_empty() {
            self.cut_epoch += 1;
        }
        for (view, _) in changed.iter().filter(|(_, cut)| *cut) {
            self.cut_again(view);
        }
    }

    /// Makes a section along a line drawn on a floor plan, looking to its left as far as the
    /// model reaches, and opens it.
    pub fn new_section(&mut self, from: [f64; 2], to: [f64; 2], word: &str) {
        let depth = self.world_bounds().map_or(100.0, |b| f64::from((b.max[0] - b.min[0]).hypot(b.max[1] - b.min[1]))).max(1.0);
        let name = self.document.next_section_name(word);
        if let Some(path) = self.document.add_section(&name, from, to, depth) {
            self.view_made(&path);
            self.open_plan(&path);
        }
    }

    /// The sheet shown, as its canvas draws it.
    pub fn paper_drawing(&self, p: Palette, l: Language) -> Option<PaperDrawing> {
        self.paper_drawing_of(self.active_doc_sheet.as_ref()?, p, l)
    }

    /// Sheet `path` as its canvas draws it, with the tools and picks of the sheet's tab.
    pub(crate) fn paper_drawing_of(&self, path: &str, p: Palette, l: Language) -> Option<PaperDrawing> {
        let sheet = self.document.sheet(path)?;
        let placed = sheet
            .views
            .iter()
            .map(|v| {
                let marks = self.document.view_marks(&v.plan);
                Placed {
                    name: self.document.view_name(&v.plan).unwrap_or_default().to_string(),
                    plan: Arc::from(v.plan.as_str()),
                    cut: self.cuts.get(&v.plan).filter(|_| !self.document.view_presentation(&v.plan)["legend"].is_object()).cloned(),
                    origin: self.document.view_origin(&v.plan),
                    fills: crate::drawing2d::view_polygons(&self.document, &v.plan),
                    image: self.document.plan(&v.plan).and_then(|p| p.orthophoto.as_ref()).and_then(|p| p.image.placed(marks.and_then(|(_, c)| c), |q| q))
                        .or_else(|| self.cuts.get(&v.plan)?.shade.as_ref()?.placed(marks.and_then(|(_, c)| c), |q| q)),
                    images: self.document.view_images(&v.plan).iter().filter_map(|i| i.placed(marks.and_then(|(_, c)| c), |q| q)).collect(),
                    dimensions: self.document.view_dimensions(&v.plan).to_vec(),
                    notes: self.document.view_notes(&v.plan).unwrap_or(&[]).iter().chain(self.document.view_tags(&v.plan)).cloned().collect(),
                    pens: self.document.detail_pens(&v.plan),
                    lines: self.document.view_lines(&v.plan).iter().chain(self.document.view_symbols(&v.plan)).copied().collect(),
                    crop: marks.and_then(|(_, c)| c),
                    art: crate::signs::art(&self.document, &v.plan, v.scale, &self.view_datums(&v.plan)),
                    marks_crop: self.document.marks_crop(&v.plan),
                    datums: if crate::signs::has_look(&self.document, &v.plan) { Vec::new() } else { self.view_datums(&v.plan) },
                    frame: if self.cuts.get(&v.plan).is_some_and(|c| crate::drawing::drawn(c).next().is_some()) { self.document.view_has_sheet_frame(&v.plan) } else { self.document.view_has_sheet_caption(&v.plan) },
                    caption: self.document.placed_view_has_title(v),
                    title: self.document.placed_caption(v),
                    title_type: self.document.view_title_type_of(v).clone(),
                    title_words: self.document.placed_title_words(v),
                    schedule: self.document.view_presentation(&v.plan)["schedule"].is_object(),
                    shapes: self.document.view_shapes(&v.plan).to_vec(),
                    is_plan: self.document.plan(&v.plan).is_some(),
                    clears_texts: self.document.clears_texts(&v.plan),
                    sections: crate::drawing2d::plan_sections(&self.document, &v.plan),
                    rules: self.view_rules_at(&v.plan, v.scale),
                }
            })
            .collect();
        let carrying = self.dragging_view.as_ref().and_then(|v| {
            let name = self.document.view_name(v)?.to_string();
            Some((v.clone(), name, self.cuts.get(&**v).and_then(|c| c.extent)))
        });
        Some(PaperDrawing {
            zoom: self.sheet_zoom,
            pan: self.sheet_pan,
            block: crate::title_block::title_block(&self.document, sheet, &self.house),
            typing: self.title_typing.as_ref().filter(|(at, ..)| **at == *path).map(|(_, field, _)| *field),
            sheet: sheet.clone(),
            styles: self.document.dimension_styles().to_vec(),
            placed,
            palette: p,
            key: Arc::from(path),
            tool: self.dimension_tool,
            reference_pick: match (self.sheet_pick, &self.reference_target) {
                (Some(SheetPick::Dimension(i, k)), Some((path, index)))
                    if k == *index && sheet.views.get(i).is_some_and(|v| v.plan == path.as_ref()) => Some((i, k)),
                _ => None,
            },
            section_tool: self.section_tool,
            word: l.text("Doorsnede", "Section"),
            pick: self.sheet_pick,
            picks: if self.active_doc_sheet.as_deref() == Some(path) { self.picked_on_sheet() } else { Vec::new() },
            adds: self.modifiers.shift() || self.modifiers.command(),
            empty: l.text("niets gesneden", "nothing cut").to_string(),
            carrying,
            noting: self.note_tool.then(|| self.note_to_place(l)),
            booklet: false,
        })
    }

    /// Sheet `path` as a page of the booklet: whole, without the tools of a sheet's tab.
    pub fn booklet_page(&self, path: &str, p: Palette, l: Language) -> Option<PaperDrawing> {
        let mut drawing = self.paper_drawing_of(path, p, l)?;
        drawing.zoom = 1.0;
        drawing.pan = [0.0; 2];
        drawing.tool = false;
        drawing.section_tool = false;
        drawing.reference_pick = None;
        drawing.pick = None;
        drawing.picks.clear();
        drawing.carrying = None;
        drawing.noting = None;
        drawing.booklet = true;
        Some(drawing)
    }

    /// The workspace of a sheet's tab: the sheet alone. Everything of the sheet, and what a tool
    /// on waits for, is in the right pane (see [`App::sheet_properties`]) and in the ribbon.
    pub fn doc_sheet_workspace(&self, p: Palette, l: Language) -> Option<Element<'_, Message>> {
        if self.booklet.shown {
            return Some(self.booklet_workspace(p, l));
        }
        let path = self.active_doc_sheet.as_ref()?;
        self.document.sheet(path)?;
        let mut drawing = self.paper_drawing(p, l)?;
        // what the agents still have to place
        if self.crew.busy() {
            let there: Vec<bool> = (0..drawing.placed.len()).map(|i| self.crew.placed_shown(path, i)).collect();
            let (mut a, mut b) = (there.iter(), there.iter());
            drawing.placed.retain(|_| a.next().copied().unwrap_or(true));
            drawing.sheet.views.retain(|_| b.next().copied().unwrap_or(true));
        }
        let agents = self.crew_overlay().map(|o| canvas_widget(o).width(Fill).height(Fill));
        Some(iced::widget::stack![paper_canvas(drawing, p, Some(l).filter(|_| !self.crew.films_view()))].push(agents).into())
    }

    /// The booklet's tab: every sheet of the document under the one before, each with its title
    /// block to type into; the wheel scrolls through them.
    pub(crate) fn booklet_workspace(&self, p: Palette, l: Language) -> Element<'_, Message> {
        use iced::widget::{column, responsive, scrollable};
        let paths: Vec<String> = self.document.sheets().iter().map(|s| s.path.clone()).collect();
        if paths.is_empty() {
            return container(text(l.text("Nog geen tekenbladen", "No sheets yet")).size(13).color(p.text_muted)).center(Fill).into();
        }
        responsive(move |size| {
            let pages = paths.iter().filter_map(|path| {
                let drawing = self.booklet_page(path, p, l)?;
                let paper = drawing.sheet.paper;
                let width = f64::from(size.width - 24.0).max(200.0);
                let height = ((width - 2.0 * f64::from(MARGIN)) * paper[1] / paper[0] + 2.0 * f64::from(MARGIN)) as f32;
                Some(container(paper_canvas(drawing, p, None)).height(height).width(Fill).into())
            });
            scrollable(column(pages).spacing(12).padding([12, 0])).height(Fill).width(Fill).into()
        })
        .into()
    }
}

/// A sheet's canvas over the images of its views and its background; with `fit`, the button that
/// fits the sheet in its tab.
pub(crate) fn paper_canvas<'a>(mut drawing: PaperDrawing, p: Palette, fit: Option<Language>) -> Element<'a, Message> {
    {
        let mut images: Vec<_> = drawing.placed.iter().enumerate().flat_map(|(i, placed)| {
            let drawing = &drawing;
            placed.image.iter().chain(&placed.images).filter_map(move |image| image.placed(None, |q| drawing.to_paper(i, q)))
        }).collect();
        if drawing.sheet.background.is_some() {
            if let Some(background) = drawing.block.logo.take() { images.insert(0, background); }
        }
        let fit_button = || -> Element<'a, Message> {
            match fit {
                Some(l) => container(button(text(l.text("Passend", "Fit sheet")).size(11)).padding([3, 7]).on_press(Message::Fit)).padding(8).align_right(Fill).align_top(Fill).into(),
                None => iced::widget::Space::new().into(),
            }
        };
        let paper = drawing.sheet.paper;
        let (zoom, pan) = (drawing.zoom, drawing.pan);
        let typed = title_field(&drawing);
        let drawing = std::rc::Rc::new(drawing);
        let under = crate::kept_canvas::moved(PaperUnder(drawing.clone()), None);
        let letters = crate::kept_canvas::moved(PaperLetters(drawing.clone()), None);
        let drawing = PaperTop(drawing);
        if images.is_empty() {
            return crate::clip::clip(iced::widget::stack![under, canvas_widget(drawing).width(Fill).height(Fill), letters, typed, fit_button()]);
        }
        let background = crate::raster::Backdrop(move |frame: &mut Frame, bounds: Rectangle| {
            let fit = Fit::of(paper, bounds.size()).navigated(bounds.size(), zoom, pan);
            let at = fit.point([0.0, paper[1]]);
            let end = fit.point([paper[0], 0.0]);
            let size = Size::new(end.x - at.x, end.y - at.y);
            frame.fill_rectangle(Point::new(at.x + 3.0, at.y + 3.0), size, Color { a: 0.12, ..Color::BLACK });
            frame.fill_rectangle(at, size, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
            for image in &images { image.draw(frame, |q| Some(fit.point(q))); }
        });
        crate::clip::clip(iced::widget::stack![canvas_widget(background).width(Fill).height(Fill), under, canvas_widget(drawing).width(Fill).height(Fill), letters, typed, fit_button()])
    }
}

/// The text field over the field of the title block that is typed into, where the sheet has it;
/// nothing while none is.
fn title_field<'a>(drawing: &PaperDrawing) -> Element<'a, Message> {
    let Some((field, [lo, hi], value)) = drawing.typing.and_then(|field| drawing.block.fields.iter().find(|(f, _, _)| *f == field)).cloned() else {
        return iced::widget::Space::new().into();
    };
    let (key, paper, zoom, pan) = (drawing.key.clone(), drawing.sheet.paper, drawing.zoom, drawing.pan);
    let name = field.label().map_or("", |(nl, _)| nl);
    iced::widget::responsive(move |size| {
        let fit = Fit::of(paper, size).navigated(size, zoom, pan);
        let (at, end) = (fit.point([lo[0], hi[1]]), fit.point([hi[0], lo[1]]));
        // large enough to read, also when the whole sheet is in sight
        let letters = ((end.y - at.y) * 0.7).clamp(11.0, 28.0);
        let (wide, high) = ((end.x - at.x).max(150.0), letters * 1.3 + 6.0);
        let sheet = key.clone();
        let input = iced::widget::text_input(&capital(name), &value)
            .id(TITLE_FIELD)
            .on_input(move |typed| Message::SheetField(sheet.clone(), field, typed))
            .on_submit(Message::TitleTyped(true))
            .size(letters)
            .line_height(1.3)
            .padding([3, 4])
            .width(wide)
            .style(|_, _| iced::widget::text_input::Style {
                background: Color::WHITE.into(),
                border: iced::Border { color: TYPED, width: 1.5, radius: 0.0.into() },
                icon: Color::BLACK,
                placeholder: Color { a: 0.45, ..Color::BLACK },
                value: Color::BLACK,
                selection: Color { a: 0.45, ..TYPED },
            });
        let x = at.x.min(size.width - wide).max(0.0);
        let y = ((at.y + end.y - high) / 2.0).clamp(0.0, (size.height - high).max(0.0));
        iced::widget::pin(crate::app::view_props::said_field(input, name, &value)).x(x).y(y).into()
    })
    .into()
}

impl App {
    /// The papers a sheet may have, by name: the usual ones, and the sheet formats of the house
    /// style that are none of those. A usual one the house style names is called as it says.
    pub fn sheet_papers(&self) -> Vec<(String, [f64; 2])> {
        let formats: Vec<(&str, [f64; 2])> = self.house.sheets.iter().map(|s| (s.key.as_str(), [s.width / 1000.0, s.height / 1000.0])).collect();
        let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4;
        let usual = PAPERS.iter().map(|&(name, size)| (formats.iter().find(|f| same(f.1, size)).map_or(name, |f| f.0).to_string(), size));
        let own = formats.iter().filter(|f| !PAPERS.iter().any(|p| same(p.1, f.1))).map(|f| (f.0.to_string(), f.1));
        usual.chain(own).collect()
    }

    /// The house styles to choose from: the suite's, each as it is kept on this machine when it
    /// is, the others kept, and the project's own when it is none of those.
    pub fn offered_styles(&self) -> Vec<bim_library::house::HouseStyle> {
        let mut styles = bim_library::house::HouseStyle::offered();
        for kept in &self.house_styles {
            match styles.iter_mut().find(|s| s.key == kept.key) {
                Some(style) => *style = kept.clone(),
                None => styles.push(kept.clone()),
            }
        }
        if !styles.iter().any(|s| s.key == self.house.key) {
            styles.push(bim_library::house::HouseStyle { frame: None, ..self.house.clone() });
        }
        styles
    }

    pub fn sheet_type_selector(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let path = self.active_doc_sheet.as_ref()?;
        if self.sheet_pick == Some(SheetPick::Block) {
            // whose title block and frame it is, for every sheet
            let label = l.text("Tekeningkader (alle bladen)", "Drawing frame (all sheets)");
            let offered = self.offered_styles();
            let framed = &self.house.framed().key;
            let held = offered.iter().find(|s| s.key == *framed).map(|s| s.company.name.clone());
            let names: Vec<String> = offered.iter().map(|s| s.company.name.clone()).collect();
            let pick = iced::widget::pick_list(names, held, move |name| {
                let key = offered.iter().find(|s| s.company.name == name).map(|s| s.key.clone()).unwrap_or_default();
                Message::House(crate::app::kinds::library::house::HouseMessage::Frame(key))
            }).text_size(12).padding([2, 6]).width(Fill);
            let rows = iced::widget::Column::new().spacing(6)
                .push(text(l.text("Titelblok met kader", "Title block with frame")).font(FONT_BOLD).size(13))
                .push(text(label).size(12).color(p.text_secondary))
                .push(openaec_ui::design::a11y::named(pick, openaec_ui::design::a11y::Role::ComboBox, label));
            return Some(container(rows).padding([2, 8]).into());
        }
        let SheetPick::View(i) = self.sheet_pick? else { return None };
        let view = self.document.sheet(path)?.views.get(i)?;
        let data = self.document.view_presentation(&view.plan);
        let name = self.document.view_name(&view.plan).unwrap_or_default().to_owned();
        let schedule = data["schedule"].is_object();
        let kind = if schedule { l.text("Staat", "Schedule") }
            else if data["legend"].is_object() { l.text("Legenda", "Legend") }
            else if self.document.section(&view.plan).is_some() { l.text("Doorsnede", "Section") }
            else { l.text("Plattegrond", "Floor plan") };
        let mut rows = iced::widget::Column::new().spacing(6)
            .push(text(format!("{} · {kind}", l.text("Bladvenster", "Viewport"))).size(12).color(p.text_secondary))
            .push(text(name).font(FONT_BOLD).size(13));
        if self.annotates && !schedule {
            rows = rows.push(text(l.text("Beeldtitel", "View caption")).size(12).color(p.text_secondary));
            let mut options = Row::new().spacing(2);
            for (setting, word) in [(None, l.text("Standaard", "Default")), (Some(true), l.text("Met titel", "Titled")), (Some(false), l.text("Zonder titel", "Untitled"))] {
                let active = view.show_title == setting;
                options = options.push(button(text(word).size(11)).padding([4, 5])
                    .style(move |_, s| p.ribbon_button(active, s))
                    .on_press(Message::SetPlacedTitle(Arc::from(path.as_str()), i, setting)));
            }
            rows = rows.push(options.wrap());
            // the type of its title: how it looks (picked itself, the title shows what the type holds)
            let label = l.text("Type beeldtitel", "Type of the title");
            let names: Vec<String> = self.document.view_title_types().iter().map(|t| t.name.clone()).collect();
            let held = (self.document.placed_view_has_title(view) && self.document.placed_caption(view).is_none()).then(|| self.document.view_title_type_of(view).name.clone());
            let sheet: Arc<str> = Arc::from(path.as_str());
            let pick = openaec_ui::design::a11y::menu::pick_list(names, held, move |name| Message::SetTitleType(sheet.clone(), i, name)).placeholder(l.text("Geen type", "No type")).text_size(12).padding([2, 6]).width(Fill);
            rows = rows.push(text(label).size(12).color(p.text_secondary)).push(openaec_ui::design::a11y::named(pick, openaec_ui::design::a11y::Role::ComboBox, label));
        }
        Some(container(rows).padding([2, 8]).into())
    }

    /// The Sheet section of the right pane while a sheet is shown: its paper, its arranging, its
    /// export and the views to place on it; or, for what is picked on it, what can be done with
    /// that (a view's scale and crop, a text's wording, a dimension's side).
    pub fn sheet_properties(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let path = self.active_doc_sheet.as_ref()?;
        if !self.annotates { return Some(self.export_control(p, l)); }
        let sheet = self.document.sheet(path)?;
        let key: Arc<str> = Arc::from(path.as_str());
        let small = |label: String, active: bool, message: Message| -> Element<'static, Message> {
            button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(active, s)).on_press(message).into()
        };
        let label = |words: &str| -> Element<'static, Message> { text(words.to_string()).size(12).color(p.text_secondary).into() };
        let choices = |items: Vec<Element<'static, Message>>| -> Element<'static, Message> { Row::with_children(items).spacing(4).wrap().into() };
        let mut rows = iced::widget::Column::new().spacing(6);
        // a tool on: what it waits for, and the wording of a text to place
        let hint = |words: &'static str| text(words).size(12).color(p.text_secondary);
        if self.dimension_tool {
            rows = rows.push(hint(l.text("Klik twee punten op een plattegrond; Esc breekt af.", "Click two points on a floor plan; Esc cancels.")));
        } else if self.note_tool {
            rows = rows.push(crate::app::view_props::said_field(iced::widget::text_input(l.text("Tekst", "Text"), &self.note_text).on_input(Message::NoteText).size(12).padding([3, 6]), l.text("Tekst", "Text"), &self.note_text));
            rows = rows.push(hint(l.text("Klik op een weergave waar de tekst komt.", "Click on a view where the text goes.")));
        } else if self.section_tool {
            rows = rows.push(hint(l.text(
                "Klik het begin en eind van de doorsnede op een plattegrond; hij kijkt naar links.",
                "Click where the section starts and ends on a floor plan; it looks to the left.",
            )));
        }
        // the drawing of an element: made again from what the element is now
        if let Some((_, outdated)) = self.drawn_element(path) {
            if outdated {
                rows = rows.push(hint(l.text(
                    "Gemaakt met een oudere versie: aanzicht, doorsneden en buigstaat staan nog in één weergave.",
                    "Made with an older version: the elevation, the sections and the bar schedule are still one view.",
                )));
            }
            rows = rows.push(small(l.text("Tekening opnieuw maken", "Make the drawing again").to_string(), outdated, Message::RemakeDrawing(key.clone(), l)));
        }
        if let Some(several) = self.several_on_sheet(p, l) {
            return Some(container(rows.push(several)).padding([2, 8]).into());
        }
        let picked_view = match self.sheet_pick {
            Some(SheetPick::View(i)) => sheet.views.get(i).map(|v| (i, v)),
            _ => None,
        };
        if let Some((i, view)) = picked_view {
            let schedule = &self.document.view_presentation(&view.plan)["schedule"];
            if let Some(records) = schedule["rows"].as_array() {
                rows = rows.push(label(&format!("{} {}", records.len(), l.text("rijen", "rows"))));
                rows = rows.push(small(l.text("Van blad halen", "Take off sheet").to_string(), false, Message::RemovePicked));
            } else if let Some(lines) = schedule["lines"].as_array() {
                // the general notes: what the model says stands there by itself, these are added
                rows = rows.push(label(l.text("Eigen regels", "Own lines")));
                let said = lines.iter().map(|t| t.as_str().unwrap_or_default().to_string()).chain([String::new()]);
                for (k, line) in said.enumerate() {
                    use openaec_ui::design::a11y::{node, Node, Role};
                    let of: Arc<str> = Arc::from(view.plan.as_str());
                    let input = iced::widget::text_input(l.text("Nieuwe regel", "New line"), &line).on_input(move |t| Message::GeneralNote(of.clone(), k, t)).size(12).padding([3, 6]);
                    rows = rows.push(node(input, Node::new(Role::TextField, &format!("{} {}", l.text("Regel", "Line"), k + 1)).value(line.clone())));
                }
                rows = rows.push(small(l.text("Van blad halen", "Take off sheet").to_string(), false, Message::RemovePicked));
            } else if schedule.is_object() {
                rows = rows.push(small(l.text("Van blad halen", "Take off sheet").to_string(), false, Message::RemovePicked));
            } else {
            rows = rows.push(label(l.text("Schaal", "Scale")));
            // the scales of its kind of drawing, the one it has here and the one it has of its own
            let mut scales: Vec<f64> = self.view_scales(&view.plan).into_iter().map(f64::from).collect();
            if scales.is_empty() {
                scales = SCALES.to_vec();
            }
            if !scales.contains(&view.scale) {
                scales.push(view.scale);
            }
            if let Some(own) = self.document.view_scale(&view.plan).filter(|own| !scales.contains(own)) {
                scales.push(own);
            }
            rows = rows.push(choices(scales.iter().map(|&scale| small(format!("1:{scale}"), view.scale == scale, Message::SetScale(key.clone(), i, scale))).collect()));
            if let Some((_, typed)) = &self.cut_edit {
                rows = rows.push(
                    row![
                        label(l.text("Snijhoogte (mm)", "Cut height (mm)")),
                        crate::app::view_props::said_field(iced::widget::text_input("1200", &crate::document::shown_mm(typed)).on_input(|s| Message::CutText(crate::document::typed_mm(&s))).on_submit(Message::ApplyCut).size(12).padding([3, 6]).width(64), l.text("Snijhoogte (mm)", "Cut height (mm)"), &crate::document::shown_mm(typed)),
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
            }
            rows = rows.push(self.placed_rows(&key, i, view.at, p, l));
            let cropped = self.document.plan(&view.plan).filter(|p| p.crop.is_some());
            if cropped.is_some() {
                rows = rows.push(small(l.text("Bijsnijden opheffen", "Show all").to_string(), false, Message::CropPlan(Arc::from(view.plan.as_str()), None)));
            } else {
                rows = rows.push(text(l.text("sleep een rand om bij te snijden", "drag a side to crop")).size(12).color(p.text_muted));
            }
            rows = rows.push(choices(vec![
                small(l.text("Standaard maatvoering", "Standard dimensions").to_string(), false, Message::StandardDimensions(Arc::from(view.plan.as_str()))),
                small(l.text("Van blad halen", "Take off sheet").to_string(), false, Message::RemovePicked),
            ]));
            }
        } else if let Some(SheetPick::Title(i)) = self.sheet_pick {
            rows = rows.push(text(l.text("De titel hoort bij zijn aanzicht en gaat mee als dat verschuift.", "The title belongs to its view and goes along when that moves.")).size(12).color(p.text_muted).wrapping(iced::widget::text::Wrapping::Word));
            rows = rows.push(choices(vec![
                small(l.text("Terug onder het aanzicht", "Back under the view").to_string(), false, Message::MoveTitle(key.clone(), i, [0.0; 2])),
                small(l.text("Titel weglaten", "Leave out the title").to_string(), false, Message::RemovePicked),
            ]));
        } else if let Some(SheetPick::Note(..)) = self.sheet_pick {
            rows = rows.push(crate::app::view_props::said_field(iced::widget::text_input(l.text("Tekst", "Text"), &self.note_text).on_input(Message::NoteText).size(12).padding([3, 6]), l.text("Tekst", "Text"), &self.note_text));
            rows = rows.push(small(l.text("Tekst verwijderen", "Remove text").to_string(), false, Message::RemovePicked));
        } else if let Some(SheetPick::Dimension(i,k)) = self.sheet_pick {
            if let Some(v) = sheet.views.get(i) {
                rows = rows.push(self.reference_controls(&v.plan, k, l)).push(self.dimension_type_controls(&v.plan, k, p, l));
            }
            rows = rows.push(choices(vec![
                small(l.text("Andere kant", "Other side").to_string(), false, Message::FlipDimension),
                small(l.text("Maat verwijderen", "Remove dimension").to_string(), false, Message::RemovePicked),
            ]));
        } else {
            use bim_library::house::Field;
            for (heading, fields) in [
                (l.text("Projectgegevens", "Project information"), &[Field::Project, Field::ProjectNumber, Field::Client][..]),
                (l.text("Bladgegevens", "Sheet information"), &[Field::Title, Field::Number, Field::Revision, Field::Date, Field::Phase, Field::Status, Field::DrawnBy, Field::CheckedBy][..]),
            ] {
                rows = rows.push(text(heading).size(13).font(FONT_BOLD));
                for &field in fields {
                    let (nl, en) = field.label()?;
                    let path = key.clone();
                    let now = self.document.title_value(sheet, field);
                    let input = crate::app::view_props::said_field(iced::widget::text_input("", now)
                        .on_input(move |value| Message::SheetField(path.clone(), field, value)).size(12).padding([3, 6]), l.text(nl, en), now);
                    rows = rows.push(row![container(text(capital(l.text(nl, en))).size(12).color(p.text_secondary)).width(92), input].align_y(Center).spacing(4));
                }
            }
            if self.document.sheets().len() > 1 {
                rows = rows.push(small(l.text("Datum, fase, status en namen op alle bladen", "Date, phase, status and names on all sheets").to_string(), false, Message::SheetFieldsEverywhere(key.clone())));
            }
            rows = rows.push(row![container(label(l.text("Projectadres", "Project address"))).width(92),
                    crate::app::view_props::said_field(iced::widget::text_input("", &self.document.project_address).on_input(Message::ProjectAddress).size(12).padding([3,6]), l.text("Projectadres", "Project address"), &self.document.project_address)].align_y(Center).spacing(4));
                rows = rows.push(label(l.text("Revisies", "Revisions")));
                for (i, revision) in sheet.revisions.iter().enumerate() {
                    let (a,b) = (key.clone(),key.clone());
                    rows = rows.push(row![text(format!("{}.", (b'A'+i as u8) as char)).size(12),
                        crate::app::view_props::said_field(iced::widget::text_input(l.text("Datum", "Date"), &revision.date).on_input(move |v| Message::SheetRevision(a.clone(),i,true,v)).width(76).size(12), l.text("Datum", "Date"), &revision.date),
                        crate::app::view_props::said_field(iced::widget::text_input(l.text("Wijziging", "Change"), &revision.description).on_input(move |v| Message::SheetRevision(b.clone(),i,false,v)).size(12), l.text("Wijziging", "Change"), &revision.description)].align_y(Center).spacing(4));
                }
            }
            // (the title block picked: what it says, and no more)
            if self.sheet_pick == Some(SheetPick::Block) {
                return Some(container(rows).padding([2, 8]).into());
            }
            rows = rows.push(label(l.text("Tekeningkader (alle bladen)", "Drawing frame (all sheets)")));
            let framed = &self.house.framed().key;
            rows = rows.push(choices(self.offered_styles().into_iter().map(|s| small(s.company.name.clone(), s.key == *framed, Message::House(crate::app::kinds::library::house::HouseMessage::Frame(s.key.clone())))).collect()));
            rows = rows.push(label(l.text("Papier", "Paper")));
            rows = rows.push(choices(self.sheet_papers().into_iter().map(|(name, size)| small(name, sheet.paper == size, Message::SetPaper(key.clone(), size))).collect()));
            if !sheet.views.is_empty() {
                rows = rows.push(small(l.text("Indelen", "Arrange").to_string(), false, Message::ArrangeSheet(key.clone())));
            }
            rows = rows.push(self.export_control(p, l));
            rows = rows.push(label(l.text("Plaats op dit blad:", "Place on this sheet:")));
            let has_legend = sheet.views.iter().any(|v| self.document.view_drawing(&v.plan) == Some("pile-schedule"));
            if !has_legend && !self.document.levels().is_empty() {
                let name = l.text("Paallegenda", "Pile legend");
                rows = rows.push(small(name.into(), false, Message::PlacePileLegend(key.clone(), name)));
            }
            let has_notes = sheet.views.iter().any(|v| self.document.view_presentation(&v.plan)["schedule"]["of"] == "notes");
            if self.annotates && !has_notes && !self.document.levels().is_empty() {
                let name = l.text("Algemene opmerkingen", "General notes");
                rows = rows.push(small(name.into(), false, Message::PlaceGeneralNotes(key.clone(), name)));
            }
            let listed = self.schedules_to_place(sheet);
            if self.annotates && !listed.is_empty() && !self.document.levels().is_empty() {
                let (label, on) = (l.text("Staat", "Schedule"), key.clone());
                let picked = openaec_ui::design::a11y::menu::pick_list(listed, None::<String>, move |name: String| Message::PlaceSchedule(on.clone(), name)).label(label).placeholder(l.text("Staat…", "Schedule…")).text_size(12).padding([3, 8]).width(Fill);
                rows = rows.push(picked);
            }
            if self.document.plans().is_empty() && self.document.sections().is_empty() {
                rows = rows.push(text(l.text("maak eerst een plattegrond in Weergaven", "make a floor plan in Views first")).size(12).color(p.text_muted));
            }
            let views = self.document.plans().iter().map(|v| (&v.name, &v.path)).chain(self.document.sections().iter().map(|s| (&s.name, &s.path)));
            for (name, path) in views {
                rows = rows.push(
                    button(text(name.clone()).size(12))
                        .padding([3, 8])
                        .width(Fill)
                        .style(move |_, s| p.row_button(s))
                        .on_press(Message::PlaceOnSheet(key.clone(), Arc::from(path.as_str()))),
                );
            }
        Some(container(rows).padding([2, 8]).into())
    }
}

/// A floor plan on the sheet as the canvas draws it.
#[derive(Debug, Clone, Default)]
pub struct Placed {
    pub fills: Vec<crate::drawing2d::Polygon2d>,
    pub image: Option<crate::raster::PlacedImage>,
    /// The images laid on the view by hand, within its crop.
    pub images: Vec<crate::raster::PlacedImage>,
    pub name: String,
    /// The floor plan's path.
    pub plan: Arc<str>,
    pub cut: Option<Arc<Cut>>,
    pub origin: Option<[f64; 2]>,
    pub dimensions: Vec<Dimension>,
    pub notes: Vec<crate::document::Note>,
    /// The lines of the view's tags: their shapes and leaders.
    pub lines: Vec<[[f64; 2]; 2]>,
    pub pens: Vec<(std::ops::Range<usize>, [u8; 3], f64)>,
    pub crop: Option<([f64; 2], [f64; 2])>,
    /// How far its texts and lines reach (see [`crate::document::Document::marks_crop`]).
    pub marks_crop: Option<([f64; 2], [f64; 2])>,
    /// The grid lines and levels of the view, as its own tab shows them.
    pub datums: Vec<crate::drawing2d::Datum2>,
    /// What is drawn of its signs, and of its grid lines and levels where it says how those look.
    pub art: Vec<crate::signs::Op>,
    /// A floor plan (sections are drawn on these), not a section or elevation.
    pub is_plan: bool,
    /// Whether what is drawn leaves room for its texts.
    pub clears_texts: bool,
    pub frame: bool,
    pub caption: bool,
    pub title: Option<([f64; 2], crate::document::Note)>,
    /// The type of its title, and what it says and where a custom caption has it.
    pub title_type: crate::document::ViewTitleType,
    pub title_words: (String, Option<[f64; 2]>),
    pub schedule: bool,
    pub shapes: Vec<crate::document::Shape>,
    pub sections: Vec<(String, [f64; 2], [f64; 2])>,
    /// How its kind of drawing draws it: the widths of its lines, and whether what is cut is
    /// hatched.
    pub rules: crate::drawing2d::Rules,
}

/// The stroke of a line as its line style draws it on a sheet shown `scale` pixels to a metre of
/// paper: its width, its colour where it has one (else `plain`) and its dashes (`dash`, made by
/// [`dashes_on_screen`]).
pub(crate) fn stroke_of<'a>(line: &bim_library::drawing::Drawn, plain: Color, scale: f64, dash: &'a [f32]) -> Stroke<'a> {
    let line = line_of(line, plain, scale, dash);
    let mut stroke = Stroke::default().with_color(line.color).with_width(line.width);
    stroke.line_dash = canvas::LineDash { segments: dash, offset: 0 };
    // wide enough to see its ends: round there and in its bends, so lines that meet leave no notch
    if dash.is_empty() && line.width > 1.5 { stroke.with_line_cap(canvas::LineCap::Round).with_line_join(canvas::LineJoin::Round) } else { stroke }
}

/// The same for the pen of a kept layer: round at its ends and in its bends.
pub(crate) fn line_of<'a>(line: &bim_library::drawing::Drawn, plain: Color, scale: f64, dash: &'a [f32]) -> Line<'a> {
    let color = line.colour.map_or(plain, |c| Color { a: plain.a, ..Color::from_rgb8(c[0], c[1], c[2]) });
    Line { dashes: dash, ..Line::round(color, on_screen(scale, line.width)) }
}

/// The dashes and gaps of a line style in logical canvas pixels.
pub(crate) fn dashes_on_screen(line: &bim_library::drawing::Drawn, scale: f64) -> Vec<f32> {
    line.dashes.iter().map(|mm| on_screen(scale, *mm)).collect()
}

/// Converts a paper line weight in millimetres to logical canvas pixels.
pub(crate) fn on_screen(scale: f64, millimetres: f64) -> f32 {
    (millimetres * scale / 1000.0) as f32
}

/// A side of a crop: left, right, bottom, top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Bottom,
    Top,
}

pub struct PaperDrawing {
    pub zoom: f64,
    pub pan: [f64; 2],
    pub block: crate::title_block::TitleBlock,
    /// The field of its title block being typed into.
    pub typing: Option<bim_library::house::Field>,
    pub styles: Vec<crate::document::DimensionStyle>,
    pub sheet: Sheet,
    /// Per placed view, in the order of the sheet's views.
    pub placed: Vec<Placed>,
    pub palette: Palette,
    /// The sheet's path, for the messages.
    pub key: Arc<str>,
    /// The dimension tool is on: clicks measure instead of dragging.
    pub tool: bool,
    pub reference_pick: Option<(usize, usize)>,
    /// The section tool is on: two clicks on a floor plan draw a section.
    pub section_tool: bool,
    /// What a new section is called before its letter.
    pub word: &'static str,
    /// What is picked, when that is one thing.
    pub pick: Option<SheetPick>,
    /// All that is picked.
    pub picks: Vec<SheetPick>,
    /// Ctrl or Shift is down: a click or a box adds to what is picked.
    pub adds: bool,
    pub empty: String,
    /// The view dragged from the Views list: its path, name and the extent of its drawing.
    pub carrying: Option<(Arc<str>, String, Option<([f32; 2], [f32; 2])>)>,
    /// The text tool is on, with the text a click places.
    pub noting: Option<String>,
    /// A page of the booklet: the wheel scrolls the booklet, a field of the title block is typed
    /// into, and a double click opens the sheet in its tab.
    pub booklet: bool,
}

/// Paper metres to canvas pixels: the paper centred, y up.
#[derive(Debug, Clone, Copy)]
pub struct Fit {
    pub scale: f64,
    pub left: f64,
    pub top: f64,
}

impl Fit {
    pub fn of(paper: [f64; 2], size: Size) -> Self {
        let scale = ((size.width as f64 - 2.0 * MARGIN as f64) / paper[0]).min((size.height as f64 - 2.0 * MARGIN as f64) / paper[1]).max(1e-3);
        let left = (size.width as f64 - paper[0] * scale) / 2.0;
        let top = (size.height as f64 - paper[1] * scale) / 2.0 + paper[1] * scale;
        Fit { scale, left, top }
    }

    pub fn navigated(mut self, size: Size, zoom: f64, pan: [f64; 2]) -> Self {
        let (cx,cy) = (f64::from(size.width)/2., f64::from(size.height)/2.);
        self.left = cx + (self.left-cx)*zoom + pan[0];
        self.top = cy + (self.top-cy)*zoom + pan[1];
        self.scale *= zoom;
        self
    }

    pub fn point(&self, p: [f64; 2]) -> Point {
        Point::new((self.left + p[0] * self.scale) as f32, (self.top - p[1] * self.scale) as f32)
    }

    pub fn paper(&self, at: Point) -> [f64; 2] {
        [(at.x as f64 - self.left) / self.scale, (self.top - at.y as f64) / self.scale]
    }
}

impl PaperDrawing {
    /// A placed view's frame on the paper (lower left, upper right) and the middle of its cut in
    /// the model.
    pub fn frame(&self, i: usize) -> ([f64; 2], [f64; 2], [f64; 2]) {
        let view = &self.sheet.views[i];
        let middle = self.middle(i);
        // a crop is the frame itself; the whole cut gets a margin
        if let Some((lo, hi)) = self.placed.get(i).and_then(|p| p.crop) {
            return (self.to_paper(i, lo), self.to_paper(i, hi), middle);
        }
        let extent = self.placed.get(i).and_then(|p| p.cut.as_ref()?.extent);
        if let Some((lo, hi)) = extent {
            return (self.to_paper(i, lo.map(f64::from)).map(|x| x - FRAME), self.to_paper(i, hi.map(f64::from)).map(|x| x + FRAME), middle);
        }
        ([view.at[0] - 0.02, view.at[1] - 0.015], [view.at[0] + 0.02, view.at[1] + 0.015], middle)
    }

    /// The model point that placed view `i`'s position on the paper stands for: the middle of
    /// its whole cut, so cropping never moves what is drawn.
    pub(crate) fn middle(&self, i: usize) -> [f64; 2] {
        if let Some(origin) = self.placed.get(i).and_then(|p| p.origin) { return origin; }
        match self.placed.get(i).and_then(|p| p.cut.as_ref()?.extent) {
            Some((lo, hi)) => [(lo[0] + hi[0]) as f64 / 2.0, (lo[1] + hi[1]) as f64 / 2.0],
            None => [0.0, 0.0],
        }
    }

    /// A model point (x, y) of placed view `i` on the paper.
    pub fn to_paper(&self, i: usize, q: [f64; 2]) -> [f64; 2] {
        let view = &self.sheet.views[i];
        let middle = self.middle(i);
        view.to_paper(middle, q)
    }

    /// A paper point in the model of placed view `i`.
    pub fn to_model(&self, i: usize, at: [f64; 2]) -> [f64; 2] {
        let view = &self.sheet.views[i];
        let middle = self.middle(i);
        view.to_model(middle, at)
    }

    /// The crop handles of placed view `i`: the middles of its frame's sides (paper).
    pub fn handles(&self, i: usize) -> [(Side, [f64; 2]); 4] {
        let (lo, hi, _) = self.frame(i);
        let (mx, my) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        [(Side::Left, [lo[0], my]), (Side::Right, [hi[0], my]), (Side::Bottom, [mx, lo[1]]), (Side::Top, [mx, hi[1]])]
    }

    /// The crop handle of the picked view under `pointer` (within [`SNAP`] pixels).
    pub fn handle_at(&self, fit: &Fit, pointer: Point) -> Option<(usize, Side)> {
        let Some(SheetPick::View(i)) = self.pick else { return None };
        (i < self.sheet.views.len()).then_some(())?;
        self.handles(i).into_iter().find(|(_, at)| fit.point(*at).distance(pointer) <= SNAP).map(|(side, _)| (i, side))
    }

    /// The crop of placed view `i` with `side` moved to the paper point `at` (model, at least
    /// 10 cm each way).
    pub(crate) fn crop_to(&self, i: usize, side: Side, at: [f64; 2]) -> ([f64; 2], [f64; 2]) {
        let (lo, hi, _) = self.frame(i);
        let (mut lo, mut hi) = (self.to_model(i, lo), self.to_model(i, hi));
        let q = self.to_model(i, at);
        match side {
            Side::Left => lo[0] = q[0].min(hi[0] - 0.1),
            Side::Right => hi[0] = q[0].max(lo[0] + 0.1),
            Side::Bottom => lo[1] = q[1].min(hi[1] - 0.1),
            Side::Top => hi[1] = q[1].max(lo[1] + 0.1),
        }
        (lo, hi)
    }

    /// The model point a click at `at` (paper) on view `i` means: the nearest end of a cut line
    /// within [`SNAP`] pixels, else the point itself.
    pub fn snap(&self, i: usize, at: [f64; 2], fit: &Fit) -> [f64; 2] {
        let pointer = fit.point(at);
        let ends = self.placed.get(i).and_then(|p| p.cut.as_ref()).into_iter().flat_map(|c| c.segments.iter().flatten());
        ends.map(|q| [q[0] as f64, q[1] as f64])
            .map(|q| (q, fit.point(self.to_paper(i, q)).distance(pointer)))
            .filter(|(_, d)| *d <= SNAP)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or_else(|| self.to_model(i, at), |(q, _)| q)
    }

    /// The paper ends of the dimension line of dimension `k` on placed view `i`.
    pub fn dimension_line(&self, i: usize, k: usize) -> Option<([f64; 2], [f64; 2])> {
        let d = self.placed.get(i)?.dimensions.get(k)?;
        let [from,to] = d.measured_ends().map(|q| self.to_paper(i,q));
        let run = (to[0] - from[0]).hypot(to[1] - from[1]);
        (run > 0.0).then(|| {
            let n = [-(to[1] - from[1]) / run * d.paper_offset(), (to[0] - from[0]) / run * d.paper_offset()];
            ([from[0] + n[0], from[1] + n[1]], [to[0] + n[0], to[1] + n[1]])
        })
    }

    /// The witness line of dimension `k` of placed view `i` under the pointer.
    pub(crate) fn witness_hit(&self, fit: &Fit, i: usize, k: usize, pointer: Point) -> Option<usize> {
        let d = self.placed.get(i)?.dimensions.get(k)?;
        crate::app::marks::witness_at(d, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale * d.paper_offset()) as f32, pointer)
    }

    /// The dimension whose line passes within [`PICK`] pixels of `pointer`.
    pub(crate) fn dimension_at(&self, fit: &Fit, pointer: Point) -> Option<(usize, usize)> {
        let near = |a: Point, b: Point| {
            let (ab, ap) = (b - a, pointer - a);
            let t = ((ap.x * ab.x + ap.y * ab.y) / (ab.x * ab.x + ab.y * ab.y).max(1e-6)).clamp(0.0, 1.0);
            (a + ab * t).distance(pointer)
        };
        (0..self.placed.len()).rev().find_map(|i| {
            (0..self.placed[i].dimensions.len()).find_map(|k| {
                let (a, b) = self.dimension_line(i, k)?;
                (near(fit.point(a), fit.point(b)) <= PICK).then_some((i, k))
            })
        })
    }

    /// A tool that takes clicks is on (dimension, section or text).
    pub fn busy(&self) -> bool {
        self.tool || self.section_tool || self.noting.is_some()
    }

    /// Whether the title block or its frame is at `at`: within the block, or within `near` of a line
    /// of the frame, where no view lies.
    pub(crate) fn block_at(&self, at: [f64; 2], near: f64) -> bool {
        if self.view_at(at).is_some() {
            return false;
        }
        let [lo, hi] = self.block.bounds;
        let within = (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1]);
        within || self.frame_lines().any(|(a, b)| {
            let d = [b[0] - a[0], b[1] - a[1]];
            let long = d[0] * d[0] + d[1] * d[1];
            let t = if long > 0.0 { (((at[0] - a[0]) * d[0] + (at[1] - a[1]) * d[1]) / long).clamp(0.0, 1.0) } else { 0.0 };
            (at[0] - a[0] - t * d[0]).hypot(at[1] - a[1] - t * d[1]) <= near
        })
    }

    /// The lines of the frame around the drawing and of the title block.
    fn frame_lines(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
        let [w, h] = self.sheet.paper;
        let c = [[0.02, 0.01], [w - 0.01, 0.01], [w - 0.01, h - 0.01], [0.02, h - 0.01]];
        // (a block without lines of its own is a picture of the whole sheet: its edge)
        let own = self.block.owns_frame && !self.block.lines.is_empty();
        (0..4).filter(move |_| !own).map(move |i| (c[i], c[(i + 1) % 4])).chain(self.block.lines.iter().map(|l| (l.a, l.b)))
    }

    /// The field of the title block at paper point `at`, with what it says.
    pub(crate) fn field_at(&self, at: [f64; 2]) -> Option<(bim_library::house::Field, &str)> {
        self.block.fields.iter().find(|(_, [lo, hi], _)| (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1])).map(|(f, _, v)| (*f, v.as_str()))
    }

    /// The text's paper capitals in canvas font pixels.
    pub(crate) fn note_size(fit: &Fit, note: &crate::document::Note) -> f32 {
        (note.size * fit.scale) as f32
    }

    /// Where text `k` of placed view `i` is on the canvas.
    pub(crate) fn note_box(&self, fit: &Fit, i: usize, k: usize) -> Option<Rectangle> {
        let note = self.placed.get(i)?.notes.get(k)?;
        let size = Self::note_size(fit, note);
        let at = fit.point(self.to_paper(i, note.at));
        Some(crate::app::marks::note_bounds(note, at, size))
    }

    /// The text under `pointer`, the topmost view first.
    pub(crate) fn note_at(&self, fit: &Fit, pointer: Point) -> Option<(usize, usize)> {
        (0..self.placed.len())
            .rev()
            .find_map(|i| (0..self.placed[i].notes.len()).rev().find(|&k| {
                let note = &self.placed[i].notes[k];
                crate::app::marks::note_contains(note, fit.point(self.to_paper(i,note.at)), Self::note_size(fit,note), pointer, PICK)
            }).map(|k| (i, k)))
    }

    /// The title of placed view `i` as its type draws it; none without a title, or with a custom
    /// caption.
    pub fn title(&self, i: usize) -> Option<crate::document::PlacedTitle> {
        let placed = self.placed.get(i).filter(|p| p.caption && p.title.is_none())?;
        let view = &self.sheet.views[i];
        let at = placed.title_words.1.unwrap_or_else(|| view.title_place(self.frame(i).0));
        Some(crate::document::PlacedTitle::of(&placed.title_type, &placed.title_words.0, view.scale, at))
    }

    /// What the title of placed view `i` takes up on the paper (lower left, upper right).
    pub fn title_box(&self, i: usize) -> Option<([f64; 2], [f64; 2])> {
        let placed = self.placed.get(i).filter(|p| p.caption)?;
        if let Some((p, n)) = &placed.title {
            return Some(([p[0], p[1] - 0.001], [p[0] + n.text.chars().count() as f64 * n.size * 0.53, p[1] + n.size * 1.25]));
        }
        self.title(i).map(|t| (t.lo, t.hi))
    }

    /// The placed view whose title is under a paper point, the topmost first.
    pub fn title_at(&self, at: [f64; 2]) -> Option<usize> {
        (0..self.sheet.views.len()).rev().find(|&i| self.title_box(i).is_some_and(|(lo, hi)| (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1])))
    }

    /// The placed view under a paper point, the topmost (last placed) first.
    pub fn view_at(&self, at: [f64; 2]) -> Option<usize> {
        (0..self.sheet.views.len()).rev().find(|&i| {
            let (lo, hi, _) = self.frame(i);
            if self.title_box(i).is_some_and(|(lo, hi)| (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1])) { return true; }
            (lo[0]..=hi[0]).contains(&at[0]) && (lo[1]..=hi[1]).contains(&at[1])
        })
    }
}

/// The hovered view, the one being dragged with where it was taken (its middle less the
/// pointer, paper metres), and for the dimension tool the first point (view, model point) and
/// the point the pointer snaps to now.
#[derive(Default)]
pub struct PaperState {
    pub(crate) movement: crate::app::marks::MoveGesture,
    pub last_view_click: Option<(Arc<str>, usize, iced::advanced::mouse::Click)>,
    pub panning: Option<(Point, [f64; 2])>,
    pub note_drag: Option<(usize, usize, [f64; 2])>,
    pub hover: Option<usize>,
    pub drag: Option<(usize, [f64; 2])>,
    /// The title being dragged: its view, and its offset less the pointer.
    pub title_drag: Option<(usize, [f64; 2])>,
    pub first: Option<(usize, [f64; 2])>,
    pub aim: Option<(usize, [f64; 2])>,
    /// A selection box, or all that is picked, being dragged.
    pub over: Option<SheetDrag>,
    /// A crop handle being dragged: the view and the side.
    pub crop: Option<(usize, Side)>,
    /// Where the view carried from the Views list is over the paper (canvas pixels).
    pub carry: Option<Point>,
    /// The title block with its frame is under the pointer.
    pub over_block: bool,
    /// The field of the title block under the pointer.
    pub over_field: Option<bim_library::house::Field>,
}

/// The sheet's canvas as its tab shows it: the one drawing for the layer kept under it and for
/// the canvas over that.
pub(crate) struct PaperTop(pub std::rc::Rc<PaperDrawing>);

impl canvas::Program<Message> for PaperTop {
    type State = PaperState;

    fn update(&self, state: &mut PaperState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        self.0.update(state, event, bounds, cursor)
    }

    fn draw(&self, state: &PaperState, renderer: &iced::Renderer, theme: &iced::Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        self.0.draw(state, renderer, theme, bounds, cursor)
    }

    fn mouse_interaction(&self, state: &PaperState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        self.0.mouse_interaction(state, bounds, cursor)
    }
}

/// What of a sheet takes time to draw and changes least: its paper, and its views' filled
/// regions and cuts, hatched and in their lines. Kept under the sheet's canvas while the sheet
/// is only moved or zoomed.
pub(crate) struct PaperUnder(pub std::rc::Rc<PaperDrawing>);

impl crate::kept_canvas::Drawing for PaperUnder {
    fn name(&self) -> &'static str {
        "PaperCuts"
    }

    fn key(&self, _size: Size) -> u64 {
        use std::fmt::Write as _;
        let d = &self.0;
        let mut rest = format!("{:?}{}{}{:?}{}", d.sheet.paper, d.palette.dark, d.paper_shows(), d.block.bounds, d.block.polygons.is_empty());
        for (i, view) in d.sheet.views.iter().enumerate() {
            let placed = d.placed.get(i);
            let _ = write!(rest, "{}{:?}{:?}{:?}", d.is_picked(SheetPick::View(i)), view, d.middle(i), placed.map(|p| (&p.fills, p.cut.as_ref().map(|c| c.stamp.0), p.crop, &p.rules, &p.datums)));
        }
        crate::kept_canvas::key(&[], &rest)
    }

    fn lie(&self, size: Size) -> Option<[f32; 3]> {
        let fit = Fit::of(self.0.sheet.paper, size).navigated(size, self.0.zoom, self.0.pan);
        Some([fit.scale as f32, fit.left as f32, fit.top as f32])
    }

    fn draw(&self, pen: &mut dyn Pen, size: Size) {
        self.0.draw_under(pen, Fit::of(self.0.sheet.paper, size).navigated(size, self.0.zoom, self.0.pan));
    }
}

/// The turned texts of a sheet's views ([`crate::app::marks::is_turned`]) and the turned figures of
/// their dimensions, over its canvas. Their
/// letters are drawn as shapes, which takes long: they are kept while the sheet is only moved or
/// zoomed, or the pointer goes over it.
pub(crate) struct PaperLetters(pub std::rc::Rc<PaperDrawing>);

impl crate::kept_canvas::Drawing for PaperLetters {
    fn name(&self) -> &'static str {
        "PaperLetters"
    }

    fn key(&self, _size: Size) -> u64 {
        use std::fmt::Write as _;
        use std::hash::{Hash, Hasher};
        let d = &self.0;
        let mut said = std::collections::hash_map::DefaultHasher::new();
        let mut rest = format!("{}{:?}{:?}", d.palette.dark, d.sheet.paper, d.styles);
        let bits = |v: [f64; 2]| v.map(f64::to_bits);
        for (i, placed) in d.placed.iter().enumerate().take(d.sheet.views.len()) {
            let _ = write!(rest, "{i}{}{}{:?}", d.is_picked(SheetPick::View(i)), placed.clears_texts, placed.marks_crop);
            for (k, dimension) in placed.dimensions.iter().enumerate() {
                let _ = write!(rest, "{dimension:?}{}", d.is_picked(SheetPick::Dimension(i, k)));
            }
            (bits(d.to_paper(i, [0.0; 2])), bits(d.to_paper(i, [1.0; 2]))).hash(&mut said);
            for (k, note) in placed.notes.iter().enumerate().filter(|(_, note)| crate::app::marks::is_turned(note)) {
                (&note.text, bits(note.at), bits([note.size, note.angle]), std::mem::discriminant(&note.align)).hash(&mut said);
                (&note.face.family, note.face.bold, note.face.italic, note.face.color, d.is_picked(SheetPick::Note(i, k))).hash(&mut said);
            }
        }
        said.finish() ^ crate::kept_canvas::key(&[], &rest)
    }

    fn lie(&self, size: Size) -> Option<[f32; 3]> {
        PaperUnder(self.0.clone()).lie(size)
    }

    fn draw(&self, pen: &mut dyn Pen, size: Size) {
        let d = &self.0;
        let fit = Fit::of(d.sheet.paper, size).navigated(size, d.zoom, d.pan);
        let (paper, ink) = d.colours();
        for (i, placed) in d.placed.iter().enumerate().take(d.sheet.views.len()) {
            let whole = d.is_picked(SheetPick::View(i));
            let color = |pick: SheetPick| if whole || d.is_picked(pick) { PICKED } else { ink };
            for (k, dimension) in placed.dimensions.iter().enumerate() {
                let style = &d.styles[dimension.style.min(d.styles.len() - 1)];
                for (interval, (_, [a, b])) in dimension.intervals().enumerate() {
                    let look = interval_look(&fit, dimension, interval, style, paper);
                    crate::app::marks::draw_turned_figure(pen, size, fit.point(d.to_paper(i, a)), fit.point(d.to_paper(i, b)), dimension.interval_value(a, b, style), color(SheetPick::Dimension(i, k)), &look);
                }
            }
            for (k, note) in placed.notes.iter().enumerate().filter(|(_, note)| crate::app::marks::is_turned(note)) {
                if crate::drawing2d::crop_segment(note.at, note.at, placed.marks_crop).is_none() {
                    continue;
                }
                let (at, high) = (fit.point(d.to_paper(i, note.at)), PaperDrawing::note_size(&fit, note));
                if placed.clears_texts {
                    crate::app::marks::clear_behind(pen, at, note, high, paper);
                }
                crate::app::marks::draw_turned_note(pen, size, at, note, high, color(SheetPick::Note(i, k)));
            }
        }
    }
}

impl PaperDrawing {
    /// The colour of its paper, and that of what is drawn on it.
    fn colours(&self) -> (Color, Color) {
        if self.palette.dark { (Color::from_rgb(0.16, 0.16, 0.18), Color::from_rgb(0.9, 0.9, 0.92)) } else { (Color::WHITE, Color::from_rgb(0.08, 0.08, 0.1)) }
    }

    /// The sheet shows its own paper: no picture lies under it that a canvas below draws on its.
    pub(crate) fn paper_shows(&self) -> bool {
        self.sheet.background.is_none() && self.placed.iter().all(|v| v.image.is_none() && v.images.is_empty())
    }

    /// Where a grid line or level of view `i` runs on the canvas, a grid line up to its bubbles.
    fn datum_line(&self, fit: &Fit, i: usize, d: &crate::drawing2d::Datum2) -> Vec<Point> {
        d.extended(crate::annotations::GRID_EXTENSION as f64).into_iter().map(|q| fit.point(self.to_paper(i, q))).collect()
    }

    /// See [`PaperUnder`].
    pub(crate) fn draw_under(&self, pen: &mut dyn Pen, fit: Fit) {
        let p = self.palette;
        let corners = |lo: [f64; 2], hi: [f64; 2]| (fit.point([lo[0], hi[1]]), fit.point([hi[0], lo[1]]));
        let ink = if p.dark { Color::from_rgb(0.9, 0.9, 0.92) } else { Color::from_rgb(0.08, 0.08, 0.1) };
        let [w, h] = self.sheet.paper;
        if self.paper_shows() {
            let (at, end) = corners([0.0, 0.0], [w, h]);
            pen.plane(Point::new(at.x + 3.0, at.y + 3.0), Point::new(end.x + 3.0, end.y + 3.0), Color { a: 0.12, ..Color::BLACK });
            pen.plane(at, end, if p.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE });
        }
        if self.sheet.background.is_none() && !self.block.polygons.is_empty() {
            let [a, b] = self.block.bounds;
            let (at, end) = corners(a, b);
            pen.plane(at, end, Color::WHITE);
        }
        for i in 0..self.sheet.views.len() {
            let Some(placed) = self.placed.get(i) else { continue };
            for fill in &placed.fills {
                let [r, g, b] = fill.color;
                pen.area(&[fill.points.iter().map(|&q| fit.point(self.to_paper(i, q))).collect()], Color::from_rgb8(r, g, b));
            }
            let Some(cut) = placed.cut.as_ref().filter(|c| crate::drawing::drawn(c).next().is_some()) else { continue };
            // what is seen below the cut, thin and grey, then the cut itself within the crop,
            // when there is one
            let crop = placed.crop;
            let piece = |a: &[f32; 2], z: &[f32; 2]| {
                let (a, z) = ([a[0] as f64, a[1] as f64], [z[0] as f64, z[1] as f64]);
                match crop {
                    Some((lo, hi)) => clip(a, z, lo, hi),
                    None => Some((a, z)),
                }
            };
            let per_metre = (fit.scale / self.sheet.views[i].scale) as f32;
            // a picked view is blue in all its lines
            let picked = self.is_picked(SheetPick::View(i));
            let ink = if picked { PICKED } else { ink };
            let blue = |color: Color| if picked { Color { a: color.a, ..PICKED } } else { color };
            if placed.rules.hatched {
                crate::app::hatch::draw_fills(pen, cut, crop, &|q| Some(fit.point(self.to_paper(i, q))), per_metre, (fit.scale / 1000.0) as f32, None);
            }
            let mut lines = |segments: &[[[f32; 2]; 2]], line: Line| {
                let line = Line { color: blue(line.color), ..line };
                pen.lines(&mut segments.iter().filter_map(|[a, z]| piece(a, z)).map(|(a, z)| (fit.point(self.to_paper(i, a)), fit.point(self.to_paper(i, z)))), line);
            };
            // each as the view's kind of drawing draws it at the scale it is placed at
            let (cut_dash, beyond_dash) = (dashes_on_screen(&placed.rules.cut, fit.scale), dashes_on_screen(&placed.rules.beyond, fit.scale));
            lines(&cut.below, line_of(&placed.rules.beyond, Color { a: 0.55, ..ink }, fit.scale, &beyond_dash));
            lines(&cut.segments, line_of(&placed.rules.cut, ink, fit.scale, &cut_dash));
            // the lines the view's filters give a pen of their own
            for inked in &cut.inked {
                let (plain, width) = if inked.cut { (ink, on_screen(fit.scale, placed.rules.cut.width)) } else { (Color { a: 0.55, ..ink }, on_screen(fit.scale, placed.rules.beyond.width)) };
                let color = inked.ink.color.map_or(plain, |c| Color::from_rgb8(c[0], c[1], c[2]));
                lines(&inked.lines, Line::plain(color, inked.ink.wide(width, inked.cut)));
            }
            crate::app::hatch::draw_rounds(pen, cut, crop, &|q| Some(fit.point(self.to_paper(i, q))), per_metre, on_screen(fit.scale, placed.rules.cut.width), blue(placed.rules.cut.colour.map_or(ink, |c| Color::from_rgb8(c[0], c[1], c[2]))));
        }
        // the grid lines and levels, over what is cut
        for (i, placed) in self.placed.iter().enumerate().take(self.sheet.views.len()) {
            let ink = if self.is_picked(SheetPick::View(i)) { PICKED } else { ink };
            for d in &placed.datums {
                crate::app::marks::draw_datum_lines(pen, &self.datum_line(&fit, i, d), &d.name, d.level.is_some(), d.bare, (fit.scale / 1000.0) as f32, &placed.rules.grid, ink, Color::WHITE, crate::app::marks::GridMark::default());
            }
        }
    }
}

impl canvas::Program<Message> for PaperDrawing {
    type State = PaperState;

    fn update(&self, state: &mut PaperState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let fit = Fit::of(self.sheet.paper, bounds.size()).navigated(bounds.size(), self.zoom, self.pan);
        if !self.busy() {
            state.first = None;
            state.aim = None;
        }
        // a view carried from the Views list: drawn under the pointer, placed where let go
        if self.carrying.is_none() {
            state.carry = None;
        }
        // a press beside the field of the title block being typed into leaves it, with what was typed
        if self.typing.is_some() && matches!(event, iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) {
            if let Some(at) = cursor.position_in(bounds) {
                if self.field_at(fit.paper(at)).is_none() {
                    return Some(canvas::Action::publish(Message::TitleTyped(true)).and_capture());
                }
            }
        }
        let several = self.picks.len() > 1;
        let target = self.picks.first().copied().filter(|_| !self.booklet && !self.busy() && self.reference_pick.is_none()).and_then(|pick| {
            if several { return Some((self.key.clone(), self.picks.len(), 0, 4)); }
            let (i,k,kind) = match pick {
                SheetPick::View(i) => (i,0,0),
                SheetPick::Note(i,k) => (i,k,1),
                SheetPick::Dimension(i,k) => (i,k,2),
                SheetPick::Title(i) => (i,0,3),
                _ => return None,
            };
            self.sheet.views.get(i).map(|_| (self.key.clone(),i,k,kind))
        });
        if let Some(a) = state.movement.update(event,cursor.position_in(bounds),target.clone(),|p| Some(fit.paper(p)), |d| {
            let (_,i,k,kind) = target.unwrap();
            if kind == 4 { return Self::shift_all(&self.key, d); }
            let v = &self.sheet.views[i];
            if kind == 0 {
                Message::MoveOnSheet(self.key.clone(),i,[v.at[0]+d[0],v.at[1]+d[1]])
            } else if kind == 3 {
                Message::MoveTitle(self.key.clone(),i,[v.title_offset[0]+d[0],v.title_offset[1]+d[1]])
            } else {
                use crate::app::marks::MarkPick;
                let mark = if kind == 1 { MarkPick::Note(k) } else { MarkPick::Dimension(k) };
                Message::ShiftMark(self.placed[i].plan.clone(), mark, d.map(|x| x*v.scale))
            }
        }) { return Some(a); }
        // a page of the booklet: the wheel and the middle button scroll the booklet, not the page
        if self.booklet && matches!(event, iced::Event::Mouse(mouse::Event::WheelScrolled { .. } | mouse::Event::ButtonPressed(mouse::Button::Middle))) {
            return None;
        }
        match event {
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = cursor.position_in(bounds)?;
                let steps = match delta { mouse::ScrollDelta::Lines { y, .. } => *y, mouse::ScrollDelta::Pixels { y, .. } => *y/50. };
                let zoom = (self.zoom * 1.2_f64.powf(f64::from(steps))).clamp(0.2, 400.);
                let anchor = fit.paper(at);
                let next = Fit::of(self.sheet.paper, bounds.size()).navigated(bounds.size(), zoom, [0.;2]).point(anchor);
                Some(canvas::Action::publish(Message::NavigateSheet { zoom, pan: [f64::from(at.x-next.x), f64::from(at.y-next.y)] }).and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => {
                state.panning = Some((cursor.position_in(bounds)?, self.pan));
                Some(canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)) => {
                state.panning.take().map(|_| canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.panning.is_some() => {
                let (start, original) = state.panning?;
                let at = cursor.position_from(bounds.position())?;
                Some(canvas::Action::publish(Message::NavigateSheet { zoom: self.zoom, pan: [original[0]+f64::from(at.x-start.x), original[1]+f64::from(at.y-start.y)] }).and_capture())
            }
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Character(c), .. }) if c.eq_ignore_ascii_case("f") && cursor.is_over(bounds) => {
                Some(canvas::Action::publish(Message::Fit).and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if self.carrying.is_some() => {
                state.carry = cursor.position_in(bounds);
                Some(canvas::Action::request_redraw())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if self.carrying.is_some() => {
                let view = self.carrying.as_ref()?.0.clone();
                let at = fit.paper(cursor.position_in(bounds)?);
                Some(canvas::Action::publish(Message::DropOnSheet(view, at)).and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(drag) = &mut state.over {
                    // (also beyond the edge of the canvas)
                    return Some(self.dragged(drag, &fit, cursor.position_from(bounds.position())?));
                }
                let at = cursor.position_in(bounds).map(|p| fit.paper(p));
                if let (Some((i, k, grip)), Some(at)) = (state.note_drag, at) {
                    let q = self.to_model(i, at);
                    let target = [q[0] + grip[0], q[1] + grip[1]];
                    return Some(canvas::Action::publish(Message::MoveNote(self.placed[i].plan.clone(), k, target)).and_capture());
                }
                if let (Some((i, side)), Some(at)) = (state.crop, at) {
                    let plan = self.placed.get(i)?.plan.clone();
                    return Some(canvas::Action::publish(Message::CropPlan(plan, Some(self.crop_to(i, side, at)))).and_capture());
                }
                if let (Some((i, grip)), Some(at)) = (state.title_drag, at) {
                    return Some(canvas::Action::publish(Message::MoveTitle(self.key.clone(), i, [at[0] + grip[0], at[1] + grip[1]])).and_capture());
                }
                if let (Some((i, grip)), Some(at)) = (state.drag, at) {
                    let to = [at[0] + grip[0], at[1] + grip[1]];
                    return Some(canvas::Action::publish(Message::DragOnSheet(self.key.clone(), i, to)).and_capture());
                }
                if self.reference_pick.is_some() { return Some(canvas::Action::request_redraw()); }
                let free = at.filter(|_| !self.busy());
                let over = free.and_then(|a| self.field_at(a)).map(|(f, _)| f);
                let block = !self.booklet && over.is_none() && free.is_some_and(|a| self.block_at(a, 5.0 / fit.scale));
                if (over, block) != (state.over_field, state.over_block) {
                    (state.over_field, state.over_block) = (over, block);
                    return Some(canvas::Action::request_redraw());
                }
                let hover = at.and_then(|a| self.view_at(a));
                if self.busy() {
                    // on the view of the first point, else on the view under the pointer
                    let view = state.first.map(|(i, _)| i).or(hover);
                    state.aim = view.zip(at).map(|(i, a)| (i, self.snap(i, a, &fit)));
                    state.hover = hover;
                    return Some(canvas::Action::request_redraw());
                }
                (hover != state.hover).then(|| {
                    state.hover = hover;
                    canvas::Action::request_redraw()
                })
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = fit.paper(cursor.position_in(bounds)?);
                if let Some((i, k)) = self.reference_pick {
                    if self.view_at(at) != Some(i) { return Some(canvas::Action::request_redraw().and_capture()); }
                    let placed = &self.placed[i];
                    let hit = self.witness_hit(&fit, i, k, fit.point(at));
                    return Some(match crate::app::marks::witness_click(&placed.plan, k, placed.dimensions.get(k)?, hit, self.snap(i, at, &fit)) {
                        Some(message) => canvas::Action::publish(message).and_capture(),
                        None => canvas::Action::capture(),
                    });
                }
                if let Some(wording) = &self.noting {
                    let i = self.view_at(at)?;
                    let view = self.placed.get(i)?.plan.clone();
                    return Some(canvas::Action::publish(Message::AddNote(view, self.to_model(i, at), wording.clone())).and_capture());
                }
                if self.busy() {
                    let i = state.first.map(|(i, _)| i).or_else(|| self.view_at(at))?;
                    // a section is drawn on a floor plan
                    if self.section_tool && !self.placed.get(i)?.is_plan {
                        return None;
                    }
                    let point = self.snap(i, at, &fit);
                    return match state.first.take() {
                        None => {
                            state.first = Some((i, point));
                            Some(canvas::Action::request_redraw().and_capture())
                        }
                        Some((_, from)) if self.section_tool => Some(canvas::Action::publish(Message::NewSection(from, point, self.word)).and_capture()),
                        Some((_, from)) => {
                            let plan = self.placed.get(i)?.plan.clone();
                            Some(canvas::Action::publish(Message::AddDimension(plan, from, point)).and_capture())
                        }
                    };
                }
                // a field of the title block: typed into from what it says
                if let Some((field, _)) = self.field_at(at) {
                    return Some(canvas::Action::publish(Message::TypeTitle(self.key.clone(), field)).and_capture());
                }
                // a page of the booklet: a double click opens the sheet in its tab
                if self.booklet {
                    let last = state.last_view_click.take().filter(|(sheet, _, _)| *sheet == self.key).map(|(_, _, click)| click);
                    let click = iced::advanced::mouse::Click::new(cursor.position_in(bounds)?, mouse::Button::Left, last);
                    if click.kind() == iced::advanced::mouse::click::Kind::Double {
                        return Some(canvas::Action::publish(Message::OpenDocSheet(self.key.clone())).and_capture());
                    }
                    state.last_view_click = Some((self.key.clone(), 0, click));
                    return None;
                }
                // a crop handle of the picked view, a dimension, else a view (which a drag then
                // moves), else nothing
                if let Some(handle) = self.handle_at(&fit, fit.point(at)) {
                    state.crop = Some(handle);
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let press = cursor.position_in(bounds)?;
                // with Ctrl or Shift: a click adds or takes away, a drag draws a box, also over a view
                if self.adds {
                    state.over = Some(SheetDrag::Box { from: press, to: press, adds: true });
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let previous = state.last_view_click.take();
                if let Some(i) = self.view_at(at) {
                    let last = previous.filter(|(sheet, index, _)| sheet == &self.key && *index == i);
                    let click = iced::advanced::mouse::Click::new(cursor.position_in(bounds)?, mouse::Button::Left, last.map(|(_, _, click)| click));
                    if click.kind() == iced::advanced::mouse::click::Kind::Double {
                        state.drag = None;
                        state.title_drag = None;
                        state.note_drag = None;
                        return Some(canvas::Action::publish(Message::OpenPlan(self.placed[i].plan.clone())).and_capture());
                    }
                    state.last_view_click = Some((self.key.clone(), i, click));
                }
                let under = self.pick_at(&fit, at);
                // one of several that are picked: a drag moves all of them
                if let Some(on) = under.filter(|pick| several && self.is_picked(*pick)) {
                    state.over = Some(SheetDrag::Picked { on, from: press, last: None });
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                match under {
                    // a title: a drag moves it alone, along with its view it goes when that is dragged
                    Some(SheetPick::Title(i)) => {
                        let offset = self.sheet.views[i].title_offset;
                        state.title_drag = Some((i, [offset[0] - at[0], offset[1] - at[1]]));
                    }
                    Some(SheetPick::Note(i, k)) => {
                        let q = self.to_model(i, at);
                        let pos = self.placed[i].notes[k].at;
                        state.note_drag = Some((i, k, [pos[0] - q[0], pos[1] - q[1]]));
                    }
                    Some(SheetPick::View(i)) => {
                        let middle = self.sheet.views[i].at;
                        state.drag = Some((i, [middle[0] - at[0], middle[1] - at[1]]));
                    }
                    Some(_) => {}
                    // the title block and its frame are picked as one, beside the fields to type in
                    None if self.block_at(at, 5.0 / fit.scale) => {
                        return Some(canvas::Action::publish(Message::PickOnSheet(Some(SheetPick::Block))).and_capture());
                    }
                    // beside all of it: a drag draws a selection box
                    None => {
                        state.over = Some(SheetDrag::Box { from: press, to: press, adds: false });
                        let inside = at[0] >= 0. && at[1] >= 0. && at[0] <= self.sheet.paper[0] && at[1] <= self.sheet.paper[1];
                        let pick = inside.then_some(SheetPick::Paper);
                        return Some(if self.picks.as_slice() != pick.as_slice() {
                            canvas::Action::publish(Message::PickOnSheet(pick)).and_capture()
                        } else {
                            canvas::Action::capture()
                        });
                    }
                }
                Some(canvas::Action::publish(Message::PickOnSheet(under)).and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(drag) = state.over.take() {
                    return Some(self.let_go(drag, &fit));
                }
                // (a text and a crop follow the pointer: all of that is one step)
                if state.note_drag.take().is_some() | state.crop.take().is_some() {
                    state.drag = None;
                    return Some(canvas::Action::publish(Message::DragDone));
                }
                state.title_drag = None;
                state.drag.take().map(|_| canvas::Action::request_redraw())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) | iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Enter), .. })
                if self.reference_pick.is_some() => Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()),
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }) => {
                if self.reference_pick.is_some() { return Some(canvas::Action::publish(Message::ArmDimensionReference(None)).and_capture()); }
                if state.first.take().is_some() || state.over.take_if(|d| matches!(d, SheetDrag::Box { .. })).is_some() {
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if self.section_tool {
                    return Some(canvas::Action::publish(Message::SectionTool(false)).and_capture());
                }
                if self.noting.is_some() {
                    return Some(canvas::Action::publish(Message::NoteTool(false)).and_capture());
                }
                self.tool.then(|| canvas::Action::publish(Message::DimensionTool(false)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &PaperState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("PaperDrawing");
        let p = self.palette;
        let fit = Fit::of(self.sheet.paper, bounds.size()).navigated(bounds.size(), self.zoom, self.pan);
        let mut frame = Frame::new(renderer, bounds.size());
        let label = |frame: &mut Frame, content: String, position: Point, size: f32, color: Color, align: alignment::Horizontal| {
            crate::typeface::fill_text(frame, canvas::Text {
                content,
                position,
                align_x: align.into(),
                align_y: alignment::Vertical::Bottom,
                size: iced::Pixels(size),
                color,
                font: openaec_ui::fonts::MEDIUM,
                ..canvas::Text::default()
            });
        };
        let rect = |lo: [f64; 2], hi: [f64; 2]| {
            let a = fit.point([lo[0], hi[1]]);
            let b = fit.point([hi[0], lo[1]]);
            (a, Size::new(b.x - a.x, b.y - a.y))
        };
        let (paper, ink) = self.colours();
        let faint = Color { a: 0.35, ..p.text_secondary };

        // the paper and its frame (10 mm, 20 mm on the binding side), the title at the lower right
        let [w, h] = self.sheet.paper;
        let (at, size) = rect([0.0, 0.0], [w, h]);
        // (not while a box is drawn: that picks what lies in it)
        if self.is_picked(SheetPick::Paper) && !matches!(state.over, Some(SheetDrag::Box { from, to, .. }) if from != to) {
            // a glow round it, and its edge blue
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(Color { a: 0.25, ..PICKED }).with_width(8.0));
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(PICKED).with_width(2.0));
        } else {
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(faint).with_width(1.0));
        }
        let (inner, inner_size) = rect([0.02, 0.01], [w - 0.01, h - 0.01]);
        if !self.block.owns_frame {
            frame.stroke(&Path::rectangle(inner, inner_size), Stroke::default().with_color(ink).with_width(1.4));
        }
        if let Some(logo) = &self.block.logo {
            logo.draw(&mut frame, |point| Some(fit.point(point)));
        }
        for polygon in &self.block.polygons {
            let path = Path::new(|builder| {
                if let Some((first, rest)) = polygon.points.split_first() {
                    builder.move_to(fit.point(*first));
                    for &p in rest { builder.line_to(fit.point(p)); }
                    builder.close();
                }
            });
            let [r,g,b] = polygon.color;
            frame.fill(&path, Color::from_rgb8(r,g,b));
        }
        for line in &self.block.lines {
            let color = line.color.map_or(ink, |[r,g,b]| Color::from_rgb8(r,g,b));
            frame.stroke(&Path::line(fit.point(line.a), fit.point(line.b)), Stroke::default().with_color(color).with_width(crate::pen::thin((line.width * fit.scale / 1000.0).max(0.25) as f32)));
        }
        for t in &self.block.texts {
            let align = match t.align {
                crate::drawing2d::Align::Left => alignment::Horizontal::Left,
                crate::drawing2d::Align::Right => alignment::Horizontal::Right,
                crate::drawing2d::Align::Center => alignment::Horizontal::Center,
            };
            let font = t.family.as_deref().map_or_else(|| if t.bold { FONT_BOLD } else { openaec_ui::fonts::MEDIUM }, |name| {
                let mut face = crate::typeface::Face::of(name);
                face.bold = t.bold;
                face.italic = t.italic;
                face.font()
            });
            let size = t.height * fit.scale / if t.family.is_some() {1.0} else {0.72};
            crate::typeface::fill_text_near(&mut frame, canvas::Text {
                content: t.text.clone(), position: fit.point(t.at), size: crate::kept_canvas::text_size(size as f32),
                font, align_x: align.into(),
                align_y: alignment::Vertical::Bottom, color: t.color.map_or(ink, |[r,g,b]| Color::from_rgb8(r,g,b)),
                ..canvas::Text::default()
            });
        }

        // the placed floor plans: their cut lines and dimensions, a frame when hovered or
        // dragged, the title under it
        for i in 0..self.sheet.views.len() {
            let (lo, hi, _) = self.frame(i);
            let (at, size) = rect(lo, hi);
            let picked = self.is_picked(SheetPick::View(i));
            let hot = state.hover == Some(i) || state.drag.is_some_and(|(d, _)| d == i) || picked;
            if hot && !self.busy() {
                let (tint, width) = if picked { (0.12, 2.5) } else { (0.04, 1.0) };
                frame.fill_rectangle(at, size, Color { a: tint, ..PICKED });
                frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(PICKED).with_width(width));
            }
            // a picked view is blue in all it shows
            let plain = ink;
            let ink = if picked { PICKED } else { plain };
            let none = Placed::default();
            let placed = self.placed.get(i).unwrap_or(&none);
            match placed.cut.as_ref().filter(|c| crate::drawing::drawn(c).next().is_some()) {
                Some(_) => {
                    let crop = placed.crop;
                    if placed.frame && crop.is_some() {
                        frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(faint).with_width(0.8));
                    }
                }
                None => {
                    if placed.frame {
                        frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(faint).with_width(1.0));
                    }
                    if placed.frame && placed.lines.is_empty() && placed.notes.is_empty() && placed.dimensions.is_empty() {
                        label(&mut frame, self.empty.clone(), Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0), 11.0, p.text_muted, alignment::Horizontal::Center);
                    }
                }
            }
            crate::app::marks::draw_shape_fills(&mut frame, &placed.lines, &placed.shapes, ink, paper, &|q| Some(fit.point(self.to_paper(i, q))));
            crate::app::marks::draw_detail_lines(&mut frame, &placed.lines, &placed.shapes, &placed.pens, placed.marks_crop, ink, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale / 1000.0) as f32);
            crate::app::marks::draw_art(&mut frame, &placed.art, ink, paper, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale / 1000.0) as f32);
            for (k, d) in placed.dimensions.iter().enumerate() {
                let color = if self.is_picked(SheetPick::Dimension(i, k)) { PICKED } else { ink };
                let style = &self.styles[d.style.min(self.styles.len() - 1)];
                let screen = |q| fit.point(self.to_paper(i, q));
                for (interval, (actual, [a,b])) in d.intervals().enumerate() {
                    // (a turned figure is in the layer over this canvas: [`PaperLetters`])
                    let look = crate::app::marks::DimensionLook { kept: true, ..interval_look(&fit, d, interval, style, paper) };
                    crate::app::marks::draw_interval_px(&mut frame, screen(a), screen(b), actual.map(screen), interval == 0,
                        d.interval_value(a,b,style), color, look);
                }
            }
            for d in &placed.datums {
                // (its line and bubbles are in the layer under this canvas: [`PaperUnder`])
                let line = self.datum_line(&fit, i, d);
                crate::app::marks::draw_datum_name(&mut frame, &line, &d.name, d.level.is_some(), d.bare, (fit.scale / 1000.0) as f32, &placed.rules.grid, ink, Color::WHITE, crate::app::marks::GridMark::default());
            }
            for (k, note) in placed.notes.iter().enumerate() {
                if crate::drawing2d::crop_segment(note.at, note.at, placed.marks_crop).is_none() { continue; }
                let picked = self.is_picked(SheetPick::Note(i, k));
                let at = fit.point(self.to_paper(i, note.at));
                // (a turned one is in the layer over this canvas: [`PaperLetters`])
                if !crate::app::marks::is_turned(note) {
                    if placed.clears_texts {
                        crate::app::marks::clear_behind(&mut frame, at, note, Self::note_size(&fit, note), paper);
                    }
                    let at = if note.level { crate::app::marks::draw_level_mark(&mut frame, at, Self::note_size(&fit, note), if picked { PICKED } else { ink }) } else { at };
                    crate::app::marks::draw_paper_note(&mut frame, at, note, Self::note_size(&fit, note), if picked { PICKED } else { ink }, note.angle as f32);
                }
                if let Some(b) = picked.then(|| self.note_box(&fit, i, k)).flatten() {
                    frame.stroke(&Path::rectangle(b.position(), b.size()), Stroke::default().with_color(PICKED).with_width(1.0));
                }
            }
            // the sections drawn on this floor plan
            for (label, from, to) in &placed.sections {
                draw_section_mark(&mut frame, &fit, self.to_paper(i, *from), self.to_paper(i, *to), label.clone(), &placed.rules.section, ink);
            }
            if !placed.caption { continue; }
            let chosen = self.is_picked(SheetPick::Title(i));
            if let Some((lo, hi)) = self.title_box(i).filter(|_| chosen) {
                let (at, size) = rect(lo, hi);
                frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(PICKED).with_width(1.0));
            }
            let lit = if chosen || (hot && !self.busy()) { PICKED } else { ink };
            if let Some((pos, note)) = &placed.title {
                crate::app::marks::draw_paper_note(&mut frame, fit.point(*pos), note, Self::note_size(&fit, note), lit, 0.);
                continue;
            }
            let Some(title) = self.title(i) else { continue };
            for (k, (at, size, words)) in title.rows.into_iter().enumerate() {
                label(&mut frame, words, fit.point(at), (size * fit.scale / 0.72) as f32, if k == 0 || chosen || picked { lit } else { p.text_secondary }, alignment::Horizontal::Left);
            }
            if let Some((a, b, width)) = title.line {
                frame.stroke(&Path::line(fit.point(a), fit.point(b)), Stroke::default().with_color(lit).with_width((width * fit.scale / 1000.0).max(0.5) as f32));
            }
        }

        // the crop handles of the picked view
        if let Some(SheetPick::View(i)) = self.pick.filter(|_| !self.busy()) {
            if i < self.sheet.views.len() {
                for (_, at) in self.handles(i) {
                    let c = fit.point(at);
                    frame.fill_rectangle(Point::new(c.x - 4.0, c.y - 4.0), Size::new(8.0, 8.0), paper);
                    frame.stroke(&Path::rectangle(Point::new(c.x - 4.0, c.y - 4.0), Size::new(8.0, 8.0)), Stroke::default().with_color(PICKED).with_width(1.5));
                }
            }
        }

        // the view carried from the Views list: its frame at 1:100 under the pointer
        if let (Some((_, name, extent)), Some(c)) = (&self.carrying, state.carry) {
            let half = match extent {
                Some((lo, hi)) => [(hi[0] - lo[0]) as f64 / 2.0 / crate::document::SHEET_SCALE + FRAME, (hi[1] - lo[1]) as f64 / 2.0 / crate::document::SHEET_SCALE + FRAME],
                None => [0.02, 0.015],
            };
            let at = fit.paper(c);
            let (corner, size) = rect([at[0] - half[0], at[1] - half[1]], [at[0] + half[0], at[1] + half[1]]);
            frame.fill_rectangle(corner, size, Color { a: 0.08, ..p.accent });
            let mut dashed = Stroke::default().with_color(p.accent).with_width(1.5);
            dashed.line_dash = canvas::LineDash { segments: &[6.0, 4.0], offset: 0 };
            frame.stroke(&Path::rectangle(corner, size), dashed);
            label(&mut frame, name.clone(), Point::new(corner.x, corner.y + size.height + 16.0), 12.0, p.accent, alignment::Horizontal::Left);
        }

        // the witness lines being edited
        if let Some((i, k)) = self.reference_pick {
            if let Some(d) = self.placed.get(i).and_then(|v| v.dimensions.get(k)) {
                let lines = crate::app::marks::witnesses(d, &|q| Some(fit.point(self.to_paper(i, q))), (fit.scale * d.paper_offset()) as f32);
                let lit = cursor.position_in(bounds).and_then(|at| self.witness_hit(&fit, i, k, at));
                crate::app::marks::draw_witness_grips(&mut frame, &lines, lit, p.accent, paper);
            }
        }

        // the dimension or section being made: from the first point to where the pointer snaps
        if self.busy() {
            if let Some((i, q)) = state.aim {
                let c = fit.point(self.to_paper(i, q));
                frame.stroke(&Path::circle(c, 4.0), Stroke::default().with_color(p.accent).with_width(1.5));
                if let Some((j, from)) = state.first.filter(|(j, _)| *j == i) {
                    if self.section_tool {
                        draw_section_mark(&mut frame, &fit, self.to_paper(j, from), self.to_paper(i, q), String::new(), &crate::drawing2d::Rules::default().section, p.accent);
                    } else {
                        let length = Dimension { from, to: q, style: 0, anchors: [None, None], chain: None }.length();
                        draw_dimension(&mut frame, &fit, self.to_paper(j, from), self.to_paper(i, q), length, p.accent, &self.styles[0]);
                    }
                }
            }
            if let Some((i, from)) = state.first {
                frame.fill(&Path::circle(fit.point(self.to_paper(i, from)), 3.0), p.accent);
            }
        }
        // the title block and its frame as one, picked or under the pointer; picked, each field of
        // it that can be typed into
        let block = self.is_picked(SheetPick::Block);
        if block || state.over_block {
            let color = if block { PICKED } else { Color { a: 0.6, ..PICKED } };
            for (a, b) in self.frame_lines() {
                frame.stroke(&Path::line(fit.point(a), fit.point(b)), Stroke::default().with_color(color).with_width(if block { 2.0 } else { 1.5 }));
            }
            let [lo, hi] = self.block.bounds;
            let (at, size) = rect(lo, hi);
            frame.fill_rectangle(at, size, Color { a: 0.05, ..PICKED });
        }
        if block {
            for (_, [lo, hi], _) in &self.block.fields {
                let (at, size) = rect(*lo, *hi);
                frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(Color { a: 0.35, ..PICKED }).with_width(1.0));
            }
        }
        // the field of the title block under the pointer
        let shown = |field| self.block.fields.iter().find(|(f, _, _)| *f == field);
        if let Some((_, [lo, hi], _)) = state.over_field.filter(|f| self.typing != Some(*f)).and_then(shown) {
            let (at, size) = rect(*lo, *hi);
            frame.fill_rectangle(at, size, Color { a: 0.12, ..TYPED });
            frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(TYPED).with_width(1.0));
        }
        state.movement.draw(&mut frame, PICKED);
        if let Some(drag) = state.over {
            self.draw_box(&mut frame, drag);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &PaperState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let fit = Fit::of(self.sheet.paper, bounds.size()).navigated(bounds.size(), self.zoom, self.pan);
        if state.panning.is_some() { return mouse::Interaction::Grabbing; }
        let handle = state.crop.map(|(_, side)| side).or_else(|| cursor.position_in(bounds).and_then(|p| self.handle_at(&fit, p)).map(|(_, side)| side));
        match handle.filter(|_| !self.busy()) {
            Some(Side::Left | Side::Right) => return mouse::Interaction::ResizingHorizontally,
            Some(Side::Bottom | Side::Top) => return mouse::Interaction::ResizingVertically,
            None => {}
        }
        if matches!(state.over, Some(SheetDrag::Box { .. })) {
            return mouse::Interaction::Crosshair;
        }
        if self.carrying.is_some() && cursor.is_over(bounds) {
            return mouse::Interaction::Grabbing;
        }
        if !self.busy() && state.drag.is_none() {
            if state.over_field.is_some() { return mouse::Interaction::Text; }
            if state.over_block { return mouse::Interaction::Pointer; }
        }
        match (self.busy(), state.drag, state.hover) {
            (true, _, _) => mouse::Interaction::Crosshair,
            (false, Some(_), _) => mouse::Interaction::Grabbing,
            (false, None, Some(_)) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}

/// A section's line on a floor plan between two paper points: dash-dot, with its letter at both
/// ends and an arrow at each end towards where it looks (its left).
/// A section's mark on a sheet: its line as `line` draws it (in its colour where it has one,
/// else `color`), an arrow at each end the way it looks and its letter past them.
pub(crate) fn draw_section_mark(frame: &mut Frame, fit: &Fit, from: [f64; 2], to: [f64; 2], letter: String, line: &bim_library::drawing::Drawn, color: Color) {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let run = dx.hypot(dy);
    if run <= 0.0 {
        return;
    }
    let n = [-dy / run, dx / run];
    let dash = dashes_on_screen(line, fit.scale);
    let color = line.colour.map_or(color, |c| Color::from_rgb8(c[0], c[1], c[2]));
    let stroke = stroke_of(line, color, fit.scale, &dash);
    let width = stroke.width;
    frame.stroke(&Path::line(fit.point(from), fit.point(to)), stroke);
    let arrow = 0.005;
    for end in [from, to] {
        let tip = [end[0] + n[0] * arrow, end[1] + n[1] * arrow];
        frame.stroke(&Path::line(fit.point(end), fit.point(tip)), Stroke::default().with_color(color).with_width(width * 1.6));
        if !letter.is_empty() {
            let at = fit.point([end[0] + n[0] * arrow * 1.8, end[1] + n[1] * arrow * 1.8]);
            frame.fill_text(canvas::Text {
                content: letter.clone(),
                position: at,
                align_x: alignment::Horizontal::Center.into(),
                align_y: alignment::Vertical::Center,
                size: iced::Pixels(11.0),
                color,
                font: openaec_ui::fonts::MEDIUM,
                ..canvas::Text::default()
            });
        }
    }
}

/// A dimension between two paper points: the dimension line [`DIMENSION_OFFSET`] to the left of
/// from → to, extension lines from the points to just past it, a slash at each end, and the
/// length in millimetres over the middle.
pub(crate) fn draw_dimension(frame: &mut Frame, fit: &Fit, from: [f64; 2], to: [f64; 2], length: f64, color: Color, style: &crate::document::DimensionStyle) {
    crate::app::marks::draw_dimension_px(frame, fit.point(from), fit.point(to), length, color, dimension_look(fit, style));
}

/// How interval `k` of dimension `d` is drawn on a sheet.
fn interval_look<'a>(fit: &Fit, d: &Dimension, k: usize, style: &'a crate::document::DimensionStyle, paper: Color) -> crate::app::marks::DimensionLook<'a> {
    crate::app::marks::DimensionLook { offset: (fit.scale * d.paper_offset()) as f32, shift: (fit.scale * d.figure_shift(k)) as f32, behind: Some(paper), ..dimension_look(fit, style) }
}

pub(crate) fn dimension_look<'a>(fit: &Fit, style: &'a crate::document::DimensionStyle) -> crate::app::marks::DimensionLook<'a> {
    let px = |m: f64| (m * fit.scale) as f32;
    crate::app::marks::DimensionLook { offset: px(DIMENSION_OFFSET), paper: fit.scale as f32, size: px(style.paper_font_size()), shift: 0.0, behind: None, kept: false, style }
}

/// The sheets of the document in the explorer's Views tab: each opens in its tab; New sheet.
pub(crate) fn sheets_list<'a>(app: &App, p: Palette, l: Language, mut body: iced::widget::Column<'a, Message>) -> iced::widget::Column<'a, Message> {
    // (those of an assembly stand with it)
    for sheet in app.document.sheets().iter().filter(|s| app.assembly_of_sheet(&s.path).is_none()) {
        let active = app.active_doc_sheet.as_deref() == Some(sheet.path.as_str());
        let title = text(format!("{}  {}", sheet.number, sheet.name)).size(12).color(if active { p.accent } else { p.text }).width(Fill);
        let count = text(sheet.views.len().to_string()).size(11).color(p.text_muted);
        let open = button(row![title, count].spacing(6).align_y(Center))
            .padding([3, 6])
            .width(Fill)
            .style(move |_, s| if active { p.ribbon_button(true, s) } else { p.row_button(s) })
            .on_press(Message::OpenDocSheet(Arc::from(sheet.path.as_str())));
        let close = iced::widget::svg(iced::widget::svg::Handle::from_memory(openaec_ui::icons::Icon::Close.bytes()))
            .width(12)
            .height(12)
            .style(move |_, _| iced::widget::svg::Style { color: Some(p.text_secondary) });
        let remove = button(close).padding(3).style(move |_, s| p.row_button(s)).on_press(Message::RemoveSheet(Arc::from(sheet.path.as_str())));
        body = body.push(container(row![open, remove].spacing(4).align_y(Center)).padding(iced::Padding { top: 0.0, right: 4.0, bottom: 0.0, left: 8.0 }));
    }
    let plus = || iced::widget::svg(crate::icons::handle(crate::icons::ADD)).width(12).height(12).style(move |_, _| iced::widget::svg::Style { color: Some(p.accent) });
    body = body.push(
        button(row![plus(), text(l.text("Nieuw blad", "New sheet")).size(12).color(p.text).font(FONT_BOLD)].spacing(6).align_y(Center))
            .padding([4, 8])
            .width(Fill)
            .style(move |_, s| p.row_button(s))
            .on_press(Message::NewSheet(l.text("Tekenblad", "Sheet"))),
    );
    // the views on no sheet yet, on new sheets
    let (plans, sections) = app.unplaced_views();
    let loose = plans.len() + sections.len();
    if loose > 0 {
        let label = text(l.text("Losse weergaven op bladen zetten", "Put loose views on sheets")).size(12).color(p.text).width(Fill);
        let names = [l.text("Plattegronden", "Floor plans"), l.text("Doorsneden en aanzichten", "Sections and elevations")];
        body = body.push(
            button(row![plus(), label, text(loose.to_string()).size(11).color(p.text_muted)].spacing(6).align_y(Center))
                .padding([4, 8])
                .width(Fill)
                .style(move |_, s| p.row_button(s))
                .on_press(Message::FillSheets(names)),
        );
    }
    body
}
