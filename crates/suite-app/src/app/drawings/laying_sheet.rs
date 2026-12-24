//! The laying plan of a level's precast floors on a sheet: the structural plan of the level, each
//! plank with its mark and its length, and beside it (or on a sheet of its own) the table of the
//! marks with how many there are of each. Both are views of their own, made again from the model with every change of it.

use crate::app::App;
use crate::document::{PlanKind, A3_LANDSCAPE, PAPERS};
use bim_core::Shape;
use openaec_ui::Language;

/// How a laying plan is drawn, the first of these that fits on a paper: its scale, and whether its
/// table stands on a sheet of its own (rather that than a plan too small to read).
const TRIES: [(f64, bool); 5] = [(50.0, false), (100.0, false), (100.0, true), (200.0, true), (200.0, false)];
/// The room round the plan for its grid bubbles, and between it and the table (metres on paper).
const ROUND: f64 = 0.015;
/// A table this high (metres on paper) stands in one column whatever the plan's height.
const LOW: f64 = 0.2;

impl App {
    /// Makes the laying plan of the level the floor selected lies on and shows its sheet. Nothing
    /// without such a floor.
    pub fn laying_sheet(&mut self, l: Language) {
        let Some(level) = self.defined().filter(|e| matches!(&e.shape, Shape::System(s) if s.lies())).and_then(|e| e.level.clone()) else { return };
        let word = l.text("Legplan", "Laying plan");
        let Some(plan) = self.document.add_plan_of(&level, PlanKind::Structural, word) else { return };
        let name = self.document.view_name(&plan).unwrap_or(word).to_string();
        self.document.set_view_drawing(&plan, Some("structural-plan".into()));
        self.present(&plan, "member_names", "size".into());
        let Some(table) = self.document.add_plan_of(&level, PlanKind::Floor, word) else { return };
        self.document.set_view_name(&table, &format!("{name} · {}", l.text("elementenstaat", "precast schedule")));
        self.document.set_view_presentation(&table, serde_json::json!({ "schedule": { "of": "planks", "level": level }, "grids": false, "section_marks": false, "sheet_caption": false }));
        let views = [plan, table];
        let papers = || PAPERS.into_iter().map(|(_, size)| size).filter(|p| p[0] >= A3_LANDSCAPE[0]);
        let most = papers().last().map(|p| self.placement_area(p)).map_or([f64::MAX; 2], |(lo, hi)| [hi[0] - lo[0], hi[1] - lo[1]]);
        // what they take on paper, and the smallest paper that has room for that
        let size = |i: &crate::sheet_layout::Item, scale: f64| [(i.hi[0] - i.lo[0]) / scale, (i.hi[1] - i.lo[1]) / scale];
        let room = |app: &Self, paper: [f64; 2]| {
            let (lo, hi) = app.placement_area(paper);
            (lo, [hi[0] - lo[0], hi[1] - lo[1]])
        };
        let paper_for = |app: &Self, need: [f64; 2]| papers().find(|p| (0..2).all(|i| need[i] <= room(app, *p).1[i]));
        let mut laid: Vec<(Vec<usize>, [f64; 2], [f64; 2])> = Vec::new();
        for (scale, apart) in TRIES {
            for view in &views {
                self.document.set_view_scale(view, scale);
            }
            // (the table is as large as what it lists, on paper; one higher than the plan, and than
            // the smallest sheet, goes on beside itself)
            self.present(&views[1], "table_high", "".into());
            self.tag_plans();
            let mut items = self.layout_items(&views);
            let [plan, table] = &items[..] else { return };
            let (own, own_high) = (size(plan, scale), size(table, scale)[1]);
            if !apart {
                // as high as the plan, or as the largest sheet when it gets too wide so
                for high in [own[1].max(LOW), most[1] - 2.0 * ROUND] {
                    if own_high <= high {
                        break;
                    }
                    self.present(&views[1], "table_high", format!("{:.0}", high * 1000.0).into());
                    self.tag_plans();
                    items = self.layout_items(&views);
                    if items.get(1).is_none_or(|table| own[0] + size(table, scale)[0] + 3.0 * ROUND <= most[0]) {
                        break;
                    }
                }
                let b = items.get(1).map_or([0.0; 2], |table| size(table, scale));
                let need = [own[0] + b[0] + 3.0 * ROUND, own[1].max(b[1]) + 2.0 * ROUND];
                // (what fits nowhere stands on the largest paper at the smallest scale)
                let last = (scale, apart) == TRIES[TRIES.len() - 1];
                let Some(paper) = paper_for(self, need).or_else(|| papers().last().filter(|_| last)) else { continue };
                laid = vec![(vec![0, 1], need, paper)];
                break;
            }
            // each on a sheet of its own: the table on the smallest it fits on in as many columns
            // as that has room for
            let around = |a: [f64; 2]| a.map(|v| v + 2.0 * ROUND);
            let Some(paper) = paper_for(self, around(own)) else { continue };
            for of in papers() {
                let high = room(self, of).1[1] - 2.0 * ROUND;
                self.present(&views[1], "table_high", if own_high <= high { "".into() } else { format!("{:.0}", high * 1000.0).into() });
                self.tag_plans();
                let need = self.layout_items(&views[1..]).first().map(|table| around(size(table, scale)));
                let Some(need) = need.filter(|n| (0..2).all(|i| n[i] <= room(self, of).1[i])) else { continue };
                laid = vec![(vec![0], around(own), paper), (vec![1], need, of)];
                break;
            }
            if !laid.is_empty() {
                break;
            }
        }
        let scale = self.document.view_scale(&views[0]).unwrap_or(100.0);
        let items = self.layout_items(&views);
        let mut sheets = Vec::new();
        for (of, need, paper) in laid {
            let titled = if of == [1] { self.document.view_name(&views[1]).unwrap_or(word).to_string() } else { name.clone() };
            let sheet = self.document.add_sheet(&titled);
            self.document.set_paper(&sheet, paper);
            // together in the middle, side by side with their upper sides in line
            let (lo, own) = room(self, paper);
            let mut left = lo[0] + (own[0] - need[0]).max(0.0) / 2.0 + ROUND;
            let top = lo[1] + own[1] - (own[1] - need[1]).max(0.0) / 2.0 - ROUND;
            for k in of {
                let Some(item) = items.get(k) else { continue };
                if let Some(i) = self.document.place_plan(&sheet, &views[k]) {
                    self.document.set_scale(&sheet, i, scale);
                    self.document.put_placed(&sheet, i, [left - item.lo[0] / scale, top - item.hi[1] / scale]);
                }
                left += size(item, scale)[0] + ROUND;
            }
            sheets.push(sheet);
        }
        let Some(sheet) = sheets.first().cloned() else { return };
        self.tag_plans();
        self.open_doc_sheet(&sheet);
    }
}
