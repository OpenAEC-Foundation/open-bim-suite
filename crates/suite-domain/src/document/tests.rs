use super::*;
use std::path::PathBuf;

fn model_with(levels: &[(&str, f32)]) -> Model {
    let mut model = Model::new(PathBuf::from("house.rvt"), "Revit", Vec::new());
    model.project.levels = levels.iter().map(|(n, z)| (n.to_string(), *z)).collect();
    model
}

fn names(document: &Document) -> Vec<&str> {
    document.levels().iter().map(|l| l.name.as_str()).collect()
}

#[test]
fn office_dimension_typography_preserves_explicit_preferences() {
    let read = |v: Value| DimensionStyle::from_ifcx(&v).unwrap();
    let legacy = read(json!({"name":"3BM ronde stip","size":0.0025}));
    assert_eq!(legacy.font_family.as_deref(), Some("Arial Narrow"));
    assert_eq!(legacy.font_size_pt, Some(6.8));
    assert_eq!(read(legacy.to_ifcx()), legacy);
    let edited = read(json!({"name":"3BM ronde stip","font_family":"Segoe UI","font_size_pt":8.2}));
    assert_eq!(edited.font_family.as_deref(), Some("Segoe UI"));
    assert_eq!(edited.font_size_pt, Some(8.2));
    assert_eq!(read(edited.to_ifcx()), edited);
    assert_eq!(read(json!({"name":"3BM ronde stip","size":0.004})).paper_font_size(), 0.004);
    let plain = read(json!({"name":"Other","size":0.004}));
    assert_eq!(plain.label_family(), None);
    assert!(plain.to_ifcx().get("font_size_pt").is_none());
}

#[test]
fn recognises_the_levels_of_a_model_low_to_high_with_stable_paths() {
    let model = model_with(&[("01 first floor", 3.1), ("00 ground floor", 0.0), ("-1 basement", -2.8)]);
    let document = Document::from_model(&model);
    assert_eq!(names(&document), ["-1 basement", "00 ground floor", "01 first floor"]);
    let first = &document.levels()[2];
    assert_eq!(first.elevation, 3.1, "an f32 elevation reads as written");
    assert!(!first.added);
    // a UUID, the same every time the model is read
    assert_eq!(first.path.len(), 36);
    assert_eq!(first.path.matches('-').count(), 4);
    assert_eq!(&first.path[14..15], "8", "version 8");
    assert_eq!(Document::from_model(&model).levels(), document.levels());
    let paths: std::collections::HashSet<&str> = document.levels().iter().map(|l| l.path.as_str()).collect();
    assert_eq!(paths.len(), 3);
}

#[test]
fn adds_levels_in_their_place_by_elevation() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0), ("02", 6.0)]));
    assert_eq!(document.add_level("  01  ", 3.0), Ok(1));
    assert_eq!(names(&document), ["00", "01", "02"]);
    let added = &document.levels()[1];
    assert!(added.added);
    assert_eq!(added.elevation, 3.0);
    assert_ne!(added.path, document.levels()[0].path);
    assert_eq!(document.add_level("roof", 9.5), Ok(3));
    assert_eq!(document.added_levels().count(), 2);
}

#[test]
fn refuses_an_empty_or_taken_name_and_a_bad_elevation() {
    let mut document = Document::from_model(&model_with(&[("Ground Floor", 0.0)]));
    assert_eq!(document.add_level("   ", 3.0), Err(LevelError::EmptyName));
    assert_eq!(document.add_level("ground floor", 3.0), Err(LevelError::DuplicateName));
    assert_eq!(document.add_level("Roof", f64::NAN), Err(LevelError::BadElevation));
    assert_eq!(document.add_level("Roof", f64::INFINITY), Err(LevelError::BadElevation));
    assert_eq!(document.levels().len(), 1);
}

#[test]
fn removes_only_added_levels() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    document.add_level("01", 3.0).unwrap();
    let model_level = document.levels()[0].path.clone();
    let added = document.levels()[1].path.clone();
    assert!(!document.remove_level(&model_level));
    assert!(document.remove_level(&added));
    assert!(!document.remove_level(&added));
    assert_eq!(names(&document), ["00"]);
}

#[test]
fn recognising_again_keeps_added_levels_unless_the_model_has_the_name() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    document.add_level("01", 3.0).unwrap();
    document.add_level("Roof", 9.0).unwrap();
    // a second model added: its levels join, the added ones stay
    document.recognise(&model_with(&[("00", 0.0), ("02", 6.0), ("roof", 9.2)]));
    assert_eq!(names(&document), ["00", "01", "02", "roof"]);
    assert_eq!(document.added_levels().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["01"]);
}

#[test]
fn suggests_the_next_free_name_three_metres_above_the_highest_level() {
    assert_eq!(Document::default().next_level("Level"), ("Level 0".to_string(), 0.0));
    let mut document = Document::from_model(&model_with(&[("Level 0", 0.0), ("Level 2", 3.0)]));
    assert_eq!(document.next_level("Level"), ("Level 3".to_string(), 6.0));
    document.add_level("Level 3", 7.5).unwrap();
    assert_eq!(document.next_level("Niveau"), ("Niveau 3".to_string(), 10.5));
}

#[test]
fn a_short_number_has_no_zeros_it_does_not_need() {
    let said = [(2.5, 3), (1200.0, 2), (0.126, 2), (-0.0004, 3), (100.0, 0), (-3.10, 2)].map(|(v, decimals)| short_number(v, decimals));
    assert_eq!(said, ["2.5", "1200", "0.13", "0", "100", "-3.1"]);
}

#[test]
fn a_length_reads_the_same_wherever_it_is_written() {
    // a hair below zero is no minus, and a half goes up as well with an even number before it
    assert_eq!([-0.0001, 0.0125, 0.0135, -0.0125, 2.5].map(|v| millimetres_text(v, 0)), ["0 mm", "13 mm", "14 mm", "-13 mm", "2500 mm"]);
    assert_eq!([-0.001, 0.125, 3.0].map(|v| metres_text(v, 2)), ["0.00 m", "0.13 m", "3.00 m"]);
    assert_eq!((millimetres_text(0.2f32, 1), metres_text(-0.0f32, 3)), ("200.0 mm".to_string(), "0.000 m".to_string()));
    assert_eq!([0.36, 0.0125, -0.0005, 0.00001, 100.0].map(short_mm), ["360", "12.5", "-0.5", "0", "100000"]);
    // without an end, too large to have decimals, and no number at all: as they are
    assert_eq!([f64::INFINITY, 1e308, f64::NAN].map(|v| fixed_number(v, 2).len()), [3, 312, 3]);
    assert_eq!(["100", "100.0", "0.50", "12"].map(without_zeros), ["100", "100", "0.5", "12"]);
}

#[test]
fn a_typed_number_has_a_comma_or_a_point_and_an_end() {
    assert_eq!((typed_number(" 2,5 "), typed_number("-0.75"), typed_number("1e3")), (Some(2.5), Some(-0.75), Some(1000.0)));
    for none in ["", " ", "1,2,3", "1 000", "2 mm", "inf", "NaN", "1e999", "-", "."] {
        assert_eq!(typed_number(none), None, "{none:?}");
    }
}

#[test]
fn parses_elevations_as_typed() {
    assert_eq!(parse_elevation("3"), Some(3.0));
    assert_eq!(parse_elevation(" -2,75 "), Some(-2.75));
    assert_eq!(parse_elevation("+6.000 m"), Some(6.0));
    assert_eq!(parse_elevation("6m"), Some(6.0));
    assert_eq!(parse_elevation(""), None);
    assert_eq!(parse_elevation("three"), None);
    assert_eq!(parse_elevation("inf"), None);
}

#[test]
fn makes_floor_plans_of_levels_named_after_them() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0), ("01", 3.0)]));
    let first = document.levels()[1].path.clone();
    let plan = document.add_plan(&first).expect("a plan");
    let again = document.add_plan(&first).expect("a second plan");
    assert_ne!(plan, again);
    let names: Vec<&str> = document.plans().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["01", "01 (2)"]);
    let view = document.plan(&plan).unwrap();
    assert_eq!((view.level.as_str(), view.cut, view.depth), (first.as_str(), PLAN_CUT, PLAN_DEPTH));
    // from just below the floor up to the cut
    assert_eq!(document.plan_range(view), Some((3.0 - PLAN_DEPTH, 3.0 + PLAN_CUT)));
    assert_eq!(document.add_plan("no such level"), None);
    assert!(document.remove_plan(&again));
    assert_eq!(document.plans().len(), 1);
}

#[test]
fn a_plan_named_after_its_level_is_renamed_with_it() {
    let mut document = Document::from_model(&model_with(&[("Level 0", 0.0), ("Level 01", 3.0)]));
    let ground = document.levels()[0].path.clone();
    let plan = document.add_plan(&ground).unwrap();
    let ceiling = document.add_plan_of(&ground, PlanKind::Ceiling, "ceiling").unwrap();
    let own = document.add_plan_of(&ground, PlanKind::Structural, "structure").unwrap();
    assert!(document.set_view_name(&own, "Foundation plan"));
    document.set_level(&ground, "Ground floor", 0.0).unwrap();
    let name = |path: &str| document.plan(path).unwrap().name.clone();
    assert_eq!((name(&plan), name(&ceiling)), ("Ground floor".to_string(), "Ground floor (ceiling)".to_string()));
    assert_eq!(name(&own), "Foundation plan", "a name of its own stays");
}

