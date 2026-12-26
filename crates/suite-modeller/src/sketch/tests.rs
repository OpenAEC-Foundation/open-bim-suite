
use super::*;

fn seg(a: (f64, f64), b: (f64, f64)) -> Segment {
    Segment::line(DVec2::new(a.0, a.1), DVec2::new(b.0, b.1))
}

fn near(a: &[Segment], b: &[Segment]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(s, o)| s.a.distance(o.a) < 1e-9 && s.b.distance(o.b) < 1e-9 && (s.bulge - o.bulge).abs() < 1e-9)
}

#[test]
fn loops_finds_the_outline_in_any_order_and_direction() {
    // a 4 × 3 rectangle, its sides shuffled and two of them turned round
    let sides = [seg((4.0, 3.0), (0.0, 3.0)), seg((0.0, 0.0), (4.0, 0.0)), seg((0.0, 0.0), (0.0, 3.0)), seg((4.0, 3.0), (4.0, 0.0))];
    let rings = loops(&sides).unwrap();
    assert_eq!(rings.len(), 1);
    assert!((area2(&apart(&rings[0]).0) - 24.0).abs() < 1e-9, "{rings:?}");
    // a line of no length counts for nothing; a second rectangle is a loop of its own
    let mut more = sides.to_vec();
    more.push(seg((1.0, 1.0), (1.0, 1.0)));
    more.extend(rectangle(DVec2::new(1.0, 1.0), DVec2::new(2.0, 2.0)));
    assert_eq!(loops(&more).unwrap().len(), 2);
}

#[test]
fn loops_says_what_is_wrong() {
    assert_eq!(loops(&[]), Err(SketchError::Empty));
    let open = [seg((0.0, 0.0), (4.0, 0.0)), seg((4.0, 0.0), (4.0, 3.0)), seg((4.0, 3.0), (0.0, 3.0))];
    assert_eq!(loops(&open), Err(SketchError::Gap));
    let mut branch = rectangle(DVec2::ZERO, DVec2::new(4.0, 3.0)).to_vec();
    branch.push(seg((4.0, 3.0), (6.0, 5.0)));
    assert_eq!(loops(&branch), Err(SketchError::Branch));
}

#[test]
fn trimmed_takes_the_stretch_between_crossings() {
    // a cross: the horizontal line trimmed left of the vertical keeps its right half
    let cross = [seg((0.0, 0.0), (4.0, 0.0)), seg((2.0, -1.0), (2.0, 1.0))];
    assert!(near(&trimmed(&cross, 0, DVec2::new(0.5, 0.0)), &[seg((2.0, 0.0), (4.0, 0.0)), cross[1]]));
    // between two crossings: the middle goes, both ends stay
    let two = [seg((0.0, 0.0), (6.0, 0.0)), seg((2.0, -1.0), (2.0, 1.0)), seg((4.0, 0.0), (4.0, 2.0))];
    assert!(near(&trimmed(&two, 0, DVec2::new(3.0, 0.1)), &[seg((0.0, 0.0), (2.0, 0.0)), seg((4.0, 0.0), (6.0, 0.0)), two[1], two[2]]));
    // a line nothing crosses goes whole; one that only meets others at its ends too
    assert!(trimmed(&[seg((0.0, 0.0), (4.0, 0.0))], 0, DVec2::new(1.0, 0.0)).is_empty());
    let corner = [seg((0.0, 0.0), (4.0, 0.0)), seg((4.0, 0.0), (4.0, 3.0))];
    assert!(near(&trimmed(&corner, 0, DVec2::new(1.0, 0.0)), &[corner[1]]));
}

#[test]
fn a_spline_goes_through_its_points_as_one_chain_and_is_smooth() {
    let p = DVec2::new;
    let points = [p(0.0, 0.0), p(2.0, 2.0), p(4.0, 0.0), p(6.0, 2.0)];
    let curve = spline_segments(&points, false);
    // one chain from the first point to the last, through every point between
    assert!(curve.windows(2).all(|w| w[0].b.distance(w[1].a) < 1e-12));
    assert!(curve[0].a.distance(points[0]) < 1e-12 && curve.last().unwrap().b.distance(points[3]) < 1e-12);
    for point in points {
        assert!(curve.iter().any(|s| s.a.distance(point) < 1e-12 || s.b.distance(point) < 1e-12), "{point:?}");
    }
    // its turn between two lines is small: smooth, no corner (the angle between neighbours)
    let bend = |w: &[Segment]| (w[0].b - w[0].a).angle_to(w[1].b - w[1].a).abs();
    assert!(curve.windows(2).all(|w| bend(w) < 0.8), "{:?}", curve.windows(2).map(|w| bend(w)).fold(0.0, f64::max));
    // points on a straight line stay on it
    let straight = spline_segments(&[p(0.0, 0.0), p(1.0, 1.0), p(3.0, 3.0)], false);
    assert!(straight.iter().all(|s| (s.a.x - s.a.y).abs() < 1e-9 && (s.b.x - s.b.y).abs() < 1e-9));
    // two points are a line (in short stretches), and a point alone is nothing
    assert!(spline_segments(&[p(0.0, 0.0), p(2.0, 0.0)], false).iter().all(|s| s.a.y == 0.0 && s.b.y == 0.0));
    assert!(spline_segments(&[p(1.0, 1.0)], false).is_empty());
    // points twice in a row count once
    assert_eq!(spline_segments(&[p(0.0, 0.0), p(0.0, 0.0), p(2.0, 0.0)], false).len(), spline_segments(&[p(0.0, 0.0), p(2.0, 0.0)], false).len());
}

