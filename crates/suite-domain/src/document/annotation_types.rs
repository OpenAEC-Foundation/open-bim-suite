//! The types of the marks of a drawing, kept in the document as the dimension styles are (not in
//! the library): a text type (size, typeface, alignment), a line type (a line style of the
//! drawing standard), a section type (kind, depth, scale) and a grid type (bubble, extension).
//! A mark holds the name of its type and, where the type gives values, those values too, so
//! everything that draws it reads them as it always did. Every document has a standard type of
//! each kind, first: a file from before the types reads as it was, its marks holding the type
//! whose values they have, or none (an own type) when no type has them.

use super::*;

/// The name of the type every document has of each kind.
pub const STANDARD_TYPE: &str = "Standard";

/// A type of mark: one of a kind, named, as a document keeps it.
pub trait NamedType: Clone + PartialEq {
    fn name(&self) -> &str;
    fn named(self, name: &str) -> Self;
    /// The type every document has.
    fn standard() -> Self;
    /// The types a new document starts with, the standard one first.
    fn starters() -> Vec<Self> {
        vec![Self::standard()]
    }
    fn to_ifcx(&self) -> Value;
    fn from_ifcx(v: &Value) -> Option<Self>;
}

/// The types of one kind of a document: the standard one first, always.
#[derive(Debug, Clone, PartialEq)]
pub struct Types<T: NamedType>(pub(super) Vec<T>);

impl<T: NamedType> Default for Types<T> {
    fn default() -> Self {
        Self(T::starters())
    }
}

impl<T: NamedType> Types<T> {
    pub fn all(&self) -> &[T] {
        &self.0
    }

    pub fn get(&self, name: &str) -> Option<&T> {
        self.0.iter().find(|t| t.name() == name)
    }

    /// Takes a type: in place of the one of its name, else as a new one.
    pub fn set(&mut self, ty: T) {
        match self.0.iter().position(|t| t.name() == ty.name()) {
            Some(k) => self.0[k] = ty,
            None => self.0.push(ty),
        }
    }

    /// Removes a type; the standard one stays. Whether it was removed.
    pub fn remove(&mut self, name: &str) -> bool {
        match self.0.iter().position(|t| t.name() == name) {
            Some(k) if k > 0 => {
                self.0.remove(k);
                true
            }
            _ => false,
        }
    }

    /// Names a type otherwise; false for a name that is empty or taken, or the standard type.
    pub fn rename(&mut self, from: &str, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || self.get(to).is_some() || from == STANDARD_TYPE {
            return false;
        }
        let Some(ty) = self.0.iter_mut().find(|t| t.name() == from) else { return false };
        *ty = ty.clone().named(to);
        true
    }

    pub(super) fn to_ifcx(&self) -> Vec<Value> {
        self.0.iter().map(T::to_ifcx).collect()
    }

    /// Takes the types of a file (the standard one among them replaces ours). A starter the file
    /// does not have was removed there.
    pub(super) fn adopt(&mut self, v: Option<&Value>) {
        if v.is_some_and(Value::is_array) && *self == Self::default() {
            self.0.truncate(1);
        }
        for ty in v.and_then(Value::as_array).into_iter().flatten().filter_map(T::from_ifcx) {
            self.set(ty);
        }
    }
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn number(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// How a text looks: the height of its letters on paper, its typeface and where it stands on
/// its point. The words, the place and the angle are the text's own.
#[derive(Debug, Clone, PartialEq)]
pub struct TextType {
    pub name: String,
    pub size: f64,
    pub face: crate::typeface::Face,
    pub align: Align,
}

impl TextType {
    /// Whether a text of these values is of this type.
    pub fn fits(&self, note: &Note) -> bool {
        self.size == note.size && self.face == note.face && self.align == note.align
    }
}

impl NamedType for TextType {
    fn name(&self) -> &str {
        &self.name
    }
    fn named(self, name: &str) -> Self {
        Self { name: name.into(), ..self }
    }
    fn standard() -> Self {
        Self { name: STANDARD_TYPE.into(), size: NOTE_HEIGHT, face: Default::default(), align: Align::Left }
    }
    fn to_ifcx(&self) -> Value {
        let mut v = json!({"name": self.name, "size": self.size, "align": self.align.key()});
        if let Some(font) = self.face.to_json() {
            v["font"] = font;
        }
        v
    }
    fn from_ifcx(v: &Value) -> Option<Self> {
        let name = text(v, "name");
        (!name.trim().is_empty()).then(|| Self {
            name,
            size: number(v, "size").filter(|s| *s > 0.0).unwrap_or(NOTE_HEIGHT),
            face: crate::typeface::Face::from_json(v.get("font")),
            align: v.get("align").and_then(Value::as_str).and_then(Align::from_key).unwrap_or_default(),
        })
    }
}

/// How a drawn line looks: by a line style of the drawing standard (its pen, pattern and
/// colour), by its key; none: as the drawing draws its own lines.
#[derive(Debug, Clone, PartialEq)]
pub struct LineType {
    pub name: String,
    pub style: Option<String>,
}

impl NamedType for LineType {
    fn name(&self) -> &str {
        &self.name
    }
    fn named(self, name: &str) -> Self {
        Self { name: name.into(), ..self }
    }
    fn standard() -> Self {
        Self { name: STANDARD_TYPE.into(), style: None }
    }
    fn to_ifcx(&self) -> Value {
        json!({"name": self.name, "style": self.style})
    }
    fn from_ifcx(v: &Value) -> Option<Self> {
        let name = text(v, "name");
        (!name.trim().is_empty()).then(|| Self { name, style: v.get("style").and_then(Value::as_str).map(String::from) })
    }
}

/// What a section or an elevation is as a look: its kind, how far it looks beyond its line
/// (metres) and the scale its texts and dimensions are sized for.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionType {
    pub name: String,
    pub kind: SectionKind,
    pub depth: f64,
    pub scale: f64,
}

impl SectionType {
    pub fn fits(&self, s: &SectionView) -> bool {
        self.kind == s.kind && self.depth == s.depth && self.scale == s.scale
    }
}

impl NamedType for SectionType {
    fn name(&self) -> &str {
        &self.name
    }
    fn named(self, name: &str) -> Self {
        Self { name: name.into(), ..self }
    }
    fn standard() -> Self {
        Self { name: STANDARD_TYPE.into(), kind: SectionKind::Section, depth: 100.0, scale: SHEET_SCALE }
    }
    fn to_ifcx(&self) -> Value {
        json!({"name": self.name, "kind": self.kind.key(), "depth": self.depth, "scale": self.scale})
    }
    fn from_ifcx(v: &Value) -> Option<Self> {
        let name = text(v, "name");
        (!name.trim().is_empty()).then(|| Self {
            name,
            kind: SectionKind::from_key(&text(v, "kind")),
            depth: number(v, "depth").filter(|d| *d > 0.0).unwrap_or(100.0),
            scale: number(v, "scale").filter(|s| *s >= 1.0).unwrap_or(SHEET_SCALE),
        })
    }
}

/// How a grid line is drawn past its line: the radius of its bubbles on paper (millimetres) and
/// how far the line runs on past its ends to them (metres).
#[derive(Debug, Clone, PartialEq)]
pub struct GridType {
    pub name: String,
    pub bubble: f64,
    pub extension: f64,
}

/// The radius of a grid's bubble on paper (millimetres), as it was drawn before grid types.
pub const GRID_BUBBLE: f64 = 4.0;

/// How far a grid line ran on past its ends before grid types (metres).
pub const GRID_EXTENSION: f64 = 1.0;

impl NamedType for GridType {
    fn name(&self) -> &str {
        &self.name
    }
    fn named(self, name: &str) -> Self {
        Self { name: name.into(), ..self }
    }
    fn standard() -> Self {
        Self { name: STANDARD_TYPE.into(), bubble: GRID_BUBBLE, extension: GRID_EXTENSION }
    }
    fn to_ifcx(&self) -> Value {
        json!({"name": self.name, "bubble": self.bubble, "extension": self.extension})
    }
    fn from_ifcx(v: &Value) -> Option<Self> {
        let name = text(v, "name");
        (!name.trim().is_empty()).then(|| Self {
            name,
            bubble: number(v, "bubble").filter(|b| *b > 0.0).unwrap_or(GRID_BUBBLE),
            extension: number(v, "extension").filter(|e| *e >= 0.0).unwrap_or(GRID_EXTENSION),
        })
    }
}

/// How the title of a view on a sheet looks: the height of its name and of its scale on paper
/// (a scale of 0 is not written), and the line under the name (its width in millimetres; 0: none).
/// Which view it names and where it stands are the placed view's own.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewTitleType {
    pub name: String,
    pub size: f64,
    pub scale_size: f64,
    pub line: f64,
    /// The words between its name and its scale where both stand in one row, as the name is
    /// (", scale 1:"); empty: the scale stands under the name.
    pub row: String,
}

