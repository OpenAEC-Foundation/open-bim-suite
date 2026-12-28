//! Drawing the marks: dimensions with their figures, the lines and fills of what is drawn, grid
//! and level lines with their bubbles, and texts, upright or turned.

use super::*;

/// How a dimension is drawn: how far its line stands off what it measures and the height of its
/// figure (logical pixels), what a metre of paper is on screen, and its style.
pub struct DimensionLook<'a> {
    pub offset: f32,
    pub paper: f32,
    pub size: f32,
    /// How far its figure was moved along the line.
    pub shift: f32,
    /// The colour behind its figure, for a style that lets nothing show there.
    pub behind: Option<Color>,
    /// A turned figure is in a kept layer ([`draw_turned_figure`]), so it is left out here.
    pub kept: bool,
    pub style: &'a DimensionStyle,
}

/// The figure of a dimension whose style lets it run along the line: what it says, the middle of
/// its foot, how it is turned and half its width.
pub(super) struct Figure {
    content: String,
    at: Point,
    angle: f32,
    half: f32,
    face: crate::typeface::Face,
}

/// Turned less than this (radians) a figure stands upright.
pub(super) const UPRIGHT: f32 = 1e-3;

/// Half the width of a figure, and a little beside it.
pub(super) fn figure_half(content: &str, look: &DimensionLook) -> f32 {
    look.style.label_family().map_or(content.chars().count() as f32 * 0.6, |family| crate::signs::em_width(&content, &family, false, false) as f32) * look.size / 2.0
}

impl Figure {
    /// That of the dimension from `a` to `b` on screen.
    pub(super) fn of(a: Point, b: Point, length: f64, look: &DimensionLook) -> Option<Self> {
        let (style, run) = (look.style, a.distance(b));
        if !style.aligned_text || run <= 0.0 {
            return None;
        }
        let (ux, uy) = ((b.x - a.x) / run, (b.y - a.y) / run);
        let angle = Some(style.label_angle(f64::from(ux), f64::from(-uy)) as f32).filter(|angle| angle.abs() > UPRIGHT).unwrap_or(0.0);
        let (sin, cos) = angle.sin_cos();
        let gap = style.label_gap as f32 * look.paper;
        let middle = Point::new((a.x + b.x) / 2.0 + uy * look.offset + ux * look.shift, (a.y + b.y) / 2.0 - ux * look.offset + uy * look.shift);
        let content = style.figure(length);
        let half = figure_half(&content, look);
        let face = style.label_family().as_deref().map_or_else(crate::typeface::Face::default, crate::typeface::Face::of);
        Some(Self { content, at: Point::new(middle.x - sin * gap, middle.y - cos * gap), angle, half, face })
    }

    /// The box it takes when its letters are `size` high.
    pub(super) fn room(&self, size: f32) -> Vec<Point> {
        let (sin, cos) = self.angle.sin_cos();
        let on = |x: f32, y: f32| Point::new(self.at.x + x * cos - y * sin, self.at.y - x * sin - y * cos);
        let (foot, head) = (-0.25 * size, 1.08 * size);
        vec![on(-self.half, foot), on(self.half, foot), on(self.half, head), on(-self.half, head)]
    }
}

/// Draws the figure of the dimension from `a` to `b` on screen when it is turned, with the pen of
/// a kept layer of `layer` large (see [`draw_turned_note`]).
pub(crate) fn draw_turned_figure(pen: &mut dyn crate::pen::Pen, layer: Size, a: Point, b: Point, length: f64, color: Color, look: &DimensionLook) {
    let Some(figure) = Figure::of(a, b, length, look).filter(|f| f.angle != 0.0) else { return };
    if !crate::typeface::in_reach(layer, figure.at, &figure.content, look.size) {
        return;
    }
    if let Some(paper) = look.behind.filter(|_| look.style.opaque) {
        pen.area(&[figure.room(look.size)], paper);
    }
    if look.size < LEGIBLE {
        pen.area(&[figure.room(look.size)], Color { a: color.a * 0.35, ..color });
        return;
    }
    draw_turned(pen, figure.at, &figure.content, look.size, color, Align::Center, figure.angle, &figure.face);
}

/// A dimension between two screen points: the dimension line `look.offset` to the left of
/// a → b (as seen with y up), extension lines from just off the points to just past it, its
/// style's mark at each end, and the length in its style's unit over the middle.
pub(crate) fn draw_dimension_px(frame: &mut Frame, a: Point, b: Point, length: f64, color: Color, look: DimensionLook) {
    draw_interval_px(frame, a, b, [a,b], true, length, color, look);
}

