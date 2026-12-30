//! The modeller: the five base elements of `bim-core` (point, linear, planar, system and
//! connection) placed with tools on a work plane, and shown as a model of their own.
//!
//! The elements are kept in [`Modeller::model`] as definitions in tile frames. After every change
//! they are evaluated again and shown as one viewer model (a layer per IFC class), which is an
//! entry of `App::models`: selected, hidden, measured and cut like any other model. Its display
//! coordinates are those of the scene it is modelled in.

// the core of the application, under the paths the code of the product has always used
use suite_app::*;

mod snapping;
pub use snapping::ModellerSnapExt;
mod adding;
pub use adding::ModellerAddExt;
mod showing;
pub use showing::ModellerShowExt;
mod tool_shape;
pub use tool_shape::*;
mod to_viewer;
pub use to_viewer::*;

/// The extension traits of this product, under the path the code has always used them by.
#[allow(unused_imports)]
pub(crate) mod ext {
    pub(crate) use super::*;
    pub(crate) mod modeller {
        pub(crate) use crate::sketch::{SegmentExt, SketchOfExt};
        pub(crate) use crate::{CircuitsExt, EnergyExt, PressureExt, PressureReportExt, PiecesExt, FallsExt, DormersExt, PathsExt, ExcavationExt, MassingExt, PaintExt, TiesExt, PhasesExt, MatchTypeExt, ModelCommandsExt, ConnectorsExt, FloorLoadsExt, GridNameExt, MeshEditExt, PointMoveExt, StretchExt, StairStudioExt, TraceExt, DrawingSetExt, BarAreasExt, DutchCoverExt, ModelKeyExt, ModellerExt, ModellerSnapExt, ModellerAddExt, ModellerShowExt, ModellerExt3, BrowserExt, DesignOptionsExt, Cursor3dExt, CurtainExt, CurtainPartsExt, DimRefsExt, LabelsExt, EditExt, ElementPropsExt, ElementRebarExt, ElementJoinExt, JoinEdgeExt, ElementRowsExt, ExchangeExt, ExplorerExt, GizmoExt, GrabExt, GridsExt, GripsExt, NumberingExt, JoinAlikeExt, JoinMarksExt, KeyActionsExt, LevelsExt, OpeningsExt, StoppingExt, BowExt, VoidsExt, PilePropsExt, ZonePropsExt, PlacementExt, PlacementExt2, PlacingExt, RebarExt, ReinforcementExt, SelectExt, ModellerServicesExt, ShapeHandlesExt, InSectionExt, RuleDimensionsExt, SketchExt, SketchCursorExt, SketchClicksExt, SketchFinishExt, SketchByKindExt, SkirtingExt, SlabHandlesExt, SnapsExt, SpacesExt, StructureExt, StructureExt2, TakeOverExt, SectionsExt, TempDimsExt, TopsExt, TopsExt2, TransformExt, TrimExt, TypedLengthExt, TypedMoveExt, TypeFollowExt, TypeSelectExt};
        pub(crate) use crate::ModellerExt2;
    }
}

