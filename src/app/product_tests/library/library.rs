#![allow(dead_code)]
use suite_library::*;
use suite_library::buildups::BuildUpMessage;
use suite_library::standards::{Setting};
use suite_library::systems::SystemMessage;
use crate::app::{App, Message};
use bim_library::hatch::{self};
use bim_library::{HatchSet, Library, LinearRole, Role, SystemGroup};
use openaec_ui::Language;


fn categories(tree: &[(Heading, Vec<(Category, usize)>)], heading: Heading) -> Vec<Category> {
    tree.iter().find(|(h, _)| *h == heading).map_or(Vec::new(), |(_, list)| list.iter().map(|(category, _)| *category).collect())
}

#[test]
fn each_source_lists_what_it_holds_by_the_kind_of_thing() {
    let mut app = App::default();
    // the general library: materials, the planar elements together, the linear ones with the
    // steel table, the systems, and the hatches: the suite's own, and those of its standard
    let general = app.library_tree();
    assert_eq!(general.iter().map(|(heading, _)| *heading).collect::<Vec<_>>(), [Heading::Materials, Heading::Planar, Heading::Linear, Heading::Systems, Heading::Objects, Heading::Connections, Heading::Services, Heading::Lod, Heading::Codes, Heading::Sets, Heading::Hatches]);
    assert_eq!(general.iter().find(|(heading, _)| *heading == Heading::Codes).map(|(_, list)| list.clone()), Some(vec![(Category::Codes, Library::starter().codes.len())]));
    assert_eq!(categories(&general, Heading::Planar), Role::ALL.map(Category::Planar));
    assert_eq!(general[0].1, [(Category::Materials, Library::starter().materials.len())]);
    assert!(categories(&general, Heading::Linear).starts_with(&[Category::Linear(LinearRole::Column), Category::Linear(LinearRole::Beam)]));
    assert_eq!(categories(&general, Heading::Linear).last(), Some(&Category::Steel));
    assert_eq!(categories(&general, Heading::Systems).len(), SystemGroup::ALL.len());
    assert_eq!(categories(&general, Heading::Hatches), [Category::HatchSet(HatchSet::OpenAec), Category::Hatches]);
    // the first category shows until another is picked
    assert_eq!(app.category(), Category::Materials);
    // a country: its hatches; the Netherlands its drawing standard first, and the types of
    // its template that it has
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
    assert_eq!((app.libraries.source, app.libraries.country), (Source::Country, Country::Germany));
    let germany = app.library_tree();
    assert_eq!((categories(&germany, Heading::Hatches), categories(&germany, Heading::Linear)), (vec![Category::Hatches], vec![Category::Steel]));
    assert_eq!((app.category(), app.shown_hatches(bim_library::Lang::En).1), (Category::Hatches, "DIN 1356"));
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
    let netherlands = app.library_tree();
    assert_eq!(categories(&netherlands, Heading::Standard), [Category::Kinds, Category::Scales, Category::LinePatterns, Category::Pens, Category::LineStyles, Category::TextStyles]);
    assert_eq!(categories(&netherlands, Heading::Hatches), [Category::HatchSet(HatchSet::Nen47), Category::HatchSet(HatchSet::OpenAec), Category::Hatches]);
    assert!(netherlands.iter().all(|(_, list)| list.iter().all(|(category, count)| *count > 0 || category.of_standard())), "only what the template has: {netherlands:?}");
    assert!(categories(&netherlands, Heading::Planar).contains(&Category::Planar(Role::Wall)) && categories(&netherlands, Heading::Systems).is_empty());
    assert_eq!((app.category(), app.shown_hatches(bim_library::Lang::En).1), (Category::Kinds, "NEN 47"));
    // a company: its house style; the project: its own library and its standard
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Company));
    assert_eq!(app.library_tree(), [(Heading::House, vec![(Category::Colours, 6), (Category::Fonts, 2), (Category::Sheets, 5)])]);
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    app.library.materials.truncate(2);
    let project = app.library_tree();
    assert_eq!(project[0].1, [(Category::Materials, 2)]);
    assert_eq!(categories(&project, Heading::Standard).first(), Some(&Category::Kinds));
    assert_eq!(categories(&project, Heading::Hatches), [Category::HatchSet(HatchSet::Nen47), Category::HatchSet(HatchSet::OpenAec), Category::Hatches]);
}

