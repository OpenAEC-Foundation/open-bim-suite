//! The drawing set of a building of framed systems, laid out as an office does: the elevations
//! with the marks of the elements, façade fragments and a section, the building in space with its
//! timber lists, the details, a floor plan of every storey, a sheet for every prefab unit and the
//! list of the drawings.
//!
//! The views are live views of the model; what is said on them (the marks, the seams, the places
//! of the details) and the workshop's drawings are made again with every change of it (see
//! [`crate::drawing::workshop`] and [`crate::drawing::workshop_views`]). Where the details are
//! taken follows from the systems: the foot of an outer wall, its floors, its eaves, the ridge,
//! a wall between, a corner, a unit joint, a wall between against it and the side of an opening.

use crate::app::App;
use crate::document::{DimensionStyle, PlanKind, SectionKind, ViewTitleType};
use crate::drawing::substructure::{self, Base, Kind};
use crate::drawing::workshop::{self, Framed};
use crate::drawing::workshop_views::{Lens, DETAIL_ROOM};
use bim_core::ElementId;
use bim_library::house::Field;
use bim_library::template::SheetPart;
use glam::{DVec2, DVec3};
use openaec_ui::Language;
use serde_json::{json, Value};

type Rect = ([f64; 2], [f64; 2]);

/// A view to lay on a sheet: what it shows, its scale, and the room round it on paper (left,
/// under, right, over; metres).
struct Item {
    view: String,
    crop: Rect,
    scale: f64,
    room: [f64; 4],
    /// Whether it has a title under it; a table and a workshop drawing say themselves what they are.
    title: bool,
}

impl Item {
    fn size(&self) -> [f64; 2] {
        let (lo, hi) = self.crop;
        [(hi[0] - lo[0]) / self.scale + self.room[0] + self.room[2], (hi[1] - lo[1]) / self.scale + self.room[1] + self.room[3]]
    }
}

/// The paper of the sheets of a set: A2, landscape (metres).
const A2: [f64; 2] = crate::document::PAPERS[2].1;
/// The scales the drawings of a prefab unit can have, the first it fits at.
const UNIT_SCALES: [f64; 3] = [workshop::SCALE, 25.0, 50.0];
/// The room between two views on a sheet (metres).
const GAP: f64 = 0.010;
/// How far the plans of a set cut above their level (metres): under the plates of a low wall that
/// carries the roof.
const CUT: f64 = 1.1;

/// Where boxes of `sizes` stand (their upper left corners) in rows in the area `lo` to `hi`, clear
/// of the title block, which starts at `block` and goes to the lower right; none when they do not fit.
fn rows(sizes: &[[f64; 2]], lo: [f64; 2], hi: [f64; 2], block: [f64; 2], gap: f64) -> Option<Vec<[f64; 2]>> {
    let mut at = Vec::new();
    let (mut x, mut y, mut high) = (lo[0], hi[1], 0.0_f64);
    for s in sizes {
        let blocked = |x: f64, y: f64| y - s[1] < block[1] && x + s[0] > block[0];
        if x > lo[0] && (x + s[0] > hi[0] || blocked(x, y)) {
            (x, y, high) = (lo[0], y - high - gap, 0.0);
        }
        if x + s[0] > hi[0] || y - s[1] < lo[1] || blocked(x, y) {
            return None;
        }
        at.push([x, y]);
        x += s[0] + gap;
        high = high.max(s[1]);
    }
    Some(at)
}

fn flat(v: DVec3) -> DVec2 {
    DVec2::new(v.x, v.y)
}

fn bounds(points: impl Iterator<Item = DVec2>) -> (DVec2, DVec2) {
    points.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

/// The frames of a building that its drawings are taken from.
struct Building {
    all: Vec<Framed>,
    /// Which stand in its outside.
    outer: Vec<usize>,
}

impl Building {
    fn of(all: Vec<Framed>) -> Option<Self> {
        let middle = |f: &Framed| { let (lo, hi) = f.parts.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p.lo), hi.max(p.hi))); f.place((lo + hi) / 2.0) };
        let outer = (0..all.len()).filter(|i| {
            let f = &all[*i];
            let out = f.axes[2];
            f.stands() && all.iter().filter(|o| o.stands()).all(|o| (middle(o) - middle(f)).dot(out) < 0.3)
        }).collect::<Vec<_>>();
        (!outer.is_empty()).then_some(Self { all, outer })
    }

    fn points(&self) -> impl Iterator<Item = DVec3> + '_ {
        self.all.iter().flat_map(|f| f.parts.iter().flat_map(|p| p.points.iter()).map(|q| f.place(*q)))
    }

    /// The outer wall the drawings start from: the longest of the lowest storey.
    fn front(&self) -> &Framed {
        let low = self.outer.iter().map(|i| self.all[*i].origin.z).fold(f64::INFINITY, f64::min);
        let long = |f: &Framed| f.units[f.units.len() - 1].1 - f.units[0].0;
        self.outer.iter().map(|i| &self.all[*i]).filter(|f| f.origin.z < low + 0.1).fold(None::<&Framed>, |best, f| if best.is_none_or(|b| long(f) > long(b) + 0.01) { Some(f) } else { best }).unwrap()
    }

    /// Where along outer wall `f` a section goes across the building through the bays of its
    /// frames: clear of the members that run in the plane, and of the openings.
    fn bay(&self, f: &Framed) -> f64 {
        let (from, to) = (f.units[0].0, f.units[f.units.len() - 1].1);
        let normal = f.axes[0];
        let steps = ((to - from) / 0.05) as usize;
        let clash = |x: f64| {
            let here = f.place(DVec3::X * x).dot(normal);
            let mut n = 0;
            for o in &self.all {
                // (not within a wall that runs along the section)
                if o.stands() && o.axes[2].dot(normal).abs() > 0.9 {
                    let (a, b) = o.parts.iter().filter(|p| p.member).flat_map(|p| [p.lo, p.hi]).map(|q| o.place(q).dot(normal)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
                    if here > a - 0.35 && here < b + 0.35 {
                        n += 1000;
                    }
                }
                let across = o.axes[0].dot(normal).abs() > 0.9;
                let weight = if o.stands() { 3 } else { 1 };
                for p in &o.parts {
                    let runs = o.axes[0] * p.along.x + o.axes[1] * p.along.y;
                    if !p.member || runs.dot(normal).abs() > 0.1 || !across {
                        continue;
                    }
                    let (a, b) = (o.place(p.lo).dot(normal), o.place(p.hi).dot(normal));
                    if here > a.min(b) - 0.01 && here < a.max(b) + 0.01 {
                        n += weight;
                    }
                }
                if across && o.stands() {
                    n += 10 * o.openings.iter().filter(|h| { let (a, b) = (o.place(DVec3::X * h.along).dot(normal), o.place(DVec3::X * (h.along + h.width)).dot(normal)); here > a.min(b) - 0.1 && here < a.max(b) + 0.1 }).count();
                }
            }
            n
        };
        (1..steps).map(|k| from + (to - from) * k as f64 / steps as f64).min_by_key(|x| clash(*x)).unwrap_or((from + to) / 2.0)
    }
}

/// A place in the building where a detail is taken.
enum Place {
    /// On the section across the building, about a point of it (along it, and the height).
    Section([f64; 2], [f64; 2]),
    /// On the floor plan, about a point of it.
    Plan([f64; 2], [f64; 2]),
}