/// A structural plan cuts as a floor plan and looks deeper; a ceiling plan looks up from its
/// cut to the next level (or 1 m without one); IFCX keeps the kind.
#[test]
fn plans_of_each_kind_get_their_own_name_and_range_and_come_back_from_ifcx() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0), ("01", 3.0)]));
    let (ground, first) = (document.levels()[0].path.clone(), document.levels()[1].path.clone());
    let structural = document.add_plan_of(&ground, PlanKind::Structural, "structure").unwrap();
    let ceiling = document.add_plan_of(&ground, PlanKind::Ceiling, "ceiling").unwrap();
    let top = document.add_plan_of(&first, PlanKind::Ceiling, "ceiling").unwrap();
    let floor = document.add_plan_of(&ground, PlanKind::Floor, "floor").unwrap();
    let names: Vec<&str> = document.plans().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["00 (structure)", "00 (ceiling)", "01 (ceiling)", "00"]);
    let view = |path: &str| document.plan(path).unwrap().clone();
    assert_eq!((view(&structural).cut, view(&structural).depth), (PLAN_CUT, STRUCTURAL_DEPTH));
    assert_eq!(document.plan_range(&view(&structural)), Some((-STRUCTURAL_DEPTH, PLAN_CUT)));
    // from its cut up to the next level, or 1 m beyond the cut at the top
    let near = |range: Option<(f64, f64)>, want: (f64, f64)| range.is_some_and(|(lo, hi)| (lo - want.0).abs() < 1e-9 && (hi - want.1).abs() < 1e-9);
    assert!(near(document.plan_range(&view(&ceiling)), (CEILING_CUT, 3.0)));
    assert!(near(document.plan_range(&view(&top)), (3.0 + CEILING_CUT, 3.0 + CEILING_CUT + CEILING_DEPTH)));
    assert_eq!(view(&floor).kind, PlanKind::Floor);
    // a ceiling plan looks up: any cut, a depth above 0
    assert!(document.set_cut(&ceiling, 2.5));
    assert!(!document.set_view_depth(&ceiling, 0.0));
    assert!(document.set_view_depth(&ceiling, 0.4));
    let nodes: Vec<(String, Value)> =
        document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut again = Document::from_model(&model_with(&[("00", 0.0), ("01", 3.0)]));
    again.adopt_ifcx(&nodes);
    assert_eq!(again.plans(), document.plans());
    // an IFCX file from before the kinds: floor plans
    let mut old = nodes.clone();
    for (_, attributes) in &mut old {
        if let Some(plan) = attributes.get_mut("o3v::view::plan").and_then(Value::as_object_mut) {
            plan.remove("kind");
        }
    }
    let mut before = Document::from_model(&model_with(&[("00", 0.0), ("01", 3.0)]));
    before.adopt_ifcx(&old);
    assert!(before.plans().iter().all(|p| p.kind == PlanKind::Floor));
}

/// Sections and elevations are kinds of their own, kept in IFCX; a node without a kind is a
/// section.
#[test]
fn sections_and_elevations_keep_their_kind_in_ifcx() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let section = document.add_section("Section A", [0.0, 2.0], [8.0, 2.0], 20.0).unwrap();
    let north = document.add_section_of(SectionKind::Elevation, "North", [8.0, 7.0], [0.0, 7.0], 12.0).unwrap();
    assert_eq!(document.section(&section).unwrap().kind, SectionKind::Section);
    assert_eq!(document.section(&north).unwrap().kind, SectionKind::Elevation);
    let nodes: Vec<(String, Value)> =
        document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut again = Document::from_model(&model_with(&[("00", 0.0)]));
    again.adopt_ifcx(&nodes);
    assert_eq!(again.sections(), document.sections());
    let mut old = nodes;
    for (_, attributes) in &mut old {
        if let Some(view) = attributes.get_mut("o3v::view::section").and_then(Value::as_object_mut) {
            view.remove("kind");
        }
    }
    let mut before = Document::from_model(&model_with(&[("00", 0.0)]));
    before.adopt_ifcx(&old);
    assert!(before.sections().iter().all(|s| s.kind == SectionKind::Section));
}

#[test]
fn a_3d_view_keeps_its_camera_box_layers_and_name_in_ifcx() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let camera = Camera3d { eye: [20.0, -15.0, 12.0], target: [4.0, 3.0, 1.5], perspective: true, fov: 50.0 };
    let section = ViewBox { min: [0.0, 0.0, -0.5], max: [8.0, 6.0, 3.0], turn: 0.25, pivot: [4.0, 3.0, 1.25] };
    assert_eq!(document.next_view_3d_name("3D view"), "3D view 1");
    let furniture_off = LayerSwitches::from([("IfcFurniture".to_string(), false)]);
    let view = document.add_view_3d("3D view 1", camera, Some(section), furniture_off.clone(), Arc::default());
    assert_eq!(document.next_view_3d_name("3D view"), "3D view 2");
    // a name is the view's own among all views
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    assert!(!document.set_view_name(&view, "00"), "the floor plan's name");
    assert!(document.set_view_name(&view, "Entrance"));
    assert_eq!(document.view_name(&view), Some("Entrance"));
    let parallel = document.add_view_3d("entrance", Camera3d { perspective: false, ..camera }, None, LayerSwitches::new(), Arc::default());
    assert_eq!(document.view_name(&parallel), Some("entrance (2)"));
    // it looks again as it was left
    let turned = Camera3d { eye: [-10.0, 8.0, 30.0], ..camera };
    assert!(document.set_view_3d_camera(&view, turned, Some(section)));
    assert!(!document.set_view_3d_camera(&view, turned, Some(section)), "nothing changed");
    assert!(!document.set_view_3d_camera(&plan, turned, None), "a floor plan has no camera");
    let nodes: Vec<(String, Value)> =
        document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut again = Document::from_model(&model_with(&[("00", 0.0)]));
    again.adopt_ifcx(&nodes);
    assert_eq!(again.views_3d(), document.views_3d());
    assert_eq!(again.view_3d(&view).unwrap().camera, turned);
    assert_eq!(again.view_layers(&view), Some(&furniture_off));
    assert_eq!(again.view_3d(&parallel).unwrap().section, None);
    // what a view shows of the loads and results goes with it
    let shown = crate::structural::diagrams::Shown { deformed: true, plates: true, plate_value: 3, scale: 2.0, bands: 6, ..Default::default() };
    assert!(document.set_view_3d_analysis(&parallel, Some(shown)) && !document.set_view_3d_analysis(&parallel, Some(shown)));
    let nodes: Vec<(String, Value)> = document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut kept = Document::from_model(&model_with(&[("00", 0.0)]));
    kept.adopt_ifcx(&nodes);
    assert_eq!((kept.view_3d(&parallel).unwrap().analysis, kept.view_3d(&view).unwrap().analysis), (Some(shown), None));
    // a node without its camera is no 3D view; one without a field of view gets one
    let mut broken = nodes;
    for (path, attributes) in &mut broken {
        let Some(v) = attributes.get_mut("o3v::view::3d").and_then(|v| v.get_mut("camera")).and_then(Value::as_object_mut) else { continue };
        if *path == view { v.remove("eye"); } else { v.remove("fov"); }
    }
    let mut other = Document::from_model(&model_with(&[("00", 0.0)]));
    other.adopt_ifcx(&broken);
    assert_eq!(other.views_3d().len(), 1);
    assert_eq!(other.views_3d()[0].camera.fov, VIEW_3D_FOV);
    assert!(document.remove_view_3d(&view) && document.view_3d(&view).is_none());
}

#[test]
fn a_floor_plan_goes_with_its_level() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    document.add_level("Roof", 6.0).unwrap();
    let ground = document.levels()[0].path.clone();
    let roof = document.levels()[1].path.clone();
    document.add_plan(&ground).unwrap();
    document.add_plan(&roof).unwrap();
    document.remove_level(&roof);
    assert_eq!(document.plans().iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["00"]);
    // the model read again keeps the plan of a level it still has, not of one it lost
    document.recognise(&model_with(&[("00", 0.0), ("01", 3.0)]));
    assert_eq!(document.plans().len(), 1);
    document.recognise(&model_with(&[("01", 3.0)]));
    assert!(document.plans().is_empty());
}

#[test]
fn sheets_hold_floor_plans_that_move_on_the_paper() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0), ("01", 3.0)]));
    let sheet = document.add_sheet("Floor plans");
    let second = document.add_sheet("Details");
    let numbers: Vec<&str> = document.sheets().iter().map(|s| s.number.as_str()).collect();
    assert_eq!(numbers, ["A01", "A02"]);
    assert_eq!(document.sheet(&sheet).unwrap().paper, A3_LANDSCAPE);
    let ground = document.levels()[0].path.clone();
    let plan = document.add_plan(&ground).unwrap();
    assert_eq!(document.place_plan(&sheet, &plan), Some(0));
    assert_eq!(document.place_plan(&sheet, "no plan"), None);
    assert_eq!(document.place_plan("no sheet", &plan), None);
    let placed = &document.sheet(&sheet).unwrap().views[0];
    assert_eq!((placed.at, placed.scale), ([0.21, 0.1485], SHEET_SCALE));
    // moved, and kept on the paper
    assert!(document.move_placed(&sheet, 0, [0.1, 0.08]));
    assert_eq!(document.sheet(&sheet).unwrap().views[0].at, [0.1, 0.08]);
    assert!(document.move_placed(&sheet, 0, [-1.0, 9.0]));
    assert_eq!(document.sheet(&sheet).unwrap().views[0].at, [0.0, 0.297]);
    assert!(!document.move_placed(&sheet, 1, [0.1, 0.1]));
    // a removed plan leaves its sheets
    document.remove_plan(&plan);
    assert!(document.sheet(&sheet).unwrap().views.is_empty());
    assert!(document.remove_sheet(&second));
    assert_eq!(document.add_sheet("Again").len(), 36);
    assert_eq!(document.sheets()[1].number, "A02");
}

