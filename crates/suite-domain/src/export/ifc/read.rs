//! What an element read from an IFC file (or from a file that names the IFC class of its
//! elements) is written as again: its own class, kind, type and property sets, as far as the
//! schema written has them.

use super::classes::{class, After};
use super::{common_set_of, real, refs, text, Guids, Identity, Step, NLSFB};
use crate::loaders::ifc_facts::{Facet, IfcFacts, Said};
use crate::model::Model;
use std::collections::HashMap;
use std::io::{self, Write};

type Props = [(String, String)];

/// The IFC class the properties of an element say it has in its file.
pub(super) fn class_of(props: &Props) -> Option<&str> {
    let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.trim());
    // (`Class` is a number in some formats, `class` is what this program says of its own)
    get("class").is_none().then(|| get("IfcType").or(get("Class"))).flatten().filter(|c| c.len() > 3 && c.is_char_boundary(3) && c[..3].eq_ignore_ascii_case("Ifc"))
}

/// Whether the properties are those of the volume an opening takes out of something.
pub(super) fn is_opening(props: &Props) -> bool {
    class_of(props).is_some_and(|c| ["IfcOpeningElement", "IfcOpeningStandardCase", "IfcVoidingFeature"].iter().any(|o| o.eq_ignore_ascii_case(c)))
}

/// What the file says of its elements beyond their properties, when `model` is one IFC file as it
/// was read: only then the numbers of its elements are those of the file's records.
pub(super) fn facts(model: &Model) -> Option<&IfcFacts> {
    model.project.facts.as_deref().filter(|_| model.format == "IFC")
}

/// What the file says of element `id` itself and of its type: its attributes by their names, with
/// those of the type after `Type.`.
pub(super) fn attributes(facts: &IfcFacts, id: u64) -> Vec<(String, String)> {
    let Ok(id) = u32::try_from(id) else { return Vec::new() };
    let mut out = Vec::new();
    for said in facts.of(id) {
        match said.facet {
            Facet::Attributes => out.extend(said.rows),
            Facet::Type => out.extend(said.rows.into_iter().map(|(k, v)| (format!("Type.{k}"), v))),
            _ => {}
        }
    }
    out
}

/// The predefined types of a space and of a spatial zone, which both schemas have.
const SPACES: &[&str] = &["SPACE", "PARKING", "GFA", "INTERNAL", "EXTERNAL"];
const ZONES: &[&str] = &["CONSTRUCTION", "FIRESAFETY", "LIGHTING", "OCCUPANCY", "SECURITY", "THERMAL", "TRANSPORT", "VENTILATION"];

