//! The sheets a file brings (those of a Revit model) as drawings to export, with all their tab in
//! the app shows: the title block with its colours and its images, the views with their
//! dimensions, texts and tags, the legends and drafting views, the 3D views in hidden lines and the
//! schedules.

use super::{filled, Align, Dim2d, Drawing2d, Line2d, Pen, Polygon2d, Rules, Space, Text2d};
use crate::document::{Dimension, Document, Note, Tick, SHEET_SCALE};
use crate::drawing::Cut;
use crate::model::{Draft, DraftText, Sheet, SheetTable, SheetViewport};
use crate::typeface::Face;
use std::sync::Arc;

/// What a sheet shows that its file keeps beside it.
#[derive(Default)]
pub struct SheetParts<'a> {
    /// The legends and drafting views of its file.
    pub drafts: &'a [Draft],
    /// The schedules on it, filled in ([`SheetTable::filled`]).
    pub tables: Vec<SheetTable>,
}

type Crop = Option<([f64; 2], [f64; 2])>;

/// The letters of a view's title, and of the scale under it (their em, metres on paper).
const TITLE: f64 = 0.0035;
const TITLE_SCALE: f64 = 0.0025;
/// A line of text to its em, and the room under its letters for the tail of a g.
const LEADING: f64 = 1.3;
const TAIL: f64 = 0.25;
/// How far apart tab stops are where a text does not say, and about how wide a letter is (ems).
const TAB: f32 = 4.0;
const LETTER: f64 = 0.5;
const WHITE: [u8; 3] = [255; 3];

/// The typeface and the height of letters with this em: a typeface of its own is set by its em, the
/// usual one by the height of its capitals.
fn lettered(face: &Face, em: f64) -> (Option<Arc<str>>, f64) {
    if face.family.trim().is_empty() { (None, em * 0.7) } else { (Some(face.family.clone()), em) }
}

impl Drawing2d {
    /// What `loops` fill, in one colour.
    fn area(&mut self, loops: &[Vec<[f64; 2]>], color: [u8; 3]) {
        self.polygons.extend(filled(loops, None).into_iter().map(|points| Polygon2d { points, color }));
    }

    fn worded(&mut self, at: [f64; 2], em: f64, text: String, face: &Face, color: Option<[u8; 3]>, align: Align, angle: f64) {
        let (family, height) = lettered(face, em);
        self.texts.push(Text2d { family, bold: face.bold, italic: face.italic, color: face.color.or(color), pen: Pen::Text, at, height, text, align, angle });
    }

    /// A text in its box, as a tab lays it down: each of its lines, the last on the foot of the box,
    /// from the left, the middle or the right of it, turned about its foot where they start. `to`
    /// brings its place to the paper, where its metre is `ratio`.
    fn boxed(&mut self, t: &DraftText, to: &dyn Fn([f32; 2]) -> [f64; 2], ratio: f64, color: Option<[u8; 3]>) {
        let (em, foot) = (f64::from(t.size) * ratio, to(t.at));
        let align = [Align::Left, Align::Center, Align::Right][t.align.min(2) as usize];
        let across = [0.0, 0.5, 1.0][t.align.min(2) as usize] * f64::from(t.width) * ratio;
        let (sin, cos) = f64::from(t.angle).sin_cos();
        let rows = t.text.lines().count();
        for (k, row) in t.text.lines().enumerate().filter(|(_, row)| !row.trim().is_empty()) {
            let up = (rows - 1 - k) as f64 * em * LEADING + em * TAIL;
            // (a line with tabs in the pieces between them, each from the stop its tab runs to)
            let align = if row.contains('\t') { Align::Left } else { align };
            let (mut along, stop) = (if row.contains('\t') { 0.0 } else { across }, f64::from(if t.face.tab > 0.0 { t.face.tab } else { TAB }) * em);
            for (i, piece) in row.split('\t').enumerate() {
                if i > 0 {
                    along = ((along / stop).floor() + 1.0) * stop;
                }
                if !piece.trim().is_empty() {
                    let at = [foot[0] + along * cos - sin * up, foot[1] + along * sin + cos * up];
                    self.worded(at, em, piece.to_string(), &t.face, color, align, f64::from(t.angle));
                }
                along += piece.chars().count() as f64 * em * LETTER;
            }
        }
    }

