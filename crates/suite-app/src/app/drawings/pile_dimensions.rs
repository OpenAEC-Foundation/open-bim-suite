//! The dimensions of a pile plan: where every pile stands, measured from the grid lines. Along each
//! grid line runs a chain over the piles on it and the lines that cross it; where piles stand
//! beside the line, a short chain across it says how far.

use super::super::common::grids::GridRow;
use crate::model::GridLine;
use glam::DVec2;

/// A pile farther than this from every straight grid line is not measured from one (metres).
const BESIDE: f64 = 1.5;
/// Piles nearer to one another along a line than this stand in one row across it; a pile nearer
/// to the line than this stands on it.
const SAME: f64 = 0.02;
/// Two rows across the line nearer than this that measure the same are of one cap: the first is
/// enough.
const CAP: f64 = 2.0;
/// How far a chain stands off the piles (metres on paper).
const CLEAR: f64 = 0.004;
/// How much room a pile takes about its middle (metres).
const HALF: f64 = 0.3;

/// The chains that say where `piles` stand between `grids`, for a drawing at 1 : `scale`.
pub fn pile_dimensions(piles: &[DVec2], grids: &[GridLine], scale: f64) -> Vec<GridRow> {
    let courses: Vec<bim_core::Course> = grids.iter().map(GridLine::course).filter(|c| c.length() > 1e-6).collect();
    let straight: Vec<usize> = (0..courses.len()).filter(|k| !courses[*k].is_curved()).collect();
    // the piles of each line, as how far along it they stand and how far to its left
    let mut on: Vec<Vec<[f64; 2]>> = vec![Vec::new(); courses.len()];
    for p in piles {
        let seen = straight.iter().map(|k| {
            let c = &courses[*k];
            let (from, way) = (*p - c.start, c.way(0.0));
            (*k, [from.dot(way), way.perp_dot(from)])
        });
        let near = seen.filter(|(k, [t, off])| off.abs() <= BESIDE && *t > -BESIDE && *t < courses[*k].length() + BESIDE);
        // (as near to two lines, as in a cap where they meet, it is measured from the first)
        let near = near.reduce(|a, b| if b.1[1].abs() < a.1[1].abs() - SAME { b } else { a });
        if let Some((k, at)) = near {
            on[k].push(at);
        }
    }
    let mut rows = Vec::new();
    for (k, mut stand) in on.into_iter().enumerate().filter(|(_, stand)| !stand.is_empty()) {
        let (c, way) = (&courses[k], courses[k].way(0.0));
        stand.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let widest = stand.iter().map(|s| s[1].abs()).fold(0.0, f64::max);
        let point = |t: f64, off: f64| (c.start + way * t + way.perp() * off).to_array();
        // the rows of piles across the line
        let across: Vec<Vec<[f64; 2]>> = stand.chunk_by(|a, b| b[0] - a[0] < SAME).map(<[_]>::to_vec).collect();
        let mut at: Vec<f64> = across.iter().map(|row| row[0][0]).collect();
        let (first, last) = (at[0], at[at.len() - 1]);
        // the lines that cross it between the first pile and the last; else the nearest one
        let crossed: Vec<f64> = courses.iter().enumerate().filter(|(o, _)| *o != k).flat_map(|(_, o)| c.crossings(o)).map(|p| (p - c.start).dot(way)).collect();
        let between = crossed.iter().copied().filter(|t| (first - SAME..=last + SAME).contains(t));
        let held = at.len();
        at.extend(between);
        if at.len() == held {
            let far = |t: f64| (first - t).max(t - last);
            at.extend(crossed.iter().copied().min_by(|a, b| far(*a).total_cmp(&far(*b))));
        }
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < SAME);
        if at.len() > 1 {
            rows.push((at.iter().map(|t| point(*t, 0.0)).collect(), CLEAR + (widest + HALF) / scale));
        }
        // how far beside the line they stand, before the row (its left side is towards the start)
        let mut said: Option<(f64, Vec<f64>)> = None;
        for row in across {
            let mut offs: Vec<f64> = row.iter().map(|s| s[1]).collect();
            offs.push(0.0);
            offs.sort_by(f64::total_cmp);
            offs.dedup_by(|a, b| (*a - *b).abs() < SAME);
            let t = row[0][0];
            let again = said.as_ref().is_some_and(|(before, as_said)| t - before < CAP && as_said.len() == offs.len() && as_said.iter().zip(&offs).all(|(a, b)| (a - b).abs() < SAME));
            if offs.len() > 1 && !again {
                rows.push((offs.iter().map(|off| point(t, *off)).collect(), CLEAR / 2.0 + HALF / scale));
                said = Some((t, offs));
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piles_are_measured_along_and_across_their_grid_line() {
        let line = |name: &str, a: [f32; 2], b: [f32; 2]| GridLine { name: name.into(), a: [a[0], a[1], 0.0], b: [b[0], b[1], 0.0], rise: 0.0, bare: [false; 2] };
        let grids = [line("1", [0.0, 0.0], [0.0, 20.0]), line("2", [7.2, 0.0], [7.2, 20.0]), line("A", [-1.0, 5.0], [9.0, 5.0]), line("B", [-1.0, 15.0], [9.0, 15.0])];
        // a cap of four where 1 and A meet, a pile on 1 further up, and one alone on 2
        let cap = [[-0.6, 4.4], [0.6, 4.4], [-0.6, 5.6], [0.6, 5.6]];
        let piles: Vec<DVec2> = cap.into_iter().chain([[0.0, 12.0], [7.2, 9.0], [4.0, 9.0]]).map(DVec2::from).collect();
        let rows = pile_dimensions(&piles, &grids, 100.0);
        let lengths = |(points, _): &GridRow| points.windows(2).map(|w| (DVec2::from(w[0]).distance(w[1].into()) * 1000.0).round() as i64).collect::<Vec<_>>();
        assert_eq!(rows.iter().map(lengths).collect::<Vec<_>>(), [vec![600, 600, 6400], vec![600, 600], vec![4000]], "the cap once, the last pile from A, the loose one not");
        // the chain along the line stands clear of the cap, that across it before it
        assert!((rows[0].1 - 0.013).abs() < 1e-9, "{:?}", rows[0]);
        let side = |(points, _): &GridRow| (DVec2::from(points[1]) - DVec2::from(points[0])).perp();
        assert!(side(&rows[0]).x < 0.0 && side(&rows[1]).y < 0.0);
        assert!(pile_dimensions(&[], &grids, 100.0).is_empty());
    }
}
