//! Calls from the core into the products and the top layer.
//!
//! The core must not name a product or the top, so what it needs from them is a hook: a plain
//! function pointer the top fills in once at start (`wiring::install`). Every hook has a method of the same
//! name on `App`, so the core calls it as before. A hook that is not filled in panics, naming itself.

use super::*;
use bim_core::ElementId;
use crate::app::kinds::modeller::base::ModelTool;
use glam::DVec3;
use bim_core::ConnectionKind;
use serde_json::Value;
use crate::app::kinds::modeller::type_follow::{Followed, LinearLink, TypeRef, Use};
use std::sync::OnceLock;

/// The functions the top layer lends to the core.
pub struct Hooks {
    pub add_pile_legend: fn(&mut App, &str, &str) -> Option<String>,
    pub anchor_last_dimension: fn(&mut App, &str),
    pub close_docs: fn(&mut App),
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub collab_go_to: fn(&mut App, Vec<u64>),
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub collab_marks: fn(&App) -> Vec<crate::views3d::Colored>,
    pub defined: for<'a> fn(&'a App) -> Option<&'a bim_core::Element>,
    pub dimension_value_field: for<'a> fn(&'a App, &str, usize) -> Option<iced::Element<'a, Message>>,
    pub drawn_picked: fn(&App) -> Option<(std::sync::Arc<str>, std::ops::Range<usize>)>,
    pub first_mark: fn(&App, bim_core::ElementId) -> usize,
    pub grid_length_text: fn(&App) -> String,
    pub is_map_layer: fn(&App, &Model) -> bool,
    pub level_added: fn(&mut App, &str),
    pub locked_grid_names: fn(&App) -> Vec<String>,
    pub picked_grid_names: fn(&App) -> Vec<String>,
    pub picked_grids_locked: fn(&App) -> bool,
    pub picked_modelled_grid: fn(&App) -> Option<usize>,
    pub picked_modelled_grids: fn(&App) -> Vec<usize>,
    pub plane_point: fn(&App, f32, f32, f32, f32, f64) -> Option<DVec3>,
    pub rebar_signs: fn(&App, [f64; 2], [f64; 2], f64) -> Vec<crate::drawing::Segment>,
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub refresh_package_index: fn(&mut App),
    pub selected_modelled: fn(&App) -> Vec<ElementId>,
    pub set_model_tool: fn(&mut App, Option<(ModelTool, &'static str)>),
    pub settle_library_editors: fn(&mut App),
    pub show_docs: fn(&mut App),
    pub show_files_without: fn(&mut App, Arc<Vec<(u64, u64)>>),
    pub show_modelled: fn(&mut App),
    pub tag_plans: fn(&mut App),
    pub work_plane: fn(&App) -> (f64, f64, Option<String>),
    pub update: fn(&mut App, Message) -> Task<Message>,
    pub adopt_elements: fn(&mut App, &Model),
    pub expand_rebar_pick: fn(&mut App),
    pub explorer_follow_selection: fn(&mut App),
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub rule_view_looks: fn(&mut App, usize, &dyn Fn(usize) -> Option<UnitOwner>) -> Option<(Vec<[f32; 4]>, Vec<bool>)>,
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub painted_looks: fn(&App, usize, &dyn Fn(usize) -> Option<UnitOwner>) -> Option<Vec<[f32; 4]>>,
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub clash_looks: fn(&App, usize, &dyn Fn(usize) -> Option<crate::explode::UnitOwner>) -> Option<Vec<[f32; 4]>>,
    pub fm_looks: fn(&App, usize, &dyn Fn(usize) -> Option<crate::explode::UnitOwner>) -> Option<Vec<[f32; 4]>>,
    pub grids_in_box: fn(&App, (glam::Vec2, glam::Vec2), f32, f32) -> Vec<usize>,
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub model_changed: fn(&mut crate::app::kinds::validator::collab::State),
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    pub open_scan_project: fn(&mut App, &std::path::Path, bool) -> Option<Task<Message>>,
    pub select_modelled: fn(&mut App, ElementId),
    pub follow_type: fn(&mut App, TypeRef) -> Followed,
    pub follow_linear: fn(&mut App, &[LinearLink]) -> Followed,
    pub follow_material: fn(&mut App, &str) -> Followed,
    pub type_use: fn(&App, TypeRef) -> Use,
    pub set_join_recipe: fn(&mut App, ConnectionKind),
    pub adopt_standard: fn(&mut App, &Value),
    pub adopt_house: fn(&mut App, &serde_json::Value),
    pub assign_system_type: fn(&mut App, &str) -> usize,
    pub assignable_systems: fn(&App, &str) -> Vec<ElementId>,
    pub join_type_picker: for<'a> fn(&'a App, Palette, Language, &ConnectionKind) -> iced::Element<'a, Message>,
    pub viewport_view: for<'a> fn(&'a App, Palette, Language) -> iced::Element<'a, Message>,
    pub finish_animation: fn(&mut App),
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Fills in the hooks; the first call wins.
pub fn register(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

fn hooks() -> &'static Hooks {
    HOOKS.get().expect("the hooks of the core are not filled in: call `wiring::install` at start")
}