pub mod align_faces;
/// The surfaces of the rooms, for a calculation of the heat loss or the energy use.
pub mod energy;
pub use energy::EnergyExt;
/// The report of the pressure lost in the ducts and the pipes.
pub mod pressure_report;
pub use pressure_report::PressureReportExt;
pub mod pieces;
pub use pieces::PiecesExt;
pub mod commands;
pub use commands::ModelCommandsExt;
pub mod edit;
pub use edit::EditExt;
/// The gizmo at an end of a selected element.
pub mod ends;
pub(crate) mod grips;
pub use grips::GripsExt;
pub use trim::TrimExt;
pub use join_alike::JoinAlikeExt;
pub mod openings;
pub use openings::OpeningsExt;
pub mod stopping;
pub mod bow;
pub use bow::BowExt;
pub mod voids;
pub use stopping::StoppingExt;
pub use voids::VoidsExt;
pub mod recesses;
pub mod placement;
pub use placement::{PlacementExt, PlacementExt2};
pub mod placing;
pub use placing::PlacingExt;
pub mod bar_areas;
pub use bar_areas::BarAreasExt;
pub mod connectors;
pub use connectors::ConnectorsExt;
pub mod floor_loads;
pub use suite_app::app::common::leaving;
pub use floor_loads::FloorLoadsExt;
pub mod rebar;
pub use rebar::RebarExt;
pub mod reinforcement;
pub use reinforcement::ReinforcementExt;
pub mod take_over;
pub use take_over::TakeOverExt;
pub mod rule_dimensions;
pub use rule_dimensions::RuleDimensionsExt;
pub mod in_section;
pub use in_section::InSectionExt;
pub mod transform;
pub use transform::TransformExt;
pub mod type_follow;
pub use type_follow::TypeFollowExt;
pub mod type_glyph;
pub mod type_marks;
mod match_type;
pub use match_type::MatchTypeExt;
pub mod type_select;
pub mod sample_building;
pub use type_select::TypeSelectExt;
pub mod dutch_cover;
pub mod dutch_stair;
mod embedded;
pub mod element_props;
pub use dutch_cover::DutchCoverExt;
pub use element_props::{ElementJoinExt, JoinEdgeExt, ElementPropsExt, ElementRebarExt, ElementRowsExt};
pub mod phases;
pub use phases::PhasesExt;
pub mod circuits;
pub use circuits::CircuitsExt;
mod plan_components;
pub mod pressure;
pub use pressure::PressureExt;
pub mod falls;
pub use falls::FallsExt;
pub mod ties;
pub use ties::TiesExt;
pub mod paint;
pub use paint::PaintExt;
pub mod dormers;
pub use dormers::DormersExt;
pub mod paths;
pub use paths::PathsExt;
pub mod excavation;
pub use excavation::ExcavationExt;
pub mod massing;
pub use massing::MassingExt;
pub(crate) mod pile_props;
pub use pile_props::{PilePropsExt, ZonePropsExt};
pub(crate) mod join_marks;
pub use join_marks::JoinMarksExt;

use crate::app::{App, ModelEntry};
use crate::model::{Layer, Model};
use crate::selection::Pickable;
use bim_core::element::PlanarForm;
use crate::placement::Settings;
use bim_core::{ConnectionDef, ConnectionKind, Element, ElementId, LinearDef, Mesh, PlanarDef, PointDef, ProfileDef, Refusal, Shape, SystemDef};
use glam::{DVec2, DVec3, Vec3};
use std::path::PathBuf;
use std::sync::Arc;

pub mod stair_studio;
pub mod studio_design;
pub use stair_studio::StairStudioExt;
pub mod mesh_edit;
pub use mesh_edit::MeshEditExt;
mod drawing_set;
pub use drawing_set::DrawingSetExt;
mod trace;
pub use trace::TraceExt;
pub mod grids;
pub use grids::GridsExt;
pub mod grid_name;
pub mod groups;
pub mod numbering;
pub use numbering::NumberingExt;
pub use groups::GroupsExt;
pub use grid_name::GridNameExt;
pub mod browser;
pub use browser::BrowserExt;
pub mod cursor3d;
pub use cursor3d::Cursor3dExt;
pub mod curtain;
pub use curtain::CurtainExt;
pub mod curtain_parts;
pub use curtain_parts::CurtainPartsExt;
pub mod dim_refs;
pub use dim_refs::DimRefsExt;
pub mod annotate;
pub mod labels;
pub use labels::LabelsExt;
pub mod sections;
pub use sections::SectionsExt;
pub mod exchange;
pub use exchange::ExchangeExt;
pub mod options;
pub use options::DesignOptionsExt;
pub mod explorer;
pub use explorer::ExplorerExt;
pub mod grab;
pub use grab::GrabExt;
pub mod gizmo;
pub use gizmo::GizmoExt;
mod file_floor;
mod file_members;
mod file_objects;
pub(crate) mod file_types;
pub mod key_actions;
pub use key_actions::{KeyActionsExt, ModelKeyExt};
pub mod keys;
pub mod select;
pub use select::SelectExt;
pub mod services;
pub use services::ModellerServicesExt;
pub mod levels;
pub use levels::LevelsExt;
pub mod shape_handles;
pub use shape_handles::ShapeHandlesExt;
pub mod slab_handles;
pub use slab_handles::SlabHandlesExt;
pub mod snaps;
pub use snaps::SnapsExt;
pub mod skirting;
pub use skirting::SkirtingExt;
pub mod spaces;
pub use spaces::SpacesExt;
pub(crate) mod pile_symbols;
pub mod structure;
pub use structure::{StructureExt, StructureExt2};
pub mod temp_dims;
pub use temp_dims::TempDimsExt;
pub mod sketch;
pub use sketch::{SketchByKindExt, SketchClicksExt, SketchCursorExt, SketchExt, SketchFinishExt};
mod point_move;
pub use point_move::PointMoveExt;
pub mod stretch;
pub use stretch::StretchExt;
pub mod tops;
pub use tops::{TopsExt, TopsExt2};
pub mod trim;
pub mod join_alike;

