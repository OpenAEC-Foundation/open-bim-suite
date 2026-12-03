//! Labels: an object of its own on a floor plan that reads its element. The label holds on to one
//! element and says what its label type asks of it (its name, profile, grade, mark, level, length
//! or height), so it follows the element when that moves or changes.
//!
//! - **Standing.** A label type that stands along a linear element puts the text above its line,
//!   turned along it; another stands beside the element's place (a wall's middle, a slab's
//!   middle, an object's point). A label that was moved or turned keeps that.
//! - **Drawing.** What a label says becomes a text of its floor plan, with the frame and the
//!   leader its type or the label asks for as lines; they go wherever the plan goes (sheets, PDF,
//!   DXF, DWG).
//! - **Gone.** A label whose element is gone keeps saying what it said last, marked with a cross
//!   before it.

use crate::edit::edit_points;
use crate::app::App;
use crate::document::{Align, Label, LabelField, LabelType, Note, PlanView};
use bim_core::{Element, ElementId, Shape};
use glam::DVec2;

/// What stands before the text of a label whose element is gone.
pub const GONE: &str = "\u{d7} ";

/// A millimetre on paper between a label and what it labels.
const GAP: f64 = 0.001;

/// What `field` says of `element` (level names from `levels`: path and name).
pub fn field_value(element: &Element, field: LabelField, levels: &[(String, String)], grid: &bim_core::TileGrid) -> Option<String> {
    let shape = element.shape_in_project(grid);
    match field {
        LabelField::Name => Some(element.name.clone()),
        LabelField::Class => Some(element.class().to_string()),
        LabelField::Profile => match &shape {
            Shape::Linear(l) => Some(l.profile.name()),
            _ => None,
        },
        LabelField::Grade => element.grade.clone(),
        LabelField::Mark => element.pile_mark().map(str::to_string).or_else(|| element.pile_number().map(|n| n.to_string())),
        LabelField::Level => element.level.as_ref().and_then(|l| levels.iter().find(|(path, _)| path == l)).map(|(_, name)| name.clone()),
        LabelField::Length => match &shape {
            Shape::Linear(l) => Some(format!("{:.2}", (l.end - l.start).length())),
            _ => edit_points(&shape).0.windows(2).next().map(|w| format!("{:.2}", (w[1] - w[0]).truncate().length())),
        },
        LabelField::Height => crate::shape_handles::stands(&shape).map(|(_, h)| format!("{h:.2}")),
        LabelField::Thickness => match &shape {
            Shape::Planar(p @ bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { .. }, .. }) => Some(format!("{:.0}", p.total_thickness() * 1000.0)),
            _ => None,
        },
        LabelField::Text(text) => Some(text),
    }
}

/// The label type of a document that is what a drawing set of the library says: its fields as far as a
/// label can read them (the code, the material, the area and a property are left out), a frame
/// when it has one, a leader, and standing along its element when the set says so.
pub fn from_drawing_set(label: &bim_library::annotate::LabelType, name: &str) -> LabelType {
    use bim_library::annotate::{Frame, LabelField as Lib, Place};
    let fields = label.fields.iter().filter_map(|f| match f {
        Lib::Name | Lib::Type => Some(LabelField::Name),
        Lib::Profile => Some(LabelField::Profile),
        Lib::Length => Some(LabelField::Length),
        Lib::Level => Some(LabelField::Level),
        Lib::Grade => Some(LabelField::Grade),
        Lib::Thickness => Some(LabelField::Thickness),
        Lib::Text(text) => Some(LabelField::Text(text.clone())),
        Lib::Code | Lib::Material | Lib::Area | Lib::Property(_) => None,
    });
    // the text style of the standard names the letter height in millimetres on paper ("2.5")
    let size = label.text_style.parse::<f64>().ok().filter(|mm| *mm > 0.0).map_or(crate::document::NOTE_HEIGHT, |mm| mm / 1000.0);
    LabelType { name: name.into(), fields: fields.collect(), separator: label.separator.clone(), prefix: String::new(), suffix: String::new(), size, frame: label.frame != Frame::None, leader: label.leader, along: label.place == Place::Along }
}