    /// A legend or drafting view, `to` bringing a point of it to the paper.
    fn draft(&mut self, draft: &Draft, to: &dyn Fn([f32; 2]) -> [f64; 2], ratio: f64) {
        for f in &draft.fills {
            let loops: Vec<Vec<[f64; 2]>> = f.loops.iter().map(|l| l.iter().map(|q| to(*q)).collect()).collect();
            // (one without a colour of its own masks what lies under it)
            self.area(&loops, if f.color == [0; 3] { WHITE } else { f.color });
        }
        for (k, l) in draft.lines.iter().enumerate() {
            self.lines.push(Line2d { color: draft.line_colors.get(k).copied().flatten(), ..Line2d::new(Pen::Detail, to(l.a), to(l.b)) });
        }
        for m in &draft.dimensions {
            let (a, b) = (to(m.from), to(m.to));
            let run = (b[0] - a[0]).hypot(b[1] - a[1]);
            if run <= 0.0 {
                continue;
            }
            let (u, tick) = ([(b[0] - a[0]) / run, (b[1] - a[1]) / run], m.style.tick_size);
            self.lines.push(Line2d::new(Pen::Dimension, a, b));
            for (q, from, inward) in [(a, to(m.measured[0]), 1.0), (b, to(m.measured[1]), -1.0)] {
                self.lines.push(Line2d::new(Pen::Dimension, from, q));
                let off = |along: f64, side: f64| [q[0] + u[0] * along - u[1] * side, q[1] + u[1] * along + u[0] * side];
                match m.style.tick {
                    Tick::Slash => self.lines.push(Line2d::new(Pen::Dimension, off(-tick, -tick), off(tick, tick))),
                    Tick::Dot | Tick::Ring => {
                        let points = (0..12).map(|k| (f64::from(k) * std::f64::consts::TAU / 12.0).sin_cos()).map(|(s, c)| off(c * tick / 2.0, s * tick / 2.0)).collect();
                        self.polygons.push(Polygon2d { points, color: [0; 3] });
                    }
                    Tick::Arrow => self.polygons.push(Polygon2d { points: vec![q, off(tick * inward, tick * 0.27), off(tick * inward, -tick * 0.27)], color: [0; 3] }),
                    Tick::None => {}
                }
            }
            // its figure over the line, and beside one that runs up
            let em = m.style.size;
            let figure = m.style.figure(f64::from((m.to[0] - m.from[0]).hypot(m.to[1] - m.from[1])));
            let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let at = if u[1].abs() > u[0].abs() { [middle[0] - em * (figure.chars().count() as f64 * 0.3 + 0.4), middle[1] - em * 0.35] } else { [middle[0], middle[1] + em * 0.35] };
            self.worded(at, em, figure, &Face::default(), None, Align::Center, 0.0);
        }
        for t in &draft.texts {
            self.boxed(t, to, ratio, None);
        }
    }

