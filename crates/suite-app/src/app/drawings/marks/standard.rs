//! The dimensions a view gets by itself: its standard dimensions, those of its grids, cores and
//! piles, and the look of a dimension picked.

use super::*;

impl App {
    /// Gives a view its standard dimensions, outside its drawing: a floor plan its overall width
    /// below and depth on the left, a section or elevation its overall width below and height on
    /// the left. Where grids (a plan) or grids and levels (a section) divide a side, a chain
    /// between them goes on first and the overall dimension 1 m further out. The heights stand clear
    /// of the figures at the level lines. A cropped view is dimensioned over what it shows, and a
    /// detail over what is cut in it (see [`Self::detail_dimensions`]). A dimension the view has
    /// already is not made twice. A pile plan also says where its piles stand, a structural plan how
    /// the walls of its cores do. Gives how many were added.
    pub fn standard_dimensions(&mut self, view: &str) -> usize {
        self.cut_view(view);
        if let Some(rows) = self.detail_dimensions(view) {
            return self.add_dimension_rows(view, rows);
        }
        let drawn = self.cuts.get(view).and_then(|c| c.extent).map(|(lo, hi)| (lo.map(f64::from), hi.map(f64::from)));
        // (piles drawn as symbols are not in the cut: a plan with nothing else is as large as they stand)
        let piles = || {
            let piles = self.plan_piles(view);
            let first = *piles.first()?;
            let (lo, hi) = piles.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            Some((lo.to_array(), hi.to_array()))
        };
        let Some((mut lo, mut hi)) = drawn.or_else(piles) else { return 0 };
        let crop = self.document.view_marks(view).and_then(|(_, crop)| crop);
        if let Some((from, to)) = crop {
            for i in 0..2 {
                (lo[i], hi[i]) = (lo[i].max(from[i]), hi[i].min(to[i]));
            }
            if lo[0] >= hi[0] || lo[1] >= hi[1] {
                return 0;
            }
        }
        let grids = self.model.as_ref().map_or(&[][..], |m| &m.project.grids[..]);
        // where grids (and levels) divide the drawing along u and along v
        let (along_u, along_v): (Vec<f64>, Vec<f64>) = if self.document.plan(view).is_some() {
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for g in grids.iter().filter(|g| !g.is_curved()) {
                let (dx, dy) = ((g.b[0] - g.a[0]) as f64, (g.b[1] - g.a[1]) as f64);
                let run = dx.hypot(dy);
                if run < 1e-6 {
                    continue;
                }
                if dx.abs() / run < 0.02 {
                    xs.push((g.a[0] + g.b[0]) as f64 / 2.0);
                } else if dy.abs() / run < 0.02 {
                    ys.push((g.a[1] + g.b[1]) as f64 / 2.0);
                }
            }
            // without a grid line to measure from, the piles of a pile plan divide the sides
            if grids.is_empty() {
                let piles = self.plan_piles(view);
                xs.extend(piles.iter().map(|p| p.x));
                ys.extend(piles.iter().map(|p| p.y));
            }
            (xs, ys)
        } else if let Some(s) = self.document.section(view).filter(|s| s.is_upright()) {
            let (along, _) = s.axes();
            // where the grids cross the section's line, as u along it
            let us = grids.iter().flat_map(|g| crate::app::common::grids::grid_crossings(s, along, g));
            (us.collect(), self.document.levels().iter().map(|l| l.elevation).collect())
        } else {
            return 0;
        };
        // where the heights go: left of the drawing, and of the level lines with their figures
        // (as wide as those are on paper, less how far a dimension stands off what it measures)
        const FIGURES: f64 = 0.004;
        let side = self.document.section(view).filter(|s| s.is_upright()).map_or(lo[0], |s| {
            let (along, _) = s.axes();
            let levels = self.section_datums(s, &[]).into_iter().filter(|d| matches!(d.kind, crate::annotations::DatumKind::Level(_)));
            levels.map(|d| (f64::from(d.line.a[0]) - s.from[0]) * along[0] + (f64::from(d.line.a[1]) - s.from[1]) * along[1] - FIGURES * s.scale).fold(lo[0], f64::min)
        });
        // the divisions within a side (with its ends); none when they are only its ends
        let past = if crop.is_some() { 0.0 } else { 0.5 };
        let chain = |mut at: Vec<f64>, from: f64, to: f64| -> Vec<f64> {
            at.retain(|v| (from - past..=to + past).contains(v));
            at.extend([from, to]);
            at.sort_by(f64::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < 0.001);
            if at.len() <= 2 { Vec::new() } else { at }
        };
        // the grid of a building in an arc: the sides of a box about it say nothing
        let fan = if self.document.plan(view).is_some() { crate::app::common::grids::fanned_dimensions(grids) } else { Vec::new() };
        if !fan.is_empty() && along_u.len() < 2 && along_v.len() < 2 {
            let (piles, cores) = (self.pile_rows(view, grids), self.core_rows(view, lo, hi));
            return self.add_dimension_rows(view, fan.into_iter().chain(piles).chain(cores).collect());
        }
        let (below, left) = (chain(along_u, lo[0], hi[0]), chain(along_v, lo[1], hi[1]));
        let mut rows = Vec::new();
        if !below.is_empty() {
            rows.push(below.iter().rev().map(|&x| [x,lo[1]]).collect::<Vec<_>>());
        }
        let y = lo[1] - if below.is_empty() { 0.0 } else { 1.0 };
        rows.push(vec![[hi[0],y], [lo[0],y]]);
        if !left.is_empty() {
            rows.push(left.iter().map(|&y| [side,y]).collect());
        }
        let x = side - if left.is_empty() { 0.0 } else { 1.0 };
        rows.push(vec![[x,lo[1]], [x,hi[1]]]);
        // (one row of piles is as deep as nothing)
        rows.retain(|r| r.first().zip(r.last()).is_some_and(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.001));
        let mut rows: Vec<GridRow> = rows.into_iter().map(|r| (r, crate::document::DIMENSION_OFFSET)).collect();
        // the distances between grid lines that fan out or run about one centre
        if self.document.plan(view).is_some() {
            rows.extend(fan);
            rows.extend(self.pile_rows(view, grids));
            rows.extend(self.core_rows(view, lo, hi));
        }
        self.add_dimension_rows(view, rows)
    }

