//! The drawing view of a cloud: the slab a section drawing is made of, seen square to its face in
//! a tab of its own. It is a view of the document like any other, so its box is its crop: its
//! faces are dragged, it keeps where they are left, and the section drawing made from its tab
//! holds just what it shows.

use crate::app::kinds::pointcloud::base::View;
use crate::app::{App, ViewSlot};
use crate::section::SectionBox;
use crate::viewport::camera::ViewPreset;
use openaec_ui::Language;

/// The side of `within` that `view` looks at, `depth` metres deep.
pub fn slab_box(within: SectionBox, view: View, depth: f32) -> SectionBox {
    let mut slab = within;
    match view {
        View::Plan => slab.min.z = slab.min.z.max(slab.max.z - depth),
        View::Front => slab.max.y = slab.max.y.min(slab.min.y + depth),
        View::Back => slab.min.y = slab.min.y.max(slab.max.y - depth),
        View::Left => slab.max.x = slab.max.x.min(slab.min.x + depth),
        View::Right => slab.min.x = slab.min.x.max(slab.max.x - depth),
    }
    slab
}

/// Where the camera stands to look at that side.
fn preset(view: View) -> ViewPreset {
    match view {
        View::Plan => ViewPreset::Top,
        View::Front => ViewPreset::Front,
        View::Back => ViewPreset::Back,
        View::Left => ViewPreset::Left,
        View::Right => ViewPreset::Right,
    }
}

#[easy_ext::ext(DrawingViewExt)]
pub impl App {
    /// Makes the drawing view of the face and depth the drawing is set to, of what lies in the
    /// section box, and shows it. Without a section box there is nothing to say where it cuts.
    fn cloud_drawing_view(&mut self, l: Language) {
        let Some(within) = self.active_section() else { return };
        let settings = self.cloud.settings;
        let slab = slab_box(within, settings.view, f32::from(settings.slab) / 100.0);
        let mut camera = self.camera;
        let (yaw, pitch) = preset(settings.view).orientation();
        // the box may be turned to follow the walls
        (camera.yaw, camera.pitch, camera.ortho) = (yaw + slab.turn, pitch, true);
        camera.fit_close(&slab.world_bounds(), self.aspect(), 0.9, false);
        let word = format!("{}, {}", l.text("Puntenwolk", "Point cloud"), settings.view.label(l).to_lowercase());
        self.make_view_3d(&word, ViewSlot { camera, section: Some(slab), section_on: true });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn a_slab_lies_behind_the_face_looked_at_and_is_no_deeper_than_the_box() {
        let within = SectionBox { min: Vec3::new(0.0, 0.0, 0.0), max: Vec3::new(10.0, 8.0, 3.0), turn: 0.4, pivot: Vec3::new(5.0, 4.0, 1.5) };
        let limits = |view, depth| { let b = slab_box(within, view, depth); (b.min.to_array(), b.max.to_array()) };
        assert_eq!(limits(View::Plan, 0.5), ([0.0, 0.0, 2.5], [10.0, 8.0, 3.0]));
        assert_eq!(limits(View::Front, 0.5), ([0.0, 0.0, 0.0], [10.0, 0.5, 3.0]));
        assert_eq!(limits(View::Back, 0.5), ([0.0, 7.5, 0.0], [10.0, 8.0, 3.0]));
        assert_eq!(limits(View::Left, 0.5), ([0.0, 0.0, 0.0], [0.5, 8.0, 3.0]));
        assert_eq!(limits(View::Right, 0.5), ([9.5, 0.0, 0.0], [10.0, 8.0, 3.0]));
        assert_eq!(limits(View::Plan, 5.0), ([0.0, 0.0, 0.0], [10.0, 8.0, 3.0]));
        let slab = slab_box(within, View::Front, 0.5);
        assert_eq!((slab.turn, slab.pivot), (within.turn, within.pivot));
    }
}
