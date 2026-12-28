use super::*;
use glam::{DVec2, DVec3};
use crate::element::{PlanarDef, PlanarForm, PointDef, SystemDef};
use crate::mesh::Mesh;
use crate::profile::ProfileDef;

fn beam(start: DVec3, end: DVec3) -> Shape {
    Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() })
}

#[test]
fn a_join_kept_is_worked_out_once_and_gone_with_the_last_that_keeps_it() {
    let mut m = Model::new(TileGrid::new(1000).unwrap());
    let post = |m: &mut Model, from: DVec3, to: DVec3| {
        let def = LinearDef { start: from, end: to, profile: crate::ProfileDef::Rectangle { width: 0.2, height: 0.2 }, roll: 0.0, role: Default::default() };
        let e = Element::in_project(&m.grid, "Member", None, Shape::Linear(def));
        m.add(e).unwrap()
    };
    let a = post(&mut m, DVec3::ZERO, DVec3::new(0.0, 0.0, 3.0));
    let b = post(&mut m, DVec3::new(0.0, 0.0, 3.0), DVec3::new(4.0, 0.0, 3.0));
    let mitre = Element::in_project(&m.grid, "Mitre", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b)));
    let c = m.add(mitre).unwrap();
    let loose: Vec<_> = [a, b, c].map(|id| m.evaluate(id)).into();
    let same = |m: &Model| std::sync::Arc::ptr_eq(&m.join_of(m.get(c).unwrap()), &m.join_of(m.get(c).unwrap()));
    assert!(!same(&m), "nothing keeps it");
    {
        let _first = m.keep_joins();
        let second = m.keep_joins();
        assert!(same(&m));
        assert_eq!(loose, [a, b, c].map(|id| m.evaluate(id)).to_vec(), "what is made of it is the same");
        // another connection that says it is this one is not taken for it
        let mut other = m.get(c).unwrap().clone();
        other.shape = Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, ElementId(999)));
        assert!(m.join_of(&other).is_err());
        drop(second);
        assert!(same(&m), "the first keeps it still");
    }
    assert!(!same(&m) && m.index().joins.lock().made.is_empty());
}

#[test]
fn what_elements_are_found_by_is_kept_up_to_date_as_finding_it_anew_gives() {
    let mut m = Model::new(TileGrid::default());
    let wall = |x: f64, y: f64, long: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, y), end: DVec2::new(x + long, y), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let same = |m: &Model| {
        let mut anew = m.clone();
        anew.index = Kept::default();
        m.index();
        assert_eq!(m.index(), anew.index());
    };
    same(&m);
    let walls: Vec<ElementId> = (0..12).map(|k| add(&mut m, wall(f64::from(k) * 7.0, 0.0, 6.0))).collect();
    // one too long for the cells
    let long = add(&mut m, wall(0.0, 20.0, 50_000.0));
    let (a, b) = (add(&mut m, beam(DVec3::new(0.0, 5.0, 0.0), DVec3::new(4.0, 5.0, 0.0))), add(&mut m, beam(DVec3::new(4.0, 5.0, 0.0), DVec3::new(4.0, 9.0, 0.0))));
    assert!(!m.update_joins("join", None).0.is_empty());
    same(&m);
    assert_eq!(m.connections_of(a).count(), 1);
    // moved, turned into something else, put back over itself, taken out
    let mut moved = m.get(walls[3]).unwrap().clone();
    moved.shape = wall(300.0, 40.0, 9.0);
    m.replace(moved).unwrap();
    same(&m);
    let mut short = m.get(long).unwrap().clone();
    short.shape = wall(0.0, 20.0, 5.0);
    m.insert(short);
    same(&m);
    m.remove(b);
    same(&m);
    assert_eq!(m.connections_of(a).count(), 0);
    m.remove_all(&walls[5..9]);
    same(&m);
    assert!(m.volumes().0 > 0.0);
    let before = m.volumes().0;
    m.remove(walls[0]);
    assert!(m.volumes().0 < before, "the volume is worked out again after a change");
}

/// A straight member of a rectangle.
fn bar_of(width: f64, height: f64, start: DVec3, end: DVec3) -> Shape {
    Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width, height }, roll: 0.0, role: Default::default() })
}

fn add(model: &mut Model, shape: Shape) -> ElementId {
    let grid = model.grid;
    model.add(Element::in_project(&grid, "e", None, shape)).unwrap()
}

#[test]
fn a_copy_of_the_model_shares_the_elements_until_one_of_them_changes() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
    let b = add(&mut m, beam(DVec3::new(0.0, 5.0, 0.0), DVec3::new(4.0, 5.0, 0.0)));
    let before = m.clone();
    let mut e = m.get(a).unwrap().clone();
    e.name = "Edge beam".into();
    m.replace(e).unwrap();
    assert!(!m.elements[&a].same(&before.elements[&a]) && m.elements[&b].same(&before.elements[&b]));
    // the copy is as it was, and an element taken out of one stays in the other
    assert_ne!(before.get(a).unwrap().name, "Edge beam");
    assert_ne!(m, before);
    assert_eq!(m.remove(b).len(), 1);
    assert!(m.get(b).is_none() && before.get(b).is_some());
    // it is stored as an element is
    let text = serde_json::to_string(&before).unwrap();
    assert_eq!(serde_json::from_str::<Model>(&text).unwrap(), before);
}

#[test]
fn the_volumes_of_walls_and_slabs_are_kept_until_an_element_changes() {
    use crate::element::Opening;
    let mut m = Model::new(TileGrid::default());
    assert_eq!(m.volumes(), (0.0, 0.0));
    let wall = |height: f64, openings: Vec<Opening>| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height }, thickness: 0.2, openings, build_up: None });
    let id = add(&mut m, wall(3.0, Vec::new()));
    add(&mut m, beam(DVec3::new(0.0, 5.0, 3.0), DVec3::new(4.0, 5.0, 3.0)));
    let outline = vec![DVec2::new(10.0, 0.0), DVec2::new(14.0, 0.0), DVec2::new(14.0, 5.0), DVec2::new(10.0, 5.0)];
    let slab = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None }));
    let near = |m: &Model, walls: f64, slabs: f64| {
        let v = m.volumes();
        assert!((v.0 - walls).abs() < 1e-9 && (v.1 - slabs).abs() < 1e-9, "{v:?}");
    };
    near(&m, 2.4, 5.0);
    near(&m, 2.4, 5.0);
    // a window in the wall, and the slab gone
    let mut e = m.get(id).unwrap().clone();
    e.shape = wall(3.0, vec![Opening { along: 1.0, sill: 1.0, width: 1.0, height: 1.0, framing: None }]);
    m.replace(e).unwrap();
    near(&m, 2.2, 5.0);
    m.remove(slab);
    near(&m, 2.2, 0.0);
    near(&m.clone(), 2.2, 0.0);
}

#[test]
fn a_wall_under_a_sloped_roof_reaches_up_to_its_underside_and_follows_it() {
    use crate::element::{SlabRole, Slope};
    let mut m = Model::new(TileGrid::default());
    // a roof rising 30 degrees from its eave along x at y = -1, 0.2 thick, its top at 3 at the eave
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(7.0, -1.0), DVec2::new(7.0, 5.0), DVec2::new(-1.0, 5.0)];
    let roof = Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: SlabRole::Roof, slope: Some(Slope { edge: 0, angle: 30f64.to_radians() }) }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let roof = add(&mut m, roof);
    // a wall up the slope, 6 m high: through the roof
    let wall = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(3.0, 0.0), end: DVec2::new(3.0, 4.0), base: 0.0, height: 6.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
    let volume = |m: &Model| m.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let top = |m: &Model| m.evaluate(wall).unwrap().iter().map(|p| p.solid.bounds().1.z).fold(f64::MIN, f64::max);
    assert!((volume(&m) - 0.2 * 4.0 * 6.0).abs() < 1e-9);
    // under the roof: up to its underside, which rises along the wall
    let mut e = m.get(wall).unwrap().clone();
    e.under = Some(roof);
    m.replace(e).unwrap();
    let (t, c) = (30f64.to_radians().tan(), 30f64.to_radians().cos());
    let at = |y: f64| 3.0 + (y + 1.0) * t - 0.2 / c;
    let expected = 0.2 * 4.0 * (at(0.0) + at(4.0)) / 2.0;
    assert!((volume(&m) - expected).abs() < 1e-6, "{} {expected}", volume(&m));
    // its highest point is the underside over its far end (to the wall's far face)
    assert!((top(&m) - at(4.0)).abs() < 1e-6, "{}", top(&m));
    // the roof raised 0.3 m (under the wall's own 6 m all along): the wall follows, and the
    // change touches it
    let before = m.clone();
    let mut r = m.get(roof).unwrap().clone();
    if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) = &mut r.shape {
        *top += 0.3;
    }
    m.replace(r).unwrap();
    assert!(m.touched_since(&before).unwrap().contains(&wall));
    assert!((volume(&m) - 0.2 * 4.0 * (at(0.0) + at(4.0) + 0.6) / 2.0).abs() < 1e-6);
    // let go: as high as it is again
    let mut e = m.get(wall).unwrap().clone();
    e.under = None;
    m.replace(e).unwrap();
    assert!((volume(&m) - 0.2 * 4.0 * 6.0).abs() < 1e-9);
}

#[test]
fn a_wall_stands_on_a_sloped_floor_and_follows_it() {
    use crate::element::Slope;
    let mut m = Model::new(TileGrid::default());
    // a floor rising 10 degrees along y from its edge at y = 0, its top at 0 there
    let angle = 10f64.to_radians();
    let outline = vec![DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0), DVec2::new(6.0, 5.0), DVec2::new(0.0, 5.0)];
    let floor = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: Some(Slope { edge: 0, angle }) }, thickness: 0.2, openings: Vec::new(), build_up: None }));
    // a wall up the slope, over the floor at its low end: its foot from there, its top at 3
    let wall = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(3.0, 1.0), end: DVec2::new(3.0, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
    let volume = |m: &Model| m.evaluate(wall).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let (on, low) = m.slab_below(m.get(wall).unwrap()).unwrap();
    assert!(on == floor && (low - angle.tan()).abs() < 1e-9, "{low}");
    let mut e = m.get(wall).unwrap().clone();
    e.on = Some(floor);
    m.replace(e).unwrap();
    let expected = |up: f64| 0.2 * 3.0 * (3.0 - up - 2.5 * angle.tan());
    assert!((volume(&m) - expected(0.0)).abs() < 1e-6, "{} {}", volume(&m), expected(0.0));
    let before = m.clone();
    let mut f = m.get(floor).unwrap().clone();
    if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) = &mut f.shape {
        *top += 0.4;
    }
    m.replace(f).unwrap();
    assert!(m.touched_since(&before).unwrap().contains(&wall));
    assert!((volume(&m) - expected(0.4)).abs() < 1e-6);
}

#[test]
fn ids_are_never_reused() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, beam(DVec3::ZERO, DVec3::X));
    m.remove(a);
    let b = add(&mut m, beam(DVec3::ZERO, DVec3::X));
    assert!(b > a);
}

#[test]
fn a_refused_element_is_not_added() {
    let mut m = Model::new(TileGrid::default());
    let grid = m.grid;
    let bad = Element::in_project(&grid, "e", None, beam(DVec3::ONE, DVec3::ONE));
    assert_eq!(m.add(bad), Err(Refusal::ZeroLength));
    assert!(m.is_empty());
}

#[test]
fn a_butt_stops_the_secondary_at_the_primary_face() {
    let mut m = Model::new(TileGrid::default());
    // a column at the origin, 400 wide along x (its profile's x is the project's x)
    let column = add(
        &mut m,
        Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() }),
    );
    let b = add(&mut m, beam(DVec3::new(0.0, 0.0, 2.5), DVec3::new(5.0, 0.0, 2.5)));
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, b)));
    let (lo, hi) = m.evaluate(b).unwrap()[0].solid.bounds();
    assert!((lo.x - 0.2).abs() < 1e-12 && (hi.x - 5.0).abs() < 1e-12, "{lo} {hi}");
    let (lo, _) = m.evaluate(column).unwrap()[0].solid.bounds();
    assert!((lo.x + 0.2).abs() < 1e-12, "the primary runs through");
}

#[test]
fn a_mitre_cuts_both_members_on_the_bisector() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, beam(DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 0.0, 0.0)));
    let b = add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b)));
    let va = m.evaluate(a).unwrap()[0].solid.volume();
    let vb = m.evaluate(b).unwrap()[0].solid.volume();
    // a mitre on the bisector takes off as much on the inside as it adds on the outside
    assert!((va - 4.0 * 0.2 * 0.4).abs() < 1e-12, "{va}");
    assert!((vb - 3.0 * 0.2 * 0.4).abs() < 1e-12, "{vb}");
    let (_, hi) = m.evaluate(a).unwrap()[0].solid.bounds();
    assert!((hi.x - 4.1).abs() < 1e-12, "the outer corner reaches the outside of the other member: {hi}");
}

