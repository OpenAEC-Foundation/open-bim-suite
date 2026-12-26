#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::ModelTool;
use crate::app::{App};




use crate::product::Product;

use crate::shell::{Msg, Studio};

use iced::keyboard::{key::Named, Key, Modifiers};

use openaec_ui::keyboard::KeyPress;

/// The Studio in the Modeller with a new model.
pub fn modelling_studio() -> Studio {
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    studio.app.new_model("Level 0");
    studio
}

pub fn press_with(studio: &mut Studio, key: &str, modifiers: Modifiers) {
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Character(key.into()), modifiers }));
}

pub fn press(studio: &mut Studio, key: &str) {
    press_with(studio, key, Modifiers::empty());
}

pub fn escape(studio: &mut Studio) {
    let _ = studio.update(Msg::Key(KeyPress { key: Key::Named(Named::Escape), modifiers: Modifiers::empty() }));
}

#[test]
fn letters_start_the_modellers_tools() {
    let mut studio = modelling_studio();
    press(&mut studio, "w");
    press(&mut studio, "a");
    assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall));
    press(&mut studio, "c");
    press(&mut studio, "l");
    assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Linear(bim_core::LinearKind::Column)));
    // a letter that waits does what it does alone once its time is up
    press(&mut studio, "d");
    assert!(studio.keys.pending().is_some());
    studio.expire_keys(web_time::Instant::now() + web_time::Duration::from_secs(1));
    assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Door));
    press(&mut studio, "s");
    assert!(studio.app.modeller.tool.is_none(), "s selects");
}

#[test]
fn cs_starts_the_tool_of_the_element_selected_with_its_sizes_and_gr_the_grid_tool() {
    let mut studio = modelling_studio();
    let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::ZERO, end: glam::DVec2::new(4.0, 0.0), base: 0.0, height: 2.4 };
    let wall = studio.app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.35, openings: Vec::new(), build_up: None })).unwrap();
    // nothing selected: CS does nothing
    press(&mut studio, "c");
    press(&mut studio, "s");
    assert!(studio.app.modeller.tool.is_none());
    studio.app.select_modelled(wall);
    press(&mut studio, "c");
    press(&mut studio, "s");
    assert_eq!(studio.app.modeller.tool.map(|t| t.0), Some(ModelTool::Wall));
    let s = studio.app.modeller.placement.of(ModelTool::Wall);
    assert_eq!((s.width, s.height), (0.35, Some(2.4)), "the next wall is as thick and as high");
    // GR with the wall selected: G grabs it, R lets it go where it was and starts the grid
    escape(&mut studio);
    studio.app.select_modelled(wall);
    let before = studio.app.modeller.model.get(wall).cloned();
    press(&mut studio, "g");
    assert!(studio.app.modeller.grab.is_some());
    press(&mut studio, "r");
    assert!(studio.app.modeller.grab.is_none() && studio.app.modeller.grid_tool);
    assert_eq!(studio.app.modeller.model.get(wall).cloned(), before);
}

#[test]
fn the_viewer_keeps_its_keys_and_ctrl_its_shortcuts() {
    let mut studio = modelling_studio();
    studio.set_product(Product::Viewer);
    press(&mut studio, "i");
    assert!(!studio.app.modeller.grid_tool, "i is no key of the Viewer");
    studio.set_product(Product::Modeller);
    // Ctrl or Alt with a letter is not a Modeller key
    press_with(&mut studio, "i", Modifiers::CTRL);
    press_with(&mut studio, "i", Modifiers::ALT);
    assert!(!studio.app.modeller.grid_tool);
    assert!(studio.app.modeller.tool.is_none());
}

