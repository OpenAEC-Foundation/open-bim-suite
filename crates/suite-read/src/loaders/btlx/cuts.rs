//! What the processings of a BTLx part take out of its blank.
//!
//! A processing is given on one of the six sides of the blank (`ReferencePlaneID` 1 to 6), each
//! with a corner and axes of its own, the third looking out of the wood. Cut out are oblique cuts
//! at the ends, drillings, pockets with upright sides, and laps, slots and mortises that stand
//! square to their side. What is left is told by name: other processings, other forms of these,
//! and those on a plane the file defines itself.

use super::{child, value, MM};
use bim_core::boolean::difference;
use bim_core::mesh::Mesh;
use bim_core::profile::Profile;
use bim_core::solid::{Axes, Solid};
use glam::{DVec2, DVec3};
use roxmltree::Node;

/// How far a tool sticks out of the wood where it enters or leaves it (metres).
const OVER: f64 = 0.01;
/// The largest value of a processing that is believed (millimetres; the format allows a tenth).
const MOST: f64 = 1e6;
/// What counts as reaching a side of the blank (metres).
const REACH: f64 = 1e-6;

/// A blank in the part's own coordinates (metres): its full size, and what of its length is kept.
pub(super) struct Blank {
    pub size: DVec3,
    pub kept: [f64; 2],
}

impl Blank {
    fn solid(&self) -> Option<Solid> {
        let (from, to) = (DVec3::X * self.kept[0], self.size.with_x(self.kept[1]));
        let middle = (from + to) / 2.0;
        let axes = Axes::new(middle.with_z(0.0), DVec3::X, DVec3::Z).ok()?;
        Solid::extrude(&Profile::rectangle(to.x - from.x, to.y).ok()?, &axes, to.z).ok()
    }

    fn corners(&self) -> impl Iterator<Item = DVec3> + '_ {
        (0..8).map(move |k| DVec3::new(self.kept[k & 1], if k & 2 == 0 { 0.0 } else { self.size.y }, if k & 4 == 0 { 0.0 } else { self.size.z }))
    }
}

/// A side of the blank: its corner, its axes (`z` out of the wood) and its extents along them.
struct Side {
    at: DVec3,
    x: DVec3,
    y: DVec3,
    z: DVec3,
    size: DVec3,
}

impl Side {
    fn of(id: u32, size: DVec3) -> Option<Self> {
        let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
        let (length, height, width) = (size.x, size.y, size.z);
        let side = |at: DVec3, along: DVec3, up: DVec3, extents: [f64; 3]| Self { at, x: along, y: up, z: along.cross(up), size: DVec3::from_array(extents) };
        Some(match id {
            1 => side(DVec3::ZERO, x, z, [length, width, height]),
            2 => side(y * height, x, -y, [length, height, width]),
            3 => side(y * height + z * width, x, -z, [length, width, height]),
            4 => side(z * width, x, y, [length, height, width]),
            5 => side(DVec3::ZERO, z, y, [width, height, length]),
            6 => side(x * length + y * height, z, -y, [width, height, length]),
            _ => return None,
        })
    }

    fn point(&self, p: DVec3) -> DVec3 { self.at + self.x * p.x + self.y * p.y + self.z * p.z }

    /// `outline`, drawn from `at` with its first axis `angle` from the side's, down to `depth`.
    fn sunk(&self, at: DVec2, angle: f64, outline: Vec<DVec2>, depth: f64) -> Option<Solid> {
        if !(depth.is_finite() && depth > REACH) { return None; }
        let depth = if depth > self.size.z - REACH { depth.max(self.size.z) + OVER } else { depth };
        let along = self.x * angle.cos() + self.y * angle.sin();
        let axes = Axes::new(self.point(at.extend(-depth)), along, self.z).ok()?;
        Solid::extrude(&Profile::new(outline, Vec::new()).ok()?, &axes, depth + OVER).ok()
    }
}

