//! The layouts of a drawing as sheets: the paper, what is drawn on it and what its viewports show
//! of model space.
//!
//! What a viewport shows of the lines, texts and hatches of the model is put on the paper itself,
//! at its scale and within its box. The faces and solids are left to the sheet, that draws a saved
//! view in hidden lines.

use super::letters;
use crate::model::{DraftFill, DraftText, SavedView, Sheet, SheetRect, SheetViewport, ViewCamera, ViewKind};
use acadrust::entities::Viewport;
use acadrust::objects::{Layout, ObjectType};
use acadrust::{CadDocument, EntityType, Handle};
use glam::DVec3;
use opencaddocument::acadrust;
use std::collections::{BTreeMap, HashMap, HashSet};

/// How many lines the sheets of a drawing hold together.
const MAX_LINES: usize = 1_000_000;

/// What is drawn flat: lines, filled regions and texts, in the units of the drawing.
#[derive(Default)]
pub(super) struct Flat {
    pub lines: Vec<FlatLine>,
    pub fills: Vec<FlatFill>,
    pub texts: Vec<FlatText>,
    pub runs: Vec<FlatRun>,
    /// The layers something is drawn on, by number.
    places: HashMap<String, u32>,
}

pub(super) struct FlatLine {
    pub ends: [DVec3; 2],
    pub color: [u8; 4],
    pub layer: u32,
    /// Its width on paper (mm), when it has one of its own.
    pub width: Option<f64>,
}

/// A line of one or more pieces drawn in dashes and gaps.
pub(super) struct FlatRun {
    pub points: Vec<DVec3>,
    /// Its pattern, as [`super::strokes::dashed`] takes it.
    pub lengths: Vec<f64>,
    pub color: [u8; 4],
    pub layer: u32,
    pub width: Option<f64>,
}

pub(super) struct FlatFill {
    /// The outlines, one within another a hole.
    pub loops: Vec<Vec<DVec3>>,
    pub color: [u8; 4],
    pub layer: u32,
}

pub(super) struct FlatText {
    /// Its point on the baseline, by the alignment of the piece.
    pub at: DVec3,
    /// What a unit along the line and one up from it are.
    pub along: DVec3,
    pub up: DVec3,
    pub piece: letters::Piece,
    pub color: [u8; 4],
    pub layer: u32,
}

impl Flat {
    /// The number of a layer.
    pub(super) fn layer(&mut self, name: &str) -> u32 {
        if let Some(place) = self.places.get(name) { return *place; }
        let place = self.places.len() as u32;
        self.places.insert(name.to_string(), place);
        place
    }

    fn is_empty(&self) -> bool { self.lines.is_empty() && self.fills.is_empty() && self.texts.is_empty() && self.runs.is_empty() }
}

/// A layout of the drawing and the block that holds what lies on its paper.
pub(super) struct Page<'a> {
    pub name: String,
    layout: Option<&'a Layout>,
    pub entities: &'a [Handle],
    viewports: Vec<&'a Viewport>,
}

/// The layouts in the order of their tabs, those with nothing on them left out.
pub(super) fn pages(document: &CadDocument) -> Vec<Page<'_>> {
    let mut pages: Vec<(i16, Page)> = document.block_records.iter().filter(|block| block.is_paper_space()).filter_map(|block| {
        let layout = document.objects.values().find_map(|object| match object {
            ObjectType::Layout(layout) if layout.block_record == block.handle => Some(layout),
            _ => None,
        });
        // the viewport that is the paper itself is the one numbered 1
        let viewports: Vec<&Viewport> = block.entity_handles.iter().filter_map(|handle| match document.get_entity(*handle) {
            Some(EntityType::Viewport(v)) if v.id != 1 && v.is_on() && !v.common.invisible => Some(&**v),
            _ => None,
        }).filter(|v| [v.width, v.height, v.view_height, v.center.x, v.center.y].iter().all(|n| n.is_finite()) && v.width > 0.0 && v.height > 0.0 && v.view_height > 0.0).collect();
        let drawn = block.entity_handles.iter().filter_map(|handle| document.get_entity(*handle)).any(|entity| !matches!(entity, EntityType::Viewport(_)));
        let name = layout.map_or_else(|| block.name.trim_start_matches('*').replace('_', " "), |layout| layout.name.clone());
        (drawn || !viewports.is_empty()).then_some((layout.map_or(i16::MAX, |l| l.tab_order), Page { name, layout, entities: &block.entity_handles, viewports }))
    }).collect();
    pages.sort_by(|(a, p), (b, q)| (a, &p.name).cmp(&(b, &q.name)));
    pages.into_iter().map(|(_, page)| page).collect()
}