/// What an element of class `said` in its file is written as, by its properties and what the file
/// says of it besides (`told`, see [`attributes`]). One the schema written has no class for is a
/// proxy that names its class as its object type.
pub(super) fn identity(said: &str, props: &Props, told: &Props, x3: bool) -> Identity {
    let get = |k: &str| told.iter().chain(props).find(|(p, v)| p == k && !v.trim().is_empty()).map(|(_, v)| v.as_str());
    let own = |k: &str| get(k).map(str::to_string);
    let mut who = Identity { name: get("Name").unwrap_or(said).to_string(), description: own("Description"), object_type: own("ObjectType"), tag: own("Tag"), class: "IFCBUILDINGELEMENTPROXY", predefined: "NOTDEFINED" };
    // its own kind, else that of its type
    let kind = get("PredefinedType").filter(|k| *k != "NOTDEFINED").or(get("Type.PredefinedType")).unwrap_or("");
    let one_of = |all: &[&'static str]| all.iter().find(|k| k.eq_ignore_ascii_case(kind)).copied();
    let known = match said.to_ascii_uppercase().as_str() {
        "IFCSPACE" => {
            (who.class, who.tag) = ("IFCSPACE", own("LongName"));
            one_of(SPACES)
        }
        "IFCEXTERNALSPATIALELEMENT" => {
            (who.class, who.tag) = ("IFCSPACE", own("LongName"));
            Some("EXTERNAL")
        }
        "IFCSPATIALZONE" => {
            (who.class, who.tag) = ("IFCSPATIALZONE", own("LongName"));
            one_of(ZONES)
        }
        // the ground of a site has its shape; the site itself is written without one
        "IFCSITE" => {
            who.class = "IFCGEOGRAPHICELEMENT";
            Some("TERRAIN")
        }
        "IFCANNOTATION" => {
            who.class = "IFCANNOTATION";
            None
        }
        "IFCVIRTUALELEMENT" => {
            who.class = "IFCVIRTUALELEMENT";
            None
        }
        name => {
            // of a class that says no more than that it is a terminal or a segment (all there was
            // in IFC 2x3), its type says what it is
            let of_type = get("Type.Class").and_then(|t| t.get(..t.len().checked_sub(4)?).filter(|_| t.to_ascii_uppercase().ends_with("TYPE")));
            let found = class(name, x3).filter(|c| c.after != After::Bare).or_else(|| class(of_type?, x3)).or_else(|| class(name, x3));
            match found {
                Some(c) => {
                    who.class = c.name;
                    if c.after == After::Bare {
                        who.predefined = "";
                    }
                    c.kind(kind)
                }
                None => {
                    who.object_type.get_or_insert_with(|| said.to_string());
                    None
                }
            }
        }
    };
    if let Some(kind) = known {
        who.predefined = kind;
    } else if kind == "USERDEFINED" && who.object_type.is_some() && who.predefined == "NOTDEFINED" {
        // what it is then stands in its object type
        who.predefined = "USERDEFINED";
    }
    who
}

/// What the program says of an element it read, which is no property of the file: written
/// elsewhere (its class, its material), or worked out by the program itself.
const NOT_OF_A_SET: &[&str] = &[
    "IfcType", "Class", "class", "id", "GlobalId", "ExpressId", "Name", "Description", "ObjectType", "Tag", "LongName", "PredefinedType", "Material", "Layers", "Type", "IsExternal", "level", "Overall width (m)", "Overall height (m)", "Host", "Host GlobalId", NLSFB,
];

/// The properties of an element by the set they are of: those named `Set.Property` in that set,
/// any other in one of the format. `held`: the sets are written from the file already.
pub(super) fn grouped(format: &str, class: &str, props: &Props, held: bool) -> Vec<(String, Vec<(String, String)>)> {
    let mut sets: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut put = |set: &str, key: &str, value: &str| match sets.iter_mut().find(|(name, _)| name == set) {
        Some((_, rows)) => rows.push((key.to_string(), value.to_string())),
        None => sets.push((set.to_string(), vec![(key.to_string(), value.to_string())])),
    };
    let common = common_set_of(class).filter(|(_, keys)| keys.contains(&"IsExternal")).map(|(name, _)| format!("{name}.IsExternal"));
    for (key, value) in props {
        match key.split_once('.') {
            Some((set, name)) if !set.is_empty() && !name.is_empty() => {
                if !held {
                    put(set, name, value);
                }
            }
            // told without its set: it is of the common one
            _ if key == "IsExternal" => {
                if let Some(common) = common.as_ref().filter(|c| !held && !props.iter().any(|(k, _)| k == *c)) {
                    put(common.trim_end_matches(".IsExternal"), key, value);
                }
            }
            _ if NOT_OF_A_SET.contains(&key.as_str()) => {}
            _ => put(format, key, value),
        }
    }
    sets
}

/// The property sets and quantities of a file, each written once for all elements it is of.
#[derive(Default)]
pub(super) struct Sets {
    /// Of each record: its entity (none for one that says nothing) and its elements.
    written: HashMap<u32, (Option<u64>, Vec<u64>)>,
    order: Vec<u32>,
}

impl Sets {
    /// The set of record `id`, written when it is first asked for.
    fn entity(&mut self, f: &mut Step<impl Write>, ids: &Guids, facts: &IfcFacts, id: u32) -> io::Result<Option<u64>> {
        if let Some((entity, _)) = self.written.get(&id) {
            return Ok(*entity);
        }
        let mut members = Vec::new();
        let set = facts.set(id);
        for said in set.iter().flat_map(|(_, _, said)| said) {
            let line = match &set {
                Some((_, true, _)) => quantity(said, facts.scales()),
                _ => Some(format!("IFCPROPERTYSINGLEVALUE({},$,{},$)", text(&said.name), value(said, facts.scales()))),
            };
            if let Some(line) = line {
                members.push(f.add(line)?);
            }
        }
        let entity = match set {
            Some((name, quantities, _)) if !members.is_empty() => {
                let (class, method) = if quantities { ("IFCELEMENTQUANTITY", "$,") } else { ("IFCPROPERTYSET", "") };
                Some(f.add(format!("{class}({},$,{},$,{method}{})", text(&ids.get(&format!("set/{id}"))), text(&name), refs(&members)))?)
            }
            _ => None,
        };
        self.written.insert(id, (entity, Vec::new()));
        self.order.push(id);
        Ok(entity)
    }

    /// Element `element` of the file being written has the sets that record `id` has.
    pub fn of_element(&mut self, f: &mut Step<impl Write>, ids: &Guids, facts: &IfcFacts, id: u64, element: u64) -> io::Result<()> {
        for set in u32::try_from(id).map_or(&[][..], |id| facts.sets_of(id)) {
            self.entity(f, ids, facts, *set)?;
            // (told twice, it follows itself)
            if let Some((_, of)) = self.written.get_mut(set).filter(|(_, of)| of.last() != Some(&element)) {
                of.push(element);
            }
        }
        Ok(())
    }

    /// The sets the type of record `id` has.
    pub fn of_type(&mut self, f: &mut Step<impl Write>, ids: &Guids, facts: &IfcFacts, id: u32) -> io::Result<Vec<u64>> {
        let mut out = Vec::new();
        for set in facts.sets_of(id) {
            out.extend(self.entity(f, ids, facts, *set)?.filter(|e| !out.contains(e)));
        }
        Ok(out)
    }

    /// Relates every set to its elements.
    pub fn finish(&self, f: &mut Step<impl Write>, ids: &Guids) -> io::Result<()> {
        for id in &self.order {
            if let Some((Some(entity), of)) = self.written.get(id).filter(|(_, of)| !of.is_empty()) {
                f.add(format!("IFCRELDEFINESBYPROPERTIES({},$,$,$,{},#{entity})", text(&ids.get(&format!("set/{id}/of"))), refs(of)))?;
            }
        }
        Ok(())
    }
}

/// The number a value says, without the unit after it.
fn number(said: &str) -> Option<f64> {
    said.split(' ').next()?.parse().ok().filter(|v: &f64| v.is_finite())
}

/// A STEP real, a small one with its exponent.
fn exact(v: f64) -> String {
    if v == 0.0 || v.abs() >= 1e-3 {
        return real(v);
    }
    let said = format!("{v:E}");
    if said.contains('.') { said } else { said.replacen('E', ".E", 1) }
}

/// The value of a property of the file, in the units this writer has: metres, square and cubic
/// metres. A measure in a unit of its own is the number alone.
fn value(said: &Said, (metre, square, cubic): (f64, Option<f64>, Option<f64>)) -> String {
    let kind = said.kind.as_str();
    let label = |v: &str| if v.chars().count() <= 255 { format!("IFCLABEL({})", text(v)) } else { format!("IFCTEXT({})", text(v)) };
    let measured = |kind: &str, scale: Option<f64>| number(&said.value).zip(scale).map(|(v, scale)| format!("{kind}({})", exact(v * scale)));
    let written = match kind {
        "IFCBOOLEAN" | "IFCLOGICAL" => match said.value.as_str() {
            "true" => Some(format!("{kind}(.T.)")),
            "false" => Some(format!("{kind}(.F.)")),
            _ => Some("IFCLOGICAL(.U.)".to_string()),
        },
        "IFCINTEGER" | "IFCCOUNTMEASURE" => said.value.parse::<i64>().ok().map(|v| format!("{kind}({v})")),
        "IFCIDENTIFIER" | "IFCDATE" | "IFCDATETIME" | "IFCTIME" | "IFCDURATION" | "IFCURIREFERENCE" => Some(format!("{kind}({})", text(&said.value))),
        "IFCREAL" | "IFCNUMERICMEASURE" => measured(kind, Some(1.0)),
        _ if kind.ends_with("RATIOMEASURE") => measured(kind, Some(1.0)),
        _ if kind.ends_with("LENGTHMEASURE") => measured(kind, Some(metre)),
        "IFCAREAMEASURE" if square.is_some() => measured(kind, square),
        "IFCVOLUMEMEASURE" if cubic.is_some() => measured(kind, cubic),
        _ if kind.ends_with("MEASURE") => measured("IFCREAL", Some(1.0)),
        _ => None,
    };
    written.unwrap_or_else(|| label(&said.value))
}

/// A quantity of the file in the units this writer has; none for one whose unit is not known.
fn quantity(said: &Said, (metre, square, cubic): (f64, Option<f64>, Option<f64>)) -> Option<String> {
    let v = number(&said.value)?;
    let scale = match said.kind.as_str() {
        "IFCQUANTITYLENGTH" => metre,
        "IFCQUANTITYAREA" => square?,
        "IFCQUANTITYVOLUME" => cubic?,
        "IFCQUANTITYCOUNT" => return Some(format!("IFCQUANTITYCOUNT({},$,$,{},$)", text(&said.name), v.round() as i64)),
        _ => return None,
    };
    Some(format!("{}({},$,$,{},$)", said.kind, text(&said.name), exact(v * scale)))
}
