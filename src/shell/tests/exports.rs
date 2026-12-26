//! What the window names for assistive technology, and the pictures of the products it exports.

use super::*;

pub(super) fn accessibility(studio: &Studio) -> Collect {
    accessibility_at(studio, 1600.0)
}

pub(super) fn accessibility_at(studio: &Studio, width: f32) -> Collect {
    let mut element = studio.view();
    let mut tree = Tree::new(&element);
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(fonts::BODY, iced::Pixels(12.0)));
    let limits = layout::Limits::new(iced::Size::ZERO, iced::Size::new(width, 900.0));
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let mut collect = Collect::default();
    element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut collect);
    collect
}

/// Renders the shell's screens to `target/shell-renders` for review:
/// `cargo test --release --lib shell -- --ignored`.
#[test]
#[ignore = "writes PNG files"]
fn export_renders() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::Dutch;
    studio.prefs.recent = vec![PathBuf::from("C:/Projecten/Kade 12/kade12.ifc"), PathBuf::from("C:/Projecten/Snowdon/snowdon_arch_2025.rvt")];
    let shots: [(&str, ThemeId, bool, Option<Dialog>, SettingsPage); 6] = [
        ("leeg-light", ThemeId::Light, false, None, SettingsPage::General),
        ("leeg-dark", ThemeId::Dark, false, None, SettingsPage::General),
        ("leeg-blueprint", ThemeId::Blueprint, false, None, SettingsPage::General),
        ("bestand", ThemeId::Light, true, None, SettingsPage::General),
        ("instellingen", ThemeId::Light, false, Some(Dialog::Settings), SettingsPage::General),
        ("sneltoetsen", ThemeId::Light, false, Some(Dialog::Settings), SettingsPage::Shortcuts),
    ];
    for (name, theme, backstage, dialog, page) in shots {
        studio.prefs.theme = theme.key().into();
        studio.backstage = backstage;
        studio.dialog = dialog;
        studio.settings_page = page;
        studio.snapshot(iced::Size::new(1280.0, 800.0), &dir.join(format!("{name}.png"))).expect("snapshot");
    }
}