pub(crate) fn draw_interval_px(frame: &mut Frame, a: Point, b: Point, witnesses: [Point; 2], first_witness: bool, length: f64, color: Color, look: DimensionLook) {
    let run = a.distance(b);
    if run <= 0.0 {
        return;
    }
    let style = look.style;
    let (tick, gap, extension) = (look.paper * style.tick_size as f32, look.paper * style.gap as f32, look.paper * style.extension as f32);
    let (ux, uy) = ((b.x - a.x) / run, (b.y - a.y) / run);
    let (nx, ny) = (uy, -ux);
    let off = |q: Point, d: f32| Point::new(q.x + nx * d, q.y + ny * d);
    let (a2, b2) = (off(a, look.offset), off(b, look.offset));
    // on past its ends as its style says, and under a figure that was moved off it
    let content = style.figure(length);
    // nothing of one far beside the frame: on a sheet zoomed in that is most of them
    let round = look.size * (content.chars().count() as f32 * 1.2 + 3.0) + look.shift.abs() + look.paper * (style.extension + style.tick_size + style.overshoot.abs() + style.gap.abs() + style.label_gap.abs()) as f32;
    if !crate::typeface::near_frame(frame, &[a, b, witnesses[0], witnesses[1], a2, b2], round) {
        return;
    }
    let half = figure_half(&content, &look);
    let over = style.overshoot as f32 * look.paper;
    let middle = run / 2.0 + look.shift;
    let (low, high) = if look.shift == 0.0 { (-over, run + over) } else { ((-over).min(middle - half), (run + over).max(middle + half)) };
    let lines = Path::new(|path| {
        for (q, mark) in witnesses.into_iter().zip([a2,b2]).skip(usize::from(!first_witness)) {
            if !style.witness_lines {
                path.move_to(off(mark, -extension));
                path.line_to(off(mark, extension));
                continue;
            }
            let distance = (mark.x - q.x) * nx + (mark.y - q.y) * ny;
            let side = if distance < 0.0 { -1.0 } else { 1.0 };
            path.move_to(off(q, gap.min(distance.abs()) * side));
            path.line_to(off(mark, extension * side));
        }
        path.move_to(Point::new(a2.x + ux * low, a2.y + uy * low));
        path.line_to(Point::new(a2.x + ux * high, a2.y + uy * high));
        if style.tick == Tick::Slash {
            let (sx, sy) = ((ux + nx) * tick, (uy + ny) * tick);
            for q in [a2, b2].into_iter().skip(usize::from(!first_witness)) {
                path.move_to(Point::new(q.x - sx, q.y - sy));
                path.line_to(Point::new(q.x + sx, q.y + sy));
            }
        }
    });
    let weight = crate::drawing2d::Pen::Dimension.weight_mm() as f32 * look.paper / 1000.0;
    frame.stroke(&lines, Stroke::default().with_color(color).with_width(crate::pen::thin(weight)));
    match style.tick {
        Tick::Arrow => {
            // the point on the end of the line, the head lying on the line
            for (q, inward) in [(a2, 1.0), (b2, -1.0)].into_iter().skip(usize::from(!first_witness)) {
                let back = Point::new(q.x + ux * tick * inward, q.y + uy * tick * inward);
                let head = Path::new(|path| {
                    path.move_to(q);
                    path.line_to(off(back, tick * 0.27));
                    path.line_to(off(back, -tick * 0.27));
                    path.close();
                });
                frame.fill(&head, color);
            }
        }
        Tick::Dot => {
            for q in [a2, b2].into_iter().skip(usize::from(!first_witness)) {
                frame.fill(&Path::circle(q, tick / 2.0), color);
            }
        }
        Tick::Ring => {
            for q in [a2, b2].into_iter().skip(usize::from(!first_witness)) {
                frame.stroke(&Path::circle(q, tick / 2.0), Stroke::default().with_color(color).with_width(weight));
            }
        }
        Tick::Slash | Tick::None => {}
    }
    // the length beside the line, clear of it whichever way the line runs
    if let Some(figure) = Figure::of(a, b, length, &look) {
        if look.kept && figure.angle != 0.0 {
            return;
        }
        if let Some(paper) = look.behind.filter(|_| style.opaque) {
            crate::pen::Pen::area(frame, &[figure.room(look.size)], paper);
        }
        draw_note_in(frame, figure.at, &figure.content, look.size, color, Align::Center, figure.angle, &figure.face);
        return;
    }
    let (w, h) = (content.chars().count() as f32 * look.size * 0.6, look.size);
    let clear = nx.abs() * w / 2.0 + ny.abs() * h / 2.0 + look.paper * 0.0015;
    crate::typeface::fill_text_near(frame, canvas::Text {
        content,
        position: off(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), look.offset + clear),
        align_x: alignment::Horizontal::Center.into(),
        align_y: alignment::Vertical::Center,
        size: crate::kept_canvas::text_size(look.size),
        color,
        font: style.label_family().as_deref().map_or(openaec_ui::fonts::MEDIUM, |name| crate::typeface::Face::of(name).font()),
        ..canvas::Text::default()
    });
}