impl Page<'_> {
    pub(super) fn has_viewports(&self) -> bool { !self.viewports.is_empty() }
}

/// The model as the viewports look at it.
pub(super) struct Shown<'a> {
    pub flat: &'a Flat,
    /// The metres of one unit of the drawing.
    pub scale: f64,
    /// The point of the world (metres) the model is measured from.
    pub origin: DVec3,
    /// Whether it has faces or solids.
    pub bodies: bool,
}

/// How a viewport looks at the model: the axes of its drawing and what lies in its middle.
struct Look {
    right: DVec3,
    up: DVec3,
    /// From the model to the eye.
    back: DVec3,
    target: DVec3,
    turn: [f64; 2],
    centre: [f64; 2],
    middle: [f64; 2],
    /// Units of the paper to a unit of the model.
    scale: f64,
}

impl Look {
    fn of(v: &Viewport) -> Self {
        let back = DVec3::new(v.view_direction.x, v.view_direction.y, v.view_direction.z).normalize_or(DVec3::Z);
        // (the same axes a sheet draws a saved view along)
        let right = DVec3::Z.cross(back).try_normalize().unwrap_or(DVec3::X);
        Self {
            right, back, up: back.cross(right), target: DVec3::new(v.view_target.x, v.view_target.y, v.view_target.z),
            turn: [v.twist_angle.cos(), v.twist_angle.sin()], centre: [v.view_center.x, v.view_center.y], middle: [v.center.x, v.center.y],
            scale: v.height / v.view_height,
        }
    }

    /// A direction of the model on the paper.
    fn way(&self, d: DVec3) -> [f64; 2] {
        let (x, y) = (d.dot(self.right), d.dot(self.up));
        [(x * self.turn[0] - y * self.turn[1]) * self.scale, (x * self.turn[1] + y * self.turn[0]) * self.scale]
    }

    /// A point of the model on the paper.
    fn point(&self, p: DVec3) -> [f64; 2] {
        let way = self.way(p - self.target);
        [0, 1].map(|k| self.middle[k] + way[k] - self.centre[k] * self.scale)
    }

    /// The point of the model, in its drawing before it is turned, in the middle of the viewport.
    fn looked_at(&self) -> [f64; 2] {
        let [x, y] = self.centre;
        [
            self.target.dot(self.right) + x * self.turn[0] + y * self.turn[1],
            self.target.dot(self.up) - x * self.turn[1] + y * self.turn[0],
        ]
    }
}

/// The paper of a page: its lower left corner in units of the paper space, the metres of such a
/// unit, and its size in metres.
struct Paper {
    corner: [f64; 2],
    unit: f64,
    size: [f64; 2],
}

