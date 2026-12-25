//! The sun of the 3D view: where it stands at a day and a time over a place on earth, and the
//! view from the sun its shadows are drawn from.

use crate::model::Bounds;
use glam::{DMat4, DVec3, DVec4, Mat4, Vec3};
use serde::{Deserialize, Serialize};

/// Where a model lies that does not say so: the middle of the Netherlands (degrees).
pub const PLACE: (f64, f64) = (52.156, 5.388);

/// The moment the sun of the 3D view shows, and whether its shadows are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sun {
    pub on: bool,
    /// The day of a year of 365 days, from 1.
    pub day: u16,
    /// The time on the clock, in minutes from midnight.
    pub minutes: u16,
}

impl Default for Sun {
    /// The 21st of June, two o'clock.
    fn default() -> Self {
        Self { on: false, day: 172, minutes: 14 * 60 }
    }
}

const MONTHS: [u16; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

impl Sun {
    /// Its day as a month (from 0) and a day of that month (from 1).
    pub fn date(self) -> (usize, u16) {
        let mut left = self.day.clamp(1, 365);
        for (month, days) in MONTHS.into_iter().enumerate() {
            if left <= days {
                return (month, left);
            }
            left -= days;
        }
        (11, 31)
    }

    /// How far (hours) the clock runs ahead of universal time: in Central Europe one hour, two
    /// from the end of March to the end of October; elsewhere by the longitude, without summer time.
    fn zone(self, (lat, lon): (f64, f64)) -> f64 {
        if (35.0..72.0).contains(&lat) && (2.5..24.0).contains(&lon) {
            return if (88..298).contains(&self.day) { 2.0 } else { 1.0 };
        }
        (lon / 15.0).round()
    }

    /// Towards the sun, as seen at `place` (latitude, longitude in degrees): x east, y north,
    /// z up, of length 1. Below the horizon z is negative. Good to about half a degree.
    pub fn over(self, place: (f64, f64)) -> DVec3 {
        let hour = f64::from(self.minutes) / 60.0 - self.zone(place);
        let year = std::f64::consts::TAU / 365.0 * (f64::from(self.day) - 1.0 + (hour - 12.0) / 24.0);
        // the equation of time (minutes) and the declination
        let late = 229.18 * (0.000075 + 0.001868 * year.cos() - 0.032077 * year.sin() - 0.014615 * (2.0 * year).cos() - 0.040849 * (2.0 * year).sin());
        let dec = 0.006918 - 0.399912 * year.cos() + 0.070257 * year.sin() - 0.006758 * (2.0 * year).cos() + 0.000907 * (2.0 * year).sin() - 0.002697 * (3.0 * year).cos() + 0.00148 * (3.0 * year).sin();
        // the hour angle: zero when it stands highest, growing towards the west
        let turned = ((hour * 60.0 + late + 4.0 * place.1) / 4.0 - 180.0).to_radians();
        let lat = place.0.to_radians();
        DVec3::new(-dec.cos() * turned.sin(), dec.sin() * lat.cos() - dec.cos() * lat.sin() * turned.cos(), dec.sin() * lat.sin() + dec.cos() * lat.cos() * turned.cos())
    }
}

/// The view from the sun: a parallel one, square, over what of the model the frame shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub view_proj: Mat4,
    /// The size of its square and how deep it looks (metres).
    pub size: f32,
    pub depth: f32,
}

/// The height of the ground a model in `bounds` throws its shadow on: the project's zero, or the
/// bottom of a model that hangs over it or lies under it.
pub fn ground(bounds: &Bounds) -> f32 {
    if (bounds.min[2] - 0.5..=bounds.max[2]).contains(&0.0) { 0.0 } else { bounds.min[2] }
}

/// The corners of a box, numbered so that two along an edge differ by one bit.
fn corners(lo: DVec3, hi: DVec3) -> [DVec3; 8] {
    std::array::from_fn(|k| DVec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z }))
}

