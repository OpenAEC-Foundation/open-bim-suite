//! Sheets and what stands on them: opening and closing a sheet or the booklet, picking and
//! removing what is placed, placing views, legends, notes and schedules, and the scale of a view.

use super::*;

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
    pub(super) fn made_schedules(&self) -> [(&'static str, &str); 6] {
        let m = &self.modeller;
        [("piles", &m.pile_schedule), ("caps", &m.cap_schedule), ("bars", &m.bar_schedule), ("bolts", &m.bolt_schedule), ("plates", &m.plate_schedule), ("planks", &m.plank_schedule)].map(|(of, name)| (of, name.as_str()))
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
    pub(super) fn drop_title(&mut self, sheet: &str, index: usize) {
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
    pub(super) fn follow_sheet_scale(&mut self, path: &str) {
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
}