fn paper(page: &Page, flat: &Flat) -> Option<Paper> {
    let points = flat.lines.iter().flat_map(|l| l.ends).chain(flat.fills.iter().flat_map(|f| f.loops.iter().flatten().copied())).chain(flat.texts.iter().map(|t| t.at)).chain(flat.runs.iter().flat_map(|r| r.points.iter().copied())).map(|p| [p.x, p.y])
        .chain(page.viewports.iter().flat_map(|v| [-0.5, 0.5].map(|s| [v.center.x + s * v.width, v.center.y + s * v.height])));
    let (low, high) = points.fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(low, high), p| ([0, 1].map(|k| low[k].min(p[k])), [0, 1].map(|k| high[k].max(p[k]))));
    if low[0] > high[0] { return None; }
    let content = [high[0] - low[0], high[1] - low[1]];
    let known = page.layout.filter(|l| l.paper_width.is_finite() && l.paper_height.is_finite() && l.paper_width > 1.0 && l.paper_height > 1.0);
    if let Some(l) = known {
        let mut size = [l.paper_width * 0.001, l.paper_height * 0.001];
        if l.plot_rotation % 2 != 0 { size.swap(0, 1); }
        // how many units of the paper go into one that is drawn
        let plotted = l.plot_scale_numerator / l.plot_scale_denominator;
        let unit = if l.plot_paper_units == 0 { 0.0254 } else { 0.001 } * if plotted.is_finite() && plotted > 0.0 { plotted } else { 1.0 };
        let limits = [l.max_limits.0 - l.min_limits.0, l.max_limits.1 - l.min_limits.1];
        let corner = if (0..2).all(|k| (limits[k] * unit - size[k]).abs() < 0.02 * size[k]) { [l.min_limits.0, l.min_limits.1] }
            else { [-l.plot_margin_left * 0.001 / unit, -l.plot_margin_bottom * 0.001 / unit] };
        // what is drawn wholly beside the paper is not on that paper
        if (0..2).all(|k| low[k] < corner[k] + size[k] / unit && high[k] > corner[k]) {
            return Some(Paper { corner, unit, size });
        }
    }
    // a layout that does not tell its paper: as large as what lies on it, in inches when that is
    // no larger than a sheet of them
    let long = content[0].max(content[1]);
    let unit = if long <= 50.0 { 0.0254 } else { 0.001 };
    let edge = (long * 0.02).max(1e-6);
    Some(Paper { corner: low.map(|v| v - edge), unit, size: content.map(|v| (v + 2.0 * edge) * unit) })
}

/// The colour of something on the paper; none for what is white on the dark screen of the drawing
/// program, or has no colour: it is printed black.
fn ink(color: [u8; 4]) -> Option<[u8; 3]> {
    match color {
        [255, 255, 255, _] | [0, 0, 0, _] | [184, 184, 189, _] => None,
        [r, g, b, _] => Some([r, g, b]),
    }
}

/// The part of a line in a box.
fn clip(line: [[f64; 2]; 2], low: [f64; 2], high: [f64; 2]) -> Option<[[f64; 2]; 2]> {
    let [a, b] = line;
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for k in 0..2 {
        let d = b[k] - a[k];
        if d == 0.0 {
            if a[k] < low[k] || a[k] > high[k] { return None; }
            continue;
        }
        let (s, t) = ((low[k] - a[k]) / d, (high[k] - a[k]) / d);
        from = from.max(s.min(t));
        to = to.min(s.max(t));
    }
    (from < to).then(|| [from, to].map(|t| [0, 1].map(|k| a[k] + t * (b[k] - a[k]))))
}

