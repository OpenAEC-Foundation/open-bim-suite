//! The suite's own signs: how a fitting is drawn on a floor plan, seen from above, and in an
//! elevation, from its front and from its side, at its usual size. They stand beside the 2D components of [`crate::component`] and are used as those
//! are: placed on a view, or named by an object type as what a plan draws of it
//! ([`crate::object::ObjectType::plan_component`]). The generic fittings of the starter library
//! are drawn by them.
//!
//! A sign on a plan lies as its object does: its back, which stands to the wall, is at the top.
//! One of a side stands on its foot, its front at the left.

use crate::component::{Arc, Component, Drawing, Item, Series};
use crate::material::Names;
use std::sync::OnceLock;

/// The name of their series, and where they come from.
pub const NAME: &str = "Open BIM Suite";

/// The ids name them in Dutch and in English, so either word finds them.
pub const TOILET: &str = "sign-toilet-wc";
pub const BASIN: &str = "sign-wastafel-basin";
pub const SHOWER: &str = "sign-douche-shower";
pub const BATH: &str = "sign-ligbad-bath";
pub const SINK: &str = "sign-spoelbak-sink";
/// What the id of a sign has after it, seen from its front and from its side.
pub const FRONT: &str = "-voor-front";
pub const SIDE: &str = "-zij-side";

struct Signs {
    /// Those of a floor plan, and those of an elevation.
    series: [Series; 2],
    /// The drawings of each, one after the other.
    drawings: Vec<Drawing>,
}

/// A run of points.
fn line(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    points.to_vec()
}

/// A rectangle from `lo` to `hi`.
fn rectangle(lo: [f64; 2], hi: [f64; 2]) -> Vec<[f64; 2]> {
    vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]], lo]
}

/// A rectangle from `lo` to `hi` with its corners rounded with `radius`.
fn rounded(lo: [f64; 2], hi: [f64; 2], radius: f64) -> Drawing {
    let (l, b, r, t) = (lo[0] + radius, lo[1] + radius, hi[0] - radius, hi[1] - radius);
    let lines = [[[l, lo[1]], [r, lo[1]]], [[hi[0], b], [hi[0], t]], [[r, hi[1]], [l, hi[1]]], [[lo[0], t], [lo[0], b]]];
    Drawing {
        lines: lines.iter().filter(|l| l[0] != l[1]).map(|l| line(l)).collect(),
        arcs: vec![arc([r, b], radius, 270.0, 0.0), arc([r, t], radius, 0.0, 90.0), arc([l, t], radius, 90.0, 180.0), arc([l, b], radius, 180.0, 270.0)],
        ..Drawing::default()
    }
}

fn arc(centre: [f64; 2], radius: f64, from: f64, to: f64) -> Arc {
    Arc { centre, radius, from, to }
}

fn circle(centre: [f64; 2], radius: f64) -> Arc {
    arc(centre, radius, 0.0, 360.0)
}

fn all(parts: Vec<Drawing>) -> Drawing {
    let mut whole = Drawing::default();
    for part in parts {
        whole.lines.extend(part.lines);
        whole.arcs.extend(part.arcs);
        whole.hatch.extend(part.hatch);
        whole.fills.extend(part.fills);
    }
    whole
}

fn of(lines: Vec<Vec<[f64; 2]>>, arcs: Vec<Arc>) -> Drawing {
    Drawing { lines, arcs, ..Drawing::default() }
}

/// A cistern against the wall and the bowl before it, with its opening.
fn toilet() -> Drawing {
    of(
        vec![rectangle([0.0, 400.0], [400.0, 550.0]), line(&[[20.0, 400.0], [20.0, 180.0]]), line(&[[380.0, 180.0], [380.0, 400.0]]), line(&[[80.0, 250.0], [80.0, 190.0]]), line(&[[320.0, 190.0], [320.0, 250.0]])],
        vec![arc([200.0, 180.0], 180.0, 180.0, 0.0), arc([200.0, 190.0], 120.0, 180.0, 0.0), arc([200.0, 250.0], 120.0, 0.0, 180.0)],
    )
}

