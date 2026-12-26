use super::*;
use bim_core::solid::Axes;
use bim_core::Profile;

#[test]
fn a_round_bar_shows_with_six_sides_and_any_other_solid_as_it_is() {
    let along = Axes::new(DVec3::new(1.0, 2.0, 3.0), DVec3::Y, DVec3::X).unwrap();
    let bar = bim_core::Solid::extrude(&Profile::circle(0.016).unwrap(), &along, 4.0).unwrap();
    let mesh = bar_mesh(&bar).unwrap();
    assert_eq!((mesh.positions.len(), mesh.indices.len() / 3), (24, 20));
    let whole = Mesh::of(&bar).unwrap();
    assert!(whole.positions.len() >= 72);
    // it lies where the bar lies, and every face looks outwards
    for p in &mesh.positions {
        assert!(((p.x - 1.0).abs() < 1e-9 || (p.x - 5.0).abs() < 1e-9) && ((p.y - 2.0).hypot(p.z - 3.0) - 0.008).abs() < 1e-9);
    }
    for t in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        assert!((b - a).cross(c - a).dot(mesh.normals[t[0] as usize]) > 0.0);
    }
    let block = bim_core::Solid::extrude(&Profile::rectangle(0.1, 0.2).unwrap(), &along, 1.0).unwrap();
    assert!(bar_mesh(&block).is_none());
}