#[test]
fn connections_that_cannot_be_made_are_refused() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
    let parallel = add(&mut m, beam(DVec3::new(0.0, 1.0, 0.0), DVec3::new(4.0, 1.0, 0.0)));
    let far = add(&mut m, beam(DVec3::new(10.0, 5.0, 0.0), DVec3::new(10.0, 8.0, 0.0)));
    let wall = add(
        &mut m,
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::Y, base: 0.0, height: 1.0 }, thickness: 0.1, openings: Vec::new(), build_up: None }),
    );
    let grid = m.grid;
    let try_join = |m: &mut Model, kind, primary, secondary| m.add(Element::in_project(&grid, "c", None, Shape::Connection(ConnectionDef::new(kind, primary, secondary))));
    assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, parallel), Err(Refusal::Parallel));
    assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, far), Err(Refusal::NotTouching));
    assert_eq!(try_join(&mut m, ConnectionKind::Mitre, a, far), Err(Refusal::NotTouching));
    assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, a), Err(Refusal::SameMember));
    assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, wall), Err(Refusal::NotLinear));
    assert_eq!(try_join(&mut m, ConnectionKind::Butt, a, ElementId(999)), Err(Refusal::Missing));
}

#[test]
fn removing_a_member_removes_its_connections() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
    let b = add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b)));
    assert_eq!(m.remove(b).len(), 2);
    assert_eq!(m.len(), 1);
    assert!((m.evaluate(a).unwrap()[0].solid.volume() - 4.0 * 0.08).abs() < 1e-12, "square again");
}

fn far_wall(o: DVec2) -> Shape {
    Shape::Planar(PlanarDef {
        form: PlanarForm::Wall { start: DVec2::new(0.123, 0.456) + o, end: DVec2::new(7.891, 3.21) + o, base: 0.0, height: 2.8 },
        thickness: 0.3,
        openings: Vec::new(),
        build_up: None,
    })
}

#[test]
fn far_from_the_origin_a_tile_frame_gives_the_same_solid_bit_for_bit() {
    // the same definition in tile (500, 300), 500 km out, as in tile (0, 0): the kernel only
    // ever sees the small local coordinates, so the solids are identical
    let mut m = Model::new(TileGrid::default());
    let near = add(&mut m, far_wall(DVec2::ZERO));
    let mut far = m.get(near).unwrap().clone();
    far.tile = TileKey { x: 500, y: 300 };
    let far = m.add(far).unwrap();
    let (pn, pf) = (&m.evaluate(near).unwrap()[0], &m.evaluate(far).unwrap()[0]);
    assert_eq!(pf.tile, TileKey { x: 500, y: 300 });
    assert_eq!(pn.solid, pf.solid);
    let mesh = Mesh::of(&pf.solid).unwrap();
    assert!(mesh.positions.iter().all(|p| p.length() < 20.0), "mesh coordinates stay small in the tile frame");
}

#[test]
fn far_from_the_origin_project_input_is_off_by_no_more_than_f64_resolves() {
    // typing the wall in project coordinates 500 km out rounds each coordinate once when it is
    // entered (f64 resolves about 6e-11 m there); the tile frame adds nothing to that
    let mut m = Model::new(TileGrid::default());
    let near = add(&mut m, far_wall(DVec2::ZERO));
    let far = add(&mut m, far_wall(DVec2::new(500_000.0, 300_000.0)));
    let (pn, pf) = (&m.evaluate(near).unwrap()[0], &m.evaluate(far).unwrap()[0]);
    let worst = pn.solid.positions.iter().zip(&pf.solid.positions).map(|(a, b)| (*a - *b).length()).fold(0.0, f64::max);
    assert!(worst < 2.0 * 500_000f64 * f64::EPSILON, "{worst}");
    assert!(worst < crate::LINEAR_TOLERANCE * 1e-4);
}

#[test]
fn members_in_different_tiles_join_in_one_frame() {
    let mut m = Model::new(TileGrid::new(10).unwrap());
    // a beam crossing the tile boundary at x = 10 onto a column in the next tile
    let column = add(
        &mut m,
        Shape::Linear(LinearDef { start: DVec3::new(12.0, 0.0, 0.0), end: DVec3::new(12.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() }),
    );
    let b = add(&mut m, beam(DVec3::new(6.0, 0.0, 2.5), DVec3::new(12.0, 0.0, 2.5)));
    assert_ne!(m.get(column).unwrap().tile, m.get(b).unwrap().tile);
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, b)));
    let part = &m.evaluate(b).unwrap()[0];
    let (_, hi) = part.solid.bounds();
    // the beam's tile is (0, 0): its end stops at x = 11.8 in that frame
    assert!((hi.x - 11.8).abs() < 1e-12, "{hi}");
}

#[test]
fn every_base_element_evaluates() {
    let mut m = Model::new(TileGrid::default());
    let point = add(&mut m, Shape::Point(PointDef { at: DVec3::new(1.0, 1.0, 0.0), rotation: 0.5, size: DVec3::new(0.6, 0.6, 0.9), opening: None, mirrored: false, role: Default::default() }));
    let system = add(
        &mut m,
        Shape::System(SystemDef { start: DVec2::new(0.0, 5.0), end: DVec2::new(6.0, 5.0), base: 0.0, height: 3.0, spacing: DVec2::new(1.2, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 }),
    );
    assert!((m.evaluate(point).unwrap()[0].solid.volume() - 0.6 * 0.6 * 0.9).abs() < 1e-12);
    assert!(m.evaluate(system).unwrap().len() > 10);
    for id in [point, system] {
        for part in m.evaluate(id).unwrap() {
            Mesh::of(&part.solid).unwrap();
        }
    }
    assert_eq!(m.tiles().len(), 1);
}

fn wall_along_x() -> Shape {
    Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
}

#[test]
fn a_beam_through_a_wall_cuts_its_way_through() {
    let mut m = Model::new(TileGrid::default());
    let wall = add(&mut m, wall_along_x());
    let b = add(&mut m, beam(DVec3::new(3.0, -2.0, 2.5), DVec3::new(3.0, 2.0, 2.5)));
    let before = m.evaluate(wall).unwrap()[0].solid.volume();
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, b, wall)));
    let after = m.evaluate(wall).unwrap()[0].solid.volume();
    assert!((before - after - 0.2 * 0.4 * 0.2).abs() < 1e-9, "{before} - {after}");
    assert!((m.evaluate(b).unwrap()[0].solid.volume() - 4.0 * 0.08).abs() < 1e-9, "the cutter keeps its body");
    // removing the beam removes the cut, and the wall is whole again
    m.remove(b);
    assert!((m.evaluate(wall).unwrap()[0].solid.volume() - before).abs() < 1e-12);
}

#[test]
fn cuts_that_cannot_be_made_are_refused() {
    let mut m = Model::new(TileGrid::default());
    let wall = add(&mut m, wall_along_x());
    let far = add(&mut m, beam(DVec3::new(3.0, 5.0, 2.5), DVec3::new(3.0, 9.0, 2.5)));
    let block = add(&mut m, Shape::Point(PointDef { at: DVec3::new(3.0, 0.0, -1.0), rotation: 0.0, size: DVec3::new(8.0, 2.0, 6.0), opening: None, mirrored: false, role: Default::default() }));
    let grid = m.grid;
    let try_cut = |m: &mut Model, primary, secondary| m.add(Element::in_project(&grid, "c", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, primary, secondary))));
    assert_eq!(try_cut(&mut m, far, wall), Err(Refusal::NotTouching));
    assert_eq!(try_cut(&mut m, block, wall), Err(Refusal::Empty), "it would take the whole wall");
    assert_eq!(try_cut(&mut m, wall, wall), Err(Refusal::SameMember));
    let joint = try_cut(&mut m, block, far).map(|_| ()).err();
    assert_eq!(joint, Some(Refusal::NotTouching));
}

#[test]
fn two_elements_cutting_each_other_do_not_go_round_in_circles() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, wall_along_x());
    let b = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(3.0, -2.0), end: DVec2::new(3.0, 2.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, a, b)));
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, b, a)));
    // each is cut by the other's whole body: the crossing goes from both
    let (va, vb) = (m.evaluate(a).unwrap()[0].solid.volume(), m.evaluate(b).unwrap()[0].solid.volume());
    assert!((va - (6.0 - 0.2) * 0.2 * 3.0).abs() < 1e-9 && (vb - (4.0 - 0.2) * 0.2 * 3.0).abs() < 1e-9, "{va} {vb}");
}

#[test]
fn a_curtain_wall_cut_by_a_beam_loses_the_parts_it_takes() {
    let mut m = Model::new(TileGrid::default());
    let s = add(
        &mut m,
        Shape::System(SystemDef { start: DVec2::ZERO, end: DVec2::new(3.0, 0.0), base: 0.0, height: 3.0, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 }),
    );
    let parts = m.evaluate(s).unwrap().len();
    let b = add(&mut m, beam(DVec3::new(0.75, -1.0, 2.0), DVec3::new(0.75, 1.0, 2.0)));
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, b, s)));
    let cut = m.evaluate(s).unwrap();
    assert_eq!(cut.len(), parts, "the beam cuts a hole in one panel, no part goes");
    let glass: f64 = cut.iter().filter(|p| p.class == "IfcPlate").map(|p| p.solid.volume()).sum();
    assert!((glass - (4.0 * 1.45 * 1.45 * 0.02 - 0.2 * 0.4 * 0.02)).abs() < 1e-9, "{glass}");
}

#[test]
fn a_butt_to_the_profile_connection_runs_the_secondary_on_to_the_web_of_an_i_column() {
    let mut m = Model::new(TileGrid::default());
    let column = add(
        &mut m,
        Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::ISection { height: 0.3, width: 0.3, web: 0.01, flange: 0.02 }, roll: 0.0, role: Default::default() }),
    );
    let b = add(&mut m, beam(DVec3::new(0.0, 0.0, 2.5), DVec3::new(5.0, 0.0, 2.5)));
    // the square butt stops at the flange tips (x = 0.15), 0.2 × 0.4 over 4.85 m
    let square = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, b)));
    assert!((m.evaluate(b).unwrap()[0].solid.volume() - 4.85 * 0.2 * 0.4).abs() < 1e-9);
    // the join that follows the profile is chosen in its place: the beam runs to the web (x = 0.005)
    m.remove(square);
    let joint = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::ButtToProfile, column, b)));
    assert!((m.evaluate(b).unwrap()[0].solid.volume() - 4.995 * 0.2 * 0.4).abs() < 1e-9);
    // it is a join like a butt: no body of its own, no fixity, and it reads back from JSON
    assert!(m.evaluate(joint).unwrap().is_empty());
    assert_eq!(ConnectionKind::ButtToProfile.fixity(), None);
    let json = serde_json::to_string(m.get(joint).unwrap()).unwrap();
    assert!(json.contains("butt_to_profile"), "{json}");
    assert_eq!(&serde_json::from_str::<Element>(&json).unwrap(), m.get(joint).unwrap());
}

#[test]
fn an_end_plate_connection_has_a_body_and_changes_both_members() {
    let mut m = Model::new(TileGrid::default());
    let column = add(
        &mut m,
        Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }),
    );
    let b = add(&mut m, beam(DVec3::new(0.0, 0.0, 2.5), DVec3::new(5.0, 0.0, 2.5)));
    let (column_before, beam_before) = (m.evaluate(column).unwrap()[0].solid.volume(), m.evaluate(b).unwrap()[0].solid.volume());
    let plate = crate::join::EndPlate::default();
    let joint = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::EndPlate(plate), column, b)));
    assert_eq!(m.get(joint).unwrap().class(), "IfcElementAssembly");
    let parts = m.evaluate(joint).unwrap();
    assert_eq!(parts.len(), 9, "a plate, four bolts and the four welds of the beam on the plate");
    // the beam stops at the plate: 0.15 + 0.015 from the column's axis
    let beam_after = m.evaluate(b).unwrap()[0].solid.volume();
    assert!((beam_before - beam_after - 0.165 * 0.2 * 0.4).abs() < 1e-9, "{beam_before} - {beam_after}");
    // the column is drilled for the bolts, 50 mm deep (the holes start at its face)
    let hole = crate::profile::Profile::circle(0.022).unwrap().area();
    let column_after = m.evaluate(column).unwrap()[0].solid.volume();
    assert!((column_before - column_after - 4.0 * hole * 0.05).abs() < 1e-9, "{column_before} - {column_after}");
    // and it reads back from JSON with its sizes
    let json = serde_json::to_string(m.get(joint).unwrap()).unwrap();
    assert!(json.contains("end_plate") && json.contains("0.015"), "{json}");
    assert_eq!(&serde_json::from_str::<Element>(&json).unwrap(), m.get(joint).unwrap());
}

