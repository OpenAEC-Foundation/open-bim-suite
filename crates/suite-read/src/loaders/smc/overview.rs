//! Dense surfaces with fewer triangles, element by element, to show a project whole that is too
//! heavy to show in full.
//!
//! The box around an element is divided into cells; the corners in one cell become one of them,
//! the farthest from the middle, and what is left without a surface falls away. Every corner kept
//! is a corner of the element, and nothing is merged between elements: each stays pickable, with
//! its own properties.

use super::mesh::Mesh;
use glam::Vec3;
use std::collections::HashSet;

/// The most cells along one side of the box.
const MOST_STEPS: u32 = 16;

/// Reduces one mesh after another, with the room it needs kept between them.
#[derive(Default)]
pub struct Overview {
    /// Per cell the corner that stands for it, and how far that is from the middle.
    cells: Vec<(f32, u32)>,
    /// The cell of each corner.
    cell_of: Vec<u32>,
    seen: HashSet<[u32; 3]>,
    reduced: Mesh,
}

impl Overview {
    /// Gives `mesh` fewer triangles, about `target`. Whether it did: a mesh that has no more, or
    /// of which nothing would be left, stays as it is.
    pub fn reduce(&mut self, mesh: &mut Mesh, target: usize) -> bool {
        if mesh.triangles() <= target || mesh.positions.is_empty() {
            return false;
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in mesh.positions.chunks_exact(3) {
            let v = Vec3::from_slice(p);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        // each side is divided by itself, so that a thin slab keeps its two faces
        let scale = (hi - lo).max(Vec3::splat(1e-8)).recip();
        let steps = ((target as f32 / 10.0).sqrt() as u32).clamp(1, MOST_STEPS);
        let width = steps + 1;
        self.cells.clear();
        self.cells.resize(width.pow(3) as usize, (-1.0, 0));
        self.cell_of.clear();
        for (i, p) in mesh.positions.chunks_exact(3).enumerate() {
            let v = ((Vec3::from_slice(p) - lo) * scale).max(Vec3::ZERO).min(Vec3::ONE);
            let q = (v * steps as f32 + Vec3::splat(0.5)).as_uvec3().min(glam::UVec3::splat(steps));
            let cell = (q.z * width + q.y) * width + q.x;
            let far = (v - Vec3::splat(0.5)).length_squared();
            if far > self.cells[cell as usize].0 {
                self.cells[cell as usize] = (far, i as u32);
            }
            self.cell_of.push(cell);
        }
        self.seen.clear();
        let out = &mut self.reduced;
        out.clear();
        for t in mesh.indices.chunks_exact(3) {
            let cells = [t[0], t[1], t[2]].map(|i| self.cell_of[i as usize]);
            if cells[0] == cells[1] || cells[0] == cells[2] || cells[1] == cells[2] {
                continue;
            }
            let mut sorted = cells;
            sorted.sort_unstable();
            if !self.seen.insert(sorted) {
                continue;
            }
            let p = cells.map(|cell| Vec3::from_slice(&mesh.positions[self.cells[cell as usize].1 as usize * 3..]));
            let Some(normal) = (p[1] - p[0]).cross(p[2] - p[0]).try_normalize() else { continue };
            let base = out.colors.len() as u32;
            for v in p {
                out.positions.extend(v.to_array());
                out.normals.extend(normal.to_array());
                out.colors.push(mesh.colors[t[0] as usize]);
            }
            out.indices.extend([base, base + 1, base + 2]);
        }
        // small loose parts may each fall in a cell of their own: an element is never left empty
        if out.triangles() == 0 || out.triangles() >= mesh.triangles() {
            return false;
        }
        std::mem::swap(mesh, out);
        true
    }
}

/// How many triangles each element may have so that all together stay within `limit`, from how
/// many elements have each number of triangles (the last: that many or more).
pub fn share(elements: &[usize], limit: usize) -> usize {
    let all = |cap: usize| elements.iter().enumerate().fold(0usize, |sum, (n, count)| sum.saturating_add(n.min(cap).saturating_mul(*count)));
    (LEAST..elements.len().max(LEAST + 1)).rev().find(|&cap| all(cap) <= limit).unwrap_or(LEAST)
}

/// The fewest triangles asked for an element: a box.
const LEAST: usize = 12;

#[cfg(test)]
mod tests {
    use super::*;

    /// A slab of 10 x 10 m, 1 mm thick: its two faces, each drawn `times` times over.
    fn slab(times: usize) -> Mesh {
        let mut mesh = Mesh::default();
        for z in [0.0, 0.001] {
            for _ in 0..times {
                let b = mesh.colors.len() as u32;
                mesh.positions.extend([0.0, 0.0, z, 10.0, 0.0, z, 10.0, 10.0, z, 0.0, 10.0, z]);
                mesh.normals.extend([0.0, 0.0, 1.0].repeat(4));
                mesh.colors.extend([[44, 88, 22, 255]; 4]);
                mesh.indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
            }
        }
        mesh
    }

    #[test]
    fn a_thin_element_keeps_both_faces_and_its_colour() {
        let mut mesh = slab(24);
        assert!(Overview::default().reduce(&mut mesh, 12));
        assert_eq!(mesh.triangles(), 4);
        assert!(mesh.colors.iter().all(|c| *c == [44, 88, 22, 255]));
        for z in [0.0, 0.001] {
            assert!(mesh.positions.chunks_exact(3).any(|p| p[2] == z));
        }
    }

    #[test]
    fn an_element_within_its_share_stays_as_it_is_and_none_is_left_empty() {
        let mut mesh = slab(2);
        assert!(!Overview::default().reduce(&mut mesh, 12));
        assert_eq!(mesh.triangles(), 8);
        // specks in the corners of a large box: no surface would be left of them
        let mut specks = Mesh::default();
        for k in 0..20u32 {
            let at = f32::from(k % 2 == 0) * 100.0;
            specks.positions.extend([at, at, at, at + 0.01, at, at, at, at + 0.01, at]);
            specks.normals.extend([0.0, 0.0, 1.0].repeat(3));
            specks.colors.extend([[1, 2, 3, 255]; 3]);
            specks.indices.extend([3 * k, 3 * k + 1, 3 * k + 2]);
        }
        assert!(!Overview::default().reduce(&mut specks, 12));
        assert_eq!(specks.triangles(), 20);
    }

    #[test]
    fn the_share_of_an_element_follows_from_what_fits() {
        // ten elements of 4 triangles, ten of 400
        let mut elements = vec![0; 513];
        elements[4] = 10;
        elements[400] = 10;
        assert_eq!(share(&elements, 100_000), 512);
        assert_eq!(share(&elements, 40 + 1000), 100);
        // (never less than a box, however little fits)
        assert_eq!(share(&elements, 1), LEAST);
    }
}
