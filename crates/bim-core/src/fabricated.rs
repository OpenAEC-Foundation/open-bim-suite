//! What a workshop makes for a connection: its plates and its welds, measured from their solids.
//! The schedule of a project counts them, as [`bim_library::bolt`] has the bolts counted.

use crate::model::Part;
use crate::solid::{Face, Solid};
use glam::DVec3;

/// The density of steel (kg/m³), and that of aluminium.
const STEEL: f64 = 7850.0;
const ALUMINIUM: f64 = 2700.0;

/// A plate or a weld of a connection.
#[derive(Debug, Clone, PartialEq)]
pub enum Made {
    /// A flat plate: its length, its width and its thickness (metres), with what is cut out of it
    /// left out of its weight only.
    Plate { size: [f64; 3], weight: f64, material: String },
    /// A part of a connection that is not flat (an angle, a shoe): the box round it.
    Shaped { size: [f64; 3], weight: f64, material: String },
    /// A fillet weld: its throat and its length.
    Weld { throat: f64, length: f64 },
}

/// The normal of a face as long as its area is, its holes taken off.
fn area(s: &Solid, face: &Face) -> DVec3 {
    let ring = |ring: &Vec<u32>| {
        let o = s.positions[ring[0] as usize];
        (1..ring.len().saturating_sub(1)).map(|k| (s.positions[ring[k] as usize] - o).cross(s.positions[ring[k + 1] as usize] - o)).sum::<DVec3>() / 2.0
    };
    face.rings.iter().filter(|r| r.len() > 2).map(ring).sum()
}

