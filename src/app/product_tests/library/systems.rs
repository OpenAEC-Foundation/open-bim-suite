#![allow(dead_code)]
use suite_library::systems::*;
use crate::app::ext::*;
use suite_library::{Category, Shelf};
use crate::app::{App, Message};
use bim_library::{Corner, Framing, Library, LibraryError, Members, Panels, Pattern, SystemGroup, SystemType};
use openaec_ui::Language;

use suite_library::{LibrariesMessage, Source};


use bim_library::Lang;

fn picked(app: &App) -> SystemType {
    app.library.system_type(app.system_view.picked.as_deref().expect("a type is picked")).expect("the picked type is in the library").clone()
}

fn typed(app: &mut App, part: Part, size: Size, text: &str) {
    let _ = app.system_update(SystemMessage::Typed(part, size, text.into()));
    let _ = app.system_update(SystemMessage::Done);
}

#[test]
fn a_system_is_set_by_its_grid_its_members_and_its_panels() {
    let mut app = App::default();
    let curtain_walls = app.library.system_types_of(SystemGroup::CurtainWall).count();
    // a curtain wall more: the general library's first, picked to be edited
    let _ = app.system_update(SystemMessage::Add);
    let id = app.system_view.picked.clone().expect("the new type is picked");
    assert_eq!((id.as_str(), app.library.system_types_of(SystemGroup::CurtainWall).count()), ("own.curtain-wall.1", curtain_walls + 1));
    let recipe = Library::starter().system_types_of(SystemGroup::CurtainWall).next().unwrap().clone();
    assert_eq!(picked(&app), SystemType { id: id.clone(), ..recipe });
    // its grid, typed in millimetres and taken at Enter; its name follows
    let _ = app.system_update(SystemMessage::Typed(Part::Face, Size::Bay, "1200".into()));
    assert_eq!(picked(&app).grid.bay, 1.5, "not before Enter");
    let _ = app.system_update(SystemMessage::Done);
    typed(&mut app, Part::Face, Size::Row, "2400");
    assert_eq!((picked(&app).grid.bay, picked(&app).grid.row, app.system_view.draft.clone()), (1.2, 2.4, None));
    assert_eq!(app.library.system_name(&id, Lang::Nl).as_deref(), Some("Vliesgevel aluminium 50×150 h.o.h. 1200"));
    // its members and its panels: a material and sizes
    let _ = app.system_update(SystemMessage::MemberMaterial(Part::Face, "timber".into()));
    typed(&mut app, Part::Face, Size::Width, "70");
    typed(&mut app, Part::Face, Size::Depth, "160");
    let _ = app.system_update(SystemMessage::PanelMaterial(Part::Face, "hpl".into()));
    typed(&mut app, Part::Face, Size::Thickness, "8,5");
    let t = picked(&app);
    assert_eq!((t.members.clone(), t.panels.clone()), (Members::new(0.07, 0.16, "timber"), Panels::new("hpl", 0.0085)));
    assert_eq!(app.library.system_name(&id, Lang::En).as_deref(), Some("Curtain wall timber 70×160 c/c 1200"));
    // its pattern and its corners
    let _ = app.system_update(SystemMessage::Pattern(Part::Face, Pattern::RunningBond));
    let _ = app.system_update(SystemMessage::Corners(Corner::Mitre));
    assert_eq!((picked(&app).grid.pattern, picked(&app).corners), (Pattern::RunningBond, Corner::Mitre));
    // what does not check is refused and stays typed: a bay narrower than the members, a
    // thickness of nothing, a material the library lacks, what is no number
    typed(&mut app, Part::Face, Size::Bay, "50");
    assert_eq!((picked(&app).grid.bay, app.system_view.refused.clone(), app.system_view.draft.clone()), (1.2, Some(LibraryError::BadGrid.to_string()), Some((Part::Face, Size::Bay, "50".to_string()))));
    typed(&mut app, Part::Face, Size::Thickness, "0");
    typed(&mut app, Part::Face, Size::Depth, "diep");
    let _ = app.system_update(SystemMessage::PanelMaterial(Part::Face, "unobtainium".into()));
    assert_eq!((picked(&app).panels, picked(&app).members.depth), (Panels::new("hpl", 0.0085), 0.16));
    assert!(app.system_view.refused.is_some());
    // a change that is taken takes the remark away
    typed(&mut app, Part::Face, Size::Bay, "900");
    assert_eq!((picked(&app).grid.bay, app.system_view.refused.clone()), (0.9, None));
    // a copy to change, and the type gone again
    let _ = app.system_update(SystemMessage::Duplicate);
    let copy = app.system_view.picked.clone().unwrap();
    assert_eq!((copy.as_str(), picked(&app)), ("own.curtain-wall.2", SystemType { id: copy.clone(), ..app.library.system_type(&id).unwrap().clone() }));
    let _ = app.system_update(SystemMessage::Remove);
    assert!(app.library.system_type(&copy).is_none() && app.system_view.picked.is_none() && app.library.system_type(&id).is_some());
    assert_eq!(app.system_view.shown(), SystemGroup::CurtainWall);
}

