use suite_app::app::common::views::*;
use crate::app::{App, Message};
use crate::document::{PlanKind, SectionKind};
use crate::section::SectionBox;
use crate::viewport::camera::Camera;
use std::sync::Arc;

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::ExplorerTab;
    use crate::model::{Layer, Model};
    use crate::viewport::camera::ViewPreset;
    use std::path::PathBuf;

    fn simulator(app: &App) -> iced_test::Simulator<'_, Message> {
        crate::app::test_ui(app, iced::Size::new(1400.0, 900.0))
    }

    /// A tower of 4 x 4 x 6 m with levels at 0 and 3.
    fn tower() -> Arc<Model> {
        let positions = vec![0.,0.,0., 4.,0.,0., 4.,4.,0., 0.,4.,0., 0.,0.,6., 4.,0.,6., 4.,4.,6., 0.,4.,6.];
        let indices = vec![0,2,1, 0,3,2, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let layer = Layer { name: "Walls".into(), positions, indices, ..Layer::default() };
        let mut model = Model::new(PathBuf::from("tower.rvt"), "Revit", vec![layer]);
        model.project.levels = vec![("00 ground".into(), 0.0), ("01 first".into(), 3.0)];
        Arc::new(model)
    }

    fn click(app: &mut App, label: &str) {
        let mut ui = simulator(app);
        ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
        let messages: Vec<Message> = ui.into_messages().collect();
        for m in messages {
            let _ = app.update(m);
        }
    }

    #[test]
    fn a_view_of_the_file_shows_with_the_shadows_it_has_there() {
        use crate::model::{SavedView, ViewKind};
        let view = |name: &str, shadows| SavedView { name: name.into(), kind: ViewKind::ThreeD, camera: None, clip: None, plan: None, level: None, folder: Vec::new(), style: None, shadows, drawing: None };
        let mut model = Arc::unwrap_or_clone(tower());
        model.views = vec![view("With", Some(true)), view("Not said", None), view("Without", Some(false))];
        let mut app = App::default();
        app.set_model(Arc::new(model));
        let mut on = |i: usize| {
            app.apply_view(i);
            app.sun.on
        };
        assert_eq!([on(0), on(1), on(2), on(1)], [true, true, false, false]);
    }

    #[test]
    fn makes_a_floor_plan_of_a_level_and_shows_it_from_above_cut_at_its_height() {
        let mut app = App::default();
        app.set_model(tower());
        click(&mut app, "Views");
        assert_eq!(app.explorer_tab, ExplorerTab::Views);
        assert!(simulator(&app).find("None yet. New makes one of a level.").is_ok());
        // New lists the levels under its kind
        let _ = app.update(Message::PickLevelFor(Some(PlanKind::Floor)));
        assert!(simulator(&app).find("Of level").is_ok());
        click(&mut app, "01 first");
        assert_eq!(app.views_picker, None, "the list closes");
        let plan = app.document.plans().first().expect("a plan").clone();
        assert_eq!(plan.name, "01 first");
        assert_eq!(app.active_plan.as_deref(), Some(plan.path.as_str()));
        // the section box from just under the level to the cut
        assert!(app.section_on);
        let section = app.section.expect("a section box");
        assert!((section.min.z - (3.0 - 0.3)).abs() < 1e-5 && (section.max.z - (3.0 + 1.2)).abs() < 1e-5, "{section:?}");
        // from above, without perspective
        let (_, to, _) = app.anim.expect("the camera turns");
        assert!(to.ortho);
        assert!((to.pitch - ViewPreset::Top.orientation().1).abs() < 1e-3);
        // listed under the floor plans, and shown again from there
        assert!(simulator(&app).find("FLOOR PLANS").is_ok());
        let _ = app.update(Message::SelectTab(0));
        assert!(!app.section_on);
        let _ = app.update(Message::OpenPlan(Arc::from(plan.path.as_str())));
        assert!(app.section_on);
        assert_eq!(app.active_plan.as_deref(), Some(plan.path.as_str()));
    }

    #[test]
    fn a_floor_plan_has_its_own_tab_camera_and_section_and_shares_the_selection() {
        let mut app = App::default();
        app.set_model(tower());
        let model_camera = app.camera;
        let level = Arc::<str>::from(app.document.levels()[1].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        assert_eq!(app.doc_tabs(), [DocTab::Model, DocTab::Plan(0)]);
        assert_eq!(app.active_doc_tab(), 1);
        assert_eq!(app.tab_title(DocTab::Plan(0)), "01 first");
        let plan_camera = app.anim.expect("turning to the plan").1;
        // dragging in a plan moves it, it does not turn
        app.anim = None;
        app.camera = plan_camera;
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Orbit { dx: 40.0, dy: 10.0 }));
        assert_eq!((app.camera.yaw, app.camera.pitch), (plan_camera.yaw, plan_camera.pitch));
        assert_ne!(app.camera.target, plan_camera.target);
        let moved = app.camera;
        // select in the plan: the 3D view has it selected too
        app.click(Some(crate::selection::Pickable::Element(1)), false);
        let _ = app.update(Message::SelectTab(0));
        assert_eq!(app.active_doc_tab(), 0);
        assert_eq!(app.camera, model_camera, "the 3D view's camera comes back");
        assert!(!app.section_on);
        assert_eq!(app.sel.items(), &[crate::selection::Pickable::Element(1)]);
        // and back to the plan as it was left
        let _ = app.update(Message::SelectTab(1));
        assert_eq!(app.camera, moved);
        assert!(app.section_on);
        // closed: the 3D view shows; the plan stays in the document
        let _ = app.update(Message::CloseTab(1));
        assert_eq!(app.doc_tabs(), [DocTab::Model]);
        assert_eq!(app.camera, model_camera);
        assert_eq!(app.active_plan, None);
        assert_eq!(app.document.plans().len(), 1);
        let _ = app.update(Message::CloseTab(0));
        assert_eq!(app.doc_tabs(), [DocTab::Model], "the 3D view stays");
    }

    #[test]
    fn a_3d_view_keeps_what_the_3d_tab_showed_and_how_it_was_left() {
        let mut app = App::default();
        app.set_model(fitted_room());
        // the 3D tab: turned, a section box under the ceiling, the furniture off
        app.anim = None;
        (app.camera.yaw, app.camera.pitch) = (0.7, 0.4);
        let mut b = SectionBox::around(&app.world_bounds().unwrap());
        b.max.z = 2.5;
        (app.section, app.section_on) = (Some(b), true);
        app.switch_layers(&[1], false);
        click(&mut app, "Views");
        assert!(simulator(&app).find("None yet. New keeps what the 3D tab shows.").is_ok());
        let made = app.camera;
        let _ = app.update(Message::NewView3d("3D view"));
        let view = app.document.views_3d().first().expect("a 3D view").clone();
        assert_eq!(view.name, "3D view 1");
        assert_eq!(view.layers, crate::document::LayerSwitches::from([("Furniture and casework".to_string(), false)]));
        assert_eq!(app.active_plan.as_deref(), Some(view.path.as_str()));
        assert_eq!(app.doc_tabs(), [DocTab::Model, DocTab::Plan(0)]);
        assert_eq!(app.tab_title(DocTab::Plan(0)), "3D view 1");
        // its tab shows what the 3D tab showed
        let near = |a: Camera, b: Camera| (a.yaw - b.yaw).abs() < 1e-4 && (a.pitch - b.pitch).abs() < 1e-4 && (a.distance - b.distance).abs() < 1e-3 && a.ortho == b.ortho;
        assert!(near(app.camera, made), "{:?} against {made:?}", app.camera);
        assert!(app.section_on && (app.section.unwrap().max.z - 2.5).abs() < 1e-6);
        assert!(!app.visible[1]);
        assert!(simulator(&app).find("3D VIEWS").is_ok());
        // it is no drawing: it turns, and its section box is there to drag
        assert_eq!(app.shown_view(), None);
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Orbit { dx: 40.0, dy: 10.0 }));
        assert!((app.camera.yaw - made.yaw).abs() > 0.1);
        let turned = app.camera;
        assert_eq!(app.document_now().view_3d(&view.path).unwrap().camera, camera_3d(&turned), "saved as it shows");
        // the 3D tab comes back as it was; the view keeps how it was left
        let _ = app.update(Message::SelectTab(0));
        assert_eq!(app.camera, made);
        assert_eq!(app.document.view_3d(&view.path).unwrap().camera, camera_3d(&turned));
        app.switch_layers(&[1], true);
        let _ = app.update(Message::CloseTab(1));
        let _ = app.update(Message::OpenPlan(Arc::from(view.path.as_str())));
        assert!(near(app.camera, turned), "{:?} against {turned:?}", app.camera);
        assert!(!app.visible[1], "the furniture stays off in the view");
        // removed, its tab closes and the 3D tab shows as it was left
        let _ = app.update(Message::RemoveView3d(Arc::from(view.path.as_str())));
        assert!(app.document.views_3d().is_empty());
        assert_eq!((app.active_plan.as_deref(), app.doc_tabs()), (None, vec![DocTab::Model]));
        assert!(app.visible[1]);
    }

    #[test]
    fn a_3d_view_made_or_removed_is_taken_back_in_one_step() {
        let mut app = App::default();
        app.set_model(fitted_room());
        app.anim = None;
        let _ = app.update(Message::NewView3d("3D view"));
        let path = app.document.views_3d()[0].path.clone();
        let _ = app.update(Message::Navigate(crate::viewport::Navigate::Orbit { dx: 40.0, dy: 10.0 }));
        let turned = camera_3d(&app.camera);
        // made: it goes, with its tab; put again it stands as it was turned
        let _ = app.update(Message::Undo);
        assert!(app.document.views_3d().is_empty());
        assert_eq!(app.doc_tabs(), [DocTab::Model]);
        let _ = app.update(Message::Redo);
        assert_eq!(app.document.view_3d(&path).map(|v| v.camera), Some(turned));
        // removed from between two others: it comes back in its place
        let _ = app.update(Message::NewView3d("3D view"));
        let _ = app.update(Message::NewView3d("3D view"));
        let all: Vec<_> = app.document.views_3d().to_vec();
        let _ = app.update(Message::RemoveView3d(Arc::from(all[1].path.as_str())));
        assert_eq!(app.document.views_3d().len(), 2);
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.views_3d().iter().map(|v| (&v.path, &v.name)).collect::<Vec<_>>(), all.iter().map(|v| (&v.path, &v.name)).collect::<Vec<_>>());
        let _ = app.update(Message::Redo);
        assert!(app.document.view_3d(&all[1].path).is_none());
    }

    /// A press on a view in the list takes it (to drag onto a sheet); let go on it, it opens.
    #[test]
    fn a_view_in_the_list_is_taken_by_a_press_and_opens_with_a_click() {
        let mut app = App::default();
        app.set_model(tower());
        let level = Arc::<str>::from(app.document.levels()[1].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = Arc::<str>::from(app.document.plans()[0].path.as_str());
        let _ = app.update(Message::SelectTab(0));
        click(&mut app, "Views");
        let mut ui = simulator(&app);
        ui.click("01 first").expect("the plan in the list");
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(messages.first(), Some(Message::GrabView(v)) if *v == plan), "{messages:?}");
        assert!(messages.iter().any(|m| matches!(m, Message::ReleaseView(v) if *v == plan)), "{messages:?}");
        for m in messages {
            let _ = app.update(m);
        }
        assert_eq!(app.active_plan.as_deref(), Some(&*plan));
        assert_eq!(app.dragging_view, None);
    }

    /// A room with walls, a cupboard standing on its floor and a lamp under its ceiling, as Revit
    /// categories; levels at 0 and 3 m.
    fn fitted_room() -> Arc<Model> {
        let block = |name: &str, id: u64, lo: [f32; 3], hi: [f32; 3]| {
            let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
            let positions = vec![x0,y0,z0, x1,y0,z0, x1,y1,z0, x0,y1,z0, x0,y0,z1, x1,y0,z1, x1,y1,z1, x0,y1,z1];
            let indices = vec![0,2,1, 0,3,2, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
            Layer { name: name.into(), positions, indices, elements: vec![(id, 0, 36)], ..Layer::default() }
        };
        let layers = vec![
            block("Walls", 10, [0.0, 0.0, 0.0], [8.0, 5.0, 3.0]),
            block("Furniture and casework", 20, [3.0, 2.0, 0.0], [5.0, 3.0, 2.0]),
            block("Lighting fixtures", 30, [1.0, 1.0, 2.6], [1.5, 1.5, 2.9]),
        ];
        let mut model = Model::new(PathBuf::from("room.rvt"), "Revit", layers);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        Arc::new(model)
    }

    /// Whether a drawing has a line within x from..to.
    fn draws(lines: &[crate::drawing::Segment], from: f32, to: f32) -> bool {
        lines.iter().any(|[a, b]| (from..=to).contains(&a[0]) && (from..=to).contains(&b[0]))
    }

    #[test]
    fn a_structural_plan_leaves_out_what_carries_nothing_and_a_ceiling_plan_looks_up() {
        let mut app = App::default();
        app.set_model(fitted_room());
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        // the kinds are listed apart, each with its own New
        click(&mut app, "Views");
        assert!(simulator(&app).find("STRUCTURAL PLANS").is_ok() && simulator(&app).find("CEILING PLANS").is_ok());
        // a structural plan: the walls, not the cupboard or the lamp, in its tab and its drawing
        let _ = app.update(Message::NewPlanOf(level.clone(), PlanKind::Structural, "structure"));
        let plan = app.document.plans()[0].clone();
        assert_eq!((plan.name.as_str(), plan.kind), ("00 (structure)", PlanKind::Structural));
        assert_eq!(app.active_plan.as_deref(), Some(plan.path.as_str()));
        let (walls, cupboard, lamp) = (0, 1, 2);
        assert!(!app.hidden_test()(walls, 0) && app.hidden_test()(cupboard, 0) && app.hidden_test()(lamp, 0));
        assert!(app.hidden.is_empty(), "left out by the kind, not hidden by hand");
        app.cut_view(&plan.path);
        let drawing = app.cuts[plan.path.as_str()].clone();
        assert!(!drawing.segments.is_empty() && !draws(&drawing.below, 3.0, 5.0), "no cupboard");
        assert!(simulator(&app).find("Structural plan").is_ok(), "its kind in the right pane");
        // the 3D view shows them all again
        let _ = app.update(Message::SelectTab(0));
        assert!(!app.hidden_test()(cupboard, 0));
        let _ = app.update(Message::SelectTab(1));
        assert!(app.hidden_test()(cupboard, 0));
        // a ceiling plan: from below, cut at 2.3 m up to the next level, seeing the lamp
        let _ = app.update(Message::NewPlanOf(level, PlanKind::Ceiling, "ceiling"));
        let ceiling = app.document.plans()[1].clone();
        assert_eq!(ceiling.name, "00 (ceiling)");
        assert!(!app.hidden_test()(cupboard, 0), "a ceiling plan leaves nothing out");
        let section = app.section.expect("its range");
        assert!((section.min.z - 2.3).abs() < 1e-5 && (section.max.z - 3.0).abs() < 1e-5, "{section:?}");
        let (_, to, _) = app.anim.expect("the camera turns");
        assert!((to.pitch - ViewPreset::Bottom.orientation().1).abs() < 1e-3, "looking up");
        app.cut_view(&ceiling.path);
        let drawing = app.cuts[ceiling.path.as_str()].clone();
        assert!(draws(&drawing.below, 1.0, 1.5), "the lamp");
        assert!(!draws(&drawing.below, 3.0, 5.0), "no cupboard: it stands under the cut");
    }

    /// The four elevations are listed under Elevations, a section drawn on a sheet under
    /// Sections; the right pane names the kind.
    #[test]
    fn sections_and_elevations_are_listed_apart() {
        let mut app = App::default();
        app.set_model(fitted_room());
        let _ = app.update(Message::MakeElevations(["North elevation", "East elevation", "South elevation", "West elevation"]));
        app.new_section([0.0, 2.5], [8.0, 2.5], "Section");
        let kinds: Vec<(&str, SectionKind)> = app.document.sections().iter().map(|s| (s.name.as_str(), s.kind)).collect();
        assert_eq!(kinds[..2], [("North elevation", SectionKind::Elevation), ("East elevation", SectionKind::Elevation)]);
        assert_eq!(kinds[4], ("Section A", SectionKind::Section));
        click(&mut app, "Views");
        for label in ["SECTIONS", "ELEVATIONS", "Section A", "North elevation"] {
            assert!(simulator(&app).find(label).is_ok(), "{label}");
        }
        // the section shows: its kind in the right pane
        assert_eq!(app.document.view_name(app.active_plan.as_deref().unwrap()), Some("Section A"));
        assert!(simulator(&app).find("Section").is_ok());
        let north = Arc::<str>::from(app.document.sections()[0].path.as_str());
        let _ = app.update(Message::OpenPlan(north));
        assert!(simulator(&app).find("Elevation view").is_ok());
    }

    #[test]
    fn removing_a_floor_plan_forgets_it() {
        let mut app = App::default();
        app.set_model(tower());
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = Arc::<str>::from(app.document.plans()[0].path.as_str());
        let _ = app.update(Message::RemovePlan(plan));
        assert!(app.document.plans().is_empty());
        assert_eq!(app.active_plan, None);
    }
}
