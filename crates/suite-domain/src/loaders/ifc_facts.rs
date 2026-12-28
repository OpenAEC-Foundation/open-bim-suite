//! What an IFC file says of its elements besides their shape: their attributes, type, property
//! sets, quantities, classifications and what they are part of. Read in one pass over the
//! records; every text is kept once, as a file repeats the same names and values for thousands
//! of elements.

use std::collections::HashMap;
use std::sync::Arc;

/// What a group of facts is about: the facets an information requirement asks by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facet {
    Attributes,
    Type,
    PropertySet,
    Quantities,
    Classification,
    /// What it is made of: one material, or the layers of its build-up.
    Material,
    PartOf,
}

/// Facts of an element that belong together: a property set by its name, its type, and so on.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub facet: Facet,
    /// The name of a set; empty for the facets there is one of.
    pub name: String,
    pub rows: Vec<(String, String)>,
}

type Text = u32;
type Row = (Text, Text);

#[derive(Debug, Default)]
struct Set {
    name: Text,
    quantities: bool,
    members: Vec<u32>,
}

/// What a record of a material says: its name, a layer, a set of layers, profiles or parts, or
/// how such a set is used.
#[derive(Debug)]
enum Made {
    Of(Text),
    Layer { of: Option<u32>, thickness: Text },
    /// A profile of a section or a part of an element: its own name and its material.
    Part { name: Text, of: Option<u32> },
    Set { name: Text, members: Vec<u32> },
    Use(u32),
}

/// How an object is part of a group, a system or a zone.
const IN_GROUP: &str = "Group";
/// The way a part is in a spatial element besides the one that holds it: a spatial zone, or the
/// other storeys a shaft runs through.
const REFERENCED: &str = "Referenced in";

/// The facts of every object of a file, by the ids of its records.
#[derive(Debug, Default)]
pub struct IfcFacts {
    texts: Vec<Arc<str>>,
    /// The properties and quantities: name and value.
    values: HashMap<u32, Row>,
    sets: HashMap<u32, Set>,
    /// The sets of an object or a type.
    sets_of: HashMap<u32, Vec<u32>>,
    /// The attributes of an object or a type, its class first.
    attributes: HashMap<u32, Vec<Row>>,
    type_of: HashMap<u32, u32>,
    classes: HashMap<u32, Row>,
    classes_of: HashMap<u32, Vec<u32>>,
    /// The code alone of a class that has one: `21.11` of `21.11 Outer walls`.
    codes: HashMap<u32, Text>,
    /// Where a class that says so is described: its address on the web, mostly.
    locations: HashMap<u32, Text>,
    materials: HashMap<u32, Made>,
    material_of: HashMap<u32, Vec<u32>>,
    /// What an object is part of: how, and the record.
    part_of: HashMap<u32, Vec<Row>>,
    /// The properties stand by themselves, without the names of the sets IFC has them in.
    without_sets: bool,
    /// The IFC type of the value of a property or quantity that says one (`IFCBOOLEAN`,
    /// `IFCLENGTHMEASURE`), or of the quantity itself (`IFCQUANTITYAREA`); a label has none.
    kinds: HashMap<u32, Text>,
    /// The GlobalIds of the project, the sites, the buildings and the storeys, in file order.
    spatial: Vec<(u32, Text)>,
    /// The element each opening is in, and what stands in it.
    voids: HashMap<u32, u32>,
    fills: HashMap<u32, u32>,
    /// Metres per unit of length of the file, and square and cubic metres per unit of its areas
    /// and volumes where it has them in units of the SI.
    scale: f64,
    area_scale: Option<f64>,
    volume_scale: Option<f64>,
}

/// How an object is part of another, for [`Given::part_of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Of an assembly, a building or a project.
    Assembly,
    /// Standing in a space, on a storey, ...
    Contained,
    /// Of a group, a system or a zone.
    Group,
}

/// The facts of a file that is no IFC-SPF, given one by one by its reader. The reader numbers the
/// elements, from below; what is no element (a type, a system) has a number of [`Given::number`].
pub struct Given {
    facts: IfcFacts,
    texts: Texts,
    last: u32,
}

impl Default for Given {
    fn default() -> Self {
        let mut texts = Texts::default();
        texts.of("");
        Given { facts: IfcFacts { without_sets: true, scale: 1.0, ..IfcFacts::default() }, texts, last: u32::MAX }
    }
}

impl Given {
    /// A number no element has.
    pub fn number(&mut self) -> u32 {
        self.last -= 1;
        self.last
    }

    /// The attributes of an object: its class first (`Class`), then its `Name` and the rest.
    pub fn object<'a>(&mut self, id: u32, rows: impl IntoIterator<Item = (&'a str, &'a str)>) {
        let rows = rows.into_iter().filter(|(_, said)| !said.trim().is_empty()).map(|(key, said)| (self.texts.of(key), self.texts.of(said))).collect();
        self.facts.attributes.insert(id, rows);
    }

    pub fn of_type(&mut self, id: u32, kind: u32) {
        self.facts.type_of.insert(id, kind);
    }

    /// The class of a classification an object has: its code and its name, or one of them.
    pub fn class(&mut self, id: u32, Class { system, code, name, uri }: &Class) {
        let row = (self.texts.of(system), self.texts.of(format!("{code} {name}").trim()));
        let number = self.number();
        self.facts.classes.insert(number, row);
        if !code.is_empty() {
            self.facts.codes.insert(number, self.texts.of(code));
        }
        if !uri.is_empty() {
            self.facts.locations.insert(number, self.texts.of(uri));
        }
        self.facts.classes_of.entry(id).or_default().push(number);
    }

    pub fn material(&mut self, id: u32, name: &str) {
        let made = Made::Of(self.texts.of(name));
        let number = self.number();
        self.facts.materials.insert(number, made);
        self.facts.material_of.entry(id).or_default().push(number);
    }

    /// The layers an object is made of, in order: the material of each and its thickness in metres.
    pub fn layers(&mut self, id: u32, name: &str, layers: &[(String, f64)]) {
        let mut members = Vec::new();
        for (material, thickness) in layers {
            let of = (!material.trim().is_empty()).then(|| self.number());
            if let Some(of) = of {
                self.facts.materials.insert(of, Made::Of(self.texts.of(material)));
            }
            let number = self.number();
            self.facts.materials.insert(number, Made::Layer { of, thickness: self.texts.of(&format!("{thickness} m")) });
            members.push(number);
        }
        let number = self.number();
        self.facts.materials.insert(number, Made::Set { name: self.texts.of(name), members });
        self.facts.material_of.entry(id).or_default().push(number);
    }

    pub fn part_of(&mut self, id: u32, how: Part, whole: u32) {
        let how = self.texts.of(match how {
            Part::Assembly => "Assembly",
            Part::Contained => "Contained in",
            Part::Group => IN_GROUP,
        });
        self.facts.part_of.entry(id).or_default().push((how, whole));
    }

    /// The facts given; none when there are none.
    pub fn finish(mut self) -> Option<IfcFacts> {
        self.facts.texts = self.texts.all;
        (!self.facts.is_empty()).then_some(self.facts)
    }
}