#[test]
#[ignore = "writes PNG files"]
fn export_modeller_renders() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    for l in Language::ALL {
        let mut app = App::default();
        app.add_demo_building();
        // the wall with the door and the window, selected
        app.select_modelled(bim_core::ElementId(2));
        let mut studio = Studio::new(app);
        studio.prefs.language = l;
        studio.set_product(Product::Modeller);
        let _ = studio.update(Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Wall, "Wall")))));
        studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join(format!("modeller-{}.png", l.code()))).expect("snapshot");
    }
    // edit mode (Tab) on the slab, its far corner picked
    let mut app = App::default();
    app.add_demo_building();
    app.select_modelled(bim_core::ElementId(1));
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    let _ = studio.update(Msg::App(Message::EditMode));
    let _ = studio.update(Msg::App(Message::Edit(crate::app::edit_press(2))));
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-edit-nl.png")).expect("snapshot");
    // the selected wall's grips, without edit mode
    let mut app = App::default();
    app.add_demo_building();
    app.select_modelled(bim_core::ElementId(2));
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-grips-nl.png")).expect("snapshot");
    // a wall being placed: from the building's corner to the cursor
    let _ = studio.update(Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Wall, "Wand")))));
    studio.app.modeller.points = vec![glam::DVec3::new(10.0, 0.0, 0.0)];
    studio.app.modeller.cursor = Some(glam::DVec3::new(10.0, -4.0, 0.0));
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-placing-nl.png")).expect("snapshot");
    // a window aimed at the front wall's face
    let _ = studio.update(Msg::App(Message::ModelTool(Some((crate::app::modeller::ModelTool::Window, "Raam")))));
    let (w, h) = studio.viewport_in(1440.0, 900.0);
    studio.app.viewport_size = (w, h);
    let (x, y) = studio.app.on_screen(glam::DVec3::new(7.0, -0.1, 1.5), w, h).expect("on screen");
    let _ = studio.update(Msg::App(Message::Navigate(crate::viewport::Navigate::Hover { x, y, width: w, height: h })));
    assert!(studio.app.modeller.aim.is_some(), "the cursor is over the wall");
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-window-nl.png")).expect("snapshot");
    // the Project tab, and the Draw tab in a floor plan
    let _ = studio.update(Msg::App(Message::ModelTool(None)));
    studio.ribbon_tab = 2;
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-project-nl.png")).expect("snapshot");
    let level: std::sync::Arc<str> = studio.app.document.levels()[0].path.as_str().into();
    let _ = studio.update(Msg::App(Message::NewPlan(level)));
    studio.ribbon_tab = 1;
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-annotate-nl.png")).expect("snapshot");
    // a wall of an opened Revit file: its grips in the Modeller, then taken over by a drag of
    // its end, the project now an IFCX document
    let mut app = App::default();
    app.set_model(crate::app::revit_house());
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    studio.app.modeller.in_modeller = true;
    studio.app.click(Some(crate::selection::Pickable::Element(7)), false);
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-revit-wall-nl.png")).expect("snapshot");
    let _ = studio.update(Msg::App(Message::Edit(crate::app::edit_press(1))));
    if let Some(g) = studio.app.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
        g.delta = glam::DVec3::new(2.0, 0.0, 0.0);
    }
    let _ = studio.update(Msg::App(Message::Edit(crate::app::edit_release())));
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-revit-taken-nl.png")).expect("snapshot");
    // the end plate joining the pergola's beam to its column, selected, seen close up
    let mut app = App::default();
    app.add_demo_building();
    let plate = app.modeller.model.iter().find(|e| e.class() == "IfcElementAssembly").map(|e| e.id).expect("the demo's end plate");
    app.select_modelled(plate);
    app.camera.target = glam::Vec3::new(13.3, 0.0, 2.6);
    app.camera.distance = 3.5;
    app.camera.yaw = -0.9;
    app.camera.pitch = 0.35;
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Modeller);
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("modeller-end-plate-nl.png")).expect("snapshot");
}

/// The Library tab with a build-up and a steel profile picked, in every language:
/// `cargo test --lib export_library_renders -- --ignored`.
#[test]
#[ignore = "writes PNG files"]
fn export_library_renders() {
    use crate::app::library::explorer_tab::{Group, LibraryMessage, Pick};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    let shots: [(&str, Group, Pick); 4] = [
        ("wall", Group::BuildUps(bim_library::Role::Wall), Pick::BuildUp("wall.timber-frame-outer".into())),
        ("steel", Group::Series(bim_library::Series::Hea), Pick::Steel("HEA 200".into())),
        ("masonry", Group::SystemGroup(bim_library::SystemGroup::Masonry), Pick::System("system.masonry-waal-stretcher".into())),
        ("timber-frame", Group::SystemGroup(bim_library::SystemGroup::TimberFrame), Pick::System("system.timber-frame-140".into())),
    ];
    for l in Language::ALL {
        for (name, group, pick) in shots.clone() {
            let mut app = App::default();
            app.explorer_tab = crate::app::ExplorerTab::Library;
            match group {
                Group::Series(_) => {
                    let _ = app.update(Message::Library(LibraryMessage::Toggle(Group::Steel)));
                }
                Group::SystemGroup(_) => {
                    let _ = app.update(Message::Library(LibraryMessage::Toggle(Group::Systems)));
                }
                _ => {}
            }
            let _ = app.update(Message::Library(LibraryMessage::Toggle(group)));
            let _ = app.update(Message::Library(LibraryMessage::Pick(pick)));
            let mut studio = Studio::new(app);
            studio.prefs.language = l;
            studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join(format!("library-{name}-{}.png", l.code()))).expect("snapshot");
        }
    }
}

