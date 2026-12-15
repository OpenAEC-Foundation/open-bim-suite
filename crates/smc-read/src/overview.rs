//! Reduce dense surfaces per element for the large-project overview.
//! Every retained corner is a point on the source mesh. No merging between
//! objects, so the pick ranges and their property records stay independent.
use crate::mesh::Mesh;
use glam::Vec3;
use std::collections::HashSet;

#[derive(Default)]
pub struct Overview {
    cells: Vec<(f32, u32)>,
    remap: Vec<u32>,
    seen: HashSet<[u32; 3]>,
    reduced: Mesh,
}

impl Overview {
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
        // Normalize independently along each axis so even thin slabs retain both faces.
        let extent = (hi - lo).max(Vec3::splat(1e-8));
        let scale = extent.recip();
        let steps = ((target as f32 / 10.).sqrt() as u32).clamp(1, 16);
        let width = steps + 1;
        self.cells.clear();
        self.cells.resize(width.pow(3) as usize, (-1., 0));
        self.remap.clear();
        for (i, p) in mesh.positions.chunks_exact(3).enumerate() {
            let v = ((Vec3::from_slice(p) - lo) * scale).clamp(Vec3::ZERO, Vec3::ONE);
            let q = (v * steps as f32 + Vec3::splat(0.5)).as_uvec3();
            let id = (q.z * width + q.y) * width + q.x;
            let score = (v - Vec3::splat(0.5)).length_squared();
            if score > self.cells[id as usize].0 {
                self.cells[id as usize] = (score, i as u32);
            }
            self.remap.push(id);
        }
        self.seen.clear();
        let out = &mut self.reduced;
        out.clear();
        for t in mesh.indices.chunks_exact(3) {
            let ids = [self.remap[t[0] as usize], self.remap[t[1] as usize], self.remap[t[2] as usize]];
            if ids[0] == ids[1] || ids[0] == ids[2] || ids[1] == ids[2] {
                continue;
            }
            let mut sorted = ids;
            sorted.sort_unstable();
            if !self.seen.insert(sorted) {
                continue;
            }
            let p = ids.map(|idx| Vec3::from_slice(&mesh.positions[self.cells[idx as usize].1 as usize * 3..]));
            let Some(normal) = (p[1] - p[0]).cross(p[2] - p[0]).try_normalize() else {
                continue;
            };
            let base = out.colors.len() as u32;
            for v in p {
                out.positions.extend(v.to_array());
                out.normals.extend(normal.to_array());
                out.colors.push(mesh.colors[t[0] as usize]);
            }
            out.indices.extend([base, base + 1, base + 2]);
        }
        // Isolated small details may occupy separate cells without any
        // connecting faces. Never substitute an empty mesh for a real part.
        if out.triangles() == 0 || out.triangles() >= mesh.triangles() {
            return false;
        }
        std::mem::swap(mesh, out);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thin_object_keeps_both_faces_and_its_colour() {
        let mut mesh = Mesh::default();
        for z in [0., 0.001] {
            for _ in 0..24 {
                let b = mesh.colors.len() as u32;
                mesh.positions.extend([0., 0., z, 10., 0., z, 10., 10., z, 0., 10., z]);
                mesh.colors.extend([[44, 88, 22, 255]; 4]);
                mesh.indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
            }
        }
        assert!(Overview::default().reduce(&mut mesh, 12));
        assert_eq!(mesh.triangles(), 4);
        assert!(mesh.colors.iter().all(|c| *c == [44, 88, 22, 255]));
        for z in [0., 0.001] {
            assert!(mesh.positions.chunks_exact(3).any(|p| p[2] == z));
        }
    }
}