/// The regions and the masks drawn on a view at 1 : `scale`: a region in a shade of the ink or in
/// its hatch, a mask in the colour `behind`.
pub(crate) fn draw_shape_fills(pen: &mut dyn crate::pen::Pen, lines: &[[[f64; 2]; 2]], shapes: &[crate::document::Shape], scale: f64, ink: Color, behind: Color, to: &dyn Fn([f64; 2]) -> Option<Point>) {
    for shape in shapes.iter().filter(|s| s.kind.fills()) {
        let Some(lines) = lines.get(shape.run()) else { continue };
        let on: Vec<Point> = lines.iter().filter_map(|line| to(line[0])).collect();
        if on.len() < 3 || on.len() != lines.len() {
            continue;
        }
        if let crate::document::ShapeKind::Hatched(hatch) = shape.kind {
            let outline: Vec<[f64; 2]> = lines.iter().map(|l| l[0]).collect();
            let hatched = crate::drawing::region_hatch::lines(&outline, hatch, scale);
            pen.lines(&mut hatched.iter().filter_map(|[a, b]| Some((to(*a)?, to(*b)?))), crate::pen::Line::plain(Color { a: 0.7, ..ink }, 0.7));
            continue;
        }
        pen.area(&[on], if shape.kind == crate::document::ShapeKind::Mask { behind } else { Color { a: 0.32, ..ink } });
    }
}

/// What the signs of a view draw, in their order: nothing of the view shows within a mask of
/// theirs but the `paper`. Black is the ink of the drawing.
pub(crate) fn draw_art(frame: &mut Frame, ops: &[crate::signs::Op], ink: Color, paper: Color, to: &dyn Fn([f64; 2]) -> Option<Point>, px_per_mm: f32) {
    use crate::signs::Op;
    let shade = |c: [u8; 3]| if c == [0; 3] { ink } else { Color::from_rgb8(c[0], c[1], c[2]) };
    let area = |points: &[[f64; 2]]| -> Option<Path> {
        let on = points.iter().map(|q| to(*q)).collect::<Option<Vec<_>>>()?;
        Some(Path::new(|path| {
            for (k, q) in on.iter().enumerate() {
                if k == 0 { path.move_to(*q) } else { path.line_to(*q) }
            }
            path.close();
        }))
    };
    // lines of one pen that follow each other are one path
    let pen = |op: &Op| if let Op::Line(_, _, width, color) = op { Some((*width, *color)) } else { None };
    let mut rest = ops;
    while let Some(first) = rest.first() {
        if let Some((width, color)) = pen(first) {
            let run = rest.iter().take_while(|op| pen(op) == Some((width, color))).count();
            let lines = Path::new(|path| {
                for op in &rest[..run] {
                    let Op::Line(a, b, ..) = op else { continue };
                    if let (Some(a), Some(b)) = (to(*a), to(*b)) {
                        if !crate::typeface::near_frame(frame, &[a, b], width as f32 * px_per_mm) { continue; }
                        path.move_to(a);
                        path.line_to(b);
                    }
                }
            });
            frame.stroke(&lines, Stroke::default().with_color(shade(color)).with_width((width as f32 * px_per_mm).max(0.25)));
            rest = &rest[run..];
            continue;
        }
        match first {
            Op::Mask(points) => {
                if let Some(path) = area(points) { frame.fill(&path, paper); }
            }
            Op::Area(points, color) => {
                if let Some(path) = area(points) { frame.fill(&path, shade(*color)); }
            }
            Op::Text(t) => {
                // its height on screen by that of a point as far over it
                let over = [t.at[0], t.at[1] + t.height];
                if let (Some(at), Some(over)) = (to(t.at), to(over)) {
                    let mut face = t.family.as_deref().map_or_else(crate::typeface::Face::default, crate::typeface::Face::of);
                    (face.bold, face.italic) = (t.bold, t.italic);
                    let align = match t.align {
                        crate::drawing2d::Align::Left => Align::Left,
                        crate::drawing2d::Align::Center => Align::Center,
                        crate::drawing2d::Align::Right => Align::Right,
                    };
                    draw_note_in(frame, at, &t.text, at.distance(over), t.color.map_or(ink, shade), align, t.angle as f32, &face);
                }
            }
            Op::Line(..) => {}
        }
        rest = &rest[1..];
    }
}