/// A basin with rounded corners at its front, its bowl, its waste and its tap.
fn basin() -> Drawing {
    let edge = of(vec![line(&[[0.0, 100.0], [0.0, 450.0], [600.0, 450.0], [600.0, 100.0]]), line(&[[100.0, 0.0], [500.0, 0.0]])], vec![arc([500.0, 100.0], 100.0, 270.0, 0.0), arc([100.0, 100.0], 100.0, 180.0, 270.0)]);
    all(vec![edge, rounded([70.0, 60.0], [530.0, 330.0], 130.0), of(vec![rectangle([285.0, 280.0], [315.0, 410.0])], vec![circle([300.0, 200.0], 20.0)])])
}

/// The tray, falling to its waste.
fn shower() -> Drawing {
    let (side, middle, waste) = (900.0, 450.0, 45.0);
    let near = waste * std::f64::consts::FRAC_1_SQRT_2;
    let falls = [[0.0, 0.0], [side, 0.0], [side, side], [0.0, side]].map(|corner: [f64; 2]| line(&[corner, corner.map(|v| if v < middle { middle - near } else { middle + near })]));
    of(std::iter::once(rectangle([0.0, 0.0], [side, side])).chain(falls).collect(), vec![circle([middle, middle], waste)])
}

/// The bath with its long side to the wall, its waste at its right end.
fn bath() -> Drawing {
    all(vec![of(vec![rectangle([0.0, 0.0], [1700.0, 750.0])], vec![circle([1500.0, 375.0], 25.0)]), rounded([70.0, 80.0], [1630.0, 670.0], 200.0)])
}

/// A sink in a worktop with its drainer to the left.
fn sink() -> Drawing {
    let ribs = (0..5).map(|k| 110.0 + 70.0 * f64::from(k)).map(|y| line(&[[60.0, y], [390.0, y]])).collect();
    all(vec![of(vec![rectangle([0.0, 0.0], [900.0, 500.0]), rectangle([635.0, 390.0], [665.0, 480.0])], vec![circle([650.0, 240.0], 40.0)]), rounded([450.0, 60.0], [850.0, 420.0], 50.0), of(ribs, Vec::new())])
}

/// The bowl on its foot under the seat, from the front and from the side.
fn toilet_sides() -> [Drawing; 2] {
    let front = vec![rectangle([0.0, 360.0], [400.0, 400.0]), line(&[[20.0, 360.0], [50.0, 230.0], [110.0, 60.0]]), line(&[[290.0, 60.0], [350.0, 230.0], [380.0, 360.0]]), rectangle([90.0, 0.0], [310.0, 60.0])];
    let side = vec![rectangle([0.0, 360.0], [550.0, 400.0]), line(&[[20.0, 360.0], [70.0, 230.0], [200.0, 60.0]]), line(&[[530.0, 60.0], [530.0, 360.0]]), rectangle([180.0, 0.0], [550.0, 60.0])];
    [of(front, Vec::new()), of(side, Vec::new())]
}

/// The rim and the bowl under it, which runs up to the wall.
fn basin_sides() -> [Drawing; 2] {
    let front = vec![rectangle([0.0, 150.0], [600.0, 200.0]), line(&[[40.0, 150.0], [90.0, 50.0], [180.0, 0.0], [420.0, 0.0], [510.0, 50.0], [560.0, 150.0]])];
    let side = vec![rectangle([0.0, 150.0], [450.0, 200.0]), line(&[[30.0, 150.0], [90.0, 50.0], [200.0, 0.0], [450.0, 0.0], [450.0, 150.0]])];
    [of(front, Vec::new()), of(side, Vec::new())]
}

/// The tray, and the rail with the mixer and the head on the wall.
fn shower_sides() -> [Drawing; 2] {
    let tray = || rectangle([0.0, 0.0], [900.0, 40.0]);
    let front = vec![tray(), rectangle([375.0, 1080.0], [525.0, 1120.0]), line(&[[450.0, 1120.0], [450.0, 2060.0]]), rectangle([350.0, 2060.0], [550.0, 2100.0])];
    let side = vec![tray(), rectangle([840.0, 1080.0], [900.0, 1120.0]), line(&[[870.0, 1120.0], [870.0, 2080.0], [680.0, 2080.0]]), rectangle([480.0, 2060.0], [680.0, 2100.0])];
    [of(front, Vec::new()), of(side, Vec::new())]
}

