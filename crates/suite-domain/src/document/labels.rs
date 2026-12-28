use super::*;
use bim_library::annotate::{Frame, Place};

/// What a label shows of its element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelField {
    /// The element's name (its type name).
    Name,
    /// Its IFC class, as "IfcBeam".
    Class,
    /// The profile of a bar-like member: "HEA 200".
    Profile,
    /// The strength class of what it is made of.
    Grade,
    /// Its issued mark (a pile's), else nothing.
    Mark,
    /// The name of its level.
    Level,
    /// Its length, in metres.
    Length,
    /// Its height, in metres.
    Height,
    /// Its thickness, in millimetres.
    Thickness,
    /// Its nets with their mark in the bending schedule, then what stands at its foot and over
    /// its head, each on a line of its own.
    Reinforcement,
    /// What something cast in is called in a list: "M30".
    Designation,
    /// Its NL-SfB code.
    Code,
    /// What it is made of.
    Material,
    /// The area of a wall, a floor or a roof, in square metres.
    Area,
    /// The top of steel of a steel member, against the project zero.
    TopOfSteel,
    /// A property of it, by its name.
    Property(String),
    /// A fixed text ("d=").
    Text(String),
}

impl LabelField {
    /// The fields that read the element (a fixed text reads nothing).
    pub const ALL: [LabelField; 15] = [
        Self::Name, Self::Class, Self::Profile, Self::Grade, Self::Mark, Self::Level, Self::Length, Self::Height, Self::Thickness, Self::Reinforcement, Self::Designation, Self::Code, Self::Material, Self::Area, Self::TopOfSteel,
    ];

    /// How the file names it: its word, a fixed text as `text:` and the text, a property as
    /// `property:` and its name.
    pub fn key(&self) -> String {
        match self {
            Self::Name => "name".into(),
            Self::Class => "class".into(),
            Self::Profile => "profile".into(),
            Self::Grade => "grade".into(),
            Self::Mark => "mark".into(),
            Self::Level => "level".into(),
            Self::Length => "length".into(),
            Self::Height => "height".into(),
            Self::Thickness => "thickness".into(),
            Self::Reinforcement => "reinforcement".into(),
            Self::Designation => "designation".into(),
            Self::Code => "code".into(),
            Self::Material => "material".into(),
            Self::Area => "area".into(),
            Self::TopOfSteel => "top-of-steel".into(),
            Self::Property(name) => format!("property:{name}"),
            Self::Text(text) => format!("text:{text}"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        if let Some(text) = key.strip_prefix("text:") {
            return Some(Self::Text(text.to_string()));
        }
        if let Some(name) = key.strip_prefix("property:").filter(|name| !name.trim().is_empty()) {
            return Some(Self::Property(name.to_string()));
        }
        Self::ALL.into_iter().find(|f| f.key() == key)
    }
}

/// How a kind of label looks and what it says: its fields in order with what stands between
/// them, a prefix and a suffix, how large its letters are, what is drawn round it, whether it
/// has a leader to its element, and where it stands by its element until it is moved.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelType {
    pub name: String,
    pub fields: Vec<LabelField>,
    pub separator: String,
    pub prefix: String,
    pub suffix: String,
    /// The height of its letters on paper (metres).
    pub size: f64,
    /// The text type its letters are of, by name: its height and its typeface are that one's.
    pub text_type: Option<String>,
    /// The typeface of its letters: its text type's, else its own.
    pub face: crate::typeface::Face,
    pub frame: Frame,
    pub leader: bool,
    pub place: Place,
}

impl LabelType {
    /// What the label says when `value` gives the fields; a field without a value is left out,
    /// and a label with no value at all says nothing.
    pub fn text(&self, value: impl Fn(LabelField) -> Option<String>) -> String {
        let parts: Vec<String> = self.fields.iter().filter_map(|f| value(f.clone())).filter(|v| !v.is_empty()).collect();
        if parts.is_empty() {
            return String::new();
        }
        format!("{}{}{}", self.prefix, parts.join(&self.separator), self.suffix)
    }

