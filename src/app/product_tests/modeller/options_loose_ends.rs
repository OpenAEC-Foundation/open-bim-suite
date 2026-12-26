//! The loose ends of the design options: a variant's own file is looked at and not edited or
//! saved over, its joins come along, the project row shows the Git tick, an option with
//! elements asks what becomes of them before it goes, and the panel reads in Dutch.
use suite_modeller::explorer::ExplorerRow;
use suite_modeller::options::quantities;
use suite_modeller::ModelTool;
use crate::app::ext::*;
use crate::app::kinds::modeller::explorer::ExplorerMessage;
use crate::app::kinds::modeller::options::OptionsMessage;
use crate::app::{App, Message, Status};
use crate::loaders::{load_with, Progress, Source};
use bim_core::element::PlanarForm;
use bim_core::options::OptionsRefusal;
use bim_core::{ConnectionDef, ConnectionKind, ElementId, PlanarDef, Shape};
use glam::DVec2;
use openaec_ui::Language;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn send(app: &mut App, m: OptionsMessage) {
    let _ = app.update(Message::Explorer(ExplorerMessage::Options(m)));
}

fn house() -> App {
    let mut app = App::default();
    app.modeller.in_modeller = true;
    app.add_housing_demo();
    app
}

#[test]
fn the_quantities_in_the_pane_are_added_up_from_the_bodies_already_made() {
    use suite_modeller::options::quantities_shown;
    let mut app = house();
    let same = |app: &App, what: &str| {
        let (model, kept) = (&app.modeller.model, &app.modeller.kept);
        let known = model.volumes_of(|e| kept.shown.get(&e.id).map(|_| 0.0));
        assert!(known.is_some(), "{what}: the body of every wall and slab is there");
        let (shown, made) = (quantities_shown(model, kept), quantities(model));
        assert_eq!(shown.elements, made.elements, "{what}");
        assert!((shown.walls - made.walls).abs() < 1e-6 && (shown.slabs - made.slabs).abs() < 1e-6, "{what}: {shown:?}, not {made:?}");
        shown
    };
    let base = same(&app, "the base");
    assert!(base.walls > 1.0 && base.slabs > 1.0);
    let variant = app.modeller.options.variants.last().expect("a variant").name.clone();
    send(&mut app, OptionsMessage::Activate(Some(variant)));
    assert_ne!(same(&app, "a variant"), base);
    // a wall more, that crosses another
    let level = app.document.levels().first().map(|l| l.path.clone());
    let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(1.0, -1.0), end: DVec2::new(1.0, 2.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
    let before = same(&app, "before the wall");
    app.add_element("Wall", level, shape).unwrap();
    assert!(same(&app, "a wall more").walls > before.walls);
}

/// The elements (without joins) of the model shown.
fn bodies(app: &App) -> BTreeSet<ElementId> {
    app.modeller.model.iter().filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect()
}

/// Every element of the project (without joins), whatever the variant shown leaves out.
fn everything(app: &App) -> BTreeSet<ElementId> {
    app.modeller.options.all(&app.modeller.model).filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect()
}

/// The project with a base wall A (0,0)-(5,0) and an option "Annex" with wall B (2.5,-2)-(2.5,2)
/// crossing it, and a cut join of A through B (a base element's join); a base wall D (0,3)-(5,3)
/// and the option's wall C (4.5,2.5)-(4.5,3.5) crossing it, with a join of C through D (an
/// option element's join); saved as the files of a project kept in Git (not committed) in
/// `folder`. Gives the app, the walls A, B, C, D and the joins.
fn crossing(folder: &Path) -> (App, [ElementId; 4], [ElementId; 2]) {
    let mut app = App::default();
    app.modeller.in_modeller = true;
    app.new_model("Ground floor");
    let level = app.document.levels().first().map(|l| l.path.clone());
    let wall = |app: &mut App, a: DVec2, b: DVec2| {
        let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        app.add_element("Wall", level.clone(), shape).unwrap()
    };
    let a = wall(&mut app, DVec2::new(0.0, 0.0), DVec2::new(5.0, 0.0));
    let d = wall(&mut app, DVec2::new(0.0, 3.0), DVec2::new(5.0, 3.0));
    let id = app.modeller.options.add_option("Annex", None).unwrap();
    send(&mut app, OptionsMessage::Edit(Some(id)));
    let b = wall(&mut app, DVec2::new(2.5, -2.0), DVec2::new(2.5, 2.0));
    let c = wall(&mut app, DVec2::new(4.5, 2.5), DVec2::new(4.5, 3.5));
    let join = app.add_element("Cut", level.clone(), Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, a, b))).unwrap();
    let join2 = app.add_element("Cut", level, Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, c, d))).unwrap();
    send(&mut app, OptionsMessage::Edit(None));
    app.modeller.options.add_variant("With annex", &["annex"]).unwrap();
    send(&mut app, OptionsMessage::Activate(Some("With annex".into())));
    let saved = app.save_design_now(&folder.join("huis.ifcx")).unwrap();
    assert!(saved.written >= 3, "{saved:?}");
    (app, [a, b, c, d], [join, join2])
}