/// Where a label's element stands and which way it runs: the middle of its points, and the
/// direction of its line when it is a bar-like or a wall.
fn place_of(shape: &Shape) -> Option<(DVec2, Option<DVec2>)> {
    let points = edit_points(shape).0;
    if points.is_empty() {
        return None;
    }
    let middle = points.iter().map(|p| p.truncate()).sum::<DVec2>() / points.len() as f64;
    let along = match shape {
        Shape::Linear(l) => (l.end - l.start).truncate().try_normalize(),
        Shape::Planar(_) | Shape::System(_) if points.len() == 2 => (points[1] - points[0]).truncate().try_normalize(),
        _ => None,
    };
    Some((middle, along))
}

/// What one label says and draws on a plan of scale `scale`: its text, then the lines of its
/// frame and leader. `text` is what the element says now (`None` when it is gone).
pub fn draw_label(label: &Label, ty: &LabelType, text: Option<String>, anchor: Option<(DVec2, Option<DVec2>)>, scale: f64, fallback: DVec2) -> (Option<Note>, Vec<[[f64; 2]; 2]>) {
    let (said, gone) = match &text {
        Some(t) => (t.clone(), false),
        None if label.last.trim().is_empty() => return (None, Vec::new()),
        None => (format!("{GONE}{}", label.last), true),
    };
    if said.trim().is_empty() {
        return (None, Vec::new());
    }
    let size = ty.size;
    let (place, along) = anchor.unwrap_or((fallback, None));
    // read from the foot or from the right of the sheet
    let along = along.map(|a| if a.x < -1e-9 || (a.x.abs() <= 1e-9 && a.y < 0.0) { -a } else { a });
    let (mut at, mut angle) = match along.filter(|_| ty.along) {
        Some(a) => (place + a.perp() * (scale * (GAP + size)), a.y.atan2(a.x)),
        None => (place + DVec2::new(0.0, scale * (GAP + size * 2.0)), 0.0),
    };
    at += DVec2::from(label.offset) + DVec2::from(label.nudge);
    if let Some(a) = label.angle {
        angle = a;
    }
    let note = Note { at: at.to_array(), text: said.clone(), size, align: Align::Center, angle, face: Default::default(), level: false, ty: None };
    let mut lines = Vec::new();
    let (turn, up) = (DVec2::from_angle(angle), DVec2::from_angle(angle).perp());
    let (half_w, half_h) = (said.chars().count() as f64 * size * scale * 0.3 + scale * size * 0.3, scale * size * 0.8);
    if ty.frame {
        let corner = |x: f64, y: f64| (at + turn * x + up * y).to_array();
        let (a, b, c, d) = (corner(-half_w, -half_h), corner(half_w, -half_h), corner(half_w, half_h), corner(-half_w, half_h));
        lines.extend([[a, b], [b, c], [c, d], [d, a]]);
    }
    if label.leader.unwrap_or(ty.leader) && !gone {
        // from the near edge of the text to the element's place
        let toward = (place - at).try_normalize().unwrap_or(DVec2::NEG_Y);
        if (place - at).length() > half_h {
            let start = at + toward * half_h.min((place - at).length());
            lines.push([start.to_array(), place.to_array()]);
        }
    }
    (Some(note), lines)
}

/// What the rules of a drawing set see of `element`: its class, name, the name of its type (the
/// build-up of a wall or a floor, the profile of a member) and the properties its filters ask for.
pub fn described(element: &Element, grid: &bim_core::TileGrid, levels: &[(String, String)], library: &bim_library::Library, lang: bim_library::Lang) -> bim_library::annotate::Described {
    let shape = element.shape_in_project(grid);
    let mut props: Vec<(String, String)> = Vec::new();
    let (mut type_name, mut code) = (String::new(), String::new());
    match &shape {
        Shape::Linear(l) => {
            type_name = l.profile.name();
            props.push(("Profile".into(), type_name.clone()));
            props.push(("Length".into(), format!("{:.3} m", (l.end - l.start).length())));
        }
        Shape::Planar(p) => {
            if let Some(b) = p.build_up.as_ref().and_then(|b| library.buildup(&b.id)) {
                type_name = library.name(&b.id, lang).unwrap_or_default();
                code = b.code.clone().unwrap_or_default();
            }
            props.push(("Thickness".into(), format!("{:.3} m", p.total_thickness())));
        }
        _ => {}
    }
    if let Some(grade) = &element.grade {
        props.push(("Grade".into(), grade.clone()));
    }
    if let Some(name) = element.level.as_ref().and_then(|l| levels.iter().find(|(path, _)| path == l)).map(|(_, name)| name) {
        props.push(("Level".into(), name.clone()));
    }
    bim_library::annotate::Described { class: element.class().into(), name: element.name.clone(), type_name, code, props }
}