#[test]
fn a_level_mark_of_a_rule_is_known_in_the_file_and_the_users_once_moved() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let section = document.add_section("Section A", [0.0, 0.0], [8.0, 0.0], 6.0).unwrap();
    assert!(document.place_rule_level(&section, ("levels", 4, 0), [9.0, 3.0]) && document.place_rule_level(&section, ("levels", 5, 0), [9.0, 6.0]));
    // asked again it goes where it belongs now; one the user moved stays
    assert!(!document.place_rule_level(&section, ("levels", 4, 0), [9.0, 3.2]));
    assert!(document.move_note(&section, 1, [10.0, 6.0]) && !document.place_rule_level(&section, ("levels", 5, 0), [9.0, 6.5]));
    let nodes: Vec<(String, Value)> = document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut again = Document::from_model(&model_with(&[("00", 0.0)]));
    again.adopt_ifcx(&nodes);
    let marks = |d: &Document| d.view_notes(&section).unwrap().iter().map(|n| (n.at, n.text.clone(), n.rule.clone().map(|m| (m.element, m.by_hand)))).collect::<Vec<_>>();
    assert_eq!(marks(&again), [([9.0, 3.2], "+3.200".to_string(), Some((4, false))), ([10.0, 6.0], "+6.000".to_string(), Some((5, true)))]);
    // no rule asks for them any more: the user's stays, and one taken off does not come back
    assert_eq!(again.keep_rule_levels(&section, &[]), 1);
    assert!(again.remove_note(&section, 0) && !again.place_rule_level(&section, ("levels", 5, 0), [9.0, 6.0]));
}

#[test]
fn a_level_mark_says_its_height_follows_a_move_and_comes_back_from_the_file() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    let section = document.add_section("Section A", [0.0, 0.0], [8.0, 0.0], 6.0).unwrap();
    assert!(!document.add_level_mark(&plan, [1.0, 2.0]), "a floor plan has no heights");
    assert!(document.add_level_mark(&section, [1.0, 2.7]));
    let note = &document.view_notes(&section).unwrap()[0];
    assert_eq!((note.text.as_str(), note.level), ("+2.700", true));
    // moved: its text is the height it stands at; typed over: it is not
    assert!(document.move_note(&section, 0, [1.0, -0.0001]));
    assert_eq!(document.view_notes(&section).unwrap()[0].text, "+0.000");
    assert!(!document.set_note_text(&section, 0, "Roof"));
    assert!(document.move_note(&section, 0, [1.0, -1.25]));
    let nodes: Vec<(String, Value)> =
        document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut again = Document::from_model(&model_with(&[("00", 0.0)]));
    again.adopt_ifcx(&nodes);
    let back = &again.view_notes(&section).unwrap()[0];
    assert_eq!((back.text.as_str(), back.level, back.at), ("-1.250", true, [1.0, -1.25]));
}

#[test]
fn scale_paper_and_cut_can_change() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    let sheet = document.add_sheet("Plans");
    document.place_plan(&sheet, &plan).unwrap();
    assert!(document.set_scale(&sheet, 0, 50.0));
    assert!(!document.set_scale(&sheet, 0, 0.0));
    assert!(!document.set_scale(&sheet, 3, 50.0));
    assert_eq!(document.sheet(&sheet).unwrap().views[0].scale, 50.0);
    // a smaller paper keeps the view on it
    assert!(document.set_paper(&sheet, PAPERS[0].1));
    let s = document.sheet(&sheet).unwrap();
    assert_eq!((s.paper, s.views[0].at), ([0.297, 0.210], [0.21, 0.1485]));
    assert!(document.set_paper(&sheet, [0.1, 0.1]));
    assert_eq!(document.sheet(&sheet).unwrap().views[0].at, [0.1, 0.1]);
    assert!(!document.set_paper(&sheet, [0.0, 0.1]));
    // the cut, not below the view depth
    assert!(document.set_cut(&plan, 2.0));
    assert_eq!(document.plan_range(document.plan(&plan).unwrap()), Some((-PLAN_DEPTH, 2.0)));
    assert!(!document.set_cut(&plan, -0.5));
    assert!(!document.set_cut(&plan, f64::NAN));
}

#[test]
fn a_floor_plan_is_cropped_to_a_rectangle() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    assert!(document.set_crop(&plan, Some(([0.0, 0.0], [4.0, 3.0]))));
    assert_eq!(document.plan(&plan).unwrap().crop, Some(([0.0, 0.0], [4.0, 3.0])));
    assert!(!document.set_crop(&plan, Some(([0.0, 0.0], [0.05, 3.0]))), "under 10 cm");
    assert!(!document.set_crop(&plan, Some(([2.0, 0.0], [1.0, 3.0]))), "inside out");
    assert!(document.set_crop(&plan, None));
    assert_eq!(document.plan(&plan).unwrap().crop, None);
}

#[test]
fn sections_look_left_of_their_line_and_take_dimensions() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    assert_eq!(document.next_section_name("Section"), "Section A");
    let a = document.add_section("Section A", [0.0, 2.0], [8.0, 2.0], 20.0).unwrap();
    assert_eq!(document.next_section_name("Section"), "Section B");
    assert_eq!(document.add_section("Too short", [0.0, 0.0], [0.05, 0.0], 20.0), None);
    let s = document.section(&a).unwrap();
    assert_eq!(s.axes(), ([1.0, 0.0], [-0.0, 1.0]));
    assert_eq!(document.view_name(&a), Some("Section A"));
    assert!(document.add_dimension(&a, [0.0, 0.0], [0.0, 3.0]));
    assert!(document.set_crop(&a, Some(([0.0, -0.5], [8.0, 4.0]))));
    let (dimensions, crop) = document.view_marks(&a).unwrap();
    assert_eq!((dimensions.len(), crop), (1, Some(([0.0, -0.5], [8.0, 4.0]))));
    // on a sheet, then gone with its section
    let sheet = document.add_sheet("Sections");
    assert_eq!(document.place_plan(&sheet, &a), Some(0));
    assert!(document.remove_section(&a));
    assert!(document.sheet(&sheet).unwrap().views.is_empty());
}

#[test]
fn authored_dimension_chains_keep_real_witness_origins_and_separate_outer_lines() {
    let model = model_with(&[("00",0.)]);
    let node = json!({"o3v::view::plan":{
        "level":"00", "name":"Layout", "drawing":"pile-plan", "dimensions":[
            [[0.,3.],[2.,3.]], [[2.,3.],[5.,3.]], [[0.,5.],[5.,5.]]],
        "presentation":{"dimensionChains":[
            {"axis":0,"offset":3.,"references":[[0.,1.],[2.,0.],[5.,1.]],"firstDimension":0,"segments":2},
            {"axis":0,"offset":5.,"references":[[0.,1.],[5.,1.]],"firstDimension":2,"segments":1}]},
        "lines":[[[2.,2.8],[2.,3.1]], [[0.,0.],[5.,0.]]]
    }});
    let mut doc = Document::from_model(&model);
    doc.adopt_ifcx(&[("layout".into(),node)]);
    let plan = doc.plan("layout").unwrap();
    assert_eq!(plan.lines.len(),1);
    assert_eq!(plan.dimensions.len(),2);
    assert_eq!(plan.dimensions[1].measured_ends(),[[0.,5.],[5.,5.]]);
    let spans = plan.dimensions[0].intervals().collect::<Vec<_>>();
    assert_eq!(spans[1], ([[2.,0.],[5.,1.]], [[2.,3.],[5.,3.]]));
    assert_eq!(plan.dimensions[0].paper_offset(),0.);
    let nodes = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
    let mut again = Document::from_model(&model);
    again.adopt_ifcx(&nodes);
    assert_eq!(again.plan("layout").unwrap().dimensions, plan.dimensions);
}

#[test]
fn station_rounding_keeps_published_intervals_consistent_with_their_references() {
    let model = model_with(&[("00",0.)]);
    let mut doc = Document::from_model(&model);
    let plan = doc.add_plan(&doc.levels()[0].path.clone()).unwrap();
    assert!(doc.add_dimension_chain(&plan, &[[-44.,1.2],[-42.7308,1.2],[-41.0385,1.2]]));
    let d = &doc.plan(&plan).unwrap().dimensions[0];
    let office = DimensionStyle::from_ifcx(&json!({"name":"3BM ronde stip"})).unwrap();
    let values = |style: &DimensionStyle| d.intervals().map(|(_, [a,b])| style.figure(d.interval_value(a,b,style))).collect::<Vec<_>>();
    assert_eq!(values(&office), ["1269","1693"]);
    assert_eq!(values(&DimensionStyle::standard()), ["1269","1692"]);
    assert!((d.length()-2.9615).abs()<1e-9);
}

#[test]
fn an_explicit_negative_chain_stays_on_its_line_after_edits_and_its_total_is_further_out() {
    let model = model_with(&[("00",0.)]);
    let mut doc = Document::from_model(&model);
    let plan = doc.add_plan(&doc.levels()[0].path.clone()).unwrap();
    assert!(doc.add_dimension_chain(&plan,&[[0.,0.],[2.,0.],[4.,0.]]));
    let c = doc.dimension_mut(&plan,0).unwrap().chain.as_mut().unwrap();
    c.baseline = Some([0.,-2.]);
    c.offset = 0.;
    assert!(doc.add_dimension_chain_total(&plan,0));
    assert_eq!(doc.plan(&plan).unwrap().dimensions[1].paper_offset(),-0.008);
    assert!(doc.insert_dimension_reference(&plan,0,[5.,1.],None));
    assert!(doc.remove_dimension_reference(&plan,0,0));
    assert!(doc.remove_dimension_reference(&plan,0,0));
    let d = doc.dimension_mut(&plan,0).unwrap();
    d.order_references();
    assert_eq!(d.measured_ends(), [[4.,-2.],[5.,-2.]]);
    assert!(doc.flip_dimension(&plan,0));
    assert_eq!(doc.plan(&plan).unwrap().dimensions[0].measured_ends(), [[5.,3.],[4.,3.]]);
    let nodes = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
    let mut again = Document::from_model(&model);
    again.adopt_ifcx(&nodes);
    assert_eq!(again.plan(&plan).unwrap().dimensions, doc.plan(&plan).unwrap().dimensions);
    assert!(again.flip_dimension(&plan,0));
    assert_eq!(again.plan(&plan).unwrap().dimensions[0].measured_ends(), [[4.,-2.],[5.,-2.]]);
}

