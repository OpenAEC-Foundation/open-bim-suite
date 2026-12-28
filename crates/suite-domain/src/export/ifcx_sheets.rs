//! The sheets and the drawings without a model as another format has them (Revit, CAD), in an IFCX
//! file: a node for each, with what the reader made of it. A sheet of the project document is a
//! drawing to work on and has its own node (`o3v::sheet`); one of these is as it was read, and
//! shows the same again when the file is opened.
//!
//! A viewport names what it shows by its place: among the views of the file
//! ([`super::ifcx_beside::VIEWS`]), among these drawings, or by the path of the document's view.
//! Metres on the paper for a sheet, at full size for a drawing. Points stand after one another in
//! one row of numbers, as a sheet may have tens of thousands.

use super::ifcx::short;
use super::ifcx_beside::{encoded, one_source, picture};
use crate::document::{uuid, DimensionStyle};
use crate::model::{CropSplit, Draft, DraftDimension, DraftFill, DraftKind, DraftLine, DraftText, Model, ProjectData, Sheet, SheetImage, SheetRect, SheetTable, SheetViewport, TableCell, TableRow};
use crate::scene::drawn::{Drawn, Group, Word};
use crate::typeface::Face;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// A sheet as it was read.
pub const SHEET: &str = "openaec::obs::readSheet";
/// A drawing without a model as it was read: a legend, a drafting view, a drawing of a file.
pub const DRAWING: &str = "openaec::obs::readDrawing";
/// What the file says of the parts of those drawings, by the number its lines and texts carry.
pub const PARTS: &str = "openaec::obs::readDrawingParts";

type Colours = Vec<Option<[u8; 3]>>;

// ---- written ------------------------------------------------------------------------------------

/// The nodes of the sheets and drawings of `model`, in the file `file_name`.
pub(super) fn nodes(model: &Model, file_name: &str) -> Vec<Value> {
    let project = &model.project;
    let node = |of: &str, name: &str, attribute: &str, held: Value| json!({ "path": uuid(&format!("{file_name}/{of}")), "attributes": { "bsi::ifc::prop::Name": name, attribute: held } });
    // (shown among other models they have the name of their file before their number)
    let from = one_source(model, project.sheets.iter().map(|s| s.number.as_str())).unwrap_or(0);
    let mut nodes: Vec<Value> = project.sheets.iter().enumerate().map(|(k, s)| {
        let title = if s.title.starts_with(&s.number[..from]) { &s.title[from..] } else { &s.title[..] };
        node(&format!("read-sheet/{k}"), title, SHEET, sheet(k, s, &s.number[from..], title))
    }).collect();
    nodes.extend(project.drafts.iter().enumerate().map(|(k, d)| node(&format!("read-drawing/{k}"), &d.name, DRAWING, drawing(k, d))));
    if !(project.drawn.is_empty() && project.drawn_pairs.is_empty()) {
        nodes.push(json!({ "path": uuid(&format!("{file_name}/read-drawing-parts")), "attributes": { PARTS: parts(project) } }));
    }
    nodes
}

fn row(points: impl IntoIterator<Item = [f32; 2]>) -> Value {
    points.into_iter().flatten().map(short).collect::<Vec<f64>>().into()
}

fn rect(r: &SheetRect) -> Value {
    row([r.min, r.max])
}

/// What lines have of their own (a colour, a width) as runs: how many lines on, and what they have.
fn along<T: PartialEq + serde::Serialize>(all: impl IntoIterator<Item = Option<T>>) -> Value {
    let mut runs: Vec<(usize, Option<T>)> = Vec::new();
    for own in all {
        match runs.last_mut() {
            Some((count, last)) if *last == own => *count += 1,
            _ => runs.push((1, own)),
        }
    }
    json!(runs)
}

