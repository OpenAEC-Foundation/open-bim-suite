//! The cut faces of a drawing on a canvas: each face in its fill, then its hatch lines, cut back
//! to the view's crop; and, dashed, what a structural plan sees through the floor. Shared by a view on screen and by the views placed on a sheet.

use crate::drawing::Cut;
use iced::widget::canvas::{fill::Rule, Fill, Frame, LineCap, LineJoin, Path, Stroke};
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

/// A path through these lines: one that begins where the last one ended runs on from it, so a
/// curve of many short lines is one line, with no gaps in its bends.
pub(in crate::app) fn run_on(lines: impl Iterator<Item = (Point, Point)>) -> Path {
    Path::new(|path| {
        let mut end = None;
        for (a, b) in lines {
            if end.is_none_or(|e: Point| e.distance(a) > 0.01) {
                path.move_to(a);
            }
            path.line_to(b);
            end = Some(b);
        }
    })
}

/// A stroke wide enough to see its ends is round at its ends and in its bends, so lines that
/// meet leave no notch between them.
pub(in crate::app) fn rounded(stroke: Stroke<'_>) -> Stroke<'_> {
    if stroke.width > 1.5 { stroke.with_line_cap(LineCap::Round).with_line_join(LineJoin::Round) } else { stroke }
}

/// Draws the bars `cut` cuts across, each a true circle as thick as the bar, in a line `width`
/// pixels wide that stays within it, and no wider than leaves it open.
pub(in crate::app) fn draw_rounds(frame: &mut Frame, cut: &Cut, crop: Option<([f64; 2], [f64; 2])>, to: &dyn Fn([f64; 2]) -> Option<Point>, per_metre: f32, width: f32, color: Color) {
    // the few thicknesses of bar there are: one path for each, drawn at once
    let mut sizes: Vec<f32> = cut.rounds.iter().map(|r| r.radius).collect();
    sizes.sort_by(f32::total_cmp);
    sizes.dedup();
    for size in sizes {
        let radius = size * per_metre;
        let round = cut.rounds.iter().filter(|r| r.radius == size && r.within(crop)).filter_map(|r| to(r.at.map(f64::from)));
        if radius < 1.5 {
            // too small to be open: a dot
            let dots = Path::new(|path| round.for_each(|at| path.circle(at, radius.max(0.6))));
            frame.fill(&dots, color);
            continue;
        }
        let width = width.min(radius / 2.0);
        let rings = Path::new(|path| round.for_each(|at| path.circle(at, radius - width / 2.0)));
        frame.stroke(&rings, Stroke::default().with_color(color).with_width(width));
    }
}

/// Draws the cut faces of `cut` within `crop`: `to` gives a drawing point on the canvas (`None`
/// when it cannot be shown), `per_metre` how many pixels a metre of the drawing is, `outline`
/// (`px_per_mm` how many a millimetre of paper is, for lines as wide as on paper; 0: thin lines),
/// the colour of the faces' outlines where the drawing's own lines do not draw them.
pub(in crate::app) fn draw_fills(frame: &mut Frame, cut: &Cut, crop: Option<([f64; 2], [f64; 2])>, to: &dyn Fn([f64; 2]) -> Option<Point>, per_metre: f32, px_per_mm: f32, outline: Option<Color>) {
    let pen = |least: f32, mm: f32| least.max(mm * px_per_mm);
    for fill in &cut.fills {
        let Some((behind, line)) = fill.look else { continue };
        // a face drawn faint: its colours half way to the paper's white
        let (behind, line) = if fill.faint { (halftone(behind), halftone(line)) } else { (behind, line) };
        let face = Path::new(|path| {
            for outline in fill.cropped(crop) {
                let Some(points) = outline.iter().map(|q| to(*q)).collect::<Option<Vec<Point>>>() else { continue };
                let Some((first, rest)) = points.split_first() else { continue };
                path.move_to(*first);
                for p in rest {
                    path.line_to(*p);
                }
                path.close();
            }
        });
        frame.fill(&face, Fill { rule: Rule::EvenOdd, ..Fill::from(rgb(behind)) });
        if fill.rows.is_empty() {
            continue;
        }
        let lines = Path::new(|path| {
            for [a, b] in fill.lines(fill.spacing() * per_metre, LEAST) {
                let (a, b) = (a.map(f64::from), b.map(f64::from));
                let piece = match crop {
                    Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi),
                    None => Some((a, b)),
                };
                if let Some((Some(a), Some(b))) = piece.map(|(a, b)| (to(a), to(b))) {
                    path.move_to(a);
                    path.line_to(b);
                }
            }
        });
        frame.stroke(&lines, Stroke::default().with_color(rgb(line)).with_width(pen(0.6, HATCH_MM)));
    }
    // the outlines of the faces: the lines of the cut, without those between faces of one piece
    if let Some(color) = outline {
        let lines = Path::new(|path| {
            for [a, b] in &cut.segments {
                let (a, b) = (a.map(f64::from), b.map(f64::from));
                let piece = match crop {
                    Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi),
                    None => Some((a, b)),
                };
                if let Some((Some(a), Some(b))) = piece.map(|(a, b)| (to(a), to(b))) {
                    path.move_to(a);
                    path.line_to(b);
                }
            }
        });
        frame.stroke(&lines, Stroke::default().with_color(color).with_width(1.2));
        // those the view's filters give a pen of their own
        for inked in cut.inked.iter().filter(|i| i.cut) {
            let lines = Path::new(|path| {
                for [a, b] in &inked.lines {
                    let (a, b) = (a.map(f64::from), b.map(f64::from));
                    let piece = match crop {
                        Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi),
                        None => Some((a, b)),
                    };
                    if let Some((Some(a), Some(b))) = piece.map(|(a, b)| (to(a), to(b))) {
                        path.move_to(a);
                        path.line_to(b);
                    }
                }
            });
            frame.stroke(&lines, Stroke::default().with_color(inked.ink.color.map_or(color, rgb)).with_width(inked.ink.wide(1.2, true)));
        }
    }
    // what the view draws faint: its edges beyond the cut thin, its cut lines bolder
    for (lines, width) in [(&cut.faint_below, pen(0.5, BEYOND_MM)), (&cut.faint_segments, pen(1.0, FAINT_CUT_MM))] {
        if lines.is_empty() {
            continue;
        }
        let path = Path::new(|path| {
            for [a, b] in lines {
                let (a, b) = (a.map(f64::from), b.map(f64::from));
                let piece = match crop {
                    Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi),
                    None => Some((a, b)),
                };
                if let Some((Some(a), Some(b))) = piece.map(|(a, b)| (to(a), to(b))) {
                    path.move_to(a);
                    path.line_to(b);
                }
            }
        });
        frame.stroke(&path, Stroke::default().with_color(rgb(FAINT)).with_width(width));
    }
    // what a structural plan sees through the floor: dashed, in halftone for what it draws faint
    for (segments, color) in [(&cut.hidden, outline.unwrap_or(Color::from_rgb8(40, 40, 40))), (&cut.faint_hidden, rgb(FAINT))] {
        if segments.is_empty() {
            continue;
        }
        // its dashes grow with its pen
        let width = pen(0.8, BEYOND_MM);
        let (dash, gap) = (DASH * width / 0.8, GAP * width / 0.8);
        let covered = Path::new(|path| {
            // run by run, so the dashes run on round a curve of many short pieces
            for run in crate::drawing::chained(segments) {
                // where along the run the pattern stands: a dash ends at `dash`, a gap at `dash + gap`
                let mut phase = 0.0f32;
                for pair in run.windows(2) {
                    let (a, b) = (pair[0].map(f64::from), pair[1].map(f64::from));
                    let piece = match crop {
                        Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi),
                        None => Some((a, b)),
                    };
                    let Some((Some(a), Some(b))) = piece.map(|(a, b)| (to(a), to(b))) else { continue };
                    // each dash a line of its own: a dashed stroke would join the lines of a path
                    let length = a.distance(b);
                    let at = |d: f32| Point::new(a.x + (b.x - a.x) * d / length, a.y + (b.y - a.y) * d / length);
                    let mut d = 0.0;
                    while d < length {
                        // a step too small to move on (the pattern at the very end of a dash or gap): the next begins
                        if (if phase < dash { dash - phase } else { dash + gap - phase }) < 1e-3 {
                            phase = if phase < dash { dash } else { 0.0 };
                        }
                        let step = if phase < dash { dash - phase } else { dash + gap - phase };
                        let to = (d + step).min(length);
                        if phase < dash {
                            path.move_to(at(d));
                            path.line_to(at(to));
                        }
                        phase = (phase + (to - d)) % (dash + gap);
                        d = to;
                    }
                }
            }
        });
        frame.stroke(&covered, Stroke::default().with_color(color).with_width(width));
    }
}