#[test]
fn dimension_chain_edits_keep_order_anchors_and_independent_totals_on_reopen() {
    let model = model_with(&[("00", 0.0)]);
    let mut doc = Document::from_model(&model);
    let plan = doc.add_plan(&doc.levels()[0].path.clone()).unwrap();
    assert!(doc.add_dimension_chain(&plan, &[[0.,0.], [2.,0.], [6.,0.]]));
    let anchor = Some(Anchor { element: 15, point: 0, offset: [0.,0.], lost: false, side: 0, grid: false });
    assert!(doc.insert_dimension_reference(&plan, 0, [3.,1.], anchor));
    assert!(!doc.insert_dimension_reference(&plan, 0, [3.,2.], None));
    assert!(doc.remove_dimension_reference(&plan, 0, 1));
    assert!(doc.add_dimension_chain_total(&plan, 0));
    assert!(doc.flip_dimension(&plan, 0));
    let ds = &doc.plan(&plan).unwrap().dimensions;
    assert_eq!(ds[0].references().collect::<Vec<_>>(), [([6.,0.],None), ([3.,1.],anchor), ([0.,0.],None)]);
    let nodes = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
    let mut again = Document::from_model(&model);
    again.adopt_ifcx(&nodes);
    assert_eq!(&again.plan(&plan).unwrap().dimensions, ds);
    assert!(again.remove_dimension_reference(&plan, 0, 1));
    assert!(!again.remove_dimension_reference(&plan, 0, 1));
}

#[test]
fn a_figure_moved_along_its_line_and_a_ring_style_come_back_from_a_file() {
    let mut doc = Document::default();
    doc.add_level("Ground", 0.0).unwrap();
    let level = doc.levels()[0].path.clone();
    let plan = doc.add_plan(&level).unwrap();
    let ring = DimensionStyle { name: "Ring".into(), tick: Tick::Ring, witness_lines: false, overshoot: 0.0018, label_gap: 0.00186, opaque: true, ..DimensionStyle::standard() };
    doc.set_dimension_style(ring.clone());
    let mut chain = Dimension { chain: None, from: [0.0, 0.0], to: [3.0, 0.0], style: 1, anchors: [None, None] };
    chain.set_references(&[([0.0, 0.0], None), ([1.0, 0.0], None), ([3.0, 0.0], None)], [1.0, 0.0]);
    assert!(chain.set_figure_shift(0, -0.004));
    assert!(!chain.set_figure_shift(2, 0.001), "there are two figures");
    // as long as it measures the same stretches the figure stays where it was put
    let refs: Vec<_> = chain.references().collect();
    chain.set_references(&refs, [1.0, 0.0]);
    assert_eq!((chain.figure_shift(0), chain.figure_shift(1)), (-0.004, 0.0));
    doc.plans[0].dimensions.push(chain.clone());

    let nodes: Vec<(String, Value)> = doc.ifcx_drawing_nodes().iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut read = Document::default();
    read.add_level("Ground", 0.0).unwrap();
    read.adopt_ifcx(&nodes);
    let back = &read.plan(&plan).unwrap().dimensions[0];
    assert_eq!(back, &chain);
    assert_eq!(read.dimension_style(back.style), &ring);
    // back in the middle nothing of it is kept
    assert!(chain.set_figure_shift(0, 0.0));
    assert_eq!(chain.figure_shift(0), 0.0);
}

#[test]
fn floor_plans_keep_their_dimensions() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    assert!(document.add_dimension(&plan, [0.0, 0.0], [3.6, 0.0]));
    assert!(document.add_dimension(&plan, [0.0, 0.0], [3.0, 4.0]));
    assert!(!document.add_dimension(&plan, [1.0, 1.0], [1.0, 1.0005]), "less than a millimetre");
    assert!(!document.add_dimension(&plan, [0.0, f64::NAN], [1.0, 1.0]));
    assert!(!document.add_dimension("no plan", [0.0, 0.0], [1.0, 0.0]));
    let lengths: Vec<f64> = document.plan(&plan).unwrap().dimensions.iter().map(Dimension::length).collect();
    assert_eq!(lengths, [3.6, 5.0]);
    assert!(document.flip_dimension(&plan, 1));
    assert_eq!(document.plan(&plan).unwrap().dimensions[1], Dimension { from: [3.0, 4.0], to: [0.0, 0.0], style: 0, anchors: [None, None], chain: None });
    assert!(!document.flip_dimension(&plan, 9));
    assert!(document.remove_dimension(&plan, 0));
    assert!(!document.remove_dimension(&plan, 5));
    assert_eq!(document.plan(&plan).unwrap().dimensions.len(), 1);
}

#[test]
fn a_linear_dimension_measures_level_or_plumb_and_not_the_slant() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    let style = document.dimension_styles()[0].clone();
    let said = |document: &Document, k: usize| {
        let d = &document.view_marks(&plan).unwrap().0[k];
        let (_, [a, b]) = d.intervals().next().unwrap();
        (d.axis(), d.interval_value(a, b, &style), d.length())
    };
    // a wall drawn 6 m long and 3 cm off true: it says 6 m, level
    assert!(document.add_linear_dimension(&plan, [1.0, 2.0], [7.0, 2.03]));
    let (axis, value, length) = said(&document, 0);
    assert_eq!(axis, [1.0, 0.0]);
    assert!((value - 6.0).abs() < 1e-9 && (length - 6.0).abs() < 1e-9, "{value} {length}");
    // the aligned one says the slant
    assert!(document.add_dimension(&plan, [1.0, 2.0], [7.0, 2.03]));
    assert!((said(&document, 1).1 - 6.0f64.hypot(0.03)).abs() < 1e-9);
    // further apart in y: plumb, and downwards when the second point is the lower one
    assert!(document.add_linear_dimension(&plan, [3.0, 9.0], [3.5, 1.0]));
    let (axis, value, _) = said(&document, 2);
    assert_eq!(axis, [0.0, -1.0]);
    assert!((value - 8.0).abs() < 1e-9, "{value}");
    // points level already: the plain dimension, which a file gives back the same
    assert!(document.add_linear_dimension(&plan, [0.0, 5.0], [4.0, 5.0]));
    assert!(document.view_marks(&plan).unwrap().0[3].chain.is_none());
    // no distance, no dimension
    assert!(!document.add_linear_dimension(&plan, [2.0, 2.0], [2.0, 2.0]));
    assert_eq!(document.view_marks(&plan).unwrap().0.len(), 4);
}

#[test]
fn a_line_drawn_on_a_view_is_cut_in_two_and_its_shape_goes_along() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    let square = [[[0.0, 0.0], [4.0, 0.0]], [[4.0, 0.0], [4.0, 2.0]], [[4.0, 2.0], [0.0, 2.0]], [[0.0, 2.0], [0.0, 0.0]]];
    document.add_view_lines(&plan, &[[[5.0, 5.0], [9.0, 5.0]]]);
    document.add_view_shape(&plan, ShapeKind::Rectangle, &square);
    document.add_view_lines(&plan, &[[[0.0, 9.0], [1.0, 9.0]]]);
    // the line alone: two lines that meet at the point of it nearest the click
    assert_eq!(document.split_view_line(&plan, 0, [6.0, 5.4]), Some(1));
    assert_eq!(document.view_lines(&plan)[..2], [[[5.0, 5.0], [6.0, 5.0]], [[6.0, 5.0], [9.0, 5.0]]]);
    // the shapes after it count from where their lines are now
    assert_eq!(document.shape_of(&plan, 2), (2..6, Some(ShapeKind::Rectangle)));
    // a side of the rectangle: one line more in its shape, which is a polyline now
    assert_eq!(document.split_view_line(&plan, 2, [1.0, 0.0]), Some(3));
    assert_eq!(document.shape_of(&plan, 3), (2..7, Some(ShapeKind::Polyline)));
    assert_eq!(document.view_lines(&plan)[2..4], [[[0.0, 0.0], [1.0, 0.0]], [[1.0, 0.0], [4.0, 0.0]]]);
    assert_eq!(document.view_lines(&plan)[7], [[0.0, 9.0], [1.0, 9.0]], "the line after it is as it was");
    assert_eq!(document.shape_of(&plan, 7), (7..8, None));
    // at an end, or beside no line: nothing
    assert_eq!(document.split_view_line(&plan, 7, [0.0, 9.0]), None);
    assert_eq!(document.split_view_line(&plan, 40, [0.0, 0.0]), None);
    assert_eq!(document.view_lines(&plan).len(), 8);
}