    /// The label types an assembly drawing says its reinforcement and its cast-in items with.
    pub const REINFORCEMENT: &'static str = "Reinforcement";
    pub const CAST_IN: &'static str = "Cast-in";
    /// The label type a room is labelled with when the one chosen says nothing of it.
    pub const ROOM: &'static str = "Room";

    /// The label types a document has before it is given others.
    pub fn defaults() -> Vec<LabelType> {
        let t = |name: &str, fields: &[LabelField], along: bool, frame: bool| LabelType {
            name: name.into(), fields: fields.to_vec(), separator: " ".into(), prefix: String::new(), suffix: String::new(), size: NOTE_HEIGHT, text_type: None, face: Default::default(),
            frame: if frame { Frame::Rectangle } else { Frame::None }, leader: false, place: if along { Place::Along } else { Place::Above },
        };
        vec![
            t("Profile", &[LabelField::Profile, LabelField::Grade, LabelField::TopOfSteel], true, false),
            t("Name and level", &[LabelField::Name, LabelField::Level], false, false),
            t("Mark", &[LabelField::Mark], false, true),
            t(Self::REINFORCEMENT, &[LabelField::Reinforcement], true, false),
            t(Self::CAST_IN, &[LabelField::Designation], false, false),
            LabelType { separator: "\n".into(), place: Place::Centre, ..t(Self::ROOM, &[LabelField::Name, LabelField::Area], false, false) },
        ]
    }

    pub(super) fn to_ifcx(&self) -> Value {
        // (whether it has a frame and stands along its element is what older versions read)
        let mut v = json!({"name": self.name, "fields": self.fields.iter().map(LabelField::key).collect::<Vec<_>>(), "separator": self.separator, "prefix": self.prefix, "suffix": self.suffix,
            "size": self.size, "frame": self.frame != Frame::None, "shape": self.frame, "leader": self.leader, "along": self.place == Place::Along, "place": self.place});
        if let Some(name) = &self.text_type {
            v["textType"] = json!(name);
        }
        if let Some(font) = self.face.to_json() {
            v["font"] = font;
        }
        v
    }

    pub(super) fn from_ifcx(v: &Value) -> Option<Self> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let name = text("name");
        (!name.trim().is_empty()).then(|| Self {
            name,
            fields: v.get("fields").and_then(Value::as_array).into_iter().flatten().filter_map(|f| LabelField::from_key(f.as_str()?)).collect(),
            separator: text("separator"),
            prefix: text("prefix"),
            suffix: text("suffix"),
            size: v.get("size").and_then(Value::as_f64).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(NOTE_HEIGHT),
            text_type: v.get("textType").and_then(Value::as_str).map(str::to_string),
            face: crate::typeface::Face::from_json(v.get("font")),
            frame: v.get("shape").and_then(|s| serde_json::from_value(s.clone()).ok()).unwrap_or(if flag("frame") { Frame::Rectangle } else { Frame::None }),
            leader: flag("leader"),
            place: v.get("place").and_then(|s| serde_json::from_value(s.clone()).ok()).unwrap_or(if flag("along") { Place::Along } else { Place::Above }),
        })
    }
}