fn signs() -> &'static Signs {
    static SIGNS: OnceLock<Signs> = OnceLock::new();
    SIGNS.get_or_init(|| {
        let made = [(TOILET, "Toilet", toilet()), (BASIN, "Basin", basin()), (SHOWER, "Shower", shower()), (BATH, "Bath", bath()), (SINK, "Sink", sink())];
        let sides = [(TOILET, "Toilet", toilet_sides()), (BASIN, "Basin", basin_sides()), (SHOWER, "Shower", shower_sides())];
        let mut drawings = Vec::new();
        let mut component = |id: String, name: String, drawing: Drawing| {
            let component = Component { id, name, size: drawing.size(), dxf: String::new() };
            drawings.push(drawing);
            component
        };
        let plan = made.into_iter().map(|(id, name, drawing)| component(id.into(), name.into(), drawing)).collect();
        let elevation = sides.into_iter().flat_map(|(id, name, [front, side])| [(format!("{id}{FRONT}"), format!("{name}, front"), front), (format!("{id}{SIDE}"), format!("{name}, side"), side)])
            .map(|(id, name, drawing)| component(id, name, drawing)).collect();
        let series = |names: Names, components: Vec<Component>| Series {
            name: NAME.into(),
            names,
            class: "IfcSanitaryTerminal".into(),
            predefined: "NOTDEFINED".into(),
            nlsfb: "74".into(),
            standard: String::new(),
            components,
        };
        let series = [
            series(Names::new("Sanitair (plattegrond)", "Sanitary fittings (plan)", "Sanitärobjekte (Grundriss)", "Appareils sanitaires (plan)"), plan),
            series(Names::new("Sanitair (aanzicht)", "Sanitary fittings (elevation)", "Sanitärobjekte (Ansicht)", "Appareils sanitaires (élévation)"), elevation),
        ];
        Signs { series, drawings }
    })
}

/// Every sign, with their series.
pub fn items() -> impl Iterator<Item = Item<'static>> {
    signs().series.iter().flat_map(|series| series.components.iter().map(move |component| Item { series, component }))
}

/// The drawing of the sign `id`.
pub fn drawing(id: &str) -> Option<&'static Drawing> {
    let at = items().position(|item| item.component.id == id)?;
    signs().drawings.get(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sign_is_drawn_within_its_size_with_its_corner_at_the_origin() {
        assert_eq!(items().count(), 11);
        for item in items() {
            let id = item.component.id.as_str();
            let points: Vec<[f64; 2]> = crate::component::drawing(id).expect("its drawing").runs(5.0).into_iter().flatten().collect();
            for axis in 0..2 {
                let (lo, hi) = points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p[axis]), hi.max(p[axis])));
                assert!(lo.abs() < 0.5 && (hi - item.component.size[axis]).abs() < 0.5, "{id}: {lo} to {hi}, {:?}", item.component.size);
            }
            assert_eq!(crate::component::item(id), Some(item));
            assert_eq!(item.source(), NAME);
            assert!(crate::component::items().all(|c| c.component.id != id));
        }
    }

    #[test]
    fn a_fitting_of_the_starter_library_has_a_sign_of_its_own_size() {
        let types = crate::object::starter();
        let mut drawn = 0;
        for t in &types {
            let Some(sign) = t.plan_component.as_deref() else { continue };
            let size = crate::component::item(sign).expect("a sign there is").component.size;
            assert!((size[0] / 1000.0 - t.size[0]).abs() < 1e-6 && (size[1] / 1000.0 - t.size[1]).abs() < 1e-6, "{}: {size:?}", t.id);
            // seen from a side as wide as it is there, and as high
            for (face, wide) in [(crate::object::Face::Front, t.size[0]), (crate::object::Face::Side, t.size[1])] {
                let id = t.face_component_at(face, crate::detail::Detail::D350).expect("a sign of that side");
                let size = crate::component::item(id).expect("a sign there is").component.size;
                assert!((size[0] / 1000.0 - wide).abs() < 1e-6 && (size[1] / 1000.0 - t.size[2]).abs() < 1e-6, "{id}: {size:?}");
            }
            assert_eq!(t.face_component_at(crate::object::Face::Back, crate::detail::Detail::D350), None);
            drawn += 1;
        }
        assert_eq!(drawn, 3);
    }
}
