//! How large a part of a cloud's index shows on screen, to read it in the detail it needs: the
//! nodes of an octree whose boxes are small on screen are read coarsely, the large ones in
//! detail, and the ones out of view not at all.
//!
//! The boxes are in the coordinates of the cloud's file; the view draws the cloud with the
//! origin the loader took off it, so a corner is drawn at its position minus that.

use glam::{Mat4, Vec3, Vec4};

/// The longest side, in pixels, of the box `min`..`max` (file coordinates) on a screen of `size`
/// pixels, seen through `view_proj` (which takes the coordinates the view draws). `None` when the
/// box lies out of view: behind the eye or wholly beside the screen. A box the eye is inside of,
/// or that reaches behind it, is as large as the screen.
pub fn projected_span(view_proj: Mat4, size: (f32, f32), origin: [f64; 3], min: [f64; 3], max: [f64; 3]) -> Option<f32> {
    let mut clips = Vec::with_capacity(8);
    for corner in 0..8 {
        let at = std::array::from_fn::<f32, 3, _>(|k| ((if corner >> k & 1 == 0 { min[k] } else { max[k] }) - origin[k]) as f32);
        clips.push(view_proj * Vec3::from(at).extend(1.0));
    }
    // wholly beyond one side of the view: nothing of it shows
    let beyond = [|c: &Vec4| c.x > c.w, |c: &Vec4| c.x < -c.w, |c: &Vec4| c.y > c.w, |c: &Vec4| c.y < -c.w, |c: &Vec4| c.z > c.w, |c: &Vec4| c.w <= 1e-6];
    if beyond.iter().any(|out| clips.iter().all(out)) {
        return None;
    }
    // reaching behind the eye: its corners cannot be put on the screen, and it fills it
    if clips.iter().any(|c| c.w <= 1e-6) {
        return Some(size.0.max(size.1));
    }
    let mut low = [f32::INFINITY; 2];
    let mut high = [f32::NEG_INFINITY; 2];
    for c in &clips {
        let screen = [(c.x / c.w + 1.0) * 0.5 * size.0, (1.0 - c.y / c.w) * 0.5 * size.1];
        for k in 0..2 {
            low[k] = low[k].min(screen[k]);
            high[k] = high[k].max(screen[k]);
        }
    }
    Some((high[0] - low[0]).max(high[1] - low[1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;

    const SIZE: (f32, f32) = (800.0, 600.0);

    /// A camera 10 m from the origin, looking at it along the x axis.
    fn view() -> Mat4 {
        let camera = Camera { target: Vec3::ZERO, distance: 10.0, yaw: 0.0, pitch: 0.0, scene_radius: 20.0, ..Camera::default() };
        camera.view_proj(SIZE.0 / SIZE.1)
    }

    fn span(origin: [f64; 3], min: [f64; 3], max: [f64; 3]) -> Option<f32> {
        projected_span(view(), SIZE, origin, min, max)
    }

    #[test]
    fn a_box_in_front_has_a_size_in_pixels_that_grows_with_the_box() {
        let small = span([0.0; 3], [-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]).unwrap();
        let large = span([0.0; 3], [-2.0, -2.0, -2.0], [2.0, 2.0, 2.0]).unwrap();
        assert!(small > 10.0 && small < SIZE.0, "{small}");
        assert!(large > small * 2.0, "{small} {large}");
    }

    #[test]
    fn the_origin_the_loader_took_off_is_taken_off_the_box_too() {
        let a = span([0.0; 3], [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]);
        let b = span([1000.0, 2000.0, 50.0], [999.0, 1999.0, 49.0], [1001.0, 2001.0, 51.0]);
        assert_eq!(a, b);
        assert!(a.is_some());
    }

    #[test]
    fn a_box_behind_the_eye_or_beside_the_screen_is_out_of_view() {
        // the eye is at x = 10 looking towards -x: x = 30 is behind it
        assert_eq!(span([0.0; 3], [30.0, -1.0, -1.0], [32.0, 1.0, 1.0]), None);
        // far to the side
        assert_eq!(span([0.0; 3], [-1.0, 200.0, -1.0], [1.0, 202.0, 1.0]), None);
    }

    #[test]
    fn a_box_around_the_eye_is_as_large_as_the_screen() {
        assert_eq!(span([0.0; 3], [5.0, -20.0, -20.0], [15.0, 20.0, 20.0]), Some(SIZE.0));
    }
}
