//! Design options and variants: a terraced house with a dormer, an extension of 1.2 m or of
//! 2.4 m and a garage, in the variants Basis, Comfort and Maximaal.
use suite_modeller::options::{quantities, Quantities};
use suite_modeller::explorer::ExplorerRow;
use crate::app::ext::*;
use crate::app::kinds::modeller::explorer::ExplorerMessage;
use crate::app::kinds::modeller::options::{OptionField, OptionsMessage};
use crate::app::{App, Message};
use crate::loaders::{load_with, Progress, Source};
use bim_core::{ElementId, Shape};
use openaec_ui::Language;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

const BASIS: Quantities = Quantities { elements: 11, walls: 34.56, slabs: 38.64 };
const COMFORT: Quantities = Quantities { elements: 20, walls: 41.0, slabs: 43.76 };
const MAXIMAAL: Quantities = Quantities { elements: 26, walls: 52.16, slabs: 57.04 };

fn send(app: &mut App, m: OptionsMessage) {
    let _ = app.update(Message::Explorer(ExplorerMessage::Options(m)));
}

fn house() -> App {
    let mut app = App::default();
    app.modeller.in_modeller = true;
    app.add_housing_demo();
    app
}

/// The connections of the project as (kind, primary, secondary) by name, sorted.
fn connections(app: &App) -> Vec<String> {
    let name = |id| app.modeller.model.get(id).map_or_else(String::new, |e| e.name.clone());
    let mut found: Vec<String> = app
        .modeller
        .options
        .all(&app.modeller.model)
        .filter_map(|e| match &e.shape {
            Shape::Connection(c) => Some(format!("{:?} {} {}", c.kind, name(c.primary), name(c.secondary))),
            _ => None,
        })
        .collect();
    found.sort();
    found
}

#[test]
fn the_housing_demo_has_no_connection_elements_before_and_after_the_rule_table() {
    // its walls are joined at their corners by the walls themselves, so no connection element
    // exists; a connection that appeared here would be the rule table joining what it must not
    assert_eq!(connections(&house()), Vec::<String>::new());
}

#[test]
fn the_housing_demo_has_no_corner_left_unjoined() {
    for variant in [None, Some("Basis"), Some("Comfort"), Some("Maximaal")] {
        let mut app = house();
        if let Some(v) = variant {
            send(&mut app, OptionsMessage::Activate(Some(v.into())));
        }
        let corners = app.unjoined_corners();
        assert!(corners.is_empty(), "{variant:?}: unjoined corners at {corners:?}");
    }
}

#[test]
fn the_housing_demo_names_its_levels_walls_and_options_in_the_language_of_the_window() {
    let names = |language: openaec_ui::Language| {
        crate::app::set_ui_language(language);
        let mut app = App::default();
        app.modeller.in_modeller = true;
        app.add_housing_demo();
        let mut names: Vec<String> = app.document.levels().iter().map(|l| l.name.clone()).collect();
        names.extend(app.modeller.options.options.iter().map(|o| o.name.clone()));
        names
    };
    let dutch = names(openaec_ui::Language::Dutch);
    for expected in ["Begane grond", "Eerste verdieping", "Dakkapel", "Uitbouw 1,2 m", "Uitbouw 2,4 m", "Garage"] {
        assert!(dutch.iter().any(|n| n == expected), "{expected} in {dutch:?}");
    }
    let english = names(openaec_ui::Language::English);
    for expected in ["Ground floor", "First floor", "Dormer", "Extension 1.2 m", "Extension 2.4 m"] {
        assert!(english.iter().any(|n| n == expected), "{expected} in {english:?}");
    }
}

fn same(a: Quantities, b: Quantities, what: &str) {
    assert_eq!(a.elements, b.elements, "{what}: elements");
    assert!((a.walls - b.walls).abs() < 1e-6, "{what}: walls {} m3, not {}", a.walls, b.walls);
    assert!((a.slabs - b.slabs).abs() < 1e-6, "{what}: slabs {} m3, not {}", a.slabs, b.slabs);
}

/// The quantities of the variant named (none: the base alone), as the app shows it.
fn shown(app: &mut App, variant: Option<&str>) -> Quantities {
    send(app, OptionsMessage::Activate(variant.map(str::to_string)));
    quantities(&app.modeller.model)
}

/// The elements (without joins) of a model.
fn bodies(model: &bim_core::Model) -> BTreeSet<ElementId> {
    model.iter().filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect()
}