#[test]
fn a_fin_plate_connection_is_a_hinge_with_a_plate_and_bolts_through_the_web() {
    let mut m = Model::new(TileGrid::default());
    let column = add(&mut m, Shape::Linear(LinearDef { start: DVec3::ZERO, end: DVec3::new(0.0, 0.0, 4.0), profile: ProfileDef::steel("HEA 200").unwrap(), roll: 0.0, role: Default::default() }));
    let b = add(&mut m, Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.5), end: DVec3::new(5.0, 0.0, 2.5), profile: ProfileDef::steel("IPE 300").unwrap(), roll: 0.0, role: Default::default() }));
    let free = add(&mut m, Shape::Linear(LinearDef { start: DVec3::new(0.0, 9.0, 2.5), end: DVec3::new(5.0, 9.0, 2.5), profile: ProfileDef::steel("IPE 300").unwrap(), roll: 0.0, role: Default::default() }));
    let whole = m.evaluate(free).unwrap()[0].solid.volume();
    let plate = crate::join::FinPlate::default();
    let kind = ConnectionKind::FinPlate(plate);
    assert_eq!((kind.fixity(), ConnectionKind::EndPlate(Default::default()).fixity(), ConnectionKind::Butt.fixity()), (Some(crate::Fixity::Pinned), Some(crate::Fixity::Rigid), None));
    let joint = add(&mut m, Shape::Connection(ConnectionDef::new(kind, column, b)));
    assert_eq!(m.get(joint).unwrap().class(), "IfcElementAssembly");
    let parts = m.evaluate(joint).unwrap();
    assert_eq!(parts.iter().map(|p| p.class).collect::<Vec<_>>(), ["IfcPlate", "IfcMechanicalFastener", "IfcMechanicalFastener", "IfcMechanicalFastener", "IfcFastener", "IfcFastener"], "a plate, three bolts and a weld on each side of the plate");
    // the plate: 240 by 10 with three 22 mm holes, from the web of the HEA 200 (6.5 mm, 96.75 mm
    // behind its flanges' tips) to 90 mm past those tips: welded to steel, not hanging free
    let hole = crate::profile::Profile::circle(0.022).unwrap().area();
    assert!((parts[0].solid.volume() - ((0.09 + 0.09675) * 0.24 - 3.0 * hole) * 0.01).abs() < 1e-9, "{}", parts[0].solid.volume());
    assert!((parts[0].solid.bounds().0.x - 0.00325).abs() < 1e-6, "{:?}", parts[0].solid.bounds());
    // against the web's side: an IPE 300's web is 7.1 mm, so the plate lies from y = 3.55 mm
    let (lo, hi) = parts[0].solid.positions.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.y.abs()), hi.max(p.y.abs())));
    assert!((lo - 0.00355).abs() < 1e-4 && (hi - 0.01355).abs() < 1e-4, "{lo} {hi}");
    // the beam is shorter than a free one and its web is drilled
    let joined = m.evaluate(b).unwrap()[0].solid.volume();
    assert!(joined < whole - 3.0 * hole * 0.007, "{joined} {whole}");
    // a plate too high for the profile is refused
    let high = ConnectionKind::FinPlate(crate::join::FinPlate { rows: 5, ..plate });
    let mut changed = m.get(joint).unwrap().clone();
    changed.shape = Shape::Connection(ConnectionDef::new(high, column, b));
    assert_eq!(m.replace(changed), Err(Refusal::BoltsDoNotFit));
    let json = serde_json::to_string(m.get(joint).unwrap()).unwrap();
    assert!(json.contains("fin_plate"), "{json}");
    assert_eq!(&serde_json::from_str::<Element>(&json).unwrap(), m.get(joint).unwrap());
}

#[test]
fn a_connection_with_a_stiffness_is_semi_rigid_and_keeps_it_in_a_file() {
    let mut m = Model::default();
    let column = add(&mut m, bar_of(0.3, 0.3, DVec3::ZERO, DVec3::new(0.0, 0.0, 6.0)));
    let beam = add(&mut m, bar_of(0.2, 0.4, DVec3::new(0.0, 0.0, 3.0), DVec3::new(5.0, 0.0, 3.0)));
    let plain = ConnectionDef::new(ConnectionKind::EndPlate(Default::default()), column, beam);
    assert_eq!(plain.fixity(), Some(crate::Fixity::Rigid));
    assert!(serde_json::to_value(&plain).unwrap().get("stiffness").is_none(), "written only where it is given");
    let sprung = ConnectionDef { stiffness: Some(25_000.0), ..plain.clone() };
    assert_eq!(sprung.fixity(), Some(crate::Fixity::SemiRigid));
    assert_eq!(serde_json::from_value::<ConnectionDef>(serde_json::to_value(&sprung).unwrap()).unwrap(), sprung);
    // a butt says nothing to the analysis, whatever is typed on it
    assert_eq!(ConnectionDef { kind: ConnectionKind::Butt, ..sprung.clone() }.fixity(), None);
    let of = |stiffness: f64| Element::in_project(&TileGrid::default(), "Joint", None, Shape::Connection(ConnectionDef { stiffness: Some(stiffness), ..plain.clone() }));
    assert_eq!(m.add(of(0.0)), Err(Refusal::NotPositive));
    assert!(m.add(of(25_000.0)).is_ok());
}

#[test]
fn a_splice_and_a_base_plate_are_assemblies_with_their_fixity() {
    let mut m = Model::new(TileGrid::default());
    let steel = |a: DVec3, b: DVec3, name: &str| Shape::Linear(LinearDef { role: Default::default(), start: a, end: b, profile: ProfileDef::steel(name).unwrap(), roll: 0.0 });
    // two beams in one line: joined by nothing of themselves, spliced on request
    let a = add(&mut m, steel(DVec3::new(0.0, 0.0, 3.0), DVec3::new(4.0, 0.0, 3.0), "IPE 300"));
    let b = add(&mut m, steel(DVec3::new(4.0, 0.0, 3.0), DVec3::new(9.0, 0.0, 3.0), "IPE 300"));
    assert!(joints(&m).is_empty());
    let before = m.evaluate(a).unwrap()[0].solid.volume();
    let kind = ConnectionKind::Splice(crate::join::EndPlate::default());
    assert_eq!(kind.fixity(), Some(crate::Fixity::Rigid));
    let splice = add(&mut m, Shape::Connection(ConnectionDef::new(kind, a, b)));
    assert_eq!(m.get(splice).unwrap().class(), "IfcElementAssembly");
    assert_eq!(m.evaluate(splice).unwrap().len(), 14, "two plates, four bolts and four welds on each plate");
    assert!(m.evaluate(a).unwrap()[0].solid.volume() < before, "the beam makes room for its plate");
    // a steel column on a concrete pile: a base plate, a hinge to the analysis
    let pile = add(&mut m, Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(20.0, 0.0, -8.0), end: DVec3::new(20.0, 0.0, 0.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0 }));
    let column = add(&mut m, steel(DVec3::new(20.0, 0.0, 0.0), DVec3::new(20.0, 0.0, 3.0), "HEA 200"));
    let kind = ConnectionKind::BasePlate(crate::join::BasePlate::default());
    assert_eq!(kind.fixity(), Some(crate::Fixity::Pinned));
    let base = add(&mut m, Shape::Connection(ConnectionDef::new(kind, pile, column)));
    let parts = m.evaluate(base).unwrap();
    assert_eq!(parts.iter().filter(|p| p.class == "IfcMechanicalFastener").count(), 4);
    assert!(parts.iter().any(|p| p.material.as_deref() == Some("grout")));
    let (lo, _) = m.evaluate(column).unwrap()[0].solid.bounds();
    assert!((lo.z - 0.05).abs() < 1e-9, "the column stands on grout and plate: {lo}");
    let json = serde_json::to_string(m.get(base).unwrap()).unwrap();
    assert!(json.contains("base_plate"), "{json}");
    assert_eq!(&serde_json::from_str::<Element>(&json).unwrap(), m.get(base).unwrap());
    // a splice of members at an angle is refused
    let c = add(&mut m, steel(DVec3::new(30.0, 0.0, 3.0), DVec3::new(34.0, 0.0, 3.0), "IPE 300"));
    let d = add(&mut m, steel(DVec3::new(34.0, 0.0, 3.0), DVec3::new(34.0, 4.0, 3.0), "HEA 200"));
    let grid = m.grid;
    let bent = Element::in_project(&grid, "c", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Splice(Default::default()), c, d)));
    assert_eq!(m.add(bent).map(|_| ()), Err(Refusal::NotInLine));
}

fn joints(m: &Model) -> Vec<ConnectionDef> {
    m.iter()
        .filter_map(|e| match &e.shape {
            Shape::Connection(c) => Some(c.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn members_drawn_to_meet_are_joined_automatically() {
    let mut m = Model::new(TileGrid::default());
    // two beams of one profile at a corner: a mitre
    let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
    add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
    let (added, removed) = m.update_joins("Joint", None);
    assert_eq!((added.len(), removed.len()), (1, 0));
    assert_eq!(joints(&m)[0].kind, ConnectionKind::Mitre);
    assert_eq!(m.get(added[0]).unwrap().name, "Joint 1");
    // a third ending on the first's side: a butt, the first runs through
    let c = add(&mut m, beam(DVec3::new(2.0, -3.0, 0.0), DVec3::new(2.0, 0.0, 0.0)));
    let (added, _) = m.update_joins("Joint", None);
    assert_eq!(added.len(), 1);
    let butt = joints(&m).into_iter().find(|j| j.secondary == c).unwrap();
    assert_eq!((butt.kind, butt.primary), (ConnectionKind::Butt, a));
    // nothing more to join: running again adds nothing
    assert_eq!(m.update_joins("Joint", None), (Vec::new(), Vec::new()));
    // the node of the mitre is the corner
    let mitre = m.iter().find(|e| matches!(&e.shape, Shape::Connection(j) if j.kind == ConnectionKind::Mitre)).unwrap().id;
    assert!((m.join_node(mitre).unwrap() - DVec3::new(4.0, 0.0, 0.0)).length() < 1e-12);
}

#[test]
fn a_larger_profile_runs_through_and_a_straight_line_gets_no_join() {
    let mut m = Model::new(TileGrid::default());
    let column = add(
        &mut m,
        Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 0.0), end: DVec3::new(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() }),
    );
    let b = add(&mut m, beam(DVec3::new(0.0, 0.0, 3.0), DVec3::new(5.0, 0.0, 3.0)));
    add(&mut m, beam(DVec3::new(5.0, 0.0, 3.0), DVec3::new(9.0, 0.0, 3.0)));
    let (added, _) = m.update_joins("Joint", None);
    assert_eq!(added.len(), 1, "the beams in one line get none");
    let j = &joints(&m)[0];
    assert_eq!((j.kind, j.primary, j.secondary), (ConnectionKind::Butt, column, b));
}

#[test]
fn a_pile_cap_stays_whole_and_the_beams_stop_at_its_sides() {
    let mut m = Model::new(TileGrid::default());
    let member = |a: DVec3, b: DVec3, width: f64, height: f64| Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width, height }, roll: 0.0, role: Default::default() });
    let block = add(&mut m, member(DVec3::new(0.0, 0.0, -1.47), DVec3::new(0.0, 0.0, -0.27), 2.2, 2.2));
    // one through it, one that ends in it beside its middle, and one that passes it
    let through = add(&mut m, member(DVec3::new(-3.0, 0.0, -0.57), DVec3::new(3.0, 0.0, -0.57), 0.6, 0.6));
    let into = add(&mut m, member(DVec3::new(0.6, 0.7, -0.57), DVec3::new(0.6, 4.0, -0.57), 0.6, 0.6));
    let past = add(&mut m, member(DVec3::new(-3.0, 1.5, -0.57), DVec3::new(-1.2, 1.5, -0.57), 0.6, 0.6));
    m.update_joins("Joint", None);
    let volume = |m: &Model, id| m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    assert!((volume(&m, block) - 2.2 * 2.2 * 1.2).abs() < 1e-9, "{}", volume(&m, block));
    assert!((volume(&m, through) - 0.36 * 3.8).abs() < 1e-9, "{}", volume(&m, through));
    assert!((volume(&m, into) - 0.36 * 2.9).abs() < 1e-9, "{}", volume(&m, into));
    assert!((volume(&m, past) - 0.36 * 1.8).abs() < 1e-9);
    // the one that ends in it is joined to it as to any member it ends on
    assert_eq!(joints(&m).iter().map(|c| (c.kind, c.primary, c.secondary)).collect::<Vec<_>>(), [(ConnectionKind::Butt, block, into), (ConnectionKind::Cut, block, through)]);
    assert_eq!(m.update_joins("Joint", None), (Vec::new(), Vec::new()), "once");
    // moved aside, the beams are whole again
    let mut e = m.get(block).unwrap().clone();
    e.shape = member(DVec3::new(20.0, 0.0, -1.47), DVec3::new(20.0, 0.0, -0.27), 2.2, 2.2);
    m.replace(e).unwrap();
    assert_eq!(m.update_joins("Joint", Some(&[block])).1.len(), 2);
    assert!((volume(&m, through) - 0.36 * 6.0).abs() < 1e-9);
}

#[test]
fn only_meetings_of_what_changed_are_joined() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
    let b = add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
    let c = add(&mut m, beam(DVec3::new(10.0, 0.0, 0.0), DVec3::new(10.0, 3.0, 0.0)));
    assert!(m.update_joins("Joint", Some(&[c])).0.is_empty(), "c meets nothing");
    assert_eq!(m.update_joins("Joint", Some(&[b])).0.len(), 1, "b meets a");
    let _ = a;
}