    /// How the walls stand that structural plan `view`, which reaches from `lo` to `hi`, cuts
    /// through and that make a core; nothing for another plan.
    pub(super) fn core_rows(&self, view: &str, lo: [f64; 2], hi: [f64; 2]) -> Vec<GridRow> {
        let plan = self.document.plan(view).filter(|p| p.kind == crate::document::PlanKind::Structural && self.view_kind(view).is_none_or(|kind| kind.key != "pile-plan"));
        let Some((plan, level)) = plan.and_then(|p| Some((p, self.document.level(&p.level)?))) else { return Vec::new() };
        let cut = level.elevation + plan.cut;
        let model = &self.modeller.model;
        let walls: Vec<_> = model.iter().filter_map(|e| match e.shape_in_project(&model.grid) {
            bim_core::Shape::Planar(def) => match def.form {
                bim_core::element::PlanarForm::Wall { start, end, base, height } if base < cut && cut < base + height => {
                    let open = def.openings.iter().filter(|o| (o.sill..o.sill + o.height).contains(&(cut - base))).map(|o| [o.along, o.along + o.width]).collect();
                    Some(crate::app::drawings::core_dimensions::PlanWall { start, end, half: def.thickness / 2.0, open })
                }
                _ => None,
            },
            _ => None,
        }).filter(|w| [w.start, w.end].iter().any(|p| (lo[0]..=hi[0]).contains(&p.x) && (lo[1]..=hi[1]).contains(&p.y))).collect();
        crate::app::drawings::core_dimensions::core_dimensions(&walls, [hi[0] - lo[0], hi[1] - lo[1]])
    }

    /// Where the piles of pile plan `view` stand between `grids`; nothing for another plan.
    pub(super) fn pile_rows(&self, view: &str, grids: &[crate::model::GridLine]) -> Vec<GridRow> {
        let scale = self.document.plan(view).map_or(crate::document::SHEET_SCALE, |plan| plan.scale);
        crate::app::drawings::pile_dimensions::pile_dimensions(&self.plan_piles(view), grids, scale)
    }

