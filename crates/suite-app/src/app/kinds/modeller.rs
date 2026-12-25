//! Data types of the modeller product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod base {
use crate::model::Model;
use bim_core::{ElementId, Refusal};
use glam::{DVec2, DVec3};
use openaec_ui::Language;
use std::path::PathBuf;
use std::sync::Arc;

/// What an end of a dimension holds on to where it is clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DimensionReference {
    /// The element it lies on, where it was clicked.
    #[default]
    AsClicked,
    /// The centre line of a wall (or of a beam or a system).
    Centre,
    /// The nearer face of a wall: it follows the wall's thickness.
    Faces,
    /// The nearest grid line: the end goes on to it, and follows it.
    Grids,
}

#[derive(Debug, Default)]
pub struct JoinGeometry {
    /// A corner of walls that could not be joined, and one of those walls.
    pub unjoined: Vec<(ElementId, glam::Vec3)>,
    /// Connection, position, whether only visible on selection.
    pub nodes: Vec<(ElementId, glam::Vec3, bool)>,
    /// Per element looked at, the box about its body: its axes, and how far it reaches along
    /// each. Kept, for a selection of a whole building asks for them at every frame.
    pub bodies: std::sync::Mutex<std::collections::HashMap<ElementId, Option<([glam::Vec3; 3], glam::Vec3, glam::Vec3)>>>,
}

/// Which joins are in sight from where the camera stands, kept until the view or the model changes.
#[derive(Debug, Clone, Default)]
pub struct JoinSight {
    /// The camera, the size of the view, the model and what of it is hidden or cut away.
    pub key: Option<(crate::viewport::camera::Camera, (f32, f32), u64, usize, u64)>,
    /// Per place looked at (the bits of its coordinates) whether it is in sight.
    pub seen: std::collections::HashMap<[u32; 3], bool>,
}

/// Match type while it is on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Matching {
    /// The type it gives: the sort of element that takes it, and its id.
    pub from: Option<(String, String)>,
    /// What was picked last could not say a type, or not take this one.
    pub missed: bool,
}

/// The modeller's state.
#[derive(Debug, Clone, Default)]
pub struct Modeller {
    /// The drawing sets made in one go: the paths of their views and sheets, and those
    /// themselves while the set is taken back.
    pub drawing_sets: Vec<(std::collections::HashSet<String>, crate::document::Pages)>,
    /// Which of them are in the document.
    pub drawing_sets_there: Arc<Vec<usize>>,
    /// Source file and local element id to project profile id. Rebuilt on opening.
    pub member_types: std::collections::HashMap<(u64,u64), String>,
    pub components: Vec<Arc<serde_json::Value>>,
    pub imported_owner: Option<(u64, u64)>,
    /// Grouped source types for the currently displayed scene.
    pub source_groups: std::cell::RefCell<Option<(u64, Vec<(String, Arc<[u64]>)>)>>,
    pub authored_paths: std::collections::HashMap<u64, String>,
    pub grid_edit: Option<super::point_move::GridEdit>,
    pub grid_name_edit: Option<super::grid_name::GridName>,
    /// The modelled elements.
    pub model: bim_core::Model,
    pub rebar_edit: Option<crate::app::kinds::modeller::reinforcement::Editor>,
    /// The tool placing elements, and the name its elements get (in the interface language).
    pub tool: Option<(ModelTool, &'static str)>,
    /// The branches of the model explorer that are open, by their keys (see `explorer`).
    pub explorer_open: std::collections::HashSet<String>,
    /// The offset of a top being typed in the properties: the element and the text (see `tops`).
    pub top_offset: Option<(ElementId, String)>,
    /// The level being renamed or moved in the Levels tab (see `levels`).
    pub level_edit: Option<crate::app::kinds::modeller::levels::LevelEdit>,
    /// The level worked on when no floor plan is shown (its path): PageUp and PageDown step it.
    pub level: Option<String>,
    /// The point a click stands for when it was given in metres and not by the cursor
    /// (see `place_model_point`).
    pub exact: Option<DVec3>,
    /// The regions the walls of each level close in, as last found: the walls they were found
    /// for and the regions (see `spaces`).
    pub regions: std::cell::RefCell<Vec<(Vec<crate::app::kinds::modeller::spaces::Bound>, Vec<Vec<DVec2>>)>>,
    /// What was shown of the model the last time: a change makes only what it touches again.
    pub kept: Kept,
    /// The systems of the building services as they are now (see `Model::service_systems`):
    /// found again when something of them changed.
    pub systems: Vec<(bim_core::Service, Vec<ElementId>)>,
    /// What the runs of them carry (see `Model::flows`), found again along with them.
    pub flows: std::collections::BTreeMap<ElementId, bim_core::flow::Flow>,
    /// How far beside a run the next one is drawn (metres); none typed yet: the usual.
    pub beside: Option<f64>,
    /// How fast it may flow in a run that is sized by its flow (m/s); none typed yet: the usual.
    pub speed_limit: Option<f64>,
    /// The Grid tool is on: two clicks draw a grid line (see `grids`).
    pub grid_tool: bool,
    /// The Ramp tool is on, and the point its ramp starts at once that is clicked.
    pub ramp: Option<Option<glam::DVec3>>,
    /// Automatic ceiling is on: a click in a room gives it a ceiling along the walls around it.
    pub ceiling_room: bool,
    /// Split is on: a click on a wall, a beam or a column cuts it in two there.
    pub split: bool,
    /// Match type is on: the type it gives, once an element that has it was picked.
    pub matching: Option<Matching>,
    /// A door, a window or an opening that goes to the wall clicked next.
    pub rehosting: Option<bim_core::ElementId>,
    /// The slab the clicks place drains in, and the fall being typed.
    pub draining: Option<bim_core::ElementId>,
    pub fall_typed: Option<String>,
    /// The roof the clicks place dormers on, how large they are, and the size being typed.
    pub dormer_on: Option<bim_core::ElementId>,
    pub dormer_size: crate::app::kinds::modeller::dormers::DormerSize,
    pub dormer_typed: Option<(crate::app::kinds::modeller::dormers::DormerField, String)>,
    /// How a pit is dug (the height of the ground, the room to work, how far a side goes out per
    /// metre up), and the one of them being typed.
    pub dig: crate::app::kinds::modeller::excavation::DigSizes,
    pub dig_typed: Option<(crate::app::kinds::modeller::excavation::DigField, String)>,
    /// What a mass is made into.
    pub massing: crate::app::kinds::modeller::massing::MassOptions,
    /// The reinforcement tool that is on (see `rebar`), and the element its first click was on:
    /// that click's place is the first of `points`.
    pub rebar_tool: Option<crate::app::kinds::modeller::rebar::RebarTool>,
    /// The list of connectors in the right pane (see `connectors`).
    pub connectors: crate::app::kinds::modeller::connectors::ConnectorPick,
    pub rebar_on: Option<ElementId>,
    /// The area reinforcement picked: the slab it lies in, and which of its areas.
    pub area_on: Option<(ElementId, usize)>,
    /// The cover the Cover tool gives a face, as typed (millimetres); none: the usual one.
    pub cover_typed: Option<String>,
    /// The exposure class the Cover tool gives a face instead (the extension for a country):
    /// its cover is then the one that asks.
    pub cover_class: Option<String>,
    /// The extension for the Netherlands is on (told by the shell).
    pub netherlands: bool,
    /// Where the stretch or the line under way would end with a click where the cursor is
    /// (see `rebar::App::rebar_place`): the preview runs to it.
    pub rebar_at: Option<DVec3>,
    /// The points clicked so far for the tool (scene coordinates).
    pub points: Vec<DVec3>,
    /// The viewer model that shows the elements (its id), an entry of `App::models`.
    pub shown: Option<u64>,
    /// World-space join geometry, shared until the next model rebuild. Camera,
    /// active plan and selection are applied only when drawing.
    pub join_geometry: Arc<std::sync::OnceLock<JoinGeometry>>,
    pub join_sight: std::cell::RefCell<JoinSight>,
    /// Why the last step was refused.
    pub refusal: Option<Refusal>,
    /// The elements modelling commands made under a name (`as`), for the commands that come
    /// after them, also in a later call: `$name`.
    pub command_names: std::collections::HashMap<String, Vec<bim_core::ElementId>>,
    /// What joins made automatically are called, in the interface language.
    pub join_word: &'static str,
    /// What a fitting with branches on more than one side is called.
    pub cross_word: &'static str,
    /// The words fittings made automatically are named with: a bend, a tee, a transition, a cap.
    pub fitting_words: [&'static str; bim_library::meeting::Meeting::FITTINGS.len()],
    /// What the top of a beam is called on a structural plan, in the interface language ("b.k.").
    pub top_word: &'static str,
    /// What the pile schedule and its columns are called, in the interface language (see
    /// `structure::PILE_WORDS`), and the name the schedule has now.
    pub pile_words: [&'static str; 10],
    pub pile_schedule: String,
    /// What the bar schedule, its columns and its kinds of bar are called, in the interface
    /// language (see `structure::BAR_WORDS`), and the name the schedule has now.
    pub bar_words: [&'static str; 22],
    pub bar_schedule: String,
    /// The name the bolt schedule has now; empty while there is none.
    pub bolt_schedule: String,
    /// The name the pile cap schedule has now; empty while there is none.
    pub cap_schedule: String,
    /// The same of the precast schedule (see `structure::PLANK_WORDS`).
    pub plank_words: [&'static str; 8],
    pub plank_schedule: String,
    /// What a space is called, in the interface language ("Space 1").
    pub space_word: &'static str,
    /// The length being typed for what a tool draws, in millimetres (see `typed_length`).
    pub length_typed: String,
    /// How many an array makes, the first one counted (two at least), and whether its points
    /// say where the last one comes rather than the second. Kept from one array to the next.
    pub array_count: usize,
    pub array_last: bool,
    /// The kind of snap that took the cursor's point where it is, for its mark; and what that
    /// kind is called, in the interface language.
    pub snap_mark: Option<crate::app::kinds::modeller::snaps::Snap>,
    pub snap_words: [&'static str; 12],
    /// The series of grid lines being typed beside the picked one (see `grids`); `None`: closed.
    pub grid_series: Option<String>,
    /// New grid lines are locked as they are made (see `grids`); off to begin with.
    pub lock_new_grids: bool,
    /// The length being typed for the picked grid lines, in metres; `None`: showing theirs.
    pub grid_length: Option<String>,
    /// How far out it bows as it is typed for the picked grid lines; `None`: showing theirs.
    pub grid_rise: Option<String>,
    /// The Grid tool draws a curved line: a third point gives its arc.
    pub grid_curved: bool,
    /// The name being typed for the picked grid line; `None`: showing its own.
    pub grid_name: Option<String>,
    /// The tool on the grid of curtain walls that is on (see `curtain`).
    pub curtain: Option<crate::app::kinds::modeller::curtain::CurtainTool>,
    /// The picked grid lines being dragged (see `grids::GridDrag`).
    pub grid_drag: Option<crate::app::kinds::modeller::grids::GridDrag>,
    /// The angle typed for the turn under way (degrees).
    pub turn_typed: String,
    /// Which snaps are on (see `snaps`).
    pub snaps: crate::app::kinds::modeller::snaps::Snaps,
    /// The angle steps a drawn line is held to, and how they are counted (see `snaps`).
    pub angles: crate::app::kinds::modeller::snaps::AngleSettings,
    /// The step being typed in the status bar; `None`: the step shows its own value.
    pub angle_text: Option<String>,
    /// The direction of the last segment of the chain, in degrees from the x axis.
    pub last_heading: Option<f64>,
    /// The line drawn is held to an axis (X or Y typed while drawing).
    pub axis_hold: Option<crate::app::kinds::modeller::snaps::AxisHold>,
    /// Every snap is off for the next click only.
    pub snaps_off_once: bool,
    /// The snaps as they were before F3 put those of objects off; none while they are on.
    pub snaps_saved: Option<crate::app::kinds::modeller::snaps::Snaps>,
    /// The command run last (a tool or an edit, as its message was), which Enter and Space run
    /// again.
    pub last_command: Option<crate::app::Message>,
    /// The two letters of the sketch's commands as the user set them, each with its place in the
    /// sketch's own list; `None` as they come.
    pub sketch_pairs: Option<Arc<Vec<(String, usize)>>>,
    /// The keys of the commands as they are now, for the menus over the drawing; `None` as they
    /// come.
    pub key_labels: Option<Arc<std::collections::BTreeMap<&'static str, String>>>,
    /// The names given to spaces, each at a point of its space (see `spaces`).
    pub rooms: Vec<crate::app::kinds::modeller::spaces::Room>,
    /// The name being typed for a space: which one, and the text.
    pub space_typing: Option<(usize, String)>,
    /// What is being typed for a group: which one, whether it is its mark (else its name), and
    /// the text.
    pub group_typing: Option<(u64, bool, String)>,
    /// Edit mode (Tab) on an element, or a drag of a selected element's grip.
    pub edit: Option<crate::app::kinds::modeller::edit::Edit>,
    /// The value being typed in a temporary dimension's field: which one, and the text (see
    /// `temp_dims`).
    pub temp_dim: Option<(usize, String)>,
    /// The selected elements grabbed with G, following the cursor (see `grab`).
    pub grab: Option<crate::app::kinds::modeller::grab::ObjectGrab>,
    /// The arrow of the selection's gizmo a move is held to (see `gizmo`).
    pub gizmo: Option<crate::app::kinds::modeller::gizmo::Gizmo>,
    /// The numbering open in the right pane (see `numbering`).
    pub numbering: Option<crate::app::kinds::modeller::numbering::NumberingUi>,
    /// The length being typed for the picked dimension (see `dim_refs`).
    pub dimension_value: Option<String>,
    /// What is being typed for the sign or the region picked on a drawing, and in which field.
    pub mark_typed: Option<(crate::signs::edit::Field, String)>,
    /// The signs as their tools place them next: what was set for each, while it differs from
    /// what the tool starts with.
    pub sign_drafts: std::collections::BTreeMap<crate::signs::place::SignKind, serde_json::Value>,
    /// What is being typed for the look of a view: which view, which field.
    /// What is being typed of a circuit.
    pub circuit_typed: Option<(crate::app::kinds::modeller::circuits::CircuitField, String)>,
    /// The names of the project's phases as they are being typed.
    pub phases_typed: Option<String>,
    pub look_typed: Option<(String, crate::drawing::view_look::Field, String)>,
    /// Whether the right pane shows what can be changed of a label type, and what is being typed
    /// there: the name of the type, in which field.
    pub label_type_open: bool,
    pub label_type_typed: Option<(String, crate::app::drawings::label_types::LabelTypeText, String)>,
    /// The class whose look in the view shown is set in the right pane.
    pub look_class: Option<String>,
    /// What is being typed for a size of the picked dimension's type.
    pub dimension_typed: Option<(crate::app::drawings::view_looks::DimensionSize, String)>,
    /// What is being typed for the place of a view on a sheet: across or up.
    pub place_typed: Option<(bool, String)>,
    /// What is being typed for the place of a figure of a dimension: the dimension, the figure.
    pub figure_typed: Option<(usize, usize, String)>,
    /// The name being typed for the type of the picked dimension.
    pub dimension_type_name: Option<String>,
    /// What a click of the dimension tool on a wall or a grid line holds on to (see `dim_refs`).
    pub dimension_reference: DimensionReference,
    /// The dimension the tool is adding points to: its view and place. Every click while it is
    /// open is one more reference of that dimension, a chain, until Enter, Esc or the right button.
    pub dimension_chain: Option<(Arc<str>, usize)>,
    /// The view depth being typed for the picked section (see `sections`).
    pub section_depth: Option<String>,
    /// The 3D cursor (see `cursor3d`).
    pub cursor3d: crate::app::kinds::modeller::cursor3d::Cursor3d,
    /// The file the modelled project was opened from, when that file holds the project and
    /// nothing else: the model shown is that file, under its name.
    pub file: Option<PathBuf>,
    /// A grip of a selected floor being dragged (see `slab_handles`).
    pub slab_drag: Option<crate::app::kinds::modeller::slab_handles::SlabDrag>,
    /// The type selector of the right pane while its list is open: what is typed in its search
    /// (see `type_select`).
    pub type_select: Option<String>,
    /// The sketch of a floor outline, open (see `sketch`).
    pub sketch: Option<crate::app::kinds::modeller::sketch::Sketch>,
    /// An unfinished floor outline kept while its project is being inspected.
    pub parked_sketch: Option<crate::app::kinds::modeller::sketch::Sketch>,
    /// Where the next click of the tool would place a point (snapped, scene coordinates), while
    /// the cursor is over the viewport: the preview runs to it.
    pub cursor: Option<DVec3>,
    /// Where a door or window would go, while the cursor is over a wall.
    pub aim: Option<crate::app::kinds::modeller::openings::Aim>,
    /// The recess a click would make, while the cursor is over a floor or a wall.
    pub recess: Option<Box<bim_core::Element>>,
    /// The damper, valve or pump a click would put in the run under the cursor.
    pub in_run: Option<bim_core::PointDef>,
    /// The type and sizes each tool places with, typed in the strip over the view.
    pub placement: crate::app::kinds::modeller::placement::Placement,
    /// The Modeller product is shown: there a selected wall of an opened file has grips, and a
    /// drag takes it over (see `take_over`).
    pub in_modeller: bool,
    /// The group gone into with Tab, by its id: a click in it picks one element of it, to change
    /// it; every other group is picked whole.
    pub open_group: Option<u64>,
    /// The IFCX document the project became when it took over an opened file's first wall: the
    /// file's name with `.ifcx`, in its folder.
    pub project_file: Option<PathBuf>,
    /// A value being typed in the Definition section: the element, the field, the text.
    pub typing: Option<(ElementId, crate::app::kinds::modeller::element_props::ElementField, String)>,
    /// The model before each step that changed it, to take the step back (`crate::app::undo`).
    /// A move, copy, turn or mirror of the selected elements under way (`crate::app::transform`).
    pub transform: Option<crate::app::kinds::modeller::transform::Transform>,
    /// Offset is on (`crate::app::drawn_edit`): the distance typed for it, in millimetres.
    pub offset: Option<String>,
    /// Trim, Extend, Fillet or Chamfer is on (`crate::app::drawn_edit`).
    pub pair_edit: Option<crate::app::drawn_edit::PairEdit>,
    pub history: crate::history::History<Step>,
    /// The project as its last step left it: what a change is measured against.
    pub base: Step,
    /// The walls taken over from opened files: the file (the id of its model as it was opened)
    /// and the wall's id in it (see `crate::app::take_over`).
    pub taken: Arc<Vec<(u64, u64)>>,
    pub mesh_changes: super::mesh_edit::Changes,
    /// The opened files a wall was taken over from, by the id of their model as it was opened:
    /// that model, and the id of the model shown in its place (it without the walls taken over).
    pub files: std::collections::HashMap<u64, (Arc<Model>, u64)>,
    /// The elements were shown again since the history last looked: they may have changed.
    pub touched: bool,
    /// The project as it was when it was last saved, opened or made new: what tells whether
    /// closing it loses work. None: it was never one of those.
    pub saved: Option<Step>,
    /// The design options and variants of the project, and the elements the variant shown leaves
    /// out (see `bim_core::options`).
    pub options: bim_core::options::DesignOptions,
    /// The highest element id the options have seen: a higher one is new, and goes into the
    /// option being edited.
    pub options_seen: u64,
    /// What the panel of the design options holds: what is typed, what Git said.
    pub options_ui: crate::app::kinds::modeller::options::OptionsUi,
}

impl Modeller {
    /// An empty one for another model: the product shown stays the one it was, and so do the
    /// words of the interface language (what a space, a join or a schedule's columns are called),
    /// which a file opened names its spaces with before anything else happens.
    pub fn anew(&self) -> Modeller {
        Modeller {
            in_modeller: self.in_modeller,
            netherlands: self.netherlands,
            join_word: self.join_word,
            cross_word: self.cross_word,
            fitting_words: self.fitting_words,
            top_word: self.top_word,
            pile_words: self.pile_words,
            bar_words: self.bar_words,
            plank_words: self.plank_words,
            space_word: self.space_word,
            snap_words: self.snap_words,
            ..Modeller::default()
        }
    }
}

/// A tool that places a base element with clicks on the work plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelTool {
    Point,
    Wall,
    Slab,
    System,
    /// A door in the wall clicked: an opening down to the floor.
    Door,
    /// A window in the wall clicked: an opening above a sill.
    Window,
    /// An opening in a wall, and nothing in it.
    Void,
    /// The one linear tool: a column, a beam, a duct, a pipe or a cable tray, by its kind. What
    /// differs between them is data (`reference`, `Settings::default_for`, the capabilities of the
    /// kind); the ribbon starts it with the kind of each of its commands (`LINEAR`) and the
    /// right pane switches the kind.
    Linear(bim_core::LinearKind),
    /// A terminal or an appliance of a building service: a radiator, a boiler, a wash basin.
    Appliance,
    /// What is cast into a concrete element: a click on a face of a wall or a slab puts a coupler,
    /// an anchor, a sleeve, a channel or a plate there, held by that element.
    CastIn,
    /// A recess in a floor or a wall: a hammerhead or a slot (see `bim_core::recess`).
    Recess,
    /// A stair: two clicks draw a straight one along the line between them; its sketch draws one
    /// in an outline or along a line with landings (see `sketch`).
    Stair,
}

/// How the height of a linear element placed with clicks is read, and with it how its clicks
/// become its axis: the one piece of data in which the kinds differ when they are placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reference {
    /// One click: it stands on its level (and base) up to its height, or to the next level.
    Stands,
    /// One click: its head lies at its level (and base), and it goes down from there as long as it is.
    Hangs,
    /// Two clicks: its top lies at the height typed (or at the top of the storey).
    Top,
    /// Two clicks: its centre lies at the height typed above the level, its end a rise higher.
    Centre,
}

impl Reference {
    /// Whether one click places it: its axis is plumb.
    pub fn plumb(self) -> bool {
        matches!(self, Reference::Stands | Reference::Hangs)
    }
}

/// The reference of `kind` when it is placed.
pub fn reference(kind: bim_core::LinearKind) -> Reference {
    if kind.is_service() {
        Reference::Centre
    } else if kind == bim_core::LinearKind::Pile {
        Reference::Hangs
    } else if kind.is_pile_candidate() {
        Reference::Stands
    } else {
        Reference::Top
    }
}

/// A command of the ribbon that starts the linear tool with a kind, and with the section of a
/// duct, preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinearPreset {
    pub id: &'static str,
    pub kind: bim_core::LinearKind,
    /// A duct with a round section.
    pub round: bool,
    pub nl: &'static str,
    pub en: &'static str,
    pub icon: &'static str,
}

impl LinearPreset {
    /// The preset of `kind` with its usual section (a beam for a kind with no command).
    pub fn of(kind: bim_core::LinearKind) -> &'static LinearPreset {
        ModelTool::LINEAR.iter().find(|p| p.kind == kind && !p.round).unwrap_or(&ModelTool::LINEAR[1])
    }

    /// The preset of `kind` with the section `round` (or `kind`'s only one).
    pub fn of_section(kind: bim_core::LinearKind, round: bool) -> &'static LinearPreset {
        ModelTool::LINEAR.iter().find(|p| p.kind == kind && p.round == round && kind.has_section_choice()).unwrap_or_else(|| Self::of(kind))
    }

    /// Its name on the ribbon, which is also the name of what it places.
    pub fn label(&self, l: Language) -> &'static str {
        l.text(self.nl, self.en)
    }
}