/// The three products, empty and with the demo building: target/shell-renders/product-*.png.
#[test]
#[ignore = "writes PNG files"]
fn export_product_renders() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    for product in Product::ALL {
        for model in [false, true] {
            let mut app = App::default();
            if model {
                app.add_demo_building();
            }
            let mut studio = Studio::new(app);
            studio.prefs.language = Language::Dutch;
            studio.set_product(product);
            let name = format!("product-{}{}.png", product.key(), if model { "" } else { "-leeg" });
            studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join(name)).expect("snapshot");
        }
    }
}

/// A floor plan of the demo building in its tab, with the fields of its kind of drawing open
/// in the View section of the right pane: target/shell-renders/view-kind.png.
#[test]
#[ignore = "writes PNG files"]
fn export_view_kind_render() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.prefs.language = Language::Dutch;
    studio.set_product(Product::Viewer);
    let level = std::sync::Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
    for message in [Message::NewPlan(level), Message::ViewKindEdit(true)] {
        let _ = studio.update(Msg::App(message));
    }
    studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join("view-kind.png")).expect("snapshot");
}

/// The Library product with each of its sources: target/shell-renders/library-product-*.png.
#[test]
#[ignore = "writes PNG files"]
fn export_library_product_renders() {
    use crate::app::libraries::{Country, Source};
    use crate::app::LibrariesMessage;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/shell-renders");
    std::fs::create_dir_all(&dir).expect("folder");
    let shots = [
        ("general", LibrariesMessage::Source(Source::General)),
        ("country-nl", LibrariesMessage::Country(Country::Netherlands)),
        ("country-de", LibrariesMessage::Country(Country::Germany)),
        ("company", LibrariesMessage::Source(Source::Company)),
        ("project", LibrariesMessage::Source(Source::Project)),
        ("search", LibrariesMessage::Search("beton 2".into())),
        ("buildup", LibrariesMessage::Source(Source::Project)),
        ("profile", LibrariesMessage::Source(Source::Project)),
        ("material", LibrariesMessage::Source(Source::Project)),
        ("system", LibrariesMessage::Source(Source::Project)),
        ("system-layer", LibrariesMessage::Source(Source::Project)),
        ("follow", LibrariesMessage::Source(Source::Project)),
        ("search-steel", LibrariesMessage::Search("hea 2".into())),
        ("hatches-nen47", LibrariesMessage::Country(Country::Netherlands)),
        ("hatches-openaec", LibrariesMessage::Source(Source::Project)),
        ("ifcx", LibrariesMessage::Source(Source::Project)),
        ("ifcx-hatch", LibrariesMessage::Source(Source::General)),
        ("search-hatch", LibrariesMessage::Search("isolatie".into())),
        ("3d-system", LibrariesMessage::Source(Source::Project)),
        ("3d-system-apart", LibrariesMessage::Source(Source::Project)),
        ("3d-wall", LibrariesMessage::Source(Source::Project)),
        ("3d-steel", LibrariesMessage::Source(Source::General)),
    ];
    for (name, show) in shots {
        let mut studio = Studio::new(App::default());
        studio.prefs.language = Language::Dutch;
        studio.set_product(Product::Library);
        let _ = studio.update(Msg::App(Message::Libraries(show)));
        // the Netherlands with a kind of drawing picked, so the right pane shows its fields
        // the project with its first wall picked, so the right pane is its editor
        if name == "buildup" {
            let id = studio.app.library.buildups[0].id.clone();
            let _ = studio.update(Msg::App(Message::BuildUp(crate::app::buildups::BuildUpMessage::Pick(id))));
        }
        // the project with a column of the steel table picked, in its profile editor, and
        // the series it is of shown under the types
        if name == "profile" {
            use crate::app::profiles::ProfileMessage;
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Category(crate::app::libraries::Category::Steel))));
            for message in [ProfileMessage::Add, ProfileMessage::Steel("HEB 300".into()), ProfileMessage::Series(Some("HEB"))] {
                let _ = studio.update(Msg::App(Message::Profile(message)));
            }
        }
        // the project with a material picked, in its editor
        if name == "material" {
            let _ = studio.update(Msg::App(Message::Material(crate::app::materials::MaterialMessage::Pick("brick".into()))));
        }
        // the project with a timber frame picked, in its editor: the face open, or a layer
        if name.starts_with("system") {
            use crate::app::systems::{Part, SystemMessage};
            let _ = studio.update(Msg::App(Message::SystemType(SystemMessage::Pick("system.timber-frame-140".into()))));
            if name == "system-layer" {
                let _ = studio.update(Msg::App(Message::SystemType(SystemMessage::Part(Part::Layer(3)))));
            }
        }
        // the project with a model: a wall of the demo building given the first build-up,
        // and the build-up then made thicker without its wall (as in a file whose elements
        // are older than their type), so the pane says the wall is not as its type is now
        if name == "follow" {
            use crate::app::buildups::BuildUpMessage;
            studio.app.add_demo_building();
            let wall = studio.app.modeller.model.iter().find(|e| e.class() == "IfcWall").map(|e| e.id).expect("a wall of the demo");
            let id = studio.app.library.buildups[0].id.clone();
            studio.app.select_modelled(wall);
            let _ = studio.update(Msg::App(Message::Library(crate::app::library::explorer_tab::LibraryMessage::Assign(id.clone()))));
            crate::app::buildups::change(&mut studio.app.library, &id, |b| b.layers[0].thickness = 0.12).expect("a thicker layer");
            let _ = studio.update(Msg::App(Message::BuildUp(BuildUpMessage::Pick(id))));
        }
        // the hatches: the signs of NEN 47 with one looked at, the suite's own with a species
        // of wood looked at
        if name.starts_with("hatches") {
            use crate::app::libraries::{Category, Item};
            let (set, key) = if name == "hatches-nen47" { (bim_library::HatchSet::Nen47, "nen47-25") } else { (bim_library::HatchSet::OpenAec, "openaec-12-larch") };
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Category(Category::HatchSet(set)))));
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Look(Item::Hatch(key.into())))));
        }
        // the IFCX tab: the project's materials with one picked, and the general library's
        // hatches with one looked at
        if name == "ifcx" {
            let _ = studio.update(Msg::App(Message::Material(crate::app::materials::MaterialMessage::Pick("brick".into()))));
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Page(crate::app::libraries::Page::Code))));
        }
        if name == "ifcx-hatch" {
            use crate::app::libraries::{Category, Item};
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Category(Category::HatchSet(bim_library::HatchSet::OpenAec)))));
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Look(Item::Hatch("openaec-17-pir".into())))));
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Page(crate::app::libraries::Page::Code))));
        }
        // the 3D tab: a timber frame of the project as it lies and pulled apart, a wall of the
        // project pulled apart, and a profile of the steel table
        if name.starts_with("3d") {
            use crate::app::libraries::{Item, Page};
            match name {
                "3d-wall" => {
                    let id = studio.app.library.buildups.iter().find(|b| b.layers.len() >= 4).map(|b| b.id.clone()).expect("a layered wall");
                    let _ = studio.update(Msg::App(Message::BuildUp(crate::app::buildups::BuildUpMessage::Pick(id))));
                }
                "3d-steel" => {
                    let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Look(Item::Steel("HEB 300".into())))));
                }
                _ => {
                    let _ = studio.update(Msg::App(Message::SystemType(crate::app::systems::SystemMessage::Pick("system.timber-frame-140".into()))));
                }
            }
            let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Page(Page::Solid))));
            if name != "3d-system" {
                let _ = studio.update(Msg::App(Message::Libraries(LibrariesMessage::Apart(true))));
            }
        }
        if name == "country-nl" {
            let _ = studio.update(Msg::App(Message::Standard(crate::app::standards::StandardMessage::Pick(crate::app::standards::Setting::Kind("floor-plan".into())))));
        }
        studio.snapshot(iced::Size::new(1440.0, 900.0), &dir.join(format!("library-product-{name}.png"))).expect("snapshot");
    }
}