pub mod typed_length;
pub use typed_length::TypedLengthExt;
pub mod typed_move;
pub use typed_move::TypedMoveExt;

pub use crate::app::kinds::modeller::base::{reference, DimensionReference, LinearPreset, ModelTool, Reference, SystemPreset};

pub use crate::app::kinds::modeller::base::WALL_THICKNESS;
pub use crate::app::kinds::modeller::base::SLAB_THICKNESS;
pub use crate::app::kinds::modeller::base::COLUMN;
pub use crate::app::kinds::modeller::base::BEAM;
pub use crate::app::kinds::modeller::base::DUCT;
pub use crate::app::kinds::modeller::base::ROUND_DUCT;
pub use crate::app::kinds::modeller::base::PIPE;
pub use crate::app::kinds::modeller::base::CABLE_TRAY;
pub use crate::app::kinds::modeller::base::SERVICE_HEIGHT;
pub use crate::app::kinds::modeller::base::OBJECT;
pub const SYSTEM_SPACING: DVec2 = DVec2::new(1.5, 1.5);
pub const SYSTEM_MEMBER: DVec2 = DVec2::new(0.05, 0.15);
pub const SYSTEM_PANEL: f64 = 0.02;
/// The height of what stands on the work plane when no level lies above it.
const STOREY: f64 = 3.0;
/// Clicks within this of a point of an element (logical pixels) take that point.
pub(crate) const SNAP_PIXELS: f32 = 12.0;
/// A face of an element is taken for a line to land on when it is this much nearer the cursor
/// than an axis or an edge is (logical pixels).
const FACE_YIELDS: f32 = 3.0;
/// The most lines whose crossings are looked for as snaps.
pub(crate) const MOST_CROSSING_LINES: usize = 300;
pub use crate::app::kinds::modeller::base::Modeller;

pub use crate::app::kinds::modeller::base::Step;

