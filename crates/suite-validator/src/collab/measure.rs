//! Rules on one element: how much it holds, how large its surface is, how high it stands. A
//! test of this kind takes the elements of its first side and keeps those outside the bounds
//! it names.

use super::clash::{inside, BoxIndex, Solid};

pub use crate::app::kinds::validator::rules::Measure;

#[easy_ext::ext(MeasureExt)]
pub impl Measure {
    /// What it is measured in.
    fn unit(self) -> &'static str {
        match self {
            Measure::Volume => "m³",
            Measure::Area => "m²",
            Measure::Height => "m",
            Measure::Count => "",
        }
    }

    /// The measure of an element: the volume its closed mesh holds (m³), the area of all its
    /// faces (m²), or the height of its box (m). A count is of the elements, not of one.
    fn of(self, solid: &Solid) -> f32 {
        match self {
            Measure::Volume => volume(solid),
            Measure::Area => area(solid),
            Measure::Height => solid.max.z - solid.min.z,
            Measure::Count => 1.0,
        }
    }
}

/// The volume a closed mesh holds, whichever way its triangles face: the sum of the signed
/// volumes of the tetrahedra they make with the middle of the box.
pub fn volume(solid: &Solid) -> f32 {
    let origin = (solid.min + solid.max) / 2.0;
    let sum: f64 = solid.triangles.iter().map(|t| f64::from((t[0] - origin).dot((t[1] - origin).cross(t[2] - origin)))).sum();
    (sum / 6.0).abs() as f32
}

/// The area of all the faces of a mesh.
pub fn area(solid: &Solid) -> f32 {
    let sum: f64 = solid.triangles.iter().map(|t| f64::from((t[1] - t[0]).cross(t[2] - t[0]).length())).sum();
    (sum / 2.0) as f32
}

/// What each element of `first` holds of the elements of `second`: how many have their middle
/// (the middle of their box) inside it, or the sum of their volume, area or height. `apart`
/// names the pairs that do not count (an element is not inside itself).
pub fn held(first: &[Solid], second: &[Solid], measure: Measure, apart: &dyn Fn(usize, usize) -> bool) -> Vec<f32> {
    let index = BoxIndex::new(second);
    first
        .iter()
        .enumerate()
        .map(|(i, room)| {
            index
                .near(second, room, 0.0, 0)
                .into_iter()
                .filter(|&j| !apart(i, j) && inside((second[j].min + second[j].max) / 2.0, room))
                .map(|j| if measure == Measure::Count { 1.0 } else { measure.of(&second[j]) })
                .sum()
        })
        .collect()
}

/// Whether a value lies outside the bounds: under `min` when that is asked (above 0), over
/// `max` when that is asked.
pub fn outside(value: f32, min: f32, max: f32) -> bool {
    (min > 0.0 && value < min - 1e-6) || (max > 0.0 && value > max + 1e-6)
}

/// A value measured of an element, in words: `0.020 m³`, `2.5 m`.
pub fn value_text(measure: Measure, value: f32) -> String {
    match measure {
        Measure::Volume => format!("{value:.3} m³"),
        Measure::Area => format!("{value:.2} m²"),
        Measure::Height => format!("{value:.2} m"),
        Measure::Count => format!("{value:.0}"),
    }
}

/// What a measure is called: the volume, the area, the height, the number.
pub fn measure_name(measure: Measure, dutch: bool) -> &'static str {
    match (measure, dutch) {
        (Measure::Volume, true) => "inhoud",
        (Measure::Volume, false) => "volume",
        (Measure::Area, true) => "oppervlak",
        (Measure::Area, false) => "area",
        (Measure::Height, true) => "hoogte",
        (Measure::Height, false) => "height",
        (Measure::Count, true) => "aantal",
        (Measure::Count, false) => "count",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collab::clash::Solid;
    use glam::Vec3;

    /// A box of the sizes given, its corner at the point given, as twelve triangles.
    fn block(at: [f32; 3], size: [f32; 3]) -> Solid {
        let (lo, hi) = (Vec3::from(at), Vec3::from(at) + Vec3::from(size));
        let p = |i: usize| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
        let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        Solid::new(quads.iter().flat_map(|q| [[p(q[0]), p(q[1]), p(q[2])], [p(q[0]), p(q[2]), p(q[3])]]).collect()).unwrap()
    }

    #[test]
    fn a_box_of_two_by_three_by_four_holds_24_and_has_52_of_surface_and_stands_4_high() {
        // far from the origin too: the volume does not depend on where it stands
        for at in [[0.0, 0.0, 0.0], [120.5, -80.0, 33.0]] {
            let b = block(at, [2.0, 3.0, 4.0]);
            assert!((Measure::Volume.of(&b) - 24.0).abs() < 1e-3, "{}", Measure::Volume.of(&b));
            assert!((Measure::Area.of(&b) - 52.0).abs() < 1e-3, "{}", Measure::Area.of(&b));
            assert!((Measure::Height.of(&b) - 4.0).abs() < 1e-4);
        }
    }


    #[test]
    fn a_room_holds_the_detectors_with_their_middle_in_it() {
        let room = |x: f32| block([x, 0.0, 0.0], [4.0, 4.0, 3.0]);
        // two rooms side by side; three detectors in the first, one in the second, one outside both, and one on the wall between
        let rooms = [room(0.0), room(4.0)];
        let detector = |x: f32, y: f32, z: f32| block([x - 0.05, y - 0.05, z - 0.05], [0.1, 0.1, 0.1]);
        let detectors = [detector(1.0, 1.0, 2.9), detector(2.0, 3.0, 2.9), detector(3.9, 0.5, 2.9), detector(6.0, 2.0, 2.9), detector(9.0, 2.0, 2.9), detector(1.0, 1.0, 3.6)];
        assert_eq!(held(&rooms, &detectors, Measure::Count, &|_, _| false), [3.0, 1.0]);
        // their volume: 0.1 m each
        let sum = held(&rooms, &detectors, Measure::Volume, &|_, _| false);
        assert!((sum[0] - 0.003).abs() < 1e-6 && (sum[1] - 0.001).abs() < 1e-6, "{sum:?}");
        // one that is left out does not count
        assert_eq!(held(&rooms, &detectors, Measure::Count, &|i, j| i == 0 && j == 0), [2.0, 1.0]);
    }
    #[test]
    fn the_volume_does_not_depend_on_the_way_the_triangles_face() {
        let mut inside_out = block([0.0, 0.0, 0.0], [1.0, 2.0, 3.0]);
        for t in std::sync::Arc::make_mut(&mut inside_out.triangles) {
            t.swap(1, 2);
        }
        assert!((volume(&inside_out) - 6.0).abs() < 1e-4);
    }

    #[test]
    fn a_value_is_outside_when_under_the_least_or_over_the_most_asked() {
        // 0 asks nothing
        assert!(!outside(5.0, 0.0, 0.0));
        assert!(outside(0.9, 1.0, 0.0) && !outside(1.0, 1.0, 0.0));
        assert!(outside(2.1, 0.0, 2.0) && !outside(2.0, 0.0, 2.0));
        assert!(!outside(1.5, 1.0, 2.0) && outside(0.5, 1.0, 2.0) && outside(2.5, 1.0, 2.0));
    }
}
