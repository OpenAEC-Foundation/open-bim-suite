#![allow(unused_imports, dead_code)]
use suite_app::app::common::structural::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::explode::ExplodeIndex;
use crate::structural::display::{Marks, StructuralDisplay};
use crate::structural::pick::{best, HoverGrid, Hit, Lod, Scene, View};
use crate::viewport::camera::Camera;
use glam::{Mat4, Vec2, Vec3};
use iced::Task;
use std::sync::Arc;
use web_time::{Duration, Instant};

pub mod tests {
    use super::*;
    use crate::app::Message;
    use crate::loaders;
    use crate::viewport::Navigate;
    use std::path::PathBuf;

    fn portal() -> App {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("crates/bim-structural/tests/fixtures/portal_frame.samjson");
        let mut app = App::default();
        app.viewport_size = (800.0, 600.0);
        app.set_model(Arc::new(loaders::load(&path).expect("portal frame")));
        app
    }

    /// Viewport point of display point `p` (model space) as the app draws it now.
    fn screen(app: &App, p: [f32; 3]) -> (f32, f32) {
        let (w, h) = app.viewport_size;
        let c = app.camera.view_proj(w / h) * app.model_matrix() * Vec3::from(p).extend(1.0);
        ((c.x / c.w + 1.0) * 0.5 * w, (1.0 - c.y / c.w) * 0.5 * h)
    }

    /// The camera has rested long enough for the hover.
    fn rest(app: &mut App) {
        app.structural.camera_seen = Some((app.camera, Instant::now() - HOVER_REST * 2));
    }

    /// Hovers (x, y); a grid the hover starts building is built here and handed back, as its task
    /// would.
    fn hover(app: &mut App, x: f32, y: f32) {
        let (w, h) = app.viewport_size;
        let _ = app.update(Message::Navigate(Navigate::Hover { x, y, width: w, height: h }));
        if let Some(key) = app.structural.building.clone() {
            let grid = key.scene().grid();
            let _ = app.update(Message::StructuralGrid(Some(Arc::new((key, grid)))));
        }
    }