#[test]
fn looking_only_at_what_changed_gives_the_joins_of_the_whole() {
    // a frame of four bays drawn beam by beam, then members moved and taken away: after every
    // step the joins are those found by going over the whole model
    let line = |a: (f64, f64), b: (f64, f64)| beam(DVec3::new(a.0, a.1, 0.0), DVec3::new(b.0, b.1, 0.0));
    let mut lines = Vec::new();
    for k in 0..5 {
        let at = k as f64 * 3.0;
        lines.push(line((at, 0.0), (at, 6.0)));
        if k > 0 {
            lines.extend([line((at - 3.0, 0.0), (at, 0.0)), line((at - 3.0, 2.0), (at, 2.0)), line((at, 6.0), (at - 3.0, 6.0))]);
        }
    }
    let (mut quick, mut whole) = (Model::new(TileGrid::default()), Model::new(TileGrid::default()));
    let seen = |m: &Model| {
        let mut found: Vec<_> = joints(m).into_iter().map(|j| (format!("{:?}", j.kind), j.primary, j.secondary)).collect();
        found.sort();
        found
    };
    let step = |quick: &mut Model, whole: &mut Model, changed: ElementId, what: &str| {
        let (a, b) = (quick.update_joins("Joint", Some(&[changed])), whole.update_joins("Joint", None));
        assert_eq!((a.0.len(), a.1.len()), (b.0.len(), b.1.len()), "{what}");
        assert_eq!(seen(quick), seen(whole), "{what}");
    };
    let mut ids = Vec::new();
    for shape in lines {
        let id = add(&mut quick, shape.clone());
        assert_eq!(add(&mut whole, shape), id);
        step(&mut quick, &mut whole, id, "drawn");
        ids.push(id);
    }
    assert!(seen(&quick).len() > 12, "{:?}", seen(&quick));
    for (k, by) in [(4, DVec3::new(0.0, 1.0, 0.0)), (0, DVec3::new(-1.0, 0.0, 0.0)), (0, DVec3::new(1.0, 0.0, 0.0))] {
        for m in [&mut quick, &mut whole] {
            let mut moved = m.get(ids[k]).unwrap().clone();
            moved.translate(&m.grid, by);
            m.replace(moved).unwrap();
        }
        step(&mut quick, &mut whole, ids[k], "moved");
    }
    for m in [&mut quick, &mut whole] {
        m.elements.remove(&ids[8]);
        // (behind the back of what elements are found by)
        m.index = Kept::default();
    }
    step(&mut quick, &mut whole, ids[8], "taken away");
}

#[test]
fn a_join_goes_when_its_members_part() {
    let mut m = Model::new(TileGrid::default());
    add(&mut m, beam(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)));
    let b = add(&mut m, beam(DVec3::new(4.0, 0.0, 0.0), DVec3::new(4.0, 3.0, 0.0)));
    m.update_joins("Joint", None);
    let mut moved = m.get(b).unwrap().clone();
    moved.translate(&m.grid, DVec3::new(1.0, 0.0, 0.0));
    m.replace(moved).unwrap();
    let (added, removed) = m.update_joins("Joint", None);
    assert_eq!((added.len(), removed.len()), (0, 1));
    assert!(joints(&m).is_empty());
}

#[test]
fn windows_that_overlap_are_both_cut_out_of_their_wall() {
    use crate::element::OpeningKind;
    let wall = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(1.0, 2.0), end: DVec2::new(7.0, 5.0), base: 0.5, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let u = DVec2::new(2.0, 1.0).normalize();
    let hole = |along: f64, sill: f64, w: f64, h: f64, kind| Shape::Point(PointDef { at: (DVec2::new(1.0, 2.0) + u * along).extend(0.5 + sill), rotation: u.to_angle(), size: DVec3::new(w, 0.04, h), opening: Some(kind), mirrored: false, role: Default::default() });
    let mut m = Model::new(TileGrid::default());
    let id = add(&mut m, wall);
    let volume = |m: &Model| m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let whole = volume(&m);
    // a window from 1.0 to 2.2, the same one from 0.3 to 1.6 over it, one beside them, a door
    // that overlaps that one
    add(&mut m, hole(1.5, 1.0, 1.2, 1.2, OpeningKind::Window));
    add(&mut m, hole(1.5, 0.3, 1.2, 1.3, OpeningKind::Window));
    assert!((volume(&m) - (whole - 0.2 * 1.2 * 1.9)).abs() < 1e-6, "{}", volume(&m));
    add(&mut m, hole(4.0, 1.0, 1.0, 1.0, OpeningKind::Window));
    add(&mut m, hole(4.6, 0.0, 1.0, 2.1, OpeningKind::Door));
    assert!((volume(&m) - (whole - 0.2 * (1.2 * 1.9 + 0.6 * 1.0 + 2.1))).abs() < 1e-6, "{}", volume(&m));
    // a wall on a bed of mortar: a door that stands on the floor opens it from its foot, and
    // one on the floor over it, that starts at the wall's top, leaves the others alone
    let mut m = Model::new(TileGrid::default());
    let id = add(&mut m, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(7.0, 0.0), base: 11.32, height: 3.28 }, thickness: 0.2, openings: Vec::new(), build_up: None }));
    let at = |x: f64, z: f64, h: f64| Shape::Point(PointDef { at: DVec3::new(x, 0.0, z), rotation: 0.0, size: DVec3::new(1.1, 0.04, h), opening: Some(OpeningKind::Window), mirrored: false, role: Default::default() });
    for shape in [at(1.0, 12.3, 1.26), at(3.0, 11.3, 2.12), at(5.0, 14.6, 1.0), at(5.0, 14.6 - 1e-10, 1.0)] {
        add(&mut m, shape);
    }
    assert_eq!(m.openings_of(id).len(), 2, "{:?}", m.openings_of(id));
    let volume = m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    assert!((volume - 0.2 * (7.0 * 3.28 - 1.1 * (1.26 + 2.1))).abs() < 1e-6, "{volume}");
}

#[test]
fn a_door_cuts_the_wall_it_stands_in_and_moved_to_another_the_first_closes() {
    use crate::element::OpeningKind;
    let wall = |y: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(0.0, y), end: DVec2::new(6.0, y), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let door = |x: f64, y: f64, rotation: f64| Shape::Point(PointDef { at: DVec3::new(x, y, 0.0), rotation, size: DVec3::new(0.9, 0.04, 2.1), opening: Some(OpeningKind::Door), mirrored: false, role: Default::default() });
    let mut m = Model::new(TileGrid::default());
    let (south, north) = (add(&mut m, wall(0.0)), add(&mut m, wall(4.0)));
    let whole = 6.0 * 0.2 * 3.0;
    let hole = 0.9 * 0.2 * 2.1;
    let volume = |m: &Model, id| m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let id = add(&mut m, door(2.0, 0.05, 0.0));
    assert_eq!(m.get(id).unwrap().class(), "IfcDoor");
    // the door is a frame of three members and a leaf; a window a frame of four and a pane of glass
    let parts = m.evaluate(id).unwrap();
    assert_eq!((parts.len(), parts.iter().filter(|p| p.material.is_some()).count()), (4, 0));
    let window = add(&mut m, Shape::Point(PointDef { at: DVec3::new(4.5, 0.0, 0.9), rotation: 0.0, size: DVec3::new(1.2, 0.04, 1.2), opening: Some(OpeningKind::Window), mirrored: false, role: Default::default() }));
    let parts = m.evaluate(window).unwrap();
    assert_eq!(parts.len(), 5);
    let glass: Vec<_> = parts.iter().filter(|p| p.material.as_deref() == Some("glass")).collect();
    assert!(glass.len() == 1 && glass[0].class == "IfcPlate" && (glass[0].solid.volume() - 1.08 * 1.08 * 0.02).abs() < 1e-9);
    m.remove(window);
    assert!((volume(&m, south) - (whole - hole)).abs() < 1e-9 && (volume(&m, north) - whole).abs() < 1e-9);
    assert_eq!(m.openings_of(south), vec![Opening { along: 1.55, sill: 0.0, width: 0.9, height: 2.1, framing: None }]);
    // moved into the north wall: the south wall closes, the north one opens
    let mut moved = m.get(id).unwrap().clone();
    moved.shape = door(3.0, 4.0, std::f64::consts::PI);
    m.replace(moved).unwrap();
    assert!((volume(&m, south) - whole).abs() < 1e-9 && (volume(&m, north) - (whole - hole)).abs() < 1e-9);
    // square to the wall, beside it, or out past its end it cuts nothing; the wall stays whole
    for (x, y, rotation) in [(3.0, 4.0, 1.5), (3.0, 4.5, 0.0), (5.8, 4.0, 0.0)] {
        let mut e = m.get(id).unwrap().clone();
        e.shape = door(x, y, rotation);
        m.replace(e).unwrap();
        assert!((volume(&m, north) - whole).abs() < 1e-9, "{x} {y} {rotation}");
    }
    // the wall removed, the door still stands
    let mut back = m.get(id).unwrap().clone();
    back.shape = door(3.0, 4.0, 0.0);
    m.replace(back).unwrap();
    m.remove(north);
    assert!(m.get(id).is_some() && m.evaluate(id).is_ok());
}

#[test]
fn a_model_round_trips_through_json() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, beam(DVec3::new(1000.5, 2.0, 0.0), DVec3::new(1004.5, 2.0, 0.0)));
    let b = add(&mut m, beam(DVec3::new(1004.5, 2.0, 0.0), DVec3::new(1004.5, 5.0, 0.0)));
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b)));
    let json = serde_json::to_string(&m).unwrap();
    let back: Model = serde_json::from_str(&json).unwrap();
    assert_eq!(back, m);
    assert_eq!(back.evaluate(a), m.evaluate(a));
}

/// A rectangular duct 400 × 200, 1 mm of sheet, from `start` to `end`.
fn duct(start: DVec3, end: DVec3) -> Shape {
    let shape = bim_library::ProfileShape::Rhs { h: 0.2, b: 0.4, t: 0.001, r_out: 0.0, r_in: 0.0 };
    Shape::Linear(LinearDef { start, end, profile: ProfileDef::Catalogue { designation: "400×200".into(), shape }, roll: 0.0, role: crate::element::LinearRole::Duct })
}

#[test]
fn two_ducts_that_meet_at_a_corner_get_a_bend_and_one_that_ends_on_another_a_tee() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    let b = add(&mut m, duct(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 3.0, 2.6)));
    let branch = add(&mut m, duct(DVec3::new(2.0, 0.0, 2.6), DVec3::new(2.0, -2.0, 2.6)));
    assert_eq!(m.get(a).unwrap().class(), "IfcDuctSegment");
    let (added, _) = m.update_joins("Fitting", None);
    assert_eq!(added.len(), 2, "a bend and a tee");
    let kinds: Vec<ConnectionKind> = added.iter().map(|id| match &m.get(*id).unwrap().shape { Shape::Connection(c) => c.kind, other => panic!("{other:?}") }).collect();
    let bend = added[kinds.iter().position(|k| matches!(k, ConnectionKind::Bend(_))).expect("a bend")];
    let tee = added[kinds.iter().position(|k| matches!(k, ConnectionKind::Tee(_))).expect("a tee")];
    assert_eq!(m.get(bend).unwrap().class(), "IfcDuctFitting");
    // a quarter turn is one closed hollow solid of the fitting's class
    let parts = m.evaluate(bend).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!((parts[0].class, parts[0].solid.check()), ("IfcDuctFitting", Ok(())));
    assert!(parts[0].solid.volume() > 0.0 && parts[0].solid.volume() < 0.1 * 0.4 * 0.2 * 0.4 * std::f64::consts::FRAC_PI_2, "hollow: {}", parts[0].solid.volume());
    // the radius is once the width (0.4): both ducts stop 0.4 from the corner
    let (lo, hi) = m.evaluate(a).unwrap()[0].solid.bounds();
    assert!((hi.x - 3.6).abs() < 1e-9 && lo.x.abs() < 1e-9, "{lo} {hi}");
    let (lo, _) = m.evaluate(b).unwrap()[0].solid.bounds();
    assert!((lo.y - 0.4).abs() < 1e-9, "{lo}");
    // the bend stays within the corner's square, and reaches both ducts
    let (lo, hi) = parts.iter().map(|p| p.solid.bounds()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d))).unwrap();
    assert!((lo.x - 3.6).abs() < 1e-9 && (hi.y - 0.4).abs() < 1e-9 && hi.x <= 4.2 + 0.003 && lo.y >= -0.2 - 0.003, "{lo} {hi}");
    // the main has a hole where the branch leaves it: it is the wall of one side there, as wide
    // and as high as the branch is inside
    let Shape::Linear(LinearDef { profile, .. }) = &m.get(a).unwrap().shape else { panic!("a duct") };
    let section = profile.profile().unwrap();
    let (lo, hi) = section.holes()[0].iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let (inside, wall) = (hi - lo, 0.2 - hi.x);
    let whole = section.area() * 3.6;
    let cut = whole - m.evaluate(a).unwrap()[0].solid.volume();
    assert!((cut - inside.x * inside.y * wall).abs() < 1e-7, "{cut} {inside} {wall}");
    // the branch stops 0.1 short of the main's side (at y = −0.2), and the tee's branch fills that
    let (_, hi) = m.evaluate(branch).unwrap()[0].solid.bounds();
    assert!((hi.y + 0.3).abs() < 1e-9, "{hi}");
    let tee_parts = m.evaluate(tee).unwrap();
    let (lo, hi) = tee_parts[0].solid.bounds();
    assert!(tee_parts.len() == 1 && (lo.y + 0.3).abs() < 1e-9 && (hi.y + 0.2).abs() < 1e-9, "{lo} {hi}");
    // a structural beam meeting a duct gets no fitting
    let mut m = Model::new(TileGrid::default());
    add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    add(&mut m, beam(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 3.0, 2.6)));
    let (added, _) = m.update_joins("Joint", None);
    assert!(added.iter().all(|id| matches!(&m.get(*id).unwrap().shape, Shape::Connection(c) if !matches!(c.kind, ConnectionKind::Bend(_) | ConnectionKind::Tee(_)))));
}

