//! What a model holds beside its elements, its drawings and its library, in an IFCX file: the
//! information of its project (with where it lies in the world), its phases, spaces, schedules and
//! saved views, how its views draw its elements, its structural analysis models, and the sheets and
//! drawings of the file it came from ([`ifcx_sheets`]). A model that
//! was read from another format is saved as IFCX with all of it, and has it again when that file
//! is opened.
//!
//! It stands on nodes of its own beside the tree of the project, in attributes of the suite
//! (`openaec::obs::*`); an analysis model on a node each, as `sam-json` has it. What says something
//! of elements names them by the paths of their nodes ([`Named`]), which the reader turns back
//! into its own numbers ([`put_back`]).

use super::ifcx::made_here;
use super::ifcx_sheets;
use crate::document::{uuid, Document, SITE_REFERENCE_KEY};
use crate::hatching::{Look, Whole};
use crate::model::{Later, Model, ProjectData, SavedView, Schedule, ScheduleRow};
use crate::phasing::Phasing;
use base64::{engine::general_purpose::STANDARD, Engine};
use bim_structural::{exchange, AnalysisModel, NodeOrigin, SamDocument};
use glam::DVec3;
use iced::widget::image::Handle;
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// The project's information: rows of a name and a value.
pub const INFORMATION: &str = "openaec::obs::information";
/// The names of its phases, in order.
pub const PHASES: &str = "openaec::obs::phases";
/// The phase each element is made in and goes in (places in [`PHASES`]), and that of each view.
pub const PHASING: &str = "openaec::obs::phasing";
/// The spaces the file tells of, besides those that are drawn.
pub const SPACES: &str = "openaec::obs::spaces";
/// The schedules, with their rows as the file they came from has them.
pub const SCHEDULES: &str = "openaec::obs::schedules";
/// The views saved in the file, and the ways they are ordered.
pub const VIEWS: &str = "openaec::obs::savedViews";
/// How the views draw the elements otherwise than their materials say, and what else of the
/// file's own drawing goes along.
pub const DRAWN: &str = "openaec::obs::drawnAs";
/// A structural analysis model.
pub const ANALYSIS: &str = "openaec::obs::analysisModel";

/// The paths of the nodes of the elements of a model, by their numbers: one drawn on several
/// layers has a node on each.
struct Named(HashMap<u64, Vec<String>>);

impl Named {
    fn of(model: &Model, path: &dyn Fn(usize, u64) -> String) -> Named {
        let mut named: HashMap<u64, Vec<String>> = HashMap::new();
        for (li, layer) in model.layers.iter().enumerate().filter(|(_, l)| !l.points) {
            let mut seen = std::collections::HashSet::new();
            for &(id, _, _) in layer.elements.iter().chain(&layer.line_elements).filter(|e| seen.insert(e.0)) {
                // (a modelled element is written once, where it is drawn first)
                if !(named.contains_key(&id) && made_here(model, id)) {
                    named.entry(id).or_default().push(path(li, id));
                }
            }
        }
        Named(named)
    }

    fn paths(&self, id: u64) -> &[String] {
        self.0.get(&id).map_or(&[], Vec::as_slice)
    }

    fn first(&self, id: u64) -> Option<&String> {
        self.paths(id).first()
    }

    fn all<'a>(&self, ids: impl IntoIterator<Item = &'a u64>) -> Value {
        ids.into_iter().flat_map(|id| self.paths(*id)).cloned().collect::<Vec<String>>().into()
    }
}