impl App {
    /// Whether the project's sheets are laid out in the office's style.
    pub fn office_sheets(&self) -> bool {
        self.house.key.eq_ignore_ascii_case("3bm")
    }

    /// Gives a view the look of the set: which part of it it is, what it shows and what is on it.
    fn office_view(&mut self, view: &str, scale: f64, crop: Rect, asked: Value, grids: bool, sections: Value) {
        self.document.set_view_scale(view, scale);
        let origin = [(crop.0[0] + crop.1[0]) / 2.0, (crop.0[1] + crop.1[1]) / 2.0];
        self.document.set_view_presentation(view, json!({
            "workshop": asked, "origin": origin, "grids": grids, "section_marks": sections, "sheet_caption": false,
            "drawingStyle": { "hatched": false, "cut_mm": 0.3, "beyond_mm": 0.13 },
        }));
        self.document.set_crop(view, Some(crop));
    }

    /// Turns the bars in the concrete off in a view of the whole building.
    fn without_bars(&mut self, view: &str) {
        let bars = self.model.iter().flat_map(|m| &m.layers).filter(|l| crate::app::layers::holds_bars(&l.name)).map(|l| (l.name.clone(), false)).collect();
        self.document.set_view_layers(view, bars);
    }

    /// The sheets of the set with `items` on them in rows: as many on an A2 as fit, the others on
    /// the sheets after it, numbered on ("HSB-21", "HSB-21-2"). Only a view that is larger than an
    /// A2 by itself gets a larger paper.
    fn sheets_with(&mut self, number: &str, name: &str, items: &[Item]) -> Vec<String> {
        let mut sheets = Vec::new();
        let mut left = items;
        while !left.is_empty() {
            let n = sheets.len() + 1;
            let sheet = self.document.add_sheet(&if n > 1 { format!("{name} ({n})") } else { name.to_string() });
            self.document.set_title_value(&sheet, Field::Number, if n > 1 { format!("{number}-{n}") } else { number.to_string() });
            let sizes: Vec<[f64; 2]> = left.iter().map(Item::size).collect();
            let on = |app: &mut Self, paper: [f64; 2], count: usize| {
                app.document.set_paper(&sheet, paper);
                let ((lo, hi), block) = app.office_area(&sheet, paper);
                [GAP, GAP / 2.0].into_iter().find_map(|gap| rows(&sizes[..count], lo, hi, block, gap))
            };
            // (a long A1 before an A0, which would stay half empty)
            let papers = crate::document::PAPERS.map(|p| p.1);
            let at = (1..=left.len()).rev().find_map(|count| on(self, A2, count))
                .or_else(|| [papers[3], [1.189, 0.594], papers[4], [1.6, 0.841], [2.4, 0.841]].into_iter().find_map(|paper| on(self, paper, 1)))
                .unwrap_or_else(|| vec![[0.03, 0.4]]);
            let (here, after) = left.split_at(at.len());
            for (item, at) in here.iter().zip(at) {
                self.office_place(&sheet, item, at);
            }
            left = after;
            sheets.push(sheet);
        }
        sheets
    }

    /// The area of `sheet` that is free for drawings on `paper`, and where its title block starts.
    fn office_area(&self, sheet: &str, paper: [f64; 2]) -> (Rect, [f64; 2]) {
        let wide = self.placement_area(paper);
        let block = self.document.sheet(sheet).map(|s| crate::title_block::title_block(&self.document, s, &self.house).bounds).unwrap_or_default();
        (([wide.0[0].max(0.022), 0.022], [wide.1[0], wide.1[1]]), [block[0][0] - 0.004, block[1][1].max(wide.0[1]) + 0.004])
    }

    /// Puts a view on a sheet with the upper left corner of its room at `at`.
    fn office_place(&mut self, sheet: &str, item: &Item, at: [f64; 2]) {
        let Some(i) = self.document.place_plan(sheet, &item.view) else { return };
        let (lo, hi) = item.crop;
        let size = [(hi[0] - lo[0]) / item.scale, (hi[1] - lo[1]) / item.scale];
        self.document.set_scale(sheet, i, item.scale);
        self.document.put_placed(sheet, i, [at[0] + item.room[0] + size[0] / 2.0, at[1] - item.room[3] - size[1] / 2.0]);
        self.document.set_placed_title(sheet, i, Some(item.title));
        if item.title {
            self.document.set_placed_title_type(sheet, i, OFFICE_TITLE);
            self.document.move_placed_title(sheet, i, [0.0, 0.010 - item.room[1]]);
        }
    }

    /// The style of dimensions and of view titles the set is drawn in.
    fn office_types(&mut self, l: Language) -> usize {
        self.document.set_view_title_type(ViewTitleType { name: OFFICE_TITLE.into(), size: 0.0032, scale_size: 0.0032, line: 0.0, row: l.text(" , Schaal: 1 : ", " , Scale: 1 : ").into() });
        let round = "3BM ronde stip";
        self.document.dimension_styles().iter().position(|s| s.name == round).unwrap_or_else(|| {
            DimensionStyle::from_ifcx(&json!({ "name": round, "tick": "dot" })).map_or(0, |s| self.document.set_dimension_style(s))
        })
    }

