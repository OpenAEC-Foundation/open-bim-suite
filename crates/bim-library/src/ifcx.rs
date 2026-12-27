//! The IFCX form of a library. As in Open BIM Studio, a library file is an IFCX file that holds
//! only types, and a project file holds its library the same way, as its types.
//!
//! - A material is a node with `bsi::ifc::material` (`code`: its key, `uri`:
//!   `urn:openaec:material:<key>`), its English name, its colour as
//!   `bsi::ifc::presentation::diffuseColor`, and `openaec::material` (its names, hatch and colour).
//!   An element's body reaches it through `inherits`, as IFC5 does.
//! - A build-up is a node of class `IfcWallType`, `IfcSlabType` or `IfcCoveringType` with its
//!   predefined type, its English name and `openaec::buildup` (its id, role and layers, each a
//!   material key and a thickness in metres). IFCX has no layer-set schema yet.
//! - A linear type is a node of its role's type class (`IfcColumnType`, `IfcBeamType`, ...) with
//!   its predefined type, its English name and `openaec::lineartype` (its id, role, material key,
//!   profile and steel designation). Its profile stands beside it as IFC has it, in
//!   `o3v::profile`: the `class` of its parametric profile definition
//!   (`IfcIShapeProfileDef`), `ProfileType`, `ProfileName` (a profile of the steel table) and the
//!   definition's attributes by their IFC names (`OverallWidth`, `OverallDepth`, ...), lengths in
//!   metres and a slope in radians. IFCX has no schema for profiles yet. Reading takes the
//!   profile from there when the node has one, so another program can change a profile by its
//!   IFC attributes; a node without one reads as before.
//! - A system type is a node of its group's type class (`IfcCurtainWallType`, `IfcWallType`,
//!   `IfcCoveringType`, ...) with its predefined type, its English name and `openaec::systemtype`
//!   (its id, group, grid, members, panels, layers and level).
//!
//! - Every type's node has its NL-SfB code as `nlsfb::class` (see [`crate::nlsfb`]). Reading takes
//!   a type's code from there, so another program can change it: a code that is not the rule's
//!   is the type's own.
//! - A code of the library is a node with `nlsfb::class`, its English name and
//!   `openaec::classification`.
//! - A drawing set is a node with its English name and `openaec::drawingset`
//!   (see [`crate::annotate`]), a view template one with `openaec::viewtemplate`
//!   (see [`crate::template`]).
//!
//! Paths are UUIDs derived from the key or id, so a library written twice has the same paths.
//! Reading takes these nodes from any IFCX file and leaves the rest.

use crate::buildup::BuildUp;
use crate::library::Library;
use crate::material::{HatchKind, Material, Names};
use crate::nlsfb::{self, Code};
use crate::profile::{steel, LinearType, ProfileShape};
use crate::system::SystemType;
use crate::{uuid, Lang, LibraryError};
use serde_json::{json, Map, Value};

/// The attribute of a material node with the library's own data.
pub const MATERIAL: &str = "openaec::material";
/// The attribute of the node that says the level of detail a library's drawings show at.
pub const DETAIL: &str = "openaec::detail";

/// The attribute of the node that holds the ties of a project library's types to the general library.
pub const LINKS: &str = "o3v::libraryLinks";
/// The name [`LINKS`] replaces, which the shared schema has for the relations of a node: still
/// read, never written.
const LEGACY_LINKS: &str = "openaec::links";
/// The attribute of a type node with its build-up.
pub const BUILDUP: &str = "openaec::buildup";
/// The attribute of a type node with its linear type.
pub const LINEAR_TYPE: &str = "openaec::lineartype";
/// The attribute of a linear type's node with its profile as IFC has it.
pub const PROFILE: &str = "o3v::profile";
/// The name [`PROFILE`] replaces, which IFCX Explorer has for something else: still read, never
/// written.
const LEGACY_PROFILE: &str = "openaec::profile";
/// The attribute of a type node with its system type.
pub const SYSTEM_TYPE: &str = "openaec::systemtype";

/// Whether attribute `name` is one of the library's under the suite's own prefix, `o3v::`, which is
/// that of the drawings else.
pub fn owns(name: &str) -> bool {
    [LINKS, PROFILE].contains(&name)
}

/// The path of the node of material `key`.
pub fn material_path(key: &str) -> String {
    uuid(&format!("openaec-library/material/{key}"))
}

/// The path of the node of build-up `id`.
pub fn buildup_path(id: &str) -> String {
    uuid(&format!("openaec-library/buildup/{id}"))
}

/// The path of the node of linear type `id`.
pub fn linear_type_path(id: &str) -> String {
    uuid(&format!("openaec-library/lineartype/{id}"))
}

/// The path of the node of system type `id`.
pub fn system_type_path(id: &str) -> String {
    uuid(&format!("openaec-library/systemtype/{id}"))
}

