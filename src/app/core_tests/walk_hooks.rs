#![allow(unused_imports, dead_code)]
use suite_app::app::common::walk::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use glam::Vec3;
use web_time::Instant;

pub mod tests {
    use super::*;
    use std::time::Duration;

    fn app_with_model() -> App {
        let mut app = App::default();
        app.set_model(std::sync::Arc::new(crate::model::Model::new(std::path::PathBuf::from("empty.obj"), "OBJ", Vec::new())));
        app
    }

    #[test]
    fn a_held_key_moves_the_camera_every_frame_by_the_time() {
        let mut app = app_with_model();
        app.camera.yaw = 0.0;
        app.camera.pitch = 0.0;
        let start = app.camera.target;
        let _ = app.update(Message::WalkKey { key: 'w', down: true, fast: false });
        let t0 = app.walking.last.unwrap();
        app.walk_frame(t0 + Duration::from_millis(50));
        app.walk_frame(t0 + Duration::from_millis(100));
        let moved = app.camera.target - start;
        // yaw 0 looks along −X: 0.1 s at walking speed
        assert!((moved.x + WALK * 0.1).abs() < 1e-4, "{moved:?}");
        assert!(moved.y.abs() < 1e-5 && moved.z.abs() < 1e-5);
        // let go: it stands still
        let _ = app.update(Message::WalkKey { key: 'w', down: false, fast: false });
        let here = app.camera.target;
        app.walk_frame(t0 + Duration::from_millis(200));
        assert_eq!(app.camera.target, here);
    }

    #[test]
    fn two_keys_walk_diagonally_no_faster_and_shift_runs() {
        let mut app = app_with_model();
        let start = app.camera.target;
        let _ = app.update(Message::WalkKey { key: 'w', down: true, fast: true });
        let _ = app.update(Message::WalkKey { key: 'd', down: true, fast: true });
        let t0 = app.walking.last.unwrap();
        app.walk_frame(t0 + Duration::from_millis(100));
        let moved = (app.camera.target - start).length();
        assert!((moved - RUN * 0.1).abs() < 1e-4, "{moved}");
    }

    #[test]
    fn a_late_frame_moves_no_further_than_a_short_step() {
        let mut app = app_with_model();
        let start = app.camera.target;
        let _ = app.update(Message::WalkKey { key: 'e', down: true, fast: false });
        let t0 = app.walking.last.unwrap();
        app.walk_frame(t0 + Duration::from_secs(3));
        assert!(((app.camera.target - start).z - WALK * LONGEST_STEP).abs() < 1e-4);
    }

    #[test]
    fn flying_goes_up_and_down_with_the_view_and_walking_stays_level() {
        let looking_down = |nav: KeyNavigation| {
            let mut app = app_with_model();
            app.key_navigation = nav;
            app.camera.yaw = 0.0;
            app.camera.pitch = 30f32.to_radians();
            let start = app.camera.target;
            let _ = app.update(Message::WalkKey { key: 'w', down: true, fast: false });
            let t0 = app.walking.last.unwrap();
            app.walk_frame(t0 + Duration::from_millis(100));
            app.camera.target - start
        };
        let fly = looking_down(KeyNavigation::Fly);
        // pitch 30° looks down at 30°: forward goes down by half its length
        assert!((fly.length() - WALK * 0.1).abs() < 1e-4 && (fly.z + WALK * 0.1 * 0.5).abs() < 1e-4, "{fly:?}");
        let walk = looking_down(KeyNavigation::Walk);
        assert!(walk.z.abs() < 1e-6 && (walk.length() - WALK * 0.1).abs() < 1e-4, "{walk:?}");
        let mut app = app_with_model();
        app.key_navigation = KeyNavigation::Off;
        let _ = app.update(Message::WalkKey { key: 'w', down: true, fast: false });
        assert!(!app.walking.any());
    }

    #[test]
    fn without_a_model_or_on_a_sheet_nothing_walks() {
        let mut app = App::default();
        let _ = app.update(Message::WalkKey { key: 'w', down: true, fast: false });
        assert!(!app.walking.any());
        assert_eq!(walk_key('x'), None);
        assert_eq!(walk_key('A'), Some(3));
    }
}