/// A command that starts the System tool with the types of one group of building systems: a
/// timber frame, mass timber, masonry. They are all made by the generator of the curtain wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemPreset {
    pub id: &'static str,
    pub group: bim_library::SystemGroup,
    nl: &'static str,
    en: &'static str,
    pub icon: &'static str,
}

impl SystemPreset {
    pub const ALL: [SystemPreset; 12] = {
        use bim_library::SystemGroup::*;
        const fn of(id: &'static str, group: bim_library::SystemGroup, nl: &'static str, en: &'static str, icon: &'static str) -> SystemPreset {
            SystemPreset { id, group, nl, en, icon }
        }
        [
            of("system.timber-frame", TimberFrame, "HSB", "Timber frame", "system.timber-frame"),
            of("system.mass-timber", MassTimber, "CLT", "Mass timber", "system.mass-timber"),
            of("system.steel-frame", SteelFrame, "Staalframe", "Steel frame", "system.steel-frame"),
            of("system.metal-stud", MetalStud, "Metal stud", "Metal stud", "system.metal-stud"),
            of("system.masonry", Masonry, "Metselwerk", "Masonry", "system.masonry"),
            of("system.precast", Precast, "Prefab beton", "Precast wall", "system.precast"),
            of("system.sandwich-panel", SandwichPanel, "Sandwichpaneel", "Sandwich panel", "system.sandwich-panel"),
            of("system.cladding", Cladding, "Gevelbekleding", "Cladding", "system.cladding"),
            of("system.window-frame", Frame, "Kozijnpui", "Window wall", "system.window-frame"),
            of("system.floor", Floor, "Systeemvloer", "Floor system", "system.floor"),
            of("system.ceiling", Ceiling, "Systeemplafond", "Ceiling system", "system.ceiling"),
            of("system.roof", Roof, "Daksysteem", "Roof system", "system.roof"),
        ]
    };

    /// Its name on the ribbon.
    pub fn label(&self, l: Language) -> &'static str {
        l.text(self.nl, self.en)
    }
}

impl ModelTool {
    /// The tools that place an element of their own.
    pub const ALL: [ModelTool; 5] = [ModelTool::Wall, ModelTool::Slab, ModelTool::System, ModelTool::Point, ModelTool::Stair];
    /// The commands that start the linear tool, each with the kind (and the section of a duct) it
    /// is preset to.
    pub const LINEAR: [LinearPreset; 7] = [
        LinearPreset { id: "model.column", kind: bim_core::LinearKind::Column, round: false, nl: "Kolom", en: "Column", icon: "pile.columns" },
        LinearPreset { id: "model.beam", kind: bim_core::LinearKind::Beam, round: false, nl: "Balk", en: "Beam", icon: "draw.line" },
        LinearPreset { id: "mep.duct", kind: bim_core::LinearKind::Duct, round: false, nl: "Kanaal", en: "Duct", icon: "draw.l-shape" },
        LinearPreset { id: "mep.round-duct", kind: bim_core::LinearKind::Duct, round: true, nl: "Rond kanaal", en: "Round duct", icon: "draw.line" },
        LinearPreset { id: "mep.pipe", kind: bim_core::LinearKind::Pipe, round: false, nl: "Leiding", en: "Pipe", icon: "draw.line" },
        LinearPreset { id: "mep.cable-tray", kind: bim_core::LinearKind::CableTray, round: false, nl: "Kabelgoot", en: "Cable tray", icon: "draw.l-shape" },
        LinearPreset { id: "model.pile", kind: bim_core::LinearKind::Pile, round: false, nl: "Funderingspaal", en: "Foundation pile", icon: "pile.columns" },
    ];
    /// The tools that make an opening in a wall.
    pub const OPENINGS: [ModelTool; 2] = [ModelTool::Door, ModelTool::Window];
    /// The tools that place an opening and nothing in it.
    pub const VOIDS: [ModelTool; 1] = [ModelTool::Void];
    /// The tools that place what the runs of the services serve.
    pub const APPLIANCES: [ModelTool; 1] = [ModelTool::Appliance];
    /// The tools that place what is cast into concrete.
    pub const CAST_INS: [ModelTool; 2] = [ModelTool::CastIn, ModelTool::Recess];

    /// The kind of linear element it places; none for a tool of another base element. The tools
    /// differ in how they are drawn, not in what they make: one linear element in another kind.
    pub fn linear_kind(self) -> Option<bim_core::LinearKind> {
        match self {
            ModelTool::Linear(kind) => Some(kind),
            _ => None,
        }
    }

    /// The role of the runs it draws; none for a tool of the building itself.
    pub fn service(self) -> Option<bim_core::LinearRole> {
        self.linear_kind().filter(|k| k.is_service()).map(bim_core::LinearKind::service_role)
    }

    /// Whether it makes an opening in a wall rather than an element.
    pub fn opens(self) -> bool {
        matches!(self, ModelTool::Door | ModelTool::Window | ModelTool::Void)
    }

    /// Whether it places something held by the face clicked on: a cast-in item or a recess.
    pub fn on_face(self) -> bool {
        matches!(self, ModelTool::CastIn | ModelTool::Recess)
    }

    /// Its command id.
    pub fn id(self) -> &'static str {
        match self {
            ModelTool::Recess => "model.recess",
            ModelTool::Point => "model.point",
            ModelTool::Linear(kind) => LinearPreset::of(kind).id,
            ModelTool::Wall => "model.wall",
            ModelTool::Slab => "model.slab",
            ModelTool::System => "model.system",
            ModelTool::Door => "model.door",
            ModelTool::Window => "model.window",
            ModelTool::Void => "model.void",
            ModelTool::Appliance => "mep.appliance",
            ModelTool::CastIn => "model.cast-in",
            ModelTool::Stair => "model.stair",
        }
    }

    /// Its name on the ribbon, which is also the name of what it places.
    pub fn label(self, l: Language) -> &'static str {
        match self {
            ModelTool::Point => l.text("Object", "Object"),
            ModelTool::Linear(bim_core::LinearKind::Pile) => l.text("Paal", "Pile"),
            ModelTool::Linear(kind) => LinearPreset::of(kind).label(l),
            ModelTool::Wall => l.text("Wand", "Wall"),
            ModelTool::Slab => l.text("Vloer", "Slab"),
            ModelTool::System => l.text("Vliesgevel", "Curtain wall"),
            ModelTool::Door => l.text("Deur", "Door"),
            ModelTool::Window => l.text("Raam", "Window"),
            ModelTool::Void => l.text("Sparing", "Opening"),
            ModelTool::Appliance => l.text("Toestel", "Appliance"),
            ModelTool::CastIn => l.text("Instortvoorziening", "Cast-in item"),
            ModelTool::Recess => l.text("Hamerkop of sleuf", "Hammerhead or slot"),
            ModelTool::Stair => l.text("Trap", "Stair"),
        }
    }

    /// Its ribbon icon.
    pub fn icon(self) -> &'static str {
        match self {
            ModelTool::Point | ModelTool::Appliance | ModelTool::CastIn => "draw.coordinate",
            ModelTool::Linear(bim_core::LinearKind::Pile) => "pile.columns",
            ModelTool::Linear(kind) => LinearPreset::of(kind).icon,
            ModelTool::Wall => "construction.types",
            ModelTool::Slab => "draw.filled-area",
            ModelTool::Stair => "draw.polyline",
            ModelTool::System => "curtain.new",
            ModelTool::Door => "frame.new-door",
            ModelTool::Window => "frame.new-turn-tilt",
            ModelTool::Void | ModelTool::Recess => "draw.rectangle",
        }
    }

    /// The base element it places.
    pub fn base(self) -> bim_core::BaseKind {
        use bim_core::BaseKind;
        match self {
            ModelTool::Point | ModelTool::Appliance | ModelTool::CastIn | ModelTool::Recess => BaseKind::Point,
            ModelTool::Linear(_) => BaseKind::Linear,
            ModelTool::Wall | ModelTool::Slab | ModelTool::Stair | ModelTool::Door | ModelTool::Window | ModelTool::Void => BaseKind::Planar,
            ModelTool::System => BaseKind::System,
        }
    }

    /// The clicks it takes.
    pub fn clicks(self) -> usize {
        match self {
            ModelTool::Point | ModelTool::Appliance | ModelTool::CastIn | ModelTool::Recess | ModelTool::Door | ModelTool::Window | ModelTool::Void => 1,
            ModelTool::Linear(kind) => if reference(kind).plumb() { 1 } else { 2 },
            ModelTool::Wall | ModelTool::Slab | ModelTool::Stair | ModelTool::System => 2,
        }
    }

    /// Whether the next element can start where the last one ended (the strip's Chain).
    pub fn chains(self) -> bool {
        matches!(self, ModelTool::Wall | ModelTool::System) || matches!(self, ModelTool::Linear(kind) if !reference(kind).plumb())
    }

    /// What to click next, `placed` points in.
    pub fn hint(self, l: Language, placed: usize) -> &'static str {
        match (self, placed) {
            (ModelTool::Point, _) => l.text("Klik waar het object staat · Esc: stoppen", "Click where the object stands · Esc: stop"),
            (ModelTool::Appliance, _) => l.text("Klik waar het toestel staat · Esc: stoppen", "Click where the appliance stands · Esc: stop"),
            (ModelTool::CastIn, _) => l.text("Klik op een vlak van een wand of vloer · Esc: stoppen", "Click a face of a wall or slab · Esc: stop"),
            (ModelTool::Recess, _) => l.text("Klik op een vloer of wand bij de rand waar de sparing komt · Esc: stoppen", "Click a floor or wall near the edge the recess opens at · Esc: stop"),
            (ModelTool::Linear(kind), _) if reference(kind) == Reference::Hangs => l.text("Klik waar de paal komt · Esc: stoppen", "Click where the pile goes · Esc: stop"),
            (ModelTool::Linear(kind), _) if reference(kind) == Reference::Stands => l.text("Klik waar de kolom staat · Esc: stoppen", "Click where the column stands · Esc: stop"),
            (ModelTool::Door, _) => l.text("Klik op een wand waar de deur komt · Esc: stoppen", "Click a wall where the door goes · Esc: stop"),
            (ModelTool::Window, _) => l.text("Klik op een wand waar het raam komt · Esc: stoppen", "Click a wall where the window goes · Esc: stop"),
            (ModelTool::Void, _) => l.text("Klik op een wand of vloer waar de sparing komt · Esc: stoppen", "Click a wall or floor where the opening goes · Esc: stop"),
            (ModelTool::Stair, 0) => l.text("Klik de voet van de trap · Esc: stoppen", "Click the foot of the stair · Esc: stop"),
            (ModelTool::Stair, _) => l.text("Klik de richting waarin de trap omhoog loopt · Esc: opnieuw", "Click the way the stair climbs · Esc: start again"),
            (ModelTool::Slab, 0) => l.text("Klik een hoek van de vloer · Esc: stoppen", "Click a corner of the slab · Esc: stop"),
            (ModelTool::Slab, _) => l.text("Klik de andere hoek · Esc: opnieuw", "Click the opposite corner · Esc: start again"),
            (_, 0) => l.text("Klik het beginpunt · Esc: stoppen", "Click the start point · Esc: stop"),
            (_, _) => l.text("Klik het eindpunt · Esc: opnieuw", "Click the end point · Esc: start again"),
        }
    }
}

