#![allow(dead_code)]
//! Several files opened together: one that does not read, or a load that is cancelled, leaves the
//! others whole.
use crate::app::{App, Message, SaveTarget, Status};
use crate::loaders;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub mod tests {
    use super::*;

    /// A triangle whose corner lies at `x`.
    fn triangle(x: f32) -> String {
        format!("v {x} 0 0\nv {} 0 0\nv {x} 1 0\nf 1 2 3\n", x + 1.0)
    }

    fn file(name: &str, x: f32) -> loaders::Source {
        loaders::Source::Bytes { name: name.into(), data: Arc::new(triangle(x).into_bytes()) }
    }

    fn broken(name: &str) -> loaders::Source {
        loaders::Source::Bytes { name: name.into(), data: Arc::new(b"no model at all".to_vec()) }
    }

    /// Reads the files the app is loading, one after another, as the loading task does.
    fn read_all(app: &mut App) {
        while matches!(app.status, Status::Loading { .. }) {
            let read = loaders::load_stack(&app.loading_stack.0, &loaders::Progress::default()).map(Arc::new);
            let _ = app.update(Message::Loaded(read));
        }
    }

    fn names(app: &App) -> Vec<String> {
        app.models.iter().map(|entry| entry.model.file_name()).collect()
    }

    /// The left side of what each layer of the scene shows.
    fn lefts(app: &App) -> Vec<f32> {
        let scene = app.model.as_ref().expect("a scene");
        scene.layers.iter().map(|layer| layer.positions.chunks_exact(3).map(|p| p[0]).fold(f32::MAX, f32::min)).collect()
    }

    #[test]
    fn a_broken_file_among_several_leaves_the_others_whole_wherever_it_stands() {
        for at in 0..3 {
            let mut sources = vec![file("a.obj", 0.0), file("b.obj", 10.0)];
            sources.insert(at, broken("broken.glb"));
            let mut app = App::default();
            let first = sources.remove(0);
            let _ = app.update(Message::Picked(Some(first)));
            app.queue_added(sources);
            read_all(&mut app);
            assert_eq!(names(&app), ["a.obj", "b.obj"], "broken at {at}");
            assert_eq!(lefts(&app), [0.0, 10.0], "broken at {at}: both show");
            assert!(app.add_queue.is_empty() && !app.adding_model && !app.scene_stale);
            assert!(matches!(&app.status, Status::Error(e) if e.contains("broken.glb") && !e.contains("a.obj")), "broken at {at}: {:?}", app.status);
        }
    }

    #[test]
    fn a_file_that_does_not_open_takes_its_place_with_it() {
        let mut app = App::default();
        let _ = app.update(Message::Picked(Some(file("first.obj", 0.0))));
        read_all(&mut app);
        let place = |x: f64| Some((glam::DVec3::new(x, 0.0, 0.0), 0.0));
        app.placing_added = [place(100.0), place(200.0), place(300.0)].into();
        app.hiding_added = [true, true, false].into();
        let _ = app.update(Message::AddSeveral(vec![file("a.obj", 0.0), broken("broken.glb"), file("b.obj", 0.0)]));
        read_all(&mut app);
        assert_eq!(names(&app), ["first.obj", "a.obj", "b.obj"]);
        assert_eq!(app.models.iter().map(|entry| entry.placed.moved.x).collect::<Vec<_>>(), [0.0, 100.0, 300.0]);
        assert_eq!(app.models.iter().map(|entry| entry.visible).collect::<Vec<_>>(), [true, false, true]);
        assert!(app.placing_added.is_empty() && app.hiding_added.is_empty());
    }

    #[test]
    fn a_scene_needs_room_for_every_file_in_it() {
        let read = |name: &str| loaders::load_stack(&[file(name, 0.0)], &loaders::Progress::default()).map(Arc::new).unwrap();
        let mut app = App::default();
        assert_eq!(app.scene_bytes_with(&read("a.obj")), 0, "the first is the scene itself");
        app.add_model(read("a.obj"));
        let one = read("b.obj").bytes();
        assert!(one > 0);
        assert_eq!(app.scene_bytes_with(&read("b.obj")), 2 * one);
        app.add_model(read("b.obj"));
        assert_eq!(app.scene_bytes_with(&read("c.obj")), 3 * one);
    }

    #[test]
    fn files_that_none_of_them_open_leave_what_was_open() {
        let mut app = App::default();
        let _ = app.update(Message::Picked(Some(file("first.obj", 0.0))));
        read_all(&mut app);
        let _ = app.update(Message::AddSeveral(vec![broken("x.glb"), broken("y.glb")]));
        read_all(&mut app);
        assert_eq!(app.model.as_ref().unwrap().file_name(), "first.obj");
        assert_eq!(app.model.as_ref().unwrap().triangle_count(), 1);
        assert!(matches!(&app.status, Status::Error(e) if e.contains("x.glb") && e.contains("y.glb")), "{:?}", app.status);
        // the next file opened says nothing of them
        let _ = app.update(Message::AddPicked(Some(file("late.obj", 5.0))));
        read_all(&mut app);
        assert!(matches!(&app.status, Status::Loaded(_)), "{:?}", app.status);
        assert_eq!(names(&app), ["first.obj", "late.obj"]);
    }

    /// A project of three files in a folder of its own, the second and third moved.
    struct OnDisk(PathBuf);

    impl OnDisk {
        fn new(name: &str, apart: f64) -> OnDisk {
            let folder = std::env::temp_dir().join(format!("o3v-opening-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let mut app = App::default();
            for (k, name) in ["a.obj", "b.obj", "c.obj"].iter().enumerate() {
                std::fs::write(folder.join(name), triangle(0.0)).unwrap();
                let model = Arc::new(loaders::load(&folder.join(name)).unwrap());
                app.add_model(model);
                app.models.last_mut().into_iter().for_each(|entry| entry.placed.moved.x = apart * k as f64);
            }
            app.write_project(&folder.join("whole.ifcx"), true).expect("the project is written");
            OnDisk(folder)
        }

        fn spoil(&self, name: &str) {
            std::fs::write(self.0.join(name), "v here there everywhere\nf 1 2 3\n").unwrap();
            assert!(loaders::load(&self.0.join(name)).is_err(), "{name} still reads");
        }

        fn project(&self) -> PathBuf {
            self.0.join("whole.ifcx")
        }
    }

    impl Drop for OnDisk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn opened(project: &Path) -> App {
        let mut app = App::default();
        let _ = app.update(Message::Open(project.to_path_buf()));
        read_all(&mut app);
        app
    }

    /// Reads `n` of the files the app is loading.
    fn read_some(app: &mut App, n: usize) {
        for _ in 0..n {
            let read = loaders::load_stack(&app.loading_stack.0, &loaders::Progress::default()).map(Arc::new);
            let _ = app.update(Message::Loaded(read));
        }
    }

    #[test]
    fn cancelling_keeps_the_files_that_are_in_and_leaves_the_rest() {
        let four = || vec![file("a.obj", 0.0), file("b.obj", 10.0), file("c.obj", 20.0), file("d.obj", 30.0)];
        for read in 0..4 {
            let mut app = App::default();
            let mut sources = four();
            let _ = app.update(Message::Picked(Some(sources.remove(0))));
            app.queue_added(sources);
            read_some(&mut app, read);
            let Status::Loading { progress, .. } = &app.status else { panic!("{read}: {:?}", app.status) };
            let progress = progress.clone();
            let _ = app.update(Message::CancelLoad);
            assert!(progress.go_on().is_err(), "the reader is told");
            assert!(matches!(&app.status, Status::Loaded(_)), "{read}: {:?}", app.status);
            assert!(app.add_queue.is_empty() && !app.adding_model && !app.scene_stale);
            if read == 0 {
                assert!(app.model.is_none());
            } else {
                assert_eq!(lefts(&app), [0.0, 10.0, 20.0, 30.0][..read], "{read} were in");
                assert_eq!(names(&app).len(), read);
            }
            // and the next file opens as always
            let _ = app.update(Message::Dropped(PathBuf::from("late.obj")));
            assert_eq!(app.adding_model, read > 0);
            assert!(matches!(&app.status, Status::Loading { file, .. } if file == "late.obj"));
        }
    }

    /// The model of a triangle at `x`, as a reader leaves a part of its file.
    fn part(x: f32) -> crate::model::Model {
        loaders::load_stack(&[file("part.obj", x)], &loaders::Progress::default()).unwrap()
    }

    #[test]
    fn a_part_of_the_file_shows_while_it_is_read_and_the_view_stays_as_it_was_turned() {
        for looked_around in [false, true] {
            let mut app = App::default();
            let _ = app.update(Message::Picked(Some(file("a.obj", 0.0))));
            let Status::Loading { progress, .. } = &app.status else { panic!("{:?}", app.status) };
            let progress = progress.clone();
            let _ = app.update(Message::Tick);
            assert!(app.preview_shown().is_none(), "nothing is read yet");
            progress.show(part(0.0));
            let _ = app.update(Message::Tick);
            assert!(app.preview_shown().is_some() && app.model.is_none(), "a part shows, the model is not there");
            // the view follows the parts as they grow
            let first = app.camera;
            progress.show(part(50.0));
            let _ = app.update(Message::Tick);
            assert_ne!(app.camera.target, first.target);
            if looked_around {
                let _ = app.update(Message::Navigate(crate::viewport::Navigate::Orbit { dx: 80.0, dy: 20.0 }));
                let turned = app.camera;
                assert_ne!(turned.yaw, first.yaw);
                progress.show(part(90.0));
                let _ = app.update(Message::Tick);
                assert_eq!(app.camera, turned, "another part leaves the view alone");
            }
            let before = app.camera;
            let read = loaders::load_stack(&app.loading_stack.0, &loaders::Progress::default()).map(Arc::new);
            let _ = app.update(Message::Loaded(read));
            assert!(app.preview.is_none());
            assert_eq!(lefts(&app), [0.0], "the model alone shows");
            if looked_around {
                assert_eq!((app.camera.target, app.camera.yaw, app.camera.distance), (before.target, before.yaw, before.distance));
            } else {
                assert_ne!(app.camera.target, before.target, "the view fits the model");
            }
        }
    }

    #[test]
    fn a_part_that_shows_goes_with_a_load_that_is_cancelled() {
        let mut app = App::default();
        let _ = app.update(Message::Picked(Some(file("a.obj", 0.0))));
        let Status::Loading { progress, .. } = &app.status else { panic!("{:?}", app.status) };
        assert!(progress.wants_preview());
        progress.show(part(0.0));
        let _ = app.update(Message::Tick);
        let _ = app.update(Message::CancelLoad);
        assert!(app.preview.is_none() && app.model.is_none());
        // beside a model that is in, no part shows
        let _ = app.update(Message::Picked(Some(file("a.obj", 0.0))));
        read_all(&mut app);
        let _ = app.update(Message::Dropped(PathBuf::from("late.obj")));
        assert!(matches!(&app.status, Status::Loading { progress, .. } if !progress.wants_preview()));
    }

    #[test]
    fn a_model_with_less_detail_than_its_file_says_so() {
        let mut model = part(0.0);
        model.project.coverage = Some(crate::model::Coverage { shown: 4, models: 4, simplified: 1200 });
        let mut app = App::default();
        let _ = app.update(Message::Loaded(Ok(Arc::new(model))));
        assert!(matches!(&app.status, Status::Loaded(said) if said.contains("elements with less detail than in the file")), "{:?}", app.status);
    }

    #[test]
    fn a_file_with_nothing_to_draw_opens_says_what_it_holds_and_is_saved_as_it_was() {
        let text = r#"{"header": {"ifcxVersion": "ifcx_alpha"}, "imports": [], "schemas": {}, "data": [{"path": "w", "attributes": {"bsi::ifc::class": {"code": "IfcWall"}, "other::cost": 12.50}}]}"#;
        let mut app = App::default();
        let _ = app.update(Message::Picked(Some(loaders::Source::Bytes { name: "list.ifcx".into(), data: Arc::new(text.as_bytes().to_vec()) })));
        read_all(&mut app);
        assert!(matches!(&app.status, Status::Loaded(said) if said.ends_with("Nothing to draw; nodes in the file: 1 (IfcWall 1)")), "{:?}", app.status);
        assert!(app.model.as_ref().is_some_and(|m| m.layers.is_empty()) && app.camera.distance.is_finite());
        let _ = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        let opened = app.opened_file();
        let saved = crate::export::ifcx_keep::bytes(opened.lock().unwrap().as_ref(), app.model.clone().unwrap(), app.document_now(), "list.ifcx").unwrap().0;
        assert_eq!(String::from_utf8(saved).unwrap(), text);
        // half of it is no file: it is refused, and what was open stays
        let half = loaders::Source::Bytes { name: "half.ifcx".into(), data: Arc::new(text.as_bytes()[..text.len() / 2].to_vec()) };
        let _ = app.update(Message::Picked(Some(half)));
        read_all(&mut app);
        assert!(matches!(&app.status, Status::Error(said) if said.contains("cut off")), "{:?}", app.status);
        assert_eq!(app.model.as_ref().unwrap().file_name(), "list.ifcx");
    }

    #[test]
    fn a_file_that_is_read_already_is_not_cancelled_any_more() {
        let mut app = App::default();
        let _ = app.update(Message::Picked(Some(file("a.obj", 0.0))));
        let Status::Loading { progress, .. } = &app.status else { panic!("{:?}", app.status) };
        assert!(progress.answer(), "the reader hands the model over");
        let _ = app.update(Message::CancelLoad);
        read_all(&mut app);
        assert_eq!(app.model.as_ref().unwrap().file_name(), "a.obj");
    }

    #[test]
    fn the_loading_card_cancels_and_says_what_follows() {
        let mut app = App::default();
        let _ = app.update(Message::Picked(Some(file("a.obj", 0.0))));
        app.queue_added(vec![file("b.obj", 10.0), file("c.obj", 20.0)]);
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        ui.find("2 more files to follow").expect("what follows");
        ui.click("Cancel").expect("the button");
        assert!(ui.into_messages().any(|m| matches!(m, Message::CancelLoad)));
    }

    #[test]
    fn a_project_cancelled_halfway_does_not_save_over_its_file() {
        let disk = OnDisk::new("cancelled", 100.0);
        let mut app = App::default();
        let _ = app.update(Message::Open(disk.project()));
        read_some(&mut app, 2);
        let _ = app.update(Message::CancelLoad);
        assert_eq!(lefts(&app), [0.0, 100.0]);
        assert_eq!(app.save_target, None);
        assert!(matches!(&app.status, Status::Error(e) if e.contains("c.obj")), "{:?}", app.status);
        assert!(app.project_opening.is_none());
    }

    #[test]
    fn a_project_builds_its_scene_once_with_every_model_at_its_place() {
        let disk = OnDisk::new("whole", 100.0);
        let app = opened(&disk.project());
        assert_eq!(lefts(&app), [0.0, 100.0, 200.0]);
        assert_eq!(app.save_target, Some(SaveTarget::Project(disk.project())));
        // as often as a project whose models stand where their files have them
        let still = OnDisk::new("still", 0.0);
        assert_eq!(app.cut_epoch, opened(&still.project()).cut_epoch);
    }

    #[test]
    fn a_project_with_a_broken_file_opens_the_others_at_their_places() {
        for (gone, left, places) in [("a.obj", ["b.obj", "c.obj"], [100.0, 200.0]), ("b.obj", ["a.obj", "c.obj"], [0.0, 200.0]), ("c.obj", ["a.obj", "b.obj"], [0.0, 100.0])] {
            let disk = OnDisk::new(&format!("without-{gone}"), 100.0);
            disk.spoil(gone);
            let app = opened(&disk.project());
            assert_eq!(names(&app), left, "without {gone}");
            assert_eq!(lefts(&app), places, "without {gone}");
            assert!(matches!(&app.status, Status::Error(e) if e.contains(gone)), "{:?}", app.status);
            // Save would write the project without that file over the one that names it
            assert_eq!(app.save_target, None, "without {gone}");
        }
    }

    #[test]
    fn a_project_none_of_whose_files_open_leaves_what_was_open() {
        let disk = OnDisk::new("nothing", 0.0);
        ["a.obj", "b.obj", "c.obj"].iter().for_each(|name| disk.spoil(name));
        let mut app = App::default();
        let _ = app.update(Message::Picked(Some(file("before.obj", 7.0))));
        read_all(&mut app);
        let plane = app.plane.is_some();
        let _ = app.update(Message::Open(disk.project()));
        read_all(&mut app);
        assert_eq!(app.model.as_ref().unwrap().file_name(), "before.obj");
        assert_eq!(lefts(&app), [7.0]);
        assert!(app.project_opening.is_none() && app.plane.is_some() == plane);
        assert_eq!(app.save_target, None, "Save does not write the model open before over the project");
    }
}
