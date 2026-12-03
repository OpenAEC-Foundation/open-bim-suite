use super::*;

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
    /// A fixed text ("d=").
    Text(String),
}

impl LabelField {
    /// The fields that read the element (a fixed text reads nothing).
    pub const ALL: [LabelField; 9] = [Self::Name, Self::Class, Self::Profile, Self::Grade, Self::Mark, Self::Level, Self::Length, Self::Height, Self::Thickness];

    /// How the file names it: its word, a fixed text as `text:` and the text.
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
            Self::Text(text) => format!("text:{text}"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        if let Some(text) = key.strip_prefix("text:") {
            return Some(Self::Text(text.to_string()));
        }
        Self::ALL.into_iter().find(|f| f.key() == key)
    }
}

/// How a kind of label looks and what it says: its fields in order with what stands between
/// them, a prefix and a suffix, how large its letters are, whether it has a frame, whether it
/// has a leader to its element, and whether it stands along a linear element (above its line)
/// or beside the element's place.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelType {
    pub name: String,
    pub fields: Vec<LabelField>,
    pub separator: String,
    pub prefix: String,
    pub suffix: String,
    /// The height of its letters on paper (metres).
    pub size: f64,
    pub frame: bool,
    pub leader: bool,
    pub along: bool,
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

    /// The label types a document has before it is given others.
    pub fn defaults() -> Vec<LabelType> {
        let t = |name: &str, fields: &[LabelField], along: bool, frame: bool| LabelType {
            name: name.into(), fields: fields.to_vec(), separator: " ".into(), prefix: String::new(), suffix: String::new(), size: NOTE_HEIGHT, frame, leader: false, along,
        };
        vec![
            t("Profile", &[LabelField::Profile, LabelField::Grade], true, false),
            t("Name and level", &[LabelField::Name, LabelField::Level], false, false),
            t("Mark", &[LabelField::Mark], false, true),
        ]
    }

    pub(super) fn to_ifcx(&self) -> Value {
        json!({"name": self.name, "fields": self.fields.iter().map(LabelField::key).collect::<Vec<_>>(), "separator": self.separator, "prefix": self.prefix, "suffix": self.suffix,
            "size": self.size, "frame": self.frame, "leader": self.leader, "along": self.along})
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
            frame: flag("frame"),
            leader: flag("leader"),
            along: flag("along"),
        })
    }
}

/// A label on a view: it holds on to one element and says what its type asks of it, so it
/// follows the element when that moves or changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// The id of the modelled element it labels.
    pub element: u64,
    /// The name of its [`LabelType`].
    pub ty: String,
    /// How far it was moved from where its type puts it (model metres, x and y).
    pub offset: [f64; 2],
    /// How it was turned (radians), when it was; else the way its type puts it.
    pub angle: Option<f64>,
    /// Whether it was given a leader (or had that taken off), when it was; else as its type has it.
    pub leader: Option<bool>,
    /// What it said when its element was last seen: what a label whose element is gone keeps saying.
    pub last: String,
}

impl Label {
    pub(super) fn to_ifcx(&self) -> Value {
        let mut v = json!({"element": self.element, "type": self.ty, "last": self.last});
        if self.offset != [0.0, 0.0] {
            v["offset"] = json!(self.offset);
        }
        if let Some(a) = self.angle {
            v["angle"] = a.into();
        }
        if let Some(l) = self.leader {
            v["leader"] = l.into();
        }
        v
    }

    pub(super) fn from_ifcx(v: &Value) -> Option<Self> {
        let pair = |v: Option<&Value>| Some([v?.get(0)?.as_f64()?, v?.get(1)?.as_f64()?]).filter(|p| p.iter().all(|x| x.is_finite()));
        Some(Self {
            element: v.get("element")?.as_u64()?,
            ty: v.get("type")?.as_str()?.to_string(),
            offset: pair(v.get("offset")).unwrap_or([0.0, 0.0]),
            angle: v.get("angle").and_then(Value::as_f64).filter(|a| a.is_finite()),
            leader: v.get("leader").and_then(Value::as_bool),
            last: v.get("last").and_then(Value::as_str).unwrap_or_default().to_string(),
        })
    }
}

