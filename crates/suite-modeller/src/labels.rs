//! Labels: an object of its own on a drawing that reads its element. The label holds on to one
//! element and says what its label type asks of it (its name, profile, grade, mark, level, length
//! or height), so it follows the element when that moves or changes.
//!
//! - **Standing.** A label type that stands along a linear element puts the text above its line,
//!   turned along it; another stands beside the element's place (a wall's middle, a slab's
//!   middle, an object's point). A label that was moved or turned keeps that.
//! - **Plans and sections.** On a section or an elevation a label stands at the middle of what
//!   the view shows of its element; along a beam or a column it stands beside its edge.
//! - **Drawing.** What a label says becomes a text of its view, with the frame and the
//!   leader its type or the label asks for as lines; they go wherever the plan goes (sheets, PDF,
//!   DXF, DWG).
//! - **Gone.** A label whose element is gone keeps saying what it said last, marked with a cross
//!   before it.
//! - **Read elements.** An element of a model that was read from a file (IFC, Revit) is labelled
//!   too: the label holds the file's name and the element's id in it, and says what the element's
//!   properties and its shape say. While that model is not shown, the label is not drawn.

use crate::edit::edit_points;
use crate::app::App;
use crate::dim_refs::{DimRefsExt, Plane};
use crate::document::{Align, Label, LabelField, LabelType, LabelsSaid, Note, ReadElement, Stands};
use crate::model::Model;
use bim_core::{Element, ElementId, Shape};
use bim_library::annotate::{Frame, Place};
use glam::DVec2;

/// What stands before the text of a label whose element is gone.
pub const GONE: &str = "\u{d7} ";

/// A millimetre on paper between a label and what it labels.
const GAP: f64 = 0.001;

/// What `field` says of `element` (level names from `levels`: path and name).
pub fn field_value(element: &Element, field: LabelField, levels: &[(String, String)], grid: &bim_core::TileGrid) -> Option<String> {
    let shape = element.shape_in_project(grid);
    match field {
        LabelField::Name => Some(element.name.clone()),
        LabelField::Class => Some(element.class().to_string()),
        LabelField::Profile => match &shape {
            Shape::Linear(l) => Some(l.profile.name()),
            _ => None,
        },
        LabelField::Grade => element.grade.clone(),
        LabelField::Mark => element.pile_mark().map(str::to_string).or_else(|| element.pile_number().map(|n| n.to_string())),
        LabelField::Level => element.level.as_ref().and_then(|l| levels.iter().find(|(path, _)| path == l)).map(|(_, name)| name.clone()),
        LabelField::Length => match &shape {
            // (how long a hose is follows from what it is on)
            Shape::Linear(_) if element.laid_as() == bim_core::Laid::Flexible => None,
            Shape::Linear(l) => Some(format!("{:.2}", (l.end - l.start).length())),
            _ => edit_points(&shape).0.windows(2).next().map(|w| format!("{:.2}", (w[1] - w[0]).truncate().length())),
        },
        LabelField::Height => crate::shape_handles::stands(&shape).map(|(_, h)| format!("{h:.2}")),
        LabelField::Thickness => match &shape {
            Shape::Planar(p @ bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { .. }, .. }) => Some(format!("{:.0}", p.total_thickness() * 1000.0)),
            _ => None,
        },
        LabelField::Designation => element.cast_in.as_ref().map(|c| if c.designation.is_empty() { element.name.clone() } else { c.designation.clone() }),
        // (with its mark, which takes the whole model: see `said_of`)
        LabelField::Reinforcement => reinforcement(element, None),
        LabelField::Area => match &shape {
            Shape::Planar(p) => face_area(p).map(|a| format!("{a:.2} m²")),
            _ => None,
        },
        LabelField::TopOfSteel => crate::structure::top_of_steel(element).map(crate::document::level_text),
        // (of its properties, which take the library: see `said_of`)
        LabelField::Code | LabelField::Material | LabelField::Property(_) => None,
        LabelField::Text(text) => Some(text),
    }
}

/// The area of one face of a wall (its openings not taken off) or of a slab less its holes.
fn face_area(p: &bim_core::PlanarDef) -> Option<f64> {
    use bim_core::element::PlanarForm;
    match &p.form {
        PlanarForm::Wall { start, end, height, .. } => Some(start.distance(*end) * height),
        PlanarForm::Slab { outline, holes, slope, .. } => {
            let flat = crate::spaces::signed_area(outline).abs() - holes.iter().map(|h| crate::spaces::signed_area(h).abs()).sum::<f64>();
            // a sloping one is larger than what it covers
            Some(flat / slope.map_or(1.0, |s| s.angle.cos()).max(1e-6))
        }
        _ => None,
    }
}

/// The nets of a slab or a wall ("(3) #Ø8-150", a second net after a slash; `mark` is its first in
/// the bending schedule), then on lines of their own the starter bars at its foot and the hairpins
/// over its head. `None` for an element without nets.
fn reinforcement(element: &Element, mark: Option<usize>) -> Option<String> {
    use bim_core::reinforcement::{Extra, Net};
    let l = crate::app::widgets::standalone_language();
    element.plate_bars()?;
    let pitch = |diameter: f64, spacing: f64| format!("Ø{:.0}-{:.0}", diameter * 1000.0, spacing * 1000.0);
    let net = |n: &Net| format!("#{}", pitch(n.diameter, n.spacing));
    let mut said = mark.map_or(String::new(), |m| format!("({m}) "));
    let both = |bottom: Option<Net>, top: Option<Net>| bottom.iter().chain(top.iter()).map(net).collect::<Vec<_>>().join(" / ");
    said += &element.nets.map_or(String::new(), |n| both(Some(n.bottom), n.top));
    for (k, area) in element.bar_areas.iter().enumerate() {
        said += &format!("{}+ {} {}", if k > 0 || element.nets.is_some() { "\n" } else { "" }, area.name, both(area.bottom, area.top));
    }
    for extra in &element.extras {
        match extra {
            Extra::Starters { diameter, spacing, .. } | Extra::HeadHairpins { diameter, spacing, .. } | Extra::Line { diameter, spacing, .. } => said += &format!("\n+ {} {}", crate::element_props::sort_name(extra.sort(), l), pitch(*diameter, *spacing)),
            _ => {}
        }
    }
    Some(said)
}

/// The first mark every reinforced element has in the bending schedule.
fn first_marks(model: &bim_core::Model) -> std::collections::HashMap<ElementId, usize> {
    let mut next = 1;
    model.iter().filter_map(|e| {
        let rows = crate::element_props::bars_of(model, e)?.ok()?.len();
        next += rows;
        Some((e.id, next - rows))
    }).collect()
}

/// What the labels are said from: the model, its levels (path and name) and the library.
#[derive(Clone, Copy)]
struct Said<'a> {
    model: &'a bim_core::Model,
    levels: &'a [(String, String)],
    library: &'a bim_library::Library,
}

/// [`field_value`], with the marks of the bending schedule and the element's properties.
fn said_of(element: &Element, field: LabelField, from: Said, marks: &std::collections::HashMap<ElementId, usize>) -> Option<String> {
    let (levels, grid) = (from.levels, &from.model.grid);
    let prop = |name: &str| {
        let level = element.level.as_ref().and_then(|l| levels.iter().find(|(path, _)| path == l)).map(|(_, name)| name.as_str());
        crate::told(from.model, element, level, from.library).into_iter().find(|(k, v)| k.eq_ignore_ascii_case(name) && !v.trim().is_empty()).map(|(_, v)| v)
    };
    match field {
        LabelField::Code => prop(crate::export::ifc::NLSFB),
        LabelField::Material => prop("Material"),
        LabelField::Property(name) => prop(&name),
        // (its own, else that of what its type is made of)
        LabelField::Grade => crate::grade_of(element, crate::linear_type_of(element, from.library), from.library),
        LabelField::Reinforcement => reinforcement(element, marks.get(&element.id).copied()),
        field => field_value(element, field, levels, grid),
    }
}

/// How many letters the longest line of a text has.
fn longest(text: &str) -> usize {
    text.lines().map(|line| line.chars().count()).max().unwrap_or(0)
}

/// What `field` says of an element that was read from a file: of its properties (the first of the
/// names a file may give it that has a value), and of its shape for a size (`size`: along, across
/// and high, in metres).
pub fn read_field_value(props: &[(String, String)], size: [f64; 3], field: LabelField) -> Option<String> {
    let prop = |names: &[&str]| names.iter().find_map(|n| props.iter().find(|(k, v)| k.eq_ignore_ascii_case(n) && !v.trim().is_empty()).map(|(_, v)| v.trim().to_string()));
    match field {
        LabelField::Name => prop(&["Name", "ObjectType", "Type"]),
        LabelField::Class => prop(&["IfcType", "Category", "Class"]),
        LabelField::Profile => prop(&["Profile", "ProfileName", "ObjectType", "Type", "Reference", "Name"]),
        LabelField::Grade => prop(&["Grade", "Material"]),
        LabelField::Mark => prop(&["Mark", "Tag", "Number", "Name"]),
        LabelField::Level => prop(&["Storey", "BuildingStorey", "Level"]),
        LabelField::Length => Some(format!("{:.2}", size[0])),
        LabelField::Height => Some(format!("{:.2}", size[2])),
        LabelField::Thickness => Some(format!("{:.0}", size[1] * 1000.0)),
        LabelField::Reinforcement => prop(&["Reinforcement"]),
        LabelField::Designation => prop(&["Designation", "Reference", "Name"]),
        LabelField::Code => prop(&[crate::export::ifc::NLSFB, "Assembly Code", "AssemblyCode"]),
        LabelField::Material => prop(&["Material", "Materials"]),
        LabelField::Area => prop(&["Area", "NetArea", "GrossArea", "NetSideArea", "GrossSideArea"]),
        LabelField::TopOfSteel => prop(&["TopOfSteel", "Top of steel"]),
        LabelField::Property(name) => prop(&[&name]),
        LabelField::Text(text) => Some(text),
    }
}