    /// A schedule on the sheet: the borders of its cells, their texts and their images.
    fn table(&mut self, table: &SheetTable, to: &dyn Fn([f32; 2]) -> [f64; 2]) {
        let lefts: Vec<f32> = std::iter::once(0.0).chain(table.columns.iter().scan(0.0, |x, w| { *x += w; Some(*x) })).collect();
        let at = |k: usize| table.origin[0] + lefts[k.min(lefts.len() - 1)];
        let mut top = table.origin[1];
        for row in &table.rows {
            let foot = top - row.height;
            let border = |d: &mut Self, left: f32, right: f32| {
                let c = [[left, top], [right, top], [right, foot], [left, foot]].map(to);
                d.lines.extend((0..4).map(|k| Line2d::new(Pen::Detail, c[k], c[(k + 1) % 4])));
            };
            if row.plain {
                border(self, at(0), at(usize::MAX));
            }
            for cell in &row.cells {
                let (left, right) = if row.title { (at(0), at(usize::MAX)) } else { (at(cell.column as usize), at(cell.column as usize + cell.span.max(1) as usize)) };
                if !row.plain {
                    border(self, left, right);
                }
                let (wide, high) = (right - left, row.height);
                if let Some(image) = &cell.image {
                    // as far as its own shape allows, clear of the borders
                    let room = (wide.min(high) * 0.08).min(0.0006);
                    let side = (wide - 2.0 * room).min(high - 2.0 * room).max(0.0);
                    self.picture(image, to([(left + right) / 2.0, (top + foot) / 2.0]), [f64::from(side); 2]);
                    continue;
                }
                if cell.text.is_empty() {
                    continue;
                }
                let pad = (cell.size * 0.4).min(wide / 4.0);
                let height = cell.text.lines().count().max(1) as f32 * cell.size * LEADING as f32;
                let room = (high - height).max(0.0);
                let lift = [room - pad.min(room / 2.0), room / 2.0, pad.min(room / 2.0)][cell.vertical.min(2) as usize];
                let text = DraftText { element: 0, at: [left + pad, foot + lift], width: (wide - 2.0 * pad).max(0.0), height, size: cell.size, align: cell.align, angle: 0.0, text: cell.text.clone(), face: Face::default() };
                self.boxed(&text, to, 1.0, None);
            }
            top = foot;
        }
    }

    /// An image of `size` round `centre`; one that cannot be read is left out.
    fn picture(&mut self, image: &iced::widget::image::Handle, centre: [f64; 2], size: [f64; 2]) {
        let bounds = [[0, 1].map(|k| centre[k] - size[k] / 2.0), [0, 1].map(|k| centre[k] + size[k] / 2.0)];
        self.images.extend(crate::export::ifcx_beside::encoded(image).and_then(|bytes| crate::raster::PlacedImage::new(bytes, bounds).ok()));
    }
}

/// The pieces a placed view shows in: each its part of the drawing, how far it is moved, and whether
/// the crop is split (parts of the view left out and the pieces moved together).
pub fn pieces(v: &SheetViewport, crop: Crop) -> Vec<(Crop, [f64; 2], bool)> {
    match (&v.split, crop) {
        (Some(split), Some((lo, hi))) => split
            .pieces
            .iter()
            .map(|p| {
                let k = usize::from(split.axis.min(1));
                let (mut low, mut high, mut shift) = (lo, hi, [0.0; 2]);
                let span = hi[k] - lo[k];
                (low[k], high[k], shift[k]) = (lo[k] + p[0] * span, lo[k] + p[1] * span, p[2]);
                (Some((low, high)), shift, true)
            })
            .collect(),
        _ => vec![(crop, [0.0, 0.0], false)],
    }
}

/// What the box of a viewport shows of its view's own drawing, measured from the point of the
/// drawing at its position; for a view that is turned on the sheet the box round that.
pub fn box_crop(v: &SheetViewport) -> Crop {
    let at = v.anchor.filter(|_| !v.estimated && v.ratio > 0.0)?;
    let [cx, cy] = v.turn;
    let corners = [[v.rect.min[0], v.rect.min[1]], [v.rect.max[0], v.rect.min[1]], v.rect.max, [v.rect.min[0], v.rect.max[1]]].map(|p| {
        let [x, y] = [0, 1].map(|k| f64::from((p[k] - v.origin[k]) / v.ratio));
        [at[0] + x * cx - y * cy, at[1] + x * cy + y * cx]
    });
    let of = |pick: fn(f64, f64) -> f64| [0, 1].map(|k| corners.iter().map(|c| c[k]).reduce(pick).unwrap_or_default());
    Some((of(f64::min), of(f64::max)))
}

/// Whether a piece of a view shows an annotation that stands at `q`: of a split view only the piece
/// it is in does.
pub fn shows(crop: Crop, split: bool, q: [f64; 2]) -> bool {
    !split || crop.is_some_and(|(lo, hi)| (0..2).all(|k| q[k] >= lo[k] && q[k] <= hi[k]))
}