/// The nodes that hold what `model` has beside its elements, in the file `file_name`; `path` is
/// the path of the node of an element on a layer.
pub(super) fn nodes(model: &Model, document: &Document, file_name: &str, path: &dyn Fn(usize, u64) -> String) -> Vec<Value> {
    let project = &model.project;
    let named = std::cell::OnceCell::new();
    let named = || named.get_or_init(|| Named::of(model, path));
    let mut own = Map::new();
    let mut keep = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            own.insert(name.into(), value);
        }
    };
    keep(INFORMATION, some(information(model)));
    // (the phases of what the Modeller made are the document's, and its elements say theirs; what
    // it took over of a file has them from there, as the views of that file ask them)
    let of_file = !project.phasing.views.is_empty();
    let mut phased: Vec<(u64, (u16, Option<u16>))> = project.phasing.elements.iter().filter(|(id, _)| of_file || !made_here(model, **id)).map(|(id, said)| (*id, *said)).collect();
    phased.sort_unstable();
    let phasing = !(phased.is_empty() && project.phasing.views.is_empty());
    let phases = project.phases.strip_suffix(document.phases()).filter(|own| !(phasing && own.is_empty())).unwrap_or(&project.phases);
    keep(PHASES, some(phases.to_vec()));
    if phasing {
        let elements: Vec<Value> = phased.iter().flat_map(|(id, (made, gone))| named().paths(*id).iter().map(move |path| json!([path, made, gone]))).collect();
        let views: BTreeMap<_, _> = project.phasing.views.iter().collect();
        keep(PHASING, Some(json!({ "elements": elements, "halftone": project.phasing.halftone, "views": views.into_iter().collect::<Vec<_>>() })));
    }
    keep(SPACES, some(project.rooms.clone()));
    keep(SCHEDULES, project.schedules.get().filter(|all| !all.is_empty()).map(|all| schedules(all, named())));
    if !model.views.is_empty() {
        let mut views = model.views.clone();
        if let Some(file) = one_source(model, views.iter().map(|v| v.name.as_str())) {
            views.iter_mut().for_each(|v| v.name = v.name[file..].to_string());
        }
        keep(VIEWS, Some(json!({ "views": views, "orders": project.view_orders, "order": project.view_order })));
    }
    keep(DRAWN, drawn(model, &named));
    let mut nodes = Vec::new();
    if !own.is_empty() {
        nodes.push(json!({ "path": uuid(&format!("{file_name}/beside")), "attributes": own }));
    }
    nodes.extend(analysis(model, file_name, &named));
    nodes.extend(ifcx_sheets::nodes(model, file_name));
    nodes
}

/// A list as a value, where there is something in it.
fn some<T: serde::Serialize>(all: Vec<T>) -> Option<Value> {
    (!all.is_empty()).then(|| json!(all))
}

/// How many bytes of each of `names` say what file it came from, where they all came from one:
/// models that are shown together have the name of their file before what they say, and a file of
/// one of them, saved time after time, would have it once more every time.
pub(super) fn one_source<'a>(model: &Model, mut names: impl Iterator<Item = &'a str>) -> Option<usize> {
    const SPLIT: &str = " / ";
    if !model.is_combined() {
        return None;
    }
    let first = names.next()?;
    let file = &first[..first.find(SPLIT)? + SPLIT.len()];
    names.all(|name| name.starts_with(file)).then_some(file.len())
}

/// What the project's information says, without what a reader says of the file it read.
fn information(model: &Model) -> Vec<[&str; 2]> {
    let rows = &model.project.info;
    let from = one_source(model, rows.iter().map(|(name, _)| name.as_str())).unwrap_or(0);
    let of_file = |name: &str| {
        let name = name.rsplit(" / ").next().unwrap_or(name);
        // (the site has its height)
        name.starts_with("IFCX ") || name == SITE_REFERENCE_KEY || name == "Not aligned"
    };
    rows.iter().filter(|(name, _)| !of_file(name)).map(|(name, value)| [&name[from..], value.as_str()]).collect()
}

fn schedules(all: &[Schedule], named: &Named) -> Value {
    // an image stands in many rows: each is written once
    let mut pictures: Vec<String> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut known: HashMap<_, Option<usize>> = HashMap::new();
    let mut picture = |image: &Handle| -> Option<usize> {
        *known.entry(image.id()).or_insert_with(|| {
            let text = STANDARD.encode(encoded(image)?);
            Some(*at.entry(text).or_insert_with_key(|text| {
                pictures.push(text.clone());
                pictures.len() - 1
            }))
        })
    };
    let tables: Vec<Value> = all.iter().map(|table| {
        let rows: Vec<Value> = table.rows.iter().map(|row| {
            let mut out = json!({ "cells": row.cells });
            let images: Vec<Value> = row.images.iter().enumerate().filter_map(|(column, image)| Some(json!([column, picture(image.as_ref()?)?]))).collect();
            if !images.is_empty() {
                out["images"] = images.into();
            }
            if !row.elements.is_empty() {
                out["elements"] = named.all(&row.elements);
            }
            if row.total {
                out["total"] = true.into();
            }
            out
        }).collect();
        json!({ "name": table.name, "title": table.title, "columns": table.columns, "computed": table.computed, "rows": rows })
    }).collect();
    json!({ "tables": tables, "images": pictures })
}

/// An image as the bytes of a file: one of pixels as PNG.
pub(crate) fn encoded(image: &Handle) -> Option<Vec<u8>> {
    match image {
        Handle::Path(_, path) => std::fs::read(path).ok(),
        Handle::Bytes(_, bytes) => Some(bytes.to_vec()),
        Handle::Rgba { width, height, pixels, .. } => png(*width, *height, pixels),
    }
}

/// Pixels (RGBA) as a PNG file.
pub(super) fn png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some(bytes.into_inner())
}

