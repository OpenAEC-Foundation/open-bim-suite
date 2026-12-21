use super::*;
use crate::model::Layer;

/// Two boxes as elements 1 and 2 of one layer, the second sunk into the first.
pub(crate) fn two_blocks() -> Model {
    let mut layer = Layer { name: "Walls".into(), color: [0.8; 3], positions: Vec::new(), normals: Vec::new(), colors: None, indices: Vec::new(), elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None };
    for (id, lo, hi) in [(1u64, [0.0f32, 0.0, 0.0], [4.0f32, 0.2, 3.0]), (2, [1.0, -1.0, 1.0], [1.3, 1.0, 1.3])] {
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

#[test]
fn finding_frames_the_building_from_a_visible_side() {
    let mut app = App::default();
    app.set_model(Arc::new(two_blocks()));
    let model = app.model.clone().unwrap();
    let before = app.fitted(app.camera);
    let _ = app.collab_update(Event::Finding(0, 2));
    let (_, camera, _) = app.anim.expect("finding starts a camera move");
    assert_eq!(camera.target, before.target);
    assert_eq!(camera.distance, before.distance);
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
fn two_versions_tell_what_was_added_removed_and_changed() {
    let old = two_blocks();
    // the new version: the pipe renamed and moved, the wall as it was, and a third element
    let mut new = two_blocks();
    new.path = PathBuf::from("house-2.ifc");
    let renamed = new.props[&2].replace("\"E2\"", "\"E2 moved\"");
    new.props.insert(2, renamed);
    for p in new.layers[0].positions.chunks_exact_mut(3).skip(8) {
        p[0] += 0.5;
    }
    new.props.insert(3, "{\"IfcType\":\"IfcSlab\",\"Name\":\"E3\",\"GlobalId\":\"guid-3\"}".into());
    new.props.insert(1, "{\"IfcType\":\"IfcWall\",\"Name\":\"E1\",\"GlobalId\":\"guid-1\",\"ExpressId\":\"99\"}".into());
    let both = Model::combine(&[Arc::new(old), Arc::new(new)]);
    let c = compare_models(&both, 0, 1);
    assert_eq!((c.added.len(), c.removed.len(), c.counts), (1, 0, (2, 3)), "{c:?}");
    assert_eq!(c.added[0].1, "E3 (IfcSlab)");
    // the pipe changed in name and place; the wall's new express id is no change
    assert_eq!(c.changed.len(), 1, "{c:?}");
    assert!(c.changed[0].2.contains("geometry") && c.changed[0].2.contains("Name"), "{c:?}");
}

fn row(rule: &str, a: u64, b: u64, at: [f32; 3]) -> ClashRow {
    ClashRow { rule: rule.into(), a, b, a_name: format!("E{a}"), b_name: format!("E{b}"), kind: Kind::Crossing, at, distance: 0.01, decision: Decision::Open, group: 0, copy: false, key: String::new(), assigned: String::new(), note: String::new(), fresh: false, reach: Reach::Partly, severity: Default::default() }
}

#[test]
fn a_bcf_from_another_party_is_taken_in_with_the_issues_here_and_one_is_sent_back() {
    let dir = std::env::temp_dir().join(format!("o3v-bcf-exchange-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::default();
    app.collab.author = "an".into();
    // two issues of our own
    let mut ours = Issues::new();
    let mut duct = Topic::new("Duct through beam", "an");
    duct.creation_date = "2026-11-01T09:00:00Z".into();
    duct.modified_date = duct.creation_date.clone();
    let mut door = Topic::new("Door too narrow", "an");
    door.status = "Closed".into();
    ours.topics = vec![duct.clone(), door];
    std::fs::write(dir.join("ours.bcf"), ours.write().unwrap()).unwrap();
    let _ = app.collab_handle(Event::Opened(File::Bcf, Some(dir.join("ours.bcf"))));
    assert_eq!((app.collab.issues.topics.len(), app.collab.exchanges.len()), (2, 1));
    // the installer answers the duct and sends an issue of its own
    let mut reply = duct.clone();
    reply.status = "Resolved".into();
    reply.comment("Moved 150 mm down", "bo", None);
    let mut theirs = Issues::new();
    theirs.topics = vec![reply, Topic::new("Sprinkler under duct", "bo")];
    std::fs::write(dir.join("from-installer.bcf"), theirs.write().unwrap()).unwrap();
    let _ = app.collab_handle(Event::Opened(File::Bcf, Some(dir.join("from-installer.bcf"))));
    assert_eq!(app.collab.issues.topics.len(), 3, "taken in with ours, not in their place");
    let taken = &app.collab.exchanges[0];
    assert_eq!((taken.incoming, taken.file.as_str(), taken.party.as_str(), taken.issues, taken.added, taken.updated), (true, "from-installer.bcf", "bo", 2, 1, 1));
    assert_eq!(app.collab.issues.topics[0].status, "Resolved");
    assert!(app.collab.issues_changed);
    // and the open issues go back to them
    app.collab.party = "Installer".into();
    let _ = app.collab_handle(Event::SendTo(Some(dir.join("to-installer.bcf"))));
    let sent = Issues::read(&std::fs::read(dir.join("to-installer.bcf")).unwrap()).unwrap();
    assert_eq!(sent.topics.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Sprinkler under duct"], "the open ones only");
    let out = &app.collab.exchanges[0];
    assert_eq!((out.incoming, out.party.as_str(), out.issues), (false, "Installer", 1));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ifczip_runs_the_same_ids_specifications_as_the_uncompressed_model() {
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
    let check = |path: &std::path::Path| {
        let mut app = App::default();
        app.set_model(Arc::new(crate::loaders::load(path).unwrap()));
        let out = dir.join("result.json");
        app.collab_check_to(Some("basic"), Some(&ids), &out, None).unwrap();
        let data: serde_json::Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
        data[0]["report"]["specifications"].as_array().unwrap().iter()
            .filter(|s| s["source"] == "ids").cloned().collect::<Vec<_>>()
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
    assert!(app.collab_check_to(None, None, &dir.join("check.txt"), None).is_err());
    assert!(app.collab_check_to(Some("no such set"), None, &dir.join("check.json"), None).unwrap_err().contains("Basic check"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clashes_group_by_the_element_they_share_or_by_where_they_are() {
    // a duct (9) through three beams, a pipe (7) through one of them, and another test
    let found = vec![row("S×I", 1, 9, [0.0; 3]), row("S×I", 7, 2, [40.0, 0.0, 0.0]), row("other", 1, 9, [0.0; 3]), row("S×I", 2, 9, [1.0, 0.0, 0.0]), row("S×I", 3, 9, [2.0, 0.0, 0.0])];
    let mut rows = found.clone();
    group_clashes(&mut rows, Grouping::Element);
    let seen: Vec<(&str, u64, u64, usize)> = rows.iter().map(|r| (r.rule.as_str(), r.a, r.b, r.group)).collect();
    // the duct's three clashes together, then the pipe's (its beam clashes twice, the pipe once,
    // but the duct took that beam's other clash), each test apart, in their order
    assert_eq!(seen, [("S×I", 1, 9, 0), ("S×I", 2, 9, 0), ("S×I", 3, 9, 0), ("S×I", 7, 2, 1), ("other", 1, 9, 2)]);
    let title = group_title(&rows[..3].iter().collect::<Vec<_>>());
    assert_eq!(title, "E9");
    // by place: the three near each other, the one far away apart
    let mut rows = found.clone();
    group_clashes(&mut rows, Grouping::Place);
    assert_eq!(rows.iter().map(|r| r.group).collect::<Vec<_>>(), [0, 0, 0, 1, 2]);
    // not grouped: each on its own, the tests still together
    let mut rows = found;
    group_clashes(&mut rows, Grouping::Off);
    assert_eq!(rows.iter().map(|r| (r.a, r.group)).collect::<Vec<_>>(), [(1, 0), (7, 1), (2, 2), (3, 3), (1, 4)]);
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
    assert!(section.max.x - section.min.x < 2.0, "around the block, not along the 4 m wall: {section:?}");
    assert!([section.min.x, section.max.x].contains(&1.15) || [section.min.y, section.max.y].contains(&0.1), "its side towards the camera through the clash: {section:?}");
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
    let restored = app.section.unwrap();
    assert!(app.section_on && restored.min.abs_diff_eq(section.min, 0.0001) && restored.max.abs_diff_eq(section.max, 0.0001));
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
    assert!(app.section_on && section.max.x - section.min.x < 2.0, "{section:?}");
}

#[test]
fn a_horizontal_clash_cuts_at_the_contact_elevation() {
    let mut layers: Vec<_> = two_blocks().layers.iter().cloned().collect();
    for vertex in layers[0].positions.chunks_exact_mut(3) {
        vertex[2] *= 0.1;
    }
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("floor.ifc"), "IFC", layers)));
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
    use crate::app::inform::{Event as I, CLASS};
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
}

#[test]
fn the_report_holds_the_clashes_as_pdf_and_as_a_workbook() {
    let mut app = App::default();
    app.set_model(Arc::new(two_blocks()));
    let model = app.model.clone().unwrap();
    let models = vec![("house.ifc".to_string(), 0..1)];
    app.collab.clashes = run_clashes(&model, &models, &[ClashRule { name: "all".into(), ..ClashRule::default() }], &AtomicBool::new(false));
    group_clashes(&mut app.collab.clashes, Grouping::Element);
    use crate::app::reports::Scope;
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
    let pdf = crate::export::report::report_pdf(&cover, &app.report_title(Scope::All, Language::English), &app.report_date(), &blocks);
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
fn a_sign_behind_a_wall_is_out_of_sight() {
    // a room of 8 × 6 m; a wall across it at x = 4; a sign at x = 7 on the far side wall
    let mut layer = Layer { name: "L".into(), color: [0.8; 3], positions: Vec::new(), normals: Vec::new(), colors: None, indices: Vec::new(), elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None };
    let boxes: [(u64, &str, &str, [f32; 3], [f32; 3]); 3] = [(1, "IfcSpace", "0.01", [0.0, 0.0, 0.0], [8.0, 6.0, 3.0]), (2, "IfcWall", "Wand", [4.0, 0.0, 0.0], [4.1, 6.0, 3.0]), (3, "IfcBuildingElementProxy", "Vluchtwegbord", [7.9, 2.8, 2.2], [7.95, 3.2, 2.4])];
    for (id, class, name, lo, hi) in boxes {
        let first = layer.indices.len() as u32;
        let base = (layer.positions.len() / 3) as u32;
        for i in 0..8 {
            layer.positions.extend([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
            layer.normals.extend([0.0, 0.0, 1.0]);
        }
        for q in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
            layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i: u32| base + i));
        }
        layer.elements.push((id, first, layer.indices.len() as u32 - first));
        layer.props.push((id, format!("{{\"IfcType\":\"{class}\",\"Name\":\"{name}\",\"GlobalId\":\"g{id}\"}}")));
    }
    let model = Model::new(PathBuf::from("room.ifc"), "IFC", vec![layer]);
    let models = vec![("room.ifc".to_string(), 0..1)];
    let rule = ClashRule { name: "signs".into(), kind: ClashKind::Sight, sight_names: "*exit*, *vlucht*".into(), sight_blocked_pct: 40.0, ..ClashRule::default() };
    let found = run_clashes(&model, &models, std::slice::from_ref(&rule), &AtomicBool::new(false));
    // from the half of the room before the wall the sign is not seen
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].a, found[0].b, found[0].kind), (3, 2, Kind::Hidden));
    assert!((found[0].distance - 0.5).abs() < 0.01, "{}", found[0].distance);
    // half may be without sight of it: then it passes; and without the wall too
    let lenient = ClashRule { sight_blocked_pct: 60.0, ..rule.clone() };
    assert!(run_clashes(&model, &models, &[lenient], &AtomicBool::new(false)).is_empty());
}

#[test]
fn a_frame_test_finds_the_steel_missing_around_windows_and_doors() {
    // a sandwich wall along x with a window (posts and a lintel, no sill) and a door (nothing
    // around it); a window in a brick wall is not tested
    let mut layer = Layer { name: "L".into(), color: [0.8; 3], positions: Vec::new(), normals: Vec::new(), colors: None, indices: Vec::new(), elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None };
    let boxes: [(u64, &str, &str, [f32; 3], [f32; 3]); 8] = [
        (1, "IfcWall", "Sandwichpaneel 120", [0.0, 0.0, 0.0], [6.0, 0.135, 3.0]),
        (2, "IfcWindow", "Raam", [1.0, 0.03, 1.0], [1.9, 0.1, 2.8]),
        (3, "IfcColumn", "Stijl", [0.9, -0.12, 0.0], [0.96, 0.0, 3.0]),
        (4, "IfcColumn", "Stijl", [1.94, -0.12, 0.0], [2.0, 0.0, 3.0]),
        (5, "IfcBeam", "Latei", [0.9, -0.1, 2.8], [2.0, 0.0, 2.88]),
        (6, "IfcDoor", "Deur", [3.0, 0.03, 0.0], [4.0, 0.1, 2.4]),
        (7, "IfcWall", "Metselwerk", [0.0, 10.0, 0.0], [6.0, 10.2, 3.0]),
        (8, "IfcWindow", "Raam", [1.0, 10.05, 1.0], [1.9, 10.15, 2.8]),
    ];
    for (id, class, name, lo, hi) in boxes {
        let first = layer.indices.len() as u32;
        let base = (layer.positions.len() / 3) as u32;
        for i in 0..8 {
            layer.positions.extend([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
            layer.normals.extend([0.0, 0.0, 1.0]);
        }
        for q in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
            layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i: u32| base + i));
        }
        layer.elements.push((id, first, layer.indices.len() as u32 - first));
        layer.props.push((id, format!("{{\"IfcType\":\"{class}\",\"Name\":\"{name}\",\"GlobalId\":\"g{id}\"}}")));
    }
    let model = Model::new(PathBuf::from("frames.ifc"), "IFC", vec![layer]);
    let models = vec![("frames.ifc".to_string(), 0..1)];
    let rule = ClashRule {
        name: "frames".into(),
        kind: ClashKind::Frame,
        a: Selector { classes: vec!["IfcWindow*".into(), "IfcDoor*".into()], ..Selector::default() },
        b: Selector { classes: vec!["IfcBeam*".into(), "IfcColumn*".into()], ..Selector::default() },
        frame_reach_mm: 250.0,
        frame_walls: "*sandwich*".into(),
        ..ClashRule::default()
    };
    let mut found = run_clashes(&model, &models, std::slice::from_ref(&rule), &AtomicBool::new(false));
    found.sort_by_key(|c| c.a);
    use crate::collab::frame::{BOTTOM, LEFT, RIGHT, TOP};
    assert_eq!(found.iter().map(|c| (c.a, c.b, c.kind, c.distance as u8)).collect::<Vec<_>>(), [(2, 1, Kind::Unframed, BOTTOM), (6, 1, Kind::Unframed, LEFT | RIGHT | TOP)], "{found:?}");
    // all walls: the window in brickwork lacks everything
    let all = ClashRule { frame_walls: String::new(), ..rule };
    assert_eq!(run_clashes(&model, &models, &[all], &AtomicBool::new(false)).len(), 3);
}

#[test]
fn own_rules_are_checked_by_the_ids_check() {
    use crate::collab::rules::InfoRule;
    // two walls: one rated 60, one without a rating
    let ifc = [
        "ISO-10303-21;",
        "HEADER;",
        "FILE_SCHEMA(('IFC4'));",
        "ENDSEC;",
        "DATA;",
        "#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,$);",
        "#30=IFCWALL('0000000000000000000030',$,'Rated',$,$,$,$,$,.NOTDEFINED.);",
        "#31=IFCWALL('0000000000000000000031',$,'Bare',$,$,$,$,$,.NOTDEFINED.);",
        "#40=IFCPROPERTYSET('0000000000000000000040',$,'Pset_WallCommon',$,(#41));",
        "#41=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('60'),$);",
        "#42=IFCRELDEFINESBYPROPERTIES('0000000000000000000042',$,$,$,(#30),#40);",
        "ENDSEC;",
        "END-ISO-10303-21;",
    ]
    .join("\n");
    let mut set = RuleSet { name: "Project".into(), model_checks: false, ..RuleSet::default() };
    set.info_rules.push(InfoRule { class: "IfcWall".into(), set: "Pset_WallCommon".into(), property: "FireRating".into(), value: "6*".into(), ..InfoRule::default() });
    let folder = std::env::temp_dir().join(format!("o3v-own-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("walls.ifc");
    std::fs::write(&path, ifc).unwrap();
    let report = check_file(&path, &set, &AtomicBool::new(false)).unwrap();
    let spec = &report.specifications[0];
    assert_eq!((spec.applicable_count, spec.passed_count, spec.failed_count), (2, 1, 1), "{spec:?}");
    assert_eq!(spec.findings.iter().filter(|f| f.status == ValidationStatus::Failed).map(|f| f.express_id).collect::<Vec<_>>(), [31]);
    let _ = std::fs::remove_dir_all(&folder);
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
fn a_field_reads_from_flat_properties() {
    let props = r#"{"IfcType":"IfcWall","Name":"W \"1\"","GlobalId":"0LV8Pid0X3IA3jJLVDPidY"}"#;
    assert_eq!((field(props, "GlobalId"), field(props, "IfcType"), field(props, "Name"), field(props, "Tag")), (Some("0LV8Pid0X3IA3jJLVDPidY"), Some("IfcWall"), Some(r#"W \"1\""#), None));
}

#[test]
fn a_rule_finds_the_pipe_through_the_wall_by_class() {
    let model = two_blocks();
    let models = vec![("house.ifc".to_string(), 0..1)];
    let rule = |a: &[&str], b: &[&str]| ClashRule { name: "test".into(), a: Selector::classes(a), b: Selector::classes(b), ..ClashRule::default() };
    let found = run_clashes(&model, &models, &[rule(&["IfcWall*"], &["IfcPipe*"])], &AtomicBool::new(false));
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].a, found[0].b, found[0].kind, found[0].a_name.as_str()), (1, 2, Kind::Crossing, "E1 (IfcWall)"));
    // all against all: the pair once; walls against walls: nothing
    assert_eq!(run_clashes(&model, &models, &[rule(&[], &[])], &AtomicBool::new(false)).len(), 1);
    assert!(run_clashes(&model, &models, &[rule(&["IfcWall*"], &["IfcWall*"])], &AtomicBool::new(false)).is_empty());
    // only between models: in one model the test is as it was; with the wall and the pipe in
    // one of two models, they are left alone
    let between = ClashRule { between_models: true, ..rule(&[], &[]) };
    assert_eq!(run_clashes(&model, &models, std::slice::from_ref(&between), &AtomicBool::new(false)).len(), 1);
    let two = vec![("house.ifc".to_string(), 0..model.layers.len()), ("pipes.ifc".to_string(), model.layers.len()..model.layers.len() + 1)];
    assert!(run_clashes(&model, &two, &[between], &AtomicBool::new(false)).is_empty());
    assert_eq!(run_clashes(&model, &two, &[rule(&[], &[])], &AtomicBool::new(false)).len(), 1);
}

#[test]
fn the_selection_clashes_against_the_rest_and_a_side_is_chosen_from_the_model() {
    let mut app = App::default();
    app.set_model(Arc::new(two_blocks()));
    let _ = app.collab_update(Event::Tab(Tab::Clashes));
    // the sides: everything, the two groups, the layer and the two classes
    let labels: Vec<String> = app.collab.sides.iter().map(|s| s.to_string()).collect();
    assert_eq!(labels, ["Everything", "Structure", "Services", "Layer: Walls", "Class: IfcPipeSegment", "Class: IfcWall"]);
    let pipes = app.collab.sides[4].clone();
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