#[test]
fn the_projects_hatches_are_those_of_the_standard_it_chose() {
    use bim_library::HatchKind;
    let mut app = App::default();
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let shown = |app: &App| (app.shown_hatches(bim_library::Lang::En).1.to_string(), app.chosen_hatch(HatchKind::Brick).map(|h| h.set));
    // the signs on a colour a project starts with, then the black ones
    assert_eq!(shown(&app), ("NEN 47 in colour".to_string(), Some(HatchSet::OpenAec)));
    assert!(app.library.choose_hatch_standard("nen47"));
    assert_eq!(shown(&app), ("NEN 47".to_string(), Some(HatchSet::Nen47)));
    // another source keeps the standard it has
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
    assert_eq!(shown(&app), ("DIN 1356".to_string(), None));
}

#[test]
fn a_category_shows_its_tiles_and_a_click_edits_or_looks() {
    let mut app = App::default();
    let l = Language::English;
    let click = |app: &mut App, pane: bool, label: &str| {
        let messages: Vec<Message> = {
            let palette = app.theme.palette();
            let part = if pane { app.libraries_pane(palette, l) } else { app.libraries_page(palette, l) };
            let mut ui = crate::app::test_ui_of(iced::Size::new(if pane { 260.0 } else { 1200.0 }, 2600.0), part);
            ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
    };
    // the project: the tree's walls, their tiles, and a click on one opens its editor
    click(&mut app, true, "Project");
    click(&mut app, true, "Walls");
    assert_eq!((app.libraries.source, app.category(), app.buildup_view.shown()), (Source::Project, Category::Planar(Role::Wall), Role::Wall));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 1400.0), app.libraries_page(app.theme.palette(), l));
        assert!(page.find("Walls").is_ok() && page.find("+ Build-up").is_ok() && page.find("Concrete 200").is_ok() && page.find("200 mm · layers: 1").is_ok());
    }
    click(&mut app, false, "Concrete 200");
    let wall = app.buildup_view.picked.clone().expect("the wall is picked to edit");
    assert_eq!(app.library.name(&wall, bim_library::Lang::En).as_deref(), Some("Concrete 200"));
    // another category lets go of it; the last tile makes one more of that category
    click(&mut app, true, "Floors");
    assert_eq!((app.buildup_view.picked.clone(), app.category()), (None, Category::Planar(Role::Floor)));
    let floors = app.library.buildups_of(Role::Floor).count();
    click(&mut app, false, "+ Build-up");
    assert_eq!(app.library.buildups_of(Role::Floor).count(), floors + 1);
    // the general library: a click looks at a tile, and the pane makes a copy to edit
    click(&mut app, true, "General");
    click(&mut app, true, "Timber frames");
    click(&mut app, false, "Timber frame 38×140 c/c 600");
    assert_eq!(app.libraries.looked, Some(Item::System(Shelf::General, "system.timber-frame-140".into())));
    {
        let mut side = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.library_side(app.theme.palette(), l));
        assert!(side.find("Edit a copy in the project").is_ok() && side.find("IfcWallType STANDARD").is_ok());
        side.click("Edit a copy in the project").unwrap();
        let messages: Vec<Message> = side.into_messages().collect();
        for message in messages {
            let _ = app.update(message);
        }
    }
    assert_eq!((app.libraries.source, app.category(), app.system_view.picked.as_deref()), (Source::Project, Category::Systems(SystemGroup::TimberFrame), Some("own.timber-frame.1")));
    // the drawing standard: a tile is picked to set, and the last one makes a kind
    click(&mut app, true, "Kinds of drawing");
    click(&mut app, false, "pile plan");
    assert_eq!((app.standard_view.picked.clone(), app.system_view.picked.clone()), (Some(Setting::Kind("pile-plan".into())), None));
    let kinds = app.standard.kinds.len();
    click(&mut app, false, "+ Kind of drawing");
    assert_eq!(app.standard.kinds.len(), kinds + 1);
    click(&mut app, true, "Line weights");
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 900.0), app.libraries_page(app.theme.palette(), l));
        assert!(page.find("0.35 mm").is_ok() && page.find("+ Line weight").is_ok());
    }
}