/// How the views draw the elements, and what the file says of its own drawing.
fn drawn<'a>(model: &Model, named: &dyn Fn() -> &'a Named) -> Option<Value> {
    let project = &model.project;
    let mut own = Map::new();
    if !project.joins.is_empty() {
        let joins: BTreeSet<&(u64, u64)> = project.joins.iter().collect();
        own.insert("joins".into(), joins.into_iter().filter_map(|(a, b)| Some(json!([named().first(*a)?, named().first(*b)?]))).collect());
    }
    if !project.switched_off.is_empty() {
        let views: BTreeMap<&String, BTreeSet<&u64>> = project.switched_off.iter().map(|(view, off)| (view, off.iter().collect())).collect();
        own.insert("switchedOff".into(), views.into_iter().map(|(view, off)| json!([view, named().all(off)])).collect());
    }
    if !project.looks.is_empty() {
        let views: BTreeMap<_, _> = project.looks.iter().collect();
        let views = views.into_iter().map(|(view, looks)| {
            // a filter of a view gives many elements one look
            let mut alike: Vec<(&Look, Vec<u64>)> = Vec::new();
            for (id, look) in looks.iter().collect::<BTreeMap<_, _>>() {
                match alike.iter_mut().find(|(other, _)| *other == look) {
                    Some((_, ids)) => ids.push(*id),
                    None => alike.push((look, vec![*id])),
                }
            }
            json!([view, alike.into_iter().map(|(look, ids)| json!([look_value(look), named().all(&ids)])).collect::<Vec<_>>()])
        });
        own.insert("looks".into(), views.collect());
    }
    if let Some(earth) = &project.earth {
        own.insert("earth".into(), json!(earth));
    }
    if let Some(section) = &project.section {
        own.insert("section".into(), json!(section));
    }
    if !project.dots.is_empty() {
        own.insert("dots".into(), json!(project.dots));
    }
    // (those of a modelled project are its library's)
    if project.types.is_empty() && !project.cut_patterns.is_empty() {
        own.insert("cutPatterns".into(), json!(project.cut_patterns.iter().collect::<BTreeMap<_, _>>()));
    }
    (!own.is_empty()).then_some(Value::Object(own))
}

fn look_value(look: &Look) -> Value {
    let ink = |ink: &crate::drawing::Ink| json!([ink.color, ink.width]);
    let whole = look.whole.map(|whole| match whole {
        Whole::Plain => "plain",
        Whole::Main => "main",
        Whole::Parts => "parts",
    });
    json!({
        "halftone": look.halftone, "pattern": look.pattern, "color": look.color, "behind": look.behind,
        "noPattern": look.no_pattern, "noBehind": look.no_behind, "cutLine": ink(&look.cut_line), "seenLine": ink(&look.seen_line),
        "pens": look.pens, "surface": look.surface, "transparency": look.transparency, "whole": whole,
    })
}

fn look_of(value: &Value) -> Look {
    fn of<T: DeserializeOwned + Default>(value: &Value, name: &str) -> T {
        serde_json::from_value(value[name].clone()).unwrap_or_default()
    }
    let ink = |name: &str| {
        let (color, width) = of(value, name);
        crate::drawing::Ink { color, width }
    };
    Look {
        halftone: of(value, "halftone"),
        pattern: of(value, "pattern"),
        color: of(value, "color"),
        behind: of(value, "behind"),
        no_pattern: of(value, "noPattern"),
        no_behind: of(value, "noBehind"),
        cut_line: ink("cutLine"),
        seen_line: ink("seenLine"),
        pens: of(value, "pens"),
        surface: of(value, "surface"),
        transparency: of(value, "transparency"),
        whole: match value["whole"].as_str() {
            Some("plain") => Some(Whole::Plain),
            Some("main") => Some(Whole::Main),
            Some("parts") => Some(Whole::Parts),
            _ => None,
        },
    }
}

/// The physical elements an analysis model names, wherever it does.
fn physical(model: &mut AnalysisModel) -> impl Iterator<Item = &mut u64> {
    let origins = model.nodes.iter_mut().filter_map(|node| match &mut node.origin {
        NodeOrigin::DerivedFromPhysical { element, .. } => Some(element),
        NodeOrigin::Analytical => None,
    });
    origins
        .chain(model.members.iter_mut().flat_map(|member| &mut member.links))
        .chain(model.surfaces.iter_mut().flat_map(|surface| &mut surface.links))
        .chain(model.links.iter_mut().map(|link| &mut link.physical))
}

