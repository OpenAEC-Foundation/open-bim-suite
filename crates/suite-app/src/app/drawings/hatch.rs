//! The cut faces of a drawing on a canvas: each face in its fill, then its hatch lines, cut back
//! to the view's crop; and, dashed, what a structural plan sees through the floor. Shared by a view on screen and by the views placed on a sheet.

use crate::drawing::Cut;
use crate::pen::{Line, Pen};
use iced::{Color, Point};

/// Hatch lines stand at least this far apart (logical pixels): rows are left out below it.
const LEAST: f32 = 3.0;
/// The dashes of what lies under a floor, and the gaps between them (logical pixels).
const DASH: f32 = 5.0;
const GAP: f32 = 3.0;
/// The pens on paper (millimetres) of a hatch, of what lies beyond the cut and of a faint cut line.
const HATCH_MM: f32 = 0.13;
const BEYOND_MM: f32 = 0.18;
const FAINT_CUT_MM: f32 = 0.35;

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

/// A colour in halftone: half way to white.
fn halftone(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| ((u16::from(v) + 255) / 2) as u8)
}

/// The lines of what a view draws faint (existing work, in halftone): mid grey.
const FAINT: [u8; 3] = [150, 150, 150];

/// Draws the bars `cut` cuts across, each a true circle as thick as the bar, in a line `width`
/// pixels wide that stays within it, and no wider than leaves it open.
pub(in crate::app) fn draw_rounds(pen: &mut dyn Pen, cut: &Cut, crop: Option<([f64; 2], [f64; 2])>, to: &dyn Fn([f64; 2]) -> Option<Point>, per_metre: f32, width: f32, color: Color) {
    // the few thicknesses of bar there are: one path for each, drawn at once
    let mut sizes: Vec<f32> = cut.rounds.iter().map(|r| r.radius).collect();
    sizes.sort_by(f32::total_cmp);
    sizes.dedup();
    for size in sizes {
        let radius = size * per_metre;
        let mut round = cut.rounds.iter().filter(|r| r.radius == size && r.within(crop)).filter_map(|r| to(r.at.map(f64::from)));
        if radius < 1.5 || cut.dots {
            // too small to be open: a dot
            pen.dots(&mut round, radius.max(0.6), color);
            continue;
        }
        let width = width.min(radius / 2.0);
        pen.rings(&mut round, radius - width / 2.0, color, width);
    }
}

/// Draws the cut faces of `cut` within `crop`: `to` gives a drawing point on the canvas (`None`
/// when it cannot be shown), `per_metre` how many pixels a metre of the drawing is, `outline`
/// (`px_per_mm` how many a millimetre of paper is, for lines as wide as on paper; 0: thin lines),
/// the colour of the faces' outlines where the drawing's own lines do not draw them.
pub(in crate::app) fn draw_fills(pen: &mut dyn Pen, cut: &Cut, crop: Option<([f64; 2], [f64; 2])>, to: &dyn Fn([f64; 2]) -> Option<Point>, per_metre: f32, px_per_mm: f32, outline: Option<Color>) {
    let on = |s: &[[f32; 2]; 2]| laid(s, crop, to);
    for fill in &cut.fills {
        let Some((behind, line)) = fill.look else { continue };
        // a face drawn faint: its colours half way to the paper's white
        let (behind, line) = if fill.faint { (halftone(behind), halftone(line)) } else { (behind, line) };
        let face: Vec<Vec<Point>> = fill.cropped(crop).iter().filter_map(|outline| outline.iter().map(|q| to(*q)).collect()).collect();
        pen.area(&face, rgb(behind));
        // what of its hatch is filled: the shapes of one colour at once
        let mut spots: Vec<([u8; 3], Vec<Vec<Point>>)> = Vec::new();
        for (color, shape) in fill.spots_within(crop) {
            let shape = shape.iter().filter_map(|outline| outline.iter().map(|q| to(*q)).collect::<Option<Vec<_>>>());
            match spots.iter_mut().find(|s| s.0 == color) {
                Some(of) => of.1.extend(shape),
                None => spots.push((color, shape.collect())),
            }
        }
        for (color, shapes) in spots {
            pen.area(&shapes, rgb(if fill.faint { halftone(color) } else { color }));
        }
        if !fill.rows.is_empty() {
            pen.lines(&mut fill.lines(fill.spacing() * per_metre, LEAST).filter_map(on), Line::plain(rgb(line), 0.6f32.max(HATCH_MM * px_per_mm)));
        }
    }
    // the outlines of the faces: the lines of the cut, without those between faces of one piece
    if let Some(color) = outline {
        pen.lines(&mut cut.segments.iter().filter_map(on), Line::plain(color, 1.2));
        // those the view's filters give a pen of their own
        for inked in cut.inked.iter().filter(|i| i.cut) {
            pen.lines(&mut inked.lines.iter().filter_map(on), Line::plain(inked.ink.color.map_or(color, rgb), inked.ink.wide(1.2, true)));
        }
    }
    draw_set_apart(pen, cut, crop, to, px_per_mm, outline);
}

/// A line of the drawing on the canvas, cut back to the crop.
fn laid([a, b]: &[[f32; 2]; 2], crop: Option<([f64; 2], [f64; 2])>, to: &dyn Fn([f64; 2]) -> Option<Point>) -> Option<(Point, Point)> {
    let (a, b) = (a.map(f64::from), b.map(f64::from));
    let (a, b) = match crop {
        Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi)?,
        None => (a, b),
    };
    Some((to(a)?, to(b)?))
}

/// Draws the lines `cut` keeps apart from its others: what the view draws faint, and dashed what a
/// structural plan sees through the floor. They are lines of the drawing as any other, so a view
/// that hatches nothing (an elevation) draws them with this alone; [`draw_fills`] does it too.
pub(in crate::app) fn draw_set_apart(pen: &mut dyn Pen, cut: &Cut, crop: Option<([f64; 2], [f64; 2])>, to: &dyn Fn([f64; 2]) -> Option<Point>, px_per_mm: f32, outline: Option<Color>) {
    let wide = |least: f32, mm: f32| least.max(mm * px_per_mm);
    let on = |s: &[[f32; 2]; 2]| laid(s, crop, to);
    // what the view draws faint: its edges beyond the cut thin, its cut lines bolder
    for (lines, width) in [(&cut.faint_below, wide(0.5, BEYOND_MM)), (&cut.faint_segments, wide(1.0, FAINT_CUT_MM))] {
        if !lines.is_empty() {
            pen.lines(&mut lines.iter().filter_map(on), Line::plain(rgb(FAINT), width));
        }
    }
    // what a structural plan sees through the floor: dashed, in halftone for what it draws faint
    for (segments, color) in [(&cut.hidden, outline.unwrap_or(Color::from_rgb8(40, 40, 40))), (&cut.faint_hidden, rgb(FAINT))] {
        if segments.is_empty() {
            continue;
        }
        // its dashes grow with its pen; run by run, so they run on round a curve of many short pieces
        let width = wide(0.8, BEYOND_MM);
        let dashes = [DASH * width / 0.8, GAP * width / 0.8];
        for run in crate::drawing::chained(segments) {
            pen.lines(&mut run.windows(2).filter_map(|w| on(&[w[0], w[1]])), Line { dashes: &dashes, ..Line::plain(color, width) });
        }
    }
}