/// A circle or an arc of what is drawn as it lies on screen; none when its crop cuts it.
struct Curve {
    center: Point,
    radius: f32,
    /// Where an arc starts and how far it goes round (radians, the screen's y down); none for a
    /// whole circle.
    arc: Option<(f32, f32)>,
}

fn curve_of(s: &crate::document::Shape, lines: &[[[f64;2];2]], crop: Option<([f64;2],[f64;2])>,
    to: &dyn Fn([f64;2])->Option<Point>) -> Option<Curve> {
    use crate::document::{Circular, ShapeKind};
    if !matches!(s.kind, ShapeKind::Circle|ShapeKind::Arc) { return None; }
    let edges = lines.get(s.run())?;
    if let Some((lo,hi)) = crop {
        if edges.iter().flatten().any(|q| (0..2).any(|i| q[i]<lo[i] || q[i]>hi[i])) { return None; }
    }
    let curve = Circular::from_edges(edges)?;
    let center = to(curve.center)?;
    let first = to(curve.point(0.))?;
    let arc = (s.kind == ShapeKind::Arc).then(|| ((first.y-center.y).atan2(first.x-center.x), -curve.sweep as f32));
    Some(Curve { center, radius: first.distance(center), arc })
}

pub(super) fn curve_path(s: &crate::document::Shape, lines: &[[[f64;2];2]], crop: Option<([f64;2],[f64;2])>,
    to: &dyn Fn([f64;2])->Option<Point>) -> Option<Path> {
    let Curve { center, radius, arc } = curve_of(s, lines, crop, to)?;
    let Some((start, sweep)) = arc else { return Some(Path::circle(center,radius)) };
    Some(Path::new(|b| b.arc(canvas::path::Arc {
        center, radius, start_angle: iced::Radians(start), end_angle: iced::Radians(start+sweep)
    })))
}

/// The lines drawn on a view, each in its pen; a circle and an arc as round as the screen shows.
pub(crate) fn draw_detail_lines(pen: &mut dyn crate::pen::Pen, lines: &[[[f64; 2]; 2]], shapes: &[crate::document::Shape], pens: &[(std::ops::Range<usize>, [u8; 3], f64)], crop: Option<([f64; 2], [f64; 2])>, ink: Color, to: &dyn Fn([f64; 2]) -> Option<Point>, px_per_mm: f32) {
    let mut draw = |range: std::ops::Range<usize>, color, width| {
        if range.is_empty() { return; }
        use crate::pen::Line;
        let mut curves = shapes.iter().skip_while(|s| s.first < range.start).peekable();
        let mut straight = Vec::new();
        let mut k = range.start;
        while k < range.end.min(lines.len()) {
            if let Some(s) = curves.next_if(|s| s.first == k) {
                if let Some(Curve { center, radius, arc }) = curve_of(s, lines, crop, to).filter(|_| s.run().end <= range.end) {
                    match arc {
                        None => pen.rings(&mut std::iter::once(center), radius, color, width),
                        // in pieces that stand off it less than an eighth of a pixel
                        Some((start, sweep)) => {
                            let steps = (sweep.abs() * radius.max(1.0).sqrt()).ceil().clamp(4.0, 720.0) as usize;
                            let at = |k: usize| {
                                let (sin, cos) = (start + sweep * k as f32 / steps as f32).sin_cos();
                                Point::new(center.x + radius * cos, center.y + radius * sin)
                            };
                            pen.lines(&mut (0..steps).map(|k| (at(k), at(k + 1))), Line::round(color, width));
                        }
                    }
                    k = s.run().end;
                    continue;
                }
            }
            let [a, b] = lines[k];
            k += 1;
            let Some((a, b)) = crate::drawing2d::crop_segment(a, b, crop) else { continue };
            if let (Some(a), Some(b)) = (to(a), to(b)) {
                straight.push((a, b));
            }
        }
        pen.lines(&mut straight.into_iter(), Line::plain(color, width));
    };
    let base = crate::pen::thin(crate::drawing2d::Pen::Detail.weight_mm() as f32 * px_per_mm);
    let mut start = 0;
    for (range, [r, g, b], width) in pens {
        draw(start..range.start, ink, base);
        // (black is the ink of the paper, which is light on a dark one)
        let color = if [*r, *g, *b] == [0; 3] { ink } else { Color::from_rgb8(*r, *g, *b) };
        draw(range.clone(), color, crate::pen::thin(*width as f32 * px_per_mm));
        start = range.end;
    }
    draw(start..lines.len(), ink, base);
}

