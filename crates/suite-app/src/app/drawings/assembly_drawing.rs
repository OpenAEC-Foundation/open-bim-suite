//! Assembly drawings: a group of the model drawn on a sheet of its own, as the piece it is made
//! as: a concrete hull with its floor, its walls and its compartments, say.
//!
//! - **Three views**, of the group alone (the rest of the model is hidden in them): a plan cut
//!   halfway up, a section along its length and one across it, each through its middle.
//! - **Dimensions** in each: a chain through the faces of its elements along the foot and up
//!   the side (the wall thicknesses and the clear sizes between them), and outside that its
//!   whole length, width and height.
//! - **Reinforcement**: every element with nets says so at its middle in the plan, with its
//!   mark in the bending schedule ("(3) #Ø8-150"); the sections show the bars they cut.
//! - **What is cast in** (an anchor, a sleeve, a channel) is measured in a row of its own, to
//!   its middle, and named in the plan ("M30").
//! - **A text block** under the plan: its mark and name, how many elements it has, its sizes in
//!   millimetres and its volume.
//! - **The sheet** is named after the group; the views stand on it as a drawing has them: the
//!   plan above, the long section under it, the cross section beside that, at 1:50 (a small
//!   group 1:20, a very long one 1:100) on the smallest usual paper they fit on.
//!
//! The views and the sheet are ordinary ones: they follow the model and can be changed as any.

use crate::app::drawings::element_drawing::STEP;
use crate::app::App;
use crate::document::{PlanKind, SectionKind, NOTE_HEIGHT};
use glam::{DVec2, DVec3};
use openaec_ui::Language;

/// The room between the views on the sheet (metres on paper).
const GAP: f64 = 0.02;

/// The stations of a chain: the values sorted, those within a millimetre of another once.
fn stations(mut at: Vec<f64>) -> Vec<f64> {
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    at
}