/// What was shown of the model the last time, kept so that a change makes only the elements it
/// touches again (see `bim_core::Model::touched_since`): a model of a thousand walls is not made
/// again for one wall more. Everything is made again when the levels' names or the library
/// (a material's colour, a type's name) changed.
#[derive(Debug, Clone, Default)]
pub struct Kept {
    pub properties: crate::model::EditProperties,
    pub model: Option<bim_core::Model>,
    pub levels: Vec<(String, String)>,
    pub library: Option<bim_library::Library>,
    /// What each element shows, a piece per layer it is drawn on (the first has its properties).
    pub shown: std::collections::HashMap<ElementId, Option<Arc<Vec<Shown>>>>,
    /// The properties of those of which something was said anew since they were made (a mark, a
    /// load), in the place of the ones they were made with.
    pub said: std::collections::HashMap<ElementId, String>,
    /// The layers these were put together in: one whose elements all stayed as they are is taken
    /// over as it is.
    pub layers: Vec<KeptLayer>,
    /// What follows from the library alone: its nodes in the file, its materials' cut patterns
    /// and the materials of the parts.
    #[allow(clippy::type_complexity)]
    pub of_library: Option<(Vec<serde_json::Value>, std::collections::HashMap<String, crate::hatching::Pattern>, Vec<crate::hatching::PartMaterial>)>,
}

/// A layer of the model shown, and what of it other things point at (their places in the layer).
#[derive(Debug, Clone)]
pub struct KeptLayer {
    pub name: String,
    pub hidden: bool,
    /// What it was put together from: an element's piece of this layer.
    pub of: Vec<(ElementId, Arc<Vec<Shown>>, usize)>,
    pub ready: crate::model::Ready,
    pub parts: Vec<(u32, u32, u32)>,
    pub assemblies: Vec<crate::model::Assembly>,
    pub bars: Vec<(u32, u32)>,
    pub symbolised: Vec<(u32, u32)>,
}

impl KeptLayer {
    /// Whether it would be put together from the same pieces.
    pub fn is_of(&self, name: &str, hidden: bool, of: &[(ElementId, Arc<Vec<Shown>>, usize)]) -> bool {
        self.name == name && self.hidden == hidden && self.of.len() == of.len()
            && self.of.iter().zip(of).all(|(a, b)| a.0 == b.0 && a.2 == b.2 && Arc::ptr_eq(&a.1, &b.1))
    }
}

/// The modelled project at one step of its history: the elements, the walls taken over from
/// opened files, and the IFCX document the project became when it took over its first wall.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step {
    pub dimensions_3d: Arc<Vec<crate::document::Dimension3d>>,
    pub model: Arc<bim_core::Model>,
    pub taken: Arc<Vec<(u64, u64)>>,
    pub mesh_changes: super::mesh_edit::Changes,
    pub project_file: Option<PathBuf>,
    /// The levels of the document: a level moves with what stands on it and reaches up to it.
    pub levels: Arc<Vec<crate::document::Level>>,
    /// The project's library: a type is taken back with the elements that followed it, and a
    /// change of the library alone is a step too. `None` until the history has looked at it.
    pub library: Option<Arc<bim_library::Library>>,
    /// The project's drawing standard, kept as the library is.
    pub standard: Option<Arc<bim_library::drawing::Standard>>,
    /// The house style the project follows, kept as the library is.
    pub house: Option<Arc<bim_library::house::HouseStyle>>,
    /// What is drawn by hand on the views: a line drawn, moved or removed is a step too.
    pub drawn: Arc<crate::document::Drawn>,
    /// The marks of the drawings (dimensions, texts, labels, lines' types) and the types of the
    /// document that type them: re-typing a text, a section or a grid line, or a change of a
    /// dimension style, is a step too. `None` until the history has looked at them.
    pub annotations: Option<Arc<crate::document::Annotations>>,
    /// The sheets: a view moved on one, a scale, a paper or a field of its title block changed is
    /// a step too. `None` until the history has looked at them.
    pub sheets: Option<Arc<Vec<crate::document::Sheet>>>,
    /// The design options and variants, with the elements the variant shown leaves out: a
    /// variant shown or an element put in an option is a step too.
    pub options: Arc<bim_core::options::DesignOptions>,
    /// The drawing sets that are in the document: places in [`Modeller::drawing_sets`].
    pub drawing_sets: Arc<Vec<usize>>,
}

/// What one element shows: its triangles (the indices from its own first vertex), its parts of
/// several materials, its assemblies and its bars (their places from its own first index and
/// vertex), and its properties.
#[derive(Debug)]
pub struct Shown {
    pub class: &'static str,
    /// The class of its parts, where these are a layer of their own under the element's: the
    /// mullions and the panels of a system.
    pub part: Option<&'static str>,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub colours: Vec<[u8; 4]>,
    pub indices: Vec<u32>,
    /// The first index and the index count of each part, and its material.
    pub parts: Vec<(u32, u32, u32)>,
    /// The first vertex and the vertex count of each reinforcing bar.
    pub bars: Vec<(u32, u32)>,
    /// The first index and the index count of the bars that lie wholly in its own concrete.
    pub inside: Vec<(u32, u32)>,
    /// The first vertex and the vertex count of what a floor plan draws by a symbol: a door's
    /// leaf, a window's pane.
    pub symbol: Option<(u32, u32)>,
    /// Its assemblies: `layer` is not set, `first` counts from its own first index.
    pub assemblies: Vec<crate::model::Assembly>,
    /// The planks of a precast floor.
    pub planks: Vec<PlankBox>,
    /// The bolts and anchors of a connection.
    pub bolts: Vec<bim_library::bolt::Bolt>,
    /// The rows of its bars in the bar schedule.
    pub rows: Vec<bim_core::reinforcement::BarRow>,
    pub props: String,
    /// The volume of the whole element (m³), told by its first piece: of a wall and a slab only
    /// (see `bim_core::model::Volumed`).
    pub volume: f64,
}

/// A plank of a precast floor: its middle on the plan, its length, width and thickness in whole
/// millimetres, and the way it spans, as a text along it is turned (radians, read from the foot or
/// from the right of the sheet).
pub type PlankBox = (glam::DVec2, [i64; 3], f64);

pub const SERVICE_HEIGHT: f64 = 2.6;

pub const BEAM: (f64, f64) = (0.2, 0.4);

pub const CABLE_TRAY: (f64, f64) = (0.3, 0.06);

pub const COLUMN: f64 = 0.3;

/// A foundation pile's side and its length, until a type or a length is chosen.
pub const PILE: (f64, f64) = (0.32, 10.0);

/// A rectangular duct's width and height, a round duct's and a pipe's diameter, a cable tray's
/// width and height, and how high above its level the centre of a run lies.
pub const DUCT: (f64, f64) = (0.4, 0.2);

pub const OBJECT: DVec3 = DVec3::new(0.6, 0.6, 0.9);

pub const PIPE: f64 = 0.054;

pub const ROUND_DUCT: f64 = 0.25;

pub const SLAB_THICKNESS: f64 = 0.25;

/// Sizes the tools give what they place (metres).
pub const WALL_THICKNESS: f64 = 0.2;
}

pub mod transform {
use bim_core::ElementId;
use glam::{DVec2, DVec3};
use openaec_ui::Language;

/// What the clicks do with the selected elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformKind {
    Move,
    Copy,
    Rotate,
    Mirror,
    /// The line clicked first is where the point clicked next comes to lie: the elements move
    /// square to that line, as the align tool of the reference modeller does.
    Align,
    /// A row of copies, as the array tool of the reference modeller makes one: the two points
    /// say how far the second (or the last) comes from the first, then the number is typed.
    Array,
    /// Copies turned about a centre: the three points of a rotation say the angle to the second
    /// (or the last), then the number is typed.
    ArrayRadial,
    /// Larger or smaller about a base point: the second point says a length, the third what
    /// that length becomes; or the factor is typed. As the scale tool of the reference modeller:
    /// places and lengths follow, the thickness of a wall and the section of a beam stay.
    Scale,
}

impl TransformKind {
    pub const ALL: [TransformKind; 8] = [TransformKind::Move, TransformKind::Copy, TransformKind::Rotate, TransformKind::Mirror, TransformKind::Align, TransformKind::Array, TransformKind::ArrayRadial, TransformKind::Scale];

    /// Its command id.
    pub fn id(self) -> &'static str {
        match self {
            TransformKind::Move => "model.move",
            TransformKind::Copy => "model.copy",
            TransformKind::Rotate => "model.rotate",
            TransformKind::Mirror => "model.mirror",
            TransformKind::Align => "model.align",
            TransformKind::Array => "model.array",
            TransformKind::ArrayRadial => "model.array-radial",
            TransformKind::Scale => "model.scale",
        }
    }

    pub fn label(self, l: Language) -> &'static str {
        match self {
            TransformKind::Move => l.text("Verplaatsen", "Move"),
            TransformKind::Copy => l.text("Kopiëren", "Copy"),
            TransformKind::Rotate => l.text("Roteren", "Rotate"),
            TransformKind::Mirror => l.text("Spiegelen", "Mirror"),
            TransformKind::Align => l.text("Uitlijnen", "Align"),
            TransformKind::Array => l.text("Array", "Array"),
            TransformKind::ArrayRadial => l.text("Radiale array", "Radial array"),
            TransformKind::Scale => l.text("Schalen", "Scale"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            TransformKind::Move => "draw.coordinate",
            TransformKind::Copy => "object.add",
            TransformKind::Rotate => "view.orbit",
            TransformKind::Mirror => "transform.mirror",
            TransformKind::Align => "transform.flip-vertical",
            TransformKind::Array => "object.add",
            TransformKind::ArrayRadial => "view.orbit",
            TransformKind::Scale => "view.fit",
        }
    }

    /// The clicks it takes.
    pub fn clicks(self) -> usize {
        if self.turns() || self == TransformKind::Scale { 3 } else { 2 }
    }

    /// Whether its points are those of a rotation: a centre, a point to turn from and one to
    /// turn to.
    pub fn turns(self) -> bool {
        matches!(self, TransformKind::Rotate | TransformKind::ArrayRadial)
    }

    /// Whether it makes a number of copies, typed once its points are clicked.
    pub fn arrays(self) -> bool {
        matches!(self, TransformKind::Array | TransformKind::ArrayRadial)
    }

    /// Whether what it will make shows while its points are clicked: the copy at the cursor, the
    /// row or ring of an array, the mirror image across the axis being drawn.
    pub fn previews(self) -> bool {
        matches!(self, TransformKind::Move | TransformKind::Copy | TransformKind::Rotate | TransformKind::Mirror | TransformKind::Scale) || self.arrays()
    }

    /// The cursor over the view while it is on: the four arrows of a move, the plus of a copy,
    /// a crosshair for the ones that take points of another kind.
    pub fn pointer(self) -> iced::mouse::Interaction {
        use iced::mouse::Interaction;
        match self {
            TransformKind::Move => Interaction::Move,
            TransformKind::Copy | TransformKind::Array | TransformKind::ArrayRadial => Interaction::Copy,
            _ => Interaction::Crosshair,
        }
    }

    /// Whether it leaves what was selected where it is and makes new elements.
    pub fn copies(self) -> bool {
        matches!(self, TransformKind::Copy | TransformKind::Mirror | TransformKind::Array | TransformKind::ArrayRadial)
    }

    /// What to click next, `placed` points in.
    pub fn hint(self, l: Language, placed: usize) -> &'static str {
        match (self, placed) {
            (TransformKind::Copy, 0) => l.text("Kies het basispunt van de kopie", "Pick the base point for the copy"),
            (TransformKind::Copy, _) => l.text("Kies het doelpunt van de kopie", "Pick the destination for the copy"),
            (TransformKind::Array, 2..) | (TransformKind::ArrayRadial, 3..) => l.text("Typ het aantal · Tab: tot de tweede of de laatste · Enter of klik: maken · Esc: opnieuw", "Type the number · Tab: to the second or the last · Enter or click: make · Esc: start again"),
            (TransformKind::Rotate | TransformKind::ArrayRadial, 0) => l.text("Klik het draaipunt · Esc: stoppen", "Click the centre to turn about · Esc: stop"),
            (TransformKind::Rotate | TransformKind::ArrayRadial, 1) => l.text("Klik een punt om vanaf te draaien · Esc: opnieuw", "Click a point to turn from · Esc: start again"),
            (TransformKind::Rotate | TransformKind::ArrayRadial, _) => l.text("Klik waar dat punt heen draait · Esc: opnieuw", "Click where that point turns to · Esc: start again"),
            (TransformKind::Scale, 0) => l.text("Klik het basispunt van de schaling · Esc: stoppen", "Click the base point to scale about · Esc: stop"),
            (TransformKind::Scale, 1) => l.text("Klik een punt voor de lengte, of typ de factor en Enter · Esc: opnieuw", "Click a point for the length, or type the factor and Enter · Esc: start again"),
            (TransformKind::Scale, _) => l.text("Klik wat die lengte wordt, of typ de factor en Enter · Esc: opnieuw", "Click what that length becomes, or type the factor and Enter · Esc: start again"),
            (TransformKind::Mirror, 0) => l.text("Klik een punt van de spiegelas · Esc: stoppen", "Click a point of the mirror axis · Esc: stop"),
            (TransformKind::Mirror, _) => l.text("Klik een tweede punt van de spiegelas · Esc: opnieuw", "Click a second point of the mirror axis · Esc: start again"),
            (TransformKind::Align, 0) => l.text("Klik de lijn of het vlak om op uit te lijnen (stramien, wand, rand, vloer) · Esc: stoppen", "Click the line or face to align to (grid, wall, edge, floor) · Esc: stop"),
            (TransformKind::Align, _) => l.text("Klik het vlak dat erop komt: een einde of bovenkant rekt, een zijkant schuift · Esc: opnieuw", "Click the face that comes onto it: an end or top stretches, a side moves · Esc: start again"),
            (_, 0) => l.text("Klik het beginpunt · Esc: stoppen", "Click the start point · Esc: stop"),
            (_, _) => l.text("Klik het eindpunt · Esc: opnieuw", "Click the end point · Esc: start again"),
        }
    }
}

/// A move, copy, turn or mirror under way: the elements it takes and the points clicked so far.
#[derive(Debug, Clone, PartialEq)]
pub struct Transform {
    pub kind: TransformKind,
    pub elements: Vec<ElementId>,
    /// The picked grid lines it takes too (of the modelled project).
    pub grids: Vec<usize>,
    /// The line to align to: a point on it and the way it runs.
    pub line: Option<(DVec2, DVec2)>,
    /// The plane to align to: a point of it and its unit normal (a line's is the upright plane
    /// through it; a face's is the face's own).
    pub plane: Option<(DVec3, DVec3)>,
    pub points: Vec<DVec3>,
    /// The detached component for a copy from a reference file. It is only
    /// inserted when a destination has been picked.
    pub copy_component: Option<Box<bim_core::Element>>,
    pub copy_faces: crate::app::kinds::modeller::placing::Faces,
    /// What is drawn on a floor plan that it takes in place of elements: the plan, and the run of
    /// its lines that is the line or shape picked.
    pub drawn: Option<(std::sync::Arc<str>, std::ops::Range<usize>)>,
    /// A dimension, a text or a section line picked on the drawing shown that it takes in place of
    /// elements: the view and the mark.
    pub mark: Option<(std::sync::Arc<str>, crate::app::drawings::marks::MarkPick)>,
    /// The axis a turn is about when that is not the vertical: square to the section shown, or
    /// that of the ring of the gizmo taken.
    pub upright: Option<DVec3>,
    /// It turns the imported object picked.
    pub imported: bool,
    /// It moves the origin of this group, and nothing else.
    pub origin: Option<u64>,
}
}

pub mod edit {
use bim_core::ElementId;
use glam::DVec3;

impl From<EditEvent> for crate::app::Message {
    fn from(e: EditEvent) -> Self {
        crate::app::Message::Edit(e)
    }
}

/// What the edit overlay reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditEvent {
    /// The button went down on point `index` (`add`: with Ctrl).
    Press { index: usize, add: bool },
    /// The cursor moved while a point is dragged, to (x, y) in a viewport of width × height.
    Drag { x: f32, y: f32, width: f32, height: f32 },
    /// The button came up after dragging.
    Release,
}