#[easy_ext::ext(ModellerExt)]
pub impl App {
    /// Takes over the elements an IFCX file this viewer wrote defines (`model` was just loaded),
    /// and shows them; a definition that cannot be read is left out.
    fn adopt_elements_impl(&mut self, model: &Model) {
        let plain = model.project.elements.is_empty();
        self.modeller.components = model.project.components.clone();
        // what could not be read: saved again, the file would lose it
        let mut unread = 0usize;
        // a variant's or an option's file put together with the files it imports: its elements
        // are looked at, the definitions of the options are not its own
        let composed = model.project.elements.iter().any(|d| d.get(crate::export::ifcx::VARIANT).is_some() || d.get(crate::export::ifcx::OPTION_LAYER).is_some());
        let mut options = None;
        let mut groups: Vec<bim_core::Group> = Vec::new();
        self.modeller.authored_paths.extend(model.project.authored_paths.clone());
        for definition in &model.project.elements {
            // a grid line comes under its own key, an element as it is
            if let Some(library) = definition.get(crate::export::ifcx::LIBRARY) {
                // the file's library is the project's, as it was saved: also what was changed of
                // the types every project starts with
                if let Ok(library) = serde_json::from_value::<bim_library::Library>(library.clone()) {
                    self.library = library.completed(&bim_library::Library::starter());
                }
            } else if let Some(standards) = definition.get(crate::export::ifcx::STANDARDS) {
                self.adopt_standard(standards);
            } else if let Some(style) = definition.get(crate::export::ifcx::HOUSE) {
                self.adopt_house(style);
            } else if let Some(rooms) = definition.get(crate::export::ifcx::ROOMS) {
                match serde_json::from_value(rooms.clone()) {
                    Ok(rooms) => self.modeller.rooms = rooms,
                    Err(_) => unread += 1,
                }
            } else if let Some(o) = definition.get(crate::export::ifcx::OPTIONS) {
                options = Some(o);
            } else if let Some(listed) = definition.get(crate::export::ifcx::GROUPS) {
                // (put back once the elements they are of are in)
                match serde_json::from_value::<Vec<bim_core::Group>>(listed.clone()) {
                    Ok(listed) => groups = listed,
                    Err(_) => unread += 1,
                }
            } else if let Some(rules) = definition.get(crate::export::ifcx::NUMBERINGS) {
                match serde_json::from_value::<Vec<bim_core::numbering::Rule>>(rules.clone()) {
                    Ok(rules) => for rule in rules { self.modeller.model.keep_numbering(rule, None); },
                    Err(_) => unread += 1,
                }
            } else if let Some(systems) = definition.get(crate::export::ifcx::SYSTEMS) {
                match serde_json::from_value(systems.clone()) {
                    Ok(systems) => self.modeller.model.keep_systems(systems),
                    Err(_) => unread += 1,
                }
            } else if definition.get(crate::export::ifcx::VARIANT).is_some() || definition.get(crate::export::ifcx::OPTION_LAYER).is_some() {
            } else if let Some(grid) = definition.get(crate::export::ifcx::GRID) {
                match serde_json::from_value::<bim_core::GridDef>(grid.clone()) {
                    Ok(grid) => {
                        if self.modeller.model.insert_grid(grid).is_err() {
                            unread += 1;
                        }
                    }
                    Err(_) => unread += 1,
                }
            } else if let Ok(element) = serde_json::from_value::<Element>(definition.clone()) {
                self.modeller.model.insert(element);
            } else {
                unread += 1;
            }
        }
        for group in groups {
            self.modeller.model.insert_group(group);
        }
        file_floor::register(model, &mut self.library);
        let adopt = self.modeller.in_modeller && !composed && self.models.len() == 1;
        let imported = file_members::register(self, model, adopt);
        if plain && !imported {
            // a project with its levels and views but nothing built yet: it is the one modelled,
            // so its levels can be changed and the first wall goes in it, not beside it
            let p = &model.project;
            if model.format == "IFCX" && model.layers.is_empty() && model.structural.is_empty() && p.drafts.is_empty() && p.dots.is_empty() && p.grids.is_empty() && p.drawn == Default::default() {
                self.modeller.shown = Some(model.id);
                self.modeller.file = Some(model.path.clone());
            }
            // Types read from the file belong to the initial state, so a
            // cancelled sketch does not leave a library change to undo.
            self.settle_modelled();
            return;
        }
        if !imported && self.modeller.model.iter().any(|e| e.source.is_some()) && !model.layers.is_empty() {
            self.modeller.project_file = Some(model.path.clone());
        }
        // its design options: the elements a variant leaves out are parked
        self.adopt_options(options, &model.path, composed);
        // a file of the project alone (no meshes of its own) is the modelled project: the model
        // shown takes its place and its name, not a second model beside it
        if model.layers.iter().all(|l| l.indices.is_empty()) {
            self.modeller.shown = Some(model.id);
            if !composed {
                self.modeller.file = Some(model.path.clone());
                // Save writes it back where it came from, unless a part of it did not read
                if unread == 0 {
                    self.save_target = Some(crate::app::SaveTarget::Model(model.path.clone(), Default::default()));
                }
            }
        }
        self.show_modelled();
        // what a file gives is where its history starts
        self.settle_modelled();
        // the types that follow a general library are made as that library has them now (a step
        // of its own, when any changed)
        if !composed {
            self.sync_library_links();
        }
        self.fit();
        if unread > 0 {
            self.status = crate::app::Status::Error(format!("{unread} parts of the file could not be read and are missing: do not save it over the original"));
        } else if composed {
            self.status = crate::app::Status::Loaded("This file is a variant put together from the project's files: it is shown to look at; save the project from its base file".to_string());
        } else if self.modeller.options.git {
            self.refresh_history();
        }
    }