impl Default for ViewTitleType {
    fn default() -> Self {
        Self::standard()
    }
}

impl NamedType for ViewTitleType {
    fn name(&self) -> &str {
        &self.name
    }
    fn named(self, name: &str) -> Self {
        Self { name: name.into(), ..self }
    }
    fn standard() -> Self {
        Self { name: STANDARD_TYPE.into(), size: 0.003, scale_size: 0.0022, line: 0.0, row: String::new() }
    }
    fn starters() -> Vec<Self> {
        vec![Self::standard(), Self { line: 0.35, ..Self::standard().named("With line") }, Self { scale_size: 0.0, ..Self::standard().named("Name only") }]
    }
    fn to_ifcx(&self) -> Value {
        json!({"name": self.name, "size": self.size, "scale_size": self.scale_size, "line": self.line, "row": self.row})
    }
    fn from_ifcx(v: &Value) -> Option<Self> {
        let name = text(v, "name");
        let from = Self::standard();
        (!name.trim().is_empty()).then(|| Self {
            name,
            size: number(v, "size").filter(|s| *s > 0.0).unwrap_or(from.size),
            scale_size: number(v, "scale_size").filter(|s| *s >= 0.0).unwrap_or(from.scale_size),
            line: number(v, "line").filter(|s| *s >= 0.0).unwrap_or(from.line),
            row: text(v, "row"),
        })
    }
}

/// The title of a placed view as it is drawn on the paper (metres).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedTitle {
    /// Its rows: where each starts, its height and what it says.
    pub rows: Vec<([f64; 2], f64, String)>,
    /// The line under its name, and its width (millimetres).
    pub line: Option<([f64; 2], [f64; 2], f64)>,
    /// What it takes up.
    pub lo: [f64; 2],
    pub hi: [f64; 2],
}

impl PlacedTitle {
    /// The title `name` of a view at 1 : `scale`, its name standing at `at`.
    pub fn of(ty: &ViewTitleType, name: &str, scale: f64, at: [f64; 2]) -> Self {
        let wide = |words: &str, size: f64| words.chars().count() as f64 * size * 0.6;
        let one = ty.scale_size > 0.0 && !ty.row.is_empty();
        let whole = if one { format!("{name}{}{scale}", ty.row) } else { name.to_string() };
        let name = whole.as_str();
        let mut rows = vec![(at, ty.size, name.to_string())];
        let (mut width, mut foot) = (wide(name, ty.size), at[1]);
        if ty.scale_size > 0.0 && !one {
            let words = format!("1:{scale}");
            width = width.max(wide(&words, ty.scale_size));
            foot = at[1] - 0.0023 - ty.scale_size;
            rows.push(([at[0], foot], ty.scale_size, words));
        }
        let line = (ty.line > 0.0).then(|| {
            let y = at[1] - 0.0013;
            foot = foot.min(y);
            ([at[0], y], [at[0] + width, y], ty.line)
        });
        Self { rows, line, lo: [at[0], foot - 0.001], hi: [at[0] + width, at[1] + ty.size * 1.25] }
    }
}