#[test]
fn a_frame_is_set_by_its_plates_its_header_and_its_units() {
    let mut app = App::default();
    let _ = app.system_update(SystemMessage::Pick("system.timber-frame-140".into()));
    assert_eq!((app.system_view.shown(), picked(&app).members.framing), (SystemGroup::TimberFrame, Some(Framing::PLATES.with_unit(3.3))));
    // a double top plate, a header of 240, units of 6 m; left empty, a frame in one piece
    let _ = app.system_update(SystemMessage::Plates(Part::Face, true, 2));
    typed(&mut app, Part::Face, Size::Header, "240");
    typed(&mut app, Part::Face, Size::Unit, "6000");
    assert_eq!(picked(&app).members.framing, Some(Framing { bottom_plates: 1, top_plates: 2, header: 0.24, unit: Some(6.0), ..Framing::PLATES }));
    // its top plates between the end studs instead of over them, and back
    let _ = app.system_update(SystemMessage::TopBetween(Part::Face, true));
    assert!(picked(&app).members.framing.unwrap().top_between);
    let _ = app.system_update(SystemMessage::TopBetween(Part::Face, false));
    typed(&mut app, Part::Face, Size::Unit, " ");
    assert_eq!(picked(&app).members.framing.unwrap().unit, None);
    // members on the grid's lines have no framing; framed again, plates of one
    let _ = app.system_update(SystemMessage::Members(Part::Face, Lie::Grid));
    assert_eq!(picked(&app).members.framing, None);
    typed(&mut app, Part::Face, Size::Header, "300");
    assert_eq!(picked(&app).members.framing, None, "no header without a frame");
    let _ = app.system_update(SystemMessage::Members(Part::Face, Lie::Framed));
    assert_eq!(picked(&app).members.framing, Some(Framing::PLATES));
    // a face always has members
    let _ = app.system_update(SystemMessage::Members(Part::Face, Lie::None));
    assert_eq!(picked(&app).members.framing, Some(Framing::PLATES));
    // a layer of boards gets battens: the face's timber and width, as deep as its boards;
    // framed, they take the face's framing
    let plywood = Part::Layer(1);
    let _ = app.system_update(SystemMessage::Members(plywood, Lie::Grid));
    assert_eq!(picked(&app).layers[1].members, Some(Members::new(0.038, 0.018, "timber")));
    let _ = app.system_update(SystemMessage::Members(plywood, Lie::Framed));
    assert_eq!(picked(&app).layers[1].members, Some(Members::new(0.038, 0.018, "timber").framed(Framing::PLATES)));
    let _ = app.system_update(SystemMessage::Plates(plywood, false, 2));
    assert_eq!(picked(&app).layers[1].members.as_ref().and_then(|m| m.framing).map(|f| (f.bottom_plates, f.top_plates)), Some((2, 1)));
    let _ = app.system_update(SystemMessage::Members(plywood, Lie::None));
    assert_eq!(picked(&app).layers[1].members, None);
}

