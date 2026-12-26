use super::dash_runs;

#[test]
fn a_grid_line_reaches_its_bubble_at_every_zoom() {
    let grid = bim_library::drawing::Drawn { width: 0.18, dashes: vec![12.0, 3.0, 0.5, 3.0], colour: None };
    for step in 0..4000 {
        let px_per_mm = 0.3 * 1.0021f32.powi(step);
        let length = 187.3 * px_per_mm;
        let dash: Vec<f32> = crate::drawing2d::fitted_dashes(&grid, f64::from(length / px_per_mm)).dashes.iter().map(|mm| *mm as f32 * px_per_mm).collect();
        let runs = dash_runs(length, &dash);
        let (first, last) = (runs[0], runs[runs.len() - 1]);
        assert!(first.0 == 0.0 && last.1 == length, "{px_per_mm}");
        // it ends in a whole dash, as it begins, and always in as many
        assert!(((last.1 - last.0) / (first.1 - first.0) - 1.0).abs() < 0.01 && runs.len() == 19, "{px_per_mm}: {} {last:?}", runs.len());
    }
    assert_eq!(dash_runs(5.0, &[]), [(0.0, 5.0)]);
}

#[test]
fn what_is_cut_stays_as_much_thicker_than_a_grid_line_as_on_paper() {
    let (cut, beyond) = ((0.5, super::LEAST_CUT), (0.18, super::LEAST_BEYOND));
    // zoomed in far on a plan at 1:50, 63 pixels to a millimetre of paper
    let grid = super::pen_px(0.18, 63.0);
    assert!((super::line_px(cut, 63.0) / grid - 0.5 / 0.18).abs() < 1e-3);
    assert!((super::line_px(beyond, 63.0) - grid).abs() < 1e-3);
    // zoomed out they stay to be seen
    assert_eq!((super::line_px(cut, 0.1), super::line_px(beyond, 0.1)), (super::LEAST_CUT, super::LEAST_BEYOND));
}

#[test]
fn a_pen_is_never_thinner_on_screen_than_a_pixel() {
    // 0.18 mm at 0.5 px per mm (a plan at 1:50, zoomed out) would be 0.09 px
    assert_eq!(super::pen_px(0.18, 0.5), 1.0);
    // near, it is as wide as on paper
    assert!((super::pen_px(0.18, 20.0) - 3.6).abs() < 1e-5);
}