/// A node for each analysis model: the model itself, where in the world the zero lies it is drawn
/// about, and the elements it names.
fn analysis<'a>(model: &'a Model, file_name: &'a str, named: &'a dyn Fn() -> &'a Named) -> impl Iterator<Item = Value> + 'a {
    model.structural.iter().enumerate().map(move |(k, part)| {
        let mut own = (*part.doc).clone();
        let origin = model.origins.get(part.model as usize).copied().unwrap_or_default();
        let zero = origin.anchor.unwrap_or_default() - origin.shift;
        // (among several models its numbers are those of its own file, which are not told apart)
        let elements: BTreeSet<u64> = if model.is_combined() { BTreeSet::new() } else { physical(&mut own).map(|id| *id).collect() };
        let elements: Vec<Value> = elements.into_iter().filter_map(|id| Some(json!([id, named().first(id)?]))).collect();
        // (`sam-json` has no place for the format it was read from)
        let (name, format) = (own.name.clone(), own.source.format.clone());
        let held = exchange::to_wire(&SamDocument { origin: DVec3::ZERO, source: own.source.clone(), models: vec![own] });
        json!({ "path": uuid(&format!("{file_name}/analysis/{k}")), "attributes": { "bsi::ifc::prop::Name": name, ANALYSIS: { "number": k, "zero": zero.to_array(), "elements": elements, "format": format, "model": held } } })
    })
}

/// What was read of [`nodes`] besides the project itself.
#[derive(Default)]
pub struct Back {
    pub views: Vec<SavedView>,
    pub structural: Vec<AnalysisModel>,
    /// The attributes that could not be read.
    pub wrong: Vec<&'static str>,
}

/// Puts what the nodes of a file hold (each attribute by its name) into `project`; `elements` are
/// the elements of each node of the file.
pub fn put_back(held: Vec<(&'static str, Value)>, elements: &HashMap<Rc<str>, Vec<u64>>, project: &mut ProjectData) -> Back {
    let mut back = Back::default();
    let mut parts: Vec<(u64, DVec3, AnalysisModel)> = Vec::new();
    let mut sheets = ifcx_sheets::Read::default();
    for (name, value) in held {
        let taken = match ifcx_sheets::Read::takes(name) {
            true => sheets.take(name, &value),
            false => take(name, value, elements, project, &mut back.views, &mut parts),
        };
        if taken.is_none() && !back.wrong.contains(&name) {
            back.wrong.push(name);
        }
    }
    sheets.put_into(project);
    parts.sort_by_key(|part| part.0);
    for (_, zero, part) in parts {
        project.structural_zeros.push(zero);
        back.structural.push(part);
    }
    back
}

/// The name [`put_back`] has an attribute by; none for one it does not take.
pub fn own_name(name: &str) -> Option<&'static str> {
    [INFORMATION, PHASES, PHASING, SPACES, SCHEDULES, VIEWS, DRAWN, ANALYSIS, ifcx_sheets::SHEET, ifcx_sheets::DRAWING, ifcx_sheets::PARTS].into_iter().find(|own| *own == name)
}