#[test]
fn a_tee_leaves_its_run_straight_on_a_collar_widening_or_at_a_slant() {
    use join::{Tee, TeeMake};
    let made = |m: &mut Model, joint: ElementId, tee: Tee| {
        let mut e = m.get(joint).unwrap().clone();
        let Shape::Connection(c) = e.shape else { panic!("a tee") };
        e.shape = Shape::Connection(ConnectionDef { kind: ConnectionKind::Tee(tee), ..c });
        m.replace(e.clone())?;
        assert_eq!(serde_json::from_value::<Element>(serde_json::to_value(&e).unwrap()).unwrap(), e);
        m.evaluate(joint)
    };
    // a duct 0.4 wide, and one like it from the middle of its side at y = −0.2
    let mut m = Model::new(TileGrid::default());
    let main = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    let branch = add(&mut m, duct(DVec3::new(2.0, 0.0, 2.6), DVec3::new(2.0, -2.0, 2.6)));
    let joint = m.update_joins("Fitting", None).0[0];
    let straight = m.evaluate(main).unwrap()[0].solid.volume();
    let of = |make, turned| Tee { make, turned, ..Tee::of(crate::LinearRole::Duct) };
    for (tee, from, to) in [
        (of(TeeMake::Straight, false), 1.8, 2.2),
        (of(TeeMake::Saddle, false), 1.77, 2.23),
        (of(TeeMake::Shoe, false), 1.8, 2.3),
        (of(TeeMake::Shoe, true), 1.7, 2.2),
        (of(TeeMake::Cone, false), 1.75, 2.25),
        (of(TeeMake::Wye, false), 1.8, 2.3),
        (of(TeeMake::Wye, true), 1.7, 2.2),
    ] {
        let parts = made(&mut m, joint, tee).unwrap();
        let (lo, hi) = parts[0].solid.bounds();
        assert_eq!((parts.len(), parts[0].class, parts[0].solid.check()), (1, "IfcDuctFitting", Ok(())), "{tee:?}");
        // from the side of the one to the end of the other, no higher than the duct it is on
        assert!((lo - DVec3::new(from, -0.3, 2.5)).length() < 1e-6 && (hi - DVec3::new(to, -0.2, 2.7)).length() < 1e-6, "{tee:?} {lo} {hi}");
        assert!((m.evaluate(branch).unwrap()[0].solid.bounds().1.y + 0.3).abs() < 1e-9);
        // what widens has a wider hole under it, the rest one as wide as the branch
        let left = m.evaluate(main).unwrap()[0].solid.volume();
        assert_eq!(left < straight - 1e-7, matches!(tee.make, TeeMake::Shoe | TeeMake::Cone), "{tee:?} {left} {straight}");
    }
    // on the end of the run there is no room to lean over it
    let mut m = Model::new(TileGrid::default());
    add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    add(&mut m, duct(DVec3::new(3.75, 0.0, 2.6), DVec3::new(3.75, -2.0, 2.6)));
    let joint = m.update_joins("Fitting", None).0[0];
    assert!(made(&mut m, joint, of(TeeMake::Wye, false)).is_err() && made(&mut m, joint, of(TeeMake::Wye, true)).is_ok());

    // on a round pipe each stands on its round face
    let mut m = Model::new(TileGrid::default());
    add(&mut m, pipe(DVec3::new(0.0, 0.0, 1.0), DVec3::new(4.0, 0.0, 1.0)));
    add(&mut m, pipe(DVec3::new(2.0, 0.0, 1.0), DVec3::new(2.0, 0.0, 3.0)));
    let joint = m.update_joins("Fitting", None).0[0];
    for make in TeeMake::ALL {
        let parts = made(&mut m, joint, Tee { make, ..Tee::of(crate::LinearRole::Pipe) }).unwrap();
        let (lo, _) = parts[0].solid.bounds();
        assert_eq!((parts.len(), parts[0].solid.check()), (1, Ok(())), "{make:?}");
        assert!(lo.z < 1.02 && lo.z > 1.0 - 1e-6, "{make:?} {lo}");
    }
}

#[test]
fn a_bend_is_round_of_straight_pieces_or_one_sharp_corner() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    add(&mut m, duct(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 3.0, 2.6)));
    let bend = m.update_joins("Fitting", None).0[0];
    let section = m.get(a).map(|e| match &e.shape { Shape::Linear(l) => l.profile.profile().unwrap().area(), _ => panic!("a duct") }).unwrap();
    let mut volumes = Vec::new();
    for (make, sides) in [(join::BendMake::Smooth, 6), (join::BendMake::Segments, 4), (join::BendMake::Mitre, 2)] {
        let mut e = m.get(bend).unwrap().clone();
        e.shape = Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(join::Bend { make, ..join::Bend::of(crate::LinearRole::Duct) }), ..match e.shape { Shape::Connection(c) => c, _ => panic!("a bend") } });
        m.replace(e.clone()).unwrap();
        assert_eq!(serde_json::from_value::<Element>(serde_json::to_value(&e).unwrap()).unwrap(), e);
        // the runs stop where they did: at the width of the duct from the corner
        assert!((m.evaluate(a).unwrap()[0].solid.bounds().1.x - 3.6).abs() < 1e-9);
        let parts = m.evaluate(bend).unwrap();
        assert_eq!((parts.len(), parts[0].solid.check()), (1, Ok(())), "{make:?}");
        // two ends, and four sides outside and inside for each straight piece
        assert_eq!(parts[0].solid.faces.len(), 2 + 8 * sides, "{make:?}");
        volumes.push(parts[0].solid.volume() / section);
    }
    // a mitre is as long as the two legs of the corner, the round one as its arc
    assert!((volumes[2] - 0.8).abs() < 1e-6, "{volumes:?}");
    assert!(volumes[0] < volumes[1] && volumes[1] < volumes[2] && (volumes[0] - 0.4 * std::f64::consts::FRAC_PI_2).abs() < 0.01, "{volumes:?}");
    // and reaches the outer corner of the two ducts
    let (_, hi) = m.evaluate(bend).unwrap()[0].solid.bounds();
    assert!((hi.x - 4.2).abs() < 1e-9, "{hi}");
}

#[test]
fn a_cap_closes_an_open_end_until_a_run_meets_it() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    assert_eq!(m.open_service_ends(a).len(), 2);
    let cap = |at_end| Shape::Connection(ConnectionDef::new(ConnectionKind::Cap(join::Cap { at_end, ..join::Cap::of(crate::LinearRole::Duct) }), a, a));
    let (start, end) = (add(&mut m, cap(false)), add(&mut m, cap(true)));
    assert!(m.open_service_ends(a).is_empty());
    // each is a closed piece of 20 mm within the duct's own length, and the duct stops at it
    for (id, from, to) in [(start, 0.0, 0.02), (end, 3.98, 4.0)] {
        let parts = m.evaluate(id).unwrap();
        let (lo, hi) = parts[0].solid.bounds();
        assert!(parts.len() == 1 && (lo.x - from).abs() < 1e-9 && (hi.x - to).abs() < 1e-9, "{lo} {hi}");
        assert!((parts[0].solid.volume() - 0.02 * (hi.y - lo.y) * (hi.z - lo.z)).abs() < 1e-9, "no hole through it");
        assert_eq!(m.get(id).unwrap().class(), "IfcDuctFitting");
    }
    let (lo, hi) = m.evaluate(a).unwrap()[0].solid.bounds();
    assert!((lo.x - 0.02).abs() < 1e-9 && (hi.x - 3.98).abs() < 1e-9, "{lo} {hi}");
    let back: Element = serde_json::from_value(serde_json::to_value(m.get(end).unwrap()).unwrap()).unwrap();
    assert_eq!(&back, m.get(end).unwrap());
    // a duct drawn on from the end takes the cap's place with a bend; the other cap stays
    let b = add(&mut m, duct(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 3.0, 2.6)));
    let (added, removed) = m.update_joins("Fitting", Some(&[b]));
    assert_eq!(removed, [end]);
    assert!(matches!(&m.get(added[0]).unwrap().shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::Bend(_))));
    assert!(m.get(start).is_some() && m.open_service_ends(a).is_empty() && m.open_service_ends(b).len() == 1);
    // a beam has no end to cap
    let beam = add(&mut m, beam(DVec3::new(0.0, 9.0, 0.0), DVec3::new(4.0, 9.0, 0.0)));
    let on_beam = Element::in_project(&m.grid, "Cap", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Cap(join::Cap::of(crate::LinearRole::Pipe)), beam, beam)));
    assert_eq!(m.add(on_beam), Err(Refusal::NotLinear));
}

#[test]
fn a_cap_is_moved_with_the_end_it_closes() {
    let mut m = Model::new(TileGrid::default());
    let (from, to) = (DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6));
    let a = add(&mut m, duct(from, to));
    for (at_end, at) in [(false, from), (true, to)] {
        let cap = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cap(join::Cap { at_end, ..join::Cap::of(crate::LinearRole::Duct) }), a, a)));
        assert_eq!(m.movable_node(cap), Some(at));
        let mut moved = m.clone();
        moved.edit_connected(vec![], &[(cap, DVec3::Y)]).unwrap();
        let line = moved.member(a).unwrap();
        let by = |end: bool| if end == at_end { DVec3::Y } else { DVec3::ZERO };
        assert_eq!((line.start, line.end), (from + by(false), to + by(true)), "the other end stays");
    }
}

#[test]
fn a_run_made_two_shares_out_its_cap_and_the_hole_it_makes() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    let cap = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cap(join::Cap { at_end: true, ..join::Cap::of(crate::LinearRole::Duct) }), a, a)));
    // a block round the duct at 3 m, out of which it is cut
    let block = add(&mut m, Shape::Linear(LinearDef { start: DVec3::new(3.0, 0.0, 2.0), end: DVec3::new(3.0, 0.0, 3.2), profile: ProfileDef::Rectangle { width: 0.8, height: 0.8 }, roll: 0.0, role: Default::default() }));
    let cut = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, a, block)));
    let left = |m: &Model| m.evaluate(block).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let (hollow, members) = (left(&m), |m: &Model, id: ElementId| match &m.get(id).unwrap().shape { Shape::Connection(c) => (c.primary, c.secondary), _ => panic!("a connection") });
    // (the sheet of the duct, 1 mm thick, is taken out of it)
    assert!(hollow < 0.8 * 0.8 * 1.2 - 5e-4, "{hollow}");
    let at = |x: f64| DVec3::new(x, 0.0, 2.6);
    // before the block: cap and hole are of the second part
    let mut one = m.clone();
    let b = one.part_in_two(a, at(1.0), at(1.0), "Duct 2").unwrap();
    assert_eq!((members(&one, cap), members(&one, cut)), ((b, b), (b, block)));
    assert!((left(&one) - hollow).abs() < 1e-9);
    // in the block: the two parts make the hole together
    let mut two = m.clone();
    let b = two.part_in_two(a, at(3.0), at(3.0), "Duct 2").unwrap();
    assert_eq!((members(&two, cap), members(&two, cut)), ((b, b), (a, block)));
    assert!((left(&two) - hollow).abs() < 1e-9, "{} {hollow}", left(&two));
    // a part shorter than nothing is refused, and nothing is changed
    let before = m.clone();
    assert!(m.part_in_two(a, at(4.0), at(4.0), "Duct 2").is_err());
    assert_eq!(m, before);
}

#[test]
fn runs_beside_each_other_get_one_fitting_flush_or_bent() {
    let small = |y: f64| Shape::Linear(LinearDef {
        start: DVec3::new(4.0, y, 2.6),
        end: DVec3::new(8.0, y, 2.6),
        profile: ProfileDef::Catalogue { designation: "ø200".into(), shape: bim_library::ProfileShape::Chs { d: 0.2, t: 0.001 } },
        roll: 0.0,
        role: crate::element::LinearRole::Duct,
    });
    // the duct is 400 wide: a round one of 200 that lies 100 aside has a side in line with it
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    let b = add(&mut m, small(0.1));
    let (added, _) = m.update_joins("Fitting", None);
    assert_eq!(added.len(), 1);
    let Shape::Connection(c) = &m.get(added[0]).unwrap().shape else { panic!() };
    assert!(matches!(c.kind, ConnectionKind::Transition(join::Transition { offset: Some(join::Offset::Straight), .. })));
    let (lo, hi) = m.evaluate(added[0]).unwrap()[0].solid.bounds();
    assert!((lo.x - 3.85).abs() < 1e-9 && (hi.x - 4.15).abs() < 1e-9 && (lo.y + 0.2).abs() < 1e-6 && (hi.y - 0.2).abs() < 1e-6, "{lo} {hi}");
    assert!(m.open_service_ends(a).len() == 1 && m.open_service_ends(b).len() == 1, "the ends it joins are closed");
    // not flush, two lines stay apart by themselves
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    let b = add(&mut m, duct(DVec3::new(4.5, 0.7, 2.6), DVec3::new(8.0, 0.7, 2.6)));
    assert!(m.update_joins("Fitting", None).0.is_empty());
    // joined by hand: 700 aside takes 700 along, of which 500 lies between them
    let kind = |offset| ConnectionKind::Transition(join::Transition::beside(crate::LinearRole::Duct, offset));
    let made = Element::in_project(&m.grid, "Offset", None, Shape::Connection(ConnectionDef::new(kind(join::Offset::Round), a, b)));
    let joint = m.add(made).unwrap();
    let end = m.evaluate(a).unwrap()[0].solid.bounds().1.x;
    assert!((end - 3.9).abs() < 1e-9, "{end}");
    let round = m.evaluate(joint).unwrap()[0].solid.clone();
    let (lo, hi) = round.bounds();
    assert!((lo.x - 3.9).abs() < 1e-9 && (hi.x - 4.6).abs() < 1e-9 && (lo.y + 0.2).abs() < 1e-6 && (hi.y - 0.9).abs() < 1e-6, "{lo} {hi}");
    round.check().unwrap();
    // it stays when a run is moved a little, and goes when that is turned
    assert!(m.update_joins("Fitting", Some(&[a])).1.is_empty());
    let mut turned = m.get(b).unwrap().clone();
    turned.shape = Element::in_project(&m.grid, "", None, duct(DVec3::new(4.5, 0.7, 2.6), DVec3::new(4.5, 5.0, 2.6))).shape;
    turned.tile = Element::in_project(&m.grid, "", None, duct(DVec3::new(4.5, 0.7, 2.6), DVec3::new(4.5, 5.0, 2.6))).tile;
    m.replace(turned).unwrap();
    assert_eq!(m.update_joins("Fitting", Some(&[b])).1, [joint]);
}

