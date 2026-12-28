use crate::model::Model;
use bim_core::{ElementId, Refusal};
use glam::DVec3;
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
    /// The regions the walls of each level close in, as last found (see `spaces`).
    pub closed_in: std::cell::RefCell<crate::app::kinds::modeller::spaces::ClosedIn>,
    /// What was shown of the model the last time: a change makes only what it touches again.
    pub kept: Kept,
    /// The systems of the building services as they are now (see `Model::service_systems`):
    /// found again when something of them changed.
    pub systems: Vec<(bim_core::Service, Vec<ElementId>)>,
    /// What the runs of them carry (see `Model::flows`), found again along with them.
    pub flows: std::collections::BTreeMap<ElementId, bim_core::flow::Flow>,
    /// What is lost of the pressure on the ways through them (see `Model::pressure_routes`), found
    /// again when what they carry or the library changed.
    pub routes: Vec<bim_core::flow::loss::Routes>,
    /// The colours the runs show by what flows through them.
    pub run_colours: super::pressure::RunColours,
    /// How far beside a run the next one is drawn (metres); none typed yet: the usual.
    pub beside: Option<f64>,
    /// How many are drawn beside it at once; none typed yet: one.
    pub beside_count: Option<usize>,
    /// How fast it may flow in a run that is sized by its flow (m/s); none typed yet: the usual.
    pub speed_limit: Option<f64>,
    /// How much it may lose to friction there besides (Pa a metre); none: only the speed counts.
    pub friction_limit: Option<f64>,
    /// The Grid tool is on: two clicks draw a grid line (see `grids`).
    pub grid_tool: bool,
    /// The Ramp tool is on, and the point its ramp starts at once that is clicked.
    pub ramp: Option<Option<glam::DVec3>>,
    /// A tool that takes its clicks along a path or on a wall is on (see `paths`).
    pub path: Option<PathTool>,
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
    /// The words fittings made automatically are named with: a bend, a tee, a transition, a cap,
    /// a coupling.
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
    /// The same of the schedule of plates and welds.
    pub plate_schedule: String,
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
    /// The line or the member of the selected curtain wall that is picked (see `curtain_parts`).
    pub curtain_part: Option<crate::app::kinds::modeller::curtain::PickedPart>,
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
    /// The air a space needs as it is being typed, with the space's place in the list.
    pub air_typing: Option<(usize, super::spaces::AirWay, String)>,
    /// The zone or the number of people being typed for a space, with its place in the list.
    pub zone_typing: Option<(usize, super::spaces::SpaceField, String)>,
    /// What is being typed for a group: which one, whether it is its mark (else its name), and
    /// the text.
    pub group_typing: Option<(u64, bool, String)>,
    /// Edit mode (Tab) on an element, or a drag of a selected element's grip.
    pub edit: Option<crate::app::kinds::modeller::edit::Edit>,
    /// The value being typed in a temporary dimension's field: which one, and the text (see
    /// `temp_dims`).
    pub temp_dim: Option<(ElementId, usize, String)>,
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
    /// And the type of that class.
    pub look_type: Option<String>,
    /// The names of the types of a class in a model (its id), listed once.
    pub class_types: std::cell::RefCell<Option<(u64, String, Vec<String>)>>,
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
    /// What was done in the sketch that is open, to take back.
    pub sketch_steps: crate::app::kinds::modeller::sketch::SketchSteps,
    /// The plan or section the sketch of a wall was opened in: it looks along the wall's face, so
    /// the 3D view shows while the sketch is open, and this comes back after it.
    pub sketch_from: Option<String>,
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
    /// What is being typed there waits: it is used at Enter or when its field is left.
    pub typing_waits: bool,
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
    /// What is worked out of an element from others (what a run carries, what is lost on the way to
    /// a terminal): it is said with its properties, but no solid is made again for it.
    pub told: std::collections::HashMap<ElementId, Vec<(&'static str, String)>>,
    /// The layers these were put together in: one whose elements all stayed as they are is taken
    /// over as it is.
    pub layers: Vec<KeptLayer>,
    /// The layer of the spaces, with their properties, and what it was made of.
    pub spaces: Option<KeptSpaces>,
    /// What follows from the library alone: its nodes in the file, its materials' cut patterns
    /// and the materials of the parts.
    #[allow(clippy::type_complexity)]
    pub of_library: Option<(Vec<serde_json::Value>, std::collections::HashMap<String, crate::hatching::Pattern>, Vec<crate::hatching::PartMaterial>)>,
}

/// The layer of the spaces as it was made.
#[derive(Debug, Clone)]
pub struct KeptSpaces {
    pub of: Vec<super::spaces::Regions>,
    /// How high it was free over each of them.
    pub free: Vec<Vec<Option<f64>>>,
    /// The names given to spaces, and what one without is called.
    pub rooms: Vec<super::spaces::Room>,
    /// What the air terminals in each bring in and take out; empty where none says how much.
    pub air: Vec<Option<super::spaces::RoomAir>>,
    /// The elements as they were then, and how much wall and opening each has at its sides.
    pub model: bim_core::Model,
    pub sides: Vec<super::spaces::Around>,
    /// Where the ground lay for those.
    pub ground: Option<f64>,
    pub word: &'static str,
    pub levels: Vec<(String, String)>,
    pub ready: crate::model::Ready,
    pub props: std::collections::HashMap<u64, String>,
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
    /// Where its zero level and the ground lie, and how heights are shown.
    pub heights: crate::document::Heights,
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
    /// The sensors and their readings: one added, hung elsewhere or read is a step too.
    pub fm: crate::app::kinds::fm::KeptRegister,
    /// Where the open models stand: one moved, turned, aligned or placed by a base is a step too.
    /// `None` until the person placed one.
    pub places: Option<Arc<crate::app::origin::Places>>,
    /// What is said of the spaces: a name given to one, or the air it needs, is a step too.
    pub rooms: Arc<Vec<super::spaces::Room>>,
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
    /// The plates and the welds of a connection.
    pub made: Vec<bim_core::fabricated::Made>,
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

/// What a tool that takes its clicks along a path or on a wall makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PathKind {
    /// A railing: a balustrade along every stretch between two clicks.
    Railing,
    /// A ramp of runs with a landing at every turn, made when its path is ended.
    Ramp,
    /// A profile along the side of the wall clicked.
    Sweep,
    /// A groove in the side of the wall clicked.
    Reveal,
}

/// Such a tool while it is on: what it makes, and the points clicked so far.
#[derive(Debug, Clone, PartialEq)]
pub struct PathTool {
    pub kind: PathKind,
    pub points: Vec<glam::DVec3>,
    /// The wall a profile or a groove would come on, and its side: +1 left of the way it runs.
    pub aim: Option<(bim_core::ElementId, f64)>,
}