/// An object of what has something in it.
fn object(all: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let there = |v: &Value| match v {
        Value::Null => false,
        Value::Array(list) => !list.is_empty(),
        _ => true,
    };
    Value::Object(all.into_iter().filter(|(_, v)| there(v)).map(|(key, v)| (key.to_string(), v)).collect::<Map<_, _>>())
}

fn text(t: &DraftText) -> Value {
    object([
        ("element", t.element.into()),
        ("at", row([t.at])),
        ("box", row([[t.width, t.height]])),
        ("size", short(t.size).into()),
        ("align", t.align.into()),
        ("angle", if t.angle == 0.0 { Value::Null } else { short(t.angle).into() }),
        ("text", t.text.as_str().into()),
        ("face", t.face.to_json().into()),
    ])
}

fn fill(f: &DraftFill) -> Value {
    json!({ "element": f.element, "color": f.color, "loops": f.loops.iter().map(|l| row(l.iter().copied())).collect::<Vec<_>>() })
}

fn sheet(k: usize, s: &Sheet, number: &str, title: &str) -> Value {
    let images = s.images.iter().filter_map(|i| Some(json!({ "center": row([i.center]), "size": row([i.size]), "angle": short(i.angle), "image": STANDARD.encode(encoded(&i.image)?) })));
    object([
        ("place", k.into()),
        ("number", number.into()),
        ("name", s.name.as_str().into()),
        ("title", title.into()),
        ("paper", s.paper.as_ref().map(rect).into()),
        ("viewports", s.viewports.iter().map(viewport).collect::<Vec<_>>().into()),
        ("lines", row(s.lines.iter().flatten().copied())),
        ("lineColors", along(s.line_colors.iter().copied())),
        ("lineWidths", along(s.line_widths.iter().map(|w| w.map(short)))),
        ("texts", s.texts.iter().map(text).collect::<Vec<_>>().into()),
        ("tables", s.tables.iter().map(table).collect::<Vec<_>>().into()),
        ("images", images.collect::<Vec<_>>().into()),
        ("fills", s.fills.iter().map(fill).collect::<Vec<_>>().into()),
    ])
}

fn viewport(v: &SheetViewport) -> Value {
    object([
        ("title", v.title.as_str().into()),
        ("view", v.view.into()),
        ("drawing", v.draft.into()),
        ("path", v.drawing.as_deref().into()),
        ("rect", rect(&v.rect)),
        ("estimated", if v.estimated { true.into() } else { Value::Null }),
        ("scale", v.scale.as_str().into()),
        ("detail", v.detail.as_deref().into()),
        ("label", v.label.map(|at| row([at])).into()),
        ("origin", row([v.origin])),
        ("ratio", short(v.ratio).into()),
        ("anchor", v.anchor.map(|at| at.to_vec()).into()),
        ("turn", if v.turn == [1.0, 0.0] { Value::Null } else { v.turn.to_vec().into() }),
        ("written", v.written.as_deref().into()),
        ("face", v.face.to_json().into()),
        ("outline", v.outline.as_ref().map(|o| row(o.iter().copied())).into()),
        ("split", v.split.as_ref().map(|s| json!({ "axis": s.axis, "pieces": s.pieces })).into()),
    ])
}

/// A schedule on a sheet. (The images of its cells come from the schedule, when it is computed.)
fn table(t: &SheetTable) -> Value {
    let cell = |c: &TableCell| object([
        ("column", c.column.into()),
        ("span", c.span.into()),
        ("text", c.text.as_str().into()),
        ("size", short(c.size).into()),
        ("align", c.align.into()),
        ("vertical", c.vertical.into()),
        ("open", if c.open { true.into() } else { Value::Null }),
    ]);
    let rows: Vec<Value> = t.rows.iter().map(|r| json!({ "height": short(r.height), "title": r.title, "plain": r.plain, "cells": r.cells.iter().map(cell).collect::<Vec<_>>() })).collect();
    json!({ "schedule": t.schedule, "origin": row([t.origin]), "columns": t.columns.iter().map(|c| short(*c)).collect::<Vec<_>>(), "rows": rows })
}