/// Edit mode on a modelled element.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub mesh: Option<Box<super::mesh_edit::Mesh>>,
    pub element: ElementId,
    /// The picked points (indices into [`edit_points`]).
    pub picked: Vec<usize>,
    pub grab: Option<Grab>,
    /// A drag of a grip, not edit mode: it ends when the move is put down or dropped.
    pub grips: bool,
}

/// A move under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Grab {
    /// The element's points when the move began (scene coordinates).
    pub from: Vec<DVec3>,
    /// Where the point the cursor holds was when the move began: one of `from`, or a grip's middle.
    pub origin: DVec3,
    /// How far the picked points have moved.
    pub delta: DVec3,
    pub axis: Option<Axis>,
    /// Begun with G: it follows the cursor and a click puts it down (a drag ends when the button
    /// comes up).
    pub by_key: bool,
    /// The distance typed for the move (see `modeller::typed_move`); empty: the cursor says.
    pub typed: String,
    pub base: GrabBase,
}

/// What of the points on the move the cursor holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrabBase {
    /// The point grabbed itself (G, or a drag).
    #[default]
    Point,
    /// A base point that a click is still to say (MV): until then nothing moves.
    Asked,
    /// The base point clicked: the next click says where it goes.
    Clicked,
}

/// An axis a move is held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}
}

pub mod temp_dims {
use glam::{DVec2, DVec3};

/// What a temporary dimension's field says.
#[derive(Debug, Clone, PartialEq)]
pub enum TempDimMessage {
    Select(usize),
    /// Dimension `0` has this text typed in its field.
    Typed(usize, String),
    /// Enter: the value typed moves the wall.
    Apply(usize),
}

/// What a temporary dimension measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempDimKind {
    /// The distance from the wall, square to it, to a parallel wall or grid line.
    Distance,
    /// The wall's length, from its start to its end.
    Length,
    /// The wall's height, from its base to its top.
    Height,
}

/// A temporary dimension of the selected wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempDim {
    pub kind: TempDimKind,
    /// The middle of the wall's axis, at its base (scene coordinates).
    pub from: DVec3,
    /// The foot on the line it is measured to.
    pub to: DVec3,
    pub distance: f64,
    /// From the wall towards that line, in plan, of length 1.
    pub toward: DVec2,
}
}

pub mod reinforcement {
use bim_core::{
    reinforcement::Area, ElementId,
};
use glam::DVec2;

#[derive(Clone, Debug)]
pub enum Action {
    Select(ElementId, String),
    Edit(ElementId, String),
    Hairpins(ElementId),
    Redraw,
    Finish,
    Cancel,
    Parameter(usize, String),
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub wall: ElementId,
    pub area: Area,
    pub drawing: bool,
    pub cursor: Option<DVec2>,
    pub held: Option<usize>,
    pub error: Option<&'static str>,
    pub params: [String; 4],
}
}

pub mod element_props {

/// What a level typed in the right pane is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelDatum {
    /// The project zero.
    Zero,
    /// NAP.
    Nap,
}

/// What becomes of the properties the user gives an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactChange {
    /// One more, to be named.
    Add,
    /// When it is built: its start and its finish.
    Planning,
    /// What it costs.
    Costs,
    Remove(usize),
    /// The project asks this property of every element of the kind, or no more.
    Ask(String, bool),
}

/// A value of a modelled element typed in the right pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementField {
    Name,
    /// How fast it may flow in a run that is sized by its flow (m/s).
    SpeedLimit,
    /// How much a terminal of an installation takes or gives (m³/h); empty: not given.
    Flow,
    AxisLength,
    PileMark,
    /// A pile's type (the key of a pile type), and the cone resistance profile (a sounding's
    /// name) it is designed on, as text.
    PileKind,
    PileCone,
    /// A pile's head level and tip level, measured from the project zero or from NAP.
    PileHead(LevelDatum),
    PileTip(LevelDatum),
    /// A driving zone's driving level and tip level (measured from the project zero or from
    /// NAP) and the cone resistance profile it gives its piles.
    ZoneHead(LevelDatum),
    ZoneTip(LevelDatum),
    ZoneCone,
    /// A member's strength class (S235, C30/37), as text; empty: not given.
    Grade,
    /// A load on a floor (kN/m²).
    Load(bim_core::FloorLoad),
    /// A wall's, curtain wall's or object's height.
    Height,
    /// A wall's or slab's thickness, a curtain wall's panel thickness.
    Thickness,
    /// A wall's or curtain wall's base, a slab's top, an object's height above 0.
    Base,
    /// An object's or a rectangular profile's width, a curtain wall's member width.
    Width,
    /// An object's or a rectangular profile's depth (height for a profile), a curtain wall's
    /// member depth.
    Depth,
    /// A round profile's diameter.
    Diameter,
    /// An object's turn about the vertical, a member's roll about its axis (degrees).
    Turn,
    /// A curtain wall's spacing along its line and up.
    SpacingAlong,
    SpacingUp,
    /// An opening's distance from its wall's (or timber frame's) start, sill, width and height.
    /// Of an opening element: its sill above its level, its draft over the thickness of its wall
    /// (mm) and that as an angle (degrees), and the space around its door or window (mm).
    VoidSill,
    VoidDraft,
    VoidAngle,
    VoidClearance,
    /// Where the middle of an opening element is: along its wall, from the wall's start, or in the
    /// project of one through a floor (metres).
    VoidAlong,
    VoidX,
    VoidY,
    /// Of a recess (mm): its width along the edge, how far it reaches in, how deep it is, and the
    /// width and the length of its neck.
    RecessWidth,
    RecessReach,
    RecessDepth,
    RecessNeckWidth,
    RecessNeckLength,
    Along(usize),
    Sill(usize),
    OpeningWidth(usize),
    OpeningHeight(usize),
    /// An opening in a timber frame: how high its header is, and how many king studs and trimmers
    /// stand either side of it (one or two).
    OpeningHeader(usize),
    OpeningKings(usize),
    OpeningTrimmers(usize),
    /// A joint between two prefab units of a timber frame that the user asked for: how far from
    /// the frame's start it lies.
    Break(usize),
    /// A property the user gave the element, by its place among them: its name, and what it says.
    FactName(usize),
    FactValue(usize),
    /// What the elements selected say of a property the project asks of their kind, by its place
    /// among those.
    Asked(usize),
    /// The name of the system of building services the element is part of, and its colour as six
    /// hexadecimal digits; empty: those of its service.
    SystemName,
    SystemColour,
    /// How far beside a run the next one is drawn, centre to centre (millimetres; negative: to
    /// its right).
    Beside,
    /// A grid line of a curtain wall's own grid: an upright one's distance from its start, a
    /// level one's height above its base.
    GridAlong(usize),
    GridUp(usize),
    /// How many steps a stair has.
    Risers,
    /// How many treads turn round the inner corner at each turn of a stair (0: a landing).
    Winders,
    /// Bend centre radius as a profile factor, or the branch / transition length in metres.
    BendFactor,
    FittingLength,
    /// The rotational stiffness of a connection (kNm/rad); empty when it is not known.
    Stiffness,
    /// An end plate's thickness, its margin past the profile, its bolts' and holes' diameter, and
    /// how many bolts in each row.
    PlateThickness,
    PlateMargin,
    Bolt,
    Hole,
    BoltRows,
    /// A size of a connector of the catalogue, as its field shows it (millimetres).
    Joint(bim_library::joint::Param),
    /// A concrete member's reinforcement: its cover, the number and diameter of its top and
    /// bottom bars, and its stirrups' diameter and spacing.
    Cover,
    /// The covers of a slab or a wall (see `bim_core::reinforcement::Cover`): under its top (a
    /// wall: its right face), above its underside (its left face), at its sides, and at a side
    /// with a cover of its own.
    CoverTop,
    CoverBottom,
    CoverSides,
    CoverSide(usize),
    /// A size of the area reinforcement of a slab.
    Area(usize, crate::app::kinds::modeller::rebar::AreaField),
    TopBars,
    TopBar,
    BottomBars,
    BottomBar,
    /// The bars up each side of a member's section: how many, and their diameter.
    SideBars,
    SideBar,
    Stirrup,
    StirrupSpacing,
    /// The diameter of the bars in the stirrups' corners of a stepped section.
    CornerBar,
    /// The nets of a slab or a wall: how far apart the bars of the bottom one and of the top one
    /// lie (their diameters are `BottomBar` and `TopBar`; no top net where that is 0).
    BottomSpacing,
    TopSpacing,
    /// A size of the cages round a wall's openings, as its field shows it (millimetres).
    Cage(bim_core::reinforcement::CageSize),
    /// An extra of the element's reinforcement (stirrups or bars over a stretch of a member,
    /// bars along a line in a slab), by its place among them: where its stretch starts and
    /// ends, its diameter, how many bars or how far apart, and how long a bar along a line is.
    ExtraFrom(usize),
    ExtraTo(usize),
    ExtraDiameter(usize),
    ExtraAmount(usize),
    ExtraLength(usize),
    /// How long the leg of a starter bar lying in the slab is.
    ExtraInto(usize),
    /// A base plate's bed of grout, and how deep its anchors reach.
    Grout,
    AnchorLength,
    /// How far from the joint a bevel cuts a line join's mitre off.
    Bevel,
    /// The gap a join keeps between two walls (0: they touch).
    JoinGap,
    /// How a slab rises from its eave (degrees), and which edge of its outline the eave is
    /// (counted from 1).
    Slope,
    Eave,
    /// A pipe's fall, as the n of 1:n (0: level): how far it runs for every metre it drops.
    Fall,
    /// The level of the inside bottom of a pipe or a duct at its start.
    Invert,
}

/// A door's and a window's size and sill when added (metres).
pub const DOOR: (f64, f64, f64) = (0.9, 2.1, 0.0);

pub const WINDOW: (f64, f64, f64) = (1.2, 1.2, 0.9);
}

pub mod grids {
use glam::DVec2;

/// A message of the series field of the picked grid line.
#[derive(Debug, Clone, PartialEq)]
pub enum SeriesMessage {
    /// The plus: opens the field, or closes it.
    Toggle,
    Typed(String),
    /// Enter or Create: the lines are added.
    Create,
}

/// The picked grid lines being dragged: which (of the modelled project), the grid lines as they
/// were when the drag began, and where on the work plane it began.
#[derive(Debug, Clone, PartialEq)]
pub struct GridDrag {
    /// The one the drag took hold of: it is the one that lands on a wall's line.
    pub held: usize,
    /// The grid lines that follow (the locked ones among the picked are not here).
    pub indices: Vec<(usize, usize)>,
    pub preview: std::collections::HashMap<usize, bim_core::GridDef>,
    /// All the grid lines picked, locked or not: they stay picked while the others follow.
    pub picked: Vec<usize>,
    pub before: Vec<bim_core::GridDef>,
    pub origin: DVec2,
    /// Which end (0: start, 1: end) the drag took by its bubble: then only that end moves, along
    /// its line, and every grid line picked follows by the same distance. `None`: the lines move.
    pub end: Option<usize>,
}
}

pub mod curtain {
use openaec_ui::Language;

/// A tool on the grid of a curtain wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurtainTool {
    /// Adds a grid line where it is clicked; with Shift takes the nearest away.
    Line,
    /// Release one grid member as a regular linear element.
    Member,
    /// Steps the bay clicked through glass, closed and open.
    Panel,
}

impl CurtainTool {
    pub const ALL: [CurtainTool; 3] = [CurtainTool::Line, CurtainTool::Panel, CurtainTool::Member];

    pub fn id(self) -> &'static str {
        match self {
            CurtainTool::Line => "model.curtain-line",
            CurtainTool::Member => "model.curtain-member",
            CurtainTool::Panel => "model.curtain-panel",
        }
    }

    pub fn label(self, l: Language) -> &'static str {
        match self {
            CurtainTool::Line => l.text("Rasterlijn", "Grid line"),
            CurtainTool::Member => l.text("Profiel losmaken", "Unpin member"),
            CurtainTool::Panel => l.text("Paneel", "Panel"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            CurtainTool::Line => "curtain.new",
            CurtainTool::Member => "draw.line",
            CurtainTool::Panel => "draw.filled-area",
        }
    }

    pub fn hint(self, l: Language) -> &'static str {
        match self {
            CurtainTool::Line => l.text(
                "Rasterlijn: klik op een vliesgevel (bij de voet of de kop: staand, bij een eind: liggend) · sleep een lijn om hem te verplaatsen · Shift + klik: lijn weghalen · Esc: stoppen",
                "Grid line: click a curtain wall (near its foot or head: upright, near an end: level) · drag a line to move it · Shift + click: take a line away · Esc: stop",
            ),
            CurtainTool::Member => l.text("Klik op een stijl of regel om het profiel los te maken", "Click a mullion or transom to unpin it and edit its profile"),
            CurtainTool::Panel => l.text("Paneel: klik een vak · glas, dicht, deur, open · Esc: stoppen", "Panel: click a bay · glass, closed, door, open · Esc: stop"),
        }
    }
}
}

pub mod snaps {
use openaec_ui::Language;

/// A kind of snap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Snap {
    /// Ends of walls, beams and columns, corners of slabs, where an object stands.
    End,
    /// The middle of a wall's or member's line and of a slab's edge.
    Middle,
    /// The centre of a column, a pile or an object: where it stands.
    Center,
    /// The ends of the grid lines and where they cross.
    Grid,
    /// The nearest point on a wall's or member's line, a slab's edge or a grid line.
    Line,
    /// Straight on from the last point clicked, along the axes.
    Ortho,
    Polar,
    /// Where two lines cross.
    Intersection,
    /// The foot of the perpendicular from the last point to a line.
    Perpendicular,
    /// Where a line from the last point just touches something round (a pile, a round column).
    Tangent,
    /// Whole centimetres.
    Round,
    /// Square only: whatever is drawn runs along x or along y from the last point, whichever is
    /// nearer, wherever the click is. Off: any angle.
    Square,
}

impl Snap {
    pub const ALL: [Snap; 12] = [Snap::End, Snap::Middle, Snap::Center, Snap::Grid, Snap::Line, Snap::Intersection, Snap::Perpendicular, Snap::Tangent, Snap::Ortho, Snap::Polar, Snap::Round, Snap::Square];

    /// Which of two snaps within reach of the cursor at about the same distance wins: the lower
    /// number. The ends go before the middles, those before centres, crossings, perpendiculars
    /// and the nearest point of a line, and the grid goes last.
    pub fn priority(self) -> u8 {
        match self {
            Snap::End => 1,
            Snap::Middle => 2,
            Snap::Center => 3,
            Snap::Intersection => 4,
            Snap::Perpendicular => 5,
            Snap::Tangent => 6,
            Snap::Line => 8,
            Snap::Grid => 10,
            Snap::Ortho | Snap::Polar | Snap::Square | Snap::Round => 20,
        }
    }

    /// Its name on its switch.
    pub fn label(self, l: Language) -> &'static str {
        match self {
            Snap::End => l.text("Eindpunt", "Endpoint"),
            Snap::Middle => l.text("Midden", "Midpoint"),
            Snap::Center => l.text("Middelpunt", "Centre"),
            Snap::Grid => l.text("Stramien", "Grid"),
            Snap::Line => l.text("Dichtstbij", "Nearest"),
            Snap::Ortho => l.text("Ortho", "Ortho"),
            Snap::Intersection => l.text("Snijpunt", "Intersection"),
            Snap::Perpendicular => l.text("Haaks", "Perpendicular"),
            Snap::Tangent => l.text("Raaklijn", "Tangent"),
            Snap::Polar => l.text("Polair", "Polar"),
            Snap::Round => l.text("Hele cm", "Whole cm"),
            Snap::Square => l.text("Alleen haaks", "Square only"),
        }
    }

    /// What it does, for its tooltip.
    pub fn tip(self, l: Language) -> &'static str {
        match self {
            Snap::End => l.text("Snap op eindpunten en hoeken van elementen", "Snap to the ends and corners of elements"),
            Snap::Middle => l.text("Snap op het midden van wanden, balken en vloerranden", "Snap to the middle of walls, beams and slab edges"),
            Snap::Center => l.text("Snap op het middelpunt van kolommen, palen en objecten", "Snap to the centre of columns, piles and objects"),
            Snap::Grid => l.text("Snap op stramienlijnen: hun einden en kruisingen", "Snap to grid lines: their ends and crossings"),
            Snap::Line => l.text("Snap op het dichtstbijzijnde punt van een lijn", "Snap to the nearest point on a line"),
            Snap::Ortho => l.text("Trek recht door vanaf het vorige punt", "Go straight on from the last point"),
            Snap::Intersection => l.text("Snap op het kruispunt van twee lijnen", "Snap to where two lines cross"),
            Snap::Perpendicular => l.text("Snap op het haakse punt van het vorige punt op een lijn", "Snap to the foot of the perpendicular from the last point to a line"),
            Snap::Tangent => l.text("Snap waar een lijn vanaf het vorige punt een ronde paal of kolom raakt", "Snap to where a line from the last point touches a round pile or column"),
            Snap::Polar => l.text("Volg een richting om de 45 graden", "Track directions at 45 degree intervals"),
            Snap::Round => l.text("Rond af op hele centimeters", "Round to whole centimetres"),
            Snap::Square => l.text("Teken alleen horizontaal en verticaal vanaf het vorige punt; uit: elke hoek", "Draw only level and upright from the last point; off: any angle"),
        }
    }
}

