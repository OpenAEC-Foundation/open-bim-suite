//! The page of shortcuts, sets of keys, extensions, the setting for AI agents and the names of
//! controls.

use super::*;

/// Key `c`, without anything held.
pub(super) fn letter(studio: &mut Studio, c: char) {
    let _ = studio.update(Msg::Key(KeyPress { key: iced::keyboard::Key::Character(c.to_string().into()), modifiers: Default::default() }));
}

#[test]
fn the_shortcuts_page_lists_every_function_and_finds_it_by_name_or_key() {
    let mut studio = modeller();
    studio.dialog = Some(Dialog::Settings);
    studio.settings_page = SettingsPage::Shortcuts;
    let seen = accessibility(&studio);
    assert!(seen.unnamed.is_empty(), "{:?}", seen.unnamed);
    let names = seen.summary();
    for name in ["Button: Change: Wall", "Button: Take away WA: Wall", "Button: Add: Wall", "Button: Take away PgUp: Level up", "Button: Change: Terrain mesh", "Button: Take away LI: Line"] {
        assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
    }
    let shown = |studio: &Studio| accessibility(studio).summary().into_iter().filter(|n| n.starts_with("Button: Change: ")).collect::<Vec<_>>();
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Search("mv".into())));
    assert_eq!(shown(&studio), ["Button: Change: Move"]);
    // those without a key, and those changed
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Search(String::new())));
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Show(2)));
    assert!(!shown(&studio).is_empty() && shown(&studio).iter().all(|n| n != "Button: Change: Move"));
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Show(1)));
    assert!(shown(&studio).is_empty());
}

#[test]
fn no_two_functions_come_with_the_same_key() {
    let studio = modeller();
    let entries = studio.key_entries();
    for (i, a) in entries.iter().enumerate() {
        assert!(entries[..i].iter().all(|b| b.id != a.id), "{} twice", a.id);
    }
    // a set of keys read back as it was written is no change, so nothing was there twice
    let (map, told) = Keymap::import(&Keymap::default().export(&entries), &entries, Language::English).unwrap();
    assert_eq!((told.read, told.unknown, told.unread, told.double), (entries.len(), 0, 0, 0));
    assert_eq!(map, Keymap::default());
}

#[test]
fn a_function_of_the_modeller_takes_other_letters_and_a_key_with_ctrl() {
    use crate::app::modeller::ModelTool;
    let mut studio = modeller();
    let record = |studio: &mut Studio, id: &'static str, add: bool| { let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record(id, add))); };
    // the wall by QQ, and by Ctrl+Shift+W beside it
    record(&mut studio, "model.wall", false);
    letter(&mut studio, 'q');
    letter(&mut studio, 'q');
    record(&mut studio, "model.wall", true);
    let ctrl_w = KeyPress { key: iced::keyboard::Key::Character("W".into()), modifiers: iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT };
    let _ = studio.update(Msg::Key(ctrl_w.clone()));
    let tool = |studio: &Studio| studio.app.modeller.tool.map(|t| t.0);
    assert_eq!(tool(&studio), None, "recording runs nothing");
    letter(&mut studio, 'q');
    letter(&mut studio, 'q');
    assert_eq!(tool(&studio), Some(ModelTool::Wall));
    let _ = studio.update(Msg::App(Message::ModelTool(None)));
    let _ = studio.update(Msg::Key(ctrl_w));
    assert_eq!(tool(&studio), Some(ModelTool::Wall));
    let _ = studio.update(Msg::App(Message::ModelTool(None)));
    // WA draws no wall any more, the tooltip names the new letters
    letter(&mut studio, 'w');
    letter(&mut studio, 'a');
    assert_eq!(tool(&studio), None);
    let wall = studio.command("model.wall");
    assert!(wall.description().contains("(QQ)") && wall.shortcut_label().is_some(), "{}", wall.description());
    // and back to what it came with
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Reset("model.wall")));
    studio.keys.clear();
    letter(&mut studio, 'w');
    letter(&mut studio, 'a');
    assert_eq!(tool(&studio), Some(ModelTool::Wall));
    assert_eq!(studio.keymap, Keymap::default());
}