/// What applying a drawing set to a view did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Applied {
    /// Labels placed that were not there.
    pub added: usize,
    /// Labels the rules placed before that no rule asks for now, and nobody had touched.
    pub removed: usize,
    /// Labels moved aside to read well.
    pub nudged: usize,
}

#[easy_ext::ext(LabelsExt)]
pub impl App {
    /// Takes the label types of drawing set `set` of the library into the document, named by their
    /// names in `lang`; those it has under that name are changed. How many were taken.
    fn use_drawing_set_labels(&mut self, set: &str, lang: bim_library::Lang) -> usize {
        let Some(set) = self.library.drawing_set(set).cloned() else { return 0 };
        for label in &set.labels {
            let ty = from_drawing_set(label, label.names.get(lang));
            self.document.set_label_type(ty);
        }
        set.labels.len()
    }

    /// Labels `element` on floor plan `view` with label type `ty`; false when it is no element,
    /// there is no such plan or type, or it has such a label there already.
    fn label_element(&mut self, view: &str, element: ElementId, ty: &str) -> bool {
        if self.modeller.model.get(element).is_none() || !self.document.add_label(view, element.0, ty) {
            return false;
        }
        self.tag_plans();
        true
    }

    /// Labels with `ty` every element of the class of `element` that stands on the level of floor
    /// plan `view` and has no label of that type there yet; how many were labelled.
    fn label_kind(&mut self, view: &str, element: ElementId, ty: &str) -> usize {
        let Some(level) = self.document.plan(view).map(|p| p.level.clone()) else { return 0 };
        let Some(class) = self.modeller.model.get(element).map(|e| e.class()) else { return 0 };
        let ids: Vec<ElementId> = self.modeller.model.iter().filter(|e| e.class() == class && e.level.as_deref().is_none_or(|l| l == level)).map(|e| e.id).collect();
        let made = ids.into_iter().filter(|id| self.document.add_label(view, id.0, ty)).count();
        if made > 0 {
            self.tag_plans();
        }
        made
    }

    /// Moves label `index` of floor plan `view` by `by` (model metres). False when there is no such label.
    fn move_label(&mut self, view: &str, index: usize, by: [f64; 2]) -> bool {
        self.change_label(view, index, |l| {
            l.offset = [l.offset[0] + by[0], l.offset[1] + by[1]];
        })
    }

    /// Turns label `index` to `angle` (radians, counter-clockwise).
    fn turn_label(&mut self, view: &str, index: usize, angle: f64) -> bool {
        angle.is_finite() && self.change_label(view, index, |l| l.angle = Some(angle))
    }

    /// Gives label `index` a leader (`Some(true)`), takes it off (`Some(false)`) or lets its type say
    /// (`None`).
    fn set_label_leader(&mut self, view: &str, index: usize, leader: Option<bool>) -> bool {
        self.change_label(view, index, |l| l.leader = leader)
    }

    /// Changes a label of floor plan `view` and says every plan again.
    fn change_label(&mut self, view: &str, index: usize, change: impl FnOnce(&mut Label)) -> bool {
        let Some(label) = self.document.view_labels_mut(view).and_then(|labels| labels.get_mut(index)) else { return false };
        change(label);
        self.tag_plans();
        true
    }

    /// A value typed in label `index` for its `field`: it changes the element where the element
    /// has that value to give (its height, its name, its grade, a pile's mark). False where the
    /// field is only worked out from the element, or what was typed cannot be it.
    fn edit_label_value(&mut self, view: &str, index: usize, field: LabelField, typed: String) -> bool {
        use crate::ext::modeller::*;
        use crate::app::kinds::modeller::element_props::ElementField;
        let Some(id) = self.document.view_labels(view).get(index).map(|l| ElementId(l.element)) else { return false };
        let element = match field {
            LabelField::Name => ElementField::Name,
            LabelField::Height => ElementField::Height,
            LabelField::Grade => ElementField::Grade,
            LabelField::Mark => ElementField::PileMark,
            _ => return false,
        };
        let (grid, levels) = (self.modeller.model.grid, Vec::new());
        let said = |app: &App| app.modeller.model.get(id).and_then(|e| field_value(e, field.clone(), &levels, &grid));
        let before = said(self);
        self.select_modelled(id);
        self.type_element_field(element, typed);
        before != said(self)
    }