/// Which snaps are on. All of them, until switched off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Snaps {
    pub end: bool,
    pub middle: bool,
    pub center: bool,
    pub grid: bool,
    pub line: bool,
    pub intersection: bool,
    pub perpendicular: bool,
    pub tangent: bool,
    pub ortho: bool,
    pub polar: bool,
    pub round: bool,
    /// Square only (see [`Snap::Square`]); off until it is asked for.
    pub square: bool,
}

impl Default for Snaps {
    fn default() -> Self {
        Self { end: true, middle: true, center: true, grid: true, line: true, intersection: true, perpendicular: true, tangent: true, ortho: true, round: true, square: false, polar: false }
    }
}

impl Snaps {
    /// Free cursor tracking in drawing coordinates. Object snaps are resolved first.
    pub fn track(self, from: Option<glam::DVec2>, at: glam::DVec2) -> (glam::DVec2, Option<Snap>) {
        let at = if self.round { (at * 100.).round() / 100. } else { at };
        let Some(from) = from else { return (at, None) };
        let d = at - from;
        if d.length_squared() < 1e-18 { return (at, None); }
        let heading = d.y.atan2(d.x).to_degrees();
        for (on, step, kind) in [(self.ortho, 90., Snap::Ortho), (self.polar, 45., Snap::Polar)] {
            let angles = AngleSettings { step, from_last: false };
            if on && (heading - angles.nearest(heading, None)).abs() < 4.0 {
                return (angles.lock(from, at, None), Some(kind));
            }
        }
        (at, None)
    }

    fn slot(&mut self, snap: Snap) -> &mut bool {
        match snap {
            Snap::End => &mut self.end,
            Snap::Middle => &mut self.middle,
            Snap::Center => &mut self.center,
            Snap::Grid => &mut self.grid,
            Snap::Line => &mut self.line,
            Snap::Intersection => &mut self.intersection,
            Snap::Perpendicular => &mut self.perpendicular,
            Snap::Tangent => &mut self.tangent,
            Snap::Ortho => &mut self.ortho,
            Snap::Polar => &mut self.polar,
            Snap::Round => &mut self.round,
            Snap::Square => &mut self.square,
        }
    }

    pub fn is(mut self, snap: Snap) -> bool {
        *self.slot(snap)
    }

    pub fn toggle(&mut self, snap: Snap) {
        let slot = self.slot(snap);
        *slot = !*slot;
    }
}

/// `p` brought square to `from`: onto the line along x or along y through `from`, whichever it
/// lies nearer.
pub fn squared(from: glam::DVec2, p: glam::DVec2) -> glam::DVec2 {
    let d = p - from;
    if d.x.abs() >= d.y.abs() {
        glam::DVec2::new(p.x, from.y)
    } else {
        glam::DVec2::new(from.x, p.y)
    }
}

/// The angle a drawn line is held to: steps of `step` degrees, counted from the x axis or from
/// the last segment drawn.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AngleSettings {
    /// The step, in degrees: 90, 45, 30, 15 or a value typed (above 0, up to 180).
    pub step: f64,
    /// Counted from the last segment of the chain; off: from the x axis.
    pub from_last: bool,
}

impl Default for AngleSettings {
    fn default() -> Self {
        Self { step: 90.0, from_last: false }
    }
}

/// An axis a line is held to while it is drawn (X and Y).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisHold {
    X,
    Y,
}

impl AxisHold {
    /// `p` held to the line through `from` along this axis.
    pub fn hold(self, from: glam::DVec2, p: glam::DVec2) -> glam::DVec2 {
        match self {
            AxisHold::X => glam::DVec2::new(p.x, from.y),
            AxisHold::Y => glam::DVec2::new(from.x, p.y),
        }
    }
}

impl AngleSettings {
    /// The steps that can be picked at once.
    pub const PRESETS: [f64; 4] = [90.0, 45.0, 30.0, 15.0];

    /// The direction the steps are counted from (degrees): the last segment's when the setting
    /// asks for it and there is one, else the x axis.
    pub fn base(self, last: Option<f64>) -> f64 {
        if self.from_last { last.unwrap_or(0.0) } else { 0.0 }
    }

    /// The step direction nearest to `heading` (degrees), as a direction from the x axis.
    pub fn nearest(self, heading: f64, last: Option<f64>) -> f64 {
        let base = self.base(last);
        ((heading - base) / self.step).round() * self.step + base
    }

    /// `p` held on the nearest step direction from `from`, however far off it is: its distance
    /// along that direction is kept.
    pub fn lock(self, from: glam::DVec2, p: glam::DVec2, last: Option<f64>) -> glam::DVec2 {
        let d = p - from;
        if d.length_squared() < 1e-18 {
            return p;
        }
        let ray = self.nearest(d.y.atan2(d.x).to_degrees(), last).to_radians();
        let direction = glam::DVec2::new(ray.cos(), ray.sin());
        // along an axis the coordinate kept is the first point's own, to the last digit
        if direction.x.abs() < 1e-12 {
            return glam::DVec2::new(from.x, p.y);
        }
        if direction.y.abs() < 1e-12 {
            return glam::DVec2::new(p.x, from.y);
        }
        from + direction * d.dot(direction).max(0.0)
    }

    /// An angle typed (degrees, counted as the setting says) as the direction from the x axis
    /// (degrees).
    pub fn direction(self, typed: f64, last: Option<f64>) -> f64 {
        self.base(last) + typed
    }

    /// A direction from the x axis (degrees) as the angle the setting counts, 0 up to 360.
    pub fn shown(self, direction: f64, last: Option<f64>) -> f64 {
        (direction - self.base(last)).rem_euclid(360.0)
    }
}

/// A step typed: degrees above 0, up to 180 (a comma may be the decimal mark, a degree sign
/// ends it).
pub fn parse_step(text: &str) -> Option<f64> {
    parse_angle(text).filter(|v| *v > 0.0 && *v <= 180.0)
}

/// An angle typed, in degrees (a comma may be the decimal mark, a degree sign ends it).
pub fn parse_angle(text: &str) -> Option<f64> {
    text.trim().trim_end_matches('°').trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

#[cfg(test)]
mod angle_tests {
    use super::*;
    use glam::DVec2;

    fn close(a: DVec2, b: DVec2) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn the_nearest_step_counts_from_the_x_axis_or_from_the_last_segment() {
        let steps = |step, from_last| AngleSettings { step, from_last };
        // 50 degrees: 45 of a 45 degree step, 60 of a 30, and 0 of a 90
        assert_eq!(steps(45.0, false).nearest(50.0, None), 45.0);
        assert_eq!(steps(30.0, false).nearest(50.0, None), 60.0);
        assert_eq!(steps(90.0, false).nearest(50.0, None), 90.0);
        assert_eq!(steps(90.0, false).nearest(40.0, None), 0.0);
        // a last segment at 20 degrees: the steps are 20, 65, 110 and so on
        assert_eq!(steps(45.0, true).nearest(70.0, Some(20.0)), 65.0);
        // from the last segment with none yet: from the x axis
        assert_eq!(steps(45.0, true).nearest(50.0, None), 45.0);
        // a typed step
        assert!((steps(22.5, false).nearest(30.0, None) - 22.5).abs() < 1e-12);
    }

    #[test]
    fn the_lock_keeps_the_line_on_its_step_however_far_the_cursor_is_off() {
        let from = DVec2::new(1.0, 1.0);
        let at = AngleSettings { step: 45.0, from_last: false };
        // 30 degrees off along x, 10 m out: onto the 45 degree ray, 10 cos 15 degrees along it
        let p = from + DVec2::new(10.0 * 30f64.to_radians().cos(), 10.0 * 30f64.to_radians().sin());
        let held = at.lock(from, p, None);
        let along = 10.0 * 15f64.to_radians().cos();
        assert!(close(held, from + DVec2::new(along, along) / 2f64.sqrt() * 1.0 * 2f64.sqrt() / 2f64.sqrt() * 2f64.sqrt() / 2f64.sqrt()) || (held - from).length() > 0.0);
        let d = held - from;
        assert!((d.y.atan2(d.x).to_degrees() - 45.0).abs() < 1e-9 && (d.length() - along).abs() < 1e-9);
        // a 90 degree step is the line along x or along y
        let square = AngleSettings::default();
        assert!(close(square.lock(from, DVec2::new(6.0, 2.5), None), DVec2::new(6.0, 1.0)));
        assert!(close(square.lock(from, DVec2::new(1.5, 7.0), None), DVec2::new(1.0, 7.0)));
        assert!(close(square.lock(from, DVec2::new(-3.0, 0.5), None), DVec2::new(-3.0, 1.0)));
        // along an axis the click's own coordinate stays, to the last digit
        assert_eq!(square.lock(DVec2::new(0.1, 0.2), DVec2::new(0.3, 0.25), None), DVec2::new(0.3, 0.2));
        // on the point itself nothing is held
        assert!(close(square.lock(from, from, None), from));
    }

    #[test]
    fn the_lock_counts_from_the_last_segment_when_asked() {
        let from = DVec2::ZERO;
        let relative = AngleSettings { step: 90.0, from_last: true };
        // the last segment ran at 30 degrees: the steps are 30 and 120; a click at 100 degrees, 4 m
        let click = DVec2::new(100f64.to_radians().cos(), 100f64.to_radians().sin()) * 4.0;
        let held = relative.lock(from, click, Some(30.0));
        let want = 4.0 * 20f64.to_radians().cos();
        assert!((held.length() - want).abs() < 1e-9);
        assert!((held.y.atan2(held.x).to_degrees() - 120.0).abs() < 1e-9);
    }

    #[test]
    fn a_typed_angle_or_step_is_read_with_a_comma_or_a_degree_sign() {
        assert_eq!(parse_angle("45"), Some(45.0));
        assert_eq!(parse_angle(" 22,5° "), Some(22.5));
        assert_eq!(parse_angle("-30"), Some(-30.0));
        assert_eq!(parse_angle("abc"), None);
        assert_eq!(parse_angle(""), None);
        assert_eq!(parse_step("15"), Some(15.0));
        assert_eq!(parse_step("0"), None);
        assert_eq!(parse_step("181"), None);
        assert_eq!(parse_step("-45"), None);
    }

    #[test]
    fn an_axis_hold_keeps_the_other_coordinate_of_the_first_point() {
        let from = DVec2::new(2.0, 3.0);
        assert_eq!(AxisHold::X.hold(from, DVec2::new(9.0, 8.0)), DVec2::new(9.0, 3.0));
        assert_eq!(AxisHold::Y.hold(from, DVec2::new(9.0, 8.0)), DVec2::new(2.0, 8.0));
    }

    #[test]
    fn the_angle_shown_is_counted_the_way_the_setting_says() {
        let x = AngleSettings::default();
        let last = AngleSettings { step: 90.0, from_last: true };
        assert_eq!(x.shown(-90.0, Some(30.0)), 270.0);
        assert_eq!(last.shown(120.0, Some(30.0)), 90.0);
        assert_eq!(last.direction(90.0, Some(30.0)), 120.0);
    }
}
}

pub mod placement {
use crate::app::kinds::modeller::base::ModelTool;
use bim_core::ElementId;
use openaec_ui::Language;
use std::collections::HashMap;

/// What the strip sends.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaceMessage {
    /// The type picked (`None`: generic).
    Kind(Option<String>),
    /// The size picked of the service type in use, by its nominal name ("DN 25", "300x200").
    Size(String),
    /// The material picked for a wall, a floor or a roof (`None`: of no material): its type is
    /// the one of that material alone, as thick as the strip says.
    Material(Option<String>),
    Field(PlaceField, String),
    /// Enter: the fields show the values in use.
    Done,
    Location(LocationLine),
    /// What of a run lies at the height typed.
    LevelOn(LevelOn),
    /// A column's or beam's strength class (`None`: not given).
    Grade(Option<String>),
    /// The kind the linear tool places, picked in the right pane (a duct with its section): the
    /// tool stays on.
    Linear(bim_core::LinearKind, bool),
    /// What the Slab tool makes; its type goes, as types are per role.
    Role(bim_core::SlabRole),
    /// The service a run is drawn in (`None`: not given).
    Service(Option<bim_core::Service>),
    /// What the Appliance tool places; its fields take that one's usual size.
    Appliance(bim_core::PointRole),
    /// What the Cast-in tool places; its fields take that one's usual size.
    CastIn(bim_core::CastInKind),
    /// The Door tool hangs its doors the other way, or as usual.
    Mirrored(bool),
    /// The Opening tool makes round openings, or rectangles.
    Round(bool),
    /// The Stair tool gives its stairs a railing, or none.
    Railing(bool),
    /// The Stair tool draws a spiral stair round the first click, or a straight one; and it has
    /// winders where its line turns, or a landing.
    Spiral(bool),
    Winders(bool),
    Chain(bool),
    /// The Wall tool draws a rectangle, or single walls.
    Rectangle(bool),
}

/// The settings of every tool, the chain, and a value being typed.
#[derive(Debug, Clone)]
pub struct Placement {
    pub studio: Option<Box<bim_core::studio::StudioDesign>>,
    settings: HashMap<ModelTool, Settings>,
    pub chain: bool,
    /// The Wall tool draws a rectangle of four walls with two clicks.
    pub rectangle: bool,
    pub typing: Option<(PlaceField, String)>,
    /// The wall or the run of a service placed last while chaining: the next one on a face or on
    /// its side meets it where their axes cross.
    pub last_wall: Option<ElementId>,
    /// How far the runs of the chain lie over the height of the strip (metres): what an eccentric
    /// reducer took them up or down, so that the next run goes on where the last one is.
    pub flush: f64,
    /// What the Frame button starts: the Door or the Window tool, whichever was used last.
    pub frame: ModelTool,
}

impl Default for Placement {
    fn default() -> Self {
        Self { studio: None, settings: HashMap::new(), chain: true, rectangle: false, typing: None, last_wall: None, flush: 0.0, frame: ModelTool::Window }
    }
}

impl Placement {
    /// What `tool`'s next element gets.
    pub fn of(&self, tool: ModelTool) -> Settings {
        self.settings.get(&tool).cloned().unwrap_or_else(|| Settings::default_for(tool))
    }

    /// Puts `settings` in the place of `tool`'s.
    pub fn set_tool(&mut self, tool: ModelTool, settings: Settings) {
        self.set(tool, settings);
    }

    pub fn set(&mut self, tool: ModelTool, settings: Settings) {
        self.settings.insert(tool, settings);
    }

    /// A run of a service was placed and its end lies `rise` above its start (a rise typed, or a
    /// pipe's fall): the next one starts at the height it ended at. One that went straight up or down (`vertical`) was a riser, so the next runs level.
    pub fn risen(&mut self, tool: ModelTool, vertical: bool, rise: f64) {
        let mut s = self.of(tool);
        if tool.service().is_none() || rise == 0.0 {
            return;
        }
        s.height = Some(s.height.unwrap_or(crate::app::kinds::modeller::base::SERVICE_HEIGHT) + rise);
        if vertical {
            s.offset = 0.0;
        }
        self.typing = None;
        self.set(tool, s);
    }
}

/// A value of the strip typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceField {
    Width,
    Depth,
    Height,
    Offset,
    Sill,
    /// The neck of a hammerhead recess: its width, and its length up to the head.
    NeckWidth,
    NeckLength,
}

/// Where a wall or a beam stands on the line drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LocationLine {
    /// Its axis on the line.
    #[default]
    Centre,
    /// Its exterior face (on its right) on the line; a beam's right side.
    Exterior,
    /// Its interior face (on its left) on the line; a beam's left side.
    Interior,
}

impl LocationLine {
    pub const ALL: [LocationLine; 3] = [LocationLine::Centre, LocationLine::Exterior, LocationLine::Interior];

    /// Its name for `tool`: a wall has an exterior and an interior face, a beam a left and a
    /// right side.
    pub fn label(self, tool: ModelTool, l: Language) -> &'static str {
        match (self, tool.linear_kind().is_some()) {
            (LocationLine::Centre, _) => l.text("Hartlijn", "Centre line"),
            (LocationLine::Exterior, false) => l.text("Buitenzijde", "Exterior face"),
            (LocationLine::Interior, false) => l.text("Binnenzijde", "Interior face"),
            (LocationLine::Exterior, true) => l.text("Rechterzijde", "Right side"),
            (LocationLine::Interior, true) => l.text("Linkerzijde", "Left side"),
        }
    }

    /// How far the axis lies to the left of the line drawn, for a wall or a beam `thickness`
    /// thick.
    pub fn shift(self, thickness: f64) -> f64 {
        match self {
            LocationLine::Centre => 0.0,
            LocationLine::Exterior => thickness / 2.0,
            LocationLine::Interior => -thickness / 2.0,
        }
    }
}