/// The part of an outline in a box.
fn clip_outline(mut outline: Vec<[f64; 2]>, low: [f64; 2], high: [f64; 2]) -> Vec<[f64; 2]> {
    for (k, bound, above) in [(0, low[0], true), (0, high[0], false), (1, low[1], true), (1, high[1], false)] {
        let inside = |p: &[f64; 2]| if above { p[k] >= bound } else { p[k] <= bound };
        if outline.iter().all(inside) { continue; }
        let mut kept = Vec::new();
        for (i, p) in outline.iter().enumerate() {
            let q = &outline[(i + 1) % outline.len()];
            if inside(p) { kept.push(*p); }
            if inside(p) != inside(q) {
                let t = (bound - p[k]) / (q[k] - p[k]);
                kept.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
        }
        outline = kept;
    }
    outline
}

/// What a viewport shows its part of the model within: its box, and its outline when that is
/// something else.
struct Within {
    low: [f64; 2],
    high: [f64; 2],
    outline: Option<Vec<[f64; 2]>>,
}

impl Within {
    fn line(&self, ends: [[f64; 2]; 2]) -> Vec<[[f64; 2]; 2]> {
        let Some([a, b]) = clip(ends, self.low, self.high) else { return Vec::new() };
        match &self.outline { Some(outline) => bim_core::within::line(outline, a, b), None => vec![[a, b]] }
    }

    fn region(&self, loops: Vec<Vec<[f64; 2]>>) -> Vec<Vec<[f64; 2]>> {
        let loops: Vec<_> = loops.into_iter().map(|l| clip_outline(l, self.low, self.high)).filter(|l| l.len() > 2).collect();
        match &self.outline { Some(outline) => bim_core::within::region(outline, &loops), None => loops }
    }

    fn holds(&self, p: [f64; 2]) -> bool {
        (0..2).all(|k| p[k] >= self.low[k] && p[k] <= self.high[k]) && self.outline.as_ref().is_none_or(|outline| bim_core::within::holds(outline, p))
    }
}

/// The outline of a viewport that is no box, on the paper.
fn outline(document: &CadDocument, v: &Viewport) -> Option<Vec<[f64; 2]>> {
    let entity = document.get_entity(v.clip_boundary_handle).filter(|_| !v.clip_boundary_handle.is_null())?;
    let lines = crate::underlay::curves(entity, &glam::DMat4::IDENTITY)?;
    let mut points: Vec<[f64; 2]> = lines.iter().map(|line| line[0]).chain(lines.last().map(|line| line[1])).map(|p| [p.x, p.y]).collect();
    points.dedup();
    let near = |a: [f64; 2], b: [f64; 2]| (0..2).all(|k| (a[k] - b[k]).abs() < 1e-9 * (1.0 + a[k].abs()));
    if points.len() > 1 && near(points[0], points[points.len() - 1]) { points.pop(); }
    (points.len() > 2 && points.iter().flatten().all(|v| v.is_finite())).then_some(points)
}

/// What a layer list, lines and texts become on a sheet.
struct Drawing {
    sheet: Sheet,
    paper: Paper,
    /// The room for lines that is left, and how many did not fit.
    room: usize,
    lost: usize,
}

impl Drawing {
    fn on(&self, p: [f64; 2]) -> [f32; 2] { [0, 1].map(|k| ((p[k] - self.paper.corner[k]) * self.paper.unit) as f32) }

    /// A line of the paper space on the sheet, in its colour and as wide as it is told to be (mm).
    fn line(&mut self, ends: [[f64; 2]; 2], color: [u8; 4], width: Option<f64>, within: Option<&Within>) {
        if !ends.iter().flatten().all(|v| v.is_finite()) { return; }
        for part in within.map_or_else(|| vec![ends], |within| within.line(ends)) {
            let [a, b] = part.map(|p| self.on(p));
            if a == b { continue; }
            if self.room == 0 { self.lost += 1; continue; }
            self.room -= 1;
            self.sheet.lines.push([a, b]);
            self.sheet.line_colors.push(ink(color));
            self.sheet.line_widths.push(width.map(|mm| (mm * 0.001) as f32));
        }
    }

    /// Puts what is drawn flat on the paper: a point through `point`, a direction through `way`,
    /// within a viewport when there is one, the layers `off` left out. The dashes of a line are
    /// `dash` times as long in the model as their line type says.
    fn put(&mut self, flat: &Flat, point: &dyn Fn(DVec3) -> [f64; 2], way: &dyn Fn(DVec3) -> [f64; 2], within: Option<&Within>, dash: f64, off: &HashSet<u32>) {
        let finite = |p: &[f64; 2]| p[0].is_finite() && p[1].is_finite();
        for fill in flat.fills.iter().filter(|f| !off.contains(&f.layer)) {
            let loops: Vec<Vec<[f64; 2]>> = fill.loops.iter().map(|l| l.iter().map(|p| point(*p)).collect::<Vec<_>>()).filter(|l| l.iter().all(finite)).collect();
            let loops = match within { Some(within) => within.region(loops), None => loops };
            let loops: Vec<Vec<[f32; 2]>> = loops.into_iter().filter(|l| l.len() > 2).map(|l| l.into_iter().map(|p| self.on(p)).collect()).collect();
            // (a fill that is quite black stands for the paper)
            if !loops.is_empty() { self.sheet.fills.push(DraftFill { element: 0, loops, color: ink(fill.color).unwrap_or([1, 1, 1]) }); }
        }
        for line in flat.lines.iter().filter(|l| !off.contains(&l.layer)) {
            self.line(line.ends.map(point), line.color, line.width, within);
        }
        for run in flat.runs.iter().filter(|r| !off.contains(&r.layer)) {
            let lengths: Vec<f64> = run.lengths.iter().map(|length| length * dash).collect();
            let lines = super::strokes::dashed(&run.points, &lengths).unwrap_or_else(|| run.points.windows(2).map(|pair| [pair[0], pair[1]]).collect());
            for ends in lines { self.line(ends.map(point), run.color, run.width, within); }
        }
        let font = letters::font();
        for text in flat.texts.iter().filter(|t| !off.contains(&t.layer)) {
            let (mut at, mut along, up) = (point(text.at), way(text.along), way(text.up));
            let (wide, high) = (along[0].hypot(along[1]), up[0].hypot(up[1]));
            let turned = along[0] * up[1] - along[1] * up[0];
            // one that is looked at from its side cannot be read
            if !finite(&at) || !(wide > 0.0 && high > 0.0) || turned.abs() < 0.2 * wide * high { continue; }
            let look = &text.piece.look;
            let length = text.piece.length();
            let mut align = text.piece.align;
            if turned < 0.0 {
                // one in a mirrored block is written so that it can be read, in the same place
                along = along.map(|v| -v);
                align = 2 - align.min(2);
            }
            let middle = length * [0.5, 0.0, -0.5][usize::from(align.min(2))];
            let centre = [0, 1].map(|k| at[k] + along[k] * middle + up[k] * look.em * font.capital / 2.0);
            if within.is_some_and(|within| !within.holds(centre)) { continue; }
            // its box: its lines are 1.3 of their size high, the letters in the middle of that
            let foot = (1.3 - font.above - font.below) / 2.0 + font.below;
            at = [0, 1].map(|k| at[k] - up[k] * look.em * foot);
            let size = (look.em * high * self.paper.unit) as f32;
            let width = (length * wide * self.paper.unit) as f32;
            let [x, y] = self.on(at);
            if !(size.is_finite() && width.is_finite() && size > 0.0) { continue; }
            self.sheet.texts.push(DraftText {
                element: 0, at: [x - width * [0.0, 0.5, 1.0][usize::from(align.min(2))], y], width, height: 1.3 * size, size, align,
                angle: along[1].atan2(along[0]) as f32, text: text.piece.text.clone(),
                face: crate::typeface::Face {
                    bold: look.bold, italic: look.italic || look.lean > 0.05, underline: look.underline, width: (look.width * wide / high).clamp(0.1, 10.0) as f32,
                    color: ink(text.color), ..crate::typeface::Face::of(&look.family)
                },
            });
        }
    }
}

/// The scale of a viewport as it is written: "1:50".
fn written(ratio: f64) -> String {
    if !(ratio.is_finite() && ratio > 0.0) { return String::new(); }
    let tidy = |v: f64| if (v - v.round()).abs() < 0.005 * v { format!("{}", v.round()) } else { format!("{}", (v * 100.0).round() / 100.0) };
    if ratio <= 1.0 { format!("1:{}", tidy(1.0 / ratio)) } else { format!("{}:1", tidy(ratio)) }
}

/// A page as a sheet, what lies on its paper being `own`; the views of its viewports are added to
/// `views`, each with the layers that are frozen in it. None for one with nothing to show.
pub(super) fn sheet(document: &CadDocument, page: &Page, own: &Flat, shown: &Shown, views: &mut Vec<(SavedView, Vec<String>)>, room: &mut usize, omitted: &mut BTreeMap<String, usize>) -> Option<Sheet> {
    if own.is_empty() && !page.has_viewports() { return None; }
    let paper = paper(page, own)?;
    let rect = SheetRect { min: [0.0; 2], max: paper.size.map(|v| v as f32) };
    let mut drawing = Drawing { sheet: Sheet::new(String::new(), page.name.clone(), Some(rect), Vec::new()), paper, room: *room, lost: 0 };
    let sides = page.viewports.iter().filter(|v| v.status.perspective).count();
    if sides > 0 { *omitted.entry("lines and texts in a viewport in perspective".into()).or_default() += sides; }
    for (number, v) in page.viewports.iter().enumerate() {
        let look = Look::of(v);
        let half = [v.width / 2.0, v.height / 2.0];
        let (low, high) = ([0, 1].map(|k| look.middle[k] - half[k]), [0, 1].map(|k| look.middle[k] + half[k]));
        let frozen: Vec<String> = v.frozen_layers.iter().filter_map(|handle| document.layers.iter().find(|layer| layer.handle == *handle)).map(|layer| layer.name.clone()).collect();
        let within = Within { low, high, outline: outline(document, v) };
        if !v.status.perspective {
            // the dashes are as long in every viewport as on the paper itself, unless the drawing
            // has them as long as in the model
            let dash = if document.header.paper_space_linetype_scaling { 1.0 / look.scale } else { 1.0 };
            let off: HashSet<u32> = frozen.iter().filter_map(|name| shown.flat.places.get(name)).copied().collect();
            drawing.put(shown.flat, &|p| look.point(p), &|d| look.way(d), Some(&within), dash, &off);
        }
        // what a metre of the model is on the paper
        let ratio = look.scale * drawing.paper.unit / shown.scale;
        let name = format!("{} – {}", page.name, number + 1);
        let view = shown.bodies.then(|| {
            // (the eye of one in perspective is as far from what it looks at as its direction is long)
            let eye = look.target + DVec3::new(v.view_direction.x, v.view_direction.y, v.view_direction.z);
            views.push((SavedView {
                name: name.clone(), kind: ViewKind::ThreeD,
                camera: Some(ViewCamera {
                    eye: (eye * shown.scale - shown.origin).as_vec3().to_array(), forward: (-look.back).as_vec3().to_array(), perspective: v.status.perspective, fov_y: None,
                }),
                clip: None, plan: None, level: None, folder: vec![page.name.clone()], shadows: None, style: None, drawing: None,
            }, frozen));
            views.len() - 1
        });
        // the point of the view's own drawing in the middle of the viewport
        let at = look.looked_at();
        let anchor = [at[0] * shown.scale - shown.origin.dot(look.right), at[1] * shown.scale - shown.origin.dot(look.up)];
        let rect = SheetRect { min: drawing.on(low), max: drawing.on(high) };
        drawing.sheet.viewports.push(SheetViewport {
            title: name, view, rect, estimated: false, scale: if v.status.perspective { String::new() } else { written(ratio) }, detail: None, label: None,
            origin: drawing.on(look.middle), ratio: ratio as f32, drawing: None, anchor: (!v.status.perspective).then_some(anchor), turn: [look.turn[0], -look.turn[1]], draft: None,
            // (the drawing writes its own titles)
            written: Some(String::new()), face: crate::typeface::Face::default(), split: None,
            outline: within.outline.map(|points| points.into_iter().map(|p| drawing.on(p)).collect()),
        });
    }
    drawing.put(own, &|p| [p.x, p.y], &|d| [d.x, d.y], None, 1.0, &HashSet::new());
    if drawing.sheet.line_widths.iter().all(Option::is_none) { drawing.sheet.line_widths.clear(); }
    if drawing.lost > 0 { *omitted.entry("line on a sheet past the limit".into()).or_default() += drawing.lost; }
    *room = drawing.room;
    Some(drawing.sheet)
}

/// The room there is for lines on the sheets of a drawing.
pub(super) fn room() -> usize { MAX_LINES }
