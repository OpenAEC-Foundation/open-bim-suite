//! The command `drawings`: the 2D views and the sheets of the project from outside the window, as
//! the page around the viewer makes them. A floor plan of a level, a section between two points
//! and a sheet with views on it; and the tools that mark a 2D view: dimensions, tags, texts,
//! level marks and coordinates. A tool is only on while a 2D view shows: the 3D view is not
//! marked.

use crate::app::{App, Message};
use serde_json::{json, Value};
use std::sync::Arc;

type Answer = Result<Value, String>;

/// The tools of a 2D view by the names the command knows them by.
const TOOLS: [&str; 7] = ["none", "dimension", "text", "tag", "tag_all", "coordinate", "level"];

fn word<'a>(a: &'a Value, key: &str) -> Option<&'a str> {
    a.get(key).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty())
}

fn point(a: &Value, key: &str) -> Result<[f64; 2], String> {
    let p = a.get(key).and_then(|v| v.as_array()).filter(|p| p.len() >= 2).ok_or(format!("{key} is [x, y] in metres of the model"))?;
    match (p[0].as_f64(), p[1].as_f64()) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok([x, y]),
        _ => Err(format!("{key} is [x, y] in metres of the model")),
    }
}

/// The one of `all` (name, path) that `wanted` names: exactly, else the first that holds it.
fn named(all: &[(String, String)], wanted: &str, what: &str) -> Result<(String, String), String> {
    let w = wanted.to_lowercase();
    all.iter().find(|d| d.0.to_lowercase() == w || d.1 == wanted).or_else(|| all.iter().find(|d| d.0.to_lowercase().contains(&w))).cloned().ok_or_else(|| format!("no {what} named '{wanted}'"))
}

fn views(app: &App) -> Vec<(String, String)> {
    app.document.plans().iter().map(|p| (p.name.clone(), p.path.clone())).chain(app.document.sections().iter().map(|s| (s.name.clone(), s.path.clone()))).collect()
}

fn sheets(app: &App) -> Vec<(String, String)> {
    app.document.sheets().iter().map(|s| (s.title.clone(), s.path.clone())).collect()
}

/// The tool that is on, by its name.
fn tool(app: &App) -> &'static str {
    if app.dimension_tool {
        "dimension"
    } else if app.note_tool && app.coordinate_tool {
        "coordinate"
    } else if app.note_tool && app.level_tool {
        "level"
    } else if app.note_tool {
        "text"
    } else {
        match app.label_tool {
            Some(true) => "tag_all",
            Some(false) => "tag",
            None => "none",
        }
    }
}

fn view_format(app: &App, path: &str) -> Value {
    let rules = app.view_rules(path);
    json!({
        "scale": app.document.view_scale(path),
        "cut_mm": rules.cut.width, "beyond_mm": rules.beyond.width,
        "text_mm": app.document.view_note_height(path) * 1000.,
        "hatched": rules.hatched, "grids": app.document.view_presentation(path)["grids"] != false,
    })
}

fn format_view(app: &mut App, args: &Value) -> Result<(), String> {
    let path = app.shown_view().ok_or("Open a plan or section first")?.to_owned();
    if word(args, "view").is_some_and(|v| v != path) {
        return Err("The active view changed".into());
    }
    let mut presentation = app.document.view_presentation(&path).clone();
    if !(presentation.is_null() || presentation.is_object()) {
        return Err("Unsupported view presentation".into());
    }
    let mut style = presentation["drawingStyle"].clone();
    if style.is_null() { style = json!({}); }
    if !style.is_object() { return Err("Unsupported drawing style".into()); }
    for (key, min, max) in [("cut_mm", 0.01, 5.), ("beyond_mm", 0.01, 5.), ("text_mm", 0.5, 50.)] {
        if let Some(value) = args.get(key) {
            let mm = value.as_f64().filter(|v| (min..=max).contains(v)).ok_or_else(|| format!("Invalid {key}"))?;
            style[key] = json!(mm);
        }
    }
    if let Some(value) = args.get("hatched") {
        style["hatched"] = json!(value.as_bool().ok_or("hatched must be a boolean")?);
    }
    if let Some(value) = args.get("grids") {
        presentation["grids"] = json!(value.as_bool().ok_or("grids must be a boolean")?);
    }
    if let Some(value) = args.get("scale") {
        let scale = value.as_f64().filter(|v| (1.0..=10000.).contains(v)).ok_or("Invalid scale")?;
        app.document.set_view_scale(&path, scale);
        // Keep the viewport centred when its drawing changes scale.
        let placements: Vec<_> = app.document.sheets().iter().flat_map(|sheet| {
            sheet.views.iter().enumerate().filter(|(_, v)| v.plan == path)
                .map(move |(i, _)| (sheet.path.clone(), i))
        }).collect();
        for (sheet, i) in placements { app.scale_placed_view(&sheet, i, scale); }
    }
    if style != json!({}) { presentation["drawingStyle"] = style; }
    app.document.set_view_presentation(&path, presentation);
    Ok(())
}

