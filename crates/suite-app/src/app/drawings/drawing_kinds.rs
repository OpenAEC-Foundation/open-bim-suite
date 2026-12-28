//! A view's kind of drawing: the drawing standard steers the drawings.
//!
//! A floor plan, a section or an elevation is a kind of drawing of the project's drawing
//! standard (`bim_library::drawing`): a floor plan the kind "floor plan" until it is given
//! another, a structural plan "structural plan", and so on. Its kind says how it is drawn: the
//! line style of each of its lines (what is cut, what is seen beyond it, what is hidden, grid
//! lines and levels, the lines of sections), or the pens of what is cut and seen where it gives
//! none; the height of its texts and dimensions, whether what is cut is hatched, and the scales
//! it is drawn at. A line is as wide as its pen is at the scale the view is drawn at.
//! The drawing on a sheet and every exported drawing follow the kind as it is at that moment:
//! change a pen of a kind in Library, or in the view's own properties, and its drawings change.
//!
//! A view made new takes the usual scale of its kind, and follows the drawing template the
//! library has for new views of it, when it has one; given another kind, it takes that one's.
//! A view placed on a sheet starts at its own scale, and is offered the scales of its kind.

use crate::app::kinds::library::standards::{Setting, StandardView};
use crate::app::App;
use crate::document::{PlanKind, SectionKind};
use crate::drawing2d::Rules;
use bim_library::drawing::{DrawingKind, View};

/// How far a section made a structural one looks (metres).
const FRAME: f64 = 1.5;
/// How far a structural detail looks (metres): what is cut, and the bars and edges just behind.
const NEAR: f64 = 0.25;

impl App {
    /// What kind of view `path` is to the drawing standard, and the key of the kind of drawing
    /// usual for it; `None` for a 3D view, a sheet or no view.
    pub(crate) fn view_sort(&self, path: &str) -> Option<(View, &'static str)> {
        if let Some(plan) = self.document.plan(path) {
            return Some(match plan.kind {
                PlanKind::Floor => (View::Plan, "floor-plan"),
                PlanKind::Structural => (View::Plan, "structural-plan"),
                PlanKind::Ceiling => (View::CeilingPlan, "ceiling-plan"),
                PlanKind::StructuralUp => (View::Plan, "pile-plan"),
            });
        }
        Some(match self.document.section(path)?.kind {
            SectionKind::Section => (View::Section, "section"),
            SectionKind::Elevation => (View::Elevation, "elevation"),
            SectionKind::Isometric => (View::Model, "model"),
        })
    }

    /// The kinds of drawing view `path` can be: those of the standard that are its kind of view.
    pub fn view_kinds(&self, path: &str) -> Vec<&DrawingKind> {
        let Some((view, _)) = self.view_sort(path) else { return Vec::new() };
        self.standard.kinds.iter().filter(|kind| kind.view == view).collect()
    }

    /// The kind of drawing view `path` is: the one it was given, while the standard has it and
    /// it is that kind of view; else the one usual for what it is; else the first of the
    /// standard that is its kind of view.
    pub fn view_kind(&self, path: &str) -> Option<&DrawingKind> {
        let (view, usual) = self.view_sort(path)?;
        let fits = |key: &str| self.standard.kind(key).filter(|kind| kind.view == view);
        self.document.view_drawing(path).and_then(fits).or_else(|| fits(usual)).or_else(|| self.standard.kinds.iter().find(|kind| kind.view == view))
    }

    /// Whether drawing set `set` is for sections and elevations, by its kind of drawing; else it
    /// is for plans.
    pub fn annotates_sections(&self, set: &bim_library::annotate::DrawingSet) -> bool {
        self.standard.kind(&set.kind).map_or(set.kind == "section", |kind| matches!(kind.view, View::Section | View::Elevation))
    }

    /// How view `path` is drawn by itself: by the rules of its kind of drawing at the scale it is
    /// drawn at (that of the first sheet it is on, else its own), or plainly without a kind.
    pub fn view_rules(&self, path: &str) -> Rules {
        self.view_rules_at(path, crate::drawing2d::drawn_scale(&self.document, path))
    }

    /// How view `path` is drawn at `scale` (1 to this), as a sheet places it: a pen that is
    /// narrower at a smaller scale draws it so there.
    pub fn view_rules_at(&self, path: &str, scale: f64) -> Rules {
        let mut rules = self.view_kind(path).map_or_else(Rules::default, |kind| Rules::of(&self.standard, kind, scale));
        // what its drawing template says of everything
        self.pile_rules(&self.view_pile(path), scale, &mut rules);
        let style = &self.document.view_presentation(path)["drawingStyle"];
        let width = |key: &str, default| style[key].as_f64().filter(|mm| (0.01..=5.0).contains(mm)).unwrap_or(default);
        rules.cut.width = width("cut_mm", rules.cut.width);
        rules.beyond.width = width("beyond_mm", rules.beyond.width);
        if let Ok(dashes) = serde_json::from_value::<Vec<f64>>(style["beyond_dashes"].clone()) {
            rules.beyond.dashes = dashes.into_iter().filter(|d| (0.01..=100.0).contains(d)).collect();
        }
        rules.hatched = style["hatched"].as_bool().unwrap_or(rules.hatched);
        // in the office's layout grid lines and levels are blue
        if self.document.view_presentation(path)["workshop"].is_object() {
            rules.grid.colour = Some([0, 96, 190]);
        }
        rules
    }

