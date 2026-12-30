//! Every command and button reached by its name, fields and rows that fit their pane, and the
//! foundation group.

use super::*;

/// Every command that is defined can be reached: from a ribbon group of some product, by a
/// shortcut, or from a control the views name by its id (the backstage, panels, status bar).
#[test]
fn every_defined_command_is_reachable() {
    let mut studio = Studio::new(App::default());
    let mut on_ribbon: std::collections::HashSet<&'static str> = std::collections::HashSet::new();
    for product in Product::ALL {
        studio.set_product(product);
        for page in product.pages() {
            for (_, parts) in studio.ribbon_groups_of(*page) {
                on_ribbon.extend(parts.iter().flat_map(RibbonPart::ids));
            }
        }
    }
    // the shell's own views name commands too: a literal id in them is a control
    let views = [include_str!("../view.rs"), include_str!("../mod.rs"), include_str!("../products.rs"), include_str!("../projects.rs"), include_str!("../ui_control.rs"), include_str!("../update.rs"), include_str!("../feedback.rs")].concat();
    let mut unreachable = Vec::new();
    for command in studio.commands() {
        let named = views.contains(&format!("\"{}\"", command.id));
        // by design not on a ribbon: the backstage's own rows, the product tabs made from a
        // list, and the door and window that the Frame button replaces
        let elsewhere = ["file.save-project", "file.export-step", "file.export-analysis", "file.export-energy", "file.export-ifc4x3", "model.door", "model.window"].contains(&command.id) || command.id.starts_with("product.");
        if !on_ribbon.contains(command.id) && command.shortcut_label().is_none() && !named && !elsewhere {
            unreachable.push(command.id);
        }
    }
    assert!(unreachable.is_empty(), "commands on no ribbon group, shortcut or control: {unreachable:?}");
}

/// Every button, menu row and shortcut is run by its name too (`app.button`), as a click does.
#[test]
fn every_button_is_run_by_its_name() {
    use serde_json::{json, Value};
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    let ask = |studio: &mut Studio, args: Value| {
        let (call, answer) = crate::remote::RemoteCall::new("ui_button", args);
        let _ = studio.update(Msg::App(Message::Remote(call)));
        answer.try_recv().expect("an answer at once")
    };
    let names = ask(&mut studio, json!({})).unwrap();
    assert_eq!(names["names"].as_array().unwrap().len(), studio.commands().len());
    // the best first, and at most as many as asked for
    let found = ask(&mut studio, json!({ "search": "view.wireframe", "max": 1 })).unwrap();
    assert_eq!((found["buttons"][0]["id"].as_str(), found["buttons"][0]["on"].as_bool()), (Some("view.wireframe"), Some(false)));
    let pressed = ask(&mut studio, json!({ "id": "view.wireframe" })).unwrap();
    assert_eq!((pressed["pressed"]["on"].as_bool(), studio.app.mode), (Some(true), RenderMode::Wireframe));
    // what the window would not do is refused with the reason
    assert!(ask(&mut studio, json!({ "id": "view.nothing" })).unwrap_err().contains("no button"));
    let grey = studio.commands().into_iter().find(|c| !c.enabled).unwrap();
    assert!(ask(&mut studio, json!({ "id": grey.id })).unwrap_err().contains("cannot be used now"));
    // without a window nobody can choose a file
    studio.app.remote.enabled = false;
    assert!(ask(&mut studio, json!({ "id": "file.open" })).unwrap_err().contains("file_path"));
}