#[test]
fn a_material_tile_names_its_kind_of_material_not_its_key() {
    let general = Library::starter();
    let cladding = general.material("timber-cladding").expect("the cladding");
    let kind = general.material("timber").expect("the timber");
    assert_eq!(cladding.hatch, bim_library::HatchKind::Timber);
    for (language, lang) in [(Language::Dutch, bim_library::Lang::Nl), (Language::English, bim_library::Lang::En)] {
        let app = App::default();
        let mut page = crate::app::test_ui_of(iced::Size::new(1400.0, 12000.0), app.libraries_page(app.theme.palette(), language));
        assert!(page.find(cladding.name(lang)).is_ok(), "the tile of the cladding");
        assert!(page.find("timber-cladding").is_err(), "the key of a material is no text for the tile");
        assert!(page.find(kind.name(lang)).is_ok(), "the kind of material, in the language of the window");
    }
}

#[test]
fn the_ifcx_tab_shows_the_node_of_every_thing_of_the_category() {
    let mut app = App::default();
    let l = Language::English;
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    // every material of the project, as its file keeps it
    let materials = app.category_code(l, Category::Materials);
    assert_eq!(materials.len(), app.library.materials.len());
    let (name, _, on, node) = materials.iter().find(|(name, ..)| name == "brickwork").expect("the brick");
    assert_eq!((name.as_str(), *on), ("brickwork", false));
    assert_eq!((node["path"].as_str(), node["attributes"]["openaec::material"]["key"].as_str()), (Some(bim_library::ifcx::material_path("brick").as_str()), Some("brick")));
    // the tab is picked on the page and stays while the category changes; a click on a
    // node's name picks the thing, as its tile does
    let _ = app.libraries_update(LibrariesMessage::Page(Page::Code));
    let _ = app.libraries_update(LibrariesMessage::Category(Category::Systems(SystemGroup::TimberFrame)));
    assert_eq!(app.libraries.page, Page::Code);
    let messages: Vec<Message> = {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 6000.0), app.libraries_page(app.theme.palette(), l));
        assert!(page.find("IFCX").is_ok() && page.find("Tiles").is_ok() && page.find("Copy").is_ok() && page.find("+ System").is_err());
        page.click("Timber frame 38×140 c/c 600").expect("the frame's node");
        page.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!((app.system_view.picked.as_deref(), app.libraries.page), (Some("system.timber-frame-140"), Page::Code));
    let frames = app.category_code(l, Category::Systems(SystemGroup::TimberFrame));
    assert_eq!(frames.iter().filter(|(_, _, on, _)| *on).count(), 1);
    assert!(frames[0].3["attributes"].get("openaec::systemtype").is_some(), "{}", frames[0].3);
    // the drawing standard: a node per kind of drawing, and the scales in the standard's own
    let kinds = app.category_code(l, Category::Kinds);
    assert_eq!(kinds.len(), app.standard.kinds.len());
    assert_eq!(kinds[1].3["attributes"]["openaec::drawing::kind"]["key"], "floor-plan");
    let scales = app.category_code(l, Category::Scales);
    assert_eq!((scales.len(), scales[0].3["attributes"]["openaec::drawing::standard"]["scales"][0].as_u64()), (1, Some(1)));
    // what is no node of a file says so
    assert!(app.category_code(l, Category::Steel).is_empty() && app.category_code(l, Category::Hatches).is_empty());
    // another library's node looks at its thing
    let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
    let general = app.category_code(l, Category::Planar(Role::Wall));
    assert!(matches!(general[0].1, Some(Message::Libraries(LibrariesMessage::Look(Item::BuildUp(Shelf::General, _))))));
}