#[test]
fn two_ducts_in_one_line_of_different_sizes_get_a_transition_and_a_riser_gets_bends() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    let round = Shape::Linear(LinearDef {
        start: DVec3::new(4.0, 0.0, 2.6),
        end: DVec3::new(8.0, 0.0, 2.6),
        profile: ProfileDef::Catalogue { designation: "ø250".into(), shape: bim_library::ProfileShape::Chs { d: 0.25, t: 0.001 } },
        roll: 0.0,
        role: crate::element::LinearRole::Duct,
    });
    let b = add(&mut m, round);
    // a second duct of the same size in line with the first: nothing between them
    add(&mut m, duct(DVec3::new(-3.0, 0.0, 2.6), DVec3::new(0.0, 0.0, 2.6)));
    let (added, _) = m.update_joins("Fitting", None);
    assert_eq!(added.len(), 1);
    let Shape::Connection(c) = &m.get(added[0]).unwrap().shape else { panic!() };
    assert!(matches!(c.kind, ConnectionKind::Transition(_)));
    // both stop 0.15 short; the fitting is one closed hollow solid between them, as wide as
    // the rectangle at the one end and as the circle at the other
    let (_, hi) = m.evaluate(a).unwrap()[0].solid.bounds();
    let (lo, _) = m.evaluate(b).unwrap()[0].solid.bounds();
    assert!((hi.x - 3.85).abs() < 1e-9 && (lo.x - 4.15).abs() < 1e-9, "{hi} {lo}");
    let parts = m.evaluate(added[0]).unwrap();
    let (lo, hi) = parts[0].solid.bounds();
    assert_eq!((parts.len(), parts[0].class), (1, "IfcDuctFitting"));
    assert!((lo.x - 3.85).abs() < 1e-9 && (hi.x - 4.15).abs() < 1e-9 && (hi.y - 0.2).abs() < 1e-6 && (hi.z - 2.725).abs() < 1e-6, "{lo} {hi}");
    let solid = 0.3 * (0.4 * 0.2 + 0.25 * 0.25 * 0.785) / 2.0;
    assert!(parts[0].solid.volume() < solid * 0.1, "hollow: {}", parts[0].solid.volume());

    // a duct going up from the end of a level one: a bend into the riser
    let mut m = Model::new(TileGrid::default());
    add(&mut m, duct(DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 2.6)));
    // rolled a quarter turn, so its width lies across the level run as that one's does
    let Shape::Linear(up) = duct(DVec3::new(4.0, 0.0, 2.6), DVec3::new(4.0, 0.0, 5.6)) else { panic!() };
    let riser = add(&mut m, Shape::Linear(LinearDef { roll: std::f64::consts::FRAC_PI_2, ..up }));
    let (added, _) = m.update_joins("Fitting", None);
    let parts = m.evaluate(added[0]).unwrap();
    assert_eq!((added.len(), parts.len()), (1, 1));
    // the bend turns in the duct's height (0.2): the riser starts 0.2 above the level run
    let (lo, _) = m.evaluate(riser).unwrap()[0].solid.bounds();
    assert!((lo.z - 2.8).abs() < 1e-9, "{lo}");
}

#[test]
fn two_equal_runs_in_one_line_get_a_coupling_where_they_join_with_a_coupler() {
    let mut m = Model::new(TileGrid::default());
    let at = |x: f64, y: f64| DVec3::new(x, y, 2.0);
    let a = add(&mut m, pipe(at(0.0, 0.0), at(3.0, 0.0)));
    // (drawn the other way, which makes no difference to a round pipe)
    let b = add(&mut m, pipe(at(6.0, 0.0), at(3.0, 0.0)));
    assert!(m.update_joins("Fitting", None).0.is_empty());
    let alone = [a, b].map(|id| m.evaluate(id).unwrap());
    // nothing said of how they join, or another way: the model stays as it is
    let before = m.clone();
    for says in [None, Some(false)] {
        assert_eq!(m.update_couplings("Coupling", None, |_| says), (vec![], vec![]));
        assert!(m == before);
    }
    let both = |_: &Element| Some(true);
    assert!(m.update_couplings("Coupling", None, |e| Some(e.id == a)).0.is_empty(), "both have to take one");
    let (added, _) = m.update_couplings("Coupling", Some(&[b]), both);
    let [joint] = added[..] else { panic!("{added:?}") };
    let e = m.get(joint).unwrap();
    let Shape::Connection(c) = &e.shape else { panic!() };
    assert_eq!((c.kind, c.primary, c.secondary, e.class()), (ConnectionKind::Coupling(crate::join::Coupling::of(crate::LinearRole::Pipe)), a, b, "IfcPipeFitting"));
    // a hollow sleeve of 100 mm round both ends, which stay where they are
    let parts = m.evaluate(joint).unwrap();
    let (lo, hi) = parts[0].solid.bounds();
    assert!(parts.len() == 1 && (lo.x - 2.95).abs() < 1e-9 && (hi.x - 3.05).abs() < 1e-9 && (hi.y - 0.014).abs() < 1e-4, "{lo} {hi}");
    let ring = 0.1 * std::f64::consts::PI * (0.014 * 0.014 - 0.011 * 0.011);
    assert!((parts[0].solid.volume() / ring - 1.0).abs() < 0.05, "{}", parts[0].solid.volume());
    for (id, was) in [a, b].into_iter().zip(&alone) {
        assert_eq!(m.evaluate(id).unwrap()[0].solid.bounds(), was[0].solid.bounds());
    }
    // what runs in them goes on through it
    let ports = m.service_ports();
    let mut pairs: Vec<[ElementId; 2]> = ports.pairs.iter().map(|(p, q)| [ports.ports[*p].element, ports.ports[*q].element]).collect();
    pairs.iter_mut().for_each(|pair| pair.sort_unstable());
    pairs.sort_unstable();
    assert_eq!(pairs, [[a, joint], [b, joint]]);
    // once only, and the joins leave it where it is
    assert_eq!(m.update_couplings("Coupling", None, both), (vec![], vec![]));
    assert_eq!(m.update_joins("Fitting", None), (vec![], vec![]));

    // one of them larger: it makes way for a transition; the same again: there is one again
    let resized = |m: &mut Model, id: ElementId, d: f64| {
        let mut e = m.get(id).unwrap().clone();
        let Shape::Linear(l) = &mut e.shape else { panic!() };
        l.profile = ProfileDef::Catalogue { designation: format!("Ø{}", d * 1000.0), shape: bim_library::ProfileShape::Chs { d, t: 0.001 } };
        m.replace(e).unwrap();
    };
    resized(&mut m, b, 0.028);
    let (fitted, gone) = m.update_joins("Fitting", Some(&[b]));
    assert_eq!((fitted.len(), gone), (1, vec![joint]));
    assert!(m.update_couplings("Coupling", Some(&[b]), both).0.is_empty(), "the transition holds the ends");
    m.remove(fitted[0]);
    resized(&mut m, a, 0.028);
    m.update_joins("Fitting", Some(&[a]));
    let (added, _) = m.update_couplings("Coupling", Some(&[a]), both);
    let [joint] = added[..] else { panic!("{added:?}") };
    // a third that ends where they meet gets a bend, and an end holds one fitting
    let c = add(&mut m, pipe(at(3.0, 0.0), at(3.0, 2.0)));
    resized(&mut m, c, 0.028);
    assert_eq!(m.update_joins("Fitting", Some(&[c])).0.len(), 1);
    assert_eq!(m.update_couplings("Coupling", Some(&[c]), both), (vec![], vec![joint]));
    m.remove(c);
    let (added, _) = m.update_couplings("Coupling", Some(&[a]), both);
    let [joint] = added[..] else { panic!("{added:?}") };
    // one moved along the line takes the end of the other along: the coupling stays between them
    let mut moved = m.get(b).unwrap().clone();
    moved.translate(&m.grid, DVec3::X);
    m.replace(moved).unwrap();
    assert!((m.member(a).unwrap().end.x - 4.0).abs() < 1e-9);
    assert_eq!((m.update_joins("Fitting", Some(&[b])).1, m.update_couplings("Coupling", Some(&[b]), both)), (vec![], (vec![], vec![])));
    // apart from each other they have none
    let mut moved = m.get(b).unwrap().clone();
    moved.translate(&m.grid, DVec3::X);
    m.insert(moved);
    assert_eq!(m.update_joins("Fitting", Some(&[b])).1, [joint]);
    assert!(m.update_couplings("Coupling", Some(&[b]), both).0.is_empty());
}

#[test]
fn a_coupling_goes_when_a_run_joins_another_way_and_one_put_by_hand_stays() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::ZERO, DVec3::X * 3.0));
    let b = add(&mut m, duct(DVec3::X * 3.0, DVec3::X * 6.0));
    let coupling = ConnectionKind::Coupling(crate::join::Coupling::of(crate::LinearRole::Duct));
    let joint = add(&mut m, Shape::Connection(ConnectionDef::new(coupling, a, b)));
    assert_eq!(m.update_couplings("Coupling", Some(&[a]), |_| None), (vec![], vec![]));
    assert_eq!(m.update_couplings("Coupling", Some(&[a]), |e| Some(e.id == a)), (vec![], vec![joint]));
    // runs of another size, or turned on their side, are not in one line as a coupling takes them
    let Shape::Linear(on) = duct(DVec3::X * 6.0, DVec3::X * 9.0) else { panic!() };
    let turned = add(&mut m, Shape::Linear(LinearDef { roll: std::f64::consts::FRAC_PI_2, ..on }));
    let grid = m.grid;
    let put = Element::in_project(&grid, "e", None, Shape::Connection(ConnectionDef::new(coupling, b, turned)));
    assert_eq!(m.add(put).unwrap_err(), Refusal::NotInLine);
}

#[test]
fn automatic_fittings_do_not_join_unclassified_pipes_to_ducts() {
    let mut m = Model::new(TileGrid::default());
    let a = add(&mut m, duct(DVec3::ZERO, DVec3::X * 5.0));
    let b = add(&mut m, pipe(DVec3::Y, DVec3::ZERO));
    assert!(m.update_joins("Fitting", Some(&[a, b])).0.is_empty());
}

#[test]
fn two_end_cuts_cannot_consume_a_short_run() {
    let mut m = Model::new(TileGrid::default());
    let a = DVec3::X * 3.0;
    let b = a + DVec3::Y * 0.6;
    add(&mut m, duct(DVec3::ZERO, a));
    let short = add(&mut m, duct(a, b));
    add(&mut m, duct(b, b + DVec3::X * 3.0));
    m.update_joins("Fitting", None);
    assert!(!m.evaluate(short).unwrap().is_empty());
}

#[test]
fn beams_that_run_on_nearly_in_line_keep_their_length() {
    // the second begins 10 mm within the first, three degrees off its line; a third lies in
    // the first's own line with its end within it
    let turned = |deg: f64| DVec3::new(deg.to_radians().cos(), deg.to_radians().sin(), 0.0);
    for (width, height, turn, into) in [(0.5, 0.54, 3.0, 0.01), (0.24, 0.24, 0.05, 0.47), (0.5, 0.54, 8.0, 0.01)] {
        let mut m = Model::new(TileGrid::default());
        let first = add(&mut m, bar_of(width, height, DVec3::ZERO, DVec3::X * 7.0));
        let from = DVec3::X * (7.0 - into);
        let second = add(&mut m, bar_of(0.2, 0.2, from, from + turned(turn) * 4.0));
        m.update_joins("Join", None);
        for (id, length) in [(first, 7.0), (second, 4.0)] {
            let (lo, hi) = m.evaluate(id).unwrap()[0].solid.bounds();
            assert!((hi.x - lo.x - length).abs() < 0.05, "{turn}: {lo} {hi}");
        }
    }
}

#[test]
fn a_join_that_would_leave_nothing_of_a_member_leaves_it_whole() {
    let mut m = Model::new(TileGrid::default());
    add(&mut m, bar_of(1.0, 1.0, DVec3::new(0.0, -5.0, 0.0), DVec3::new(0.0, 5.0, 0.0)));
    // a stub that lies within the beam it ends on
    let stub = add(&mut m, bar_of(0.18, 0.18, DVec3::ZERO, DVec3::X * 0.3));
    let (added, _) = m.update_joins("Join", None);
    assert!(added.is_empty());
    assert!((m.evaluate(stub).unwrap()[0].solid.volume() - 0.18 * 0.18 * 0.3).abs() < 1e-9);
    // nor when the join is there already, from a file
    let beam = m.iter().next().unwrap().id;
    add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, beam, stub)));
    assert!((m.evaluate(stub).unwrap()[0].solid.volume() - 0.18 * 0.18 * 0.3).abs() < 1e-9);
}