#[test]
fn a_closed_spline_is_one_loop_and_a_line_across_it_trims_it() {
    let p = DVec2::new;
    let curve = spline_segments(&[p(0.0, 0.0), p(4.0, 0.0), p(4.0, 3.0), p(0.0, 3.0)], true);
    assert_eq!(loops(&curve).map(|r| r.len()), Ok(1));
    assert!(curve[0].a.distance(curve.last().unwrap().b) < 1e-12);
    // across it from side to side, the line stays; the curve is cut where the line meets it
    let mut with = curve.clone();
    with.push(seg((-1.0, 1.5), (5.0, 1.5)));
    let cut = trimmed(&with, with.len() - 1, p(2.0, 1.5));
    assert_eq!(cut.len(), curve.len() + 2, "the line is left in two pieces, outside the curve");
    // the stretch of the curve between the line and a corner goes: fewer lines than before
    let k = curve.iter().position(|s| s.a.distance(p(4.0, 0.0)) < 1e-12).unwrap();
    let bottom_gone = trimmed(&with, k, p(4.0, 0.2));
    let left: Vec<&Segment> = bottom_gone.iter().filter(|s| s.curve).collect();
    assert!(!left.is_empty() && left.len() < curve.len());
    assert!(left.iter().all(|s| s.a.y >= 1.5 - 1e-6 && s.b.y >= 1.5 - 1e-6), "the whole stretch under the line goes, not one piece");
    // a curve nothing crosses goes whole
    assert!(trimmed(&curve, k, p(4.0, 0.2)).is_empty());
    // an open curve crossed once keeps the stretch it is not clicked on, up to the crossing
    let arch = spline_segments(&[p(0.0, 0.0), p(2.0, 2.0), p(4.0, 0.0)], false);
    let mut cut = arch.clone();
    cut.push(seg((2.0, -1.0), (2.0, 3.0)));
    let right_gone = trimmed(&cut, 0, p(0.0, 0.0));
    assert!(right_gone.iter().filter(|s| s.curve).all(|s| s.a.x >= 2.0 - 1e-9 && s.b.x >= 2.0 - 1e-9));
    assert!(right_gone.iter().filter(|s| s.curve).count() >= arch.len() / 2 - 1);
}

#[test]
fn an_arc_runs_through_its_three_points_and_is_trimmed_where_a_line_crosses_it() {
    // from (0, 0) to (2, 0) through (1, -1): half a circle about (1, 0), counter-clockwise
    let arc = Segment::through(DVec2::ZERO, DVec2::new(2.0, 0.0), DVec2::new(1.0, -1.0));
    assert!((arc.bulge - 1.0).abs() < 1e-9, "{}", arc.bulge);
    assert!(arc.at(0.5).distance(DVec2::new(1.0, -1.0)) < 1e-9);
    assert!((arc.length() - PI).abs() < 1e-9);
    // through a point on the other side it bows the other way
    assert!((Segment::through(DVec2::ZERO, DVec2::new(2.0, 0.0), DVec2::new(1.0, 1.0)).bulge + 1.0).abs() < 1e-9);
    // a vertical line through its lowest point: trimmed below, the line starts on the arc
    let both = [arc, seg((1.0, -2.0), (1.0, 2.0))];
    assert!(near(&trimmed(&both, 1, DVec2::new(1.0, -1.5)), &[arc, seg((1.0, -1.0), (1.0, 2.0))]));
    // the arc trimmed on its first half: its second half is left, a quarter circle
    let left = trimmed(&both, 0, DVec2::new(0.2, -0.6));
    let quarter = Segment { a: DVec2::new(1.0, -1.0), b: DVec2::new(2.0, 0.0), bulge: (PI / 8.0).tan(), curve: false };
    assert!(near(&left, &[quarter, both[1]]), "{left:?}");
}