#[test]
fn an_item_shows_its_costs_and_its_other_aspects_with_their_source() {
    use bim_library::aspect::{Aspect, Kind, Origin};
    use bim_library::cost::{Cost, Index, Unit};
    let mut app = App::default();
    let l = Language::English;
    let palette = app.theme.palette();
    let wall = app.library.buildups[0].id.clone();
    let path = bim_library::ifcx::buildup_path(&wall);
    let origin = Origin { source: "an offer".into(), date: "2026-03-12".into(), region: Some("NL".into()) };
    let cost = Cost { unit: Unit::SquareMetre, currency: "EUR".into(), material: 48.0, labour: 31.5, index: Some(Index { name: "BDB".into(), value: 120.0 }), ..Cost::default() };
    app.library.set_cost(&path, &cost, origin.clone()).unwrap();
    app.library.set_aspect(Aspect { item: path, kind: Kind::Maker, origin, properties: [("gtin".to_string(), serde_json::json!("8712345678906"))].into() }).unwrap();
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.look_pane(palette, l, &Item::BuildUp(Shelf::Project, wall)));
    assert!(pane.find("Costs").is_ok() && pane.find("79.50 EUR/m²").is_ok() && pane.find("material 48.00 · labour 31.50").is_ok() && pane.find("BDB 120").is_ok());
    assert!(pane.find("Not verified: a reference price.").is_ok() && pane.find("Maker").is_ok() && pane.find("gtin: 8712345678906").is_ok());
    // an item without aspects shows none
    let key = app.library.materials[0].key.clone();
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.look_pane(palette, l, &Item::Material(Shelf::Project, key)));
    assert!(pane.find("Costs").is_err());
}

#[test]
fn a_build_up_and_a_material_show_their_levels_of_detail() {
    let app = App::default();
    let l = Language::English;
    let palette = app.theme.palette();
    // a layered build-up of the general library: the three levels side by side
    let layered = general().buildups.iter().find(|b| b.layers.len() >= 3).expect("a layered build-up");
    let id = layered.id.clone();
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.look_pane(palette, l, &Item::BuildUp(Shelf::General, id)));
        assert!(pane.find("Levels of detail").is_ok() && pane.find("LOD 200").is_ok() && pane.find("LOD 350").is_ok() && pane.find("LOD 500").is_ok());
        // at 200 only the names of its materials are filled in
        let materials = layered.layers.iter().map(|layer| layer.material.as_str()).collect::<std::collections::BTreeSet<_>>().len();
        assert!(pane.find(format!("{materials} data")).is_ok());
    }
    // a graded material: what is known of it, and from which level
    let (shelf, graded) = [Shelf::General, Shelf::Netherlands].into_iter().find_map(|shelf| app.shelf(shelf).materials.iter().find(|m| m.class().is_some()).map(|m| (shelf, m))).expect("a material with a strength class");
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.look_pane(palette, l, &Item::Material(shelf, graded.key.clone())));
    assert!(pane.find("Data per level of detail").is_ok() && pane.find("Strength class").is_ok() && pane.find("Source").is_ok() && pane.find("Grade").is_ok());
}

#[test]
fn a_linear_type_and_a_system_type_show_their_levels_of_detail() {
    let app = App::default();
    let l = Language::English;
    let palette = app.theme.palette();
    // a linear type: the three levels side by side, and its data with the level of each
    let beam = general().linear_types.first().expect("a linear type");
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.look_pane(palette, l, &Item::Linear(Shelf::General, beam.id.clone())));
        assert!(pane.find("Levels of detail").is_ok() && pane.find("LOD 200").is_ok() && pane.find("LOD 350").is_ok() && pane.find("LOD 500").is_ok());
        assert!(pane.find("3 data").is_ok() && pane.find("Data per level of detail").is_ok());
        for known in ["Kind", "Size", "Material", "Profile", "Key"] {
            assert!(pane.find(known).is_ok(), "{known}");
        }
        assert!(pane.find(beam.id.as_str()).is_ok());
    }
    // a system type with layers: the same, as a cut across its face
    let layered = general().system_types.iter().find(|t| t.layers.len() >= 3).expect("a system with layers");
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.look_pane(palette, l, &Item::System(Shelf::General, layered.id.clone())));
        assert!(pane.find("Levels of detail").is_ok() && pane.find("LOD 200").is_ok() && pane.find("LOD 500").is_ok() && pane.find("3 data").is_ok() && pane.find("7 data").is_ok());
        for known in ["Group", "Depth", "Panels", "Layers", "Key"] {
            assert!(pane.find(known).is_ok(), "{known}");
        }
    }
    // in Dutch the data are named in Dutch
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.look_pane(palette, Language::Dutch, &Item::Linear(Shelf::General, beam.id.clone())));
    assert!(pane.find("Detailniveaus").is_ok() && pane.find("3 gegevens").is_ok() && pane.find("Maat").is_ok() && pane.find("Sleutel").is_ok());
}