fn drawing(k: usize, d: &Draft) -> Value {
    // the lines of one element stand together
    let mut lines: Vec<(u64, Vec<f64>)> = Vec::new();
    for l in &d.lines {
        let points = [l.a, l.b].into_iter().flatten().map(short);
        match lines.last_mut() {
            Some((element, row)) if *element == l.element => row.extend(points),
            _ => lines.push((l.element, points.collect())),
        }
    }
    // the dimensions of one type share its style
    let mut styles: Vec<Arc<DimensionStyle>> = Vec::new();
    let dimensions: Vec<Value> = d.dimensions.iter().map(|d| {
        let style = styles.iter().position(|s| Arc::ptr_eq(s, &d.style) || *s == d.style).unwrap_or_else(|| {
            styles.push(d.style.clone());
            styles.len() - 1
        });
        json!({ "element": d.element, "line": row([d.from, d.to]), "measured": row(d.measured), "style": style })
    }).collect();
    object([
        ("place", k.into()),
        ("id", d.id.into()),
        ("name", d.name.as_str().into()),
        ("kind", kind_name(d.kind).into()),
        ("scale", short(d.scale).into()),
        ("lines", json!(lines)),
        ("lineColors", along(d.line_colors.iter().copied())),
        ("texts", d.texts.iter().map(text).collect::<Vec<_>>().into()),
        ("dimensions", dimensions.into()),
        ("styles", styles.iter().map(|s| s.to_ifcx()).collect::<Vec<_>>().into()),
        ("fills", d.fills.iter().map(fill).collect::<Vec<_>>().into()),
    ])
}

fn kind_name(kind: DraftKind) -> &'static str {
    match kind {
        DraftKind::Legend => "legend",
        DraftKind::Drafting => "drafting",
        DraftKind::Drawing => "drawing",
    }
}

/// A word as its text, or as its Dutch and its English.
fn word(w: &Word) -> Value {
    match w {
        Word::Own(own) => own.as_str().into(),
        Word::Both(dutch, english) => json!([dutch, english]),
        Word::Pair(dutch, english) => json!([dutch, english]),
    }
}

fn parts(project: &ProjectData) -> Value {
    // a group many elements share is written once
    let (mut groups, mut at): (Vec<Value>, HashMap<*const Group, usize>) = (Vec::new(), HashMap::new());
    let elements: Vec<Value> = project.drawn.iter().collect::<BTreeMap<_, _>>().into_iter().map(|(id, own)| {
        let own: Vec<usize> = own.iter().map(|group| *at.entry(Arc::as_ptr(group)).or_insert_with(|| {
            groups.push(json!({ "title": word(&group.title), "rows": group.rows.iter().map(|(name, value)| [word(name), word(value)]).collect::<Vec<_>>() }));
            groups.len() - 1
        })).collect();
        json!([id, own])
    }).collect();
    object([
        ("groups", groups.into()),
        ("elements", elements.into()),
        ("pairs", project.drawn_pairs.iter().collect::<BTreeMap<_, _>>().into_iter().map(|(id, said)| json!([id, said])).collect::<Vec<_>>().into()),
    ])
}

// ---- read ---------------------------------------------------------------------------------------

/// What was read of [`nodes`]: each sheet and drawing with its place in the file.
#[derive(Default)]
pub(super) struct Read {
    sheets: Vec<(u64, Sheet)>,
    drawings: Vec<(u64, Draft)>,
    drawn: Drawn,
    pairs: HashMap<u64, String>,
}

impl Read {
    /// Whether an attribute is one of these.
    pub fn takes(name: &str) -> bool {
        [SHEET, DRAWING, PARTS].contains(&name)
    }