#[test]
fn a_key_another_function_has_is_asked_about_before_it_moves() {
    let mut studio = modeller();
    let keys = |studio: &Studio, id: &str| {
        let entries = studio.key_entries();
        studio.keymap.of(entries.iter().find(|e| e.id == id).unwrap()).iter().map(|k| k.label()).collect::<Vec<_>>()
    };
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record("model.roof", false)));
    letter(&mut studio, 'w');
    letter(&mut studio, 'a');
    assert_eq!((keys(&studio, "model.roof"), keys(&studio, "model.wall")), (vec!["RF".to_string()], vec!["WA".to_string(), "W".to_string()]), "not yet");
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Take));
    assert_eq!((keys(&studio, "model.roof"), keys(&studio, "model.wall")), (vec!["WA".to_string()], vec!["W".to_string()]));
    // one letter alone, taken by the button
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record("model.ramp", false)));
    letter(&mut studio, 'u');
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Accept));
    assert_eq!(keys(&studio, "model.ramp"), ["U"]);
    // a key of the interface itself is refused
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record("model.ramp", true)));
    let _ = studio.update(Msg::Key(KeyPress { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Home), modifiers: Default::default() }));
    assert!(studio.shortcuts.notice.is_some() && keys(&studio, "model.ramp") == ["U"]);
}

#[test]
fn a_key_set_gives_every_function_its_keys_and_no_key_to_two() {
    use super::super::keymap::{KeySet, ShortcutsMsg};
    let mut studio = modeller();
    let keys = |studio: &Studio, id: &str| {
        let entries = studio.key_entries();
        studio.keymap.of(entries.iter().find(|e| e.id == id).unwrap_or_else(|| panic!("{id}"))).iter().map(|k| k.label()).collect::<Vec<_>>()
    };
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(KeySet::Pairs)));
    assert_eq!([keys(&studio, "model.split"), keys(&studio, "model.wall"), keys(&studio, "object.hide"), keys(&studio, "view.hidden")], [vec!["SL", "SP"], vec!["WA"], vec!["HH"], vec!["HL"]]);
    assert_eq!(keys(&studio, "model.slab"), ["SB", "FL"], "it gave SL away");
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(KeySet::Single)));
    assert_eq!([keys(&studio, "model.rotate"), keys(&studio, "model.scale"), keys(&studio, "model.copy"), keys(&studio, "camera.top")], [vec!["R"], vec!["S"], vec!["Shift+D", "CO"], vec!["7"]]);
    assert!(keys(&studio, "object.hide") == ["H"] && keys(&studio, "model.select").iter().all(|k| k != "S"));
    // no key goes to two functions, and what is written to a file comes back the same
    for set in KeySet::ALL {
        let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(set)));
        let entries = studio.key_entries();
        let (back, told) = Keymap::import(&studio.keymap.export(&entries), &entries, Language::English).unwrap();
        assert_eq!((told.double, told.unread, back == studio.keymap), (0, 0, true), "{set:?}");
    }
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(KeySet::Mixed)));
    assert!(!studio.keymap.is_changed("model.split"), "mixed is as they come");
}

