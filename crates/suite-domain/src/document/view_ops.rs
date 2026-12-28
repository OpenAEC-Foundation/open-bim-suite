use super::*;

/// Where a view keeps the frame of its crop while it shows all there is, in its presentation.
const CROP_KEPT: &str = "cropKept";

/// Whether a view can be cropped to this: at least 10 cm each way.
fn wide_enough((lo, hi): &([f64; 2], [f64; 2])) -> bool {
    lo.iter().chain(hi).all(|v| v.is_finite()) && hi[0] - lo[0] >= 0.1 && hi[1] - lo[1] >= 0.1
}

impl Document {
    /// The floor plans, in the order they were made.
    pub fn plans(&self) -> &[PlanView] {
        &self.plans
    }

    /// The floor plan at `path`.
    pub fn plan(&self, path: &str) -> Option<&PlanView> {
        self.plans.iter().find(|p| p.path == path)
    }

    /// Makes a floor plan of the level at `path`, named after the level (with a number when the
    /// level has one already), and gives its path.
    pub fn add_plan(&mut self, level: &str) -> Option<String> {
        self.add_plan_of(level, PlanKind::Floor, "")
    }

    /// Makes a plan of `kind` of the level at `path` with that kind's cut and depth, and gives its
    /// path. A floor plan is named after the level, another kind `<level> (<word>)`; a number
    /// follows when that name is taken.
    pub fn add_plan_of(&mut self, level: &str, kind: PlanKind, word: &str) -> Option<String> {
        let level_name = self.level(level)?.name.clone();
        let base = if kind == PlanKind::Floor || word.trim().is_empty() { level_name } else { format!("{level_name} ({})", word.trim()) };
        let (cut, depth) = self.plan_defaults(level, kind);
        let mut name = base.clone();
        let mut n = 1;
        while self.plans.iter().any(|p| same_name(&p.name, &name)) {
            n += 1;
            name = format!("{base} ({n})");
        }
        let path = self.new_path("plan", level);
        self.plans.push(PlanView { orthophoto: None, images: Vec::new(), path: path.clone(), name, level: level.to_string(), kind, cut, depth, scale: SHEET_SCALE, drawing: None, presentation: Value::Null, dimensions: Vec::new(), notes: Vec::new(), labels: Vec::new(), lines: Vec::new(), line_types: Vec::new(), shapes: Vec::new(), tags: Vec::new(), pile_symbols: kind.structural(), pile_tag_marks: false, pile_offsets: Default::default(), pile_tags: Vec::new(), tag_targets: Vec::new(), symbol_hits: Vec::new(), symbol_pens: Vec::new(), corner_labels: false, office_symbol_lines: 0, symbol_fills: Vec::new(), scheme_fills: Vec::new(), scheme_notes: Vec::new(), symbols: Vec::new(), fills: Vec::new(), crop: None, discipline: None, layers: LayerSwitches::new(), hidden: Arc::default() });
        Some(path)
    }

    /// The cut and depth a new plan of `kind` of the level at `level` gets: a ceiling plan looks
    /// up from its cut to the next level, else [`CEILING_DEPTH`].
    pub(super) fn plan_defaults(&self, level: &str, kind: PlanKind) -> (f64, f64) {
        match kind {
            PlanKind::Floor => (PLAN_CUT, PLAN_DEPTH),
            PlanKind::Structural => (PLAN_CUT, STRUCTURAL_DEPTH),
            // cut as far under the level as a structural plan looks, up to the level
            PlanKind::StructuralUp => (-STRUCTURAL_DEPTH, STRUCTURAL_DEPTH),
            PlanKind::Ceiling => {
                let z = self.level(level).map_or(0.0, |l| l.elevation);
                let next = self.levels.iter().map(|l| l.elevation).filter(|&e| e > z + CEILING_CUT + 0.05).fold(f64::INFINITY, f64::min);
                (CEILING_CUT, if next.is_finite() { micrometres(next - z - CEILING_CUT) } else { CEILING_DEPTH })
            }
        }
    }

    /// Keeps the view at `path`, about to be removed, for when that is taken back.
    pub(super) fn set_aside(&mut self, path: &str) {
        if let Some(plan) = self.plans.iter().find(|p| p.path == path) {
            self.aside.0.retain(|p| p.path != path);
            self.aside.0.push(plan.clone());
        }
        if let Some(section) = self.sections.iter().find(|s| s.path == path) {
            self.aside.1.retain(|s| s.path != path);
            self.aside.1.push(section.clone());
        }
        if let Some(view) = self.views_3d.iter().find(|v| v.path == path) {
            self.aside.2.retain(|v| v.path != path);
            self.aside.2.push(view.clone());
        }
    }

    /// Makes the 3D views those there were at `then`, as [`Self::set_views_there`] does the others.
    fn set_views_3d_there(&mut self, then: &super::Annotations) -> bool {
        let there: Vec<&str> = then.views_3d.iter().map(|(path, _)| path.as_str()).collect();
        if self.views_3d.iter().map(|v| v.path.as_str()).eq(there.iter().copied()) {
            return false;
        }
        let since: Vec<String> = self.views_3d.iter().map(|v| v.path.clone()).filter(|p| !there.contains(&p.as_str())).collect();
        for path in &since {
            self.remove_view_3d(path);
        }
        for path in &there {
            if self.view_3d(path).is_some() {
                continue;
            }
            if let Some(i) = self.aside.2.iter().position(|v| v.path == *path) {
                let view = self.aside.2.remove(i);
                self.views_3d.push(view);
            }
        }
        self.views_3d.sort_by_key(|v| there.iter().position(|p| *p == v.path));
        true
    }