#[test]
fn runs_of_different_services_are_not_joined_and_a_fitting_takes_its_runs_service() {
    use crate::element::Service;
    let mut m = Model::new(TileGrid::default());
    let grid = m.grid;
    let of = |m: &mut Model, service: Option<Service>, start: DVec3, end: DVec3| {
        let mut e = Element::in_project(&grid, "e", None, duct(start, end));
        e.service = service;
        m.add(e).unwrap()
    };
    let (at, x, y) = (DVec3::new(4.0, 0.0, 2.6), DVec3::new(0.0, 0.0, 2.6), DVec3::new(4.0, 4.0, 2.6));
    of(&mut m, Some(Service::ReturnAir), at, y);
    of(&mut m, Some(Service::SupplyAir), x, at);
    assert!(m.update_joins("Fitting", None).0.is_empty(), "supply and return do not join");
    // a third of the supply's own service, and one of none: each joins the supply run
    of(&mut m, Some(Service::SupplyAir), at, DVec3::new(4.0, -4.0, 2.6));
    let (added, _) = m.update_joins("Fitting", None);
    assert_eq!(added.len(), 1);
    assert_eq!(m.get(added[0]).unwrap().service, Some(Service::SupplyAir));
    // it is kept when the element is written and read
    let read: Element = serde_json::from_str(&serde_json::to_string(m.get(added[0]).unwrap()).unwrap()).unwrap();
    assert_eq!(read.service, Some(Service::SupplyAir));
}
fn pipe(start: DVec3, end: DVec3) -> Shape {
    let shape = bim_library::ProfileShape::Chs { d: 0.022, t: 0.001 };
    Shape::Linear(LinearDef { start, end, profile: ProfileDef::Catalogue { designation: "Ø22".into(), shape }, roll: 0.0, role: crate::element::LinearRole::Pipe })
}


#[test]
fn resized_device_moves_each_port_and_straight_pipe_segments_follow() {
    let mut m = Model::new(TileGrid::default());
    let pump = add(&mut m, Shape::Point(PointDef {
        at:DVec3::ZERO, rotation:0., size:DVec3::splat(1.), role:crate::PointRole::Pump,
        opening:None, mirrored:false,
    }));
    let q = DVec3::Z * 0.5;
    let left = add(&mut m,pipe(q-DVec3::X*4., q-DVec3::X*0.5));
    let right = add(&mut m,pipe(q+DVec3::X*0.5, q+DVec3::X*4.));
    let tail = add(&mut m,pipe(q+DVec3::X*4., q+DVec3::X*8.));
    let mut body=m.get(pump).unwrap().clone();
    let Shape::Point(p)=&mut body.shape else {panic!()};
    p.size.x=2.;
    m.replace(body).unwrap();
    assert_eq!(m.member(left).unwrap().end,q-DVec3::X);
    assert_eq!(m.member(right).unwrap().start,q+DVec3::X);
    let mut axis=m.member(right).unwrap();
    axis.end.x+=0.4;
    let moved=m.get(right).unwrap().reshaped(&m.grid,Shape::Linear(axis));
    m.edit_connected(vec![moved],&[]).unwrap();
    assert_eq!(m.member(tail).unwrap().start.x,4.4);
    assert_eq!(m.network(pump).len(),4);
}

#[test]
fn resizing_a_duct_keeps_the_elbow_and_tee_and_rejects_an_oversize_turn() {
    let mut m=Model::new(TileGrid::default());
    let main=add(&mut m,duct(DVec3::ZERO,DVec3::X*6.));
    let end=add(&mut m,duct(DVec3::X*6.,DVec3::new(6.,4.,0.)));
    let branch=add(&mut m,duct(DVec3::X*3.,DVec3::new(3.,-4.,0.)));
    let (joints,_)=m.update_joins("Fitting",None);
    assert_eq!(joints.len(),2);
    let mut line=m.member(main).unwrap();
    line.profile=ProfileDef::Rectangle{width:0.6,height:0.3};
    let resized=m.get(main).unwrap().reshaped(&m.grid,Shape::Linear(line.clone()));
    m.replace(resized).unwrap();
    assert!(joints.iter().all(|&id|m.evaluate(id).is_ok()));
    assert_eq!(m.connections_of(end).count(),1);
    assert_eq!(m.connections_of(branch).count(),1);
    assert!(joints.iter().all(|&id|!m.evaluate(id).unwrap().is_empty()));
    let before=m.clone();
    let mut elbow=m.member(end).unwrap();
    elbow.profile=ProfileDef::Rectangle{width:12.,height:0.3};
    line.profile=elbow.profile.clone();
    let edits=vec![m.get(main).unwrap().reshaped(&m.grid,Shape::Linear(line)),
        m.get(end).unwrap().reshaped(&m.grid,Shape::Linear(elbow))];
    assert!(m.edit_connected(edits,&[]).is_err());
    assert_eq!(m,before);
}

#[test]
fn an_appliance_has_connectors_and_a_run_ending_on_one_is_of_its_network() {
    use crate::element::{PointRole, Service};
    let mut m = Model::new(TileGrid::default());
    let boiler = add(&mut m, Shape::Point(PointDef { at: DVec3::new(0.0, 0.0, 1.2), rotation: 0.0, size: DVec3::new(0.5, 0.3, 0.7), opening: None, mirrored: false, role: PointRole::Boiler }));
    let found = m.connectors(boiler);
    assert_eq!(found.len(), 6, "five pipes below and the flue on top");
    assert!(found.iter().all(|(_, run)| run.is_none()));
    // its block and a stub at every connector
    assert_eq!(m.evaluate(boiler).unwrap().len(), 7);
    let cold = found.iter().find(|(c, _)| c.service == Some(Service::ColdWater)).unwrap().0;
    assert!((cold.at - DVec3::new(0.09, 0.0, 1.2)).length() < 1e-9 && cold.out == -DVec3::Z);
    // a cold water pipe up to it, a pipe on from that one, and one apart
    let served = |m: &mut Model, shape: Shape, service: Service| {
        let grid = m.grid;
        let mut e = Element::in_project(&grid, "p", None, shape);
        e.service = Some(service);
        m.add(e).unwrap()
    };
    let riser = served(&mut m, pipe(DVec3::new(0.09, 0.0, 0.2), cold.at), Service::ColdWater);
    let feed = served(&mut m, pipe(DVec3::new(3.0, 0.0, 0.2), DVec3::new(0.09, 0.0, 0.2)), Service::ColdWater);
    let apart = served(&mut m, pipe(DVec3::new(3.0, 2.0, 0.2), DVec3::new(0.0, 2.0, 0.2)), Service::ColdWater);
    // a hot water pipe ending on the cold connector does not connect
    let hot = served(&mut m, pipe(DVec3::new(0.09, -2.0, 1.2), cold.at), Service::HotWater);
    let (added, _) = m.update_joins("Joint", None);
    let on: Vec<_> = m.connectors(boiler).into_iter().filter_map(|(c, run)| Some((c.service?, run?))).collect();
    assert_eq!(on, vec![(Service::ColdWater, riser)]);
    let network = m.network(boiler);
    assert!(network.contains(&riser) && network.contains(&feed) && network.contains(&boiler));
    assert!(added.iter().any(|j| network.contains(j)), "the bend between them too");
    assert!(!network.contains(&apart) && !network.contains(&hot));
    assert_eq!(m.network(feed), network);
    assert_eq!(m.network(apart), vec![apart]);
    // a cable to a light from above and one to an outlet from the wall behind it, which is of
    // the outlet's own service
    let light = add(&mut m, Shape::Point(PointDef { at: DVec3::new(0.0, 20.0, 2.5), rotation: 0.0, size: DVec3::new(0.3, 0.3, 0.1), opening: None, mirrored: false, role: PointRole::Light }));
    let of_data = Shape::Point(PointDef { at: DVec3::new(0.0, 25.0, 0.3), rotation: 0.0, size: DVec3::new(0.08, 0.04, 0.08), opening: None, mirrored: false, role: PointRole::Outlet });
    let outlet = served(&mut m, of_data, Service::Data);
    let tray = |start: DVec3, end: DVec3| Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.02, height: 0.02 }, roll: 0.0, role: crate::LinearRole::CableTray });
    let above = served(&mut m, tray(DVec3::new(0.0, 20.0, 3.0), DVec3::new(0.0, 20.0, 2.6)), Service::Power);
    let behind = DVec3::new(0.0, 25.02, 0.34);
    served(&mut m, tray(DVec3::new(0.0, 26.0, 0.34), behind), Service::Power);
    assert_eq!(m.connectors(outlet)[0].1, None, "a power cable does not end on a data outlet");
    let data = served(&mut m, tray(DVec3::new(1.0, 25.02, 0.34), behind), Service::Data);
    assert_eq!((m.connectors(light)[0].1, m.connectors(outlet)[0].1), (Some(above), Some(data)));
    // turned a quarter, its connectors turn with it
    let turned = PointDef { at: DVec3::ZERO, rotation: std::f64::consts::FRAC_PI_2, size: DVec3::new(1.0, 0.1, 0.6), opening: None, mirrored: false, role: PointRole::Radiator };
    let c = turned.connectors();
    assert!((c[0].at - DVec3::new(0.0, -0.5, 0.06)).length() < 1e-9 && (c[0].out - DVec3::new(0.0, -1.0, 0.0)).length() < 1e-9);
}

#[test]
fn the_connectors_of_its_type_go_before_those_of_the_role_and_the_run_follows_them() {
    use crate::element::{PointRole, Service};
    use bim_library::object::{Side, TypeConnector};
    for service in Service::ALL {
        assert_eq!((serde_json::to_value(service).unwrap(), Service::of_key(service.key())), (service.key().into(), Some(service)));
    }
    let mut m = Model::default();
    let own = TypeConnector { side: Side::Right, at: [0.0, 0.5], role: bim_library::LinearRole::Pipe, service: Some("heating_supply".into()), size: 0.02 };
    let radiator = PointDef { at: DVec3::new(2.0, 1.0, 0.0), rotation: 0.0, size: DVec3::new(1.0, 0.1, 0.6), opening: None, mirrored: false, role: PointRole::Radiator };
    let plain = Element::in_project(&m.grid, "Radiator", None, Shape::Point(radiator));
    assert!(serde_json::to_value(&plain).unwrap().get("type_connectors").is_none(), "written only where it has them");
    let id = m.add(Element { type_connectors: vec![own.clone()], ..plain }).unwrap();
    let found = m.connectors(id);
    assert_eq!(found.len(), 1, "in place of the two a radiator has");
    assert!(found[0].0.at.distance(DVec3::new(2.5, 1.0, 0.5)) < 1e-9 && found[0].0.service == Some(Service::HeatingSupply));
    // its box and the one stub
    assert_eq!(m.evaluate(id).unwrap().len(), 2);
    let profile = ProfileDef::Catalogue { designation: "Ø20".into(), shape: bim_library::ProfileShape::Chs { d: 0.02, t: 0.002 } };
    let line = LinearDef { start: DVec3::new(2.5, 1.0, 0.5), end: DVec3::new(6.0, 1.0, 0.5), profile, roll: 0.0, role: crate::LinearRole::Pipe };
    let mut run = Element::in_project(&m.grid, "Pipe", None, Shape::Linear(line));
    run.service = Some(Service::HeatingSupply);
    let run = m.add(run).unwrap();
    assert_eq!(m.connectors(id)[0].1, Some(run));
    // the type has it lower now: the element takes that, and the end of the run goes along
    let lower = Element { type_connectors: vec![TypeConnector { at: [0.0, 0.1], ..own }], ..m.get(id).unwrap().clone() };
    m.replace(lower.clone()).unwrap();
    assert_eq!(m.connectors(id)[0].1, Some(run));
    assert!(m.member(run).unwrap().start.distance(DVec3::new(2.5, 1.0, 0.1)) < 1e-9);
    // a type that takes no pipe there is refused while the run is on it
    let duct = TypeConnector { role: bim_library::LinearRole::Duct, service: None, ..lower.type_connectors[0].clone() };
    assert_eq!(m.replace(Element { type_connectors: vec![duct], ..lower.clone() }), Err(Refusal::NotTouching));
    assert_eq!(m.get(id).unwrap(), &lower);
    // moved, it keeps them
    let moved = lower.reshaped(&m.grid, lower.shape_in_project(&m.grid));
    assert_eq!(moved.type_connectors, lower.type_connectors);
}

/// The connections of `m` as (kind, primary, secondary), by the order the elements were added.
fn connections_of_all(m: &Model, order: &[ElementId]) -> Vec<String> {
    let at = |id: ElementId| order.iter().position(|o| *o == id).unwrap();
    let mut found: Vec<String> = m
        .iter()
        .filter_map(|e| match &e.shape {
            Shape::Connection(c) => Some(format!("{:?} {} {}", c.kind, at(c.primary), at(c.secondary))),
            _ => None,
        })
        .collect();
    found.sort();
    found
}