    /// None when the attribute cannot be read.
    pub fn take(&mut self, name: &str, value: &Value) -> Option<()> {
        value.as_object()?;
        let place = value["place"].as_u64().unwrap_or(u64::MAX);
        match name {
            SHEET => self.sheets.push((place, sheet_of(value)?)),
            DRAWING => self.drawings.push((place, drawing_of(value)?)),
            _ => {
                let groups: Vec<Arc<Group>> = list(&value["groups"]).map(|g| {
                    let rows = list(&g["rows"]).map(|r| Some((word_of(&r[0])?, word_of(&r[1])?))).collect::<Option<_>>()?;
                    Some(Arc::new(Group { title: word_of(&g["title"])?, rows }))
                }).collect::<Option<_>>()?;
                for of in list(&value["elements"]) {
                    let own = list(&of[1]).map(|k| groups.get(k.as_u64()? as usize).cloned()).collect::<Option<_>>()?;
                    self.drawn.insert(of[0].as_u64()?, own);
                }
                self.pairs.extend(list(&value["pairs"]).filter_map(|of| Some((of[0].as_u64()?, of[1].as_str()?.to_string()))));
            }
        }
        Some(())
    }

    /// Puts them in the project, in the order they were in.
    pub fn put_into(mut self, project: &mut ProjectData) {
        // (a drawing or sheet that could not be read leaves its place, which others go by)
        self.sheets.sort_by_key(|s| s.0);
        self.drawings.sort_by_key(|d| d.0);
        let at: HashMap<usize, usize> = self.drawings.iter().enumerate().map(|(now, (was, _))| (*was as usize, now)).collect();
        project.sheets = self.sheets.into_iter().map(|(_, mut sheet)| {
            sheet.viewports.iter_mut().for_each(|v| v.draft = v.draft.and_then(|k| at.get(&k).copied()));
            sheet
        }).collect();
        project.drafts = self.drawings.into_iter().map(|d| d.1).collect();
        project.drawn = self.drawn;
        project.drawn_pairs = self.pairs;
    }
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_default() as f32
}

/// The points of a [`row`]; none when it is no row of points.
fn points(value: &Value) -> Option<Vec<[f32; 2]>> {
    let numbers: Vec<f32> = list(value).map(|v| Some(v.as_f64()? as f32)).collect::<Option<_>>()?;
    (numbers.len() % 2 == 0).then(|| numbers.chunks_exact(2).map(|p| [p[0], p[1]]).collect())
}

fn point(value: &Value) -> Option<[f32; 2]> {
    points(value)?.first().copied()
}

fn rect_of(value: &Value) -> Option<SheetRect> {
    match points(value)?[..] {
        [min, max] => Some(SheetRect { min, max }),
        _ => None,
    }
}

fn colour(value: &Value) -> Option<[u8; 3]> {
    serde_json::from_value(value.clone()).ok()
}

/// What `count` lines have of their own (see [`along`]), each read by `own`: as many, or none.
fn along_of<T: Clone>(value: &Value, count: usize, own: impl Fn(&Value) -> Option<T>) -> Vec<Option<T>> {
    let mut all = Vec::new();
    for run in list(value) {
        let more = run[0].as_u64().unwrap_or(0) as usize;
        if more > count - all.len() {
            return Vec::new();
        }
        all.resize(all.len() + more, own(&run[1]));
    }
    if all.len() == count { all } else { Vec::new() }
}

fn colours_of(value: &Value, count: usize) -> Colours {
    along_of(value, count, colour)
}

fn text_of(value: &Value) -> Option<DraftText> {
    let [width, height] = point(&value["box"])?;
    Some(DraftText {
        element: value["element"].as_u64().unwrap_or(0),
        at: point(&value["at"])?,
        width,
        height,
        size: number(&value["size"]),
        align: value["align"].as_u64().unwrap_or(0).min(2) as u8,
        angle: number(&value["angle"]),
        text: string(&value["text"]),
        face: Face::from_json(value.get("face")),
    })
}