/// A label on a view: it holds on to one element and says what its type asks of it, so it
/// follows the element when that moves or changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// The id of the modelled element it labels; of an element that was read (`read`), its id in
    /// the models as they are shown now.
    pub element: u64,
    /// The element of a model that was read (an IFC or Revit file), when it labels such a one.
    pub read: Option<ReadElement>,
    /// A point in the room, when it labels one: a room follows from the walls and is no element.
    pub room: Option<[f64; 2]>,
    /// The name of its [`LabelType`].
    pub ty: String,
    /// How far it was moved from where its type puts it (model metres, x and y).
    pub offset: [f64; 2],
    /// How it was turned (radians), when it was; else the way its type puts it.
    pub angle: Option<f64>,
    /// Whether it was given a leader (or had that taken off), when it was; else as its type has it.
    pub leader: Option<bool>,
    /// Where its leader ends, from the place of its element (model metres), when it was pulled off
    /// that; else it ends there.
    pub tip: Option<[f64; 2]>,
    /// Where its element stands on the view.
    pub stands: Stands,
    /// What it said when its element was last seen: what a label whose element is gone keeps saying.
    pub last: String,
    /// The key of the rule of a drawing set that placed it; none: it was placed by hand.
    pub rule: Option<String>,
    /// How far the rules moved it off its element's place so that it reads well (model metres),
    /// apart from `offset`, which is the user's own.
    pub nudge: [f64; 2],
}

/// Where the element of a label stood on its view when that was last said. It is worked out from
/// the model, so it is not saved and two labels never differ by it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stands(pub Option<[f64; 2]>);

impl PartialEq for Stands {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// How a view follows a drawing set: which set, and when its rules are applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AnnotateMode {
    /// Again after every change of the model.
    Auto,
    /// Only when the user asks.
    #[default]
    Manual,
    /// At the next change, then by hand from then on.
    Once,
}

impl AnnotateMode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Once => "once",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Auto, Self::Manual, Self::Once].into_iter().find(|m| m.key() == key)
    }
}

/// The drawing set a view follows, and what the user took off by hand: a label the rules placed
/// and the user deleted is not placed again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ViewAnnotation {
    /// The key of the drawing set of the library; none: the view follows none.
    pub set: Option<String>,
    pub mode: AnnotateMode,
    /// The labels the user deleted: the element and the name of the label type.
    pub dismissed: Vec<(u64, String)>,
}

/// What the labels of a view say and draw.
#[derive(Debug, Clone, Default)]
pub struct LabelsSaid {
    pub notes: Vec<Note>,
    /// Their frames and leaders.
    pub lines: Vec<[[f64; 2]; 2]>,
    /// Which label (its place among the view's) each of those texts is of.
    pub whose: Vec<(usize, usize)>,
}

impl Label {
    /// Whether the user changed it by hand (moved, turned, or gave it a leader): what the rules
    /// then leave as it is.
    pub fn touched(&self) -> bool {
        self.rule.is_none() || self.offset != [0.0, 0.0] || self.angle.is_some() || self.leader.is_some()
    }
}

/// How a label of a rule that the user took off a room is written among what was dismissed: its
/// type and a point in the room, which is no element.
fn dismissed_room(ty: &str, at: [f64; 2]) -> String {
    format!("{ty} @ {:.3} {:.3}", at[0], at[1])
}

/// The type and the point [`dismissed_room`] wrote.
fn room_dismissed(what: &str) -> Option<(&str, [f64; 2])> {
    let (ty, at) = what.rsplit_once(" @ ")?;
    let (x, y) = at.split_once(' ')?;
    Some((ty, [x.parse().ok()?, y.parse().ok()?]))
}

/// An element of a model that was read from a file: the file's name and the element's id in it,
/// which stay the same whichever other models are shown with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadElement {
    pub model: String,
    pub source: u64,
}

impl Label {
    /// What stands for its element in the label of a room.
    pub const NO_ELEMENT: u64 = u64::MAX;

    /// The label of `element` as type `ty` puts it.
    fn new(element: u64, ty: &str) -> Self {
        Self { element, read: None, room: None, ty: ty.into(), offset: [0.0, 0.0], angle: None, leader: None, tip: None, stands: Stands::default(), last: String::new(), rule: None, nudge: [0.0, 0.0] }
    }