/// A field below the end of its pane takes Enter as one that shows does: what was typed into it by
/// a remote command would else never be taken.
#[test]
fn a_key_reaches_a_field_below_the_end_of_its_pane() {
    use bim_core::{element::PointDef, Element, PointRole, Shape};
    use glam::DVec3;
    use serde_json::json;
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    let shape = Shape::Point(PointDef { at: DVec3::new(0.0, 0.0, 2.0), rotation: 0.0, size: DVec3::new(0.3, 0.3, 0.1), opening: None, mirrored: false, role: PointRole::AirTerminal });
    let model = &mut studio.app.modeller.model;
    let id = model.add(Element::in_project(&model.grid.clone(), "Terminal", None, shape)).unwrap();
    studio.app.show_modelled();
    studio.app.select_modelled(id);
    // (the size of the window, which is asked for when it is not known)
    let _ = studio.update(Msg::Sized(iced::Size::new(1280.0, 800.0)));
    studio.sized = true;
    let mut ask = |cmd: &str, args: serde_json::Value| {
        let (call, answer) = crate::remote::RemoteCall::new(cmd, args);
        let _ = studio.update(Msg::App(Message::Remote(call)));
        answer.try_recv().expect("an answer at once").unwrap()
    };
    let shown = ask("ui_controls", json!({}));
    let field = shown["controls"].as_array().unwrap().iter().find(|c| c["name"].as_str().is_some_and(|n| n.ends_with("(m³/h)"))).expect("the field of the flow").clone();
    assert!(field["bounds"][1].as_f64() > shown["size"][1].as_f64(), "it lies below the window: {field}");
    ask("ui_type", json!({ "name": field["name"], "text": "600" }));
    let done = ask("ui_key", json!({ "name": field["name"], "key": "Enter" }));
    assert_eq!(done["answered"], json!(true), "{done}");
    assert_eq!(studio.app.modeller.model.get(id).unwrap().flow, Some(600.0));
}

/// The kinds of a clash rule are one pick list that fits the right pane, not a row of seven
/// buttons that runs out of width.
#[test]
fn the_kind_of_a_clash_rule_is_a_pick_list_that_fits_the_pane() {
    use suite_validator::panel::{Event, Tab};
    use crate::app::ext::*;
    for (language, name) in [(Language::Dutch, "Soort regel"), (Language::English, "Rule kind")] {
        for width in [1280.0, 900.0] {
            let mut app = App::default();
            let _ = app.collab_update(Event::Tab(Tab::Clashes));
            let _ = app.collab_update(Event::ShowClashAdvanced(true));
            let _ = app.collab_update(Event::AddClashRule);
            let mut studio = Studio::new(app);
            studio.prefs.language = language;
            studio.width = width;
            studio.set_product(Product::Validator);
            // (the pop-up lies in the middle of the window: laid out as wide as that is)
            let found = accessibility_at(&studio, width);
            let kinds: Vec<_> = found.nodes.iter().filter(|f| f.node.name.ends_with(name)).collect();
            assert!(!kinds.is_empty(), "{language:?} {width}: {:?}", found.summary());
            for kind in kinds {
                let bounds = kind.bounds;
                assert!(bounds.width >= 80.0 && bounds.x >= 0.0 && bounds.x + bounds.width <= width, "{language:?} {width}: {bounds:?}");
            }
            assert!(!found.summary().iter().any(|n| n.ends_with(" Moet") || n.ends_with(" Must")), "no row of kind buttons");
        }
    }
}

/// Both elevations and the underlay and edit buttons fit on a single level row.
#[test]
fn a_level_row_with_peil_and_nap_keeps_its_buttons_whole() {
    use crate::app::ExplorerTab;
    for language in [Language::Dutch, Language::English] {
        let mut app = App::default();
        app.add_demo_building();
        app.document.set_reference_height(Some(1.5)).unwrap();
        app.document.set_level_basis(bim_core::LevelBasis::Both);
        app.explorer_tab = ExplorerTab::Levels;
        let mut studio = Studio::new(app);
        studio.prefs.language = language;
        studio.prefs.left = true;
        studio.set_product(Product::Modeller);
        let top = studio.app.document.levels().last().unwrap();
        let found = accessibility(&studio);
        let bounds = |name: String| found.nodes.iter().find(|f| f.node.name == name)
            .unwrap_or_else(|| panic!("missing {name}")).bounds;
        let underlay = bounds(format!("{} {}", language.text("Onderlegger", "Underlay"), top.name));
        let edit = bounds(format!("{} {}", language.text("Bewerken", "Edit"), top.name));
        let mut ui = iced_test::simulator(studio.view());
        let elevation = format!("{} m", studio.app.document.level_label(top.elevation));
        let height = ui.find(elevation.as_str()).expect("the height of the highest level").visible_bounds().unwrap_or_default();
        assert!(underlay.width >= 20. && edit.width >= 20. && height.width > 0., "{language:?} {underlay:?} {edit:?} {height:?}");
        assert!(underlay.x + underlay.width <= edit.x && (underlay.center_y() - edit.center_y()).abs() <= 1.);
        assert!((height.center_y() - underlay.center_y()).abs() <= 2., "{language:?} {underlay:?} {height:?}");
    }
}