#[test]
fn lines_drawn_on_a_view_are_joined_made_longer_and_stretched() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    document.add_view_lines(&plan, &[[[0.0, 0.0], [1.0, 0.0]], [[3.0, 0.0], [2.0, 0.0]], [[3.0, 2.0], [3.0, 0.0]], [[9.0, 9.0], [8.0, 9.0]]]);
    // two in line with a gap between them: one line; with a line that meets nothing: no
    assert_eq!(document.join_view_lines(&plan, 0, &[1]), Some(2));
    assert_eq!(document.view_lines(&plan), [[[3.0, 2.0], [3.0, 0.0]], [[9.0, 9.0], [8.0, 9.0]], [[0.0, 0.0], [3.0, 0.0]]]);
    assert_eq!(document.shape_of(&plan, 2), (2..3, None));
    assert_eq!(document.join_view_lines(&plan, 0, &[1]), None);
    assert_eq!(document.join_view_lines(&plan, 0, &[]), None);
    assert_eq!(document.view_lines(&plan).len(), 3, "nothing changed");
    // two that meet in a corner: a polyline, whichever way each was drawn
    assert_eq!(document.join_view_lines(&plan, 2, &[0]), Some(1));
    assert_eq!(document.shape_of(&plan, 1), (1..3, Some(ShapeKind::Polyline)));
    assert_eq!(document.view_lines(&plan)[1..], [[[0.0, 0.0], [3.0, 0.0]], [[3.0, 0.0], [3.0, 2.0]]]);
    // longer at the loose end clicked, and shorter; not at the corner, and not to nothing
    assert!(document.lengthen_view_line(&plan, 1, [0.2, 0.1], 0.5));
    assert_eq!(document.view_lines(&plan)[1], [[-0.5, 0.0], [3.0, 0.0]]);
    assert!(!document.lengthen_view_line(&plan, 1, [2.9, 0.0], 0.5));
    assert!(document.lengthen_view_line(&plan, 0, [8.1, 9.0], -0.25));
    assert_eq!(document.view_lines(&plan)[0], [[9.0, 9.0], [8.25, 9.0]]);
    assert!(!document.lengthen_view_line(&plan, 0, [8.1, 9.0], -5.0));
    // a rectangle and a circle beside each other: a box over the right half of the one
    let square = [[[10.0, 0.0], [14.0, 0.0]], [[14.0, 0.0], [14.0, 2.0]], [[14.0, 2.0], [10.0, 2.0]], [[10.0, 2.0], [10.0, 0.0]]];
    document.add_view_shape(&plan, ShapeKind::Rectangle, &square);
    let ring: Vec<[[f64; 2]; 2]> = [[13.0, 1.0], [15.0, 3.0], [17.0, 1.0]].windows(2).map(|w| [w[0], w[1]]).collect();
    document.add_view_shape(&plan, ShapeKind::Arc, &ring);
    let ends = document.ends_to_stretch(&plan, &|p| p[0] > 12.0 && p[0] < 16.0);
    assert_eq!(ends, [(3, 1), (4, 0), (4, 1), (5, 0)], "of the arc one end lies outside: none of it");
    assert!(document.stretch_view_lines(&plan, &ends, [1.0, 0.0]));
    assert_eq!(document.view_lines(&plan)[3..7], [[[10.0, 0.0], [15.0, 0.0]], [[15.0, 0.0], [15.0, 2.0]], [[15.0, 2.0], [10.0, 2.0]], [[10.0, 2.0], [10.0, 0.0]]]);
    assert_eq!(document.shape_of(&plan, 3).1, Some(ShapeKind::Rectangle));
    // one corner of it alone: a polyline
    assert!(document.stretch_view_lines(&plan, &[(4, 1), (5, 0)], [0.0, 1.0]));
    assert_eq!(document.shape_of(&plan, 3).1, Some(ShapeKind::Polyline));
    assert!(!document.stretch_view_lines(&plan, &[], [1.0, 0.0]));
}

#[test]
fn the_shapes_drawn_on_a_view_are_runs_of_its_lines_and_are_saved_in_ifcx() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    let section = document.add_section("Section A", [0.0, 2.0], [8.0, 2.0], 20.0).unwrap();
    let square = [[[0.0, 0.0], [1.0, 0.0]], [[1.0, 0.0], [1.0, 1.0]], [[1.0, 1.0], [0.0, 1.0]], [[0.0, 1.0], [0.0, 0.0]]];
    assert_eq!(document.add_view_lines(&plan, &[[[5.0, 5.0], [6.0, 5.0]]]), 1);
    assert_eq!(document.add_view_shape(&plan, ShapeKind::Rectangle, &square), 4);
    // a shape of one line is that line, and a line without length is no line
    assert_eq!(document.add_view_shape(&plan, ShapeKind::Polyline, &[[[7.0, 7.0], [8.0, 7.0]], [[8.0, 7.0], [8.0, 7.0]]]), 1);
    assert_eq!(document.add_view_shape(&plan, ShapeKind::Arc, &square[..2]), 2);
    assert_eq!(document.add_view_shape(&section, ShapeKind::Polyline, &square[..3]), 3);
    assert_eq!(document.add_view_shape("no view", ShapeKind::Circle, &square), 0);
    let runs = |d: &Document, view: &str| d.view_shapes(view).iter().map(|s| (s.kind, s.run())).collect::<Vec<_>>();
    assert_eq!(runs(&document, &plan), [(ShapeKind::Rectangle, 1..5), (ShapeKind::Arc, 6..8)]);
    assert_eq!(document.shape_of(&plan, 5), (5..6, None));
    assert_eq!(document.shape_of(&plan, 7), (6..8, Some(ShapeKind::Arc)));
    // saved with the drawings and taken over again; the lines are what a reader without
    // shapes sees
    let nodes: Vec<(String, Value)> =
        document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let written = &nodes.iter().find(|(path, _)| *path == plan).unwrap().1["o3v::view::plan"];
    // (an arc also says what it is an arc of, after its run)
    let run = |i: usize| json!([written["shapes"][i][0], written["shapes"][i][1], written["shapes"][i][2]]);
    assert_eq!((run(0), run(1)), (json!(["rectangle", 1, 4]), json!(["arc", 6, 2])));
    assert!(written["shapes"][1][3]["radius"].as_f64().is_some_and(|r| r > 0.0));
    assert_eq!(written["lines"].as_array().unwrap().len(), 8);
    let mut again = Document::from_model(&model_with(&[("00", 0.0)]));
    again.adopt_ifcx(&nodes);
    assert_eq!(runs(&again, &plan), runs(&document, &plan));
    assert_eq!(runs(&again, &section), [(ShapeKind::Polyline, 0..3)]);
    // (an arc is made again from what it is an arc of: the same lines but for the last digit)
    let (read, drawn) = (again.view_lines(&plan), document.view_lines(&plan));
    assert_eq!(read.len(), drawn.len());
    assert!(read.iter().zip(drawn.iter()).all(|(a, b)| (0..2).all(|i| (0..2).all(|k| (a[i][k] - b[i][k]).abs() < 1e-9))), "{read:?}");
    // a view without shapes writes none, and runs that do not fit its lines are not read
    let bare = document.add_plan(&level).unwrap();
    let nodes = document.ifcx_drawing_nodes();
    let node = nodes.iter().find(|n| n["path"] == bare.as_str()).unwrap();
    assert!(node["attributes"]["o3v::view::plan"].get("shapes").is_none());
    let mut odd: Vec<(String, Value)> = nodes.iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let at = odd.iter().position(|(path, _)| *path == plan).unwrap();
    odd[at].1["o3v::view::plan"]["shapes"] = json!([["rectangle", 1, 4], ["circle", 3, 2], ["arc", 6, 9], ["blob", 5, 1]]);
    let mut again = Document::from_model(&model_with(&[("00", 0.0)]));
    again.adopt_ifcx(&odd);
    assert_eq!(runs(&again, &plan), [(ShapeKind::Rectangle, 1..5)], "one that overlaps, one past the end and one of no kind are left out");
    // removing a line of a shape removes the shape; the ones after it count on
    assert!(document.remove_view_line(&plan, 2));
    assert_eq!(runs(&document, &plan), [(ShapeKind::Arc, 2..4)]);
    assert!(document.remove_view_line(&plan, 0));
    assert_eq!(runs(&document, &plan), [(ShapeKind::Arc, 1..3)]);
    assert!(document.remove_view_line(&plan, 2));
    assert!(document.view_shapes(&plan).is_empty() && document.view_lines(&plan).len() == 1);
    assert!(!document.remove_view_line(&plan, 4));
}

#[test]
fn used_sounding_is_projected_once_on_reopen_and_export() {
    let model = model_with(&[("00", 0.0)]);
    let mut doc = Document::from_model(&model);
    let plan = doc.add_plan(&doc.levels()[0].path.clone()).unwrap();
    // Delivered RD position of the public BRO fixture in bim-civil.
    let id = "CPT000000000785";
    doc.plans[0].presentation = json!({"rd_origin":[155000.,463000.], "crs":"EPSG:28992", "rd_unit":"metre",
        "rd_rotation_degrees":90.0, "soundings":[{"id":id,"rd":[154652.,463125.],"crs":"EPSG:28992","source":"BRO"}]});
    let nodes = |doc: &Document| doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
    let mut reopened = Document::from_model(&model);
    reopened.adopt_ifcx(&nodes(&doc));
    for _ in 0..2 {
        let symbol = reopened.view_symbols(&plan);
        assert_eq!(symbol.len(), 34);
        let [a,b] = symbol[32];
        assert!(((a[0]+b[0])/2.0-125.).abs()<1e-8 && (a[1]-348.).abs()<1e-8);
        assert_eq!(reopened.view_tags(&plan).iter().filter(|n| n.text==id).count(),1);
        reopened.set_plan_tags(|_| (vec![],vec![]));
    }
    let drawing = crate::drawing2d::view_drawing(&reopened,&plan,&Default::default(),&Default::default()).unwrap();
    assert!(drawing.texts.iter().any(|t| t.text == id));
    assert!(drawing.lines.len() >= 34);
    // Documents with a manually drawn and labelled cross keep one marker.
    let arms = reopened.view_symbols(&plan)[32..].to_vec();
    reopened.add_view_lines(&plan,&arms);
    reopened.add_note(&plan,[126.,348.],id);
    let mut legacy = Document::from_model(&model);
    legacy.adopt_ifcx(&nodes(&reopened));
    assert!(legacy.view_tags(&plan).is_empty() && legacy.view_symbols(&plan).is_empty());
    assert_eq!(legacy.view_lines(&plan).len(),2);
    assert_eq!(legacy.view_notes(&plan).unwrap()[0].text,id);
}