fn take(name: &str, mut value: Value, elements: &HashMap<Rc<str>, Vec<u64>>, project: &mut ProjectData, views: &mut Vec<SavedView>, parts: &mut Vec<(u64, DVec3, AnalysisModel)>) -> Option<()> {
    fn of<T: DeserializeOwned>(value: Value) -> Option<T> {
        serde_json::from_value(value).ok()
    }
    // (what is not there is as good as nothing)
    fn part<T: DeserializeOwned>(value: &mut Value, name: &str) -> Option<T> {
        of(value.get_mut(name).map(Value::take).unwrap_or_default())
    }
    let ids = |path: &str| elements.get(path).map_or(&[][..], Vec::as_slice);
    let all = |paths: &Value| -> Vec<u64> { paths.as_array().into_iter().flatten().filter_map(Value::as_str).flat_map(ids).copied().collect() };
    match name {
        INFORMATION => project.info.extend(of::<Vec<(String, String)>>(value)?),
        PHASES => project.phases = of(value)?,
        PHASING => {
            let said: Vec<(String, u16, Option<u16>)> = part(&mut value, "elements")?;
            project.phasing = Phasing {
                elements: said.iter().flat_map(|(path, made, gone)| ids(path).iter().map(move |id| (*id, (*made, *gone)))).collect(),
                halftone: part(&mut value, "halftone")?,
                views: part::<Vec<_>>(&mut value, "views")?.into_iter().collect(),
            };
        }
        SPACES => project.rooms = of(value)?,
        SCHEDULES => {
            let images: Vec<Option<Handle>> = value["images"].as_array()?.iter().map(|text| picture(text.as_str()?)).collect();
            let tables: Vec<Schedule> = value.get_mut("tables")?.as_array_mut()?.iter_mut().map(|table| {
                let columns: Vec<String> = part(table, "columns")?;
                let rows: Vec<ScheduleRow> = table.get_mut("rows")?.as_array_mut()?.iter_mut().map(|row| {
                    let cells: Vec<Option<String>> = part(row, "cells")?;
                    let mut shown = Vec::new();
                    for at in row["images"].as_array().into_iter().flatten() {
                        let (column, image) = (at[0].as_u64()? as usize, at[1].as_u64()? as usize);
                        shown.resize(cells.len(), None);
                        *shown.get_mut(column)? = images.get(image)?.clone();
                    }
                    Some(ScheduleRow { cells, images: shown, elements: all(&row["elements"]), total: row["total"].as_bool().unwrap_or(false) })
                }).collect::<Option<_>>()?;
                Some(Schedule { name: part(table, "name")?, title: part(table, "title")?, columns, rows, computed: table["computed"].as_bool()? })
            }).collect::<Option<_>>()?;
            project.schedules = Later::new(move || tables);
        }
        VIEWS => {
            *views = part(&mut value, "views")?;
            project.view_orders = part(&mut value, "orders")?;
            project.view_order = part(&mut value, "order")?;
        }
        DRAWN => {
            let first = |path: &Value| path.as_str().and_then(|path| ids(path).first().copied());
            let pair = |pair: &Value| Some((first(&pair[0])?, first(&pair[1])?));
            project.joins = value["joins"].as_array().into_iter().flatten().filter_map(pair).map(|(a, b)| (a.min(b), a.max(b))).collect();
            fn by_view(list: &Value) -> impl Iterator<Item = (String, &Value)> {
                list.as_array().into_iter().flatten().filter_map(|of| Some((of[0].as_str()?.to_string(), &of[1])))
            }
            project.switched_off = by_view(&value["switchedOff"]).map(|(view, off)| (view, all(off).into_iter().collect())).collect();
            project.looks = by_view(&value["looks"]).map(|(view, looks)| {
                let looks = looks.as_array().into_iter().flatten().flat_map(|of| {
                    let look = look_of(&of[0]);
                    all(&of[1]).into_iter().map(move |id| (id, look.clone()))
                });
                (view, std::sync::Arc::new(looks.collect()))
            }).collect();
            project.earth = part(&mut value, "earth")?;
            project.section = part(&mut value, "section")?;
            project.dots = part::<Option<_>>(&mut value, "dots")?.unwrap_or_default();
            project.cut_patterns = part::<Option<_>>(&mut value, "cutPatterns")?.unwrap_or_default();
        }
        ANALYSIS => {
            let zero = super::ifcx::point(&value["zero"])?;
            let known: HashMap<u64, u64> = value["elements"].as_array()?.iter().filter_map(|of| Some((of[0].as_u64()?, *ids(of[1].as_str()?).first()?))).collect();
            let mut model = exchange::from_wire(&part(&mut value, "model")?).ok()?.models.pop()?;
            model.source.format = part(&mut value, "format")?;
            physical(&mut model).for_each(|id| *id = known.get(&*id).copied().unwrap_or(*id));
            parts.push((value["number"].as_u64().unwrap_or(0), zero, model));
        }
        _ => {}
    }
    Some(())
}