#[test]
fn a_build_up_shows_its_price_and_its_resistance_from_its_materials() {
    use bim_library::aspect::Origin;
    use bim_library::cost::{Cost, Unit};
    use bim_library::physics::Physics;
    let mut app = App::default();
    let l = Language::English;
    let palette = app.theme.palette();
    let wall = app.library.buildups[0].clone();
    let origin = Origin { source: "an offer".into(), date: "2026-03-12".into(), region: None };
    let item = Item::BuildUp(Shelf::Project, wall.id.clone());
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.look_pane(palette, l, &item));
        assert!(pane.find("the layers alone").is_err());
    }
    for layer in &wall.layers {
        let path = bim_library::ifcx::material_path(&layer.material);
        app.library.set_cost(&path, &Cost { unit: Unit::CubicMetre, currency: "EUR".into(), material: 200.0, labour: 100.0, ..Cost::default() }, origin.clone()).unwrap();
        app.library.set_physics(&layer.material, &Physics { conductivity: Some(1.0), ..Physics::default() }, origin.clone()).unwrap();
    }
    let price = wall.thickness() * 300.0;
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.look_pane(palette, l, &item));
    assert!(pane.find(format!("{price:.2} EUR/m² (from its materials, a reference price)")).is_ok());
    assert!(pane.find(format!("R {:.2} m²K/W (the layers alone)", wall.thickness())).is_ok());
}

#[test]
fn the_2d_components_of_ocondat_show_by_series_in_the_dutch_library() {
    let mut app = App::default();
    let l = Language::English;
    let palette = app.theme.palette();
    let of = |app: &App| app.library_tree().into_iter().find(|(heading, _)| *heading == Heading::Components).map(|(_, categories)| categories);
    assert_eq!(of(&app), None, "not among the project's own");
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Country));
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
    let series = of(&app).expect("the Dutch library has the components");
    assert_eq!((series.len(), series.iter().map(|(_, count)| count).sum::<usize>()), (25, 1307));
    assert_eq!(series[0].0.label(l), "Basic Materials");
    // a search finds one from anywhere, and looking at it shows its series
    let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
    assert_eq!(of(&app), None);
    let anchor = Item::Component("gen-betonanker-m10".into());
    assert!(app.library_search("betonanker-m10", l).iter().any(|f| f.item == anchor && f.place == "Project Ocondat"));
    let _ = app.libraries_update(LibrariesMessage::Look(anchor.clone()));
    assert_eq!((app.libraries.source, app.libraries.country, app.category().label(l), app.libraries.looked.clone()), (Source::Country, Country::Netherlands, "Basic Materials", Some(anchor.clone())));
    // its tiles, and its node with its layer, its source and its licence
    assert_eq!(app.category_tiles(palette, l, app.category()).len(), 162);
    let code = app.category_code(l, app.category());
    let (_, press, looked, node) = code.iter().find(|(name, ..)| name == "Betonanker-m10").expect("the anchor's node");
    assert!(*looked && matches!(press, Some(Message::Libraries(LibrariesMessage::Look(Item::Component(id)))) if id == "gen-betonanker-m10"));
    let own = &node["attributes"]["openaec::component"];
    assert_eq!((own["layer"].as_str(), own["licence"].as_str(), own["maker"].as_str()), (Some("S-DETL-00"), Some("LGPL-3.0"), Some("generic")));
    // the pane says how it is categorised and where it is from
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.look_pane(palette, l, &anchor));
    assert!(pane.find("S-DETL-00").is_ok() && pane.find("LGPL-3.0").is_ok() && pane.find("IfcMechanicalFastener · USERDEFINED").is_ok() && pane.find("145 × 10 mm").is_ok());
}