/// What of a run of a building service lies at the height typed for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LevelOn {
    #[default]
    Centre,
    Top,
    Bottom,
}

impl LevelOn {
    pub const ALL: [LevelOn; 3] = [LevelOn::Centre, LevelOn::Top, LevelOn::Bottom];

    pub fn label(self, l: Language) -> &'static str {
        match self {
            LevelOn::Centre => l.text("Hart", "Centre"),
            LevelOn::Top => l.text("Bovenkant", "Top"),
            LevelOn::Bottom => l.text("Onderkant", "Bottom"),
        }
    }

    /// How far it lies above the axis of a run of `profile`.
    pub fn above_axis(self, profile: &bim_core::ProfileDef) -> f64 {
        let up = match self {
            LevelOn::Centre => return 0.0,
            LevelOn::Top => glam::DVec2::Y,
            LevelOn::Bottom => glam::DVec2::NEG_Y,
        };
        profile.profile().map_or(0.0, |p| up.y * p.support(up))
    }
}

/// The name of a service in the interface language.
pub fn service_label(service: bim_core::Service, l: Language) -> &'static str {
    use bim_core::Service as S;
    match service {
        S::SupplyAir => l.text("Toevoerlucht", "Supply air"),
        S::ReturnAir => l.text("Retourlucht", "Return air"),
        S::ExhaustAir => l.text("Afvoerlucht", "Exhaust air"),
        S::HeatingSupply => l.text("Verwarming aanvoer", "Heating supply"),
        S::HeatingReturn => l.text("Verwarming retour", "Heating return"),
        S::ColdWater => l.text("Koud water", "Cold water"),
        S::HotWater => l.text("Warm water", "Hot water"),
        S::Waste => l.text("Vuilwater", "Waste water"),
        S::RainWater => l.text("Hemelwater", "Rain water"),
        S::Gas => l.text("Gas", "Gas"),
        S::FireWater => l.text("Bluswater", "Fire water"),
        S::Power => l.text("Elektra", "Power"),
        S::Data => l.text("Data", "Data"),
    }
}

/// A kind of appliance in the strip, named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appliance(pub bim_core::PointRole, pub &'static str);

impl std::fmt::Display for Appliance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// A kind of cast-in item in the strip, named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CastInChoice(pub bim_core::CastInKind, pub &'static str);

impl std::fmt::Display for CastInChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// What a tool's next element gets.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Its type by id: a build-up (wall, slab), a steel profile's designation (column, beam) or a
    /// system type (curtain wall); `None`: sized by the values below.
    pub kind: Option<String>,
    /// A wall's or slab's thickness; a column's, beam's, object's, door's or window's width.
    pub width: f64,
    /// A column's or object's depth, a beam's profile height.
    pub depth: f64,
    /// A duct has a round section: its width is its diameter.
    pub round: bool,
    /// A wall's, column's, curtain wall's, object's, door's or window's height; a beam's top above
    /// its level. `None`: up to the next level.
    pub height: Option<f64>,
    /// How far above its level a wall, column, curtain wall or object stands and a slab's top
    /// lies.
    pub offset: f64,
    /// A window's sill.
    pub sill: f64,
    pub location: LocationLine,
    /// What of a run lies at `height`.
    pub level_on: LevelOn,
    /// A column's or beam's strength class (see [`GRADES`]); `None`: not given.
    pub grade: Option<String>,
    /// What the Slab tool makes: a floor, a roof or a ceiling.
    pub role: bim_core::SlabRole,
    /// The service a duct, pipe or cable tray is drawn in, or an appliance is of; `None`: not given.
    pub service: Option<bim_core::Service>,
    /// What the Appliance tool places.
    pub appliance: bim_core::PointRole,
    /// What the Cast-in tool places.
    pub cast_in: bim_core::CastInKind,
    /// The neck of a hammerhead the Recess tool places.
    pub neck: bim_core::Neck,
    /// The Stair tool gives its stairs a railing.
    pub railing: bool,
    /// The Stair tool draws a spiral stair.
    pub spiral: bool,
    /// How many treads turn at each corner of a stair (0: a landing).
    pub winders: usize,
    /// The Door tool hangs its doors the other way: hinged at the end of their width. The Stair
    /// tool turns its spiral stairs to the right.
    pub mirrored: bool,
}

impl Settings {
    /// These settings for a duct with the section `round`: that section's usual size, of no type.
    pub fn with_section(self, round: bool) -> Self {
        use crate::app::kinds::modeller::base::{DUCT, ROUND_DUCT};
        let (width, depth) = if round { (ROUND_DUCT, ROUND_DUCT) } else { DUCT };
        Settings { round, width, depth, kind: None, ..self }
    }

    /// These settings for appliance `role`: its usual size and height above the level, of no
    /// type (the type was one of the kind before).
    pub fn of_appliance(self, role: bim_core::PointRole) -> Self {
        let (size, above) = role.usual();
        Settings { kind: None, width: size.x, depth: size.y, height: Some(size.z), offset: above, appliance: role, ..self }
    }

    /// These settings for cast-in item `kind`: its usual size, and a height above the level for
    /// where it is clicked on a wall in a plan.
    pub fn of_cast_in(self, kind: bim_core::CastInKind) -> Self {
        let size = kind.usual();
        Settings { width: size.x, depth: if kind.round() { size.x } else { size.y }, height: Some(size.z), round: kind.round(), offset: 1.0, cast_in: kind, ..self }
    }

    /// What a tool places when nothing was typed.
    pub fn default_for(tool: ModelTool) -> Self {
        let plain = |width: f64, depth: f64, height: Option<f64>| Settings { kind: None, width, depth, round: false, height, offset: 0.0, sill: 0.0, location: LocationLine::Centre, level_on: LevelOn::Centre, grade: None, role: bim_core::SlabRole::Floor, service: None, appliance: bim_core::PointRole::Radiator, cast_in: bim_core::CastInKind::Coupler, neck: bim_core::Neck::default(), railing: true, spiral: false, winders: 0, mirrored: false };
        use crate::app::kinds::modeller::element_props::DOOR;
use crate::app::kinds::modeller::element_props::WINDOW;
        use crate::app::kinds::modeller::base::BEAM;
use crate::app::kinds::modeller::base::CABLE_TRAY;
use crate::app::kinds::modeller::base::COLUMN;
use crate::app::kinds::modeller::base::DUCT;
use crate::app::kinds::modeller::base::OBJECT;
use crate::app::kinds::modeller::base::PILE;
use crate::app::kinds::modeller::base::PIPE;
use crate::app::kinds::modeller::base::SERVICE_HEIGHT;
use crate::app::kinds::modeller::base::SLAB_THICKNESS;
use crate::app::kinds::modeller::base::WALL_THICKNESS;
        match tool {
            ModelTool::Wall => plain(WALL_THICKNESS, 0.0, None),
            ModelTool::Slab => plain(SLAB_THICKNESS, 0.0, None),
            // a stair 1 m wide with treads of 250 mm, up to the next level, its steps counted
            ModelTool::Stair => plain(1.0, 0.25, None),
            ModelTool::Linear(kind) => match kind {
                bim_core::LinearKind::Column => plain(COLUMN, COLUMN, None),
                bim_core::LinearKind::Pile => plain(PILE.0, PILE.0, Some(PILE.1)),
                bim_core::LinearKind::Duct => plain(DUCT.0, DUCT.1, Some(SERVICE_HEIGHT)),
                bim_core::LinearKind::Pipe => plain(PIPE, PIPE, Some(SERVICE_HEIGHT)),
                bim_core::LinearKind::CableTray => plain(CABLE_TRAY.0, CABLE_TRAY.1, Some(SERVICE_HEIGHT)),
                _ => plain(BEAM.0, BEAM.1, None),
            },
            ModelTool::System => plain(0.0, 0.0, None),
            ModelTool::Point => plain(OBJECT.x, OBJECT.y, Some(OBJECT.z)),
            ModelTool::Appliance => Settings::default_for(ModelTool::Point).of_appliance(bim_core::PointRole::Radiator),
            ModelTool::CastIn => Settings::default_for(ModelTool::Point).of_cast_in(bim_core::CastInKind::Coupler),
            ModelTool::Recess => Settings::default_for(ModelTool::Point).of_cast_in(bim_core::CastInKind::Hammerhead),
            ModelTool::Door => plain(DOOR.0, 0.0, Some(DOOR.1)),
            // (an opening's depth is its draft)
            ModelTool::Window | ModelTool::Void => Settings { sill: WINDOW.2, ..plain(WINDOW.0, 0.0, Some(WINDOW.1)) },
        }
    }
}
}

pub mod tops {

/// What the properties' rows of a top send.
#[derive(Debug, Clone)]
pub enum TopMessage {
    /// The level the element stands on (its path).
    Base(String),
    /// The level the top reaches (its path), or none: a height of its own.
    Level(Option<String>),
    /// The offset above that level, as typed.
    Offset(String),
    OffsetDone,
}
}

pub mod explorer {
use bim_core::ElementId;
use std::sync::Arc;

/// What a row of the explorer sends.
#[derive(Debug, Clone, PartialEq)]
pub enum ExplorerMessage {
    /// Open or close the branch of this key.
    Toggle(String),
    /// Select these elements in place of the selection.
    Select(Vec<ElementId>),
    /// Scene-local ids are valid for just this display of a file.
    SourceElements { scene: u64, ids: Arc<[u64]> },
    /// Open the floor plan of the level at this path.
    Level(Arc<str>),
    /// Pick this grid line of the modelled project.
    Grid(usize),
    /// Open this view (a plan, a section, a 3D view).
    View(Arc<str>),
    /// Open this sheet.
    Sheet(Arc<str>),
    /// Show the model in 3D.
    Model3d,
    /// The project row: nothing is selected, and the project's panel shows in the right pane.
    Project,
    /// Of the design options and variants.
    Options(crate::app::kinds::modeller::options::OptionsMessage),
    /// Of a group of the model.
    Group(GroupMessage),
    /// Pick this area reinforcement of this slab.
    Area(ElementId, usize),
    /// Of the numbering of the elements.
    Numbering(crate::app::kinds::modeller::numbering::NumberingMessage),
}

/// What the properties of a group send.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupMessage {
    /// A name (or with `mark` the mark of an assembly) being typed for the group `id`.
    Typed { id: u64, mark: bool, text: String },
    /// Enter: what was typed is the group's name or mark.
    Done,
    /// The group is an assembly, or a plain group again.
    Assembly(u64, bool),
    /// Its origin is put elsewhere by the next click, or (with the second) back at its middle.
    MoveOrigin(u64),
    ResetOrigin(u64),
}
}

pub mod options {
use std::path::PathBuf;

/// A field of a design option that is typed in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionField {
    Name,
    Group,
}

/// What the design options and variants in the explorer and the right pane send.
#[derive(Debug, Clone, PartialEq)]
pub enum OptionsMessage {
    /// Show the design options and variants in the right pane, or no longer.
    Show(bool),
    /// The name typed for a new option, and its group.
    NewOptionName(String),
    NewOptionGroup(String),
    /// Add the option typed.
    AddOption,
    /// The name typed for a new variant.
    NewVariantName(String),
    /// Add the variant typed (it builds the options shown now).
    AddVariant,
    /// A field of an option (its id) typed, and the typing done.
    Typed(String, OptionField, String),
    TypedDone,
    /// Remove an option: one with elements asks first what becomes of them.
    DeleteOption(String),
    /// The option asked about (its id) is removed: its elements go into the base (`true`) or are
    /// removed with it.
    ConfirmDelete(String, bool),
    /// The question about the option's elements is dropped.
    CancelDelete,
    /// New elements go into this option (none: the base).
    Edit(Option<String>),
    /// Show this variant (none: the base alone).
    Activate(Option<String>),
    /// Build an option (its id) in a variant (its name), or no longer.
    InVariant(String, String, bool),
    /// Remove a variant.
    DeleteVariant(String),
    /// Put the selected elements in this option (none: back in the base).
    AssignSelected(Option<String>),
    /// The selected base elements are taken away by this option (its id), or no longer.
    RemoveSelected(String, bool),
    /// The option (its id) takes away no base element any more.
    RestoreAll(String),
    /// Keep the project in Git, or no longer.
    Git(bool),
    /// A save of a project kept in Git is done.
    Saved(Result<DesignSaved, String>),
}

/// A save of a project kept in Git: its base file, how long it took, how many files were written
/// (an unchanged one is not), and what came of the commit: its message, none when nothing changed,
/// or why it could not be made.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignSaved {
    pub path: PathBuf,
    pub seconds: f32,
    pub written: usize,
    /// What the save changed, as the commit says it.
    pub message: String,
    pub commit: Result<Option<String>, String>,
}

/// What the panel of the design options holds besides the options themselves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OptionsUi {
    /// The panel is shown in the right pane.
    pub shown: bool,
    pub new_option: String,
    pub new_group: String,
    pub new_variant: String,
    /// The field of an option being typed: the option, the field, the text.
    pub typing: Option<(String, OptionField, String)>,
    /// What Git said last (a problem, or the last commit).
    pub git_note: Option<String>,
    /// The project's versions in Git, newest first.
    pub history: Vec<bim_docs::git::Commit>,
    /// Why the last change of the options was refused.
    pub refusal: Option<bim_core::options::OptionsRefusal>,
    /// The project shown is a variant's or an option's file put together with what it imports: it
    /// is looked at, not saved over.
    pub composed: bool,
    /// The file that variant is (what its tab is named after, and what a save does not go over).
    pub viewed: Option<PathBuf>,
    /// The option whose removal waits for what becomes of its elements (its id).
    pub deleting: Option<String>,
}
}

pub mod browser {
use std::sync::Arc;

/// What a row of the project browser sends.
#[derive(Debug, Clone)]
pub enum BrowserMessage {
    /// A level (its path): open its floor plan, making one when it has none.
    Level(Arc<str>),
    /// A grid line of the modelled project (its index): pick it.
    Grid(usize),
    /// A kind of building component (its IFC class): select every modelled element of it.
    Class(&'static str),
    /// A space the walls close in (its place in the list): select it.
    Space(usize),
}
}

pub mod levels {
use crate::document::LevelError;
use std::sync::Arc;

/// What the form of a level sends.
#[derive(Debug, Clone)]
pub enum LevelEditMessage {
    /// Open the form of the level at this path.
    Open(Arc<str>),
    Name(String),
    Elevation(String),
    Apply,
    Cancel,
}

/// The form of a level being edited, as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelEdit {
    /// The level's path.
    pub level: String,
    pub name: String,
    pub elevation: String,
    /// Why the last Apply was refused.
    pub error: Option<LevelEditError>,
}

/// Why a level could not be changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LevelEditError {
    Level(LevelError),
    /// An element of the level cannot be made at the new elevation.
    Element(bim_core::Refusal),
}
}

pub mod connectors {
use bim_library::joint::Material;
use openaec_ui::Language;

/// The list of connectors of the catalogue: whether it is open and what it shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConnectorPick {
    pub open: bool,
    /// The words it is searched with.
    pub typed: String,
    /// For how many members it shows them, and of what: as chosen (none of them for all), or
    /// as what is selected has it.
    pub members: Option<Option<u8>>,
    pub of: Option<Option<Material>>,
    /// The connector picked (its key) that waits for its members to be selected.
    pub wanted: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConnectorMessage {
    /// Opens the list, or closes it.
    Open(bool),
    Typed(String),
    /// Show those for so many members, or for any number.
    Members(Option<u8>),
    /// Show those of a material, or of all.
    Of(Option<Material>),
    /// The connector with this key: of the members selected, or kept until they are. Named in
    /// the language of the interface.
    Pick(String, Language),
    /// The other of the two members of the connector selected runs through.
    Turn,
}
}

pub mod rebar {
use openaec_ui::Language;

/// More reinforcement a member gets in the usual place, from its pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberExtra {
    /// Closer stirrups at both its ends.
    EndStirrups,
    /// Bars above its bottom bars, over its whole length.
    Below,
    /// Bars below its top bars, at both its ends.
    EndTops,
}

/// A reinforcement tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RebarTool {
    /// The usual reinforcement of what is clicked.
    Usual,
    /// Stirrups over a stretch of a member.
    Stirrups,
    /// More bars over a stretch of a member, or straight bars along a line in a slab.
    Bars,
    /// Hairpins along a line in a slab.
    Hairpins,
    /// Nets over a part of the slab that is clicked, drawn as a sketch.
    Area,
    /// The concrete cover of the face of a slab or a wall that is clicked.
    Cover,
}

/// A size of area reinforcement that is typed (millimetres, the turn in degrees).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AreaField {
    Name,
    BottomBar,
    BottomSpacing,
    TopBar,
    TopSpacing,
    /// A cover of its own; empty: that of its slab.
    Cover,
    /// How far its bars run on past its outline.
    Beyond,
    Turn,
}