/// A grid line or a level of a view on its drawing, from `a` to `b` on screen, as `grid` draws
/// it (its width, its dashes, its colour where it has one, else `ink`); a grid line with its
/// name in a bubble past both ends, a level with its name past its end.
#[allow(clippy::too_many_arguments)]
/// What a datum line says: a grid line its name; a level its name and its height as the
/// document shows heights (peil, NAP or both), `Begane grond  +0.000 = NAP +1.500`.
pub(crate) fn datum_label(name: &str, level: Option<f64>, heights: (Option<f64>, bim_core::LevelBasis)) -> String {
    match level {
        Some(z) => format!("{name}  {}", bim_core::nap::level_label(z, heights.0, heights.1)),
        None => name.to_string(),
    }
}

/// A pen of `mm` on paper as wide on screen at `px_per_mm`, never under a pixel: zoomed out, a
/// line as thin as on paper would fade away.
pub(crate) fn pen_px(mm: f64, px_per_mm: f32) -> f32 {
    crate::pen::thin((mm as f32 * px_per_mm).max(1.0))
}

/// A metre of paper on screen at most, under a camera in perspective: 3.5 pixels a millimetre, so
/// a grid line's bubble is 28 pixels across.
pub(super) const LARGEST_IN_PERSPECTIVE: f32 = 3500.0;

/// The strokes of a line `length` long in `dashes` (a dash, a gap, and so on), each from where to
/// where: the last one ends at `length` itself, however the lengths before it are rounded. With no
/// dashes, or more of them than can be told apart, the line whole.
pub(super) fn dash_runs(length: f32, dashes: &[f32]) -> Vec<(f32, f32)> {
    let period: f32 = dashes.iter().sum();
    if dashes.len() < 2 || !(period > 0.0) || length / period > 2000.0 {
        return vec![(0.0, length)];
    }
    let mut runs = Vec::new();
    for turn in 0..=(length / period).ceil() as usize {
        // (counted from the start of its turn, so nothing adds up along the line)
        let mut from = turn as f32 * period;
        for pair in dashes.chunks(2) {
            if from < length - 0.01 {
                runs.push((from, (from + pair[0]).min(length)));
            }
            from += pair.iter().sum::<f32>();
        }
    }
    // the line reaches what stands at its end
    if let Some(last) = runs.last_mut() {
        last.1 = length;
    }
    runs
}

