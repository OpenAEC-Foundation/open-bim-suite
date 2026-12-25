use suite_app::app::common::ifc::*;
use crate::app::{App, Message};
use crate::ifcx_structure::{Relation, Structure};
use crate::selection::Pickable;
use std::collections::{HashSet};
use std::sync::Arc;

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::{Layer, Model};

    /// A model of two walls (elements 10 and 20) with a level.
    fn app() -> App {
        let layer = Layer {
            name: "Walls".into(),
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0],
            normals: [0.0, 0.0, 1.0].repeat(4),
            indices: vec![0, 1, 2, 1, 3, 2],
            elements: vec![(10, 0, 3), (20, 3, 3)],
            props: vec![(10, r#"{"Name":"North wall","IfcType":"IfcWall"}"#.into()), (20, r#"{"Name":"South wall"}"#.into())],
            ..Default::default()
        };
        let mut model = Model::new("walls.rvt".into(), "Revit", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0)];
        let mut app = App::default();
        app.set_model(Arc::new(model));
        app
    }

    fn structure(app: &App) -> Arc<Structure> {
        app.ifc.structure.clone().expect("the file taken apart")
    }

    fn shows(app: &App, wording: &str) -> bool {
        let mut ui = crate::app::test_ui(app, iced::Size::new(1400.0, 900.0));
        ui.find(wording).is_ok()
    }

    #[test]
    fn an_element_of_an_ifc_file_shows_its_attributes_property_sets_and_zone() {
        // a space, the kind of element an information requirement for a permit asks most of
        let step = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('s.ifc','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
            #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
            #4=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
            #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);\n\
            #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
            #7=IFCUNITASSIGNMENT((#6));\n\
            #8=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Test',$,$,$,$,(#5),#7);\n\
            #11=IFCLOCALPLACEMENT($,#4);\n\
            #12=IFCCARTESIANPOINT((0.,0.));\n\
            #13=IFCAXIS2PLACEMENT2D(#12,$);\n\
            #14=IFCRECTANGLEPROFILEDEF(.AREA.,$,#13,2.,3.);\n\
            #2=IFCDIRECTION((0.,0.,1.));\n\
            #15=IFCEXTRUDEDAREASOLID(#14,#4,#2,4.);\n\
            #16=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#15));\n\
            #17=IFCPRODUCTDEFINITIONSHAPE($,$,(#16));\n\
            #18=IFCSPACE('1YvctVUKr0kugbFTf53O9L',$,'0.01','Where one lives','Residential',#11,#17,'Living room',.ELEMENT.,.INTERNAL.,$);\n\
            #20=IFCPROPERTYSINGLEVALUE('OccupancyNumber',$,IFCCOUNTMEASURE(37),$);\n\
            #21=IFCPROPERTYSET('2YvctVUKr0kugbFTf53O9L',$,'Pset_SpaceOccupancyRequirements',$,(#20));\n\
            #22=IFCRELDEFINESBYPROPERTIES('3YvctVUKr0kugbFTf53O9L',$,$,$,(#18),#21);\n\
            #23=IFCZONE('4YvctVUKr0kugbFTf53O9L',$,'Dwelling 7',$,$,$);\n\
            #24=IFCRELASSIGNSTOGROUP('5YvctVUKr0kugbFTf53O9L',$,$,$,(#18),$,#23);\n\
            ENDSEC;\nEND-ISO-10303-21;\n";
        let read = |step: String| {
            let source = crate::loaders::Source::Bytes { name: "space.ifc".into(), data: Arc::new(step.into_bytes()) };
            Arc::new(crate::loaders::load_with(&source, &Default::default()).expect("a space"))
        };
        let mut app = App::default();
        app.set_model(read(step.to_string()));
        let pick = |app: &mut App, id: u64| {
            app.sel.clear();
            app.sel.extend([Pickable::Element(id)]);
            app.selection_changed();
        };
        pick(&mut app, 18);
        for wording in ["Where one lives", "Residential", "Living room", "INTERNAL", "OccupancyNumber", "37", "Dwelling 7"] {
            assert!(shows(&app, wording), "{wording}");
        }
        // with a second file beside it, whose elements are numbered on, each says its own
        app.adding_model = true;
        let _ = app.update(Message::Loaded(Ok(read(step.replace("Dwelling 7", "Dwelling 8")))));
        let scene = app.model.clone().unwrap();
        let second = scene.element_with_key(crate::model::ElementKey { model: 1, source: 18 }).expect("the space of the second file");
        let zone = |id: u64| app.element_facts(id).into_iter().flat_map(|f| f.rows).find(|(k, _)| k == "IfcZone").map(|(_, v)| v);
        assert_eq!(zone(second).as_deref(), Some("Dwelling 8"));
        let first = scene.element_with_key(crate::model::ElementKey { model: 0, source: 18 }).unwrap();
        assert_eq!(zone(first).as_deref(), Some("Dwelling 7"));
    }

    #[test]
    fn the_ifc_tab_shows_the_ifcx_save_as_writes() {
        let mut app = app();
        let _ = app.update(Message::OpenIfc);
        assert_eq!(app.doc_tabs(), [crate::app::DocTab::Model, crate::app::DocTab::Ifc]);
        assert_eq!(app.active_doc_tab(), 1);
        let s = structure(&app);
        assert_eq!(s.source, "walls.ifcx");
        // the two walls, the storey, the building and the project
        assert_eq!(s.entries.len(), 5, "{:?}", s.entries.iter().map(|e| &e.path).collect::<Vec<_>>());
        assert!(s.entries.iter().any(|e| e.class.as_deref() == Some("IfcWall") && e.name.as_deref() == Some("North wall")));
        assert_eq!(s.lines.first().map(|l| l.text.as_str()), Some("{"));
        // both walls are known by their node
        assert_eq!(app.ifc.node_of.len(), 2);
        // the 3D view's tab hides it, its own tab shows it again; closing it goes back to 3D
        let _ = app.update(Message::SelectTab(0));
        assert!(!app.ifc.shown);
        let _ = app.update(Message::SelectTab(1));
        assert!(app.ifc.shown);
        let _ = app.update(Message::CloseIfc);
        assert_eq!(app.doc_tabs(), [crate::app::DocTab::Model]);
    }

    #[test]
    fn an_opened_ifcx_shows_its_own_text() {
        let dir = std::env::temp_dir().join(format!("o3v-ifc-tab-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("own.ifcx");
        let file = r#"{"header": {"ifcxVersion": "ifcx_alpha", "id": "own"}, "imports": [], "schemas": {}, "data": [
            {"path": "p", "children": {"Wall": "w"}, "attributes": {"bsi::ifc::class": {"code": "IfcProject"}}},
            {"path": "w", "children": {"Body": "w-body"}, "attributes": {"bsi::ifc::class": {"code": "IfcWall"}}},
            {"path": "w-body", "attributes": {"usd::usdgeom::mesh": {"points": [[0,0,0],[1,0,0],[0,1,0]], "faceVertexIndices": [0,1,2]}}}]}"#;
        std::fs::write(&path, file).unwrap();
        let model = crate::loaders::load(&path).unwrap();
        let mut app = App::default();
        app.set_model(Arc::new(model));
        let _ = app.update(Message::OpenIfc);
        let s = structure(&app);
        assert_eq!((s.source.as_str(), s.entries.len()), ("own.ifcx", 3));
        // the header as the file has it, not sorted
        assert_eq!(s.lines[2].text, "\"ifcxVersion\": \"ifcx_alpha\",");
        // the wall is the model's element; its body picks it too
        let wall = s.index["w"];
        assert_eq!(app.ifc.elements.len(), 1);
        let _ = app.update(Message::IfcPick(s.index["w-body"]));
        assert_eq!(app.ifc.elements.get(&wall), app.sel.primary().as_ref());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_node_picked_selects_its_elements_and_a_selected_element_picks_its_node() {
        let mut app = app();
        let _ = app.update(Message::OpenIfc);
        let s = structure(&app);
        // the storey selects both walls
        let storey = s.nodes.iter().position(|n| n.class.as_deref() == Some("IfcBuildingStorey")).unwrap() as u32;
        let _ = app.update(Message::IfcPick(storey));
        assert_eq!((app.ifc.pick, app.selection.len()), (Some(storey), 2));
        // one wall
        let north = s.nodes.iter().position(|n| n.name.as_deref() == Some("North wall")).unwrap() as u32;
        let _ = app.update(Message::IfcPick(north));
        assert_eq!(app.selected.map(|s| s.1), Some(Some(10)));
        // the other selected in the model: its node is picked, and the tree shows it
        app.sel.clear();
        app.sel.extend([Pickable::Element(20)]);
        app.selection_changed();
        let _ = app.update(Message::Fit);
        let south = s.nodes.iter().position(|n| n.name.as_deref() == Some("South wall")).unwrap() as u32;
        assert_eq!(app.ifc.pick, Some(south));
        assert!(app.ifc.rows.iter().any(|r| r.node == Some(south)));
    }

    #[test]
    fn a_search_finds_lines_nodes_entries_and_relations() {
        let mut app = app();
        let _ = app.update(Message::OpenIfc);
        let s = structure(&app);
        let south = s.nodes.iter().position(|n| n.name.as_deref() == Some("South wall")).unwrap() as u32;
        let _ = app.update(Message::IfcQuery("SOUTH".into()));
        // the text: its name and its name as the storey's child, the first one jumped to
        assert_eq!(app.ifc.hits.len(), 2);
        assert!(app.ifc.hits.iter().all(|&l| s.lines[l as usize].text.to_lowercase().contains("south")));
        assert_eq!(app.ifc.hit, 0);
        let _ = app.update(Message::IfcNext(true));
        assert_eq!(app.ifc.hit, 1);
        let _ = app.update(Message::IfcNext(true));
        assert_eq!(app.ifc.hit, 0, "past the last one it starts again");
        let _ = app.update(Message::IfcNext(false));
        assert_eq!(app.ifc.hit, 1);
        // the nodes: the wall, with the rows above it only
        assert_eq!(app.ifc.matches, HashSet::from([south]));
        let key = s.keys[&south].clone();
        assert!(app.ifc.rows.iter().any(|r| r.node == Some(south)));
        assert!(app.ifc.rows.iter().all(|r| r.node == Some(south) || key.starts_with(&r.key)), "{:?}", app.ifc.rows);
        // the table: its entry; the relations: the storey holding it
        assert_eq!(app.ifc.table.len(), 1);
        assert_eq!(app.ifc.links.len(), 1);
        assert_eq!(s.links[app.ifc.links[0] as usize].to, Some(south));
        // the field and the count are drawn
        assert!(shows(&app, "2 / 2"));
        // an empty search shows everything again, the tree as it was opened
        let _ = app.update(Message::IfcQuery(String::new()));
        assert_eq!((app.ifc.hits.len(), app.ifc.table.len(), app.ifc.links.len()), (0, s.entries.len(), s.links.len()));
        assert!(app.ifc.rows.len() > 2);
    }

    #[test]
    fn the_four_views_are_drawn() {
        let mut app = app();
        let _ = app.update(Message::OpenIfc);
        // Save as writes the members of the file sorted: `data` first
        for wording in ["walls.ifcx", "Text", "Nodes", "Table", "Relations", "  \"data\": ["] {
            assert!(shows(&app, wording), "{wording}");
        }
        let _ = app.update(Message::IfcView(IfcView::Nodes));
        for wording in ["walls", "IfcProject", "Building", "00", "IfcBuildingStorey"] {
            assert!(shows(&app, wording), "{wording}");
        }
        let _ = app.update(Message::IfcView(IfcView::Table));
        for wording in ["Path", "Class", "Children", "IfcWall", "North wall"] {
            assert!(shows(&app, wording), "{wording}");
        }
        let _ = app.update(Message::IfcView(IfcView::Relations));
        // project - building - storey, the storey holding the two walls
        for wording in ["All 4", "IfcRelAggregates 2", "IfcRelContainedInSpatialStructure 2", "North wall"] {
            assert!(shows(&app, wording), "{wording}");
        }
        let _ = app.update(Message::IfcRelation(Some(Relation::Contains)));
        assert_eq!(app.ifc.links.len(), 2);
    }

    #[test]
    fn the_cards_view_opens_at_what_is_selected_with_its_neighbours_and_a_card_picked_selects_its_elements() {
        use suite_app::app::common::ifc_cards::CardEvent;
        let mut app = app();
        let _ = app.update(Message::OpenIfc);
        let s = structure(&app);
        let at = |name: &str| s.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap() as u32;
        // the Cards view shows at the node selected in the model, with the storey that holds it
        app.sel.clear();
        app.sel.extend([Pickable::Element(10)]);
        app.selection_changed();
        let _ = app.update(Message::IfcView(IfcView::Cards));
        let north = at("North wall");
        assert!(app.ifc.board.has(north), "the selected wall is on the board");
        assert!(app.ifc.board.cards.len() >= 2, "with its neighbours");
        for wording in ["Cards", "Graph", "Relations"] {
            assert!(shows(&app, wording), "{wording}");
        }
        // a card picked selects its elements in the model, as the other views do
        app.sel.clear();
        app.selection_changed();
        let _ = app.update(Message::IfcCards(CardEvent::Pick(north)));
        assert_eq!((app.ifc.pick, app.selected.map(|s| s.1)), (Some(north), Some(Some(10))));
        // moved, folded and pinned; a click on the end of a wire brings the next card in
        let _ = app.update(Message::IfcCards(CardEvent::Move(north, [700.0, 40.0])));
        let _ = app.update(Message::IfcCards(CardEvent::Fold(north)));
        let _ = app.update(Message::IfcCards(CardEvent::Pin(north)));
        let card = app.ifc.board.cards.iter().find(|c| c.card.as_ref().is_some_and(|c| c.node == north)).unwrap();
        assert_eq!((card.at, card.folded, card.pinned), ([700.0, 40.0], true, true));
        let storey = s.nodes.iter().position(|n| n.class.as_deref() == Some("IfcBuildingStorey")).unwrap() as u32;
        let building = s.nodes.iter().position(|n| n.class.as_deref() == Some("IfcBuilding")).unwrap() as u32;
        assert!(!app.ifc.board.has(building));
        let _ = app.update(Message::IfcCards(CardEvent::Open { from: storey, to: building }));
        assert!(app.ifc.board.has(building));
        // selecting the other wall in the model moves the view on; the pinned card stays
        app.sel.clear();
        app.sel.extend([Pickable::Element(20)]);
        app.selection_changed();
        let _ = app.update(Message::Fit);
        let south = at("South wall");
        assert!(app.ifc.board.has(south) && app.ifc.board.has(north));
        assert!(!app.ifc.board.has(building), "what was not pinned made room");
    }

    #[test]
    fn the_cards_of_a_project_are_kept_in_its_file_and_come_back_when_the_tab_opens() {
        use suite_app::app::common::ifc_cards::CardEvent;
        use crate::app::project_file::{Opening, Project};
        let folder = std::env::temp_dir().join("o3v-project-cards");
        let mut app = app();
        let _ = app.update(Message::OpenIfc);
        let _ = app.update(Message::IfcView(IfcView::Cards));
        let s = structure(&app);
        let north = s.nodes.iter().position(|n| n.name.as_deref() == Some("North wall")).unwrap() as u32;
        let _ = app.update(Message::IfcCards(CardEvent::Open { from: s.roots[0], to: north }));
        let first = app.ifc.board.cards[0].path.clone();
        let _ = app.update(Message::IfcCards(CardEvent::Move(s.index[&first], [123.0, 45.0])));
        let text = app.project_now(&folder).write();
        let project = Project::read(&text).expect("a project");
        assert_eq!(project.cards.len(), app.ifc.board.cards.len());
        assert!(project.cards.iter().any(|c| c.path == first && c.at == [123.0, 45.0]));
        // a session that has not opened the tab: the cards wait, and are put where they were when it does
        let mut again = self::app();
        again.project_opening = Some(Opening { project, folder, missing: Vec::new() });
        again.settle_project();
        assert_eq!(again.ifc.board.cards.len(), app.ifc.board.cards.len());
        assert!(again.ifc.board.cards.iter().all(|c| c.card.is_none()));
        let _ = again.update(Message::OpenIfc);
        let kept = again.ifc.board.cards.iter().find(|c| c.path == first).unwrap();
        assert_eq!(kept.at, [123.0, 45.0]);
        assert!(again.ifc.board.cards.iter().all(|c| c.card.is_some()), "read from the file again");
    }
}
