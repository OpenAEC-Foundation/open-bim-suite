use bim_core::{element::PlanarForm, surface::recover, SlabRole};
use glam::DVec3;

// A solid strip, independently sloped at the top and the underside.
fn strip(x0: f64, x1: f64, top: [f64; 2], bottom: [f64; 2]) -> Vec<[DVec3; 3]> {
    let p = |i: usize| {
        DVec3::new(
            [x0, x1][i % 2],
            if i & 2 == 0 { 0. } else { 2. },
            if i & 4 == 0 {
                bottom[i % 2]
            } else {
                top[i % 2]
            },
        )
    };
    let mut tris = vec![];
    for [a, b, c, d] in [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [1, 3, 7, 5],
        [2, 3, 7, 6],
        [2, 0, 4, 6],
    ] {
        tris.push([p(a), p(b), p(c)]);
        tris.push([p(a), p(d), p(c)]);
    }
    tris
}

#[test]
fn continuous_underside_and_stepped_top_keep_their_volume() {
    let mut triangles = strip(0., 3., [0.2; 2], [0.; 2]);
    triangles.extend(strip(3., 5., [0.35; 2], [0.; 2]));
    let (slab, surface) = recover(&triangles, SlabRole::Floor).unwrap();
    assert_eq!(surface.regions.len(), 1);
    let solids = surface.parts(&slab).unwrap();
    assert!((solids.iter().map(|(_, s)| s.volume()).sum::<f64>() - 2.6).abs() < 1e-6);
    for (_, s) in solids {
        assert!(s.positions.iter().filter(|v| v.z.abs() < 1e-6).count() >= 4);
    }
}

#[test]
fn taper_is_a_plane_and_rejects_an_extension_past_zero_depth() {
    let triangles = strip(0., 4., [0.2, 0.6], [0., 0.]);
    let (mut slab, surface) = recover(&triangles, SlabRole::Ceiling).unwrap();
    assert!((surface.base.gradient.x - 0.1).abs() < 1e-8);
    assert!((surface.base.taper.x - 0.1).abs() < 1e-8);
    assert!((surface.parts(&slab).unwrap()[0].1.volume() - 3.2).abs() < 1e-6);
    let PlanarForm::Slab { outline, top, .. } = &mut slab.form else {
        panic!()
    };
    let old = outline[0];
    for p in outline.iter_mut() {
        if p.x < 1. {
            p.x = -3.;
        }
    }
    let mut surface = surface;
    *top += (outline[0] - old).dot(surface.base.gradient);
    surface.base.extra += (outline[0] - old).dot(surface.base.taper);
    assert!(surface.parts(&slab).is_err());
}

#[test]
fn islands_remain_independent_and_a_missing_cap_is_refused() {
    let mut triangles = strip(0., 3., [0.2; 2], [0.; 2]);
    triangles.extend(strip(4., 5., [0.3; 2], [0.1; 2]));
    let (slab, surface) = recover(&triangles, SlabRole::Roof).unwrap();
    assert!(surface.regions[0].detached);
    assert_eq!(surface.parts(&slab).unwrap().len(), 2);
    triangles.remove(2);
    assert!(recover(&triangles, SlabRole::Roof).is_none());
}

#[test]
fn short_edge_first_does_not_swap_width_and_normal_thickness() {
    let mut triangles = strip(0., 6., [0.25; 2], [0.; 2]);
    for v in triangles.iter_mut().flatten() {
        let (x, z) = (v.x, v.z);
        v.x = 0.8 * x - 0.6 * z;
        v.z = 0.6 * x + 0.8 * z;
    }
    triangles.rotate_left(6);
    let (slab, surface) = recover(&triangles, SlabRole::Roof).unwrap();
    assert!(surface.base.normal);
    assert!((slab.thickness - 0.25).abs() < 1e-6);
    assert!((surface.base.gradient.x - 0.75).abs() < 1e-6);
}