/// The types of the marks of a document, and which type each grid line holds (by the grid's
/// name; one not named holds the standard type).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnnotationTypes {
    pub text: Types<TextType>,
    pub line: Types<LineType>,
    pub section: Types<SectionType>,
    pub grid: Types<GridType>,
    pub view_title: Types<ViewTitleType>,
    pub grid_of: std::collections::BTreeMap<String, String>,
}

impl AnnotationTypes {
    /// Whether the document holds anything but the standard types.
    pub(super) fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn to_ifcx(&self) -> Value {
        json!({"text": self.text.to_ifcx(), "line": self.line.to_ifcx(), "section": self.section.to_ifcx(), "grid": self.grid.to_ifcx(), "view_title": self.view_title.to_ifcx(), "grid_of": self.grid_of})
    }

    pub(super) fn adopt(&mut self, v: &Value) {
        self.text.adopt(v.get("text"));
        self.line.adopt(v.get("line"));
        self.section.adopt(v.get("section"));
        self.grid.adopt(v.get("grid"));
        self.view_title.adopt(v.get("view_title"));
        if let Some(map) = v.get("grid_of").and_then(Value::as_object) {
            for (grid, ty) in map.iter().filter_map(|(g, t)| Some((g, t.as_str()?))) {
                self.grid_of.insert(grid.clone(), ty.to_string());
            }
        }
    }
}

/// Every mark of the document that can be typed, to take back or put again as one: what the
/// history keeps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Annotations {
    pub dimension_styles: Vec<DimensionStyle>,
    pub label_types: Vec<LabelType>,
    pub types: AnnotationTypes,
    /// Per view: its path, dimensions, texts, labels, line types, and for a section its look.
    pub views: Vec<ViewMarks>,
    /// The 3D views: the path and the name of each. How one looks is not here: it is turned all the
    /// time.
    pub views_3d: Vec<(String, String)>,
    /// What the title blocks of all sheets say of the project (its name, number and client), and
    /// its address.
    pub project: (super::TitleFields, String),
    pub phases: Vec<String>,
    pub phase_work: std::collections::BTreeMap<String, String>,
    pub phase_detail: std::collections::BTreeMap<String, bim_library::template::Detail>,
    pub parameters: Vec<super::parameters::Parameter>,
}

/// How far the tags of a floor plan were dragged: of spaces and members, of piles, and of piles
/// labelled at their corner.
pub type TagPlaces = (Value, std::collections::BTreeMap<u64, [f64; 2]>, Value);

/// The keys of a plan's presentation that hold where its tags were dragged.
const TAG_KEYS: [&str; 2] = ["tagOffsets", "pile_label_offsets"];

fn tag_places(p: &PlanView) -> TagPlaces {
    let [tags, corners] = TAG_KEYS.map(|k| p.presentation.get(k).cloned().unwrap_or(Value::Null));
    (tags, p.pile_offsets.clone(), corners)
}

fn tag_places_are(p: &PlanView, then: &TagPlaces) -> bool {
    let [tags, corners] = TAG_KEYS.map(|k| p.presentation.get(k).unwrap_or(&Value::Null));
    *tags == then.0 && p.pile_offsets == then.1 && *corners == then.2
}

fn put_tag_places(p: &mut PlanView, then: &TagPlaces) {
    p.pile_offsets.clone_from(&then.1);
    for (key, value) in TAG_KEYS.into_iter().zip([&then.0, &then.2]) {
        if !value.is_null() {
            p.presentation[key] = value.clone();
        } else if let Some(all) = p.presentation.as_object_mut() {
            all.remove(key);
        }
    }
}

/// The marks of one view.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewMarks {
    pub path: String,
    pub name: String,
    pub dimensions: Vec<Dimension>,
    pub notes: Vec<Note>,
    pub labels: Vec<Label>,
    pub line_types: Vec<Option<String>>,
    /// How far the tags a floor plan makes by itself were dragged off their places.
    pub tags: TagPlaces,
    /// A section's type, kind, depth and scale.
    pub section: Option<(Option<String>, SectionKind, f64, f64)>,
    /// What the view says itself of how it looks, for each of [`OWN_MARKS`].
    pub own: [Value; OWN_MARKS.len()],
    /// The regions filled in one colour that are no model.
    pub fills: Vec<Fill>,
    pub crop: Option<([f64; 2], [f64; 2])>,
}

/// The keys of a view's presentation that are marks on it: its signs, how it looks
/// ([`crate::drawing::view_look::KEYS`]), its colour scheme and which drawing template it follows.
const OWN_MARKS: [&str; 20] = [super::pieces::LINE_GROUPS, "signs", "schedule", super::dependent::DEPENDENT, super::phases::PHASE, crate::drawing::view_look::CLASSES, "colourScheme", "colour_legend", "drawingStyle", "look", "grids", "section_marks", "sheet_frame", "dimensions", "levels", "caption", "sheet_caption", "shade", "template", crate::drawing::view_look::BY_TEMPLATE];

impl Document {
    /// The marks and types of the document, for the history.
    pub fn annotations(&self) -> Annotations {
        let plans = self.plans.iter().map(|p| ViewMarks { path: p.path.clone(), name: p.name.clone(), dimensions: p.dimensions.clone(), notes: p.notes.clone(), labels: p.labels.clone(), line_types: p.line_types.clone(), tags: tag_places(p), section: None, own: OWN_MARKS.map(|key| p.presentation[key].clone()), fills: p.fills.clone(), crop: p.crop });
        let sections = self.sections.iter().map(|s| ViewMarks { path: s.path.clone(), name: s.name.clone(), dimensions: s.dimensions.clone(), notes: s.notes.clone(), labels: s.labels.clone(), line_types: s.line_types.clone(), tags: Default::default(), section: Some((s.ty.clone(), s.kind, s.depth, s.scale)), own: OWN_MARKS.map(|key| s.presentation[key].clone()), fills: s.fills.clone(), crop: s.crop });
        Annotations { phases: self.phases.clone(), phase_work: self.phase_work.clone(), phase_detail: self.phase_detail.clone(), parameters: self.parameters.clone(), project: (self.project_fields.clone(), self.project_address.clone()), dimension_styles: self.dimension_styles.0.clone(), label_types: self.label_types.clone(), types: self.annotation_types.clone(), views: plans.chain(sections).collect(), views_3d: self.views_3d.iter().map(|v| (v.path.clone(), v.name.clone())).collect() }
    }