#[test]
fn the_hatches_of_nen_47_and_the_suites_own_show_as_tiles_and_as_code() {
    let mut app = App::default();
    let l = Language::English;
    let palette = app.theme.palette();
    // the Netherlands: both sets, and what each kind of material is drawn with
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
    let hatches = app.library_tree().into_iter().find(|(heading, _)| *heading == Heading::Hatches).map(|(_, list)| list);
    assert_eq!(hatches, Some(vec![(Category::HatchSet(HatchSet::Nen47), 27), (Category::HatchSet(HatchSet::OpenAec), 76), (Category::Hatches, 9)]));
    // a tile per sign of NEN 47; a click looks at it in the right pane
    let _ = app.libraries_update(LibrariesMessage::Category(Category::HatchSet(HatchSet::Nen47)));
    let messages: Vec<Message> = {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 3000.0), app.libraries_page(palette, l));
        assert!(page.find("NEN 47").is_ok() && page.find("Country · Netherlands · 27").is_ok() && page.find("brickwork").is_ok() && page.find("NEN 47 · 12").is_ok());
        page.click("softwood").expect("the tile of sign 12");
        page.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!((app.libraries.looked.clone(), app.category()), (Some(Item::Hatch("nen47-12".into())), Category::HatchSet(HatchSet::Nen47)));
    {
        let mut side = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.library_side(palette, l));
        assert!(side.find("softwood").is_ok() && side.find("12 · softwood").is_ok() && side.find("1.5 × 1.5 mm").is_ok() && side.find("45°").is_ok() && side.find("0.75").is_ok() && side.find("none: the paper").is_ok() && side.find("nen47-12").is_ok());
        assert!(side.find("Edit a copy in the project").is_err(), "a hatch has no copy to edit yet");
    }
    // the suite's own: the sign on a colour, and under it one kind of material each
    let _ = app.libraries_update(LibrariesMessage::Category(Category::HatchSet(HatchSet::OpenAec)));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 4000.0), app.libraries_page(palette, l));
        assert!(page.find("OpenAEC").is_ok() && page.find("OpenAEC · 12").is_ok() && page.find("spruce").is_ok() && page.find("OpenAEC · 12 · softwood").is_ok() && page.find("phenolic foam").is_ok());
    }
    let _ = app.libraries_update(LibrariesMessage::Look(Item::Hatch("openaec-12-spruce".into())));
    let fill = hatch::hatch("openaec-12-spruce").and_then(|h| h.fill).expect("spruce has a colour");
    {
        let mut side = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.library_side(palette, l));
        assert!(side.find("spruce").is_ok() && side.find("12 · softwood").is_ok() && side.find(suite_library::materials::hex(fill).as_str()).is_ok());
    }
    // as code: a node per hatch, the one looked at marked, and first on the page
    let _ = app.libraries_update(LibrariesMessage::Page(Page::Code));
    let code = app.category_code(l, Category::HatchSet(HatchSet::OpenAec));
    assert_eq!((code.len(), code.iter().filter(|(_, _, on, _)| *on).count()), (76, 1));
    let (name, press, _, node) = code.iter().find(|(_, _, on, _)| *on).expect("the one looked at");
    assert_eq!((name.as_str(), node["path"].as_str(), node["attributes"]["openaec::hatch"]["key"].as_str()), ("spruce", Some(hatch::hatch_path("openaec-12-spruce").as_str()), Some("openaec-12-spruce")));
    assert!(matches!(press, Some(Message::Libraries(LibrariesMessage::Look(Item::Hatch(key)))) if key == "openaec-12-spruce"));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 20000.0), app.libraries_page(palette, l));
        assert!(page.find("spruce").is_ok() && page.find("Copy").is_ok());
    }
    // found by its own name, by its key, and by the name of its sign
    let found = |query: &str| -> Vec<String> { app.library_search(query, l).into_iter().filter_map(|f| if let Item::Hatch(key) = f.item { Some(key) } else { None }).collect() };
    assert_eq!(found("spruce"), ["openaec-12-spruce", "openaec-12-spruce-clt", "openaec-12-spruce-treated"]);
    assert_eq!(found("peat"), ["openaec-25-peat"]);
    assert_eq!(found("unreinforced"), ["nen47-7", "openaec-7"], "each set has its own of a sign");
    assert!(found("softwood").len() > 18, "the kinds under a sign are found by the sign's name");
    // looked at from a source that lacks its set, it shows in the Netherlands'; the general
    // library has the suite's own
    let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
    let _ = app.libraries_update(LibrariesMessage::Look(Item::Hatch("nen47-1".into())));
    assert_eq!((app.libraries.source, app.libraries.country, app.category(), app.libraries.looked.clone()), (Source::Country, Country::Netherlands, Category::HatchSet(HatchSet::Nen47), Some(Item::Hatch("nen47-1".into()))));
    let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
    let _ = app.libraries_update(LibrariesMessage::Look(Item::Hatch("openaec-1".into())));
    assert_eq!((app.libraries.source, app.category()), (Source::General, Category::HatchSet(HatchSet::OpenAec)));
    // another country has only what its standard draws each kind of material with
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
    assert_eq!(app.library_tree().into_iter().find(|(heading, _)| *heading == Heading::Hatches).map(|(_, list)| list), Some(vec![(Category::Hatches, 9)]));
}

