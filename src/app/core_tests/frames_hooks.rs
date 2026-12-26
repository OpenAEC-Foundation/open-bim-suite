//! The Frames tab and taking frames over: these need the hooks and `update` of the top layer.
#![allow(dead_code)]
use suite_app::app::common::frames::*;
use crate::app::{App, Message as AppMessage, SideTab, Status};
use crate::model::Model;
use crate::selection::Pickable;
use std::sync::Arc;
use suite_domain::scene::frame_filter::FrameKind;

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::Layer;

    /// A box along x of `size` (width, depth, height) with its lower corner at `at`.
    fn boxed(layer: &mut Layer, id: u64, at: [f32; 3], size: [f32; 3], class: &str) {
        let base = layer.vertex_count() as u32;
        let first = layer.indices.len() as u32;
        for i in 0..8u32 {
            layer.positions.extend([at[0] + size[0] * (i & 1) as f32, at[1] + size[1] * ((i >> 1) & 1) as f32, at[2] + size[2] * ((i >> 2) & 1) as f32]);
        }
        const QUADS: [[u32; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        for q in QUADS {
            layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i| base + i));
        }
        layer.elements.push((id, first, 36));
        layer.props.push((id, serde_json::json!({"IfcType": class, "Name": format!("{class} {id}")}).to_string()));
    }

    fn building() -> Arc<Model> {
        let mut layer = Layer { name: "Building".into(), ..Layer::default() };
        boxed(&mut layer, 1, [1.0, 0.0, 0.9], [1.2, 0.1, 1.5], "IfcWindow");
        boxed(&mut layer, 2, [4.0, 0.0, 0.9], [2.4, 0.1, 1.5], "IfcWindow");
        boxed(&mut layer, 3, [8.0, 0.0, 0.0], [0.93, 0.1, 2.315], "IfcDoor");
        boxed(&mut layer, 4, [0.0, 0.1, 0.0], [10.0, 0.3, 3.0], "IfcWall");
        Arc::new(Model::new("building.ifc".into(), "IFC", vec![layer]))
    }

    fn selected(app: &App) -> Vec<u64> {
        app.sel.items().iter().filter_map(|i| if let Pickable::Element(id) = i { Some(*id) } else { None }).collect()
    }

    #[test]
    fn selects_the_frames_and_leaves_the_wall() {
        let mut app = App::default();
        app.set_model(building());
        app.select_frames();
        assert_eq!(selected(&app), [1, 2, 3]);
    }

    #[test]
    fn takes_every_frame_over_as_a_model_of_its_own_and_not_twice() {
        let mut app = App::default();
        app.set_model(building());
        app.take_frames_over();
        assert_eq!(app.models.len(), 2);
        let frames = app.models[1].model.clone();
        assert_eq!(frames.format, FRAMES);
        assert_eq!(frames.layers[0].elements.len(), 3);
        let window = frames.frame_candidate(1, None).unwrap();
        assert!((window.width - 1.2).abs() < 1e-4 && (window.height - 1.5).abs() < 1e-4, "{window:?}");
        assert_eq!(selected(&app).len(), 3, "the new frames are selected");
        // the frames model is not a source of frames itself
        app.sel.clear();
        app.select_frames();
        assert_eq!(selected(&app).len(), 3);
    }

    #[test]
    fn takes_only_the_selected_frames_over() {
        let mut app = App::default();
        app.set_model(building());
        app.sel.extend([Pickable::Element(3), Pickable::Element(4)]);
        app.take_frames_over();
        let frames = app.models[1].model.clone();
        assert_eq!(frames.layers[0].elements.len(), 1, "the door; a wall is no frame");
        let door = frames.frame_candidate(3, None).unwrap();
        assert!((door.width - 0.93).abs() < 1e-4, "{door:?}");
    }

    #[test]
    fn the_tab_counts_what_its_filter_finds_as_it_is_typed() {
        let mut app = App::default();
        app.set_model(building());
        let _ = app.update(AppMessage::SideTab(SideTab::Frames));
        assert_eq!(app.frames.found, Some(3));
        let _ = app.update(AppMessage::Frames(Message::Kind(FrameKind::Door, false)));
        assert_eq!(app.frames.found, Some(2));
        // sizes are typed in millimetres, with a comma or a point
        let _ = app.update(AppMessage::Frames(Message::Typed(Field::WidthFrom, "2000,5".into())));
        assert_eq!(app.frames.found, Some(1));
        let _ = app.update(AppMessage::Frames(Message::Typed(Field::Name, "*window 1".into())));
        assert_eq!(app.frames.found, Some(0));
        let _ = app.update(AppMessage::Frames(Message::Typed(Field::WidthFrom, "wide".into())));
        assert_eq!(app.frames.found, Some(1), "a size that is no number asks nothing");
    }

    #[test]
    fn the_tab_selects_and_takes_over_what_its_filter_finds() {
        let mut app = App::default();
        app.set_model(building());
        let _ = app.update(AppMessage::Frames(Message::Kind(FrameKind::Door, false)));
        let _ = app.update(AppMessage::Frames(Message::Select));
        assert_eq!(selected(&app), [1, 2]);
        assert_eq!(app.side_tab, SideTab::Frames);
        // the wall alone is selected: no frame of the filter, so all the filter finds are taken
        app.sel.clear();
        app.sel.extend([Pickable::Element(4)]);
        let _ = app.update(AppMessage::Frames(Message::TakeOver));
        assert_eq!(app.models[1].model.layers[0].elements.len(), 2);
        assert_eq!(app.frames.found, Some(2), "the frames taken over are not counted as frames to take");
    }

    #[test]
    fn says_so_when_there_is_nothing_to_take_over() {
        let mut app = App::default();
        let mut layer = Layer { name: "Walls".into(), ..Layer::default() };
        boxed(&mut layer, 4, [0.0, 0.0, 0.0], [10.0, 0.3, 3.0], "IfcWall");
        app.set_model(Arc::new(Model::new("walls.ifc".into(), "IFC", vec![layer])));
        app.take_frames_over();
        assert!(app.models.len() <= 1);
        assert!(matches!(app.status, Status::Error(_)));
    }
}