/// A long status message is cut to the room the bar has beside the version and the snaps, and
/// says all of it in a tooltip; a short one is left alone.
#[test]
fn a_long_status_message_is_one_line_with_the_whole_text_in_a_tooltip() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    studio.width = 1280.0;
    studio.app.status = Status::Error(bim_core::options::OptionsRefusal::ViewOnly.reason().to_string());
    let (line, full) = studio.status_line();
    let full = full.expect("cut");
    assert_eq!(full, studio.status_text());
    assert!(line.ends_with('…') && line.chars().count() < full.chars().count(), "{line}");
    // 11 px text, about 6.5 px a character, beside the version, the snaps and the lamp
    assert!(line.chars().count() as f32 * 6.5 < 1280.0 - 640.0 - 150.0, "{line}");
    studio.app.status = Status::Ready;
    assert_eq!(studio.status_line(), ("Gereed".to_string(), None));
}

#[test]
fn what_the_app_says_about_a_file_and_its_tab_is_in_the_language_of_the_window() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::Dutch;
    // the shell tells the app the language, as every update and view does
    crate::app::set_ui_language(studio.prefs.language);
    studio.app.set_scene(std::sync::Arc::new(crate::model::Model::new(PathBuf::from("box.obj"), "OBJ", Vec::new())));
    let said = studio.status_text();
    assert!(said.starts_with("box.obj geladen in "), "{said}");
    assert!(said.ends_with(" s") && said.contains(','), "a decimal comma: {said}");
    // two models together: so in the title, on the status bar and on the tab
    let one = |name: &str| std::sync::Arc::new(crate::model::Model::new(PathBuf::from(name), "OBJ", Vec::new()));
    studio.app.set_scene(std::sync::Arc::new(crate::model::Model::combine(&[one("a.obj"), one("b.obj")])));
    assert!(studio.title().starts_with("2 modellen · "), "{}", studio.title());
    assert!(studio.status_text().starts_with("2 modellen geladen in "), "{}", studio.status_text());
    assert_eq!(Studio::shown_model_name("3 models", Language::Dutch), "3 modellen");
    assert_eq!(Studio::shown_model_name("3 models", Language::English), "3 models");
    assert_eq!(Studio::shown_model_name("huis.ifc", Language::Dutch), "huis.ifc");
    studio.prefs.language = Language::English;
    crate::app::set_ui_language(Language::English);
    studio.app.set_scene(std::sync::Arc::new(crate::model::Model::new(PathBuf::from("box.obj"), "OBJ", Vec::new())));
    assert!(studio.status_text().starts_with("Loaded box.obj in "));
}

#[test]
fn the_foundation_group_draws_a_driving_zone() {
    let mut app = App::default();
    app.new_model("Ground");
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    assert_eq!(model_group_with(&studio, "model.zone"), ["model.pile", "model.zone", "model.assign-zone"]);
    let group = studio.ribbon_groups_of(RibbonPage::Model).into_iter().find(|g| g.1.iter().any(|p| p.ids().contains(&"model.zone"))).unwrap().0;
    assert_eq!(group, studio.l().text("Fundering", "Foundation"));
    assert!(studio.command("model.zone").enabled);
    // the button opens the zone's sketch, with no tool strip; pressed again it closes it
    let press = |studio: &mut Studio| {
        let _ = studio.update(studio.command("model.zone").message);
    };
    press(&mut studio);
    assert!(studio.app.modeller.sketch.as_ref().is_some_and(|s| s.zone));
    assert!(studio.app.modeller.tool.is_none());
    assert!(studio.command("model.zone").kind == openaec_ui::design::command::CommandKind::Mode(true));
    press(&mut studio);
    assert!(studio.app.modeller.sketch.is_none());
}

