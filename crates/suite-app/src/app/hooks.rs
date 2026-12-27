//! Calls from the core into the products and the top layer.
//!
//! The core must not name a product or the top, so what it needs from them is a hook: a plain
//! function pointer the top fills in once at start (`wiring::install`). Every hook has a method of the same
//! name on `App`, so the core calls it as before. A hook that is not filled in panics, naming itself.

use super::*;
use bim_core::ElementId;
use crate::app::kinds::modeller::base::ModelTool;
use bim_core::ConnectionKind;
use serde_json::Value;
use crate::app::kinds::modeller::type_follow::{Followed, LinearLink, TypeRef, Use};
use std::sync::OnceLock;

/// The functions the top layer lends to the core.
pub struct Hooks {
    // ---- Provided by the Modeller (`suite-modeller`).
    /// Provided by the Modeller; see [`App::add_pile_legend`].
    pub add_pile_legend: fn(&mut App, &str, &str) -> Option<String>,
    /// Provided by the Modeller; see [`App::anchor_last_dimension`].
    pub anchor_last_dimension: fn(&mut App, &str),
    /// Provided by the Modeller; see [`App::hold_drawing`].
    pub hold_drawing: fn(&mut App, &str, &[ElementId]),
    /// Provided by the Modeller; see [`sample_building`].
    pub sample_building: fn(&bim_library::Library) -> crate::model::Model,
    /// Provided by the Modeller; see [`annotated_sample`].
    pub annotated_sample: fn(&bim_library::drawing::Standard, &bim_library::annotate::DrawingSet) -> Option<crate::drawing2d::Drawing2d>,
    /// Provided by the Modeller; see [`App::label_says`].
    pub label_says: fn(&App, ElementId, &str) -> String,
    /// Provided by the Modeller; see [`App::label_values`].
    pub label_values: fn(&App, &str, usize) -> Vec<(crate::document::LabelField, String)>,
    /// Provided by the Modeller; see [`App::place_label`].
    pub place_label: fn(&mut App, &str, ElementId, &str, [f64; 2], f64) -> bool,
    /// Provided by the Modeller; see [`App::dimension_value_field`].
    pub dimension_value_field: for<'a> fn(&'a App, &str, usize) -> Option<iced::Element<'static, Message>>,
    /// Provided by the Modeller; see [`App::drawn_picked`].
    pub drawn_picked: fn(&App) -> Option<(std::sync::Arc<str>, std::ops::Range<usize>)>,
    /// Provided by the Modeller; see [`App::first_mark`].
    pub first_mark: fn(&App, bim_core::ElementId) -> usize,
    /// Provided by the Modeller; see [`App::bar_exchange`].
    pub bar_exchange: fn(&App) -> Option<String>,
    /// Provided by the Modeller; see [`App::level_added`].
    pub level_added: fn(&mut App, &str),
    /// Provided by the Modeller; see [`App::rebar_signs`].
    pub rebar_signs: fn(&App, crate::document::CutPlane, &std::collections::HashSet<u64>) -> crate::drawing::Signs,
    /// Provided by the Modeller; see [`App::rebar_lines`].
    pub rebar_lines: fn(&App, Option<u64>) -> Vec<(u64, bim_core::reinforcement::BarLine)>,
    /// Provided by the Modeller; see [`App::selected_modelled`].
    pub selected_modelled: fn(&App) -> Vec<ElementId>,
    /// Provided by the Modeller; see [`App::select_modelled`].
    pub select_modelled: fn(&mut App, ElementId),
    /// Provided by the Modeller; see [`App::set_model_tool`].
    pub set_model_tool: fn(&mut App, Option<(ModelTool, &'static str)>),
    /// Provided by the Modeller; see [`App::show_modelled`].
    pub show_modelled: fn(&mut App),
    /// Provided by the Modeller; see [`App::show_files_without`].
    pub show_file_edits: fn(&mut App, Arc<Vec<(u64, u64)>>, crate::app::kinds::modeller::mesh_edit::Changes),
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub collab_before_scene_change: fn(&mut App),
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub project_classes_changed: fn(&mut App),
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub refresh_project_rules: fn(&mut App),
    pub show_files_without: fn(&mut App, Arc<Vec<(u64, u64)>>),
    /// Provided by the Modeller; see [`App::tag_plans`].
    pub tag_plans: fn(&mut App),
    /// Provided by the Modeller; see [`App::work_plane`].
    pub work_plane: fn(&App) -> (f64, f64, Option<String>),
    /// Provided by the Modeller; see [`App::adopt_elements`].
    pub adopt_elements: fn(&mut App, &Model),
    /// Provided by the Modeller; see [`App::expand_rebar_pick`].
    pub expand_rebar_pick: fn(&mut App),
    /// Provided by the Modeller; see [`App::explorer_follow_selection`].
    pub explorer_follow_selection: fn(&mut App),
    /// Provided by the Modeller; see [`App::follow_type`].
    pub follow_type: fn(&mut App, TypeRef) -> Followed,
    /// Provided by the Modeller; see [`App::follow_linear`].
    pub follow_linear: fn(&mut App, &[LinearLink]) -> Followed,
    /// Provided by the Modeller; see [`App::follow_material`].
    pub follow_material: fn(&mut App, &str) -> Followed,
    /// Provided by the Modeller; see [`App::type_use`].
    pub type_use: fn(&App, TypeRef) -> Use,
    /// Provided by the Modeller; see [`App::set_join_recipe`].
    pub set_join_recipe: fn(&mut App, &str, ConnectionKind, bim_core::LineJoin, Option<f64>),
    /// Provided by the Modeller; see [`App::save_design_options`].
    pub save_design_options: fn(&mut App, &std::path::Path) -> Option<Task<Message>>,

    // ---- Provided by the Library (`suite-library`).
    /// Provided by the Library; see [`App::settle_library_editors`].
    pub settle_library_editors: fn(&mut App),
    /// Provided by the Library; see [`App::adopt_standard`].
    pub adopt_standard: fn(&mut App, &Value),
    /// Provided by the Library; see [`App::adopt_house`].
    pub adopt_house: fn(&mut App, &serde_json::Value),
    /// Provided by the Library; see [`App::assign_system_type`].
    pub assign_system_type: fn(&mut App, &str) -> usize,
    /// Provided by the Library; see [`App::assignable_systems`].
    pub assignable_systems: fn(&App, &str) -> Vec<ElementId>,
    /// Provided by the Library; see [`App::join_type_picker`].
    pub join_type_picker: for<'a> fn(&'a App, Palette, Language, &bim_core::ConnectionDef) -> iced::Element<'static, Message>,

    // ---- Provided by the Validator (`suite-validator`).
    /// Provided by the Validator; see [`App::collab_go_to`].
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub collab_go_to: fn(&mut App, Vec<u64>),
    /// Provided by the Validator; see [`App::collab_marks`].
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub collab_marks: fn(&App) -> Vec<crate::views3d::Colored>,
    /// Provided by the Validator; see [`App::collab_lengths`].
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub collab_lengths: fn(&App) -> Vec<(glam::Vec3, String)>,
    /// Provided by the Validator; see [`App::refresh_package_index`].
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub refresh_package_index: fn(&mut App),
    /// Provided by the Validator; see [`App::rule_view_looks`].
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub rule_view_looks: fn(&mut App, usize, &dyn Fn(usize) -> Option<UnitOwner>) -> Option<(Vec<[f32; 4]>, Vec<bool>)>,
    /// Provided by the Validator; see [`App::painted_looks`].
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub painted_looks: fn(&App, usize, &dyn Fn(usize) -> Option<UnitOwner>) -> Option<Vec<[f32; 4]>>,
    /// Provided by the Validator; see [`App::clash_looks`].
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub clash_looks: fn(&App, usize, &dyn Fn(usize) -> Option<crate::explode::UnitOwner>) -> Option<Vec<[f32; 4]>>,
    /// Provided by the Validator; see [`App::model_changed`].
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub model_changed: fn(&mut crate::app::kinds::validator::collab::State),

    // ---- Provided by the point cloud product (`suite-pointcloud`).
    /// Provided by the point cloud product; see [`App::open_scan_project`].
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    pub open_scan_project: fn(&mut App, &std::path::Path, bool) -> Option<Task<Message>>,

    // ---- Provided by facility management (`suite-fm`).
    /// Provided by facility management; see [`App::fm_looks`].
    pub fm_looks: fn(&App, usize, &dyn Fn(usize) -> Option<crate::explode::UnitOwner>) -> Option<Vec<[f32; 4]>>,

    // ---- Provided by the top layer (the app crate).
    /// Provided by the top layer; see [`App::update`].
    pub update: fn(&mut App, Message) -> Task<Message>,

}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Fills in the hooks; the first call wins.
pub fn register(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

fn hooks() -> &'static Hooks {
    HOOKS.get().expect("the hooks of the core are not filled in: call `wiring::install` at start")
}

