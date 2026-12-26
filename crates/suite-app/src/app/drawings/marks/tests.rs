use super::*;

#[test]
fn a_level_line_says_its_height_on_the_basis_chosen() {
    use bim_core::LevelBasis::{Both, Nap, Peil};
    assert_eq!(datum_label("Begane grond", Some(0.0), (Some(1.5), Both)), "Begane grond  +0.000 = NAP +1.500");
    assert_eq!(datum_label("Begane grond", Some(0.0), (Some(1.5), Nap)), "Begane grond  NAP +1.500");
    assert_eq!(datum_label("Eerste", Some(2.7), (Some(1.5), Peil)), "Eerste  +2.700");
    // no reference height: the peil whatever the basis; a grid line only its name
    assert_eq!(datum_label("Eerste", Some(2.7), (None, Both)), "Eerste  +2.700");
    assert_eq!(datum_label("A", None, (Some(1.5), Both)), "A");
}

#[test]
fn the_drawing_tools_draw_their_shape_through_the_points_clicked() {
    let length = |l: &[[f64; 2]; 2]| (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]);
    let joined = |lines: &[[[f64; 2]; 2]]| lines.windows(2).all(|w| w[0][1] == w[1][0]);
    // every tool has a name, a command, an icon and a hint of its own
    for kind in DrawKind::ALL {
        assert!(!kind.label(Language::English).is_empty() && !kind.hint(Language::Dutch).is_empty(), "{kind:?}");
        assert!(crate::b2::has(kind.icon()), "{kind:?}: {}", kind.icon());
        assert_eq!(DrawKind::ALL.iter().filter(|k| k.command() == kind.command()).count(), 1, "{kind:?}");
        // nothing with fewer than two points
        assert!(kind.shape_lines(&[]).is_empty() && kind.shape_lines(&[[1.0, 1.0]]).is_empty(), "{kind:?}");
    }
    // a polyline goes through every point; closed, it comes back to its first
    let open = DrawKind::Polyline.shape_lines(&[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0]]);
    assert_eq!(open, vec![[[0.0, 0.0], [2.0, 0.0]], [[2.0, 0.0], [2.0, 1.0]]]);
    assert_eq!(DrawKind::Polyline.clicks(), None);
    // a spline runs through every point clicked, and smoothly on where it is closed
    let clicked = [[0.0, 0.0], [2.0, 1.0], [4.0, 0.0], [2.0, -3.0]];
    let open = DrawKind::Spline.shape_lines(&clicked);
    assert!(clicked.iter().all(|q| open.iter().any(|g| g[0] == *q || g[1] == *q)) && open.len() >= 24, "{}", open.len());
    assert!(open.windows(2).all(|w| w[0][1] == w[1][0]));
    let closed = DrawKind::Spline.shape_lines(&[clicked[0], clicked[1], clicked[2], clicked[3], clicked[0]]);
    assert_eq!((closed[0][0], closed[closed.len() - 1][1]), (clicked[0], clicked[0]));
    assert!(closed.len() > open.len());
    // an arc from (1, 0) through (0, 1) to (-1, 0): half the unit circle, over the top
    let arc = DrawKind::Arc.shape_lines(&[[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]]);
    assert!(arc.len() >= 2 && joined(&arc), "{} chords", arc.len());
    assert_eq!((arc[0][0], arc[arc.len() - 1][1]), ([1.0, 0.0], [-1.0, 0.0]), "its ends are the points clicked");
    assert!(arc.iter().all(|l| (l[0][0].hypot(l[0][1]) - 1.0).abs() < 1e-9 && l[0][1] >= -1e-9), "on the circle, above the axis");
    assert!((arc.iter().map(length).sum::<f64>() - std::f64::consts::PI).abs() < 0.01);
    // the same ends through the point below: the other half
    let under = DrawKind::Arc.shape_lines(&[[1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]]);
    assert!(under.iter().all(|l| l[0][1] <= 1e-9) && joined(&under));
    // three points in a line are a line, and two show the chord while the third is looked for
    assert_eq!(DrawKind::Arc.shape_lines(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]), vec![[[0.0, 0.0], [2.0, 0.0]]]);
    assert_eq!(DrawKind::Arc.shape_lines(&[[0.0, 0.0], [1.0, 1.0]]), vec![[[0.0, 0.0], [1.0, 1.0]]]);
    // an ellipse about (1, 1): 2 along x, and 0.5 the other way, whichever side is clicked
    for side in [[1.0, 1.5], [4.0, 0.5]] {
        let ellipse = DrawKind::Ellipse.shape_lines(&[[1.0, 1.0], [3.0, 1.0], side]);
        assert!(ellipse.len() == 48 && joined(&ellipse) && ellipse[0][0] == ellipse[47][1], "closed");
        assert!(ellipse.iter().all(|l| (((l[0][0] - 1.0) / 2.0).powi(2) + ((l[0][1] - 1.0) / 0.5).powi(2) - 1.0).abs() < 1e-9));
    }
    // an axis turned a quarter: the ellipse turns with it
    let turned = DrawKind::Ellipse.shape_lines(&[[0.0, 0.0], [0.0, 2.0], [0.5, 0.0]]);
    assert!(turned.iter().all(|l| ((l[0][0] / 0.5).powi(2) + (l[0][1] / 2.0).powi(2) - 1.0).abs() < 1e-9));
}