/// The node of a material.
pub fn material_node(material: &Material) -> Value {
    let mut node = json!({
        "path": material_path(&material.key),
        "attributes": {
            "bsi::ifc::material": {"code": material.key, "uri": format!("urn:openaec:material:{}", material.key)},
            "bsi::ifc::prop::Name": material.name(Lang::En),
            "bsi::ifc::presentation::diffuseColor": material.colour_f64(),
            MATERIAL: material,
        }
    });
    // the shared schema has a material by its name
    node["attributes"][MATERIAL]["name"] = material.name(Lang::En).into();
    // its NL-SfB material code, where its kind has one ([`crate::kind`])
    if let (Some(code), Some(attributes)) = (material.material_code(), node["attributes"].as_object_mut()) {
        attributes.insert(crate::kind::MATERIAL_CODE.into(), json!({"code": code}));
    }
    // the strength class its grade names, and IFC's own properties of it ([`crate::class`])
    if let (Some(class), Some(attributes)) = (material.class(), node["attributes"].as_object_mut()) {
        attributes.extend(class.attributes());
    }
    // the exposure classes of its concrete, under the name IFC has for them on an element
    // (`Pset_ConcreteElementGeneral`)
    let exposed = material.exposures();
    if let (false, Some(attributes)) = (exposed.is_empty(), node["attributes"].as_object_mut()) {
        attributes.insert("bsi::ifc::prop::ExposureClass".into(), json!(exposed.iter().map(|c| c.name).collect::<Vec<_>>().join(", ")));
    }
    node
}

/// A profile as IFC has it: the `class` of its parametric profile definition, `ProfileType`
/// (an area), `ProfileName` when it has one (the designation of a profile of the steel table),
/// and the definition's attributes by their IFC names: lengths in metres, a slope in radians.
pub fn profile_value(profile: &ProfileShape, name: Option<&str>) -> Value {
    let (class, attributes) = profile.ifc();
    let mut value = Map::new();
    value.insert("class".into(), json!(class));
    value.insert("ProfileType".into(), json!("AREA"));
    if let Some(name) = name {
        value.insert("ProfileName".into(), json!(name));
    }
    for (attribute, of) in attributes {
        value.insert(attribute.into(), json!(of));
    }
    // a free shape by its corners: its outline, and its openings
    if let ProfileShape::Polygon { outer, holes } = profile {
        value.insert("OuterCurve".into(), json!(outer));
        if !holes.is_empty() {
            value.insert("InnerCurves".into(), json!(holes));
        }
    }
    Value::Object(value)
}

/// The profile of such a value. Attributes IFC leaves optional may be missing: no fillet or toe
/// radius, no slope, and an angle without a `Width` has equal legs. None when it names a
/// definition the library does not hold, or lacks an attribute IFC requires.
pub fn profile_of(value: &Value) -> Option<ProfileShape> {
    let class = value.get("class")?.as_str()?;
    if let Some(outer) = value.get("OuterCurve") {
        let holes = match value.get("InnerCurves").filter(|v| !v.is_null()) {
            Some(holes) => serde_json::from_value(holes.clone()).ok()?,
            None => Vec::new(),
        };
        return Some(ProfileShape::Polygon { outer: serde_json::from_value(outer.clone()).ok()?, holes });
    }
    let number = |attribute: &str| value.get(attribute).filter(|v| !v.is_null()).map(Value::as_f64);
    let values: Option<Vec<f64>> = ProfileShape::ifc_attributes(class)?
        .iter()
        .map(|&attribute| match number(attribute) {
            Some(given) => given,
            None if attribute != "Radius" && (attribute.ends_with("Radius") || attribute.ends_with("Slope")) => Some(0.0),
            None if attribute == "Width" => number("Depth").flatten(),
            None => None,
        })
        .collect();
    ProfileShape::from_ifc(class, &values?)
}

