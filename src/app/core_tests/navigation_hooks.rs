#![allow(dead_code)]
use crate::app::{App};
use glam::{Vec3};
use iced::{Point};

pub mod tests {
    use super::*;
    use crate::app::{MenuItem, Message};
    use crate::model::{Layer, Model};
    use crate::viewport::camera::ViewPreset;
    use crate::viewport::Navigate;
    use std::sync::Arc;

    /// A floor of 100 × 100 m at z = 2, seen from above in a viewport of 1000 × 800.
    fn floor() -> App {
        let layer = Layer {
            name: "Floors".into(),
            positions: vec![-50.0, -50.0, 2.0, 50.0, -50.0, 2.0, 50.0, 50.0, 2.0, -50.0, 50.0, 2.0],
            indices: vec![0, 1, 2, 0, 2, 3],
            elements: vec![(1, 0, 6)],
            ..Layer::default()
        };
        let mut app = App::default();
        app.set_model(Arc::new(Model::new("floor.obj".into(), "OBJ", vec![layer])));
        app.viewport_size = (1000.0, 800.0);
        app.camera.set_preset(ViewPreset::Top);
        app.fit();
        app
    }

    #[test]
    fn wheel_zoom_is_reversible_and_fractional_steps_keep_the_cursor_anchor() {
        for ortho in [false, true] {
            let mut app = floor();
            app.camera.ortho = ortho;
            let start = app.camera;
            let (origin, dir) = start.ray((0.18, -0.05), 1.25);
            let aim = origin + dir * ((2.0 - origin.z) / dir.z);
            let project = |c: crate::viewport::camera::Camera| c.view_proj(1.25).project_point3(aim).truncate();
            let step = |app: &mut App, n| app.wheel_zoom(n, 590.0, 420.0, 1000.0, 800.0);
            step(&mut app, 1.0);
            let close = app.camera;
            assert!(close.distance < start.distance * 0.8);
            assert!(project(close).distance(project(start)) < 0.001);
            step(&mut app, -1.0);
            assert!(app.camera.eye().distance(start.eye()) < 0.01);
            for _ in 0..4 {
                step(&mut app, 0.25);
            }
            assert!(app.camera.eye().distance(close.eye()) < 0.01);
        }
    }

    #[test]
    fn the_wheel_turned_out_quickly_takes_larger_steps_up_to_twice_as_large() {
        let out = |ortho: bool, steps: f32, quick: bool| {
            let mut app = floor();
            app.camera.ortho = ortho;
            let (start, eye) = (app.camera.distance, app.camera.eye());
            for _ in 0..5 {
                if !quick {
                    app.nav.spin = None;
                }
                app.wheel_zoom(steps, 500.0, 400.0, 1000.0, 800.0);
            }
            // (a perspective moves about the point under the cursor, not about its target)
            match app.nav.wheel.filter(|_| !ortho) {
                Some(w) => ((app.camera.eye() - w.point).length() / (eye - w.point).length()).ln(),
                None => (app.camera.distance / start).ln(),
            }
        };
        for ortho in [false, true] {
            let (slow, quick) = (out(ortho, -1.0, false), out(ortho, -1.0, true));
            // steps of 1, 1.25, 1.5, 1.75 and then 2 times the usual one
            assert!((quick / slow - 7.5 / 5.0).abs() < 0.01, "ortho {ortho}: {quick} against {slow}");
            // inwards, and in the small parts of a touchpad, every step is the same
            for steps in [1.0, -0.2] {
                assert!((out(ortho, steps, true) - out(ortho, steps, false)).abs() < 1e-3, "ortho {ortho}, {steps}");
            }
        }
    }