#[test]
fn the_letters_of_each_set_do_what_the_set_says() {
    use super::super::keymap::KeySet;
    use crate::app::modeller::ModelTool;
    use crate::app::transform::TransformKind;
    use iced::keyboard::{Key, Modifiers};
    let mut studio = modeller();
    let wall = studio.app.modeller.model.iter().find(|e| e.class() == "IfcWall").map(|e| e.id).expect("a wall");
    let set = |studio: &mut Studio, set: KeySet| {
        let _ = studio.update(Msg::App(Message::Escape));
        let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(set)));
        studio.app.select_modelled(wall);
    };
    let kind = |studio: &Studio| studio.app.modeller.transform.as_ref().map(|t| t.kind);
    // two letters: S and H alone do nothing, SL splits, HH hides, HR shows all, HI isolates
    set(&mut studio, KeySet::Pairs);
    letter(&mut studio, 's');
    letter(&mut studio, 'l');
    assert!(studio.app.modeller.split && studio.app.modeller.tool.is_none());
    set(&mut studio, KeySet::Pairs);
    letter(&mut studio, 'h');
    assert!(studio.app.hidden.is_empty(), "it waits for the second letter");
    letter(&mut studio, 'h');
    assert_eq!(studio.app.hidden.len(), 1);
    letter(&mut studio, 'h');
    letter(&mut studio, 'r');
    assert!(studio.app.hidden.is_empty());
    studio.app.select_modelled(wall);
    letter(&mut studio, 'h');
    letter(&mut studio, 'i');
    assert!(studio.app.hidden.len() > 1 && !studio.app.selection_hidden(), "all but the wall");
    letter(&mut studio, 'h');
    letter(&mut studio, 'r');
    // single keys, at once: S scales, R turns, Shift + D copies, X deletes; while one of those
    // runs X is its axis and a digit its number
    let before = studio.app.modeller.model.clone();
    for (key, shift, does) in [('s', false, TransformKind::Scale), ('r', false, TransformKind::Rotate), ('D', true, TransformKind::Copy)] {
        set(&mut studio, KeySet::Single);
        let modifiers = if shift { Modifiers::SHIFT } else { Modifiers::empty() };
        let _ = studio.update(Msg::Key(KeyPress { key: Key::Character(key.to_string().into()), modifiers }));
        assert_eq!(kind(&studio), Some(does), "{key} waits for nothing");
        letter(&mut studio, 'x');
        letter(&mut studio, '7');
        assert_eq!((kind(&studio), studio.app.modeller.length_typed.as_str()), (Some(does), "7"), "{key}");
        assert!(studio.app.modeller.model.get(wall).is_some(), "{key}: X deletes nothing now");
        let _ = studio.update(Msg::App(Message::Escape));
        let _ = studio.update(Msg::App(Message::Escape));
        assert_eq!(kind(&studio), None);
    }
    assert_eq!(studio.app.modeller.model, before);
    let view = |studio: &Studio, digit: &'static str| match studio.find_key(&Key::Character(digit.into()), Modifiers::empty()) {
        Some(Msg::App(Message::Preset(preset))) => Some(preset),
        _ => None,
    };
    use crate::viewport::camera::ViewPreset;
    assert_eq!(["1", "3", "7"].map(|d| view(&studio, d)), [Some(ViewPreset::Front), Some(ViewPreset::Right), Some(ViewPreset::Top)]);
    letter(&mut studio, 'x');
    assert!(studio.app.modeller.model.get(wall).is_none(), "X deletes");
    let _ = studio.update(Msg::App(Message::Undo));
    assert_eq!(studio.app.modeller.model, before, "in one step");
    // mixed, as they come: H hides at once, S selects at once and SL is the slab
    set(&mut studio, KeySet::Mixed);
    letter(&mut studio, 'h');
    assert_eq!(studio.app.hidden.len(), 1);
    letter(&mut studio, 's');
    assert!(kind(&studio).is_none() && studio.app.modeller.tool.is_none());
    letter(&mut studio, 'l');
    assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Slab));
}

#[test]
fn the_shortcuts_page_says_which_set_is_chosen() {
    use super::super::keymap::KeySet;
    let mut studio = modeller();
    studio.dialog = Some(Dialog::Settings);
    studio.settings_page = SettingsPage::Shortcuts;
    let l = studio.l();
    let said = |studio: &Studio, text: &'static str| iced_test::simulator(studio.view()).find(text).is_ok();
    let mixed = l.text("Twee letters en losse letters door elkaar, zoals de app ze meebrengt.", "Two letters and single letters mixed, as the app brings them.");
    let single = l.text("G verplaatst, R draait, S schaalt, X verwijdert en Shift + D kopieert, meteen. 1, 3 en 7 zijn de aanzichten voor, rechts en boven.", "G moves, R rotates, S scales, X deletes and Shift + D copies, at once. 1, 3 and 7 are the front, right and top views.");
    assert!(said(&studio, mixed) && !said(&studio, single));
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Set(KeySet::Single)));
    // also the next time the page opens
    studio.shortcuts.notice = None;
    assert!(said(&studio, single) && !said(&studio, mixed));
    // with a key of its own it is none of the sets
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Remove("model.wall", 0)));
    studio.shortcuts.notice = None;
    assert!(!said(&studio, single) && !said(&studio, mixed));
}