#[test]
fn the_apps_own_letters_still_work_in_the_modeller() {
    let mut studio = modelling_studio();
    studio.app.camera.ortho = true;
    // p: perspective, a shortcut of the app, after the Modeller waited for pl (a polyline)
    press(&mut studio, "p");
    assert!(studio.app.camera.ortho, "it waits for the l");
    studio.expire_keys(web_time::Instant::now() + web_time::Duration::from_secs(1));
    assert!(!studio.app.camera.ortho);
    // f: fit, after the Modeller waited for fl (a wall to fit to)
    let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::ZERO, end: glam::DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
    studio.app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    studio.app.camera.distance = 1.0e6;
    press(&mut studio, "f");
    studio.expire_keys(web_time::Instant::now() + web_time::Duration::from_secs(1));
    assert!(studio.app.camera.distance < 1.0e6, "fitted");
}

#[test]
fn in_edit_mode_letters_start_no_tool_and_select_leaves_it() {
    let mut studio = modelling_studio();
    let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::ZERO, end: glam::DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
    let wall = studio.app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    studio.app.select_modelled(wall);
    studio.app.open_edit_mode(wall);
    assert!(studio.app.modeller.edit.is_some());
    press(&mut studio, "w");
    press(&mut studio, "a");
    assert!(studio.app.modeller.tool.is_none(), "no Wall tool while editing");
    let _ = studio.update(Msg::App(crate::app::Message::SelectTool));
    assert!(studio.app.modeller.edit.is_none() && studio.app.selecting(), "Select leaves edit mode");
}

#[test]
fn digits_are_a_distance_only_while_a_point_is_grabbed() {
    let mut studio = modelling_studio();
    let form = bim_core::element::PlanarForm::Wall { start: glam::DVec2::ZERO, end: glam::DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
    let wall = studio.app.add_element("Wall", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    // no grab: 1 is the camera's view from the top
    let yaw = studio.app.camera.yaw;
    studio.app.camera.pitch = 0.3;
    press(&mut studio, "1");
    assert!(studio.app.typed_distance().is_none());
    assert!(studio.app.anim.is_some() || studio.app.camera.pitch != 0.3 || studio.app.camera.yaw != yaw, "the view turns");
    // a point grabbed in edit mode: digits type its distance
    studio.app.select_modelled(wall);
    studio.app.open_edit_mode(wall);
    let _ = studio.update(Msg::App(crate::app::Message::Edit(suite_modeller::edit::EditEvent::Press { index: 1, add: false })));
    let _ = studio.update(Msg::App(crate::app::Message::Edit(suite_modeller::edit::EditEvent::Release)));
    press(&mut studio, "g");
    press(&mut studio, "x");
    press(&mut studio, "1");
    press(&mut studio, ",");
    press(&mut studio, "5");
    assert_eq!(studio.app.typed_distance(), Some("1,5"));
}

#[test]
fn esc_drops_a_pending_letter_only() {
    let mut studio = modelling_studio();
    press(&mut studio, "w");
    press(&mut studio, "m");
    assert_eq!(studio.keys.pending(), Some('m'));
    escape(&mut studio);
    assert_eq!(studio.keys.pending(), None);
    assert!(studio.app.modeller.tool.is_some(), "the Wall tool stays on");
}

#[test]
fn a_command_of_the_modeller_does_not_go_on_in_another_product() {
    use crate::app::Message;
    let mut studio = modelling_studio();
    let column = bim_core::Shape::Linear(bim_core::LinearDef { start: glam::DVec3::ZERO, end: glam::DVec3::Z * 3.0, profile: bim_core::ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
    let column = studio.app.add_element("Column", None, column).unwrap();
    for message in [Message::GridTool, Message::Transform(suite_modeller::transform::TransformKind::Move), Message::NoteTool(true)] {
        // (a move is of what is selected)
        studio.app.select_modelled(column);
        let _ = studio.app.update(message.clone());
        assert!(studio.app.commands_on().contains(&true), "{message:?}");
        studio.set_product(Product::Collaborator);
        assert!(!studio.app.commands_on().contains(&true));
        studio.set_product(Product::Modeller);
    }
}