    pub(super) fn to_ifcx(&self) -> Value {
        let mut v = json!({"element": self.element, "type": self.ty, "last": self.last});
        if let Some(read) = &self.read {
            v["read"] = json!({"model": read.model, "source": read.source});
        }
        if let Some(at) = self.room {
            v["room"] = json!(at);
        }
        if self.offset != [0.0, 0.0] {
            v["offset"] = json!(self.offset);
        }
        if let Some(a) = self.angle {
            v["angle"] = a.into();
        }
        if let Some(l) = self.leader {
            v["leader"] = l.into();
        }
        if let Some(tip) = self.tip {
            v["tip"] = json!(tip);
        }
        if let Some(rule) = &self.rule {
            v["rule"] = rule.clone().into();
        }
        if self.nudge != [0.0, 0.0] {
            v["nudge"] = json!(self.nudge);
        }
        v
    }

    pub(super) fn from_ifcx(v: &Value) -> Option<Self> {
        let pair = |v: Option<&Value>| Some([v?.get(0)?.as_f64()?, v?.get(1)?.as_f64()?]).filter(|p| p.iter().all(|x| x.is_finite()));
        Some(Self {
            element: v.get("element")?.as_u64()?,
            read: v.get("read").and_then(|r| Some(ReadElement { model: r.get("model")?.as_str()?.to_string(), source: r.get("source")?.as_u64()? })),
            room: pair(v.get("room")),
            ty: v.get("type")?.as_str()?.to_string(),
            offset: pair(v.get("offset")).unwrap_or([0.0, 0.0]),
            angle: v.get("angle").and_then(Value::as_f64).filter(|a| a.is_finite()),
            leader: v.get("leader").and_then(Value::as_bool),
            tip: pair(v.get("tip")),
            stands: Stands::default(),
            last: v.get("last").and_then(Value::as_str).unwrap_or_default().to_string(),
            rule: v.get("rule").and_then(Value::as_str).map(str::to_string),
            nudge: pair(v.get("nudge")).unwrap_or([0.0, 0.0]),
        })
    }
}

impl Document {
    /// The label types: those the document has, and the defaults it has not given another of the
    /// same name.
    pub fn label_types(&self) -> Vec<LabelType> {
        let mut all = self.label_types.clone();
        all.extend(LabelType::defaults().into_iter().filter(|d| !self.label_types.iter().any(|t| t.name == d.name)));
        for ty in &mut all {
            if let Some(of) = ty.text_type.as_ref().and_then(|name| self.text_types().iter().find(|t| t.name == *name)) {
                (ty.size, ty.face) = (of.size, of.face.clone());
            }
        }
        all
    }

    /// Names label type `from` otherwise; its labels follow. False for an empty name, or one
    /// another type has.
    pub fn rename_label_type(&mut self, from: &str, to: &str) -> bool {
        let to = to.trim();
        let Some(mut ty) = self.label_type(from).filter(|_| !to.is_empty() && self.label_type(to).is_none()) else { return false };
        ty.name = to.to_string();
        match self.label_types.iter().position(|t| t.name == from) {
            Some(k) => self.label_types[k] = ty,
            None => self.label_types.push(ty),
        }
        for label in self.plans.iter_mut().flat_map(|p| &mut p.labels).chain(self.sections.iter_mut().flat_map(|s| &mut s.labels)).filter(|l| l.ty == from) {
            label.ty = to.to_string();
        }
        true
    }

    pub fn label_type(&self, name: &str) -> Option<LabelType> {
        self.label_types().into_iter().find(|t| t.name == name)
    }

    /// Makes a label type of the document, or changes the one of its name.
    pub fn set_label_type(&mut self, ty: LabelType) {
        match self.label_types.iter().position(|t| t.name == ty.name) {
            Some(k) => self.label_types[k] = ty,
            None => self.label_types.push(ty),
        }
    }

    /// The labels of a floor plan, a section or an elevation.
    pub fn view_labels(&self, view: &str) -> &[Label] {
        self.plan(view).map(|p| &p.labels[..]).or_else(|| self.section(view).map(|s| &s.labels[..])).unwrap_or(&[])
    }