#[test]
fn a_set_of_keys_goes_to_a_file_and_comes_back_on_another_computer() {
    let mut studio = modeller();
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Record("model.wall", false)));
    letter(&mut studio, 'q');
    letter(&mut studio, 'q');
    let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Remove("view.grid", 0)));
    let file = studio.keymap.export(&studio.key_entries());
    assert!(file.contains("\"Wall\"") && file.contains("\"qq\""), "a person can read it");
    let dir = std::env::temp_dir().join(format!("o3v-keys-{}", std::process::id()));
    let mut other = Studio::new(App::default()).with_settings_in(dir.clone());
    let _ = other.update(Msg::Shortcuts(ShortcutsMsg::Imported(Some(Ok(file)))));
    assert_eq!(other.keymap, studio.keymap);
    // it is kept for the next time
    assert_eq!(Studio::new(App::default()).with_settings_in(dir.clone()).keymap, studio.keymap);
    let _ = std::fs::remove_dir_all(&dir);
    // what cannot be used is left out and counted; a file of something else changes nothing
    let entries = studio.key_entries();
    let odd = r#"{"model.wall": ["zz", "home"], "model.slab": "zz", "no.such": "f9"}"#;
    let (_, told) = Keymap::import(odd, &entries, Language::English).unwrap();
    assert_eq!((told.read, told.unknown, told.unread, told.double), (2, 1, 1, 1));
    let kept = studio.keymap.clone();
    for wrong in ["", "[1]", r#"{"a": 1}"#] {
        let _ = studio.update(Msg::Shortcuts(ShortcutsMsg::Imported(Some(Ok(wrong.into())))));
        assert!(studio.keymap == kept && studio.shortcuts.notice.is_some(), "{wrong}");
    }
}

#[test]
fn an_extension_switched_off_leaves_the_switch_and_comes_back() {
    let mut studio = Studio::new(App::default());
    assert_eq!(studio.products, studio.extensions());
    let _ = studio.update(Msg::Product(Product::Gis));
    assert_eq!(studio.product(), Product::Gis);
    // the product shown is switched off: the first that is on is shown
    let _ = studio.update(Msg::Extension(Product::Gis, false));
    assert!(!studio.products.contains(&Product::Gis) && !studio.extension_on(Product::Gis));
    assert_eq!(studio.product(), Product::Viewer);
    // the list of the switch offers what is on
    assert!(studio.products.contains(&Product::Docs));
    // the manager still lists it, and switching it on puts it back where it stood
    assert!(studio.extensions().contains(&Product::Gis));
    let _ = studio.update(Msg::Extension(Product::Gis, true));
    assert_eq!(studio.products, studio.extensions());
    // the Viewer is the suite itself: it cannot be switched off
    let _ = studio.update(Msg::Extension(Product::Viewer, false));
    assert!(studio.products.contains(&Product::Viewer) && studio.extension_on(Product::Viewer));
    // the page lists every extension by its name
    studio.dialog = Some(Dialog::Settings);
    studio.settings_page = SettingsPage::Extensions;
    let mut ui = iced_test::simulator(studio.view());
    for product in studio.extensions() {
        assert!(ui.find(product.full_name()).is_ok(), "{product:?}");
    }
}