/// The stretch of `line` between `from` and `to` along it, with the corners it passes.
pub(super) fn stretch(line: &[Point], from: f32, to: f32) -> Vec<Point> {
    let (mut points, mut walked) = (Vec::new(), 0.0);
    for w in line.windows(2) {
        let (a, b, long) = (w[0], w[1], w[0].distance(w[1]));
        let at = |d: f32| Point::new(a.x + (b.x - a.x) * d / long, a.y + (b.y - a.y) * d / long);
        if long > 0.0 && walked <= to && walked + long >= from {
            if points.is_empty() {
                points.push(at((from - walked).clamp(0.0, long)));
            }
            points.push(at((to - walked).clamp(0.0, long)));
        }
        walked += long;
    }
    points
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_datum(frame: &mut Frame, line: &[Point], name: &str, level: bool, bare: [bool; 2], px_per_mm: f32, grid: &bim_library::drawing::Drawn, ink: Color, paper: Color, mark: GridMark) {
    let length: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    if length < 1.0 || !px_per_mm.is_finite() || px_per_mm <= 0.0 {
        return;
    }
    draw_datum_lines(frame, line, name, level, bare, px_per_mm, grid, ink, paper, mark);
    draw_datum_name(frame, line, name, level, bare, px_per_mm, grid, ink, paper, mark);
}

/// The colour a grid line or level is drawn in, and how wide (pixels).
pub(super) fn datum_ink(px_per_mm: f32, grid: &bim_library::drawing::Drawn, ink: Color, mark: GridMark) -> (Color, f32) {
    let weight = pen_px(grid.width, px_per_mm);
    // picked ones are drawn heavier, as in the 3D view
    if mark.picked {
        (crate::annotations::PICKED, weight * 1.8)
    } else if mark.locked {
        (crate::annotations::LOCKED, weight * 1.3)
    } else {
        (grid.colour.map_or(ink, |c| Color::from_rgb8(c[0], c[1], c[2])), weight)
    }
}

/// Where the bubbles of a grid line stand that has them, and how large they are.
pub(super) fn datum_bubbles(line: &[Point], name: &str, bare: [bool; 2], px_per_mm: f32) -> (Vec<Point>, f32) {
    let font = crate::kept_canvas::text_size(2.5 * px_per_mm / 0.72);
    let radius = crate::annotations::grid_label_radius(4.0 * px_per_mm, font.0, name);
    let centres = bubble_places(line, radius).into_iter().flatten().zip(bare).filter(|(_, bare)| !bare).map(|(centre, _)| centre).collect();
    (centres, radius)
}

/// The line of a grid line or level ([`draw_datum`]) and its bubbles, without its name.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_datum_lines(pen: &mut dyn crate::pen::Pen, line: &[Point], name: &str, level: bool, bare: [bool; 2], px_per_mm: f32, grid: &bim_library::drawing::Drawn, ink: Color, paper: Color, mark: GridMark) {
    let length: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    if length < 1.0 || !px_per_mm.is_finite() || px_per_mm <= 0.0 {
        return;
    }
    // its dashes fitted, so it reaches its bubbles
    let dash: Vec<f32> = crate::drawing2d::fitted_dashes(grid, f64::from(length / px_per_mm)).dashes.iter().map(|mm| *mm as f32 * px_per_mm).collect();
    let (ink, weight) = datum_ink(px_per_mm, grid, ink, mark);
    let stroke = crate::pen::Line { width: weight, color: ink, round: false, dashes: &[] };
    // stroke by stroke: a pattern walked along the line leaves its last dash out at one zoom and
    // not at the next, and the line then stops short of its bubble
    let runs = dash_runs(length, &dash);
    let mut strokes = runs.into_iter().flat_map(|(from, to)| {
        let points = stretch(line, from, to);
        (1..points.len()).map(move |k| (points[k - 1], points[k])).collect::<Vec<_>>()
    });
    pen.lines(&mut strokes, stroke);
    if !level {
        let (centres, radius) = datum_bubbles(line, name, bare, px_per_mm);
        pen.dots(&mut centres.iter().copied(), radius, paper);
        pen.rings(&mut centres.into_iter(), radius, ink, weight);
    }
}

/// The name of a grid line or level ([`draw_datum`]), and the padlock of a locked one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_datum_name(frame: &mut Frame, line: &[Point], name: &str, level: bool, bare: [bool; 2], px_per_mm: f32, grid: &bim_library::drawing::Drawn, ink: Color, paper: Color, mark: GridMark) {
    if line.len() < 2 || !px_per_mm.is_finite() || px_per_mm <= 0.0 {
        return;
    }
    let (a, b) = (line[0], line[line.len() - 1]);
    let (ink, _) = datum_ink(px_per_mm, grid, ink, mark);
    let label = |frame: &mut Frame, position: Point, align: alignment::Horizontal| {
        crate::typeface::fill_text_near(frame, canvas::Text {
            content: name.to_string(),
            position,
            align_x: align.into(),
            align_y: alignment::Vertical::Center,
            size: crate::kept_canvas::text_size(2.5 * px_per_mm / 0.72),
            color: ink,
            font: openaec_ui::fonts::MEDIUM,
            ..canvas::Text::default()
        });
    };
    if level {
        // the level's name past the end on the right
        let end = if a.x >= b.x { a } else { b };
        label(frame, Point::new(end.x + 1.5 * px_per_mm, end.y), alignment::Horizontal::Left);
        return;
    }
    let (centres, bubble) = datum_bubbles(line, name, bare, px_per_mm);
    for centre in centres {
        label(frame, centre, alignment::Horizontal::Center);
        if mark.locked {
            // a padlock at the bubble's outer shoulder, as small as the bubble is
            crate::annotations::draw_padlock(frame, Point::new(centre.x + bubble * 0.55, centre.y - bubble * 1.15), ink, paper, (bubble / 10.0).max(0.8));
        }
    }
}