/// A frame, a duct run and a pipe run with every way two elements can meet.
fn mixed_run() -> (Model, Vec<ElementId>) {
    let mut m = Model::new(TileGrid::default());
    let v = DVec3::new;
    let shapes = vec![
        // 0..3: a column, a beam on its top (end to end), a beam at an angle, a beam ending on the side of the first
        Shape::Linear(LinearDef { start: v(0.0, 0.0, 0.0), end: v(0.0, 0.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() }),
        beam(v(0.0, 0.0, 3.0), v(5.0, 0.0, 3.0)),
        beam(v(5.0, 0.0, 3.0), v(5.0, 4.0, 3.0)),
        beam(v(2.5, 0.0, 3.0), v(2.5, -3.0, 3.0)),
        // 4..7: ducts: corner, tee, in line with another size
        duct(v(10.0, 0.0, 2.6), v(14.0, 0.0, 2.6)),
        duct(v(14.0, 0.0, 2.6), v(14.0, 3.0, 2.6)),
        duct(v(12.0, 0.0, 2.6), v(12.0, -2.0, 2.6)),
        {
            let shape = bim_library::ProfileShape::Rhs { h: 0.3, b: 0.5, t: 0.001, r_out: 0.0, r_in: 0.0 };
            Shape::Linear(LinearDef { start: v(14.0, 3.0, 2.6), end: v(14.0, 6.0, 2.6), profile: ProfileDef::Catalogue { designation: "500×300".into(), shape }, roll: 0.0, role: crate::element::LinearRole::Duct })
        },
        // 8..10: pipes: corner, a riser at the corner, a pipe ending on a duct's end
        pipe(v(20.0, 0.0, 1.0), v(23.0, 0.0, 1.0)),
        pipe(v(23.0, 0.0, 1.0), v(23.0, 0.0, 3.0)),
        pipe(v(14.0, 6.0, 2.6), v(14.0, 8.0, 2.6)),
        // 11: a beam against the end of a pipe, 12: a duct and a column where they touch
        beam(v(23.0, 0.0, 3.0), v(27.0, 0.0, 3.0)),
        duct(v(0.0, 0.0, 3.0), v(0.0, 4.0, 3.0)),
    ];
    let ids: Vec<ElementId> = shapes.into_iter().map(|s| add(&mut m, s)).collect();
    m.update_joins("Joint", None);
    (m, ids)
}

#[test]
fn the_connections_of_a_mixed_model_are_what_they_were() {
    let (m, ids) = mixed_run();
    // pinned before the one rule table of `LinearKind::join_rules` replaced the service gate
    assert_eq!(
        connections_of_all(&m, &ids),
        [
            "Bend(Bend { radius: 1.0, role: Duct, make: Smooth }) 5 4",
            "Bend(Bend { radius: 1.0, role: Pipe, make: Smooth }) 9 8",
            "Butt 0 1",
            "Butt 0 12",
            "Butt 1 3",
            "Butt 11 9",
            "Mitre 2 1",
            "Tee(Tee { length: 0.1, role: Duct, make: Straight, turned: false }) 4 6",
            "Transition(Transition { length: 0.3, role: Duct, offset: None }) 7 5",
        ]
    );
}

#[test]
fn a_frame_of_beams_and_columns_answers_the_network_query_as_a_duct_run_does() {
    let (m, ids) = mixed_run();
    let joined = m.network(ids[0]);
    // the column, its beams, and the connections between them; the duct that touches the
    // column is of another kind and is no part of it
    for i in [0, 1, 2, 3] {
        assert!(joined.contains(&ids[i]), "element {i}");
    }
    assert!(!joined.contains(&ids[12]) && !joined.contains(&ids[4]));
    assert_eq!(m.network(ids[3]), joined);
    let connections = joined.iter().filter(|id| m.get(**id).is_some_and(|e| matches!(e.shape, Shape::Connection(_)))).count();
    assert_eq!(connections, 3, "the column's butt, the beam's butt and the mitre");
    // the duct run is one network by itself, a pipe never joins it
    let ducts = m.network(ids[4]);
    assert!([5, 6, 7].iter().all(|i| ducts.contains(&ids[*i])) && !ducts.contains(&ids[8]) && !ducts.contains(&ids[10]));
    // a beam on its own is its own network
    let mut alone = Model::new(TileGrid::default());
    let b = add(&mut alone, beam(DVec3::ZERO, DVec3::new(3.0, 0.0, 0.0)));
    assert_eq!(alone.network(b), vec![b]);
}

#[test]
fn one_steel_node_keeps_both_end_plates_and_moves_the_beam_ends() {
    let mut m = Model::new(TileGrid::default());
    let p = DVec3::Z * 2.5;
    let main = add(&mut m, Shape::Linear(LinearDef { start:DVec3::ZERO, end:DVec3::Z*5., profile: ProfileDef::Rectangle {width:0.35,height:0.35},roll:0.,role:Default::default() }));
    let a = add(&mut m, beam(p,p+DVec3::X*4.));
    let b = add(&mut m, beam(p-DVec3::X*4.,p));
    m.update_joins("Join",None);
    let id=m.connect_node(&[main,a,b],ConnectionKind::EndPlate(join::EndPlate::default()),"Node").unwrap();
    let count=m.evaluate(id).unwrap().len();
    assert!(count>=4);
    assert_eq!(m.connections_of(b).count(),1);
    m.edit_connected(vec![],&[(id,DVec3::Z*0.25)]).unwrap();
    assert_eq!(m.member(a).unwrap().start.z,2.75);
    assert_eq!(m.member(b).unwrap().end.z,2.75);
    assert_eq!(m.member(b).unwrap().start.z,2.5);
    assert_eq!(m.evaluate(id).unwrap().len(),count);
    let mut col=m.member(main).unwrap();
    col.start+=DVec3::X;col.end+=DVec3::X;
    let moved=m.get(main).unwrap().reshaped(&m.grid,Shape::Linear(col));
    m.edit_connected(vec![moved],&[]).unwrap();
    assert_eq!(m.member(a).unwrap().start.x,1.);
    assert_eq!(m.member(b).unwrap().end.x,1.);
    assert_eq!(m.connections_of(main).next().unwrap().id,id);
}

#[test]
fn a_split_main_and_two_branches_share_one_node_across_save_and_move() {
    let mut m=Model::new(TileGrid::default());
    let z=DVec3::Z*3.;
    let runs=[-DVec3::X,DVec3::X,DVec3::Y,-DVec3::Y].map(|v|add(&mut m,duct(z,z+v*5.)));
    m.update_joins("Fitting",None);
    let kind=ConnectionKind::Tee(join::Tee::of(crate::LinearRole::Duct));
    let id=m.connect_node(&runs,kind,"Cross").unwrap();
    assert_eq!(m.network(id).len(),5);
    assert_eq!(m.evaluate(id).unwrap().len(),2);
    let mut m:Model=serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
    m.edit_connected(vec![],&[(id,DVec3::X)]).unwrap();
    m.update_joins("Fitting",Some(&runs));
    for r in runs {
        assert_eq!(m.member(r).unwrap().start,z+DVec3::X);
        assert_eq!(m.connections_of(r).count(),1);
    }
    m.edit_connected(vec![],&[(id,DVec3::Y*0.52)]).unwrap();
    assert_eq!(m.member(runs[0]).unwrap().end.y,0.52);
    assert_eq!(m.member(runs[1]).unwrap().end.y,0.52);
    assert_eq!(m.evaluate(id).unwrap().len(),2);
    let before=m.clone();
    assert!(m.edit_connected(vec![],&[(id,DVec3::X*4.)]).is_err());
    assert_eq!(m,before);
    let wrong=add(&mut m,pipe(z+DVec3::X,z+DVec3::X+DVec3::Z));
    let before=m.clone();
    assert!(m.connect_node(&[runs[0],runs[1],wrong],kind,"Mixed").is_err());
    assert_eq!(m,before);
}

#[test]
fn a_flat_oval_duct_turns_and_goes_over_into_a_round_and_a_rectangular_one() {
    let of = |shape: bim_library::ProfileShape| ProfileDef::Catalogue { designation: String::new(), shape };
    let run = |a: DVec3, b: DVec3, profile: ProfileDef| Shape::Linear(LinearDef { start: a, end: b, profile, roll: 0.0, role: crate::element::LinearRole::Duct });
    let oval = || of(bim_library::ProfileShape::flat_oval(0.4, 0.2, 0.001));
    let mut m = Model::new(TileGrid::default());
    let first = add(&mut m, run(DVec3::ZERO, DVec3::X * 4.0, oval()));
    // the section it has: a rectangle of the width less the height, and a circle
    let sheet = |w: f64, h: f64| (w - h) * h + std::f64::consts::PI * h * h / 4.0;
    let volume = m.evaluate(first).unwrap()[0].solid.volume();
    assert!((volume / 4.0 - (sheet(0.4, 0.2) - sheet(0.398, 0.198))).abs() < 2e-5, "{volume}");
    add(&mut m, run(DVec3::X * 4.0, DVec3::new(4.0, 4.0, 0.0), oval()));
    add(&mut m, run(DVec3::new(4.0, 4.0, 0.0), DVec3::new(4.0, 8.0, 0.0), of(bim_library::ProfileShape::Chs { d: 0.315, t: 0.001 })));
    add(&mut m, run(-DVec3::X * 4.0, DVec3::ZERO, of(bim_library::ProfileShape::Rhs { h: 0.2, b: 0.4, t: 0.001, r_out: 0.0, r_in: 0.0 })));
    add(&mut m, run(DVec3::X * 2.0, DVec3::new(2.0, -3.0, 0.0), oval()));
    let (added, _) = m.update_joins("Fitting", None);
    let kinds: Vec<&str> = added.iter().map(|id| match &m.get(*id).unwrap().shape { Shape::Connection(c) => c.kind.meeting().unwrap().id(), other => panic!("{other:?}") }).collect();
    assert_eq!(kinds.iter().filter(|k| **k == "bend").count(), 1, "{kinds:?}");
    assert_eq!(kinds.iter().filter(|k| **k == "transition").count(), 2, "{kinds:?}");
    assert_eq!(kinds.iter().filter(|k| **k == "tee").count(), 1, "{kinds:?}");
    for id in &added {
        assert!(m.evaluate(*id).unwrap().iter().all(|p| p.solid.check().is_ok() && p.solid.volume() > 0.0), "{id:?}");
    }
}

#[test]
fn two_branches_on_either_side_of_a_run_get_one_cross_that_is_a_tee_without_one_of_them() {
    let mut m = Model::new(TileGrid::default());
    let main = add(&mut m, duct(-DVec3::X * 5.0, DVec3::X * 5.0));
    let a = add(&mut m, duct(DVec3::ZERO, DVec3::Y * 3.0));
    let (first, _) = m.update_joins("Fitting", Some(&[a]));
    let b = add(&mut m, duct(DVec3::ZERO, -DVec3::Y * 3.0));
    let (second, gone) = m.update_joins("Fitting", Some(&[b]));
    // the tee that was there takes the second branch too
    assert_eq!((&first, gone.len()), (&second, 0));
    let members = |m: &Model, id: ElementId| match &m.get(id).unwrap().shape { Shape::Connection(c) => c.members().collect::<Vec<_>>(), other => panic!("{other:?}") };
    assert_eq!(members(&m, first[0]), [main, a, b]);
    assert_eq!(m.connections_of(main).count(), 1);
    assert_eq!(m.evaluate(first[0]).unwrap().len(), 2, "a collar on each side");
    // all at once gives the same
    let mut once = Model::new(TileGrid::default());
    let runs = [duct(-DVec3::X * 5.0, DVec3::X * 5.0), duct(DVec3::ZERO, DVec3::Y * 3.0), duct(DVec3::ZERO, -DVec3::Y * 3.0)].map(|run| add(&mut once, run));
    let (added, _) = once.update_joins("Fitting", None);
    assert_eq!((added.len(), members(&once, added[0]).len()), (1, 3));
    // two beams on either side of a girder are each joined to it, also the last one
    let mut beams = Model::new(TileGrid::default());
    let of = |start: DVec3, end: DVec3| Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.2, height: 0.3 }, roll: 0.0, role: Default::default() });
    let girder = add(&mut beams, of(-DVec3::X * 5.0, DVec3::X * 5.0));
    for way in [DVec3::Y, -DVec3::Y] {
        let beam = add(&mut beams, of(DVec3::ZERO, way * 3.0));
        assert_eq!(beams.update_joins("Joint", Some(&[beam])).0.len(), 1);
    }
    assert_eq!(beams.connections_of(girder).count(), 2);
    // one branch deleted: a tee of the two that are left
    once.remove(runs[1]);
    assert_eq!(members(&once, added[0]), [runs[0], runs[2]]);
    // one branch moved along: the two have a tee each
    let grid = m.grid;
    m.insert(m.get(b).unwrap().reshaped(&grid, duct(DVec3::X * 2.0, DVec3::new(2.0, -3.0, 0.0))));
    let (added, gone) = m.update_joins("Fitting", Some(&[b]));
    assert_eq!((added.len(), gone.len()), (1, 0));
    assert_eq!((members(&m, first[0]), members(&m, added[0])), (vec![main, a], vec![main, b]));
    // the run itself deleted: nothing holds the branches together
    m.remove(main);
    assert!(m.iter().all(|e| !matches!(e.shape, Shape::Connection(_))));
}

#[test]
fn a_branch_slide_takes_the_other_branches_at_the_same_station() {
    let mut m=Model::new(TileGrid::default());
    let main=add(&mut m,pipe(-DVec3::X*5.,DVec3::X*5.));
    let a=add(&mut m,pipe(DVec3::ZERO,DVec3::Y*3.));
    let b=add(&mut m,pipe(DVec3::ZERO,-DVec3::Y*3.));
    let id=m.connect_node(&[main,a,b],ConnectionKind::Tee(join::Tee::of(crate::LinearRole::Pipe)),"Node").unwrap();
    let moved=m.get(a).unwrap().reshaped(&m.grid,pipe(DVec3::X,DVec3::X+DVec3::Y*3.));
    m.edit_connected(vec![moved],&[]).unwrap();
    assert_eq!(m.member(main).unwrap().start,-DVec3::X*5.);
    assert_eq!(m.member(b).unwrap().start,DVec3::X);
    assert_eq!(m.member(b).unwrap().end,-DVec3::Y*3.);
    assert!(m.movable_node(id).unwrap().distance(DVec3::X)<1e-8);
}