/// Where an element that was read stands on a plan, from the corners of its shape: the middle of
/// what it covers seen from above, the way it runs when it is three times as long as it is wide,
/// and its sizes (along, across, high).
pub fn read_place(points: &[glam::Vec3]) -> Option<(DVec2, Option<DVec2>, [f64; 3])> {
    if points.is_empty() {
        return None;
    }
    let flat: Vec<DVec2> = points.iter().map(|p| DVec2::new(p.x as f64, p.y as f64)).collect();
    let mean = flat.iter().sum::<DVec2>() / flat.len() as f64;
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in &flat {
        let d = *p - mean;
        xx += d.x * d.x;
        xy += d.x * d.y;
        yy += d.y * d.y;
    }
    // the way its corners spread most
    let run = DVec2::from_angle(0.5 * (2.0 * xy).atan2(xx - yy));
    let reach = |axis: DVec2| flat.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.dot(axis)), hi.max(p.dot(axis))));
    let ((a0, a1), (c0, c1)) = (reach(run), reach(run.perp()));
    let (low, high) = points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.z), hi.max(p.z)));
    let middle = run * ((a0 + a1) / 2.0) + run.perp() * ((c0 + c1) / 2.0);
    let (along, across) = (a1 - a0, c1 - c0);
    Some((middle, (along > 3.0 * across).then_some(run), [along, across, (high - low) as f64]))
}

/// The element of `model` that a label holds on to: the one it was last (`hint`) when that is
/// still it, else the one of that file with that id.
pub fn find_read(model: &Model, read: &ReadElement, hint: u64) -> Option<u64> {
    if !model.element_ranges(hint).is_empty() && read_ref(model, hint) == *read {
        return Some(hint);
    }
    if model.keys.is_empty() {
        return (model.file_name() == read.model && !model.element_ranges(read.source).is_empty()).then_some(read.source);
    }
    model.keys.iter().filter(|(_, key)| key.source == read.source).map(|(id, _)| *id).find(|id| read_ref(model, *id) == *read)
}

/// What a label keeps of element `id` of `model` to find it again: the name of the file it came
/// from and its id in that file.
pub fn read_ref(model: &Model, id: u64) -> ReadElement {
    let from = model.element_props(id).into_iter().find(|(k, _)| k == "SourceModel").map(|(_, v)| v);
    ReadElement { model: from.unwrap_or_else(|| model.file_name()), source: model.element_key(id).source }
}

/// The corners of element `id` of `model` as the view shows them.
pub(crate) fn read_points(model: &Model, id: u64, shown: &glam::Mat4) -> Vec<glam::Vec3> {
    let mut out = Vec::new();
    for (l, first, count) in model.element_ranges(id) {
        let layer = &model.layers[l];
        // each corner once, however many triangles meet in it: else the way it runs would lean
        // to the corners with most of them
        let mut corners: Vec<u32> = layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]).to_vec();
        corners.sort_unstable();
        corners.dedup();
        for i in corners {
            if let Some(p) = layer.positions.get(3 * i as usize..3 * i as usize + 3) {
                out.push(shown.transform_point3(glam::Vec3::new(p[0], p[1], p[2])));
            }
        }
    }
    out
}

/// The label type of a document that is what a drawing set of the library says: its fields as far as a
/// label can read them, its frame, its leader and where it stands.
pub fn from_drawing_set(label: &bim_library::annotate::LabelType, name: &str) -> LabelType {
    use bim_library::annotate::LabelField as Lib;
    let fields = label.fields.iter().map(|f| match f {
        Lib::Name | Lib::Type => LabelField::Name,
        Lib::Profile => LabelField::Profile,
        Lib::Length => LabelField::Length,
        Lib::Level => LabelField::Level,
        Lib::Grade => LabelField::Grade,
        Lib::Thickness => LabelField::Thickness,
        Lib::Text(text) => LabelField::Text(text.clone()),
        Lib::Code => LabelField::Code,
        Lib::Material => LabelField::Material,
        Lib::Area => LabelField::Area,
        Lib::TopOfSteel => LabelField::TopOfSteel,
        Lib::Property(name) => LabelField::Property(name.clone()),
    });
    // the text style of the standard names the letter height in millimetres on paper ("2.5"); who
    // has the standard at hand takes the height of the style itself
    let size = label.text_style.parse::<f64>().ok().filter(|mm| *mm > 0.0).map_or(crate::document::NOTE_HEIGHT, |mm| mm / 1000.0);
    LabelType { name: name.into(), fields: fields.collect(), separator: label.separator.clone(), prefix: String::new(), suffix: String::new(), size, text_type: None, face: Default::default(), frame: label.frame, leader: label.leader, place: label.place }
}

/// Where a label's element stands and which way it runs: the middle of its points, and the
/// direction of its line when it is a bar-like or a wall.
fn place_of(shape: &Shape) -> Option<(DVec2, Option<DVec2>)> {
    let points = edit_points(shape).0;
    if points.is_empty() {
        return None;
    }
    let middle = points.iter().map(|p| p.truncate()).sum::<DVec2>() / points.len() as f64;
    let along = match shape {
        Shape::Linear(l) => (l.end - l.start).truncate().try_normalize(),
        Shape::Planar(_) | Shape::System(_) if points.len() == 2 => (points[1] - points[0]).truncate().try_normalize(),
        _ => None,
    };
    Some((middle, along))
}

/// What a view shows of the model, as far as its labels go.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    plane: Plane,
    /// What it shows of its drawing: a section its line and its crop; none: no end to it.
    within: Option<(DVec2, DVec2)>,
}

impl Seen {
    /// Where a label of type `ty` of `shape` stands (see [`Seen::place`]): one for the swing of a
    /// door in a floor plan at the middle of that.
    fn stand(&self, shape: &Shape, ty: &LabelType) -> Option<(DVec2, Option<DVec2>)> {
        if let (Plane::Plan, Place::Swing, Shape::Point(p)) = (self.plane, ty.place, shape) {
            if p.opening == Some(bim_core::OpeningKind::Door) {
                return Some((p.at.truncate() + DVec2::from_angle(p.rotation).perp() * (door_width(p) / 2.0), None));
            }
        }
        self.place(shape)
    }

    /// Where the label of `shape` stands and which way that runs: in a floor plan as [`place_of`];
    /// in a section the middle of what it shows of it, and along a bar its upper or left edge.
    fn place(&self, shape: &Shape) -> Option<(DVec2, Option<DVec2>)> {
        if self.plane == Plane::Plan {
            return place_of(shape);
        }
        let (mut lo, mut hi) = crate::dim_refs::box_in(shape, self.plane).or_else(|| {
            let points: Vec<DVec2> = edit_points(shape).0.iter().map(|p| self.plane.project(*p)).collect();
            let first = *points.first()?;
            Some(points.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))))
        })?;
        if let Some((from, to)) = self.within.filter(|(from, to)| lo.x < to.x && hi.x > from.x && lo.y < to.y && hi.y > from.y) {
            (lo, hi) = (lo.max(from), hi.min(to));
        }
        let mut middle = (lo + hi) / 2.0;
        let along = match shape {
            // (a bar seen on its end runs no way)
            Shape::Linear(l) => Some(self.plane.project(l.end) - self.plane.project(l.start)).filter(|run| run.length() > 0.05).and_then(DVec2::try_normalize),
            _ => None,
        };
        match along {
            Some(a) if a.y.abs() < 0.02 => middle.y = hi.y,
            Some(a) if a.x.abs() < 0.02 => middle.x = lo.x,
            _ => {}
        }
        Some((middle, along))
    }

    /// Where the corners `points` of an element that was read stand in the view, which way they
    /// run, and its own sizes (see [`read_place`]).
    fn read_place(&self, points: &[glam::Vec3]) -> Option<(DVec2, Option<DVec2>, [f64; 3])> {
        let (middle, along, size) = read_place(points)?;
        if self.plane == Plane::Plan {
            return Some((middle, along, size));
        }
        let flat: Vec<glam::Vec3> = points.iter().map(|p| self.plane.project(p.as_dvec3()).extend(0.0).as_vec3()).collect();
        let (middle, along, _) = read_place(&flat)?;
        Some((self.within.map_or(middle, |(from, to)| middle.clamp(from, to)), along, size))
    }
}

/// The corners of a frame round a text that reaches `half_w` and `half_h` from its middle; none
/// for no frame.
fn frame_corners(frame: Frame, half_w: f64, half_h: f64) -> Vec<DVec2> {
    let turned = |k: usize, of: usize| DVec2::from_angle(std::f64::consts::TAU * k as f64 / of as f64);
    match frame {
        Frame::None => Vec::new(),
        Frame::Rectangle => [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| DVec2::new(x * half_w, y * half_h)).to_vec(),
        // a quarter of a circle at each corner, in four pieces
        Frame::Rounded => {
            let r = (half_h * 0.6).min(half_w);
            [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate().flat_map(|(q, (x, y))| {
                (0..=4).map(move |k| DVec2::new(x * (half_w - r), y * (half_h - r)) + turned(4 * q + k, 16) * r)
            }).collect()
        }
        // through the corners of its text, which is lower than its box
        Frame::Circle => {
            let r = (half_w * 0.95).hypot(half_h * 0.55).max(half_h);
            (0..32).map(|k| turned(k, 32) * r).collect()
        }
        Frame::Hexagon => {
            let tip = half_w + half_h * 0.6;
            [(tip, 0.0), (half_w, half_h), (-half_w, half_h), (-tip, 0.0), (-half_w, -half_h), (half_w, -half_h)].map(|(x, y)| DVec2::new(x, y)).to_vec()
        }
    }
}

/// How wide a door is between its jambs: what its leaf spans.
fn door_width(p: &bim_core::PointDef) -> f64 {
    (p.size.x - 2.0 * bim_core::element::FRAME_WIDTH).max(0.0)
}

/// Half the width and half the height of a label that says `said` in letters of `size`, and how
/// far the foot of its first line stands above its middle.
fn label_extent(said: &str, size: f64, scale: f64) -> (f64, f64, f64) {
    let more = said.lines().count().max(1) as f64 - 1.0;
    let half_w = longest(said) as f64 * size * scale * 0.3 + scale * size * 0.3;
    (half_w, scale * size * (0.8 + 0.65 * more), scale * size * (0.65 * more - 0.35))
}

/// The room label `note` of type `ty` takes on its view, its frame counted.
fn label_box(note: &Note, ty: &LabelType, scale: f64) -> crate::annotate::Boxed {
    use crate::annotate::Boxed;
    let (half_w, half_h, level) = label_extent(&note.text, note.size, scale);
    let (turn, up) = (DVec2::from_angle(note.angle), DVec2::from_angle(note.angle).perp());
    let half = frame_corners(ty.frame, half_w, half_h).into_iter().map(|c| (turn * c.x + up * c.y).abs()).fold(DVec2::ZERO, DVec2::max);
    if half == DVec2::ZERO {
        return Boxed::of_text(DVec2::from(note.at), longest(&note.text), note.size, scale, note.angle);
    }
    Boxed { centre: DVec2::from(note.at) - up * level, half }
}

/// The room text `note` takes on its view, whichever way it is set.
fn text_box(note: &Note, scale: f64) -> crate::annotate::Boxed {
    let (half_w, half_h, level) = label_extent(&note.text, note.size, scale);
    let turn = DVec2::from_angle(note.angle);
    let aside = match note.align {
        Align::Left => half_w,
        Align::Center => 0.0,
        Align::Right => -half_w,
    };
    crate::annotate::Boxed { centre: DVec2::from(note.at) + turn * aside - turn.perp() * level, half: turn.abs() * half_w + turn.perp().abs() * half_h }
}

/// Where the line from `from`, inside the closed outline `corners`, to `to` leaves it; none when
/// `to` lies inside as well.
fn leaves_at(corners: &[DVec2], from: DVec2, to: DVec2) -> Option<DVec2> {
    let run = to - from;
    (0..corners.len()).filter_map(|k| {
        let (a, side) = (corners[k], corners[(k + 1) % corners.len()] - corners[k]);
        let across = run.perp_dot(side);
        if across.abs() < 1e-12 {
            return None;
        }
        let (t, s) = ((a - from).perp_dot(side) / across, (a - from).perp_dot(run) / across);
        ((0.0..1.0).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&s)).then_some(t)
    }).max_by(f64::total_cmp).map(|t| from + run * t)
}