#[test]
fn piles_and_one_zone_selected_are_assigned_to_the_zone_from_the_foundation_group() {
    use bim_core::pile::{DrivingZone, ZoneLink};
    use bim_core::{Element, LinearDef, ProfileDef, Shape};
    use glam::{DVec2, DVec3};
    let mut app = App::default();
    app.new_model("Ground");
    let pile = |app: &mut App, x: f64| {
        let l = LinearDef { role: Default::default(), start: DVec3::new(x, 0.0, -18.93), end: DVec3::new(x, 0.0, -0.93), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 };
        let mut e = Element::in_project(&app.modeller.model.grid, "Pile", None, Shape::Linear(l));
        e.kind_data.pile_data_mut();
        app.modeller.model.add(e).unwrap()
    };
    let (p, q) = (pile(&mut app, 0.0), pile(&mut app, 2.0));
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(6.0, -1.0), DVec2::new(6.0, 2.0), DVec2::new(-1.0, 2.0)];
    let zone = DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: None }.element(&app.modeller.model.grid, "Zone A", None, outline, 0.25);
    let zone = app.modeller.model.add(zone).unwrap();
    app.show_modelled();
    app.settle_modelled();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    assert_eq!(model_group_with(&studio, "model.assign-zone"), ["model.pile", "model.zone", "model.assign-zone"]);
    // (the buttons are made again after a change of the selection)
    let fresh = |studio: &mut Studio| *studio.commands_kept.lock().unwrap() = None;
    // piles alone, or a zone alone, have nothing to assign
    studio.app.select_modelled_all(&[p, q]);
    fresh(&mut studio);
    assert!(!studio.command("model.assign-zone").enabled);
    studio.app.select_modelled(zone);
    fresh(&mut studio);
    assert!(!studio.command("model.assign-zone").enabled);
    // two piles and the zone: the button assigns the piles; they keep their values until locked
    studio.app.select_modelled_all(&[p, q, zone]);
    fresh(&mut studio);
    assert!(studio.command("model.assign-zone").enabled);
    let _ = studio.update(studio.command("model.assign-zone").message);
    let m = &studio.app.modeller.model;
    assert_eq!(m.pile_values(p).unwrap().zone, Some(ZoneLink { zone, locked: false }));
    assert_eq!(m.pile_values(q).unwrap().zone, Some(ZoneLink { zone, locked: false }));
    assert_eq!(m.pile_values(p).unwrap().levels.head, -0.93);
    assert_eq!(m.piles_of_zone(zone).len(), 2);
    // one step takes both back
    let _ = studio.update(Msg::App(Message::Undo));
    assert!(studio.app.modeller.model.piles_of_zone(zone).is_empty());
}

/// The button that registers a column as a pile and the checkbox that locks a pile to its zone are
/// controls like the others: a screen reader gets a name for each.
#[test]
fn the_pile_controls_of_the_properties_have_a_name() {
    use bim_core::pile::DrivingZone;
    use bim_core::{Element, LinearDef, ProfileDef, Shape};
    use glam::{DVec2, DVec3};
    let mut app = App::default();
    app.new_model("Ground");
    // (a column that ends below the level is taken for a pile, so the column stands above it)
    let linear = |app: &mut App, x: f64, z: f64| {
        let l = LinearDef { role: Default::default(), start: DVec3::new(x, 0.0, z), end: DVec3::new(x, 0.0, z + 3.0), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0 };
        Element::in_project(&app.modeller.model.grid, "Member", None, Shape::Linear(l))
    };
    let column = {
        let e = linear(&mut app, 4.0, 1.0);
        app.modeller.model.add(e).unwrap()
    };
    let pile = {
        let mut e = linear(&mut app, 0.0, -3.0);
        e.kind_data.pile_data_mut();
        app.modeller.model.add(e).unwrap()
    };
    let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(2.0, -1.0), DVec2::new(2.0, 2.0), DVec2::new(-1.0, 2.0)];
    let zone = DrivingZone { driving_level: Some(-0.5), tip_level: Some(-16.0), cone_resistance: None }.element(&app.modeller.model.grid, "Zone A", None, outline, 0.25);
    let zone = app.modeller.model.add(zone).unwrap();
    app.modeller.model.assign_to_zone(pile, zone, false).unwrap();
    app.show_modelled();
    app.settle_modelled();
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::English;
    studio.set_product(Product::Modeller);
    studio.prefs.right = true;
    studio.app.select_modelled(column);
    let names = accessibility(&studio).summary();
    assert!(names.contains(&"Button: Register as pile".to_string()), "{names:?}");
    studio.app.select_modelled(pile);
    let names = accessibility(&studio).summary();
    assert!(names.contains(&"CheckBox: Locked to zone".to_string()), "{names:?}");
    // in Dutch they are named in Dutch
    studio.prefs.language = Language::Dutch;
    studio.app.select_modelled(column);
    assert!(accessibility(&studio).summary().contains(&"Button: Opnemen in paalstaat".to_string()));
}