fn open(path: &Path) -> App {
    let mut look = App::default();
    look.modeller.in_modeller = true;
    look.set_model(Arc::new(load_with(&Source::File(path.to_path_buf()), &Progress::default()).unwrap()));
    look
}

// ---- a variant's own file is looked at

#[test]
fn a_variant_file_opened_directly_is_not_edited_and_not_saved_over() {
    let dir = tempfile::tempdir().unwrap();
    let (_, [a, ..], _) = crossing(dir.path());
    let file: PathBuf = dir.path().join("variants").join("with-annex.ifcx");
    let on_disk = std::fs::read(&file).unwrap();
    let mut look = open(&file);
    assert!(look.modeller.options_ui.composed);
    let before = look.modeller.model.clone();
    assert!(before.get(a).is_some());
    // its tab is named after the file
    assert_eq!(look.model.as_ref().unwrap().file_name(), "with-annex.ifcx");
    // a tool does not come on
    look.set_model_tool(Some((ModelTool::Wall, "Wall")));
    assert!(look.modeller.tool.is_none(), "no tool on a file for viewing");
    assert_eq!(look.modeller.options_ui.refusal, Some(OptionsRefusal::ViewOnly));
    // a wall picked and deleted stays
    let _ = look.update(Message::Explorer(ExplorerMessage::Select(vec![a])));
    assert!(look.delete_modelled());
    look.keep_model_history();
    assert_eq!(look.modeller.model, before, "the model is as the file gave it");
    assert!(matches!(look.status, Status::Error(_)), "{:?}", look.status);
    // Save over the file is refused, and the file is as it was
    look.status = Status::Ready;
    let task = look.start_save(file.clone(), true);
    assert!(matches!(look.status, Status::Error(_)), "{:?}", look.status);
    drop(task);
    assert_eq!(std::fs::read(&file).unwrap(), on_disk);
}

// ---- its joins come along

#[test]
fn a_variant_file_opened_directly_holds_the_joins_of_its_option_to_a_base_element() {
    let dir = tempfile::tempdir().unwrap();
    let (app, [a, b, c, d], [join, join2]) = crossing(dir.path());
    // in the project: the joins are of the base and the option, shown with the variant
    let all = |app: &App| -> BTreeSet<ElementId> { app.modeller.model.iter().map(|e| e.id).collect() };
    assert_eq!(all(&app), BTreeSet::from([a, b, c, d, join, join2]));
    // the variant's file: the base walls, the option's walls and the joins between them
    let look = open(&dir.path().join("variants").join("with-annex.ifcx"));
    assert_eq!(all(&look), BTreeSet::from([a, b, c, d, join, join2]), "the joins of base walls with the option's walls come along");
    let joined = look.modeller.model.get(join).map(|e| e.shape.clone());
    assert_eq!(joined, Some(Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, a, b))), "a base wall cuts the option's wall");
    let joined = look.modeller.model.get(join2).map(|e| e.shape.clone());
    assert_eq!(joined, Some(Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, c, d))), "the option's wall cuts a base wall");
    // the base alone has no join
    let base = open(&dir.path().join("huis.ifcx"));
    assert_eq!(all(&base), BTreeSet::from([a, d]));
}

// ---- the project row

#[test]
fn the_project_row_shows_the_projects_panel_with_the_git_tick() {
    let mut app = house();
    let wall = app.modeller.model.iter().find(|e| e.name.starts_with("Wall")).unwrap().id;
    let _ = app.update(Message::Explorer(ExplorerMessage::Select(vec![wall])));
    assert!(!app.selected_modelled().is_empty());
    let rows: Vec<ExplorerRow> = app.explorer_rows(Language::English);
    assert_eq!(rows[0].label, "Project");
    assert!(!rows[0].picked);
    let _ = app.update(Message::Explorer(rows[0].on_click.clone()));
    assert!(app.selected_modelled().is_empty(), "the project is picked, no element");
    assert!(app.explorer_rows(Language::English)[0].picked);
    // the right pane shows the project's panel, with the tick for Git
    let p = app.theme.palette();
    {
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 2400.0), app.options_panel(p, Language::English).expect("the panel"));
        assert!(ui.find("Keep in Git").is_ok());
    }
    // picking an element leaves the project row
    let _ = app.update(Message::Explorer(ExplorerMessage::Select(vec![wall])));
    assert!(!app.explorer_rows(Language::English)[0].picked);
}

// ---- an option with elements asks first