/// Use the sheet canvas transform, including the current paper zoom and pan.
fn drop_point(app: &App, sheet: &str, screen: &Value) -> Result<[f64; 2], String> {
    if app.active_doc_sheet.as_deref() != Some(sheet) {
        return Err("Open the target sheet first".into());
    }
    let [x, y, w, h]: [f32; 4] = serde_json::from_value(screen.clone()).map_err(|_| "Expected [x, y, width, height]")?;
    if !(w > 0. && h > 0. && (0.0..=w).contains(&x) && (0.0..=h).contains(&y)) {
        return Err("Drop inside the sheet viewport".into());
    }
    let paper = app.document.sheet(sheet).ok_or("Unknown sheet")?.paper;
    let size = iced::Size::new(w, h);
    let fit = crate::app::drawings::paper::Fit::of(paper, size).navigated(size, app.sheet_zoom, app.sheet_pan);
    let at = fit.paper(iced::Point::new(x, y));
    if !(0..2).all(|i| (0.0..=paper[i]).contains(&at[i])) {
        return Err("Drop the view inside the paper".into());
    }
    Ok(at)
}

fn listed(app: &App) -> Value {
    let shown = app.shown_view().map(str::to_string);
    let sheet = app.active_doc_sheet.clone();
    let name_of = |path: &str| views(app).into_iter().chain(sheets(app)).find(|d| d.1 == path).map(|d| d.0);
    json!({
        "levels": app.document.levels().iter().map(|l| json!({ "name": l.name, "path": l.path, "elevation": l.elevation })).collect::<Vec<_>>(),
        "plans": app.document.plans().iter().map(|p| json!({ "name": p.name, "path": p.path })).collect::<Vec<_>>(),
        "sections": app.document.sections().iter().map(|s| json!({ "name": s.name, "path": s.path })).collect::<Vec<_>>(),
        "sheets": app.document.sheets().iter().map(|s| json!({ "name": s.title, "path": s.path, "views": s.views.iter().map(|v| json!({ "view": name_of(&v.plan), "path": v.plan, "scale": v.scale, "at": v.at })).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        "shown": match (&sheet, &shown) {
            (Some(path), _) => json!({ "kind": "sheet", "name": name_of(path), "path": path }),
            (None, Some(path)) => json!({ "kind": if app.document.plan(path).is_some() { "plan" } else { "section" }, "name": name_of(path), "path": path }),
            _ => json!({ "kind": "3d" }),
        },
        "format": shown.as_deref().filter(|_| sheet.is_none()).map(|path| view_format(app, path)),
        "tool": tool(app),
        "tools": TOOLS,
        // a tag says what an element is: one made in the Modeller, or one of a model that was read
        "taggable": app.modeller.model.iter().next().is_some() || app.model.is_some(),
        "tag_types": app.document.label_types().into_iter().map(|t| t.name).collect::<Vec<_>>(),
        "tag_type": app.label_type,
    })
}

/// Every tool of a 2D view off.
fn tools_off(app: &mut App) {
    if app.dimension_tool {
        let _ = app.update(Message::DimensionTool(false));
    }
    if app.note_tool {
        let _ = app.update(Message::NoteTool(false));
    }
    if app.label_tool.is_some() {
        let _ = app.update(Message::LabelTool(app.label_tool));
    }
    app.coordinate_tool = false;
}

pub fn command(app: &mut App, a: &Value) -> Answer {
    // from here on the views of this window can be made and marked, also in the read-only viewer
    app.marks_drawings = true;
    match a.get("action").and_then(|v| v.as_str()).unwrap_or("list") {
        "list" => {}
        // the views, the sheets and what marks them as the nodes an IFCX file keeps them in
        "export" => {
            let mut out = listed(app);
            out["nodes"] = json!(app.document.ifcx_drawing_nodes());
            return Ok(out);
        }
        // the sheet or the view that shows (or the one named, shown first) as a file: its bytes
        // in base64, for the page to hand to the user
        "write" => {
            use crate::export::drawing::{file_name, write, DrawingFormat};
            let wanted = word(a, "format").unwrap_or("pdf").to_ascii_lowercase();
            let format = DrawingFormat::ALL.into_iter().find(|f| f.extension() == wanted).ok_or_else(|| format!("format is one of: {}", DrawingFormat::ALL.map(|f| f.extension()).join(", ")))?;
            if let Some(name) = word(a, "name") {
                match named(&views(app), name, "view") {
                    Ok((_, path)) => {
                        let _ = app.update(Message::OpenPlan(Arc::from(path.as_str())));
                    }
                    Err(_) => {
                        let (_, path) = named(&sheets(app), name, "view or sheet")?;
                        let _ = app.update(Message::OpenDocSheet(Arc::from(path.as_str())));
                    }
                }
            }
            let shown = listed(app)["shown"].clone();
            if shown["kind"] == "3d" {
                return Err("open a 2D view or a sheet first: the 3D view is not written as a drawing".into());
            }
            let drawing = app.drawing_to_export().ok_or("the drawing is not ready yet: its views are still being cut; try again")?;
            let bytes = write(&drawing, format)?;
            use base64::Engine;
            let mut out = listed(app);
            out["file"] = json!({ "name": file_name(&drawing, format), "format": wanted, "bytes": bytes.len(), "data": base64::engine::general_purpose::STANDARD.encode(&bytes) });
            return Ok(out);
        }
        // takes those nodes over again, except the views the window has already; a floor plan
        // finds its level by name, so the models come first
        "import" => {
            let nodes = a.get("nodes").and_then(|v| v.as_array()).ok_or("nodes is the list an export gave")?;
            let pairs: Vec<(String, Value)> = nodes.iter().filter_map(|n| Some((n.get("path")?.as_str()?.to_string(), n.get("attributes")?.clone()))).collect();
            if pairs.len() != nodes.len() {
                return Err("every node has a path and attributes".into());
            }
            app.document.adopt_ifcx(&pairs);
            app.retag_read_labels();
            app.cut_epoch += 1;
        }
        "new_plan" => {
            let levels: Vec<(String, String)> = app.document.levels().iter().map(|l| (l.name.clone(), l.path.clone())).collect();
            let (_, path) = named(&levels, word(a, "level").ok_or("level is required: its name or path")?, "level")?;
            let before = app.document.plans().len();
            let _ = app.update(Message::NewPlan(Arc::from(path.as_str())));
            if app.document.plans().len() == before {
                return Err("the floor plan was not made".into());
            }
        }
        "new_section" => {
            let (from, to) = (point(a, "from")?, point(a, "to")?);
            if (from[0] - to[0]).hypot(from[1] - to[1]) < 0.01 {
                return Err("from and to are the same point: a section runs between two".into());
            }
            let before = app.document.sections().len();
            app.new_section(from, to, crate::app::generated_language().text("Doorsnede", "Section"));
            if app.document.sections().len() == before {
                return Err("the section was not made".into());
            }
        }
        "new_sheet" => app.new_sheet(word(a, "name").unwrap_or("Sheet")),
        "open" => {
            let wanted = word(a, "name").ok_or("name is required: a view or a sheet")?;
            match named(&views(app), wanted, "view") {
                Ok((_, path)) => {
                    let _ = app.update(Message::OpenPlan(Arc::from(path.as_str())));
                }
                Err(_) => {
                    let (_, path) = named(&sheets(app), wanted, "view or sheet")?;
                    let _ = app.update(Message::OpenDocSheet(Arc::from(path.as_str())));
                }
            }
            tools_off(app);
        }
        "show_3d" => {
            tools_off(app);
            let _ = app.select_tab(0);
        }
        "format" => format_view(app, a)?,
        "place" => {
            let (sheet, sheet_path) = named(&sheets(app), word(a, "sheet").ok_or("sheet is required")?, "sheet")?;
            let (view, view_path) = named(&views(app), word(a, "view").ok_or("view is required")?, "view")?;
            let before = app.document.sheet(&sheet_path).map_or(0, |s| s.views.len());
            if let Some(screen) = a.get("screen") {
                let at = drop_point(app, &sheet_path, screen)?;
                tools_off(app);
                let _ = app.update(Message::DropOnSheet(view_path.as_str().into(), at));
            } else {
                let _ = app.update(Message::PlaceOnSheet(sheet_path.as_str().into(), view_path.as_str().into()));
            }
            if app.document.sheet(&sheet_path).map_or(0, |s| s.views.len()) <= before {
                return Err(format!("'{view}' was not placed on '{sheet}'"));
            }
            if a.get("screen").is_none() && flag(a, "arrange").unwrap_or(true) {
                let _ = app.update(Message::ArrangeSheet(sheet_path.as_str().into()));
            }
        }
        "arrange" => {
            let (_, path) = named(&sheets(app), word(a, "sheet").ok_or("sheet is required")?, "sheet")?;
            let _ = app.update(Message::ArrangeSheet(path.as_str().into()));
        }
        // the dimensions a view usually has: over all, and between its grid lines or its levels
        "dimensions" => {
            let path = view_to_mark(app, a)?;
            let before = marked(app, &path);
            let _ = app.update(Message::StandardDimensions(path.as_str().into()));
            let mut out = listed(app);
            out["added"] = json!(marked(app, &path) - before);
            return Ok(out);
        }
        // dimensions of the agent's own: a line through two or more points, or a list of those
        "dimension" => {
            let path = view_to_mark(app, a)?;
            let given = a.get("points").and_then(|v| v.as_array()).filter(|p| !p.is_empty()).ok_or("points is [[x, y], [x, y], ...], or a list of those, in metres of the view")?;
            let chains: Vec<Vec<[f64; 2]>> = if given[0].get(0).is_some_and(|p| p.is_array()) {
                given.iter().map(|c| serde_json::from_value(c.clone())).collect::<Result<_, _>>()
            } else {
                serde_json::from_value(json!(given)).map(|c| vec![c])
            }
            .map_err(|_| "points is [[x, y], [x, y], ...], or a list of those, in metres of the view")?;
            let kept = app.document.clone();
            for (k, chain) in chains.iter().enumerate() {
                if !app.document.add_dimension_chain(&path, chain) {
                    app.document = kept;
                    return Err(format!("dimension {}: two or more points, each further along than the one before. Nothing was added", k + 1));
                }
                app.anchor_last_dimension(&path);
            }
            let mut out = listed(app);
            out["added"] = json!(chains.len());
            return Ok(out);
        }
        "text" => {
            let path = view_to_mark(app, a)?;
            let at = point(a, "at")?;
            if !app.document.add_note(&path, at, word(a, "text").ok_or("text is required")?) {
                return Err("the text was not placed".into());
            }
        }
        "remove" => {
            let wanted = word(a, "name").ok_or("name is required: a view or a sheet")?;
            if let Some(p) = app.document.plans().iter().find(|p| p.name.eq_ignore_ascii_case(wanted) || p.path == wanted).map(|p| p.path.clone()) {
                let _ = app.update(Message::RemovePlan(p.as_str().into()));
            } else if let Some(s) = app.document.sections().iter().find(|s| s.name.eq_ignore_ascii_case(wanted) || s.path == wanted).map(|s| s.path.clone()) {
                let _ = app.update(Message::RemoveSection(s.as_str().into()));
            } else {
                let (_, path) = named(&sheets(app), wanted, "view or sheet")?;
                let _ = app.update(Message::RemoveSheet(path.as_str().into()));
            }
        }
        "tool" => {
            let wanted = word(a, "tool").unwrap_or("none");
            if !TOOLS.contains(&wanted) {
                return Err(format!("tool is one of: {}", TOOLS.join(", ")));
            }
            tools_off(app);
            if wanted != "none" {
                // a tool marks a 2D view: the 3D view has none
                let view = app.shown_view().map(str::to_string);
                let on_sheet = app.active_doc_sheet.is_some();
                let is_plan = view.as_deref().is_some_and(|v| app.document.plan(v).is_some());
                match wanted {
                    "dimension" | "text" if view.is_none() && !on_sheet => return Err("open a 2D view or a sheet first: dimensions and texts are put on those, not on the 3D view".into()),
                    "tag" | "tag_all" if !view.as_deref().is_some_and(|v| app.document.takes_labels(v)) => return Err("open a floor plan, a section or an elevation first: tags are put on those".into()),
                    "coordinate" if !is_plan => return Err("open a floor plan first: coordinates are put on a floor plan".into()),
                    "tag" | "tag_all" if app.modeller.model.iter().next().is_none() && app.model.is_none() => return Err("nothing to tag: no model is shown".into()),
                    "level" if view.is_none() || is_plan => return Err("open a section first: a level mark says a height in a section".into()),
                    _ => {}
                }
                if let Some(text) = a.get("text").and_then(|v| v.as_str()) {
                    let _ = app.update(Message::NoteText(text.to_string()));
                }
                if let Some(kind) = word(a, "tag_type") {
                    let _ = app.update(Message::LabelType(kind.to_string()));
                }
                let _ = app.update(match wanted {
                    "dimension" => Message::DimensionTool(true),
                    "text" | "coordinate" => Message::NoteTool(true),
                    "level" => Message::LevelTool(true),
                    "tag" => Message::LabelTool(Some(false)),
                    _ => Message::LabelTool(Some(true)),
                });
                app.coordinate_tool = wanted == "coordinate";
            }
        }
        // a tag by the element at a point of the view that shows, as a click of the tool puts it
        "tag" => {
            let at = point(a, "at")?;
            let view = app.shown_view().filter(|v| app.document.takes_labels(v)).map(str::to_string).ok_or("open a floor plan, a section or an elevation first: tags are put on those")?;
            let before = app.document.view_labels(&view).len();
            tools_off(app);
            if let Some(kind) = word(a, "tag_type") {
                let _ = app.update(Message::LabelType(kind.to_string()));
            }
            let all = a.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            let _ = app.update(Message::LabelTool(Some(all)));
            let _ = app.update(Message::LabelAt(view.as_str().into(), at));
            tools_off(app);
            let labels = app.document.view_labels(&view);
            let mut out = listed(app);
            out["tagged"] = json!(labels.len() - before.min(labels.len()));
            out["says"] = json!(labels[before.min(labels.len())..].iter().take(20).map(|l| l.last.clone()).collect::<Vec<_>>());
            return Ok(out);
        }
        other => return Err(format!("unknown action '{other}': list, export, import, write, new_plan, new_section, new_sheet, open, show_3d, format, place, arrange, dimensions, dimension, text, remove, tool or tag")),
    }
    Ok(listed(app))
}

/// The view an action marks: the one named, else the one that shows.
fn view_to_mark(app: &App, a: &Value) -> Result<String, String> {
    match word(a, "view") {
        Some(name) => named(&views(app), name, "view").map(|v| v.1),
        None => app.shown_view().map(str::to_string).ok_or("view is required: no 2D view shows".into()),
    }
}

fn marked(app: &App, view: &str) -> usize {
    app.document.view_marks(view).map_or(0, |(d, _)| d.len())
}

fn flag(a: &Value, key: &str) -> Option<bool> {
    a.get(key).and_then(|v| v.as_bool())
}