#[test]
fn views_keep_their_notes_and_save_them_in_ifcx() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    let section = document.add_section("Section A", [0.0, 2.0], [8.0, 2.0], 20.0).unwrap();
    assert!(document.add_note(&plan, [1.0, 2.0], "Kitchen"));
    assert!(document.add_note(&plan, [4.0, 2.0], "Hall"));
    assert!(document.add_note(&section, [0.5, 3.0], "Roof +3.000"));
    assert!(!document.add_note(&plan, [1.0, 1.0], "  "), "no text");
    assert!(!document.add_note(&plan, [f64::NAN, 1.0], "x"));
    assert!(!document.add_note("no view", [1.0, 1.0], "x"));
    assert!(document.move_note(&plan, 1, [5.0, 2.5]));
    assert!(document.set_note_text(&plan, 1, "Hall 2"));
    assert!(!document.set_note_text(&plan, 1, ""), "a note keeps a text");
    assert!(!document.move_note(&plan, 7, [0.0, 0.0]));
    let notes = document.view_notes(&plan).unwrap();
    assert_eq!(notes, [Note { at: [1.0, 2.0], text: "Kitchen".into(), size: NOTE_HEIGHT, align: Align::Left, angle: 0.0, face: Default::default(), level: false, ty: None, rule: None }, Note { at: [5.0, 2.5], text: "Hall 2".into(), size: NOTE_HEIGHT, align: Align::Left, angle: 0.0, face: Default::default(), level: false, ty: None, rule: None }]);
    assert!(document.remove_note(&plan, 0));
    assert!(!document.remove_note(&plan, 3));
    // saved with the drawings and taken over again
    let nodes: Vec<(String, Value)> =
        document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut again = Document::from_model(&model_with(&[("00", 0.0)]));
    again.adopt_ifcx(&nodes);
    assert_eq!(again.view_notes(&plan).unwrap(), [Note { at: [5.0, 2.5], text: "Hall 2".into(), size: NOTE_HEIGHT, align: Align::Left, angle: 0.0, face: Default::default(), level: false, ty: None, rule: None }]);
    assert_eq!(again.view_notes(&section).unwrap(), [Note { at: [0.5, 3.0], text: "Roof +3.000".into(), size: NOTE_HEIGHT, align: Align::Left, angle: 0.0, face: Default::default(), level: false, ty: None, rule: None }]);
}

#[test]
fn a_views_own_layers_are_saved_in_ifcx() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    let section = document.add_section("Section A", [0.0, 2.0], [8.0, 2.0], 20.0).unwrap();
    assert!(document.view_layers(&plan).unwrap().is_empty(), "a new view shows the layers as the model does");
    let switches = LayerSwitches::from([("IfcSpace".to_string(), true), ("IfcFurniture".to_string(), false)]);
    assert!(document.set_view_layers(&plan, switches.clone()));
    assert!(!document.set_view_layers(&plan, switches.clone()), "nothing changed");
    assert!(document.set_view_layers(&section, LayerSwitches::from([("IfcRoof".to_string(), false)])));
    assert!(!document.set_view_layers("no view", switches.clone()));
    use bim_library::drawing::Discipline;
    assert!(document.set_view_discipline(&plan, Some(Discipline::Architecture)));
    assert!(document.set_view_discipline(&section, Some(Discipline::Structure)));
    assert!(!document.set_view_discipline(&section, Some(Discipline::Structure)));
    let nodes: Vec<(String, Value)> =
        document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    let mut again = Document::from_model(&model_with(&[("00", 0.0)]));
    again.adopt_ifcx(&nodes);
    assert_eq!(again.view_layers(&plan), Some(&switches));
    assert_eq!(again.view_layers(&section), Some(&LayerSwitches::from([("IfcRoof".to_string(), false)])));
    assert_eq!(again.view_discipline(&plan), Some(Discipline::Architecture));
    assert_eq!(again.view_discipline(&section), Some(Discipline::Structure));
}

#[test]
fn a_view_is_renamed_and_looks_as_far_as_is_typed() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0), ("01", 3.0)]));
    let level = document.levels()[0].path.clone();
    let plan = document.add_plan(&level).unwrap();
    let section = document.add_section("Section A", [0.0, 2.0], [8.0, 2.0], 20.0).unwrap();
    assert!(document.set_view_name(&plan, " Ground floor "));
    assert_eq!(document.view_name(&plan), Some("Ground floor"));
    assert!(!document.set_view_name(&plan, "Ground floor"), "nothing changes");
    assert!(!document.set_view_name(&plan, "  "));
    assert!(!document.set_view_name(&section, "ground FLOOR"), "another view's name");
    assert!(document.set_view_name(&section, "Section 1"));
    assert_eq!(document.view_name(&section), Some("Section 1"));
    assert!(!document.set_view_name("no view", "X"));
    // a floor plan looks down to its level at least, and its cut stays above that
    assert!(document.set_view_depth(&plan, 0.0));
    assert!(!document.set_view_depth(&plan, 0.0), "nothing changes");
    // or to a height over it, which leaves the floor itself out
    assert!(document.set_view_depth(&plan, -0.1));
    assert!(!document.set_view_depth(&plan, -9.0), "the cut would be under it");
    assert!(document.set_view_depth(&plan, 0.0));
    assert!(!document.set_view_depth(&plan, f64::NAN));
    assert!(!document.set_cut(&plan, -0.5));
    assert!(document.set_view_depth(&plan, 1.0));
    assert!(document.set_cut(&plan, -0.5));
    assert!(!document.set_view_depth(&plan, 0.4), "the cut would be under it");
    assert_eq!(document.plan(&plan).unwrap().depth, 1.0);
    // a section looks beyond its line
    assert!(!document.set_view_depth(&section, 0.0));
    assert!(document.set_view_depth(&section, 5.0));
    assert_eq!(document.section(&section).unwrap().depth, 5.0);
    assert!(!document.set_view_depth("no view", 1.0));
}

#[test]
fn levels_are_ifcx_storey_nodes() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    document.add_level("01", 3.25).unwrap();
    let nodes = document.ifcx_nodes();
    assert_eq!(nodes.len(), 2);
    let node = &nodes[1];
    assert_eq!(node["path"], document.levels()[1].path.as_str());
    let attributes = &node["attributes"];
    assert_eq!(attributes["bsi::ifc::class"]["code"], "IfcBuildingStorey");
    assert_eq!(attributes["bsi::ifc::class"]["uri"], STOREY_URI);
    assert_eq!(attributes["bsi::ifc::prop::Name"], "01");
    assert_eq!(attributes["bsi::ifc::prop::Elevation"], 3.25);
    assert_eq!(attributes["usd::xformop"]["transform"][3], json!([0.0, 0.0, 3.25, 1.0]));
}

#[test]
fn an_anchor_to_a_wall_face_or_a_grid_line_keeps_its_kind_in_the_file() {
    let face = Anchor { element: 15, point: 1, offset: [0.5, 0.1], lost: false, side: -1, grid: false };
    let grid = Anchor { element: 2, point: 0, offset: [1.0, 0.0], lost: false, side: 0, grid: true };
    let plain = Anchor { element: 15, point: 0, offset: [0.0, 0.0], lost: false, side: 0, grid: false };
    for anchor in [face, grid, plain] {
        assert_eq!(Anchor::from_ifcx(&anchor.to_ifcx()), Some(anchor));
    }
    // an anchor of an older file has four numbers: neither a face nor a grid line
    assert_eq!(Anchor::from_ifcx(&plain.to_ifcx()).map(|a| (a.side, a.grid)), Some((0, false)));
    assert_eq!(plain.to_ifcx().as_array().map(Vec::len), Some(4));
}

#[test]
fn a_sections_line_depth_and_direction_can_be_changed() {
    let mut doc = Document::from_model(&model_with(&[("00", 0.0)]));
    let s = doc.add_section("Section A", [0., 0.], [4., 0.], 10.).unwrap();
    assert!(doc.set_section_depth(&s, 6.0));
    assert_eq!(doc.section(&s).unwrap().depth, 6.0);
    assert!(!doc.set_section_depth(&s, 0.0) && !doc.set_section_depth(&s, f64::NAN) && !doc.set_section_depth("none", 3.0));
    // turned to run north from (1, 1): its u now runs up the plan
    assert!(doc.set_section_line(&s, [1., 1.], [1., 5.]));
    assert_eq!(doc.section(&s).unwrap().axes().0, [0., 1.]);
    assert!(!doc.set_section_line(&s, [1., 1.], [1., 1.05]), "a line under 10 cm is refused");
    assert_eq!((doc.section(&s).unwrap().from, doc.section(&s).unwrap().depth), ([1., 1.], 6.0));
}