/// The nodes of a library: its materials, then its build-ups, linear types and system types as
/// types.
pub fn nodes(library: &Library) -> Vec<Value> {
    let mut nodes: Vec<Value> = library.materials.iter().map(material_node).collect();
    // IFC's own properties of a material's physics, on its node (over those of its class)
    for (node, material) in nodes.iter_mut().zip(&library.materials) {
        if let (Some((physics, _)), Some(attributes)) = (library.physics(&material.key), node["attributes"].as_object_mut()) {
            for (name, value) in physics.ifc_properties() {
                attributes.insert(format!("bsi::ifc::prop::{name}"), json!(value));
            }
        }
    }
    for b in &library.buildups {
        let name = library.name(&b.id, Lang::En).unwrap_or_default();
        nodes.push(json!({
            "path": buildup_path(&b.id),
            "attributes": {
                "bsi::ifc::class": crate::schema::class_value(b.role.ifc_type_class()),
                "bsi::ifc::prop::Name": name,
                "bsi::ifc::prop::PredefinedType": b.role.predefined_type(),
                nlsfb::CLASS: nlsfb::class_value(&b.nlsfb(&library.materials)),
                BUILDUP: b,
            }
        }));
        // what a delivery asks of it, as IFC's own properties (`Pset_WallCommon` and its likes)
        if let Some(attributes) = nodes.last_mut().and_then(|node| node["attributes"].as_object_mut()) {
            for (name, value) in b.delivery_properties(&library.materials) {
                attributes.insert(format!("bsi::ifc::prop::{name}"), value);
            }
        }
    }
    for t in &library.linear_types {
        let name = library.linear_name(&t.id, Lang::En).unwrap_or_default();
        let (_, class, predefined) = t.role.ifc();
        nodes.push(json!({
            "path": linear_type_path(&t.id),
            "attributes": {
                "bsi::ifc::class": crate::schema::class_value(class),
                "bsi::ifc::prop::Name": name,
                "bsi::ifc::prop::PredefinedType": predefined,
                nlsfb::CLASS: nlsfb::class_value(&t.nlsfb()),
                LINEAR_TYPE: t,
                PROFILE: profile_value(&t.profile, t.designation.as_deref()),
            }
        }));
        if let Some(attributes) = nodes.last_mut().and_then(|node| node["attributes"].as_object_mut()) {
            for (name, value) in t.delivery_properties() {
                attributes.insert(format!("bsi::ifc::prop::{name}"), value);
            }
        }
    }
    for t in &library.system_types {
        let name = library.system_name(&t.id, Lang::En).unwrap_or_default();
        let (class, predefined) = t.group.ifc_type();
        nodes.push(json!({
            "path": system_type_path(&t.id),
            "attributes": {
                "bsi::ifc::class": crate::schema::class_value(class),
                "bsi::ifc::prop::Name": name,
                "bsi::ifc::prop::PredefinedType": predefined,
                nlsfb::CLASS: nlsfb::class_value(&t.nlsfb()),
                SYSTEM_TYPE: t,
            }
        }));
        if let Some(attributes) = nodes.last_mut().and_then(|node| node["attributes"].as_object_mut()) {
            for (name, value) in t.delivery_properties() {
                attributes.insert(format!("bsi::ifc::prop::{name}"), value);
            }
        }
    }
    nodes.extend(library.object_types.iter().map(crate::object::node));
    nodes.extend(library.connection_types.iter().map(crate::connection::node));
    nodes.extend(library.service_types.iter().map(crate::service::node));
    nodes.extend(library.cover_types.iter().map(|c| crate::service::cover_node(c, &library.materials)));
    nodes.extend(library.hatch_standards.iter().map(crate::standard::node));
    nodes.extend(library.codes.iter().map(nlsfb::code_node));
    nodes.extend(library.drawing_sets.iter().map(crate::annotate::node));
    nodes.extend(library.view_templates.iter().map(crate::template::node));
    // the level of detail its drawings show at, where it says one: a node of its own
    if let Some(detail) = library.detail {
        nodes.push(json!({"path": uuid("openaec-library/detail"), "attributes": {"bsi::ifc::prop::Name": "Level of detail", DETAIL: detail}}));
    }
    // the aspects last: each a node with its item's path, composed onto the item's own
    nodes.extend(library.aspects.iter().map(crate::aspect::Aspect::node));
    // the ties of its types to the general library they came from, where it has any
    if !library.links.is_empty() {
        nodes.push(json!({"path": uuid("openaec-library/links"), "attributes": {LINKS: library.links_to_ifcx()}}));
    }
    nodes
}

/// A library file: an IFCX file of the library's nodes alone, with `id`, `author` and
/// `timestamp` (`YYYY-MM-DDTHH:MM:SSZ`) in its header.
pub fn file(library: &Library, id: &str, author: &str, timestamp: &str) -> Value {
    json!({
        "header": {"id": id, "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "openaecSchema": crate::schema::RELEASE, "author": author, "timestamp": timestamp},
        "imports": [crate::schema::import()],
        "schemas": {},
        "data": nodes(library),
    })
}

/// The attributes of the nodes with one path, the later laid over the earlier: as they stand in the
/// file, not a copy of them, for most of a file is no library.
#[derive(Default)]
struct Attributes<'a>(std::collections::BTreeMap<&'a str, &'a Value>);

impl<'a> Attributes<'a> {
    fn lay(&mut self, own: &'a Map<String, Value>) {
        for (key, value) in own {
            if value.is_null() {
                self.0.remove(key.as_str());
            } else {
                self.0.insert(key, value);
            }
        }
    }

    fn get(&self, name: &str) -> Option<&'a Value> {
        self.0.get(name).copied()
    }
}