#[test]
fn the_tools_of_an_extension_are_listed_under_it_and_switch_off() {
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Product(Product::Gis));
    let groups = studio.ribbon_groups_of(RibbonPage::Gis);
    assert!(groups.len() >= 3, "the GIS tab has its file, map, surroundings and terrain");
    let (name, key) = (groups[2].0, group_key(&groups[2]));
    // the page lists the tools of every extension under it
    studio.dialog = Some(Dialog::Settings);
    studio.settings_page = SettingsPage::Extensions;
    assert!(iced_test::simulator(studio.view()).find(name).is_ok(), "{name}");
    // a tool switched off there leaves the ribbon, and comes back
    studio.dialog = None;
    let shown = |studio: &Studio| !studio.prefs.ribbon_hidden.iter().any(|hidden| hidden == key);
    assert!(shown(&studio));
    let _ = studio.update(Msg::RibbonGroup(key, false));
    assert!(!shown(&studio));
    let _ = studio.update(Msg::RibbonGroup(key, true));
    assert!(shown(&studio));
}

#[test]
fn the_user_chooses_whether_an_ai_agent_may_use_the_app_and_where() {
    use crate::remote::choice::{Choice, WhenClosed};
    use agents::AgentsMsg;
    let dir = std::env::temp_dir().join(format!("o3v-agents-page-{}", std::process::id()));
    let mut studio = Studio::new(App::default());
    studio.prefs_path = Some(dir.join("prefs.json"));
    studio.dialog = Some(Dialog::Settings);
    let _ = studio.update(Msg::SettingsPage(SettingsPage::Agents));
    assert!(studio.agents.settings.allow, "until the user says otherwise");
    // the sentence an assistant connects itself with
    assert!(studio.agents_sentence.ends_with("\" connect") && studio.agents_sentence.contains("suite-cli"), "{}", studio.agents_sentence);
    let _ = studio.update(Msg::Agents(AgentsMsg::WhenClosed(WhenClosed::Headless)));
    let _ = studio.update(Msg::Agents(AgentsMsg::Folder(true, Some(dir.clone()))));
    let _ = studio.update(Msg::Agents(AgentsMsg::Allow(false)));
    // it is kept at once, for the next command of an agent
    let kept = Choice::now(&dir).settings;
    assert_eq!((kept.allow, kept.when_app_closed, kept.read_folder.as_str(), kept.write_folder), (false, WhenClosed::Headless, "", dir.to_string_lossy().into_owned()));
    // the folder Documents again
    let _ = studio.update(Msg::Agents(AgentsMsg::Folder(true, None)));
    assert_eq!(Choice::now(&dir).settings.write_folder, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_control_has_a_name_in_every_view() {
    let mut studio = Studio::new(App::default());
    studio.update = Some(Available { app: studio.edition.app_id().into(), current: VERSION.into(), latest: "2099.1.0".into(), page_url: None, installer: None });
    for (backstage, dialog, page) in [(false, None, SettingsPage::General), (true, None, SettingsPage::General), (false, Some(Dialog::Settings), SettingsPage::General), (false, Some(Dialog::Settings), SettingsPage::Shortcuts), (false, Some(Dialog::Settings), SettingsPage::Agents), (false, Some(Dialog::Settings), SettingsPage::Plugins), (false, Some(Dialog::DesktopOnly("Revit")), SettingsPage::General)] {
        studio.backstage = backstage;
        studio.dialog = dialog;
        studio.settings_page = page;
        let unnamed = accessibility(&studio).unnamed;
        assert!(unnamed.is_empty(), "unnamed controls with backstage {backstage}, dialog {dialog:?}, {page:?}: {unnamed:?}");
    }
    // every product's ribbon tabs and panels, also in the compact layout
    studio.dialog = None;
    studio.backstage = false;
    for width in [1280.0, 400.0] {
        studio.width = width;
        for product in Product::ALL {
            studio.set_product(product);
            for tab in 0..product.pages().len() {
                studio.ribbon_tab = tab;
                let unnamed = accessibility(&studio).unnamed;
                assert!(unnamed.is_empty(), "unnamed controls in {product:?}, tab {tab}, width {width}: {unnamed:?}");
            }
        }
    }
}