/// The two sliders of the sun on the settings page say what they set, also to a screen reader.
#[test]
fn the_sun_sliders_of_the_settings_have_a_name() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    studio.dialog = Some(Dialog::Settings);
    let names = accessibility(&studio).summary();
    for name in ["Slider: Date of the sun", "Slider: Time of the sun"] {
        assert!(names.iter().any(|said| said.starts_with(name)), "{name}: {names:?}");
    }
}

/// The wall tool with its first point set: digits typed on the keyboard make the preview that long
/// at once, Enter places exactly that wall, and one undo takes it away.
#[test]
fn a_length_typed_with_the_wall_tool_shows_in_the_preview_and_enter_places_it_in_one_step() {
    use crate::app::modeller::ModelTool;
    use iced::keyboard::{Key, Modifiers};
    let key = |k: Key| Msg::Key(KeyPress { key: k, modifiers: Modifiers::empty() });
    let mut app = App::default();
    app.new_model("Level 0");
    app.viewport_size = (1000.0, 800.0);
    app.camera.set_preset(crate::viewport::camera::ViewPreset::Top);
    app.camera.ortho = true;
    app.camera.target = glam::Vec3::ZERO;
    app.camera.distance = 40.0 / (app.camera.fov_y * 0.5).tan();
    app.modeller.in_modeller = true;
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio.app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    let (sx, sy) = studio.app.on_screen(glam::DVec3::new(1.0, 1.0, 0.0), 1000.0, 800.0).unwrap();
    let _ = studio.update(Msg::App(Message::Navigate(crate::viewport::Navigate::Pick { x: sx, y: sy, width: 1000.0, height: 800.0, add: false })));
    // the cursor lies in +x, a metre from the first point
    studio.app.modeller.cursor = Some(glam::DVec3::new(2.0, 1.0, 0.0));
    let width = |app: &App| {
        let o = app.placing_overlay(iced::Color::BLACK).unwrap();
        let all: Vec<glam::Vec3> = o.faces.iter().flatten().flatten().copied().collect();
        all.iter().map(|p| p.x).fold(f32::MIN, f32::max) - all.iter().map(|p| p.x).fold(f32::MAX, f32::min)
    };
    assert!((width(&studio.app) - 1.0).abs() < 1e-4);
    for c in "3500".chars() {
        let _ = studio.update(key(Key::Character(c.to_string().into())));
    }
    assert!((width(&studio.app) - 3.5).abs() < 1e-4, "the preview is as long as what was typed: {}", width(&studio.app));
    // a digit taken back with Backspace
    let _ = studio.update(Msg::App(Message::DeletePicked));
    assert!((width(&studio.app) - 0.35).abs() < 1e-4, "{}", width(&studio.app));
    let _ = studio.update(key(Key::Character("0".into())));
    let before = studio.app.modeller.model.iter().count();
    let _ = studio.update(Msg::App(Message::MeasureFinish));
    assert_eq!(studio.app.modeller.model.iter().count(), before + 1);
    let wall = studio.app.modeller.model.iter().last().unwrap().shape_in_project(&studio.app.modeller.model.grid);
    match wall {
        bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start, end, .. }, .. }) => {
            assert!(((end - start).length() - 3.5).abs() < 1e-9 && (end - start).y.abs() < 1e-9, "{start} {end}");
        }
        other => panic!("{other:?}"),
    }
    // the chain goes on clean, and one undo takes the wall away
    assert!(studio.app.modeller.length_typed.is_empty());
    // (with what was typed for the next one, which is not the length of the one begun after it)
    let _ = studio.update(key(Key::Character("7".into())));
    let _ = studio.update(Msg::App(Message::Undo));
    assert_eq!(studio.app.modeller.model.iter().count(), before);
    assert!(studio.app.modeller.length_typed.is_empty() && studio.app.modeller.points.is_empty());
}