/// The two ends of what a line of 0..1 keeps where every one of `sides` (its value at 0 and at
/// 1) is not negative.
fn kept(sides: impl IntoIterator<Item = (f64, f64)>) -> Option<(f64, f64)> {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (a, b) in sides {
        match (a >= 0.0, b >= 0.0) {
            (true, true) => {}
            (false, false) => return None,
            (false, true) => from = from.max(a / (a - b)),
            (true, false) => to = to.min(a / (a - b)),
        }
    }
    (from <= to).then_some((from, to))
}

/// The corners of what of the box `lo`..`hi` lies in the frame that `seen` shows.
fn in_frame(lo: DVec3, hi: DVec3, seen: DMat4) -> Vec<DVec3> {
    let edges = || (0..8usize).flat_map(|k| [1usize, 2, 4].into_iter().filter(move |bit| k & bit == 0).map(move |bit| (k, k | bit)));
    let model = corners(lo, hi);
    let back = seen.inverse();
    let frame = corners(DVec3::new(-1.0, -1.0, 0.0), DVec3::ONE).map(|c| back * DVec4::new(c.x, c.y, c.z, 1.0)).map(|h| h.truncate() / h.w);
    let mut out = Vec::new();
    for (i, j) in edges() {
        // an edge of the box, cut by the sides of the frame
        let (a, b) = (seen * model[i].extend(1.0), seen * model[j].extend(1.0));
        let sides = |p: DVec4| [p.w + p.x, p.w - p.x, p.w + p.y, p.w - p.y, p.z, p.w - p.z];
        if let Some((from, to)) = kept(sides(a).into_iter().zip(sides(b))) {
            out.extend([model[i].lerp(model[j], from), model[i].lerp(model[j], to)]);
        }
        // an edge of the frame, cut by the sides of the box
        let (a, b) = (frame[i], frame[j]);
        let sides = |p: DVec3| [p.x - lo.x, hi.x - p.x, p.y - lo.y, hi.y - p.y, p.z - lo.z, hi.z - p.z];
        if let Some((from, to)) = kept(sides(a).into_iter().zip(sides(b))) {
            out.extend([a.lerp(b, from), a.lerp(b, to)]);
        }
    }
    out.retain(|p| p.is_finite());
    out
}

