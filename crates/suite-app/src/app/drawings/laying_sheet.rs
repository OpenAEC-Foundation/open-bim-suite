//! The laying plan of a level's precast floors on a sheet: the structural plan of the level, each
//! plank with its mark and its length, and beside it the table of the marks with how many there
//! are of each. Both are views of their own, made again from the model with every change of it.

use crate::app::App;
use crate::document::{PlanKind, A3_LANDSCAPE, PAPERS};
use bim_core::Shape;
use openaec_ui::Language;

/// The scales a laying plan is drawn at, the largest that fits on a paper first.
const SCALES: [f64; 3] = [50.0, 100.0, 200.0];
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
        let sheet = self.document.add_sheet(&name);
        let papers = || PAPERS.into_iter().map(|(_, size)| size).filter(|p| p[0] >= A3_LANDSCAPE[0]);
        for (k, scale) in SCALES.into_iter().enumerate() {
            for view in &views {
                self.document.set_view_scale(view, scale);
            }
            let size = |i: &crate::sheet_layout::Item| [(i.hi[0] - i.lo[0]) / scale, (i.hi[1] - i.lo[1]) / scale];
            // (the table is as large as what it lists, on paper; one higher than the plan, and than
            // the smallest sheet, goes on beside itself)
            self.present(&views[1], "table_high", "".into());
            self.tag_plans();
            let mut items = self.layout_items(&views);
            if let [plan, table] = &items[..] {
                // as high as the plan, or as the largest sheet when it gets too wide so
                let widest = papers().last().map(|p| self.placement_area(p)).map_or([f64::MAX; 2], |(lo, hi)| [hi[0] - lo[0], hi[1] - lo[1]]);
                let (own, own_high) = (size(plan)[0], size(table)[1]);
                for most in [size(plan)[1].max(LOW), widest[1] - 2.0 * ROUND] {
                    if own_high <= most {
                        break;
                    }
                    self.present(&views[1], "table_high", format!("{:.0}", most * 1000.0).into());
                    self.tag_plans();
                    items = self.layout_items(&views);
                    if items.get(1).is_none_or(|table| own + size(table)[0] + 3.0 * ROUND <= widest[0]) {
                        break;
                    }
                }
            }
            let [plan, table] = &items[..] else { return };
            let (a, b) = (size(plan), size(table));
            let need = [a[0] + b[0] + 3.0 * ROUND, a[1].max(b[1]) + 2.0 * ROUND];
            let room = |paper: [f64; 2]| {
                let (lo, hi) = self.placement_area(paper);
                (lo, [hi[0] - lo[0], hi[1] - lo[1]])
            };
            let fits = papers().find(|p| (0..2).all(|i| need[i] <= room(*p).1[i]));
            // (what fits nowhere stands on the largest paper at the smallest scale)
            let Some(paper) = fits.or_else(|| papers().last().filter(|_| k + 1 == SCALES.len())) else { continue };
            let (lo, own) = room(paper);
            // the two together in the middle, the table at the height of the plan's upper side
            let left = lo[0] + (own[0] - need[0]).max(0.0) / 2.0 + ROUND;
            let top = lo[1] + own[1] - (own[1] - need[1]).max(0.0) / 2.0 - ROUND;
            let at = |i: &crate::sheet_layout::Item, x: f64| [x - i.lo[0] / scale, top - i.hi[1] / scale];
            let places = [at(plan, left), at(table, left + a[0] + ROUND)];
            self.document.set_paper(&sheet, paper);
            for (view, at) in views.iter().zip(places) {
                if let Some(i) = self.document.place_plan(&sheet, view) {
                    self.document.set_scale(&sheet, i, scale);
                    self.document.put_placed(&sheet, i, at);
                }
            }
            break;
        }
        self.tag_plans();
        self.open_doc_sheet(&sheet);
    }
}
