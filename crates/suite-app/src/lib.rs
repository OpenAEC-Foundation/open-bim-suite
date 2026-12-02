//! Open BIM Suite, the core of the application: the state and messages of the app, the views and
//! tools the products share (`app`), the interface library (`ui`) and the 3D view (`view3d`).
//! The products and the top layer (window, platform, remote control) build on it.
//! Module paths are the same as in the application crate, which re-exports them.

pub mod view3d;
// The layers below the interface live in a crate of their own; their paths stay valid here.
pub use suite_domain::{align, caps, cloud_color, document, drawing, drawing2d, element_class, element_drawing, export, fields, hatching, ifcx_structure, loaders, model, phasing, raster, section, sheet_layout, structural, typeface, underlay, views3d, scene, INTER_REGULAR, INTER_SEMIBOLD};
pub use suite_domain::{explode, frame_log, history, selection, title_block, units};
pub mod ui;
pub use view3d::annotations;
pub use ui::b2;
pub mod app;
pub use view3d::build_film;
pub use ui::kept_canvas;
pub use ui::i18n;
pub use ui::icons;
pub use view3d::measure;
pub mod product;
pub use ui::clip;
pub use ui::swipe;
pub use ui::theme;
pub use view3d::view_cube;
pub use view3d::viewport;

/// Whether the code runs in a test. The core cannot tell from `cfg(test)` when the tests of a
/// crate above it run, so those tests switch it on before the first test starts.
pub mod testing {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ACTIVE: AtomicBool = AtomicBool::new(false);

    /// Called by the test setup of a crate above the core.
    pub fn switch_on() {
        ACTIVE.store(true, Ordering::Relaxed);
    }

    /// True in the tests of this crate and in the tests of the crates above it.
    pub fn active() -> bool {
        cfg!(test) || ACTIVE.load(Ordering::Relaxed)
    }
}
