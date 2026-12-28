//! Every expected corner and volume here follows by hand from the description of the format, for
//! a beam 1000 long, 100 high and 50 wide.

use super::*;

const SIZE: DVec3 = DVec3::new(1.0, 0.1, 0.05);

/// The beam after one processing in millimetres: its corners and its volume; none when it is
/// left as it was.
fn after(processing: &str) -> Option<(Vec<DVec3>, f64)> {
    let document = roxmltree::Document::parse(processing).unwrap();
    let blank = Blank { size: SIZE, kept: [0.0, SIZE.x] };
    let Cut::Out(tool) = cut(document.root_element(), &blank)? else { return None };
    let (body, failed) = carved(&blank, &[tool])?;
    assert!(failed.is_empty());
    let volume = body.iter().map(|[a, b, c]| a.dot(b.cross(*c)) / 6.0).sum();
    Some((body.into_iter().flatten().collect(), volume))
}

fn has(corners: &[DVec3], x: f64, y: f64, z: f64) -> bool { corners.iter().any(|c| c.distance(DVec3::new(x, y, z)) < 1e-3) }

const WHOLE: f64 = 5e6;

#[test]
fn an_oblique_cut_leaves_the_wood_its_angles_point_into() {
    // on the side at y = 0, whose second axis is z: the line runs into the wood with z
    let (corners, volume) = after(r#"<JackRafterCut ReferencePlaneID="1"><Orientation>start</Orientation><StartX>0</StartX><Angle>45</Angle><Inclination>90</Inclination></JackRafterCut>"#).unwrap();
    assert!((volume - (WHOLE - 50.0 * 50.0 / 2.0 * 100.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 0.0, 0.0, 0.0) && has(&corners, 50.0, 0.0, 50.0) && has(&corners, 50.0, 100.0, 50.0));
    // on the opposite side the same cut runs the other way
    let (corners, _) = after(r#"<JackRafterCut ReferencePlaneID="3"><Orientation>start</Orientation><StartX>0</StartX><Angle>45</Angle><Inclination>90</Inclination></JackRafterCut>"#).unwrap();
    assert!(has(&corners, 50.0, 0.0, 0.0) && has(&corners, 0.0, 0.0, 50.0));
    // at the end the angle is measured from the way back
    let (corners, volume) = after(r#"<JackRafterCut ReferencePlaneID="1"><Orientation>end</Orientation><StartX>1000</StartX><Angle>45</Angle><Inclination>90</Inclination></JackRafterCut>"#).unwrap();
    assert!((volume - (WHOLE - 125_000.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 1000.0, 0.0, 0.0) && has(&corners, 950.0, 0.0, 50.0));
    // and an inclination below 90 leans into the wood going down from the side
    let (corners, volume) = after(r#"<JackRafterCut ReferencePlaneID="1"><Orientation>start</Orientation><StartX>0</StartX><Angle>90</Angle><Inclination>45</Inclination></JackRafterCut>"#).unwrap();
    assert!((volume - (WHOLE - 100.0 * 100.0 / 2.0 * 50.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 0.0, 0.0, 0.0) && has(&corners, 100.0, 100.0, 0.0));
}

#[test]
fn a_cut_along_an_end_takes_nothing_and_one_beyond_it_is_not_made() {
    let blank = Blank { size: SIZE, kept: [0.0, SIZE.x] };
    let of = |text: &str| cut(roxmltree::Document::parse(text).unwrap().root_element(), &blank);
    assert!(matches!(of(r#"<JackRafterCut ReferencePlaneID="1"><Orientation>start</Orientation></JackRafterCut>"#), Some(Cut::Nothing)));
    assert!(of(r#"<JackRafterCut ReferencePlaneID="1"><Orientation>start</Orientation><StartX>1000</StartX></JackRafterCut>"#).is_none());
    assert!(of(r#"<JackRafterCut ReferencePlaneID="5"><Orientation>start</Orientation><Angle>45</Angle></JackRafterCut>"#).is_none());
    assert!(of(r#"<Drilling ReferencePlaneID="101"/>"#).is_none());
    assert!(of(r#"<Drilling/>"#).is_none());
}

#[test]
fn a_hole_has_its_depth_and_leans_back_along_the_part() {
    let circle = Profile::circle(20.0 * MM).unwrap().area() / MM / MM;
    // from the side at y = 100 down
    let (corners, volume) = after(r#"<Drilling ReferencePlaneID="2"><StartX>500</StartX><StartY>25</StartY><Depth>40</Depth><Diameter>20</Diameter></Drilling>"#).unwrap();
    assert!((volume - (WHOLE - 40.0 * circle)).abs() < 1.0, "{volume}");
    assert!(corners.iter().any(|c| (c.y - 60.0).abs() < 1e-3 && (c.x - 500.0).abs() < 10.1));
    // leaning over, its depth is that of the middle of its end
    let (corners, volume) = after(r#"<Drilling ReferencePlaneID="2"><StartX>500</StartX><StartY>25</StartY><Angle>0</Angle><Inclination>45</Inclination><Depth>40</Depth><Diameter>20</Diameter></Drilling>"#).unwrap();
    assert!((volume - (WHOLE - 40.0 * 2f64.sqrt() * circle)).abs() < 1.0, "{volume}");
    let deep: Vec<&DVec3> = corners.iter().filter(|c| c.y > 1.0 && c.y < 70.0).collect();
    assert!(!deep.is_empty() && deep.iter().all(|c| (c.x - 460.0).abs() < 10.0 && (c.y - 60.0).abs() < 10.0), "{deep:?}");
    // right through, and into the far end, whose axes run along z and down
    let (_, volume) = after(r#"<Drilling ReferencePlaneID="2"><StartX>500</StartX><StartY>25</StartY><DepthLimited>no</DepthLimited><Diameter>20</Diameter></Drilling>"#).unwrap();
    assert!((volume - (WHOLE - 100.0 * circle)).abs() < 1.0, "{volume}");
    let (corners, volume) = after(r#"<Drilling ReferencePlaneID="6"><StartX>20</StartX><StartY>30</StartY></Drilling>"#).unwrap();
    assert!((volume - (WHOLE - 50.0 * circle)).abs() < 1.0, "{volume}");
    let floor: Vec<&DVec3> = corners.iter().filter(|c| (c.x - 950.0).abs() < 1e-3).collect();
    assert!(!floor.is_empty() && floor.iter().all(|c| (c.y - 70.0).abs() < 10.1 && (c.z - 20.0).abs() < 10.1), "{floor:?}");
}

#[test]
fn a_pocket_turns_about_its_own_axes() {
    let pocket = |turned: &str| after(&format!(r#"<Pocket ReferencePlaneID="3"><StartX>200</StartX><StartY>10</StartY><StartDepth>10</StartDepth><Length>40</Length><Width>20</Width>{turned}</Pocket>"#));
    let (corners, volume) = pocket("").unwrap();
    assert!((volume - (WHOLE - 8000.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 200.0, 90.0, 40.0) && has(&corners, 240.0, 90.0, 20.0));
    let (corners, volume) = pocket("<Angle>30</Angle>").unwrap();
    assert!((volume - (WHOLE - 8000.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 200.0 + 40.0 * 30f64.to_radians().cos(), 90.0, 20.0) && has(&corners, 190.0, 90.0, 40.0 - 20.0 * 30f64.to_radians().cos()));
    // its far end goes down, and with a slope the side away from its first edge comes up
    let (sin, cos) = 10f64.to_radians().sin_cos();
    assert!(has(&pocket("<Inclination>10</Inclination>").unwrap().0, 200.0 + 40.0 * cos, 90.0 - 40.0 * sin, 40.0));
    assert!(has(&pocket("<Slope>10</Slope>").unwrap().0, 200.0, 90.0 + 20.0 * sin, 40.0 - 20.0 * cos));
    assert!(pocket("<TiltStartSide>80</TiltStartSide>").is_none());
    assert!(pocket(r#"<MachiningLimits FaceLimitedBack="no"/>"#).is_none());
}

#[test]
fn a_lap_goes_the_way_of_its_end_and_runs_on_where_it_is_not_limited() {
    let lap = |way: &str, more: &str| after(&format!(r#"<Lap ReferencePlaneID="1"><Orientation>{way}</Orientation><StartY>0</StartY><Length>200</Length><Width>50</Width><Depth>40</Depth>{more}</Lap>"#));
    let (corners, volume) = lap("start", "<StartX>100</StartX>").unwrap();
    assert!((volume - (WHOLE - 400_000.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 100.0, 40.0, 0.0) && has(&corners, 300.0, 40.0, 50.0));
    let (corners, volume) = lap("end", "<StartX>1000</StartX>").unwrap();
    assert!((volume - (WHOLE - 400_000.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 800.0, 40.0, 0.0) && !has(&corners, 1000.0, 0.0, 0.0));
    let (_, volume) = lap("start", r#"<StartX>100</StartX><MachiningLimits FaceLimitedStart="no"/>"#).unwrap();
    assert!((volume - (WHOLE - 600_000.0)).abs() < 1.0, "{volume}");
    assert!(lap("start", "<Angle>60</Angle>").is_none());
}

#[test]
fn slots_and_mortises_lie_about_their_line() {
    let (corners, volume) = after(r#"<Slot ReferencePlaneID="4"><Orientation>start</Orientation><StartX>100</StartX><StartY>50</StartY><Angle>90</Angle><Length>40</Length><Depth>20</Depth><Thickness>10</Thickness></Slot>"#).unwrap();
    assert!((volume - (WHOLE - 8000.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 95.0, 50.0, 30.0) && has(&corners, 105.0, 90.0, 30.0));
    let mortise = |shape: &str| after(&format!(r#"<Mortise ReferencePlaneID="2"><StartX>400</StartX><StartY>25</StartY><Length>80</Length><Width>20</Width><Depth>30</Depth><Shape>{shape}</Shape></Mortise>"#)).unwrap();
    let (corners, volume) = mortise("square");
    assert!((volume - (WHOLE - 48_000.0)).abs() < 1.0, "{volume}");
    assert!(has(&corners, 400.0, 70.0, 15.0) && has(&corners, 480.0, 70.0, 35.0));
    // round ends: two halves of a circle of 32 corners
    let circle = 16.0 * 100.0 * (std::f64::consts::TAU / 32.0).sin();
    let (_, volume) = mortise("round");
    assert!((volume - (WHOLE - 30.0 * (60.0 * 20.0 + circle))).abs() < 1.0, "{volume}");
}