/// Where the bubbles of radius `radius` of a grid line drawn through `line` stand: just past its
/// first and its last point, the way the line comes there. `None` for a line of no length.
pub(crate) fn bubble_places(line: &[Point], radius: f32) -> Option<[Point; 2]> {
    let past = |end: Point, from: Point| {
        let run = end.distance(from);
        (run > 0.0).then(|| Point::new(end.x + (end.x - from.x) / run * radius, end.y + (end.y - from.y) / run * radius))
    };
    let last = line.len().checked_sub(1)?;
    let before = |end: usize, mut order: Box<dyn Iterator<Item = usize>>| order.find(|k| line[*k].distance(line[end]) > 0.01).map(|k| line[k]);
    Some([past(line[0], before(0, Box::new(1..=last))?)?, past(line[last], before(last, Box::new((0..last).rev()))?)?])
}

/// What a grid line shows besides its drawing: that it is picked (light blue, heavier) or locked
/// (amber, with a padlock at the bubbles). A sheet shows neither: it is the drawing as it goes out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct GridMark {
    pub picked: bool,
    pub locked: bool,
}

/// The triangle of a level mark, its point down on `at`, as high as its text (`size`), with a short
/// line at that height; returns where its text stands, beside it.
pub(crate) fn draw_level_mark(frame: &mut Frame, at: Point, size: f32, color: Color) -> Point {
    let h = size * 0.9;
    let mark = Path::new(|b| {
        b.move_to(at);
        b.line_to(Point::new(at.x - h * 0.5, at.y - h));
        b.line_to(Point::new(at.x + h * 0.5, at.y - h));
        b.close();
    });
    let stroke = Stroke::default().with_color(color).with_width(1.0);
    frame.stroke(&mark, stroke);
    frame.stroke(&Path::line(Point::new(at.x - h, at.y), Point::new(at.x + h * 3.5, at.y)), stroke);
    Point::new(at.x + h * 0.8, at.y - 1.0)
}

/// A text standing on a screen point: its lower left, the middle of its foot or its lower right,
/// turned about it by `angle` (radians, counter-clockwise).
pub(crate) fn draw_note(frame: &mut Frame, at: Point, wording: &str, size: f32, color: Color, align: Align, angle: f32) {
    draw_note_in(frame, at, wording, size, color, align, angle, &crate::typeface::Face::default());
}

/// Coordinates in the local baseline frame, shared by a view and its sheet.
pub(super) fn text_rect(note: &Note, size: f32) -> Rectangle {
    let width = note.paper_face().measure(&note.text, size);
    let x = match note.align { Align::Left => 0., Align::Center => -width / 2., Align::Right => -width };
    let lines = note.text.lines().count().max(1) as f32;
    Rectangle::new(Point::new(x, -size * 0.88), Size::new(width, size * (1.12 + (lines-1.) * 1.3)))
}

pub(crate) fn note_contains(note: &Note, at: Point, size: f32, p: Point, tolerance: f32) -> bool {
    let (s,c) = (note.angle as f32).sin_cos();
    let (x,y) = (p.x-at.x, p.y-at.y);
    let q = Point::new(c*x-s*y, s*x+c*y);
    // Avoid laying out every paragraph on every pointer movement.
    if q.y < -size-tolerance || q.y > size * (note.text.lines().count() as f32 * 1.3) + tolerance { return false; }
    text_rect(note, size).expand(tolerance).contains(q)
}

pub(crate) fn note_bounds(note: &Note, at: Point, size: f32) -> Rectangle {
    let r = text_rect(note, size);
    let (s,c) = (note.angle as f32).sin_cos();
    let (x,y) = (r.x+r.width/2., r.y+r.height/2.);
    let w = c.abs()*r.width + s.abs()*r.height;
    let h = s.abs()*r.width + c.abs()*r.height;
    Rectangle::new(Point::new(at.x+c*x+s*y-w/2., at.y-s*x+c*y-h/2.), Size::new(w,h))
}

/// Leaves out what is drawn behind the lines of a text that stands at `at`, in the colour of the
/// paper.
pub(crate) fn clear_behind(pen: &mut dyn crate::pen::Pen, at: Point, note: &Note, size: f32, paper: Color) {
    // too small to read: nothing to make room for
    if note.level || size < 3.0 {
        return;
    }
    for corners in note.rooms(f64::from(size)) {
        pen.area(&[corners.map(|[x, y]| Point::new(at.x + x as f32, at.y - y as f32)).to_vec()], paper);
    }
}