    #[test]
    fn clicking_a_node_or_member_selects_it_and_shows_its_properties() {
        let mut app = portal();
        let model = app.model.clone().unwrap();
        let display = model.structural_display.clone().expect("a display");
        // 4 nodes, 3 members
        assert_eq!(display.glyphs.len(), 4);
        assert_eq!(display.items.len(), 7);
        let (w, h) = app.viewport_size;
        // the first node, a few pixels off
        let node = display.items.iter().position(|i| i.kind == bim_structural::ItemKind::Node).unwrap();
        let g = display.items[node].glyphs.0 as usize;
        let (x, y) = screen(&app, display.glyphs[g].pos);
        let _ = app.update(Message::Navigate(Navigate::Pick { x: x + 4.0, y: y - 3.0, width: w, height: h, add: false }));
        assert_eq!(app.structural.selected, vec![display.items[node].element]);
        assert!(app.selected.is_none() && app.selection.is_empty());
        assert_eq!(app.structural.selected_marks.glyphs, vec![(g as u32, 1)]);
        let props = model.element_props(app.structural.selected[0]);
        assert!(props.iter().any(|(k, v)| k == "Class" && v == "Structural node"), "{props:?}");
        // the middle of a member
        let member = display.items.iter().position(|i| i.kind == bim_structural::ItemKind::Member).unwrap();
        let s = display.items[member].segs.0 as usize;
        let seg = display.segs[s];
        let mid = [0, 1, 2].map(|k| 0.5 * (seg.a[k] + seg.b[k]));
        let (x, y) = screen(&app, mid);
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y: y + 2.0, width: w, height: h, add: false }));
        assert_eq!(app.structural.selected, vec![display.items[member].element]);
        assert_eq!(app.structural.selected_marks.segs, vec![display.items[member].segs]);
        assert!(app.selection_bounds().is_some(), "zoom to selection frames it");
        // empty space clears it; so does Esc
        let _ = app.update(Message::Navigate(Navigate::Pick { x: 2.0, y: 2.0, width: w, height: h, add: false }));
        assert!(app.structural.selected.is_empty() && app.structural.selected_marks.is_empty());
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
        assert!(!app.structural.selected.is_empty());
        let _ = app.update(Message::Escape);
        assert!(app.structural.selected.is_empty());
        // Ctrl-click adds a node to the member, and again removes it
        let (nx, ny) = screen(&app, display.glyphs[g].pos);
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
        let _ = app.update(Message::Navigate(Navigate::Pick { x: nx, y: ny, width: w, height: h, add: true }));
        assert_eq!(app.structural.selected, vec![display.items[member].element, display.items[node].element]);
        assert_eq!(app.structural.selected_marks.glyphs, vec![(g as u32, 1)]);
        let _ = app.update(Message::Navigate(Navigate::Pick { x: nx, y: ny, width: w, height: h, add: true }));
        assert_eq!(app.structural.selected, vec![display.items[member].element]);
        // Ctrl-click on empty space keeps it; a plain click there clears it
        let _ = app.update(Message::Navigate(Navigate::Pick { x: 2.0, y: 2.0, width: w, height: h, add: true }));
        assert_eq!(app.structural.selected.len(), 1);
        let _ = app.update(Message::Navigate(Navigate::Pick { x: 2.0, y: 2.0, width: w, height: h, add: false }));
        assert!(app.structural.selected.is_empty());
    }

    #[test]
    fn a_node_is_picked_with_the_section_box_on_and_not_when_cut_away() {
        let mut app = portal();
        let model = app.model.clone().unwrap();
        let display = model.structural_display.clone().unwrap();
        let (w, h) = app.viewport_size;
        // the highest node, and a box round the model's lower half
        let top = (0..display.glyphs.len()).max_by(|&a, &b| display.glyphs[a].pos[2].total_cmp(&display.glyphs[b].pos[2])).unwrap();
        let low = (0..display.glyphs.len()).min_by(|&a, &b| display.glyphs[a].pos[2].total_cmp(&display.glyphs[b].pos[2])).unwrap();
        let mut b = crate::section::SectionBox::around(&app.world_bounds().unwrap());
        b.max.z = 0.5 * (b.min.z + b.max.z);
        app.section = Some(b);
        app.section_on = true;
        let (x, y) = screen(&app, display.glyphs[low].pos);
        let _ = app.update(Message::Navigate(Navigate::Pick { x: x + 5.0, y, width: w, height: h, add: false }));
        let item = display.glyph_item[low] as usize;
        assert_eq!(app.structural.selected, vec![display.items[item].element], "a node within 8 px inside the box");
        let (x, y) = screen(&app, display.glyphs[top].pos);
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
        let top_element = display.items[display.glyph_item[top] as usize].element;
        assert!(!app.structural.selected.contains(&top_element), "cut away");
    }

    #[test]
    fn hovering_highlights_once_the_camera_rests() {
        let mut app = portal();
        assert!(app.structural_hover_on());
        let model = app.model.clone().unwrap();
        let display = model.structural_display.clone().unwrap();
        let (x, y) = screen(&app, display.glyphs[0].pos);
        // the camera moved just now: no hover yet, and no grid started
        app.structural.camera_seen = Some((app.camera, Instant::now()));
        hover(&mut app, x, y);
        assert_eq!(app.structural.hovered, None);
        assert!(app.structural.grid.is_none());
        // at rest: the grid is built off the UI thread, then the cursor is looked up again
        rest(&mut app);
        let (w, h) = app.viewport_size;
        let _ = app.hover_structural(x, y, w, h);
        assert_eq!(app.structural.hovered, None, "waiting for the grid");
        let key = app.structural.building.clone().expect("a grid being built");
        // another hover meanwhile starts no second build
        let _ = app.hover_structural(x + 1.0, y, w, h);
        assert_eq!(app.structural.building.as_ref(), Some(&key));
        let grid = key.scene().grid();
        let _ = app.update(Message::StructuralGrid(Some(Arc::new((key, grid)))));
        let node = display.items[display.glyph_item[0] as usize].element;
        assert_eq!(app.structural.hovered, Some(node));
        assert_eq!(app.structural.hovered_marks.glyphs, vec![(0, 1)]);
        let _ = app.update(Message::Navigate(Navigate::HoverOff));
        assert_eq!(app.structural.hovered, None);
    }

    /// The hover goes as soon as the camera moves or a measure tool starts; a grid built for other
    /// offsets of the exploded view (another vector, even at the same address) is not used.
    #[test]
    fn the_hover_goes_when_the_camera_moves_or_measuring_starts() {
        let mut app = portal();
        let display = app.model.as_ref().unwrap().structural_display.clone().unwrap();
        let (x, y) = screen(&app, display.glyphs[0].pos);
        rest(&mut app);
        hover(&mut app, x, y);
        assert!(app.structural.hovered.is_some());
        let _ = app.update(Message::Navigate(Navigate::Orbit { dx: 6.0, dy: 0.0 }));
        assert_eq!(app.structural.hovered, None, "the camera moved");
        assert!(app.structural.grid.is_none());
        let (x, y) = screen(&app, display.glyphs[0].pos);
        rest(&mut app);
        hover(&mut app, x, y);
        assert!(app.structural.hovered.is_some());
        // another units state (offsets of the exploded view, flags): the grid is stale
        let (w, h) = app.viewport_size;
        let key = app.structural_key(w, h).unwrap();
        assert!(app.structural.grid_for(&key).is_some());
        app.units = Arc::new((*app.units).clone());
        let key = app.structural_key(w, h).unwrap();
        assert!(app.structural.grid_for(&key).is_none());
        hover(&mut app, x, y);
        assert!(app.structural.hovered.is_some());
        let _ = app.update(Message::Measure(crate::measure::Tool::Distance));
        assert_eq!(app.structural.hovered, None, "measuring");
    }

    /// Hide and Isolate (the ribbon, H and I, the right-click menu) take a node picked by a click
    /// too, though it is selected apart from `App::sel`.
    #[test]
    fn hide_and_isolate_take_a_clicked_node() {
        let mut app = portal();
        let display = app.model.as_ref().unwrap().structural_display.clone().unwrap();
        let (w, h) = app.viewport_size;
        let g = 0;
        let node = display.items[display.glyph_item[g] as usize].element;
        let unit = app.explode_index.as_ref().unwrap().structural_unit(node).unwrap() as usize;
        let hidden = |app: &App| app.units[unit][3] as u8 & crate::units::UNIT_HIDDEN != 0;
        let (x, y) = screen(&app, display.glyphs[g].pos);
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
        assert_eq!(app.structural.selected, vec![node]);
        let _ = app.update(Message::HideSelection);
        assert!(hidden(&app));
        assert!(app.structural.selected.is_empty(), "what is hidden is not selected");
        let _ = app.update(Message::ShowAllElements);
        let _ = app.update(Message::Navigate(Navigate::Pick { x, y, width: w, height: h, add: false }));
        let _ = app.update(Message::IsolateSelection);
        assert!(!hidden(&app));
        // the other three nodes and the three members
        assert_eq!(app.hidden.len(), 6);
    }

    /// Hiding a node through the selection (as box select and Hide do) leaves it undrawn and
    /// unpicked; showing all brings it back.
    #[test]
    fn hidden_units_are_not_picked() {
        let mut app = portal();
        let display = app.model.as_ref().unwrap().structural_display.clone().unwrap();
        let (w, h) = app.viewport_size;
        let g = 0;
        let node = display.items[display.glyph_item[g] as usize].element;
        let (x, y) = screen(&app, display.glyphs[g].pos);
        assert_eq!(app.pick_structural(x, y, w, h, None).map(|h| h.element), Some(node));
        app.sel.extend([crate::selection::Pickable::Element(node)]);
        app.selection_changed();
        let unit = app.explode_index.as_ref().unwrap().structural_unit(node).unwrap() as usize;
        assert_eq!(app.units[unit][3] as u8 & crate::units::UNIT_SELECTED, crate::units::UNIT_SELECTED, "drawn selected");
        let _ = app.update(Message::HideSelection);
        assert_eq!(app.units[unit][3] as u8 & crate::units::UNIT_HIDDEN, crate::units::UNIT_HIDDEN);
        assert_ne!(app.pick_structural(x, y, w, h, None).map(|h| h.element), Some(node), "hidden");
        rest(&mut app);
        hover(&mut app, x, y);
        assert_ne!(app.structural.hovered, Some(node));
        let _ = app.update(Message::ShowAllElements);
        assert_eq!(app.pick_structural(x, y, w, h, None).map(|h| h.element), Some(node));
    }

    fn node(id: u64, p: Vec3) -> bim_structural::Node {
        bim_structural::Node {
            id: bim_structural::sam_id(bim_structural::IdKind::Node, id),
            number: id.to_string(),
            p: p.as_dvec3(),
            frame: None,
            support: None,
            origin: bim_structural::NodeOrigin::Analytical,
        }
    }

    /// A node behind a triangle no longer wins over a member in front of it: what a triangle hides
    /// is dropped before a node is preferred.
    #[test]
    fn an_occluded_node_does_not_hide_a_visible_member() {
        use bim_structural::{frame, sam_id, AnalysisModel, Curve, IdKind, Insertion, Member, MemberKind, Orientation, SourceInfo};
        let mut camera = Camera::default();
        camera.set_preset(crate::viewport::camera::ViewPreset::Front);
        camera.target = Vec3::new(0.0, 0.0, 10.0);
        camera.distance = 20.0;
        let eye = camera.eye();
        let forward = (camera.target - eye).normalize();
        let side = forward.cross(Vec3::Z).normalize();
        // a lone node at the target, and a member across the view halfway to the eye
        let (a, b) = (camera.target - forward * 10.0 + side * 3.0, camera.target - forward * 10.0 - side * 3.0);
        let mut doc = AnalysisModel::new(1, "Occlusion", SourceInfo::default());
        doc.nodes = vec![node(1, camera.target), node(2, a), node(3, b)];
        doc.members.push(Member {
            id: sam_id(IdKind::Member, 1),
            number: "1".into(),
            kind: MemberKind::Beam,
            nodes: vec![doc.nodes[1].id, doc.nodes[2].id],
            geometry: Curve::Line,
            z_ref: frame::default_z_ref((b - a).as_dvec3()),
            orientation: Orientation::Default,
            section: None,
            section_rotation: 0.0,
            insertion: Insertion::default(),
            releases: [None, None],
            material: None,
            links: Vec::new(),
        });
        doc.rebuild_index();
        let mut model = crate::model::Model::new("occlusion".into(), "test", Vec::new());
        model.set_structural(vec![crate::structural::StructuralPart::new(0, Arc::new(doc))]);
        let mut app = App::default();
        app.viewport_size = (800.0, 600.0);
        app.set_model(Arc::new(model));
        app.camera = camera;
        let display = app.model.as_ref().unwrap().structural_display.clone().unwrap();
        assert_eq!(display.glyphs.iter().find(|g| g.param[0] == 0.0).map(|g| g.pos), Some(camera.target.to_array()), "no origin shift");
        let (cx, cy) = screen(&app, camera.target.to_array());
        let (x, y) = (cx, cy + 2.0);
        // nothing in front: the node wins
        let hit = app.pick_structural(x, y, 800.0, 600.0, None).expect("a hit");
        assert!(hit.node, "{hit:?}");
        // a triangle between the member and the node: the member
        let wall = camera.target - forward * 5.0;
        let hit = app.pick_structural(x, y, 800.0, 600.0, Some(wall)).expect("the member in front of the wall");
        assert!(!hit.node, "{hit:?}");
        // a triangle in front of both: nothing
        assert!(app.pick_structural(x, y, 800.0, 600.0, Some(camera.target - forward * 15.0)).is_none());
    }

}