    /// Makes the plans, sections and 3D views those there were at `then`, in that order: one
    /// removed since is back, one made since is gone. Whether anything changed.
    pub fn set_views_there(&mut self, then: &super::Annotations) -> bool {
        let in_3d = self.set_views_3d_there(then);
        let there: Vec<&str> = then.views.iter().map(|v| v.path.as_str()).collect();
        if self.plans.iter().map(|p| p.path.as_str()).chain(self.sections.iter().map(|s| s.path.as_str())).eq(there.iter().copied()) {
            return in_3d;
        }
        let since: Vec<String> = self.plans.iter().map(|p| &p.path).chain(self.sections.iter().map(|s| &s.path)).filter(|p| !there.contains(&p.as_str())).cloned().collect();
        for path in &since {
            if !self.remove_section(path) {
                self.remove_plan(path);
            }
        }
        for path in there.iter().filter(|p| self.view_name(p).is_none()).copied().collect::<Vec<_>>() {
            if let Some(i) = self.aside.0.iter().position(|p| p.path == path) {
                let plan = self.aside.0.remove(i);
                self.plans.push(plan);
            } else if let Some(i) = self.aside.1.iter().position(|s| s.path == path) {
                let section = self.aside.1.remove(i);
                self.sections.push(section);
            }
        }
        let place = |path: &str| there.iter().position(|p| *p == path);
        self.plans.sort_by_key(|p| place(&p.path));
        self.sections.sort_by_key(|s| place(&s.path));
        true
    }

    /// Before the sheets are as they were `then`: the views they had that were removed with a
    /// drawing made again are in the project again, and those a drawing made since brought (each
    /// says which drawing it is of: `drawing` in its presentation) leave it with their sheet.
    pub(super) fn swap_views(&mut self, then: &[super::Sheet]) {
        for view in then.iter().flat_map(|s| &s.views).filter(|v| self.view_name(&v.plan).is_none()).map(|v| v.plan.clone()).collect::<Vec<_>>() {
            if let Some(i) = self.aside.0.iter().position(|p| p.path == view) {
                let plan = self.aside.0.remove(i);
                self.plans.push(plan);
            } else if let Some(i) = self.aside.1.iter().position(|s| s.path == view) {
                let section = self.aside.1.remove(i);
                self.sections.push(section);
            }
        }
        let drawing = |path: &str| self.view_presentation(path)["drawing"].as_str().map(str::to_string);
        let placed = |sheets: &[super::Sheet]| sheets.iter().flat_map(|s| &s.views).map(|v| v.plan.clone()).collect::<Vec<_>>();
        let still: Vec<String> = placed(then).iter().filter_map(|v| drawing(v)).collect();
        let gone: Vec<String> = placed(&self.sheets).into_iter().filter(|v| drawing(v).is_some_and(|d| !still.contains(&d))).collect();
        for view in gone {
            if !self.remove_section(&view) {
                self.remove_plan(&view);
            }
        }
    }

    /// Removes the floor plan at `path`, and it from the sheets.
    pub fn remove_plan(&mut self, path: &str) -> bool {
        self.set_aside(path);
        let before = self.plans.len();
        self.plans.retain(|p| p.path != path);
        self.drop_orphan_plans();
        self.plans.len() < before
    }

    /// The paths of the plans, sections and sheets there are.
    pub fn page_paths(&self) -> std::collections::HashSet<String> {
        self.plans.iter().map(|p| &p.path).chain(self.sections.iter().map(|s| &s.path)).chain(self.sheets.iter().map(|s| &s.path)).cloned().collect()
    }

    /// Takes the plans, sections and sheets named in `paths` out of the document.
    pub fn take_pages(&mut self, paths: &std::collections::HashSet<String>) -> Pages {
        fn split<T>(all: &mut Vec<T>, out: impl Fn(&T) -> bool) -> Vec<T> {
            let (gone, kept) = std::mem::take(all).into_iter().partition(out);
            *all = kept;
            gone
        }
        Pages {
            plans: split(&mut self.plans, |p| paths.contains(&p.path)),
            sections: split(&mut self.sections, |s| paths.contains(&s.path)),
            sheets: split(&mut self.sheets, |s| paths.contains(&s.path)),
        }
    }

    /// Puts plans, sections and sheets taken out with [`Document::take_pages`] back, after the
    /// others.
    pub fn put_pages(&mut self, pages: &Pages) {
        self.plans.extend(pages.plans.iter().cloned());
        self.sections.extend(pages.sections.iter().cloned());
        self.sheets.extend(pages.sheets.iter().cloned());
    }

    /// The sections and elevations, in the order they were made.
    pub fn sections(&self) -> &[SectionView] {
        &self.sections
    }

    /// The section or elevation at `path`.
    pub fn section(&self, path: &str) -> Option<&SectionView> {
        self.sections.iter().find(|s| s.path == path)
    }

    /// Makes a section along `from` → `to` (at least 10 cm long), looking `depth` beyond it, and
    /// gives its path.
    pub fn add_section(&mut self, name: &str, from: [f64; 2], to: [f64; 2], depth: f64) -> Option<String> {
        self.add_section_of(SectionKind::Section, name, from, to, depth)
    }