/// A text as [`draw_note`] draws it, set in the typeface its file names.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_paper_note(frame: &mut Frame, at: Point, note: &crate::document::Note, size: f32, color: Color, angle: f32) {
    if !crate::typeface::may_show(frame, at, &note.text, size) {
        return;
    }
    let face = note.paper_face();
    let descent = face.baseline_to_bottom(&note.text, size);
    let (sin, cos) = angle.sin_cos();
    let bottom = Point::new(at.x + sin * descent, at.y + cos * descent);
    draw_note_in(frame, bottom, &note.text, size, color, note.align, angle, &face);
}

/// Smaller than this (pixels) a text is no text on screen but a grey stroke, and is drawn as one.
pub(super) const LEGIBLE: f32 = 2.0;

/// Whether a text is drawn letter by letter as shapes: one that is turned. The screen's own
/// letters stand upright, so each letter of it is worked out from its outline; a drawing of a
/// curved building has hundreds of such texts, and they are kept in a layer of their own
/// ([`super::super::paper::PaperLetters`]).
pub(crate) fn is_turned(note: &Note) -> bool {
    note.angle != 0.0 && !note.level && note.face.plain(&note.text)
}

/// Draws a turned text ([`is_turned`]) as [`draw_paper_note`] does, with the pen of a kept layer
/// of `layer` large: nothing when it lies beyond what that layer keeps.
pub(crate) fn draw_turned_note(pen: &mut dyn crate::pen::Pen, layer: Size, at: Point, note: &Note, size: f32, color: Color) {
    if !crate::typeface::in_reach(layer, at, &note.text, size) {
        return;
    }
    if size < LEGIBLE {
        let faint = Color { a: color.a * 0.35, ..color };
        for corners in note.rooms(f64::from(size)) {
            pen.area(&[corners.map(|[x, y]| Point::new(at.x + x as f32, at.y - y as f32)).to_vec()], faint);
        }
        return;
    }
    let face = note.paper_face();
    let angle = note.angle as f32;
    let foot = face.baseline_to_bottom(&note.text, size);
    draw_turned(pen, Point::new(at.x + angle.sin() * foot, at.y + angle.cos() * foot), &note.text, size, color, note.align, angle, &face);
}

/// Draws a text letter by letter as shapes, turned by `angle` about `at`: the left, the middle or
/// the right of its lowest edge.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_turned(pen: &mut dyn crate::pen::Pen, at: Point, wording: &str, size: f32, color: Color, align: Align, angle: f32, face: &crate::typeface::Face) {
    let (sin, cos) = angle.sin_cos();
    // the screen's y runs down
    let turned = lyon_tessellation::math::Transform::new(cos, -sin, sin, cos, at.x, at.y);
    let text = canvas::Text {
        content: wording.to_string(),
        position: Point::ORIGIN,
        align_x: match align {
            Align::Left => alignment::Horizontal::Left,
            Align::Center => alignment::Horizontal::Center,
            Align::Right => alignment::Horizontal::Right,
        }.into(),
        align_y: alignment::Vertical::Bottom,
        size: crate::kept_canvas::text_size(size),
        color: face.color.map_or(color, |c| Color { a: color.a, ..Color::from_rgb8(c[0], c[1], c[2]) }),
        font: face.font(),
        ..canvas::Text::default()
    };
    text.draw_with(|letter, color| pen.shape(&letter.transform(&turned), color));
}

pub(crate) fn draw_note_in(frame: &mut Frame, at: Point, wording: &str, size: f32, color: Color, align: Align, angle: f32, face: &crate::typeface::Face) {
    if !crate::typeface::may_show(frame, at, wording, size) {
        return;
    }
    let align_x = match align {
        Align::Left => alignment::Horizontal::Left,
        Align::Center => alignment::Horizontal::Center,
        Align::Right => alignment::Horizontal::Right,
    };
    let text = |position: Point| canvas::Text {
        content: wording.to_string(),
        position,
        align_x: align_x.into(),
        align_y: alignment::Vertical::Bottom,
        size: crate::kept_canvas::text_size(size),
        color,
        ..canvas::Text::default()
    };
    if angle == 0.0 {
        face.fill(frame, text(at));
        return;
    }
    frame.with_save(|frame| {
        frame.translate(iced::Vector::new(at.x, at.y));
        // the screen's y runs down
        frame.rotate(-angle);
        face.fill(frame, text(Point::ORIGIN));
    });
}
