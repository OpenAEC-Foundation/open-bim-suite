//! Plug-ins from the folder to the ribbon, and what they may not.

use super::store::{install, list};
use super::*;
use crate::app::App;
use crate::product::Product;
use serde_json::{json, Value};

/// A plug-in in a folder of its own, that prints its command, or fails.
fn made(root: &Path, id: &str) -> PathBuf {
    let folder = root.join(format!("source-{id}"));
    std::fs::create_dir_all(folder.join("data")).unwrap();
    std::fs::write(folder.join("data/table.csv"), "1;2").unwrap();
    let run = if cfg!(windows) { json!(["cmd", "/c", "echo", "hello"]) } else { json!(["echo", "hello"]) };
    let manifest = json!({
        "id": id, "name": "Greeter", "version": "1.0", "api": 1, "publisher": "Somebody", "run": run,
        "tab": { "label": "Greet", "groups": [{ "label": "Say", "commands": [
            { "id": "one", "label": "One", "large": true, "icon": "no.such-icon" },
            { "id": "two", "label": "Two", "needs": "model" }, { "id": "three", "label": "Three" }, { "id": "four", "label": "Four" }, { "id": "five", "label": "Five" }
        ] }] }
    });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    folder
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("o3v-plugins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const L: Language = Language::English;

#[test]
fn plugins_are_copied_whole_and_off_until_switched_on() {
    let root = folder("store");
    let (dir, source) = (root.join("plugins"), made(&root, "some.greeter"));
    assert_eq!(install(&dir, &source, L), Ok("some.greeter".into()));
    let one = list(&dir, L).0.remove(0);
    assert!(!one.on && one.folder.join("data/table.csv").is_file());
    store::turn(&dir, &one, true).unwrap();
    assert!(list(&dir, L).0[0].on);
    // another manifest is not the one that was switched on
    let file = one.folder.join("plugin.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("hello", "goodbye")).unwrap();
    assert!(!store::same(&one) && !list(&dir, L).0[0].on);
    // installed again it takes the place of the one before, and is off
    std::fs::remove_file(source.join("data/table.csv")).unwrap();
    store::turn(&dir, &list(&dir, L).0[0], true).unwrap();
    install(&dir, &source, L).unwrap();
    let again = list(&dir, L).0;
    assert!(again.len() == 1 && !again[0].on && !again[0].folder.join("data/table.csv").exists());
    // not from within the folder of the plug-ins, and nothing that is no plug-in
    assert!(install(&dir, &again[0].folder, L).is_err() && install(&dir, &root, L).is_err());
    std::fs::create_dir_all(dir.join("stray")).unwrap();
    assert_eq!(list(&dir, L).1.len(), 1);
    // what does not read switches nothing on
    std::fs::write(dir.join("enabled.json"), "{").unwrap();
    assert!(!list(&dir, L).0[0].on);
    store::remove(&dir, &list(&dir, L).0[0]).unwrap();
    assert!(list(&dir, L).0.is_empty() && source.is_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn plugins_have_a_tab_on_the_ribbon_only_while_they_are_on() {
    let root = folder("ribbon");
    let source = made(&root, "some.greeter");
    let mut studio = Studio::new(App::default()).with_settings_in(root.clone());
    studio.set_product(Product::Modeller);
    let before = studio.ribbon_pages();
    let _ = studio.update(Msg::Plugins(PluginsMsg::Install(source)));
    assert!(matches!(studio.plugins.notice, Some(Ok(_))), "{:?}", studio.plugins.notice);
    assert_eq!(studio.ribbon_pages(), before, "installed is not switched on");
    assert!(studio.commands().iter().all(|c| !c.id.starts_with("plugin.")));
    let _ = studio.update(Msg::Plugins(PluginsMsg::Turn("some.greeter", true)));
    let page = RibbonPage::Plugin("some.greeter");
    assert_eq!(studio.ribbon_pages().last(), Some(&page));
    assert_eq!(studio.plugin_label("some.greeter"), "Greet");
    let shape: Vec<usize> = studio.ribbon_groups_of(page)[0].1.iter().map(|p| p.ids().len()).collect();
    assert_eq!(shape, [1, 3, 1]);
    // every button of it is a command (with an icon, though this one names none there is)
    studio.show_ribbon_page(page);
    let _ = studio.view();
    assert!(!studio.command("plugin.some.greeter.two").enabled && studio.command("plugin.some.greeter.one").enabled);
    // it is on again in the next window
    let next = Studio::new(App::default()).with_settings_in(root.clone());
    assert!(next.ribbon_pages().contains(&page));
    // taking it away asks first
    let _ = studio.update(Msg::Plugins(PluginsMsg::Remove("some.greeter")));
    assert!(studio.ribbon_pages().contains(&page));
    let _ = studio.update(Msg::Plugins(PluginsMsg::Remove("some.greeter")));
    assert_eq!(studio.ribbon_pages(), before);
    assert!(!root.join("plugins/some.greeter").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn plugins_are_not_switched_on_or_started_by_what_presses_the_window_from_outside() {
    let root = folder("outside");
    let source = made(&root, "some.greeter");
    let mut studio = Studio::new(App::default()).with_settings_in(root.clone());
    let _ = studio.update(Msg::Plugins(PluginsMsg::Install(source)));
    studio.dialog = Some(super::super::Dialog::Settings);
    let _ = studio.update(Msg::SettingsPage(SettingsPage::Plugins));
    let _ = studio.update(Msg::Sized(iced::Size::new(1600.0, 1000.0)));
    let press = |studio: &mut Studio, cmd: &str, args: Value| {
        let (call, answer) = crate::remote::RemoteCall::new(cmd, args);
        let _ = studio.ui_command(call);
        answer.try_recv().expect("an answer")
    };
    let why = press(&mut studio, "ui_press", json!({ "name": "Greeter 1.0" })).unwrap_err();
    assert!(why.contains("person at the window"), "{why}");
    assert!(!studio.plugins.all[0].on && !studio.pressed_from_outside);
    // the person does it
    let _ = studio.update(Msg::Plugins(PluginsMsg::Turn("some.greeter", true)));
    assert!(studio.plugins.all[0].on);
    assert!(press(&mut studio, "ui_button", json!({ "id": "plugin.some.greeter.one" })).is_err());
    // whichever way it comes in
    studio.pressed_from_outside = true;
    let _ = studio.update(Msg::Plugins(PluginsMsg::Run("some.greeter", "one")));
    assert!(studio.plugins.runs.is_empty() && matches!(studio.app.status, Status::Error(_)));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn plugins_run_as_a_process_and_say_how_it_ended() {
    let root = folder("run");
    let start = |run: Value| {
        let args: Vec<String> = serde_json::from_value(run).unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        let what = run::Start { program: PathBuf::from(&args[0]), args: &args[1..], folder: &root, command: "one", language: "en", port: 1, pass: Pass::new() };
        run::start(what, "p", "one", move |end| {
            let _ = tell.send(end);
        })
        .map(|run| (run, told))
    };
    let wait = std::time::Duration::from_secs(20);
    let shell = |windows: &str, other: &str| if cfg!(windows) { json!(["cmd", "/c", windows]) } else { json!(["sh", "-c", other, "sh"]) };
    let (run, told) = start(shell("echo %OPEN_BIM_SUITE_COMMAND% %OPEN_BIM_SUITE_LANGUAGE% done", "echo $OPEN_BIM_SUITE_COMMAND $OPEN_BIM_SUITE_LANGUAGE done")).unwrap();
    let end = told.recv_timeout(wait).unwrap();
    assert!(end.number == run.number && !end.stopped && end.said.as_ref().is_ok_and(|said| said.starts_with("one en done")), "{end:?}");
    // the last line of what went wrong
    let (_run, told) = start(shell("echo no such wall 1>&2 & exit 3 &", "echo no such wall 1>&2; exit 3")).unwrap();
    assert!(told.recv_timeout(wait).unwrap().said.is_err_and(|why| why.contains("no such wall")));
    // stopped by its button, or with the window
    // (one program, with nothing below it that stays: `#` keeps the command out of what is asked)
    let sleeps = if cfg!(windows) { json!(["powershell", "-NoProfile", "-Command", "Start-Sleep 60 #"]) } else { json!(["sh", "-c", "exec sleep 60", "sh"]) };
    let (run, told) = start(sleeps).unwrap();
    drop(run);
    assert!(told.recv_timeout(wait).unwrap().stopped);
    assert!(start(json!(["a-program-that-is-not-there"])).is_err());
    std::fs::remove_dir_all(root).unwrap();
}