#[test]
fn a_section_that_looks_the_other_way_keeps_what_is_drawn_on_it_in_place() {
    let mut doc = Document::from_model(&model_with(&[("00", 0.0)]));
    // a line 4 m long: u runs 0 to 4
    let s = doc.add_section("Section A", [1., 1.], [1., 5.], 10.).unwrap();
    assert!(doc.add_dimension(&s, [0.5, 1.0], [3.0, 2.0]));
    assert!(doc.add_note(&s, [1.0, 2.0], "A"));
    assert!(doc.flip_section(&s));
    let section = doc.section(&s).unwrap();
    // it runs the other way now, so it looks the other way
    assert_eq!((section.from, section.to), ([1., 5.], [1., 1.]));
    assert_eq!(section.axes().1, [1., 0.], "it looks east now, it looked west");
    // u counts from the other end: 0.5 is 3.5, 3 is 1, and the dimension stays the same length
    let d = &section.dimensions[0];
    assert_eq!((d.from, d.to), ([1.0, 2.0], [3.5, 1.0]));
    assert!((d.length() - 2.5_f64.hypot(1.0)).abs() < 1e-9);
    assert_eq!(section.notes[0].at, [3.0, 2.0]);
    // flipped again, everything is where it was
    assert!(doc.flip_section(&s));
    let d = &doc.section(&s).unwrap().dimensions[0];
    assert_eq!((d.from, d.to), ([0.5, 1.0], [3.0, 2.0]));
    assert_eq!(doc.section(&s).unwrap().notes[0].at, [1.0, 2.0]);
    assert!(!doc.flip_section("none"));
}

#[test]
fn a_section_named_with_its_letter_twice_has_it_once_at_each_end() {
    let mut doc = Document::default();
    for (name, mark) in [("Section A", "A"), ("Doorsnede A-A", "A"), ("Section 12-12", "12"), ("Section A-B", "A-B"), ("Section -", "-")] {
        let path = doc.add_section(name, [0.0, 0.0], [5.0, 0.0], 1.0).expect("a section");
        assert_eq!(doc.section(&path).unwrap().mark(), mark, "{name}");
    }
}

#[test]
fn a_level_mark_keeps_the_basis_it_was_made_on() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0)]));
    let level = document.levels()[0].path.clone();
    let _ = document.add_plan(&level);
    let section = document.add_section("Section A", [0.0, 0.0], [8.0, 0.0], 6.0).unwrap();
    document.set_reference_height(Some(1.25)).unwrap();
    assert!(document.add_level_mark_as(&section, [1.0, 2.7], Some(bim_core::LevelBasis::Nap)));
    assert!(document.add_level_mark(&section, [2.0, 2.7]));
    let texts = |d: &Document| d.view_notes(&section).unwrap().iter().map(|n| n.text.clone()).collect::<Vec<_>>();
    assert_eq!(texts(&document), ["NAP +3.950", "+2.700"]);
    assert_eq!(level_text_basis("NAP +3.950"), bim_core::LevelBasis::Nap);
    assert_eq!(level_text_basis("+2.700 = NAP +3.950"), bim_core::LevelBasis::Both);
    assert!(document.set_level_mark_basis(&section, 1, bim_core::LevelBasis::Both));
    assert!(!document.set_level_mark_basis(&section, 1, bim_core::LevelBasis::Both), "it says so already");
    // moved or with another zero above NAP, each says its height on its own basis
    assert!(document.move_note(&section, 0, [1.0, 1.0]));
    document.set_reference_height(Some(0.5)).unwrap();
    assert_eq!(texts(&document), ["NAP +1.500", "+2.700 = NAP +3.200"]);
    // the document's basis chosen anew is for every mark
    document.set_level_basis(bim_core::LevelBasis::Peil);
    assert_eq!(texts(&document), ["+1.000", "+2.700"]);
    // and the basis comes back from the file with the text
    let nodes: Vec<(String, Value)> = document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    assert!(!nodes.is_empty());
}

#[test]
fn a_level_is_copied_to_a_height_with_a_name_of_its_own() {
    let mut document = Document::from_model(&model_with(&[("00", 0.0), ("01", 3.0)]));
    let first = document.levels()[1].path.clone();
    let up = document.copy_level(&first, 6.0, "copy").unwrap();
    assert_eq!((document.levels()[up].name.as_str(), document.levels()[up].elevation), ("01 copy", 6.0));
    assert!(document.levels()[up].added, "a copy can be removed again");
    let down = document.copy_level(&first, -1.5, "copy").unwrap();
    assert_eq!((document.levels()[down].name.as_str(), document.levels()[down].elevation), ("01 copy 2", -1.5));
    assert_eq!(document.levels().iter().map(|l| l.elevation).collect::<Vec<_>>(), [-1.5, 0.0, 3.0, 6.0], "low to high");
    assert_eq!(document.copy_level(&first, f64::NAN, "copy"), Err(LevelError::BadElevation));
    assert!(document.copy_level("no level", 1.0, "copy").is_err());
}

/// The document of what is written of `document` and read again.
fn through_a_file(model: &Model, document: &Document) -> Document {
    let mut bytes = Vec::new();
    crate::export::ifcx::write(model, document, "house.ifcx", &mut bytes).unwrap();
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let read = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("the file");
    Document::from_model(&read)
}

/// Everything of `now` is as in `was`: all a document keeps in a file.
fn the_same(was: &Document, now: &Document, what: &str) {
    let levels = |d: &Document| d.levels.iter().map(|l| (l.path.clone(), l.name.clone(), l.elevation, l.area)).collect::<Vec<_>>();
    assert_eq!(levels(now), levels(was), "{what}: levels");
    assert_eq!(now.plans, was.plans, "{what}: plans");
    assert_eq!(now.sections, was.sections, "{what}: sections");
    assert_eq!(now.views_3d, was.views_3d, "{what}: 3D views");
    assert_eq!(now.sheets, was.sheets, "{what}: sheets");
    assert_eq!(now.dimensions_3d, was.dimensions_3d, "{what}: 3D dimensions");
    assert_eq!(now.pile_high_water, was.pile_high_water, "{what}: pile numbers");
    assert_eq!(now.project_fields, was.project_fields, "{what}: project fields");
    assert_eq!(now.project_address, was.project_address, "{what}: address");
    assert_eq!((&now.phases, &now.phase_work, &now.phase_detail), (&was.phases, &was.phase_work, &was.phase_detail), "{what}: phases");
    assert_eq!(now.parameters, was.parameters, "{what}: parameters");
    assert_eq!(now.dimension_styles, was.dimension_styles, "{what}: dimension styles");
    assert_eq!(now.label_types, was.label_types, "{what}: label types");
    assert_eq!(now.annotation_types, was.annotation_types, "{what}: annotation types");
    assert_eq!(now.heights(), was.heights(), "{what}: heights");
    assert_eq!(now.bar_rules, was.bar_rules, "{what}: bar rules");
}