// ---- the data model and the filtering

#[test]
fn the_variants_of_the_terraced_house_hold_what_was_worked_out_by_hand() {
    let mut app = house();
    // Basis: two storeys of walls on a 5.4 x 9 m centre line, 0.2 thick, 3 m high:
    // 2 x 28.8 x 0.2 x 3 = 34.56 m3; three slabs of 5.6 x 9.2 x 0.25 = 3 x 12.88 = 38.64 m3
    same(shown(&mut app, Some("Basis")), BASIS, "Basis");
    // Comfort: the dormer's walls (10 m x 0.2 x 2.5 = 5.0) and slab (3.2 x 2.2 x 0.25 = 1.76)
    // added, the extension's walls (7.8 m x 0.2 x 3 = 4.68) and two slabs (2 x 5.6 x 1.2 x
    // 0.25 = 3.36) added, the rear wall it takes away (5.4 x 0.2 x 3 = 3.24) less
    same(shown(&mut app, Some("Comfort")), COMFORT, "Comfort");
    // Maximaal: the extension of 2.4 m (10.2 m x 0.6 = 6.12; 2 x 5.6 x 2.4 x 0.25 = 6.72) and
    // the garage (18 m x 0.2 x 2.7 = 9.72; 2 x 3.2 x 6.2 x 0.25 = 9.92)
    same(shown(&mut app, Some("Maximaal")), MAXIMAAL, "Maximaal");
    same(shown(&mut app, None), BASIS, "the base alone");
    // what is shown is what the view, the plans and the schedules are made of
    same(shown(&mut app, Some("Comfort")), COMFORT, "Comfort again");
    let scene = app.model.clone().unwrap();
    let in_view: BTreeSet<u64> = scene.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
    assert!(bodies(&app.modeller.model).iter().all(|id| in_view.contains(&id.0)), "every element of the variant is in the view");
    let parked: Vec<u64> = app.modeller.options.parked.iter().map(|e| e.id.0).collect();
    assert!(!parked.is_empty() && parked.iter().all(|id| !in_view.contains(id)), "what the variant leaves out is not");
}

#[test]
fn an_exclusive_group_holds_one_option_at_a_time() {
    let mut app = house();
    let comfort = app.modeller.options.variant("Comfort").unwrap().options.clone();
    assert_eq!(comfort, ["dormer", "extension-1-2-m"]);
    // the other extension in Comfort takes the place of the first
    send(&mut app, OptionsMessage::InVariant("Comfort".into(), "extension-2-4-m".into(), true));
    assert_eq!(app.modeller.options.variant("Comfort").unwrap().options, ["dormer", "extension-2-4-m"]);
    // editing an option shows it in the place of the others of its group
    send(&mut app, OptionsMessage::Activate(Some("Maximaal".into())));
    send(&mut app, OptionsMessage::Edit(Some("extension-1-2-m".into())));
    assert_eq!(app.modeller.options.choice(), ["dormer", "garage", "extension-1-2-m"]);
    let short = app.modeller.options.option("extension-1-2-m").unwrap().elements.clone();
    let long = app.modeller.options.option("extension-2-4-m").unwrap().elements.clone();
    assert!(short.iter().all(|id| app.modeller.model.get(*id).is_some()));
    assert!(long.iter().all(|id| app.modeller.model.get(*id).is_none()));
    // a variant made of an option and its group mate keeps one
    assert!(app.modeller.options.add_variant("Both", &["extension-1-2-m", "extension-2-4-m"]).is_ok());
    assert_eq!(app.modeller.options.variant("Both").unwrap().options.len(), 1);
}

