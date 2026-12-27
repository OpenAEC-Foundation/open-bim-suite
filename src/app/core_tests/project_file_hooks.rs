#![allow(dead_code)]
use suite_app::app::common::project_file::*;
use crate::app::{App};
use glam::{DVec3, Vec3};
use std::path::{Path};

pub mod tests {
    use super::*;

    fn project() -> Project {
        Project {
            version: 1,
            rules: None,
            more_rules: None,
            bcf: String::new(),
            work_packages: Default::default(),
            fm: Default::default(),
            classes: Default::default(),
            models: vec![
                Source { path: "models/architect.ifc".into(), visible: true, moved: [0.0; 3], zero: [0.0; 3], turned: 0.0, discipline: String::new(), party: String::new(), pattern: String::new(), base: String::new(), metadata: Default::default() },
                Source { path: "../structure/frame.rvt".into(), visible: false, moved: [12.5, -3.0, 0.25], zero: [1.0, 2.0, 3.0], turned: 12.5, discipline: "Structure".into(), party: "Engineer BV".into(), pattern: "frame*.rvt".into(), base: "site".into(), metadata: Default::default() },
            ],
            base: "world".into(),
            camera: Some(View { target: [1.0, 2.0, 3.0], distance: 40.0, yaw: 0.5, pitch: 0.3, fov_y: 0.8, ortho: true }),
            plane: Some(([0.0, 0.0, 1.0], 2.5)),
            cards: Vec::new(),
        }
    }

