//! The panes at the left and the right: what they offer instead of a bar over the drawing, that
//! every control in them has a name and that the settings for reading reach them.

use super::*;
use crate::app::{ExplorerTab, SideTab};
use crate::model::{Layer, Model};
use std::sync::Arc;

/// The app in the Modeller with the demo building.
fn building() -> Studio {
    let mut app = App::default();
    app.add_demo_building();
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio
}

/// The app with one triangle of a file, picked.
fn triangle() -> Studio {
    let layer = Layer { name: "Walls".into(), positions: vec![0., 0., 0., 4., 0., 0., 0., 4., 0.], indices: vec![0, 1, 2], ..Default::default() };
    let mut app = App::default();
    app.set_model(Arc::new(Model::new("triangle.obj".into(), "OBJ", vec![layer])));
    let mut studio = Studio::new(app);
    studio.set_product(Product::Modeller);
    studio.app.click(Some(crate::selection::Pickable::Layer(0)), false);
    studio
}

fn offers(studio: &Studio, name: &str) -> bool {
    accessibility(studio).summary().iter().any(|line| line == name)
}

/// The controls that lie over the view itself.
fn over_the_view(studio: &Studio) -> Vec<String> {
    let mut element = studio.app.viewport_view(palette(studio.look()), studio.l());
    let mut tree = Tree::new(&element);
    let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(fonts::BODY, iced::Pixels(12.0)));
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &layout::Limits::new(iced::Size::ZERO, iced::Size::new(900.0, 700.0)));
    let mut found = Collect::default();
    element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut found);
    found.summary()
}

/// The tools of a sketch are on the ribbon or, while another of its tabs shows, in the right pane:
/// never both, and never over the drawing.
#[test]
fn the_right_pane_has_the_sketch_tools_where_the_ribbon_does_not_show_them() {
    let mut studio = building();
    let _ = studio.update(studio.command("model.roof").message);
    let tool = "ToggleButton: Rectangle (RC)";
    let finish = "Button: Finish sketch";
    assert_eq!(studio.ribbon_page(), RibbonPage::Sketch);
    assert!(!offers(&studio, tool), "the ribbon has them");
    // (not the Draw tab: its own rectangle, which draws no model, has the same name and keys)
    let project = studio.ribbon_pages().iter().position(|p| *p == RibbonPage::Project).unwrap();
    let _ = studio.update(Msg::RibbonTab(project));
    assert_eq!(studio.ribbon_page(), RibbonPage::Project);
    assert!(offers(&studio, tool) && offers(&studio, finish) && offers(&studio, "Button: Cancel sketch"));
    let over = over_the_view(&studio);
    assert!(!over.iter().any(|name| name == tool || name == finish), "{over:?}");
    // a press does what the ribbon's button does, and the pane shows the tool that is on
    let _ = studio.app.update(Message::SketchTool(suite_modeller::sketch::SketchTool::Rectangle));
    let on: Vec<Option<bool>> = accessibility(&studio).nodes.iter().filter(|f| f.node.name == "Rectangle (RC)").map(|f| f.node.state.checked).collect();
    assert_eq!(on, [Some(true)]);
    let _ = studio.app.update(Message::SketchCancel);
    assert!(!offers(&studio, finish), "gone with the sketch");
}

/// The mesh modes, the move and the two ends stand in the right pane while a mesh is edited.
#[test]
fn the_right_pane_has_the_mesh_modes_while_a_mesh_is_edited() {
    let mut studio = triangle();
    assert!(!offers(&studio, "ToggleButton: Edge (2)"));
    let _ = studio.app.update(Message::EditProfile);
    for name in ["ToggleButton: Vertex (1)", "ToggleButton: Edge (2)", "ToggleButton: Face (3)", "Button: Move (MV)", "Button: Finish (Tab)", "Button: Cancel"] {
        assert!(offers(&studio, name), "{name}: {:?}", accessibility(&studio).summary());
    }
    let over = over_the_view(&studio);
    assert!(!over.iter().any(|name| name.contains("Edge (2)")), "{over:?}");
    let _ = studio.app.update(Message::EditKey('2'));
    let on = |studio: &Studio, name: &str| accessibility(studio).nodes.iter().find(|f| f.node.name == name).and_then(|f| f.node.state.checked);
    assert_eq!((on(&studio, "Vertex (1)"), on(&studio, "Edge (2)")), (Some(false), Some(true)));
}