#[test]
fn the_3d_tab_shows_the_picked_thing_and_pulls_its_layers_apart() {
    let mut app = App::default();
    let l = Language::English;
    let palette = app.theme.palette();
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let _ = app.libraries_update(LibrariesMessage::Page(Page::Solid));
    // nothing picked: the tab says what to pick
    assert!(app.library_scene(l).is_none());
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 900.0), app.libraries_page(palette, l));
        assert!(page.find("3D").is_ok() && page.find("Pick a build-up, a linear type, a steel profile or a system under Tiles: it stands here in 3D.").is_ok());
    }
    // a timber frame picked: its parts stand there, in layers, and the tab stays
    let _ = app.update(Message::SystemType(SystemMessage::Pick("system.timber-frame-140".into())));
    assert_eq!((app.libraries.page, app.libraries.apart), (Page::Solid, false));
    let (name, scene) = app.library_scene(l).expect("the frame in 3D");
    assert!(name == "Timber frame 38×140 c/c 600" && scene.bodies.len() > 8 && scene.layers() > 1, "{name}: {} solids in {} layers", scene.bodies.len(), scene.layers());
    let messages: Vec<Message> = {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 900.0), app.libraries_page(palette, l));
        assert!(page.find("Timber frame 38×140 c/c 600").is_ok() && page.find("Drag to turn it.").is_ok() && page.find("+ System").is_err());
        page.click("Pulled apart").expect("the way to pull it apart");
        page.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
    assert!(app.libraries.apart);
    // what is changed in the editor shows: studs closer to one another are more solids
    let frame = app.library.system_types.iter_mut().find(|t| t.id == "system.timber-frame-140").expect("the frame");
    frame.grid.bay = 0.3;
    assert!(app.library_scene(l).expect("the frame").1.bodies.len() > scene.bodies.len());
    // a wall of the project: a slab per layer
    let wall = app.library.buildups_of(Role::Wall).find(|b| b.layers.len() >= 3).map(|b| (b.id.clone(), b.layers.len())).expect("a layered wall");
    let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(wall.0)));
    let layers = app.library_scene(l).expect("the wall").1.layers();
    assert!(layers >= 2 && layers <= wall.1, "{layers} of {}", wall.1);
    // another library: what is looked at; a profile is one solid, with nothing to pull apart
    let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
    assert!(app.library_scene(l).is_none());
    let _ = app.libraries_update(LibrariesMessage::Look(Item::Steel("HEA 200".into())));
    assert_eq!(app.library_scene(l).map(|(name, scene)| (name, scene.bodies.len(), scene.layers())), Some(("HEA 200".to_string(), 1, 1)));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 900.0), app.libraries_page(palette, l));
        assert!(page.find("HEA 200").is_ok() && page.find("Pulled apart").is_err());
    }
    // a hatch has no view in 3D
    let _ = app.libraries_update(LibrariesMessage::Look(Item::Hatch("openaec-1".into())));
    assert!(app.library_scene(l).is_none());
}