/// What one label says and draws on a view of scale `scale`: its text, then the lines of its
/// frame and leader. `text` is what the element says now (`None` when it is gone).
pub fn draw_label(label: &Label, ty: &LabelType, text: Option<String>, anchor: Option<(DVec2, Option<DVec2>)>, scale: f64, fallback: DVec2) -> (Option<Note>, Vec<[[f64; 2]; 2]>) {
    let (said, gone) = match &text {
        Some(t) => (t.clone(), false),
        None if label.last.trim().is_empty() => return (None, Vec::new()),
        None => (format!("{GONE}{}", label.last), true),
    };
    if said.trim().is_empty() {
        return (None, Vec::new());
    }
    let size = ty.size;
    let (place, along) = anchor.unwrap_or((fallback, None));
    // read from the foot or from the right of the sheet
    let along = along.map(|a| if a.x < -1e-9 || (a.x.abs() <= 1e-9 && a.y < 0.0) { -a } else { a });
    // `at` is the foot of the first line; the lines after it stand 1.3 letters lower each
    let (half_w, half_h, level) = label_extent(&said, size, scale);
    let aside = |x: f64| DVec2::new(x * (half_w + scale * (GAP + size)), level);
    let (mut at, mut angle) = match (ty.place, along) {
        (Place::Along, Some(a)) => (place + a.perp() * (scale * (GAP + size)), a.y.atan2(a.x)),
        (Place::Along | Place::Above, _) => (place + DVec2::new(0.0, scale * (GAP + size * 2.0)), 0.0),
        (Place::Below, _) => (place - DVec2::new(0.0, scale * (GAP + size * 1.7)), 0.0),
        (Place::Centre | Place::Swing, _) => (place + DVec2::new(0.0, level), 0.0),
        (Place::Left, _) => (place + aside(-1.0), 0.0),
        (Place::Right, _) => (place + aside(1.0), 0.0),
    };
    at += DVec2::from(label.offset) + DVec2::from(label.nudge);
    if let Some(a) = label.angle {
        angle = a;
    }
    let note = Note { at: at.to_array(), text: said.clone(), size, align: Align::Center, angle, face: ty.face.clone(), level: false, ty: None, rule: None };
    let mut lines = Vec::new();
    let (turn, up) = (DVec2::from_angle(angle), DVec2::from_angle(angle).perp());
    // round the middle of its lines
    let corners: Vec<DVec2> = frame_corners(ty.frame, half_w, half_h).into_iter().map(|c| at + turn * c.x + up * (c.y - level)).collect();
    lines.extend((0..corners.len()).map(|k| [corners[k].to_array(), corners[(k + 1) % corners.len()].to_array()]));
    if label.leader.unwrap_or(ty.leader) && !gone {
        // from the edge of its frame, or of its text when it has none, to the element's place, or
        // to where its end was pulled from there
        let end = place + label.tip.map_or(DVec2::ZERO, DVec2::from);
        let middle = at - up * level;
        let edge = if corners.is_empty() {
            frame_corners(Frame::Rectangle, half_w, half_h).into_iter().map(|c| middle + turn * c.x + up * c.y).collect()
        } else {
            corners
        };
        lines.extend(leaves_at(&edge, middle, end).map(|start| [start.to_array(), end.to_array()]));
    }
    (Some(note), lines)
}

/// What the rules of a drawing set see of `element`: its class, name, the name of its type (the
/// build-up of a wall or a floor, the profile of a member) and the properties its filters ask for.
pub fn described(element: &Element, grid: &bim_core::TileGrid, levels: &[(String, String)], library: &bim_library::Library, lang: bim_library::Lang) -> bim_library::annotate::Described {
    let shape = element.shape_in_project(grid);
    let mut props: Vec<(String, String)> = Vec::new();
    let (mut type_name, mut code) = (String::new(), String::new());
    match &shape {
        Shape::Linear(l) => {
            type_name = l.profile.name();
            props.push(("Profile".into(), type_name.clone()));
            if element.laid_as() != bim_core::Laid::Flexible {
                props.push(("Length".into(), crate::document::metres_text((l.end - l.start).length(), 3)));
            }
            if let Some(top) = crate::structure::top_of_steel(element) {
                props.push(("TopOfSteel".into(), crate::document::level_text(top)));
            }
        }
        Shape::Planar(p) => {
            if let Some(b) = p.build_up.as_ref().and_then(|b| library.buildup(&b.id)) {
                type_name = library.name(&b.id, lang).unwrap_or_default();
                code = b.code.clone().unwrap_or_default();
            }
            props.push(("Thickness".into(), crate::document::metres_text(p.total_thickness(), 3)));
        }
        Shape::System(s) => {
            if let Some(t) = s.system_type.as_ref().and_then(|t| library.system_type(&t.id)) {
                type_name = library.system_name(&t.id, lang).unwrap_or_default();
                code = t.nlsfb();
            }
            props.push(("Thickness".into(), crate::document::metres_text(s.thickness(), 3)));
            props.push(("Length".into(), crate::document::metres_text(s.start.distance(s.end), 3)));
            props.push(("LoadBearing".into(), crate::to_viewer::bears(s, library).to_string()));
            props.push(("Building system".into(), s.group().name(bim_library::Lang::En).into()));
        }
        _ => {}
    }
    let linear = crate::linear_type_of(element, library);
    if let Some(grade) = crate::grade_of(element, linear, library) {
        props.push(("Grade".into(), grade));
    }
    props.extend(crate::delivery_of(element, linear, library).into_iter().map(|(key, value)| (key.to_string(), value)));
    if let Some(name) = element.level.as_ref().and_then(|l| levels.iter().find(|(path, _)| path == l)).map(|(_, name)| name) {
        props.push(("Level".into(), name.clone()));
    }
    bim_library::annotate::Described { class: element.class().into(), name: element.name.clone(), type_name, code, props }
}

/// What applying a drawing set to a view did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Applied {
    /// Labels placed that were not there.
    pub added: usize,
    /// Labels the rules placed before that no rule asks for now, and nobody had touched.
    pub removed: usize,
    /// Labels moved aside to read well.
    pub nudged: usize,
    /// Dimensions placed that were not there, and those no rule asks for now.
    pub dimensions: usize,
    pub dimensions_removed: usize,
}

#[easy_ext::ext(LabelsExt)]
pub impl App {
    /// Takes the label types of drawing set `set` of the library into the document, named by their
    /// names in `lang`; those it has under that name are changed. How many were taken.
    fn use_drawing_set_labels(&mut self, set: &str, lang: bim_library::Lang) -> usize {
        let Some(set) = self.library.drawing_set(set).cloned() else { return 0 };
        for label in &set.labels {
            let mut ty = from_drawing_set(label, label.names.get(lang));
            // (as high as the text style is, whatever it is called)
            if let Some(style) = self.standard.text_style(&label.text_style) {
                ty.size = style.height / 1000.0;
            }
            // in the typeface it had, or else that of the house style
            let had = self.document.label_type(&ty.name).filter(|t| t.text_type.is_none());
            ty.face = had.map_or_else(|| self.house_face(), |t| t.face);
            self.document.set_label_type(ty);
        }
        set.labels.len()
    }