    /// Every label there is, with the path of the view it is on.
    pub fn all_labels(&self) -> impl Iterator<Item = (&str, &Label)> {
        let plans = self.plans.iter().flat_map(|p| p.labels.iter().map(move |l| (p.path.as_str(), l)));
        plans.chain(self.sections.iter().flat_map(|s| s.labels.iter().map(move |l| (s.path.as_str(), l))))
    }

    /// Whether elements can be labelled on view `view`: a floor plan, a section or an elevation,
    /// not an isometric view.
    pub fn takes_labels(&self, view: &str) -> bool {
        self.plan(view).is_some() || self.section(view).is_some_and(|s| !s.is_isometric())
    }

    /// Labels `element` on view `view` with the label type `ty`; false when there is no such
    /// view or type, or the element already has a label of that type there.
    pub fn add_label(&mut self, view: &str, element: u64, ty: &str) -> bool {
        if self.label_type(ty).is_none() {
            return false;
        }
        let Some(labels) = self.view_labels_mut(view) else { return false };
        if labels.iter().any(|l| l.read.is_none() && l.room.is_none() && l.element == element && l.ty == ty) {
            return false;
        }
        labels.push(Label::new(element, ty));
        true
    }

    /// Labels the room that holds point `at` on floor plan `view`, or in a section that cuts it (a
    /// point of its drawing), with label type `ty`; false when there is no such view or type. (Whether the room has one already takes its outline: the
    /// caller sees to that.)
    pub fn add_room_label(&mut self, view: &str, at: [f64; 2], ty: &str) -> bool {
        if self.label_type(ty).is_none() || self.plan(view).is_none() && !self.section(view).is_some_and(|s| s.cuts_rooms()) {
            return false;
        }
        let Some(labels) = self.view_labels_mut(view) else { return false };
        labels.push(Label { room: Some(at), ..Label::new(Label::NO_ELEMENT, ty) });
        true
    }

    /// Labels the read element `read` (`element` in the models as shown) on floor plan `view`
    /// with label type `ty`; false when there is no such plan or type, or it has such a label
    /// there already.
    pub fn add_read_label(&mut self, view: &str, element: u64, read: ReadElement, ty: &str) -> bool {
        if self.label_type(ty).is_none() {
            return false;
        }
        let Some(labels) = self.view_labels_mut(view) else { return false };
        if labels.iter().any(|l| l.read.as_ref() == Some(&read) && l.ty == ty) {
            return false;
        }
        labels.push(Label { read: Some(read), ..Label::new(element, ty) });
        true
    }

    /// Labels `element` on floor plan `view` as rule `rule` of a drawing set says; false when
    /// there is no such plan or type, the element has such a label there already, or the user
    /// took that label off before.
    pub fn add_rule_label(&mut self, view: &str, element: u64, ty: &str, rule: &str) -> bool {
        if self.view_annotation(view).dismissed.iter().any(|(e, t)| *e == element && t == ty) || !self.add_label(view, element, ty) {
            return false;
        }
        if let Some(label) = self.view_labels_mut(view).and_then(|l| l.last_mut()) {
            label.rule = Some(rule.to_string());
        }
        true
    }

    /// Labels the room that holds point `at` on floor plan `view` as rule `rule` of a drawing set
    /// says; false when there is no such plan or type, or the user took that label off the room
    /// before. `inside`: whether a point lies in the room.
    pub fn add_room_rule_label(&mut self, view: &str, at: [f64; 2], ty: &str, rule: &str, inside: &dyn Fn([f64; 2]) -> bool) -> bool {
        let off = self.view_annotation(view).dismissed.iter().filter(|(e, _)| *e == Label::NO_ELEMENT).any(|(_, what)| room_dismissed(what).is_some_and(|(of, at)| of == ty && inside(at)));
        if off || !self.add_room_label(view, at, ty) {
            return false;
        }
        if let Some(label) = self.view_labels_mut(view).and_then(|l| l.last_mut()) {
            label.rule = Some(rule.to_string());
        }
        true
    }