/// A small building to draw as a sample, of the types in `library`.
pub fn sample_building(library: &bim_library::Library) -> crate::model::Model {
    (hooks().sample_building)(library)
}

/// The drawing of that building as drawing set `set` annotates it, by the kinds of `standard`.
pub fn annotated_sample(standard: &bim_library::drawing::Standard, set: &bim_library::annotate::DrawingSet) -> Option<crate::drawing2d::Drawing2d> {
    (hooks().annotated_sample)(standard, set)
}

impl App {
    /// Adds a structural plan of `level` that shows the pile schedule, named `name`; the path of
    /// the plan made.
    pub fn add_pile_legend(&mut self, level: &str, name: &str) -> Option<String> {
        (hooks().add_pile_legend)(self, level, name)
    }

    /// The dimension added last to floor plan `view`: its ends hold on to the modelled elements
    /// they lie on. Nothing outside the Modeller, or in a view that is no floor plan.
    pub fn anchor_last_dimension(&mut self, view: &str) {
        (hooks().anchor_last_dimension)(self, view)
    }

    /// The dimensions of view `view` that a drawing maker added by their stations: every end that
    /// holds on to nothing yet takes the face, the corner or the place of one of `members` that
    /// lies at its station, so the dimension follows them.
    pub fn hold_drawing(&mut self, view: &str, members: &[ElementId]) {
        (hooks().hold_drawing)(self, view, members)
    }