/// The library in an IFCX file: its material nodes (also those without the library's own data,
/// named by their code), its build-ups, linear types and system types. The attributes of nodes with the same path are
/// composed, a later one winning, as IFCX layers them. Refused when the file has no data, or a
/// type does not check against the file's materials.
pub fn read(file: &Value) -> Result<Library, LibraryError> {
    let data = file.get("data").and_then(Value::as_array).ok_or_else(|| LibraryError::Unreadable("no data".into()))?;
    // the attributes per path, in the order the paths first appear
    let mut order: Vec<&str> = Vec::new();
    let mut composed: std::collections::HashMap<&str, Attributes> = std::collections::HashMap::new();
    for node in data {
        let Some(path) = node.get("path").and_then(Value::as_str) else { continue };
        let attributes = composed.entry(path).or_insert_with(|| {
            order.push(path);
            Attributes::default()
        });
        if let Some(own) = node.get("attributes").and_then(Value::as_object) {
            attributes.lay(own);
        }
    }
    let mut library = Library::default();
    let mut buildups: Vec<(BuildUp, Option<String>)> = Vec::new();
    let mut linear_types: Vec<LinearType> = Vec::new();
    let mut system_types: Vec<SystemType> = Vec::new();
    let mut object_types: Vec<crate::object::ObjectType> = Vec::new();
    let mut connection_types: Vec<crate::connection::ConnectionType> = Vec::new();
    let mut service_types: Vec<crate::service::ServiceType> = Vec::new();
    let mut cover_types: Vec<crate::service::CoverType> = Vec::new();
    let mut aspects: Vec<crate::aspect::Aspect> = Vec::new();
    // the nodes that name a material by its code alone
    let mut coded: Vec<(&str, &Attributes)> = Vec::new();
    for path in order {
        let attributes = &composed[path];
        if let Some(detail) = attributes.get(DETAIL) {
            library.detail = serde_json::from_value(detail.clone()).ok();
        }
        for (name, value) in &attributes.0 {
            if let Some(kind) = crate::aspect::Kind::of_attribute(name) {
                aspects.push(crate::aspect::Aspect::read(path, kind, value)?);
            }
        }
        // (a material of another program has no key: it is read by its IFC code)
        if let Some(own) = attributes.get(MATERIAL).filter(|own| own.get("key").is_some()) {
            let material: Material = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("material {path}: {e}")))?;
            library.add_material(material)?;
        } else if let Some(code) = attributes.get("bsi::ifc::material").and_then(|m| m.get("code").or(Some(m))).and_then(Value::as_str) {
            coded.push((code, attributes));
        }
        if let Some(own) = attributes.get(nlsfb::CLASSIFICATION).and_then(|own| own.get("system").and_then(Value::as_str).is_none_or(|system| system == "NL-SfB").then_some(own)) {
            let code: Code = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("code {path}: {e}")))?;
            library.add_code(code)?;
            continue;
        }
        if let Some(own) = attributes.get(crate::annotate::DRAWING_SET) {
            let set: crate::annotate::DrawingSet = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("drawing set {path}: {e}")))?;
            library.add_drawing_set(set)?;
            continue;
        }
        if let Some(own) = attributes.get(crate::template::VIEW_TEMPLATE) {
            let template: crate::template::ViewTemplate = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("view template {path}: {e}")))?;
            library.add_view_template(template)?;
            continue;
        }
        // the code the node has as an element would, when it is one
        let class = attributes.get(nlsfb::CLASS).and_then(nlsfb::code_in).map(str::to_string);
        if let Some(own) = attributes.get(BUILDUP) {
            let buildup: BuildUp = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("type {path}: {e}")))?;
            buildups.push((buildup, class.clone()));
        }
        if let Some(own) = attributes.get(LINEAR_TYPE) {
            let mut linear: LinearType = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("type {path}: {e}")))?;
            // its profile as IFC has it is its profile, when the node has one; one that was
            // changed there is a profile of the steel table only when it is named as one and
            // is that one
            if let Some((as_ifc, profile)) = attributes.get(PROFILE).or_else(|| attributes.get(LEGACY_PROFILE)).and_then(|as_ifc| Some((as_ifc, profile_of(as_ifc)?))) {
                if !profile.same(&linear.profile) {
                    let table = as_ifc.get("ProfileName").and_then(Value::as_str).and_then(steel).filter(|table| table.shape.same(&profile));
                    linear.designation = table.map(|table| table.designation.clone());
                    linear.profile = table.map_or(profile, |table| table.shape.clone());
                }
            }
            if let Some(class) = &class {
                linear.code = Some(class.clone()).filter(|class| class != linear.rule_code());
            }
            linear_types.push(linear);
        }
        if let Some(own) = attributes.get(crate::object::OBJECT_TYPE) {
            let mut object: crate::object::ObjectType = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("type {path}: {e}")))?;
            if let Some(class) = &class {
                object.code = Some(class.clone()).filter(|class| class != object.group.code());
            }
            object_types.push(object);
        }
        if let Some(own) = attributes.get(crate::connection::CONNECTION_TYPE) {
            let mut connection: crate::connection::ConnectionType = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("type {path}: {e}")))?;
            if let Some(class) = &class {
                connection.code = Some(class.clone()).filter(|class| Some(class.as_str()) != connection.family.code());
            }
            connection_types.push(connection);
        }
        if let Some(own) = attributes.get(crate::service::SERVICE_TYPE) {
            let mut service: crate::service::ServiceType = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("type {path}: {e}")))?;
            if let Some(class) = &class {
                service.code = Some(class.clone()).filter(|class| class != service.carrier.code());
            }
            service_types.push(service);
        }
        if let Some(own) = attributes.get(crate::standard::HATCH_STANDARD) {
            let mut standard: crate::standard::HatchStandard = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("hatch standard {path}: {e}")))?;
            // (as written: the chosen one stays chosen; one the suite brings has the suite's
            // name for it, whatever an older file called it)
            if let Some(ours) = crate::standard::starter().into_iter().find(|s| s.key == standard.key && s.set == standard.set) {
                standard.names = ours.names;
            }
            standard.check()?;
            if library.hatch_standards.iter().any(|s| s.key == standard.key) {
                return Err(LibraryError::Duplicate(standard.key));
            }
            library.hatch_standards.push(standard);
        }
        if let Some(own) = attributes.get(crate::service::COVER_TYPE) {
            cover_types.push(serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("type {path}: {e}")))?);
        }
        if let Some(own) = attributes.get(SYSTEM_TYPE) {
            let mut system: SystemType = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("type {path}: {e}")))?;
            if let Some(class) = &class {
                system.code = Some(class.clone()).filter(|class| class != system.rule_code());
            }
            system_types.push(system);
        }
    }
    // an element says what it is made of by the same code, and may stand before the material: the
    // library's own materials go first, then the nodes of a material, then what only an element names
    coded.sort_by_key(|(_, attributes)| attributes.get("bsi::ifc::class").is_some());
    for (code, attributes) in coded {
        if library.material(code).is_none() {
            let name = attributes.get("bsi::ifc::prop::Name").and_then(Value::as_str).unwrap_or(code);
            let colour = attributes
                .get("bsi::ifc::presentation::diffuseColor")
                .and_then(|c| serde_json::from_value::<[f64; 3]>(c.clone()).ok())
                .map_or([175, 182, 195], |c| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
            library.add_material(Material::new(code, Names::same(name), HatchKind::Generic, colour))?;
        }
    }
    // a build-up's rule needs the materials, which may stand after it in the file
    for (mut b, class) in buildups {
        if let Some(class) = class {
            b.code = Some(class).filter(|class| class != b.rule_code(&library.materials));
        }
        library.add_buildup(b)?;
    }
    for t in linear_types {
        library.add_linear_type(t)?;
    }
    for t in system_types {
        library.add_system_type(t)?;
    }
    // (an object names its material, which may stand after it in the file)
    for o in object_types {
        library.add_object_type(o)?;
    }
    for c in connection_types {
        library.add_connection_type(c)?;
    }
    for s in service_types {
        library.add_service_type(s)?;
    }
    for c in cover_types {
        library.add_cover_type(c)?;
    }
    // an aspect on a node that is no item of the library (a material without the library's own
    // data is one) is left out
    if let Some(links) = composed.values().find_map(|attributes| attributes.get(LINKS)).or_else(|| composed.values().find_map(|attributes| attributes.get(LEGACY_LINKS))) {
        library.adopt_links(links);
    }
    let items = library.item_paths();
    for a in aspects.into_iter().filter(|a| items.contains(&a.item)) {
        library.set_aspect(a)?;
    }
    Ok(library)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nodes_fit_the_shared_schema_and_a_material_without_a_key_is_no_fault() {
        let nodes = nodes(&Library::starter());
        for node in &nodes {
            let attributes = node["attributes"].as_object().unwrap();
            if let Some(class) = attributes.get("bsi::ifc::class") {
                assert!(class["uri"].as_str().is_some_and(|uri| uri.ends_with(class["code"].as_str().unwrap())), "{node}");
            }
            if let Some(material) = attributes.get(MATERIAL) {
                assert!(material["name"].is_string(), "{node}");
            }
        }
        // what another program says of a material, its name alone, is no material of the library
        let read = read(&json!({"data": [{"path": "m", "attributes": {MATERIAL: {"name": "brick"}}}]})).expect("a file of another program");
        assert!(read.materials.is_empty());
    }
    use crate::buildup::{Layer, Role};
    use crate::profile::LinearRole;

    fn reread(library: &Library) -> Library {
        let text = serde_json::to_string(&file(library, "test.ifcx", "test", "2026-11-09T00:00:00Z")).unwrap();
        read(&serde_json::from_str(&text).unwrap()).unwrap()
    }

    #[test]
    fn a_library_reads_back_as_it_was_written() {
        let mut library = Library::starter();
        // a thickness that is no round number of millimetres
        library.add_buildup(BuildUp::new("wall.odd", Role::Wall, vec![Layer::new("timber", 0.1 / 3.0)])).unwrap();
        // steel profiles with tapered flanges and corner radii
        for (id, role, designation) in [("beam.ipn-200", LinearRole::Beam, "IPN 200"), ("column.shs", LinearRole::Column, "SHS 100x100x5"), ("member.l", LinearRole::Member, "L 100x50x8")] {
            library.add_linear_type(LinearType::steel(id, role, designation).unwrap()).unwrap();
        }
        assert_eq!(reread(&library), library);
    }

    #[test]
    fn materials_and_types_are_ifc_nodes() {
        let library = Library::starter();
        let nodes = nodes(&library);
        let concrete = nodes.iter().find(|n| n["path"] == material_path("concrete")).unwrap();
        assert_eq!(concrete["attributes"]["bsi::ifc::material"]["code"], "concrete");
        assert_eq!(concrete["attributes"]["bsi::ifc::prop::Name"], "concrete");
        let roof = nodes.iter().find(|n| n["path"] == buildup_path("roof.flat-concrete-pir")).unwrap();
        assert_eq!(roof["attributes"]["bsi::ifc::class"]["code"], "IfcSlabType");
        assert_eq!(roof["attributes"]["bsi::ifc::prop::PredefinedType"], "ROOF");
        assert_eq!(roof["attributes"]["bsi::ifc::prop::Name"], "PIR insulation-concrete 320");
        assert_eq!(roof["attributes"][BUILDUP]["layers"][0]["material"], "insulation-pir");
        let pipe = nodes.iter().find(|n| n["path"] == linear_type_path("pipe.generic-110")).unwrap();
        assert_eq!(pipe["attributes"]["bsi::ifc::class"]["code"], "IfcPipeSegmentType");
        assert_eq!(pipe["attributes"]["bsi::ifc::prop::Name"], "Generic round 110");
        assert_eq!(pipe["attributes"][LINEAR_TYPE]["profile"]["kind"], "circle");
        assert_eq!(pipe["attributes"][PROFILE], json!({"class": "IfcCircleProfileDef", "ProfileType": "AREA", "Radius": 0.055}));
        let masonry = nodes.iter().find(|n| n["path"] == system_type_path("system.masonry-waal-stretcher")).unwrap();
        assert_eq!(masonry["attributes"]["bsi::ifc::class"]["code"], "IfcWallType");
        assert_eq!(masonry["attributes"]["bsi::ifc::prop::Name"], "Brickwork 100 220×62.5 stretcher bond");
        assert_eq!(masonry["attributes"][SYSTEM_TYPE]["grid"]["pattern"], "running_bond");
        let ceiling = nodes.iter().find(|n| n["path"] == system_type_path("system.ceiling-600x600")).unwrap();
        assert_eq!(ceiling["attributes"]["bsi::ifc::prop::PredefinedType"], "CEILING");
        assert_eq!(nodes.len(), library.materials.len() + library.buildups.len() + library.linear_types.len() + library.system_types.len() + library.codes.len() + library.drawing_sets.len() + library.view_templates.len() + library.object_types.len() + library.connection_types.len() + library.service_types.len() + library.cover_types.len() + library.hatch_standards.len());
        // paths are stable
        assert_eq!(nodes, self::nodes(&Library::starter()));
    }

    #[test]
    fn a_profile_is_written_as_ifc_has_it_and_read_from_there() {
        let mut library = Library::starter();
        library.add_linear_type(LinearType::steel("beam.hea-200", LinearRole::Beam, "HEA 200").unwrap()).unwrap();
        let path = linear_type_path("beam.hea-200");
        let node = nodes(&library).into_iter().find(|n| n["path"] == path).unwrap();
        // the definition's class, what kind of profile it is, its name, and its attributes by
        // their IFC names, in metres
        let expected = json!({
            "class": "IfcIShapeProfileDef", "ProfileType": "AREA", "ProfileName": "HEA 200",
            "OverallWidth": 0.2, "OverallDepth": 0.19, "WebThickness": 0.0065, "FlangeThickness": 0.01, "FilletRadius": 0.018, "FlangeSlope": 0.0,
        });
        assert_eq!(node["attributes"][PROFILE], expected);
        assert_eq!(profile_of(&expected).as_ref(), Some(&steel("HEA 200").unwrap().shape));
        // a later layer changes the profile by its IFC attributes: it is that profile, and no
        // profile of the steel table any more
        let layered = |later: Value| {
            let mut data = nodes(&library);
            data.push(json!({"path": path, "attributes": {PROFILE: later}}));
            json!({ "data": data })
        };
        let read_with = |later: Value| read(&layered(later)).unwrap();
        // a file from before the shared schema had its name for a profile is read the same
        let mut shallow = expected.clone();
        shallow["OverallDepth"] = json!(0.15);
        let old: Value = serde_json::from_str(&layered(shallow.clone()).to_string().replace(PROFILE, LEGACY_PROFILE)).unwrap();
        assert_eq!(read(&old).unwrap(), read_with(shallow));
        let mut deeper = expected.clone();
        deeper["OverallDepth"] = json!(0.25);
        let changed = read_with(deeper);
        let t = changed.linear_type("beam.hea-200").unwrap();
        assert!(matches!(t.profile, ProfileShape::I { h, b, .. } if h == 0.25 && b == 0.2));
        assert_eq!((t.designation.as_deref(), changed.linear_name("beam.hea-200", Lang::En).as_deref()), (None, Some("Steel 200x250")));
        // another profile of the table, named as one: that profile of the table
        let heb = profile_value(&steel("HEB 300").unwrap().shape, Some("HEB 300"));
        assert_eq!(read_with(heb).linear_type("beam.hea-200").unwrap(), &LinearType::steel("beam.hea-200", LinearRole::Beam, "HEB 300").unwrap());
        // what IFC leaves optional may be missing: no fillet, no slope, an angle of equal legs
        let plain = read_with(json!({"class": "IfcIShapeProfileDef", "OverallWidth": 0.1, "OverallDepth": 0.3, "WebThickness": 0.01, "FlangeThickness": 0.02, "FlangeSlope": null}));
        assert_eq!(plain.linear_type("beam.hea-200").unwrap().profile, ProfileShape::I { h: 0.3, b: 0.1, tw: 0.01, tf: 0.02, r: 0.0, slope: 0.0 });
        assert_eq!(profile_of(&json!({"class": "IfcLShapeProfileDef", "Depth": 0.08, "Thickness": 0.008})), Some(ProfileShape::L { h: 0.08, b: 0.08, t: 0.008, r1: 0.0, r2: 0.0 }));
        // a definition the library does not hold, or one that lacks what IFC requires, leaves
        // the type as it was; so does a node without the attribute, as older files have them
        for other in [json!({"class": "IfcZShapeProfileDef", "Depth": 0.2}), json!({"class": "IfcCircleProfileDef"}), json!({"class": "IfcRectangleProfileDef", "XDim": 0.2}), Value::Null] {
            assert_eq!(read_with(other).linear_type("beam.hea-200"), library.linear_type("beam.hea-200"));
        }
        // a profile that cannot be made is refused, as a type that does not check is
        assert!(matches!(read(&layered(json!({"class": "IfcCircleProfileDef", "Radius": 0.0}))), Err(LibraryError::BadProfile(_))));
    }

    #[test]
    fn a_project_file_gives_its_types_and_plain_material_nodes() {
        // a project file: an element, a plain IFC5 material node and one of our types
        let mut wall_type = nodes(&Library::starter()).into_iter().find(|n| n["path"] == buildup_path("wall.brick-100")).unwrap();
        wall_type["attributes"][BUILDUP]["layers"][0]["material"] = json!("BRICK");
        let file = json!({"data": [
            {"path": "w1", "inherits": {"material": "m1"}, "attributes": {"bsi::ifc::class": {"code": "IfcWall"}}},
            {"path": "m1", "attributes": {"bsi::ifc::material": {"code": "BRICK"}, "bsi::ifc::presentation::diffuseColor": [0.8, 0.4, 0.2]}},
            wall_type,
        ]});
        let library = read(&file).unwrap();
        assert_eq!(library.materials.len(), 1);
        assert_eq!(library.materials[0].key, "BRICK");
        assert_eq!(library.materials[0].colour, [204, 102, 51]);
        assert_eq!(library.buildups.len(), 1);
        assert_eq!(library.name("wall.brick-100", Lang::Nl).unwrap(), "BRICK 100");
    }

    #[test]
    fn later_nodes_of_a_path_win_and_null_removes() {
        let concrete = material_node(&Library::starter().materials[0]);
        let path = concrete["path"].clone();
        let mut renamed = Library::starter().materials[0].clone();
        renamed.names.nl = "gewapend beton".into();
        let file = json!({"data": [concrete, {"path": path, "attributes": {MATERIAL: renamed}}]});
        assert_eq!(read(&file).unwrap().materials[0].names.nl, "gewapend beton");
        let gone = json!({"data": [material_node(&Library::starter().materials[0]), {"path": path, "attributes": {MATERIAL: null, "bsi::ifc::material": null}}]});
        assert!(read(&gone).unwrap().materials.is_empty());
    }

    #[test]
    fn a_file_that_is_no_library_is_refused_with_its_reason() {
        assert!(matches!(read(&json!({"header": {}})), Err(LibraryError::Unreadable(_))));
        let broken = json!({"data": [{"path": "t", "attributes": {BUILDUP: {"id": "x", "role": "wall", "layers": [{"material": "nothing", "thickness": 0.1}]}}}]});
        assert_eq!(read(&broken), Err(LibraryError::UnknownMaterial("nothing".into())));
        let wrong = json!({"data": [{"path": "t", "attributes": {BUILDUP: {"id": "x", "role": "door"}}}]});
        assert!(matches!(read(&wrong), Err(LibraryError::Unreadable(_))));
    }
}