    /// The drawing set a floor plan follows and what was taken off it; the default for a plan
    /// that follows none.
    pub fn view_annotation(&self, view: &str) -> ViewAnnotation {
        let Some(presentation) = self.plan(view).map(|p| &p.presentation).or_else(|| self.section(view).map(|s| &s.presentation)) else { return ViewAnnotation::default() };
        let a = &presentation["annotation"];
        ViewAnnotation {
            set: a["set"].as_str().map(str::to_string),
            mode: a["mode"].as_str().and_then(AnnotateMode::from_key).unwrap_or_default(),
            dismissed: a["dismissed"].as_array().into_iter().flatten().filter_map(|d| Some((d.get(0)?.as_u64()?, d.get(1)?.as_str()?.to_string()))).collect(),
        }
    }

    /// Sets the drawing set a floor plan, a section or an elevation follows; false when there is no such view.
    pub fn set_view_annotation(&mut self, view: &str, annotation: &ViewAnnotation) -> bool {
        let plan = self.plans.iter_mut().find(|p| p.path == view).map(|p| &mut p.presentation);
        let Some(presentation) = plan.or_else(|| self.sections.iter_mut().find(|s| s.path == view).map(|s| &mut s.presentation)) else { return false };
        if annotation == &ViewAnnotation::default() {
            if let Some(obj) = presentation.as_object_mut() {
                obj.remove("annotation");
            }
            return true;
        }
        let mut a = json!({"mode": annotation.mode.key()});
        if let Some(set) = &annotation.set {
            a["set"] = set.clone().into();
        }
        if !annotation.dismissed.is_empty() {
            a["dismissed"] = annotation.dismissed.iter().map(|(e, t)| json!([e, t])).collect();
        }
        presentation["annotation"] = a;
        true
    }

    /// Takes label `index` off view `view`.
    pub fn remove_label(&mut self, view: &str, index: usize) -> bool {
        let Some(labels) = self.view_labels_mut(view).filter(|l| index < l.len()) else { return false };
        let gone = labels.remove(index);
        // a label the rules placed stays off: the next application does not bring it back
        if gone.rule.is_some() {
            let mut annotation = self.view_annotation(view);
            annotation.dismissed.push(match gone.room {
                Some(at) => (Label::NO_ELEMENT, dismissed_room(&gone.ty, at)),
                None => (gone.element, gone.ty),
            });
            self.set_view_annotation(view, &annotation);
        }
        true
    }

    /// Adds to what every view says and draws by itself (after [`Self::set_plan_tags`] and
    /// [`Self::set_section_marks`]) what its labels say and draw: `of` makes that of the path, the
    /// scale and the labels of a view, and may change its labels.
    pub fn add_label_tags(&mut self, mut of: impl FnMut(&str, f64, &mut Vec<Label>) -> LabelsSaid) {
        let taken = |said: LabelsSaid, tags: &mut Vec<Note>, targets: &mut Vec<(usize, TagTarget)>, lines: &mut Vec<[[f64; 2]; 2]>| {
            targets.extend(said.whose.into_iter().map(|(note, label)| (tags.len() + note, TagTarget::Label(label))));
            tags.extend(said.notes);
            lines.extend(said.lines);
        };
        for p in self.plans.iter_mut().filter(|p| !p.labels.is_empty()) {
            let said = of(&p.path, p.scale, &mut p.labels);
            taken(said, &mut p.tags, &mut p.tag_targets, &mut p.symbols);
        }
        for s in self.sections.iter_mut().filter(|s| !s.labels.is_empty()) {
            let said = of(&s.path, s.scale, &mut s.labels);
            taken(said, &mut s.own.tags, &mut s.own.tag_targets, &mut s.own.symbols);
        }
    }

