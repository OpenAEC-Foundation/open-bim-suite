//! Assembly drawings: a group of the model drawn on sheets of its own, as the piece it is made
//! as: a concrete hull with its floor, its walls and its compartments, say.
//!
//! **Which sheets, and what stands on them**, the drawing templates say (`bim_library::template`):
//! every template that builds on the one for what the piece is made of and has a sheet layout
//! gives one sheet. A concrete hull so gets a formwork drawing and a reinforcement drawing, a
//! steel or a timber piece one drawing. The layout names the parts of the sheet in rows, says
//! whether the piece is measured in chains and what is labelled. The parts:
//!
//! - **A plan, a long and a cross section**, of the group alone (the rest of the model is hidden
//!   in them): the plan cut halfway up, the sections through its middle.
//! - **An isometric view** of the group alone, from a corner and from above.
//! - **The bending schedule and the list of what is cast in**, of the group alone; they are made
//!   again with every change of the model.
//!
//! In the views:
//!
//! - **Dimensions**: a chain through the faces of its elements along the foot and up the side
//!   (the wall thicknesses and the clear sizes between them), where the layout asks chains, and
//!   outside that its whole length, width and height. Every end holds on to the element it
//!   measures, so the dimensions follow the piece.
//! - **Reinforcement**: every element with nets has a label in the plan with its mark in the
//!   bending schedule ("(3) #Ø8-150") and what stands at its foot and over its head, beside its
//!   wall and turned along it, clear of the walls, the section lines and the other texts; the
//!   sections show the bars they cut.
//! - **What is cast in** (an anchor, a sleeve, a channel) is measured in a row of its own, to
//!   its middle, and has a label in the plan ("M30"). Where it lies along its own axis is the
//!   place of its wall and is not measured.
//! - **Section marks**: the plan shows the marks A and B of its own two sections.
//! - **A text block** under the plan: its mark and name, how many elements it has, its sizes in
//!   millimetres, its volume and its mass, its concrete; on a reinforcement drawing its cover and
//!   its steel.
//! - **The sheet** is named after the group and the drawing. Its parts stand in columns: the plan
//!   over the long section, so that the piece starts at one place in both. All at 1:50 (a small
//!   group 1:20, a very long one 1:100) on the smallest usual paper they fit on.
//!
//! The views and the sheets are ordinary ones: they follow the model and can be changed as any.

use crate::app::drawings::element_drawing::STEP;
use crate::app::App;
use crate::document::{PlanKind, SectionKind, NOTE_HEIGHT};
use bim_core::{ElementId, Shape};
use bim_library::template::{SheetLayout, SheetPart};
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

/// The mass of reinforced concrete (kg/m³).
const CONCRETE: f64 = 2500.0;

/// A group as it is drawn: its elements each with its box in the project's frame (and whether it
/// is something cast in), the box around them, and their volume.
struct Piece {
    group: bim_core::Group,
    title: String,
    all: Vec<(ElementId, DVec3, DVec3, bool)>,
    /// The boxes of its elements but what is cast in, and around them.
    boxes: Vec<(DVec3, DVec3)>,
    lo: DVec3,
    hi: DVec3,
    /// Where each cast-in item lies, and the way it runs into its host.
    cast: Vec<(DVec3, DVec3)>,
    volume: f64,
}