    /// The marks of the bending schedule, when one of `labels` says them; else none, as they take
    /// the bars of the whole model.
    fn marks_said<'a>(&self, labels: impl IntoIterator<Item = &'a Label>, types: &[LabelType]) -> std::collections::HashMap<ElementId, usize> {
        let says = |label: &Label| types.iter().any(|t| t.name == label.ty && t.fields.contains(&LabelField::Reinforcement));
        if labels.into_iter().any(says) { first_marks(&self.modeller.model) } else { Default::default() }
    }

    /// See [`App::label_says`].
    fn label_says_impl(&self, element: ElementId, ty: &str) -> String {
        let (Some(e), Some(ty)) = (self.modeller.model.get(element), self.document.label_type(ty)) else { return String::new() };
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let marks = if ty.fields.contains(&LabelField::Reinforcement) { first_marks(&self.modeller.model) } else { Default::default() };
        ty.text(|f| said_of(e, f, Said { model: &self.modeller.model, levels: &levels, library: &self.library }, &marks))
    }

    /// See [`App::place_label`].
    fn place_label_impl(&mut self, view: &str, element: ElementId, ty: &str, centre: [f64; 2], angle: f64) -> bool {
        let said = self.label_says_impl(element, ty);
        let (Some(e), Some(look), Some(scale)) = (self.modeller.model.get(element), self.document.label_type(ty), self.document.view_scale(view)) else { return false };
        let anchor = self.labels_seen(view).and_then(|seen| seen.stand(&e.shape_in_project(&self.modeller.model.grid), &look));
        if said.is_empty() || anchor.is_none() || !self.document.add_label(view, element.0, ty) {
            return false;
        }
        let Some(label) = self.document.view_labels_mut(view).and_then(|l| l.last_mut()) else { return false };
        label.angle = Some(angle);
        let lines = said.lines().count() as f64;
        let (Some(note), _) = draw_label(label, &look, Some(said), anchor, scale, DVec2::ZERO) else { return false };
        // the foot of its first line, so that the middle of all its lines is at `centre`
        let foot = DVec2::from(centre) + DVec2::from_angle(angle).perp() * (look.size * scale * (0.65 * (lines - 1.0) - 0.35));
        label.offset = (foot - DVec2::from(note.at)).to_array();
        true
    }

    /// How view `view` shows the elements it labels; none for one that takes no labels.
    fn labels_seen(&self, view: &str) -> Option<Seen> {
        let plane = self.dimension_plane(view)?;
        let within = self.document.section(view).map(|s| {
            // (a level section shows no further than its crop)
            let upright = s.is_upright();
            let long = DVec2::from(s.from).distance(DVec2::from(s.to));
            let (lo, hi) = s.crop.map_or((DVec2::splat(f64::NEG_INFINITY), DVec2::splat(f64::INFINITY)), |(lo, hi)| (DVec2::from(lo), DVec2::from(hi)));
            if upright { (lo.max(DVec2::new(0.0, f64::NEG_INFINITY)), hi.min(DVec2::new(long, f64::INFINITY))) } else { (lo, hi) }
        });
        Some(Seen { plane, within })
    }

    /// The elements view `view` shows: on a floor plan those of its level; in a section those
    /// between its line and its depth, with whether it cuts them. None for another view.
    fn elements_seen(&self, view: &str) -> Vec<(ElementId, bool)> {
        let model = &self.modeller.model;
        if let Some(plan) = self.document.plan(view) {
            return model.iter().filter(|e| e.level.as_deref().is_none_or(|l| l == plan.level)).map(|e| (e.id, true)).collect();
        }
        let (Some(section), Some(seen)) = (self.document.section(view), self.labels_seen(view)) else { return Vec::new() };
        let (_, ahead) = section.axes();
        let (from, ahead) = (DVec2::from(section.from), DVec2::from(ahead));
        let level = section.level();
        model.iter().filter_map(|e| {
            let shape = e.shape_in_project(&model.grid);
            let (lo, hi) = crate::dim_refs::box_in(&shape, seen.plane)?;
            let inside = seen.within.is_none_or(|(a, b)| lo.x < b.x && hi.x > a.x && lo.y < b.y && hi.y > a.y);
            // how far before it lies, away from the eye
            let (low, high) = crate::dim_refs::bounds3(&shape)?;
            let (near, far) = match level {
                Some(z) => (z - high.z, z - low.z),
                None => [DVec2::new(low.x, low.y), DVec2::new(high.x, low.y), DVec2::new(low.x, high.y), DVec2::new(high.x, high.y)].iter().map(|c| (*c - from).dot(ahead)).fold((f64::MAX, f64::MIN), |(a, b), d| (a.min(d), b.max(d))),
            };
            (inside && far > -1e-6 && near < section.depth).then_some((e.id, near <= 1e-6))
        }).collect()
    }

    /// Labels `element` on view `view` with label type `ty`; false when it is no element,
    /// there is no such view or type, or it has such a label there already.
    fn label_element(&mut self, view: &str, element: ElementId, ty: &str) -> bool {
        if self.modeller.model.get(element).is_none() || !self.document.add_label(view, element.0, ty) {
            return false;
        }
        self.tag_plans();
        true
    }

    /// Labels with `ty` every element of the class of `element` that view `view` shows (a floor
    /// plan: those of its level) and that has no label of that type there yet; how many were
    /// labelled.
    fn label_kind(&mut self, view: &str, element: ElementId, ty: &str) -> usize {
        let Some(class) = self.modeller.model.get(element).map(|e| e.class()) else { return 0 };
        let ids: Vec<ElementId> = self.elements_seen(view).into_iter().map(|(id, _)| id).filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.class() == class)).collect();
        let made = ids.into_iter().filter(|id| self.document.add_label(view, id.0, ty)).count();
        if made > 0 {
            self.tag_plans();
        }
        made
    }

    /// Moves label `index` of floor plan `view` by `by` (model metres). False when there is no such label.
    fn move_label(&mut self, view: &str, index: usize, by: [f64; 2]) -> bool {
        self.change_label(view, index, |l| {
            l.offset = [l.offset[0] + by[0], l.offset[1] + by[1]];
        })
    }

    /// Turns label `index` to `angle` (radians, counter-clockwise).
    fn turn_label(&mut self, view: &str, index: usize, angle: f64) -> bool {
        angle.is_finite() && self.change_label(view, index, |l| l.angle = Some(angle))
    }

    /// Gives label `index` a leader (`Some(true)`), takes it off (`Some(false)`) or lets its type say
    /// (`None`).
    fn set_label_leader(&mut self, view: &str, index: usize, leader: Option<bool>) -> bool {
        self.change_label(view, index, |l| l.leader = leader)
    }

    /// Changes a label of floor plan `view` and says every plan again.
    fn change_label(&mut self, view: &str, index: usize, change: impl FnOnce(&mut Label)) -> bool {
        let Some(label) = self.document.view_labels_mut(view).and_then(|labels| labels.get_mut(index)) else { return false };
        change(label);
        self.tag_plans();
        true
    }

    /// See [`App::label_values`].
    fn label_values_impl(&self, view: &str, index: usize) -> Vec<(LabelField, String)> {
        let types = self.document.label_types();
        let Some(label) = self.document.view_labels(view).get(index).filter(|l| l.read.is_none()) else { return Vec::new() };
        if label.room.is_some() {
            let Some(room) = self.room_labelled(view, index).and_then(|k| crate::spaces::SpacesExt::spaces(self).into_iter().nth(k)) else { return Vec::new() };
            let named = types.iter().any(|t| t.name == label.ty && t.fields.contains(&LabelField::Name));
            return if named { vec![(LabelField::Name, room.name)] } else { Vec::new() };
        }
        let (Some(element), Some(ty)) = (self.modeller.model.get(ElementId(label.element)), types.iter().find(|t| t.name == label.ty)) else { return Vec::new() };
        let typed = |f: &&LabelField| matches!(f, LabelField::Name | LabelField::Height | LabelField::Grade | LabelField::Mark);
        ty.fields.iter().filter(typed).filter_map(|f| Some((f.clone(), field_value(element, f.clone(), &[], &self.modeller.model.grid)?))).collect()
    }

    /// Changes label `index` of floor plan `view` as its panel asks.
    fn alter_label(&mut self, view: &str, index: usize, change: crate::app::LabelChange) {
        use crate::app::LabelChange as C;
        self.label_typed = None;
        match change {
            C::Type(ty) => {
                if self.document.label_types().iter().any(|t| t.name == ty) {
                    self.change_label(view, index, |l| l.ty = ty);
                }
            }
            C::Turn(Some(angle)) => {
                self.turn_label(view, index, angle);
            }
            C::Turn(None) => {
                self.change_label(view, index, |l| l.angle = None);
            }
            C::Leader(leader) => {
                self.set_label_leader(view, index, leader);
            }
            C::Point(at) => {
                self.change_label(view, index, |l| {
                    let Some(from) = l.stands.0 else { return };
                    (l.leader, l.tip) = (Some(true), Some([at[0] - from[0], at[1] - from[1]]));
                });
            }
            C::Home => {
                self.change_label(view, index, |l| (l.offset, l.angle, l.tip) = ([0.0, 0.0], None, None));
            }
            C::Typing(field, text) => self.label_typed = Some((view.into(), index, field, text)),
            C::Value(field, text) => {
                let pick = self.mark_pick;
                self.edit_label_value(view, index, field, text);
                self.tag_plans();
                self.mark_pick = pick;
            }
            C::Remove => {
                if self.document.remove_label(view, index) {
                    self.mark_pick = None;
                    self.tag_plans();
                }
            }
        }
    }

    /// A value typed in label `index` for its `field`: it changes the element where the element
    /// has that value to give (its height, its name, its grade, a pile's mark). False where the
    /// field is only worked out from the element, or what was typed cannot be it.
    fn edit_label_value(&mut self, view: &str, index: usize, field: LabelField, typed: String) -> bool {
        use crate::ext::modeller::*;
        use crate::app::kinds::modeller::element_props::ElementField;
        if self.document.view_labels(view).get(index).is_some_and(|l| l.room.is_some()) {
            let Some(k) = self.room_labelled(view, index).filter(|_| field == LabelField::Name) else { return false };
            crate::spaces::SpacesExt::name_space(self, k, &typed);
            return true;
        }
        let Some(id) = self.document.view_labels(view).get(index).map(|l| ElementId(l.element)) else { return false };
        let element = match field {
            LabelField::Name => ElementField::Name,
            LabelField::Height => ElementField::Height,
            LabelField::Grade => ElementField::Grade,
            LabelField::Mark => ElementField::PileMark,
            _ => return false,
        };
        let (grid, levels) = (self.modeller.model.grid, Vec::new());
        let said = |app: &App| app.modeller.model.get(id).and_then(|e| field_value(e, field.clone(), &levels, &grid));
        let before = said(self);
        self.select_modelled(id);
        self.type_element_field(element, typed);
        before != said(self)
    }

    /// A click of the label tool at `q` of view `view`: the element nearest there that the view
    /// shows (within two millimetres of paper, or 50 mm) is labelled with the type the tool
    /// makes, or with `all` every element of its class in the view. How many were labelled.
    fn label_at(&mut self, view: &str, q: [f64; 2], all: bool) -> usize {
        let (Some(seen), Some(scale)) = (self.labels_seen(view), self.document.view_scale(view)) else { return 0 };
        let reach = (scale * 0.002).max(0.05);
        let grid = self.modeller.model.grid;
        let at = DVec2::from_array(q);
        // in a section what it cuts lies before what it sees beyond, and the smaller before the larger
        let near = self.elements_seen(view).into_iter().filter_map(|(id, cut)| {
            let shape = self.modeller.model.get(id)?.shape_in_project(&grid);
            let (off, large) = match seen.plane {
                Plane::Plan => (crate::dim_refs::off_shape(&shape, at)?, 0.0),
                plane => crate::dim_refs::off_section(&shape, plane, at)?,
            };
            (off <= reach).then_some((id, (off, !cut, large)))
        }).min_by(|(_, a), (_, b)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.total_cmp(&b.2)));
        // no modelled element there: an element of a model that was read, or the room it is in
        let Some((id, _)) = near else { return self.label_read_at(view, q, all) };
        let ty = if self.label_type.is_empty() { self.document.label_types().first().map(|t| t.name.clone()).unwrap_or_default() } else { self.label_type.clone() };
        if all {
            self.label_kind(view, id, &ty)
        } else {
            usize::from(self.label_element(view, id, &ty))
        }
    }

    /// The rooms that view `view` shows, their outlines in the coordinates of its drawing: those
    /// on the level of a floor plan, those a section cuts; none on another view.
    fn rooms_on(&self, view: &str) -> Vec<crate::spaces::Space> {
        self.numbered_rooms_on(view).into_iter().map(|(_, room)| room).collect()
    }

    /// As [`Self::rooms_on`], each with its place among all the rooms.
    fn numbered_rooms_on(&self, view: &str) -> Vec<(usize, crate::spaces::Space)> {
        let all = || crate::spaces::SpacesExt::spaces(self).into_iter().enumerate();
        match (self.document.plan(view), self.document.section(view)) {
            (Some(plan), _) => all().filter(|(_, s)| s.on(&plan.level)).collect(),
            (None, Some(section)) if section.cuts_rooms() => all().flat_map(|(k, s)| s.cut_along(section.from.into(), section.to.into()).into_iter().map(move |cut| (k, cut))).collect(),
            _ => Vec::new(),
        }
    }

    /// The name of the level of `room` on view `view`: that of the plan, in a section its own.
    fn level_of_room<'a>(&self, view: &str, room: &crate::spaces::Space, levels: &'a [(String, String)]) -> Option<&'a str> {
        let path = self.document.plan(view).map(|p| &p.level).or(room.level.as_ref())?;
        levels.iter().find(|(level, _)| level == path).map(|(_, name)| name.as_str())
    }

    /// The room that label `index` of view `view` is of: its place among all the rooms.
    fn room_labelled(&self, view: &str, index: usize) -> Option<usize> {
        let at = DVec2::from(self.document.view_labels(view).get(index)?.room?);
        self.numbered_rooms_on(view).into_iter().find(|(_, s)| crate::spaces::inside(&s.outline, at)).map(|(k, _)| k)
    }

    /// Labels `rooms` on floor plan or section `view` with the type the label tool makes, or with the type
    /// for rooms where that one says nothing of a room; how many had no such label yet.
    fn label_rooms(&mut self, view: &str, rooms: &[crate::spaces::Space]) -> usize {
        let chosen = self.document.label_type(&self.label_type);
        let mut made = 0;
        for room in rooms {
            let ty = chosen.as_ref().filter(|t| !t.text(|f| room.says(f, None)).is_empty()).map_or(LabelType::ROOM, |t| t.name.as_str()).to_string();
            let has = self.document.view_labels(view).iter().any(|l| l.ty == ty && l.room.is_some_and(|at| crate::spaces::inside(&room.outline, at)));
            if !has && self.document.add_room_label(view, room.middle().to_array(), &ty) {
                made += 1;
            }
        }
        if made > 0 {
            self.tag_plans();
        }
        made
    }

    /// A click of the label tool on an element that was read from a file: the smallest element
    /// of the storey of floor plan `view` that covers `q` (seen from above) is labelled, in a
    /// section the smallest it shows there; or with `all` every element of its class in that
    /// view. In a room with nothing smaller there the room is labelled, or every room of the
    /// plan; on a modelled floor that floor. How many were labelled.
    fn label_read_at(&mut self, view: &str, q: [f64; 2], all: bool) -> usize {
        let Some(model) = self.model.clone() else { return 0 };
        let (Some(seen), Some(scale)) = (self.labels_seen(view), self.document.view_scale(view)) else { return 0 };
        let reach = ((scale * 0.002).max(0.05)) as f32;
        // how far a corner lies before the eye, in what the drawing says no height or depth of:
        // in a section from its line on; on a plan the storey, from its level (and what it sees
        // under it) up to the next level
        let (low, high, ahead) = match (self.document.plan(view), self.document.section(view)) {
            (Some(plan), _) => {
                let foot = self.document.level(&plan.level).map_or(0.0, |l| l.elevation);
                let top = self.document.levels().iter().map(|l| l.elevation).filter(|e| *e > foot + 1e-6).fold(f64::INFINITY, f64::min);
                ((foot - plan.depth.max(0.0) - 0.05) as f32, top as f32, glam::DVec4::new(0.0, 0.0, 1.0, 0.0))
            }
            (None, Some(s)) => {
                let (_, way) = s.axes();
                let ahead = match s.level() {
                    Some(z) => glam::DVec4::new(0.0, 0.0, -1.0, z),
                    None => glam::DVec4::new(way[0], way[1], 0.0, -(s.from[0] * way[0] + s.from[1] * way[1])),
                };
                (0.0, s.depth as f32, ahead)
            }
            _ => return 0,
        };
        let laid = |p: glam::Vec3| seen.plane.project(p.as_dvec3()).extend(p.as_dvec3().extend(1.0).dot(ahead)).as_vec3();
        let shown = self.model_matrix();
        // what every element of the layers in sight covers: (min, max) of its corners
        let mut boxes: std::collections::HashMap<u64, (glam::Vec3, glam::Vec3)> = std::collections::HashMap::new();
        for (l, layer) in model.layers.iter().enumerate() {
            if layer.points || !self.visible.get(l).copied().unwrap_or(true) {
                continue;
            }
            for &(id, first, count) in &layer.elements {
                let b = boxes.entry(id).or_insert((glam::Vec3::INFINITY, glam::Vec3::NEG_INFINITY));
                for &i in layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]) {
                    if let Some(p) = layer.positions.get(3 * i as usize..3 * i as usize + 3) {
                        let p = laid(shown.transform_point3(glam::Vec3::new(p[0], p[1], p[2])));
                        (b.0, b.1) = (b.0.min(p), b.1.max(p));
                    }
                }
            }
        }
        boxes.retain(|_, (min, max)| min.x <= max.x && max.z > low && min.z < high);
        let at = glam::Vec2::new(q[0] as f32, q[1] as f32);
        let covers = |(min, max): &(glam::Vec3, glam::Vec3)| at.x >= min.x - reach && at.x <= max.x + reach && at.y >= min.y - reach && at.y <= max.y + reach;
        let area = |(min, max): &(glam::Vec3, glam::Vec3)| (max.x - min.x) * (max.y - min.y);
        // (the bodies of the rooms are no elements: a room is labelled as a room)
        let modelled = self.modeller.shown.and_then(|shown| self.models.iter().position(|m| m.model.id == shown)).map(|k| if self.models.len() == 1 { 0 } else { k as u32 });
        let own = |id: u64| Some(model.element_key(id)).filter(|k| Some(k.model) == modelled).map(|k| k.source);
        let is_room = |id: u64| own(id).is_some_and(|source| source >= crate::spaces::SPACE_IDS);
        let hit = boxes.iter().filter(|(id, b)| covers(b) && !is_room(**id)).min_by(|a, b| area(a.1).total_cmp(&area(b.1)).then(a.0.cmp(b.0))).map(|(id, b)| (*id, area(b)));
        let rooms = self.rooms_on(view);
        if let Some(room) = rooms.iter().find(|r| crate::spaces::inside(&r.outline, DVec2::from(q))).filter(|r| hit.is_none_or(|(_, area)| crate::spaces::signed_area(&r.outline) <= f64::from(area) * 1.01)) {
            return if all { self.label_rooms(view, &rooms) } else { self.label_rooms(view, std::slice::from_ref(room)) };
        }
        let Some((id, _)) = hit else { return 0 };
        let ty = if self.label_type.is_empty() { self.document.label_types().first().map(|t| t.name.clone()).unwrap_or_default() } else { self.label_type.clone() };
        // one the project holds itself (a floor clicked in its middle) is labelled as such
        if let Some(source) = own(id).filter(|source| self.modeller.model.get(ElementId(*source)).is_some()) {
            return if all { self.label_kind(view, ElementId(source), &ty) } else { usize::from(self.label_element(view, ElementId(source), &ty)) };
        }
        let class_of = |id: u64| read_field_value(&model.element_props(id), [0.0; 3], LabelField::Class);
        let ids: Vec<u64> = if all {
            let class = class_of(id);
            let mut same: Vec<u64> = boxes.keys().copied().filter(|other| class_of(*other) == class).collect();
            same.sort_unstable();
            same
        } else {
            vec![id]
        };
        let made = ids.into_iter().filter(|id| self.document.add_read_label(view, *id, read_ref(&model, *id), &ty)).count();
        if made > 0 {
            self.tag_plans();
        }
        made
    }

    /// Measures between the grid lines of floor plan `view` when a rule of the drawing set it
    /// follows asks for that; how many chains came with it. Only when the set is picked or
    /// applied by hand: a chain taken off by the user does not come back by itself.
    fn measure_drawing_set(&mut self, view: &str) -> usize {
        use bim_library::annotate::{Gives, Measure};
        let Some(set) = self.document.view_annotation(view).set.and_then(|key| self.library.drawing_set(&key).cloned()) else { return 0 };
        if set.rules.iter().any(|r| !r.off && matches!(r.gives, Gives::Dimension { measure: Measure::Grids, .. })) { self.dimension_grids(view) } else { 0 }
    }

    /// Applies the drawing set a view follows: each rule finds the elements it speaks of on the
    /// level of a plan, or among those a section cuts, and gives them the label it says (marked as the rule's). What the user
    /// took off stays off, a label the user made or moved or turned stays as it is, and a label
    /// of a rule that no longer takes its element goes; its dimensions go the same way. Then the labels the rules placed are
    /// moved aside where they would lie over each other or over the line of an element.
    fn apply_drawing_set(&mut self, view: &str) -> Applied {
        let annotation = self.document.view_annotation(view);
        let Some(key) = annotation.set else { return Applied::default() };
        let Some(set) = self.library.drawing_set(&key).cloned() else { return Applied::default() };
        let Some(scale) = self.document.view_scale(view).filter(|_| self.document.takes_labels(view)) else { return Applied::default() };
        let lang = crate::app::kinds::library::explorer_tab::lang(crate::app::generated_language());
        self.use_drawing_set_labels(&key, lang);
        let (grid, levels): (_, Vec<(String, String)>) = (self.modeller.model.grid, self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect());
        // the label type of the document the rules give what is described so, and the rule's key
        let asked = |d: &bim_library::annotate::Described| -> Option<(String, String)> {
            let (label, _) = set.annotate(d).label?;
            let rule = set.rules.iter().find(|r| !r.off && r.filter.takes(d) && matches!(&r.gives, bim_library::annotate::Gives::Label { label: l } if *l == label))?;
            Some((set.label(&label)?.names.get(lang).to_string(), rule.key.clone()))
        };
        // what the rules ask for: element, label type of the document and the rule's key
        let mut wanted: Vec<(u64, String, String)> = Vec::new();
        let cut: Vec<ElementId> = self.elements_seen(view).into_iter().filter(|(_, cut)| *cut).map(|(id, _)| id).collect();
        for e in cut.iter().filter_map(|id| self.modeller.model.get(*id)) {
            if let Some((ty, rule)) = asked(&described(e, &grid, &levels, &self.library, lang)) {
                wanted.push((e.id.0, ty, rule));
            }
        }
        // and of the rooms its walls close in, which are no elements; not where the view leaves
        // the rooms out
        let layers = self.document.plan(view).map(|p| &p.layers).or_else(|| self.document.section(view).map(|s| &s.layers));
        let rooms = if layers.is_some_and(|layers| layers.get("IfcSpace") != Some(&false)) { self.rooms_on(view) } else { Vec::new() };
        let of_rooms: Vec<(&crate::spaces::Space, String, String)> = rooms.iter().filter_map(|room| asked(&room.described(self.level_of_room(view, room, &levels))).map(|(ty, rule)| (room, ty, rule))).collect();
        let mut done = Applied::default();
        if let Some(labels) = self.document.view_labels_mut(view) {
            let before = labels.len();
            labels.retain(|l| l.touched() || match l.room {
                Some(at) => of_rooms.iter().any(|(room, ty, _)| *ty == l.ty && crate::spaces::inside(&room.outline, at)),
                None => wanted.iter().any(|(e, ty, _)| *e == l.element && *ty == l.ty),
            });
            done.removed = before - labels.len();
        }
        for (room, ty, rule) in &of_rooms {
            let inside = |at: [f64; 2]| crate::spaces::inside(&room.outline, at);
            let has = self.document.view_labels(view).iter().any(|l| l.ty == *ty && l.room.is_some_and(inside));
            if !has && self.document.add_room_rule_label(view, room.middle().to_array(), ty, rule, &inside) {
                done.added += 1;
            }
        }
        for (element, ty, rule) in &wanted {
            // a label of the user's, or one the rules placed before, is there already
            if self.document.add_rule_label(view, *element, ty, rule) {
                done.added += 1;
            }
        }
        (done.dimensions, done.dimensions_removed) = if self.document.section(view).is_some() {
            crate::RuleDimensionsExt::apply_section_rules(self, view, &set)
        } else {
            crate::RuleDimensionsExt::apply_dimension_rules(self, view, &set)
        };
        // (last: the labels keep clear of the figures of the dimensions)
        done.nudged = self.nudge_rule_labels(view, scale);
        done
    }

    /// The beams, columns and other members a label on structural plan `view` says something of:
    /// the plan does not name those by itself. A pile keeps its number, which its schedule goes by.
    fn members_labelled(&self, view: &str) -> std::collections::HashSet<ElementId> {
        let Some(plan) = self.document.plan(view).filter(|p| p.kind.structural()) else { return Default::default() };
        let labels: Vec<&Label> = plan.labels.iter().filter(|l| l.read.is_none() && l.room.is_none()).collect();
        if labels.is_empty() {
            return Default::default();
        }
        let model = &self.modeller.model;
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let types = self.document.label_types();
        let marks = self.marks_said(labels.iter().copied(), &types);
        let from = Said { model, levels: &levels, library: &self.library };
        let elevation = self.document.level(&plan.level).map_or(0.0, |l| l.elevation);
        let ground = crate::structure::lowest(self.document.levels().iter().map(|l| l.elevation));
        let piles: std::collections::HashSet<ElementId> = crate::structure::piles(model, &plan.level, elevation, ground).into_iter().map(|p| p.id).collect();
        labels.into_iter().filter_map(|label| {
            let e = model.get(ElementId(label.element)).filter(|e| e.linear_kind().is_some() && !piles.contains(&e.id))?;
            let ty = types.iter().find(|t| t.name == label.ty)?;
            (!ty.text(|f| said_of(e, f, from, &marks)).is_empty()).then_some(e.id)
        }).collect()
    }

    /// What stands on view `view` besides its labels, for a label to keep clear of: the room its
    /// texts and the figures of its dimensions take, and the lines of those dimensions. Not what
    /// the plan still says of a member that has a label now: that goes when it is tagged again.
    fn standing_on(&self, view: &str, scale: f64) -> (Vec<crate::annotate::Boxed>, Vec<(DVec2, DVec2)>) {
        let notes = self.document.view_notes(view).unwrap_or(&[]);
        let going: Vec<String> = self.members_labelled(view).into_iter().map(|id| format!("member.{}", id.0)).collect();
        let goes = |k: usize| !going.is_empty() && self.document.plan(view).is_some_and(|p| p.tag_targets.iter().any(|(at, target)| *at == k && matches!(target, crate::document::TagTarget::Offset(key) if going.contains(key))));
        let tags = self.document.view_tags(view).iter().enumerate().filter(|(k, _)| self.document.label_of_text(view, notes.len() + k).is_none() && !goes(*k)).map(|(_, n)| n);
        let mut texts: Vec<_> = notes.iter().chain(tags).filter(|n| !n.text.trim().is_empty()).map(|n| text_box(n, scale)).collect();
        let mut lines = Vec::new();
        for d in self.document.view_dimensions(view) {
            let style = self.document.dimension_style(d.style);
            for (i, (witnesses, [from, to])) in d.intervals().enumerate() {
                let drawn = crate::drawing2d::Dim2d { first_witness: i == 0, from, to, witnesses, units_per_paper_metre: scale, shift: d.figure_shift(i) * scale, value: d.interval_value(from, to, style),
                    offset: d.paper_offset() * scale, style: style.clone(), text_height: style.paper_font_size() * scale };
                let figure = drawn.label();
                let (turn, half) = (DVec2::from_angle(figure.angle), DVec2::new(drawn.figure_width() / 2.0, figure.height * 0.6));
                texts.push(crate::annotate::Boxed { centre: DVec2::from(figure.at) + turn.perp() * (figure.height / 2.0), half: turn.abs() * half.x + turn.perp().abs() * half.y });
                lines.extend(drawn.lines().into_iter().map(|[a, b]| (DVec2::from(a), DVec2::from(b))));
            }
        }
        (texts, lines)
    }

    /// Moves the labels the rules placed on view `view` (and nobody touched) clear of the other
    /// labels, of its texts and dimensions and, on a floor plan, of the lines of the elements of
    /// its level; how many moved.
    fn nudge_rule_labels(&mut self, view: &str, scale: f64) -> usize {
        use crate::annotate::{nudge_clear, Boxed};
        let Some(seen) = self.labels_seen(view) else { return 0 };
        let grid = self.modeller.model.grid;
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let (standing, mut lines) = self.standing_on(view, scale);
        let level = self.document.plan(view).map(|p| p.level.clone());
        for e in self.modeller.model.iter().filter(|e| level.is_some() && e.level.as_ref().is_none_or(|l| Some(l) == level.as_ref())) {
            let shape = e.shape_in_project(&grid);
            let (points, closed) = edit_points(&shape);
            let flat: Vec<DVec2> = points.iter().map(|p| p.truncate()).collect();
            lines.extend(flat.windows(2).map(|w| (w[0], w[1])));
            if closed && flat.len() > 2 {
                lines.push((flat[flat.len() - 1], flat[0]));
            }
            // a door is drawn open: clear of its leaf and its swing too
            if let Shape::Point(p) = &shape {
                if p.opening == Some(bim_core::OpeningKind::Door) {
                    let swing = crate::spaces::door_swing(p.at.truncate(), DVec2::from_angle(p.rotation), door_width(p), p.size.y, p.mirrored);
                    lines.extend(swing.into_iter().map(|[a, b]| (DVec2::from(a), DVec2::from(b))));
                }
            }
        }
        let types = self.document.label_types();
        let marks = self.marks_said(self.document.view_labels(view), &types);
        let rooms = if self.document.view_labels(view).iter().any(|l| l.room.is_some()) { self.rooms_on(view) } else { Vec::new() };
        // each label as it would stand with no nudge: its box, and whether the rules may move it
        let mut boxes: Vec<(Boxed, bool)> = Vec::new();
        for label in self.document.view_labels(view) {
            let Some(ty) = types.iter().find(|t| t.name == label.ty) else { boxes.push((Boxed { centre: DVec2::ZERO, half: DVec2::ZERO }, false)); continue };
            let (text, anchor) = match label.room {
                Some(at) => {
                    let room = rooms.iter().find(|r| crate::spaces::inside(&r.outline, at));
                    (room.map(|r| ty.text(|f| r.says(f, self.level_of_room(view, r, &levels)))), room.map(|r| (r.middle(), None)))
                }
                None => {
                    let element = self.modeller.model.get(ElementId(label.element));
                    let text = element.map(|e| ty.text(|f| said_of(e, f, Said { model: &self.modeller.model, levels: &levels, library: &self.library }, &marks)));
                    (text, element.and_then(|e| seen.stand(&e.shape_in_project(&grid), ty)))
                }
            };
            let mut bare = label.clone();
            bare.nudge = [0.0, 0.0];
            let (note, _) = draw_label(&bare, ty, text, anchor, scale, DVec2::ZERO);
            let Some(note) = note else { boxes.push((Boxed { centre: DVec2::ZERO, half: DVec2::ZERO }, false)); continue };
            boxes.push((label_box(&note, ty, scale), !label.touched()));
        }
        // what stands there and the user's own labels first, then the rules' in order
        let mut taken: Vec<Boxed> = standing.into_iter().chain(boxes.iter().filter(|(_, free)| !free).map(|(b, _)| *b)).collect();
        let mut moved = 0;
        let nudges: Vec<DVec2> = boxes.iter().map(|(b, free)| {
            if !*free {
                return DVec2::ZERO;
            }
            let by = nudge_clear(*b, &taken, &lines);
            taken.push(Boxed { centre: b.centre + by, half: b.half });
            by
        }).collect();
        if let Some(labels) = self.document.view_labels_mut(view) {
            for ((label, (_, free)), by) in labels.iter_mut().zip(&boxes).zip(nudges) {
                if *free && label.nudge != by.to_array() {
                    label.nudge = by.to_array();
                    moved += usize::from(by != DVec2::ZERO);
                }
            }
        }
        moved
    }

    /// Makes floor plan, section or elevation `view` follow drawing set `set` (none: no set) and applies it at once;
    /// `mode` says when it is applied again. False when there is no such plan or set.
    fn follow_drawing_set(&mut self, view: &str, set: Option<&str>, mode: crate::document::AnnotateMode) -> bool {
        if self.document.plan(view).is_none() && self.document.section(view).is_none_or(|s| !s.is_upright()) || set.is_some_and(|key| self.library.drawing_set(key).is_none()) {
            return false;
        }
        let mut annotation = self.document.view_annotation(view);
        annotation.set = set.map(str::to_string);
        annotation.mode = mode;
        self.document.set_view_annotation(view, &annotation);
        self.apply_drawing_set(view);
        self.measure_drawing_set(view);
        // once: it was applied now, and by hand from then on
        if mode == crate::document::AnnotateMode::Once {
            annotation.mode = crate::document::AnnotateMode::Manual;
            self.document.set_view_annotation(view, &annotation);
        }
        self.tag_plans();
        true
    }

    /// Gives floor plan `view` what view template `template` of the library says: its scale, and the
    /// drawing set that annotates it, applied once (by hand from then on), so a new plan of that
    /// kind is annotated when it is made. False when there is no such plan or template.
    fn use_view_template(&mut self, view: &str, template: &str) -> bool {
        let Some(t) = self.library.view_template(template).cloned() else { return false };
        if self.document.plan(view).is_none() {
            return false;
        }
        self.document.set_view_scale(view, f64::from(t.scale));
        match t.drawing_set.as_deref() {
            Some(set) => self.follow_drawing_set(view, Some(set), crate::document::AnnotateMode::Once),
            None => {
                self.tag_plans();
                true
            }
        }
    }

    /// Applies, before the labels say what they say, the drawing set of every floor plan that is
    /// set to follow one automatically (and once: that one is then by hand). Whether a room, or a
    /// member on a structural plan, got a label by it or lost one: the plan then says it by that,
    /// or by itself again.
    fn apply_followed_drawing_sets(&mut self) -> bool {
        let followers: Vec<(String, crate::document::AnnotateMode)> = self
            .document
            .plans()
            .iter()
            .map(|p| &p.path)
            .chain(self.document.sections().iter().map(|s| &s.path))
            .filter_map(|path| {
                let a = self.document.view_annotation(path);
                a.set.is_some().then_some((path.clone(), a.mode)).filter(|(_, mode)| *mode != crate::document::AnnotateMode::Manual)
            })
            .collect();
        let mut others = false;
        for (view, mode) in followers {
            let labelled = |app: &App| (app.document.view_labels(&view).iter().filter_map(|l| l.room).collect::<Vec<_>>(), app.members_labelled(&view));
            let before = labelled(self);
            self.apply_drawing_set(&view);
            others |= before != labelled(self);
            if mode == crate::document::AnnotateMode::Once {
                let mut a = self.document.view_annotation(&view);
                a.mode = crate::document::AnnotateMode::Manual;
                self.document.set_view_annotation(&view, &a);
            }
        }
        others
    }

    /// Says again what every label of every view says and draws, from the model as it is: added
    /// to what the views tag by themselves. A label keeps what it said last, for when its
    /// element is gone.
    fn tag_plan_labels(&mut self) {
        let model = &self.modeller.model;
        let grid = model.grid;
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let types = self.document.label_types();
        let (read_from, shown, facts) = (self.model.clone(), self.model_matrix(), self.facts_source());
        let marks = self.marks_said(self.document.all_labels().map(|(_, l)| l), &types);
        let from = Said { model, levels: &levels, library: &self.library };
        let views: std::collections::BTreeSet<&str> = self.document.all_labels().map(|(view, _)| view).collect();
        let seen: std::collections::HashMap<String, Seen> = views.into_iter().filter_map(|view| Some((view.to_string(), self.labels_seen(view)?))).collect();
        // the rooms of each view that labels one, each with the name of its level
        let labelled: std::collections::BTreeSet<&str> = self.document.all_labels().filter(|(_, l)| l.room.is_some()).map(|(view, _)| view).collect();
        let rooms: std::collections::HashMap<String, Vec<(crate::spaces::Space, Option<String>)>> = labelled.into_iter().map(|view| {
            let named = |room: crate::spaces::Space| {
                let level = self.level_of_room(view, &room, &levels).map(str::to_string);
                (room, level)
            };
            (view.to_string(), self.rooms_on(view).into_iter().map(named).collect())
        }).collect();
        self.document.add_label_tags(|path, scale, labels| {
            let Some(seen) = seen.get(path) else { return LabelsSaid::default() };
            let (mut notes, mut lines, mut whose) = (Vec::new(), Vec::new(), Vec::new());
            // the labels of elements that were read, drawn after the others: what each says and
            // where its element stands
            let mut of_read: Vec<(usize, String, DVec2, Option<DVec2>)> = Vec::new();
            for (index, label) in labels.iter_mut().enumerate() {
                let Some(ty) = types.iter().find(|t| t.name == label.ty) else { continue };
                // of an element that was read: what its properties and its shape say; not drawn
                // while its model is not among those shown
                if let Some(read) = &label.read {
                    let Some(scene) = &read_from else { continue };
                    let Some(id) = find_read(scene, read, label.element) else { continue };
                    label.element = id;
                    let Some((middle, along, size)) = seen.read_place(&read_points(scene, id, &shown)) else { continue };
                    let props = scene.element_props(id);
                    let mut text = ty.text(|f| read_field_value(&props, size, f.clone()).or_else(|| match f {
                        LabelField::Property(name) => facts.property(id, &name),
                        LabelField::Material => facts.property(id, "Material"),
                        LabelField::Area => facts.property(id, "NetArea").or_else(|| facts.property(id, "NetSideArea")).or_else(|| facts.property(id, "GrossArea")),
                        _ => None,
                    }));
                    if text.is_empty() {
                        // an element that has nothing of what the type asks still says what it is
                        text = [LabelField::Name, LabelField::Class].into_iter().find_map(|f| read_field_value(&props, size, f)).unwrap_or_default();
                    }
                    label.last.clone_from(&text);
                    label.stands = Stands(Some(middle.to_array()));
                    of_read.push((index, text, middle, along));
                    continue;
                }
                let room = label.room.and_then(|at| {
                    let (room, level) = rooms.get(path)?.iter().find(|(r, _)| crate::spaces::inside(&r.outline, at))?;
                    Some((room, level.as_deref()))
                });
                let element = if label.room.is_none() { model.get(ElementId(label.element)) } else { None };
                let text = element.map(|e| ty.text(|f| said_of(e, f, from, &marks))).or_else(|| room.map(|(r, level)| ty.text(|f| r.says(f, level))));
                if let Some(t) = text.as_ref().filter(|t| !t.is_empty()) {
                    label.last.clone_from(t);
                }
                let anchor = element.and_then(|e| seen.stand(&e.shape_in_project(&grid), ty)).or_else(|| room.map(|(r, _)| (r.middle(), None)));
                label.stands = Stands(anchor.map(|(at, _)| at.to_array()));
                let (note, mut drawn) = draw_label(label, ty, text, anchor, scale, DVec2::ZERO);
                if note.is_some() {
                    whose.push((notes.len(), index));
                }
                notes.extend(note);
                lines.append(&mut drawn);
            }
            let (read_notes, mut read_lines, read_whose) = draw_read_labels(labels, &of_read, &types, &notes, scale);
            whose.extend(read_whose.into_iter().enumerate().map(|(n, index)| (notes.len() + n, index)));
            notes.extend(read_notes);
            lines.append(&mut read_lines);
            LabelsSaid { notes, lines, whose }
        });
    }
}