fn metres(p: Node, name: &str, default: f64) -> f64 { value(p, name).map_or(default, |v| v * MM) }
fn degrees(p: Node, name: &str, default: f64) -> f64 { value(p, name).unwrap_or(default) }
/// Whether an angle is the one given, which is also what it is when the file says nothing.
fn is(p: Node, name: &str, usual: f64) -> bool { (degrees(p, name, usual) - usual).abs() < 1e-6 }
fn word<'a>(p: Node<'a, '_>, name: &str) -> Option<&'a str> { child(p, name)?.text().map(str::trim) }

/// Whether a processing ends at the face named (`FaceLimitedStart` and so on), as it does unless
/// the file says no.
fn limited(p: Node, face: &str) -> bool {
    child(p, "MachiningLimits").and_then(|m| m.attribute(face).or_else(|| child(m, face)?.text())).map(str::trim) != Some("no")
}

fn rectangle(low: DVec2, high: DVec2) -> Vec<DVec2> {
    vec![low, DVec2::new(high.x, low.y), high, DVec2::new(low.x, high.y)]
}

/// What a processing makes of a blank.
pub(super) enum Cut {
    /// This is taken out.
    Out(Solid),
    /// It takes nothing: a cut along the end that is there already.
    Nothing,
}

/// What processing `p` takes out of `blank`; none when it is of a kind or form not known here.
pub(super) fn cut(p: Node, blank: &Blank) -> Option<Cut> {
    if blank.size.max_element() > MOST * MM || p.children().any(|n| value(p, n.tag_name().name()).is_some_and(|v| v.abs() > MOST)) { return None; }
    let side = Side::of(p.attribute("ReferencePlaneID")?.trim().parse().ok()?, blank.size)?;
    let at = DVec2::new(metres(p, "StartX", 0.0), metres(p, "StartY", 0.0));
    let out = match p.tag_name().name() {
        "JackRafterCut" => return end_cut(p, &side, at, blank),
        "Drilling" => drilling(p, &side, at),
        "Pocket" => pocket(p, &side, at),
        "Lap" => lap(p, &side, at),
        "Slot" => slot(p, &side, at),
        "Mortise" => mortise(p, &side),
        _ => None,
    };
    out.map(Cut::Out)
}

/// A plane cut that trims the part: its line on the side turned `Angle` from the edge on the
/// wood that stays, its face `Inclination` down from the side there.
fn end_cut(p: Node, side: &Side, at: DVec2, blank: &Blank) -> Option<Cut> {
    // (on an end of the part itself "along the part" has no meaning)
    if side.z.x != 0.0 { return None; }
    let keep = match word(p, "Orientation")? { "start" => 1.0, "end" => -1.0, _ => return None };
    let (angle, inclination) = (degrees(p, "Angle", 90.0).to_radians(), degrees(p, "Inclination", 90.0).to_radians());
    // on the side, square to the line and towards the wood that stays
    let inward = side.x * (keep * angle.sin()) - side.y * angle.cos();
    let normal = (inward * inclination.sin() + side.z * inclination.cos()).try_normalize()?;
    let point = side.point(at.extend(-metres(p, "StartDepth", 0.0)));
    let above = |c: DVec3| (c - point).dot(normal);
    let (least, most) = blank.corners().map(above).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, m), d| (l.min(d), m.max(d)));
    if most <= REACH { return None; }
    if least >= -REACH { return Some(Cut::Nothing); }
    let middle = blank.size / 2.0;
    let far = 4.0 * blank.size.length();
    let axes = Axes::new(middle - normal * above(middle), normal.any_orthonormal_vector(), -normal).ok()?;
    Solid::extrude(&Profile::rectangle(far, far).ok()?, &axes, far).ok().map(Cut::Out)
}

/// A hole whose axis lies over the line turned `Angle` from the way back along the edge, and
/// goes `Inclination` down from it. Its depth is that of the middle of its end, square to the side.
fn drilling(p: Node, side: &Side, at: DVec2) -> Option<Solid> {
    let (angle, inclination) = (degrees(p, "Angle", 0.0).to_radians(), degrees(p, "Inclination", 90.0).to_radians());
    let diameter = metres(p, "Diameter", 0.02);
    let down = inclination.sin();
    if down < 1e-3 { return None; }
    let axis = (side.y * angle.sin() - side.x * angle.cos()) * inclination.cos() - side.z * down;
    let through = 2.0 * side.size.length();
    let depth = metres(p, "Depth", 0.05);
    let length = if word(p, "DepthLimited") == Some("no") || (is(p, "Inclination", 90.0) && depth > side.size.z - REACH) { through } else { depth / down };
    if !(length.is_finite() && length > REACH) { return None; }
    // from so far back that its whole mouth is open
    let back = diameter / 2.0 * (inclination.cos() / down).abs() + OVER;
    let axes = Axes::new(side.point(at.extend(0.0)) - axis * back, axis.any_orthonormal_vector(), axis).ok()?;
    Solid::extrude(&Profile::circle(diameter).ok()?, &axes, back + length).ok()
}