#[test]
fn the_layers_of_a_system_are_changed_moved_added_and_removed() {
    let mut app = App::default();
    let _ = app.system_update(SystemMessage::Pick("system.timber-frame-140".into()));
    let across = |app: &App| -> Vec<String> {
        let t = picked(app);
        t.sequence().into_iter().map(|part| part.map_or("frame".to_string(), |k| t.layers[k].panels.material.clone())).collect()
    };
    assert_eq!(across(&app), ["breather-membrane", "frame", "plywood", "vapour-control-membrane", "mineral-wool", "gypsum-board"]);
    let before = picked(&app);
    // deeper studs: the layers stay against the frame and against one another
    typed(&mut app, Part::Face, Size::Depth, "184");
    typed(&mut app, Part::Face, Size::Thickness, "184");
    let t = picked(&app);
    assert!(t.closed_up());
    assert!((t.layers[0].offset - (0.092 + 0.00025)).abs() < 1e-12 && (t.layers[1].offset + (0.092 + 0.009)).abs() < 1e-12);
    // (named as the library's own 184 frame is: the later of the two is told apart)
    assert_eq!(app.library.system_name(&t.id, Lang::Nl).as_deref(), Some("Houtskeletbouw 38×184 h.o.h. 600"));
    assert_eq!(app.library.system_name("system.timber-frame-184", Lang::Nl).as_deref(), Some("Houtskeletbouw 38×184 h.o.h. 600 (2)"));
    // thicker plywood: what lies inside it moves in
    typed(&mut app, Part::Layer(1), Size::Thickness, "22");
    let t = picked(&app);
    assert!(t.closed_up() && (t.layers[4].offset - (before.layers[4].offset - 0.022 - 0.004)).abs() < 1e-12, "{}", t.layers[4].offset);
    // a layer's material and its boards' grid
    let _ = app.system_update(SystemMessage::PanelMaterial(Part::Layer(4), "plywood".into()));
    typed(&mut app, Part::Layer(4), Size::Bay, "1220");
    assert_eq!((picked(&app).layers[4].panels.material.as_str(), picked(&app).layers[4].grid.bay), ("plywood", 1.22));
    // moved: the plywood out past the frame, under the membrane
    let _ = app.system_update(SystemMessage::Move(1, true));
    assert_eq!(across(&app), ["breather-membrane", "plywood", "frame", "vapour-control-membrane", "mineral-wool", "plywood"]);
    assert!(picked(&app).closed_up());
    // a second board inside: like the innermost, against it, and open to be edited
    let _ = app.system_update(SystemMessage::AddLayer(false));
    let t = picked(&app);
    assert_eq!((t.layers.len(), app.system_view.part, t.layers[5].panels.clone()), (6, Part::Layer(5), t.layers[4].panels.clone()));
    assert!(t.closed_up() && t.sequence().last() == Some(&Some(5)));
    // a layer's distance from the face is taken as typed and leaves room; closing up lays
    // the layers against one another again
    typed(&mut app, Part::Layer(5), Size::Offset, "-400");
    assert_eq!((picked(&app).layers[5].offset, picked(&app).closed_up(), picked(&app).layers[4].offset), (-0.4, false, t.layers[4].offset));
    let _ = app.system_update(SystemMessage::CloseUp);
    assert_eq!(picked(&app).layers, t.layers);
    assert!(picked(&app).closed_up());
    // a layer away: the part that was open follows its layer, or is the face
    let _ = app.system_update(SystemMessage::RemoveLayer(2));
    assert_eq!((picked(&app).layers.len(), app.system_view.part), (5, Part::Layer(4)));
    let _ = app.system_update(SystemMessage::RemoveLayer(4));
    assert_eq!((picked(&app).layers.len(), app.system_view.part), (4, Part::Face));
    assert!(picked(&app).closed_up() && picked(&app).check(&app.library.materials).is_ok());
}

