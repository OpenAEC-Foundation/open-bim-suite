//! Assembly drawings: a group of the model drawn on a sheet of its own, as the piece it is made
//! as: a concrete hull with its floor, its walls and its compartments, say.
//!
//! - **Three views**, of the group alone (the rest of the model is hidden in them): a plan cut
//!   halfway up, a section along its length and one across it, each through its middle.
//! - **Dimensions** in each: a chain through the faces of its elements along the foot and up
//!   the side (the wall thicknesses and the clear sizes between them), and outside that its
//!   whole length, width and height. Every end holds on to the element it measures, so the
//!   dimensions follow the piece.
//! - **Reinforcement**: every element with nets has a label in the plan with its mark in the
//!   bending schedule ("(3) #Ø8-150") and what stands at its foot and over its head, beside its
//!   wall and turned along it, clear of the walls, the section lines and the other texts; the
//!   sections show the bars they cut.
//! - **What is cast in** (an anchor, a sleeve, a channel) is measured in a row of its own, to
//!   its middle, and has a label in the plan ("M30"). Where it lies along its own axis is the
//!   place of its wall and is not measured.
//! - **Section marks**: the plan shows the marks A and B of its own two sections.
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
const GAP: f64 = 0.01;
/// The room a caption takes under a view, below the bubbles of its grid lines, and the bubbles
/// of the view under it over that.
const CAPTION: f64 = 0.0135;
const BUBBLES: f64 = 0.0095;
/// How far apart the vertical dimension lines are: their figures stand upright beside them.
const COLUMN: f64 = 0.011;
/// How far the line of a section runs on past the piece.
const RUN_ON: f64 = 0.004;

/// A box on the plan (x, y), to keep texts apart.
#[derive(Debug, Clone, Copy)]
struct Taken(DVec2, DVec2);

impl Taken {
    /// The box of a text of `lines` lines of at most `letters` letters around `centre`, upright or
    /// turned a quarter.
    fn text(centre: DVec2, letters: usize, lines: usize, scale: f64, turned: bool) -> Self {
        let half = DVec2::new(letters as f64 * 0.29 + 0.3, lines as f64 * 0.65) * NOTE_HEIGHT * scale;
        let half = if turned { half.perp().abs() } else { half };
        Self(centre - half, centre + half)
    }

    /// How much of it the other covers.
    fn shares(&self, other: &Taken) -> f64 {
        let over = self.1.min(other.1) - self.0.max(other.0);
        over.x.max(0.0) * over.y.max(0.0)
    }
}

/// The first of `places` whose text is clear of everything in `taken`, else the one that shares
/// the least with it.
fn clearest(places: &[DVec2], taken: &[Taken], of: impl Fn(DVec2) -> Taken) -> Option<DVec2> {
    let covered = |at: &DVec2| taken.iter().map(|t| of(*at).shares(t)).sum::<f64>();
    places.iter().copied().find(|at| covered(at) <= 1e-9).or_else(|| places.iter().copied().min_by(|a, b| covered(a).total_cmp(&covered(b))))
}

/// The stations of a chain: the values sorted, those within a millimetre of another once.
fn stations(mut at: Vec<f64>) -> Vec<f64> {
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    at
}

impl App {
    /// Sets `key` of how view `view` is presented, and leaves the rest of it.
    fn present(&mut self, view: &str, key: &str, value: serde_json::Value) {
        let mut all = self.document.view_presentation(view).clone();
        if !all.is_object() {
            all = serde_json::json!({});
        }
        all[key] = value;
        self.document.set_view_presentation(view, all);
    }