    /// A click of the label tool at `q` of floor plan `view`: the element nearest there on the
    /// plan's level (within two millimetres of paper, or 50 mm) is labelled with the type the tool
    /// makes, or with `all` every element of its class on the level. How many were labelled.
    fn label_at(&mut self, view: &str, q: [f64; 2], all: bool) -> usize {
        let Some(plan) = self.document.plan(view) else { return 0 };
        let (level, reach) = (plan.level.clone(), (plan.scale * 0.002).max(0.05));
        let grid = self.modeller.model.grid;
        let at = DVec2::from_array(q);
        let near = self.modeller.model.iter().filter(|e| e.level.as_deref().is_none_or(|l| l == level)).filter_map(|e| Some((e.id, crate::dim_refs::off_shape(&e.shape_in_project(&grid), at).filter(|d| *d <= reach)?))).min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((id, _)) = near else { return 0 };
        let ty = if self.label_type.is_empty() { self.document.label_types().first().map(|t| t.name.clone()).unwrap_or_default() } else { self.label_type.clone() };
        if all {
            self.label_kind(view, id, &ty)
        } else {
            usize::from(self.label_element(view, id, &ty))
        }
    }

    /// Applies the drawing set a floor plan follows: each rule finds the elements it speaks of on
    /// the plan's level and gives them the label it says (marked as the rule's). What the user
    /// took off stays off, a label the user made or moved or turned stays as it is, and a label
    /// of a rule that no longer takes its element goes. Then the labels the rules placed are
    /// moved aside where they would lie over each other or over the line of an element.
    fn apply_drawing_set(&mut self, view: &str) -> Applied {
        let annotation = self.document.view_annotation(view);
        let Some(key) = annotation.set else { return Applied::default() };
        let Some(set) = self.library.drawing_set(&key).cloned() else { return Applied::default() };
        let Some((level, scale)) = self.document.plan(view).map(|p| (p.level.clone(), p.scale)) else { return Applied::default() };
        let lang = crate::app::kinds::library::explorer_tab::lang(crate::app::generated_language());
        self.use_drawing_set_labels(&key, lang);
        let (grid, levels): (_, Vec<(String, String)>) = (self.modeller.model.grid, self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect());
        // what the rules ask for: element, label type of the document and the rule's key
        let mut wanted: Vec<(u64, String, String)> = Vec::new();
        for e in self.modeller.model.iter().filter(|e| e.level.as_deref().is_none_or(|l| l == level)) {
            let d = described(e, &grid, &levels, &self.library, lang);
            let Some((label, _)) = set.annotate(&d).label else { continue };
            let Some(rule) = set.rules.iter().find(|r| !r.off && r.filter.takes(&d) && matches!(&r.gives, bim_library::annotate::Gives::Label { label: l } if *l == label)) else { continue };
            if let Some(ty) = set.label(&label) {
                wanted.push((e.id.0, ty.names.get(lang).to_string(), rule.key.clone()));
            }
        }
        let mut done = Applied::default();
        if let Some(labels) = self.document.view_labels_mut(view) {
            let before = labels.len();
            labels.retain(|l| l.touched() || wanted.iter().any(|(e, ty, _)| *e == l.element && *ty == l.ty));
            done.removed = before - labels.len();
        }
        for (element, ty, rule) in &wanted {
            // a label of the user's, or one the rules placed before, is there already
            if self.document.add_rule_label(view, *element, ty, rule) {
                done.added += 1;
            }
        }
        done.nudged = self.nudge_rule_labels(view, scale, &level);
        done
    }