    /// Whether the marks and types are `then` (see [`Document::annotations`]), without copying.
    pub fn annotations_are(&self, then: &Annotations) -> bool {
        if self.project_fields != then.project.0 || self.project_address != then.project.1 || self.phases != then.phases || self.phase_work != then.phase_work || self.phase_detail != then.phase_detail || self.parameters != then.parameters || self.dimension_styles.0 != then.dimension_styles || self.label_types != then.label_types || self.annotation_types != then.types || self.plans.len() + self.sections.len() != then.views.len() || !self.views_3d.iter().map(|v| (&v.path, &v.name)).eq(then.views_3d.iter().map(|(path, name)| (path, name))) {
            return false;
        }
        if !self.plans.iter().zip(&then.views).all(|(p, v)| tag_places_are(p, &v.tags)) {
            return false;
        }
        let names = self.plans.iter().map(|p| &p.name).chain(self.sections.iter().map(|s| &s.name));
        if !names.zip(&then.views).all(|(name, v)| *name == v.name) {
            return false;
        }
        let plans = self.plans.iter().map(|p| (&p.path, &p.dimensions, &p.notes, &p.labels, &p.line_types, None, &p.presentation, (&p.fills, p.crop)));
        let sections = self.sections.iter().map(|s| (&s.path, &s.dimensions, &s.notes, &s.labels, &s.line_types, Some((&s.ty, s.kind, s.depth, s.scale)), &s.presentation, (&s.fills, s.crop)));
        plans.chain(sections).zip(&then.views).all(|((path, dims, notes, labels, line_types, section, shown, (fills, crop)), v)| {
            let section_same = match (&v.section, section) {
                (None, None) => true,
                (Some((ty, kind, depth, scale)), Some((t, k, d, s))) => ty == t && *kind == k && *depth == d && *scale == s,
                _ => false,
            };
            *path == v.path && *dims == v.dimensions && *notes == v.notes && *labels == v.labels && *line_types == v.line_types && OWN_MARKS.iter().zip(&v.own).all(|(key, then)| shown[*key] == *then) && *fills == v.fills && crop == v.crop && section_same
        })
    }

    /// Puts back the marks and types as they were: a view that is still there gets its own as
    /// they were then; one made since keeps what it has (see [`Document::set_views_there`]).
    pub fn set_annotations(&mut self, then: &Annotations) {
        (self.project_fields, self.project_address) = then.project.clone();
        (self.phases, self.phase_work, self.parameters) = (then.phases.clone(), then.phase_work.clone(), then.parameters.clone());
        self.phase_detail = then.phase_detail.clone();
        self.dimension_styles.0 = then.dimension_styles.clone();
        self.label_types = then.label_types.clone();
        self.annotation_types = then.types.clone();
        for (path, name) in &then.views_3d {
            if let Some(v) = self.views_3d.iter_mut().find(|v| v.path == *path) {
                v.name.clone_from(name);
            }
        }
        for v in &then.views {
            for (key, own) in OWN_MARKS.into_iter().zip(&v.own) {
                if self.view_presentation(&v.path)[key] == *own {
                    continue;
                }
                let mut all = self.view_presentation(&v.path).clone();
                if own.is_null() {
                    all.as_object_mut().map(|all| all.remove(key));
                } else {
                    all[key] = own.clone();
                }
                self.set_view_presentation(&v.path, all);
            }
            if let Some(p) = self.plans.iter_mut().find(|p| p.path == v.path) {
                p.name.clone_from(&v.name);
                (p.dimensions, p.notes, p.labels, p.line_types) = (v.dimensions.clone(), v.notes.clone(), v.labels.clone(), v.line_types.clone());
                (p.fills, p.crop) = (v.fills.clone(), v.crop);
                put_tag_places(p, &v.tags);
            } else if let Some(s) = self.sections.iter_mut().find(|s| s.path == v.path) {
                s.name.clone_from(&v.name);
                (s.dimensions, s.notes, s.labels, s.line_types) = (v.dimensions.clone(), v.notes.clone(), v.labels.clone(), v.line_types.clone());
                (s.fills, s.crop) = (v.fills.clone(), v.crop);
                if let Some((ty, kind, depth, scale)) = &v.section {
                    (s.ty, s.kind, s.depth, s.scale) = (ty.clone(), *kind, *depth, *scale);
                }
            }
        }
    }

    // ---- titles of placed views

    pub fn view_title_types(&self) -> &[ViewTitleType] {
        self.annotation_types.view_title.all()
    }

    /// The type the title of a placed view holds: the one it names, else the standard one.
    pub fn view_title_type_of(&self, v: &PlacedView) -> &ViewTitleType {
        let types = &self.annotation_types.view_title;
        v.title_type.as_deref().and_then(|name| types.get(name)).unwrap_or(&types.all()[0])
    }

    /// Gives the title of a placed view a type; a view without a title gets one.
    pub fn set_placed_title_type(&mut self, sheet: &str, index: usize, name: &str) -> bool {
        if self.annotation_types.view_title.get(name).is_none() {
            return false;
        }
        let Some(k) = self.sheets.iter().position(|s| s.path == sheet) else { return false };
        let Some(shown) = self.sheets[k].views.get(index).map(|v| self.placed_view_has_title(v)) else { return false };
        let v = &mut self.sheets[k].views[index];
        v.title_type = Some(name.to_string());
        if !shown {
            v.show_title = Some(true);
        }
        true
    }