impl App {
    /// Makes the drawing of the group `id` and shows its sheet. Nothing when the group has no
    /// element with a shape.
    pub fn assembly_drawing(&mut self, id: u64, l: Language) {
        let Some(group) = self.modeller.model.group(id).cloned() else { return };
        let grid = self.modeller.model.grid;
        // each element's box in the project's frame, and what they hold together
        // (with whether it is something cast in: those are measured in a row of their own)
        let mut all: Vec<(bim_core::ElementId, DVec3, DVec3, bool)> = Vec::new();
        let mut volume = 0.0;
        for member in &group.members {
            let Some(e) = self.modeller.model.get(*member) else { continue };
            let Ok(parts) = self.modeller.model.evaluate(*member) else { continue };
            let origin = grid.origin(e.tile);
            let mut own: Option<(DVec3, DVec3)> = None;
            // (its concrete: the bars in it reach a little into what it stands against)
            for part in parts.iter().filter(|p| p.class != bim_core::reinforcement::BAR_CLASS) {
                let (a, b) = part.solid.bounds();
                own = Some(own.map_or((a + origin, b + origin), |(lo, hi)| (lo.min(a + origin), hi.max(b + origin))));
                if e.cast_in.is_none() {
                    volume += part.solid.volume();
                }
            }
            all.extend(own.map(|(a, b)| (*member, a, b, e.cast_in.is_some())));
        }
        let boxes: Vec<(DVec3, DVec3)> = all.iter().filter(|b| !b.3).map(|b| (b.1, b.2)).collect();
        let cast: Vec<DVec3> = all.iter().filter(|b| b.3).map(|b| (b.1 + b.2) / 2.0).collect();
        let Some((lo, hi)) = boxes.iter().copied().reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b))) else { return };
        let size = hi - lo;
        if size.x < 0.1 || size.y < 0.1 || size.z < 0.01 {
            return;
        }
        let title = match &group.mark {
            Some(mark) => format!("{mark} {}", group.name),
            None => group.name.clone(),
        };
        let taken = |app: &App, name: &str| app.document.sections().iter().any(|s| s.name == name) || app.document.plans().iter().any(|p| p.name == name);
        let named = |app: &App, word: &str| {
            let mut name = format!("{title} · {word}");
            let mut n = 1;
            while taken(app, &name) {
                n += 1;
                name = format!("{title} · {word} ({n})");
            }
            name
        };
        // the plan: of the level the group stands on, cut halfway up it and looking down to its foot
        let level = group.members.iter().filter_map(|m| self.modeller.model.get(*m)?.level.clone()).next().or_else(|| self.document.levels().first().map(|l| l.path.clone()));
        let Some(level) = level else { return };
        let elevation = self.document.levels().iter().find(|l| l.path == level).map_or(0.0, |l| l.elevation);
        let word = l.text("Plattegrond", "Plan");
        let Some(plan) = self.document.add_plan_of(&level, PlanKind::Floor, word) else { return };
        let plan_name = named(self, word);
        self.document.set_view_name(&plan, &plan_name);
        self.document.set_view_depth(&plan, (elevation - lo.z).max(0.0) + 0.01);
        self.document.set_cut(&plan, (lo.z + hi.z) / 2.0 - elevation);
        // the sections through its middle: along its length, looking to the back, and across it
        let middle = (lo + hi) / 2.0;
        let long_name = named(self, l.text("Langsdoorsnede", "Long section"));
        let cross_name = named(self, l.text("Dwarsdoorsnede", "Cross section"));
        let long = self.document.add_section_of(SectionKind::Section, &long_name, [lo.x, middle.y], [hi.x, middle.y], hi.y - middle.y + 0.02);
        let cross = self.document.add_section_of(SectionKind::Section, &cross_name, [middle.x, lo.y], [middle.x, hi.y], middle.x - lo.x + 0.02);
        let (Some(long), Some(cross)) = (long, cross) else { return };
        // one scale for all three, as such a piece is drawn: 1:50, a small one 1:20, a very long
        // one 1:100; the paper is taken as large as that asks
        let longest = size.x.max(size.y);
        let scale = if longest <= 5.0 { 20.0 } else if longest <= 20.0 { 50.0 } else { 100.0 };
        let step = scale * STEP;
        // what a view measures: its chain along the foot and up the side, then the whole sizes
        // outside them, and its crop around both
        let measure = |app: &mut App, view: &str, lo: DVec2, hi: DVec2, across: Vec<f64>, up: Vec<f64>, items: (Vec<f64>, Vec<f64>), under: f64| {
            app.document.set_view_scale(view, scale);
            let (across, up) = (stations(across), stations(up));
            let mut rows = 1.0;
            if across.len() > 2 {
                let points: Vec<[f64; 2]> = across.iter().rev().map(|&x| [x, lo.y]).collect();
                app.document.add_dimension_chain(view, &points);
                rows = 2.0;
            }
            app.document.add_dimension(view, [hi.x, lo.y - (rows - 1.0) * step], [lo.x, lo.y - (rows - 1.0) * step]);
            // what is cast in: where each lies between the ends, a row further out
            let within = |at: Vec<f64>, from: f64, to: f64| -> Vec<f64> { stations(at.into_iter().filter(|v| *v > from + 0.001 && *v < to - 0.001).chain([from, to]).collect()) };
            let placed = within(items.0, lo.x, hi.x);
            if placed.len() > 2 {
                let points: Vec<[f64; 2]> = placed.iter().rev().map(|&x| [x, lo.y - rows * step]).collect();
                app.document.add_dimension_chain(view, &points);
                rows += 1.0;
            }
            let mut columns = 1.0;
            if up.len() > 2 {
                let points: Vec<[f64; 2]> = up.iter().map(|&y| [lo.x, y]).collect();
                app.document.add_dimension_chain(view, &points);
                columns = 2.0;
            }
            app.document.add_dimension(view, [lo.x - (columns - 1.0) * step, lo.y], [lo.x - (columns - 1.0) * step, hi.y]);
            let placed = within(items.1, lo.y, hi.y);
            if placed.len() > 2 {
                let points: Vec<[f64; 2]> = placed.iter().map(|&y| [lo.x - columns * step, y]).collect();
                app.document.add_dimension_chain(view, &points);
                columns += 1.0;
            }
            app.document.set_crop(view, Some(([lo.x - (columns + 2.0) * step, lo.y - (rows + 2.0) * step - under], [hi.x + 2.0 * step, hi.y + 2.0 * step])));
        };
        // the text block under the plan
        let mm = |v: f64| format!("{}", (v * 1000.0).round() as i64);
        let mut text = vec![title.clone()];
        text.push(format!("{} {}", group.members.len(), l.text("elementen", "elements")));
        text.push(format!("{} × {} × {} mm", mm(size.x), mm(size.y), mm(size.z)));
        text.push(format!("{:.3} m³", volume).replace('.', if l == Language::Dutch { "," } else { "." }));
        let line = scale * NOTE_HEIGHT * 1.6;
        let block = (text.len() + 1) as f64 * line;
        let xs = |b: &(DVec3, DVec3)| [b.0.x, b.1.x];
        let ys = |b: &(DVec3, DVec3)| [b.0.y, b.1.y];
        let zs = |b: &(DVec3, DVec3)| [b.0.z, b.1.z];
        measure(self, &plan, lo.truncate(), hi.truncate(), boxes.iter().flat_map(xs).collect(), boxes.iter().flat_map(ys).collect(), (cast.iter().map(|c| c.x).collect(), cast.iter().map(|c| c.y).collect()), block);
        let top = lo.y - (if cast.is_empty() { 4.0 } else { 5.0 }) * step;
        for (k, row) in text.iter().enumerate() {
            self.document.add_note(&plan, [lo.x, top - (k + 1) as f64 * line], row);
        }
        // what each element is reinforced with, at its middle in the plan: its mark in the
        // bending schedule and its nets ("(3) #Ø8-150", with a second net after a slash)
        let net = |n: &bim_core::reinforcement::Net| format!("#\u{d8}{:.0}-{:.0}", n.diameter * 1000.0, n.spacing * 1000.0);
        let mut tags: Vec<([f64; 2], String)> = Vec::new();
        for (member, a, b, _) in all.iter().filter(|b| !b.3) {
            let Some(e) = self.modeller.model.get(*member) else { continue };
            let Some(nets) = e.nets else { continue };
            // (with what stands at its foot and over its head)
            let more: String = e.extras.iter().filter_map(|x| match x {
                bim_core::reinforcement::Extra::Starters { diameter, spacing, .. } => Some(format!(" + {} \u{d8}{:.0}-{:.0}", l.text("stekken", "starters"), diameter * 1000.0, spacing * 1000.0)),
                bim_core::reinforcement::Extra::HeadHairpins { diameter, spacing, .. } => Some(format!(" + {} \u{d8}{:.0}-{:.0}", l.text("hrspld", "hairpins"), diameter * 1000.0, spacing * 1000.0)),
                _ => None,
            }).collect();
            let said = match &nets.top {
                Some(top) => format!("({}) {} / {}{more}", self.first_mark(*member), net(&nets.bottom), net(top)),
                None => format!("({}) {}{more}", self.first_mark(*member), net(&nets.bottom)),
            };
            let at = (*a + *b) / 2.0;
            // a tag that would stand on another moves a line down
            let mut at = [at.x, at.y];
            while tags.iter().any(|(q, _)| (q[0] - at[0]).abs() < 1.2 && (q[1] - at[1]).abs() < line) {
                at[1] -= line;
            }
            tags.push((at, said));
        }
        // and what is cast in says what it is, beside where it lies
        for (member, a, b, _) in all.iter().filter(|b| b.3) {
            let Some(said) = self.modeller.model.get(*member).and_then(|e| e.cast_in.as_ref().map(|c| if c.designation.is_empty() { e.name.clone() } else { c.designation.clone() })) else { continue };
            let at = (*a + *b) / 2.0;
            let mut at = [at.x + 2.0 * line, at.y];
            while tags.iter().any(|(q, _)| (q[0] - at[0]).abs() < 1.2 && (q[1] - at[1]).abs() < line) {
                at[1] -= line;
            }
            tags.push((at, said));
        }
        for (at, said) in &tags {
            self.document.add_note(&plan, *at, said);
        }
        // a section's own frame: along its line from its start, and the height
        measure(self, &long, DVec2::new(0.0, lo.z), DVec2::new(size.x, hi.z), boxes.iter().flat_map(|b| xs(b).map(|x| x - lo.x)).collect(), boxes.iter().flat_map(zs).collect(), (cast.iter().map(|c| c.x - lo.x).collect(), cast.iter().map(|c| c.z).collect()), 0.0);
        measure(self, &cross, DVec2::new(0.0, lo.z), DVec2::new(size.y, hi.z), boxes.iter().flat_map(|b| ys(b).map(|y| y - lo.y)).collect(), boxes.iter().flat_map(zs).collect(), (cast.iter().map(|c| c.y - lo.y).collect(), cast.iter().map(|c| c.z).collect()), 0.0);
        // the group alone: the others of the model are hidden in these views
        let entry = if self.models.len() <= 1 { 0 } else { self.models.iter().position(|m| Some(m.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        let others: std::sync::Arc<crate::units::UnitKeySet> = std::sync::Arc::new(
            self.modeller.model.iter().filter(|o| !group.members.contains(&o.id)).map(|o| crate::units::UnitKey::Element(crate::model::ElementKey { model: entry, source: o.id.0 })).collect(),
        );
        for view in [&plan, &long, &cross] {
            self.document.set_view_hidden(view, others.clone());
        }
        // the sheet: the plan above, the long section under it, the cross section beside that,
        // on the smallest usual paper they fit on
        let sheet = self.document.add_sheet(&title);
        let views = [plan.clone(), long.clone(), cross.clone()];
        let items = self.layout_items(&views);
        let [p, g, c] = [0, 1, 2].map(|k| items.get(k).map_or([0.0; 2], |i| [(i.hi[0] - i.lo[0]) / scale, (i.hi[1] - i.lo[1]) / scale]));
        let total = [p[0].max(g[0] + GAP + c[0]), p[1] + GAP + g[1].max(c[1])];
        for (_, paper) in crate::document::PAPERS.iter().skip(1) {
            self.document.set_paper(&sheet, *paper);
            let (lo, hi) = self.placement_area(*paper);
            if total[0] <= hi[0] - lo[0] && total[1] <= hi[1] - lo[1] {
                break;
            }
        }
        let Some(paper) = self.document.sheet(&sheet).map(|s| s.paper) else { return };
        let (lo, hi) = self.placement_area(paper);
        let (left, top) = ((lo[0] + hi[0] - total[0]) / 2.0, (lo[1] + hi[1] + total[1]) / 2.0);
        let centres = [[left + p[0] / 2.0, top - p[1] / 2.0], [left + g[0] / 2.0, top - p[1] - GAP - g[1] / 2.0], [left + g[0] + GAP + c[0] / 2.0, top - p[1] - GAP - c[1] / 2.0]];
        for (k, view) in views.iter().enumerate() {
            let (Some(i), Some(item)) = (self.document.place_plan(&sheet, view), items.get(k)) else { continue };
            self.document.set_scale(&sheet, i, scale);
            // a placed view stands on the middle of all it cuts: moved so that what it shows lies
            // where it should
            let drawn = [(item.lo[0] + item.hi[0]) / 2.0, (item.lo[1] + item.hi[1]) / 2.0];
            self.document.put_placed(&sheet, i, [centres[k][0] - drawn[0] / scale, centres[k][1] - drawn[1] / scale]);
        }
        self.tag_plans();
        self.open_doc_sheet(&sheet);
    }
}