    /// A model of one square, from a file at `path`.
    fn square(path: &Path) -> std::sync::Arc<crate::model::Model> {
        let layer = crate::model::Layer {
            name: "Walls".into(),
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0],
            indices: vec![0, 1, 2, 0, 2, 3],
            elements: vec![(10, 0, 6)],
            ..Default::default()
        };
        std::sync::Arc::new(crate::model::Model::new(path.to_path_buf(), "IFC", vec![layer]))
    }

    #[test]
    fn linked_levels_are_loaded_data_and_real_edits_still_need_recovery() {
        for edited in [false, true] {
            let mut app = App::default();
            let folder = std::env::temp_dir();
            app.project_opening = Some(Opening { project: project(), folder: folder.clone(), missing: Vec::new() });
            app.set_model(square(&folder.join("models/architect.ifc")));
            if edited {
                app.modeller_insert_grid_for_test();
            }
            let mut linked = square(&folder.join("frame.ifc"));
            std::sync::Arc::get_mut(&mut linked).unwrap().project.levels.push(("Upper".into(), 3.0));
            app.add_model(linked);
            app.settle_project();
            app.keep_model_history();
            assert!(app.document.levels().iter().any(|l| l.name == "Upper"));
            assert_eq!(app.unsaved(), edited);
            assert_eq!(app.recovery_snapshot().is_some(), edited);
        }
    }

    #[test]
    fn two_files_opened_are_no_change_until_one_is_made() {
        let mut app = App::default();
        let folder = std::env::temp_dir();
        app.set_model(square(&folder.join("architect.ifc")));
        let mut second = square(&folder.join("frame.ifc"));
        std::sync::Arc::get_mut(&mut second).unwrap().project.levels.push(("Upper".into(), 3.0));
        app.add_model(second);
        app.keep_model_history();
        assert!(app.document.levels().iter().any(|l| l.name == "Upper"));
        assert!(!app.unsaved());
        app.modeller_insert_grid_for_test();
        assert!(app.unsaved());
    }

    #[test]
    fn a_session_saved_as_a_project_is_set_up_again_as_it_was() {
        let folder = std::env::temp_dir().join(format!("o3v-project-{}", std::process::id()));
        let (a, b) = (folder.join("models").join("architect.ifc"), folder.join("structure.ifc"));
        // the session: two models, the second moved, its zero point set, and hidden
        let mut app = App::default();
        app.set_model(square(&a));
        app.add_model(square(&b));
        app.models[1].placed.moved = DVec3::new(12.5, -3.0, 0.25);
        app.models[1].placed.zero = DVec3::new(1.0, 2.0, 3.0);
        app.models[1].placed.turned = 30.0;
        app.models[1].discipline = "Structure".into();
        app.models[1].party = "Engineer BV".into();
        app.replace_models();
        app.models[1].visible = false;
        app.restore_model_visibility();
        app.camera.yaw = 0.75;
        app.camera.distance = 42.0;
        app.plane = Some(crate::section::SectionPlane { normal: Vec3::Z, offset: 2.5 });
        let project = app.project_now(&folder);
        assert_eq!(project.models.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), ["models/architect.ifc", "structure.ifc"]);

        // opened again: the files load one after another, then the set-up is put back
        let project = Project::read(&project.write()).expect("the project reads back");
        let mut again = App::default();
        again.project_opening = Some(Opening { project, folder: folder.clone(), missing: Vec::new() });
        again.set_model(square(&a));
        again.add_model(square(&b));
        again.settle_project();
        assert!(again.project_opening.is_none());
        assert_eq!((again.models[0].visible, again.models[1].visible), (true, false));
        assert_eq!(again.models[1].placed.moved, DVec3::new(12.5, -3.0, 0.25));
        assert_eq!(again.models[1].placed.zero, DVec3::new(1.0, 2.0, 3.0));
        assert_eq!(again.models[1].placed.turned, 30.0, "the turn comes back with the project");
        assert_eq!((again.models[1].discipline.as_str(), again.models[1].party.as_str()), ("Structure", "Engineer BV"), "who made it comes back too");
        assert_eq!(again.models[0].placed.moved, DVec3::ZERO);
        // the moved model lies where it was moved to, and its layer is switched off
        let scene = again.model.as_ref().expect("a scene");
        let second = &scene.layers[again.models[1].layers.start];
        assert!((second.positions[0] - 12.5).abs() < 1e-4, "{:?}", &second.positions[..3]);
        assert!(again.visible[again.models[0].layers.start] && !again.visible[again.models[1].layers.start]);
        assert_eq!((again.camera.yaw, again.camera.distance), (0.75, 42.0));
        assert_eq!(again.plane.map(|p| p.offset), Some(2.5));
    }

    #[cfg(feature = "validator")]
    #[test]
    fn a_damaged_issue_of_a_project_leaves_the_others_and_is_named() {
        use base64::Engine;
        use std::io::Write;
        let folder = std::env::temp_dir();
        let a = folder.join("plant.ifc");
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, text) in [("a1/markup.bcf", "<Markup><Topic Guid=\"a1\"><Title>Door</Title></Topic></Markup>"), ("a2/markup.bcf", "<Markup><Topic Guid=\"a2\"><Title>Duct</Title>")] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        let mut project = project();
        project.models.truncate(1);
        project.bcf = base64::engine::general_purpose::STANDARD.encode(zip.finish().unwrap().into_inner());
        let mut app = App::default();
        app.project_opening = Some(Opening { project, folder, missing: Vec::new() });
        app.set_model(square(&a));
        app.settle_project();
        assert_eq!(app.collab.issues.topics.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Door"]);
        assert!(matches!(&app.status, crate::app::Status::Error(said) if said.contains("Duct (a2)")), "{:?}", app.status);
    }

    #[test]
    fn the_sensors_of_a_project_opened_are_no_change_and_no_step() {
        use crate::app::kinds::fm::{Register, Sensor};
        let folder = std::env::temp_dir().join(format!("suite-project-sensors-{}", std::process::id()));
        let a = folder.join("plant.ifc");
        let mut app = App::default();
        app.set_model(square(&a));
        app.fm.register = Register { sensors: vec![Sensor { name: "T1".into(), ..Sensor::default() }] };
        let project = Project::read(&app.project_now(&folder).write()).expect("the project reads back");
        let mut again = App::default();
        again.project_opening = Some(Opening { project, folder, missing: Vec::new() });
        again.set_model(square(&a));
        again.settle_project();
        assert_eq!(again.fm.register, app.fm.register);
        again.keep_model_history();
        assert!(!again.modeller.history.can_undo() && !again.unsaved());
        // the next project starts without them
        again.set_model(square(&a));
        again.keep_model_history();
        assert!(again.fm.register.is_empty() && !again.unsaved() && !again.modeller.history.can_undo());
    }

    #[test]
    fn a_newer_revision_of_a_file_opens_in_the_place_of_the_one_the_project_names() {
        let folder = std::env::temp_dir().join(format!("o3v-revision-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let (a, old, new) = (folder.join("architect.ifc"), folder.join("structure_rev1.ifc"), folder.join("structure_rev2.ifc"));
        // the session: the structure is placed by its site and corrected by hand
        let mut app = App::default();
        app.set_model(square(&a));
        app.add_model(square(&old));
        app.models[1].placed.moved = DVec3::new(21.735, 19.022, 0.0);
        app.models[1].placed.turned = 1.5;
        app.models[1].placed.base = "site".into();
        app.models[1].placed.pattern = "structure_rev*.ifc".into();
        let project = Project::read(&app.project_now(&folder).write()).expect("reads back");
        assert_eq!((project.models[1].pattern.as_str(), project.models[1].base.as_str()), ("structure_rev*.ifc", "site"));
        // the revision arrives: the old file is gone and the project opens the new one
        std::fs::write(&new, b"").unwrap();
        std::fs::write(&a, b"").unwrap();
        let (_, there, missing) = App::files(&folder.join("p.project.ifcx"), &project);
        assert_eq!((there, missing), (vec![a.clone(), new.clone()], Vec::<String>::new()));
        let mut again = App::default();
        again.project_opening = Some(Opening { project, folder: folder.clone(), missing: Vec::new() });
        again.set_model(square(&a));
        again.add_model(square(&new));
        again.settle_project();
        let entry = &again.models[1];
        assert_eq!((entry.placed.moved, entry.placed.turned), (DVec3::new(21.735, 19.022, 0.0), 1.5), "the correction survives the revision");
        assert_eq!((entry.placed.base.as_str(), entry.placed.pattern.as_str()), ("site", "structure_rev*.ifc"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A model of one square for each of `elements`, from a file at `path`: each element with
    /// its number in the file and the GlobalId it says it has.
    fn known(path: &Path, elements: &[(u64, &str)]) -> std::sync::Arc<crate::model::Model> {
        let mut layer = crate::model::Layer { name: "Walls".into(), ..Default::default() };
        for (k, (id, guid)) in elements.iter().enumerate() {
            let (x, base) = (2.0 * k as f32, 4 * k as u32);
            layer.positions.extend([x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, x, 1.0, 0.0]);
            layer.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            layer.elements.push((*id, 6 * k as u32, 6));
            layer.props.push((*id, serde_json::json!({ "GlobalId": guid }).to_string()));
        }
        std::sync::Arc::new(crate::model::Model::new(path.to_path_buf(), "IFC", vec![layer]))
    }

    /// Element `source` of model `model`, as the scene numbers it.
    fn in_scene(app: &App, model: u32, source: u64) -> u64 {
        app.model.as_ref().unwrap().element_with_key(crate::model::ElementKey { model, source }).expect("the element in the scene")
    }

    /// Picks element `id` of the scene and does `actions` to what the project says of it.
    fn say(app: &mut App, id: u64, actions: &[suite_app::app::common::linked_metadata::Action]) {
        app.selected = Some((0, Some(id)));
        for action in actions {
            let _ = app.update_origin(suite_app::app::common::origin::Message::Metadata(action.clone()));
        }
    }

    #[test]
    fn what_a_project_says_of_a_linked_object_follows_it_into_a_new_revision() {
        use suite_app::app::common::linked_metadata::Action;
        let folder = std::env::temp_dir().join(format!("o3v-linked-{}", std::process::id()));
        let (a, b) = (folder.join("architect.ifc"), folder.join("structure.ifc"));
        let mut app = App::default();
        app.set_model(known(&a, &[(10, "wall")]));
        app.add_model(known(&b, &[(10, "beam"), (11, "column")]));
        let rating = |app: &App, id: u64| app.project_metadata(id).and_then(|fields| fields.get("Fire rating")).cloned();
        // typed at the engineer's beam: the beam has it, the column and the architect's wall do not
        let beam = in_scene(&app, 1, 10);
        say(&mut app, beam, &[Action::Name(" Fire rating ".into()), Action::Value("60 min".into()), Action::Apply]);
        assert_eq!(rating(&app, beam).as_deref(), Some("60 min"));
        assert!(app.project_metadata(in_scene(&app, 1, 11)).is_none() && app.project_metadata(in_scene(&app, 0, 10)).is_none());
        // a name alone is no field
        let column = in_scene(&app, 1, 11);
        say(&mut app, column, &[Action::Name("Fire rating".into()), Action::Apply]);
        assert!(app.project_metadata(column).is_none());
        // a new revision numbers the beam anew: the field is still the beam's
        app.replace_model(1, known(&b, &[(77, "beam"), (78, "column")]));
        assert_eq!(rating(&app, in_scene(&app, 1, 77)).as_deref(), Some("60 min"));
        assert!(app.project_metadata(in_scene(&app, 1, 78)).is_none());
        // the project keeps it with the file, and gives it back when it is opened again
        let project = Project::read(&app.project_now(&folder).write()).expect("reads back");
        assert_eq!(project.models[1].metadata["GlobalId/beam"]["Fire rating"], "60 min");
        assert!(project.models[0].metadata.is_empty());
        let mut again = App::default();
        again.project_opening = Some(Opening { project, folder: folder.clone(), missing: Vec::new() });
        again.set_model(known(&a, &[(10, "wall")]));
        again.add_model(known(&b, &[(77, "beam"), (78, "column")]));
        again.settle_project();
        let beam = in_scene(&again, 1, 77);
        assert_eq!(rating(&again, beam).as_deref(), Some("60 min"));
        // typed at again, then taken away
        say(&mut again, beam, &[Action::Edit("Fire rating".into()), Action::Value("90 min".into()), Action::Apply]);
        assert_eq!(rating(&again, beam).as_deref(), Some("90 min"));
        say(&mut again, beam, &[Action::Remove("Fire rating".into())]);
        assert!(again.project_metadata(beam).is_none() && again.models[1].metadata.records.is_empty());
    }

    #[test]
    fn an_identity_two_objects_of_a_file_share_gets_no_project_data() {
        use suite_app::app::common::linked_metadata::Action;
        let folder = std::env::temp_dir().join(format!("o3v-twins-{}", std::process::id()));
        let file = folder.join("architect.ifc");
        // what a project held of it before the file had two of the same
        let held = |app: &mut App| {
            app.models[0].metadata.records.insert("GlobalId/twin".into(), [("Fire rating".to_string(), "60 min".to_string())].into());
        };
        let mut app = App::default();
        app.set_model(known(&file, &[(10, "twin"), (11, "twin"), (12, "alone")]));
        held(&mut app);
        // not shown, and not changed: nobody can tell whose it is
        assert!(app.project_metadata(10).is_none() && app.project_metadata(11).is_none());
        say(&mut app, 10, &[Action::Name("Fire rating".into()), Action::Value("90 min".into()), Action::Apply]);
        say(&mut app, 11, &[Action::Remove("Fire rating".into())]);
        assert_eq!(app.models[0].metadata.records["GlobalId/twin"]["Fire rating"], "60 min");
        assert!(matches!(app.status, crate::app::Status::Error(_)), "{:?}", app.status);
        // the one that is alone is typed at as any other
        say(&mut app, 12, &[Action::Name("Fire rating".into()), Action::Value("30 min".into()), Action::Apply]);
        assert_eq!(app.project_metadata(12).map(|fields| fields["Fire rating"].as_str()), Some("30 min"));
        // an element its file gives nothing to know it by has no fields
        let mut bare = App::default();
        bare.set_model(square(&file));
        say(&mut bare, 10, &[Action::Name("Fire rating".into()), Action::Value("30 min".into()), Action::Apply]);
        assert!(bare.project_metadata(10).is_none() && bare.models[0].metadata.records.is_empty());
    }

    #[test]
    fn a_file_placed_twice_in_a_project_comes_back_at_both_places() {
        let folder = std::env::temp_dir().join(format!("o3v-twice-{}", std::process::id()));
        let (a, block) = (folder.join("architect.ifc"), folder.join("block.ifc"));
        // the session: the same block twice, each moved and turned its own way, the second hidden
        let mut app = App::default();
        app.set_model(square(&a));
        app.add_model(square(&block));
        app.add_model(square(&block));
        app.models[1].placed.moved = DVec3::new(10.0, 0.0, 0.0);
        app.models[2].placed.moved = DVec3::new(0.0, 25.0, 0.0);
        app.models[2].placed.turned = 90.0;
        app.models[2].visible = false;
        let project = Project::read(&app.project_now(&folder).write()).expect("reads back");
        assert_eq!(project.models.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), ["architect.ifc", "block.ifc", "block.ifc"]);
        let mut again = App::default();
        again.project_opening = Some(Opening { project, folder: folder.clone(), missing: Vec::new() });
        again.set_model(square(&a));
        again.add_model(square(&block));
        again.add_model(square(&block));
        again.settle_project();
        assert_eq!(again.models[1].placed.moved, DVec3::new(10.0, 0.0, 0.0), "the first keeps its own place");
        assert_eq!((again.models[2].placed.moved, again.models[2].placed.turned), (DVec3::new(0.0, 25.0, 0.0), 90.0), "and the second its own");
        assert_eq!((again.models[1].visible, again.models[2].visible), (true, false));
    }

    #[test]
    fn a_file_named_as_it_is_goes_before_the_pattern_of_another_source() {
        let folder = std::env::temp_dir().join(format!("o3v-exact-{}", std::process::id()));
        let (a, one, two) = (folder.join("architect.ifc"), folder.join("structure_rev1.ifc"), folder.join("structure_rev2.ifc"));
        // two revisions kept side by side: the first follows its pattern, the second is named
        let mut app = App::default();
        app.set_model(square(&a));
        app.add_model(square(&one));
        app.add_model(square(&two));
        app.models[1].placed.pattern = "structure_rev*.ifc".into();
        app.models[1].placed.moved = DVec3::new(1.0, 0.0, 0.0);
        app.models[2].placed.moved = DVec3::new(2.0, 0.0, 0.0);
        let mut project = Project::read(&app.project_now(&folder).write()).expect("reads back");
        // the first source's own file is gone: its pattern fits both files that are there
        project.models[1].path = "structure_rev0.ifc".into();
        let mut again = App::default();
        again.project_opening = Some(Opening { project, folder: folder.clone(), missing: Vec::new() });
        again.set_model(square(&a));
        again.add_model(square(&two));
        again.add_model(square(&one));
        again.settle_project();
        assert_eq!(again.models[1].placed.moved, DVec3::new(2.0, 0.0, 0.0), "the file named keeps its place");
        assert_eq!(again.models[2].placed.moved, DVec3::new(1.0, 0.0, 0.0), "the pattern takes the one that is left");
    }

    #[test]
    fn saving_a_project_says_so_in_the_language_of_the_window() {
        let folder = std::env::temp_dir().join(format!("o3v-saved-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let said = |language: openaec_ui::Language| {
            crate::app::set_ui_language(language);
            let mut app = App::default();
            app.set_model(square(&folder.join("model.ifc")));
            app.save_project(folder.join("huis.ifcx"));
            match app.status {
                crate::app::Status::Loaded(text) => text,
                _ => panic!("saved"),
            }
        };
        let dutch = said(openaec_ui::Language::Dutch);
        let english = said(openaec_ui::Language::English);
        crate::app::set_ui_language(openaec_ui::Language::English);
        let _ = std::fs::remove_dir_all(&folder);
        assert!(dutch.starts_with("Project huis.ifcx opgeslagen") && !dutch.contains("Saved"), "{dutch}");
        assert!(english.starts_with("Saved project huis.ifcx"), "{english}");
    }
}