    #[test]
    fn zooming_far_in_cuts_nothing_of_the_model_away() {
        // a small thing framed at a corner of the floor (as zooming to a selection does), looked
        // at nearly level: most of the floor then lies between the eye and it
        let mut app = floor();
        let corner = crate::model::Bounds { min: [49.0, 49.0, 1.5], max: [50.0, 50.0, 2.5] };
        for ortho in [true, false] {
            app.camera.yaw = std::f32::consts::FRAC_PI_4;
            app.camera.pitch = 0.3;
            app.camera.ortho = ortho;
            app.camera.fit(&corner, 1000.0 / 800.0);
            for _ in 0..30 {
                let _ = app.update(Message::Navigate(Navigate::Zoom { steps: 1.0, x: 500.0, y: 400.0, width: 1000.0, height: 800.0 }));
            }
            // every corner of the floor ahead of the eye is still inside the depth drawn
            let clip = app.camera.view_proj(1000.0 / 800.0);
            let (eye, forward) = (app.camera.eye(), app.camera.forward());
            for p in [Vec3::new(-50.0, -50.0, 2.0), Vec3::new(50.0, -50.0, 2.0), Vec3::new(-50.0, 50.0, 2.0), Vec3::new(50.0, 50.0, 2.0)] {
                let ahead = (p - eye).dot(forward);
                if ortho || ahead > 1.0 {
                    let z = clip.project_point3(p).z;
                    assert!((0.0..=1.0).contains(&z), "ortho {ortho}: {p} at depth {z}, {ahead} m ahead");
                }
            }
        }
    }

    #[test]
    fn the_menu_places_and_clears_the_pivot_and_orbits_keep_it() {
        let mut app = floor();
        app.context_menu = Some(glam::Vec2::new(600.0, 400.0));
        let _ = app.update(Message::ContextMenu(MenuItem::PivotHere));
        let marked = app.nav.marked.expect("a pivot on the floor");
        assert!((marked.z - 2.0).abs() < 1e-3 && marked.x > 1.0, "{marked}");
        // an orbit starting on it turns about it
        let _ = app.update(Message::Navigate(Navigate::Grab { x: 605.0, y: 400.0, width: 1000.0, height: 800.0, orbit: true }));
        assert_eq!(app.nav.pivot, Some(marked));
        let _ = app.update(Message::Navigate(Navigate::Release));
        // so does one starting elsewhere on the floor: the mark stays until it is let go
        let _ = app.update(Message::Navigate(Navigate::Grab { x: 300.0, y: 400.0, width: 1000.0, height: 800.0, orbit: true }));
        assert_eq!(app.nav.pivot, Some(marked));
        let _ = app.update(Message::Navigate(Navigate::Release));
        assert!(app.pivot_overlay().is_some_and(|m| m.fixed));
        // a double click in empty space lets it go
        app.camera.set_preset(ViewPreset::Front);
        let _ = app.update(Message::Navigate(Navigate::Pivot { x: 500.0, y: 20.0, width: 1000.0, height: 800.0 }));
        assert!(app.nav.marked.is_none() && app.pivot_overlay().is_none());
        // the menu lets a marked pivot go
        app.context_menu = Some(glam::Vec2::new(500.0, 400.0));
        let _ = app.update(Message::ContextMenu(MenuItem::PivotHere));
        assert!(app.has_marked_pivot());
        let _ = app.update(Message::ContextMenu(MenuItem::ClearPivot));
        assert!(!app.has_marked_pivot());
    }

    #[test]
    fn looking_around_shows_the_crosshair_until_the_release() {
        let mut app = floor();
        let _ = app.update(Message::Navigate(Navigate::Hold { x: 300.0, y: 200.0 }));
        assert!(app.crosshair_overlay().is_some_and(|c| c.at == Point::new(300.0, 200.0)));
        let _ = app.update(Message::Navigate(Navigate::Release));
        assert!(app.crosshair_overlay().is_none());
    }

    #[test]
    fn a_drag_turns_as_far_across_any_viewport_height() {
        let mut small = floor();
        small.viewport_size = (500.0, 400.0);
        let mut large = floor();
        large.viewport_size = (2000.0, 1600.0);
        // the same share of the view's height
        small.orbit_drag(40.0, 0.0);
        large.orbit_drag(160.0, 0.0);
        assert!((small.camera.yaw - large.camera.yaw).abs() < 1e-4, "{} vs {}", small.camera.yaw, large.camera.yaw);
    }

}