/// A thing a document can hold, by name, and what puts it there.
type Holds = (&'static str, fn(&mut Document));

/// What a document holds beside its views and sheets.
const OF_THE_PROJECT: [Holds; 16] = [
    ("a level", |d| {
        d.add_level("Attic", 26.255).unwrap();
    }),
    ("the area of a level", |d| {
        let path = d.levels()[1].path.clone();
        assert!(d.set_level_area(&path, Some([[0.0, 0.0], [12.5, 8.0]])));
    }),
    ("the reference height", |d| d.set_reference_height(Some(1.25)).unwrap()),
    ("the height of the ground", |d| d.set_ground_height(Some(-0.05)).unwrap()),
    ("the basis of heights", |d| d.set_level_basis(bim_core::LevelBasis::Both)),
    ("bar rules", |d| assert!(d.set_bar_rules(bim_core::reinforcement::detailing::Detailing { life: 100.0, plate: true, controlled: true, ..Default::default() }))),
    ("phases", |d| {
        d.set_phases(vec!["Now".into(), "Piles".into(), "New".into()]);
        assert!(d.set_phase_of_work("driving", "Piles") || d.phase_work.is_empty());
        assert!(d.set_phase_detail("Now", Some(bim_library::template::Detail::Outline)));
    }),
    ("a parameter", |d| d.ask("IfcWall", "Supplier", true)),
    ("the last pile number", |d| d.pile_high_water = 12),
    ("the address", |d| d.project_address = "Somewhere 1".into()),
    ("a 3D dimension", |d| d.dimensions_3d = Arc::new(vec![Dimension3d { view: None, start: [0.0; 3], end: [1.5, 0.0, 0.0], offset: [0.0, 0.5, 0.0], extensions: vec![([0.0; 3], [0.0, 0.5, 0.0])] }])),
    ("a dimension style", |d| {
        d.set_dimension_style(DimensionStyle { name: "Fine".into(), size: 0.0018, decimals: 1, overshoot: 0.001, opaque: true, ..DimensionStyle::standard() });
    }),
    ("a label type", |d| d.set_label_type(LabelType { name: "Doors".into(), prefix: "D ".into(), ..LabelType::defaults().remove(2) })),
    ("a text type", |d| d.set_text_type(TextType { name: "Large".into(), size: 0.005, face: Default::default(), align: Align::Center })),
    ("a line type", |d| d.set_line_type_values(LineType { name: "Hidden".into(), style: Some("dashed".into()) })),
    ("types of sections, grids and titles", |d| {
        d.set_section_type_values(SectionType { name: "Close".into(), kind: SectionKind::Section, depth: 2.0, scale: 20.0 });
        d.set_grid_type_values(GridType { name: "Short".into(), bubble: 5.0, extension: 0.5 });
        assert!(d.set_grid_type("A", "Short"));
        d.set_view_title_type(ViewTitleType { name: "Small".into(), size: 2.0, ..Default::default() });
    }),
];

/// The views and sheets a document can hold, with all that can be drawn on them.
const VIEWS: [Holds; 4] = [
    ("plans", |d| {
        let ground = d.levels()[0].path.clone();
        for kind in [PlanKind::Floor, PlanKind::Structural, PlanKind::Ceiling, PlanKind::StructuralUp] {
            d.add_plan_of(&ground, kind, kind.key()).unwrap();
        }
        d.set_label_type(LabelType { name: "Doors".into(), ..LabelType::defaults().remove(2) });
        let style = d.set_dimension_style(DimensionStyle { name: "Fine".into(), size: 0.0018, ..DimensionStyle::standard() });
        let plan = d.plans[0].path.clone();
        assert!(d.add_dimension(&plan, [0.0, 0.0], [8.0, 0.0]) && d.set_dimension_style_of(&plan, 0, style));
        assert!(d.add_dimension_chain(&plan, &[[0.0, 1.0], [2.0, 1.0], [5.0, 1.0]]));
        assert!(d.add_note(&plan, [1.0, 2.0], "Text\nof two lines"));
        assert_eq!(d.add_view_lines(&plan, &[[[0.0, 0.0], [1.0, 0.5]]]), 1);
        assert_eq!(d.add_view_shape(&plan, ShapeKind::Rectangle, &[[[0.0, 0.0], [2.0, 0.0]], [[2.0, 0.0], [2.0, 1.0]], [[2.0, 1.0], [0.0, 1.0]], [[0.0, 1.0], [0.0, 0.0]]]), 4);
        assert!(d.add_label(&plan, 15, "Doors"));
        assert!(d.set_cut(&plan, 1.1) && d.set_view_scale(&plan, 20.0));
        d.set_crop(&plan, Some(([-1.0, -1.0], [9.0, 6.0])));
        let p = &mut d.plans[0];
        p.dimensions[0].anchors = [Some(Anchor { element: 15, point: 1, offset: [0.5, 0.25], lost: false, side: -1, grid: false }), None];
        let chain = p.dimensions[1].chain.as_mut().unwrap();
        chain.shifts = vec![0.0, 0.004];
        chain.keep = Some(Keep::Locked(vec![0.0, 2.0, 5.0]));
        chain.rule = Some(RuleMark { rule: "outer".into(), element: 15, place: 1, by_hand: true });
        (p.notes[0].angle, p.notes[0].align) = (0.5, Align::Right);
        (p.labels[0].offset, p.labels[0].angle, p.labels[0].leader, p.labels[0].tip) = ([0.5, 0.25], Some(1.5), Some(true), Some([4.0, 2.5]));
        (p.labels[0].last, p.labels[0].rule) = ("D01".into(), Some("doors".into()));
        p.line_types = vec![Some("Hidden".into())];
        p.fills.push(Fill { loops: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]], color: [1, 2, 3] });
        p.layers = LayerSwitches::from([("Walls".to_string(), false), ("Doors".to_string(), true)]);
        p.discipline = Some(bim_library::drawing::Discipline::Structure);
        p.presentation = json!({"gridlines": false, "pens": [[0.35, "wall"]]});
        p.drawing = Some("demolition".into());
        (p.pile_symbols, p.pile_tag_marks) = (true, true);
        p.pile_offsets.insert(7, [0.25, -0.5]);
    }),
    ("sections", |d| {
        for (k, kind) in [SectionKind::Section, SectionKind::Elevation, SectionKind::Isometric].into_iter().enumerate() {
            let path = d.add_section_of(kind, &format!("View {k}"), [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap();
            assert!(d.add_note(&path, [1.0, 2.0], "Text"));
        }
        let s = &mut d.sections[0];
        (s.scale, s.crop, s.ty) = (20.0, Some(([0.0, -1.0], [5.0, 7.0])), Some("Close".into()));
        s.fills.push(Fill { loops: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], vec![[0.5, 0.25], [0.75, 0.25], [0.75, 0.5]]], color: [200, 100, 0] });
        s.layers = LayerSwitches::from([("Walls".to_string(), false)]);
        s.presentation = json!({"gridlines": true});
        let path = s.path.clone();
        assert!(d.add_dimension(&path, [0.0, 0.0], [0.0, 3.0]) && d.add_level_mark(&path, [1.0, 2.75]) && d.add_label(&path, 3, "Mark"));
    }),
    ("3D views", |d| {
        let camera = Camera3d { eye: [20.0, -15.0, 12.0], target: [4.0, 3.0, 1.5], perspective: false, fov: 40.0 };
        let section = ViewBox { min: [0.0, 0.0, -0.5], max: [8.0, 6.0, 3.0], turn: 0.25, pivot: [4.0, 3.0, 1.25] };
        let view = d.add_view_3d("Entrance", camera, Some(section), LayerSwitches::from([("Walls".to_string(), false)]), Arc::default());
        assert!(d.set_view_3d_analysis(&view, Some(crate::structural::diagrams::Shown { deformed: true, scale: 2.0, ..Default::default() })));
    }),
    ("sheets", |d| {
        let ground = d.levels()[0].path.clone();
        let views = [
            d.add_plan(&ground).unwrap(),
            d.add_section("A", [-1.0, 2.5], [9.0, 2.5], 20.0).unwrap(),
            d.add_view_3d("Outside", Camera3d { eye: [20.0, -15.0, 12.0], target: [4.0, 3.0, 1.5], perspective: true, fov: 50.0 }, None, LayerSwitches::new(), Arc::default()),
        ];
        let sheet = d.add_sheet("Plans");
        for (k, view) in views.iter().enumerate() {
            assert_eq!(d.place_plan(&sheet, view), Some(k), "every kind of view can be placed");
        }
        assert!(d.move_placed(&sheet, 1, [0.3, 0.2]) && d.set_scale(&sheet, 1, 20.0) && d.set_paper(&sheet, [0.594, 0.42]));
        d.set_revision(&sheet, 0, true, "2026-12-01".into());
        d.set_revision(&sheet, 0, false, "First".into());
        for field in [bim_library::house::Field::Client, bim_library::house::Field::DrawnBy, bim_library::house::Field::Title] {
            d.set_title_value(&sheet, field, "Said".into());
        }
        let placed = &mut d.sheets[0].views[0];
        (placed.show_title, placed.title_type, placed.title_offset) = (Some(false), Some("Small".into()), [0.01, -0.005]);
    }),
];

#[test]
fn each_thing_a_document_can_hold_comes_back_from_a_file() {
    // (a file in single precision gives 23.47 as 23.469999)
    let model = model_with(&[("00", 0.0), ("01", 3.1), ("Roof", 23.47)]);
    let mut all = Document::from_model(&model);
    for (what, put) in OF_THE_PROJECT.into_iter().chain(VIEWS) {
        let mut one = Document::from_model(&model);
        put(&mut one);
        the_same(&one, &through_a_file(&model, &one), what);
        if what != "a level" {
            put(&mut all);
        }
    }
    let once = through_a_file(&model, &all);
    the_same(&all, &once, "all of it together");
    the_same(&all, &through_a_file(&model, &once), "all of it, saved again");
}

#[test]
fn a_level_has_the_height_its_file_says_and_the_path_it_always_had() {
    let level = Document::from_model(&model_with(&[("Roof", 23.47)])).levels()[0].clone();
    assert_eq!(level.elevation, 23.47);
    assert_eq!(level.path, uuid("level/Roof/23.469999"), "named as before, so what refers to it still finds it");
}

#[test]
fn a_plan_stays_on_its_own_level_where_two_buildings_have_one_of_the_same_name() {
    let mut model = model_with(&[]);
    for (path, building, elevation) in [("west", "West", 0.0_f32), ("east", "East", 0.5)] {
        let building = Some((format!("{path}-building"), building.to_string()));
        model.project.level_branches.insert(path.into(), crate::model::LevelBranch { site: None, building, name: "00".into(), elevation });
    }
    let mut document = Document::from_model(&model);
    assert_eq!(document.levels().len(), 2);
    let east = document.add_plan("east").unwrap();
    let west = document.add_plan("west").unwrap();
    let again = through_a_file(&model, &document);
    assert_eq!([&east, &west].map(|p| again.plan(p).map(|p| p.level.as_str())), [Some("east"), Some("west")]);
    // a file of before says the name alone
    let mut nodes: Vec<(String, Value)> = document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    for (_, attributes) in &mut nodes {
        if let Some(plan) = attributes.get_mut("o3v::view::plan").and_then(Value::as_object_mut) {
            plan.remove("levelPath");
        }
    }
    let mut old = Document::from_model(&model);
    old.adopt_ifcx(&nodes);
    assert_eq!(old.plans().len(), 2);
}

#[test]
fn a_dimension_on_a_grid_line_finds_it_by_its_name_in_a_file_that_has_the_lines_in_another_order() {
    let mut model = model_with(&[("00", 0.0)]);
    let line = |name: &str, x: f64| -> bim_core::GridDef { serde_json::from_value(json!({"name": name, "start": [x, 0.0], "end": [x, 9.0]})).unwrap() };
    model.project.modelled_grids = vec![line("1", 0.0), line("2", 5.0), line("10", 9.0)];
    model.project.grids = model.project.modelled_grids.iter().map(|g| crate::model::GridLine { name: g.name.clone(), a: [g.start.x as f32, 0.0, 0.0], b: [g.end.x as f32, 9.0, 0.0], rise: 0.0, bare: [false; 2] }).collect();
    let mut document = Document::from_model(&model);
    let plan = document.add_plan(&document.levels()[0].path.clone()).unwrap();
    assert!(document.add_dimension(&plan, [5.0, 0.0], [9.0, 0.0]));
    let on = |element: u64| Some(Anchor { element, point: 0, offset: [0.0, 0.0], lost: false, side: 0, grid: true });
    document.plans[0].dimensions[0].anchors = [on(1), on(2)];

    let mut bytes = Vec::new();
    crate::export::ifcx::write(&model, &document, "house.ifcx", &mut bytes).unwrap();
    let source = crate::loaders::Source::Bytes { name: "house.ifcx".into(), data: Arc::new(bytes) };
    let read = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).unwrap();
    let names = read.project.modelled_grid_names();
    assert_eq!(names.len(), 3);
    let again = Document::from_model(&read);
    let held = again.plan(&plan).unwrap().dimensions[0].anchors.map(|a| names[a.unwrap().element as usize]);
    assert_eq!(held, ["2", "10"], "the file has them as {names:?}");
}