    /// What a label of type `ty` says of `element`; empty when it says nothing.
    pub fn label_says(&self, element: ElementId, ty: &str) -> String {
        (hooks().label_says)(self, element, ty)
    }

    /// The fields of label `index` of floor plan `view` whose value can be typed in the label, with
    /// what each says: a value that changes the element.
    pub fn label_values(&self, view: &str, index: usize) -> Vec<(crate::document::LabelField, String)> {
        (hooks().label_values)(self, view, index)
    }

    /// Labels `element` on floor plan `view` with label type `ty`, the middle of its text at
    /// `centre` and turned by `angle`; false when it cannot have that label. The plans say it after
    /// the next [`App::tag_plans`].
    pub fn place_label(&mut self, view: &str, element: ElementId, ty: &str, centre: [f64; 2], angle: f64) -> bool {
        (hooks().place_label)(self, view, element, ty, centre, angle)
    }

    /// Goes to elements a list names: selects them, alone when the panel isolates, and frames
    /// them.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn collab_go_to(&mut self, ids: impl IntoIterator<Item = u64>) {
        (hooks().collab_go_to)(self, ids.into_iter().collect())
    }

    /// The lines the 3D view draws for the clash picked: a cross where its elements clash, and
    /// the gap between them.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub(crate) fn collab_marks(&self) -> Vec<crate::views3d::Colored> {
        (hooks().collab_marks)(self)
    }

    /// The length of each shortest distance the 3D view draws for clashes on clearance: where
    /// it is written, and the text.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn collab_lengths(&self) -> Vec<(glam::Vec3, String)> {
        (hooks().collab_lengths)(self)
    }

    /// The field of the picked dimension in the view's bar: its length, to type another over.
    /// `None` when it holds on to no element, so no length can move anything.
    pub(crate) fn dimension_value_field(&self, view: &str, index: usize) -> Option<Element<'static, Message>> {
        (hooks().dimension_value_field)(self, view, index)
    }

    /// The line or shape picked on the floor plan shown, to move, copy, turn or mirror: the plan
    /// and the run of its lines. A section's drawing stands upright, where these clicks on the
    /// work plane say nothing.
    pub fn drawn_picked(&self) -> Option<(std::sync::Arc<str>, std::ops::Range<usize>)> {
        (hooks().drawn_picked)(self)
    }

    /// The bending schedule of the model as a file a bending machine reads (the BVBS exchange
    /// format): equal bars of all elements under one mark. None when nothing is reinforced.
    pub fn bar_exchange(&self) -> Option<String> {
        (hooks().bar_exchange)(self)
    }

    /// The mark of the first row `id` has in the bar schedule: its rows are marked on from it.
    pub(crate) fn first_mark(&self, id: bim_core::ElementId) -> usize {
        (hooks().first_mark)(self, id)
    }

    /// A level was added to the document: in the Modeller it gets a floor plan of its own.
    pub fn level_added(&mut self, path: &str) {
        (hooks().level_added)(self, path)
    }

    /// The signs of the reinforcement the section along `from` → `to` cuts, in the section's
    /// own coordinates (along the line, up): of every reinforced element the upright plane goes
    /// through, a bar that crosses the plane a circle as thick as it is, and a bar or a side of a
    /// stirrup beyond the plane, no further than `depth`, a line. So a beam cut across shows
    /// its bars as dots in a stirrup, and a slab its bars along the cut as lines with those
    /// across as dots. Elements the plane does not go through show none: their bars lie in
    /// their concrete.
    pub fn rebar_signs(&self, from: [f64; 2], to: [f64; 2], depth: f64) -> crate::drawing::Signs {
        self.rebar_signs_without(crate::document::CutPlane { from, to, depth, level: None }, &Default::default())
    }

    /// The same along any section's plane, upright or level, those of the modelled elements
    /// `without` left out.
    pub fn rebar_signs_without(&self, plane: crate::document::CutPlane, without: &std::collections::HashSet<u64>) -> crate::drawing::Signs {
        (hooks().rebar_signs)(self, plane, without)
    }

    /// The same of a plan cut at height `high` that looks down to `low` (the drawing's own
    /// heights, the model `shift` from the project), in the plan's coordinates.
    pub fn rebar_signs_in_plan(&self, low: f64, high: f64, shift: glam::DVec3, without: &std::collections::HashSet<u64>) -> crate::drawing::Signs {
        let (left, right) = self.rebar_lines(None).iter().flat_map(|(_, l)| [l.a.x, l.b.x]).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)));
        if left > right {
            return Default::default();
        }
        // a level section whose line runs along x, past every bar
        let left = left - 1.0;
        let plane = crate::document::CutPlane { from: [left, 0.0], to: [right + 1.0, 0.0], depth: high - low, level: Some(high - shift.z) };
        let mut signs = self.rebar_signs_without(plane, without);
        let put = |p: &mut [f32; 2]| *p = [(f64::from(p[0]) + left + shift.x) as f32, (f64::from(p[1]) + shift.y) as f32];
        signs.lines.iter_mut().flatten().for_each(put);
        signs.rounds.iter_mut().for_each(|r| put(&mut r.at));
        signs
    }

    /// The bars in every reinforced element of the model by the element, or those of `of` alone:
    /// the straight pieces their solids in 3D are made along.
    pub fn rebar_lines(&self, of: Option<u64>) -> Vec<(u64, bim_core::reinforcement::BarLine)> {
        (hooks().rebar_lines)(self, of)
    }

    /// Makes the index of the work packages of the model shown again.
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
        // a variant's own file is looked at: no tool comes on
        if tool.is_some() && self.refuse_view_only() {
            return;
        }
        (hooks().set_model_tool)(self, tool)
    }

    /// After a step of the history put the library or the drawing standard back as it was: what
    /// was being typed in an editor is forgotten (its fields show what is there now), and an
    /// editor lets go of what is no longer there.
    pub fn settle_library_editors(&mut self) {
        (hooks().settle_library_editors)(self)
    }

    /// Shows every opened file a wall was taken over from without the walls `taken` names (the
    /// file, the wall), and keeps `taken` as what is taken over now. A file whose walls are all
    /// back is shown as it was opened. The scene is put together again by the next
    /// [`App::show_modelled`].
    pub fn show_file_edits(&mut self, taken: Arc<Vec<(u64, u64)>>, changes: crate::app::kinds::modeller::mesh_edit::Changes) { (hooks().show_file_edits)(self, taken, changes) }
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn collab_before_scene_change(&mut self) { (hooks().collab_before_scene_change)(self) }
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn project_classes_changed(&mut self) { (hooks().project_classes_changed)(self) }
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub fn refresh_project_rules(&mut self) { (hooks().refresh_project_rules)(self) }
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

    /// The models that are shown changed: the labels of elements that were read say again what
    /// those elements are (a label of a model that came finds its element, one of a model that
    /// went is not drawn).
    pub fn retag_read_labels(&mut self) {
        if self.document.all_labels().any(|(_, l)| l.read.is_some()) {
            self.tag_plans();
        }
    }

    /// The height of the work plane and how high a storey reaches from it: the level of the floor
    /// plan shown, else the level nearest 0; the storey up to the next level, else [`STOREY`].
    pub fn work_plane(&self) -> (f64, f64, Option<String>) {
        (hooks().work_plane)(self)
    }

    /// Handles a message: the update loop of the application, which the core calls into.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        (hooks().update)(self, message)
    }

    /// A save to `path` of a modelled project kept in Git: its base file, its options' and
    /// variants' files, and a commit of them. `None` when the save is an ordinary one (the
    /// project is not kept in Git, the file is no IFCX, or in the browser).
    pub(crate) fn save_design_options(&mut self, path: &std::path::Path) -> Option<Task<Message>> {
        (hooks().save_design_options)(self, path)
    }

    /// Takes over the elements an IFCX file this viewer wrote defines (`model` was just loaded),
    /// and shows them; a definition that cannot be read is left out.
    pub(crate) fn adopt_elements(&mut self, model: &Model) {
        (hooks().adopt_elements)(self, model)
    }

    /// A bar is picked: the members of its reinforcement are selected with it.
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

    /// Gives the selected join the recipe of type `id` of the library, sizes and all (a cut stays a
    /// cut, and a join of members takes no cut). `line` is what the type says of the edges of
    /// planar elements: a type with a finish is one for a line join, any other for members.
    /// `stiffness` is the type's rotational stiffness, where it has one.
    pub fn set_join_recipe(&mut self, id: &str, kind: ConnectionKind, line: bim_core::LineJoin, stiffness: Option<f64>) {
        (hooks().set_join_recipe)(self, id, kind, line, stiffness)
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
    /// between two members, or between two planar elements where the join is one of those, with
    /// the one the join is of now picked (none when its sizes are its own).
    pub fn join_type_picker(&self, p: Palette, l: Language, now: &bim_core::ConnectionDef) -> Element<'static, Message> {
        (hooks().join_type_picker)(self, p, l, now)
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