/// The image of a text of [`schedules`].
pub(super) fn picture(text: &str) -> Option<Handle> {
    let pixels = image::load_from_memory(&STANDARD.decode(text).ok()?).ok()?.to_rgba8();
    Some(Handle::from_rgba(pixels.width(), pixels.height(), pixels.into_raw()))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::drawing::Ink;
    use crate::loaders::{load_with, Progress, Source};
    use crate::model::{Layer, ModelDot, PlanRange, Room, ViewCamera, ViewKind, ViewOrder, ViewStyle};
    use crate::section::{SectionBox, SectionPlane};
    use bim_structural::{sam_id, IdKind, Node, SourceInfo};
    use glam::Vec3;
    use std::sync::Arc;

    fn read(text: &str) -> Model {
        load_with(&Source::Bytes { name: "house.ifcx".into(), data: Arc::new(text.as_bytes().to_vec()) }, &Progress::default()).expect("IFCX")
    }

    fn written(model: &Model) -> String {
        String::from_utf8(crate::export::to_bytes(model, &Document::from_model(model), "house.ifcx").unwrap()).unwrap()
    }

    /// The names of the elements with these numbers.
    fn names(model: &Model, ids: impl IntoIterator<Item = u64>) -> Vec<String> {
        let name = |id: u64| model.element_props(id).into_iter().find(|(key, _)| key == "Name").map(|(_, name)| name).unwrap_or_default();
        let mut all: Vec<String> = ids.into_iter().map(name).collect();
        all.sort();
        all
    }

    /// A wall, a door and a curve, as a file of another format gives them.
    fn plain() -> Model {
        let layer = |name: &str, id: u64, x: f32| Layer {
            name: name.into(),
            positions: vec![x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x, 0.0, 2.0],
            indices: vec![0, 1, 2],
            elements: vec![(id, 0, 3)],
            props: vec![(id, format!(r#"{{"Name":"{name}","IfcType":"IfcBuildingElementProxy"}}"#))],
            ..Layer::default()
        };
        let curve = Layer { name: "Axis".into(), positions: vec![0.0, 0.0, 0.0, 5.0, 0.0, 0.0], lines: vec![0, 1], line_elements: vec![(40, 0, 2)], props: vec![(40, r#"{"Name":"Axis"}"#.into())], ..Layer::default() };
        Model::new("house.rvt".into(), "Revit", vec![layer("Wall", 700, 0.0), layer("Door", 12, 3.0), curve])
    }

    fn part(id: u64, element: u64) -> AnalysisModel {
        let mut m = AnalysisModel::new(id, format!("Frame {id}"), SourceInfo { format: "IFC4".into(), file: "frame.ifc".into(), ..SourceInfo::default() });
        for (k, x) in [150_000.125, 150_004.5].into_iter().enumerate() {
            let origin = if k == 0 { NodeOrigin::Analytical } else { NodeOrigin::DerivedFromPhysical { element, approximate: true } };
            m.nodes.push(Node { id: sam_id(IdKind::Node, k as u64 + 1), number: (k + 1).to_string(), p: DVec3::new(x, 420_000.0625, 0.1), frame: None, support: None, origin });
        }
        m.rebuild_index();
        m
    }

    /// The same with a value for everything a model has beside its elements.
    pub(in crate::export) fn full() -> Model {
        let mut model = plain();
        let camera = ViewCamera { eye: [1.5, -20.25, 4.1], forward: [0.0, 1.0, 0.0], perspective: true, fov_y: Some(0.7) };
        let clip = SectionBox { min: Vec3::splat(-1.0), max: Vec3::new(4.0, 5.0, 6.5), turn: 0.3, pivot: Vec3::X };
        let view = |name: &str, kind| SavedView { name: name.into(), kind, camera: None, clip: None, plan: None, level: Some("Ground".into()), folder: vec!["Plans".into()], shadows: None, style: None, drawing: None };
        model.views = vec![
            SavedView { camera: Some(camera), clip: Some(clip), style: Some(ViewStyle::HiddenLine), level: None, ..view("Overview", ViewKind::ThreeD) },
            SavedView { plan: Some(PlanRange { low: 0.0, high: 1.2, from_below: false }), ..view("Ground floor", ViewKind::Plan) },
        ];
        let project = &mut model.project;
        project.info = [("number", "12"), ("Georeference EPSG", "28992"), ("IFC site placement (metres)", "1, 2, 3"), ("IFCX version", "old")].map(|(k, v)| (k.to_string(), v.to_string())).to_vec();
        project.phases = ["Existing", "Demolition", "New"].map(String::from).to_vec();
        project.phasing = Phasing {
            elements: [(700, (0, Some(1))), (12, (2, None)), (40, (1, None))].into(),
            halftone: [false, true, false, false, false, false, true],
            views: [("view/a".to_string(), crate::phasing::ViewPhase { phase: 2, show: [0, 1, 2, 3, 0, 1, 2] })].into(),
        };
        project.rooms = vec![Room { number: "0.01".into(), name: "Hall".into(), level: Some("Ground".into()), extra: vec![("Area".into(), "12 m²".into())] }];
        let picture = Handle::from_rgba(2, 1, vec![255u8, 0, 0, 255, 0, 0, 255, 128]);
        let rows = vec![
            ScheduleRow { cells: vec![Some("Wall".into()), None], images: vec![None, Some(picture.clone())], elements: vec![700, 40], total: false },
            ScheduleRow { cells: vec![Some("Door".into()), Some(String::new())], images: vec![None, Some(picture)], elements: vec![12], total: false },
            ScheduleRow { cells: vec![Some("2".into()), None], images: Vec::new(), elements: Vec::new(), total: true },
        ];
        project.schedules = Later::new(move || vec![Schedule { name: "Parts".into(), title: "Parts of the house".into(), columns: vec!["Name".into(), "Picture".into()], rows, computed: true }]);
        project.view_orders = vec![ViewOrder { name: "all".into(), folders: vec![None, Some(vec!["Plans".into()])] }];
        project.view_order = Some(0);
        project.joins = [(12, 700)].into();
        project.switched_off = [("view/a".to_string(), [12, 40].into())].into();
        let look = Look { halftone: true, color: Some([1, 2, 3]), pattern: Some((vec![crate::hatching::Grid { angle: 45.0, offset: 0.1, ..Default::default() }], true)), cut_line: Ink { color: Some([9, 8, 7]), width: Some(0.35) }, pens: [Some(3), None], transparency: 40, whole: Some(Whole::Main), ..Look::default() };
        project.looks = [("view/a".to_string(), Arc::new([(700, look.clone()), (12, look)].into()))].into();
        project.earth = Some((-2.0, Some("Sand".into())));
        project.section = Some(SectionPlane { normal: Vec3::Z, offset: 1.25 });
        project.dots = vec![ModelDot { at: [1.0, 2.0, 3.0], text: "A".into(), color: [1, 2, 3], layer: "Wall".into() }];
        project.cut_patterns = [("Brick".to_string(), crate::hatching::Pattern { fill: Some([200, 100, 50]), on_paper: true, ..Default::default() })].into();
        model
    }

    #[test]
    fn what_a_model_has_beside_its_elements_comes_back_from_the_file_it_is_saved_in() {
        let model = full();
        let text = written(&model);
        let data = |text: &str| serde_json::from_str::<Value>(text).unwrap()["data"].take();
        assert_eq!(data(&text), data(&written(&model)), "written the same every time");
        let back = read(&text);
        assert!(!back.project.info.iter().any(|(key, _)| key == crate::loaders::IFCX_NOTE), "{:?}", back.project.info);
        assert_eq!(back.views, model.views);
        let (was, now) = (&model.project, &back.project);
        for row in &was.info[..3] {
            assert_eq!(now.info.iter().filter(|r| *r == row).count(), 1, "{row:?} in {:?}", now.info);
        }
        assert!(!now.info.contains(&was.info[3]), "what was said of the file before is not said of this one");
        assert_eq!((&now.phases, &now.rooms, &now.view_orders, now.view_order), (&was.phases, &was.rooms, &was.view_orders, was.view_order));
        // the elements have other numbers now: what is said of them is said of the same ones
        let made = |model: &Model| {
            let mut all: Vec<_> = model.project.phasing.elements.iter().map(|(id, said)| (names(model, [*id]), *said)).collect();
            all.sort();
            all
        };
        assert_eq!(made(&back), made(&model));
        assert_eq!((now.phasing.halftone, &now.phasing.views), (was.phasing.halftone, &was.phasing.views));
        let (then, table) = (&was.schedules.get().unwrap()[0], &now.schedules.get().unwrap()[0]);
        assert_eq!((&table.name, &table.title, &table.columns, table.computed), (&then.name, &then.title, &then.columns, true));
        assert_eq!(table.rows.len(), then.rows.len());
        for (row, old) in table.rows.iter().zip(&then.rows) {
            assert_eq!((&row.cells, row.total), (&old.cells, old.total));
            assert_eq!(names(&back, row.elements.iter().copied()), names(&model, old.elements.iter().copied()));
            let pixels = |row: &ScheduleRow| row.images.iter().flatten().map(|image| encoded(image).unwrap()).collect::<Vec<_>>();
            assert_eq!(pixels(row), pixels(old));
        }
        assert_eq!(names(&back, now.joins.iter().flat_map(|(a, b)| [*a, *b])), ["Door", "Wall"]);
        assert_eq!(names(&back, now.switched_off["view/a"].iter().copied()), ["Axis", "Door"]);
        assert_eq!(names(&back, now.looks["view/a"].keys().copied()), ["Door", "Wall"]);
        assert_eq!(now.looks["view/a"].values().next(), was.looks["view/a"].values().next());
        assert_eq!((&now.earth, now.section, &now.dots, &now.cut_patterns), (&was.earth, was.section, &was.dots, &was.cut_patterns));
        // nor does it grow when it is written anew
        assert_eq!(information(&back), information(&model));
    }

    #[test]
    fn a_model_shown_with_what_is_modelled_beside_it_is_saved_with_all_it_has() {
        let model = Arc::new(full());
        let layer = Layer { name: "New".into(), positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], indices: vec![0, 1, 2], elements: vec![(1, 0, 3)], props: vec![(1, r#"{"Name":"New"}"#.into())], ..Layer::default() };
        let both = Model::combine(&[model.clone(), Arc::new(Model::new("model.ifcx".into(), "IFCX", vec![layer]))]);
        let back = read(&written(&both));
        assert_eq!(back.views, model.views, "without the name of the file before theirs");
        assert!(back.project.info.contains(&("Georeference EPSG".into(), "28992".into())), "{:?}", back.project.info);
        assert_eq!(back.project.phasing.views, model.project.phasing.views);
        assert_eq!(back.project.phasing.elements.len(), 3);
        assert_eq!(back.project.schedules.get().map(Vec::len), Some(1));
        assert_eq!(back.project.view_orders, model.project.view_orders);
    }

    #[test]
    fn the_phases_of_a_second_model_go_along_with_the_first() {
        let model = Arc::new(full());
        let both = Model::combine(&[model.clone(), Arc::new(full())]);
        assert_eq!(both.project.phases, model.project.phases, "one list");
        assert_eq!(both.project.phasing.elements.len(), 2 * model.project.phasing.elements.len());
        assert_eq!(both.project.joins.len(), 2 * model.project.joins.len());
        let back = read(&written(&both));
        assert_eq!((back.project.phasing.elements.len(), &back.project.phases), (both.project.phasing.elements.len(), &both.project.phases));
    }

    #[test]
    fn the_analysis_models_of_a_file_come_back_as_they_were() {
        let mut model = plain();
        let (one, two) = (part(1, 700), part(9, 12));
        let zero = DVec3::new(150_000.0, 420_000.0, 0.0);
        model.origins = vec![crate::model::Origin { anchor: Some(zero), shift: DVec3::ZERO }; 2];
        model.set_structural(vec![crate::structural::StructuralPart::new(0, Arc::new(one.clone())), crate::structural::StructuralPart::new(1, Arc::new(two.clone()))]);
        let back = read(&written(&model));
        assert_eq!(back.structural.len(), 2);
        assert!(back.origins.iter().all(|origin| origin.anchor == Some(zero)), "{:?}", back.origins);
        for (part, (was, element)) in back.structural.iter().zip([(one, "Wall"), (two, "Door")]) {
            let mut now = (*part.doc).clone();
            let named: Vec<u64> = physical(&mut now).map(|id| *id).collect();
            assert_eq!(names(&back, named), [element], "the element it names is the same one");
            let old: Vec<u64> = physical(&mut was.clone()).map(|id| *id).collect();
            physical(&mut now).zip(old).for_each(|(id, old)| *id = old);
            assert_eq!(now, was, "every number of it");
        }
        // of a file with nothing else too, and with a zero of its own
        let mut alone = Model::new("frame.json".into(), "SAM", Vec::new());
        alone.origins = vec![crate::model::Origin { anchor: Some(zero), shift: DVec3::new(5.0, 0.0, 0.0) }];
        alone.set_structural(vec![crate::structural::StructuralPart::new(0, Arc::new(part(3, 4)))]);
        let back = read(&written(&alone));
        let origin = back.origins[back.structural[0].model as usize];
        assert_eq!((back.structural[0].doc.name.as_str(), origin.anchor), ("Frame 3", Some(zero - DVec3::new(5.0, 0.0, 0.0))));
    }

    #[test]
    fn a_fault_in_it_leaves_the_rest() {
        let mut file: Value = serde_json::from_str(&written(&full())).unwrap();
        let nodes = file["data"].as_array_mut().unwrap();
        let own = nodes.iter_mut().find(|n| n["attributes"].get(SCHEDULES).is_some()).unwrap();
        own["attributes"][SCHEDULES]["tables"][0]["rows"] = "none".into();
        own["attributes"][VIEWS] = json!(7);
        let back = read(&file.to_string());
        assert!(back.project.schedules.get().is_none() && back.views.is_empty());
        assert_eq!(back.project.rooms.len(), 1);
        assert!(back.project.info.iter().any(|(key, said)| key.starts_with(crate::loaders::IFCX_NOTE) && said.contains(SCHEDULES)), "{:?}", back.project.info);
    }

    #[test]
    fn work_that_is_kept_is_there_for_the_window_and_for_the_file() {
        let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = done.clone();
        let work: Later<Vec<u8>> = Later::new(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            vec![1, 2]
        });
        assert!(!work.is_none() && Later::<Vec<u8>>::default().is_none());
        let shown = work.take_kept().expect("work");
        assert!(work.take_kept().is_none(), "once");
        assert_eq!(work.get(), Some(&vec![1, 2]), "a file that is saved before the window has it");
        assert_eq!(shown(), [1, 2]);
        assert_eq!(done.load(std::sync::atomic::Ordering::Relaxed), 1);
        // work someone took is theirs
        let work: Later<u8> = Later::new(|| 3);
        assert_eq!((work.take().unwrap()(), work.get()), (3, None));
    }
}