    /// The drawing template for what a group is made of: wood framing when it has framed walls or
    /// timber, steel when it is of bars and plates alone, else prefab concrete.
    fn trade_template(&self, group: &bim_core::Group) -> &'static str {
        let elements: Vec<&bim_core::Element> = group.members.iter().filter_map(|m| self.modeller.model.get(*m)).collect();
        let timber = |e: &&bim_core::Element| e.grade.as_deref().is_some_and(|g| (g.starts_with('C') && !g.contains('/')) || g.starts_with("GL") || g.starts_with('D'));
        let linear = |e: &&bim_core::Element| matches!(e.shape, bim_core::Shape::Linear(_)) && e.reinforcement.is_none() && e.class() != bim_core::reinforcement::BAR_CLASS;
        if elements.iter().any(|e| matches!(e.shape, bim_core::Shape::System(_)) || timber(e)) {
            "fabrication-wood"
        } else if elements.iter().any(linear) && elements.iter().all(|e| linear(e) || matches!(e.class(), "IfcPlate" | "IfcElementAssembly" | "IfcMechanicalFastener" | "IfcFastener" | "IfcDiscreteAccessory")) {
            "fabrication-steel"
        } else {
            "fabrication-prefab-concrete"
        }
    }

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
        // where each cast-in item lies, and the way it runs into its host
        let cast: Vec<(DVec3, DVec3)> = all.iter().filter(|b| b.3).filter_map(|b| Some(((b.1 + b.2) / 2.0, self.modeller.model.get(b.0)?.cast_in.as_ref()?.axis))).collect();
        // their stations along `way`: not of those that run that way themselves
        let across = |way: DVec3| -> Vec<f64> { cast.iter().filter(|(_, axis)| axis.dot(way).abs() < 0.7).map(|(at, _)| at.dot(way)).collect() };
        let Some((lo, hi)) = boxes.iter().copied().reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b))) else { return };
        let size = hi - lo;
        if size.x < 0.1 || size.y < 0.1 || size.z < 0.01 {
            return;
        }
        let title = crate::app::drawings::templates::group_title(&group);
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
        // one scale for all three, as such a piece is drawn: 1:50, a small one 1:20, a very long
        // one 1:100; the paper is taken as large as that asks
        let longest = size.x.max(size.y);
        let scale = if longest <= 5.0 { 20.0 } else if longest <= 20.0 { 50.0 } else { 100.0 };
        let (step, column, run_on) = (scale * STEP, scale * COLUMN, scale * RUN_ON);
        // the sections through its middle: along its length, looking to the back, and across it
        let middle = (lo + hi) / 2.0;
        let long_name = named(self, l.text("Langsdoorsnede A-A", "Long section A-A"));
        let cross_name = named(self, l.text("Dwarsdoorsnede B-B", "Cross section B-B"));
        let lines = [([lo.x - run_on, middle.y], [hi.x + run_on, middle.y]), ([middle.x, lo.y - run_on], [middle.x, hi.y + run_on])];
        let long = self.document.add_section_of(SectionKind::Section, &long_name, lines[0].0, lines[0].1, hi.y - middle.y + 0.02);
        let cross = self.document.add_section_of(SectionKind::Section, &cross_name, lines[1].0, lines[1].1, middle.x - lo.x + 0.02);
        let (Some(long), Some(cross)) = (long, cross) else { return };
        // they are drawings of this assembly, by the drawing template of what it is made of
        let template = self.trade_template(&group);
        for view in [&plan, &long, &cross] {
            self.present(view, "assembly", id.into());
            self.follow_template(view, Some(template));
        }
        // the plan shows the marks of its own sections alone
        for (view, mark) in [(&long, "A"), (&cross, "B")] {
            self.present(view, "mark", mark.into());
        }
        self.present(&plan, "section_marks", serde_json::json!([long, cross]));
        // what a view measures: its chain along the foot and up the side, then the whole sizes
        // outside them, and its crop around both
        let measure = |app: &mut App, view: &str, lo: DVec2, hi: DVec2, across: Vec<f64>, up: Vec<f64>, items: (Vec<f64>, Vec<f64>), under: f64| {
            app.document.set_view_scale(view, scale);
            let (across, up) = (stations(across), stations(up));
            // what is cast in: where each lies between the ends, in a row of its own, and the
            // whole size outside them all
            let within = |at: Vec<f64>, from: f64, to: f64| -> Vec<f64> { stations(at.into_iter().filter(|v| *v > from + 0.001 && *v < to - 0.001).chain([from, to]).collect()) };
            // (a row of cast-in stations stands a little further off: its witness lines keep out of
            // the figures of the chain before it)
            const FURTHER: f64 = 0.4;
            let mut rows = 0.0;
            for at in [across, within(items.0, lo.x, hi.x)].into_iter().filter(|at| at.len() > 2) {
                rows += if rows > 0.0 { FURTHER } else { 0.0 };
                let points: Vec<[f64; 2]> = at.iter().rev().map(|&x| [x, lo.y - rows * step]).collect();
                app.document.add_dimension_chain(view, &points);
                rows += 1.0;
            }
            app.document.add_dimension(view, [hi.x, lo.y - rows * step], [lo.x, lo.y - rows * step]);
            let mut columns = 0.0;
            for at in [up, within(items.1, lo.y, hi.y)].into_iter().filter(|at| at.len() > 2) {
                columns += if columns > 0.0 { FURTHER } else { 0.0 };
                let points: Vec<[f64; 2]> = at.iter().map(|&y| [lo.x - columns * column, y]).collect();
                app.document.add_dimension_chain(view, &points);
                columns += 1.0;
            }
            app.document.add_dimension(view, [lo.x - columns * column, lo.y], [lo.x - columns * column, hi.y]);
            let (rows, columns) = (rows + 1.0, columns + 1.0);
            // (a text block stands below the bubbles of the grid lines)
            let foot = if under > 0.0 { (5.0 * step).max((rows + 2.0) * step) + under } else { (rows + 2.0) * step };
            app.document.set_crop(view, Some(([lo.x - (columns + 0.5) * column, lo.y - foot], [hi.x + 2.0 * step, hi.y + 2.0 * step])));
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
        measure(self, &plan, lo.truncate(), hi.truncate(), boxes.iter().flat_map(xs).collect(), boxes.iter().flat_map(ys).collect(), (across(DVec3::X), across(DVec3::Y)), block);
        let top = lo.y - 5.0 * step;
        for (k, row) in text.iter().enumerate() {
            self.document.add_note(&plan, [lo.x, top - (k + 1) as f64 * line], row);
        }
        // a section's own frame: along its line from its start, and the height
        measure(self, &long, DVec2::new(run_on, lo.z), DVec2::new(size.x + run_on, hi.z), boxes.iter().flat_map(|b| xs(b).map(|x| x - lo.x + run_on)).collect(), boxes.iter().flat_map(zs).collect(), (across(DVec3::X).iter().map(|x| x - lo.x + run_on).collect(), across(DVec3::Z)), 0.0);
        measure(self, &cross, DVec2::new(run_on, lo.z), DVec2::new(size.y + run_on, hi.z), boxes.iter().flat_map(|b| ys(b).map(|y| y - lo.y + run_on)).collect(), boxes.iter().flat_map(zs).collect(), (across(DVec3::Y).iter().map(|y| y - lo.y + run_on).collect(), across(DVec3::Z)), 0.0);
        for view in [&plan, &long, &cross] {
            self.hold_drawing(view, &group.members);
        }
        // the labels: clear of the walls, the section lines with their letters, what the plan
        // says by itself (its spaces) and each other
        self.tag_plans();
        let flat = |b: &(DVec3, DVec3)| b.1.z - b.0.z < (b.1.x - b.0.x).min(b.1.y - b.0.y);
        let mut taken: Vec<Taken> = boxes.iter().filter(|b| !flat(b)).map(|b| Taken(b.0.truncate(), b.1.truncate())).collect();
        let paper = scale / 1000.0;
        for (from, to) in lines {
            let (from, to) = (DVec2::from(from), DVec2::from(to));
            let ahead = (to - from).normalize().perp() * 11.0 * paper;
            taken.push(Taken(from - paper, to + paper));
            taken.extend([from, to].map(|end| Taken(end.min(end + ahead) - 1.5 * paper, end.max(end + ahead) + 1.5 * paper)));
        }
        let size_of = |said: &str| (said.lines().map(|r| r.chars().count()).max().unwrap_or(0), said.lines().count());
        // what the plan says by itself of a space (its name, its area: they move as one) goes up
        // or down where a section line runs through it
        let own = self.document.view_notes(&plan).map_or(0, <[_]>::len);
        let mut names: std::collections::BTreeMap<String, (usize, Taken)> = std::collections::BTreeMap::new();
        if let Some(p) = self.document.plan(&plan) {
            for (k, target) in &p.tag_targets {
                let (Some(note), crate::document::TagTarget::Offset(key)) = (p.tags.get(*k), target) else { continue };
                let (letters, rows) = size_of(&note.text);
                let one = Taken::text(DVec2::from(note.at) + DVec2::Y * (note.size * scale * 0.35), letters, rows, scale, false);
                names.entry(key.clone()).and_modify(|(_, all)| *all = Taken(all.0.min(one.0), all.1.max(one.1))).or_insert((*k, one));
            }
        }
        for (k, whole) in names.into_values() {
            let at = |shift: DVec2| Taken(whole.0 + shift, whole.1 + shift);
            let shifts = [0.0, -1.0, 1.0, -2.0, 2.0, -3.0, 3.0, -4.0, 4.0].map(|n| DVec2::Y * n * 2.5 * paper);
            let Some(shift) = clearest(&shifts, &taken, at) else { continue };
            if let Some(from) = self.document.view_tags(&plan).get(k).map(|n| DVec2::from(n.at)).filter(|_| shift != DVec2::ZERO) {
                self.document.move_view_tag(&plan, own + k, (from + shift).to_array());
            }
            taken.push(at(shift));
        }
        let inside = |at: &DVec2| at.x > lo.x && at.x < hi.x && at.y > lo.y && at.y < hi.y;
        // what is cast in first: it has the least choice, beside where it lies
        let (items, concrete): (Vec<_>, Vec<_>) = all.iter().copied().partition(|b| b.3);
        for (member, a, b, _) in items {
            let ty = crate::document::LabelType::CAST_IN;
            let (letters, rows) = size_of(&self.label_says(member, ty));
            let half = {
                let t = Taken::text(DVec2::ZERO, letters, rows, scale, false);
                t.1 + (b - a).truncate() / 2.0 + paper
            };
            let at = ((a + b) / 2.0).truncate();
            // to the right and above first: the dimensions stand on the other sides
            let sides = [DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y];
            let places: Vec<DVec2> = [0.0, 1.0, -1.0, 2.0, -2.0].into_iter().flat_map(|aside| sides.map(|s| at + s * half + s.perp() * aside * 3.5 * paper))
                .filter(|q| inside(q) || q.x > hi.x || q.y > hi.y).collect();
            let of = |q| Taken::text(q, letters, rows, scale, false);
            let Some(place) = clearest(&places, &taken, of) else { continue };
            if self.place_label(&plan, member, ty, place.to_array(), 0.0) {
                taken.push(of(place));
            }
        }
        for (member, a, b, _) in concrete {
            let ty = crate::document::LabelType::REINFORCEMENT;
            let (letters, rows) = size_of(&self.label_says(member, ty));
            if letters == 0 {
                continue;
            }
            let (at, spread) = (((a + b) / 2.0).truncate(), (b - a).truncate());
            let turned = !flat(&(a, b)) && spread.y > spread.x;
            let along = [0.5, 0.35, 0.65, 0.2, 0.8, 0.1, 0.9].map(|part| part - 0.5);
            let places: Vec<DVec2> = if flat(&(a, b)) {
                along.into_iter().flat_map(|y| along.map(|x| at + spread * DVec2::new(x, y))).collect()
            } else {
                // beside the wall, on the side of the middle of the piece first
                let way = if turned { DVec2::Y } else { DVec2::X };
                let toward = if (middle.truncate() - at).dot(way.perp()) >= 0.0 { way.perp() } else { -way.perp() };
                let off = Taken::text(DVec2::ZERO, letters, rows, scale, turned).1.dot(way.perp().abs()) + spread.dot(way.perp().abs()) / 2.0 + paper;
                [toward, -toward].into_iter().flat_map(|side| along.map(|part| at + side * off + way * spread.dot(way) * part)).filter(inside).collect()
            };
            let of = |q| Taken::text(q, letters, rows, scale, turned);
            let Some(place) = clearest(&places, &taken, of) else { continue };
            if self.place_label(&plan, member, ty, place.to_array(), if turned { std::f64::consts::FRAC_PI_2 } else { 0.0 }) {
                taken.push(of(place));
            }
        }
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
        // the names of the levels stand past the right end of a section
        let names = self.document.levels().iter().filter(|v| v.elevation > lo.z - 1.0 && v.elevation < hi.z + 1.0)
            .map(|v| v.name.chars().count() + 1 + self.document.level_label(v.elevation).chars().count()).max().map_or(0.0, |letters| 0.0015 + letters as f64 * 0.0018);
        // the plan stands over the long section: the piece starts at one place in both
        let start = |view: &str, from: f64| self.document.view_marks(view).and_then(|(_, crop)| crop).map_or(0.0, |(low, _)| (from - low[0]) / scale);
        let (in_plan, in_long) = (start(&plan, lo.x), start(&long, run_on));
        let (p_left, g_left) = ((in_long - in_plan).max(0.0), (in_plan - in_long).max(0.0));
        let c_left = g_left + g[0] + names + GAP;
        // from the top: the bubbles over the plan, the plan, its caption, the bubbles, the sections
        // and their captions
        let below = BUBBLES + p[1] + CAPTION + BUBBLES;
        let total = [(p_left + p[0] + BUBBLES).max(c_left + c[0] + names), below + g[1].max(c[1]) + CAPTION];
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
        let centres = [
            [left + p_left + p[0] / 2.0, top - BUBBLES - p[1] / 2.0],
            [left + g_left + g[0] / 2.0, top - below - g[1] / 2.0],
            [left + c_left + c[0] / 2.0, top - below - c[1] / 2.0],
        ];
        for (k, view) in views.iter().enumerate() {
            let (Some(i), Some(item)) = (self.document.place_plan(&sheet, view), items.get(k)) else { continue };
            self.document.set_scale(&sheet, i, scale);
            // a placed view stands on the middle of all it cuts: moved so that what it shows lies
            // where it should
            let drawn = [(item.lo[0] + item.hi[0]) / 2.0, (item.lo[1] + item.hi[1]) / 2.0];
            let at = [centres[k][0] - drawn[0] / scale, centres[k][1] - drawn[1] / scale];
            self.document.put_placed(&sheet, i, at);
            // its caption under the bubbles at its foot
            let foot = [centres[k][0] - (item.hi[0] - item.lo[0]) / scale / 2.0, centres[k][1] - (item.hi[1] - item.lo[1]) / scale / 2.0 - CAPTION];
            self.present(view, "caption", serde_json::json!({"offset": [foot[0] - at[0], foot[1] - at[1]]}));
        }
        self.tag_plans();
        self.open_doc_sheet(&sheet);
    }
}