impl Document {
    /// The label types: those the document has, and the defaults it has not given another of the
    /// same name.
    pub fn label_types(&self) -> Vec<LabelType> {
        let mut all = self.label_types.clone();
        all.extend(LabelType::defaults().into_iter().filter(|d| !self.label_types.iter().any(|t| t.name == d.name)));
        all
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

    /// The labels of a floor plan.
    pub fn view_labels(&self, view: &str) -> &[Label] {
        self.plan(view).map_or(&[], |p| &p.labels[..])
    }

    /// Labels `element` on floor plan `view` with the label type `ty`; false when there is no such
    /// plan or type, or the element already has a label of that type there.
    pub fn add_label(&mut self, view: &str, element: u64, ty: &str) -> bool {
        if self.label_type(ty).is_none() {
            return false;
        }
        let Some(plan) = self.plans.iter_mut().find(|p| p.path == view) else { return false };
        if plan.labels.iter().any(|l| l.element == element && l.ty == ty) {
            return false;
        }
        plan.labels.push(Label { element, ty: ty.into(), offset: [0.0, 0.0], angle: None, leader: None, last: String::new() });
        true
    }

    /// Takes label `index` off floor plan `view`.
    pub fn remove_label(&mut self, view: &str, index: usize) -> bool {
        let Some(plan) = self.plans.iter_mut().find(|p| p.path == view) else { return false };
        if index >= plan.labels.len() {
            return false;
        }
        plan.labels.remove(index);
        true
    }

    /// Adds to what every floor plan says and draws by itself (after [`Self::set_plan_tags`]) what
    /// its labels say and draw: `of` makes that for a plan, and may change its labels.
    pub fn add_plan_label_tags(&mut self, mut of: impl FnMut(&mut PlanView) -> (Vec<Note>, Vec<[[f64; 2]; 2]>)) {
        for p in &mut self.plans {
            if p.labels.is_empty() {
                continue;
            }
            let (notes, lines) = of(p);
            p.tags.extend(notes);
            p.symbols.extend(lines);
        }
    }

    /// The labels of a floor plan, to change.
    pub fn view_labels_mut(&mut self, view: &str) -> Option<&mut Vec<Label>> {
        self.plans.iter_mut().find(|p| p.path == view).map(|p| &mut p.labels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_type_says_its_fields_between_a_prefix_and_a_suffix_and_leaves_out_what_is_missing() {
        let ty = LabelType { name: "T".into(), fields: vec![LabelField::Profile, LabelField::Grade, LabelField::Mark], separator: " / ".into(), prefix: "<".into(), suffix: ">".into(), size: NOTE_HEIGHT, frame: false, leader: false, along: true };
        let said = ty.text(|f| match f {
            LabelField::Profile => Some("HEA 200".into()),
            LabelField::Grade => Some("S235".into()),
            _ => None,
        });
        assert_eq!(said, "<HEA 200 / S235>");
        assert_eq!(ty.text(|_| None), "", "nothing to say, nothing said");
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
        {
            let l = &mut doc.view_labels_mut(&plan).unwrap()[0];
            l.offset = [0.5, -0.25];
            l.angle = Some(1.5);
            l.leader = Some(true);
            l.last = "HEA 200 S235".into();
        }
        doc.set_label_type(LabelType { name: "Mark".into(), fields: vec![LabelField::Mark, LabelField::Level], separator: "-".into(), prefix: "(".into(), suffix: ")".into(), size: 0.003, frame: true, leader: true, along: false });
        let nodes: Vec<(String, Value)> = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        let mut back = Document::default();
        back.add_level("Level 1", 0.0).expect("a level");
        back.adopt_ifcx(&nodes);
        assert_eq!(back.view_labels(&plan), doc.view_labels(&plan));
        assert_eq!(back.label_type("Mark"), doc.label_type("Mark"), "the document's type wins over the default");
        assert_eq!(back.label_type("Profile"), LabelType::defaults().into_iter().find(|t| t.name == "Profile"));
    }
}
