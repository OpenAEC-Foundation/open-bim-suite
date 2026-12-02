//! Fills in the hooks of the core with the methods of the products.

use super::hooks::{self, Hooks};
use crate::app::ext::*;
use crate::app::App;

/// What the hooks are, built here so a test can use it before `install` ran.
pub(crate) fn hooks() -> Hooks {
    Hooks {
        add_pile_legend: App::add_pile_legend_impl,
        anchor_last_dimension: App::anchor_last_dimension_impl,
        close_docs: App::close_docs_impl,
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        collab_go_to: |app, a0| app.collab_go_to_impl(a0),
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        collab_marks: App::collab_marks_impl,
        defined: App::defined_impl,
        dimension_value_field: App::dimension_value_field_impl,
        drawn_picked: App::drawn_picked_impl,
        first_mark: App::first_mark_impl,
        grid_length_text: App::grid_length_text_impl,
        is_map_layer: App::is_map_layer_impl,
        level_added: App::level_added_impl,
        locked_grid_names: App::locked_grid_names_impl,
        picked_grid_names: App::picked_grid_names_impl,
        picked_grids_locked: App::picked_grids_locked_impl,
        picked_modelled_grid: App::picked_modelled_grid_impl,
        picked_modelled_grids: App::picked_modelled_grids_impl,
        plane_point: App::plane_point_impl,
        rebar_signs: App::rebar_signs_impl,
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        refresh_package_index: App::refresh_package_index_impl,
        selected_modelled: App::selected_modelled_impl,
        set_model_tool: App::set_model_tool_impl,
        settle_library_editors: App::settle_library_editors_impl,
        show_docs: App::show_docs_impl,
        show_files_without: App::show_files_without_impl,
        show_modelled: App::show_modelled_impl,
        tag_plans: App::tag_plans_impl,
        work_plane: App::work_plane_impl,
        update: App::run_update,
        adopt_elements: App::adopt_elements_impl,
        expand_rebar_pick: App::expand_rebar_pick_impl,
        explorer_follow_selection: App::explorer_follow_selection_impl,
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        rule_view_looks: |app, a0, a1| app.rule_view_looks_impl(a0, a1),
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        painted_looks: |app, a0, a1| app.painted_looks_impl(a0, a1),
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        clash_looks: |app, a0, a1| app.clash_looks_impl(a0, a1),
        fm_looks: |app, a0, a1| app.fm_looks_impl(a0, a1),
        grids_in_box: App::grids_in_box_impl,
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        model_changed: crate::app::kinds::validator::collab::State::model_changed_impl,
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        open_scan_project: App::open_scan_project_impl,
        select_modelled: App::select_modelled_impl,
        follow_type: App::follow_type_impl,
        follow_linear: App::follow_linear_impl,
        follow_material: App::follow_material_impl,
        type_use: App::type_use_impl,
        set_join_recipe: App::set_join_recipe_impl,
        adopt_standard: App::adopt_standard_impl,
        adopt_house: App::adopt_house_impl,
        assign_system_type: App::assign_system_type_impl,
        assignable_systems: App::assignable_systems_impl,
        join_type_picker: App::join_type_picker_impl,
        viewport_view: App::viewport_view_impl,
        finish_animation: App::finish_animation_impl,
    }
}

/// Call once at start, before the first `App` is made.
pub fn install() {
    suite_app::version::set(env!("CARGO_PKG_VERSION"));
    hooks::register(hooks());
}

/// The tests of the core and the products run without `main`: the hooks are filled in before
/// the first test starts.
#[cfg(test)]
#[ctor::ctor]
fn install_for_tests() {
    suite_app::testing::switch_on();
    install();
}