#[test]
fn a_floor_or_a_ceiling_lies_and_the_other_groups_stand() {
    let mut app = App::default();
    let _ = app.system_update(SystemMessage::Pick("system.cladding-hpl-1200x3000".into()));
    assert_eq!(picked(&app).lying, None);
    // a ceiling of it: it lies where the general library's ceiling does, and is a covering
    let _ = app.system_update(SystemMessage::Group(SystemGroup::Ceiling));
    assert_eq!((picked(&app).group, picked(&app).lying, picked(&app).group.ifc_type(), app.system_view.shown()), (SystemGroup::Ceiling, Some(2.6), ("IfcCoveringType", "CEILING"), SystemGroup::Ceiling));
    typed(&mut app, Part::Face, Size::Lying, "2400");
    assert_eq!(picked(&app).lying, Some(2.4));
    // a floor keeps the height it lay at; cladding again stands
    let _ = app.system_update(SystemMessage::Group(SystemGroup::Floor));
    assert_eq!(picked(&app).lying, Some(2.4));
    let _ = app.system_update(SystemMessage::Group(SystemGroup::Cladding));
    assert_eq!((picked(&app).group, picked(&app).lying), (SystemGroup::Cladding, None));
    typed(&mut app, Part::Face, Size::Lying, "2400");
    assert_eq!(picked(&app).lying, None, "a standing type lies nowhere");
}

#[test]
fn a_system_of_another_library_is_edited_as_a_copy_in_the_project() {
    let mut app = App::default();
    // a library with a type and a material the project lacks
    let mut from = Library::default();
    from.add_material(bim_library::Material::new("reed", bim_library::Names::same("riet"), bim_library::HatchKind::Generic, [190, 170, 110])).unwrap();
    from.add_material(app.library.material("timber").unwrap().clone()).unwrap();
    let thatch = SystemType { id: "system.thatch".into(), panels: Panels::new("reed", 0.3), ..Library::starter().system_type("system.cladding-timber-boards-140").unwrap().clone() };
    from.add_system_type(thatch.clone()).unwrap();
    assert_eq!(copy(&mut app.library, &from, "system.thatch").as_deref(), Ok("own.cladding.1"));
    assert_eq!(app.library.system_type("own.cladding.1"), Some(&SystemType { id: "own.cladding.1".into(), ..thatch }));
    assert!(app.library.material("reed").is_some());
    // from a search: the copy is picked on the project's page, its group shown
    let _ = app.libraries_update(LibrariesMessage::Search("kanaalplaat".into()));
    let _ = app.system_update(SystemMessage::Copy(Shelf::General, "system.hollow-core-200".into()));
    assert_eq!((app.system_view.picked.as_deref(), app.system_view.shown()), (Some("own.floor.1"), SystemGroup::Floor));
    assert_eq!((app.libraries.source, app.libraries.query.as_str()), (Source::Project, ""));
    // the right pane edits what was picked last
    let _ = app.material_update(suite_library::materials::MaterialMessage::Pick("steel".into()));
    assert_eq!((app.material_view.picked.as_deref(), app.system_view.picked.clone()), (Some("steel"), None));
    let _ = app.system_update(SystemMessage::Pick("own.floor.1".into()));
    assert_eq!((app.material_view.picked.clone(), app.buildup_view.picked.clone(), app.profile_view.picked.clone()), (None, None, None));
}