/// The tooltip of a command of the Modeller names the letters that give it: its pairs, then its
/// letter alone. Elsewhere those letters mean nothing, so nothing is said.
#[test]
fn the_tooltips_of_the_modeller_name_the_letters_of_their_commands() {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    let description = |studio: &Studio, id: &str| studio.command(id).description();
    assert!(description(&studio, "model.wall").ends_with("(WA, W)"), "{}", description(&studio, "model.wall"));
    assert!(description(&studio, "model.copy").ends_with("(CO)"), "{}", description(&studio, "model.copy"));
    assert!(description(&studio, "annotate.level").ends_with("(LV)"));
    assert!(description(&studio, "edit.offset").ends_with("(OF)"));
    assert!(description(&studio, "camera.fit").ends_with("(ZA, ZF, ZE)"), "{}", description(&studio, "camera.fit"));
    assert!(description(&studio, "model.mirror").ends_with("(MM, DM)"), "{}", description(&studio, "model.mirror"));
    // a command without letters keeps its own text
    assert_eq!(description(&studio, "file.new"), studio.command("file.new").label);
    let mut viewer = Studio::new(App::default());
    viewer.set_product(Product::Viewer);
    assert!(!description(&viewer, "model.wall").contains("(WA"));
}

/// Two letters typed at once are a command (WA the wall), Esc ends it, and the space bar runs it
/// again; a letter that waits for its pair is dropped by Esc.
#[test]
fn two_letters_start_a_command_esc_ends_it_and_space_runs_it_again() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    let named = |n: Named| Msg::Key(KeyPress { key: Key::Named(n), modifiers: Modifiers::empty() });
    let press = |c: &str| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: Modifiers::empty() });
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    studio.app.new_model("Level 0");
    let tool = |studio: &Studio| studio.app.modeller.tool.map(|t| t.0);
    let _ = studio.update(press("w"));
    let _ = studio.update(press("a"));
    assert_eq!(tool(&studio), Some(suite_modeller::ModelTool::Wall));
    let _ = studio.update(named(Named::Escape));
    assert_eq!(tool(&studio), None);
    let _ = studio.update(named(Named::Space));
    assert_eq!(tool(&studio), Some(suite_modeller::ModelTool::Wall));
    // Space with the tool on does not start another
    let _ = studio.update(named(Named::Space));
    assert_eq!(tool(&studio), Some(suite_modeller::ModelTool::Wall));
    // a letter waiting for its pair goes with Esc, and the tool stays
    let _ = studio.update(press("l"));
    assert_eq!(studio.keys.pending(), Some('l'));
    let _ = studio.update(named(Named::Escape));
    assert_eq!(studio.keys.pending(), None);
    assert_eq!(tool(&studio), Some(suite_modeller::ModelTool::Wall));
}

#[test]
fn h_hides_the_selection_and_shift_h_shows_all_again_in_the_modeller_while_shift_i_isolates_it() {
    use iced::keyboard::{Key, Modifiers};
    let key = |c: &str, shift: bool| Msg::Key(KeyPress { key: Key::Character(c.into()), modifiers: if shift { Modifiers::SHIFT } else { Modifiers::empty() } });
    let mut app = App::default();
    app.add_demo_building();
    app.select_modelled(bim_core::ElementId(2));
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    assert!(studio.app.hidden.is_empty());
    // H: the selected wall goes
    let _ = studio.update(key("h", false));
    let _ = studio.update(Msg::KeyWindow);
    assert!(!studio.app.hidden.is_empty(), "H hides the selection");
    let hidden = studio.app.hidden.len();
    // Shift+H: all of it back (it did not hide once more)
    let _ = studio.update(key("H", true));
    assert!(studio.app.hidden.is_empty(), "Shift+H shows all");
    // I alone is the grid tool; Shift+I isolates: every unit but the selected one is hidden
    studio.app.select_modelled(bim_core::ElementId(2));
    let _ = studio.update(key("I", true));
    assert!(studio.app.hidden.len() > hidden, "Shift+I hides all but the selection");
    assert!(!studio.app.modeller.grid_tool, "and starts no grid tool");
    let _ = studio.update(key("H", true));
    let _ = studio.update(key("i", false));
    // (it waits a moment for the V of IV, the cast-in tool)
    studio.expire_keys(std::time::Instant::now() + std::time::Duration::from_secs(2));
    assert!(studio.app.modeller.grid_tool, "I alone is still the grid tool");
}