    /// Moves the labels the rules placed on floor plan `view` (and nobody touched) clear of the
    /// other labels and of the lines of the elements on `level`; how many moved.
    fn nudge_rule_labels(&mut self, view: &str, scale: f64, level: &str) -> usize {
        use crate::annotate::{nudge_clear, Boxed};
        let grid = self.modeller.model.grid;
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let mut lines: Vec<(DVec2, DVec2)> = Vec::new();
        for e in self.modeller.model.iter().filter(|e| e.level.as_deref().is_none_or(|l| l == level)) {
            let shape = e.shape_in_project(&grid);
            let (points, closed) = edit_points(&shape);
            let flat: Vec<DVec2> = points.iter().map(|p| p.truncate()).collect();
            lines.extend(flat.windows(2).map(|w| (w[0], w[1])));
            if closed && flat.len() > 2 {
                lines.push((flat[flat.len() - 1], flat[0]));
            }
        }
        let types = self.document.label_types();
        // each label as it would stand with no nudge: its box, and whether the rules may move it
        let mut boxes: Vec<(Boxed, bool)> = Vec::new();
        for label in self.document.view_labels(view) {
            let Some(ty) = types.iter().find(|t| t.name == label.ty) else { boxes.push((Boxed { centre: DVec2::ZERO, half: DVec2::ZERO }, false)); continue };
            let element = self.modeller.model.get(ElementId(label.element));
            let text = element.map(|e| ty.text(|f| field_value(e, f, &levels, &grid)));
            let anchor = element.and_then(|e| place_of(&e.shape_in_project(&grid)));
            let mut bare = label.clone();
            bare.nudge = [0.0, 0.0];
            let (note, _) = draw_label(&bare, ty, text, anchor, scale, DVec2::ZERO);
            let Some(note) = note else { boxes.push((Boxed { centre: DVec2::ZERO, half: DVec2::ZERO }, false)); continue };
            boxes.push((Boxed::of_text(DVec2::from(note.at), note.text.chars().count(), note.size, scale, note.angle), !label.touched()));
        }
        // the user's own labels stand first, then the rules' in order
        let mut taken: Vec<Boxed> = boxes.iter().filter(|(_, free)| !free).map(|(b, _)| *b).collect();
        let mut moved = 0;
        let nudges: Vec<DVec2> = boxes.iter().map(|(b, free)| {
            if !*free {
                return DVec2::ZERO;
            }
            let by = nudge_clear(*b, &taken, &lines);
            taken.push(Boxed { centre: b.centre + by, half: b.half });
            by
        }).collect();
        if let Some(labels) = self.document.view_labels_mut(view) {
            for ((label, (_, free)), by) in labels.iter_mut().zip(&boxes).zip(nudges) {
                if *free && label.nudge != by.to_array() {
                    label.nudge = by.to_array();
                    moved += usize::from(by != DVec2::ZERO);
                }
            }
        }
        moved
    }

    /// Makes floor plan `view` follow drawing set `set` (none: no set) and applies it at once;
    /// `mode` says when it is applied again. False when there is no such plan or set.
    fn follow_drawing_set(&mut self, view: &str, set: Option<&str>, mode: crate::document::AnnotateMode) -> bool {
        if self.document.plan(view).is_none() || set.is_some_and(|key| self.library.drawing_set(key).is_none()) {
            return false;
        }
        let mut annotation = self.document.view_annotation(view);
        annotation.set = set.map(str::to_string);
        annotation.mode = mode;
        self.document.set_view_annotation(view, &annotation);
        self.apply_drawing_set(view);
        // once: it was applied now, and by hand from then on
        if mode == crate::document::AnnotateMode::Once {
            annotation.mode = crate::document::AnnotateMode::Manual;
            self.document.set_view_annotation(view, &annotation);
        }
        self.tag_plans();
        true
    }

    /// Gives floor plan `view` what view template `template` of the library says: its scale, and the
    /// drawing set that annotates it, applied once (by hand from then on), so a new plan of that
    /// kind is annotated when it is made. False when there is no such plan or template.
    fn use_view_template(&mut self, view: &str, template: &str) -> bool {
        let Some(t) = self.library.view_template(template).cloned() else { return false };
        if self.document.plan(view).is_none() {
            return false;
        }
        self.document.set_view_scale(view, f64::from(t.scale));
        match t.drawing_set.as_deref() {
            Some(set) => self.follow_drawing_set(view, Some(set), crate::document::AnnotateMode::Once),
            None => {
                self.tag_plans();
                true
            }
        }
    }

    /// Applies, before the labels say what they say, the drawing set of every floor plan that is
    /// set to follow one automatically (and once: that one is then by hand).
    fn apply_followed_drawing_sets(&mut self) {
        let followers: Vec<(String, crate::document::AnnotateMode)> = self
            .document
            .plans()
            .iter()
            .filter_map(|p| {
                let a = self.document.view_annotation(&p.path);
                a.set.is_some().then_some((p.path.clone(), a.mode)).filter(|(_, mode)| *mode != crate::document::AnnotateMode::Manual)
            })
            .collect();
        for (view, mode) in followers {
            self.apply_drawing_set(&view);
            if mode == crate::document::AnnotateMode::Once {
                let mut a = self.document.view_annotation(&view);
                a.mode = crate::document::AnnotateMode::Manual;
                self.document.set_view_annotation(&view, &a);
            }
        }
    }