#[cfg(test)]
mod code_tests {
    use super::*;
    use crate::material::Names;

    #[test]
    fn codes_are_written_on_every_type_and_read_from_there() {
        let mut library = Library::starter();
        library.add_code(Code { code: "22.11".into(), names: Names::new("binnenwanden, niet constructief, massief", "internal walls, non-loadbearing, solid", "x", "y") }).unwrap();
        library.buildups.iter_mut().find(|b| b.id == "wall.metal-stud-75").unwrap().code = Some("22.11".into());
        let written = file(&library, "codes.ifcx", "test", "2026-11-19T00:00:00Z");
        let node = |path: String| written["data"].as_array().unwrap().iter().find(|n| n["path"] == path).unwrap().clone();
        // a type's node has its code as an element has it, its own or the rule's
        assert_eq!(node(buildup_path("wall.metal-stud-75"))["attributes"]["nlsfb::class"]["code"], "22.11");
        assert_eq!(node(buildup_path("wall.cavity-pir-360"))["attributes"]["nlsfb::class"]["code"], "21");
        let column = library.linear_types.iter().find(|t| t.role == crate::LinearRole::Column).unwrap().id.clone();
        assert_eq!(node(linear_type_path(&column))["attributes"]["nlsfb::class"], nlsfb::class_value("28"));
        // a code of the library is a node of its own
        let code = node(nlsfb::code_path("22.11"));
        assert_eq!((code["attributes"]["nlsfb::class"]["code"].as_str(), code["attributes"]["bsi::ifc::prop::Name"].as_str()), (Some("22.11"), Some("internal walls, non-loadbearing, solid")));
        let read_back = read(&written).unwrap();
        assert_eq!(read_back, library);
        assert_eq!(read_back.coded("22.11", false), ["wall.metal-stud-75"]);
        assert!(read_back.coded("22", true).contains(&"wall.metal-stud-75") && !read_back.coded("22", false).contains(&"wall.metal-stud-75"));

        // another program changes the code on the node: the type has it as its own
        let mut changed = written.clone();
        let path = buildup_path("wall.cavity-pir-360");
        for n in changed["data"].as_array_mut().unwrap() {
            if n["path"] == path {
                n["attributes"]["nlsfb::class"] = json!({"code": "21.22"});
            }
        }
        let read_changed = read(&changed).unwrap();
        assert_eq!(read_changed.buildup("wall.cavity-pir-360").unwrap().code.as_deref(), Some("21.22"));
        // and one set back to the rule's has none of its own
        for n in changed["data"].as_array_mut().unwrap() {
            if n["path"] == buildup_path("wall.metal-stud-75") {
                n["attributes"]["nlsfb::class"] = json!({"code": "21"});
            }
        }
        assert_eq!(read(&changed).unwrap().buildup("wall.metal-stud-75").unwrap().code, None);
    }

