#![allow(unused_imports)]
use suite_app::app::common::ifc::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message, FONT_BOLD};
use crate::ifcx_structure::{Relation, Structure, TreeRow, Via};
use crate::selection::Pickable;
use crate::theme::Palette;
use iced::widget::operation::AbsoluteOffset;
use iced::widget::scrollable::{Direction, Scrollbar, Viewport};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, operation, row, rule, scrollable, text, text_input, Column, Space};
use iced::{Center, Color, Element, Fill, Font, Task};
use openaec_ui::Language;
use std::collections::{HashMap, HashSet};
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
}