/// A property or a quantity of a set: its name, what it says and the IFC type of its value
/// (empty for a label).
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub name: String,
    pub value: String,
    pub kind: String,
}

/// A class of a classification: the system, its code and its name, and where it is described
/// (`Location` in IFC); empty where the file gives none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Class {
    pub system: String,
    pub code: String,
    pub name: String,
    pub uri: String,
}

/// The texts met so far, each with its number.
#[derive(Default)]
struct Texts {
    all: Vec<Arc<str>>,
    known: HashMap<Arc<str>, Text>,
}

impl Texts {
    fn of(&mut self, text: &str) -> Text {
        if let Some(&n) = self.known.get(text) {
            return n;
        }
        let kept: Arc<str> = text.into();
        let n = self.all.len() as Text;
        self.all.push(kept.clone());
        self.known.insert(kept, n);
        n
    }
}

/// The arguments of a record, split at its commas outside brackets and texts.
fn arguments(record: &str) -> Vec<&str> {
    let (Some(open), Some(close)) = (record.find('('), record.rfind(')')) else { return Vec::new() };
    split(record.get(open + 1..close).unwrap_or(""))
}

fn split(list: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut quoted, mut from) = (0i32, false, 0);
    // every sign that counts here is one byte, so the parts are cut between whole characters
    for (i, b) in list.bytes().enumerate() {
        match b {
            b'\'' => quoted = !quoted,
            b'(' if !quoted => depth += 1,
            b')' if !quoted => depth -= 1,
            b',' if !quoted && depth == 0 => {
                out.push(list[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(list[from..].trim());
    out
}

fn reference(argument: &str) -> Option<u32> {
    argument.strip_prefix('#')?.trim().parse().ok()
}

fn references(argument: Option<&&str>) -> Vec<u32> {
    let Some(list) = argument else { return Vec::new() };
    match list.strip_prefix('(').and_then(|l| l.strip_suffix(')')) {
        Some(inner) => inner.split(',').filter_map(|r| reference(r.trim())).collect(),
        None => reference(list).into_iter().collect(),
    }
}

/// A value as it reads: `IFCLABEL('REI 60')` is `REI 60`, `IFCBOOLEAN(.T.)` is `true`, a length
/// with the unit of the file after it; a list its values with commas. None for what is not given.
fn value(argument: &str, length: &str) -> Option<String> {
    let argument = argument.trim();
    if let Some(inner) = argument.strip_prefix('(').and_then(|l| l.strip_suffix(')')) {
        let said: Vec<String> = split(inner).into_iter().filter_map(|v| value(v, length)).collect();
        return (!said.is_empty()).then(|| said.join(", "));
    }
    let (kind, inner) = match (argument.find('('), argument.ends_with(')')) {
        (Some(open), true) if open > 0 && argument[..open].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') => (&argument[..open], argument[open + 1..argument.len() - 1].trim()),
        _ => ("", argument),
    };
    let said = match inner {
        "" | "$" | "*" => return None,
        ".T." => "true".to_string(),
        ".F." => "false".to_string(),
        ".U." => "unknown".to_string(),
        text if text.len() >= 2 && text.starts_with('\'') && text.ends_with('\'') => ifc_lite_core::decode_ifc_string(&text[1..text.len() - 1].replace("''", "'")).trim().to_string(),
        other => match other.parse::<f64>() {
            Ok(n) if other.bytes().all(|b| b.is_ascii_digit() || b == b'-') => (n as i64).to_string(),
            // six decimals are finer than any measure, without the noise of the last bits
            Ok(n) => {
                let short = format!("{n:.6}");
                let short = crate::document::without_zeros(&short);
                if n != 0.0 && matches!(short, "0" | "-0") { format!("{n:e}") } else { short.to_string() }
            }
            Err(_) => other.trim_matches('.').to_string(),
        },
    };
    if said.is_empty() {
        return None;
    }
    let measured = kind.to_ascii_uppercase().ends_with("LENGTHMEASURE") && !length.is_empty();
    Some(if measured { format!("{said} {length}") } else { said })
}

impl IfcFacts {
    /// Reads the facts of `content`, a STEP file whose lengths are `scale` metres.
    pub fn read(content: &[u8], scale: f64) -> IfcFacts {
        let length = match scale {
            s if (s - 1.0).abs() < 1e-9 => "m",
            s if (s - 0.001).abs() < 1e-9 => "mm",
            s if (s - 0.01).abs() < 1e-9 => "cm",
            s if (s - 0.3048).abs() < 1e-6 => "ft",
            s if (s - 0.0254).abs() < 1e-6 => "in",
            _ => "",
        };
        let mut texts = Texts::default();
        let mut out = IfcFacts { scale, ..IfcFacts::default() };
        // the classification systems, which a reference names after its own record as often as before
        let mut systems: HashMap<u32, String> = HashMap::new();
        let mut sources: Vec<(u32, u32)> = Vec::new();
        // whether a class met is one of what has an identity
        let mut with_identity: HashMap<String, bool> = HashMap::new();
        let mut scanner = ifc_lite_core::EntityScanner::new(content);
        while let Some((id, keyword, start, end)) = scanner.next_entity() {
            let kind = keyword.to_ascii_uppercase();
            let relation = kind.starts_with("IFCREL");
            let property = kind.starts_with("IFCPROPERTY") || kind.starts_with("IFCQUANTITY") || kind == "IFCCOMPLEXPROPERTY" || kind == "IFCPHYSICALCOMPLEXQUANTITY";
            let known = relation || property || matches!(kind.as_str(), "IFCSIUNIT" | "IFCELEMENTQUANTITY" | "IFCCLASSIFICATIONREFERENCE" | "IFCCLASSIFICATION") || kind.starts_with("IFCMATERIAL");
            let bytes = &content[start..end];
            // anything else that counts has an identity: a text of 22 letters first. Where that is
            // no good, or not there, its class says that it should have one
            let counts = known || rooted(bytes) || opens_with_text(bytes) && match with_identity.get(&kind) {
                Some(&counts) => counts,
                None => *with_identity.entry(kind.clone()).or_insert(ifc_lite_core::IfcType::from_str(&kind).is_subtype_of(ifc_lite_core::IfcType::IfcRoot)),
            };
            if !counts {
                continue;
            }
            let record = String::from_utf8_lossy(bytes);
            let args = arguments(&record);
            let text = |k: usize| args.get(k).and_then(|a| value(a, "")).filter(|v| !v.is_empty());
            match kind.as_str() {
                "IFCPROPERTYSET" => {
                    let name = texts.of(&text(2).unwrap_or_default());
                    out.sets.insert(id, Set { name, quantities: false, members: references(args.get(4)) });
                }
                "IFCELEMENTQUANTITY" => {
                    let name = texts.of(&text(2).unwrap_or_default());
                    out.sets.insert(id, Set { name, quantities: true, members: references(args.get(5)) });
                }
                "IFCSIUNIT" => {
                    let prefix = match args.get(2).map(|p| p.trim_matches('.')) {
                        Some("MILLI") => 1e-3,
                        Some("CENTI") => 1e-2,
                        Some("DECI") => 1e-1,
                        Some("$") => 1.0,
                        _ => continue,
                    };
                    match args.get(3).map(|n| n.trim_matches('.')) {
                        Some("SQUARE_METRE") => out.area_scale = out.area_scale.or(Some(f64::powi(prefix, 2))),
                        Some("CUBIC_METRE") => out.volume_scale = out.volume_scale.or(Some(f64::powi(prefix, 3))),
                        _ => {}
                    }
                }
                "IFCRELVOIDSELEMENT" | "IFCRELFILLSELEMENT" => {
                    if let (Some(a), Some(b)) = (args.get(4).and_then(|a| reference(a)), args.get(5).and_then(|a| reference(a))) {
                        if kind == "IFCRELVOIDSELEMENT" { out.voids.insert(b, a) } else { out.fills.insert(a, b) };
                    }
                }
                "IFCCLASSIFICATION" => {
                    systems.insert(id, text(3).unwrap_or_default());
                }
                "IFCCLASSIFICATIONREFERENCE" => {
                    let said: Vec<String> = [text(1), text(2)].into_iter().flatten().collect();
                    out.classes.insert(id, (0, texts.of(&said.join(" "))));
                    if let Some(code) = text(1) {
                        out.codes.insert(id, texts.of(&code));
                    }
                    if let Some(uri) = text(0) {
                        out.locations.insert(id, texts.of(&uri));
                    }
                    if let Some(source) = args.get(3).and_then(|a| reference(a)) {
                        sources.push((id, source));
                    }
                }
                "IFCRELDEFINESBYPROPERTIES" => {
                    // (IFC4 allows a set of sets there)
                    let sets = references(args.get(5));
                    for object in references(args.get(4)) {
                        out.sets_of.entry(object).or_default().extend(&sets);
                    }
                }
                "IFCRELDEFINESBYTYPE" => {
                    if let Some(of) = args.get(5).and_then(|a| reference(a)) {
                        out.type_of.extend(references(args.get(4)).into_iter().map(|object| (object, of)));
                    }
                }
                "IFCRELASSOCIATESCLASSIFICATION" => {
                    if let Some(class) = args.get(5).and_then(|a| reference(a)) {
                        for object in references(args.get(4)) {
                            out.classes_of.entry(object).or_default().push(class);
                        }
                    }
                }
                "IFCRELASSOCIATESMATERIAL" => {
                    if let Some(material) = args.get(5).and_then(|a| reference(a)) {
                        for object in references(args.get(4)) {
                            out.material_of.entry(object).or_default().push(material);
                        }
                    }
                }
                _ if kind.starts_with("IFCMATERIAL") => {
                    let of = |k: usize| args.get(k).and_then(|a| reference(a));
                    let mut name = |k: usize| texts.of(&text(k).unwrap_or_default());
                    let made = match kind.as_str() {
                        "IFCMATERIAL" => Some(Made::Of(name(0))),
                        "IFCMATERIALLIST" => Some(Made::Set { name: name(usize::MAX), members: references(args.first()) }),
                        "IFCMATERIALLAYER" | "IFCMATERIALLAYERWITHOFFSETS" => {
                            // (a thickness is a length without saying so)
                            let thickness = args.get(1).and_then(|a| value(a, "")).map(|v| if length.is_empty() { v } else { format!("{v} {length}") });
                            Some(Made::Layer { of: of(0), thickness: texts.of(&thickness.unwrap_or_default()) })
                        }
                        "IFCMATERIALLAYERSET" => Some(Made::Set { name: name(1), members: references(args.first()) }),
                        "IFCMATERIALPROFILE" | "IFCMATERIALPROFILEWITHOFFSETS" | "IFCMATERIALCONSTITUENT" => Some(Made::Part { name: name(0), of: of(2) }),
                        "IFCMATERIALPROFILESET" | "IFCMATERIALCONSTITUENTSET" => Some(Made::Set { name: name(0), members: references(args.get(2)) }),
                        "IFCMATERIALLAYERSETUSAGE" | "IFCMATERIALPROFILESETUSAGE" | "IFCMATERIALPROFILESETUSAGETAPERING" => of(0).map(Made::Use),
                        _ => None,
                    };
                    if let Some(made) = made {
                        out.materials.insert(id, made);
                    }
                }
                "IFCRELAGGREGATES" | "IFCRELNESTS" | "IFCRELCONTAINEDINSPATIALSTRUCTURE" | "IFCRELREFERENCEDINSPATIALSTRUCTURE" | "IFCRELASSIGNSTOGROUP" | "IFCRELASSIGNSTOGROUPBYFACTOR" => {
                    let (how, whole, parts) = match kind.as_str() {
                        "IFCRELAGGREGATES" => ("Assembly", 4, 5),
                        "IFCRELNESTS" => ("Nested in", 4, 5),
                        "IFCRELCONTAINEDINSPATIALSTRUCTURE" => ("Contained in", 5, 4),
                        "IFCRELREFERENCEDINSPATIALSTRUCTURE" => (REFERENCED, 5, 4),
                        _ => (IN_GROUP, 6, 4),
                    };
                    if let Some(whole) = args.get(whole).and_then(|a| reference(a)) {
                        let how = texts.of(how);
                        for part in references(args.get(parts)) {
                            out.part_of.entry(part).or_default().push((how, whole));
                        }
                    }
                }
                _ if relation => {}
                _ if property => {
                    let said = match kind.as_str() {
                        "IFCPROPERTYBOUNDEDVALUE" => {
                            let (upper, lower) = (args.get(2).and_then(|a| value(a, length)), args.get(3).and_then(|a| value(a, length)));
                            match (lower, upper) {
                                (Some(lower), Some(upper)) => Some(format!("{lower} - {upper}")),
                                (Some(lower), None) => Some(format!("≥ {lower}")),
                                (None, upper) => upper.map(|upper| format!("≤ {upper}")),
                            }
                        }
                        // a quantity's value is its fourth argument, a length without saying so
                        "IFCQUANTITYLENGTH" => args.get(3).and_then(|a| value(a, "")).map(|v| if length.is_empty() { v } else { format!("{v} {length}") }),
                        quantity if quantity.starts_with("IFCQUANTITY") => args.get(3).and_then(|a| value(a, length)),
                        "IFCPROPERTYSINGLEVALUE" | "IFCPROPERTYENUMERATEDVALUE" | "IFCPROPERTYLISTVALUE" => args.get(2).and_then(|a| value(a, length)),
                        _ => None,
                    };
                    if let (Some(name), Some(said)) = (text(0), said) {
                        let given = match kind.as_str() {
                            "IFCPROPERTYSINGLEVALUE" => args.get(2).and_then(|a| a.split_once('(')).map(|(k, _)| k.trim().to_ascii_uppercase()),
                            quantity if quantity.starts_with("IFCQUANTITY") => Some(kind.clone()),
                            _ => None,
                        };
                        if let Some(given) = given.filter(|k| !matches!(k.as_str(), "" | "IFCLABEL" | "IFCTEXT")) {
                            out.kinds.insert(id, texts.of(&given));
                        }
                        let row = (texts.of(&name), texts.of(&said));
                        out.values.insert(id, row);
                    }
                }
                _ => {
                    let is_type = kind.ends_with("TYPE") || kind.ends_with("STYLE");
                    let class = proper(keyword);
                    let mut rows = vec![(texts.of("Class"), texts.of(&class))];
                    let mut give = |key: &str, said: Option<String>| {
                        if let Some(said) = said {
                            rows.push((texts.of(key), texts.of(&said)));
                        }
                    };
                    give("Name", text(2));
                    give("Description", text(3));
                    if is_type {
                        give("Tag", text(7));
                        give("ElementType", text(8));
                        out.sets_of.entry(id).or_default().extend(references(args.get(5)));
                    } else {
                        give("ObjectType", text(4));
                        let spatial = matches!(kind.as_str(), "IFCSITE" | "IFCBUILDING" | "IFCBUILDINGSTOREY" | "IFCSPACE" | "IFCSPATIALZONE");
                        give(if spatial { "LongName" } else { "Tag" }, text(7).or_else(|| (kind == "IFCZONE").then(|| text(5)).flatten()));
                    }
                    // the kind within its class: the last choice among its own attributes
                    // (a door, a window, a pile and a bar say more of themselves after it)
                    let mut choices = args.iter().skip(8).filter(|a| a.len() > 2 && a.starts_with('.') && a.ends_with('.') && !matches!(**a, ".T." | ".F." | ".U."));
                    let first = ["IFCDOOR", "IFCWINDOW", "IFCPILE", "IFCREINFORCINGBAR"].iter().any(|c| kind.starts_with(c)) && !kind.ends_with("STYLE");
                    let kind_at = if first { choices.next() } else { choices.last() };
                    give("PredefinedType", kind_at.map(|a| a.trim_matches('.').to_string()).filter(|_| !matches!(kind.as_str(), "IFCSITE" | "IFCBUILDING" | "IFCBUILDINGSTOREY")));
                    if matches!(kind.as_str(), "IFCPROJECT" | "IFCSITE" | "IFCBUILDING" | "IFCBUILDINGSTOREY") {
                        out.spatial.push((id, texts.of(&text(0).unwrap_or_default())));
                    }
                    out.attributes.insert(id, rows);
                }
            }
        }
        for (class, source) in sources {
            // a reference may hang under another reference: the system is at the end
            let system = systems.get(&source).cloned().unwrap_or_default();
            if let Some(row) = out.classes.get_mut(&class) {
                row.0 = texts.of(if system.is_empty() { "Classification" } else { &system });
            }
        }
        let unnamed = texts.of("Classification");
        for row in out.classes.values_mut().filter(|row| row.0 == 0) {
            row.0 = unnamed;
        }
        for (id, name) in systems {
            out.classes.entry(id).or_insert_with(|| (unnamed, texts.of(&name)));
        }
        out.texts = texts.all;
        out
    }

    fn said(&self, row: &Row) -> (String, String) {
        let text = |n: Text| self.texts.get(n as usize).map(|t| t.to_string()).unwrap_or_default();
        (text(row.0), text(row.1))
    }

    fn attribute(&self, id: u32, key: &str) -> Option<String> {
        self.attributes.get(&id)?.iter().map(|row| self.said(row)).find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// The facts of the record `id`, the attributes first. What it says itself goes before what
    /// its type says of the same property.
    pub fn of(&self, id: u32) -> Vec<Facts> {
        let mut out = Vec::new();
        let mut give = |facet: Facet, name: String, rows: Vec<(String, String)>| {
            if !rows.is_empty() {
                out.push(Facts { facet, name, rows });
            }
        };
        let rows = |id: u32| self.attributes.get(&id).into_iter().flatten().map(|row| self.said(row)).collect::<Vec<_>>();
        give(Facet::Attributes, String::new(), rows(id));
        let of_type = self.type_of.get(&id).copied();
        give(Facet::Type, String::new(), of_type.map(rows).unwrap_or_default());
        // the sets of the element, then those of its type: one of the same name adds what is missing
        let mut sets: Vec<Facts> = Vec::new();
        for set in std::iter::once(id).chain(of_type).filter_map(|of| self.sets_of.get(&of)).flatten().filter_map(|set| self.sets.get(set)) {
            let facet = if set.quantities { Facet::Quantities } else { Facet::PropertySet };
            let name = self.texts[set.name as usize].to_string();
            let found = match sets.iter().position(|s| s.facet == facet && s.name == name) {
                Some(k) => &mut sets[k],
                None => {
                    sets.push(Facts { facet, name, rows: Vec::new() });
                    sets.last_mut().unwrap()
                }
            };
            for (key, value) in set.members.iter().filter_map(|m| self.values.get(m)).map(|row| self.said(row)) {
                if !found.rows.iter().any(|(k, _)| *k == key) {
                    found.rows.push((key, value));
                }
            }
        }
        sets.retain(|s| !s.rows.is_empty());
        sets.sort_by_key(|s| s.facet == Facet::Quantities);
        for set in sets {
            give(set.facet, set.name, set.rows);
        }
        give(Facet::Classification, String::new(), self.classes_of(id));
        // its own materials, else those of its type
        if let Some(materials) = self.material_of.get(&id).or_else(|| self.material_of.get(&of_type?)) {
            for (name, rows) in materials.iter().map(|m| self.made_of(*m)) {
                give(Facet::Material, name, rows);
            }
        }
        // up through what holds it: its assembly, its storey, the building, and its groups
        let mut parts: Vec<(String, String)> = Vec::new();
        let mut at = vec![id];
        let mut seen = vec![id];
        while let Some(part) = at.pop() {
            for (how, whole) in self.part_of.get(&part).into_iter().flatten() {
                if seen.contains(whole) {
                    continue;
                }
                seen.push(*whole);
                at.push(*whole);
                let class = self.attribute(*whole, "Class").unwrap_or_default();
                let name = self.attribute(*whole, "Name").or_else(|| self.attribute(*whole, "LongName")).unwrap_or_else(|| format!("#{whole}"));
                let how = self.texts[*how as usize].to_string();
                parts.push((if class.is_empty() { how } else { class }, name));
            }
        }
        give(Facet::PartOf, String::new(), parts);
        out
    }

    /// What material record `id` says: the name of the set and a row for each layer or part.
    fn made_of(&self, id: u32) -> (String, Vec<(String, String)>) {
        let text = |n: Text| self.texts.get(n as usize).map(|t| t.to_string()).unwrap_or_default();
        let material = |id: Option<u32>| match id.and_then(|id| self.materials.get(&id)) {
            Some(Made::Of(name)) => text(*name),
            _ => String::new(),
        };
        let mut at = id;
        if let Some(Made::Use(set)) = self.materials.get(&at) {
            at = *set;
        }
        let one = |id: u32, n: usize| -> Option<(String, String)> {
            let joined = |parts: [String; 2]| parts.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            let (key, said) = match self.materials.get(&id)? {
                Made::Of(name) => (format!("Material {n}"), text(*name)),
                Made::Layer { of, thickness } => (format!("Layer {n}"), joined([material(*of), text(*thickness)])),
                Made::Part { name, of } => (Some(text(*name)).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("Material {n}")), material(*of)),
                Made::Set { .. } | Made::Use(_) => return None,
            };
            (!said.is_empty()).then_some((key, said))
        };
        match self.materials.get(&at) {
            Some(Made::Set { name, members }) => (text(*name), members.iter().enumerate().filter_map(|(k, m)| one(*m, k + 1)).collect()),
            Some(Made::Of(name)) if !text(*name).is_empty() => (String::new(), vec![("Material".into(), text(*name))]),
            _ => (String::new(), one(at, 1).into_iter().collect()),
        }
    }

    /// The name of the building storey the record `id` is on, itself or by what holds it.
    pub fn storey_of(&self, id: u32) -> Option<String> {
        let (mut at, mut seen) = (vec![id], vec![id]);
        while let Some(part) = at.pop() {
            for (how, whole) in self.part_of.get(&part).into_iter().flatten() {
                // (it stands on the storey that holds it, not on one it only passes)
                if seen.contains(whole) || &*self.texts[*how as usize] == REFERENCED {
                    continue;
                }
                seen.push(*whole);
                at.push(*whole);
                if self.attribute(*whole, "Class").is_some_and(|class| class.eq_ignore_ascii_case("IfcBuildingStorey")) {
                    return Some(self.attribute(*whole, "Name").or_else(|| self.attribute(*whole, "LongName")).unwrap_or_else(|| format!("#{whole}")));
                }
            }
        }
        None
    }

    /// The names of the groups, systems and zones (spatial zones too) the record `id` is in, itself or by what holds
    /// it (the zone of the space it stands in).
    pub fn groups_of(&self, id: u32) -> Vec<String> {
        let mut groups: Vec<String> = Vec::new();
        let (mut at, mut seen) = (vec![id], vec![id]);
        while let Some(part) = at.pop() {
            for (how, whole) in self.part_of.get(&part).into_iter().flatten() {
                if seen.contains(whole) {
                    continue;
                }
                seen.push(*whole);
                at.push(*whole);
                let zone = || self.attribute(*whole, "Class").is_some_and(|class| class == "IfcSpatialZone");
                if &*self.texts[*how as usize] == IN_GROUP || zone() {
                    let name = self.attribute(*whole, "Name").or_else(|| self.attribute(*whole, "LongName")).unwrap_or_else(|| format!("#{whole}"));
                    if !groups.contains(&name) {
                        groups.push(name);
                    }
                }
            }
        }
        groups.sort_unstable();
        groups
    }

    /// The GlobalIds of the records of `class` (the project, a site, a building, a storey) in the
    /// order of the file, each with the number of its record.
    pub fn spatial_ids(&self, class: &str) -> Vec<(u32, String)> {
        self.spatial.iter().filter(|(id, _)| self.attribute(*id, "Class").is_some_and(|c| c.eq_ignore_ascii_case(class))).map(|(id, guid)| (*id, self.texts[*guid as usize].to_string())).collect()
    }

    /// The property sets and quantities of the record `id` itself, not those of its type, by the
    /// numbers of their records: elements may share one.
    pub fn sets_of(&self, id: u32) -> &[u32] {
        self.sets_of.get(&id).map_or(&[], Vec::as_slice)
    }

    /// What the set of record `id` is: its name, whether it holds quantities, and what it says.
    pub fn set(&self, id: u32) -> Option<(String, bool, Vec<Said>)> {
        let text = |n: &Text| self.texts[*n as usize].to_string();
        let said = |m: &u32| self.values.get(m).map(|(name, value)| Said { name: text(name), value: text(value), kind: self.kinds.get(m).map(text).unwrap_or_default() });
        self.sets.get(&id).map(|set| (text(&set.name), set.quantities, set.members.iter().filter_map(said).collect()))
    }

    /// The record of the type of `id`.
    pub fn type_of(&self, id: u32) -> Option<u32> {
        self.type_of.get(&id).copied()
    }

    /// The element the opening `id` is in, and what stands in it.
    pub fn opening(&self, id: u32) -> (Option<u32>, Option<u32>) {
        (self.voids.get(&id).copied(), self.fills.get(&id).copied())
    }

    /// Metres, square metres and cubic metres per unit of the file; no area or volume where the
    /// file does not have them in units of the SI.
    pub fn scales(&self) -> (f64, Option<f64>, Option<f64>) {
        (self.scale, self.area_scale, self.volume_scale)
    }

    /// The classes the file gives the record `id` or its type: the system and the class (its code
    /// and name). Asked for many elements at once by rules, so without the rest of [`Self::of`].
    pub fn classes_of(&self, id: u32) -> Vec<(String, String)> {
        let mut classes: Vec<(String, String)> = Vec::new();
        for class in std::iter::once(id).chain(self.type_of.get(&id).copied()).filter_map(|of| self.classes_of.get(&of)).flatten().filter_map(|class| self.classes.get(class)).map(|row| self.said(row)) {
            if !classes.contains(&class) {
                classes.push(class);
            }
        }
        classes
    }

    /// Those classes with the code of each apart from its name, and where it is described.
    pub fn codes_of(&self, id: u32) -> Vec<Class> {
        let mut classes: Vec<Class> = Vec::new();
        for class in std::iter::once(id).chain(self.type_of.get(&id).copied()).filter_map(|of| self.classes_of.get(&of)).flatten() {
            let Some((system, said)) = self.classes.get(class).map(|row| self.said(row)) else { continue };
            let of = |all: &HashMap<u32, Text>| all.get(class).map(|text| self.texts[*text as usize].to_string()).unwrap_or_default();
            let (code, uri) = (of(&self.codes), of(&self.locations));
            let class = Class { system, name: said.strip_prefix(&code).unwrap_or(&said).trim().to_string(), code, uri };
            // (told once with its location, once without: that is one class)
            match classes.iter_mut().find(|c| (&c.system, &c.code, &c.name) == (&class.system, &class.code, &class.name) && (c.uri == class.uri || c.uri.is_empty() || class.uri.is_empty())) {
                Some(known) if known.uri.is_empty() => known.uri = class.uri,
                Some(_) => {}
                None => classes.push(class),
            }
        }
        classes
    }

    /// Whether the numbers are those of the records of an IFC file, not of [`Given`].
    pub fn has_records(&self) -> bool {
        !self.without_sets
    }

    /// The value of the property `name` of the record `id`: `Set.Property` in that set only, else
    /// in the first set or among the attributes that has it, whatever the case.
    pub fn property(&self, id: u32, name: &str) -> Option<String> {
        let (set, key) = name.split_once('.').map_or((None, name), |(set, key)| (Some(set.trim()), key.trim()));
        let all = self.of(id);
        let find = |set: Option<&str>, key: &str| all.iter().filter(|f| set.is_none_or(|set| f.name.eq_ignore_ascii_case(set))).flat_map(|f| &f.rows).find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.clone());
        // (a property of a set an IFC file had is there as `Set.Property`)
        let of_any_set = || all.iter().flat_map(|f| &f.rows).find(|(k, _)| k.split_once('.').is_some_and(|(_, k)| k.eq_ignore_ascii_case(key))).map(|(_, v)| v.clone());
        // (IFCX has a property by its name alone, whichever set IFC has it in)
        find(set, key).or_else(|| find(None, name)).or_else(|| if self.without_sets { find(None, key) } else { None }).or_else(|| if self.without_sets && set.is_none() { of_any_set() } else { None })
    }

    /// Whether the file says nothing beyond the shapes.
    pub fn is_empty(&self) -> bool {
        self.attributes.is_empty()
    }
}

/// Whether a record starts with an identity: a text of 22 signs.
fn rooted(record: &[u8]) -> bool {
    let Some(open) = record.iter().position(|b| *b == b'(') else { return false };
    let first = record[open + 1..].trim_ascii_start();
    first.len() > 23 && first[0] == b'\'' && first[23] == b'\'' && !first[1..23].contains(&b'\'')
}

/// Whether a record starts with a text, or with nothing where one may be.
fn opens_with_text(record: &[u8]) -> bool {
    let first = record.iter().position(|b| *b == b'(').and_then(|open| record[open + 1..].trim_ascii_start().first());
    matches!(first, Some(b'\'' | b'$'))
}

/// Whether `class` is that of a type (`IfcWallType`, `IfcDoorStyle`), not of an element.
pub fn is_type(class: &str) -> bool {
    let class = class.to_ascii_uppercase();
    class.len() > 7 && class.starts_with("IFC") && ["TYPE", "STYLE"].iter().any(|end| class.ends_with(end)) || matches!(class.as_str(), "IFCTYPEOBJECT" | "IFCTYPEPRODUCT")
}

/// The class as IFC writes it (`IfcWall`), where the schema knows the record's name.
fn proper(keyword: &str) -> String {
    let known = ifc_lite_core::IfcType::from_str(keyword);
    let name = known.name();
    if name.eq_ignore_ascii_case(keyword) { name.to_string() } else { keyword.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_without_a_good_identity_keeps_its_facts_and_nothing_else_becomes_one() {
        let facts = IfcFacts::read(
            b"ISO-10303-21;\nDATA;\n#1=IFCWALL('wall-1',$,'Wall',$,$,$,$,'W-01',$);\n#2=IFCDOORSTYLE($,$,'Flush',$,$,$,$,$,.SINGLE_SWING_LEFT.,.WOOD.,.F.,.F.);\n\
              #3=IFCPERSON('me','Name','First',$,$,$,$,$);\n#4=IFCSURFACESTYLE('Grey',.BOTH.,(#5));\n#6=IFCLOCALPLACEMENT($,#7);\n\
              #8=IFCBUILDINGSTOREY('',$,'Ground',$,$,$,$,$,.ELEMENT.,0.);\nENDSEC;\n",
            1.0,
        );
        assert_eq!((facts.property(1, "Name").as_deref(), facts.property(1, "Tag").as_deref()), (Some("Wall"), Some("W-01")));
        assert_eq!(facts.property(2, "Name").as_deref(), Some("Flush"));
        assert_eq!(facts.spatial_ids("IfcBuildingStorey"), [(8, String::new())]);
        assert!([3, 4, 6].iter().all(|id| facts.of(*id).is_empty()));
    }

    #[test]
    fn facts_given_one_by_one_answer_as_those_of_a_file() {
        let mut given = Given::default();
        let (system, kind) = (given.number(), given.number());
        given.object(system, [("Class", "IfcSystem"), ("Name", "Supply air")]);
        given.object(kind, [("Class", "IfcWallType"), ("Name", "Cavity 380")]);
        given.object(3, [("Class", "IfcBuildingStorey"), ("Name", "Ground")]);
        given.object(7, [("Class", "IfcWall"), ("Name", "W1"), ("FireRating", "REI 60"), ("Pset_WallCommon.LoadBearing", "true"), ("Tag", " ")]);
        given.part_of(7, Part::Contained, 3);
        given.part_of(7, Part::Group, system);
        given.of_type(7, kind);
        given.class(7, &Class { system: "NL-SfB".into(), code: "21.11".into(), ..Class::default() });
        given.material(7, "Brickwork");
        given.layers(8, "Cavity", &[("Brickwork".into(), 0.1), (String::new(), 0.04)]);
        let facts = given.finish().unwrap();
        assert_eq!(facts.storey_of(7).as_deref(), Some("Ground"));
        assert_eq!(facts.groups_of(7), ["Supply air"]);
        assert_eq!(facts.classes_of(7), [("NL-SfB".to_string(), "21.11".to_string())]);
        // a property asked for in its set is found, though the file names no sets
        assert_eq!(facts.property(7, "Pset_WallCommon.FireRating").as_deref(), Some("REI 60"));
        assert_eq!(facts.property(7, "LoadBearing").as_deref(), Some("true"), "of a set, asked for by its name alone");
        assert_eq!(facts.property(7, "Pset_Other.LoadBearing"), None, "that is another set");
        assert_eq!(facts.property(7, "Tag"), None, "what says nothing is no fact");
        let of = facts.of(7);
        assert!(of.iter().any(|f| f.facet == Facet::Type && f.rows.contains(&("Name".into(), "Cavity 380".into()))), "{of:?}");
        assert!(of.iter().any(|f| f.facet == Facet::Material && f.rows == [("Material".into(), "Brickwork".into())]), "{of:?}");
        let layers = facts.of(8);
        assert_eq!((layers[0].name.as_str(), rows(&layers, Facet::Material)), ("Cavity", vec![("Layer 1", "Brickwork, 0.1 m"), ("Layer 2", "0.04 m")]));
        assert!(!facts.has_records());
        assert!(Given::default().finish().is_none());
    }

    const FILE: &[u8] = b"ISO-10303-21;
HEADER;
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCWALL('0abcdefghijklmnopqrstu',$,'Wall, 1','It''s a wall','Outer',$,$,'T-7',.SOLIDWALL.);
#2=IFCWALLTYPE('1abcdefghijklmnopqrstu',$,'Cavity 380',$,$,(#21),$,$,$,.STANDARD.);
#3=IFCBUILDINGSTOREY('2abcdefghijklmnopqrstu',$,'Ground',$,$,$,$,'Ground floor',.ELEMENT.,0.);
#4=IFCBUILDING('3abcdefghijklmnopqrstu',$,'House',$,$,$,$,$,.ELEMENT.,$,$,$);
#5=IFCZONE('4abcdefghijklmnopqrstu',$,'Zone A',$,$,$);
#6=IFCSPATIALZONE('fabcdefghijklmnopqrstu',$,'Fire 2','Compartment',$,$,$,'Fire compartment 2',.FIRESAFETY.);
#7=IFCSPACE('gabcdefghijklmnopqrstu',$,'0.01',$,'Office',$,$,'Meeting room',.ELEMENT.,.INTERNAL.,$);
#8=IFCBUILDINGSTOREY('habcdefghijklmnopqrstu',$,'First',$,$,$,$,$,.ELEMENT.,3.);
#10=IFCPROPERTYSINGLEVALUE('LoadBearing',$,IFCBOOLEAN(.T.),$);
#11=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('REI 60'),$);
#12=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('REI 30'),$);
#13=IFCPROPERTYSINGLEVALUE('Gap',$,IFCPOSITIVELENGTHMEASURE(40.000000000001),$);
#14=IFCPROPERTYENUMERATEDVALUE('Status',$,(IFCLABEL('NEW'),IFCLABEL('TEMPORARY')),$);
#15=IFCPROPERTYSINGLEVALUE('Empty',$,$,$);
#16=IFCQUANTITYLENGTH('Length',$,$,5400.,$);
#17=IFCQUANTITYAREA('NetSideArea',$,$,14.58,$);
#20=IFCPROPERTYSET('5abcdefghijklmnopqrstu',$,'Pset_WallCommon',$,(#10,#11,#14,#15));
#21=IFCPROPERTYSET('6abcdefghijklmnopqrstu',$,'Pset_WallCommon',$,(#12,#13));
#22=IFCELEMENTQUANTITY('7abcdefghijklmnopqrstu',$,'Qto_WallBaseQuantities',$,$,(#16,#17));
#30=IFCRELDEFINESBYPROPERTIES('8abcdefghijklmnopqrstu',$,$,$,(#1),#20);
#31=IFCRELDEFINESBYPROPERTIES('9abcdefghijklmnopqrstu',$,$,$,(#1),#22);
#32=IFCRELDEFINESBYTYPE('aabcdefghijklmnopqrstu',$,$,$,(#1),#2);
#33=IFCRELCONTAINEDINSPATIALSTRUCTURE('babcdefghijklmnopqrstu',$,$,$,(#1),#3);
#34=IFCRELAGGREGATES('cabcdefghijklmnopqrstu',$,$,$,#4,(#3));
#35=IFCRELASSIGNSTOGROUP('dabcdefghijklmnopqrstu',$,$,$,(#1),$,#5);
#36=IFCRELASSOCIATESCLASSIFICATION('eabcdefghijklmnopqrstu',$,$,$,(#1),#40);
#37=IFCRELREFERENCEDINSPATIALSTRUCTURE('iabcdefghijklmnopqrstu',$,$,$,(#7),#6);
#38=IFCRELREFERENCEDINSPATIALSTRUCTURE('jabcdefghijklmnopqrstu',$,$,$,(#7),#8);
#39=IFCRELAGGREGATES('kabcdefghijklmnopqrstu',$,$,$,#3,(#7));
#40=IFCCLASSIFICATIONREFERENCE('https://example.org/21.11','21.11','Outer walls',#41,$,$);
#41=IFCCLASSIFICATION($,$,$,'NL-SfB',$,$,$);
#50=IFCMATERIAL('Brickwork',$,$);
#51=IFCMATERIAL('Mineral wool',$,$);
#52=IFCMATERIALLAYER(#50,100.,$,$,$,$,$);
#53=IFCMATERIALLAYER(#51,140.,.F.,'Insulation',$,$,$);
#54=IFCMATERIALLAYERSET((#52,#53,#55),'Cavity 380',$);
#55=IFCMATERIALLAYER($,40.,.T.,$,$,$,$);
#56=IFCMATERIALLAYERSETUSAGE(#54,.AXIS2.,.POSITIVE.,0.,$);
#57=IFCRELASSOCIATESMATERIAL('labcdefghijklmnopqrstu',$,$,$,(#2),#56);
#58=IFCRELASSOCIATESMATERIAL('mabcdefghijklmnopqrstu',$,$,$,(#7),#50);
#59=IFCMATERIALCONSTITUENT('Frame',$,#50,$,$);
#60=IFCMATERIALCONSTITUENTSET('Window',$,(#59));
#61=IFCRELASSOCIATESMATERIAL('nabcdefghijklmnopqrstu',$,$,$,(#6),#60);
ENDSEC;
END-ISO-10303-21;
";

    fn rows(facts: &[Facts], facet: Facet) -> Vec<(&str, &str)> {
        facts.iter().filter(|f| f.facet == facet).flat_map(|f| &f.rows).map(|(k, v)| (k.as_str(), v.as_str())).collect()
    }

    #[test]
    fn an_element_says_its_attributes_type_sets_quantities_class_and_what_it_is_part_of() {
        let facts = IfcFacts::read(FILE, 0.001);
        let wall = facts.of(1);
        assert_eq!(rows(&wall, Facet::Attributes), [("Class", "IfcWall"), ("Name", "Wall, 1"), ("Description", "It's a wall"), ("ObjectType", "Outer"), ("Tag", "T-7"), ("PredefinedType", "SOLIDWALL")]);
        assert_eq!(rows(&wall, Facet::Type), [("Class", "IfcWallType"), ("Name", "Cavity 380"), ("PredefinedType", "STANDARD")]);
        // the wall's own fire rating, not its type's; the gap only its type gives, with its unit
        assert_eq!(rows(&wall, Facet::PropertySet), [("LoadBearing", "true"), ("FireRating", "REI 60"), ("Status", "NEW, TEMPORARY"), ("Gap", "40 mm")]);
        assert_eq!(wall.iter().filter(|f| f.facet == Facet::PropertySet).map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Pset_WallCommon"]);
        assert_eq!(rows(&wall, Facet::Quantities), [("Length", "5400 mm"), ("NetSideArea", "14.58")]);
        assert_eq!(rows(&wall, Facet::Classification), [("NL-SfB", "21.11 Outer walls")]);
        assert_eq!(facts.codes_of(1), [Class { system: "NL-SfB".into(), code: "21.11".into(), name: "Outer walls".into(), uri: "https://example.org/21.11".into() }]);
        assert!(facts.has_records());
        let mut parts = rows(&wall, Facet::PartOf);
        parts.sort();
        assert_eq!(parts, [("IfcBuilding", "House"), ("IfcBuildingStorey", "Ground"), ("IfcZone", "Zone A")]);
        assert!(facts.of(99).is_empty(), "no such record");
        assert_eq!((facts.groups_of(1), facts.groups_of(3).len()), (vec!["Zone A".to_string()], 0), "the group alone, not the storey");
        assert_eq!((facts.storey_of(1).as_deref(), facts.storey_of(99)), (Some("Ground"), None));
    }

    #[test]
    fn the_kind_of_a_door_a_pile_or_a_bar_is_its_predefined_type_not_what_follows_it() {
        let step = b"ISO-10303-21;
DATA;
#1=IFCDOOR('0abcdefghijklmnopqrstu',$,'D',$,$,$,$,$,2300.,930.,.GATE.,.SINGLE_SWING_LEFT.,$);
#2=IFCPILE('1abcdefghijklmnopqrstu',$,'P',$,$,$,$,$,.BORED.,.CAST_IN_PLACE.);
#3=IFCREINFORCINGBAR('2abcdefghijklmnopqrstu',$,'B',$,$,$,$,$,$,12.,$,$,.MAIN.,.TEXTURED.);
#4=IFCELEMENTASSEMBLY('3abcdefghijklmnopqrstu',$,'T',$,$,$,$,$,.FACTORY.,.TRUSS.);
ENDSEC;";
        let facts = IfcFacts::read(step, 0.001);
        for (id, kind) in [(1, "GATE"), (2, "BORED"), (3, "MAIN"), (4, "TRUSS")] {
            assert_eq!(facts.attribute(id, "PredefinedType").as_deref(), Some(kind), "#{id}");
        }
    }

    #[test]
    fn a_set_says_the_ifc_type_of_its_values() {
        let facts = IfcFacts::read(FILE, 0.001);
        let sets: Vec<_> = facts.sets_of(1).iter().filter_map(|s| facts.set(*s)).collect();
        assert_eq!(sets.iter().map(|(name, quantities, _)| (name.as_str(), *quantities)).collect::<Vec<_>>(), [("Pset_WallCommon", false), ("Qto_WallBaseQuantities", true)]);
        let kinds = |k: usize| sets[k].2.iter().map(|s| (s.name.as_str(), s.kind.as_str())).collect::<Vec<_>>();
        assert_eq!(kinds(0), [("LoadBearing", "IFCBOOLEAN"), ("FireRating", ""), ("Status", "")]);
        assert_eq!(kinds(1), [("Length", "IFCQUANTITYLENGTH"), ("NetSideArea", "IFCQUANTITYAREA")]);
        assert_eq!(facts.spatial_ids("IfcBuildingStorey"), [(3, "2abcdefghijklmnopqrstu".to_string()), (8, "habcdefghijklmnopqrstu".to_string())]);
    }

    #[test]
    fn a_space_says_the_spatial_zone_it_is_in_and_a_zone_its_own_attributes() {
        let facts = IfcFacts::read(FILE, 0.001);
        let space = facts.of(7);
        assert_eq!(rows(&space, Facet::Attributes), [("Class", "IfcSpace"), ("Name", "0.01"), ("ObjectType", "Office"), ("LongName", "Meeting room"), ("PredefinedType", "INTERNAL")]);
        assert!(rows(&space, Facet::PartOf).contains(&("IfcSpatialZone", "Fire 2")), "{space:?}");
        assert_eq!(facts.groups_of(7), ["Fire 2"], "the zone, not the other storey it reaches");
        assert_eq!(facts.storey_of(7).as_deref(), Some("Ground"));
        assert_eq!(rows(&facts.of(6), Facet::Attributes), [("Class", "IfcSpatialZone"), ("Name", "Fire 2"), ("Description", "Compartment"), ("LongName", "Fire compartment 2"), ("PredefinedType", "FIRESAFETY")]);
    }

    #[test]
    fn an_element_says_its_material_or_every_layer_of_its_build_up() {
        let facts = IfcFacts::read(FILE, 0.001);
        // the wall has none of its own: the layers of its type
        let wall = facts.of(1);
        assert_eq!(rows(&wall, Facet::Material), [("Layer 1", "Brickwork, 100 mm"), ("Layer 2", "Mineral wool, 140 mm"), ("Layer 3", "40 mm")]);
        assert_eq!(wall.iter().find(|f| f.facet == Facet::Material).unwrap().name, "Cavity 380");
        assert_eq!(rows(&facts.of(7), Facet::Material), [("Material", "Brickwork")]);
        assert_eq!(rows(&facts.of(6), Facet::Material), [("Frame", "Brickwork")]);
        assert!(rows(&facts.of(3), Facet::Material).is_empty());
    }

    #[test]
    fn a_property_is_found_by_its_name_or_by_its_set_and_name() {
        let facts = IfcFacts::read(FILE, 0.001);
        assert_eq!(facts.property(1, "firerating").as_deref(), Some("REI 60"));
        assert_eq!(facts.property(1, "Pset_WallCommon.Gap").as_deref(), Some("40 mm"));
        assert_eq!(facts.property(1, "Tag").as_deref(), Some("T-7"));
        assert_eq!(facts.property(1, "Nothing"), None);
    }

    /// A measurement, not a check: `IFC_FACTS=<file> cargo test --release facts_of_a_large_file -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn facts_of_a_large_file() {
        let Ok(path) = std::env::var("IFC_FACTS") else { return };
        let content = std::fs::read(path).unwrap();
        let started = std::time::Instant::now();
        let facts = IfcFacts::read(&content, 1.0);
        println!("{} MB: {:?}, {} objects, {} values, {} texts", content.len() / 1_000_000, started.elapsed(), facts.attributes.len(), facts.values.len(), facts.texts.len());
    }
}