    /// An empty model to model in, with a first level at 0 named `level`; the model shown before
    /// (if any) goes.
    fn new_model(&mut self, level: &str) {
        // the types and the drawing standard of the project that was open are that project's; what
        // was made in the library before there was a project is what this one starts with
        let fresh = self.modeller.shown.is_some();
        if fresh {
            self.library = bim_library::Library::starter();
            self.standard = bim_library::drawing::Standard::netherlands();
        }
        let empty = Arc::new(Model::new(PathBuf::from("model.ifcx"), "IFCX", Vec::new()));
        self.set_model(empty.clone());
        self.modeller = Modeller { shown: Some(empty.id), ..self.modeller.anew() };
        // the style kept on this machine, not that of the project that was open; its pens and
        // hatches too, unless they were set here before there was a project
        self.shared_house.look(&self.house_styles);
        let first = self.first_house();
        match fresh {
            true => self.take_house(first),
            false => self.house = first.apart().0,
        }
        self.follow_lettering(&crate::app::common::office::Lettering::starter());
        // the first level, with its floor plan to draw in, as every level added later gets one
        if let Ok(index) = self.document.add_level(level, 0.0) {
            if let Some(path) = self.document.levels().get(index).map(|l| l.path.clone()) {
                self.level_added(&path);
            }
        }
        if self.zero_cube_new {
            self.zero_cube();
            // (it is there to begin with: nothing was picked)
            self.sel.set(None);
            self.selection_changed();
        }
        // the empty project with its first level is where its history starts
        self.settle_modelled();
        self.grid = true;
        // nothing to fit yet: look at the work plane from above and aside, 20 m around
        self.camera.target = Vec3::ZERO;
        self.camera.scene_radius = 20.0;
        self.camera.distance = 45.0;
    }

    /// Switches a tool on (its elements named `name`), or off.
    fn set_model_tool_impl(&mut self, tool: Option<(ModelTool, &'static str)>) {
        self.modeller.grid_edit = None;
        self.modeller.ceiling_room = false;
        self.modeller.split = false;
        self.modeller.matching = None;
        (self.modeller.rehosting, self.modeller.draining, self.modeller.dormer_on) = (None, None, None);
        self.modeller.ramp = None;
        self.modeller.path = None;
        // the sketch of a new floor belongs to the Slab tool: it goes with it
        if self.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some()) {
            self.modeller.sketch = None;
        }
        let same = tool.map(|t| t.0) == self.modeller.tool.map(|t| t.0);
        self.modeller.rebar_edit = None;
        self.modeller.placement.studio = None;
        self.modeller.tool = if same { None } else { tool };
        // the Frame button starts the opening tool used last
        if let Some((t, _)) = tool.filter(|t| ModelTool::OPENINGS.contains(&t.0)) {
            self.modeller.placement.frame = t;
        }
        self.modeller.length_typed.clear();
        self.modeller.grid_tool = false;
        self.modeller.rebar_tool = None;
        self.modeller.rebar_on = None;
        self.modeller.rebar_at = None;
        self.modeller.last_heading = None;
        self.modeller.axis_hold = None;
        self.modeller.points.clear();
        self.modeller.cursor = None;
        self.modeller.aim = None;
        self.modeller.placement.last_wall = None;
        // what was being typed in a field of the strip was the tool's before: the same field of
        // the next tool shows its own value, not that text
        self.modeller.placement.typing = None;
        self.modeller.refusal = None;
        if self.modeller.tool.is_some() {
            self.measure.tool = None;
            self.plane_picking = false;
        }
        // a fresh 3D cursor is where a wall, a beam or a system starts
        self.tool_from_cursor3d();
    }

    /// Esc while placing: drop the points clicked, else switch the tool off. False when no tool
    /// was on.
    fn escape_model_tool(&mut self) -> bool {
        if self.modeller.tool.is_none() {
            return false;
        }
        self.modeller.refusal = None;
        if self.modeller.points.is_empty() {
            (self.modeller.rehosting, self.modeller.draining, self.modeller.dormer_on) = (None, None, None);
            self.modeller.tool = None;
            self.modeller.placement.studio = None;
            self.modeller.cursor = None;
            self.modeller.aim = None;
        } else {
            self.modeller.last_heading = None;
            self.modeller.axis_hold = None;
            self.modeller.points.clear();
            self.modeller.placement.last_wall = None;
        }
        true
    }