#[test]
fn the_project_page_lists_the_systems_and_the_pane_edits_the_picked_one() {
    let mut app = App::default();
    let l = Language::English;
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let _ = app.system_update(SystemMessage::Open(SystemGroup::TimberFrame));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 1400.0), app.libraries_page(app.theme.palette(), l));
        assert!(page.find("Timber frames").is_ok() && page.find("+ System").is_ok() && page.find("Timber frame 38×140 c/c 600").is_ok() && page.find("216.2 mm · IfcWallType").is_ok());
    }
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.system_pane(app.theme.palette(), l));
        assert!(pane.find("Pick a system on the page to edit it.").is_ok());
    }
    let _ = app.system_update(SystemMessage::Pick("system.timber-frame-140".into()));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.system_pane(app.theme.palette(), l));
        assert!(pane.find("IfcWallType · STANDARD").is_ok() && pane.find("Section, exterior side up").is_ok() && pane.find("Parts from the exterior in").is_ok());
        // its parts, the face open: its frame's fields
        assert!(pane.find("The face: mineral wool 140").is_ok() && pane.find("plywood 18").is_ok() && pane.find("mineral wool 45 + timber 45×45").is_ok());
        assert!(pane.find("Bottom plates").is_ok() && pane.find("Prefab units up to (empty: in one piece)").is_ok());
        assert!(pane.find("The layers lie against one another.").is_ok() && pane.find("+ Layer inside").is_ok() && pane.find("Duplicate").is_ok());
        assert!(pane.find("Centre of the layer from the face (+ is exterior)").is_err());
    }
    // a layer opened shows its own fields; one pulled away is told of
    let _ = app.system_update(SystemMessage::Part(Part::Layer(1)));
    typed(&mut app, Part::Layer(1), Size::Offset, "-120");
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.system_pane(app.theme.palette(), l));
        assert!(pane.find("Centre of the layer from the face (+ is exterior)").is_ok() && pane.find("Bottom plates").is_err());
        assert!(pane.find("There is room between the layers, or they overlap.").is_ok() && pane.find("Close up").is_ok());
    }
    // a click in the pane or on the page does what it says
    let click = |app: &mut App, in_pane: bool, label: &str| {
        let messages: Vec<Message> = {
            let palette = app.theme.palette();
            let part = if in_pane { app.system_pane(palette, l) } else { app.libraries_page(palette, l) };
            let mut ui = crate::app::test_ui_of(iced::Size::new(if in_pane { 340.0 } else { 1200.0 }, 1400.0), part);
            ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
            ui.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
    };
    click(&mut app, true, "Close up");
    assert!(picked(&app).closed_up());
    click(&mut app, true, "+ Layer inside");
    assert_eq!((picked(&app).layers.len(), app.system_view.part), (6, Part::Layer(5)));
    click(&mut app, true, "The face: mineral wool 140");
    assert_eq!(app.system_view.part, Part::Face);
    click(&mut app, false, "Timber frame 38×184 c/c 600");
    assert_eq!(app.system_view.picked.as_deref(), Some("system.timber-frame-184"));
    // another group shows its own tiles, with nothing picked
    let _ = app.update(Message::Libraries(LibrariesMessage::Category(Category::Systems(SystemGroup::Masonry))));
    assert_eq!((app.system_view.shown(), app.system_view.picked.clone()), (SystemGroup::Masonry, None));
    click(&mut app, false, "Brickwork 100 220×62.5 stretcher bond");
    assert_eq!(app.system_view.picked.as_deref(), Some("system.masonry-waal-stretcher"));
}

#[test]
fn a_system_type_says_what_a_delivery_asks_in_its_editor() {
    let mut app = App::default();
    let id = app.library.system_types.iter().find(|t| t.group == SystemGroup::TimberFrame).unwrap().id.clone();
    let _ = app.system_update(SystemMessage::Pick(id.clone()));
    let of = |app: &App| app.library.system_type(&id).unwrap().clone();
    assert_eq!((of(&app).load_bearing(), of(&app).delivery.is_empty()), (None, true));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 3000.0), app.system_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Loadbearing").is_ok() && pane.find("External").is_ok() && pane.find("Fire rating").is_ok());
    }
    let _ = app.system_update(SystemMessage::Bearing(Some(true)));
    let _ = app.system_update(SystemMessage::External(Some(false)));
    let _ = app.system_update(SystemMessage::FireRating(" REI 60 ".into()));
    let frame = of(&app);
    assert_eq!((frame.load_bearing(), frame.is_external(), frame.delivery.fire_rating.as_deref()), (Some(true), false, Some("REI 60")));
    let _ = app.system_update(SystemMessage::Bearing(None));
    let _ = app.system_update(SystemMessage::External(None));
    let _ = app.system_update(SystemMessage::FireRating("".into()));
    assert!(of(&app).delivery.is_empty());
}