#[test]
fn deleting_an_option_with_elements_asks_and_moves_them_to_the_base_or_deletes_them() {
    for keep in [true, false] {
        let mut app = house();
        let base_shown = bodies(&app);
        let all_before = everything(&app);
        let dormer: BTreeSet<ElementId> = app.modeller.options.option("dormer").unwrap().elements.clone();
        assert_eq!(dormer.len(), 5, "four walls and a roof slab");
        send(&mut app, OptionsMessage::DeleteOption("dormer".into()));
        // asked: nothing is removed yet
        assert_eq!(app.modeller.options_ui.deleting.as_deref(), Some("dormer"));
        assert!(app.modeller.options.option("dormer").is_some());
        // the question is in the panel, in Dutch
        let p = app.theme.palette();
        let messages: Vec<Message> = {
            let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 2400.0), app.options_panel(p, Language::Dutch).expect("the panel"));
            assert!(ui.find("Wat gebeurt er met de elementen van 'Dormer' (5)?").is_ok());
            ui.click(if keep { "Naar de basis verplaatsen" } else { "Mee verwijderen" }).expect("the answer");
            ui.into_messages().collect()
        };
        for m in messages {
            let _ = app.update(m);
        }
        assert!(app.modeller.options_ui.deleting.is_none());
        assert!(app.modeller.options.option("dormer").is_none());
        if keep {
            assert_eq!(everything(&app), all_before, "nothing is lost");
            // in the base now: shown with the base alone
            let base = app.modeller.options.model_of(&app.modeller.model, &[]);
            let ids: BTreeSet<ElementId> = base.iter().filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect();
            assert_eq!(ids, base_shown.union(&dormer).copied().collect::<BTreeSet<_>>());
            assert_eq!(quantities(&base).elements, 16, "the base of 11 elements and the dormer's 5");
        } else {
            assert_eq!(everything(&app), all_before.difference(&dormer).copied().collect::<BTreeSet<_>>());
        }
        // one step: taken back, the option and its elements are there again
        app.undo_step();
        assert!(app.modeller.options.option("dormer").is_some());
        assert_eq!(everything(&app), all_before);
    }
    // an option without elements goes at once
    let mut app = house();
    let empty = app.modeller.options.add_option("Porch", None).unwrap();
    send(&mut app, OptionsMessage::DeleteOption(empty.clone()));
    assert!(app.modeller.options.option(&empty).is_none() && app.modeller.options_ui.deleting.is_none());
    // the question can be dropped
    send(&mut app, OptionsMessage::DeleteOption("garage".into()));
    send(&mut app, OptionsMessage::CancelDelete);
    assert!(app.modeller.options_ui.deleting.is_none() && app.modeller.options.option("garage").is_some());
}

// ---- the panel in Dutch

/// Whether the panel in `language` shows `text`.
fn shows(app: &App, language: Language, text: &str) -> bool {
    let p = app.theme.palette();
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 3000.0), app.options_panel(p, language).expect("the panel"));
    ui.find(text).is_ok()
}

#[test]
fn the_options_panel_reads_in_dutch() {
    let mut app = house();
    send(&mut app, OptionsMessage::Git(true));
    // what the panel holds, in Dutch
    let dutch = ["In Git bijhouden", "Ontwerpopties", "Varianten", "Alleen de basis", "Bewerken", "Verwijderen", "Optie toevoegen", "Elementen", "Wanden (m³)", "Vloeren (m³)", "Opties in één groep sluiten elkaar uit.", "Variant van het getoonde toevoegen", "5 elementen · 0 weggehaald"];
    let missing: Vec<&&str> = dutch.iter().filter(|t| !shows(&app, Language::Dutch, t)).collect();
    assert!(missing.is_empty(), "not in Dutch: {missing:?}");
    // and none of it in English, or in the awkward words used before
    let english = ["Keep in Git", "Design options", "Variants", "Base only", "Edit", "Delete", "Add option", "Elements", "Walls (m³)", "Slabs (m³)", "Options in one group exclude each other.", "Variant of what is shown", "Bijhouden in Git", "Variant van wat getoond wordt"];
    let left: Vec<&&str> = english.iter().filter(|t| shows(&app, Language::Dutch, t)).collect();
    assert!(left.is_empty(), "found in the Dutch panel: {left:?}");
    // the explorer's rows
    app.modeller.explorer_open.extend(["options".to_string(), "variants".to_string()]);
    let rows = app.explorer_rows(Language::Dutch);
    let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    for l in ["Ontwerpopties", "Varianten", "Basis", "Alleen de basis"] {
        assert!(labels.contains(&l), "{l} in {labels:?}");
    }
    assert!(rows.iter().any(|r| r.beside == "in bewerking"), "{rows:?}");
    // the selected elements: what option they belong to
    let wall = app.modeller.model.iter().find(|e| e.name.starts_with("Wall")).unwrap().id;
    let _ = app.update(Message::Explorer(ExplorerMessage::Select(vec![wall])));
    let p = app.theme.palette();
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), iced::Size::new(320.0, 2400.0), app.option_of_selection(p, Language::Dutch).expect("the selection's panel"));
    for t in ["Hoort bij", "Verplaatsen naar", "Weggehaald door"] {
        assert!(ui.find(t).is_ok(), "{t}");
    }
}