/// How far a solid reaches along `d`.
fn reach(s: &Solid, d: DVec3) -> f64 {
    let (lo, hi) = s.positions.iter().map(|p| p.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    hi - lo
}

/// The size of a plate: its longest side, the other and its thickness along `n`; the rectangle
/// round its outline that takes the least.
fn box_round(s: &Solid, face: &Face, n: DVec3) -> [f64; 3] {
    let outer = &face.rings[0];
    let sides = (0..outer.len()).filter_map(|k| (s.positions[outer[(k + 1) % outer.len()] as usize] - s.positions[outer[k] as usize]).try_normalize());
    let [a, b] = sides.map(|x| [reach(s, x), reach(s, n.cross(x))]).min_by(|p, q| (p[0] * p[1]).total_cmp(&(q[0] * q[1]))).unwrap_or_default();
    [a.max(b), a.min(b), reach(s, n)]
}

/// The throat and the length of a fillet weld: a triangle drawn out, or a ring round a tube.
fn weld(s: &Solid) -> Option<Made> {
    let volume = s.volume();
    if s.positions.len() == 6 {
        let end = s.faces.iter().find(|f| f.rings.len() == 1 && f.rings[0].len() == 3)?;
        let corner = |k: usize| s.positions[end.rings[0][k % 3] as usize];
        let (size, long) = (area(s, end).length(), (0..3).map(|k| corner(k).distance(corner(k + 1))).fold(0.0, f64::max));
        return (size > 0.0 && long > 0.0).then(|| Made::Weld { throat: 2.0 * size / long, length: volume / size });
    }
    let end = s.faces.iter().find(|f| f.rings.len() == 2)?;
    let n = area(s, end);
    let leg = reach(s, n.try_normalize()?);
    let inner: Vec<DVec3> = end.rings[1].iter().map(|k| s.positions[*k as usize]).collect();
    let round = (0..inner.len()).map(|k| inner[k].distance(inner[(k + 1) % inner.len()])).sum();
    Some(Made::Weld { throat: leg / std::f64::consts::SQRT_2, length: round })
}

/// The plates and the welds among the `parts` of a connection, in the order they were made.
pub fn of(parts: &[Part]) -> Vec<Made> {
    parts.iter().filter_map(|p| one(p.class, &p.solid, p.material.as_deref().unwrap_or("steel"))).collect()
}

fn one(class: &str, s: &Solid, material: &str) -> Option<Made> {
    let density = match material {
        "steel" => STEEL,
        "aluminium" => ALUMINIUM,
        // (what is glued, grouted or of wood is no work of plate)
        _ => return None,
    };
    match class {
        "IfcFastener" => weld(s),
        "IfcPlate" => {
            let largest = s.faces.iter().map(|f| (area(s, f), f)).max_by(|a, b| a.0.length_squared().total_cmp(&b.0.length_squared()))?;
            let n = largest.0.try_normalize()?;
            let size = box_round(s, largest.1, n);
            let (volume, material) = (s.volume(), material.to_string());
            // a flat plate is its largest face, as thick as it is
            let flat = (largest.0.length() * size[2] / volume - 1.0).abs() < 0.02;
            let weight = volume * density;
            Some(if flat { Made::Plate { size, weight, material } } else { Made::Shaped { size: sorted(size), weight, material } })
        }
        _ => None,
    }
}

/// The largest first.
fn sorted(mut size: [f64; 3]) -> [f64; 3] {
    size.sort_by(|a, b| b.total_cmp(a));
    size
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Profile;
    use crate::solid::Axes;
    use glam::DVec2;

    #[test]
    fn a_plate_is_measured_along_its_own_sides_however_it_lies() {
        let (sin, cos) = 0.4_f64.sin_cos();
        let axes = Axes::new(DVec3::new(3.0, -2.0, 1.0), DVec3::new(cos, sin, 0.0), DVec3::new(-sin * 0.6, cos * 0.6, 0.8)).unwrap();
        let hole: Vec<DVec2> = (0..12).map(|k| DVec2::new(0.1, 0.05) + DVec2::from_angle(std::f64::consts::TAU * k as f64 / 12.0) * 0.011).collect();
        let outline = vec![DVec2::ZERO, DVec2::new(0.32, 0.0), DVec2::new(0.32, 0.15), DVec2::new(0.0, 0.15)];
        let plate = Solid::extrude(&Profile::new(outline, vec![hole]).unwrap(), &axes, 0.012).unwrap();
        let Some(Made::Plate { size, weight, .. }) = one("IfcPlate", &plate, "steel") else { panic!("a flat plate") };
        assert!(size.iter().zip([0.32, 0.15, 0.012]).all(|(a, b)| (a - b).abs() < 1e-9), "{size:?}");
        assert!((weight - plate.volume() * 7850.0).abs() < 1e-9 && weight < 0.32 * 0.15 * 0.012 * 7850.0);
        // an angle is no plate, and grout is nothing a workshop makes
        let angle = [[0.0, 0.0], [0.1, 0.0], [0.1, 0.01], [0.01, 0.01], [0.01, 0.1], [0.0, 0.1]].map(DVec2::from).to_vec();
        let angle = Solid::extrude(&Profile::new(angle, Vec::new()).unwrap(), &axes, 0.2).unwrap();
        assert!(matches!(one("IfcPlate", &angle, "steel"), Some(Made::Shaped { size, .. }) if (size[0] - 0.2).abs() < 1e-9));
        assert_eq!(one("IfcFastener", &plate, "grout"), None);
    }

    #[test]
    fn the_plates_and_the_welds_of_a_connector_are_its_own_sizes() {
        use bim_library::joint::Param as P;
        let j = bim_library::joint::entry("steel.end-plate.flush").unwrap().joint;
        let members: Vec<crate::join::Member> = crate::connector::example(&j).iter().map(|l| crate::join::Member::of(l).unwrap()).collect();
        let made: Vec<Made> = crate::connector::cuts(&j, &members).unwrap().parts.iter().filter_map(|p| one(p.class, &p.solid, p.material.as_deref()?)).collect();
        let plates: Vec<[f64; 3]> = made.iter().filter_map(|m| if let Made::Plate { size, .. } = m { Some(*size) } else { None }).collect();
        // of an IPE 300: as high and as wide as the beam
        let [size] = plates[..] else { panic!("{plates:?}") };
        assert!((size[0] - 0.3).abs() < 1e-6 && (size[1] - 0.15).abs() < 1e-6 && (size[2] - j.get(P::Thickness)).abs() < 1e-9, "{size:?}");
        let welds: Vec<[f64; 2]> = made.iter().filter_map(|m| if let Made::Weld { throat, length } = m { Some([*throat, *length]) } else { None }).collect();
        // along both flanges, and on both sides of the web over three fifths of its height
        assert_eq!(welds.len(), 4);
        assert!(welds.iter().all(|w| (w[0] - j.get(P::Weld)).abs() < 1e-9), "{welds:?}");
        assert!((welds.iter().map(|w| w[1]).sum::<f64>() - (2.0 * 0.15 + 2.0 * 0.18)).abs() < 1e-6, "{welds:?}");
        // round a tube it is one weld
        let cap = bim_library::joint::entry("steel.cap.flange").unwrap().joint;
        let members: Vec<crate::join::Member> = crate::connector::example(&cap).iter().map(|l| crate::join::Member::of(l).unwrap()).collect();
        let around = members[0].profile.outer().iter().map(|p| p.length()).fold(0.0, f64::max) * std::f64::consts::TAU;
        let made: Vec<Made> = crate::connector::cuts(&cap, &members).unwrap().parts.iter().filter_map(|p| one(p.class, &p.solid, p.material.as_deref()?)).collect();
        assert!(made.iter().any(|m| matches!(m, Made::Weld { throat, length } if (throat - cap.get(P::Weld)).abs() < 1e-9 && (length - around).abs() < 0.01 * around)), "{made:?}");
    }
}