    /// Which label of view `view` text `index` of it is, counted over its own texts and then
    /// what is tagged on it, as they are picked; `None` for any other text.
    pub fn label_of_text(&self, view: &str, index: usize) -> Option<usize> {
        let (notes, targets, labels) = match self.plan(view) {
            Some(p) => (p.notes.len(), &p.tag_targets, p.labels.len()),
            None => self.section(view).map(|s| (s.notes.len(), &s.own.tag_targets, s.labels.len()))?,
        };
        let tag = index.checked_sub(notes)?;
        targets.iter().find_map(|(k, target)| match target {
            TagTarget::Label(label) if *k == tag && *label < labels => Some(*label),
            _ => None,
        })
    }

    /// The labels of a floor plan, a section or an elevation, to change.
    pub fn view_labels_mut(&mut self, view: &str) -> Option<&mut Vec<Label>> {
        match self.plans.iter_mut().find(|p| p.path == view) {
            Some(p) => Some(&mut p.labels),
            None => self.sections.iter_mut().find(|s| s.path == view).map(|s| &mut s.labels),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_type_says_its_fields_between_a_prefix_and_a_suffix_and_leaves_out_what_is_missing() {
        let ty = LabelType { name: "T".into(), fields: vec![LabelField::Profile, LabelField::Grade, LabelField::Mark], separator: " / ".into(), prefix: "<".into(), suffix: ">".into(), size: NOTE_HEIGHT, text_type: None, face: Default::default(), frame: Frame::None, leader: false, place: Place::Along };
        let said = ty.text(|f| match f {
            LabelField::Profile => Some("HEA 200".into()),
            LabelField::Grade => Some("S235".into()),
            _ => None,
        });
        assert_eq!(said, "<HEA 200 / S235>");
        assert_eq!(ty.text(|_| None), "", "nothing to say, nothing said");
    }

    #[test]
    fn the_first_label_of_a_member_says_how_high_its_steel_reaches_where_it_is_steel() {
        let ty = Document::default().label_type("Profile").expect("a document starts with it");
        let said = |top: Option<&str>| ty.text(|f| match f {
            LabelField::Profile => Some("HEA 200".into()),
            LabelField::Grade => Some("S355".into()),
            LabelField::TopOfSteel => top.map(str::to_string),
            _ => None,
        });
        assert_eq!((said(Some("+3.100")).as_str(), said(None).as_str()), ("HEA 200 S355 +3.100", "HEA 200 S355"));
    }

    #[test]
    fn a_label_a_rule_placed_is_marked_and_taken_off_it_stays_off() {
        let mut doc = Document::default();
        doc.add_level("Level 1", 0.0).expect("a level");
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).expect("a plan");
        assert!(doc.add_rule_label(&plan, 7, "Profile", "beams"));
        assert_eq!(doc.view_labels(&plan)[0].rule.as_deref(), Some("beams"));
        assert!(!doc.view_labels(&plan)[0].touched(), "a rule's label as placed is nobody's work yet");
        doc.view_labels_mut(&plan).unwrap()[0].offset = [0.5, 0.0];
        assert!(doc.view_labels(&plan)[0].touched(), "moved by hand");
        // deleted by hand: the rule does not bring it back
        assert!(doc.remove_label(&plan, 0));
        assert!(!doc.add_rule_label(&plan, 7, "Profile", "beams"));
        assert_eq!(doc.view_annotation(&plan).dismissed, [(7, "Profile".to_string())]);
        // a label made by hand is the user's
        assert!(doc.add_label(&plan, 7, "Profile"));
        assert!(doc.view_labels(&plan)[0].touched());
    }

    #[test]
    fn the_drawing_set_a_view_follows_and_what_was_taken_off_come_back_from_the_file() {
        let mut doc = Document::default();
        doc.add_level("Level 1", 0.0).expect("a level");
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).expect("a plan");
        assert_eq!(doc.view_annotation(&plan), ViewAnnotation::default());
        let follows = ViewAnnotation { set: Some("structural-plan-100".into()), mode: AnnotateMode::Once, dismissed: vec![(3, "Mark".into())] };
        assert!(doc.set_view_annotation(&plan, &follows));
        assert!(doc.add_rule_label(&plan, 8, "Profile", "beams"));
        doc.view_labels_mut(&plan).unwrap()[0].nudge = [0.0, 0.25];
        let nodes: Vec<(String, Value)> = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        let mut back = Document::default();
        back.add_level("Level 1", 0.0).expect("a level");
        back.adopt_ifcx(&nodes);
        assert_eq!(back.view_annotation(&plan), follows);
        assert_eq!(back.view_labels(&plan), doc.view_labels(&plan));
        // following none leaves nothing in the file
        assert!(doc.set_view_annotation(&plan, &ViewAnnotation::default()));
        assert_eq!(doc.view_annotation(&plan), ViewAnnotation::default());
    }