fn fill_of(value: &Value) -> Option<DraftFill> {
    Some(DraftFill { element: value["element"].as_u64().unwrap_or(0), loops: list(&value["loops"]).map(points).collect::<Option<_>>()?, color: colour(&value["color"])? })
}

fn sheet_of(value: &Value) -> Option<Sheet> {
    let lines: Vec<[[f32; 2]; 2]> = points(&value["lines"])?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    Some(Sheet {
        number: string(&value["number"]),
        name: string(&value["name"]),
        title: string(&value["title"]),
        paper: rect_of(&value["paper"]),
        viewports: list(&value["viewports"]).map(viewport_of).collect::<Option<_>>()?,
        line_colors: colours_of(&value["lineColors"], lines.len()),
        line_widths: along_of(&value["lineWidths"], lines.len(), |w| Some(w.as_f64()? as f32)),
        lines,
        texts: list(&value["texts"]).map(text_of).collect::<Option<_>>()?,
        tables: list(&value["tables"]).map(table_of).collect::<Option<_>>()?,
        images: list(&value["images"]).map(|i| Some(SheetImage { center: point(&i["center"])?, size: point(&i["size"])?, angle: number(&i["angle"]), image: picture(i["image"].as_str()?)? })).collect::<Option<_>>()?,
        fills: list(&value["fills"]).map(fill_of).collect::<Option<_>>()?,
    })
}

fn viewport_of(value: &Value) -> Option<SheetViewport> {
    let place = |key: &str| value[key].as_u64().map(|k| k as usize);
    let said = |key: &str| value[key].as_str().map(String::from);
    let pair = |key: &str| serde_json::from_value::<[f64; 2]>(value[key].clone()).ok();
    Some(SheetViewport {
        title: string(&value["title"]),
        view: place("view"),
        rect: rect_of(&value["rect"])?,
        estimated: value["estimated"] == true,
        scale: string(&value["scale"]),
        detail: said("detail"),
        label: point(&value["label"]),
        origin: point(&value["origin"])?,
        ratio: number(&value["ratio"]),
        drawing: said("path"),
        anchor: pair("anchor"),
        turn: pair("turn").unwrap_or([1.0, 0.0]),
        draft: place("drawing"),
        written: said("written"),
        face: Face::from_json(value.get("face")),
        outline: value.get("outline").and_then(points),
        split: value.get("split").and_then(|s| Some(CropSplit { axis: s["axis"].as_u64()?.min(1) as u8, pieces: serde_json::from_value(s["pieces"].clone()).ok()? })),
    })
}

fn table_of(value: &Value) -> Option<SheetTable> {
    let small = |value: &Value| value.as_u64().unwrap_or(0).min(u64::from(u16::MAX)) as u16;
    Some(SheetTable {
        schedule: string(&value["schedule"]),
        origin: point(&value["origin"])?,
        columns: list(&value["columns"]).map(number).collect(),
        rows: list(&value["rows"]).map(|r| TableRow {
            height: number(&r["height"]),
            cells: list(&r["cells"]).map(|c| TableCell {
                column: small(&c["column"]),
                span: small(&c["span"]),
                text: string(&c["text"]),
                size: number(&c["size"]),
                align: small(&c["align"]).min(2) as u8,
                vertical: small(&c["vertical"]).min(2) as u8,
                open: c["open"] == true,
                image: None,
            }).collect(),
            title: r["title"] == true,
            plain: r["plain"] == true,
        }).collect(),
    })
}