/// A pocket with sides square to its floor: the floor is turned about its own axes one after
/// another, and all above it goes.
fn pocket(p: Node, side: &Side, at: DVec2) -> Option<Solid> {
    let upright = ["TiltRefSide", "TiltEndSide", "TiltOppSide", "TiltStartSide"].iter().all(|tilt| is(p, tilt, 90.0));
    let closed = ["FaceLimitedStart", "FaceLimitedEnd", "FaceLimitedFront", "FaceLimitedBack", "FaceLimitedBottom"].iter().all(|face| limited(p, face));
    if !upright || !closed { return None; }
    let [angle, inclination, slope] = ["Angle", "Inclination", "Slope"].map(|name| degrees(p, name, 0.0).to_radians());
    // a floor that is steeper than this is not looked down on
    if inclination.cos() * slope.cos() < 0.1 { return None; }
    let (length, width) = (metres(p, "Length", 0.2), metres(p, "Width", 0.05));
    let inner = degrees(p, "InternalAngle", 90.0).to_radians();
    let (x, y) = (side.x * angle.cos() + side.y * angle.sin(), side.y * angle.cos() - side.x * angle.sin());
    let (x, z) = (x * inclination.cos() - side.z * inclination.sin(), side.z * inclination.cos() + x * inclination.sin());
    let z = z * slope.cos() - y * slope.sin();
    let (run, shift) = (length / inner.sin(), if is(p, "InternalAngle", 90.0) { 0.0 } else { width / inner.tan() });
    let outline = vec![DVec2::ZERO, DVec2::new(run, 0.0), DVec2::new(run + shift, width), DVec2::new(shift, width)];
    let axes = Axes::new(side.point(at.extend(-metres(p, "StartDepth", 0.0))), x, z).ok()?;
    Solid::extrude(&Profile::new(outline, Vec::new()).ok()?, &axes, 2.0 * side.size.length()).ok()
}

/// A lap square to the part. The way it goes from its reference point is that of `Orientation`.
fn lap(p: Node, side: &Side, at: DVec2) -> Option<Solid> {
    let square = is(p, "Angle", 90.0) && is(p, "Inclination", 90.0) && is(p, "Slope", 0.0);
    let led = |parallel: &str, angle: &str| word(p, parallel) != Some("no") || is(p, angle, 90.0);
    if !square || !led("LeadAngleParallel", "LeadAngle") || !led("LeadInclinationParallel", "LeadInclination") { return None; }
    let (length, width) = (metres(p, "Length", 0.2), metres(p, "Width", 0.05));
    if length <= REACH || width <= REACH { return None; }
    let from = match word(p, "Orientation")? { "start" => at.x, "end" => at.x - length, _ => return None };
    let (mut low, mut high) = (DVec2::new(from, at.y), DVec2::new(from + length, at.y + width));
    // clear of the wood where it runs on or ends at an edge
    if !limited(p, "FaceLimitedStart") || low.x.abs() < REACH { low.x = low.x.min(0.0) - OVER; }
    if !limited(p, "FaceLimitedFront") || low.y.abs() < REACH { low.y = low.y.min(0.0) - OVER; }
    if !limited(p, "FaceLimitedEnd") || (high.x - side.size.x).abs() < REACH { high.x = high.x.max(side.size.x) + OVER; }
    if !limited(p, "FaceLimitedBack") || (high.y - side.size.y).abs() < REACH { high.y = high.y.max(side.size.y) + OVER; }
    let depth = if limited(p, "FaceLimitedBottom") { metres(p, "Depth", 0.04) } else { side.size.z };
    side.sunk(DVec2::ZERO, 0.0, rectangle(low, high), depth)
}