/// The view from the sun, that stands towards `sun`, on a model in `bounds`, for a frame seen
/// by `seen` (its projection times its view) and drawn in `texels` by `texels`. Its size and
/// place change in steps, so the edges of the shadows stand still while the view moves.
pub fn light(sun: Vec3, bounds: &Bounds, seen: Mat4, texels: u32) -> Light {
    let to = sun.as_dvec3().normalize_or(DVec3::Z);
    let right = if to.z.abs() > 0.999 { DVec3::X } else { DVec3::Z.cross(to).normalize() };
    let up = to.cross(right);
    let span = |points: &[DVec3], along: DVec3| points.iter().map(|p| p.dot(along)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let (lo, hi) = (Vec3::from_array(bounds.min).as_dvec3(), Vec3::from_array(bounds.max).as_dvec3());
    let model = corners(lo, hi);
    // the model with the ground its shadow falls on: what of that is in the frame counts, or all
    // of the model when that is nothing
    let floor = f64::from(ground(bounds));
    let thrown = model.iter().filter(|p| p.z > floor && to.z > 0.02).map(|p| *p - to * ((p.z - floor) / to.z));
    let (low, high) = thrown.fold((lo, hi), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let frame = in_frame(low, high, seen.as_dmat4());
    let within = |along: DVec3| {
        let (of_model, of_frame) = (span(&model, along), span(&frame, along));
        let both = (of_model.0.max(of_frame.0), of_model.1.min(of_frame.1));
        if both.0 < both.1 { both } else { of_model }
    };
    let (x, y) = (within(right), within(up));
    let size = (x.1 - x.0).max(y.1 - y.0).max(0.1);
    let size = 2f64.powf((size.log2() * 4.0).ceil() / 4.0) * (1.0 + 2.0 / f64::from(texels));
    let texel = size / f64::from(texels);
    let from = |(a, b): (f64, f64)| (((a + b - size) / 2.0) / texel).floor() * texel;
    let (x, y) = (from(x), from(y));
    let (deep, near) = span(&model, to);
    let (near, depth) = (near + 0.5, near - deep + 1.0);
    let row = |axis: DVec3, scale: f64, at: f64| DVec4::new(axis.x * scale, axis.y * scale, axis.z * scale, at);
    let rows = DMat4::from_cols(row(right, 2.0 / size, -2.0 * x / size - 1.0), row(up, 2.0 / size, -2.0 * y / size - 1.0), row(-to, 1.0 / depth, near / depth), DVec4::W);
    Light { view_proj: rows.transpose().as_mat4(), size: size as f32, depth: depth as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn height(sun: DVec3) -> f64 {
        sun.z.asin().to_degrees()
    }

    /// From north, clockwise.
    fn bearing(sun: DVec3) -> f64 {
        sun.x.atan2(sun.y).to_degrees().rem_euclid(360.0)
    }

    #[test]
    fn the_sun_stands_where_it_does_over_the_netherlands() {
        let at = |day, hour: f64| Sun { on: true, day, minutes: (hour * 60.0) as u16 }.over(PLACE);
        // highest around twenty to two in summer, in the south
        let noon = at(172, 13.67);
        assert!((height(noon) - 61.3).abs() < 0.5 && (bearing(noon) - 180.0).abs() < 1.0, "{} {}", height(noon), bearing(noon));
        // in winter low, and highest at about twenty to one
        let winter = at(355, 12.61);
        assert!((height(winter) - 14.4).abs() < 0.5 && (bearing(winter) - 180.0).abs() < 1.0, "{} {}", height(winter), bearing(winter));
        // in the morning in the east, in the evening in the west, at night under the horizon
        assert!((70.0..100.0).contains(&bearing(at(172, 8.0))));
        assert!((265.0..295.0).contains(&bearing(at(172, 19.0))));
        assert!(at(172, 2.0).z < 0.0 && at(355, 18.0).z < 0.0);
        assert!((at(80, 10.0).length() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_day_of_the_year_is_a_date() {
        let date = |day| Sun { day, ..Sun::default() }.date();
        assert_eq!([date(1), date(31), date(32), date(172), date(355), date(365)], [(0, 1), (0, 31), (1, 1), (5, 21), (11, 21), (11, 31)]);
    }

    #[test]
    fn the_light_holds_the_model_in_sight_with_what_is_nearest_the_sun_first() {
        let bounds = Bounds { min: [0.0, 0.0, 0.0], max: [20.0, 10.0, 6.0] };
        let sun = Vec3::new(0.5, -0.5, 0.7).normalize();
        let seen = Mat4::orthographic_rh(-50.0, 50.0, -50.0, 50.0, -100.0, 100.0);
        let light = light(sun, &bounds, seen, 2048);
        for k in 0..8 {
            let p = Vec3::new([0.0, 20.0][k & 1], [0.0, 10.0][k >> 1 & 1], [0.0, 6.0][k >> 2 & 1]);
            let at = light.view_proj.project_point3(p);
            assert!(at.x.abs() <= 1.0 && at.y.abs() <= 1.0 && (0.0..=1.0).contains(&at.z), "{p} at {at}");
        }
        // along the sun: the same place, the higher point nearer
        let (low, high) = (Vec3::new(5.0, 5.0, 1.0), Vec3::new(5.0, 5.0, 1.0) + sun * 3.0);
        let (a, b) = (light.view_proj.project_point3(low), light.view_proj.project_point3(high));
        assert!((a.truncate() - b.truncate()).length() < 1e-4 && b.z < a.z && ((a.z - b.z) * light.depth - 3.0).abs() < 1e-3);
        // zoomed in on a corner, the light looks at that alone, and stands still for a small step
        let near = |x: f32| super::light(sun, &bounds, Mat4::orthographic_rh(x, x + 2.0, 0.0, 2.0, -100.0, 100.0), 2048);
        assert!(near(1.0).size < light.size);
        assert_eq!(near(1.0).size, near(1.01).size);
    }
}