    #[test]
    fn an_element_that_stands_before_its_material_does_not_take_its_place() {
        let library = Library::starter();
        let wall = |code: &str| json!({"path": format!("wall of {code}"), "attributes": {"bsi::ifc::class": {"code": "IfcWall"}, "bsi::ifc::prop::Name": "Wall 1", "bsi::ifc::material": {"code": code}}});
        let mut data = vec![wall("concrete"), wall("cork")];
        data.extend(nodes(&library));
        // (a material of another program, by its code alone)
        data.push(json!({"path": "cork", "attributes": {"bsi::ifc::prop::Name": "Cork", "bsi::ifc::material": {"code": "cork"}}}));
        let read = read(&json!({ "data": data })).unwrap();
        assert_eq!(read.material("concrete"), library.material("concrete"));
        assert_eq!(read.material("cork").unwrap().name(Lang::En), "Cork", "named by its own node, not by the wall");
        assert_eq!((read.materials.len(), read.buildups.len()), (library.materials.len() + 1, library.buildups.len()));
    }

    #[test]
    fn one_code_has_many_types_and_a_library_takes_the_codes_of_another() {
        let library = Library::starter();
        let walls = library.coded("21", false);
        assert!(walls.len() > 3 && walls.contains(&"wall.cavity-pir-360"), "{walls:?}");
        assert_eq!(library.code_name("21", Lang::Nl).as_deref(), Some("buitenwanden"));
        assert_eq!(library.code_name("21.22", Lang::En).as_deref(), Some("external walls"), "a code the library lacks is named by its group");
        let mut other = Library::default();
        other.add_code(Code { code: "21.22".into(), names: Names::same("spouwwanden") }).unwrap();
        let mut project = Library::starter();
        project.merge(&other);
        assert_eq!(project.code_name("21.22", Lang::Nl).as_deref(), Some("spouwwanden"));
        let at = project.codes.iter().position(|c| c.code == "21.22").unwrap();
        assert_eq!((project.codes[at - 1].code.as_str(), project.codes[at + 1].code.as_str()), ("21", "22"), "codes stand in order");
        assert_eq!(project.add_code(Code { code: "21.22".into(), names: Names::same("x") }), Err(LibraryError::Duplicate("21.22".into())));
        assert_eq!(project.add_code(Code { code: "wand".into(), names: Names::same("x") }), Err(LibraryError::BadCode("wand".into())));
    }
}
