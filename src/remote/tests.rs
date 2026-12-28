use super::*;
use crate::model::Layer;

#[test]
fn a_command_reads_its_flags_and_ids_with_one_function_each() {
    let a = json!({ "on": true, "off": false, "word": "true", "none": null, "elements": [3, 9], "one": 3 });
    assert_eq!(["on", "off", "word", "none", "missing"].map(|k| flag(&a, k)), [Some(true), Some(false), None, None, None]);
    let ids = |key: &str| modelled_ids(&a, key).map(|ids| ids.iter().map(|id| id.0).collect::<Vec<_>>());
    assert_eq!(ids("elements"), Ok(vec![3, 9]));
    assert_eq!((ids("none"), ids("missing")), (Ok(Vec::new()), Ok(Vec::new())));
    assert_eq!(ids("one"), Err("one: a list of ids".into()));
    for wrong in [json!("4"), json!(-1), json!(5.5), json!(null)] {
        assert_eq!(modelled_ids(&json!({ "elements": [3, wrong] }), "elements"), Err(format!("elements: {wrong} is no id of an element")));
    }
}

/// A 2 Ã— 1 Ã— 3 m box (element 7, closed) and a flat 1 Ã— 1 m sheet 4 m to the right (element 8).
fn app() -> App {
    let (x0, x1, y0, y1, z0, z1) = (0.0, 2.0, 0.0, 1.0, 0.0, 3.0);
    let mut positions = vec![
        x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1,
    ];
    let mut indices: Vec<u32> = vec![
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
    ];
    positions.extend_from_slice(&[6.0, 0.0, 0.0, 7.0, 0.0, 0.0, 7.0, 1.0, 0.0, 6.0, 1.0, 0.0]);
    indices.extend_from_slice(&[8, 9, 10, 8, 10, 11]);
    let normals = crate::model::smooth_normals(&positions, &indices);
    let layer = Layer {
        name: "Walls".into(),
        positions,
        normals,
        indices,
        elements: vec![(7, 0, 36), (8, 36, 6)],
        props: vec![
            (7, r#"{"category":"Walls","type":"Basic Wall 200","level":"Level 1"}"#.into()),
            (8, r#"{"category":"Floors","level":"Level 2"}"#.into()),
        ],
        ..Layer::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(PathBuf::from("test.rvt"), "Revit", vec![layer])));
    app
}

fn run(app: &mut App, cmd: &str, args: Value) -> Answer {
    let (call, rx) = RemoteCall::new(cmd, args);
    let _ = app.remote(call);
    rx.try_recv().expect("answered at once")
}

#[test]
fn every_file_a_command_names_is_held_to_the_work_folder() {
    let held = |path: &str, _: bool| if path.contains("..") { Err(format!("{path} lies outside")) } else { Ok(format!("work/{path}")) };
    let mut args = json!({ "action": "export", "path": "a.pdf", "folder": "out", "paths": ["b.ifc", "c.ifc"], "save_to": "", "name": "n.pdf" });
    choice::each_file("collab_export", &mut args, &held).unwrap();
    assert_eq!(args, json!({ "action": "export", "path": "work/a.pdf", "folder": "work/out", "paths": ["work/b.ifc", "work/c.ifc"], "save_to": "", "name": "n.pdf" }));
    for args in [json!({ "output": "../a.ifc" }), json!({ "paths": ["b.ifc", "../c.ifc"] })] {
        assert!(choice::each_file("collab_export", &mut args.clone(), &held).unwrap_err().contains("outside"));
    }
    assert_eq!(choice::each_file("collab_export", &mut Value::Null, &held), Ok(()));
}

/// A model of `count` boxes of their own in two layers, every third of them a door.
fn many(count: u64) -> Model {
    let layer = |name: &str, first: u64| {
        let mut layer = Layer { name: name.into(), ..Layer::default() };
        for id in (first..=count).step_by(2) {
            let (at, x) = (layer.positions.len() as u32 / 3, id as f32);
            layer.positions.extend_from_slice(&[x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x, 1.0, 2.0]);
            layer.normals.extend_from_slice(&[0.0, 0.0, 1.0].repeat(3));
            layer.elements.push((id, layer.indices.len() as u32, 3));
            layer.indices.extend_from_slice(&[at, at + 1, at + 2]);
            layer.props.push((id, json!({ "category": if id % 3 == 0 { "Doors" } else { "Walls" }, "name": format!("Element {id}") }).to_string()));
        }
        layer
    };
    Model::new(PathBuf::from("many.rvt"), "Revit", vec![layer("Odd", 1), layer("Even", 2)])
}

#[test]
fn a_page_of_what_is_found_costs_what_it_holds_and_not_the_whole_model_again() {
    let count = 5000;
    let mut app = App::default();
    app.set_model(Arc::new(many(count)));
    let looked = |app: &App| app.remote.found.lock().unwrap().looked_at;
    let read = |app: &mut App, asked: Value| {
        let mut all = Vec::new();
        loop {
            let mut a = asked.clone();
            (a["offset"], a["limit"], a["details"]) = (json!(all.len()), json!(500), json!(true));
            let page = run(app, "find_elements", a).unwrap();
            all.extend(page["elements"].as_array().unwrap().iter().cloned());
            assert_eq!(page["truncated"], all.len() < page["total"].as_u64().unwrap() as usize);
            if page["truncated"] == false {
                return all;
            }
        }
    };
    let all = read(&mut app, json!({ "shown": true }));
    // in the order of their ids, each once, with the box of its own triangles
    assert_eq!(all.iter().map(|e| e["id"].as_u64().unwrap()).collect::<Vec<_>>(), (1..=count).collect::<Vec<_>>());
    assert!(all.iter().all(|e| (e["bounds"]["min"][0].as_f64().unwrap() - e["id"].as_f64().unwrap()).abs() < 1e-3), "{}", all[0]);
    // ten pages: every element looked at once to find it, and once for where it is drawn
    assert_eq!(looked(&app), 2 * count as usize);
    // two clients that read something else in turn do not take it from each other
    for offset in [0, 100, 200] {
        assert_eq!(run(&mut app, "find_elements", json!({ "text": "element", "offset": offset, "limit": 100 })).unwrap()["elements"][0]["id"], json!(offset + 1));
        assert_eq!(run(&mut app, "find_elements", json!({ "where": { "category": "doors" }, "offset": offset, "limit": 100 })).unwrap()["elements"][0]["id"], json!(3 * (offset + 1)));
    }
    assert_eq!(looked(&app), 4 * count as usize);

    // a layer switched off between two pages: what is in sight is asked anew
    app.visible[1] = false;
    let odd = run(&mut app, "find_elements", json!({ "shown": true, "offset": 500, "limit": 100 })).unwrap();
    assert_eq!((&odd["total"], &odd["elements"][0]["id"]), (&json!(count / 2), &json!(1001)));
    // the model changed in place, and one that comes in its stead: never what was found before
    Arc::make_mut(app.model.as_mut().unwrap()).props.insert(3, json!({ "category": "Windows" }).to_string());
    assert_eq!(run(&mut app, "find_elements", json!({ "where": { "category": "doors" }, "offset": 100 })).unwrap()["total"], json!(count / 3 - 1));
    app.set_model(Arc::new(many(30)));
    let doors = run(&mut app, "find_elements", json!({ "where": { "category": "doors" }, "offset": 5 })).unwrap();
    assert_eq!((&doors["total"], &doors["returned"], &doors["elements"][0]["id"]), (&json!(10), &json!(5), &json!(18)));
}

#[test]
fn a_line_of_a_client_ends_and_is_no_longer_than_the_program_holds() {
    let mut read = std::io::Cursor::new(b"{\"a\":1}\n\n{\"b\":2}".to_vec());
    let next = |read: &mut std::io::Cursor<Vec<u8>>| next_line(read, 10).map(|l| l.map(|l| l.trim().to_string()));
    assert_eq!([next(&mut read), next(&mut read), next(&mut read), next(&mut read)], [Some(Ok("{\"a\":1}".into())), Some(Ok(String::new())), Some(Ok("{\"b\":2}".into())), None]);
    assert!(next(&mut std::io::Cursor::new(vec![b'x'; 5000])).unwrap().unwrap_err().contains("at most"));
    assert!(next(&mut std::io::Cursor::new(vec![0xff, 0xfe, b'\n'])).unwrap().is_err());
}

#[test]
fn a_long_list_comes_a_page_at_a_time() {
    let whole = json!({ "count": 450, "sheets": (0..450).collect::<Vec<_>>() });
    let first = paged_in(whole.clone(), "sheets", &json!({}));
    assert_eq!((first["sheets"].as_array().unwrap().len(), &first["total"], &first["truncated"], &first["count"]), (200, &json!(450), &json!(true), &json!(450)));
    let last = paged_in(whole, "sheets", &json!({ "offset": 400, "limit": 100 }));
    assert_eq!((last["sheets"].as_array().unwrap().len(), &last["sheets"][0], &last["truncated"]), (50, &json!(400), &json!(false)));
}

#[cfg(feature = "validator")]
#[test]
fn a_command_gives_the_project_the_house_style_of_an_office_from_its_folder() {
    let dir = std::env::temp_dir().join(format!("o3v-brand-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("office")).unwrap();
    std::fs::write(dir.join("outside.png"), [1, 2, 3]).unwrap();
    std::fs::write(dir.join("office/logo.png"), [1, 2, 3]).unwrap();
    let brand = |logo: &str| format!("brand:\n  name: \"An Office\"\ncolors:\n  primary: \"#40124A\"\nfonts:\n  heading: \"Inter\"\nlogos:\n  main: \"{logo}\"\n");
    let folder = dir.join("office").to_string_lossy().into_owned();
    let mut app = app();
    assert!(run(&mut app, "collab_house", json!({ "brand": folder })).unwrap_err().contains("no brand.yaml"));
    // a logo elsewhere on the disk is not taken along
    std::fs::write(dir.join("office/brand.yaml"), brand("../outside.png")).unwrap();
    let told = run(&mut app, "collab_house", json!({ "brand": folder })).unwrap();
    assert_eq!((told["project_style"]["company"].as_str(), told["project_style"]["logo"].as_bool()), (Some("An Office"), Some(false)), "{told}");
    // the one beside it is, by the folder or by the file
    std::fs::write(dir.join("office/brand.yaml"), brand("logo.png")).unwrap();
    let told = run(&mut app, "collab_house", json!({ "brand": dir.join("office/brand.yaml").to_string_lossy() })).unwrap();
    assert_eq!(told["project_style"]["logo"], true, "{told}");
    assert_eq!(app.house.colour("primary"), Some([0x40, 0x12, 0x4a]));
    // so is the letterhead it names for its reports, and one outside the folder is not
    let paper = |name: &str| format!("{}stationery:\n  content:\n    source: \"{name}\"\n", brand("logo.png"));
    std::fs::write(dir.join("office/paper.pdf"), b"%PDF-1.4").unwrap();
    std::fs::write(dir.join("paper.pdf"), b"%PDF-1.4").unwrap();
    std::fs::write(dir.join("office/brand.yaml"), paper("../paper.pdf")).unwrap();
    let told = run(&mut app, "collab_house", json!({ "brand": folder })).unwrap();
    assert_eq!(told["project_style"]["letterhead"], false, "{told}");
    std::fs::write(dir.join("office/brand.yaml"), paper("paper.pdf")).unwrap();
    let told = run(&mut app, "collab_house", json!({ "brand": folder })).unwrap();
    assert_eq!(told["project_style"]["letterhead"], true, "{told}");
    // what is refused with it leaves the style as it was
    let was = app.house.clone();
    std::fs::write(dir.join("office/brand.yaml"), brand("logo.png").replace("An Office", "Another")).unwrap();
    assert!(run(&mut app, "collab_house", json!({ "brand": folder, "accent": "blue" })).unwrap_err().contains("#RRGGBB"));
    assert!(app.house == was);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn gis_requests_require_a_location_and_schedule_a_single_fetch() {
    let mut app = app();
    assert!(run(&mut app, "load_map", json!({})).is_err());
    assert!(run(&mut app, "set_gis_location", json!({"coordinates":"bad"})).is_err());
    let reply = run(&mut app, "set_gis_location", json!({"coordinates":"155000 463000"})).unwrap();
    assert_eq!(reply["rd"], json!([155000.,463000.]));
    app.gis.layers.fill(false);
    assert!(run(&mut app, "load_surroundings", json!({})).is_err());
    app.gis.layers[0] = true;
    for cmd in ["load_map", "load_surroundings"] {
        let (call, rx) = RemoteCall::new(cmd, json!({}));
        let task = app.remote(call);
        assert!(rx.try_recv().unwrap().is_ok());
        assert!(task.units() > 0);
        assert!(run(&mut app, cmd, json!({})).is_err());
    }
}

#[test]
fn scaled_3d_drags_cross_in_both_directions_and_a_window_still_requires_both_ends() {
    let mut app = app();
    app.modeller.in_modeller = true;
    app.viewport_size = (800.,600.);
    app.remote.shot_image = Some((1600,1200));
    app.camera.set_preset(ViewPreset::Front);
    app.camera.ortho = true;
    app.camera.distance = 10.;
    app.camera.target = Vec3::new(1.,0.5,1.5);
    let hit = run(&mut app, "drag", json!({"from":[850,580],"to":[750,620]})).unwrap();
    assert_eq!(hit["selected_elements"],1);
    let hit = run(&mut app, "drag", json!({"from":[750,580],"to":[850,620]})).unwrap();
    assert_eq!(hit["selected_elements"],1);
    // Fixed views still have a containment selection, in logical pixels.
    app.select_box((glam::Vec2::new(375.,290.),glam::Vec2::new(425.,310.)),800.,600.,false);
    assert!(app.sel.items().is_empty());
}

#[test]
fn a_view_is_placed_on_a_sheet_moved_and_scaled() {
    let mut app = app();
    app.document.add_level("Ground", 0.0).unwrap();
    let level = app.document.levels().last().unwrap().path.clone();
    app.document.add_plan_of(&level, crate::document::PlanKind::Floor, "plan").unwrap();
    let plan = app.document.plans().last().unwrap().name.clone();
    let sheet = app.document.add_sheet("Plans");
    assert_eq!(run(&mut app, "place_view", json!({ "sheet": "Plans", "view": plan })).unwrap()["views_on_sheet"], 1);
    let moved = run(&mut app, "place_view", json!({ "sheet": "Plans", "view": plan, "at": [120, 80], "scale": 200 })).unwrap();
    assert_eq!((&moved["views_on_sheet"], &moved["view"]["scale"]), (&json!(1), &json!(200.0)));
    let at = app.document.sheet(&sheet).unwrap().views[0].at;
    assert!((at[0] - 0.12).abs() < 1e-9 && (at[1] - 0.08).abs() < 1e-9, "{at:?}");
    assert!(run(&mut app, "place_view", json!({ "sheet": "Plans", "view": plan, "at": [120] })).is_err());
}

#[test]
fn a_cropped_view_is_placed_by_the_middle_of_what_it_shows_with_its_name_under_its_dimensions() {
    let mut app = app();
    app.document.add_level("Ground", 0.0).unwrap();
    let level = app.document.levels().last().unwrap().path.clone();
    app.document.add_plan_of(&level, crate::document::PlanKind::Floor, "plan").unwrap();
    let (plan, name) = app.document.plans().last().map(|p| (p.path.clone(), p.name.clone())).unwrap();
    assert!(app.document.set_crop(&plan, Some(([100.0, 50.0], [104.0, 53.0]))));
    // its line runs a centimetre on paper below the crop
    assert!(app.document.add_dimension(&plan, [104.0, 49.0], [100.0, 49.0]));
    let sheet = app.document.add_sheet("Plans");
    let placed = run(&mut app, "place_view", json!({ "sheet": "Plans", "view": name, "at": [120, 80], "scale": 100 })).unwrap();
    assert_eq!(placed["view"]["at"], json!([120.0, 80.0]));
    let view = app.document.sheet(&sheet).unwrap().views[0].clone();
    // the view hangs on the middle of all that is drawn in it
    let off = app.crop_offset(&plan);
    let middle = view.to_paper([102.0 - off[0], 51.5 - off[1]], [102.0, 51.5]);
    assert!((middle[0] - 0.12).abs() < 1e-9 && (middle[1] - 0.08).abs() < 1e-9, "{middle:?}");
    let dropped = view.title_offset[1];
    assert!(dropped < -0.004, "{dropped}");
    let _ = app.update(crate::app::Message::SetScale(sheet.as_str().into(), 0, 50.0));
    assert!(app.document.sheet(&sheet).unwrap().views[0].title_offset[1] < -0.004);
}

#[test]
fn remote_hide_and_show_all() {
    let mut app = app();
    run(&mut app, "hide_elements", json!({ "ids": [7] })).expect("hide");
    assert_eq!(run(&mut app, "get_state", json!({})).unwrap()["hidden_count"], 1);
    run(&mut app, "select", json!({ "id": 8 })).expect("select");
    run(&mut app, "isolate_elements", json!({})).expect("isolate the selection");
    assert_eq!(run(&mut app, "get_state", json!({})).unwrap()["hidden_count"], 1, "only 7 is hidden");
    run(&mut app, "show_all_elements", json!({})).expect("show all");
    assert_eq!(run(&mut app, "get_state", json!({})).unwrap()["hidden_count"], 0);
    assert!(run(&mut app, "hide_elements", json!({ "ids": [99] })).is_err());
}

#[test]
fn elements_are_painted_and_get_their_own_colours_back() {
    let mut app = app();
    let before = app.model.clone().expect("a model shows").layers.iter().map(|l| l.colors.clone()).collect::<Vec<_>>();
    let painted = run(&mut app, "color_elements", json!({ "colors": [{ "ids": [7], "color": [255, 0, 0] }] })).expect("painted");
    assert_eq!(painted["painted"], 1);
    let model = app.model.clone().unwrap();
    // the vertices of element 7 are red, and no others
    let red = |l: &crate::model::Layer, v: u32| l.colors.as_ref().is_some_and(|c| c[v as usize][..3] == [255, 0, 0]);
    for layer in &model.layers {
        for (id, first, count) in &layer.elements {
            let all = layer.indices[*first as usize..(*first + *count) as usize].iter().all(|v| red(layer, *v));
            assert_eq!(all, *id == 7, "element {id}");
        }
    }
    run(&mut app, "color_elements", json!({ "reset": true })).expect("reset");
    assert_eq!(app.model.clone().unwrap().layers.iter().map(|l| l.colors.clone()).collect::<Vec<_>>(), before);
    assert!(run(&mut app, "color_elements", json!({})).is_err());
    // everything faint but one element, which stays as it was; the selection without ids
    run(&mut app, "color_elements", json!({ "ghost": { "keep": [7], "opacity": 0.2 } })).expect("ghost");
    let model = app.model.clone().unwrap();
    let kept: std::collections::HashSet<(usize, u32)> = model.layers.iter().enumerate().flat_map(|(k, l)| l.elements.iter().filter(|e| e.0 == 7).flat_map(move |e| l.indices[e.1 as usize..(e.1 + e.2) as usize].iter().map(move |v| (k, *v)))).collect();
    assert!(!kept.is_empty());
    for (k, layer) in model.layers.iter().enumerate() {
        for (v, c) in layer.colors.as_ref().expect("colours").iter().enumerate() {
            assert_eq!(c[3], if kept.contains(&(k, v as u32)) { 255 } else { 51 }, "layer {k} vertex {v}");
        }
    }
    assert!(run(&mut app, "color_elements", json!({ "ghost": {} })).is_err(), "nothing selected");
    run(&mut app, "select", json!({ "id": 8 })).expect("select");
    assert_eq!(run(&mut app, "color_elements", json!({ "ghost": {} })).expect("the selection")["kept"], 1);
    run(&mut app, "color_elements", json!({ "reset": true })).expect("reset");
    assert_eq!(app.model.clone().unwrap().layers.iter().map(|l| l.colors.clone()).collect::<Vec<_>>(), before);
}

#[test]
fn a_model_is_drawn_see_through_and_solid_again() {
    let mut app = app();
    let set = run(&mut app, "model_opacity", json!({ "opacity": 0.4 })).expect("see-through");
    assert_eq!(set["opacity"], 0.4);
    let model = app.model.clone().expect("a model shows");
    assert!(model.layers.iter().all(|l| l.colors.as_ref().is_some_and(|c| c.len() == l.positions.len() / 3 && c.iter().all(|c| c[3] == 102))));
    assert_eq!(run(&mut app, "model_opacity", json!({})).unwrap()["models"][0]["opacity"], 0.4);
    run(&mut app, "model_opacity", json!({ "model": 0, "opacity": 1 })).expect("solid");
    assert!(app.model.clone().unwrap().layers.iter().all(|l| l.colors.as_ref().unwrap().iter().all(|c| c[3] == 255)));
    // one layer of it alone, by a part of its name: the others stay solid
    let name = app.model.clone().unwrap().layers[0].name.to_lowercase();
    run(&mut app, "model_opacity", json!({ "model": 0, "opacity": 0.5, "layer": name })).expect("a layer");
    assert!(app.model.clone().unwrap().layers.iter().all(|l| l.colors.as_ref().unwrap().iter().all(|c| c[3] == if l.name.to_lowercase().contains(&name) { 128 } else { 255 })));
    assert!(run(&mut app, "model_opacity", json!({ "model": 5, "opacity": 0.5 })).is_err());
}

#[test]
fn remote_select_add() {
    let mut app = app();
    run(&mut app, "select", json!({ "id": 7 })).expect("select");
    run(&mut app, "select", json!({ "id": 8, "add": true })).expect("add");
    assert_eq!(run(&mut app, "get_state", json!({})).unwrap()["selection_count"], 2);
    run(&mut app, "select", json!({ "id": 8 })).expect("replace");
    assert_eq!(run(&mut app, "get_state", json!({})).unwrap()["selection_count"], 1);
}

#[test]
fn remote_undo_restores_hidden() {
    let mut app = app();
    run(&mut app, "hide_elements", json!({ "ids": [7, 8] })).expect("hide");
    run(&mut app, "undo", json!({})).expect("undo");
    assert_eq!(run(&mut app, "get_state", json!({})).unwrap()["hidden_count"], 0);
    run(&mut app, "redo", json!({})).expect("redo");
    assert_eq!(run(&mut app, "get_state", json!({})).unwrap()["hidden_count"], 2);
}

#[test]
fn a_drag_takes_pixels_of_the_screenshot_as_pick_does() {
    let mut app = app();
    app.viewport_size = (400.0, 300.0);
    // no screenshot yet: the pixels are the viewport's
    assert_eq!(app.drag_ends(&json!({ "from": [100, 200], "to": [300, 20] })), Ok(((100.0, 200.0), (300.0, 20.0))));
    // a screenshot twice as large: its pixels are twice the viewport's
    app.remote.shot_image = Some((800, 600));
    let (from, to) = app.drag_ends(&json!({ "from": [100, 200], "to": [300, 20] })).unwrap();
    assert!((from.0 - 50.0).abs() < 1e-3 && (from.1 - 100.0).abs() < 1e-3 && (to.0 - 150.0).abs() < 1e-3 && (to.1 - 10.0).abs() < 1e-3, "{from:?} {to:?}");
    assert!(app.drag_ends(&json!({ "from": [1, 2] })).unwrap_err().contains("to is required"));
}

#[test]
fn a_variant_file_looked_at_is_not_saved_by_the_remote_either() {
    let mut app = app();
    let file = std::env::temp_dir().join(format!("o3v-variant-{}", std::process::id())).join("variants").join("comfort.ifcx");
    app.modeller.options_ui.composed = true;
    app.modeller.options_ui.viewed = Some(file.clone());
    // by default the file would go beside the variant, into the project's folder: refused with the interface's words
    let refused = app.save_target(&json!({})).unwrap_err();
    assert_eq!(refused, suite_modeller::options::refusal_text(bim_core::options::OptionsRefusal::ViewOnly, openaec_ui::Language::English));
    // and in the language asked
    assert!(app.save_target(&json!({ "language": "nl" })).unwrap_err().starts_with("Dit bestand is een samengestelde variant"));
    // over the file itself too; the answer comes at once, no save starts
    assert_eq!(app.save_target(&json!({ "path": file.to_string_lossy(), "overwrite": true })).unwrap_err(), refused);
    assert!(run(&mut app, "save_file", json!({})).unwrap_err().contains("for viewing only"));
    assert!(!file.exists());
}

#[test]
fn saves_only_what_the_viewer_writes() {
    let app = app();
    // next to the open file, as IFCX
    assert_eq!(app.save_target(&json!({})), Ok(PathBuf::from("test.ifcx")));
    let dir = std::env::temp_dir().join(format!("o3v-save-target-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let at = |name: &str| dir.join(name).to_string_lossy().into_owned();
    assert_eq!(app.save_target(&json!({ "path": at("out") })), Ok(dir.join("out.ifcx")));
    assert!(app.save_target(&json!({ "path": at("out.glb") })).unwrap_err().contains("glb"));
    assert!(app.save_target(&json!({ "path": at("missing/out.ifc") })).is_err());
    // an existing file only with overwrite
    std::fs::write(dir.join("old.ifc"), b"x").unwrap();
    assert!(app.save_target(&json!({ "path": at("old.ifc") })).unwrap_err().contains("overwrite"));
    assert_eq!(app.save_target(&json!({ "path": at("old.ifc"), "overwrite": true })), Ok(dir.join("old.ifc")));
    // an open IFC gets its IFCX beside it; one that is written anew does not take the place of an
    // open IFCX: it goes beside that
    let mut ifc = App::default();
    ifc.set_model(Arc::new(Model::new(dir.join("a.IFC"), "IFC", vec![])));
    assert_eq!(ifc.save_target(&json!({})), Ok(dir.join("a.ifcx")));
    assert_eq!(ifc.save_target(&json!({ "path": at("a.IFC"), "overwrite": true })), Ok(dir.join("a.IFC")));
    let mut ifcx = App::default();
    ifcx.set_model(Arc::new(Model::new(dir.join("b.IFCX"), "IFCX", vec![])));
    assert_eq!(ifcx.save_target(&json!({})), Ok(dir.join("b-viewer.ifcx")));
    let _ = std::fs::remove_dir_all(&dir);
    // nothing open, nothing to save
    assert!(App::default().save_target(&json!({})).is_err());
}

#[test]
fn screenshots_are_saved_as_new_pngs() {
    let dir = std::env::temp_dir().join(format!("o3v-shot-target-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let at = |name: &str| json!(dir.join(name).to_string_lossy());
    let none = json!({});
    assert_eq!(shot_target(&at("view.png"), &none), Ok(dir.join("view.png")));
    assert_eq!(shot_target(&at("view.PNG"), &none), Ok(dir.join("view.PNG")));
    // never a model, nor a file that is there without overwrite
    assert!(shot_target(&at("model.ifc"), &none).unwrap_err().contains(".png"));
    assert!(shot_target(&at("model"), &none).is_err());
    std::fs::write(dir.join("old.png"), b"x").unwrap();
    assert!(shot_target(&at("old.png"), &none).unwrap_err().contains("overwrite"));
    assert!(shot_target(&at("old.png"), &json!({ "overwrite": true })).is_ok());
    assert!(shot_target(&json!(1), &none).is_err());
    // a minimised window has no picture: that is said, for the window and for its viewport
    let nothing = window::Screenshot::new(Vec::new(), iced::Size::new(0, 0), 1.0);
    for area in ["window", "viewport"] {
        assert!(App::default().shot_answer(&nothing, &json!({ "area": area })).unwrap_err().contains("minimised"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The open_file tool names every format the viewer opens, so an agent does not turn one down.
#[test]
fn open_file_lists_every_format() {
    let tools = crate::mcp::tools();
    let open = tools.iter().find(|t| t["name"] == "open_file").unwrap();
    let text = open["description"].as_str().unwrap();
    for ext in crate::loaders::supported_extensions() {
        assert!(text.contains(&format!(".{ext} ")) || text.contains(&format!(".{ext})")) || text.contains(&format!(".{ext},")), ".{ext} is not in open_file");
    }
}

#[test]
fn listings_are_paged_and_capped() {
    let mut app = app();
    let layers = run(&mut app, "list_layers", json!({ "limit": 100000 })).unwrap();
    assert_eq!((layers["total"].clone(), layers["truncated"].clone()), (json!(1), json!(false)));
    let none = run(&mut app, "list_layers", json!({ "offset": 1 })).unwrap();
    assert_eq!(none["returned"], json!(0));
    assert_eq!(page(&json!({ "limit": 100000 }), 50, 100), (0, 100));
    assert_eq!(page(&json!({}), 50, 100), (0, 50));
    let found = run(&mut app, "find_elements", json!({ "limit": 1 })).unwrap();
    assert_eq!((found["returned"].clone(), found["truncated"].clone()), (json!(1), json!(true)));
    let info = run(&mut app, "get_project_info", json!({})).unwrap();
    assert_eq!(info["room_count"], json!(0));
}

#[test]
fn pulls_the_model_apart() {
    let mut app = app();
    let on = run(&mut app, "explode", json!({ "enabled": true, "mode": "elements", "percent": [50, null, 20] })).expect("explode");
    assert_eq!(on, json!({ "enabled": true, "mode": "elements", "percent": [50.0, 0.0, 20.0] }));
    assert!(run(&mut app, "explode", json!({ "mode": "sideways" })).is_err());
    let off = run(&mut app, "explode", json!({ "enabled": false })).expect("explode");
    assert_eq!(off["enabled"], false);
}

#[test]
fn platform_sheet_drop_and_view_format() {
    let mut app = app();
    app.set_viewer_mode(true);
    app.document.add_level("Ground", 0.0).unwrap();
    let made = run(&mut app, "drawings", json!({"action":"new_plan", "level":"Ground"})).unwrap();
    let path = made["shown"]["path"].as_str().unwrap();
    let styled = run(&mut app, "drawings", json!({"action":"format","view":path,"scale":100,"cut_mm":0.7,"text_mm":3.5,"hatched":false})).unwrap();
    assert_eq!(styled["format"]["hatched"], false);
    assert!(run(&mut app, "drawings", json!({"action":"format","view":path,"scale":0,"cut_mm":0.3})).is_err());
    assert_eq!(app.view_rules(path).cut.width, 0.7);
    let sheet = run(&mut app, "drawings", json!({"action":"new_sheet","name":"Layout"})).unwrap();
    let target = sheet["shown"]["path"].as_str().unwrap();
    let paper = app.document.sheet(target).unwrap().paper;
    app.sheet_zoom = 1.5;
    app.sheet_pan = [40., -20.];
    let drop = |x| json!({"action":"place","sheet":target,"view":path,"screen":[x,280,800,600]});
    assert!(run(&mut app, "drawings", drop(-10)).is_err());
    let placed = run(&mut app, "drawings", drop(440)).unwrap();
    assert_eq!(placed["sheets"][0]["views"][0]["scale"], 100.);
    let at = app.document.sheet(target).unwrap().views[0].at;
    assert!((at[0] - paper[0]/2.).abs() < 1e-6 && (at[1] - paper[1]/2.).abs() < 1e-6);
    assert!(run(&mut app, "drawings", json!({"action":"format","scale":20})).is_err());
}

#[test]
fn views_and_sheets_are_made_and_only_a_2d_view_is_marked() {
    let mut app = app();
    app.set_viewer_mode(true);
    app.document.add_level("Ground", 0.0).expect("a level");
    // the 3D view takes no tool
    let listed = run(&mut app, "drawings", json!({})).expect("list");
    assert_eq!((listed["shown"]["kind"].as_str(), listed["tool"].as_str()), (Some("3d"), Some("none")));
    assert!(run(&mut app, "drawings", json!({ "action": "tool", "tool": "dimension" })).unwrap_err().contains("2D view"));
    assert!(run(&mut app, "drawings", json!({ "action": "tool", "tool": "coordinate" })).unwrap_err().contains("floor plan"));
    // a floor plan of the level: made and shown, in the read-only viewer too
    let made = run(&mut app, "drawings", json!({ "action": "new_plan", "level": "ground" })).expect("plan");
    assert_eq!((made["plans"].as_array().unwrap().len(), made["shown"]["kind"].as_str()), (1, Some("plan")));
    let plan = made["plans"][0]["name"].as_str().unwrap().to_string();
    for tool in ["dimension", "text", "tag", "coordinate"] {
        assert_eq!(run(&mut app, "drawings", json!({ "action": "tool", "tool": tool })).expect(tool)["tool"], json!(tool));
    }
    assert!(app.note_tool && app.coordinate_tool && !app.dimension_tool);
    assert!(run(&mut app, "drawings", json!({ "action": "tool", "tool": "level" })).unwrap_err().contains("section"));
    // a section and a sheet with both views on it
    let cut = run(&mut app, "drawings", json!({ "action": "new_section", "from": [0, 0], "to": [5, 0] })).expect("section");
    assert_eq!((cut["sections"].as_array().unwrap().len(), cut["shown"]["kind"].as_str()), (1, Some("section")));
    assert_eq!(run(&mut app, "drawings", json!({ "action": "tool", "tool": "level" })).unwrap()["tool"], json!("level"));
    let sheet = run(&mut app, "drawings", json!({ "action": "new_sheet", "name": "Plans" })).expect("sheet");
    assert_eq!(sheet["shown"]["kind"], json!("sheet"));
    let name = sheet["sheets"][0]["name"].as_str().unwrap().to_string();
    let placed = run(&mut app, "drawings", json!({ "action": "place", "sheet": name, "view": plan })).expect("placed");
    assert_eq!(placed["sheets"][0]["views"].as_array().unwrap().len(), 1);
    // back to 3D: the tool goes off
    run(&mut app, "drawings", json!({ "action": "open", "name": plan })).unwrap();
    run(&mut app, "drawings", json!({ "action": "tool", "tool": "text", "text": "Entrance" })).unwrap();
    let back = run(&mut app, "drawings", json!({ "action": "show_3d" })).unwrap();
    assert_eq!((back["shown"]["kind"].as_str(), back["tool"].as_str()), (Some("3d"), Some("none")));
    assert_eq!(crate::app::drawings::marks::coordinate_text([1.23456, -7.0]), "X 1.235  Y -7.000");
    // what marks a view goes with it into the nodes of an IFCX file, and comes back from them
    let path = app.document.plans()[0].path.clone();
    let _ = app.update(Message::AddDimension(path.as_str().into(), [0.0, 0.0], [2.0, 0.0]));
    let _ = app.update(Message::AddNote(path.as_str().into(), [1.0, 1.0], "X 1.000  Y 1.000".into()));
    let kept = run(&mut app, "drawings", json!({ "action": "export" })).expect("export");
    let nodes = kept["nodes"].as_array().unwrap().clone();
    assert!(nodes.iter().any(|n| n["attributes"].get("o3v::drawings").is_some()) && nodes.len() == 4, "{}", nodes.len());
    let mut fresh = self::app();
    fresh.set_viewer_mode(true);
    fresh.document.add_level("Ground", 0.0).expect("a level");
    assert!(run(&mut fresh, "drawings", json!({ "action": "import", "nodes": [{ "path": "x" }] })).is_err());
    let back = run(&mut fresh, "drawings", json!({ "action": "import", "nodes": nodes })).expect("import");
    assert_eq!((back["plans"].clone(), back["sections"].clone(), back["sheets"].clone()), (kept["plans"].clone(), kept["sections"].clone(), kept["sheets"].clone()));
    let (dimensions, _) = fresh.document.view_marks(&path).expect("the plan");
    assert_eq!(dimensions.len(), 1);
    assert_eq!(run(&mut fresh, "drawings", json!({ "action": "export" })).unwrap()["nodes"], kept["nodes"], "written the same again");
    // a view and a sheet are written as a PDF; the 3D view is not
    run(&mut fresh, "drawings", json!({ "action": "show_3d" })).unwrap();
    assert!(run(&mut fresh, "drawings", json!({ "action": "write" })).unwrap_err().contains("2D view"));
    assert!(run(&mut fresh, "drawings", json!({ "action": "write", "name": plan, "format": "doc" })).unwrap_err().contains("pdf"));
    for (what, format) in [(plan.as_str(), "pdf"), (name.as_str(), "pdf"), (name.as_str(), "dxf")] {
        let written = run(&mut fresh, "drawings", json!({ "action": "write", "name": what, "format": format })).expect(what);
        let file = &written["file"];
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(file["data"].as_str().unwrap()).unwrap();
        assert_eq!((bytes.len() as u64, file["name"].as_str().unwrap().ends_with(format)), (file["bytes"].as_u64().unwrap(), true));
        assert!(format != "pdf" || bytes.starts_with(b"%PDF"), "{what}");
    }
    // taken over twice: nothing comes double
    let twice = run(&mut fresh, "drawings", json!({ "action": "import", "nodes": kept["nodes"] })).unwrap();
    assert_eq!(twice["plans"].as_array().unwrap().len(), 1);
}

#[test]
fn the_aids_of_a_foundation_come_as_a_model_that_opens_again() {
    // a pile under a footing beam of 6 m, as a model that was read
    let boxed = |min: [f32; 3], max: [f32; 3], first: u32| -> (Vec<f32>, Vec<u32>) {
        let corners: Vec<f32> = (0..8).flat_map(|k| [if k & 1 == 0 { min[0] } else { max[0] }, if k & 2 == 0 { min[1] } else { max[1] }, if k & 4 == 0 { min[2] } else { max[2] }]).collect();
        (corners, [0, 1, 3, 0, 3, 2, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 3, 7, 1, 7, 5].into_iter().map(|i: u32| i + first).collect())
    };
    let (pile, pile_faces) = boxed([2.9, -0.1, -12.0], [3.1, 0.1, -1.0], 0);
    let (beam, beam_faces) = boxed([0.0, -0.2, -1.0], [6.0, 0.2, -0.4], 8);
    let layer = crate::model::Layer {
        name: "Foundation".into(),
        positions: [pile, beam].concat(),
        indices: [pile_faces, beam_faces].concat(),
        elements: vec![(10, 0, 36), (11, 36, 36)],
        props: vec![(10, r#"{"Name":"Pile 1","IfcType":"IfcPile","GlobalId":"p-1"}"#.into()), (11, r#"{"Name":"Beam 1","IfcType":"IfcFooting","GlobalId":"b-1"}"#.into())],
        ..Default::default()
    };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new(std::path::PathBuf::from("foundation.ifc"), "IFC", vec![layer])));
    let cages = json!([{ "name": "A", "width": 400, "top": [4, 12], "bottom": [4, 12], "flank": [2, 8], "stirrups": [8, 250] }]);
    let made = run(&mut app, "construction_aids", json!({ "cages": cages, "name": "Aids.ifcx", "equipment": false })).unwrap();
    assert_eq!((made["piles"].as_u64(), made["footings"].as_u64(), made["cages"].as_u64(), made["bars"].as_u64(), made["formworks"].as_u64()), (Some(1), Some(1), Some(1), Some(34), Some(1)));
    // what comes back is a file the suite reads: four layers, an element each, named after its host
    let source = crate::loaders::Source::Bytes { name: "Aids.ifcx".into(), data: Arc::new(made["text"].as_str().unwrap().as_bytes().to_vec()) };
    let again = crate::loaders::load_stack(&[source], &crate::loaders::Progress::default()).expect("the file opens");
    let elements: usize = again.layers.iter().map(|l| l.elements.len()).sum();
    assert_eq!(elements, 4, "{:?}", again.layers.iter().map(|l| (&l.name, l.elements.len())).collect::<Vec<_>>());
    let names: Vec<String> = again.props.values().filter_map(|p| serde_json::from_str::<Value>(p).ok()?.get("Name")?.as_str().map(String::from)).collect();
    for wanted in ["Pile overlength \u{b7} Pile 1", "Starter bars \u{b7} Pile 1", "Cage A \u{b7} Beam 1", "Formwork \u{b7} Beam 1"] {
        assert!(names.iter().any(|n| n == wanted), "{wanted} not among {names:?}");
    }
    // with the equipment of the site: the machines beside the foundation, in their own colours
    let site = run(&mut app, "construction_aids", json!({ "cages": cages, "name": "Aids.ifcx" })).unwrap();
    assert_eq!(site["machines"].as_u64(), Some(9));
    // the machines alone, one of them where it is said to stand
    let alone = run(&mut app, "construction_aids", json!({ "aids": false, "machines": { "Truck mixer": { "at": [50.0, 60.0], "turned": 90 } }, "objects": [{ "name": "Site cabin", "outline": [[70, 0], [76, 0], [76, 3], [70, 3]], "height": 2.6, "colour": [1, 0, 0.5] }] })).unwrap();
    assert_eq!((alone["cages"].as_u64(), alone["machines"].as_u64(), alone["ground"].as_f64().map(|g| (g * 10.0).round())), (Some(0), Some(9), Some(-4.0)));
    assert!(alone["text"].as_str().unwrap().contains("Site cabin"));
    let mixer = alone["stands"].as_array().unwrap().iter().find(|s| s["name"] == "Truck mixer").unwrap();
    assert_eq!((mixer["at"][0].as_f64(), mixer["at"][1].as_f64(), mixer["turned"].as_f64()), (Some(50.0), Some(60.0), Some(90.0)));
    assert!(run(&mut app, "construction_aids", json!({ "aids": false, "equipment": false })).is_err());
    let source = crate::loaders::Source::Bytes { name: "Aids.ifcx".into(), data: Arc::new(site["text"].as_str().unwrap().as_bytes().to_vec()) };
    let again = crate::loaders::load_stack(&[source], &crate::loaders::Progress::default()).expect("the file opens");
    let names: Vec<String> = again.props.values().filter_map(|p| serde_json::from_str::<Value>(p).ok()?.get("Name")?.as_str().map(String::from)).collect();
    for wanted in ["Pile rig", "Truck mixer", "Mobile crane"] {
        assert!(names.iter().any(|n| n == wanted), "{wanted} not among {names:?}");
    }
    // a model that calls its piles and beams otherwise: by the words it is told, less what is said not to be one
    let other = run(&mut app, "construction_aids", json!({ "piles": "pile 1", "footings": "beam, -beam 1" })).unwrap();
    assert_eq!((other["piles"].as_u64(), other["footings"].as_u64()), (Some(1), Some(0)));
    // with nothing of a foundation in sight there is nothing to make
    let _ = run(&mut app, "set_layer_visibility", json!({ "layers": [0], "visible": false }));
    assert!(run(&mut app, "construction_aids", json!({})).unwrap_err().contains("no piles or footings"));
    // the machines alone do not need it in sight
    assert_eq!(run(&mut app, "construction_aids", json!({ "aids": false })).unwrap()["machines"].as_u64(), Some(9));
}

#[test]
fn a_material_draws_its_pattern_on_the_layer_named_after_it() {
    let mut app = app();
    let layer = app.model.as_ref().unwrap().layers[0].name.clone();
    let courses = json!({ "line": [90, 60, 40], "grids": [{ "angle": 0, "offset": 0.5 }] });
    let drawn = run(&mut app, "surface_patterns", json!({ "set": { (layer.to_uppercase()): courses, "another material": { "grids": [{ "angle": 0, "offset": 0.1 }] } } })).expect("set");
    assert_eq!((drawn["materials"].as_u64(), drawn["patterned"].as_array().unwrap().len()), (Some(2), 1));
    let lines = drawn["lines"].as_u64().unwrap() as usize;
    assert!(lines > 0 && lines == app.surface_pattern_lines.lines.len());
    // in the colour of the pattern, on the unit of its element: hidden with it and off with the layer
    let index = app.explode_index.clone().unwrap();
    let units: Vec<u32> = [7, 8].map(|id| index.element_unit(id).expect("a unit") as u32).to_vec();
    assert!(app.surface_pattern_lines.lines.iter().all(|(_, c, u)| c[..3] == [90, 60, 40] && units.contains(u)));
    assert!(app.surface_pattern_lines.lines.iter().any(|(_, _, u)| *u == units[0]));
    assert_eq!(app.surface_pattern_lines.runs, [(0, 0, lines as u32)]);
    // another model shown: made again on that one
    let again = app.model.clone().unwrap();
    app.set_model(again);
    assert_eq!(app.surface_pattern_lines.lines.len(), lines);
    let off = run(&mut app, "surface_patterns", json!({ "on": false })).unwrap();
    assert_eq!((off["lines"].as_u64(), app.surface_pattern_lines.lines.len()), (Some(0), 0));
    assert_eq!(run(&mut app, "surface_patterns", json!({ "on": true })).unwrap()["lines"].as_u64(), Some(lines as u64));
    assert!(run(&mut app, "surface_patterns", json!({ "set": { "x": { "grids": [{ "angle": 0 }] } } })).unwrap_err().contains("offset"));
    // an element takes the pattern of the material its properties name, whatever its layer is called
    let id = app.model.as_ref().unwrap().layers[0].elements.first().map(|e| e.0);
    if let Some(id) = id {
        let mut model = (**app.model.as_ref().unwrap()).clone();
        model.props.insert(id, r#"{"Material":"g2_baksteen"}"#.to_string());
        app.model = Some(std::sync::Arc::new(model));
        let by_material = run(&mut app, "surface_patterns", json!({ "set": { "G2_baksteen": { "grids": [{ "angle": 0, "offset": 0.5 }] } } })).unwrap();
        assert_eq!((by_material["patterned"][0]["material"].as_str(), by_material["patterned"][0]["elements"].as_u64()), (Some("g2_baksteen"), Some(1)));
        assert!(by_material["lines"].as_u64().unwrap() > 0);
    }
    assert_eq!(run(&mut app, "surface_patterns", json!({ "clear": true })).unwrap()["lines"].as_u64(), Some(0));
}

#[test]
fn remarks_are_pinned_and_taken_away() {
    let mut app = App::default();
    let set = run(&mut app, "remarks", json!({ "set": [{ "at": [1, 2, 3], "text": "deur verplaatsen", "number": 7 }, { "at": [0, 0, 0], "text": "akkoord", "done": true }] })).expect("set");
    assert_eq!(set["remarks"].as_array().unwrap().len(), 2);
    assert_eq!((app.remarks[0].number.as_str(), app.remarks[1].number.as_str(), app.remarks[1].done), ("7", "2", true));
    assert_eq!(app.remarks[0].at, Vec3::new(1.0, 2.0, 3.0));
    assert!(run(&mut app, "remarks", json!({ "set": [{ "at": [1, 2], "text": "x" }] })).is_err());
    assert_eq!(app.remarks.len(), 2, "a list that is wrong leaves the pins as they were");
    assert_eq!(run(&mut app, "remarks", json!({})).unwrap()["remarks"].as_array().unwrap().len(), 2);
    run(&mut app, "remarks", json!({ "clear": true })).unwrap();
    assert!(app.remarks.is_empty());
}

#[test]
fn measures_elements_and_distances() {
    let mut app = app();
    let e = run(&mut app, "get_element", json!({ "id": 7 })).unwrap();
    assert_eq!(e["closed"], true);
    assert!((e["volume_m3"].as_f64().unwrap() - 6.0).abs() < 1e-4, "{e}");
    assert!((e["surface_area_m2"].as_f64().unwrap() - 22.0).abs() < 1e-3, "{e}");
    assert_eq!(e["bounds"]["size"], json!([2.0, 1.0, 3.0]));
    let d = run(&mut app, "measure_distance", json!({ "a": [0, 0, 0], "b": [3, 4, 0] })).unwrap();
    assert_eq!(d["distance"], json!(5.0));
    let between = run(&mut app, "measure_between_elements", json!({ "a": 7, "b": "8" })).unwrap();
    assert!((between["distance"].as_f64().unwrap() - 4.0).abs() < 1e-4, "{between}");
    let angle = run(&mut app, "measure_angle", json!({ "a": [1, 0, 0], "vertex": [0, 0, 0], "b": [0, 2, 0] })).unwrap();
    assert_eq!(angle["angle_deg"], json!(90.0));
    assert_eq!(app.measurements.len(), 3);
    run(&mut app, "clear_measurements", json!({})).unwrap();
    assert!(app.measurements.is_empty());
}

#[test]
fn the_mesh_of_an_element_comes_in_pages_in_its_place() {
    let mut app = app();
    let at = |v: &Value| [0, 1, 2].map(|k| v[k].as_f64().unwrap());
    // the corners of each triangle of a page, by the points of that page
    let corners = |m: &Value| -> Vec<[[f64; 3]; 3]> { m["triangles"].as_array().unwrap().iter().map(|t| [0, 1, 2].map(|k| at(&m["points"][t[k].as_u64().unwrap() as usize]))).collect() };
    let box_of = run(&mut app, "element_mesh", json!({ "id": 7 })).unwrap();
    assert_eq!((&box_of["id"], &box_of["total"], &box_of["returned"], &box_of["truncated"]), (&json!(7), &json!(12), &json!(12), &json!(false)));
    assert_eq!(box_of["points"].as_array().unwrap().len(), 8, "a corner is one point: {box_of}");
    // twelve triangles that enclose the 2 x 1 x 3 m of the box, as it turns outwards
    let whole = corners(&box_of);
    let volume: f64 = whole.iter().map(|[a, b, c]| a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])).sum::<f64>() / 6.0;
    assert!((volume - 6.0).abs() < 1e-9, "{volume}");
    // in its place: the sheet lies 4 m to the right of it
    let sheet = run(&mut app, "element_mesh", json!({ "id": "8" })).unwrap();
    assert_eq!(sheet["points"], json!([[6.0, 0.0, 0.0], [7.0, 0.0, 0.0], [7.0, 1.0, 0.0], [6.0, 1.0, 0.0]]));
    assert_eq!(sheet["triangles"], json!([[0, 1, 2], [0, 2, 3]]));
    // the pages together are the whole, and each has only its own points
    let mut read = Vec::new();
    for (offset, returned, more) in [(0, 5, true), (5, 5, true), (10, 2, false), (15, 0, false)] {
        let page = run(&mut app, "element_mesh", json!({ "id": 7, "offset": offset, "limit": 5 })).unwrap();
        assert_eq!((&page["total"], &page["returned"], &page["truncated"]), (&json!(12), &json!(returned), &json!(more)), "{offset}");
        let used: std::collections::BTreeSet<u64> = page["triangles"].as_array().unwrap().iter().flat_map(|t| t.as_array().unwrap()).map(|k| k.as_u64().unwrap()).collect();
        assert_eq!(used.len(), page["points"].as_array().unwrap().len());
        read.extend(corners(&page));
    }
    assert_eq!(read, whole);
    // it reads only, and says what is not there
    let command = commands::list().into_iter().find(|c| c.id == "element.mesh").unwrap();
    assert!(!command.changes && command.params["required"] == json!(["id"]));
    assert_eq!(run(&mut app, "element_mesh", json!({ "id": 99 })), Err("no element 99".into()));
    assert!(run(&mut app, "element_mesh", json!({})).unwrap_err().contains("id"));
}

#[test]
fn finds_selects_and_cuts() {
    let mut app = app();
    let found = run(&mut app, "find_elements", json!({ "where": { "category": "walls" } })).unwrap();
    assert_eq!(found["total"], json!(1));
    assert_eq!(found["elements"][0]["id"], json!(7));
    let groups = run(&mut app, "find_elements", json!({ "group_by": "level" })).unwrap();
    assert_eq!(groups["groups"]["Level 2"], json!(1));
    let sel = run(&mut app, "select", json!({ "ids": [7, 8] })).unwrap();
    assert_eq!(sel["elements"], json!([7, 8]));
    assert!(run(&mut app, "select", json!({ "id": 99 })).is_err());

    let plane = run(&mut app, "section_plane", json!({ "axis": "z", "at": 1.5 })).unwrap();
    assert_eq!(plane["offset"], json!(1.5));
    assert!(app.plane.unwrap().cuts(Vec3::new(1.0, 0.5, 2.0)));
    run(&mut app, "section_plane", json!({ "flip": true })).unwrap();
    assert!(!app.plane.unwrap().cuts(Vec3::new(1.0, 0.5, 2.0)));
    let b = run(&mut app, "section_box", json!({ "min": [null, null, 0.5], "max": [1, null, null] })).unwrap();
    assert_eq!(b["enabled"], true);
    assert_eq!(app.section.unwrap().max.x, 1.0);
    assert_eq!(app.section.unwrap().min.z, 0.5);

    let layers = run(&mut app, "set_layer_visibility", json!({ "layers": ["walls"], "visible": false })).unwrap();
    assert_eq!(layers["hidden_layers"], json!(1));
    assert!(run(&mut app, "set_layer_visibility", json!({ "layers": ["roofs"], "visible": false })).is_err());
}

#[test]
fn camera_commands_land_at_once() {
    let mut app = app();
    run(&mut app, "set_view", json!({ "preset": "top" })).unwrap();
    assert!(app.anim.is_none());
    assert!(app.camera.pitch.to_degrees() > 89.0);
    let cam = run(&mut app, "set_camera", json!({ "eye": [10, 0, 0], "target": [0, 0, 0] })).unwrap();
    assert_eq!(cam["eye"], json!([10.0, 0.0, 0.0]));
    assert_eq!(cam["view_direction"], json!([-1.0, 0.0, 0.0]));
    let zoomed = run(&mut app, "navigate", json!({ "zoom": 2 })).unwrap();
    assert_eq!(zoomed["distance"], json!(5.0));
    // looking along âˆ’X at the box from x = 10: the middle of the viewport hits its +X face
    app.viewport_size = (800.0, 600.0);
    app.camera.distance = 10.0;
    app.camera.target = Vec3::new(0.0, 0.5, 1.5);
    let hit = run(&mut app, "pick", json!({ "x": 400, "y": 300 })).unwrap();
    assert_eq!(hit["element"], json!(7));
    assert_eq!(hit["normal"], json!([1.0, 0.0, 0.0]));
    assert!((hit["point"][0].as_f64().unwrap() - 2.0).abs() < 1e-3, "{hit}");
}

#[test]
fn navigate_zooms_and_pans_an_open_sheet() {
    let mut app = App::default();
    let _ = app.update(crate::app::Message::NewModel("Level 0"));
    let _ = app.update(crate::app::Message::NewSheet("Sheet"));
    assert!(app.active_doc_sheet.is_some());
    let distance = app.camera.distance;
    let zoomed = run(&mut app, "navigate", json!({ "zoom": 3, "pan_right": 40, "pan_up": 10 })).unwrap();
    assert_eq!((zoomed["zoom"].as_f64(), app.sheet_zoom, app.sheet_pan), (Some(3.0), 3.0, [40.0, -10.0]));
    assert_eq!(app.camera.distance, distance, "the 3D camera stays where it was");
    // as the wheel does, no further than 400 times
    run(&mut app, "navigate", json!({ "zoom": 1000 })).unwrap();
    assert_eq!(app.sheet_zoom, 400.0);
}

/// `pick` names a grid line under the pixel, as a click takes it before what lies behind it,
/// and with select picks it; the state shows it then.
#[test]
fn pick_names_a_grid_line_and_selects_it() {
    let mut model = Model::new(PathBuf::from("grids.rvt"), "Revit", Vec::new());
    model.project.grids = vec![crate::model::GridLine { name: "A".into(), a: [-5.0, 0.0, 0.0], b: [5.0, 0.0, 0.0], rise: 0.0, bare: [false; 2] }];
    let mut app = App::default();
    app.set_model(Arc::new(model));
    app.viewport_size = (800.0, 600.0);
    app.camera.set_preset(ViewPreset::Top);
    app.camera.target = Vec3::ZERO;
    app.camera.distance = 20.0;
    let hit = run(&mut app, "pick", json!({ "x": 400, "y": 302 })).unwrap();
    assert_eq!(hit["grid"], json!("A"), "{hit}");
    assert_eq!((hit["start"].clone(), hit["end"].clone()), (json!([-5.0, 0.0, 0.0]), json!([5.0, 0.0, 0.0])));
    assert_eq!(app.picked_grid, None);
    app.modeller.pair_edit = Some(crate::app::drawn_edit::PairEdit {
        kind: crate::app::drawn_edit::PairKind::Trim, first: None, element: None, size: String::new(),
    });
    run(&mut app, "pick", json!({ "x": 400, "y": 302, "select": true })).unwrap();
    assert_eq!(app.picked_grid, None, "a trim click goes to the drawing");
    app.modeller.pair_edit = None;
    run(&mut app, "pick", json!({ "x": 400, "y": 302, "select": true })).unwrap();
    assert_eq!(app.picked_grid, Some(0));
    let state = run(&mut app, "get_state", json!({})).unwrap();
    assert_eq!(state["selection"]["grid"], json!("A"), "{state}");
    assert!(run(&mut app, "pick", json!({ "x": 400, "y": 380 })).unwrap()["grid"].is_null());
}

#[test]
fn base64_matches_the_standard() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
}

#[test]
fn downscale_averages() {
    let img = [0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255];
    assert_eq!(downscale(&img, 2, 2, 1, 1), vec![127, 127, 127, 255]);
}