    /// Takes a type of title: in place of the one of its name, else as a new one.
    pub fn set_view_title_type(&mut self, ty: ViewTitleType) {
        self.annotation_types.view_title.set(ty);
    }

    /// Names a type of title otherwise; the titles that hold it follow.
    pub fn rename_view_title_type(&mut self, from: &str, to: &str) -> bool {
        if !self.annotation_types.view_title.rename(from, to.trim()) {
            return false;
        }
        for v in self.sheets.iter_mut().flat_map(|s| s.views.iter_mut()).filter(|v| v.title_type.as_deref() == Some(from)) {
            v.title_type = Some(to.trim().to_string());
        }
        true
    }

    /// Removes a type of title: the titles that held it are of the standard one.
    pub fn remove_view_title_type(&mut self, name: &str) -> bool {
        if !self.annotation_types.view_title.remove(name) {
            return false;
        }
        for v in self.sheets.iter_mut().flat_map(|s| s.views.iter_mut()).filter(|v| v.title_type.as_deref() == Some(name)) {
            v.title_type = None;
        }
        true
    }

    // ---- texts

    pub fn text_types(&self) -> &[TextType] {
        self.annotation_types.text.all()
    }

    /// The type a text holds: the one it names, else the first whose values it has; none (an
    /// own type) when no type has them.
    pub fn text_type_of(&self, view: &str, index: usize) -> Option<&TextType> {
        let note = self.view_notes(view)?.get(index)?;
        match note.ty.as_deref().and_then(|name| self.annotation_types.text.get(name)) {
            Some(held) if held.fits(note) => Some(held),
            _ => self.annotation_types.text.all().iter().find(|t| t.fits(note)),
        }
    }

    /// Gives a text a type: its size, typeface and alignment are the type's.
    pub fn set_note_type(&mut self, view: &str, index: usize, name: &str) -> bool {
        let Some(ty) = self.annotation_types.text.get(name).cloned() else { return false };
        let Some(note) = self.notes_mut(view).and_then(|n| n.get_mut(index)) else { return false };
        (note.size, note.face, note.align, note.ty) = (ty.size, ty.face, ty.align, Some(ty.name));
        true
    }

    /// Takes a text type: in place of the one of its name, else as a new one; the texts that
    /// hold it (by name, or by having its values before) take its values.
    pub fn set_text_type(&mut self, ty: TextType) {
        let before = self.annotation_types.text.get(&ty.name).cloned();
        let held = |n: &Note| n.ty.as_deref() == Some(ty.name.as_str()) || (n.ty.is_none() && before.as_ref().is_some_and(|b| b.fits(n)));
        for notes in self.plans.iter_mut().map(|p| &mut p.notes).chain(self.sections.iter_mut().map(|s| &mut s.notes)) {
            for n in notes.iter_mut().filter(|n| held(n)) {
                (n.size, n.face, n.align, n.ty) = (ty.size, ty.face.clone(), ty.align, Some(ty.name.clone()));
            }
        }
        self.annotation_types.text.set(ty);
    }

    /// The standard text type and the letters the label types have themselves go along with the text
    /// styles they are written by: a height (metres on paper) in `heights` becomes the one beside it,
    /// the first that is it, and with `family` the typeface named first, or none, becomes the
    /// second. A height or a typeface given by hand is none of these and stays, as the letters
    /// of a label type with a text type do. Whether anything changed.
    pub fn follow_text_styles(&mut self, heights: &[(f64, f64)], family: Option<(&str, &str)>) -> bool {
        let size = |size: f64| heights.iter().find(|(was, _)| (was - size).abs() < 1e-9).map_or(size, |(_, now)| *now);
        let face = |face: &crate::typeface::Face| match family {
            Some((was, now)) if face.family.is_empty() || &*face.family == was => crate::typeface::Face { family: now.into(), ..face.clone() },
            _ => face.clone(),
        };
        let standard = &self.text_types()[0];
        let next = TextType { size: size(standard.size), face: face(&standard.face), ..standard.clone() };
        let mut changed = next != *standard;
        if changed {
            self.set_text_type(next);
        }
        for ty in self.label_types().into_iter().filter(|t| t.text_type.is_none()) {
            let next = LabelType { size: size(ty.size), face: face(&ty.face), ..ty.clone() };
            if next != ty {
                self.set_label_type(next);
                changed = true;
            }
        }
        changed
    }

    /// Names a text type otherwise; the texts that hold it follow.
    pub fn rename_text_type(&mut self, from: &str, to: &str) -> bool {
        if !self.annotation_types.text.rename(from, to.trim()) {
            return false;
        }
        for n in self.plans.iter_mut().flat_map(|p| p.notes.iter_mut()).chain(self.sections.iter_mut().flat_map(|s| s.notes.iter_mut())) {
            if n.ty.as_deref() == Some(from) {
                n.ty = Some(to.trim().to_string());
            }
        }
        for ty in self.label_types.iter_mut().filter(|t| t.text_type.as_deref() == Some(from)) {
            ty.text_type = Some(to.trim().to_string());
        }
        true
    }

    /// Removes a text type: the texts that held it keep their values, as an own type.
    pub fn remove_text_type(&mut self, name: &str) -> bool {
        let size = self.annotation_types.text.get(name).map(|t| t.size);
        if !self.annotation_types.text.remove(name) {
            return false;
        }
        for ty in self.label_types.iter_mut().filter(|t| t.text_type.as_deref() == Some(name)) {
            (ty.text_type, ty.face, ty.size) = (None, Default::default(), size.unwrap_or(ty.size));
        }
        for n in self.plans.iter_mut().flat_map(|p| p.notes.iter_mut()).chain(self.sections.iter_mut().flat_map(|s| s.notes.iter_mut())) {
            if n.ty.as_deref() == Some(name) {
                n.ty = None;
            }
        }
        true
    }

    // ---- lines

    pub fn line_types(&self) -> &[LineType] {
        self.annotation_types.line.all()
    }

