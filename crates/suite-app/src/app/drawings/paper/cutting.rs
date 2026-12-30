//! Cutting the views of a sheet and laying them out: what a cut takes, the room each view asks,
//! filling sheets, and making elevations, sections, cameras and dependent views.

use super::*;

impl App {
    /// What cutting a view takes (see `precut`): what it cuts through and what it leaves out or
    /// draws in halftone; `None` for a path that is no view.
    pub fn cut_job(&mut self, path: &str) -> Option<crate::app::precut::CutJob> {
        use crate::app::precut::{CutJob, CutKind};
        let model = self.model.clone()?;
        let data = self.document.view_presentation(path);
        if data["legend"].is_object() || data["schedule"].is_object() { return None; }
        let mut layers = self.view_visibility(path);
        // Pile heads are projected independently of the cut depth on these plans.
        if self.document.plan(path).is_some_and(|plan| plan.marks_piles() && plan.kind.structural()) {
            for (shown, layer) in layers.iter_mut().zip(&model.layers) {
                if layer.name == "IfcPile" { *shown = false; }
            }
        }
        // a view that says itself it shows less than all there is has no fixings
        if crate::drawing::view_look::detail(self.document.view_presentation(path)).is_some_and(|d| d.level() < bim_library::detail::Detail::D500) {
            for (shown, layer) in layers.iter_mut().zip(&model.layers) {
                *shown &= !bim_library::detail::FIXINGS.contains(&crate::app::drawings::templates::class_of(&layer.name));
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
        // and what it says of a type over what it says of the class
        let of_types = self.type_looks(path);
        if !of_types.is_empty() {
            let mut all = looks.as_deref().cloned().unwrap_or_default();
            for (id, own) in of_types {
                if own.hidden {
                    left_out.push(id);
                } else {
                    own.put(all.entry(id).or_default());
                }
            }
            looks = Some(all).filter(|all| !all.is_empty()).map(Arc::new);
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
        // and how far what is made in a phase is worked out: no more of it than that
        let worked_out = self.phase_details(path);
        if !worked_out.is_empty() {
            let asked: crate::hatching::Whole = self.view_detail(path).map_or_else(Default::default, Into::into);
            let mut all = looks.as_deref().cloned().unwrap_or_default();
            for (id, most) in worked_out {
                let most = crate::hatching::Whole::from(most);
                if most < all.get(&id).and_then(|look| look.whole).unwrap_or(asked) {
                    all.entry(id).or_default().whole = Some(most);
                }
            }
            looks = Some(all).filter(|all| !all.is_empty()).map(Arc::new);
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
        // a plan of the services has what hangs over its cut: the runs, the lights, the terminals
        let services = |name: &str| bim_core::element::is_service_class(crate::app::drawings::templates::class_of(name));
        let overhead = self.document.plan(path).and_then(|view| {
            let (top, high) = (self.document.services_top(view)?, self.document.plan_range(view)?.1);
            let of: Vec<bool> = model.layers.iter().zip(&layers).map(|(layer, on)| *on && services(&layer.name)).collect();
            (top > high && of.contains(&true)).then_some((of, top))
        });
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
        // the classes the view draws otherwise than by itself: as they stand, or as one line
        use crate::drawing::view_look::Drawn;
        // (what the view says itself stands over what its scale asks)
        let said = |name: &str| {
            let class = crate::app::drawings::templates::class_of(name);
            Drawn::of(self.document.view_presentation(path), class).or_else(|| self.lined_by_scale(path, class).then_some(Drawn::Symbol))
        };
        // (a structural plan has no 2D component for an object: it draws that as it stands)
        let structural = self.document.plan(path).is_some_and(|p| p.kind.structural());
        let opening = |name: &str| matches!(crate::app::drawings::templates::class_of(name), "IfcDoor" | "IfcWindow");
        let as_built: Vec<bool> = model.layers.iter().map(|layer| said(&layer.name) == Some(Drawn::Geometry) || (structural && !opening(&layer.name))).collect();
        let mut members = Vec::new();
        // what only divides rooms is not there: a plan has a thin dashed line for it, a section nothing
        if let (Some(source), Some(index), false) = (self.modeller.shown, self.explode_index.as_ref(), matches!(kind, CutKind::Isometric(_))) {
            units.resize(index.len().max(units.len()), false);
            let scale = self.document.view_scale(path).unwrap_or(crate::document::SHEET_SCALE);
            for (_, layer) in model.layers.iter().enumerate().filter(|(i, l)| layers[*i] && crate::app::drawings::templates::class_of(&l.name) == BOUNDARY && said(&l.name) != Some(Drawn::Geometry)) {
                for &(id, _, _) in &layer.elements {
                    let Some(unit) = index.element_unit(id).filter(|unit| !units[*unit]) else { continue };
                    let key = model.element_key(id);
                    if self.models.get(key.model as usize).is_none_or(|entry| entry.model.id != source) { continue; }
                    let Some(bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start, end, base, .. }, .. })) = self.modeller.model.get(bim_core::ElementId(key.source)).map(|e| e.shape_in_project(&self.modeller.model.grid)) else { continue };
                    units[unit] = true;
                    if !matches!(kind, CutKind::Plan { .. }) { continue; }
                    let shift = model.origins.get(key.model as usize).map_or(glam::DVec3::ZERO, |o| o.shift);
                    let mut ink = looks.as_ref().and_then(|l| l.get(&id)).map_or_else(Default::default, |l| l.cut_line);
                    ink.width = ink.width.or(Some(BOUNDARY_PEN));
                    members.extend(dashes(start.extend(base) + shift, end.extend(base) + shift, scale).into_iter().map(|dash| (dash, ink)));
                }
            }
        }
        if let (Some(source), Some(index)) = (self.modeller.shown, self.explode_index.as_ref()) {
            units.resize(index.len().max(units.len()), false);
            // (one that hangs over the cut is drawn at the cut's own height)
            let over = match (&kind, &overhead) {
                (&CutKind::Plan { kind, low, high }, &Some((_, top))) => Some((CutKind::Plan { kind, low, high: top }, high)),
                _ => None,
            };
            let lined = |(i, layer): &(usize, &crate::model::Layer)| layers[*i] && !crate::app::layers::holds_bars(&layer.name) && said(&layer.name) == Some(Drawn::Symbol);
            for (_, layer) in model.layers.iter().enumerate().filter(lined) {
                let over = over.as_ref().filter(|_| services(&layer.name));
                for &(id, _, _) in &layer.elements {
                    let Some(unit) = index.element_unit(id).filter(|unit| !units[*unit]) else { continue };
                    let key = model.element_key(id);
                    if self.models.get(key.model as usize).is_none_or(|entry| entry.model.id != source) { continue; }
                    // (a pile has its mark, on a structural plan)
                    let Some(element) = self.modeller.model.get(bim_core::ElementId(key.source)).filter(|e| e.linear_kind().is_some_and(|k| k != bim_core::LinearKind::Pile)) else { continue };
                    let bim_core::Shape::Linear(along) = element.shape_in_project(&self.modeller.model.grid) else { continue };
                    let shift = model.origins.get(key.model as usize).map_or(glam::DVec3::ZERO, |o| o.shift);
                    let mut axis = [along.start + shift, along.end + shift];
                    if let Some((line, high)) = over.and_then(|(over, high)| Some((over.project_axis(axis)?, *high))) {
                        axis = line.map(|p| glam::DVec3::new(p[0].into(), p[1].into(), high));
                    }
                    // (seen end on it has no line, and is drawn as it is: a column on a plan)
                    if kind.project_axis(axis).is_none() { continue; }
                    members.push((axis, looks.as_ref().and_then(|l| l.get(&id)).map_or_else(Default::default, |l| l.cut_line)));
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
        // the objects a section or an elevation draws by a component of their type
        let faced = match kind {
            CutKind::Section(plane) if plane.level.is_none() => {
                let shift = model.origins.get(slot as usize).map_or(glam::DVec3::ZERO, |o| o.shift);
                let there: std::cell::OnceCell<std::collections::HashSet<u64>> = Default::default();
                let on = |id: &u64| there.get_or_init(|| model.layers.iter().zip(&layers).filter(|(_, on)| **on).flat_map(|(l, _)| l.elements.iter().map(|e| e.0)).collect()).contains(id);
                self.faced_objects(path, plane, shift, |source| model.element_with_key(crate::model::ElementKey { model: slot, source }).filter(on))
            }
            _ => Vec::new(),
        };
        // at LOD 200 a beam or an object is the box round it
        let model = self.outlined(model, whole, looks.as_deref(), matches!(kind, CutKind::Plan { .. }));
        Some(CutJob { axes, members, as_built, model, layers, units, halftone, laid, index: self.explode_index.clone(), kind, scale, standard: crate::hatching::by_kind(&self.library), joints: !spans, solid, dots, one_piece, whole, looks, signs, bars, overhead, faced })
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
    pub(super) fn keeps_its_size(&self, view: &str) -> bool {
        self.document.view_is_schedule(view) || (self.document.view_presentation(view)["schedule"]["of"].is_string() && !self.is_workshop_view(view))
    }

    /// What stands around a view at a size of its own on paper, in the view's own coordinates: its
    /// grid bubbles and the names of its levels, its dimension lines with their figures, and the
    /// ends of the section lines on it.
    pub(super) fn view_reaches(&self, view: &str) -> Vec<Reach> {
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
        for (_, a, b) in crate::drawing2d::sheet_sections(&self.document, view, self.cuts.get(view).and_then(|c| c.extent)) {
            reaches.extend([a, b].map(|at| Reach { at, paper: [LETTER; 4] }));
        }
        reaches
    }

    /// Puts view `index` of a sheet where the layout has it, its name under all that stands
    /// around it. A caption with a place of its own stays there.
    pub(super) fn put_item(&mut self, sheet: &str, index: usize, scale: f64, at: [f64; 2], item: &Item) {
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
}

/// The class of what only divides rooms, and the width it is drawn with (millimetres of paper).
const BOUNDARY: &str = "IfcVirtualElement";
const BOUNDARY_PEN: f32 = 0.18;

/// The line from `a` to `b` in dashes of 2 mm with gaps of 1 mm on paper at 1 : `scale`, made to
/// fit so that it begins and ends in a dash.
fn dashes(a: glam::DVec3, b: glam::DVec3, scale: f64) -> Vec<[glam::DVec3; 2]> {
    let (dash, gap) = (0.002 * scale, 0.001 * scale);
    let count = ((a.distance(b) + gap) / (dash + gap)).round().clamp(1.0, 2000.0);
    // (of the length, in units of a gap: a dash is two)
    let unit = 1.0 / (3.0 * count - 1.0);
    (0..count as usize).map(|k| 3.0 * k as f64 * unit).map(|from| [a.lerp(b, from), a.lerp(b, from + 2.0 * unit)]).collect()
}