#[test]
fn a_new_element_goes_into_the_option_edited_and_undo_takes_it_back() {
    let mut app = house();
    send(&mut app, OptionsMessage::Edit(Some("garage".into())));
    let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::new(3.0, 14.0), end: glam::DVec2::new(5.0, 14.0), base: 0.0, height: 2.7 };
    let id = app.add_element("Wall", None, Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    assert_eq!(app.modeller.options.option_of(id), Some("garage"));
    // the base shown: the garage and its new wall are parked, not gone
    send(&mut app, OptionsMessage::Edit(None));
    send(&mut app, OptionsMessage::Activate(Some("Basis".into())));
    assert!(app.modeller.model.get(id).is_none() && app.modeller.options.parked.iter().any(|e| e.id == id));
    // back, step by step: the garage edited again, then the wall gone with its option
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.get(id).is_some(), "the garage is edited again");
    assert_eq!(app.modeller.options.editing.as_deref(), Some("garage"));
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.get(id).is_none() && app.modeller.options.option_of(id).is_none());
    // the option itself is deleted with its elements
    let garage: Vec<ElementId> = app.modeller.options.option("garage").unwrap().elements.iter().copied().collect();
    send(&mut app, OptionsMessage::DeleteOption("garage".into()));
    // it has elements: what becomes of them is asked, and here they go with it
    assert_eq!(app.modeller.options_ui.deleting.as_deref(), Some("garage"));
    send(&mut app, OptionsMessage::ConfirmDelete("garage".into(), false));
    assert!(app.modeller.options.option("garage").is_none());
    assert!(garage.iter().all(|id| app.modeller.model.get(*id).is_none() && !app.modeller.options.parked.iter().any(|e| e.id == *id)));
    assert_eq!(app.modeller.options.variant("Maximaal").unwrap().options, ["dormer", "extension-2-4-m"]);
}

#[test]
fn selected_elements_move_to_an_option_and_an_option_takes_base_elements_away() {
    let mut app = house();
    send(&mut app, OptionsMessage::Activate(None));
    let wall = app.modeller.model.iter().find(|e| e.name.starts_with("Wall")).unwrap().id;
    app.select_elements(&[wall]);
    send(&mut app, OptionsMessage::AssignSelected(Some("garage".into())));
    assert_eq!(app.modeller.options.option_of(wall), Some("garage"));
    assert!(app.modeller.model.get(wall).is_none(), "the base alone no longer shows it");
    send(&mut app, OptionsMessage::Edit(Some("garage".into())));
    app.select_elements(&[wall]);
    send(&mut app, OptionsMessage::AssignSelected(None));
    assert_eq!(app.modeller.options.option_of(wall), None);
    // taken away by the dormer: the dormer shown leaves it out
    app.select_elements(&[wall]);
    send(&mut app, OptionsMessage::RemoveSelected("dormer".into(), true));
    assert!(app.modeller.options.option("dormer").unwrap().removes.contains(&wall));
    send(&mut app, OptionsMessage::Edit(Some("dormer".into())));
    assert!(app.modeller.model.get(wall).is_none());
    send(&mut app, OptionsMessage::RestoreAll("dormer".into()));
    assert!(app.modeller.model.get(wall).is_some());
}

#[test]
fn options_and_variants_are_named_added_and_refused_in_the_panel() {
    let mut app = house();
    send(&mut app, OptionsMessage::NewOptionName("Dormer".into()));
    send(&mut app, OptionsMessage::AddOption);
    assert_eq!(app.modeller.options_ui.refusal, Some(bim_core::options::OptionsRefusal::NameTaken));
    send(&mut app, OptionsMessage::NewOptionName("Veranda".into()));
    send(&mut app, OptionsMessage::NewOptionGroup("garden".into()));
    send(&mut app, OptionsMessage::AddOption);
    assert_eq!(app.modeller.options.option("veranda").unwrap().group.as_deref(), Some("garden"));
    send(&mut app, OptionsMessage::Typed("veranda".into(), OptionField::Name, "Porch".into()));
    send(&mut app, OptionsMessage::TypedDone);
    assert_eq!(app.modeller.options.option("veranda").unwrap().name, "Porch");
    // a variant of what is shown now
    send(&mut app, OptionsMessage::Activate(Some("Comfort".into())));
    send(&mut app, OptionsMessage::NewVariantName("Comfort plus".into()));
    send(&mut app, OptionsMessage::AddVariant);
    assert_eq!(app.modeller.options.variant("Comfort plus").unwrap().options, ["dormer", "extension-1-2-m"]);
    assert_eq!(app.modeller.options.active.as_deref(), Some("Comfort plus"));
    // the explorer lists them; a click on a variant shows it
    app.modeller.explorer_open.extend(["options".to_string(), "variants".to_string()]);
    let rows: Vec<ExplorerRow> = app.explorer_rows(Language::English);
    let row = |label: &str| rows.iter().find(|r| r.label == label).cloned().unwrap_or_else(|| panic!("no row {label}"));
    assert_eq!(row("Design options").count, Some(5));
    assert_eq!(row("Variants").count, Some(4));
    assert_eq!(row("Comfort plus").beside, "shown");
    assert_eq!(row("Base").beside, "editing");
    let _ = app.update(Message::Explorer(row("Maximaal").on_click));
    same(quantities(&app.modeller.model), MAXIMAAL, "Maximaal from the explorer");
    // the right pane shows the panel with its Git tick
    let p = app.theme.palette();
    let messages: Vec<Message> = {
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 2400.0), app.options_panel(p, Language::English).expect("the panel"));
        assert!(ui.find("Keep in Git").is_ok() && ui.find("Add option").is_ok());
        ui.click("Base only").expect("the tick of the base alone");
        ui.into_messages().collect()
    };
    for m in messages {
        let _ = app.update(m);
    }
    assert_eq!(app.modeller.options.active, None);
}