    /// The name of the type line `index` of a view holds (the standard one when it names none).
    pub fn line_type_of(&self, view: &str, index: usize) -> Option<&LineType> {
        if index >= self.view_lines(view).len() {
            return None;
        }
        let held = self.line_types_of(view).get(index).and_then(|t| t.as_deref());
        held.and_then(|name| self.annotation_types.line.get(name)).or_else(|| self.annotation_types.line.all().first())
    }

    /// The type line `index` of a view names, if any.
    pub(super) fn held_line_type(&self, view: &str, index: usize) -> Option<String> {
        self.line_types_of(view).get(index).cloned().flatten()
    }

    fn line_types_of(&self, view: &str) -> &[Option<String>] {
        if let Some(p) = self.plan(view) {
            return &p.line_types;
        }
        self.section(view).map_or(&[], |s| &s.line_types[..])
    }

    /// Gives the lines that are one thing with line `index` a type.
    pub fn set_line_type(&mut self, view: &str, index: usize, name: &str) -> bool {
        if self.annotation_types.line.get(name).is_none() || index >= self.view_lines(view).len() {
            return false;
        }
        let (run, _) = self.shape_of(view, index);
        let total = self.view_lines(view).len();
        let Some(held) = self.line_types_mut(view) else { return false };
        held.resize(total, None);
        for k in run {
            held[k] = Some(name.to_string());
        }
        true
    }

    pub(super) fn line_types_mut(&mut self, view: &str) -> Option<&mut Vec<Option<String>>> {
        if let Some(p) = self.plans.iter_mut().find(|p| p.path == view) {
            return Some(&mut p.line_types);
        }
        self.sections.iter_mut().find(|s| s.path == view).map(|s| &mut s.line_types)
    }

    pub fn set_line_type_values(&mut self, ty: LineType) {
        self.annotation_types.line.set(ty);
    }

    pub fn rename_line_type(&mut self, from: &str, to: &str) -> bool {
        if !self.annotation_types.line.rename(from, to.trim()) {
            return false;
        }
        for held in self.plans.iter_mut().map(|p| &mut p.line_types).chain(self.sections.iter_mut().map(|s| &mut s.line_types)) {
            for t in held.iter_mut().filter(|t| t.as_deref() == Some(from)) {
                *t = Some(to.trim().to_string());
            }
        }
        true
    }

    /// Removes a line type: the lines that held it hold the standard one.
    pub fn remove_line_type(&mut self, name: &str) -> bool {
        if !self.annotation_types.line.remove(name) {
            return false;
        }
        for held in self.plans.iter_mut().map(|p| &mut p.line_types).chain(self.sections.iter_mut().map(|s| &mut s.line_types)) {
            for t in held.iter_mut().filter(|t| t.as_deref() == Some(name)) {
                *t = None;
            }
        }
        true
    }

    // ---- sections

    pub fn section_types(&self) -> &[SectionType] {
        self.annotation_types.section.all()
    }

    /// The type section `index` of the document holds: the one it names while it has its values,
    /// else the first with its values; none (an own type) when no type has them.
    pub fn section_type_of(&self, index: usize) -> Option<&SectionType> {
        let s = self.sections.get(index)?;
        match s.ty.as_deref().and_then(|name| self.annotation_types.section.get(name)) {
            Some(held) if held.fits(s) => Some(held),
            _ => self.annotation_types.section.all().iter().find(|t| t.fits(s)),
        }
    }

    /// Gives a section a type: its kind, depth and scale are the type's.
    pub fn set_section_type(&mut self, index: usize, name: &str) -> bool {
        let Some(ty) = self.annotation_types.section.get(name).cloned() else { return false };
        let Some(s) = self.sections.get_mut(index) else { return false };
        (s.kind, s.depth, s.scale, s.ty) = (ty.kind, ty.depth, ty.scale, Some(ty.name));
        true
    }

    /// Takes a section type; the sections that hold it (by name, or by its values before) take
    /// its values.
    pub fn set_section_type_values(&mut self, ty: SectionType) {
        let before = self.annotation_types.section.get(&ty.name).cloned();
        for s in self.sections.iter_mut().filter(|s| s.ty.as_deref() == Some(ty.name.as_str()) || (s.ty.is_none() && before.as_ref().is_some_and(|b| b.fits(s)))) {
            (s.kind, s.depth, s.scale, s.ty) = (ty.kind, ty.depth, ty.scale, Some(ty.name.clone()));
        }
        self.annotation_types.section.set(ty);
    }

    pub fn rename_section_type(&mut self, from: &str, to: &str) -> bool {
        if !self.annotation_types.section.rename(from, to.trim()) {
            return false;
        }
        for s in self.sections.iter_mut().filter(|s| s.ty.as_deref() == Some(from)) {
            s.ty = Some(to.trim().to_string());
        }
        true
    }

    pub fn remove_section_type(&mut self, name: &str) -> bool {
        if !self.annotation_types.section.remove(name) {
            return false;
        }
        for s in self.sections.iter_mut().filter(|s| s.ty.as_deref() == Some(name)) {
            s.ty = None;
        }
        true
    }

    // ---- grid lines

    pub fn grid_types(&self) -> &[GridType] {
        self.annotation_types.grid.all()
    }

    /// The type grid line `name` holds: the standard one unless it was given another.
    pub fn grid_type_of(&self, name: &str) -> &GridType {
        let t = &self.annotation_types.grid;
        self.annotation_types.grid_of.get(name).and_then(|ty| t.get(ty)).unwrap_or(&t.all()[0])
    }

    pub fn set_grid_type(&mut self, grid: &str, name: &str) -> bool {
        if self.annotation_types.grid.get(name).is_none() {
            return false;
        }
        if name == STANDARD_TYPE {
            self.annotation_types.grid_of.remove(grid);
        } else {
            self.annotation_types.grid_of.insert(grid.to_string(), name.to_string());
        }
        true
    }

    pub fn set_grid_type_values(&mut self, ty: GridType) {
        self.annotation_types.grid.set(ty);
    }