/// A part of the sheet: what it is, its view, and the size it takes on paper with what stands
/// around it.
struct Placed {
    part: SheetPart,
    view: String,
    /// The view itself on paper, and the room on its left, over it, on its right and under it.
    size: [f64; 2],
    room: [f64; 4],
}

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
    pub fn present(&mut self, view: &str, key: &str, value: serde_json::Value) {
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
        } else if elements.iter().any(|e| matches!(&e.shape, Shape::Planar(p) if matches!(p.form, bim_core::element::PlanarForm::Slab { .. })))
            && elements.iter().filter(|e| matches!(&e.shape, Shape::Planar(p) if matches!(p.form, bim_core::element::PlanarForm::Wall { .. }))).count() >= 3
        {
            // a floor with walls round it
            "fabrication-prefab-concrete-hull"
        } else {
            "fabrication-prefab-concrete"
        }
    }

    /// The group `id` as it is drawn; none when it has no element with a shape.
    fn piece(&self, id: u64) -> Option<Piece> {
        let group = self.modeller.model.group(id).cloned()?;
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
        let (lo, hi) = boxes.iter().copied().reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b)))?;
        let size = hi - lo;
        let title = crate::app::drawings::templates::group_title(&group);
        (size.x >= 0.1 && size.y >= 0.1 && size.z >= 0.01).then_some(Piece { group, title, all, boxes, lo, hi, cast, volume })
    }

    /// Makes the drawings of the group `id`, each on a sheet, and shows the first. Nothing when
    /// the group has no element with a shape.
    pub fn assembly_drawing(&mut self, id: u64, l: Language) {
        let Some(piece) = self.piece(id) else { return };
        let trade = self.trade_template(&piece.group);
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let mut drawings: Vec<(String, String, SheetLayout)> = self.library.sheet_templates(trade).into_iter()
            .filter_map(|t| Some((t.key.clone(), t.name(lang).to_string(), t.sheet.clone()?))).collect();
        if drawings.is_empty() {
            // (a project whose templates say nothing of a sheet)
            let rows = vec![vec![SheetPart::Plan], vec![SheetPart::LongSection, SheetPart::CrossSection]];
            drawings.push((trade.to_string(), String::new(), SheetLayout { rows, chains: true, label_bars: true, label_cast_in: true, ..Default::default() }));
        }
        // several drawings of one piece are told apart by their names
        let several = drawings.len() > 1;
        let mut first = None;
        for (template, name, layout) in &drawings {
            let word = Some(name.as_str()).filter(|_| several);
            if let Some(sheet) = self.assembly_sheet(&piece, template, word, layout, l) {
                first.get_or_insert(sheet);
            }
        }
        self.tag_plans();
        if let Some(sheet) = first {
            self.open_doc_sheet(&sheet);
        }
    }

    /// The lines of the text block of a piece; with `steel` those of its reinforcement.
    fn piece_text(&self, piece: &Piece, steel: bool, l: Language) -> Vec<String> {
        let mm = |v: f64| format!("{}", (v * 1000.0).round() as i64);
        let point = |s: String| s.replace('.', if l == Language::Dutch { "," } else { "." });
        let size = piece.hi - piece.lo;
        let mut text = vec![piece.title.clone()];
        text.push(format!("{} {}", piece.group.members.len(), l.text("elementen", "elements")));
        text.push(format!("{} × {} × {} mm", mm(size.x), mm(size.y), mm(size.z)));
        text.push(point(format!("{:.3} m³", piece.volume)));
        let elements: Vec<&bim_core::Element> = piece.group.members.iter().filter_map(|m| self.modeller.model.get(*m)).filter(|e| e.cast_in.is_none()).collect();
        let concrete = elements.iter().any(|e| e.plate_bars().is_some() || e.reinforcement.is_some());
        if concrete {
            text.push(point(format!("{} {:.1} t ({CONCRETE:.0} kg/m³)", l.text("Massa circa", "Mass about"), piece.volume * CONCRETE / 1000.0)));
        }
        let distinct = |mut of: Vec<String>| {
            of.sort();
            of.dedup();
            of.join(", ")
        };
        let grades = distinct(elements.iter().filter_map(|e| e.grade.clone()).collect());
        if !grades.is_empty() {
            text.push(format!("{}: {grades}", l.text("Sterkteklasse", "Grade")));
        }
        if steel {
            let covers = distinct(elements.iter().flat_map(|e| e.bar_covers()).map(mm).collect());
            if !covers.is_empty() {
                text.push(format!("{}: {covers} mm", l.text("Dekking", "Cover")));
            }
            let weight: f64 = elements
                .iter()
                .filter_map(|e| {
                    let rules = self.document.bar_rules().in_concrete(e.grade.as_deref());
                    let bars = crate::app::common::bars::bars_of(&self.modeller.model, e)?.ok()?;
                    Some(bars.iter().map(|b| b.made_weight(&rules)).sum::<f64>())
                })
                .sum();

            if weight > 0.0 && piece.volume > 0.0 {
                text.push(format!("{}: {weight:.0} kg ({:.0} kg/m³)", l.text("Wapeningsstaal", "Reinforcing steel"), weight / piece.volume));
            }
        }
        text
    }

    /// Makes one drawing of a piece by `template`: the views and tables its layout names, on a
    /// sheet; `word` tells the drawing from the others of the piece. Its sheet.
    fn assembly_sheet(&mut self, piece: &Piece, template: &str, word: Option<&str>, layout: &SheetLayout, l: Language) -> Option<String> {
        let Piece { group, boxes, lo, hi, cast, .. } = piece;
        let (id, lo, hi) = (group.id, *lo, *hi);
        let size = hi - lo;
        let title = word.map_or(piece.title.clone(), |word| format!("{} · {word}", piece.title));
        let has = |part: SheetPart| layout.rows.iter().flatten().any(|p| *p == part);
        // the stations of what is cast in along `way`: not of those that run that way themselves
        let across = |way: DVec3| -> Vec<f64> { cast.iter().filter(|(_, axis)| axis.dot(way).abs() < 0.7).map(|(at, _)| at.dot(way)).collect() };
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
        let level = level?;
        let elevation = self.document.levels().iter().find(|l| l.path == level).map_or(0.0, |l| l.elevation);
        let word = l.text("Plattegrond", "Plan");
        let plan = has(SheetPart::Plan).then(|| self.document.add_plan_of(&level, PlanKind::Floor, word)).flatten();
        if let Some(plan) = &plan {
            let plan_name = named(self, word);
            self.document.set_view_name(plan, &plan_name);
            self.document.set_view_depth(plan, (elevation - lo.z).max(0.0) + 0.01);
            self.document.set_cut(plan, (lo.z + hi.z) / 2.0 - elevation);
        }
        // one scale for all three, as such a piece is drawn: 1:50, a small one 1:20, a very long
        // one 1:100; the paper is taken as large as that asks
        let longest = size.x.max(size.y);
        let scale = if longest <= 5.0 { 20.0 } else if longest <= 20.0 { 50.0 } else { 100.0 };
        let (step, column, run_on) = (scale * STEP, scale * COLUMN, scale * RUN_ON);
        // the sections through its middle: along its length, looking to the back, and across it
        let middle = (lo + hi) / 2.0;
        let lines = [([lo.x - run_on, middle.y], [hi.x + run_on, middle.y]), ([middle.x, lo.y - run_on], [middle.x, hi.y + run_on])];
        let corner = crate::app::drawings::isometric::isometric_line([lo.x, lo.y], [hi.x, hi.y], 0);
        let mut section = |part: SheetPart, kind: SectionKind, name: &str, (from, to): ([f64; 2], [f64; 2]), depth: f64| {
            let name = has(part).then(|| named(self, name))?;
            self.document.add_section_of(kind, &name, from, to, depth)
        };
        let long = section(SheetPart::LongSection, SectionKind::Section, l.text("Langsdoorsnede A-A", "Long section A-A"), lines[0], hi.y - middle.y + 0.02);
        let cross = section(SheetPart::CrossSection, SectionKind::Section, l.text("Dwarsdoorsnede B-B", "Cross section B-B"), lines[1], middle.x - lo.x + 0.02);
        let isometric = section(SheetPart::Isometric, SectionKind::Isometric, l.text("Isometrie", "Isometric view"), corner, 1.0);
        // they are drawings of this assembly, by its drawing template
        let views: Vec<String> = [&plan, &long, &cross, &isometric].into_iter().flatten().cloned().collect();
        for view in &views {
            self.present(view, "assembly", id.into());
            // its caption is its own, and no frame stands round it
            self.present(view, "sheet_caption", false.into());
            self.follow_template(view, Some(template));
            self.document.set_view_scale(view, scale);
        }
        // the plan shows the marks of its own sections alone
        for (view, mark) in [(&long, "A"), (&cross, "B")] {
            if let Some(view) = view {
                self.present(view, "mark", mark.into());
            }
        }
        if let Some(plan) = &plan {
            let marks: Vec<&String> = [&long, &cross].into_iter().flatten().collect();
            self.present(plan, "section_marks", serde_json::json!(marks));
        }
        // the tables: views of their own that show nothing of the model
        let mut table = |part: SheetPart, of: &str, name: &str| {
            let name = has(part).then(|| named(self, name))?;
            let path = self.document.add_plan_of(&level, PlanKind::Floor, &name)?;
            self.document.set_view_name(&path, &name);
            self.document.set_view_scale(&path, scale);
            self.document.set_view_presentation(&path, serde_json::json!({ "schedule": { "of": of, "group": id }, "assembly": id, "grids": false, "section_marks": false, "sheet_caption": false }));
            Some(path)
        };
        let bar_schedule = table(SheetPart::BarSchedule, "bars", l.text("Buigstaat", "Bar schedule"));
        let cast_in_schedule = table(SheetPart::CastInSchedule, "cast-in", l.text("Instortstaat", "Cast-in schedule"));
        // what a view measures: its chain along the foot and up the side, then the whole sizes
        // outside them, and its crop around both
        let measure = |app: &mut App, view: &str, lo: DVec2, hi: DVec2, across: Vec<f64>, up: Vec<f64>, items: (Vec<f64>, Vec<f64>), under: f64| {
            // (the whole sizes alone where the layout asks no chains)
            let (across, up, items) = if layout.chains { (across, up, items) } else { Default::default() };
            let (across, up) = (stations(across), stations(up));
            // what is cast in: where each lies between the ends, in a row of its own, and the
            // whole size outside them all
            let within = |at: Vec<f64>, from: f64, to: f64| -> Vec<f64> { stations(at.into_iter().filter(|v| *v > from + 0.001 && *v < to - 0.001).chain([from, to]).collect()) };
            // (a row of cast-in stations stands a little further off: its witness lines keep out of
            // the figures of the chain before it)
            const FURTHER: f64 = 0.4;
            // (with no chain the whole size stands where its second row would: clear of the letter
            // at the foot of a section line)
            let mut rows = if layout.chains { 0.0 } else { 1.0 };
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
        let text = self.piece_text(piece, layout.label_bars, l);
        let line = scale * NOTE_HEIGHT * 1.6;
        let block = (text.len() + 1) as f64 * line;
        let xs = |b: &(DVec3, DVec3)| [b.0.x, b.1.x];
        let ys = |b: &(DVec3, DVec3)| [b.0.y, b.1.y];
        let zs = |b: &(DVec3, DVec3)| [b.0.z, b.1.z];
        if let Some(plan) = &plan {
            measure(self, plan, lo.truncate(), hi.truncate(), boxes.iter().flat_map(xs).collect(), boxes.iter().flat_map(ys).collect(), (across(DVec3::X), across(DVec3::Y)), block);
            let top = lo.y - 5.0 * step;
            for (k, row) in text.iter().enumerate() {
                self.document.add_note(plan, [lo.x, top - (k + 1) as f64 * line], row);
            }
        }
        // a section's own frame: along its line from its start, and the height
        if let Some(long) = &long {
            measure(self, long, DVec2::new(run_on, lo.z), DVec2::new(size.x + run_on, hi.z), boxes.iter().flat_map(|b| xs(b).map(|x| x - lo.x + run_on)).collect(), boxes.iter().flat_map(zs).collect(), (across(DVec3::X).iter().map(|x| x - lo.x + run_on).collect(), across(DVec3::Z)), 0.0);
        }
        if let Some(cross) = &cross {
            measure(self, cross, DVec2::new(run_on, lo.z), DVec2::new(size.y + run_on, hi.z), boxes.iter().flat_map(|b| ys(b).map(|y| y - lo.y + run_on)).collect(), boxes.iter().flat_map(zs).collect(), (across(DVec3::Y).iter().map(|y| y - lo.y + run_on).collect(), across(DVec3::Z)), 0.0);
        }
        for view in [&plan, &long, &cross].into_iter().flatten() {
            self.hold_drawing(view, &group.members);
        }
        self.tag_plans();
        if let Some(plan) = &plan {
            self.label_piece(piece, plan, layout, scale, lines);
        }
        // the group alone: the others of the model are hidden in these views
        let entry = if self.models.len() <= 1 { 0 } else { self.models.iter().position(|m| Some(m.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        let others: std::sync::Arc<crate::units::UnitKeySet> = std::sync::Arc::new(
            self.modeller.model.iter().filter(|o| !group.members.contains(&o.id)).map(|o| crate::units::UnitKey::Element(crate::model::ElementKey { model: entry, source: o.id.0 })).collect(),
        );
        for view in &views {
            self.document.set_view_hidden(view, others.clone());
        }
        let of = |part: SheetPart| match part {
            SheetPart::Plan => plan.clone(),
            SheetPart::LongSection => long.clone(),
            SheetPart::CrossSection => cross.clone(),
            SheetPart::Isometric => isometric.clone(),
            SheetPart::BarSchedule => bar_schedule.clone(),
            SheetPart::CastInSchedule => cast_in_schedule.clone(),
            // (of a prefab unit: see `framed_set`)
            _ => None,
        };
        let rows: Vec<Vec<(SheetPart, String)>> = layout.rows.iter().map(|row| row.iter().filter_map(|part| Some((*part, of(*part)?))).collect()).collect();
        let captions = [
            (SheetPart::Plan, l.text("Plattegrond", "Plan")),
            (SheetPart::LongSection, l.text("Langsdoorsnede A-A", "Long section A-A")),
            (SheetPart::CrossSection, l.text("Dwarsdoorsnede B-B", "Cross section B-B")),
            (SheetPart::Isometric, l.text("Isometrie", "Isometric view")),
        ];
        self.compose(&title, rows, scale, [lo.x, run_on], (lo.z, hi.z), &captions)
    }

    /// Labels the elements of a piece in its plan: what is cast in, and the reinforcement, each
    /// where the layout asks it, clear of the walls, the section lines (`lines`) with their
    /// letters, what the plan says by itself (its spaces) and each other.
    fn label_piece(&mut self, piece: &Piece, plan: &str, layout: &SheetLayout, scale: f64, lines: [([f64; 2], [f64; 2]); 2]) {
        let Piece { all, boxes, lo, hi, .. } = piece;
        let (lo, hi) = (*lo, *hi);
        let middle = (lo + hi) / 2.0;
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
        let own = self.document.view_notes(plan).map_or(0, <[_]>::len);
        let mut names: std::collections::BTreeMap<String, (usize, Taken)> = std::collections::BTreeMap::new();
        if let Some(p) = self.document.plan(plan) {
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
            if let Some(from) = self.document.view_tags(plan).get(k).map(|n| DVec2::from(n.at)).filter(|_| shift != DVec2::ZERO) {
                self.document.move_view_tag(plan, own + k, (from + shift).to_array());
            }
            taken.push(at(shift));
        }
        let inside = |at: &DVec2| at.x > lo.x && at.x < hi.x && at.y > lo.y && at.y < hi.y;
        // what is cast in first: it has the least choice, beside where it lies
        let (items, concrete): (Vec<_>, Vec<_>) = all.iter().copied().partition(|b| b.3);
        for (member, a, b, _) in items.into_iter().filter(|_| layout.label_cast_in) {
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
            if self.place_label(plan, member, ty, place.to_array(), 0.0) {
                taken.push(of(place));
            }
        }
        for (member, a, b, _) in concrete.into_iter().filter(|_| layout.label_bars) {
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
            if self.place_label(plan, member, ty, place.to_array(), if turned { std::f64::consts::FRAC_PI_2 } else { 0.0 }) {
                taken.push(of(place));
            }
        }
    }

    /// Puts the parts of a drawing on a new sheet named `title`, in the rows and columns they
    /// are given in, on the smallest usual paper they fit on; its sheet. In the first column the
    /// piece starts at one place in every view: `start` is where it does in the plan and in the
    /// sections. A table that has nothing under it runs down past its row. `heights` is the foot
    /// and the head of the piece.
    fn compose(&mut self, title: &str, rows: Vec<Vec<(SheetPart, String)>>, scale: f64, start: [f64; 2], heights: (f64, f64), captions: &[(SheetPart, &str)]) -> Option<String> {
        let sheet = self.document.add_sheet(title);
        // the names of the levels stand past the right end of a section
        let names = self.document.levels().iter().filter(|v| v.elevation > heights.0 - 1.0 && v.elevation < heights.1 + 1.0)
            .map(|v| v.name.chars().count() + 1 + self.document.level_label(v.elevation).chars().count()).max().map_or(0.0, |letters| 0.0015 + letters as f64 * 0.0018);
        let mut cells: Vec<Vec<Placed>> = Vec::new();
        for row in rows {
            let mut placed = Vec::new();
            for (part, view) in row {
                let size = self.layout_items(std::slice::from_ref(&view)).first().map_or([0.0; 2], |i| [(i.hi[0] - i.lo[0]) / scale, (i.hi[1] - i.lo[1]) / scale]);
                // (its grid bubbles over it, its caption under it, its level names beside it)
                let room = match part {
                    SheetPart::Plan => [0.0, BUBBLES, BUBBLES, CAPTION],
                    SheetPart::LongSection | SheetPart::CrossSection => [0.0, BUBBLES, names, CAPTION],
                    SheetPart::Isometric => [0.0, 0.0, 0.0, CAPTION],
                    _ => [0.0; 4],
                };
                placed.push(Placed { part, view, size, room });
            }
            cells.push(placed);
        }
        cells.retain(|row| !row.is_empty());
        // the first column: the plan stands over the long section, the piece starting at one place
        let starts = |app: &App, cell: &Placed| {
            let from = if cell.part == SheetPart::Plan { start[0] } else { start[1] };
            app.document.view_marks(&cell.view).and_then(|(_, crop)| crop).map_or(0.0, |(low, _)| (from - low[0]) / scale)
        };
        let lined = |part: SheetPart| matches!(part, SheetPart::Plan | SheetPart::LongSection);
        let furthest = cells.iter().filter_map(|row| row.first()).filter(|c| lined(c.part)).map(|c| starts(self, c)).fold(0.0, f64::max);
        for k in 0..cells.len() {
            if lined(cells[k][0].part) {
                cells[k][0].room[0] = furthest - starts(self, &cells[k][0]);
            }
        }
        let wide = |c: &Placed| c.room[0] + c.size[0] + c.room[2];
        let high = |c: &Placed| c.room[1] + c.size[1] + c.room[3];
        let columns = cells.iter().map(Vec::len).max()?;
        let widths: Vec<f64> = (0..columns).map(|c| cells.iter().filter_map(|row| row.get(c)).map(wide).fold(0.0, f64::max)).collect();
        // a table with nothing under it does not make its row higher
        let runs_down = |r: usize, c: usize| cells[r][c].part.is_schedule() && cells[r + 1..].iter().all(|row| row.len() <= c);
        let heights: Vec<f64> = (0..cells.len()).map(|r| (0..cells[r].len()).filter(|c| cells.len() == 1 || !runs_down(r, *c)).map(|c| high(&cells[r][c])).fold(0.0, f64::max)).collect();
        let above = |r: usize| heights[..r].iter().sum::<f64>() + r as f64 * GAP / 2.0;
        let lowest = (0..cells.len()).flat_map(|r| (0..cells[r].len()).map(move |c| (r, c))).map(|(r, c)| above(r) + high(&cells[r][c])).fold(0.0, f64::max);
        let total = [widths.iter().sum::<f64>() + (columns - 1) as f64 * GAP, lowest];
        for (_, paper) in crate::document::PAPERS.iter().skip(1) {
            self.document.set_paper(&sheet, *paper);
            let (lo, hi) = self.placement_area(*paper);
            if total[0] <= hi[0] - lo[0] && total[1] <= hi[1] - lo[1] {
                break;
            }
        }
        let paper = self.document.sheet(&sheet)?.paper;
        let (lo, hi) = self.placement_area(paper);
        let (left, top) = ((lo[0] + hi[0] - total[0]) / 2.0, (lo[1] + hi[1] + total[1]) / 2.0);
        for (r, row) in cells.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let from = left + widths[..c].iter().sum::<f64>() + c as f64 * GAP;
                // a view past the first column stands in the middle of its cell, a table at its corner
                let table = cell.part.is_schedule();
                let aside = if c == 0 || table { 0.0 } else { (widths[c] - wide(cell)) / 2.0 };
                let down = if table || lined(cell.part) || cell.part == SheetPart::CrossSection { 0.0 } else { ((heights[r] - high(cell)) / 2.0).max(0.0) };
                let centre = [from + aside + cell.room[0] + cell.size[0] / 2.0, top - above(r) - down - cell.room[1] - cell.size[1] / 2.0];
                let Some(i) = self.document.place_plan(&sheet, &cell.view) else { continue };
                self.document.set_scale(&sheet, i, scale);
                // a placed view stands on the middle of all it cuts: moved so that what it shows
                // lies where it should
                let Some(item) = self.layout_items(std::slice::from_ref(&cell.view)).into_iter().next() else { continue };
                let drawn = [(item.lo[0] + item.hi[0]) / 2.0, (item.lo[1] + item.hi[1]) / 2.0];
                let at = [centre[0] - drawn[0] / scale, centre[1] - drawn[1] / scale];
                self.document.put_placed(&sheet, i, at);
                if let Some((_, words)) = captions.iter().find(|(part, _)| *part == cell.part) {
                    // its caption under the bubbles at its foot
                    let foot = [centre[0] - cell.size[0] / 2.0, centre[1] - cell.size[1] / 2.0 - CAPTION];
                    self.present(&cell.view, "caption", serde_json::json!({"text": words, "offset": [foot[0] - at[0], foot[1] - at[1]]}));
                }
            }
        }
        Some(sheet)
    }
}