    /// Puts what the templates `pile` (the uppermost first) say of everything over `rules`.
    pub(crate) fn pile_rules(&self, pile: &[&bim_library::template::ViewTemplate], scale: f64, rules: &mut Rules) {
        let pen = |of: fn(&bim_library::template::Look) -> &Option<String>| pile.iter().find_map(|t| of(&t.otherwise).as_deref()).and_then(|key| self.standard.pen(key)).map(|pen| pen.width_at(scale as u32));
        rules.cut.width = pen(|look| &look.cut).unwrap_or(rules.cut.width);
        rules.beyond.width = pen(|look| &look.beyond).unwrap_or(rules.beyond.width);
        rules.hatched = pile.iter().find_map(|t| t.otherwise.hatched).unwrap_or(rules.hatched);
    }

    /// The scales view `path` is offered: those of its kind, the usual one first.
    pub fn view_scales(&self, path: &str) -> Vec<u32> {
        self.view_kind(path).map_or(Vec::new(), |kind| kind.scales.clone())
    }

    /// A view was just made: it takes the usual scale of its kind, and the template for new
    /// views of it, whose drawing set annotates it once.
    pub fn view_made(&mut self, path: &str) {
        self.usual_scale(path);
        let Some(key) = self.view_kind(path).and_then(|kind| self.library.template_for_new(&kind.key)) else { return };
        if !self.set_view_template(path, Some(&key)) {
            return;
        }
        let set = self.library.template_pile(&key).iter().find_map(|t| t.drawing_set.clone());
        if let Some(set) = set.filter(|key| (self.document.plan(path).is_some() || self.document.section(path).is_some_and(|s| s.is_upright())) && self.library.drawing_set(key).is_some()) {
            let mut annotation = self.document.view_annotation(path);
            (annotation.set, annotation.mode) = (Some(set), crate::document::AnnotateMode::Once);
            self.document.set_view_annotation(path, &annotation);
            self.tag_plans();
        }
    }

    /// View `path` takes the usual scale of its kind of drawing.
    fn usual_scale(&mut self, path: &str) {
        if let Some(scale) = self.view_kind(path).and_then(|kind| kind.scales.first().copied()) {
            self.document.set_view_scale(path, f64::from(scale));
        }
    }

    /// Gives the view the right pane shows the kind of drawing `key`: it takes that kind's usual
    /// scale. A key the standard lacks, or a kind of another kind of view, is not taken.
    pub fn set_view_kind(&mut self, key: &str) {
        let Some(path) = self.properties_view() else { return };
        if !self.view_kinds(&path).iter().any(|kind| kind.key == key) {
            return;
        }
        self.document.set_view_drawing(&path, Some(key.to_string()));
        self.usual_scale(&path);
        // a structural section shows the frame it runs through, not the whole building behind it
        let depth = match key { "structural-section" => FRAME, "structural-detail" => NEAR, _ => f64::INFINITY };
        if self.document.section(&path).is_some_and(|s| s.depth > depth) && self.document.set_view_depth(&path, depth) {
            self.view_changed(&path);
        } else {
            // (what the kind shows and its scale are in the drawing: a plan of the services has
            // what hangs over its cut)
            self.cut_again(&path);
        }
        self.tag_plans();
        // the kind's own fields, when they stand open under the view's, are those of this kind
        if matches!(self.standard_view.picked, Some(Setting::Kind(_))) {
            self.standard_view = StandardView { picked: Some(Setting::Kind(key.to_string())), ..StandardView::default() };
        }
    }

    /// A detail was made out of view `of`: out of a structural section it is a structural detail,
    /// at the scale those have and looking no further than they do.
    pub(crate) fn detail_made(&mut self, of: &str, path: &str) {
        if self.document.view_drawing(of) != Some("structural-section") || !self.view_kinds(path).iter().any(|kind| kind.key == "structural-detail") {
            return;
        }
        self.document.set_view_drawing(path, Some("structural-detail".into()));
        self.view_made(path);
        self.document.set_view_depth(path, NEAR);
    }

    /// Sets the scale the view the right pane shows is drawn at in its own tab (1 : `scale`).
    pub fn set_view_scale(&mut self, scale: u32) {
        if let Some(path) = self.properties_view() {
            self.document.set_view_scale(&path, f64::from(scale));
            self.tag_plans();
            // (what a view shows of its own accord may depend on its scale)
            self.refresh_discipline(&path);
        }
    }

    /// Opens the fields of the kind of drawing of the view the right pane shows, under the
    /// view's own, or closes them.
    pub fn edit_view_kind(&mut self, open: bool) {
        let kind = self.properties_view().and_then(|path| self.view_kind(&path).map(|kind| kind.key.clone()));
        self.standard_view = StandardView { picked: kind.filter(|_| open).map(Setting::Kind), ..StandardView::default() };
    }
}
