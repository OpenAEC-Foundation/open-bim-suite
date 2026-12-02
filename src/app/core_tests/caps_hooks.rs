#![allow(unused_imports, dead_code)]
use suite_app::app::common::caps::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use iced::Task;
use crate::caps::{cut_faces_kept, CutFaces, KeptFaces};
use crate::drawing::Shown;
use crate::section::{SectionBox, SectionPlane};
use glam::Mat4;
use std::sync::Arc;

pub mod tests {
    use super::*;
    use crate::model::{Layer, Model};
    use glam::Vec3;
    use std::path::PathBuf;

    /// A closed box from (0, 0, 0) to (4, 2, 3).
    fn solid() -> Layer {
        let positions = vec![0., 0., 0., 4., 0., 0., 4., 2., 0., 0., 2., 0., 0., 0., 3., 4., 0., 3., 4., 2., 3., 0., 2., 3.];
        let indices = vec![0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
        Layer { name: "Beton".into(), color: [0.5; 3], normals: vec![0.0; positions.len()], positions, colors: None, indices, elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None }
    }

    #[test]
    fn the_section_plane_gives_cut_faces_until_the_fill_is_off() {
        let mut app = App::default();
        app.set_model(Arc::new(Model::new(PathBuf::from("box.obj"), "OBJ", vec![solid()])));
        let _ = app.keep_cut_faces();
        assert!(app.cut_faces.is_empty(), "nothing is cut yet");
        app.plane = Some(SectionPlane { normal: Vec3::Z, offset: 1.5 });
        let _ = app.keep_cut_faces();
        assert!(!app.cut_faces.triangles.is_empty(), "the plane cuts the solid");
        let before = Arc::as_ptr(&app.cut_faces);
        let _ = app.keep_cut_faces();
        assert_eq!(before, Arc::as_ptr(&app.cut_faces), "not made again while nothing changed");
        app.section_fill = false;
        let _ = app.keep_cut_faces();
        assert!(app.cut_faces.is_empty());
    }
}