#[test]
fn a_search_finds_types_profiles_and_kinds_of_drawing_and_shows_them_where_they_live() {

    let mut app = App::default();
    let l = Language::English;
    assert!(app.library_search("b", l).is_empty(), "from two letters on");
    // a material, a build-up and a steel profile, each once though two libraries hold them
    let found = app.library_search("concrete", l);
    assert_eq!(found.iter().filter(|f| f.kind == "Materials" && f.name == "concrete").count(), 1);
    assert!(found.iter().any(|f| matches!(f.item, Item::BuildUp(Shelf::Project, _))), "{found:?}");
    let steel = app.library_search("HEA 200", l);
    assert_eq!(steel.first().map(|f| (f.kind, f.item.clone())), Some(("Steel profiles", Item::Steel("HEA 200".into()))));
    // the Dutch template's types by the names the template gives them
    let beam = app.library_search("BK 300", l).into_iter().find(|f| f.kind == "Linear types").expect("a beam of the template");
    assert!(matches!(beam.item, Item::Linear(Shelf::Netherlands, _)));
    // looking at it shows it on the page of its country, in its category, with it picked
    let _ = app.libraries_update(LibrariesMessage::Search("BK 300".into()));
    let _ = app.libraries_update(LibrariesMessage::Look(beam.item.clone()));
    assert_eq!((app.libraries.source, app.libraries.country, app.libraries.query.as_str(), app.libraries.looked.clone()), (Source::Country, Country::Netherlands, "", Some(beam.item)));
    assert!(matches!(app.category(), Category::Linear(_)));
    // a kind of drawing by its name or its code; opening it shows it in its standard
    let plans = app.library_search("pile", l);
    let Some(Item::Setting(setting)) = plans.iter().find(|f| f.kind == "Kinds of drawing").map(|f| f.item.clone()) else { panic!("{plans:?}") };
    let _ = app.libraries_update(LibrariesMessage::Search("pile".into()));
    let _ = app.libraries_update(LibrariesMessage::Open(setting.clone()));
    assert_eq!((app.libraries.source, app.libraries.country, app.libraries.query.as_str(), app.category()), (Source::Country, Country::Netherlands, "", Category::Kinds));
    assert_eq!(app.standard_view.picked, Some(setting));
    // the page shows what was found, with a look at each
    let _ = app.libraries_update(LibrariesMessage::Search("HEA 2".into()));
    let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 800.0), app.libraries_page(app.theme.palette(), l));
    let found = app.library_search("HEA 2", l).len();
    assert!(page.find("HEA 200").is_ok() && page.find("HEA 240").is_ok() && page.find(format!("Search results · {found}").as_str()).is_ok());
}

#[test]
fn the_page_and_the_pane_show_the_source_picked() {
    let mut app = App::default();
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(260.0, 600.0), app.libraries_pane(app.theme.palette(), Language::English));
        // the countries stand under the sources while Country shows, and the tree under them
        assert!(pane.find("Germany").is_ok() && pane.find("Company").is_ok() && pane.find("Hatches").is_ok() && pane.find("By kind of material").is_ok() && pane.find("Steel profiles").is_ok());
    }
    let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 800.0), app.libraries_page(app.theme.palette(), Language::English));
    assert!(page.find("By kind of material").is_ok() && page.find("Country · Germany · 9 · DIN 1356").is_ok());
    // a hatch is named after the general library's material of its kind
    assert!(page.find("brickwork").is_ok() && page.find("air cavity").is_ok());
}