    /// Says again what every label of every floor plan says and draws, from the model as it is:
    /// added to what the plans tag by themselves. A label keeps what it said last, for when its
    /// element is gone.
    fn tag_plan_labels(&mut self) {
        let model = &self.modeller.model;
        let grid = model.grid;
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let types = self.document.label_types();
        self.document.add_plan_label_tags(|plan: &mut PlanView| {
            let scale = plan.scale;
            let (mut notes, mut lines) = (Vec::new(), Vec::new());
            for label in &mut plan.labels {
                let Some(ty) = types.iter().find(|t| t.name == label.ty) else { continue };
                let element = model.get(ElementId(label.element));
                let text = element.map(|e| ty.text(|f| field_value(e, f, &levels, &grid)));
                if let Some(t) = text.as_ref().filter(|t| !t.is_empty()) {
                    label.last.clone_from(t);
                }
                let anchor = element.and_then(|e| place_of(&e.shape_in_project(&grid)));
                let (note, mut drawn) = draw_label(label, ty, text, anchor, scale, DVec2::ZERO);
                notes.extend(note);
                lines.append(&mut drawn);
            }
            (notes, lines)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::NOTE_HEIGHT;

    fn ty(frame: bool, leader: bool, along: bool) -> LabelType {
        LabelType { name: "T".into(), fields: vec![LabelField::Name], separator: " ".into(), prefix: String::new(), suffix: String::new(), size: NOTE_HEIGHT, frame, leader, along }
    }

    fn label() -> Label {
        Label { element: 1, ty: "T".into(), offset: [0.0, 0.0], angle: None, leader: None, last: "B1".into(), rule: None, nudge: [0.0, 0.0] }
    }

    #[test]
    fn a_label_along_a_beam_stands_above_its_line_turned_with_it() {
        // a beam along x through (3, 2): 1:100, so a millimetre is 0.1 m and the letters 2.5 mm
        // = 0.25 m high; the text stands a millimetre and a letter height above the line
        let (note, lines) = draw_label(&label(), &ty(false, false, true), Some("HEA 200".into()), Some((DVec2::new(3.0, 2.0), Some(DVec2::X))), 100.0, DVec2::ZERO);
        let note = note.expect("a text");
        assert_eq!(note.text, "HEA 200");
        assert!((note.at[0] - 3.0).abs() < 1e-9 && (note.at[1] - (2.0 + 100.0 * (GAP + NOTE_HEIGHT))).abs() < 1e-9, "{:?}", note.at);
        assert!(note.angle.abs() < 1e-9);
        assert!(lines.is_empty());
        // a beam running the other way is read from its foot: the same text, the same turn
        let (back, _) = draw_label(&label(), &ty(false, false, true), Some("HEA 200".into()), Some((DVec2::new(3.0, 2.0), Some(-DVec2::X))), 100.0, DVec2::ZERO);
        assert!(back.unwrap().angle.abs() < 1e-9);
    }

    #[test]
    fn a_moved_label_keeps_its_offset_a_framed_one_has_four_lines_and_a_leader_runs_to_the_element() {
        let mut moved = label();
        moved.offset = [1.0, 0.5];
        moved.leader = Some(true);
        let (note, lines) = draw_label(&moved, &ty(true, false, false), Some("D1".into()), Some((DVec2::new(0.0, 0.0), None)), 100.0, DVec2::ZERO);
        let at = note.unwrap().at;
        assert!((at[0] - 1.0).abs() < 1e-9 && (at[1] - (0.5 + 100.0 * (GAP + 2.0 * NOTE_HEIGHT))).abs() < 1e-9, "{at:?}");
        assert_eq!(lines.len(), 5, "four sides of the frame and the leader");
        assert_eq!(lines[4][1], [0.0, 0.0], "the leader ends on the element");
    }

    #[test]
    fn a_label_whose_element_is_gone_says_what_it_said_with_a_cross_before_it_and_has_no_leader() {
        let mut gone = label();
        gone.leader = Some(true);
        let (note, lines) = draw_label(&gone, &ty(false, true, false), None, None, 100.0, DVec2::new(5.0, 5.0));
        assert_eq!(note.unwrap().text, format!("{GONE}B1"));
        assert!(lines.is_empty());
        // nothing was ever said: nothing is drawn
        let mut never = label();
        never.last.clear();
        assert!(draw_label(&never, &ty(false, false, false), None, None, 100.0, DVec2::ZERO).0.is_none());
    }
}
