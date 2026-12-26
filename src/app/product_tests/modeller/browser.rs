#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::browser::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use openaec_ui::Language;
use std::sync::Arc;

use super::modeller_lib::modelling;


use crate::app::ExplorerTab;

use glam::DVec2;

pub fn simulator(app: &App) -> iced_test::Simulator<'_, Message> {
    iced_test::simulator(app.explorer_body(crate::theme::ThemeKind::Light.palette(), Language::English))
}

#[test]
fn the_modeller_has_a_project_tab_that_lists_the_project() {
    let mut app = App::default();
    app.add_demo_building();
    app.keep_model_history();
    // not in the Viewer
    assert!(simulator(&app).find("Project").is_err());
    app.modeller.in_modeller = true;
    let _ = app.update(Message::ExplorerTab(ExplorerTab::Project));
    app.add_grid_line(DVec2::new(0.0, -1.0), DVec2::new(0.0, 7.0)).unwrap();
    let _ = app.document.add_section_of(crate::document::SectionKind::Elevation, "North", [0.0, 8.0], [10.0, 8.0], 20.0);
    let _ = app.document.add_section("Section A", [5.0, -1.0], [5.0, 7.0], 20.0);
    let ui = |app: &App, label: &str| simulator(app).find(label).is_ok();
    // the views and the building components, as the reference modeller's browser has them
    for label in ["Views", "FLOOR PLANS", "ELEVATIONS", "North", "SECTIONS", "Section A", "Building components", "Walls", "Slabs", "Curtain walls", "Connections"] {
        assert!(ui(&app, label), "{label}");
    }
    // the levels and the grid lines are the model explorer's
    for label in ["Level 0", "Grid lines"] {
        assert!(!ui(&app, label), "{label}");
    }
    // the counts: three walls, the joins of either class as one kind
    let counts = app.component_counts();
    assert_eq!(counts.iter().find(|c| c.0 == "IfcWall").map(|c| c.1), Some(3));
    let joins = app.modeller.model.iter().filter(|e| e.base() == bim_core::BaseKind::Connection).count();
    assert_eq!(counts.iter().filter(|c| matches!(c.0, "IfcElementAssembly" | "IfcRelConnectsElements")).map(|c| c.1).sum::<usize>(), joins);
    assert_eq!(counts.iter().filter(|c| matches!(c.0, "IfcElementAssembly" | "IfcRelConnectsElements")).count(), 1);
}

#[test]
fn a_click_opens_a_levels_plan_picks_a_grid_line_and_selects_a_kind() {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
    // the level has no floor plan yet: one is made and shown; the next click opens that one
    let _ = app.update(Message::Browser(BrowserMessage::Level(level.clone())));
    assert_eq!(app.document.plans().len(), 1);
    let plan = app.document.plans()[0].path.clone();
    assert_eq!(app.active_plan.as_deref(), Some(plan.as_str()));
    let _ = app.update(Message::Browser(BrowserMessage::Level(level)));
    assert_eq!(app.document.plans().len(), 1);
    // a grid line is picked by its row
    app.add_grid_line(DVec2::new(0.0, -1.0), DVec2::new(0.0, 7.0)).unwrap();
    app.add_grid_line(DVec2::new(-1.0, 2.0), DVec2::new(7.0, 2.0)).unwrap();
    let _ = app.update(Message::Browser(BrowserMessage::Grid(0)));
    assert_eq!(app.picked_modelled_grid(), Some(0));
    // every wall is selected by the row of the walls
    for x in [1.0, 3.0] {
        let form = bim_core::element::PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 };
        app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    }
    let _ = app.update(Message::Browser(BrowserMessage::Class("IfcWall")));
    assert_eq!(app.selected_modelled().len(), 2);
    assert_eq!(app.picked_grid, None, "the grid line is let go");
}