/// Draws the labels of elements that were read (`of_read`: the label's place in `labels`, what
/// it says, where its element stands and which way that runs), each clear of the texts that
/// stand already (`standing`) and of the labels before it: one that would lie over another is
/// moved aside and points at its element with a leader. A label the user moved, turned or gave a
/// leader stays as it is, and the others keep clear of it.
fn draw_read_labels(labels: &mut [Label], of_read: &[(usize, String, DVec2, Option<DVec2>)], types: &[LabelType], standing: &[Note], scale: f64) -> (Vec<Note>, Vec<[[f64; 2]; 2]>, Vec<usize>) {
    use crate::annotate::{nudge_clear, Boxed};
    let boxed = |note: &Note| Boxed::of_text(DVec2::from(note.at), longest(&note.text), note.size, scale, note.angle);
    let own = |label: &Label| label.offset != [0.0, 0.0] || label.angle.is_some() || label.leader.is_some();
    let ty_of = |label: &Label| types.iter().find(|t| t.name == label.ty);
    let mut taken: Vec<Boxed> = standing.iter().map(boxed).collect();
    // the user's own first: they stand where they were put
    for (k, text, middle, along) in of_read.iter().filter(|r| own(&labels[r.0])) {
        let Some(ty) = ty_of(&labels[*k]) else { continue };
        taken.extend(draw_label(&labels[*k], ty, Some(text.clone()), Some((*middle, *along)), scale, DVec2::ZERO).0.as_ref().map(|n| label_box(n, ty, scale)));
    }
    let (mut notes, mut lines, mut whose) = (Vec::new(), Vec::new(), Vec::new());
    for (k, text, middle, along) in of_read {
        let Some(ty) = ty_of(&labels[*k]).cloned() else { continue };
        let label = &mut labels[*k];
        let mut drawn = label.clone();
        if !own(label) {
            // where it would stand by itself, and how far from there it finds a clear place
            drawn.nudge = [0.0, 0.0];
            let Some(bare) = draw_label(&drawn, &ty, Some(text.clone()), Some((*middle, *along)), scale, DVec2::ZERO).0 else { continue };
            let by = nudge_clear(label_box(&bare, &ty, scale), &taken, &[]);
            label.nudge = by.to_array();
            drawn.nudge = label.nudge;
            // moved off its element: a leader says whose it is
            drawn.leader = (by != DVec2::ZERO).then_some(true);
        }
        let (note, mut leader) = draw_label(&drawn, &ty, Some(text.clone()), Some((*middle, *along)), scale, DVec2::ZERO);
        if !own(label) {
            taken.extend(note.as_ref().map(|n| label_box(n, &ty, scale)));
        }
        whose.extend(note.as_ref().map(|_| *k));
        notes.extend(note);
        lines.append(&mut leader);
    }
    (notes, lines, whose)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::NOTE_HEIGHT;

    fn ty(frame: bool, leader: bool, along: bool) -> LabelType {
        LabelType { name: "T".into(), fields: vec![LabelField::Name], separator: " ".into(), prefix: String::new(), suffix: String::new(), size: NOTE_HEIGHT, text_type: None, face: Default::default(),
            frame: if frame { Frame::Rectangle } else { Frame::None }, leader, place: if along { Place::Along } else { Place::Above } }
    }

    #[test]
    fn a_label_stands_where_its_type_says_with_its_frame_round_it() {
        let drawn = |frame: Frame, place: Place, text: &str| {
            let ty = LabelType { frame, place, ..ty(false, false, false) };
            let (note, lines) = draw_label(&label(), &ty, Some(text.into()), Some((DVec2::ZERO, None)), 100.0, DVec2::ZERO);
            (DVec2::from(note.unwrap().at), lines)
        };
        let at = |place| drawn(Frame::None, place, "W12").0;
        assert!(at(Place::Above).y > 0.0 && at(Place::Below).y < -0.25, "the letters are 0.25 m high");
        assert!(at(Place::Left).x < -0.4 && at(Place::Right).x > 0.4 && at(Place::Left).y == at(Place::Right).y);
        // in the middle the frame lies round the element's place, whichever it is
        for frame in [Frame::Rectangle, Frame::Rounded, Frame::Circle, Frame::Hexagon] {
            for text in ["W12", "W12\nEI 60"] {
                let lines = drawn(frame, Place::Centre, text).1;
                let sum: DVec2 = lines.iter().map(|l| DVec2::from(l[0])).sum::<DVec2>() / lines.len() as f64;
                assert!(sum.length() < 1e-9, "{frame:?}: {sum}");
                // closed
                assert!((0..lines.len()).all(|k| lines[k][1] == lines[(k + 1) % lines.len()][0]), "{frame:?}");
            }
        }
        assert_eq!([Frame::None, Frame::Rectangle, Frame::Circle, Frame::Hexagon].map(|f| drawn(f, Place::Centre, "W12").1.len()), [0, 4, 32, 6]);
    }

    #[test]
    fn a_read_element_says_what_its_properties_and_its_shape_say() {
        let props = vec![("Name".to_string(), "LIGGER".to_string()), ("IfcType".to_string(), "IfcBeam".to_string()), ("Material".to_string(), "STEEL/S235JR".to_string()), ("ObjectType".to_string(), " ".to_string())];
        let size = [6.0, 0.2, 0.3];
        let says = |f| read_field_value(&props, size, f);
        assert_eq!(says(LabelField::Name).as_deref(), Some("LIGGER"));
        assert_eq!(says(LabelField::Class).as_deref(), Some("IfcBeam"));
        assert_eq!(says(LabelField::Grade).as_deref(), Some("STEEL/S235JR"));
        // an empty ObjectType is passed over: the profile falls back on the name
        assert_eq!(says(LabelField::Profile).as_deref(), Some("LIGGER"));
        assert_eq!((says(LabelField::Length).as_deref(), says(LabelField::Height).as_deref(), says(LabelField::Thickness).as_deref()), (Some("6.00"), Some("0.30"), Some("200")));
        assert_eq!(says(LabelField::Level), None);
    }

    #[test]
    fn a_read_element_stands_in_its_middle_and_runs_along_its_length() {
        // a beam of 6 x 0.2 x 0.3 m from (1, 2) under 45 degrees
        let d = std::f32::consts::FRAC_1_SQRT_2;
        let corner = |along: f32, across: f32, z: f32| glam::Vec3::new(1.0 + d * along - d * across, 2.0 + d * along + d * across, z);
        let points: Vec<_> = [0.0, 6.0].into_iter().flat_map(|a| [-0.1, 0.1].into_iter().flat_map(move |c| [3.0, 3.3].into_iter().map(move |z| corner(a, c, z)))).collect();
        let (middle, along, size) = read_place(&points).expect("a place");
        assert!((middle - DVec2::new(1.0 + 3.0 * d as f64, 2.0 + 3.0 * d as f64)).length() < 1e-4, "{middle:?}");
        let along = along.expect("it is long");
        assert!((along.x.abs() - d as f64).abs() < 1e-4 && (along.x * along.y) > 0.0, "{along:?}");
        assert!((size[0] - 6.0).abs() < 1e-4 && (size[1] - 0.2).abs() < 1e-4 && (size[2] - 0.3).abs() < 1e-4, "{size:?}");
        // a column is as wide as it is long: it runs no way
        let column: Vec<_> = [0.0, 0.3].into_iter().flat_map(|x| [0.0, 0.3].into_iter().flat_map(move |y| [0.0, 3.0].into_iter().map(move |z| glam::Vec3::new(x, y, z)))).collect();
        assert_eq!(read_place(&column).map(|p| p.1), Some(None));
        assert_eq!(read_place(&[]), None);
    }

    #[test]
    fn labels_of_read_elements_on_one_spot_move_apart_and_point_at_their_element() {
        let types = vec![ty(false, false, false)];
        let read = |k: u64| Label { read: Some(ReadElement { model: "a.ifc".into(), source: k }), element: k, ..label() };
        let mut labels = vec![read(1), read(2), Label { offset: [0.0, 0.3], ..read(3) }];
        let spot = DVec2::new(5.0, 5.0);
        let of_read: Vec<_> = (0..3).map(|k| (k, format!("PLAAT {k}"), spot, None)).collect();
        let (notes, lines, _) = draw_read_labels(&mut labels, &of_read, &types, &[], 100.0);
        assert_eq!(notes.len(), 3);
        let boxes: Vec<_> = notes.iter().map(|n| crate::annotate::Boxed::of_text(DVec2::from(n.at), n.text.chars().count(), n.size, 100.0, n.angle)).collect();
        for a in 0..3 {
            for b in a + 1..3 {
                assert!(!boxes[a].overlaps(&boxes[b]), "{a} lies over {b}: {:?}", (notes[a].at, notes[b].at));
            }
        }
        // the one the user moved stays where it was put; the others gave way, and each that
        // moved has a leader to the element
        assert_eq!(labels[2].nudge, [0.0, 0.0]);
        let moved = labels.iter().filter(|l| l.nudge != [0.0, 0.0]).count();
        assert!(moved >= 1 && lines.len() == moved, "{moved} moved, {} leaders", lines.len());
        assert!(lines.iter().all(|l| l[1] == spot.to_array()));
        // drawn again, they stand as they stood
        let again = draw_read_labels(&mut labels, &of_read, &types, &[], 100.0).0;
        assert_eq!(again.iter().map(|n| n.at).collect::<Vec<_>>(), notes.iter().map(|n| n.at).collect::<Vec<_>>());
    }

    fn label() -> Label {
        Label { element: 1, read: None, ty: "T".into(), offset: [0.0, 0.0], angle: None, leader: None, tip: None, stands: Stands::default(), room: None, last: "B1".into(), rule: None, nudge: [0.0, 0.0] }
    }

    #[test]
    fn a_label_along_a_beam_stands_above_its_line_turned_with_it() {
        // a beam along x through (3, 2): 1:100, so a millimetre is 0.1 m and the letters 2.5 mm
        // = 0.25 m high; the text stands a millimetre and a letter height above the line
        let (note, lines) = draw_label(&label(), &ty(false, false, true), Some("HEA 200".into()), Some((DVec2::new(3.0, 2.0), Some(DVec2::X))), 100.0, DVec2::ZERO);
        let note = note.expect("a text");
        assert_eq!(note.text, "HEA 200");
        assert!((note.at[0] - 3.0).abs() < 1e-9 && (note.at[1] - (2.0 + 100.0 * (GAP + NOTE_HEIGHT))).abs() < 1e-9, "{:?}", note.at);
        assert!(note.angle.abs() < 1e-9);
        assert!(lines.is_empty());
        // a beam running the other way is read from its foot: the same text, the same turn
        let (back, _) = draw_label(&label(), &ty(false, false, true), Some("HEA 200".into()), Some((DVec2::new(3.0, 2.0), Some(-DVec2::X))), 100.0, DVec2::ZERO);
        assert!(back.unwrap().angle.abs() < 1e-9);
    }

    #[test]
    fn a_moved_label_keeps_its_offset_a_framed_one_has_four_lines_and_a_leader_runs_to_the_element() {
        let mut moved = label();
        moved.offset = [1.0, 0.5];
        moved.leader = Some(true);
        let (note, lines) = draw_label(&moved, &ty(true, false, false), Some("D1".into()), Some((DVec2::new(0.0, 0.0), None)), 100.0, DVec2::ZERO);
        let at = note.unwrap().at;
        assert!((at[0] - 1.0).abs() < 1e-9 && (at[1] - (0.5 + 100.0 * (GAP + 2.0 * NOTE_HEIGHT))).abs() < 1e-9, "{at:?}");
        assert_eq!(lines.len(), 5, "four sides of the frame and the leader");
        assert_eq!(lines[4][1], [0.0, 0.0], "the leader ends on the element");
        // its end pulled off that: it goes along with the element from there
        moved.tip = Some([-0.4, 0.1]);
        let (_, lines) = draw_label(&moved, &ty(true, false, false), Some("D1".into()), Some((DVec2::new(3.0, 2.0), None)), 100.0, DVec2::ZERO);
        assert!((DVec2::from(lines[4][1]) - DVec2::new(2.6, 2.1)).length() < 1e-9, "{:?}", lines[4]);
    }

    #[test]
    fn a_leader_starts_at_the_edge_of_its_frame_and_never_runs_through_the_text() {
        for frame in [Frame::None, Frame::Rectangle, Frame::Rounded, Frame::Circle, Frame::Hexagon] {
            for offset in [[1.5, 0.0], [-1.5, 0.3], [0.0, -2.0], [0.8, 1.2]] {
                let mut moved = label();
                (moved.offset, moved.leader) = (offset, Some(true));
                let ty = LabelType { frame, place: Place::Centre, ..ty(false, false, false) };
                let (note, lines) = draw_label(&moved, &ty, Some("100".into()), Some((DVec2::ZERO, None)), 100.0, DVec2::ZERO);
                let leader = lines.last().expect("a leader");
                assert_eq!(leader[1], [0.0, 0.0], "{frame:?}: on the element");
                let boxed = label_box(&note.unwrap(), &ty, 100.0);
                let (start, half) = ((DVec2::from(leader[0]) - boxed.centre).abs(), if frame == Frame::None { DVec2::new(0.29, 0.1) } else { DVec2::new(0.24, 0.12) });
                assert!(start.x > half.x || start.y > half.y, "{frame:?} {offset:?}: starts {start} from the middle, in the text");
            }
        }
        // on its element: nothing to point at
        let mut here = label();
        here.leader = Some(true);
        let on = LabelType { frame: Frame::Hexagon, place: Place::Centre, ..ty(false, false, false) };
        assert_eq!(draw_label(&here, &on, Some("100".into()), Some((DVec2::ZERO, None)), 100.0, DVec2::ZERO).1.len(), 6);
    }

    #[test]
    fn a_label_whose_element_is_gone_says_what_it_said_with_a_cross_before_it_and_has_no_leader() {
        let mut gone = label();
        gone.leader = Some(true);
        let (note, lines) = draw_label(&gone, &ty(false, true, false), None, None, 100.0, DVec2::new(5.0, 5.0));
        assert_eq!(note.unwrap().text, format!("{GONE}B1"));
        assert!(lines.is_empty());
        // nothing was ever said: nothing is drawn
        let mut never = label();
        never.last.clear();
        assert!(draw_label(&never, &ty(false, false, false), None, None, 100.0, DVec2::ZERO).0.is_none());
    }
}