    /// Makes a view of what view `path` shows within `crop`, called `name`, at 1 to `scale`: it
    /// cuts and shows the model as that view does, and nothing is drawn on it yet. Its path; none
    /// when `path` is no plan and no section, or the crop is empty.
    pub fn add_detail(&mut self, path: &str, name: &str, crop: ([f64; 2], [f64; 2]), scale: f64) -> Option<String> {
        let (lo, hi) = crop;
        if !(lo[0] < hi[0] && lo[1] < hi[1] && scale > 0.0) {
            return None;
        }
        let taken = |n: &str| self.plans.iter().map(|p| &p.name).chain(self.sections.iter().map(|s| &s.name)).any(|other| same_name(other, n));
        let name = bim_library::free_or_numbered(name, |n| format!("{name} ({n})"), taken);
        let new = self.new_path("detail", &name);
        // (its look stays; what was drawn for the other scale, and where that stood, does not)
        let bare = |shown: &Value| {
            let mut out = shown.clone();
            if let Some(all) = out.as_object_mut() {
                all.retain(|key, _| matches!(key.as_str(), "drawingStyle" | "look" | "grids" | "section_marks" | "sheet_frame" | "sheet_caption" | "template") || key == crate::drawing::view_look::CLASSES);
                if let Some(look) = all.get_mut("look").and_then(Value::as_object_mut) {
                    look.remove("runs");
                }
            }
            out
        };
        if let Some(from) = self.plans.iter().find(|p| p.path == path) {
            let of = PlanView { path: new.clone(), name, scale, presentation: bare(&from.presentation), images: Vec::new(), orthophoto: None, dimensions: Vec::new(), notes: Vec::new(), labels: Vec::new(), lines: Vec::new(), line_types: Vec::new(), shapes: Vec::new(), tags: Vec::new(), pile_tags: Vec::new(), tag_targets: Vec::new(), symbol_hits: Vec::new(), symbol_fills: Vec::new(), scheme_fills: Vec::new(), scheme_notes: Vec::new(), symbols: Vec::new(), office_symbol_lines: 0, fills: Vec::new(), crop: Some(crop), ..from.clone() };
            self.plans.push(of);
        } else {
            let from = self.sections.iter().find(|s| s.path == path)?;
            let of = SectionView { path: new.clone(), name, scale, presentation: bare(&from.presentation), dimensions: Vec::new(), notes: Vec::new(), labels: Vec::new(), lines: Vec::new(), line_types: Vec::new(), shapes: Vec::new(), fills: Vec::new(), crop: Some(crop), ..from.clone() };
            self.sections.push(of);
        }
        Some(new)
    }

    /// Makes a view that shows nothing of the model, to draw a legend or a note on, at full size.
    pub fn add_empty_view(&mut self, level: &str, name: &str) -> Option<String> {
        let path = self.add_plan_of(level, PlanKind::Floor, "")?;
        let plan = self.plans.iter_mut().find(|p| p.path == path)?;
        plan.presentation = serde_json::json!({"legend": {}, "grids": false, "section_marks": false});
        (plan.scale, plan.crop) = (1.0, Some(([0.0; 2], [0.2, 0.15])));
        let taken = |n: &str| self.plans.iter().any(|p| p.path != path && same_name(&p.name, n));
        let name = bim_library::free_or_numbered(name, |n| format!("{name} ({n})"), taken);
        self.set_view_name(&path, &name);
        Some(path)
    }

    /// Makes a section or elevation along `from` → `to` (at least 10 cm long), looking `depth`
    /// beyond it, and gives its path.
    pub fn add_section_of(&mut self, kind: SectionKind, name: &str, from: [f64; 2], to: [f64; 2], depth: f64) -> Option<String> {
        let finite = from.iter().chain(&to).chain([&depth]).all(|v| v.is_finite());
        if !finite || (to[0] - from[0]).hypot(to[1] - from[1]) < 0.1 || depth <= 0.0 {
            return None;
        }
        let path = self.new_path("section", name);
        self.sections.push(SectionView { path: path.clone(), name: name.to_string(), kind, from, to, depth, scale: SHEET_SCALE, drawing: None, presentation: Value::Null, dimensions: Vec::new(), notes: Vec::new(), labels: Vec::new(), lines: Vec::new(), line_types: Vec::new(), ty: None, shapes: Vec::new(), fills: Vec::new(), crop: None, discipline: None, layers: LayerSwitches::new(), hidden: Arc::default(), own: OwnMarks::default() });
        Some(path)
    }

    /// Gives section or elevation `path` the line `from` → `to` (at least 10 cm long), keeping how
    /// far it looks and what is drawn on it. False for a line too short or not finite, or a path
    /// that is no section.
    pub fn set_section_line(&mut self, path: &str, from: [f64; 2], to: [f64; 2]) -> bool {
        if !from.iter().chain(&to).all(|v| v.is_finite()) || (to[0] - from[0]).hypot(to[1] - from[1]) < 0.1 {
            return false;
        }
        let Some(s) = self.sections.iter_mut().find(|s| s.path == path) else { return false };
        (s.from, s.to) = (from, to);
        true
    }

    /// Makes section `path` a level one, cut at height `z` (the model's) and looking down; false for
    /// a height that is no number, no change, and what is no section.
    pub fn set_section_level(&mut self, path: &str, z: f64) -> bool {
        let Some(s) = self.sections.iter_mut().find(|s| s.path == path && s.kind == SectionKind::Section) else { return false };
        if !z.is_finite() || s.level() == Some(z) {
            return false;
        }
        if !s.presentation.is_object() {
            s.presentation = serde_json::json!({});
        }
        s.presentation["cut_level"] = z.into();
        true
    }