// ---- the files and Git

fn git(folder: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(folder).args(args).output().expect("git runs");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A folder that is a checkout with a name and an address of its own; none without git.
fn checkout() -> Option<tempfile::TempDir> {
    if !suite_domain::project_git::installed() {
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    for (k, v) in [("user.name", "Tester"), ("user.email", "tester@firm.example"), ("commit.gpgsign", "false")] {
        git(dir.path(), &["config", k, v]);
    }
    Some(dir)
}

fn subjects(folder: &Path) -> Vec<String> {
    git(folder, &["log", "--format=%s"]).lines().map(str::to_string).collect()
}

#[test]
fn a_project_kept_in_git_is_a_file_per_option_and_variant_and_a_commit_per_save() {
    let Some(repo) = checkout() else { return };
    // the project in a folder of a checkout: that checkout keeps it
    let folder = repo.path().join("rijwoning");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("rij.ifcx");
    let mut app = house();
    send(&mut app, OptionsMessage::Git(true));
    let saved = app.save_design_now(&path).unwrap();
    assert!(!folder.join(".git").exists(), "the checkout around it is used");
    for f in ["rij.ifcx", "options/dormer.ifcx", "options/extension-1-2-m.ifcx", "options/extension-2-4-m.ifcx", "options/garage.ifcx", "variants/basis.ifcx", "variants/comfort.ifcx", "variants/maximaal.ifcx"] {
        assert!(folder.join(f).is_file(), "{f}");
    }
    assert_eq!(saved.written, 8);
    assert!(matches!(&saved.commit, Ok(Some(_))), "{:?}", saved.commit);
    assert_eq!(subjects(repo.path()), ["Save: project 'rij' started, option 'Dormer' added, option 'Extension 1.2 m' added, option 'Extension 2.4 m' added, option 'Garage' added, variant 'Basis' added, variant 'Comfort' added, variant 'Maximaal' added"]);
    // only the project's files are committed
    std::fs::write(repo.path().join("notes.txt"), "not the project's").unwrap();
    // a node a line
    let text = std::fs::read_to_string(folder.join("options/dormer.ifcx")).unwrap();
    assert!(text.lines().filter(|l| l.trim_start().starts_with("{\"")).count() >= 6, "{text}");
    let variant = std::fs::read_to_string(folder.join("variants/comfort.ifcx")).unwrap();
    assert!(variant.contains("\"uri\":\"../rij.ifcx\"") && variant.contains("\"uri\":\"../options/dormer.ifcx\"") && variant.contains("\"uri\":\"../options/extension-1-2-m.ifcx\""), "{variant}");
    // saved again unchanged: no file written, no commit
    let again = app.save_design_now(&path).unwrap();
    assert_eq!((again.written, &again.commit), (0, &Ok(None)));
    assert_eq!(subjects(repo.path()).len(), 1);
    // another variant shown: said so
    send(&mut app, OptionsMessage::Activate(Some("Comfort".into())));
    app.save_design_now(&path).unwrap();
    assert_eq!(subjects(repo.path())[0], "Save: variant 'Comfort' shown");
    // an option renamed, a variant removed
    send(&mut app, OptionsMessage::Typed("garage".into(), OptionField::Name, "Carport".into()));
    send(&mut app, OptionsMessage::TypedDone);
    send(&mut app, OptionsMessage::DeleteVariant("Basis".into()));
    app.save_design_now(&path).unwrap();
    assert_eq!(subjects(repo.path())[0], "Save: option 'Carport' changed, variant 'Basis' removed");
    assert!(!folder.join("variants/basis.ifcx").exists());
    // the base changed: an element of the base renamed
    send(&mut app, OptionsMessage::Activate(None));
    let wall = app.modeller.model.iter().find(|e| e.name.starts_with("Wall")).unwrap().id;
    let mut e = app.modeller.model.get(wall).unwrap().clone();
    e.name = "Front wall".into();
    app.modeller.model.insert(e);
    app.show_modelled();
    app.save_design_now(&path).unwrap();
    assert_eq!(subjects(repo.path())[0], "Save: base changed, base shown");
    assert_eq!(git(repo.path(), &["status", "--porcelain"]), "?? notes.txt");
    // the history in the right pane
    assert_eq!(app.modeller.options_ui.history.len(), 4);
    assert_eq!(app.modeller.options_ui.history[0].subject, "Save: base changed, base shown");
}

#[test]
fn a_project_kept_in_git_opens_again_as_it_was_and_each_variant_file_opens_as_that_variant() {
    let Some(repo) = checkout() else { return };
    let path = repo.path().join("rij.ifcx");
    let mut app = house();
    send(&mut app, OptionsMessage::Git(true));
    send(&mut app, OptionsMessage::Activate(Some("Comfort".into())));
    app.save_design_now(&path).unwrap();
    // opened again: the same options, variants and elements
    let mut back = App::default();
    back.modeller.in_modeller = true;
    back.set_model(Arc::new(load_with(&Source::File(path.clone()), &Progress::default()).unwrap()));
    let (a, b) = (&app.modeller.options, &back.modeller.options);
    assert_eq!((&a.options, &a.variants, &a.active, a.git), (&b.options, &b.variants, &b.active, b.git));
    assert_eq!(back.modeller.file.as_deref(), Some(path.as_path()));
    assert!(matches!(&back.save_target, Some(crate::app::SaveTarget::Model(to, _)) if *to == path), "Save writes over the project that was opened");
    let all = |app: &App| -> BTreeSet<ElementId> { app.modeller.options.all(&app.modeller.model).filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect() };
    assert_eq!(all(&back), all(&app));
    for (variant, q) in [(Some("Basis"), BASIS), (Some("Comfort"), COMFORT), (Some("Maximaal"), MAXIMAAL), (None, BASIS)] {
        same(shown(&mut back, variant), q, &format!("{variant:?} opened again"));
    }
    // a variant's file read by the ordinary loader: the elements of that variant
    for (name, q) in [("Basis", BASIS), ("Comfort", COMFORT), ("Maximaal", MAXIMAAL)] {
        let file = repo.path().join(crate::export::variants::variant_file(name));
        let loaded = load_with(&Source::File(file.clone()), &Progress::default()).unwrap();
        let defined: BTreeSet<ElementId> = loaded.project.elements.iter().filter_map(|d| serde_json::from_value::<bim_core::Element>(d.clone()).ok()).filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect();
        let choice = app.modeller.options.choice_of(Some(name));
        assert_eq!(defined, bodies(&app.modeller.options.model_of(&app.modeller.model, &choice)), "{name}");
        // and in the Modeller: shown to look at, not tied to a file to save over
        let mut look = App::default();
        look.modeller.in_modeller = true;
        look.set_model(Arc::new(loaded));
        same(quantities(&look.modeller.model), q, name);
        assert!(look.modeller.file.is_none() && look.modeller.options_ui.composed && look.modeller.options.is_empty());
    }
}

#[test]
fn without_git_the_options_are_kept_in_the_one_file() {
    let mut app = house();
    send(&mut app, OptionsMessage::Activate(Some("Maximaal".into())));
    let scene = app.model.clone().unwrap();
    let bytes = crate::export::to_bytes(&scene, &app.document_now(), "rij.ifcx").unwrap();
    let loaded = load_with(&Source::Bytes { name: "rij.ifcx".into(), data: Arc::new(bytes) }, &Progress::default()).unwrap();
    let mut back = App::default();
    back.modeller.in_modeller = true;
    back.set_model(Arc::new(loaded));
    assert_eq!(back.modeller.options.options, app.modeller.options.options);
    assert_eq!(back.modeller.options.variants, app.modeller.options.variants);
    same(quantities(&back.modeller.model), MAXIMAAL, "Maximaal opened again");
    for (variant, q) in [(Some("Basis"), BASIS), (Some("Comfort"), COMFORT), (None, BASIS)] {
        same(shown(&mut back, variant), q, &format!("{variant:?} from the one file"));
    }
}