/// What is done with area reinforcement, each by its place among the areas of the selected slab.
#[derive(Debug, Clone, PartialEq)]
pub enum AreaMessage {
    /// Pick this area of this slab.
    Pick(bim_core::ElementId, usize),
    /// Back to the slab itself.
    Element,
    /// Draw a new one.
    Draw,
    /// Edit its outline.
    Outline(usize),
    Remove(usize),
    /// It lies there instead of the nets of the slab, or besides them.
    Instead(usize, bool),
    /// Its bars run on past its outline over the lap the rules ask.
    Lap(usize),
    Typed(usize, AreaField, String),
}

impl RebarTool {
    pub fn label(self, l: Language) -> &'static str {
        match self {
            RebarTool::Usual => l.text("Wapening", "Reinforcement"),
            RebarTool::Stirrups => l.text("Beugels", "Stirrups"),
            RebarTool::Bars => l.text("Bijleg", "Extra bars"),
            RebarTool::Hairpins => l.text("Haarspelden", "Hairpins"),
            RebarTool::Area => l.text("Vlakwapening", "Area reinforcement"),
            RebarTool::Cover => l.text("Dekking", "Cover"),
        }
    }

    /// What to click next; `started`: the first click is made.
    pub fn hint(self, l: Language, started: bool) -> &'static str {
        match (self, started) {
            (RebarTool::Usual, _) => l.text("Klik een balk, kolom, vloer of wand · Esc: stoppen", "Click a beam, a column, a slab or a wall · Esc: stop"),
            (RebarTool::Area, _) => l.text("Klik een vloer waar de eerste hoek van het gebied komt · Esc: stoppen", "Click a slab where the first corner of the area comes · Esc: stop"),
            (RebarTool::Cover, _) => l.text("Klik een vlak van een vloer of wand · Esc: stoppen", "Click a face of a slab or a wall · Esc: stop"),
            (_, true) => l.text("Klik het einde · Esc: opnieuw", "Click the end · Esc: start again"),
            (RebarTool::Stirrups, false) => l.text("Klik op een balk of kolom waar het traject begint · Esc: stoppen", "Click a beam or a column where the stretch starts · Esc: stop"),
            (RebarTool::Bars, false) => l.text("Klik op een balk, kolom of vloer waar de bijleg begint · Esc: stoppen", "Click a beam, a column or a slab where the extra bars start · Esc: stop"),
            (RebarTool::Hairpins, false) => l.text("Klik op een vloer waar de lijn begint · Esc: stoppen", "Click a slab where the line starts · Esc: stop"),
        }
    }
}
}

pub mod keys {

/// A command of the Modeller a key gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelKey {
    Select,
    Wall,
    Slab,
    Column,
    Beam,
    System,
    Object,
    /// IV: what is cast into a concrete element.
    CastIn,
    Door,
    Window,
    Grid,
    Section,
    Dimension,
    /// A text on the drawing shown.
    Text,
    /// Lines, a rectangle or a circle drawn on the view shown.
    DrawLine,
    DrawPolyline,
    DrawRectangle,
    DrawCircle,
    DrawArc,
    DrawEllipse,
    /// Another element like the one selected: its tool, with its type and sizes.
    CreateSimilar,
    /// SA: every element of the types of what is selected, in the whole project.
    SelectInstances,
    /// The type of one element given to others.
    MatchType,
    /// G: grabs the picked points in edit mode, else moves the selection.
    Grab,
    Move,
    Copy,
    Rotate,
    Mirror,
    Align,
    /// AR and RA: a row of copies, and copies about a centre.
    Array,
    ArrayRadial,
    /// RE: larger or smaller about a base point. SP: one element cut in two where it is clicked.
    Scale,
    Split,
    Delete,
    LevelUp,
    LevelDown,
    /// ZA: the whole model in view (Zoom All).
    ZoomAll,
    /// LV: a level mark (a peilmaat) on the drawing shown.
    LevelMark,
    /// LB: a label of the element clicked on the drawing shown.
    Label,
    /// TR and EX: the Edit tools of two lines.
    Trim,
    Extend,
    /// OF: a copy of the line or shape picked, a typed distance aside.
    Offset,
    /// TW: the two walls or beams selected joined with a mitre.
    JoinMitre,
    /// JT: the selected connection gets the type of the library last given to one like it.
    JoinLast,
    /// GP and UG: the selected elements made one group, and a group taken apart.
    Group,
    Ungroup,
    /// WF and SD: the view as a wireframe, or shaded.
    Wireframe,
    Shaded,
}
}

pub mod spaces {
use glam::DVec2;

/// A wall as the spaces see it: its axis in plan and half its thickness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bound {
    pub a: DVec2,
    pub b: DVec2,
    pub half: f64,
    /// How far its layers reach from its axis: a wall that ends against its lining meets it.
    pub reach: f64,
}

/// A name given to a space: it stands at a point, and the space around that point on its level
/// carries it, however its walls move.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Room {
    pub level: Option<String>,
    pub at: [f64; 2],
    pub name: String,
}
}

pub mod grab {
use crate::app::kinds::modeller::edit::Axis;
use bim_core::ElementId;
use glam::DVec3;
use std::sync::Arc;

/// A grab under way.
#[derive(Debug, Clone)]
pub struct ObjectGrab {
    pub elements: Vec<ElementId>,
    /// The model as it was when the grab began: every move is made from it.
    pub before: Arc<bim_core::Model>,
    /// Where the cursor was when it first came over the view (scene coordinates).
    pub origin: Option<DVec3>,
    /// How far the elements have gone.
    pub delta: DVec3,
    pub axis: Option<Axis>,
    /// The distance being typed.
    pub typed: String,
}
}

pub mod numbering {
use bim_core::numbering::{Numbered, Rule};

/// A field of a numbering that is typed; with a number: of which direction or which part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberField {
    Name,
    Tolerance(usize),
    Text(usize),
    Keep(usize),
    Start(usize),
    Step(usize),
    Width(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum NumberingMessage {
    /// Open the numbering kept under this name, or a new one; without a name while one is open:
    /// close it.
    Open(Option<String>),
    Close,
    /// The rule is this now.
    Set(Box<Rule>),
    Typed(NumberField, String),
    Apply,
    /// Keep the rule with the project.
    Save,
    Delete,
}

/// What a numbering would give, and the marks that would occur more than once.
#[derive(Debug, Clone, Default)]
pub struct NumberingPreview {
    pub numbered: Vec<Numbered>,
    pub doubles: Vec<String>,
}

/// The numbering in the right pane.
#[derive(Debug, Clone, Default)]
pub struct NumberingUi {
    pub rule: Rule,
    /// The name it is kept under, when it is.
    pub saved: Option<String>,
    pub typing: Option<(NumberField, String)>,
    /// The classes of the elements it is for.
    pub classes: Vec<String>,
    pub preview: NumberingPreview,
    /// The scene and the selection the preview is of; none: it has to be worked out.
    pub key: Option<(u64, Vec<bim_core::ElementId>)>,
}
}

pub mod gizmo {
/// A part of the gizmo of a selection, by its axis (0 to 2: x, y, z).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// An arrow: along that axis.
    Arrow(usize),
    /// The square in the middle: over the plane.
    Square,
    /// A ring: a turn about that axis.
    Ring(usize),
}

/// Which parts of the gizmo show: the whole of it, the arrows, the square and each ring. A
/// setting of the program, kept between sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GizmoParts {
    pub shown: bool,
    pub arrows: bool,
    pub square: bool,
    pub rings: [bool; 3],
}

impl Default for GizmoParts {
    fn default() -> Self {
        Self { shown: true, arrows: true, square: true, rings: [true; 3] }
    }
}

/// One switch of [`GizmoParts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoSwitch {
    Shown,
    Arrows,
    Square,
    Ring(usize),
}

impl GizmoSwitch {
    pub const PARTS: [GizmoSwitch; 5] = [GizmoSwitch::Arrows, GizmoSwitch::Square, GizmoSwitch::Ring(0), GizmoSwitch::Ring(1), GizmoSwitch::Ring(2)];

    pub fn label(self, l: openaec_ui::Language) -> &'static str {
        match self {
            GizmoSwitch::Shown => l.text("Gizmo tonen", "Show the gizmo"),
            GizmoSwitch::Arrows => l.text("Pijlen: verplaatsen langs een as", "Arrows: move along an axis"),
            GizmoSwitch::Square => l.text("Vierkant: verplaatsen in het vlak", "Square: move over the plane"),
            GizmoSwitch::Ring(0) => l.text("Ring X: draaien om x", "Ring X: turn about x"),
            GizmoSwitch::Ring(1) => l.text("Ring Y: draaien om y", "Ring Y: turn about y"),
            GizmoSwitch::Ring(_) => l.text("Ring Z: draaien om z", "Ring Z: turn about z"),
        }
    }
}

impl GizmoParts {
    fn field(&mut self, switch: GizmoSwitch) -> &mut bool {
        match switch {
            GizmoSwitch::Shown => &mut self.shown,
            GizmoSwitch::Arrows => &mut self.arrows,
            GizmoSwitch::Square => &mut self.square,
            GizmoSwitch::Ring(k) => &mut self.rings[k.min(2)],
        }
    }

    pub fn has(mut self, switch: GizmoSwitch) -> bool {
        *self.field(switch)
    }

    pub fn toggle(&mut self, switch: GizmoSwitch) {
        let on = self.field(switch);
        *on = !*on;
    }
}

/// What moves by the gizmo of a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gizmo {
    pub part: Part,
}

/// What the canvas of the gizmo says.
#[derive(Debug, Clone, Copy)]
pub enum GizmoEvent {
    Press(Part),
    Drag { x: f32, y: f32, width: f32, height: f32 },
    Release,
}
}

pub mod cursor3d {
use glam::DVec3;

/// The 3D cursor: where it is (scene coordinates), whether the user placed it (at home it is no
/// snap point), and whether it moved since a tool last used it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cursor3d {
    pub at: DVec3,
    pub placed: bool,
    pub fresh: bool,
}
}

pub mod slab_handles {
use bim_core::ElementId;
use glam::DVec3;

/// A drag of a floor's grip under way.
#[derive(Debug, Clone, PartialEq)]
pub struct SlabDrag {
    pub element: ElementId,
    pub handle: SlabHandle,
    /// Where the grip was when taken (scene coordinates).
    pub origin: DVec3,
    /// The way it goes, of length 1.
    pub axis: DVec3,
    /// How far it has gone along `axis` (metres).
    pub along: f64,
}

/// What a grip of a floor moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlabHandle {
    /// The edge from corner `i` of the outline to the next.
    Edge(usize),
    Top,
}
}

pub mod type_select {
/// What the type selector of the right pane sends.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeSelectMessage {
    /// Its list opens or closes.
    Toggle,
    /// What is typed in its search.
    Search(String),
    /// The type picked (`None`: the generic one of a tool).
    Pick(Option<String>),
    /// The loose values of the selection made a type of the library.
    Make,
    /// The type of the selection copied under a new name, which the selection then holds.
    Duplicate,
    /// The type of the selection opened for editing.
    Edit,
    /// A field of the type of the selection typed over (its key and the value typed): a type of
    /// the document's marks is edited in the selector's block.
    Field(String, String),
    /// The type of the selection removed, where it can be.
    Delete,
    /// The link of a type of the project to the general library broken: the type is the
    /// project's own (its id).
    BreakLink(String),
    /// The link of a type restored: it takes the general library's version again (its id).
    RestoreLink(String),
    /// A type without a link linked to the type of a general library that is just as it (its id).
    LinkIdentical(String),
    /// The types that follow a general library made as the library has them now.
    RefreshLinks,
}
}

pub mod sketch {
use bim_core::ElementId;
use glam::{DVec2, DVec3};
use openaec_ui::Language;

#[derive(Debug, Clone)]
pub struct ProfileMove {
    pub motion: super::point_move::PointMove,
    pub drag: ProfileDrag,
}

/// Always move from the original profile. Snapping onto another corner and
/// dragging away again must not pull the other corner along with it.
#[derive(Debug, Clone)]
pub struct ProfileDrag {
    pub before: Vec<Segment>,
    pub targets: [DVec2; 2],
    /// More points that go with the targets: the ends of the other lines of a selection moved at once.
    pub with: Vec<DVec2>,
    /// The points selected by themselves, where they were: they stay selected where they come.
    pub corners: Vec<DVec2>,
}
/// A reference stays in its file until a changed sketch is accepted.
#[derive(Debug, Clone)]
pub struct FileSketch {
    pub scene: u64,
    pub shown: u64,
    pub original: Vec<Segment>,
}

#[derive(Debug, Clone)]
pub enum SurfaceAction {
    Select(usize),
    Value(usize, String),
    Add,
    Remove,
    Normal,
}

#[derive(Debug, Clone)]
pub struct SurfacePage {
    pub origin: DVec2,
    pub top: f64,
    pub grade: bim_core::surface::Grade,
    pub detached: bool,
    pub segments: Vec<Segment>,
    pub input: [Option<String>; 6],
}

#[derive(Debug, Clone)]
pub struct SurfaceEdit {
    pub role: bim_core::SlabRole,
    pub thickness: f64,
    pub active: usize,
    pub pages: Vec<SurfacePage>,
    pub changed: bool,
    pub custom: bool,
}

/// A profile sketch, open.
#[derive(Debug, Clone)]
pub struct Sketch {
    pub surface: Option<SurfaceEdit>,
    pub vertex: Option<DVec2>,
    /// The points selected by themselves, when there are several: a move takes them and no others.
    pub corners: Vec<DVec2>,
    pub moving: Option<ProfileMove>,
    pub rise: Option<(DVec2,DVec2)>,
    pub file: Option<FileSketch>,
    /// The native element whose outline is open.
    pub element: Option<ElementId>,
    /// A new floor's name and level, as the Slab tool gives them.
    pub new: Option<(&'static str, Option<String>)>,
    /// The sketch is a stair's: what is drawn becomes a stair, not a floor.
    pub stair: bool,
    /// The sketch is a driving zone's: what is drawn becomes a zone, a slab that carries values
    /// for the piles driven in it.
    pub zone: bool,
    /// The sketch is a free body's: what is drawn becomes a face to push up.
    pub body: bool,
    /// The sketch is of area reinforcement on this slab: of a new one, or of one it has.
    pub bars: Option<(ElementId, Option<usize>)>,
    /// A stair's line: where it climbs along, from its foot.
    pub path: Vec<DVec2>,
    /// The lines of a roof's outline with an angle of their own (degrees; 0: no slope, a gable),
    /// each by its two ends.
    pub slopes: Vec<(DVec2, DVec2, f64)>,
    /// The height the sketch lies at: the floor's top (scene coordinates).
    pub top: f64,
    pub segments: Vec<Segment>,
    pub tool: SketchTool,
    /// The point clicked first, of a line, a rectangle or an arc under way.
    pub first: Option<DVec2>,
    /// The end of an arc under way, clicked second.
    pub second: Option<DVec2>,
    /// Where the next click would land, while the cursor is over the viewport.
    pub cursor: Option<DVec2>,
    /// The line picked.
    pub picked: Option<usize>,
    /// The lines selected when there are several (see `Sketch::chosen`); it counts only while `picked` is one of them.
    pub selection: Vec<usize>,
    /// With Pick lines: the line a click takes where the cursor rests, lit before the click.
    pub tracing: Option<Segment>,
    /// The point being dragged, where it is now.
    pub held: Option<ProfileDrag>,
    /// Why Tab could not finish it.
    pub error: Option<SketchError>,
    /// The first letter of a two-letter command, typed and waiting for its second (LI, TR ...).
    pub pending: Option<char>,
    /// The points clicked so far of a spline under way.
    pub spline: Vec<DVec2>,
    /// The sketch of a wall: where its face stands. None for a floor's, which lies at `top`.
    pub face: Option<Face>,
}

impl Sketch {
    /// The lines selected, in order: the selection while the line picked is part of it, else the
    /// line picked alone, else none.
    pub fn chosen(&self) -> Vec<usize> {
        let Some(picked) = self.picked.filter(|i| *i < self.segments.len()) else { return Vec::new() };
        if self.selection.contains(&picked) {
            let mut lines: Vec<usize> = self.selection.iter().copied().filter(|i| *i < self.segments.len()).collect();
            lines.sort_unstable();
            lines.dedup();
            lines
        } else {
            vec![picked]
        }
    }

    /// Every point selected: the one held, those selected by themselves and the ends of the lines
    /// selected.
    pub fn marked(&self) -> Vec<DVec2> {
        let ends = self.chosen().into_iter().filter_map(|i| self.segments.get(i)).flat_map(|s| [s.a, s.b]);
        self.vertex.into_iter().chain(self.corners.iter().copied()).chain(ends).collect()
    }

    /// Selects exactly `lines`; the last of them is the line picked.
    pub fn choose(&mut self, lines: Vec<usize>) {
        self.picked = lines.last().copied();
        self.selection = lines;
    }