    /// Gives section or elevation `path` the depth it looks beyond its line (metres, above zero).
    pub fn set_section_depth(&mut self, path: &str, depth: f64) -> bool {
        if !(depth.is_finite() && depth > 0.0) {
            return false;
        }
        let Some(s) = self.sections.iter_mut().find(|s| s.path == path) else { return false };
        s.depth = depth;
        true
    }

    /// Makes section or elevation `path` look the other way: its line runs the other way, so it
    /// looks to the other side. What is drawn on it (dimensions, texts, lines, fills, its crop)
    /// is mirrored with it, as the drawing is, so it stays where it was on what it is about.
    pub fn flip_section(&mut self, path: &str) -> bool {
        let Some(s) = self.sections.iter_mut().find(|s| s.path == path) else { return false };
        let length = (s.to[0] - s.from[0]).hypot(s.to[1] - s.from[1]);
        std::mem::swap(&mut s.from, &mut s.to);
        let m = |q: [f64; 2]| [length - q[0], q[1]];
        for d in &mut s.dimensions {
            d.mirror_u(length);
        }
        for n in &mut s.notes {
            n.at = m(n.at);
        }
        for l in &mut s.lines {
            *l = [m(l[0]), m(l[1])];
        }
        for f in &mut s.fills {
            f.loops.iter_mut().flatten().for_each(|q| *q = m(*q));
        }
        s.crop = s.crop.map(|(lo, hi)| {
            let (a, b) = (m(lo), m(hi));
            ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])])
        });
        true
    }

    /// The next free section name: `<word> A`, `<word> B`, ..
    pub fn next_section_name(&self, word: &str) -> String {
        let taken = |name: &str| self.sections.iter().any(|s| same_name(&s.name, name));
        (b'A'..=b'Z').map(|c| format!("{word} {}", c as char)).find(|n| !taken(n)).unwrap_or_else(|| format!("{word} {}", self.sections.len() + 1))
    }

    /// Removes a section or elevation, and it from the sheets.
    pub fn remove_section(&mut self, path: &str) -> bool {
        self.set_aside(path);
        let before = self.sections.len();
        self.sections.retain(|s| s.path != path);
        self.drop_orphan_plans();
        self.sections.len() < before
    }

    /// The 3D views, in the order they were made.
    pub fn views_3d(&self) -> &[View3d] {
        &self.views_3d
    }

    /// The 3D view at `path`.
    pub fn view_3d(&self, path: &str) -> Option<&View3d> {
        self.views_3d.iter().find(|v| v.path == path)
    }

    /// Makes a 3D view named `name` (with a number when the name is taken) that looks as `camera`
    /// within `section`, showing `layers` otherwise than the model and hiding `hidden`, and gives
    /// its path.
    pub fn add_view_3d(&mut self, name: &str, camera: Camera3d, section: Option<ViewBox>, layers: LayerSwitches, hidden: Arc<UnitKeySet>) -> String {
        let base = match name.trim() {
            "" => "3D".to_string(),
            name => name.to_string(),
        };
        let mut name = base.clone();
        let mut n = 1;
        while self.view_name_taken(&name, "") {
            n += 1;
            name = format!("{base} ({n})");
        }
        let path = self.new_path("view3d", &name);
        self.views_3d.push(View3d { path: path.clone(), name, camera, section, layers, hidden, discipline: None, analysis: None });
        path
    }

    /// The next free name of a 3D view: `<word> 1`, `<word> 2`, ..
    pub fn next_view_3d_name(&self, word: &str) -> String {
        bim_library::first_free(1, |n| format!("{word} {n}"), |name| self.view_name_taken(name, ""))
    }

    /// Lets a 3D view look as `camera`, within `section`; false when there is no such view or
    /// nothing changes.
    pub fn set_view_3d_camera(&mut self, path: &str, camera: Camera3d, section: Option<ViewBox>) -> bool {
        let Some(view) = self.views_3d.iter_mut().find(|v| v.path == path) else { return false };
        if view.camera == camera && view.section == section {
            return false;
        }
        (view.camera, view.section) = (camera, section);
        true
    }

    /// Lets a 3D view show `analysis` of the loads and results (none: it has no say in them);
    /// false when there is no such view or nothing changes.
    pub fn set_view_3d_analysis(&mut self, path: &str, analysis: Option<crate::structural::diagrams::Shown>) -> bool {
        let Some(view) = self.views_3d.iter_mut().find(|v| v.path == path) else { return false };
        if view.analysis == analysis {
            return false;
        }
        view.analysis = analysis;
        true
    }

    /// Removes the 3D view at `path`.
    pub fn remove_view_3d(&mut self, path: &str) -> bool {
        self.set_aside(path);
        let before = self.views_3d.len();
        self.views_3d.retain(|v| v.path != path);
        self.views_3d.len() < before
    }

    /// Whether a view other than the one at `path` has the name `name` (case does not count).
    pub fn view_name_taken(&self, name: &str, path: &str) -> bool {
        let plans = self.plans.iter().map(|p| (&p.path, &p.name));
        let sections = self.sections.iter().map(|s| (&s.path, &s.name));
        let views_3d = self.views_3d.iter().map(|v| (&v.path, &v.name));
        plans.chain(sections).chain(views_3d).any(|(p, n)| p != path && same_name(n, name))
    }

    /// The name, own layers and hidden elements of a view (a plan, section, elevation or 3D
    /// view).
    fn own(&self, path: &str) -> Option<(&str, &LayerSwitches, &Arc<UnitKeySet>)> {
        if let Some(p) = self.plan(path) {
            return Some((&p.name, &p.layers, &p.hidden));
        }
        if let Some(s) = self.section(path) {
            return Some((&s.name, &s.layers, &s.hidden));
        }
        self.view_3d(path).map(|v| (v.name.as_str(), &v.layers, &v.hidden))
    }

    /// [`Self::own`], to change.
    fn own_mut(&mut self, path: &str) -> Option<(&mut String, &mut LayerSwitches, &mut Arc<UnitKeySet>)> {
        if let Some(p) = self.plans.iter_mut().find(|p| p.path == path) {
            return Some((&mut p.name, &mut p.layers, &mut p.hidden));
        }
        if let Some(s) = self.sections.iter_mut().find(|s| s.path == path) {
            return Some((&mut s.name, &mut s.layers, &mut s.hidden));
        }
        self.views_3d.iter_mut().find(|v| v.path == path).map(|v| (&mut v.name, &mut v.layers, &mut v.hidden))
    }

    /// The name of a view (a plan, section, elevation or 3D view).
    pub fn view_name(&self, path: &str) -> Option<&str> {
        self.own(path).map(|(name, _, _)| name)
    }

    /// The scale a view's texts and dimensions are sized for (1 : this).
    pub fn view_scale(&self, path: &str) -> Option<f64> {
        self.plan(path).map(|p| p.scale).or_else(|| self.section(path).map(|s| s.scale))
    }

    /// Sets the scale a view's texts and dimensions are sized for (1 : `scale`).
    pub fn set_view_scale(&mut self, path: &str, scale: f64) -> bool {
        if !(scale.is_finite() && scale >= 1.0) {
            return false;
        }
        if let Some(p) = self.plans.iter_mut().find(|p| p.path == path) {
            p.scale = scale;
            return true;
        }
        match self.sections.iter_mut().find(|s| s.path == path) {
            Some(s) => {
                s.scale = scale;
                true
            }
            None => false,
        }
    }

    /// The kind of drawing a view was given: a key of the project's drawing standard.
    pub fn view_drawing(&self, path: &str) -> Option<&str> {
        self.plan(path).map(|p| &p.drawing).or_else(|| self.section(path).map(|s| &s.drawing))?.as_deref()
    }

    /// Updates the authored values of the selected legend or group.
    pub fn set_pile_legend_field(&mut self, path: &str, field: &PileLegendField, value: String) -> bool {
        let Some(plan) = self.plans.iter_mut().find(|p| p.path == path && p.drawing.as_deref() == Some("pile-schedule")) else { return false };
        let legend = &mut plan.presentation["legend"];
        match field {
            PileLegendField::Report => legend["report"] = value.into(),
            PileLegendField::Advice => legend["advice"] = value.into(),
            PileLegendField::Execution => legend["execution"] = value.into(),
            PileLegendField::Datum => legend["datum"] = value.into(),
            PileLegendField::Layout => {
                if value.is_empty() { legend.as_object_mut().map(|l| l.remove("layout")); } else { legend["layout"] = value.into(); }
            }
            PileLegendField::Cutoff(key) | PileLegendField::Foot(key) | PileLegendField::Uncut(key) => {
                if !legend["rows"].as_array().into_iter().flatten().any(|r| r["key"].as_str() == Some(key.as_str())) { return false; }
                let property = match field { PileLegendField::Foot(_) => "foot", PileLegendField::Uncut(_) => "uncut", _ => "cutoffs" };
                legend[property][key.as_str()] = value.into();
            }
        }
        true
    }

    /// Sets the drawing standard used by the view.
    pub fn set_view_drawing(&mut self, path: &str, kind: Option<String>) -> bool {
        if let Some(p) = self.plans.iter_mut().find(|p| p.path == path) {
            p.drawing = kind;
            return true;
        }
        match self.sections.iter_mut().find(|s| s.path == path) {
            Some(s) => {
                s.drawing = kind;
                true
            }
            None => false,
        }
    }

    pub fn view_discipline(&self, path: &str) -> Option<bim_library::drawing::Discipline> {
        self.plan(path).and_then(|v| v.discipline)
            .or_else(|| self.section(path).and_then(|v| v.discipline))
            .or_else(|| self.view_3d(path).and_then(|v| v.discipline))
    }

    pub fn set_view_discipline(&mut self, path: &str, value: Option<bim_library::drawing::Discipline>) -> bool {
        let slot = if let Some(v) = self.plans.iter_mut().find(|v| v.path == path) {
            &mut v.discipline
        } else if let Some(v) = self.sections.iter_mut().find(|v| v.path == path) {
            &mut v.discipline
        } else if let Some(v) = self.views_3d.iter_mut().find(|v| v.path == path) {
            &mut v.discipline
        } else {
            return false;
        };
        if *slot == value { return false; }
        *slot = value;
        true
    }

    /// A view's own layers (a plan's, a section's, an elevation's or a 3D view's).
    pub fn view_layers(&self, path: &str) -> Option<&LayerSwitches> {
        self.own(path).map(|(_, layers, _)| layers)
    }

    /// Gives a view its own layers; false when there is no such view or nothing changes.
    pub fn set_view_layers(&mut self, path: &str, layers: LayerSwitches) -> bool {
        let Some((_, own, _)) = self.own_mut(path) else { return false };
        if *own == layers {
            return false;
        }
        *own = layers;
        true
    }

    /// The elements a view hides (a plan's, a section's, an elevation's or a 3D view's).
    pub fn view_hidden(&self, path: &str) -> Option<&Arc<UnitKeySet>> {
        self.own(path).map(|(_, _, hidden)| hidden)
    }

    /// Gives a view the elements it hides; false when there is no such view or nothing changes.
    pub fn set_view_hidden(&mut self, path: &str, hidden: Arc<UnitKeySet>) -> bool {
        let Some((_, _, own)) = self.own_mut(path) else { return false };
        if *own == hidden {
            return false;
        }
        *own = hidden;
        true
    }

    /// Preserve old view switches when registered columns acquire their own pile layer.
    pub fn inherit_pile_visibility(&mut self) {
        for layers in self.plans.iter_mut().map(|p| &mut p.layers).chain(self.sections.iter_mut().map(|s| &mut s.layers)) {
            if let Some(shown) = layers.get("IfcColumn").copied() {
                layers.entry("IfcPile".into()).or_insert(shown);
            }
        }
    }

    /// Takes these elements out of the lists of piles of the legends: they are piles no longer.
    pub fn leave_out_of_legends(&mut self, ids: &[u64]) {
        for plan in &mut self.plans {
            if let Some(listed) = plan.presentation.pointer_mut("/legend/elementIds").and_then(|v| v.as_array_mut()) {
                listed.retain(|v| v.as_u64().is_none_or(|id| !ids.contains(&id)));
            }
        }
    }

    /// Gives every floor plan what it says and draws by itself: `of` makes them for a plan.
    pub fn set_plan_tags(&mut self, of: impl Fn(&mut PlanView) -> (Vec<Note>, Vec<[[f64; 2]; 2]>)) {
        for p in &mut self.plans {
            p.pile_tags.clear();
            p.tag_targets.clear();
            p.symbol_hits.clear();
            p.symbol_fills.clear();
            p.corner_labels = false;
            p.office_symbol_lines = 0;
            p.symbol_pens.clear();
            (p.tags, p.symbols) = of(p);
            // what its colour scheme says stays
            let legend = p.scheme_notes.clone();
            p.tags.extend(legend);
            p.append_sounding_marks();
        }
    }

    /// The images laid on a floor plan by hand, the first under the others.
    pub fn view_images(&self, path: &str) -> &[crate::raster::PlacedImage] {
        self.plan(path).map_or(&[], |p| &p.images[..])
    }

    /// Lays an image on a floor plan, over the ones it has; gives its place among them. None
    /// when the view is no floor plan.
    pub fn add_view_image(&mut self, path: &str, image: crate::raster::PlacedImage) -> Option<usize> {
        let plan = self.plans.iter_mut().find(|p| p.path == path)?;
        plan.images.push(image);
        Some(plan.images.len() - 1)
    }

    /// Gives image `k` of a floor plan the rectangle it lies in (its lower left and upper right
    /// corners); false when there is none or the rectangle is none.
    pub fn place_view_image(&mut self, path: &str, k: usize, bounds: [[f64; 2]; 2]) -> bool {
        let [lo, hi] = bounds;
        if !(lo.iter().chain(&hi).all(|v| v.is_finite()) && hi[0] - lo[0] >= 0.01 && hi[1] - lo[1] >= 0.01) {
            return false;
        }
        let Some(image) = self.plans.iter_mut().find(|p| p.path == path).and_then(|p| p.images.get_mut(k)) else { return false };
        (image.bounds, image.clip) = (bounds, bounds);
        true
    }

    /// Takes image `k` off a floor plan; false when there is none.
    pub fn remove_view_image(&mut self, path: &str, k: usize) -> bool {
        let Some(plan) = self.plans.iter_mut().find(|p| p.path == path).filter(|p| k < p.images.len()) else { return false };
        plan.images.remove(k);
        true
    }

    /// Gives every section and elevation what it says and draws by itself: `of` makes it.
    pub fn set_section_marks(&mut self, of: impl Fn(&SectionView) -> OwnMarks) {
        for s in &mut self.sections {
            s.own = of(s);
        }
    }

    /// How far the texts and lines of a view reach: its crop, and for a detail the room round it
    /// where its dimensions and texts stand.
    pub fn marks_crop(&self, path: &str) -> Option<([f64; 2], [f64; 2])> {
        let (lo, hi) = self.view_marks(path)?.1?;
        let room = &self.view_presentation(path)["workshop"]["room"];
        let by = |i: usize| room[i].as_f64().filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(0.0);
        Some(([lo[0] - by(0), lo[1] - by(1)], [hi[0] + by(2), hi[1] + by(3)]))
    }

    /// The regions of a view filled in one colour that are no model, drawn under its lines.
    pub fn view_fills(&self, path: &str) -> impl Iterator<Item = &Fill> {
        let plan = self.plan(path);
        let authored = plan.map(|p| p.fills.as_slice()).or_else(|| self.section(path).map(|s| s.fills.as_slice())).unwrap_or_default();
        let own = self.section(path).map(|s| s.own.fills.as_slice()).unwrap_or_default();
        authored.iter().chain(own).chain(plan.into_iter().flat_map(|p| p.scheme_fills.iter().chain(&p.symbol_fills)))
    }

    /// The regions of a view filled by hand: the first of [`Document::view_fills`].
    pub fn own_fills(&self, path: &str) -> &[Fill] {
        self.plan(path).map(|p| p.fills.as_slice()).or_else(|| self.section(path).map(|s| s.fills.as_slice())).unwrap_or_default()
    }

    /// Puts `fill` in place of region `k` filled by hand on a view, or takes that away (`None`):
    /// whether that changed anything.
    pub fn set_fill(&mut self, path: &str, k: usize, fill: Option<Fill>) -> bool {
        if self.own_fills(path).get(k).is_none_or(|now| Some(now) == fill.as_ref()) {
            return false;
        }
        let fills = match self.plans.iter_mut().find(|p| p.path == path) {
            Some(plan) => &mut plan.fills,
            None => match self.sections.iter_mut().find(|s| s.path == path) {
                Some(section) => &mut section.fills,
                None => return false,
            },
        };
        match fill {
            Some(fill) => fills[k] = fill,
            None => drop(fills.remove(k)),
        }
        true
    }

    /// The colour scheme of a floor plan: what its rooms or areas are filled by.
    pub fn colour_scheme(&self, path: &str) -> Option<crate::drawing::colour_fill::Scheme> {
        crate::drawing::colour_fill::Scheme::read(&self.plan(path)?.presentation)
    }

    /// Gives a floor plan a colour scheme, or takes it away (`None`); false when it is no plan or
    /// has that scheme already. Until the plan is cut again it keeps what the one before made.
    pub fn set_colour_scheme(&mut self, path: &str, scheme: Option<crate::drawing::colour_fill::Scheme>) -> bool {
        if self.colour_scheme(path) == scheme {
            return false;
        }
        let Some(plan) = self.plans.iter_mut().find(|p| p.path == path) else { return false };
        crate::drawing::colour_fill::Scheme::write(scheme.as_ref(), &mut plan.presentation);
        true
    }

    /// Sets what a plan's colour scheme fills and says (see `PlanView::scheme_fills`).
    pub fn set_scheme_result(&mut self, path: &str, fills: Vec<Fill>, notes: Vec<Note>) {
        let Some(plan) = self.plans.iter_mut().find(|p| p.path == path) else { return };
        let old = std::mem::take(&mut plan.scheme_notes);
        plan.tags.retain(|n| !old.contains(n));
        plan.tags.extend(notes.iter().cloned());
        plan.scheme_fills = fills;
        plan.scheme_notes = notes;
    }

    pub fn view_presentation(&self, path: &str) -> &Value {
        self.plan(path).map(|p| &p.presentation).or_else(|| self.section(path).map(|s| &s.presentation)).unwrap_or(&Value::Null)
    }

    /// Store drawing overrides alongside the existing crop, symbols and source metadata.
    /// Whether the lines of view `path` leave room for the texts on it: on a structural plan, where
    /// nearly every text stands on beams and grid lines.
    pub fn clears_texts(&self, path: &str) -> bool {
        self.plan(path).is_some_and(|p| p.kind == super::PlanKind::Structural && !p.presentation["schedule"].is_object() && !p.presentation["legend"].is_object())
    }

    pub fn set_view_presentation(&mut self, path: &str, value: Value) -> bool {
        let target = if let Some(plan) = self.plans.iter_mut().find(|p| p.path == path) {
            &mut plan.presentation
        } else if let Some(section) = self.sections.iter_mut().find(|s| s.path == path) {
            &mut section.presentation
        } else {
            return false;
        };
        *target = value;
        true
    }

    /// The height (metres on paper) of a text added to view `path`: the view's own, else that of
    /// the standard text type.
    pub fn view_note_height(&self, path: &str) -> f64 {
        self.view_presentation(path)["drawingStyle"]["text_mm"].as_f64()
            .filter(|n| (0.5..=50.0).contains(n)).map_or(self.text_types()[0].size, |n| n / 1000.0)
    }

    pub fn view_is_schedule(&self, path: &str) -> bool {
        self.view_drawing(path) == Some("pile-schedule") || self.view_presentation(path)["legend"].is_object()
    }

    /// Consecutive detail lines with a common colour and width in millimetres.
    pub fn detail_pens(&self, path: &str) -> Vec<(std::ops::Range<usize>, [u8; 3], f64)> {
        let count = self.view_lines(path).len();
        let mut starts: Vec<_> = self.view_presentation(path)["pens"].as_array().into_iter().flatten().filter_map(|p| {
            let at = usize::try_from(p.get(0)?.as_u64()?).ok()?;
            let rgb: [u8; 3] = serde_json::from_value(p.get(1)?.clone()).ok()?;
            let width = p.get(2)?.as_f64()?;
            (at < count && width.is_finite() && width > 0.0).then_some((at, rgb, width))
        }).collect();
        starts.sort_by_key(|p| p.0);
        let mut pens: Vec<_> = starts.iter().enumerate().map(|(i, &(at, rgb, width))| (at..starts.get(i+1).map_or(count, |p| p.0), rgb, width)).collect();
        if let Some(plan) = self.plan(path).filter(|p| p.office_symbol_lines > 0) {
            pens.push((count..count + plan.office_symbol_lines, [0,0,0], 0.18));
        } else if let Some(own) = self.plan(path).map(|p| &p.symbol_pens).or_else(|| self.section(path).map(|s| &s.own.pens)) {
            let mut from = count;
            for &(lines, colour, width) in own {
                pens.push((from..from + lines, colour, width));
                from += lines;
            }
        }
        pens
    }

    /// Sets how far a plan cuts above its level (metres; a plan that looks down: above its view
    /// depth).
    pub fn set_cut(&mut self, plan: &str, cut: f64) -> bool {
        let Some(plan) = self.plans.iter_mut().find(|p| p.path == plan) else { return false };
        if !(cut.is_finite() && (plan.kind.looks_up() || cut > -plan.depth)) {
            return false;
        }
        plan.cut = cut;
        true
    }

    /// Renames a view (a plan, section, elevation or 3D view): not empty, and not another view's
    /// name; false when it is not renamed.
    pub fn set_view_name(&mut self, path: &str, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.view_name_taken(name, path) {
            return false;
        }
        let Some((own, _, _)) = self.own_mut(path) else { return false };
        if own == name {
            return false;
        }
        *own = name.to_string();
        true
    }

    /// Sets how far a view looks: a floor plan below its level (less than 0: down to a height
    /// over it, so that the floor stays out; its cut stays above that), a ceiling plan up from its
    /// cut, a section or elevation beyond its line (both more than 0); false when it does not change.
    pub fn set_view_depth(&mut self, path: &str, depth: f64) -> bool {
        if !depth.is_finite() {
            return false;
        }
        let own = if let Some(p) = self.plans.iter_mut().find(|p| p.path == path) {
            if if p.kind.looks_up() { depth <= 0.0 } else { p.cut <= -depth } {
                return false;
            }
            &mut p.depth
        } else if let Some(s) = self.sections.iter_mut().find(|s| s.path == path) {
            if depth <= 0.0 {
                return false;
            }
            &mut s.depth
        } else {
            return false;
        };
        if *own == depth {
            return false;
        }
        *own = depth;
        true
    }

    /// The frame of a view's crop: what it is cropped to, or while it shows all there is the
    /// frame it keeps for when it is cropped again. It stays with the view in its file.
    pub fn crop_region(&self, path: &str) -> Option<([f64; 2], [f64; 2])> {
        if let Some(crop) = self.view_marks(path)?.1 {
            return Some(crop);
        }
        let kept = &self.view_presentation(path)[CROP_KEPT];
        let corner = |i: usize| Some([kept[i][0].as_f64()?, kept[i][1].as_f64()?]);
        let (lo, hi) = (corner(0)?, corner(1)?);
        Some((lo, hi)).filter(wide_enough)
    }

    fn keep_crop(&mut self, path: &str, kept: Option<([f64; 2], [f64; 2])>) -> bool {
        let mut all = self.view_presentation(path).clone();
        if !all.is_object() {
            all = serde_json::json!({});
        }
        match kept {
            Some((lo, hi)) => all[CROP_KEPT] = serde_json::json!([lo, hi]),
            None => drop(all.as_object_mut().and_then(|o| o.remove(CROP_KEPT))),
        }
        *self.view_presentation(path) != all && self.set_view_presentation(path, all)
    }

    /// Crops view `path` to its frame, or (not `on`) shows all of it and keeps the frame.
    /// A view that never had one is cropped to `about`. Whether anything changed.
    pub fn crop_view(&mut self, path: &str, on: bool, about: Option<([f64; 2], [f64; 2])>) -> bool {
        let Some((_, crop)) = self.view_marks(path) else { return false };
        match (on, crop) {
            (true, None) => {
                let Some(region) = self.crop_region(path).or(about) else { return false };
                let set = self.set_crop(path, Some(region));
                if set {
                    self.keep_crop(path, None);
                }
                set
            }
            (false, Some(crop)) => {
                self.keep_crop(path, Some(crop));
                self.set_crop(path, None)
            }
            _ => false,
        }
    }

    /// Sets the frame of the crop of view `path`: its crop, or the frame it keeps while it
    /// shows all there is.
    pub fn set_crop_region(&mut self, path: &str, region: ([f64; 2], [f64; 2])) -> bool {
        match self.view_marks(path) {
            Some((_, Some(_))) => self.set_crop(path, Some(region)),
            Some((_, None)) if wide_enough(&region) => {
                let was = self.crop_region(path);
                let changed = self.keep_crop(path, Some(region));
                if let Some(was) = was.filter(|was| *was != region) {
                    self.frames_follow(path, was, region);
                }
                changed
            }
            _ => false,
        }
    }

    /// Crops a floor plan to a rectangle in plan (lower left, upper right; at least 10 cm each
    /// way), or shows all of it again (`None`).
    pub fn set_crop(&mut self, plan: &str, crop: Option<([f64; 2], [f64; 2])>) -> bool {
        if crop.is_some_and(|crop| !wide_enough(&crop)) {
            return false;
        }
        let Some((_, own)) = self.marks_mut(plan) else { return false };
        let was = std::mem::replace(own, crop);
        // the detail frames that stood round it on other views follow
        if let (Some(was), Some(now)) = (was, crop) {
            if was != now {
                self.frames_follow(plan, was, now);
            }
        }
        true
    }

    /// The height of a plan's cut (metres, the model's frame).
    pub fn cut_height(&self, plan: &PlanView) -> Option<f64> {
        Some(self.level(&plan.level)?.elevation + plan.cut)
    }

    /// The heights a plan shows, from low to high (metres, the model's frame): from its view
    /// depth up to its cut, or, a ceiling plan, from its cut up to its view depth.
    pub fn plan_range(&self, plan: &PlanView) -> Option<(f64, f64)> {
        let z = self.level(&plan.level)?.elevation;
        Some(if plan.kind.looks_up() { (z + plan.cut, z + plan.cut + plan.depth) } else { (z - plan.depth, z + plan.cut) })
    }

    /// Up to what height a plan shows the services (metres, the model's frame): a plan of the
    /// services has what hangs over its cut too, up to the next level; any other ends where it
    /// ends for everything.
    pub fn services_top(&self, plan: &PlanView) -> Option<f64> {
        let (_, high) = self.plan_range(plan)?;
        if plan.drawing.as_deref() != Some(SERVICES_PLAN) || plan.kind.looks_up() {
            return Some(high);
        }
        let next = self.levels.iter().map(|l| l.elevation).filter(|&e| e > high + 0.05).fold(f64::INFINITY, f64::min);
        Some(if next.is_finite() { next } else { high.max(high - plan.cut + CEILING_CUT + CEILING_DEPTH) })
    }
}