    pub fn rename_grid_type(&mut self, from: &str, to: &str) -> bool {
        if !self.annotation_types.grid.rename(from, to.trim()) {
            return false;
        }
        for ty in self.annotation_types.grid_of.values_mut().filter(|t| *t == from) {
            *ty = to.trim().to_string();
        }
        true
    }

    pub fn remove_grid_type(&mut self, name: &str) -> bool {
        if !self.annotation_types.grid.remove(name) {
            return false;
        }
        self.annotation_types.grid_of.retain(|_, ty| ty != name);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn document() -> (Document, String, String) {
        let mut model = Model::new(PathBuf::from("house.rvt"), "Revit", Vec::new());
        model.project.levels = vec![("00".to_string(), 0.0)];
        let mut document = Document::from_model(&model);
        let level = document.levels()[0].path.clone();
        let plan = document.add_plan(&level).unwrap();
        let section = document.add_section("Section A", [0.0, 2.0], [8.0, 2.0], 20.0).unwrap();
        (document, plan, section)
    }

    fn nodes(document: &Document) -> Vec<(String, Value)> {
        document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect()
    }

    #[test]
    fn a_file_from_before_the_types_reads_as_it_was_with_the_standard_types() {
        // a literal old form: a text, a section with its own depth, two lines, no types anywhere
        let old = vec![
            ("p1".to_string(), json!({"o3v::view::plan": {"name": "Plan", "kind": "floor", "level": "00", "notes": [{"at": [1.0, 2.0], "text": "Hall", "size": 0.0025}, {"at": [3.0, 2.0], "text": "Big", "size": 0.005, "align": "center"}], "lines": [[[0.0, 0.0], [1.0, 0.0]], [[0.0, 1.0], [1.0, 1.0]]]}})),
            ("s1".to_string(), json!({"o3v::view::section": {"name": "A", "kind": "section", "from": [0.0, 0.0], "to": [4.0, 0.0], "depth": 7.5}})),
        ];
        let mut model = Model::new(PathBuf::from("house.rvt"), "Revit", Vec::new());
        model.project.levels = vec![("00".to_string(), 0.0)];
        let mut document = Document::from_model(&model);
        document.adopt_ifcx(&old);
        assert_eq!(document.text_types().iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), [STANDARD_TYPE]);
        // the text with the usual values is of the standard type; the one with its own is of none
        assert_eq!(document.text_type_of("p1", 0).map(|t| t.name.as_str()), Some(STANDARD_TYPE));
        assert_eq!(document.text_type_of("p1", 1), None);
        // a section whose depth no type has is of none
        assert_eq!(document.section_type_of(0), None);
        // every drawn line and every grid line is of the standard type, unlooked
        assert_eq!(document.line_type_of("p1", 1).map(|t| t.name.as_str()), Some(STANDARD_TYPE));
        assert_eq!(document.grid_type_of("A").name, STANDARD_TYPE);
        assert_eq!((document.grid_type_of("A").bubble, document.grid_type_of("A").extension), (GRID_BUBBLE, GRID_EXTENSION));
        // and written again it says nothing of types
        let written = serde_json::to_string(&document.ifcx_drawing_nodes()).unwrap();
        assert!(!written.contains("annotation_types") && !written.contains("\"type\"") && !written.contains("line_types"), "{written}");
        assert_eq!(document.view_notes("p1").unwrap()[1].size, 0.005, "its values are untouched");
    }

    #[test]
    fn a_text_takes_its_values_from_its_type_and_follows_when_the_type_changes() {
        let (mut document, plan, section) = document();
        assert!(document.add_note(&plan, [1.0, 1.0], "One"));
        assert!(document.add_note(&section, [1.0, 1.0], "Two"));
        let mut head = TextType::standard().named("Head");
        head.size = 0.005;
        head.align = Align::Center;
        document.set_text_type(head.clone());
        assert!(document.set_note_type(&plan, 0, "Head"));
        let note = &document.view_notes(&plan).unwrap()[0];
        assert_eq!((note.size, note.align, note.ty.as_deref()), (0.005, Align::Center, Some("Head")));
        assert_eq!(document.text_type_of(&plan, 0).map(|t| t.name.as_str()), Some("Head"));
        // the type changes: the text that holds it follows, the one of the standard type does not
        head.size = 0.007;
        document.set_text_type(head);
        assert_eq!(document.view_notes(&plan).unwrap()[0].size, 0.007);
        assert_eq!(document.view_notes(&section).unwrap()[0].size, NOTE_HEIGHT);
        // the standard type changes: the text with no type of its own that had its values follows it
        let mut standard = TextType::standard();
        standard.size = 0.003;
        document.set_text_type(standard);
        assert_eq!(document.view_notes(&section).unwrap()[0].size, 0.003);
        // renamed it is held under its new name, removed it leaves its values as an own type
        assert!(document.rename_text_type("Head", "Heading"));
        assert_eq!(document.text_type_of(&plan, 0).map(|t| t.name.as_str()), Some("Heading"));
        assert!(!document.rename_text_type(STANDARD_TYPE, "x") && !document.rename_text_type("Heading", STANDARD_TYPE));
        assert!(document.remove_text_type("Heading") && !document.remove_text_type(STANDARD_TYPE));
        assert_eq!((document.text_type_of(&plan, 0), document.view_notes(&plan).unwrap()[0].size), (None, 0.007));
    }