    #[test]
    fn labels_and_their_types_come_back_from_the_file() {
        let mut doc = Document::default();
        doc.add_level("Level 1", 0.0).expect("a level");
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).expect("a plan");
        assert!(doc.add_label(&plan, 7, "Profile"));
        assert!(!doc.add_label(&plan, 7, "Profile"), "once per element and type");
        assert!(!doc.add_label(&plan, 7, "Nonesuch"));
        assert!(!doc.add_room_label(&plan, [2.0, 1.5], "Nonesuch"));
        assert!(doc.add_room_label(&plan, [2.0, 1.5], LabelType::ROOM));
        {
            let l = &mut doc.view_labels_mut(&plan).unwrap()[0];
            l.offset = [0.5, -0.25];
            l.angle = Some(1.5);
            l.leader = Some(true);
            l.tip = Some([0.2, 0.1]);
            l.last = "HEA 200 S235".into();
        }
        doc.set_label_type(LabelType { name: "Mark".into(), fields: vec![LabelField::Mark, LabelField::Level], separator: "-".into(), prefix: "(".into(), suffix: ")".into(), size: 0.003, text_type: None, face: Default::default(), frame: Frame::Hexagon, leader: true, place: Place::Left });
        let nodes: Vec<(String, Value)> = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        let mut back = Document::default();
        back.add_level("Level 1", 0.0).expect("a level");
        back.adopt_ifcx(&nodes);
        assert_eq!(back.view_labels(&plan), doc.view_labels(&plan));
        assert_eq!(back.label_type("Mark"), doc.label_type("Mark"), "the document's type wins over the default");
        assert_eq!(back.label_type("Profile"), LabelType::defaults().into_iter().find(|t| t.name == "Profile"));
    }

    #[test]
    fn a_label_type_has_the_letters_of_its_text_type_and_goes_with_its_name() {
        use crate::typeface::Face;
        let mut doc = Document::default();
        let head = |mm: f64| TextType { name: "Head".into(), size: mm / 1000.0, face: Face { family: "Arial".into(), bold: true, ..Default::default() }, align: Align::Center };
        doc.set_text_type(head(5.0));
        let mark = doc.label_type("Mark").unwrap();
        doc.set_label_type(LabelType { text_type: Some("Head".into()), ..mark });
        let letters = |doc: &Document| doc.label_type("Mark").map(|t| (t.size, t.face.family.to_string(), t.face.bold)).unwrap();
        assert_eq!(letters(&doc), (0.005, "Arial".into(), true));
        // it changes with it, also under another name, and that is in the file
        doc.set_text_type(head(7.0));
        assert!(doc.rename_text_type("Head", "Large"));
        assert_eq!((letters(&doc).0, doc.label_type("Mark").unwrap().text_type.as_deref()), (0.007, Some("Large")));
        let nodes: Vec<(String, Value)> = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        let mut back = Document::default();
        back.adopt_ifcx(&nodes);
        assert_eq!(letters(&back), letters(&doc));
        // without the text type it keeps its height, in the usual letters
        assert!(doc.remove_text_type("Large"));
        let left = doc.label_type("Mark").unwrap();
        assert_eq!((left.size, left.text_type, left.face), (0.007, None, Face::default()));
    }
}