fn drawing_of(value: &Value) -> Option<Draft> {
    let mut lines = Vec::new();
    for run in list(&value["lines"]) {
        let element = run[0].as_u64()?;
        lines.extend(points(&run[1])?.chunks_exact(2).map(|p| DraftLine { element, a: p[0], b: p[1] }));
    }
    let styles: Vec<Arc<DimensionStyle>> = list(&value["styles"]).map(|s| Arc::new(DimensionStyle::from_ifcx(s).unwrap_or_else(|| DimensionStyle { name: String::new(), ..DimensionStyle::standard() }))).collect();
    let dimension = |d: &Value| {
        let (line, measured) = (points(&d["line"])?, points(&d["measured"])?);
        Some(DraftDimension {
            element: d["element"].as_u64().unwrap_or(0),
            from: *line.first()?,
            to: *line.get(1)?,
            measured: [*measured.first()?, *measured.get(1)?],
            style: styles.get(d["style"].as_u64()? as usize)?.clone(),
        })
    };
    Some(Draft {
        id: value["id"].as_u64()?,
        name: string(&value["name"]),
        kind: match value["kind"].as_str()? {
            "legend" => DraftKind::Legend,
            "drafting" => DraftKind::Drafting,
            _ => DraftKind::Drawing,
        },
        scale: number(&value["scale"]),
        line_colors: colours_of(&value["lineColors"], lines.len()),
        lines,
        texts: list(&value["texts"]).map(text_of).collect::<Option<_>>()?,
        dimensions: list(&value["dimensions"]).map(dimension).collect::<Option<_>>()?,
        fills: list(&value["fills"]).map(fill_of).collect::<Option<_>>()?,
    })
}