    /// The height of the work plane and how high a storey reaches from it: the level of the floor
    /// plan shown, else the level nearest 0; the storey up to the next level, else [`STOREY`].
    fn work_plane_impl(&self) -> (f64, f64, Option<String>) {
        let levels = self.document.levels();
        let shown = self.active_plan.as_deref().and_then(|p| self.document.plan(p)).and_then(|plan| self.document.level(&plan.level));
        // the floor plan shown, else the level stepped to, else the one nearest zero
        let stepped = self.modeller.level.as_deref().and_then(|p| self.document.level(p));
        let level = shown.or(stepped).or_else(|| levels.iter().min_by(|a, b| a.elevation.abs().total_cmp(&b.elevation.abs())));
        let Some(level) = level else { return (0.0, STOREY, None) };
        let above = levels.iter().map(|l| l.elevation).filter(|&z| z > level.elevation + 0.1).fold(f64::INFINITY, f64::min);
        let height = if above.is_finite() { above - level.elevation } else { STOREY };
        (level.elevation, height, Some(level.path.clone()))
    }

}

#[easy_ext::ext(ModellerExt2)]
pub impl App {
    /// A small building of all five base elements, for renders: a slab, four walls (one with a
    /// door and a window), columns and beams joined butt and mitre, a curtain wall and an object.
    fn add_demo_building(&mut self) {
        use bim_core::Opening;
        self.new_model("Level 0");
        let _ = self.document.add_level("Level 1", 3.0);
        let level = self.work_plane().2;
        let p = DVec2::new;
        let add = |app: &mut App, name: &str, shape: Shape| app.add_element(name, level.clone(), shape).expect("the demo evaluates");
        let slab = PlanarForm::Slab { outline: vec![p(-0.1, -0.1), p(10.1, -0.1), p(10.1, 6.1), p(-0.1, 6.1)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None };
        add(self, "Slab", Shape::Planar(PlanarDef { form: slab, thickness: SLAB_THICKNESS, openings: Vec::new(), build_up: None }));
        let wall = |a: DVec2, b: DVec2, openings: Vec<Opening>| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base: 0.0, height: 3.0 }, thickness: WALL_THICKNESS, openings, build_up: None });
        let door = Opening { along: 1.0, sill: 0.0, width: 1.0, height: 2.3, framing: None };
        let window = Opening { along: 3.5, sill: 0.9, width: 2.4, height: 1.5, framing: None };
        add(self, "Wall", wall(p(0.0, 0.0), p(10.0, 0.0), vec![door, window]));
        let side = add(self, "Wall", wall(p(10.0, 0.0), p(10.0, 6.0), Vec::new()));
        add(self, "Wall", wall(p(0.0, 6.0), p(0.0, 0.0), Vec::new()));
        add(self, "Curtain wall", Shape::System(SystemDef { start: p(10.0, 6.0), end: p(0.0, 6.0), base: 0.0, height: 3.0, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 }));
        // a pergola beside it: two columns and three beams in a U; the joins come by themselves
        // (butts at the columns, mitres at the far corners), and one butt becomes an end plate
        let column = |at: DVec2| Shape::Linear(LinearDef { start: at.extend(0.0), end: at.extend(3.0), profile: ProfileDef::Rectangle { width: COLUMN, height: COLUMN }, roll: 0.0, role: Default::default() });
        let c1 = add(self, "Column", column(p(13.0, 0.0)));
        add(self, "Column", column(p(13.0, 6.0)));
        let beam = |a: DVec2, b: DVec2| Shape::Linear(LinearDef { start: a.extend(2.6), end: b.extend(2.6), profile: ProfileDef::Rectangle { width: BEAM.0, height: BEAM.1 }, roll: 0.0, role: Default::default() });
        add(self, "Beam", beam(p(13.0, 6.0), p(17.0, 6.0)));
        let b3 = add(self, "Beam", beam(p(13.0, 0.0), p(17.0, 0.0)));
        add(self, "Beam", beam(p(17.0, 0.0), p(17.0, 6.0)));
        let butt = self.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if c.primary == c1 && c.secondary == b3)).cloned();
        if let Some(mut joint) = butt {
            joint.shape = Shape::Connection(ConnectionDef::new(ConnectionKind::EndPlate(bim_core::join::EndPlate::default()), c1, b3));
            self.modeller.model.replace(joint).expect("the demo's end plate");
            self.show_modelled();
        }
        add(self, "Object", Shape::Point(PointDef { at: DVec3::new(7.0, 3.0, 0.0), rotation: 0.4, size: OBJECT, opening: None, mirrored: false, role: Default::default() }));
        // a beam through the side wall, cutting its way
        let through = add(self, "Beam", beam(p(8.5, 3.0), p(13.0, 3.0)));
        add(self, "Cut-out", Shape::Connection(ConnectionDef::new(ConnectionKind::Cut, through, side)));
        let _ = self.update(crate::app::Message::Fit);
    }

}

