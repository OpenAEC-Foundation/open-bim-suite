//! Open BIM Suite, the core of the application: the state and messages of the app, the views and
//! tools the products share (`app`).
//! The products and the top layer (window, platform, remote control) build on it.
//! Module paths are the same as in the application crate, which re-exports them.

// The interface library and the 3D view live in a crate of their own; their paths stay valid here.
pub use suite_view3d::{ui, view3d};
// The layers below the interface live in a crate of their own; their paths stay valid here.
pub use suite_domain::{surface_pattern, align, caps, cloud_color, cloud_detail, cloud_edit, cloud_ortho, cloud_register, cloud_stations, document, drawing, drawing2d, element_class, element_drawing, export, fields, hatching, ifcx_structure, ifcx_cards, loaders, model, phasing, raster, section, sheet_layout, signs, structural, typeface, underlay, views3d, scene, INTER_REGULAR, INTER_SEMIBOLD};
pub use suite_domain::{explode, frame_log, history, memory, parallel, selection, title_block, units};
#[cfg(not(target_arch = "wasm32"))]
pub use suite_domain::project_git;
pub use view3d::annotations;
pub use ui::b2;
pub mod app;
pub use view3d::build_film;
pub use ui::kept_canvas;
pub use ui::pen;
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

    static MEASURING: AtomicBool = AtomicBool::new(false);

    /// Called by a test that measures time, on its own in its process: what is kept is no longer
    /// compared with the same made anew.
    pub fn measure() {
        MEASURING.store(true, Ordering::Relaxed);
    }

    /// Whether what is kept is compared with the same made anew: in every test but one that
    /// measures time.
    pub fn compares() -> bool {
        active() && !MEASURING.load(Ordering::Relaxed)
    }

    thread_local! {
        static SELECTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// The app followed a change of the selection: that goes through the whole model shown.
    pub(crate) fn note_selection() {
        SELECTED.with(|n| n.set(n.get() + 1));
    }

    /// How often the app has followed a change of the selection, on this thread.
    pub fn selections() -> usize {
        SELECTED.with(std::cell::Cell::get)
    }
}

/// The version of the application, as the top crate names it: the product crates would otherwise
/// report their own. The top sets it at start; until then it is the version of the core.
pub mod version {
    use std::sync::OnceLock;

    static APP: OnceLock<&'static str> = OnceLock::new();

    /// Called once by the top at start.
    pub fn set(version: &'static str) {
        let _ = APP.set(version);
    }

    /// The version of the application.
    pub fn app() -> &'static str {
        APP.get().copied().unwrap_or(env!("CARGO_PKG_VERSION"))
    }
}