/// The button that fits a sheet is in the right pane, not on the sheet.
#[test]
fn a_sheet_is_fitted_from_the_right_pane() {
    let mut studio = building();
    assert!(!offers(&studio, "Button: Fit sheet"));
    let _ = studio.app.update(Message::NewSheet("Sheet"));
    assert!(offers(&studio, "Button: Fit sheet"));
    let over = over_the_view(&studio);
    assert!(!over.iter().any(|name| name.contains("Fit sheet")), "{over:?}");
}

/// The states of the panes that a screen reader has to get through.
fn states() -> Vec<(&'static str, Studio)> {
    let mut all = Vec::new();
    let tabs = [("model", ExplorerTab::Model), ("elements", ExplorerTab::Elements), ("levels", ExplorerTab::Levels), ("views", ExplorerTab::Views), ("project", ExplorerTab::Project)];
    for (name, tab) in tabs {
        let mut studio = building();
        let _ = studio.app.update(Message::ExplorerTab(tab));
        all.push((name, studio));
    }
    let mut studio = building();
    let _ = studio.app.update(Message::SideTab(SideTab::Layers));
    all.push(("layers", studio));
    let mut studio = building();
    let floor = studio.app.modeller.model.iter().find(|e| e.class() == "IfcSlab").map(|e| e.id).expect("a floor");
    studio.app.select_modelled(floor);
    all.push(("a floor", studio));
    let mut studio = building();
    let _ = studio.app.update(Message::NewSheet("Sheet"));
    all.push(("a sheet", studio));
    let mut studio = building();
    let _ = studio.app.update(Message::ToggleSection);
    let _ = studio.app.update(Message::ToggleExplode);
    all.push(("section and explode", studio));
    let mut studio = building();
    let level = Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
    let _ = studio.app.update(Message::NewPlan(level));
    all.push(("a plan", studio));
    let mut studio = triangle();
    let _ = studio.app.update(Message::PickModel(0));
    all.push(("a model", studio));
    all
}

/// No control of the panes is without a name for a screen reader.
#[test]
fn every_control_of_the_panes_has_a_name() {
    for (what, studio) in states() {
        let found = accessibility(&studio);
        assert!(found.unnamed.is_empty(), "{what}: controls without a name at {:?}\n{:#?}", found.unnamed, found.summary());
    }
}

/// Large text and high contrast reach the rows of the panes: a row grows with its words, and its
/// names stay.
#[test]
fn the_text_size_reaches_the_rows_of_the_panes() {
    let height = |studio: &Studio, name: &str| accessibility(studio).nodes.iter().find(|f| f.node.name == name).map(|f| f.bounds.height);
    for (name, row) in [("layers", "IfcWall"), ("views", "3D VIEWS"), ("project", "FLOOR PLANS")] {
        let (_, mut studio) = states().into_iter().find(|(what, _)| *what == name).unwrap();
        let row = accessibility(&studio).summary().into_iter().find(|line| line.contains(row)).unwrap_or_else(|| panic!("{name}: no {row}: {:?}", accessibility(&studio).summary()));
        let row = row.split_once(": ").unwrap().1.to_string();
        let usual = height(&studio, &row).unwrap();
        let _ = studio.update(Msg::TextSize(TextSize::Large));
        let large = height(&studio, &row).unwrap();
        assert!(large > usual, "{name}, {row}: {usual} → {large}");
    }
}

/// The buttons that still take their style from the palette follow the design system, so they have
/// their line in high contrast, and what lies over the model is not seen through.
#[test]
fn high_contrast_reaches_the_buttons_of_the_palette() {
    use iced::widget::button::Status;
    let mut studio = building();
    let line = |studio: &Studio, on: bool| palette(studio.look()).ribbon_button(on, Status::Active).border;
    let usual = line(&studio, true);
    let _ = studio.update(Msg::Theme(ThemeId::HighContrastDark));
    assert_eq!(studio.look().theme, ThemeId::HighContrastDark);
    let p = palette(studio.look());
    let now = line(&studio, true);
    assert!(now.width >= 1.0 && now != usual, "{now:?}");
    assert!(matches!(p.overlay().background, Some(iced::Background::Color(c)) if c.a == 1.0));
}