    /// Where the piles stand that pile plan `view` shows; none for another plan.
    pub(super) fn plan_piles(&self, view: &str) -> Vec<glam::DVec2> {
        let Some(plan) = self.document.plan(view).filter(|_| self.view_kind(view).is_some_and(|kind| kind.key == "pile-plan")) else { return Vec::new() };
        let shown = |p: &glam::DVec2| plan.crop.is_none_or(|(lo, hi)| (lo[0]..=hi[0]).contains(&p.x) && (lo[1]..=hi[1]).contains(&p.y));
        let model = &self.modeller.model;
        model.iter().filter(|e| e.is_pile() && e.level.as_deref().is_none_or(|l| l == plan.level))
            .filter_map(|e| match e.shape_in_project(&model.grid) {
                bim_core::Shape::Linear(l) => Some(l.start.truncate()),
                _ => None,
            }).filter(shown).collect()
    }

    /// The dimensions of a detail, a section made one or cropped so far that no two grid lines and
    /// no two levels stand in it: below the sides of the elements cut whole in it and the grid line; on
    /// the left the undersides and tops of those and of the ones that run on to the left, with
    /// the level; on the right those of the ones that run on to the right. None for another view.
    pub(super) fn detail_dimensions(&self, view: &str) -> Option<Vec<GridRow>> {
        // what is smaller than this has no dimension of its own; sides nearer than that are one
        const SMALL: f64 = 0.04;
        const SAME: f64 = 0.005;
        // how far the figures at a level line reach (metres of paper)
        const FIGURES: f64 = 0.004;
        let s = self.document.section(view).filter(|s| s.is_upright())?;
        let (lo, hi) = s.crop?;
        let (model, cut) = (self.model.as_ref()?, self.cuts.get(view)?);
        let (along, _) = s.axes();
        let mut us: Vec<f64> = model.project.grids.iter().flat_map(|g| crate::app::common::grids::grid_crossings(s, along, g)).filter(|u| (lo[0]..=hi[0]).contains(u)).collect();
        let mut vs: Vec<f64> = self.document.levels().iter().map(|l| l.elevation).filter(|v| (lo[1]..=hi[1]).contains(v)).collect();
        if (us.len() > 1 || vs.len() > 1) && s.drawing.as_deref() != Some("structural-detail") {
            return None;
        }
        // how far each element cut reaches
        let mut reach: std::collections::BTreeMap<u64, ([f64; 2], [f64; 2])> = Default::default();
        for fill in &cut.fills {
            let Some(id) = fill.element else { continue };
            // a connection is what holds the elements, none of them
            let own = self.modeller.model.get(bim_core::ElementId(model.element_key(id).source));
            if own.is_some_and(|e| matches!(e.shape, bim_core::Shape::Connection(_))) {
                continue;
            }
            for q in fill.loops.iter().flatten() {
                let (from, to) = reach.entry(id).or_insert(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]));
                for i in 0..2 {
                    (from[i], to[i]) = (from[i].min(f64::from(q[i])), to[i].max(f64::from(q[i])));
                }
            }
        }
        reach.retain(|_, (from, to)| (0..2).all(|i| from[i] < hi[i] && to[i] > lo[i]));
        let whole = |from: &[f64; 2], to: &[f64; 2], i: usize| from[i] > lo[i] && to[i] < hi[i] && to[i] - from[i] > SMALL;
        let mut right = Vec::new();
        for (from, to) in reach.values() {
            if whole(from, to, 0) {
                us.extend([from[0], to[0]]);
            }
            if whole(from, to, 1) {
                let on = if from[0] > lo[0] && to[0] >= hi[0] { &mut right } else { &mut vs };
                on.extend([from[1], to[1]]);
            }
        }
        let chain = |mut at: Vec<f64>| {
            at.sort_by(f64::total_cmp);
            at.dedup_by(|a, b| (*a - *b).abs() < SAME);
            at
        };
        let side = lo[0] - FIGURES * s.scale;
        let rows = [
            chain(us).iter().rev().map(|&u| [u, lo[1]]).collect::<Vec<_>>(),
            chain(vs).iter().map(|&v| [side, v]).collect(),
            chain(right).iter().rev().map(|&v| [hi[0], v]).collect(),
        ];
        Some(rows.into_iter().filter(|r| r.len() > 1).map(|r| (r, crate::document::DIMENSION_OFFSET)).collect())
    }

    /// Gives floor plan or section `view` the distances between its grid lines (and in a section
    /// its levels), without the overall sizes. Gives how many were added.
    pub fn dimension_grids(&mut self, view: &str) -> usize {
        self.cut_view(view);
        let grids = self.model.as_ref().map_or(Vec::new(), |m| m.project.grids.clone());
        let rows = if self.document.plan(view).is_some() {
            let mut rows = crate::app::common::grids::parallel_dimensions(&grids);
            rows.extend(crate::app::common::grids::fanned_dimensions(&grids));
            rows
        } else if let Some(s) = self.document.section(view).filter(|s| s.is_upright()).cloned() {
            // over the building, between the axes; a second row from the first to the last
            let datums = self.section_datums(&s, &grids);
            let (along, _) = s.axes();
            let mut us: Vec<f64> = grids.iter().flat_map(|g| crate::app::common::grids::grid_crossings(&s, along, g)).collect();
            let Some(top) = datums.iter().filter(|d| matches!(d.kind, crate::annotations::DatumKind::Grid(_))).map(|d| f64::from(d.line.b[2])).reduce(f64::max) else { return 0 };
            if let Some((lo, hi)) = s.crop {
                us.retain(|u| (lo[0]..=hi[0]).contains(u));
            }
            us.sort_by(f64::total_cmp);
            us.dedup_by(|a, b| (*a - *b).abs() < 0.001);
            if us.len() > 1 { vec![(us.iter().map(|u| [*u, top]).collect(), INSIDE_BUBBLES)] } else { Vec::new() }
        } else {
            Vec::new()
        };
        self.add_dimension_rows(view, rows)
    }

    /// Adds the dimension chains `rows` to `view`, each to what lies under its points; one the view
    /// has already is not made twice, and goes to its place while nobody moved it. Gives how many
    /// were added.
    pub(super) fn add_dimension_rows(&mut self, view: &str, rows: Vec<GridRow>) -> usize {
        // how near on paper (metres) one is beside another
        const BESIDE: f64 = 0.03;
        let mut added = 0;
        // a chain that measures the same a little beside one of these, made when the view had
        // another scale, makes room for it
        let near = BESIDE * self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE);
        let beside = |d: &crate::document::Dimension| {
            let refs: Vec<glam::DVec2> = d.references().map(|(q, _)| glam::DVec2::from(q)).collect();
            let off = |points: &[[f64; 2]], turned: bool| -> Option<f64> {
                let of = |i: usize| refs[if turned { refs.len() - 1 - i } else { i }] - glam::DVec2::from(points[i]);
                let along = (glam::DVec2::from(points[points.len() - 1]) - glam::DVec2::from(points[0])).normalize_or_zero();
                let by = of(0);
                ((1..points.len()).all(|i| of(i).distance(by) < 0.001) && by.dot(along).abs() < 0.001).then(|| by.length())
            };
            let offs: Vec<f64> = rows.iter().map(|(r, _)| r).filter(|r| r.len() > 1 && r.len() == refs.len()).flat_map(|r| [off(r, false), off(r, true)]).flatten().collect();
            offs.iter().all(|o| *o >= 0.001) && offs.iter().any(|o| *o < near)
        };
        let old: Vec<usize> = self.document.view_marks(view).map_or(Vec::new(), |(dims, _)| (0..dims.len()).filter(|&k| beside(&dims[k])).collect());
        for k in old.into_iter().rev() {
            self.document.remove_dimension(view, k);
        }
        for (points, offset) in rows {
            let close = |p: [f64; 2], q: [f64; 2]| (p[0]-q[0]).hypot(p[1]-q[1]) < 0.001;
            let exists = self.document.view_marks(view).and_then(|(dims,_)| dims.iter().position(|d| {
                let refs: Vec<_> = d.references().map(|(q,_)| q).collect();
                refs.len() == points.len() && (refs.iter().zip(&points).all(|(&p,&q)| close(p,q))
                    || refs.iter().rev().zip(&points).all(|(&p,&q)| close(p,q)))
            }));
            if let Some(k) = exists {
                // (one turned round was put on its other side by hand)
                if let Some(d) = self.document.dimension_mut(view, k).filter(|d| d.stands_as_made() && close(d.from, points[0]) && d.paper_offset() != offset) {
                    d.set_paper_offset(offset);
                }
            } else if self.document.add_dimension_chain(view, &points) {
                self.anchor_last_dimension(view);
                let last = self.document.view_marks(view).map_or(0, |(dims, _)| dims.len() - 1);
                let scale = self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE);
                let style = self.document.view_marks(view).and_then(|(dims, _)| dims.get(last)).map(|d| self.document.dimension_style(d.style).clone());
                if let Some(d) = self.document.dimension_mut(view, last) {
                    if d.paper_offset() != offset {
                        d.set_paper_offset(offset);
                    }
                    // figures that do not fit between their marks stand beside them
                    if let Some(style) = style {
                        d.spread_figures(&style, scale);
                    }
                }
                added += 1;
            }
        }
        added
    }

    /// Puts the picked dimension on the other side of what it measures (on the view shown, or on
    /// the sheet shown).
    pub fn flip_dimension(&mut self) {
        let picked = match (self.shown_view(), self.mark_pick, self.sheet_pick) {
            (Some(view), Some(MarkPick::Dimension(k)), _) => Some((view.to_string(), k)),
            (None, _, Some(crate::app::paper::SheetPick::Dimension(i, k))) => self.placed_plan(i).map(|v| (v, k)),
            _ => None,
        };
        if let Some((view, k)) = picked {
            self.document.flip_dimension(&view, k);
        }
    }

    /// The dimension picked on the view shown, or on the sheet shown: its view and index.
    pub fn picked_dimension(&self) -> Option<(String, usize)> {
        match (self.shown_view(), self.mark_pick, self.sheet_pick) {
            (Some(view), Some(MarkPick::Dimension(k)), _) => Some((view.to_string(), k)),
            (None, _, Some(crate::app::paper::SheetPick::Dimension(i, k))) => self.placed_plan(i).map(|v| (v, k)),
            _ => None,
        }
    }

    /// Changes the type of the picked dimension (its style), and so every dimension of it.
    pub fn edit_dimension_look(&mut self, edit: LookEdit) {
        let Some((view, k)) = self.picked_dimension() else { return };
        let Some(style) = self.document.view_marks(&view).and_then(|(d, _)| d.get(k)).map(|d| d.style) else { return };
        match edit {
            LookEdit::Font(face) => { self.document.edit_dimension_style(style, |s| s.font_family = Some(Arc::from(face))); }
            LookEdit::Tick(tick) => { self.document.edit_dimension_style(style, |s| s.tick = tick); }
            LookEdit::Unit(unit) => {
                self.document.edit_dimension_style(style, |s| {
                    if s.unit != unit { (s.unit, s.decimals) = (unit, unit.usual_decimals()); }
                });
            }
            LookEdit::Decimals(n) => { self.document.edit_dimension_style(style, |s| s.decimals = n.min(6)); }
            LookEdit::Aligned(on) => { self.document.edit_dimension_style(style, |s| s.aligned_text = on); }
            LookEdit::Smaller | LookEdit::Larger => {
                let step: f64 = if edit == LookEdit::Larger { 0.0005 } else { -0.0005 };
                self.document.edit_dimension_style(style, |s| {
                    if let Some(pt) = s.font_size_pt.as_mut() {
                        *pt = ((*pt + step.signum() * 0.1) * 10.).round().clamp(1., 2880.) / 10.;
                    } else {
                        s.size = ((s.size + step) * 2000.0).round().clamp(2.0, 40.0) / 2000.0;
                    }
                });
            }
        }
    }

    /// The wording typed: the picked text takes it (on the view shown, or on the sheet shown),
    /// else the next text placed does.
    pub fn note_text_changed(&mut self, wording: String) {
        self.note_text = wording;
        let picked = match (self.shown_view(), self.mark_pick, self.sheet_pick) {
            (Some(view), Some(MarkPick::Note(k)), _) => Some((view.to_string(), k)),
            (None, _, Some(crate::app::paper::SheetPick::Note(i, k))) => self.placed_plan(i).map(|v| (v, k)),
            _ => None,
        };
        if let Some((view, k)) = picked {
            self.document.set_note_text(&view, k, &self.note_text);
        }
    }
}