    /// A chain of dimensions on a view, in the office's style.
    fn office_chain(&mut self, view: &str, style: usize, points: &[DVec2]) {
        let mut points: Vec<[f64; 2]> = points.iter().map(|p| p.to_array()).collect();
        points.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.002);
        if points.len() > 1 && self.document.add_dimension_chain(view, &points) {
            let last = self.document.view_marks(view).map_or(0, |(d, _)| d.len()) - 1;
            self.document.set_dimension_style_of(view, last, style);
        }
    }

    /// The sheet of part `kind` of the set, when the project has it.
    fn sheet_of_set(&self, kind: &str) -> Option<String> {
        self.sheets_of_set(kind).into_iter().next()
    }

    /// The sheets with views of `kind` of the set, in their order.
    fn sheets_of_set(&self, kind: &str) -> Vec<String> {
        let of = |view: &str| { let p = self.document.view_presentation(view); p["workshop"]["set"] == kind || p["schedule"]["set"] == kind };
        self.document.sheets().iter().filter(|s| s.views.iter().any(|v| of(&v.plan))).map(|s| s.path.clone()).collect()
    }

    /// A view that is a table of the project, of `kind` ("timber", "sheets").
    fn office_table(&mut self, kind: &str, name: &str) -> Option<Item> {
        let level = self.document.levels().first()?.path.clone();
        let view = self.document.add_plan_of(&level, PlanKind::Floor, name)?;
        self.document.set_view_name(&view, name);
        self.document.set_view_scale(&view, 1.0);
        self.document.set_view_presentation(&view, json!({ "schedule": { "of": kind, "set": kind }, "grids": false, "section_marks": false, "sheet_caption": false }));
        self.tag_plans();
        let crop = self.document.view_marks(&view)?.1?;
        self.office_origin(&view, crop);
        Some(Item { view, crop, scale: 1.0, room: [0.0; 4], title: false })
    }

    /// Has a view stand on its sheets by the middle of what it shows.
    fn office_origin(&mut self, view: &str, crop: Rect) {
        let mut presentation = self.document.view_presentation(view).clone();
        presentation["origin"] = json!([(crop.0[0] + crop.1[0]) / 2.0, (crop.0[1] + crop.1[1]) / 2.0]);
        self.document.set_view_presentation(view, presentation);
    }

    /// A view of part `part` of the substructure `base`, for sheet `set`.
    fn office_base(&mut self, base: &Base, part: &str, set: &str, l: Language) -> Option<Item> {
        let say = |nl: &'static str, en: &'static str| l.text(nl, en);
        let made = substructure::part(base, part, &say)?;
        let level = self.document.levels().first()?.path.clone();
        let view = self.document.add_plan_of(&level, PlanKind::Floor, "")?;
        self.document.set_view_name(&view, &format!("{set} {}", part.replace(':', " ")));
        let scale = substructure::scale_of(part);
        self.document.set_view_scale(&view, scale);
        self.document.set_view_presentation(&view, json!({ "schedule": { "of": "base", "part": part, "set": set }, "grids": false, "section_marks": false, "sheet_caption": false }));
        let crop = (made.lo, made.hi);
        self.document.set_crop(&view, Some(crop));
        self.office_origin(&view, crop);
        Some(Item { view, crop, scale, room: [0.0; 4], title: false })
    }

    /// A sheet of parts of the substructure, which say themselves what they are.
    fn base_sheets(&mut self, base: &Base, number: &str, name: &str, parts: &[String], l: Language) -> Vec<String> {
        let there = self.sheets_of_set(number);
        if !there.is_empty() {
            return there;
        }
        let items: Vec<Item> = parts.iter().filter_map(|p| self.office_base(base, p, number, l)).collect();
        self.sheets_with(number, name, &items)
    }

    /// Makes views and sheets in one go (`make` gives the sheets): one step to take back.
    pub fn as_drawing_set(&mut self, make: impl FnOnce(&mut Self) -> Vec<String>) -> Vec<String> {
        let before = self.document.page_paths();
        let sheets = make(self);
        let made: std::collections::HashSet<String> = self.document.page_paths().difference(&before).cloned().collect();
        if !made.is_empty() {
            let mut there = (*self.modeller.drawing_sets_there).clone();
            there.push(self.modeller.drawing_sets.len());
            self.modeller.drawing_sets.push((made, Default::default()));
            self.modeller.drawing_sets_there = there.into();
        }
        sheets
    }

    /// Has the drawing sets `wanted` in the document, and no others of those made here.
    pub(crate) fn restore_drawing_sets(&mut self, wanted: &std::sync::Arc<Vec<usize>>) {
        let there = std::mem::replace(&mut self.modeller.drawing_sets_there, wanted.clone());
        for k in there.iter().filter(|k| !wanted.contains(k)) {
            let Some((paths, _)) = self.modeller.drawing_sets.get(*k).cloned() else { continue };
            let sheets: Vec<String> = self.open_doc_sheets.iter().filter(|s| paths.contains(*s)).cloned().collect();
            sheets.iter().for_each(|s| self.close_doc_sheet(s));
            let views: Vec<String> = self.open_plans.iter().map(|o| o.path.clone()).filter(|p| paths.contains(p)).collect();
            views.iter().for_each(|v| self.close_plan(v));
            self.modeller.drawing_sets[*k].1 = self.document.take_pages(&paths);
        }
        for k in wanted.iter().filter(|k| !there.contains(k)) {
            if let Some((_, pages)) = self.modeller.drawing_sets.get_mut(*k) {
                self.document.put_pages(&std::mem::take(pages));
            }
        }
    }

    /// The whole set of drawings of the project's framed building, on sheets: those there were
    /// stay as they are. Gives the sheets, the list of drawings first. One step to take back.
    pub fn framed_set(&mut self, l: Language) -> Vec<String> {
        self.as_drawing_set(|app| app.make_framed_set(l))
    }

    fn make_framed_set(&mut self, l: Language) -> Vec<String> {
        let Some(b) = Building::of(Framed::all(&self.modeller.model)) else { return Vec::new() };
        let style = self.office_types(l);
        let mut sheets = Vec::new();
        let base = Base::of(&self.modeller.model);
        // the front page and the list of the drawings stand first; they are filled once those
        // are there
        let front_page = self.sheet_of_set("cover").unwrap_or_else(|| {
            let sheet = self.document.add_sheet(l.text("Voorblad", "Front page"));
            self.document.set_title_value(&sheet, Field::Number, "00".into());
            self.document.set_paper(&sheet, A2);
            sheet
        });
        sheets.push(front_page.clone());
        let list = self.sheet_of_set("sheets").unwrap_or_else(|| {
            let sheet = self.document.add_sheet(l.text("Tekeninglijst", "List of drawings"));
            self.document.set_title_value(&sheet, Field::Number, "01".into());
            self.document.set_paper(&sheet, A2);
            sheet
        });
        sheets.push(list.clone());
        let front = b.front();
        let (all_lo, all_hi) = b.points().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let round = [all_lo, DVec3::new(all_hi.x, all_lo.y, 0.0), all_hi, DVec3::new(all_lo.x, all_hi.y, 0.0)].map(flat);
        let out = flat(front.axes[2]);
        let word = |nl: &'static str, en: &'static str| l.text(nl, en);
        // how far the substructure reaches under the walls (its blinding with it), and round them
        let ground: Vec<DVec3> = base.iter().flat_map(|b| b.casts.iter()).flat_map(|c| c.solids.iter()).flat_map(|s| s.0.iter().copied()).collect();
        let foot = ground.iter().map(|q| q.z).fold(all_lo.z - 0.35, f64::min) - 0.15;
        
        // the section across the building through a bay, seen with the front wall to its left
        let across = |f: &Framed, x: f64| {
            let (at, out) = (flat(f.place(DVec3::X * x)), flat(f.axes[2]));
            let reach = round.iter().map(|p| (*p - at).dot(out)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            (at + out * (reach.1 + 1.0), at + out * (reach.0 - 1.0))
        };
        let bay = b.bay(front);
        let (from, to) = across(front, bay);

        // the substructure
        if let Some(base) = &base {
            sheets.extend(self.base_set(base, &b, (from, to), l));
        }

        // the elevations
        if self.sheet_of_set("elevations").is_none() {
            let names = [word("Voorgevel", "Front"), word("Rechtergevel", "Right side"), word("Achtergevel", "Back"), word("Linkergevel", "Left side")];
            let mut items = Vec::new();
            for (k, name) in names.into_iter().enumerate() {
                // the front's exterior, then round the building to the right
                let side = DVec2::from_angle(std::f64::consts::FRAC_PI_2 * k as f64).rotate(out);
                let along = side.perp();
                let (lo, hi) = bounds(round.iter().map(|p| DVec2::new(p.dot(along), p.dot(side))));
                let a = along * lo.x + side * (hi.y + 1.0);
                let z = along * hi.x + side * (hi.y + 1.0);
                let Some(view) = self.document.add_section_of(SectionKind::Elevation, name, a.to_array(), z.to_array(), hi.y - lo.y + 2.0) else { continue };
                let crop = ([-0.5, foot], [hi.x - lo.x + 0.5, all_hi.z + 0.5]);
                self.office_view(&view, 50.0, crop, json!({ "set": "elevations" }), true, json!(false));
                let lens = Lens::section(self.document.section(&view).unwrap());
                // under it the elements of the lowest walls; to its left the heights
                let facing: Vec<&Framed> = b.outer.iter().map(|i| &b.all[*i]).filter(|f| f.axes[2].dot(lens.axes[2]) < -0.99).collect();
                let low = facing.iter().map(|f| f.origin.z).fold(f64::INFINITY, f64::min);
                let mut seams: Vec<f64> = facing.iter().filter(|f| f.origin.z < low + 0.1).flat_map(|f| f.units.iter().flat_map(|u| [u.0, u.1]).map(|x| lens.see(f.place(DVec3::X * x)).x)).collect();
                seams.sort_by(|a, b| b.total_cmp(a));
                let foot = crop.0[1];
                self.office_chain(&view, style, &seams.iter().map(|x| DVec2::new(*x, foot)).collect::<Vec<_>>());
                if let (Some(a), Some(z)) = (seams.first(), seams.last()) {
                    self.office_chain(&view, style, &[DVec2::new(*a, foot - 0.4), DVec2::new(*z, foot - 0.4)]);
                }
                let mut heights: Vec<f64> = facing.iter().flat_map(|f| [f.origin.z, f.place(DVec3::Y * f.height).z]).chain([all_hi.z]).collect();
                heights.sort_by(f64::total_cmp);
                self.office_chain(&view, style, &heights.iter().map(|z| DVec2::new(crop.0[0], *z)).collect::<Vec<_>>());
                items.push(Item { view, crop, scale: 50.0, room: [0.014, 0.030, 0.034, 0.012], title: true });
            }
            sheets.extend(self.sheets_with("HSB-21", word("Gevelaanzichten", "Elevations"), &items));
        } else {
            sheets.extend(self.sheets_of_set("elevations"));
        }

        // the fragments of the façades and the section
        let mut section = self.document.sections().iter().find(|s| s.presentation["workshop"]["main"] == true).map(|s| s.path.clone());
        if self.sheet_of_set("fragments").is_none() {
            let mut items = Vec::new();
            let side = b.outer.iter().map(|i| &b.all[*i]).find(|f| f.origin.z < front.origin.z + 0.1 && f.axes[0].dot(front.axes[0]).abs() < 0.1);
            for (k, f) in [Some(front), side].into_iter().flatten().enumerate() {
                let (from, to) = if k == 0 { (from, to) } else { across(f, b.bay(f)) };
                let name = format!("{} {}", word("Gevelfragment", "Façade fragment"), k + 1);
                let Some(view) = self.document.add_section_of(SectionKind::Section, &name, from.to_array(), to.to_array(), 0.7) else { continue };
                let lens = Lens::section(self.document.section(&view).unwrap());
                let x = lens.see(f.origin).x;
                // the storeys that stand over it, and how high the roof is there
                let over: Vec<&Framed> = b.outer.iter().map(|i| &b.all[*i]).filter(|o| o.axes[2].dot(f.axes[2]) > 0.99 && (lens.see(o.origin).x - x).abs() < 0.3).collect();
                let mut heights: Vec<f64> = Vec::new();
                for o in &over {
                    for p in o.parts.iter().filter(|p| p.member).flat_map(|p| p.slice(&|q| lens.see(o.place(q)))).flatten() {
                        heights.push(p[1]);
                    }
                }
                heights.sort_by(f64::total_cmp);
                heights.dedup_by(|a, b| (*a - *b).abs() < 5e-4);
                let Some(top) = heights.last().copied() else { continue };
                let crop = ([x - 0.75, heights[0] - 0.4], [x + 0.75, top + 0.75]);
                self.office_view(&view, 20.0, crop, json!({ "set": "fragments" }), false, json!(false));
                // (the plates and rails close to one another; the storeys beside them)
                self.office_chain(&view, style, &heights.iter().map(|y| DVec2::new(crop.0[0], *y)).collect::<Vec<_>>());
                let mut storeys: Vec<f64> = over.iter().map(|o| o.origin.z).chain([top]).collect();
                storeys.sort_by(f64::total_cmp);
                self.office_chain(&view, style, &storeys.iter().map(|y| DVec2::new(crop.0[0] - 0.15, *y)).collect::<Vec<_>>());
                items.push(Item { view, crop, scale: 20.0, room: [0.026, 0.018, 0.012, 0.004], title: true });
            }
            let name = word("Doorsnede A-A", "Section A-A");
            if let Some(view) = self.document.add_section_of(SectionKind::Section, name, from.to_array(), to.to_array(), 4.0) {
                let crop = ([0.4, foot], [(to - from).length() - 0.4, all_hi.z + 0.5]);
                self.office_view(&view, 50.0, crop, json!({ "set": "fragments", "main": true }), true, json!(false));
                items.push(Item { view: view.clone(), crop, scale: 50.0, room: [0.014, 0.018, 0.034, 0.012], title: true });
                section = Some(view);
            }
            sheets.extend(self.sheets_with("HSB-22", word("Gevelfragmenten en doorsnede", "Façade fragments and section"), &items));
        } else {
            sheets.extend(self.sheets_of_set("fragments"));
        }

        // the building in space, from its front and from its back, with its timber
        if self.sheet_of_set("space").is_none() {
            let mut items = Vec::new();
            for (name, turn) in [(word("3D vanaf de voorzijde", "3D from the front"), 0.6), (word("3D vanaf de achterzijde", "3D from the back"), 0.6 + std::f64::consts::PI)] {
                let look = -DVec2::from_angle(turn).rotate(out);
                let along = -look.perp();
                let middle = (flat(all_lo) + flat(all_hi)) / 2.0;
                let Some(view) = self.document.add_section_of(SectionKind::Isometric, name, (middle - along * 5.0 - look * 20.0).to_array(), (middle + along * 5.0 - look * 20.0).to_array(), 60.0) else { continue };
                let lens = Lens::section(self.document.section(&view).unwrap());
                let (lo, hi) = bounds(b.points().chain(ground.iter().copied()).map(|p| flat(lens.see(p))));
                let crop = ([lo.x - 0.3, lo.y - 0.4], [hi.x + 0.3, hi.y + 0.4]);
                self.office_view(&view, 50.0, crop, json!({ "set": "space" }), false, json!(false));
                self.without_bars(&view);
                items.push(Item { view, crop, scale: 50.0, room: [0.0, 0.014, 0.0, 0.0], title: true });
            }
            let mut table = self.office_table("timber", word("Houtstaat", "Timber list"));
            sheets.extend(self.sheets_with("HSB-23", word("3D-blok en hoeveelheden", "3D block and quantities"), &table.take().into_iter().chain(items).collect::<Vec<_>>()));
        } else {
            sheets.extend(self.sheets_of_set("space"));
        }

        // the floor plans, made before the details are taken from the first of them
        let levels: Vec<(String, String, f64)> = self.document.levels().iter().filter(|v| b.all.iter().any(|f| f.stands() && f.origin.z < v.elevation + CUT && f.origin.z + f.height > v.elevation + CUT)).map(|v| (v.path.clone(), v.name.clone(), v.elevation)).collect();
        let mut plans: Vec<(String, Item)> = Vec::new();
        for (level, name, elevation) in &levels {
            let kind = format!("plan {level}");
            if self.sheet_of_set(&kind).is_some() {
                continue;
            }
            let Some(view) = self.document.add_plan_of(level, PlanKind::Floor, "") else { continue };
            let name = format!("{} {}", word("Plattegrond", "Floor plan"), name.to_lowercase());
            self.document.set_view_name(&view, &name);
            self.document.set_cut(&view, CUT);
            let crop = ([all_lo.x - 2.0, all_lo.y - 2.0], [all_hi.x + 2.0, all_hi.y + 2.0]);
            let marks = section.as_ref().map_or(json!(false), |s| json!([s]));
            self.office_view(&view, 50.0, crop, json!({ "set": kind }), true, marks);
            // round it the elements of every outer wall, and the whole
            for f in b.outer.iter().map(|i| &b.all[*i]).filter(|f| f.origin.z < elevation + CUT && f.origin.z + f.height > elevation + CUT) {
                let out = flat(f.axes[2]);
                let face = round.iter().map(|p| p.dot(out)).fold(f64::NEG_INFINITY, f64::max);
                let at = |x: f64, row: f64| { let p = flat(f.place(DVec3::X * x)); p + out * (face - p.dot(out) + row) };
                // (the line stands to the left of the way the points go: outside)
                let mut stations: Vec<f64> = f.units.iter().flat_map(|u| [u.0, u.1]).collect();
                stations.reverse();
                let open: Vec<f64> = f.openings.iter().filter(|o| f.origin.z + o.sill < elevation + CUT && f.origin.z + o.sill + o.height > elevation + CUT).flat_map(|o| [o.along, o.along + o.width]).collect();
                let (first, last) = (stations[0], stations[stations.len() - 1]);
                if !open.is_empty() {
                    let mut holes: Vec<f64> = open.into_iter().chain([first, last]).collect();
                    holes.sort_by(|a, b| b.total_cmp(a));
                    self.office_chain(&view, style, &holes.iter().map(|x| at(*x, 0.35)).collect::<Vec<_>>());
                }
                self.office_chain(&view, style, &stations.iter().map(|x| at(*x, 0.75)).collect::<Vec<_>>());
                self.office_chain(&view, style, &[at(first, 1.15), at(last, 1.15)]);
            }
            plans.push((name, Item { view, crop, scale: 50.0, room: [0.016, 0.026, 0.016, 0.016], title: true }));
        }

        // the details
        if self.sheet_of_set("details").is_none() {
            let ground = levels.first().map(|l| (l.0.clone(), l.2 + CUT));
            let mut items = Vec::new();
            for (code, name, place) in details(&b, front, (from, to), ground.as_ref().map_or(0.0, |g| g.1), l) {
                let title = format!("{code}  {name}");
                let (view, crop) = match place {
                    Place::Section(at, half) => {
                        let Some(view) = self.document.add_section_of(SectionKind::Section, &title, from.to_array(), to.to_array(), 0.35) else { continue };
                        (view, ([at[0] - half[0], at[1] - half[1]], [at[0] + half[0], at[1] + half[1]]))
                    }
                    Place::Plan(at, half) => {
                        let Some(view) = ground.as_ref().and_then(|g| self.document.add_plan_of(&g.0, PlanKind::Floor, "")) else { continue };
                        self.document.set_view_name(&view, &title);
                        self.document.set_cut(&view, CUT);
                        (view, ([at[0] - half[0], at[1] - half[1]], [at[0] + half[0], at[1] + half[1]]))
                    }
                };
                let room = DETAIL_ROOM.map(|r| r * 5.0);
                self.office_view(&view, 5.0, crop, json!({ "set": "details", "code": code, "room": room }), false, json!(false));
                items.push(Item { view, crop, scale: 5.0, room: [DETAIL_ROOM[0], DETAIL_ROOM[1] + 0.012, DETAIL_ROOM[2], DETAIL_ROOM[3]], title: true });
            }
            if !items.is_empty() {
                sheets.extend(self.sheets_with("HSB-24", word("Montagedetails", "Assembly details"), &items));
            }
        } else {
            sheets.extend(self.sheets_of_set("details"));
        }
        for (k, (level, ..)) in levels.iter().enumerate() {
            match self.sheet_of_set(&format!("plan {level}")) {
                Some(there) => sheets.push(there),
                None if !plans.is_empty() => {
                    let (name, item) = plans.remove(0);
                    sheets.extend(self.sheets_with(&format!("HSB-{}", 25 + k), &name, &[item]));
                }
                None => {}
            }
        }
        if let Some(there) = self.sheet_of_set("totals") {
            sheets.push(there);
        } else if let Some(item) = self.office_table("totals", word("Hoeveelhedenstaat", "Quantities")) {
            sheets.extend(self.sheets_with("HV-01", word("Hoeveelhedenstaat", "Quantities"), &[item]));
        }
        sheets.extend(self.office_element_sheets(&[], l));
        self.document.set_paper(&list, A2);
        if self.document.sheet(&list).is_some_and(|s| s.views.is_empty()) {
            if let Some(item) = self.office_table("sheets", word("Tekeninglijst", "List of drawings")) {
                let ((lo, hi), _) = self.office_area(&list, A2);
                self.office_place(&list, &item, [lo[0], hi[1]]);
            }
        }
        // the front page: what the book holds, and the building to its right
        if self.document.sheet(&front_page).is_some_and(|s| s.views.is_empty()) {
            if let Some(item) = self.office_table("cover", word("Voorblad", "Front page")) {
                let ((lo, hi), block) = self.office_area(&front_page, A2);
                let from = lo[0] + item.size()[0] + GAP;
                self.office_place(&front_page, &item, [lo[0], hi[1] - 0.008]);
                let look = -DVec2::from_angle(0.6).rotate(out);
                let along = -look.perp();
                let middle = (flat(all_lo) + flat(all_hi)) / 2.0;
                if let Some(view) = self.document.add_section_of(SectionKind::Isometric, word("3D voorblad", "3D front page"), (middle - along * 5.0 - look * 20.0).to_array(), (middle + along * 5.0 - look * 20.0).to_array(), 60.0) {
                    let lens = Lens::section(self.document.section(&view).unwrap());
                    let (a, z) = bounds(b.points().chain(ground.iter().copied()).map(|p| flat(lens.see(p))));
                    let crop = ([a.x - 0.1, a.y - 0.1], [z.x + 0.1, z.y + 0.1]);
                    // as large as there is room for over the title block
                    let fits = |scale: &f64| (crop.1[0] - crop.0[0]) / scale <= hi[0] - from && (crop.1[1] - crop.0[1]) / scale <= hi[1] - 0.008 - block[1];
                    let scale = [50.0, 75.0, 100.0, 200.0].into_iter().find(fits).unwrap_or(500.0);
                    let item = Item { view: view.clone(), crop, scale, room: [0.0; 4], title: false };
                    self.document.set_view_scale(&view, scale);
                    self.without_bars(&view);
                    self.document.set_view_presentation(&view, json!({ "workshop": { "set": "cover", "bare": true }, "grids": false, "section_marks": false, "sheet_caption": false, "drawingStyle": { "hatched": false, "cut_mm": 0.3, "beyond_mm": 0.13 } }));
                    self.document.set_crop(&view, Some(item.crop));
                    self.office_origin(&view, item.crop);
                    let wide = item.size()[0];
                    self.office_place(&front_page, &item, [(from + hi[0] - wide) / 2.0, hi[1] - 0.008]);
                }
            }
        }
        self.tag_plans();
        sheets
    }

    /// The sheets of the substructure: its beams, the floor, their bars, details of both, all of
    /// it in space and its schedules. `line` is the section across the building.
    fn base_set(&mut self, base: &Base, b: &Building, line: (DVec2, DVec2), l: Language) -> Vec<String> {
        let word = |nl: &'static str, en: &'static str| l.text(nl, en);
        let names = |parts: &[&str]| parts.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        let each: Vec<String> = base.beams().iter().flat_map(|(c, _)| [format!("beam:{}", c.name), format!("cut:{}", c.name)]).collect();
        let mut sheets = [
            self.base_sheets(base, "OB-11", word("Fundering", "Foundation"), &names(&["beams", "notes"]), l),
            self.base_sheets(base, "OB-12", word("Begane-grondvloer", "Ground floor"), &names(&["floor"]), l),
            self.base_sheets(base, "OB-13", word("Wapening funderingsbalken", "Reinforcement of the ground beams"), &each, l),
            self.base_sheets(base, "OB-14", word("Wapening begane-grondvloer", "Reinforcement of the ground floor"), &names(&["nets-bottom", "nets-top"]), l),
        ].concat();
        // the beams a section cuts across, each with the floor and what stands on it
        let there = self.sheets_of_set("base details");
        if !there.is_empty() {
            sheets.extend(there);
        } else {
            let mut items = Vec::new();
            let front = b.front();
            let side = b.outer.iter().map(|i| &b.all[*i]).find(|f| f.origin.z < front.origin.z + 0.1 && f.axes[0].dot(front.axes[0]).abs() < 0.1);
            let beside = side.map(|f| {
                let (at, out) = (flat(f.place(DVec3::X * b.bay(f))), flat(f.axes[2]));
                (at + out * 1.0, at - out * 3.0)
            });
            for (from, to) in [Some(line), beside].into_iter().flatten() {
                let (way, long) = ((to - from).normalize(), from.distance(to));
                let mut found: Vec<(f64, f64, f64)> = Vec::new();
                for c in &base.casts {
                    let Kind::Beam { start, end, height, .. } = &c.kind else { continue };
                    let (p, q) = (flat(*start) - from, flat(*end) - from);
                    let (u, v) = (p.dot(way.perp()), q.dot(way.perp()));
                    if u * v < 0.0 {
                        let s = p.dot(way) + (q - p).dot(way) * u / (u - v);
                        if s > 0.0 && s < long {
                            found.push((s, start.z - height / 2.0, start.z + height / 2.0));
                        }
                    }
                }
                found.sort_by(|a, b| a.0.total_cmp(&b.0));
                // the outer one seen first and one within
                for (s, low, high) in found.into_iter().take(if from == line.0 { 2 } else { 1 }) {
                    let code = format!("F{:02}", items.len() + 1);
                    let what = match items.len() {
                        0 => word("Funderingsbalk onder de voorgevel", "Ground beam under the front"),
                        1 => word("Funderingsbalk onder de binnenwand", "Ground beam under the wall between"),
                        _ => word("Funderingsbalk onder de zijgevel", "Ground beam under the side"),
                    };
                    let Some(view) = self.document.add_section_of(SectionKind::Section, &format!("{code}  {what}"), from.to_array(), to.to_array(), 0.35) else { continue };
                    let crop = ([s - 0.55, low - 0.13], [s + 0.6, high + 0.25 + 0.35]);
                    self.office_view(&view, 10.0, crop, json!({ "set": "base details", "code": code, "room": DETAIL_ROOM.map(|r| r * 10.0) }), false, json!(false));
                    items.push(Item { view, crop, scale: 10.0, room: [DETAIL_ROOM[0], DETAIL_ROOM[1] + 0.012, DETAIL_ROOM[2], DETAIL_ROOM[3]], title: true });
                }
            }
            if !items.is_empty() {
                sheets.extend(self.sheets_with("OB-15", word("Details onderbouw", "Substructure details"), &items));
            }
        }
        sheets.extend(self.base_sheets(base, "OB-16", word("Onderbouw in 3D", "Substructure in 3D"), &names(&["blocks", "space"]), l));
        sheets.extend(self.base_sheets(base, "OB-17", word("Buigstaat en betonstaat", "Bar schedule and concrete"), &names(&["bars", "concrete"]), l));
        sheets
    }

    /// The sheets of the prefab units of `only` (of all when none are named), laid out by the
    /// project's template for them ([`bim_library::template::UNIT_SHEET`]), on A2. A unit too long
    /// for the template at 1 : 20 is drawn at 1 : 25, or its lists stand on a second sheet. One
    /// that has its sheets keeps them.
    pub fn office_element_sheets(&mut self, only: &[ElementId], l: Language) -> Vec<String> {
        let all = Framed::all(&self.modeller.model);
        let say = |nl: &'static str, en: &'static str| l.text(nl, en);
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        // what stands on the sheet, by the project's template for it
        let layout = self.library.template_known(bim_library::template::UNIT_SHEET).and_then(|t| t.sheet.clone()).unwrap_or_default();
        let cells: Vec<(usize, usize, &'static str)> = layout.rows.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().filter_map(move |(c, part)| Some((r, c, unit_part(*part)?)))).collect();
        let about = workshop::About { address: layout.address.clone(), ..Default::default() };
        let mut sheets = Vec::new();
        for f in all.iter().filter(|f| only.is_empty() || only.contains(&f.id)) {
            let Some(level) = f.level.clone().or_else(|| self.document.levels().first().map(|v| v.path.clone())) else { continue };
            for k in 0..f.units.len() {
                let there: Vec<String> = self.document.sheets().iter().filter(|s| s.views.iter().any(|v| {
                    let of = &self.document.view_presentation(&v.plan)["schedule"];
                    of["of"] == "element" && of["element"] == f.id.0 && of["unit"] == k + 1
                })).map(|s| s.path.clone()).collect();
                if !there.is_empty() {
                    sheets.extend(there);
                    continue;
                }
                let named = |key: &str| self.library.material(key).map_or_else(|| key.to_string(), |m| m.name(lang).to_string());
                if cells.is_empty() {
                    continue;
                }
                let mark = f.mark(k);
                let title = format!("{} {mark}", say("Element", "Element"));
                let sheet = self.document.add_sheet(&title);
                self.document.set_title_value(&sheet, Field::Number, mark.clone());
                self.document.set_paper(&sheet, A2);
                let (area, block) = self.office_area(&sheet, A2);
                // what each part takes in at a scale, in the model and on paper from its own origin
                let made = |unit: f64| -> Vec<(usize, usize, &'static str, f64, Rect)> {
                    cells.iter().filter_map(|&(row, column, part)| {
                        let scale = match part { "side" | "front" | "level" => unit, "space" => workshop::SPACE_SCALE, _ => 1.0 };
                        workshop::part(f, &all, k, part, scale, &about, &say, &named).map(|m| (row, column, part, scale, (m.lo, m.hi)))
                    }).collect()
                };
                let paper = |parts: &[(usize, usize, &'static str, f64, Rect)], on: &dyn Fn(&str) -> bool| -> Vec<(usize, usize, &'static str, Rect)> {
                    parts.iter().filter(|m| on(m.2)).map(|&(row, column, part, scale, (lo, hi))| (row, column, part, (lo.map(|v| v / scale), hi.map(|v| v / scale)))).collect()
                };
                // all of it on one sheet as the template says; else the lists on a second one, the
                // level section with them where it finds no room under the front
                let whole = |unit: f64| {
                    let parts = made(unit);
                    let (spots, clear) = unit_spots(&paper(&parts, &|_| true), area, block);
                    clear.then_some((parts, vec![spots]))
                };
                let apart = |unit: f64| {
                    let parts = made(unit);
                    [&["side", "front", "level", "code"][..], &["side", "front", "code"]].into_iter().find_map(|first| {
                        let (spots, clear) = unit_spots(&paper(&parts, &|p| first.contains(&p)), area, block);
                        let rest = paper(&parts, &|p| p == "code" || !first.contains(&p));
                        let sizes: Vec<[f64; 2]> = rest.iter().map(|(.., (a, b))| [b[0] - a[0], b[1] - a[1]]).collect();
                        let at = rows(&sizes, area.0, area.1, block, GAP)?;
                        clear.then(|| (parts.clone(), vec![spots, rest.iter().map(|r| r.2).zip(at).collect()]))
                    })
                };
                let [large, middle, small] = UNIT_SCALES;
                let found = whole(large).or_else(|| whole(middle)).or_else(|| apart(large)).or_else(|| apart(middle)).or_else(|| whole(small)).or_else(|| apart(small));
                // (a unit larger than that stands on its sheet as the template says)
                let (parts, places) = found.unwrap_or_else(|| {
                    let parts = made(small);
                    let spots = unit_spots(&paper(&parts, &|_| true), area, block).0;
                    (parts, vec![spots])
                });
                for (n, spots) in places.into_iter().filter(|p| !p.is_empty()).enumerate() {
                    let sheet = if n == 0 { sheet.clone() } else {
                        let next = self.document.add_sheet(&format!("{title} ({})", n + 1));
                        self.document.set_title_value(&next, Field::Number, format!("{mark} ({})", n + 1));
                        self.document.set_paper(&next, A2);
                        next
                    };
                    for (part, at) in spots {
                        let Some(&(.., scale, crop)) = parts.iter().find(|m| m.2 == part) else { continue };
                        let Some(view) = self.document.add_plan_of(&level, PlanKind::Floor, "") else { continue };
                        self.document.set_view_name(&view, &format!("{mark} {part}"));
                        self.document.set_view_scale(&view, scale);
                        let origin = [(crop.0[0] + crop.1[0]) / 2.0, (crop.0[1] + crop.1[1]) / 2.0];
                        self.document.set_view_presentation(&view, json!({ "schedule": { "of": "element", "element": f.id.0, "unit": k + 1, "part": part }, "origin": origin, "grids": false, "section_marks": false, "sheet_caption": false }));
                        self.document.set_crop(&view, Some(crop));
                        self.office_place(&sheet, &Item { view, crop, scale, room: [0.0; 4], title: false }, at);
                    }
                    sheets.push(sheet);
                }
            }
        }
        self.tag_plans();
        sheets
    }

    /// The button for the whole set: makes it and shows its first sheet.
    pub fn framed_set_shown(&mut self, l: Language) {
        use crate::app::Status;
        let sheets = self.framed_set(l);
        match sheets.get(1) {
            Some(first) => {
                let first = first.clone();
                self.open_doc_sheet(&first);
                self.status = Status::Loaded(format!("{} {}", sheets.len(), l.text("bladen in de tekeningset", "sheets in the drawing set")));
            }
            None => self.status = Status::Error(l.text("Er zijn geen wanden van stijlen en regels om te tekenen.", "There are no framed walls to draw.").to_string()),
        }
    }
}

/// The drawing of a unit (of [`workshop::PARTS`]) that part `part` of a template's sheet is.
fn unit_part(part: SheetPart) -> Option<&'static str> {
    Some(match part {
        SheetPart::Upright => "side",
        SheetPart::Front => "front",
        SheetPart::Level => "level",
        SheetPart::Isometric => "space",
        SheetPart::MaterialList => "timber",
        SheetPart::Quantities => "quantities",
        SheetPart::UnitList => "units",
        SheetPart::Notes => "general",
        SheetPart::Code => "code",
        _ => return None,
    })
}

/// Where the parts `boxes` of a unit's sheet (their row, their column, what they are and what they
/// take in on paper) stand in `area` (their upper left corners), and whether they are all in it and
/// clear of each other and of the title block, whose upper left corner is `block`.
///
/// The parts of a column stand under each other. The columns up to the last with a drawing at the
/// scale of the unit stand to the left, the lists to the right. The front and the section beside
/// it stand at one height, the level section straight under the front.
fn unit_spots<'a>(boxes: &[(usize, usize, &'a str, Rect)], area: Rect, block: [f64; 2]) -> (Vec<(&'a str, [f64; 2])>, bool) {
    let (lo, hi) = area;
    let drawn = |part: &str| matches!(part, "side" | "front" | "level");
    let split = boxes.iter().filter(|b| drawn(b.2)).map(|b| b.1 + 1).max().unwrap_or(0);
    let columns = boxes.iter().map(|b| b.1 + 1).max().unwrap_or(0);
    // how far a column reaches to either side of the origin of its drawings
    let reach = |column: usize| boxes.iter().filter(|b| b.1 == column).fold((f64::INFINITY, f64::NEG_INFINITY), |(from, to), (_, _, part, (a, b))| {
        if drawn(part) { (from.min(a[0]), to.max(b[0])) } else { (from.min(0.0), to.max(b[0] - a[0])) }
    });
    let mut left = vec![0.0; columns];
    let mut x = lo[0];
    for column in (0..split).filter(|c| boxes.iter().any(|b| b.1 == *c)) {
        let (from, to) = reach(column);
        left[column] = x - from;
        x += to - from + 0.012;
    }
    let drawings_end = x - 0.004;
    x = hi[0];
    for column in (split..columns).rev().filter(|c| boxes.iter().any(|b| b.1 == *c)) {
        let (from, to) = reach(column);
        x -= to - from;
        left[column] = x;
        x -= 0.010;
    }
    let mut foot = vec![hi[1]; columns];
    let mut clear = split == 0 || split == columns || drawings_end <= x + 0.010 + 1e-9;
    let mut spots = Vec::new();
    let mut order: Vec<_> = boxes.iter().collect();
    order.sort_by_key(|b| b.0);
    for (row, column, part, (a, b)) in order {
        // the front and its section: as high as the highest of the two
        let level = |p: &str| matches!(p, "side" | "front");
        let lower = if level(part) { boxes.iter().filter(|o| o.0 == *row && level(o.2)).map(|o| o.3 .1[1]).fold(b[1], f64::max) - b[1] } else { 0.0 };
        let at = [left[*column] + if drawn(part) { a[0] } else { 0.0 }, foot[*column] - lower];
        let (right, under) = (at[0] + b[0] - a[0], at[1] - (b[1] - a[1]));
        clear &= under >= lo[1] - 1e-6 && right <= hi[0] + 1e-6 && (under >= block[1] || right <= block[0]);
        foot[*column] = under - 0.008;
        spots.push((*part, at));
    }
    (spots, clear)
}

/// The name of the type of the titles of the set's views.
const OFFICE_TITLE: &str = "3BM";

/// Where the details of building `b` are taken: on the section `line` across its front wall, and on
/// the floor plan cut at height `cut`.
fn details(b: &Building, front: &Framed, line: (DVec2, DVec2), cut: f64, l: Language) -> Vec<(String, &'static str, Place)> {
    let mut out = Vec::new();
    let along = (line.1 - line.0).normalize();
    let normal = along.perp().extend(0.0);
    let lens = Lens { origin: line.0.extend(0.0), axes: [along.extend(0.0), DVec3::Z, normal], kind: crate::drawing::workshop_views::Look::Section };
    // what the section cuts of a system
    let reach = |f: &Framed| {
        let (lo, hi) = bounds(f.parts.iter().filter(|p| p.member).flat_map(|p| p.slice(&|q| lens.see(f.place(q)))).flatten().map(DVec2::from));
        lo.x.is_finite().then_some((lo, hi))
    };
    let mut upright = Vec::new();
    let x = lens.see(front.origin).x;
    let mut stack: Vec<(DVec2, DVec2)> = b.outer.iter().map(|i| &b.all[*i]).filter(|o| (lens.see(o.origin).x - x).abs() < 0.3 && o.axes[2].dot(front.axes[2]) > 0.99).filter_map(reach).collect();
    stack.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    for (k, (lo, _)) in stack.iter().enumerate() {
        if k == 0 {
            upright.push((l.text("Wand op begane-grondvloer", "Wall on the ground floor"), Place::Section([x, lo.y], [0.24, 0.27])));
        } else {
            // round the floor between the storeys
            let below = stack[k - 1].1.y;
            upright.push((l.text("Vloer tussen de gevelwanden", "Floor between the outer walls"), Place::Section([x + 0.06, (lo.y + below) / 2.0], [0.29, (lo.y - below) / 2.0 + 0.2])));
        }
    }
    let roofs: Vec<&Framed> = b.all.iter().filter(|f| !f.stands() && f.axes[1].z > 0.1).collect();
    if let Some(top) = stack.last().filter(|_| !roofs.is_empty()) {
        upright.push((l.text("Dakvoet", "Eaves"), Place::Section([x, top.1.y + 0.06], [0.30, 0.30])));
    }
    if let Some(ridge) = roofs.iter().filter_map(|f| reach(f)).max_by(|a, b| a.1.y.total_cmp(&b.1.y)) {
        // where the planes of the roof meet: the upper end of the highest
        let points = roofs.iter().flat_map(|f| f.parts.iter().filter(|p| p.member).flat_map(|p| p.slice(&|q| lens.see(f.place(q))))).flatten().filter(|p| p[1] > ridge.1.y - 0.35);
        let (lo, hi) = bounds(points.map(DVec2::from));
        upright.push((l.text("Nok", "Ridge"), Place::Section([(lo.x + hi.x) / 2.0, ridge.1.y - 0.2], [0.30, 0.28])));
    }
    let inner = b.all.iter().enumerate().filter(|(i, f)| f.stands() && !b.outer.contains(i) && f.axes[0].dot(front.axes[0]).abs() > 0.99).filter_map(|(_, f)| Some((f, reach(f)?))).min_by(|a, b| a.0.origin.z.total_cmp(&b.0.origin.z));
    if let Some((_, (lo, hi))) = inner {
        upright.push((l.text("Vloer op binnenwand", "Floor on a wall between"), Place::Section([(lo.x + hi.x) / 2.0, hi.y + 0.1], [0.28, 0.24])));
    }
    out.extend(upright.into_iter().enumerate().map(|(k, (name, place))| (format!("V{:02}", k + 1), name, place)));

    let mut level = Vec::new();
    let at = |f: &Framed, x: f64| flat(f.place(DVec3::X * x));
    let crossed = |f: &Framed| f.stands() && f.origin.z < cut && f.origin.z + f.height > cut;
    let half = [0.29, 0.27];
    level.push((l.text("Hoek van de gevel", "Corner of the façade"), Place::Plan(at(front, front.units[0].0 + 0.1).to_array(), half)));
    if front.units.len() > 1 {
        level.push((l.text("Naad tussen elementen", "Joint between elements"), Place::Plan(at(front, front.units[0].1).to_array(), half)));
    }
    // a wall between that ends on an outer one
    let tee = b.outer.iter().map(|i| &b.all[*i]).filter(|f| crossed(f)).find_map(|f| {
        b.all.iter().enumerate().filter(|(i, o)| crossed(o) && !b.outer.contains(i) && o.axes[0].dot(f.axes[0]).abs() < 0.1).find_map(|(_, o)| {
            [o.units[0].0, o.units[o.units.len() - 1].1].into_iter().map(|x| at(o, x)).find(|p| {
                let q = p.extend(f.origin.z) - f.origin;
                q.dot(f.axes[2]).abs() < 0.35 && q.dot(f.axes[0]) > f.units[0].0 + 0.5 && q.dot(f.axes[0]) < f.units[f.units.len() - 1].1 - 0.5
            }).map(|p| p - flat(f.axes[2]) * 0.05)
        })
    });
    if let Some(p) = tee {
        level.push((l.text("Binnenwand tegen gevel", "Wall between against the façade"), Place::Plan(p.to_array(), half)));
    }
    if let Some(o) = front.openings.iter().find(|o| front.origin.z + o.sill < cut && front.origin.z + o.sill + o.height > cut) {
        level.push((l.text("Zijkant van een opening", "Side of an opening"), Place::Plan(at(front, o.along).to_array(), half)));
    }
    out.extend(level.into_iter().enumerate().map(|(k, (name, place))| (format!("H{:02}", k + 1), name, place)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_a_units_sheet_stand_in_columns_clear_of_the_title_block() {
        let boxes = [
            (0, 0, "side", ([-0.01, -0.02], [0.0, 0.10])), (0, 1, "front", ([-0.005, -0.03], [0.15, 0.12])), (0, 2, "timber", ([0.0, -0.05], [0.08, 0.0])), (0, 3, "code", ([0.0, -0.04], [0.03, 0.0])),
            (1, 1, "level", ([0.0, -0.02], [0.16, 0.0])), (1, 2, "quantities", ([0.0, -0.04], [0.08, 0.0])),
        ];
        let area = ([0.02, 0.02], [0.58, 0.40]);
        let (spots, clear) = unit_spots(&boxes, area, [0.39, 0.10]);
        let at = |part: &str| spots.iter().find(|s| s.0 == part).unwrap().1;
        assert!(clear, "{spots:?}");
        // the origins of the front and its section are as high, those of the front and the level
        // section as far to the right
        assert!((at("side")[1] - 0.10 - (at("front")[1] - 0.12)).abs() < 1e-9);
        assert!((at("level")[0] - 0.0 - (at("front")[0] + 0.005)).abs() < 1e-9 && at("level")[1] < at("front")[1] - 0.15);
        assert!((at("code")[0] - 0.55).abs() < 1e-9 && (at("timber")[0] - 0.46).abs() < 1e-9 && at("quantities")[0] == at("timber")[0]);
        // too narrow, and over the title block
        assert!(!unit_spots(&boxes, ([0.02, 0.02], [0.30, 0.40]), [0.39, 0.10]).1);
        assert!(!unit_spots(&boxes, area, [0.39, 0.33]).1);
    }

    #[test]
    fn views_lie_in_rows_clear_of_the_title_block() {
        let (lo, hi, block) = ([0.02, 0.02], [0.58, 0.41], [0.31, 0.10]);
        let at = rows(&[[0.25, 0.15]; 3], lo, hi, block, GAP).unwrap();
        assert_eq!(at.len(), 3);
        assert!((at[1][0] - 0.28).abs() < 1e-9 && at[1][1] == hi[1]);
        assert!(at[2][0] == lo[0] && at[2][1] < at[0][1] - 0.15);
        // the fourth would lie on the title block
        assert!(rows(&[[0.25, 0.17]; 4], lo, hi, block, GAP).is_none());
        assert!(rows(&[[0.7, 0.1]], lo, hi, block, GAP).is_none());
    }
}