impl App {
    pub fn add_pile_legend(&mut self, level: &str, name: &str) -> Option<String> {
        (hooks().add_pile_legend)(self, level, name)
    }

    /// The dimension added last to floor plan `view`: its ends hold on to the modelled elements
    /// they lie on. Nothing outside the Modeller, or in a view that is no floor plan.
    pub fn anchor_last_dimension(&mut self, view: &str) {
        (hooks().anchor_last_dimension)(self, view)
    }

    /// Closes the Docs tab; the project folder stays chosen.
    pub fn close_docs(&mut self) {
        (hooks().close_docs)(self)
    }

    /// Goes to elements a list names: selects them, alone when the panel isolates, and frames
    /// them.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn collab_go_to(&mut self, ids: impl IntoIterator<Item = u64>) {
        (hooks().collab_go_to)(self, ids.into_iter().collect())
    }

    /// The lines the 3D view draws for the clash picked: the boxes of its two elements, the
    /// first red and the second blue, and a cross where they clash.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub(crate) fn collab_marks(&self) -> Vec<crate::views3d::Colored> {
        (hooks().collab_marks)(self)
    }

    /// The modelled element the Definition section shows: the one selected, alone.
    pub fn defined(&self) -> Option<&bim_core::Element> {
        (hooks().defined)(self)
    }

    /// The field of the picked dimension in the view's bar: its length, to type another over.
    /// `None` when it holds on to no element, so no length can move anything.
    pub(crate) fn dimension_value_field(&self, view: &str, index: usize) -> Option<Element<'_, Message>> {
        (hooks().dimension_value_field)(self, view, index)
    }

    /// The line or shape picked on the floor plan shown, to move, copy, turn or mirror: the plan
    /// and the run of its lines. A section's drawing stands upright, where these clicks on the
    /// work plane say nothing.
    pub fn drawn_picked(&self) -> Option<(std::sync::Arc<str>, std::ops::Range<usize>)> {
        (hooks().drawn_picked)(self)
    }

    /// The mark of the first row `id` has in the bar schedule: its rows are marked on from it.
    pub(crate) fn first_mark(&self, id: bim_core::ElementId) -> usize {
        (hooks().first_mark)(self, id)
    }

    /// The length of the picked grid lines as the field shows it: the length typed, else theirs
    /// when they have one length, else nothing.
    pub fn grid_length_text(&self) -> String {
        (hooks().grid_length_text)(self)
    }

    /// Whether a model was fetched here: a map layer, which has no zero point of its own.
    pub fn is_map_layer(&self, model: &Model) -> bool {
        (hooks().is_map_layer)(self, model)
    }

    /// A level was added to the document: in the Modeller it gets a floor plan of its own.
    pub fn level_added(&mut self, path: &str) {
        (hooks().level_added)(self, path)
    }

    /// The names of the locked grid lines of the modelled project, for a view drawn on paper.
    pub(crate) fn locked_grid_names(&self) -> Vec<String> {
        (hooks().locked_grid_names)(self)
    }

    /// The names of the grid lines picked, for a view drawn on paper.
    pub(crate) fn picked_grid_names(&self) -> Vec<String> {
        (hooks().picked_grid_names)(self)
    }

    /// Whether every picked grid line of the modelled project is locked (and one is picked).
    pub fn picked_grids_locked(&self) -> bool {
        (hooks().picked_grids_locked)(self)
    }

    /// Which modelled grid line the grid line picked in the viewport is; `None` when none is
    /// picked or it is one of an opened file.
    pub fn picked_modelled_grid(&self) -> Option<usize> {
        (hooks().picked_modelled_grid)(self)
    }

    /// Which modelled grid lines the grid lines picked in the viewport are; those of an opened
    /// file are left out.
    pub fn picked_modelled_grids(&self) -> Vec<usize> {
        (hooks().picked_modelled_grids)(self)
    }

    /// The point of the work plane under the cursor (scene coordinates).
    pub fn plane_point(&self, x: f32, y: f32, width: f32, height: f32, z: f64) -> Option<DVec3> {
        (hooks().plane_point)(self, x, y, width, height, z)
    }

    /// The signs of the reinforcement the section along `from` → `to` cuts, in the section's
    /// own coordinates (along the line, up): of every reinforced element the upright plane goes
    /// through, a bar that crosses the plane a ring as thick as it is, and a bar or a side of a
    /// stirrup beyond the plane, no further than `depth`, a line. So a beam cut across shows
    /// its bars as dots in a stirrup, and a slab its bars along the cut as lines with those
    /// across as dots. Elements the plane does not go through show none: their bars lie in
    /// their concrete.
    pub fn rebar_signs(&self, from: [f64; 2], to: [f64; 2], depth: f64) -> Vec<crate::drawing::Segment> {
        (hooks().rebar_signs)(self, from, to, depth)
    }

    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn refresh_package_index(&mut self) {
        (hooks().refresh_package_index)(self)
    }

    /// The modelled elements among the selection, in pick order.
    pub fn selected_modelled(&self) -> Vec<ElementId> {
        (hooks().selected_modelled)(self)
    }

    /// Switches a tool on (its elements named `name`), or off.
    pub fn set_model_tool(&mut self, tool: Option<(ModelTool, &'static str)>) {
        (hooks().set_model_tool)(self, tool)
    }

    /// After a step of the history put the library or the drawing standard back as it was: what
    /// was being typed in an editor is forgotten (its fields show what is there now), and an
    /// editor lets go of what is no longer there.
    pub(crate) fn settle_library_editors(&mut self) {
        (hooks().settle_library_editors)(self)
    }

    /// Shows the Docs tab again, as it was.
    pub fn show_docs(&mut self) {
        (hooks().show_docs)(self)
    }

    /// Shows every opened file a wall was taken over from without the walls `taken` names (the
    /// file, the wall), and keeps `taken` as what is taken over now. A file whose walls are all
    /// back is shown as it was opened. The scene is put together again by the next
    /// [`App::show_modelled`].
    pub fn show_files_without(&mut self, taken: Arc<Vec<(u64, u64)>>) {
        (hooks().show_files_without)(self, taken)
    }

    /// Shows the modelled elements again after a change: their viewer model takes the place of
    /// the one shown before, and the scene is put together again without moving the camera.
    pub fn show_modelled(&mut self) {
        (hooks().show_modelled)(self)
    }

    /// What every plan says and draws by itself, made again from the model: the name and the
    /// area of each space of its level, and the swing of each door standing on it; a structural
    /// plan the labels of its beams and columns and the numbers of its piles instead (see
    /// `structure`). Called after every change of the model and when a plan is made.
    pub fn tag_plans(&mut self) {
        (hooks().tag_plans)(self)
    }

    /// The height of the work plane and how high a storey reaches from it: the level of the floor
    /// plan shown, else the level nearest 0; the storey up to the next level, else [`STOREY`].
    pub fn work_plane(&self) -> (f64, f64, Option<String>) {
        (hooks().work_plane)(self)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        (hooks().update)(self, message)
    }

    /// Takes over the elements an IFCX file this viewer wrote defines (`model` was just loaded),
    /// and shows them; a definition that cannot be read is left out.
    pub(crate) fn adopt_elements(&mut self, model: &Model) {
        (hooks().adopt_elements)(self, model)
    }

    pub(crate) fn expand_rebar_pick(&mut self) {
        (hooks().expand_rebar_pick)(self)
    }

    /// The selection changed: in the Modeller the branches that hold the elements selected open,
    /// so their rows are seen.
    pub(crate) fn explorer_follow_selection(&mut self) {
        (hooks().explorer_follow_selection)(self)
    }

    /// The looks of the units and which are hidden, while a view shows: an element as the first
    /// rule that takes it says, the rest (and what is no element) as the view says of others.
    /// Sorts the elements again when the model is another than the one they were sorted for.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub(crate) fn rule_view_looks(&mut self, units: usize, owner: impl Fn(usize) -> Option<UnitOwner>) -> Option<(Vec<[f32; 4]>, Vec<bool>)> {
        (hooks().rule_view_looks)(self, units, &owner)
    }

    /// The look of each unit when the model is coloured by a property: its value's colour, the
    /// elements without a value grey and see-through. None when it is not coloured.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub(crate) fn painted_looks(&self, units: usize, owner: impl Fn(usize) -> Option<UnitOwner>) -> Option<Vec<[f32; 4]>> {
        (hooks().painted_looks)(self, units, &owner)
    }

    /// The look of each unit while a picture of clashes is taken; None otherwise.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub(crate) fn clash_looks(&self, units: usize, owner: impl Fn(usize) -> Option<crate::explode::UnitOwner>) -> Option<Vec<[f32; 4]>> {
        (hooks().clash_looks)(self, units, &owner)
    }

    /// The looks of the units while a kind of sensor is shown: each element with such a sensor
    /// in the colour of its latest value, the rest see-through. None when no kind is shown.
    pub fn fm_looks(&self, units: usize, owner: impl Fn(usize) -> Option<crate::explode::UnitOwner>) -> Option<Vec<[f32; 4]>> {
        (hooks().fm_looks)(self, units, &owner)
    }

    /// The grid lines a selection box takes (indices among the grid lines shown): drawn to the
    /// right those that lie in it whole, drawn to the left those it touches too, as with elements.
    pub(crate) fn grids_in_box(&self, rect: (glam::Vec2, glam::Vec2), width: f32, height: f32) -> Vec<usize> {
        (hooks().grids_in_box)(self, rect, width, height)
    }

    /// A scan project file or a folder of scans: the scans it lists or holds are opened one after
    /// another. `None` when `path` is neither (a folder that is a model of its own, such as a Tekla
    /// model folder, opens as that model).
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    pub fn open_scan_project(&mut self, path: &std::path::Path, add: bool) -> Option<Task<Message>> {
        (hooks().open_scan_project)(self, path, add)
    }

    /// Selects modelled element `id` alone.
    pub fn select_modelled(&mut self, id: ElementId) {
        (hooks().select_modelled)(self, id)
    }

    /// The elements of the modelled project made of type `of` are made as the type is now.
    pub fn follow_type(&mut self, of: TypeRef) -> Followed {
        (hooks().follow_type)(self, of)
    }

    /// The columns and beams of the modelled project follow their linear types, by the ties
    /// read `before` the types changed.
    pub fn follow_linear(&mut self, before: &[LinearLink]) -> Followed {
        (hooks().follow_linear)(self, before)
    }

    /// The walls and slabs of the modelled project made of a build-up with a layer of material
    /// `key` follow it: a material hatched as air is a cavity in them.
    pub fn follow_material(&mut self, key: &str) -> Followed {
        (hooks().follow_material)(self, key)
    }

    /// The elements of the modelled project made of type `of`, and those of them that are not
    /// as the type is now.
    pub fn type_use(&self, of: TypeRef) -> Use {
        (hooks().type_use)(self, of)
    }

    /// Gives the selected join the recipe of a type of the library, sizes and all (a cut stays a
    /// cut, and a join of members takes no cut).
    pub fn set_join_recipe(&mut self, kind: ConnectionKind) {
        (hooks().set_join_recipe)(self, kind)
    }

    /// Takes over the drawing standard an opened project's file holds: its nodes, as the reader
    /// gives them under [`crate::export::ifcx::STANDARDS`].
    pub fn adopt_standard(&mut self, nodes: &Value) {
        (hooks().adopt_standard)(self, nodes)
    }

    /// Takes over the house style an opened project's file holds.
    pub fn adopt_house(&mut self, style: &serde_json::Value) {
        (hooks().adopt_house)(self, style)
    }

    /// Gives the selected systems system type `id` of the library: its grid, members, panels and
    /// layers, each as far as the kernel can make it (a refusal shows); the first stays selected.
    /// Returns how many took it.
    pub fn assign_system_type(&mut self, id: &str) -> usize {
        (hooks().assign_system_type)(self, id)
    }

    /// The selected modelled systems system type `id` fits: the standing ones for an upright
    /// type, the lying ones (floors, ceilings) for a lying type. A system keeps the way it was
    /// laid out.
    pub fn assignable_systems(&self, id: &str) -> Vec<ElementId> {
        (hooks().assignable_systems)(self, id)
    }

    /// The line of a join's properties that picks its type: the types of the project's library
    /// between two members, with the one the join is of now picked (none when its sizes are
    /// its own).
    pub fn join_type_picker(&self, p: Palette, l: Language, now: &ConnectionKind) -> Element<'_, Message> {
        (hooks().join_type_picker)(self, p, l, now)
    }

    /// The 3D viewport with its overlays; the shell's workspace.
    pub fn viewport_view(&self, p: Palette, l: Language) -> Element<'_, Message> {
        (hooks().viewport_view)(self, p, l)
    }

    pub fn finish_animation(&mut self) {
        (hooks().finish_animation)(self)
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl crate::app::kinds::validator::collab::State {
    /// A model changed: the clash tests run again when the rule set asks for it and there are
    /// clashes of the models as they were.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn model_changed(&mut self) {
        (hooks().model_changed)(self)
    }
}