/// The drawing of a sheet read from a file (a Revit sheet), on its paper in metres from the
/// paper's lower left corner, as its tab shows it. `cut` gives a view's cut by its path, and that of
/// a 3D view by its key ([`crate::model::view3d_key`]).
pub fn model_sheet_drawing(doc: &Document, sheet: &Sheet, parts: &SheetParts, cut: &dyn Fn(&str) -> Option<Arc<Cut>>) -> Drawing2d {
    // a sheet without a paper of its own is as large as the box around what it places
    let covers = sheet.paper.or_else(|| sheet.viewports.iter().map(|v| v.rect).reduce(crate::model::SheetRect::union)).unwrap_or(crate::model::SheetRect { min: [0.0; 2], max: [0.42, 0.297] });
    let zero = [f64::from(covers.min[0]), f64::from(covers.min[1])];
    let size = [f64::from(covers.max[0]) - zero[0], f64::from(covers.max[1]) - zero[1]];
    let on_paper = |p: [f32; 2]| [f64::from(p[0]) - zero[0], f64::from(p[1]) - zero[1]];
    let mut d = Drawing2d { polygons: Vec::new(), images: Vec::new(), name: sheet.title.clone(), space: Space::Paper, paper: Some(size), lines: Vec::new(), texts: Vec::new(), dimensions: Vec::new() };
    d.rectangle(Pen::Frame, [0.0, 0.0], size);
    // the title block: its regions, its lines, its images and its texts
    for f in &sheet.fills {
        let loops: Vec<Vec<[f64; 2]>> = f.loops.iter().map(|l| l.iter().map(|q| on_paper(*q)).collect()).collect();
        d.area(&loops, if f.color == [0; 3] { WHITE } else { f.color });
    }
    let own = |k: usize| if sheet.line_colors.len() == sheet.lines.len() { sheet.line_colors[k] } else { None };
    for (k, line) in sheet.lines.iter().enumerate() {
        let usual = Line2d::new(Pen::Frame, on_paper(line[0]), on_paper(line[1]));
        // (one of no width is as thin as it can be drawn)
        d.lines.push(Line2d { width: sheet.line_width(k).map_or(usual.width, |w| (f64::from(w) * 1000.0).max(0.05)), color: own(k), ..usual });
    }
    for i in &sheet.images {
        d.picture(&i.image, on_paper(i.center), i.size.map(f64::from));
    }
    // a text on a dark region is written in the colour of the paper, to stay readable
    let dark = |p: [f32; 2]| {
        sheet.fills.iter().any(|f| {
            let c = f.color.map(f32::from);
            f.color != [0; 3] && 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] < 0.4 * 255.0 && bim_core::predicates::in_loops(&f.loops, p)
        })
    };
    for t in &sheet.texts {
        let middle = [t.at[0] + t.width.min(t.size * 4.0) / 2.0, t.at[1] + t.height / 2.0];
        d.boxed(t, &on_paper, 1.0, dark(middle).then_some(WHITE));
    }
    for table in &parts.tables {
        d.table(table, &on_paper);
    }
    for v in &sheet.viewports {
        let ratio = f64::from(v.ratio);
        if let Some(draft) = v.draft.and_then(|k| parts.drafts.get(k)) {
            d.draft(draft, &|q| on_paper([v.origin[0] + q[0] * v.ratio, v.origin[1] + q[1] * v.ratio]), ratio);
        } else {
            d.placed(doc, v, cut, &on_paper);
        }
        // its title where the sheet has it, else under its box
        let at = on_paper(v.label.unwrap_or([v.rect.min[0], v.rect.min[1] - TITLE as f32 * 1.4]));
        let title = v.written.clone().unwrap_or_else(|| v.detail.iter().map(String::as_str).chain([v.title.as_str()]).collect::<Vec<_>>().join("  "));
        if !title.trim().is_empty() {
            d.worded([at[0], at[1] + TITLE * TAIL], TITLE, title, &v.face, None, Align::Left, 0.0);
        }
        if v.written.is_none() && !v.scale.trim().is_empty() {
            d.worded([at[0], at[1] - TITLE_SCALE * LEADING], TITLE_SCALE, v.scale.clone(), &Face::default(), None, Align::Left, 0.0);
        }
    }
    d
}

