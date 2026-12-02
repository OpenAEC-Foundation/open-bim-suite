#![allow(unused_imports, dead_code)]
//! Tests of the docs crate that drive `update` or the views, so they run here.

pub mod docs {
    #![allow(unused_imports, dead_code)]
    use suite_docs::*;
    use crate::app::ext::*;
    use crate::app::{App, Message, FONT_BOLD};
    use crate::selection::Pickable;
    use crate::theme::Palette;
    use bim_docs::git::{Commit, Standing as GitStanding};
    use bim_docs::{Document, ElementLink, File, Kind, Register, Service, State, Status as Standing, Sync};
    use iced::widget::text::Wrapping;
    use iced::widget::{button, column, container, row, rule, scrollable, svg, text, text_input, Column};
    use iced::{Center, Element, Fill, Padding, Task};
    use openaec_ui::Language;
    use std::path::PathBuf;
    use std::sync::Arc;
    use web_time::{Duration, Instant};

    use crate::app::{DocTab, Status};


    use crate::model::{Layer, Model};


    use std::path::Path;

    /// A fresh project folder with `files` in it.
    fn project(name: &str, files: &[&str]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("o3v-docs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, file.as_bytes()).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn send(app: &mut App, message: DocsMessage) {
        let _ = app.update(Message::Docs(message));
    }

    /// Reads the project folder at once, as the reading thread would.
    fn read(app: &mut App) {
        let folder = app.docs.folder.clone().expect("a project folder");
        send(app, DocsMessage::Read(Box::new(read_project(folder))));
    }

    /// An app with Docs open on the project folder `root`.
    fn opened(root: &Path) -> App {
        let mut app = App::default();
        send(&mut app, DocsMessage::Open);
        send(&mut app, DocsMessage::Chosen(Some(root.to_path_buf())));
        read(&mut app);
        app
    }

    fn shows(app: &App, wording: &str) -> bool {
        let mut ui = crate::app::test_ui(app, iced::Size::new(1400.0, 900.0));
        ui.find(wording).is_ok()
    }

    /// An IFCX model of two squares: elements 10 and 20, each with a GlobalId, a name and its
    /// node path.
    fn model() -> Arc<Model> {
        let mut positions = Vec::new();
        for x in [0.0, 2.0] {
            positions.extend_from_slice(&[x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, x, 1.0, 0.0]);
        }
        let layer = Layer {
            name: "Walls".into(),
            positions,
            indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
            elements: vec![(10, 0, 6), (20, 6, 6)],
            props: vec![
                (10, r#"{"Name":"Wall 10","GlobalId":"g-10","Id":"path-10"}"#.into()),
                (20, r#"{"Name":"Wall 20","GlobalId":"g-20","Id":"path-20"}"#.into()),
            ],
            ..Layer::default()
        };
        Arc::new(Model::new(PathBuf::from("kade12.ifcx"), "IFCX", vec![layer]))
    }

    #[test]
    fn the_docs_tab_opens_without_a_model_and_asks_for_the_project_folder() {
        let mut app = App::default();
        send(&mut app, DocsMessage::Open);
        assert_eq!(app.doc_tabs(), [DocTab::Model, DocTab::Docs]);
        assert_eq!(app.active_doc_tab(), 1);
        assert!(shows(&app, "Choose project folder…"));
        let _ = app.update(Message::SelectTab(0));
        assert!(!app.docs.shown);
        let _ = app.update(Message::SelectTab(1));
        assert!(app.docs.shown);
        let _ = app.update(Message::CloseTab(1));
        assert_eq!(app.doc_tabs(), [DocTab::Model]);
        assert!(!app.docs.shown);
    }

    #[test]
    fn a_project_folder_shows_its_folders_and_the_files_of_the_picked_one() {
        let root = project("lists", &["model/kade12.ifc", "drawings/A-101.pdf", "notes.txt"]);
        let mut app = opened(&root);
        assert!(shows(&app, "notes.txt") && shows(&app, "drawings") && shows(&app, "model"));
        assert!(!shows(&app, "A-101.pdf"));
        send(&mut app, DocsMessage::Folder("drawings".into()));
        assert!(shows(&app, "A-101.pdf"));
        assert!(!shows(&app, "notes.txt"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn recording_a_revision_writes_its_entry_and_a_later_change_of_the_file_shows() {
        let root = project("record", &["drawings/A-101.pdf"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Folder("drawings".into()));
        send(&mut app, DocsMessage::Pick("drawings/A-101.pdf".into()));
        send(&mut app, DocsMessage::Code("P01".into()));
        send(&mut app, DocsMessage::Note("for coordination".into()));
        send(&mut app, DocsMessage::Record);
        assert_eq!(std::fs::read_dir(root.join(bim_docs::REGISTER_FOLDER)).expect("the register").count(), 1);
        let document = app.docs.register.of("drawings/A-101.pdf").expect("its entry");
        assert_eq!((document.revision.as_str(), document.revisions.len(), document.revisions[0].note.as_str()), ("P01", 1, "for coordination"));
        assert!(app.docs.code.is_empty() && app.docs.note.is_empty(), "the fields are empty for the next revision");
        assert!(shows(&app, "P01"));
        assert!(!shows(&app, "changed since P01"));
        // the file changes, and the folder is read again
        std::fs::write(root.join("drawings/A-101.pdf"), b"a longer drawing than the one recorded").unwrap();
        read(&mut app);
        assert!(shows(&app, "changed since P01"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn recording_without_a_code_writes_nothing_and_says_so() {
        let root = project("nocode", &["notes.txt"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Pick("notes.txt".into()));
        send(&mut app, DocsMessage::Record);
        assert!(!root.join(bim_docs::SUITE_FOLDER).exists());
        assert!(shows(&app, "Give the revision a code first"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_title_and_a_status_are_kept_in_the_register() {
        let root = project("title", &["notes.txt"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Pick("notes.txt".into()));
        send(&mut app, DocsMessage::Title("Site notes".into()));
        send(&mut app, DocsMessage::SaveTitle);
        send(&mut app, DocsMessage::Standing(Standing::Published));
        // as someone else reads it from the folder
        let register = Register::read(&root);
        assert_eq!(register.documents.len(), 1, "one entry for both changes");
        let document = register.of("notes.txt").expect("its entry");
        assert_eq!((document.title.as_str(), document.status), ("Site notes", Standing::Published));
        assert!(!document.by.is_empty() && !document.changed.is_empty());
        assert!(shows(&app, "Site notes"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_document_links_to_the_selected_elements_and_a_link_selects_its_element_again() {
        let root = project("links", &["drawings/A-101.pdf"]);
        let mut app = opened(&root);
        app.set_model(model());
        app.sel.extend([Pickable::Element(10), Pickable::Element(20)]);
        app.selection_changed();
        send(&mut app, DocsMessage::Open);
        send(&mut app, DocsMessage::Folder("drawings".into()));
        send(&mut app, DocsMessage::Pick("drawings/A-101.pdf".into()));
        send(&mut app, DocsMessage::Link);
        let document = app.docs.register.of("drawings/A-101.pdf").expect("its entry");
        let links: Vec<_> = document.elements.iter().map(|e| (e.key.as_str(), e.path.as_str(), e.name.as_str(), e.model.as_str())).collect();
        assert_eq!(links, [("g-10", "path-10", "Wall 10", "kade12.ifcx"), ("g-20", "path-20", "Wall 20", "kade12.ifcx")]);
        assert!(shows(&app, "Wall 10") && shows(&app, "Wall 20"));
        // a link goes to its element in the model
        app.sel.clear();
        app.selection_changed();
        send(&mut app, DocsMessage::Go("g-20".into()));
        assert_eq!(app.sel.items(), [Pickable::Element(20)]);
        assert!(!app.docs.shown, "the model shows");
        // and a link can be undone
        send(&mut app, DocsMessage::Open);
        send(&mut app, DocsMessage::Unlink("g-10".into()));
        assert_eq!(Register::read(&root).of("drawings/A-101.pdf").map(|d| d.elements.len()), Some(1));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_selected_element_lists_the_documents_about_it_and_one_opens_in_docs() {
        let root = project("element", &["drawings/plans/A-101.pdf", "notes.txt"]);
        let mut app = opened(&root);
        app.set_model(model());
        app.sel.set(Some(Pickable::Element(10)));
        app.selection_changed();
        send(&mut app, DocsMessage::Open);
        send(&mut app, DocsMessage::Pick("drawings/plans/A-101.pdf".into()));
        send(&mut app, DocsMessage::Title("Ground floor plan".into()));
        send(&mut app, DocsMessage::SaveTitle);
        send(&mut app, DocsMessage::Standing(Standing::Shared));
        send(&mut app, DocsMessage::Link);
        // back at the model, the wall says which document is about it
        let _ = app.update(Message::SelectTab(0));
        assert!(shows(&app, "DOCUMENTS") && shows(&app, "Ground floor plan"));
        assert!(shows(&app, "Shared"));
        // the other wall has none
        app.sel.set(Some(Pickable::Element(20)));
        app.selection_changed();
        assert!(!shows(&app, "DOCUMENTS") && !shows(&app, "Ground floor plan"));
        // the document opens in Docs: its folder shows, open in the tree, and it is picked
        send(&mut app, DocsMessage::Show("drawings/plans/A-101.pdf".into()));
        assert!(app.docs.shown);
        assert_eq!((app.docs.at.as_str(), app.docs.pick.as_deref()), ("drawings/plans", Some("drawings/plans/A-101.pdf")));
        assert!(app.docs.opened.contains("drawings") && app.docs.opened.contains("drawings/plans"));
        assert_eq!(app.docs.title, "Ground floor plan");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_register_is_read_for_a_model_before_docs_was_opened() {
        let root = project("known", &["drawings/A-101.pdf"]);
        // someone linked the plan to wall 10 before
        {
            let mut app = opened(&root);
            app.set_model(model());
            app.sel.set(Some(Pickable::Element(10)));
            app.selection_changed();
            send(&mut app, DocsMessage::Open);
            send(&mut app, DocsMessage::Folder("drawings".into()));
            send(&mut app, DocsMessage::Pick("drawings/A-101.pdf".into()));
            send(&mut app, DocsMessage::Link);
        }
        // a fresh start with that folder chosen, Docs not opened
        let mut app = App::default();
        assert!(!app.docs_wants_register(), "no folder, nothing to read");
        app.docs.folder = Some(root.clone());
        assert!(app.docs_wants_register());
        // the register of another folder is not this project's
        send(&mut app, DocsMessage::Known(Box::new((root.join("drawings"), Register::read(&root)))));
        assert!(app.docs_wants_register() && app.docs.register.documents.is_empty());
        send(&mut app, DocsMessage::Known(Box::new((root.clone(), Register::read(&root)))));
        assert!(!app.docs_wants_register());
        app.set_model(model());
        app.sel.set(Some(Pickable::Element(10)));
        app.selection_changed();
        assert!(shows(&app, "DOCUMENTS") && shows(&app, "A-101.pdf"));
        assert!(!app.docs.open, "Docs itself stays closed");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_second_click_on_a_file_opens_it_and_the_folders_stand_above_the_files() {
        let root = project("click", &["model/kade12.ifc", "model/old/first.ifc", "report.docx"]);
        let mut app = opened(&root);
        // the way up shows in a folder, not in the project folder itself
        assert!(!shows(&app, ".."));
        send(&mut app, DocsMessage::Folder("model".into()));
        assert!(shows(&app, "..") && shows(&app, "old"));
        // one click picks, a second one soon after opens the model in the suite
        send(&mut app, DocsMessage::Pick("model/kade12.ifc".into()));
        assert!(app.docs.shown && !matches!(app.status, Status::Loading { .. }));
        send(&mut app, DocsMessage::Pick("model/kade12.ifc".into()));
        assert!(matches!(app.status, Status::Loading { .. }), "{:?}", app.status);
        assert!(!app.docs.shown);
        // a click long after the first only picks
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Pick("report.docx".into()));
        app.docs.clicked = Some(("report.docx".into(), Instant::now() - Duration::from_secs(2)));
        send(&mut app, DocsMessage::Pick("report.docx".into()));
        assert!(app.docs.shown && app.docs.notice.is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_open_model_is_saved_in_the_folder_that_shows_or_where_it_came_from() {
        let root = project("save", &["model/kade12.ifcx", "model/site.rvt", "report.docx"]);
        let mut app = opened(&root);
        // no model: nothing to save
        assert_eq!(app.docs_save_target(), None);
        assert!(!shows(&app, "Save model in project folder"));
        // a model from elsewhere: a new IFCX file in the folder that shows, never over a file
        app.model = Some(model());
        assert!(shows(&app, "Save model in project folder"));
        assert_eq!(app.docs_save_target(), Some((root.join("kade12.ifcx"), false)));
        send(&mut app, DocsMessage::Folder("model".into()));
        assert_eq!(app.docs_save_target(), Some((root.join("model").join("kade12.ifcx"), false)));
        // a model opened from the project folder in a format the suite writes: where it is
        let mut own = (*model()).clone();
        own.path = root.join("model").join("kade12.ifcx");
        app.model = Some(Arc::new(own));
        send(&mut app, DocsMessage::Folder(String::new()));
        assert_eq!(app.docs_save_target(), Some((root.join("model").join("kade12.ifcx"), true)));
        // one in a format the suite only reads: a new IFCX file beside what shows
        let mut read_only = (*model()).clone();
        read_only.path = root.join("model").join("site.rvt");
        app.model = Some(Arc::new(read_only));
        assert_eq!(app.docs_save_target(), Some((root.join("site.ifcx"), false)));
        // saving starts, and once saved Docs goes to the file
        send(&mut app, DocsMessage::Save);
        assert!(matches!(app.status, Status::Saving { .. }), "{:?}", app.status);
        std::fs::write(root.join("site.ifcx"), b"{}").unwrap();
        let _ = app.update(Message::Saved(Ok((root.join("site.ifcx"), 0.1))));
        read(&mut app);
        assert_eq!((app.docs.pick.as_deref(), app.docs.at.as_str()), (Some("site.ifcx"), ""));
        assert!(app.docs.listing.file("site.ifcx").is_some());
        let _ = std::fs::remove_dir_all(root);
    }

    /// Against the `git` program itself; a computer without it has nothing to check.
    #[test]
    fn a_git_checkout_shows_the_versions_of_the_picked_file_and_gives_an_older_one() {
        let root = project("git", &["Kade 12/model/kade12.ifc"]);
        let git = |arguments: &[&str]| std::process::Command::new("git").arg("-C").arg(&root).args(arguments).output().is_ok_and(|o| o.status.success());
        if !git(&["init", "-q"]) {
            return;
        }
        let commit = |message: &str| {
            assert!(git(&["add", "-A"]));
            assert!(git(&["-c", "user.name=An", "-c", "user.email=an@firm.example", "-c", "commit.gpgsign=false", "commit", "-q", "-m", message]));
        };
        commit("The first model");
        std::fs::write(root.join("Kade 12/model/kade12.ifc"), b"second").unwrap();
        commit("Windows on the first floor");
        assert!(git(&["remote", "add", "origin", "git@github.com:firm/kade-12.git"]));

        // the project folder is a folder of the checkout, not the checkout itself
        let mut app = opened(&root.join("Kade 12"));
        assert_eq!(app.docs.sync.as_ref().map(|s| (s.service, s.site.as_deref())), Some((Service::GitHub, Some("https://github.com/firm/kade-12"))));
        assert!(shows(&app, "synced with GitHub"));
        send(&mut app, DocsMessage::Folder("model".into()));
        send(&mut app, DocsMessage::Pick("model/kade12.ifc".into()));
        app.docs_versions_now();
        let versions = app.docs.versions.clone().expect("asked of Git");
        let (commits, standing) = versions.result.expect("git answers");
        assert_eq!(commits.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["Windows on the first floor", "The first model"]);
        assert_eq!(standing, GitStanding::Same);
        for text in ["HISTORY IN GIT", "Windows on the first floor", "As the last version in Git"] {
            assert!(shows(&app, text), "{text}");
        }
        // the first version, as a file of its own outside the project folder
        let (checkout, inside) = app.docs_in_git().expect("in a checkout");
        assert_eq!(inside, "Kade 12/model/kade12.ifc");
        let older = version_file(&checkout, &inside, &commits[1].hash).expect("the older version");
        assert_eq!(std::fs::read(&older).unwrap(), b"Kade 12/model/kade12.ifc");
        assert!(older.file_name().unwrap().to_string_lossy().starts_with("kade12 @ ") && !older.starts_with(&root));
        // shared through its page on GitHub, at the branch the checkout is on
        assert!(app.docs.branch.is_some());
        assert!(shows(&app, "Open in GitHub") && shows(&app, "Copy link") && shows(&app, "Versions in GitHub"));
        // the first version goes back in the file's place, at the second press
        send(&mut app, DocsMessage::PutBack(Version::Git(commits[1].hash.clone())));
        assert!(shows(&app, "Put back for sure?"));
        assert_eq!(std::fs::read(root.join("Kade 12/model/kade12.ifc")).unwrap(), b"second");
        send(&mut app, DocsMessage::PutBack(Version::Git(commits[1].hash.clone())));
        assert_eq!(std::fs::read(root.join("Kade 12/model/kade12.ifc")).unwrap(), b"Kade 12/model/kade12.ifc");
        let Some(Notice::PutBack(aside)) = app.docs.notice.clone() else { panic!("{:?}", app.docs.notice) };
        assert_eq!(std::fs::read(&aside).unwrap(), b"second", "the file as it was is kept aside");
        let _ = std::fs::remove_file(aside);
        // another file picked: what Git said of the first no longer shows
        std::fs::write(root.join("Kade 12/model/new.ifc"), b"new").unwrap();
        read(&mut app);
        send(&mut app, DocsMessage::Pick("model/new.ifc".into()));
        assert!(app.docs.versions.is_none());
        app.docs_versions_now();
        assert!(shows(&app, "Not in Git yet"));
        let _ = std::fs::remove_file(older);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn opening_a_model_from_docs_starts_loading_it_and_leaves_the_page() {
        let root = project("open", &["model/kade12.ifc", "report.docx"]);
        let mut app = opened(&root);
        // only what the suite reads offers to open in it
        send(&mut app, DocsMessage::Pick("report.docx".into()));
        assert!(shows(&app, "Open in its program"));
        assert!(!shows(&app, "Open in the suite"));
        send(&mut app, DocsMessage::Folder("model".into()));
        send(&mut app, DocsMessage::Pick("model/kade12.ifc".into()));
        assert!(shows(&app, "Open in the suite"));
        send(&mut app, DocsMessage::OpenModel { add: false });
        assert!(matches!(app.status, Status::Loading { .. }), "{:?}", app.status);
        assert!(!app.docs.shown);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_command_line_opens_docs_on_a_folder_with_a_file_picked() {
        let root = project("cli", &["drawings/plans/A-101.pdf", "notes.txt"]);
        let mut app = App::default();
        app.docs_at(root.clone(), Some("drawings\\plans\\A-101.pdf"));
        assert!(app.docs.shown && !app.docs.reading);
        assert_eq!((app.docs.at.as_str(), app.docs.pick.as_deref()), ("drawings/plans", Some("drawings/plans/A-101.pdf")));
        // the folders above the file are open, so it is in sight in the tree
        assert!(shows(&app, "plans") && shows(&app, "A-101.pdf"));
        assert!(shows(&app, "No revision recorded yet"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_that_cannot_be_read_says_so_and_letting_go_asks_for_a_folder_again() {
        let mut app = App::default();
        send(&mut app, DocsMessage::Open);
        let gone = std::env::temp_dir().join("o3v-docs-no-such-folder");
        send(&mut app, DocsMessage::Chosen(Some(gone)));
        read(&mut app);
        assert!(matches!(&app.docs.notice, Some(Notice::Failed(error)) if error.contains("o3v-docs-no-such-folder")), "{:?}", app.docs.notice);
        send(&mut app, DocsMessage::Leave);
        assert!(app.docs.folder.is_none() && app.docs.notice.is_none());
        assert!(shows(&app, "Choose project folder…"));
    }

    #[test]
    fn the_path_above_the_list_goes_to_a_folder_and_backspace_goes_up() {
        let root = project("path", &["drawings/plans/A-101.pdf", "drawings/D-301.dwg", "notes.txt"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Folder("drawings/plans".into()));
        // the path names each folder on the way, and the folders above it open in the tree
        assert!(shows(&app, "plans") && shows(&app, "A-101.pdf"));
        assert!(app.docs.opened.contains("drawings") && app.docs.opened.contains("drawings/plans"));
        // Backspace goes to the folder above, as in a file manager
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.docs.at, "drawings");
        assert!(shows(&app, "D-301.dwg") && !shows(&app, "A-101.pdf"));
        // a name in the path goes to that folder: here the project folder itself
        send(&mut app, DocsMessage::Folder(String::new()));
        assert!(shows(&app, "notes.txt"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_search_finds_files_in_every_folder_by_name_and_title() {
        let root = project("search", &["drawings/plans/A-101.pdf", "drawings/A-201.pdf", "model/kade12.ifc"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Folder("model".into()));
        send(&mut app, DocsMessage::Pick("model/kade12.ifc".into()));
        send(&mut app, DocsMessage::Title("Structural model".into()));
        send(&mut app, DocsMessage::SaveTitle);
        // by name, through every folder; each found file says where it is
        send(&mut app, DocsMessage::Query("a-".into()));
        assert_eq!(app.docs_rows().iter().map(|(path, ..)| *path).collect::<Vec<_>>(), ["drawings/plans/A-101.pdf", "drawings/A-201.pdf"]);
        assert!(shows(&app, "drawings/plans") && shows(&app, "local folder, not shared · 2 found"));
        // by title
        send(&mut app, DocsMessage::Query("structural".into()));
        assert_eq!(app.docs_rows().iter().map(|(path, ..)| *path).collect::<Vec<_>>(), ["model/kade12.ifc"]);
        send(&mut app, DocsMessage::Query("nothing like it".into()));
        assert!(shows(&app, "Nothing found in the project folder"));
        // Backspace outside the search field ends the search
        let _ = app.update(Message::DeletePicked);
        assert!(app.docs.query.is_empty() && app.docs.at == "model");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_column_heading_sorts_the_files_and_again_turns_the_order_round() {
        let root = project("sort", &["b-middle.txt", "a-longest name of all.txt", "c.txt"]);
        let mut app = opened(&root);
        let order = |app: &App| app.docs_rows().iter().map(|(path, ..)| path.to_string()).collect::<Vec<_>>();
        assert_eq!(order(&app), ["a-longest name of all.txt", "b-middle.txt", "c.txt"]);
        // the files hold their own names: the size follows the name's length
        send(&mut app, DocsMessage::Sort(By::Size));
        assert_eq!(order(&app), ["c.txt", "b-middle.txt", "a-longest name of all.txt"]);
        assert!(shows(&app, "Size ▴"));
        send(&mut app, DocsMessage::Sort(By::Size));
        assert_eq!(order(&app), ["a-longest name of all.txt", "b-middle.txt", "c.txt"]);
        assert!(shows(&app, "Size ▾"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_arrow_keys_step_through_the_files_and_enter_opens_one() {
        let root = project("keys", &["a.ifc", "b.txt", "c.txt"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Step(1));
        assert_eq!(app.docs.pick.as_deref(), Some("a.ifc"));
        send(&mut app, DocsMessage::Step(1));
        send(&mut app, DocsMessage::Step(1));
        send(&mut app, DocsMessage::Step(1));
        assert_eq!(app.docs.pick.as_deref(), Some("c.txt"), "the last file stays picked");
        send(&mut app, DocsMessage::Step(-2));
        assert_eq!(app.docs.pick.as_deref(), Some("a.ifc"));
        // Enter opens the picked model in the suite
        let _ = app.update(Message::MeasureFinish);
        assert!(matches!(app.status, Status::Loading { .. }), "{:?}", app.status);
        assert!(!app.docs.shown);
        // the keys do nothing to Docs while it does not show
        send(&mut app, DocsMessage::Step(1));
        assert_eq!(app.docs.pick.as_deref(), Some("a.ifc"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_recorded_revision_keeps_a_copy_that_opens_and_goes_back_after_a_second_press() {
        let root = project("copies", &["drawings/A-101.pdf"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Folder("drawings".into()));
        send(&mut app, DocsMessage::Pick("drawings/A-101.pdf".into()));
        assert!(shows(&app, "Recording keeps a copy in the project folder, to open or put back later."));
        send(&mut app, DocsMessage::Code("P01".into()));
        send(&mut app, DocsMessage::Record);
        let document = app.docs.register.of("drawings/A-101.pdf").expect("its entry").clone();
        let revision = document.revisions[0].clone();
        assert_eq!(std::fs::read(root.join(&revision.copy)).unwrap(), b"drawings/A-101.pdf", "a copy of the file as it was");
        // the copy is kept out of the list
        read(&mut app);
        assert!(app.docs.listing.files.iter().all(|f| !f.path.starts_with("_openaec")));
        // the file changes; the revision is put back at the second press, the change kept aside
        std::fs::write(root.join("drawings/A-101.pdf"), b"a later drawing").unwrap();
        read(&mut app);
        assert!(shows(&app, "Put back"));
        let version = Version::Recorded { code: revision.code.clone(), date: revision.date.clone() };
        send(&mut app, DocsMessage::PutBack(version.clone()));
        assert!(shows(&app, "Put back for sure?"));
        assert_eq!(std::fs::read(root.join("drawings/A-101.pdf")).unwrap(), b"a later drawing");
        send(&mut app, DocsMessage::PutBack(version));
        assert_eq!(std::fs::read(root.join("drawings/A-101.pdf")).unwrap(), b"drawings/A-101.pdf");
        let Some(Notice::PutBack(aside)) = app.docs.notice.clone() else { panic!("{:?}", app.docs.notice) };
        assert_eq!(std::fs::read(&aside).unwrap(), b"a later drawing");
        assert!(shows(&app, "The earlier version is back."));
        let _ = std::fs::remove_file(aside);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_document_is_checked_out_and_the_list_says_by_whom() {
        let root = project("out", &["report.docx"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Pick("report.docx".into()));
        assert!(shows(&app, "Check out"));
        send(&mut app, DocsMessage::CheckOut);
        let out = app.docs.register.of("report.docx").and_then(|d| d.out.clone()).expect("checked out");
        assert_eq!(out.by, who());
        // read again, as the others would see it
        read(&mut app);
        assert!(shows(&app, &format!("checked out by {}", who())));
        assert!(shows(&app, "Check in"));
        send(&mut app, DocsMessage::CheckIn);
        assert!(app.docs.register.of("report.docx").is_some_and(|d| d.out.is_none()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_file_in_a_local_folder_is_shared_by_its_path_and_by_mail() {
        let root = project("share", &["report.docx"]);
        let mut app = opened(&root);
        send(&mut app, DocsMessage::Pick("report.docx".into()));
        assert!(shows(&app, "SHARE") && shows(&app, "Copy path") && shows(&app, "Mail"));
        assert!(shows(&app, "A folder on this computer: the path only works here."));
        assert!(!shows(&app, "Copy link"), "a local folder has no page on a website");
        send(&mut app, DocsMessage::Copy(root.join("report.docx").to_string_lossy().into_owned()));
        assert!(shows(&app, "On the clipboard"));
        let _ = std::fs::remove_dir_all(root);
    }
}
