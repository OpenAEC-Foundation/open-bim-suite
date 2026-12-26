#![allow(dead_code)]
//! Tests of the validator crate that drive `update` or the views, or need the hooks of the top, so they run here.

pub mod panel {
    #![allow(dead_code)]
    use crate::app::kinds::validator::view::Choice;
    use suite_validator::panel::*;
    use crate::app::ext::*;
    use crate::app::{App, Message};
    use crate::collab::clash::{Kind};
    use crate::collab::rules::{ClashRule, Selector};
    use crate::model::Model;
    use crate::selection::Pickable;
    use bim_bcf::issues::{Issues, Topic};
    use glam::{Vec3};
    use openaec_ui::Language;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool};
    use std::sync::Arc;


    use crate::model::Layer;

    /// Two boxes as elements 1 and 2 of one layer, the second sunk into the first.
    pub(crate) fn two_blocks() -> Model {
        blocks(&[(1u64, [0.0f32, 0.0, 0.0], [4.0f32, 0.2, 3.0]), (2, [1.0, -1.0, 1.0], [1.3, 1.0, 1.3])])
    }

    /// Boxes as elements of one layer: the first a wall, the others pipes.
    pub(crate) fn blocks(boxes: &[(u64, [f32; 3], [f32; 3])]) -> Model {
        let mut layer = Layer { name: "Walls".into(), color: [0.8; 3], positions: Vec::new(), normals: Vec::new(), colors: None, indices: Vec::new(), elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), inside: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None };
        for &(id, lo, hi) in boxes {
            let first = layer.indices.len() as u32;
            let base = (layer.positions.len() / 3) as u32;
            for i in 0..8 {
                layer.positions.extend([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
                layer.normals.extend([0.0, 0.0, 1.0]);
            }
            for quad in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
                layer.indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]].map(|i: u32| base + i));
            }
            layer.elements.push((id, first, 36));
            let class = if id == 1 { "IfcWall" } else { "IfcPipeSegment" };
            layer.props.push((id, format!("{{\"IfcType\":\"{class}\",\"Name\":\"E{id}\",\"GlobalId\":\"guid-{id}\"}}")));
        }
        Model::new(PathBuf::from("house.ifc"), "IFC", vec![layer])
    }

    fn row(rule: &str, a: u64, b: u64, at: [f32; 3]) -> ClashRow {
        ClashRow { rule: rule.into(), a, b, a_name: format!("E{a}"), b_name: format!("E{b}"), kind: Kind::Crossing, at, distance: 0.01, decision: Decision::Open, group: 0, copy: false, key: String::new(), assigned: String::new(), note: String::new(), fresh: false, reach: Reach::Partly, nearest: None, severity: Default::default() }
    }

    #[test]
    fn finding_closes_on_its_box_from_a_visible_side() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let model = app.model.clone().unwrap();
        let before = app.fitted(app.camera);
        let _ = app.collab_update(Event::Finding(0, 2));
        let (_, camera, _) = app.anim.expect("finding starts a camera move");
        let cut = app.collab.clash_cut.expect("a box around the finding");
        assert_eq!(camera.target, Vec3::from_array(cut.world_bounds().center()));
        assert!(camera.distance < before.distance);
        assert!(app.hidden.is_empty());
        let mesh = &model.layers[0];
        let sample = mesh.indices[36..39].iter().map(|&i| {
            let start = 3 * i as usize;
            app.model_matrix().transform_point3(Vec3::from_slice(&mesh.positions[start..start + 3]))
        }).sum::<Vec3>() / 3.0;
        let projection = camera.view_proj(app.aspect());
        let point = projection.project_point3(sample);
        let (_, _, hit) = app.cast_from_view(&model, projection, point.x, point.y);
        let (layer, triangle, _) = hit.expect("finding visible from chosen camera");
        assert_eq!(model.layers[layer].element_at(triangle), Some(2));
    }

    #[test]
    fn a_zipped_ifc_file_is_checked_as_the_file_in_it() {
        use std::io::Write;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let file = root.join("test-models/ifc-wall-opening.ifc");
        let ids = root.join("assets/ids/NL_BIM_Basis_ILS_v2.ids");
        let dir = std::env::temp_dir().join(format!("o3v-check-zip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("box.IFCZIP");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        zip.start_file("nested/box.ifc", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&std::fs::read(&file).unwrap()).unwrap();
        drop(zip.finish().unwrap());
        // the rules of an IDS file come out the same for the file and for its archive
        let check = |path: &std::path::Path| {
            let mut app = App::default();
            app.set_model(Arc::new(crate::loaders::load(path).unwrap()));
            let out = dir.join("result.json");
            app.collab_check_to(Some("Model quality"), Some(&ids), &out, None).unwrap();
            let data: serde_json::Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
            data[0]["report"]["specifications"].as_array().unwrap().iter().filter(|s| s["source"] == "ids").cloned().collect::<Vec<_>>()
        };
        let expected = check(&file);
        assert!(!expected.is_empty());
        assert_eq!(check(&archive), expected);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_model_is_checked_without_a_window_and_the_report_and_the_issues_are_written() {
        let dir = std::env::temp_dir().join(format!("o3v-check-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("test-models/ifc-wall-opening.ifc");
        let mut app = App::default();
        app.set_model(Arc::new(crate::loaders::load(&file).unwrap()));
        let (lines, failed) = app.collab_check_to(Some("basic"), None, &dir.join("check.json"), Some(&dir.join("failed.bcf"))).unwrap();
        assert!(lines[0].starts_with("ifc-wall-opening.ifc: "), "{lines:?}");
        let report: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("check.json")).unwrap()).unwrap();
        assert_eq!(report[0]["model"], "ifc-wall-opening.ifc");
        // an issue per rule that failed, as BCF
        assert_eq!(Issues::read(&std::fs::read(dir.join("failed.bcf")).unwrap()).unwrap().topics.len(), failed);
        // the other kinds of report, and what is no report
        assert!(app.collab_check_to(None, None, &dir.join("check.html"), None).is_ok());
        assert!(std::fs::read_to_string(dir.join("check.html")).unwrap().contains("<html"));
        assert!(app.collab_check_to(None, None, &dir.join("check.doc"), None).is_err());
        assert!(app.collab_check_to(Some("no such set"), None, &dir.join("check.json"), None).unwrap_err().contains("Model quality"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_summary_of_a_check_is_set_against_the_check_before_in_the_app_and_from_a_file() {
        let dir = std::env::temp_dir().join(format!("o3v-check-summary-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("test-models/ifc-wall-opening.ifc");
        let open = || {
            let mut app = App::default();
            app.set_model(Arc::new(crate::loaders::load(&file).unwrap()));
            app
        };
        let summary = |app: &mut App, name: &str| {
            app.collab_check_to(Some("basic"), None, &dir.join(name), None).unwrap();
            std::fs::read_to_string(dir.join(name)).unwrap()
        };
        // the first run has nothing to compare with
        let mut app = open();
        let first = summary(&mut app, "first.txt");
        assert!(first.starts_with("Check summary ") && first.contains("ifc-wall-opening.ifc: ") && first.contains("No run before to compare with."), "{first}");
        // the second run in the same app is set against the first: the same model, so nothing started or was solved
        let second = summary(&mut app, "second.txt");
        assert!(!second.contains("No run before") && !second.contains("Failing since") && !second.contains("Solved since"), "{second}");
        // a new app takes the earlier run from the JSON file a check wrote, as the command line does with --since
        summary(&mut app, "before.json");
        let mut app = open();
        app.collab_load_before(&dir.join("before.json")).unwrap();
        let daily = summary(&mut app, "daily.txt");
        assert!(!daily.contains("No run before") && !daily.contains("Solved since"), "{daily}");
        // and in Dutch
        app.collab.language = Language::Dutch;
        let nl = summary(&mut app, "dutch.txt");
        assert!(nl.starts_with("Samenvatting controle ") && nl.contains(" regels, "), "{nl}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clash_is_looked_at_and_cut_where_it_clashes_and_its_issue_gets_a_picture() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        // the small block through the 4 m wall
        assert!(!app.section_on);
        let _ = app.collab_update(Event::Clashed(app.collab.run, vec![row("t", 1, 2, [1.15, 0.1, 1.15])]));
        assert_eq!(app.collab.clash, Some(0));
        let section = app.section.expect("a section box");
        // the box holds both elements whole: the 4 m wall and the block through it
        assert!(section.min.x < 0.0 && section.max.x > 4.0 && section.min.y < -1.0 && section.max.y > 1.0, "{section:?}");
        assert!(app.section_on);
        // the issue made of it gets a picture of the clash, and the view comes back
        let selected = app.sel.items().to_vec();
        let topics = app.collab.issues.topics.len();
        let _ = app.collab_update(Event::IssueFromClash(0));
        assert_eq!(app.collab.issues.topics.len(), topics + 1);
        assert!(app.collab.clash_shown.is_some() && app.sel.is_empty(), "the clash shown in its colours while the picture is taken");
        app.viewport_size = (40.0, 30.0);
        app.viewport_origin = (0.0, 0.0);
        let shot = iced::window::Screenshot::new(vec![200u8; 40 * 30 * 4], iced::Size::new(40, 30), 1.0);
        let _ = app.collab_update(Event::ClashShot(Arc::new(shot)));
        let view = &app.collab.issues.topics[topics].viewpoints[0];
        assert!(view.snapshot.as_ref().is_some_and(|(name, png)| name == "snapshot.png" && png.get(1..4) == Some(&b"PNG"[..])));
        assert!(app.collab.clash_shown.is_none() && app.collab.clash_shots.is_empty());
        assert_eq!(app.sel.items().to_vec(), selected);
        assert_eq!(view.clipping_planes.len(), 6);
        let saved = view.clone();
        app.section_on = false;
        app.section = None;
        app.collab_show_viewpoint(&saved);
        // the issue shows the clash in the cut at it: around the block, its side towards the camera
        // through the clash, and not along the 4 m wall as the box of both elements is
        let restored = app.section.unwrap();
        assert!(app.section_on && (restored.max - restored.min).x < 2.0 && (section.max - section.min).x > 4.0, "{restored:?} in {section:?}");
        assert!([restored.min.x, restored.max.x].contains(&1.15) || [restored.min.y, restored.max.y].contains(&0.1), "{restored:?}");
    }

    #[test]
    fn whom_a_clash_is_for_and_what_is_said_of_it_last_to_the_next_run_and_go_with_its_issue() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::Clashed(app.collab.run, vec![row("t", 1, 2, [1.15, 0.1, 1.15])]));
        let _ = app.collab_update(Event::ClashFor(0, Choice(0, "Jan".into())));
        let _ = app.collab_update(Event::ClashNote(0, "Sparing verplaatsen".into()));
        // the run says when it was made
        let run = app.collab.rules().unwrap().clash_runs.last().cloned().unwrap();
        assert_eq!(run.date.len(), 16, "{run:?}");
        // found again by the next run, it is still Jan's, with what was said
        app.collab_remember();
        let _ = app.collab_update(Event::Clashed(app.collab.run, vec![row("t", 1, 2, [1.15, 0.1, 1.15])]));
        let clash = app.collab.clashes[0].clone();
        assert_eq!((clash.assigned.as_str(), clash.note.as_str()), ("Jan", "Sparing verplaatsen"));
        // and the issue made of it is his, and says it
        let _ = app.collab_update(Event::IssueFromClash(0));
        let topic = app.collab.issues.topics.last().unwrap();
        assert_eq!(topic.assigned_to, "Jan");
        assert!(topic.description.ends_with("Sparing verplaatsen"), "{}", topic.description);
        // picked again, the same person lets it go
        let _ = app.collab_update(Event::ClashFor(0, Choice(0, "Jan".into())));
        assert!(app.collab.clashes[0].assigned.is_empty());
    }

    #[test]
    fn a_group_opened_shows_its_first_clash() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::Clashed(app.collab.run, vec![row("t", 1, 2, [1.15, 0.1, 1.15])]));
        let group = app.collab.clashes[0].group;
        // the group closed and the view let go
        let _ = app.collab_update(Event::PickGroup(group));
        assert_eq!(app.collab.open_group, None);
        app.collab.clash = None;
        app.section = None;
        app.section_on = false;
        app.sel.clear();
        // opened again: the two elements of its first clash picked, the box around it
        let _ = app.collab_update(Event::PickGroup(group));
        assert_eq!((app.collab.open_group, app.collab.clash), (Some(group), None));
        assert_eq!(app.sel.len(), 2);
        let section = app.section.expect("the box around the clash");
        // both whole elements lie in it, each in its own colour in place of the selection's
        let both = app.selection_bounds().unwrap();
        assert!(app.section_on && section.contains(Vec3::from_array(both.min)) && section.contains(Vec3::from_array(both.max)), "{section:?}");
        assert_eq!(app.collab.pointed, [(1, false), (2, true)]);
        // and their edges are drawn through everything, the first red and the second blue
        for color in [[214, 40, 40, 255], [30, 100, 220, 255]] {
            assert!(app.through_lines.iter().any(|(_, c)| *c == color));
        }
        assert_eq!(app.unit_looks.iter().filter(|look| look[0] > 0.0).count(), 2);
    }

    #[test]
    fn a_horizontal_clash_cuts_at_the_contact_elevation() {
        let mut layers = two_blocks().layers;
        for vertex in layers[0].positions.chunks_exact_mut(3) {
            vertex[2] *= 0.1;
        }
        let mut app = App::default();
        app.set_model(Arc::new(Model::new(PathBuf::from("floor.ifc"), "IFC", layers.iter().cloned().collect())));
        let contact = [1.15, 0.1, 0.115];
        let (cut, _, pitch) = app.collab_clash_cut(&row("t", 1, 2, contact)).unwrap();
        assert!([cut.min.z, cut.max.z].contains(&contact[2]));
        assert!(pitch.abs().to_degrees() > 60.0);
    }

    #[test]
    fn a_group_decides_and_makes_one_issue_and_a_pair_two_tests_find_is_one_clash() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        // two tests that find the same pair: one clash, with the first
        let model = app.model.clone().unwrap();
        let models = vec![("house.ifc".to_string(), 0..1)];
        let all = ClashRule { name: "all".into(), ..ClashRule::default() };
        let walls = ClashRule { name: "walls".into(), a: Selector::classes(&["IfcWall"]), ..ClashRule::default() };
        let found = run_clashes(&model, &models, &[all, walls], &AtomicBool::new(false));
        assert_eq!(found.iter().map(|c| c.rule.as_str()).collect::<Vec<_>>(), ["all"]);
        assert!(!found[0].copy);
        app.collab.clashes = vec![row("t", 1, 2, [0.0; 3]), row("t", 1, 3, [0.5, 0.0, 0.0]), row("t", 4, 5, [9.0, 0.0, 0.0])];
        let _ = app.collab_update(Event::GroupBy(GroupChoice(Grouping::Element, String::new())));
        let _ = app.collab_update(Event::DecideGroup(0, Decision::Accepted));
        assert_eq!(app.collab.clashes.iter().map(|c| c.decision).collect::<Vec<_>>(), [Decision::Accepted, Decision::Accepted, Decision::Open]);
        let _ = app.collab_update(Event::DecideGroup(0, Decision::Open));
        let before = app.collab.issues.topics.len();
        let _ = app.collab_update(Event::IssuesFromClashes);
        // one issue for the group of two, one for the clash on its own
        assert_eq!(app.collab.issues.topics.len(), before + 2);
        let group = &app.collab.issues.topics[before];
        assert!(group.title.contains("(2 clashes)") && group.description.lines().count() == 2, "{} / {}", group.title, group.description);
    }

    #[test]
    fn the_model_colours_by_a_property_keeps_sets_and_makes_a_takeoff() {
        use suite_validator::inform::{Event as I, CLASS};
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Colours));
        let class = app.collab.inform.keys.iter().find(|k| k.key == CLASS).cloned().unwrap();
        let _ = app.collab_update(Event::Inform(I::ColourBy(class)));
        let legend: Vec<(String, usize)> = app.collab.inform.legend.iter().map(|r| (r.value.clone(), r.ids.len())).collect();
        assert_eq!(legend.len(), 2, "{legend:?}");
        assert_eq!(app.collab.inform.painted.len(), 2);
        assert!(app.unit_looks.iter().skip(1).any(|l| l[0] > 0.0), "the units take the colours");
        // a value of the legend as a set, and the selection as another
        let _ = app.collab_update(Event::Inform(I::LegendSet(0)));
        let _ = app.collab_update(Event::Inform(I::LegendPick(1)));
        let _ = app.collab_update(Event::Inform(I::SetName("Pick".into())));
        let _ = app.collab_update(Event::Inform(I::SaveSet));
        let sets = app.collab.rules().unwrap().selection_sets.clone();
        assert_eq!(sets.len(), 2);
        assert_eq!(app.set_elements(&sets[0]), app.collab.inform.legend[0].ids);
        assert_eq!((sets[1].name.as_str(), app.set_elements(&sets[1])), ("Pick", app.collab.inform.legend[1].ids.clone()));
        // off: as it was
        let _ = app.collab_update(Event::Inform(I::ColourBy(app.collab.inform.keys[0].clone())));
        assert!(app.collab.inform.painted.is_empty());
        // a takeoff of all, by class: a row per class and a total of the two
        let _ = app.collab_update(Event::Inform(I::TakeoffGroup(0, app.collab.inform.keys.iter().find(|k| k.key == CLASS).cloned().unwrap())));
        let takeoff = app.collab.inform.draft.clone();
        let table = app.takeoff_schedule(&takeoff).unwrap();
        assert_eq!(table.rows.len(), 3);
        let total = table.rows.last().unwrap();
        assert!(total.total && total.cells[1].as_deref() == Some("2"), "{:?}", total.cells);
        // the wall: 4 × 0.2 × 3 m, its side 12 m², its volume 2.4 m³
        let wall = table.rows.iter().find(|r| r.cells[0].as_deref() == Some("IfcWall")).unwrap();
        assert_eq!(wall.cells[2..].iter().map(|c| c.clone().unwrap()).collect::<Vec<_>>(), ["4.00", "12.00", "2.400"]);
        let _ = app.collab_update(Event::Inform(I::MakeTakeoff));
        assert!(app.schedules.iter().any(|s| s.computed && s.columns[0] == "Class"));
        // the same with the layers across: a column for each, and the total of a row and of a column
        let layer = app.collab.inform.keys.iter().find(|k| k.key == suite_validator::inform::LAYER).cloned().unwrap();
        let _ = app.collab_update(Event::Inform(I::TakeoffAcross(layer)));
        let _ = app.collab_update(Event::Inform(I::TakeoffShows(crate::collab::rules::Amount::Length)));
        let takeoff = app.collab.inform.draft.clone();
        let table = app.takeoff_schedule(&takeoff).unwrap();
        assert_eq!((table.columns.len(), table.columns[0].as_str(), table.columns.last().unwrap().as_str()), (3, "Class", "Total"), "{:?}", table.columns);
        let wall = table.rows.iter().find(|r| r.cells[0].as_deref() == Some("IfcWall")).unwrap();
        assert_eq!((wall.elements.as_slice(), wall.cells[1].as_deref(), wall.cells[2].as_deref()), (&[1u64][..], Some("4.00"), Some("4.00")));
        assert_eq!(table.rows.last().unwrap().elements.len(), 2);
        // by class both ways: a cell without elements stays empty
        let class = app.collab.inform.keys.iter().find(|k| k.key == CLASS).cloned().unwrap();
        let _ = app.collab_update(Event::Inform(I::TakeoffAcross(class)));
        let _ = app.collab_update(Event::Inform(I::TakeoffShows(crate::collab::rules::Amount::Count)));
        let table = app.takeoff_schedule(&app.collab.inform.draft.clone()).unwrap();
        let wall = table.rows.iter().find(|r| r.cells[0].as_deref() == Some("IfcWall")).unwrap();
        let mut cells: Vec<&str> = wall.cells[1..3].iter().map(|c| c.as_deref().unwrap()).collect();
        cells.sort_unstable();
        assert_eq!((cells, wall.cells[3].as_deref()), (vec!["", "1"], Some("1")));
    }

    #[test]
    fn the_report_is_in_the_house_style_of_the_project_until_one_is_set_for_it() {
        let mut app = App::default();
        app.collab.house = Default::default();
        assert_eq!(app.report_house(), Default::default(), "the suite's own style");
        app.house.company.name = "Office".into();
        app.house.logo = Some("data:image/png;base64,AAAA".into());
        let house = app.report_house();
        assert_eq!((house.company.as_str(), house.style.logo.as_deref()), ("Office", Some("data:image/png;base64,AAAA")));
        app.collab.house.company = "Other office".into();
        assert_eq!(app.report_house().company, "Other office");
    }

    #[test]
    fn the_report_holds_the_clashes_as_pdf_and_as_a_workbook() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let model = app.model.clone().unwrap();
        let models = vec![("house.ifc".to_string(), 0..1)];
        app.collab.clashes = run_clashes(&model, &models, &[ClashRule { name: "all".into(), ..ClashRule::default() }], &AtomicBool::new(false));
        group_clashes(&mut app.collab.clashes, Grouping::Element);
        use suite_validator::reports::Scope;
        use crate::export::report::{Block, Jpeg};
        // the group pictured: a picture of it, and its clash in a table under it
        assert_eq!(app.report_pictured(), [0]);
        let picture = Jpeg { bytes: vec![0xFF, 0xD8, 0xFF, 0xD9], width: 64, height: 48 };
        let pictures = HashMap::from([(0, picture.clone())]);
        let blocks = app.report_blocks(Scope::All, Language::English, &pictures, &HashMap::new());
        assert!(blocks.iter().any(|b| matches!(b, Block::Picture { .. })));
        assert!(blocks.iter().any(|b| matches!(b, Block::Table { rows, .. } if rows.iter().any(|r| r.cells.iter().any(|c| c == "E1 (IfcWall)")))));
        let cover = app.report_cover(Scope::All, Language::English, Some(picture));
        assert!(cover.title == "Check and clash report" && cover.facts.iter().any(|(k, v)| k == "Clashes" && v.starts_with("1 in 1")), "{cover:?}");
        let pdf = crate::export::report::report_pdf(&app.report_house(), &cover, &app.report_title(Scope::All, Language::English), &app.report_date(), &blocks);
        let text: String = pdf.iter().map(|&b| b as char).collect();
        assert!(text.starts_with("%PDF-1.4") && text.contains("/Im2 ") && text.contains("/DCTDecode"));
        let sheets = app.report_sheets(Language::English);
        assert_eq!(sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Rules", "Findings", "Clash groups", "Clashes", "Issues"]);
        assert_eq!(sheets[3].rows.len(), 1);
        let book = crate::export::xlsx::workbook(&sheets.iter().collect::<Vec<_>>()).unwrap();
        assert!(book.starts_with(b"PK"));
    }

    #[test]
    fn a_second_run_keeps_the_decisions_and_tells_what_is_new_and_what_is_solved() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        // the first run: one clash, accepted
        let mut first = vec![row("t", 1, 2, [0.0; 3])];
        app.collab_take_clashes(&mut first);
        assert!(!app.collab.compared && !first[0].fresh && first[0].key == "guid-1|guid-2", "{:?}", first[0].key);
        app.collab.clashes = first;
        let _ = app.collab_update(Event::Decide(0, Decision::Accepted));
        // the second: that one again (the other way round) and one more
        app.collab_remember();
        let mut second = vec![row("t", 2, 1, [0.0; 3]), row("t", 1, 7, [1.0, 0.0, 0.0])];
        app.collab_take_clashes(&mut second);
        assert_eq!(second.iter().map(|c| (c.decision, c.fresh)).collect::<Vec<_>>(), [(Decision::Accepted, false), (Decision::Open, true)]);
        assert!(app.collab.compared && app.collab.resolved.is_empty());
        app.collab.clashes = second;
        // the third finds only the new one: the first is solved
        app.collab_remember();
        let mut third = vec![row("t", 1, 7, [1.0, 0.0, 0.0])];
        app.collab_take_clashes(&mut third);
        assert_eq!((third[0].fresh, app.collab.resolved.len(), app.collab.resolved[0].a.as_str()), (false, 1, "E2"));
        let runs = app.collab.rules().unwrap().clash_runs.clone();
        assert_eq!(runs.iter().map(|r| (r.total, r.new, r.resolved, r.open)).collect::<Vec<_>>(), [(1, 0, 0, 1), (2, 1, 0, 1), (1, 0, 1, 1)]);
    }

    #[test]
    fn the_remote_list_gives_the_real_gap_and_both_nearest_points_of_a_clearance_clash() {
        // a wall and a pipe 50 mm off its face: not touching, so not 0
        let mut app = App::default();
        app.set_model(Arc::new(blocks(&[(1, [0.0, 0.0, 0.0], [4.0, 0.2, 3.0]), (2, [1.0, 0.25, 1.0], [1.3, 0.6, 1.3])])));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::ClashKindOf(0, crate::collab::rules::ClashKind::Clearance));
        let _ = app.collab_update(Event::ClashAmount(0, "100".into()));
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        assert_eq!(run["clashes"], 1, "{run}");
        let list = app.collab_command("collab_clashes", &serde_json::json!({ "action": "list" })).unwrap();
        let first = &list["clashes"][0];
        assert_eq!((first["kind"].as_str(), first["distance_mm"].as_f64()), (Some("Near"), Some(50.0)), "{first}");
        let nearest = first["nearest"].as_array().expect("both points");
        assert_eq!(nearest.len(), 2, "{first}");
        assert_ne!(nearest[0], nearest[1], "a real gap has two different points: {first}");
    }

    #[test]
    fn a_clearance_clash_shows_its_shortest_distance_in_the_view_and_the_issue() {
        use crate::app::kinds::validator::rules::ClashKind;
        // a wall and a pipe 50 mm off its face
        let model = Arc::new(blocks(&[(1, [0.0, 0.0, 0.0], [4.0, 0.2, 3.0]), (2, [1.0, 0.25, 1.0], [1.3, 0.6, 1.3])]));
        let models = vec![("house.ifc".to_string(), 0..1)];
        let rule = ClashRule { name: "clearance".into(), a: Selector { only: vec![2], ..Selector::default() }, b: Selector { except: vec![2], ..Selector::default() }, kind: ClashKind::Clearance, clearance_mm: 100.0, ..ClashRule::default() };
        let found = run_clashes(&model, &models, &[rule], &AtomicBool::new(false));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].a, found[0].b, found[0].kind), (2, 1, Kind::Near));
        let [p, q] = found[0].nearest.expect("the nearest points");
        assert!((p[1] - 0.25).abs() < 1e-4 && (q[1] - 0.2).abs() < 1e-4, "{p:?} {q:?}");
        assert!((Vec3::from_array(p).distance(Vec3::from_array(q)) - 0.05).abs() < 1e-4 && (found[0].distance - 0.05).abs() < 1e-4);
        // picked, the 3D view draws the line between the two points in its own colour
        let (app_model, near) = (model.clone(), found[0].clone());
        let mut app = App::default();
        app.set_model(model);
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::Clashed(app.collab.run, found));
        assert_eq!(app.collab.clash, Some(0));
        let marks = app.collab_marks_impl();
        let across: Vec<_> = marks.iter().filter(|(_, color)| *color == [200, 30, 200, 255]).collect();
        assert_eq!(across.len(), 1, "one line across the gap");
        let [from, to] = across[0].0;
        assert!((Vec3::from_array(from).distance(Vec3::from_array(to)) - 0.05).abs() < 1e-4, "{from:?} {to:?}");
        // with its length written half way
        let lengths = app.collab_lengths_impl();
        assert_eq!(lengths.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>(), ["50 mm"]);
        assert!((lengths[0].0.y - 0.225).abs() < 1e-3, "{lengths:?}");
        // two clashes of a group, none of them picked: a line and a length for each, and both in its issue
        {
            let mut app = App::default();
            app.set_model(app_model.clone());
            app.collab.clashes = vec![near.clone(), ClashRow { nearest: Some([[2.0, 0.3, 1.0], [2.0, 0.2, 1.0]]), ..near.clone() }];
            app.collab.open_group = Some(near.group);
            assert_eq!(app.collab_lengths_impl().iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>(), ["50 mm", "100 mm"]);
            assert_eq!(app.collab_marks_impl().len(), 2);
            let _ = app.collab_update(Event::IssueFromGroup(near.group));
            let lines = &app.collab.issues.topics[0].viewpoints[0].lines;
            assert_eq!(lines.len(), 2, "{lines:?}");
        }
        // the issue carries it as a dimension line
        let topics = app.collab.issues.topics.len();
        let _ = app.collab_update(Event::IssueFromClash(0));
        let view = &app.collab.issues.topics[topics].viewpoints[0];
        assert_eq!(view.lines.len(), 1);
        let (a, b) = view.lines[0];
        assert!((glam::DVec3::from_array(a).distance(glam::DVec3::from_array(b)) - 0.05).abs() < 1e-4, "{a:?} {b:?}");
        // a crossing clash has none
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::Clashed(app.collab.run, vec![row("t", 1, 2, [1.15, 0.1, 1.15])]));
        assert!(app.collab_marks_impl().iter().all(|(_, color)| *color != [200, 30, 200, 255]));
    }

    #[test]
    fn a_clash_scrapes_goes_partly_in_or_goes_through() {
        let b = |lo: [f32; 3], hi: [f32; 3]| (Vec3::from_array(lo), Vec3::from_array(hi));
        let wall = b([0.0, 0.0, 0.0], [5.0, 0.2, 3.0]);
        // a pipe through the wall, one ending in it, one that only scrapes it
        assert_eq!(Reach::of(Kind::Crossing, 0.05, b([1.0, -1.0, 1.0], [1.1, 1.0, 1.1]), wall), Reach::Through);
        assert_eq!(Reach::of(Kind::Crossing, 0.05, b([1.0, -1.0, 1.0], [1.1, 0.1, 1.1]), wall), Reach::Partly);
        assert_eq!(Reach::of(Kind::Crossing, 0.004, b([1.0, -1.0, 1.0], [1.1, 0.004, 1.1]), wall), Reach::Graze);
        assert_eq!((Reach::of(Kind::Near, 0.03, wall, wall), Reach::of(Kind::Inside, 0.1, wall, wall)), (Reach::Near, Reach::Through));
        assert!(Reach::Through > Reach::Partly && Reach::Partly > Reach::Graze);
        // the keys step through the groups and decide on the one open
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        app.collab.clashes = vec![row("t", 1, 2, [0.0; 3]), row("t", 1, 3, [0.5, 0.0, 0.0]), row("t", 4, 5, [9.0, 0.0, 0.0])];
        let _ = app.collab_update(Event::GroupBy(GroupChoice(Grouping::Element, String::new())));
        let _ = app.collab_update(Event::Step(1));
        assert_eq!(app.collab.open_group, Some(0));
        let _ = app.collab_update(Event::DecidePicked(Decision::Accepted));
        assert_eq!(app.collab.clashes.iter().map(|c| c.decision).collect::<Vec<_>>(), [Decision::Accepted, Decision::Accepted, Decision::Open]);
        let _ = app.collab_update(Event::Step(1));
        assert_eq!(app.collab.open_group, Some(1));
        let _ = app.collab_update(Event::Step(-1));
        assert_eq!(app.collab.open_group, Some(0));
    }

    #[test]
    fn the_matrix_is_edited_in_the_panel() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::RuleSet(3));
        let count = |app: &App| app.collab.rules().unwrap().disciplines.len();
        let n = count(&app);
        let _ = app.collab_update(Event::AddDiscipline);
        assert_eq!(count(&app), n + 1);
        let _ = app.collab_update(Event::DisciplineName(n, "Gevel".into()));
        let _ = app.collab_update(Event::MatrixCell(n, 0));
        let first = app.collab.rules().unwrap().disciplines[0].name.clone();
        assert!(app.collab.rules().unwrap().in_matrix("Gevel", &first));
        // renamed, its pairs go with it; removed, they go
        let _ = app.collab_update(Event::DisciplineName(n, "Façade".into()));
        assert!(app.collab.rules().unwrap().in_matrix("Façade", &first));
        let _ = app.collab_update(Event::MatrixAmount("12,5".into()));
        assert_eq!(app.collab.rules().unwrap().matrix_tolerance_mm, 12.5);
        let _ = app.collab_update(Event::RemoveDiscipline(n));
        assert!(!app.collab.rules().unwrap().matrix.iter().any(|p| p.contains(&"Façade".to_string())));
    }

    #[test]
    fn the_columns_of_the_matrix_keep_the_order_and_the_width_they_are_given() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::RuleSet(3));
        let names = |app: &App| {
            let rules = app.collab.rules().unwrap();
            rules.matrix_layout().iter().map(|(k, _)| rules.disciplines[*k].name.clone()).collect::<Vec<_>>()
        };
        let before = names(&app);
        let n = before.len();
        assert!(n >= 2, "{before:?}");
        // the last column picked and moved to the front; moving past the end does nothing
        let _ = app.collab_update(Event::MatrixColumnPick(Some(n - 1)));
        assert_eq!(app.collab.matrix_column, Some(n - 1));
        assert_eq!(app.collab.matrix_column_width, "32");
        let _ = app.collab_update(Event::MatrixColumnMove(1));
        assert_eq!(names(&app), before);
        for _ in 0..n {
            let _ = app.collab_update(Event::MatrixColumnMove(-1));
        }
        let moved = names(&app);
        assert_eq!((moved[0].clone(), moved[1..].to_vec()), (before[n - 1].clone(), before[..n - 1].to_vec()));
        // its width, typed with a comma, and too wide a one is held at the most
        let _ = app.collab_update(Event::MatrixColumnWidth("48,5".into()));
        assert_eq!(app.collab.rules().unwrap().matrix_layout()[0].1, 48.5);
        let _ = app.collab_update(Event::MatrixColumnWidth("900".into()));
        assert_eq!(app.collab.rules().unwrap().matrix_layout()[0].1, 120.0);
        // dragged by its head two places on and back, by its edge to a width; the field follows
        let _ = app.collab_update(Event::MatrixColumnDrop(n - 1, 1));
        assert_eq!(names(&app)[1], before[n - 1]);
        let _ = app.collab_update(Event::MatrixColumnDrop(n - 1, -5));
        assert_eq!(names(&app), moved);
        let _ = app.collab_update(Event::MatrixColumnSize(n - 1, 71.6));
        assert_eq!((app.collab.rules().unwrap().matrix_layout()[0].1, app.collab.matrix_column_width.as_str()), (72.0, "72"));
    }

    #[test]
    fn a_pair_of_disciplines_is_ticked_and_follows_a_rename() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::RuleSet(3));
        let names = |app: &App| app.collab.rules().unwrap().disciplines.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
        let before = names(&app);
        let n = before.len();
        assert!(n >= 2, "{before:?}");
        // the pairs ticked stay with their disciplines
        let ticked = app.collab.rules().unwrap().in_matrix(&before[n - 1], &before[0]);
        let _ = app.collab_update(Event::MatrixCell(n - 1, 0));
        assert_eq!(app.collab.rules().unwrap().in_matrix(&before[n - 1], &before[0]), !ticked);
        let _ = app.collab_update(Event::MatrixCell(n - 1, 0));
        let ticked = app.collab.rules().unwrap().in_matrix(&before[n - 1], &before[0]);
        // a rename takes its pairs with it; removing the discipline takes it away
        let _ = app.collab_update(Event::DisciplineName(n - 1, "Gevel".into()));
        assert_eq!(names(&app)[n - 1], "Gevel");
        assert_eq!(app.collab.rules().unwrap().in_matrix("Gevel", &before[0]), ticked);
        let _ = app.collab_update(Event::RemoveDiscipline(n - 1));
        assert_eq!(names(&app), before[..n - 1].to_vec());
        // one's own: a new discipline is called after the elements it gets, until it is named
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::ShowClashAdvanced(true));
        let _ = app.collab_update(Event::AddDiscipline);
        let pipes = app.collab.sides.iter().find(|s| s.label == "Class: IfcPipeSegment").unwrap().clone();
        let _ = app.collab_update(Event::DisciplineSide(0, pipes.clone()));
        assert_eq!(names(&app), ["IfcPipeSegment"]);
        let _ = app.collab_update(Event::DisciplineName(0, "Pipes".into()));
        let _ = app.collab_update(Event::DisciplineSide(0, pipes));
        assert_eq!(names(&app), ["Pipes"]);
        // the pop-up shows them in the interface language, once unfolded
        let look = openaec_ui::design::Look::new(Default::default(), openaec_ui::design::WorkspaceSetting::Theme, openaec_ui::design::StatusbarSetting::Theme);
        let drawn = |app: &App, l: Language, wording: &str| crate::app::test_ui_of(iced::Size::new(400.0, 1600.0), app.clash_advanced(look, l, "")).find(wording).is_ok();
        assert!(!drawn(&app, Language::English, "Add discipline"), "folded");
        let _ = app.collab_update(Event::ClashMatrixOpen(true));
        assert!(drawn(&app, Language::English, "Add discipline") && !drawn(&app, Language::English, "What to compare"), "one alone");
        // the next is one of the usual ones, and there is something to compare
        let _ = app.collab_update(Event::AddDiscipline);
        assert_eq!(names(&app).len(), 2);
        assert!(drawn(&app, Language::English, "What to compare") && drawn(&app, Language::English, "Allowed overlap"));
        assert!(drawn(&app, Language::Dutch, "Wat vergelijken") && drawn(&app, Language::Dutch, "Discipline toevoegen"));
    }

    #[test]
    fn the_list_of_models_to_tick_scrolls_and_its_edge_is_dragged_and_let_back() {
        let look = openaec_ui::design::Look::new(Default::default(), openaec_ui::design::WorkspaceSetting::Theme, openaec_ui::design::StatusbarSetting::Theme);
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let entry = |name: &str| {
            let mut model = two_blocks();
            model.path = std::path::PathBuf::from(name);
            crate::app::ModelEntry::new(Arc::new(model), 0)
        };
        app.models = (1..=9).map(|k| entry(&format!("model-{k}.ifc"))).collect();
        // where the buttons under the list come in the panel
        let under = |app: &App| {
            let mut ui = crate::app::test_ui_of(iced::Size::new(400.0, 1400.0), app.collab_body(look, Language::English));
            ui.find("Load IDS").expect("the buttons are in view").bounds().y
        };
        let usual = under(&app);
        // nine models take the room of a few: the list scrolls
        let _ = app.collab_update(Event::ModelsHeight(Some(300.0)));
        assert!((under(&app) - usual - (300.0 - 140.0)).abs() < 2.0, "{} {usual}", under(&app));
        let _ = app.collab_update(Event::ModelsHeight(Some(-40.0)));
        assert_eq!(app.collab.models_height, Some(suite_validator::panel::grip::LEAST_HEIGHT));
        assert!(under(&app) < usual);
        let _ = app.collab_update(Event::ModelsHeight(None));
        assert!((under(&app) - usual).abs() < 0.5, "back as it was");
        // with a few models the list is as high as they need
        app.models.truncate(2);
        assert!(under(&app) < usual);
    }

    #[test]
    fn a_group_of_clashes_is_given_to_someone_and_remarked_on_as_one_and_its_issue_carries_both() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        // two clashes that share element 1, and one apart
        app.collab.clashes = vec![row("t", 1, 2, [0.0; 3]), row("t", 1, 3, [0.5, 0.0, 0.0]), row("t", 4, 5, [9.0, 0.0, 0.0])];
        let _ = app.collab_update(Event::GroupBy(GroupChoice(Grouping::Element, String::new())));
        let g = app.collab.clashes[0].group;
        assert_eq!(app.collab.clashes[1].group, g);
        assert_ne!(app.collab.clashes[2].group, g);
        // the remark and the person go to every clash of the group, not to the other
        let _ = app.collab_update(Event::GroupNote(g, "Move the duct 50 mm up".into()));
        let _ = app.collab_update(Event::GroupFor(g, Choice(0, "Anna".into())));
        let said = |app: &App| app.collab.clashes.iter().map(|c| (c.assigned.clone(), c.note.clone())).collect::<Vec<_>>();
        assert_eq!(said(&app), [("Anna".into(), "Move the duct 50 mm up".into()), ("Anna".into(), "Move the duct 50 mm up".into()), (String::new(), String::new())]);
        // one clash given to another: the group is no longer all for Anna, and picking her again gives it to her whole
        let _ = app.collab_update(Event::ClashFor(1, Choice(1, "Bram".into())));
        let _ = app.collab_update(Event::GroupFor(g, Choice(0, "Anna".into())));
        assert_eq!(app.collab.clashes[1].assigned, "Anna");
        // the issue of the group is for her and has the remark as a comment, once
        let topics = app.collab.issues.topics.len();
        let _ = app.collab_update(Event::IssueFromGroup(g));
        let topic = &app.collab.issues.topics[topics];
        assert_eq!(topic.assigned_to, "Anna");
        assert_eq!(topic.comments.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Move the duct 50 mm up"]);
        // the open group shows the two fields
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::PickGroup(g));
        assert_eq!(app.collab.open_group, Some(g));
        let look = openaec_ui::design::Look::new(Default::default(), openaec_ui::design::WorkspaceSetting::Theme, openaec_ui::design::StatusbarSetting::Theme);
        for (l, wording) in [(Language::English, "Group for"), (Language::Dutch, "Groep voor")] {
            assert!(crate::app::test_ui_of(iced::Size::new(400.0, 1600.0), app.collab_body(look, l)).find(wording).is_ok(), "{wording}");
        }
    }

    #[test]
    fn the_selection_clashes_against_the_rest_and_a_side_is_chosen_from_the_model() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        // the sides: everything, the two groups, the layer and the two classes
        let labels: Vec<String> = app.collab.sides.iter().map(|s| s.to_string()).collect();
        assert_eq!(labels, ["Everything", "Structure", "Services", "Architecture", "Layer: Walls", "Class: IfcPipeSegment", "Class: IfcWall"]);
        let pipes = app.collab.sides.iter().find(|s| s.to_string() == "Class: IfcPipeSegment").unwrap().clone();
        let _ = app.collab_update(Event::ClashSide(0, true, pipes));
        let rule = app.collab.rules().unwrap().clashes[0].clone();
        assert_eq!((rule.name.as_str(), rule.a.classes.clone(), rule.within()), ("IfcPipeSegment × everything", vec!["IfcPipeSegment".to_string()], false));
        // the pipe selected: it clashes with the wall, not with itself
        let model = app.model.clone().unwrap();
        let models = vec![("house.ifc".to_string(), 0..1)];
        let only = ClashRule { name: "selection".into(), a: Selector { only: vec![2], ..Selector::default() }, b: Selector { except: vec![2], ..Selector::default() }, ..ClashRule::default() };
        let found = run_clashes(&model, &models, &[only], &AtomicBool::new(false));
        assert_eq!(found.iter().map(|c| (c.a, c.b)).collect::<Vec<_>>(), [(2, 1)]);
        // nothing selected: the panel says so and runs nothing
        let _ = app.collab_update(Event::ClashSelection);
        assert!(!app.collab.running && app.collab.notice.is_some());
    }

    #[test]
    fn an_above_test_is_set_in_the_editor_and_finds_the_pipe_over_the_wall_in_the_run_and_the_tools() {
        let mut app = App::default();
        // a wall 3 m high, and a pipe 0.2 m over its top
        app.set_model(Arc::new(blocks(&[(1u64, [0.0f32, 0.0, 0.0], [4.0f32, 0.2, 3.0]), (2, [1.0, 0.0, 3.2], [1.3, 0.2, 3.4])])));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::ClashKindOf(0, crate::collab::rules::ClashKind::Above));
        let _ = app.collab_update(Event::ClashAmount(0, "300".into()));
        let rule = app.collab.rules().unwrap().clashes[0].clone();
        assert_eq!((rule.kind, rule.clearance_mm), (crate::collab::rules::ClashKind::Above, 300.0));
        // the run and the tools say the same: the pipe lies 200 mm above the wall
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        assert_eq!(run["clashes"], 1, "{run}");
        let list = app.collab_command("collab_clashes", &serde_json::json!({ "action": "list" })).unwrap();
        let first = &list["clashes"][0];
        assert_eq!((first["kind"].as_str(), first["a"].as_u64(), first["b"].as_u64(), first["distance_mm"].as_f64()), (Some("Above"), Some(2), Some(1), Some(200.0)), "{first}");
        let tests = app.collab_command("collab_rules", &serde_json::json!({ "action": "list" })).unwrap();
        let test = &tests["rule_sets"][app.collab.rule_set]["clash_tests"][0];
        assert_eq!((test["kind"].as_str(), test["clearance_mm"].as_f64()), (Some("Above"), Some(300.0)), "{test}");
        // 150 mm is not far enough
        let _ = app.collab_update(Event::ClashAmount(0, "150".into()));
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        assert_eq!(run["clashes"], 0, "{run}");
    }

    #[test]
    fn a_test_for_room_to_work_finds_what_stands_before_a_device() {
        use crate::collab::rules::ClashKind;
        let mut app = App::default();
        // a cabinet against a wall, and a pipe 0.5 m before it
        app.set_model(Arc::new(blocks(&[(1u64, [0.0f32, 0.0, 0.0], [1.0f32, 0.4, 2.0]), (2, [-2.0, 0.4, 0.0], [3.0, 0.6, 3.0]), (3, [0.5, -0.6, 0.0], [0.6, -0.5, 3.0])])));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::ClashKindOf(0, ClashKind::Free));
        let rules = app.collab.rules_mut().unwrap();
        rules.clashes.truncate(1);
        assert_eq!(rules.clashes[0].clearance_mm, 800.0, "a depth to work in");
        rules.clashes[0].a = Selector { only: vec![1], ..Selector::default() };
        rules.clashes[0].b = Selector::default();
        let run = |app: &mut App| {
            app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
            let mut found: Vec<_> = app.collab.clashes.iter().map(|c| (c.b, c.kind, (c.distance * 1000.0).round() as i32)).collect();
            found.sort_by_key(|c| c.0);
            found
        };
        // no side is free: the front, with the pipe, has the most room
        assert_eq!(run(&mut app), [(3, Kind::Blocked, 500)]);
        let nearest = app.collab.clashes[0].nearest.expect("a line for the length");
        assert!((nearest[0][1] - 0.0).abs() < 1e-4 && (nearest[1][1] + 0.5).abs() < 1e-4, "{nearest:?}");
        let _ = app.collab_update(Event::ClashBothSides(0, true));
        assert_eq!(run(&mut app), [(2, Kind::Blocked, 0), (3, Kind::Blocked, 500)]);
        // with less asked the front is free, and one side is enough
        let _ = app.collab_update(Event::ClashBothSides(0, false));
        let _ = app.collab_update(Event::ClashAmount(0, "400".into()));
        assert!(run(&mut app).is_empty());
        // the test stands in its editor, opened, with its own option
        let _ = app.collab_update(Event::EditClashSet(app.collab.rule_set));
        let _ = app.collab_update(Event::ClashRuleOpen(Some(0)));
        let look = openaec_ui::design::Look::new(Default::default(), openaec_ui::design::WorkspaceSetting::Theme, openaec_ui::design::StatusbarSetting::Theme);
        let mut ui = crate::app::test_ui_of(iced::Size::new(900.0, 6000.0), app.clash_advanced(look, Language::English, ""));
        assert!(ui.find("Free before and behind (else one of the two)").is_ok());
    }

    #[test]
    fn a_run_keeps_as_many_clashes_as_asked_and_a_test_that_asks_the_same_is_not_run_again() {
        let mut app = App::default();
        // a floor with four pipes through it
        let pipes = (0..4u64).map(|k| (10 + k, [k as f32, 0.4, -0.5], [k as f32 + 0.1, 0.5, 0.8]));
        app.set_model(Arc::new(blocks(&std::iter::once((1u64, [-1.0f32, 0.0, 0.0], [5.0f32, 1.0, 0.3])).chain(pipes).collect::<Vec<_>>())));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let run = |app: &mut App| app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        let all = run(&mut app);
        assert_eq!((all["clashes"].as_u64(), all["capped"].as_bool(), all["limit"].as_u64()), (Some(4), Some(false), Some(5000)), "{all}");
        let first: Vec<_> = app.collab.clashes.iter().map(|c| (c.a, c.b, c.kind, c.at)).collect();
        // again, with what was kept, and with another weight and name: the same clashes, told by the new words
        app.collab.rules_mut().unwrap().clashes[0].severity = crate::collab::rules::Severity::Low;
        run(&mut app);
        assert_eq!(app.collab.clashes.iter().map(|c| (c.a, c.b, c.kind, c.at)).collect::<Vec<_>>(), first);
        assert!(app.collab.clashes.iter().all(|c| c.severity == crate::collab::rules::Severity::Low));
        // a test that asks something else is run: 1.3 m is further than any of them crosses
        let _ = app.collab_update(Event::ClashAmount(0, "2000".into()));
        assert_eq!(run(&mut app)["clashes"], 0);
        let _ = app.collab_update(Event::ClashAmount(0, "2".into()));
        // the limit is of the rule set and goes with its file; what is no number of clashes leaves it
        let _ = app.collab_update(Event::ClashLimit("2".into()));
        let few = run(&mut app);
        assert_eq!((few["clashes"].as_u64(), few["capped"].as_bool()), (Some(2), Some(true)), "{few}");
        for typed in ["0", "", "many", "200001"] {
            let _ = app.collab_update(Event::ClashLimit(typed.into()));
            app.collab.refresh();
            assert_eq!((app.collab.most_clashes(), app.collab.clash_limit.1.as_str()), (2, typed));
        }
        let kept: crate::collab::rules::RuleSet = serde_json::from_str(&serde_json::to_string(app.collab.rules().unwrap()).unwrap()).unwrap();
        assert_eq!(kept.clash_limit, 2);
        assert_eq!(serde_json::from_str::<crate::collab::rules::RuleSet>("{}").unwrap().clash_limit, 5000);
        // another model: the solids of the one before are let go
        assert!(has_solids(&app.collab.clash_kept));
        app.set_model(Arc::new(two_blocks()));
        assert!(!has_solids(&app.collab.clash_kept));
    }

    #[test]
    fn a_run_after_a_change_finds_what_a_first_run_on_the_changed_model_finds() {
        use crate::app::kinds::validator::state::KeptRun;
        type Boxes = Vec<(u64, [f32; 3], [f32; 3])>;
        let pipe = |id: u64, x: f32, y: f32| (id, [x, y, -0.5], [x + 0.1, y + 0.1, 0.8]);
        let floor = |id: u64, x: f32| (id, [x, 0.0, 0.0], [x + 3.0, 1.0, 0.3]);
        let first: Boxes = vec![floor(1, 0.0), floor(2, 3.0), pipe(3, 0.5, 0.4), pipe(4, 1.5, 0.4), pipe(5, 1.55, 0.45), pipe(6, 4.0, 0.4), pipe(7, 1.5, 0.4)];
        // a pipe moved, one added, one gone, the order and the numbers changed, and back again
        let moved: Boxes = first.iter().copied().map(|b| if b.0 == 4 { pipe(4, 3.5, 0.4) } else { b }).collect();
        let added: Boxes = moved.iter().copied().chain([pipe(8, 0.55, 0.42)]).filter(|b| b.0 != 6).collect();
        let turned: Boxes = added.iter().rev().enumerate().map(|(k, b)| (k as u64 + 20, b.1, b.2)).collect();
        let near = ClashRule { name: "near".into(), kind: crate::collab::rules::ClashKind::Clearance, clearance_mm: 500.0, ..ClashRule::default() };
        let above = ClashRule { name: "above".into(), kind: crate::collab::rules::ClashKind::Above, clearance_mm: 900.0, ..ClashRule::default() };
        for rules in [vec![ClashRule { name: "all".into(), ..ClashRule::default() }], vec![near.clone()], vec![above], vec![near, ClashRule { name: "pipes".into(), b: Selector::classes(&["IfcPipeSegment"]), ..ClashRule::default() }]] {
            let kept = KeptRun::default();
            for boxes in [&first, &moved, &added, &turned, &first] {
                let model = blocks(boxes);
                let models = vec![("house.ifc".to_string(), 0..1)];
                let told = |rows: Vec<ClashRow>| -> Vec<_> { rows.into_iter().map(|c| (c.rule, c.a, c.b, c.kind, c.at, c.distance, c.nearest)).collect() };
                let fresh = told(run_clashes(&model, &models, &rules, &AtomicBool::new(false)));
                let again = told(run_clashes_kept(&model, &models, &rules, &AtomicBool::new(false), 5000, &kept));
                assert_eq!(again, fresh, "{}", rules[0].name);
            }
        }
    }

    #[test]
    fn a_measure_test_is_set_in_the_editor_and_finds_the_elements_outside_its_bounds_in_the_run_and_the_tools() {
        use crate::collab::rules::{ClashKind, Measure};
        let mut app = App::default();
        // a wall of 4 × 0.2 × 3 m (2.4 m³), and a pipe of 0.3 × 0.2 × 0.2 m (0.012 m³)
        app.set_model(Arc::new(blocks(&[(1u64, [0.0f32, 0.0, 0.0], [4.0f32, 0.2, 3.0]), (2, [1.0, 0.0, 3.2], [1.3, 0.2, 3.4])])));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::ClashKindOf(0, ClashKind::Measure));
        let _ = app.collab_update(Event::ClashMeasure(0, Measure::Volume));
        let _ = app.collab_update(Event::ClashBound(0, false, "0,05".into()));
        let rule = app.collab.rules().unwrap().clashes[0].clone();
        assert_eq!((rule.kind, rule.measure, rule.bound_min, rule.bound_max), (ClashKind::Measure, Measure::Volume, 0.05, 0.0));
        // what is typed stays as typed
        app.collab.refresh();
        assert_eq!(app.collab.bounds[0], ["0,05".to_string(), String::new()]);
        // under 0.05 m³: the pipe, once, as the element on both sides
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        assert_eq!(run["clashes"], 1, "{run}");
        let list = app.collab_command("collab_clashes", &serde_json::json!({ "action": "list" })).unwrap();
        let first = &list["clashes"][0];
        assert_eq!((first["a"].as_u64(), first["b"].as_u64(), first["kind"].as_str(), first["value"].as_str()), (Some(2), Some(2), Some("Measured(Volume)"), Some("volume 0.012 m³")), "{first}");
        // no more than 2 m³: the wall; the height of 1 m at the most: the wall again, by its 3 m
        let _ = app.collab_update(Event::ClashBound(0, false, String::new()));
        let _ = app.collab_update(Event::ClashBound(0, true, "2".into()));
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        assert_eq!(run["clashes"], 1);
        let _ = app.collab_update(Event::ClashMeasure(0, Measure::Height));
        let _ = app.collab_update(Event::ClashBound(0, true, "3,5".into()));
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        assert_eq!(run["clashes"], 0, "nothing over 3.5 m: {run}");
        let _ = app.collab_update(Event::ClashBound(0, true, "1".into()));
        let _ = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        let list = app.collab_command("collab_clashes", &serde_json::json!({ "action": "list" })).unwrap();
        // the wall (3 m) and the pipe's 0.2 m is within; so only the wall
        assert_eq!(list["clashes"].as_array().unwrap().iter().map(|c| c["a"].as_u64()).collect::<Vec<_>>(), [Some(1)], "{list}");
        assert_eq!(list["clashes"][0]["value"].as_str(), Some("height 3.00 m"));
        let tests = app.collab_command("collab_rules", &serde_json::json!({ "action": "list" })).unwrap();
        let test = &tests["rule_sets"][app.collab.rule_set]["clash_tests"][0];
        assert_eq!((test["kind"].as_str(), test["measure"].as_str(), test["bound_max"].as_f64()), (Some("Measure"), Some("height"), Some(1.0)), "{test}");
    }

    #[test]
    fn an_orientation_test_finds_the_panes_that_look_another_way() {
        use crate::collab::rules::{ClashKind, Measure};
        let mut app = App::default();
        // a floor of 10 × 10 m with a pane in its south side and one in its north side
        app.set_model(Arc::new(blocks(&[(1u64, [0.0f32, 0.0, 0.0], [10.0f32, 10.0, 0.2]), (2, [4.0, 0.0, 1.0], [5.0, 0.1, 2.0]), (3, [4.0, 9.9, 1.0], [5.0, 10.0, 2.0])])));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::ClashKindOf(0, ClashKind::Measure));
        let _ = app.collab_update(Event::ClashMeasure(0, Measure::Orientation));
        let _ = app.collab_update(Event::ClashBound(0, false, "90".into()));
        let _ = app.collab_update(Event::ClashBound(0, true, "270".into()));
        let _ = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        // from east to west by the south is asked: the one in the north side is not, the floor has no bearing
        assert_eq!(app.collab.clashes.iter().map(|c| c.a).collect::<Vec<_>>(), [3]);
        let list = app.collab_command("collab_clashes", &serde_json::json!({ "action": "list" })).unwrap();
        assert_eq!(list["clashes"][0]["value"], "orientation 0°", "{list}");
        // the rule reads back from its file
        let kept: crate::collab::rules::ClashRule = serde_json::from_str(&serde_json::to_string(&app.collab.rules().unwrap().clashes[0]).unwrap()).unwrap();
        assert_eq!(kept.measure, Measure::Orientation);
    }

    #[test]
    fn a_must_rule_asks_each_room_for_so_many_detectors_in_the_editor_the_run_and_the_tools() {
        use crate::collab::rules::{ClashKind, Measure};
        let mut app = App::default();
        // a room of 4 × 4 × 3 m (element 1, a wall as far as the file says), two pipes inside it and one outside
        app.set_model(Arc::new(blocks(&[(1u64, [0.0f32, 0.0, 0.0], [4.0f32, 4.0, 3.0]), (2, [1.0, 1.0, 1.0], [1.2, 1.2, 1.2]), (3, [2.0, 2.0, 1.0], [2.2, 2.2, 1.2]), (4, [9.0, 9.0, 1.0], [9.2, 9.2, 1.2])])));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::ClashKindOf(0, ClashKind::Must));
        {
            let rule = &mut app.collab.rules_mut().unwrap().clashes[0];
            rule.a = Selector::classes(&["IfcWall"]);
            rule.b = Selector::classes(&["IfcPipe*"]);
            // switching to a must-rule counts and asks for one at least
            assert_eq!((rule.measure, rule.bound_min, rule.bound_max), (Measure::Count, 1.0, 0.0));
        }
        let run = |app: &mut App| app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap()["clashes"].as_u64().unwrap();
        assert_eq!(run(&mut app), 0, "two inside, one asked");
        // three at least: the room holds 2
        let _ = app.collab_update(Event::ClashBound(0, false, "3".into()));
        assert_eq!(run(&mut app), 1);
        let list = app.collab_command("collab_clashes", &serde_json::json!({ "action": "list" })).unwrap();
        let first = &list["clashes"][0];
        assert_eq!((first["a"].as_u64(), first["b"].as_u64(), first["kind"].as_str(), first["value"].as_str()), (Some(1), Some(1), Some("Counted(Count)"), Some("count 2")), "{first}");
        // between 1 and 2: right; at most 1: too many
        let _ = app.collab_update(Event::ClashBound(0, false, "1".into()));
        let _ = app.collab_update(Event::ClashBound(0, true, "2".into()));
        assert_eq!(run(&mut app), 0);
        let _ = app.collab_update(Event::ClashBound(0, true, "1".into()));
        assert_eq!(run(&mut app), 1);
        // the sum of what is inside: 2 pipes of 0.2 × 0.2 × 0.2 m = 0.016 m³ (of at least 0.02)
        let _ = app.collab_update(Event::ClashMeasure(0, Measure::Volume));
        let _ = app.collab_update(Event::ClashBound(0, true, String::new()));
        let _ = app.collab_update(Event::ClashBound(0, false, "0,02".into()));
        assert_eq!(run(&mut app), 1);
        let list = app.collab_command("collab_clashes", &serde_json::json!({ "action": "list" })).unwrap();
        assert_eq!(list["clashes"][0]["value"].as_str(), Some("volume 0.016 m³"), "{list}");
        let tests = app.collab_command("collab_rules", &serde_json::json!({ "action": "list" })).unwrap();
        let test = &tests["rule_sets"][app.collab.rule_set]["clash_tests"][0];
        assert_eq!((test["kind"].as_str(), test["measure"].as_str()), (Some("Must"), Some("volume")), "{test}");
        assert!((test["bound_min"].as_f64().unwrap() - 0.02).abs() < 1e-6, "{test}");
    }

    #[test]
    fn a_test_takes_as_its_side_what_an_earlier_test_found() {
        // a wall (1) with a pipe through it (2); a pipe over to the side of that one, nearer the wall than the other (5); two pipes far off, close to each other (3, 4)
        let model = blocks(&[
            (1u64, [0.0f32, 0.0, 0.0], [4.0f32, 0.2, 3.0]),
            (2, [1.0, -1.0, 1.0], [1.3, 1.0, 1.3]),
            (3, [10.0, 0.0, 0.0], [10.3, 1.0, 0.3]),
            (4, [10.5, 0.0, 0.0], [10.8, 1.0, 0.3]),
            (5, [1.1, -1.0, 2.0], [1.4, -0.5, 2.3]),
        ]);
        let models = vec![("house.ifc".to_string(), 0..1)];
        let crossings = ClashRule { name: "crossings".into(), ..ClashRule::default() };
        let near = |chained: bool| ClashRule {
            name: "near".into(),
            kind: crate::collab::rules::ClashKind::Clearance,
            clearance_mm: 800.0,
            a: Selector { found_by: if chained { "Crossings".into() } else { String::new() }, ..Selector::default() },
            ..ClashRule::default()
        };
        let found = |rules: &[ClashRule]| {
            let mut rows: Vec<(String, u64, u64)> = run_clashes(&model, &models, rules, &AtomicBool::new(false)).iter().map(|c| (c.rule.clone(), c.a.min(c.b), c.a.max(c.b))).collect();
            rows.sort();
            rows
        };
        let pair = |rule: &str, a, b| (rule.to_string(), a, b);
        // without the chain the second test looks at every element, the two far pipes too
        let free = found(&[crossings.clone(), near(false)]);
        assert!(free.contains(&pair("near", 3, 4)), "{free:?}");
        // chained: only the pairs with an element of the first test's clashes (the wall and the pipe through it)
        let chained = found(&[crossings.clone(), near(true)]);
        assert_eq!(chained, [pair("crossings", 1, 2), pair("near", 1, 5), pair("near", 2, 5)]);
        // a test that comes before the one it names has nothing to take; so has a name that is none
        assert!(found(&[near(true), crossings]).iter().all(|(rule, ..)| rule != "near"));
    }

    #[test]
    fn a_side_is_taken_from_an_earlier_test_in_the_editor_and_the_run_and_the_tools_say_so() {
        use crate::collab::rules::ClashKind;
        let mut app = App::default();
        app.set_model(Arc::new(blocks(&[(1u64, [0.0f32, 0.0, 0.0], [4.0f32, 0.2, 3.0]), (2, [1.0, -1.0, 1.0], [1.3, 1.0, 1.3]), (3, [10.0, 0.0, 0.0], [10.3, 1.0, 0.3]), (4, [10.5, 0.0, 0.0], [10.8, 1.0, 0.3])])));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let _ = app.collab_update(Event::AddClashRule);
        let rules = app.collab.rules_mut().unwrap();
        assert_eq!(rules.clashes.len(), 2);
        rules.clashes[0].name = "crossings".into();
        rules.clashes[1].kind = ClashKind::Clearance;
        rules.clashes[1].clearance_mm = 500.0;
        // the second test looks only at what the first found
        let _ = app.collab_update(Event::ClashFoundBy(1, true, "crossings".into()));
        let second = app.collab.rules().unwrap().clashes[1].clone();
        assert_eq!(second.a.found_by, "crossings");
        assert!(second.name.contains("↳ crossings"), "{}", second.name);
        // keeping the side when another is picked
        let side = app.collab.sides[0].clone();
        let _ = app.collab_update(Event::ClashSide(1, true, side));
        assert_eq!(app.collab.rules().unwrap().clashes[1].a.found_by, "crossings");
        // the pipes 3 and 4 are near each other, but not what the first test found
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        assert_eq!(run["clashes"], 1, "{run}");
        let tests = app.collab_command("collab_rules", &serde_json::json!({ "action": "list" })).unwrap();
        assert_eq!(tests["rule_sets"][app.collab.rule_set]["clash_tests"][1]["a"]["found_by"], "crossings");
        // set free, it finds them too
        let _ = app.collab_update(Event::ClashFoundBy(1, true, String::new()));
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        assert_eq!(run["clashes"], 2, "{run}");
    }

    #[test]
    fn exceptions_leave_elements_out_of_a_test_with_and_or_and_not_in_the_editor_the_run_and_the_tools() {
        let mut app = App::default();
        // a wall (E1) with a pipe through it (E2)
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let run = |app: &mut App, except: &str| {
            let _ = app.collab_update(Event::ClashExcept(0, except.into()));
            app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap()["clashes"].as_u64().unwrap()
        };
        assert_eq!(run(&mut app, ""), 1);
        // the pipes are left out
        assert_eq!(run(&mut app, "class:IfcPipe*"), 0);
        // the pipes except one called E2: that one stays in
        assert_eq!(run(&mut app, "class:IfcPipe* & !name:E2"), 1);
        // or: the walls, or what is called E2
        assert_eq!(run(&mut app, "class:IfcSlab; name:E2"), 0);
        assert_eq!(run(&mut app, "class:IfcSlab; name:E3"), 1);
        // by a property
        assert_eq!(run(&mut app, "property:GlobalId=guid-2"), 0);
        // what cannot be read leaves nothing out
        assert_eq!(run(&mut app, "colour:red"), 1);
        let _ = app.collab_update(Event::ClashExcept(0, "class:IfcPipe*".into()));
        let tests = app.collab_command("collab_rules", &serde_json::json!({ "action": "list" })).unwrap();
        assert_eq!(tests["rule_sets"][app.collab.rule_set]["clash_tests"][0]["except"], "class:IfcPipe*");
    }

    #[test]
    fn clashes_are_grouped_by_a_property_from_the_panel_and_the_tools() {
        use crate::collab::rules::Selector;
        let mut app = App::default();
        // a wall (E1) and two pipes (E2, E3) through it
        app.set_model(Arc::new(blocks(&[(1u64, [0.0f32, 0.0, 0.0], [6.0f32, 0.2, 3.0]), (2, [1.0, -1.0, 1.0], [1.3, 1.0, 1.3]), (3, [3.0, -1.0, 1.0], [3.3, 1.0, 1.3])])));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        {
            let rule = &mut app.collab.rules_mut().unwrap().clashes[0];
            rule.a = Selector::classes(&["IfcPipe*"]);
            rule.b = Selector::classes(&["IfcWall*"]);
        }
        let run = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        // by element, the wall they share: one group
        assert_eq!((run["clashes"].as_u64(), run["groups"].as_u64()), (Some(2), Some(1)), "{run}");
        // by the Name of the first element: two
        let grouped = app.collab_command("collab_clashes", &serde_json::json!({ "action": "group", "by": "property", "property": "Name" })).unwrap();
        assert_eq!((grouped["clashes"].as_u64(), grouped["groups"].as_u64()), (Some(2), Some(2)), "{grouped}");
        assert_eq!(app.collab.grouping, crate::app::kinds::validator::state::Grouping::Property);
        let list = app.collab_command("collab_clashes", &serde_json::json!({ "action": "list" })).unwrap();
        let values: Vec<_> = list["clashes"].as_array().unwrap().iter().map(|c| (c["a"].as_u64().unwrap(), c["group"].as_u64().unwrap(), c["group_value"].as_str().unwrap().to_string())).collect();
        assert_eq!(values, [(2, 0, "E2".to_string()), (3, 1, "E3".to_string())], "{list}");
        // by something both share: one group again, typed in the panel
        let _ = app.collab_update(Event::GroupProperty("IfcType".into()));
        assert_eq!(app.collab.clashes.iter().map(|c| c.group).collect::<Vec<_>>(), [0, 0]);
        // the panel offers the way to group
        assert!(app.collab.groupings.iter().any(|g| g.0 == crate::app::kinds::validator::state::Grouping::Property));
    }

    #[test]
    fn the_colours_of_the_view_go_with_an_issue_and_come_back() {
        use bim_bcf::issues::Viewpoint;
        use suite_validator::inform::{Event as I, CLASS};
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Colours));
        let key = |app: &App, key: &str| app.collab.inform.keys.iter().find(|k| k.key == key).cloned().unwrap();
        let class = key(&app, CLASS);
        let _ = app.collab_update(Event::Inform(I::ColourBy(class)));
        let shown = app.collab.inform.painted.clone();
        assert_eq!(shown.len(), 2);
        let view = app.collab_viewpoint_now();
        assert_eq!(view.coloring.len(), 2);
        assert!(view.coloring.iter().all(|(color, ids)| color.len() == 8 && color.starts_with("FF") && ids.len() == 1), "{:?}", view.coloring);
        // the colours off, and the issue shown: they come back, with a legend to pick from
        let mut topic = Topic::new("Kleur", "an");
        topic.viewpoints.push(view.clone());
        let mut one = Topic::new("Een", "an");
        one.viewpoints.push(Viewpoint { coloring: vec![("#00FF00".into(), view.coloring[0].1.clone()), ("groen".into(), view.coloring[1].1.clone())], ..Viewpoint::new() });
        let plain = Topic::new("Zonder", "an");
        app.collab.issues.topics.extend([topic.clone(), one.clone(), plain.clone()]);
        let none = key(&app, "");
        let _ = app.collab_update(Event::Inform(I::ColourBy(none.clone())));
        assert!(app.collab.inform.painted.is_empty());
        let _ = app.collab_update(Event::Topic(Some(topic.guid.clone())));
        assert!(app.collab.inform.of_viewpoint && *app.collab.inform.painted == *shown && app.collab.inform.legend.len() == 2);
        // one element coloured (what is no colour is passed over): the other looks as it does
        let _ = app.collab_update(Event::Topic(Some(one.guid.clone())));
        assert_eq!(app.collab.inform.painted.values().copied().collect::<Vec<_>>(), [[0, 255, 0]]);
        let (&green, _) = app.collab.inform.painted.iter().next().unwrap();
        let other = if green == 1 { 2 } else { 1 };
        let looks = app.painted_looks_impl(3, |u| Some(crate::explode::UnitOwner::Element(if u == 1 { green } else { other }))).unwrap();
        assert!(looks[1][0] > 0.0 && looks[2] == [0.0; 4], "{looks:?}");
        // off by hand, with the switch of the colours, or with an issue that has none
        let _ = app.collab_update(Event::Inform(I::ColourBy(none)));
        assert!(!app.collab.inform.of_viewpoint && app.collab.inform.painted.is_empty());
        let _ = app.collab_update(Event::Topic(Some(topic.guid)));
        let _ = app.collab_update(Event::Topic(Some(plain.guid)));
        assert!(!app.collab.inform.of_viewpoint && app.collab.inform.painted.is_empty());
    }

    #[test]
    fn what_is_measured_and_remarked_goes_with_an_issue_and_comes_back() {
        use crate::measure::{geometry::Distance, Measurement};
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        app.measure.results = vec![
            Measurement::Distance(Distance { p1: Vec3::new(0.0, 0.0, 0.0), p2: Vec3::new(3.0, 4.0, 0.0), extensions: Vec::new() }),
            Measurement::Note { at: Vec3::new(1.0, 1.0, 2.0), text: "Te laag".into() },
            Measurement::Mark { kind: crate::measure::MarkKind::Cloud, points: vec![Vec3::ZERO, Vec3::X, Vec3::Y] },
        ];
        let view = app.collab_viewpoint_now();
        assert_eq!((view.lines.len(), view.notes.len()), (1, 1));
        assert_eq!(view.notes[0].1, "Te laag");
        let mut topic = Topic::new("Maat", "an");
        topic.viewpoints.push(view);
        app.collab.issues.topics.push(topic.clone());
        // measured away, and the issue shown again: both stand where they stood
        app.measure.results.clear();
        let _ = app.collab_update(Event::Topic(Some(topic.guid.clone())));
        let back = &app.measure.results;
        assert_eq!(back.len(), 3);
        assert!(matches!(&back[2], Measurement::Mark { kind: crate::measure::MarkKind::Cloud, points } if points.len() == 3), "{back:?}");
        assert!(matches!(&back[0], Measurement::Distance(d) if d.p1.distance(Vec3::ZERO) < 1e-4 && d.p2.distance(Vec3::new(3.0, 4.0, 0.0)) < 1e-4), "{back:?}");
        assert!(matches!(&back[1], Measurement::Note { at, text } if at.distance(Vec3::new(1.0, 1.0, 2.0)) < 1e-4 && text == "Te laag"), "{back:?}");
        // an issue without any takes those of the issue before away
        let plain = Topic::new("Zonder", "an");
        app.collab.issues.topics.push(plain.clone());
        let _ = app.collab_update(Event::Topic(Some(plain.guid.clone())));
        assert!(app.measure.results.is_empty(), "{:?}", app.measure.results);
        // and leaves what is measured by hand alone
        app.measure.results.push(Measurement::Note { at: Vec3::ZERO, text: "hier".into() });
        let _ = app.collab_update(Event::Topic(Some(plain.guid.clone())));
        assert_eq!(app.measure.results.len(), 1);
    }

    #[test]
    fn the_dimensions_of_an_issue_go_when_it_is_removed_or_other_issues_come_in() {
        use crate::measure::{geometry::Distance, Measurement};
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let with_lines = |app: &mut App| {
            app.measure.results = vec![Measurement::Distance(Distance { p1: Vec3::ZERO, p2: Vec3::new(1.2, 0.0, 0.0), extensions: Vec::new() })];
            let mut topic = Topic::new("Maat", "an");
            topic.viewpoints.push(app.collab_viewpoint_now());
            app.measure.results.clear();
            app.collab.issues.topics.push(topic.clone());
            let _ = app.collab_update(Event::Topic(Some(topic.guid.clone())));
            assert_eq!(app.measure.results.len(), 1);
        };
        // removed
        with_lines(&mut app);
        let _ = app.collab_update(Event::RemoveTopic);
        assert!(app.measure.results.is_empty() && app.collab.issues.topics.is_empty());
        // another BCF opened
        with_lines(&mut app);
        let dir = std::env::temp_dir().join(format!("o3v-markup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let other = dir.join("other.bcf");
        std::fs::write(&other, Issues::default().write().unwrap()).unwrap();
        let _ = app.collab_update(Event::Opened(File::Bcf, Some(other)));
        assert!(app.measure.results.is_empty(), "{:?}", app.measure.results);
        // by hand, with the button
        with_lines(&mut app);
        let _ = app.collab_update(Event::ClearMarkup);
        assert!(app.measure.results.is_empty() && !app.collab.markup);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_takeoff_row_clicked_while_isolating_shows_its_elements_alone() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        app.schedules = vec![crate::model::Schedule {
            name: "Takeoff".into(),
            rows: vec![
                crate::model::ScheduleRow { elements: vec![1], ..Default::default() },
                crate::model::ScheduleRow { elements: vec![2], ..Default::default() },
                crate::model::ScheduleRow { elements: vec![1, 2], total: true, ..Default::default() },
            ],
            computed: true,
            ..Default::default()
        }];
        // not isolating: the row only selects
        let _ = app.update(Message::ScheduleRow(0, 0));
        assert_eq!(app.sel.items(), [Pickable::Element(1)]);
        assert!(app.hidden.is_empty());
        // isolating: the row alone, another row in its place
        let _ = app.collab_update(Event::Isolate(true));
        let _ = app.update(Message::ScheduleRow(0, 1));
        assert_eq!(app.sel.items(), [Pickable::Element(2)]);
        let alone = app.hidden.len();
        assert!(alone > 0);
        // with Ctrl the rows are taken together
        app.modifiers = iced::keyboard::Modifiers::CTRL;
        let _ = app.update(Message::ScheduleRow(0, 0));
        assert_eq!(app.sel.len(), 2);
        app.modifiers = iced::keyboard::Modifiers::default();
        // the same row again shows everything
        let _ = app.update(Message::ScheduleRow(0, 2));
        let _ = app.update(Message::ScheduleRow(0, 2));
        assert!(app.hidden.is_empty() && app.sel.is_empty());
    }

    #[test]
    fn an_issue_of_the_view_goes_back_to_it() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        // look from the south, the pipe selected and the wall hidden
        app.camera.yaw = 1.0;
        app.camera.pitch = 0.3;
        app.camera.distance = 9.0;
        app.collab_select([2]);
        let view = app.collab_viewpoint_now();
        assert_eq!(view.selection, ["guid-2"]);
        let (eye, yaw, pitch) = (app.camera.eye(), app.camera.yaw, app.camera.pitch);
        let mut topic = Topic::new("Pipe", "an");
        topic.viewpoints.push(view);
        app.collab.issues.topics.push(topic.clone());
        // elsewhere, nothing selected
        app.camera.yaw = -2.0;
        app.camera.distance = 30.0;
        app.collab_select([]);
        let _ = app.collab_update(Event::Topic(Some(topic.guid.clone())));
        let to = app.anim.expect("the camera moves").1;
        assert!((to.yaw - yaw).abs() < 1e-3 && (to.pitch - pitch).abs() < 1e-3, "{to:?}");
        assert!(to.eye().distance(eye) < 1e-2, "{:?} {eye:?}", to.eye());
        assert_eq!(app.sel.items(), [Pickable::Element(2)]);
    }

    #[test]
    fn clashes_become_issues_that_select_both_elements() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let models = vec![("house.ifc".to_string(), 0..1)];
        let rules = app.collab.rules().unwrap().clashes.clone();
        let rows = run_clashes(app.model.as_ref().unwrap(), &models, &rules, &AtomicBool::new(false));
        let run = app.collab.run;
        let _ = app.collab_update(Event::Clashed(run, rows));
        assert_eq!(app.collab.clashes.len(), 1);
        let _ = app.collab_update(Event::PickClash(0));
        assert_eq!(app.sel.len(), 2);
        let _ = app.collab_update(Event::IssuesFromClashes);
        let topic = &app.collab.issues.topics[0];
        assert_eq!((topic.kind.as_str(), topic.viewpoints[0].selection.len()), ("Clash", 2));
        // written and read again: the same issue
        let again = Issues::read(&app.collab.issues.write().unwrap()).unwrap();
        assert_eq!(again.topics[0].viewpoints, topic.viewpoints);
    }

    #[test]
    fn clashes_made_into_issues_again_are_the_issues_that_are_there() {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Tab(Tab::Clashes));
        let models = vec![("house.ifc".to_string(), 0..1)];
        let rules = app.collab.rules().unwrap().clashes.clone();
        let rows = run_clashes(app.model.as_ref().unwrap(), &models, &rules, &AtomicBool::new(false));
        let run = app.collab.run;
        let _ = app.collab_update(Event::Clashed(run, rows));
        assert_eq!(app.collab.clashes.len(), 1);
        let _ = app.collab_update(Event::IssuesFromClashes);
        let _ = app.collab_update(Event::IssuesFromClashes);
        assert_eq!(app.collab.issues.topics.len(), 1, "the same clash is one issue");
        // closed while the two still clash: a new issue, with an identifier of its own
        app.collab.issues.topics[0].status = "Closed".into();
        let _ = app.collab_update(Event::IssuesFromClashes);
        assert_eq!(app.collab.issues.topics.len(), 2);
        assert_ne!(app.collab.issues.topics[0].guid, app.collab.issues.topics[1].guid);
    }

    #[test]
    fn the_bcf_commands_follow_the_issues_and_the_version_and_the_picked_issue_goes_out_alone() {
        use crate::product::PLANNED;
        let planned = |id: &str| *PLANNED.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("{id}"));
        let mut app = App::default();
        // no issues yet: taking BCF in and making an issue are possible, sending and saving are not
        for id in ["bcf.save", "bcf.save-selection", "bcf.send", "bcf.report", "bcf.pdf"] {
            assert!(!planned(id).enabled(&app.collab), "{id}");
        }
        for id in ["bcf.issue", "bcf.open", "bcf.v21", "bcf.v30", "bcf.open-only"] {
            assert!(planned(id).enabled(&app.collab), "{id}");
        }
        let (duct, door) = (Topic::new("Duct", "an"), Topic::new("Door", "an"));
        app.collab.issues.topics = vec![duct.clone(), door.clone()];
        for id in ["bcf.save", "bcf.send", "bcf.report", "bcf.pdf"] {
            assert!(planned(id).enabled(&app.collab), "{id}");
        }
        // sending part of them needs one picked in the list
        assert!(!planned("bcf.save-selection").enabled(&app.collab));
        let _ = app.collab_update(Event::Topic(Some(door.guid.clone())));
        assert!(planned("bcf.save-selection").enabled(&app.collab));
        // BCF 2.1 is written at first; a command per version, the one in use pressed in
        assert_eq!((planned("bcf.v21").mode(&app.collab), planned("bcf.v30").mode(&app.collab)), (Some(true), Some(false)));
        let _ = app.collab_update(planned("bcf.v30").event(&app.collab).unwrap());
        assert!(app.collab.bcf3);
        assert_eq!((planned("bcf.v21").mode(&app.collab), planned("bcf.v30").mode(&app.collab)), (Some(false), Some(true)));
        // sending the open issues only is on at first, and the command switches it
        assert_eq!(planned("bcf.open-only").mode(&app.collab), Some(true));
        let _ = app.collab_update(planned("bcf.open-only").event(&app.collab).unwrap());
        assert!(!app.collab.send_open);
        assert_eq!(planned("bcf.open-only").mode(&app.collab), Some(false));
        // the issue picked goes into a file of its own; what is here and where it was saved stay
        let dir = std::env::temp_dir().join(format!("o3v-bcf-selection-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("one.bcf");
        let _ = app.collab_update(Event::SaveSelectionTo(Some(file.clone())));
        let back = Issues::read(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(back.topics.iter().map(|t| t.guid.clone()).collect::<Vec<_>>(), [door.guid.clone()]);
        assert_eq!(app.collab.issues.topics.len(), 2);
        assert!(app.collab.issues_path.is_none() && !app.collab.issues_changed);
        // none picked, nothing to write
        let _ = app.collab_update(Event::Topic(None));
        let other = dir.join("none.bcf");
        let _ = app.collab_update(Event::SaveSelectionTo(Some(other.clone())));
        assert!(!other.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn issues_are_saved_in_the_ifcx_file_of_their_model_and_opened_from_it() {
        let dir = std::env::temp_dir().join(format!("o3v-issues-ifcx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("house.ifcx");
        let model = r#"{"header":{"ifcxVersion":"ifcx_alpha"},"imports":[],"schemas":{},"data":[{"path":"w","attributes":{"bsi::ifc::prop::Name":"Wall"}}]}"#;
        std::fs::write(&file, model).unwrap();
        let (duct, door) = (Topic::new("Duct", "an"), Topic::new("Door", "an"));
        let mut app = App::default();
        app.collab.issues.topics = vec![duct.clone()];
        let _ = app.collab_update(Event::SaveIssuesTo(Some(file.clone())));
        assert!(!app.collab.issues_changed, "{:?}", app.collab.notice.as_ref().map(|n| &n.1));
        assert!(std::fs::read_to_string(&file).unwrap().contains(r#"{"path":"w","attributes":{"bsi::ifc::prop::Name":"Wall"}}"#), "the model stays");
        // an issue sent into the same file comes beside those that are there
        app.collab.issues.topics = vec![duct.clone(), door.clone()];
        let _ = app.collab_update(Event::Topic(Some(door.guid.clone())));
        let _ = app.collab_update(Event::SaveSelectionTo(Some(file.clone())));
        let mut other = App::default();
        let _ = other.collab_update(Event::Opened(File::Bcf, Some(file)));
        assert_eq!(other.collab.issues.topics.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Duct", "Door"]);
        // what is no IFCX file is not written over
        let broken = dir.join("broken.ifcx");
        std::fs::write(&broken, "no json").unwrap();
        let _ = app.collab_update(Event::SaveIssuesTo(Some(broken.clone())));
        assert_eq!(std::fs::read_to_string(&broken).unwrap(), "no json");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn issues_are_sorted_and_grouped_and_those_ticked_are_saved_and_sent_together() {
        use crate::app::kinds::validator::state::{IssueGrouping, IssueOrder};
        let mut app = App::default();
        let topic = |title: &str, status: &str, priority: &str, whom: &str| {
            let mut t = Topic::new(title, "an");
            (t.status, t.priority, t.assigned_to) = (status.into(), priority.into(), whom.into());
            t
        };
        app.collab.issues.topics = vec![topic("Duct", "Closed", "Low", "bo"), topic("Door", "Open", "Critical", ""), topic("Beam", "Active", "High", "bo"), topic("Stair", "Open", "", "an")];
        let titles = |app: &App| app.collab.issues_listed().iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&app), ["Duct", "Door", "Beam", "Stair"]);
        let _ = app.collab_update(Event::OrderIssues(IssueOrder::Priority));
        assert_eq!(titles(&app), ["Door", "Beam", "Duct", "Stair"], "the highest first, none last");
        // grouped, the order chosen stands within a group; Active is another word for Open
        let _ = app.collab_update(Event::GroupIssues(IssueGrouping::Status));
        assert_eq!(titles(&app), ["Door", "Beam", "Stair", "Duct"]);
        let _ = app.collab_update(Event::GroupIssues(IssueGrouping::Assigned));
        assert_eq!(titles(&app), ["Stair", "Beam", "Duct", "Door"], "those of nobody last");
        // two ticked go in one file; the closed one too, for it was ticked
        let guid = |app: &App, title: &str| app.collab.issues.topics.iter().find(|t| t.title == title).unwrap().guid.clone();
        for title in ["Duct", "Beam"] {
            let _ = app.collab_update(Event::TickIssue(guid(&app, title), true));
        }
        let dir = std::env::temp_dir().join(format!("o3v-bcf-ticked-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let read = |name: &str| Issues::read(&std::fs::read(dir.join(name)).unwrap()).unwrap().topics.iter().map(|t| t.title.clone()).collect::<std::collections::BTreeSet<_>>();
        let two: std::collections::BTreeSet<String> = ["Beam".to_string(), "Duct".to_string()].into();
        let _ = app.collab_update(Event::SaveSelectionTo(Some(dir.join("saved.bcf"))));
        assert_eq!(read("saved.bcf"), two);
        let _ = app.collab_update(Event::SendTo(Some(dir.join("sent.bcf"))));
        assert_eq!(read("sent.bcf"), two);
        assert_eq!(app.collab.exchanges[0].issues, 2);
        // ticking all takes what the list shows, and none ticked sends the open ones again
        let _ = app.collab_update(Event::Search("door".into()));
        let _ = app.collab_update(Event::TickShown(true));
        assert_eq!(app.collab.issues_ticked().len(), 3);
        let _ = app.collab_update(Event::TickShown(false));
        let _ = app.collab_update(Event::SendTo(Some(dir.join("open.bcf"))));
        assert_eq!(read("open.bcf").len(), 3);
        // and over the remote: those named, and the list as it is grouped
        app.collab.search.clear();
        let beam = guid(&app, "Beam");
        let _ = app.collab_command("collab_bcf", &serde_json::json!({ "action": "save", "path": dir.join("one.bcf"), "guids": [beam] })).unwrap();
        assert_eq!(read("one.bcf").len(), 1);
        let list = app.collab_command("collab_issue", &serde_json::json!({ "action": "list", "sort": "title", "group": "priority" })).unwrap();
        assert_eq!(list["issues"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Door", "Beam", "Duct", "Stair"]);
        assert!(app.collab_command("collab_issue", &serde_json::json!({ "action": "list", "sort": "colour" })).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_changed_since_the_last_exchange_is_told_after_a_file_is_taken_in_and_after_a_sync() {
        use crate::app::kinds::validator::share::Synced;
        let mut app = App::default();
        let mut kept = Topic::new("Duct", "an");
        kept.modified_date = "2026-11-01T09:00:00Z".into();
        let mut edited = Topic::new("Door", "an");
        edited.modified_date = "2026-11-02T09:00:00Z".into();
        let mut finished = Topic::new("Sprinkler", "an");
        finished.status = "Open".into();
        finished.modified_date = "2026-11-02T09:00:00Z".into();
        let mut gone = Topic::new("Shaft", "an");
        for topic in [&mut kept, &mut edited, &mut finished, &mut gone] {
            topic.creation_date = "2026-11-01T09:00:00Z".into();
        }
        app.collab.issues.topics = vec![kept.clone(), edited.clone(), finished.clone(), gone.clone()];
        assert!(app.collab.overview.is_none());
        // a file brings one new issue, an answer to one and the closing of one
        let mut edited_now = edited.clone();
        edited_now.status = "Resolved".into();
        edited_now.modified_date = "2026-11-09T09:00:00Z".into();
        let mut finished_now = finished.clone();
        finished_now.status = "Closed".into();
        finished_now.modified_date = "2026-11-10T09:00:00Z".into();
        let fresh = Topic::new("Fresh", "bo");
        let mut theirs = Issues::new();
        theirs.topics = vec![kept.clone(), edited_now, finished_now, fresh.clone()];
        let dir = std::env::temp_dir().join(format!("o3v-bcf-overview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("from-bo.bcf");
        std::fs::write(&file, theirs.write().unwrap()).unwrap();
        let _ = app.collab_update(Event::Opened(File::Bcf, Some(file)));
        let seen = app.collab.overview.clone().expect("what the file changed is told");
        let titles = |list: &[(String, String)]| list.iter().map(|(_, title)| title.clone()).collect::<Vec<_>>();
        assert_eq!(seen.from, "from-bo.bcf");
        assert_eq!((titles(&seen.new), titles(&seen.changed), titles(&seen.closed), titles(&seen.gone)), (vec!["Fresh".to_string()], vec!["Door".to_string()], vec!["Sprinkler".to_string()], Vec::new()));
        assert_eq!(seen.new[0].0, fresh.guid);
        assert_eq!(seen.total(), 3);
        // the same file again changes nothing
        let _ = app.collab_update(Event::Opened(File::Bcf, Some(dir.join("from-bo.bcf"))));
        assert!(app.collab.overview.as_ref().is_some_and(|o| o.total() == 0));
        // a sync brings the server's state: one more issue there, and one closed there
        let mut server = app.collab.issues.clone();
        let extra = Topic::new("Extra", "cy");
        server.topics.push(extra.clone());
        let shut = server.topics.iter_mut().find(|t| t.guid == kept.guid).unwrap();
        shut.status = "Closed".into();
        shut.modified_date = "2026-12-01T09:00:00Z".into();
        app.collab.server.project_name = "Tower".into();
        app.collab.running = true;
        let _ = app.collab_update(Event::ServerSynced(Box::new(Ok((server, Synced { pulled: 2, ..Default::default() }, Default::default())))));
        let seen = app.collab.overview.clone().expect("what the sync changed is told");
        assert_eq!(seen.from, "Tower");
        assert_eq!((titles(&seen.new), titles(&seen.changed), titles(&seen.closed), titles(&seen.gone)), (vec!["Extra".to_string()], Vec::new(), vec!["Duct".to_string()], Vec::new()));
        // a sync with the shared folder takes away what another removed there: it is told as gone
        let share = dir.join("share");
        std::fs::create_dir_all(share.join("issues")).unwrap();
        std::fs::write(share.join("issues").join(format!("{}.deleted", gone.guid)), b"").unwrap();
        app.collab.share_folder = Some(share);
        let _ = app.collab_update(Event::Sync);
        let seen = app.collab.overview.clone().expect("what the folder changed is told");
        assert_eq!(seen.from, "share");
        assert_eq!((titles(&seen.new), titles(&seen.gone)), (Vec::new(), vec!["Shaft".to_string()]));
        assert_eq!(seen.gone[0].0, gone.guid);
        // the overview is put away by hand, and an issue of it is picked from it
        let _ = app.collab_update(Event::Topic(Some(extra.guid.clone())));
        assert_eq!(app.collab.topic.as_deref(), Some(extra.guid.as_str()));
        let _ = app.collab_update(Event::ChangesClose);
        assert!(app.collab.overview.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_server_commands_follow_the_connection_and_the_setup_shows_the_fields_of_the_pane() {
        use crate::product::PLANNED;
        let planned = |id: &str| *PLANNED.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("{id}"));
        let mut app = App::default();
        // not the server of the person who runs the test
        app.collab.server = Default::default();
        let ids = ["bcf.server-setup", "bcf.server-connect", "bcf.server-sync", "bcf.server-off"];
        let enabled = |app: &App| ids.map(|id| planned(id).enabled(&app.collab));
        assert_eq!(enabled(&app), [true, false, false, false]);
        // an address typed: connecting is possible, and letting go
        let _ = app.collab_update(Event::Server(0, "https://bcf.example".into()));
        assert_eq!(enabled(&app), [true, true, false, true]);
        // a project chosen: syncing too
        app.collab.server.project = "p1".into();
        assert_eq!(enabled(&app), [true, true, true, true]);
        // while something runs, nothing starts a second call
        app.collab.running = true;
        assert_eq!(enabled(&app), [true, false, false, true]);
        // each sets off the event of the pane's own button before
        assert!(matches!(planned("bcf.server-connect").event(&app.collab), Some(Event::ServerConnect)));
        assert!(matches!(planned("bcf.server-sync").event(&app.collab), Some(Event::ServerSync)));
        assert!(matches!(planned("bcf.server-off").event(&app.collab), Some(Event::ServerOff)));
        // the setup shows the address and the token in the pane, and the command is pressed in
        assert_eq!(planned("bcf.server-setup").mode(&app.collab), Some(false));
        let _ = app.collab_update(planned("bcf.server-setup").event(&app.collab).unwrap());
        assert!(app.collab.setup_open);
        assert_eq!(planned("bcf.server-setup").mode(&app.collab), Some(true));
        let _ = app.collab_update(planned("bcf.server-setup").event(&app.collab).unwrap());
        assert!(!app.collab.setup_open);
    }
}

pub mod classify {
    #![allow(dead_code)]
    use suite_validator::classify::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use crate::collab::rules::{ClassDef, ClassPair, ClassRule, Classification, Condition, RuleSet, Selector, Severity};
    use crate::selection::Pickable;
    use std::sync::Arc;



    fn app() -> App {
        let mut app = App::default();
        app.set_model(Arc::new(super::panel::two_blocks()));
        app.collab.rule_sets.push(RuleSet::default());
        app
    }

    /// Two classes: walls by class, the rest by the name the elements have.
    fn ours() -> Classification {
        Classification {
            name: "Ours".into(),
            all: false,
            classes: vec![
                ClassDef { code: "21".into(), name: "Walls".into(), colour: Some([200, 80, 60]), rules: vec![ClassRule { take: Selector::classes(&["IfcWall*"]), ..ClassRule::default() }] },
                ClassDef { code: "5-".into(), name: "Services".into(), colour: None, rules: vec![ClassRule { conditions: vec![Condition { property: "Name".into(), value: "x|e2".into() }], ..ClassRule::default() }] },
                ClassDef { code: "99".into(), name: "Never".into(), colour: None, rules: vec![ClassRule { conditions: vec![Condition { property: "Name".into(), value: "nothing".into() }], ..ClassRule::default() }] },
            ],
        }
    }

    #[test]
    fn every_element_goes_in_the_first_class_that_takes_it_and_reads_as_a_property() {
        let mut app = app();
        app.collab.rules_mut().unwrap().classifications.push(ours());
        let key = key_of("Ours");
        assert_eq!(app.class_value(1, &key).as_deref(), Some("21 Walls"));
        assert_eq!(app.class_value(2, &key).as_deref(), Some("5- Services"));
        let model = app.model.clone().unwrap();
        assert_eq!(app.inform_value(&model, 2, 0, &key).as_deref(), Some("5- Services"), "a property like any other");
        // the classes moved: the services' rule now comes first for the pipe only, the wall stays
        app.collab.rules_mut().unwrap().classifications[0].classes[1].rules[0].conditions[0].value = "nothing".into();
        app.classes_changed();
        assert_eq!(app.class_value(2, &key), None, "sorted again after a change");
        // it shows among the properties to colour and count by
        app.inform_refresh();
        assert!(app.collab.inform.keys.iter().any(|k| k.key == key));
    }

    #[test]
    fn the_classifications_of_a_project_are_kept_in_its_file_and_apply_when_it_opens() {
        use crate::app::project_file::{Opening, Project};
        let folder = std::env::temp_dir().join("o3v-classes");
        let mut app = app();
        {
            let rules = app.collab.rules_mut().unwrap();
            rules.classifications.push(ours());
            rules.class_matrix.push(ClassPair { classification: "Ours".into(), a: "5*".into(), b: "2*".into(), severity: Severity::Critical, accept: true, ..ClassPair::default() });
        }
        let text = app.project_now(&folder).write();
        assert!(text.contains("\"Services\""), "the classes are in the project file itself");
        let project = Project::read(&text).expect("a project");
        assert_eq!((project.classes.classifications.len(), project.classes.matrix.len()), (1, 1));
        // opened where the rule set in use has none: they are there, and the elements are sorted by them
        let mut again = self::app();
        let key = key_of("Ours");
        assert_eq!(again.class_value(1, &key), None);
        again.project_opening = Some(Opening { project: project.clone(), folder: folder.clone(), missing: Vec::new() });
        again.settle_project();
        let rules = again.collab.rules().unwrap();
        assert_eq!(rules.classifications, vec![ours()]);
        assert_eq!((rules.class_matrix[0].a.as_str(), rules.class_matrix[0].severity, rules.class_matrix[0].accept), ("5*", Severity::Critical, true));
        assert_eq!(again.class_value(1, &key).as_deref(), Some("21 Walls"));
        assert_eq!(again.class_value(2, &key).as_deref(), Some("5- Services"));
        // opened again over what is there: replaced by name, nothing doubled; a rule changed in the project wins
        let mut changed = project.clone();
        changed.classes.classifications[0]["classes"][1]["code"] = "5x".into();
        again.project_opening = Some(Opening { project: changed, folder: folder.clone(), missing: Vec::new() });
        again.settle_project();
        let rules = again.collab.rules().unwrap();
        assert_eq!((rules.classifications.len(), rules.class_matrix.len(), rules.classifications[0].classes[1].code.as_str()), (1, 1, "5x"));
        assert_eq!(again.class_value(2, &key).as_deref(), Some("5x Services"), "sorted again");
        let listed = again.classify_command(&serde_json::json!({ "action": "list" })).unwrap();
        assert_eq!(listed["kept_in_project"], serde_json::json!({ "classifications": 1, "pairs": 1 }));
        // An embedded rule set is available on opening, alongside the built-in ones.
        let mut late = App::default();
        late.set_model(Arc::new(super::panel::two_blocks()));
        late.project_opening = Some(Opening { project, folder, missing: Vec::new() });
        late.settle_project();
        assert!(late.collab.classify.pending.is_none());
        assert_eq!(late.collab.rules().unwrap().classifications, vec![ours()]);
        assert_eq!(late.class_value(1, &key).as_deref(), Some("21 Walls"));
        let count = late.collab.rule_sets.len();
        late.collab.refresh();
        assert_eq!(late.collab.rule_sets.len(), count);
        assert!(late.collab.rule_sets.len() > 1, "the rule sets the app comes with");
        assert_eq!(late.collab.rules().unwrap().classifications, vec![ours()]);
        assert!(late.collab.classify.pending.is_none());
        assert_eq!(late.class_value(1, &key).as_deref(), Some("21 Walls"));
    }

    #[test]
    fn the_selection_sets_takeoffs_and_rule_views_of_a_project_are_kept_in_its_file_and_apply_when_it_opens() {
        use crate::app::kinds::validator::rules::{RuleView, SelectionSet, Takeoff};
        use crate::app::project_file::{Opening, Project};
        let folder = std::env::temp_dir().join("o3v-project-sets");
        let mut app = app();
        let set = |name: &str, value: &str| SelectionSet { name: name.into(), property: "Name".into(), value: value.into(), keys: Vec::new() };
        {
            let rules = app.collab.rules_mut().unwrap();
            rules.selection_sets.push(set("Fire walls", "fire*"));
            rules.takeoffs.push(Takeoff { name: "Walls by level".into(), group_by: vec!["level".into()], ..Takeoff::default() });
            rules.views.push(RuleView { name: "Structure only".into(), ..RuleView::default() });
        }
        let text = app.project_now(&folder).write();
        let project = Project::read(&text).expect("a project");
        assert_eq!((project.classes.selection_sets.len(), project.classes.takeoffs.len(), project.classes.views.len()), (1, 1, 1));
        // opened where the rule set has none of them: they are there
        let mut again = self::app();
        again.project_opening = Some(Opening { project: project.clone(), folder: folder.clone(), missing: Vec::new() });
        again.settle_project();
        let rules = again.collab.rules().unwrap();
        assert_eq!((rules.selection_sets.clone(), rules.takeoffs[0].name.as_str(), rules.views[0].name.as_str()), (vec![set("Fire walls", "fire*")], "Walls by level", "Structure only"));
        // opened again over what is there: one of the same name is replaced, none is doubled
        let mut changed = project;
        changed.classes.selection_sets[0]["value"] = "fire-rated*".into();
        again.project_opening = Some(Opening { project: changed, folder, missing: Vec::new() });
        again.settle_project();
        let rules = again.collab.rules().unwrap();
        assert_eq!((rules.selection_sets.len(), rules.selection_sets[0].value.as_str(), rules.takeoffs.len(), rules.views.len()), (1, "fire-rated*", 1, 1));
    }

    #[test]
    fn colouring_by_a_classification_takes_its_class_colours_and_keeps_the_unclassified_apart() {
        let mut app = app();
        let mut c = ours();
        c.classes[1].rules[0].conditions[0].value = "nothing".into();
        app.collab.rules_mut().unwrap().classifications.push(c);
        let _ = app.classify_handle(Event::ColourBy);
        let legend = &app.collab.inform.legend;
        assert_eq!(legend[0].value, "21 Walls");
        assert_eq!(legend[0].color, [200, 80, 60]);
        assert_eq!(legend.last().unwrap().ids, vec![2], "the pipe, in no class");
    }

    #[test]
    fn a_pair_of_classes_is_a_clash_test_with_its_weight_and_agreement_and_its_issue_carries_the_classes() {
        let mut app = app();
        {
            let rules = app.collab.rules_mut().unwrap();
            rules.classifications.push(ours());
            rules.class_matrix.push(ClassPair { classification: "Ours".into(), a: "5*".into(), b: "2*".into(), severity: Severity::Critical, ..ClassPair::default() });
            // a pair one of whose sides takes nothing makes no test
            rules.class_matrix.push(ClassPair { classification: "Ours".into(), a: "99".into(), b: "2*".into(), ..ClassPair::default() });
        }
        let tests = app.class_clash_tests(&app.collab.rules().unwrap().clone());
        assert_eq!(tests.len(), 1);
        assert_eq!((tests[0].a.only.as_slice(), tests[0].b.only.as_slice()), (&[2u64][..], &[1u64][..]));
        // run with the rule set: the pipe sunk into the wall is a critical clash of the pair
        app.collab_now(None, None, Some("clash")).unwrap();
        let row = app.collab.clashes.iter().find(|c| c.rule == "Ours: 5* × 2*").expect("the pair's clash").clone();
        assert_eq!((row.severity, row.decision), (Severity::Critical, suite_validator::panel::Decision::Open));
        // its issue: critical, with the classes of both as labels
        let k = app.collab.clashes.iter().position(|c| c.rule == row.rule).unwrap();
        let _ = app.collab_update(suite_validator::panel::Event::IssueFromClash(k));
        let topic = app.collab.issues.topics.last().unwrap();
        assert_eq!(topic.priority, "Critical");
        assert!(topic.labels.contains(&"5- Services".to_string()) && topic.labels.contains(&"21 Walls".to_string()), "{:?}", topic.labels);
        // agreed at once: the next run finds it agreed to
        app.collab.rules_mut().unwrap().class_matrix[0].accept = true;
        app.collab.rules_mut().unwrap().clash_memory.clear();
        app.collab.clashes.clear();
        app.collab_now(None, None, Some("clash")).unwrap();
        let row = app.collab.clashes.iter().find(|c| c.rule == "Ours: 5* × 2*").unwrap();
        assert_eq!(row.decision, suite_validator::panel::Decision::Accepted);
    }

    #[test]
    fn an_element_may_be_in_every_class_that_takes_it() {
        let mut app = app();
        app.collab.rules_mut().unwrap().classifications.push(ours());
        // the last class takes everything
        app.collab.rules_mut().unwrap().classifications[0].classes[2].rules[0].conditions[0].value = "/./".into();
        app.classes_changed();
        let key = key_of("Ours");
        assert_eq!(app.class_value(1, &key).as_deref(), Some("21 Walls"), "the first wins");
        let _ = app.classify_handle(Event::All(true));
        assert_eq!(app.class_value(1, &key).as_deref(), Some("21 Walls; 99 Never"));
        // either class takes it: selected, counted, and as a property of a set
        let _ = app.classify_handle(Event::Select(Some(2)));
        assert_eq!(app.sel.len(), 2);
        let set = crate::collab::rules::SelectionSet { property: key, value: "99*".into(), ..Default::default() };
        assert_eq!(app.set_elements(&set).len(), 2);
        let report = app.classify_command(&serde_json::json!({ "action": "report", "index": 0 })).unwrap();
        assert_eq!((report["classes"][0]["elements"].as_u64(), report["classes"][2]["elements"].as_u64(), report["unclassified"].as_u64()), (Some(1), Some(2), Some(0)), "{report}");
        assert_eq!(app.class_labels(&[1, 2]), ["21 Walls", "99 Never", "5- Services"]);
    }

    #[test]
    fn a_class_the_ifc_file_gives_is_a_property_rules_can_ask() {
        use suite_validator::inform::IN_FILE;
        let step = "ISO-10303-21;\nDATA;\n#1=IFCWALL('0123456789012345678901',$,'Wall',$,$,$,$,$);\n#2=IFCCLASSIFICATION('BSI','1',$,'NL-SfB',$,$,$);\n#3=IFCCLASSIFICATIONREFERENCE($,'22.11','Inner wall',#2,$,$);\n#4=IFCRELASSOCIATESCLASSIFICATION('0123456789012345678902',$,$,$,(#1),#3);\nENDSEC;\nEND-ISO-10303-21;\n";
        let mut model = super::panel::two_blocks();
        model.project.facts = Some(Arc::new(crate::loaders::ifc_facts::IfcFacts::read(step.as_bytes(), 1.0)));
        let mut app = App::default();
        app.set_model(Arc::new(model));
        let model = app.model.clone().unwrap();
        assert_eq!(app.inform_value(&model, 1, 0, IN_FILE).as_deref(), Some("22.11 Inner wall"));
        assert_eq!(app.inform_value(&model, 2, 0, IN_FILE), None, "the file says nothing of it");
        app.inform_refresh();
        assert!(app.collab.inform.keys.iter().any(|k| k.key == IN_FILE));
    }

    #[test]
    fn one_tree_holds_the_elements_of_every_open_model() {
        use crate::app::Message;
        use openaec_ui::Language;
        use suite_app::app::common::element_tree::{TreeBy, TreeMessage};
        let step = "ISO-10303-21;\nDATA;\n#1=IFCWALL('0123456789012345678901',$,'Wall',$,$,$,$,$);\n#3=IFCBUILDINGSTOREY('0123456789012345678902',$,'Ground',$,$,$,$,$,$,0.);\n#5=IFCSYSTEM('0123456789012345678904',$,'Supply',$,$);\n#6=IFCRELCONTAINEDINSPATIALSTRUCTURE('0123456789012345678905',$,$,$,(#1),#3);\n#8=IFCRELASSIGNSTOGROUP('0123456789012345678907',$,$,$,(#1),$,#5);\nENDSEC;\nEND-ISO-10303-21;\n";
        let mut model = super::panel::two_blocks();
        model.project.facts = Some(Arc::new(crate::loaders::ifc_facts::IfcFacts::read(step.as_bytes(), 1.0)));
        model.path = "first.ifc".into();
        let mut app = App::default();
        app.set_model(Arc::new(model));
        let mut other = super::panel::two_blocks();
        other.path = "second.ifc".into();
        app.add_model(Arc::new(other));
        let names = |app: &App| app.element_tree().iter().map(|b| (b.name.clone(), b.count())).collect::<Vec<_>>();
        let by = |app: &mut App, by| drop(app.update(Message::ElementTree(TreeMessage::By(by))));
        by(&mut app, TreeBy::Model);
        assert_eq!(names(&app), [("first.ifc".to_string(), 2), ("second.ifc".to_string(), 2)]);
        // the wall of the first by its storey and its system, what has none last
        by(&mut app, TreeBy::Level);
        assert_eq!(names(&app), [("Ground".to_string(), 1), (String::new(), 3)]);
        by(&mut app, TreeBy::Group);
        assert_eq!(names(&app), [("Supply".to_string(), 1), (String::new(), 3)]);
        // a branch is selected with a click, in both models at once
        let _ = app.update(Message::ElementTree(TreeMessage::Select(1, None)));
        assert_eq!(app.sel.items().len(), 3);
        let id = app.element_tree()[0].under[0].1[0].id;
        let _ = app.update(Message::ElementTree(TreeMessage::Element(id)));
        assert_eq!(app.sel.items(), [Pickable::Element(id)]);
        // and found by typing
        let _ = app.update(Message::ElementTree(TreeMessage::Find("supply".into())));
        assert_eq!(names(&app), [("Supply".to_string(), 1)]);
        app.explorer_tab = crate::app::ExplorerTab::Elements;
        let mut pane = crate::app::test_ui_of(iced::Size::new(300.0, 600.0), app.elements_body(app.theme.palette(), Language::English));
        assert!(pane.find("Supply").is_ok());
        // by the numbers of elements in their files, all of them selected with Enter
        let number = app.model.as_ref().unwrap().element_key(id).source;
        let _ = app.update(Message::ElementTree(TreeMessage::Find(format!("{number}, 999999"))));
        let _ = app.update(Message::ElementTree(TreeMessage::SelectFound));
        let scene = app.model.clone().unwrap();
        assert!(!app.sel.is_empty() && app.sel.contains(Pickable::Element(id)));
        assert!(app.sel.items().iter().all(|p| matches!(p, Pickable::Element(e) if scene.element_key(*e).source == number)));
        let _ = app.update(Message::ElementTree(TreeMessage::Find("nothing like it".into())));
        assert!(app.element_tree().is_empty());
    }

    #[test]
    fn a_zone_or_system_of_the_ifc_file_is_a_property_to_colour_and_select_by() {
        use suite_validator::inform::GROUPS;
        // the wall in a system itself and in a zone by the space that holds it
        let step = "ISO-10303-21;\nDATA;\n#1=IFCWALL('0123456789012345678901',$,'Wall',$,$,$,$,$);\n#3=IFCSPACE('0123456789012345678902',$,'0.01',$,$,$,$,'Hall',$,$,$);\n#4=IFCZONE('0123456789012345678903',$,'Zone A',$,$,$);\n#5=IFCSYSTEM('0123456789012345678904',$,'Supply',$,$);\n#6=IFCRELCONTAINEDINSPATIALSTRUCTURE('0123456789012345678905',$,$,$,(#1),#3);\n#7=IFCRELASSIGNSTOGROUP('0123456789012345678906',$,$,$,(#3),$,#4);\n#8=IFCRELASSIGNSTOGROUP('0123456789012345678907',$,$,$,(#1),$,#5);\nENDSEC;\nEND-ISO-10303-21;\n";
        let mut model = super::panel::two_blocks();
        model.project.facts = Some(Arc::new(crate::loaders::ifc_facts::IfcFacts::read(step.as_bytes(), 1.0)));
        let mut app = App::default();
        app.set_model(Arc::new(model));
        let model = app.model.clone().unwrap();
        assert_eq!(app.inform_value(&model, 1, 0, GROUPS).as_deref(), Some("Supply; Zone A"));
        assert_eq!(app.inform_value(&model, 2, 0, GROUPS), None);
        app.inform_refresh();
        assert!(app.collab.inform.keys.iter().any(|k| k.key == GROUPS));
        for value in ["Zone A", "sup*"] {
            let set = crate::collab::rules::SelectionSet { property: GROUPS.into(), value: value.into(), ..Default::default() };
            assert_eq!(app.set_elements(&set), [1], "{value}");
        }
    }

    #[test]
    fn the_clashes_are_held_to_a_class() {
        let mut app = app();
        app.collab.rules_mut().unwrap().classifications.push(ours());
        app.collab.rules_mut().unwrap().clashes = vec![crate::collab::rules::ClashRule::default()];
        let _ = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
        let list = |app: &mut App, class: &str| app.collab_command("collab_clashes", &serde_json::json!({ "action": "list", "class": class })).unwrap()["total"].as_u64().unwrap();
        let all = list(&mut app, "");
        assert!(all > 0);
        assert_eq!(list(&mut app, "21"), all, "the wall is in each");
        assert_eq!(list(&mut app, "services"), all, "by its name");
        assert_eq!(list(&mut app, "99"), 0);
        // the class changed: the filter follows
        app.collab.rules_mut().unwrap().classifications[0].classes[0].code = "99".into();
        app.classes_changed();
        assert_eq!(list(&mut app, "99"), all);
        let _ = app.classify_handle(Event::Filter("9*".into()));
        assert_eq!(app.class_filter().map(|ids| ids.len()), Some(1));
    }

    #[test]
    fn classes_are_edited_selected_and_a_report_counts_them_per_model() {
        let mut app = app();
        let _ = app.classify_handle(Event::Example);
        assert_eq!(app.collab.rules().unwrap().classifications[0].name, "NL-SfB");
        let report = app.classify_command(&serde_json::json!({ "action": "report", "index": 0 })).unwrap();
        let walls = report["classes"].as_array().unwrap().iter().find(|c| c["code"] == "22").unwrap().clone();
        assert_eq!(walls["elements"], 1, "{report}");
        assert_eq!(report["unclassified"], 0, "the pipe is a service: {report}");
        // a second NL-SfB gets a name of its own
        let _ = app.classify_handle(Event::Example);
        assert_eq!(app.collab.rules().unwrap().classifications[1].name, "NL-SfB 2");
        // the elements of a class selected
        let _ = app.classify_handle(Event::Pick(0));
        let c = app.collab.rules().unwrap().classifications[0].classes.iter().position(|c| c.code == "22").unwrap();
        let _ = app.classify_handle(Event::Select(Some(c)));
        assert_eq!(app.sel.items(), [Pickable::Element(1)]);
        // a class moved up and down, and removed
        let _ = app.classify_handle(Event::MoveClass(c, -1));
        assert_eq!(app.collab.rules().unwrap().classifications[0].classes[c - 1].code, "22");
        let _ = app.classify_handle(Event::RemoveClass(c - 1));
        assert!(app.collab.rules().unwrap().classifications[0].classes.iter().all(|k| k.code != "22"));
        assert_eq!(app.class_value(1, &key_of("NL-SfB")), None, "the wall in no class now");
    }
}

pub mod rule_views {
    #![allow(dead_code)]
    use suite_validator::rule_views::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use crate::collab::rules::{Others, RuleView, ViewRule};
    use openaec_ui::Language;
    use std::sync::Arc;


    use crate::collab::rules::{RuleSet, Selector};

    fn with_rules(app: &mut App) -> &mut RuleSet {
        app.collab.rule_sets.push(RuleSet::default());
        app.collab.rule_set = app.collab.rule_sets.len() - 1;
        app.collab.rules_mut().unwrap()
    }

    #[test]
    fn a_view_colours_hides_and_leaves_the_rest_see_through() {
        let mut app = App::default();
        app.set_model(Arc::new(super::panel::two_blocks()));
        // element 1 is a wall, 2 a pipe
        let view = RuleView {
            name: "Walls red".into(),
            rules: vec![
                ViewRule { take: Selector::classes(&["IfcWall*"]), colour: Some([214, 40, 40]), transparency: 25, ..ViewRule::default() },
                ViewRule { take: Selector::classes(&["IfcPipe*"]), hide: true, ..ViewRule::default() },
            ],
            others: Others::SeeThrough,
        };
        let taken = app.view_rules_taking(&view);
        assert_eq!(taken.get(&1), Some(&0));
        assert_eq!(taken.get(&2), Some(&1));
        with_rules(&mut app).views.push(view);
        let _ = app.rule_views_handle(Event::Show(Some(0)));
        let index = app.explode_index.clone().expect("units");
        let unit = |id: u64| index.element_unit(id).unwrap();
        let looks = app.unit_looks.clone();
        assert_eq!(looks[unit(1)][0] as u32, (214u32 << 16 | 40 << 8 | 40) + 1, "the wall red");
        assert!((looks[unit(1)][2] - 0.25).abs() < 1e-6, "a quarter see-through");
        assert_ne!(app.units[unit(2)][3] as u8 & crate::units::UNIT_HIDDEN, 0, "the pipe hidden");
        // the same view again: off, the model as it is
        let _ = app.rule_views_handle(Event::Show(Some(0)));
        assert!(app.unit_looks.iter().all(|l| *l == [0.0; 4]));
        assert_eq!(app.units[unit(2)][3] as u8 & crate::units::UNIT_HIDDEN, 0);
    }

    #[test]
    fn a_rule_takes_by_property_value_and_the_first_rule_wins() {
        let mut app = App::default();
        app.set_model(Arc::new(super::panel::two_blocks()));
        let view = RuleView {
            rules: vec![
                ViewRule { property: "Name".into(), value: "E2*".into(), colour: Some([40, 110, 210]), ..ViewRule::default() },
                ViewRule { colour: Some([150, 150, 150]), ..ViewRule::default() },
            ],
            ..RuleView::default()
        };
        let taken = app.view_rules_taking(&view);
        assert_eq!((taken.get(&2), taken.get(&1)), (Some(&0), Some(&1)), "{taken:?}");
    }

    #[test]
    fn a_view_is_edited_kept_and_shown_from_the_rule_set() {
        let mut app = App::default();
        app.set_model(Arc::new(super::panel::two_blocks()));
        let _ = with_rules(&mut app);
        let _ = app.rule_views_handle(Event::Edit(None));
        assert!(app.collab.views.view.is_some(), "a draft shows as it is edited");
        let _ = app.rule_views_handle(Event::Name("Structure".into()));
        let _ = app.rule_views_handle(Event::AddRule);
        let _ = app.rule_views_handle(Event::RuleHide(1, shows(Language::English)[1].clone()));
        let _ = app.rule_views_handle(Event::Keep);
        let kept = &app.collab.rules().unwrap().views;
        assert_eq!(kept.len(), 1);
        assert_eq!((kept[0].name.as_str(), kept[0].rules.len(), kept[0].rules[1].hide), ("Structure", 2, true));
        assert_eq!(app.collab.views.shown, Some(0));
        // removed while shown: off
        let _ = app.rule_views_handle(Event::Remove(0));
        assert!(app.collab.views.view.is_none() && app.collab.rules().unwrap().views.is_empty());
        // the remote saves one as JSON and shows it
        let saved = app.rule_views_command(&serde_json::json!({ "action": "save", "view": { "name": "Pipes", "rules": [{ "take": { "classes": ["IfcPipe*"] }, "colour": [40, 110, 210] }], "others": "hidden" } })).unwrap();
        assert_eq!(saved["index"], 0);
        let shown = app.rule_views_command(&serde_json::json!({ "action": "show", "index": 0 })).unwrap();
        assert_eq!(shown["elements_per_rule"], serde_json::json!([1]));
    }
}

pub mod packages {
    #![allow(dead_code)]
    use suite_validator::panel::*;
    use crate::app::{App};
    use crate::model::Model;
    use crate::selection::Pickable;
    use std::sync::Arc;
    use suite_validator::panel::packages::*;
    use crate::app::ext::*;
    use suite_validator::inform::{MATERIAL};
    use crate::app::kinds::validator::work_packages::{Stage};
    use crate::collab::rules::{Others};
    use std::collections::HashSet;


    use crate::app::project_file::{Opening, Project};

    use crate::model::ElementKey;

    use std::path::Path;

    fn delivery(path: &Path, second_steel: bool) -> Arc<Model> {
        let mut model = super::panel::two_blocks();
        model.path = path.into();
        for (id, material) in [
            (1, "S355J2"),
            (2, if second_steel { "Staal" } else { "Beton" }),
        ] {
            // the second by a property of the file's own name
            let props = if id == 1 { serde_json::json!({"GlobalId":format!("guid-{id}"),"Material":material,"Name":format!("Part {id}")}) } else { serde_json::json!({"GlobalId":format!("guid-{id}"),"Pset_Pieters.Materiaal":material,"Name":format!("Part {id}")}) };
            model.props.insert(id, props.to_string());
        }
        Arc::new(model)
    }

    #[test]
    fn a_group_of_all_the_steel_lies_over_the_view_goes_into_the_package_and_is_bought_by_type() {
        let mut app = App::default();
        app.set_model(delivery(&std::env::temp_dir().join("group-test").join("design.ifc"), false));
        let _ = app.collab_update(Event::Tab(Tab::Packages));
        let _ = app.package_action(Action::Name("Staalconstructie".into()));
        let _ = app.package_action(Action::Create);
        // all the steel: the part of S355, not the one of concrete
        let _ = app.package_action(Action::GroupSteel);
        let group = app.work_packages.packages[0].group.clone();
        assert_eq!(group.property, MATERIAL);
        assert_eq!(app.group_elements(&group), [1]);
        // over the view: the steel in amber, the rest see-through
        let _ = app.package_action(Action::GroupShow);
        let view = app.collab.views.view.clone().expect("the filter over the view");
        assert_eq!(view.others, Others::SeeThrough);
        assert_eq!(app.view_rules_taking(&view).keys().copied().collect::<Vec<_>>(), [1]);
        // a value typed narrows it, and the view follows
        let _ = app.package_action(Action::GroupValue("beton".into()));
        let view = app.collab.views.view.clone().unwrap();
        assert_eq!(app.view_rules_taking(&view).keys().copied().collect::<Vec<_>>(), [2]);
        // one that takes nothing shows nothing in amber
        let _ = app.package_action(Action::GroupValue("hout".into()));
        let view = app.collab.views.view.clone().unwrap();
        assert!(app.view_rules_taking(&view).is_empty());
        let _ = app.package_action(Action::GroupSteel);
        // into the package, once
        let _ = app.package_action(Action::GroupAdd);
        let _ = app.package_action(Action::GroupAdd);
        assert_eq!(app.work_packages.packages[0].members.len(), 1);
        // off again
        let _ = app.package_action(Action::GroupShow);
        assert!(app.collab.views.view.is_none());
        // kept as a view of the rule set, once by its name
        app.collab.rule_set = 0;
        let _ = app.package_action(Action::GroupKeep);
        let _ = app.package_action(Action::GroupKeep);
        let views = &app.collab.rules().unwrap().views;
        assert_eq!(views.iter().filter(|v| v.name == "Staalconstructie").count(), 1);
        // its quantities by type, to buy it by
        let _ = app.package_action(Action::Quantities);
        let table = app.schedules.iter().find(|s| s.name.starts_with("Staalconstructie")).expect("the quantities");
        assert_eq!(table.rows.last().map(|r| r.elements.clone()), Some(vec![1]));
    }

    #[test]
    fn review_delivery_across_models_and_switch_only_the_linked_parts() {
        let folder = std::env::temp_dir().join("package-test");
        let a = folder.join("design.ifc");
        let b = folder.join("supplier.ifc");
        let mut app = App::default();
        app.set_model(delivery(&a, false));
        let _ = app.collab_update(Event::Tab(Tab::Packages));
        let _ = app.package_action(Action::Name("Staal".into()));
        let _ = app.package_action(Action::Create);
        let _ = app.package_action(Action::Steel(true));
        assert_eq!(app.collab.packages.candidates, [1]);
        assert!(app.work_packages.packages[0].members.is_empty());
        app.collab_select([1, 2]);
        let _ = app.package_action(Action::AddSelection);
        app.collab_select([1]);
        let _ = app.package_action(Action::Supersede);
        app.add_model(delivery(&b, false));
        let new = app
            .model
            .as_ref()
            .unwrap()
            .element_with_key(ElementKey {
                model: 1,
                source: 1,
            })
            .unwrap();
        assert_eq!(app.collab.packages.candidates, [new]);
        assert_eq!(app.work_packages.packages[0].members.len(), 2);
        let _ = app.package_action(Action::Preview(new));
        assert_eq!(app.sel.items(), &[Pickable::Element(new)]);
        let _ = app.package_action(Action::Confirm(new));
        let _ = app.package_action(Action::Confirm(new));
        let _ = app.package_action(Action::Replace);
        assert_eq!(app.collab.packages.hidden, HashSet::from([new]));
        let _ = app.package_action(Action::Status(Stage::Final));
        assert_eq!(app.collab.packages.hidden, HashSet::from([1]));
        assert_eq!(app.work_packages.packages[0].members.len(), 3);
        let units = app.explode_index.as_ref().unwrap();
        for (id, hidden) in [(1, true), (2, false), (new, false)] {
            assert_eq!(
                app.units[units.element_unit(id).unwrap()][3] as u8 & crate::units::UNIT_HIDDEN
                    != 0,
                hidden
            );
        }
        let project = Project::read(&app.project_now(&folder).write()).unwrap();
        let mut again = App::default();
        again.set_model(delivery(&a, false));
        again.add_model(delivery(&b, true));
        again.project_opening = Some(Opening {
            project,
            folder,
            missing: vec![],
        });
        again.settle_project();
        assert_eq!(again.work_packages, app.work_packages);
        assert_eq!(again.collab.packages.hidden, HashSet::from([1]));
        let fresh = again
            .model
            .as_ref()
            .unwrap()
            .element_with_key(ElementKey {
                model: 1,
                source: 2,
            })
            .unwrap();
        assert_eq!(again.collab.packages.candidates, [fresh]);
        let _ = again.package_action(Action::Status(Stage::Review));
        assert_eq!(again.collab.packages.hidden, HashSet::from([new]));
    }
}

pub mod timing {
    #![allow(dead_code)]
    use crate::app::{App, Message};
    use crate::model::Model;
    use std::path::PathBuf;
    use std::sync::Arc;
    use web_time::Instant;


    /// Where the time goes when models are added one after the other (`O3V_MODELS_DIR`: a folder
    /// of IFC files; skipped without it): `cargo test --lib timing -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads a folder of models"]
    fn adding_models_one_after_the_other() {
        let Some(dir) = std::env::var_os("O3V_MODELS_DIR").map(PathBuf::from) else { return };
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().filter_map(|e| Some(e.ok()?.path())).filter(|p| p.to_string_lossy().ends_with("-IFC4.ifc")).collect();
        files.sort();
        files.truncate(std::env::var("O3V_MODELS").ok().and_then(|n| n.parse().ok()).unwrap_or(10));
        let mut app = App::default();
        let mut total = std::time::Duration::ZERO;
        for file in &files {
            let t = Instant::now();
            let model = Arc::new(crate::loaders::load(file).unwrap());
            let read = t.elapsed();
            let mut sources: Vec<Arc<Model>> = app.models.iter().map(|e| e.model.clone()).collect();
            if sources.is_empty() {
                sources.extend(app.model.clone());
            }
            sources.push(model.clone());
            let t = Instant::now();
            let combined = Model::combine(&sources);
            let combine = t.elapsed();
            let t = Instant::now();
            let _ = crate::explode::ExplodeIndex::new(&combined);
            let index = t.elapsed();
            let t = Instant::now();
            app.add_model(model);
            let add = t.elapsed();
            total += read + add;
            eprintln!("{:>5.2} read {:>5.2} combine {:>5.2} explode index {:>5.2} add_model (all)  {} triangles  {}", read.as_secs_f32(), combine.as_secs_f32(), index.as_secs_f32(), add.as_secs_f32(), combined.triangle_count(), file.file_name().unwrap().to_string_lossy());
        }
        // the same files added at once: read one after the other, the scene built once
        let mut at_once = App::default();
        let t = Instant::now();
        let sources: Vec<crate::loaders::Source> = files.iter().cloned().map(crate::loaders::Source::File).collect();
        let mut message = Some(Message::AddSeveral(sources[1..].to_vec()));
        at_once.set_model(Arc::new(crate::loaders::load(&files[0]).unwrap()));
        let _ = at_once.update(message.take().unwrap());
        while at_once.adding_model {
            let next = at_once.loading_stack.0.last().cloned().unwrap();
            let crate::loaders::Source::File(path) = next else { break };
            let _ = at_once.update(Message::Loaded(crate::loaders::load(&path).map(Arc::new)));
        }
        eprintln!("one after the other: {:.1} s; at once: {:.1} s, {} models, {} triangles", total.as_secs_f32(), t.elapsed().as_secs_f32(), at_once.models.len(), at_once.model.as_ref().map_or(0, |m| m.triangle_count()));
        assert_eq!(at_once.models.len(), files.len());
        assert_eq!(at_once.model.as_ref().map(|m| m.triangle_count()), app.model.as_ref().map(|m| m.triangle_count()));
    }
}

/// Checks and clash runs from their start to what they leave, and what ends them in between.
pub mod checks {
    use super::panel::two_blocks;
    use crate::app::App;
    use openaec_ui::Language;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use suite_validator::panel::*;
    use suite_validator::ShapeChecksExt;
    use bim_validator_core::ValidationStatus;
    use glam::Vec3;

    fn project() -> App {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        app.collab.refresh();
        app
    }

    #[test]
    fn a_late_clash_run_cannot_attach_to_a_replacement_model() {
        let mut app = project();
        let _ = app.collab_update(Event::Clash);
        let run = app.collab.run;
        assert!(app.collab.clashing);
        app.set_model(Arc::new(two_blocks()));
        assert_ne!(app.collab.run, run);
        assert!(app.collab.cancel.load(Ordering::Relaxed));
        assert!(!app.collab.running && !app.collab.clashing);
    }

    #[test]
    fn checks_start_with_a_custom_rule_alone() {
        let mut app = project();
        assert_eq!(app.collab.tab, Tab::Checks);
        for event in [Event::ModelChecks(false), Event::AddInfoRule, Event::Check] {
            let _ = app.collab_update(event);
        }
        assert!(!app.collab.running && app.collab.notice.is_some());
        // the rule is finished in the pop-up of one's own checks; closed, that check is ticked
        let _ = app.collab_update(Event::ShowAdvanced(true));
        let _ = app.collab_update(Event::InfoRuleField(0, 3, "FireRating".into()));
        let _ = app.collab_update(Event::ShowAdvanced(false));
        let _ = app.collab_update(Event::Check);
        assert!(app.collab.checking && app.collab.notice.is_none());
        let run = app.collab.run;
        let _ = app.collab_update(Event::Check);
        assert_eq!(app.collab.run, run);
        let _ = app.collab_update(Event::Cancel);
        assert!(app.collab.cancel.load(Ordering::Relaxed));
        assert!(!app.collab.running && !app.collab.checking);
        let _ = app.collab_update(Event::Checked(run, vec![Checked {
            model: 0, name: "old.ifc".into(), report: Err("cancelled".into()),
        }]));
        assert!(app.collab.checked.is_empty());
    }

    #[test]
    fn a_model_left_out_takes_its_results_along_and_brings_them_back() {
        let mut app = project();
        // alone it is always checked
        let _ = app.collab_update(Event::CheckModel(0, false));
        assert!(app.checks_model(0));
        let mut steel = two_blocks();
        steel.path = "steel.ifc".into();
        app.models.push(crate::app::ModelEntry::new(Arc::new(steel), 1));
        assert!(!app.checks_model(0) && app.checks_model(1));
        let _ = app.collab_update(Event::CheckModel(0, true));
        app.collab.checked = (0..2).map(|model| Checked { model, name: format!("{model}.ifc"), report: Err("x".into()) }).collect();
        let places = |app: &App| app.collab.checked.iter().map(|c| c.model).collect::<Vec<_>>();
        let _ = app.collab_update(Event::CheckModel(0, false));
        assert_eq!(places(&app), [1]);
        let _ = app.collab_update(Event::CheckModel(0, true));
        assert_eq!(places(&app), [0, 1]);
    }

    #[test]
    fn own_checks_are_kept_or_dropped_and_every_tick_comes_off() {
        let mut app = project();
        // closed with the cross: nothing kept, nothing ticked
        for event in [Event::ShowAdvanced(true), Event::Rooms(true), Event::DropAdvanced] {
            let _ = app.collab_update(event);
        }
        assert!(!app.collab.show_advanced && !app.collab.custom_rules().unwrap().rooms.on);
        assert_eq!(app.collab.check_set_places(), [0]);
        // kept: ticked with the others, and it can be unticked, as can the last one
        for event in [Event::ShowAdvanced(true), Event::Rooms(true), Event::ShowAdvanced(false)] {
            let _ = app.collab_update(event);
        }
        let own = app.collab.custom_set.unwrap();
        assert_eq!(app.collab.check_set_places(), [0, own]);
        let _ = app.collab_update(Event::CheckSet(own, false));
        assert_eq!(app.collab.check_set_places(), [0]);
        let _ = app.collab_update(Event::CheckSet(0, false));
        assert!(app.collab.check_set_places().is_empty());
    }

    #[test]
    fn issues_of_the_same_findings_are_made_once() {
        let mut app = project();
        let mut report = partial_report("no file", "IFC4", Language::English);
        report.specifications[0].status = ValidationStatus::Failed;
        app.collab.checked = vec![Checked { model: 0, name: "house.ifc".into(), report: Ok(Arc::new(report)) }];
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!((app.collab.issues.topics.len(), app.collab.tab), (1, Tab::Issues));
        // again: none made, and the checks stay in view
        app.collab.tab = Tab::Checks;
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!((app.collab.issues.topics.len(), app.collab.tab), (1, Tab::Checks));
        // the first one closed while the rule still fails: a new one
        app.collab.issues.topics[0].status = "Closed".into();
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!(app.collab.issues.topics.len(), 2);
    }

    #[test]
    fn an_issue_of_a_check_is_the_same_issue_whatever_it_is_called_and_whoever_makes_it() {
        let checked = |app: &mut App| {
            let mut report = partial_report("no file", "IFC4", Language::English);
            report.specifications[0].status = ValidationStatus::Failed;
            app.collab.checked = vec![Checked { model: 0, name: "house.ifc".into(), report: Ok(Arc::new(report)) }];
        };
        let mut app = project();
        checked(&mut app);
        let _ = app.collab_update(Event::IssuesFromChecks);
        let guid = app.collab.issues.topics[0].guid.clone();
        // given another title, then checked again: still the one issue
        app.collab.issues.topics[0].title = "Fire rating of the walls".into();
        checked(&mut app);
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!(app.collab.issues.topics.len(), 1);
        // someone else makes it of the same check: it has the same identifier, so the two are
        // one issue where their issues come together
        let mut other = project();
        checked(&mut other);
        let _ = other.collab_update(Event::IssuesFromChecks);
        assert_eq!(other.collab.issues.topics[0].guid, guid);
        // closed while the rule still fails: the next one is an issue of its own
        app.collab.issues.topics[0].status = "Closed".into();
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!(app.collab.issues.topics.len(), 2);
        assert_ne!(app.collab.issues.topics[1].guid, guid);
        // and that one too is made once
        app.collab.issues.topics[1].title = "Again".into();
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!(app.collab.issues.topics.len(), 2);
    }

    #[test]
    fn an_issue_holds_a_rule_one_element_or_a_rule_on_a_storey() {
        use crate::app::kinds::validator::state::IssuesPer;
        let finding = |id: u32, storey: Option<&str>| bim_validator_core::Finding {
            express_id: id,
            global_id: Some(format!("guid-{id}")),
            entity_type: "IfcWall".into(),
            facet: String::new(),
            status: ValidationStatus::Failed,
            reason: "no fire rating".into(),
            comparison: None,
            name: Some(format!("Wall {id}")),
            storey: storey.map(str::to_string),
        };
        let made = |per: IssuesPer| {
            let mut app = project();
            let mut report = partial_report("no file", "IFC4", Language::English);
            report.specifications[0].status = ValidationStatus::Failed;
            report.specifications[0].findings = vec![finding(1, Some("Ground")), finding(2, Some("Ground")), finding(3, Some("First")), finding(4, None)];
            report.specifications[0].failed_count = 4;
            app.collab.checked = vec![Checked { model: 0, name: "house.ifc".into(), report: Ok(Arc::new(report)) }];
            let _ = app.collab_update(Event::IssuesPer(per));
            let _ = app.collab_update(Event::IssuesFromChecks);
            app.collab.issues.topics.iter().map(|t| (t.title.clone(), t.viewpoints[0].selection.len())).collect::<Vec<_>>()
        };
        // as it was: the rule, with all four
        let rule = made(IssuesPer::Rule);
        assert_eq!((rule.len(), rule[0].1), (1, 4), "{rule:?}");
        // one for each element, named after it
        let each = made(IssuesPer::Finding);
        assert_eq!(each.len(), 4, "{each:?}");
        assert!(each.iter().all(|(_, picked)| *picked == 1) && each[0].0.ends_with("· Wall 1 (IfcWall)"), "{each:?}");
        // one for each storey, and one for what is on none
        let storeys = made(IssuesPer::RuleStorey);
        assert_eq!(storeys.iter().map(|(title, picked)| (title.rsplit("· ").next().unwrap(), *picked)).collect::<Vec<_>>(), [("Ground", 2), ("First", 1), ("no storey", 1)], "{storeys:?}");
    }

    #[test]
    fn a_finding_gets_a_box_with_room_around_it_and_the_camera_on_that_box() {
        let mut app = project();
        let full = app.fitted(app.camera).distance;
        let _ = app.collab_update(Event::Finding(0, 2));
        let cut = app.collab.clash_cut.expect("the finding's own box");
        assert!(app.section_on && app.section == Some(cut));
        let element = app.selection_bounds().unwrap();
        // room around the element on every side, not just the element
        assert!(cut.contains(Vec3::from_array(element.min) - Vec3::splat(0.4)));
        assert!(cut.contains(Vec3::from_array(element.max) + Vec3::splat(0.4)));
        let close = app.anim.unwrap().1.distance;
        assert!(close < full);
        // isolated or not, the box stays in frame
        let _ = app.collab_update(Event::Isolate(true));
        assert_eq!(app.anim.unwrap().1.distance, close);
        let _ = app.collab_update(Event::Isolate(false));
        assert_eq!(app.anim.unwrap().1.distance, close);
        // only zooming in: the box gone, and the next finding closes on it without one
        let _ = app.collab_update(Event::OnClick(OnClick::Zoom));
        assert!(!app.section_on && app.collab.clash_cut.is_none());
        let _ = app.collab_update(Event::Finding(0, 2));
        assert!(!app.section_on);
        assert_eq!(app.anim.unwrap().1.distance, close);
    }

    #[test]
    fn file_errors_keep_geometry_checks_but_never_give_a_quality_score() {
        let mut app = project();
        let _ = app.collab_update(Event::Check);
        let run = app.collab.run;
        let _ = app.collab_update(Event::Checked(run, vec![Checked {
            model: 0, name: "house.ifc".into(), report: Err("Invalid entity #22".into()),
        }]));
        let report = app.collab.checked[0].report.as_ref().unwrap();
        assert_eq!(report.status, ValidationStatus::NotCheckable);
        assert_eq!(report.specifications[0].reasons, ["Invalid entity #22"]);
        assert!(report.specifications.iter().any(|s| s.identifier.as_deref() == Some("GEO-LOOSE")));
        assert!(quality_score(report.specifications.iter()).is_none());
    }

    #[test]
    fn cancelling_a_pdf_drops_the_job_and_restores_the_view() {
        let mut app = project();
        let original = app.camera;
        let _ = app.collab_update(Event::ExportTo(Report::Pdf, Some("cancelled.pdf".into())));
        assert!(app.collab.report_job.is_some());
        app.camera.distance *= 2.0;
        let _ = app.collab_update(Event::Cancel);
        assert!(app.collab.report_job.is_none() && !app.collab.running);
        assert_eq!(app.camera.distance, original.distance);
    }

    #[test]
    fn failed_files_are_reported_instead_of_skipped() {
        let mut app = project();
        let _ = app.collab_update(Event::ModelChecks(false));
        let rules = app.collab.rules().unwrap().clone();
        let mut files = vec![Checked { model: 0, name: "broken.ifc".into(), report: Err("unexpected record".into()) }];
        app.prepare_check_results(&mut files, &rules);
        app.collab.checked = files;
        for kind in [Report::Csv, Report::Json, Report::Html] {
            let text = app.collab_text_report(kind, Language::Dutch);
            assert!(text.contains("broken.ifc") && text.contains("unexpected record"));
        }
    }

    #[test]
    fn results_belong_to_the_checked_models_and_rules() {
        let mut app = project();
        let _ = app.collab_update(Event::Check);
        let run = app.collab.run;
        let _ = app.collab_update(Event::Checked(run, vec![]));
        assert!(!app.collab.checked.is_empty());
        assert!(!app.collab.show_check_settings && !app.collab.checking);
        let _ = app.collab_update(Event::ShowCheckSettings(true));
        assert!(!app.collab.checked.is_empty());
        let _ = app.collab_update(Event::Ils(true));
        assert!(app.collab.checked.is_empty());
        let _ = app.collab_update(Event::Check);
        let run = app.collab.run;
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Checked(run, vec![]));
        assert!(!app.collab.running && app.collab.checked.is_empty());
    }

    #[test]
    fn an_own_rules_class_and_property_are_picked_from_lists() {
        use crate::collab::bsdd::{Class, Property};
        let mut app = project();
        for event in [Event::ShowAdvanced(true), Event::AddInfoRule, Event::InfoPick(Some((0, 1)))] {
            let _ = app.collab_update(event);
        }
        // the model's classes counted; bSDD only when asked for, then once
        assert_eq!(app.collab.info_pick, Some((0, 1)));
        assert_eq!(app.collab.info_classes, [("IfcPipeSegment".to_string(), 1), ("IfcWall".to_string(), 1)]);
        assert!(app.collab.bsdd_asking.is_empty());
        let _ = app.collab_update(Event::InfoBsdd);
        assert!(app.collab.info_bsdd && app.collab.bsdd_asking.contains(""));
        let _ = app.collab_update(Event::BsddClasses(Ok(vec![Class { code: "IfcWall".into(), name: "Wall".into() }])));
        assert!(app.collab.bsdd_asking.is_empty() && matches!(app.collab.bsdd_classes, Some(Ok(_))));
        let _ = app.collab_update(Event::InfoSearch("pipe".into()));
        let _ = app.collab_update(Event::InfoClass(0, " IfcPipeSegment ".into()));
        assert_eq!(app.collab.info_pick, None);
        // a class picked asks nothing: its set and property pickers ask when they open
        assert!(app.collab.info_search.is_empty() && app.collab.bsdd_asking.is_empty());
        let rule = || app.collab.custom_rules().unwrap().info_rules[0].clone();
        assert_eq!(rule().class, "IfcPipeSegment");
        let p = Property { set: "Pset_PipeSegmentTypeCommon".into(), code: "NominalDiameter".into(), name: "Nominal Diameter".into() };
        let _ = app.collab_update(Event::BsddProperties("ifcpipesegment".into(), Ok(vec![p.clone()])));
        let _ = app.collab_update(Event::InfoPick(Some((0, 3))));
        // known already: not asked again
        assert!(app.collab.bsdd_asking.is_empty());
        let _ = app.collab_update(Event::InfoProperty(0, p));
        let rule = app.collab.custom_rules().unwrap().info_rules[0].clone();
        assert_eq!((rule.set.as_str(), rule.property.as_str(), rule.name.as_str()), ("Pset_PipeSegmentTypeCommon", "NominalDiameter", "IfcPipeSegment · Nominal Diameter"));
        // a property typed keeps the rule's set
        let _ = app.collab_update(Event::InfoProperty(0, Property { set: String::new(), code: "Diameter".into(), name: String::new() }));
        let rule = app.collab.custom_rules().unwrap().info_rules[0].clone();
        assert_eq!((rule.set.as_str(), rule.property.as_str()), ("Pset_PipeSegmentTypeCommon", "Diameter"));
        let _ = app.collab_update(Event::InfoPick(Some((0, 1))));
        let _ = app.collab_update(Event::RemoveInfoRule(0));
        assert_eq!(app.collab.info_pick, None);
    }
}
