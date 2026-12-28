//! The suite's own plan signs: how a fitting is drawn on a floor plan, seen from above, at its
//! usual size. They stand beside the 2D components of [`crate::component`] and are used as those
//! are: placed on a view, or named by an object type as what a plan draws of it
//! ([`crate::object::ObjectType::plan_component`]). The generic fittings of the starter library
//! are drawn by them.
//!
//! A sign lies as its object does: its back, which stands to the wall, is at the top.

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

struct Signs {
    series: Series,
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
    }
    whole
}

fn of(lines: Vec<Vec<[f64; 2]>>, arcs: Vec<Arc>) -> Drawing {
    Drawing { lines, arcs }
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

fn signs() -> &'static Signs {
    static SIGNS: OnceLock<Signs> = OnceLock::new();
    SIGNS.get_or_init(|| {
        let made = [(TOILET, "Toilet", toilet()), (BASIN, "Basin", basin()), (SHOWER, "Shower", shower()), (BATH, "Bath", bath()), (SINK, "Sink", sink())];
        let (components, drawings) = made.into_iter().map(|(id, name, drawing)| (Component { id: id.into(), name: name.into(), size: drawing.size(), dxf: String::new() }, drawing)).unzip();
        let series = Series {
            name: NAME.into(),
            names: Names::new("Sanitair (plattegrond)", "Sanitary fittings (plan)", "Sanitärobjekte (Grundriss)", "Appareils sanitaires (plan)"),
            class: "IfcSanitaryTerminal".into(),
            predefined: "NOTDEFINED".into(),
            nlsfb: "74".into(),
            standard: String::new(),
            components,
        };
        Signs { series, drawings }
    })
}

/// Every sign, with their series.
pub fn items() -> impl Iterator<Item = Item<'static>> {
    let series = &signs().series;
    series.components.iter().map(move |component| Item { series, component })
}

/// The drawing of the sign `id`.
pub fn drawing(id: &str) -> Option<&'static Drawing> {
    let at = signs().series.components.iter().position(|c| c.id == id)?;
    signs().drawings.get(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sign_is_drawn_within_its_size_with_its_corner_at_the_origin() {
        assert_eq!(items().count(), 5);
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
            drawn += 1;
        }
        assert_eq!(drawn, 3);
    }
}