    #[test]
    fn texts_and_labels_go_along_with_their_text_style_and_what_was_given_by_hand_stays() {
        let (mut document, plan, _) = document();
        assert!(document.add_note(&plan, [1.0, 1.0], "One"));
        document.set_text_type(TextType { size: 0.004, ..TextType::standard().named("Head") });
        let mark = document.label_type("Mark").unwrap();
        document.set_label_type(LabelType { name: "Large".into(), size: 0.006, ..mark.clone() });
        document.set_label_type(LabelType { name: "Headed".into(), text_type: Some("Head".into()), ..mark });
        // nothing to follow: nothing is made the document's own
        let before = document.annotations();
        assert!(!document.follow_text_styles(&[(0.0025, 0.0025), (0.0035, 0.005)], None) && document.annotations_are(&before));
        assert!(document.follow_text_styles(&[(0.0025, 0.003), (0.003, 0.009)], Some(("", "Arial"))));
        let note = |d: &Document| { let n = d.view_notes(&plan).unwrap().last().unwrap(); (n.size, n.face.family.to_string()) };
        let label = |d: &Document, name: &str| d.label_type(name).map(|t| (t.size, t.face.family.to_string())).unwrap();
        assert_eq!((note(&document), label(&document, "Mark")), ((0.003, "Arial".into()), (0.003, "Arial".into())));
        assert_eq!(label(&document, "Large"), (0.006, "Arial".into()), "its own height, the typeface of the rest");
        assert_eq!(label(&document, "Headed"), (0.004, String::new()), "as its text type");
        // a text made now is as the others
        assert!(document.add_note(&plan, [2.0, 1.0], "Two"));
        assert_eq!((note(&document), document.text_type_of(&plan, 1).map(|t| t.name.as_str())), ((0.003, "Arial".into()), Some(STANDARD_TYPE)));
        // another typeface than the style's was given by hand
        assert!(!document.follow_text_styles(&[], Some(("Georgia", "Verdana"))));
        // and the file has it all
        let mut model = Model::new(PathBuf::from("house.rvt"), "Revit", Vec::new());
        model.project.levels = vec![("00".to_string(), 0.0)];
        let mut again = Document::from_model(&model);
        again.adopt_ifcx(&nodes(&document));
        assert_eq!((note(&again), label(&again, "Mark"), label(&again, "Large")), (note(&document), label(&document, "Mark"), label(&document, "Large")));
    }

    #[test]
    fn types_and_what_holds_them_come_back_from_the_file() {
        let (mut document, plan, section) = document();
        assert!(document.add_note(&plan, [1.0, 1.0], "One"));
        document.set_text_type(TextType { size: 0.004, ..TextType::standard().named("Head") });
        assert!(document.set_note_type(&plan, 0, "Head"));
        document.set_line_type_values(LineType { name: "Dashed".into(), style: Some("hidden".into()) });
        assert_eq!(document.add_view_lines(&plan, &[[[0.0, 0.0], [1.0, 0.0]], [[0.0, 1.0], [1.0, 1.0]]]), 2);
        assert!(document.set_line_type(&plan, 1, "Dashed"));
        document.set_section_type_values(SectionType { name: "Detail".into(), kind: SectionKind::Elevation, depth: 3.0, scale: 20.0 });
        assert!(document.set_section_type(0, "Detail"));
        document.set_grid_type_values(GridType { name: "Large".into(), bubble: 6.0, extension: 2.0 });
        assert!(document.set_grid_type("A", "Large"));
        let mut again = Document::from_model(&Model::new(PathBuf::from("house.rvt"), "Revit", Vec::new()));
        again.recognise(&{
            let mut m = Model::new(PathBuf::from("house.rvt"), "Revit", Vec::new());
            m.project.levels = vec![("00".to_string(), 0.0)];
            m
        });
        again.adopt_ifcx(&nodes(&document));
        assert_eq!(again.annotations(), document.annotations());
        assert_eq!(again.line_type_of(&plan, 0).map(|t| t.name.as_str()), Some(STANDARD_TYPE));
        assert_eq!(again.line_type_of(&plan, 1).map(|t| t.name.as_str()), Some("Dashed"));
        assert_eq!(again.section_type_of(0).map(|t| t.name.as_str()), Some("Detail"));
        assert_eq!(again.section(&section).unwrap().kind, SectionKind::Elevation);
        assert_eq!(again.grid_type_of("A").bubble, 6.0);
    }

    #[test]
    fn a_line_type_goes_with_its_lines_when_they_are_removed_or_copied() {
        let (mut document, plan, _) = document();
        document.set_line_type_values(LineType { name: "Dashed".into(), style: None });
        document.add_view_lines(&plan, &[[[0.0, 0.0], [1.0, 0.0]], [[0.0, 1.0], [1.0, 1.0]], [[0.0, 2.0], [1.0, 2.0]]]);
        assert!(document.set_line_type(&plan, 1, "Dashed"));
        assert!(document.remove_view_line(&plan, 0));
        assert_eq!(document.line_type_of(&plan, 0).map(|t| t.name.as_str()), Some("Dashed"), "the second line is the first now");
        assert_eq!(document.line_type_of(&plan, 1).map(|t| t.name.as_str()), Some(STANDARD_TYPE));
        let copied = document.map_view_lines(&plan, 0..1, true, &|p| [p[0], p[1] + 5.0]).unwrap();
        assert_eq!(document.line_type_of(&plan, copied.start).map(|t| t.name.as_str()), Some("Dashed"), "a copy holds the type");
        assert!(document.remove_line_type("Dashed"));
        assert_eq!(document.line_type_of(&plan, 0).map(|t| t.name.as_str()), Some(STANDARD_TYPE));
    }

    #[test]
    fn the_history_snapshot_covers_the_marks_and_the_types() {
        let (mut document, plan, _) = document();
        assert!(document.add_note(&plan, [1.0, 1.0], "One"));
        let before = document.annotations();
        assert!(document.annotations_are(&before));
        document.set_text_type(TextType { size: 0.004, ..TextType::standard().named("Head") });
        assert!(document.set_note_type(&plan, 0, "Head"));
        assert!(!document.annotations_are(&before));
        let after = document.annotations();
        document.set_annotations(&before);
        assert!(document.annotations_are(&before));
        assert_eq!(document.view_notes(&plan).unwrap()[0].size, NOTE_HEIGHT);
        document.set_annotations(&after);
        assert!(document.annotations_are(&after));
        assert_eq!(document.view_notes(&plan).unwrap()[0].ty.as_deref(), Some("Head"));
    }
}