/// A slot straight down from the side, with its line in its middle.
fn slot(p: Node, side: &Side, at: DVec2) -> Option<Solid> {
    let square = ["Inclination", "AngleRefPoint", "AngleOppPoint"].iter().all(|angle| is(p, angle, 90.0)) && is(p, "AddAngleOppPoint", 0.0) && is(p, "StartDepth", 0.0);
    let closed = ["FaceLimitedStart", "FaceLimitedEnd", "FaceLimitedFront", "FaceLimitedBack", "FaceLimitedBottom"].iter().all(|face| limited(p, face));
    if !square || !closed || word(p, "Orientation") == Some("end") { return None; }
    let half = metres(p, "Thickness", 0.01) / 2.0;
    let outline = rectangle(DVec2::new(0.0, -half), DVec2::new(metres(p, "Length", 0.2), half));
    side.sunk(at, degrees(p, "Angle", 0.0).to_radians(), outline, metres(p, "Depth", 0.01))
}

/// A mortise straight down from the side, from the middle of its short end. A form left to the
/// machine has square corners here.
fn mortise(p: Node, side: &Side) -> Option<Solid> {
    let whole = ["LengthLimitedTop", "LengthLimitedBottom"].iter().all(|end| word(p, end) != Some("no"));
    if !whole || !is(p, "Inclination", 90.0) || !is(p, "Slope", 90.0) { return None; }
    let at = DVec2::new(metres(p, "StartX", 0.0), metres(p, "StartY", 0.05));
    let (length, half) = (metres(p, "Length", 0.08), metres(p, "Width", 0.04) / 2.0);
    let radius = match word(p, "Shape") {
        Some("round") => half,
        Some("radius") => metres(p, "ShapeRadius", 0.02),
        _ => 0.0,
    }.min(half).min(length / 2.0);
    let outline = if radius <= REACH { rectangle(DVec2::new(0.0, -half), DVec2::new(length, half)) } else { rounded(length, half, radius) };
    side.sunk(at, degrees(p, "Angle", 0.0).to_radians(), outline, metres(p, "StartDepth", 0.0) + metres(p, "Depth", 0.04))
}

/// A rectangle from zero to `length` and `half` to both sides, its corners rounded.
fn rounded(length: f64, half: f64, radius: f64) -> Vec<DVec2> {
    const STEPS: usize = 8;
    let (near, far, up) = (radius, length - radius, half - radius);
    let mut outline: Vec<DVec2> = Vec::new();
    for (k, middle) in [DVec2::new(near, -up), DVec2::new(far, -up), DVec2::new(far, up), DVec2::new(near, up)].into_iter().enumerate() {
        for step in 0..=STEPS {
            let turn = (k as f64 + 2.0 + step as f64 / STEPS as f64) * std::f64::consts::FRAC_PI_2;
            let p = middle + DVec2::from_angle(turn) * radius;
            if outline.last().is_none_or(|last| last.distance(p) > REACH) { outline.push(p); }
        }
    }
    if outline.len() > 1 && outline[0].distance(outline[outline.len() - 1]) <= REACH { outline.pop(); }
    outline
}

/// The triangles (in millimetres) of `blank` with `tools` taken out, and which of them were not:
/// those that cannot be, and those that would leave nothing. None when all failed.
pub(super) fn carved(blank: &Blank, tools: &[Solid]) -> Option<(super::Body, Vec<usize>)> {
    let whole = blank.solid()?;
    let (mut left, mut failed) = (whole.clone(), Vec::new());
    match difference(&whole, tools) {
        Ok(solid) => left = solid,
        // one after another, so that one that fails does not take the others with it
        Err(_) => for (k, tool) in tools.iter().enumerate() {
            match difference(&left, std::slice::from_ref(tool)) { Ok(solid) => left = solid, Err(_) => failed.push(k) }
        },
    }
    if failed.len() == tools.len() { return None; }
    let mesh = Mesh::of(&left).ok()?;
    let body = mesh.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|k| mesh.positions[k as usize] / MM)).collect();
    Some((body, failed))
}

#[cfg(test)]
mod tests;