impl Drawing2d {
    /// A view of the document, or a 3D view in hidden lines, where the sheet has it, turned as it
    /// lies. Its dimensions, texts and the lines of its tags reach past its crop.
    fn placed(&mut self, doc: &Document, v: &SheetViewport, cut: &dyn Fn(&str) -> Option<Arc<Cut>>, on_paper: &dyn Fn([f32; 2]) -> [f64; 2]) {
        let path = v.drawing.as_deref().filter(|path| doc.view_marks(path).is_some());
        let (cut, crop) = match (path, v.view) {
            (Some(path), _) => (cut(path), doc.view_marks(path).and_then(|(_, crop)| crop)),
            (None, Some(view)) => match cut(&crate::model::view3d_key(view)) {
                Some(cut) => (Some(cut), box_crop(v)),
                None => return,
            },
            (None, None) => return,
        };
        let extent = cut.as_ref().and_then(|c| c.extent).map(|(lo, hi)| (lo.map(f64::from), hi.map(f64::from)));
        // the point of the view's drawing that the sheet holds, and where: as the sheet's tab
        let (from, at) = match (v.anchor, crop, extent) {
            (Some(anchor), ..) => (anchor, v.origin),
            (None, Some((lo, _)), _) => (lo, v.rect.min),
            (None, None, Some((lo, hi))) => ([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0], v.rect.center()),
            (None, None, None) => return,
        };
        let (ratio, [cx, cy], at) = (f64::from(v.ratio), v.turn, on_paper(at));
        let per_metre = if ratio > 0.0 { 1.0 / ratio } else { SHEET_SCALE };
        let outline: Option<Vec<[f64; 2]>> = v.outline.as_ref().map(|o| o.iter().map(|p| on_paper(*p)).collect());
        let dimensions: &[Dimension] = path.map_or(&[], |path| doc.view_dimensions(path));
        let notes: Vec<Note> = path.map(|path| doc.view_notes(path).unwrap_or(&[]).iter().chain(doc.view_tags(path)).cloned().collect()).unwrap_or_default();
        for (crop, shift, split) in pieces(v, crop) {
            let to = |q: [f64; 2]| {
                let (dx, dy) = (q[0] + shift[0] - from[0], q[1] + shift[1] - from[1]);
                [at[0] + (dx * cx + dy * cy) * ratio, at[1] + (dy * cx - dx * cy) * ratio]
            };
            let here = |a: [f64; 2], b: [f64; 2]| shows(crop, split, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
            let (first_line, first_text) = (self.lines.len(), self.texts.len());
            self.view(cut.as_deref(), crop, (&[], &[], None), doc, &to, 1.0, per_metre, &Rules::default());
            // within an outline that is no box
            if let Some(outline) = &outline {
                let drawn = self.lines.split_off(first_line);
                self.lines.extend(drawn.into_iter().flat_map(|l| bim_core::within::line(outline, l.a, l.b).into_iter().map(move |[a, b]| Line2d { a, b, ..l.clone() })));
            }
            let Some(path) = path else { continue };
            // the regions it fills in one colour: a white one masks what the view drew under it
            for fill in doc.view_fills(path) {
                for points in filled(&fill.loops, crop) {
                    let points = points.into_iter().map(to).collect();
                    if fill.color == WHITE { self.mask(points, first_line) } else { self.polygons.push(Polygon2d { points, color: fill.color }) }
                }
            }
            let pens = doc.detail_pens(path);
            for (k, &[a, b]) in doc.view_lines(path).iter().chain(doc.view_symbols(path)).enumerate().filter(|(_, l)| here(l[0], l[1])) {
                let mut line = Line2d::new(Pen::Detail, to(a), to(b));
                if let Some((_, rgb, width)) = pens.iter().find(|(range, _, _)| range.contains(&k)) {
                    (line.color, line.width) = (Some(*rgb), *width);
                }
                self.lines.push(line);
            }
            let kept: Vec<Dimension> = dimensions.iter().filter(|m| here(m.from, m.to)).cloned().collect();
            let said: Vec<Note> = notes.iter().filter(|n| here(n.at, n.at)).cloned().collect();
            let first = self.dimensions.len();
            self.view(None, None, (&kept, &said, None), doc, &to, 1.0, per_metre, &Rules::default());
            // (a figure is as high as its style says, whatever the kind of drawing)
            let styles = kept.iter().flat_map(|m| m.intervals().map(|_| doc.dimension_style(m.style)));
            for (dimension, style) in self.dimensions[first..].iter_mut().zip(styles) {
                *dimension = Dim2d { text_height: style.paper_font_size() * if style.label_family().is_some() { 1.0 } else { 0.7 }, ..dimension.clone() };
            }
            // its texts keep their own way on the sheet when the view is turned
            let turned = cy.atan2(cx);
            self.texts[first_text..].iter_mut().for_each(|t| t.angle -= turned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DraftDimension, DraftFill, DraftKind, DraftLine, SheetImage, SheetRect, TableCell, TableRow};

    fn viewport(rect: SheetRect) -> SheetViewport {
        SheetViewport {
            title: "Plan".into(), view: None, rect, estimated: false, scale: "1:50".into(), detail: None, label: None, origin: [0.1, 0.1], ratio: 0.02, drawing: None,
            anchor: Some([0.0, 0.0]), turn: [1.0, 0.0], draft: None, written: None, face: Default::default(), split: None, outline: None,
        }
    }

    #[test]
    fn the_export_of_a_sheet_has_all_its_tab_shows() {
        let mut sheet = Sheet::new("A-01".into(), "Plans".into(), Some(SheetRect { min: [0.0; 2], max: [0.42, 0.297] }), Vec::new());
        let square = |lo: f32, hi: f32| vec![vec![[lo, lo], [hi, lo], [hi, hi], [lo, hi]]];
        sheet.fills = vec![DraftFill { element: 1, loops: square(0.3, 0.4), color: [55, 17, 60] }];
        sheet.lines = vec![[[0.3, 0.3], [0.4, 0.3]], [[0.3, 0.2], [0.4, 0.2]]];
        sheet.line_colors = vec![Some([69, 182, 168]), None];
        let text = |at: [f32; 2], said: &str| DraftText { element: 1, at, width: 0.05, height: 0.0052, size: 0.004, align: 0, angle: 0.0, text: said.into(), face: Default::default() };
        sheet.texts = vec![text([0.32, 0.35], "On the bar"), text([0.02, 0.02], "On the paper"), text([0.02, 0.05], "Before\tafter")];
        let pixel = iced::widget::image::Handle::from_rgba(1, 1, vec![255, 0, 0, 255]);
        sheet.images = vec![SheetImage { center: [0.2, 0.2], size: [0.04, 0.02], angle: 0.0, image: pixel.clone() }];
        // a legend at 1:50 with a region, a line in a colour of its own, a dimension and a text
        let style = Arc::new(crate::document::DimensionStyle { size: 0.0025, tick: Tick::Slash, ..Document::default().dimension_style(0).clone() });
        let draft = Draft {
            id: 9, name: "Legend".into(), kind: DraftKind::Legend, scale: 50.0, lines: vec![DraftLine { element: 1, a: [0.0, 0.0], b: [1.0, 0.0] }], line_colors: vec![Some([255, 0, 0])],
            texts: vec![DraftText { size: 0.125, height: 0.1625, width: 1.0, ..text([1.0, 1.0], "Pile") }],
            dimensions: vec![DraftDimension { element: 1, from: [0.0, 1.0], to: [2.0, 1.0], measured: [[0.0, 0.5], [2.0, 0.5]], style }],
            fills: vec![DraftFill { element: 1, loops: square(0.0, 1.0), color: [200; 3] }],
        };
        let mut placed = viewport(SheetRect { min: [0.1; 2], max: [0.2; 2] });
        placed.draft = Some(0);
        sheet.viewports = vec![placed];
        // a schedule of a title over two columns, one of them with an image
        let cell = |column: u16, said: &str| TableCell { column, span: 1, text: said.into(), size: 0.002, ..Default::default() };
        let rows = vec![
            TableRow { height: 0.008, cells: vec![cell(0, "Piles")], title: true, plain: false },
            TableRow { height: 0.006, cells: vec![TableCell { image: Some(pixel), ..cell(0, "") }, cell(1, "12")], title: false, plain: false },
        ];
        let table = SheetTable { schedule: "Piles".into(), origin: [0.02, 0.28], columns: vec![0.02, 0.03], rows };
        let drafts = [draft];
        let d = model_sheet_drawing(&Document::default(), &sheet, &SheetParts { drafts: &drafts, tables: vec![table] }, &|_| None);
        let said = |words: &str| d.texts.iter().find(|t| t.text == words).unwrap_or_else(|| panic!("{words} is not on the sheet"));
        // the title block in its colours, and a text on a dark region in that of the paper
        assert!(d.polygons.iter().any(|p| p.color == [55, 17, 60]) && d.lines.iter().any(|l| l.color == Some([69, 182, 168])));
        assert_eq!((said("On the bar").color, said("On the paper").color), (Some(WHITE), None));
        // the legend at its scale: a metre of it is 20 mm here
        assert!(d.polygons.iter().any(|p| p.color == [200; 3]));
        let red = d.lines.iter().find(|l| l.color == Some([255, 0, 0])).expect("the line of the legend");
        assert!((red.b[0] - red.a[0] - 0.02).abs() < 1e-6 && (red.a[0] - 0.1).abs() < 1e-6, "{red:?}");
        assert!((said("Pile").height - 0.0025 * 0.7).abs() < 1e-6 && (said("Pile").at[0] - 0.12).abs() < 1e-6, "{:?}", said("Pile"));
        assert!(d.texts.iter().any(|t| t.text == "2000"), "the figure of its dimension: {:?}", d.texts);
        // the schedule: the borders of its three cells, its texts, and the image of its cell beside that of the title block
        assert_eq!((said("Piles").text.as_str(), said("12").text.as_str(), d.images.len()), ("Piles", "12", 2));
        assert!(d.lines.iter().filter(|l| l.pen == Pen::Detail && l.color.is_none()).count() >= 12);
        // what stands after a tab starts at its stop, four letters of 4 mm on
        let after = said("after");
        assert!((after.at[0] - said("Before").at[0] - 0.016).abs() < 1e-6 && !d.texts.iter().any(|t| t.text.contains('\t')), "{after:?}");
        // and the title of the view under its box, with its scale
        assert!(said("Plan").at[1] < 0.1 && said("1:50").at[1] < said("Plan").at[1]);
    }

    #[test]
    fn the_dimensions_of_a_view_reach_past_its_crop() {
        let mut doc = Document::default();
        doc.add_level("Ground floor", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).unwrap();
        doc.set_crop(&plan, Some(([0.0, 0.0], [4.0, 3.0])));
        assert!(doc.add_dimension(&plan, [0.0, -1.0], [4.0, -1.0]) && doc.add_note(&plan, [1.0, 4.0], "Over the crop"));
        let mut v = viewport(SheetRect { min: [0.1; 2], max: [0.18, 0.16] });
        v.drawing = Some(plan);
        let sheet = Sheet::new("A-01".into(), "Plans".into(), Some(SheetRect { min: [0.0; 2], max: [0.42, 0.297] }), vec![v]);
        let d = model_sheet_drawing(&doc, &sheet, &SheetParts::default(), &|_| None);
        assert_eq!(d.dimensions.len(), 1);
        assert!((d.dimensions[0].from[1] - 0.08).abs() < 1e-6 && (d.dimensions[0].value - 4.0).abs() < 1e-6, "{:?}", d.dimensions[0]);
        let note = d.texts.iter().find(|t| t.text == "Over the crop").expect("the text");
        assert!((note.at[1] - 0.18).abs() < 1e-6, "{note:?}");
    }
}