fn word_of(value: &Value) -> Option<Word> {
    match value {
        Value::String(own) => Some(Word::Own(own.clone())),
        _ => Some(Word::Pair(value[0].as_str()?.to_string(), value[1].as_str()?.to_string())),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::document::Document;
    use crate::loaders::{load_with, Progress, Source};
    use crate::model::Layer;
    use iced::widget::image::Handle;

    fn read(text: &str) -> Model {
        load_with(&Source::Bytes { name: "house.ifcx".into(), data: Arc::new(text.as_bytes().to_vec()) }, &Progress::default()).expect("IFCX")
    }

    fn written(model: &Model) -> String {
        String::from_utf8(crate::export::to_bytes(model, &Document::from_model(model), "house.ifcx").unwrap()).unwrap()
    }

    fn rect(min: [f32; 2], max: [f32; 2]) -> SheetRect {
        SheetRect { min, max }
    }

    /// Two sheets and two drawings with a value for everything they can have.
    pub(crate) fn drawn_up() -> Model {
        let layer = Layer { name: "Wall".into(), positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 2.0], indices: vec![0, 1, 2], elements: vec![(700, 0, 3)], props: vec![(700, r#"{"Name":"Wall"}"#.into())], ..Layer::default() };
        let mut model = Model::new("house.rvt".into(), "Revit", vec![layer]);
        let face = Face { bold: true, underline: true, width: 0.8, color: Some([1, 2, 3]), ..Face::of("Arial") };
        let text = |element: u64, said: &str, face: Face| DraftText { element, at: [0.1, 0.2], width: 0.3, height: 0.05, size: 0.0025, align: 2, angle: 0.7853982, text: said.into(), face };
        let fill = DraftFill { element: 9, loops: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.1]], vec![[0.1, 0.1], [0.2, 0.1], [0.2, 0.2]]], color: [200, 100, 50] };
        let viewport = |title: &str| SheetViewport { title: title.into(), view: None, rect: rect([0.1, 0.1], [0.4, 0.3]), estimated: false, scale: "1:50".into(), detail: None, label: None, origin: [0.25, 0.2], ratio: 0.02, drawing: None, anchor: None, turn: [1.0, 0.0], draft: None, written: None, face: Face::default(), split: None, outline: None };
        let cell = |column, text: &str, open| TableCell { column, span: 1, text: text.into(), size: 0.0025, align: 1, vertical: 1, open, image: None };
        let mut first = Sheet::new("CP-21".into(), "Details".into(), Some(rect([-0.59, 0.0], [0.0, 0.42])), vec![
            SheetViewport { detail: Some("3".into()), label: Some([0.1, 0.05]), draft: Some(1), written: Some("Legend 1:50".into()), face: face.clone(), ..viewport("Legend") },
            SheetViewport { estimated: true, outline: Some(vec![[0.1, 0.1], [0.4, 0.1], [0.25, 0.33333334]]), drawing: Some("view/a".into()), anchor: Some([1.25, -3.1]), turn: [0.0, 1.0], split: Some(CropSplit { axis: 1, pieces: vec![[0.0, 0.4, 0.0], [0.6, 1.0, -2.5]] }), ..viewport("Section A") },
        ]);
        first.lines = vec![[[0.0, 0.0], [0.1, 0.0]], [[0.1, 0.0], [0.1, 0.33333334]], [[0.0, 0.0], [0.0, 0.5]]];
        first.line_colors = vec![None, None, Some([255, 0, 0])];
        first.line_widths = vec![Some(0.00035), Some(0.00035), None];
        first.texts = vec![text(4, "Scale\t1:50", face.clone())];
        first.tables = vec![SheetTable { schedule: "Parts".into(), origin: [0.01, 0.4], columns: vec![0.02, 0.035], rows: vec![TableRow { height: 0.008, cells: vec![cell(0, "Parts", false)], title: true, plain: false }, TableRow { height: 0.006, cells: vec![cell(0, "Wall", false), cell(1, "", true)], title: false, plain: true }] }];
        first.images = vec![SheetImage { center: [0.5, 0.05], size: [0.04, 0.02], angle: 0.1, image: Handle::from_rgba(2, 1, vec![255u8, 0, 0, 255, 0, 0, 255, 128]) }];
        first.fills = vec![fill.clone()];
        model.project.sheets = vec![first, Sheet::new("CP-22".into(), "Empty".into(), None, Vec::new())];
        let style = Arc::new(DimensionStyle { name: "Round".into(), size: 0.0018, tick_size: 0.002, opaque: true, ..DimensionStyle::standard() });
        let dimension = |element: u64, x: f32| DraftDimension { element, from: [0.0, 1.0], to: [x, 1.0], measured: [[0.0, 0.0], [x, 0.0]], style: style.clone() };
        let line = |element: u64, x: f32| DraftLine { element, a: [x, 0.1], b: [x, 2.7] };
        model.project.drafts = vec![
            Draft { id: 31, name: "Drafting".into(), kind: DraftKind::Drafting, scale: 5.0, lines: vec![line(5, 0.0)], texts: Vec::new(), dimensions: Vec::new(), line_colors: Vec::new(), fills: Vec::new() },
            Draft { id: 32, name: "Legend".into(), kind: DraftKind::Legend, scale: 50.0, lines: vec![line(5, 0.0), line(5, 0.1), line(6, 0.2)], texts: vec![text(7, "a \"b\"", Face::default())], dimensions: vec![dimension(8, 3.0), dimension(8, 4.5)], line_colors: vec![Some([0, 0, 255]), None, None], fills: vec![fill] },
        ];
        let group = Arc::new(Group { title: Word::Both("Lijnstijl", "Line style"), rows: vec![("Name".into(), "Thin".into())] });
        model.project.drawn = [(5, vec![group.clone()]), (6, vec![Arc::new(Group { title: "Own".into(), rows: Vec::new() }), group])].into();
        model.project.drawn_pairs = [(7, r#"[["Kind","Text"]]"#.to_string())].into();
        model
    }

    /// What there is of the sheets and drawings, without what a picture's own number is.
    fn said(model: &Model) -> (Vec<String>, String, Vec<Vec<u8>>) {
        let pictures = model.project.sheets.iter().flat_map(|s| &s.images).map(|i| encoded(&i.image).unwrap()).collect();
        let sheets = model.project.sheets.iter().map(|s| {
            let turned: Vec<_> = s.images.iter().map(|i| (i.center, i.size, i.angle)).collect();
            format!("{:?} {turned:?}", Sheet { images: Vec::new(), ..s.clone() })
        }).collect();
        (sheets, format!("{:?}", model.project.drafts), pictures)
    }

    #[test]
    fn the_sheets_and_drawings_of_a_file_come_back_as_they_were_read() {
        let model = drawn_up();
        let text = written(&model);
        let back = read(&text);
        assert!(!back.project.info.iter().any(|(key, _)| key == crate::loaders::IFCX_NOTE), "{:?}", back.project.info);
        assert_eq!(said(&back), said(&model));
        // what is known of the parts, in both languages
        use openaec_ui::Language;
        let words = |model: &Model, l: Language| {
            let mut all: Vec<_> = model.project.drawn.iter().map(|(id, own)| (*id, own.iter().map(|g| (g.title.text(l), g.rows.iter().map(|(a, b)| (a.text(l), b.text(l))).collect::<Vec<_>>())).collect::<Vec<_>>())).collect();
            all.sort();
            all
        };
        for l in [Language::Dutch, Language::English] {
            assert_eq!(words(&back, l), words(&model, l));
        }
        assert_eq!(back.project.drawn_pairs, model.project.drawn_pairs);
        // and once more: it neither grows nor changes
        assert_eq!(said(&read(&written(&back))), said(&model));
    }

    #[test]
    fn a_file_of_drawings_alone_is_saved_and_opened() {
        let mut model = drawn_up();
        model.layers = Default::default();
        let back = read(&written(&model));
        assert_eq!((back.layers.len(), said(&back)), (0, said(&model)));
    }

    #[test]
    fn beside_other_models_the_sheets_keep_all_they_have() {
        let one = Arc::new(drawn_up());
        let both = Model::combine(&[one.clone(), Arc::new(drawn_up())]);
        let (sheet, own) = (&both.project.sheets[2], &one.project.sheets[0]);
        assert_eq!(sheet.title, "house.rvt / CP-21 Details");
        assert_eq!((sheet.lines.len(), sheet.texts.len(), sheet.tables.len(), sheet.images.len()), (own.lines.len(), own.texts.len(), own.tables.len(), own.images.len()));
        assert_eq!(sheet.viewports[0].draft, Some(3), "the drawing of its own file");
        assert_eq!(both.project.drafts[3].name, "Legend");
        // saved with something modelled beside it, without the name of the file before its number
        let layer = Layer { name: "New".into(), positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], indices: vec![0, 1, 2], elements: vec![(1, 0, 3)], ..Layer::default() };
        let both = Model::combine(&[one.clone(), Arc::new(Model::new("model.ifcx".into(), "IFCX", vec![layer]))]);
        assert_eq!(said(&read(&written(&both))).0, said(&one).0);
    }

    #[test]
    fn a_drawing_that_does_not_read_leaves_the_others_and_is_said() {
        let mut file: Value = serde_json::from_str(&written(&drawn_up())).unwrap();
        let first = file["data"].as_array_mut().unwrap().iter_mut().find(|n| n["attributes"][DRAWING]["place"] == 0).unwrap();
        first["attributes"][DRAWING]["lines"] = json!([[5, [0.0, "one"]]]);
        let back = read(&file.to_string());
        assert_eq!((back.project.drafts.len(), back.project.drafts[0].name.as_str()), (1, "Legend"));
        assert_eq!(back.project.sheets[0].viewports[0].draft, Some(0), "its viewport goes along");
        assert!(back.project.info.iter().any(|(key, said)| key.starts_with(crate::loaders::IFCX_NOTE) && said.contains(DRAWING)), "{:?}", back.project.info);
    }

    #[test]
    fn colours_that_do_not_fit_the_lines_are_left_out() {
        assert_eq!(colours_of(&json!([[2, null], [1, [1, 2, 3]]]), 3), [None, None, Some([1, 2, 3])]);
        assert!(colours_of(&json!([[2, null]]), 3).is_empty());
        assert!(colours_of(&json!([[18446744073709551615u64, null]]), 3).is_empty());
    }
}