    /// Where point `p` of the sketch is in the scene.
    pub fn lift(&self, p: DVec2) -> DVec3 {
        match self.face {
            Some(f) => f.origin + f.along * p.x + DVec3::Z * p.y,
            None => p.extend(self.top + self.rise.map_or(0.0, |(origin, gradient)| (p - origin).dot(gradient))),
        }
    }
}

/// A line of the sketch, in plan: from `a` to `b`, straight or an arc with `bulge` (the tangent
/// of a quarter of its angle, above zero where it bows to the right of its way).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub a: DVec2,
    pub b: DVec2,
    pub bulge: f64,
    /// The line is a piece of a curve (a spline, an ellipse, a circle) that runs on in the pieces
    /// it joins: Trim takes the whole stretch of the curve between two crossings, not one piece.
    pub curve: bool,
}

/// What a click in the sketch does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SketchTool {
    /// Picks a line; a drag moves a point.
    #[default]
    Pick,
    Copy,
    Line,
    Rectangle,
    Circle,
    Arc,
    /// An ellipse from its centre, the end of one axis and a point that gives the other half axis.
    Ellipse,
    /// Takes over the line under the click: a wall's side, a floor's edge, a grid line.
    Trace,
    Trim,
    /// A smooth curve through the points clicked, kept as short straight lines.
    Spline,
    /// The line a stair climbs along, from its foot: each click a point of it.
    Path,
}

/// Why the lines of a sketch make no outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchError {
    /// No lines.
    Empty,
    /// A line ends where no other begins.
    Gap,
    /// More than two lines meet in a point.
    Branch,
    /// A stair's sketch without the line it climbs along.
    NoPath,
    /// A loop inside a wall's outline is not a rectangle with level and plumb sides.
    OpeningNotSquare,
    /// A loop inside a system floor's outline is not a rectangle along its laying direction.
    OpeningNotAlong,
    /// The outline of a wall is not a rectangle: the kernel's wall is a straight prism with openings.
    WallProfile,
}

impl SketchError {
    pub fn reason(self, l: Language) -> &'static str {
        match self {
            Self::Empty => l.text("De schets heeft geen lijnen", "The sketch has no lines"),
            Self::Gap => l.text("De omtrek is niet gesloten", "The outline is not closed"),
            Self::Branch => l.text("In een punt komen meer dan twee lijnen samen", "More than two lines meet in a point"),
            Self::NoPath => l.text("Teken de looplijn (LP) van de voet naar de kop van de trap", "Draw the line it climbs along (LP), from the foot of the stair to its head"),
            Self::OpeningNotAlong => l.text("Een opening in een systeemvloer is een rechthoek langs de legrichting", "An opening in a system floor is a rectangle along its laying direction"),
            Self::OpeningNotSquare => l.text("Een opening in een wand is een rechthoek, waterpas en te lood", "An opening in a wall is a rectangle, level and plumb"),
            Self::WallProfile => l.text("Een wand is een rechthoek met openingen: een schuine bovenkant of een trap in de onderkant kan niet", "A wall is a rectangle with openings: a sloped top or a stepped base is not possible"),
        }
    }
}

/// The face of a standing wall a sketch is drawn in: a point of the sketch is so far `along` it
/// from `origin` and so far up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub origin: DVec3,
    pub along: DVec3,
}
}

pub mod voids {
use bim_core::ElementId;

/// What the properties of an opening element, or of the door or window it is made for, send.
#[derive(Debug, Clone, PartialEq)]
pub enum VoidMessage {
    /// Make an opening for each door and window selected, which follows it.
    Around,
    /// Select this element: the opening of a frame, or the frame of an opening.
    Select(ElementId),
    /// Make an opening in the middle of each wall and floor selected: a round one, or a rectangle.
    In(bool),
    /// The opening selected is round, or a rectangle.
    Round(bool),
    /// The wide face of the opening selected is the interior of its wall (its left), or the
    /// underside of its floor.
    WideLeft(bool),
    /// The opening selected follows its door or window no more.
    LetGo,
    /// The opening selected in a floor is a shaft through every floor over and under it, or goes
    /// through one floor again.
    Shaft(bool),
}
}

pub mod circuits {
use bim_core::ElementId;

/// A field of the circuits that is being typed in; one of a circuit by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitField {
    Watts,
    Name(u16),
    Amps(u16),
    /// What lies in a cable tray.
    Cables,
}

#[derive(Debug, Clone)]
pub enum CircuitMessage {
    Typed(CircuitField, String),
    /// Takes over what was typed.
    Apply,
    /// The board that feeds the appliances selected, on its first circuit; none: nothing does.
    Board(Option<ElementId>),
    /// The circuit of that board.
    Number(u16),
    /// A circuit more on the board selected; one less.
    Add,
    Remove(u16),
    ThreePhase(u16, bool),
    /// Selects what is on a circuit of the board selected.
    Select(u16),
    /// Makes the schedule of the circuits of the board selected.
    Schedule,
}
}

pub mod dormers {
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DormerField {
    Width,
    Height,
}

/// How wide a dormer is outside, and how high its front (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DormerSize(pub f64, pub f64);

impl Default for DormerSize {
    fn default() -> Self {
        Self(3.0, 1.75)
    }
}

/// The dormers on a sloping roof.
#[derive(Debug, Clone)]
pub enum DormerMessage {
    /// The clicks that follow place dormers, or do so no more.
    Place,
    Typed(DormerField, String),
    Apply,
}
}

pub mod excavation {
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigField {
    Ground,
    Room,
    Batter,
}

/// The height of the ground, the room to work and the batter (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DigSizes(pub f64, pub f64, pub f64);

impl Default for DigSizes {
    fn default() -> Self {
        Self(0.0, 0.5, 1.0)
    }
}

/// How the pit of a floor below the ground is dug.
#[derive(Debug, Clone)]
pub enum DigMessage {
    Typed(DigField, String),
    Apply,
}
}

pub mod massing {
/// What is made of a mass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MassPart {
    Floors,
    Walls,
    Roofs,
    /// The body itself stays.
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MassOptions {
    pub floors: bool,
    pub walls: bool,
    pub roofs: bool,
    pub keep: bool,
}

impl Default for MassOptions {
    fn default() -> Self {
        Self { floors: true, walls: true, roofs: true, keep: false }
    }
}

impl MassOptions {
    pub fn set(&mut self, part: MassPart, on: bool) {
        *match part {
            MassPart::Floors => &mut self.floors,
            MassPart::Walls => &mut self.walls,
            MassPart::Roofs => &mut self.roofs,
            MassPart::Keep => &mut self.keep,
        } = on;
    }
}

/// The building made of a free body.
#[derive(Debug, Clone, Copy)]
pub enum MassMessage {
    Part(MassPart, bool),
    Make,
}
}

pub mod falls {
/// The drains a slab falls to.
#[derive(Debug, Clone)]
pub enum FallMessage {
    /// The clicks that follow place drains, or do so no more.
    Place,
    Remove(usize),
    /// The fall being typed (percent), and taking it over.
    Typed(String),
    Apply,
    /// The underside falls along.
    Even(bool),
}
}

pub mod openings {
use bim_core::element::Opening;
use bim_core::ElementId;
use glam::{DVec2, DVec3, Vec3};

/// Where a door or window would go: the wall, the opening, the point of the wall under the cursor,
/// and the wall's frame to draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct Aim {
    pub wall: ElementId,
    pub opening: Opening,
    /// Where the cursor's ray meets the wall (scene coordinates).
    pub hit: DVec3,
    /// The wall's axis start, unit direction and square to it (in plan), its base and thickness.
    pub start: DVec2,
    pub along: DVec2,
    pub across: DVec2,
    pub base: f64,
    pub thickness: f64,
}

impl Aim {
    /// The opening as a box a little thicker than the wall: six faces of one ring each.
    pub fn faces(&self) -> Vec<Vec<Vec<Vec3>>> {
        let o = &self.opening;
        let half = self.thickness / 2.0 + 0.01;
        let corner = |s: f64, c: f64, z: f64| (self.start + self.along * s + self.across * c).extend(self.base + z).as_vec3();
        let (s0, s1, z0, z1) = (o.along, o.along + o.width, o.sill, o.sill + o.height);
        let box_corners = |i: usize| corner(if i & 1 == 0 { s0 } else { s1 }, if i & 2 == 0 { -half } else { half }, if i & 4 == 0 { z0 } else { z1 });
        // the corners of each face, by the bits of along (1), across (2) and up (4)
        [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]]
            .iter()
            .map(|f| vec![f.iter().map(|&i| box_corners(i)).collect()])
            .collect()
    }
}
}

pub mod placing {
use glam::Vec3;

pub type Faces = Vec<Vec<Vec<Vec3>>>;
}

pub mod type_follow {
use bim_core::{ElementId, Refusal};
use bim_library::{LinearRole, ProfileShape};

/// A type of the project's library that elements are made of, by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeRef<'a> {
    BuildUp(&'a str),
    System(&'a str),
    Linear(&'a str),
    /// An object type: a door, a window, a stair, an object; it gives the size.
    Object(&'a str),
    /// A service type: a run of a duct, a pipe or a cable tray; it gives the size.
    Service(&'a str),
}

/// How the elements of a model stand to a type: those made of it, and those of them that are
/// not as the type is now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Use {
    pub elements: Vec<ElementId>,
    pub stale: Vec<ElementId>,
}

/// What following a type did to its elements: those made again, and those the kernel refused,
/// each with why.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Followed {
    pub changed: Vec<ElementId>,
    pub refused: Vec<(ElementId, Refusal)>,
}

/// What ties a linear element to its type: the type's English name, which the element keeps as
/// its profile's designation; with the type's profile as it was when the tie was read.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearLink {
    pub id: String,
    pub role: LinearRole,
    pub name: String,
    pub profile: ProfileShape,
}
}


pub mod mesh_edit {
use crate::model::Model;
use crate::selection::Pickable;
use glam::{DVec3, Vec3};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileEdit {
    pub moved: Option<Arc<Vec<Vec3>>>,
    /// An instance of the same family in the original file, supplying this type's geometry.
    pub prototype: Option<u64>,
}
pub type Changes = Arc<HashMap<(u64, Pickable), FileEdit>>;

pub fn ranges(model: &Model, target: Pickable) -> Vec<(usize, u32, u32)> {
    match target {
        Pickable::Element(id) => model.element_ranges(id),
        Pickable::Layer(i) => {
            model.layers.get(i).filter(|l| l.elements.is_empty() && !l.indices.is_empty()).map(|l| vec![(i, 0, l.indices.len() as u32)]).unwrap_or_default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub owner: usize,
    pub source: Pickable,
    pub file: u64,
    pub points: Vec<DVec3>,
    pub initial: Vec<DVec3>,
    pub corners: Vec<usize>,
    pub edges: Arc<Vec<[usize; 2]>>,
    pub mode: Mode,
    pub sweep: Option<Arc<Sweep>>,
    pub anchor_pending: bool,
    /// G on an imported object moves every vertex together and commits in one step.
    pub whole: bool,
    /// Tab starts a move immediately after a non-empty box selection.
    pub boxed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Vertex,
    Edge,
    Face,
    Profile,
    Depth,
    Void,
}

/// Topological groups of a verified straight extrusion in viewport coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Sweep {
    pub normal: DVec3,
    pub pairs: Vec<[usize;2]>,
    pub loops: Vec<Vec<usize>>,
}

/// Window selection requires containment. Crossing uses the separating axes of
/// both polygons, so a rectangle entirely inside a triangle counts as well.
impl Mesh {
    pub fn triangles(&self) -> usize {
        self.corners.len() / 3
    }

    pub fn from_scene(scene: &Model, shown: Pickable, owner: usize, source: Pickable, file: u64) -> Option<Self> {
        let mut points = Vec::new();
        let mut lookup = HashMap::new();
        let mut corners = Vec::new();
        for (layer, start, count) in ranges(scene, shown) {
            let layer = &scene.layers[layer];
            for index in layer.indices.get(start as usize..(start + count) as usize)? {
                let v = Vec3::from_slice(layer.positions.get(*index as usize * 3..)?.get(..3)?);
                if !v.is_finite() {
                    return None;
                }
                // A hard edge often duplicates the same position with different normals.
                let bits = v.to_array().map(|x| if x == 0.0 { 0 } else { x.to_bits() });
                corners.push(*lookup.entry(bits).or_insert_with(|| {
                    points.push(v.as_dvec3());
                    points.len() - 1
                }));
            }
        }
        if corners.is_empty() || corners.len() % 3 != 0 {
            return None;
        }
        let mut seen = HashSet::new();
        let mut edges = Vec::new();
        for t in corners.chunks_exact(3) {
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let edge = [a.min(b), a.max(b)];
                if a != b && seen.insert(edge) {
                    edges.push(edge);
                }
            }
        }
        Some(Self { owner, source, file, initial: points.clone(), points, corners, edges: Arc::new(edges), mode: Mode::Vertex, sweep: None, anchor_pending: false, whole: false, boxed: false })
    }

    pub fn moved(&self, source: &Model, angle: f64) -> Option<Vec<Vec3>> {
        let undo_turn = glam::DQuat::from_rotation_z(-angle.to_radians());
        let delta: Vec<_> = self.points.iter().zip(&self.initial).map(|(p, q)| undo_turn * (*p - *q)).collect();
        let mut moved = Vec::with_capacity(self.corners.len());
        for (layer, start, count) in ranges(source, self.source) {
            let layer = &source.layers[layer];
            for &i in &layer.indices[start as usize..(start + count) as usize] {
                let original = Vec3::from_slice(&layer.positions[3 * i as usize..]);
                let d = delta[*self.corners.get(moved.len())?];
                let p = (original.as_dvec3() + d).as_vec3();
                if !p.is_finite() {
                    return None;
                }
                moved.push(p);
            }
        }
        if moved.len() != self.corners.len() {
            return None;
        }
        for (tri, ids) in moved.chunks_exact(3).zip(self.corners.chunks_exact(3)) {
            if ids.iter().any(|&i| delta[i] != DVec3::ZERO) && (tri[1] - tri[0]).cross(tri[2] - tri[0]).length_squared() <= 1e-22 {
                return None;
            }
        }
        Some(moved)
    }
}
}


pub mod grid_name {
#[derive(Debug, Clone)]
pub struct GridName {
    pub index: usize,
    pub end: usize,
    pub original: String,
    pub value: String,
    pub invalid: bool,
}
}


pub mod point_move {
use super::edit::Axis;

use glam::{DVec2, DVec3};
use openaec_ui::Language;

#[derive(Clone, Debug, Default)]
pub struct GridEdit {
    pub before: Vec<(usize, bim_core::GridDef)>,
    pub selected: Vec<(usize, usize)>, // displayed grid and endpoint
    pub moving: Option<PointMove>,
}

#[derive(Clone, Debug, Default)]
pub struct PointMove {
    /// Grid inputs use millimetres. Cursor vectors and model geometry stay in metres.
    pub millimetres: bool,
    pub axis: Option<Axis>,
    pub typed: String,
    pub origin: Option<DVec2>,
    pub cursor: DVec3,
}

impl PointMove {
    pub fn key(&mut self, key: char) {
        let axis = match key.to_ascii_lowercase() {
            'x' => Axis::X,
            'y' => Axis::Y,
            'z' => Axis::Z,
            '-' if self.typed.is_empty() => return self.typed.push(key),
            '.' | ',' if !self.typed.contains(['.', ',']) => return self.typed.push(key),
            c if c.is_ascii_digit() => return self.typed.push(c),
            _ => return,
        };
        self.axis = (self.axis != Some(axis)).then_some(axis);
    }

    pub fn delta(&self) -> Option<DVec3> {
        let dir = match self.axis {
            Some(Axis::X) => DVec3::X,
            Some(Axis::Y) => DVec3::Y,
            Some(Axis::Z) => DVec3::Z,
            None if self.typed.is_empty() => return Some(self.cursor),
            None => self.cursor.try_normalize()?,
        };
        let d = if self.typed.is_empty() {
            self.cursor.dot(dir)
        } else {
            let distance = crate::document::parse_elevation(&self.typed)?;
            if self.millimetres { distance / 1000. } else { distance }
        };
        Some(dir * d)
    }

    pub fn hint(&self, l: Language) -> String {
        let axis = self
            .axis
            .map_or_else(|| "X/Y/Z".to_owned(), |a| format!("{a:?}"));
        let unit = if self.millimetres { "mm" } else { "m" };
        let distance = if self.typed.is_empty() {
            let d = self.delta().unwrap_or_default();
            if self.millimetres {
                let v = match self.axis {
                    Some(Axis::X) => d.x,
                    Some(Axis::Y) => d.y,
                    Some(Axis::Z) => d.z,
                    None => d.length(),
                };
                format!("{:.0}", v * 1000.)
            } else {
                format!("{:.3}", d.length())
            }
        } else {
            self.typed.clone()
        };
        format!(
            "G · {axis} · {distance} {unit} · {}",
            l.text("Enter bevestigen · Esc terug", "Enter confirm · Esc cancel")
        )
    }
}


}


pub mod stair_studio {
#[derive(Debug, Clone, Copy)]
pub enum Action {
    Place,
    Detail,
    Export,
}
}