#[easy_ext::ext(ModellerExt3)]
pub impl App {
    /// What the tool places from `a` to `b` (scene coordinates, as clicked) with the strip's type
    /// and sizes: a wall on its location line, a beam or a run with the side picked on the line.
    fn shape_for(&self, tool: ModelTool, a: DVec3, b: DVec3) -> Shape {
        let (z, storey, _) = if self.section_drawn(tool).is_some() { self.plane_under(a.z) } else { self.work_plane() };
        let s = self.modeller.placement.of(tool);
        let clicked = (a, b);
        let (a, b) = match tool {
            ModelTool::Wall => self.wall_axis(a, b, &s),
            ModelTool::Linear(kind) if reference(kind) == Reference::Top => self.beam_axis(kind, a, b, &s),
            ModelTool::Linear(kind) if reference(kind) == Reference::Centre => self.run_axis(kind, a, b, &s),
            _ => (a, b),
        };
        let shape = match (tool_shape(tool, a, b, z, storey, &s, &self.library), tool) {
            (Shape::Linear(run), ModelTool::Linear(kind)) if reference(kind) == Reference::Centre => Shape::Linear(self.on_axis_before(kind, run, &s)),
            (shape, _) => shape,
        };
        self.at_section_heights(tool, shape, clicked.0, clicked.1)
    }

    /// Moves the end of wall or run `id` to `to` (in plan), if the kernel can make it so. A run
    /// keeps the height its end is at.
    fn move_wall_end(&mut self, id: ElementId, to: DVec2) {
        let Some(e) = self.modeller.model.get(id).cloned() else { return };
        let grid = self.modeller.model.grid;
        let mut shape = e.shape_in_project(&grid);
        if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { end, .. }, .. }) = &mut shape {
            *end = to;
        }
        if let Shape::Linear(run) = &mut shape {
            run.end = to.extend(run.end.z);
        }
        let mut moved = e.reshaped(&grid, shape);
        moved.id = id;
        let _ = self.modeller.model.replace(moved);
    }
}

/// How thick a stair is under its treads, as its tool makes it (metres).
pub const STAIR_WAIST: f64 = 0.15;
/// How far a spiral stair's treads stay from its centre: the radius of its newel (metres).
pub const SPIRAL_EYE: f64 = 0.1;
/// The highest a step of a stair is when its tool counts the steps (metres).
pub const HIGHEST_RISER: f64 = 0.185;

/// How many steps the Stair tool gives a stair `height` high: what its strip says, else as few
/// as keep every step under [`HIGHEST_RISER`].
pub(crate) fn stair_risers(s: &Settings, height: f64) -> usize {
    let typed = s.sill.round() as usize;
    if typed >= bim_core::element::FEWEST_RISERS {
        return typed;
    }
    ((height / HIGHEST_RISER).ceil().clamp(2.0, 1000.0)) as usize
}

/// A click this near the line of an element selects it when it hits no body (logical pixels).
const NEAR_PIXELS: f32 = 6.0;

#[cfg(test)]
mod ifc_round_trip;
#[cfg(test)]
mod tests;
